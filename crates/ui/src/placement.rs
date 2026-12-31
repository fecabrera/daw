use super::*;
use daw_core::ClipPlacement;

/// Include track controls in the same drop workspace as their timeline lanes.
pub(super) fn drop_bounds(viewport: Rect) -> Rect {
    Rect::from_min_max(
        Pos2::new(viewport.left() - TIMELINE_HEADER_SPAN, viewport.top()),
        viewport.max,
    )
}

impl DawUi {
    pub(super) fn clip_drop_track(
        &self,
        pointer: Pos2,
        viewport: Rect,
    ) -> Option<&daw_core::Track> {
        if !drop_bounds(viewport).contains(pointer) {
            return None;
        }
        self.session.project.tracks.iter().find(|track| {
            self.lane_bounds
                .get(&track.id)
                .is_some_and(|lane| pointer.y >= lane.top() && pointer.y <= lane.bottom())
        })
    }

    pub(super) fn timeline_drop_target(
        &self,
        pointer: Pos2,
        viewport: Rect,
        unsnapped: bool,
    ) -> Option<TimelineDropTarget> {
        if !drop_bounds(viewport).contains(pointer) || self.timeline_beat_row_at(pointer) {
            return None;
        }
        // Track controls always target frame zero, even when the timeline is scrolled.
        let start = if pointer.x < viewport.left() {
            0
        } else {
            self.session.project.frames(
                (self.scroll + f64::from((pointer.x - viewport.left()) / self.zoom)).max(0.0),
            )
        };
        let snap_zoom = (!unsnapped && pointer.x >= viewport.left()).then_some(self.zoom);
        if let Some(track) = self.clip_drop_track(pointer, viewport) {
            return Some(TimelineDropTarget {
                track: Some(track.id),
                start,
                raw_start: start,
                snap_zoom,
                lane: self.lane_bounds[&track.id],
            });
        }
        let top = self.timeline_new_lane_top(viewport);
        if pointer.y < top || top >= viewport.bottom() {
            return None;
        }
        Some(TimelineDropTarget {
            track: None,
            start,
            raw_start: start,
            snap_zoom,
            lane: Rect::from_min_size(
                Pos2::new(viewport.left(), top),
                Vec2::new(viewport.width(), self.track_row_height()),
            ),
        })
    }

    pub(super) fn timeline_new_lane_top(&self, viewport: Rect) -> f32 {
        self.lane_bounds
            .values()
            .map(Rect::bottom)
            .chain(self.timeline_beat_bottom())
            .fold(viewport.top(), f32::max)
    }

    pub(super) fn file_target(
        &self,
        pointer: Pos2,
        viewport: Rect,
        unsnapped: bool,
    ) -> Option<TimelineDropTarget> {
        self.timeline_drop_target(pointer, viewport, unsnapped)
            .filter(|target| {
                target.track.is_none_or(|id| {
                    self.session
                        .project
                        .tracks
                        .iter()
                        .any(|track| track.id == id && track.kind == daw_core::TrackKind::Audio)
                })
            })
    }

    pub(super) fn add_placement_track(
        &self,
        project: &mut daw_core::Project,
        clip: &Clip,
        duplicate: bool,
    ) -> daw_core::Result<Id> {
        if project
            .assets
            .iter()
            .find(|a| a.id == clip.asset_id)
            .is_some_and(|a| a.beat_pattern.is_some())
        {
            return Err(daw_core::Error(
                "Beat clips cannot be transferred to another track".into(),
            ));
        }
        let midi = project
            .assets
            .iter()
            .find(|a| a.id == clip.asset_id)
            .is_some_and(|a| a.midi_pattern.is_some());
        if midi {
            let id = project.add_midi_track()?;
            // Keep the default instrument for copies.
            if duplicate {
                return Ok(id);
            }
            let instrument = self
                .session
                .project
                .tracks
                .iter()
                .find(|t| t.clips.iter().any(|c| c.id == clip.id))
                .or_else(|| {
                    self.session
                        .project
                        .tracks
                        .iter()
                        .find(|t| t.clips.iter().any(|c| c.asset_id == clip.asset_id))
                })
                .and_then(|t| t.instrument.as_ref())
                .map(daw_core::InstrumentSettings::duplicate);
            project.tracks.last_mut().unwrap().instrument = instrument;
            Ok(id)
        } else {
            project.add_track()
        }
    }

    pub(super) fn prepare_placement_tracks(
        &self,
        project: &mut daw_core::Project,
        placements: &[(usize, &Clip)],
        duplicate: bool,
    ) -> daw_core::Result<()> {
        let Some(last) = placements.iter().map(|(index, _)| *index).max() else {
            return Ok(());
        };
        while project.tracks.len() <= last {
            let index = project.tracks.len();
            if let Some((_, clip)) = placements.iter().find(|(target, _)| *target == index) {
                self.add_placement_track(project, clip, duplicate)?;
            } else {
                project.add_track()?;
            }
        }
        Ok(())
    }

    fn move_project(
        &self,
        previews: &[ClipPreview],
        originals: &[ClipPreview],
        duplicate: bool,
    ) -> daw_core::Result<daw_core::Project> {
        let mut next = self.session.project.clone();
        self.prepare_placement_tracks(
            &mut next,
            &originals
                .iter()
                .map(|p| (p.track_index, &p.clip))
                .collect::<Vec<_>>(),
            duplicate,
        )?;
        let mut clips = Vec::with_capacity(previews.len());
        for preview in previews {
            clips.push(ClipPlacement {
                track_id: next.tracks[preview.track_index].id,
                clip: preview.clip.clone(),
            });
        }
        next.placed_clips(&clips)
    }

    pub(super) fn resolve_move_preview(
        &self,
        mut raw: Vec<ClipPreview>,
        duplicate: bool,
    ) -> Vec<ClipPreview> {
        if raw.is_empty() {
            return raw;
        }
        let mut placements = raw.clone();
        if duplicate {
            // Keep the originals in the candidate so copies can trim/split them too.
            // Raw preview IDs still identify the dragged clips for pointer handling.
            for preview in &mut placements {
                preview.clip.id = Id::new_v4();
            }
        }
        match self.move_project(&placements, &raw, duplicate) {
            Ok(next) => {
                let ids = placements.iter().map(|preview| preview.clip.id).collect();
                raw.extend(self.placement_neighbors(&next, &ids));
            }
            Err(_) => raw.iter_mut().for_each(|preview| preview.valid = false),
        }
        raw
    }

    /// Include changed originals and all new fragments; incoming clips are drawn separately.
    pub(super) fn placement_neighbors(
        &self,
        next: &daw_core::Project,
        incoming: &HashSet<Id>,
    ) -> Vec<ClipPreview> {
        let mut previews = Vec::new();
        for (index, track) in self.session.project.tracks.iter().enumerate() {
            for original in &track.clips {
                if incoming.contains(&original.id) {
                    continue;
                }
                let result = next.tracks[index]
                    .clips
                    .iter()
                    .find(|clip| clip.id == original.id);
                if result.is_none_or(|clip| {
                    (clip.start_frame, clip.length_frames)
                        != (original.start_frame, original.length_frames)
                }) {
                    previews.push(ClipPreview {
                        track: track.id,
                        track_index: index,
                        clip: result.unwrap_or(original).clone(),
                        valid: true,
                        removed: result.is_none(),
                    });
                }
            }
            for clip in &next.tracks[index].clips {
                if !incoming.contains(&clip.id)
                    && !track.clips.iter().any(|original| original.id == clip.id)
                {
                    previews.push(ClipPreview {
                        track: track.id,
                        track_index: index,
                        clip: clip.clone(),
                        valid: true,
                        removed: false,
                    });
                }
            }
        }
        previews
    }

    pub(super) fn mask_neighbor_previews(
        &self,
        ui: &egui::Ui,
        viewport: Rect,
        previews: &[ClipPreview],
    ) {
        for preview in previews {
            if let Some(lane) = self.preview_lane(preview)
                && let Some(original) = self.session.project.tracks[preview.track_index]
                    .clips
                    .iter()
                    .find(|clip| clip.id == preview.clip.id)
            {
                self.mask_clip_preview(ui, viewport, lane, preview.track, original);
            }
        }
    }

    pub(super) fn mask_clip_preview(
        &self,
        ui: &egui::Ui,
        viewport: Rect,
        lane: Rect,
        track: Id,
        original: &Clip,
    ) {
        let block = self.clip_block(lane, original, original.start_frame);
        let painter = ui.painter_at(viewport.intersect(lane).intersect(block));
        let palette = theme::palette(ui.ctx());
        let background = if self.view_mode == ViewMode::Timeline && self.track_selected(track) {
            theme::selected_track_background(ui.ctx())
        } else {
            palette.background
        };
        painter.rect_filled(block, 0.0, background);
        self.paint_grid(&painter, lane);
        if self.view_mode == ViewMode::Timeline {
            panels::ControlPanel::paint_row_dividers(&painter, lane, false, true);
        } else {
            painter.line_segment(
                [lane.left_bottom(), lane.right_bottom()],
                Stroke::new(1.0, palette.border),
            );
        }
    }

    pub(super) fn publish_catalog_clips(
        &mut self,
        project: daw_core::Project,
        track: Id,
        clips: Vec<Id>,
    ) {
        self.ensure_history();
        if self.prepare_audio_edit(&project, Some((track, clips.clone()))) {
            return;
        }
        self.session.project = project;
        self.select_clip(clips[0], track, false);
        self.selected_clips.extend(clips);
        self.changed();
    }

    pub(super) fn finish_clip_move(&mut self, drag: &Drag, mut previews: Vec<ClipPreview>) {
        if previews.is_empty() || previews.iter().any(|preview| !preview.valid) {
            return;
        }
        let primary = previews
            .iter()
            .position(|preview| preview.clip.id == drag.clip.id)
            .unwrap_or(0);
        if drag.duplicate {
            let mut next = self.session.project.clone();
            if let Err(error) = self.prepare_placement_tracks(
                &mut next,
                &previews
                    .iter()
                    .map(|p| (p.track_index, &p.clip))
                    .collect::<Vec<_>>(),
                true,
            ) {
                self.fail(error);
                return;
            }
            for preview in &mut previews {
                preview.track = next.tracks[preview.track_index].id;
            }
            let clips = previews
                .into_iter()
                .map(|preview| SelectedClip {
                    track: preview.track,
                    track_index: preview.track_index,
                    clip: preview.clip,
                })
                .collect();
            self.insert_clips(next, clips, primary);
            return;
        }
        if previews.iter().all(|preview| {
            self.session.project.tracks.iter().any(|track| {
                track.id == preview.track
                    && track.clips.iter().any(|clip| {
                        clip.id == preview.clip.id && clip.start_frame == preview.clip.start_frame
                    })
            })
        }) {
            return;
        }
        match self.move_project(&previews, &previews, false) {
            Ok(next) => {
                let track = next.tracks[previews[primary].track_index].id;
                let mut ids: Vec<_> = previews.iter().map(|preview| preview.clip.id).collect();
                if let Some(primary) = ids.iter().position(|id| *id == drag.clip.id) {
                    ids.swap(0, primary);
                }
                if self.prepare_audio_edit(&next, Some((track, ids))) {
                    return;
                }
                self.selected_clip = Some(drag.clip.id);
                self.selected_clips = previews.iter().map(|preview| preview.clip.id).collect();
                self.session.project = next;
                self.prune_clip_selection();
                self.select_tracks_for_clips(Some(track));
                self.changed();
            }
            Err(error) => self.fail(error),
        }
    }
}
