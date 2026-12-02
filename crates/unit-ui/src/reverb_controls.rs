//! Discrete reverb selectors share labels, geometry and host gesture capture.
use crate::{control_capture, layout, menus::Dropdown, rows};
use egui::{Response, RichText, Ui, WidgetInfo, WidgetType};

pub(crate) fn switch(
    ui: &mut Ui,
    value: &mut bool,
    id: &'static str,
    label: &'static str,
    choices: [&'static str; 2],
    enabled: bool,
) -> Response {
    ui.add_enabled_ui(enabled, |ui| {
        rows::selector_row(ui, label, |ui| {
            let before = *value;
            let mut response = Dropdown::from_id_salt(id)
                .small_items()
                .truncate()
                .selected_text(
                    RichText::new(choices[usize::from(*value)]).size(layout::HEADER_FONT_SIZE),
                )
                .width(ui.available_width())
                .show_ui(ui, |ui| {
                    ui.selectable_value(value, false, choices[0]);
                    ui.selectable_value(value, true, choices[1]);
                })
                .response;
            if before != *value {
                response.mark_changed();
            }
            response.widget_info(|| {
                WidgetInfo::selected(WidgetType::ComboBox, ui.is_enabled(), *value, label)
            });
            control_capture::record(ui, &response);
            response
        })
    })
    .inner
}

pub(crate) struct FilterStrip<'a> {
    pub high_pass: bool,
    pub enabled: &'a mut bool,
    pub value: &'a mut f32,
    pub parameter: daw_unit_core::ModulationParameter,
    pub slope: &'a mut daw_unit_core::ReverbFilterSlope,
    pub marker: Option<&'a crate::knobs::ModulationMarker>,
    pub modulation_open: &'a mut bool,
}

impl FilterStrip<'_> {
    pub fn show(self, ui: &mut Ui, compact: bool, height: f32) -> [egui::Rect; 3] {
        use crate::knobs::{self, Knob};
        let (label, toggle, slope_label) = if self.high_pass {
            ("Hi-Pass", "Toggle Hi-Pass", "High-pass slope")
        } else {
            ("Lo-Pass", "Toggle Lo-Pass", "Low-pass slope")
        };
        let mut bounds = [egui::Rect::NOTHING; 3];
        if !compact {
            knobs::row(ui, &mut (), knobs::CHOICE_SIZE, |ui, _| {
                let response = ui.add_enabled(
                    *self.enabled,
                    Knob::new(
                        self.value,
                        crate::parameter_knobs::destination(self.parameter),
                    )
                    .modulated(self.marker, self.modulation_open),
                );
                bounds[0] = response.rect;
                response
            });
            ui.allocate_response(
                egui::vec2(ui.available_width(), knobs::CHOICE_SIZE),
                egui::Sense::hover(),
            );
            bounds[2] = filter_slope(ui, self.slope, *self.enabled, slope_label).rect;
        }
        rows::unit_footer(
            ui,
            if compact {
                height
            } else {
                layout::COMPACT_BUTTON_SIZE
            },
            |ui| {
                let mut response = rows::power_label(ui, label, toggle, *self.enabled);
                bounds[1] = response.rect;
                if response.clicked() {
                    *self.enabled = !*self.enabled;
                    response.mark_changed();
                }
                response
            },
        );
        bounds
    }
}

pub(crate) fn filter_slope(
    ui: &mut Ui,
    value: &mut daw_unit_core::ReverbFilterSlope,
    enabled: bool,
    _tooltip: &'static str,
) -> Response {
    ui.add_enabled_ui(enabled, |ui| {
        rows::selector_row(ui, "Slope", |ui| {
            let before = *value;
            let mut response = Dropdown::from_id_salt("filter-slope")
                .small_items()
                .truncate()
                .selected_text(RichText::new(value.label()).size(layout::HEADER_FONT_SIZE))
                .width(ui.available_width())
                .show_ui(ui, |ui| {
                    for slope in daw_unit_core::ReverbFilterSlope::ALL {
                        ui.selectable_value(value, slope, slope.label());
                    }
                })
                .response;
            if before != *value {
                response.mark_changed();
            }
            response.widget_info(|| {
                WidgetInfo::selected(WidgetType::ComboBox, ui.is_enabled(), true, "Slope")
            });
            control_capture::record(ui, &response);
            response
        })
    })
    .inner
}

pub(crate) fn plate_drive_mode(
    ui: &mut Ui,
    value: &mut daw_unit_core::PlateDriveMode,
    enabled: bool,
) -> Response {
    ui.add_enabled_ui(enabled, |ui| {
        rows::selector_row(ui, "Mode", |ui| {
            let before = *value;
            let mut response = Dropdown::from_id_salt("plate-drive-mode")
                .small_items()
                .truncate()
                .selected_text(RichText::new(value.label()).size(layout::HEADER_FONT_SIZE))
                .width(ui.available_width())
                .show_ui(ui, |ui| {
                    for mode in daw_unit_core::PlateDriveMode::ALL {
                        ui.selectable_value(value, mode, mode.label());
                    }
                })
                .response;
            if before != *value {
                response.mark_changed();
            }
            response.widget_info(|| {
                WidgetInfo::selected(WidgetType::ComboBox, ui.is_enabled(), true, "Mode")
            });
            control_capture::record(ui, &response);
            response
        })
    })
    .inner
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Pos2, Rect, Vec2};
    #[test]
    fn reverb_selectors_use_full_strip_width_and_standard_label_above() {
        fn labels(shape: &egui::Shape, output: &mut Vec<(String, Rect)>) {
            match shape {
                egui::Shape::Text(text) => output.push((
                    text.galley.text().to_owned(),
                    text.galley.rect.translate(text.pos.to_vec2()),
                )),
                egui::Shape::Vec(shapes) => {
                    for shape in shapes {
                        labels(shape, output)
                    }
                }
                _ => {}
            }
        }
        for plate in [true, false] {
            for scale in [1.0, 1.5, 2.0] {
                let ctx = egui::Context::default();
                crate::theme::configure(&ctx);
                crate::fonts::configure(&ctx);
                ctx.set_pixels_per_point(scale);
                let mut controls = Vec::new();
                let mut out = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(Rect::from_min_size(
                            Pos2::ZERO,
                            Vec2::new(
                                if plate {
                                    crate::plate_reverb::STRIP_COUNT as f32
                                        * layout::UNIT_STRIP_WIDTH
                                } else {
                                    crate::ambient_reverb::STRIP_COUNT as f32
                                        * layout::UNIT_STRIP_WIDTH
                                },
                                218.0,
                            ),
                        )),
                        ..Default::default()
                    },
                    |ui| {
                        if plate {
                            let mut settings = daw_unit_core::PlateReverbSettings::default();
                            let b = crate::plate_reverb::show(
                                ui,
                                &mut settings,
                                false,
                                layout::unit_control_height(),
                                &std::array::from_fn(|_| None),
                                0.0.into(),
                            );
                            for (slot, label) in [
                                (8, "Tail"),
                                (9, "Color"),
                                (11, "Quality"),
                                (14, "Slope"),
                                (15, "Slope"),
                                (16, "Mode"),
                            ] {
                                controls.push((label, b.controls[slot]));
                            }
                        } else {
                            let mut settings = daw_unit_core::AmbientReverbSettings::default();
                            let b = crate::ambient_reverb::show(
                                ui,
                                &mut settings,
                                false,
                                layout::unit_control_height(),
                                &std::array::from_fn(|_| None),
                                0.0.into(),
                            );
                            controls.push(("Quality", b.controls[7]));
                            controls.push(("Slope", b.controls[9]));
                        }
                    },
                );
                let mut texts = Vec::new();
                for shape in &out.shapes {
                    labels(&shape.shape, &mut texts);
                }
                for (name, control) in controls {
                    assert!((control.width() - 70.0).abs() < 0.6, "{name}: {control:?}");
                    assert!(
                        texts.iter().any(|(label, rect)| label == name
                            && rect.bottom() <= control.top() + 0.5
                            && (rect.center().x - control.center().x).abs() < 0.6),
                        "{name}: label must be centered above its selector"
                    );
                }
                out.textures_delta.clear();
            }
        }
    }
}
