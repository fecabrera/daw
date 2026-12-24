//! Conditional audio-to-control settings in the existing destination-owned connection.
use crate::{
    knobs::{self, Knob, KnobSpec},
    rows, theme,
};
use daw_core::{Id, Project, SidechainSource};
use daw_unit_core::*;
use egui::{Context, Ui};
use std::collections::HashMap;

#[derive(Clone, Default)]
pub(super) struct SourceContext {
    pub choices: Vec<SidechainSource>,
    pub readings: HashMap<(Id, Id), [f32; 4]>,
}
fn key() -> egui::Id {
    egui::Id::new("audio-sidechain-source-context")
}
pub(super) fn context(ctx: &Context) -> SourceContext {
    ctx.data(|d| d.get_temp(key())).unwrap_or_default()
}
impl crate::DawUi {
    pub(super) fn sidechain_context(&self, ctx: &Context, destination: Id) {
        let project = &self.session.project;
        let choices = project.sidechain_sources(destination);
        let readings = project
            .audio_sidechain_routes()
            .iter()
            .filter_map(|(_, r)| {
                let source = r.sidechain?.track;
                if !project.has_sidechain_source(source) {
                    return None;
                }
                self.output
                    .as_ref()?
                    .sidechain_reading(r.id, source)
                    .map(|reading| ((r.id, source), reading))
            })
            .collect();
        ctx.data_mut(|d| d.insert_temp(key(), SourceContext { choices, readings }));
    }
}
pub(super) fn source_label(ui: &Ui, settings: AudioSidechain) -> String {
    let context = context(ui.ctx());
    let Some(source) = context.choices.iter().find(|s| s.id == settings.track) else {
        return "Unavailable".into();
    };
    if let Some(beat) = source.beat
        && let Some(parent) = context.choices.iter().find(|s| s.id == beat)
    {
        return if beat == source.id {
            format!("{} · All", parent.name)
        } else {
            format!("{} · {}", source.name, parent.name)
        };
    }
    format!("{} · {}", source.group, source.name)
}

fn submenu(label: &str, ui: &Ui) -> egui::containers::menu::SubMenuButton<'static> {
    egui::containers::menu::SubMenuButton::from_button(
        egui::Button::new(egui::RichText::new(label).small())
            .right_text(
                crate::icons::Lucide::ChevronRight
                    .size(crate::icons::TOOLBAR_ICON_SIZE)
                    .image(),
            )
            .image_tint_follows_text_color(true),
    )
    .config(
        egui::containers::menu::MenuConfig::new().style(crate::menus::small_popup_style(ui.ctx())),
    )
}

pub(super) fn source_menu(
    ui: &mut Ui,
    source: &mut Option<ModulationSourceId>,
    settings: &mut Option<AudioSidechain>,
) {
    let ctx = context(ui.ctx());
    let mut choice_button = |ui: &mut Ui, choice: &SidechainSource, text: &str| {
        let response = ui.add_enabled(
            choice.available,
            egui::Button::new(egui::RichText::new(text).small())
                .selected(settings.is_some_and(|s| s.track == choice.id)),
        );
        let response = if choice.available {
            response
        } else {
            response.on_hover_text("Feedback cycle")
        };
        if response.clicked() {
            *source = None;
            if settings.is_none_or(|s| s.track != choice.id) {
                *settings = Some(AudioSidechain::new(choice.id));
            }
            ui.close();
        }
    };
    for group in ["Tracks", "Groups", "Returns"] {
        let roots = || {
            ctx.choices
                .iter()
                .filter(|s| s.group == group && s.beat.is_none_or(|beat| beat == s.id))
        };
        if roots().next().is_none() {
            continue;
        }
        submenu(group, ui).ui(ui, |ui| {
            let width = crate::modulation_panel::source_menu_width(
                ui,
                roots().map(|s| s.name.as_str()),
                roots().any(|s| s.beat.is_some()),
            );
            crate::menus::layout(ui, width, |ui| {
                for choice in roots() {
                    if let Some(beat) = choice.beat {
                        let rows = || {
                            ctx.choices
                                .iter()
                                .filter(|s| s.beat == Some(beat) && s.id != beat)
                        };
                        ui.push_id(beat, |ui| {
                            submenu(&choice.name, ui).ui(ui, |ui| {
                                let width = crate::modulation_panel::source_menu_width(
                                    ui,
                                    std::iter::once("All").chain(rows().map(|s| s.name.as_str())),
                                    false,
                                );
                                crate::menus::layout(ui, width, |ui| {
                                    choice_button(ui, choice, "All");
                                    if rows().next().is_some() {
                                        crate::menus::separator(ui);
                                    }
                                    for row in rows() {
                                        ui.push_id(row.id, |ui| choice_button(ui, row, &row.name));
                                    }
                                });
                            });
                        });
                    } else {
                        ui.push_id(choice.id, |ui| choice_button(ui, choice, &choice.name));
                    }
                }
            });
        });
    }
}
fn select<T: Copy + PartialEq>(ui: &mut Ui, name: &str, value: &mut T, choices: &[(T, &str)]) {
    let _ = select_response(ui, name, value, choices);
}
fn select_response<T: Copy + PartialEq>(
    ui: &mut Ui,
    name: &str,
    value: &mut T,
    choices: &[(T, &str)],
) -> egui::Response {
    // Keep the shared knob columns fixed. Selectors use the padding around each
    // column, matching the padded width of the ordinary Mod connection strip.
    let (slot, _) = ui.allocate_exact_size(
        egui::vec2(ui.available_width(), knobs::CHOICE_SIZE),
        egui::Sense::hover(),
    );
    let inset =
        daw_unit_ui::layout::unit_column_gap() - f32::from(daw_unit_ui::layout::PANEL_MARGIN);
    let mut expanded = ui.new_child(
        egui::UiBuilder::new()
            .id_salt(name)
            .max_rect(slot.expand2(egui::vec2(inset, 0.0)))
            .layout(egui::Layout::top_down(egui::Align::Center)),
    );
    crate::modulation_panel::selector_row(&mut expanded, name, |ui| {
        crate::menus::Dropdown::from_id_salt(name)
            .small_items()
            .selected_text(
                egui::RichText::new(
                    choices
                        .iter()
                        .find(|(v, _)| v == value)
                        .map_or("", |(_, s)| *s),
                )
                .small(),
            )
            .width(ui.available_width())
            .truncate()
            .show_ui(ui, |ui| {
                for (v, label) in choices {
                    ui.selectable_value(value, *v, egui::RichText::new(*label).small());
                }
            })
            .response
    })
}
fn number(
    ui: &mut Ui,
    value: &mut f32,
    name: &'static str,
    range: std::ops::RangeInclusive<f32>,
    default: f32,
    unit: &'static str,
) {
    let format: fn(f32) -> String = match unit {
        "ms" => knobs::format_time,
        _ => |v| format!("{v:.1} dB"),
    };
    let previous = *value;
    let editable = range.start() < range.end();
    let paint_range = if editable {
        range.clone()
    } else {
        *range.start()..=*range.end() + 1.0
    };
    ui.add_enabled_ui(editable, |ui| {
        knobs::row(ui, value, knobs::CHOICE_SIZE, |ui, v| {
            ui.add(Knob::new(
                v,
                KnobSpec::new(
                    name,
                    paint_range,
                    default.clamp(*range.start(), *range.end()),
                    0.1,
                )
                .format(format)
                .value_label(format),
            ))
        })
    });
    // Clamp after the shared knob's floating-point range conversion. A rejected
    // gesture stays a no-op rather than reaching project validation as an error.
    if *value != previous {
        *value = if value.is_finite() {
            value.clamp(*range.start(), *range.end())
        } else {
            previous
        };
    }
}

fn filter_frequency(
    ui: &mut Ui,
    value: &mut f32,
    name: &'static str,
    reset: f32,
    limits: std::ops::RangeInclusive<f32>,
) -> egui::Response {
    let spec = daw_unit_ui::parameter_knobs::frequency(name, reset);
    ui.add_enabled_ui(limits.start() < limits.end(), |ui| {
        knobs::row(ui, value, knobs::CHOICE_SIZE, |ui, value| {
            ui.add(Knob::new(value, spec).limited_to(limits))
        })
    })
    .inner
}
pub(super) fn body(ui: &mut Ui, route: Id, s: &mut AudioSidechain, compact: bool) {
    let height = crate::envelope_panel::body_height(compact);
    let live = context(ui.ctx()).readings.get(&(route, s.track)).copied();
    for section in 0..4 {
        ui.push_id((route, "audio-mapping", section), |ui| {
            daw_unit_ui::layout::unit_strip_with_width(
                ui,
                height,
                if section < 2 {
                    daw_unit_ui::layout::UNIT_STRIP_WIDTH
                } else if section == 3 {
                    daw_unit_ui::spectrum_graph::WIDTH
                } else {
                    daw_unit_ui::layout::unit_columns_width(2)
                },
                egui::UiBuilder::new(),
                |ui| {
                    ui.spacing_mut().item_spacing.y = f32::from(theme::TOOLBAR_PADDING);
                    if !compact {
                        if section == 3 {
                            crate::audio_sidechain_graph::show(ui, s, live);
                        } else {
                            daw_unit_ui::layout::unit_columns(
                                ui,
                                if section < 2 { 1 } else { 2 },
                                |ui, column| {
                                    for row in 0..if section == 2 { 2 } else { 3 } {
                                        ui.push_id(row, |ui| match (section, column, row) {
                                            (0, 0, 0) => select(
                                                ui,
                                                "Tap",
                                                &mut s.tap,
                                                &[
                                                    (SidechainTap::PreFader, "Pre-fader"),
                                                    (SidechainTap::PostFader, "Post-fader"),
                                                ],
                                            ),
                                            (0, 0, 1) => select(
                                                ui,
                                                "Channel",
                                                &mut s.channel,
                                                &[
                                                    (SidechainChannel::Stereo, "Stereo"),
                                                    (SidechainChannel::Left, "Left"),
                                                    (SidechainChannel::Right, "Right"),
                                                    (SidechainChannel::Mid, "Mid"),
                                                    (SidechainChannel::Side, "Side"),
                                                ],
                                            ),
                                            (0, 0, 2) => {
                                                detection_mode(ui, &mut s.detector);
                                            }
                                            (1, 0, 0) => {
                                                let maximum =
                                                    (s.low_pass_hz - 0.1).max(s.high_pass_hz);
                                                ui.add_enabled_ui(s.filter, |ui| {
                                                    filter_frequency(
                                                        ui,
                                                        &mut s.high_pass_hz,
                                                        "High-pass",
                                                        30.0,
                                                        20.0..=maximum,
                                                    )
                                                });
                                            }
                                            (1, 0, 1) => {
                                                let minimum =
                                                    (s.high_pass_hz + 0.1).min(s.low_pass_hz);
                                                ui.add_enabled_ui(s.filter, |ui| {
                                                    filter_frequency(
                                                        ui,
                                                        &mut s.low_pass_hz,
                                                        "Low-pass",
                                                        20_000.0,
                                                        minimum..=20_000.0,
                                                    )
                                                });
                                            }
                                            (2, 0, 0) => {
                                                let maximum = (s.upper_db - 0.1).max(s.lower_db);
                                                number(
                                                    ui,
                                                    &mut s.lower_db,
                                                    "Lower input",
                                                    -120.0..=maximum,
                                                    -36.0,
                                                    "dB",
                                                );
                                            }
                                            (2, 1, 0) => {
                                                let minimum = (s.lower_db + 0.1).min(s.upper_db);
                                                number(
                                                    ui,
                                                    &mut s.upper_db,
                                                    "Upper input",
                                                    minimum..=24.0,
                                                    -6.0,
                                                    "dB",
                                                );
                                            }
                                            (2, 0, 1) => number(
                                                ui,
                                                &mut s.attack_ms,
                                                "Attack",
                                                0.0..=10_000.0,
                                                5.0,
                                                "ms",
                                            ),
                                            (2, 1, 1) => number(
                                                ui,
                                                &mut s.release_ms,
                                                "Release",
                                                0.0..=10_000.0,
                                                120.0,
                                                "ms",
                                            ),
                                            _ => {
                                                ui.allocate_exact_size(
                                                    egui::Vec2::splat(knobs::CHOICE_SIZE),
                                                    egui::Sense::hover(),
                                                );
                                            }
                                        });
                                    }
                                },
                            );
                            if section == 2 {
                                curve_selector_row(ui, &mut s.curve);
                            }
                        }
                    }
                    rows::unit_footer(
                        ui,
                        if compact {
                            height
                        } else {
                            crate::icons::COMPACT_BUTTON_SIZE
                        },
                        |ui| {
                            if section == 1 {
                                let power = rows::power_label(
                                    ui,
                                    "Filter",
                                    if s.filter {
                                        "Disable filter"
                                    } else {
                                        "Enable filter"
                                    },
                                    s.filter,
                                );
                                if power.clicked() {
                                    s.filter = !s.filter;
                                }
                                power
                            } else if section == 2 {
                                mapping_footer(ui, &mut s.invert)
                            } else {
                                rows::unit_label(
                                    ui,
                                    ["Detector", "Filter", "Mapping", "Response"][section],
                                )
                            }
                        },
                    );
                },
            )
        });
    }
}

fn curve_selector_row(ui: &mut Ui, curve: &mut SidechainCurve) {
    let (slot, _) = ui.allocate_exact_size(
        egui::vec2(ui.available_width(), knobs::CHOICE_SIZE),
        egui::Sense::hover(),
    );
    let mut centered = ui.new_child(
        egui::UiBuilder::new()
            .id_salt("centered-curve")
            .max_rect(egui::Rect::from_center_size(
                slot.center(),
                egui::Vec2::splat(knobs::CHOICE_SIZE),
            ))
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    select(
        &mut centered,
        "Curve",
        curve,
        &[
            (SidechainCurve::Decibels, "dB"),
            (SidechainCurve::Amplitude, "Amplitude"),
        ],
    );
}

fn mapping_footer(ui: &mut Ui, invert: &mut bool) -> egui::Response {
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.x = daw_unit_ui::layout::UNIT_STRIP_GAP;
        ui.spacing_mut().interact_size.y = crate::icons::COMPACT_BUTTON_SIZE;
        ui.spacing_mut().button_padding = egui::vec2(3.0, 0.0);
        rows::unit_label(ui, "Mapping");
        let mut response = ui
            .add_sized(
                egui::Vec2::splat(crate::icons::COMPACT_BUTTON_SIZE),
                egui::Button::new(egui::RichText::new("I").small()).selected(*invert),
            )
            .on_hover_text(format!("Invert: {}", if *invert { "On" } else { "Off" }));
        response.widget_info(|| {
            egui::WidgetInfo::selected(
                egui::WidgetType::Button,
                response.enabled(),
                *invert,
                "Invert",
            )
        });
        if response.clicked() {
            *invert = !*invert;
            response.mark_changed();
        }
        response
    })
    .inner
}

fn detection_mode(ui: &mut Ui, detector: &mut SidechainDetector) -> egui::Response {
    let mut value = f32::from(*detector == SidechainDetector::Rms);
    let response = knobs::row(ui, &mut value, knobs::CHOICE_SIZE, |ui, value| {
        ui.add(Knob::new(
            value,
            KnobSpec::new("Detection mode", 0.0..=1.0, 0.0, 1.0)
                .two_way_labels("Peak", "RMS")
                .format(|v| {
                    if v == 0.0 {
                        "Peak".into()
                    } else {
                        "RMS".into()
                    }
                }),
        ))
    });
    if response.changed() {
        *detector = if value == 0.0 {
            SidechainDetector::Peak
        } else {
            SidechainDetector::Rms
        };
    }
    response
}

pub(super) fn append_sources(
    sources: &mut Vec<crate::modulation_panel::Source>,
    project: &Project,
) {
    for (_, route) in project.audio_sidechain_routes() {
        let s = route.sidechain.unwrap();
        let Some(name) = project.sidechain_source_name(s.track) else {
            continue;
        };
        let provider = SidechainProviderSettings {
            id: route.id,
            present: true,
            enabled: true,
        };
        let metadata = provider.modulation_source(s.track, "Audio sidechain", 0);
        sources.push(crate::modulation_panel::Source {
            audio: true,
            id: metadata.id,
            label: format!("Audio · {name}"),
            group: metadata.group,
            group_name: "Audio sidechain".into(),
            name,
            scope: metadata.scope,
            range: metadata.output.range,
            enabled: true,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn mapping_footer_invert_toggles_on_release_and_respects_disabled_ui() {
        let ctx = Context::default();
        crate::fonts::configure(&ctx);
        crate::theme::configure(&ctx);
        let mut invert = false;
        let draw = |invert: &mut bool, events: Vec<egui::Event>, enabled: bool| {
            let mut button = egui::Rect::NOTHING;
            let mut out = ctx.run_ui(
                egui::RawInput {
                    focused: true,
                    events,
                    ..Default::default()
                },
                |ui| {
                    ui.add_enabled_ui(enabled, |ui| {
                        rows::centered(ui, crate::icons::COMPACT_BUTTON_SIZE, |ui| {
                            ui.set_width(daw_unit_ui::layout::unit_columns_width(2) - 20.0);
                            button = mapping_footer(ui, invert).rect;
                        });
                    });
                },
            );
            let label = out
                .shapes
                .iter()
                .find_map(|s| match &s.shape {
                    egui::Shape::Text(t) if t.galley.text() == "Mapping" => {
                        Some(egui::Rect::from_min_size(t.pos, t.galley.size()))
                    }
                    _ => None,
                })
                .unwrap();
            let glyph = out
                .shapes
                .iter()
                .find_map(|s| match &s.shape {
                    egui::Shape::Text(t) if t.galley.text() == "I" => {
                        Some(t.pos + t.galley.size() * 0.5)
                    }
                    _ => None,
                })
                .unwrap();
            assert!(button.left() > label.right());
            assert!((glyph - button.center()).length() < 0.75);
            out.textures_delta.clear();
            button.center()
        };
        let pos = draw(&mut invert, vec![], true);
        let pointer = |pressed| egui::Event::PointerButton {
            pos,
            pressed,
            button: egui::PointerButton::Primary,
            modifiers: Default::default(),
        };
        draw(
            &mut invert,
            vec![egui::Event::PointerMoved(pos), pointer(true)],
            true,
        );
        assert!(!invert);
        draw(&mut invert, vec![pointer(false)], true);
        assert!(invert);
        draw(&mut invert, vec![pointer(true)], false);
        draw(&mut invert, vec![pointer(false)], false);
        assert!(invert);
    }
    #[test]
    fn detector_knob_uses_shared_discrete_keyboard_control_and_disabled_guard() {
        let ctx = Context::default();
        crate::fonts::configure(&ctx);
        crate::theme::configure(&ctx);
        let mut detector = SidechainDetector::Peak;
        let draw = |detector: &mut SidechainDetector, key: Option<egui::Key>, enabled: bool| {
            let events = key
                .into_iter()
                .map(|key| egui::Event::Key {
                    key,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: Default::default(),
                })
                .collect();
            let mut output = ctx.run_ui(
                egui::RawInput {
                    focused: true,
                    events,
                    ..Default::default()
                },
                |ui| {
                    ui.add_enabled_ui(enabled, |ui| {
                        detection_mode(ui, detector).request_focus();
                    });
                },
            );
            output.textures_delta.clear();
        };
        draw(&mut detector, None, true);
        assert_eq!(detector, SidechainDetector::Peak);
        draw(&mut detector, Some(egui::Key::ArrowUp), true);
        assert_eq!(detector, SidechainDetector::Rms);
        draw(&mut detector, Some(egui::Key::ArrowDown), false);
        assert_eq!(detector, SidechainDetector::Rms);
        draw(&mut detector, None, true);
        draw(&mut detector, Some(egui::Key::ArrowDown), true);
        assert_eq!(detector, SidechainDetector::Peak);
    }
    #[test]
    fn sidechain_cutoffs_use_log_frequency_keys_and_keep_the_full_scale() {
        for (name, reset, limits, key, expected) in [
            (
                "High-pass",
                30.0,
                20.0..=237.9,
                egui::Key::ArrowUp,
                100.0 * 2_f32.powf(1.0 / 24.0),
            ),
            (
                "Low-pass",
                20_000.0,
                30.1..=20_000.0,
                egui::Key::ArrowDown,
                100.0 * 2_f32.powf(-1.0 / 24.0),
            ),
        ] {
            let ctx = Context::default();
            crate::fonts::configure(&ctx);
            crate::theme::configure(&ctx);
            let mut value = 100.0;
            for events in [
                vec![],
                vec![egui::Event::Key {
                    key,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: Default::default(),
                }],
            ] {
                let mut output = ctx.run_ui(
                    egui::RawInput {
                        focused: true,
                        events,
                        ..Default::default()
                    },
                    |ui| {
                        filter_frequency(ui, &mut value, name, reset, limits.clone())
                            .request_focus();
                    },
                );
                output.textures_delta.clear();
                for endpoint in ["20", "20k"] {
                    assert!(output.shapes.iter().any(|shape| {
                        matches!(&shape.shape, egui::Shape::Text(text) if text.galley.text() == endpoint)
                    }));
                }
            }
            assert!(
                (value - expected).abs() < 0.001,
                "{name}: {value} vs {expected}"
            );
        }
    }

    #[test]
    fn sidechain_ordered_knobs_clamp_repeated_dragging_without_invalid_settings() {
        fn frame(
            ctx: &Context,
            settings: &mut AudioSidechain,
            events: Vec<egui::Event>,
        ) -> Vec<egui::Response> {
            let mut controls = Vec::new();
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(800.0, 400.0),
                    )),
                    events,
                    focused: true,
                    ..Default::default()
                },
                |ui| {
                    controls = daw_unit_ui::control_capture::scope(ui, |ui| {
                        ui.horizontal_top(|ui| {
                            ui.spacing_mut().item_spacing.x = 0.0;
                            body(ui, Id::from_u128(10), settings, false);
                        });
                    })
                    .1;
                },
            );
            out.textures_delta.clear();
            controls
                .into_iter()
                .filter(|r| {
                    (r.rect.width() - knobs::CHOICE_SIZE).abs() < 0.1
                        && (r.rect.height() - knobs::CHOICE_SIZE).abs() < 0.1
                })
                .collect()
        }
        for index in [1, 2, 3, 5] {
            let ctx = Context::default();
            crate::fonts::configure(&ctx);
            crate::theme::configure(&ctx);
            let mut settings = AudioSidechain::new(Id::new_v4());
            settings.filter = true;
            let controls = frame(&ctx, &mut settings, vec![]);
            assert_eq!(controls.len(), 7);
            let origin = controls[index].rect.center();
            frame(
                &ctx,
                &mut settings,
                vec![
                    egui::Event::PointerMoved(origin),
                    egui::Event::PointerButton {
                        pos: origin,
                        button: egui::PointerButton::Primary,
                        pressed: true,
                        modifiers: Default::default(),
                    },
                ],
            );
            let before = settings;
            let direction = if index == 1 || index == 3 { -1.0 } else { 1.0 };
            let position = |step: f32| origin + egui::vec2(0.0, direction * (2000.0 + step));
            for step in 0..64 {
                let pos = position(step as f32);
                frame(&ctx, &mut settings, vec![egui::Event::PointerMoved(pos)]);
                assert_eq!(settings, before, "knob {index}, drag frame {step}");
            }
            frame(
                &ctx,
                &mut settings,
                vec![egui::Event::PointerButton {
                    pos: position(63.0),
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: Default::default(),
                }],
            );
            assert!(settings.valid());
            let (actual, limit) = match index {
                1 => (settings.high_pass_hz, settings.low_pass_hz - 0.1),
                2 => (settings.low_pass_hz, settings.high_pass_hz + 0.1),
                3 => (settings.lower_db, settings.upper_db - 0.1),
                _ => (settings.upper_db, settings.lower_db + 0.1),
            };
            assert!(
                (actual - limit).abs() < 0.005,
                "knob {index}: {actual} != {limit}"
            );
        }
    }
    #[test]
    fn sidechain_dropdowns_fill_padded_columns_without_moving_knob_centers() {
        let ctx = Context::default();
        crate::fonts::configure(&ctx);
        crate::theme::configure(&ctx);
        let mut tap = SidechainTap::PreFader;
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(600.0, 300.0),
                )),
                ..Default::default()
            },
            |ui| {
                egui::Frame::new()
                    .inner_margin(daw_unit_ui::layout::PANEL_MARGIN)
                    .show(ui, |ui| {
                        ui.set_width(daw_unit_ui::layout::unit_columns_width(2) - 20.0);
                        let inner = ui.available_rect_before_wrap();
                        let mut rects = [egui::Rect::NOTHING; 2];
                        daw_unit_ui::layout::unit_columns(ui, 2, |ui, column| {
                            let center =
                                ui.available_rect_before_wrap().left() + knobs::CHOICE_SIZE * 0.5;
                            rects[column] = select_response(
                                ui,
                                "Tap",
                                &mut tap,
                                &[
                                    (SidechainTap::PreFader, "Pre-fader"),
                                    (SidechainTap::PostFader, "Post-fader"),
                                ],
                            )
                            .rect;
                            assert!((rects[column].center().x - center).abs() < 0.1);
                        });
                        assert!((rects[0].left() - inner.left()).abs() < 0.1);
                        assert!((rects[1].right() - inner.right()).abs() < 0.1);
                        assert!(
                            (rects[0].width() - (daw_unit_ui::layout::UNIT_STRIP_WIDTH - 20.0))
                                .abs()
                                < 0.1
                        );
                        assert!(!rects[0].intersects(rects[1]));
                    });
            },
        );
        out.textures_delta.clear();
        assert_eq!(tap, SidechainTap::PreFader);
    }
    #[test]
    fn sidechain_settings_reuse_standard_strip_widths_without_painting_edits() {
        for (compact, pixels_per_point) in [false, true]
            .into_iter()
            .flat_map(|compact| [1.0, 1.25, 1.5, 2.0].map(|scale| (compact, scale)))
        {
            for input in [-9.7_f32, -39.2, -120.0, 240.0] {
                let ctx = Context::default();
                ctx.set_pixels_per_point(pixels_per_point);
                crate::fonts::configure(&ctx);
                crate::theme::configure(&ctx);
                let route = Id::from_u128(10);
                let mut settings = AudioSidechain::new(Id::new_v4());
                ctx.data_mut(|d| {
                    d.insert_temp(
                        key(),
                        SourceContext {
                            readings: HashMap::from([(
                                (route, settings.track),
                                [input, 0.876, input, 1.0],
                            )]),
                            ..Default::default()
                        },
                    )
                });
                let original = settings;
                let mut rect = egui::Rect::NOTHING;
                let mut out = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            egui::vec2(1200.0, 400.0),
                        )),
                        ..Default::default()
                    },
                    |ui| {
                        rect = ui
                            .horizontal_top(|ui| {
                                ui.spacing_mut().item_spacing.x = 0.0;
                                body(ui, route, &mut settings, compact);
                            })
                            .response
                            .rect;
                    },
                );
                out.textures_delta.clear();
                if !compact {
                    fn text_y(shape: &egui::Shape, text: &str) -> Option<f32> {
                        match shape {
                            egui::Shape::Text(t) if t.galley.text() == text => Some(t.pos.y),
                            egui::Shape::Vec(v) => v.iter().find_map(|s| text_y(s, text)),
                            _ => None,
                        }
                    }
                    let footer_y = |text| {
                        out.shapes
                            .iter()
                            .rev()
                            .find_map(|s| text_y(&s.shape, text))
                            .expect("strip footer")
                    };
                    let text_center = |name: &str| {
                        out.shapes
                            .iter()
                            .find_map(|shape| match &shape.shape {
                                egui::Shape::Text(t) if t.galley.text() == name => {
                                    Some(t.pos.x + t.galley.rect.center().x)
                                }
                                _ => None,
                            })
                            .unwrap()
                    };
                    let center = rect.left()
                        + 2.0 * daw_unit_ui::layout::UNIT_STRIP_WIDTH
                        + daw_unit_ui::layout::unit_columns_width(2) * 0.5;
                    // The selector's centered galley snaps to physical pixels;
                    // unit_label rounds its leading space to whole UI points.
                    // Check each against the strip center, since those errors
                    // can have opposite signs when comparing the two labels.
                    for (label, tolerance) in [("Curve", 0.5 / pixels_per_point), ("Mapping", 0.5)]
                    {
                        assert!(
                            (text_center(label) - center).abs()
                                <= tolerance + egui::emath::GUI_ROUNDING,
                            "{label}: center={} expected={center} scale={pixels_per_point}",
                            text_center(label),
                        );
                    }
                    for label in ["Filter", "Mapping", "Response"] {
                        assert!((footer_y(label) - footer_y("Detector")).abs() < 0.1);
                    }
                    fn find(
                        shape: &egui::Shape,
                        text: &str,
                    ) -> Option<std::sync::Arc<egui::Galley>> {
                        match shape {
                            egui::Shape::Text(t) if t.galley.text() == text => {
                                Some(t.galley.clone())
                            }
                            egui::Shape::Vec(v) => v.iter().find_map(|s| find(s, text)),
                            _ => None,
                        }
                    }
                    let text = format!("{input:.1} dBFS");
                    let galley = out
                        .shapes
                        .iter()
                        .find_map(|s| find(&s.shape, &text))
                        .expect("detector input readout");
                    assert_eq!(galley.rows.len(), 1, "{text}");
                    assert!(
                        galley.size().x <= knobs::CHOICE_SIZE,
                        "{text}: {:?}",
                        galley.size()
                    );
                }
                out.textures_delta.clear();
                assert_eq!(settings, original);
                assert!(
                    (rect.width()
                        - (2.0 * daw_unit_ui::layout::UNIT_STRIP_WIDTH
                            + daw_unit_ui::layout::unit_columns_width(2)
                            + daw_unit_ui::spectrum_graph::WIDTH))
                        .abs()
                        < 0.1,
                    "{rect:?}"
                );
                assert!(
                    (rect.height() - (crate::envelope_panel::body_height(compact) + 20.0)).abs()
                        < 1.0,
                    "{rect:?}"
                );
            }
        }
    }
}
