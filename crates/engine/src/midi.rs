mod live_edits;
use live_edits::velocity_fingerprint;
pub(super) use live_edits::{InstrumentMixTargets, VelocityPatch};

use super::continuous_modulation::ProviderControl;
use super::modulation::{Control, DetachedRelease, Route, SharedControls};
use daw_core::{Clip, Id, Project, Track, TrackKind, linear_gain};
use daw_core::{EnvelopeMode, ModulationSourceId, ModulationValue};

fn max_clip_release_frames(rate: u32) -> u64 {
    u64::from(rate) * daw_core::MAX_ENVELOPE_TIME_MS as u64 / 1000
}
use daw_envelope::Envelope;
use daw_oscillator::Oscillator;
use daw_unit_core::{AmplitudeNote, ModulationContext, process_modulation};
use daw_unit_core::{ProcessingContext, SourceUnit};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum DestinationNoteStart {
    HeldNotes,
    NextOnset,
}

#[derive(Clone)]
struct NoteEvent {
    frame: u64,
    note: Id,
    slot: usize,
    on: Option<(u8, u8)>,
    duration_frames: u64,
    pitch_index: usize,
}
#[derive(Clone)]
struct PatternClip {
    clip: Clip,
    events: Vec<NoteEvent>,
    stops: Vec<u64>,
    note_states: Vec<super::modulation::NoteState>,
    slot_starts: Vec<Vec<usize>>,
    pitches: Vec<NotePitch>,
    glide_onsets: GlideOnsets,
    entry_glide_pass: u128,
}
#[derive(Clone)]
struct NotePitch {
    note: Id,
    base: u8,
    input: super::live_midi_pitch::PitchInput,
    preceding: Option<(u64, usize)>,
    repeat_preceding: [Option<usize>; 2],
    entry_glide_interval: Option<i16>,
    glide_onset: usize,
    glide_rank: usize,
}

#[derive(Clone)]
struct GlideOnset {
    frame: u64,
    notes: std::ops::Range<usize>,
}

#[derive(Clone, Default)]
struct GlideOnsets {
    groups: Vec<GlideOnset>,
    // Sort each group by pitch, then by the stable index in the clip's note list.
    notes: Vec<(u8, usize)>,
}

impl GlideOnsets {
    fn notes(&self, group: usize) -> &[(u8, usize)] {
        &self.notes[self.groups[group].notes.clone()]
    }

    fn in_window(&self, start: u64, end: u64) -> std::ops::Range<usize> {
        self.groups.partition_point(|onset| onset.frame < start)
            ..self.groups.partition_point(|onset| onset.frame <= end)
    }
}
#[derive(Clone, Copy)]
struct ScheduledPitch {
    clip_index: usize,
    clip_id: Id,
    pitch_index: usize,
    note_id: Id,
}
impl PatternClip {
    fn scheduled_pitch(&self, clip_index: usize, event: &NoteEvent) -> ScheduledPitch {
        ScheduledPitch {
            clip_index,
            clip_id: self.clip.id,
            pitch_index: event.pitch_index,
            note_id: event.note,
        }
    }

    fn glide_origin(&self, event: &NoteEvent, pass: u128, age: u64) -> Option<(i16, u64)> {
        let note = &self.pitches[event.pitch_index];
        let pass_start = if pass == 0 {
            self.clip.source_frame(0)
        } else {
            self.clip.source_offset_frame
        };
        let index = note
            .preceding
            .filter(|&(onset, _)| onset >= pass_start)
            .map(|(_, index)| index)
            .or_else(|| {
                (pass != 0)
                    .then(|| note.repeat_preceding[usize::from(pass > 1)])
                    .flatten()
            });
        let Some(index) = index else {
            return (pass == self.entry_glide_pass)
                .then_some(note.entry_glide_interval)
                .flatten()
                .map(|interval| (interval, age));
        };
        let transpose = self.clip.transpose;
        let reference = clip_pitch(self.pitches[index].base, transpose);
        let target = clip_pitch(note.base, transpose);
        Some((i16::from(reference) - i16::from(target), age))
    }

    /// Find the first visible onset and its pass, and the last visible onset.
    /// A repeated clip needs at most its opening, full, and closing windows.
    fn visible_glide_onsets(&self, last_local: u64) -> Option<((usize, u128), usize)> {
        let clip = &self.clip;
        let Some(repeat) = clip.repeat else {
            let window = self
                .glide_onsets
                .in_window(clip.source_offset_frame, clip.source_frame(last_local));
            return (!window.is_empty()).then(|| ((window.start, 0), window.end - 1));
        };
        let last_pass = (u128::from(repeat.phase_frame) + u128::from(last_local))
            / u128::from(repeat.length_frames);
        let base = clip.source_offset_frame;
        let base_end = base + (repeat.length_frames - 1);
        let last_source = clip.source_frame(last_local);
        let opening = self.glide_onsets.in_window(
            clip.source_frame(0),
            if last_pass == 0 {
                last_source
            } else {
                base_end
            },
        );
        if last_pass == 0 {
            return (!opening.is_empty()).then(|| ((opening.start, 0), opening.end - 1));
        }
        let closing = self.glide_onsets.in_window(base, last_source);
        let full = self.glide_onsets.in_window(base, base_end);
        let first_repeat = if last_pass == 1 { &closing } else { &full };
        let first = if !opening.is_empty() {
            (opening.start, 0)
        } else if !first_repeat.is_empty() {
            (first_repeat.start, 1)
        } else {
            return None;
        };
        let last = if !closing.is_empty() {
            closing.end - 1
        } else if last_pass > 1 {
            full.end - 1
        } else {
            opening.end - 1
        };
        Some((first, last))
    }
}

/// Pair pitch-ordered groups one to one, keeping enough slots for the remaining
/// notes. The caller receives the rank in each group.
fn pair_glide_notes(
    previous: &[(u8, usize)],
    current: &[(u8, usize)],
    transpose: [i8; 2],
    mut pair: impl FnMut(usize, usize),
) {
    let previous_is_short = previous.len() <= current.len();
    let (short, long, short_transpose, long_transpose) = if previous_is_short {
        (previous, current, transpose[0], transpose[1])
    } else {
        (current, previous, transpose[1], transpose[0])
    };
    let mut cursor = 0;
    for (rank, &(pitch, _)) in short.iter().enumerate() {
        let last = long.len() - (short.len() - rank);
        if cursor < last {
            let pitch = clip_pitch(pitch, short_transpose);
            let split = cursor
                + long[cursor..=last]
                    .partition_point(|&(base, _)| clip_pitch(base, long_transpose) < pitch);
            let lower = split.saturating_sub(1).max(cursor);
            let upper = split.min(last);
            cursor = if clip_pitch(long[upper].0, long_transpose).abs_diff(pitch)
                < clip_pitch(long[lower].0, long_transpose).abs_diff(pitch)
            {
                upper
            } else {
                lower
            };
        }
        if previous_is_short {
            pair(rank, cursor);
        } else {
            pair(cursor, rank);
        }
        cursor += 1;
    }
}

/// Index ordinary attacks and the two possible previous passes for a repeat.
fn index_glide_origins(
    clip: &Clip,
    events: &[NoteEvent],
    pitches: &mut [NotePitch],
) -> GlideOnsets {
    let mut onsets = GlideOnsets {
        notes: Vec::with_capacity(pitches.len()),
        ..Default::default()
    };
    let mut attacks = events.iter().filter(|event| event.on.is_some()).peekable();
    while let Some(first) = attacks.next() {
        let frame = output_frame(clip, first.frame);
        let start = onsets.notes.len();
        onsets
            .notes
            .push((pitches[first.pitch_index].base, first.pitch_index));
        while let Some(event) = attacks.next_if(|event| output_frame(clip, event.frame) == frame) {
            onsets
                .notes
                .push((pitches[event.pitch_index].base, event.pitch_index));
        }
        onsets.notes[start..].sort_unstable();
        let group = onsets.groups.len();
        onsets.groups.push(GlideOnset {
            frame,
            notes: start..onsets.notes.len(),
        });
        let current = onsets.notes(group);
        for (rank, &(_, index)) in current.iter().enumerate() {
            pitches[index].glide_onset = group;
            pitches[index].glide_rank = rank;
        }
        if group > 0 {
            let previous = onsets.notes(group - 1);
            let previous_frame = onsets.groups[group - 1].frame;
            pair_glide_notes(previous, current, [0; 2], |reference, target| {
                pitches[current[target].1].preceding =
                    Some((previous_frame, previous[reference].1));
            });
        }
    }
    if let Some(repeat) = clip.repeat {
        let start = clip.source_offset_frame;
        let end = start.saturating_add(repeat.length_frames);
        let first = onsets.groups.partition_point(|onset| onset.frame < start);
        let past_last = onsets.groups.partition_point(|onset| onset.frame < end);
        if first < past_last {
            let first = onsets.notes(first);
            let last = onsets.notes(past_last - 1);
            let initial_pass_contains_last =
                onsets.groups[past_last - 1].frame >= clip.source_frame(0);
            pair_glide_notes(last, first, [0; 2], |reference, target| {
                let index = last[reference].1;
                pitches[first[target].1].repeat_preceding =
                    [initial_pass_contains_last.then_some(index), Some(index)];
            });
        }
    }
    onsets
}

fn index_clip_entry_glides(
    clips: &mut [PatternClip],
    clock: &daw_core::MusicalClock,
    tempo_bpm: f32,
    carries_clips: bool,
) {
    let mut previous_onset = None;
    for index in 0..clips.len() {
        let (earlier, remaining) = clips.split_at_mut(index);
        let current = &mut remaining[0];
        let clip = &current.clip;
        if carries_clips && clip.length_frames < 2 {
            previous_onset = None;
            continue;
        }
        let last_local =
            clock.sample_reference_position(clip.start_frame, clip.end() - 1, tempo_bpm);
        let Some(((first, pass), last)) = current.visible_glide_onsets(last_local) else {
            previous_onset = None;
            continue;
        };
        if let Some((previous_clip, previous_onset)) = earlier.last().zip(previous_onset)
            && clip.touches_edge(&previous_clip.clip, true)
        {
            let sources = previous_clip.glide_onsets.notes(previous_onset);
            let targets = current.glide_onsets.notes(first);
            let transpose = [previous_clip.clip.transpose, clip.transpose];
            current.entry_glide_pass = pass;
            pair_glide_notes(sources, targets, transpose, |source, target| {
                let (pitch, index) = targets[target];
                current.pitches[index].entry_glide_interval = Some(
                    i16::from(clip_pitch(sources[source].0, transpose[0]))
                        - i16::from(clip_pitch(pitch, transpose[1])),
                );
            });
        }
        previous_onset = Some(last);
    }
}

#[derive(Clone, Copy)]
struct PlayedOnset {
    clip: usize,
    onset: usize,
    frame: u64,
}

#[derive(Clone, Default)]
struct TransportGlide {
    last: Option<PlayedOnset>,
    // The outer option marks a wrap, even when the loop had no attacks.
    reference: Option<Option<PlayedOnset>>,
    target: Option<(usize, u128, usize)>,
    intervals: Vec<Option<i16>>,
}

impl TransportGlide {
    fn clear(&mut self) {
        self.last = None;
        self.reference = None;
        self.target = None;
    }

    fn wrap(&mut self) {
        self.reference = Some(self.last.take());
        self.target = None;
    }

    fn origin(
        &mut self,
        clips: &[PatternClip],
        (clip_index, pass): (usize, u128),
        event: &NoteEvent,
        start: i128,
        age: u64,
        region: Option<(u64, u64)>,
    ) -> Option<(i16, u64)> {
        let clip = &clips[clip_index];
        if let Some((begin, end)) = region
            && let Ok(frame) = u64::try_from(start)
            && (begin..end).contains(&frame)
            && !self.intervals.is_empty()
        {
            let note = &clip.pitches[event.pitch_index];
            let key = (clip_index, pass, note.glide_onset);
            self.last = Some(PlayedOnset {
                clip: clip_index,
                onset: note.glide_onset,
                frame,
            });
            if let Some(reference) = self.reference.take() {
                self.target = Some(key);
                let current = clip.glide_onsets.notes(note.glide_onset);
                self.intervals[..current.len()].fill(None);
                if let Some(reference) =
                    reference.filter(|onset| (begin..end).contains(&onset.frame))
                {
                    let previous_clip = &clips[reference.clip];
                    let previous = previous_clip.glide_onsets.notes(reference.onset);
                    let transpose = [previous_clip.clip.transpose, clip.clip.transpose];
                    pair_glide_notes(previous, current, transpose, |prior, next| {
                        self.intervals[next] = Some(
                            i16::from(clip_pitch(previous[prior].0, transpose[0]))
                                - i16::from(clip_pitch(current[next].0, transpose[1])),
                        );
                    });
                }
            }
            if self.target == Some(key) {
                return self.intervals[note.glide_rank].map(|interval| (interval, age));
            }
            self.target = None;
        }
        clip.glide_origin(event, pass, age)
    }
}

#[derive(Clone, Copy, Default)]
struct LiveGlideHistory {
    onset: Option<u64>,
    current: u128,
    available: u128,
}

impl LiveGlideHistory {
    fn attack(&mut self, pitch: u8, onset: Option<u64>, window: u64) -> Option<(i16, u64)> {
        if onset
            .zip(self.onset)
            .is_none_or(|(next, first)| next.saturating_sub(first) > window)
        {
            self.available = self.current;
            self.current = 0;
            self.onset = onset;
        }
        self.current |= 1_u128 << pitch;
        if self.available == 0 {
            return None;
        }
        // Find the nearest unused pitch on either side without searching or delaying an attack.
        let below = self.available & ((1_u128 << pitch) - 1);
        let above = self.available >> pitch;
        let reference = match (below, above) {
            (0, _) => pitch + above.trailing_zeros() as u8,
            (_, 0) => 127 - below.leading_zeros() as u8,
            (_, _) => {
                let low = 127 - below.leading_zeros() as u8;
                let high = pitch + above.trailing_zeros() as u8;
                if pitch - low <= high - pitch {
                    low
                } else {
                    high
                }
            }
        };
        self.available &= !(1_u128 << reference);
        Some((i16::from(reference) - i16::from(pitch), 0))
    }
}

#[derive(Clone)]
struct LayerVoice {
    // Read-only tap before Amplitude; Voice applies note velocity before bus summing.
    source_output: [f32; 2],
    // Display-only contribution for the legacy voice-mix path, including its post-gain transition.
    mixed_output: [f32; 2],
    mixed_transition_from: [f32; 2],
    previous: [f32; 2],
    transition_from: [f32; 2],
    output: [f32; 2],
    sources: Vec<OscillatorVoice>,
    oscillator_level: daw_oscillator::OscillatorOutput,
    oscillator_level_routes: Vec<Route>,
    noise: Option<Box<daw_noise::Noise>>,
    noise_routes: Vec<Route>,
    sampler: Option<daw_sampler::Sampler>,
    sampler_durations: Vec<(u32, u64)>,
    sampler_routes: Vec<Route>,
    one_shot: bool,
    one_shot_target: bool,
    gate: Envelope,
    amplitude: daw_amplitude::Amplitude,
    amplitude_release_retired: bool,
    carries_clip_release: bool,
    split_source: Option<ModulationSourceId>,
    contour: Option<Box<Control>>,
    routes: Vec<Route>,
    gain: [f32; 2],
    gain_target: [f32; 2],
    gain_remaining: u32,
}
#[derive(Clone)]
struct Voice {
    generation: u64,
    active_last_sample: bool,
    sleeping: bool,
    panic_remaining: u32,
    layers: Vec<LayerVoice>,
    controls: Vec<Control>,
    control_order: Vec<usize>,
    values: Vec<ModulationValue>,
    local_sources: daw_unit_core::ModulationSourceIndex,
    current: Option<Id>,
    // A release can outlive the current clip. Its mailbox and transpose come from its origin.
    scheduled_pitch: Option<ScheduledPitch>,
    arrangement_tail: bool,
    clip_gain: f32,
    velocity: f32,
    pitch: u8,
    reconstructed_at: u64,
    previous: [f32; 2],
    transition_from: [f32; 2],
    transition: u32,
    fade_frames: u32,
    held_frames: u64,
    note_duration_frames: Option<u64>,
    release_frames: u64,
    // An unused/reset slot cannot match a shared release by age alone.
    shared_release_eligible: bool,
}
#[derive(Clone)]
struct OscillatorVoice {
    id: Id,
    routes: Vec<Route>,
    source: Oscillator,
    gain: f32,
    gain_target: f32,
    gain_remaining: u32,
    transpose: i8,
    frequency: f32,
    frequency_target: f32,
    frequency_remaining: u32,
}
impl Voice {
    // Only a newly exposed Per note provider with the same contour and input routes
    // can inherit a private contour. Ordinary unit replacements use reconstruction.
    fn accepts_split_from(&self, private: &Self) -> bool {
        let pairs = self.layers.iter().zip(&private.layers);
        pairs.clone().enumerate().all(|(index, (layer, previous))| {
            match (&layer.contour, &previous.contour) {
                (None, Some(contour)) => layer.split_source.is_some_and(|source| {
                    !pairs.clone().take(index).any(|(other, old)| {
                        other.split_source == Some(source) && old.contour.is_some()
                    }) && !private
                        .controls
                        .iter()
                        .any(|control| control.source == source)
                        && self.controls.iter().any(|control| {
                            control.source == source && control.matches_contour(contour)
                        })
                }),
                _ => true,
            }
        })
    }

    fn transfer_combined_contours(&mut self, prepared: &mut Self) {
        for (layer, next) in self.layers.iter().zip(&mut prepared.layers) {
            if let (Some(source), Some(contour)) = (layer.split_source, &mut next.contour)
                && let Some(control) = self.controls.iter_mut().find(|c| c.source == source)
            {
                control.transfer_contour_to(contour);
                if self.current.is_none() && layer.amplitude_release_retired {
                    contour.reset();
                }
            }
        }
    }

    fn sampler_tempo(&mut self, bpm: f32) {
        for layer in &mut self.layers {
            let variants = &layer.sampler_durations;
            let index = variants.partition_point(|(tempo, _)| *tempo < bpm.to_bits());
            let nearest = variants
                .get(index.saturating_sub(1))
                .into_iter()
                .chain(variants.get(index))
                .min_by(|(a, _), (b, _)| {
                    (f32::from_bits(*a) - bpm)
                        .abs()
                        .total_cmp(&(f32::from_bits(*b) - bpm).abs())
                });
            if let Some(s) = &mut layer.sampler
                && let Some((_, length)) = nearest
            {
                s.select_duration(*length);
            }
        }
    }
    /// Retrigger starts from the contribution actually fed into the layer buses.
    fn attenuate_previous(&mut self, gain: f32) {
        self.previous = self.previous.map(|value| value * gain);
        for layer in &mut self.layers {
            layer.previous = layer.previous.map(|value| value * gain);
            layer.mixed_output = layer.mixed_output.map(|value| value * gain);
        }
    }
    fn note_on(&mut self, id: Id, pitch: u8, velocity: u8, duration_frames: u64) {
        self.note_on_with_duration(id, pitch, velocity, Some(duration_frames.max(1)), None);
    }
    fn note_on_with_duration(
        &mut self,
        id: Id,
        pitch: u8,
        velocity: u8,
        duration_frames: Option<u64>,
        glide_origin: Option<(i16, u64)>,
    ) {
        self.sleeping = false;
        self.panic_remaining = 0;
        self.scheduled_pitch = None;
        self.arrangement_tail = false;
        let idle = self.transition == 0
            && self.layers.iter().all(LayerVoice::is_idle)
            && self.controls.iter().all(|e| e.envelope.is_idle());
        if idle {
            for layer in &mut self.layers {
                layer.gain = layer.gain_target;
                layer.gain_remaining = 0;
                layer.oscillator_level.reset();
                layer.amplitude.reset();
                for route in &mut layer.routes {
                    route.reset();
                }
            }
        }
        self.transition_from = self.previous;
        for layer in &mut self.layers {
            layer.transition_from = layer.previous;
            layer.mixed_transition_from = layer.mixed_output;
        }
        self.transition = self.fade_frames;
        self.generation = self.generation.wrapping_add(1);
        self.current = Some(id);
        self.held_frames = 0;
        self.note_duration_frames = duration_frames;
        self.release_frames = 0;
        self.shared_release_eligible = false;
        for e in &mut self.controls {
            e.note_on(self.note_duration_frames);
        }
        for layer in &mut self.layers {
            layer.one_shot = layer.one_shot_target;
            layer.amplitude_release_retired = false;
            layer.oscillator_level.note_on();
            for route in &mut layer.oscillator_level_routes {
                route.reset();
            }
            layer.gate.note_on();
            if let Some(contour) = &mut layer.contour {
                contour.note_on(duration_frames);
            }
            if let Some(noise) = &mut layer.noise {
                noise.trigger(id.as_u128());
                for route in &mut layer.noise_routes {
                    route.reset();
                }
            }
            if let Some(s) = &mut layer.sampler {
                s.note_on_at(pitch);
                for route in &mut layer.sampler_routes {
                    route.reset();
                }
            }
        }
        self.velocity = f32::from(velocity) / 127.0;
        self.pitch = pitch;
        for oscillator in self.layers.iter_mut().flat_map(|layer| &mut layer.sources) {
            oscillator
                .source
                .trigger_with_glide(id.as_u128(), glide_origin);
            for route in &mut oscillator.routes {
                route.reset();
            }
            oscillator.frequency = note_frequency(pitch, oscillator.transpose);
            oscillator.frequency_target = oscillator.frequency;
            oscillator.frequency_remaining = 0;
            oscillator.source.set_frequency(oscillator.frequency);
        }
    }
    fn retune_pitch(&mut self, pitch: u8, preview: bool) {
        if self.pitch != pitch {
            self.pitch = pitch;
            for source in self.layers.iter_mut().flat_map(|l| &mut l.sources) {
                source.frequency_target = note_frequency(pitch, source.transpose);
                source.frequency_remaining = self.fade_frames;
            }
        }
        for sampler in self.layers.iter_mut().filter_map(|l| l.sampler.as_mut()) {
            sampler.set_live_pitch(pitch, preview);
        }
    }
    fn retune_scheduled_pitch(&mut self, clips: &[PatternClip]) {
        if (self.current.is_some() || self.active_last_sample)
            && let Some(origin) = self.scheduled_pitch
            && let Some(clip) = clips.get(origin.clip_index)
            && clip.clip.id == origin.clip_id
            && let Some(note) = clip.pitches.get(origin.pitch_index)
            && note.note == origin.note_id
        {
            let (pitch, preview) = note.input.read(note.base);
            self.retune_pitch(clip_pitch(pitch, clip.clip.transpose), preview);
        }
    }
    fn end_note(&mut self) {
        if self.current.take().is_none() {
            return;
        }
        self.release_frames = 0;
        self.shared_release_eligible = true;
        for e in &mut self.controls {
            e.envelope.note_off();
        }
        for layer in &mut self.layers {
            layer.gate.note_off();
            layer.amplitude_release_retired = !layer.amplitude.shaping_active();
            if let Some(contour) = &mut layer.contour {
                contour.envelope.note_off();
                if !layer.amplitude.shaping_active() {
                    contour.reset();
                }
            }
        }
    }
    fn reset(&mut self) {
        self.active_last_sample = false;
        self.panic_remaining = 0;
        self.sleeping = true;
        self.scheduled_pitch = None;
        self.arrangement_tail = false;
        self.end_note();
        for e in &mut self.controls {
            e.reset();
        }
        for layer in &mut self.layers {
            layer.previous = [0.0; 2];
            layer.output = [0.0; 2];
            layer.source_output = [0.0; 2];
            layer.mixed_output = [0.0; 2];
            layer.gate.reset();
            if let Some(contour) = &mut layer.contour {
                contour.reset();
            }
            if let Some(noise) = &mut layer.noise {
                daw_unit_core::StereoSourceUnit::reset(noise.as_mut());
            }
            for route in &mut layer.noise_routes {
                route.reset();
            }
            if let Some(s) = &mut layer.sampler {
                s.reset();
            }
            for route in &mut layer.sampler_routes {
                route.reset();
            }
            layer.oscillator_level.reset();
            for route in &mut layer.oscillator_level_routes {
                route.reset();
            }
            layer.amplitude.reset();
            layer.amplitude_release_retired = true;
            for r in &mut layer.routes {
                r.reset();
            }
        }
        self.reconstructed_at = 0;
        self.note_duration_frames = None;
        self.held_frames = 0;
        self.release_frames = 0;
        self.shared_release_eligible = false;
        self.previous = [0.0; 2];
        self.transition = 0;
        for oscillator in self.layers.iter_mut().flat_map(|layer| &mut layer.sources) {
            oscillator.source.reset();
            for route in &mut oscillator.routes {
                route.reset();
            }
        }
    }
    fn advance_envelopes(&mut self, frames: u64) {
        if frames == 0 {
            return;
        }
        if self.current.is_some() {
            self.held_frames = self.held_frames.saturating_add(frames);
        } else {
            self.release_frames = self.release_frames.saturating_add(frames);
        }
        for e in &mut self.controls {
            e.envelope.advance(frames);
        }
        for layer in &mut self.layers {
            layer.gate.advance(frames);
            if let Some(contour) = &mut layer.contour {
                contour.envelope.advance(frames);
            }
            if let Some(s) = &mut layer.sampler {
                s.advance(frames);
            }
        }
    }
    fn sample(
        &mut self,
        clips: &[PatternClip],
        shared: &[ModulationValue],
        shared_sources: &daw_unit_core::ModulationSourceIndex,
        shared_release: Option<u64>,
        skip_repeated_idle_clear: bool,
        mark_idle: impl FnOnce(),
    ) -> [f32; 2] {
        if self.current.is_some() {
            self.held_frames = self.held_frames.saturating_add(1);
        } else {
            self.release_frames = self.release_frames.saturating_add(1);
        }
        let release_age = self.shared_release_age();
        let shared_tail = shared_release.is_some() && shared_release == release_age;
        if !shared_tail
            && (self.sleeping
                || (self.controls.iter().all(|e| e.envelope.is_idle())
                    && self.layers.iter().all(LayerVoice::is_idle)
                    && self.transition == 0))
        {
            // A sleeping live slot with no held history has no prior note's taps
            // to clear. Reset clears the taps, and retargeting can leave the slot asleep.
            if !skip_repeated_idle_clear || !self.sleeping || self.held_frames != 0 {
                for layer in &mut self.layers {
                    layer.output = [0.0; 2];
                    layer.source_output = [0.0; 2];
                    layer.mixed_output = [0.0; 2];
                    layer.previous = [0.0; 2];
                    layer.amplitude_release_retired = true;
                }
            }
            self.sleeping = true;
            self.active_last_sample = false;
            self.previous = [0.0; 2];
            mark_idle();
            return [0.0; 2];
        }
        self.retune_scheduled_pitch(clips);
        self.sleeping = false;
        self.active_last_sample = true;
        for &slot in &self.control_order {
            self.values[slot] = self.controls[slot].tick(
                &self.values,
                shared,
                ModulationContext {
                    local_sources: Some(&self.local_sources),
                    shared_sources: Some(shared_sources),
                    ..Default::default()
                },
            );
        }
        let mut sample = [0.0; 2];
        for layer in &mut self.layers {
            let value = layer.sample(
                &self.values,
                shared,
                &self.local_sources,
                shared_sources,
                release_age,
                self.current.is_some(),
            );
            layer.source_output = layer.source_output.map(|v| v * self.velocity);
            layer.mixed_output = std::array::from_fn(|ch| {
                let sample = value[ch] * layer.gain[ch] * self.velocity;
                if self.transition > 0 {
                    let progress = 1.0 - self.transition as f32 / self.fade_frames as f32;
                    layer.mixed_transition_from[ch] * (1.0 - progress) + sample * progress
                } else {
                    sample
                }
            });
            layer.output = value.map(|v| v * self.velocity);
            if self.transition > 0 {
                let progress = 1.0 - self.transition as f32 / self.fade_frames as f32;
                for ch in 0..2 {
                    layer.output[ch] =
                        layer.transition_from[ch] * (1.0 - progress) + layer.output[ch] * progress;
                }
            }
            layer.previous = layer.output;
            for ch in 0..2 {
                sample[ch] += value[ch] * layer.gain[ch];
            }
        }
        for value in &mut sample {
            *value *= self.velocity;
        }
        if self.transition > 0 {
            let progress = 1.0 - self.transition as f32 / self.fade_frames as f32;
            for (ch, value) in sample.iter_mut().enumerate() {
                *value = self.transition_from[ch] * (1.0 - progress) + *value * progress;
            }
            self.transition -= 1;
        }
        if self.panic_remaining > 0 {
            self.panic_remaining -= 1;
            let gain = self.panic_remaining as f32 / self.fade_frames as f32;
            sample = sample.map(|v| v * gain);
            for layer in &mut self.layers {
                layer.output = layer.output.map(|v| v * gain);
                layer.source_output = layer.source_output.map(|v| v * gain);
                layer.mixed_output = layer.mixed_output.map(|v| v * gain);
                layer.previous = layer.output;
            }
            if self.panic_remaining == 0 {
                self.reset();
            }
        }
        self.previous = sample;
        sample
    }
    fn shared_release_age(&self) -> Option<u64> {
        self.shared_release_eligible.then_some(self.release_frames)
    }
}
impl LayerVoice {
    fn is_idle(&self) -> bool {
        self.gate.is_idle()
            && !self.contour.as_ref().is_some_and(|contour| {
                self.amplitude.shaping_active() && !contour.envelope.is_idle()
            })
            && !(self.one_shot && self.sampler.as_ref().is_some_and(|s| s.active()))
    }
    fn sample(
        &mut self,
        local: &[ModulationValue],
        shared: &[ModulationValue],
        local_sources: &daw_unit_core::ModulationSourceIndex,
        shared_sources: &daw_unit_core::ModulationSourceIndex,
        release_age: Option<u64>,
        held: bool,
    ) -> [f32; 2] {
        if self.gain_remaining > 0 {
            for ch in 0..2 {
                self.gain[ch] +=
                    (self.gain_target[ch] - self.gain[ch]) / self.gain_remaining as f32;
            }
            self.gain_remaining -= 1;
        }
        let base_gate = self.gate.next_sample();
        let gate = if self.one_shot && self.sampler.as_ref().is_some_and(|s| s.active()) {
            1.0
        } else {
            base_gate
        };
        let context = ModulationContext {
            local_sources: Some(local_sources),
            shared_sources: Some(shared_sources),
            note_gate: gate,
            release_age,
            ..Default::default()
        };
        let output_gain = process_modulation(
            &mut self.oscillator_level,
            &mut self.oscillator_level_routes,
            1.0,
            local,
            shared,
            context,
        );
        let output_pitch_ratio = self.oscillator_level.pitch_ratio();
        let sources = self
            .sources
            .iter_mut()
            .map(|s| {
                if s.frequency_remaining > 0 {
                    daw_dsp_support::ramps::advance_linear_f32(
                        &mut s.frequency,
                        s.frequency_target,
                        &mut s.frequency_remaining,
                    );
                    s.source.set_frequency(s.frequency);
                }
                if s.gain_remaining > 0 {
                    daw_dsp_support::ramps::advance_linear_f32(
                        &mut s.gain,
                        s.gain_target,
                        &mut s.gain_remaining,
                    );
                }
                s.source.set_base_gain(s.gain);
                s.source.set_output_pitch_ratio(output_pitch_ratio);
                process_modulation(
                    &mut s.source,
                    &mut s.routes,
                    [0.0; 2],
                    local,
                    shared,
                    context,
                )
            })
            .fold([0.0; 2], |sum, sample| {
                [sum[0] + sample[0], sum[1] + sample[1]]
            });
        let sources = sources.map(|v| v * output_gain);
        let mut stereo = self.sampler.as_mut().map_or(sources, |s| {
            process_modulation(
                s,
                &mut self.sampler_routes,
                [0.0; 2],
                local,
                shared,
                context,
            )
        });
        if let Some(noise) = &mut self.noise {
            stereo = process_modulation(
                noise.as_mut(),
                &mut self.noise_routes,
                [0.0; 2],
                local,
                shared,
                context,
            );
        }
        self.source_output = stereo;
        let shaped = if let Some(contour) = &mut self.contour {
            let factor = contour.tick(local, shared, context).value;
            let gain = self.amplitude.process(1.0, factor, gate);
            if !held && !self.amplitude.shaping_active() && !contour.envelope.is_idle() {
                contour.reset();
                self.amplitude_release_retired = true;
            }
            gain
        } else {
            let amplitude_note = if held {
                AmplitudeNote::Held
            } else if self.amplitude_release_retired {
                AmplitudeNote::Retired
            } else {
                AmplitudeNote::Released
            };
            let gain = process_modulation(
                &mut self.amplitude,
                &mut self.routes,
                1.0,
                local,
                shared,
                ModulationContext {
                    amplitude_note,
                    ..context
                },
            );
            if !held && !self.amplitude.shaping_active() {
                self.amplitude_release_retired = true;
            }
            gain
        };
        for value in &mut stereo {
            *value *= shaped;
        }
        stereo
    }
}

/// Center is unity per channel so legacy instruments retain their original gain and track pan.
/// Muted and solo-excluded layers continue advancing all sources/envelopes with zero output.
fn layer_gains(layer: &daw_core::InstrumentLayerSettings, any_solo: bool) -> [f32; 2] {
    if (layer.sampler.is_none()
        && layer.noise.is_none()
        && layer.hosted.is_none()
        && !layer.oscillator_enabled)
        || !daw_core::mix_audible(layer.muted, layer.soloed, any_solo)
    {
        return [0.0; 2];
    }
    bus_gains(layer.gain_db, layer.pan)
}
fn bus_gains(gain_db: f32, pan: f32) -> [f32; 2] {
    let pan = super::pan_coefficients(pan, true);
    let center = super::pan_coefficients(0.0, true);
    let gain = linear_gain(gain_db);
    std::array::from_fn(|ch| gain * (pan[ch] / center[ch]))
}

fn output_frame(clip: &Clip, frame: u64) -> u64 {
    clip.stretch.map_or(frame, |s| {
        (u128::from(frame) * u128::from(s.output_frames))
            .div_ceil(u128::from(s.source_frames))
            .min(u128::from(u64::MAX)) as u64
    })
}

use daw_dsp_support::oscillator::note_frequency;

fn clip_pitch(pitch: u8, transpose: i8) -> u8 {
    daw_core::transposed_midi_pitch(pitch, transpose)
}

#[derive(Clone)]
pub(crate) struct MidiTrackRuntime {
    clock: std::sync::Arc<daw_core::MusicalClock>,
    mono: bool,
    beat_stopped: bool,
    loop_wrapped: bool,
    tail_clip_gain: f32,
    clip_release_slots: usize,
    clip_release_offset: usize,
    clip_release_loop_end: u64,
    clip_release_loop_start: u64,
    reuse_release_bank_after_wrap: bool,
    clip_release_capacity_exceeded: bool,
    clip_release_fault: bool,
    clip_fade_in: f32,
    clip_fade_out: f32,
    detached_releases: Vec<DetachedRelease>,
    carried_stop_gain: Option<f32>,
    previous_stop_gain: f32,
    // Regular buses follow canonical layer order; Main is always the final bus.
    pub(super) layer_effects: Vec<super::layer_effects::LayerEffects>,
    layer_samples: Vec<[f32; 2]>,
    block_sources: bool,
    block_output_gain: [f32; 2],
    block_source_fade: f32,
    effect_latency: u64,
    envelope_history: bool,
    parallel_latency: u64,
    has_bus_effects: bool,
    layer_index: std::collections::HashMap<Id, usize>,
    oscillator_index: std::collections::HashMap<(Id, Id), usize>,
    voices: Vec<Voice>,
    live_voices: Vec<Voice>,
    live_enabled: bool,
    live_ready: [bool; 128],
    live_glide: LiveGlideHistory,
    transport_glide: TransportGlide,
    clips: Vec<PatternClip>,
    clip_ranges: super::schedule::Ranges,
    sample_rate_hz: u32,
    fingerprint: u64,
    voice_fingerprint: u64,
    velocity_fingerprint: u64,
    held_sample: [f32; 2],
    last_clip: Option<Id>,
    destination_start: Option<(u64, DestinationNoteStart)>,
    last_repeat_pass: u128,
    next_event: usize,
    first_stop_in_pass: usize,
    audition_gate: Option<u64>,
    shared: SharedControls,
    lfo_notes: super::lfo::NoteSchedule,
    tempo_bpm: f32,
    live_tempo_bpm: f32,
    main_gain: [f32; 2],
    main_target: [f32; 2],
    main_remaining: u32,
}
impl MidiTrackRuntime {
    pub fn memory_bytes(&self) -> (u64, u64) {
        use daw_unit_core::memory::{map_bytes, vec_bytes};
        let schedules = vec_bytes(&self.clips)
            + self
                .clips
                .iter()
                .map(|c| {
                    c.clip.name.capacity() as u64
                        + vec_bytes(&c.pitches)
                        + vec_bytes(&c.glide_onsets.groups)
                        + vec_bytes(&c.glide_onsets.notes)
                        + vec_bytes(&c.events)
                        + vec_bytes(&c.stops)
                        + vec_bytes(&c.note_states)
                        + vec_bytes(&c.slot_starts)
                        + c.slot_starts.iter().map(vec_bytes).sum::<u64>()
                })
                .sum::<u64>()
            + vec_bytes(&self.transport_glide.intervals)
            + self.clip_ranges.heap_bytes()
            + self.lfo_notes.heap_bytes()
            + self.clock.memory_bytes();
        let processors = vec_bytes(&self.layer_effects)
            + self
                .layer_effects
                .iter()
                .map(|b| b.heap_bytes())
                .sum::<u64>()
            + vec_bytes(&self.layer_samples)
            + map_bytes(&self.layer_index)
            + map_bytes(&self.oscillator_index)
            + self.shared.heap_bytes()
            + vec_bytes(&self.voices)
            + vec_bytes(&self.live_voices)
            + vec_bytes(&self.detached_releases)
            + self
                .detached_releases
                .iter()
                .map(DetachedRelease::heap_bytes)
                .sum::<u64>()
            + self
                .voices
                .iter()
                .chain(&self.live_voices)
                .map(|v| {
                    vec_bytes(&v.controls)
                        + v.controls.iter().map(|c| vec_bytes(&c.routes)).sum::<u64>()
                        + vec_bytes(&v.control_order)
                        + vec_bytes(&v.values)
                        + v.local_sources.heap_bytes()
                        + vec_bytes(&v.layers)
                        + v.layers
                            .iter()
                            .map(|l| {
                                vec_bytes(&l.routes)
                                    + l.contour.as_ref().map_or(0, |c| {
                                        std::mem::size_of_val(c.as_ref()) as u64
                                            + vec_bytes(&c.routes)
                                    })
                                    + vec_bytes(&l.sampler_routes)
                                    + vec_bytes(&l.noise_routes)
                                    + l.noise.as_ref().map_or(0, |_| {
                                        std::mem::size_of::<daw_noise::Noise>() as u64
                                    })
                                    + vec_bytes(&l.oscillator_level_routes)
                                    + l.sampler.as_ref().map_or(0, |s| s.heap_bytes())
                                    + vec_bytes(&l.sampler_durations)
                                    + vec_bytes(&l.sources)
                                    + l.sources
                                        .iter()
                                        .map(|o| vec_bytes(&o.routes) + o.source.heap_bytes())
                                        .sum::<u64>()
                            })
                            .sum::<u64>()
                })
                .sum::<u64>();
        (schedules, processors)
    }

    /// Build schedules and DSP state before publication. No callback allocations.
    #[cfg(test)]
    pub fn new(project: &Project, track: &Track) -> Option<Self> {
        Self::with_audio(
            project,
            track,
            &std::collections::HashMap::new(),
            &std::collections::HashMap::new(),
        )
    }
    #[cfg(test)]
    pub fn with_audio(
        project: &Project,
        track: &Track,
        audio: &std::collections::HashMap<Id, daw_media::AudioData>,
        sampler_audio: &std::collections::HashMap<Id, daw_media::PreparedSampler>,
    ) -> Option<Self> {
        Self::with_beat_audio(project, track, audio, sampler_audio, None)
    }
    pub fn with_beat_audio(
        project: &Project,
        track: &Track,
        audio: &std::collections::HashMap<Id, daw_media::AudioData>,
        sampler_audio: &std::collections::HashMap<Id, daw_media::PreparedSampler>,
        beat: Option<&super::BeatVoicePlan>,
    ) -> Option<Self> {
        if track.kind != TrackKind::Midi
            && !(track.kind == TrackKind::Group && track.instrument.is_some())
        {
            return None;
        }
        let instrument = track.instrument.as_ref()?;
        // UI order and names do not change routing. Keep DSP order stable across row moves.
        let mut layers: Vec<_> = instrument.layers.iter().collect();
        layers.sort_by_key(|layer| layer.id);
        let can_carry = |layer: &daw_core::InstrumentLayerSettings| {
            layer.hosted.is_none()
                && layer.amplitude.present
                && (layer.amplitude.contour.is_some()
                    || layer.amplitude.modulations.iter().any(|route| {
                        route.source.is_some_and(|source| {
                            instrument
                                .envelope_destinations()
                                .any(|(id, envelope)| id == source && envelope.present)
                        })
                    }))
        };
        let has_release = |layer: &daw_core::InstrumentLayerSettings| {
            let amplitude = &layer.amplitude;
            can_carry(layer)
                && if let Some(contour) = &amplitude.contour {
                    contour.release.time_ms > 0.0
                } else {
                    amplitude.modulations.iter().any(|route| {
                        route.amount > 0.0
                            && route.source.is_some_and(|source| {
                                instrument.envelope_destinations().any(|(id, envelope)| {
                                    id == source
                                        && envelope.present
                                        && envelope.settings.release.time_ms > 0.0
                                })
                            })
                    })
                }
        };
        let carries_clips = beat.is_none()
            && track.kind == TrackKind::Midi
            && !track.clips.is_empty()
            && layers.iter().any(|layer| can_carry(layer));
        let banks: Vec<_> = layers
            .iter()
            .map(|layer| {
                layer.sampler.as_ref().map(|s| {
                    let mut bank: daw_sampler::SampleBank = std::array::from_fn(|_| None);
                    if let Some(prepared) = sampler_audio.get(&s.id) {
                        for (offset, audio) in prepared.variants() {
                            let note = i16::from(s.root_note) + i16::from(offset);
                            if (0..=127).contains(&note) {
                                bank[note as usize] = Some(audio.samples.clone());
                            }
                        }
                    } else if let Some(audio) = audio.get(&s.id) {
                        // Root-only callers retain their unshifted path. Never substitute it
                        // for a missing non-root variant.
                        bank[usize::from(s.root_note)] = Some(audio.samples.clone());
                    }
                    std::sync::Arc::new(bank)
                })
            })
            .collect();
        let any_solo = layers.iter().any(|layer| layer.soloed);
        let fade_frames = (project.sample_rate_hz / 200).max(1);
        let mut voice_count = 0;
        let mut clips: Vec<PatternClip> = track
            .clips
            .iter()
            .filter(|clip| !clip.muted)
            .filter_map(|clip| {
                let pattern = project
                    .assets
                    .iter()
                    .find(|a| a.id == clip.asset_id)?
                    .midi_pattern
                    .as_ref()?;
                let mut events = Vec::with_capacity(pattern.notes.len() * 2);
                let mut ordered: Vec<_> = pattern.notes.iter().collect();
                ordered.sort_by_key(|note| (note.start_tick, note.id));
                let mut free_at = Vec::new();
                let mut pitches: Vec<_> = ordered
                    .iter()
                    .map(|n| NotePitch {
                        note: n.id,
                        base: n.pitch,
                        input: Default::default(),
                        preceding: None,
                        repeat_preceding: [None; 2],
                        entry_glide_interval: None,
                        glide_onset: 0,
                        glide_rank: 0,
                    })
                    .collect();
                for (pitch_index, note) in ordered.into_iter().enumerate() {
                    let start = project.midi_frame(note.start_tick);
                    let end = project
                        .midi_frame(note.start_tick + note.length_ticks)
                        .max(start + 1);
                    let slot = if beat.is_some() {
                        0
                    } else {
                        free_at
                            .iter()
                            .position(|until| *until <= start)
                            .unwrap_or(free_at.len())
                    };
                    // Reserve the supported release range so live release edits never
                    // change slot assignments, steal tails, or allocate in the callback.
                    let release_frames = (f64::from(daw_core::MAX_ENVELOPE_TIME_MS)
                        * f64::from(project.sample_rate_hz)
                        / 1000.0) as u64;
                    let release_frames = release_frames.max(
                        layers
                            .iter()
                            .filter_map(|l| l.sampler.as_ref())
                            .filter_map(|s| {
                                audio.get(&s.id).map(|a| {
                                    let tail = if s.granulizer.is_some() {
                                        u64::from(project.sample_rate_hz / 2)
                                    } else {
                                        0
                                    };
                                    (a.samples.len() as u64).saturating_add(tail)
                                })
                            })
                            .max()
                            .unwrap_or(0),
                    );
                    let fastest = project
                        .timing
                        .tempos
                        .iter()
                        .map(|e| e.bpm)
                        .fold(project.tempo_bpm, f32::max);
                    let release_frames = (release_frames as f64 * f64::from(fastest)
                        / f64::from(project.tempo_bpm))
                    .ceil()
                    .min(u64::MAX as f64) as u64;
                    let release_source_frames = clip.stretch.map_or(release_frames, |stretch| {
                        stretch.original_frame(release_frames).saturating_add(1)
                    });
                    let available = end.saturating_add(release_source_frames);
                    if slot == free_at.len() {
                        free_at.push(available);
                    } else {
                        free_at[slot] = available;
                    }
                    let output_frame = |frame| {
                        clip.stretch.map_or(frame, |stretch| {
                            (u128::from(frame) * u128::from(stretch.output_frames))
                                .div_ceil(u128::from(stretch.source_frames))
                                .min(u128::from(u64::MAX)) as u64
                        })
                    };
                    let duration_frames =
                        output_frame(end).saturating_sub(output_frame(start)).max(1);
                    events.push(NoteEvent {
                        duration_frames,
                        pitch_index,
                        slot,
                        frame: start,
                        note: note.id,
                        on: Some((note.pitch, note.velocity)),
                    });
                    events.push(NoteEvent {
                        duration_frames: 0,
                        pitch_index,
                        slot,
                        frame: end,
                        note: note.id,
                        on: None,
                    });
                }
                voice_count = voice_count.max(free_at.len());
                // Ends precede starts at a shared boundary; ID breaks simultaneous-on ties.
                events.sort_by_key(|e| (e.frame, e.on.is_some(), e.note));
                let glide_onsets = index_glide_origins(clip, &events, &mut pitches);
                let mut state = super::modulation::NoteState::default();
                let mut slot_starts = vec![Vec::new(); free_at.len()];
                let note_states = events
                    .iter()
                    .enumerate()
                    .map(|(index, e)| {
                        let frame = output_frame(clip, e.frame);
                        state.record(e.on.is_some(), frame, e.duration_frames);
                        if e.on.is_some() {
                            slot_starts[e.slot].push(index);
                        }
                        state
                    })
                    .collect();
                Some(PatternClip {
                    clip: clip.clone(),
                    stops: beat
                        .and_then(|b| b.stops.get(&clip.asset_id))
                        .into_iter()
                        .flatten()
                        .map(|tick| project.midi_frame(*tick))
                        .collect(),
                    pitches,
                    glide_onsets,
                    entry_glide_pass: 0,
                    events,
                    note_states,
                    slot_starts,
                })
            })
            .collect();
        // Each bank holds the largest prepared clip layout. Count actual clip ends
        // in the longest release window, including repeated transport traversals.
        let clip_release_slots = if carries_clips { voice_count.max(1) } else { 0 };
        let mut clip_release_capacity_exceeded = false;
        if carries_clips {
            let window = max_clip_release_frames(project.sample_rate_hz) + u64::from(fade_frames);
            let mut earliest = 0;
            let mut overlapping = 0;
            for (index, clip) in clips.iter().enumerate() {
                while clip.clip.end() - clips[earliest].clip.end() > window {
                    earliest += 1;
                }
                overlapping = overlapping.max(index - earliest + 1);
            }
            let region = &project.transport.r#loop;
            if region.enabled && region.end_frame > region.start_frame {
                let mut loop_ends = clips
                    .iter()
                    .filter(|clip| {
                        clip.clip.end() > region.start_frame && clip.clip.end() <= region.end_frame
                    })
                    .count();
                if let Some(clip) = clips.iter().find(|clip| {
                    clip.clip.start_frame < region.end_frame && clip.clip.end() > region.end_frame
                }) && clip.clip.start_frame > region.start_frame
                {
                    loop_ends += 1;
                }
                if loop_ends != 0 {
                    let passes = window.div_ceil(region.end_frame - region.start_frame);
                    overlapping = overlapping.saturating_add(
                        loop_ends.saturating_mul(usize::try_from(passes).unwrap_or(usize::MAX)),
                    );
                }
            }
            let required = clip_release_slots.saturating_mul(overlapping.saturating_add(1));
            // Avoid constructing a huge bank before the renderer's byte admission check.
            clip_release_capacity_exceeded = required > 4096;
            if !clip_release_capacity_exceeded {
                voice_count = required;
            }
        }
        use std::hash::{Hash, Hasher};
        let mut hash = std::collections::hash_map::DefaultHasher::new();
        for clip in &track.clips {
            let mut shape = clip.clone();
            shape.asset_id = Id::nil();
            shape.name.clear();
            shape.color = None;
            format!("{shape:?}").hash(&mut hash);
        }
        instrument.version.hash(&mut hash);
        if carries_clips {
            voice_count.hash(&mut hash);
            project.transport.r#loop.end_frame.hash(&mut hash);
        }
        instrument.layers.len().hash(&mut hash);
        // Procedural sources can be replaced independently of the note schedule.
        // Sample banks and layer ownership still constrain voice inheritance.
        let mut procedural = std::collections::hash_map::DefaultHasher::new();
        for layer in &layers {
            layer.id.hash(&mut hash);
            layer.noise.as_ref().map(|n| n.id).hash(&mut procedural);
            if let Some(s) = &layer.sampler {
                s.id.hash(&mut hash);
                s.root_note.hash(&mut hash);
                s.granulizer.is_some().hash(&mut hash);
                format!("{:?}", s.input).hash(&mut hash);
                s.start_frame.hash(&mut hash);
                s.end_frame.hash(&mut hash);
                s.output_frames(project.sample_rate_hz, project.tempo_bpm)
                    .hash(&mut hash);
                audio
                    .get(&s.id)
                    .map(|a| std::sync::Arc::as_ptr(&a.samples) as usize)
                    .hash(&mut hash);
            }
            let mut sources: Vec<_> = layer.oscillators.iter().collect();
            sources.sort_by_key(|s| s.id);
            sources.len().hash(&mut procedural);
            for settings in sources {
                settings.id.hash(&mut procedural);
                format!("{:?}", settings.waveform).hash(&mut procedural);
                if settings.waveform.noise_type().is_none() {
                    settings.unison.hash(&mut procedural);
                }
            }
        }
        project.tempo_bpm.to_bits().hash(&mut hash);
        for e in &project.timing.tempos {
            e.start_frame.hash(&mut hash);
            e.bpm.to_bits().hash(&mut hash);
        }
        for e in &project.timing.signatures {
            e.start_frame.hash(&mut hash);
            e.signature.numerator.hash(&mut hash);
            e.signature.denominator.hash(&mut hash);
        }
        project.sample_rate_hz.hash(&mut hash);
        for clip in &track.clips {
            clip.muted.hash(&mut hash);
            if let Some(asset) = project.assets.iter().find(|a| a.id == clip.asset_id)
                && let Some(pattern) = &asset.midi_pattern
            {
                if let Some(stops) = beat.and_then(|b| b.stops.get(&clip.asset_id)) {
                    stops.hash(&mut hash);
                }
                beat.is_some().hash(&mut hash);
                pattern.length_ticks.hash(&mut hash);
                let mut notes: Vec<_> = pattern.notes.iter().collect();
                notes.sort_by_key(|n| (n.start_tick, n.id));
                for n in notes {
                    (n.id, n.start_tick, n.length_ticks).hash(&mut hash);
                }
            }
        }
        let voice_fingerprint = hash.finish();
        procedural.finish().hash(&mut hash);
        let lfo_notes = if instrument.lfo_destinations().next().is_none() {
            super::lfo::NoteSchedule::new(Vec::new())
        } else {
            super::lfo::NoteSchedule::new(
                clips
                    .iter()
                    .map(|c| {
                        super::lfo::NoteClip::new(
                            c.clip.clone(),
                            c.events.iter().map(|e| (e.frame, e.on.is_some())),
                        )
                    })
                    .collect(),
            )
        };
        let local_nodes: Vec<_> = instrument
            .envelope_destinations()
            .filter(|(_, e)| e.mode == EnvelopeMode::PerNote)
            .map(|(id, e)| (id, e.modulations.as_slice()))
            .collect();
        let local_order = daw_unit_core::modulation_dependency_order(&local_nodes)
            .expect("validated local envelope graph");
        let split_sources: Vec<_> = layers
            .iter()
            .map(|layer| {
                let amplitude = &layer.amplitude;
                let [route] = amplitude.modulations.as_slice() else {
                    return None;
                };
                let source = route.source?;
                (amplitude.present
                    && amplitude.contour.is_none()
                    && amplitude.level == 0.0
                    && route.enabled
                    && route.amount == 1.0
                    && source.layer == instrument.envelope_lane.id
                    && instrument.envelope_lane.envelopes.iter().any(|envelope| {
                        envelope.id == source.unit
                            && envelope.present
                            && envelope.enabled
                            && envelope.mode == EnvelopeMode::PerNote
                    }))
                .then_some(source)
            })
            .collect();
        let effect_latency = super::layer_effects::latency(instrument, project.sample_rate_hz);
        let parallel_latency =
            super::layer_effects::parallel_latency(instrument, project.sample_rate_hz);
        let clock = std::sync::Arc::new(project.musical_clock().expect("validated MIDI timing"));
        let max_glide_chord = if beat.is_none() && track.kind == TrackKind::Midi {
            index_clip_entry_glides(&mut clips, &clock, project.tempo_bpm, carries_clips);
            clips
                .iter()
                .flat_map(|clip| &clip.glide_onsets.groups)
                .map(|onset| onset.notes.len())
                .max()
                .unwrap_or(0)
        } else {
            0
        };
        let mut runtime = Self {
            transport_glide: TransportGlide {
                intervals: vec![None; max_glide_chord],
                ..Default::default()
            },
            beat_stopped: false,
            loop_wrapped: false,
            tail_clip_gain: 1.0,
            clip_release_slots,
            clip_release_offset: 0,
            clip_release_loop_end: project.transport.r#loop.end_frame,
            clip_release_loop_start: project.transport.r#loop.start_frame,
            reuse_release_bank_after_wrap: false,
            clip_release_capacity_exceeded,
            clip_release_fault: false,
            clip_fade_in: 1.0,
            clip_fade_out: 1.0,
            detached_releases: Vec::new(),
            carried_stop_gain: None,
            previous_stop_gain: 1.0,
            layer_effects: layers
                .iter()
                .map(|l| {
                    let mut bus = super::layer_effects::LayerEffects::new(
                        l.id,
                        &l.effects,
                        layer_gains(l, any_solo),
                        project.sample_rate_hz,
                        project.buffer_size_frames,
                        parallel_latency
                            - l.hosted
                                .as_ref()
                                .and_then(|s| s.settings())
                                .map_or(0, |s| u64::from(s.latency_frames)),
                    );
                    bus.source_is_hosted = l.hosted.is_some();
                    bus.source_output = super::SourceOutputTarget::for_layer(track.id, l).map(
                        |(target, enabled)| {
                            super::source_meters::SourceOutput::new(
                                target.unit,
                                enabled,
                                project.sample_rate_hz,
                            )
                        },
                    );
                    if l.amplitude.present {
                        bus.amplitude_output = Some(super::source_meters::SourceOutput::new(
                            l.id,
                            l.amplitude.enabled,
                            project.sample_rate_hz,
                        ));
                    }
                    bus.chain.clock = Some(clock.clone());
                    bus
                })
                .chain(std::iter::once({
                    let mut bus = super::layer_effects::LayerEffects::new(
                        instrument.main.id,
                        &instrument.main.effects,
                        [1.0; 2],
                        project.sample_rate_hz,
                        project.buffer_size_frames,
                        super::latency::chain_frames(
                            &instrument.main.effects,
                            project.sample_rate_hz,
                        ),
                    );
                    bus.chain.clock = Some(clock.clone());
                    bus
                }))
                .collect(),
            layer_samples: vec![[0.0; 2]; layers.len()],
            block_sources: false,
            block_output_gain: [1.0; 2],
            block_source_fade: 1.0,
            effect_latency,
            envelope_history: carries_clips
                || layers.iter().any(|l| {
                    // Noise RNG and color-filter state need exact worker replay too.
                    l.noise.is_some()
                        || (l.amplitude.present
                            && l.amplitude.enabled
                            && l.amplitude.contour.is_some()
                            && l.amplitude
                                .modulations
                                .iter()
                                .any(|r| r.source.is_some() && r.enabled && r.amount != 0.0))
                        || l.sampler.as_ref().is_some_and(|s| {
                            s.granulizer.is_some()
                                && audio.get(&s.id).is_some_and(|a| !a.samples.is_empty())
                        })
                })
                || instrument.envelope_destinations().any(|(_, e)| {
                    e.modulations
                        .iter()
                        .any(|r| r.source.is_some() && r.enabled && r.amount != 0.0)
                }),
            parallel_latency,
            mono: super::track_processing::instrument_is_mono(instrument, &track.effects),
            has_bus_effects: layers.iter().any(|l| !l.effects.is_empty())
                || !instrument.main.effects.is_empty(),
            layer_index: layers.iter().enumerate().map(|(i, l)| (l.id, i)).collect(),
            oscillator_index: layers
                .iter()
                .flat_map(|l| {
                    l.oscillators
                        .iter()
                        .enumerate()
                        .map(move |(i, s)| ((l.id, s.id), i))
                })
                .collect(),
            main_gain: bus_gains(instrument.main.gain_db, instrument.main.pan),
            main_target: bus_gains(instrument.main.gain_db, instrument.main.pan),
            main_remaining: 0,
            lfo_notes: lfo_notes.with_clock(clock.clone(), project.tempo_bpm),
            tempo_bpm: project.tempo_bpm,
            live_tempo_bpm: project.tempo_bpm,
            clock,
            fingerprint: hash.finish(),
            voice_fingerprint,
            velocity_fingerprint: velocity_fingerprint(project, track),
            held_sample: [0.0; 2],
            live_voices: Vec::new(),
            live_enabled: false,
            live_glide: LiveGlideHistory::default(),
            live_ready: std::array::from_fn(|pitch| {
                layers.iter().zip(&banks).all(|(layer, bank)| {
                    layer.sampler.as_ref().is_none_or(|s| !s.enabled)
                        || bank.as_ref().is_some_and(|b| b[pitch].is_some())
                })
            }),
            voices: (0..voice_count.max(1))
                .map(|_| Voice {
                    generation: 0,
                    active_last_sample: false,
                    sleeping: true,
                    panic_remaining: 0,
                    layers: layers
                        .iter()
                        .zip(&banks)
                        .zip(&split_sources)
                        .map(|((layer, bank), &split_source)| LayerVoice {
                            source_output: [0.0; 2],
                            mixed_output: [0.0; 2],
                            mixed_transition_from: [0.0; 2],
                            previous: [0.0; 2],
                            transition_from: [0.0; 2],
                            output: [0.0; 2],
                            noise: layer.noise.as_ref().map(|n| {
                                Box::new(daw_noise::Noise::new(
                                    n,
                                    ProcessingContext {
                                        sample_rate_hz: project.sample_rate_hz,
                                        max_block_frames: project.buffer_size_frames,
                                    },
                                ))
                            }),
                            noise_routes: layer
                                .noise
                                .iter()
                                .flat_map(|n| &n.modulations)
                                .map(|r| Route::new(*r, project.sample_rate_hz))
                                .collect(),
                            sampler_durations: layer
                                .sampler
                                .as_ref()
                                .map(|s| {
                                    let mut durations: Vec<_> = project
                                        .tempo_events()
                                        .into_iter()
                                        .filter_map(|e| {
                                            s.output_frames(project.sample_rate_hz, e.bpm)
                                                .map(|length| (e.bpm.to_bits(), length))
                                        })
                                        .collect();
                                    durations.sort_unstable();
                                    durations.dedup();
                                    durations
                                })
                                .unwrap_or_default(),
                            sampler: layer.sampler.as_ref().map(|s| {
                                daw_sampler::Sampler::with_bank(
                                    ProcessingContext {
                                        sample_rate_hz: project.sample_rate_hz,
                                        max_block_frames: project.buffer_size_frames,
                                    },
                                    s,
                                    bank.as_ref().unwrap().clone(),
                                )
                                .with_duration_banks(
                                    sampler_audio
                                        .get(&s.id)
                                        .into_iter()
                                        .flat_map(|p| p.duration_variants())
                                        .map(|(length, p)| {
                                            let mut bank: daw_sampler::SampleBank =
                                                std::array::from_fn(|_| None);
                                            for (offset, a) in p.variants() {
                                                let note =
                                                    i16::from(s.root_note) + i16::from(offset);
                                                if (0..=127).contains(&note) {
                                                    bank[note as usize] = Some(a.samples.clone());
                                                }
                                            }
                                            (length, std::sync::Arc::new(bank))
                                        })
                                        .collect(),
                                )
                            }),
                            sampler_routes: layer
                                .sampler
                                .iter()
                                .flat_map(|s| &s.modulations)
                                .map(|r| Route::new(*r, project.sample_rate_hz))
                                .collect(),
                            one_shot_target: layer
                                .sampler
                                .as_ref()
                                .is_some_and(|s| s.trigger == daw_core::SamplerTrigger::OneShot),
                            one_shot: layer
                                .sampler
                                .as_ref()
                                .is_some_and(|s| s.trigger == daw_core::SamplerTrigger::OneShot),
                            oscillator_level: daw_oscillator::OscillatorOutput::new(
                                layer.oscillator_level_db,
                                ProcessingContext {
                                    sample_rate_hz: project.sample_rate_hz,
                                    max_block_frames: project.buffer_size_frames,
                                },
                            )
                            .with_pitch(layer.oscillator_pitch_semitones)
                            .with_cents(layer.oscillator_cents),
                            oscillator_level_routes: layer
                                .oscillator_modulations
                                .iter()
                                .filter(|r| r.target.is_none())
                                .map(|r| Route::new(*r, project.sample_rate_hz))
                                .collect(),
                            sources: layer
                                .oscillators
                                .iter()
                                .map(|settings| OscillatorVoice {
                                    id: settings.id,
                                    routes: daw_unit_core::prepare_target_routes(
                                        &layer.oscillator_modulations,
                                        settings.id,
                                        project.sample_rate_hz,
                                    ),
                                    source: Oscillator::from_settings(
                                        settings,
                                        ProcessingContext {
                                            sample_rate_hz: project.sample_rate_hz,
                                            max_block_frames: project.buffer_size_frames,
                                        },
                                    )
                                    .with_glide(layer.oscillator_glide, project.sample_rate_hz),
                                    // Muted sources still advance; retain their saved gain for unmuting.
                                    gain: if settings.muted {
                                        0.0
                                    } else {
                                        linear_gain(settings.gain_db)
                                    },
                                    gain_target: if settings.muted {
                                        0.0
                                    } else {
                                        linear_gain(settings.gain_db)
                                    },
                                    gain_remaining: 0,
                                    transpose: settings.transpose,
                                    frequency: 440.0,
                                    frequency_target: 440.0,
                                    frequency_remaining: 0,
                                })
                                .collect(),
                            gain: layer_gains(layer, any_solo),
                            gain_target: layer_gains(layer, any_solo),
                            gain_remaining: 0,
                            gate: Envelope::new(
                                daw_core::EnvelopeSettings::legacy(),
                                ProcessingContext {
                                    sample_rate_hz: project.sample_rate_hz,
                                    max_block_frames: project.buffer_size_frames,
                                },
                            ),
                            amplitude_release_retired: true,
                            carries_clip_release: has_release(layer),
                            split_source,
                            amplitude: daw_amplitude::Amplitude::new(
                                &layer.amplitude,
                                ProcessingContext {
                                    sample_rate_hz: project.sample_rate_hz,
                                    max_block_frames: project.buffer_size_frames,
                                },
                            ),
                            contour: layer.amplitude.contour.map(|settings| {
                                Box::new(Control::private_contour(
                                    layer.id,
                                    settings,
                                    &layer.amplitude.modulations,
                                    ProcessingContext {
                                        sample_rate_hz: project.sample_rate_hz,
                                        max_block_frames: project.buffer_size_frames,
                                    },
                                ))
                            }),
                            routes: layer
                                .amplitude
                                .modulations
                                .iter()
                                .filter(|_| layer.amplitude.contour.is_none())
                                .map(|r| Route::new(*r, project.sample_rate_hz))
                                .collect(),
                        })
                        .collect(),
                    control_order: local_order.clone(),
                    controls: instrument
                        .envelope_destinations()
                        .filter(|(_, e)| e.mode == EnvelopeMode::PerNote)
                        .map(|(id, e)| {
                            Control::new(
                                id,
                                e,
                                ProcessingContext {
                                    sample_rate_hz: project.sample_rate_hz,
                                    max_block_frames: project.buffer_size_frames,
                                },
                            )
                        })
                        .collect(),
                    values: instrument
                        .envelope_destinations()
                        .filter(|(_, e)| e.mode == EnvelopeMode::PerNote)
                        .map(|(source, _)| ModulationValue {
                            source,
                            value: 0.0,
                            weight: 0.0,
                            range: daw_unit_core::ModulationRange::Unipolar,
                            behavior: daw_unit_core::ModulationBehavior::Contour,
                            release_age: None,
                        })
                        .collect(),
                    local_sources: daw_unit_core::ModulationSourceIndex::new(
                        instrument
                            .envelope_destinations()
                            .filter(|(_, e)| e.mode == EnvelopeMode::PerNote)
                            .map(|(id, _)| id),
                    ),
                    current: None,
                    scheduled_pitch: None,
                    arrangement_tail: false,
                    clip_gain: 1.0,
                    velocity: 0.0,
                    pitch: 69,
                    reconstructed_at: 0,
                    previous: [0.0; 2],
                    transition_from: [0.0; 2],
                    transition: 0,
                    fade_frames,
                    held_frames: 0,
                    note_duration_frames: None,
                    release_frames: 0,
                    shared_release_eligible: false,
                })
                .collect(),
            clip_ranges: super::schedule::Ranges::new(
                clips.iter().map(|p| (p.clip.start_frame, p.clip.end())),
            ),
            clips,
            sample_rate_hz: project.sample_rate_hz,
            last_clip: None,
            destination_start: None,
            last_repeat_pass: 0,
            next_event: 0,
            first_stop_in_pass: 0,
            audition_gate: None,
            shared: SharedControls::new(
                instrument
                    .envelope_destinations()
                    .filter(|(_, e)| e.mode != EnvelopeMode::PerNote)
                    .map(|(id, e)| {
                        Control::new(
                            id,
                            e,
                            ProcessingContext {
                                sample_rate_hz: project.sample_rate_hz,
                                max_block_frames: project.buffer_size_frames,
                            },
                        )
                    })
                    .collect(),
            )
            .with_providers(
                instrument
                    .lfo_destinations()
                    .map(|(id, lfo)| {
                        ProviderControl::lfo(
                            id.layer,
                            lfo,
                            ProcessingContext {
                                sample_rate_hz: project.sample_rate_hz,
                                max_block_frames: project.buffer_size_frames,
                            },
                        )
                    })
                    .chain(instrument.macro_modules().flat_map(|(layer, module)| {
                        module.controls.iter().map(move |control| {
                            ProviderControl::macro_control(
                                layer,
                                module,
                                control,
                                ProcessingContext {
                                    sample_rate_hz: project.sample_rate_hz,
                                    max_block_frames: project.buffer_size_frames,
                                },
                            )
                        })
                    }))
                    .collect(),
            ),
        };
        if carries_clips && !clip_release_capacity_exceeded && !runtime.shared.controls.is_empty() {
            runtime.detached_releases = (0..voice_count / clip_release_slots)
                .map(|_| DetachedRelease::new(&runtime.shared))
                .collect();
        }
        Some(runtime)
    }
    pub(super) fn set_macro_value(
        &mut self,
        source: ModulationSourceId,
        settings: daw_core::MacroSettings,
    ) {
        self.shared.set_macro_value(source, settings);
    }
    pub(super) fn refresh_effect_metadata(&mut self, track: &daw_core::Track) {
        if let Some(instrument) = &track.instrument {
            self.mono = super::track_processing::instrument_is_mono(instrument, &track.effects);
            self.has_bus_effects = self
                .layer_effects
                .iter()
                .any(|bus| !bus.settings.is_empty());
        }
    }
    pub fn bind_live_pitches(&mut self, track: Id, inputs: &super::LiveMidiPitches) {
        for clip in &mut self.clips {
            for pitch in &mut clip.pitches {
                pitch.input = inputs.bind(track, clip.clip.id, pitch.note);
            }
        }
    }
    pub fn compatible(&self, other: &Self) -> bool {
        self.fingerprint() == other.fingerprint() && self.compatible_procedural_edit(other)
    }

    pub(super) fn compatible_procedural_edit(&self, other: &Self) -> bool {
        self.detached_releases.len() == other.detached_releases.len()
            && self
                .detached_releases
                .first()
                .zip(other.detached_releases.first())
                .is_none_or(|(old, new)| old.compatible(new))
            && self.effect_latency == other.effect_latency
            && self.voice_fingerprint == other.voice_fingerprint
            && self.velocity_fingerprint == other.velocity_fingerprint
            && self.voices.len() == other.voices.len()
            && self.voice_layout_compatible(other)
            && self.parallel_latency == other.parallel_latency
            && self
                .layer_effects
                .iter()
                .zip(&other.layer_effects)
                .take(self.layer_effects.len() - 1)
                .all(|(a, b)| {
                    super::latency::chain_frames(&a.settings, self.sample_rate_hz)
                        == super::latency::chain_frames(&b.settings, self.sample_rate_hz)
                })
    }
    pub(super) fn amplitude_layout_compatible(&self, other: &Self) -> bool {
        let (first, second) = (&self.voices[0], &other.voices[0]);
        first.layers.len() == second.layers.len()
            && first.accepts_split_from(second)
            && second.accepts_split_from(first)
    }

    fn voice_state_compatible(&self, other: &Self) -> bool {
        self.fingerprint() == other.fingerprint() && self.voice_layout_compatible(other)
    }

    fn voice_layout_compatible(&self, other: &Self) -> bool {
        self.amplitude_layout_compatible(other)
            && self.layer_effects.len() == other.layer_effects.len()
            && self.control_modes().all(|a| {
                other
                    .control_modes()
                    .all(|b| a.source != b.source || a.mode == b.mode)
            })
    }
    pub(super) fn prepare_effect_insert(&mut self, effect: Id, delay: usize) {
        if let Some(layer) = self.layer_effects.iter_mut().find(|layer| {
            layer
                .settings
                .iter()
                .any(|candidate| candidate.id == effect)
        }) {
            layer.delay.prepare_splice(delay);
        }
    }
    pub(super) fn live_insert_copy_frames(&self, old: &Self) -> Option<usize> {
        if !self.voice_state_compatible(old) {
            return None;
        }
        let lead = self.parallel_latency.checked_sub(old.parallel_latency)? as usize;
        self.layer_effects
            .iter()
            .zip(&old.layer_effects)
            .take(self.layer_effects.len() - 1)
            .try_fold(0, |cost, (next, previous)| {
                Some(cost + next.delay.live_copy_frames(&previous.delay, lead)?)
            })
    }
    pub(super) fn live_removal_copy_frames(&self, old: &Self) -> Option<usize> {
        if !self.voice_state_compatible(old) {
            return None;
        }
        let drop = old.parallel_latency.checked_sub(self.parallel_latency)? as usize;
        self.layer_effects
            .iter()
            .zip(&old.layer_effects)
            .take(self.layer_effects.len() - 1)
            .try_fold(0, |cost, (next, previous)| {
                Some(cost + next.delay.removal_copy_frames(&previous.delay, drop)?)
            })
    }
    pub(super) fn prepare_move_delays(&mut self, old: &daw_core::InstrumentSettings) {
        let before = super::layer_effects::parallel_latency(old, self.sample_rate_hz);
        let count = self.layer_effects.len() - 1;
        for next in self.layer_effects.iter_mut().take(count) {
            if let Some(layer) = old.layers.iter().find(|layer| layer.id == next.id) {
                let intrinsic = super::latency::chain_frames(&layer.effects, self.sample_rate_hz)
                    + layer
                        .hosted
                        .as_ref()
                        .and_then(|source| source.settings())
                        .map_or(0, |settings| u64::from(settings.latency_frames));
                next.delay.prepare_move(
                    (before - intrinsic) as usize,
                    before,
                    self.parallel_latency,
                );
            }
        }
    }
    pub(super) fn move_copy_frames(&self, old: &Self) -> Option<usize> {
        if !self.voice_state_compatible(old) {
            return None;
        }
        self.layer_effects
            .iter()
            .zip(&old.layer_effects)
            .take(self.layer_effects.len() - 1)
            .try_fold(0, |cost, (next, previous)| {
                Some(
                    cost + next.delay.move_copy_frames(
                        &previous.delay,
                        old.parallel_latency,
                        self.parallel_latency,
                    )?,
                )
            })
    }
    pub(super) fn inherit_live_edit_delays(
        &mut self,
        prepared: &mut Self,
        removal: bool,
        moving: bool,
    ) {
        let layers = self.layer_effects.len() - 1;
        for (old, next) in self
            .layer_effects
            .iter_mut()
            .zip(&mut prepared.layer_effects)
            .take(layers)
        {
            if moving {
                next.delay.inherit_move(
                    &mut old.delay,
                    self.parallel_latency,
                    prepared.parallel_latency,
                );
            } else if removal {
                let drop = (self.parallel_latency - prepared.parallel_latency) as usize;
                next.delay.inherit_removal(&mut old.delay, drop);
            } else {
                let lead = (prepared.parallel_latency - self.parallel_latency) as usize;
                next.delay.inherit(&mut old.delay, lead);
            }
            std::mem::swap(&mut next.delay, &mut old.delay);
        }
        self.parallel_latency = prepared.parallel_latency;
    }
    fn control_modes(&self) -> impl Iterator<Item = &Control> {
        self.shared
            .controls
            .iter()
            .chain(self.voices.first().into_iter().flat_map(|v| &v.controls))
    }
    pub fn fingerprint(&self) -> u64 {
        self.fingerprint ^ self.velocity_fingerprint.rotate_left(17)
    }
    /// Retarget compatible voices before swapping them into the new renderer.
    /// All storage stays owned by the two prepared renderers; no DSP state is dropped here.
    pub fn retarget_controls(&mut self, prepared: &mut Self, keep_chain_owners: bool) {
        let fade_frames = (self.sample_rate_hz / 200).max(1);
        // Pitch-only edits retain the schedule shape and voice slots. Transfer the newly
        // prepared pitches/mailboxes while leaving envelopes, clocks and source phase alive.
        std::mem::swap(&mut self.clips, &mut prepared.clips);
        std::mem::swap(
            &mut self.transport_glide.intervals,
            &mut prepared.transport_glide.intervals,
        );
        self.transport_glide.target = None;
        for voice in &mut self.voices {
            voice.retune_scheduled_pitch(&self.clips);
        }
        for next in &mut prepared.layer_effects {
            for old in &mut self.layer_effects {
                if !keep_chain_owners || next.id == old.id {
                    next.chain.inherit_chain(&mut old.chain, &next.settings);
                }
            }
        }
        let idle = self.voices.iter().all(|v| !v.active_last_sample);
        for (old, next) in self
            .layer_effects
            .iter_mut()
            .zip(&mut prepared.layer_effects)
        {
            old.retarget(next, fade_frames, idle);
        }
        self.mono = prepared.mono;
        self.clip_release_loop_start = prepared.clip_release_loop_start;
        self.clip_release_loop_end = prepared.clip_release_loop_end;
        self.effect_latency = prepared.effect_latency;
        self.has_bus_effects = prepared.has_bus_effects;
        self.envelope_history = prepared.envelope_history;
        self.fingerprint = prepared.fingerprint;
        if self.main_target != prepared.main_target {
            self.main_target = prepared.main_target;
            self.main_remaining = fade_frames;
        }
        self.shared.retarget(&mut prepared.shared);
        for (old, next) in self
            .detached_releases
            .iter_mut()
            .zip(&mut prepared.detached_releases)
        {
            old.retarget(next);
        }
        std::mem::swap(&mut self.layer_index, &mut prepared.layer_index);
        std::mem::swap(&mut self.oscillator_index, &mut prepared.oscillator_index);
        // Adding the first LFO also installs its prepared note-origin schedule.
        std::mem::swap(&mut self.lfo_notes, &mut prepared.lfo_notes);
        self.live_ready = prepared.live_ready;
        Self::retarget_voices(
            self.voices
                .iter_mut()
                .zip(&mut prepared.voices)
                .chain(self.live_voices.iter_mut().zip(&mut prepared.live_voices)),
            &self.shared.values,
            fade_frames,
        );
    }

    fn retarget_voices<'a>(
        pairs: impl Iterator<Item = (&'a mut Voice, &'a mut Voice)>,
        shared_values: &[ModulationValue],
        fade_frames: u32,
    ) {
        for (voice, next) in pairs {
            voice.transfer_combined_contours(next);
            for n in &mut next.controls {
                if let Some(e) = voice.controls.iter_mut().find(|e| e.source == n.source) {
                    e.retarget(n);
                    std::mem::swap(e, n);
                } else if let Some(contour) =
                    voice
                        .layers
                        .iter_mut()
                        .zip(&next.layers)
                        .find_map(|(layer, prepared)| {
                            if prepared.split_source == Some(n.source) {
                                layer.contour.as_mut()
                            } else {
                                None
                            }
                        })
                {
                    contour.transfer_contour_to(n);
                } else if voice.held_frames > 0 {
                    n.envelope.note_on_with_duration(voice.note_duration_frames);
                    n.envelope.advance(voice.held_frames);
                    if voice.current.is_none() {
                        n.envelope.note_off();
                        n.envelope.advance(voice.release_frames);
                    }
                }
            }
            std::mem::swap(&mut voice.controls, &mut next.controls);
            std::mem::swap(&mut voice.values, &mut next.values);
            std::mem::swap(&mut voice.local_sources, &mut next.local_sources);
            std::mem::swap(&mut voice.control_order, &mut next.control_order);
            let idle = voice.transition == 0
                && voice.layers.iter().all(LayerVoice::is_idle)
                && voice.controls.iter().all(|e| e.envelope.is_idle())
                && next.layers.iter().all(LayerVoice::is_idle)
                && !shared_values
                    .iter()
                    .any(|v| v.owns_release(voice.shared_release_age()));
            // Wake a voice only if the new controls can extend its release.
            // An idle live slot must not enable monitoring of paused delay buffers.
            voice.sleeping &= idle;
            for (layer, next_layer) in voice.layers.iter_mut().zip(&mut next.layers) {
                std::mem::swap(
                    &mut layer.sampler_durations,
                    &mut next_layer.sampler_durations,
                );
                daw_unit_core::retarget_modulation_routes(
                    &mut layer.routes,
                    &mut next_layer.routes,
                );
                daw_unit_core::retarget_modulation_routes(
                    &mut layer.sampler_routes,
                    &mut next_layer.sampler_routes,
                );
                daw_unit_core::retarget_modulation_routes(
                    &mut layer.noise_routes,
                    &mut next_layer.noise_routes,
                );
                match (&mut layer.noise, &mut next_layer.noise) {
                    (Some(noise), Some(next)) if noise.compatible(next) => noise.retarget(next),
                    (old, next) => {
                        if let (Some(noise), Some(note)) = (next.as_mut(), voice.current) {
                            noise.trigger(note.as_u128());
                        }
                        std::mem::swap(old, next);
                    }
                }
                if layer.contour.is_some() != next_layer.contour.is_some() {
                    layer.amplitude.convert_contour(&next_layer.amplitude);
                    std::mem::swap(&mut layer.contour, &mut next_layer.contour);
                } else {
                    layer.amplitude.retarget(&next_layer.amplitude);
                    if let (Some(current), Some(next)) =
                        (&mut layer.contour, &mut next_layer.contour)
                    {
                        current.retarget(next);
                    }
                }
                layer.split_source = next_layer.split_source;
                layer.carries_clip_release = next_layer.carries_clip_release;
                layer
                    .oscillator_level
                    .retarget(&next_layer.oscillator_level);
                daw_unit_core::retarget_modulation_routes(
                    &mut layer.oscillator_level_routes,
                    &mut next_layer.oscillator_level_routes,
                );
                if idle {
                    layer.oscillator_level.reset();
                }
                // Trigger edits apply to new notes; held/released notes keep their gate behavior.
                layer.one_shot_target = next_layer.one_shot_target;
                if let (Some(s), Some(next)) = (&mut layer.sampler, &mut next_layer.sampler) {
                    s.retarget(next);
                    s.inherit_bank(next);
                }
                if idle {
                    layer.amplitude.reset();
                }
                if layer.gain_target != next_layer.gain_target {
                    layer.gain_target = next_layer.gain_target;
                    if idle {
                        // Future notes start at the new controls, including exact mute.
                        layer.gain = next_layer.gain_target;
                        layer.gain_remaining = 0;
                    } else {
                        layer.gain_remaining = fade_frames;
                    }
                }
                for target in &mut next_layer.sources {
                    if let Some(source) = layer.sources.iter_mut().find(|source| {
                        source.id == target.id && source.source.compatible(&target.source)
                    }) {
                        daw_unit_core::retarget_modulation_routes(
                            &mut source.routes,
                            &mut target.routes,
                        );
                        source.source.retarget(&target.source);
                        if source.transpose != target.transpose {
                            source.transpose = target.transpose;
                            source.frequency_target = note_frequency(voice.pitch, source.transpose);
                            source.frequency_remaining = fade_frames;
                        }
                        if source.gain_target != target.gain_target {
                            source.gain_target = target.gain_target;
                            source.gain_remaining = fade_frames;
                        }
                        std::mem::swap(source, target);
                    } else {
                        if let Some(note) = voice.current {
                            target.source.trigger(note.as_u128());
                        }
                        target.frequency = note_frequency(voice.pitch, target.transpose);
                        target.frequency_target = target.frequency;
                        target.source.set_frequency(target.frequency);
                        if !idle {
                            target.gain = 0.0;
                            target.gain_remaining = fade_frames;
                        }
                    }
                }
                std::mem::swap(&mut layer.sources, &mut next_layer.sources);
            }
        }
    }

    fn voice_sample<const SKIP_IDLE_SCHEDULED_MIX: bool, const SKIP_IDLE_LIVE_MIX: bool>(
        &mut self,
        frame: u64,
        loop_region: Option<(u64, u64)>,
        fade: f32,
        advance_voices: bool,
    ) -> [f32; 2] {
        let mut sum = [0.0; 2];
        self.layer_samples.fill([0.0; 2]);
        for bus in &mut self.layer_effects {
            bus.meter_sample = [0.0; 2];
            for source in bus
                .source_output
                .iter_mut()
                .chain(&mut bus.amplitude_output)
            {
                source.sample = [0.0; 2];
            }
        }
        if advance_voices {
            let context = self.lfo_notes.context(frame, self.tempo_bpm);
            self.shared
                .tick_clock(context, Some(&self.clock), loop_region);
            if self.clip_release_slots != 0 && !self.voices.is_empty() {
                for (bank, voices) in self
                    .detached_releases
                    .iter_mut()
                    .zip(self.voices.chunks_exact(self.clip_release_slots))
                {
                    if bank.age.is_some() && voices.iter().all(|voice| voice.sleeping) {
                        bank.age = None;
                    }
                    bank.tick(&self.shared, context);
                }
            }
        }
        let shared_release = self
            .shared
            .values
            .iter()
            .find(|v| v.owns_release(v.release_age))
            .and_then(|v| v.release_age);
        let live = self.live_active();
        let carries_clips = self.clip_release_slots != 0;
        let scheduled_gain = if live && !carries_clips {
            fade * self.tail_clip_gain
        } else {
            1.0
        };
        let fade = if live { 1.0 } else { fade };
        for (index, (is_live, voice)) in self
            .voices
            .iter_mut()
            .map(|v| (false, v))
            .chain(self.live_voices.iter_mut().map(|v| (true, v)))
            .enumerate()
            .take(if advance_voices { usize::MAX } else { 0 })
        {
            let portable_clip = carries_clips && !is_live && voice.scheduled_pitch.is_some();
            let gain = if portable_clip {
                voice.clip_gain
            } else if is_live {
                1.0
            } else {
                scheduled_gain
            };
            if voice.arrangement_tail
                && voice.panic_remaining == 0
                && voice.release_frames >= max_clip_release_frames(self.sample_rate_hz)
            {
                voice.panic_remaining = voice.fade_frames;
            }
            let (values, release) = if portable_clip && voice.arrangement_tail {
                self.detached_releases
                    .get(index / self.clip_release_slots)
                    .map_or((&self.shared.values, None), |bank| (&bank.values, bank.age))
            } else {
                (&self.shared.values, shared_release)
            };
            let mut idle = false;
            let sample = voice.sample(
                &self.clips,
                values,
                &self.shared.index,
                release,
                is_live && SKIP_IDLE_LIVE_MIX,
                || {
                    idle = if is_live {
                        SKIP_IDLE_LIVE_MIX
                    } else {
                        SKIP_IDLE_SCHEDULED_MIX
                    };
                },
            );
            // The idle branch has already advanced ages and cleared the voice taps.
            // At unity these voices would only add +0.0 to the mix and meters.
            if idle && gain == 1.0 {
                continue;
            }
            let mut weighted = [0.0; 2];
            let tap_gain = if portable_clip { 1.0 } else { gain };
            for ((sum, bus), layer) in self
                .layer_samples
                .iter_mut()
                .zip(&mut self.layer_effects)
                .zip(&voice.layers)
            {
                let gain = if portable_clip {
                    if voice.arrangement_tail {
                        if layer.carries_clip_release && layer.amplitude.shaping_active() {
                            gain
                        } else {
                            0.0
                        }
                    } else {
                        gain * if layer.carries_clip_release {
                            self.clip_fade_in
                        } else {
                            self.clip_fade_in.min(self.clip_fade_out)
                        }
                    }
                } else {
                    gain
                };
                for (ch, layer_sum) in sum.iter_mut().enumerate() {
                    *layer_sum += layer.output[ch] * gain;
                    bus.meter_sample[ch] += layer.mixed_output[ch] * gain;
                    weighted[ch] += layer.mixed_output[ch] * gain;
                    if !voice.arrangement_tail || layer.carries_clip_release {
                        if let Some(source) = &mut bus.source_output {
                            source.sample[ch] += layer.source_output[ch] * tap_gain;
                        }
                        if let Some(amplitude) = &mut bus.amplitude_output {
                            amplitude.sample[ch] += layer.output[ch] * tap_gain;
                        }
                    }
                }
            }
            for ch in 0..2 {
                sum[ch] += if portable_clip {
                    weighted[ch]
                } else {
                    sample[ch] * gain
                };
            }
        }
        for bus in &mut self.layer_effects {
            if self.block_sources && bus.source_is_hosted {
                continue;
            }
            for source in bus
                .source_output
                .iter_mut()
                .chain(&mut bus.amplitude_output)
            {
                if source.level.is_enabled() {
                    source.level.sample_output(source.sample);
                }
            }
        }
        if self.block_sources {
            self.block_source_fade = if !advance_voices {
                0.0
            } else if carries_clips {
                // Native source buffers are separate from the weighted portable inputs.
                self.tail_clip_gain * self.clip_fade_in.min(self.clip_fade_out)
            } else {
                fade
            };
            for source in &mut self.layer_samples {
                *source = source.map(|v| v * fade);
            }
            return [0.0; 2];
        }
        if self.has_bus_effects {
            sum = [0.0; 2];
            for (bus, input) in self.layer_effects.iter_mut().zip(&self.layer_samples) {
                let (sample, mono) = bus.chain.sample(
                    input.map(|v| v * fade),
                    Some(false),
                    frame,
                    self.tempo_bpm,
                    loop_region,
                    (&self.shared.values, Some(&self.shared.index)),
                );
                let (sample, _) = bus.delay.tick((sample, mono));
                let sample = bus.mix(sample);
                bus.meter_sample = sample;
                for ch in 0..2 {
                    sum[ch] += sample[ch];
                }
            }
        } else {
            sum = sum.map(|v| v * fade);
            for (bus, input) in self.layer_effects.iter_mut().zip(&self.layer_samples) {
                bus.chain.measure_input(input.map(|value| value * fade));
                bus.meter_sample = bus.meter_sample.map(|v| v * fade);
            }
        }
        let main = self.layer_effects.last_mut().expect("Main bus is prepared");
        main.chain
            .sample(
                sum,
                Some(false),
                super::latency::delayed_frame(frame, self.parallel_latency, loop_region),
                self.tempo_bpm,
                loop_region,
                (&self.shared.values, Some(&self.shared.index)),
            )
            .0
    }
    /// The block host schedules voices and publishes shared providers once per
    /// sample, then processes each layer and Output chain as complete blocks.
    pub(super) fn collect_block_sources(&mut self, enabled: bool) {
        self.block_sources = enabled;
    }
    pub(super) fn block_sources(&self) -> &[[f32; 2]] {
        &self.layer_samples
    }
    pub(super) fn block_source_fade(&self) -> f32 {
        self.block_source_fade
    }
    pub(super) fn block_output_gain(&self) -> [f32; 2] {
        self.block_output_gain
    }
    pub(super) fn block_notes(&self) -> impl Iterator<Item = (Option<Id>, u8, f32, u64)> + '_ {
        let start = if self.clip_release_slots == 0 {
            0
        } else {
            self.clip_release_offset
        };
        let count = if self.clip_release_slots == 0 {
            self.voices.len()
        } else {
            self.clip_release_slots
        };
        self.voices
            .iter()
            .skip(start)
            .take(count)
            .chain(&self.live_voices)
            .enumerate()
            .map(move |(i, v)| {
                let generation = if i < count {
                    v.generation
                        .wrapping_mul(self.voices.len() as u64)
                        .wrapping_add(start as u64)
                } else {
                    v.generation
                };
                (v.current, v.pitch, v.velocity, generation)
            })
    }
    pub(super) fn block_note_capacity(&self) -> usize {
        self.voices.len() + 128
    }
    pub(super) fn carries_clip_releases(&self) -> bool {
        self.clip_release_slots != 0
    }
    pub fn needs_envelope_history(&self) -> bool {
        self.envelope_history
    }
    pub fn effect_latency_compatible(&self, old: &Self) -> bool {
        self.effect_latency == old.effect_latency
            && self.parallel_latency == old.parallel_latency
            && (self.effect_latency == 0
                || (self.layer_index.len() == old.layer_index.len()
                    && self.layer_index.iter().all(|(id, &index)| {
                        old.layer_index.get(id).is_some_and(|&other| {
                            super::latency::chain_frames(
                                &self.layer_effects[index].settings,
                                self.sample_rate_hz,
                            ) == super::latency::chain_frames(
                                &old.layer_effects[other].settings,
                                old.sample_rate_hz,
                            )
                        })
                    })))
    }
    pub fn effect_latency(&self) -> u64 {
        self.effect_latency
    }
    pub fn inherit_track_effects(&mut self, previous: &mut super::effects::EffectChain) {
        for bus in &mut self.layer_effects {
            bus.chain.inherit_chain(previous, &bus.settings);
        }
    }
    pub fn inherit_into_track_effects(
        &mut self,
        next: &mut super::effects::EffectChain,
        settings: &[daw_core::EffectInstance],
    ) {
        for bus in &mut self.layer_effects {
            next.inherit_chain(&mut bus.chain, settings);
        }
    }
    pub fn envelope_snapshot(
        &self,
        id: ModulationSourceId,
        live_only: bool,
    ) -> Option<super::ModulationSnapshot> {
        let shared = if !live_only
            || (self.live_enabled || self.live_active()) && self.shared.live_contour_active()
        {
            self.shared.envelope(id)
        } else {
            None
        };
        let readings = shared
            .into_iter()
            .chain(self.envelope_voices(live_only).filter_map(|v| {
                v.controls
                    .iter()
                    .find(|e| e.source == id)
                    .map(|e| &e.envelope)
            }));
        Self::collect_envelope_snapshot(readings, live_only)
    }

    pub fn amplitude_envelope_snapshot(
        &self,
        layer: Id,
        live_only: bool,
    ) -> Option<super::ModulationSnapshot> {
        let index = self.layer_effects.iter().position(|bus| bus.id == layer)?;
        let readings = self.envelope_voices(live_only).filter_map(|voice| {
            voice
                .layers
                .get(index)?
                .contour
                .as_ref()
                .map(|c| &c.envelope)
        });
        Self::collect_envelope_snapshot(readings, live_only)
    }

    fn envelope_voices(&self, live_only: bool) -> impl Iterator<Item = &Voice> {
        let scheduled = if live_only {
            &[]
        } else {
            self.voices.as_slice()
        };
        scheduled
            .iter()
            .chain(&self.live_voices)
            .filter(|v| v.active_last_sample)
    }

    fn collect_envelope_snapshot<'a>(
        readings: impl Iterator<Item = &'a Envelope>,
        live_only: bool,
    ) -> Option<super::ModulationSnapshot> {
        let mut range = [f32::NAN; super::MODULATION_SNAPSHOT_SIZE];
        let mut found = false;
        let mut position = None;
        for envelope in readings {
            if live_only && envelope.is_idle() {
                continue;
            }
            found = true;
            position = position.or_else(|| envelope.plot_position());
            for (index, value) in envelope.modulation_values().into_iter().enumerate() {
                for edge in 0..2 {
                    let slot = index * 2 + edge;
                    if !range[slot].is_finite() {
                        range[slot] = value;
                    } else if edge == 0 {
                        range[slot] = range[slot].min(value);
                    } else {
                        range[slot] = range[slot].max(value);
                    }
                }
            }
        }
        if let Some(position) = position {
            range[super::ENVELOPE_PLOT_POSITION].copy_from_slice(&position);
        }
        found.then_some(range)
    }
    pub fn effect_band_snapshot(&self, id: Id, band: Id) -> Option<super::ModulationSnapshot> {
        self.layer_effects
            .iter()
            .find_map(|bus| bus.chain.band_modulation_values(id, band))
    }
    pub fn effect_snapshot(&self, id: Id) -> Option<super::ModulationSnapshot> {
        super::layer_effects::find(&self.layer_effects, id)
    }
    pub fn set_source_output_meter(
        &mut self,
        target: super::SourceOutputTarget,
        meter: std::sync::Arc<daw_unit_core::BandMeter<3>>,
    ) {
        if let Some(source) =
            self.layer_index
                .get(&target.layer)
                .and_then(|&i| match target.stage {
                    super::SourceOutputStage::Source => {
                        self.layer_effects[i].source_output.as_mut()
                    }
                    super::SourceOutputStage::Amplitude => {
                        self.layer_effects[i].amplitude_output.as_mut()
                    }
                })
            && source.unit == target.unit
        {
            source.level.attach_peak_prepared(meter);
        }
    }
    pub fn set_effect_meter(&mut self, id: Id, meter: &std::sync::Arc<daw_unit_core::PeakMeter>) {
        for bus in &mut self.layer_effects {
            bus.chain.set_meter(id, meter);
        }
    }
    pub fn bind_exciter_solo(
        &mut self,
        effect: Id,
        band: Id,
        solo: &std::sync::Arc<std::sync::atomic::AtomicBool>,
    ) {
        for bus in &mut self.layer_effects {
            bus.chain.bind_exciter_solo(effect, band, solo);
        }
    }
    pub fn set_individual_band_meter(
        &mut self,
        effect: Id,
        band: Id,
        meter: &std::sync::Arc<daw_unit_core::BandMeter<3>>,
    ) {
        for bus in &mut self.layer_effects {
            bus.chain.set_band_level_meter(effect, band, meter);
        }
    }
    pub fn set_loudness_meter(
        &mut self,
        id: Id,
        meter: &std::sync::Arc<daw_unit_core::LoudnessMeter>,
    ) {
        for bus in &mut self.layer_effects {
            bus.chain.set_loudness_meter(id, meter);
        }
    }
    pub fn inherit_analysis(&mut self, previous: &mut Self) {
        for next in &mut self.layer_effects {
            if let Some(old) = previous
                .layer_effects
                .iter_mut()
                .find(|old| old.id == next.id)
            {
                next.chain.inherit_analysis(&mut old.chain);
            }
        }
    }
    pub fn suspend_analysis(&mut self, value: bool) {
        for bus in &mut self.layer_effects {
            bus.chain.suspend_analysis(value);
        }
    }
    pub fn set_effect_spectrum_meter(
        &mut self,
        id: Id,
        meter: &std::sync::Arc<daw_unit_core::SpectrumMeter>,
    ) {
        for bus in &mut self.layer_effects {
            bus.chain.set_spectrum_meter(id, meter);
        }
    }
    pub fn set_effect_output_meter(
        &mut self,
        id: Id,
        meter: &std::sync::Arc<daw_unit_core::BandMeter<3>>,
    ) {
        for bus in &mut self.layer_effects {
            bus.chain.set_output_meter(id, meter);
        }
    }
    pub fn set_effect_band_meter(
        &mut self,
        id: Id,
        meter: &std::sync::Arc<daw_unit_core::BandMeter<3>>,
    ) {
        for bus in &mut self.layer_effects {
            bus.chain.set_band_meter(id, meter);
        }
    }
    pub fn provider_values(&self, id: daw_unit_core::ModulationSourceId) -> Option<[f32; 2]> {
        self.shared.provider_values(id)
    }
    pub fn modulation_sources(&self) -> &daw_unit_core::ModulationSourceIndex {
        &self.shared.index
    }
    pub fn modulation_values(&self) -> &[ModulationValue] {
        &self.shared.values
    }
    pub(super) fn configure_sidechains(&mut self, values: &[ModulationValue]) {
        self.shared.values.extend_from_slice(values);
        self.shared.index = daw_unit_core::ModulationSourceIndex::from_values(&self.shared.values);
    }
    pub(super) fn publish_sidechains(&mut self, values: &[ModulationValue]) {
        let start = self.shared.values.len() - values.len();
        self.shared.values[start..].copy_from_slice(values);
    }
    pub fn output_is_mono(&self) -> bool {
        self.mono
    }
    pub fn held_sample(&self) -> [f32; 2] {
        self.held_sample
    }
    pub fn reset(&mut self) {
        self.transport_glide.clear();
        self.live_glide = LiveGlideHistory::default();
        for voice in &mut self.live_voices {
            voice.reset();
        }
        self.loop_wrapped = false;
        self.audition_gate = None;
        self.tail_clip_gain = 1.0;
        self.clip_release_offset = 0;
        self.reuse_release_bank_after_wrap = false;
        self.clip_release_fault = false;
        for bank in &mut self.detached_releases {
            bank.age = None;
        }
        self.carried_stop_gain = None;
        self.shared.reset();
        self.beat_stopped = false;
        self.previous_stop_gain = 1.0;
        for bus in &mut self.layer_effects {
            bus.reset();
        }
        self.main_gain = self.main_target;
        self.main_remaining = 0;
        self.held_sample = [0.0; 2];
        for voice in &mut self.voices {
            voice.reset();
        }
        self.last_clip = None;
        self.destination_start = None;
    }
    pub(super) fn prepare_destination_start(&mut self, lead: u64, notes: DestinationNoteStart) {
        self.destination_start = Some((lead, notes));
        self.layer_samples.fill([0.0; 2]);
        self.block_source_fade = 0.0;
    }
    /// Control-worker only. Independent reserve; scheduled clips cannot steal these slots.
    pub fn prepare_live(&mut self) {
        if self.live_voices.is_empty()
            && let Some(template) = self.voices.first()
        {
            self.live_voices = (0..64)
                .map(|_| {
                    let mut v = template.clone();
                    v.reset();
                    v
                })
                .collect();
        }
    }
    pub fn inherit_live(&mut self, old: &mut Self) {
        self.live_enabled = old.live_enabled;
        if self.compatible(old) && self.live_voices.len() == old.live_voices.len() {
            let split_or_restore = self.voices[0]
                .layers
                .iter()
                .zip(&old.voices[0].layers)
                .any(|(next, previous)| next.contour.is_some() != previous.contour.is_some());
            let pairs = old.live_voices.iter_mut().zip(&mut self.live_voices);
            if split_or_restore {
                Self::retarget_voices(
                    pairs,
                    &old.shared.values,
                    (self.sample_rate_hz / 200).max(1),
                );
            } else {
                // Newly prepared exact pitches must reach every retained live slot.
                for (voice, prepared) in pairs {
                    for (layer, next) in voice.layers.iter_mut().zip(&mut prepared.layers) {
                        if let (Some(sampler), Some(bank)) = (&mut layer.sampler, &mut next.sampler)
                        {
                            sampler.inherit_bank(bank);
                        }
                        for source in &mut layer.sources {
                            if let Some(target) = next.sources.iter().find(|s| s.id == source.id) {
                                source.source.update_glide_timing(&target.source);
                            }
                        }
                    }
                }
            }
            std::mem::swap(&mut self.live_voices, &mut old.live_voices);
            self.shared.adopt_live(&old.shared);
            self.live_glide = old.live_glide;
        }
    }
    pub fn live_route(&mut self, enabled: bool) {
        if self.live_enabled && !enabled {
            self.release_live();
        }
        self.live_enabled = enabled;
    }
    pub fn release_live(&mut self) {
        self.live_glide = LiveGlideHistory::default();
        for voice in &mut self.live_voices {
            for layer in &mut voice.layers {
                layer.one_shot = false;
            }
            if voice.current.is_some() {
                self.shared.live_event(false);
            }
            voice.end_note();
            if !voice.sleeping {
                voice.panic_remaining = voice.fade_frames;
            }
        }
    }
    pub fn set_live_tempo(&mut self, bpm: f32) {
        self.live_tempo_bpm = bpm;
    }
    #[cfg(test)]
    fn live_note(
        &mut self,
        token: Id,
        attack: Option<(u8, u8)>,
        monitor: daw_core::MidiMonitor,
    ) -> bool {
        self.live_note_at(token, attack, monitor, None)
    }

    pub fn live_note_at(
        &mut self,
        token: Id,
        attack: Option<(u8, u8)>,
        monitor: daw_core::MidiMonitor,
        onset: Option<u64>,
    ) -> bool {
        if let Some((pitch, velocity)) = attack {
            if !monitor.allows_live_input(self.live_enabled)
                || !self
                    .live_ready
                    .get(usize::from(pitch))
                    .copied()
                    .unwrap_or(false)
            {
                return false;
            }
            let slot = self
                .live_voices
                .iter()
                .position(|v| v.sleeping)
                .or_else(|| {
                    self.live_voices
                        .iter()
                        .enumerate()
                        .max_by_key(|(_, v)| v.held_frames)
                        .map(|(i, _)| i)
                });
            if let Some(slot) = slot {
                let voice = &mut self.live_voices[slot];
                if voice.current.is_some() {
                    self.shared.live_event(false);
                }
                voice.sampler_tempo(self.live_tempo_bpm);
                let chord_window = u64::from(self.sample_rate_hz / 40);
                let origin = self.live_glide.attack(pitch, onset, chord_window);
                voice.note_on_with_duration(token, pitch, velocity, None, origin);
                self.shared.live_event(true);
                return true;
            }
            return false;
        }
        for voice in &mut self.live_voices {
            if voice.current == Some(token) {
                voice.end_note();
                self.shared.live_event(false);
            }
        }
        true
    }
    pub fn live_enabled(&self) -> bool {
        self.live_enabled
    }
    pub fn live_active(&self) -> bool {
        self.live_voices.iter().any(|v| !v.sleeping)
    }
    pub fn sample_live<const SKIP_IDLE_MIX: bool>(&mut self, frame: u64, paused: bool) -> [f32; 2] {
        // Preserve the paused provider history until this track has live input to process.
        let advance_voices = !paused
            || self.live_active()
            || (self.live_enabled && self.shared.live_release_active());
        // Scheduled notes are frozen while paused/stopped; only the live reserve advances.
        let mut scheduled = std::mem::take(&mut self.voices);
        std::mem::swap(&mut self.voices, &mut self.live_voices);
        let release_slots = std::mem::take(&mut self.clip_release_slots);
        let sample =
            self.voice_sample::<SKIP_IDLE_MIX, SKIP_IDLE_MIX>(frame, None, 1.0, advance_voices);
        self.clip_release_slots = release_slots;
        std::mem::swap(&mut self.voices, &mut self.live_voices);
        std::mem::swap(&mut self.voices, &mut scheduled);
        if self.main_remaining > 0 {
            for ch in 0..2 {
                self.main_gain[ch] +=
                    (self.main_target[ch] - self.main_gain[ch]) / self.main_remaining as f32;
            }
            self.main_remaining -= 1;
        }
        self.block_output_gain = self.main_gain;
        let sample = std::array::from_fn(|ch| sample[ch] * self.main_gain[ch]);
        for bus in &mut self.layer_effects {
            for (peak, value) in bus.peak.iter_mut().zip(bus.meter_sample) {
                *peak = peak.max(value.abs());
            }
        }
        sample
    }
    pub fn begin_note_audition(&mut self, pitch: u8) {
        self.clip_release_slots = 0;
        // The isolated preview keeps prepared voices/banks but bypasses clip scheduling.
        self.clips.clear();
        self.clip_ranges = super::schedule::Ranges::new(std::iter::empty());
        self.last_clip = None;
        self.shared.event(true, None);
        if let Some(voice) = self.voices.first_mut() {
            voice.note_on_with_duration(Id::new_v4(), pitch, 100, None, None);
        }
    }

    pub fn begin_beat_audition(&mut self) {
        // Reuse the compiled trigger (including mute/solo, pitch and duration).
        // Remove its clip boundary so normal note-off can leave a release/one-shot alive.
        let trigger = self.clips.first().and_then(|clip| {
            clip.events.iter().find_map(|event| {
                event.on.map(|(pitch, velocity)| {
                    (
                        clip_pitch(pitch, clip.clip.transpose),
                        velocity,
                        event.duration_frames,
                    )
                })
            })
        });
        self.clips.clear();
        self.clip_ranges = super::schedule::Ranges::new(std::iter::empty());
        self.last_clip = None;
        if let Some((pitch, velocity, duration)) = trigger {
            self.shared.event(true, Some(duration));
            if let Some(voice) = self.voices.first_mut() {
                voice.note_on(Id::new_v4(), pitch, velocity, duration);
            }
        }
    }

    pub fn begin_finite_audition(&mut self, gate: u64) {
        self.clip_release_slots = 0;
        // Chords and automatic Beat previews prepare simultaneous, equal-length
        // notes at frame zero. Their gate can be shorter than the trigger length.
        if let Some(clip) = self.clips.first() {
            for event in &clip.events {
                let Some((pitch, velocity)) = event.on else {
                    continue;
                };
                let start = clip.clip.start_frame;
                let end = self.clock.frame_for_signed_reference(
                    start,
                    i128::from(event.duration_frames),
                    self.tempo_bpm,
                );
                let duration = u64::try_from(end - i128::from(start)).unwrap_or(1).max(1);
                self.audition_gate = Some(gate.min(duration));
                self.shared.event(true, Some(duration));
                let voice = &mut self.voices[event.slot];
                voice.sampler_tempo(self.clock.tempo_at(start));
                voice.note_on(
                    event.note,
                    clip_pitch(pitch, clip.clip.transpose),
                    velocity,
                    duration,
                );
            }
        }
        self.clips.clear();
        self.clip_ranges = super::schedule::Ranges::new(std::iter::empty());
    }

    pub fn audition_active(&self) -> bool {
        self.voices.iter().any(|voice| !voice.sleeping)
    }

    /// Release note gates at a continuous wrap while retaining source/release state.
    pub fn wrap_loop(&mut self) {
        self.transport_glide.wrap();
        self.reuse_release_bank_after_wrap = false;
        let close = self.clip_release_slots != 0
            && self.last_clip.is_some_and(|id| {
                let destination = self
                    .clip_ranges
                    .at(self.clip_release_loop_start)
                    .map(|index| self.clips[index].clip.id);
                destination != Some(id)
                    || self.clips.iter().any(|clip| {
                        clip.clip.id == id && clip.clip.end() == self.clip_release_loop_end
                    })
            });
        if close {
            self.close_release_clip();
        } else {
            self.reuse_release_bank_after_wrap = self.last_clip.is_some();
            self.release_at_wrap();
        }
        self.last_clip = None;
        self.loop_wrapped = true;
    }
    pub(super) fn clip_release_fault(&self) -> bool {
        self.clip_release_fault
    }

    pub(super) fn release_capacity_exceeded(&self) -> bool {
        self.clip_release_capacity_exceeded
    }

    fn close_release_clip(&mut self) {
        let start = self.clip_release_offset;
        if let Some(voices) = self
            .voices
            .get_mut(start..start.saturating_add(self.clip_release_slots))
        {
            self.shared.end();
            for voice in voices.iter_mut().filter(|voice| !voice.sleeping) {
                voice.end_note();
                voice.arrangement_tail = true;
                for layer in &mut voice.layers {
                    layer.one_shot = false;
                }
            }
            if let Some(bank) = self
                .detached_releases
                .get_mut(start / self.clip_release_slots)
            {
                bank.capture(&self.shared);
                for voice in voices {
                    if voice.shared_release_age() != bank.age {
                        voice.shared_release_eligible = false;
                    }
                }
            }
        }
    }

    fn select_release_clip_bank(&mut self) {
        self.clip_release_offset = self
            .voices
            .chunks_exact(self.clip_release_slots)
            .position(|bank| bank.iter().all(|voice| voice.sleeping))
            .map_or(self.voices.len(), |index| index * self.clip_release_slots);
        self.clip_release_fault |= self.clip_release_offset == self.voices.len();
        if let Some(bank) = self
            .detached_releases
            .get_mut(self.clip_release_offset / self.clip_release_slots)
        {
            bank.age = None;
        }
    }

    fn release_at_wrap(&mut self) {
        self.end_scheduled_gates();
        let gain = self.previous_stop_gain;
        self.carried_stop_gain = (gain < 1.0).then_some(gain);
    }
    pub fn end_notes(&mut self) {
        self.transport_glide.clear();
        self.loop_wrapped = false;
        self.carried_stop_gain = None;
        self.end_scheduled_gates();
        self.last_clip = None;
    }
    fn end_scheduled_gates(&mut self) {
        self.shared.end();
        for voice in &mut self.voices {
            voice.end_note();
        }
    }
    /// Highest active voice gain. Voice summing is not part of the parameter value.
    pub fn amplitude_gain(&self, layer: Id) -> f32 {
        self.voices
            .iter()
            .chain(&self.live_voices)
            .filter(|voice| voice.active_last_sample)
            .filter_map(|voice| {
                self.layer_index
                    .get(&layer)
                    .and_then(|&i| voice.layers.get(i))
            })
            .map(|l| l.amplitude.effective_gain())
            .fold(0.0, f32::max)
    }
    /// Active-voice extrema: Level dB (0–1), combined Pitch semitones (2–3), Cents (4–5).
    pub fn oscillator_level_values(&self, layer: Id) -> [f32; 6] {
        let mut range = [
            f32::INFINITY,
            f32::NEG_INFINITY,
            f32::INFINITY,
            f32::NEG_INFINITY,
            f32::INFINITY,
            f32::NEG_INFINITY,
        ];
        for voice in self.voices.iter().filter(|v| v.active_last_sample) {
            if let Some(l) = self
                .layer_index
                .get(&layer)
                .and_then(|&i| voice.layers.get(i))
            {
                let gain = l.oscillator_level.effective_gain();
                let db = if gain > 0.0 {
                    20.0 * gain.log10()
                } else {
                    daw_core::SILENT_GAIN_DB
                };
                range[0] = range[0].min(db);
                range[1] = range[1].max(db);
                let pitch = l.oscillator_level.effective_pitch();
                range[2] = range[2].min(pitch);
                range[3] = range[3].max(pitch);
                let cents = l.oscillator_level.effective_cents();
                range[4] = range[4].min(cents);
                range[5] = range[5].max(cents);
            }
        }
        range.map(|v| if v.is_finite() { v } else { f32::NAN })
    }
    /// Active-voice extrema: transpose (0–1), gain dB (2–3), Cents (4–5), Width percent (6–7).
    /// Exclude MIDI pitch, velocity and layer mixing.
    pub fn oscillator_values(&self, layer: Id, oscillator: Id) -> [f32; 8] {
        let mut range = [
            f32::INFINITY,
            f32::NEG_INFINITY,
            f32::INFINITY,
            f32::NEG_INFINITY,
            f32::INFINITY,
            f32::NEG_INFINITY,
            f32::INFINITY,
            f32::NEG_INFINITY,
        ];
        for voice in self.voices.iter().filter(|v| v.active_last_sample) {
            if let Some(source) = self
                .layer_index
                .get(&layer)
                .and_then(|&i| voice.layers.get(i))
                .and_then(|l| {
                    self.oscillator_index
                        .get(&(layer, oscillator))
                        .and_then(|&i| l.sources.get(i))
                })
            {
                let pitch = 12.0 * (source.frequency / note_frequency(voice.pitch, 0)).log2()
                    + source.source.pitch_offset();
                range[0] = range[0].min(pitch);
                range[1] = range[1].max(pitch);
                let gain = source.source.effective_gain();
                let db = if gain > 0.0 {
                    20.0 * gain.log10()
                } else {
                    daw_core::SILENT_GAIN_DB
                };
                range[2] = range[2].min(db);
                range[3] = range[3].max(db);
                let cents = source.source.effective_cents();
                range[4] = range[4].min(cents);
                range[5] = range[5].max(cents);
                let width = source.source.effective_width();
                range[6] = range[6].min(width);
                range[7] = range[7].max(width);
            }
        }
        range.map(|v| if v.is_finite() { v } else { f32::NAN })
    }
    pub fn noise_snapshot(&self, layer: Id) -> Option<[f32; 6]> {
        let index = *self.layer_index.get(&layer)?;
        let mut values = [
            f32::INFINITY,
            f32::NEG_INFINITY,
            f32::INFINITY,
            f32::NEG_INFINITY,
            f32::INFINITY,
            f32::NEG_INFINITY,
        ];
        let mut found = false;
        for voice in self.voices.iter().filter(|v| v.active_last_sample) {
            if let Some(noise) = &voice.layers[index].noise {
                found = true;
                for (i, value) in noise.values().into_iter().enumerate() {
                    values[2 * i] = values[2 * i].min(value);
                    values[2 * i + 1] = values[2 * i + 1].max(value);
                }
            }
        }
        found.then_some(values)
    }
    /// Active Sampler gain extrema in dB. Exclude velocity, boundary fades and Amplitude.
    pub fn sampler_gain(&self, layer: Id) -> [f32; 2] {
        let mut range = [f32::INFINITY, f32::NEG_INFINITY];
        for sampler in self
            .voices
            .iter()
            .chain(&self.live_voices)
            .filter(|v| v.active_last_sample)
            .filter_map(|v| self.layer_index.get(&layer).and_then(|&i| v.layers.get(i)))
            .filter_map(|l| l.sampler.as_ref())
            .filter(|s| s.active())
        {
            let gain = sampler.effective_gain();
            let db = if gain > 0.0 {
                20.0 * gain.log10()
            } else {
                daw_core::SILENT_GAIN_DB
            };
            range[0] = range[0].min(db);
            range[1] = range[1].max(db);
        }
        range.map(|v| if v.is_finite() { v } else { f32::NAN })
    }
    pub fn granular_snapshot(&self, layer: Id) -> Option<super::ModulationSnapshot> {
        let mut result = [f32::NAN; super::MODULATION_SNAPSHOT_SIZE];
        let sampler = self
            .voices
            .iter()
            .chain(&self.live_voices)
            .filter(|v| v.active_last_sample)
            .filter_map(|v| self.layer_index.get(&layer).and_then(|&i| v.layers.get(i)))
            .filter_map(|l| l.sampler.as_ref())
            .find(|s| s.active() && s.granular_snapshot().is_some())?;
        let (values, positions) = sampler.granular_snapshot()?;
        result[0] = sampler.position().map_or(f32::NAN, |p| p as f32);
        result[1..3].copy_from_slice(&self.sampler_gain(layer));
        result[3..11].copy_from_slice(&values);
        result[11..27].copy_from_slice(&positions);
        Some(result)
    }
    pub fn sampler_position(&self, layer: Id) -> f32 {
        self.voices
            .iter()
            .chain(&self.live_voices)
            .filter(|v| v.active_last_sample)
            .filter_map(|v| self.layer_index.get(&layer).and_then(|&i| v.layers.get(i)))
            .filter_map(|l| l.sampler.as_ref())
            .filter_map(|s| s.position())
            .max()
            .map_or(f32::NAN, |p| p as f32)
    }
    #[cfg(test)]
    pub fn sample(&mut self, frame: u64) -> [f32; 2] {
        self.sample_in_region(frame, None)
    }
    pub fn sample_in_region(&mut self, frame: u64, loop_region: Option<(u64, u64)>) -> [f32; 2] {
        self.sample_in_region_with_mix::<true>(frame, loop_region)
    }

    fn sample_in_region_with_mix<const SKIP_IDLE_LIVE_MIX: bool>(
        &mut self,
        frame: u64,
        loop_region: Option<(u64, u64)>,
    ) -> [f32; 2] {
        if let Some((lead, _)) = &mut self.destination_start
            && *lead > 0
        {
            *lead -= 1;
            return [0.0; 2];
        }
        let destination_notes = self.destination_start.take().map(|(_, notes)| notes);
        let next_onset = destination_notes == Some(DestinationNoteStart::NextOnset);
        let held_only = destination_notes == Some(DestinationNoteStart::HeldNotes);
        if self.audition_gate.is_some_and(|gate| frame >= gate) {
            self.audition_gate = None;
            self.end_notes();
        }
        let live_gain = if self.live_active() { 1.0 } else { 0.0 };
        let wrapped = self.loop_wrapped;
        let retain_tails = loop_region.is_some();
        if !retain_tails {
            self.transport_glide.clear();
        }
        let carries_clips = self.clip_release_slots != 0;
        let clip_position = self.clip_ranges.at(frame).and_then(|index| {
            let clip = &self.clips[index].clip;
            if carries_clips && clip.length_frames < 2 {
                return None;
            }
            let local =
                self.clock
                    .sample_reference_position(clip.start_frame, frame, self.tempo_bpm);
            let pass = clip.repeat.map_or(0, |repeat| {
                (u128::from(local) + u128::from(repeat.phase_frame))
                    / u128::from(repeat.length_frames)
            });
            Some((index, local, pass))
        });
        let changes_clip = clip_position.map(|(i, _, _)| self.clips[i].clip.id) != self.last_clip;
        if carries_clips && changes_clip {
            if self.last_clip.is_some() {
                self.close_release_clip();
            }
            if clip_position.is_some() && !self.reuse_release_bank_after_wrap {
                self.select_release_clip_bank();
            }
        }
        let repeat_wrapped = clip_position.is_some_and(|(index, _, pass)| {
            self.last_clip == Some(self.clips[index].clip.id) && pass > self.last_repeat_pass
        });
        if repeat_wrapped {
            self.release_at_wrap();
        }
        let carried_gain = if let Some(gain) = &mut self.carried_stop_gain {
            *gain = (*gain - 1.0 / (self.sample_rate_hz / 200).max(1) as f32).max(0.0);
            if *gain == 0.0 && !self.beat_stopped {
                for voice in &mut self.voices {
                    voice.reset();
                }
                self.shared.end();
                self.beat_stopped = true;
            }
            *gain
        } else {
            1.0
        };

        let mut clip_gain = if retain_tails {
            self.tail_clip_gain
        } else {
            1.0
        };
        let sample = if let Some((index, local_reference, repeat_pass)) = clip_position {
            // Preserve the wrap marker across a leading gap until scheduling resumes.
            self.loop_wrapped = false;
            self.reuse_release_bank_after_wrap = false;
            let prepared = &self.clips[index];
            let clip = &prepared.clip;
            clip_gain = linear_gain(clip.gain_db);
            self.tail_clip_gain = clip_gain;
            self.clip_fade_in = 1.0;
            self.clip_fade_out = 1.0;
            if carries_clips && !retain_tails {
                let length = clip.length_frames;
                let local = frame - clip.start_frame;
                let ramp = u64::from(self.sample_rate_hz / 200)
                    .max(1)
                    .min(length / 2)
                    .max(1);
                self.clip_fade_in = if length < 2 {
                    0.0
                } else {
                    (local as f32 / ramp as f32).min(1.0)
                };
                self.clip_fade_out = ((length - 1 - local) as f32 / ramp as f32).min(1.0);
            }
            let position = clip.source_frame(local_reference);
            let occurrence = |event: &NoteEvent| {
                let start_ref = i128::from(local_reference)
                    + i128::from(output_frame(clip, event.frame))
                    - i128::from(position);
                let start = self.clock.frame_for_signed_reference(
                    clip.start_frame,
                    start_ref,
                    self.tempo_bpm,
                );
                let end = self.clock.frame_for_signed_reference(
                    clip.start_frame,
                    start_ref + i128::from(event.duration_frames),
                    self.tempo_bpm,
                );
                (
                    start,
                    end,
                    u64::try_from(end - start).unwrap_or(u64::MAX).max(1),
                )
            };
            let source = clip
                .stretch
                .map_or(position, |s| s.original_frame(position));
            let restarted = self.last_clip != Some(clip.id) || repeat_wrapped;
            if restarted {
                self.first_stop_in_pass = if next_onset {
                    prepared
                        .stops
                        .partition_point(|stop| output_frame(clip, *stop) < position)
                } else if repeat_wrapped {
                    prepared.stops.partition_point(|stop| {
                        output_frame(clip, *stop) < clip.source_offset_frame
                    })
                } else {
                    0
                };
            }
            if restarted && !wrapped && !repeat_wrapped && !next_onset {
                self.carried_stop_gain = None;
                self.beat_stopped = false;
                self.previous_stop_gain = 1.0;
                self.next_event = prepared.events.partition_point(|e| e.frame <= source);
                let state = self
                    .next_event
                    .checked_sub(1)
                    .map_or_else(Default::default, |i| prepared.note_states[i]);
                let state = if held_only { state.held_only() } else { state };
                let chase_prefix = !carries_clips || frame > clip.start_frame;
                let preserve_live_release = if !chase_prefix {
                    false
                } else if self.clock.is_constant() {
                    self.shared.reconstruct(state, position)
                } else {
                    let source_zero = self.clock.frame_for_signed_reference(
                        clip.start_frame,
                        i128::from(local_reference) - i128::from(position),
                        self.tempo_bpm,
                    );
                    let bias = source_zero.saturating_neg().max(0);
                    let map = |source: u64| {
                        self.clock
                            .frame_for_signed_reference(
                                clip.start_frame,
                                i128::from(local_reference) + i128::from(source)
                                    - i128::from(position),
                                self.tempo_bpm,
                            )
                            .saturating_add(bias)
                            .clamp(0, i128::from(u64::MAX)) as u64
                    };
                    self.shared.reconstruct(
                        state.mapped(map),
                        i128::from(frame)
                            .saturating_add(bias)
                            .min(i128::from(u64::MAX)) as u64,
                    )
                };
                let reset_start = if carries_clips {
                    self.clip_release_offset
                } else {
                    0
                };
                let reset_count = if carries_clips {
                    self.clip_release_slots
                } else {
                    self.voices.len()
                };
                for (slot, voice) in self
                    .voices
                    .iter_mut()
                    .skip(reset_start)
                    .take(reset_count)
                    .enumerate()
                {
                    voice.reset();
                    let event = prepared.slot_starts.get(slot).and_then(|starts| {
                        let next = starts.partition_point(|&i| prepared.events[i].frame <= source);
                        next.checked_sub(1).map(|i| &prepared.events[starts[i]])
                    });
                    if let Some(event) = event {
                        let (pitch, velocity) = event.on.unwrap();
                        let pitch = clip_pitch(pitch, clip.transpose);
                        let (absolute_start, absolute_end, duration) = occurrence(event);
                        if (!chase_prefix || held_only) && i128::from(frame) >= absolute_end {
                            continue;
                        }
                        if !chase_prefix {
                            self.shared.event(true, Some(duration));
                        }
                        let elapsed = u64::try_from((i128::from(frame) - absolute_start).max(0))
                            .unwrap_or(u64::MAX);
                        let start = 0;
                        let end = duration;
                        voice.sampler_tempo(self.clock.tempo_at(absolute_start.max(0) as u64));
                        voice.note_on_with_duration(
                            event.note,
                            pitch,
                            velocity,
                            Some(duration),
                            self.transport_glide.origin(
                                &self.clips,
                                (index, repeat_pass),
                                event,
                                absolute_start,
                                elapsed,
                                loop_region.filter(|_| absolute_start == i128::from(frame)),
                            ),
                        );
                        voice.clip_gain = clip_gain;
                        voice.scheduled_pitch = Some(prepared.scheduled_pitch(index, event));
                        voice.advance_envelopes(elapsed.min(end).saturating_sub(start));
                        voice.reconstructed_at = start;
                        if i128::from(frame) >= absolute_end {
                            voice.end_note();
                            if preserve_live_release {
                                voice.shared_release_eligible = false;
                            }
                            voice.advance_envelopes(elapsed - end);
                            voice.reconstructed_at = end;
                        }
                    } else {
                        voice.advance_envelopes(position);
                    }
                }
            } else {
                if next_onset {
                    self.next_event = prepared
                        .events
                        .partition_point(|event| output_frame(clip, event.frame) < position);
                } else if repeat_wrapped {
                    // Admit only events in this pass, including events crossed by
                    // the first sample when the musical clock skips source frames.
                    self.next_event = prepared.events.partition_point(|e| {
                        output_frame(clip, e.frame) < clip.source_offset_frame
                    });
                } else if restarted {
                    self.next_event = prepared.events.partition_point(|e| e.frame < source);
                }
                while let Some(event) = prepared
                    .events
                    .get(self.next_event)
                    .filter(|e| e.frame <= source)
                {
                    let offset = if carries_clips {
                        self.clip_release_offset
                    } else {
                        0
                    };
                    let Some(voice) = self.voices.get_mut(offset.saturating_add(event.slot)) else {
                        self.next_event += 1;
                        continue;
                    };
                    if let Some((pitch, velocity)) = event.on {
                        self.beat_stopped = false;
                        self.carried_stop_gain = None;
                        // Choke gain is outside the voice so effect tails survive.
                        // Capture it once before a new hit removes that multiplier.
                        if self.previous_stop_gain != 1.0 {
                            voice.attenuate_previous(std::mem::replace(
                                &mut self.previous_stop_gain,
                                1.0,
                            ));
                        }
                        voice.sampler_tempo(self.clock.tempo_at(frame));
                        let (start, _, duration) = occurrence(event);
                        if voice.current.is_some() {
                            voice.end_note();
                            self.shared.event(false, None);
                        }
                        self.shared.event(true, Some(duration));
                        let age =
                            u64::try_from((i128::from(frame) - start).max(0)).unwrap_or(u64::MAX);
                        voice.note_on_with_duration(
                            event.note,
                            clip_pitch(pitch, clip.transpose),
                            velocity,
                            Some(duration),
                            self.transport_glide.origin(
                                &self.clips,
                                (index, repeat_pass),
                                event,
                                start,
                                age,
                                loop_region,
                            ),
                        );
                        voice.clip_gain = clip_gain;
                        voice.scheduled_pitch = Some(prepared.scheduled_pitch(index, event));
                    } else if voice.current == Some(event.note) {
                        voice.end_note();
                        self.shared.event(false, None);
                    }
                    self.next_event += 1;
                }
            }
            self.last_clip = Some(clip.id);
            self.last_repeat_pass = repeat_pass;
            let mut stop_gain = if self.carried_stop_gain.is_some() {
                carried_gain
            } else {
                1.0
            };
            if let Some(stop) = prepared
                .stops
                .partition_point(|f| *f <= source)
                .checked_sub(1)
                .filter(|index| *index >= self.first_stop_in_pass)
                .map(|i| prepared.stops[i])
            {
                let latest_note = prepared.slot_starts.first().and_then(|starts| {
                    starts
                        .partition_point(|i| prepared.events[*i].frame <= source)
                        .checked_sub(1)
                        .map(|i| prepared.events[starts[i]].frame)
                });
                if latest_note.is_none_or(|note| stop >= note) {
                    let age = position.saturating_sub(output_frame(clip, stop));
                    let fade_frames = u64::from((self.sample_rate_hz / 200).max(1));
                    // A new stop must not restore a choke already carried across the wrap.
                    stop_gain =
                        stop_gain.min(1.0 - (age.min(fade_frames) as f32 / fade_frames as f32));
                    if age >= fade_frames && !self.beat_stopped {
                        for voice in &mut self.voices {
                            voice.reset();
                        }
                        self.shared.end();
                        self.beat_stopped = true;
                    }
                }
            }
            self.previous_stop_gain = stop_gain;
            // Retained voices remain continuous at the repeat seam. Voice
            // retriggers have their own transition, and the clip keeps its edge fades.
            let fade = stop_gain
                * if retain_tails || carries_clips {
                    1.0
                } else {
                    clip.fades.gain(
                        frame - clip.start_frame,
                        clip.length_frames,
                        self.sample_rate_hz,
                    )
                };
            self.voice_sample::<false, SKIP_IDLE_LIVE_MIX>(frame, loop_region, fade, true)
        } else {
            if carries_clips {
                self.clip_fade_in = 0.0;
            }
            if self.last_clip.take().is_some() && !carries_clips {
                if retain_tails {
                    self.end_scheduled_gates();
                } else {
                    self.shared.reset_notes();
                    // Clip fades have already reached zero; do not resurrect a release tail in a gap.
                    for voice in &mut self.voices {
                        voice.reset();
                    }
                }
            }
            self.previous_stop_gain = carried_gain;
            self.voice_sample::<false, SKIP_IDLE_LIVE_MIX>(frame, loop_region, carried_gain, true)
        };
        if self.main_remaining > 0 {
            for ch in 0..2 {
                self.main_gain[ch] +=
                    (self.main_target[ch] - self.main_gain[ch]) / self.main_remaining as f32;
            }
            self.main_remaining -= 1;
        }
        let sample = std::array::from_fn(|ch| {
            sample[ch]
                * self.main_gain[ch]
                * if carries_clips || live_gain > 0.0 {
                    1.0
                } else {
                    clip_gain
                }
        });
        self.block_output_gain = self.main_gain.map(|v| {
            v * if carries_clips || live_gain > 0.0 {
                1.0
            } else {
                clip_gain
            }
        });
        // Read-only pre-track monitoring: regular buses include clip gain; Output
        // includes its own gain/pan and clip gain. No monitor changes the audio sum.
        let regular = self.layer_samples.len();
        for (index, bus) in self.layer_effects.iter_mut().enumerate() {
            let reading = if index == regular {
                sample
            } else {
                bus.meter_sample
                    .map(|v| v * if carries_clips { 1.0 } else { clip_gain })
            };
            for (peak, value) in bus.peak.iter_mut().zip(reading) {
                *peak = peak.max(value.abs());
            }
        }
        self.held_sample = sample;
        sample
    }
    pub fn reset_layer_peaks(&mut self) {
        for bus in &mut self.layer_effects {
            bus.peak = [0.0; 2];
            bus.chain.input_peak = [0.0; 2];
        }
    }
    pub(super) fn layer_effect_input_peaks(&self) -> impl Iterator<Item = (Id, [f32; 2])> + '_ {
        self.layer_effects
            .iter()
            .map(|bus| (bus.id, bus.chain.input_peak))
    }
    pub fn layer_peaks(&self) -> impl Iterator<Item = (Id, [f32; 2])> + '_ {
        self.layer_effects.iter().map(|bus| (bus.id, bus.peak))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use daw_core::{Edit, MidiNote, MidiPattern};

    #[test]
    fn playing_idle_live_mix_preserves_loop_releases_and_voice_meters() {
        let mut project = Project::default();
        let track = project.add_midi_track().unwrap();
        let clip = project.add_midi_pattern(track, 0).unwrap();
        project
            .edit(Edit::ReplaceMidiPattern {
                clip_id: clip,
                pattern: MidiPattern {
                    length_ticks: 960,
                    notes: vec![
                        MidiNote {
                            id: Id::new_v4(),
                            start_tick: 0,
                            length_ticks: 480,
                            pitch: 55,
                            velocity: 127,
                        },
                        MidiNote {
                            id: Id::new_v4(),
                            start_tick: 480,
                            length_ticks: 480,
                            pitch: 60,
                            velocity: 100,
                        },
                    ],
                },
            })
            .unwrap();
        let repeat_length = project.midi_frame(960);
        let end = 2 * repeat_length;
        let owner = &mut project.tracks[0];
        owner.clips[0].length_frames = end;
        owner.clips[0].repeat = Some(daw_core::ClipLoop {
            length_frames: repeat_length,
            phase_frame: 0,
        });
        let instrument = owner.instrument.as_mut().unwrap();
        instrument.layers[0]
            .effects
            .push(daw_core::EffectInstance::ambient_reverb());
        project.transport.r#loop = daw_core::Loop {
            enabled: true,
            start_frame: 0,
            end_frame: end,
        };
        let mut baseline = MidiTrackRuntime::new(&project, &project.tracks[0]).unwrap();
        baseline.prepare_live();
        let mut candidate = baseline.clone();
        let token = Id::new_v4();
        let dense_notes: [Id; 64] = std::array::from_fn(|_| Id::new_v4());
        for ordinal in 0..2 * end + 512 {
            let frame = ordinal % end;
            for runtime in [&mut baseline, &mut candidate] {
                if ordinal != 0 && frame == 0 {
                    runtime.wrap_loop();
                }
                match ordinal {
                    16_000 => {
                        runtime.live_route(true);
                        assert!(runtime.live_note(
                            token,
                            Some((67, 100)),
                            daw_core::MidiMonitor::Auto,
                        ));
                    }
                    23_000 => {
                        assert!(runtime.live_note(token, None, daw_core::MidiMonitor::Auto));
                    }
                    31_000 => runtime.live_route(false),
                    43_000 => {
                        runtime.live_route(true);
                        for (&token, pitch) in dense_notes.iter().zip(36..100) {
                            assert!(runtime.live_note(
                                token,
                                Some((pitch, 80)),
                                daw_core::MidiMonitor::Auto,
                            ));
                        }
                        assert_eq!(
                            runtime
                                .live_voices
                                .iter()
                                .filter(|v| v.current.is_some())
                                .count(),
                            dense_notes.len()
                        );
                    }
                    47_000 => {
                        for &token in &dense_notes {
                            assert!(runtime.live_note(token, None, daw_core::MidiMonitor::Auto));
                        }
                    }
                    _ => {}
                }
            }
            let region = Some((0, end));
            let expected = baseline.sample_in_region_with_mix::<false>(frame, region);
            let actual = candidate.sample_in_region(frame, region);
            assert_eq!(actual.map(f32::to_bits), expected.map(f32::to_bits));
            if ordinal == 23_000 || ordinal == end {
                assert!(candidate.live_active());
            }
            assert!(candidate.layer_peaks().eq(baseline.layer_peaks()));
            for (actual, expected) in candidate.layer_effects.iter().zip(&baseline.layer_effects) {
                assert_eq!(actual.meter_sample, expected.meter_sample);
                for (actual, expected) in [
                    (&actual.source_output, &expected.source_output),
                    (&actual.amplitude_output, &expected.amplitude_output),
                ] {
                    assert_eq!(
                        actual.as_ref().map(|tap| tap.sample.map(f32::to_bits)),
                        expected.as_ref().map(|tap| tap.sample.map(f32::to_bits)),
                    );
                }
            }
        }
        assert!(!baseline.clip_release_fault() && !candidate.clip_release_fault());
        assert_eq!(candidate.live_voices.len(), 64);
        for (actual, expected) in candidate.live_voices.iter().zip(&baseline.live_voices) {
            assert_eq!(actual.held_frames, expected.held_frames);
            assert_eq!(actual.release_frames, expected.release_frames);
            assert_eq!(actual.sleeping, expected.sleeping);
            assert_eq!(
                actual.shared_release_eligible,
                expected.shared_release_eligible
            );
        }
    }

    #[test]
    fn stopped_idle_voice_mix_preserves_first_note_release_and_meters() {
        let mut project = Project::default();
        project.add_midi_track().unwrap();
        let mut instrument: daw_core::InstrumentSettings =
            daw_core::OscillatorSettings::default().into();
        let mut layer = daw_core::InstrumentLayerSettings::default();
        layer.oscillators.push(Default::default());
        layer.install_amplitude_envelope();
        layer
            .effects
            .push(daw_core::EffectInstance::ambient_reverb());
        instrument.layers.push(layer);
        project.tracks[0].instrument = Some(instrument);
        let mut baseline = MidiTrackRuntime::new(&project, &project.tracks[0]).unwrap();
        baseline.prepare_live();
        baseline.live_route(true);
        let mut candidate = baseline.clone();
        let token = Id::new_v4();
        let mut audible = false;
        for frame in 0..48_000 {
            match frame {
                4096 | 24_000 => {
                    for runtime in [&mut baseline, &mut candidate] {
                        assert!(runtime.live_note(
                            token,
                            Some((60, 100)),
                            daw_core::MidiMonitor::Auto,
                        ));
                    }
                }
                8192 | 26_000 => {
                    for runtime in [&mut baseline, &mut candidate] {
                        assert!(runtime.live_note(token, None, daw_core::MidiMonitor::Auto));
                    }
                }
                _ => {}
            }
            let paused = frame >= 16_000;
            let expected = baseline.sample_live::<false>(frame, paused);
            let actual = candidate.sample_live::<true>(frame, paused);
            assert!(actual.iter().all(|sample| sample.is_finite()));
            assert_eq!(actual.map(f32::to_bits), expected.map(f32::to_bits));
            audible |= actual != [0.0; 2];
            assert!(candidate.layer_peaks().eq(baseline.layer_peaks()));
        }
        assert!(audible);
        for (a, b) in candidate.live_voices.iter().zip(&baseline.live_voices) {
            assert_eq!(
                (a.held_frames, a.release_frames),
                (b.held_frames, b.release_frames)
            );
        }
    }

    #[test]
    fn tempo_ramp_maps_note_on_off_duration_and_seek_without_retrigger() {
        let mut project = Project::default();
        let track = project.add_midi_track().unwrap();
        project.tracks[0].instrument = Some(daw_core::OscillatorSettings::default().into());
        let clip = project.add_midi_pattern(track, 0).unwrap();
        let note = Id::new_v4();
        project
            .edit(Edit::ReplaceMidiPattern {
                clip_id: clip,
                pattern: MidiPattern {
                    length_ticks: 3840,
                    notes: vec![MidiNote {
                        id: note,
                        start_tick: 960,
                        length_ticks: 1920,
                        pitch: 60,
                        velocity: 100,
                    }],
                },
            })
            .unwrap();
        project.tracks[0].clips[0].length_frames = 96_000;
        let mut events = project.tempo_events();
        events.push(daw_core::TempoEvent {
            id: Id::new_v4(),
            start_frame: 48_000,
            bpm: 60.0,
        });
        project.edit(Edit::SetTempoEvents { events }).unwrap();
        let clock = project.musical_clock().unwrap();
        let onset = clock.frame_at_quarter(1.0).unwrap();
        let end = clock.frame_at_quarter(3.0).unwrap();
        assert_eq!(end, 112_000);
        let mut runtime = MidiTrackRuntime::new(&project, &project.tracks[0]).unwrap();
        for frame in 0..72_001 {
            runtime.sample(frame);
        }
        let voice = runtime
            .voices
            .iter()
            .find(|v| v.current == Some(note))
            .unwrap();
        assert_eq!(voice.note_duration_frames, Some(end - onset));
        assert_eq!(voice.held_frames, 72_001 - onset);
        let mut sought = MidiTrackRuntime::new(&project, &project.tracks[0]).unwrap();
        sought.sample(72_000);
        assert_eq!(
            sought
                .voices
                .iter()
                .find(|v| v.current == Some(note))
                .unwrap()
                .note_duration_frames,
            Some(end - onset)
        );
        for frame in 72_001..=end {
            runtime.sample(frame);
        }
        assert!(runtime.voices.iter().all(|v| v.current != Some(note)));
    }

    #[test]
    fn overlapping_notes_have_independent_voices_and_note_offs() {
        let mut project = Project::default();
        let track = project.add_midi_track().unwrap();
        project.tracks[0].instrument = Some(daw_core::OscillatorSettings::default().into());
        let clip = project.add_midi_pattern(track, 0).unwrap();
        let first = Id::new_v4();
        let second = Id::new_v4();
        project
            .edit(Edit::ReplaceMidiPattern {
                clip_id: clip,
                pattern: MidiPattern {
                    length_ticks: 3840,
                    notes: vec![
                        MidiNote {
                            id: first,
                            start_tick: 0,
                            length_ticks: 960,
                            pitch: 60,
                            velocity: 127,
                        },
                        MidiNote {
                            id: second,
                            start_tick: 480,
                            length_ticks: 1440,
                            pitch: 64,
                            velocity: 127,
                        },
                    ],
                },
            })
            .unwrap();
        project.tracks[0].clips[0].length_frames = 96_000;
        let mut runtime = MidiTrackRuntime::new(&project, &project.tracks[0]).unwrap();
        for frame in 0..12_001 {
            runtime.sample(frame);
        }
        assert!(runtime.voices.iter().any(|v| v.current == Some(first)));
        assert!(runtime.voices.iter().any(|v| v.current == Some(second)));
        for frame in 12_001..24_001 {
            runtime.sample(frame);
        }
        assert!(!runtime.voices.iter().any(|v| v.current == Some(first)));
        assert!(runtime.voices.iter().any(|v| v.current == Some(second)));
        for frame in 24_001..48_001 {
            runtime.sample(frame);
        }
        assert!(runtime.voices.iter().all(|v| v.current.is_none()));
        for frame in 48_001..60_300 {
            runtime.sample(frame);
        }
        assert_eq!(runtime.held_sample(), [0.0; 2]);
    }

    #[test]
    fn disabled_midi_clips_remove_note_events_and_invalidate_history() {
        let mut project = Project::default();
        let track = project.add_midi_track().unwrap();
        project.tracks[0].instrument = Some(daw_core::OscillatorSettings::default().into());
        let clip = project.add_midi_pattern(track, 0).unwrap();
        project
            .edit(Edit::ReplaceMidiPattern {
                clip_id: clip,
                pattern: MidiPattern {
                    length_ticks: 3840,
                    notes: vec![MidiNote {
                        id: Id::new_v4(),
                        start_tick: 0,
                        length_ticks: 1920,
                        pitch: 60,
                        velocity: 100,
                    }],
                },
            })
            .unwrap();
        let active = MidiTrackRuntime::new(&project, &project.tracks[0]).unwrap();
        assert_eq!(active.clips.len(), 1);
        project
            .edit(Edit::SetClipMuted {
                clip_id: clip,
                muted: true,
            })
            .unwrap();
        let mut disabled = MidiTrackRuntime::new(&project, &project.tracks[0]).unwrap();
        assert!(disabled.clips.is_empty());
        assert_ne!(active.fingerprint(), disabled.fingerprint());
        for frame in 0..2000 {
            assert_eq!(disabled.sample(frame), [0.0; 2]);
        }
    }

    #[test]
    fn clip_transpose_shifts_playback_pitch_and_gain_scales_output() {
        let mut project = Project::default();
        let track = project.add_midi_track().unwrap();
        project.tracks[0].instrument = Some(daw_core::OscillatorSettings::default().into());
        let clip = project.add_midi_pattern(track, 0).unwrap();
        let note = Id::new_v4();
        project
            .edit(Edit::ReplaceMidiPattern {
                clip_id: clip,
                pattern: MidiPattern {
                    length_ticks: 3840,
                    notes: vec![MidiNote {
                        id: note,
                        start_tick: 0,
                        length_ticks: 1920,
                        pitch: 60,
                        velocity: 100,
                    }],
                },
            })
            .unwrap();
        project.tracks[0].clips[0].length_frames = 96_000;
        project.tracks[0].clips[0].transpose = 12;
        let mut runtime = MidiTrackRuntime::new(&project, &project.tracks[0]).unwrap();
        runtime.sample(2_000);
        assert_eq!(runtime.voices[0].pitch, 72);
        let asset = project.tracks[0].clips[0].asset_id;
        assert_eq!(
            project
                .assets
                .iter()
                .find(|item| item.id == asset)
                .unwrap()
                .midi_pattern
                .as_ref()
                .unwrap()
                .notes[0]
                .pitch,
            60
        );
        project.tracks[0].clips[0].transpose = 0;
        let mut unity = MidiTrackRuntime::new(&project, &project.tracks[0]).unwrap();
        let mut unity_sample = [0.0; 2];
        for frame in 0..=2_000 {
            unity_sample = unity.sample(frame);
        }
        project.tracks[0].clips[0].gain_db = 6.0;
        let mut louder = MidiTrackRuntime::new(&project, &project.tracks[0]).unwrap();
        let mut louder_sample = [0.0; 2];
        for frame in 0..=2_000 {
            louder_sample = louder.sample(frame);
        }
        let ratio = 10.0_f32.powf(6.0 / 20.0);
        assert!(unity_sample.iter().any(|sample| sample.abs() > 1e-4));
        for ch in 0..2 {
            if unity_sample[ch].abs() > 1e-4 {
                assert!((louder_sample[ch] / unity_sample[ch] - ratio).abs() < 1e-3);
            }
        }
        project.tracks[0].clips[0].gain_db = daw_core::SILENT_GAIN_DB;
        let mut silent = MidiTrackRuntime::new(&project, &project.tracks[0]).unwrap();
        for frame in 0..=2_000 {
            assert_eq!(silent.sample(frame), [0.0, 0.0]);
        }
        project.tracks[0].clips[0].gain_db = 0.0;
        project.tracks[0].clips[0].transpose = 48;
        project
            .assets
            .iter_mut()
            .find(|item| item.id == asset)
            .unwrap()
            .midi_pattern
            .as_mut()
            .unwrap()
            .notes[0]
            .pitch = 100;
        let mut high = MidiTrackRuntime::new(&project, &project.tracks[0]).unwrap();
        high.sample(2_000);
        assert_eq!(high.voices[0].pitch, 127);
        project.tracks[0].clips[0].transpose = -48;
        project
            .assets
            .iter_mut()
            .find(|item| item.id == asset)
            .unwrap()
            .midi_pattern
            .as_mut()
            .unwrap()
            .notes[0]
            .pitch = 10;
        let mut low = MidiTrackRuntime::new(&project, &project.tracks[0]).unwrap();
        low.sample(2_000);
        assert_eq!(low.voices[0].pitch, 0);
    }

    #[test]
    fn fast_seek_skips_earlier_note_starts_and_keeps_notes_at_the_destination() {
        let mut project = Project {
            tempo_bpm: 120.0,
            ..Default::default()
        };
        let track = project.add_midi_track().unwrap();
        let clip = project.add_midi_pattern(track, 0).unwrap();
        let held = Id::new_v4();
        let starts_at_seek = Id::new_v4();
        project
            .edit(Edit::ReplaceMidiPattern {
                clip_id: clip,
                pattern: MidiPattern {
                    length_ticks: 3840,
                    notes: vec![
                        MidiNote {
                            id: held,
                            start_tick: 0,
                            length_ticks: 1920,
                            pitch: 60,
                            velocity: 127,
                        },
                        MidiNote {
                            id: starts_at_seek,
                            start_tick: 960,
                            length_ticks: 960,
                            pitch: 64,
                            velocity: 127,
                        },
                    ],
                },
            })
            .unwrap();
        project.tracks[0].instrument = Some(daw_core::OscillatorSettings::default().into());
        for stretch in [None, daw_core::ClipStretch::new(2, 3)] {
            let clip = &mut project.tracks[0].clips[0];
            clip.stretch = stretch;
            clip.length_frames = stretch.map_or(96_000, |s| s.scale(96_000).unwrap());
            let target = output_frame(clip, 24_000);
            let mut fast = MidiTrackRuntime::new(&project, &project.tracks[0]).unwrap();
            fast.prepare_destination_start(2, DestinationNoteStart::NextOnset);
            for frame in target - 2..target {
                assert_eq!(fast.sample(frame), [0.0; 2]);
            }
            fast.sample(target);
            assert!(
                fast.voices
                    .iter()
                    .any(|v| v.current == Some(starts_at_seek))
            );
            assert!(!fast.voices.iter().any(|v| v.current == Some(held)));
            let mut exact = MidiTrackRuntime::new(&project, &project.tracks[0]).unwrap();
            exact.sample(target);
            assert!(exact.voices.iter().any(|v| v.current == Some(held)));
        }
    }

    #[test]
    fn seeks_reconstruct_adsr_in_project_time_for_stretched_and_trimmed_clips() {
        for stretch in [
            None,
            daw_core::ClipStretch::new(2, 3),
            daw_core::ClipStretch::new(8, 1),
        ] {
            let mut project = Project::default();
            let track = project.add_midi_track().unwrap();
            let clip = project.add_midi_pattern(track, 0).unwrap();
            let note = Id::new_v4();
            project
                .edit(Edit::ReplaceMidiPattern {
                    clip_id: clip,
                    pattern: MidiPattern {
                        length_ticks: 3840,
                        notes: vec![MidiNote {
                            id: note,
                            start_tick: 0,
                            length_ticks: 1920,
                            pitch: 60,
                            velocity: 127,
                        }],
                    },
                })
                .unwrap();
            project.tracks[0].instrument = Some(daw_core::OscillatorSettings::default().into());
            let instrument = project.tracks[0].instrument.as_mut().unwrap();
            instrument.layers[0].envelopes[0].settings.attack.time_ms = 200.0;
            instrument.layers[0].envelopes[0].settings.release.time_ms = 500.0;
            let mut layer = daw_core::InstrumentLayerSettings::default();
            layer.oscillators.push(Default::default());
            layer.install_amplitude_envelope();
            layer.envelopes[0].settings.attack.time_ms = 350.0;
            layer.envelopes[0].settings.release.time_ms = 800.0;
            instrument.layers.push(layer);
            project.tracks[0].clips[0].stretch = stretch;
            project.tracks[0].clips[0].length_frames =
                stretch.map_or(96_000, |s| s.scale(96_000).unwrap());
            for frame in [1000, 4000, 8000] {
                let mut played = MidiTrackRuntime::new(&project, &project.tracks[0]).unwrap();
                for position in 0..=frame {
                    played.sample(position);
                }
                let mut sought = MidiTrackRuntime::new(&project, &project.tracks[0]).unwrap();
                sought.sample(frame);
                let played = played.voices.iter().find(|v| v.pitch == 60).unwrap();
                let sought = sought.voices.iter().find(|v| v.pitch == 60).unwrap();
                for (sought, played) in sought.controls.iter().zip(&played.controls) {
                    assert_eq!(sought.envelope.stage(), played.envelope.stage());
                    assert!((sought.envelope.level() - played.envelope.level()).abs() < 1e-6);
                }
            }
            // Trimming starts inside the source; a seek reconstructs its existing envelope.
            let clip = &mut project.tracks[0].clips[0];
            clip.source_offset_frame = 1000;
            clip.length_frames -= 1000;
            let mut trimmed = MidiTrackRuntime::new(&project, &project.tracks[0]).unwrap();
            trimmed.sample(0);
            let voice = trimmed
                .voices
                .iter()
                .find(|v| v.current == Some(note))
                .unwrap();
            assert!(voice.controls[0].envelope.level() > 0.0);
        }
    }
}

#[cfg(test)]
mod note_timing_tests {
    use super::*;
    use daw_core::{
        Edit, EnvelopeSettings, EnvelopeTiming, MidiNote, MidiPattern, OscillatorSettings,
    };

    #[test]
    fn note_lengths_use_the_stretched_clock_and_reconstruct_through_trims_and_repeats() {
        for rate in daw_core::SAMPLE_RATES {
            for (numerator, denominator) in [(1, 1), (2, 1), (2, 3)] {
                let mut project = Project {
                    sample_rate_hz: rate,
                    ..Default::default()
                };
                let track = project.add_midi_track().unwrap();
                let clip_id = project.add_midi_pattern(track, 0).unwrap();
                project.tracks[0].instrument = Some(OscillatorSettings::default().into());
                let layer = &mut project.tracks[0].instrument.as_mut().unwrap().layers[0];
                layer.envelopes[0].mode = EnvelopeMode::PerNote;
                layer.envelopes[0].settings = EnvelopeSettings {
                    timing: EnvelopeTiming::Note,
                    attack_note: 1.0,
                    decay_note: 0.0,
                    ..Default::default()
                };
                project
                    .edit(Edit::ReplaceMidiPattern {
                        clip_id,
                        pattern: MidiPattern {
                            length_ticks: 3840,
                            notes: vec![MidiNote {
                                id: Id::from_u128(1),
                                start_tick: 0,
                                length_ticks: 960,
                                pitch: 69,
                                velocity: 127,
                            }],
                        },
                    })
                    .unwrap();
                let length = project.midi_frame(960);
                let stretch = daw_core::ClipStretch::new(denominator, numerator).unwrap();
                let duration = (u128::from(length) * u128::from(numerator))
                    .div_ceil(u128::from(denominator)) as u64;
                let repeat_length = duration * 3;
                let offset = duration / 4;
                let clip = &mut project.tracks[0].clips[0];
                clip.stretch = Some(stretch);
                clip.source_offset_frame = offset;
                clip.repeat = Some(daw_core::ClipLoop {
                    length_frames: repeat_length,
                    phase_frame: 0,
                });
                clip.length_frames = repeat_length * 2;
                project.validate().unwrap();
                let mut played = MidiTrackRuntime::new(&project, &project.tracks[0]).unwrap();
                assert_eq!(played.clips[0].events[0].duration_frames, duration);
                let age = duration / 4;
                for frame in 0..=age {
                    played.sample(frame);
                }
                let expected = (offset + age + 1) as f32 / duration as f32;
                assert!((played.voices[0].controls[0].envelope.level() - expected).abs() < 1e-6);
                let mut sought = MidiTrackRuntime::new(&project, &project.tracks[0]).unwrap();
                sought.sample(age);
                assert_eq!(sought.voices[0].note_duration_frames, Some(duration));
                assert!((sought.voices[0].controls[0].envelope.level() - expected).abs() < 1e-6);
                // Jumping into a later pass reconstructs the trimmed note at the destination.
                let mut later = MidiTrackRuntime::new(&project, &project.tracks[0]).unwrap();
                later.sample(repeat_length + age);
                assert!((later.voices[0].controls[0].envelope.level() - expected).abs() < 1e-6);
            }
        }
    }
}

#[cfg(test)]
mod restart_index_tests {
    use super::*;

    fn glide_project() -> Project {
        let mut project = Project::default();
        let track = project.add_midi_track().unwrap();
        let clip_id = project.add_midi_pattern(track, 0).unwrap();
        project
            .edit(daw_core::Edit::ReplaceMidiPattern {
                clip_id,
                pattern: daw_core::MidiPattern {
                    length_ticks: 3840,
                    notes: [(0, 60), (0, 57), (960, 69), (960, 72), (1920, 65)]
                        .into_iter()
                        .enumerate()
                        .map(|(index, (start_tick, pitch))| daw_core::MidiNote {
                            id: Id::from_u128(1 + index as u128),
                            start_tick,
                            length_ticks: 480,
                            pitch,
                            velocity: 100,
                        })
                        .collect(),
                },
            })
            .unwrap();
        project.tracks[0].clips[0].length_frames = project.midi_frame(3840);
        project
    }

    #[test]
    fn glide_chase_uses_the_previous_onset_in_the_same_clip_pass() {
        let mut project = glide_project();
        let settings = daw_core::OscillatorSettings::default();
        let glide = daw_unit_core::OscillatorGlide { glide_time_ms: 400 };
        project.tracks[0].instrument = Some(settings.clone().into());
        let upper = daw_core::OscillatorSettings {
            transpose: 12,
            ..Default::default()
        };
        let layer = &mut project.tracks[0].instrument.as_mut().unwrap().layers[0];
        layer.oscillator_glide = glide;
        layer.oscillators.push(upper.clone());
        let mut runtime = MidiTrackRuntime::new(&project, &project.tracks[0]).unwrap();
        let mut prepared = runtime.clips[0].clone();
        let attacks: Vec<_> = prepared
            .events
            .iter()
            .filter(|event| event.on.is_some())
            .cloned()
            .collect();
        assert_eq!(prepared.glide_origin(&attacks[0], 0, 0), None);
        assert_eq!(prepared.glide_origin(&attacks[1], 0, 0), None);
        assert_eq!(prepared.glide_origin(&attacks[2], 0, 0), Some((-12, 0)));
        assert_eq!(prepared.glide_origin(&attacks[3], 0, 0), Some((-12, 0)));
        assert_eq!(prepared.glide_origin(&attacks[4], 0, 0), Some((4, 0)));
        prepared.clip.source_offset_frame = 1;
        assert_eq!(prepared.glide_origin(&attacks[2], 0, 0), None);
        assert_eq!(prepared.glide_origin(&attacks[3], 1, 0), None);
        assert_eq!(prepared.glide_origin(&attacks[4], 1, 0), Some((4, 0)));

        let age = 1000;
        runtime.sample(attacks[2].frame + age);
        let voice = runtime
            .voices
            .iter()
            .find(|voice| voice.current == Some(attacks[2].note))
            .unwrap();
        for ((settings, frequency), source) in [(settings, 440.0), (upper, 880.0)]
            .into_iter()
            .zip(&voice.layers[0].sources)
        {
            let mut chased = source.source.clone();
            let mut expected = Oscillator::from_settings(
                &settings,
                ProcessingContext {
                    sample_rate_hz: runtime.sample_rate_hz,
                    max_block_frames: 1,
                },
            )
            .with_glide(glide, runtime.sample_rate_hz);
            expected.set_frequency(frequency);
            expected.trigger_with_glide(attacks[2].note.as_u128(), Some((-12, age)));
            expected.next_stereo_sample();
            assert_eq!(chased.next_stereo_sample(), expected.next_stereo_sample());
        }
    }

    #[test]
    fn glide_repeat_skips_onsets_hidden_by_the_repeat_range_and_initial_phase() {
        let mut project = glide_project();
        let offset = project.midi_frame(240);
        let length = project.midi_frame(1920);
        let phase = project.midi_frame(1800);
        let clip = &mut project.tracks[0].clips[0];
        clip.source_offset_frame = offset;
        clip.repeat = Some(daw_core::ClipLoop {
            length_frames: length,
            phase_frame: phase,
        });
        let runtime = MidiTrackRuntime::new(&project, &project.tracks[0]).unwrap();
        let prepared = &runtime.clips[0];
        let head: Vec<_> = prepared
            .events
            .iter()
            .filter(|event| event.on.is_some() && event.frame == project.midi_frame(960))
            .collect();
        assert_eq!(prepared.glide_origin(head[0], 1, 0), None);
        assert_eq!(prepared.glide_origin(head[1], 1, 0), None);
        assert_eq!(prepared.glide_origin(head[0], 2, 123), Some((-4, 123)));
        assert_eq!(prepared.glide_origin(head[1], 2, 123), None);
    }

    #[test]
    fn adjacent_clip_glide_uses_the_last_visible_chord_and_the_first_visible_pass() {
        let mut project = glide_project();
        let repeat_length = project.midi_frame(2400);
        let first_length = project.midi_frame(3600);
        let phase = project.midi_frame(2160);
        let clips = &mut project.tracks[0].clips;
        clips[0].length_frames = first_length;
        clips[0].repeat = Some(daw_core::ClipLoop {
            length_frames: repeat_length,
            phase_frame: 0,
        });
        let mut next = clips[0].clone();
        next.id = Id::new_v4();
        next.start_frame = clips[0].end();
        next.transpose = -12;
        next.repeat.as_mut().unwrap().phase_frame = phase;
        clips.push(next);
        project.validate().unwrap();
        let runtime = MidiTrackRuntime::new(&project, &project.tracks[0]).unwrap();
        let prepared = &runtime.clips[1];
        let head: Vec<_> = prepared
            .events
            .iter()
            .filter(|event| event.on.is_some() && event.frame == 0)
            .collect();
        // The outgoing clip's last partial pass contains 69 and 72. The
        // incoming clip opens with silence, then attacks 45 and 48 on pass 1.
        for event in &head {
            assert_eq!(prepared.glide_origin(event, 1, 123), Some((24, 123)));
        }
        // The next wrap uses this clip's own preceding pass.
        assert_eq!(prepared.glide_origin(head[0], 2, 0), Some((5, 0)));
        assert_eq!(prepared.glide_origin(head[1], 2, 0), None);
    }

    #[test]
    fn glide_transport_wrap_matches_the_last_chord_across_clips_and_gaps() {
        let mut project = glide_project();
        let track = project.tracks[0].id;
        let begin = project.midi_frame(480);
        let head = project.midi_frame(960);
        let tail = project.midi_frame(2880);
        let end = project.midi_frame(3840);
        project.tracks[0].clips[0].length_frames = project.midi_frame(1680);
        let clip = project.add_midi_pattern(track, tail).unwrap();
        project.tracks[0].clips[1].length_frames = project.midi_frame(480);
        project
            .edit(daw_core::Edit::ReplaceMidiPattern {
                clip_id: clip,
                pattern: daw_core::MidiPattern {
                    length_ticks: 480,
                    notes: vec![daw_core::MidiNote {
                        id: Id::from_u128(6),
                        start_tick: 0,
                        length_ticks: 240,
                        pitch: 65,
                        velocity: 100,
                    }],
                },
            })
            .unwrap();
        project.tracks[0].clips[1].transpose = 12;
        project.transport.r#loop = daw_core::Loop {
            enabled: true,
            start_frame: begin,
            end_frame: end,
        };
        let mut runtime = MidiTrackRuntime::new(&project, &project.tracks[0]).unwrap();
        let region = Some((begin, end));
        for frame in begin..end {
            runtime.sample_in_region(frame, region);
        }
        runtime.wrap_loop();
        for frame in begin..=head {
            runtime.sample_in_region(frame, region);
        }
        // The last pitch is 77 after transpose. Pair it with 72, leaving 69
        // unmatched even though it had a predecessor in the written pattern.
        assert_eq!(runtime.transport_glide.intervals, [None, Some(5)]);
        assert!(runtime.transport_glide.target.is_some());
    }

    #[test]
    fn indexed_voice_restart_matches_full_prefix_replay_after_slot_reuse() {
        for stretch in [None, daw_core::ClipStretch::new(2, 3)] {
            let mut project = Project::default();
            let track = project.add_midi_track().unwrap();
            let clip_id = project.add_midi_pattern(track, 0).unwrap();
            project
                .edit(daw_core::Edit::ReplaceMidiPattern {
                    clip_id,
                    pattern: daw_core::MidiPattern {
                        length_ticks: 128 * 480,
                        notes: (0..128)
                            .map(|i| daw_core::MidiNote {
                                id: Id::new_v4(),
                                start_tick: i * 480,
                                length_ticks: if i % 3 == 0 { 960 } else { 240 },
                                pitch: 50 + (i % 24) as u8,
                                velocity: 80,
                            })
                            .collect(),
                    },
                })
                .unwrap();
            project.tracks[0].instrument = Some(daw_core::OscillatorSettings::default().into());
            project.tracks[0].clips[0].stretch = stretch;
            project.tracks[0].clips[0].length_frames = 3_000_000;
            for frame in [0, 6000, 24_000, 100_000, 1_000_000] {
                let mut indexed = MidiTrackRuntime::new(&project, &project.tracks[0]).unwrap();
                let mut reference = MidiTrackRuntime::new(&project, &project.tracks[0]).unwrap();
                let prepared = &reference.clips[0];
                let clip = &prepared.clip;
                let position = clip.source_frame(frame);
                let source = clip
                    .stretch
                    .map_or(position, |s| s.original_frame(position));
                reference.next_event = prepared.events.partition_point(|e| e.frame <= source);
                reference.shared.reset_notes();
                for v in &mut reference.voices {
                    v.reset();
                }
                for event in &prepared.events[..reference.next_event] {
                    let at = output_frame(clip, event.frame);
                    reference.shared.advance_to(at);
                    reference
                        .shared
                        .event(event.on.is_some(), event.on.map(|_| event.duration_frames));
                    let voice = &mut reference.voices[event.slot];
                    voice.advance_envelopes(at.saturating_sub(voice.reconstructed_at));
                    if let Some((pitch, velocity)) = event.on {
                        voice.note_on(
                            event.note,
                            clip_pitch(pitch, clip.transpose),
                            velocity,
                            event.duration_frames,
                        );
                        voice.scheduled_pitch = Some(prepared.scheduled_pitch(0, event));
                    } else if voice.current == Some(event.note) {
                        voice.end_note();
                    }
                    voice.reconstructed_at = at;
                }
                reference.shared.advance_to(position);
                for voice in &mut reference.voices {
                    voice.advance_envelopes(position.saturating_sub(voice.reconstructed_at));
                }
                reference.last_clip = Some(clip.id);
                for at in frame..frame + 300 {
                    assert_eq!(indexed.sample(at), reference.sample(at));
                }
            }
        }
    }
}

#[cfg(test)]
mod live_pitch_tests {
    use super::*;
    use daw_core::{Edit, MidiNote, MidiPattern};
    #[test]
    fn live_pitch_keeps_voice_age_contours_modulation_and_source_phase_through_commit() {
        for rate in [44_100, 48_000, 88_200, 96_000, 176_400, 192_000] {
            let mut p = Project {
                sample_rate_hz: rate,
                ..Default::default()
            };
            let track = p.add_midi_track().unwrap();
            p.tracks[0].instrument = Some(daw_core::OscillatorSettings::default().into());
            let layer = &mut p.tracks[0].instrument.as_mut().unwrap().layers[0];
            layer.envelopes[0].present = true;
            layer.envelopes[0].settings.attack.time_ms = 500.0;
            let clip = p.add_midi_pattern(track, 0).unwrap();
            let note = Id::new_v4();
            let pattern = |pitch| MidiPattern {
                length_ticks: 3840,
                notes: vec![MidiNote {
                    id: note,
                    start_tick: 0,
                    length_ticks: 3840,
                    pitch,
                    velocity: 100,
                }],
            };
            p.edit(Edit::ReplaceMidiPattern {
                clip_id: clip,
                pattern: pattern(60),
            })
            .unwrap();
            p.tracks[0].clips[0].length_frames = u64::from(rate) * 2;
            let inputs = super::super::LiveMidiPitches::prepare(&p, &Default::default());
            let mut runtime = MidiTrackRuntime::new(&p, &p.tracks[0]).unwrap();
            runtime.bind_live_pitches(track, &inputs);
            for frame in 0..1000 {
                runtime.sample(frame);
            }
            let held = runtime.voices[0].held_frames;
            let gate = runtime.voices[0].current;
            inputs.set(track, clip, note, 72, true);
            runtime.sample(1000);
            assert_eq!(runtime.voices[0].held_frames, held + 1);
            assert_eq!(runtime.voices[0].current, gate);
            assert_eq!(runtime.voices[0].pitch, 72);
            assert_eq!(
                runtime.voices[0].layers[0].sources[0].frequency_target,
                note_frequency(72, 0)
            );
            for frame in 1001..2000 {
                runtime.sample(frame);
            }
            let mut reference = runtime.clone();
            inputs.set(track, clip, note, 72, false);
            p.edit(Edit::ReplaceMidiPattern {
                clip_id: clip,
                pattern: pattern(72),
            })
            .unwrap();
            let committed = super::super::LiveMidiPitches::prepare(&p, &inputs);
            let mut prepared = MidiTrackRuntime::new(&p, &p.tracks[0]).unwrap();
            prepared.bind_live_pitches(track, &committed);
            assert!(runtime.compatible(&prepared));
            let age = runtime.voices[0].held_frames;
            runtime.retarget_controls(&mut prepared, false);
            assert_eq!(runtime.voices[0].held_frames, age);
            // Bind the same committed schedule to the uninterrupted reference. Source phase
            // and contour timing must match the compatible publication sample for sample.
            reference.clips = runtime.clips.clone();
            reference.bind_live_pitches(track, &committed);
            for frame in 2000..2500 {
                assert_eq!(runtime.sample(frame), reference.sample(frame));
            }
            let mut undo = p.clone();
            undo.edit(Edit::ReplaceMidiPattern {
                clip_id: clip,
                pattern: pattern(60),
            })
            .unwrap();
            let undo_inputs = super::super::LiveMidiPitches::prepare(&undo, &committed);
            let mut next = MidiTrackRuntime::new(&undo, &undo.tracks[0]).unwrap();
            next.bind_live_pitches(track, &undo_inputs);
            runtime.retarget_controls(&mut next, false);
            runtime.sample(2500);
            assert_eq!(runtime.voices[0].pitch, 60);
            assert!(runtime.voices[0].held_frames > age);
        }
    }
}

#[cfg(test)]
mod external_input_tests {
    use super::*;

    #[test]
    fn live_chord_attacks_use_distinct_references_without_waiting() {
        let mut project = Project::default();
        project.add_midi_track().unwrap();
        let layer = &mut project.tracks[0].instrument.as_mut().unwrap().layers[0];
        layer.oscillator_glide = daw_unit_core::OscillatorGlide { glide_time_ms: 50 };
        let mut runtime = MidiTrackRuntime::new(&project, &project.tracks[0]).unwrap();
        runtime.prepare_live();
        runtime.live_route(true);
        let monitor = daw_core::MidiMonitor::Auto;
        for (id, pitch, frame) in [(1, 67, 0), (2, 60, 96), (3, 64, 192)] {
            assert!(runtime.live_note_at(
                Id::from_u128(id),
                Some((pitch, 127)),
                monitor,
                Some(frame)
            ));
        }
        let layer = &project.tracks[0].instrument.as_ref().unwrap().layers[0];
        let rate = runtime.sample_rate_hz;
        for (id, pitch, previous, frame) in [
            (4, 62, 60_u8, 12_000),
            (5, 65, 64, 12_096),
            (6, 69, 67, 12_192),
        ] {
            let token = Id::from_u128(id);
            assert!(runtime.live_note_at(token, Some((pitch, 127)), monitor, Some(frame)));
            let voice = runtime
                .live_voices
                .iter()
                .find(|voice| voice.current == Some(token))
                .unwrap();
            let mut actual = voice.layers[0].sources[0].source.clone();
            let mut expected = Oscillator::from_settings(
                &layer.oscillators[0],
                ProcessingContext {
                    sample_rate_hz: rate,
                    max_block_frames: 1,
                },
            )
            .with_glide(layer.oscillator_glide, rate);
            expected.set_frequency(note_frequency(pitch, 0));
            expected.trigger_with_glide(
                token.as_u128(),
                Some((i16::from(previous) - i16::from(pitch), 0)),
            );
            for _ in 0..128 {
                assert_eq!(actual.next_stereo_sample(), expected.next_stereo_sample());
            }
        }
    }

    #[test]
    fn live_handoff_keeps_the_active_glide_and_updates_future_attacks() {
        let mut project = Project::default();
        project.add_midi_track().unwrap();
        let settings = daw_core::OscillatorSettings::default();
        let mut glide = daw_unit_core::OscillatorGlide { glide_time_ms: 100 };
        project.tracks[0].instrument = Some(settings.clone().into());
        project.tracks[0].instrument.as_mut().unwrap().layers[0].oscillator_glide = glide;
        let mut old = MidiTrackRuntime::new(&project, &project.tracks[0]).unwrap();
        old.prepare_live();
        old.live_route(true);
        let first = Id::from_u128(1);
        let second = Id::from_u128(2);
        assert!(old.live_note(first, Some((57, 100)), daw_core::MidiMonitor::Auto));
        assert!(old.live_note(second, Some((69, 100)), daw_core::MidiMonitor::Auto));
        for frame in 0..500 {
            old.sample(frame);
        }
        let source = |runtime: &MidiTrackRuntime, token| {
            runtime
                .live_voices
                .iter()
                .find(|voice| voice.current == Some(token))
                .unwrap()
                .layers[0]
                .sources[0]
                .source
                .clone()
        };
        let mut active = source(&old, second);
        glide.glide_time_ms = 300;
        project.tracks[0].instrument.as_mut().unwrap().layers[0].oscillator_glide = glide;
        let mut next = MidiTrackRuntime::new(&project, &project.tracks[0]).unwrap();
        next.prepare_live();
        next.inherit_live(&mut old);
        assert_eq!(next.live_glide.current, 1_u128 << 69);
        assert_eq!(
            source(&next, second).next_stereo_sample(),
            active.next_stereo_sample()
        );

        let third = Id::from_u128(3);
        assert!(next.live_note(third, Some((57, 100)), daw_core::MidiMonitor::Auto));
        next.sample(500);
        let mut expected = Oscillator::from_settings(
            &settings,
            ProcessingContext {
                sample_rate_hz: next.sample_rate_hz,
                max_block_frames: 1,
            },
        )
        .with_glide(glide, next.sample_rate_hz);
        expected.set_frequency(220.0);
        expected.trigger_with_glide(third.as_u128(), Some((12, 0)));
        let mut adopted = source(&next, third);
        expected.next_stereo_sample();
        for _ in 0..500 {
            assert_eq!(adopted.next_stereo_sample(), expected.next_stereo_sample());
        }
        next.live_route(false);
        assert_eq!(next.live_glide.current, 0);
    }

    #[test]
    fn clip_reconstruction_does_not_reset_live_voice_or_unknown_note_duration() {
        let mut project = Project::default();
        let id = project.add_midi_track().unwrap();
        project.tracks[0].instrument = Some(daw_core::OscillatorSettings::default().into());
        project.add_midi_pattern(id, 100).unwrap();
        let mut runtime = MidiTrackRuntime::new(&project, &project.tracks[0]).unwrap();
        runtime.prepare_live();
        runtime.live_route(true);
        let token = Id::from_u128(7);
        assert!(runtime.live_note(token, Some((60, 100)), daw_core::MidiMonitor::Auto));
        for frame in 0..500 {
            runtime.sample(frame);
        }
        let voice = runtime
            .live_voices
            .iter()
            .find(|v| v.current == Some(token))
            .unwrap();
        assert_eq!(voice.note_duration_frames, None);
        assert_eq!(voice.held_frames, 500);
        runtime.live_route(false);
        for frame in 500..1000 {
            runtime.sample(frame);
        }
        assert!(runtime.live_voices.iter().all(|v| v.sleeping));
    }
    #[test]
    fn missing_exact_sampler_pitch_suppresses_entire_target() {
        let mut project = Project::default();
        project.add_midi_track().unwrap();
        let layer = &mut project.tracks[0].instrument.as_mut().unwrap().layers[0];
        layer.sampler = Some(Default::default());
        layer.oscillators.clear();
        let mut runtime = MidiTrackRuntime::new(&project, &project.tracks[0]).unwrap();
        runtime.prepare_live();
        runtime.live_route(true);
        assert!(!runtime.live_note(Id::new_v4(), Some((60, 127)), daw_core::MidiMonitor::Auto));
        assert!(!runtime.live_note(Id::new_v4(), Some((255, 127)), daw_core::MidiMonitor::Auto));
        assert!(!runtime.live_active());
    }
}
