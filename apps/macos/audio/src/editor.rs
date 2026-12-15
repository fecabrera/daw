//! Lower editor changes use the same immutable pattern replacement as egui.
use daw_core::{
    BeatResolution, ClipChannels, ClipFade, Edit, Error, Id, MidiNote, MidiPattern, Project, Result,
};
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(tag = "operation", rename_all = "snake_case")]
pub enum Request {
    Batch {
        edits: Vec<Request>,
    },
    BeatStep {
        clip: Id,
        #[serde(flatten)]
        step: BeatStepChange,
    },
    BeatSteps {
        clip: Id,
        steps: Vec<BeatStepChange>,
    },
    BeatGrid {
        clip: Id,
        bars: u8,
        resolution: BeatResolution,
    },
    AudioGain {
        clip: Id,
        gain_db: f32,
    },
    AudioName {
        clip: Id,
        name: String,
    },
    AudioTranspose {
        clip: Id,
        transpose: i8,
    },
    AudioChannels {
        clip: Id,
        channels: ClipChannels,
    },
    AudioFade {
        clip: Id,
        left: bool,
        fade: ClipFade,
    },
    AudioFades {
        clips: Vec<Id>,
        left: bool,
        fade_change: FadeChange,
    },
}

#[derive(Deserialize)]
pub struct FadeChange {
    crossfade: Option<bool>,
    duration_delta: Option<i64>,
    level_delta: Option<f32>,
    position_delta: Option<f32>,
}

impl FadeChange {
    fn apply(&self, project: &Project, clips: &[Id], left: bool) -> Result<Project> {
        let mut next = project.clone();
        let mut seen = std::collections::HashSet::new();
        for &id in clips {
            if !seen.insert(id) {
                continue;
            }
            let (track, clip) = project
                .tracks
                .iter()
                .find_map(|track| {
                    track
                        .clips
                        .iter()
                        .find(|clip| clip.id == id)
                        .map(|clip| (track, clip))
                })
                .ok_or_else(|| Error("Editor clip was not found".into()))?;
            if !project
                .assets
                .iter()
                .any(|asset| asset.id == clip.asset_id && asset.is_audio())
            {
                continue;
            }
            let old = if left {
                clip.fades.fade_in
            } else {
                clip.fades.fade_out
            };
            let crossfade = self.crossfade.unwrap_or(old.crossfade);
            let limit = project.clip_fade_limit_in(track, id, left, crossfade);
            let delta = i128::from(self.duration_delta.unwrap_or(0));
            let fade = ClipFade {
                length_frames: (i128::from(old.length_frames) + delta).clamp(0, i128::from(limit))
                    as u64,
                midpoint: (old.midpoint + self.level_delta.unwrap_or(0.0))
                    .clamp(ClipFade::MIN_LEVEL, ClipFade::MAX_LEVEL),
                midpoint_position: (old.midpoint_position
                    + self.position_delta.unwrap_or(0.0) * if crossfade { -1.0 } else { 1.0 })
                .clamp(ClipFade::MIN_POSITION, ClipFade::MAX_POSITION),
                crossfade,
                ..old
            };
            // Read the other edge after earlier edits have cleared any competing transition.
            let mut fades = next
                .tracks
                .iter()
                .flat_map(|track| &track.clips)
                .find(|clip| clip.id == id)
                .expect("changing fades keeps every clip")
                .fades;
            let edge = if left {
                &mut fades.fade_in
            } else {
                &mut fades.fade_out
            };
            if fade != *edge {
                *edge = fade;
                next.edit(Edit::SetClipFades { clip_id: id, fades })?;
            }
        }
        Ok(next)
    }
}

#[derive(Deserialize)]
pub struct BeatStepChange {
    id: Id,
    tick: u32,
    velocity: Option<u8>,
}

#[derive(Deserialize)]
pub struct MidiChanges {
    clip: Id,
    remove: Vec<Id>,
    notes: Vec<MidiNote>,
    #[serde(default)]
    preserve_overlaps: bool,
}

#[derive(Deserialize)]
pub struct MidiDrawPreview {
    asset: Id,
    note: MidiNote,
}

impl MidiDrawPreview {
    pub fn notes(self, project: &Project) -> Result<Vec<MidiNote>> {
        let source = project
            .assets
            .iter()
            .find(|asset| asset.id == self.asset)
            .and_then(|asset| asset.midi_pattern.as_ref())
            .ok_or_else(|| Error("Select a MIDI clip".into()))?;
        // Only the drawn pitch can change. The view already has the other notes.
        let pitch = MidiPattern {
            length_ticks: source.length_ticks,
            notes: source
                .notes
                .iter()
                .filter(|note| note.pitch == self.note.pitch || note.id == self.note.id)
                .cloned()
                .collect(),
        };
        pitch
            .with_overwritten_note(self.note)
            .map(|preview| preview.notes)
    }
}

pub fn apply_midi(patterns: &[MidiChanges], project: &Project) -> Result<Project> {
    let mut edits = Vec::with_capacity(patterns.len());
    let mut seen = std::collections::HashSet::new();
    for changes in patterns {
        let Some(clip) = project
            .tracks
            .iter()
            .flat_map(|track| &track.clips)
            .find(|clip| clip.id == changes.clip && seen.insert(clip.id))
        else {
            return Err(Error("Invalid MIDI clip selection".into()));
        };
        let mut pattern = project
            .assets
            .iter()
            .find(|asset| asset.id == clip.asset_id)
            .and_then(|asset| asset.midi_pattern.clone())
            .ok_or_else(|| Error("Select a MIDI clip".into()))?;
        let mut removed: std::collections::HashSet<_> = changes.remove.iter().copied().collect();
        if changes.preserve_overlaps {
            removed.extend(changes.notes.iter().map(|note| note.id));
        }
        pattern.notes.retain(|note| !removed.contains(&note.id));
        if changes.preserve_overlaps {
            pattern.notes.extend(changes.notes.iter().cloned());
            pattern
                .notes
                .sort_by_key(|note| (note.start_tick, note.pitch, note.id));
        } else {
            for note in &changes.notes {
                pattern = pattern.with_overwritten_note(note.clone())?;
            }
        }
        edits.push(Edit::ReplaceMidiPattern {
            clip_id: clip.id,
            pattern,
        });
    }
    project.edited(Edit::Batch(edits))
}

impl Request {
    pub fn apply(&self, project: &Project) -> Result<Project> {
        if let Self::AudioFades {
            clips,
            left,
            fade_change,
        } = self
        {
            return fade_change.apply(project, clips, *left);
        }
        project.edited(self.edit(project)?)
    }

    fn edit(&self, project: &Project) -> Result<Edit> {
        let clip_id = match self {
            Self::Batch { edits } => {
                return edits
                    .iter()
                    .map(|edit| edit.edit(project))
                    .collect::<Result<Vec<_>>>()
                    .map(Edit::Batch);
            }
            Self::AudioFades { .. } => {
                return Err(Error("Apply fade changes as a single group".into()));
            }
            Self::BeatStep { clip, .. }
            | Self::BeatSteps { clip, .. }
            | Self::BeatGrid { clip, .. }
            | Self::AudioGain { clip, .. }
            | Self::AudioName { clip, .. }
            | Self::AudioTranspose { clip, .. }
            | Self::AudioChannels { clip, .. }
            | Self::AudioFade { clip, .. } => *clip,
        };
        let (track, clip) = project
            .tracks
            .iter()
            .find_map(|track| {
                track
                    .clips
                    .iter()
                    .find(|clip| clip.id == clip_id)
                    .map(|clip| (track, clip))
            })
            .ok_or_else(|| Error("Editor clip was not found".into()))?;
        let asset = project
            .assets
            .iter()
            .find(|asset| asset.id == clip.asset_id)
            .ok_or_else(|| Error("Editor source was not found".into()))?;
        let beat = || {
            asset
                .beat_pattern
                .as_ref()
                .map(|source| &source.pattern)
                .ok_or_else(|| Error("Select a beat clip".into()))
        };
        let replace_steps = |steps: &[BeatStepChange]| -> Result<Edit> {
            let rows = track
                .beat
                .as_ref()
                .ok_or_else(|| Error("Select a beat track".into()))?;
            let subtracks: std::collections::HashSet<_> =
                rows.subtracks.iter().map(|row| row.id).collect();
            if steps.iter().any(|step| !subtracks.contains(&step.id)) {
                return Err(Error("Beat subtrack was not found".into()));
            }
            Ok(Edit::ReplaceBeatPattern {
                clip_id,
                pattern: beat()?
                    .with_steps(steps.iter().map(|step| (step.id, step.tick, step.velocity)))?,
            })
        };
        let edit = match self {
            Self::BeatStep { step, .. } => replace_steps(std::slice::from_ref(step))?,
            Self::BeatSteps { steps, .. } => replace_steps(steps)?,
            Self::BeatGrid {
                bars, resolution, ..
            } => Edit::ReplaceBeatPattern {
                clip_id,
                pattern: beat()?.with_grid(*bars, *resolution)?,
            },
            Self::AudioGain { gain_db, .. } => Edit::SetClipGain {
                clip_id,
                gain_db: *gain_db,
            },
            Self::AudioName { name, .. } => Edit::SetClipName {
                clip_id,
                name: name.clone(),
            },
            Self::AudioTranspose { transpose, .. } if asset.beat_pattern.is_none() => {
                Edit::SetClipTranspose {
                    clip_id,
                    transpose: *transpose,
                }
            }
            Self::AudioChannels { channels, .. } if asset.is_audio() => Edit::SetClipChannels {
                clip_id,
                channels: *channels,
            },
            Self::AudioFade { left, fade, .. } if asset.is_audio() => {
                let limit = project.clip_fade_limit_in(track, clip_id, *left, fade.crossfade);
                if fade.crossfade && limit == 0 {
                    return Err(Error(
                        "Crossfade needs adjacent audio and available source frames".into(),
                    ));
                }
                let mut fades = clip.fades;
                let edge = if *left {
                    &mut fades.fade_in
                } else {
                    &mut fades.fade_out
                };
                *edge = ClipFade {
                    length_frames: fade.length_frames.min(limit),
                    ..*fade
                };
                Edit::SetClipFades { clip_id, fades }
            }
            _ => return Err(Error("Select an audio clip".into())),
        };
        Ok(edit)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn draw_preview_matches_release_without_replacing_the_source() {
        let mut project = Project::default();
        let track = project.add_midi_track().unwrap();
        let clip = project.add_midi_pattern(track, 0).unwrap();
        let note = |start_tick, length_ticks, pitch, velocity| MidiNote {
            id: Id::new_v4(),
            start_tick,
            length_ticks,
            pitch,
            velocity,
        };
        let left = note(35, 125, 60, 75);
        let covered = note(130, 20, 60, 76);
        let right = note(125, 75, 60, 77);
        let split = note(50, 170, 60, 78);
        let adjacent = note(180, 55, 60, 79);
        let other_pitch = note(80, 140, 64, 80);
        project
            .edit(Edit::ReplaceMidiPattern {
                clip_id: clip,
                pattern: MidiPattern {
                    notes: vec![
                        left.clone(),
                        covered.clone(),
                        right.clone(),
                        split.clone(),
                        adjacent.clone(),
                        other_pitch.clone(),
                    ],
                    ..MidiPattern::default()
                },
            })
            .unwrap();
        let before = project.clone();
        let asset = project.tracks[0].clips[0].asset_id;
        let incoming = note(120, 60, 60, 101);
        let preview = MidiDrawPreview {
            asset,
            note: incoming.clone(),
        }
        .notes(&project)
        .unwrap();
        assert_eq!(project, before);
        assert!(preview.contains(&incoming) && preview.contains(&adjacent));
        assert!(
            preview
                .iter()
                .all(|note| note.pitch == 60 && note.id != covered.id)
        );
        assert!(
            preview
                .iter()
                .any(|note| note.id == left.id && note.length_ticks == 85)
        );
        assert!(
            preview
                .iter()
                .any(|note| note.id == right.id && note.start_tick == 180)
        );
        assert!(
            preview
                .iter()
                .any(|note| note.id == split.id && note.length_ticks == 70)
        );
        assert!(preview.iter().any(|note| {
            note.id != split.id
                && note.start_tick == 180
                && note.length_ticks == 40
                && note.velocity == 78
        }));

        let released = apply_midi(
            &[MidiChanges {
                clip,
                remove: Vec::new(),
                notes: vec![incoming.clone()],
                preserve_overlaps: false,
            }],
            &project,
        )
        .unwrap();
        let result = released
            .assets
            .iter()
            .find(|asset| asset.id == released.tracks[0].clips[0].asset_id)
            .unwrap()
            .midi_pattern
            .as_ref()
            .unwrap();
        let ranges = |notes: &[MidiNote]| {
            let mut spans: Vec<_> = notes
                .iter()
                .filter(|note| note.pitch == 60)
                .map(|note| (note.start_tick, note.length_ticks, note.velocity))
                .collect();
            spans.sort_unstable();
            spans
        };
        assert_eq!(ranges(&preview), ranges(&result.notes));
        let placed = apply_midi(
            &[MidiChanges {
                clip,
                remove: vec![covered.id],
                notes: vec![
                    incoming.clone(),
                    MidiNote {
                        velocity: 90,
                        ..other_pitch.clone()
                    },
                ],
                preserve_overlaps: true,
            }],
            &project,
        )
        .unwrap();
        let placed_notes = &placed
            .assets
            .last()
            .unwrap()
            .midi_pattern
            .as_ref()
            .unwrap()
            .notes;
        assert_eq!(placed_notes.len(), 6);
        for note in [
            left,
            right,
            split,
            adjacent,
            incoming,
            MidiNote {
                velocity: 90,
                ..other_pitch
            },
        ] {
            assert!(placed_notes.contains(&note));
        }
        assert!(result.notes.contains(&other_pitch));
    }

    #[test]
    fn grouped_fades_keep_offsets_and_do_not_restore_cleared_crossfades() {
        let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../examples/demo/project.json");
        let mut project = daw_project::Session::open_document_from_manifest(&fixture)
            .unwrap()
            .into_editor_session()
            .project;
        let first = &mut project.tracks[0].clips[0];
        first.length_frames = 100;
        first.fades.fade_in.length_frames = 20;
        first.fades.fade_out.length_frames = 25;
        first.fades.fade_out.crossfade = true;
        let mut second = first.clone();
        second.id = Id::new_v4();
        second.start_frame = first.end();
        second.source_offset_frame = 100;
        second.length_frames = 200;
        second.fades.fade_in = ClipFade {
            length_frames: 30,
            midpoint: 0.6,
            midpoint_position: 0.65,
            ..ClipFade::default()
        };
        second.fades.fade_out = ClipFade::default();
        let ids = [second.id, first.id];
        project.tracks[0].clips.push(second);
        let before = project.clone();
        let fade: Request = serde_json::from_value(json!({
            "operation": "audio_fades", "clips": ids, "left": true,
            "fade_change": { "duration_delta": 90, "level_delta": 0.1, "position_delta": -0.05 }
        }))
        .unwrap();
        let edited = fade.apply(&project).unwrap();
        let clips = &edited.tracks[0].clips;
        assert_eq!(clips[0].fades.fade_in.length_frames, 99);
        assert_eq!(clips[1].fades.fade_in.length_frames, 120);
        assert!((clips[1].fades.fade_in.midpoint - 0.7).abs() < 1e-6);
        assert!((clips[1].fades.fade_in.midpoint_position - 0.6).abs() < 1e-6);
        assert_eq!(clips[0].fades.fade_out, ClipFade::default());
        assert_eq!(project, before);

        let crossfade: Request = serde_json::from_value(json!({
            "operation": "audio_fades", "clips": ids, "left": true, "fade_change": { "crossfade": true }
        })).unwrap();
        let result = crossfade.apply(&project).unwrap();
        let clips = &result.tracks[0].clips;
        assert!(clips.iter().all(|clip| clip.fades.fade_in.crossfade));
        assert_eq!(clips[0].fades.fade_in.length_frames, 0);
        assert!(clips[1].fades.fade_in.length_frames > 0);
    }
}
