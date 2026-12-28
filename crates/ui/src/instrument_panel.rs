use super::*;
use crate::{
    envelope_panel,
    instrument_workspace::{InstrumentSubview, layer_label},
};
use daw_core::{InstrumentLayerSettings, TrackKind};

const MIX_HEADER_GAP: f32 = theme::TOOLBAR_PADDING as f32;
const MIX_CONTROL_HEIGHT: f32 = panels::unit_control_height();
const MIX_HEADER_HEIGHT: f32 = panels::expanded_unit_shell_height();

fn instrument_mix_knobs(ui: &mut egui::Ui, gain: &mut f32, pan: &mut f32) -> [Rect; 2] {
    [
        knobs::row(ui, gain, knobs::CHOICE_SIZE, knobs::gain_with_markers).rect,
        knobs::row(ui, pan, knobs::CHOICE_SIZE, knobs::pan_with_markers).rect,
    ]
}

fn lane_bounds(ui: &egui::Ui, height: f32) -> Rect {
    Rect::from_min_size(
        ui.next_widget_position(),
        Vec2::new(ui.available_width(), height),
    )
}

pub(super) fn lane_title_panel(ui: &mut egui::Ui, height: f32, title: &str) -> Rect {
    let (panel, _) = ui.allocate_exact_size(
        Vec2::new(panels::UNIT_LEFT_HEADER_WIDTH, height),
        Sense::hover(),
    );
    paint_lane_panel(ui, panel, false);
    panels::ControlPanel::row_right_divider(ui, panel);
    panels::paint_unit_title(
        ui,
        panel.shrink(1.0),
        title,
        theme::palette(ui.ctx()).text,
        true,
    );
    panel
}

fn paint_lane_panel(ui: &egui::Ui, rect: Rect, selected: bool) {
    let fill = if selected {
        theme::selected_track_header_background(ui.ctx())
    } else {
        theme::palette(ui.ctx()).panel
    };
    ui.painter().rect_filled(rect, 0.0, fill);
}

fn layer_mix_menu(
    response: &egui::Response,
    enabled: bool,
    can_delete: bool,
) -> Option<TrackAction> {
    let mut action = None;
    crate::menus::ContextMenu::new(response).show(|ui| {
        if ui
            .add_enabled(enabled, crate::menus::action_button("Duplicate layer"))
            .clicked()
        {
            action = Some(TrackAction::Duplicate);
            ui.close();
        }
        crate::menus::separator(ui);
        if ui
            .add_enabled(
                enabled && can_delete,
                crate::menus::action_button("Delete layer"),
            )
            .clicked()
        {
            action = Some(TrackAction::Delete);
            ui.close();
        }
    });
    action
}

#[derive(Default)]
pub(super) struct InstrumentUi {
    pub(super) track: Option<Id>,
    pub(super) selected_layer: Option<Id>,
    pub(super) layer_page: Option<Id>,
    pub(super) selected_layers: HashSet<Id>,
    pub(super) track_effects_target: bool,
    pub(super) effects_layer: Option<Id>,
    pub(super) inline_power_actions: Vec<(Id, Vec<Id>, bool)>,
    pub(super) inline_effect_removals: Vec<(Id, Id)>,
    pub(super) pending_effect_transfer: Option<(daw_core::EffectTransfer, Id, Rect, egui::Id)>,
    pub(super) effect_slots: Vec<(Id, Id, Rect)>,
    pub(super) selected_components: HashSet<(Id, daw_core::InstrumentComponent)>,
    pub(super) component_refocus: bool,
    pub(super) component_reveal: Option<(Id, daw_core::InstrumentComponent)>,
    pub(super) component_focus: crate::selection_focus::SelectionFocus,
    pub(super) component_viewports: Vec<(Id, Rect)>,
    pub(super) macro_name_edit: Option<crate::macro_panel::NameEdit>,
    drag: Option<LayerDrag>,
    pub(super) oscillator_slots: Vec<(Id, Id, Rect)>,
    pub(super) samplers: Vec<crate::sampler_panel::Bounds>,
    #[cfg(test)]
    pub(super) noises: Vec<crate::noise_panel::Bounds>,
    pub(super) source_drop_rows: Vec<(Id, Rect)>,
    pub(super) component_slots: Vec<(Id, daw_core::InstrumentComponent, Rect)>,
    #[cfg(test)]
    pub(super) macro_bounds: crate::instrument_main::MainBounds,
    #[cfg(test)]
    pub(super) modulation_lane_bounds:
        std::collections::HashMap<Id, crate::instrument_main::MainBounds>,
    #[cfg(test)]
    pub(super) component_bounds: Vec<(Id, daw_core::InstrumentComponent, Rect)>,
    #[cfg(test)]
    pub(super) layer_add_strip: Option<Rect>,
}
struct LayerDrag {
    layer: Id,
    layers: Vec<Id>,
    origin: Pos2,
    focus: egui::Id,
    active: bool,
    order: Vec<Id>,
}
impl InstrumentUi {
    pub(super) fn select_layer(&mut self, layer: Id) {
        self.selected_layer = Some(layer);
        crate::unit_selection::select(&mut self.selected_layers, layer, false);
    }

    pub(super) fn clear_layer_selection(&mut self) {
        self.selected_layer = None;
        self.selected_layers.clear();
    }

    fn reconcile_layers(&mut self, settings: &daw_core::InstrumentSettings) {
        self.selected_layers.retain(|id| {
            settings.bus(*id).is_some() || settings.layers.iter().any(|l| l.id == *id)
        });
        let removed = self.selected_layer.is_some_and(|id| {
            settings.bus(id).is_none() && !settings.layers.iter().any(|l| l.id == id)
        });
        if removed {
            self.selected_layer = None;
        }
        if self.selected_layer.is_none() && (removed || !self.selected_layers.is_empty()) {
            self.selected_layer = settings
                .layers
                .iter()
                .find(|l| self.selected_layers.contains(&l.id))
                .or(settings.layers.first())
                .map(|l| l.id);
        }
        if let Some(primary) = self.selected_layer {
            if settings.bus(primary).is_some() || !self.selected_layers.contains(&primary) {
                self.select_layer(primary);
            } else {
                self.selected_layers.remove(&settings.main.id);
                self.selected_layers.remove(&settings.lfo_lane.id);
                self.selected_layers.remove(&settings.envelope_lane.id);
            }
        }
    }

    pub(super) fn clear_layout(&mut self) {
        self.oscillator_slots.clear();
        self.samplers.clear();
        #[cfg(test)]
        self.noises.clear();
        self.source_drop_rows.clear();
        self.component_slots.clear();
        self.effect_slots.clear();
        self.inline_effect_removals.clear();
        self.inline_power_actions.clear();
        self.component_viewports.clear();
        #[cfg(test)]
        self.component_bounds.clear();
    }
    pub(super) fn cancel(&mut self) {
        self.selected_components.clear();
        self.pending_effect_transfer = None;
        self.component_refocus = false;
        self.component_reveal = None;
        self.component_focus = Default::default();
        self.macro_name_edit = None;
        self.drag = None;
        self.samplers.clear();
        #[cfg(test)]
        self.noises.clear();
    }
    pub(super) fn dragging(&self) -> bool {
        self.drag.as_ref().is_some_and(|drag| drag.active)
    }
    /// Escape belongs to an armed gesture before it crosses the drag threshold.
    pub(super) fn has_layer_gesture(&self) -> bool {
        self.drag.is_some()
    }
    pub(super) fn editing_name(&self) -> bool {
        self.macro_name_edit.is_some()
    }
}

#[cfg(test)]
pub(crate) struct LayerUiBounds {
    pub row: Rect,
    pub label: Rect,
    pub icon: Rect,
    pub name: Rect,
    pub mix_controls: [Rect; 4],
    pub mix_meter: Rect,
    pub collapse: Rect,
    pub toolbar: Rect,
    pub oscillator_panel: Rect,
    pub oscillator_header: Rect,
    pub oscillator_power: Rect,
    pub envelope_panel: Rect,
    pub envelope_header: Rect,
    pub envelope_power: Rect,
    pub oscillators: Vec<Rect>,
    pub source_powers: Vec<Rect>,
    pub envelope_stages: [Rect; 4],
    pub amplitude_panel: Rect,
    pub amplitude_header: Rect,

    pub filter_envelope_panel: Rect,
    pub filter_envelope_header: Rect,
    pub filter_envelope_power: Rect,
    pub filter_envelope_stages: [Rect; 4],
}

impl DawUi {
    fn instrument_lane_header(
        &mut self,
        ui: &mut egui::Ui,
        height: f32,
        icon: icons::Lucide,
        title: &str,
        detail: Option<&str>,
        action: &str,
    ) -> egui::Response {
        let card = lane_bounds(ui, height + lower_pane::chrome_height(true));
        let (header, body) = lower_pane::card(ui, card);
        let mut actions = lower_pane::actions(ui, header, ("instrument-lane-actions", title));
        let add = lower_pane::add_button(
            &mut actions,
            action,
            self.effects_editing_enabled(ui)
                && !self.instrument_ui.has_layer_gesture()
                && self.component_drag.is_none()
                && self.effects_drag.is_none(),
            self.effects_keep_brightness(ui.ctx()),
        );
        lower_pane::title(ui, header, add.rect.left(), icon, title, detail);
        #[cfg(test)]
        self.instrument_catalog_bounds
            .lane_headers
            .push((title.to_owned(), header, add.rect));
        let spacing = ui.spacing().item_spacing.y;
        ui.spacing_mut().item_spacing.y = 0.0;
        ui.advance_cursor_after_rect(Rect::from_min_max(card.min, body.right_top()));
        ui.spacing_mut().item_spacing.y = spacing;
        add
    }

    pub(super) fn append_instrument_layer(&mut self, settings: &mut daw_core::InstrumentSettings) {
        let layer = InstrumentLayerSettings {
            name: layer_label(settings.layers.len()),
            ..Default::default()
        };
        self.instrument_ui.select_layer(layer.id);
        self.instrument_ui.layer_page = Some(layer.id);
        self.instrument_ui.track_effects_target = false;
        settings.layers.push(layer);
    }

    pub(super) fn layers_header(
        &mut self,
        ui: &mut egui::Ui,
        panel: &panels::ControlPanel,
        enabled: bool,
    ) -> egui::InnerResponse<Option<egui::Response>> {
        let add = matches!(
            self.instrument_subview,
            InstrumentSubview::Sources | InstrumentSubview::Effects
        )
        .then_some((
            "Add layer",
            enabled,
            enabled && !self.drag_feedback.active(),
        ));
        self.instrument_lanes_header(ui, panel, "Layers", add)
    }
    pub(super) fn instrument_lanes_header(
        &mut self,
        ui: &mut egui::Ui,
        panel: &panels::ControlPanel,
        title: &str,
        add: Option<(&str, bool, bool)>,
    ) -> egui::InnerResponse<Option<egui::Response>> {
        let header = panel.header(ui, title, |ui| {
            add.map(|(tooltip, enabled, bright)| {
                drag::guarded(ui, enabled && !self.component_drag_active(), bright, |ui| {
                    icons::panel_button(
                        ui,
                        icons::Lucide::Plus,
                        tooltip,
                        true,
                        theme::palette(ui.ctx()).text,
                    )
                })
                .inner
            })
        });
        #[cfg(test)]
        {
            self.midi_editor.instrument_header_bounds = header.response.rect;
            self.midi_editor.add_layer_bounds =
                header.inner.as_ref().map_or(Rect::NOTHING, |add| add.rect);
        }
        header
    }

    pub(super) fn empty_instrument_panel(&mut self, ui: &mut egui::Ui, message: &str) {
        if self.instrument_subview.uses_track_column() {
            egui::Frame::new()
                .inner_margin(egui::Margin {
                    left: theme::TOOLBAR_PADDING,
                    top: theme::TOOLBAR_PADDING,
                    right: 0,
                    bottom: 0,
                })
                .show(ui, |ui| {
                    ui.label(
                        egui::RichText::new(message)
                            .text_style(egui::TextStyle::Small)
                            .color(theme::palette(ui.ctx()).secondary),
                    );
                });
            return;
        }
        let panel = panels::ControlPanel::begin(ui, ui.max_rect());
        ui.spacing_mut().item_spacing.y = -1.0;
        let header = self.layers_header(ui, &panel, false);
        panel.padded_body(ui, |ui| {
            rows::centered(ui, panels::ControlPanel::content_row_height(ui), |ui| {
                ui.label(
                    egui::RichText::new(message)
                        .text_style(egui::TextStyle::Small)
                        .color(theme::palette(ui.ctx()).secondary),
                );
            });
        });
        panel.finish(ui);
        ui.painter().hline(
            ui.max_rect().x_range(),
            header.response.rect.bottom() - 0.5,
            Stroke::new(1.0, theme::palette(ui.ctx()).border),
        );
    }

    pub(super) fn instrument_view(&mut self, ui: &mut egui::Ui) {
        self.instrument_ui.clear_layout();
        #[cfg(test)]
        {
            self.midi_editor.layer_bounds.clear();
            self.midi_editor.add_layer_bounds = Rect::NOTHING;
            self.midi_editor.instrument_header_bounds = Rect::NOTHING;
            self.instrument_ui.modulation_lane_bounds.clear();
            self.instrument_ui.macro_bounds = Default::default();
        }

        if self
            .track_context()
            .and_then(|id| self.session.project.beat(id))
            .is_some()
        {
            self.beat_instrument_view(ui);
            return;
        }
        let Some(track) = self
            .selected_instrument_owner()
            .and_then(|id| self.session.project.instrument_track(id))
        else {
            self.empty_instrument_panel(ui, "Select an instrument track");
            return;
        };
        if track.kind != TrackKind::Midi {
            self.empty_instrument_panel(ui, "Select an instrument track");
            return;
        }
        self.instrument_body(ui, track, false);
    }

    pub(super) fn instrument_body(
        &mut self,
        ui: &mut egui::Ui,
        track: daw_core::Track,
        group: bool,
    ) {
        ui.spacing_mut().item_spacing.y = 0.0;
        let owns_gesture = self
            .component_drag
            .as_ref()
            .is_none_or(|d| d.track == track.id);
        if owns_gesture {
            self.activate_component_drag(ui);
        }
        self.instrument_ui.clear_layout();
        #[cfg(test)]
        {
            self.midi_editor.layer_bounds.clear();
            self.instrument_catalog_bounds.lane_headers.clear();
        }
        let Some(mut settings) = track.instrument.clone() else {
            return;
        };
        if self.instrument_ui.track != Some(track.id) {
            self.instrument_ui.cancel();
            self.instrument_ui.track = Some(track.id);
            self.instrument_ui.layer_page = None;
            self.instrument_ui.effects_layer = None;
            self.instrument_ui.track_effects_target = false;
            self.instrument_ui.selected_layers.clear();
            self.instrument_ui.selected_layer = if self.instrument_subview == InstrumentSubview::All
                || (group
                    && (self.beat_ui.primary != Some(track.id) || self.beat_ui.output_selected))
            {
                None
            } else {
                settings.layers.first().map(|l| l.id)
            };
            self.instrument_catalog.clear();
        }
        self.instrument_ui.reconcile_layers(&settings);
        if self
            .instrument_ui
            .macro_name_edit
            .as_ref()
            .is_some_and(|edit| !edit.available(&settings))
        {
            self.instrument_ui.macro_name_edit = None;
        }
        self.sidechain_context(ui.ctx(), track.id);
        let layer_order: Vec<_> = settings.layers.iter().map(|l| l.id).collect();
        let (modulation_sources, provider_sources) =
            crate::modulation_panel::instrument_sources(&settings, &self.session.project);
        let shared_sources: Vec<_> = track
            .effects
            .iter()
            .chain(settings.layers.iter().flat_map(|l| &l.effects))
            .chain(&settings.main.effects)
            .flat_map(|e| e.unit.modulations())
            .chain(
                settings
                    .provider_destinations()
                    .filter(|(id, _)| {
                        settings
                            .modulation_source(*id)
                            .is_some_and(|s| s.scope == daw_unit_core::ModulationScope::Shared)
                    })
                    .flat_map(|(_, routes)| routes),
            )
            .filter_map(|r| r.source)
            .collect();
        let mut remove_layer = None;
        let mut duplicate_layer = None;
        let subview = self.instrument_subview;
        let overview = subview == InstrumentSubview::All;
        let modulation_rows = overview || subview.is_modulation();
        let full_width_rows = subview.uses_track_column();
        let overview_selection = overview.then(|| {
            (
                self.instrument_ui.selected_layer,
                self.instrument_ui.selected_layers.clone(),
                self.instrument_ui.layer_page,
            )
        });
        // All subviews edit the same instrument snapshot.
        let children_rect = ui.available_rect_before_wrap();
        let column = panels::GroupPanel::bounds(children_rect, TRACK_WIDTH, usize::from(group));
        let layer_header_width = column.width();
        let mut children = ui.new_child(
            egui::UiBuilder::new()
                .id_salt("instrument-group-children")
                .max_rect(Rect::from_min_max(column.min, children_rect.max))
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        children.set_clip_rect(children.max_rect().intersect(ui.clip_rect()));
        let ui = if group { &mut children } else { ui };
        let column_bounds = ui.max_rect();
        let track_column = subview.uses_track_column();
        let control_panel = panels::ControlPanel::with_width(
            ui,
            column_bounds,
            if track_column {
                0.0
            } else {
                layer_header_width
            },
        );
        ui.spacing_mut().item_spacing.y = -1.0;
        let header =
            (!group && !track_column).then(|| self.layers_header(ui, &control_panel, true));
        if header
            .as_ref()
            .and_then(|h| h.inner.as_ref())
            .is_some_and(egui::Response::clicked)
        {
            self.append_instrument_layer(&mut settings);
        }
        let count = settings.layers.len();
        let layer_page = subview == InstrumentSubview::Layer;
        let active_layer = self.visible_instrument_layer(&settings);
        let mut split_amplitude = None;
        let mut add_component = None;
        let mut reorder_rows = Vec::new();
        let mut lane_rows = Vec::new();
        let preview = crate::knobs::KnobPreviewScope::new(ui.ctx());
        let scroll = egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .id_salt(("instrument-layers", track.id, subview))
            .show(ui, |ui| {
                egui::Frame::new()
                    .inner_margin(if full_width_rows { 8 } else { 0 })
                    .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.spacing_mut().item_spacing.y = if full_width_rows { 8.0 } else { -1.0 };
                    if self.instrument_ui.dragging()
                        || self.component_drag.as_ref().is_some_and(|drag| drag.active)
                        || self.effects_drag.as_ref().is_some_and(|drag| drag.active)
                    {
                        self.scroll_layer_drag(ui);
                    }
                    if overview {
                        remove_layer = self.instrument_mix_overview(ui, track.id, &mut settings);
                    }
                    let mut render_bus = |app: &mut Self, ui: &mut egui::Ui, bus: &mut daw_core::InstrumentBusSettings, kind| {
                        let height = panels::unit_height(!full_width_rows && bus.collapsed);
                        if full_width_rows {
                            let (title, icon, label, type_id) = match kind {
                                Some(daw_core::ModulationLaneKind::Lfo) => ("LFOs", icons::Lucide::AudioWaveform, "Add LFO", "daw.lfo"),
                                Some(daw_core::ModulationLaneKind::Envelope) => ("Envelopes", icons::Lucide::Spline, "Add Envelope", "daw.envelope"),
                                None => ("Macros", icons::Lucide::Gauge, "Add Macro", daw_core::instrument_catalog::MACRO_TYPE),
                            };
                            let add = app.instrument_lane_header(ui, height, icon, title, None, label);
                            let clicked = if kind.is_some() {
                                lower_pane::add_menu(&add, add.enabled(), |ui| {
                                    ui.add(menus::action_button(label.trim_start_matches("Add "))).clicked().then_some(())
                                }).is_some()
                            } else {
                                add.clicked()
                            };
                            if clicked {
                                add_component = Some((bus.id, type_id));
                            }
                        }
                        let rect = lane_bounds(ui, height);
                        app.instrument_main(
                            ui,
                            track.id,
                            bus,
                            crate::instrument_main::LaneRow {
                                rect,
                                kind,
                                top_divider: !full_width_rows && (!track_column || !lane_rows.is_empty()),
                                shared_sources: &shared_sources,
                            },
                            &modulation_sources,
                            &provider_sources,
                        );
                        lane_rows.push((bus.id, rect));
                    };
                    if subview == InstrumentSubview::Lfos || subview.combined_modulation() {
                        render_bus(self, ui, &mut settings.lfo_lane, Some(daw_core::ModulationLaneKind::Lfo));
                    }
                    if subview == InstrumentSubview::Envelopes || subview.combined_modulation() {
                        render_bus(self, ui, &mut settings.envelope_lane, Some(daw_core::ModulationLaneKind::Envelope));
                    }
                    if subview.shows(daw_core::InstrumentComponent::Macros) {
                        render_bus(self, ui, &mut settings.main, None);
                    }
                    let layer_rows: Vec<_> = if layer_page {
                        settings.layers.iter().position(|layer| Some(layer.id) == active_layer)
                            .into_iter().flat_map(|index| [
                                (index, InstrumentSubview::Sources),
                                (index, InstrumentSubview::Effects),
                            ]).collect()
                    } else if subview.is_modulation() && full_width_rows {
                        Vec::new()
                    } else {
                        (0..settings.layers.len()).map(|index| (index, subview)).collect()
                    };
                    for (index, subview) in layer_rows {
                        let owner = settings.layers[index].id;
                        let available_components = instrument_catalog::ENTRIES.iter().filter(|entry| {
                            entry.provider_lane.is_none()
                                && (!entry.midi_only || track.kind == TrackKind::Midi)
                                && entry.can_add(&settings, owner)
                        }).collect::<Vec<_>>();
                        let layer = &mut settings.layers[index];
                        let layer_label = layer_label(index);
                        let units: Vec<_> = layer.visible_units().into_iter().filter(|unit| subview.shows(*unit)
                            || (layer_page && subview == InstrumentSubview::Sources
                                && matches!(unit, daw_core::InstrumentComponent::Macros
                                    | daw_core::InstrumentComponent::Lfo(_)
                                    | daw_core::InstrumentComponent::Envelope(_))))
                            .collect();
                        if modulation_rows && units.is_empty() {
                            continue;
                        }
                        let show_mix = !layer_page && !modulation_rows;
                        ui.scope_builder(egui::UiBuilder::new().id_salt((track.id, layer.id, subview)).ui_stack_info(
                            egui::UiStackInfo::default().with_tag(panels::SHARED_LEFT_BORDER_TAG)
                        ), |ui| {
                            // Use one presentation snapshot for the entire frame.
                            let compact = !overview && layer.collapsed;
                            let height = panels::unit_height(compact);
                            if full_width_rows {
                                let name = if layer.name.is_empty() { &layer_label } else { &layer.name };
                                if overview {
                                    let add = self.instrument_lane_header(ui, height, icons::Lucide::Gauge, name, None, "Add Macro");
                                    if add.clicked() {
                                        layer.macro_module.add();
                                    }
                                } else if subview == InstrumentSubview::Effects {
                                    let add = self.instrument_lane_header(ui, height, icons::Lucide::GalleryHorizontal, "Layer Effects", Some(name), "Add Effect");
                                    self.effect_lane_add_menu(ui, &add, add.enabled(), Some(daw_core::EffectChainTarget::Layer { track: track.id, layer: owner }), &mut layer.effects);
                                } else {
                                    let add = self.instrument_lane_header(ui, height, icons::Lucide::Layers, "Layer", Some(name), "Add Component");
                                    if let Some(entry) = lower_pane::add_menu(&add, add.enabled(), |ui| {
                                        let mut chosen = None;
                                        for category in daw_core::instrument_catalog::Category::ALL {
                                            let entries: Vec<_> = available_components.iter().copied()
                                                .filter(|entry| entry.category == category).collect();
                                            if !entries.is_empty() {
                                                menus::submenu(ui, category.name(), |ui| {
                                                    for entry in entries {
                                                        if ui.add(menus::action_button(entry.name)).clicked() {
                                                            chosen = Some(entry.type_id);
                                                        }
                                                    }
                                                });
                                            }
                                        }
                                        chosen
                                    }) {
                                        add_component = Some((owner, entry));
                                    }
                                }
                            }
                            let mut layer_click_allowed = false;
                            let row = ui
                                .add_enabled_ui(self.component_drag.as_ref().is_none_or(|d| !d.active), |ui| {
                                    ui.horizontal_top(|ui| {
                                        ui.spacing_mut().item_spacing.x = 0.0;
                                        ui.spacing_mut().item_spacing.y = 0.0;
                                        let selected = self.instrument_ui.selected_layers.contains(&layer.id);
                                        let lane = Rect::from_min_size(ui.next_widget_position(), Vec2::new(ui.available_width(), height));
                                        if selected && show_mix {
                                            ui.painter().rect_filled(lane, 0.0, theme::selected_track_background(ui.ctx()));
                                        }
                                        let toolbar = if full_width_rows { Rect::NOTHING } else { lane_toolbar::bounds(lane) };
                                        let collapse_bounds = if full_width_rows { Rect::NOTHING } else {
                                            let collapse = lane_toolbar::show(
                                            ui, toolbar, &mut layer.collapsed,
                                            (!self.instrument_ui.has_layer_gesture() && !self.instrument_ui.editing_name()
                            && self.editing_enabled() && ui.input(|input| input.focused),
                            !self.drag_feedback.active() && !self.instrument_ui.editing_name()
                            && self.edit_environment_available() && ui.input(|input| input.focused)),
                                            [icons::Lucide::ArrowDownFromLine, icons::Lucide::ArrowUpFromLine],
                                            ["Expand layer", "Collapse layer"],
                                            );
                                            if collapse.clicked() { ui.ctx().request_repaint(); }
                                            collapse.rect
                                        };
                                        let (label, response) = if show_mix {
                                            let panel = ui.allocate_exact_size(
                                                Vec2::new(layer_header_width, height),
                                                Sense::click_and_drag(),
                                            );
                                            paint_lane_panel(ui, panel.0, selected);
                                            (panel.0, Some(panel.1))
                                        } else if full_width_rows {
                                            (lane, None)
                                        } else {
                                            let title = match subview {
                                                InstrumentSubview::Effects => "Effects",
                                                InstrumentSubview::Sources => "Layer",
                                                _ => &layer_label,
                                            };
                                            (lane_title_panel(ui, height, title), None)
                                        };
                                        let mut controls = (Rect::NOTHING, Rect::NOTHING);
                                        let mut mixing_bounds = [Rect::NOTHING; 4];
                                        if let Some(response) = response {
                                        let mut header_ui = ui.new_child(
                                            egui::UiBuilder::new()
                                                .max_rect(Rect::from_min_size(
                                                    label.min + Vec2::splat(7.0),
                                                    Vec2::new(
                                                        label.width() - 14.0,
                                                        toolbars::CONTROL_HEIGHT
                                                            + 4.0
                                                            + knobs::SIZE,
                                                    ),
                                                ))
                                                .layout(egui::Layout::top_down(egui::Align::Min)),
                                        );
                                        header_ui.spacing_mut().item_spacing = Vec2::new(6.0, 4.0);
                                        let mixing_enabled = !self.instrument_ui.dragging()
                                            && !self.instrument_ui.editing_name();
                                        let meter_bounds = Rect::from_min_size(Pos2::new(header_ui.max_rect().right() - (meters::STEREO_WIDTH - meters::SCALE_WIDTH), header_ui.max_rect().top()), Vec2::new(meters::STEREO_WIDTH - meters::SCALE_WIDTH, ROW_HEIGHT - 14.0));
                                        let (levels, held) = self.output.as_ref().and_then(|o| o.layer_meter(track.id, layer.id)).map_or(([(0.0, false); 2], [0.0; 2]), |m| (m.levels(), m.held_peaks()));
                                        let cleared = meters::stereo_panel_held(&mut header_ui, ROW_HEIGHT - 14.0, levels, held, |header_ui| {
                                        let header = rows::centered(
                                            header_ui,
                                            toolbars::CONTROL_HEIGHT,
                                            |ui| {
                                                let name_width = (ui.available_width()
                                                    - icons::HEADER_ICON_WIDTH
                                                    - ui.spacing().item_spacing.x)
                                                    .max(1.0);
                                                let icon = icons::header_icon(ui, icons::Lucide::AudioWaveform, Sense::click_and_drag());
                                                icon.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Image, ui.is_enabled(), "Instrument layer"));
                                                if !layer_page && !subview.is_modulation() {
                                                    self.start_layer_drag(ui, &icon, layer.id);
                                                    icon.clone().on_hover_text("Move layer").on_hover_cursor(egui::CursorIcon::Grab);
                                                }
                                                let name = ui
                                                    .allocate_ui_with_layout(
                                                        Vec2::new(
                                                            name_width,
                                                            toolbars::CONTROL_HEIGHT,
                                                        ),
                                                        egui::Layout::left_to_right(
                                                            egui::Align::Center,
                                                        ),
                                                        |ui| {
                                                            // Short names must still reserve the full name column.
                                                            ui.set_min_width(name_width);
                                                            self.layer_header_label(ui, layer.id, &layer_label, !layer_page)
                                                        },
                                                    )
                                                    .inner;
                                                (icon.rect, name)
                                            },
                                        )
                                        .inner;
                                        let (mixing, toggles) = header_ui
                                            .add_enabled_ui(mixing_enabled, |ui| {
                                                mix_controls::header_row(
                                                    ui,
                                                    &mut layer.gain_db,
                                                    &mut layer.pan,
                                                    &mut layer.muted,
                                                    &mut layer.soloed,
                                                    ["Mute layer", "Solo layer within this instrument"],
                                                )
                                            })
                                            .inner;
                                        controls = (header.0, header.1);
                                        mixing_bounds = [
                                            toggles[0].rect,
                                            toggles[1].rect,
                                            mixing.bounds[0],
                                            mixing.bounds[1],
                                        ];
                                        });
                                        meters::reset_on_click(ui, self.output.as_ref().and_then(|o| o.layer_meter(track.id, layer.id)), cleared);
                                        // Click-only buttons can pass a drag to the background. Exclude
                                        // controls at the press origin, even when the pointer leaves them.
                                        let control_press = ui.input(|input| {
                                            input.pointer.press_origin().or(input.pointer.interact_pos()).is_some_and(|point| {
                                                collapse_bounds.contains(point)
                                                    || meter_bounds.contains(point)
                                                    || mixing_bounds
                                                        .iter()
                                                        .any(|rect| rect.contains(point))
                                            })
                                        });
                                        layer_click_allowed = !control_press;
                                        if !control_press && !layer_page {
                                            self.start_layer_drag(ui, &response, layer.id);
                                        }
                                        response.widget_info(|| {
                                            egui::WidgetInfo::selected(
                                                egui::WidgetType::Button,
                                                ui.is_enabled(),
                                                self.instrument_ui.selected_layer == Some(layer.id),
                                                format!("Select {layer_label}"),
                                            )
                                        });
                                        let response =
                                            response.on_hover_cursor(egui::CursorIcon::Grab);
                                        match layer_mix_menu(&response, mixing_enabled, count > 1) {
                                            Some(TrackAction::Duplicate) => duplicate_layer = Some(layer.id),
                                            Some(TrackAction::Delete) => remove_layer = Some(layer.id),
                                            _ => {}
                                        }
                                        }
                                        #[cfg(test)]
                                        let mut amplitude_bounds = (Rect::NOTHING, Rect::NOTHING);
                                        let mut oscillator_panel = None;
                                        let mut oscillator_header = Rect::NOTHING;
                                        let mut oscillator_power = Rect::NOTHING;
                                        let mut envelope_header = Rect::NOTHING;
                                        let mut envelope_power = Rect::NOTHING;
                                        let mut envelope_stages = [Rect::NOTHING; 4];
                                        let mut envelope_rect = Rect::NOTHING;
                                        #[cfg(test)]
                                        let mut filter_envelope = (
                                            Rect::NOTHING,
                                            Rect::NOTHING,
                                            Rect::NOTHING,
                                            [Rect::NOTHING; 4],
                                        );

                                        let components = lower_pane::unit_scroll(("layer-units", subview))
                                            .max_width(((if full_width_rows { lane.right() } else { toolbar.left() }) - ui.next_widget_position().x).max(0.0))
                                            .auto_shrink([false, true])
                                            .show(ui, |ui| {
                                                if self.component_drag.as_ref().is_some_and(|d|d.active) { drag::scroll_drag(ui, drag::Axis::Horizontal, 360.0, self.edit_environment_available(), Rect::from_x_y_ranges(ui.clip_rect().x_range(), label.y_range())); }
                                                self.scroll_effect_drag(ui);
                                                crate::strip_reorder::scroll(ui);
                                                panels::unit_row(ui, true, |ui| {
                                                        if subview == InstrumentSubview::Effects && !layer.effects.is_empty() {
                                                            self.effect_input_meter(ui, daw_core::EffectChainTarget::Layer { track: track.id, layer: owner }, height);
                                                        }
                                                        if (!layer_page || subview == InstrumentSubview::Sources)
                                                            && (subview != InstrumentSubview::Sources || layer.oscillators.is_empty()) {
                                                            #[cfg(test)] {
                                                                self.midi_editor.oscillator_bounds.clear();
                                                                self.midi_editor.oscillator_strip_bounds.clear();
            self.midi_editor.oscillator_controls.clear();
            self.midi_editor.oscillator_output_cents_bounds = Rect::NOTHING;
            self.midi_editor.oscillator_glide_bounds = Rect::NOTHING;
            self.midi_editor.oscillator_glide_strip_bounds = Rect::NOTHING;
                                                                self.midi_editor.oscillator_power_bounds.clear();
                                                                self.midi_editor.oscillator_panel_bounds = Rect::NOTHING;
                                                            }
                                                        }
                                                        let mut removals = Vec::new();
                                                        for &component in &units {
                                                            let selected = self.instrument_ui.selected_components.iter()
                                                                .filter(|(id, _)| *id == layer.id)
                                                                .map(|(_, component)| *component).collect();
                                                            let targets = crate::unit_selection::drag_group(
                                                                &units, &selected, component,
                                                            );
                                                            let menu = crate::unit_power::PowerMenu::new(
                                                                targets.iter().filter_map(|c| crate::unit_power::layer_enabled(layer, *c).copied()),
                                                            );
                                                            let rect = ui.scope_builder(menu.scope(component, selected.contains(&component)), |ui| match component {
                                                                daw_core::InstrumentComponent::Effect(id) => {
                                                                    let effect=layer.effects.iter_mut().find(|e|e.id==id).unwrap();
                                                                    Some(self.inline_layer_effect(ui,track.id,layer.id,effect,(height,compact),&modulation_sources))
                                                                }
                                                                daw_core::InstrumentComponent::Hosted => {
                                                                    let result = if let Some(settings) = layer.hosted.as_mut().and_then(daw_core::HostedSource::settings_mut) {
                                                                        let unit = settings.id;
                                                                        crate::hosted_panel::show(ui, settings, compact, height, &modulation_sources,|parameter|self.output.as_ref().and_then(|o|o.modulation_snapshot(daw_engine::ModulationTarget::Hosted {unit,parameter})))
                                                                    } else {
                                                                        crate::hosted_panel::missing(ui,compact,height)
                                                                    };
                                                                    self.start_installed_component_drag(ui, &result.header, &[result.power.rect], track.id, layer.id, component);
                                                                    let mut replacement = None;
                                                                    let power = crate::unit_power::PowerMenu::from_ui(ui);
                                                                    let remove = crate::menus::ContextMenu::new(&result.header).show(|ui| {
                                                                        let hosted = layer.hosted.as_mut().and_then(daw_core::HostedSource::settings_mut);
                                                                        crate::unit_power::show_controls(ui, power.as_ref().filter(|_| hosted.is_some()), hosted.map(|settings| &mut settings.collapsed));
                                                                        replacement = crate::unit_power::replace_source_item(ui, "hosted");
                                                                        crate::unit_power::remove_item(ui, true)
                                                                    }).is_some_and(|menu| menu.inner);
                                                                    if power.as_ref().is_some_and(|menu| menu.action().is_some()) {
                                                                        crate::unit_power::schedule_focus(ui, &result.header);
                                                                    }
                                                                    if remove {
                                                                        layer.remove_components(&[component]);
                                                                    }
                                                                    if let Some(source) = replacement {
                                                                        daw_core::instrument_catalog::replace_layer_source(layer, source);
                                                                    }
                                                                    Some(result.response.rect)
                                                                }
                                                                daw_core::InstrumentComponent::Noise => Some(self.noise_unit(ui, track.id, layer, &modulation_sources, height, compact)),
                                                                daw_core::InstrumentComponent::Sampler => Some(self.sampler_unit(ui, &track, layer, &modulation_sources, height, compact)),
                                                                daw_core::InstrumentComponent::Oscillators => {
                                                                    let (rect, header, power) = self.oscillator_unit(ui, track.id, layer, height, compact, &modulation_sources);
                                                                    oscillator_panel = Some(rect);
                                                                    oscillator_header = header;
                                                                    oscillator_power = power;
                                                                    Some(rect)
                                                                }
                                                                daw_core::InstrumentComponent::Envelope(id) => {
                                                                    let index = layer.envelopes.iter().position(|e| e.id == id).unwrap();
                                                                    let instance = &mut layer.envelopes[index];
                                                                    let shared_only = shared_sources.contains(&daw_core::ModulationSourceId { layer: layer.id, unit: id });
                                                                    envelope_panel::unit(ui, instance, index + 1, shared_only, height, compact, envelope_panel::Controls { sources: provider_sources.iter().find(|(id, _)| id.layer == layer.id && id.unit == instance.id).map_or(&[], |(_, sources)| sources.as_slice()), live: self.output.as_ref().and_then(|o| o.modulation_snapshot(daw_engine::ModulationTarget::Envelope { track: track.id, layer: layer.id, unit: instance.id })) }).map(|unit| {
                                                                        self.offer_envelope_preview(ui, track.id, layer.id, instance, unit.inner.as_ref());
                                                                        self.start_installed_component_drag(ui, &unit.header, &[unit.power.rect], track.id, layer.id, component);
                                                                        let rect = unit.response.rect;
                                                                        if index == 0 {
                                                                            envelope_rect = rect;
                                                                            envelope_header = unit.header.rect;
                                                                            envelope_power = unit.power.rect;
                                                                            envelope_stages = unit.inner.as_ref().map_or([Rect::NOTHING; 4], |body| body.stages);
                                                                        }
                                                                        #[cfg(test)] if index == 1 {
                                                                            filter_envelope = (rect, unit.header.rect, unit.power.rect, unit.inner.as_ref().map_or([Rect::NOTHING; 4], |body| body.stages));
                                                                        }
                                                                        rect
                                                                    })
                                                                }
                                                                daw_core::InstrumentComponent::Lfo(id) => {
                                                                    let index = layer.lfos.iter().position(|l| l.id == id).unwrap();
                                                                    crate::lfo_panel::unit(ui, &mut layer.lfos[index], index + 1, height, compact, crate::lfo_panel::Controls {
                                                                        sources: provider_sources.iter().find(|(source, _)| source.layer == layer.id && source.unit == id).map_or(&[], |(_, sources)| sources.as_slice()),
                                                                        tempo: self.session.project.tempo_bpm,
                                                                        live: self.output.as_ref().and_then(|o| o.modulation_values(daw_engine::ModulationTarget::Lfo { track: track.id, layer: layer.id, unit: id })).map(|v| [v[0], v[1]]),
                                                                    }).map(|unit| {
                                                                        self.start_installed_component_drag(ui, &unit.header, &[unit.power.rect], track.id, layer.id, component);
                                                                        unit.response.rect
                                                                    })
                                                                }
                                                                daw_core::InstrumentComponent::Macros => {
                                                                    let live: Vec<_> = layer.macro_module.controls.iter().filter_map(|c|
                                                                        self.output.as_ref().and_then(|o| o.modulation_values(daw_engine::ModulationTarget::Macro { track: track.id, layer: layer.id, unit: c.id })).map(|v| (c.id, v[0]))).collect();
                                                                    crate::macro_panel::unit(ui, &mut layer.macro_module, height, compact, crate::macro_panel::Controls {
                                                                        layer: layer.id, sources: &modulation_sources, available: &provider_sources, live: &live,
                                                                        name_edit: &mut self.instrument_ui.macro_name_edit, always_visible: false,
                                                                    }).map(|unit| {
                                                                        self.start_installed_component_drag(ui, &unit.header, &[unit.power.rect], track.id, layer.id, component);
                                                                        unit.response.rect
                                                                    })
                                                                }
                                                                daw_core::InstrumentComponent::Amplitude => {
                                                                    let target = if layer.amplitude.contour.is_some() {
                                                                        daw_engine::ModulationTarget::AmplitudeEnvelope { track: track.id, layer: layer.id }
                                                                    } else {
                                                                        daw_engine::ModulationTarget::Amplitude { track: track.id, layer: layer.id }
                                                                    };
                                                                    crate::amplitude_panel::unit(ui, &mut layer.amplitude, &modulation_sources, height, compact,
                                                                        self.output.as_ref().and_then(|o| o.modulation_snapshot(target)),
                                                                        owns_gesture && track.kind == daw_core::TrackKind::Midi && self.effects_editing_enabled(ui) && !self.component_drag_active())
                                                                        .map(|result| {
                                                                            let unit = result.panel;
                                                                            if result.split {
                                                                                split_amplitude = Some(layer.id);
                                                                            }
                                                                            self.start_installed_component_drag(ui, &unit.header, &[unit.power.rect], track.id, layer.id, component);
                                                                            if let (Some(before), Some(settings)) = (layer.amplitude.contour, unit.inner.as_ref().and_then(Option::as_ref).and_then(|body| body.preview)) {
                                                                                self.graph_preview.offer_envelope(ui.ctx().cumulative_frame_nr(), crate::graph_preview::EnvelopePreview {
                                                                                    project: self.session.project.project_id,
                                                                                    track: track.id,
                                                                                    owner: crate::graph_preview::EnvelopeOwner::Amplitude(layer.id),
                                                                                    before,
                                                                                    settings,
                                                                                });
                                                                            }
                                                                            #[cfg(test)] { amplitude_bounds = (unit.response.rect, unit.header.rect); }
                                                                            unit.response.rect
                                                                        })
                                                                }
                                                                daw_core::InstrumentComponent::Oscillator(_) => None,
                                                            }).inner;
                                                            if let Some(rect) = rect {
                                                                self.component_output_meter(ui, track.id, layer, component, rect);
                                                            }
                                                            if menu.removing() {
                                                                removals.extend(targets.iter().copied());
                                                            }
                                                            if let Some(enable) = menu.action() {
                                                                for target in targets {
                                                                    if let Some(state) = crate::unit_power::layer_enabled(layer, target) { *state = enable; }
                                                                }
                                                            }
                                                            if let Some(rect) = rect
 && !matches!(component, daw_core::InstrumentComponent::Effect(_)) {
 self.register_component_slot(ui, layer.id, component, rect);
 }
                                                        }
                                                        if !removals.is_empty() {
                                                            layer.remove_components(&removals);
                                                        }
                                                        if subview == InstrumentSubview::Effects && self.effect_drag_active() {ui.allocate_exact_size(Vec2::new(midi_editor::UNIT_STRIP_WIDTH,height),Sense::hover());}

                                                    });
                                            });
                                        let viewport = Rect::from_min_size(components.inner_rect.min, Vec2::new(components.inner_rect.width(), height)).intersect(components.inner_rect).intersect(ui.clip_rect());
                                        if subview == InstrumentSubview::Effects {
                                            self.effects_lane_menu(ui, lane, Some(daw_core::EffectChainTarget::Layer { track: track.id, layer: layer.id }), &mut layer.effects,
                                                &self.instrument_ui.effect_slots.iter().filter(|(id, _, _)| *id == layer.id).map(|(_, id, rect)| (*id, *rect)).collect::<Vec<_>>(), self.effects_editing_enabled(ui));
                                            self.finish_inline_layer_effects(ui, track.id, crate::layer_effects::InlineEffects { id: layer.id, effects: &mut layer.effects }, viewport);
                                        }
                                        if !layer_page || subview == InstrumentSubview::Sources {
                                            self.instrument_ui.component_viewports.push((layer.id,viewport));
                                        }
                                        ui.advance_cursor_after_rect(if full_width_rows { lane } else { toolbar });
                                        #[cfg(test)]
                                        {
                                            if !layer_page || subview == InstrumentSubview::Sources {
                                                self.midi_editor.envelope_panel_bounds = envelope_rect;
                                                self.midi_editor.envelope_stage_bounds = envelope_stages;
                                                if oscillator_panel.is_none() {
                                                    self.midi_editor.add_oscillator_bounds = Rect::NOTHING;
                                                }
                                            }
                                            if !overview && (!layer_page || subview == InstrumentSubview::Sources) {
                                            self.midi_editor.layer_bounds.insert(
                                                layer.id,
                                                LayerUiBounds {
                                                    row: label,
                                                    label,
                                                    icon: controls.0,
                                                    name: controls.1,
                                                    mix_controls: mixing_bounds,
                                                    mix_meter: Rect::NOTHING,
                                                    collapse: collapse_bounds,
                                                    toolbar,
                                                    oscillator_panel: oscillator_panel
                                                        .unwrap_or(Rect::NOTHING),
                                                    oscillator_header,
                                                    oscillator_power,
                                                    envelope_panel: envelope_rect,
                                                    envelope_header,
                                                    envelope_power,
                                                    oscillators: self
                                                        .midi_editor
                                                        .oscillator_bounds
                                                        .clone(),
                                                    source_powers: self
                                                        .midi_editor
                                                        .oscillator_power_bounds
                                                        .clone(),
                                                    envelope_stages,
                                                    amplitude_panel: amplitude_bounds.0,
                                                    amplitude_header: amplitude_bounds.1,
                                                    filter_envelope_panel: filter_envelope.0,
                                                    filter_envelope_header: filter_envelope.1,
                                                    filter_envelope_power: filter_envelope.2,
                                                    filter_envelope_stages: filter_envelope.3,
                                                },
                                            );
                                            }
                                        }
                                        #[cfg(not(test))]
                                        {
                                            let _ = (
                                                envelope_stages,
                                                controls,
                                                mixing_bounds,
                                                oscillator_header,
                                                oscillator_power,
                                                envelope_header,
                                                envelope_power,
                                            );
                                        }
                                    })
                                })
                                .inner;
                            let selection_allowed = ui.is_enabled()
                                && self.component_drag.is_none()
                                && !self.instrument_ui.editing_name()
                                && self.edit_environment_available();
                            let row_rect = row.response.rect;
                            let bounds = row_rect.intersect(ui.clip_rect());
                            if selection_allowed && ui.input(|input| {
                                input.focused && !input.modifiers.shift
                                    && input.pointer.button_pressed(egui::PointerButton::Primary)
                                    && input.pointer.press_origin().is_some_and(|p| {
                                        bounds.contains(p) && (show_mix || p.x >= row_rect.left() + panels::UNIT_LEFT_HEADER_WIDTH)
                                    })
                            }) {
                                if !self.instrument_ui.selected_layers.contains(&layer.id) {
                                    self.instrument_ui.select_layer(layer.id);
                                } else {
                                    self.instrument_ui.selected_layer = Some(layer.id);
                                }
                                self.instrument_ui.track_effects_target = false;
                            }
                            let selection_width = layer_header_width;
                            let header_bounds = bounds.intersect(Rect::from_min_max(bounds.min, Pos2::new(row_rect.left() + selection_width, bounds.bottom())));
                            if crate::unit_selection::clicked(ui, header_bounds, selection_allowed && layer_click_allowed && !self.instrument_ui.dragging()) {
                                let toggle = ui.input(|i| i.modifiers.shift);
                                self.instrument_ui.selected_layers.remove(&settings.main.id);
                                self.instrument_ui.selected_layers.remove(&settings.lfo_lane.id);
                                self.instrument_ui.selected_layers.remove(&settings.envelope_lane.id);
                                crate::unit_selection::select(&mut self.instrument_ui.selected_layers, layer.id, toggle);
                                self.instrument_ui.selected_layer = if self.instrument_ui.selected_layers.contains(&layer.id) {
                                    Some(layer.id)
                                } else {
                                    layer_order.iter().copied().find(|id| self.instrument_ui.selected_layers.contains(id))
                                };
                                self.instrument_ui.track_effects_target = false;
                                ui.ctx().request_repaint();
                            }
                            let top_divider = !track_column || !lane_rows.is_empty() || !reorder_rows.is_empty();
                            if !layer_page || subview == InstrumentSubview::Sources {
                                reorder_rows.push((layer.id, row_rect));
                            } else {
                                lane_rows.push((layer.id, row_rect));
                            }
                            if !full_width_rows {
                                panels::ControlPanel::row_dividers(ui, row_rect, top_divider, false);
                            }
                            #[cfg(test)]
                            if !overview && (!layer_page || subview == InstrumentSubview::Sources) {
                                self.midi_editor
                                    .layer_bounds
                                    .get_mut(&layer.id)
                                    .unwrap()
                                    .row = row_rect;
                            }
                        });
                    }
                    // Each following row paints the shared edge above it. Close the final row.
                    let last = reorder_rows.last().into_iter().chain(lane_rows.last())
                        .max_by(|(_, a), (_, b)| a.bottom().total_cmp(&b.bottom()));
                    if !full_width_rows && let Some((_, row)) = last {
                        panels::ControlPanel::row_dividers(ui, *row, false, true);
                    }
                });
            });
        if let Some((owner, type_id)) = add_component {
            instrument_catalog::add_components(&mut settings, owner, &[type_id]);
        }
        if matches!(
            subview,
            InstrumentSubview::Sources | InstrumentSubview::Layer
        ) {
            self.instrument_ui.source_drop_rows = reorder_rows
                .iter()
                .map(|(id, rect)| (*id, rect.intersect(scroll.inner_rect)))
                .collect();
        }
        let reorder_viewport = lane_rows.first().map_or(scroll.inner_rect, |(_, row)| {
            Rect::from_min_max(
                scroll.inner_rect.min,
                Pos2::new(
                    scroll.inner_rect.right(),
                    scroll.inner_rect.bottom().min(row.top()),
                ),
            )
        });
        let layer_rows: Vec<_> = reorder_rows
            .iter()
            .chain(lane_rows.iter().filter(|_| !layer_page))
            .map(|(id, rect)| {
                (
                    *id,
                    (if full_width_rows {
                        *rect
                    } else {
                        Rect::from_min_max(rect.min, lane_toolbar::bounds(*rect).left_bottom())
                    })
                    .intersect(scroll.inner_rect),
                )
            })
            .collect();
        control_panel.finish(ui);
        if group {
            panels::ControlPanel::row_left_divider(ui, column, ui.clip_rect());
        }
        // Fixed chrome must paint after scrolling rows, which share its boundary pixel.
        if let Some(header) = header {
            ui.painter().hline(
                ui.max_rect().x_range(),
                header.response.rect.bottom() - 0.5,
                Stroke::new(1.0, theme::palette(ui.ctx()).border),
            );
        }
        #[cfg(test)]
        if !overview {
            self.instrument_catalog_bounds.layer_viewport = scroll.inner_rect;
            self.instrument_catalog_bounds.layer_scroll = scroll.state.offset.y;
        }
        if owns_gesture
            && self.finish_instrument_components(
                ui,
                track.id,
                &mut settings,
                &layer_rows,
                scroll.inner_rect,
            )
        {
            return;
        }
        let previous_layer_selection = overview_selection.unwrap_or_else(|| {
            (
                self.instrument_ui.selected_layer,
                self.instrument_ui.selected_layers.clone(),
                self.instrument_ui.layer_page,
            )
        });
        if !layer_page && !modulation_rows {
            self.layer_reorder(
                ui,
                &mut settings,
                &reorder_rows,
                reorder_viewport,
                drag::Axis::Vertical,
            );
        }
        if let Some(layer) = split_amplitude {
            settings.split_amplitude_envelope(layer);
        }
        if let Some(layer) = duplicate_layer {
            self.copy_layer(&mut settings, layer);
        }
        if preview.has_draft() {
            if let Some(previous) = self.session.project.instrument_snapshot(track.id) {
                self.graph_preview.offer_knob(
                    ui.ctx().cumulative_frame_nr(),
                    crate::graph_preview::Preview::InstrumentKnob {
                        track: track.id,
                        previous: Box::new(previous),
                        draft: Box::new(settings),
                    },
                );
            }
        } else {
            self.commit_instrument_panel(&track, settings, previous_layer_selection, remove_layer);
        }
    }

    fn instrument_mix_overview(
        &mut self,
        ui: &mut egui::Ui,
        track: Id,
        settings: &mut daw_core::InstrumentSettings,
    ) -> Option<Id> {
        let order: Vec<_> = settings.layers.iter().map(|layer| layer.id).collect();
        let mut open_layer = None;
        let mut menu_action = None;
        let add = self.instrument_lane_header(
            ui,
            panels::unit_height(false),
            icons::Lucide::Layers,
            "Layers",
            None,
            "Add Layer",
        );
        let mut add_layer = add.clicked();
        let scroll = lower_pane::unit_scroll(("instrument-mix", track))
            .auto_shrink([false, true])
            .show(ui, |ui| {
                let drag_area = Rect::from_min_size(
                    Pos2::new(
                        ui.clip_rect().left(),
                        ui.next_widget_position().y + panels::UNIT_VERTICAL_MARGIN,
                    ),
                    Vec2::new(ui.clip_rect().width(), MIX_HEADER_HEIGHT),
                )
                .intersect(ui.clip_rect());
                if self.instrument_ui.dragging() {
                    drag::scroll_drag(
                        ui,
                        drag::Axis::Horizontal,
                        240.0,
                        self.edit_environment_available(),
                        drag_area,
                    );
                }
                egui::Frame::new()
                    .inner_margin(egui::Margin::symmetric(
                        0,
                        panels::UNIT_VERTICAL_MARGIN as i8,
                    ))
                    .show(ui, |ui| {
                        panels::unit_row(ui, true, |ui| {
                            ui.spacing_mut().item_spacing.x = 0.0;
                            panels::unit_group_header(ui, MIX_HEADER_HEIGHT, "Layers");
                            let body_start = ui.next_widget_position();
                            let backing = ui.painter().add(egui::Shape::Noop);
                            let edge = daw_unit_ui::layout::UNIT_STRIP_GAP * 0.5;
                            ui.add_space(edge);
                            let enabled = !self.component_drag_active()
                                && !self.instrument_ui.editing_name()
                                && self.edit_environment_available()
                                && ui.input(|input| input.focused);
                            let rows = settings
                                .layers
                                .iter_mut()
                                .enumerate()
                                .map(|(index, layer)| {
                                    let (header, action, open) = ui
                                        .push_id(layer.id, |ui| {
                                            ui.add_enabled_ui(enabled, |ui| {
                                                self.instrument_mix_header(
                                                    ui, track, layer, index, &order,
                                                )
                                            })
                                            .inner
                                        })
                                        .inner;
                                    if let Some(action) = action {
                                        menu_action = Some((layer.id, action));
                                    }
                                    if open {
                                        open_layer = Some(layer.id);
                                    }
                                    (layer.id, header)
                                })
                                .collect::<Vec<_>>();
                            self.navigate_layers(ui, &rows, enabled);
                            let add = drag::guarded(
                                ui,
                                enabled
                                    && !self.instrument_ui.dragging()
                                    && !self.effect_drag_active(),
                                self.effects_keep_brightness(ui.ctx()),
                                |ui| {
                                    panels::unit_add_strip(ui, MIX_CONTROL_HEIGHT, "Add layer")
                                        .inner
                                },
                            )
                            .inner;
                            add_layer |= add.clicked();
                            #[cfg(test)]
                            {
                                self.instrument_ui.layer_add_strip = Some(add.rect);
                            }
                            let output = &mut settings.main;
                            ui.add_space(edge);
                            panels::unit_strip(
                                ui,
                                MIX_CONTROL_HEIGHT,
                                egui::UiBuilder::new().id_salt(output.id),
                                |ui| {
                                    ui.spacing_mut().item_spacing.y = MIX_HEADER_GAP;
                                    meters::horizontal_stereo_held(
                                        ui,
                                        ui.min_rect().width(),
                                        self.output
                                            .as_ref()
                                            .and_then(|out| out.layer_meter(track, output.id)),
                                    );
                                    instrument_mix_knobs(ui, &mut output.gain_db, &mut output.pan);
                                    daw_unit_ui::rows::unit_footer(
                                        ui,
                                        icons::COMPACT_BUTTON_SIZE,
                                        |ui| {
                                            daw_unit_ui::rows::unit_label(ui, "Output");
                                        },
                                    );
                                },
                            );
                            ui.add_space(edge);
                            let body_end =
                                Pos2::new(ui.next_widget_position().x, add.rect.bottom());
                            ui.painter().set(
                                backing,
                                egui::Shape::rect_filled(
                                    Rect::from_min_max(body_start, body_end),
                                    0.0,
                                    theme::unit_separator(ui.ctx()),
                                ),
                            );
                            panels::unit_group_end(ui, MIX_HEADER_HEIGHT);
                            rows
                        })
                        .inner
                    })
                    .inner
            });
        #[cfg(test)]
        {
            self.instrument_catalog_bounds.layer_viewport = scroll.inner_rect;
            self.instrument_catalog_bounds.layer_scroll = scroll.state.offset.x;
        }
        let mut remove = None;
        if let Some((layer, action)) = menu_action {
            match action {
                TrackAction::Duplicate => self.copy_layer(settings, layer),
                TrackAction::Delete => remove = Some(layer),
                _ => {}
            }
        }
        if add_layer {
            self.append_instrument_layer(settings);
        } else if let Some(layer) = open_layer {
            self.set_instrument_subview(InstrumentSubview::Layer, ui.ctx());
            self.instrument_ui.select_layer(layer);
            self.instrument_ui.layer_page = Some(layer);
            self.instrument_ui.track_effects_target = false;
        } else if let Some((_, first)) = scroll.inner.first() {
            let viewport = Rect::from_x_y_ranges(scroll.inner_rect.x_range(), first.y_range())
                .intersect(scroll.inner_rect);
            self.layer_reorder(
                ui,
                settings,
                &scroll.inner,
                viewport,
                drag::Axis::Horizontal,
            );
        }
        remove
    }

    fn instrument_mix_header(
        &mut self,
        ui: &mut egui::Ui,
        track: Id,
        layer: &mut InstrumentLayerSettings,
        index: usize,
        order: &[Id],
    ) -> (Rect, Option<TrackAction>, bool) {
        let selected = self.instrument_ui.selected_layers.contains(&layer.id);
        let mixing_enabled = !self.instrument_ui.dragging();
        let label = layer_label(index);
        let strip = ui.scope_builder(
            egui::UiBuilder::new().sense(Sense::click_and_drag()),
            |ui| {
                panels::unit_strip(ui, MIX_CONTROL_HEIGHT, egui::UiBuilder::new(), |ui| {
                    ui.spacing_mut().item_spacing.y = MIX_HEADER_GAP;
                    let content = ui.min_rect();
                    let (meter, gain, pan, [mute, solo], title) = ui
                        .add_enabled_ui(mixing_enabled, |ui| {
                            let meter = meters::horizontal_stereo_held(
                                ui,
                                content.width(),
                                self.output
                                    .as_ref()
                                    .and_then(|out| out.layer_meter(track, layer.id)),
                            )
                            .rect;
                            let [gain, pan] =
                                instrument_mix_knobs(ui, &mut layer.gain_db, &mut layer.pan);
                            let footer_top = ui.min_rect().top() + MIX_CONTROL_HEIGHT
                                - icons::COMPACT_BUTTON_SIZE;
                            ui.add_space((footer_top - ui.next_widget_position().y).max(0.0));
                            let size = icons::COMPACT_BUTTON_SIZE;
                            let (buttons, title) = rows::left_aligned(ui, size, |ui| {
                                let start = ui.next_widget_position();
                                let width = 2.0 * size + rows::GROUP_DIVIDER_WIDTH;
                                ui.add_space((ui.available_width() - width).max(0.0));
                                let buttons = mix_controls::mute_solo_with_size(
                                    ui,
                                    &mut layer.muted,
                                    &mut layer.soloed,
                                    ["Mute layer", "Solo layer within this instrument"],
                                    size,
                                )
                                .map(|button| button.rect);
                                let title = Rect::from_min_max(
                                    Pos2::new(start.x, buttons[0].top()),
                                    Pos2::new(
                                        buttons[0].left() - MIX_HEADER_GAP,
                                        buttons[0].bottom(),
                                    ),
                                );
                                (buttons, title)
                            })
                            .inner;
                            (meter, gain, pan, buttons, title)
                        })
                        .inner;
                    ui.painter_at(title).text(
                        title.left_center(),
                        egui::Align2::LEFT_CENTER,
                        format!("L{}", index + 1),
                        crate::fonts::semibold(panels::HEADER_FONT_SIZE),
                        theme::palette(ui.ctx()).text,
                    );
                    (meter, gain, pan, mute, solo, title)
                })
                .inner
                .inner
            },
        );
        let (meter, gain, pan, mute, solo, title) = strip.inner;
        let header = strip.response;
        let rect = header.rect;
        #[cfg(not(test))]
        let _ = title;
        let controls = [mute, solo, gain, pan];
        let control_press = ui.input(|input| {
            input
                .pointer
                .press_origin()
                .or(input.pointer.interact_pos())
                .is_some_and(|point| {
                    meter.contains(point) || controls.iter().any(|rect| rect.contains(point))
                })
        });
        let header = header.on_hover_cursor(egui::CursorIcon::Grab);
        header.widget_info(|| {
            egui::WidgetInfo::selected(egui::WidgetType::Button, ui.is_enabled(), selected, &label)
        });
        let mut open = false;
        if ui.is_enabled() && !control_press {
            self.start_layer_drag(ui, &header, layer.id);
            if header.clicked() && mixing_enabled {
                crate::unit_selection::focus_navigation(
                    ui,
                    &header,
                    crate::unit_selection::Navigation::Layers,
                );
                open = header.double_clicked();
                let toggle = !open && ui.input(|input| input.modifiers.shift);
                crate::unit_selection::select(
                    &mut self.instrument_ui.selected_layers,
                    layer.id,
                    toggle,
                );
                self.instrument_ui.selected_layer =
                    if self.instrument_ui.selected_layers.contains(&layer.id) {
                        Some(layer.id)
                    } else {
                        order
                            .iter()
                            .copied()
                            .find(|id| self.instrument_ui.selected_layers.contains(id))
                    };
                self.instrument_ui.track_effects_target = false;
            }
        }
        let action = layer_mix_menu(&header, ui.is_enabled() && mixing_enabled, order.len() > 1);
        #[cfg(test)]
        self.midi_editor.layer_bounds.insert(
            layer.id,
            LayerUiBounds {
                row: rect,
                label: rect,
                name: title,
                icon: Rect::NOTHING,
                mix_controls: controls,
                mix_meter: meter,
                collapse: Rect::NOTHING,
                toolbar: Rect::NOTHING,
                oscillator_panel: Rect::NOTHING,
                oscillator_header: Rect::NOTHING,
                oscillator_power: Rect::NOTHING,
                envelope_panel: Rect::NOTHING,
                envelope_header: Rect::NOTHING,
                envelope_power: Rect::NOTHING,
                oscillators: Vec::new(),
                source_powers: Vec::new(),
                envelope_stages: [Rect::NOTHING; 4],
                amplitude_panel: Rect::NOTHING,
                amplitude_header: Rect::NOTHING,
                filter_envelope_panel: Rect::NOTHING,
                filter_envelope_header: Rect::NOTHING,
                filter_envelope_power: Rect::NOTHING,
                filter_envelope_stages: [Rect::NOTHING; 4],
            },
        );
        (rect, action, open)
    }

    fn copy_layer(&mut self, settings: &mut daw_core::InstrumentSettings, layer: Id) {
        let Some(index) = settings
            .layers
            .iter()
            .position(|entry| entry.id == layer && entry.can_duplicate_hosted())
        else {
            return;
        };
        let copy = InstrumentLayerSettings::duplicate_group(&[&settings.layers[index]])
            .pop()
            .unwrap();
        self.instrument_ui.layer_page = Some(copy.id);
        self.instrument_ui.select_layer(copy.id);
        self.instrument_ui.track_effects_target = false;
        settings.layers.insert(index + 1, copy);
    }

    pub(super) fn perform_layer_tab_action(&mut self, layer: Id, action: TrackAction) {
        let Some(track) = self
            .selected_instrument_owner()
            .and_then(|owner| self.session.project.instrument_track(owner))
        else {
            return;
        };
        let Some(mut settings) = track.instrument.clone() else {
            return;
        };
        let can_delete = settings.layers.len() > 1;
        let Some(target) = settings.layers.iter_mut().find(|entry| entry.id == layer) else {
            return;
        };
        let selection = (
            self.instrument_ui.selected_layer,
            self.instrument_ui.selected_layers.clone(),
            self.instrument_ui.layer_page,
        );
        let mut remove = None;
        match action {
            TrackAction::Duplicate => self.copy_layer(&mut settings, layer),
            TrackAction::Mute => target.muted = !target.muted,
            TrackAction::Solo => target.soloed = !target.soloed,
            TrackAction::Delete if can_delete => remove = Some(layer),
            _ => return,
        }
        if action == TrackAction::Duplicate && self.instrument_subview.is_modulation() {
            // A copy selected from a layer tab opens that layer's page.
            self.instrument_subview = InstrumentSubview::Layer;
        }
        self.commit_instrument_panel(&track, settings, selection, remove);
    }

    /// Finish all installed/library gestures even when a beat group hides its child rows.
    pub(super) fn finish_instrument_components(
        &mut self,
        ui: &mut egui::Ui,
        track: Id,
        settings: &mut daw_core::InstrumentSettings,
        rows: &[(Id, Rect)],
        viewport: Rect,
    ) -> bool {
        if self
            .component_drag
            .as_ref()
            .is_some_and(|d| d.track != track)
        {
            return false;
        }
        if let Some((transfer, owner, bounds, focus)) =
            self.instrument_ui.pending_effect_transfer.take()
        {
            self.edit(transfer.edit);
            if self.error.is_none() {
                self.selected_effects = transfer.selected.into_iter().collect();
                self.instrument_ui.effects_layer = Some(owner);
                self.instrument_ui.select_layer(owner);
                self.instrument_ui.track_effects_target = false;
                self.effects_lane_focus.set(ui, bounds, true);
                ui.ctx().memory_mut(|m| m.request_focus(focus));
            }
            ui.ctx().request_repaint();
            return true;
        }
        self.component_selection(ui, track, settings);
        if let Some((edit, selected)) =
            self.finish_component_drag(ui, track, settings, rows, viewport)
        {
            self.edit(edit);
            if self.error.is_none()
                && let Some(owner) = self.instrument_ui.selected_layer
            {
                self.instrument_ui.selected_components =
                    selected.into_iter().map(|c| (owner, c)).collect();
                self.instrument_ui.component_refocus = true;
            }
            return true;
        }
        false
    }
    fn commit_instrument_panel(
        &mut self,
        track: &daw_core::Track,
        mut settings: daw_core::InstrumentSettings,
        previous_layer_selection: (Option<Id>, HashSet<Id>, Option<Id>),
        remove_layer: Option<Id>,
    ) {
        let mut edits = Vec::new();
        for layer in &mut settings.layers {
            if let Some(previous) = track
                .instrument
                .as_ref()
                .and_then(|i| i.layers.iter().find(|l| l.id == layer.id))
                && layer.effects != previous.effects
            {
                let effects = std::mem::replace(&mut layer.effects, previous.effects.clone());
                edits.push(Edit::SetLayerEffects {
                    track_id: track.id,
                    layer_id: layer.id,
                    effects,
                    compact: layer.collapsed,
                });
            }
        }
        if Some(&settings) != track.instrument.as_ref() {
            edits.insert(
                0,
                Edit::SetInstrument {
                    track_id: track.id,
                    instrument: Some(settings),
                },
            );
        }
        if let Some(layer) = remove_layer {
            edits.push(Edit::RemoveInstrumentLayers {
                track_id: track.id,
                layers: vec![layer],
            });
        }
        if !edits.is_empty() {
            self.edit(Edit::Batch(edits));
            if self.job.is_some() {
                // PreparedEdit owns the intended selection until its layers are published.
                // Keep live IDs while waiting so failure/cancellation needs no rollback.
                (
                    self.instrument_ui.selected_layer,
                    self.instrument_ui.selected_layers,
                    self.instrument_ui.layer_page,
                ) = previous_layer_selection;
            }
        }
    }

    fn layer_header_label(
        &mut self,
        ui: &mut egui::Ui,
        layer: Id,
        label: &str,
        can_drag: bool,
    ) -> Rect {
        let response = ui
            .add(
                egui::Label::new(
                    egui::RichText::new(label)
                        .font(crate::fonts::semibold(rows::NAME_FONT_SIZE))
                        .color(theme::palette(ui.ctx()).text),
                )
                .truncate()
                .sense(Sense::click_and_drag()),
            )
            .on_hover_text(label)
            .on_hover_cursor(egui::CursorIcon::Grab);
        if can_drag {
            self.start_layer_drag(ui, &response, layer);
        }
        response.rect
    }

    pub(super) fn start_layer_drag(&mut self, ui: &egui::Ui, response: &egui::Response, layer: Id) {
        if !self.instrument_subview.is_modulation()
            && self.instrument_ui.drag.is_none()
            && self.edit_environment_available()
            && !self.instrument_ui.editing_name()
            && let Some(origin) = drag::press_origin(ui, response)
        {
            response.request_focus();
            let order: Vec<_> = self
                .instrument_ui
                .track
                .and_then(|owner| self.session.project.instrument_settings(owner))
                .map_or_else(Vec::new, |i| i.layers.iter().map(|l| l.id).collect());
            let layers = crate::unit_selection::drag_group(
                &order,
                &self.instrument_ui.selected_layers,
                layer,
            );
            self.instrument_ui.drag = Some(LayerDrag {
                layer,
                layers,
                origin,
                focus: response.id,
                active: false,
                order,
            });
        }
    }

    pub(super) fn reorder_layer_tabs(
        &mut self,
        ui: &egui::Ui,
        rows: &[(Id, Rect)],
        viewport: Rect,
    ) {
        if !self.instrument_ui.has_layer_gesture() || rows.is_empty() {
            return;
        }
        let Some(track_id) = self.selected_instrument_owner() else {
            return;
        };
        let Some(mut settings) = self.session.project.instrument_snapshot(track_id) else {
            return;
        };
        let selection = (
            self.instrument_ui.selected_layer,
            self.instrument_ui.selected_layers.clone(),
            self.instrument_ui.layer_page,
        );
        self.layer_reorder(ui, &mut settings, rows, viewport, drag::Axis::Horizontal);
        if self.session.project.instrument_settings(track_id) != Some(&settings) {
            self.instrument_ui.layer_page = self.instrument_ui.selected_layer;
            self.edit(Edit::SetInstrument {
                track_id,
                instrument: Some(settings),
            });
            if self.job.is_some() {
                (
                    self.instrument_ui.selected_layer,
                    self.instrument_ui.selected_layers,
                    self.instrument_ui.layer_page,
                ) = selection;
            }
        }
    }

    fn layer_reorder(
        &mut self,
        ui: &egui::Ui,
        settings: &mut daw_core::InstrumentSettings,
        rows: &[(Id, Rect)],
        viewport: Rect,
        axis: drag::Axis,
    ) {
        let Some(gesture) = self.instrument_ui.drag.as_ref() else {
            return;
        };
        if drag::cancelled(ui)
            || !self.edit_environment_available()
            || !settings
                .layers
                .iter()
                .map(|l| l.id)
                .eq(gesture.order.iter().copied())
        {
            self.instrument_ui.drag = None;
            return;
        }
        if !gesture.active && !drag::crossed_threshold(ui, gesture.origin) {
            if !ui.input(|i| i.pointer.primary_down()) {
                self.instrument_ui.drag = None;
            }
            return;
        }
        let gesture = self.instrument_ui.drag.as_mut().unwrap();
        gesture.active = true;
        self.instrument_ui.selected_layer = Some(gesture.layer);
        self.instrument_ui.selected_layers = gesture.layers.iter().copied().collect();
        self.instrument_ui.track_effects_target = false;
        let duplicate = ui.input(|input| clip_copy_modifier(input.modifiers));
        let target = ui
            .input(|input| input.pointer.latest_pos())
            .filter(|p| viewport.contains(*p))
            .map(|pointer| {
                let slot = rows
                    .iter()
                    .position(|(_, row)| match axis {
                        drag::Axis::Horizontal => pointer.x < row.center().x,
                        drag::Axis::Vertical => pointer.y < row.center().y,
                    })
                    .unwrap_or(rows.len());
                let (index, changed) = if duplicate {
                    (slot, true)
                } else {
                    drag::group_insertion(&gesture.order, &gesture.layers, slot)
                };
                (slot, index, changed)
            });
        if let Some((slot, _, true)) = target {
            let row = rows.get(slot).map(|(_, row)| *row);
            let last = rows.last().unwrap().1;
            let painter = ui.painter_at(viewport);
            let stroke = Stroke::new(2.0, theme::accent(ui.ctx()));
            match axis {
                drag::Axis::Horizontal => {
                    let x = row
                        .map_or(last.right(), |row| row.left())
                        .clamp(viewport.left(), viewport.right());
                    painter.vline(x, viewport.y_range(), stroke);
                }
                drag::Axis::Vertical => {
                    let y = row
                        .map_or(last.bottom(), |row| row.top())
                        .clamp(viewport.top(), viewport.bottom());
                    painter.hline(viewport.x_range(), y, stroke);
                }
            }
        }
        ui.ctx().set_cursor_icon(if target.is_some() {
            if duplicate {
                egui::CursorIcon::Copy
            } else {
                egui::CursorIcon::Grabbing
            }
        } else {
            egui::CursorIcon::NotAllowed
        });
        if ui.input(|input| input.pointer.button_released(egui::PointerButton::Primary)) {
            let gesture = self.instrument_ui.drag.take().unwrap();
            drag::restore_focus(ui.ctx(), gesture.focus);
            if let Some((_, index, true)) = target {
                let layers: Vec<_> = if duplicate {
                    let originals: Vec<_> = settings
                        .layers
                        .iter()
                        .filter(|l| gesture.layers.contains(&l.id))
                        .collect();
                    if originals.iter().any(|l| !l.can_duplicate_hosted()) {
                        self.error = Some("Plugin copy requires a current state capture".into());
                        return;
                    }
                    InstrumentLayerSettings::duplicate_group(&originals)
                } else {
                    let (moving, remaining): (Vec<_>, Vec<_>) =
                        std::mem::take(&mut settings.layers)
                            .into_iter()
                            .partition(|layer| gesture.layers.contains(&layer.id));
                    settings.layers = remaining;
                    moving
                };
                let primary = gesture
                    .layers
                    .iter()
                    .position(|id| *id == gesture.layer)
                    .unwrap_or(0);
                self.instrument_ui.selected_layer = Some(layers[primary].id);
                self.instrument_ui.selected_layers = layers.iter().map(|l| l.id).collect();
                settings.layers.splice(index..index, layers);
            }
        } else if !ui.input(|input| input.pointer.button_down(egui::PointerButton::Primary)) {
            self.instrument_ui.drag = None;
        }
    }

    fn scroll_layer_drag(&self, ui: &egui::Ui) {
        if self.edit_environment_available() {
            drag::scroll_near_edges(ui, drag::Axis::Vertical, 240.0);
        }
    }

    fn oscillator_unit(
        &mut self,
        ui: &mut egui::Ui,
        track: Id,
        layer: &mut InstrumentLayerSettings,
        height: f32,
        compact: bool,
        sources: &[crate::modulation_panel::Source],
    ) -> (Rect, Rect, Rect) {
        let layer_id = layer.id;
        let targets = oscillator_targets(layer);
        let unit_enabled = layer.oscillator_enabled;
        let InstrumentLayerSettings {
            oscillators,
            oscillator_modulations: routes,
            oscillator_modulation_open: modulation_open,
            oscillator_enabled: enabled,
            oscillator_level_db: level,
            oscillator_pitch_semitones: output_pitch,
            oscillator_cents: output_cents,
            oscillator_glide: glide,
            oscillator_collapsed: collapsed,
            ..
        } = layer;
        let panel = panels::PanelStyle::default();
        let strip_height = crate::envelope_panel::body_height(compact);
        let mut remove = None;
        let mut add = false;
        #[cfg(test)]
        {
            self.midi_editor.oscillator_bounds.clear();
            self.midi_editor.oscillator_controls.clear();
            self.midi_editor.oscillator_output_cents_bounds = Rect::NOTHING;
            self.midi_editor.oscillator_glide_bounds = Rect::NOTHING;
            self.midi_editor.oscillator_glide_strip_bounds = Rect::NOTHING;
            self.midi_editor.oscillator_strip_bounds.clear();
            self.midi_editor.oscillator_power_bounds.clear();
            self.midi_editor.oscillator_level_bounds = Rect::NOTHING;
            self.midi_editor.oscillator_pitch_bounds = Rect::NOTHING;
            self.midi_editor.oscillator_output_bounds = Rect::NOTHING;
            self.midi_editor.add_oscillator_bounds = Rect::NOTHING;
            self.midi_editor.add_oscillator_strip_bounds = Rect::NOTHING;
        }
        let open = *modulation_open;
        let result = ui.scope_builder(egui::UiBuilder::new().ui_stack_info(egui::UiStackInfo::default().with_tag("unit-modulation-button")), |ui| panels::PanelStyle { margin: 0, ..panel }.unit(
            ui,
            ("Oscillator", compact),
            height,
            enabled,
            collapsed,
            |ui| {
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(0.0, theme::TOOLBAR_PADDING as f32);
                    for (index, oscillator) in oscillators.iter_mut().enumerate() {
                        let target_routes: Vec<_> = routes.iter().filter(|r| r.target == Some(oscillator.id)).copied().collect();
                        let live = self.output.as_ref().and_then(|o| o.modulation_snapshot(daw_engine::ModulationTarget::Oscillator { track, layer: layer_id, oscillator: oscillator.id }))
                            .map_or([None; 8], |v| std::array::from_fn(|i| v[i].is_finite().then_some(v[i])));
                        let tonal = oscillator.waveform.noise_type().is_none();
                        let marker = crate::modulation_panel::marker(&target_routes, sources, daw_core::ModulationParameter::Pitch,
                            f32::from(oscillator.transpose) + oscillator.cents / 100.0, tonal && unit_enabled && !oscillator.muted, None, [live[0], live[1]]);
                        let gain_marker = crate::modulation_panel::marker(&target_routes, sources, daw_core::ModulationParameter::OscillatorGain, oscillator.gain_db, unit_enabled && !oscillator.muted, None, [live[2], live[3]]);
                        let cents_marker = crate::modulation_panel::marker(&target_routes, sources, daw_core::ModulationParameter::OscillatorCents, oscillator.cents, tonal && unit_enabled && !oscillator.muted, None, [live[4], live[5]]);
                        let width_marker = crate::modulation_panel::marker(&target_routes, sources, daw_core::ModulationParameter::OscillatorWidth, oscillator.width, unit_enabled && !oscillator.muted && (!tonal || oscillator.unison != daw_core::OscillatorUnison::Off), None, [live[6], live[7]]);
                        let strip = ui.scope_builder(
                            egui::UiBuilder::new()
                                .id_salt(("oscillator-strip", track, oscillator.id))
                                .sense(Sense::click_and_drag()),
                            |ui| {
                                daw_unit_ui::layout::unit_strip_with_width(ui, strip_height, daw_unit_ui::layout::unit_columns_width(2),
                                            egui::UiBuilder::new()
                                                .id_salt(("oscillator-settings", track, oscillator.id))
                                                .sense(Sense::click_and_drag()),
                                            |ui| {
                                                let mut responses = Vec::with_capacity(7);
                                                if !compact {
                                                    daw_unit_ui::layout::unit_columns(ui, 2, |ui, column| {
                                                        for row in 0..3 {
                                                            responses.push(knobs::row(ui, oscillator, knobs::CHOICE_SIZE, |ui, oscillator| {
                                                                let tonal = oscillator.waveform.noise_type().is_none();
                                                                match (column, row) {
                                                                    (0, 0) => crate::oscillator_preview::show(ui, &mut oscillator.waveform, unit_enabled && !oscillator.muted),
                                                                    (0, 1) => {
                                                                        let mut scalar = f32::from(oscillator.transpose);
                                                                        let r = ui.add_enabled(tonal, knobs::Knob::new(&mut scalar, knobs::pitch_spec()).modulated(marker.as_ref(), modulation_open));
                                                                        if r.changed() { oscillator.transpose = scalar as i8; } r
                                                                    }
                                                                    (0, 2) => ui.add(knobs::Knob::new(&mut oscillator.gain_db, knobs::marked_gain_spec()).modulated(gain_marker.as_ref(), modulation_open)),
                                                                    (1, 0) => {
                                                                        let editable = tonal && self.edit_environment_available();
                                                                        let (response, settings) = ui.add_enabled_ui(editable, |ui| {
                                                                            crate::oscillator_controls::unison(ui, oscillator)
                                                                        }).inner;
                                                                        if editable && unit_enabled && !oscillator.muted {
                                                                            self.graph_preview.offer_unison(ui.ctx().cumulative_frame_nr(), crate::graph_preview::UnisonPreview {
                                                                                project: self.session.project.project_id,
                                                                                track,
                                                                                layer: layer_id,
                                                                                oscillator: oscillator.id,
                                                                                before: (oscillator.unison, oscillator.detune_cents),
                                                                                settings,
                                                                            });
                                                                        }
                                                                        response
                                                                    },
                                                                    (1, 1) => ui.add_enabled(tonal, knobs::Knob::new(&mut oscillator.cents, crate::parameter_knobs::destination(daw_core::ModulationParameter::OscillatorCents)).modulated(cents_marker.as_ref(), modulation_open)),
                                                                    _ => ui.add_enabled(!tonal || oscillator.unison != daw_core::OscillatorUnison::Off,
                                                                        knobs::Knob::new(&mut oscillator.width, crate::parameter_knobs::destination(daw_core::ModulationParameter::OscillatorWidth)).modulated(width_marker.as_ref(), modulation_open)),
                                                                }
                                                            }));
                                                        }
                                                    });
                                                }
                                                responses.push(
                                                    crate::rows::unit_footer(
                                                        ui,
                                                        if compact {
                                                            strip_height
                                                        } else {
                                                            icons::COMPACT_BUTTON_SIZE
                                                        },
                                                        |ui| {
                                                            let on = !oscillator.muted;
                                                            let response = rows::power_label(
                                                                ui,
                                                                &format!("Osc {}", index + 1),
                                                                &format!(
                                                                    "Toggle oscillator {}",
                                                                    index + 1
                                                                ),
                                                                on,
                                                            );
                                                            if response.clicked() {
                                                                oscillator.muted =
                                                                    !oscillator.muted;
                                                            }
                                                            #[cfg(test)]
                                                            self.midi_editor
                                                                .oscillator_power_bounds
                                                                .push(response.rect);
                                                            response
                                                        },
                                                    )
                                                    .inner,
                                                );
                                                responses
                                            },
                                )
                            },
                        );
                        self.instrument_ui.oscillator_slots.push((layer_id, oscillator.id, strip.response.rect));
                        let column = strip.inner.inner;
                        for response in [&column.response, &strip.response] {
                            self.start_installed_component_drag(ui, response, &column.inner.iter().map(|r|r.rect).collect::<Vec<_>>(), track, layer_id, daw_core::InstrumentComponent::Oscillator(oscillator.id));
                        }
                        #[cfg(test)]
                        {
                            self.midi_editor
                                .oscillator_bounds
                                .push(column.response.rect);
                            self.midi_editor
                                .oscillator_strip_bounds
                                .push(strip.response.rect);
                            if column.inner.len() >= 6 {
                                self.midi_editor.oscillator_controls.push(std::array::from_fn(|i| column.inner[i].rect));
                            }
                        }
                        // The column covers gaps; knob responses cover their interactive faces.
                        for response in column
                            .inner
                            .iter()
                            .chain([&column.response, &strip.response])
                        {
                            crate::menus::ContextMenu::new(response).show(|ui| {
                                if ui
                                    .add_enabled(
                                        response.enabled(),
                                        egui::Button::new("Remove oscillator"),
                                    )
                                    .clicked()
                                {
                                    remove = Some(index);
                                    ui.close();
                                }
                            });
                        }
                    }
                    let add_strip = panels::unit_add_strip(ui, strip_height, "Add oscillator");

                    #[cfg(test)]
                    {
                        self.midi_editor.add_oscillator_bounds = add_strip.inner.rect;
                        self.midi_editor.add_oscillator_strip_bounds = add_strip.response.rect;
                    }
                    add = add_strip.inner.clicked();
                    let has_tonal_source = oscillators.iter().any(|source| source.waveform.noise_type().is_none());
                    let glide_strip = ui.scope_builder(egui::UiBuilder::new()
                        .id_salt(("oscillator-glide", track, layer_id))
                        .sense(Sense::click_and_drag()), |ui| {
                        panels::unit_strip(ui, strip_height, egui::UiBuilder::new(), |ui| {
                            let control = if compact {
                                Rect::NOTHING
                            } else {
                                knobs::row(ui, &mut glide.glide_time_ms, knobs::CHOICE_SIZE, |ui, millis| {
                                    ui.add_enabled_ui(has_tonal_source, |ui| {
                                        crate::oscillator_controls::glide_time(ui, millis)
                                    }).inner
                                }).rect
                            };
                            rows::unit_footer(ui, if compact { strip_height } else { icons::COMPACT_BUTTON_SIZE }, |ui| rows::unit_label(ui, "Glide"));
                            control
                        }).inner.inner
                    });
                    self.start_installed_component_drag(ui, &glide_strip.response, &[glide_strip.inner], track, layer_id, daw_core::InstrumentComponent::Oscillators);
                    #[cfg(test)]
                    {
                        self.midi_editor.oscillator_glide_bounds = glide_strip.inner;
                        self.midi_editor.oscillator_glide_strip_bounds = glide_strip.response.rect;
                    }
                    let level_routes: Vec<_> = routes.iter().filter(|r| r.target.is_none()).copied().collect();
                    let live = self.output.as_ref().and_then(|o| o.modulation_snapshot(daw_engine::ModulationTarget::OscillatorLevel { track, layer: layer_id }))
                        .map_or([None; 6], |v| std::array::from_fn(|i| v[i].is_finite().then_some(v[i])));
                    let level_marker = crate::modulation_panel::marker(&level_routes, sources, daw_core::ModulationParameter::Level, *level, unit_enabled, None, [live[0],live[1]]);
                    let pitch_marker = crate::modulation_panel::marker(&level_routes,sources,daw_core::ModulationParameter::Pitch,*output_pitch + *output_cents / 100.0,unit_enabled,None,[live[2],live[3]]);
                    let output_cents_marker = crate::modulation_panel::marker(&level_routes, sources, daw_core::ModulationParameter::OscillatorCents, *output_cents, unit_enabled, None, [live[4], live[5]]);
                    let mut level_rect = Rect::NOTHING;
                    let mut pitch_rect = Rect::NOTHING;
                    let mut cents_rect = Rect::NOTHING;
                    let output_strip = ui.scope_builder(egui::UiBuilder::new()
                        .id_salt(("oscillator-output", track, layer_id))
                        .sense(Sense::click_and_drag()), |ui| {
                        panels::unit_strip(ui, strip_height, egui::UiBuilder::new(), |ui| {
                                if !compact {
                                    for row in 0..3 {
                                        knobs::row(ui, level, knobs::CHOICE_SIZE, |ui, value| {
                                            if row == 0 {
                                                let response = ui.add(knobs::Knob::new(value, knobs::marked_gain_spec().named("Oscillator level")).modulated(level_marker.as_ref(), modulation_open));
                                                level_rect = response.rect;
                                                response
                                            } else if row == 1 {
                                                let response = ui.add(knobs::Knob::new(output_pitch,knobs::pitch_spec().named("Oscillator output pitch")).modulated(pitch_marker.as_ref(),modulation_open));
                                                pitch_rect = response.rect; response
                                            } else {
                                                let response = ui.add(knobs::Knob::new(output_cents, crate::parameter_knobs::destination(daw_core::ModulationParameter::OscillatorCents).named("Oscillator output cents")).modulated(output_cents_marker.as_ref(),modulation_open));
                                                cents_rect = response.rect; response
                                            }
                                        });
                                    }
                                }
                                rows::unit_footer(ui, if compact { strip_height } else { icons::COMPACT_BUTTON_SIZE }, |ui| rows::unit_label(ui, "Out"));
                        });
                    });

                    self.start_installed_component_drag(ui, &output_strip.response, &[level_rect,pitch_rect,cents_rect], track, layer_id, daw_core::InstrumentComponent::Oscillators);
                    #[cfg(test)] {
                        self.midi_editor.oscillator_level_bounds = level_rect;
                        self.midi_editor.oscillator_pitch_bounds = pitch_rect;
                        self.midi_editor.oscillator_output_cents_bounds = cents_rect;
                        self.midi_editor.oscillator_output_bounds = output_strip.response.rect;
                    }
                    if open {

                        crate::modulation_panel::targeted_body(ui, routes, sources, &targets, daw_unit_core::ModulationScope::PerNote, compact);
                    }
                });
            },
        )).inner;
        crate::modulation_panel::toggle(ui, &result, *collapsed, modulation_open);
        self.start_installed_component_drag(
            ui,
            &result.header,
            &[result.power.rect],
            track,
            layer_id,
            daw_core::InstrumentComponent::Oscillators,
        );

        let mut remove_unit = false;
        let mut replacement = None;
        let power_menu = crate::unit_power::PowerMenu::from_ui(ui);
        crate::menus::ContextMenu::new(&result.header).show(|ui| {
            crate::unit_power::show_controls(ui, power_menu.as_ref(), Some(collapsed));
            replacement = crate::unit_power::replace_source_item(ui, "daw.oscillator");
            remove_unit = crate::unit_power::remove_item(
                ui,
                result.header.enabled() && self.edit_environment_available(),
            );
        });
        if power_menu
            .as_ref()
            .is_some_and(|menu| menu.action().is_some())
        {
            crate::unit_power::schedule_focus(ui, &result.header);
        }
        let remove_id = remove.map(|index| oscillators[index].id);
        if add {
            oscillators.push(Default::default());
        }
        if let Some(id) = remove_id {
            layer.remove_oscillator(id);
        }
        if remove_unit {
            layer.remove_components(&[daw_core::InstrumentComponent::Oscillators]);
        }
        if let Some(source) = replacement {
            daw_core::instrument_catalog::replace_layer_source(layer, source);
        }
        #[cfg(test)]
        {
            self.midi_editor.oscillator_panel_bounds = result.response.rect;
        }
        (result.response.rect, result.header.rect, result.power.rect)
    }
}

pub(super) fn oscillator_targets(
    layer: &InstrumentLayerSettings,
) -> Vec<crate::modulation_panel::Target> {
    let mut targets: Vec<_> = layer
        .oscillators
        .iter()
        .enumerate()
        .flat_map(|(i, s)| {
            daw_core::ModulationParameter::OSCILLATOR.map(|parameter| {
                crate::modulation_panel::Target::strip(
                    parameter,
                    s.id,
                    i,
                    format!("Osc {}", i + 1),
                    parameter.label(),
                )
            })
        })
        .collect();
    targets.push(crate::modulation_panel::Target::flat(
        daw_core::ModulationParameter::Level,
        None,
        "Level",
    ));
    targets.push(crate::modulation_panel::Target::flat(
        daw_core::ModulationParameter::Pitch,
        None,
        "Pitch",
    ));
    targets.push(crate::modulation_panel::Target::flat(
        daw_core::ModulationParameter::OscillatorCents,
        None,
        "Cents",
    ));
    targets
}
