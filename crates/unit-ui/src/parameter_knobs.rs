//! One destination definition supplies normal controls and signed modulation amount controls.
use crate::knobs::{self, AmountMapping, KnobSpec};
use daw_unit_core::ModulationParameter as Parameter;

fn percentage(value: f32) -> String {
    format!("{:.0}%", value * 100.0)
}
fn percent(name: &'static str, reset: f32) -> KnobSpec {
    KnobSpec::new(name, 0.0..=1.0, reset, 0.01)
        .value_label(percentage)
        .format(percentage)
        .endpoint_labels("0", "100")
}
fn spread_intensity(name: &'static str) -> KnobSpec {
    KnobSpec::new(name, -1.0..=1.0, 0.0, 0.01)
        .centered(0.0)
        .bipolar()
        .value_label(percentage)
        .format(percentage)
        .endpoint_labels("−100", "+100")
}
fn frequency(name: &'static str, reset: f32) -> KnobSpec {
    KnobSpec::new(name, 20.0..=20_000.0, reset, 1.0)
        .scale(
            |v| (v / 20.0).log10() / 3.0,
            |p| 20.0 * 1000_f32.powf(p),
            |v, d| v * 2_f32.powf(d / 24.0),
        )
        .value_label(knobs::format_frequency)
        .format(knobs::format_frequency)
        .endpoint_labels("20", "20k")
}
fn eq_gain() -> KnobSpec {
    KnobSpec::new("EQ gain", -24.0..=24.0, 0.0, 0.1)
        .centered(0.0)
        .bipolar()
        .reference_step(6.0)
        .value_label(|v| format!("{v:.1} dB"))
        .format(|v| format!("{v:.1} dB"))
        .endpoint_labels("−24", "+24")
}
fn time(value: f32) -> String {
    if value < 10.0 {
        format!("{value:.1} ms")
    } else {
        format!("{value:.0} ms")
    }
}
fn compressor_time(attack: bool) -> KnobSpec {
    let spec = if attack {
        KnobSpec::new("Attack", 0.1..=200.0, 10.0, 0.1).scale(
            |v| (v / 0.1).ln() / 2000_f32.ln(),
            |p| 0.1 * 2000_f32.powf(p),
            |v, d| v * 2_f32.powf(d / 24.0),
        )
    } else {
        KnobSpec::new("Release", 10.0..=2000.0, 100.0, 0.1).scale(
            |v| (v / 10.0).ln() / 200_f32.ln(),
            |p| 10.0 * 200_f32.powf(p),
            |v, d| v * 2_f32.powf(d / 24.0),
        )
    };
    spec.value_label(time).format(time).endpoint_labels(
        if attack { "0.1" } else { "10" },
        if attack { "200" } else { "2k" },
    )
}
fn ott_frequency(low: bool) -> KnobSpec {
    let (name, min, max, reset) = if low {
        ("Low/Mid crossover", 20.0, 2000.0, 250.0)
    } else {
        ("Mid/High crossover", 200.0, 20_000.0, 2500.0)
    };
    KnobSpec::new(name, min..=max, reset, 1.0)
        .scale(
            if low {
                |v| (v / 20.0).log10() / 2.0
            } else {
                |v| (v / 200.0).log10() / 2.0
            },
            if low {
                |p| 20.0 * 100_f32.powf(p)
            } else {
                |p| 200.0 * 100_f32.powf(p)
            },
            |v, d| v * 2_f32.powf(d / 24.0),
        )
        .value_label(knobs::format_frequency)
        .format(knobs::format_frequency)
        .endpoint_labels(
            if low { "20" } else { "200" },
            if low { "2k" } else { "20k" },
        )
}
pub fn destination(parameter: Parameter) -> KnobSpec {
    match parameter {
        Parameter::HostedValue => KnobSpec::new("Value", 0.0..=1.0, 0.0, 0.01),
        Parameter::ShimmerSize => percent("Size", 0.75),
        Parameter::ShimmerVowel => percent("Position", 0.0),
        Parameter::ShimmerVowelAmount => percent("Amount", 0.0),
        Parameter::ShimmerAmount1 => percent("Amount", 0.0),
        Parameter::ShimmerAmount2 => percent("Amount", 0.0),
        Parameter::ShimmerRate => percent("Rate", 0.390625),
        Parameter::ShimmerDepth => percent("Depth", 0.429688),
        Parameter::ShimmerLowDamp => percent("Low Damp", 0.0),
        Parameter::ShimmerHighDamp => percent("High Damp", 0.0),
        Parameter::ShimmerPreDelay => KnobSpec::new("Pre-delay", 0.0..=1000.0, 0.0, 1.0)
            .value_label(time)
            .format(time)
            .endpoint_labels("0", "1k"),
        Parameter::HarmonicInput => KnobSpec::new("Wet Input", -60.0..=12.0, 0.0, 0.1)
            .value_label(|v| format!("{v:.1} dB"))
            .format(|v| format!("{v:.1} dB"))
            .endpoint_labels("−60", "+12"),
        Parameter::HarmonicLimit => KnobSpec::new("Limit Level", -24.0..=0.0, 0.0, 0.1)
            .value_label(|v| format!("{v:.1} dB"))
            .format(|v| format!("{v:.1} dB"))
            .endpoint_labels("−24", "0"),
        Parameter::HarmonicDrive => percent("Drive", 0.0),
        Parameter::HarmonicPush => percent("Push", 0.0),
        Parameter::ChorusDelay => KnobSpec::new("Delay", 5.0..=30.0, 15.0, 0.1)
            .value_label(|v| format!("{v:.1} ms"))
            .format(|v| format!("{v:.1} ms"))
            .endpoint_labels("5", "30"),
        Parameter::PlatePreDelay => KnobSpec::new("Pre-delay", 0.0..=300.0, 0.0, 0.1)
            .value_label(time)
            .format(time),
        Parameter::PlateDecay => KnobSpec::new("Decay", 0.3..=15.0, 3.0, 1.0 / 24.0)
            .scale(
                |v| (v / 0.3).ln() / (50.0_f32).ln(),
                |p| 0.3 * (50.0_f32).powf(p),
                |v, d| v * 2.0_f32.powf(d),
            )
            .value_label(|v| format!("{v:.2} s"))
            .format(|v| format!("{v:.2} s")),
        Parameter::PlateHighPass => KnobSpec::new("High-pass", 20.0..=1000.0, 20.0, 1.0 / 24.0)
            .scale(
                |v| (v / 20.0).ln() / (50.0_f32).ln(),
                |p| 20.0 * (50.0_f32).powf(p),
                |v, d| v * 2.0_f32.powf(d),
            )
            .value_label(knobs::format_frequency)
            .format(knobs::format_frequency)
            .endpoint_labels("20", "1k"),
        Parameter::PlateLowPass => KnobSpec::new("Low-pass", 500.0..=15000.0, 15000.0, 1.0 / 24.0)
            .scale(
                |v| (v / 500.0).ln() / (30.0_f32).ln(),
                |p| 500.0 * (30.0_f32).powf(p),
                |v, d| v * 2.0_f32.powf(d),
            )
            .value_label(knobs::format_frequency)
            .format(knobs::format_frequency)
            .endpoint_labels("500", "15k"),
        Parameter::PlateDrive => KnobSpec::new("Drive", 0.0..=12.0, 2.4, 0.12)
            .value_label(|v| format!("{:.0}%", v / 12.0 * 100.0))
            .format(|v| format!("{:.0}%", v / 12.0 * 100.0))
            .endpoint_labels("0", "100"),
        Parameter::ReverbWidth => KnobSpec::new("Width", 0.0..=1.0, 1.0, 0.01)
            .value_label(|v| format!("{:.0}%", v * 100.0))
            .format(|v| format!("{:.0}%", v * 100.0)),
        Parameter::AmbientDecay => KnobSpec::new("Decay", 1.0..=60.0, 7.5, 1.0 / 24.0)
            .scale(
                |v| (v / 1.0).ln() / (60.0_f32).ln(),
                |p| 1.0 * (60.0_f32).powf(p),
                |v, d| v * 2.0_f32.powf(d),
            )
            .value_label(|v| format!("{v:.2} s"))
            .format(|v| format!("{v:.2} s")),
        Parameter::AmbientBloom => KnobSpec::new("Bloom", 0.0..=1.0, 0.5, 0.01)
            .value_label(|v| format!("{:.0}%", v * 100.0))
            .format(|v| format!("{:.0}%", v * 100.0)),
        // Keep the persisted Tone value normalized while presenting its cutoff in Hz.
        Parameter::AmbientTone => KnobSpec::new("Frequency", 0.0..=1.0, 0.5, 1.0)
            .scale(
                |v| ((20.0 + 100.0 * v) / 20.0).ln() / 6.0_f32.ln(),
                |p| (20.0 * 6.0_f32.powf(p) - 20.0) / 100.0,
                |v, d| ((20.0 + 100.0 * v) * 2.0_f32.powf(d / 24.0) - 20.0) / 100.0,
            )
            .value_label(|v| knobs::format_frequency(20.0 + 100.0 * v))
            .format(|v| knobs::format_frequency(20.0 + 100.0 * v))
            .endpoint_labels("20", "120"),
        Parameter::AmbientMotion => KnobSpec::new("Modulation", 0.0..=1.0, 0.4975, 0.01)
            .value_label(|v| format!("{:.0}%", v * 100.0))
            .format(|v| format!("{:.0}%", v * 100.0)),
        Parameter::ChorusDepth => percent("Depth", 0.25),
        Parameter::ChorusFeedback => KnobSpec::new("Feedback", -0.8..=0.8, 0.0, 0.01)
            .centered(0.0)
            .value_label(|v| format!("{:.0}%", v * 100.0))
            .format(|v| format!("{:.0}%", v * 100.0))
            .endpoint_labels("−80", "+80"),
        Parameter::ChorusRate => KnobSpec::new("Rate", 0.05..=10.0, 0.8, 1.0 / 24.0)
            .scale(
                |v| (v / 0.05).ln() / (200.0_f32).ln(),
                |p| 0.05 * 200.0_f32.powf(p),
                |v, d| v * 2.0_f32.powf(d),
            )
            .value_label(|v| format!("{v:.2} Hz"))
            .format(|v| format!("{v:.2} Hz"))
            .endpoint_labels("0.05", "10"),
        Parameter::ChorusPhase => KnobSpec::new("Stereo phase", -180.0..=180.0, 90.0, 1.0)
            .centered(0.0)
            .value_label(|v| format!("{v:.0}°"))
            .format(|v| format!("{v:.0}°"))
            .endpoint_labels("−180", "+180"),
        Parameter::ChorusWidth => KnobSpec::new("Width", 0.0..=2.0, 1.0, 0.01)
            .value_label(|v| format!("{:.0}%", v * 100.0))
            .format(|v| format!("{:.0}%", v * 100.0))
            .endpoint_labels("0", "200"),

        Parameter::GrainSize => KnobSpec::new("Grain size", 10.0..=500.0, 80.0, 1.0)
            .value_label(time)
            .format(time)
            .endpoint_labels("10", "500"),
        Parameter::GrainOverlap => KnobSpec::new("Overlap", 0.25..=8.0, 4.0, 0.05)
            .value_label(|v| format!("{v:.2}×"))
            .format(|v| format!("{v:.2}×"))
            .endpoint_labels("0.25", "8"),
        Parameter::GrainPosition => percent("Position", 0.0),
        Parameter::GrainSpeed => KnobSpec::new("Scan speed", -4.0..=4.0, 1.0, 0.01)
            .centered(0.0)
            .bipolar()
            .value_label(|v| format!("{v:.2}×"))
            .format(|v| format!("{v:.2}×"))
            .endpoint_labels("−4", "+4"),
        Parameter::GrainPitch => KnobSpec::new("Grain pitch", -48.0..=48.0, 0.0, 0.1)
            .centered(0.0)
            .bipolar()
            .value_label(|v| format!("{v:+.1} st"))
            .format(|v| format!("{v:+.1} st"))
            .endpoint_labels("−48", "+48"),
        Parameter::GrainPositionJitter => percent("Position jitter", 0.0),
        Parameter::GrainPitchJitter => KnobSpec::new("Pitch jitter", 0.0..=48.0, 0.0, 0.1)
            .value_label(|v| format!("±{v:.1} st"))
            .format(|v| format!("±{v:.1} st"))
            .endpoint_labels("0", "48"),
        Parameter::GrainPan => percent("Pan randomness", 0.0),
        Parameter::EnvelopeAttack => knobs::envelope_time_spec("Attack time", 5.0),
        Parameter::EnvelopeDecay => knobs::envelope_time_spec("Decay time", 100.0),
        Parameter::EnvelopeRelease => knobs::envelope_time_spec("Release time", 200.0),
        Parameter::EnvelopeSustain => percent("Sustain level", 0.8).endpoint_labels("0%", "100%"),
        Parameter::EnvelopeAttackCurve
        | Parameter::EnvelopeDecayCurve
        | Parameter::EnvelopeReleaseCurve => {
            percent("Curve amount", 0.5).endpoint_labels("0%", "100%")
        }
        Parameter::EnvelopeAttackNote => {
            percent("Attack note duration", 1.0).endpoint_labels("0%", "100%")
        }
        Parameter::EnvelopeDecayNote => {
            percent("Decay note duration", 0.0).endpoint_labels("0%", "100%")
        }

        Parameter::ExciterGain => KnobSpec::new("Gain", -1.0..=1.0, 0.0, 0.01)
            .centered(0.0)
            .bipolar()
            .value_label(|v| format!("{:+.0}%", v * 100.0))
            .format(|v| format!("{:+.0}%", v * 100.0))
            .endpoint_labels("−100%", "+100%"),
        Parameter::SaturatorDrive => KnobSpec::new("Drive", -36.0..=36.0, 0.0, 0.1)
            .centered(0.0)
            .bipolar()
            .reference_step(6.0)
            .value_label(|v| format!("{v:.1} dB"))
            .format(|v| format!("{v:.1} dB"))
            .endpoint_labels("−36", "+36"),
        Parameter::TransientAttack | Parameter::TransientSustain => {
            KnobSpec::new(parameter.label(), -12.0..=12.0, 0.0, 0.1)
                .centered(0.0)
                .bipolar()
                .value_label(|v| format!("{v:+.1} dB"))
                .format(|v| format!("{v:+.1} dB"))
                .endpoint_labels("−12", "+12")
        }
        Parameter::TransientPump => KnobSpec::new("Pump", 0.0..=12.0, 0.0, 0.1)
            .value_label(|v| format!("{v:.1} dB"))
            .format(|v| format!("{v:.1} dB"))
            .endpoint_labels("0", "+12"),
        Parameter::TransientSpeed => percent("Speed", 0.5),
        Parameter::BitcrusherDrive => KnobSpec::new("Drive", 0.0..=24.0, 0.0, 0.1)
            .reference_step(6.0)
            .value_label(|v| format!("{v:.1} dB"))
            .format(|v| format!("{v:.1} dB"))
            .endpoint_labels("0", "+24"),
        Parameter::BitcrusherResolution => KnobSpec::new("Resolution", 1.0..=24.0, 24.0, 1.0)
            .stepped(1.0)
            .reference_step(4.0)
            .value_label(|v| format!("{v:.0} bit"))
            .format(|v| format!("{v:.0} bit"))
            .endpoint_labels("1", "24"),
        Parameter::BitcrusherDownsampling => KnobSpec::new("Downsampling", 1.0..=40.0, 1.0, 1.0)
            .stepped(1.0)
            .reference_step(5.0)
            .value_label(|v| format!("{v:.0}×"))
            .format(|v| format!("{v:.0}×"))
            .endpoint_labels("1", "40"),
        Parameter::StereoSpreadLowerIntensity => spread_intensity("Lower intensity"),
        Parameter::StereoSpreadUpperIntensity => spread_intensity("Upper intensity"),
        Parameter::StereoSpreadLowerFrequency => frequency("Lower frequency", 20.0),
        Parameter::StereoSpreadUpperFrequency => frequency("Upper frequency", 20_000.0),
        Parameter::DirectionMixerDirection => crate::lfo_controls::phase_spec("Direction"),
        Parameter::DirectionMixerSpread => KnobSpec::new("Spread", 0.0..=2.0, 1.0, 0.01)
            .centered(1.0)
            .value_label(|v| format!("{v:.2}"))
            .format(|v| format!("{v:.2}"))
            .endpoint_labels("0", "2"),
        Parameter::OttLowFrequency => ott_frequency(true),
        Parameter::OttHighFrequency => ott_frequency(false),
        Parameter::OttLowDepth | Parameter::OttMidDepth | Parameter::OttHighDepth => {
            percent("Compression depth", 1.0)
        }
        Parameter::OttLowInput | Parameter::OttMidInput | Parameter::OttHighInput => {
            KnobSpec::new("Band input", -24.0..=24.0, 0.0, 0.1)
                .centered(0.0)
                .bipolar()
                .value_label(|v| format!("{v:.1} dB"))
                .format(|v| format!("{v:.1} dB"))
                .endpoint_labels("−24", "+24")
        }
        Parameter::OttLowOutput | Parameter::OttMidOutput | Parameter::OttHighOutput => {
            KnobSpec::new("Band output", -24.0..=24.0, 0.0, 0.1)
                .centered(0.0)
                .bipolar()
                .value_label(|v| format!("{v:.1} dB"))
                .format(|v| format!("{v:.1} dB"))
                .endpoint_labels("−24", "+24")
        }
        Parameter::OttLowAttack | Parameter::OttMidAttack | Parameter::OttHighAttack => {
            compressor_time(true)
        }
        Parameter::OttLowRelease | Parameter::OttMidRelease | Parameter::OttHighRelease => {
            compressor_time(false)
        }

        Parameter::LimiterInput => KnobSpec::new("Limiter input", -24.0..=24.0, 0.0, 0.1)
            .reference_step(6.0)
            .value_label(|v| format!("{v:.1} dB"))
            .format(|v| format!("{v:.1} dB"))
            .endpoint_labels("−24", "+24"),
        Parameter::LimiterRelease => KnobSpec::new("Release", 1.0..=2000.0, 100.0, 0.1)
            .scale(
                |v| v.ln() / 2000_f32.ln(),
                |p| 2000_f32.powf(p),
                |v, d| v * 2_f32.powf(d / 24.0),
            )
            .value_label(time)
            .format(time)
            .endpoint_labels("1", "2k"),
        Parameter::LimiterLookahead => KnobSpec::new("Lookahead", 0.0..=10.0, 1.0, 0.1)
            .value_label(time)
            .format(time)
            .endpoint_labels("0", "10"),
        Parameter::LimiterCeiling => KnobSpec::new("Ceiling", -24.0..=0.0, -1.0, 0.1)
            .value_label(|v| format!("{v:.1} dB"))
            .format(|v| format!("{v:.1} dB"))
            .endpoint_labels("−24", "0"),
        Parameter::CompressorThreshold => KnobSpec::new("Threshold", -60.0..=0.0, -18.0, 0.1)
            .value_label(|v| format!("{v:.1} dB"))
            .format(|v| format!("{v:.1} dBFS"))
            .endpoint_labels("−60", "0"),
        Parameter::CompressorRatio => KnobSpec::new("Ratio", 1.0..=20.0, 4.0, 0.1)
            .value_label(|v| format!("{v:.1}:1"))
            .format(|v| format!("{v:.1}:1"))
            .endpoint_labels("1:1", "20:1"),
        Parameter::CompressorCurve => spread_intensity("Curve").endpoint_labels("Exp", "Log"),
        Parameter::CompressorAttack => compressor_time(true),
        Parameter::CompressorRelease => compressor_time(false),
        Parameter::CompressorKnee => KnobSpec::new("Knee", 0.0..=24.0, 6.0, 0.1)
            .value_label(|v| format!("{v:.1} dB"))
            .format(|v| format!("{v:.1} dB"))
            .endpoint_labels("0", "24"),
        Parameter::MacroValue => percent("Macro value", 0.0),
        Parameter::AutoFilterStrength => KnobSpec::new("LFO strength", 0.0..=6.0, 1.0, 0.1)
            .reference_step(1.0)
            .value_label(|v| format!("{v:.1} oct"))
            .format(|v| format!("{v:.1} oct"))
            .endpoint_labels("0", "6"),
        Parameter::AutoFilterSyncPhase | Parameter::AutoFilterStereoPhase => {
            crate::lfo_controls::phase_spec(parameter.label())
        }
        Parameter::LfoDepth => percent("LFO depth", 1.0),
        Parameter::LfoRate => KnobSpec::new("LFO rate", 0.01..=20.0, 2.0, 0.01)
            .scale(
                |v| (v / 0.01).ln() / 2000_f32.ln(),
                |p| 0.01 * 2000_f32.powf(p),
                |v, d| v * 2_f32.powf(d / 24.0),
            )
            .value_label(|v| format!("{v:.2} Hz"))
            .format(|v| format!("{v:.2} Hz"))
            .endpoint_labels("0.01", "20"),
        Parameter::Pitch => knobs::pitch_spec(),
        Parameter::Amplitude => percent("Level", 1.0),
        Parameter::OscillatorCents => knobs::cents_spec(),
        Parameter::OscillatorWidth => KnobSpec::new("Unison width", 0.0..=100.0, 100.0, 1.0)
            .value_label(|v| format!("{v:.0}%"))
            .format(|v| format!("{v:.0}%")),
        Parameter::OscillatorGain => knobs::marked_gain_spec().named("Oscillator gain"),
        Parameter::SamplerGain => knobs::marked_gain_spec().named("Gain"),
        Parameter::NoiseLevel => knobs::marked_gain_spec()
            .named("Noise level")
            .reset_to(-12.0),
        Parameter::NoiseWidth => percent("Width", 0.0),
        Parameter::NoiseColor => KnobSpec::new("Color", -1.0..=1.0, 0.0, 0.01)
            .value_label(|v| format!("{:+.0}%", v * 100.0))
            .format(|v| format!("{:+.0}%", v * 100.0))
            .endpoint_labels("Dark", "Bright"),
        Parameter::Level => knobs::marked_gain_spec().named("Filter output level"),
        Parameter::Volume => knobs::marked_gain_spec().named("Drive volume"),
        Parameter::DriveInput => knobs::marked_gain_spec().named("Input gain"),
        Parameter::Frequency => frequency("Filter frequency", 1000.0),
        Parameter::EqBandFrequency => frequency(parameter.label(), 1000.0),
        Parameter::EqLowFrequency => frequency(parameter.label(), 250.0),
        Parameter::EqHighFrequency => frequency(parameter.label(), 2500.0),
        Parameter::EqBandGain
        | Parameter::EqLowGain
        | Parameter::EqMidGain
        | Parameter::EqHighGain => eq_gain().named(parameter.label()),
        Parameter::EqBandQ | Parameter::EqLowQ | Parameter::EqHighQ => {
            destination(Parameter::Resonance).named(parameter.label())
        }
        Parameter::ColorFrequency => KnobSpec::new("Color frequency", 250.0..=2000.0, 750.0, 1.0)
            .scale(
                |v| (v / 250.0).log2() / 3.0,
                |p| 250.0 * 8_f32.powf(p),
                |v, d| v * 2_f32.powf(d / 24.0),
            )
            .value_label(knobs::format_frequency)
            .format(knobs::format_frequency)
            .endpoint_labels("250", "2k"),
        Parameter::Resonance => KnobSpec::new(
            "Resonance",
            0.1..=10.0,
            std::f32::consts::FRAC_1_SQRT_2,
            0.01,
        )
        .scale(
            |v| (v / 0.1).log10() / 2.0,
            |p| 0.1 * 100_f32.powf(p),
            |v, d| v * 2_f32.powf(d / 24.0),
        )
        .value_label(|v| format!("Q {v:.2}"))
        .format(|v| format!("Q {v:.2}"))
        .endpoint_labels("0.1", "10"),
        Parameter::DryWet => percent("Dry/wet", 1.0).endpoint_labels("Dry", "Wet"),
        Parameter::DriveGain => percent("Drive gain", 0.2),
        Parameter::Tone => percent("Drive tone", 0.5)
            .centered(0.5)
            .bipolar()
            .endpoint_labels("−", "+"),
        Parameter::ColorStrength => percent("Color strength", 0.5),
    }
}
fn signed_percent(value: f32) -> String {
    format!("{:+.0}%", value * 100.0)
}
fn signed_db(value: f32) -> String {
    format!("{value:+.1} dB")
}
fn signed_octaves(value: f32) -> String {
    format!("{value:+.2} oct")
}
// Presentation only: routes and the shared amount adapter retain logarithmic offsets.
fn time_multiplier(value: f32) -> String {
    let ratio = 2.0_f32.powf(value);
    let text = if ratio < 1.0 {
        format!("{ratio:.6}")
    } else {
        format!("{ratio:.2}")
    };
    format!("×{}", text.trim_end_matches('0').trim_end_matches('.'))
}
pub fn format_amount(parameter: Parameter, value: f32) -> String {
    match parameter {
        Parameter::EnvelopeAttack | Parameter::EnvelopeDecay | Parameter::EnvelopeRelease => {
            time_multiplier(value)
        }
        _ => format!("{value:+.2} {}", parameter.unit()),
    }
}
fn signed_q(value: f32) -> String {
    format!("Q {value:+.2}")
}
fn signed_pitch(value: f32) -> String {
    if value.fract() == 0.0 {
        format!("{value:+.0}")
    } else {
        format!("{value:+.2}")
    }
}
pub fn amount(parameter: Parameter) -> KnobSpec {
    let (mapping, format, endpoints): (AmountMapping, fn(f32) -> String, [&str; 2]) =
        match parameter {
            Parameter::HostedValue => (
                AmountMapping::Offset {
                    origin: 0.0,
                    direction: 1.0,
                },
                |v| format!("{v:+.3}"),
                ["−1", "+1"],
            ),
            Parameter::ChorusDelay => (
                AmountMapping::Offset {
                    origin: 5.0,
                    direction: 1.0,
                },
                |v| format!("{v:+.1} ms"),
                ["−25", "+25"],
            ),
            Parameter::ShimmerPreDelay => (
                AmountMapping::Offset {
                    origin: 0.0,
                    direction: 1.0,
                },
                |v| format!("{v:+.1} ms"),
                ["−1k", "+1k"],
            ),
            Parameter::PlatePreDelay => (
                AmountMapping::Offset {
                    origin: 0.0,
                    direction: 1.0,
                },
                |v| format!("{v:+.1} ms"),
                ["−300", "+300"],
            ),
            Parameter::PlateDecay => (AmountMapping::Octaves, signed_octaves, ["−6", "+6"]),
            Parameter::PlateHighPass => (AmountMapping::Octaves, signed_octaves, ["−6", "+6"]),
            Parameter::PlateLowPass => (AmountMapping::Octaves, signed_octaves, ["−6", "+6"]),
            Parameter::PlateDrive => (
                AmountMapping::Offset {
                    origin: 0.0,
                    direction: 1.0,
                },
                |v| format!("{:+.0}%", v / 12.0 * 100.0),
                ["−200", "+200"],
            ),
            Parameter::ReverbWidth => (
                AmountMapping::Offset {
                    origin: 0.0,
                    direction: 1.0,
                },
                signed_percent,
                ["−100", "+100"],
            ),
            Parameter::AmbientDecay => (AmountMapping::Octaves, signed_octaves, ["−6", "+6"]),
            Parameter::AmbientBloom => (
                AmountMapping::Offset {
                    origin: 0.0,
                    direction: 1.0,
                },
                signed_percent,
                ["−100", "+100"],
            ),
            Parameter::AmbientTone => (
                AmountMapping::Offset {
                    origin: 0.0,
                    direction: 1.0,
                },
                signed_percent,
                ["−100", "+100"],
            ),
            Parameter::ShimmerSize
            | Parameter::ShimmerVowel
            | Parameter::ShimmerVowelAmount
            | Parameter::ShimmerAmount1
            | Parameter::ShimmerAmount2
            | Parameter::ShimmerRate
            | Parameter::ShimmerDepth
            | Parameter::ShimmerLowDamp
            | Parameter::ShimmerHighDamp
            | Parameter::AmbientMotion => (
                AmountMapping::Offset {
                    origin: 0.0,
                    direction: 1.0,
                },
                signed_percent,
                ["−100", "+100"],
            ),
            Parameter::ChorusRate => (AmountMapping::Octaves, signed_octaves, ["−6", "+6"]),
            Parameter::ChorusPhase => (
                AmountMapping::Offset {
                    origin: 0.0,
                    direction: 1.0,
                },
                |v| format!("{v:+.0}°"),
                ["−180", "+180"],
            ),
            Parameter::HarmonicDrive | Parameter::HarmonicPush | Parameter::ChorusDepth => (
                AmountMapping::Offset {
                    origin: 0.0,
                    direction: 1.0,
                },
                signed_percent,
                ["−100", "+100"],
            ),
            Parameter::ChorusFeedback => (
                AmountMapping::Offset {
                    origin: 0.0,
                    direction: 1.0,
                },
                signed_percent,
                ["−160", "+160"],
            ),
            Parameter::ChorusWidth => (
                AmountMapping::Offset {
                    origin: 0.0,
                    direction: 1.0,
                },
                signed_percent,
                ["−200", "+200"],
            ),

            Parameter::ExciterGain => (
                AmountMapping::Offset {
                    origin: 0.0,
                    direction: 1.0,
                },
                signed_percent,
                ["−100%", "+100%"],
            ),
            Parameter::SaturatorDrive => (
                AmountMapping::Offset {
                    origin: 0.0,
                    direction: 1.0,
                },
                signed_db,
                ["−36", "+36"],
            ),
            Parameter::TransientAttack | Parameter::TransientPump | Parameter::TransientSustain => {
                (
                    AmountMapping::Offset {
                        origin: 0.0,
                        direction: 1.0,
                    },
                    signed_db,
                    ["−12", "+12"],
                )
            }
            Parameter::BitcrusherDrive => (
                AmountMapping::Offset {
                    origin: 0.0,
                    direction: 1.0,
                },
                signed_db,
                ["−24", "+24"],
            ),
            Parameter::BitcrusherResolution => (
                AmountMapping::Offset {
                    origin: 1.0,
                    direction: 1.0,
                },
                |v| format!("{v:+.0} bits"),
                ["−23", "+23"],
            ),
            Parameter::BitcrusherDownsampling => (
                AmountMapping::Offset {
                    origin: 1.0,
                    direction: 1.0,
                },
                |v| format!("{v:+.0}×"),
                ["−39", "+39"],
            ),
            Parameter::DirectionMixerDirection => (
                AmountMapping::Offset {
                    origin: 0.0,
                    direction: 1.0,
                },
                |v| format!("{v:+.0}°"),
                ["−180", "+180"],
            ),
            Parameter::DirectionMixerSpread => (
                AmountMapping::Offset {
                    origin: 1.0,
                    direction: 1.0,
                },
                |v| format!("{v:+.2}"),
                ["−2", "+2"],
            ),
            Parameter::HarmonicInput
            | Parameter::HarmonicLimit
            | Parameter::OttLowInput
            | Parameter::OttMidInput
            | Parameter::OttHighInput
            | Parameter::OttLowOutput
            | Parameter::OttMidOutput
            | Parameter::OttHighOutput
            | Parameter::LimiterInput
            | Parameter::EqBandGain
            | Parameter::EqLowGain
            | Parameter::EqMidGain
            | Parameter::EqHighGain => (
                AmountMapping::Offset {
                    origin: 0.0,
                    direction: 1.0,
                },
                signed_db,
                ["−24", "+24"],
            ),
            Parameter::LimiterCeiling => (
                AmountMapping::Offset {
                    origin: 0.0,
                    direction: -1.0,
                },
                signed_db,
                ["−24", "+24"],
            ),
            Parameter::LimiterLookahead => (
                AmountMapping::Offset {
                    origin: 0.0,
                    direction: 1.0,
                },
                |v| format!("{v:+.1} ms"),
                ["−10", "+10"],
            ),
            Parameter::CompressorThreshold => (
                AmountMapping::Offset {
                    origin: 0.0,
                    direction: -1.0,
                },
                signed_db,
                ["−60", "+60"],
            ),
            Parameter::CompressorCurve => (
                AmountMapping::Offset {
                    origin: 0.0,
                    direction: 1.0,
                },
                signed_percent,
                ["−200", "+200"],
            ),
            Parameter::CompressorKnee => (
                AmountMapping::Offset {
                    origin: 0.0,
                    direction: 1.0,
                },
                signed_db,
                ["−24", "+24"],
            ),
            Parameter::CompressorRatio => (
                AmountMapping::Offset {
                    origin: 1.0,
                    direction: 1.0,
                },
                |v| format!("{v:+.1}:1"),
                ["−19", "+19"],
            ),
            Parameter::GrainSize => (
                AmountMapping::Offset {
                    origin: 10.0,
                    direction: 1.0,
                },
                |v| format!("{v:+.0} ms"),
                ["−490", "+490"],
            ),
            Parameter::GrainOverlap => (
                AmountMapping::Offset {
                    origin: 0.25,
                    direction: 1.0,
                },
                |v| format!("{v:+.2}×"),
                ["−7.75", "+7.75"],
            ),
            Parameter::GrainSpeed => (
                AmountMapping::Offset {
                    origin: 0.0,
                    direction: 1.0,
                },
                |v| format!("{v:+.2}×"),
                ["−4", "+4"],
            ),
            Parameter::NoiseColor
            | Parameter::NoiseWidth
            | Parameter::GrainPosition
            | Parameter::GrainPositionJitter
            | Parameter::GrainPan => (
                AmountMapping::Offset {
                    origin: 0.0,
                    direction: 1.0,
                },
                signed_percent,
                ["−100", "+100"],
            ),
            Parameter::GrainPitch | Parameter::GrainPitchJitter | Parameter::Pitch => (
                AmountMapping::Offset {
                    origin: 0.0,
                    direction: 1.0,
                },
                signed_pitch,
                ["−48", "+48"],
            ),
            Parameter::AutoFilterStrength => (
                AmountMapping::Offset {
                    origin: 0.0,
                    direction: 1.0,
                },
                signed_octaves,
                ["−6", "+6"],
            ),
            Parameter::AutoFilterSyncPhase | Parameter::AutoFilterStereoPhase => (
                AmountMapping::Offset {
                    origin: 0.0,
                    direction: 1.0,
                },
                |v| format!("{v:+.0}°"),
                ["−180", "+180"],
            ),
            Parameter::OscillatorCents => (
                AmountMapping::Offset {
                    origin: 0.0,
                    direction: 1.0,
                },
                |v| format!("{v:+.0} cents"),
                ["−100", "+100"],
            ),
            Parameter::OscillatorWidth => (
                AmountMapping::Offset {
                    origin: 0.0,
                    direction: 1.0,
                },
                |v| format!("{v:+.0}%"),
                ["−100", "+100"],
            ),
            Parameter::DriveInput
            | Parameter::OscillatorGain
            | Parameter::SamplerGain
            | Parameter::NoiseLevel
            | Parameter::Level
            | Parameter::Volume => (
                AmountMapping::Offset {
                    origin: 0.0,
                    direction: -1.0,
                },
                signed_db,
                ["−24", "+24"],
            ),
            Parameter::EnvelopeAttack | Parameter::EnvelopeDecay | Parameter::EnvelopeRelease => {
                (AmountMapping::Octaves, time_multiplier, ["×1/64", "×64"])
            }
            Parameter::StereoSpreadLowerFrequency
            | Parameter::StereoSpreadUpperFrequency
            | Parameter::OttLowFrequency
            | Parameter::OttHighFrequency
            | Parameter::OttLowAttack
            | Parameter::OttMidAttack
            | Parameter::OttHighAttack
            | Parameter::OttLowRelease
            | Parameter::OttMidRelease
            | Parameter::OttHighRelease
            | Parameter::LimiterRelease
            | Parameter::CompressorAttack
            | Parameter::CompressorRelease
            | Parameter::Frequency
            | Parameter::LfoRate
            | Parameter::EqBandFrequency
            | Parameter::EqLowFrequency
            | Parameter::EqHighFrequency => (AmountMapping::Octaves, signed_octaves, ["−6", "+6"]),
            Parameter::ColorFrequency => (AmountMapping::Octaves, signed_octaves, ["−3", "+3"]),
            Parameter::Resonance | Parameter::EqBandQ | Parameter::EqLowQ | Parameter::EqHighQ => (
                AmountMapping::Offset {
                    origin: 0.1,
                    direction: 1.0,
                },
                signed_q,
                ["−10", "+10"],
            ),
            Parameter::Amplitude
            | Parameter::EnvelopeSustain
            | Parameter::EnvelopeAttackCurve
            | Parameter::EnvelopeDecayCurve
            | Parameter::EnvelopeReleaseCurve
            | Parameter::EnvelopeAttackNote
            | Parameter::EnvelopeDecayNote
            | Parameter::StereoSpreadLowerIntensity
            | Parameter::StereoSpreadUpperIntensity
            | Parameter::OttLowDepth
            | Parameter::OttMidDepth
            | Parameter::OttHighDepth
            | Parameter::MacroValue
            | Parameter::LfoDepth
            | Parameter::DryWet
            | Parameter::TransientSpeed
            | Parameter::DriveGain
            | Parameter::Tone
            | Parameter::ColorStrength => (
                AmountMapping::Offset {
                    origin: 0.0,
                    direction: 1.0,
                },
                signed_percent,
                ["−100", "+100"],
            ),
        };
    let spec = destination(parameter)
        .modulation_amount(parameter.limit(), mapping)
        .value_label(format)
        .format(format)
        .endpoint_labels(endpoints[0], endpoints[1]);
    if parameter == Parameter::Pitch {
        spec.format(|v| format!("{} semitones", signed_pitch(v)))
    } else {
        spec
    }
}

/// Fixed harmonic branch roles share their physical ranges across hosts.
pub fn harmonic_frequency(index: usize) -> KnobSpec {
    let [min, max] = daw_unit_core::HARMONIC_FREQUENCY_RANGES[index];
    KnobSpec::new(
        "Frequency",
        min..=max,
        daw_unit_core::HARMONIC_FREQUENCY_DEFAULTS[index],
        1.0,
    )
    .value_label(knobs::format_frequency)
    .format(knobs::format_frequency)
}
pub fn harmonic_gain() -> KnobSpec {
    KnobSpec::new("Gain", 0.0..=24.0, 0.0, 0.1)
        .value_label(|v| format!("{v:.1} dB"))
        .format(|v| format!("{v:.1} dB"))
        .endpoint_labels("0", "+24")
}
