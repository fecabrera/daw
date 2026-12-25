pub use daw_unit_ui::theme::*;
use egui::{Color32, Context};
mod material;
pub(super) use material::GREY_200;

/// Shared surface for the outer toolbars, status bar, and frameless lower pane.
pub fn workspace_chrome(ctx: &Context) -> Color32 {
    palette(ctx).background
}

/// Fill and foreground for controls that use the full accent color.
pub(super) fn accent_button_colors(ctx: &Context) -> (Color32, Color32) {
    use crate::settings::AccentColor::{BlueGrey, DeepOrange, Green, Pink, Red, SoundDeskLime};

    let fill = accent(ctx);
    if fill == SoundDeskLime.color() && ctx.global_style().visuals.dark_mode {
        return (fill, LIGHT.text);
    }
    if [Red, DeepOrange, Pink, Green, BlueGrey]
        .map(|accent| accent.color())
        .contains(&fill)
    {
        return (fill, Color32::WHITE);
    }

    let linear = egui::Rgba::from(fill);
    let luminance = 0.2126 * linear.r() + 0.7152 * linear.g() + 0.0722 * linear.b();
    let contrast_against_black = (luminance + 0.05) / 0.05;
    let contrast_against_white = 1.05 / (luminance + 0.05);
    let foreground = if contrast_against_black >= contrast_against_white {
        Color32::BLACK
    } else {
        Color32::WHITE
    };
    (fill, foreground)
}

/// Selected lanes share the supplied dark shade and subtle neutral/cool
/// equivalents in light palettes.
pub(super) fn selected_track_background(ctx: &Context) -> Color32 {
    if ctx.global_style().visuals.dark_mode {
        offset_surface(
            palette(ctx).background,
            DARK.background,
            Color32::from_gray(24),
        )
    } else {
        blend(palette(ctx).background, Color32::BLACK, 3)
    }
}

/// Selected track headers and instrument labels contrast with the lane surface.
pub(super) fn selected_track_header_background(ctx: &Context) -> Color32 {
    if ctx.global_style().visuals.dark_mode {
        offset_surface(palette(ctx).panel, DARK.panel, Color32::from_gray(38))
    } else {
        blend(palette(ctx).panel, Color32::BLACK, 3)
    }
}

pub(super) fn track_panel_fill(ctx: &Context, selected: bool) -> Color32 {
    let panel = palette(ctx).panel;
    if selected {
        blend(panel, accent(ctx), 14)
    } else {
        panel
    }
}

pub(super) fn mixer_track_header(ctx: &Context, color: daw_core::RgbColor) -> Color32 {
    let weight = if ctx.global_style().visuals.dark_mode {
        45
    } else {
        32
    };
    blend(palette(ctx).panel, display_color(color), weight)
}

pub(super) fn slider_rail(ctx: &Context) -> Color32 {
    let palette = palette(ctx);
    blend(palette.panel, palette.text, 13)
}

/// Related clip colors resolved together for clips and their drag previews.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClipColors {
    pub body: Color32,
    pub header: Color32,
    pub selection_header: Color32,
    pub channel: Color32,
    pub waveform: Color32,
    pub text: Color32,
}

impl ClipColors {
    /// Reduce repeat contrast against the editor surface while retaining its hue.
    pub fn repeated(self, ctx: &Context) -> Self {
        Self {
            body: self.body.gamma_multiply(0.55),
            header: dimmed_repeat_color(ctx, self.header),
            selection_header: dimmed_repeat_color(ctx, self.selection_header),
            channel: self.channel.gamma_multiply(0.55),
            waveform: self.waveform.gamma_multiply(0.55),
            text: dimmed_repeat_color(ctx, self.text),
        }
    }

    /// Use the resolved Material 200 header while retaining clip body and content colors.
    pub fn selected_header(self) -> Self {
        let header = self.selection_header;
        Self {
            header,
            text: blend(header, contrast_color(header), 90),
            ..self
        }
    }

    /// Match disabled units with a neutral header and secondary foregrounds.
    /// Translucent body/channel surfaces retain the underlying musical grid.
    pub fn dimmed(self, ctx: &Context) -> Self {
        let colors = palette(ctx);
        Self {
            body: colors.panel.gamma_multiply(0.5),
            header: unit_header_fill(ctx, false),
            selection_header: material::GREY_200,
            channel: colors.panel.gamma_multiply(0.5),
            waveform: colors.secondary,
            text: colors.secondary,
        }
    }
}

pub(super) fn dimmed_repeat_color(ctx: &Context, color: Color32) -> Color32 {
    blend(color, palette(ctx).background, 45)
}

impl Default for ClipColors {
    fn default() -> Self {
        Self {
            body: CLIP,
            header: CLIP_HEADER,
            selection_header: material::BLUE_GREY_200,
            channel: CLIP_CHANNEL,
            waveform: WAVEFORM,
            text: CLIP_TEXT,
        }
    }
}

/// Clips inherit their track's color unless overridden; saved legacy blue retains its palette.
pub fn clip_colors(
    track_color: daw_core::RgbColor,
    override_color: Option<daw_core::RgbColor>,
) -> ClipColors {
    let color = override_color.unwrap_or(track_color);
    if color == daw_core::LEGACY_CLIP_COLOR {
        return ClipColors::default();
    }
    clip_palette(display_color(color))
}

/// Swift Timeline uses the stored tint over the current theme's track surface.
pub(super) fn timeline_clip_colors(ctx: &Context, tint: Color32) -> ClipColors {
    let colors = palette(ctx);
    ClipColors {
        body: colors
            .panel
            .gamma_multiply(0.35)
            .blend(tint.gamma_multiply(0.16)),
        header: blend(colors.panel, tint, 35),
        channel: Color32::TRANSPARENT,
        waveform: colors.text.gamma_multiply(0.57),
        text: colors.text,
        selection_header: accent(ctx),
    }
}

/// Derive readable foregrounds and related surfaces from one clip body color.
fn clip_palette(body: Color32) -> ClipColors {
    let header = blend(body, Color32::BLACK, 20);
    ClipColors {
        body,
        header,
        selection_header: material::shade_200(body),
        channel: blend(body, contrast_color(body), 6),
        waveform: blend(body, contrast_color(body), 75),
        text: blend(header, contrast_color(header), 90),
    }
}

pub(super) const fn display_color(color: daw_core::RgbColor) -> Color32 {
    Color32::from_rgb(color.r, color.g, color.b)
}

/// Apply application preferences without changing layout or project data.
pub fn apply(ctx: &Context, settings: crate::settings::AppSettings) {
    let colors = crate::theme_files::stock_palette(settings.theme);
    apply_resolved(ctx, settings.theme, colors, settings.accent);
}

pub(super) fn apply_resolved(
    ctx: &Context,
    base: crate::settings::ColorTheme,
    colors: Palette,
    accent: crate::settings::AccentColor,
) {
    let base = match base {
        crate::settings::ColorTheme::Dark
        | crate::settings::ColorTheme::Midnight
        | crate::settings::ColorTheme::Graphite => StyleBase::Dark,
        crate::settings::ColorTheme::Light => StyleBase::Light,
        crate::settings::ColorTheme::Silver => StyleBase::Silver,
    };
    apply_palette(ctx, base, colors, accent.color());
    ctx.send_viewport_cmd(egui::ViewportCommand::SetTheme(match base.mode() {
        egui::Theme::Dark => egui::SystemTheme::Dark,
        egui::Theme::Light => egui::SystemTheme::Light,
    }));
}
pub fn configure(ctx: &Context) {
    daw_unit_ui::theme::configure(ctx);
    apply(ctx, crate::settings::AppSettings::default());
}
