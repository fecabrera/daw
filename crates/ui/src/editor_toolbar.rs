//! Shared full-width control row for the Timeline editors.
use super::*;
use daw_core::TrackKind;

pub(super) const HEIGHT: f32 = 36.0;
const INSET: f32 = 8.0;
const SPACING: f32 = 10.0;

impl DawUi {
    pub(super) fn editor_toolbar(
        &mut self,
        ui: &mut egui::Ui,
        bounds: Rect,
        track: &daw_core::Track,
    ) -> Rect {
        let row = Rect::from_min_size(
            bounds.min,
            Vec2::new(bounds.width(), HEIGHT.min(bounds.height())),
        );
        let mut toolbar = ui.new_child(
            egui::UiBuilder::new()
                .id_salt("editor-toolbar")
                .max_rect(row),
        );
        toolbar.set_clip_rect(row.intersect(ui.clip_rect()));
        self.editor_toolbar_controls(&mut toolbar, track, false);
        row
    }

    pub(super) fn editor_toolbar_controls(
        &mut self,
        ui: &mut egui::Ui,
        track: &daw_core::Track,
        overview: bool,
    ) {
        let height = if overview { toolbars::HEIGHT } else { HEIGHT };
        let row = Rect::from_min_size(ui.max_rect().min, Vec2::new(ui.available_width(), height));
        let palette = theme::palette(ui.ctx());
        let painter = ui.painter_at(row);
        painter.rect_filled(
            row,
            0.0,
            if overview {
                palette.panel
            } else {
                palette.background
            },
        );
        painter.hline(
            row.x_range(),
            row.bottom() - 0.5,
            Stroke::new(1.0, palette.border),
        );

        let selected = self.beat_editor_clip_id();
        let clip = track.clips.iter().find(|clip| Some(clip.id) == selected);
        let midi = track.kind == TrackKind::Midi;
        let audio = track.kind == TrackKind::Audio;
        let beat = track.kind == TrackKind::Beat;
        if !audio {
            self.editor_transients.cancel();
        }
        #[cfg(test)]
        {
            self.midi_editor.pitch_zoom_bounds = Rect::NOTHING;
        }

        let bounds = row.shrink2(Vec2::new(INSET, 0.0));
        let mut right = ui.new_child(
            egui::UiBuilder::new()
                .id_salt("fit-and-zoom")
                .max_rect(bounds)
                .layout(egui::Layout::right_to_left(egui::Align::Center)),
        );
        right.spacing_mut().item_spacing.x = SPACING;
        right.set_clip_rect(bounds.intersect(ui.clip_rect()));
        let rail_width = if overview || row.width() < 850.0 {
            46.0
        } else {
            64.0
        };
        let can_edit = self.editing_enabled() && !self.midi_editor.dragging();
        let bright = self.edit_environment_available() && !self.drag_feedback.active();
        let has_time = midi || clip.is_some() || (audio && !track.clips.is_empty());
        let right_edge = if beat && clip.is_none() && !overview {
            bounds.right()
        } else {
            self.editor_fit_and_zoom(
                &mut right,
                (can_edit, bright, has_time),
                track.kind,
                clip.is_some(),
                rail_width,
            )
        };
        let left_bounds = Rect::from_min_max(
            bounds.min,
            Pos2::new((right_edge - SPACING).max(bounds.left()), bounds.bottom()),
        );
        let mut left = ui.new_child(
            egui::UiBuilder::new()
                .id_salt("edit-actions")
                .max_rect(left_bounds)
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
        );
        left.set_clip_rect(left_bounds.intersect(ui.clip_rect()));
        left.spacing_mut().item_spacing.x = SPACING;
        left.spacing_mut().interact_size.y = toolbars::CONTROL_HEIGHT;
        left.style_mut().override_text_style = Some(egui::TextStyle::Small);
        if midi {
            drag::guarded(&mut left, can_edit, bright, |ui| {
                self.midi_mode_buttons(ui);
                self.midi_delete_button(ui);
            });
            transport_controls::readout_separator(&mut left);
            self.midi_note_actions_dropdown(&mut left, track.id);
            self.editor_audition_button(&mut left, "Audition notes", can_edit, bright);
        } else if beat {
            if clip.is_some() || overview {
                drag::guarded(&mut left, can_edit, bright, |ui| {
                    self.beat_step_mode_buttons(ui)
                });
                self.beat_pattern_options(&mut left, track);
                transport_controls::readout_separator(&mut left);
            }
            self.editor_clip_edit_menu(&mut left, track.id, clip.map(|clip| clip.id), false);
            if clip.is_some() || overview {
                self.editor_audition_button(&mut left, "Audition added hits", can_edit, bright);
            }
        } else if audio {
            let compact = left_bounds.width() < 480.0;
            self.editor_clip_edit_menu(&mut left, track.id, clip.map(|clip| clip.id), compact);
            transport_controls::readout_separator(&mut left);
            let details_enabled = self.edit_shortcuts_available(left.ctx())
                && !left.ctx().text_edit_focused()
                && self.track_name_edit.is_none();
            let details_bright = self.edit_shortcuts_bright(left.ctx())
                && !left.ctx().text_edit_focused()
                && self.track_name_edit.is_none();
            if let Some(message) =
                self.editor_transients
                    .toolbar(&mut left, details_enabled, details_bright)
            {
                self.diagnostic_details =
                    Some(crate::diagnostic_details::Report::Transients(message));
            }
            if !compact {
                transport_controls::readout_separator(&mut left);
                self.editor_audio_actions(&mut left, clip.map(|clip| clip.id), false);
            }
        }
    }

    fn editor_fit_and_zoom(
        &mut self,
        ui: &mut egui::Ui,
        (enabled, bright, has_time): (bool, bool, bool),
        kind: TrackKind,
        has_clip: bool,
        rail_width: f32,
    ) -> f32 {
        let vertical = matches!(kind, TrackKind::Midi | TrackKind::Audio);
        let axis_width = rail_width + 20.0;
        let width = if vertical {
            2.0 * axis_width + 25.0
        } else {
            axis_width + 16.0
        };
        let zoom_bounds = Rect::from_center_size(
            Pos2::new(
                ui.max_rect().right() - width * 0.5,
                ui.max_rect().center().y,
            ),
            Vec2::new(width, 24.0),
        );
        ui.painter()
            .rect_filled(zoom_bounds, 12.0, theme::palette(ui.ctx()).input);
        // Register the sliders right to left to pin the group to the window edge.
        let mut sliders = ui.new_child(
            egui::UiBuilder::new()
                .id_salt("sliders")
                .max_rect(zoom_bounds.shrink2(Vec2::new(8.0, 0.0)))
                .layout(egui::Layout::right_to_left(egui::Align::Center)),
        );
        sliders.set_clip_rect(ui.clip_rect().intersect(zoom_bounds));
        sliders.spacing_mut().item_spacing.x = 4.0;
        let content = &mut self.midi_editor.content;
        let mut zoom = content.zoom;
        let response = drag::guarded(
            &mut sliders,
            enabled && has_time,
            bright && has_time,
            |ui| {
                toolbars::editor_zoom(
                    ui,
                    &mut zoom,
                    content.minimum_zoom..=content.maximum_zoom,
                    rail_width,
                    false,
                    "Horizontal zoom",
                )
            },
        )
        .inner;
        if response.changed() {
            content.zoom = zoom;
            content.fitted = false;
        }
        #[cfg(test)]
        {
            content.zoom_bounds = response.rect;
        }
        if vertical {
            transport_controls::readout_separator(&mut sliders);
            let (value, range, label) = if kind == TrackKind::Midi {
                (&mut self.midi_editor.pitch_zoom, 0.5..=2.0, "Note height")
            } else {
                (
                    &mut self.midi_editor.waveform_zoom,
                    1.0..=8.0,
                    "Waveform height",
                )
            };
            let response = drag::guarded(&mut sliders, enabled, bright, |ui| {
                toolbars::editor_zoom(ui, value, range, rail_width, true, label)
            })
            .inner;
            #[cfg(test)]
            if kind == TrackKind::Midi {
                self.midi_editor.pitch_zoom_bounds = response.rect;
            }
            let _ = response;
        }
        ui.advance_cursor_after_rect(zoom_bounds);
        transport_controls::readout_separator(ui);
        let fit = drag::guarded(
            ui,
            enabled && has_clip,
            bright && has_clip,
            icons::fit_clip_button,
        )
        .inner;
        #[cfg(test)]
        {
            content.fit_bounds = fit.rect;
        }
        if fit.clicked() {
            content.fitted = true;
            content.zoom = content.fit_zoom;
            content.scroll = content.start;
        }
        fit.rect.left()
    }

    fn editor_audition_button(
        &mut self,
        ui: &mut egui::Ui,
        label: &str,
        enabled: bool,
        bright: bool,
    ) {
        let response = drag::guarded(ui, enabled, bright, |ui| {
            icons::toggle_button(
                ui,
                icons::Lucide::Headphones,
                label,
                true,
                self.midi_editor.audition_enabled,
            )
        })
        .inner;
        #[cfg(test)]
        {
            self.midi_editor.audition_bounds = response.rect;
        }
        if response.clicked() {
            self.midi_editor.audition_enabled = !self.midi_editor.audition_enabled;
            if !self.midi_editor.audition_enabled {
                self.chords.audition.cancel();
                if let Some(output) = &self.output {
                    output.stop_audition();
                }
            }
        }
    }
}

pub(super) fn mode_buttons(
    ui: &mut egui::Ui,
    labels: [&str; 2],
    selected: usize,
) -> [egui::Response; 2] {
    let (accent, text) = theme::accent_button_colors(ui.ctx());
    let group = rows::input_group_with_height(ui, icons::TOOLBAR_BUTTON_SIZE, |ui| {
        ui.visuals_mut().selection.bg_fill = accent;
        ui.visuals_mut().selection.stroke.color = text;
        [0, 1].map(|index| {
            ui.scope(|ui| {
                rows::input_group_corners(ui, index == 0, index == 1);
                ui.add(
                    egui::Button::new(labels[index])
                        .selected(index == selected)
                        .wrap_mode(egui::TextWrapMode::Extend)
                        .min_size(Vec2::new(45.0, icons::TOOLBAR_BUTTON_SIZE)),
                )
            })
            .inner
        })
    });
    let [first, second] = group.inner;
    rows::group_separator(ui, group.response.rect, second.rect.left());
    [first, second]
}
