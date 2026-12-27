//! Shared Clip menu layout, targets and guarded dispatch for native and egui menus.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClipMenuAction {
    Bounce,
    Import,
    AddMidi,
    Split,
    Merge,
    Separate,
    Normalize,
    Reverse,
    Edit,
    ToggleMuted,
    Delete,
}

impl ClipMenuAction {
    pub const ALL: [Self; 11] = [
        Self::Import,
        Self::AddMidi,
        Self::Split,
        Self::Merge,
        Self::Bounce,
        Self::Separate,
        Self::Normalize,
        Self::Reverse,
        Self::Edit,
        Self::ToggleMuted,
        Self::Delete,
    ];
    pub const GROUPS: [&'static [Self]; 4] = [
        &[Self::Import, Self::AddMidi],
        &[Self::Split, Self::Merge, Self::Bounce],
        &[Self::Separate, Self::Normalize, Self::Reverse],
        &[Self::Edit, Self::ToggleMuted, Self::Delete],
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Split => "Split",
            Self::Bounce => "Bounce",
            Self::Separate => "Separate stems",
            Self::Normalize => "Normalize",
            Self::Edit => "Edit",
            Self::ToggleMuted => "Disable",
            Self::Delete => "Delete",
            _ => self.description(),
        }
    }

    fn description(self) -> &'static str {
        match self {
            Self::Import => "Import clip…",
            Self::AddMidi => "Add MIDI pattern",
            Self::Split => "Split at playhead",
            Self::Merge => "Merge",
            Self::Bounce => "Bounce clips",
            Self::Separate => "Stem separation",
            Self::Normalize => "Normalize gain",
            Self::Reverse => "Reverse",
            Self::Edit => "Edit clip",
            Self::ToggleMuted => "Disable clip",
            Self::Delete => "Delete clip",
        }
    }

    pub fn shortcut(self) -> Option<egui::KeyboardShortcut> {
        match self {
            Self::Import => FileAction::Import.shortcut(),
            Self::Split => Some(ClipAction::Split.shortcut()),
            Self::Merge => Some(ClipAction::Merge.shortcut()),
            Self::Bounce => Some(ClipAction::Bounce.shortcut()),
            _ => None,
        }
    }
}

impl DawUi {
    pub fn clip_menu_action_tooltip(&self, action: ClipMenuAction, ctx: &egui::Context) -> String {
        toolbars::action_tooltip(
            ctx,
            self.clip_menu_description(action, None),
            action.shortcut(),
        )
    }

    fn menu_clip(&self, target: Option<Id>) -> Option<(Id, &Clip)> {
        let id = target.or(self.selected_clip)?;
        self.session.project.tracks.iter().find_map(|track| {
            track
                .clips
                .iter()
                .find(|clip| clip.id == id)
                .map(|clip| (track.id, clip))
        })
    }

    fn menu_clip_targets(&self, id: Id) -> Vec<Id> {
        if self.clip_selected(id) {
            self.selected_clip_ids()
        } else {
            vec![id]
        }
    }

    pub fn clip_menu_action_label(&self, action: ClipMenuAction) -> &'static str {
        self.clip_menu_label_for(action, None)
    }

    fn clip_menu_label_for(&self, action: ClipMenuAction, target: Option<Id>) -> &'static str {
        match action {
            ClipMenuAction::AddMidi
                if self
                    .selected_track
                    .and_then(|id| self.session.project.beat(id))
                    .is_some() =>
            {
                "Add beat pattern"
            }
            ClipMenuAction::ToggleMuted
                if self.menu_clip(target).is_some_and(|(_, clip)| clip.muted) =>
            {
                "Enable"
            }
            _ => action.label(),
        }
    }

    fn clip_menu_description(&self, action: ClipMenuAction, target: Option<Id>) -> &'static str {
        match action {
            ClipMenuAction::AddMidi => self.clip_menu_label_for(action, target),
            ClipMenuAction::ToggleMuted
                if self.menu_clip(target).is_some_and(|(_, clip)| clip.muted) =>
            {
                "Enable clip"
            }
            ClipMenuAction::Delete
                if self
                    .menu_clip(target)
                    .is_some_and(|(_, clip)| self.menu_clip_targets(clip.id).len() > 1) =>
            {
                "Delete selected clips"
            }
            _ => action.description(),
        }
    }

    pub fn clip_menu_action_disabled_hint(&self, action: ClipMenuAction) -> Option<&'static str> {
        (action == ClipMenuAction::Bounce).then_some(if self.portion.is_some() {
            "Clear the time-range selection to bounce whole clips"
        } else {
            "Select whole clips and finish the current operation before bouncing"
        })
    }
    pub fn clip_menu_action_enabled(&self, action: ClipMenuAction, ctx: &egui::Context) -> bool {
        self.clip_menu_enabled_for(action, None, ctx)
    }

    fn clip_menu_enabled_for(
        &self,
        action: ClipMenuAction,
        target: Option<Id>,
        ctx: &egui::Context,
    ) -> bool {
        if !self.clip_actions_available(ctx) {
            return false;
        }
        if action == ClipMenuAction::Import {
            return self.file_action_enabled(FileAction::Import);
        }
        if !self.view_mode.has_clip_lanes() {
            return false;
        }
        if action == ClipMenuAction::AddMidi {
            return self.session.project.tracks.iter().any(|track| {
                Some(track.id) == self.selected_track
                    && matches!(
                        track.kind,
                        daw_core::TrackKind::Midi | daw_core::TrackKind::Beat
                    )
            });
        }
        let Some((_, clip)) = self.menu_clip(target) else {
            return false;
        };
        match action {
            ClipMenuAction::Bounce => self.bounce_targets_enabled(
                daw_core::BounceMode::Clips,
                self.menu_clip_targets(clip.id),
            ),
            ClipMenuAction::Merge => self
                .session
                .project
                .can_merge_clips(&self.menu_clip_targets(clip.id)),
            ClipMenuAction::Split => !self
                .clips_crossed_by_playhead(&self.menu_clip_targets(clip.id))
                .is_empty(),
            ClipMenuAction::Normalize | ClipMenuAction::Reverse => {
                self.clip_targets_are_audio(&self.menu_clip_targets(clip.id))
            }
            ClipMenuAction::Separate => {
                self.view_mode == ViewMode::Timeline
                    && self.separation_enabled()
                    && self
                        .session
                        .project
                        .assets
                        .iter()
                        .any(|asset| asset.id == clip.asset_id && asset.is_audio())
            }
            ClipMenuAction::Edit | ClipMenuAction::ToggleMuted | ClipMenuAction::Delete => true,
            ClipMenuAction::Import | ClipMenuAction::AddMidi => false,
        }
    }

    pub fn perform_clip_menu_action(&mut self, action: ClipMenuAction, ctx: &egui::Context) {
        self.perform_clip_menu_action_for(action, None, ctx);
    }

    fn perform_clip_menu_action_for(
        &mut self,
        action: ClipMenuAction,
        target: Option<Id>,
        ctx: &egui::Context,
    ) {
        if !self.clip_menu_enabled_for(action, target, ctx) {
            return;
        }
        if action == ClipMenuAction::Import {
            self.perform_file_action(FileAction::Import);
            return;
        }
        if action == ClipMenuAction::AddMidi {
            if let Some(track) = self.selected_track {
                self.add_midi_pattern(track, self.session.project.transport.playhead_frame, ctx);
            }
            return;
        }
        let Some((track, clip)) = self.menu_clip(target) else {
            return;
        };
        let (id, muted) = (clip.id, clip.muted);
        match action {
            ClipMenuAction::Bounce => self.start_bounce(
                daw_core::BounceMode::Clips,
                Some(self.menu_clip_targets(id)),
                ctx,
            ),
            ClipMenuAction::Merge => self.merge_clips(&self.menu_clip_targets(id)),
            ClipMenuAction::Split => self.split_at(&self.menu_clip_targets(id)),
            ClipMenuAction::Separate => self.separate_clip(id),
            ClipMenuAction::Normalize => {
                self.normalize_dialog = Some(normalize::Draft::new(self.menu_clip_targets(id)));
            }
            ClipMenuAction::Reverse => self.edit(Edit::Batch(
                self.menu_clip_targets(id)
                    .into_iter()
                    .map(Edit::ReverseClip)
                    .collect(),
            )),
            ClipMenuAction::Edit => self.open_clip_editor(id, track, ctx),
            ClipMenuAction::ToggleMuted => self.edit(Edit::Batch(
                self.menu_clip_targets(id)
                    .into_iter()
                    .map(|clip_id| Edit::SetClipMuted {
                        clip_id,
                        muted: !muted,
                    })
                    .collect(),
            )),
            ClipMenuAction::Delete => self.edit(Edit::Batch(
                self.menu_clip_targets(id)
                    .into_iter()
                    .map(Edit::DeleteClip)
                    .collect(),
            )),
            ClipMenuAction::Import | ClipMenuAction::AddMidi => {}
        }
    }

    pub(super) fn editor_clip_edit_menu(
        &mut self,
        ui: &mut egui::Ui,
        track: Id,
        clip: Option<Id>,
        compact_audio: bool,
    ) {
        let enabled = self.clip_actions_available(ui.ctx()) && !ui.ctx().text_edit_focused();
        let button = icons::note_actions_button(ui, enabled);
        menus::Dropdown::show_from_button(&button, |ui| {
            for action in [
                ClipboardAction::Cut,
                ClipboardAction::Copy,
                ClipboardAction::Paste,
            ] {
                let button = menus::action_button(action.label())
                    .shortcut_text(toolbars::menu_shortcut_text(ui.ctx(), &action.shortcut()));
                let available = self.clipboard_action_enabled(action, ui.ctx());
                if ui.add_enabled(available, button).clicked() {
                    self.perform_clipboard_action(action, ui.ctx());
                    ui.close();
                    return;
                }
            }
            let delete = menus::action_button("Delete");
            if ui
                .add_enabled(
                    self.clip_menu_enabled_for(ClipMenuAction::Delete, clip, ui.ctx())
                        && clip.is_some(),
                    delete,
                )
                .clicked()
            {
                self.perform_clip_menu_action_for(ClipMenuAction::Delete, clip, ui.ctx());
                ui.close();
                return;
            }
            menus::separator(ui);
            let select_all = menus::action_button("Select All")
                .shortcut_text(toolbars::menu_shortcut_text(ui.ctx(), &SELECT_ALL_SHORTCUT));
            if ui.add_enabled(enabled, select_all).clicked() {
                self.portion = None;
                self.select_track_clips(track);
                ui.close();
                return;
            }
            if compact_audio {
                menus::separator(ui);
                self.editor_audio_actions(ui, clip, true);
            }
        });
    }

    pub(super) fn editor_audio_actions(&mut self, ui: &mut egui::Ui, clip: Option<Id>, menu: bool) {
        for action in [
            ClipMenuAction::Split,
            ClipMenuAction::Normalize,
            ClipMenuAction::Reverse,
            ClipMenuAction::ToggleMuted,
            ClipMenuAction::Separate,
        ] {
            let label = self.clip_menu_label_for(action, clip);
            let button = if menu {
                menus::action_button(label)
            } else {
                egui::Button::new(label).min_size(Vec2::new(0.0, toolbars::CONTROL_HEIGHT))
            };
            let enabled = clip.is_some() && self.clip_menu_enabled_for(action, clip, ui.ctx());
            let tooltip = toolbars::action_tooltip_text(
                ui.ctx(),
                self.clip_menu_description(action, clip),
                action.shortcut(),
            );
            if ui
                .add_enabled(enabled, button)
                .on_hover_text(tooltip.clone())
                .on_disabled_hover_text(tooltip)
                .clicked()
            {
                self.perform_clip_menu_action_for(action, clip, ui.ctx());
                if menu {
                    ui.close();
                }
                return;
            }
        }
    }

    pub(super) fn clip_menu(&mut self, ui: &mut egui::Ui) {
        ui.set_min_width(220.0);
        self.clip_menu_items(ui, &ClipMenuAction::GROUPS, None);
    }

    pub(super) fn clip_context_menu(&mut self, ui: &mut egui::Ui, id: Id) {
        self.clip_menu_items(ui, &ClipMenuAction::GROUPS[1..], Some(id));
    }

    fn clip_menu_items(
        &mut self,
        ui: &mut egui::Ui,
        groups: &[&[ClipMenuAction]],
        target: Option<Id>,
    ) {
        for (index, group) in groups.iter().enumerate() {
            if index > 0 {
                menus::separator(ui);
            }
            for &action in *group {
                if action == ClipMenuAction::Reverse
                    && target.is_some_and(|id| !self.clip_targets_are_audio(&[id]))
                {
                    continue;
                }
                let mut button = menus::action_button(self.clip_menu_label_for(action, target));
                if let Some(shortcut) = action.shortcut() {
                    button =
                        button.shortcut_text(toolbars::menu_shortcut_text(ui.ctx(), &shortcut));
                }
                let response =
                    ui.add_enabled(self.clip_menu_enabled_for(action, target, ui.ctx()), button);
                let tooltip = toolbars::action_tooltip_text(
                    ui.ctx(),
                    self.clip_menu_description(action, target),
                    action.shortcut(),
                );
                let response = response
                    .on_hover_text(tooltip.clone())
                    .on_disabled_hover_text(tooltip);
                if response.clicked() {
                    self.perform_clip_menu_action_for(action, target, ui.ctx());
                    ui.close();
                }
            }
        }
    }
}
