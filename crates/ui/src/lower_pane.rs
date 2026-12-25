//! Shared chrome for editor, effects, and instrument lanes.
use crate::{drag, fonts, icons, menus, theme};
use egui::{Align, Layout, Pos2, Rect, Sense, Stroke, Ui, UiBuilder, Vec2};

pub(super) const GAP: f32 = 6.0;
const HEADER_HEIGHT: f32 = 34.0;
const HORIZONTAL_INSET: f32 = 12.0;
const fn top_padding(framed: bool) -> f32 {
    if framed { 0.0 } else { GAP }
}

pub(super) const fn chrome_height(framed: bool) -> f32 {
    top_padding(framed) + HEADER_HEIGHT + 1.0
}

pub(super) fn frame(ui: &Ui, strip: Rect, framed: bool) -> (Rect, Rect) {
    paint_frame(ui, strip, framed, 0.0)
}

pub(super) fn card(ui: &Ui, bounds: Rect) -> (Rect, Rect) {
    paint_frame(ui, bounds, true, 8.0)
}

fn paint_frame(ui: &Ui, strip: Rect, framed: bool, radius: f32) -> (Rect, Rect) {
    let palette = theme::palette(ui.ctx());
    let painter = ui.painter_at(strip);
    painter.rect_filled(strip, radius, theme::workspace_chrome(ui.ctx()));
    if radius > 0.0 {
        painter.rect_stroke(
            strip,
            radius,
            Stroke::new(1.0, palette.border),
            egui::StrokeKind::Inside,
        );
    }
    if !framed {
        painter.hline(
            strip.x_range(),
            strip.top() + GAP * 0.5,
            Stroke::new(1.0, palette.border),
        );
    }
    let top = strip.top() + top_padding(framed);
    let header = Rect::from_min_max(
        Pos2::new(strip.left(), top.min(strip.bottom())),
        Pos2::new(strip.right(), (top + HEADER_HEIGHT).min(strip.bottom())),
    );
    painter.hline(
        header.x_range(),
        (header.bottom() + 0.5).min(strip.bottom()),
        Stroke::new(1.0, palette.border),
    );
    let content = Rect::from_min_max(
        Pos2::new(strip.left(), (header.bottom() + 1.0).min(strip.bottom())),
        strip.max,
    );
    (header, content)
}

pub(super) fn unit_scroll(id: impl egui::AsIdSalt) -> egui::ScrollArea {
    egui::ScrollArea::horizontal()
        .id_salt(id)
        .scroll_source(egui::scroll_area::ScrollSource {
            drag: egui::scroll_area::DragScroll::Never,
            ..Default::default()
        })
}

pub(super) fn add_button(ui: &mut Ui, label: &str, enabled: bool, bright: bool) -> egui::Response {
    drag::guarded(ui, enabled, bright, |ui| {
        icons::borderless_toggle(
            ui,
            icons::Lucide::Plus,
            label,
            false,
            Vec2::splat(icons::TOOLBAR_BUTTON_SIZE),
        )
    })
    .inner
}

pub(super) fn add_menu<T>(
    button: &egui::Response,
    enabled: bool,
    contents: impl FnOnce(&mut Ui) -> Option<T>,
) -> Option<T> {
    let menu = egui::Popup::menu(button).style(menus::popup_style(&button.ctx));
    let menu = if enabled {
        menu
    } else {
        menu.open_memory(Some(egui::SetOpenCommand::Bool(false)))
    };
    let selected = menu
        .show(|ui| menus::layout(ui, menus::MIN_WIDTH, contents))
        .and_then(|result| result.inner);
    if selected.is_some() {
        egui::Popup::close_id(&button.ctx, egui::Popup::default_response_id(button));
    }
    selected
}

pub(super) fn actions(ui: &mut Ui, header: Rect, id: impl egui::AsIdSalt) -> Ui {
    let mut actions = ui.new_child(
        UiBuilder::new()
            .id_salt(id)
            .max_rect(header.shrink2(Vec2::new(HORIZONTAL_INSET, 0.0)))
            .layout(Layout::right_to_left(Align::Center)),
    );
    actions.set_clip_rect(header.intersect(ui.clip_rect()));
    actions.spacing_mut().item_spacing.x = 10.0;
    actions
}

pub(super) fn title(
    ui: &mut Ui,
    header: Rect,
    actions_left: f32,
    icon: icons::Lucide,
    name: &str,
    detail: Option<&str>,
) {
    let bounds = Rect::from_min_max(
        header.min + Vec2::new(HORIZONTAL_INSET, 0.0),
        Pos2::new(actions_left - 10.0, header.bottom()),
    );
    if !bounds.is_positive() {
        return;
    }

    let colors = theme::palette(ui.ctx());
    let mut title = ui.new_child(
        UiBuilder::new()
            .id_salt("lower-pane-title")
            .max_rect(bounds)
            .layout(Layout::left_to_right(Align::Center)),
    );
    title.set_clip_rect(bounds.intersect(ui.clip_rect()));
    title.spacing_mut().item_spacing.x = 6.0;
    title.add(icon.size(14.0).color(colors.text).image());
    title.add(
        egui::Label::new(
            egui::RichText::new(name)
                .font(fonts::semibold(12.0))
                .color(colors.text),
        )
        .truncate(),
    );
    if let Some(detail) = detail {
        let (divider, _) = title.allocate_exact_size(Vec2::new(1.0, 16.0), Sense::hover());
        title.painter().rect_filled(divider, 0.0, colors.border);
        title.add(
            egui::Label::new(
                egui::RichText::new(detail)
                    .size(11.0)
                    .color(colors.secondary),
            )
            .truncate(),
        );
    }
}
