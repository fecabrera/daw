pub use daw_theme::palette::*;
use egui::{Color32, Context, CornerRadius, FontId, Stroke, TextStyle, Vec2, Visuals};

/// Default accent. Runtime colors come from the current context.
pub const ACCENT: Color32 = Color32::from_rgb(156, 39, 176);
/// Deep Orange default for independent plugin editors.
pub const PLUGIN_ACCENT: Color32 = Color32::from_rgb(255, 87, 34);
pub const SELECTION_OUTLINE: Stroke = Stroke {
    width: 2.0,
    color: ACCENT,
};
pub const SELECTED: Color32 = toggle_fill(PANEL, ACCENT);
/// Loop button and enabled ruler handles share one semantic color.
pub const LOOP_COLOR: Color32 = Color32::from_rgb(175, 140, 62);
/// Transport Record and unit Power controls share one semantic red.
pub const RECORD_COLOR: Color32 = Color32::from_rgb(197, 78, 88);
/// Lighter shade of the supplied gold, preserving its hue and saturation.
const LOOP_RANGE_FILL: Color32 = Color32::from_rgb(208, 172, 60);
pub const CLIP: Color32 = Color32::from_rgb(43, 81, 99);
pub const CLIP_HEADER: Color32 = Color32::from_rgb(35, 66, 83);
pub const CLIP_CHANNEL: Color32 = Color32::from_rgb(47, 87, 105);
pub const WAVEFORM: Color32 = Color32::from_rgb(171, 208, 223);
pub const CLIP_TEXT: Color32 = Color32::from_rgb(215, 231, 239);
pub const TOOLBAR_PADDING: i8 = 8;
pub const TOOLBAR_HOVER_FILL: Color32 = Color32::from_rgba_unmultiplied_const(128, 128, 128, 40);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StyleBase {
    Dark,
    Light,
    Silver,
}

impl StyleBase {
    pub fn mode(self) -> egui::Theme {
        match self {
            Self::Dark => egui::Theme::Dark,
            Self::Light | Self::Silver => egui::Theme::Light,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct AppliedPalette {
    base: StyleBase,
    colors: Palette,
}

fn palette_id(mode: egui::Theme) -> egui::Id {
    egui::Id::new(match mode {
        egui::Theme::Dark => "application-dark-palette",
        egui::Theme::Light => "application-light-palette",
    })
}

fn applied_palette(ctx: &Context) -> AppliedPalette {
    let mode = ctx.theme();
    ctx.data(|data| data.get_temp(palette_id(mode)))
        .unwrap_or(match mode {
            egui::Theme::Dark => AppliedPalette {
                base: StyleBase::Dark,
                colors: DARK,
            },
            egui::Theme::Light => AppliedPalette {
                base: StyleBase::Light,
                colors: LIGHT,
            },
        })
}

pub fn palette(ctx: &Context) -> Palette {
    applied_palette(ctx).colors
}

pub fn style_base(ctx: &Context) -> StyleBase {
    applied_palette(ctx).base
}

/// Unit shell surface, retained from the former subdued strip separators.
pub fn unit_separator(ctx: &Context) -> Color32 {
    let colors = palette(ctx);
    blend(colors.panel, colors.border, 50)
}

/// Unit headers retain the neutral disabled-unit surface at either power state.
pub fn unit_header_fill(ctx: &Context, _enabled: bool) -> Color32 {
    palette(ctx).border
}

/// Legacy knob/power hover surface, independent of framed control styling.
pub fn borderless_control_fill(ctx: &Context) -> Color32 {
    let AppliedPalette { base, colors } = applied_palette(ctx);
    match base {
        StyleBase::Dark => offset_surface(colors.panel, DARK.panel, Color32::from_gray(42)),
        StyleBase::Silver => colors.input,
        StyleBase::Light => {
            offset_surface(colors.input, LIGHT.input, Color32::from_rgb(229, 230, 231))
        }
    }
}

/// Transfer the stock difference between two surfaces to a custom palette.
pub fn offset_surface(surface: Color32, stock: Color32, stock_variant: Color32) -> Color32 {
    fn channel(value: u8, stock: u8, variant: u8) -> u8 {
        (i16::from(value) + i16::from(variant) - i16::from(stock)).clamp(0, 255) as u8
    }
    Color32::from_rgb(
        channel(surface.r(), stock.r(), stock_variant.r()),
        channel(surface.g(), stock.g(), stock_variant.g()),
        channel(surface.b(), stock.b(), stock_variant.b()),
    )
}

fn framed_controls(visuals: &mut Visuals, colors: Palette) {
    let idle = colors.button_background;
    visuals.widgets.inactive.bg_fill = idle;
    visuals.widgets.inactive.weak_bg_fill = idle;
    visuals.widgets.hovered.bg_fill = colors.border;
    visuals.widgets.hovered.weak_bg_fill = colors.border;
    for widget in [
        &mut visuals.widgets.inactive,
        &mut visuals.widgets.hovered,
        &mut visuals.widgets.active,
        &mut visuals.widgets.open,
    ] {
        widget.bg_stroke = Stroke::NONE;
        widget.corner_radius = CornerRadius::same(5);
        widget.expansion = 0.0;
    }
}

/// Reapply the default framed surface inside a locally overridden UI.
pub fn panel_button_style(ui: &mut egui::Ui) {
    let colors = palette(ui.ctx());
    framed_controls(ui.visuals_mut(), colors);
}

/// Shared on/off colors for view controls and unit toggles.
pub fn toggle_colors(ctx: &Context, selected: bool) -> (Color32, Color32) {
    if selected {
        let fill = ctx.global_style().visuals.selection.bg_fill;
        (fill, contrast_color(fill))
    } else {
        (Color32::TRANSPARENT, palette(ctx).secondary)
    }
}

/// Fill and foreground for circular Power controls inside units.
pub fn unit_power_colors(ctx: &Context, on: bool) -> (Color32, Color32) {
    let palette = palette(ctx);
    if on {
        (toggle_fill(palette.panel, RECORD_COLOR), RECORD_COLOR)
    } else {
        (Color32::TRANSPARENT, palette.secondary)
    }
}

/// Shared muted active background for accent and semantic toolbar toggles.
pub const fn toggle_fill(panel: Color32, color: Color32) -> Color32 {
    blend(panel, color, 18)
}

/// The current accent belongs to this UI context, not to a global mutable value.
pub fn accent(ctx: &Context) -> Color32 {
    ctx.global_style().visuals.hyperlink_color
}

pub fn selection_outline(ctx: &Context) -> Stroke {
    Stroke::new(2.0, accent(ctx))
}

/// Loop-range background and handles, independent of the configured accent.
pub fn ruler_loop_colors(ctx: &Context, enabled: bool) -> (Color32, Color32) {
    if enabled {
        (LOOP_RANGE_FILL, LOOP_COLOR)
    } else {
        (TOOLBAR_HOVER_FILL, toggle_colors(ctx, false).1)
    }
}

pub fn set_accent(ctx: &Context, color: Color32) {
    let theme = if ctx.global_style().visuals.dark_mode {
        egui::Theme::Dark
    } else {
        egui::Theme::Light
    };
    let panel = palette(ctx).panel;
    ctx.style_mut_of(theme, |style| {
        let visuals = &mut style.visuals;
        let selected = toggle_fill(panel, color);
        visuals.hyperlink_color = color;
        visuals.selection.bg_fill = selected;
        visuals.selection.stroke.color = color;
        visuals.text_cursor.stroke.color = color;
        visuals.widgets.active.bg_fill = selected;
        visuals.widgets.active.weak_bg_fill = selected;
        visuals.widgets.active.fg_stroke.color = color;
        visuals.widgets.open.bg_fill = selected;
        visuals.widgets.open.weak_bg_fill = selected;
        visuals.widgets.open.fg_stroke.color = color;
    });
    ctx.request_repaint();
}

pub const fn blend(surface: Color32, color: Color32, percent: u8) -> Color32 {
    assert!(percent <= 100);
    const fn channel(surface: u8, color: u8, percent: u8) -> u8 {
        let weight = percent as u16;
        ((surface as u16 * (100 - weight) + color as u16 * weight + 50) / 100) as u8
    }
    Color32::from_rgb(
        channel(surface.r(), color.r(), percent),
        channel(surface.g(), color.g(), percent),
        channel(surface.b(), color.b(), percent),
    )
}

fn configure_style(ctx: &Context, theme: egui::Theme, colors: Palette) {
    let mut visuals = match theme {
        egui::Theme::Dark => Visuals::dark(),
        egui::Theme::Light => Visuals::light(),
    };
    visuals.panel_fill = colors.panel;
    visuals.window_fill = colors.panel;
    visuals.extreme_bg_color = colors.input;
    visuals.text_edit_bg_color = Some(colors.input);
    visuals.faint_bg_color = match theme {
        egui::Theme::Dark => offset_surface(colors.panel, DARK.panel, Color32::from_gray(34)),
        egui::Theme::Light => blend(colors.panel, colors.text, 3),
    };
    visuals.weak_text_color = Some(colors.secondary);
    visuals.hyperlink_color = ACCENT;
    visuals.warn_fg_color = colors.warning;
    visuals.error_fg_color = colors.error;
    visuals.window_stroke = Stroke::new(1.0_f32, colors.border);
    visuals.window_corner_radius = CornerRadius::same(2);
    visuals.menu_corner_radius = CornerRadius::same(2);
    let selected = toggle_fill(colors.panel, ACCENT);
    visuals.selection.bg_fill = selected;
    visuals.selection.stroke = Stroke::new(0.0_f32, ACCENT);
    visuals.text_cursor.stroke = Stroke::new(1.0_f32, ACCENT);
    visuals.widgets.noninteractive.bg_fill = colors.panel;
    visuals.widgets.noninteractive.weak_bg_fill = colors.panel;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, colors.border);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, colors.text);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, colors.text);
    visuals.widgets.hovered.fg_stroke = Stroke::new(
        1.0_f32,
        colors.hover_text.unwrap_or(match theme {
            egui::Theme::Dark => CLIP_TEXT,
            egui::Theme::Light => colors.text,
        }),
    );
    visuals.widgets.active.bg_fill = selected;
    visuals.widgets.active.weak_bg_fill = selected;
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, ACCENT);
    visuals.widgets.open = visuals.widgets.active;
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(2);
    visuals.widgets.noninteractive.expansion = 0.0;
    framed_controls(&mut visuals, colors);
    ctx.style_mut_of(theme, |style| {
        style.visuals = visuals;
        style.spacing.item_spacing = Vec2::new(8.0, 5.0);
        style.spacing.button_padding = Vec2::new(7.0, 3.0);
        style.spacing.interact_size.y = 22.0;
        // All scrollbars share Timeline's surface palette; retain their geometry/fading.
        style.spacing.scroll.foreground_color = false;
        style
            .text_styles
            .insert(TextStyle::Body, FontId::proportional(13.0));
        style
            .text_styles
            .insert(TextStyle::Button, FontId::proportional(13.0));
        style
            .text_styles
            .insert(TextStyle::Heading, FontId::proportional(16.0));
        style
            .text_styles
            .insert(TextStyle::Small, FontId::proportional(11.0));
    });
}

/// Apply a context-local palette and accent. Preferences are independent of audio state.
pub fn apply(ctx: &Context, theme: egui::Theme, light_colors: Palette, accent: Color32) {
    let light_base = if light_colors == SILVER {
        StyleBase::Silver
    } else {
        StyleBase::Light
    };
    match theme {
        egui::Theme::Dark => {
            install_palette(ctx, light_base, light_colors, false);
            apply_palette(ctx, StyleBase::Dark, DARK, accent);
        }
        egui::Theme::Light => apply_palette(ctx, light_base, light_colors, accent),
    }
}

pub fn apply_palette(ctx: &Context, base: StyleBase, colors: Palette, accent: Color32) {
    install_palette(ctx, base, colors, false);
    ctx.set_theme(base.mode());
    set_accent(ctx, accent);
}

fn install_palette(ctx: &Context, base: StyleBase, colors: Palette, reset: bool) {
    let mode = base.mode();
    let id = palette_id(mode);
    let next = AppliedPalette { base, colors };
    if reset || ctx.data(|data| data.get_temp(id)) != Some(next) {
        configure_style(ctx, mode, colors);
        ctx.data_mut(|data| data.insert_temp(id, next));
    }
}

pub fn configure(ctx: &Context) {
    install_palette(ctx, StyleBase::Dark, DARK, true);
    install_palette(ctx, StyleBase::Light, LIGHT, true);
    ctx.set_theme(egui::Theme::Dark);
    set_accent(ctx, ACCENT);
}
pub fn contrast_color(color: Color32) -> Color32 {
    let brightness =
        299 * u32::from(color.r()) + 587 * u32::from(color.g()) + 114 * u32::from(color.b());
    if brightness >= 128_000 {
        Color32::BLACK
    } else {
        Color32::WHITE
    }
}

#[cfg(test)]
#[path = "theme_tests.rs"]
mod tests;
