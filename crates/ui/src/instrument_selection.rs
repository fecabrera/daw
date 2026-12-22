//! Instrument component selection and keyboard editing.
use super::*;

impl DawUi {
    pub(super) fn register_component_slot(
        &mut self,
        ui: &egui::Ui,
        owner: Id,
        unit: daw_core::InstrumentComponent,
        rect: Rect,
    ) {
        self.instrument_ui.component_slots.push((owner, unit, rect));
        self.reveal_instrument_unit(ui, owner, unit, rect);
    }

    pub(super) fn reveal_instrument_unit(
        &mut self,
        ui: &egui::Ui,
        owner: Id,
        unit: daw_core::InstrumentComponent,
        rect: Rect,
    ) {
        if self.instrument_ui.component_reveal == Some((owner, unit)) {
            self.instrument_ui.component_reveal = None;
            ui.scroll_to_rect(rect, None);
        }
    }

    pub(super) fn navigate_layers(
        &mut self,
        ui: &egui::Ui,
        slots: &[(Id, Rect)],
        allowed: bool,
    ) -> Option<Id> {
        let order: Vec<_> = slots.iter().map(|(id, _)| *id).collect();
        let next = crate::unit_selection::navigate(
            ui,
            crate::unit_selection::Navigation::Layers,
            || {
                allowed
                    && !self.instrument_ui.has_layer_gesture()
                    && self.component_drag.is_none()
                    && self.effects_drag.is_none()
                    && !self.strip_dragging
                    && !crate::strip_reorder::dragging(ui.ctx())
            },
            &order,
            &self.instrument_ui.selected_layers,
        )?;
        self.instrument_ui.select_layer(next);
        self.instrument_ui.track_effects_target = false;
        self.instrument_ui.effects_layer = None;
        self.selected_effects.clear();
        if let Some((_, rect)) = slots.iter().find(|(id, _)| *id == next) {
            ui.scroll_to_rect(*rect, None);
        }
        ui.ctx().request_repaint();
        Some(next)
    }

    pub(super) fn component_selection(
        &mut self,
        ui: &mut egui::Ui,
        track: Id,
        settings: &mut daw_core::InstrumentSettings,
    ) {
        let available = self.edit_environment_available() && ui.is_enabled();
        let dragging = self.component_drag.as_ref().is_some_and(|d| d.active)
            || self.strip_dragging
            || crate::strip_reorder::dragging(ui.ctx());
        let allowed = available && !dragging && !self.instrument_ui.dragging();
        let mut focused_owner = None;
        for (owner, viewport) in &self.instrument_ui.component_viewports {
            if self.instrument_ui.effects_layer == Some(*owner) {
                continue;
            }
            let keyboard = crate::unit_selection::keyboard_focus(
                ui,
                *viewport,
                ui.id().with((track, owner, "component-selection")),
            );
            let mut pane = selection_focus::SelectionFocus::default();
            pane.set(ui, *viewport, true);
            if pane.owns(ui.ctx()) {
                focused_owner = Some(*owner);
            }
            if self
                .instrument_ui
                .selected_components
                .iter()
                .any(|(id, _)| id == owner)
                || keyboard.has_focus()
            {
                self.instrument_ui.component_focus.set(ui, *viewport, true);
                if self.instrument_ui.component_refocus {
                    keyboard.request_focus();
                    self.instrument_ui.component_refocus = false;
                }
            }
            let meter_clicked =
                self.instrument_ui
                    .component_slots
                    .iter()
                    .any(|(id, unit, rect)| {
                        id == owner
                            && (unit.is_source()
                                || matches!(unit, daw_core::InstrumentComponent::Amplitude))
                            && ui.rect_contains_pointer(
                                daw_unit_ui::meters::unit_gap_rect(*rect).intersect(*viewport),
                            )
                    });
            if crate::unit_selection::clicked(ui, *viewport, allowed) && !meter_clicked {
                let clicked = self
                    .instrument_ui
                    .component_slots
                    .iter()
                    .find(|(id, _, rect)| {
                        id == owner && ui.rect_contains_pointer(rect.intersect(*viewport))
                    })
                    .map(|(id, unit, _)| (*id, *unit));
                if let Some(key) = clicked {
                    // Each component lane owns its selection, as each effects chain does.
                    self.instrument_ui
                        .selected_components
                        .retain(|(id, _)| id == owner);
                    crate::unit_selection::select(
                        &mut self.instrument_ui.selected_components,
                        key,
                        ui.input(|i| i.modifiers.shift),
                    );
                } else {
                    self.instrument_ui.selected_components.clear();
                    keyboard.request_focus();
                }
                ui.ctx().request_repaint();
                focused_owner = Some(*owner);
                self.instrument_ui.component_focus.set(ui, *viewport, true);
                crate::unit_selection::retain_focus(
                    ui,
                    &keyboard,
                    &self.instrument_ui.component_focus,
                );
            }
        }
        if !self.source_operation_preserves_selection()
            && !(available && crate::unit_power::keeps_selection(ui))
            && self
                .instrument_ui
                .component_focus
                .lost(ui.ctx(), available, dragging)
        {
            if !self.instrument_ui.selected_components.is_empty() {
                ui.ctx().request_repaint();
            }
            self.instrument_ui.selected_components.clear();
            self.instrument_ui.component_focus = Default::default();
        }
        self.instrument_ui.selected_components.retain(|key| {
            self.instrument_ui
                .component_slots
                .iter()
                .any(|(id, unit, _)| (*id, *unit) == *key)
        });
        if let Some(owner) = focused_owner
            && !self
                .instrument_ui
                .component_focus
                .lost(ui.ctx(), available, dragging)
        {
            let order: Vec<_> = self
                .instrument_ui
                .component_slots
                .iter()
                .filter(|(id, _, _)| *id == owner)
                .map(|(id, unit, _)| (*id, *unit))
                .collect();
            if let Some(next) = crate::unit_selection::navigate(
                ui,
                crate::unit_selection::Navigation::Units,
                || {
                    allowed
                        && self.effects_editing_enabled(ui)
                        && self.component_drag.is_none()
                        && self.effects_drag.is_none()
                },
                &order,
                &self.instrument_ui.selected_components,
            ) {
                crate::unit_selection::select(
                    &mut self.instrument_ui.selected_components,
                    next,
                    false,
                );
                self.instrument_ui.component_reveal = Some(next);
                ui.ctx().request_repaint();
            }
        }
        let actions = crate::unit_selection::shortcuts(
            ui,
            &self.instrument_ui.component_focus,
            self.effects_editing_enabled(ui),
            self.component_drag.is_some() || self.effects_drag.is_some() || dragging,
        );
        if actions.select_all
            && let Some(owner) = focused_owner
        {
            crate::unit_selection::select_all(
                &mut self.instrument_ui.selected_components,
                self.instrument_ui
                    .component_slots
                    .iter()
                    .filter(|(id, _, _)| *id == owner)
                    .map(|(id, unit, _)| (*id, *unit)),
            );
            ui.ctx().request_repaint();
        }
        if actions.delete
            && let Some((owner, _)) = self
                .instrument_ui
                .selected_components
                .iter()
                .next()
                .copied()
        {
            let units: Vec<_> = self
                .instrument_ui
                .selected_components
                .iter()
                .map(|(_, c)| *c)
                .collect();
            let removed = if let Some(bus) = settings.bus_mut(owner) {
                bus.remove_components(&units)
            } else {
                settings
                    .layers
                    .iter_mut()
                    .find(|l| l.id == owner)
                    .and_then(|l| l.remove_components(&units))
            };
            if removed == Some(true) {
                self.instrument_ui.selected_components.clear();
                if let Some(keyboard) =
                    ui.ctx()
                        .read_response(ui.id().with((track, owner, "component-selection")))
                {
                    keyboard.request_focus();
                }
                ui.ctx().request_repaint();
            }
        }
    }
}
