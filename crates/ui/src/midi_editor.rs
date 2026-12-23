use super::*;
use daw_core::{MIDI_TICKS_PER_BEAT, MidiNote, MidiPattern, TrackKind};
use egui::Color32;

mod gap_draw;
mod note_actions;
mod velocity_lane;
use velocity_lane::{VelocityCell, VelocityStroke};

use crate::track_overview::LABEL_WIDTH as KEY_WIDTH;
struct NoteCanvas {
    rect: Rect,
    viewport: Rect,
}

#[derive(Clone, Copy)]
struct PianoScroll {
    row_height: f32,
    center_row: f32,
    offset: f32,
    reveal_until: f64,
    horizontal_offset: f64,
    horizontal_reveal_until: f64,
    horizontal_visible: bool,
}

const NOTE_HEIGHT: f32 = 18.0;
pub(super) const LOWER_MIN_HEIGHT: f32 = RULER_HEIGHT + toolbars::HEIGHT + 22.0 + 2.0 * NOTE_HEIGHT;
#[cfg(test)]
pub(super) const MIN_HEIGHT: f32 = 2.0 * RULER_HEIGHT + ROW_HEIGHT + toolbars::HEIGHT + NOTE_HEIGHT;
pub(super) use crate::panels::UNIT_STRIP_WIDTH;
#[derive(Clone, Copy)]
enum NoteDragMode {
    Move,
    Start,
    End,
}

#[derive(Clone)]
struct SourceClock {
    clock: std::sync::Arc<daw_core::MusicalClock>,
    start: u64,
    origin: i128,
    frames_per_tick: f64,
    bpm: f32,
}
impl SourceClock {
    fn frame(&self, tick: f64) -> i128 {
        self.clock.frame_for_signed_reference(
            self.start,
            self.origin + (tick * self.frames_per_tick).round() as i128,
            self.bpm,
        )
    }
    fn tick(&self, frame: u64) -> f64 {
        (self.clock.interval_quarters(self.start, frame)
            * 60.0
            * f64::from(self.clock.sample_rate_hz())
            / f64::from(self.bpm)
            - self.origin as f64)
            / self.frames_per_tick
    }
}

struct DraggedNote {
    original: MidiNote,
    copy_id: Id,
}
struct NoteDragPattern {
    clip: Id,
    original: MidiPattern,
    preview: MidiPattern,
    notes: Vec<DraggedNote>,
    beat_width: f32,
    clock: Option<SourceClock>,
}
struct NoteDrag {
    anchor: (Id, Id),
    patterns: Vec<NoteDragPattern>,
    mode: NoteDragMode,
    origin: Pos2,
    anchor_frame: i128,
    audition_pitch: Option<u8>,
    previous_selection: HashSet<(Id, Id)>,
    previous_note: Option<Id>,
}
#[derive(Clone, Copy, PartialEq, Eq)]
struct LivePitchPreview {
    track: Id,
    clip: Id,
    note: Id,
    original: u8,
    pitch: u8,
}
struct NoteDraw {
    clip: Id,
    origin: Pos2,
    start_tick: u32,
    pitch: u8,
    velocity: u8,
    note: Id,
    pattern: MidiPattern,
    original: MidiPattern,
    grid_left: f32,
    beat_width: f32,
    clock: Option<SourceClock>,
    step: u32,
    min_tick: u32,
    max_tick: u32,
}
struct NoteSelection {
    origin: Pos2,
    previous: HashSet<(Id, Id)>,
    previous_note: Option<Id>,
    toggle: bool,
}
pub(super) struct MidiEditor {
    pub(super) content: crate::editor_viewport::EditorViewport,
    saved_content: [crate::editor_viewport::EditorViewport; 3],
    content_kind: Option<usize>,
    piano_scroll: Option<PianoScroll>,
    pub(super) pitch_zoom: f32,
    pub(super) waveform_zoom: f32,
    pub(super) draw_mode: bool,
    #[cfg(test)]
    pub(super) pitch_zoom_bounds: Rect,
    pub(super) content_active: bool,
    /// Clip strips and audio content own clip deletion; note/step content does not.
    pub(super) delete_clips: bool,
    #[cfg(test)]
    pub(crate) panel_bounds: Rect,
    #[cfg(test)]
    pub(crate) name_bounds: Rect,
    #[cfg(test)]
    pub(crate) scale_snap_bounds: Rect,
    #[cfg(test)]
    pub(crate) scale_root_bounds: Rect,
    #[cfg(test)]
    pub(crate) scale_mode_bounds: Rect,
    #[cfg(test)]
    pub(crate) velocity_bounds: Rect,
    #[cfg(test)]
    pub(crate) velocity_cells: HashMap<(Id, Id), Rect>,
    #[cfg(test)]
    pub(crate) velocity_lane_bounds: Rect,
    #[cfg(test)]
    pub(crate) mix_bounds: [Rect; 2],
    #[cfg(test)]
    pub(crate) track_header_bounds: Rect,
    #[cfg(test)]
    pub(crate) track_mix_bounds: [Rect; 2],
    #[cfg(test)]
    pub(crate) layer_bounds: HashMap<Id, crate::instrument_panel::LayerUiBounds>,
    #[cfg(test)]
    pub(crate) add_layer_bounds: Rect,
    #[cfg(test)]
    pub(crate) instrument_header_bounds: Rect,
    velocity_stroke: Option<VelocityStroke>,
    selected_note: Option<Id>,
    selected_notes: HashSet<(Id, Id)>,
    selection: Option<NoteSelection>,
    note_clipboard: Option<note_actions::NoteClipboard>,
    #[cfg(test)]
    pub(crate) note_actions_bounds: Rect,
    pub(super) note_regions: Vec<((Id, Id), Rect)>,
    drag: Option<NoteDrag>,
    live_pitches: Vec<LivePitchPreview>,
    pending_pitches: Vec<LivePitchPreview>,
    draw: Option<NoteDraw>,
    gap_draw: Option<gap_draw::GapDraw>,
    pub(super) draw_velocity: u8,
    pub(super) audition_enabled: bool,
    #[cfg(test)]
    pub(super) audition_bounds: Rect,
    pub(super) zoom: f32,
    pub(super) scroll: f64,
    pub(super) source_origin: f64,
    pub(super) active_clip: Option<Id>,
    pub(super) active_track: Option<Id>,
    #[cfg(test)]
    pub(crate) track_bounds: Rect,
    #[cfg(test)]
    pub(crate) clip_bounds: HashMap<Id, Rect>,
    #[cfg(test)]
    pub(crate) track_note_bounds: HashMap<(Id, Id), Vec<Rect>>,
    #[cfg(test)]
    pub(crate) grid_bounds: Rect,
    #[cfg(test)]
    pub(crate) ruler_bounds: Rect,
    #[cfg(test)]
    pub(crate) zoom_bounds: Rect,
    #[cfg(test)]
    pub(crate) pattern_bounds: Rect,
    #[cfg(test)]
    pub(crate) pattern_header_bounds: HashMap<Id, Rect>,
    #[cfg(test)]
    pub(crate) note_bounds: HashMap<Id, Rect>,
    #[cfg(test)]
    pub(crate) oscillator_bounds: Vec<Rect>,
    #[cfg(test)]
    pub(crate) oscillator_strip_bounds: Vec<Rect>,
    #[cfg(test)]
    pub(crate) oscillator_controls: Vec<[Rect; 6]>,
    #[cfg(test)]
    pub(crate) oscillator_output_cents_bounds: Rect,
    #[cfg(test)]
    pub(crate) oscillator_glide_bounds: Rect,
    #[cfg(test)]
    pub(crate) oscillator_glide_strip_bounds: Rect,
    #[cfg(test)]
    pub(crate) oscillator_power_bounds: Vec<Rect>,
    #[cfg(test)]
    pub(crate) add_oscillator_bounds: Rect,
    #[cfg(test)]
    pub(crate) add_oscillator_strip_bounds: Rect,
    #[cfg(test)]
    pub(crate) oscillator_panel_bounds: Rect,
    #[cfg(test)]
    pub(crate) oscillator_level_bounds: Rect,
    #[cfg(test)]
    pub(crate) oscillator_pitch_bounds: Rect,
    #[cfg(test)]
    pub(crate) oscillator_output_bounds: Rect,
    #[cfg(test)]
    pub(crate) envelope_panel_bounds: Rect,
    #[cfg(test)]
    pub(crate) envelope_stage_bounds: [Rect; 4],
}

impl MidiEditor {
    pub(super) fn use_content(&mut self, kind: TrackKind) {
        let index = match kind {
            TrackKind::Audio => 0,
            TrackKind::Midi => 1,
            TrackKind::Beat => 2,
            TrackKind::Group | TrackKind::Return => return,
        };
        match self.content_kind.replace(index) {
            Some(previous) if previous != index => {
                let next = std::mem::take(&mut self.saved_content[index]);
                self.saved_content[previous] = std::mem::replace(&mut self.content, next);
            }
            None if !self.saved_content[index].fitted => {
                self.content = std::mem::take(&mut self.saved_content[index]);
            }
            _ => {}
        }
    }

    pub(super) fn reset_draw_velocity(&mut self) {
        self.draw_velocity = daw_core::DEFAULT_DRAW_VELOCITY;
    }

    pub(super) fn reset_editor_viewports(&mut self) {
        self.content = Default::default();
        self.saved_content = Default::default();
        self.content_kind = None;
        self.pitch_zoom = 0.5;
        self.piano_scroll = None;
        self.waveform_zoom = 1.0;
    }

    pub(super) fn saved_viewports(&self) -> daw_core::EditorViewports {
        let save = |index, vertical_zoom, vertical_scroll| {
            let content = if self.content_kind == Some(index) {
                &self.content
            } else {
                &self.saved_content[index]
            };
            (!content.fitted || content.clip.is_some()).then_some(daw_core::EditorViewport {
                zoom: content.zoom,
                scroll: content.scroll,
                vertical_zoom,
                vertical_scroll,
            })
        };
        let beat = if self.content_kind == Some(2) {
            &self.content
        } else {
            &self.saved_content[2]
        };
        daw_core::EditorViewports {
            audio: save(0, self.waveform_zoom, None),
            midi: save(
                1,
                self.pitch_zoom,
                self.piano_scroll.map(|scroll| scroll.offset),
            ),
            beat: save(2, 1.0, Some(beat.vertical_scroll)),
        }
    }

    pub(super) fn restore_viewports(&mut self, saved: daw_core::EditorViewports) {
        self.reset_editor_viewports();
        for (index, saved) in [saved.audio, saved.midi, saved.beat]
            .into_iter()
            .enumerate()
        {
            if let Some(saved) = saved.filter(|view| view.valid()) {
                let content = &mut self.saved_content[index];
                content.zoom = saved.zoom;
                content.scroll = saved.scroll;
                content.fitted = false;
                content.vertical_scroll = saved.vertical_scroll.unwrap_or(0.0);
            }
        }
        if let Some(audio) = saved.audio.filter(|view| view.valid()) {
            self.waveform_zoom = audio.vertical_zoom.clamp(1.0, 8.0);
        }
        if let Some(midi) = saved.midi.filter(|view| view.valid()) {
            self.pitch_zoom = midi.vertical_zoom.clamp(0.5, 2.0);
            self.piano_scroll = midi.vertical_scroll.map(|offset| PianoScroll {
                row_height: NOTE_HEIGHT * self.pitch_zoom,
                center_row: 0.0,
                offset,
                reveal_until: 0.0,
                horizontal_offset: midi.scroll,
                horizontal_reveal_until: 0.0,
                horizontal_visible: false,
            });
        }
    }

    #[cfg(test)]
    pub(super) fn piano_scroll_offset(&self) -> f32 {
        self.piano_scroll.unwrap().offset
    }
}

impl Default for MidiEditor {
    fn default() -> Self {
        Self {
            content: Default::default(),
            saved_content: Default::default(),
            content_kind: None,
            piano_scroll: None,
            pitch_zoom: 0.5,
            waveform_zoom: 1.0,
            draw_mode: false,
            #[cfg(test)]
            pitch_zoom_bounds: Rect::NOTHING,
            content_active: false,
            delete_clips: true,
            #[cfg(test)]
            panel_bounds: Rect::NOTHING,
            #[cfg(test)]
            name_bounds: Rect::NOTHING,
            #[cfg(test)]
            scale_snap_bounds: Rect::NOTHING,
            #[cfg(test)]
            scale_root_bounds: Rect::NOTHING,
            #[cfg(test)]
            scale_mode_bounds: Rect::NOTHING,
            #[cfg(test)]
            velocity_bounds: Rect::NOTHING,
            #[cfg(test)]
            velocity_cells: HashMap::new(),
            #[cfg(test)]
            velocity_lane_bounds: Rect::NOTHING,
            #[cfg(test)]
            mix_bounds: [Rect::NOTHING; 2],
            #[cfg(test)]
            track_header_bounds: Rect::NOTHING,
            #[cfg(test)]
            track_mix_bounds: [Rect::NOTHING; 2],
            #[cfg(test)]
            layer_bounds: HashMap::new(),
            #[cfg(test)]
            add_layer_bounds: Rect::NOTHING,
            #[cfg(test)]
            instrument_header_bounds: Rect::NOTHING,
            velocity_stroke: None,
            selected_note: None,
            selected_notes: HashSet::new(),
            selection: None,
            note_clipboard: None,
            #[cfg(test)]
            note_actions_bounds: Rect::NOTHING,
            note_regions: Vec::new(),
            drag: None,
            live_pitches: Vec::new(),
            pending_pitches: Vec::new(),
            draw: None,
            gap_draw: None,
            draw_velocity: daw_core::DEFAULT_DRAW_VELOCITY,
            audition_enabled: daw_core::DEFAULT_EDITOR_AUDITION,
            #[cfg(test)]
            audition_bounds: Rect::NOTHING,
            zoom: 240.0,
            scroll: 0.0,
            source_origin: 0.0,
            active_clip: None,
            active_track: None,
            #[cfg(test)]
            track_bounds: Rect::NOTHING,
            #[cfg(test)]
            clip_bounds: HashMap::new(),
            #[cfg(test)]
            track_note_bounds: HashMap::new(),
            #[cfg(test)]
            grid_bounds: Rect::NOTHING,
            #[cfg(test)]
            ruler_bounds: Rect::NOTHING,
            #[cfg(test)]
            zoom_bounds: Rect::NOTHING,
            #[cfg(test)]
            pattern_bounds: Rect::NOTHING,
            #[cfg(test)]
            pattern_header_bounds: HashMap::new(),
            #[cfg(test)]
            note_bounds: HashMap::new(),
            #[cfg(test)]
            oscillator_bounds: Vec::new(),
            #[cfg(test)]
            oscillator_strip_bounds: Vec::new(),
            #[cfg(test)]
            oscillator_controls: Vec::new(),
            #[cfg(test)]
            oscillator_output_cents_bounds: Rect::NOTHING,
            #[cfg(test)]
            oscillator_glide_bounds: Rect::NOTHING,
            #[cfg(test)]
            oscillator_glide_strip_bounds: Rect::NOTHING,
            #[cfg(test)]
            oscillator_power_bounds: Vec::new(),
            #[cfg(test)]
            add_oscillator_bounds: Rect::NOTHING,
            #[cfg(test)]
            add_oscillator_strip_bounds: Rect::NOTHING,
            #[cfg(test)]
            oscillator_panel_bounds: Rect::NOTHING,
            #[cfg(test)]
            oscillator_level_bounds: Rect::NOTHING,
            #[cfg(test)]
            oscillator_pitch_bounds: Rect::NOTHING,
            #[cfg(test)]
            oscillator_output_bounds: Rect::NOTHING,
            #[cfg(test)]
            envelope_panel_bounds: Rect::NOTHING,
            #[cfg(test)]
            envelope_stage_bounds: [Rect::NOTHING; 4],
        }
    }
}
impl MidiEditor {
    #[cfg(test)]
    pub(super) fn live_pitch_preview(&self) -> Vec<(Id, Id, u8)> {
        self.live_pitches
            .iter()
            .map(|p| (p.clip, p.note, p.pitch))
            .collect()
    }
    pub(super) fn editing_note(&self) -> bool {
        self.draw.is_some() || self.gap_draw.is_some() || self.drag.is_some()
    }
    pub fn dragging(&self) -> bool {
        self.editing_note() || self.selection.is_some() || self.velocity_stroke.is_some()
    }
    pub fn cancel(&mut self) {
        self.velocity_stroke = None;
        self.drag = None;
        self.draw = None;
        self.gap_draw = None;
        self.selection = None;
        self.clear_note_selection();
    }
    pub(crate) fn selected_notes(&self) -> &HashSet<(Id, Id)> {
        &self.selected_notes
    }
    #[cfg(test)]
    pub(crate) fn selecting(&self) -> bool {
        self.selection.is_some()
    }
    pub(super) fn clear_note_selection(&mut self) {
        self.selected_note = None;
        self.selected_notes.clear();
    }
    fn select_note(&mut self, clip: Id, note: Id) {
        self.selected_note = Some(note);
        self.selected_notes = HashSet::from([(clip, note)]);
    }
}

pub(super) fn primary_press(ui: &egui::Ui) -> Option<(Pos2, egui::Modifiers)> {
    ui.input(|i| {
        i.events.iter().find_map(|event| match event {
            egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers,
            } => Some((*pos, *modifiers)),
            _ => None,
        })
    })
}

fn note_rect(grid: Rect, note: &MidiNote, beat_width: f32, row_height: f32) -> Rect {
    let scale = beat_width / MIDI_TICKS_PER_BEAT as f32;
    Rect::from_min_size(
        Pos2::new(
            grid.left() + note.start_tick as f32 * scale,
            grid.top() + f32::from(127 - note.pitch) * row_height,
        ),
        Vec2::new(
            (note.length_ticks as f32 * scale).max(2.0),
            row_height - 1.0,
        ),
    )
}
use daw_unit_core::note_name;
fn black_key(pitch: u8) -> bool {
    matches!(pitch % 12, 1 | 3 | 6 | 8 | 10)
}

impl DawUi {
    pub(super) fn add_midi_pattern(&mut self, track: Id, start: u64, ctx: &egui::Context) {
        if !self.view_mode.has_clip_lanes() || !self.clip_actions_available(ctx) {
            return;
        }
        let result = if self.session.project.beat(track).is_some() {
            self.session.project.add_beat_pattern(track, start)
        } else {
            self.session.project.add_midi_pattern(track, start)
        };
        match result {
            Ok(id) => {
                self.select_clip(id, track, false);
                self.changed();
            }
            Err(error) => self.fail(error),
        }
    }
    pub(super) fn create_midi_pattern_in_empty_lane(
        &mut self,
        ui: &egui::Ui,
        track: &daw_core::Track,
        lane: Rect,
    ) {
        if !matches!(track.kind, TrackKind::Midi | TrackKind::Beat)
            || !ui.is_enabled()
            || !self.clip_actions_available(ui.ctx())
            || !ui.rect_contains_pointer(lane)
            || !ui.input(|i| {
                i.pointer
                    .button_double_clicked(egui::PointerButton::Primary)
            })
        {
            return;
        }
        let Some(pointer) = ui.input(|i| i.pointer.interact_pos()) else {
            return;
        };
        if track.clips.iter().any(|clip| {
            let block = if self.view_mode.has_track_overview() {
                self.track_overview_clip_rect(lane, clip)
            } else {
                self.clip_block(lane, clip, clip.start_frame)
            };
            block.contains(pointer)
        }) {
            return;
        }
        let start = self.selection_frame(
            i128::from(self.ruler_frame(lane, pointer)),
            0..=u64::MAX,
            musical_time::snap_bypassed(ui),
        );
        self.add_midi_pattern(track.id, start, ui.ctx());
    }
    pub(super) fn open_clip_editor(&mut self, clip: Id, track: Id, ctx: &egui::Context) {
        self.set_view_mode(ViewMode::Timeline, ctx);
        if self.view_mode != ViewMode::Timeline {
            return;
        }
        if !self.timeline_editor_visible() {
            self.set_timeline_editor_visible(true);
        }
        self.select_clip(clip, track, false);
        self.request_timeline_editor_focus();
        if let Some(kind) = self.editor_track().map(|track| track.kind) {
            self.midi_editor.use_content(kind);
        }
        ctx.request_repaint();
    }

    #[cfg(test)]
    pub(super) fn open_overview_fixture(&mut self, clip: Id, track: Id, ctx: &egui::Context) {
        self.select_clip(clip, track, false);
        self.midi_editor.delete_clips = true;
        if !self.view_mode.has_track_overview() {
            self.set_view_mode(ViewMode::Edit, ctx);
        }
    }
    #[cfg(test)]
    pub(super) fn edit_view(&mut self, ui: &mut egui::Ui) {
        let bounds = ui.available_rect_before_wrap();
        self.midi_editor_panel(ui, bounds, true);
        let canvas = Rect::from_min_max(bounds.min + Vec2::new(TRACK_WIDTH, 0.0), bounds.max);
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .id_salt("editor-canvas")
                .max_rect(canvas)
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        child.set_clip_rect(canvas.intersect(ui.clip_rect()));
        if let Some(beat_bounds) = self.edit_canvas(&mut child, bounds) {
            Self::paint_beat_editor_dividers(ui, bounds, canvas.left(), beat_bounds);
        }
        ui.advance_cursor_after_rect(bounds);
    }

    pub(super) fn paint_beat_editor_dividers(
        ui: &egui::Ui,
        bounds: Rect,
        canvas_left: f32,
        beat: Rect,
    ) {
        // Paint after beat rows so selected backgrounds cannot cover either divider.
        let border = Stroke::new(1.0, theme::palette(ui.ctx()).border);
        ui.painter()
            .hline(bounds.left()..=canvas_left, beat.top() - 0.5, border);
        ui.painter()
            .vline(canvas_left - 0.5, beat.y_range(), border);
    }

    pub(super) fn update_editor_note_gestures(&mut self, ui: &egui::Ui) {
        if !ui.is_enabled()
            || !ui.input(|i| i.focused)
            || ui.input(|i| i.key_pressed(egui::Key::Escape))
        {
            if let Some(selection) = self.midi_editor.selection.take() {
                self.midi_editor.selected_notes = selection.previous;
                self.midi_editor.selected_note = selection.previous_note;
            }
            if let Some(drag) = self.midi_editor.drag.take() {
                self.midi_editor.selected_notes = drag.previous_selection;
                self.midi_editor.selected_note = drag.previous_note;
            }
            if self.midi_editor.draw.take().is_some() {
                self.midi_editor.clear_note_selection();
            }
            self.midi_editor.gap_draw = None;
        }
        self.midi_editor.content_active = true;
        self.update_midi_notes(ui);
        self.midi_editor.content_active = false;
    }

    #[cfg(test)]
    fn edit_canvas(&mut self, ui: &mut egui::Ui, editor_bounds: Rect) -> Option<Rect> {
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        self.update_editor_note_gestures(ui);
        let (track, assets) = self.track_overview_content(ui);
        self.prepare_track_overview();
        let viewport = Rect::from_min_max(
            Pos2::new(ui.max_rect().left() + KEY_WIDTH, ui.max_rect().top()),
            Pos2::new(
                ui.max_rect().right(),
                ui.max_rect().top() + RULER_HEIGHT + self.track_row_height(),
            ),
        );
        self.apply_fit_all(viewport.width());
        self.timeline_pinch(ui, viewport);
        self.timeline_swipe(ui, viewport);
        self.track_overview_ruler(ui);
        let track = track?;
        self.track_overview_strip(ui, &track, &assets);
        self.finish_clip_drag(ui);
        self.update_portion(ui);
        self.editor_scrollbar(ui, ui.next_widget_position().y, "editor_overview_scrollbar");
        // Re-resolve after strip gestures and keep the content transform scoped to
        // the lower pane. Menus and overview gestures retain the overview clock.
        let (track, assets) = self.track_overview_content(ui);
        let track = track?;
        self.lower_editor(ui, editor_bounds, &track, &assets)
    }

    pub(super) fn lower_editor(
        &mut self,
        ui: &mut egui::Ui,
        editor_bounds: Rect,
        track: &daw_core::Track,
        assets: &[daw_core::Asset],
    ) -> Option<Rect> {
        self.midi_editor.content_active = true;
        if track.kind == TrackKind::Audio {
            self.midi_editor.delete_clips = true;
        } else if ui.input(|input| {
            input.pointer.primary_pressed()
                && input
                    .pointer
                    .press_origin()
                    .is_some_and(|pos| ui.available_rect_before_wrap().contains(pos))
        }) {
            self.midi_editor.delete_clips = false;
        }
        self.editor_content_header(ui, track);
        let beat_bounds = if track.kind == TrackKind::Beat {
            // One lower-pane scroll area owns the left headers and right steps.
            let available = ui.available_rect_before_wrap();
            let bounds = Rect::from_min_max(
                Pos2::new(editor_bounds.left(), available.top()),
                Pos2::new(
                    available.right(),
                    (available.bottom() - SCROLLBAR_HEIGHT).max(available.top()),
                ),
            );
            let mut beat = ui.new_child(
                egui::UiBuilder::new()
                    .id_salt("beat-editor-lanes")
                    .max_rect(bounds)
                    .layout(egui::Layout::top_down(egui::Align::Min)),
            );
            beat.set_clip_rect(bounds.intersect(editor_bounds));
            self.beat_grid(&mut beat, track);
            // Paint to the bottom of the pane, beyond the scroll area's hit bounds.
            let steps =
                Rect::from_min_max(available.min + Vec2::new(KEY_WIDTH, 0.0), available.max);
            panels::ControlPanel::row_left_divider(ui, steps, available);
            self.editor_scrollbar(ui, ui.max_rect().bottom(), "editor_content_scrollbar");
            Some(bounds)
        } else if track.kind == TrackKind::Midi {
            self.piano_roll(ui, track, assets);
            None
        } else {
            self.audio_editor(ui);
            None
        };
        self.midi_editor.content_active = false;
        beat_bounds
    }

    fn piano_keyboard(
        &mut self,
        ui: &egui::Ui,
        canvas: Rect,
        options: daw_core::MidiOptions,
        row_height: f32,
    ) {
        let keyboard = Rect::from_min_size(canvas.min, Vec2::new(KEY_WIDTH, canvas.height()));
        let painter = ui.painter_at(keyboard);
        let palette = theme::palette(ui.ctx());
        // Register the black keys after the white keys so they also sit above them in hit tests.
        for black in [false, true] {
            for pitch in (0..=127u8).filter(|&pitch| black_key(pitch) == black) {
                let row_top = canvas.top() + f32::from(127 - pitch) * row_height;
                let mut key = Rect::from_min_size(
                    Pos2::new(keyboard.left(), row_top),
                    Vec2::new(KEY_WIDTH, row_height),
                );
                if black {
                    key.max.x = keyboard.center().x;
                } else {
                    if pitch < 127 && black_key(pitch + 1) {
                        key.min.y -= row_height / 2.0;
                    }
                    if pitch > 0 && black_key(pitch - 1) {
                        key.max.y += row_height / 2.0;
                    }
                }
                let hit = key.intersect(painter.clip_rect());
                if !hit.is_positive() {
                    continue;
                }
                let in_scale = options.contains_pitch(pitch);
                let fill = match (black, in_scale) {
                    (false, true) => palette.piano_white_key,
                    (false, false) => Color32::from_gray(155),
                    (true, true) => palette.piano_black_key,
                    (true, false) => Color32::from_gray(68),
                };
                let response =
                    ui.interact(hit, ui.id().with(("audition-key", pitch)), Sense::click());
                response.widget_info(|| {
                    egui::WidgetInfo::labeled(
                        egui::WidgetType::Button,
                        ui.is_enabled(),
                        note_name(pitch),
                    )
                });
                if ui.input(|i| i.pointer.primary_pressed())
                    && (response.is_pointer_button_down_on() || response.clicked())
                    && self.edit_shortcuts_available(ui.ctx())
                    && !egui::Popup::is_any_open(ui.ctx())
                {
                    self.audition_editor_note(pitch);
                }
                let fill = if response.is_pointer_button_down_on()
                    && ui.input(|i| i.pointer.primary_down())
                {
                    match (black, in_scale) {
                        (false, true) => palette.piano_white_key_pressed,
                        (true, true) => palette.piano_black_key_pressed,
                        (_, false) => fill.lerp_to_gamma(Color32::from_gray(128), 0.28),
                    }
                } else {
                    fill
                };
                painter.rect_filled(key, 0.0, fill);
                if !black {
                    painter.hline(
                        key.x_range(),
                        key.top() + 0.5,
                        Stroke::new(1.0, Color32::from_gray(104)),
                    );
                }
                if pitch.is_multiple_of(12) {
                    painter.text(
                        Pos2::new(key.right() - 5.0, row_top + row_height / 2.0),
                        egui::Align2::RIGHT_CENTER,
                        note_name(pitch),
                        egui::FontId::proportional(12.0_f32.min(row_height - 1.0)),
                        palette.piano_key_label,
                    );
                }
            }
        }
    }

    fn piano_roll(
        &mut self,
        ui: &mut egui::Ui,
        track: &daw_core::Track,
        assets: &[daw_core::Asset],
    ) {
        if self.portion.is_none()
            && !self.midi_editor.selected_notes.is_empty()
            && (!self.timeline_editor_visible() || !self.midi_editor.delete_clips)
            && ui.is_enabled()
            && self.clip_actions_available(ui.ctx())
            && !ui.input(|input| input.pointer.any_down())
            && clip_delete::take_delete(ui.ctx())
        {
            self.delete_selected_midi_notes();
        }
        let preview = self.editor_clip_preview(ui);
        let track = preview
            .as_ref()
            .and_then(|p| p.tracks.iter().find(|t| t.id == track.id))
            .unwrap_or(track);
        let assets = preview.as_ref().map_or(assets, |p| p.assets.as_slice());
        let headers = self.midi_pattern_headers(ui, track);
        let row_height = NOTE_HEIGHT * self.midi_editor.pitch_zoom;
        let height = 128.0 * row_height;
        let available_height = ui.available_height();
        let grid_height = 9.0 * row_height;
        let scroll = egui::ScrollArea::vertical().id_salt("piano-roll");
        let previous = self.midi_editor.piano_scroll;
        let horizontal_offset = self.view_scroll();
        let now = ui.input(|i| i.time);
        let horizontal_reveal_until = previous.map_or(now, |previous| {
            if previous.horizontal_offset != horizontal_offset {
                now + 1.0
            } else {
                previous.horizontal_reveal_until
            }
        });
        let rail_bounds = Rect::from_min_max(
            Pos2::new(
                ui.max_rect().left() + KEY_WIDTH,
                ui.max_rect().bottom() - SCROLLBAR_HEIGHT,
            ),
            ui.max_rect().max,
        );
        let overflows =
            self.timeline_extent() * f64::from(self.view_zoom()) > f64::from(rail_bounds.width());
        // Keep the overlay's hit area stable through note, velocity, and scrollbar drags.
        let dragging = ui.input(|i| i.pointer.primary_down())
            || self.midi_editor.dragging()
            || self.drag.is_some();
        let horizontal_visible = overflows
            && if dragging {
                previous.is_some_and(|previous| previous.horizontal_visible)
            } else {
                ui.rect_contains_pointer(rail_bounds) || horizontal_reveal_until > now
            };
        let lane_height = if available_height >= 24.0 + 2.0 * row_height {
            (available_height - grid_height).clamp(24.0, 54.0)
        } else {
            0.0
        };
        let viewport_height = (available_height - lane_height).max(0.0);
        let scroll_style = ui.spacing().scroll;
        let mut velocity_cells = Vec::new();
        let offset = match previous {
            Some(previous) if previous.row_height != row_height => {
                previous.center_row * row_height - viewport_height / 2.0
            }
            Some(previous) => previous.offset,
            None => {
                let preferred = (55.0 * row_height + (available_height - viewport_height) / 2.0)
                    .max(68.0 * row_height + 8.0 - viewport_height);
                let active_pattern = track
                    .clips
                    .iter()
                    .find(|clip| Some(clip.id) == self.selected_clip)
                    .or_else(|| track.clips.first())
                    .and_then(|clip| assets.iter().find(|asset| asset.id == clip.asset_id))
                    .and_then(|asset| asset.midi_pattern.as_ref());
                let bounds = active_pattern.and_then(|pattern| {
                    let top = pattern.notes.iter().map(|note| 127 - note.pitch).min()?;
                    let bottom = pattern
                        .notes
                        .iter()
                        .map(|note| 128 - u16::from(note.pitch))
                        .max()?;
                    Some((
                        f32::from(top) * row_height - 8.0,
                        f32::from(bottom) * row_height + 8.0 - viewport_height,
                    ))
                });
                bounds.map_or(preferred, |(top, bottom)| {
                    preferred.clamp(bottom.min(top), top.max(bottom))
                })
            }
        }
        .clamp(0.0, (height - viewport_height).max(0.0));
        let scroll = scroll.vertical_scroll_offset(offset);
        let viewport = Rect::from_min_size(
            ui.next_widget_position(),
            Vec2::new(ui.available_width(), viewport_height),
        )
        .intersect(ui.clip_rect());
        let wheel =
            ui.input(|i| i.smooth_scroll_delta.y != 0.0) && ui.rect_contains_pointer(viewport);
        let mut reveal_until = previous.map_or(now, |previous| previous.reveal_until);
        let reveal = wheel || reveal_until > now;
        // Keep egui's hover and drag behavior for the rail. The normal pane
        // hover state becomes visible only while scrolling or shortly after it.
        let mut piano_scroll_style = scroll_style;
        if !reveal {
            piano_scroll_style.active_handle_opacity = 0.0;
            piano_scroll_style.active_background_opacity = 0.0;
        }
        piano_scroll_style.dormant_handle_opacity = piano_scroll_style.active_handle_opacity;
        piano_scroll_style.dormant_background_opacity =
            piano_scroll_style.active_background_opacity;
        ui.spacing_mut().scroll = piano_scroll_style;
        let scrolled = scroll
            .auto_shrink([false, false])
            .max_height(viewport_height)
            .show(ui, |ui| {
                let (canvas, _) =
                    ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::hover());
                let grid_left = canvas.left() + KEY_WIDTH;
                self.midi_editor.content.left = grid_left;
                #[cfg(test)]
                {
                    self.midi_editor.content.bounds =
                        Rect::from_min_max(Pos2::new(grid_left, canvas.top()), canvas.max)
                            .intersect(ui.clip_rect());
                }
                let note_viewport =
                    Rect::from_min_max(Pos2::new(grid_left, canvas.top()), canvas.max)
                        .intersect(ui.clip_rect());
                self.midi_editor.note_regions.clear();
                #[cfg(test)]
                {
                    self.midi_editor.note_bounds.clear();
                    self.midi_editor.track_note_bounds.clear();
                }
                let p = ui.painter_at(canvas);
                let palette = theme::palette(ui.ctx());
                for pitch in 0..=127u8 {
                    let y = canvas.top() + f32::from(127 - pitch) * row_height;
                    let row = Rect::from_min_max(
                        Pos2::new(grid_left, y),
                        Pos2::new(canvas.right(), y + row_height),
                    );
                    if row.intersects(ui.clip_rect()) {
                        p.rect_filled(
                            row,
                            0.0,
                            if black_key(pitch) || !track.midi_options.contains_pitch(pitch) {
                                palette.background
                            } else {
                                palette.panel
                            },
                        );
                        p.line_segment(
                            [Pos2::new(grid_left, y), Pos2::new(canvas.right(), y)],
                            Stroke::new(1.0, palette.divider),
                        );
                    }
                }
                self.piano_keyboard(ui, canvas, track.midi_options, row_height);
                let grid = Rect::from_min_max(Pos2::new(grid_left, canvas.top()), canvas.max);
                self.paint_grid(&ui.painter_at(note_viewport), grid);
                let note_viewport = if horizontal_visible && lane_height == 0.0 {
                    note_viewport.with_max_y(rail_bounds.top().max(note_viewport.top()))
                } else {
                    note_viewport
                };
                self.update_gap_note_draw(ui, track, grid, note_viewport, row_height);
                for clip in &track.clips {
                    let Some(pattern) = assets
                        .iter()
                        .find(|a| a.id == clip.asset_id)
                        .and_then(|a| a.midi_pattern.as_ref())
                    else {
                        continue;
                    };
                    self.editor_clip_notes(
                        ui,
                        NoteCanvas {
                            rect: canvas,
                            viewport: note_viewport,
                        },
                        track,
                        clip,
                        pattern,
                        &mut velocity_cells,
                    );
                }
                self.midi_pattern_edges(ui, track, note_viewport);
                self.update_midi_notes(ui);
                self.editor_note_selection(ui, note_viewport);
                let x = self.project_playhead_x(grid_left, self.view_scroll(), self.view_zoom());
                if x >= grid_left && x <= canvas.right() {
                    paint_project_playhead(&p, x, canvas.top(), canvas.bottom());
                }
            });
        ui.spacing_mut().scroll = scroll_style;
        let scroll_offset = scrolled.state.offset.y;
        if wheel || (scroll_offset - offset).abs() > 0.01 {
            reveal_until = now + 1.0;
            ui.ctx().request_repaint();
        }
        for until in [reveal_until, horizontal_reveal_until] {
            if until > now {
                ui.ctx()
                    .request_repaint_after(Duration::from_secs_f64(until - now));
            }
        }
        self.midi_editor.piano_scroll = Some(PianoScroll {
            row_height,
            center_row: (scroll_offset + scrolled.inner_rect.height() / 2.0) / row_height,
            offset: scroll_offset,
            reveal_until,
            horizontal_offset,
            horizontal_reveal_until,
            horizontal_visible,
        });
        // Paint one shell after both panes, independent of the vertically scrolled canvas.
        let outline = Rect::from_min_max(
            headers.min,
            Pos2::new(headers.right(), scrolled.inner_rect.bottom()),
        );
        self.midi_pattern_outlines(&ui.painter_at(outline), track, outline);
        self.paint_gap_note_clip(ui, track, headers, outline);
        let lane = Rect::from_min_size(
            scrolled.inner_rect.left_bottom(),
            Vec2::new(scrolled.inner_rect.width(), lane_height),
        );
        self.midi_velocity_lane(
            ui,
            track,
            assets,
            lane,
            velocity_cells,
            horizontal_visible.then_some(rail_bounds),
        );
        #[cfg(test)]
        {
            self.midi_editor.content.scrollbar_bounds = Rect::NOTHING;
        }
        if horizontal_visible {
            self.editor_scrollbar(ui, rail_bounds.bottom(), "editor_content_scrollbar");
        }
        if self.drag.is_some() && self.content_clip_drag {
            self.finish_clip_drag(ui);
            self.retain_content_view();
        }
        if ui.input(|i| i.pointer.button_released(egui::PointerButton::Primary))
            && let Some(draw) = self.midi_editor.draw.take()
        {
            self.edit(Edit::ReplaceMidiPattern {
                clip_id: draw.clip,
                pattern: draw.pattern,
            });
        }
        if ui.input(|i| i.pointer.button_released(egui::PointerButton::Primary)) {
            self.commit_gap_note_draw(track.id);
            self.sync_live_note_pitches(ui.ctx(), self.is_playing());
            self.finish_live_note_pitches(true);
        }
        if ui.input(|i| i.pointer.button_released(egui::PointerButton::Primary))
            && let Some(drag) = self.midi_editor.drag.take()
        {
            let commands: Vec<_> = drag
                .patterns
                .into_iter()
                .filter(|p| p.preview != p.original)
                .map(|p| Edit::ReplaceMidiPattern {
                    clip_id: p.clip,
                    pattern: p.preview,
                })
                .collect();
            if !commands.is_empty() {
                self.edit(Edit::Batch(commands));
            }
        }
    }
    pub(super) fn sync_live_note_pitches(&mut self, ctx: &egui::Context, playing: bool) {
        if self.job.is_none() {
            for pending in std::mem::take(&mut self.midi_editor.pending_pitches) {
                let written = self
                    .session
                    .project
                    .tracks
                    .iter()
                    .find(|t| t.id == pending.track)
                    .and_then(|t| t.clips.iter().find(|c| c.id == pending.clip))
                    .and_then(|c| {
                        self.session
                            .project
                            .assets
                            .iter()
                            .find(|a| a.id == c.asset_id)
                    })
                    .and_then(|a| a.midi_pattern.as_ref())
                    .and_then(|p| p.notes.iter().find(|n| n.id == pending.note))
                    .map(|n| n.pitch);
                // The editor can already contain this pitch while playback still
                // owns the previous complete bank. Release must end the preview.
                if (!self.media_ready() || written != Some(pending.pitch))
                    && let Some(output) = &self.output
                {
                    output.restore_released_midi_pitch(pending.track, pending.clip, pending.note);
                }
            }
        }
        let allowed = playing
            && self.lower_editor_visible()
            && self.job.is_none()
            && ctx.input(|i| i.focused);
        let mut next = Vec::new();
        if allowed
            && let Some(track) = self.selected_track
            && let Some(drag) = &self.midi_editor.drag
            && matches!(drag.mode, NoteDragMode::Move)
        {
            for pattern in &drag.patterns {
                for note in &pattern.notes {
                    if let Some(preview) = pattern
                        .preview
                        .notes
                        .iter()
                        .find(|n| n.id == note.original.id)
                        && preview.pitch != note.original.pitch
                    {
                        next.push(LivePitchPreview {
                            track,
                            clip: pattern.clip,
                            note: note.original.id,
                            original: note.original.pitch,
                            pitch: preview.pitch,
                        });
                    }
                }
            }
        }
        if let Some(output) = &self.output {
            for old in &self.midi_editor.live_pitches {
                if !next
                    .iter()
                    .any(|n| (n.track, n.clip, n.note) == (old.track, old.clip, old.note))
                {
                    output.set_live_midi_pitch(old.track, old.clip, old.note, old.original, false);
                    if !self.media_ready() {
                        output.restore_released_midi_pitch(old.track, old.clip, old.note);
                    }
                }
            }
            for pitch in &next {
                if !self.midi_editor.live_pitches.contains(pitch) {
                    output.set_live_midi_pitch(
                        pitch.track,
                        pitch.clip,
                        pitch.note,
                        pitch.pitch,
                        true,
                    );
                }
            }
        }
        self.midi_editor.live_pitches = next;
    }
    fn finish_live_note_pitches(&mut self, commit: bool) {
        if let Some(output) = &self.output {
            for pitch in &self.midi_editor.live_pitches {
                output.set_live_midi_pitch(
                    pitch.track,
                    pitch.clip,
                    pitch.note,
                    if commit { pitch.pitch } else { pitch.original },
                    false,
                );
                if !commit && !self.media_ready() {
                    output.restore_released_midi_pitch(pitch.track, pitch.clip, pitch.note);
                }
            }
        }
        if commit {
            self.midi_editor
                .pending_pitches
                .append(&mut self.midi_editor.live_pitches);
        } else {
            self.midi_editor.live_pitches.clear();
        }
    }
    fn editor_note_selection(&mut self, ui: &egui::Ui, viewport: Rect) {
        if !self.midi_editor.dragging()
            && self.drag.is_none()
            && ui.is_enabled()
            && ui.input(|i| i.focused)
            && !egui::Popup::is_any_open(ui.ctx())
            && let Some((origin, modifiers)) = primary_press(ui)
            && !modifiers.command
            && !self.midi_editor.draw_mode
            && viewport.contains(origin)
            && !self
                .midi_editor
                .note_regions
                .iter()
                .any(|(_, rect)| rect.contains(origin))
        {
            self.midi_editor.selection = Some(NoteSelection {
                origin,
                previous: self.midi_editor.selected_notes.clone(),
                previous_note: self.midi_editor.selected_note,
                toggle: modifiers.shift,
            });
        }
        if let Some(selection) = &self.midi_editor.selection
            && let Some(pointer) = ui.input(|i| i.pointer.latest_pos())
        {
            let rect = Rect::from_two_pos(selection.origin, viewport.clamp(pointer));
            let hits: HashSet<_> = self
                .midi_editor
                .note_regions
                .iter()
                .filter(|(_, bounds)| rect.is_positive() && bounds.intersects(rect))
                .map(|(note, _)| *note)
                .collect();
            self.midi_editor.selected_notes = if selection.toggle {
                selection
                    .previous
                    .symmetric_difference(&hits)
                    .copied()
                    .collect()
            } else {
                hits
            };
            self.midi_editor.selected_note = if selection.toggle {
                selection.previous_note.filter(|note| {
                    self.selected_clip.is_some_and(|clip| {
                        self.midi_editor.selected_notes.contains(&(clip, *note))
                    })
                })
            } else {
                None
            };
            let accent = theme::accent(ui.ctx());
            ui.painter_at(viewport)
                .rect_filled(rect, 0.0, accent.linear_multiply(0.15));
            ui.painter_at(viewport).rect_stroke(
                rect,
                0.0,
                Stroke::new(1.0, accent),
                StrokeKind::Inside,
            );
            ui.ctx().request_repaint();
        }
        if ui.input(|i| i.pointer.button_released(egui::PointerButton::Primary)) {
            self.midi_editor.selection = None;
        }
    }
    fn midi_note_removals(&self) -> Vec<(Id, MidiPattern)> {
        let selected = &self.midi_editor.selected_notes;
        self.session
            .project
            .tracks
            .iter()
            .flat_map(|track| &track.clips)
            .filter_map(|clip| {
                let pattern = note_actions::midi_pattern_for(&self.session.project, clip)?;
                let mut next = pattern.clone();
                next.notes
                    .retain(|note| !selected.contains(&(clip.id, note.id)));
                (next != *pattern).then_some((clip.id, next))
            })
            .collect()
    }

    fn delete_selected_midi_notes(&mut self) {
        let commands = note_actions::note_replacement_edits(self.midi_note_removals());
        if !commands.is_empty() {
            self.edit(Edit::Batch(commands));
            self.midi_editor.clear_note_selection();
        }
    }
    pub(super) fn editor_select_clip(&mut self, clip: Id, track: Id) {
        if self.selected_clip != Some(clip) {
            self.midi_editor.clear_note_selection();
        }
        if self.beat_subtrack_parent() == Some(track) {
            self.portion = None;
            self.selected_clip = Some(clip);
            self.selected_clips = HashSet::from([clip]);
        } else {
            self.select_clip(clip, track, false);
        }
        self.midi_editor.active_clip = Some(clip);
    }
    pub(super) fn editor_pattern<'a>(
        &'a self,
        clip: Id,
        original: &'a MidiPattern,
    ) -> &'a MidiPattern {
        self.midi_editor
            .draw
            .as_ref()
            .filter(|d| d.clip == clip)
            .map(|d| &d.pattern)
            .or_else(|| {
                self.midi_editor
                    .drag
                    .as_ref()
                    .and_then(|d| d.patterns.iter().find(|p| p.clip == clip))
                    .map(|p| &p.preview)
            })
            .unwrap_or(original)
    }
    fn editor_source_clock(&self, clip: &Clip, local: i128) -> Option<SourceClock> {
        (self.session.project.timing.tempos.len() > 1).then(|| SourceClock {
            clock: std::sync::Arc::new(
                self.session
                    .project
                    .musical_clock()
                    .expect("validated timing"),
            ),
            start: clip.start_frame,
            origin: local - i128::from(clip.source_offset_frame),
            bpm: self.session.project.tempo_bpm,
            frames_per_tick: f64::from(self.session.project.sample_rate_hz) * 60.0
                / f64::from(self.session.project.tempo_bpm)
                / f64::from(MIDI_TICKS_PER_BEAT)
                * clip.stretch.map_or(1.0, |s| s.ratio()),
        })
    }
    fn editor_beat_width(&self, clip: &Clip) -> f32 {
        self.midi_editor.content.zoom * 60.0 / self.session.project.tempo_bpm
            * clip.stretch.map_or(1.0, |s| s.ratio() as f32)
    }
    fn editor_step(&self, clip: &Clip) -> u32 {
        self.editor_step_for_stretch(clip.stretch.map_or(1.0, |s| s.ratio()))
    }

    fn editor_step_for_stretch(&self, ratio: f64) -> u32 {
        (self
            .midi_editor
            .content
            .timeline(&self.session.project)
            .with_time_signature(self.display_time_signature())
            .visible_step()
            * 4.0
            / f64::from(self.display_time_signature().denominator)
            / ratio
            * f64::from(MIDI_TICKS_PER_BEAT))
        .round()
        .max(1.0) as u32
    }

    pub(super) fn midi_clip_note_menu(&mut self, ui: &mut egui::Ui, clip: &Clip) {
        if Some(clip.id) != self.selected_clip {
            return;
        }
        let Some(pattern) = self
            .session
            .project
            .assets
            .iter()
            .find(|a| a.id == clip.asset_id)
            .and_then(|a| a.midi_pattern.as_ref())
            .cloned()
        else {
            return;
        };
        let Some(note) = pattern
            .notes
            .iter()
            .find(|n| Some(n.id) == self.midi_editor.selected_note)
        else {
            return;
        };
        menus::separator(ui);
        ui.label("Velocity");
        let mut velocity = note.velocity;
        if drag::guarded(
            ui,
            !self.midi_editor.dragging(),
            !self.drag_feedback.active(),
            |ui| ui.add(egui::DragValue::new(&mut velocity).range(1..=127)),
        )
        .inner
        .changed()
        {
            let mut next = pattern.clone();
            next.notes
                .iter_mut()
                .find(|n| n.id == note.id)
                .unwrap()
                .velocity = velocity;
            self.edit(Edit::ReplaceMidiPattern {
                clip_id: clip.id,
                pattern: next,
            });
        }
        if let Some(track) = self.selected_track {
            menus::separator(ui);
            self.midi_note_action_items(ui, track);
        }
    }
    fn editor_clip_notes(
        &mut self,
        ui: &mut egui::Ui,
        geometry: NoteCanvas,
        track: &daw_core::Track,
        clip: &Clip,
        pattern: &MidiPattern,
        velocity_cells: &mut Vec<VelocityCell>,
    ) {
        let NoteCanvas {
            rect: canvas,
            viewport,
        } = geometry;
        let lane = Rect::from_min_max(
            Pos2::new(canvas.left() + KEY_WIDTH, canvas.top()),
            canvas.max,
        );
        let block = self.clip_block(lane, clip, clip.start_frame);
        let visible = block.intersect(viewport);
        if !visible.is_positive() {
            return;
        }
        let painter = ui.painter_at(viewport);
        let palette = theme::palette(ui.ctx());
        let row_height = NOTE_HEIGHT * self.midi_editor.pitch_zoom;
        let colors = theme::clip_colors(track.color, clip.color);
        let selected_note_color = clip_paint::header_colors(
            ui.ctx(),
            if clip.muted {
                colors.dimmed(ui.ctx())
            } else {
                colors
            },
            false,
            true,
        )
        .header;
        let beat_width = self.editor_beat_width(clip);
        let step = self.editor_step(clip);
        let base = clip
            .repeat
            .map_or_else(
                || {
                    self.session
                        .project
                        .midi_reference_position(clip, clip.end())
                },
                |r| r.length_frames,
            )
            .max(1);
        let phase = clip.repeat.map_or(0, |r| r.phase_frame);
        let rate = f64::from(self.session.project.sample_rate_hz);
        let full_reference = self
            .session
            .project
            .midi_reference_position(clip, clip.end());
        let frame_at = |x: f32| {
            let frame = (i128::from(clip.start_frame)
                + self
                    .musical_timeline()
                    .frame_delta(f64::from(x - block.left())))
            .clamp(0, i128::from(u64::MAX)) as u64;
            self.session.project.midi_reference_position(clip, frame)
        };
        let first = frame_at(visible.left()).saturating_add(phase) / base;
        let last = frame_at(visible.right()).saturating_add(phase) / base;
        let display = self.editor_pattern(clip.id, pattern).clone();
        // Below half a pixel per repetition, each visible pixel covers several
        // repeats. Paint their pitch coverage once instead of visiting every repeat.
        if clip.repeat.is_some()
            && self.session.project.seconds(base) as f32 * self.view_zoom() < 0.5
        {
            for note in &display.notes {
                let start = self.session.project.midi_frame(note.start_tick);
                let end = self
                    .session
                    .project
                    .midi_frame(note.start_tick + note.length_ticks);
                let start = clip.stretch.map_or(start, |s| s.scale(start).unwrap_or(0));
                let end = clip.stretch.map_or(end, |s| s.scale(end).unwrap_or(0));
                if start < clip.source_offset_frame + base && end > clip.source_offset_frame {
                    let y = canvas.top() + f32::from(127 - note.pitch) * row_height;
                    let band = Rect::from_min_max(
                        Pos2::new(visible.left(), y + 1.0),
                        Pos2::new(visible.right(), y + row_height - 2.0),
                    );
                    let color = if track.midi_options.contains_pitch(note.pitch) {
                        colors.header
                    } else {
                        palette.secondary
                    };
                    painter.rect_filled(band, 0.0, theme::dimmed_repeat_color(ui.ctx(), color));
                    painter.rect_filled(
                        band.intersect(self.editor_original_span(lane, clip)),
                        0.0,
                        if self
                            .midi_editor
                            .selected_notes
                            .contains(&(clip.id, note.id))
                        {
                            selected_note_color
                        } else if track.midi_options.contains_pitch(note.pitch) {
                            colors.header
                        } else {
                            palette.secondary
                        },
                    );
                }
            }
            ui.interact(
                visible,
                egui::Id::new(("dense-midi-repeats", clip.id)),
                Sense::hover(),
            )
            .on_hover_text("Zoom in to edit notes");
            return;
        }
        for repetition in first..=last {
            let local = i128::from(repetition) * i128::from(base) - i128::from(phase);
            let start = local.max(0).min(i128::from(full_reference));
            let end = (local + i128::from(base)).min(i128::from(full_reference));
            if end <= start {
                continue;
            }
            let mapped = self.editor_source_clock(clip, local);
            let clock = self
                .session
                .project
                .musical_clock()
                .expect("validated timing");
            let actual = |offset: i128| {
                if mapped.is_some() {
                    clock.frame_for_signed_reference(
                        clip.start_frame,
                        offset,
                        self.session.project.tempo_bpm,
                    ) - i128::from(clip.start_frame)
                } else {
                    offset
                }
            };
            let span = Rect::from_min_max(
                Pos2::new(
                    block.left() + actual(start) as f32 / rate as f32 * self.view_zoom(),
                    canvas.top(),
                ),
                Pos2::new(
                    block.left() + actual(end) as f32 / rate as f32 * self.view_zoom(),
                    canvas.bottom(),
                ),
            );
            let source_left = block.left()
                + actual(local - i128::from(clip.source_offset_frame)) as f32 / rate as f32
                    * self.view_zoom();
            let grid = Rect::from_min_size(
                Pos2::new(source_left, canvas.top()),
                Vec2::new(
                    mapped.as_ref().map_or(
                        beat_width * display.length_ticks as f32 / MIDI_TICKS_PER_BEAT as f32,
                        |m| {
                            (m.frame(f64::from(display.length_ticks)) - m.frame(0.0)) as f32
                                / rate as f32
                                * self.view_zoom()
                        },
                    ),
                    canvas.height(),
                ),
            );
            let zoom = self.view_zoom();
            let note_rect = |grid: Rect, note: &MidiNote, width: f32| {
                if let Some(m) = &mapped {
                    let x = |tick| {
                        block.left()
                            + (m.frame(tick) - i128::from(clip.start_frame)) as f32 / rate as f32
                                * zoom
                    };
                    let top = grid.top() + f32::from(127 - note.pitch) * row_height + 1.0;
                    Rect::from_min_max(
                        Pos2::new(x(f64::from(note.start_tick)), top),
                        Pos2::new(
                            x(f64::from(note.start_tick + note.length_ticks))
                                .max(x(f64::from(note.start_tick)) + 2.0),
                            top + row_height - 2.0,
                        ),
                    )
                } else {
                    note_rect(grid, note, width, row_height)
                }
            };
            let note_viewport = viewport.intersect(span);
            if !note_viewport.is_positive() {
                continue;
            }
            #[cfg(test)]
            {
                if Some(clip.id) == self.selected_clip && repetition == 0 {
                    self.midi_editor.grid_bounds = grid;
                }
            }
            if repetition > 0 {
                painter.line_segment(
                    [span.left_top(), span.left_bottom()],
                    Stroke::new(1.0, palette.divider),
                );
            }
            let note_painter = ui.painter_at(note_viewport);
            let mut note_ui = ui.new_child(egui::UiBuilder::new());
            if repetition > 0
                || (clip.repeat.is_some()
                    && ui
                        .input(|i| i.pointer.press_origin())
                        .is_some_and(|origin| origin.x >= span.right()))
                || self.drag.is_some()
                || self.midi_editor.drag.is_some()
                || self.midi_editor.editing_note()
                || self.midi_editor.selection.is_some()
            {
                note_ui.disable();
            }
            let _background = ui.interact(
                span.intersect(note_viewport),
                egui::Id::new(("midi-background", clip.id, repetition)),
                Sense::click_and_drag(),
            );
            for note in &display.notes {
                let rect = note_rect(grid, note, beat_width);
                if repetition == 0 && rect.left() < span.right() && rect.right() > span.left() {
                    velocity_cells.push(VelocityCell {
                        clip: clip.id,
                        note: note.id,
                        pitch: note.pitch,
                        velocity: note.velocity,
                        left: rect.left().max(span.left()),
                        right: rect.right().min(span.right()),
                    });
                }
                if !rect.intersects(note_viewport) {
                    continue;
                }
                if repetition == 0 {
                    self.midi_editor
                        .note_regions
                        .push(((clip.id, note.id), rect.intersect(note_viewport)));
                }
                #[cfg(test)]
                {
                    self.midi_editor
                        .track_note_bounds
                        .entry((clip.id, note.id))
                        .or_default()
                        .push(rect.intersect(note_viewport));
                    if Some(clip.id) == self.selected_clip && repetition == 0 {
                        self.midi_editor
                            .note_bounds
                            .insert(note.id, rect.intersect(note_viewport));
                    }
                }
                let response = note_ui.interact(
                    rect.intersect(note_viewport),
                    egui::Id::new(("midi-note", clip.id, repetition, note.id)),
                    Sense::click_and_drag(),
                );
                let selected = self
                    .midi_editor
                    .selected_notes
                    .contains(&(clip.id, note.id));
                response.widget_info(|| {
                    egui::WidgetInfo::selected(
                        egui::WidgetType::SelectableLabel,
                        note_ui.is_enabled(),
                        selected,
                        format!(
                            "{} note · velocity {}",
                            note_name(note.pitch),
                            note.velocity
                        ),
                    )
                });
                note_painter.rect_filled(rect.shrink(1.0), 2.0, {
                    let original = if selected && repetition == 0 {
                        selected_note_color
                    } else if !track.midi_options.contains_pitch(note.pitch) {
                        palette.secondary
                    } else {
                        colors.header
                    };
                    if repetition > 0 {
                        theme::dimmed_repeat_color(ui.ctx(), original)
                    } else {
                        original
                    }
                });
                if !selected || repetition > 0 {
                    note_painter.rect_stroke(
                        rect,
                        2.0,
                        Stroke::new(1.0, palette.border),
                        StrokeKind::Inside,
                    );
                }
                response.clone().on_hover_text(format!(
                    "Note: {} · Velocity: {}",
                    note_name(note.pitch),
                    note.velocity
                ));
                if response.hovered()
                    && let Some(pointer) = response.hover_pos()
                {
                    ui.ctx().set_cursor_icon(
                        if pointer.x - rect.left() < 6.0 || rect.right() - pointer.x < 6.0 {
                            egui::CursorIcon::ResizeHorizontal
                        } else {
                            egui::CursorIcon::Grab
                        },
                    );
                }
                if ui.input(|i| i.pointer.primary_pressed())
                    && (response.is_pointer_button_down_on() || response.clicked())
                    && self.edit_shortcuts_available(ui.ctx())
                    && !self.is_playing()
                {
                    self.audition_clip_note(clip.id, note.pitch);
                }
                if response.clicked() && !self.midi_editor.dragging() {
                    self.midi_editor.draw_velocity = note.velocity;
                    if ui.input(|i| i.modifiers.shift) {
                        // Selecting a different pattern must retain the other selected notes.
                        self.select_clip(clip.id, track.id, false);
                        self.midi_editor.active_clip = Some(clip.id);
                        if self.midi_editor.selected_notes.remove(&(clip.id, note.id)) {
                            self.midi_editor.selected_note = pattern
                                .notes
                                .iter()
                                .find(|n| {
                                    self.midi_editor.selected_notes.contains(&(clip.id, n.id))
                                })
                                .map(|n| n.id);
                        } else {
                            self.midi_editor.selected_notes.insert((clip.id, note.id));
                            self.midi_editor.selected_note = Some(note.id);
                        }
                    } else {
                        self.editor_select_clip(clip.id, track.id);
                        self.midi_editor.select_note(clip.id, note.id);
                    }
                }
                if repetition == 0 && response.enabled() {
                    if response.secondary_clicked() && !self.midi_editor.dragging() {
                        if !selected {
                            self.editor_select_clip(clip.id, track.id);
                            self.midi_editor.select_note(clip.id, note.id);
                        }
                        self.midi_editor.delete_clips = false;
                    }
                    menus::ContextMenu::new(&response)
                        .show(|ui| self.midi_note_action_items(ui, track.id));
                }
                if !self.midi_editor.dragging()
                    && response.double_clicked()
                    && !ui.input(|i| i.modifiers.shift)
                {
                    self.editor_select_clip(clip.id, track.id);
                    let mut next = pattern.clone();
                    next.notes.retain(|n| n.id != note.id);
                    self.edit(Edit::ReplaceMidiPattern {
                        clip_id: clip.id,
                        pattern: next,
                    });
                    self.midi_editor.clear_note_selection();
                    self.midi_editor.drag = None;
                }
                // egui may finish a fast drag before reporting drag_started this frame.
                let fast_origin = primary_press(ui).map(|(pos, _)| pos).filter(|origin| {
                    note_ui.is_enabled()
                        && !egui::Popup::is_any_open(ui.ctx())
                        && rect.intersect(note_viewport).contains(*origin)
                        && ui.input(|i| i.pointer.button_released(egui::PointerButton::Primary))
                        && ui.input(|i| i.pointer.latest_pos()).is_some_and(|end| {
                            origin.distance(end)
                                > ui.ctx().options(|o| o.input_options.max_click_dist)
                        })
                        && display
                            .notes
                            .iter()
                            .rev()
                            .find(|n| note_rect(grid, n, beat_width).contains(*origin))
                            .is_some_and(|n| n.id == note.id)
                });
                if (response.drag_started() || fast_origin.is_some())
                    && ui.input(|i| i.focused)
                    && self.midi_editor.drag.is_none()
                    && self.drag.is_none()
                    && self.midi_editor.draw.is_none()
                    && self.midi_editor.selection.is_none()
                    && let Some(origin) = ui.input(|i| i.pointer.press_origin()).or(fast_origin)
                {
                    let mode = if origin.x - rect.left() < 6.0 {
                        NoteDragMode::Start
                    } else if rect.right() - origin.x < 6.0 {
                        NoteDragMode::End
                    } else {
                        NoteDragMode::Move
                    };
                    self.start_midi_note_drag(
                        track,
                        clip,
                        note.id,
                        mode,
                        origin,
                        if matches!(mode, NoteDragMode::End) {
                            rect.right()
                        } else {
                            rect.left()
                        },
                    );
                }
            }
            if repetition == 0
                && self.drag.is_none()
                && !self.midi_editor.dragging()
                && ui.is_enabled()
                && ui.input(|i| i.focused)
                && ui.input(|i| i.pointer.button_pressed(egui::PointerButton::Primary))
                && !egui::Popup::is_any_open(ui.ctx())
                && let Some((pointer, modifiers)) = primary_press(ui)
                && (modifiers.command || self.midi_editor.draw_mode)
                && grid.intersect(note_viewport).contains(pointer)
                && (clip.repeat.is_none() || pointer.x < span.right())
                && !pattern
                    .notes
                    .iter()
                    .any(|n| note_rect(grid, n, beat_width).contains(pointer))
            {
                let pitch = (127 - ((pointer.y - grid.top()) / row_height).floor() as i16)
                    .clamp(0, 127) as u8;
                let pitch =
                    track
                        .midi_options
                        .snap_pitch(pitch, 0..=127, musical_time::snap_bypassed(ui));
                self.editor_select_clip(clip.id, track.id);
                let min_tick = (((span.left() - grid.left()) / beat_width
                    * MIDI_TICKS_PER_BEAT as f32)
                    .round()
                    .max(0.0) as u32)
                    .min(pattern.length_ticks - 1);
                let max_tick = (((span.right() - grid.left()) / beat_width
                    * MIDI_TICKS_PER_BEAT as f32)
                    .round()
                    .max(1.0) as u32)
                    .min(pattern.length_ticks)
                    .max(min_tick + 1);
                let (min_tick, max_tick) = if let Some(m) = &mapped {
                    let first = m
                        .tick(
                            clock
                                .frame_for_signed_reference(
                                    clip.start_frame,
                                    start,
                                    self.session.project.tempo_bpm,
                                )
                                .max(0) as u64,
                        )
                        .round()
                        .max(0.0) as u32;
                    let last = m
                        .tick(
                            clock
                                .frame_for_signed_reference(
                                    clip.start_frame,
                                    end,
                                    self.session.project.tempo_bpm,
                                )
                                .max(0) as u64,
                        )
                        .round()
                        .max(1.0) as u32;
                    (
                        first.min(pattern.length_ticks - 1),
                        last.min(pattern.length_ticks).max(first + 1),
                    )
                } else {
                    (min_tick, max_tick)
                };
                let start_tick = snapped_note_tick(
                    &self.musical_timeline(),
                    f64::from(pointer.x - lane.left()),
                    f64::from(grid.left() - lane.left()),
                    beat_width,
                    mapped.as_ref(),
                    min_tick..=max_tick - 1,
                    musical_time::snap_bypassed(ui),
                )
                .min(pattern.length_ticks - 1);
                let note = Id::new_v4();
                self.midi_editor.draw = Some(NoteDraw {
                    clip: clip.id,
                    origin: pointer,
                    start_tick: start_tick.clamp(min_tick, max_tick - 1),
                    pitch,
                    velocity: self.midi_editor.draw_velocity,
                    note,
                    pattern: pattern.clone(),
                    original: pattern.clone(),
                    grid_left: grid.left(),
                    beat_width,
                    clock: mapped.clone(),
                    step,
                    min_tick,
                    max_tick,
                });
                self.midi_editor.select_note(clip.id, note);
                self.audition_clip_note(clip.id, pitch);
                if self.midi_editor.audition_enabled {
                    self.chords.audition.allow_note_commit = true;
                }
            }
        }
    }
    fn start_midi_note_drag(
        &mut self,
        track: &daw_core::Track,
        clip: &Clip,
        note: Id,
        mode: NoteDragMode,
        origin: Pos2,
        anchor_x: f32,
    ) {
        let anchor_frame = self
            .musical_timeline()
            .frame_at_pixel(f64::from(anchor_x - self.midi_editor.content.left));
        let clip = clip.id;
        let previous_selection = self.midi_editor.selected_notes.clone();
        let previous_note = self.midi_editor.selected_note;
        let selected = if previous_selection.contains(&(clip, note)) {
            previous_selection.clone()
        } else {
            HashSet::from([(clip, note)])
        };
        let patterns: Vec<NoteDragPattern> = track
            .clips
            .iter()
            .filter_map(|c| {
                let original = self
                    .session
                    .project
                    .assets
                    .iter()
                    .find(|a| a.id == c.asset_id)?
                    .midi_pattern
                    .as_ref()?;
                let notes: Vec<_> = original
                    .notes
                    .iter()
                    .filter(|n| selected.contains(&(c.id, n.id)))
                    .map(|n| DraggedNote {
                        original: n.clone(),
                        copy_id: Id::new_v4(),
                    })
                    .collect();
                (!notes.is_empty()).then(|| NoteDragPattern {
                    clip: c.id,
                    original: original.clone(),
                    preview: original.clone(),
                    notes,
                    beat_width: self.editor_beat_width(c),
                    clock: self
                        .editor_source_clock(c, -i128::from(c.repeat.map_or(0, |r| r.phase_frame))),
                })
            })
            .collect();
        // Changing the primary clip within this track must retain the note group and viewport.
        self.select_clip(clip, track.id, false);
        self.midi_editor.active_clip = Some(clip);
        self.midi_editor.selected_note = Some(note);
        self.midi_editor.selected_notes = selected;
        let audition_pitch = patterns
            .iter()
            .find(|pattern| pattern.clip == clip)
            .and_then(|pattern| {
                pattern
                    .notes
                    .iter()
                    .find(|candidate| candidate.original.id == note)
            })
            .map(|candidate| candidate.original.pitch);
        if self.midi_editor.audition_enabled {
            self.chords.audition.allow_note_commit = true;
        }
        self.midi_editor.drag = Some(NoteDrag {
            anchor: (clip, note),
            patterns,
            mode,
            origin,
            anchor_frame,
            audition_pitch,
            previous_selection,
            previous_note,
        });
    }
    fn update_midi_notes(&mut self, ui: &egui::Ui) {
        let timeline = self.musical_timeline();
        let timeline_left = self.midi_editor.content.left;
        let bypass = musical_time::snap_bypassed(ui);
        let scale = self.editor_midi_options();
        let row_height = NOTE_HEIGHT * self.midi_editor.pitch_zoom;
        let mut audition = None;
        if let Some(drag) = &mut self.midi_editor.drag
            && ui.input(|i| {
                i.pointer.primary_down() || i.pointer.button_released(egui::PointerButton::Primary)
            })
            && let Some(pointer) = ui.input(|i| i.pointer.latest_pos())
        {
            let movement = f64::from(pointer.x - drag.origin.x);
            let mut pixels = movement;
            let mut pitch_delta = ((pointer.y - drag.origin.y) / row_height).round() as i16;
            {
                let mut min_pixels = f64::NEG_INFINITY;
                let mut max_pixels = f64::INFINITY;
                let mut min_pitch_delta = -127;
                let mut max_pitch_delta = 127;
                for pattern in &drag.patterns {
                    let pixels_per_tick =
                        f64::from(pattern.beat_width) / f64::from(MIDI_TICKS_PER_BEAT);
                    for note in &pattern.notes {
                        let n = &note.original;
                        let available_end =
                            pattern.original.length_ticks - n.start_tick - n.length_ticks;
                        let (min_ticks, max_ticks) = match drag.mode {
                            NoteDragMode::Move => {
                                (-i64::from(n.start_tick), i64::from(available_end))
                            }
                            NoteDragMode::Start => {
                                (-i64::from(n.start_tick), i64::from(n.length_ticks - 1))
                            }
                            NoteDragMode::End => {
                                (-i64::from(n.length_ticks - 1), i64::from(available_end))
                            }
                        };
                        let bounds = if let Some(m) = &pattern.clock {
                            let q = m.clock.signed_quarter_at(drag.anchor_frame);
                            let quarter_per_tick = m.frames_per_tick * f64::from(m.bpm)
                                / (60.0 * f64::from(m.clock.sample_rate_hz()));
                            let pixel = |ticks: i64| {
                                let frame = m
                                    .clock
                                    .frame_at_quarter(
                                        (q + ticks as f64 * quarter_per_tick).max(0.0),
                                    )
                                    .unwrap_or(u64::MAX);
                                timeline.pixels_for_frames(i128::from(frame) - drag.anchor_frame)
                            };
                            (pixel(min_ticks), pixel(max_ticks))
                        } else {
                            (
                                min_ticks as f64 * pixels_per_tick,
                                max_ticks as f64 * pixels_per_tick,
                            )
                        };
                        min_pixels = min_pixels.max(bounds.0);
                        max_pixels = max_pixels.min(bounds.1);
                        min_pitch_delta = min_pitch_delta.max(i16::from(n.pitch) - 127);
                        max_pitch_delta = max_pitch_delta.min(i16::from(n.pitch));
                    }
                }
                if movement != 0.0 {
                    let at = |pixels| {
                        (drag.anchor_frame + timeline.frame_delta(pixels))
                            .clamp(0, i128::from(u64::MAX)) as u64
                    };
                    let target = timeline.snap_bounded(
                        drag.anchor_frame + timeline.frame_delta(movement),
                        at(min_pixels)..=at(max_pixels),
                        std::iter::empty(),
                        bypass,
                    );
                    pixels = timeline.pixels_for_frames(i128::from(target) - drag.anchor_frame);
                }
                pixels = pixels.clamp(min_pixels, max_pixels);
                pitch_delta = pitch_delta.clamp(min_pitch_delta, max_pitch_delta);
                // Snap the anchor only on a pitch move. Keep a common displacement
                // for the group so timing-only drags and existing intervals stay intact.
                if matches!(drag.mode, NoteDragMode::Move)
                    && pitch_delta != 0
                    && let Some(anchor) = drag.patterns.iter().find_map(|p| {
                        p.notes
                            .iter()
                            .find(|n| (p.clip, n.original.id) == drag.anchor)
                    })
                {
                    let original = i16::from(anchor.original.pitch);
                    let pitch = scale.snap_pitch(
                        (original - pitch_delta) as u8,
                        (original - max_pitch_delta) as u8..=(original - min_pitch_delta) as u8,
                        bypass,
                    );
                    pitch_delta = original - i16::from(pitch);
                }
            }
            let duplicate = matches!(drag.mode, NoteDragMode::Move)
                && ui.input(|i| clip_copy_modifier(i.modifiers))
                && (pixels != 0.0 || pitch_delta != 0);
            let mut selected = HashSet::new();
            let mut anchor = None;
            for pattern in &mut drag.patterns {
                // Rebuild from immutable originals when modifiers or the pointer change.
                pattern.preview = pattern.original.clone();
                let local_delta = if let Some(m) = &pattern.clock {
                    let anchor = drag.anchor_frame.clamp(0, i128::from(u64::MAX)) as u64;
                    let end = (drag.anchor_frame + timeline.frame_delta(pixels))
                        .clamp(0, i128::from(u64::MAX)) as u64;
                    (m.tick(end) - m.tick(anchor)).round() as i64
                } else {
                    (pixels * f64::from(MIDI_TICKS_PER_BEAT) / f64::from(pattern.beat_width))
                        .round() as i64
                };
                for note in &pattern.notes {
                    let mut next = note.original.clone();
                    match drag.mode {
                        NoteDragMode::Move => {
                            next.start_tick = (i64::from(next.start_tick) + local_delta).clamp(
                                0,
                                i64::from(pattern.original.length_ticks - next.length_ticks),
                            ) as u32;
                            next.pitch = (i16::from(next.pitch) - pitch_delta) as u8;
                        }
                        NoteDragMode::Start => {
                            let end = next.start_tick + next.length_ticks;
                            next.start_tick = (i64::from(next.start_tick) + local_delta)
                                .clamp(0, i64::from(end - 1))
                                as u32;
                            next.length_ticks = end - next.start_tick;
                        }
                        NoteDragMode::End => {
                            next.length_ticks = (i64::from(next.length_ticks) + local_delta).clamp(
                                1,
                                i64::from(pattern.original.length_ticks - next.start_tick),
                            ) as u32;
                        }
                    }
                    if duplicate {
                        next.id = note.copy_id;
                        pattern.preview.notes.push(next.clone());
                    } else {
                        *pattern
                            .preview
                            .notes
                            .iter_mut()
                            .find(|n| n.id == next.id)
                            .unwrap() = next.clone();
                    }
                    selected.insert((pattern.clip, next.id));
                    if drag.anchor == (pattern.clip, note.original.id) {
                        anchor = Some(next.id);
                        if matches!(drag.mode, NoteDragMode::Move)
                            && drag.audition_pitch != Some(next.pitch)
                        {
                            drag.audition_pitch = Some(next.pitch);
                            audition = Some((pattern.clip, next.pitch));
                        }
                    }
                }
            }
            self.midi_editor.selected_notes = selected;
            self.midi_editor.selected_note = anchor;
            ui.ctx().set_cursor_icon(match drag.mode {
                NoteDragMode::Move if duplicate => egui::CursorIcon::Copy,
                NoteDragMode::Move => egui::CursorIcon::Grabbing,
                NoteDragMode::Start | NoteDragMode::End => egui::CursorIcon::ResizeHorizontal,
            });
            ui.ctx().request_repaint();
        }
        if let Some((clip, pitch)) = audition
            && !self.is_playing()
        {
            self.audition_clip_note(clip, pitch);
            if self.midi_editor.audition_enabled {
                self.chords.audition.allow_note_commit = true;
            }
        }
        if let Some(draw) = &mut self.midi_editor.draw
            && let Some(pointer) = ui.input(|i| i.pointer.latest_pos())
        {
            let end = if (pointer.x - draw.origin.x).abs() < 0.001 {
                draw.start_tick
                    .saturating_add(draw.step)
                    .clamp(draw.min_tick, draw.max_tick)
            } else {
                snapped_note_tick(
                    &timeline,
                    f64::from(pointer.x - timeline_left),
                    f64::from(draw.grid_left - timeline_left),
                    draw.beat_width,
                    draw.clock.as_ref(),
                    draw.min_tick..=draw.max_tick,
                    bypass,
                )
                .clamp(draw.min_tick, draw.max_tick)
            };
            let start = draw
                .start_tick
                .min(end)
                .clamp(draw.min_tick, draw.max_tick - 1);
            let end = draw
                .start_tick
                .max(end)
                .max(start + 1)
                .clamp(draw.min_tick, draw.max_tick);
            if let Ok(next) = draw.original.with_overwritten_note(MidiNote {
                id: draw.note,
                start_tick: start,
                length_ticks: end - start,
                pitch: draw.pitch,
                velocity: draw.velocity,
            }) {
                draw.pattern = next;
            }
        }
    }
}

/// Adapt the shared project grid to a source's tick coordinates, including repeats/stretch.
fn snapped_note_tick(
    timeline: &musical_time::Timeline,
    pixel: f64,
    source_pixel: f64,
    beat_width: f32,
    clock: Option<&SourceClock>,
    limits: std::ops::RangeInclusive<u32>,
    bypass: bool,
) -> u32 {
    let at = |tick: u32| {
        if let Some(m) = clock {
            return m.frame(f64::from(tick)).clamp(0, i128::from(u64::MAX)) as u64;
        }
        timeline
            .frame_at_pixel(
                source_pixel
                    + f64::from(tick) * f64::from(beat_width) / f64::from(MIDI_TICKS_PER_BEAT),
            )
            .clamp(0, i128::from(u64::MAX)) as u64
    };
    let frame = timeline.snap_bounded(
        timeline.frame_at_pixel(pixel),
        at(*limits.start())..=at(*limits.end()),
        std::iter::empty(),
        bypass,
    );
    if let Some(m) = clock {
        return m
            .tick(frame)
            .round()
            .clamp(f64::from(*limits.start()), f64::from(*limits.end())) as u32;
    }
    ((timeline.pixel_at_frame(frame) - source_pixel) / f64::from(beat_width)
        * f64::from(MIDI_TICKS_PER_BEAT))
    .round()
    .max(0.0) as u32
}
