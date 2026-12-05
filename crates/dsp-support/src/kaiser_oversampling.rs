//! Independent Kaiser-windowed sinc 2× FIR. No extracted reference coefficients/code.
#[derive(Clone)]
struct Fir<const N: usize> {
    taps: [f64; N],
    // Mirrored history keeps the convolution contiguous across the ring wrap.
    history: [[[f64; 2]; N]; 2],
    cursor: usize,
}
fn i0(x: f64) -> f64 {
    let mut sum = 1.;
    let mut term = 1.;
    for k in 1..=40 {
        term *= x * x / (4. * (k * k) as f64);
        sum += term;
        if term < sum * 1e-16 {
            break;
        }
    }
    sum
}
impl<const N: usize> Fir<N> {
    fn new(beta: f64) -> Self {
        let center = (N - 1) as f64 / 2.;
        let denom = i0(beta);
        let mut taps = std::array::from_fn(|i| {
            let d = i as f64 - center;
            let sinc = if d == 0. {
                0.5
            } else {
                (std::f64::consts::FRAC_PI_2 * d).sin() / (std::f64::consts::PI * d)
            };
            sinc * i0(beta * (1. - (d / center).powi(2)).max(0.).sqrt()) / denom
        });
        let total: f64 = taps.iter().sum();
        for tap in &mut taps {
            *tap /= total;
        }
        Self {
            taps,
            history: [[[0.; 2]; N]; 2],
            cursor: 0,
        }
    }
    fn push(&mut self, x: [f64; 2]) {
        self.history[0][self.cursor] = x;
        self.history[1][self.cursor] = x;
        self.cursor = (self.cursor + 1) % N;
    }
    fn convolve<const STRIDE: usize>(&self, phase: usize) -> [f64; 2] {
        let mut out = [0.; 2];
        let history = &self.history.as_flattened()[self.cursor..self.cursor + N];
        let taps = self.taps[phase..].iter().step_by(STRIDE);
        let frames = history.iter().rev().skip(phase).step_by(STRIDE);
        for (tap, frame) in taps.zip(frames) {
            for ch in 0..2 {
                out[ch] += tap * frame[ch];
            }
        }
        out
    }
    fn reset(&mut self) {
        self.history.fill([[0.; 2]; N]);
        self.cursor = 0;
    }
}
#[derive(Clone)]
pub struct Oversampling {
    up: Fir<119>,
    down: Fir<79>,
}
impl Default for Oversampling {
    fn default() -> Self {
        Self::new()
    }
}

impl Oversampling {
    pub fn new() -> Self {
        Self {
            up: Fir::new(8.6),
            down: Fir::new(7.5),
        }
    }
    pub fn up(&mut self, x: [f64; 2]) -> [[f64; 2]; 2] {
        // The unwritten phase always contains inserted zeros. Keep every
        // other coefficient, including tiny nonzero coefficients, in order.
        self.up.push(x.map(|v| 2. * v));
        let even = self.up.convolve::<2>(0);
        self.up.push([0.; 2]);
        [even, self.up.convolve::<2>(1)]
    }
    pub fn down(&mut self, x: [[f64; 2]; 2]) -> [f64; 2] {
        self.down.push(x[0]);
        let result = self.down.convolve::<1>(0);
        self.down.push(x[1]);
        result
    }
    pub fn reset(&mut self) {
        self.up.reset();
        self.down.reset();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct ReferenceFir<const N: usize> {
        taps: [f64; N],
        history: [[f64; 2]; N],
        cursor: usize,
    }

    impl<const N: usize> ReferenceFir<N> {
        fn new(taps: [f64; N]) -> Self {
            Self {
                taps,
                history: [[0.; 2]; N],
                cursor: 0,
            }
        }

        fn sample(&mut self, input: [f64; 2]) -> [f64; 2] {
            self.history[self.cursor] = input;
            let mut out = [0.; 2];
            for (index, tap) in self.taps.iter().enumerate() {
                let frame = self.history[(self.cursor + N - index) % N];
                for channel in 0..2 {
                    out[channel] += tap * frame[channel];
                }
            }
            self.cursor = (self.cursor + 1) % N;
            out
        }
    }

    #[test]
    fn oversampling_matches_wrapped_convolution_through_reset() {
        let mut oversampling = Oversampling::new();
        let mut up = ReferenceFir::new(oversampling.up.taps);
        let mut down = ReferenceFir::new(oversampling.down.taps);
        for index in 0..1500 {
            if index == 313 {
                oversampling.reset();
                up = ReferenceFir::new(up.taps);
                down = ReferenceFir::new(down.taps);
            }
            let input = if index % 127 == 0 {
                [-0., 0.]
            } else {
                [
                    (f64::from(index) * 0.17).sin(),
                    (f64::from(index) * 0.31).cos(),
                ]
            };
            let reference_up = [up.sample(input.map(|v| 2. * v)), up.sample([0.; 2])];
            let actual_up = oversampling.up(input);
            assert_eq!(
                actual_up.map(|x| x.map(f64::to_bits)),
                reference_up.map(|x| x.map(f64::to_bits))
            );
            let shaped = actual_up.map(|x| x.map(f64::tanh));
            let reference_down = down.sample(shaped[0]);
            down.sample(shaped[1]);
            assert_eq!(
                oversampling.down(shaped).map(f64::to_bits),
                reference_down.map(f64::to_bits)
            );
        }
    }
}
