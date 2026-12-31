use daw_core::TimeSignature;

pub(super) fn snap_bypassed(ui: &egui::Ui) -> bool {
    ui.input(|input| input.modifiers.shift)
}

#[cfg(test)]
pub fn position(frame: u64, tempo_bpm: f32) -> (u64, u64) {
    position_at_rate(frame, tempo_bpm, daw_core::SAMPLE_RATE)
}

#[cfg(test)]
pub fn position_at_rate(frame: u64, tempo_bpm: f32, sample_rate_hz: u32) -> (u64, u64) {
    position_at_rate_in_meter(frame, tempo_bpm, sample_rate_hz, TimeSignature::default())
}

pub fn position_at_rate_in_meter(
    frame: u64,
    tempo_bpm: f32,
    sample_rate_hz: u32,
    signature: TimeSignature,
) -> (u64, u64) {
    let beat = (frame as f64 / signature.frames_per_beat(sample_rate_hz, f64::from(tempo_bpm)))
        .floor() as u64;
    let count = u64::from(signature.numerator);
    (beat / count + 1, beat % count + 1)
}

#[cfg(test)]
pub fn monitor(frame: u64, tempo_bpm: f32) -> String {
    monitor_at_rate(frame, tempo_bpm, daw_core::SAMPLE_RATE)
}

#[cfg(test)]
pub fn monitor_at_rate(frame: u64, tempo_bpm: f32, sample_rate_hz: u32) -> String {
    monitor_at_rate_in_meter(frame, tempo_bpm, sample_rate_hz, TimeSignature::default())
}

pub fn monitor_at_rate_in_meter(
    frame: u64,
    tempo_bpm: f32,
    sample_rate_hz: u32,
    signature: TimeSignature,
) -> String {
    let (bar, beat) = position_at_rate_in_meter(frame, tempo_bpm, sample_rate_hz, signature);
    format!("{bar:04}.{beat:02}")
}

/// Completed bars/beats of a duration. Allow half a sample of tick/frame rounding.
#[cfg(test)]
pub fn duration_monitor_at_rate(frame: u64, tempo_bpm: f32, sample_rate_hz: u32) -> String {
    duration_monitor_at_rate_in_meter(frame, tempo_bpm, sample_rate_hz, TimeSignature::default())
}

pub fn duration_monitor_at_rate_in_meter(
    frame: u64,
    tempo_bpm: f32,
    sample_rate_hz: u32,
    signature: TimeSignature,
) -> String {
    let beats = ((frame as f64 + 0.5)
        / signature.frames_per_beat(sample_rate_hz, f64::from(tempo_bpm)))
    .floor() as u64;
    let count = u64::from(signature.numerator);
    format!("{:04}.{:02}", beats / count, beats % count)
}

#[cfg(test)]
pub fn shift(frame: u64, tempo_bpm: f32, beats: i64) -> u64 {
    shift_at_rate(frame, tempo_bpm, beats, daw_core::SAMPLE_RATE)
}

#[cfg(test)]
pub fn shift_at_rate(frame: u64, tempo_bpm: f32, beats: i64, sample_rate_hz: u32) -> u64 {
    shift_at_rate_in_meter(
        frame,
        tempo_bpm,
        beats,
        sample_rate_hz,
        TimeSignature::default(),
    )
}

pub fn shift_at_rate_in_meter(
    frame: u64,
    tempo_bpm: f32,
    beats: i64,
    sample_rate_hz: u32,
    signature: TimeSignature,
) -> u64 {
    if beats == 0 {
        return frame;
    }
    let frames_per_beat = signature.frames_per_beat(sample_rate_hz, f64::from(tempo_bpm));
    // The next sample must not fall just before a fractional beat boundary.
    (frame as f64 + beats as f64 * frames_per_beat)
        .max(0.0)
        .ceil() as u64
}

pub fn size_boundaries(frame: u64, anchor: u64, length: u64) -> impl Iterator<Item = u64> {
    let length = i128::from(length.max(1));
    let index = (i128::from(frame) - i128::from(anchor)).div_euclid(length);
    [index, index + 1]
        .into_iter()
        .filter_map(move |index| u64::try_from(i128::from(anchor) + index * length).ok())
}

pub struct Timeline {
    clock: Option<std::sync::Arc<daw_core::MusicalClock>>,
    signature: TimeSignature,
    sample_rate_hz: u32,
    beats_per_second: f64,
    pixels_per_beat: f64,
    scroll_beats: f64,
}

pub struct Tick {
    pub x: f32,
    pub beat: f64,
    pub bar: bool,
    pub whole_beat: bool,
    pub label: Option<String>,
}

impl Timeline {
    #[cfg(test)]
    pub fn new(tempo_bpm: f32, pixels_per_second: f32, scroll_seconds: f64) -> Self {
        Self::at_sample_rate(
            tempo_bpm,
            pixels_per_second,
            scroll_seconds,
            daw_core::SAMPLE_RATE,
        )
    }

    pub fn at_sample_rate(
        tempo_bpm: f32,
        pixels_per_second: f32,
        scroll_seconds: f64,
        sample_rate_hz: u32,
    ) -> Self {
        let beats_per_second = f64::from(tempo_bpm) / 60.0;
        Self {
            clock: None,
            signature: TimeSignature::default(),
            sample_rate_hz,
            beats_per_second,
            pixels_per_beat: f64::from(pixels_per_second) / beats_per_second,
            scroll_beats: scroll_seconds * beats_per_second,
        }
    }

    pub fn with_clock(mut self, clock: std::sync::Arc<daw_core::MusicalClock>) -> Self {
        if !clock.is_constant() {
            self.clock = Some(clock);
        }
        self
    }
    pub fn with_time_signature(mut self, signature: TimeSignature) -> Self {
        let ratio = f64::from(signature.denominator) / f64::from(self.signature.denominator);
        self.signature = signature;
        self.beats_per_second *= ratio;
        self.pixels_per_beat /= ratio;
        self.scroll_beats *= ratio;
        self
    }

    pub fn beats(&self, frame: u64) -> f64 {
        (frame as f64 / f64::from(self.sample_rate_hz)) * self.beats_per_second
    }

    pub fn frame_delta(&self, pixels: f64) -> i128 {
        (pixels / self.pixels_per_beat / self.beats_per_second * f64::from(self.sample_rate_hz))
            .round() as i128
    }

    pub fn frame_at_pixel(&self, pixel: f64) -> i128 {
        ((pixel / self.pixels_per_beat + self.scroll_beats) / self.beats_per_second
            * f64::from(self.sample_rate_hz))
        .round() as i128
    }

    pub fn pixels_for_frames(&self, frames: i128) -> f64 {
        frames as f64 / f64::from(self.sample_rate_hz)
            * self.beats_per_second
            * self.pixels_per_beat
    }

    pub fn pixel_at_frame(&self, frame: u64) -> f64 {
        (self.beats(frame) - self.scroll_beats) * self.pixels_per_beat
    }

    pub(super) fn tempo_at(&self, frame: u64) -> f32 {
        self.clock.as_ref().map_or(
            (240.0 * self.beats_per_second / f64::from(self.signature.denominator)) as f32,
            |clock| clock.tempo_at(frame),
        )
    }

    /// Clamp first. Shift and a clamped request retain the bounded position.
    pub fn snap_bounded(
        &self,
        raw: i128,
        limits: std::ops::RangeInclusive<u64>,
        anchors: impl IntoIterator<Item = u64>,
        bypass: bool,
    ) -> u64 {
        let frame = raw.clamp(i128::from(*limits.start()), i128::from(*limits.end())) as u64;
        if bypass || raw != i128::from(frame) {
            frame
        } else {
            self.snap(frame, limits, anchors)
        }
    }

    pub(super) fn visible_step(&self) -> f64 {
        2.0_f64
            .powf((10.0 / self.pixels_per_beat).log2().ceil())
            .max(1.0 / 16.0)
    }

    fn snap_radius(&self) -> f64 {
        6.0 / self.pixels_per_beat / self.beats_per_second * f64::from(self.sample_rate_hz)
    }

    fn grid_spacings(&self) -> [f64; 3] {
        let step = self.visible_step();
        [self.bar_step(step), step.max(1.0), step]
    }

    fn mapped_spacings(&self, frame: u64, clock: &daw_core::MusicalClock) -> [f64; 3] {
        let sig = clock.signature_at(frame);
        let beat = 4.0 / f64::from(sig.denominator);
        let pixels = (self.pixels_per_beat * self.beats_per_second * 60.0
            / f64::from(clock.tempo_at(frame))
            * beat)
            .max(0.001);
        let step = 2_f64.powf((10.0 / pixels).log2().ceil()).max(1.0 / 16.0);
        [
            daw_core::MusicalClock::bar_quarters(sig)
                * 2_f64.powf((step / f64::from(sig.numerator)).log2().ceil().max(0.0)),
            step.max(1.0) * beat,
            step * beat,
        ]
    }
    fn grid_target(
        &self,
        frame: u64,
        limits: std::ops::RangeInclusive<u64>,
        spacing: f64,
    ) -> Option<u64> {
        if let Some(clock) = &self.clock {
            let origin = clock.meter_origin_quarter(frame);
            let priority = self
                .grid_spacings()
                .iter()
                .position(|s| *s == spacing)
                .unwrap_or(2);
            let spacing = self.mapped_spacings(frame, clock)[priority];
            let index = ((clock.quarter_at(frame) - origin) / spacing).floor();
            let mut candidates: Vec<_> = [index, index + 1.0]
                .into_iter()
                .filter_map(|i| clock.ceil_frame_at_quarter(origin + i * spacing).ok())
                .collect();
            if let Some(next) = clock.next_signature_frame(frame) {
                candidates.push(next);
            }
            return self.snap_anchor(frame, limits, candidates);
        }
        let index = (self.beats(frame) / spacing).floor();
        self.snap_anchor(
            frame,
            limits,
            [index, index + 1.0]
                .into_iter()
                .filter(|index| *index >= 0.0)
                // Ceil prevents fractional beat boundaries landing in the previous beat.
                .map(|index| {
                    (index * spacing / self.beats_per_second * f64::from(self.sample_rate_hz))
                        .ceil() as u64
                }),
        )
    }

    pub fn snap_anchor(
        &self,
        frame: u64,
        limits: std::ops::RangeInclusive<u64>,
        anchors: impl IntoIterator<Item = u64>,
    ) -> Option<u64> {
        anchors
            .into_iter()
            .filter(|candidate| {
                limits.contains(candidate) && candidate.abs_diff(frame) as f64 <= self.snap_radius()
            })
            .min_by_key(|candidate| candidate.abs_diff(frame))
    }

    /// Nearby visible musical lines take precedence over source/clip boundaries.
    pub fn snap(
        &self,
        frame: u64,
        limits: std::ops::RangeInclusive<u64>,
        anchors: impl IntoIterator<Item = u64>,
    ) -> u64 {
        for spacing in self.grid_spacings() {
            if let Some(candidate) = self.grid_target(frame, limits.clone(), spacing) {
                return candidate;
            }
        }
        self.snap_anchor(frame, limits, anchors).unwrap_or(frame)
    }

    /// Snap every group edge by grid priority, then nearest destination boundary.
    pub fn snap_group_delta(&self, delta: i128, ranges: &[(u64, u64, Vec<u64>)]) -> i128 {
        let minimum = -i128::from(ranges.iter().map(|range| range.0).min().unwrap_or(0));
        let maximum = ranges
            .iter()
            .map(|range| i128::from(u64::MAX) - i128::from(range.0) - i128::from(range.1))
            .min()
            .unwrap_or(0);
        let delta = delta.clamp(minimum, maximum);
        let candidates = |spacing: Option<f64>| {
            ranges
                .iter()
                .flat_map(|(start, length, anchors)| {
                    [*start, start + length]
                        .into_iter()
                        .filter_map(move |edge| {
                            let frame = (i128::from(edge) + delta) as u64;
                            let limits = (i128::from(edge) + minimum) as u64
                                ..=(i128::from(edge) + maximum) as u64;
                            let target = if let Some(spacing) = spacing {
                                self.grid_target(frame, limits, spacing)
                            } else {
                                self.snap_anchor(frame, limits, anchors.iter().copied())
                            };
                            target.map(|target| i128::from(target) - i128::from(edge))
                        })
                })
                .min_by_key(|candidate| candidate.abs_diff(delta))
        };
        for spacing in self.grid_spacings() {
            if let Some(delta) = candidates(Some(spacing)) {
                return delta;
            }
        }
        candidates(None).unwrap_or(delta)
    }

    /// Snap either edge without changing length. Compare both edges at each grid priority.
    pub fn snap_range(
        &self,
        start: u64,
        length: u64,
        anchors: impl IntoIterator<Item = u64>,
    ) -> u64 {
        let maximum = u64::MAX - length;
        let start = start.min(maximum);
        for spacing in self.grid_spacings() {
            let left = self.grid_target(start, 0..=maximum, spacing);
            let right = self
                .grid_target(start + length, length..=u64::MAX, spacing)
                .map(|end| end - length);
            if let Some(candidate) = [left, right]
                .into_iter()
                .flatten()
                .min_by_key(|candidate| candidate.abs_diff(start))
            {
                return candidate;
            }
        }
        self.snap_anchor(
            start,
            0..=maximum,
            anchors
                .into_iter()
                .flat_map(|edge| [Some(edge), edge.checked_sub(length)].into_iter().flatten()),
        )
        .unwrap_or(start)
    }

    /// Shared bar/beat/subdivision lines for arrangement, piano roll, and sample previews.
    pub fn paint_grid(&self, painter: &egui::Painter, rect: egui::Rect) {
        self.paint_grid_with_palette(painter, rect, crate::theme::palette(painter.ctx()));
    }

    pub fn paint_grid_with_palette(
        &self,
        painter: &egui::Painter,
        rect: egui::Rect,
        palette: crate::theme::Palette,
    ) {
        use egui::{Pos2, Stroke};
        for tick in self.ticks(rect.width()) {
            let x = rect.left() + tick.x;
            if x < rect.left() || x > rect.right() {
                continue;
            }
            let color = if tick.bar {
                palette.border
            } else if tick.whole_beat {
                palette.grid
            } else {
                palette.grid_subdivision
            };
            painter.line_segment(
                [Pos2::new(x, rect.top()), Pos2::new(x, rect.bottom())],
                Stroke::new(1.0_f32, color),
            );
        }
    }

    /// Shared ruler ticks and labels; callers own selection painting and interaction.
    pub fn paint_ruler_ticks(
        &self,
        painter: &egui::Painter,
        rect: egui::Rect,
        labels: egui::Rect,
        selection: [u64; 2],
        enabled: bool,
        timeline_style: bool,
    ) {
        use egui::{Pos2, Stroke};
        let palette = crate::theme::palette(painter.ctx());
        let ticks = egui::Rect::from_min_max(labels.left_bottom(), rect.max);
        let loop_fill = crate::theme::ruler_loop_colors(painter.ctx(), enabled).0;
        let selection_rect = egui::Rect::from_min_max(
            Pos2::new(
                rect.left() + self.pixel_at_frame(selection[0]) as f32,
                labels.top(),
            ),
            Pos2::new(
                rect.left() + self.pixel_at_frame(selection[1]) as f32,
                labels.bottom(),
            ),
        );
        painter.line_segment(
            [ticks.left_top(), ticks.right_top()],
            Stroke::new(1.0_f32, palette.border),
        );
        for tick in self.ticks(rect.width()) {
            let x = rect.left() + tick.x;
            if x < rect.left() || x > rect.right() {
                continue;
            }
            let top = if tick.bar {
                rect.top()
            } else if tick.whole_beat {
                ticks.top()
            } else if tick.beat.fract() == 0.5 {
                ticks.bottom() - 8.0
            } else {
                ticks.bottom() - 5.0
            };
            let line_color = if !timeline_style {
                palette.secondary
            } else if tick.bar {
                palette.border
            } else if tick.whole_beat {
                palette.grid
            } else {
                palette.grid_subdivision
            };
            painter.line_segment(
                [Pos2::new(x, top), Pos2::new(x, ticks.bottom())],
                Stroke::new(1.0_f32, line_color),
            );
            if let Some(label) = tick.label {
                let position = Pos2::new(
                    x + if timeline_style { 7.0 } else { 3.0 },
                    labels.center().y,
                );
                let font = egui::FontId::proportional(11.0);
                let outside = if timeline_style {
                    palette.secondary
                } else {
                    palette.text
                };
                let inside = if timeline_style {
                    if enabled { palette.text } else { outside }
                } else if enabled {
                    crate::theme::contrast_color(loop_fill)
                } else if painter.ctx().theme() == egui::Theme::Dark {
                    crate::theme::CLIP_TEXT
                } else {
                    outside
                };
                let galley = painter.layout_no_wrap(label.clone(), font.clone(), outside);
                let bounds = egui::Rect::from_min_size(
                    position - egui::vec2(0.0, galley.size().y * 0.5),
                    galley.size(),
                );
                let selected = bounds.intersect(selection_rect);
                if !selected.is_positive() || inside == outside {
                    painter.text(position, egui::Align2::LEFT_CENTER, label, font, outside);
                } else {
                    // Color the glyphs by their actual background, not the tick's beat.
                    // Frame rounding can place a loop end just after a tick, while its
                    // inset label is outside. Partial labels must also keep their contrast.
                    let left = egui::Rect::from_min_max(
                        bounds.min,
                        Pos2::new(selected.left(), bounds.bottom()),
                    );
                    let right = egui::Rect::from_min_max(
                        Pos2::new(selected.right(), bounds.top()),
                        bounds.max,
                    );
                    for (clip, color) in [(left, outside), (selected, inside), (right, outside)] {
                        if clip.is_positive() {
                            painter.with_clip_rect(clip).text(
                                position,
                                egui::Align2::LEFT_CENTER,
                                label.clone(),
                                font.clone(),
                                color,
                            );
                        }
                    }
                }
            }
        }
    }

    fn bar_step(&self, minimum: f64) -> f64 {
        let count = f64::from(self.signature.numerator);
        count * 2.0_f64.powf((minimum / count).log2().ceil().max(0.0))
    }

    pub fn ticks(&self, width: f32) -> impl Iterator<Item = Tick> + '_ {
        if let Some(clock) = &self.clock {
            return self.mapped_ticks(width, clock).into_iter();
        }
        let step = self.visible_step();
        let label_step = 2.0_f64
            .powf((80.0 / self.pixels_per_beat).log2().ceil())
            .max(1.0);
        let bar_step = self.bar_step(step);
        let bar_labels = self.bar_step(label_step);
        let beats_per_bar = f64::from(self.signature.numerator);
        // Include exact bar boundaries even when an odd meter is not divisible
        // by the visible power-of-two subdivisions. Both sequences are bounded.
        let mut beats = Vec::new();
        for spacing in [step, bar_step] {
            let first = (self.scroll_beats / spacing).floor();
            let count = (f64::from(width) / (spacing * self.pixels_per_beat)).ceil() as usize + 2;
            beats.extend((0..count).map(|index| (first + index as f64) * spacing));
        }
        beats.sort_by(f64::total_cmp);
        beats.dedup();
        beats
            .into_iter()
            .filter_map(move |beat| {
                let x = (beat - self.scroll_beats) * self.pixels_per_beat;
                if beat < 0.0 || x < 0.0 || x > f64::from(width) {
                    return None;
                }
                let whole_beat = beat.fract() == 0.0;
                let bar = whole_beat && beat % beats_per_bar == 0.0;
                let label = if label_step >= beats_per_bar {
                    (bar && beat % bar_labels == 0.0).then(|| {
                        format!("{}", beat as u64 / u64::from(self.signature.numerator) + 1)
                    })
                } else if whole_beat
                    && beat % beats_per_bar % label_step == 0.0
                    && (bar || beat % beats_per_bar + label_step <= beats_per_bar)
                {
                    Some(format!(
                        "{}.{}",
                        beat as u64 / u64::from(self.signature.numerator) + 1,
                        beat as u64 % u64::from(self.signature.numerator) + 1
                    ))
                } else {
                    None
                };
                Some(Tick {
                    x: x as f32,
                    beat,
                    bar,
                    whole_beat,
                    label,
                })
            })
            .collect::<Vec<_>>()
            .into_iter()
    }
    fn mapped_ticks(&self, width: f32, clock: &daw_core::MusicalClock) -> Vec<Tick> {
        let start = self.frame_at_pixel(0.0).max(0) as u64;
        let end = self
            .frame_at_pixel(f64::from(width))
            .clamp(0, i128::from(u64::MAX)) as u64;
        let mut segment = start;
        let mut ticks = Vec::new();
        loop {
            let next = clock
                .next_signature_frame(segment)
                .unwrap_or(u64::MAX)
                .min(clock.next_tempo_frame(segment).unwrap_or(u64::MAX));
            let stop = next.min(end);
            let sig = clock.signature_at(segment);
            let origin = clock.meter_origin_quarter(segment);
            let beat_q = 4.0 / f64::from(sig.denominator);
            let pixels_per_beat = self
                .pixels_for_frames(
                    (60.0 * f64::from(self.sample_rate_hz) / f64::from(clock.tempo_at(segment))
                        * beat_q)
                        .round() as i128,
                )
                .max(0.001);
            let spacings = self.mapped_spacings(segment, clock);
            for spacing in [spacings[2], spacings[0]] {
                // A rounded event frame can sit just after the musical boundary
                // whose ceil-frame is this same sample. Include that candidate
                // and decide ownership in frames, rather than skipping its index.
                let first = ((clock.quarter_at(segment) - origin) / spacing)
                    .floor()
                    .max(0.0);
                let count = (((clock.quarter_at(stop) - origin) / spacing).floor() - first + 1.0)
                    .clamp(0.0, 20000.0) as usize;
                for i in 0..count {
                    let q = origin + (first + i as f64) * spacing;
                    let Ok(frame) = clock.ceil_frame_at_quarter(q) else {
                        continue;
                    };
                    if frame < segment || frame > end || frame >= next {
                        continue;
                    }
                    let beat = (q - origin) / beat_q;
                    let whole_beat = (beat - beat.round()).abs() < 1e-7;
                    let bar = whole_beat
                        && (beat.round() as u64).is_multiple_of(u64::from(sig.numerator));
                    let (number, part) = clock.position(frame);
                    let label = if bar {
                        Some(number.to_string())
                    } else if whole_beat && pixels_per_beat >= 80.0 {
                        Some(format!("{number}.{part}"))
                    } else {
                        None
                    };
                    ticks.push(Tick {
                        x: self.pixel_at_frame(frame) as f32,
                        beat,
                        bar,
                        whole_beat,
                        label,
                    });
                }
            }
            if next > end || next == u64::MAX {
                break;
            }
            segment = next;
        }
        ticks.sort_by(|a, b| a.x.total_cmp(&b.x));
        ticks.dedup_by(|a, b| (a.x - b.x).abs() < 0.01);
        let mut previous_label = f32::NEG_INFINITY;
        for tick in &mut ticks {
            if tick.label.is_some() {
                if tick.x - previous_label < 80.0 {
                    tick.label = None;
                } else {
                    previous_label = tick.x;
                }
            }
        }
        ticks
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use daw_core::frames;

    #[test]
    fn meters_change_bars_and_grid_without_changing_frame_geometry() {
        for rate in daw_core::SAMPLE_RATES {
            for signature in [
                TimeSignature {
                    numerator: 3,
                    denominator: 4,
                },
                TimeSignature {
                    numerator: 6,
                    denominator: 8,
                },
                TimeSignature {
                    numerator: 7,
                    denominator: 8,
                },
                TimeSignature {
                    numerator: 2,
                    denominator: 3,
                },
            ] {
                let period = signature.frames_per_beat(rate, 120.0);
                let bar = (period * f64::from(signature.numerator)).ceil() as u64;
                assert_eq!(
                    monitor_at_rate_in_meter(bar, 120.0, rate, signature),
                    "0002.01"
                );
                assert_eq!(
                    duration_monitor_at_rate_in_meter(bar, 120.0, rate, signature),
                    "0001.00"
                );
                assert_eq!(
                    shift_at_rate_in_meter(
                        0,
                        120.0,
                        i64::from(signature.numerator),
                        rate,
                        signature
                    ),
                    bar
                );
                for zoom in [2.0, 37.0, 200.0] {
                    let clock = Timeline::at_sample_rate(120.0, zoom, 0.0, rate)
                        .with_time_signature(signature);
                    let original = Timeline::at_sample_rate(120.0, zoom, 0.0, rate);
                    assert!(
                        (clock.pixel_at_frame(bar) - original.pixel_at_frame(bar)).abs() < 1e-8
                    );
                    assert_eq!(clock.frame_at_pixel(123.0), original.frame_at_pixel(123.0));
                    let ticks: Vec<_> = clock.ticks(1000.0).collect();
                    assert!(ticks.iter().any(|t| t.bar));
                    for tick in ticks.iter().filter(|t| t.bar) {
                        assert_eq!(tick.beat % f64::from(signature.numerator), 0.0);
                    }
                    let labels: Vec<_> = ticks.iter().filter(|t| t.label.is_some()).collect();
                    for pair in labels.windows(2) {
                        assert!(pair[1].x - pair[0].x >= 79.9);
                    }
                    let target =
                        clock.grid_target(bar, 0..=u64::MAX, f64::from(signature.numerator));
                    assert_eq!(target, Some(bar));
                }
            }
        }
    }

    #[test]
    fn duration_monitor_counts_from_zero_and_accepts_rounded_musical_boundaries() {
        for rate in [44_100, 48_000, 88_200, 96_000, 176_400, 192_000] {
            for tempo in [120.0, 123.0, 123.5] {
                let frame =
                    |beats: f64| (beats * f64::from(rate) * 60.0 / f64::from(tempo)).round() as u64;
                assert_eq!(duration_monitor_at_rate(0, tempo, rate), "0000.00");
                assert_eq!(duration_monitor_at_rate(frame(2.0), tempo, rate), "0000.02");
                assert_eq!(duration_monitor_at_rate(frame(4.0), tempo, rate), "0001.00");
                assert_eq!(duration_monitor_at_rate(frame(6.0), tempo, rate), "0001.02");
                assert_eq!(
                    duration_monitor_at_rate(frame(4.0) - 1, tempo, rate),
                    "0000.03"
                );
            }
        }
    }

    #[test]
    fn bounded_grid_snap_shares_bypass_radius_and_scrolled_pixel_coordinates() {
        for rate in [44_100, 48_000, 96_000] {
            let timeline = Timeline::at_sample_rate(120.0, 240.0, 0.25, rate);
            let frame = |seconds: f64| (seconds * f64::from(rate)).round() as u64;
            let raw = frame(0.515);
            assert_eq!(
                timeline.snap_bounded(i128::from(raw), 0..=u64::MAX, [], false),
                frame(0.5)
            );
            assert_eq!(
                timeline.snap_bounded(i128::from(raw), 0..=u64::MAX, [], true),
                raw
            );
            // Between visible lines, movement stays free outside the six-point radius.
            let between = frame(0.53125);
            assert_eq!(
                timeline.snap_bounded(i128::from(between), 0..=u64::MAX, [], false),
                between
            );
            let limit = frame(0.514);
            assert_eq!(
                timeline.snap_bounded(i128::from(raw), 0..=limit, [], false),
                limit
            );
            assert_eq!(timeline.snap_bounded(-10, 0..=u64::MAX, [], false), 0);
            let pixel = timeline.pixel_at_frame(raw);
            assert_eq!(timeline.frame_at_pixel(pixel), i128::from(raw));
            let delta = timeline.frame_delta(17.0);
            assert!((timeline.pixels_for_frames(delta) - 17.0).abs() < 0.01);
        }
    }

    #[test]
    fn selected_processing_rate_preserves_musical_positions_and_snap_geometry() {
        for rate in daw_core::SAMPLE_RATES {
            let frame = |seconds: f64| (seconds * f64::from(rate)).round() as u64;
            let timeline = Timeline::at_sample_rate(120.0, 70.0, 0.0, rate);
            assert_eq!(monitor_at_rate(frame(2.0), 120.0, rate), "0002.01");
            assert_eq!(shift_at_rate(0, 120.0, 4, rate), frame(2.0));
            assert_eq!(timeline.beats(frame(2.0)), 4.0);
            for (raw, expected) in [(2.03, 2.0), (2.53, 2.5), (2.28, 2.25)] {
                assert_eq!(timeline.snap(frame(raw), 0..=u64::MAX, []), frame(expected));
            }
            assert_eq!(
                timeline.snap_range(frame(1.49), frame(0.51), []),
                frame(1.49)
            );
        }
    }

    #[test]
    fn monitor_counts_beats_and_bars_from_one_at_the_project_tempo() {
        assert_eq!(monitor(0, 120.0), "0001.01");
        assert_eq!(monitor(23_999, 120.0), "0001.01");
        assert_eq!(monitor(24_000, 120.0), "0001.02");
        assert_eq!(monitor(95_999, 120.0), "0001.04");
        assert_eq!(monitor(96_000, 120.0), "0002.01");
        assert_eq!(monitor(frames(2.0), 60.0), "0001.03");
        assert_eq!(monitor(frames(8.0), 90.0), "0004.01");
        let boundary = (48_000.0 * 60.0 / 123.5_f64).ceil() as u64;
        assert_eq!(monitor(boundary - 1, 123.5), "0001.01");
        assert_eq!(monitor(boundary, 123.5), "0001.02");
    }

    #[test]
    fn shifting_whole_beats_preserves_phase_and_crosses_fractional_boundaries() {
        for tempo in [60.0, 123.5, 127.0] {
            assert_eq!(monitor(shift(0, tempo, 1), tempo), "0001.02");
            assert_eq!(monitor(shift(0, tempo, 4), tempo), "0002.01");
            let fourth_beat = shift(0, tempo, 3);
            assert_eq!(monitor(shift(fourth_beat, tempo, 1), tempo), "0002.01");
            assert_eq!(
                monitor(shift(shift(0, tempo, 4), tempo, -1), tempo),
                "0001.04"
            );
            let phase = fourth_beat + frames(0.1);
            let advanced = shift(phase, tempo, 4);
            let returned = shift(advanced, tempo, -4);
            assert!(returned.abs_diff(phase) <= 1);
            assert_eq!(shift(phase, tempo, 0), phase);
            assert_eq!(shift(phase, tempo, -100), 0);
        }
    }
    #[test]
    fn ruler_and_grid_ticks_follow_tempo_scroll_and_zoom() {
        let timeline = Timeline::new(120.0, 70.0, 0.0);
        let ticks = timeline.ticks(500.0).collect::<Vec<_>>();
        let bar_two = ticks
            .iter()
            .find(|tick| tick.label.as_deref() == Some("2"))
            .unwrap();
        assert_eq!(bar_two.x, 140.0);
        assert!(bar_two.bar);
        assert_eq!(timeline.beats(frames(2.0)), bar_two.beat);
        let slower = Timeline::new(60.0, 70.0, 0.0);
        assert_eq!(
            slower.ticks(500.0).find(|tick| tick.beat == 4.0).unwrap().x,
            280.0
        );
        let scrolled = Timeline::new(120.0, 70.0, 1.5);
        assert_eq!(
            scrolled
                .ticks(500.0)
                .find(|tick| tick.beat == 4.0)
                .unwrap()
                .x,
            35.0
        );
        let close = Timeline::new(120.0, 300.0, 0.0);
        assert_eq!(
            close
                .ticks(500.0)
                .find(|tick| tick.beat == 1.0)
                .unwrap()
                .label
                .as_deref(),
            Some("1.2")
        );
        for tempo in [f32::MIN_POSITIVE, 60.0, 120.0, 999.0, f32::MAX] {
            for zoom in [1.0, 70.0, 3000.0] {
                let timeline = Timeline::new(tempo, zoom, 0.0);
                let ticks = timeline.ticks(1000.0).collect::<Vec<_>>();
                assert!(ticks.len() <= 102);
                assert!(ticks.iter().all(|tick| tick.x.is_finite()));
            }
        }
    }

    #[test]
    fn snapping_prioritizes_bars_beats_and_visible_subdivisions_before_anchors() {
        let timeline = Timeline::new(120.0, 70.0, 0.0);
        for (raw, expected) in [(2.03, 2.0), (2.53, 2.5), (2.28, 2.25)] {
            assert_eq!(
                timeline.snap(frames(raw), 0..=u64::MAX, [frames(raw)]),
                frames(expected)
            );
        }
        assert_eq!(
            timeline.snap(frames(2.13), 0..=u64::MAX, [frames(2.14)]),
            frames(2.14)
        );
        assert_eq!(timeline.snap(frames(2.13), 0..=u64::MAX, []), frames(2.13));
        let close = Timeline::new(120.0, 300.0, 1.5);
        assert_eq!(close.snap(frames(2.07), 0..=u64::MAX, []), frames(2.0625));
        let far = Timeline::new(120.0, 10.0, 0.0);
        assert_eq!(far.snap(frames(2.25), 0..=u64::MAX, []), frames(2.0));
        // The bar wins even when a visible subdivision is closer to the pointer.
        let dense = Timeline::new(120.0, 80.0, 0.0);
        assert_eq!(dense.snap(frames(2.075), 0..=u64::MAX, []), frames(2.0));
    }

    #[test]
    fn snap_candidates_respect_bounds_fractional_tempo_and_extreme_positions() {
        let timeline = Timeline::new(120.0, 70.0, 0.0);
        assert_eq!(
            timeline.snap(frames(2.03), frames(2.01)..=frames(2.04), [frames(2.02)]),
            frames(2.02)
        );
        let fractional = Timeline::new(123.5, 70.0, 0.0);
        let boundary = shift(0, 123.5, 4);
        assert_eq!(fractional.snap(boundary + 100, 0..=u64::MAX, []), boundary);
        assert_eq!(position(boundary, 123.5), (2, 1));
        for tempo in [f32::MIN_POSITIVE, 60.0, 120.0, 999.0, f32::MAX] {
            let timeline = Timeline::new(tempo, 70.0, 0.0);
            for frame in [0, 1, frames(3.0), u64::MAX - 1, u64::MAX] {
                assert_eq!(timeline.snap(frame, frame..=frame, []), frame);
            }
        }
    }

    #[test]
    fn size_boundaries_use_the_trimmed_base_and_remain_in_the_frame_range() {
        assert_eq!(size_boundaries(26, 3, 10).collect::<Vec<_>>(), vec![23, 33]);
        assert_eq!(size_boundaries(0, 23, 10).collect::<Vec<_>>(), vec![3]);
        assert_eq!(
            size_boundaries(u64::MAX, u64::MAX - 20, 15).collect::<Vec<_>>(),
            vec![u64::MAX - 5]
        );
        let timeline = Timeline::new(120.0, 70.0, 0.0);
        assert_eq!(
            timeline.snap_anchor(
                frames(4.251),
                frames(3.13)..=u64::MAX,
                size_boundaries(frames(4.251), frames(2.0), frames(1.13)),
            ),
            Some(frames(4.26))
        );
    }

    #[test]
    fn group_snapping_prioritizes_all_edges_and_preserves_group_bounds() {
        let timeline = Timeline::new(120.0, 70.0, 0.0);
        let ranges = [
            (frames(3.0), frames(0.7), vec![]),
            (frames(7.96), frames(0.5), vec![]),
        ];
        // The companion's bar boundary takes priority over the first clip's closer beat.
        assert_eq!(
            timeline.snap_group_delta(i128::from(frames(0.02)), &ranges),
            i128::from(frames(0.04))
        );
        let ranges = [
            (frames(2.63), frames(0.5), vec![frames(3.13)]),
            (frames(5.13), frames(0.5), vec![]),
        ];
        assert_eq!(
            timeline.snap_group_delta(i128::from(frames(0.51)), &ranges),
            i128::from(frames(0.5))
        );
        assert_eq!(
            timeline.snap_group_delta(-i128::from(frames(100.0)), &ranges),
            -i128::from(frames(2.63))
        );
        let ranges = [(0, 5, vec![]), (u64::MAX - 10, 5, vec![])];
        assert!((0..=5).contains(&timeline.snap_group_delta(100, &ranges)));
    }

    #[test]
    fn range_snapping_compares_both_edges_by_grid_priority_then_distance() {
        let timeline = Timeline::new(120.0, 70.0, 0.0);
        for (start, length, expected) in [
            (3.02, 1.13, 3.0),  // left beat
            (3.13, 1.13, 3.12), // right subdivision
            (3.26, 0.72, 3.28), // right bar beats a closer left subdivision
            (2.03, 1.98, 2.02), // nearer right bar beats the left bar
            (2.52, 1.24, 2.5),  // left beat beats a closer right subdivision
        ] {
            assert_eq!(
                timeline.snap_range(frames(start), frames(length), [frames(start)]),
                frames(expected)
            );
        }
        assert_eq!(
            timeline.snap_range(frames(3.16), frames(0.48), [frames(3.15)]),
            frames(3.15)
        );
        assert_eq!(
            timeline.snap_range(frames(1.9), frames(1.26), [frames(3.15)]),
            frames(1.89)
        );
        let fractional = Timeline::new(123.5, 70.0, 0.0);
        let bar = shift(0, 123.5, 4);
        let length = frames(1.13);
        assert_eq!(
            fractional.snap_range(bar - length + 100, length, []),
            bar - length
        );
        for length in [1, frames(1.13), u64::MAX - 1, u64::MAX] {
            assert!(timeline.snap_range(u64::MAX - length, length, []) <= u64::MAX - length);
        }
    }
}

#[cfg(test)]
mod ruler_color_tests {
    use super::*;
    use egui::{Color32, Pos2, Rect, Vec2};

    #[test]
    fn labels_follow_the_background_at_rounded_and_partial_loop_edges() {
        for theme in [egui::Theme::Dark, egui::Theme::Light] {
            for enabled in [false, true] {
                for tempo in [100.0, 123.0] {
                    for split_label in [false, true] {
                        let ctx = egui::Context::default();
                        ctx.set_theme(theme);
                        let timeline = Timeline::at_sample_rate(tempo, 50.0, 0.0, 48000);
                        let tick_x = timeline
                            .ticks(800.0)
                            .find(|t| t.label.as_deref() == Some("2"))
                            .unwrap()
                            .x;
                        let end = if split_label {
                            timeline.frame_at_pixel(f64::from(tick_x + 5.0)) as u64
                        } else {
                            (4.0 * 60.0 * 48000.0 / f64::from(tempo)).ceil() as u64 + 1
                        };
                        let edge = timeline.pixel_at_frame(end) as f32;
                        let mut output = ctx.run_ui(
                            egui::RawInput {
                                screen_rect: Some(Rect::from_min_size(
                                    Pos2::ZERO,
                                    Vec2::new(800.0, 100.0),
                                )),
                                ..Default::default()
                            },
                            |ui| {
                                timeline.paint_ruler_ticks(
                                    ui.painter(),
                                    Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 40.0)),
                                    Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 20.0)),
                                    [0, end],
                                    enabled,
                                    false,
                                );
                            },
                        );
                        output.textures_delta.clear();
                        let outside = crate::theme::palette(&ctx).text;
                        let inside = if enabled {
                            Color32::BLACK
                        } else if theme == egui::Theme::Dark {
                            crate::theme::CLIP_TEXT
                        } else {
                            outside
                        };
                        let parts: Vec<_> = output
                            .shapes
                            .iter()
                            .filter_map(|shape| {
                                if let egui::Shape::Text(text) = &shape.shape
                                    && text.galley.text() == "2"
                                {
                                    Some((shape.clip_rect, &text.galley.job.sections))
                                } else {
                                    None
                                }
                            })
                            .collect();
                        assert!(!parts.is_empty());
                        for (clip, sections) in &parts {
                            let color = if clip.right() <= edge {
                                inside
                            } else {
                                outside
                            };
                            assert!(sections.iter().all(|section| section.format.color == color));
                            if color != outside {
                                assert!(clip.right() <= edge);
                            }
                        }
                        assert!(parts.iter().any(|(clip, sections)| (!split_label
                            || inside == outside
                            || clip.left() >= edge)
                            && sections.iter().all(|s| s.format.color == outside)));
                        if split_label && inside != outside {
                            assert_eq!(parts.len(), 2);
                        } else {
                            assert_eq!(parts.len(), 1);
                        }
                    }
                }
            }
        }
    }
}

/// Shared whole-BPM drag state. Retain subpixel motion between input frames.
#[derive(Clone, Copy)]
pub(super) struct TempoValueDrag {
    raw: f64,
    value: f32,
}
impl TempoValueDrag {
    pub fn new(value: f32) -> Self {
        Self {
            raw: f64::from(value),
            value,
        }
    }
    pub fn update(&mut self, delta_y: f32, fine: bool) -> f32 {
        if delta_y != 0.0 {
            let sensitivity = if fine { 0.1 } else { 1.0 };
            self.raw =
                (self.raw - f64::from(delta_y) * sensitivity).clamp(1.0, f64::from(f32::MAX));
            self.value = self.raw.round() as f32;
        }
        self.value
    }
}

#[cfg(test)]
mod mapped_tick_boundary_tests {
    use super::*;
    use daw_core::{Edit, Id, Project, TempoEvent};
    use std::sync::Arc;

    #[test]
    fn rounded_tempo_boundaries_retain_bar_gridlines_and_ruler_labels() {
        for sample_rate_hz in daw_core::SAMPLE_RATES {
            let mut project = Project {
                sample_rate_hz,
                ..Default::default()
            };
            for (quarter, bpm) in [(4.0, 80.0), (8.0, 103.14), (12.0, 116.46)] {
                let start_frame = project
                    .musical_clock()
                    .unwrap()
                    .ceil_frame_at_quarter(quarter)
                    .unwrap();
                let mut events = project.tempo_events();
                events.push(TempoEvent {
                    id: Id::new_v4(),
                    start_frame,
                    bpm,
                });
                project.edit(Edit::SetTempoEvents { events }).unwrap();
            }
            let clock = Arc::new(project.musical_clock().unwrap());
            let timeline = Timeline::at_sample_rate(project.tempo_bpm, 70.0, 0.0, sample_rate_hz)
                .with_clock(clock.clone());
            let ticks: Vec<_> = timeline.ticks(1150.0).collect();
            for (quarter, label) in [(4.0, "2"), (8.0, "3"), (12.0, "4"), (16.0, "5")] {
                let frame = clock.ceil_frame_at_quarter(quarter).unwrap();
                let x = timeline.pixel_at_frame(frame) as f32;
                assert!(
                    ticks.iter().any(|tick| tick.bar
                        && (tick.x - x).abs() < 0.01
                        && tick.label.as_deref() == Some(label)),
                    "missing bar {label} at {sample_rate_hz} Hz"
                );
            }
            let boundary = clock.ceil_frame_at_quarter(12.0).unwrap();
            for scroll_frame in [boundary - u64::from(sample_rate_hz), boundary] {
                let timeline = Timeline::at_sample_rate(
                    project.tempo_bpm,
                    70.0,
                    scroll_frame as f64 / f64::from(sample_rate_hz),
                    sample_rate_hz,
                )
                .with_clock(clock.clone());
                let x = timeline.pixel_at_frame(boundary) as f32;
                let ticks: Vec<_> = timeline.ticks(1150.0).collect();
                assert_eq!(
                    ticks
                        .iter()
                        .filter(|tick| tick.bar && (tick.x - x).abs() < 0.01)
                        .count(),
                    1
                );
                assert!(ticks.iter().any(|tick| (tick.x-x).abs()<0.01 && tick.label.as_deref()==Some("4")));
                let ctx = egui::Context::default();
                let rect =
                    egui::Rect::from_min_size(egui::pos2(20.0, 30.0), egui::vec2(1150.0, 90.0));
                let mut output = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            egui::vec2(1280.0, 200.0),
                        )),
                        ..Default::default()
                    },
                    |ui| timeline.paint_grid(ui.painter(), rect),
                );
                output.textures_delta.clear();
                assert!(output.shapes.iter().any(|shape| matches!(&shape.shape,egui::Shape::LineSegment {points,stroke} if (points[0].x-(rect.left()+x)).abs()<0.01 && points[0].y==rect.top() && points[1].y==rect.bottom() && *stroke==egui::Stroke::new(1.0,crate::theme::palette(&ctx).border))));
            }
        }
    }
}

#[cfg(test)]
mod tempo_value_drag_tests {
    use super::TempoValueDrag;
    #[test]
    fn whole_steps_accumulate_subpixel_motion_and_preserve_stationary_values() {
        let mut drag = TempoValueDrag::new(120.0);
        for _ in 0..5 {
            assert_eq!(drag.update(-0.2, false).fract(), 0.0);
        }
        assert_eq!(drag.update(0.0, false), 121.0);
        for _ in 0..5 {
            drag.update(0.2, false);
        }
        assert_eq!(drag.update(0.0, false), 120.0);
        let mut drag = TempoValueDrag::new(137.23);
        assert_eq!(drag.update(0.0, false), 137.23);
        assert_eq!(drag.update(-0.4, false), 138.0);
        assert_eq!(drag.update(0.7, false), 137.0);
        assert_eq!(drag.update(1000.0, false), 1.0);
        let mut fine = TempoValueDrag::new(120.0);
        for _ in 0..10 {
            assert_eq!(fine.update(-1.0, true).fract(), 0.0);
        }
        assert_eq!(fine.update(0.0, true), 121.0);
        assert_eq!(fine.update(3.0, true), 121.0);
        assert_eq!(fine.update(10.0, false), 111.0);
    }
}
