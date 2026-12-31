use super::*;

impl DawUi {
    pub(super) fn focus_track_panel(
        &self,
        ui: &egui::Ui,
        response: &egui::Response,
        returns: bool,
    ) {
        if response.clicked() && !response.double_clicked() {
            crate::unit_selection::focus_navigation(ui, response, Self::track_panel_kind(returns));
        }
    }

    fn track_panel_kind(returns: bool) -> crate::unit_selection::Navigation {
        if returns {
            crate::unit_selection::Navigation::Returns
        } else {
            crate::unit_selection::Navigation::Tracks
        }
    }

    pub(super) fn navigate_track_panel(
        &mut self,
        ui: &egui::Ui,
        rows: &[(Id, Rect)],
        returns: bool,
    ) {
        let lane = Self::track_panel_kind(returns);
        if !crate::unit_selection::focused_navigation(ui.ctx())
            .is_some_and(|(_, focus)| focus == lane)
        {
            return;
        }
        let order: Vec<_> = rows.iter().map(|(id, _)| *id).collect();
        let selected: HashSet<_> = order
            .iter()
            .copied()
            .filter(|id| {
                if self.beat_subtrack_parent().is_some() {
                    self.beat_subtrack_selected(*id)
                } else {
                    self.track_selected(*id)
                }
            })
            .collect();
        let Some(next) = crate::unit_selection::navigate(
            ui,
            lane,
            || {
                self.editing_enabled()
                    && self.track_drag.is_none()
                    && self.track_name_edit.is_none()
                    && !ui.ctx().text_edit_focused()
            },
            &order,
            &selected,
        ) else {
            return;
        };
        let project = &self.session.project;
        let parent = project
            .tracks
            .iter()
            .find(|track| {
                track
                    .beat
                    .as_ref()
                    .is_some_and(|beat| beat.subtracks.iter().any(|row| row.id == next))
            })
            .map(|track| track.id);
        if let Some(parent) = parent {
            self.switch_beat_owner(parent, next, false);
        } else {
            self.switch_track(next, false);
            if self.session.project.beat(next).is_some() {
                self.navigate_beat_owner(next, None, false);
            }
        }
        if let Some((_, rect)) = rows.iter().find(|(id, _)| *id == next) {
            let mut reveal = *rect;
            if self.view_mode == ViewMode::Mixer {
                let y = ui.clip_rect().center().y;
                reveal.min.y = y;
                reveal.max.y = y;
            }
            ui.scroll_to_rect(reveal, None);
        }
        ui.ctx().request_repaint();
    }

    pub(super) fn perform_track_row_action(
        &mut self,
        track: Id,
        action: TrackAction,
        ctx: &egui::Context,
    ) {
        if matches!(
            action,
            TrackAction::Add | TrackAction::AddMidi | TrackAction::AddBeat | TrackAction::AddGroup
        ) {
            self.add_track_to_group_from_menu(track, action, ctx);
        } else if action == TrackAction::AddSubtrack {
            self.add_subtrack_from_menu(track, ctx);
        } else {
            self.perform_track_action(action, ctx);
        }
    }

    pub(super) fn track_selected(&self, id: Id) -> bool {
        self.selected_track == Some(id) || self.selected_tracks.contains(&id)
    }

    /// A track gesture retires the clip selection only when it changes the track selection.
    pub(super) fn switch_track(&mut self, id: Id, toggle: bool) {
        if toggle || self.selected_track != Some(id) || self.selected_tracks.len() > 1 {
            self.clear_timeline_clip_selection();
        }
        self.select_track(id, toggle);
    }

    pub(super) fn select_track_header(&mut self, id: Id, toggle: bool) {
        if !toggle
            && self.track_selected(id)
            && (self.selected_clip.is_some() || !self.selected_clips.is_empty())
        {
            return;
        }
        self.switch_track(id, toggle);
    }

    pub(super) fn select_track(&mut self, id: Id, toggle: bool) {
        self.clear_beat_subtrack_context();
        self.master_selected = false;
        if toggle {
            if let Some(primary) = self.selected_track {
                self.selected_tracks.insert(primary);
            }
            if !self.selected_tracks.remove(&id) {
                self.selected_tracks.insert(id);
                self.selected_track = Some(id);
            } else {
                self.selected_track = self
                    .session
                    .project
                    .tracks
                    .iter()
                    .find(|track| self.selected_tracks.contains(&track.id))
                    .map(|track| track.id);
            }
        } else {
            self.selected_tracks.clear();
            self.selected_tracks.insert(id);
            self.selected_track = Some(id);
        }
    }

    pub(super) fn clear_timeline_clip_selection(&mut self) {
        self.selected_clip = None;
        self.selected_clips.clear();
        self.portion = None;
    }

    pub(super) fn clear_timeline_selection(&mut self) {
        self.clear_timeline_clip_selection();
        self.clear_beat_subtrack_context();
        self.selected_track = None;
        self.selected_tracks.clear();
        self.master_selected = false;
    }

    pub(super) fn select_master(&mut self) {
        if !self.master_selected {
            self.clear_timeline_clip_selection();
        }
        self.clear_beat_subtrack_context();
        self.master_selected = true;
        self.selected_track = None;
        self.selected_tracks.clear();
        self.selected_effects.clear();
        self.effects_catalog.clear();
        self.effects_drag = None;
    }

    pub(super) fn master_selection(&mut self, ui: &egui::Ui, rect: Rect) {
        self.master_selection_input(ui, rect);
    }

    pub(super) fn master_selection_input(&mut self, ui: &egui::Ui, rect: Rect) {
        if ui.is_enabled()
            && self.editing_enabled()
            && ui.rect_contains_pointer(rect)
            && ui.input(|input| input.focused && input.pointer.primary_pressed())
            && !self.master_selected
        {
            self.select_master();
        }
    }

    pub(super) fn prune_track_selection(&mut self) {
        if let Some(parent) = self.beat_subtrack_parent() {
            self.reconcile_beat(parent);
        } else {
            self.clear_beat_subtrack_context();
        }
        self.selected_tracks.retain(|id| {
            self.session
                .project
                .tracks
                .iter()
                .any(|track| track.id == *id)
        });
        self.selected_track = self
            .selected_track
            .filter(|id| {
                self.session
                    .project
                    .tracks
                    .iter()
                    .any(|track| track.id == *id)
            })
            .or_else(|| {
                self.session
                    .project
                    .tracks
                    .iter()
                    .find(|track| self.selected_tracks.contains(&track.id))
                    .map(|track| track.id)
            });
        if let Some(primary) = self.selected_track {
            self.selected_tracks.insert(primary);
        }
    }

    pub fn track_action_enabled(&self, action: TrackAction, ctx: &egui::Context) -> bool {
        self.track_action_available(action, ctx, true)
    }

    fn track_action_available(
        &self,
        action: TrackAction,
        ctx: &egui::Context,
        check_drag: bool,
    ) -> bool {
        let no_egui_drag = !check_drag || ctx.dragged_id().is_none();
        // Non-text controls can retain keyboard focus outside the Tracks pane.
        let input_available = match action {
            TrackAction::Rename | TrackAction::Group | TrackAction::Ungroup
                if matches!(
                    self.view_mode,
                    ViewMode::Timeline | ViewMode::Mixer | ViewMode::Instrument
                ) =>
            {
                !ctx.text_edit_focused() && no_egui_drag
            }
            TrackAction::Bounce
            | TrackAction::Add
            | TrackAction::AddMidi
            | TrackAction::AddBeat
            | TrackAction::AddGroup
            | TrackAction::AddReturn
            | TrackAction::AddSubtrack
            | TrackAction::Duplicate
            | TrackAction::Delete => !ctx.text_edit_focused() && no_egui_drag,
            TrackAction::Mute | TrackAction::Solo if self.view_mode == ViewMode::Mixer => {
                !ctx.text_edit_focused() && no_egui_drag
            }
            TrackAction::Mute | TrackAction::Solo
                if matches!(self.view_mode, ViewMode::Timeline | ViewMode::Instrument) =>
            {
                !ctx.text_edit_focused()
            }
            _ => !ctx.egui_wants_keyboard_input(),
        };
        let mixer_subtrack = self.selected_mixer_beat_row().is_some();
        let subtrack_action = match action {
            TrackAction::Rename => {
                mixer_subtrack
                    || (matches!(self.view_mode, ViewMode::Timeline | ViewMode::Instrument)
                        && self.selected_beat_subtrack_count() == 1
                        && self.selected_beat_subtrack().is_some()
                        && !self.beat_subtrack_rename_active())
            }
            TrackAction::Duplicate => {
                self.view_mode == ViewMode::Timeline
                    && self.selected_beat_subtrack().is_some()
                    && !self.beat_subtrack_rename_active()
            }
            TrackAction::Delete => {
                self.beat_subtrack_delete_parent().is_some() && !self.beat_subtrack_rename_active()
            }
            TrackAction::Mute | TrackAction::Solo => {
                (self.view_mode == ViewMode::Instrument && self.beat_subtrack_parent().is_some())
                    || (self.view_mode == ViewMode::Timeline
                        && self.beat_subtrack_parent().is_some()
                        && self.has_selected_beat_subtracks())
                    || mixer_subtrack
            }
            _ => false,
        };
        (action != TrackAction::Bounce
            || self.bounce_request_available(daw_core::BounceMode::Tracks, check_drag))
            && (action != TrackAction::Group
                || !self
                    .session
                    .project
                    .tracks
                    .iter()
                    .any(|t| self.track_selected(t.id) && t.kind == daw_core::TrackKind::Return))
            && (action != TrackAction::Ungroup || self.selected_group().is_some())
            && (action != TrackAction::AddSubtrack || self.selected_beat_parent().is_some())
            && (action != TrackAction::AddMidi
                || self.view_mode == ViewMode::Instrument
                || self.view_mode.has_clip_lanes())
            && (action != TrackAction::Duplicate
                || self.view_mode.has_clip_lanes()
                || self.view_mode == ViewMode::Instrument
                || !self.session.project.tracks.iter().any(|track| {
                    self.track_selected(track.id) && track.kind == daw_core::TrackKind::Midi
                }))
            && input_available
            && self.selection_shortcut_environment_allowed(ctx, check_drag)
            && (!check_drag || !self.instrument_ui.has_layer_gesture())
            && (action != TrackAction::Rename
                || subtrack_action
                || self
                    .session
                    .project
                    .tracks
                    .iter()
                    .filter(|track| self.track_selected(track.id))
                    .count()
                    == 1)
            && (matches!(
                action,
                TrackAction::Add
                    | TrackAction::AddMidi
                    | TrackAction::AddBeat
                    | TrackAction::AddGroup
                    | TrackAction::AddReturn
                    | TrackAction::AddSubtrack
            ) || subtrack_action
                || self
                    .session
                    .project
                    .tracks
                    .iter()
                    .any(|track| self.track_selected(track.id)))
    }

    pub(super) fn track_action_ui<R>(
        &self,
        ui: &mut egui::Ui,
        action: TrackAction,
        show: impl FnOnce(&mut egui::Ui) -> R,
    ) -> R {
        let enabled = self.track_action_enabled(action, ui.ctx());
        let bright =
            !self.drag_feedback.active() && self.track_action_available(action, ui.ctx(), false);
        crate::drag::guarded(ui, enabled, bright, show).inner
    }

    pub fn perform_track_action(&mut self, action: TrackAction, ctx: &egui::Context) {
        // Native key equivalents call this entry directly. Keep menu buttons
        // available on press, but delay pointer-sensitive actions until release.
        if !self.track_action_enabled(action, ctx)
            || (matches!(
                action,
                TrackAction::Mute
                    | TrackAction::Solo
                    | TrackAction::Delete
                    | TrackAction::Duplicate
            ) && ctx.input(|input| input.pointer.any_down()))
        {
            return;
        }
        if action == TrackAction::Bounce {
            self.start_bounce(daw_core::BounceMode::Tracks, None, ctx);
            return;
        }
        self.ensure_history();
        if action == TrackAction::AddSubtrack {
            if let Some(parent) = self.selected_beat_parent() {
                self.add_subtrack_from_menu(parent, ctx);
            }
            return;
        }
        if action == TrackAction::Delete
            && let Some(parent) = self.beat_subtrack_delete_parent()
        {
            self.delete_selected_beat_subtracks(parent);
            return;
        }
        if self.mixer_beat_action(action) {
            return;
        }
        if matches!(self.view_mode, ViewMode::Timeline | ViewMode::Instrument)
            && matches!(action, TrackAction::Mute | TrackAction::Solo)
            && self.timeline_beat_mix_action(action)
        {
            return;
        }
        if matches!(action, TrackAction::Group | TrackAction::Ungroup) {
            self.perform_group_action(action);
            return;
        }
        if action == TrackAction::Rename {
            if matches!(self.view_mode, ViewMode::Timeline | ViewMode::Instrument)
                && let Some((_, row)) = self.selected_beat_subtrack()
            {
                self.begin_beat_rename(row.id, row.name.clone());
                return;
            }
            if let Some(track) = self
                .session
                .project
                .tracks
                .iter()
                .find(|track| self.track_selected(track.id))
            {
                self.track_name_edit = Some(TrackNameEdit {
                    track: track.id,
                    text: track.name.clone(),
                    focus: true,
                });
            }
            return;
        }
        if action == TrackAction::Delete {
            self.delete_selected_tracks();
            return;
        }
        if action == TrackAction::Duplicate {
            if self.view_mode == ViewMode::Timeline
                && let Some((parent, _)) = self.selected_beat_subtrack()
            {
                self.duplicate_beat_subtracks(parent, None);
            } else {
                self.duplicate_selected_tracks();
            }
            return;
        }
        if matches!(
            action,
            TrackAction::Add
                | TrackAction::AddMidi
                | TrackAction::AddBeat
                | TrackAction::AddGroup
                | TrackAction::AddReturn
                | TrackAction::AddSubtrack
        ) {
            let result = if action == TrackAction::AddReturn {
                self.session.project.add_return_track()
            } else if action == TrackAction::AddGroup {
                self.session.project.add_group_track()
            } else if action == TrackAction::AddBeat {
                self.session.project.add_beat_track()
            } else if action == TrackAction::AddMidi {
                self.session.project.add_midi_track()
            } else {
                self.session.project.add_track()
            };
            match result {
                Ok(id) => {
                    if self.view_mode.has_track_overview() {
                        self.select_editor_track(id);
                    } else {
                        self.select_track(id, false);
                    }
                    self.changed();
                }
                Err(error) => self.fail(error),
            }
            return;
        }
        let edits = self
            .session
            .project
            .tracks
            .iter()
            .filter(|track| self.track_selected(track.id))
            .map(|track| {
                if action == TrackAction::Mute {
                    Edit::SetTrackMuted {
                        track_id: track.id,
                        muted: !track.muted,
                    }
                } else {
                    Edit::SetTrackSoloed {
                        track_id: track.id,
                        soloed: !track.soloed,
                    }
                }
            })
            .collect();
        self.edit(Edit::Batch(edits));
    }

    pub(super) fn track_menu(&mut self, ui: &mut egui::Ui) {
        ui.set_min_width(220.0);
        for action in TrackAction::ALL {
            if action.starts_menu_group() {
                crate::menus::separator(ui);
            }
            let button = action.menu_button(ui.ctx(), action.label());
            let response = self.track_action_ui(ui, action, |ui| ui.add(button));
            if response.clicked() {
                self.perform_track_action(action, ui.ctx());
                ui.close();
            }
        }
    }

    pub(super) fn track_shortcuts(&mut self, ctx: &egui::Context) {
        let enabled = TrackAction::ALL.map(|action| self.track_action_enabled(action, ctx));
        if !enabled.iter().any(|enabled| *enabled) || ctx.input(|input| input.pointer.any_down()) {
            return;
        }
        let pressed = ctx.input_mut(|input| {
            let mut pressed = [false; TrackAction::ALL.len()];
            input.events.retain(|event| {
                if let egui::Event::Key {
                    key,
                    pressed: true,
                    repeat: false,
                    modifiers,
                    ..
                } = event
                {
                    for (index, action) in TrackAction::ALL.iter().enumerate() {
                        if enabled[index] && action.matches_shortcut(*key, *modifiers) {
                            pressed[index] = true;
                            return false;
                        }
                    }
                }
                true
            });
            pressed
        });
        for (index, action) in TrackAction::ALL.into_iter().enumerate() {
            if pressed[index] {
                self.perform_track_action(action, ctx);
            }
        }
    }

    fn delete_selected_tracks(&mut self) {
        let edits = self
            .selected_track_roots()
            .into_iter()
            .map(Edit::DeleteTrack)
            .collect();
        self.edit(Edit::Batch(edits));
        self.inputs.retain(|id, _| {
            self.session
                .project
                .tracks
                .iter()
                .any(|track| track.id == *id)
        });
    }

    fn duplicate_selected_tracks(&mut self) {
        let copies: Vec<_> = self
            .selected_track_roots()
            .into_iter()
            .map(|id| (id, Id::new_v4()))
            .collect();
        self.edit(Edit::Batch(
            copies
                .iter()
                .map(|(track_id, new_track_id)| Edit::DuplicateTrack {
                    track_id: *track_id,
                    new_track_id: *new_track_id,
                })
                .collect(),
        ));
        if copies.iter().all(|(_, id)| {
            self.session
                .project
                .tracks
                .iter()
                .any(|track| track.id == *id)
        }) {
            self.selected_tracks = copies.iter().map(|(_, id)| *id).collect();
            self.selected_track = copies.first().map(|(_, id)| *id);
        }
    }

    pub(super) fn duplicate_track_tooltip(&self) -> &'static str {
        if self.view_mode == ViewMode::Timeline && self.selected_beat_subtrack().is_some() {
            return if self.selected_beat_subtrack_count() > 1 {
                "Duplicate selected subtracks"
            } else {
                "Duplicate subtrack"
            };
        }
        if self
            .session
            .project
            .tracks
            .iter()
            .filter(|track| self.track_selected(track.id))
            .count()
            > 1
        {
            "Duplicate selected tracks"
        } else {
            "Duplicate track"
        }
    }

    pub(super) fn selected_beat_parent(&self) -> Option<Id> {
        let id = if self.view_mode.has_track_overview() {
            self.editor_track().map(|track| track.id)
        } else {
            self.track_context()
        }?;
        self.session.project.beat(id).map(|_| id)
    }

    /// Explicit beat target for row menus; the menubar uses the selected parent.
    pub(super) fn add_subtrack_from_menu(&mut self, parent: Id, ctx: &egui::Context) {
        if !self.track_action_enabled(TrackAction::AddBeat, ctx)
            || self.session.project.beat(parent).is_none()
        {
            return;
        }
        if self.view_mode.has_track_overview()
            && self.editor_track().is_none_or(|track| track.id != parent)
        {
            self.select_editor_track(parent);
        } else {
            self.select_track(parent, false);
        }
        self.reconcile_beat(parent);
        self.add_beat_subtrack(parent);
        #[cfg(test)]
        self.track_browser.show_children(parent);
    }

    pub(super) fn add_track_to_group_from_menu(
        &mut self,
        group: Id,
        action: TrackAction,
        ctx: &egui::Context,
    ) {
        if !self.track_action_enabled(action, ctx) {
            return;
        }
        let kind = match action {
            TrackAction::Add => daw_core::TrackKind::Audio,
            TrackAction::AddMidi => daw_core::TrackKind::Midi,
            TrackAction::AddBeat => daw_core::TrackKind::Beat,
            TrackAction::AddGroup => daw_core::TrackKind::Group,
            _ => return,
        };
        self.ensure_history();
        match self.session.project.add_track_in_group(group, kind) {
            Ok(id) => {
                if self.view_mode.has_track_overview() {
                    self.select_editor_track(id);
                } else {
                    self.select_track(id, false);
                }
                #[cfg(test)]
                self.track_browser.show_children(group);
                self.changed();
            }
            Err(error) => self.fail(error),
        }
    }

    pub(super) fn track_creation_menu(
        &self,
        ui: &mut egui::Ui,
        allow_returns: bool,
    ) -> Option<TrackAction> {
        for action in [
            TrackAction::Add,
            TrackAction::AddMidi,
            TrackAction::AddBeat,
            TrackAction::AddGroup,
            TrackAction::AddReturn,
        ]
        .into_iter()
        .filter(|a| allow_returns || *a != TrackAction::AddReturn)
        {
            if action.starts_menu_group() {
                menus::separator(ui);
            }
            if self
                .track_action_ui(ui, action, |ui| {
                    ui.add(menus::action_button(action.label()))
                })
                .clicked()
            {
                ui.close();
                return Some(action);
            }
        }
        None
    }

    pub(super) fn add_track_menu(&self, ui: &mut egui::Ui) -> Option<TrackAction> {
        if let Some(action) = self.track_creation_menu(ui, true) {
            return Some(action);
        }
        if self.selected_beat_parent().is_some() {
            menus::separator(ui);
            let action = TrackAction::AddSubtrack;
            if self
                .track_action_ui(ui, action, |ui| {
                    ui.add(menus::action_button(action.label()))
                })
                .clicked()
            {
                ui.close();
                return Some(action);
            }
        }
        None
    }

    pub(super) fn add_track_dropdown(&mut self, ui: &mut egui::Ui) {
        let response = self.track_action_ui(ui, TrackAction::Add, |ui| {
            icons::panel_button(
                ui,
                icons::Lucide::Plus,
                "Add track",
                true,
                theme::palette(ui.ctx()).text,
            )
        });
        let action = menus::Dropdown::show_from_button(&response, |ui| self.add_track_menu(ui))
            .and_then(|response| response.inner);
        if let Some(action) = action {
            self.perform_track_action(action, ui.ctx());
        }
    }

    pub(super) fn empty_tracks_context_menu(&mut self, ui: &mut egui::Ui, rows: &[(Id, Rect)]) {
        if !ui.is_enabled() || !self.track_action_enabled(TrackAction::Add, ui.ctx()) {
            return;
        }
        let top = rows
            .iter()
            .map(|(_, row)| row.bottom())
            .fold(ui.cursor().top(), f32::max);
        let rect = Rect::from_min_max(
            Pos2::new(ui.min_rect().left(), top),
            Pos2::new(ui.min_rect().left() + TRACK_WIDTH, ui.clip_rect().bottom()),
        )
        .intersect(ui.clip_rect());
        if !rect.is_positive() {
            return;
        }
        let response = ui.interact(rect, ui.id().with("empty-tracks"), egui::Sense::click());
        if self.view_mode == ViewMode::Timeline
            && response.clicked()
            && response
                .interact_pointer_pos()
                .is_some_and(|point| rect.contains(point))
        {
            self.clear_timeline_selection();
            ui.ctx().request_repaint();
        }
        let action = crate::menus::ContextMenu::new(&response)
            .show(|ui| self.track_creation_menu(ui, true))
            .and_then(|response| response.inner);
        if let Some(action) = action {
            self.perform_track_action(action, ui.ctx());
        }
    }

    pub(super) fn track_context_menu(
        &mut self,
        ui: &mut egui::Ui,
        track: Option<Id>,
    ) -> Option<TrackAction> {
        if let Some(id) = track
            && self
                .session
                .project
                .tracks
                .iter()
                .any(|t| t.id == id && t.kind == daw_core::TrackKind::Audio)
        {
            ui.horizontal(|ui| {
                ui.label("Input");
                self.audio_recording_input(ui, id, None);
            });
            menus::separator(ui);
        }
        if track.is_some_and(|id| {
            self.session
                .project
                .tracks
                .iter()
                .any(|track| track.id == id && track.kind == daw_core::TrackKind::Group)
        }) {
            if let Some(action) = self.track_creation_menu(ui, false) {
                return Some(action);
            }
            menus::separator(ui);
        }
        if track
            .or_else(|| self.selected_beat_parent())
            .is_some_and(|id| self.session.project.beat(id).is_some())
        {
            let action = TrackAction::AddSubtrack;
            if ui
                .add_enabled(
                    self.track_action_enabled(TrackAction::AddBeat, ui.ctx()),
                    menus::action_button(action.label()),
                )
                .clicked()
            {
                ui.close();
                return Some(action);
            }
            menus::separator(ui);
        }
        for (index, action) in [
            TrackAction::Rename,
            TrackAction::Duplicate,
            TrackAction::Bounce,
            TrackAction::Group,
            TrackAction::Ungroup,
            TrackAction::Delete,
        ]
        .into_iter()
        .enumerate()
        {
            if index > 0 && action.starts_menu_group() {
                crate::menus::separator(ui);
            }
            let button = action.menu_button(ui.ctx(), action.label());
            let response = self.track_action_ui(ui, action, |ui| ui.add(button));
            if response.clicked() {
                ui.close();
                return Some(action);
            }
        }
        None
    }
}
