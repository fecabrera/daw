//! Control-thread snapshots of the same prepared monitors used by egui.
use daw_core::{EffectSettings, Id, Project};
use daw_output::AudioOutput;
use daw_unit_core::{LOUDNESS_HISTORY, LOUDNESS_SCALARS, LevelHistoryReading};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet},
    ffi::{CStr, c_char},
    ptr,
};

pub enum LoudnessAction {
    Reset,
    Hold,
}

#[derive(Deserialize)]
pub struct Request {
    id: Id,
    include_body: bool,
}

fn history(value: Option<LevelHistoryReading>) -> Vec<[f32; 2]> {
    let Some(value) = value else {
        return Vec::new();
    };
    let capacity = value.bins.len();
    let count = value.count.min(capacity);
    let start = (value.position % capacity + capacity - count) % capacity;
    (0..count)
        .map(|i| {
            let [input, reduction] = value.bins[(start + i) % capacity];
            [20.0 * input.max(0.000_001).log10(), reduction]
        })
        .collect()
}

fn equalizer_response(
    effect: &EffectSettings,
    modulation: &serde_json::Map<String, Value>,
    rate: u32,
) -> Option<Value> {
    let live = |key: &str| {
        modulation.get(key)?["live"]
            .as_f64()
            .map(|value| value as f32)
    };
    if !modulation
        .values()
        .any(|indicator| indicator["live"].is_number())
    {
        return None;
    }
    let (bands, output_gain) = match effect {
        EffectSettings::Eq3(settings) => {
            let mut current = settings.clone();
            for (i, band) in current.bands.iter_mut().enumerate() {
                band.gain_db = live(&format!("{i}:gain_db")).unwrap_or(band.gain_db);
                band.frequency_hz = live(&format!("{i}:frequency_hz")).unwrap_or(band.frequency_hz);
                band.q = live(&format!("{i}:q")).unwrap_or(band.q);
            }
            (daw_equalizer::response(&current, rate).into(), 0.0)
        }
        EffectSettings::MultibandEq(settings) => {
            let mut current = settings.clone();
            for band in &mut current.bands {
                band.gain_db = live(&format!("{}:gain_db", band.id)).unwrap_or(band.gain_db);
                band.frequency_hz =
                    live(&format!("{}:frequency_hz", band.id)).unwrap_or(band.frequency_hz);
                band.q = live(&format!("{}:q", band.id)).unwrap_or(band.q);
            }
            let gain = live("output_gain_db").unwrap_or(current.output_gain_db);
            (super::effect_lane::multiband_eq_bands(&current, rate), gain)
        }
        _ => return None,
    };
    Some(json!({"points": super::effect_lane::sum_responses(&bands, output_gain), "bands": bands}))
}

pub fn can_solo(project: &Project, effect: Id, band: Id) -> bool {
    project.all_effects().any(|item| {
        item.id == effect
            && item.unit.band_ids().any(|id| id == band)
            && match &item.unit {
                EffectSettings::MultibandEq(settings) => settings.enabled,
                EffectSettings::MultibandCompressor(settings) => settings.enabled,
                EffectSettings::Exciter(settings) => settings.enabled,
                _ => false,
            }
    })
}

pub fn snapshot(
    output: Option<&AudioOutput>,
    project: &Project,
    requests: &[Request],
    solos: &HashSet<(Id, Id)>,
) -> Value {
    let requested: HashMap<_, _> = requests.iter().map(|r| (r.id, r.include_body)).collect();
    let mut telemetry = serde_json::Map::new();
    let meter = |value: f32, peak: Option<&daw_unit_core::PeakHold>| json!({"value": value, "peak": peak.map(|peak| peak.peak())});
    for (owner, effect) in project
        .effect_chains()
        .flat_map(|(owner, chain)| chain.iter().map(move |effect| (owner, effect)))
    {
        let id = effect.id;
        let Some(&include_body) = requested.get(&id) else {
            continue;
        };
        let mut reading = serde_json::Map::new();
        if let Some((output, handle)) = output.and_then(|output| {
            output
                .effect_output_meter(id)
                .map(|handle| (output, handle))
        }) {
            let levels = output.effect_output_levels(id);
            let channels: [Value; 2] = std::array::from_fn(|channel| {
                meter(levels[channel], Some(&handle.boost_peaks()[channel + 1]))
            });
            reading.insert("output".into(), json!(channels));
        }
        if !include_body {
            telemetry.insert(id.to_string(), Value::Object(reading));
            continue;
        }
        reading.insert(
            "solo_bands".into(),
            json!(
                effect
                    .unit
                    .band_ids()
                    .filter(|band| solos.contains(&(id, *band)))
                    .collect::<Vec<_>>()
            ),
        );
        let modulation = super::effect_modulation_display::snapshot(output, project, owner, effect);
        if !modulation.is_empty() {
            if let Some(response) =
                equalizer_response(&effect.unit, &modulation, project.sample_rate_hz)
            {
                reading.insert("equalizer_response".into(), response);
            }
            reading.insert("modulation".into(), Value::Object(modulation));
        }
        if let Some(output) = output {
            let band_levels = effect
                .unit
                .band_ids()
                .map(|band| {
                    (
                        band.to_string(),
                        meter(
                            output.eq_individual_band_level(id, band),
                            output.individual_band_level_peak(id, band),
                        ),
                    )
                })
                .collect::<serde_json::Map<_, _>>();
            if !band_levels.is_empty() {
                reading.insert("band_levels".into(), Value::Object(band_levels));
            }
            let fixed_levels = match &effect.unit {
                EffectSettings::Eq3(_) => Some(output.eq_band_levels(id)),
                EffectSettings::Ott(_) => Some(output.ott_gain_change_db(id)),
                _ => None,
            };
            if let Some(levels) = fixed_levels {
                reading.insert("fixed_levels".into(), json!(levels));
            }
            if matches!(
                &effect.unit,
                EffectSettings::Limiter(_) | EffectSettings::HarmonicLift(_)
            ) {
                reading.insert(
                    "reduction".into(),
                    meter(
                        output.gain_reduction_db(id),
                        output.gain_reduction_meter(id).map(|meter| meter.hold()),
                    ),
                );
            }
            match &effect.unit {
                EffectSettings::Loudness(settings) if settings.enabled => {
                    if let Some(meter) = output.loudness_meter(id) {
                        let readings = meter.reading().values;
                        let (summary, trace) = readings.split_at(LOUDNESS_SCALARS);
                        reading.insert(
                            "loudness".into(),
                            json!({
                                "summary": summary, "momentary": &trace[..LOUDNESS_HISTORY],
                                "short_term": &trace[LOUDNESS_HISTORY..], "held": meter.held(),
                            }),
                        );
                    }
                }
                EffectSettings::Compressor(settings) | EffectSettings::Expander(settings)
                    if settings.enabled =>
                {
                    reading.insert("dynamics".into(), json!({
                    "detector": output.compressor_detector_level(id), "reduction": output.gain_reduction_db(id),
                    "history": history(output.compressor_history(id)),
                }));
                }
                EffectSettings::Eq3(_)
                | EffectSettings::MultibandEq(_)
                | EffectSettings::MultibandCompressor(_) => {
                    let enabled = match &effect.unit {
                        EffectSettings::Eq3(unit) => unit.enabled,
                        EffectSettings::MultibandEq(unit) => unit.enabled,
                        EffectSettings::MultibandCompressor(unit) => unit.enabled,
                        _ => false,
                    };
                    if !enabled {
                        continue;
                    }
                    let spectrum = output
                        .effect_spectrum(id)
                        .filter(|reading| reading.valid_branches != 0)
                        .filter(|reading| reading.magnitudes.iter().any(|v| *v > 0.0))
                        .map(|reading| {
                            reading
                                .magnitudes
                                .map(|magnitude| {
                                    (20.0 * magnitude.max(1e-8).log10()).clamp(-90.0, 0.0)
                                })
                                .to_vec()
                        });
                    let bands = if let EffectSettings::MultibandCompressor(comp) = &effect.unit {
                        comp.bands.iter().filter(|band| comp.enabled && band.enabled).map(|band| {
                        let (detector, reading) = output.compressor_band_curve(id, band.id);
                        (band.id.to_string(), json!({"detector": detector, "reduction": output.multiband_compressor_reduction(id, band.id), "history": history(reading)}))
                    }).collect::<serde_json::Map<_, _>>()
                    } else {
                        Default::default()
                    };
                    reading.insert("spectrum".into(), json!(spectrum));
                    reading.insert("bands".into(), json!(bands));
                }
                _ => {}
            }
        }
        telemetry.insert(id.to_string(), Value::Object(reading));
    }
    Value::Object(telemetry)
}

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_audio_request_effect_plots(
    audio: *const crate::TimelineAudio,
    revision: u64,
    requests: *const c_char,
) -> bool {
    let Ok(requests) = serde_json::from_slice(unsafe { CStr::from_ptr(requests) }.to_bytes())
    else {
        return false;
    };
    unsafe { &*audio }.send(crate::Command::EffectPlots(revision, requests))
}

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_audio_reset_effect_output(
    audio: *const crate::TimelineAudio,
    effect: *const c_char,
) -> bool {
    let Some(id) = unsafe { CStr::from_ptr(effect) }
        .to_str()
        .ok()
        .and_then(|id| Id::try_parse(id).ok())
    else {
        return false;
    };
    unsafe { &*audio }.send(crate::Command::ResetEffectOutput(id))
}

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_audio_take_effect_plots(
    audio: *const crate::TimelineAudio,
    revision: u64,
) -> *mut c_char {
    let mut reading = unsafe { &*audio }.shared.reading.lock().unwrap();
    if reading
        .effect_plots
        .as_ref()
        .is_some_and(|(id, _)| *id == revision)
    {
        return reading
            .effect_plots
            .take()
            .map_or(ptr::null_mut(), |(_, value)| value.into_raw());
    }
    ptr::null_mut()
}

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_audio_loudness_action(
    audio: *const crate::TimelineAudio,
    effect: *const c_char,
    reset: bool,
) -> bool {
    let Some(id) = unsafe { CStr::from_ptr(effect) }
        .to_str()
        .ok()
        .and_then(|id| Id::try_parse(id).ok())
    else {
        return false;
    };
    unsafe { &*audio }.send(crate::Command::LoudnessAction(
        id,
        if reset {
            LoudnessAction::Reset
        } else {
            LoudnessAction::Hold
        },
    ))
}

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_audio_toggle_effect_band_solo(
    audio: *const crate::TimelineAudio,
    effect: *const c_char,
    band: *const c_char,
) -> bool {
    let id = |value: *const c_char| {
        unsafe { CStr::from_ptr(value) }
            .to_str()
            .ok()
            .and_then(|value| Id::try_parse(value).ok())
    };
    let (Some(effect), Some(band)) = (id(effect), id(band)) else {
        return false;
    };
    unsafe { &*audio }.send(crate::Command::EffectBandSolo(effect, band))
}
