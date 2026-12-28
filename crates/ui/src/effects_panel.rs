use super::*;

pub(super) use daw_core::EffectChainTarget as EffectTarget;

pub(super) struct UnitLane<'a> {
    pub compact: bool,
    pub height: f32,
    pub target: Option<EffectTarget>,
    pub allowed: bool,
    pub sources: &'a [crate::modulation_panel::Source],
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EffectsMenuAction {
    AddBuiltin(&'static str),
    AddExternal(daw_core::PluginIdentity),
    ExpandAll,
    CollapseAll,
    ToggleLane,
}

impl EffectsMenuAction {
    pub const COMMANDS: [Self; 3] = [Self::ExpandAll, Self::CollapseAll, Self::ToggleLane];

    pub fn label(&self, lane_visible: bool) -> &'static str {
        match self {
            Self::AddBuiltin(_) | Self::AddExternal(_) => "Add",
            Self::ExpandAll => "Expand all",
            Self::CollapseAll => "Collapse all",
            Self::ToggleLane if lane_visible => "Hide effects lane",
            Self::ToggleLane => "Show effects lane",
        }
    }
}

impl From<catalog::Item> for EffectsMenuAction {
    fn from(item: catalog::Item) -> Self {
        match item {
            catalog::Item::Builtin(id) => Self::AddBuiltin(id),
            catalog::Item::External(identity) => Self::AddExternal(identity),
        }
    }
}

pub struct EffectsMenuFolder {
    pub name: &'static str,
    pub external: bool,
    pub items: Vec<(String, EffectsMenuAction)>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct EffectsMenuAvailability {
    pub add: bool,
    pub add_external: bool,
    pub set_expansion: bool,
    toggle_lane: bool,
    pub lane_visible: bool,
}

impl EffectsMenuAvailability {
    pub fn enables(self, action: &EffectsMenuAction) -> bool {
        match action {
            EffectsMenuAction::AddBuiltin(_) => self.add,
            EffectsMenuAction::AddExternal(_) => self.add_external,
            EffectsMenuAction::ExpandAll | EffectsMenuAction::CollapseAll => self.set_expansion,
            EffectsMenuAction::ToggleLane => self.toggle_lane,
        }
    }
}

struct LaneInteraction {
    menu_bounds: Rect,
    allowed: bool,
    request_focus: bool,
    reveal: Option<Id>,
}

pub(super) fn mixer_effect_focus_id() -> egui::Id {
    egui::Id::new("mixer-effect-focus")
}

#[cfg(test)]
pub(crate) struct EffectsUiBounds {
    pub library: Rect,
    pub toolbar: Rect,
    pub library_toggle: Rect,
    pub track_mixer_toggle: Rect,
    pub track_mixer: Rect,
    pub clip_settings_toggle: Rect,
    pub clip_settings_toolbar: Rect,
    pub clip_settings: Rect,
    pub clip_name: Rect,
    pub clip_source: Rect,
    pub clip_gain: Rect,
    pub clip_transpose: Rect,
    pub lane_toggle: Rect,
    pub header: Rect,
    pub folders: [Rect; effects_catalog::CATEGORY_COUNT],
    pub strip: Rect,
    pub scrollbar: Rect,
    pub entry: Rect,
    pub external_entry: Rect,
    pub drive_entry: Rect,
    pub auto_filter_entry: Rect,
    pub filter_entry: Rect,
    pub compressor_entry: Rect,
    pub ott_entry: Rect,
    pub limiter_entry: Rect,
    pub direction_mixer_entry: Rect,
    pub stereo_spread_entry: Rect,
    pub saturator_entry: Rect,
    pub bitcrusher_entry: Rect,
    pub chorus_entry: Rect,
    pub ambient_reverb_entry: Rect,
    pub shimmer_reverb_entry: Rect,
    pub loudness_entry: Rect,
    pub plate_reverb_entry: Rect,
    pub lane_toolbar: Rect,
    pub lane_compact: Rect,
    pub lane_add: Rect,
    pub lane_close: Rect,
    pub chain: Vec<(Id, Rect)>,
    pub lane_viewport: Rect,
    pub lane_scroll: f32,
    pub units: Vec<crate::equalizer_panel::Bounds>,
    pub multiband_eq_units: Vec<crate::multiband_eq_panel::Bounds>,
    pub drive_units: Vec<crate::drive_panel::Bounds>,
    pub drive_v2_units: Vec<crate::drive_v2_panel::Bounds>,
    pub auto_filter_units: Vec<crate::auto_filter_panel::Bounds>,
    pub filter_units: Vec<crate::auto_filter_panel::Bounds>,
    pub compressor_units: Vec<crate::compressor_panel::Bounds>,
    pub ott_units: Vec<crate::ott_panel::Bounds>,
    pub limiter_units: Vec<crate::limiter_panel::Bounds>,
    pub direction_mixer_units: Vec<crate::direction_mixer_panel::Bounds>,
    pub stereo_spread_units: Vec<crate::stereo_spread_panel::Bounds>,
    pub saturator_units: Vec<crate::saturator_panel::Bounds>,
    pub bitcrusher_units: Vec<crate::bitcrusher_panel::Bounds>,
    pub chorus_units: Vec<crate::chorus_panel::Bounds>,
    pub ambient_reverb_units: Vec<crate::ambient_reverb_panel::Bounds>,
    pub shimmer_reverb_units: Vec<crate::shimmer_reverb_panel::Bounds>,
    pub loudness_units: Vec<crate::loudness_panel::Bounds>,
    pub plate_reverb_units: Vec<crate::plate_reverb_panel::Bounds>,
    pub multiband_compressor_units: Vec<crate::multiband_compressor_panel::Bounds>,
    pub exciter_units: Vec<crate::exciter_panel::Bounds>,
}

#[cfg(test)]
impl Default for EffectsUiBounds {
    fn default() -> Self {
        Self {
            library: Rect::NOTHING,
            toolbar: Rect::NOTHING,
            library_toggle: Rect::NOTHING,
            track_mixer_toggle: Rect::NOTHING,
            track_mixer: Rect::NOTHING,
            clip_settings_toggle: Rect::NOTHING,
            clip_settings_toolbar: Rect::NOTHING,
            clip_settings: Rect::NOTHING,
            clip_name: Rect::NOTHING,
            clip_source: Rect::NOTHING,
            clip_gain: Rect::NOTHING,
            clip_transpose: Rect::NOTHING,
            lane_toggle: Rect::NOTHING,
            header: Rect::NOTHING,
            folders: [Rect::NOTHING; effects_catalog::CATEGORY_COUNT],
            strip: Rect::NOTHING,
            scrollbar: Rect::NOTHING,
            entry: Rect::NOTHING,
            external_entry: Rect::NOTHING,
            drive_entry: Rect::NOTHING,
            auto_filter_entry: Rect::NOTHING,
            filter_entry: Rect::NOTHING,
            compressor_entry: Rect::NOTHING,
            ott_entry: Rect::NOTHING,
            limiter_entry: Rect::NOTHING,
            direction_mixer_entry: Rect::NOTHING,
            stereo_spread_entry: Rect::NOTHING,
            saturator_entry: Rect::NOTHING,
            bitcrusher_entry: Rect::NOTHING,
            chorus_entry: Rect::NOTHING,
            ambient_reverb_entry: Rect::NOTHING,
            shimmer_reverb_entry: Rect::NOTHING,
            loudness_entry: Rect::NOTHING,
            plate_reverb_entry: Rect::NOTHING,
            lane_toolbar: Rect::NOTHING,
            lane_compact: Rect::NOTHING,
            lane_add: Rect::NOTHING,
            lane_close: Rect::NOTHING,
            chain: vec![],
            lane_viewport: Rect::NOTHING,
            lane_scroll: 0.0,
            units: vec![],
            multiband_eq_units: vec![],
            drive_units: vec![],
            drive_v2_units: vec![],
            auto_filter_units: vec![],
            filter_units: vec![],
            compressor_units: vec![],
            ott_units: vec![],
            limiter_units: vec![],
            direction_mixer_units: vec![],
            stereo_spread_units: vec![],
            saturator_units: vec![],
            bitcrusher_units: vec![],
            chorus_units: vec![],
            ambient_reverb_units: vec![],
            shimmer_reverb_units: vec![],
            loudness_units: vec![],
            plate_reverb_units: vec![],
            multiband_compressor_units: vec![],
            exciter_units: vec![],
        }
    }
}

#[derive(Default)]
pub(super) struct Visibility {
    pub catalog: bool,
    pub chords: bool,
    pub components: bool,
    pub sources: bool,
}

impl DawUi {
    pub(super) fn effects_catalog_visible(&self) -> bool {
        match self.view_mode {
            ViewMode::Instrument => self.instrument_effects_catalog_visible,
            #[cfg(test)]
            ViewMode::Edit => self.editor_effects.catalog,
            ViewMode::Mixer => self.mixer_effects.catalog,
            _ => self.timeline_catalog_visible,
        }
    }

    pub(super) fn set_effects_catalog_visible(&mut self, visible: bool) {
        match self.view_mode {
            ViewMode::Instrument => {
                self.instrument_effects_catalog_visible = visible;
                if visible {
                    self.instrument_catalog_visible = false;
                }
            }
            #[cfg(test)]
            ViewMode::Edit => self.editor_effects.catalog = visible,
            ViewMode::Mixer => self.mixer_effects.catalog = visible,
            _ => self.timeline_catalog_visible = visible,
        }
    }

    pub(super) fn effects_lane_visible(&self) -> bool {
        self.effects_lane_open
            && (self.view_mode != ViewMode::Timeline || self.timeline_editor.shows_effects())
    }

    pub(super) fn set_effects_lane_visible(&mut self, visible: bool) {
        let was_visible = self.effects_lane_visible();
        if !visible || !was_visible {
            self.effects_lane_focus_requested = visible;
        }
        self.effects_lane_open = visible;
        if self.view_mode == ViewMode::Timeline {
            if visible {
                self.timeline_editor.show_effects();
            } else if was_visible {
                self.request_timeline_arrangement_focus();
            }
        }
    }

    pub(super) fn chords_visible(&self) -> bool {
        match self.view_mode {
            #[cfg(test)]
            ViewMode::Edit => self.editor_effects.chords,
            ViewMode::Timeline => self.chords.visible,
            ViewMode::Instrument => self.instrument_chords_visible,
            ViewMode::Mixer => self.mixer_effects.chords,
        }
    }

    pub(super) fn set_chords_visible(&mut self, visible: bool) {
        match self.view_mode {
            #[cfg(test)]
            ViewMode::Edit => self.editor_effects.chords = visible,
            ViewMode::Timeline => self.chords.visible = visible,
            ViewMode::Instrument => self.instrument_chords_visible = visible,
            ViewMode::Mixer => self.mixer_effects.chords = visible,
        }
    }

    pub(super) fn components_visible(&self) -> bool {
        match self.view_mode {
            ViewMode::Timeline => self.timeline_components_visible,
            ViewMode::Instrument => self.instrument_catalog_visible,
            ViewMode::Mixer => self.mixer_effects.components,
            #[cfg(test)]
            ViewMode::Edit => false,
        }
    }

    pub(super) fn set_components_visible(&mut self, visible: bool) {
        match self.view_mode {
            ViewMode::Timeline => self.timeline_components_visible = visible,
            ViewMode::Instrument => self.instrument_catalog_visible = visible,
            ViewMode::Mixer => self.mixer_effects.components = visible,
            #[cfg(test)]
            ViewMode::Edit => {}
        }
    }

    pub(super) fn effects_target(&self) -> Option<EffectTarget> {
        let subtrack = if self.view_mode == ViewMode::Mixer {
            self.selected_mixer_beat_row()
        } else {
            self.selected_beat_subtrack()
        };
        if !self.master_selected
            && let Some((_, row)) = subtrack
        {
            return Some(EffectTarget::Track(row.id));
        }
        if self.view_mode == ViewMode::Instrument {
            if self.master_selected {
                return Some(EffectTarget::Master);
            }
            return self
                .selected_track
                .filter(|id| {
                    self.session
                        .project
                        .tracks
                        .iter()
                        .any(|track| track.id == *id)
                })
                .map(EffectTarget::Track);
        }
        if self.view_mode.has_track_overview() {
            return self
                .editor_track()
                .map(|track| EffectTarget::Track(track.id));
        }
        if self.master_selected {
            Some(EffectTarget::Master)
        } else {
            self.selected_track
                .filter(|id| self.session.project.tracks.iter().any(|t| t.id == *id))
                .map(EffectTarget::Track)
        }
    }

    pub(super) fn effect_chain(
        &self,
        target: EffectTarget,
    ) -> Option<(&[daw_core::EffectInstance], bool)> {
        self.session.project.effect_chain(target)
    }

    fn effects_state(&self, target: Option<EffectTarget>) -> (bool, Vec<daw_core::EffectInstance>) {
        target
            .and_then(|target| self.effect_chain(target))
            .map(|(effects, compact)| (compact, effects.to_vec()))
            .unwrap_or_default()
    }

    pub(super) fn effects_editing_enabled(&self, ui: &egui::Ui) -> bool {
        // Knob focus remains editable; text editors and other active gestures block changes.
        ui.is_enabled() && self.effects_editing_available(ui.ctx())
    }

    pub(super) fn effects_editing_available(&self, ctx: &egui::Context) -> bool {
        self.effects_editing_allowed(ctx, true)
    }

    fn effects_editing_allowed(&self, ctx: &egui::Context, check_drag: bool) -> bool {
        self.edit_environment_available()
            && ctx.input(|input| input.focused)
            && !self.instrument_ui.editing_name()
            && self.track_name_edit.is_none()
            && self.tempo_edit.is_none()
            && (!check_drag
                || (!self.clip_catalog_drag_active()
                    && self.drag.is_none()
                    && self.track_drag.is_none()
                    && !self.midi_editor.dragging()
                    && !self.instrument_ui.dragging()
                    && !self.time_signature_control.active()
                    && self.time_drag.is_none()
                    && self.musical_drag.is_none()
                    && self.loop_drag.is_none()
                    && self.marquee.is_none()
                    && self.selection_drag.iter().all(Option::is_none)))
            && (self.file_hover.is_none() || !check_drag && !self.file_hover_visible)
    }

    pub(super) fn effects_keep_brightness(&self, ctx: &egui::Context) -> bool {
        !self.drag_feedback.active() && self.effects_editing_allowed(ctx, false)
    }

    pub(super) fn effects_workspace(&mut self, ui: &mut egui::Ui) {
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        self.selected_effects.retain(|id| {
            self.session
                .project
                .all_effects()
                .any(|effect| effect.id == *id)
        });
        let mut selected = self.effects_target();
        let (mut compact, mut effects) = self.effects_state(selected);
        let allowed = self.effects_editing_enabled(ui) && !self.component_drag_active();
        let mut timeline_drop = None;
        let mut transferred_selection = None;
        let mut original_compact = compact;
        let mut original_effects = effects.clone();
        #[cfg(test)]
        {
            self.effects_bounds.units.clear();
            self.effects_bounds.multiband_eq_units.clear();
            self.effects_bounds.drive_units.clear();
            self.effects_bounds.drive_v2_units.clear();
            self.effects_bounds.auto_filter_units.clear();
            self.effects_bounds.filter_units.clear();
            self.effects_bounds.compressor_units.clear();
            self.effects_bounds.ott_units.clear();
            self.effects_bounds.limiter_units.clear();
            self.effects_bounds.direction_mixer_units.clear();
            self.effects_bounds.stereo_spread_units.clear();
            self.effects_bounds.saturator_units.clear();
            self.effects_bounds.bitcrusher_units.clear();
            self.effects_bounds.chorus_units.clear();
            self.effects_bounds.ambient_reverb_units.clear();
            self.effects_bounds.shimmer_reverb_units.clear();
            self.effects_bounds.loudness_units.clear();
            self.effects_bounds.plate_reverb_units.clear();
            self.effects_bounds.multiband_compressor_units.clear();
            self.effects_bounds.exciter_units.clear();
        }
        let framed = self.settings.page_frame;
        if !framed {
            // Keep child fills below the workspace's shared top separator.
            ui.add_space(1.0);
        }
        let bounds = Rect::from_min_max(ui.cursor().min, ui.max_rect().max);
        let minimum_content = match self.view_mode {
            ViewMode::Instrument => toolbars::HEIGHT,
            ViewMode::Timeline => RULER_HEIGHT + self.track_row_height() + SCROLLBAR_HEIGHT,
            #[cfg(test)]
            ViewMode::Edit => midi_editor::MIN_HEIGHT - ROW_HEIGHT + self.track_row_height(),
            ViewMode::Mixer => mixer::MIN_HEIGHT,
        };
        let lane_visible = self.effects_lane_visible();
        let editor_visible = self.timeline_editor_visible();
        let gap = if framed {
            f32::from(self.settings.page_frame_width)
        } else {
            0.0
        };
        let lower_gap = if lane_visible || editor_visible {
            gap
        } else {
            0.0
        };
        let below_track = (bounds.height() - minimum_content - lower_gap).max(0.0);
        let (strip_height, editor_resize, can_resize_editor) = if editor_visible {
            let master_height = if self.timeline_master_visible {
                MASTER_HEIGHT
            } else {
                0.0
            };
            let maximum = (below_track - master_height).max(0.0);
            self.timeline_editor
                .layout(ui, bounds, maximum, allowed, lower_gap)
        } else if lane_visible {
            let height = lower_pane::chrome_height(framed) + panels::unit_height(compact);
            (height.min(below_track), false, false)
        } else {
            (0.0, false, false)
        };
        let strip = Rect::from_min_max(
            Pos2::new(bounds.left(), bounds.bottom() - strip_height),
            bounds.max,
        );
        let upper_bottom = if strip.is_positive() {
            strip.top() - lower_gap
        } else {
            bounds.bottom()
        };
        let upper = Rect::from_min_max(bounds.min, Pos2::new(bounds.right(), upper_bottom));
        let clip_settings_visible =
            self.view_mode == ViewMode::Timeline && self.clip_settings_visible;
        let components_visible = self.components_visible();
        let chords_visible = self.chords_visible();
        let sources_visible = self.sources_visible();
        #[cfg(test)]
        let tracks_visible = self.tracks_panel_visible();
        let catalog_visible = self.effects_catalog_visible()
            || components_visible
            || chords_visible
            || sources_visible;
        #[cfg(test)]
        let catalog_visible = catalog_visible || tracks_visible;
        if !clip_settings_visible && !self.lower_editor_visible() {
            self.clear_clip_settings_edits();
        }
        let library = catalog_visible.then(|| panels::ControlPanel::begin(ui, upper));
        let catalog_rect = Rect::from_min_size(bounds.min, Vec2::new(TRACK_WIDTH, upper.height()));
        #[cfg(test)]
        {
            self.effects_bounds.folders = [Rect::NOTHING; effects_catalog::CATEGORY_COUNT];
            self.effects_bounds.library = Rect::NOTHING;
            self.effects_bounds.external_entry = Rect::NOTHING;
            self.effects_bounds.clip_settings = Rect::NOTHING;
            self.effects_bounds.clip_name = Rect::NOTHING;
            self.effects_bounds.clip_source = Rect::NOTHING;
            self.effects_bounds.clip_gain = Rect::NOTHING;
            self.effects_bounds.clip_transpose = Rect::NOTHING;
            self.effects_bounds.header = Rect::NOTHING;
            self.effects_bounds.entry = Rect::NOTHING;
            self.effects_bounds.drive_entry = Rect::NOTHING;
            self.effects_bounds.auto_filter_entry = Rect::NOTHING;
            self.effects_bounds.compressor_entry = Rect::NOTHING;
            self.effects_bounds.ott_entry = Rect::NOTHING;
            self.effects_bounds.limiter_entry = Rect::NOTHING;
            self.effects_bounds.direction_mixer_entry = Rect::NOTHING;
            self.effects_bounds.stereo_spread_entry = Rect::NOTHING;
            self.effects_bounds.saturator_entry = Rect::NOTHING;
            self.effects_bounds.bitcrusher_entry = Rect::NOTHING;
            self.effects_bounds.chorus_entry = Rect::NOTHING;
            self.effects_bounds.plate_reverb_entry = Rect::NOTHING;
            self.effects_bounds.ambient_reverb_entry = Rect::NOTHING;
            self.effects_bounds.shimmer_reverb_entry = Rect::NOTHING;
            self.effects_bounds.loudness_entry = Rect::NOTHING;
        }
        ui.horizontal_top(|ui| {
            if let Some(library) = library.as_ref() {
                ui.allocate_ui_with_layout(
                    Vec2::new(TRACK_WIDTH, upper.height()),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        ui.set_width(TRACK_WIDTH);
                        ui.set_min_height(upper.height());
                        #[cfg(test)]
                        if tracks_visible {
                            self.project_tracks_panel(ui, library, catalog_rect, allowed);
                            return;
                        }
                        if sources_visible {
                            self.sources_panel(ui, library, catalog_rect, allowed);
                        } else if chords_visible {
                            if !ViewPanel::Chords.catalog_interactive_in(self.view_mode) {
                                ui.disable();
                            }
                            self.chords_catalog_panel(ui, library, catalog_rect);
                        } else if components_visible {
                            if !ViewPanel::Components.catalog_interactive_in(self.view_mode) {
                                ui.disable();
                            }
                            self.instrument_catalog_panel(
                                ui,
                                library,
                                catalog_rect,
                                self.effects_editing_enabled(ui),
                            );
                        } else {
                            let output = self.effects_catalog.show_with_header(
                                ui,
                                library,
                                catalog_rect,
                                ("Effects", "effects"),
                                catalog::Interaction {
                                    keep_brightness: self.effects_keep_brightness(ui.ctx())
                                        && selected.is_some(),
                                    rows_enabled: allowed
                                        && self.effects_target().is_some()
                                        && self
                                            .effects_drag
                                            .as_ref()
                                            .is_none_or(|drag| !drag.active)
                                        && selected.is_some(),
                                    keyboard_enabled: allowed
                                        && self.effects_target().is_some()
                                        && self.effects_drag.is_none()
                                        && selected.is_some()
                                        && !ui.input(|input| input.pointer.primary_down()),
                                    clear_on_empty: allowed
                                        && self
                                            .effects_drag
                                            .as_ref()
                                            .is_none_or(|drag| !drag.active),
                                    empty_enabled: allowed,
                                },
                                |_| egui::Rect::NOTHING,
                            );
                            #[cfg(test)]
                            if let Some((_, response)) = output.external_rows.first() {
                                self.effects_bounds.external_entry = response.rect;
                            }
                            if let Some(identity) = output.external_add.clone() {
                                self.add_external_plugin(identity);
                            }
                            if output.add_selected && output.external_add.is_none() {
                                self.add_catalog_effects(
                                    &mut effects,
                                    effects_catalog::instantiate(
                                        &self.effects_catalog.selected_types(),
                                    ),
                                );
                            }
                            if let Some(index) = output.double_clicked {
                                self.add_catalog_effects(
                                    &mut effects,
                                    vec![(effects_catalog::ENTRIES[index].make)()],
                                );
                            }
                            if allowed && (lane_visible || self.view_mode == ViewMode::Instrument) {
                                for (index, response) in &output.external_rows {
                                    self.start_external_effect_drag(ui, response, *index);
                                }
                            }
                            for &(index, ref response) in &output.rows {
                                if allowed
                                    && (lane_visible || self.view_mode == ViewMode::Instrument)
                                {
                                    // A provider lane cannot receive effects, but
                                    // must not prevent dragging to another lane.
                                    // Use the track chain only as a drag anchor;
                                    // the hovered destination decides insertion.
                                    let target = self
                                        .effect_catalog_target()
                                        .or_else(|| self.effects_target());
                                    let chain = target
                                        .and_then(|t| self.effect_chain(t))
                                        .map(|(e, _)| e.to_vec())
                                        .unwrap_or_default();
                                    self.start_library_effect_drag(
                                        ui, response, target, index, &chain,
                                    );
                                }
                                #[cfg(test)]
                                match effects_catalog::ENTRIES[index].type_id {
                                    daw_core::EQ_TYPE_ID => {
                                        self.effects_bounds.entry = response.rect
                                    }
                                    daw_core::DRIVE_V2_TYPE_ID => {
                                        self.effects_bounds.drive_entry = response.rect
                                    }
                                    daw_core::FILTER_TYPE_ID => {
                                        self.effects_bounds.filter_entry = response.rect
                                    }
                                    daw_core::AUTO_FILTER_TYPE_ID => {
                                        self.effects_bounds.auto_filter_entry = response.rect
                                    }
                                    daw_core::COMPRESSOR_TYPE_ID => {
                                        self.effects_bounds.compressor_entry = response.rect
                                    }
                                    daw_core::OTT_TYPE_ID => {
                                        self.effects_bounds.ott_entry = response.rect
                                    }
                                    daw_core::STEREO_SPREAD_TYPE_ID => {
                                        self.effects_bounds.stereo_spread_entry = response.rect;
                                    }
                                    daw_core::SATURATOR_TYPE_ID => {
                                        self.effects_bounds.saturator_entry = response.rect;
                                    }
                                    daw_core::BITCRUSHER_TYPE_ID => {
                                        self.effects_bounds.bitcrusher_entry = response.rect;
                                    }
                                    daw_core::CHORUS_TYPE_ID => {
                                        self.effects_bounds.chorus_entry = response.rect;
                                    }
                                    daw_core::LOUDNESS_TYPE_ID => {
                                        self.effects_bounds.loudness_entry = response.rect
                                    }
                                    daw_core::AMBIENT_REVERB_TYPE_ID => {
                                        self.effects_bounds.ambient_reverb_entry = response.rect;
                                    }
                                    daw_core::SHIMMER_REVERB_TYPE_ID => {
                                        self.effects_bounds.shimmer_reverb_entry = response.rect;
                                    }
                                    daw_core::PLATE_REVERB_TYPE_ID => {
                                        self.effects_bounds.plate_reverb_entry = response.rect;
                                    }
                                    daw_core::DIRECTION_MIXER_TYPE_ID => {
                                        self.effects_bounds.direction_mixer_entry = response.rect;
                                    }
                                    daw_core::LIMITER_TYPE_ID => {
                                        self.effects_bounds.limiter_entry = response.rect
                                    }
                                    _ => {}
                                }
                            }
                            #[cfg(test)]
                            {
                                self.effects_bounds.library = catalog_rect;
                                self.effects_bounds.header = output.header;
                                for (index, response) in &output.folders {
                                    if let Some(bounds) =
                                        self.effects_bounds.folders.get_mut(*index)
                                    {
                                        *bounds = response.rect;
                                    }
                                }
                            }
                            #[cfg(not(test))]
                            {
                                let _ = output.header;
                            }
                        }
                    },
                );
                if framed {
                    ui.add_space(gap);
                }
            }
            ui.allocate_ui_with_layout(
                Vec2::new(ui.available_width(), upper.height()),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.set_min_height(upper.height());
                    let content_bounds = Rect::from_min_max(ui.max_rect().min, upper.max);
                    let mut content_ui = ui.new_child(
                        egui::UiBuilder::new()
                            .id_salt(("effects-workspace-content", self.view_mode.label()))
                            .max_rect(content_bounds)
                            .layout(egui::Layout::top_down(egui::Align::Min)),
                    );
                    content_ui.set_clip_rect(content_bounds.intersect(ui.clip_rect()));
                    drag::guarded(
                        &mut content_ui,
                        !editor_resize
                            && ((self.effects_drag.as_ref().is_none_or(|drag| !drag.active)
                                && !self.chord_drag_active())
                                || self.view_mode == ViewMode::Instrument),
                        !self.drag_feedback.active(),
                        |ui| match self.view_mode {
                            ViewMode::Instrument => {
                                self.timeline_bounds = Rect::NOTHING;
                                self.lane_bounds.clear();
                                self.file_drop_target = None;
                                self.instrument_workspace(ui);
                            }
                            ViewMode::Timeline => timeline_drop = self.timeline_workspace(ui),
                            #[cfg(test)]
                            ViewMode::Edit => self.edit_view(ui),
                            ViewMode::Mixer => self.mixer(ui),
                        },
                    );
                    #[cfg(test)]
                    {
                        self.effects_bounds.scrollbar = if self.view_mode == ViewMode::Timeline {
                            self.scrollbar_bounds
                        } else {
                            Rect::NOTHING
                        };
                    }
                },
            );
        });
        self.finish_chord_drag(ui);
        if let Some(library) = library {
            library.finish(ui);
        }
        if let Some((destination, transfer)) =
            self.finish_timeline_effect_drag(ui, timeline_drop, allowed)
        {
            self.edit(transfer.edit);
            if self.error.is_none() {
                match destination {
                    EffectTarget::Master => self.select_master(),
                    EffectTarget::Track(track) | EffectTarget::Layer { track, .. }
                        if let Some((parent, _)) = self.session.project.beat_subtrack(track) =>
                    {
                        self.navigate_beat_owner(parent, Some(track), false);
                    }
                    EffectTarget::Track(track) | EffectTarget::Layer { track, .. } => {
                        self.select_track(track, false);
                    }
                }
                transferred_selection = Some(transfer.selected);
            }
        }
        // Workspace controls can change the processing target while content is drawn.
        if self.effects_target() != selected {
            selected = self.effects_target();
            (compact, effects) = self.effects_state(selected);
            original_compact = compact;
            original_effects = effects.clone();
            self.selected_effects.clear();
            self.effects_catalog.clear();
            self.effects_drag = None;
        }
        let reveal = if lane_visible && !editor_visible {
            ui.ctx()
                .data_mut(|data| {
                    data.remove_temp::<Option<(EffectTarget, Id)>>(mixer_effect_focus_id())
                        .flatten()
                })
                .and_then(|(target, id)| (Some(target) == selected).then_some(id))
        } else {
            None
        };
        let focus_transferred = transferred_selection.is_some();
        if let Some(ids) = transferred_selection {
            self.selected_effects = ids.into_iter().collect();
        }
        if let Some(id) = reveal {
            self.select_effect(id, false);
        }
        // An inline transfer can remove track effects while the instrument is drawn.
        // Refresh that source snapshot before painting or committing the bottom chain.
        if let Some(target) = selected
            && let Some((saved, saved_compact)) = self.effect_chain(target)
            && (saved != original_effects || saved_compact != original_compact)
        {
            effects = saved.to_vec();
            compact = saved_compact;
            original_effects = effects.clone();
            original_compact = compact;
        }
        if ui.is_enabled() && !self.timeline_editor_visible() {
            self.apply_timeline_focus(ui.ctx());
        }
        if editor_visible {
            self.timeline_editor_pane(ui, strip, editor_resize);
            if can_resize_editor && self.timeline_editor_visible() {
                self.timeline_editor
                    .show_resize_handle(ui, strip, lower_gap);
            }
        } else if lane_visible {
            let (header, content) = lower_pane::frame(ui, strip, framed);
            self.lower_effects_header(ui, header, selected, &mut effects, &mut compact, allowed);
            let opening_focus = allowed
                && strip.is_positive()
                && std::mem::take(&mut self.effects_lane_focus_requested);
            if opening_focus {
                self.timeline_clips_focused = false;
            }
            if let Some(transfer) = self.effects_lane(
                ui,
                content,
                selected,
                &mut effects,
                compact,
                LaneInteraction {
                    menu_bounds: header.union(content),
                    allowed,
                    request_focus: focus_transferred || opening_focus || reveal.is_some(),
                    reveal,
                },
            ) {
                self.edit(transfer.edit);
                if self.error.is_none() {
                    self.selected_effects = transfer.selected.into_iter().collect();
                    self.instrument_ui.effects_layer = None;
                    self.instrument_ui.track_effects_target = true;
                    (compact, effects) = self.effects_state(selected);
                    original_compact = compact;
                    original_effects = effects.clone();
                }
            }
        }
        if self
            .effects_drag
            .as_ref()
            .is_some_and(|d| matches!(d.target, crate::effects_panel::EffectTarget::Layer { .. }))
            && ui.input(|i| i.pointer.button_released(egui::PointerButton::Primary))
        {
            self.effects_drag = None;
        }
        if let Some(target) = selected
            && (effects != original_effects || compact != original_compact)
        {
            self.edit(target.edit(effects, compact));
        }
        if framed {
            let corners = self.settings.page_frame_corners;
            let main = if catalog_visible {
                page_frame::finish(ui, catalog_rect, corners);
                upper.with_min_x(catalog_rect.right() + gap)
            } else {
                upper
            };
            page_frame::finish(ui, main, corners);
            page_frame::finish(ui, strip, corners);
        }
        #[cfg(test)]
        {
            self.effects_bounds.strip = strip;
            if !lane_visible {
                self.effects_bounds.strip = Rect::NOTHING;
                self.effects_bounds.lane_toolbar = Rect::NOTHING;
                self.effects_bounds.lane_compact = Rect::NOTHING;
                self.effects_bounds.lane_add = Rect::NOTHING;
                self.effects_bounds.lane_close = Rect::NOTHING;
                self.effects_bounds.chain.clear();
                self.effects_bounds.lane_viewport = Rect::NOTHING;
                self.effects_bounds.lane_scroll = 0.0;
            }
        }
    }

    fn lower_effects_header(
        &mut self,
        ui: &mut egui::Ui,
        header: Rect,
        target: Option<EffectTarget>,
        effects: &mut Vec<daw_core::EffectInstance>,
        compact: &mut bool,
        allowed: bool,
    ) {
        let bright = self.effects_keep_brightness(ui.ctx());
        let actions_enabled = allowed && self.effects_menu_available(ui.ctx());
        let mut actions = lower_pane::actions(ui, header, "lower-effects-actions");
        let size = Vec2::splat(icons::TOOLBAR_BUTTON_SIZE);
        let close = drag::guarded(&mut actions, actions_enabled, bright, |ui| {
            icons::borderless_toggle(ui, icons::Lucide::X, "Close Effects Lane", false, size)
        })
        .inner;
        let add_enabled = actions_enabled && target.is_some();
        let add = lower_pane::add_button(
            &mut actions,
            "Add Effect",
            add_enabled,
            bright && target.is_some(),
        );
        let toggle = lane_toolbar::compact_button(
            &mut actions,
            compact,
            (
                allowed
                    && self.effects_drag.as_ref().is_none_or(|drag| !drag.active)
                    && target.is_some(),
                bright && target.is_some(),
            ),
            [
                icons::Lucide::ArrowUpFromLine,
                icons::Lucide::ArrowDownFromLine,
            ],
            ["Expand effects", "Collapse effects"],
        );
        let name = match target {
            Some(EffectTarget::Master) => Some("Master"),
            Some(EffectTarget::Track(id)) => self
                .session
                .project
                .tracks
                .iter()
                .find(|track| track.id == id)
                .map(|track| track.name.as_str())
                .or_else(|| {
                    self.session
                        .project
                        .beat_subtrack(id)
                        .map(|(_, row)| row.name.as_str())
                }),
            _ => None,
        };
        lower_pane::title(
            ui,
            header,
            toggle.rect.left(),
            icons::Lucide::GalleryHorizontal,
            "Effects Lane",
            name,
        );
        self.effect_lane_add_menu(ui, &add, add_enabled, target, effects);
        if close.clicked() {
            self.toggle_view_panel(ViewPanel::EffectsLane, ui.ctx());
        }
        #[cfg(test)]
        {
            self.effects_bounds.lane_toolbar = header;
            self.effects_bounds.lane_compact = toggle.rect;
            self.effects_bounds.lane_add = add.rect;
            self.effects_bounds.lane_close = close.rect;
        }
    }

    pub(super) fn effect_lane_add_menu(
        &mut self,
        ui: &egui::Ui,
        button: &egui::Response,
        enabled: bool,
        target: Option<EffectTarget>,
        effects: &mut Vec<daw_core::EffectInstance>,
    ) {
        if let Some(item) = lower_pane::add_menu(button, enabled, |ui| {
            self.effects_catalog
                .add_menu(ui, |id| self.can_install_external_effect(id))
        }) {
            self.apply_effects_menu_action(item.into(), target, effects, ui.ctx());
        }
    }

    fn effects_lane(
        &mut self,
        ui: &mut egui::Ui,
        content: Rect,
        target: Option<EffectTarget>,
        effects: &mut Vec<daw_core::EffectInstance>,
        compact: bool,
        interaction: LaneInteraction,
    ) -> Option<daw_core::EffectTransfer> {
        let LaneInteraction {
            menu_bounds,
            allowed,
            request_focus,
            reveal,
        } = interaction;
        self.sidechain_context(
            ui.ctx(),
            target.map_or(self.session.project.project_id, |t| match t {
                EffectTarget::Track(id) => id,
                EffectTarget::Layer { track, layer } => {
                    self.session.project.effect_instrument_owner(track, layer)
                }
                EffectTarget::Master => self.session.project.project_id,
            }),
        );
        let beat_output = target.and_then(|target| match target {
            EffectTarget::Track(id) => self
                .session
                .project
                .beat(id)
                .map(|beat| beat.output_settings()),
            _ => None,
        });
        let mut modulation_sources = crate::modulation_panel::sources(target.and_then(|target| {
            match target {
                EffectTarget::Track(id) | EffectTarget::Layer { track: id, .. } => self
                    .session
                    .project
                    .instrument_settings(id)
                    .or(beat_output.as_ref()),
                EffectTarget::Master => None,
            }
        }))
        .into_iter()
        .filter(|s| daw_unit_core::ModulationScope::Shared.accepts(s.scope))
        .collect::<Vec<_>>();
        crate::audio_sidechain::append_sources(&mut modulation_sources, &self.session.project);
        let mut remove = Vec::new();
        let mut slots = Vec::with_capacity(effects.len());
        let mut lane = ui.new_child(
            egui::UiBuilder::new()
                .id_salt(("effects-lane", target))
                .max_rect(content)
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        lane.set_clip_rect(content.intersect(ui.clip_rect()));
        let keyboard_id = lane.id().with("effect-lane-keyboard-focus");
        let keyboard_focus = crate::unit_selection::keyboard_focus(&mut lane, content, keyboard_id);
        if request_focus {
            keyboard_focus.request_focus();
        }
        if request_focus || crate::unit_selection::clicked(&lane, content, allowed) {
            self.instrument_ui.effects_layer = None;
            self.instrument_ui.track_effects_target = true;
        }
        let focused = self.view_mode != ViewMode::Instrument
            || self.instrument_ui.effects_layer.is_none()
            || crate::unit_selection::clicked(&lane, content, allowed);
        if focused {
            self.effects_lane_focus.set(&lane, menu_bounds, true);
            self.effects_lane_focus.set_keyboard_target(keyboard_id);
        }
        let bright = self.effects_keep_brightness(lane.ctx());
        let scrolled = drag::guarded(&mut lane, allowed, bright, |ui| {
            lower_pane::unit_scroll("effect-chain")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    self.scroll_effect_drag(ui);
                    crate::strip_reorder::scroll(ui);
                    let (painted, removed) = self.effect_units(
                        ui,
                        effects,
                        UnitLane {
                            compact,
                            height: content.height(),
                            target,
                            allowed,
                            sources: &modulation_sources,
                        },
                    );
                    slots = painted;
                    remove = removed;
                    if focused
                        && self.effects_lane_visible()
                        && let Some((_, rect)) = self.navigate_effect_selection(ui, &slots, allowed)
                    {
                        ui.scroll_to_rect(rect, None);
                    }
                    if let Some(id) = reveal
                        && let Some((_, rect)) = slots.iter().find(|(slot, _)| *slot == id)
                    {
                        ui.scroll_to_rect(*rect, None);
                    }
                })
        })
        .inner;
        #[cfg(test)]
        {
            self.effects_bounds.chain = slots.clone();
            self.effects_bounds.lane_viewport = scrolled.inner_rect.intersect(content);
            self.effects_bounds.lane_scroll = scrolled.state.offset.x;
        }
        self.effects_lane_menu(ui, menu_bounds, target, effects, &slots, allowed);
        if allowed
            && self.effects_drag.is_none()
            && lane.rect_contains_pointer(scrolled.inner_rect.intersect(content))
            && lane.input(|input| {
                input.focused && input.pointer.button_clicked(egui::PointerButton::Primary)
            })
            && !slots.iter().any(|(_, rect)| {
                lane.rect_contains_pointer(*rect)
                    || lane.rect_contains_pointer(daw_unit_ui::meters::unit_gap_rect(
                        panels::unit_shell_rect(*rect),
                    ))
            })
        {
            self.selected_effects.clear();
            keyboard_focus.request_focus();
            lane.ctx().request_repaint();
        }
        if focused && self.effects_lane_visible() {
            self.effect_selection_shortcuts(&lane, effects, allowed, &keyboard_focus);
        }
        if let Some(target) = target
            && lane.input(|i| i.pointer.latest_pos().is_some_and(|p| content.contains(p)))
        {
            self.retarget_library_effect_drag(target, effects);
        }
        if let Some(target) = target
            && let Some(transfer) = self.finish_cross_effect_drag(
                &lane,
                target,
                &slots,
                scrolled.inner_rect.intersect(content),
                allowed,
            )
        {
            self.effects_lane_focus.set(&lane, menu_bounds, true);
            self.effects_lane_focus.set_keyboard_target(keyboard_id);
            keyboard_focus.request_focus();
            return Some(transfer);
        }
        if self
            .effects_drag
            .as_ref()
            .is_none_or(|d| !matches!(d.target, EffectTarget::Layer { .. }))
        {
            self.finish_effect_drag(
                &lane,
                effects,
                &slots,
                scrolled.inner_rect.intersect(content),
                allowed,
            );
        }

        if !remove.is_empty() {
            effects.retain(|effect| !remove.contains(&effect.id));
        }
        None
    }

    pub(super) fn effects_lane_menu(
        &mut self,
        ui: &egui::Ui,
        bounds: Rect,
        target: Option<EffectTarget>,
        effects: &mut Vec<daw_core::EffectInstance>,
        slots: &[(Id, Rect)],
        allowed: bool,
    ) {
        let allowed = allowed && self.effects_menu_available(ui.ctx());
        let response = ui.interact(
            bounds,
            ui.id().with(("effects-lane-menu", target)),
            Sense::hover(),
        );
        let open = allowed
            && ui.rect_contains_pointer(bounds)
            && ui.input(|input| {
                input.pointer.secondary_clicked()
                    && input
                        .pointer
                        .interact_pos()
                        .is_some_and(|point| !slots.iter().any(|(_, rect)| rect.contains(point)))
            });
        let action = menus::ContextMenu::new(&response)
            .open_memory(if allowed {
                open.then_some(egui::SetOpenCommand::Bool(true))
            } else {
                Some(egui::SetOpenCommand::Bool(false))
            })
            .show(|ui| self.effects_menu_items(ui, target, effects, allowed))
            .and_then(|menu| menu.inner);
        if let Some(action) = action {
            egui::Popup::close_id(ui.ctx(), egui::Popup::default_response_id(&response));
            self.apply_effects_menu_action(action, target, effects, ui.ctx());
        }
    }

    pub fn effects_menu_revision(&self) -> u64 {
        self.effects_catalog.add_menu_revision()
    }

    pub fn effects_menu_folders(&self) -> Vec<EffectsMenuFolder> {
        self.effects_catalog
            .add_menu_folders()
            .map(|(name, external, entries)| EffectsMenuFolder {
                name,
                external,
                items: entries
                    .map(|(name, item)| (name.to_owned(), item.into()))
                    .collect(),
            })
            .collect()
    }

    fn effects_menu_available(&self, ctx: &egui::Context) -> bool {
        self.effects_editing_available(ctx)
            && self.effects_drag.is_none()
            && self.view_panel_enabled(ViewPanel::EffectsLane, ctx)
    }

    pub fn effects_menu_availability(&self, ctx: &egui::Context) -> EffectsMenuAvailability {
        let available = self.effects_menu_available(ctx);
        let target = self.effects_target();
        let add = available && target.is_some();
        EffectsMenuAvailability {
            add,
            add_external: add && self.external_effect_installation_available(),
            set_expansion: available
                && target
                    .and_then(|target| self.effect_chain(target))
                    .is_some_and(|(effects, _)| !effects.is_empty()),
            toggle_lane: available,
            lane_visible: self.effects_lane_visible(),
        }
    }

    fn effects_menu_action_applies(
        &self,
        action: &EffectsMenuAction,
        target: Option<EffectTarget>,
        effects: &[daw_core::EffectInstance],
    ) -> bool {
        match action {
            EffectsMenuAction::AddBuiltin(_) => target.is_some(),
            EffectsMenuAction::AddExternal(id) => {
                target.is_some() && self.can_install_external_effect(id)
            }
            EffectsMenuAction::ExpandAll | EffectsMenuAction::CollapseAll => !effects.is_empty(),
            EffectsMenuAction::ToggleLane => !matches!(target, Some(EffectTarget::Layer { .. })),
        }
    }

    fn effects_menu_action_enabled(&self, action: &EffectsMenuAction, ctx: &egui::Context) -> bool {
        let target = self.effects_target();
        let effects = target
            .and_then(|target| self.effect_chain(target))
            .map_or(&[][..], |(effects, _)| effects);
        self.effects_menu_available(ctx)
            && self.effects_menu_action_applies(action, target, effects)
    }

    fn effects_menu_items(
        &self,
        ui: &mut egui::Ui,
        target: Option<EffectTarget>,
        effects: &[daw_core::EffectInstance],
        allowed: bool,
    ) -> Option<EffectsMenuAction> {
        let mut action = None;
        let bright = self.view_panel_bright(ViewPanel::EffectsLane, ui.ctx());
        drag::guarded(
            ui,
            allowed && target.is_some(),
            bright && target.is_some(),
            |ui| {
                menus::submenu(ui, "Add", |ui| {
                    action = self
                        .effects_catalog
                        .add_menu(ui, |id| self.can_install_external_effect(id))
                        .map(Into::into);
                });
            },
        );
        menus::separator(ui);
        for item in EffectsMenuAction::COMMANDS {
            if item == EffectsMenuAction::ToggleLane {
                if matches!(target, Some(EffectTarget::Layer { .. })) {
                    break;
                }
                menus::separator(ui);
            }
            let applies = self.effects_menu_action_applies(&item, target, effects);
            if drag::guarded(ui, allowed && applies, bright && applies, |ui| {
                ui.add(menus::action_button(
                    item.label(self.effects_lane_visible()),
                ))
            })
            .inner
            .clicked()
            {
                action = Some(item);
            }
        }
        action
    }

    pub(super) fn effects_menu(&mut self, ui: &mut egui::Ui) {
        let target = self.effects_target();
        let effects = target
            .and_then(|target| self.effect_chain(target))
            .map_or(&[][..], |(effects, _)| effects);
        if let Some(action) =
            self.effects_menu_items(ui, target, effects, self.effects_menu_available(ui.ctx()))
        {
            self.perform_effects_menu_action(action, ui.ctx());
            ui.close();
        }
    }

    pub fn perform_effects_menu_action(&mut self, action: EffectsMenuAction, ctx: &egui::Context) {
        if !self.effects_menu_action_enabled(&action, ctx) {
            return;
        }
        let target = self.effects_target();
        let (compact, mut effects) = self.effects_state(target);
        self.apply_effects_menu_action(action, target, &mut effects, ctx);
        if let Some(target) = target
            && self
                .effect_chain(target)
                .is_some_and(|(saved, _)| saved != effects)
        {
            self.edit(target.edit(effects, compact));
        }
    }

    fn apply_effects_menu_action(
        &mut self,
        action: EffectsMenuAction,
        target: Option<EffectTarget>,
        effects: &mut Vec<daw_core::EffectInstance>,
        ctx: &egui::Context,
    ) {
        match action {
            EffectsMenuAction::AddBuiltin(id) => {
                effects.extend(effects_catalog::instantiate(&[id]))
            }
            EffectsMenuAction::AddExternal(id) => {
                if let Some(target) = target {
                    self.install_external_effect(
                        id,
                        target,
                        effects.len(),
                        effects.iter().map(|effect| effect.id).collect(),
                        None,
                    );
                }
            }
            EffectsMenuAction::ExpandAll | EffectsMenuAction::CollapseAll => {
                let collapsed = action == EffectsMenuAction::CollapseAll;
                for effect in effects {
                    if let Some(panel) = effect.unit.collapsed_mut() {
                        *panel = collapsed;
                    }
                }
            }
            EffectsMenuAction::ToggleLane => self.toggle_view_panel(ViewPanel::EffectsLane, ctx),
        }
    }

    pub(super) fn effect_input_meter(&self, ui: &mut egui::Ui, target: EffectTarget, height: f32) {
        let origin = ui.next_widget_position();
        let bounds = Rect::from_center_size(
            Pos2::new(origin.x - panels::UNIT_GAP * 0.5, origin.y + height * 0.5),
            Vec2::new(daw_unit_ui::meters::GAP_METER_THICKNESS, height.min(64.0)),
        );
        if !ui.is_rect_visible(bounds) {
            return;
        }
        let meter = self
            .output
            .as_ref()
            .and_then(|output| output.effect_input_meter(target));
        let (levels, held) = meter.map_or(([0.0; 2], [0.0; 2]), |meter| {
            (meter.levels().map(|(level, _)| level), meter.held_peaks())
        });
        daw_unit_ui::meters::paint_vertical_gap_meter(ui, bounds, levels, held);
        let response = ui.interact(
            bounds,
            ui.id().with(("effects-input", target)),
            Sense::click(),
        );
        meters::reset_on_click(ui, meter, [response.clicked(), false]);
        response.widget_info(|| {
            egui::WidgetInfo::labeled(
                egui::WidgetType::Button,
                ui.is_enabled(),
                "Stereo effect input. Click to reset both channel peaks",
            )
        });
        response.on_hover_text(format!(
            "Input L: {} dBFS · Peak: {} dBFS · R: {} dBFS · Peak: {} dBFS",
            daw_unit_ui::meters::peak_text(levels[0]),
            daw_unit_ui::meters::peak_text(held[0]),
            daw_unit_ui::meters::peak_text(levels[1]),
            daw_unit_ui::meters::peak_text(held[1]),
        ));
    }

    pub(super) fn effect_units(
        &mut self,
        ui: &mut egui::Ui,
        effects: &mut [daw_core::EffectInstance],
        controls: UnitLane<'_>,
    ) -> (Vec<(Id, Rect)>, Vec<Id>) {
        let UnitLane {
            compact,
            height,
            target,
            allowed,
            sources: modulation_sources,
        } = controls;
        let mut slots = Vec::with_capacity(effects.len());
        let mut remove = Vec::new();
        let order: Vec<_> = if let Some(target @ EffectTarget::Layer { .. }) = target {
            self.effect_chain(target).map_or_else(
                || effects.iter().map(|e| e.id).collect(),
                |(effects, _)| effects.iter().map(|e| e.id).collect(),
            )
        } else {
            effects.iter().map(|e| e.id).collect()
        };
        let mut power_actions = Vec::new();
        let mut power_states = if let Some(target @ EffectTarget::Layer { .. }) = target {
            self.effect_chain(target)
                .map_or_else(Vec::new, |(chain, _)| chain.to_vec())
        } else {
            effects.to_vec()
        };
        panels::unit_row(
            ui,
            !matches!(target, Some(EffectTarget::Layer { .. })),
            |ui| {
                if !effects.is_empty()
                    && let Some(target @ (EffectTarget::Track(_) | EffectTarget::Master)) = target
                {
                    self.effect_input_meter(ui, target, panels::unit_height(compact));
                }
                for effect in effects.iter_mut() {
                    let preview = crate::knobs::KnobPreviewScope::new(ui.ctx());
                    let selected_here = match target {
                        Some(EffectTarget::Layer { layer, .. }) => {
                            self.instrument_ui.effects_layer == Some(layer)
                        }
                        _ => self.instrument_ui.effects_layer.is_none(),
                    };
                    let targets = if selected_here {
                        crate::unit_selection::drag_group(&order, &self.selected_effects, effect.id)
                    } else {
                        vec![effect.id]
                    };
                    let supported = effect.unit.enabled_mut().is_some();
                    let menu = crate::unit_power::PowerMenu::new(
                        power_states
                            .iter_mut()
                            .filter(|e| targets.contains(&e.id))
                            .filter_map(|e| e.unit.enabled_mut().copied()),
                    );

                    let mut scope_info = crate::unit_selection::scope_info(
                        selected_here && self.selected_effects.contains(&effect.id),
                    );
                    if slots.is_empty() {
                        scope_info = scope_info.with_tag(panels::SHARED_LEFT_BORDER_TAG);
                    }
                    let unit_scope = egui::UiBuilder::new()
                        .id_salt(effect.id)
                        .ui_stack_info(scope_info);
                    let unit = ui.scope_builder(unit_scope, |ui| {
                        let interactive =
                            self.effects_drag.as_ref().is_none_or(|drag| !drag.active);
                        let (header, power) = ui
                            .add_enabled_ui(interactive, |ui| {
                                let output_level = meters::OutputLevel::linked(
                                    self.output
                                        .as_ref()
                                        .map_or(0.0, |o| o.effect_output_level(effect.id)),
                                    self.output
                                        .as_ref()
                                        .and_then(|o| o.effect_output_meter(effect.id)),
                                );
                                let direction =
                                    if matches!(effect.unit, daw_core::EffectSettings::Expander(_))
                                    {
                                        daw_unit_core::DynamicsDirection::Expander
                                    } else {
                                        daw_unit_core::DynamicsDirection::Compressor
                                    };
                                match &mut effect.unit {
                                    daw_core::EffectSettings::Hosted(settings) => {
                                        let unit = settings.id;
                                        let result = crate::hosted_panel::show(
                                            ui,
                                            settings,
                                            compact,
                                            height,
                                            modulation_sources,
                                            |parameter| {
                                                self.output.as_ref().and_then(|o| {
                                                    o.modulation_snapshot(
                                                        daw_engine::ModulationTarget::Hosted {
                                                            unit,
                                                            parameter,
                                                        },
                                                    )
                                                })
                                            },
                                        );
                                        (result.header, result.power.rect)
                                    }
                                    daw_core::EffectSettings::MultibandCompressor(settings) => {
                                        let (bounds, header) =
                                            crate::multiband_compressor_panel::show(
                                                ui,
                                                settings,
                                                (compact, height),
                                                modulation_sources,
                                                |band| {
                                                    self.output.as_ref().and_then(|o| {
                                                        o.modulation_snapshot(band.map_or(
                                                    daw_engine::ModulationTarget::Effect(effect.id),
                                                    |band| {
                                                        daw_engine::ModulationTarget::EffectBand {
                                                            effect: effect.id,
                                                            band,
                                                        }
                                                    },
                                                ))
                                                    })
                                                },
                                                (effect.id, &mut self.exciter_audition.solos),
                                                output_level,
                                                |band| {
                                                    self.output.as_ref().map_or(0.0.into(), |o| {
                                                        meters::OutputLevel::new(
                                                            o.eq_individual_band_level(
                                                                effect.id, band,
                                                            ),
                                                            o.individual_band_level_peak(
                                                                effect.id, band,
                                                            ),
                                                        )
                                                    })
                                                },
                                                |band| {
                                                    self.output.as_ref().map_or(0.0.into(), |o| {
                                                        meters::GainReduction::from(
                                                            o.multiband_compressor_reduction(
                                                                effect.id, band,
                                                            ),
                                                        )
                                                        .with_peak(
                                                            o.individual_band_peak(effect.id, band),
                                                        )
                                                    })
                                                },
                                                self.output
                                                    .as_ref()
                                                    .and_then(|o| o.effect_spectrum(effect.id)),
                                                |band| {
                                                    self.output.as_ref().map_or((0.0, None), |o| {
                                                        o.compressor_band_curve(effect.id, band)
                                                    })
                                                },
                                            );
                                        if !self.background_media.required
                                            && let (Some(target), Some((band, hz))) =
                                                (target, bounds.crossover_preview)
                                            && let Some(before) =
                                                settings.bands.iter().find(|b| b.id == band)
                                            && before.upper_hz != hz
                                        {
                                            self.graph_preview.offer_compressor(
                                                ui.ctx().cumulative_frame_nr(),
                                                self.session.project.project_id,
                                                target,
                                                effect.id,
                                                before.clone(),
                                                hz,
                                            );
                                        }
                                        if !self.background_media.required
                                            && let (Some(target), Some((band, hz))) =
                                                (target, bounds.threshold_preview)
                                            && let Some(before) =
                                                settings.bands.iter().find(|b| b.id == band)
                                            && before.threshold_db != hz
                                        {
                                            self.graph_preview.offer_compressor_threshold(
                                                ui.ctx().cumulative_frame_nr(),
                                                self.session.project.project_id,
                                                target,
                                                effect.id,
                                                before.clone(),
                                                hz,
                                            );
                                        }
                                        if !self.background_media.required
                                            && let (Some(target), Some((band, parameters))) =
                                                (target, bounds.curve_preview)
                                            && let Some(before) =
                                                settings.bands.iter().find(|b| b.id == band)
                                        {
                                            self.graph_preview.offer_compressor_curve(
                                                ui.ctx().cumulative_frame_nr(),
                                                self.session.project.project_id,
                                                target,
                                                effect.id,
                                                before.clone(),
                                                parameters,
                                            );
                                        }
                                        if bounds.solo_changed
                                            && let Some(output) = &self.output
                                        {
                                            output.set_exciter_solos(&self.exciter_audition.solos);
                                        }
                                        let power = bounds.power;
                                        #[cfg(test)]
                                        self.effects_bounds.multiband_compressor_units.push(bounds);
                                        (header, power)
                                    }
                                    daw_core::EffectSettings::Exciter(settings) => {
                                        let (bounds, header) = crate::exciter_panel::show(
                                            ui,
                                            settings,
                                            (compact, height),
                                            modulation_sources,
                                            |band| {
                                                self.output.as_ref().and_then(|o| {
                                                    o.modulation_snapshot(band.map_or(
                                                    daw_engine::ModulationTarget::Effect(effect.id),
                                                    |band| {
                                                        daw_engine::ModulationTarget::EffectBand {
                                                            effect: effect.id,
                                                            band,
                                                        }
                                                    },
                                                ))
                                                })
                                            },
                                            |band| {
                                                self.output.as_ref().map_or(0.0, |output| {
                                                    output.individual_band_level(effect.id, band)
                                                })
                                            },
                                            (effect.id, &mut self.exciter_audition.solos),
                                            output_level,
                                        );
                                        if bounds.solo_changed
                                            && let Some(output) = &self.output
                                        {
                                            output.set_exciter_solos(&self.exciter_audition.solos);
                                        }
                                        let power = bounds.power;
                                        #[cfg(test)]
                                        self.effects_bounds.exciter_units.push(bounds);
                                        (header, power)
                                    }
                                    daw_core::EffectSettings::MultibandEq(settings) => {
                                        let (bounds, header) =
                                            crate::multiband_eq_panel::show_audition(
                                                ui,
                                                settings,
                                                (compact, height),
                                                modulation_sources,
                                                |band| {
                                                    self.output.as_ref().and_then(|o| {
                                                        o.modulation_snapshot(match band {
                                                    Some(band) => {
                                                        daw_engine::ModulationTarget::EffectBand {
                                                            effect: effect.id,
                                                            band,
                                                        }
                                                    }
                                                    None => daw_engine::ModulationTarget::Effect(
                                                        effect.id,
                                                    ),
                                                })
                                                    })
                                                },
                                                |band| {
                                                    self.output.as_ref().map_or(0.0.into(), |o| {
                                                        meters::OutputLevel::new(
                                                            o.eq_individual_band_level(
                                                                effect.id, band,
                                                            ),
                                                            o.individual_band_level_peak(
                                                                effect.id, band,
                                                            ),
                                                        )
                                                    })
                                                },
                                                output_level,
                                                (effect.id, &mut self.exciter_audition.solos),
                                                self.output
                                                    .as_ref()
                                                    .and_then(|o| o.effect_spectrum(effect.id))
                                                    .or_else(|| {
                                                        Some(daw_unit_core::SpectrumReading {
                                                            sample_rate_hz: self
                                                                .session
                                                                .project
                                                                .sample_rate_hz,
                                                            ..Default::default()
                                                        })
                                                    }),
                                            );
                                        if !self.background_media.required
                                            && let (Some(target), Some(preview)) =
                                                (target, bounds.graph.preview.as_ref())
                                            && let Some(before) =
                                                settings.bands.iter().find(|b| b.id == preview.id)
                                            && before != preview
                                        {
                                            self.graph_preview.offer(
                                                ui.ctx().cumulative_frame_nr(),
                                                self.session.project.project_id,
                                                target,
                                                effect.id,
                                                before.clone(),
                                                preview.clone(),
                                            );
                                        }
                                        if bounds.solo_changed
                                            && let Some(output) = &self.output
                                        {
                                            output.set_exciter_solos(&self.exciter_audition.solos);
                                        }
                                        let power = bounds.power;
                                        #[cfg(test)]
                                        self.effects_bounds.multiband_eq_units.push(bounds);
                                        (header, power)
                                    }
                                    daw_core::EffectSettings::Eq3(settings) => {
                                        let (_bounds, header) = crate::equalizer_panel::show(
                                            ui,
                                            settings,
                                            compact,
                                            height,
                                            self.output.as_ref().map_or([0.0; 3], |output| {
                                                output.eq_band_levels(effect.id)
                                            }),
                                            modulation_sources,
                                            self.output.as_ref().and_then(|o| {
                                                o.modulation_snapshot(
                                                    daw_engine::ModulationTarget::Effect(effect.id),
                                                )
                                            }),
                                            self.output
                                                .as_ref()
                                                .and_then(|o| o.effect_spectrum(effect.id)),
                                        );
                                        if let (Some(target), Some(preview)) =
                                            (target, _bounds.graph.preview.as_ref())
                                        {
                                            self.graph_preview.offer_equalizer(
                                                ui.ctx().cumulative_frame_nr(),
                                                self.session.project.project_id,
                                                target,
                                                effect.id,
                                                settings.clone(),
                                                preview.clone(),
                                            );
                                        }
                                        let power = _bounds.power;
                                        #[cfg(test)]
                                        self.effects_bounds.units.push(_bounds);
                                        (header, power)
                                    }
                                    daw_core::EffectSettings::DriveV2(settings) => {
                                        let (bounds, header) = crate::drive_v2_panel::show(
                                            ui,
                                            settings,
                                            (compact, height),
                                            modulation_sources,
                                            self.output.as_ref().and_then(|o| {
                                                o.modulation_snapshot(
                                                    daw_engine::ModulationTarget::Effect(effect.id),
                                                )
                                            }),
                                            output_level,
                                        );
                                        let power = bounds.power;
                                        #[cfg(test)]
                                        self.effects_bounds.drive_v2_units.push(bounds);
                                        (header, power)
                                    }
                                    daw_core::EffectSettings::Drive(settings) => {
                                        let (_bounds, header) = crate::drive_panel::show(
                                            ui,
                                            settings,
                                            (compact, height),
                                            modulation_sources,
                                            self.output.as_ref().and_then(|o| {
                                                o.modulation_values(
                                                    daw_engine::ModulationTarget::Effect(effect.id),
                                                )
                                            }),
                                            output_level,
                                        );
                                        let power = _bounds.power;
                                        #[cfg(test)]
                                        self.effects_bounds.drive_units.push(_bounds);
                                        (header, power)
                                    }
                                    daw_core::EffectSettings::AutoFilter(settings) => {
                                        let (_bounds, header) = crate::auto_filter_panel::show(
                                            ui,
                                            settings,
                                            (compact, height),
                                            modulation_sources,
                                            self.output.as_ref().and_then(|o| {
                                                o.modulation_snapshot(
                                                    daw_engine::ModulationTarget::Effect(effect.id),
                                                )
                                            }),
                                            self.session.project.sample_rate_hz,
                                            output_level,
                                        );
                                        let power = _bounds.power;
                                        #[cfg(test)]
                                        self.effects_bounds.auto_filter_units.push(_bounds);
                                        (header, power)
                                    }
                                    daw_core::EffectSettings::Filter(settings) => {
                                        let (_bounds, header) =
                                            crate::auto_filter_panel::show_static(
                                                ui,
                                                settings,
                                                (compact, height),
                                                modulation_sources,
                                                self.output.as_ref().and_then(|o| {
                                                    o.modulation_values(
                                                        daw_engine::ModulationTarget::Effect(
                                                            effect.id,
                                                        ),
                                                    )
                                                }),
                                                self.session.project.sample_rate_hz,
                                                output_level,
                                            );
                                        let power = _bounds.power;
                                        #[cfg(test)]
                                        self.effects_bounds.filter_units.push(_bounds);
                                        (header, power)
                                    }
                                    daw_core::EffectSettings::Ott(settings) => {
                                        let gains =
                                            self.output.as_ref().map_or([0.0; 3], |output| {
                                                output.ott_gain_change_db(effect.id)
                                            });
                                        let gains = meters::BandGainChange::new(
                                            gains,
                                            self.output.as_ref().and_then(|output| {
                                                output.ott_gain_change_meter(effect.id)
                                            }),
                                        );
                                        let (_bounds, header) = crate::ott_panel::show(
                                            ui,
                                            settings,
                                            (compact, height),
                                            gains,
                                            modulation_sources,
                                            self.output.as_ref().and_then(|o| {
                                                o.modulation_snapshot(
                                                    daw_engine::ModulationTarget::Effect(effect.id),
                                                )
                                            }),
                                            output_level,
                                        );
                                        let power = _bounds.power;
                                        #[cfg(test)]
                                        self.effects_bounds.ott_units.push(_bounds);
                                        (header, power)
                                    }
                                    daw_core::EffectSettings::Limiter(settings) => {
                                        let reduction =
                                            self.output.as_ref().map_or(0.0, |output| {
                                                output.gain_reduction_db(effect.id)
                                            });
                                        let reduction = meters::GainReduction::new(
                                            reduction,
                                            self.output.as_ref().and_then(|output| {
                                                output.gain_reduction_meter(effect.id)
                                            }),
                                        );
                                        let (_bounds, header) = crate::limiter_panel::show(
                                            ui,
                                            settings,
                                            (compact, height),
                                            reduction,
                                            modulation_sources,
                                            self.output.as_ref().and_then(|o| {
                                                o.modulation_snapshot(
                                                    daw_engine::ModulationTarget::Effect(effect.id),
                                                )
                                            }),
                                            output_level,
                                        );
                                        let power = _bounds.power;
                                        #[cfg(test)]
                                        self.effects_bounds.limiter_units.push(_bounds);
                                        (header, power)
                                    }
                                    daw_core::EffectSettings::StereoSpread(settings) => {
                                        let (bounds, header) = crate::stereo_spread_panel::show(
                                            ui,
                                            settings,
                                            compact,
                                            height,
                                            modulation_sources,
                                            self.output.as_ref().and_then(|o| {
                                                o.modulation_snapshot(
                                                    daw_engine::ModulationTarget::Effect(effect.id),
                                                )
                                            }),
                                        );
                                        let power = bounds.power;
                                        #[cfg(test)]
                                        self.effects_bounds.stereo_spread_units.push(bounds);
                                        (header, power)
                                    }
                                    daw_core::EffectSettings::Saturator(settings) => {
                                        let (bounds, header) = crate::saturator_panel::show(
                                            ui,
                                            settings,
                                            (compact, height),
                                            modulation_sources,
                                            self.output.as_ref().and_then(|o| {
                                                o.modulation_snapshot(
                                                    daw_engine::ModulationTarget::Effect(effect.id),
                                                )
                                            }),
                                            output_level,
                                        );
                                        let power = bounds.power;
                                        #[cfg(test)]
                                        self.effects_bounds.saturator_units.push(bounds);
                                        (header, power)
                                    }
                                    daw_core::EffectSettings::Bitcrusher(settings) => {
                                        let (bounds, header) = crate::bitcrusher_panel::show(
                                            ui,
                                            settings,
                                            (compact, height),
                                            modulation_sources,
                                            self.output.as_ref().and_then(|o| {
                                                o.modulation_snapshot(
                                                    daw_engine::ModulationTarget::Effect(effect.id),
                                                )
                                            }),
                                            output_level,
                                        );
                                        let power = bounds.power;
                                        #[cfg(test)]
                                        self.effects_bounds.bitcrusher_units.push(bounds);
                                        (header, power)
                                    }
                                    daw_core::EffectSettings::TransientShaper(settings) => {
                                        let (header, power) = crate::transient_shaper_panel::show(
                                            ui,
                                            settings,
                                            (compact, height),
                                            modulation_sources,
                                            self.output.as_ref().and_then(|o| {
                                                o.modulation_snapshot(
                                                    daw_engine::ModulationTarget::Effect(effect.id),
                                                )
                                            }),
                                            output_level,
                                        );
                                        (header, power)
                                    }
                                    daw_core::EffectSettings::Chorus(settings) => {
                                        let (bounds, header) = crate::chorus_panel::show(
                                            ui,
                                            settings,
                                            (compact, height),
                                            modulation_sources,
                                            self.output.as_ref().and_then(|o| {
                                                o.modulation_snapshot(
                                                    daw_engine::ModulationTarget::Effect(effect.id),
                                                )
                                            }),
                                            output_level,
                                            self.session.project.tempo_bpm,
                                        );
                                        let power = bounds.power;
                                        #[cfg(test)]
                                        self.effects_bounds.chorus_units.push(bounds);
                                        (header, power)
                                    }
                                    daw_core::EffectSettings::Loudness(settings) => {
                                        let (bounds, header) = crate::loudness_panel::show(
                                            ui,
                                            settings,
                                            (compact, height),
                                            self.output
                                                .as_ref()
                                                .and_then(|o| o.loudness_meter(effect.id)),
                                            output_level,
                                        );
                                        let power = bounds.power;
                                        #[cfg(test)]
                                        self.effects_bounds.loudness_units.push(bounds);
                                        (header, power)
                                    }
                                    daw_core::EffectSettings::AmbientReverb(settings) => {
                                        let (bounds, header) = crate::ambient_reverb_panel::show(
                                            ui,
                                            settings,
                                            (compact, height),
                                            modulation_sources,
                                            self.output.as_ref().and_then(|o| {
                                                o.modulation_snapshot(
                                                    daw_engine::ModulationTarget::Effect(effect.id),
                                                )
                                            }),
                                            output_level,
                                            self.session.project.tempo_bpm,
                                        );
                                        let power = bounds.power;
                                        #[cfg(test)]
                                        self.effects_bounds.ambient_reverb_units.push(bounds);
                                        (header, power)
                                    }
                                    daw_core::EffectSettings::ShimmerReverb(settings) => {
                                        let (bounds, header) = crate::shimmer_reverb_panel::show(
                                            ui,
                                            settings,
                                            (compact, height),
                                            modulation_sources,
                                            self.output.as_ref().and_then(|o| {
                                                o.modulation_snapshot(
                                                    daw_engine::ModulationTarget::Effect(effect.id),
                                                )
                                            }),
                                            output_level,
                                            self.session.project.tempo_bpm,
                                        );
                                        let power = bounds.power;
                                        #[cfg(test)]
                                        self.effects_bounds.shimmer_reverb_units.push(bounds);
                                        (header, power)
                                    }
                                    daw_core::EffectSettings::PlateReverb(settings) => {
                                        let (bounds, header) = crate::plate_reverb_panel::show(
                                            ui,
                                            settings,
                                            (compact, height),
                                            modulation_sources,
                                            self.output.as_ref().and_then(|o| {
                                                o.modulation_snapshot(
                                                    daw_engine::ModulationTarget::Effect(effect.id),
                                                )
                                            }),
                                            output_level,
                                            self.session.project.tempo_bpm,
                                        );
                                        let power = bounds.power;
                                        #[cfg(test)]
                                        self.effects_bounds.plate_reverb_units.push(bounds);
                                        (header, power)
                                    }
                                    daw_core::EffectSettings::DirectionMixer(settings) => {
                                        let (bounds, header) = crate::direction_mixer_panel::show(
                                            ui,
                                            settings,
                                            compact,
                                            height,
                                            modulation_sources,
                                            self.output.as_ref().and_then(|o| {
                                                o.modulation_snapshot(
                                                    daw_engine::ModulationTarget::Effect(effect.id),
                                                )
                                            }),
                                        );
                                        let power = bounds.power;
                                        #[cfg(test)]
                                        self.effects_bounds.direction_mixer_units.push(bounds);
                                        (header, power)
                                    }
                                    daw_core::EffectSettings::Missing { type_id, .. } => {
                                        let response = ui.add(
                                            egui::Label::new(format!(
                                                "Missing effect: {type_id} (bypassed)"
                                            ))
                                            .sense(Sense::click_and_drag()),
                                        );
                                        (response, Rect::NOTHING)
                                    }
                                    daw_core::EffectSettings::HarmonicLift(settings) => {
                                        let reduction =
                                            self.output.as_ref().map_or(0.0, |output| {
                                                output.gain_reduction_db(effect.id)
                                            });
                                        let reduction = meters::GainReduction::new(
                                            reduction,
                                            self.output.as_ref().and_then(|output| {
                                                output.gain_reduction_meter(effect.id)
                                            }),
                                        );
                                        let band_levels = std::array::from_fn(|i| {
                                            let band = settings.bands[i].id;
                                            meters::OutputLevel::new(
                                                self.output.as_ref().map_or(0.0, |o| {
                                                    o.eq_individual_band_level(effect.id, band)
                                                }),
                                                self.output.as_ref().and_then(|o| {
                                                    o.individual_band_level_peak(effect.id, band)
                                                }),
                                            )
                                        });
                                        let (_bounds, header) = crate::harmonic_lift_panel::show(
                                            ui,
                                            settings,
                                            (compact, height),
                                            reduction,
                                            modulation_sources,
                                            |band| {
                                                self.output.as_ref().and_then(|o| {
                                                    o.modulation_snapshot(band.map_or(
                                                    daw_engine::ModulationTarget::Effect(effect.id),
                                                    |band| {
                                                        daw_engine::ModulationTarget::EffectBand {
                                                            effect: effect.id,
                                                            band,
                                                        }
                                                    },
                                                ))
                                                })
                                            },
                                            (output_level, band_levels),
                                        );
                                        let power = _bounds.power;

                                        (header, power)
                                    }
                                    daw_core::EffectSettings::Compressor(settings)
                                    | daw_core::EffectSettings::Expander(settings) => {
                                        let reduction =
                                            self.output.as_ref().map_or(0.0, |output| {
                                                output.gain_reduction_db(effect.id)
                                            });
                                        let reduction = meters::GainReduction::new(
                                            reduction,
                                            self.output.as_ref().and_then(|output| {
                                                output.gain_reduction_meter(effect.id)
                                            }),
                                        );
                                        let (_bounds, header) = crate::compressor_panel::show(
                                            ui,
                                            settings,
                                            (compact, height, direction),
                                            reduction,
                                            modulation_sources,
                                            self.output.as_ref().and_then(|o| {
                                                o.modulation_snapshot(
                                                    daw_engine::ModulationTarget::Effect(effect.id),
                                                )
                                            }),
                                            (
                                                output_level,
                                                self.output.as_ref().map_or(0.0, |o| {
                                                    o.compressor_detector_level(effect.id)
                                                }),
                                                self.output
                                                    .as_ref()
                                                    .and_then(|o| o.compressor_history(effect.id)),
                                            ),
                                        );
                                        if !self.background_media.required
                                            && let (Some(target), Some(parameters)) =
                                                (target, _bounds.graph.preview)
                                            && [settings.threshold_db, settings.ratio] != parameters
                                        {
                                            self.graph_preview.offer_curve(
                                                ui.ctx().cumulative_frame_nr(),
                                                self.session.project.project_id,
                                                target,
                                                effect.id,
                                                settings.clone(),
                                                parameters,
                                            );
                                        }
                                        let power = _bounds.power;
                                        #[cfg(test)]
                                        self.effects_bounds.compressor_units.push(_bounds);
                                        (header, power)
                                    }
                                }
                            })
                            .inner;
                        if allowed && interactive {
                            self.start_effect_drag(ui, &header, power, target, effect.id, &order);
                            crate::menus::ContextMenu::new(
                                &header.clone().on_hover_cursor(egui::CursorIcon::Grab),
                            )
                            .show(|ui| {
                                let bright = self.effects_keep_brightness(ui.ctx());
                                drag::guarded(ui, self.effects_drag.is_none(), bright, |ui| {
                                    crate::unit_power::show_controls(
                                        ui,
                                        supported.then_some(&menu),
                                        effect.unit.collapsed_mut(),
                                    )
                                });
                                if menu.action().is_some() {
                                    crate::unit_power::schedule_focus(ui, &header);
                                }
                                if drag::guarded(ui, self.effects_drag.is_none(), bright, |ui| {
                                    crate::unit_power::remove_item(ui, true)
                                })
                                .inner
                                {
                                    remove.clone_from(&targets);
                                }
                            });
                        }
                    });
                    if preview.has_draft()
                        && let Some(target) = target
                        && let Some(previous) = self
                            .effect_chain(target)
                            .and_then(|(chain, _)| chain.iter().find(|item| item.id == effect.id))
                            .cloned()
                    {
                        let draft = std::mem::replace(effect, previous.clone());
                        self.graph_preview.offer_knob(
                            ui.ctx().cumulative_frame_nr(),
                            crate::graph_preview::Preview::EffectKnob {
                                target,
                                previous: Box::new(previous),
                                draft: Box::new(draft),
                            },
                        );
                    }
                    let rect = unit.response.rect;
                    meters::unit_gap_level(
                        ui,
                        panels::unit_shell_rect(rect),
                        ui.id().with((effect.id, "gap-output")),
                        meters::StereoOutputLevel::new(
                            self.output
                                .as_ref()
                                .map_or([0.0; 2], |o| o.effect_output_levels(effect.id)),
                            self.output
                                .as_ref()
                                .and_then(|o| o.effect_output_meter(effect.id)),
                        ),
                        effect.unit.enabled_mut().copied().unwrap_or(false),
                    );
                    if crate::unit_selection::clicked(
                        ui,
                        rect,
                        allowed && self.effects_drag.as_ref().is_none_or(|drag| !drag.active),
                    ) {
                        let layer = match target {
                            Some(EffectTarget::Layer { layer, .. }) => Some(layer),
                            _ => None,
                        };
                        if self.instrument_ui.effects_layer != layer {
                            self.selected_effects.clear();
                        }
                        self.instrument_ui.effects_layer = layer;
                        self.select_effect(effect.id, ui.input(|input| input.modifiers.shift));
                        ui.ctx().request_repaint();
                        crate::unit_selection::retain_focus(
                            ui,
                            &unit.response,
                            &self.effects_lane_focus,
                        );
                    }
                    if let Some(enable) = menu.action() {
                        power_actions.push((targets, enable));
                    }
                    slots.push((effect.id, rect));
                }
            },
        );
        for (targets, enable) in power_actions {
            if let Some(EffectTarget::Layer { layer, .. }) = target {
                self.instrument_ui
                    .inline_power_actions
                    .push((layer, targets, enable));
            } else {
                for effect in effects.iter_mut().filter(|e| targets.contains(&e.id)) {
                    if let Some(state) = effect.unit.enabled_mut() {
                        *state = enable;
                    }
                }
            }
        }
        (slots, remove)
    }

    pub(super) fn navigate_effect_selection(
        &mut self,
        ui: &egui::Ui,
        slots: &[(Id, Rect)],
        allowed: bool,
    ) -> Option<(Id, Rect)> {
        let order: Vec<_> = slots.iter().map(|(id, _)| *id).collect();
        let next = crate::unit_selection::navigate(
            ui,
            crate::unit_selection::Navigation::Units,
            || {
                allowed
                    && self.effects_drag.is_none()
                    && self.component_drag.is_none()
                    && !self.strip_dragging
                    && !crate::strip_reorder::dragging(ui.ctx())
                    && !self.effects_lane_focus.lost(ui.ctx(), true, false)
            },
            &order,
            &self.selected_effects,
        )?;
        self.select_effect(next, false);
        ui.ctx().request_repaint();
        slots.iter().find(|(id, _)| *id == next).copied()
    }

    pub(super) fn effect_selection_shortcuts(
        &mut self,
        ui: &egui::Ui,
        effects: &mut Vec<daw_core::EffectInstance>,
        allowed: bool,
        keyboard_focus: &egui::Response,
    ) {
        let actions = crate::unit_selection::shortcuts(
            ui,
            &self.effects_lane_focus,
            allowed,
            self.effects_drag.is_some()
                || self.strip_dragging
                || crate::strip_reorder::dragging(ui.ctx()),
        );
        if actions.select_all {
            crate::unit_selection::select_all(
                &mut self.selected_effects,
                effects.iter().map(|e| e.id),
            );
            ui.ctx().request_repaint();
        }
        if actions.delete && !self.selected_effects.is_empty() {
            effects.retain(|effect| !self.selected_effects.contains(&effect.id));
            self.selected_effects.clear();
            // Keep focus on the pane after its focused unit disappears. A held Delete
            // must not fall through to the selected clip in the track overview.
            keyboard_focus.request_focus();
            ui.ctx().request_repaint();
        }
    }
}
