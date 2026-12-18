//! Presentation lookup for immutable beat sources; hidden hits remain indexed.
use daw_core::{BeatPattern, BeatStep, Clip, Id, Project};
use egui::{Event, PointerButton, Pos2, Rect};
use std::collections::HashMap;

/// Find intersecting cells from monotonic project-frame boundaries, including partial cells.
pub(super) fn visible_slots(
    count: u32,
    visible: std::ops::Range<i128>,
    boundary: impl Fn(u32) -> i128,
) -> std::ops::Range<u32> {
    let partition = |after: &dyn Fn(u32) -> bool| {
        let (mut low, mut high) = (0, count);
        while low < high {
            let middle = low + (high - low) / 2;
            if after(middle) {
                low = middle + 1;
            } else {
                high = middle;
            }
        }
        low
    };
    let first = partition(&|slot| boundary(slot + 1) <= visible.start);
    let last = partition(&|slot| boundary(slot) < visible.end);
    first..last.max(first)
}

/// A visible cell mapped back to its source step.
pub(super) struct Cell {
    pub tick: u32,
    pub start_frame: u64,
    pub end_frame: u64,
    pub step_ticks: u32,
    pub ghost: bool,
}

// Keep the unlooped grid at source scale. Repeated passes use the shared loop
// clock so their wrap positions agree with playback.
fn editor_stretch(clip: &Clip) -> Option<daw_core::ClipStretch> {
    clip.stretch.filter(|_| clip.repeat.is_none())
}

fn editor_frame(clip: &Clip, local: u64) -> u64 {
    editor_stretch(clip).map_or(local, |stretch| {
        stretch.original_frame(local).max(u64::from(local > 0))
    })
}

pub(super) fn editor_length(project: &Project, clip: &Clip) -> u64 {
    editor_frame(clip, project.midi_reference_position(clip, clip.end()))
}

pub(super) fn editor_playhead(project: &Project, clip: &Clip) -> Option<u64> {
    let frame = project.transport.playhead_frame;
    if !(clip.start_frame..clip.end()).contains(&frame) {
        return None;
    }
    Some(editor_frame(
        clip,
        project.midi_reference_position(clip, frame),
    ))
}

pub(super) fn editor_cells(
    project: &Project,
    clip: &Clip,
    pattern: &BeatPattern,
    visible: std::ops::Range<u64>,
    frames_per_pixel: f64,
) -> Vec<Cell> {
    let mut cells = Vec::new();
    let step_ticks = pattern.resolution.step_ticks();
    let count = pattern.length_ticks() / step_ticks;
    let length = i128::from(project.midi_reference_position(clip, clip.end()));
    let (period, phase) = clip.repeat.map_or((length.max(1), 0), |repeat| {
        (
            i128::from(repeat.length_frames),
            i128::from(repeat.phase_frame),
        )
    });
    let visible = if let Some(stretch) = editor_stretch(clip) {
        // Include a sample of margin for rounding when reversing the display scale.
        stretch
            .scale(visible.start)
            .unwrap_or(u64::MAX)
            .saturating_sub(1)
            ..stretch
                .scale(visible.end)
                .unwrap_or(u64::MAX)
                .saturating_add(1)
    } else {
        visible
    };
    let offset = i128::from(clip.source_offset_frame);
    let visible_end = i128::from(visible.end).min(length);
    let visible_start = i128::from(visible.start);
    if visible_start >= visible_end {
        return cells;
    }
    let first = (visible_start + phase) / period;
    let last = (visible_end - 1 + phase) / period;
    let first_full = if phase > 0 && length >= 2 * period - phase {
        1
    } else {
        0
    };
    let boundary = |slot| {
        let frame = project.midi_frame(slot * step_ticks);
        i128::from(
            clip.stretch
                .map_or(frame, |s| s.scale(frame).unwrap_or(u64::MAX)),
        )
    };
    // Below half a pixel per pass, sample the ghosts to bound work at fitted zoom.
    let stride = (0.5 * frames_per_pixel / period as f64).ceil().max(1.0) as usize;
    for pass in (first..=last.min(1)).chain((first.max(2)..=last).step_by(stride)) {
        let origin = pass * period - phase;
        let start = origin.max(0);
        let end = (origin + period).min(length);
        let slots = visible_slots(
            count,
            (start.max(visible_start) - origin + offset)..(end.min(visible_end) - origin + offset),
            boundary,
        );
        for slot in slots {
            let source_start = boundary(slot);
            let source_end = boundary(slot + 1);
            let left = (origin + source_start - offset).clamp(start, end);
            let right = (origin + source_end - offset).clamp(start, end);
            let start_frame = editor_frame(clip, left as u64);
            let end_frame = editor_frame(clip, right as u64);
            if start_frame < end_frame {
                // A short, phase-shifted clip can have only partial passes. In that
                // case the second pass supplies steps missing from the first.
                let ghost = pass != first_full
                    && !(first_full == 0 && pass == 1 && source_end <= offset + phase);
                cells.push(Cell {
                    tick: slot * step_ticks,
                    start_frame,
                    end_frame,
                    step_ticks,
                    ghost,
                });
            }
        }
    }
    cells
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum StepEditMode {
    #[default]
    OnOff,
    Velocity,
}

pub(super) struct StrokeTile {
    pub row: Id,
    pub tick: u32,
    pub bounds: Rect,
    pub button: Rect,
    pub velocity: Option<u8>,
}

pub(super) fn velocity_at(bounds: Rect, y: f32) -> u8 {
    let height = ((bounds.bottom() - y) / bounds.height()).clamp(0.0, 1.0);
    1 + (height * 126.0).round() as u8
}

/// A gesture holds only changed cells until it can replace the source in one edit.
pub(super) struct StepStroke {
    pub clip: Id,
    pub revision: u64,
    pub view: super::ViewMode,
    pub mode: StepEditMode,
    audition_hit: Option<(Id, u32)>,
    changed: HashMap<(Id, u32), Option<u8>>,
    previous: Option<Pos2>,
}

impl StepStroke {
    pub fn new(
        clip: Id,
        revision: u64,
        view: super::ViewMode,
        mode: StepEditMode,
        tile: &StrokeTile,
        origin: Pos2,
    ) -> Self {
        let mut stroke = Self {
            clip,
            revision,
            view,
            mode,
            audition_hit: None,
            changed: HashMap::new(),
            previous: Some(origin),
        };
        stroke.record(tile, origin.y);
        stroke
    }

    pub fn preview(&self, row: Id, tick: u32, velocity: Option<u8>) -> Option<u8> {
        self.changed.get(&(row, tick)).copied().unwrap_or(velocity)
    }

    pub fn audition(&self) -> Option<(Id, u8)> {
        let (row, tick) = self.audition_hit?;
        self.changed[&(row, tick)].map(|velocity| (row, velocity))
    }

    fn record(&mut self, tile: &StrokeTile, y: f32) -> bool {
        let key = (tile.row, tile.tick);
        let next = match self.mode {
            StepEditMode::OnOff if self.changed.contains_key(&key) => return false,
            StepEditMode::OnOff => tile.velocity.is_none().then_some(100),
            StepEditMode::Velocity => Some(velocity_at(tile.button, y)),
        };
        if tile.velocity.is_none() {
            self.audition_hit.get_or_insert(key);
        }
        self.changed.insert(key, next).unwrap_or(tile.velocity) != next
    }

    /// Consume pointer samples in order, including the position of the release.
    pub fn trace(&mut self, ui: &egui::Ui, tiles: &[StrokeTile], started: bool) -> bool {
        let mut changed = started;
        let mut previous = self.previous;
        let released = trace_pointer(ui, &mut previous, started, |start, point| {
            for tile in tiles {
                if let Some(y) = stroke_y(start, point, tile.bounds) {
                    changed |= self.record(tile, y);
                }
            }
        });
        self.previous = previous;
        if changed {
            ui.ctx().request_repaint();
        }
        released
    }

    pub fn apply(self, mut pattern: BeatPattern) -> BeatPattern {
        let mut changed = self.changed;
        pattern.steps.retain_mut(|step| {
            match changed.remove(&(step.subtrack_id, step.start_tick)) {
                Some(Some(velocity)) => step.velocity = velocity,
                Some(None) => return false,
                None => {}
            }
            true
        });
        pattern
            .steps
            .extend(changed.into_iter().filter_map(|((row, tick), velocity)| {
                Some(BeatStep {
                    id: Id::new_v4(),
                    subtrack_id: row,
                    start_tick: tick,
                    velocity: velocity?,
                })
            }));
        pattern
            .steps
            .sort_unstable_by_key(|step| (step.start_tick, step.subtrack_id, step.id));
        pattern
    }
}

/// Consume pointer samples in order, including the position of the release.
pub(super) fn trace_pointer(
    ui: &egui::Ui,
    previous: &mut Option<Pos2>,
    started: bool,
    mut sample: impl FnMut(Pos2, Pos2),
) -> bool {
    ui.input(|input| {
        let mut ready = !started;
        for event in &input.events {
            let (point, released) = match event {
                Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed,
                    ..
                } => {
                    ready = true;
                    (*pos, !pressed)
                }
                Event::PointerMoved(point) if ready => (*point, false),
                Event::PointerGone if ready => {
                    *previous = None;
                    continue;
                }
                _ => continue,
            };
            let start = previous.replace(point).unwrap_or(point);
            sample(start, point);
            if released {
                return true;
            }
        }
        false
    })
}

/// Last position inside the visible tile along a pointer sample.
pub(super) fn stroke_y(start: Pos2, end: Pos2, bounds: Rect) -> Option<f32> {
    if !bounds.intersects(Rect::from_two_pos(start, end)) {
        return None;
    }
    let delta = end - start;
    let mut entry: f32 = 0.0;
    let mut exit: f32 = 1.0;
    for (origin, distance, min, max) in [
        (start.x, delta.x, bounds.left(), bounds.right()),
        (start.y, delta.y, bounds.top(), bounds.bottom()),
    ] {
        if distance == 0.0 {
            if !(min..=max).contains(&origin) {
                return None;
            }
        } else {
            let first = (min - origin) / distance;
            let last = (max - origin) / distance;
            entry = entry.max(first.min(last));
            exit = exit.min(first.max(last));
        }
    }
    (entry <= exit).then(|| egui::lerp(start.y..=end.y, exit))
}

#[derive(Default)]
pub(super) struct StepIndex {
    sources: HashMap<Id, HashMap<(Id, u32), BeatStep>>,
    #[cfg(test)]
    pub builds: usize,
}

impl StepIndex {
    pub fn retain(&mut self, assets: impl Iterator<Item = Id>) {
        let assets: std::collections::HashSet<_> = assets.collect();
        self.sources.retain(|id, _| assets.contains(id));
    }

    pub fn prepare(&mut self, asset: Id, pattern: &BeatPattern) {
        if let std::collections::hash_map::Entry::Vacant(entry) = self.sources.entry(asset) {
            entry.insert(
                pattern
                    .steps
                    .iter()
                    .map(|step| ((step.subtrack_id, step.start_tick), step.clone()))
                    .collect(),
            );
            #[cfg(test)]
            {
                self.builds += 1;
            }
        }
    }

    pub fn get(&self, asset: Id, row: Id, tick: u32) -> Option<&BeatStep> {
        self.sources.get(&asset)?.get(&(row, tick))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn visible_slots_match_intersections_with_trimmed_stretched_and_repeated_clocks() {
        for origin in [-1000, 0, 3000] {
            for scale in [0.125, 1.0, 1.333, 8.0] {
                let boundary = |slot| origin + (f64::from(slot) * 120.5 * scale).round() as i128;
                for visible in [
                    -2000..-1000,
                    -10..1,
                    0..300,
                    500..1500,
                    1_000_000..1_000_010,
                ] {
                    let expected: Vec<_> = (0..512)
                        .filter(|slot| {
                            boundary(slot + 1) > visible.start && boundary(*slot) < visible.end
                        })
                        .collect();
                    assert_eq!(
                        visible_slots(512, visible, boundary).collect::<Vec<_>>(),
                        expected
                    );
                }
            }
        }
    }
}
