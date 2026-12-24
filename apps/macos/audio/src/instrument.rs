use daw_core::{Edit, Error, Id, InstrumentComponent, Project, SamplerInput};
use serde::Deserialize;
use serde_json::Value;

#[derive(Deserialize)]
#[serde(tag = "operation", rename_all = "snake_case")]
pub enum Request {
    AddLayer,
    RemoveLayers {
        layers: Vec<Id>,
    },
    PlaceLayers {
        layers: Vec<Id>,
        before: Option<Id>,
        duplicate: bool,
    },
    RemoveComponent {
        owner: Id,
        component: InstrumentComponent,
    },
    ReplaceSource {
        owner: Id,
        type_id: String,
    },
    SplitAmplitudeEnvelope {
        owner: Id,
    },
    RemoveComponents {
        owner: Id,
        components: Vec<InstrumentComponent>,
    },
    TransferComponents {
        transfer: ComponentDrop,
    },
    MoveStrip {
        owner: Id,
        strip: Strip,
        id: Id,
        index: usize,
    },
    RemoveMacro {
        owner: Id,
        id: Id,
    },
    Parameters {
        owner: Id,
        path: Vec<String>,
        values: Vec<Parameter>,
    },
    Parameter {
        owner: Id,
        path: Vec<String>,
        value: Value,
    },
    Modulation {
        owner: Id,
        component: InstrumentComponent,
        modulation: crate::effect_modulation::Request,
    },
    Sample {
        owner: Id,
        asset: Option<Id>,
    },
}

#[derive(Deserialize)]
pub struct ComponentDrop {
    source: Id,
    destination: Id,
    components: Vec<InstrumentComponent>,
    before: Option<InstrumentComponent>,
    destination_index: Option<usize>,
    duplicate: bool,
}

impl ComponentDrop {
    fn oscillator(&self) -> Option<InstrumentComponent> {
        match self.components.as_slice() {
            [component @ InstrumentComponent::Oscillator(_)] => Some(*component),
            _ => None,
        }
    }

    pub fn enabled(&self, project: &Project, track: Id) -> bool {
        self.oscillator().map_or_else(
            || {
                project.can_transfer_components(
                    track,
                    self.source,
                    self.destination,
                    &self.components,
                    self.duplicate,
                )
            },
            |component| {
                project.can_transfer_component(
                    track,
                    self.source,
                    self.destination,
                    component,
                    self.duplicate,
                )
            },
        )
    }

    fn edit(
        &self,
        project: &Project,
        track: Id,
        instrument: &daw_core::InstrumentSettings,
    ) -> daw_core::Result<Edit> {
        if let Some(component) = self.oscillator() {
            if !self.enabled(project, track) {
                return Err(Error(
                    "That layer cannot receive the oscillator strip".into(),
                ));
            }
            return Ok(Edit::TransferInstrumentComponent {
                track_id: track,
                source: self.source,
                destination: self.destination,
                component,
                destination_index: self.destination_index,
                duplicate: self.duplicate,
            });
        }
        let visible = instrument
            .bus(self.destination)
            .map(|owner| owner.visible_units())
            .or_else(|| {
                instrument
                    .layers
                    .iter()
                    .find(|layer| layer.id == self.destination)
                    .map(|layer| layer.visible_units())
            })
            .ok_or_else(|| Error("The destination layer is unavailable".into()))?;
        let retained = |component: &&InstrumentComponent| {
            component.is_source()
                || !self.components.contains(component)
                || (**component != InstrumentComponent::Macros
                    && (self.source != self.destination || self.duplicate))
        };
        let boundary = match self.before {
            Some(before) => visible
                .iter()
                .position(|component| *component == before)
                .ok_or_else(|| Error("The drop position is unavailable".into()))?,
            None => visible.len(),
        };
        // The group edit inserts a new source before the movable components.
        let incoming_source = self
            .components
            .iter()
            .any(|component| component.is_source())
            && !visible.iter().any(|component| component.is_source());
        let pinned = usize::from(incoming_source || visible.first().is_some_and(|c| c.is_source()));
        let index = (visible[..boundary].iter().filter(retained).count()
            + usize::from(incoming_source))
        .max(pinned);
        project
            .component_group_transfer(
                track,
                self.source,
                self.destination,
                &self.components,
                index,
                self.duplicate,
            )
            .map(|result| result.edit)
    }
}

#[cfg(test)]
mod component_drop_tests {
    use super::*;

    #[test]
    fn unit_menu_edits_replace_sources_and_split_amplitude_envelopes() {
        let mut project = Project::default();
        let track = project.add_midi_track().unwrap();
        let snapshot = project.instrument_snapshot(track).unwrap();
        let owner = snapshot.layers[0].id;
        let replace_source = |type_id| {
            serde_json::from_value::<Request>(serde_json::json!({
                "operation": "replace_source", "owner": owner, "type_id": type_id,
            }))
            .unwrap()
            .edit(&project, track)
        };
        assert!(replace_source("daw.oscillator").is_err());
        assert!(replace_source("daw.envelope").is_err());
        let replacement = replace_source("daw.noise").unwrap();
        project = project.edited(replacement).unwrap();
        let snapshot = project.instrument_snapshot(track).unwrap();
        assert_eq!(
            snapshot.layers[0].visible_components(),
            [InstrumentComponent::Noise, InstrumentComponent::Amplitude]
        );
        let split = serde_json::from_value::<Request>(serde_json::json!({
            "operation": "split_amplitude_envelope", "owner": owner,
        }))
        .unwrap();
        project = project
            .edited(split.edit(&project, track).unwrap())
            .unwrap();
        let snapshot = project.instrument_snapshot(track).unwrap();
        assert!(snapshot.layers[0].amplitude.contour.is_none());
        assert!(
            snapshot
                .envelope_lane
                .envelopes
                .iter()
                .any(|envelope| envelope.present)
        );
        assert!(split.edit(&project, track).is_err());
    }

    #[test]
    fn drop_before_existing_module_accounts_for_pinned_and_merged_units() {
        use InstrumentComponent::{Amplitude, Envelope, Macros, Oscillators};

        let mut project = Project::default();
        let track = project.add_midi_track().unwrap();
        let original = project.tracks[0].instrument.as_mut().unwrap();
        original.layers[0].oscillators = vec![daw_unit_core::OscillatorSettings::default()];
        original.layers[0].macro_module.add();
        let mut destination = daw_unit_core::InstrumentLayerSettings::default();
        destination.macro_module.add();
        destination.envelopes[0].present = true;
        destination.amplitude.install(false);
        let envelope = Envelope(destination.envelopes[0].id);
        original.layers.push(destination);
        let source = original.layers[0].id;
        let destination = original.layers[1].id;
        let snapshot = project.instrument_snapshot(track).unwrap();
        for duplicate in [false, true] {
            let transfer = ComponentDrop {
                source,
                destination,
                components: vec![Oscillators, Macros],
                before: Some(Amplitude),
                destination_index: None,
                duplicate,
            };
            assert!(transfer.enabled(&project, track));
            let next = project
                .edited(transfer.edit(&project, track, &snapshot).unwrap())
                .unwrap();
            let updated = next.instrument_snapshot(track).unwrap();
            assert_eq!(
                updated.layers[1].visible_components(),
                [Oscillators, envelope, Macros, Amplitude]
            );
            assert_eq!(updated.layers[1].macro_module.controls.len(), 2);
            assert_eq!(!updated.layers[0].oscillators.is_empty(), duplicate);
        }
        assert_eq!(project.instrument_snapshot(track).unwrap(), snapshot);
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Strip {
    Oscillator,
    Macro,
}

#[derive(Deserialize)]
pub struct Parameter {
    path: Vec<String>,
    value: Value,
}

impl Request {
    pub fn is_parameter(&self) -> bool {
        match self {
            Self::Parameter { .. } | Self::Parameters { .. } => true,
            Self::Modulation { modulation, .. } => modulation.supports_live_preview(),
            _ => false,
        }
    }

    pub fn edit(&self, project: &Project, track: Id) -> daw_core::Result<Edit> {
        let unavailable = || Error("The instrument or component is unavailable".into());
        let mut instrument = project.instrument_snapshot(track).ok_or_else(unavailable)?;
        match self {
            Self::TransferComponents { transfer } => {
                return transfer.edit(project, track, &instrument);
            }
            Self::AddLayer => instrument
                .layers
                .push(daw_unit_core::InstrumentLayerSettings {
                    name: format!("Layer {}", instrument.layers.len() + 1),
                    ..Default::default()
                }),
            Self::RemoveLayers { layers } => {
                return Ok(Edit::RemoveInstrumentLayers {
                    track_id: track,
                    layers: layers.clone(),
                });
            }
            Self::PlaceLayers {
                layers,
                before,
                duplicate,
            } => {
                let selected: Vec<_> = instrument
                    .layers
                    .iter()
                    .filter(|layer| layers.contains(&layer.id))
                    .collect();
                if selected.is_empty() || selected.len() != layers.len() {
                    return Err(unavailable());
                }
                let boundary = match before {
                    Some(id) => instrument
                        .layers
                        .iter()
                        .position(|layer| layer.id == *id)
                        .ok_or_else(unavailable)?,
                    None => instrument.layers.len(),
                };
                if *duplicate {
                    if selected.iter().any(|layer| !layer.can_duplicate_hosted()) {
                        return Err(Error(
                            "The hosted source must finish saving its state before duplication"
                                .into(),
                        ));
                    }
                    let copies = daw_unit_core::InstrumentLayerSettings::duplicate_group(&selected);
                    instrument.layers.splice(boundary..boundary, copies);
                } else {
                    let insertion = instrument.layers[..boundary]
                        .iter()
                        .filter(|layer| !layers.contains(&layer.id))
                        .count();
                    let moved: Vec<_> = selected.into_iter().cloned().collect();
                    instrument
                        .layers
                        .retain(|layer| !layers.contains(&layer.id));
                    instrument.layers.splice(insertion..insertion, moved);
                }
            }
            Self::RemoveComponent { owner, component } => {
                let changed = if let Some(bus) = instrument.bus_mut(*owner) {
                    bus.remove_components(&[*component])
                } else {
                    instrument
                        .layers
                        .iter_mut()
                        .find(|layer| layer.id == *owner)
                        .and_then(|layer| match component {
                            InstrumentComponent::Oscillator(id) => {
                                Some(layer.remove_oscillator(*id).is_some())
                            }
                            _ => layer.remove_components(&[*component]),
                        })
                };
                changed.filter(|changed| *changed).ok_or_else(unavailable)?;
            }
            Self::ReplaceSource { owner, type_id } => {
                let layer = instrument
                    .layers
                    .iter_mut()
                    .find(|layer| layer.id == *owner)
                    .ok_or_else(unavailable)?;
                if !daw_core::instrument_catalog::replace_layer_source(layer, type_id) {
                    return Err(unavailable());
                }
            }
            Self::SplitAmplitudeEnvelope { owner } => {
                let midi = project
                    .tracks
                    .iter()
                    .any(|node| node.id == track && node.kind == daw_core::TrackKind::Midi);
                if !midi || !instrument.split_amplitude_envelope(*owner) {
                    return Err(unavailable());
                }
            }
            Self::RemoveComponents { owner, components } => {
                let changed = if let Some(bus) = instrument.bus_mut(*owner) {
                    bus.remove_components(components)
                } else {
                    instrument
                        .layers
                        .iter_mut()
                        .find(|layer| layer.id == *owner)
                        .and_then(|layer| layer.remove_components(components))
                };
                changed.filter(|changed| *changed).ok_or_else(unavailable)?;
            }
            Self::MoveStrip {
                owner,
                strip,
                id,
                index,
            } => match strip {
                Strip::Oscillator => {
                    let layer = instrument
                        .layers
                        .iter_mut()
                        .find(|layer| layer.id == *owner)
                        .ok_or_else(unavailable)?;
                    move_strip(
                        &mut layer.oscillators,
                        *index,
                        |source| source.id == *id,
                        |_| true,
                    )
                    .ok_or_else(unavailable)?;
                }
                Strip::Macro => {
                    let module = macro_module(&mut instrument, *owner).ok_or_else(unavailable)?;
                    move_strip(
                        &mut module.controls,
                        *index,
                        |control| control.id == *id,
                        |control| control.present,
                    )
                    .ok_or_else(unavailable)?;
                }
            },
            Self::RemoveMacro { owner, id } => {
                let module = macro_module(&mut instrument, *owner).ok_or_else(unavailable)?;
                let control = module
                    .controls
                    .iter_mut()
                    .find(|control| control.id == *id && control.present)
                    .ok_or_else(unavailable)?;
                control.present = false;
            }
            Self::Parameter { owner, path, value } => {
                set_owner_parameters(
                    &mut instrument,
                    *owner,
                    std::iter::once((path.clone(), value)),
                )?;
            }
            Self::Parameters {
                owner,
                path,
                values,
            } => {
                set_owner_parameters(
                    &mut instrument,
                    *owner,
                    values.iter().map(|field| {
                        (
                            [path.as_slice(), field.path.as_slice()].concat(),
                            &field.value,
                        )
                    }),
                )?;
            }
            Self::Modulation {
                owner,
                component,
                modulation,
            } => {
                crate::instrument_modulation::apply(
                    &mut instrument,
                    *owner,
                    *component,
                    modulation,
                )?;
            }
            Self::Sample { owner, asset } => {
                let sampler = instrument
                    .layers
                    .iter_mut()
                    .find(|layer| layer.id == *owner)
                    .and_then(|layer| layer.sampler.as_mut())
                    .ok_or_else(unavailable)?;
                sampler.input = asset
                    .map(|id| {
                        let source = project
                            .assets
                            .iter()
                            .find(|source| source.id == id && source.is_audio())
                            .ok_or_else(unavailable)?;
                        Ok(SamplerInput {
                            reversed: false,
                            asset_id: id,
                            name: source.name.clone(),
                            source_offset_frame: 0,
                            length_frames: source.decoded_frame_count,
                            repeat: None,
                            stretch: None,
                        })
                    })
                    .transpose()?;
                sampler.start_frame = 0;
                sampler.end_frame = sampler
                    .input
                    .as_ref()
                    .map_or(0, |input| input.length_frames);
                sampler.mode = Default::default();
            }
        }
        Ok(Edit::SetInstrument {
            track_id: track,
            instrument: Some(instrument),
        })
    }
}

fn macro_module(
    instrument: &mut daw_core::InstrumentSettings,
    owner: Id,
) -> Option<&mut daw_unit_core::MacroModuleSettings> {
    if owner == instrument.main.id {
        return Some(&mut instrument.main.macro_module);
    }
    instrument
        .layers
        .iter_mut()
        .find(|layer| layer.id == owner)
        .map(|layer| &mut layer.macro_module)
}

fn move_strip<T>(
    strips: &mut [T],
    index: usize,
    is_source: impl Fn(&T) -> bool,
    visible: impl Fn(&T) -> bool,
) -> Option<()> {
    let slots: Vec<_> = strips
        .iter()
        .enumerate()
        .filter(|(_, strip)| visible(strip))
        .map(|(index, _)| index)
        .collect();
    let source = slots.iter().position(|&slot| is_source(&strips[slot]))?;
    let _ = slots.get(index)?;
    let range = source.min(index)..=source.max(index);
    let mut pairs: Vec<_> = slots[range]
        .windows(2)
        .map(|pair| (pair[0], pair[1]))
        .collect();
    if source > index {
        pairs.reverse();
    }
    for (a, b) in pairs {
        strips.swap(a, b);
    }
    Some(())
}

fn set_owner_parameters<'a>(
    instrument: &mut daw_core::InstrumentSettings,
    owner: Id,
    values: impl IntoIterator<Item = (Vec<String>, &'a Value)>,
) -> daw_core::Result<()> {
    if let Some(bus) = instrument.bus_mut(owner) {
        set_parameters(bus, values)
    } else {
        let layer = instrument
            .layers
            .iter_mut()
            .find(|layer| layer.id == owner)
            .ok_or_else(|| Error("The instrument destination is unavailable".into()))?;
        set_parameters(layer, values)
    }
}

fn set_parameters<'a, T: serde::Serialize + serde::de::DeserializeOwned>(
    unit: &mut T,
    values: impl IntoIterator<Item = (Vec<String>, &'a Value)>,
) -> daw_core::Result<()> {
    let mut settings = serde_json::to_value(&*unit).map_err(|error| Error(error.to_string()))?;
    for (path, value) in values {
        set_parameter(&mut settings, &path, value)?;
    }
    *unit = serde_json::from_value(settings).map_err(|error| Error(error.to_string()))?;
    Ok(())
}

fn set_parameter(settings: &mut Value, path: &[String], value: &Value) -> daw_core::Result<()> {
    let unavailable = || Error("The instrument parameter is unavailable".into());
    let (field, parents) = path.split_last().ok_or_else(unavailable)?;
    let mut current = settings;
    for key in parents {
        current = match current {
            Value::Object(fields)
                if !["effects", "modulations", "component_order", "input"]
                    .contains(&key.as_str()) =>
            {
                fields.get_mut(key)
            }
            Value::Array(items) => {
                let id = Id::try_parse(key).map_err(|_| unavailable())?;
                items.iter_mut().find(|item| {
                    item["id"]
                        .as_str()
                        .and_then(|item| Id::try_parse(item).ok())
                        == Some(id)
                })
            }
            _ => None,
        }
        .ok_or_else(unavailable)?;
    }
    let parameter = current.get_mut(field).ok_or_else(unavailable)?;
    let same_type = match (&*parameter, value) {
        (Value::Number(_), Value::Number(_)) | (Value::Bool(_), Value::Bool(_)) => true,
        (Value::String(_), Value::String(_)) | (Value::Null, Value::String(_)) => {
            !["id", "type_id"].contains(&field.as_str())
        }
        _ => false,
    };
    if !same_type || field == "version" {
        return Err(unavailable());
    }
    *parameter = value.clone();
    Ok(())
}

/// Evaluate the same curve used by the envelope processor and the egui plot.
#[unsafe(no_mangle)]
extern "C" fn timeline_audio_envelope_progress(
    shape: u8,
    position: f32,
    amount: f32,
    falling: bool,
) -> f32 {
    let shape = daw_unit_core::CurveShape::ALL
        .get(usize::from(shape))
        .copied()
        .unwrap_or_default();
    shape.progress(position, amount, falling)
}
