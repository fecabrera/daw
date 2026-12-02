//! Delete routing shared by Timeline and Editor, with note and text precedence.
use super::*;

/// Consume pressed Delete/Backspace events, including repeats, while reserving
/// Command/Ctrl for the contextual Delete action. A held key must not fall through from
/// deleting notes/units to deleting their containing clip.
pub(super) fn take_delete(ctx: &egui::Context) -> bool {
    ctx.input_mut(|input| {
        let mut pressed = false;
        input.events.retain(|event| {
            if let egui::Event::Key {
                key: egui::Key::Delete | egui::Key::Backspace,
                pressed: true,
                repeat,
                modifiers,
                ..
            } = event
                && !modifiers.command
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
    pub(super) fn delete_clip_shortcut(&mut self, ctx: &egui::Context, enabled: bool) {
        if !enabled
            || !self.clip_actions_available(ctx)
            || ctx.input(|input| input.pointer.any_down())
        {
            return;
        }
        if self.lower_editor_visible() && !self.midi_editor.delete_clips && self.portion.is_none() {
            return;
        }
        if !take_delete(ctx) {
            return;
        }
        self.delete_clip_selection();
    }

    pub(super) fn delete_clip_selection(&mut self) {
        if self.portion.is_some() {
            self.delete_portion();
        } else {
            let clips = self.selected_clip_snapshots();
            if !clips.is_empty() {
                self.edit(Edit::Batch(
                    clips
                        .into_iter()
                        .map(|entry| Edit::DeleteClip(entry.clip.id))
                        .collect(),
                ));
            }
        }
    }
}
