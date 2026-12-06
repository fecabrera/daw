//! Shared live spectrum geometry and paint; no audio or parameter ownership.
use crate::{layout, theme};
use daw_unit_core::{SpectrumCache, SpectrumMeter, SpectrumReading};
use egui::{Id, Rect, Stroke, Ui, Vec2};
pub const WIDTH: f32 = 3.0 * layout::UNIT_STRIP_WIDTH;
pub(crate) const CURVE_STROKE_WIDTH: f32 = 1.5;
const EXPANDED_PLOT_INSET: Vec2 = Vec2::new(24.0, 17.0);
const COMPACT_PLOT_INSET: Vec2 = Vec2::new(9.0, 4.0);
const FOOTER_GAP: f32 = 6.0;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Presentation {
    Expanded,
    Compact,
    Hidden,
}

impl Presentation {
    pub(crate) fn from_compact(compact: bool) -> Self {
        if compact {
            Self::Compact
        } else {
            Self::Expanded
        }
    }
}

pub(crate) fn chart(ui: &mut Ui, height: f32, compact: bool) -> Rect {
    if compact {
        ui.allocate_exact_size(
            Vec2::new(ui.available_width(), height),
            egui::Sense::hover(),
        )
        .0
    } else {
        allocate_expanded_chart(ui, expanded_content_height(height)).0
    }
}

pub(crate) fn expanded_content_height(strip_height: f32) -> f32 {
    strip_height - layout::COMPACT_BUTTON_SIZE - FOOTER_GAP
}

pub(crate) fn allocate_expanded_chart(ui: &mut Ui, height: f32) -> (Rect, egui::Response) {
    let spacing = ui.spacing().item_spacing.y;
    ui.spacing_mut().item_spacing.y = FOOTER_GAP;
    let chart = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), height.max(0.0)),
        egui::Sense::hover(),
    );
    ui.spacing_mut().item_spacing.y = spacing;
    chart
}

pub(crate) fn plot_rect(chart: Rect, compact: bool) -> Rect {
    if compact {
        chart.shrink2(COMPACT_PLOT_INSET)
    } else {
        let mut plot = chart.shrink2(EXPANDED_PLOT_INSET);
        plot.max.y -= 2.0;
        plot
    }
}

pub fn frequency_x(plot: Rect, hz: f32) -> f32 {
    plot.left() + plot.width() * (hz.clamp(20.0, 20000.0) / 20.0).ln() / 1000.0_f32.ln()
}
pub fn cached_reading(ui: &Ui, meter: &SpectrumMeter) -> Option<SpectrumReading> {
    let id = ui.id().with("spectrum-cache");
    let mut cache = ui
        .data_mut(|d| d.get_temp::<SpectrumCache>(id))
        .unwrap_or_default();
    let reading = cache.read(meter);
    ui.data_mut(|d| d.insert_temp(id, cache));
    reading
}
pub(crate) fn surface(ui: &Ui, chart: Rect) -> (egui::Painter, Stroke) {
    let palette = theme::palette(ui.ctx());
    let p = ui.painter_at(chart);
    p.rect_filled(chart, 2.0, palette.background);
    let grid = Stroke::new(1.0, palette.secondary.gamma_multiply(0.12));
    (p, grid)
}
pub(crate) fn axes(ui: &Ui, chart: Rect, range: (f32, f32), ticks: &[f32], compact: bool) -> Rect {
    let plot = plot_rect(chart, compact);
    let palette = theme::palette(ui.ctx());
    let (p, grid) = surface(ui, chart);
    let font = egui::FontId::proportional(9.0);
    for hz in [
        20.0, 50.0, 100.0, 200.0, 500.0, 1000.0, 2000.0, 5000.0, 10000.0, 20000.0,
    ] {
        p.vline(frequency_x(plot, hz), plot.y_range(), grid);
        if !compact && [20.0, 100.0, 1000.0, 10000.0, 20000.0].contains(&hz) {
            let label = if hz >= 1000.0 {
                format!("{:.0}k", hz / 1000.0)
            } else {
                format!("{hz:.0}")
            };
            p.text(
                egui::pos2(frequency_x(plot, hz), plot.bottom() + 4.0),
                egui::Align2::CENTER_TOP,
                label,
                font.clone(),
                palette.secondary,
            );
        }
    }
    for db in ticks {
        let y = plot.bottom() - plot.height() * (db - range.0) / (range.1 - range.0);
        p.hline(
            plot.x_range(),
            y,
            if *db == 0.0 {
                Stroke::new(1.0, palette.secondary.gamma_multiply(0.5))
            } else {
                grid
            },
        );
        if !compact {
            p.text(
                egui::pos2(plot.left() - 4.0, y),
                egui::Align2::RIGHT_CENTER,
                format!("{db:+.0}"),
                font.clone(),
                palette.secondary,
            );
        }
    }
    plot
}
pub(crate) fn paint(ui: &Ui, id: Id, plot: Rect, reading: Option<&SpectrumReading>, enabled: bool) {
    let palette = theme::palette(ui.ctx());
    let points = crate::eq_spectrum::points(ui, id, plot, reading, enabled);
    if points.is_empty() {
        return;
    }
    let mut mesh = egui::Mesh::default();
    for pair in points.windows(2) {
        let base = mesh.vertices.len() as u32;
        for pos in [
            egui::pos2(pair[0].x, plot.bottom()),
            pair[0],
            pair[1],
            egui::pos2(pair[1].x, plot.bottom()),
        ] {
            mesh.colored_vertex(pos, palette.secondary.gamma_multiply(0.12));
        }
        mesh.add_triangle(base, base + 1, base + 2);
        mesh.add_triangle(base, base + 2, base + 3);
    }
    let p = ui.painter_at(plot);
    p.add(egui::Shape::mesh(mesh));
    p.add(egui::Shape::line(
        points,
        Stroke::new(1.0, palette.secondary.gamma_multiply(0.5)),
    ));
}

/// Shared EQ-style handle. The caller paints any label separately.
pub(crate) fn band_handle(
    ui: &Ui,
    painter: &egui::Painter,
    center: egui::Pos2,
    radius: f32,
    selected: bool,
    enabled: bool,
) -> egui::Color32 {
    let palette = theme::palette(ui.ctx());
    let color = if selected && enabled {
        theme::accent(ui.ctx())
    } else {
        palette.secondary
    };
    painter.circle_filled(center, radius, palette.panel);
    painter.circle_stroke(
        center,
        radius + if selected { 1.0 } else { 0.0 },
        egui::Stroke::new(1.25, color),
    );
    color
}
