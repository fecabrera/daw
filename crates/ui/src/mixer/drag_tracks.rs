use super::*;
use daw_core::TrackKind;

impl DawUi {
    pub(crate) fn mixer_track_header(strip: Rect, gutter: f32) -> Rect {
        Rect::from_min_size(
            Pos2::new(strip.left(), strip.top() + gutter),
            Vec2::new(strip.width(), HEADER_HEIGHT),
        )
    }

    pub(super) fn mixer_track_reorder(
        &mut self,
        ui: &egui::Ui,
        strips: &[(Id, Rect)],
        viewport: Rect,
        gutter: f32,
    ) {
        let Some(id) = self.track_drag else { return };
        let project = &self.session.project;
        if project
            .tracks
            .iter()
            .any(|track| track.id == id && track.kind == TrackKind::Return)
        {
            return;
        }
        if !self.editing_enabled()
            || !ui.is_enabled()
            || self.track_name_edit.is_some()
            || ui.input(|i| !i.focused || i.key_pressed(egui::Key::Escape))
        {
            self.track_drag = None;
            return;
        }
        let mut track_ids = self.track_drag_selection(id);
        track_ids.retain(|id| {
            !project
                .tracks
                .iter()
                .any(|track| track.id == *id && track.kind == TrackKind::Return)
        });
        let pointer = ui
            .input(|i| i.pointer.latest_pos())
            .filter(|p| viewport.x_range().contains(p.x) && p.y <= viewport.bottom());
        let target =
            pointer.and_then(|point| self.mixer_track_drop(strips, point, &track_ids, gutter));
        let changed = target
            .filter(|(parent, index, _, _)| self.track_move_changed(&track_ids, *parent, *index));
        if let Some((_, _, x, group)) = changed {
            let painter = ui.painter_at(viewport);
            let color = theme::accent(ui.ctx());
            if let Some(header) = group {
                painter.rect_filled(header, 0.0, color.gamma_multiply(0.28));
            } else {
                let x = x.clamp(viewport.left(), viewport.right());
                painter.vline(x, viewport.y_range(), Stroke::new(2.0, color));
            }
        }
        ui.ctx().set_cursor_icon(if target.is_some() {
            egui::CursorIcon::Grabbing
        } else {
            egui::CursorIcon::NotAllowed
        });
        if ui.input(|i| i.pointer.button_released(egui::PointerButton::Primary)) {
            self.track_drag = None;
            if let Some((group_id, index, _, _)) = changed {
                self.edit(Edit::MoveTracks {
                    track_ids,
                    group_id,
                    index,
                });
            }
        } else if !ui.input(|i| i.pointer.primary_down()) {
            self.track_drag = None;
        } else if let Some(point) = pointer {
            let edge = 24.0_f32.min(viewport.width() / 2.0);
            let direction = if point.x < viewport.left() + edge {
                1.0
            } else if point.x > viewport.right() - edge {
                -1.0
            } else {
                0.0
            };
            if direction != 0.0 {
                let delta = direction * 360.0 * ui.input(|i| i.stable_dt.min(0.05));
                ui.scroll_with_delta_animation(
                    Vec2::new(delta, 0.0),
                    egui::style::ScrollAnimation::none(),
                );
                ui.ctx().request_repaint();
            }
        }
    }

    fn mixer_track_drop(
        &self,
        strips: &[(Id, Rect)],
        point: Pos2,
        selection: &[Id],
        gutter: f32,
    ) -> Option<(Option<Id>, usize, f32, Option<Rect>)> {
        let project = &self.session.project;
        let moved = project.moving_track_indices(selection);
        let indices: HashMap<_, _> = project
            .tracks
            .iter()
            .enumerate()
            .map(|(index, track)| (track.id, index))
            .collect();
        let index_of = |id| indices.get(&id).copied();
        let in_remaining = |index| index - moved.iter().filter(|&&moving| moving < index).count();
        let end = |index: usize| {
            project
                .track_subtree(project.tracks[index].id)
                .ok()
                .map(|span| span.end)
        };
        let boundary = |index: usize| {
            strips
                .iter()
                .find(|(id, _)| index_of(*id).is_some_and(|row| row >= index))
                .map(|(_, rect)| rect.left())
                .or_else(|| strips.last().map(|(_, rect)| rect.right()))
        };
        let find_strip = |id| {
            strips
                .iter()
                .find(|(row, _)| *row == id)
                .map(|(_, rect)| *rect)
        };
        let (parent, slot, x, highlight) = if let Some((id, rect)) = strips
            .iter()
            .find(|(_, rect)| rect.x_range().contains(point.x))
        {
            // A Beat subtrack does not accept project tracks. Its parent moves as one branch.
            let mut anchor = index_of(*id).or_else(|| {
                project.tracks.iter().position(|track| {
                    track
                        .beat
                        .as_ref()
                        .is_some_and(|beat| beat.subtracks.iter().any(|row| row.id == *id))
                })
            })?;
            let track = &project.tracks[anchor];
            let mut header = Self::mixer_track_header(*rect, gutter);
            let empty_group = track.kind == TrackKind::Group
                && project
                    .tracks
                    .get(anchor + 1)
                    .is_none_or(|next| next.group_id != Some(track.id));
            if empty_group {
                header.min.y =
                    rect.top() + project.track_depth(track.id).min(3) as f32 * GROUP_GUTTER_HEIGHT;
            }
            let fraction = (point.x - rect.left()) / rect.width();
            if track.kind == TrackKind::Group
                && (empty_group || (0.25..=0.75).contains(&fraction))
                && header.contains(point)
            {
                (Some(track.id), end(anchor)?, header.right(), Some(header))
            } else {
                let after = fraction >= 0.5;
                let depth = ((point.y - rect.top()) / GROUP_GUTTER_HEIGHT).max(0.0) as usize;
                while project.track_depth(project.tracks[anchor].id).min(3) > depth {
                    anchor = index_of(project.tracks[anchor].group_id?)?;
                }
                let track = &project.tracks[anchor];
                let slot = if after { end(anchor)? } else { anchor };
                let x = if after {
                    boundary(slot)?
                } else {
                    find_strip(track.id)?.left()
                };
                (track.group_id, slot, x, None)
            }
        } else {
            let (_, last) = strips.last()?;
            if point.x < last.right() {
                return None;
            }
            (None, project.tracks.len(), last.right(), None)
        };
        let slot = in_remaining(slot);
        project
            .can_move_tracks(selection, parent, slot)
            .then_some((parent, slot, x, highlight))
    }
}
