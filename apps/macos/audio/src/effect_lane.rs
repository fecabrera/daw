use daw_core::{Edit, EffectChainTarget, EffectInstance, EffectSettings, Error, Id, Project};
use serde::Deserialize;
use serde_json::Value;
use std::{
    collections::BTreeMap,
    ffi::{CStr, CString, c_char},
    ptr,
};

#[derive(Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
enum Operation {
    Power,
    Collapse,
    Move,
    Duplicate,
    Remove,
    Parameter,
    AddBand,
    RemoveBand,
    MoveBand,
    Modulation,
}

#[derive(Deserialize)]
pub struct Request {
    operation: Operation,
    id: Id,
    enabled: Option<bool>,
    before: Option<Id>,
    band: Option<usize>,
    band_id: Option<Id>,
    band_ids: Option<Vec<Id>>,
    field: Option<String>,
    value: Option<Value>,
    modulation: Option<crate::effect_modulation::Request>,
    parameters: Option<BTreeMap<String, Value>>,
}

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_audio_effect_response(
    audio: *const crate::TimelineAudio,
    effect: *const c_char,
    band: *const c_char,
    preview: *const c_char,
) -> *mut c_char {
    let Some(id) = unsafe { CStr::from_ptr(effect) }
        .to_str()
        .ok()
        .and_then(|id| Id::try_parse(id).ok())
    else {
        return ptr::null_mut();
    };
    let Some(project) = unsafe { &*audio }
        .shared
        .reading
        .lock()
        .unwrap()
        .arrangement
        .clone()
    else {
        return ptr::null_mut();
    };
    let Some(effect) = project.all_effects().find(|effect| effect.id == id) else {
        return ptr::null_mut();
    };
    let mut unit = effect.unit.clone();
    if !preview.is_null() {
        let Ok(request) =
            serde_json::from_slice::<Request>(unsafe { CStr::from_ptr(preview) }.to_bytes())
        else {
            return ptr::null_mut();
        };
        if request.id != id || !request.is_parameter() || request.set_parameter(&mut unit).is_err()
        {
            return ptr::null_mut();
        }
    }
    let rate = project.sample_rate_hz;
    let mut band_curves = Vec::new();
    let mut dynamics = Value::Null;
    let points = match &unit {
        EffectSettings::Eq3(settings) => {
            band_curves = daw_equalizer::response(settings, rate).into();
            sum_responses(&band_curves, 0.0)
        }
        EffectSettings::MultibandEq(settings) => return multiband_eq_response(settings, rate),
        EffectSettings::Compressor(s) | EffectSettings::Expander(s) => {
            use daw_dsp_support::dynamics::Direction;
            let direction = if matches!(&unit, EffectSettings::Expander(_)) {
                Direction::Expander
            } else {
                Direction::Compressor
            };
            let (points, geometry) = dynamics_response(s, direction);
            dynamics = geometry;
            points
        }
        EffectSettings::MultibandCompressor(settings) if !band.is_null() => {
            let Some(band_id) = unsafe { CStr::from_ptr(band) }
                .to_str()
                .ok()
                .and_then(|value| Id::try_parse(value).ok())
            else {
                return ptr::null_mut();
            };
            let Some(band) = settings.bands.iter().find(|item| item.id == band_id) else {
                return ptr::null_mut();
            };
            let (points, geometry) = dynamics_response(
                &band.compressor_settings(),
                daw_dsp_support::dynamics::Direction::Compressor,
            );
            dynamics = geometry;
            points
        }
        EffectSettings::TransientShaper(settings) => settings.gain_preview().to_vec(),
        _ => return ptr::null_mut(),
    };
    encode_response(points, band_curves, dynamics)
}

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_audio_multiband_eq_response(
    settings: *const c_char,
    sample_rate: u32,
) -> *mut c_char {
    if settings.is_null() || !daw_core::SAMPLE_RATES.contains(&sample_rate) {
        return ptr::null_mut();
    }
    let Ok(settings) = serde_json::from_slice::<daw_unit_core::MultibandEqSettings>(
        unsafe { CStr::from_ptr(settings) }.to_bytes(),
    ) else {
        return ptr::null_mut();
    };
    if !settings.valid() {
        return ptr::null_mut();
    }
    multiband_eq_response(&settings, sample_rate)
}

fn multiband_eq_response(settings: &daw_unit_core::MultibandEqSettings, rate: u32) -> *mut c_char {
    let bands = multiband_eq_bands(settings, rate);
    encode_response(
        sum_responses(&bands, settings.output_gain_db),
        bands,
        Value::Null,
    )
}

pub(super) fn multiband_eq_bands(
    settings: &daw_unit_core::MultibandEqSettings,
    rate: u32,
) -> Vec<Vec<f32>> {
    let frequencies: [_; 160] =
        std::array::from_fn(|point| 20.0 * 1000_f32.powf(point as f32 / 159.0));
    settings
        .bands
        .iter()
        .filter(|band| band.enabled)
        .map(|band| {
            let response = daw_equalizer::band_response(band, rate);
            frequencies.iter().map(|&hz| response.db(hz)).collect()
        })
        .collect()
}

// The native plot can sample a gesture draft without consulting the playback worker.
#[unsafe(no_mangle)]
extern "C" fn timeline_audio_dynamics_curve(
    threshold_db: f32,
    ratio: f32,
    knee_db: f32,
    curve: f32,
    expanding: bool,
) -> *mut c_char {
    let settings = daw_unit_core::CompressorSettings {
        threshold_db,
        ratio,
        knee_db,
        curve,
        ..Default::default()
    };
    if !settings.valid() {
        return ptr::null_mut();
    }
    use daw_dsp_support::dynamics::Direction;
    let direction = if expanding {
        Direction::Expander
    } else {
        Direction::Compressor
    };
    let (points, dynamics) = dynamics_response(&settings, direction);
    encode_response(points, Vec::new(), dynamics)
}

fn encode_response(points: Vec<f32>, band_curves: Vec<Vec<f32>>, dynamics: Value) -> *mut c_char {
    CString::new(
        serde_json::json!({"points": points, "bands": band_curves, "dynamics": dynamics})
            .to_string(),
    )
    .map_or(ptr::null_mut(), CString::into_raw)
}

pub(super) fn sum_responses(bands: &[Vec<f32>], output_gain: f32) -> Vec<f32> {
    let mut combined = vec![output_gain; 160];
    for band in bands {
        for (sum, sample) in combined.iter_mut().zip(band) {
            *sum += sample;
        }
    }
    combined
}

fn dynamics_response(
    settings: &daw_unit_core::CompressorSettings,
    direction: daw_dsp_support::dynamics::Direction,
) -> (Vec<f32>, Value) {
    let output = |input, curve| {
        input
            - direction.gain_reduction_db(
                input,
                settings.threshold_db,
                1.0 - settings.ratio.recip(),
                settings.knee_db,
                curve,
            )
    };
    let mut minimum = -72.0_f32;
    let knee = if matches!(direction, daw_dsp_support::dynamics::Direction::Expander)
        && settings.knee_db > 0.0
    {
        let lower = settings.threshold_db - settings.knee_db * 0.5;
        minimum = minimum.min(((output(lower, 0.0) - 6.0) / 12.0).floor() * 12.0);
        (0..=32)
            .map(|index| {
                let input = lower + settings.knee_db * index as f32 / 32.0;
                [input, output(input, 0.0)]
            })
            .collect()
    } else {
        vec![[settings.threshold_db, output(settings.threshold_db, 0.0)]]
    };
    let points = (0..=160)
        .map(|index| output(-72.0 + 84.0 * index as f32 / 160.0, settings.curve))
        .collect();
    (
        points,
        serde_json::json!({"minimum": minimum, "knee": knee}),
    )
}

pub fn insertion_index(effects: &[EffectInstance], before: Option<Id>) -> daw_core::Result<usize> {
    match before {
        None => Ok(effects.len()),
        Some(id) => effects
            .iter()
            .position(|unit| unit.id == id)
            .ok_or_else(|| Error("The destination effect is unavailable".into())),
    }
}

impl Request {
    pub fn is_parameter(&self) -> bool {
        self.operation == Operation::Parameter
    }

    fn is_live_modulation_edit(&self) -> bool {
        self.operation == Operation::Modulation
            && self
                .modulation
                .as_ref()
                .is_some_and(crate::effect_modulation::Request::supports_live_preview)
    }

    pub fn supports_live_preview(&self) -> bool {
        self.is_parameter() || self.is_live_modulation_edit()
    }

    pub fn finishes_preview(&self) -> bool {
        (self.is_parameter() && self.parameters.is_some()) || self.is_live_modulation_edit()
    }

    pub fn edit(&self, project: &Project, target: EffectChainTarget) -> daw_core::Result<Edit> {
        let (chain, compact) = project
            .effect_chain(target)
            .ok_or_else(|| Error("The effect chain is unavailable".into()))?;
        let index = insertion_index(chain, Some(self.id))?;
        if matches!(self.operation, Operation::Move | Operation::Duplicate) {
            let duplicate = self.operation == Operation::Duplicate;
            let boundary = if duplicate {
                index + 1
            } else {
                insertion_index(chain, self.before)?
            };
            return project
                .transfer_effects(target, target, &[self.id], boundary, duplicate)
                .map(|transfer| transfer.edit);
        }
        let mut effects = chain.to_vec();
        let unit = &mut effects[index].unit;
        match self.operation {
            Operation::Remove => {
                effects.remove(index);
            }
            Operation::Power | Operation::Collapse => {
                let setting = if self.operation == Operation::Power {
                    unit.enabled_mut()
                } else {
                    unit.collapsed_mut()
                };
                *setting.ok_or_else(|| Error("This effect control is unavailable".into()))? = self
                    .enabled
                    .ok_or_else(|| Error("Missing effect control value".into()))?;
            }
            Operation::Parameter => self.set_parameter(unit)?,
            Operation::MoveBand => self.move_band(unit)?,
            Operation::Modulation => self
                .modulation
                .as_ref()
                .ok_or_else(|| Error("Missing modulation edit".into()))?
                .apply(unit)?,
            Operation::AddBand | Operation::RemoveBand => {
                self.edit_band(unit)?;
            }
            Operation::Move | Operation::Duplicate => {
                unreachable!("handled by the chain transaction")
            }
        }
        Ok(target.edit(effects, compact))
    }

    fn move_band(&self, unit: &mut EffectSettings) -> daw_core::Result<()> {
        fn move_before<T>(
            items: &mut Vec<T>,
            id: Id,
            before: Option<Id>,
            identify: impl Fn(&T) -> Id,
        ) -> daw_core::Result<()> {
            let missing = || Error("The effect band is unavailable".into());
            let source = items
                .iter()
                .position(|item| identify(item) == id)
                .ok_or_else(missing)?;
            let boundary = match before {
                Some(before) => items
                    .iter()
                    .position(|item| identify(item) == before)
                    .ok_or_else(missing)?,
                None => items.len(),
            };
            let target = boundary - usize::from(source < boundary);
            if source != target {
                let band = items.remove(source);
                items.insert(target, band);
            }
            Ok(())
        }

        let id = self
            .band_id
            .ok_or_else(|| Error("Missing effect band".into()))?;
        match unit {
            EffectSettings::MultibandEq(eq) => {
                move_before(&mut eq.bands, id, self.before, |band| band.id)
            }
            EffectSettings::MultibandCompressor(comp) => {
                let mut presentation = if comp.presentation.is_empty() {
                    comp.bands.iter().map(|band| band.id).collect()
                } else {
                    comp.presentation.clone()
                };
                move_before(&mut presentation, id, self.before, |id| *id)?;
                comp.presentation = presentation;
                Ok(())
            }
            EffectSettings::Exciter(exciter) => {
                move_before(&mut exciter.bands, id, self.before, |band| band.id)
            }
            _ => Err(Error("This effect does not support band reordering".into())),
        }
    }

    fn edit_band(&self, unit: &mut EffectSettings) -> daw_core::Result<()> {
        let unavailable = || Error("The effect band is unavailable".into());
        if self.operation == Operation::AddBand {
            match unit {
                EffectSettings::MultibandEq(eq) => {
                    eq.bands.push(Default::default());
                }
                EffectSettings::MultibandCompressor(comp) => {
                    comp.add_band().ok_or_else(unavailable)?;
                }
                EffectSettings::Exciter(exciter) => {
                    exciter.add_band().ok_or_else(unavailable)?;
                }
                _ => return Err(unavailable()),
            }
        } else if self.band_ids.is_some() {
            let (eq, ids) = self.multiband_eq_band_selection(unit)?;
            eq.remove_bands(ids);
        } else {
            let id = self
                .band_id
                .filter(|id| unit.band_ids().any(|band| band == *id))
                .ok_or_else(unavailable)?;
            match unit {
                EffectSettings::MultibandEq(eq) => eq.remove_band(id),
                EffectSettings::MultibandCompressor(comp) => comp.remove_band(id),
                EffectSettings::Exciter(exciter) => exciter.remove_band(id),
                _ => return Err(unavailable()),
            }
        }
        Ok(())
    }

    fn multiband_eq_band_selection<'a>(
        &self,
        unit: &'a mut EffectSettings,
    ) -> daw_core::Result<(&'a mut daw_core::MultibandEqSettings, &[Id])> {
        let unavailable = || Error("The effect band selection is unavailable".into());
        let EffectSettings::MultibandEq(eq) = unit else {
            return Err(unavailable());
        };
        let ids = self.band_ids.as_deref().ok_or_else(unavailable)?;
        if self.band.is_some()
            || self.band_id.is_some()
            || ids.is_empty()
            || !ids
                .iter()
                .all(|id| eq.bands.iter().any(|band| band.id == *id))
        {
            return Err(unavailable());
        }
        Ok((eq, ids))
    }

    // Change one authored scalar. Use the typed effect deserializer and validation so
    // native controls use the same bounds as manifests and other clients.
    fn set_parameter(&self, unit: &mut EffectSettings) -> daw_core::Result<()> {
        let invalid = || Error("The value is outside this effect parameter's range".into());
        if self.band_ids.is_some() {
            if self.field.as_deref() != Some("enabled") || self.parameters.is_some() {
                return Err(invalid());
            }
            let enabled = self
                .value
                .as_ref()
                .and_then(Value::as_bool)
                .ok_or_else(invalid)?;
            let (eq, ids) = self.multiband_eq_band_selection(unit)?;
            eq.set_bands_enabled(ids, enabled);
            return Ok(());
        }
        let fields = match &self.parameters {
            Some(fields) if self.field.is_none() && self.value.is_none() && !fields.is_empty() => {
                fields
                    .iter()
                    .map(|(key, value)| (key.as_str(), value))
                    .collect()
            }
            None => vec![(
                self.field.as_deref().ok_or_else(invalid)?,
                self.value.as_ref().ok_or_else(invalid)?,
            )],
            _ => return Err(invalid()),
        };
        if matches!(
            unit,
            EffectSettings::Missing { .. } | EffectSettings::Hosted(_)
        ) {
            return Err(Error(
                "This effect does not expose native parameter editing".into(),
            ));
        }
        let mut stored = serde_json::to_value(&*unit).map_err(|_| invalid())?;
        let mut state = &mut stored["state"];
        if let Some(index) = self.band {
            state = state
                .get_mut("bands")
                .and_then(|bands| bands.get_mut(index))
                .ok_or_else(invalid)?;
            let id = state
                .get("id")
                .and_then(Value::as_str)
                .and_then(|id| Id::try_parse(id).ok());
            if id != self.band_id {
                return Err(Error("The effect band has changed".into()));
            }
        }
        for (field, value) in fields {
            if matches!(
                field,
                "id" | "version" | "collapsed" | "modulation_open" | "modulations" | "presentation"
            ) || (self.band.is_none() && field == "enabled")
            {
                return Err(invalid());
            }
            let slot = state.get_mut(field).ok_or_else(invalid)?;
            *slot = match (&*slot, value) {
                (Value::Number(current), Value::Number(proposed)) if current.is_u64() => {
                    let number = proposed
                        .as_f64()
                        .filter(|v| v.fract() == 0.0 && (0.0..=f64::from(u32::MAX)).contains(v))
                        .ok_or_else(invalid)?;
                    Value::from(number as u32)
                }
                (Value::Number(current), Value::Number(proposed)) if current.is_i64() => {
                    let number = proposed
                        .as_f64()
                        .filter(|v| {
                            v.fract() == 0.0
                                && (f64::from(i32::MIN)..=f64::from(i32::MAX)).contains(v)
                        })
                        .ok_or_else(invalid)?;
                    Value::from(number as i32)
                }
                (Value::Number(_), Value::Number(_))
                | (Value::Bool(_), Value::Bool(_))
                | (Value::String(_), Value::String(_)) => value.clone(),
                _ => return Err(invalid()),
            };
        }
        let replacement: EffectSettings = serde_json::from_value(stored).map_err(|_| invalid())?;
        if std::mem::discriminant(unit) != std::mem::discriminant(&replacement)
            || !replacement.valid()
        {
            return Err(invalid());
        }
        *unit = replacement;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn multiband_selection_actions_reject_stale_bands_and_preserve_unselected_bands() {
        let effect = EffectInstance::multiband_equalizer();
        let mut unit = effect.unit;
        let EffectSettings::MultibandEq(eq) = &mut unit else {
            unreachable!()
        };
        eq.bands.extend([Default::default(), Default::default()]);
        let ids: Vec<_> = eq.bands.iter().map(|band| band.id).collect();
        let request = |operation, targets: &[Id]| -> Request {
            serde_json::from_value(serde_json::json!({
                "operation": operation,
                "id": effect.id,
                "band_id": null,
                "band_ids": targets,
                "field": "enabled",
                "value": false,
            }))
            .unwrap()
        };

        let stale = [ids[0], Id::new_v4()];
        let original = unit.clone();
        assert!(
            request("parameter", &stale)
                .set_parameter(&mut unit)
                .is_err()
        );
        assert!(request("remove_band", &stale).edit_band(&mut unit).is_err());
        assert_eq!(unit, original);
        request("parameter", &ids[..2])
            .set_parameter(&mut unit)
            .unwrap();
        let EffectSettings::MultibandEq(eq) = &unit else {
            unreachable!()
        };
        assert!(!eq.bands[0].enabled && !eq.bands[1].enabled && eq.bands[2].enabled);
        request("remove_band", &ids[..2])
            .edit_band(&mut unit)
            .unwrap();
        let EffectSettings::MultibandEq(eq) = &unit else {
            unreachable!()
        };
        assert_eq!(eq.bands.len(), 1);
        assert_eq!(eq.bands[0].id, ids[2]);
    }
}
