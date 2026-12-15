use crate::effect_modulation::{Choice, Request, sidechain_sources};
use daw_core::{
    Error, Id, InstrumentComponent as Component, InstrumentSettings, Modulation, ModulationSourceId,
};
use daw_unit_core::{ModulationDestinationSettings, ModulationParameter as P, ModulationScope};
use serde_json::{Value, json};
use std::{
    ffi::{CStr, CString, c_char},
    ptr,
};

struct Unit<'a> {
    routes: &'a mut Vec<Modulation>,
    opened: &'a mut bool,
    scope: ModulationScope,
    parameters: &'static [P],
    targets: Vec<(Id, String)>,
    hosted: Vec<Choice>,
}

fn unavailable() -> Error {
    Error("The instrument modulation destination is unavailable".into())
}

fn unit(instrument: &mut InstrumentSettings, owner: Id, component: Component) -> Option<Unit<'_>> {
    let (envelopes, lfos, macros) = if instrument.bus(owner).is_some() {
        let bus = instrument.bus_mut(owner)?;
        (&mut bus.envelopes, &mut bus.lfos, &mut bus.macro_module)
    } else {
        let layer = instrument
            .layers
            .iter_mut()
            .find(|layer| layer.id == owner)?;
        match component {
            Component::Oscillators if !layer.oscillators.is_empty() => {
                return Some(Unit {
                    routes: &mut layer.oscillator_modulations,
                    opened: &mut layer.oscillator_modulation_open,
                    scope: ModulationScope::PerNote,
                    parameters: &[P::Level, P::Pitch, P::OscillatorCents],
                    hosted: Vec::new(),
                    targets: layer
                        .oscillators
                        .iter()
                        .enumerate()
                        .map(|(index, oscillator)| (oscillator.id, format!("Osc {}", index + 1)))
                        .collect(),
                });
            }
            Component::Sampler => {
                let sampler = layer.sampler.as_mut()?;
                return Some(Unit {
                    parameters: sampler.parameters(),
                    routes: &mut sampler.modulations,
                    opened: &mut sampler.modulation_open,
                    scope: ModulationScope::PerNote,
                    targets: Vec::new(),
                    hosted: Vec::new(),
                });
            }
            Component::Hosted => {
                let hosted = layer.hosted.as_mut()?.settings_mut()?;
                return Some(Unit {
                    routes: &mut hosted.modulations,
                    opened: &mut hosted.modulation_open,
                    scope: ModulationScope::Shared,
                    parameters: &[],
                    targets: Vec::new(),
                    hosted: hosted
                        .parameters
                        .iter()
                        .filter(|p| p.definition.accepts_modulation())
                        .map(Choice::hosted)
                        .collect(),
                });
            }
            Component::Noise => {
                let noise = layer.noise.as_mut()?;
                return Some(Unit {
                    parameters: &P::NOISE,
                    routes: &mut noise.modulations,
                    opened: &mut noise.modulation_open,
                    scope: ModulationScope::PerNote,
                    targets: Vec::new(),
                    hosted: Vec::new(),
                });
            }
            Component::Amplitude if layer.amplitude.present => {
                let amplitude = &mut layer.amplitude;
                return Some(Unit {
                    parameters: if amplitude.contour.is_some() {
                        &P::ENVELOPE
                    } else {
                        &[P::Amplitude]
                    },
                    routes: &mut amplitude.modulations,
                    opened: &mut amplitude.modulation_open,
                    scope: ModulationScope::PerNote,
                    targets: Vec::new(),
                    hosted: Vec::new(),
                });
            }
            _ => {}
        }
        (
            &mut layer.envelopes,
            &mut layer.lfos,
            &mut layer.macro_module,
        )
    };
    let (routes, opened, scope, parameters) = match component {
        Component::Lfo(id) => {
            let lfo = lfos.iter_mut().find(|item| item.id == id && item.present)?;
            (
                &mut lfo.modulations,
                &mut lfo.modulation_open,
                ModulationScope::Shared,
                &P::LFO[..],
            )
        }
        Component::Envelope(id) => {
            let env = envelopes
                .iter_mut()
                .find(|item| item.id == id && item.present)?;
            let scope = env.modulation_input_scope();
            (
                &mut env.modulations,
                &mut env.modulation_open,
                scope,
                &P::ENVELOPE[..],
            )
        }
        Component::Macros if macros.present => {
            return Some(Unit {
                routes: &mut macros.modulations,
                opened: &mut macros.modulation_open,
                scope: ModulationScope::Shared,
                parameters: &[],
                hosted: Vec::new(),
                targets: macros
                    .controls
                    .iter()
                    .enumerate()
                    .filter(|(_, control)| control.present)
                    .map(|(i, control)| (control.id, control.display_name(i).into_owned()))
                    .collect(),
            });
        }
        _ => return None,
    };
    Some(Unit {
        routes,
        opened,
        scope,
        parameters,
        targets: Vec::new(),
        hosted: Vec::new(),
    })
}

impl Unit<'_> {
    fn choices(
        &self,
        component: Component,
        sources: impl Fn(Option<Id>) -> Option<Vec<Value>>,
    ) -> Vec<Choice> {
        let mut choices = self.hosted.clone();
        let targeted: &[P] = match component {
            Component::Oscillators => &P::OSCILLATOR,
            Component::Macros => &[P::MacroValue],
            _ => &[],
        };
        for (id, group) in &self.targets {
            choices.extend(targeted.iter().map(|&parameter| {
                Choice::component(
                    parameter,
                    Some(*id),
                    Some(group.clone()),
                    sources(Some(*id)),
                )
            }));
        }
        choices.extend(self.parameters.iter().map(|&parameter| {
            Choice::component(
                parameter,
                None,
                (component == Component::Oscillators).then(|| "Out".into()),
                sources(None),
            )
        }));
        choices
    }
}

pub(super) fn apply(
    instrument: &mut InstrumentSettings,
    owner: Id,
    component: Component,
    request: &Request,
) -> daw_core::Result<()> {
    let unit = unit(instrument, owner, component).ok_or_else(unavailable)?;
    if let Request::Open { enabled } = request {
        *unit.opened = *enabled;
        return Ok(());
    }
    let choices = unit.choices(component, |_| None);
    request.apply_routes(unit.routes, &choices)
}

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_audio_instrument_modulation(
    audio: *const crate::TimelineAudio,
    track: *const c_char,
    owner: *const c_char,
    component: *const c_char,
) -> *mut c_char {
    fn parse(raw: *const c_char) -> Option<Id> {
        if raw.is_null() {
            return None;
        }
        Id::try_parse(unsafe { CStr::from_ptr(raw) }.to_str().ok()?).ok()
    }
    let (Some(track), Some(owner)) = (parse(track), parse(owner)) else {
        return ptr::null_mut();
    };
    if audio.is_null() || component.is_null() {
        return ptr::null_mut();
    }
    let Ok(component) = serde_json::from_slice(unsafe { CStr::from_ptr(component) }.to_bytes())
    else {
        return ptr::null_mut();
    };
    let Some(project) = (unsafe { &*audio })
        .shared
        .reading
        .lock()
        .unwrap()
        .arrangement
        .clone()
    else {
        return ptr::null_mut();
    };
    let Some(instrument) = project.instrument_settings(track) else {
        return ptr::null_mut();
    };
    let mut copy = instrument.clone();
    let Some(unit) = unit(&mut copy, owner, component) else {
        return ptr::null_mut();
    };
    let nodes: Vec<_> = instrument.provider_destinations().collect();
    let audio_sources = sidechain_sources(&project, project.audio_bus_owner(track));
    let sources = |destination: Option<Id>| {
        instrument
            .modulation_sources()
            .filter(|source| source.present && unit.scope.accepts(source.scope))
            .filter(|source| {
                destination.is_none_or(|id| {
                    let destination = ModulationSourceId {
                        layer: owner,
                        unit: id,
                    };
                    !daw_unit_core::modulation_would_cycle(&nodes, destination, source.id)
                })
            })
            .map(|source| {
                json!({"source": source.id, "group": source.layer_name, "group_id": source.id.layer,
                                "label": source.display_name()})
            })
            .chain(audio_sources.iter().cloned())
            .collect::<Vec<_>>()
    };
    let choices = unit.choices(component, |target| match component {
        Component::Envelope(id) | Component::Lfo(id) => Some(sources(Some(id))),
        Component::Macros => Some(sources(target)),
        _ => None,
    });
    CString::new(
        json!({"destinations": choices, "sources": sources(None), "routes": unit.routes})
            .to_string(),
    )
    .map_or(ptr::null_mut(), CString::into_raw)
}
