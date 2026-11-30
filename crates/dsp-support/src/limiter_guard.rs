//! Fixed-delay, eight-phase reconstruction guard for sample-limited stereo audio.
const TAPS: usize = 64;
const HISTORY: usize = TAPS - 1;
const PHASES: usize = 7; // The integer phase uses an exact sample tap.
pub const DELAY: usize = 32;
const HOP: usize = 8;
const ROWS: usize = DELAY + HISTORY;
const ATTACK_FRAMES: usize = 25;
const LIMIT: f64 = 0.98 - 1e-12;

type Stereo = [f64; 2];
type Rows = [[Stereo; ROWS]; PHASES];

#[derive(Clone)]
pub struct Guard {
    kernels: [[f64; TAPS]; PHASES],
    budgets: [[f64; ROWS]; PHASES],
    reserve: f64,
    quiet_limit: f64,
    // Unprotected wet history for priming after Peak mode and estimating demand.
    recent: [Stereo; ROWS],
    recent_cursor: usize,
    history: [Stereo; HISTORY],
    pending: [Stereo; DELAY],
    gains: [f64; DELAY],
    ready: [f64; HOP],
    fill: usize,
    linger: usize,
    last_gain: Option<f64>,
    // Each row ends after a different pending sample, possibly in the unknown tail.
    rows: Box<Rows>,
    deltas: Box<Rows>,
    cached: bool,
}
impl Guard {
    pub fn new() -> Self {
        let kernels = std::array::from_fn(|phase| {
            let mut kernel = std::array::from_fn(|tap| {
                let x = tap as f64 - 31.0 - (phase + 1) as f64 / 8.0;
                let sinc = (std::f64::consts::PI * x).sin() / (std::f64::consts::PI * x);
                let window = 0.5 + 0.5 * (std::f64::consts::PI * x / 32.0).cos();
                sinc * window.max(0.0)
            });
            let sum: f64 = kernel.iter().sum();
            for value in &mut kernel {
                *value /= sum;
            }
            kernel
        });
        let max_norm = kernels
            .iter()
            .map(|kernel| kernel.iter().map(|value| value.abs()).sum::<f64>())
            .fold(1.0, f64::max);
        let quiet_limit = LIMIT / max_norm;
        let reserve = 0.95 * quiet_limit;
        let budgets = kernels.each_ref().map(|kernel| {
            std::array::from_fn(|row| {
                let unknown = (row + 1).saturating_sub(DELAY);
                LIMIT
                    - reserve
                        * kernel[TAPS - unknown..]
                            .iter()
                            .map(|v| v.abs())
                            .sum::<f64>()
            })
        });
        Self {
            kernels,
            budgets,
            reserve,
            quiet_limit,
            recent: [[0.0; 2]; ROWS],
            recent_cursor: 0,
            history: [[0.0; 2]; HISTORY],
            pending: [[0.0; 2]; DELAY],
            gains: [reserve; DELAY],
            ready: [1.0; HOP],
            fill: 0,
            linger: 0,
            last_gain: None,
            rows: Box::new([[[0.0; 2]; ROWS]; PHASES]),
            deltas: Box::new([[[0.0; 2]; ROWS]; PHASES]),
            cached: false,
        }
    }

    pub fn heap_bytes(&self) -> u64 {
        (2 * std::mem::size_of::<Rows>()) as u64
    }

    pub fn reset(&mut self) {
        self.recent.fill([0.0; 2]);
        self.recent_cursor = 0;
        self.linger = 0;
    }

    fn prime(&mut self) {
        for (frame, sample) in self.history.iter_mut().enumerate() {
            *sample =
                self.recent[(self.recent_cursor + DELAY + frame) % ROWS].map(|v| v * self.reserve);
        }
        self.gains.fill(self.reserve);
        self.ready.fill(1.0);
        self.fill = 0;
        self.last_gain = None;
        self.cached = false;
    }

    /// Return the linked gain for the input from DELAY frames ago.
    /// Input is wet audio divided by its own ceiling and bounded to unity.
    pub fn tick(&mut self, input: Stereo, release: f64, active: bool) -> f64 {
        let mut gain = 1.0;
        if active || self.linger > 0 {
            if self.linger == 0 {
                self.prime();
            }
            self.linger = if active { DELAY } else { self.linger - 1 };
            gain = self.ready[self.fill % HOP];
            self.pending[self.fill] = input;
            self.fill += 1;
            if self.fill == DELAY {
                self.plan(release);
            }
        }
        self.recent[self.recent_cursor] = input;
        self.recent_cursor = (self.recent_cursor + 1) % ROWS;
        gain
    }

    fn plan(&mut self, release: f64) {
        let quiet = self
            .history
            .iter()
            .chain(&self.pending)
            .all(|&sample| peak(sample) <= self.quiet_limit);
        let target = if quiet { 1.0 } else { self.target_gain() };
        let max_step = (1.0 - self.reserve) / ATTACK_FRAMES as f64;
        let mut gain = self.last_gain.unwrap_or(target);
        let trial = std::array::from_fn(|index| {
            gain = if target < gain {
                (gain - max_step).max(target)
            } else {
                (target + release * (gain - target)).min(gain + max_step)
            };
            if 1.0 - gain < 1e-12 {
                gain = 1.0;
            }
            // Leave a slope-bounded path to the reserve on the first unknown frame.
            gain = gain.min(self.reserve + max_step * (DELAY - index) as f64);
            gain
        });

        if quiet {
            // Known samples and the unknown reserve each satisfy the absolute tap bound.
            self.gains = trial;
            self.cached = false;
        } else {
            self.certify(trial);
        }

        self.ready.copy_from_slice(&self.gains[..HOP]);
        self.last_gain = Some(self.ready[HOP - 1]);
        self.history.copy_within(HOP.., 0);
        for (index, &gain) in self.ready.iter().enumerate() {
            self.history[HISTORY - HOP + index] = self.pending[index].map(|v| v * gain);
        }
        self.pending.copy_within(HOP.., 0);
        self.gains.copy_within(HOP.., 0);
        self.gains[DELAY - HOP..].fill(self.reserve);
        self.fill = DELAY - HOP;
    }

    fn target_gain(&self) -> f64 {
        // Estimate demand over centers -8 through +7. The certificate independently
        // checks the shaped output over the entire support, including its tail.
        let mut samples = [[0.0; 2]; HISTORY + DELAY + HOP];
        for (index, sample) in samples[..HISTORY].iter_mut().enumerate() {
            *sample = self.recent[(self.recent_cursor + 1 + index) % ROWS];
        }
        samples[HISTORY..HISTORY + DELAY].copy_from_slice(&self.pending);
        let mut detected = samples[HISTORY - HOP..HISTORY + HOP]
            .iter()
            .copied()
            .map(peak)
            .fold(0.0, f64::max);
        for kernel in &self.kernels {
            for center in HISTORY - HOP..HISTORY + HOP {
                detected = detected.max(peak(dot(kernel, &samples[center - 31..center + 33])));
            }
        }
        LIMIT / detected.max(LIMIT)
    }

    fn certify(&mut self, trial: [f64; DELAY]) {
        let delta: [Stereo; DELAY] = std::array::from_fn(|index| {
            self.pending[index].map(|v| v * (trial[index] - self.gains[index]))
        });
        let incumbent: [Stereo; DELAY] =
            std::array::from_fn(|index| self.pending[index].map(|v| v * self.gains[index]));
        let mut fraction = 1.0_f64;
        // Phase zero constrains exactly one sample and has no unknown contribution.
        for (index, &gain) in trial.iter().enumerate() {
            let sample_peak = peak(self.pending[index]);
            let from = sample_peak * self.gains[index];
            fraction = fraction.min(allowed(from, sample_peak * gain - from, LIMIT));
        }

        let mut window = [[0.0; 2]; HISTORY + DELAY];
        if !self.cached {
            window[..HISTORY].copy_from_slice(&self.history);
            window[HISTORY..].copy_from_slice(&incumbent);
        }
        for (phase, kernel) in self.kernels.iter().enumerate() {
            let rows = &mut self.rows[phase];
            let deltas = &mut self.deltas[phase];
            for (row, (sum, movement)) in rows.iter_mut().zip(deltas.iter_mut()).enumerate() {
                let end = row + 1;
                let first = end.saturating_sub(TAPS);
                let last = end.min(DELAY);
                let start_tap = TAPS + first - end;
                if self.cached {
                    let admitted = first.max(DELAY - HOP).min(last);
                    let tap = TAPS + admitted - end;
                    let added = dot(
                        &kernel[tap..tap + last - admitted],
                        &incumbent[admitted..last],
                    );
                    sum[0] += added[0];
                    sum[1] += added[1];
                } else {
                    let count = TAPS.min(HISTORY + DELAY - row);
                    *sum = dot(&kernel[..count], &window[row..row + count]);
                }
                *movement = dot(
                    &kernel[start_tap..start_tap + last - first],
                    &delta[first..last],
                );
                let budget = self.budgets[phase][row];
                fraction = fraction
                    .min(allowed(sum[0], movement[0], budget))
                    .min(allowed(sum[1], movement[1], budget));
            }
        }
        for (gain, trial) in self.gains.iter_mut().zip(trial) {
            *gain += fraction * (trial - *gain);
        }
        for (rows, deltas) in self.rows.iter_mut().zip(self.deltas.iter()) {
            for row in HOP..ROWS {
                rows[row - HOP] = [
                    rows[row][0] + fraction * deltas[row][0],
                    rows[row][1] + fraction * deltas[row][1],
                ];
            }
            rows[ROWS - HOP..].fill([0.0; 2]);
        }
        self.cached = true;
    }
}

fn peak(sample: Stereo) -> f64 {
    sample[0].abs().max(sample[1].abs())
}

fn dot(kernel: &[f64], samples: &[Stereo]) -> Stereo {
    let mut sums = [[0.0; 2]; 4];
    let (kernels, kernel_tail) = kernel.as_chunks::<4>();
    let (samples, sample_tail) = samples.as_chunks::<4>();
    // Independent accumulators let the compiler pipeline the dense FIR dot product.
    for (coefficients, frames) in kernels.iter().zip(samples) {
        for ((sum, &coefficient), &[left, right]) in sums.iter_mut().zip(coefficients).zip(frames) {
            sum[0] += coefficient * left;
            sum[1] += coefficient * right;
        }
    }
    let mut sum = [0, 1].map(|channel| sums.iter().map(|v| v[channel]).sum::<f64>());
    for (&coefficient, &[left, right]) in kernel_tail.iter().zip(sample_tail) {
        sum[0] += coefficient * left;
        sum[1] += coefficient * right;
    }
    sum
}

fn allowed(from: f64, change: f64, budget: f64) -> f64 {
    let target = from + change;
    if target > budget {
        ((budget - from) / change).clamp(0.0, 1.0)
    } else if target < -budget {
        ((-budget - from) / change).clamp(0.0, 1.0)
    } else {
        1.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn carried_plan_bounds_the_reconstructed_output_and_gain_slope() {
        let mut guard = Guard::new();
        let release = (-1.0_f64 / 48.0).exp();
        let mut state = 13_u32;
        let mut noise = || {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            f64::from(state) * (2.0 / f64::from(u32::MAX)) - 1.0
        };
        let input: Vec<_> = (0..4096)
            .map(|i| match i % 1024 {
                0..128 => [0.008; 2],
                128..512 => [(i as f64 * 2.99).sin().signum(), (i as f64 * 2.91).cos()],
                _ => [noise(), noise()],
            })
            .collect();
        let gains: Vec<_> = input
            .iter()
            .copied()
            .chain(std::iter::repeat_n([0.0; 2], DELAY + TAPS))
            .map(|sample| guard.tick(sample, release, true))
            .skip(DELAY)
            .collect();
        let max_step = (1.0 - guard.reserve) / ATTACK_FRAMES as f64;
        assert!(gains.iter().all(|&v| v >= guard.reserve && v <= 1.0));
        assert!(
            gains
                .windows(2)
                .all(|v| (v[0] - v[1]).abs() <= max_step + 1e-12)
        );

        // Scalar reference with explicit zero padding at both ends.
        let mut output = vec![[0.0; 2]; HISTORY];
        output.extend(
            input
                .iter()
                .zip(gains)
                .map(|(&v, gain)| v.map(|ch| ch * gain)),
        );
        output.extend(std::iter::repeat_n([0.0; 2], HISTORY));
        assert!(output.iter().all(|&v| peak(v) <= 0.98));
        for (row, samples) in output.windows(TAPS).enumerate() {
            for (phase, kernel) in guard.kernels.iter().enumerate() {
                let reconstructed = [0, 1].map(|ch| {
                    (0..TAPS)
                        .map(|tap| kernel[tap] * samples[tap][ch])
                        .sum::<f64>()
                });
                assert!(
                    peak(reconstructed) <= 0.98,
                    "row {row}, phase {phase}: {reconstructed:?}"
                );
            }
        }
    }
}
