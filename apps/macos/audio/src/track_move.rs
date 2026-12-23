use daw_core::{BeatEdit, Edit, Error, Id, MidiOptions, Project, SendTap, TrackKind, TrackSend};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Deserialize)]
#[serde(tag = "operation", rename_all = "snake_case")]
pub enum Request {
    Move {
        selection: Vec<Id>,
        parent: Option<Id>,
        before: Option<Id>,
    },
    Group {
        selection: Vec<Id>,
        track_id: Id,
    },
    Ungroup {
        track_id: Id,
    },
    Rename {
        track_id: Id,
        subtrack_id: Option<Id>,
        name: String,
    },
    Delete {
        selection: Vec<Id>,
    },
    Add {
        kind: TrackKind,
    },
    AddChild {
        track_id: Id,
        kind: TrackKind,
    },
    AddSubtrack {
        track_id: Id,
    },
    DeleteSubtracks {
        track_id: Id,
        selection: Vec<Id>,
    },
    ReorderSubtracks {
        track_id: Id,
        selection: Vec<Id>,
        index: usize,
    },
    Duplicate {
        selection: Vec<Id>,
    },
    DuplicateSubtracks {
        track_id: Id,
        selection: Vec<Id>,
    },
    Collapse {
        track_id: Id,
        collapsed: bool,
    },
    Mix {
        targets: Vec<Row>,
        mute: bool,
    },
    Send {
        track_id: Id,
        send: SendEdit,
    },
    MidiInput {
        track_id: Id,
        midi_input: MidiOptions,
    },
    MidiScale {
        track_id: Id,
        midi_input: MidiOptions,
    },
    BeatPitch {
        track_id: Id,
        subtrack_id: Id,
        pitch: u8,
    },
    BeatStops {
        track_id: Id,
        subtrack_id: Id,
        stops: Vec<Id>,
    },
    ReorderReturns {
        selection: Vec<Id>,
    },
}

#[derive(Deserialize)]
#[serde(tag = "operation", rename_all = "snake_case")]
pub enum SendEdit {
    Add {
        return_id: Option<Id>,
    },
    Update {
        id: Id,
        return_id: Option<Id>,
        enabled: Option<bool>,
        gain_db: Option<f32>,
        tap: Option<SendTap>,
    },
    Remove {
        id: Id,
    },
}

impl SendEdit {
    fn apply(self, project: &mut Project, track_id: Id) -> daw_core::Result<()> {
        let mut sends = project
            .tracks
            .iter()
            .find(|track| track.id == track_id && track.kind != TrackKind::Return)
            .ok_or_else(|| Error("The send source is unavailable".into()))?
            .sends
            .clone();
        let index = |id| {
            sends
                .iter()
                .position(|send| send.id == id)
                .ok_or_else(|| Error("The send is unavailable".into()))
        };
        match self {
            Self::Add { return_id } => {
                let return_id = match return_id {
                    Some(id) => id,
                    None => project.add_return_track()?,
                };
                sends.push(TrackSend::new(return_id));
            }
            Self::Update {
                id,
                return_id,
                enabled,
                gain_db,
                tap,
            } => {
                let index = index(id)?;
                let send = &mut sends[index];
                send.return_id = return_id.unwrap_or(send.return_id);
                send.enabled = enabled.unwrap_or(send.enabled);
                send.gain_db = gain_db.unwrap_or(send.gain_db);
                send.tap = tap.unwrap_or(send.tap);
            }
            Self::Remove { id } => {
                sends.remove(index(id)?);
            }
        }
        project.edit(Edit::SetTrackSends { track_id, sends })
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
pub struct Row {
    track: Id,
    subtrack: Option<Id>,
}

impl Row {
    fn track(track: Id) -> Self {
        Self {
            track,
            subtrack: None,
        }
    }

    fn subtrack(track: Id, subtrack: Id) -> Self {
        Self {
            track,
            subtrack: Some(subtrack),
        }
    }

    fn mix_edit(self, project: &Project, mute: bool) -> daw_core::Result<Edit> {
        if let Some(id) = self.subtrack {
            let row = project
                .beat(self.track)
                .and_then(|beat| beat.subtracks.iter().find(|row| row.id == id))
                .ok_or_else(|| Error("Beat subtrack not found".into()))?;
            return Ok(Edit::Beat {
                track_id: self.track,
                edit: BeatEdit::SetMix {
                    id,
                    gain_db: row.instrument.main.gain_db,
                    pan: row.instrument.main.pan,
                    muted: row.muted ^ mute,
                    soloed: row.soloed ^ !mute,
                },
            });
        }
        let track = project
            .tracks
            .iter()
            .find(|track| track.id == self.track)
            .ok_or_else(|| Error("Track not found".into()))?;
        Ok(if mute {
            Edit::SetTrackMuted {
                track_id: self.track,
                muted: !track.muted,
            }
        } else {
            Edit::SetTrackSoloed {
                track_id: self.track,
                soloed: !track.soloed,
            }
        })
    }
}

pub struct Outcome {
    pub project: Project,
    pub selection: Option<Vec<Row>>,
}

impl Request {
    pub fn is_move(&self) -> bool {
        matches!(self, Self::Move { .. })
    }

    pub fn apply(self, project: &Project) -> Result<Outcome, String> {
        self.edit_tracks(project).map_err(|error| error.to_string())
    }

    fn edit_tracks(self, project: &Project) -> daw_core::Result<Outcome> {
        let mut candidate = project.clone();
        let selection = match self {
            Self::Move {
                selection,
                parent,
                before,
            } => {
                candidate = moved_tracks(project, &selection, parent, before)?;
                if let Some(track_id) = parent {
                    candidate.edit(Edit::SetGroupCollapsed {
                        track_id,
                        collapsed: false,
                    })?;
                }
                None
            }
            Self::Group {
                selection,
                track_id,
            } => {
                let number = candidate
                    .tracks
                    .iter()
                    .filter(|track| track.kind == TrackKind::Group)
                    .count()
                    + 1;
                candidate.edit(Edit::GroupTracks {
                    track_ids: selection,
                    group_id: track_id,
                    name: format!("Group {number}"),
                })?;
                Some(vec![Row::track(track_id)])
            }
            Self::Ungroup { track_id } => {
                let children = candidate
                    .tracks
                    .iter()
                    .filter(|track| track.group_id == Some(track_id))
                    .map(|track| Row::track(track.id))
                    .collect();
                candidate.edit(Edit::UngroupTrack { track_id })?;
                Some(children)
            }
            Self::Rename {
                track_id,
                subtrack_id,
                name,
            } => {
                let edit = if let Some(id) = subtrack_id {
                    Edit::Beat {
                        track_id,
                        edit: BeatEdit::Rename { id, name },
                    }
                } else {
                    Edit::SetTrackName { track_id, name }
                };
                candidate.edit(edit)?;
                None
            }
            Self::Delete { selection } => {
                let edits = candidate
                    .track_selection_roots(&selection)
                    .into_iter()
                    .map(Edit::DeleteTrack)
                    .collect();
                candidate.edit(Edit::Batch(edits))?;
                Some(Vec::new())
            }
            Self::Add { kind } => {
                let id = match kind {
                    TrackKind::Audio => candidate.add_track()?,
                    TrackKind::Midi => candidate.add_midi_track()?,
                    TrackKind::Beat => candidate.add_beat_track()?,
                    TrackKind::Group => candidate.add_group_track()?,
                    TrackKind::Return => candidate.add_return_track()?,
                };
                Some(vec![Row::track(id)])
            }
            Self::AddChild { track_id, kind } => {
                let child = candidate.add_track_in_group(track_id, kind)?;
                candidate.edit(Edit::SetGroupCollapsed {
                    track_id,
                    collapsed: false,
                })?;
                Some(vec![Row::track(child)])
            }
            Self::AddSubtrack { track_id } => {
                let mut beat = candidate
                    .beat(track_id)
                    .ok_or_else(|| Error("Beat track not found".into()))?
                    .clone();
                let index = beat.subtracks.len();
                let id = beat.add_subtrack()?;
                let subtrack = Box::new(beat.subtracks.pop().expect("subtrack was added"));
                candidate.edit(Edit::Batch(vec![
                    Edit::Beat {
                        track_id,
                        edit: BeatEdit::Add { subtrack, index },
                    },
                    Edit::SetGroupCollapsed {
                        track_id,
                        collapsed: false,
                    },
                ]))?;
                Some(vec![Row::subtrack(track_id, id)])
            }
            Self::DeleteSubtracks {
                track_id,
                selection,
            } => {
                candidate.edit(Edit::Beat {
                    track_id,
                    edit: BeatEdit::Remove { ids: selection },
                })?;
                Some(Vec::new())
            }
            Self::Duplicate { selection } => {
                let copies: Vec<_> = candidate
                    .track_selection_roots(&selection)
                    .into_iter()
                    .map(|track_id| (track_id, Id::new_v4()))
                    .collect();
                let edits = copies
                    .iter()
                    .map(|&(track_id, new_track_id)| Edit::DuplicateTrack {
                        track_id,
                        new_track_id,
                    })
                    .collect();
                candidate.edit(Edit::Batch(edits))?;
                Some(copies.into_iter().map(|(_, id)| Row::track(id)).collect())
            }
            Self::DuplicateSubtracks {
                track_id,
                selection,
            } => {
                let count = selection.len();
                let selection: HashSet<_> = selection.into_iter().collect();
                let beat = project
                    .beat(track_id)
                    .ok_or_else(|| Error("Beat track not found".into()))?;
                let copies: Vec<_> = beat
                    .subtracks
                    .iter()
                    .filter(|row| selection.contains(&row.id))
                    .map(|row| (row.id, Id::new_v4()))
                    .collect();
                if copies.is_empty() || copies.len() != count {
                    return Err(Error("Beat subtrack selection is invalid".into()));
                }
                candidate.edit(Edit::Beat {
                    track_id,
                    edit: BeatEdit::Batch(
                        copies
                            .iter()
                            .map(|&(id, new_id)| BeatEdit::Duplicate { id, new_id })
                            .collect(),
                    ),
                })?;
                None
            }
            Self::ReorderSubtracks {
                track_id,
                selection,
                index,
            } => {
                candidate.edit(Edit::Beat {
                    track_id,
                    edit: BeatEdit::Reorder {
                        ids: selection,
                        index,
                    },
                })?;
                None
            }
            Self::Collapse {
                track_id,
                collapsed,
            } => {
                candidate.edit(Edit::SetGroupCollapsed {
                    track_id,
                    collapsed,
                })?;
                None
            }
            Self::Mix { targets, mute } => {
                let edits = targets
                    .into_iter()
                    .map(|row| row.mix_edit(project, mute))
                    .collect::<daw_core::Result<Vec<_>>>()?;
                candidate.edit(Edit::Batch(edits))?;
                None
            }
            Self::Send { track_id, send } => {
                send.apply(&mut candidate, track_id)?;
                None
            }
            Self::MidiInput {
                track_id,
                midi_input,
            } => {
                let track = candidate
                    .tracks
                    .iter()
                    .find(|track| track.id == track_id && track.kind == TrackKind::Midi)
                    .ok_or_else(|| Error("The MIDI track is unavailable".into()))?;
                let options = daw_core::MidiOptions {
                    input_channel: midi_input.input_channel,
                    monitor: midi_input.monitor,
                    ..track.midi_options
                };
                candidate.edit(Edit::SetMidiOptions { track_id, options })?;
                None
            }
            Self::MidiScale {
                track_id,
                midi_input,
            } => {
                let track = candidate
                    .tracks
                    .iter()
                    .find(|track| track.id == track_id && track.kind == TrackKind::Midi)
                    .ok_or_else(|| Error("The MIDI track is unavailable".into()))?;
                let options = daw_core::MidiOptions {
                    root: midi_input.root,
                    scale: midi_input.scale,
                    snap: midi_input.snap,
                    ..track.midi_options
                };
                candidate.edit(Edit::SetMidiOptions { track_id, options })?;
                None
            }
            Self::BeatPitch {
                track_id,
                subtrack_id,
                pitch,
            } => {
                candidate.edit(Edit::Beat {
                    track_id,
                    edit: daw_core::BeatEdit::SetPitch {
                        id: subtrack_id,
                        pitch,
                    },
                })?;
                None
            }
            Self::BeatStops {
                track_id,
                subtrack_id,
                stops,
            } => {
                candidate.edit(Edit::Beat {
                    track_id,
                    edit: daw_core::BeatEdit::SetStops {
                        id: subtrack_id,
                        targets: stops,
                    },
                })?;
                None
            }
            Self::ReorderReturns { selection } => {
                candidate.edit(Edit::ReorderReturns {
                    return_ids: selection,
                })?;
                None
            }
        };
        Ok(Outcome {
            project: candidate,
            selection,
        })
    }
}

fn moved_tracks(
    project: &Project,
    selection: &[Id],
    parent: Option<Id>,
    before: Option<Id>,
) -> daw_core::Result<Project> {
    let boundary = match before {
        Some(id) => project
            .tracks
            .iter()
            .position(|track| track.id == id)
            .ok_or_else(|| Error("Track drop boundary was removed".into()))?,
        None => project.tracks.len(),
    };
    let index = boundary
        - project
            .moving_track_indices(selection)
            .into_iter()
            .take_while(|&index| index < boundary)
            .count();
    project.moved_tracks(selection, parent, index)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn root_only_request_uses_shared_midi_defaults_and_preserves_input_routing() {
        let mut project = Project::default();
        let track_id = project.add_midi_track().unwrap();
        let mut expected = MidiOptions {
            input_channel: Some(3),
            monitor: daw_core::MidiMonitor::On,
            ..Default::default()
        };
        project
            .edit(Edit::SetMidiOptions {
                track_id,
                options: expected,
            })
            .unwrap();
        let request: Request = serde_json::from_value(serde_json::json!({
            "operation": "midi_scale", "track_id": track_id, "midi_input": { "root": 6 },
        }))
        .unwrap();
        expected.root = Some(6);
        let edited = request.apply(&project).unwrap().project;
        assert_eq!(edited.tracks[0].midi_options, expected);
    }

    #[test]
    fn selected_tracks_move_into_a_group_in_project_order() {
        let mut project = Project::default();
        let first = project.add_track().unwrap();
        let middle = project.add_track().unwrap();
        let last = project.add_midi_track().unwrap();
        let group = project.add_group_track().unwrap();
        let moved = Request::Move {
            selection: vec![last, first],
            parent: Some(group),
            before: None,
        }
        .apply(&project)
        .unwrap()
        .project;
        let layout: Vec<_> = moved
            .tracks
            .iter()
            .map(|track| (track.id, track.group_id))
            .collect();
        assert_eq!(
            layout,
            [
                (middle, None),
                (group, None),
                (first, Some(group)),
                (last, Some(group))
            ]
        );
        assert_eq!(project.tracks[0].id, first);
    }

    #[test]
    fn group_cannot_move_into_its_own_descendant() {
        let mut project = Project::default();
        let group = project.add_group_track().unwrap();
        let child = project.add_track_in_group(group, TrackKind::Group).unwrap();
        let request = Request::Move {
            selection: vec![group, child],
            parent: Some(child),
            before: None,
        };
        assert!(request.apply(&project).is_err());
        assert_eq!(project.tracks[1].group_id, Some(group));
    }

    #[test]
    fn group_and_ungroup_return_the_new_selection() {
        let mut project = Project::default();
        let first = project.add_track().unwrap();
        let middle = project.add_midi_track().unwrap();
        let last = project.add_beat_track().unwrap();
        let group = Id::new_v4();
        let grouped = Request::Group {
            selection: vec![last, first],
            track_id: group,
        }
        .apply(&project)
        .unwrap();
        assert_eq!(grouped.selection, Some(vec![Row::track(group)]));
        assert_eq!(
            grouped
                .project
                .tracks
                .iter()
                .map(|track| track.id)
                .collect::<Vec<_>>(),
            [group, first, last, middle]
        );

        let ungrouped = Request::Ungroup { track_id: group }
            .apply(&grouped.project)
            .unwrap();
        assert_eq!(
            ungrouped.selection,
            Some(vec![Row::track(first), Row::track(last)])
        );
        assert!(
            ungrouped
                .project
                .tracks
                .iter()
                .all(|track| track.group_id.is_none())
        );
    }

    #[test]
    fn mix_action_inverts_selected_tracks_individually() {
        let mut project = Project::default();
        let first = project.add_track().unwrap();
        let second = project.add_midi_track().unwrap();
        project
            .edit(Edit::SetTrackMuted {
                track_id: first,
                muted: true,
            })
            .unwrap();
        let changed = Request::Mix {
            targets: vec![Row::track(first), Row::track(second)],
            mute: true,
        }
        .apply(&project)
        .unwrap();
        assert!(!changed.project.tracks[0].muted);
        assert!(changed.project.tracks[1].muted);
    }
}
