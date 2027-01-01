//! Tempo point values and the shared transport-style vertical gesture.
use super::*;

pub(super) struct TempoGesture {
    pub copy_id: Option<Id>,
    pub initial_bpm: f32,
    pub bpm: f32,
    pub previous_y: f32,
    pub range: (f32, f32),
    pub value: musical_time::TempoValueDrag,
    pub direction: daw_unit_ui::drag::AxisLock,
}
impl TempoGesture {
    pub fn apply(&self, events: &mut Vec<TempoEvent>, id: Id, frame: u64) {
        if let Some(copy_id) = self.copy_id {
            events.push(TempoEvent {
                id: copy_id,
                start_frame: frame,
                bpm: self.bpm,
            });
        } else if let Some(event) = events.iter_mut().find(|event| event.id == id) {
            event.start_frame = frame;
            event.bpm = self.bpm;
        }
    }
}
pub(super) fn value_range(events: &[TempoEvent]) -> (f32, f32) {
    let low = events.iter().map(|e| e.bpm).fold(f32::MAX, f32::min);
    let high = events.iter().map(|e| e.bpm).fold(0.0, f32::max);
    let padding = ((high - low) * 0.1).max(10.0);
    ((low - padding).max(0.01), (high + padding).min(f32::MAX))
}

pub(super) fn label_centers(events: &[TempoEvent], heights: &[f32], lane: Rect) -> Vec<f32> {
    let top = lane.top() + 8.0;
    let bottom = lane.bottom() - 8.0;
    let gap = 14.0;
    let mut centers: Vec<_> = heights.iter().map(|y| y.clamp(top, bottom)).collect();
    let mut start = 0;
    for group in events.chunk_by(|a, b| a.start_frame == b.start_frame) {
        let end = start + group.len();
        if group.len() > 1 {
            let mut order: Vec<_> = (start..end).collect();
            order.sort_by(|&a, &b| heights[a].total_cmp(&heights[b]));
            let mut next = top;
            for (index, &point) in order.iter().enumerate() {
                let last = bottom - (order.len() - index - 1) as f32 * gap;
                centers[point] = heights[point].max(next).min(last);
                next = centers[point] + gap;
            }
        }
        start = end;
    }
    centers
}
impl DawUi {
    pub(super) fn arrangement_tempos(&self) -> Vec<TempoEvent> {
        let mut events = self
            .arrangement
            .pending_tempo_points
            .clone()
            .unwrap_or_else(|| self.session.project.tempo_events());
        if let Some(drag) = &self.arrangement.drag
            && let Some(tempo) = &drag.tempo
        {
            tempo.apply(&mut events, drag.item.id, drag.frame);
        }
        events.sort_by_key(|event| event.start_frame);
        events
    }
    pub(super) fn add_tempo_point(&mut self, item: Item) {
        let mut events = self.session.project.tempo_events();
        let event = if let Some(event) = events.iter().rfind(|e| e.start_frame == item.frame) {
            *event
        } else {
            let bpm = self
                .session
                .project
                .musical_clock()
                .map_or(self.session.project.tempo_bpm, |clock| {
                    clock.tempo_at(item.frame)
                });
            let event = TempoEvent {
                id: item.id,
                start_frame: item.frame,
                bpm,
            };
            events.push(event);
            self.edit(Edit::SetTempoEvents { events });
            event
        };
        unit_selection::select(
            &mut self.arrangement.selection,
            (Kind::Tempo, event.id),
            false,
        );
        self.arrangement.selected = Some(Item {
            id: event.id,
            frame: event.start_frame,
            label: format!("{} BPM", event.bpm),
            ..item
        });
    }
}
