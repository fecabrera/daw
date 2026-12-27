//! Worker operations and eligibility for the native Clip menu.
use daw_core::{BounceMode, BounceRequest, Edit, Id, Project, TrackKind};
use daw_project::{BounceProgress, NormalizeMode, NormalizeOptions, NormalizeProgress, Session};
use serde::Deserialize;
use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Action {
    ImportAudio,
    DropAudio,
    AddPattern,
    Split,
    Merge,
    Bounce,
    Separate,
    Normalize,
    Reverse,
    Edit,
    Mute,
    Delete,
}

#[derive(Deserialize)]
pub struct Request {
    action: Action,
    clips: Vec<Id>,
    primary: Option<Id>,
    track: Option<Id>,
    frame: u64,
    path: Option<PathBuf>,
    normalization: Option<Normalization>,
    bounce_tracks: Option<Vec<Id>>,
    #[serde(default)]
    midi_note_split: daw_core::MidiNoteSplit,
}

#[derive(Deserialize)]
struct Normalization {
    measure: Measure,
    target: f32,
    allow_increase: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Measure {
    SamplePeak,
    TruePeak,
    Integrated,
}

impl Request {
    pub fn is_bounce(&self) -> bool {
        matches!(self.action, Action::Bounce)
    }

    fn bounce_request(&self) -> BounceRequest {
        let (mode, ids) = self
            .bounce_tracks
            .as_ref()
            .map_or((BounceMode::Clips, &self.clips), |tracks| {
                (BounceMode::Tracks, tracks)
            });
        BounceRequest {
            mode,
            ids: ids.clone(),
        }
    }

    pub fn modifies_audio_assets(&self) -> bool {
        matches!(
            self.action,
            Action::ImportAudio | Action::DropAudio | Action::Merge | Action::Bounce
        )
    }

    pub fn enabled(&self, project: &Project) -> bool {
        let track = self
            .track
            .and_then(|id| project.tracks.iter().find(|track| track.id == id));
        let all = project.tracks.iter().flat_map(|track| &track.clips);
        let clips: Vec<_> = all
            .clone()
            .filter(|clip| self.clips.contains(&clip.id))
            .collect();
        let valid_targets = !clips.is_empty()
            && clips.len() == self.clips.len()
            && self.primary.is_some_and(|id| self.clips.contains(&id));
        match self.action {
            Action::ImportAudio | Action::DropAudio => {
                self.track.is_none() || track.is_some_and(|track| track.kind == TrackKind::Audio)
            }
            Action::AddPattern => {
                track.is_some_and(|track| matches!(track.kind, TrackKind::Midi | TrackKind::Beat))
            }
            Action::Bounce if self.bounce_tracks.is_some() => {
                project.bounce_targets(&self.bounce_request()).is_ok()
            }
            _ if !valid_targets => false,
            Action::Split => clips
                .iter()
                .any(|clip| clip.start_frame < self.frame && self.frame < clip.end()),
            Action::Merge => project.can_merge_clips(&self.clips),
            Action::Bounce => project.bounce_targets(&self.bounce_request()).is_ok(),
            Action::Normalize | Action::Reverse => clips
                .iter()
                .all(|clip| project.audio_asset(clip.asset_id).is_some()),
            Action::Mute | Action::Delete => true,
            Action::Edit | Action::Separate => false,
        }
    }

    pub fn apply(
        &self,
        session: &Session,
        cancel: &Arc<AtomicBool>,
    ) -> Result<(Session, super::catalog::Selection), String> {
        let project = &session.project;
        if !self.enabled(project) {
            return Err("The clip command is unavailable for this selection.".into());
        }
        let mut next = session.clone();
        let mut selection = self.clips.clone();
        match self.action {
            Action::ImportAudio => {
                let path = self.path.as_ref().ok_or("No audio file was selected.")?;
                selection = vec![
                    next.import(path, self.track, self.frame)
                        .map_err(|error| error.to_string())?,
                ];
            }
            Action::DropAudio => {
                let path = self.path.as_ref().ok_or("No audio file was dropped.")?;
                let cancelled = || cancel.load(Ordering::Acquire);
                let audio =
                    daw_media::decode_audio_cached(path, project.sample_rate_hz, &cancelled)
                        .map_err(|error| error.to_string())?;
                if cancelled() {
                    return Err("Audio drop cancelled.".into());
                }
                let frame = self.frame.min(u64::MAX - audio.frame_count());
                selection = vec![
                    next.import_decoded_overwrite(path, audio, self.track, frame)
                        .map_err(|error| error.to_string())?,
                ];
            }
            Action::AddPattern => {
                let track = self.track.ok_or("Select a MIDI or beat track.")?;
                let result = if project.beat(track).is_some() {
                    next.project.add_beat_pattern(track, self.frame)
                } else {
                    next.project.add_midi_pattern(track, self.frame)
                };
                selection = vec![result.map_err(|error| error.to_string())?];
            }
            Action::Split => {
                let (edited, new) = project
                    .split_clips(&selection, self.frame, self.midi_note_split)
                    .map_err(|error| error.to_string())?;
                next.project = edited;
                selection.extend(new);
            }
            Action::Merge => {
                let (edited, id) = project
                    .merged_clips(&selection)
                    .map_err(|error| error.to_string())?;
                next.project = edited;
                selection = vec![id];
            }
            Action::Bounce => {
                let progress = BounceProgress {
                    cancel: cancel.clone(),
                    ..Default::default()
                };
                next = session
                    .bounce(&self.bounce_request(), &progress)
                    .map_err(|error| error.to_string())?
                    .session;
                selection = next
                    .project
                    .tracks
                    .iter()
                    .filter(|track| !project.tracks.iter().any(|prior| prior.id == track.id))
                    .flat_map(|track| track.clips.iter().map(|clip| clip.id))
                    .collect();
            }
            Action::Normalize => {
                let config = self
                    .normalization
                    .as_ref()
                    .ok_or("Select normalization settings.")?;
                let mode = match config.measure {
                    Measure::SamplePeak => NormalizeMode::SamplePeak,
                    Measure::TruePeak => NormalizeMode::TruePeak,
                    Measure::Integrated => NormalizeMode::Integrated,
                };
                let options = NormalizeOptions {
                    mode,
                    target: config.target,
                    allow_increase: config.allow_increase,
                };
                let progress = NormalizeProgress {
                    cancel: cancel.clone(),
                    ..Default::default()
                };
                let edits = session
                    .normalize_clips(&selection, options, &progress)
                    .map_err(|error| error.to_string())?;
                next.project
                    .edit(Edit::Batch(edits))
                    .map_err(|error| error.to_string())?;
            }
            Action::Reverse => {
                next.project
                    .edit(Edit::Batch(
                        selection.iter().copied().map(Edit::ReverseClip).collect(),
                    ))
                    .map_err(|error| error.to_string())?;
            }
            Action::Mute => {
                let clip = project
                    .tracks
                    .iter()
                    .flat_map(|track| &track.clips)
                    .find(|clip| Some(clip.id) == self.primary)
                    .ok_or("Clip not found.")?;
                next.project
                    .edit(Edit::Batch(
                        selection
                            .iter()
                            .map(|&clip_id| Edit::SetClipMuted {
                                clip_id,
                                muted: !clip.muted,
                            })
                            .collect(),
                    ))
                    .map_err(|error| error.to_string())?;
            }
            Action::Delete => {
                next.project
                    .edit(Edit::Batch(
                        selection.drain(..).map(Edit::DeleteClip).collect(),
                    ))
                    .map_err(|error| error.to_string())?;
            }
            Action::Edit | Action::Separate => {
                return Err("The clip command is unavailable in the preview.".into());
            }
        }
        let track = next
            .project
            .tracks
            .iter()
            .find(|track| track.clips.iter().any(|clip| selection.contains(&clip.id)))
            .map(|track| track.id)
            .or(self.track)
            .ok_or("Clip destination not found.")?;
        next.prepare_project_audio(&|| cancel.load(Ordering::Acquire), &|_, _| {})
            .map_err(|error| error.to_string())?;
        if cancel.load(Ordering::Acquire) {
            return Err("Clip edit cancelled.".into());
        }
        Ok((
            next,
            super::catalog::Selection {
                track,
                clips: selection,
            },
        ))
    }
}
