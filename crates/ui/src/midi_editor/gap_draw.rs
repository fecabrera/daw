use super::*;
use std::ops::Range;

pub(super) struct GapDraw {
    track: Id,
    origin: Pos2,
    anchor: u64,
    gap: Range<u64>,
    clock: SourceClock,
    step: u32,
    note: MidiNote,
    preview: Range<u64>,
}

impl DawUi {
    pub(super) fn update_gap_note_draw(
        &mut self,
        ui: &egui::Ui,
        track: &daw_core::Track,
        grid: Rect,
        viewport: Rect,
        row_height: f32,
    ) {
        if self.midi_editor.gap_draw.as_ref().is_some_and(|draw| {
            draw.track != track.id
                || !self.edit_shortcuts_allowed(ui.ctx(), false)
                || !ui.input(|i| i.pointer.primary_down() || i.pointer.primary_released())
        }) {
            self.midi_editor.gap_draw = None;
        }
        let timeline = self.musical_timeline();
        if !self.midi_editor.dragging()
            && ui.is_enabled()
            && self.edit_shortcuts_available(ui.ctx())
            && !ui.input(|i| i.key_pressed(egui::Key::Escape))
            && !egui::Popup::is_any_open(ui.ctx())
            && let Some((origin, modifiers)) = primary_press(ui)
            && (modifiers.command || self.midi_editor.draw_mode)
            && viewport.contains(origin)
        {
            let frame = timeline.frame_at_pixel(f64::from(origin.x - grid.left()));
            let frame = frame.clamp(0, i128::from(u64::MAX)) as u64;
            if let Some(draw) =
                self.start_gap_note(track, grid, row_height, origin, frame, modifiers.shift)
            {
                self.audition_editor_note(draw.note.pitch);
                if self.midi_editor.audition_enabled {
                    self.chords.audition.allow_note_commit = true;
                }
                self.midi_editor.gap_draw = Some(draw);
            }
        }
        let Some(draw) = &mut self.midi_editor.gap_draw else {
            return;
        };
        let position = ui.input(|i| {
            i.events
                .iter()
                .find_map(|event| match event {
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed: false,
                        ..
                    } => Some(*pos),
                    _ => None,
                })
                .or_else(|| i.pointer.latest_pos())
        });
        if let Some(pointer) = position {
            let click = (pointer.x - draw.origin.x).abs() < 0.001;
            let target = timeline.snap_bounded(
                timeline.frame_at_pixel(f64::from(pointer.x - grid.left())),
                draw.gap.start..=draw.gap.end,
                std::iter::empty(),
                musical_time::snap_bypassed(ui),
            );
            let start = if click {
                draw.anchor
            } else {
                draw.anchor.min(target)
            };
            draw.clock.start = start;
            let requested = if click {
                draw.step
            } else {
                draw.clock.tick(draw.anchor.max(target)).round().max(1.0) as u32
            };
            let mut ticks = requested.min(draw.clock.tick(draw.gap.end).ceil() as u32);
            if draw.clock.frame(f64::from(ticks)) > i128::from(draw.gap.end) {
                ticks -= 1;
            }
            let end = draw.clock.frame(f64::from(ticks)) as u64;
            if ticks > 0 && end > start {
                draw.preview = start..end;
                draw.note.length_ticks = ticks;
            }
        }
        let y = grid.top() + f32::from(127 - draw.note.pitch) * row_height;
        let rect = Rect::from_min_max(
            Pos2::new(
                grid.left() + timeline.pixel_at_frame(draw.preview.start) as f32,
                y,
            ),
            Pos2::new(
                grid.left() + timeline.pixel_at_frame(draw.preview.end) as f32,
                y + row_height,
            ),
        );
        let color =
            clip_paint::header_colors(ui.ctx(), theme::clip_colors(track.color, None), false, true)
                .header;
        ui.painter_at(viewport).rect_filled(
            rect.shrink2(Vec2::new(1.0_f32.min(rect.width() * 0.25), 1.0)),
            2.0,
            color,
        );
        ui.ctx().request_repaint();
    }

    fn start_gap_note(
        &self,
        track: &daw_core::Track,
        grid: Rect,
        row_height: f32,
        origin: Pos2,
        frame: u64,
        bypass: bool,
    ) -> Option<GapDraw> {
        let mut gap = 0..u64::MAX;
        for clip in &track.clips {
            if clip.end() <= frame {
                gap.start = gap.start.max(clip.end());
            } else if clip.start_frame > frame {
                gap.end = gap.end.min(clip.start_frame);
            } else {
                return None;
            }
        }
        let project = &self.session.project;
        let musical = project.musical_clock().ok()?;
        let last_start = u64::try_from(musical.frame_for_signed_reference(
            gap.end,
            -i128::from(project.midi_frame(1).max(1)),
            project.tempo_bpm,
        ))
        .ok()?
        .min(gap.end.checked_sub(1)?);
        if last_start < gap.start {
            return None;
        }
        let timeline = self.musical_timeline();
        let anchor = timeline.snap_bounded(
            i128::from(frame),
            gap.start..=last_start,
            std::iter::empty(),
            bypass,
        );
        let mut clock = SourceClock {
            clock: std::sync::Arc::new(musical),
            start: anchor,
            origin: 0,
            frames_per_tick: f64::from(project.sample_rate_hz) * 60.0
                / f64::from(project.tempo_bpm)
                / f64::from(MIDI_TICKS_PER_BEAT),
            bpm: project.tempo_bpm,
        };
        let mut end = clock.frame(1.0) as u64;
        if end > gap.end {
            // The independent clock conversions can round differently at a gap boundary.
            clock.start = anchor.checked_sub(1)?.max(gap.start);
            end = clock.frame(1.0) as u64;
        }
        let anchor = clock.start;
        if end <= anchor || end > gap.end {
            return None;
        }
        let pitch =
            (127 - ((origin.y - grid.top()) / row_height).floor() as i16).clamp(0, 127) as u8;
        let step = self.editor_step_for_stretch(1.0);
        Some(GapDraw {
            track: track.id,
            origin,
            anchor,
            gap,
            clock,
            step,
            note: MidiNote {
                id: Id::new_v4(),
                pitch: track.midi_options.snap_pitch(pitch, 0..=127, bypass),
                start_tick: 0,
                length_ticks: 1,
                velocity: self.midi_editor.draw_velocity,
            },
            preview: anchor..end,
        })
    }

    pub(super) fn paint_gap_note_clip(
        &self,
        ui: &egui::Ui,
        track: &daw_core::Track,
        headers: Rect,
        outline: Rect,
    ) {
        let Some(draw) = &self.midi_editor.gap_draw else {
            return;
        };
        let timeline = self.musical_timeline();
        let left = headers.left() + timeline.pixel_at_frame(draw.preview.start) as f32;
        let right = headers.left() + timeline.pixel_at_frame(draw.preview.end) as f32;
        let header = Rect::from_min_max(
            Pos2::new(left, headers.top()),
            Pos2::new(right, headers.bottom()),
        );
        clip_paint::paint_header(
            &ui.painter_at(headers),
            header,
            "MIDI pattern",
            theme::clip_colors(track.color, None),
            false,
            true,
        );
        ui.painter_at(outline).rect_stroke(
            Rect::from_min_max(header.min, Pos2::new(right, outline.bottom())),
            0.0,
            Stroke::new(1.0, theme::accent(ui.ctx())),
            StrokeKind::Inside,
        );
    }

    pub(super) fn commit_gap_note_draw(&mut self, track: Id) {
        let Some(draw) = self
            .midi_editor
            .gap_draw
            .take()
            .filter(|draw| draw.track == track)
        else {
            return;
        };
        self.ensure_history();
        let note = draw.note.id;
        let pattern = MidiPattern {
            length_ticks: draw.note.length_ticks,
            notes: vec![draw.note],
        };
        match self
            .session
            .project
            .insert_midi_pattern(track, draw.preview.start, pattern)
        {
            Ok(clip) => {
                self.editor_select_clip(clip, track);
                self.retain_content_view();
                self.midi_editor.select_note(clip, note);
                self.changed();
            }
            Err(error) => self.fail(error),
        }
    }
}
