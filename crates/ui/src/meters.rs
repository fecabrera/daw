use crate::theme;
use egui::{Pos2, Rect, Response, Sense, Stroke, Ui, Vec2};

pub use daw_unit_ui::meters::{
    BandGainChange, GainReduction, OutputLevel, StereoOutputLevel, band_color, band_level_rail,
    effect_output_level, gain_change, gain_reduction, gain_reduction_rail, unit_gap_level,
    unit_monitor_rail, unit_reading,
};
use daw_unit_ui::meters::{peak_text, position_for_dbfs, position_for_peak};

const CHANNEL_WIDTH: f32 = 8.0;
const CHANNEL_SPACING: f32 = 4.0;
pub(super) const HORIZONTAL_STEREO_HEIGHT: f32 = daw_unit_ui::meters::GAP_METER_THICKNESS;
const SCALE_INSET: f32 = 5.0;
pub const SCALE_WIDTH: f32 = 24.0;
pub const STEREO_WIDTH: f32 = SCALE_WIDTH + 2.0 * CHANNEL_WIDTH + CHANNEL_SPACING;
const MARKS: [i32; 15] = [
    0, -3, -6, -9, -12, -15, -18, -21, -24, -30, -35, -40, -45, -50, -60,
];

fn level_rail(rect: Rect) -> Rect {
    rect.shrink2(Vec2::new(0.0, SCALE_INSET.min(rect.height() / 4.0)))
}

/// Read the held stereo peak; clicking resets monitoring without changing gain.
pub fn peak_level(ui: &mut Ui, meter: &daw_output::StereoMeter) -> Response {
    let mut text = peak_text(meter.held_peak());
    let response =
        crate::numeric_field(ui, &mut text, "Peak (dBFS)", false).interact(Sense::click());
    reset_on_click(ui, Some(meter), [response.clicked(), false]);
    response.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::WidgetType::Button,
            ui.is_enabled(),
            format!("Held peak level (dBFS): {text}. Reset peak and stereo clipping"),
        )
    });
    response
}

/// Shared reset for channel bars and the held-peak readout in every view.
pub fn reset_on_click(ui: &Ui, meter: Option<&daw_output::StereoMeter>, clicked: [bool; 2]) {
    if ui.is_enabled()
        && ui.input(|input| input.focused)
        && clicked.into_iter().any(|clicked| clicked)
        && let Some(meter) = meter
    {
        meter.reset();
        ui.ctx().request_repaint();
    }
}

/// One shared dBFS scale and clipping warning for both channels.
pub fn stereo(ui: &mut Ui, height: f32, levels: [(f32, bool); 2]) -> [Response; 2] {
    stereo_with_scale(ui, height, levels, true)
}

/// Mixer rails retain each channel's maximum; the gap shares their reset target.
pub fn stereo_held(
    ui: &mut Ui,
    height: f32,
    levels: [(f32, bool); 2],
    held: [f32; 2],
) -> [bool; 2] {
    let channels = stereo(ui, height, levels);
    held_channel_controls(ui, channels, held)
}

/// Two horizontal rails with a shared held-peak reset target.
pub(super) fn horizontal_stereo_held(
    ui: &mut Ui,
    width: f32,
    meter: Option<&daw_output::StereoMeter>,
) -> Response {
    let (current, held) = meter.map_or(([0.0; 2], [0.0; 2]), |meter| {
        (meter.levels().map(|(level, _)| level), meter.held_peaks())
    });
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(width, HORIZONTAL_STEREO_HEIGHT), Sense::click());
    daw_unit_ui::meters::paint_horizontal_gap_meter(ui, rect, current, held);
    if ui.is_rect_visible(rect)
        && current
            .into_iter()
            .any(|level| position_for_peak(level) > 0.0)
    {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(16));
    }
    reset_on_click(ui, meter, [response.clicked(), false]);
    let label = format!(
        "L: {} dBFS · Peak: {} dBFS · R: {} dBFS · Peak: {} dBFS\nClick to reset held peaks and clipping",
        peak_text(current[0]),
        peak_text(held[0]),
        peak_text(current[1]),
        peak_text(held[1]),
    );
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), &label)
    });
    response.on_hover_text(label)
}

fn held_channel_controls(ui: &mut Ui, channels: [Response; 2], held: [f32; 2]) -> [bool; 2] {
    for (channel, peak) in channels.iter().zip(held) {
        if peak > 0.0 {
            let rail = channel.rect;
            daw_unit_ui::meters::vertical_peak_marker(
                ui,
                rail,
                rail.bottom() - rail.height() * position_for_peak(peak),
            );
        }
    }
    let gap = Rect::from_min_max(channels[0].rect.right_top(), channels[1].rect.left_bottom());
    let gap = ui
        .interact(gap, ui.id().with("stereo_peak_reset_gap"), Sense::click())
        .on_hover_text(format!(
            "L peak: {} dBFS · R peak: {} dBFS",
            peak_text(held[0]),
            peak_text(held[1])
        ));
    [
        channels[0].clicked() || gap.clicked(),
        channels[1].clicked(),
    ]
}

fn stereo_with_scale(
    ui: &mut Ui,
    height: f32,
    levels: [(f32, bool); 2],
    show_scale: bool,
) -> [Response; 2] {
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        let scale = show_scale.then(|| {
            ui.allocate_exact_size(Vec2::new(SCALE_WIDTH, height), Sense::hover())
                .0
        });
        let left = channel_with_inset(ui, "L", height, levels[0].0, levels[0].1, false);
        ui.add_space(CHANNEL_SPACING);
        let right = channel_with_inset(ui, "R", height, levels[1].0, levels[1].1, false);
        if let Some(scale) = scale {
            paint_scale(ui, scale, left.rect);
        }
        [left, right]
    })
    .inner
}

fn paint_scale(ui: &Ui, scale: Rect, rail: Rect) {
    let palette = theme::palette(ui.ctx());
    let right = scale.right() - 2.0;
    let y_at = |db: f32| egui::lerp(rail.bottom()..=rail.top(), position_for_dbfs(db));
    let font = egui::FontId::proportional(8.0);
    let bottom_label = ui
        .painter()
        .layout_no_wrap("-60".into(), font.clone(), palette.text);
    let bottom_label_top = rail.bottom() - bottom_label.size().y;
    let mut previous_bottom = scale.top() - 0.25;
    for db in MARKS {
        let unity = db == 0;
        let half_stroke = if unity { 0.75 } else { 0.5 };
        let y = y_at(db as f32).clamp(rail.top() + half_stroke, rail.bottom() - half_stroke);
        ui.painter().line_segment(
            [
                Pos2::new(right - if unity { 6.0 } else { 4.0 }, y),
                Pos2::new(right, y),
            ],
            Stroke::new(
                if unity { 1.5 } else { 1.0 },
                if unity {
                    palette.text
                } else {
                    palette.secondary
                },
            ),
        );
        let label = ui
            .painter()
            .layout_no_wrap(db.to_string(), font.clone(), palette.text);
        // Keep endpoint labels inside the panel and omit interior labels that collide.
        let top = (y - label.size().y / 2.0).clamp(
            scale.top(),
            (scale.bottom() - label.size().y).max(scale.top()),
        );
        if top >= previous_bottom + 0.25
            && (db == -60 || top + label.size().y + 0.25 <= bottom_label_top)
        {
            let pos = Pos2::new(right - 8.0 - label.size().x, top);
            previous_bottom = top + label.size().y;
            ui.painter().galley(pos, label, palette.text);
        }
    }
    for (low, high, step) in [(-60, -30, 5), (-30, 0, 1)] {
        for db in (low..high).step_by(step as usize) {
            if !MARKS.contains(&db) && (y_at(db as f32) - y_at((db + step) as f32)).abs() >= 3.0 {
                let y = y_at(db as f32);
                ui.painter().line_segment(
                    [Pos2::new(right - 2.0, y), Pos2::new(right, y)],
                    Stroke::new(1.0, palette.border),
                );
            }
        }
    }
}

/// Timeline controls share the meter bars without Mixer scale labels or ticks.
pub fn stereo_panel(
    ui: &mut Ui,
    height: f32,
    levels: [(f32, bool); 2],
    content: impl FnOnce(&mut Ui),
) -> [bool; 2] {
    stereo_panel_with_content(ui, height, levels, content).1
}

/// The same panel, retaining child responses for header selection and mix controls.
pub fn stereo_panel_with_content<R>(
    ui: &mut Ui,
    height: f32,
    levels: [(f32, bool); 2],
    content: impl FnOnce(&mut Ui) -> R,
) -> (R, [bool; 2]) {
    stereo_panel_content_held(ui, height, levels, [0.0; 2], content)
}

/// Compact track-header rails share Mixer held markers and the inter-channel reset target.
pub fn stereo_panel_held(
    ui: &mut Ui,
    height: f32,
    levels: [(f32, bool); 2],
    held: [f32; 2],
    content: impl FnOnce(&mut Ui),
) -> [bool; 2] {
    stereo_panel_content_held(ui, height, levels, held, content).1
}

fn stereo_panel_content_held<R>(
    ui: &mut Ui,
    height: f32,
    levels: [(f32, bool); 2],
    held: [f32; 2],
    content: impl FnOnce(&mut Ui) -> R,
) -> (R, [bool; 2]) {
    ui.horizontal_top(|ui| {
        let content_width =
            (ui.available_width() - (STEREO_WIDTH - SCALE_WIDTH) - ui.spacing().item_spacing.x)
                .max(1.0);
        let content = ui
            .allocate_ui_with_layout(
                Vec2::new(content_width, height),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    // Short headers must not pull the meters away from the panel's right edge.
                    ui.set_min_width(content_width);
                    content(ui)
                },
            )
            .inner;
        let channels = stereo_with_scale(ui, height, levels, false);
        let clicked = held_channel_controls(ui, channels, held);
        (content, clicked)
    })
    .inner
}

/// Shared channel monitor for tracks and the master output.
pub fn channel(ui: &mut Ui, label: &str, height: f32, peak: f32, clipped: bool) -> Response {
    channel_with_inset(ui, label, height, peak, clipped, true)
}

fn channel_with_inset(
    ui: &mut Ui,
    label: &str,
    height: f32,
    peak: f32,
    clipped: bool,
    inset_for_scale: bool,
) -> Response {
    let level = if peak > 0.0 {
        format!("{:.1} dBFS", 20.0 * peak.log10())
    } else {
        "Silent".into()
    };
    let progress = position_for_peak(peak);
    let (rect, response) = ui.allocate_exact_size(Vec2::new(CHANNEL_WIDTH, height), Sense::click());
    response.widget_info(|| {
        let mut info =
            egui::WidgetInfo::labeled(egui::WidgetType::ProgressIndicator, ui.is_enabled(), label);
        info.value = Some(f64::from(progress) * 100.0);
        info
    });
    let painter = ui.painter();
    // Header frames already supply their outer padding. Only scaled meters need
    // room for endpoint labels above and below the rail.
    let rail = if inset_for_scale {
        level_rail(rect)
    } else {
        rect
    };
    painter.rect_filled(rail, 1.0, theme::palette(ui.ctx()).input);
    if progress > 0.0 {
        if ui.is_rect_visible(rail) {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(16));
        }
        let fill = Rect::from_min_max(
            Pos2::new(rail.left(), rail.bottom() - rail.height() * progress),
            rail.max,
        );
        painter.rect_filled(
            fill,
            1.0,
            if clipped {
                theme::palette(ui.ctx()).error
            } else {
                theme::palette(ui.ctx()).meter
            },
        );
    }
    if clipped {
        let warning = Rect::from_min_size(rail.min, Vec2::new(rail.width(), 3.0));
        painter.rect_filled(warning, 1.0, theme::palette(ui.ctx()).error);
    }
    response.on_hover_text(format!(
        "{label}: {level}{}",
        if clipped { " · Clipping" } else { "" }
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fully_clipped_rails_do_not_request_a_repaint() {
        use std::time::Duration;

        let ctx = egui::Context::default();
        let meter = daw_output::StereoMeter::default();
        meter.publish_peaks([0.5, 0.5]);
        for (visible, expected) in [
            (false, Duration::MAX),
            (true, Duration::ZERO),
            (false, Duration::MAX),
        ] {
            let mut delay = Duration::ZERO;
            for _ in 0..4 {
                let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                    if !visible {
                        ui.set_clip_rect(Rect::from_min_size(
                            egui::pos2(-100.0, -100.0),
                            egui::vec2(1.0, 1.0),
                        ));
                    }
                    channel(ui, "Track", 40.0, 0.5, false);
                    horizontal_stereo_held(ui, 100.0, Some(&meter));
                });
                output.textures_delta.clear();
                delay = output.viewport_output[&egui::ViewportId::ROOT].repaint_delay;
            }
            assert_eq!(delay, expected, "rail visibility: {visible}");
        }
    }

    #[test]
    fn mixer_channel_and_gap_clicks_reset_both_shared_peak_markers() {
        for (horizontal, compact, length, target) in [
            (false, false, 100.0),
            (false, true, 42.0),
            (false, true, 14.0),
            (true, true, 88.0),
        ]
        .into_iter()
        .flat_map(|(horizontal, compact, length)| {
            (0..3).map(move |target| (horizontal, compact, length, target))
        }) {
            let ctx = egui::Context::default();
            theme::configure(&ctx);
            let meter = daw_output::StereoMeter::default();
            meter.publish_peaks([1.25, 0.5]);
            meter.publish_peaks([0.25, 0.125]);
            let mut rails: Vec<Rect> = Vec::new();
            for phase in 0..4 {
                let events = if phase == 1 || phase == 2 {
                    let point = match target {
                        0 => rails[0].center(),
                        1 => rails[1].center(),
                        _ => rails[0].center().lerp(rails[1].center(), 0.5),
                    };
                    vec![
                        egui::Event::PointerMoved(point),
                        egui::Event::PointerButton {
                            pos: point,
                            button: egui::PointerButton::Primary,
                            pressed: phase == 1,
                            modifiers: Default::default(),
                        },
                    ]
                } else {
                    vec![]
                };
                let mut output = ctx.run_ui(
                    egui::RawInput {
                        events,
                        ..Default::default()
                    },
                    |ui| {
                        if horizontal {
                            horizontal_stereo_held(ui, length, Some(&meter));
                            return;
                        }
                        let clicked = if compact {
                            stereo_panel_held(
                                ui,
                                length,
                                meter.levels(),
                                meter.held_peaks(),
                                |_| {},
                            )
                        } else {
                            stereo_held(ui, length, meter.levels(), meter.held_peaks())
                        };
                        reset_on_click(ui, Some(&meter), clicked);
                    },
                );
                output.textures_delta.clear();
                let rail_thickness = if horizontal { 3.0 } else { CHANNEL_WIDTH };
                let rail_size = if horizontal {
                    Vec2::new(length, rail_thickness)
                } else {
                    Vec2::new(CHANNEL_WIDTH, length)
                };
                rails = output
                    .shapes
                    .iter()
                    .filter_map(|shape| match &shape.shape {
                        egui::Shape::Rect(r)
                            if r.fill == theme::palette(&ctx).input
                                && r.rect.size() == rail_size =>
                        {
                            Some(r.rect)
                        }
                        _ => None,
                    })
                    .collect();
                assert_eq!(rails.len(), 2);
                let marker_span = if horizontal { Vec2::Y } else { Vec2::X } * rail_thickness;
                let markers: Vec<_> = output
                    .shapes
                    .iter()
                    .filter_map(|shape| match &shape.shape {
                        egui::Shape::LineSegment { points, stroke }
                            if stroke.color == theme::palette(&ctx).secondary
                                && stroke.width == 1.0
                                && (points[1] - points[0] - marker_span).length() < 0.01 =>
                        {
                            Some(points)
                        }
                        _ => None,
                    })
                    .collect();
                assert_eq!(markers.len(), if phase < 3 { 2 } else { 0 });
                if phase == 0 {
                    for (index, peak) in [1.25, 0.5].into_iter().enumerate() {
                        let rail = rails[index];
                        let progress = position_for_peak(peak);
                        if horizontal {
                            let x = (rail.left() + length * progress)
                                .clamp(rail.left() + 0.5, rail.right() - 0.5);
                            assert!((markers[index][0].x - x).abs() < 0.01);
                        } else {
                            let y = (rail.bottom() - length * progress)
                                .clamp(rail.top() + 0.5, rail.bottom() - 0.5);
                            assert!((markers[index][0].y - y).abs() < 0.01);
                        }
                    }
                }
                assert_eq!(
                    meter.held_peaks(),
                    if phase < 2 { [1.25, 0.5] } else { [0.0; 2] }
                );
                assert_eq!(meter.levels(), [(0.25, phase < 2), (0.125, phase < 2)]);
            }
        }
    }

    #[test]
    fn reduction_peak_lines_use_secondary_color_and_click_resets_only_the_peak() {
        use daw_unit_core::MeterStorage;
        for (color_theme, thin) in [
            (crate::settings::ColorTheme::Dark, false),
            (crate::settings::ColorTheme::Dark, true),
            (crate::settings::ColorTheme::Light, false),
            (crate::settings::ColorTheme::Light, true),
        ] {
            let ctx = egui::Context::default();
            theme::configure(&ctx);
            crate::fonts::configure(&ctx);
            theme::apply(
                &ctx,
                crate::settings::AppSettings {
                    theme: color_theme,
                    ..Default::default()
                },
            );
            let meter = daw_unit_core::PeakMeter::default();
            meter.store(18.0);
            meter.store(2.0);
            let paint = |events: Vec<egui::Event>,
                         unit_enabled: bool,
                         ui_enabled: bool,
                         focused: bool| {
                let mut rect = Rect::NOTHING;
                let mut changed = false;
                let mut output = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(200.0, 200.0))),
                        focused,
                        events,
                        ..Default::default()
                    },
                    |ui| {
                        egui::CentralPanel::default().show(ui, |ui| {
                            ui.add_enabled_ui(ui_enabled, |ui| {
                                let reading =
                                    GainReduction::new(2.0, Some(&meter)).for_unit(unit_enabled);
                                let response = if thin {
                                    gain_reduction_rail(
                                        ui,
                                        Rect::from_min_size(
                                            Pos2::new(20.0, 20.0),
                                            Vec2::new(160.0, 4.0),
                                        ),
                                        reading,
                                    )
                                } else {
                                    gain_reduction(ui, reading)
                                };
                                rect = response.rect;
                                changed = response.changed();
                            });
                        });
                    },
                );
                output.textures_delta.clear();
                assert!(
                    !changed,
                    "peak reset is monitor state, not a parameter edit"
                );
                (rect, output.shapes)
            };
            let lines = |shapes: &[egui::epaint::ClippedShape]| -> Vec<(Pos2, Stroke)> {
                shapes
                    .iter()
                    .filter_map(|shape| match &shape.shape {
                        egui::Shape::LineSegment { points, stroke }
                            if points[0].x == points[1].x
                                && (points[1].y - points[0].y - if thin { 4.0 } else { 8.0 })
                                    .abs()
                                    < 0.01 =>
                        {
                            Some((points[0], *stroke))
                        }
                        _ => None,
                    })
                    .collect()
            };
            let (rect, shapes) = paint(vec![], true, true, true);
            let peak = lines(&shapes);
            assert_eq!(peak.len(), 1);
            let rail = if thin {
                rect
            } else {
                Rect::from_center_size(rect.center(), Vec2::new(rect.width() - 8.0, 8.0))
            };
            assert!((peak[0].0.x - (rail.left() + rail.width() * 0.75)).abs() < 0.01);
            assert_eq!(peak[0].1, Stroke::new(1.0, theme::palette(&ctx).secondary));
            let point = rect.center();
            let button = |button, pressed| egui::Event::PointerButton {
                pos: point,
                button,
                pressed,
                modifiers: Default::default(),
            };
            for (button_kind, enabled, focused) in [
                (egui::PointerButton::Primary, false, true),
                (egui::PointerButton::Secondary, true, true),
                (egui::PointerButton::Primary, true, false),
            ] {
                paint(
                    vec![egui::Event::PointerMoved(point), button(button_kind, true)],
                    true,
                    enabled,
                    focused,
                );
                paint(vec![button(button_kind, false)], true, enabled, focused);
                assert_eq!(meter.peak(), 18.0);
            }
            paint(
                vec![
                    egui::Event::PointerMoved(point),
                    button(egui::PointerButton::Primary, true),
                ],
                true,
                true,
                true,
            );
            let (_, shapes) = paint(
                vec![button(egui::PointerButton::Primary, false)],
                true,
                true,
                true,
            );
            assert_eq!(meter.peak(), 0.0);
            assert_eq!(meter.reading(), 2.0);
            assert!(lines(&shapes).is_empty());
            meter.store(48.0);
            meter.store(2.0);
            let (_, shapes) = paint(vec![], true, true, true);
            assert!((lines(&shapes)[0].0.x - (rail.right() - 0.5)).abs() < 0.01);
            assert_eq!(meter.peak(), 48.0);
            let (_, shapes) = paint(vec![], false, true, true);
            assert_eq!(meter.peak(), 0.0);
            assert!(lines(&shapes).is_empty());
        }
    }

    #[test]
    fn limiter_panel_resets_peak_without_editing_settings_and_clears_hidden_holds_on_bypass() {
        use daw_unit_core::MeterStorage;
        let ctx = egui::Context::default();
        theme::configure(&ctx);
        crate::fonts::configure(&ctx);
        let meter = daw_unit_core::PeakMeter::default();
        meter.store(18.0);
        meter.store(2.0);
        let paint = |events, settings: &mut daw_core::LimiterSettings, compact| {
            let mut bounds = Rect::NOTHING;
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(600.0, 400.0))),
                    events,
                    ..Default::default()
                },
                |ui| {
                    egui::CentralPanel::default().show(ui, |ui| {
                        bounds = crate::limiter_panel::show(
                            ui,
                            settings,
                            (compact, 244.0),
                            GainReduction::new(2.0, Some(&meter)),
                            &[],
                            None,
                            OutputLevel::new(0.0, None),
                        )
                        .0
                        .meter;
                    });
                },
            );
            output.textures_delta.clear();
            (bounds, output.shapes)
        };
        let mut settings = daw_core::LimiterSettings::default();
        let before = settings.clone();
        let (rail, shapes) = paint(vec![], &mut settings, false);
        assert!(shapes.iter().any(|shape| matches!(&shape.shape,
            egui::Shape::LineSegment { points, stroke }
                if rail.contains(points[0]) && rail.contains(points[1])
                    && stroke.color == theme::palette(&ctx).secondary
                    && stroke.width == 1.0
        )));
        let point = rail.center();
        for pressed in [true, false] {
            paint(
                vec![
                    egui::Event::PointerMoved(point),
                    egui::Event::PointerButton {
                        pos: point,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: Default::default(),
                    },
                ],
                &mut settings,
                false,
            );
        }
        assert_eq!(meter.peak(), 0.0);
        assert_eq!(meter.reading(), 2.0);
        assert_eq!(settings, before);
        for (compact, collapsed) in [(true, false), (false, true)] {
            meter.store(18.0);
            settings.enabled = false;
            settings.collapsed = collapsed;
            let (rail, _) = paint(vec![], &mut settings, compact);
            assert_eq!(rail, Rect::NOTHING);
            assert_eq!(meter.peak(), 0.0);
        }
    }

    #[test]
    fn effect_panels_clear_stale_readings_when_the_unit_is_disabled() {
        for color_theme in [
            crate::settings::ColorTheme::Dark,
            crate::settings::ColorTheme::Light,
        ] {
            for kind in 0..4 {
                for enabled in [false, true] {
                    let ctx = egui::Context::default();
                    theme::configure(&ctx);
                    crate::fonts::configure(&ctx);
                    theme::apply(
                        &ctx,
                        crate::settings::AppSettings {
                            theme: color_theme,
                            ..Default::default()
                        },
                    );
                    let mut rails = Vec::new();
                    let mut output = ctx.run_ui(
                        egui::RawInput {
                            screen_rect: Some(Rect::from_min_size(
                                Pos2::ZERO,
                                Vec2::new(1000.0, 400.0),
                            )),
                            ..Default::default()
                        },
                        |ui| {
                            egui::CentralPanel::default().show(ui, |ui| match kind {
                                0 => {
                                    let mut settings = daw_core::EqSettings {
                                        enabled,
                                        ..Default::default()
                                    };
                                    rails.extend(
                                        crate::equalizer_panel::show(
                                            ui,
                                            &mut settings,
                                            false,
                                            244.0,
                                            [2.0; 3],
                                            &[],
                                            None,
                                            None,
                                        )
                                        .0
                                        .meters,
                                    );
                                }
                                1 => {
                                    let mut settings = daw_core::CompressorSettings {
                                        enabled,
                                        ..Default::default()
                                    };
                                    rails.push(
                                        crate::compressor_panel::show(
                                            ui,
                                            &mut settings,
                                            (
                                                false,
                                                244.0,
                                                daw_unit_core::DynamicsDirection::Compressor,
                                            ),
                                            12.0,
                                            &[],
                                            None,
                                            (OutputLevel::new(0.0, None), 0.0, None),
                                        )
                                        .0
                                        .graph
                                        .reduction_meter,
                                    );
                                }
                                2 => {
                                    let mut settings = daw_core::LimiterSettings {
                                        enabled,
                                        ..Default::default()
                                    };
                                    rails.push(
                                        crate::limiter_panel::show(
                                            ui,
                                            &mut settings,
                                            (false, 244.0),
                                            12.0,
                                            &[],
                                            None,
                                            OutputLevel::new(0.0, None),
                                        )
                                        .0
                                        .meter,
                                    );
                                }
                                _ => {
                                    let mut settings = daw_core::OttSettings {
                                        enabled,
                                        ..Default::default()
                                    };
                                    rails.extend(
                                        crate::ott_panel::show(
                                            ui,
                                            &mut settings,
                                            (false, 244.0),
                                            [-12.0, 8.0, -3.0],
                                            &[],
                                            None,
                                            OutputLevel::new(0.0, None),
                                        )
                                        .0
                                        .meters,
                                    );
                                }
                            });
                        },
                    );
                    output.textures_delta.clear();
                    let palette = theme::palette(&ctx);
                    for rail in rails {
                        assert!(rail.is_positive());
                        let filled = output.shapes.iter().any(|shape| matches!(&shape.shape,
                            egui::Shape::Rect(rect) if rail.contains_rect(rect.rect)
                                && [theme::accent(&ctx), palette.error, palette.meter].contains(&rect.fill)
                                && rect.rect.width() > 0.0
                        ));
                        assert_eq!(filled, enabled, "effect={kind} enabled={enabled}");
                    }
                }
            }
        }
    }

    #[test]
    fn either_channel_click_clears_stereo_warning_in_scaled_and_compact_meters() {
        for show_scale in [true, false] {
            for channel in 0..2 {
                for (enabled, focused) in [(true, true), (false, true), (true, false)] {
                    let ctx = egui::Context::default();
                    theme::configure(&ctx);
                    let meter = daw_output::StereoMeter::default();
                    meter.publish_peaks(if channel == 0 {
                        [1.5, 0.25]
                    } else {
                        [0.25, 1.5]
                    });
                    meter.publish_peaks([0.25, 0.5]);
                    let mut rects = [Rect::NOTHING; 2];
                    for phase in 0..4 {
                        let events = if phase == 1 || phase == 2 {
                            let point = rects[channel].center();
                            vec![
                                egui::Event::PointerMoved(point),
                                egui::Event::PointerButton {
                                    pos: point,
                                    button: egui::PointerButton::Primary,
                                    pressed: phase == 1,
                                    modifiers: Default::default(),
                                },
                            ]
                        } else {
                            vec![]
                        };
                        let mut output = ctx.run_ui(
                            egui::RawInput {
                                events,
                                focused,
                                ..Default::default()
                            },
                            |ui| {
                                ui.add_enabled_ui(enabled, |ui| {
                                    let responses =
                                        stereo_with_scale(ui, 54.0, meter.levels(), show_scale);
                                    rects = responses.each_ref().map(|response| response.rect);
                                    reset_on_click(
                                        ui,
                                        Some(&meter),
                                        responses.map(|response| response.clicked()),
                                    );
                                });
                            },
                        );
                        output.textures_delta.clear();
                        let expected_clipped = phase < 2 || !enabled || !focused;
                        assert_eq!(
                            meter.levels(),
                            [(0.25, expected_clipped), (0.5, expected_clipped)]
                        );
                        assert_eq!(meter.held_peak(), if expected_clipped { 1.5 } else { 0.0 });
                        // Both red caps appear before clearing, and disappear on the next frame.
                        let expected_caps = if phase < 3 || !enabled || !focused {
                            2
                        } else {
                            0
                        };
                        let caps = output.shapes.iter().filter(|shape| matches!(&shape.shape,
                            egui::Shape::Rect(rect) if rect.rect.height() == 3.0 && rects.iter().any(|channel| channel.min == rect.rect.min)
                        )).count();
                        assert_eq!(
                            caps, expected_caps,
                            "scale={show_scale}, channel={channel}, enabled={enabled}, focused={focused}, phase={phase}"
                        );
                    }
                    meter.publish_peaks([0.25, 1.5]);
                    assert!(meter.levels().iter().all(|(_, clipped)| *clipped));
                }
            }
        }
    }

    #[test]
    fn held_peak_readout_resets_on_release_and_does_not_accept_text_input() {
        let ctx = egui::Context::default();
        theme::configure(&ctx);
        crate::fonts::configure(&ctx);
        for (peak, expected) in [
            (0.0_f32, "−∞"),
            (0.25, "-12.0"),
            (0.5, "-6.0"),
            (2.0, "+6.0"),
            (1.0, "0.0"),
            (daw_core::linear_gain(-90.0), "-90.0"),
        ] {
            let meter = daw_output::StereoMeter::default();
            meter.publish_peaks([peak; 2]);
            let mut rect = Rect::NOTHING;
            for phase in 0..4 {
                let mut events = vec![];
                if phase == 1 || phase == 2 {
                    let point = rect.center();
                    events.push(egui::Event::PointerMoved(point));
                    events.push(egui::Event::PointerButton {
                        pos: point,
                        button: egui::PointerButton::Primary,
                        pressed: phase == 1,
                        modifiers: Default::default(),
                    });
                    if phase == 2 {
                        events.push(egui::Event::Text("25".into()));
                    }
                }
                let mut output = ctx.run_ui(
                    egui::RawInput {
                        events,
                        ..Default::default()
                    },
                    |ui| {
                        rect = peak_level(ui, &meter).rect;
                    },
                );
                output.textures_delta.clear();
                let expected = if phase < 3 { expected } else { "−∞" };
                assert!(output.shapes.iter().any(|shape| matches!(&shape.shape,
                    egui::Shape::Text(text) if text.galley.text() == expected
                )));
                assert!(
                    output.shapes.iter().any(|shape| matches!(&shape.shape,
                        egui::Shape::Rect(surface) if surface.rect == rect
                            && surface.stroke.is_empty()
                            && surface.corner_radius == egui::CornerRadius::same(5)
                        && surface.fill == theme::palette(&ctx).input
                    )),
                    "read-only peak input keeps the rounded, outline-free surface"
                );
                assert!(!ctx.egui_wants_keyboard_input());
                assert_eq!(meter.is_clipped(), phase < 2 && peak > 1.0);
                assert_eq!(meter.held_peak(), if phase < 2 { peak } else { 0.0 });
            }
        }
        for (enabled, focused) in [(false, true), (true, false)] {
            let meter = daw_output::StereoMeter::default();
            meter.publish_peaks([2.0; 2]);
            let mut rect = Rect::NOTHING;
            for phase in 0..3 {
                let events = if phase == 0 {
                    vec![]
                } else {
                    vec![
                        egui::Event::PointerMoved(rect.center()),
                        egui::Event::PointerButton {
                            pos: rect.center(),
                            button: egui::PointerButton::Primary,
                            pressed: phase == 1,
                            modifiers: Default::default(),
                        },
                    ]
                };
                let mut output = ctx.run_ui(
                    egui::RawInput {
                        events,
                        focused,
                        ..Default::default()
                    },
                    |ui| {
                        ui.add_enabled_ui(enabled, |ui| {
                            rect = peak_level(ui, &meter).rect;
                        });
                    },
                );
                output.textures_delta.clear();
                assert_eq!(meter.held_peak(), 2.0);
                assert!(meter.is_clipped());
            }
        }
    }

    #[test]
    fn meter_positions_follow_dbfs_and_preserve_headroom_in_readings() {
        for (db, position) in [(0.0, 1.0), (-6.0, 0.9), (-30.0, 0.5), (-60.0, 0.0)] {
            assert!((position_for_peak(daw_core::linear_gain(db)) - position).abs() < 0.00001);
        }
        for peak in [0.0, -1.0, f32::NAN, daw_core::linear_gain(-90.0)] {
            assert_eq!(position_for_peak(peak), 0.0);
        }
        assert_eq!(position_for_peak(2.0), 1.0);
        assert_eq!(position_for_peak(f32::INFINITY), 1.0);
    }

    fn frame(
        ctx: &egui::Context,
        height: f32,
        levels: [(f32, bool); 2],
        events: Vec<egui::Event>,
        enabled: bool,
    ) -> ([Rect; 2], [bool; 2], Vec<egui::epaint::ClippedShape>) {
        let mut rects = [Rect::NOTHING; 2];
        let mut clicked = [false; 2];
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(200.0, 300.0))),
                events,
                ..Default::default()
            },
            |ui| {
                ui.add_enabled_ui(enabled, |ui| {
                    let responses = stereo(ui, height, levels);
                    rects = responses.each_ref().map(|response| response.rect);
                    clicked = responses.map(|response| response.clicked());
                });
            },
        );
        output.textures_delta.clear();
        (rects, clicked, output.shapes)
    }

    #[test]
    fn stereo_scale_labels_fit_and_match_channel_fill_in_both_themes() {
        for color_theme in [
            crate::settings::ColorTheme::Dark,
            crate::settings::ColorTheme::Light,
        ] {
            let ctx = egui::Context::default();
            theme::configure(&ctx);
            crate::fonts::configure(&ctx);
            theme::apply(
                &ctx,
                crate::settings::AppSettings {
                    theme: color_theme,
                    ..Default::default()
                },
            );
            let palette = theme::palette(&ctx);
            for height in [24.0, 54.0, 160.0, 220.0] {
                let levels = [
                    (daw_core::linear_gain(-6.0), false),
                    (daw_core::linear_gain(-30.0), false),
                ];
                let (rects, _, shapes) = frame(&ctx, height, levels, vec![], true);
                assert_eq!(rects[1].left() - rects[0].right(), CHANNEL_SPACING);
                for (rect, position) in rects.into_iter().zip([0.9, 0.5]) {
                    let rail = rect;
                    let fill = shapes
                        .iter()
                        .find_map(|shape| match &shape.shape {
                            egui::Shape::Rect(rect)
                                if rect.fill == palette.meter
                                    && (rect.rect.left() - rail.left()).abs() < 0.1 =>
                            {
                                Some(rect.rect)
                            }
                            _ => None,
                        })
                        .unwrap();
                    assert!(rail.contains_rect(fill));
                    assert!((fill.height() - rail.height() * position).abs() < 0.0001);
                }
                let labels: Vec<_> = shapes
                    .iter()
                    .filter_map(|shape| match &shape.shape {
                        egui::Shape::Text(text) => Some((
                            text.galley.text(),
                            text.galley.rect.translate(text.pos.to_vec2()),
                        )),
                        _ => None,
                    })
                    .collect();
                assert_eq!(labels.first().unwrap().0, "0");
                assert_eq!(labels.last().unwrap().0, "-60");
                for (_, bounds) in &labels {
                    assert!(bounds.left() >= rects[0].left() - SCALE_WIDTH);
                    assert!(bounds.right() < rects[0].left());
                    assert!(bounds.top() >= rects[0].top());
                    assert!(bounds.bottom() <= rects[0].bottom());
                }
                for pair in labels.windows(2) {
                    assert!(pair[0].1.bottom() < pair[1].1.top());
                }
                if height == 220.0 {
                    assert!(labels.len() >= MARKS.len() - 1);
                    let subdivisions = shapes.iter().filter(|shape| matches!(&shape.shape,
                        egui::Shape::LineSegment { points, .. } if (points[1].x - points[0].x - 2.0).abs() < 0.1
                    )).count();
                    assert!(subdivisions >= 15);
                }
            }
            let levels = [(2.0, true), (2.0, true)];
            let (rects, _, shapes) = frame(&ctx, 220.0, levels, vec![], true);
            for rail in rects {
                assert!(shapes.iter().any(|shape| matches!(&shape.shape,
                    egui::Shape::Rect(rect) if rect.fill == palette.error && rect.rect.min == rail.min && rect.rect.height() == 3.0
                )));
            }
            for enabled in [true, false] {
                let point = rects[0].center();
                let button = |pressed| egui::Event::PointerButton {
                    pos: point,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: Default::default(),
                };
                frame(
                    &ctx,
                    220.0,
                    levels,
                    vec![egui::Event::PointerMoved(point), button(true)],
                    enabled,
                );
                let (_, clicked, _) = frame(&ctx, 220.0, levels, vec![button(false)], enabled);
                assert_eq!(clicked, [enabled, false]);
            }
        }
    }
}
