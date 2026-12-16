mod index;
pub use index::ModulationSourceIndex;
mod graph;
mod protocol;
mod runtime;
mod wet_output;
pub use graph::*;
pub use protocol::*;
pub use runtime::*;
pub use wet_output::WetOutput;

use crate::EnvelopeSettings;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EnvelopeMode {
    #[default]
    PerNote,
    Retrigger,
    Legato,
}
impl EnvelopeMode {
    pub const ALL: [Self; 3] = [Self::PerNote, Self::Retrigger, Self::Legato];
    pub fn label(self) -> &'static str {
        match self {
            Self::PerNote => "Per note",
            Self::Retrigger => "Retrigger",
            Self::Legato => "Legato",
        }
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EnvelopeInstance {
    pub id: Uuid,
    pub present: bool,
    pub enabled: bool,
    pub collapsed: bool,
    #[serde(default)]
    pub mode: EnvelopeMode,
    pub settings: EnvelopeSettings,
    #[serde(default)]
    pub modulation_open: bool,
    #[serde(default)]
    pub modulations: Vec<Modulation>,
}
impl Default for EnvelopeInstance {
    fn default() -> Self {
        Self {
            id: Uuid::new_v4(),
            present: true,
            enabled: true,
            collapsed: false,
            mode: EnvelopeMode::PerNote,
            settings: EnvelopeSettings::default(),
            modulation_open: false,
            modulations: Vec::new(),
        }
    }
}
impl EnvelopeInstance {
    pub fn valid(&self) -> bool {
        self.settings.valid() && crate::ModulationDestinationSettings::valid_modulations(self)
    }
}
/// Stable provider identity; the historical JSON key is retained for existing projects.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Hash)]
pub struct ModulationSourceId {
    pub layer: Uuid,
    #[serde(rename = "envelope", alias = "unit")]
    pub unit: Uuid,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModulationParameter {
    HostedValue,
    EnvelopeAttack,
    EnvelopeDecay,
    EnvelopeSustain,
    EnvelopeRelease,
    EnvelopeAttackCurve,
    EnvelopeDecayCurve,
    EnvelopeReleaseCurve,
    EnvelopeAttackNote,
    EnvelopeDecayNote,
    OttLowFrequency,
    OttHighFrequency,
    OttLowDepth,
    OttLowInput,
    OttLowOutput,
    OttLowAttack,
    OttLowRelease,
    OttMidDepth,
    OttMidInput,
    OttMidOutput,
    OttMidAttack,
    OttMidRelease,
    OttHighDepth,
    OttHighInput,
    OttHighOutput,
    OttHighAttack,
    OttHighRelease,

    Amplitude,
    Pitch,
    Frequency,
    Resonance,
    Level,
    DryWet,
    Volume,
    DriveGain,
    Tone,
    ColorStrength,
    ColorFrequency,
    AutoFilterStrength,
    AutoFilterSyncPhase,
    AutoFilterStereoPhase,
    LfoDepth,
    LfoRate,
    MacroValue,
    EqBandGain,
    EqBandFrequency,
    EqBandQ,
    EqLowGain,
    EqLowFrequency,
    EqLowQ,
    EqMidGain,
    EqHighGain,
    EqHighFrequency,
    EqHighQ,
    DirectionMixerDirection,
    DirectionMixerSpread,
    SaturatorDrive,
    ExciterGain,
    DriveInput,
    ChorusDelay,
    ChorusDepth,
    ChorusFeedback,
    ChorusRate,
    ChorusPhase,
    ChorusWidth,
    TransientAttack,
    TransientPump,
    TransientSustain,
    TransientSpeed,
    BitcrusherDrive,
    BitcrusherResolution,
    BitcrusherDownsampling,
    StereoSpreadLowerIntensity,
    StereoSpreadUpperIntensity,
    StereoSpreadLowerFrequency,
    StereoSpreadUpperFrequency,
    LimiterInput,
    LimiterRelease,
    LimiterLookahead,
    LimiterCeiling,
    SamplerGain,
    NoiseColor,
    NoiseWidth,
    NoiseLevel,
    GrainSize,
    GrainOverlap,
    GrainPosition,
    GrainSpeed,
    GrainPitch,
    GrainPositionJitter,
    GrainPitchJitter,
    GrainPan,

    OscillatorGain,
    CompressorThreshold,
    CompressorRatio,
    CompressorAttack,
    CompressorRelease,
    CompressorKnee,
    HarmonicInput,
    HarmonicDrive,
    HarmonicPush,
    HarmonicLimit,
    PlatePreDelay,
    PlateDecay,
    PlateHighPass,
    PlateLowPass,
    PlateDrive,
    ReverbWidth,
    AmbientDecay,
    AmbientBloom,
    AmbientTone,
    AmbientMotion,
    ShimmerSize,
    ShimmerPreDelay,
    ShimmerVowel,
    ShimmerVowelAmount,
    ShimmerAmount1,
    ShimmerAmount2,
    ShimmerRate,
    ShimmerDepth,
    ShimmerLowDamp,
    ShimmerHighDamp,
    OscillatorCents,
    OscillatorWidth,
    CompressorCurve,
}
impl ModulationParameter {
    pub const SHIMMER_REVERB: [Self; 12] = [
        Self::ShimmerSize,
        Self::ShimmerPreDelay,
        Self::ShimmerVowel,
        Self::ShimmerVowelAmount,
        Self::ShimmerAmount1,
        Self::ShimmerAmount2,
        Self::ShimmerRate,
        Self::ShimmerDepth,
        Self::ShimmerLowDamp,
        Self::ShimmerHighDamp,
        Self::Level,
        Self::DryWet,
    ];
    pub const PLATE_REVERB: [Self; 9] = [
        Self::PlatePreDelay,
        Self::PlateDecay,
        Self::PlateHighPass,
        Self::PlateLowPass,
        Self::PlateDrive,
        Self::ReverbWidth,
        Self::Level,
        Self::DryWet,
        Self::Tone,
    ];
    pub const AMBIENT_REVERB: [Self; 8] = [
        Self::AmbientDecay,
        Self::AmbientBloom,
        Self::AmbientTone,
        Self::AmbientMotion,
        Self::ReverbWidth,
        Self::Level,
        Self::DryWet,
        Self::PlateLowPass,
    ];
    pub const HARMONIC_LIFT: [Self; 6] = [
        Self::HarmonicInput,
        Self::HarmonicDrive,
        Self::HarmonicPush,
        Self::HarmonicLimit,
        Self::Level,
        Self::DryWet,
    ];
    pub const NOISE: [Self; 3] = [Self::NoiseColor, Self::NoiseWidth, Self::NoiseLevel];
    pub const EQ_BAND: [Self; 3] = [Self::EqBandGain, Self::EqBandFrequency, Self::EqBandQ];
    pub const GRANULIZER: [Self; 9] = [
        Self::SamplerGain,
        Self::GrainSize,
        Self::GrainOverlap,
        Self::GrainPosition,
        Self::GrainSpeed,
        Self::GrainPitch,
        Self::GrainPositionJitter,
        Self::GrainPitchJitter,
        Self::GrainPan,
    ];
    pub const DRIVE_V2: [Self; 7] = [
        Self::DriveInput,
        Self::DriveGain,
        Self::Tone,
        Self::ColorStrength,
        Self::ColorFrequency,
        Self::Level,
        Self::DryWet,
    ];
    pub const EXCITER: [Self; 3] = [Self::ExciterGain, Self::Level, Self::DryWet];
    pub const SATURATOR: [Self; 3] = [Self::SaturatorDrive, Self::Level, Self::DryWet];
    pub const OSCILLATOR: [Self; 4] = [
        Self::Pitch,
        Self::OscillatorGain,
        Self::OscillatorCents,
        Self::OscillatorWidth,
    ];
    pub const ENVELOPE: [Self; 9] = [
        Self::EnvelopeAttack,
        Self::EnvelopeDecay,
        Self::EnvelopeSustain,
        Self::EnvelopeRelease,
        Self::EnvelopeAttackCurve,
        Self::EnvelopeDecayCurve,
        Self::EnvelopeReleaseCurve,
        Self::EnvelopeAttackNote,
        Self::EnvelopeDecayNote,
    ];
    pub const CHORUS: [Self; 8] = [
        Self::ChorusDelay,
        Self::ChorusDepth,
        Self::ChorusFeedback,
        Self::ChorusRate,
        Self::ChorusPhase,
        Self::ChorusWidth,
        Self::Level,
        Self::DryWet,
    ];
    pub const TRANSIENT_SHAPER: [Self; 6] = [
        Self::TransientAttack,
        Self::TransientPump,
        Self::TransientSustain,
        Self::TransientSpeed,
        Self::Level,
        Self::DryWet,
    ];
    pub const BITCRUSHER: [Self; 5] = [
        Self::BitcrusherDrive,
        Self::BitcrusherResolution,
        Self::BitcrusherDownsampling,
        Self::Level,
        Self::DryWet,
    ];
    pub const STEREO_SPREAD: [Self; 4] = [
        Self::StereoSpreadLowerIntensity,
        Self::StereoSpreadUpperIntensity,
        Self::StereoSpreadLowerFrequency,
        Self::StereoSpreadUpperFrequency,
    ];
    pub const DIRECTION_MIXER: [Self; 2] =
        [Self::DirectionMixerDirection, Self::DirectionMixerSpread];
    /// Fixed OTT identities: crossovers, Low/Mid/High band controls, Level, Dry/Wet.
    pub const OTT: [Self; 19] = [
        Self::OttLowFrequency,
        Self::OttHighFrequency,
        Self::OttLowDepth,
        Self::OttLowInput,
        Self::OttLowOutput,
        Self::OttLowAttack,
        Self::OttLowRelease,
        Self::OttMidDepth,
        Self::OttMidInput,
        Self::OttMidOutput,
        Self::OttMidAttack,
        Self::OttMidRelease,
        Self::OttHighDepth,
        Self::OttHighInput,
        Self::OttHighOutput,
        Self::OttHighAttack,
        Self::OttHighRelease,
        Self::Level,
        Self::DryWet,
    ];
    /// Continuous Limiter controls in UI/telemetry order; mode and routing remain discrete.
    pub const LIMITER: [Self; 4] = [
        Self::LimiterInput,
        Self::LimiterRelease,
        Self::LimiterLookahead,
        Self::LimiterCeiling,
    ];
    /// Continuous Compressor controls, in UI/telemetry order. Detection remains discrete.
    pub const COMPRESSOR: [Self; 8] = [
        Self::CompressorThreshold,
        Self::CompressorRatio,
        Self::CompressorAttack,
        Self::CompressorRelease,
        Self::CompressorKnee,
        Self::Level,
        Self::DryWet,
        Self::CompressorCurve,
    ];
    /// Fixed band controls, in UI/telemetry order. Mid uses the outer boundaries and Q.
    pub const EQUALIZER: [Self; 7] = [
        Self::EqLowGain,
        Self::EqLowFrequency,
        Self::EqLowQ,
        Self::EqMidGain,
        Self::EqHighGain,
        Self::EqHighFrequency,
        Self::EqHighQ,
    ];
    pub const LFO: [Self; 2] = [Self::LfoDepth, Self::LfoRate];
    pub const DRIVE: [Self; 5] = [
        Self::Volume,
        Self::DriveGain,
        Self::Tone,
        Self::ColorStrength,
        Self::ColorFrequency,
    ];
    pub const AUTO_FILTER: [Self; 7] = [
        Self::Frequency,
        Self::Resonance,
        Self::Level,
        Self::DryWet,
        Self::AutoFilterStrength,
        Self::AutoFilterSyncPhase,
        Self::AutoFilterStereoPhase,
    ];
    pub const FILTER: [Self; 4] = [Self::Frequency, Self::Resonance, Self::Level, Self::DryWet];
    pub fn label(self) -> &'static str {
        match self {
            Self::HostedValue => "Value",
            Self::HarmonicInput => "Wet Input",
            Self::HarmonicDrive => "Drive",
            Self::HarmonicPush => "Push",
            Self::HarmonicLimit => "Limit Level",
            Self::PlatePreDelay => "Pre-delay",
            Self::PlateDecay => "Decay",
            Self::PlateHighPass => "High-pass",
            Self::PlateLowPass => "Low-pass",
            Self::PlateDrive => "Drive",
            Self::ReverbWidth => "Width",
            Self::AmbientDecay => "Decay",
            Self::AmbientBloom => "Bloom",
            Self::AmbientTone => "Frequency",
            Self::AmbientMotion => "Modulation",
            Self::ShimmerSize => "Size",
            Self::ShimmerPreDelay => "Pre-delay",
            Self::ShimmerVowel => "Position",
            Self::ShimmerVowelAmount => "Vowel Amount",
            Self::ShimmerAmount1 => "Shimmer 1 Amount",
            Self::ShimmerAmount2 => "Shimmer 2 Amount",
            Self::ShimmerRate => "Rate",
            Self::ShimmerDepth => "Depth",
            Self::ShimmerLowDamp => "Low Damp",
            Self::ShimmerHighDamp => "High Damp",
            Self::ChorusDelay => "Delay",
            Self::ChorusDepth => "Depth",
            Self::ChorusFeedback => "Feedback",
            Self::ChorusRate => "Rate",
            Self::ChorusPhase => "Stereo phase",
            Self::ChorusWidth => "Width",

            Self::EnvelopeAttack => "Attack time",
            Self::EnvelopeDecay => "Decay time",
            Self::EnvelopeSustain => "Sustain",
            Self::EnvelopeRelease => "Release time",
            Self::EnvelopeAttackCurve => "Attack curve",
            Self::EnvelopeDecayCurve => "Decay curve",
            Self::EnvelopeReleaseCurve => "Release curve",
            Self::EnvelopeAttackNote => "Attack · Note",
            Self::EnvelopeDecayNote => "Decay · Note",
            Self::OttLowFrequency => "Low · Frequency",
            Self::OttHighFrequency => "High · Frequency",
            Self::OttLowDepth => "Low · Depth",
            Self::OttLowInput => "Low · Input",
            Self::OttLowOutput => "Low · Output",
            Self::OttLowAttack => "Low · Attack",
            Self::OttLowRelease => "Low · Release",
            Self::OttMidDepth => "Mid · Depth",
            Self::OttMidInput => "Mid · Input",
            Self::OttMidOutput => "Mid · Output",
            Self::OttMidAttack => "Mid · Attack",
            Self::OttMidRelease => "Mid · Release",
            Self::OttHighDepth => "High · Depth",
            Self::OttHighInput => "High · Input",
            Self::OttHighOutput => "High · Output",
            Self::OttHighAttack => "High · Attack",
            Self::OttHighRelease => "High · Release",
            Self::DirectionMixerDirection => "Direction",
            Self::DirectionMixerSpread => "Spread",
            Self::DriveInput => "Input gain",
            Self::SaturatorDrive | Self::BitcrusherDrive => "Drive",
            Self::ExciterGain => "Gain",
            Self::TransientAttack => "Attack",
            Self::TransientPump => "Pump",
            Self::TransientSustain => "Sustain",
            Self::TransientSpeed => "Speed",
            Self::BitcrusherResolution => "Resolution",
            Self::BitcrusherDownsampling => "Downsampling",
            Self::StereoSpreadLowerIntensity => "Lower · Intensity",
            Self::StereoSpreadUpperIntensity => "Upper · Intensity",
            Self::StereoSpreadLowerFrequency => "Lower · Frequency",
            Self::StereoSpreadUpperFrequency => "Upper · Frequency",
            Self::LimiterInput => "Input",
            Self::LimiterRelease => "Release",
            Self::LimiterLookahead => "Lookahead",
            Self::LimiterCeiling => "Ceiling",
            Self::GrainSize => "Grain size",
            Self::GrainOverlap => "Overlap",
            Self::GrainPosition => "Position",
            Self::GrainSpeed => "Scan speed",
            Self::GrainPitch => "Pitch",
            Self::GrainPositionJitter => "Position jitter",
            Self::GrainPitchJitter => "Pitch jitter",
            Self::GrainPan => "Pan randomness",
            Self::SamplerGain | Self::OscillatorGain => "Gain",
            Self::NoiseColor => "Color",
            Self::NoiseWidth => "Width",
            Self::NoiseLevel => "Level",
            Self::CompressorThreshold => "Threshold",
            Self::CompressorRatio => "Ratio",
            Self::CompressorAttack => "Attack",
            Self::CompressorRelease => "Release",
            Self::CompressorKnee => "Knee",
            Self::CompressorCurve => "Curve",
            Self::EqBandGain => "Gain",
            Self::EqBandFrequency => "Frequency",
            Self::EqBandQ => "Q",
            Self::EqLowGain => "Low · Gain",
            Self::EqLowFrequency => "Low · Frequency",
            Self::EqLowQ => "Low · Q",
            Self::EqMidGain => "Mid · Gain",
            Self::EqHighGain => "High · Gain",
            Self::EqHighFrequency => "High · Frequency",
            Self::EqHighQ => "High · Q",
            Self::MacroValue => "Value",
            Self::AutoFilterStrength => "LFO strength",
            Self::AutoFilterSyncPhase => "LFO sync phase",
            Self::AutoFilterStereoPhase => "LFO stereo phase",
            Self::LfoDepth => "Depth",
            Self::LfoRate => "Rate",
            Self::Amplitude => "Amplitude",
            Self::OscillatorCents => "Cents",
            Self::OscillatorWidth => "Width",
            Self::Pitch => "Pitch",
            Self::Frequency => "Frequency",
            Self::Resonance => "Resonance",
            Self::Level => "Level",
            Self::DryWet => "Dry/Wet",
            Self::Volume => "Volume",
            Self::DriveGain => "Gain",
            Self::Tone => "Tone",
            Self::ColorStrength => "Color strength",
            Self::ColorFrequency => "Color frequency",
        }
    }
    pub fn limit(self) -> f32 {
        match self {
            Self::HostedValue => f32::MAX,
            Self::HarmonicInput | Self::HarmonicLimit => 24.0,
            Self::PlatePreDelay => 300.0,
            Self::PlateDecay => 6.0,
            Self::PlateHighPass => 6.0,
            Self::PlateLowPass => 6.0,
            Self::PlateDrive => 24.0,
            Self::ReverbWidth => 1.0,
            Self::AmbientDecay => 6.0,
            Self::AmbientBloom => 1.0,
            Self::AmbientTone => 1.0,
            Self::AmbientMotion => 1.0,
            Self::ShimmerSize => 1.0,
            Self::ShimmerPreDelay => 1000.0,
            Self::ShimmerVowel => 1.0,
            Self::ShimmerVowelAmount => 1.0,
            Self::ShimmerAmount1 => 1.0,
            Self::ShimmerAmount2 => 1.0,
            Self::ShimmerRate => 1.0,
            Self::ShimmerDepth => 1.0,
            Self::ShimmerLowDamp => 1.0,
            Self::ShimmerHighDamp => 1.0,
            Self::ChorusDelay => 25.0,
            Self::ChorusDepth => 1.0,
            Self::ChorusFeedback => 1.6,
            Self::ChorusRate => 6.0,
            Self::ChorusPhase => 180.0,
            Self::ChorusWidth => 2.0,

            Self::GrainSize => 490.0,
            Self::GrainOverlap => 7.75,
            Self::GrainSpeed => 4.0,
            Self::GrainPitch | Self::GrainPitchJitter => 48.0,
            Self::EnvelopeAttack | Self::EnvelopeDecay | Self::EnvelopeRelease => 6.0,
            Self::OttLowFrequency
            | Self::OttHighFrequency
            | Self::OttLowAttack
            | Self::OttLowRelease
            | Self::OttMidAttack
            | Self::OttMidRelease
            | Self::OttHighAttack
            | Self::OttHighRelease => 6.0,
            Self::OttLowDepth | Self::OttMidDepth | Self::OttHighDepth => 1.0,
            Self::OttLowInput
            | Self::OttLowOutput
            | Self::OttMidInput
            | Self::OttMidOutput
            | Self::OttHighInput
            | Self::OttHighOutput => 24.0,

            Self::LimiterInput | Self::LimiterCeiling => 24.0,
            Self::LimiterRelease => 6.0,
            Self::LimiterLookahead => 10.0,
            Self::SaturatorDrive => 36.0,
            Self::ExciterGain => 1.0,
            Self::TransientAttack | Self::TransientPump | Self::TransientSustain => 12.0,
            Self::TransientSpeed => 1.0,
            Self::BitcrusherDrive => 24.0,
            Self::BitcrusherResolution => 23.0,
            Self::BitcrusherDownsampling => 39.0,
            Self::DirectionMixerDirection
            | Self::AutoFilterSyncPhase
            | Self::AutoFilterStereoPhase => 180.0,
            Self::AutoFilterStrength => 6.0,
            Self::DirectionMixerSpread => 2.0,
            Self::StereoSpreadLowerFrequency | Self::StereoSpreadUpperFrequency => 6.0,
            Self::CompressorThreshold => 60.0,
            Self::CompressorRatio => 19.0,
            Self::CompressorKnee => 24.0,
            Self::CompressorCurve => 2.0,
            Self::CompressorAttack | Self::CompressorRelease => 6.0,
            Self::OscillatorCents | Self::OscillatorWidth => 100.0,
            Self::Pitch => 48.0,
            Self::Frequency
            | Self::LfoRate
            | Self::EqBandFrequency
            | Self::EqLowFrequency
            | Self::EqHighFrequency => 6.0,
            Self::ColorFrequency => 3.0,
            Self::Resonance | Self::EqBandQ | Self::EqLowQ | Self::EqHighQ => 10.0,
            Self::DriveInput
            | Self::OscillatorGain
            | Self::SamplerGain
            | Self::NoiseLevel
            | Self::Level
            | Self::Volume
            | Self::EqBandGain
            | Self::EqLowGain
            | Self::EqMidGain
            | Self::EqHighGain => 24.0,
            _ => 1.0,
        }
    }
    pub fn unit(self) -> &'static str {
        match self {
            Self::HarmonicInput | Self::HarmonicLimit => "dB",
            Self::PlatePreDelay => "ms",
            Self::PlateDecay => "oct",
            Self::PlateHighPass => "oct",
            Self::PlateLowPass => "oct",
            Self::PlateDrive => "%",
            Self::ReverbWidth => "%",
            Self::AmbientDecay => "oct",
            Self::AmbientBloom => "%",
            Self::AmbientTone => "%",
            Self::AmbientMotion => "%",
            Self::ShimmerSize => "%",
            Self::ShimmerPreDelay => "ms",
            Self::ShimmerVowel => "%",
            Self::ShimmerVowelAmount => "%",
            Self::ShimmerAmount1 => "%",
            Self::ShimmerAmount2 => "%",
            Self::ShimmerRate => "%",
            Self::ShimmerDepth => "%",
            Self::ShimmerLowDamp => "%",
            Self::ShimmerHighDamp => "%",
            Self::HarmonicDrive | Self::HarmonicPush => "%",
            Self::ChorusDelay => "ms",
            Self::ChorusDepth => "%",
            Self::ChorusFeedback => "%",
            Self::ChorusRate => "oct",
            Self::ChorusPhase => "°",
            Self::ChorusWidth => "%",

            Self::GrainSize => "ms",
            Self::GrainOverlap | Self::GrainSpeed => "×",
            Self::GrainPitch | Self::GrainPitchJitter => "semitones",
            Self::EnvelopeAttack | Self::EnvelopeDecay | Self::EnvelopeRelease => "oct",
            Self::OttLowFrequency
            | Self::OttHighFrequency
            | Self::OttLowAttack
            | Self::OttLowRelease
            | Self::OttMidAttack
            | Self::OttMidRelease
            | Self::OttHighAttack
            | Self::OttHighRelease => "oct",
            Self::OttLowDepth | Self::OttMidDepth | Self::OttHighDepth => "",
            Self::OttLowInput
            | Self::OttLowOutput
            | Self::OttMidInput
            | Self::OttMidOutput
            | Self::OttHighInput
            | Self::OttHighOutput => "dB",
            Self::LimiterInput | Self::LimiterCeiling => "dB",
            Self::LimiterRelease => "oct",
            Self::LimiterLookahead => "ms",
            Self::SaturatorDrive | Self::BitcrusherDrive => "dB",
            Self::ExciterGain => "%",
            Self::TransientAttack | Self::TransientPump | Self::TransientSustain => "dB",
            Self::TransientSpeed => "%",
            Self::BitcrusherResolution => "bits",
            Self::BitcrusherDownsampling => "×",
            Self::DirectionMixerDirection
            | Self::AutoFilterSyncPhase
            | Self::AutoFilterStereoPhase => "°",
            Self::AutoFilterStrength => "oct",
            Self::DirectionMixerSpread => "",
            Self::StereoSpreadLowerFrequency | Self::StereoSpreadUpperFrequency => "oct",
            Self::CompressorThreshold | Self::CompressorKnee => "dB",
            Self::CompressorRatio => ":1",
            Self::CompressorCurve => "%",
            Self::CompressorAttack | Self::CompressorRelease => "oct",
            Self::OscillatorCents => "cents",
            Self::OscillatorWidth => "%",
            Self::Pitch => "semitones",
            Self::Frequency
            | Self::ColorFrequency
            | Self::LfoRate
            | Self::EqBandFrequency
            | Self::EqLowFrequency
            | Self::EqHighFrequency => "oct",
            Self::Resonance | Self::EqBandQ | Self::EqLowQ | Self::EqHighQ => "Q",
            Self::DriveInput
            | Self::OscillatorGain
            | Self::SamplerGain
            | Self::NoiseLevel
            | Self::Level
            | Self::Volume
            | Self::EqBandGain
            | Self::EqLowGain
            | Self::EqMidGain
            | Self::EqHighGain => "dB",
            _ => "",
        }
    }
}
/// Optional instance identity for destinations that own repeated units.
pub type ModulationTargetId = Uuid;
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Modulation {
    pub id: Uuid,
    pub source: Option<ModulationSourceId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sidechain: Option<crate::AudioSidechain>,
    pub parameter: ModulationParameter,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<ModulationTargetId>,
    pub amount: f32,
    pub enabled: bool,
}
impl Modulation {
    pub fn new(parameter: ModulationParameter) -> Self {
        Self {
            id: Uuid::new_v4(),
            source: None,
            sidechain: None,
            parameter,
            target: None,
            amount: 0.0,
            enabled: true,
        }
    }
    pub fn valid(&self) -> bool {
        !self.id.is_nil()
            && self
                .sidechain
                .is_none_or(|s| self.source.is_none() && s.valid())
            && self.target.is_none_or(|id| !id.is_nil())
            && self.amount.is_finite()
            && self.amount.abs() <= self.parameter.limit()
            && self
                .source
                .is_none_or(|s| !s.layer.is_nil() && !s.unit.is_nil())
    }
    /// Sidechain providers retain route-local state and use the common source-slot resolver.
    pub fn effective_source(&self) -> Option<ModulationSourceId> {
        self.sidechain
            .map(|s| ModulationSourceId {
                layer: s.track,
                unit: self.id,
            })
            .or(self.source)
    }
}
pub fn valid_modulations(routes: &[Modulation], parameters: &[ModulationParameter]) -> bool {
    let mut ids = std::collections::HashSet::new();
    routes.iter().all(|r| {
        r.valid() && r.target.is_none() && parameters.contains(&r.parameter) && ids.insert(r.id)
    })
}
/// Validate repeated destinations without interpreting instance IDs as list positions.
pub fn valid_targeted_modulations(
    routes: &[Modulation],
    parameters: &[ModulationParameter],
    targets: &[ModulationTargetId],
) -> bool {
    valid_mixed_modulations(routes, parameters, targets, &[])
}
/// Validate repeated instance inputs alongside untargeted unit inputs in one route namespace.
pub fn valid_mixed_modulations(
    routes: &[Modulation],
    parameters: &[ModulationParameter],
    targets: &[ModulationTargetId],
    unit_parameters: &[ModulationParameter],
) -> bool {
    let mut ids = std::collections::HashSet::new();
    routes.iter().all(|r| {
        r.valid()
            && match r.target {
                Some(id) => parameters.contains(&r.parameter) && targets.contains(&id),
                None => unit_parameters.contains(&r.parameter),
            }
            && ids.insert(r.id)
    })
}
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct AmplitudeSettings {
    pub present: bool,
    pub enabled: bool,
    pub collapsed: bool,
    /// Saved visibility of this destination's modulation controls.
    #[serde(default)]
    pub modulation_open: bool,
    pub level: f32,
    pub modulations: Vec<Modulation>,
    /// A private per-note contour. Plain Amplitude leaves this empty.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contour: Option<crate::EnvelopeSettings>,
}
impl Default for AmplitudeSettings {
    fn default() -> Self {
        Self {
            present: false,
            enabled: true,
            collapsed: false,
            modulation_open: false,
            level: 1.0,
            modulations: Vec::new(),
            contour: None,
        }
    }
}
impl AmplitudeSettings {
    pub fn install(&mut self, with_contour: bool) {
        if self.contour.is_some() != with_contour {
            *self = Self {
                contour: with_contour.then(crate::EnvelopeSettings::default),
                ..Self::default()
            };
        }
        self.present = true;
    }

    pub fn valid(&self) -> bool {
        self.level.is_finite()
            && (0.0..=1.0).contains(&self.level)
            && self
                .contour
                .is_none_or(|contour| self.level == 1.0 && contour.valid())
            && crate::ModulationDestinationSettings::valid_modulations(self)
    }
}
// Decode old Level values before provider-aware migration. The legacy transfer
// could boost and multiplied the envelope by the base gain.
#[derive(Deserialize)]
pub(crate) struct SavedAmplitude {
    present: bool,
    enabled: bool,
    collapsed: bool,
    #[serde(default)]
    modulation_open: bool,
    #[serde(default, deserialize_with = "saved_level")]
    level: Option<f32>,
    #[serde(default, deserialize_with = "saved_level")]
    level_db: Option<f32>,
    modulations: Vec<Modulation>,
    #[serde(default)]
    contour: Option<crate::EnvelopeSettings>,
}

fn saved_level<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<f32>, D::Error> {
    f32::deserialize(d).map(Some)
}

impl SavedAmplitude {
    pub(crate) fn decode<E: serde::de::Error>(self) -> Result<(AmplitudeSettings, bool), E> {
        let (level, unboosted_legacy) = match (self.level, self.level_db) {
            (Some(level), None) => (level, false),
            (None, Some(db))
                if (crate::SILENT_GAIN_DB..=12.0).contains(&db)
                    && (self.contour.is_none() || db == 0.0) =>
            {
                (daw_dsp_support::gain::amplitude(db).min(1.0), db <= 0.0)
            }
            _ => return Err(E::custom("Expected one valid Amplitude Level field")),
        };
        let settings = AmplitudeSettings {
            present: self.present,
            enabled: self.enabled,
            collapsed: self.collapsed,
            modulation_open: self.modulation_open,
            level,
            modulations: self.modulations,
            contour: self.contour,
        };
        if !settings.valid() {
            return Err(E::custom("Invalid Amplitude settings or modulation routes"));
        }
        Ok((settings, unboosted_legacy))
    }
}

impl<'de> Deserialize<'de> for AmplitudeSettings {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        SavedAmplitude::deserialize(d)?
            .decode()
            .map(|(settings, _)| settings)
    }
}

/// Prepared control values are independent of DAW entities and can fan out without advancing DSP twice.
#[derive(Clone, Copy, Debug)]
pub struct ModulationValue {
    pub range: ModulationRange,
    pub behavior: ModulationBehavior,
    pub source: ModulationSourceId,
    pub value: f32,
    pub weight: f32,
    /// Shared-note release age. Hosts can retain only the last released voice's amplitude tail.
    pub release_age: Option<u64>,
}

#[cfg(test)]
mod tests;

impl ModulationValue {
    /// Only a note contour can carry the final released voice. Continuous sources never do.
    pub fn owns_release(&self, age: Option<u64>) -> bool {
        self.behavior == ModulationBehavior::Contour
            && self.release_age.is_some()
            && self.release_age == age
            && self.value > 0.0
            && self.weight > 0.0
    }
}

impl ModulationParameter {
    /// Translate source offsets to the display values used for the modulation arc.
    pub fn display_range(self, base: f32, offsets: [f32; 2]) -> [f32; 2] {
        match self {
            Self::HostedValue => offsets.map(|o| base + o),
            Self::ShimmerPreDelay => offsets.map(|o| (base + o).clamp(0.0, 1000.0)),
            Self::ShimmerSize
            | Self::ShimmerVowel
            | Self::ShimmerVowelAmount
            | Self::ShimmerAmount1
            | Self::ShimmerAmount2
            | Self::ShimmerRate
            | Self::ShimmerDepth
            | Self::ShimmerLowDamp
            | Self::ShimmerHighDamp => offsets.map(|o| (base + o).clamp(0.0, 1.0)),
            Self::EnvelopeAttack | Self::EnvelopeDecay | Self::EnvelopeRelease => {
                offsets.map(|o| (base * 2_f32.powf(o)).clamp(0.0, crate::MAX_ENVELOPE_TIME_MS))
            }
            Self::EnvelopeSustain
            | Self::EnvelopeAttackCurve
            | Self::EnvelopeDecayCurve
            | Self::EnvelopeReleaseCurve
            | Self::EnvelopeAttackNote
            | Self::EnvelopeDecayNote => offsets.map(|o| (base + o).clamp(0.0, 1.0)),
            Self::DirectionMixerDirection
            | Self::AutoFilterSyncPhase
            | Self::AutoFilterStereoPhase => offsets.map(|o| (base + o).clamp(-180.0, 180.0)),
            Self::AutoFilterStrength => offsets.map(|o| (base + o).clamp(0.0, 6.0)),
            Self::DirectionMixerSpread => offsets.map(|o| (base + o).clamp(0.0, 2.0)),
            Self::OttLowFrequency => offsets.map(|o| (base * 2.0_f32.powf(o)).clamp(20.0, 2000.0)),
            Self::OttHighFrequency => {
                offsets.map(|o| (base * 2.0_f32.powf(o)).clamp(200.0, 20_000.0))
            }
            Self::LimiterInput => offsets.map(|o| (base + o).clamp(-24.0, 24.0)),
            Self::GrainSize => offsets.map(|o| (base + o).clamp(10.0, 500.0)),
            Self::GrainOverlap => offsets.map(|o| (base + o).clamp(0.25, 8.0)),
            Self::GrainSpeed => offsets.map(|o| (base + o).clamp(-4.0, 4.0)),
            Self::GrainPitch => offsets.map(|o| (base + o).clamp(-48.0, 48.0)),
            Self::GrainPitchJitter => offsets.map(|o| (base + o).clamp(0.0, 48.0)),
            Self::GrainPosition | Self::GrainPositionJitter | Self::GrainPan => {
                offsets.map(|o| (base + o).clamp(0.0, 1.0))
            }
            Self::LimiterCeiling => offsets.map(|o| (base + o).clamp(-24.0, 0.0)),
            Self::LimiterRelease => offsets.map(|o| (base * 2.0_f32.powf(o)).clamp(1.0, 2000.0)),
            Self::LimiterLookahead => offsets.map(|o| (base + o).clamp(0.0, 10.0)),
            Self::HarmonicInput => offsets.map(|o| (base + o).clamp(-60.0, 12.0)),
            Self::HarmonicLimit => offsets.map(|o| (base + o).clamp(-24.0, 0.0)),
            Self::HarmonicDrive | Self::HarmonicPush => offsets.map(|o| (base + o).clamp(0.0, 1.0)),
            Self::CompressorThreshold => offsets.map(|o| (base + o).clamp(-60.0, 0.0)),
            Self::CompressorRatio => offsets.map(|o| (base + o).clamp(1.0, 20.0)),
            Self::CompressorKnee => offsets.map(|o| (base + o).clamp(0.0, 24.0)),
            Self::OttLowAttack
            | Self::OttMidAttack
            | Self::OttHighAttack
            | Self::CompressorAttack => offsets.map(|o| (base * 2.0_f32.powf(o)).clamp(0.1, 200.0)),
            Self::OttLowRelease
            | Self::OttMidRelease
            | Self::OttHighRelease
            | Self::CompressorRelease => {
                offsets.map(|o| (base * 2.0_f32.powf(o)).clamp(10.0, 2000.0))
            }
            Self::OttLowInput
            | Self::OttMidInput
            | Self::OttHighInput
            | Self::OttLowOutput
            | Self::OttMidOutput
            | Self::OttHighOutput
            | Self::EqBandGain
            | Self::EqLowGain
            | Self::EqMidGain
            | Self::EqHighGain => offsets.map(|o| (base + o).clamp(-24.0, 24.0)),
            Self::ExciterGain => offsets.map(|o| (base + o).clamp(-1.0, 1.0)),
            Self::SaturatorDrive => offsets.map(|o| (base + o).clamp(-36.0, 36.0)),
            Self::NoiseColor | Self::CompressorCurve => {
                offsets.map(|o| (base + o).clamp(-1.0, 1.0))
            }
            Self::NoiseWidth => offsets.map(|o| (base + o).clamp(0.0, 1.0)),
            Self::PlatePreDelay => offsets.map(|o| base + o.clamp(0.0, 300.0)),
            Self::PlateDecay => offsets.map(|o| base * 2.0_f32.powf(o).clamp(0.3, 15.0)),
            Self::PlateHighPass => offsets.map(|o| base * 2.0_f32.powf(o).clamp(20.0, 1000.0)),
            Self::PlateLowPass => offsets.map(|o| (base * 2.0_f32.powf(o)).clamp(500.0, 15000.0)),
            Self::PlateDrive => offsets.map(|o| (base + o.clamp(-24.0, 24.0)).clamp(0.0, 12.0)),
            Self::ReverbWidth => offsets.map(|o| base + o.clamp(0.0, 1.0)),
            Self::AmbientDecay => offsets.map(|o| base * 2.0_f32.powf(o).clamp(1.0, 60.0)),
            Self::AmbientBloom => offsets.map(|o| base + o.clamp(0.0, 1.0)),
            Self::AmbientTone => offsets.map(|o| base + o.clamp(0.0, 1.0)),
            Self::AmbientMotion => offsets.map(|o| base + o.clamp(0.0, 1.0)),
            Self::ChorusDelay => offsets.map(|o| (base + o).clamp(5.0, 30.0)),
            Self::ChorusDepth => offsets.map(|o| (base + o).clamp(0.0, 1.0)),
            Self::ChorusFeedback => offsets.map(|o| (base + o).clamp(-0.8, 0.8)),
            Self::ChorusRate => offsets.map(|o| (base * 2.0_f32.powf(o)).max(0.0)),
            Self::ChorusPhase => offsets.map(|o| (base + o).clamp(-180.0, 180.0)),
            Self::ChorusWidth => offsets.map(|o| (base + o).clamp(0.0, 2.0)),
            Self::TransientAttack | Self::TransientSustain => {
                offsets.map(|o| (base + o).clamp(-12.0, 12.0))
            }
            Self::TransientPump => offsets.map(|o| (base + o).clamp(0.0, 12.0)),
            Self::TransientSpeed => offsets.map(|o| (base + o).clamp(0.0, 1.0)),
            Self::BitcrusherDrive => offsets.map(|o| (base + o).clamp(0.0, 24.0)),
            Self::BitcrusherResolution => offsets.map(|o| (base + o).round().clamp(1.0, 24.0)),
            Self::BitcrusherDownsampling => offsets.map(|o| (base + o).round().clamp(1.0, 40.0)),
            Self::LfoRate => offsets.map(|o| (base * 2.0_f32.powf(o)).max(0.0)),
            Self::OscillatorCents => offsets.map(|o| (base + o).clamp(-100.0, 100.0)),
            Self::OscillatorWidth => offsets.map(|o| (base + o).clamp(0.0, 100.0)),
            Self::Pitch => offsets.map(|o| base + o.clamp(-96.0, 96.0)),
            Self::StereoSpreadLowerFrequency
            | Self::StereoSpreadUpperFrequency
            | Self::Frequency
            | Self::EqBandFrequency
            | Self::EqLowFrequency
            | Self::EqHighFrequency => {
                offsets.map(|o| (base * 2.0_f32.powf(o)).clamp(20.0, 20_000.0))
            }
            Self::ColorFrequency => offsets.map(|o| (base * 2.0_f32.powf(o)).clamp(250.0, 2000.0)),
            Self::Resonance | Self::EqBandQ | Self::EqLowQ | Self::EqHighQ => {
                offsets.map(|o| (base + o).clamp(0.1, 10.0))
            }
            Self::DriveInput
            | Self::OscillatorGain
            | Self::SamplerGain
            | Self::NoiseLevel
            | Self::Level
            | Self::Volume => {
                if base <= crate::SILENT_GAIN_DB {
                    [crate::SILENT_GAIN_DB; 2]
                } else {
                    offsets
                        .map(|o| (base + o.clamp(-96.0, 96.0)).clamp(crate::SILENT_GAIN_DB, 12.0))
                }
            }
            Self::StereoSpreadLowerIntensity | Self::StereoSpreadUpperIntensity => {
                offsets.map(|o| (base + o).clamp(-1.0, 1.0))
            }
            Self::Amplitude
            | Self::OttLowDepth
            | Self::OttMidDepth
            | Self::OttHighDepth
            | Self::MacroValue
            | Self::LfoDepth
            | Self::DryWet
            | Self::DriveGain
            | Self::Tone
            | Self::ColorStrength => offsets.map(|o| (base + o).clamp(0.0, 1.0)),
        }
    }
}
