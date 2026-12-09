//! Keyboard shortcuts for clip selection and clearing selections.
use super::*;

pub const SELECT_ALL_SHORTCUT: egui::KeyboardShortcut =
    egui::KeyboardShortcut::new(egui::Modifiers::COMMAND, egui::Key::A);

pub fn take_select_all_shortcut(ctx: &egui::Context) -> bool {
    ctx.input_mut(|input| {
        let mut pressed = false;
        input.events.retain(|event| {
            if let egui::Event::Key {
                key: egui::Key::A,
                pressed: true,
                repeat,
                modifiers,
                ..
            } = event
                && modifiers.matches_exact(SELECT_ALL_SHORTCUT.modifiers)
                && !(modifiers.mac_cmd && modifiers.ctrl)
            {
                pressed |= !repeat;
                false
            } else {
                true
            }
        });
        pressed
    })
}

impl DawUi {
    pub(super) fn update_timeline_clip_focus(&mut self, ui: &egui::Ui, bounds: Rect) {
        if let Some(inside) = ui.input(|input| {
            input.pointer.any_pressed().then(|| {
                input
                    .pointer
                    .press_origin()
                    .is_some_and(|origin| bounds.contains(origin))
            })
        }) {
            self.timeline_clips_focused = ui.is_enabled() && inside;
        }
    }

    pub fn select_all_enabled(&self, ctx: &egui::Context) -> bool {
        self.select_all_available(ctx, true)
    }

    pub(super) fn select_all_available(&self, ctx: &egui::Context, check_drag: bool) -> bool {
        (if check_drag {
            self.selection_escape_available(ctx) && !ctx.input(|input| input.pointer.any_down())
        } else {
            self.selection_shortcut_environment_allowed(ctx, false)
        }) && !ctx.text_edit_focused()
            && (self.focused_effect_chain(ctx).is_some()
                || self.timeline_clips_focused
                || self.focused_midi_note_track().is_some())
    }

    fn focused_effect_chain(&self, ctx: &egui::Context) -> Option<&[daw_core::EffectInstance]> {
        if !self.effects_lane_visible()
            || self.instrument_ui.effects_layer.is_some()
            || !self.effects_lane_focus.owns(ctx)
        {
            return None;
        }
        let target = self.effects_target()?;
        self.effect_chain(target).map(|(effects, _)| effects)
    }

    pub fn perform_select_all(&mut self, ctx: &egui::Context) {
        if !self.select_all_enabled(ctx) {
            return;
        }
        if let Some(effects) = self.focused_effect_chain(ctx) {
            self.selected_effects = effects.iter().map(|effect| effect.id).collect();
        } else if self.timeline_clips_focused {
            let mut ids = self
                .session
                .project
                .tracks
                .iter()
                .flat_map(|track| &track.clips)
                .map(|clip| clip.id);
            let first = ids.next();
            self.selected_clips = first.into_iter().chain(ids).collect();
            self.selected_clip = self
                .selected_clip
                .filter(|id| self.selected_clips.contains(id))
                .or(first);
            self.portion = None;
        } else if let Some(track) = self.focused_midi_note_track() {
            self.select_all_midi_notes(track);
        }
        ctx.request_repaint();
    }

    pub(super) fn select_all_shortcuts(&mut self, ctx: &egui::Context) {
        if self.select_all_enabled(ctx)
            && !egui::Popup::is_any_open(ctx)
            && take_select_all_shortcut(ctx)
        {
            self.perform_select_all(ctx);
        }
    }

    pub(super) fn selection_shortcut_environment_available(&self, ctx: &egui::Context) -> bool {
        self.selection_shortcut_environment_allowed(ctx, true)
    }

    pub(super) fn selection_shortcut_environment_allowed(
        &self,
        ctx: &egui::Context,
        check_drag: bool,
    ) -> bool {
        self.edit_shortcuts_allowed(ctx, check_drag)
            && self.track_name_edit.is_none()
            && self.tempo_edit.is_none()
            && (!check_drag
                || (!self.time_signature_control.active()
                    && self.time_drag.is_none()
                    && self.musical_drag.is_none()
                    && self.selection_drag.iter().all(Option::is_none)))
            && (self.file_hover.is_none() || !check_drag && !self.file_hover_visible)
    }

    pub(super) fn selection_escape_available(&self, ctx: &egui::Context) -> bool {
        self.selection_shortcut_environment_available(ctx)
            && !self.compact_tracks_gesture_active()
            && !self.clip_catalog_drag_active()
            && self.effects_drag.is_none()
            && self.component_drag.is_none()
            && !self.instrument_ui.has_layer_gesture()
            && !strip_reorder::dragging(ctx)
    }

    pub(super) fn selection_escape(&mut self, ctx: &egui::Context) {
        let beat_editor = self.lower_editor_visible()
            && self
                .editor_track()
                .is_some_and(|track| track.kind == daw_core::TrackKind::Beat);
        if !self.selection_escape_available(ctx)
            || (self.lower_editor_visible() && self.midi_editor.dragging())
            || ctx.text_edit_focused()
            || egui::Popup::is_any_open(ctx)
            || (self.view_mode.has_clip_lanes()
                && (self.clip_settings_visible || self.lower_editor_visible())
                && (self.clip_settings_draft.is_some()
                    || self.clip_settings_change.is_some()
                    || self.clip_transpose_drag.is_some()))
            || ctx.input(|input| input.pointer.any_down())
            || self
                .selection_text_focus
                .is_some_and(|id| ctx.memory(|memory| memory.had_focus_last_frame(id)))
        {
            return;
        }
        // Observe before pane widgets consume Escape. Leave the event available for
        // catalog deselection, while text editors and active gestures keep precedence.
        if !ctx.input(|input| {
            input.events.iter().any(|event| {
                matches!(event,
                egui::Event::Key { key: egui::Key::Escape, pressed: true,
                    repeat: false, modifiers, .. } if modifiers.is_none())
            })
        }) {
            return;
        }
        if self.view_mode == ViewMode::Instrument {
            self.deselect_beat_subtracks();
            self.clear_layer_selections_except(None);
        } else if self.view_mode == ViewMode::Mixer {
            self.clear_beat_subtrack_context();
            self.selected_track = None;
            self.selected_tracks.clear();
            self.master_selected = false;
        } else if (beat_editor
            || (self.view_mode == ViewMode::Timeline
                && self
                    .timeline_beats
                    .rows
                    .keys()
                    .any(|id| self.timeline_beat_child_selected(*id))))
            && self.has_selected_beat_subtracks()
        {
            self.deselect_beat_subtracks();
        } else if self.selected_clip.is_some()
            || !self.selected_clips.is_empty()
            || self.portion.is_some()
        {
            self.selected_clip = None;
            self.selected_clips.clear();
            self.portion = None;
        } else if self.view_mode == ViewMode::Timeline {
            self.clear_beat_subtrack_context();
            self.selected_track = None;
            self.selected_tracks.clear();
            self.master_selected = false;
        }
        ctx.request_repaint();
    }
}
