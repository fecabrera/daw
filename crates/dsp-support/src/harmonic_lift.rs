//! Harmonic Lift branch filters, shaping and linked maximization.
use crate::filters::svf::{HighShelf, StereoSvf};
use crate::ramps::ModulationRamp as Ramp;

fn finite(v: f64) -> f32 {
    if v.is_finite() {
        v.clamp(-(f32::MAX as f64), f32::MAX as f64) as f32
    } else {
        0.
    }
}
fn gain(db: f32) -> f64 {
    if db <= crate::gain::SILENT_GAIN_DB {
        0.
    } else {
        10_f64.powf(f64::from(db) / 20.)
    }
}

/// Gain conversions shared by both quality paths. The keys are the effective
/// controls after modulation and smoothing, so ramps still update every frame.
#[derive(Clone)]
pub struct HarmonicLiftGains {
    bands: [(f32, f64); 6],
    input: (f32, f64),
    level: (f32, f64),
    limit: (f32, f64),
    threshold: (f32, f64),
}

impl Default for HarmonicLiftGains {
    fn default() -> Self {
        Self {
            bands: [(0., 1.); 6],
            input: (0., 1.),
            level: (0., 1.),
            limit: (0., 1.),
            threshold: (0., 1.),
        }
    }
}

pub struct HarmonicLiftFrame {
    bands: [(f64, f64); 6],
    pub input_gain: f64,
    pub level_gain: f64,
    drive: f32,
    push: f32,
    limit_gain: f64,
    threshold: f64,
}

fn cached_gain(cache: &mut (f32, f64), db: f32) -> f64 {
    if db != cache.0 {
        *cache = (db, gain(db));
    }
    cache.1
}

impl HarmonicLiftGains {
    pub fn prepare(&mut self, bands: [[f32; 3]; 6], controls: [f32; 6]) -> HarmonicLiftFrame {
        let [input_db, drive, push, limit_db, level_db, _] = controls;
        if push != self.threshold.0 {
            self.threshold = (push, 10_f64.powf(-1.5 * f64::from(push)));
        }
        HarmonicLiftFrame {
            bands: std::array::from_fn(|index| {
                let [frequency, db, power] = bands[index];
                (
                    f64::from(frequency),
                    f64::from(power) * cached_gain(&mut self.bands[index], db),
                )
            }),
            input_gain: cached_gain(&mut self.input, input_db),
            level_gain: cached_gain(&mut self.level, level_db),
            drive,
            push,
            limit_gain: cached_gain(&mut self.limit, limit_db),
            threshold: self.threshold.1,
        }
    }
}

#[derive(Clone)]
pub struct HarmonicLiftKernel {
    pre: [StereoSvf; 6],
    post: [StereoSvf; 6],
    emphasis: [HighShelf; 2],
    deemphasis: [HighShelf; 2],
    envelope: f64,
    coefficient: f64,
    reduction: f32,
    branch_peaks: [f32; 6],
    maximizer: Ramp,
    fade: u32,
}
impl HarmonicLiftKernel {
    pub fn move_branch(&mut self, from: usize, to: usize) {
        self.pre.swap(from, to);
        self.post.swap(from, to);
        self.branch_peaks.swap(from, to);
    }

    pub fn branch_peaks(&self) -> [f32; 6] {
        self.branch_peaks
    }

    pub fn reduction(&self) -> f32 {
        self.reduction
    }

    pub fn new(rate: u32, active: bool) -> Self {
        let fade = (rate / 200).max(1);
        let rate = f64::from(rate);
        Self {
            pre: std::array::from_fn(|_| StereoSvf::new(rate, 10., 0.58)),
            post: std::array::from_fn(|_| {
                StereoSvf::new(rate, 10., std::f64::consts::FRAC_1_SQRT_2)
            }),
            emphasis: std::array::from_fn(|_| HighShelf::new(rate, 6300., 0.1, 3.)),
            deemphasis: std::array::from_fn(|_| HighShelf::new(rate, 6300., 0.1, -3.)),
            envelope: 0.,
            coefficient: (-std::f64::consts::TAU * 10. / rate).exp(),
            reduction: 0.,
            branch_peaks: [0.; 6],
            maximizer: Ramp::new(f32::from(active)),
            fade,
        }
    }
    pub fn sample(&mut self, input: [f64; 2], frame: &HarmonicLiftFrame) -> [f64; 2] {
        let mut wet = input;
        self.branch_peaks.fill(0.);
        for (i, &(frequency, gain)) in frame.bands.iter().enumerate() {
            self.pre[i].configure_frequency(frequency);
            for ch in 0..2 {
                let v = if i == 5 {
                    self.pre[i].high(ch, input[ch])
                } else {
                    self.pre[i].band(ch, input[ch])
                };
                let shaped = if v > 0. {
                    v.tanh()
                } else {
                    v / (1. + v.abs().powf(0.4466)).powf(2.23914)
                };
                let branch = self.post[i].high(ch, shaped);
                let contribution = gain * branch;
                wet[ch] += contribution;
                self.branch_peaks[i] = self.branch_peaks[i].max(finite(contribution).abs());
            }
        }
        for (ch, v) in wet.iter_mut().enumerate() {
            let emphasized = self.emphasis[ch].sample(*v);
            let k = 3. * f64::from(frame.drive);
            let shaped = (1. + k) * emphasized / (1. + k * emphasized.abs());
            let processed = self.deemphasis[ch].sample(shaped);
            if frame.drive > 0. {
                *v = processed;
            }
        }
        let peak = wet[0].abs().max(wet[1].abs());
        self.envelope = (1. - self.coefficient) * peak + self.coefficient * self.envelope;
        let threshold = frame.threshold;
        let reduction = (threshold / self.envelope.max(0.).sqrt().max(peak).max(1e-30)).min(1.);
        // Zero Push bypasses maximization. Ramp that discrete boundary as well
        // as Push itself, so hot input cannot step when reduction first engages.
        self.maximizer.set(f32::from(frame.push > 0.0), self.fade);
        let active = f64::from(self.maximizer.next_value());
        self.reduction = (-20.0 * ((1.0 - active) + active * reduction).max(1e-30).log10()) as f32;
        let multiplier = frame.limit_gain * ((1.0 - active) + active * reduction / threshold);
        wet.map(|v| v * multiplier)
    }
    pub fn reset(&mut self, active: bool) {
        self.maximizer = Ramp::new(f32::from(active));
        for filter in self.pre.iter_mut().chain(&mut self.post) {
            filter.reset();
        }
        for f in self.emphasis.iter_mut().chain(&mut self.deemphasis) {
            f.reset();
        }
        self.envelope = 0.;
        self.reduction = 0.;
        self.branch_peaks.fill(0.);
    }
}
