use daw_core::{ClipPlacement, Edit, Error, Id, MidiNote, MidiPattern, Project, Track, TrackKind};
use serde::Deserialize;
use std::collections::{HashMap, HashSet};

#[derive(Deserialize)]
pub struct Request {
    tracks: Vec<NewTrack>,
    clips: Vec<Placement>,
    edge: Option<super::edge_edit::Request>,
    catalog: Option<super::catalog::ClipRequest>,
    pub command: Option<super::clip_menu::Request>,
    pub(super) file: Option<super::file_drop::Preview>,
    range: Option<RangeEdit>,
    editor: Option<super::editor::Request>,
    midi_edits: Option<Vec<super::editor::MidiChanges>>,
    midi_gap: Option<MidiGap>,
    pub(super) midi_pitch_gesture: Option<Id>,
    pub cut: Option<ClipboardSelection>,
    #[serde(skip)]
    paste: Vec<ClipPlacement>,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ClipboardSelection {
    Clips {
        clips: Vec<Id>,
    },
    Range {
        tracks: Vec<Id>,
        start: u64,
        end: u64,
    },
}

impl ClipboardSelection {
    pub fn remove(&self, project: &Project) -> daw_core::Result<Project> {
        match self {
            Self::Clips { clips } => project.edited(Edit::Batch(
                clips.iter().copied().map(Edit::DeleteClip).collect(),
            )),
            Self::Range { tracks, start, end } => project.without_clip_range(tracks, *start, *end),
        }
    }
}

pub struct ClipClipboard {
    pub token: Id,
    project: Id,
    sample_rate: u32,
    start: u64,
    clips: Vec<(usize, TrackKind, ClipPlacement)>,
}

impl ClipClipboard {
    pub(super) fn asset_ids(&self) -> Vec<Id> {
        self.clips
            .iter()
            .map(|(_, _, placement)| placement.clip.asset_id)
            .collect()
    }

    pub fn capture(project: &Project, selection: &ClipboardSelection) -> Option<Self> {
        let (mut clips, start) = match selection {
            ClipboardSelection::Clips { clips } => {
                let selected: HashSet<_> = clips.iter().copied().collect();
                let mut captured = Vec::with_capacity(selected.len());
                for (index, track) in project.tracks.iter().enumerate() {
                    captured.extend(
                        track
                            .clips
                            .iter()
                            .filter(|clip| selected.contains(&clip.id))
                            .map(|clip| {
                                (
                                    index,
                                    track.kind,
                                    ClipPlacement {
                                        track_id: track.id,
                                        clip: clip.clone(),
                                    },
                                )
                            }),
                    );
                }
                if captured.len() != clips.len() {
                    return None;
                }
                let start = captured
                    .iter()
                    .map(|(_, _, entry)| entry.clip.start_frame)
                    .min()?;
                (captured, start)
            }
            ClipboardSelection::Range { tracks, start, end } => {
                let slices = project.clip_range_slices(tracks, *start, *end).ok()?;
                let clips = slices
                    .into_iter()
                    .filter_map(|slice| {
                        let index = project
                            .tracks
                            .iter()
                            .position(|track| track.id == slice.track_id)?;
                        Some((index, project.tracks[index].kind, slice))
                    })
                    .collect();
                (clips, *start)
            }
        };
        clips.sort_by_key(|(track, _, entry)| (*track, entry.clip.start_frame, entry.clip.id));
        (!clips.is_empty()).then(|| Self {
            token: Id::new_v4(),
            project: project.project_id,
            sample_rate: project.sample_rate_hz,
            start,
            clips,
        })
    }

    pub fn belongs_to(&self, project: &Project) -> bool {
        project.project_id == self.project && project.sample_rate_hz == self.sample_rate
    }

    pub fn paste(&self, project: &Project, track: Option<Id>, frame: u64) -> Option<Request> {
        if !self.belongs_to(project) {
            return None;
        }
        let (first_index, _, first) = self.clips.first()?;
        let target = track
            .and_then(|id| project.tracks.iter().position(|track| track.id == id))
            .or_else(|| {
                project
                    .tracks
                    .iter()
                    .position(|track| track.id == first.track_id)
            })
            .unwrap_or(0);
        let mut tracks = Vec::new();
        let mut paste = Vec::with_capacity(self.clips.len());
        for (index, kind, slice) in &self.clips {
            let index = target + (index - first_index);
            while project.tracks.len() + tracks.len() <= index {
                let kind = if project.tracks.len() + tracks.len() == index {
                    *kind
                } else {
                    TrackKind::Audio
                };
                tracks.push(NewTrack {
                    id: Id::new_v4(),
                    kind,
                    name: None,
                    instrument_from: None,
                });
            }
            let track_id = project
                .tracks
                .get(index)
                .map(|track| track.id)
                .unwrap_or_else(|| tracks[index - project.tracks.len()].id);
            let mut clip = slice.clip.clone();
            clip.id = Id::new_v4();
            clip.start_frame = frame.checked_add(clip.start_frame.checked_sub(self.start)?)?;
            paste.push(ClipPlacement { track_id, clip });
        }
        Some(Request {
            tracks,
            clips: Vec::new(),
            edge: None,
            catalog: None,
            command: None,
            file: None,
            range: None,
            editor: None,
            midi_edits: None,
            midi_gap: None,
            midi_pitch_gesture: None,
            cut: None,
            paste,
        })
    }
}

#[derive(Deserialize)]
struct RangeEdit {
    sources: Vec<Id>,
    start: u64,
    end: u64,
    destinations: Option<Vec<Id>>,
    destination_start: Option<u64>,
    copy: bool,
}

impl RangeEdit {
    fn apply(&self, project: &Project, mut candidate: Project) -> daw_core::Result<Project> {
        let mut slices = project.clip_range_slices(&self.sources, self.start, self.end)?;
        if !self.copy && !slices.is_empty() {
            candidate = candidate.without_clip_range(&self.sources, self.start, self.end)?;
        }
        let Some((destinations, start)) = self.destinations.as_ref().zip(self.destination_start)
        else {
            return Ok(candidate);
        };
        if self.sources.len() != destinations.len()
            || start.checked_add(self.end - self.start).is_none()
        {
            return Err(Error("Invalid time range destination".into()));
        }
        let targets: HashMap<_, _> = self
            .sources
            .iter()
            .copied()
            .zip(destinations.iter().copied())
            .collect();
        for slice in &mut slices {
            slice.track_id = targets[&slice.track_id];
            slice.clip.start_frame = start + (slice.clip.start_frame - self.start);
        }
        candidate.placed_clips(&slices)
    }
}

#[derive(Deserialize)]
struct NewTrack {
    id: Id,
    kind: TrackKind,
    name: Option<String>,
    instrument_from: Option<Id>,
}

#[derive(Deserialize)]
struct Placement {
    source: Id,
    id: Id,
    track: Id,
    frame: u64,
}

#[derive(Deserialize)]
struct MidiGap {
    track: Id,
    frame: u64,
    note: MidiNote,
}

impl MidiGap {
    fn place(&self, project: &Project) -> daw_core::Result<(Project, super::catalog::Selection)> {
        let track = project
            .tracks
            .iter()
            .position(|track| track.id == self.track && track.kind == TrackKind::Midi)
            .ok_or_else(|| Error("The MIDI track is unavailable".into()))?;
        let mut next = project.clone();
        let id = next.insert_midi_pattern(
            self.track,
            self.frame,
            MidiPattern {
                length_ticks: self.note.length_ticks,
                notes: vec![self.note.clone()],
            },
        )?;
        let clip = next.tracks[track]
            .clips
            .iter()
            .find(|clip| clip.id == id)
            .ok_or_else(|| Error("The MIDI clip could not be created".into()))?;
        if project.tracks[track]
            .clips
            .iter()
            .any(|other| other.start_frame < clip.end() && clip.start_frame < other.end())
        {
            return Err(Error("The MIDI clip no longer fits in the gap".into()));
        }
        Ok((
            next,
            super::catalog::Selection {
                track: self.track,
                clips: vec![id],
            },
        ))
    }
}

impl Request {
    pub fn place(
        &self,
        project: &Project,
    ) -> daw_core::Result<(Project, Option<super::catalog::Selection>)> {
        if let Some(file) = &self.file {
            return file
                .place(project)
                .map(|(project, selection)| (project, Some(selection)));
        }
        if self.command.is_some() || self.cut.is_some() {
            return Err(daw_core::Error(
                "Clip menu commands require the edit worker".into(),
            ));
        }
        if let Some(catalog) = &self.catalog {
            return catalog
                .place(project)
                .map(|(next, selection)| (next, Some(selection)));
        }
        if let Some(edge) = &self.edge {
            return edge.apply(project).map(|next| (next, None));
        }
        if let Some(editor) = &self.editor {
            return editor.apply(project).map(|next| (next, None));
        }
        if let Some(edits) = &self.midi_edits {
            return super::editor::apply_midi(edits, project).map(|next| (next, None));
        }
        if let Some(gap) = &self.midi_gap {
            return gap
                .place(project)
                .map(|(next, selection)| (next, Some(selection)));
        }
        let mut candidate = project.clone();
        for track in &self.tracks {
            if candidate.tracks.iter().any(|entry| entry.id == track.id) {
                return Err(daw_core::Error("Track ID already in use".into()));
            }
            match track.kind {
                TrackKind::Audio => candidate.add_track()?,
                TrackKind::Midi => candidate.add_midi_track()?,
                _ => return Err(daw_core::Error("This track cannot receive clips".into())),
            };
            let entry = candidate.tracks.last_mut().expect("track was added");
            entry.id = track.id;
            if let Some(name) = &track.name {
                entry.name.clone_from(name);
            }
            if let Some(source) = track.instrument_from {
                entry.instrument = project
                    .tracks
                    .iter()
                    .find(|track| track.id == source)
                    .and_then(|track| track.instrument.as_ref())
                    .map(daw_core::InstrumentSettings::duplicate);
            }
        }
        if let Some(range) = &self.range {
            return range.apply(project, candidate).map(|next| (next, None));
        }
        if let Some(first) = self.paste.first() {
            let selection = super::catalog::Selection {
                track: first.track_id,
                clips: self.paste.iter().map(|entry| entry.clip.id).collect(),
            };
            return candidate
                .placed_clips(&self.paste)
                .map(|next| (next, Some(selection)));
        }
        let mut clips = Vec::with_capacity(self.clips.len());
        for entry in &self.clips {
            let mut clip = project
                .tracks
                .iter()
                .flat_map(|track| &track.clips)
                .find(|clip| clip.id == entry.source)
                .ok_or_else(|| daw_core::Error("Clip was not found".into()))?
                .clone();
            clip.id = entry.id;
            clip.start_frame = entry.frame;
            clips.push(ClipPlacement {
                track_id: entry.track,
                clip,
            });
        }
        candidate.placed_clips(&clips).map(|next| (next, None))
    }
}

pub fn reply(
    before: &Project,
    after: &Project,
    selection: Option<super::catalog::Selection>,
    clipboard_token: Option<Id>,
) -> String {
    let tracks: Vec<&Track> = after
        .tracks
        .iter()
        .filter(|track| {
            before
                .tracks
                .iter()
                .find(|previous| previous.id == track.id)
                .is_none_or(|previous| previous.clips != track.clips)
        })
        .collect();
    let assets: Vec<_> = after
        .assets
        .iter()
        .filter(|asset| !before.assets.iter().any(|previous| previous.id == asset.id))
        .collect();
    serde_json::json!({ "tracks": tracks, "assets": assets,
        "track_order": (before.tracks.len() != after.tracks.len())
            .then(|| after.tracks.iter().map(|track| track.id).collect::<Vec<_>>()),
        "incoming": selection.as_ref().map(|selection| &selection.clips),
        "destination": selection.as_ref().map(|selection| selection.track),
        "clipboard_token": clipboard_token
    })
    .to_string()
}
