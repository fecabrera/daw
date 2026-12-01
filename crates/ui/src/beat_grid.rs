//! Presentation lookup for immutable beat sources; hidden hits remain indexed.
use daw_core::{BeatPattern, BeatStep, Id};
use egui::{Event, PointerButton, Pos2, Rect};
use std::collections::{HashMap, HashSet};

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

/// A visible cell in the selected full source pattern.
pub(super) struct Cell {
    pub tick: u32,
    pub start_frame: u64,
    pub end_frame: u64,
    pub step_ticks: u32,
}

pub(super) struct StrokeTile {
    pub row: Id,
    pub tick: u32,
    pub bounds: Rect,
    pub on: bool,
}

/// A gesture holds only changed cells until it can replace the source in one edit.
pub(super) struct StepStroke {
    pub clip: Id,
    pub revision: u64,
    pub view: super::ViewMode,
    pub audition_row: Option<Id>,
    changed: HashSet<(Id, u32)>,
    previous: Option<Pos2>,
}

impl StepStroke {
    pub fn new(
        clip: Id,
        revision: u64,
        view: super::ViewMode,
        tile: &StrokeTile,
        origin: Pos2,
    ) -> Self {
        Self {
            clip,
            revision,
            view,
            audition_row: (!tile.on).then_some(tile.row),
            changed: HashSet::from([(tile.row, tile.tick)]),
            previous: Some(origin),
        }
    }

    pub fn contains(&self, row: Id, tick: u32) -> bool {
        self.changed.contains(&(row, tick))
    }

    /// Consume pointer samples in order, including the position of the release.
    pub fn trace(&mut self, ui: &egui::Ui, tiles: &[StrokeTile], started: bool) -> bool {
        let count = self.changed.len();
        let released = ui.input(|input| {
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
                        self.previous = None;
                        continue;
                    }
                    _ => continue,
                };
                let previous = self.previous.replace(point).unwrap_or(point);
                for tile in tiles {
                    if crosses_tile(previous, point, tile.bounds)
                        && self.changed.insert((tile.row, tile.tick))
                        && !tile.on
                    {
                        self.audition_row.get_or_insert(tile.row);
                    }
                }
                if released {
                    return true;
                }
            }
            false
        });
        if started || self.changed.len() != count {
            ui.ctx().request_repaint();
        }
        released
    }

    pub fn apply(self, mut pattern: BeatPattern) -> BeatPattern {
        let mut changed = self.changed;
        // Remove existing hits at crossed positions. The remaining positions were empty.
        pattern
            .steps
            .retain(|step| !changed.remove(&(step.subtrack_id, step.start_tick)));
        pattern
            .steps
            .extend(changed.into_iter().map(|(row, tick)| BeatStep {
                id: Id::new_v4(),
                subtrack_id: row,
                start_tick: tick,
                velocity: 100,
            }));
        pattern
            .steps
            .sort_unstable_by_key(|step| (step.start_tick, step.subtrack_id, step.id));
        pattern
    }
}

fn crosses_tile(start: Pos2, end: Pos2, bounds: Rect) -> bool {
    if !bounds.intersects(Rect::from_two_pos(start, end)) {
        return false;
    }
    if bounds.contains(start) || bounds.contains(end) {
        return true;
    }
    let direction = (end - start).normalized();
    bounds.intersects_ray(start, direction) && bounds.intersects_ray(end, -direction)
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
