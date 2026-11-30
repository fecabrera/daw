use crate::{icons, knobs, modulation_panel, panels, rows};
use daw_core::AmplitudeSettings;
use egui::{Ui, Vec2};
pub(super) struct Unit {
    pub panel: panels::UnitResponse<Option<crate::envelope_panel::Body>>,
    pub split: bool,
}
pub(super) fn unit(
    ui: &mut Ui,
    settings: &mut AmplitudeSettings,
    sources: &[modulation_panel::Source],
    height: f32,
    compact: bool,
    live: Option<daw_engine::ModulationSnapshot>,
    can_split: bool,
) -> Option<Unit> {
    if !settings.present {
        return None;
    }
    let result = ui
        .scope_builder(
            egui::UiBuilder::new()
                .id_salt("amplitude")
                .ui_stack_info(egui::UiStackInfo::default().with_tag("unit-modulation-button")),
            |ui| {
                let open = settings.modulation_open;
                let name = if settings.contour.is_some() { "Amplitude Envelope" } else { "Amplitude" };
                let mut enabled = settings.enabled;
                let mut collapsed = settings.collapsed;
                let result = panels::PanelStyle {
                    margin: 0,
                    ..Default::default()
                }
                .unit(
                    ui,
                    (name, compact),
                    height,
                    &mut enabled,
                    &mut collapsed,
                    |ui| {
                        if let Some(contour) = settings.contour {
                            let mut envelope = daw_core::EnvelopeInstance {
                                id: daw_core::Id::nil(),
                                present: settings.present,
                                enabled: settings.enabled,
                                collapsed: settings.collapsed,
                                mode: daw_core::EnvelopeMode::PerNote,
                                modulation_open: settings.modulation_open,
                                settings: contour,
                                modulations: std::mem::take(&mut settings.modulations),
                            };
                            let body = crate::envelope_panel::body(
                                ui, &mut envelope, None, compact,
                                &crate::envelope_panel::Controls { sources, live },
                            );
                            settings.contour = Some(envelope.settings);
                            settings.modulations = envelope.modulations;
                            settings.modulation_open = envelope.modulation_open;
                            return Some(body);
                        }
                        let marker = modulation_panel::marker(
                            &settings.modulations,
                            sources,
                            daw_core::ModulationParameter::Amplitude,
                            settings.level,
                            settings.enabled,
                            None,
                            [live.map(|values| values[0]), None],
                        );
                        ui.horizontal_top(|ui| {
                            ui.spacing_mut().item_spacing.x = 0.0;
                            daw_unit_ui::layout::unit_strip_frame(ui).inner_margin(10).show(ui, |ui| {
                                ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                                    ui.spacing_mut().item_spacing.y =
                                        f32::from(crate::theme::TOOLBAR_PADDING);
                                    ui.set_width(crate::midi_editor::UNIT_STRIP_WIDTH - 20.0);
                                    ui.set_min_height(crate::envelope_panel::body_height(compact));
                                    if !compact {
                                        knobs::row(ui, settings, knobs::CHOICE_SIZE, |ui, s| {
                                            ui.add(
                                                knobs::Knob::new(
                                                    &mut s.level,
                                                    crate::parameter_knobs::destination(daw_core::ModulationParameter::Amplitude),
                                                )
                                                .modulated(marker.as_ref(), &mut s.modulation_open),
                                            )
                                        });
                                        for _ in 0..2 {
                                            ui.allocate_exact_size(
                                                Vec2::new(ui.available_width(), knobs::CHOICE_SIZE),
                                                egui::Sense::hover(),
                                            );
                                        }
                                    }
                                    rows::centered(
                                        ui,
                                        if compact {
                                            crate::envelope_panel::body_height(true)
                                        } else {
                                            icons::COMPACT_BUTTON_SIZE
                                        },
                                        |ui| rows::unit_label(ui, "Level"),
                                    );
                                });
                            });
                            if open {

                                modulation_panel::body(
                                    ui,
                                    &mut settings.modulations,
                                    sources,
                                    <daw_unit_core::AmplitudeSettings as daw_unit_core::ModulationDestinationSettings>::MODULATION_PARAMETERS, <daw_unit_core::AmplitudeSettings as daw_unit_core::ModulationDestinationSettings>::MODULATION_SCOPE,
                                    compact,
                                );
                            }
                        });
                        None
                    },
                );
                settings.enabled = enabled;
                settings.collapsed = collapsed;
                modulation_panel::toggle(
                    ui,
                    &result,
                    settings.collapsed,
                    &mut settings.modulation_open,
                );
                result
            },
        )
        .inner;
    let power_menu = crate::unit_power::PowerMenu::from_ui(ui);
    let menu = crate::menus::ContextMenu::new(&result.header).show(|ui| {
        if let Some(menu) = &power_menu {
            menu.show(ui);
        }
        if settings.contour.is_some()
            && ui
                .add_enabled(
                    can_split && ui.input(|input| input.focused),
                    egui::Button::new("Split into Amplitude and Envelope"),
                )
                .clicked()
        {
            ui.close();
            return true;
        }
        let remove = if settings.contour.is_some() {
            "Remove amplitude envelope"
        } else {
            "Remove amplitude"
        };
        if ui.button(remove).clicked() {
            settings.present = false;
            ui.close();
        }
        false
    });
    let split = menu.is_some_and(|menu| menu.inner);
    if split {
        // The combined header and the popup disappear. Clear their focus before
        // publishing the replacement so accessibility never references a stale ID.
        ui.memory_mut(|memory| {
            if let Some(id) = memory.focused() {
                memory.surrender_focus(id);
            }
        });
    } else if power_menu
        .as_ref()
        .is_some_and(|menu| menu.action().is_some())
    {
        crate::unit_power::schedule_focus(ui, &result.header);
    }

    Some(Unit {
        panel: result,
        split,
    })
}
