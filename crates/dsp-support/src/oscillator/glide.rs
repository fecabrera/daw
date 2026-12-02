//! Fixed-duration pitch transitions in semitone space.

#[derive(Clone, Copy, Default)]
pub struct GlideTiming(u64);

impl GlideTiming {
    pub fn time(sample_rate_hz: u32, millis: u16) -> Self {
        if millis == 0 {
            return Self::default();
        }
        let frames = f64::from(sample_rate_hz) * f64::from(millis) / 1000.0;
        Self(frames.round().max(1.0) as u64)
    }

    pub fn start(self, interval: i16, age: u64) -> PitchGlide {
        let duration = self.0;
        if interval == 0 || age >= duration {
            return PitchGlide::default();
        }
        let log_ratio = f64::from(interval) / 12.0;
        let remaining = duration - age;
        PitchGlide {
            remaining,
            ratio: (log_ratio * (remaining as f64 / duration as f64)).exp2(),
            multiplier: (-log_ratio / duration as f64).exp2(),
        }
    }
}

#[derive(Clone, Copy, Default)]
pub struct PitchGlide {
    remaining: u64,
    ratio: f64,
    multiplier: f64,
}

impl PitchGlide {
    pub fn apply(&mut self, frequency: f32) -> f32 {
        if self.remaining == 0 {
            return frequency;
        }
        let previous = self.ratio;
        self.ratio *= self.multiplier;
        self.remaining -= 1;
        frequency * previous as f32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn time_fixes_duration_for_every_interval() {
        for rate in [44_100, 48_000, 88_200, 96_000, 176_400, 192_000] {
            let time = GlideTiming::time(rate, 100);
            let duration = u64::from(rate / 10);
            assert_eq!(time.start(-7, 0).remaining, duration);
            assert_eq!(time.start(12, 0).remaining, duration);
            assert_eq!(time.start(0, 0).apply(440.0), 440.0);
            assert_eq!(GlideTiming::time(rate, 0).start(12, 0).apply(440.0), 440.0);
            for interval in [-12, 12] {
                let expected_start = if interval < 0 { 220.0 } else { 880.0 };
                assert_eq!(time.start(interval, 0).apply(440.0), expected_start);
                let mut played = time.start(interval, 0);
                for _ in 0..duration / 2 {
                    played.apply(440.0);
                }
                let mut chased = time.start(interval, duration / 2);
                assert!((played.apply(440.0) - chased.apply(440.0)).abs() < 0.001);
                assert_eq!(time.start(interval, duration).apply(440.0), 440.0);
            }
        }
    }
}
