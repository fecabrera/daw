use super::*;
use crate::panels::HEADER_HEIGHT;

mod beat;
mod drag_tracks;
mod effects;
mod strip;
use effects::effects_stack_height;

pub(super) const STRIP_WIDTH: f32 = 120.0;
pub(super) const GROUP_GUTTER_HEIGHT: f32 = HEADER_HEIGHT / 4.0;
const STRIP_BORDER: f32 = 1.0;
const OUT_PADDING: f32 = 8.0;
const STRIP_PADDING: Vec2 = Vec2::new(4.0, OUT_PADDING + STRIP_BORDER);
const CONTROL_SPACING: f32 = 6.0;
pub(super) const OUT_CONTROL_SPACING: f32 = 8.0;
const METER_COLUMN_SPACING: f32 = 1.0;
const FIXED_CONTROL_HEIGHT: f32 = HEADER_HEIGHT
    + knobs::PAN_VISIBLE_HEIGHT
    + 5.0 * toolbars::CONTROL_HEIGHT
    + 7.0 * OUT_CONTROL_SPACING;
const MIN_FADER_HEIGHT: f32 = 24.0;
const DEFAULT_FADER_HEIGHT: f32 = daw_theme::DEFAULT_MIXER_FADER_HEIGHT as f32;
const DEFAULT_FADER_SNAP_DISTANCE: f32 = 6.0;
const MAX_FADER_HEIGHT: f32 = 480.0;
pub(super) const MIN_HEIGHT: f32 = 2.0 * STRIP_PADDING.y + FIXED_CONTROL_HEIGHT + MIN_FADER_HEIGHT;

fn routing_row(ui: &mut egui::Ui, width: f32, sense: Sense) -> egui::Response {
    ui.scope(|ui| {
        if !sense.interactive() {
            let widgets = &mut ui.visuals_mut().widgets;
            widgets.noninteractive = widgets.inactive;
        }
        ui.add_sized(
            [width, toolbars::CONTROL_HEIGHT],
            egui::Button::new("").corner_radius(5).sense(sense),
        )
    })
    .inner
}

pub(super) fn input_menu(
    ui: &mut egui::Ui,
    id: impl egui::AsIdSalt,
    label: &str,
    width: f32,
    items: impl FnOnce(&mut egui::Ui),
) {
    ui.push_id(id, |ui| {
        let button = routing_row(ui, width, Sense::click()).on_hover_text(label);
        button.widget_info(|| {
            egui::WidgetInfo::labeled(egui::WidgetType::ComboBox, button.enabled(), label)
        });
        if ui.is_rect_visible(button.rect) {
            let ink = ui.style().interact(&button).text_color();
            let icon = Rect::from_center_size(
                Pos2::new(button.rect.right() - 13.0, button.rect.center().y),
                Vec2::new(8.0, 5.0),
            );
            let galley = egui::WidgetText::from(egui::RichText::new(label).small()).into_galley(
                ui,
                Some(egui::TextWrapMode::Truncate),
                (button.rect.width() - 40.0).max(1.0),
                egui::TextStyle::Small,
            );
            ui.painter()
                .galley(button.rect.center() - galley.size() * 0.5, galley, ink);
            ui.painter().add(egui::Shape::convex_polygon(
                vec![icon.left_top(), icon.right_top(), icon.center_bottom()],
                ink,
                Stroke::NONE,
            ));
        }
        let max_height = ui.spacing().combo_height;
        menus::Dropdown::show_from_button(&button, |ui| {
            egui::ScrollArea::vertical()
                .max_height(max_height)
                .show(ui, items);
        });
    });
}

const MIXER_SEND_HEIGHT_TAG: &str = "mixer-send-height";
const MIXER_HEADER_INSET_TAG: &str = "mixer-header-inset";

fn bounded_send_height(room: f32, effects: f32, sends: f32) -> f32 {
    let minimum = send_controls_height(0) + 2.0 * OUT_CONTROL_SPACING + STRIP_BORDER * 0.5;
    let effects_minimum = effects_stack_height(0);
    let extra = (room - minimum - effects_minimum).max(0.0);
    // Let the other stack use all the space a short stack leaves available.
    let send_extra = (extra * 0.5).max(extra - (effects - effects_minimum));
    sends.min(minimum + send_extra)
}

fn scroll_stack(ui: &mut egui::Ui, content: impl FnOnce(&mut egui::Ui)) {
    let height = ui.available_height();
    let width = ui.available_width();
    egui::ScrollArea::vertical()
        .max_height(height)
        .min_scrolled_height(0.0)
        .auto_shrink([false, false])
        .scroll_source(egui::scroll_area::ScrollSource {
            drag: egui::scroll_area::DragScroll::Never,
            ..Default::default()
        })
        .show(ui, |ui| {
            ui.set_min_width(width);
            content(ui);
        });
}

fn send_controls_height(count: usize) -> f32 {
    count as f32 * (knobs::HEADER_SIZE + CONTROL_SPACING)
        + if count > 0 {
            OUT_CONTROL_SPACING - CONTROL_SPACING
        } else {
            0.0
        }
        + toolbars::CONTROL_HEIGHT
}

pub(super) fn add_rack_button(ui: &mut egui::Ui, label: &str) -> egui::Response {
    ui.scope(|ui| {
        rows::panel_button_style(ui);
        let width = (ui.available_width() - 2.0 * f32::from(menus::ITEM_PADDING)).max(0.0);
        ui.add_sized(
            [width, toolbars::CONTROL_HEIGHT],
            egui::Button::new(label)
                .stroke(Stroke::NONE)
                .corner_radius(5),
        )
    })
    .inner
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ViewMode {
    #[default]
    Timeline,
    Instrument,
    // Older interaction tests use the track overview as a fixture.
    #[cfg(test)]
    Edit,
    Mixer,
}

impl ViewMode {
    pub const ALL: [Self; 3] = [Self::Timeline, Self::Instrument, Self::Mixer];

    pub fn shortcut(self) -> egui::KeyboardShortcut {
        egui::KeyboardShortcut::new(
            egui::Modifiers::COMMAND,
            match self {
                Self::Timeline => egui::Key::Num1,
                Self::Instrument => egui::Key::Num2,
                Self::Mixer => egui::Key::Num3,
                #[cfg(test)]
                Self::Edit => unreachable!("The overview fixture has no view shortcut"),
            },
        )
    }

    pub(super) fn has_effects(self) -> bool {
        true
    }

    pub(super) fn has_track_overview(self) -> bool {
        #[cfg(test)]
        if self == Self::Edit {
            return true;
        }
        false
    }

    pub(super) fn has_clip_lanes(self) -> bool {
        self == Self::Timeline || self.has_track_overview()
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Timeline => "Timeline",
            Self::Mixer => "Mixer",
            Self::Instrument => "Instrument",
            #[cfg(test)]
            Self::Edit => "Editor",
        }
    }
}

pub(super) fn header_text(ctx: &egui::Context) -> egui::Color32 {
    if theme::style_base(ctx) == theme::StyleBase::Light {
        theme::palette(ctx).text
    } else {
        egui::Color32::WHITE
    }
}

impl DawUi {
    pub(super) fn view_shortcuts(&mut self, ctx: &egui::Context) {
        if self.native_menu
            || !self.view_switch_enabled()
            || ctx.input(|input| !input.focused || input.pointer.any_down())
        {
            return;
        }
        let mode = ctx.input_mut(|input| {
            let mut selected = None;
            input.events.retain(|event| {
                if let egui::Event::Key {
                    key,
                    pressed: true,
                    repeat: false,
                    modifiers,
                    ..
                } = event
                    && let Some(mode) = ViewMode::ALL.into_iter().find(|mode| {
                        let shortcut = mode.shortcut();
                        *key == shortcut.logical_key && modifiers.matches_exact(shortcut.modifiers)
                    })
                {
                    selected = Some(mode);
                    return false;
                }
                true
            });
            selected
        });
        if let Some(mode) = mode {
            self.set_view_mode(mode, ctx);
        }
    }

    pub fn view_mode(&self) -> ViewMode {
        self.view_mode
    }

    pub fn view_switch_enabled(&self) -> bool {
        self.view_switch_available(true)
    }

    fn view_switch_available(&self, check_drag: bool) -> bool {
        self.settings_available(check_drag)
            && (!check_drag
                || (!self.timeline_editor.resizing()
                    && !self.midi_editor.dragging()
                    && self.portion_drag.is_none()
                    && self.time_drag.is_none()
                    && self.musical_drag.is_none()
                    && self.selection_drag.iter().all(Option::is_none)))
    }

    pub fn set_view_mode(&mut self, mode: ViewMode, ctx: &egui::Context) {
        if !self.view_switch_enabled() || self.view_mode == mode {
            return;
        }
        #[cfg(test)]
        self.cancel_browser_interactions();
        self.cancel_beat_reorder(None);
        self.view_mode = mode;
        if matches!(mode, ViewMode::Timeline | ViewMode::Instrument) {
            self.track_scroll_restore = Some(self.track_scroll_offset);
        }
        self.playhead_follow = Default::default();
        if mode.has_track_overview() || self.timeline_editor_visible() {
            self.midi_editor.delete_clips = true;
        }
        if mode != ViewMode::Timeline {
            self.clip_settings_visible = false;
        }
        self.clear_clip_settings_edits();
        self.effects_catalog.clear();
        self.instrument_catalog.clear();
        self.chords.catalog.clear();
        self.sources_catalog.clear();
        self.selected_effects.clear();
        self.midi_editor.cancel();
        self.instrument_ui.cancel();
        self.track_name_edit = None;
        self.tempo_edit = None;
        self.time_signature_control = Default::default();
        self.inputs.clear();
        self.master_gain_input = faders::format_gain(self.session.project.master.gain_db);
        if let Some(id) = ctx.memory(|memory| memory.focused()) {
            ctx.memory_mut(|memory| memory.surrender_focus(id));
        }
        ctx.request_repaint();
    }

    pub(super) fn view_menu(&mut self, ui: &mut egui::Ui) {
        let enabled = self.view_switch_enabled();
        let bright = !self.drag_feedback.active() && self.view_switch_available(false);
        for mode in ViewMode::ALL {
            if drag::guarded(ui, enabled, bright, |ui| {
                crate::menus::checked_button(
                    ui,
                    self.view_mode == mode,
                    mode.label(),
                    toolbars::menu_shortcut_text(ui.ctx(), &mode.shortcut()),
                )
            })
            .inner
            .clicked()
            {
                self.set_view_mode(mode, ui.ctx());
                ui.close();
            }
        }
        menus::separator(ui);
        for panel in ViewPanel::ALL {
            #[cfg(test)]
            if panel == ViewPanel::Tracks && !self.compact_tracks_available() {
                continue;
            }
            let selected = self.view_panel_selected(panel);
            let enabled = self.view_panel_enabled(panel, ui.ctx());
            let bright = self.view_panel_bright(panel, ui.ctx());
            if drag::guarded(ui, enabled, bright, |ui| {
                menus::checked_button(ui, selected, panel.label(), "")
            })
            .inner
            .clicked()
            {
                self.toggle_view_panel(panel, ui.ctx());
                ui.close();
            }
        }
        menus::separator(ui);
        self.arrangement_view_menu(ui);
        let fullscreen = ui.input(|input| input.viewport().fullscreen.unwrap_or(false));
        if drag::guarded(ui, enabled, bright, |ui| {
            ui.button(if fullscreen {
                "Exit Full Screen"
            } else {
                "Enter Full Screen"
            })
        })
        .inner
        .clicked()
        {
            ui.ctx()
                .send_viewport_cmd(egui::ViewportCommand::Fullscreen(!fullscreen));
            ui.close();
        }
    }

    pub(super) fn view_controls(&mut self, ui: &mut egui::Ui) {
        let enabled = self.view_switch_enabled();
        let bright = !self.drag_feedback.active() && self.view_switch_available(false);
        let active = self.view_mode;
        let buttons = drag::guarded(ui, enabled, bright, |ui| {
            let palette = theme::palette(ui.ctx());
            let corners = icons::TOGGLE_CORNER_RADIUS;
            let group = egui::Frame::new()
                .fill(palette.button_background)
                .corner_radius(corners)
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.x = rows::GROUP_DIVIDER_WIDTH;
                    ViewMode::ALL.map(|view| {
                        let label = view.label();
                        let tooltip = toolbars::action_tooltip_text(
                            ui.ctx(),
                            &format!("Show {label}"),
                            Some(view.shortcut()),
                        );
                        let mut surface = transport_controls::standard_surface(ui);
                        surface.idle.0 = egui::Color32::TRANSPARENT;
                        let icon = match view {
                            ViewMode::Timeline => {
                                surface.corners = egui::CornerRadius {
                                    nw: corners.nw,
                                    sw: corners.sw,
                                    ..egui::CornerRadius::ZERO
                                };
                                icons::Lucide::ChartGantt
                            }
                            ViewMode::Instrument => {
                                surface.corners = egui::CornerRadius::ZERO;
                                icons::Lucide::KeyboardMusic
                            }
                            ViewMode::Mixer => {
                                surface.corners = egui::CornerRadius {
                                    ne: corners.ne,
                                    se: corners.se,
                                    ..egui::CornerRadius::ZERO
                                };
                                icons::Lucide::SlidersVertical
                            }
                            #[cfg(test)]
                            ViewMode::Edit => {
                                unreachable!("The overview fixture has no view button")
                            }
                        };
                        icons::toggle_with_surface_tooltip(
                            ui,
                            icon,
                            label,
                            tooltip,
                            active == view,
                            transport_controls::BUTTON_SIZE,
                            (palette.border, palette.text),
                            surface,
                        )
                    })
                });
            for button in &group.inner[1..] {
                rows::group_separator(ui, group.response.rect, button.rect.left());
            }
            group.inner
        })
        .inner;

        #[cfg(test)]
        {
            self.view_button_bounds = buttons.each_ref().map(|button| button.rect);
        }
        if ui.input(|i| {
            i.pointer
                .latest_pos()
                .is_some_and(|p| buttons[1].rect.contains(p))
        }) {
            self.sampler_drag_navigation(ui.ctx());
        }
        if let Some(index) = buttons.iter().position(egui::Response::clicked) {
            self.set_view_mode(ViewMode::ALL[index], ui.ctx());
        }
    }

    pub(super) fn mixer_send_height(&self) -> f32 {
        let count = self
            .session
            .project
            .visible_tracks()
            .into_iter()
            .map(|i| self.session.project.tracks[i].sends.len())
            .max()
            .unwrap_or(0);
        send_controls_height(count) + 2.0 * OUT_CONTROL_SPACING + STRIP_BORDER * 0.5
    }

    pub(super) fn mixer(&mut self, ui: &mut egui::Ui) {
        let content = ui.max_rect();
        let mut body = ui.new_child(
            egui::UiBuilder::new()
                .id_salt("mixer-content-workspace")
                .max_rect(content),
        );
        body.set_clip_rect(content.intersect(ui.clip_rect()));
        self.mixer_scroll_content(&mut body);
    }

    pub(super) fn mixer_gutter_height(&self) -> f32 {
        self.session
            .project
            .visible_tracks()
            .into_iter()
            .map(|i| {
                self.session
                    .project
                    .track_depth(self.session.project.tracks[i].id)
                    .saturating_add(usize::from({
                        let track = &self.session.project.tracks[i];
                        self.view_mode == ViewMode::Mixer
                            && !track.group_collapsed
                            && track.beat.as_ref().is_some_and(|b| !b.subtracks.is_empty())
                    }))
                    .min(3)
            })
            .max()
            .unwrap_or(0) as f32
            * GROUP_GUTTER_HEIGHT
    }

    fn mixer_scroll_content(&mut self, ui: &mut egui::Ui) {
        let gutter = self.mixer_gutter_height();
        let fixed = self.mixer_fixed_height(ui, gutter);
        let effects = self.mixer_effects_height();
        let send_height = bounded_send_height(
            ui.available_height() - fixed,
            effects,
            self.mixer_send_height(),
        );
        let height = (fixed + send_height + effects_stack_height(0)).max(ui.available_height());
        egui::ScrollArea::vertical()
            .id_salt("mixer_vertical")
            .auto_shrink([false, false])
            .stick_to_bottom(self.settings.mixer_fader_height_points.is_some())
            .show(ui, |ui| {
                let (rect, _) =
                    ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::hover());
                let mut body = ui.new_child(
                    egui::UiBuilder::new()
                        .id_salt("mixer_body")
                        .max_rect(rect)
                        .ui_stack_info(
                            egui::UiStackInfo::default()
                                .with_tag_value(MIXER_SEND_HEIGHT_TAG, send_height)
                                .with_tag_value(MIXER_HEADER_INSET_TAG, gutter),
                        ),
                );
                body.set_clip_rect(rect.intersect(ui.clip_rect()));
                self.mixer_content(&mut body, gutter);
            });
    }

    pub(super) fn mixer_height(&self, ui: &mut egui::Ui) -> f32 {
        (self.mixer_fixed_height(ui, self.mixer_gutter_height())
            + self.mixer_send_height()
            + self.mixer_effects_height())
        .max(ui.available_height())
    }

    fn mixer_fixed_height(&self, ui: &mut egui::Ui, gutter: f32) -> f32 {
        let output = Self::mixer_output_controls_height(
            self.fader_height_for_strip(),
            numeric_field_height(ui),
        );
        let routing = HEADER_HEIGHT + 2.0 * toolbars::CONTROL_HEIGHT + 3.0 * OUT_CONTROL_SPACING;
        routing + output + OUT_CONTROL_SPACING + STRIP_BORDER * 0.5 + STRIP_PADDING.y + gutter
    }

    fn fader_height_for_strip(&self) -> f32 {
        self.settings
            .mixer_fader_height_points
            .map_or(DEFAULT_FADER_HEIGHT, f32::from)
            .clamp(MIN_FADER_HEIGHT, MAX_FADER_HEIGHT)
    }

    fn mixer_output_controls_height(fader: f32, numeric: f32) -> f32 {
        knobs::PAN_VISIBLE_HEIGHT
            + 2.0 * numeric
            + toolbars::CONTROL_HEIGHT
            + fader
            + 4.0 * OUT_CONTROL_SPACING
    }

    pub(super) fn mixer_resize_rect(&self, ui: &mut egui::Ui, bounds: Rect) -> Rect {
        let controls_height = Self::mixer_output_controls_height(
            self.fader_height_for_strip(),
            numeric_field_height(ui),
        );
        let y = bounds.bottom()
            - STRIP_PADDING.y
            - controls_height
            - OUT_CONTROL_SPACING
            - STRIP_BORDER * 0.5;
        Rect::from_center_size(
            Pos2::new(bounds.center().x, y),
            Vec2::new(bounds.width(), 8.0),
        )
    }

    pub(super) fn mixer_resize_handle(&mut self, ui: &mut egui::Ui, handle: Rect) {
        #[cfg(test)]
        {
            self.mixer_resize_bounds = handle;
        }
        let response = ui
            .interact(handle, ui.id().with("mixer-output-height"), Sense::drag())
            .on_hover_and_drag_cursor(egui::CursorIcon::ResizeVertical)
            .on_hover_text("Resize mixer controls");
        let drag_start = response.id.with("start-height");
        if response.drag_started_by(egui::PointerButton::Primary) {
            ui.data_mut(|data| data.insert_temp(drag_start, self.fader_height_for_strip()));
        }
        if response.dragged_by(egui::PointerButton::Primary)
            && let Some(delta) = response.total_drag_delta()
            && let Some(start) = ui.data(|data| data.get_temp::<f32>(drag_start))
        {
            let dragged = start - delta.y;
            let height = if (dragged - DEFAULT_FADER_HEIGHT).abs() <= DEFAULT_FADER_SNAP_DISTANCE {
                DEFAULT_FADER_HEIGHT
            } else {
                dragged.clamp(MIN_FADER_HEIGHT, MAX_FADER_HEIGHT)
            };
            self.settings.mixer_fader_height_points = Some(height.round() as u16);
            ui.ctx().request_repaint();
        }
    }

    fn mixer_content(&mut self, ui: &mut egui::Ui, gutter: f32) {
        // Hidden timeline geometry must never remain a destination for a file drop.
        self.timeline_bounds = Rect::NOTHING;
        self.lane_bounds.clear();
        self.file_drop_target = None;
        #[cfg(test)]
        {
            self.mixer_bounds.clear();
            self.mixer_faders.clear();
        }
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        let bounds = ui.max_rect();
        let resize = self.mixer_resize_rect(ui, bounds);
        let master_left = if self.mixer_master_visible {
            (bounds.right() - STRIP_WIDTH).max(bounds.left())
        } else {
            bounds.right()
        };
        #[cfg(test)]
        {
            self.master_bounds = Rect::NOTHING;
        }
        if self.mixer_master_visible {
            let master_rect = Rect::from_min_max(Pos2::new(master_left, bounds.top()), bounds.max);
            #[cfg(test)]
            {
                self.master_bounds = master_rect;
            }
            let mut master_ui = ui.new_child(
                egui::UiBuilder::new()
                    .id_salt("mixer_master")
                    .max_rect(master_rect),
            );
            master_ui.set_clip_rect(master_rect.intersect(ui.clip_rect()));
            let _ = self.mixer_strip(
                &mut master_ui,
                master_rect,
                None,
                master_left > bounds.left(),
            );
            if !ui.rect_contains_pointer(resize) {
                self.master_selection(&master_ui, master_rect);
            }
        }

        let return_count = self
            .session
            .project
            .tracks
            .iter()
            .filter(|t| self.mixer_returns_visible && t.kind == daw_core::TrackKind::Return)
            .count();
        let available_width = (master_left - bounds.left()).max(0.0);
        let source_width = if self
            .session
            .project
            .tracks
            .iter()
            .any(|track| track.kind != daw_core::TrackKind::Return)
        {
            STRIP_WIDTH.min(available_width)
        } else {
            0.0
        };
        // Fit every Return at its standard width before enabling bank overflow.
        // Keep one source strip usable and leave Master outside both scroll areas.
        let bank_width =
            (return_count as f32 * STRIP_WIDTH).min((available_width - source_width).max(0.0));
        let return_rect = Rect::from_min_max(
            Pos2::new(master_left - bank_width, bounds.top()),
            Pos2::new(master_left, bounds.bottom()),
        );
        self.return_mixer_bank(ui, return_rect);
        let tracks_rect =
            Rect::from_min_max(bounds.min, Pos2::new(return_rect.left(), bounds.bottom()));
        let mut tracks_ui = ui.new_child(
            egui::UiBuilder::new()
                .id_salt("mixer_tracks")
                .max_rect(tracks_rect),
        );
        tracks_ui.set_clip_rect(tracks_rect.intersect(ui.clip_rect()));
        let tracks: Vec<_> = self
            .session
            .project
            .visible_tracks()
            .into_iter()
            .filter(|&i| self.session.project.tracks[i].kind != daw_core::TrackKind::Return)
            .map(|i| self.session.project.tracks[i].clone())
            .collect();
        let mut action = None;
        let mut outlines = Vec::new();
        egui::ScrollArea::horizontal()
            .id_salt("mixer_scroll")
            .auto_shrink([false, false])
            .show(&mut tracks_ui, |ui| {
                ui.horizontal_top(|ui| {
                    let height = ui.available_height();
                    for track in tracks {
                        ui.push_id(track.id, |ui| {
                            let (rect, response) = ui.allocate_exact_size(
                                Vec2::new(STRIP_WIDTH, height),
                                Sense::click(),
                            );
                            let mut strip_ui = ui
                                .new_child(egui::UiBuilder::new().max_rect(rect).id_salt("strip"));
                            let header = Self::mixer_track_header(rect, gutter);
                            let header_drag = ui.interact(
                                header,
                                ui.id().with("track-drag"),
                                Sense::click_and_drag(),
                            );
                            if self.track_name_edit.is_none() {
                                self.start_track_drag(ui, &header_drag, track.id);
                            }
                            let rack_bounds = self.mixer_strip(
                                &mut strip_ui,
                                rect,
                                Some(&track),
                                rect.left() > tracks_rect.left(),
                            );
                            if self.track_name_edit.is_none() && self.editing_enabled() {
                                self.focus_track_panel(ui, &response, false);
                                self.focus_track_panel(ui, &header_drag, false);
                            }
                            #[cfg(test)]
                            self.mixer_bounds.insert(track.id, rect);
                            // Select the whole panel without taking input from its controls.
                            if ui.is_enabled()
                                && (self.editing_enabled() || self.midi.busy())
                                && ui.rect_contains_pointer(rect)
                                && !ui.rect_contains_pointer(resize)
                                && ui.input(|input| input.focused && input.pointer.any_pressed())
                            {
                                if ui.input(|i| i.pointer.secondary_pressed()) {
                                    if !self.track_selected(track.id) {
                                        self.switch_track(track.id, false);
                                    }
                                    if track.kind == daw_core::TrackKind::Beat {
                                        self.navigate_beat_owner(track.id, None, false);
                                    }
                                } else if ui.input(|i| i.pointer.primary_pressed()) {
                                    let toggle =
                                        ui.input(|i| i.modifiers.shift || i.modifiers.command);
                                    if toggle
                                        || !self.track_selected(track.id)
                                        || !ui.rect_contains_pointer(header)
                                    {
                                        self.switch_track(track.id, toggle);
                                        if track.kind == daw_core::TrackKind::Beat {
                                            self.navigate_beat_owner(track.id, None, false);
                                        }
                                    }
                                }
                            }
                            if self.track_drag.is_none()
                                && self.track_name_edit.is_none()
                                && ui.is_enabled()
                                && self.editing_enabled()
                                && ui.rect_contains_pointer(header)
                                && ui.input(|i| {
                                    i.focused
                                        && i.pointer.primary_clicked()
                                        && !i.modifiers.shift
                                        && !i.modifiers.command
                                })
                            {
                                self.select_track_header(track.id, false);
                                if track.kind == daw_core::TrackKind::Beat {
                                    self.navigate_beat_owner(track.id, None, false);
                                }
                            }
                            let send_hover = !track.sends.is_empty()
                                && rack_bounds.is_some_and(|r| ui.rect_contains_pointer(r));
                            let context_click = !send_hover
                                && ui.is_enabled()
                                && self.editing_enabled()
                                && ui.rect_contains_pointer(rect)
                                && ui.input(|i| i.focused && i.pointer.secondary_clicked());
                            if let Some(selected) = crate::menus::ContextMenu::new(&response)
                                .open_memory(if send_hover {
                                    Some(egui::SetOpenCommand::Bool(false))
                                } else {
                                    context_click.then_some(egui::SetOpenCommand::Bool(true))
                                })
                                .show(|ui| self.track_context_menu(ui, Some(track.id)))
                                .and_then(|response| response.inner)
                            {
                                action = Some((track.id, selected));
                            }
                            outlines.push((track.id, rect));
                        });
                        self.mixer_beat_children(ui, &track, tracks_rect, &mut outlines);
                    }
                });
                self.mixer_track_reorder(
                    ui,
                    &outlines,
                    tracks_rect.intersect(ui.clip_rect()),
                    gutter,
                );
                self.navigate_track_panel(ui, &outlines, false);
            });
        // Each strip owns its left divider. Only the last exposed edge needs a right one.
        if let Some((_, rect)) = outlines.last()
            && rect.right() < tracks_rect.right()
        {
            tracks_ui.painter().vline(
                rect.right() - 0.5,
                rect.y_range(),
                Stroke::new(1.0, theme::palette(ui.ctx()).border),
            );
        }
        if !outlines.is_empty() || return_count > 0 || self.mixer_master_visible {
            self.mixer_resize_handle(ui, resize);
        }
        if let Some((track, action)) = action {
            self.perform_track_row_action(track, action, ui.ctx());
        }
    }

    pub(super) fn center_mixer_header(&self, ui: &mut egui::Ui, name: &str) {
        let leading_width = icons::TOOLBAR_ICON_SIZE + ui.spacing().item_spacing.x;
        let text = egui::WidgetText::from(
            egui::RichText::new(name).font(crate::fonts::semibold(panels::HEADER_FONT_SIZE)),
        )
        .into_galley(
            ui,
            Some(egui::TextWrapMode::Truncate),
            (ui.available_width() - leading_width).max(0.0),
            egui::TextStyle::Button,
        );
        // Measure the truncated label so the icon and visible text form one centered group.
        ui.add_space(((ui.available_width() - leading_width - text.size().x) / 2.0).max(0.0));
    }

    fn mixer_output_destination(&self, ui: &mut egui::Ui, track: &daw_core::Track, width: f32) {
        let destination = track
            .group_id
            .and_then(|id| {
                self.session
                    .project
                    .tracks
                    .iter()
                    .find(|parent| parent.id == id)
            })
            .map_or("Master", |parent| parent.name.as_str());
        self.mixer_destination_label(ui, destination, width);
    }

    fn mixer_destination_label(&self, ui: &mut egui::Ui, destination: &str, width: f32) {
        let palette = theme::palette(ui.ctx());
        let response = routing_row(ui, width, Sense::hover());
        let destination_rect = response.rect;
        let text = egui::WidgetText::from(egui::RichText::new(destination).small()).into_galley(
            ui,
            Some(egui::TextWrapMode::Truncate),
            (destination_rect.width() - 8.0 - icons::TOOLBAR_ICON_SIZE - 4.0).max(0.0),
            egui::TextStyle::Small,
        );
        let icon_width = icons::TOOLBAR_ICON_SIZE;
        let left = destination_rect.center().x - (icon_width + 4.0 + text.size().x) / 2.0;
        icons::Lucide::ArrowRight
            .size(icon_width)
            .stroke_width(2.0)
            .color(palette.secondary)
            .image()
            .alt_text("Output destination")
            .paint_at(
                ui,
                Rect::from_center_size(
                    Pos2::new(left + icon_width / 2.0, destination_rect.center().y),
                    Vec2::splat(icon_width),
                ),
            );
        ui.painter().galley(
            Pos2::new(
                left + icon_width + 4.0,
                destination_rect.center().y - text.size().y / 2.0,
            ),
            text,
            palette.text,
        );
        response.widget_info(|| {
            egui::WidgetInfo::labeled(
                egui::WidgetType::Label,
                ui.is_enabled(),
                format!("Output destination: {destination}"),
            )
        });
        response.on_hover_text(format!("Output destination: {destination}"));
    }
}

fn mixer_numeric(
    ui: &mut egui::Ui,
    text: &mut String,
    value: &mut f32,
    gain: bool,
    clamp: bool,
) -> Result<(), &'static str> {
    let response = numeric_input(
        ui,
        text,
        if gain {
            "Gain (dB)"
        } else {
            "Pan (-1 left, 0 center, +1 right)"
        },
    );
    let format = |v: f32| {
        if gain {
            faders::format_gain(v)
        } else {
            format!("{v:.2}")
        }
    };
    if (response.has_focus() || response.lost_focus())
        && ui.input(|i| i.key_pressed(egui::Key::Escape))
    {
        *text = format(*value);
        response.surrender_focus();
    } else if response.lost_focus()
        || (response.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)))
    {
        let parsed = if gain {
            faders::parse_gain(text)
        } else {
            text.parse::<f32>()
                .ok()
                .filter(|v| v.is_finite() && (-1.0..=1.0).contains(v))
        };
        if let Some(parsed) = parsed {
            *value = if gain && clamp {
                faders::clamp_gain(parsed)
            } else {
                parsed
            };
            *text = format(*value);
        } else {
            *text = format(*value);
            return Err(if gain {
                "Gain must be a finite number or −∞"
            } else {
                "Pan must be between -1 and 1"
            });
        }
    }
    Ok(())
}
