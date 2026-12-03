//! Clipboard commands routed to the focused editing pane.

use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClipboardAction {
    Cut,
    Copy,
    Paste,
    PasteReplace,
}

impl ClipboardAction {
    pub const ALL: [Self; 4] = [Self::Cut, Self::Copy, Self::Paste, Self::PasteReplace];

    pub fn label(self) -> &'static str {
        match self {
            Self::Cut => "Cut",
            Self::Copy => "Copy",
            Self::Paste => "Paste",
            Self::PasteReplace => "Paste Replace",
        }
    }

    pub fn shortcut(self) -> egui::KeyboardShortcut {
        match self {
            Self::Cut => egui::KeyboardShortcut::new(egui::Modifiers::COMMAND, egui::Key::X),
            Self::Copy => ClipAction::Copy.shortcut(),
            Self::Paste => ClipAction::Paste.shortcut(),
            Self::PasteReplace => egui::KeyboardShortcut::new(
                egui::Modifiers::COMMAND | egui::Modifiers::SHIFT,
                egui::Key::V,
            ),
        }
    }

    fn matches_key(self, key: egui::Key, modifiers: egui::Modifiers) -> bool {
        let shortcut = self.shortcut();
        key == shortcut.logical_key
            && modifiers.matches_exact(shortcut.modifiers)
            && !(modifiers.mac_cmd && modifiers.ctrl)
    }

    /// Consume the raw or translated key event if the native menu owns it.
    pub fn take_forwarded_shortcut(self, ctx: &egui::Context) {
        ctx.input_mut(|input| {
            input.events.retain(|event| match event {
                egui::Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    ..
                } => !self.matches_key(*key, *modifiers),
                egui::Event::Cut => self != Self::Cut,
                egui::Event::Copy => self != Self::Copy,
                egui::Event::Paste(_) => !matches!(self, Self::Paste | Self::PasteReplace),
                _ => true,
            });
        });
    }
}

impl DawUi {
    pub(super) fn focused_midi_note_track(&self) -> Option<Id> {
        if !self.lower_editor_visible()
            || self.midi_editor.delete_clips
            || self.timeline_clips_focused
        {
            return None;
        }
        let track = self.track_context()?;
        self.session
            .project
            .tracks
            .iter()
            .any(|owner| owner.id == track && owner.kind == daw_core::TrackKind::Midi)
            .then_some(track)
    }

    fn clipboard_commands_available(&self, ctx: &egui::Context) -> bool {
        self.clip_actions_available(ctx) && !ctx.text_edit_focused()
    }

    pub fn clipboard_action_enabled(&self, action: ClipboardAction, ctx: &egui::Context) -> bool {
        self.clipboard_action_available(action, ctx, true)
    }

    pub(super) fn clipboard_action_available(
        &self,
        action: ClipboardAction,
        ctx: &egui::Context,
        check_drag: bool,
    ) -> bool {
        self.clip_actions_allowed(ctx, check_drag)
            && !ctx.text_edit_focused()
            && if let Some(track) = self.focused_midi_note_track() {
                self.note_clipboard_action_enabled(action, track)
            } else {
                match action {
                    ClipboardAction::Cut if self.portion.is_some() => self.portion_has_content(),
                    ClipboardAction::Cut | ClipboardAction::Copy => {
                        self.clip_action_available(ClipAction::Copy, ctx, check_drag)
                    }
                    ClipboardAction::Paste => {
                        self.clip_action_available(ClipAction::Paste, ctx, check_drag)
                    }
                    ClipboardAction::PasteReplace => false,
                }
            }
    }

    pub fn perform_clipboard_action(&mut self, action: ClipboardAction, ctx: &egui::Context) {
        if !self.clipboard_action_enabled(action, ctx) {
            return;
        }
        if let Some(track) = self.focused_midi_note_track() {
            self.perform_note_clipboard_action(action, track, ctx);
        } else {
            match action {
                ClipboardAction::Cut => {
                    self.copy_clip(ctx);
                    self.delete_clip_selection();
                }
                ClipboardAction::Copy => self.copy_clip(ctx),
                ClipboardAction::Paste => self.paste_clip(),
                ClipboardAction::PasteReplace => {}
            }
        }
    }

    pub(super) fn clipboard_shortcuts(&mut self, ctx: &egui::Context) {
        if !self.clipboard_commands_available(ctx) {
            return;
        }
        let clip_token = self
            .clip_clipboard
            .as_ref()
            .map(|clipboard| clipboard.token.as_str());
        let note_token = self.note_clipboard_token();
        let internal_paste = |text: &str| [clip_token, note_token].contains(&Some(text));
        let actions = ctx.input_mut(|input| {
            let os_paste = input
                .events
                .iter()
                .any(|event| matches!(event, egui::Event::Paste(_)));
            let mut actions = [false; ClipboardAction::ALL.len()];
            let mut modifiers = input.modifiers;
            input.events.retain(|event| {
                let (action, perform) = match event {
                    egui::Event::ModifiersChanged(next) => {
                        modifiers = *next;
                        return true;
                    }
                    egui::Event::Key {
                        key,
                        pressed: true,
                        repeat,
                        modifiers,
                        ..
                    } => {
                        let Some(action) = ClipboardAction::ALL
                            .into_iter()
                            .find(|action| action.matches_key(*key, *modifiers))
                        else {
                            return true;
                        };
                        (
                            action,
                            (!repeat
                                || matches!(
                                    action,
                                    ClipboardAction::Copy | ClipboardAction::Paste
                                ))
                                && (action != ClipboardAction::Paste || !os_paste),
                        )
                    }
                    egui::Event::Cut => {
                        (ClipboardAction::Cut, plain_clipboard_modifiers(modifiers))
                    }
                    egui::Event::Copy => {
                        (ClipboardAction::Copy, plain_clipboard_modifiers(modifiers))
                    }
                    egui::Event::Paste(text)
                        if internal_paste(text)
                            && ClipboardAction::PasteReplace
                                .matches_key(egui::Key::V, modifiers) =>
                    {
                        (ClipboardAction::PasteReplace, true)
                    }
                    egui::Event::Paste(text)
                        if internal_paste(text) && plain_clipboard_modifiers(modifiers) =>
                    {
                        (ClipboardAction::Paste, true)
                    }
                    _ => return true,
                };
                actions[action as usize] |= perform;
                false
            });
            actions
        });
        for (action, pressed) in ClipboardAction::ALL.into_iter().zip(actions) {
            if pressed
                && !(action == ClipboardAction::Paste
                    && actions[ClipboardAction::PasteReplace as usize])
            {
                self.perform_clipboard_action(action, ctx);
            }
        }
    }
}

fn plain_clipboard_modifiers(modifiers: egui::Modifiers) -> bool {
    !(modifiers.shift || modifiers.alt || modifiers.mac_cmd && modifiers.ctrl)
}
