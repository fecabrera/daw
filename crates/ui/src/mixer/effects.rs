//! Compact controls for the same effect chains shown in the Effects Lane.
use super::*;
use crate::{catalog::Item, effects_panel::EffectTarget, track_sends::mixer_power_menu};
use daw_core::{EffectInstance, EffectSettings};

enum StackAction {
    Open(Id),
    Power(Id),
    Replace(Id, Item),
    Add(Item),
}

impl DawUi {
    pub(super) fn mixer_effects_height(&self) -> f32 {
        let project = &self.session.project;
        let count = project
            .visible_tracks()
            .into_iter()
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
            .chain([project.master.effects.len()])
            .max()
            .unwrap_or(0);

        count as f32 * (toolbars::CONTROL_HEIGHT + CONTROL_SPACING)
            + toolbars::CONTROL_HEIGHT
            + OUT_CONTROL_SPACING
            + STRIP_BORDER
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
        }
    }

    fn mixer_effects_controls(
        &self,
        ui: &mut egui::Ui,
        effects: &[EffectInstance],
    ) -> Option<StackAction> {
        let mut action = None;
        for effect in effects {
            let name = match &effect.unit {
                EffectSettings::Hosted(settings) => settings.plugin.name.as_str(),
                unit => effects_catalog::ENTRIES
                    .iter()
                    .find(|entry| entry.type_id == unit.type_id())
                    .map_or_else(|| unit.type_id(), |entry| entry.name),
            };
            ui.push_id(effect.id, |ui| {
                egui::Frame::new()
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
                                    egui::Button::new(egui::RichText::new(name).small()).truncate(),
                                )
                                .on_hover_text(name);
                            if label.clicked() {
                                action = Some(StackAction::Open(effect.id));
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
            });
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
