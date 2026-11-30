//! A per-voice amplitude stage with additive modulation and note-gate bypass.
use daw_dsp_support::gain::{additive_voice_gain, voice_gain};
use daw_unit_core::ModulationRamp as Ramp;
use daw_unit_core::{AmplitudeSettings, ProcessingContext};
#[derive(Clone)]
pub struct Amplitude {
    level: Ramp,
    mix: Ramp,
    frames: u32,
    effective_gain: f32,
}
impl Amplitude {
    pub fn descriptor(&self) -> daw_unit_core::UnitDescriptor {
        daw_unit_core::UnitDescriptor {
            type_id: "daw.amplitude",
            name: "Amplitude",
            is_source: false,
            inputs: &[
                daw_unit_core::PortKind::MonoAudio,
                daw_unit_core::PortKind::Modulation,
            ],
            outputs: &[daw_unit_core::PortKind::MonoAudio],
        }
    }
    pub fn new(settings: &AmplitudeSettings, context: ProcessingContext) -> Self {
        Self {
            level: Ramp::new(settings.level),
            mix: Ramp::new(f32::from(settings.present && settings.enabled)),
            frames: (context.sample_rate_hz / 200).max(1),
            effective_gain: 0.0,
        }
    }
    pub fn set_settings(&mut self, settings: &AmplitudeSettings) {
        self.level.set(settings.level, self.frames);
        self.mix
            .set(f32::from(settings.present && settings.enabled), self.frames);
    }
    pub fn retarget(&mut self, next: &Self) {
        self.level.set(next.level.target(), self.frames);
        self.mix.set(next.mix.target(), self.frames);
    }
    /// The equivalent gain is now supplied by a different contour path.
    pub fn convert_contour(&mut self, next: &Self) {
        self.retarget(next);
        self.level.reset();
    }
    pub fn reset(&mut self) {
        self.level.reset();
        self.mix.reset();
        self.effective_gain = 0.0;
    }
    /// Last processed gain, including envelope, level smoothing and bypass crossfade.
    pub fn effective_gain(&self) -> f32 {
        self.effective_gain
    }
    /// True while the processor can contribute, including during its power ramp.
    pub fn shaping_active(&self) -> bool {
        self.mix.value() > 0.0 || self.mix.target() > 0.0
    }
    pub fn process(&mut self, input: f32, factor: f32, gate: f32) -> f32 {
        let level = self.level.next_value();
        let mix = self.mix.next_value();
        let shape = voice_gain(level, mix, factor, gate);
        self.effective_gain = shape;
        input * shape
    }
}
impl daw_unit_core::ModulationDestination for Amplitude {
    type Audio = f32;
    const MODULATION_PARAMETERS: &'static [daw_unit_core::ModulationParameter] =
        <AmplitudeSettings as daw_unit_core::ModulationDestinationSettings>::MODULATION_PARAMETERS;
    const MODULATION_SCOPE: daw_unit_core::ModulationScope = <daw_unit_core::AmplitudeSettings as daw_unit_core::ModulationDestinationSettings>::MODULATION_SCOPE;
    fn process_with_modulation(
        &mut self,
        input: f32,
        modulation: &daw_unit_core::ModulationInputs,
        context: daw_unit_core::ModulationContext,
    ) -> f32 {
        let offsets = modulation.amplitude();
        let level = self.level.next_value();
        let mix = self.mix.next_value();
        let gate = context.note_gate.clamp(0.0, 1.0);
        let gain = additive_voice_gain(level, offsets.total, offsets.contour, gate);
        self.effective_gain = voice_gain(1.0, mix, gain, gate);
        input * self.effective_gain
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn contour_tail_never_exceeds_the_additive_request() {
        let gain = additive_voice_gain;
        for gate in [0.0, 0.25, 1.0] {
            assert_eq!(gain(0.0, 0.0, 0.75, gate), 0.0);
            assert_eq!(gain(0.0, 0.375, 0.375, gate), 0.375);
        }
        assert_eq!(gain(0.25, 0.5, 0.0, 0.0), 0.0);
        assert_eq!(gain(0.25, 0.25, 0.125, 0.0), 0.125);
        assert_eq!(gain(0.5, -0.25, 0.375, 0.0), 0.25);
        assert_eq!(gain(0.75, 0.5, 0.0, 1.0), 1.0);
        assert_eq!(gain(0.25, -0.5, 0.0, 1.0), 0.0);
    }

    #[test]
    fn level_power_and_silence_follow_five_millisecond_ramps_and_reset_targets() {
        let mut settings = AmplitudeSettings {
            present: true,
            ..Default::default()
        };
        let mut amp = Amplitude::new(
            &settings,
            ProcessingContext {
                sample_rate_hz: 1000,
                max_block_frames: 32,
            },
        );
        assert_eq!(amp.process(1.0, 0.25, 1.0), 0.25);
        settings.enabled = false;
        amp.set_settings(&settings);
        let mut previous = 0.25;
        for _ in 0..5 {
            let sample = amp.process(1.0, 0.25, 1.0);
            assert!(sample >= previous && sample <= 1.0);
            previous = sample;
        }
        assert_eq!(previous, 1.0);
        settings.enabled = true;
        settings.level = 0.0;
        amp.set_settings(&settings);
        amp.reset();
        assert_eq!(amp.process(1.0, 1.0, 1.0), 0.0);
    }
}
