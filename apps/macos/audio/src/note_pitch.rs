//! Native note drags feed the shared live pitch mailboxes on the control thread.
use crate::TimelineAudio;
use daw_core::{Id, Project};
use daw_output::AudioOutput;
use serde::Deserialize;
use std::{
    collections::{HashMap, HashSet},
    ffi::{CStr, c_char},
};

#[derive(Deserialize)]
pub(super) struct Preview {
    pub gesture: Id,
    project: Id,
    track: Id,
    notes: Vec<Note>,
}

#[derive(Deserialize)]
struct Note {
    clip: Id,
    note: Id,
    pitch: u8,
}

type Key = (Id, Id, Id);

#[derive(Default)]
pub(super) struct Active {
    gesture: Option<Id>,
    notes: HashMap<Key, u8>,
    released: HashSet<Key>,
}

impl Active {
    pub fn update(&mut self, preview: Option<Preview>, project: Id, output: Option<&AudioOutput>) {
        let preview = preview.filter(|preview| {
            preview.project == project
                && output.is_some_and(|output| output.transport_intent().playing)
        });
        let gesture = preview.as_ref().map(|preview| preview.gesture);
        let mut next = HashMap::new();
        if let (Some(preview), Some(output)) = (preview, output) {
            for note in preview.notes {
                let key = (preview.track, note.clip, note.note);
                if note.pitch <= 127
                    && (self.notes.get(&key) == Some(&note.pitch)
                        || output.set_live_midi_pitch(key.0, key.1, key.2, note.pitch, true))
                {
                    next.insert(key, note.pitch);
                }
            }
        }
        if let Some(output) = output {
            for (key, pitch) in self.notes.drain() {
                if !next.contains_key(&key) {
                    restore(output, key, pitch);
                }
            }
        }
        self.gesture = gesture;
        self.notes = next;
    }

    pub fn release(
        &mut self,
        gesture: Option<Id>,
        project: &Project,
        wait_for_samples: bool,
        output: Option<&AudioOutput>,
    ) {
        let matched = gesture.is_some() && self.gesture == gesture;
        self.gesture = None;
        if let Some(output) = output {
            for (key, pitch) in self.notes.drain() {
                let (track, clip, note) = key;
                let saved = matched
                    && !wait_for_samples
                    && project
                        .tracks
                        .iter()
                        .find(|row| row.id == track)
                        .and_then(|row| row.clips.iter().find(|entry| entry.id == clip))
                        .and_then(|entry| {
                            project
                                .assets
                                .iter()
                                .find(|asset| asset.id == entry.asset_id)
                        })
                        .and_then(|asset| asset.midi_pattern.as_ref())
                        .is_some_and(|pattern| {
                            pattern
                                .notes
                                .iter()
                                .any(|entry| entry.id == note && entry.pitch == pitch)
                        });
                if saved {
                    output.set_live_midi_pitch(track, clip, note, pitch, false);
                    self.released.insert(key);
                } else {
                    restore(output, key, pitch);
                }
            }
        }
        self.notes.clear();
    }

    pub fn confirm_publication(&mut self, output: &AudioOutput) {
        if !self.released.is_empty() && output.current_plan_published() {
            // The published schedule owns the new pitch. Retire the temporary
            // override so a later Undo cannot inherit it.
            self.rollback_release(Some(output));
        }
    }

    pub fn rollback_release(&mut self, output: Option<&AudioOutput>) {
        if let Some(output) = output {
            for (track, clip, note) in self.released.drain() {
                output.restore_released_midi_pitch(track, clip, note);
            }
        }
        self.released.clear();
    }

    pub fn cancel(&mut self, output: Option<&AudioOutput>) {
        self.gesture = None;
        if let Some(output) = output {
            for (key, pitch) in self.notes.drain() {
                restore(output, key, pitch);
            }
        }
        self.notes.clear();
    }
}

fn restore(output: &AudioOutput, (track, clip, note): Key, pitch: u8) {
    output.set_live_midi_pitch(track, clip, note, pitch, false);
    output.restore_released_midi_pitch(track, clip, note);
}

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_audio_preview_note_pitch(
    audio: *const TimelineAudio,
    request: *const c_char,
) -> bool {
    let preview = if request.is_null() {
        None
    } else {
        let Ok(preview) = serde_json::from_slice(unsafe { CStr::from_ptr(request) }.to_bytes())
        else {
            return false;
        };
        Some(preview)
    };
    *unsafe { &*audio }.shared.note_pitch_preview.lock().unwrap() = Some(preview);
    true
}
