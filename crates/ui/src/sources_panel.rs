use crate::{
    ClipPreview, DawUi, ViewMode, drag, musical_time, panels::ControlPanel, placement_start,
    selection_focus::SelectionFocus,
};
use daw_core::{Asset, Clip, ClipPlacement, Id, Project};
use egui::{CursorIcon, Pos2, Rect, RichText, Ui};
use std::collections::HashSet;

#[derive(Default)]
pub(super) struct SourcesCatalog {
    project: Option<Id>,
    selected: HashSet<Id>,
    focus: SelectionFocus,
    drag: Option<SourceDrag>,
}

impl SourcesCatalog {
    pub(super) fn clear(&mut self) {
        self.selected.clear();
        self.drag = None;
    }
}

struct SourceDrag {
    source: Id,
    revision: u64,
    origin: Pos2,
    active: bool,
    candidate: Option<SourcePlacement>,
}

struct SourcePlacement {
    target: Option<Id>,
    track: Id,
    start: u64,
    project: Project,
    incoming: Vec<Id>,
    previews: Vec<ClipPreview>,
}

impl DawUi {
    pub(super) fn sources_visible(&self) -> bool {
        match self.view_mode {
            ViewMode::Timeline => self.timeline_sources_visible,
            ViewMode::Instrument => self.instrument_sources_visible,
            ViewMode::Mixer => self.mixer_effects.sources,
            #[cfg(test)]
            ViewMode::Edit => self.editor_effects.sources,
        }
    }

    pub(super) fn set_sources_visible(&mut self, visible: bool) {
        match self.view_mode {
            ViewMode::Timeline => self.timeline_sources_visible = visible,
            ViewMode::Instrument => self.instrument_sources_visible = visible,
            ViewMode::Mixer => self.mixer_effects.sources = visible,
            #[cfg(test)]
            ViewMode::Edit => self.editor_effects.sources = visible,
        }
        if !visible {
            self.sources_catalog.clear();
        }
    }

    pub(super) fn sources_panel(
        &mut self,
        ui: &mut Ui,
        panel: &ControlPanel,
        bounds: Rect,
        allowed: bool,
    ) {
        let header = panel.header(ui, "Sources", |_| {});
        ControlPanel::row_dividers(ui, header.response.rect, false, true);
        let (mut audio, mut midi, mut beats) = (Vec::new(), Vec::new(), Vec::new());
        for source in &self.session.project.assets {
            if source.midi_pattern.is_some() {
                midi.push(source);
            } else if source.beat_pattern.is_some() {
                beats.push(source);
            } else {
                audio.push(source);
            }
        }
        let keep_brightness = self.effects_keep_brightness(ui.ctx());
        let catalog = &mut self.sources_catalog;
        catalog.focus.set_vertical_scroll(ui, bounds);
        // Keep row hit targets registered through release for the next gesture.
        let rows_enabled = allowed || catalog.drag.is_some();
        let can_drag = allowed && self.view_mode == ViewMode::Timeline;
        let revision = self.change_revision;
        panel
            .catalog_scroll_area("Sources", bounds, header.response.rect)
            .show(ui, |ui| {
                panel.catalog_body(ui, |ui| {
                    for ((name, entries), open) in
                        [("Audio", audio), ("MIDI", midi), ("Beats", beats)]
                            .into_iter()
                            .zip(&mut self.sources_folders_open)
                    {
                        ui.push_id(name, |ui| {
                            let folder = drag::guarded(ui, rows_enabled, keep_brightness, |ui| {
                                panel.catalog_folder(ui, name, *open)
                            })
                            .inner;
                            if allowed && folder.clicked() {
                                *open = !*open;
                                if !*open {
                                    for source in &entries {
                                        catalog.selected.remove(&source.id);
                                    }
                                }
                            }
                            if *open {
                                for source in entries {
                                    let response = ui
                                        .push_id(source.id, |ui| {
                                            drag::guarded(ui, rows_enabled, keep_brightness, |ui| {
                                                panel
                                                    .catalog_item(
                                                        ui,
                                                        &source.name,
                                                        catalog.selected.contains(&source.id),
                                                        true,
                                                    )
                                                    .on_hover_text(&source.name)
                                            })
                                            .inner
                                        })
                                        .inner;
                                    if can_drag
                                        && catalog.drag.is_none()
                                        && let Some(origin) = drag::press_origin(ui, &response)
                                    {
                                        response.request_focus();
                                        catalog.focus.set_keyboard_target(response.id);
                                        catalog.drag = Some(SourceDrag {
                                            source: source.id,
                                            revision,
                                            origin,
                                            active: false,
                                            candidate: None,
                                        });
                                    }
                                    if allowed && response.clicked() {
                                        response.request_focus();
                                        catalog.focus.set_keyboard_target(response.id);
                                        if !ui.input(|i| i.modifiers.shift) {
                                            catalog.selected.clear();
                                        }
                                        if !catalog.selected.insert(source.id) {
                                            catalog.selected.remove(&source.id);
                                        }
                                    }
                                }
                            }
                        });
                    }
                    if self.session.project.assets.is_empty() {
                        ui.label(RichText::new("No sources in this project.").small());
                    }
                });
            });
        if catalog
            .focus
            .lost(ui.ctx(), ui.is_enabled(), catalog.drag.is_some())
            || (catalog.drag.is_none() && ui.input(|i| i.key_pressed(egui::Key::Escape)))
        {
            catalog.selected.clear();
        }
    }

    pub(super) fn clip_catalog_drag_active(&self) -> bool {
        self.chord_drag_active()
            || self
                .sources_catalog
                .drag
                .as_ref()
                .is_some_and(|drag| drag.active)
    }

    pub(super) fn update_source_drag(&mut self, ui: &Ui) {
        let project = &self.session.project;
        let catalog = &mut self.sources_catalog;
        if catalog.project != Some(project.project_id) {
            catalog.clear();
            catalog.project = Some(project.project_id);
        }
        if drag::cancelled(ui) || !self.edit_environment_available() {
            self.sources_catalog.drag = None;
            return;
        }
        if let Some(drag) = &mut self.sources_catalog.drag {
            if drag.revision != self.change_revision || self.view_mode != ViewMode::Timeline {
                self.sources_catalog.drag = None;
            } else if !drag.active && drag::crossed_threshold(ui, drag.origin) {
                drag.active = true;
                if !self.sources_catalog.selected.contains(&drag.source) {
                    self.sources_catalog.selected.clear();
                    self.sources_catalog.selected.insert(drag.source);
                }
            }
        }
    }

    pub(super) fn finish_source_drag(&mut self, ui: &Ui, viewport: Rect) {
        let Some(mut drag) = self.sources_catalog.drag.take() else {
            return;
        };
        let released = ui.input(|i| i.pointer.button_released(egui::PointerButton::Primary));
        let held = ui.input(|i| i.pointer.primary_down());
        if !self.sources_visible()
            || drag::cancelled(ui)
            || !self.edit_environment_available()
            || self.sources_catalog.project != Some(self.session.project.project_id)
            || drag.revision != self.change_revision
        {
            return;
        }
        if !drag.active {
            if held && !released {
                self.sources_catalog.drag = Some(drag);
            }
            return;
        }
        let assets: Vec<_> = self
            .session
            .project
            .assets
            .iter()
            .filter(|asset| self.sources_catalog.selected.contains(&asset.id))
            .collect();
        if let Some((track, start)) = self.source_drop_target(ui, viewport, &assets) {
            if drag
                .candidate
                .as_ref()
                .is_none_or(|p| p.target != track || p.start != start)
            {
                drag.candidate = self.source_placement(track, start, &assets);
            }
        } else {
            drag.candidate = None;
        }
        if let Some(placement) = &drag.candidate {
            if self.drag_feedback.active() {
                self.paint_placement_preview(
                    ui,
                    viewport,
                    &placement.previews,
                    Some(&placement.project),
                    Some(placement.incoming.len()),
                );
            }
            ui.ctx().set_cursor_icon(CursorIcon::Copy);
        } else {
            ui.ctx().set_cursor_icon(CursorIcon::NotAllowed);
        }
        if released {
            if let Some(mut placement) = drag.candidate {
                placement.project.transport = self.session.project.transport.clone();
                self.publish_catalog_clips(placement.project, placement.track, placement.incoming);
            }
        } else if held {
            self.sources_catalog.drag = Some(drag);
            ui.ctx().request_repaint();
        }
    }

    fn source_drop_target(
        &self,
        ui: &Ui,
        viewport: Rect,
        assets: &[&Asset],
    ) -> Option<(Option<Id>, u64)> {
        let pointer = ui.input(|i| i.pointer.latest_pos())?;
        let source = assets.first()?;
        let target =
            self.timeline_drop_target(pointer, viewport, musical_time::snap_bypassed(ui))?;
        let project = &self.session.project;
        let kind = if let Some(id) = target.track {
            project.tracks.iter().find(|track| track.id == id)?.kind
        } else if !viewport.contains(pointer) {
            return None;
        } else if source.is_audio() {
            daw_core::TrackKind::Audio
        } else {
            daw_core::TrackKind::Midi
        };
        if assets.iter().any(|asset| !kind.accepts_asset(asset)) {
            return None;
        }
        let duration = assets.iter().try_fold(0_u64, |sum, asset| {
            sum.checked_add(asset.decoded_frame_count)
        })?;
        let raw = target.raw_start;
        let length = if source.is_audio() {
            duration
        } else {
            project
                .musical_clock()
                .ok()?
                .frame_for_reference(raw, duration, project.tempo_bpm)
                .ok()?
                .checked_sub(raw)?
        };
        let start = placement_start(
            project,
            i128::from(raw),
            length,
            target.track,
            None,
            target.snap_zoom,
        );
        Some((target.track, start))
    }

    fn source_placement(
        &self,
        target: Option<Id>,
        start: u64,
        assets: &[&Asset],
    ) -> Option<SourcePlacement> {
        let current = &self.session.project;
        let clock = current.musical_clock().ok()?;
        let mut position = start;
        let mut new_project;
        let (destination, track) = if let Some(track) = target {
            (current, track)
        } else {
            new_project = current.clone();
            let track = if assets.first()?.is_audio() {
                new_project.add_track().ok()?
            } else {
                new_project.add_midi_track().ok()?
            };
            (&new_project, track)
        };
        let mut placements = Vec::with_capacity(assets.len());
        for asset in assets {
            let end = if asset.is_audio() {
                position.checked_add(asset.decoded_frame_count)?
            } else {
                clock
                    .frame_for_reference(position, asset.decoded_frame_count, current.tempo_bpm)
                    .ok()?
            };
            let clip = Clip {
                channels: Default::default(),
                fades: Default::default(),
                reversed: false,
                muted: false,
                stretch: None,
                id: Id::new_v4(),
                asset_id: asset.id,
                name: asset.name.clone(),
                color: None,
                start_frame: position,
                source_offset_frame: 0,
                length_frames: end.checked_sub(position)?,
                repeat: None,
                gain_db: 0.0,
                transpose: 0,
            };
            placements.push(ClipPlacement {
                track_id: track,
                clip,
            });
            position = end;
        }
        let incoming: Vec<_> = placements
            .iter()
            .map(|placement| placement.clip.id)
            .collect();
        let project = destination.placed_clips(&placements).ok()?;
        let track_index = project
            .tracks
            .iter()
            .position(|candidate| candidate.id == track)?;
        let mut previews: Vec<_> = placements
            .into_iter()
            .map(|placement| ClipPreview {
                track,
                track_index,
                clip: placement.clip,
                valid: true,
                removed: false,
            })
            .collect();
        previews.extend(self.placement_neighbors(&project, &incoming.iter().copied().collect()));
        Some(SourcePlacement {
            target,
            track,
            start,
            project,
            incoming,
            previews,
        })
    }
}
