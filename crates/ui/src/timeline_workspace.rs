//! Timeline-only inspector rail, outside all canvas input and drop bounds.
use super::*;

const EDITOR_RESIZE_ABOVE_EDGE: f32 = 3.0;
const PLAYHEAD_FOLLOW_MARGIN: f64 = 96.0;

#[derive(Default)]
pub(super) struct PlayheadFollow {
    last_frame: Option<u64>,
    suspended: bool,
}

impl PlayheadFollow {
    pub fn suspend(&mut self) {
        self.suspended |= self.last_frame.is_some();
    }
}

impl DawUi {
    pub(super) fn follow_timeline_playhead(&mut self, width: f32, playing: bool, can_scroll: bool) {
        if !playing {
            self.playhead_follow = PlayheadFollow::default();
            return;
        }
        let project = &self.session.project;
        let frame = project.transport.playhead_frame;
        let previous = self.playhead_follow.last_frame.replace(frame);
        if !can_scroll || width <= 0.0 {
            return;
        }

        let width = f64::from(width);
        let zoom = f64::from(self.zoom);
        let margin = PLAYHEAD_FOLLOW_MARGIN.min(width * 0.2);
        let edge = (width - margin) / zoom;
        let seconds = project.seconds(frame);
        let offset = seconds - self.scroll;
        if self.playhead_follow.suspended {
            // Give manual navigation control until the playhead is visible
            // with room to advance again.
            self.playhead_follow.suspended = !(0.0..edge).contains(&offset);
            return;
        }
        if previous == Some(frame) {
            return;
        }

        let scroll = if offset > edge {
            seconds - edge
        } else if project.transport.r#loop.enabled
            && offset < 0.0
            && previous.is_some_and(|previous| frame < previous)
        {
            seconds - margin / zoom
        } else {
            return;
        };
        let maximum = (self.timeline_extent() - width / zoom).max(0.0);
        self.scroll = scroll.clamp(0.0, maximum);
    }
}

pub(super) struct EditorPane {
    mode: LowerPane,
    height: f32,
    resize: Option<EditorResize>,
    focus_requested: Option<TimelineFocus>,
    pub(super) sample_drop_context: Option<(Id, Option<Id>)>,
    #[cfg(test)]
    pub(super) toggle_bounds: Rect,
    #[cfg(test)]
    pub(super) divider_bounds: Rect,
    #[cfg(test)]
    pub(super) header_bounds: Rect,
    #[cfg(test)]
    pub(super) close_bounds: Rect,
}

#[derive(Default, PartialEq)]
enum LowerPane {
    #[default]
    Effects,
    Editor,
    Hidden,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum TimelineFocus {
    Arrangement,
    Editor,
}

struct EditorResize {
    previous_height: f32,
    visible_height: f32,
    origin_y: f32,
}

impl Default for EditorPane {
    fn default() -> Self {
        Self {
            mode: LowerPane::default(),
            height: daw_core::ProjectDisplay::default().timeline_editor_height_points,
            resize: None,
            focus_requested: None,
            sample_drop_context: None,
            #[cfg(test)]
            toggle_bounds: Rect::NOTHING,
            #[cfg(test)]
            divider_bounds: Rect::NOTHING,
            #[cfg(test)]
            header_bounds: Rect::NOTHING,
            #[cfg(test)]
            close_bounds: Rect::NOTHING,
        }
    }
}

impl EditorPane {
    pub(super) fn resizing(&self) -> bool {
        self.resize.is_some()
    }

    pub(super) fn saved_height(&self) -> f32 {
        self.resize
            .as_ref()
            .map_or(self.height, |resize| resize.previous_height)
    }

    pub(super) fn restore_height(&mut self, height: f32) {
        self.height = height;
        self.resize = None;
    }

    pub(super) fn shows_effects(&self) -> bool {
        self.mode == LowerPane::Effects
    }

    pub(super) fn show_effects(&mut self) {
        self.mode = LowerPane::Effects;
        self.focus_requested = None;
    }

    fn divider_id(ui: &egui::Ui) -> egui::Id {
        ui.id().with("timeline-editor-divider")
    }

    /// Register the handle after both panes so the seam owns pointer input.
    pub(super) fn show_resize_handle(&self, ui: &egui::Ui, strip: Rect) {
        let hit = Rect::from_min_max(
            strip.min - Vec2::new(0.0, EDITOR_RESIZE_ABOVE_EDGE),
            Pos2::new(
                strip.right(),
                strip.top() + lower_pane::GAP.min(strip.height()),
            ),
        );
        let response = ui.interact(hit, Self::divider_id(ui), Sense::drag());
        if response.hovered() || self.resizing() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeVertical);
        }
    }

    pub(super) fn layout(
        &mut self,
        ui: &egui::Ui,
        bounds: Rect,
        maximum: f32,
        enabled: bool,
    ) -> (f32, bool, bool) {
        // Saved heights address the editor viewport. Reserve the new shell
        // outside it so projects keep the same amount of editing space.
        let chrome = lower_pane::CHROME_HEIGHT.min(maximum);
        let maximum = maximum - chrome;
        let minimum = midi_editor::LOWER_MIN_HEIGHT.min(maximum);
        let height = self.height.clamp(minimum, maximum);
        #[cfg(test)]
        let divider = |height: f32| {
            Rect::from_min_size(
                Pos2::new(bounds.left(), bounds.bottom() - height - chrome),
                Vec2::new(bounds.width(), lower_pane::GAP.min(height + chrome)),
            )
        };
        let (focused, escape) =
            ui.input(|input| (input.focused, input.key_pressed(egui::Key::Escape)));
        let can_resize =
            enabled && focused && bounds.is_positive() && height > 0.0 && minimum < maximum;
        // egui computes this pass's input from the previous pass's widgets.
        // Read the handle before layout and register it after drawing the panes.
        let response = can_resize
            .then(|| ui.ctx().read_response(Self::divider_id(ui)))
            .flatten();
        if escape || response.is_none() {
            if let Some(resize) = self.resize.take() {
                self.height = resize.previous_height;
            }
        } else if let Some(response) = &response {
            let button = egui::PointerButton::Primary;
            if response.drag_started_by(button)
                && let Some(origin) = ui.input(|input| input.pointer.press_origin())
            {
                self.resize = Some(EditorResize {
                    previous_height: self.height,
                    visible_height: height,
                    origin_y: origin.y,
                });
            }
            if let Some(resize) = &self.resize {
                if let Some(pointer) = response.interact_pointer_pos() {
                    self.height = (resize.visible_height + resize.origin_y - pointer.y)
                        .clamp(minimum, maximum);
                }
                if response.drag_stopped_by(button)
                    || !ui.input(|input| input.pointer.primary_down())
                {
                    self.resize = None;
                }
            }
        }
        let height = self.height.clamp(minimum, maximum);
        #[cfg(test)]
        {
            self.divider_bounds = divider(height);
        }
        (height + chrome, self.resizing(), can_resize)
    }
}

impl DawUi {
    pub(super) fn timeline_editor_visible(&self) -> bool {
        self.view_mode == ViewMode::Timeline && self.timeline_editor.mode == LowerPane::Editor
    }

    pub(super) fn lower_editor_visible(&self) -> bool {
        self.view_mode.has_track_overview() || self.timeline_editor_visible()
    }

    pub(super) fn set_timeline_editor_visible(&mut self, visible: bool) {
        let was_visible = self.timeline_editor_visible();
        self.timeline_editor.mode = if visible {
            LowerPane::Editor
        } else {
            LowerPane::Hidden
        };
        if visible {
            self.selected_effects.clear();
            self.effects_drag = None;
        }
        self.midi_editor.cancel();
        self.timeline_editor.sample_drop_context = None;
        self.timeline_editor.focus_requested = if visible {
            Some(TimelineFocus::Editor)
        } else if was_visible {
            Some(TimelineFocus::Arrangement)
        } else {
            None
        };
        self.midi_editor.delete_clips = true;
        self.cancel_beat_reorder(None);
        self.clear_clip_settings_edits();
    }

    pub(super) fn request_timeline_editor_focus(&mut self) {
        self.timeline_editor.focus_requested = Some(TimelineFocus::Editor);
    }

    pub(super) fn request_timeline_arrangement_focus(&mut self) {
        self.timeline_editor.focus_requested = Some(TimelineFocus::Arrangement);
    }

    pub(super) fn apply_timeline_focus(&mut self, ctx: &egui::Context) {
        if self.view_mode != ViewMode::Timeline || !self.edit_environment_available() {
            return;
        }
        match self.timeline_editor.focus_requested.take() {
            Some(TimelineFocus::Editor) if self.timeline_editor_visible() => {
                self.prepare_track_overview();
                self.timeline_clips_focused = false;
                self.midi_editor.delete_clips = self
                    .editor_track()
                    .is_none_or(|track| track.kind == daw_core::TrackKind::Audio);
            }
            Some(TimelineFocus::Arrangement) if !self.timeline_editor_visible() => {
                self.timeline_clips_focused = true;
                self.midi_editor.delete_clips = true;
            }
            _ => return,
        }
        ctx.memory_mut(|memory| {
            if let Some(focused) = memory.focused() {
                memory.surrender_focus(focused);
            }
        });
    }

    pub(super) fn timeline_editor_pane(&mut self, ui: &mut egui::Ui, bounds: Rect, resize: bool) {
        if !bounds.is_positive() {
            return;
        }
        let (header, bounds) = lower_pane::frame(ui, bounds);
        let (track, assets) = self.track_overview_content(ui);
        if self.timeline_editor_header(ui, header, track.as_ref()) {
            self.toggle_view_panel(ViewPanel::EditorPane, ui.ctx());
            return;
        }
        if !bounds.is_positive() {
            return;
        }

        let mut pane = ui.new_child(
            egui::UiBuilder::new()
                .id_salt("timeline-editor-pane")
                .max_rect(bounds)
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        pane.set_clip_rect(bounds.intersect(ui.clip_rect()));
        pane.spacing_mut().item_spacing = Vec2::ZERO;
        drag::guarded(&mut pane, !resize, !self.drag_feedback.active(), |ui| {
            if ui.is_enabled()
                && self.timeline_editor.focus_requested == Some(TimelineFocus::Editor)
            {
                self.apply_timeline_focus(ui.ctx());
            }
            self.prepare_track_overview();
            let Some(track) = track else {
                self.midi_editor.delete_clips = true;
                if !self.clip_settings_visible {
                    self.clear_clip_settings_edits();
                }
                ui.centered_and_justified(|ui| ui.label("Select an audio, MIDI, or beat track"));
                return;
            };
            self.update_editor_note_gestures(ui);
            self.prepare_editor_toolbar(ui, bounds.width() - TRACK_WIDTH, &track);
            let toolbar = self.editor_toolbar(ui, bounds, &track);
            let bounds = Rect::from_min_max(Pos2::new(bounds.left(), toolbar.bottom()), bounds.max);
            self.midi_editor_panel(ui, bounds, false);
            let canvas = Rect::from_min_max(bounds.min + Vec2::new(TRACK_WIDTH, 0.0), bounds.max);
            let mut content = ui.new_child(
                egui::UiBuilder::new()
                    .id_salt("editor-canvas")
                    .max_rect(canvas)
                    .layout(egui::Layout::top_down(egui::Align::Min)),
            );
            content.set_clip_rect(canvas.intersect(ui.clip_rect()));
            if let Some(beat) = self.lower_editor(&mut content, bounds, &track, &assets) {
                Self::paint_beat_editor_dividers(ui, bounds, canvas.left(), beat);
            }
        });
    }

    fn timeline_editor_header(
        &mut self,
        ui: &mut egui::Ui,
        header: Rect,
        track: Option<&daw_core::Track>,
    ) -> bool {
        use daw_core::TrackKind;
        use icons::Lucide;

        let (icon, title) = match track.map(|track| track.kind) {
            Some(TrackKind::Audio) => (Lucide::AudioLines, "Audio Editor"),
            Some(TrackKind::Midi) => (Lucide::KeyboardMusic, "MIDI Editor"),
            Some(TrackKind::Beat) => (Lucide::ListMusic, "Beat Editor"),
            _ => (Lucide::PanelBottom, "Timeline Editor"),
        };
        let detail = track.map(|track| {
            let clip_id = self.beat_editor_clip_id();
            track
                .clips
                .iter()
                .find(|clip| Some(clip.id) == clip_id)
                .map_or(track.name.as_str(), |clip| clip.name.as_str())
        });
        let mut actions = lower_pane::actions(ui, header, "timeline-editor-actions");
        let close = drag::guarded(
            &mut actions,
            self.view_panel_enabled(ViewPanel::EditorPane, ui.ctx()),
            self.view_panel_bright(ViewPanel::EditorPane, ui.ctx()),
            |ui| {
                icons::borderless_toggle(
                    ui,
                    Lucide::X,
                    "Close Timeline Editor",
                    false,
                    Vec2::splat(icons::TOOLBAR_BUTTON_SIZE),
                )
            },
        )
        .inner;
        lower_pane::title(ui, header, close.rect.left(), icon, title, detail);
        #[cfg(test)]
        {
            self.timeline_editor.header_bounds = header;
            self.timeline_editor.close_bounds = close.rect;
        }
        close.clicked()
    }

    pub(super) fn timeline_workspace(
        &mut self,
        ui: &mut egui::Ui,
    ) -> Option<(effects_panel::EffectTarget, Rect)> {
        let bounds = ui.max_rect();
        let rail = timeline_toolbar::right_bounds(bounds);
        let allowed = self.effects_editing_enabled(ui) && !self.unit_drag_active();
        let (toggle, mixer_toggle) = timeline_toolbar::right_panels(
            ui,
            rail,
            self.clip_settings_visible,
            self.track_mixer_visible,
            (allowed, self.effects_keep_brightness(ui.ctx())),
        );
        self.return_master_buttons(ui, rail);
        if toggle.clicked() {
            self.toggle_view_panel(ViewPanel::ClipSettings, ui.ctx());
        }
        if mixer_toggle.clicked() {
            self.toggle_view_panel(ViewPanel::TrackMixer, ui.ctx());
        }
        #[cfg(test)]
        {
            self.effects_bounds.track_mixer_toggle = mixer_toggle.rect;
            self.effects_bounds.clip_settings_toolbar = rail;
            self.effects_bounds.clip_settings_toggle = toggle.rect;
        }
        let settings_width = if self.clip_settings_visible || self.track_mixer_visible {
            let width = if self.track_mixer_visible {
                2.0 * mixer::STRIP_WIDTH
            } else {
                TRACK_WIDTH
            };
            width.min((rail.left() - bounds.left() - TIMELINE_HEADER_SPAN - 1.0).max(0.0))
        } else {
            0.0
        };
        let settings = Rect::from_min_max(
            Pos2::new(rail.left() - settings_width, bounds.top()),
            rail.left_bottom(),
        );
        let canvas = Rect::from_min_max(bounds.min, settings.left_bottom());
        let mut content = ui.new_child(
            egui::UiBuilder::new()
                .id_salt("timeline-inner-content")
                .max_rect(canvas)
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        content.set_clip_rect(canvas.intersect(ui.clip_rect()));
        let target = self.timeline_content(&mut content);
        if self.clip_settings_visible {
            let mut inspector = ui.new_child(
                egui::UiBuilder::new()
                    .id_salt("timeline-right-clip-settings")
                    .max_rect(settings)
                    .layout(egui::Layout::top_down(egui::Align::Min)),
            );
            inspector.set_clip_rect(settings.intersect(ui.clip_rect()));
            let panel = panels::ControlPanel::begin(&inspector, settings);
            let bright = self.effects_keep_brightness(inspector.ctx());
            self.clip_settings_panel(&mut inspector, &panel, settings, (allowed, bright));
            panel.finish_left(&inspector);
            #[cfg(test)]
            {
                self.effects_bounds.clip_settings = settings;
            }
        }
        if self.track_mixer_visible {
            self.track_mixer_panel(ui, settings, allowed);
        }
        target
    }

    pub(super) fn track_mixer_panel(&mut self, ui: &mut egui::Ui, bounds: Rect, enabled: bool) {
        if bounds.width() <= 0.0 {
            return;
        }
        ui.painter()
            .rect_filled(bounds, 0.0, theme::palette(ui.ctx()).panel);
        let mut inspector = ui.new_child(
            egui::UiBuilder::new()
                .id_salt("timeline-track-mixer")
                .max_rect(bounds)
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        inspector.set_clip_rect(bounds.intersect(ui.clip_rect()));
        let bright = self.effects_keep_brightness(inspector.ctx());
        drag::guarded(&mut inspector, enabled, bright, |ui| {
            self.track_mixer_strips(ui)
        });
        ui.painter().vline(
            bounds.left() + 0.5,
            bounds.y_range(),
            Stroke::new(1.0, theme::palette(ui.ctx()).border),
        );
        #[cfg(test)]
        {
            self.effects_bounds.track_mixer = bounds;
        }
    }

    fn track_mixer_strips(&mut self, ui: &mut egui::Ui) {
        #[cfg(test)]
        {
            self.mixer_bounds.clear();
            self.mixer_faders.clear();
        }
        let track = self.selected_track.and_then(|id| {
            self.session
                .project
                .tracks
                .iter()
                .find(|track| track.id == id)
                .cloned()
        });
        let panel = panels::ControlPanel::with_width(ui, ui.max_rect(), ui.available_width());
        let header = panel.header(ui, "Track mixer", |_| {});
        panels::ControlPanel::row_dividers(ui, header.response.rect, false, true);
        if track.is_none() && !self.master_selected {
            panel.placeholder(ui, "Select a track");
            return;
        }
        let parent = track
            .as_ref()
            .and_then(|track| track.group_id)
            .and_then(|id| {
                self.session
                    .project
                    .tracks
                    .iter()
                    .find(|track| track.id == id)
                    .cloned()
            });
        // Master has no parent. All other tracks show their immediate output bus.
        let strips = if track.is_some() { 2 } else { 1 };
        let height = self.mixer_height(ui);
        egui::ScrollArea::both()
            .id_salt("timeline-track-mixer-scroll")
            .auto_shrink([false, false])
            .stick_to_bottom(self.settings.mixer_fader_height_points.is_some())
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing = Vec2::ZERO;
                let (bounds, _) = ui.allocate_exact_size(
                    Vec2::new(strips as f32 * mixer::STRIP_WIDTH, height),
                    Sense::hover(),
                );
                for (index, track) in [track.as_ref(), parent.as_ref()]
                    .into_iter()
                    .take(strips)
                    .enumerate()
                {
                    let rect = Rect::from_min_size(
                        bounds.min + Vec2::new(index as f32 * mixer::STRIP_WIDTH, 0.0),
                        Vec2::new(mixer::STRIP_WIDTH, height),
                    );
                    let mut strip = ui.new_child(
                        egui::UiBuilder::new()
                            .id_salt(("strip", track.map(|t| t.id)))
                            .max_rect(rect),
                    );
                    strip.set_clip_rect(rect.intersect(ui.clip_rect()));
                    self.mixer_strip(&mut strip, rect, track, index > 0);
                    #[cfg(test)]
                    {
                        if let Some(track) = track {
                            self.mixer_bounds.insert(track.id, rect);
                        } else {
                            self.master_bounds = rect;
                        }
                    }
                }
                let resize = self.mixer_resize_rect(ui, bounds);
                self.mixer_resize_handle(ui, resize);
            });
    }
}

#[cfg(test)]
mod playhead_follow_tests {
    use super::*;

    fn advance(app: &mut DawUi, seconds: f64, playing: bool, can_scroll: bool) {
        app.session.project.transport.playhead_frame = app.session.project.frames(seconds);
        app.follow_timeline_playhead(1_000.0, playing, can_scroll);
    }

    #[test]
    fn timeline_playhead_follows_the_right_edge_in_playback_and_recording() {
        for recording in [false, true] {
            let mut app = DawUi {
                zoom: 100.0,
                ..Default::default()
            };
            app.midi.recording = recording;
            advance(&mut app, 9.0, true, true);
            assert_eq!(app.scroll, 0.0);
            advance(&mut app, 9.25, true, true);
            assert!((app.project_playhead_x(0.0, app.scroll, app.zoom) - 904.0).abs() < 0.001);
            advance(&mut app, 9.5, true, true);
            assert!((app.project_playhead_x(0.0, app.scroll, app.zoom) - 904.0).abs() < 0.001);
            let scroll = app.scroll;

            advance(&mut app, 20.0, false, true);
            assert_eq!(app.scroll, scroll);
            assert_eq!(app.midi_editor.content.scroll, 0.0);
            assert!(!app.dirty);
        }
    }

    #[test]
    fn timeline_playhead_follow_yields_to_navigation_and_recovers_after_wrap() {
        let mut app = DawUi {
            zoom: 100.0,
            ..Default::default()
        };
        app.session.project.transport.r#loop.enabled = true;
        advance(&mut app, 12.0, true, false);
        assert_eq!(app.scroll, 0.0);
        advance(&mut app, 12.25, true, true);
        assert!(app.scroll > 0.0);

        app.set_view_scroll(0.0);
        advance(&mut app, 13.0, true, true);
        assert_eq!(app.scroll, 0.0);
        app.set_view_scroll(10.0);
        advance(&mut app, 13.25, true, true);
        assert_eq!(app.scroll, 10.0);
        advance(&mut app, 20.0, true, true);
        assert!(app.scroll > 10.0);
        advance(&mut app, 2.0, true, true);
        assert!((app.project_playhead_x(0.0, app.scroll, app.zoom) - 96.0).abs() < 0.001);

        advance(&mut app, 20.0, false, true);
        app.set_view_scroll(0.0);
        advance(&mut app, 20.25, true, true);
        assert!((app.project_playhead_x(0.0, app.scroll, app.zoom) - 904.0).abs() < 0.001);
    }
}
