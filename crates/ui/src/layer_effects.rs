//! Inline layer effects reuse the installed-effect painter and gestures.
use super::*;
use crate::effects_panel::EffectTarget;
pub(super) struct InlineEffects<'a> {
    pub id: Id,
    pub effects: &'a mut Vec<daw_core::EffectInstance>,
}
impl DawUi {
    pub(super) fn effect_catalog_target(&self) -> Option<EffectTarget> {
        if self.view_mode == ViewMode::Instrument
            && let Some(track) = self.selected_instrument_owner()
            && !self.instrument_ui.track_effects_target
            && let Some(settings) = self.session.project.instrument_settings(track)
            && let Some(layer) = match self.instrument_subview {
                crate::instrument_workspace::InstrumentSubview::Layer => {
                    self.visible_instrument_layer(settings)
                }
                crate::instrument_workspace::InstrumentSubview::Effects => self
                    .instrument_ui
                    .selected_layer
                    .filter(|id| settings.layers.iter().any(|layer| layer.id == *id)),
                _ => None,
            }
        {
            return Some(EffectTarget::Layer { track, layer });
        }
        self.effects_target()
    }
    pub(super) fn add_catalog_effects(
        &mut self,
        track_effects: &mut Vec<daw_core::EffectInstance>,
        added: impl IntoIterator<Item = daw_core::EffectInstance>,
    ) {
        let Some(target) = self.effect_catalog_target() else {
            return;
        };
        if let EffectTarget::Layer { track, layer } = target {
            if let Some((effects, compact)) =
                self.effect_chain(EffectTarget::Layer { track, layer })
            {
                let mut effects = effects.to_vec();
                effects.extend(added);
                self.edit(Edit::SetLayerEffects {
                    track_id: track,
                    layer_id: layer,
                    effects,
                    compact,
                });
            }
        } else {
            track_effects.extend(added);
        }
    }
    pub(super) fn inline_layer_effect(
        &mut self,
        ui: &mut egui::Ui,
        track: Id,
        owner: Id,
        effect: &mut daw_core::EffectInstance,
        dimensions: (f32, bool),
        sources: &[crate::modulation_panel::Source],
    ) -> Rect {
        let (height, compact) = dimensions;
        let allowed = self.effects_editing_enabled(ui) && !self.component_drag_active();
        let pane = Rect::from_min_max(
            ui.cursor().min,
            Pos2::new(ui.clip_rect().right(), ui.cursor().min.y + height),
        )
        .intersect(ui.clip_rect());
        if ui.input(|i| {
            i.pointer.button_pressed(egui::PointerButton::Primary)
                && i.pointer.press_origin().is_some_and(|p| pane.contains(p))
        }) {
            if self.instrument_ui.effects_layer != Some(owner) {
                self.selected_effects.clear();
                ui.ctx().request_repaint();
            }
            self.instrument_ui.effects_layer = Some(owner);
            self.effects_lane_focus.set(ui, pane, true);
        }
        let sources: Vec<_> = sources
            .iter()
            .filter(|s| daw_unit_core::ModulationScope::Shared.accepts(s.scope))
            .cloned()
            .collect();
        let (slots, remove) = self.effect_units(
            ui,
            std::slice::from_mut(effect),
            crate::effects_panel::UnitLane {
                compact,
                height,
                target: Some(EffectTarget::Layer {
                    track,
                    layer: owner,
                }),
                allowed,
                sources: &sources,
            },
        );
        let rect = slots[0].1;
        self.reveal_instrument_unit(
            ui,
            owner,
            daw_core::InstrumentComponent::Effect(effect.id),
            rect,
        );
        self.instrument_ui
            .effect_slots
            .extend(slots.into_iter().map(|(id, r)| (owner, id, r)));
        if remove.is_some() {
            self.instrument_ui
                .inline_effect_removals
                .push((owner, effect.id));
        }
        rect
    }
    pub(super) fn inline_unit_slots(
        &self,
        owner: Id,
    ) -> Vec<(daw_core::InstrumentComponent, Rect)> {
        let mut slots: Vec<_> = self
            .instrument_ui
            .component_slots
            .iter()
            .filter(|(id, _, _)| *id == owner)
            .map(|(_, u, r)| (*u, *r))
            .chain(
                self.instrument_ui
                    .effect_slots
                    .iter()
                    .filter(|(id, _, _)| *id == owner)
                    .map(|(_, id, r)| (daw_core::InstrumentComponent::Effect(*id), *r)),
            )
            .collect();
        slots.sort_by(|a, b| a.1.left().total_cmp(&b.1.left()));
        slots
    }
    pub(super) fn finish_inline_layer_effects(
        &mut self,
        ui: &mut egui::Ui,
        track: Id,
        layer: InlineEffects<'_>,
        viewport: Rect,
    ) {
        for (owner, targets, enable) in &self.instrument_ui.inline_power_actions {
            if *owner == layer.id {
                for effect in layer.effects.iter_mut().filter(|e| targets.contains(&e.id)) {
                    if let Some(state) = effect.unit.enabled_mut() {
                        *state = *enable;
                    }
                }
            }
        }
        self.instrument_ui
            .inline_power_actions
            .retain(|(owner, _, _)| *owner != layer.id);
        let allowed = self.effects_editing_enabled(ui) && !self.component_drag_active();
        let target = EffectTarget::Layer {
            track,
            layer: layer.id,
        };
        let slots: Vec<_> = self
            .instrument_ui
            .effect_slots
            .iter()
            .filter(|(owner, _, _)| *owner == layer.id)
            .map(|(_, id, r)| (*id, *r))
            .collect();
        let source_right = self
            .instrument_ui
            .component_slots
            .iter()
            .find(|(id, u, rect)| *id == layer.id && u.is_source() && rect.intersects(viewport))
            .map_or(viewport.left(), |(_, _, r)| r.right());
        let effects_bounds = Rect::from_min_max(
            Pos2::new(source_right.max(viewport.left()), viewport.top()),
            viewport.max,
        );
        let over_component =
            self.instrument_ui.component_slots.iter().any(|(id, _, r)| {
                *id == layer.id && ui.rect_contains_pointer(r.intersect(viewport))
            });
        if over_component && crate::unit_selection::clicked(ui, viewport, allowed) {
            self.instrument_ui.effects_layer = None;
            self.selected_effects.clear();
            ui.ctx().request_repaint();
        }
        let clicked = !layer.effects.is_empty()
            && !over_component
            && !self
                .instrument_ui
                .component_slots
                .iter()
                .any(|(id, unit, rect)| {
                    *id == layer.id
                        && (unit.is_source()
                            || matches!(unit, daw_core::InstrumentComponent::Amplitude))
                        && ui.rect_contains_pointer(
                            daw_unit_ui::meters::unit_gap_rect(*rect).intersect(viewport),
                        )
                })
            && crate::unit_selection::clicked(ui, effects_bounds, allowed);
        if clicked {
            self.instrument_ui.selected_components.clear();
            self.instrument_ui.component_focus = Default::default();
            if self.instrument_ui.effects_layer != Some(layer.id) {
                self.selected_effects.clear();
                ui.ctx().request_repaint();
            }
            self.instrument_ui.effects_layer = Some(layer.id);
            self.instrument_ui.selected_layer = Some(layer.id);
            self.instrument_ui.track_effects_target = false;
        }
        if self.instrument_ui.effects_layer == Some(layer.id) {
            self.effects_lane_focus.set(ui, effects_bounds, true);
            let keyboard = crate::unit_selection::keyboard_focus(
                ui,
                effects_bounds,
                ui.id().with((layer.id, "inline-effect-focus")),
            );
            if clicked
                && !slots.iter().any(|(_, r)| {
                    ui.rect_contains_pointer(r.intersect(viewport))
                        || ui.rect_contains_pointer(
                            daw_unit_ui::meters::unit_gap_rect(*r).intersect(viewport),
                        )
                })
            {
                self.selected_effects.clear();
                ui.ctx().request_repaint();
                keyboard.request_focus();
            }
            if let Some((next, _)) = self.navigate_effect_selection(ui, &slots, allowed) {
                self.instrument_ui.component_reveal =
                    Some((layer.id, daw_core::InstrumentComponent::Effect(next)));
            }
            self.effect_selection_shortcuts(ui, layer.effects, allowed, &keyboard);
        }
        if ui.input(|i| i.pointer.latest_pos().is_some_and(|p| viewport.contains(p))) {
            self.retarget_library_effect_drag(target, layer.effects);
        }
        let units: Vec<_> = self
            .inline_unit_slots(layer.id)
            .into_iter()
            .filter(|(_, rect)| rect.y_range().intersects(viewport.y_range()))
            .collect();
        if let Some(transfer) =
            self.finish_inline_effect_drag(ui, target, &units, effects_bounds, allowed)
        {
            let keyboard = crate::unit_selection::keyboard_focus(
                ui,
                effects_bounds,
                ui.id().with((layer.id, "inline-effect-focus")),
            );
            self.instrument_ui.pending_effect_transfer =
                Some((transfer, layer.id, effects_bounds, keyboard.id));
        }
        layer.effects.retain(|e| {
            !self
                .instrument_ui
                .inline_effect_removals
                .contains(&(layer.id, e.id))
        });
    }
}
