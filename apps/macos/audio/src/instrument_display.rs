//! Native instrument control and waveform readings, collected on the audio worker.
use super::modulation_display::{Indicator, Sources};
use daw_core::{Id, Modulation, ModulationParameter as P, Project};
use daw_engine::{ModulationSnapshot, ModulationTarget};
use daw_output::AudioOutput;
use daw_unit_core::{
    EnvelopeSettings, LfoRateMode, ModulationDestinationSettings, ModulationScope, NoteRate,
    OscillatorUnison,
};
use serde::Serialize;
use std::collections::HashMap;

#[derive(Default, Serialize)]
pub(super) struct Display {
    controls: HashMap<String, Indicator>,
    hosted: HashMap<Id, serde_json::Map<String, serde_json::Value>>,
    grains: HashMap<Id, Grains>,
}

#[derive(Serialize)]
struct Grains {
    scan: f32,
    jitter: f32,
    positions: Vec<f32>,
}

struct Destination<'a, 'p> {
    sources: &'a Sources<'p>,
    routes: &'a [Modulation],
    scope: ModulationScope,
    enabled: bool,
    live: Option<ModulationSnapshot>,
}

impl Destination<'_, '_> {
    fn control(
        &self,
        target: Option<Id>,
        parameter: P,
        base: f32,
        indices: [usize; 2],
    ) -> Option<Indicator> {
        let (assigned, offsets) =
            self.sources
                .offsets(self.routes, parameter, target, self.enabled, self.scope);
        if !assigned {
            return None;
        }
        let range = offsets.map(|offsets| parameter.display_range(base, offsets));
        let read = |index: usize| {
            offsets
                .and(self.live)
                .and_then(|values| values.get(index).copied())
                .filter(|v| v.is_finite())
        };
        Some(Indicator {
            range,
            live: read(indices[0]),
            high: (indices[0] != indices[1])
                .then(|| read(indices[1]))
                .flatten(),
        })
    }

    fn write<const N: usize>(
        &self,
        display: &mut Display,
        prefix: &str,
        target: Option<Id>,
        fields: [(&str, P, f32, [usize; 2]); N],
    ) {
        for (field, parameter, base, indices) in fields {
            if let Some(indicator) = self.control(target, parameter, base, indices) {
                display
                    .controls
                    .insert(format!("{prefix}/{field}"), indicator);
            }
        }
    }

    fn envelope(&self, display: &mut Display, prefix: &str, settings: &EnvelopeSettings) {
        let fields = [
            "attack/time_ms",
            "decay/time_ms",
            "sustain",
            "release/time_ms",
            "attack/amount",
            "decay/amount",
            "release/amount",
            "attack_note",
            "decay_note",
        ];
        let base = settings.parameter_values();
        self.write(
            display,
            prefix,
            None,
            std::array::from_fn::<_, 9, _>(|i| {
                (fields[i], P::ENVELOPE[i], base[i], [i * 2, i * 2 + 1])
            }),
        );
    }
}

fn note_position(hz: f32, tempo: f32) -> f32 {
    // Match the egui note-rate knob's logarithmic position between successive durations.
    let rates = [
        1, 0, 4, 2, 3, 7, 5, 6, 10, 8, 9, 13, 11, 12, 16, 14, 15, 19, 17, 18, 22, 20, 21, 25, 23,
        24, 26,
    ];
    let rate = |index| f64::from(tempo) / (60.0 * NoteRate(index).beats());
    for (i, pair) in rates.windows(2).enumerate() {
        let (low, high) = (rate(pair[0]), rate(pair[1]));
        if f64::from(hz) <= high {
            return i as f32
                + ((f64::from(hz).max(f64::MIN_POSITIVE) / low).ln() / (high / low).ln())
                    .clamp(0.0, 1.0) as f32;
        }
    }
    (rates.len() - 1) as f32
}

pub(super) fn snapshot(
    project: &Project,
    track: Id,
    output: Option<&AudioOutput>,
    frame: u64,
) -> Display {
    let mut result = Display::default();
    let Some(instrument) = project.instrument_settings(track) else {
        return result;
    };
    let sources = Sources::new(project, Some(instrument));
    let read = |target| output.and_then(|output| output.modulation_snapshot(target));
    let destination = |routes, enabled, scope, target| Destination {
        sources: &sources,
        routes,
        enabled,
        scope,
        live: read(target),
    };

    for layer in &instrument.layers {
        let id = layer.id;
        let enabled = layer.oscillator_enabled;
        if !layer.oscillators.is_empty() {
            destination(
                &layer.oscillator_modulations,
                enabled,
                ModulationScope::PerNote,
                ModulationTarget::OscillatorLevel { track, layer: id },
            )
            .write(
                &mut result,
                &id.to_string(),
                None,
                [
                    (
                        "oscillator_level_db",
                        P::Level,
                        layer.oscillator_level_db,
                        [0, 1],
                    ),
                    (
                        "oscillator_pitch_semitones",
                        P::Pitch,
                        layer.oscillator_pitch_semitones + layer.oscillator_cents / 100.0,
                        [2, 3],
                    ),
                    (
                        "oscillator_cents",
                        P::OscillatorCents,
                        layer.oscillator_cents,
                        [4, 5],
                    ),
                ],
            );
            for osc in &layer.oscillators {
                let mut display = destination(
                    &layer.oscillator_modulations,
                    enabled && !osc.muted,
                    ModulationScope::PerNote,
                    ModulationTarget::Oscillator {
                        track,
                        layer: id,
                        oscillator: osc.id,
                    },
                );
                let prefix = format!("{id}/oscillators/{}", osc.id);
                display.write(
                    &mut result,
                    &prefix,
                    Some(osc.id),
                    [("gain_db", P::OscillatorGain, osc.gain_db, [2, 3])],
                );
                let tonal = osc.waveform.noise_type().is_none();
                let audible = display.enabled;
                display.enabled = audible && tonal;
                display.write(
                    &mut result,
                    &prefix,
                    Some(osc.id),
                    [
                        (
                            "transpose",
                            P::Pitch,
                            f32::from(osc.transpose) + osc.cents / 100.0,
                            [0, 1],
                        ),
                        ("cents", P::OscillatorCents, osc.cents, [4, 5]),
                    ],
                );
                display.enabled = audible && (!tonal || osc.unison != OscillatorUnison::Off);
                display.write(
                    &mut result,
                    &prefix,
                    Some(osc.id),
                    [("width", P::OscillatorWidth, osc.width, [6, 7])],
                );
            }
        }
        if let Some(noise) = &layer.noise {
            destination(
                &noise.modulations,
                noise.enabled,
                ModulationScope::PerNote,
                ModulationTarget::Noise { track, layer: id },
            )
            .write(
                &mut result,
                &format!("{id}/noise"),
                None,
                [
                    ("color", P::NoiseColor, noise.color, [0, 1]),
                    ("width", P::NoiseWidth, noise.width, [2, 3]),
                    ("level_db", P::NoiseLevel, noise.level_db, [4, 5]),
                ],
            );
        }
        if let Some(sample) = &layer.sampler {
            let display = destination(
                &sample.modulations,
                sample.enabled,
                ModulationScope::PerNote,
                ModulationTarget::Sampler { track, layer: id },
            );
            display.write(
                &mut result,
                &format!("{id}/sampler"),
                None,
                [("gain_db", P::SamplerGain, sample.gain_db, [1, 2])],
            );
            if let Some(grain) = sample.granulizer {
                let fields = [
                    "size_ms",
                    "overlap",
                    "position",
                    "speed",
                    "pitch",
                    "position_jitter",
                    "pitch_jitter",
                    "pan",
                ];
                let base = grain.values();
                display.write(
                    &mut result,
                    &format!("{id}/sampler/granulizer"),
                    None,
                    std::array::from_fn::<_, 8, _>(|i| {
                        (fields[i], P::GRANULIZER[i + 1], base[i], [i + 3; 2])
                    }),
                );
                if sample.enabled
                    && !sample.collapsed
                    && let Some(live) = display.live
                    && live[0].is_finite()
                    && live[8].is_finite()
                {
                    result.grains.insert(
                        sample.id,
                        Grains {
                            scan: live[0],
                            jitter: live[8],
                            positions: live[11..27]
                                .iter()
                                .copied()
                                .filter(|v| v.is_finite())
                                .collect(),
                        },
                    );
                }
            }
        }
        if let Some(hosted) = layer.hosted.as_ref().and_then(|hosted| hosted.settings()) {
            let markers = sources.hosted(output, hosted);
            if !markers.is_empty() {
                result.hosted.insert(hosted.id, markers);
            }
        }
        let amp = &layer.amplitude;
        if amp.present {
            if let Some(settings) = &amp.contour {
                destination(
                    &amp.modulations,
                    amp.enabled,
                    ModulationScope::PerNote,
                    ModulationTarget::AmplitudeEnvelope { track, layer: id },
                )
                .envelope(
                    &mut result,
                    &format!("{id}/amplitude/contour"),
                    settings,
                );
            } else {
                destination(
                    &amp.modulations,
                    amp.enabled,
                    ModulationScope::PerNote,
                    ModulationTarget::Amplitude { track, layer: id },
                )
                .write(
                    &mut result,
                    &format!("{id}/amplitude"),
                    None,
                    [("level", P::Amplitude, amp.level, [0; 2])],
                );
            }
        }
    }
    for (id, envelope) in instrument
        .envelope_destinations()
        .filter(|(_, envelope)| envelope.present)
    {
        destination(
            &envelope.modulations,
            envelope.enabled,
            envelope.modulation_input_scope(),
            ModulationTarget::Envelope {
                track,
                layer: id.layer,
                unit: id.unit,
            },
        )
        .envelope(
            &mut result,
            &format!("{}/envelopes/{}/settings", id.layer, id.unit),
            &envelope.settings,
        );
    }
    let clock_tempo = std::cell::OnceCell::new();
    let tempo = || {
        *clock_tempo.get_or_init(|| {
            project
                .musical_clock()
                .map_or(project.tempo_bpm, |clock| clock.tempo_at(frame))
        })
    };
    for (id, lfo) in instrument.lfo_destinations().filter(|(_, lfo)| lfo.present) {
        if lfo.modulations.is_empty() {
            continue;
        }
        let tempo = tempo();
        let display = destination(
            &lfo.modulations,
            lfo.enabled,
            ModulationScope::Shared,
            ModulationTarget::Lfo {
                track,
                layer: id.layer,
                unit: id.unit,
            },
        );
        let prefix = format!("{}/lfos/{}/settings", id.layer, id.unit);
        display.write(
            &mut result,
            &prefix,
            None,
            [("depth", P::LfoDepth, lfo.settings.depth, [0; 2])],
        );
        if let Some(mut indicator) = display.control(
            None,
            P::LfoRate,
            lfo.settings.base_rate_hz(tempo) as f32,
            [1; 2],
        ) {
            let note = lfo.settings.rate_mode == LfoRateMode::Note;
            let [min, max] = lfo.settings.rate_bounds(tempo).map(|v| v as f32);
            let convert = |value: f32| {
                let value = value.clamp(min, max);
                if note {
                    note_position(value, tempo)
                } else {
                    value
                }
            };
            indicator.range = indicator.range.map(|range| range.map(convert));
            indicator.live = indicator.live.map(convert);
            let field = if note { "note_rate" } else { "rate_hz" };
            result
                .controls
                .insert(format!("{prefix}/{field}"), indicator);
        }
    }
    for (layer, module) in instrument
        .macro_modules()
        .filter(|(_, module)| module.present)
    {
        for item in module.controls.iter().filter(|item| item.present) {
            destination(
                &module.modulations,
                module.enabled && item.enabled,
                ModulationScope::Shared,
                ModulationTarget::Macro {
                    track,
                    layer,
                    unit: item.id,
                },
            )
            .write(
                &mut result,
                &format!("{layer}/macro_module/controls/{}/settings", item.id),
                Some(item.id),
                [("value", P::MacroValue, item.settings.value, [0; 2])],
            );
        }
    }
    result
}
