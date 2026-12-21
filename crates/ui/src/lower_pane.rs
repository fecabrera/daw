//! Shared frameless shell for the Timeline editor and the lower Effects Lane.
use crate::{fonts, icons, theme};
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
    let palette = theme::palette(ui.ctx());
    let painter = ui.painter_at(strip);
    painter.rect_filled(strip, 0.0, theme::workspace_chrome(ui.ctx()));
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

pub(super) fn actions(ui: &mut Ui, header: Rect, id: &str) -> Ui {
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
