//! Headerless multiband exciter controls shared by native hosts.
use crate::{
    knobs::{self, Knob, ModulationMarker},
    layout as panels, menus, meters, parameter_knobs, rows,
};
use daw_unit_core::{
    ExciterBand, ExciterMode, ExciterSettings, ExciterShape, ModulationParameter as P,
};
use egui::{Rect, Response, Ui, Vec2};
pub struct Bounds {
    pub rect: Rect,
    pub bands: Vec<Rect>,
    pub band_meters: Vec<Rect>,
    pub band_responses: Vec<Response>,
    pub modes: Vec<Rect>,
    pub shapes: Vec<Rect>,
    pub knobs: Vec<[Rect; 4]>,
    pub power: Vec<Rect>,
    pub solo: Vec<Rect>,
    pub add: Rect,
    pub output: Rect,
    pub output_knobs: [Rect; 2],
    pub meter: Rect,
}
impl Default for Bounds {
    fn default() -> Self {
        Self {
            rect: Rect::NOTHING,
            bands: Vec::new(),
            band_meters: Vec::new(),
            band_responses: Vec::new(),
            modes: Vec::new(),
            shapes: Vec::new(),
            knobs: Vec::new(),
            power: Vec::new(),
            solo: Vec::new(),
            add: Rect::NOTHING,
            output: Rect::NOTHING,
            output_knobs: [Rect::NOTHING; 2],
            meter: Rect::NOTHING,
        }
    }
}
pub struct Controls<'a> {
    pub solos: &'a mut [bool],
    pub band_markers: &'a [[Option<ModulationMarker>; 3]],
    pub band_levels: &'a [f32],
    pub output_markers: &'a [Option<ModulationMarker>; 2],
    pub level: meters::OutputLevel<'a>,
}
fn band_menu(response: &Response, solo: &mut bool, remove: &mut bool, removable: bool) {
    menus::ContextMenu::new(response).show(|ui| {
        if ui.selectable_label(*solo, "Solo band").clicked() {
            *solo = !*solo;
            ui.close();
        }
        if ui
            .add_enabled(removable, egui::Button::new("Remove band"))
            .clicked()
        {
            *remove = true;
            ui.close();
        }
    });
}
struct BandControls<'a> {
    markers: &'a [Option<ModulationMarker>; 3],
    mid_frequency: f32,
    open: &'a mut bool,
    solo: &'a mut bool,
    enabled: bool,
    removable: bool,
}
struct BandBounds {
    response: Option<Response>,
    section: Rect,
    mode: Rect,
    shape: Rect,
    knobs: [Rect; 4],
    power: Rect,
    solo: Rect,
    remove: bool,
}
fn band(
    ui: &mut Ui,
    s: &mut ExciterBand,
    index: usize,
    dimensions: (bool, f32),
    c: BandControls<'_>,
) -> BandBounds {
    let (compact, height) = dimensions;
    let mut b = BandBounds {
        response: None,
        section: Rect::NOTHING,
        mode: Rect::NOTHING,
        shape: Rect::NOTHING,
        knobs: [Rect::NOTHING; 4],
        power: Rect::NOTHING,
        solo: Rect::NOTHING,
        remove: false,
    };
    let strip = ui.scope_builder(
        egui::UiBuilder::new().sense(egui::Sense::click_and_drag()),
        |ui| {
            panels::unit_strip_with_width(
                ui,
                height,
                panels::unit_columns_width(2),
                egui::UiBuilder::new()
                    .id_salt(s.id)
                    .sense(egui::Sense::click_and_drag()),
                |ui| {
                    ui.spacing_mut().item_spacing =
                        Vec2::splat(f32::from(crate::theme::TOOLBAR_PADDING));
                    if !compact {
                        ui.horizontal_top(|ui| {
                            let spacing = ui.spacing_mut();
                            spacing.button_padding.x = 2.0;
                            spacing.icon_width = 8.0;
                            spacing.icon_spacing = 1.0;
                            let width = ((ui.available_width() - ui.spacing().item_spacing.x)
                                * 0.5)
                                .floor();
                            b.shape = ui
                                .allocate_ui_with_layout(
                                    Vec2::new(width, 0.0),
                                    egui::Layout::top_down(egui::Align::Min),
                                    |ui| {
                                        rows::selector_row(ui, "Shape", |ui| {
                                            menus::Dropdown::from_id_salt("shape")
                                                .small_items()
                                                .selected_text(
                                                    egui::RichText::new(s.shape.label()).small(),
                                                )
                                                .width(ui.available_width())
                                                .truncate()
                                                .show_ui(ui, |ui| {
                                                    for shape in ExciterShape::ALL {
                                                        ui.selectable_value(
                                                            &mut s.shape,
                                                            shape,
                                                            shape.label(),
                                                        );
                                                    }
                                                })
                                                .response
                                        })
                                    },
                                )
                                .inner
                                .rect;
                            b.mode = ui
                                .allocate_ui_with_layout(
                                    Vec2::new(ui.available_width(), 0.0),
                                    egui::Layout::top_down(egui::Align::Min),
                                    |ui| {
                                        rows::selector_row(ui, "Clip mode", |ui| {
                                            menus::Dropdown::from_id_salt("mode")
                                                .small_items()
                                                .selected_text(
                                                    egui::RichText::new(s.mode.label()).small(),
                                                )
                                                .width(ui.available_width())
                                                .truncate()
                                                .show_ui(ui, |ui| {
                                                    for value in ExciterMode::ALL {
                                                        ui.selectable_value(
                                                            &mut s.mode,
                                                            value,
                                                            value.label(),
                                                        );
                                                    }
                                                })
                                                .response
                                        })
                                    },
                                )
                                .inner
                                .rect;
                        });
                        panels::unit_columns(ui, 2, |ui, col| {
                            if col == 0 {
                                let independent = matches!(
                                    s.shape,
                                    ExciterShape::LowShelf | ExciterShape::HighShelf
                                );
                                let mut frequency = if s.shape == ExciterShape::MidShelf {
                                    c.mid_frequency
                                } else {
                                    s.frequency_hz
                                };
                                let hint = if s.shape == ExciterShape::MidShelf {
                                    "Mid Shelf follows the frequencies of the strips on either side"
                                } else {
                                    "Full Range uses the entire spectrum"
                                };
                                let response = knobs::row(
                                    ui,
                                    &mut frequency,
                                    knobs::CHOICE_SIZE,
                                    |ui, value| {
                                        ui.add_enabled(
                                            independent,
                                            Knob::new(
                                                value,
                                                parameter_knobs::destination(P::EqBandFrequency)
                                                    .reset_to(s.shape.default_frequency()),
                                            ),
                                        )
                                    },
                                )
                                .on_disabled_hover_text(hint);
                                if independent && response.changed() {
                                    s.frequency_hz = frequency;
                                }
                                b.knobs[0] = response.rect;
                            }
                            for (row, target) in if col == 0 {
                                [(2, 0)].as_slice()
                            } else {
                                [(1, 2), (3, 1)].as_slice()
                            } {
                                let spec = parameter_knobs::destination(P::EXCITER[*target]);
                                let spec = match *target {
                                    1 => spec.named("Level"),
                                    2 => spec.named("Mix").reset_to(0.0),
                                    _ => spec,
                                };
                                let value = match *target {
                                    0 => &mut s.gain,
                                    1 => &mut s.level_db,
                                    _ => &mut s.mix,
                                };
                                let response =
                                    knobs::row(ui, value, knobs::CHOICE_SIZE, |ui, value| {
                                        ui.add(
                                            Knob::new(value, spec)
                                                .modulated(c.markers[*target].as_ref(), c.open),
                                        )
                                    });
                                band_menu(&response, c.solo, &mut b.remove, c.removable);
                                b.knobs[*row] = response.rect;
                            }
                        });
                    }
                    rows::unit_footer(
                        ui,
                        if compact {
                            height
                        } else {
                            panels::COMPACT_BUTTON_SIZE
                        },
                        |ui| {
                            let button_size = panels::COMPACT_BUTTON_SIZE;
                            ui.spacing_mut().item_spacing.x = 4.0;
                            let width = ui.available_width() - button_size - 8.0;
                            let response = ui
                                .allocate_ui_with_layout(
                                    Vec2::new(width, button_size),
                                    egui::Layout::left_to_right(egui::Align::Center),
                                    |ui| {
                                        rows::power_label(
                                            ui,
                                            &format!("B{}", index + 1),
                                            &format!("Toggle exciter band {}", index + 1),
                                            s.enabled,
                                        )
                                    },
                                )
                                .inner;
                            if response.clicked() {
                                s.enabled = !s.enabled;
                            }
                            band_menu(&response, c.solo, &mut b.remove, c.removable);
                            b.power = response.rect;
                            let response = ui
                                .add_enabled_ui(c.enabled, |ui| {
                                    rows::band_solo(
                                        ui,
                                        &format!("Solo exciter band {}", index + 1),
                                        c.solo,
                                    )
                                })
                                .inner;
                            band_menu(&response, c.solo, &mut b.remove, c.removable);
                            b.solo = response.rect;
                        },
                    );
                },
            )
        },
    );
    b.section = strip.response.rect;
    b.response = Some(strip.response);
    b
}
fn output(
    ui: &mut Ui,
    s: &mut ExciterSettings,
    dimensions: (bool, f32),
    markers: &[Option<ModulationMarker>; 2],
    level: meters::OutputLevel<'_>,
    b: &mut Bounds,
) {
    let (compact, height) = dimensions;
    b.output = panels::unit_strip(ui, height, egui::UiBuilder::new().id_salt("out"), |ui| {
        if !compact {
            for (i, p) in [P::Level, P::DryWet].into_iter().enumerate() {
                b.output_knobs[i] = knobs::row(ui, s, knobs::CHOICE_SIZE, |ui, s| {
                    let v = if i == 0 {
                        &mut s.level_db
                    } else {
                        &mut s.dry_wet
                    };
                    ui.add(
                        Knob::new(v, parameter_knobs::destination(p))
                            .modulated(markers[i].as_ref(), &mut s.modulation_open),
                    )
                })
                .rect;
            }
        }
        rows::unit_footer(
            ui,
            if compact {
                height
            } else {
                panels::COMPACT_BUTTON_SIZE
            },
            |ui| {
                rows::unit_label(ui, "Out");
            },
        );
    })
    .response
    .rect;

    if !compact {
        b.meter = meters::effect_output_level(ui, b.output, panels::PANEL_MARGIN, level, s.enabled);
    }
}
pub fn show(
    ui: &mut Ui,
    s: &mut ExciterSettings,
    dimensions: (bool, f32),
    c: Controls<'_>,
) -> Bounds {
    let mut b = Bounds::default();
    let mut remove = None;
    b.rect = ui
        .horizontal_top(|ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            for i in 0..s.bands.len() {
                let mut unused = false;
                let empty = std::array::from_fn(|_| None);
                let left = i
                    .checked_sub(1)
                    .map_or(20.0, |index| s.bands[index].frequency_hz);
                let right = s
                    .bands
                    .get(i + 1)
                    .map_or(20_000.0, |band| band.frequency_hz);
                let controls = BandControls {
                    mid_frequency: (left * right).sqrt(),
                    markers: c.band_markers.get(i).unwrap_or(&empty),
                    open: &mut s.modulation_open,
                    solo: c.solos.get_mut(i).unwrap_or(&mut unused),
                    enabled: s.enabled,
                    removable: s.bands.len() > 1,
                };
                let band = band(ui, &mut s.bands[i], i, dimensions, controls);
                if band.remove {
                    remove = Some(s.bands[i].id);
                }

                b.band_responses.push(band.response.unwrap());
                let rail = meters::unit_monitor_rail(band.section, panels::PANEL_MARGIN);
                meters::band_level_rail(
                    ui,
                    rail,
                    &format!("Band {}", i + 1),
                    meters::unit_reading(s.enabled, c.band_levels.get(i).copied().unwrap_or(0.0)),
                    s.bands[i].enabled,
                );
                b.band_meters.push(rail);
                b.bands.push(band.section);
                b.modes.push(band.mode);
                b.shapes.push(band.shape);
                b.knobs.push(band.knobs);
                b.power.push(band.power);
                b.solo.push(band.solo);
            }
            let add = panels::unit_add_strip(ui, dimensions.1, "Add exciter band");
            b.add = add.inner.rect;

            if add.inner.clicked() {
                s.add_band();
            }
            output(ui, s, dimensions, c.output_markers, c.level, &mut b);
        })
        .response
        .rect;
    if let Some(id) = remove {
        s.remove_band(id);
    }
    b
}
