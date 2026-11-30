//! Fixed-latency stereo limiting and peak range search.
use crate::limiter_guard as true_peak;
use crate::ramps::LinearRamp64;
pub const GUARD_FRAMES: u32 = true_peak::DELAY as u32;

#[derive(Clone, Copy, Default)]
struct Frame {
    dry: [f64; 2],
    wet: [f64; 2],
}
#[derive(Clone, Copy, Default)]
struct OutputFrame {
    dry: [f64; 2],
    wet: [f64; 2],
    mode: f64,
    power: f64,
    reduction_db: f32,
}
fn peak(input: [f64; 2]) -> f64 {
    input[0].abs().max(input[1].abs())
}
fn ms(input: [f64; 2]) -> [f64; 2] {
    [(input[0] + input[1]) * 0.5, (input[0] - input[1]) * 0.5]
}
fn maximum(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    std::array::from_fn(|i| a[i].max(b[i]))
}

#[derive(Clone)]
pub struct LimiterKernel {
    rate: u32,
    frames: Vec<Frame>,
    peaks: Vec<[f64; 3]>,
    tree_size: usize,
    index: usize,
    gains: [f64; 3],
    timing: (usize, f64),
    coefficients: [f64; 2],
    mode: LinearRamp64,
    guard: true_peak::Guard,
    output: [OutputFrame; true_peak::DELAY],
    output_index: usize,
    reduction_db: f32,
}

impl LimiterKernel {
    pub fn new(rate: u32, true_peak: bool) -> Self {
        let length = rate.div_ceil(100) as usize + 1;
        let tree_size = length.next_power_of_two();
        Self {
            rate,
            frames: vec![Frame::default(); length],
            peaks: vec![[0.0; 3]; tree_size * 2],
            tree_size,
            index: 0,
            gains: [1.0; 3],
            timing: (usize::MAX, f64::NAN),
            coefficients: [0.0; 2],
            mode: LinearRamp64::new(f64::from(true_peak)),
            guard: true_peak::Guard::new(),
            output: [OutputFrame::default(); true_peak::DELAY],
            output_index: 0,
            reduction_db: 0.0,
        }
    }

    pub fn set_true_peak(&mut self, enabled: bool) {
        self.mode
            .retarget(f64::from(enabled), (self.rate / 200).max(1));
    }

    pub fn reduction_db(&self) -> f32 {
        self.reduction_db
    }

    pub fn heap_bytes(&self) -> u64 {
        crate::memory::vec_bytes(&self.frames)
            + crate::memory::vec_bytes(&self.peaks)
            + self.guard.heap_bytes()
    }

    pub fn reset(&mut self) {
        self.frames.fill(Frame::default());
        self.peaks.fill([0.0; 3]);
        self.index = 0;
        self.gains = [1.0; 3];
        self.mode.reset();
        self.guard.reset();
        self.output.fill(OutputFrame::default());
        self.output_index = 0;
        self.reduction_db = 0.0;
    }

    fn update_peak(&mut self, index: usize, value: [f64; 3]) {
        let mut node = self.tree_size + index;
        self.peaks[node] = value;
        while node > 1 {
            node /= 2;
            self.peaks[node] = maximum(self.peaks[node * 2], self.peaks[node * 2 + 1]);
        }
    }
    fn range_peak(&self, start: usize, end: usize) -> [f64; 3] {
        let mut result = [0.0; 3];
        let (mut left, mut right) = (start + self.tree_size, end + self.tree_size);
        while left < right {
            if left & 1 != 0 {
                result = maximum(result, self.peaks[left]);
                left += 1;
            }
            if right & 1 != 0 {
                right -= 1;
                result = maximum(result, self.peaks[right]);
            }
            left /= 2;
            right /= 2;
        }
        result
    }
    pub fn sample(&mut self, input: [f32; 2], p: [f64; 6]) -> [f32; 2] {
        let dry = input.map(|v| if v.is_finite() { f64::from(v) } else { 0.0 });
        let wet = dry.map(|v| v * p[0]);
        self.frames[self.index] = Frame { dry, wet };
        let mid_side = ms(wet);
        self.update_peak(
            self.index,
            [peak(wet), mid_side[0].abs(), mid_side[1].abs()],
        );
        self.index = (self.index + 1) % self.frames.len();
        let frame = self.frames[self.index];
        let lookahead = (p[2] * f64::from(self.rate) * 0.001).round() as usize;
        let end = self.index + lookahead.min(self.frames.len() - 1) + 1;
        let detected = if end <= self.frames.len() {
            self.range_peak(self.index, end)
        } else {
            maximum(
                self.range_peak(self.index, self.frames.len()),
                self.range_peak(0, end - self.frames.len()),
            )
        };
        let ceiling = p[3] * (1.0 - 1e-7);
        if self.timing.0 != lookahead {
            self.coefficients[0] = if lookahead == 0 {
                0.0
            } else {
                (-3.0 / lookahead as f64).exp()
            };
        }
        if self.timing.1 != p[1] {
            self.coefficients[1] = (-1.0 / (p[1] * 0.001 * f64::from(self.rate))).exp();
        }
        self.timing = (lookahead, p[1]);
        let [attack, release] = self.coefficients;
        for (gain, detected) in self.gains.iter_mut().zip(detected) {
            let target = (ceiling / detected.max(1e-30)).min(1.0);
            let coefficient = if target < *gain { attack } else { release };
            *gain = target + coefficient * (*gain - target);
        }
        let lr = frame.wet.map(|v| v * self.gains[0]);
        let [mid, side] = ms(frame.wet);
        let (mid, side) = (mid * self.gains[1], side * self.gains[2]);
        let ms = [mid + side, mid - side];
        let mut limited = std::array::from_fn(|ch| lr[ch] * (1.0 - p[4]) + ms[ch] * p[4]);
        // Recombining M/S can exceed either component's ceiling. Link the final L/R guard.
        let safety = (ceiling / peak(limited).max(1e-30)).min(1.0);
        for value in &mut limited {
            *value *= safety;
        }
        let reduction =
            (self.gains[0] * (1.0 - p[4]) + self.gains[1].min(self.gains[2]) * p[4]) * safety;
        let mode = self.mode.next_value();
        let gain = self.guard.tick(
            limited.map(|v| (v / ceiling).clamp(-1.0, 1.0)),
            release,
            mode > 0.0,
        );
        let ready = self.output[self.output_index];
        self.output[self.output_index] = OutputFrame {
            dry: frame.dry,
            wet: limited,
            mode,
            power: p[5],
            reduction_db: (-20.0 * reduction.max(1e-30).log10()) as f32,
        };
        self.output_index = (self.output_index + 1) % true_peak::DELAY;

        let gain = 1.0 + ready.mode * (gain - 1.0);
        let guard_reduction = if gain < 1.0 {
            (-20.0 * gain.log10()) as f32
        } else {
            0.0
        };
        self.reduction_db = (ready.reduction_db + guard_reduction) * ready.power as f32;
        let output: [f64; 2] = std::array::from_fn(|ch| {
            ready.dry[ch] * (1.0 - ready.power) + ready.wet[ch] * gain * ready.power
        });
        output.map(|v| v.clamp(-f64::from(f32::MAX), f64::from(f32::MAX)) as f32)
    }
}
