//! Compact/regular header geometry plus the Timeline-only large sends row.
use super::*;

pub(super) fn timeline_height(size: f32) -> f32 {
    if size < 1.0 {
        toolbars::CONTROL_HEIGHT + (MASTER_HEIGHT - toolbars::CONTROL_HEIGHT) * size
    } else {
        knobs::SIZE * size + 14.0
    }
}

pub(super) fn timeline_header_padding(height: f32) -> f32 {
    ((height - toolbars::CONTROL_HEIGHT) / 2.0)
        .clamp(0.0, 7.0)
        .floor()
}

pub(super) struct HeaderRows {
    pub name: egui::Ui,
    pub mix: egui::Ui,
    pub sends: Option<egui::Ui>,
}

impl HeaderRows {
    pub fn new(ui: &mut egui::Ui, collapsed: bool) -> Self {
        Self::with_knobs(ui, collapsed, true, false, None, 0.0)
    }

    pub fn track(ui: &mut egui::Ui, collapsed: bool) -> Self {
        Self::with_knobs(ui, collapsed, !collapsed, false, None, 0.0)
    }

    /// Timeline uses equal 28-point slots; the Editor overview retains its own layout.
    pub fn track_size(ui: &mut egui::Ui, size: f32) -> Self {
        Self::with_knobs(ui, size < 2.0, size >= 2.0, size >= 3.0, Some(size), 0.0)
    }

    pub fn track_size_with_arm(ui: &mut egui::Ui, size: f32, arm: bool) -> Self {
        Self::with_knobs(
            ui,
            size < 2.0,
            size >= 2.0,
            size >= 3.0,
            Some(size),
            if arm {
                toolbars::CONTROL_HEIGHT + mix_controls::GROUP_GAP
            } else {
                0.0
            },
        )
    }
    fn with_knobs(
        ui: &mut egui::Ui,
        collapsed: bool,
        knobs: bool,
        large: bool,
        timeline_size: Option<f32>,
        extra_width: f32,
    ) -> Self {
        let timeline = timeline_size.is_some();
        let height = timeline_size.map_or_else(
            || {
                if collapsed {
                    knobs::SIZE
                } else {
                    ROW_HEIGHT - 14.0
                }
            },
            |size| {
                let height = timeline_height(size);
                height - 2.0 * timeline_header_padding(height)
            },
        );
        let (body, _) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::hover());
        // Two 22-point buttons plus their divider, a six-point group gap,
        // and two 28-point knob slots separated by four points.
        let mix_width = extra_width
            + 2.0 * toolbars::CONTROL_HEIGHT
            + rows::GROUP_DIVIDER_WIDTH
            + if knobs {
                mix_controls::GROUP_GAP + 2.0 * knobs::SIZE + mix_controls::KNOB_GAP
            } else {
                0.0
            };
        let (name, mix) = if collapsed {
            // Keep the one-row layout centered while its surface grows.
            let body = Rect::from_center_size(
                body.center(),
                Vec2::new(body.width(), height.min(knobs::SIZE)),
            );
            let mix = Rect::from_min_max(Pos2::new(body.right() - mix_width, body.top()), body.max);
            (
                Rect::from_min_max(body.min, Pos2::new(mix.left() - 6.0, body.bottom())),
                mix,
            )
        } else {
            (
                Rect::from_min_size(
                    body.min,
                    Vec2::new(
                        body.width(),
                        if timeline {
                            knobs::SIZE
                        } else {
                            toolbars::CONTROL_HEIGHT
                        },
                    ),
                ),
                Rect::from_min_max(
                    body.min
                        + Vec2::new(
                            0.0,
                            if timeline {
                                height - knobs::SIZE
                            } else {
                                toolbars::CONTROL_HEIGHT + 4.0
                            },
                        ),
                    body.max,
                ),
            )
        };
        let mut child = |rect, salt| {
            let mut child = ui.new_child(
                egui::UiBuilder::new()
                    .id_salt(salt)
                    .max_rect(rect)
                    .layout(egui::Layout::top_down(egui::Align::Min)),
            );
            child.set_clip_rect(rect.intersect(ui.clip_rect()));
            child
        };
        Self {
            name: child(name, "track-name-row"),
            mix: child(mix, "track-mix-row"),
            sends: large.then(|| {
                child(
                    Rect::from_min_size(
                        body.min + Vec2::new(0.0, knobs::SIZE),
                        Vec2::new(body.width(), knobs::SIZE),
                    ),
                    "track-sends-row",
                )
            }),
        }
    }
}

/// Whole-size fixtures retain the established 28-point slot and 7-point outer padding.
#[cfg(test)]
pub(super) const REGULAR_HEIGHT: f32 = 2.0 * knobs::SIZE + 14.0;
#[cfg(test)]
pub(super) const LARGE_HEIGHT: f32 = 3.0 * knobs::SIZE + 14.0;

impl DawUi {
    pub(super) fn scrolling_track_rows(
        &mut self,
        ui: &mut egui::Ui,
        bottom: f32,
        arrangement: bool,
    ) -> egui::scroll_area::ScrollAreaOutput<Vec<(Id, Rect)>> {
        self.lane_bounds.clear();
        let tracks = self.track_scroll_area(ui, bottom).show(ui, |ui| {
            let rows = self.tracks_kind(ui, false);
            self.empty_tracks_context_menu(ui);
            self.scroll_track_drag(ui);
            if arrangement {
                // Make the empty destination reachable when the track rows fill the view.
                ui.add_space(self.track_row_height());
                let dragging_clip = !self.content_clip_drag
                    && self
                        .drag
                        .as_ref()
                        .is_some_and(|drag| drag.mode == ClipDragMode::Move);
                let dragging_effect = self
                    .effects_drag
                    .as_ref()
                    .is_some_and(|drag| drag.active && !drag.is_library());
                if dragging_clip || dragging_effect || self.clip_catalog_drag_active() {
                    drag::scroll_drag(
                        ui,
                        drag::Axis::Vertical,
                        360.0,
                        self.edit_environment_available(),
                        ui.clip_rect(),
                    );
                }
            }
            rows
        });
        self.track_scroll_offset = tracks.state.offset.y;
        tracks
    }

    fn track_scroll_area(&mut self, ui: &egui::Ui, bottom: f32) -> egui::ScrollArea {
        const SCROLL_ID: &str = "track-rows-scroll";
        let scroll_area = egui::ScrollArea::vertical()
            .id_salt(SCROLL_ID)
            .max_height((bottom - ui.cursor().top()).max(0.0))
            .auto_shrink([false, false]);
        if let Some(offset) = self.track_scroll_restore.take() {
            // Drop momentum and pending scroll targets from the previous visit.
            let id = ui.make_persistent_id(egui::IdSalt::new(SCROLL_ID));
            egui::scroll_area::State::default().store(ui.ctx(), id);
            scroll_area.vertical_scroll_offset(offset)
        } else {
            scroll_area
        }
    }

    pub(super) fn track_rows_collapsed(&self) -> bool {
        self.timeline_track_size < 2.0
    }
    pub(super) fn track_row_height(&self) -> f32 {
        if self.view_mode.has_track_overview() {
            ROW_HEIGHT
        } else if matches!(
            self.view_mode,
            mixer::ViewMode::Timeline | mixer::ViewMode::Instrument
        ) {
            timeline_height(self.timeline_track_size)
        } else if self.track_rows_collapsed() {
            MASTER_HEIGHT
        } else {
            ROW_HEIGHT
        }
    }

    pub(super) fn track_size_slider(&mut self, ui: &mut egui::Ui, width: f32) {
        let enabled = self.edit_shortcuts_available(ui.ctx()) && self.track_name_edit.is_none();
        let mut size = self.timeline_track_size;
        let bright = self.edit_shortcuts_bright(ui.ctx()) && self.track_name_edit.is_none();
        let response = drag::guarded(ui, enabled, bright, |ui| {
            toolbars::track_size(ui, &mut size, width)
        })
        .inner;
        #[cfg(test)]
        {
            self.track_size_bounds = response.rect;
        }
        if enabled && ui.is_enabled() && response.changed() {
            self.timeline_track_size = size;
            ui.ctx().request_repaint();
        }
    }

    pub(super) fn track_rows_button(&mut self, ui: &mut egui::Ui) {
        let enabled = self.edit_shortcuts_available(ui.ctx()) && self.track_name_edit.is_none();
        let bright = self.edit_shortcuts_bright(ui.ctx()) && self.track_name_edit.is_none();
        let response = drag::guarded(ui, enabled, bright, |ui| {
            icons::track_rows_button(ui, self.track_rows_collapsed())
        })
        .inner;
        #[cfg(test)]
        {
            self.track_rows_bounds = response.rect;
        }
        if enabled && ui.is_enabled() && response.clicked() {
            self.timeline_track_size = if self.track_rows_collapsed() {
                2.0
            } else {
                1.0
            };
            ui.ctx().request_repaint();
        }
    }
}

/// Metadata used by track headers; processing graphs and clip content stay in the project.
pub(super) fn header_snapshot(track: &daw_core::Track) -> daw_core::Track {
    daw_core::Track {
        sends: vec![],
        id: track.id,
        name: track.name.clone(),
        kind: track.kind,
        color: track.color,
        gain_db: track.gain_db,
        pan: track.pan,
        muted: track.muted,
        soloed: track.soloed,
        group_id: track.group_id,
        group_collapsed: track.group_collapsed,
        effects: Vec::new(),
        effects_compact: track.effects_compact,
        instrument: None,
        beat: None,
        midi_options: track.midi_options,
        clips: Vec::new(),
    }
}
