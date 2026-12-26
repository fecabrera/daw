use daw_core::{
    EffectChainTarget, EffectSettings, Error, Id, Modulation, ModulationParameter as P,
    ModulationSourceId, Project,
};
use daw_unit_core::{
    AudioSidechain, HARMONIC_BAND_NAMES, ModulationDestinationSettings, ModulationScope,
    ModulationSourceInfo,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    ffi::{CStr, CString, c_char},
    ptr,
};

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Destination {
    parameter: P,
    target: Option<Id>,
}

#[derive(Clone, Serialize)]
pub(super) struct Choice {
    destination: Destination,
    label: String,
    group: Option<String>,
    limit: f32,
    #[serde(skip_serializing_if = "Option::is_none")]
    sources: Option<Vec<serde_json::Value>>,
}

impl Choice {
    pub(super) fn hosted(parameter: &daw_unit_core::HostedParameterBinding) -> Self {
        Self {
            destination: Destination {
                parameter: P::HostedValue,
                target: Some(parameter.target),
            },
            label: parameter.definition.name.clone(),
            group: None,
            limit: parameter.amount_limit(),
            sources: None,
        }
    }

    pub(super) fn component(
        parameter: P,
        target: Option<Id>,
        group: Option<String>,
        sources: Option<Vec<serde_json::Value>>,
    ) -> Self {
        Self {
            destination: Destination { parameter, target },
            label: parameter.label().into(),
            group,
            limit: parameter.limit(),
            sources,
        }
    }
}

fn parameters<S: ModulationDestinationSettings>(_: &S) -> &'static [P] {
    S::MODULATION_PARAMETERS
}

fn destinations(unit: &EffectSettings) -> Vec<Choice> {
    let mut choices = Vec::new();
    let mut add = |parameter: P, target, label: String, group, limit| {
        choices.push(Choice {
            destination: Destination { parameter, target },
            label,
            group,
            limit,
            sources: None,
        });
    };
    let root = match unit {
        EffectSettings::MultibandEq(s) => {
            for (i, band) in s.bands.iter().enumerate() {
                for p in [P::EqBandGain, P::EqBandFrequency, P::EqBandQ] {
                    add(
                        p,
                        Some(band.id),
                        p.label().into(),
                        Some(format!("Band {}", i + 1)),
                        p.limit(),
                    );
                }
            }
            &[P::Level][..]
        }
        EffectSettings::MultibandCompressor(s) => {
            for (i, band) in s.bands.iter().enumerate() {
                for p in [
                    P::CompressorThreshold,
                    P::CompressorRatio,
                    P::CompressorAttack,
                    P::CompressorRelease,
                    P::CompressorKnee,
                    P::Level,
                ] {
                    add(
                        p,
                        Some(band.id),
                        p.label().into(),
                        Some(format!("Band {}", i + 1)),
                        p.limit(),
                    );
                }
            }
            &[P::Level, P::DryWet][..]
        }
        EffectSettings::Exciter(s) => {
            for (i, band) in s.bands.iter().enumerate() {
                for p in [P::SaturatorDrive, P::Level, P::DryWet] {
                    add(
                        p,
                        Some(band.id),
                        p.label().into(),
                        Some(format!("Band {}", i + 1)),
                        p.limit(),
                    );
                }
            }
            &[P::Level, P::DryWet][..]
        }
        EffectSettings::HarmonicLift(s) => {
            for (band, name) in s.bands.iter().zip(HARMONIC_BAND_NAMES) {
                for p in [P::EqBandGain, P::EqBandFrequency] {
                    add(
                        p,
                        Some(band.id),
                        format!("{name} · {}", p.label()),
                        None,
                        p.limit(),
                    );
                }
            }
            &[
                P::HarmonicInput,
                P::HarmonicDrive,
                P::HarmonicPush,
                P::HarmonicLimit,
                P::Level,
                P::DryWet,
            ][..]
        }
        EffectSettings::Hosted(s) => {
            for parameter in s
                .parameters
                .iter()
                .filter(|p| p.definition.accepts_modulation())
            {
                add(
                    P::HostedValue,
                    Some(parameter.target),
                    parameter.definition.name.clone(),
                    None,
                    parameter.amount_limit(),
                );
            }
            &[][..]
        }
        EffectSettings::Eq3(s) => parameters(s),
        EffectSettings::AutoFilter(s) => parameters(s),
        EffectSettings::Filter(s) => parameters(s),
        EffectSettings::Drive(s) => parameters(s),
        EffectSettings::DriveV2(s) => parameters(s),
        EffectSettings::Compressor(s) | EffectSettings::Expander(s) => parameters(s),
        EffectSettings::Limiter(s) => parameters(s),
        EffectSettings::Ott(s) => parameters(s),
        EffectSettings::DirectionMixer(s) => parameters(s),
        EffectSettings::StereoSpread(s) => parameters(s),
        EffectSettings::Saturator(s) => parameters(s),
        EffectSettings::Bitcrusher(s) => parameters(s),
        EffectSettings::TransientShaper(s) => parameters(s),
        EffectSettings::Chorus(s) => parameters(s),
        EffectSettings::PlateReverb(s) => parameters(s),
        EffectSettings::AmbientReverb(s) => parameters(s),
        EffectSettings::ShimmerReverb(s) => parameters(s),
        _ => &[],
    };
    for &p in root {
        let label = if matches!(unit, EffectSettings::MultibandEq(_)) {
            "Output · Gain"
        } else {
            p.label()
        };
        add(p, None, label.into(), None, p.limit());
    }
    choices
}

#[derive(Deserialize)]
#[serde(tag = "operation", rename_all = "snake_case")]
pub enum Request {
    Open {
        enabled: bool,
    },
    Add,
    Remove {
        id: Id,
    },
    Duplicate {
        id: Id,
    },
    Copy {
        id: Id,
        before: Option<Id>,
    },
    Move {
        id: Id,
        before: Option<Id>,
    },
    Assign {
        id: Id,
        destination: Destination,
    },
    Source {
        id: Id,
        source: Option<ModulationSourceId>,
        track: Option<Id>,
    },
    Power {
        id: Id,
        enabled: bool,
    },
    Amount {
        id: Id,
        amount: f32,
    },
    Sidechain {
        id: Id,
        settings: AudioSidechain,
    },
}

impl Request {
    pub fn supports_live_preview(&self) -> bool {
        matches!(self, Self::Amount { .. } | Self::Sidechain { .. })
    }

    pub fn apply(&self, unit: &mut EffectSettings) -> daw_core::Result<()> {
        use Request::*;
        let unavailable = || Error("The modulation connection is unavailable".into());
        if let Open { enabled } = self {
            let mut stored = serde_json::to_value(&*unit).map_err(|_| unavailable())?;
            if unit.modulation_routes_mut().is_none()
                || !stored["state"]["modulation_open"].is_boolean()
            {
                return Err(unavailable());
            }
            stored["state"]["modulation_open"] = (*enabled).into();
            *unit = serde_json::from_value(stored).map_err(|_| unavailable())?;
            return Ok(());
        }
        let choices = destinations(unit);
        let routes = unit.modulation_routes_mut().ok_or_else(unavailable)?;
        self.apply_routes(routes, &choices)
    }

    pub(super) fn apply_routes(
        &self,
        routes: &mut Vec<Modulation>,
        choices: &[Choice],
    ) -> daw_core::Result<()> {
        use Request::*;
        let unavailable = || Error("The modulation connection is unavailable".into());
        let position = |id| {
            routes
                .iter()
                .position(|route| route.id == id)
                .ok_or_else(unavailable)
        };
        let index = match *self {
            Open { .. } => return Err(unavailable()),
            Add => {
                let target = choices.first().ok_or_else(unavailable)?.destination;
                let mut route = Modulation::new(target.parameter);
                route.target = target.target;
                routes.push(route);
                return Ok(());
            }
            Remove { id } => {
                routes.remove(position(id)?);
                return Ok(());
            }
            Duplicate { id } | Copy { id, .. } => {
                let index = position(id)?;
                let insertion = match *self {
                    Copy { before, .. } => {
                        before.map(position).transpose()?.unwrap_or(routes.len())
                    }
                    _ => index + 1,
                };
                let mut copy = routes[index];
                copy.id = Id::new_v4();
                routes.insert(insertion, copy);
                return Ok(());
            }
            Move { id, before } => {
                let from = position(id)?;
                let to = before.map(position).transpose()?.unwrap_or(routes.len());
                let route = routes.remove(from);
                routes.insert(to - usize::from(from < to), route);
                return Ok(());
            }
            Assign { id, .. }
            | Source { id, .. }
            | Power { id, .. }
            | Amount { id, .. }
            | Sidechain { id, .. } => position(id)?,
        };
        let route = &mut routes[index];
        match *self {
            Assign { destination, .. } => {
                let limit = choices
                    .iter()
                    .find(|choice| choice.destination == destination)
                    .ok_or_else(unavailable)?
                    .limit;
                route.parameter = destination.parameter;
                route.target = destination.target;
                route.amount = route.amount.clamp(-limit, limit);
            }
            Source { source, track, .. } => {
                route.source = source;
                route.sidechain = track.map(|track| {
                    route
                        .sidechain
                        .filter(|old| old.track == track)
                        .unwrap_or_else(|| AudioSidechain::new(track))
                });
            }
            Power { enabled, .. } => route.enabled = enabled,
            Amount { amount, .. } => route.amount = amount,
            Sidechain { settings, .. }
                if route
                    .sidechain
                    .is_some_and(|old| old.track == settings.track) =>
            {
                route.sidechain = Some(settings)
            }
            _ => return Err(unavailable()),
        }
        Ok(())
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_audio_effect_modulation(
    audio: *const crate::TimelineAudio,
    track: *const c_char,
    effect: *const c_char,
) -> *mut c_char {
    let parse = |input| {
        unsafe { CStr::from_ptr(input) }
            .to_str()
            .ok()
            .and_then(|id| Id::try_parse(id).ok())
    };
    let Some(id) = parse(effect) else {
        return ptr::null_mut();
    };
    let owner = if track.is_null() {
        None
    } else {
        let Some(track) = parse(track) else {
            return ptr::null_mut();
        };
        Some(track)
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
    let target = owner.map_or(EffectChainTarget::Master, EffectChainTarget::Track);
    let beat_bus = owner
        .and_then(|owner| project.beat(owner))
        .map(|beat| beat.output.id);
    let Some((unit, bus)) = project.effect_chains().find_map(|(chain_target, chain)| {
        if chain_target == target
            || matches!(chain_target, EffectChainTarget::Layer { track, .. }
                if Some(track) == owner || Some(track) == beat_bus)
        {
            let bus = match chain_target {
                EffectChainTarget::Track(track) | EffectChainTarget::Layer { track, .. } => track,
                EffectChainTarget::Master => project.project_id,
            };
            chain
                .iter()
                .find(|unit| unit.id == id)
                .map(|unit| (unit, bus))
        } else {
            None
        }
    }) else {
        return ptr::null_mut();
    };
    let beat_output = owner
        .and_then(|id| project.beat(id))
        .map(|beat| beat.output_settings());
    let instrument = owner
        .and_then(|id| project.instrument_settings(id))
        .or(beat_output.as_ref());
    let sources = instrument
        .into_iter()
        .flat_map(|i| i.modulation_sources().map(move |s| (i.main.id, s)))
        .filter(|(_, s)| s.present && ModulationScope::Shared.accepts(s.scope))
        .map(|(output, s)| provider_source(s, output))
        .collect::<Vec<_>>();
    let sources = [sources, sidechain_sources(&project, bus)].concat();
    CString::new(json!({"destinations": destinations(&unit.unit), "sources": sources, "routes": unit.unit.modulations()}).to_string())
        .map_or(ptr::null_mut(), CString::into_raw)
}

pub(super) fn provider_source(source: ModulationSourceInfo<'_>, output: Id) -> Value {
    json!({"source": source.id, "group": source.group.name(source.layer_name),
           "group_id": source.group.owner(), "label": source.menu_name(output, source.layer_name)})
}

pub(super) fn sidechain_sources(project: &Project, bus: Id) -> Vec<Value> {
    project
        .sidechain_sources(bus)
        .into_iter()
        .map(|s| {
            json!({"track": s.id, "group": s.group, "label": s.name,
                        "beat": s.beat, "available": s.available})
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modulation_copy_uses_the_requested_boundary_and_preserves_sidechain_settings() {
        let original = Modulation {
            sidechain: Some(AudioSidechain::new(Id::new_v4())),
            amount: 0.75,
            enabled: false,
            ..Modulation::new(P::Level)
        };
        let next = Modulation::new(P::Level);
        let mut routes = vec![original, next];

        for before in [Some(original.id), None] {
            let index = if before.is_some() { 0 } else { routes.len() };
            Request::Copy {
                id: original.id,
                before,
            }
            .apply_routes(&mut routes, &[])
            .unwrap();
            let copy = routes.remove(index);
            assert!(routes.iter().all(|route| route.id != copy.id));
            assert_eq!(
                copy,
                Modulation {
                    id: copy.id,
                    ..original
                }
            );
            assert_eq!(routes, [original, next]);
        }

        assert!(
            Request::Copy {
                id: original.id,
                before: Some(Id::new_v4())
            }
            .apply_routes(&mut routes, &[])
            .is_err()
        );
        assert_eq!(routes, [original, next]);
    }
}
