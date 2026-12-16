//! Destination control telemetry for the native Effects Lane.
use daw_core::{
    EffectChainTarget, EffectInstance, EffectSettings, Id, ModulationParameter as P, Project,
};
use daw_engine::ModulationTarget;
use daw_output::AudioOutput;
use daw_unit_core::{ModulationRange, ModulationScope};
use serde::Serialize;
use serde_json::{Map, Value};

#[derive(Serialize)]
struct Indicator {
    range: Option<[f32; 2]>,
    live: Option<f32>,
}

pub(super) fn snapshot(
    output: Option<&AudioOutput>,
    project: &Project,
    owner: EffectChainTarget,
    effect: &EffectInstance,
) -> Map<String, Value> {
    let routes = effect.unit.modulations();
    let auto_filter = if let EffectSettings::AutoFilter(settings) = &effect.unit {
        Some(settings)
    } else {
        None
    };
    if routes.is_empty() && auto_filter.is_none() {
        return Map::new();
    }
    let Ok(unit) = serde_json::to_value(&effect.unit) else {
        return Map::new();
    };
    let state = &unit["state"];
    let enabled = state["enabled"].as_bool() != Some(false);
    let settings = match owner {
        EffectChainTarget::Track(track) | EffectChainTarget::Layer { track, .. } => {
            project.instrument_settings(track)
        }
        EffectChainTarget::Master => None,
    };
    let beat = match owner {
        EffectChainTarget::Track(track) | EffectChainTarget::Layer { track, .. }
            if settings.is_none() =>
        {
            project
                .beat(project.audio_bus_owner(track))
                .map(|beat| beat.output_settings())
        }
        _ => None,
    };
    let providers: Vec<_> = settings
        .or(beat.as_ref())
        .into_iter()
        .flat_map(|settings| settings.modulation_sources())
        .filter(|source| {
            source.present && source.enabled && ModulationScope::Shared.accepts(source.scope)
        })
        .collect();
    let offsets_for = |parameter, target| {
        let mut assigned = false;
        let mut sources = Vec::new();
        for route in routes
            .iter()
            .filter(|r| r.parameter == parameter && r.target == target)
        {
            assigned = true;
            if !enabled || !route.enabled || route.amount == 0.0 {
                continue;
            }
            let range = if let Some(sidechain) = route.sidechain {
                project
                    .tracks
                    .iter()
                    .any(|track| track.id == sidechain.track)
                    .then_some(ModulationRange::Unipolar)
            } else {
                providers
                    .iter()
                    .find(|source| Some(source.id) == route.source)
                    .map(|source| source.output.range)
            };
            let (Some(range), Some(source)) = (range, route.effective_source()) else {
                continue;
            };
            if let Some((_, _, amount)) = sources.iter_mut().find(|(id, _, _)| *id == source) {
                *amount += route.amount;
            } else {
                sources.push((source, range, route.amount));
            }
        }
        let offsets = (!sources.is_empty()).then(|| {
            sources
                .into_iter()
                .fold([0.0, 0.0], |[low, high], (_, range, amount)| {
                    let [a, b] = range.bounds().map(|value| value * amount);
                    [low + a.min(b), high + a.max(b)]
                })
        });
        (assigned, offsets)
    };
    let internal_sweep = auto_filter.map(|settings| {
        let (_, added) = offsets_for(P::AutoFilterStrength, None);
        let depth = added.map_or(settings.strength_octaves, |offsets| {
            P::AutoFilterStrength.display_range(settings.strength_octaves, offsets)[1]
        });
        (settings.enabled && settings.lfo_enabled, depth)
    });
    let mut indicators = Map::new();
    let mut publish =
        |target: Option<Id>, band_index: Option<usize>, parameters: &[P], fields: &[&str]| {
            let reader = target.map_or(ModulationTarget::Effect(effect.id), |band| {
                ModulationTarget::EffectBand {
                    effect: effect.id,
                    band,
                }
            });
            let live = output.and_then(|output| output.modulation_snapshot(reader));
            for (index, (&parameter, &field)) in parameters.iter().zip(fields).enumerate() {
                let (assigned, mut offsets) = offsets_for(parameter, target);
                let sweep =
                    internal_sweep.filter(|(_, depth)| parameter == P::Frequency && *depth > 0.0);
                if let Some((true, depth)) = sweep {
                    let [low, high] = offsets.unwrap_or([0.0; 2]);
                    offsets = Some([low - depth, high + depth]);
                }
                if !assigned && sweep.is_none() {
                    continue;
                }
                let (slot, field) = field
                    .split_once(':')
                    .map_or((band_index, field), |(slot, field)| {
                        (slot.parse().ok(), field)
                    });
                let values = slot.map_or(state, |slot| &state["bands"][slot]);
                let Some(base) = values[field].as_f64() else {
                    continue;
                };
                let lfo_control = matches!(
                    parameter,
                    P::AutoFilterStrength | P::AutoFilterSyncPhase | P::AutoFilterStereoPhase
                );
                let active = values["enabled"].as_bool() != Some(false)
                    && (!lfo_control || state["lfo_enabled"].as_bool() == Some(true));
                let range = offsets.filter(|_| active).map(|offsets| {
                    let mut range = parameter.display_range(base as f32, offsets);
                    if matches!(
                        effect.unit,
                        EffectSettings::Filter(_) | EffectSettings::AutoFilter(_)
                    ) && parameter == P::Frequency
                    {
                        range = range.map(|value| value.min(project.sample_rate_hz as f32 * 0.45));
                    }
                    if matches!(effect.unit, EffectSettings::HarmonicLift(_))
                        && let Some(band) = slot
                    {
                        let [min, max] = if parameter == P::EqBandFrequency {
                            daw_unit_core::HARMONIC_FREQUENCY_RANGES[band]
                        } else {
                            [0.0, 24.0]
                        };
                        range = range.map(|value| value.clamp(min, max));
                    }
                    range
                });
                // The prepared filter publishes left and right cutoff before Q.
                let live_index = if matches!(
                    effect.unit,
                    EffectSettings::Filter(_) | EffectSettings::AutoFilter(_)
                ) && index > 0
                {
                    index + 1
                } else {
                    index
                };
                let live = live
                    .map(|values| values[live_index])
                    .filter(|value| range.is_some() && value.is_finite());
                let key = target.map_or_else(
                    || slot.map_or_else(|| field.to_owned(), |slot| format!("{slot}:{field}")),
                    |band: Id| format!("{band}:{field}"),
                );
                indicators.insert(
                    key,
                    serde_json::to_value(Indicator { range, live })
                        .expect("serializable indicator"),
                );
            }
        };

    use EffectSettings::*;
    let (parameters, fields): (&[P], &[&str]) = match &effect.unit {
        Eq3(_) => (
            &P::EQUALIZER,
            &[
                "0:gain_db",
                "0:frequency_hz",
                "0:q",
                "1:gain_db",
                "2:gain_db",
                "2:frequency_hz",
                "2:q",
            ],
        ),
        Filter(_) => (&P::FILTER, &["frequency_hz", "q", "level_db", "dry_wet"]),
        AutoFilter(_) => (
            &P::AUTO_FILTER,
            &[
                "frequency_hz",
                "q",
                "level_db",
                "dry_wet",
                "strength_octaves",
                "sync_phase_degrees",
                "stereo_phase_degrees",
            ],
        ),
        Drive(_) => (
            &P::DRIVE,
            &[
                "volume_db",
                "gain",
                "tone",
                "color_strength",
                "color_frequency_hz",
            ],
        ),
        DriveV2(_) => (
            &P::DRIVE_V2,
            &[
                "input_gain_db",
                "gain",
                "tone",
                "color_strength",
                "color_frequency_hz",
                "level_db",
                "dry_wet",
            ],
        ),
        Compressor(_) | Expander(_) => (
            &P::COMPRESSOR,
            &[
                "threshold_db",
                "ratio",
                "attack_ms",
                "release_ms",
                "knee_db",
                "level_db",
                "dry_wet",
                "curve",
            ],
        ),
        Limiter(_) => (
            &P::LIMITER,
            &["input_db", "release_ms", "lookahead_ms", "ceiling_db"],
        ),
        MultibandEq(_) => (&[P::Level], &["output_gain_db"]),
        Exciter(_) | MultibandCompressor(_) => (&[P::Level, P::DryWet], &["level_db", "dry_wet"]),
        HarmonicLift(_) => (
            &P::HARMONIC_LIFT,
            &[
                "input_db", "drive", "push", "limit_db", "level_db", "dry_wet",
            ],
        ),
        StereoSpread(_) => (
            &P::STEREO_SPREAD,
            &[
                "lower_intensity",
                "upper_intensity",
                "lower_frequency_hz",
                "upper_frequency_hz",
            ],
        ),
        DirectionMixer(_) => (&P::DIRECTION_MIXER, &["direction_degrees", "spread"]),
        Saturator(_) => (&P::SATURATOR, &["drive_db", "level_db", "dry_wet"]),
        Bitcrusher(_) => (
            &P::BITCRUSHER,
            &[
                "drive_db",
                "resolution_bits",
                "downsampling",
                "level_db",
                "dry_wet",
            ],
        ),
        TransientShaper(_) => (
            &P::TRANSIENT_SHAPER,
            &[
                "attack_db",
                "pump_db",
                "sustain_db",
                "speed",
                "level_db",
                "dry_wet",
            ],
        ),
        Chorus(_) => (
            &P::CHORUS,
            &[
                "delay_ms",
                "depth",
                "feedback",
                "rate_hz",
                "stereo_phase_degrees",
                "width",
                "level_db",
                "dry_wet",
            ],
        ),
        AmbientReverb(_) => (
            &P::AMBIENT_REVERB,
            &[
                "decay_seconds",
                "bloom",
                "tone",
                "motion",
                "width",
                "level_db",
                "dry_wet",
                "lowpass_hz",
            ],
        ),
        PlateReverb(_) => (
            &P::PLATE_REVERB,
            &[
                "predelay_ms",
                "decay_seconds",
                "highpass_hz",
                "lowpass_hz",
                "drive_db",
                "width",
                "level_db",
                "dry_wet",
                "drive_tone",
            ],
        ),
        ShimmerReverb(_) => (
            &P::SHIMMER_REVERB,
            &[
                "size",
                "predelay_ms",
                "vowel",
                "vowel_amount",
                "amount_1",
                "amount_2",
                "rate",
                "depth",
                "low_damp",
                "high_damp",
                "level_db",
                "dry_wet",
            ],
        ),
        Ott(_) => (
            &P::OTT,
            &[
                "low_frequency_hz",
                "high_frequency_hz",
                "0:depth",
                "0:input_db",
                "0:output_db",
                "0:attack_ms",
                "0:release_ms",
                "1:depth",
                "1:input_db",
                "1:output_db",
                "1:attack_ms",
                "1:release_ms",
                "2:depth",
                "2:input_db",
                "2:output_db",
                "2:attack_ms",
                "2:release_ms",
                "level_db",
                "dry_wet",
            ],
        ),
        _ => (&[], &[]),
    };
    publish(None, None, parameters, fields);

    let (band_parameters, band_fields): (&[P], &[&str]) = match &effect.unit {
        MultibandEq(_) => (&P::EQ_BAND, &["gain_db", "frequency_hz", "q"]),
        MultibandCompressor(_) => (
            &P::COMPRESSOR[..6],
            &[
                "threshold_db",
                "ratio",
                "attack_ms",
                "release_ms",
                "knee_db",
                "level_db",
            ],
        ),
        HarmonicLift(_) => (
            &[P::EqBandFrequency, P::EqBandGain],
            &["frequency_hz", "gain_db"],
        ),
        Exciter(_) => (&P::EXCITER, &["gain", "level_db", "mix"]),
        _ => (&[], &[]),
    };
    for (index, band) in effect.unit.band_ids().enumerate() {
        publish(Some(band), Some(index), band_parameters, band_fields);
    }
    indicators
}
