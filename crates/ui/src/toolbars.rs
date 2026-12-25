use crate::{fonts, theme};
use egui::{Frame, InnerResponse, RichText, Stroke, StrokeKind, Ui, Vec2};

pub const CONTROL_HEIGHT: f32 = 22.0;
pub(super) const SLIDER_RAIL_HEIGHT: f32 = 4.0;
pub(super) const SLIDER_THUMB_SIZE: Vec2 = Vec2::new(18.0, 14.0);
pub(super) const ZOOM_RAIL_WIDTH: f32 = 56.0;
pub const HEIGHT: f32 = CONTROL_HEIGHT + 2.0 * theme::TOOLBAR_PADDING as f32;
const ZOOM_INSET: f32 = 8.0;
const ZOOM_SPACING: f32 = 4.0;
const CAPSULE_HEIGHT: f32 = crate::icons::TOOLBAR_BUTTON_SIZE;

pub(super) fn paint_slider_thumb(ui: &Ui, rect: egui::Rect) {
    ui.painter().rect(
        rect,
        7.0,
        egui::Color32::WHITE,
        Stroke::new(0.5, egui::Color32::BLACK.gamma_multiply(0.12)),
        StrokeKind::Inside,
    );
}

pub(super) fn capsule(ui: &Ui) -> Frame {
    Frame::new()
        .fill(theme::palette(ui.ctx()).panel)
        .corner_radius(CAPSULE_HEIGHT * 0.5)
}

pub(super) fn zoom_capsule_width(rail_width: f32, vertical: bool) -> f32 {
    let axis_width = rail_width + crate::icons::TOOLBAR_ICON_SIZE + ZOOM_SPACING;
    2.0 * ZOOM_INSET
        + axis_width
        + if vertical {
            axis_width + 2.0 * ZOOM_SPACING + 1.0
        } else {
            0.0
        }
}

/// Pin both zoom axes to the right edge inside one surface.
pub(super) fn zoom_capsule(ui: &mut Ui, rail_width: f32, vertical: bool) -> (Ui, egui::Rect) {
    let width = zoom_capsule_width(rail_width, vertical);
    let row = ui.max_rect();
    let bounds = egui::Rect::from_center_size(
        egui::pos2(row.right() - width * 0.5, row.center().y),
        Vec2::new(width, CAPSULE_HEIGHT),
    );
    ui.painter().add(capsule(ui).paint(bounds));
    let mut sliders = ui.new_child(
        egui::UiBuilder::new()
            .id_salt("sliders")
            .max_rect(bounds.shrink2(Vec2::new(ZOOM_INSET, 0.0)))
            .layout(egui::Layout::right_to_left(egui::Align::Center)),
    );
    sliders.set_clip_rect(ui.clip_rect().intersect(bounds));
    sliders.spacing_mut().item_spacing.x = ZOOM_SPACING;
    (sliders, bounds)
}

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
        Self::show_with_control_height(ui, CONTROL_HEIGHT, theme::palette(ui.ctx()).panel, content)
    }

    pub(super) fn show_with_control_height<R>(
        ui: &mut Ui,
        height: f32,
        fill: egui::Color32,
        content: impl FnOnce(&mut Ui) -> R,
    ) -> InnerResponse<R> {
        let padding = ((HEIGHT - height) * 0.5).max(0.0) as i8;
        Frame::new()
            .fill(fill)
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
        Self::show_with_control_height(ui, height, theme::palette(ui.ctx()).panel, |ui| {
            crate::rows::centered(ui, height, content).inner
        })
    }

    pub(super) fn chrome_row<R>(
        ui: &mut Ui,
        height: f32,
        content: impl FnOnce(&mut Ui) -> R,
    ) -> InnerResponse<R> {
        Self::show_with_control_height(ui, height, theme::workspace_chrome(ui.ctx()), |ui| {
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
    editor_zoom(ui, zoom, limits, ZOOM_RAIL_WIDTH, false, "Horizontal zoom")
}

/// Zoom rail used by Timeline and the Audio, MIDI and Beat editor toolbars.
pub(super) fn editor_zoom(
    ui: &mut Ui,
    value: &mut f32,
    limits: std::ops::RangeInclusive<f32>,
    width: f32,
    vertical: bool,
    label: &'static str,
) -> egui::Response {
    let response = compact_slider(
        ui,
        width,
        f64::from(*limits.start())..=f64::from(*limits.end()),
        label,
        None,
        true,
        |next| {
            if let Some(next) = next {
                *value = next as f32;
            }
            f64::from(*value)
        },
    );
    let tooltip = format!("{label}: {value:.1}");
    zoom_icon(ui, vertical, label).on_hover_text(&tooltip);
    response.on_hover_text(tooltip)
}

/// Keep egui's slider interaction and accessibility while painting the editor rail and thumb.
pub(super) fn compact_slider(
    ui: &mut Ui,
    width: f32,
    limits: std::ops::RangeInclusive<f64>,
    label: &'static str,
    step: Option<f64>,
    logarithmic: bool,
    mut get_set: impl FnMut(Option<f64>) -> f64,
) -> egui::Response {
    ui.push_id(label, |ui| {
        ui.spacing_mut().slider_width = width.max(SLIDER_THUMB_SIZE.x + 1.0);
        ui.spacing_mut().slider_rail_height = SLIDER_RAIL_HEIGHT;
        ui.spacing_mut().interact_size = Vec2::new(0.0, 17.5);
        ui.style_mut()
            .text_styles
            .insert(egui::TextStyle::Body, egui::FontId::proportional(11.0));
        let visuals = ui.visuals_mut();
        visuals.selection.bg_fill = egui::Color32::TRANSPARENT;
        for appearance in [
            &mut visuals.widgets.inactive,
            &mut visuals.widgets.hovered,
            &mut visuals.widgets.active,
        ] {
            appearance.bg_fill = egui::Color32::TRANSPARENT;
            appearance.fg_stroke = egui::Stroke::NONE;
            appearance.expansion = 0.0;
        }
        let mut slider = egui::Slider::from_get_set(limits.clone(), &mut get_set)
            .logarithmic(logarithmic)
            .show_value(false)
            .smart_aim(false)
            .handle_shape(egui::style::HandleShape::Rect {
                aspect_ratio: SLIDER_THUMB_SIZE.x / SLIDER_THUMB_SIZE.y,
            });
        if let Some(step) = step {
            slider = slider.step_by(step);
        }
        let response = ui.add(slider);
        let value = get_set(None);
        let scale = |value: f64| if logarithmic { value.ln() } else { value };
        let min = scale(*limits.start());
        let max = scale(*limits.end());
        let fraction = ((scale(value) - min) / (max - min)).clamp(0.0, 1.0) as f32;
        let rail = egui::Rect::from_center_size(
            response.rect.center(),
            Vec2::new(response.rect.width(), SLIDER_RAIL_HEIGHT),
        );
        let handle_center = rail.left()
            + SLIDER_THUMB_SIZE.x * 0.5
            + (rail.width() - SLIDER_THUMB_SIZE.x) * fraction;
        let active = egui::Rect::from_min_max(rail.min, egui::pos2(handle_center, rail.bottom()));
        let thumb = egui::Rect::from_center_size(
            egui::pos2(handle_center, rail.center().y),
            SLIDER_THUMB_SIZE,
        );
        let painter = ui.painter();
        if handle_center.is_finite() {
            painter.rect_filled(rail, 2.0, theme::slider_rail(ui.ctx()));
            painter.rect_filled(active, 2.0, theme::accent(ui.ctx()));
            paint_slider_thumb(ui, thumb);
        }
        response.widget_info(|| egui::WidgetInfo::slider(ui.is_enabled(), value, label));
        response
    })
    .inner
}

fn zoom_icon(ui: &mut Ui, vertical: bool, label: &'static str) -> egui::Response {
    let icon = if vertical {
        crate::icons::Lucide::MoveVertical
    } else {
        crate::icons::Lucide::MoveHorizontal
    };
    ui.add(
        icon.size(16.0)
            .color(theme::palette(ui.ctx()).text)
            .image()
            .alt_text(label),
    )
}

/// Continuous Timeline track height with detents near whole sizes.
pub(super) fn track_size(ui: &mut Ui, size: &mut f32, width: f32) -> egui::Response {
    let pointer_input = ui.input(|i| {
        i.pointer.primary_down() || i.pointer.button_released(egui::PointerButton::Primary)
    });
    let response = compact_slider(
        ui,
        width,
        f64::from(daw_core::TrackHeight::MIN)..=f64::from(daw_core::TrackHeight::MAX),
        "Track height",
        Some(0.01),
        false,
        |next| {
            if let Some(next) = next {
                let value = next as f32;
                let whole = value.round();
                *size = if pointer_input && (value - whole).abs() <= 0.15 {
                    whole
                } else {
                    value
                };
            }
            f64::from(*size)
        },
    );
    if response.interact_pointer_pos().is_some() {
        response.request_focus();
    }
    let size = format!("{size:.2}");
    let tooltip = format!(
        "Track height: {}",
        size.trim_end_matches('0').trim_end_matches('.')
    );
    zoom_icon(ui, true, "Track height").on_hover_text(&tooltip);
    response.on_hover_text(tooltip)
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
