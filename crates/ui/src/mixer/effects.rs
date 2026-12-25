//! Compact controls for the same effect chains shown in the Effects Lane.
use super::*;
use crate::{catalog::Item, effects_panel::EffectTarget, track_sends::mixer_power_menu};
use daw_core::{EffectInstance, EffectSettings};

enum StackAction {
    Open(Id),
    Power(Id),
    Replace(Id, Item),
    Add(Item),
    Move(Id, usize),
}

#[derive(Clone)]
struct StackDrag {
    effect: Id,
    order: Vec<Id>,
}

pub(super) fn effects_stack_height(count: usize) -> f32 {
    count as f32 * (toolbars::CONTROL_HEIGHT + CONTROL_SPACING)
        + toolbars::CONTROL_HEIGHT
        + OUT_CONTROL_SPACING
        + STRIP_BORDER
}

impl DawUi {
    pub(super) fn mixer_effects_height(&self) -> f32 {
        let project = &self.session.project;
        let count = project
            .visible_tracks()
            .into_iter()
            .filter(|&index| {
                self.view_mode != ViewMode::Mixer
                    || self.mixer_returns_visible
                    || project.tracks[index].kind != daw_core::TrackKind::Return
            })
            .map(|index| {
                let track = &project.tracks[index];
                let children = track
                    .beat
                    .iter()
                    .filter(|_| !track.group_collapsed)
                    .flat_map(|beat| &beat.subtracks)
                    .map(|row| row.effects.len());
                children.chain([track.effects.len()]).max().unwrap_or(0)
            })
            .chain(
                (self.view_mode != ViewMode::Mixer || self.mixer_master_visible)
                    .then_some(project.master.effects.len()),
            )
            .max()
            .unwrap_or(0);

        effects_stack_height(count)
    }

    pub(super) fn mixer_effects_stack(&mut self, ui: &mut egui::Ui, target: EffectTarget) {
        let Some((effects, compact)) = self.effect_chain(target) else {
            return;
        };
        let allowed = self.effects_editing_enabled(ui);
        let action =
            crate::drag::guarded(ui, allowed, self.effects_keep_brightness(ui.ctx()), |ui| {
                self.mixer_effects_controls(ui, effects)
            })
            .inner;
        let Some(action) = action else { return };
        match action {
            StackAction::Open(id) => {
                if self.effects_target() != Some(target) {
                    match target {
                        EffectTarget::Master => self.select_master(),
                        EffectTarget::Track(id) | EffectTarget::Layer { track: id, .. } => {
                            if let Some((parent, _)) = self.session.project.beat_subtrack(id) {
                                self.navigate_beat_owner(parent, Some(id), false);
                            } else {
                                self.select_track(id, false);
                            }
                        }
                    }
                }
                if !self.effects_lane_visible() {
                    self.toggle_view_panel(ViewPanel::EffectsLane, ui.ctx());
                }
                ui.ctx().data_mut(|data| {
                    data.insert_temp(
                        crate::effects_panel::mixer_effect_focus_id(),
                        Some((target, id)),
                    )
                });
            }
            StackAction::Add(Item::External(identity)) => {
                self.install_external_effect(
                    identity,
                    target,
                    effects.len(),
                    effects.iter().map(|effect| effect.id).collect(),
                    None,
                );
            }
            StackAction::Replace(id, Item::External(identity)) => {
                self.replace_external_effect(identity, target, id);
            }
            StackAction::Replace(id, Item::Builtin(kind)) => {
                if let Some(effect) = effects_catalog::instantiate(&[kind]).next() {
                    match self
                        .session
                        .project
                        .replace_chain_effect(target, id, effect)
                    {
                        Ok(edit) => self.edit(edit),
                        Err(error) => self.fail(error),
                    };
                }
            }
            StackAction::Power(id) => {
                let mut effects = effects.to_vec();
                if let Some(power) = effects
                    .iter_mut()
                    .find(|effect| effect.id == id)
                    .and_then(|effect| effect.unit.enabled_mut())
                {
                    *power = !*power;
                    self.edit(target.edit(effects, compact));
                }
            }
            StackAction::Add(Item::Builtin(id)) => {
                let mut effects = effects.to_vec();
                effects.extend(effects_catalog::instantiate(&[id]));
                self.edit(target.edit(effects, compact));
            }
            StackAction::Move(id, slot) => {
                match self
                    .session
                    .project
                    .transfer_effects(target, target, &[id], slot, false)
                {
                    Ok(transfer) => self.edit(transfer.edit),
                    Err(error) => self.fail(error),
                }
            }
        }
    }

    fn mixer_effects_controls(
        &self,
        ui: &mut egui::Ui,
        effects: &[EffectInstance],
    ) -> Option<StackAction> {
        let mut action = None;
        let drag_key = ui.id().with("mixer-effect-drag");
        let mut drag = ui.ctx().data_mut(|data| {
            let drag = data.get_temp::<StackDrag>(drag_key);
            data.remove::<StackDrag>(drag_key);
            drag
        });
        let order: Vec<_> = effects.iter().map(|effect| effect.id).collect();
        let mut slots = Vec::with_capacity(effects.len());
        if !ui.is_enabled()
            || ui.input(|input| !input.focused || input.key_pressed(egui::Key::Escape))
            || drag.as_ref().is_some_and(|drag| drag.order != order)
        {
            drag = None;
        }
        for effect in effects {
            let name = match &effect.unit {
                EffectSettings::Hosted(settings) => settings.plugin.name.as_str(),
                unit => effects_catalog::ENTRIES
                    .iter()
                    .find(|entry| entry.type_id == unit.type_id())
                    .map_or_else(|| unit.type_id(), |entry| entry.name),
            };
            ui.push_id(effect.id, |ui| {
                let frame = egui::Frame::new()
                    .inner_margin(egui::Margin::symmetric(menus::ITEM_PADDING, 0))
                    .show(ui, |ui| {
                        if mixer_power_menu(ui, name, effect.unit.enabled(), |ui, width| {
                            let height = ui.spacing().interact_size.y;
                            let arrow_width = 18.0;
                            rows::input_group_corners(ui, false, false);
                            let label = ui
                                .add_sized(
                                    [
                                        (width - arrow_width - ui.spacing().item_spacing.x)
                                            .max(0.0),
                                        height,
                                    ],
                                    egui::Button::new(egui::RichText::new(name).small())
                                        .truncate()
                                        .sense(if order.len() > 1 {
                                            Sense::click_and_drag()
                                        } else {
                                            Sense::click()
                                        }),
                                )
                                .on_hover_text(name);
                            if label.clicked() {
                                action = Some(StackAction::Open(effect.id));
                            }
                            if label.drag_started_by(egui::PointerButton::Primary) {
                                drag = Some(StackDrag {
                                    effect: effect.id,
                                    order: order.clone(),
                                });
                            }
                            rows::input_group_edge(ui, true);
                            let replace = ui
                                .add_sized(
                                    [arrow_width, height],
                                    egui::Button::image(
                                        icons::Lucide::ChevronDown.size(12.0).image(),
                                    ),
                                )
                                .on_hover_text(format!("Replace {name}"));
                            replace.widget_info(|| {
                                egui::WidgetInfo::labeled(
                                    egui::WidgetType::Button,
                                    replace.enabled(),
                                    format!("Replace {name}"),
                                )
                            });
                            menus::Dropdown::show_from_button(&replace, |ui| {
                                if let Some(item) = self
                                    .effects_catalog
                                    .add_menu(ui, |id| self.can_install_external_effect(id))
                                {
                                    action = Some(StackAction::Replace(effect.id, item));
                                    ui.close();
                                }
                            });
                            label
                        }) {
                            action = Some(StackAction::Power(effect.id));
                        }
                    });
                slots.push(frame.response.rect);
            });
        }
        if let Some(drag) = drag {
            action = None;
            if let (Some(first), Some(last)) = (slots.first(), slots.last()) {
                let viewport = first.union(*last).intersect(ui.clip_rect());
                if first.union(*last).height() > viewport.height() {
                    crate::drag::scroll_drag(
                        ui,
                        crate::drag::Axis::Vertical,
                        240.0,
                        true,
                        viewport,
                    );
                }
                let pointer = ui.input(|input| input.pointer.latest_pos());
                let slot = pointer
                    .filter(|point| viewport.contains(*point))
                    .map(|point| {
                        slots
                            .iter()
                            .take_while(|rect| point.y >= rect.center().y)
                            .count()
                    });
                let changed = slot
                    .filter(|&slot| crate::drag::group_insertion(&order, &[drag.effect], slot).1);
                ui.ctx().set_cursor_icon(if slot.is_some() {
                    egui::CursorIcon::Grabbing
                } else {
                    egui::CursorIcon::NotAllowed
                });
                if let Some(slot) = changed {
                    let y = slots
                        .get(slot)
                        .map_or(last.bottom(), |rect| rect.top())
                        .clamp(viewport.top(), viewport.bottom());
                    ui.painter_at(viewport).hline(
                        viewport.x_range(),
                        y,
                        Stroke::new(2.0, theme::accent(ui.ctx())),
                    );
                    if ui.input(|input| input.pointer.button_released(egui::PointerButton::Primary))
                    {
                        action = Some(StackAction::Move(drag.effect, slot));
                    }
                }
            }
            if ui.input(|input| input.pointer.primary_down()) {
                ui.ctx().data_mut(|data| data.insert_temp(drag_key, drag));
            }
        }
        let add = add_rack_button(ui, "+ Effect").on_hover_text("Add Effect");
        menus::Dropdown::show_from_button(&add, |ui| {
            if let Some(item) = self
                .effects_catalog
                .add_menu(ui, |id| self.can_install_external_effect(id))
            {
                action = Some(StackAction::Add(item));
                ui.close();
            }
        });
        action
    }
}
