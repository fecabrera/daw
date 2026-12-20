//! Clipboard commands shared by the MIDI toolbar and note context menus.

use super::*;
use daw_core::Project;

pub(super) struct NoteClipboard {
    project: Id,
    token: String,
    notes: Vec<ClipboardNote>,
}

struct ClipboardNote {
    start: f64,
    end: f64,
    pitch: u8,
    velocity: u8,
}

/// Musical time for the editable occurrence of a MIDI pattern.
struct NoteClipTime {
    clip_start: f64,
    source_start: f64,
    quarter_per_tick: f64,
    visible_ticks: f64,
}

impl NoteClipTime {
    fn new(project: &Project, clock: &daw_core::MusicalClock, clip: &Clip) -> Self {
        let stretch = clip.stretch.map_or(1.0, |stretch| stretch.ratio());
        let ticks_per_frame = f64::from(MIDI_TICKS_PER_BEAT) * f64::from(project.tempo_bpm)
            / (f64::from(project.sample_rate_hz) * 60.0 * stretch);
        let duration = clock.reference_position(clip.start_frame, clip.end(), project.tempo_bpm);
        let visible = clip.repeat.map_or(duration, |repeat| {
            duration.min(repeat.length_frames - repeat.phase_frame)
        });
        Self {
            clip_start: clock.quarter_at(clip.start_frame),
            source_start: clip.source_frame(0) as f64 * ticks_per_frame,
            quarter_per_tick: stretch / f64::from(MIDI_TICKS_PER_BEAT),
            visible_ticks: visible as f64 * ticks_per_frame,
        }
    }

    fn quarter(&self, tick: u32) -> f64 {
        self.clip_start + (f64::from(tick) - self.source_start) * self.quarter_per_tick
    }

    fn tick(&self, quarter: f64) -> f64 {
        (self.source_start + (quarter - self.clip_start) / self.quarter_per_tick).round()
    }
}

impl DawUi {
    fn note_actions_available(&self, ui: &egui::Ui) -> bool {
        ui.is_enabled()
            && self.edit_shortcuts_available(ui.ctx())
            && !self.midi_editor.dragging()
            && !ui.ctx().text_edit_focused()
    }

    pub(crate) fn note_clipboard_action_enabled(&self, action: ClipboardAction, track: Id) -> bool {
        let selected = !self.midi_editor.selected_notes.is_empty();
        let can_paste = self
            .midi_editor
            .note_clipboard
            .as_ref()
            .is_some_and(|clipboard| clipboard.project == self.session.project.project_id);
        match action {
            ClipboardAction::Cut | ClipboardAction::Copy => selected,
            ClipboardAction::PasteReplace => can_paste && selected,
            ClipboardAction::Paste => {
                can_paste
                    && self.session.project.tracks.iter().any(|owner| {
                        owner.id == track
                            && owner
                                .clips
                                .iter()
                                .any(|clip| Some(clip.id) == self.selected_clip)
                    })
            }
        }
    }

    pub(super) fn midi_note_action_items(&mut self, ui: &mut egui::Ui, track: Id) {
        let available = self.note_actions_available(ui);
        for action in ClipboardAction::ALL {
            let button = menus::action_button(action.label())
                .shortcut_text(toolbars::menu_shortcut_text(ui.ctx(), &action.shortcut()));
            if ui
                .add_enabled(
                    available && self.note_clipboard_action_enabled(action, track),
                    button,
                )
                .clicked()
            {
                self.perform_note_clipboard_action(action, track, ui.ctx());
                ui.close();
                return;
            }
        }
        let delete = egui::KeyboardShortcut::new(egui::Modifiers::NONE, egui::Key::Delete);
        if ui
            .add_enabled(
                available && !self.midi_editor.selected_notes.is_empty(),
                menus::action_button("Delete")
                    .shortcut_text(toolbars::menu_shortcut_text(ui.ctx(), &delete)),
            )
            .clicked()
        {
            self.delete_selected_midi_notes();
            ui.close();
        }
        menus::separator(ui);
        let select_all = menus::action_button("Select All")
            .shortcut_text(toolbars::menu_shortcut_text(ui.ctx(), &SELECT_ALL_SHORTCUT));
        if ui.add_enabled(available, select_all).clicked() {
            self.select_all_midi_notes(track);
            ui.close();
        }
    }

    pub(crate) fn midi_mode_buttons(&mut self, ui: &mut egui::Ui) {
        let [edit, draw] = editor_toolbar::mode_buttons(
            ui,
            ["Edit", "Draw"],
            usize::from(self.midi_editor.draw_mode),
        );
        if edit.clicked() || draw.clicked() {
            self.midi_editor.draw_mode = draw.clicked();
        }
    }

    pub(crate) fn midi_delete_button(&mut self, ui: &mut egui::Ui) {
        let enabled =
            self.note_actions_available(ui) && !self.midi_editor.selected_notes.is_empty();
        if icons::panel_button(
            ui,
            icons::Lucide::Trash2,
            "Delete notes",
            enabled,
            theme::palette(ui.ctx()).text,
        )
        .clicked()
        {
            self.delete_selected_midi_notes();
        }
    }

    pub(crate) fn midi_note_actions_dropdown(&mut self, ui: &mut egui::Ui, track: Id) {
        let button = icons::note_actions_button(ui, self.note_actions_available(ui));
        #[cfg(test)]
        {
            self.midi_editor.note_actions_bounds = button.rect;
        }
        menus::Dropdown::show_from_button(&button, |ui| self.midi_note_action_items(ui, track));
    }

    pub(crate) fn note_clipboard_token(&self) -> Option<&str> {
        self.midi_editor
            .note_clipboard
            .as_ref()
            .filter(|clipboard| clipboard.project == self.session.project.project_id)
            .map(|clipboard| clipboard.token.as_str())
    }

    pub(crate) fn perform_note_clipboard_action(
        &mut self,
        action: ClipboardAction,
        track: Id,
        ctx: &egui::Context,
    ) {
        match action {
            ClipboardAction::Copy | ClipboardAction::Cut => {
                if let Some(clipboard) = self.copy_midi_notes(track) {
                    if action == ClipboardAction::Cut {
                        self.delete_selected_midi_notes();
                    }
                    ctx.copy_text(clipboard.token.clone());
                    self.midi_editor.note_clipboard = Some(clipboard);
                }
            }
            ClipboardAction::Paste | ClipboardAction::PasteReplace => {
                if let Err(error) =
                    self.paste_midi_notes(track, action == ClipboardAction::PasteReplace)
                {
                    self.fail(error);
                }
            }
        }
    }

    pub(crate) fn select_all_midi_notes(&mut self, track: Id) {
        let project = &self.session.project;
        let Ok(clock) = project.musical_clock() else {
            return;
        };
        let Some(owner) = project
            .tracks
            .iter()
            .find(|owner| owner.id == track && owner.kind == TrackKind::Midi)
        else {
            return;
        };
        let mut selection = HashSet::new();
        let mut primary = None;
        for clip in &owner.clips {
            let Some(pattern) = midi_pattern_for(project, clip) else {
                continue;
            };
            let time = NoteClipTime::new(project, &clock, clip);
            let end = time.source_start + time.visible_ticks;
            for note in &pattern.notes {
                if f64::from(note.start_tick) < end
                    && f64::from(note.start_tick + note.length_ticks) > time.source_start
                {
                    selection.insert((clip.id, note.id));
                    if Some(clip.id) == self.selected_clip {
                        primary.get_or_insert(note.id);
                    }
                }
            }
        }
        self.midi_editor.selected_note = self
            .midi_editor
            .selected_note
            .filter(|note| {
                self.selected_clip
                    .is_some_and(|clip| selection.contains(&(clip, *note)))
            })
            .or(primary);
        self.midi_editor.selected_notes = selection;
        self.midi_editor.delete_clips = false;
    }

    fn copy_midi_notes(&self, track: Id) -> Option<NoteClipboard> {
        let project = &self.session.project;
        let clock = project.musical_clock().ok()?;
        let owner = project.tracks.iter().find(|owner| owner.id == track)?;
        let mut notes = Vec::new();
        for clip in &owner.clips {
            let Some(pattern) = midi_pattern_for(project, clip) else {
                continue;
            };
            let time = NoteClipTime::new(project, &clock, clip);
            notes.extend(
                pattern
                    .notes
                    .iter()
                    .filter(|note| {
                        self.midi_editor
                            .selected_notes
                            .contains(&(clip.id, note.id))
                    })
                    .map(|note| ClipboardNote {
                        start: time.quarter(note.start_tick),
                        end: time.quarter(note.start_tick + note.length_ticks),
                        pitch: note.pitch,
                        velocity: note.velocity,
                    }),
            );
        }
        notes.sort_by(|a, b| a.start.total_cmp(&b.start).then(a.pitch.cmp(&b.pitch)));
        let origin = notes.first()?.start;
        for note in &mut notes {
            note.start -= origin;
            note.end -= origin;
        }
        Some(NoteClipboard {
            project: project.project_id,
            token: format!("{APP_NAME} notes {}", Id::new_v4()),
            notes,
        })
    }

    fn paste_midi_notes(&mut self, track: Id, replace: bool) -> daw_core::Result<()> {
        let project = &self.session.project;
        let Some(clipboard) = self
            .midi_editor
            .note_clipboard
            .as_ref()
            .filter(|clipboard| clipboard.project == project.project_id)
        else {
            return Ok(());
        };
        let Some(owner) = project.tracks.iter().find(|owner| owner.id == track) else {
            return Ok(());
        };
        let clock = project.musical_clock()?;
        let mut drafts = if replace {
            self.midi_note_removals()
        } else {
            Vec::new()
        };
        let destination = if replace {
            owner
                .clips
                .iter()
                .filter_map(|clip| {
                    let time = NoteClipTime::new(project, &clock, clip);
                    let first = midi_pattern_for(project, clip)?
                        .notes
                        .iter()
                        .filter(|note| {
                            self.midi_editor
                                .selected_notes
                                .contains(&(clip.id, note.id))
                        })
                        .map(|note| note.start_tick)
                        .min()?;
                    Some((clip, time.quarter(first).max(time.clip_start)))
                })
                .min_by(|a, b| a.1.total_cmp(&b.1))
        } else {
            owner
                .clips
                .iter()
                .find(|clip| Some(clip.id) == self.selected_clip)
                .map(|clip| {
                    let playhead = project.transport.playhead_frame;
                    let local =
                        clock.reference_position(clip.start_frame, playhead, project.tempo_bpm);
                    let original_pass = clip
                        .repeat
                        .is_none_or(|repeat| local < repeat.length_frames - repeat.phase_frame);
                    let frame =
                        if (clip.start_frame..clip.end()).contains(&playhead) && original_pass {
                            playhead
                        } else {
                            clip.start_frame
                        };
                    (clip, clock.quarter_at(frame))
                })
        };
        let Some((clip, anchor)) = destination else {
            return Ok(());
        };
        let Some(pattern) = midi_pattern_for(project, clip) else {
            return Ok(());
        };
        let time = NoteClipTime::new(project, &clock, clip);
        let first = time.source_start.round();
        let last = (time.source_start + time.visible_ticks)
            .round()
            .min(f64::from(pattern.length_ticks));
        let target = clip.id;
        let mut draft = drafts
            .iter()
            .position(|(clip, _)| *clip == target)
            .map_or_else(|| pattern.clone(), |index| drafts.remove(index).1);
        let mut selected = HashSet::new();
        let mut primary = None;
        for entry in &clipboard.notes {
            let start = time.tick(anchor + entry.start);
            let end = time.tick(anchor + entry.end).max(start + 1.0);
            if start < first || end > last {
                return Err(daw_core::Error(
                    "Pasted notes do not fit in the editable part of the pattern".into(),
                ));
            }
            let id = Id::new_v4();
            draft.notes.push(MidiNote {
                id,
                start_tick: start as u32,
                length_ticks: (end - start) as u32,
                pitch: entry.pitch,
                velocity: entry.velocity,
            });
            selected.insert((target, id));
            primary.get_or_insert(id);
        }
        draft
            .notes
            .sort_by_key(|note| (note.start_tick, note.pitch, note.id));
        drafts.push((target, draft));
        self.edit(Edit::Batch(note_replacement_edits(drafts)));
        // Publish selection only after the pattern edit succeeds.
        if self
            .session
            .project
            .tracks
            .iter()
            .flat_map(|track| &track.clips)
            .find(|clip| clip.id == target)
            .and_then(|clip| midi_pattern_for(&self.session.project, clip))
            .is_some_and(|pattern| pattern.notes.iter().any(|note| Some(note.id) == primary))
        {
            self.editor_select_clip(target, track);
            self.midi_editor.selected_notes = selected;
            self.midi_editor.selected_note = primary;
            self.midi_editor.delete_clips = false;
        }
        Ok(())
    }
}

pub(super) fn midi_pattern_for<'a>(project: &'a Project, clip: &Clip) -> Option<&'a MidiPattern> {
    project
        .assets
        .iter()
        .find(|asset| asset.id == clip.asset_id)?
        .midi_pattern
        .as_ref()
}

pub(super) fn note_replacement_edits(drafts: Vec<(Id, MidiPattern)>) -> Vec<Edit> {
    drafts
        .into_iter()
        .map(|(clip_id, pattern)| Edit::ReplaceMidiPattern { clip_id, pattern })
        .collect()
}
