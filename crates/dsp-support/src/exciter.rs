//! Oversampled harmonic residual for one stereo Exciter band.
use crate::{
    oversampling::Oversampling,
    waveshaping::{Shape, biased_tanh, shape},
};

use crate::filters::{
    eq3::MidShelf,
    parametric::{Filter, FilterParameters, Mode},
};

/// Select a shelf's contribution by removing its unity component. A fixed
/// boost of 2× makes the difference unity in the shelf's pass region.
#[derive(Clone)]
pub struct ExciterFocus {
    low: [Filter; 2],
    mid: MidShelf,
    high: [Filter; 2],
    frequency: f32,
    max_frequency: f32,
}

impl ExciterFocus {
    const Q: f32 = std::f32::consts::FRAC_1_SQRT_2;
    const SHELF_DB: f32 = 6.020_6;

    pub fn new(rate: u32, frequency: f32) -> Self {
        let max_frequency = (rate as f32 * 0.49).min(20_000.0);
        let frequency = frequency.min(max_frequency);
        let params = FilterParameters {
            sample_rate: f64::from(rate),
            cutoff: f64::from(frequency),
            q: f64::from(Self::Q),
            gain: 2.0,
        };
        Self {
            low: std::array::from_fn(|_| Filter::new(Mode::LowShelf, &params)),
            mid: MidShelf::new(rate),
            high: std::array::from_fn(|_| Filter::new(Mode::HighShelf, &params)),
            frequency,
            max_frequency,
        }
    }

    pub fn sample(
        &mut self,
        input: [f32; 2],
        frequency: f32,
        mid_edges: [f32; 2],
        weights: [f32; 4],
    ) -> [f32; 2] {
        let frequency = frequency.min(self.max_frequency);
        if self.frequency != frequency {
            for filter in self.low.iter_mut().chain(&mut self.high) {
                filter.configure([2.0, f64::from(frequency), f64::from(Self::Q)]);
            }
            self.frequency = frequency;
        }
        let [left, right] = mid_edges.map(|edge| [edge.min(self.max_frequency), Self::Q, 0.0, 1.0]);
        self.mid.configure(left, right, Self::SHELF_DB);
        let mid = self.mid.sample(input);
        std::array::from_fn(|ch| {
            let dry = input[ch];
            let low = self.low[ch].sample(dry);
            let high = self.high[ch].sample(dry);
            weights[0] * (low - dry)
                + weights[1] * (mid[ch] - dry)
                + weights[2] * (high - dry)
                + weights[3] * dry
        })
    }

    pub fn reset(&mut self) {
        for filter in self.low.iter_mut().chain(&mut self.high) {
            filter.reset();
        }
        self.mid.reset();
    }
}

#[derive(Clone)]
pub struct ExciterResidual {
    oversampling: Oversampling,

    tape: [f64; 2],
    dc_x: [f64; 2],
    dc_y: [f64; 2],
    tube_bias: f64,
    tube_slope: f64,
    tape_coefficient: f64,
    dc_coefficient: f64,
}

impl ExciterResidual {
    pub fn new(rate: u32) -> Self {
        let tube_bias = 0.35_f64.tanh();
        Self {
            oversampling: Oversampling::new(),

            tape: [0.0; 2],
            dc_x: [0.0; 2],
            dc_y: [0.0; 2],
            tube_bias,
            tube_slope: 1.0 - tube_bias.powi(2),
            tape_coefficient: 1.0
                - (-std::f64::consts::TAU * 8000.0 / (f64::from(rate) * 4.0)).exp(),
            dc_coefficient: (-std::f64::consts::TAU * 10.0 / (f64::from(rate) * 4.0)).exp(),
        }
    }

    pub fn reset(&mut self) {
        self.oversampling.reset();

        self.tape = [0.0; 2];
        self.dc_x = [0.0; 2];
        self.dc_y = [0.0; 2];
    }

    pub fn sample(&mut self, input: [f32; 2], drive: f64, w: [f64; 4]) -> [f64; 2] {
        self.oversampling.process(input, |up| {
            std::array::from_fn(|ch| {
                let x = up[ch] * drive;
                let mut value = 0.0;
                if w[0] > 0.0 {
                    value += w[0] * (shape(Shape::AnalogClip, x) / drive - up[ch]);
                }
                if w[1] > 0.0 {
                    // Shifted tanh is centered at zero with unity small-signal gain.
                    value += w[1]
                        * (biased_tanh(x, 0.35, self.tube_bias) / self.tube_slope / drive - up[ch]);
                }
                if w[2] > 0.0 {
                    let tape = x.tanh() / drive - up[ch];
                    self.tape[ch] += self.tape_coefficient * (tape - self.tape[ch]);
                    value += w[2] * self.tape[ch];
                } else {
                    self.tape[ch] *= 1.0 - self.tape_coefficient;
                }
                if w[3] > 0.0 {
                    value += w[3] * (shape(Shape::HardCurve, x) / drive - up[ch]);
                }
                // Remove DC introduced by asymmetric shaping on the residual path.
                let blocked = value - self.dc_x[ch] + self.dc_coefficient * self.dc_y[ch];
                self.dc_x[ch] = value;
                self.dc_y[ch] = blocked;
                blocked
            })
        })
    }
}
