//! Shared View-menu and toolbar panel state. Visibility is workspace state.
use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ViewPanel {
    #[cfg(test)]
    Tracks,
    Components,
    EffectsCatalog,
    Chords,
    Sources,
    ClipSettings,
    TrackMixer,
    EffectsLane,
    EditorPane,
    Returns,
    Master,
}

impl ViewPanel {
    pub const ALL: [Self; 10 + cfg!(test) as usize] = [
        #[cfg(test)]
        Self::Tracks,
        Self::EffectsCatalog,
        Self::Components,
        Self::Chords,
        Self::Sources,
        Self::ClipSettings,
        Self::TrackMixer,
        Self::EffectsLane,
        Self::EditorPane,
        Self::Returns,
        Self::Master,
    ];

    pub fn label(self) -> &'static str {
        match self {
            #[cfg(test)]
            Self::Tracks => "Tracks",
            Self::Components => "Components",
            Self::EffectsCatalog => "Effects Catalog",
            Self::Chords => "Chords",
            Self::Sources => "Sources",
            Self::ClipSettings => "Clip Settings",
            Self::TrackMixer => "Track Mixer",
            Self::EffectsLane => "Effects Lane",
            Self::EditorPane => "Timeline Editor",
            Self::Returns => "Returns",
            Self::Master => "Master",
        }
    }

    pub fn available_in(self, view: ViewMode) -> bool {
        match self {
            #[cfg(test)]
            Self::Tracks => view == ViewMode::Instrument || view.has_track_overview(),
            Self::Components => !view.has_track_overview(),
            Self::EffectsCatalog | Self::Chords | Self::Sources | Self::EffectsLane => true,
            Self::ClipSettings | Self::EditorPane => view == ViewMode::Timeline,
            Self::TrackMixer => matches!(view, ViewMode::Timeline | ViewMode::Instrument),
            Self::Returns | Self::Master => matches!(view, ViewMode::Timeline | ViewMode::Mixer),
        }
    }

    pub(super) fn catalog_interactive_in(self, view: ViewMode) -> bool {
        match self {
            Self::Components => view == ViewMode::Instrument,
            Self::Chords => view.has_clip_lanes(),
            _ => self.available_in(view),
        }
    }
}

impl DawUi {
    pub fn view_panel_enabled(&self, panel: ViewPanel, ctx: &egui::Context) -> bool {
        #[cfg(test)]
        if panel == ViewPanel::Tracks && !self.compact_tracks_available() {
            return false;
        }
        panel.available_in(self.view_mode)
            && self.effects_editing_available(ctx)
            && !self.unit_drag_active()
            && !self.timeline_editor.resizing()
    }

    pub(super) fn view_panel_bright(&self, panel: ViewPanel, ctx: &egui::Context) -> bool {
        #[cfg(test)]
        if panel == ViewPanel::Tracks && !self.compact_tracks_available() {
            return false;
        }
        panel.available_in(self.view_mode) && self.effects_keep_brightness(ctx)
    }

    pub fn view_panel_selected(&self, panel: ViewPanel) -> bool {
        panel.available_in(self.view_mode)
            && match panel {
                #[cfg(test)]
                ViewPanel::Tracks => self.tracks_panel_visible(),
                ViewPanel::Components => self.components_visible(),
                ViewPanel::EffectsCatalog => self.effects_catalog_visible(),
                ViewPanel::Chords => self.chords_visible(),
                ViewPanel::Sources => self.sources_visible(),
                ViewPanel::ClipSettings => self.clip_settings_visible,
                ViewPanel::TrackMixer if self.view_mode == ViewMode::Instrument => {
                    self.instrument_track_mixer_visible
                }
                ViewPanel::TrackMixer => self.track_mixer_visible,
                ViewPanel::EffectsLane => self.effects_lane_visible(),
                ViewPanel::EditorPane => self.timeline_editor_visible(),
                ViewPanel::Returns if self.view_mode == ViewMode::Timeline => {
                    self.timeline_returns_visible
                }
                ViewPanel::Master if self.view_mode == ViewMode::Timeline => {
                    self.timeline_master_visible
                }
                ViewPanel::Returns => self.mixer_returns_visible,
                ViewPanel::Master => self.mixer_master_visible,
            }
    }

    pub fn toggle_view_panel(&mut self, panel: ViewPanel, ctx: &egui::Context) {
        if !self.view_panel_enabled(panel, ctx) {
            return;
        }
        match panel {
            #[cfg(test)]
            ViewPanel::Tracks => {
                self.set_tracks_panel_visible(!self.tracks_panel_visible());
                if self.tracks_panel_visible() {
                    self.set_components_visible(false);
                    self.instrument_catalog.clear();
                    self.set_effects_catalog_visible(false);
                    self.effects_catalog.clear();
                    self.set_chords_visible(false);
                    self.chords.catalog.clear();
                    self.set_sources_visible(false);
                }
            }
            ViewPanel::Chords
            | ViewPanel::EffectsCatalog
            | ViewPanel::Components
            | ViewPanel::Sources => {
                let open = !self.view_panel_selected(panel);
                if open {
                    #[cfg(test)]
                    self.set_tracks_panel_visible(false);
                }
                self.set_effects_catalog_visible(open && panel == ViewPanel::EffectsCatalog);
                self.set_components_visible(open && panel == ViewPanel::Components);
                self.set_chords_visible(open && panel == ViewPanel::Chords);
                self.set_sources_visible(open && panel == ViewPanel::Sources);
                self.effects_catalog.clear();
                self.instrument_catalog.clear();
                self.chords.catalog.clear();
            }
            ViewPanel::EffectsLane => {
                let visible = !self.effects_lane_visible();
                if self.timeline_editor_visible() {
                    self.set_timeline_editor_visible(false);
                }
                self.set_effects_lane_visible(visible);
                self.selected_effects.clear();
                self.effects_drag = None;
            }
            ViewPanel::EditorPane => {
                self.set_timeline_editor_visible(!self.timeline_editor_visible())
            }
            ViewPanel::ClipSettings => {
                self.clip_settings_visible = !self.clip_settings_visible;
                if self.clip_settings_visible {
                    self.track_mixer_visible = false;
                }
                if !self.clip_settings_visible {
                    self.clear_clip_settings_edits();
                }
            }
            ViewPanel::TrackMixer if self.view_mode == ViewMode::Instrument => {
                self.instrument_track_mixer_visible = !self.instrument_track_mixer_visible;
            }
            ViewPanel::TrackMixer => {
                self.track_mixer_visible = !self.track_mixer_visible;
                if self.track_mixer_visible {
                    self.clip_settings_visible = false;
                    self.clear_clip_settings_edits();
                }
            }
            ViewPanel::Returns if self.view_mode == ViewMode::Timeline => {
                self.timeline_returns_visible = !self.timeline_returns_visible
            }
            ViewPanel::Master if self.view_mode == ViewMode::Timeline => {
                self.timeline_master_visible = !self.timeline_master_visible
            }
            ViewPanel::Returns => self.mixer_returns_visible = !self.mixer_returns_visible,
            ViewPanel::Master => self.mixer_master_visible = !self.mixer_master_visible,
        }
        ctx.request_repaint();
    }
}

impl DawUi {
    pub(super) fn right_workspace_toolbar(&mut self, ui: &mut egui::Ui, bounds: Rect) {
        use icons::Lucide;

        timeline_toolbar::paint_right_rail(ui, bounds, !self.settings.page_frame);
        let inset = (timeline_toolbar::WIDTH - timeline_toolbar::BUTTON_SIZE) * 0.5;
        let step = timeline_toolbar::BUTTON_SIZE + inset;
        let mut rail = ui.new_child(
            egui::UiBuilder::new()
                .id_salt("workspace-right-toolbar")
                .max_rect(bounds),
        );
        rail.set_clip_rect(bounds.intersect(ui.clip_rect()));
        let inspectors = [
            (
                ViewPanel::ClipSettings,
                Lucide::FileHeadphone,
                "Show clip settings",
            ),
            (
                ViewPanel::TrackMixer,
                Lucide::SlidersVertical,
                "Show track mixer",
            ),
        ];
        for (row, (panel, icon, name)) in inspectors.into_iter().enumerate() {
            let response = timeline_toolbar::toggle_at(
                &mut rail,
                bounds.min + Vec2::new(inset, inset + row as f32 * step),
                panel.label(),
                icon,
                name,
                self.view_panel_selected(panel),
                (
                    self.view_panel_enabled(panel, ui.ctx()),
                    self.view_panel_bright(panel, ui.ctx()),
                ),
            );
            #[cfg(test)]
            match panel {
                ViewPanel::ClipSettings => {
                    self.effects_bounds.clip_settings_toolbar = bounds;
                    self.effects_bounds.clip_settings_toggle = response.rect;
                }
                ViewPanel::TrackMixer => self.effects_bounds.track_mixer_toggle = response.rect,
                _ => unreachable!(),
            }
            if response.clicked() {
                self.toggle_view_panel(panel, ui.ctx());
            }
        }
        if ViewPanel::Master.available_in(self.view_mode) {
            self.return_master_buttons(&mut rail, bounds);
        }
    }

    /// Stack Returns above Master at the bottom of the reserved right rail.
    fn return_master_buttons(&mut self, ui: &mut egui::Ui, bounds: Rect) {
        let inset = (timeline_toolbar::WIDTH - icons::TOOLBAR_BUTTON_SIZE) * 0.5;
        let buttons = Rect::from_min_max(
            Pos2::new(
                bounds.left(),
                bounds.bottom() - 2.0 * (icons::TOOLBAR_BUTTON_SIZE + inset),
            ),
            bounds.max,
        );
        let mut rail = ui.new_child(
            egui::UiBuilder::new()
                .id_salt("bus-visibility-toolbar")
                .max_rect(buttons),
        );
        rail.set_clip_rect(buttons.intersect(ui.clip_rect()));
        for (panel, icon, name, selected) in [
            (
                ViewPanel::Master,
                icons::Lucide::BoomBox,
                "Show or hide Master track",
                self.view_panel_selected(ViewPanel::Master),
            ),
            (
                ViewPanel::Returns,
                icons::Lucide::CornerDownLeft,
                "Show or hide Return tracks",
                self.view_panel_selected(ViewPanel::Returns),
            ),
        ] {
            let enabled = self.view_panel_enabled(panel, ui.ctx());
            let offset = if panel == ViewPanel::Master {
                0.0
            } else {
                icons::TOOLBAR_BUTTON_SIZE + inset
            };
            let response = timeline_toolbar::toggle_at(
                &mut rail,
                Pos2::new(
                    bounds.left() + inset,
                    bounds.bottom() - inset - icons::TOOLBAR_BUTTON_SIZE - offset,
                ),
                if panel == ViewPanel::Master {
                    "master-visibility"
                } else {
                    "returns-visibility"
                },
                icon,
                name,
                selected,
                (enabled, self.effects_keep_brightness(ui.ctx())),
            );
            #[cfg(test)]
            match panel {
                ViewPanel::Master => self.mixer_master_bounds = response.rect,
                ViewPanel::Returns => self.mixer_returns_bounds = response.rect,
                _ => unreachable!(),
            }
            if response.clicked() {
                self.toggle_view_panel(panel, ui.ctx());
            }
        }
    }
}
