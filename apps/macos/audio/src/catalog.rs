//! Native catalog adapters over the shared project and unit registrations.
use daw_core::{
    BUILTIN_EFFECTS, CHORD_ROOTS, Chord, ChordKind, Edit, EffectCategory, EffectChainTarget, Error,
    Id, ModulationLaneKind, Project, TrackKind, instrument_catalog,
};
use serde::Deserialize;
use serde_json::{Value, json};

pub fn entries(registry: &daw_plugin_host::PluginRegistry) -> Value {
    use daw_plugin_host::{HostedRole, PluginFormat};
    let external = |role| {
        [PluginFormat::Vst3, PluginFormat::Clap].map(|format| {
            let mut seen = std::collections::HashSet::new();
            let name = if format == PluginFormat::Vst3 {
                "VST3"
            } else {
                "CLAP"
            };
            folder(
                name,
                registry
                    .entries
                    .iter()
                    .flat_map(|entry| &entry.plugins)
                    .filter(|plugin| {
                        plugin.identity.format() == format && seen.insert(&plugin.identity)
                    })
                    .filter_map(|plugin| {
                        registry
                            .resolve(&plugin.identity)
                            .map(|(_, descriptor)| descriptor)
                    })
                    .filter(move |plugin| plugin.role == role)
                    .map(|plugin| {
                        let id = format!(
                            "hosted:{}",
                            serde_json::to_string(&plugin.identity).unwrap()
                        );
                        let ghost =
                            (role == HostedRole::Effect).then(|| daw_core::EffectInstance {
                                id: Id::new_v4(),
                                unit: daw_core::EffectSettings::Hosted(
                                    daw_core::HostedSettings::new(plugin.clone(), Vec::new()),
                                ),
                            });
                        let component = (role == HostedRole::Instrument).then(|| {
                            let mut layer = daw_core::InstrumentLayerSettings::default();
                            layer.replace_with_hosted_source(daw_core::HostedSource::Known(
                                daw_core::HostedSettings::new(plugin.clone(), Vec::new()),
                            ));
                            json!({"layer": layer})
                        });
                        json!({"id": id, "name": plugin.name, "effect_preview": ghost,
                               "component_preview": component})
                    }),
            )
        })
    };
    let effects =
        EffectCategory::ALL.map(|category| {
            folder(category.name(), BUILTIN_EFFECTS.iter()
        .filter(|entry| entry.category == category).map(|entry| json!({
            "id": entry.type_id, "name": entry.name, "effect_preview": (entry.make)(),
        })))
        });
    let components = instrument_catalog::Category::ALL.map(|category| {
        folder(
            category.name(),
            instrument_catalog::ENTRIES
                .iter()
                .filter(|entry| entry.category == category)
                .map(|entry| {
                    let mut instrument = daw_core::InstrumentSettings::default();
                    let owner = match entry.provider_lane {
                        Some(ModulationLaneKind::Envelope) => instrument.envelope_lane.id,
                        Some(ModulationLaneKind::Lfo) => instrument.lfo_lane.id,
                        None => instrument.layers[0].id,
                    };
                    entry.add_to(&mut instrument, owner);
                    let preview = match entry.provider_lane {
                        Some(_) => json!({"bus": instrument.bus(owner)}),
                        None => json!({"layer": instrument.layers[0]}),
                    };
                    json!({"id": entry.type_id, "name": entry.name, "component_preview": preview})
                }),
        )
    });
    let defaults = daw_core::MidiOptions::default();
    let mut midi_options_defaults = json!(defaults);
    // The project format omits the default monitor mode. Swift needs it for the input picker.
    midi_options_defaults["monitor"] = json!(defaults.monitor);
    json!({
        "midi_options_defaults": midi_options_defaults,
        "effects": effects.into_iter().chain(external(HostedRole::Effect)).collect::<Vec<_>>(),
        "components": components.into_iter().chain(external(HostedRole::Instrument)).collect::<Vec<_>>(),
        "midi_scales": daw_core::MidiScale::ALL.map(|scale| {
            let options = daw_core::MidiOptions { root: Some(0), scale, ..Default::default() };
            json!({"id": scale, "name": scale.name(), "degrees": (0..12).filter(|pitch| options.contains_pitch(*pitch)).collect::<Vec<_>>()})
        }),
        "chords": CHORD_ROOTS.iter().enumerate().map(|(root, name)| folder(name, ChordKind::ALL.iter()
            .enumerate().map(|(index, kind)| json!({"id": format!("{root}:{index}"), "name": format!("{name} {}", kind.name())}))))
            .collect::<Vec<_>>(),
    })
}

fn folder(name: &str, entries: impl Iterator<Item = Value>) -> Value {
    json!({"name": name, "entries": entries.collect::<Vec<_>>()})
}

pub fn chord(key: &str) -> Option<Chord> {
    let (root, kind) = key.split_once(':')?;
    let root = root
        .parse::<u8>()
        .ok()
        .filter(|root| usize::from(*root) < CHORD_ROOTS.len())?;
    let kind = *ChordKind::ALL.get(kind.parse::<usize>().ok()?)?;
    Some(Chord { root, kind })
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum ClipKind {
    Sources,
    Chords,
}

#[derive(Deserialize)]
pub struct ClipRequest {
    kind: ClipKind,
    entries: Vec<String>,
    track: Option<Id>,
    new_track: Option<Id>,
    frame: u64,
}

pub struct Selection {
    pub track: Id,
    pub clips: Vec<Id>,
}

impl ClipRequest {
    pub fn place(&self, project: &Project) -> daw_core::Result<(Project, Selection)> {
        let (project, track, clips) = match self.kind {
            ClipKind::Sources => {
                let sources = self
                    .entries
                    .iter()
                    .map(|key| Id::try_parse(key))
                    .collect::<Result<Vec<_>, _>>()
                    .map_err(|_| Error("Invalid project source".into()))?;
                project.place_catalog_sources(self.track, self.new_track, self.frame, &sources)?
            }
            ClipKind::Chords => {
                let chords = self
                    .entries
                    .iter()
                    .map(|key| chord(key).ok_or_else(|| Error("Unknown chord".into())))
                    .collect::<daw_core::Result<Vec<_>>>()?;
                let mut next = project.clone();
                let track = if let (None, Some(id)) = (self.track, self.new_track) {
                    if next.tracks.iter().any(|track| track.id == id) {
                        return Err(Error("Track ID already in use".into()));
                    }
                    next.add_midi_track()?;
                    next.tracks.last_mut().expect("track was added").id = id;
                    Some(id)
                } else {
                    self.track
                };
                let (track, clips) = next.add_midi_chords(track, self.frame, &chords)?;
                (next, track, clips)
            }
        };
        Ok((project, Selection { track, clips }))
    }
}

#[derive(Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum UnitKind {
    Effects,
    Components,
}

#[derive(Deserialize)]
pub struct UnitRequest {
    kind: UnitKind,
    entries: Vec<String>,
    track: Option<Id>,
    owner: Option<Id>,
    #[serde(default)]
    exact_component_owner: bool,
    effect: Option<crate::effect_lane::Request>,
    instrument: Option<crate::instrument::Request>,
    before: Option<Id>,
    transfer: Option<EffectTransferRequest>,
    remove_effects: Option<Vec<Id>>,
    replace_effect: Option<Id>,
    collapse_effects: Option<bool>,
}

#[derive(Deserialize)]
struct EffectTransferRequest {
    track: Option<Id>,
    owner: Option<Id>,
    ids: Vec<Id>,
    duplicate: bool,
}

fn effect_target(track: Option<Id>, owner: Option<Id>) -> EffectChainTarget {
    match (track, owner) {
        (Some(track), Some(layer)) => EffectChainTarget::Layer { track, layer },
        (Some(track), None) => EffectChainTarget::Track(track),
        (None, _) => EffectChainTarget::Master,
    }
}

impl UnitRequest {
    /// Check the actual lane under the pointer before constructing or loading a unit.
    pub fn can_drop_components(&self, project: &Project) -> bool {
        let (Some(track), Some(owner)) = (self.track, self.owner) else {
            return false;
        };
        let Some(instrument) = project.instrument_settings(track) else {
            return false;
        };
        self.kind == UnitKind::Components
            && if self
                .entries
                .iter()
                .any(|key| crate::plugins::identity(key).is_some())
            {
                self.entries.len() == 1 && instrument.layers.iter().any(|layer| layer.id == owner)
            } else {
                self.component_groups(project, track, instrument, true)
                    .is_ok()
            }
    }

    fn component_groups<'a>(
        &'a self,
        project: &Project,
        track: Id,
        instrument: &daw_core::InstrumentSettings,
        exact_owner: bool,
    ) -> daw_core::Result<Vec<(Id, Vec<&'a str>)>> {
        let midi = project
            .tracks
            .iter()
            .any(|entry| entry.id == track && entry.kind == TrackKind::Midi);
        let mut groups: Vec<(Id, Vec<&str>)> = Vec::new();
        for key in &self.entries {
            let entry = instrument_catalog::ENTRIES
                .iter()
                .find(|entry| entry.type_id == key)
                .ok_or_else(|| Error("Unknown instrument component".into()))?;
            let owner = if exact_owner {
                self.owner
            } else {
                match entry.provider_lane {
                    Some(ModulationLaneKind::Lfo) => Some(instrument.lfo_lane.id),
                    Some(ModulationLaneKind::Envelope) => Some(instrument.envelope_lane.id),
                    None => self
                        .owner
                        .or_else(|| instrument.layers.first().map(|layer| layer.id)),
                }
            }
            .ok_or_else(|| Error("Select an instrument lane".into()))?;
            if let Some((_, keys)) = groups.iter_mut().find(|(id, _)| *id == owner) {
                keys.push(key);
            } else {
                groups.push((owner, vec![key]));
            }
            if !entry.can_add(instrument, owner) {
                return Err(Error(
                    "The components do not fit the instrument destination".into(),
                ));
            }
        }
        if groups.is_empty()
            || groups.iter().any(|(owner, keys)| {
                !instrument_catalog::can_add_components(instrument, *owner, keys, midi)
            })
        {
            return Err(Error(
                "The components do not fit the instrument destination".into(),
            ));
        }
        Ok(groups)
    }

    pub fn can_transfer(&self, project: &Project) -> bool {
        let Some(transfer) = &self.transfer else {
            return false;
        };
        let source = effect_target(transfer.track, transfer.owner);
        let destination = effect_target(self.track, self.owner);
        self.kind == UnitKind::Effects
            && project.can_transfer_effects(source, destination, &transfer.ids)
            && (!transfer.duplicate
                || project.effect_chain(source).is_some_and(|(effects, _)| {
                    effects
                        .iter()
                        .filter(|effect| transfer.ids.contains(&effect.id))
                        .all(|effect| effect.unit.can_duplicate_hosted())
                }))
            && project
                .effect_chain(destination)
                .is_some_and(|(effects, _)| {
                    crate::effect_lane::insertion_index(effects, self.before).is_ok()
                })
    }

    pub(super) fn edits_components(&self) -> bool {
        self.kind == UnitKind::Components
    }

    pub fn supports_live_preview(&self) -> bool {
        self.instrument
            .as_ref()
            .is_some_and(crate::instrument::Request::is_parameter)
            || self.kind == UnitKind::Effects
                && self
                    .effect
                    .as_ref()
                    .is_some_and(crate::effect_lane::Request::supports_live_preview)
    }

    pub fn finishes_preview(&self) -> bool {
        self.instrument
            .as_ref()
            .is_some_and(crate::instrument::Request::is_parameter)
            || self.kind == UnitKind::Effects
                && self
                    .effect
                    .as_ref()
                    .is_some_and(crate::effect_lane::Request::finishes_preview)
    }

    pub(super) fn prepare_plugins(
        &self,
        session: &mut Session,
        cancelled: &impl Fn() -> bool,
    ) -> Result<std::collections::HashMap<String, Vec<daw_core::HostedSettings>>, String> {
        let mut installed = std::collections::HashMap::<_, Vec<_>>::new();
        for key in &self.entries {
            if let Some(identity) = crate::plugins::identity(key) {
                let settings = crate::plugins::install(session, identity, cancelled)?;
                installed.entry(key.clone()).or_default().push(settings);
            }
        }
        Ok(installed)
    }

    pub fn edit(&self, project: &Project) -> daw_core::Result<Edit> {
        self.edit_with_plugins(project, Default::default())
    }

    pub(super) fn edit_with_plugins(
        &self,
        project: &Project,
        mut installed: std::collections::HashMap<String, Vec<daw_core::HostedSettings>>,
    ) -> daw_core::Result<Edit> {
        if let Some(transfer) = &self.transfer {
            if self.kind != UnitKind::Effects {
                return Err(Error("Select an effect chain".into()));
            }
            let source = effect_target(transfer.track, transfer.owner);
            let destination = effect_target(self.track, self.owner);
            let (effects, _) = project
                .effect_chain(destination)
                .ok_or_else(|| Error("The effect chain is unavailable".into()))?;
            let index = crate::effect_lane::insertion_index(effects, self.before)?;
            return project
                .transfer_effects(
                    source,
                    destination,
                    &transfer.ids,
                    index,
                    transfer.duplicate,
                )
                .map(|transfer| transfer.edit);
        }
        if let Some(collapsed) = self.collapse_effects {
            if self.kind != UnitKind::Effects {
                return Err(Error("Select an effect chain".into()));
            }
            let target = effect_target(self.track, self.owner);
            let (effects, compact) = project
                .effect_chain(target)
                .ok_or_else(|| Error("The effect chain is unavailable".into()))?;
            let mut effects = effects.to_vec();
            for effect in &mut effects {
                if let Some(value) = effect.unit.collapsed_mut() {
                    *value = collapsed;
                }
            }
            return Ok(target.edit(effects, compact));
        }
        if let Some(ids) = &self.remove_effects {
            let target = effect_target(self.track, self.owner);
            let (effects, compact) = project
                .effect_chain(target)
                .ok_or_else(|| Error("The effect chain is unavailable".into()))?;
            let selected: std::collections::HashSet<_> = ids.iter().copied().collect();
            if self.kind != UnitKind::Effects
                || selected.is_empty()
                || selected.len() != ids.len()
                || effects
                    .iter()
                    .filter(|effect| selected.contains(&effect.id))
                    .count()
                    != selected.len()
            {
                return Err(Error("The selected effects are unavailable".into()));
            }
            let remaining = effects
                .iter()
                .filter(|effect| !selected.contains(&effect.id))
                .cloned()
                .collect();
            return Ok(target.edit(remaining, compact));
        }
        if let Some(instrument) = &self.instrument {
            let track = self
                .track
                .ok_or_else(|| Error("Select an instrument track".into()))?;
            return instrument.edit(project, track);
        }
        if let Some(effect) = &self.effect {
            if self.kind != UnitKind::Effects {
                return Err(Error("Select an effect chain".into()));
            }
            return effect.edit(project, effect_target(self.track, self.owner));
        }
        if self.entries.is_empty() {
            return Err(Error("Select a catalog entry".into()));
        }
        match self.kind {
            UnitKind::Effects => {
                let target = effect_target(self.track, self.owner);
                let (current, compact) = project
                    .effect_chain(target)
                    .ok_or_else(|| Error("The effect chain is unavailable".into()))?;
                let mut incoming = self
                    .entries
                    .iter()
                    .map(|key| {
                        if let Some(settings) = installed.get_mut(key).and_then(Vec::pop) {
                            if settings.plugin.role != daw_core::HostedRole::Effect {
                                return Err(Error("Select an audio effect".into()));
                            }
                            return Ok(daw_core::EffectInstance {
                                id: Id::new_v4(),
                                unit: daw_core::EffectSettings::Hosted(settings),
                            });
                        }
                        BUILTIN_EFFECTS
                            .iter()
                            .find(|entry| entry.type_id == key)
                            .map(|entry| (entry.make)())
                            .ok_or_else(|| Error("Unknown effect".into()))
                    })
                    .collect::<daw_core::Result<Vec<_>>>()?;
                if let Some(id) = self.replace_effect {
                    if incoming.len() != 1 {
                        return Err(Error("Select one replacement effect".into()));
                    }
                    return project.replace_chain_effect(target, id, incoming.pop().unwrap());
                }
                let index = crate::effect_lane::insertion_index(current, self.before)?;
                let mut effects = current.to_vec();
                effects.splice(index..index, incoming);
                Ok(target.edit(effects, compact))
            }
            UnitKind::Components => {
                if self.replace_effect.is_some() {
                    return Err(Error("Select an effect chain".into()));
                }
                let track = self
                    .track
                    .ok_or_else(|| Error("Select a MIDI track or beat subtrack".into()))?;
                let mut instrument = project
                    .instrument_settings(track)
                    .cloned()
                    .ok_or_else(|| Error("Select a MIDI track or beat subtrack".into()))?;
                if !installed.is_empty() {
                    if self.entries.len() != 1 {
                        return Err(Error("Add one plug-in instrument at a time".into()));
                    }
                    let settings = installed
                        .values_mut()
                        .next()
                        .and_then(Vec::pop)
                        .filter(|unit| unit.plugin.role == daw_core::HostedRole::Instrument)
                        .ok_or_else(|| Error("Select a plug-in instrument".into()))?;
                    let destination = match self.owner {
                        Some(owner) => instrument.layers.iter_mut().find(|layer| layer.id == owner),
                        None => instrument.layers.first_mut(),
                    }
                    .ok_or_else(|| Error("Select a regular instrument layer".into()))?;
                    destination.replace_with_hosted_source(daw_core::HostedSource::Known(settings));
                    return Ok(Edit::SetInstrument {
                        track_id: track,
                        instrument: Some(instrument),
                    });
                }
                for (owner, keys) in
                    self.component_groups(project, track, &instrument, self.exact_component_owner)?
                {
                    instrument_catalog::add_components(&mut instrument, owner, &keys);
                }
                Ok(Edit::SetInstrument {
                    track_id: track,
                    instrument: Some(instrument),
                })
            }
        }
    }
}

use daw_project::Session;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
    mpsc::{self, Receiver, TryRecvError},
};

pub enum PreparedAudition {
    Samples(Vec<[f32; 2]>),
    Stream(daw_output::AuditionStream),
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Preview {
    Note {
        track: Id,
        pitch: u8,
        held: bool,
        draw_note: Option<DrawNote>,
    },
    Beat {
        track: Id,
        subtrack: Id,
        resolution: daw_core::BeatResolution,
        transpose: i8,
        velocity: Option<u8>,
    },
    #[serde(skip_deserializing)]
    Chord { track: Id, chord: Chord },
}

#[derive(Clone, Copy, Deserialize)]
pub struct DrawNote {
    clip: Id,
    note: Id,
}

impl DrawNote {
    fn exists_in(self, project: &Project, track: Id) -> bool {
        project
            .tracks
            .iter()
            .find(|candidate| candidate.id == track)
            .and_then(|track| track.clips.iter().find(|clip| clip.id == self.clip))
            .and_then(|clip| {
                project
                    .assets
                    .iter()
                    .find(|asset| asset.id == clip.asset_id)
            })
            .and_then(|asset| asset.midi_pattern.as_ref())
            .is_some_and(|pattern| pattern.notes.iter().any(|note| note.id == self.note))
    }
}

type AuditionResult = Result<PreparedAudition, String>;

#[derive(Default)]
pub struct Audition {
    result: Option<Receiver<AuditionResult>>,
    cancel: Option<Arc<AtomicBool>>,
    release: Option<Arc<AtomicBool>>,
    draw_note: Option<(Id, DrawNote)>,
}

impl Audition {
    pub fn request(&mut self, request: Option<Preview>, session: &Session) {
        self.stop();
        let Some(request) = request else { return };
        if let Preview::Note {
            track,
            held: true,
            draw_note: Some(draw_note),
            ..
        } = &request
        {
            self.draw_note = Some((*track, *draw_note));
        }
        let session = session.clone();
        let cancel = Arc::new(AtomicBool::new(false));
        let release = Arc::new(AtomicBool::new(false));
        let flags = (cancel.clone(), release.clone());
        let (send, receive) = mpsc::channel();
        std::thread::spawn(move || {
            let cancelled = || flags.0.load(Ordering::Acquire);
            let samples = match request {
                Preview::Chord { track, chord } => session.audition_chord(track, chord, &cancelled),
                Preview::Note {
                    track,
                    pitch,
                    held: false,
                    ..
                } => session.audition_note(track, pitch, &cancelled),
                Preview::Beat {
                    track,
                    subtrack,
                    resolution,
                    transpose,
                    velocity: Some(velocity),
                } => session.audition_beat_step_at_velocity(
                    track, subtrack, transpose, resolution, velocity, &cancelled,
                ),
                stream => {
                    let (note, release) = match stream {
                        Preview::Note { track, pitch, .. } => (
                            session.held_note_audition(track, pitch, &cancelled),
                            Some(flags.1),
                        ),
                        Preview::Beat {
                            track,
                            subtrack,
                            resolution,
                            transpose,
                            ..
                        } => (
                            session.beat_subtrack_audition(
                                track, subtrack, transpose, resolution, &cancelled,
                            ),
                            None,
                        ),
                        _ => unreachable!(),
                    };
                    let mut note = match note {
                        Ok(note) => note,
                        Err(error) => {
                            let _ = send.send(Err(error.to_string()));
                            return;
                        }
                    };
                    let (mut writer, stream) = daw_output::audition_stream();
                    if send.send(Ok(PreparedAudition::Stream(stream))).is_err() {
                        return;
                    }
                    if writer.wait_for_start(&cancelled).is_none() {
                        return;
                    }
                    while !cancelled() {
                        note.set_chunk_frames(writer.chunk_frames());
                        let released = release
                            .as_ref()
                            .is_some_and(|flag| flag.load(Ordering::Acquire));
                        let Some(samples) = note.next_chunk(released) else {
                            break;
                        };
                        if !writer.send(samples, &cancelled) {
                            break;
                        }
                    }
                    return;
                }
            };
            let _ = send.send(
                samples
                    .map(PreparedAudition::Samples)
                    .map_err(|error| error.to_string()),
            );
        });
        self.result = Some(receive);
        self.cancel = Some(cancel);
        self.release = Some(release);
    }

    pub fn release(&self) {
        if let Some(flag) = &self.release {
            flag.store(true, Ordering::Release);
        }
    }

    pub fn retain_released_draw(&mut self, before: &Project, after: &Project) -> bool {
        let Some((track, draw)) = self.draw_note.take() else {
            return false;
        };
        self.release
            .as_ref()
            .is_some_and(|flag| flag.load(Ordering::Acquire))
            && before.project_id == after.project_id
            && !draw.exists_in(before, track)
            && draw.exists_in(after, track)
    }

    pub fn advance(&mut self) -> Option<AuditionResult> {
        let result = match self.result.as_ref()?.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Disconnected) => Err("Audition interrupted.".into()),
            Err(TryRecvError::Empty) => return None,
        };
        self.result = None;
        Some(result)
    }

    fn stop(&mut self) {
        if let Some(flag) = self.cancel.take() {
            flag.store(true, Ordering::Release);
        }
        self.release = None;
        self.draw_note = None;
        self.result = None;
    }
}

impl Drop for Audition {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use daw_core::{MidiNote, MidiPattern};

    #[test]
    fn component_drop_checks_the_same_lane_at_preview_and_commit() {
        let mut project = Project::default();
        let track = project.add_midi_track().unwrap();
        let instrument = project.instrument_settings(track).unwrap();
        let layer = instrument.layers[0].id;
        let main = instrument.main.id;
        let lfo = instrument.lfo_lane.id;
        let envelope = instrument.envelope_lane.id;
        let request = |owner, entries: &[&str]| {
            serde_json::from_value::<UnitRequest>(json!({
                "kind": "components", "entries": entries, "track": track, "owner": owner,
                "exact_component_owner": true,
            }))
            .unwrap()
        };
        for (owner, entries, expected) in [
            (layer, &["daw.oscillator"][..], true),
            (layer, &["daw.lfo"][..], false),
            (main, &["daw.macro"][..], true),
            (main, &["daw.oscillator"][..], false),
            (lfo, &["daw.lfo"][..], true),
            (envelope, &["daw.envelope"][..], true),
            (envelope, &["daw.lfo"][..], false),
            (layer, &["daw.oscillator", "daw.noise"][..], false),
            (layer, &["daw.oscillator", "daw.envelope"][..], false),
        ] {
            let request = request(owner, entries);
            assert_eq!(
                request.can_drop_components(&project),
                expected,
                "{entries:?}"
            );
            assert_eq!(request.edit(&project).is_ok(), expected, "{entries:?}");
        }
        // Existing Timeline additions may still route providers to their matching lane.
        let mut timeline_add = request(layer, &["daw.lfo"]);
        timeline_add.exact_component_owner = false;
        assert!(timeline_add.edit(&project).is_ok());
    }

    #[test]
    fn only_the_matching_released_draw_survives_its_commit() {
        let mut before = Project::default();
        let track = before.add_midi_track().unwrap();
        let clip = before.add_midi_pattern(track, 0).unwrap();
        let note = Id::new_v4();
        let pattern = MidiPattern::default()
            .with_overwritten_note(MidiNote {
                id: note,
                start_tick: 120,
                length_ticks: 240,
                pitch: 60,
                velocity: 100,
            })
            .unwrap();
        let after = before
            .edited(Edit::ReplaceMidiPattern {
                clip_id: clip,
                pattern,
            })
            .unwrap();
        let audition = |draw| Audition {
            result: None,
            cancel: None,
            draw_note: Some((track, draw)),
            release: Some(Arc::new(AtomicBool::new(false))),
        };
        let draw = DrawNote { clip, note };
        assert!(!audition(draw).retain_released_draw(&before, &after));

        let mut released = audition(draw);
        released.release();
        assert!(released.retain_released_draw(&before, &after));
        assert!(!released.retain_released_draw(&before, &after));

        let mut unrelated = audition(draw);
        unrelated.release();
        assert!(!unrelated.retain_released_draw(&before, &before));
        let mut wrong_clip = audition(DrawNote {
            clip: Id::new_v4(),
            note,
        });
        wrong_clip.release();
        assert!(!wrong_clip.retain_released_draw(&before, &after));
    }
}
