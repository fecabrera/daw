use super::*;
use crate::beat_grid::{stroke_y, trace_pointer, velocity_at};

pub(super) struct VelocityCell {
    pub clip: Id,
    pub note: Id,
    pub pitch: u8,
    pub velocity: u8,
    pub left: f32,
    pub right: f32,
}

pub(super) struct VelocityStroke {
    track: Id,
    revision: u64,
    viewport: Rect,
    zoom: f32,
    scroll: f64,
    previous: Option<Pos2>,
    values: HashMap<(Id, Id), u8>,
}

impl DawUi {
    pub(super) fn midi_velocity_lane(
        &mut self,
        ui: &mut egui::Ui,
        track: &daw_core::Track,
        assets: &[daw_core::Asset],
        lane: Rect,
        mut cells: Vec<VelocityCell>,
        scrollbar: Option<Rect>,
    ) {
        let previous = self.midi_editor.velocity_stroke.take();
        #[cfg(test)]
        {
            self.midi_editor.velocity_cells.clear();
            self.midi_editor.velocity_lane_bounds = lane;
        }
        if !lane.is_positive() || lane.width() <= KEY_WIDTH {
            return;
        }
        let palette = theme::palette(ui.ctx());
        let (accent, accent_text) = theme::accent_button_colors(ui.ctx());
        let grid = lane.with_min_x(lane.left() + KEY_WIDTH);
        let visible = grid.intersect(ui.clip_rect());
        let painter = ui.painter_at(lane);
        painter.rect_filled(lane, 0.0, palette.panel);
        self.paint_grid(&ui.painter_at(grid), grid);
        painter.line_segment(
            [lane.left_top(), lane.right_top()],
            Stroke::new(1.0, palette.divider),
        );
        painter.line_segment(
            [grid.left_top(), grid.left_bottom()],
            Stroke::new(1.0, palette.divider),
        );
        painter.text(
            lane.left_center() + Vec2::new(6.0, 0.0),
            egui::Align2::LEFT_CENTER,
            "Velocity",
            fonts::semibold(10.0),
            palette.text,
        );

        cells.sort_unstable_by(|a, b| {
            a.left
                .total_cmp(&b.left)
                .then_with(|| (a.pitch, a.clip, a.note).cmp(&(b.pitch, b.clip, b.note)))
        });
        let mut tiles = Vec::new();
        let mut first = 0;
        while first < cells.len() {
            let left = cells[first].left;
            let end = first + cells[first..].partition_point(|cell| cell.left == left);
            let group = &cells[first..end];
            let wanted = group
                .iter()
                .map(|cell| cell.right)
                .fold(left + 30.0 * group.len() as f32, f32::max);
            let right = cells.get(end).map_or(wanted, |cell| wanted.min(cell.left));
            let width = (right - left) / group.len() as f32;
            let inset = 1.0_f32.min(width / 4.0);
            for (index, cell) in group.iter().enumerate() {
                let x = left + index as f32 * width;
                let rect = Rect::from_min_max(
                    Pos2::new(x + inset, grid.top() + 2.0),
                    Pos2::new(x + width - inset, grid.bottom() - 2.0),
                );
                let hit = rect.intersect(visible);
                if hit.is_positive() {
                    tiles.push((cell, rect, hit));
                }
            }
            first = end;
        }

        let allowed = self.editing_enabled()
            && !drag::cancelled(ui)
            && !egui::Popup::is_any_open(ui.ctx())
            && self.drag.is_none();
        let mut stroke = previous.filter(|stroke| {
            allowed
                && stroke.track == track.id
                && stroke.revision == self.change_revision
                && stroke.viewport == lane
                && stroke.zoom == self.view_zoom()
                && stroke.scroll == self.view_scroll()
                && ui.input(|i| i.pointer.primary_down() || i.pointer.primary_released())
        });
        let mut started = false;
        if allowed
            && stroke.is_none()
            && let Some(origin) = ui.input(|i| {
                i.pointer
                    .primary_pressed()
                    .then(|| i.pointer.press_origin())
                    .flatten()
            })
            && visible.contains(origin)
            && !scrollbar.is_some_and(|rail| rail.contains(origin))
            && !tiles.is_empty()
        {
            started = true;
            stroke = Some(VelocityStroke {
                track: track.id,
                revision: self.change_revision,
                viewport: lane,
                zoom: self.view_zoom(),
                scroll: self.view_scroll(),
                previous: Some(origin),
                values: HashMap::new(),
            });
        }
        let released = stroke.as_mut().is_some_and(|stroke| {
            trace_pointer(ui, &mut stroke.previous, started, |start, end| {
                for (cell, rect, hit) in &tiles {
                    if let Some(y) = stroke_y(start, end, *hit) {
                        let key = (cell.clip, cell.note);
                        let velocity = velocity_at(*rect, y);
                        if velocity == cell.velocity {
                            stroke.values.remove(&key);
                        } else {
                            stroke.values.insert(key, velocity);
                        }
                    }
                }
            })
        });
        let tile_painter = ui.painter_at(visible);
        for (cell, rect, hit) in tiles {
            let velocity = stroke
                .as_ref()
                .and_then(|stroke| stroke.values.get(&(cell.clip, cell.note)))
                .copied()
                .unwrap_or(cell.velocity);
            tile_painter.rect_filled(rect, 3.0, palette.panel.lerp_to_gamma(accent, 0.5));
            let text = if (rect.height() - 4.0) * f32::from(velocity) / 127.0 >= 10.0 {
                accent_text
            } else {
                palette.text
            };
            crate::beat_editor::paint_step_velocity(&tile_painter, rect, velocity, accent, text);
            #[cfg(test)]
            self.midi_editor
                .velocity_cells
                .insert((cell.clip, cell.note), hit);
            let response = ui
                .interact(
                    hit,
                    ui.id().with(("midi-velocity", cell.clip, cell.note)),
                    Sense::hover(),
                )
                .on_hover_text(format!("Velocity {velocity}"));
            if allowed && (response.hovered() || stroke.is_some()) {
                ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeVertical);
            }
        }
        let x = self.project_playhead_x(grid.left(), self.view_scroll(), self.view_zoom());
        if visible.x_range().contains(x) {
            paint_project_playhead(&tile_painter, x, grid.top(), grid.bottom());
        }
        if let Some(stroke) = stroke {
            if released {
                let edits = track
                    .clips
                    .iter()
                    .filter_map(|clip| {
                        if !stroke.values.keys().any(|(changed, _)| *changed == clip.id) {
                            return None;
                        }
                        let mut pattern = assets
                            .iter()
                            .find(|asset| asset.id == clip.asset_id)?
                            .midi_pattern
                            .clone()?;
                        for note in &mut pattern.notes {
                            if let Some(velocity) = stroke.values.get(&(clip.id, note.id)) {
                                note.velocity = *velocity;
                            }
                        }
                        Some(Edit::ReplaceMidiPattern {
                            clip_id: clip.id,
                            pattern,
                        })
                    })
                    .collect::<Vec<_>>();
                if !edits.is_empty() {
                    self.edit(Edit::Batch(edits));
                }
            } else {
                self.midi_editor.velocity_stroke = Some(stroke);
            }
            ui.ctx().request_repaint();
        }
    }
}
