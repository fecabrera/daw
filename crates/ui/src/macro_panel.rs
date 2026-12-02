//! Multiple stable-ID Macro providers in one shared unit shell and targeted route editor.
use crate::{envelope_panel, icons, knobs, modulation_panel, panels, rows, theme};
use daw_core::{Id, MacroInstance, MacroModuleSettings, ModulationParameter};
use daw_unit_core::ModulationScope;
use egui::{Ui, Vec2};

const STRIP_PADDING: i8 = daw_unit_ui::layout::PANEL_MARGIN;

pub(super) fn lane_height(module: &MacroModuleSettings) -> f32 {
    if module.present
        && module.modulation_open
        && !module.collapsed
        && module.controls.iter().any(|control| control.present)
    {
        return panels::unit_height(false);
    }
    knobs::CHOICE_SIZE
        + f32::from(theme::TOOLBAR_PADDING)
        + icons::COMPACT_BUTTON_SIZE
        + 2.0 * (f32::from(STRIP_PADDING) + panels::UNIT_VERTICAL_MARGIN)
}

pub(super) struct Controls<'a> {
    pub layer: Id,
    pub sources: &'a [modulation_panel::Source],
    pub available: &'a [(daw_core::ModulationSourceId, Vec<modulation_panel::Source>)],
    pub live: &'a [(Id, f32)],
    pub name_edit: &'a mut Option<NameEdit>,
    pub always_visible: bool,
}
pub(super) struct NameEdit {
    layer: Id,
    unit: Id,
    text: String,
    focus: bool,
}
impl NameEdit {
    pub(super) fn on_layer(&self, layer: Id) -> bool {
        self.layer == layer
    }
    pub(super) fn available(&self, instrument: &daw_core::InstrumentSettings) -> bool {
        instrument.macro_modules().any(|(owner, module)| {
            owner == self.layer
                && module.present
                && !module.collapsed
                && module
                    .controls
                    .iter()
                    .any(|c| c.id == self.unit && c.present)
        })
    }
}

fn name_label(
    ui: &mut Ui,
    control: &mut MacroInstance,
    layer: Id,
    edit: &mut Option<NameEdit>,
    label: egui::RichText,
    width: f32,
) -> egui::Response {
    if edit
        .as_ref()
        .is_some_and(|e| e.layer == layer && e.unit == control.id)
    {
        let mut draft = edit.take().unwrap();
        let mut output = egui::TextEdit::singleline(&mut draft.text)
            .id(ui.make_persistent_id("macro-name"))
            .font(crate::fonts::semibold(panels::HEADER_FONT_SIZE))
            .desired_width(width)
            .min_size(Vec2::new(width, icons::COMPACT_BUTTON_SIZE))
            .margin(Vec2::new(2.0, 0.0))
            .show(ui);
        output.response.widget_info(|| {
            egui::WidgetInfo::text_edit(ui.is_enabled(), label.text(), &draft.text, "Macro name")
        });
        if draft.focus {
            output.response.request_focus();
            output
                .state
                .cursor
                .set_char_range(Some(egui::text::CCursorRange::two(
                    egui::text::CCursor::new(0),
                    egui::text::CCursor::new(draft.text.chars().count()),
                )));
            output.state.store(ui.ctx(), output.response.id);
            draft.focus = false;
        }
        if let Some(action) = crate::inline_edit_action(ui, &output.response) {
            output.response.surrender_focus();
            let name = draft.text.trim();
            if action == crate::InlineEditAction::Commit
                && MacroInstance::valid_name(name)
                && name != label.text()
            {
                control.name = Some(name.to_owned());
            }
        } else {
            *edit = Some(draft);
        }
        output.response.response
    } else {
        let response = ui
            .add_sized(
                Vec2::new(width, icons::COMPACT_BUTTON_SIZE),
                egui::Label::new(label.clone())
                    .selectable(false)
                    .truncate()
                    .sense(egui::Sense::click_and_drag()),
            )
            .on_hover_text(label.text());
        if response.double_clicked() && ui.is_enabled() && ui.input(|i| i.focused) {
            *edit = Some(NameEdit {
                layer,
                unit: control.id,
                text: label.text().to_owned(),
                focus: true,
            });
            ui.ctx().request_repaint();
        }
        response
    }
}
pub(super) fn unit(
    ui: &mut Ui,
    module: &mut MacroModuleSettings,
    height: f32,
    compact: bool,
    controls: Controls<'_>,
) -> Option<panels::UnitResponse<()>> {
    let installed = module.present;
    if !installed && !controls.always_visible {
        return None;
    }
    let owner = ui.make_persistent_id("macro-strip-order");
    let reordering = crate::strip_reorder::active(ui, owner);
    let original: Vec<_> = module
        .controls
        .iter()
        .filter(|c| installed && c.present)
        .cloned()
        .collect();
    let mut slots = Vec::new();
    let is_enabled = module.enabled;
    let mut enabled = is_enabled;
    let mut collapsed = module.collapsed;
    let open = installed && module.modulation_open;
    let strip_height = height - 2.0 * panels::UNIT_VERTICAL_MARGIN;
    let body_height = strip_height - 2.0 * f32::from(STRIP_PADDING);
    let mut add = false;
    let mut remove = None;
    // An empty component still needs room for separate header power and modulation controls.
    let add_width = if !original.is_empty() {
        icons::COMPACT_BUTTON_SIZE + 20.0
    } else {
        crate::midi_editor::UNIT_STRIP_WIDTH
    };
    let result = ui.scope_builder(egui::UiBuilder::new().id_salt("macro-module")
        .ui_stack_info(egui::UiStackInfo::default().with_tag("unit-modulation-button")), |ui| {
        if reordering { ui.disable(); }
        panels::PanelStyle { margin: 0, ..Default::default() }.unit(ui, ("Macro", compact), height,
            &mut enabled, &mut collapsed, |ui| {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                for (index, control) in module.controls.iter_mut().enumerate().filter(|(_, c)| installed && c.present) {
                    let routes: Vec<_> = module.modulations.iter().filter(|r| r.target == Some(control.id)).copied().collect();
                    let live = controls.live.iter().find(|(id, _)| *id == control.id).map(|(_, v)| *v);
                    let marker = modulation_panel::marker(&routes, controls.sources, ModulationParameter::MacroValue,
                        control.settings.value, is_enabled && control.enabled, None, [live, None]);
                    let strip = ui.scope_builder(egui::UiBuilder::new().id_salt(control.id).sense(egui::Sense::click_and_drag()), |ui| daw_unit_ui::layout::unit_strip_frame(ui).inner_margin(STRIP_PADDING).show(ui, |ui| {
                        ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                            ui.spacing_mut().item_spacing.y = f32::from(theme::TOOLBAR_PADDING);
                            ui.set_width(crate::midi_editor::UNIT_STRIP_WIDTH - 2.0 * f32::from(STRIP_PADDING));
                            ui.set_min_height(body_height);
                            let mut responses = Vec::with_capacity(3);
                            if !compact {
                                responses.push(knobs::row(ui, &mut control.settings.value, knobs::CHOICE_SIZE, |ui, value|
                                    ui.add(knobs::Knob::new(value, crate::parameter_knobs::destination(ModulationParameter::MacroValue))
                                        .modulated(marker.as_ref(), &mut module.modulation_open))));
                            }
                            if !compact {
                                let gap = body_height - knobs::CHOICE_SIZE - f32::from(theme::TOOLBAR_PADDING) - icons::COMPACT_BUTTON_SIZE;
                                if gap > 0.0 { ui.add_space(gap); }
                            }
                            let footer = rows::unit_footer(ui, if compact { envelope_panel::body_height(true) } else { icons::COMPACT_BUTTON_SIZE }, |ui| {
                                let name = control.display_name(index).into_owned();
                                let (power, label) = rows::power_label_with(ui, &name, &format!("Toggle {name}"), control.enabled,
                                    |ui, label, width| name_label(ui, control, controls.layer, controls.name_edit, label, width));
                                if power.clicked() {
                                    control.enabled = !control.enabled;
                                }
                                [power, label]
                            }).inner;
                            responses.extend(footer);
                            responses
                        })
                    }));
                    // Labels and unused space share the release-only reorder lifecycle.
                    let responses = &strip.inner.inner.inner;
                    let control_press = ui.input(|i| { if i.pointer.any_down() { i.pointer.press_origin() } else { i.pointer.hover_pos() } }).is_some_and(|p| responses[..responses.len().saturating_sub(1)].iter().any(|r| r.rect.contains(p)));
                    if !control_press && controls.name_edit.is_none() {
                        crate::strip_reorder::arm_items(ui, owner, &strip.response, control.id, &original);
                        if let Some(label) = responses.last() { crate::strip_reorder::arm_items(ui, owner, label, control.id, &original); }
                    }
                    slots.push((control.id, strip.response.rect));
                    // Child controls own their pointer events; include them as well as strip padding.
                    for response in strip.inner.inner.inner.iter().chain([&strip.response]) {
                        crate::menus::ContextMenu::new(response).show(|ui| {
                            if ui.add_enabled(response.enabled(), egui::Button::new("Remove macro")).clicked() { remove = Some(index); ui.close(); }
                        });
                    }

                }
                add = daw_unit_ui::layout::unit_add_button(ui, "Add macro",
                    Vec2::new(add_width, strip_height)).clicked();
                if open {

                    let targets = modulation_targets(module);
                    modulation_panel::targeted_body_with_sources(ui, &mut module.modulations, &targets,
                        ModulationScope::Shared, compact, |target| controls.available.iter()
                            .find(|(id, _)| id.layer == controls.layer && Some(id.unit) == target)
                            .map_or(&[], |(_, sources)| sources.as_slice()));
                }
            });
        })
    }).inner;
    let mut ordered: Vec<_> = module
        .controls
        .iter()
        .filter(|c| c.present)
        .cloned()
        .collect();
    if let (Some((_, first)), Some((_, last))) = (slots.first(), slots.last()) {
        crate::strip_reorder::finish_items(
            ui,
            owner,
            &mut ordered,
            &slots,
            first.union(*last).intersect(ui.clip_rect()),
        );
        for (slot, value) in module
            .controls
            .iter_mut()
            .filter(|c| c.present)
            .zip(ordered)
        {
            *slot = value;
        }
    }
    module.enabled = enabled;
    module.collapsed = collapsed;
    modulation_panel::toggle(ui, &result, module.collapsed, &mut module.modulation_open);
    let power_menu = crate::unit_power::PowerMenu::from_ui(ui);
    crate::menus::ContextMenu::new(&result.header).show(|ui| {
        if let Some(menu) = &power_menu {
            menu.show(ui);
        }
        if installed && ui.button("Remove Macro component").clicked() {
            module.present = false;
            ui.close();
        }
    });
    if power_menu
        .as_ref()
        .is_some_and(|menu| menu.action().is_some())
    {
        crate::unit_power::schedule_focus(ui, &result.header);
    }
    if let Some(index) = remove {
        module.controls[index].present = false;
    }
    if add {
        module.add();
    }
    Some(result)
}

pub(super) fn modulation_targets(module: &MacroModuleSettings) -> Vec<modulation_panel::Target> {
    module
        .controls
        .iter()
        .enumerate()
        .filter(|(_, c)| c.present)
        .map(|(index, c)| {
            modulation_panel::Target::strip(
                ModulationParameter::MacroValue,
                c.id,
                index,
                c.display_name(index),
                "Value",
            )
        })
        .collect()
}
