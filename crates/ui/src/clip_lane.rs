use super::*;

// Shared clip-strip gestures and menu dispatch for Timeline and Editor.
impl DawUi {
    pub(super) fn compact_timeline_clip(&self, block: Rect) -> bool {
        self.view_mode == ViewMode::Timeline
            && !self.midi_editor.content_active
            && !clip_paint::has_body(block)
    }

    /// Clip pointer gestures can take over from a focused non-text control.
    /// Clip commands keep their separate keyboard focus rules.
    fn clip_pointer_editing_available(&self, ui: &egui::Ui) -> bool {
        self.view_mode != ViewMode::Instrument
            && ui.is_enabled()
            && self.edit_shortcuts_available(ui.ctx())
            && !ui.ctx().text_edit_focused()
            && !egui::Popup::is_any_open(ui.ctx())
    }

    pub(super) fn clip_lane_interaction(
        &mut self,
        ui: &mut egui::Ui,
        track_id: Id,
        clip: &Clip,
        block: Rect,
        lane: Rect,
    ) {
        let edge = ui
            .input(|i| i.pointer.press_origin().or_else(|| i.pointer.latest_pos()))
            .is_some_and(|p| {
                ClipDragMode::at(block, p, self.compact_timeline_clip(block))
                    .resize_edge()
                    .is_some()
            });
        let response = ui.interact(
            block.intersect(lane),
            egui::Id::new(clip.id),
            if edge {
                Sense::drag()
            } else {
                Sense::click_and_drag()
            },
        );
        self.clip_lane_response(ui, track_id, clip, block, lane, response);
    }

    pub(super) fn clip_lane_response(
        &mut self,
        ui: &mut egui::Ui,
        track_id: Id,
        clip: &Clip,
        block: Rect,
        lane: Rect,
        response: egui::Response,
    ) {
        if self.midi_editor.content_active
            && clip.repeat.is_some()
            && !response.context_menu_opened()
            && ui
                .input(|input| input.pointer.press_origin())
                .is_some_and(|origin| origin.x >= self.editor_original_span(lane, clip).right())
        {
            // Egui's extended hit radius must not reach an original control
            // from the first pixels of a read-only repetition.
            return;
        }
        if self.clip_fade_interaction(ui, track_id, clip, block, lane) {
            return;
        }
        response.widget_info(|| {
            egui::WidgetInfo::selected(
                egui::WidgetType::SelectableLabel,
                response.enabled(),
                self.clip_selected(clip.id),
                &clip.name,
            )
        });
        menus::ContextMenu::new(&response).show(|ui| {
            self.clip_context_menu(ui, clip.id);
            self.midi_clip_note_menu(ui, clip);
        });
        if self.lower_editor_visible() && (response.clicked() || response.drag_started()) {
            self.midi_editor.clear_note_selection();
            self.midi_editor.delete_clips = true;
        }
        let click_owner = response
            .interact_pointer_pos()
            .filter(|_| response.clicked() || response.double_clicked())
            .and_then(|pos| self.crossfade_click_owner(track_id, clip, block, pos, ui.ctx()));
        let click_clip = click_owner.as_ref().unwrap_or(clip);
        let fit_clip = response.double_clicked()
            && (!self.midi_editor.content_active
                || response
                    .interact_pointer_pos()
                    .is_some_and(|pos| pos.y < block.top() + 22.0));
        if fit_clip {
            if self.midi_editor.content_active {
                self.midi_editor.clear_note_selection();
            }
            #[cfg(test)]
            if self.view_mode.has_track_overview() {
                self.open_overview_fixture(click_clip.id, track_id, ui.ctx());
                if let Some(kind) = self.editor_track().map(|track| track.kind) {
                    self.midi_editor.use_content(kind);
                    if kind != daw_core::TrackKind::Midi {
                        self.fit_editor_clip();
                    }
                }
                ui.ctx().request_repaint();
                return;
            }
            self.open_clip_editor(click_clip.id, track_id, ui.ctx());
        } else if response.clicked() {
            self.select_clip(
                click_clip.id,
                track_id,
                ui.input(|input| input.modifiers.shift || input.modifiers.command),
            );
            if self.lower_editor_visible()
                && !self.midi_editor.content_active
                && let Some(kind) = self.editor_track().map(|track| track.kind)
                && kind != daw_core::TrackKind::Midi
            {
                self.midi_editor.use_content(kind);
                self.retain_content_view();
                self.midi_editor.content.scroll =
                    click_clip.start_frame as f64 / f64::from(self.session.project.sample_rate_hz);
            }
        }
        if self.midi_editor.content_active
            && !fit_clip
            && (response.clicked() || response.context_menu_opened())
        {
            self.retain_content_view();
        }
        let compact = self.compact_timeline_clip(block);
        if response.hovered()
            && let Some(pos) = response.hover_pos()
        {
            let modifiers = ui.input(|input| input.modifiers);
            match ClipDragMode::at(block, pos, compact)
                .with_stretch_modifier(clip_copy_modifier(modifiers))
            {
                mode if mode.resize_edge().is_some()
                    && !self.midi_editor.content_active
                    && self.editing_enabled()
                    && portion::command_selects_at_clip_edge(modifiers) =>
                {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
                }
                ClipDragMode::StretchLeft | ClipDragMode::StretchRight => {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
                    response.clone().on_hover_text("Stretch clips");
                }
                ClipDragMode::LoopLeft | ClipDragMode::LoopRight => {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
                    response.clone().on_hover_text("Loop clips");
                }
                ClipDragMode::TrimLeft | ClipDragMode::TrimRight => {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
                    response.clone().on_hover_text(
                        if self.at_trim_boundary(
                            clip,
                            ClipDragMode::at(block, pos, compact),
                            block,
                            pos,
                        ) {
                            "Move clip boundary"
                        } else {
                            "Trim clips"
                        },
                    );
                }
                ClipDragMode::Move => {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
                    response.clone().on_hover_text("Move clips or selection");
                }
                ClipDragMode::Body | ClipDragMode::Fade { .. } => {}
            }
        }
        let edge_press = midi_editor::primary_press(ui)
            .map(|(pos, _)| pos)
            .filter(|pos| {
                response.enabled()
                    && !egui::Popup::is_any_open(ui.ctx())
                    && ui.ctx().layer_id_at(*pos) == Some(response.layer_id)
                    && response.rect.contains(*pos)
                    && block
                        .intersect(lane)
                        .intersect(ui.clip_rect())
                        .contains(*pos)
                    && ClipDragMode::at(block, *pos, compact)
                        .resize_edge()
                        .is_some()
            });
        // Edges are armed on press. A title drag starts when the clip's
        // response crosses the ordinary pointer threshold.
        let drag_origin = edge_press.or_else(|| {
            response
                .interact_pointer_pos()
                .filter(|_| response.drag_started_by(egui::PointerButton::Primary))
        });
        if let Some(pos) =
            drag_origin.filter(|_| response.enabled() && self.clip_pointer_editing_available(ui))
        {
            // Capture edges on press, before egui's movement threshold. Both views
            // need the same source snapshot for their first resize preview.
            let origin = ui.input(|i| i.pointer.press_origin()).unwrap_or(pos);
            let modifiers = ui.input(|input| input.modifiers);
            let edge_mode = ClipDragMode::at(block, origin, compact);
            let on_edge = edge_mode.resize_edge().is_some();
            // Edge drags keep trim, loop, and stretch. Command-drag, and a drag
            // that starts inside a time range, belongs to that range instead.
            let range_drag = !on_edge || portion::command_selects_at_clip_edge(modifiers);
            if !self.midi_editor.content_active
                && range_drag
                && self.begin_portion_drag(
                    origin,
                    self.ruler_frame(lane, origin),
                    track_id,
                    modifiers,
                )
            {
                return;
            }
            // The Editor lane can claim the range before this clip widget.
            if self.portion_drag.is_some() {
                return;
            }
            let mode = edge_mode
                .with_stretch_modifier(ui.input(|input| clip_copy_modifier(input.modifiers)));
            // Lower audio waveform bodies retain click selection. Only their
            // headers and edges start clip gestures; note bodies have their own handlers.
            if self.midi_editor.content_active && mode == ClipDragMode::Body {
                return;
            }
            if mode == ClipDragMode::Move {
                ui.ctx().memory_mut(|memory| {
                    if let Some(focused) = memory.focused() {
                        memory.surrender_focus(focused);
                    }
                });
            }
            self.timeline_editor.sample_drop_context = if mode == ClipDragMode::Move
                && !self.midi_editor.content_active
                && self.timeline_editor_visible()
                && self.session.project.audio_asset(clip.asset_id).is_some()
            {
                self.editor_track()
                    .filter(|track| track.kind == daw_core::TrackKind::Beat)
                    .map(|track| (track.id, self.selected_clip))
            } else {
                None
            };
            if !self.clip_selected(clip.id) {
                let additive = ui.input(|input| {
                    input.modifiers.shift
                        || (input.modifiers.command && !clip_copy_modifier(input.modifiers))
                });
                if additive {
                    self.select_clip(clip.id, track_id, true);
                } else {
                    self.select_clip(clip.id, track_id, false);
                }
            }
            let clips = if matches!(
                mode,
                ClipDragMode::Move
                    | ClipDragMode::TrimLeft
                    | ClipDragMode::TrimRight
                    | ClipDragMode::LoopLeft
                    | ClipDragMode::LoopRight
                    | ClipDragMode::StretchLeft
                    | ClipDragMode::StretchRight
            ) {
                self.selected_clip_snapshots()
            } else {
                Vec::new()
            };
            self.content_clip_drag = self.midi_editor.content_active;
            self.drag = Some(Drag {
                clips,
                clip: clip.clone(),
                track: track_id,
                mode,
                origin,
                edge_mode: edge_mode.resize_edge().map(|_| edge_mode),
                linked_boundary: self.at_trim_boundary(clip, mode, block, origin),
                duplicate: mode == ClipDragMode::Move
                    && ui.input(|input| clip_copy_modifier(input.modifiers)),
            });
            self.selected_clip = Some(clip.id);
            if self.content_clip_drag {
                self.retain_content_view();
            }
        }
    }
}
