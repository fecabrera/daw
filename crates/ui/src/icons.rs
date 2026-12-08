use egui::{Color32, Context, Response, Ui, Vec2};
pub use egui_lucide::Lucide;

pub use daw_unit_ui::layout::COMPACT_BUTTON_SIZE;
pub const TOOLBAR_BUTTON_SIZE: f32 = 24.0;
pub const TOOLBAR_ICON_SIZE: f32 = 16.0;
pub(super) const TOGGLE_CORNER_RADIUS: egui::CornerRadius = egui::CornerRadius::same(5);
pub(super) struct ToggleSurface {
    pub idle: (Color32, Color32),
    pub hovered: (Color32, Color32),
    pub corners: egui::CornerRadius,
}
pub(super) const HEADER_ICON_WIDTH: f32 = 28.0;

fn disclosure_icon(open: bool) -> Lucide {
    if open {
        Lucide::ChevronDown
    } else {
        Lucide::ChevronRight
    }
}

fn paint_header_icon(ui: &Ui, rect: egui::Rect, icon: Lucide, color: Color32) {
    icon.size(TOOLBAR_ICON_SIZE)
        .color(color)
        .image()
        .paint_at(ui, rect);
}

/// Shared borderless disclosure artwork for catalog folders and track groups.
pub(super) fn paint_disclosure(ui: &Ui, rect: egui::Rect, open: bool, color: Color32) {
    paint_header_icon(ui, rect, disclosure_icon(open), color);
}

/// Leading track/layer artwork shares geometry and colors with the group disclosure.
pub(super) fn header_icon(ui: &mut Ui, icon: Lucide, sense: egui::Sense) -> Response {
    header_icon_with_rotation(ui, icon, sense, 0.0)
}

/// Use a host-supplied foreground and slot width with shared header artwork.
pub(super) fn header_icon_tinted(
    ui: &mut Ui,
    icon: Lucide,
    sense: egui::Sense,
    color: Option<Color32>,
    width: f32,
) -> Response {
    header_icon_impl(ui, icon, sense, 0.0, color, width)
}

/// Rotate header artwork clockwise without changing its layout or hit area.
pub(super) fn header_icon_with_rotation(
    ui: &mut Ui,
    icon: Lucide,
    sense: egui::Sense,
    angle: f32,
) -> Response {
    header_icon_impl(ui, icon, sense, angle, None, HEADER_ICON_WIDTH)
}

fn header_icon_impl(
    ui: &mut Ui,
    icon: Lucide,
    sense: egui::Sense,
    angle: f32,
    tint: Option<Color32>,
    width: f32,
) -> Response {
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(width, crate::toolbars::CONTROL_HEIGHT), sense);
    let palette = crate::theme::palette(ui.ctx());
    let color = tint.unwrap_or_else(|| {
        if ui.is_enabled() && (response.hovered() || response.has_focus()) {
            palette.hover_text.unwrap_or(palette.text)
        } else {
            palette.secondary
        }
    });
    let image = icon.size(TOOLBAR_ICON_SIZE).color(color).image();
    let image = if angle == 0.0 {
        image
    } else {
        image.rotate(angle, Vec2::splat(0.5))
    };
    image.paint_at(
        ui,
        egui::Rect::from_center_size(rect.center(), Vec2::splat(TOOLBAR_ICON_SIZE)),
    );
    response
}

pub(super) fn disclosure_button(
    ui: &mut Ui,
    open: bool,
    name: &str,
    enabled: bool,
    color: Option<Color32>,
    width: f32,
) -> Response {
    ui.add_enabled_ui(enabled, |ui| {
        let response = header_icon_tinted(
            ui,
            disclosure_icon(open),
            egui::Sense::click(),
            color,
            width,
        );
        response.widget_info(|| {
            egui::WidgetInfo::selected(
                egui::WidgetType::CollapsingHeader,
                ui.is_enabled(),
                open,
                name,
            )
        });
        response
            .on_hover_text(name)
            .on_hover_cursor(egui::CursorIcon::PointingHand)
    })
    .inner
}

pub fn configure(ctx: &Context) {
    egui_extras::install_image_loaders(ctx);
}

/// A compact, unframed reorder handle with the app's standard icon styling.
pub fn grip(ui: &mut Ui) -> Response {
    reorder_grip(ui, "track")
}

pub fn reorder_grip(ui: &mut Ui, item: &str) -> Response {
    let name = format!("Reorder {item}");
    let (rect, response) = ui.allocate_exact_size(
        Vec2::splat(crate::toolbars::CONTROL_HEIGHT),
        egui::Sense::click_and_drag(),
    );
    Lucide::Grip
        .size(16.0)
        .stroke_width(2.0)
        .color(if ui.is_enabled() {
            crate::theme::palette(ui.ctx()).secondary
        } else {
            crate::theme::palette(ui.ctx()).border
        })
        .image()
        .alt_text(&name)
        .paint_at(
            ui,
            egui::Rect::from_center_size(rect.center(), Vec2::splat(16.0)),
        );
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), &name)
    });
    let cursor = if response.dragged() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        egui::CursorIcon::Grabbing
    } else {
        egui::CursorIcon::Grab
    };
    response
        .on_hover_text(format!("Reorder {item}"))
        .on_hover_cursor(cursor)
}

/// Shared icon button with a visible tooltip and an accessibility name.
pub fn button(ui: &mut Ui, icon: Lucide, name: &str, enabled: bool, color: Color32) -> Response {
    draw_button(ui, icon, name, enabled, color, None, TOOLBAR_ICON_SIZE)
}

/// Panel action with the shared M/S surface, retaining standard icon-button sizing.
pub(super) fn panel_button(
    ui: &mut Ui,
    icon: Lucide,
    name: &str,
    enabled: bool,
    color: Color32,
) -> Response {
    panel_button_sized(
        ui,
        icon,
        name,
        enabled,
        color,
        Vec2::new(28.0, crate::toolbars::CONTROL_HEIGHT),
        TOOLBAR_ICON_SIZE,
    )
}

/// Compact panel action with the shared surface and 18-point control footprint.
pub(super) fn compact_panel_button(
    ui: &mut Ui,
    icon: Lucide,
    name: &str,
    enabled: bool,
    color: Color32,
) -> Response {
    panel_button_sized(
        ui,
        icon,
        name,
        enabled,
        color,
        Vec2::splat(COMPACT_BUTTON_SIZE),
        12.0,
    )
}

fn panel_button_sized(
    ui: &mut Ui,
    icon: Lucide,
    name: &str,
    enabled: bool,
    color: Color32,
    size: Vec2,
    icon_size: f32,
) -> Response {
    ui.scope(|ui| {
        crate::rows::panel_button_style(ui);
        if size.y < crate::toolbars::CONTROL_HEIGHT {
            ui.spacing_mut().interact_size = size;
            ui.spacing_mut().button_padding = Vec2::splat(3.0);
        }
        let image = icon
            .size(icon_size)
            .stroke_width(2.0)
            .color(color)
            .image()
            .alt_text(name);
        let response = ui.add_enabled(
            enabled,
            egui::Button::image(image)
                .min_size(size)
                .stroke(egui::Stroke::NONE)
                .corner_radius(5),
        );
        response.widget_info(|| {
            egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled() && enabled, name)
        });
        response.on_hover_text(name)
    })
    .inner
}

/// User-supplied fit-width geometry. A white SVG mask takes the same theme tint
/// as the Lucide controls while keeping one embedded image for both themes.
pub(super) fn fit_clip_button(ui: &mut Ui) -> Response {
    fit_width_button(ui, "Fit clip")
}

pub(super) fn note_actions_button(ui: &mut Ui, enabled: bool) -> Response {
    ui.add_enabled(
        enabled,
        egui::Button::new("Edit")
            .right_text(Lucide::ChevronDown.size(TOOLBAR_ICON_SIZE).image())
            .image_tint_follows_text_color(true)
            .min_size(Vec2::splat(TOOLBAR_BUTTON_SIZE)),
    )
}

pub(super) fn fit_width_button(ui: &mut Ui, name: &str) -> Response {
    let image = egui::Image::new(egui::include_image!(
        "../assets/icons/fit-clip-horizontal.svg"
    ))
    .fit_to_exact_size(Vec2::splat(TOOLBAR_ICON_SIZE))
    .tint(crate::theme::palette(ui.ctx()).text)
    .alt_text(name);
    image_button(
        ui,
        image,
        name,
        true,
        Vec2::splat(TOOLBAR_BUTTON_SIZE),
        None,
    )
}

/// User-supplied vertical layout masks, tinted like the other toolbar icons.
pub(super) fn track_rows_button(ui: &mut Ui, collapsed: bool) -> Response {
    let (source, name) = if collapsed {
        (
            egui::include_image!("../assets/icons/expand-vertical.svg"),
            "Expand tracks to two rows",
        )
    } else {
        (
            egui::include_image!("../assets/icons/collapse-vertical.svg"),
            "Collapse tracks to one row",
        )
    };
    let image = egui::Image::new(source)
        .fit_to_exact_size(Vec2::splat(TOOLBAR_ICON_SIZE))
        .tint(crate::theme::palette(ui.ctx()).text)
        .alt_text(name);
    image_button(
        ui,
        image,
        name,
        true,
        Vec2::splat(TOOLBAR_BUTTON_SIZE),
        None,
    )
}

/// Match small-text toggles while retaining the standard button and hit area.
pub fn small_button(
    ui: &mut Ui,
    icon: Lucide,
    name: &str,
    enabled: bool,
    color: Color32,
) -> Response {
    let icon_size = egui::TextStyle::Small.resolve(ui.style()).size;
    draw_button(ui, icon, name, enabled, color, None, icon_size)
}

/// Borderless toolbar toggle with a neutral selected surface and primary icon.
pub fn borderless_toggle(
    ui: &mut Ui,
    icon: Lucide,
    name: &str,
    selected: bool,
    size: Vec2,
) -> Response {
    let palette = crate::theme::palette(ui.ctx());
    borderless_toggle_with_colors(
        ui,
        icon,
        name,
        selected,
        size,
        (palette.border, palette.text),
    )
}

/// Borderless toggle with a semantic active-state fill and contrasting icon.
pub fn borderless_toggle_with_fill(
    ui: &mut Ui,
    icon: Lucide,
    name: &str,
    selected: bool,
    size: Vec2,
    active_fill: Color32,
) -> Response {
    borderless_toggle_with_colors(
        ui,
        icon,
        name,
        selected,
        size,
        (active_fill, crate::theme::contrast_color(active_fill)),
    )
}

/// Borderless toggle with caller-supplied active background and foreground.
pub fn borderless_toggle_with_colors(
    ui: &mut Ui,
    icon: Lucide,
    name: &str,
    selected: bool,
    size: Vec2,
    active_colors: (Color32, Color32),
) -> Response {
    let palette = crate::theme::palette(ui.ctx());
    toggle_with_surface(
        ui,
        icon,
        name,
        selected,
        size,
        active_colors,
        ToggleSurface {
            idle: (Color32::TRANSPARENT, palette.secondary),
            hovered: (
                palette.button_background,
                palette.hover_text.unwrap_or(palette.text),
            ),
            corners: TOGGLE_CORNER_RADIUS,
        },
    )
}

/// Semantic toggle with host-supplied surface colors and joined-control corners.
pub(super) fn toggle_with_surface(
    ui: &mut Ui,
    icon: Lucide,
    name: &str,
    selected: bool,
    size: Vec2,
    active_colors: (Color32, Color32),
    surface_style: ToggleSurface,
) -> Response {
    toggle_with_surface_tooltip(
        ui,
        icon,
        name,
        name,
        selected,
        size,
        active_colors,
        surface_style,
    )
}

#[allow(clippy::too_many_arguments)]
pub(super) fn toggle_with_surface_tooltip(
    ui: &mut Ui,
    icon: Lucide,
    name: &str,
    tooltip: impl Into<egui::WidgetText>,
    selected: bool,
    size: Vec2,
    active_colors: (Color32, Color32),
    surface_style: ToggleSurface,
) -> Response {
    toggle_painted_with_surface_tooltip(
        ui,
        name,
        tooltip,
        selected,
        size,
        active_colors,
        surface_style,
        |ui, rect, color| {
            icon.size(TOOLBAR_ICON_SIZE)
                .stroke_width(2.0)
                .color(color)
                .image()
                .alt_text(name)
                .paint_at(ui, rect);
        },
    )
}

#[allow(clippy::too_many_arguments)]
pub(super) fn toggle_image_with_surface_tooltip(
    ui: &mut Ui,
    image: egui::Image<'_>,
    name: &str,
    tooltip: &str,
    selected: bool,
    size: Vec2,
    active_colors: (Color32, Color32),
    surface_style: ToggleSurface,
) -> Response {
    toggle_painted_with_surface_tooltip(
        ui,
        name,
        tooltip,
        selected,
        size,
        active_colors,
        surface_style,
        |ui, rect, color| {
            image
                .fit_to_exact_size(Vec2::splat(TOOLBAR_ICON_SIZE))
                .tint(color)
                .alt_text(name)
                .paint_at(ui, rect);
        },
    )
}
#[allow(clippy::too_many_arguments)]
fn toggle_painted_with_surface_tooltip(
    ui: &mut Ui,
    name: &str,
    tooltip: impl Into<egui::WidgetText>,
    selected: bool,
    size: Vec2,
    active_colors: (Color32, Color32),
    surface_style: ToggleSurface,
    paint: impl FnOnce(&Ui, egui::Rect, Color32),
) -> Response {
    let ToggleSurface {
        idle,
        hovered: (hover_fill, hover_foreground),
        corners: radius,
    } = surface_style;
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    if response.is_pointer_button_down_on() || response.clicked() {
        response.request_focus();
    }
    let surface = rect;
    let palette = crate::theme::palette(ui.ctx());
    let (fill, mut color) = if selected { active_colors } else { idle };
    ui.painter().rect_filled(surface, radius, fill);
    if !selected && ui.is_enabled() && (response.hovered() || response.is_pointer_button_down_on())
    {
        ui.painter().rect_filled(surface, radius, hover_fill);
        color = hover_foreground;
    }
    if !crate::drag::paints_enabled(ui) {
        color = palette.secondary;
    }
    paint(
        ui,
        egui::Rect::from_center_size(rect.center(), Vec2::splat(TOOLBAR_ICON_SIZE)),
        color,
    );
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::Button, ui.is_enabled(), selected, name)
    });
    response
        .on_hover_text(tooltip)
        .on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Shared circular control with matching icon and border colors.
pub fn circular_button(
    ui: &mut Ui,
    icon: Lucide,
    name: &str,
    selected: Option<bool>,
    size: f32,
) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(size), egui::Sense::click());
    draw_circular_button(ui, icon, name, selected, rect, response)
}

/// Header dot toggle with the same painting as unit enable controls.
pub fn dot_toggle(
    ui: &mut Ui,
    name: &str,
    selected: bool,
    hit_size: Vec2,
    diameter: f32,
    color: egui::Color32,
) -> Response {
    let (_, response) = ui.allocate_exact_size(hit_size, egui::Sense::click());
    paint_dot_toggle(ui, &response, diameter, selected, color);
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::Button, ui.is_enabled(), selected, name)
    });
    response
        .on_hover_text(name)
        .on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Momentary unit-header action with the active modulation dot surface.
pub(super) fn unit_header_action(
    ui: &mut Ui,
    icon: Lucide,
    name: &str,
    hit_size: Vec2,
) -> Response {
    let (_, response) = ui.allocate_exact_size(hit_size, egui::Sense::click());
    let color = crate::theme::palette(ui.ctx()).secondary;
    paint_dot_toggle(ui, &response, crate::panels::UNIT_POWER_SIZE, true, color);
    let mut foreground = crate::theme::contrast_color(color);
    if !crate::drag::paints_enabled(ui) {
        foreground = foreground.gamma_multiply(0.5);
    }
    icon.size(8.0)
        .stroke_width(1.5)
        .color(foreground)
        .image()
        .alt_text(name)
        .paint_at(
            ui,
            egui::Rect::from_center_size(response.rect.center(), Vec2::splat(8.0)),
        );
    response
        .widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), name));
    response
        .on_hover_text(name)
        .on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Paint into an existing response so unit shells retain their stable interaction IDs.
pub use daw_unit_ui::knobs::paint_dot_toggle;

fn draw_circular_button(
    ui: &mut Ui,
    icon: Lucide,
    name: &str,
    selected: Option<bool>,
    rect: egui::Rect,
    response: Response,
) -> Response {
    let on = selected == Some(true) && crate::drag::paints_enabled(ui);
    let (mut fill, color) = if matches!(icon, Lucide::Power) {
        crate::theme::unit_power_colors(ui.ctx(), on)
    } else if on {
        (
            crate::theme::toggle_colors(ui.ctx(), true).0,
            crate::theme::accent(ui.ctx()),
        )
    } else {
        crate::theme::toggle_colors(ui.ctx(), false)
    };
    if selected != Some(true)
        && ui.is_enabled()
        && (response.hovered() || response.is_pointer_button_down_on() || response.has_focus())
    {
        fill = crate::theme::borderless_control_fill(ui.ctx());
    }
    ui.painter().circle(
        rect.center(),
        // Keep the painted outer diameter equal to the allocated control size.
        (rect.width() - 1.0) * 0.5,
        fill,
        egui::Stroke::new(1.0, color),
    );
    let icon_size = rect.width() * 14.0 / crate::toolbars::CONTROL_HEIGHT;
    icon.size(icon_size)
        .stroke_width(2.0)
        .color(color)
        .image()
        .alt_text(name)
        .paint_at(
            ui,
            egui::Rect::from_center_size(rect.center(), Vec2::splat(icon_size)),
        );
    response.widget_info(|| match selected {
        Some(on) => egui::WidgetInfo::selected(egui::WidgetType::Button, ui.is_enabled(), on, name),
        None => egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), name),
    });
    response
        .on_hover_text(name)
        .on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Shared icon toggle with a selected appearance and accessible on/off state.
pub fn toggle_button(
    ui: &mut Ui,
    icon: Lucide,
    name: &str,
    enabled: bool,
    selected: bool,
) -> Response {
    draw_button(
        ui,
        icon,
        name,
        enabled,
        if selected {
            crate::theme::accent(ui.ctx())
        } else {
            crate::theme::palette(ui.ctx()).text
        },
        Some(selected),
        TOOLBAR_ICON_SIZE,
    )
}

fn draw_button(
    ui: &mut Ui,
    icon: Lucide,
    name: &str,
    enabled: bool,
    color: Color32,
    selected: Option<bool>,
    icon_size: f32,
) -> Response {
    let image = icon
        .size(icon_size)
        .stroke_width(2.0)
        .color(color)
        .image()
        .alt_text(name);
    let mut min_size = Vec2::new(28.0, crate::toolbars::CONTROL_HEIGHT);
    if icon_size < TOOLBAR_ICON_SIZE {
        // Reserve the standard icon's space even when drawing a smaller icon.
        let font = egui::FontSelection::default().resolve(ui.style());
        let regular_size = TOOLBAR_ICON_SIZE.min(ui.fonts_mut(|fonts| fonts.row_height(&font)));
        min_size = min_size.max(Vec2::splat(regular_size) + 2.0 * ui.spacing().button_padding);
    }
    image_button(ui, image, name, enabled, min_size, selected)
}

fn image_button(
    ui: &mut Ui,
    image: egui::Image<'_>,
    name: &str,
    enabled: bool,
    min_size: Vec2,
    selected: Option<bool>,
) -> Response {
    let mut button = egui::Button::image(image).min_size(min_size);
    if let Some(selected) = selected {
        button = button.selected(selected);
    }
    let response = ui.add_enabled(enabled, button);
    response.widget_info(|| match selected {
        Some(selected) => egui::WidgetInfo::selected(
            egui::WidgetType::Button,
            ui.is_enabled() && enabled,
            selected,
            name,
        ),
        None => {
            egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled() && enabled, name)
        }
    });
    response.on_hover_text(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toolbar_toggles_preserve_selected_fill_on_hover_and_press() {
        for colors in [
            crate::theme::DARK,
            crate::theme::LIGHT,
            crate::theme::SILVER,
        ] {
            for selected in [false, true] {
                for enabled in [false, true] {
                    let ctx = egui::Context::default();
                    crate::theme::configure(&ctx);
                    daw_unit_ui::theme::apply(
                        &ctx,
                        if colors == crate::theme::DARK {
                            egui::Theme::Dark
                        } else {
                            egui::Theme::Light
                        },
                        colors,
                        crate::theme::PLUGIN_ACCENT,
                    );
                    configure(&ctx);
                    let draw = |events| {
                        let mut rect = egui::Rect::NOTHING;
                        let mut output = ctx.run_ui(
                            egui::RawInput {
                                screen_rect: Some(egui::Rect::from_min_size(
                                    egui::Pos2::ZERO,
                                    Vec2::splat(200.0),
                                )),
                                focused: true,
                                events,
                                ..Default::default()
                            },
                            |ui| {
                                rect = ui
                                    .add_enabled_ui(enabled, |ui| {
                                        borderless_toggle(
                                            ui,
                                            Lucide::Library,
                                            "Library",
                                            selected,
                                            Vec2::splat(TOOLBAR_BUTTON_SIZE),
                                        )
                                    })
                                    .inner
                                    .rect;
                            },
                        );
                        output.textures_delta.clear();
                        (rect, output.shapes)
                    };
                    let (rect, _) = draw(vec![]);
                    let point = rect.center();
                    for pressed in [None, Some(true), Some(false)] {
                        let mut events = vec![egui::Event::PointerMoved(point)];
                        if let Some(pressed) = pressed {
                            events.push(egui::Event::PointerButton {
                                pos: point,
                                button: egui::PointerButton::Primary,
                                pressed,
                                modifiers: Default::default(),
                            });
                        }
                        let (current, shapes) = draw(events);
                        assert_eq!(current, rect);
                        let fill = if selected {
                            colors.border
                        } else {
                            Color32::TRANSPARENT
                        };
                        if enabled {
                            assert!(shapes.iter().any(|shape| matches!(&shape.shape,
                                egui::Shape::Rect(r) if r.rect == rect && r.fill == fill && r.stroke == egui::Stroke::NONE
                                    && r.corner_radius == egui::CornerRadius::same(5))),
                                "selected={selected}, enabled={enabled}, pressed={pressed:?}");
                        }
                        assert_eq!(shapes.iter().any(|shape| matches!(&shape.shape,
                            egui::Shape::Rect(r) if r.rect == rect && r.fill == colors.button_background
                                && r.corner_radius == egui::CornerRadius::same(5))),
                            enabled && !selected);
                    }
                }
            }
        }
    }
}
