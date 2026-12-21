use crate::theme;
use egui::{CornerRadius, Rect, Stroke, StrokeKind, Ui, Vec2};

/// Cover the corners of rectangular child paint and draw a single panel border.
pub(super) fn finish(ui: &Ui, bounds: Rect, corners: u8) {
    if !bounds.is_positive() {
        return;
    }
    let radius = f32::from(corners).min(0.5 * bounds.width().min(bounds.height())) as u8;
    let painter = ui.painter_at(bounds);
    if radius > 0 {
        mask_corners(&painter, bounds, f32::from(radius));
    }
    painter.rect_stroke(
        bounds,
        CornerRadius::same(radius),
        Stroke::new(1.0, theme::palette(ui.ctx()).border),
        StrokeKind::Inside,
    );
}

fn mask_corners(painter: &egui::Painter, bounds: Rect, radius: f32) {
    let backdrop = theme::workspace_chrome(painter.ctx());
    let mut mask = egui::epaint::Mesh::default();
    for (corner, inward) in [
        (bounds.left_top(), Vec2::new(1.0, 1.0)),
        (bounds.right_top(), Vec2::new(-1.0, 1.0)),
        (bounds.left_bottom(), Vec2::new(1.0, -1.0)),
        (bounds.right_bottom(), Vec2::new(-1.0, -1.0)),
    ] {
        let corner_index = mask.vertices.len() as u32;
        mask.colored_vertex(corner, backdrop);
        for segment in 0..=8 {
            let angle = std::f32::consts::FRAC_PI_2 * segment as f32 / 8.0;
            let (sin, cos) = angle.sin_cos();
            let offset = Vec2::new(inward.x * (1.0 - cos), inward.y * (1.0 - sin));
            mask.colored_vertex(corner + offset * radius, backdrop);
            if segment > 0 {
                mask.add_triangle(
                    corner_index,
                    corner_index + segment,
                    corner_index + segment + 1,
                );
            }
        }
    }
    painter.add(egui::Shape::mesh(mask));
}
