use crate::{fonts, theme};
use egui::{Frame, InnerResponse, RichText, Ui, Vec2};

pub const CONTROL_HEIGHT: f32 = 22.0;
pub(super) const SLIDER_RAIL_HEIGHT: f32 = 4.0;
pub const HEIGHT: f32 = CONTROL_HEIGHT + 2.0 * theme::TOOLBAR_PADDING as f32;

/// Format macOS shortcut hints in native modifier order.
pub fn format_menu_shortcut(ctx: &egui::Context, shortcut: &egui::KeyboardShortcut) -> String {
    if !ctx.os().is_mac() {
        return ctx.format_shortcut(shortcut);
    }
    let modifiers = shortcut.modifiers;
    let symbols = egui::ModifierNames::SYMBOLS;
    let mut text = String::new();
    for (pressed, symbol) in [
        (modifiers.ctrl, symbols.ctrl),
        (modifiers.alt, symbols.mac_alt),
        (modifiers.shift, symbols.shift),
        (modifiers.mac_cmd || modifiers.command, symbols.mac_cmd),
    ] {
        if pressed {
            text.push_str(symbol);
        }
    }
    use egui::Key;
    text.push_str(match shortcut.logical_key {
        // SoundDesk treats both egui keys as the Mac key labeled Delete.
        Key::Delete | Key::Backspace => "⌫",
        Key::Escape => "⎋",
        Key::Enter => "⏎",
        Key::Tab => "⇥",
        Key::ArrowLeft => "←",
        Key::ArrowRight => "→",
        Key::ArrowUp => "↑",
        Key::ArrowDown => "↓",
        Key::Home => "↖",
        Key::End => "↘",
        Key::PageUp => "⇞",
        Key::PageDown => "⇟",
        key => key.symbol_or_name(),
    });
    text
}

/// Style the shortcut column separately from the action label on macOS.
pub fn menu_shortcut_text(ctx: &egui::Context, shortcut: &egui::KeyboardShortcut) -> RichText {
    let text = RichText::new(format_menu_shortcut(ctx, shortcut));
    if ctx.os().is_mac() {
        let palette = theme::palette(ctx);
        text.family(fonts::menu_shortcut_family())
            .color(theme::blend(palette.panel, palette.secondary, 88))
    } else {
        text
    }
}

/// Square single-letter toggles share the standard control height in both views.
pub fn square_toggle(ui: &mut Ui, label: &str, selected: bool) -> egui::Response {
    daw_unit_ui::rows::square_toggle(ui, label, selected)
}

/// Shared toolbar frame and control spacing. Callers supply their controls.
pub struct Toolbar;

impl Toolbar {
    pub fn show<R>(ui: &mut Ui, content: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
        Self::show_with_control_height(ui, CONTROL_HEIGHT, content)
    }

    fn show_with_control_height<R>(
        ui: &mut Ui,
        height: f32,
        content: impl FnOnce(&mut Ui) -> R,
    ) -> InnerResponse<R> {
        let padding = ((HEIGHT - height) * 0.5).max(0.0) as i8;
        Frame::new()
            .fill(theme::palette(ui.ctx()).panel)
            .inner_margin(padding)
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.set_min_height(height);
                ui.spacing_mut().item_spacing = Vec2::new(f32::from(padding), 5.0);
                ui.spacing_mut().interact_size.y = CONTROL_HEIGHT;
                content(ui)
            })
    }

    pub fn row<R>(ui: &mut Ui, content: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
        Self::row_with_control_height(ui, CONTROL_HEIGHT, content)
    }

    pub fn row_with_control_height<R>(
        ui: &mut Ui,
        height: f32,
        content: impl FnOnce(&mut Ui) -> R,
    ) -> InnerResponse<R> {
        Self::show_with_control_height(ui, height, |ui| {
            crate::rows::centered(ui, height, content).inner
        })
    }
}

/// Standard compact horizontal zoom slider and icon, laid out right to left by the host.
pub fn horizontal_zoom(
    ui: &mut Ui,
    zoom: &mut f32,
    limits: std::ops::RangeInclusive<f32>,
) -> egui::Response {
    zoom_slider(
        ui,
        zoom,
        limits,
        "Horizontal zoom",
        crate::icons::Lucide::MoveHorizontal,
    )
}

/// Zoom rail used by the Audio, MIDI and Beat editor toolbars.
pub(super) fn editor_zoom(
    ui: &mut Ui,
    value: &mut f32,
    limits: std::ops::RangeInclusive<f32>,
    width: f32,
    vertical: bool,
    label: &'static str,
) -> egui::Response {
    let palette = theme::palette(ui.ctx());
    let response = ui
        .push_id(label, |ui| {
            ui.spacing_mut().slider_width = width;
            ui.spacing_mut().slider_rail_height = SLIDER_RAIL_HEIGHT;
            ui.spacing_mut().interact_size.y = 17.5;
            ui.spacing_mut().interact_size.x = 0.0;
            let visuals = ui.visuals_mut();
            visuals.selection.bg_fill = egui::Color32::TRANSPARENT;
            for appearance in [
                &mut visuals.widgets.inactive,
                &mut visuals.widgets.hovered,
                &mut visuals.widgets.active,
            ] {
                appearance.bg_fill = egui::Color32::TRANSPARENT;
                appearance.fg_stroke = egui::Stroke::NONE;
                appearance.corner_radius = 7.into();
                appearance.expansion = 0.0;
            }
            let response = ui.add(
                egui::Slider::new(value, limits.clone())
                    .logarithmic(true)
                    .show_value(false)
                    .smart_aim(false)
                    .handle_shape(egui::style::HandleShape::Rect {
                        aspect_ratio: 9.0 / 7.0,
                    }),
            );
            // Keep egui's slider interaction and accessibility while painting its
            // rail and thumb with separate colors.
            let handle_center = response.rect.left()
                + 9.0
                + (response.rect.width() - 18.0)
                    * ((f64::from(*value).ln() - f64::from(*limits.start()).ln())
                        / (f64::from(*limits.end()).ln() - f64::from(*limits.start()).ln()))
                        as f32;
            let rail = egui::Rect::from_center_size(
                response.rect.center(),
                Vec2::new(response.rect.width(), SLIDER_RAIL_HEIGHT),
            );
            let active =
                egui::Rect::from_min_max(rail.min, egui::pos2(handle_center, rail.bottom()));
            let thumb = egui::Rect::from_center_size(
                egui::pos2(handle_center, rail.center().y),
                Vec2::new(18.0, 14.0),
            );
            let painter = ui.painter();
            if handle_center.is_finite() {
                painter.rect_filled(rail, 2.0, theme::blend(palette.input, palette.text, 38));
                painter.rect_filled(active, 2.0, theme::accent(ui.ctx()));
                painter.rect_filled(thumb, 7.0, egui::Color32::WHITE);
            }
            response.widget_info(|| {
                egui::WidgetInfo::slider(ui.is_enabled(), f64::from(*value), label)
            });
            response.on_hover_text(label)
        })
        .inner;
    let icon = if vertical {
        crate::icons::Lucide::MoveVertical
    } else {
        crate::icons::Lucide::MoveHorizontal
    };
    ui.add(icon.size(16.0).color(palette.text).image().alt_text(label));
    response
}

fn zoom_slider(
    ui: &mut Ui,
    zoom: &mut f32,
    limits: std::ops::RangeInclusive<f32>,
    label: &'static str,
    icon: crate::icons::Lucide,
) -> egui::Response {
    let response = ui
        .push_id(label, |ui| {
            ui.spacing_mut().slider_width = 56.0;
            ui.spacing_mut().slider_rail_height = SLIDER_RAIL_HEIGHT;
            ui.spacing_mut().interact_size.y = 14.0;
            ui.style_mut()
                .text_styles
                .insert(egui::TextStyle::Body, egui::FontId::proportional(11.0));
            let response = ui.add(
                egui::Slider::new(zoom, limits)
                    .logarithmic(true)
                    .show_value(false)
                    .trailing_fill(false)
                    .handle_shape(egui::style::HandleShape::Circle),
            );
            response
                .widget_info(|| egui::WidgetInfo::slider(ui.is_enabled(), f64::from(*zoom), label));
            response.on_hover_text(format!("{label}: {zoom:.1}"))
        })
        .inner;
    ui.add(
        icon.size(16.0)
            .stroke_width(2.0)
            .color(theme::palette(ui.ctx()).text)
            .image()
            .alt_text(label),
    )
    .on_hover_text(format!("{label}: {zoom:.1}"));
    response
}

/// Continuous Timeline track height, using the horizontal zoom control's geometry.
pub(super) fn track_size(ui: &mut Ui, size: &mut f32) -> egui::Response {
    let response = ui
        .push_id("track-height-slider", |ui| {
            ui.spacing_mut().slider_width = 56.0;
            ui.spacing_mut().slider_rail_height = SLIDER_RAIL_HEIGHT;
            ui.spacing_mut().interact_size.y = 14.0;
            ui.style_mut()
                .text_styles
                .insert(egui::TextStyle::Body, egui::FontId::proportional(11.0));
            let pointer_input = ui.input(|i| {
                i.pointer.primary_down() || i.pointer.button_released(egui::PointerButton::Primary)
            });
            let response = ui.add(
                egui::Slider::from_get_set(
                    f64::from(daw_core::TrackHeight::MIN)..=f64::from(daw_core::TrackHeight::MAX),
                    |value| {
                        if let Some(value) = value {
                            let value = value as f32;
                            let whole = value.round();
                            // Quantize before painting so the handle stays at the snapped value.
                            *size = if pointer_input && (value - whole).abs() <= 0.15 {
                                whole
                            } else {
                                value
                            };
                        }
                        f64::from(*size)
                    },
                )
                .step_by(0.01)
                .smart_aim(false)
                .show_value(false)
                .trailing_fill(false)
                .handle_shape(egui::style::HandleShape::Circle),
            );
            if response.interact_pointer_pos().is_some() {
                response.request_focus();
            }
            let label = format!("{size:.2}");
            let label = label.trim_end_matches('0').trim_end_matches('.');
            response.widget_info(|| {
                egui::WidgetInfo::slider(ui.is_enabled(), f64::from(*size), "Track height")
            });
            response.on_hover_text(format!("Track height: {label}"))
        })
        .inner;
    ui.add(
        crate::icons::Lucide::MoveVertical
            .size(16.0)
            .stroke_width(2.0)
            .color(theme::palette(ui.ctx()).text)
            .image()
            .alt_text("Track height"),
    )
    .on_hover_text(format!(
        "Track height: {}",
        format!("{size:.2}")
            .trim_end_matches('0')
            .trim_end_matches('.')
    ));
    response
}

/// Plain text for native tooltip APIs.
pub fn action_tooltip(
    ctx: &egui::Context,
    name: &str,
    shortcut: Option<egui::KeyboardShortcut>,
) -> String {
    let formatted = shortcut.map(|shortcut| format_menu_shortcut(ctx, &shortcut));
    daw_unit_ui::tooltips::action(name, formatted.as_deref())
}

/// Keep the action name in the tooltip font and reuse the menu hint for its shortcut.
pub(super) fn action_tooltip_text(
    ctx: &egui::Context,
    name: &str,
    shortcut: Option<egui::KeyboardShortcut>,
) -> egui::WidgetText {
    let Some(shortcut) = shortcut.filter(|_| ctx.os().is_mac()) else {
        return action_tooltip(ctx, name, shortcut).into();
    };
    let style = ctx.global_style();
    let mut job = egui::text::LayoutJob::default();
    for part in [
        RichText::new(format!("{name} ")),
        menu_shortcut_text(ctx, &shortcut),
    ] {
        part.append_to(
            &mut job,
            &style,
            egui::FontSelection::Default,
            egui::Align::Center,
        );
    }
    job.into()
}
