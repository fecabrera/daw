//! Worker-only previews rendered by the normal instrument and bus graph.
use super::*;

enum BeatPreview {
    Automatic(daw_core::BeatResolution, u8),
    Explicit(daw_core::BeatResolution),
}

impl Session {
    fn isolated_audition(&self, target: Id) -> Self {
        let mut session = self.clone();
        // Preserve routing and referenced owners, including Returns and sidechains.
        // Only the preview adds scheduled clips; unrelated solos cannot gate it.
        for track in &mut session.project.tracks {
            track.clips.clear();
            track.soloed = false;
            if track.id != target
                && let Some(beat) = &mut track.beat
            {
                for row in &mut beat.subtracks {
                    row.soloed = false;
                }
            }
        }
        session.project.transport.playhead_frame = 0;
        session.project.transport.r#loop.enabled = false;
        session
    }

    /// Render an isolated chord without changing the session or transport.
    /// Limit the gate to eight seconds, followed by one second of release/effect tail.
    pub fn audition_chord(
        &self,
        track: Id,
        chord: daw_core::Chord,
        cancelled: &impl Fn() -> bool,
    ) -> Result<Vec<[f32; 2]>> {
        let rate = u64::from(self.project.sample_rate_hz);
        let (mut renderer, length) =
            self.audition_renderer(track, chord.pattern().map_err(error)?, 8 * rate, cancelled)?;
        renderer.begin_finite_audition(track, length - rate);
        self.render_audition(&mut renderer, length, cancelled)
    }

    /// Render a short isolated MIDI note through the selected instrument and buses.
    pub fn audition_note(
        &self,
        track: Id,
        pitch: u8,
        cancelled: &impl Fn() -> bool,
    ) -> Result<Vec<[f32; 2]>> {
        if pitch > 127 {
            return Err(error("MIDI pitch must be in 0–127"));
        }
        let ticks = daw_core::MIDI_TICKS_PER_BEAT;
        let pattern = daw_core::MidiPattern {
            length_ticks: ticks,
            notes: vec![daw_core::MidiNote {
                id: Id::new_v4(),
                start_tick: 0,
                length_ticks: ticks,
                pitch,
                velocity: 100,
            }],
        };
        let (mut renderer, length) = self.audition_renderer(
            track,
            pattern,
            u64::from(self.project.sample_rate_hz) / 2,
            cancelled,
        )?;
        self.render_audition(&mut renderer, length, cancelled)
    }

    /// Preview one beat hit through its subtrack, Output and ancestor buses on a worker.
    pub fn audition_beat_step(
        &self,
        track: Id,
        subtrack: Id,
        transpose: i8,
        resolution: daw_core::BeatResolution,
        cancelled: &impl Fn() -> bool,
    ) -> Result<Vec<[f32; 2]>> {
        self.audition_beat_step_at_velocity(track, subtrack, transpose, resolution, 100, cancelled)
    }

    /// Preview a beat hit at its edited velocity.
    pub fn audition_beat_step_at_velocity(
        &self,
        track: Id,
        subtrack: Id,
        transpose: i8,
        resolution: daw_core::BeatResolution,
        velocity: u8,
        cancelled: &impl Fn() -> bool,
    ) -> Result<Vec<[f32; 2]>> {
        let (mut renderer, gate) = self.beat_audition_renderer(
            track,
            subtrack,
            transpose,
            BeatPreview::Automatic(resolution, velocity),
            cancelled,
        )?;
        renderer.begin_finite_audition(subtrack, gate);
        self.render_audition(
            &mut renderer,
            gate + u64::from(self.project.sample_rate_hz),
            cancelled,
        )
    }

    /// Stream a beat preview through its complete instrument release and one-shot duration.
    pub fn beat_subtrack_audition(
        &self,
        track: Id,
        subtrack: Id,
        transpose: i8,
        resolution: daw_core::BeatResolution,
        cancelled: &impl Fn() -> bool,
    ) -> Result<NoteAudition> {
        let (mut renderer, gate) = self.beat_audition_renderer(
            track,
            subtrack,
            transpose,
            BeatPreview::Explicit(resolution),
            cancelled,
        )?;
        renderer.begin_beat_audition(subtrack);
        Ok(NoteAudition {
            renderer,
            rate: self.project.sample_rate_hz,
            minimum: gate,
            frame: 0,
            release_frame: None,
            block: self.project.buffer_size_frames as usize,
            natural_silence: Some(0),
        })
    }

    fn beat_audition_renderer(
        &self,
        track: Id,
        subtrack: Id,
        transpose: i8,
        preview: BeatPreview,
        cancelled: &impl Fn() -> bool,
    ) -> Result<(daw_engine::Renderer, u64)> {
        let (resolution, velocity) = match preview {
            BeatPreview::Automatic(resolution, velocity) => (resolution, velocity),
            BeatPreview::Explicit(resolution) => (resolution, 100),
        };
        if cancelled() {
            return Err(error("Beat audition cancelled"));
        }
        self.project
            .beat(track)
            .filter(|beat| beat.subtracks.iter().any(|row| row.id == subtrack))
            .ok_or_else(|| error("Beat subtrack not found"))?;
        let mut session = self.isolated_audition(track);
        // Keep local solo eligibility, but prevent other continuous sources from sounding.
        for row in &mut session
            .project
            .tracks
            .iter_mut()
            .find(|t| t.id == track)
            .unwrap()
            .beat
            .as_mut()
            .unwrap()
            .subtracks
        {
            if row.id != subtrack {
                row.muted = true;
            }
        }
        let clip_id = session.project.add_beat_pattern(track, 0).map_err(error)?;
        let pattern = daw_core::BeatPattern::default()
            .with_grid(1, resolution)
            .map_err(error)?
            .with_step(subtrack, 0, Some(velocity))
            .map_err(error)?;
        session
            .project
            .edit(daw_core::Edit::ReplaceBeatPattern { clip_id, pattern })
            .map_err(error)?;
        let gate = session.project.midi_frame(resolution.step_ticks()).max(1);
        let gate = match preview {
            BeatPreview::Automatic(..) => gate.min(8 * u64::from(session.project.sample_rate_hz)),
            BeatPreview::Explicit(_) => gate,
        };
        let clip = session
            .project
            .tracks
            .iter_mut()
            .find(|t| t.id == track)
            .unwrap()
            .clips
            .first_mut()
            .unwrap();
        clip.length_frames = gate;
        clip.transpose = transpose;
        session.prepare_stretches_cancellable(cancelled)?;
        Ok((
            {
                let mut plan = session.plan();
                plan.external.publish = false;
                daw_engine::Renderer::new(plan)
            },
            gate,
        ))
    }

    fn render_audition(
        &self,
        renderer: &mut daw_engine::Renderer,
        length: u64,
        cancelled: &impl Fn() -> bool,
    ) -> Result<Vec<[f32; 2]>> {
        let rate = u64::from(self.project.sample_rate_hz);
        let mut samples = vec![[0.0; 2]; length as usize];
        for block in samples.chunks_mut(512) {
            if cancelled() {
                return Err(error("MIDI audition cancelled"));
            }
            renderer.render_offline(block);
        }
        // Bound tails and avoid a discontinuity at either end, including continuous sources.
        let fade = (rate / 200).max(1) as usize;
        let count = samples.len();
        for (i, sample) in samples.iter_mut().enumerate() {
            let gain = (i as f32 / fade as f32)
                .min((count - 1 - i) as f32 / fade as f32)
                .min(1.0);
            for channel in sample {
                *channel *= gain;
            }
        }
        Ok(samples)
    }
    fn audition_renderer(
        &self,
        track: Id,
        pattern: daw_core::MidiPattern,
        maximum_gate: u64,
        cancelled: &impl Fn() -> bool,
    ) -> Result<(daw_engine::Renderer, u64)> {
        self.project
            .tracks
            .iter()
            .find(|t| t.id == track)
            .filter(|t| t.kind == daw_core::TrackKind::Midi)
            .ok_or_else(|| error("Select a MIDI track to audition notes"))?;
        if cancelled() {
            return Err(error("MIDI audition cancelled"));
        }
        let mut session = self.isolated_audition(track);
        let frames = session.project.midi_frame(pattern.length_ticks);
        let clip_id = session.project.add_midi_pattern(track, 0).map_err(error)?;
        session
            .project
            .edit(daw_core::Edit::ReplaceMidiPattern { clip_id, pattern })
            .map_err(error)?;
        let rate = u64::from(session.project.sample_rate_hz);
        let clip = session
            .project
            .tracks
            .iter_mut()
            .find(|t| t.id == track)
            .unwrap()
            .clips
            .iter_mut()
            .find(|c| c.id == clip_id)
            .unwrap();
        clip.length_frames = frames.min(maximum_gate).max(1);
        let length = clip.length_frames + rate;
        session.prepare_stretches_cancellable(cancelled)?;
        let renderer = {
            let mut plan = session.plan();
            plan.external.publish = false;
            daw_engine::Renderer::new(plan)
        };
        Ok((renderer, length))
    }

    /// Prepare one held note, with unknown-duration envelope timing and bounded chunk output.
    pub fn held_note_audition(
        &self,
        track: Id,
        pitch: u8,
        cancelled: &impl Fn() -> bool,
    ) -> Result<NoteAudition> {
        if pitch > 127 {
            return Err(error("MIDI pitch must be in 0–127"));
        }
        let ticks = daw_core::MIDI_TICKS_PER_BEAT;
        let pattern = daw_core::MidiPattern {
            length_ticks: ticks,
            notes: vec![daw_core::MidiNote {
                id: Id::new_v4(),
                start_tick: 0,
                length_ticks: ticks,
                pitch,
                velocity: 100,
            }],
        };
        let rate = self.project.sample_rate_hz;
        let minimum = self
            .project
            .midi_frame(ticks)
            .min(u64::from(rate) / 2)
            .max(1);
        let (mut renderer, _) = self.audition_renderer(track, pattern, minimum, cancelled)?;
        renderer.begin_note_audition(track, pitch);
        Ok(NoteAudition {
            renderer,
            rate,
            minimum,
            frame: 0,
            release_frame: None,
            block: self.project.buffer_size_frames as usize,
            natural_silence: None,
        })
    }
}

/// Worker-owned instrument history for press/release audition. No full held-note buffer.
pub struct NoteAudition {
    renderer: daw_engine::Renderer,
    rate: u32,
    minimum: u64,
    frame: u64,
    release_frame: Option<u64>,
    block: usize,
    // Natural previews end after voices finish and one second of output silence.
    // This is a silence window, not a limit on release or sample duration.
    natural_silence: Option<u64>,
}
impl NoteAudition {
    /// Adapt worker batches to the device callback, with a fixed memory bound.
    pub fn set_chunk_frames(&mut self, frames: usize) {
        self.block = frames.clamp(1, daw_engine::NOTE_AUDITION_MAX_CHUNK_FRAMES);
    }
    /// Render the next bounded block. An early release waits for the previous preview gate.
    pub fn next_chunk(&mut self, released: bool) -> Option<Vec<[f32; 2]>> {
        if self
            .natural_silence
            .is_some_and(|frames| frames >= u64::from(self.rate))
        {
            return None;
        }
        if released && self.release_frame.is_none() && self.frame >= self.minimum {
            self.renderer.release_note_audition();
            self.release_frame = Some(self.frame);
        }
        let end = self
            .release_frame
            .filter(|_| self.natural_silence.is_none())
            .map(|frame| frame.saturating_add(u64::from(self.rate)));
        if end.is_some_and(|end| self.frame >= end) {
            return None;
        }
        let mut count = self.block;
        if released && self.frame < self.minimum {
            count = count.min((self.minimum - self.frame) as usize);
        }
        if let Some(end) = end {
            count = count.min((end - self.frame) as usize);
        }
        let mut samples = vec![[0.0; 2]; count];
        self.renderer.render_offline(&mut samples);
        if let Some(silence) = &mut self.natural_silence {
            if self.renderer.audition_active() || self.release_frame.is_none() {
                *silence = 0;
            } else {
                for sample in &samples {
                    if sample.iter().any(|value| value.abs() > 0.000001) {
                        *silence = 0;
                    } else {
                        *silence = silence.saturating_add(1);
                    }
                }
            }
        }
        let fade = u64::from((self.rate / 200).max(1));
        for (i, sample) in samples.iter_mut().enumerate() {
            let frame = self.frame + i as u64;
            let gain = (frame as f32 / fade as f32)
                .min(1.0)
                .min(end.map_or(1.0, |end| (end - frame - 1) as f32 / fade as f32));
            sample.iter_mut().for_each(|value| *value *= gain);
        }
        self.frame = self.frame.saturating_add(count as u64);
        Some(samples)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use daw_core::{Chord, ChordKind, Edit, OscillatorSettings};
    fn session() -> (Session, Id) {
        let mut session = Session::default();
        let track = session.project.add_midi_track().unwrap();
        session.project.tracks[0].instrument = Some(OscillatorSettings::default().into());
        session.project.transport.playhead_frame = 12345;
        (session, track)
    }

    fn beat_session() -> (Session, Id, Id) {
        let mut session = Session::default();
        let track = session.project.add_beat_track().unwrap();
        let mut row = daw_core::BeatSubtrack::new("Preview".into());
        row.instrument = OscillatorSettings::default().into();
        let id = row.id;
        session
            .project
            .edit(Edit::Beat {
                track_id: track,
                edit: daw_core::BeatEdit::Add {
                    subtrack: Box::new(row),
                    index: 0,
                },
            })
            .unwrap();
        (session, track, id)
    }

    #[test]
    fn explicit_beat_gate_keeps_long_steps_while_automatic_preview_stays_bounded() {
        let (mut session, track, row) = beat_session();
        session.project.edit(Edit::SetTempo { bpm: 5.0 }).unwrap();
        let resolution = daw_core::BeatResolution::Quarter;
        let preview = session
            .beat_subtrack_audition(track, row, 0, resolution, &|| false)
            .unwrap();
        assert_eq!(
            preview.minimum,
            session.project.midi_frame(resolution.step_ticks())
        );
        assert_eq!(
            preview.minimum,
            12 * u64::from(session.project.sample_rate_hz)
        );
        let (_, gate) = session
            .beat_audition_renderer(
                track,
                row,
                0,
                BeatPreview::Automatic(resolution, 100),
                &|| false,
            )
            .unwrap();
        assert_eq!(gate, 8 * u64::from(session.project.sample_rate_hz));
    }

    #[test]
    fn chord_and_automatic_beat_render_dry_release_inside_the_finite_tail() {
        let peak = |samples: &[[f32; 2]]| {
            samples
                .iter()
                .flatten()
                .map(|v| v.abs())
                .fold(0.0, f32::max)
        };
        for rate in daw_core::SAMPLE_RATES {
            for capped in [false, true] {
                if capped && rate != 48_000 {
                    continue;
                }
                let (mut midi, track) = session();
                let (mut beat, kit, row) = beat_session();
                for session in [&mut midi, &mut beat] {
                    session.project.sample_rate_hz = rate;
                    if capped {
                        session.project.edit(Edit::SetTempo { bpm: 5.0 }).unwrap();
                    }
                }
                let midi_instrument = midi.project.tracks[0].instrument.as_mut().unwrap();
                let beat_row = &mut beat.project.tracks[0].beat.as_mut().unwrap().subtracks[0];
                for instrument in [midi_instrument, &mut beat_row.instrument] {
                    let layer = &mut instrument.layers[0];
                    layer.oscillators[0].waveform = daw_core::Waveform::Sine;
                    layer.envelopes[0].settings.release.time_ms = 300.0;
                }
                let midi_before = midi.project.clone();
                let beat_before = beat.project.clone();
                let chord = daw_core::Chord {
                    root: 0,
                    kind: daw_core::ChordKind::Major,
                };
                let resolution = if capped {
                    daw_core::BeatResolution::Quarter
                } else {
                    daw_core::BeatResolution::Sixteenth
                };
                let chord_samples = midi.audition_chord(track, chord, &|| false).unwrap();
                let beat_samples = beat
                    .audition_beat_step(kit, row, 0, resolution, &|| false)
                    .unwrap();
                for (samples, ticks) in [
                    (chord_samples, 4 * daw_core::MIDI_TICKS_PER_BEAT),
                    (beat_samples, resolution.step_ticks()),
                ] {
                    let gate = midi.project.midi_frame(ticks).min(8 * u64::from(rate)) as usize;
                    let rate = rate as usize;
                    assert_eq!(samples.len(), gate + rate);
                    assert!(peak(&samples[gate - rate / 100..gate]) > 0.01);
                    assert!(peak(&samples[gate..gate + rate / 50]) > 0.01);
                    assert_eq!(peak(&samples[gate + rate / 3..]), 0.0);
                    assert_eq!(samples[0], [0.0; 2]);
                    assert_eq!(samples[gate + rate - 1], [0.0; 2]);
                }
                assert_eq!(midi.project, midi_before);
                assert_eq!(beat.project, beat_before);

                beat.project.tracks[0].beat.as_mut().unwrap().subtracks[0].muted = true;
                let suppressed = beat
                    .audition_beat_step(kit, row, 0, resolution, &|| false)
                    .unwrap();
                assert_eq!(peak(&suppressed), 0.0);
            }
        }
    }

    fn natural_preview(session: &Session, track: Id, row: Id) -> Vec<[f32; 2]> {
        let mut preview = session
            .beat_subtrack_audition(track, row, 0, daw_core::BeatResolution::Sixteenth, &|| {
                false
            })
            .unwrap();
        preview.set_chunk_frames(509);
        let mut samples = Vec::new();
        while let Some(chunk) = preview.next_chunk(true) {
            assert!(chunk.len() <= 509);
            samples.extend(chunk);
            assert!(
                samples.len() < session.project.sample_rate_hz as usize * 10,
                "a finite instrument must finish naturally"
            );
        }
        samples
    }

    #[test]
    fn beat_button_preserves_long_release_and_uses_the_compiled_mix_eligibility() {
        let (mut session, track, row) = beat_session();
        let instrument =
            &mut session.project.tracks[0].beat.as_mut().unwrap().subtracks[0].instrument;
        instrument.layers[0].envelopes[0].settings.release.time_ms = 2500.0;
        let before = session.project.clone();
        let samples = natural_preview(&session, track, row);
        let rate = session.project.sample_rate_hz as usize;
        assert!(
            samples[rate * 3 / 2..rate * 2]
                .iter()
                .flatten()
                .any(|v| v.abs() > 0.00001),
            "the release must survive the former step boundary and one-second cutoff"
        );
        assert!(samples.len() > rate * 3);
        assert!(
            samples[samples.len() - rate / 2..]
                .iter()
                .flatten()
                .all(|v| v.abs() <= 0.000001)
        );
        assert_eq!(session.project, before);
        assert!(
            session
                .beat_subtrack_audition(track, row, 0, daw_core::BeatResolution::Sixteenth, &|| {
                    true
                })
                .is_err()
        );
        assert!(
            session
                .beat_subtrack_audition(
                    track,
                    Id::new_v4(),
                    0,
                    daw_core::BeatResolution::Sixteenth,
                    &|| false
                )
                .is_err()
        );
        session.project.tracks[0].beat.as_mut().unwrap().subtracks[0].muted = true;
        assert!(
            natural_preview(&session, track, row)
                .iter()
                .flatten()
                .all(|v| *v == 0.0)
        );
        let beat = session.project.tracks[0].beat.as_mut().unwrap();
        beat.subtracks[0].muted = false;
        let mut other = daw_core::BeatSubtrack::new("Solo".into());
        other.soloed = true;
        beat.subtracks.push(other);
        assert!(
            natural_preview(&session, track, row)
                .iter()
                .flatten()
                .all(|v| *v == 0.0)
        );
    }

    #[test]
    fn beat_button_lets_a_long_one_shot_reach_its_source_end() {
        let (mut session, track, row) = beat_session();
        let layer = &mut session.project.tracks[0].beat.as_mut().unwrap().subtracks[0]
            .instrument
            .layers[0];
        layer.oscillators.clear();
        layer.oscillator_enabled = false;
        // Isolate the sampler's One-shot lifecycle from an intentional ADSR cut.
        layer.amplitude.enabled = false;
        layer.sampler = Some(daw_core::SamplerSettings::default());
        let layer_id = layer.id;
        let path = std::env::temp_dir().join(format!("daw-preview-{}.wav", Id::new_v4()));
        let rate = session.project.sample_rate_hz;
        let mut wav = hound::WavWriter::create(
            &path,
            hound::WavSpec {
                channels: 2,
                sample_rate: rate,
                bits_per_sample: 32,
                sample_format: hound::SampleFormat::Float,
            },
        )
        .unwrap();
        for frame in 0..rate * 3 {
            let value = (frame as f32 * 440.0 * std::f32::consts::TAU / rate as f32).sin() * 0.25;
            wav.write_sample(value).unwrap();
            wav.write_sample(value).unwrap();
        }
        wav.finalize().unwrap();
        let prepared = session.with_sampler_file(row, layer_id, &path);
        std::fs::remove_file(path).unwrap();
        session = prepared.unwrap();
        let before = session.project.clone();
        let samples = natural_preview(&session, track, row);
        let rate = rate as usize;
        assert!(
            samples[rate * 2..rate * 3 - rate / 100]
                .iter()
                .flatten()
                .any(|v| v.abs() > 0.01),
            "one-shot playback must outlive the step gate"
        );
        assert!(samples.len() >= rate * 4);
        assert_eq!(session.project, before);
        let automatic = session
            .audition_beat_step(track, row, 0, daw_core::BeatResolution::Sixteenth, &|| {
                false
            })
            .unwrap();
        assert!(
            automatic[rate / 2..rate]
                .iter()
                .flatten()
                .any(|v| v.abs() > 0.01)
        );
        assert_eq!(automatic.last(), Some(&[0.0; 2]));
        session.project.tracks[0].beat.as_mut().unwrap().subtracks[0]
            .instrument
            .layers[0]
            .sampler
            .as_mut()
            .unwrap()
            .trigger = daw_core::SamplerTrigger::Gate;
        let gated = natural_preview(&session, track, row);
        assert!(gated.iter().flatten().any(|v| v.abs() > 0.01));
        assert!(
            gated.len() < rate * 2,
            "Gate must retain the instrument's note-off policy"
        );
    }
    #[test]
    fn beat_step_preview_is_isolated_bounded_and_retains_the_project() {
        let mut session = Session::default();
        let track = session.project.add_beat_track().unwrap();
        let mut row = daw_core::BeatSubtrack::new("Kick".into());
        row.instrument = OscillatorSettings::default().into();
        let row_id = row.id;
        session
            .project
            .edit(Edit::Beat {
                track_id: track,
                edit: daw_core::BeatEdit::Add {
                    subtrack: Box::new(row),
                    index: 0,
                },
            })
            .unwrap();
        session.project.add_beat_pattern(track, 0).unwrap();
        session.project.transport.playhead_frame = 12345;
        let before = session.project.clone();
        let resolution = daw_core::BeatResolution::Sixteenth;
        let samples = session
            .audition_beat_step(track, row_id, 0, resolution, &|| false)
            .unwrap();
        assert_eq!(
            samples.len() as u64,
            session.project.midi_frame(resolution.step_ticks())
                + u64::from(session.project.sample_rate_hz)
        );
        assert!(samples.iter().flatten().any(|s| s.abs() > 0.01));
        assert_eq!(samples.first(), Some(&[0.0; 2]));
        assert_eq!(samples.last(), Some(&[0.0; 2]));
        let mut empty_arrangement = session.clone();
        empty_arrangement.project.tracks[0].clips.clear();
        let preview = empty_arrangement
            .audition_beat_step(track, row_id, 0, resolution, &|| false)
            .unwrap();
        assert_eq!(
            preview, samples,
            "explicit preview does not need any arranged pattern"
        );
        let transposed = session
            .audition_beat_step(track, row_id, 12, resolution, &|| false)
            .unwrap();
        assert_ne!(samples, transposed);
        let soft_hit = session
            .audition_beat_step_at_velocity(track, row_id, 0, resolution, 25, &|| false)
            .unwrap();
        let energy = |data: &[[f32; 2]]| data.iter().flatten().map(|s| s * s).sum::<f32>();
        assert!(energy(&soft_hit) > 0.0 && energy(&soft_hit) < energy(&samples) * 0.1);
        session.project.tracks[0].gain_db = -6.0;
        let quieter = session
            .audition_beat_step(track, row_id, 0, resolution, &|| false)
            .unwrap();
        assert!(energy(&quieter) < energy(&samples) * 0.3);
        session.project = before.clone();
        assert!(
            session
                .audition_beat_step(track, Id::new_v4(), 0, resolution, &|| false)
                .is_err()
        );
        assert!(
            session
                .audition_beat_step(track, row_id, 0, resolution, &|| true)
                .is_err()
        );
        assert_eq!(session.project, before);
        session.project.edit(Edit::SetTempo { bpm: 1.0 }).unwrap();
        let bounded = session
            .audition_beat_step(track, row_id, 0, daw_core::BeatResolution::Quarter, &|| {
                false
            })
            .unwrap();
        assert_eq!(bounded.len(), 9 * session.project.sample_rate_hz as usize);
    }

    #[test]
    fn held_notes_keep_rendering_until_release_and_quick_clicks_keep_the_minimum() {
        for rate in [44_100, 48_000, 88_200, 96_000, 176_400, 192_000] {
            let (mut session, track) = session();
            session.project.sample_rate_hz = rate;
            let before = session.project.clone();
            let mut quick = session.held_note_audition(track, 60, &|| false).unwrap();
            quick.set_chunk_frames(rate as usize + 17);
            let mut quick_samples = Vec::new();
            while let Some(chunk) = quick.next_chunk(true) {
                quick_samples.extend(chunk);
            }
            assert_eq!(quick_samples.len(), (rate + rate / 2) as usize);
            assert_eq!(*quick_samples.last().unwrap(), [0.0; 2]);
            let mut held = session.held_note_audition(track, 60, &|| false).unwrap();
            held.set_chunk_frames(rate as usize / 200 + 3);
            let mut frames = 0;
            let mut last = Vec::new();
            while frames < rate as usize * 2 {
                last = held.next_chunk(false).unwrap();
                frames += last.len();
            }
            assert!(last.iter().flatten().any(|s| s.abs() > 0.01));
            let mut tail = 0;
            while let Some(chunk) = held.next_chunk(true) {
                tail += chunk.len();
            }
            assert_eq!(tail, rate as usize);
            assert_eq!(session.project, before);
        }
    }

    #[test]
    fn held_piano_roll_note_preserves_release_within_its_preview_window() {
        for routed in [false, true] {
            let (mut session, track) = session();
            let instrument = session.project.instrument_settings_mut(track).unwrap();
            let layer = &mut instrument.layers[0];
            let layer_id = layer.id;
            layer.amplitude.install(true);
            let contour = layer.amplitude.contour.as_mut().unwrap();
            contour.release.time_ms = 2_000.0;
            contour.release.shape = daw_core::CurveShape::Linear;
            if routed {
                assert!(instrument.split_amplitude_envelope(layer_id));
            }
            let rate = session.project.sample_rate_hz as usize;
            let mut note = session.held_note_audition(track, 60, &|| false).unwrap();
            note.set_chunk_frames(512);
            let mut held = 0;
            while held < rate {
                held += note.next_chunk(false).unwrap().len();
            }
            let tail: Vec<_> = std::iter::from_fn(|| note.next_chunk(true))
                .flatten()
                .collect();
            assert_eq!(tail.len(), rate);
            assert!(
                tail[rate * 9 / 10..rate * 95 / 100]
                    .iter()
                    .any(|s| s[0].abs() > 0.02)
            );
            assert_eq!(tail.last(), Some(&[0.0; 2]));
        }
    }

    #[test]
    fn note_preview_is_bounded_at_all_rates_and_keeps_the_live_project() {
        for rate in [44_100, 48_000, 88_200, 96_000, 176_400, 192_000] {
            let (mut session, track) = session();
            session.project.sample_rate_hz = rate;
            let before = session.project.clone();
            let samples = session.audition_note(track, 60, &|| false).unwrap();
            assert_eq!(samples.len(), (rate + rate / 2) as usize);
            assert!(samples.iter().flatten().all(|s| s.is_finite()));
            assert!(samples.iter().flatten().any(|s| s.abs() > 0.01));
            assert_eq!(samples[0], [0.0; 2]);
            assert_eq!(*samples.last().unwrap(), [0.0; 2]);
            assert_eq!(session.project, before);
            assert!(session.audition_note(track, 128, &|| false).is_err());
            assert!(session.audition_note(track, 60, &|| true).is_err());
        }
    }

    #[test]
    fn chord_preview_uses_selected_instrument_and_bus_mix_without_changing_project() {
        let (mut session, track) = session();
        let other = session.project.add_midi_track().unwrap();
        session.project.tracks[1].soloed = true;
        session
            .project
            .add_midi_chords(
                Some(other),
                0,
                &[Chord {
                    root: 9,
                    kind: ChordKind::Minor,
                }],
            )
            .unwrap();
        let beat = session.project.add_beat_track().unwrap();
        let mut subtrack = daw_core::BeatSubtrack::new("Solo".into());
        subtrack.soloed = true;
        session
            .project
            .edit(daw_core::Edit::Beat {
                track_id: beat,
                edit: daw_core::BeatEdit::Add {
                    subtrack: Box::new(subtrack),
                    index: 0,
                },
            })
            .unwrap();
        let group = Id::new_v4();
        session
            .project
            .edit(Edit::GroupTracks {
                track_ids: vec![track],
                group_id: group,
                name: "Bus".into(),
            })
            .unwrap();
        let before = serde_json::to_string(&session.project).unwrap();
        let chord = Chord {
            root: 0,
            kind: ChordKind::Major,
        };
        let samples = session.audition_chord(track, chord, &|| false).unwrap();
        assert_eq!(samples.len(), 144_000);
        assert!(samples.iter().flatten().any(|s| s.abs() > 0.01));
        assert_eq!(samples[0], [0.0; 2]);
        assert_eq!(*samples.last().unwrap(), [0.0; 2]);
        assert_eq!(serde_json::to_string(&session.project).unwrap(), before);
        session
            .project
            .tracks
            .iter_mut()
            .find(|t| t.id == group)
            .unwrap()
            .gain_db = -6.0;
        let quieter = session.audition_chord(track, chord, &|| false).unwrap();
        let gain = daw_core::linear_gain(-6.0);
        for (a, b) in samples.iter().zip(&quieter) {
            for ch in 0..2 {
                assert!((a[ch] * gain - b[ch]).abs() < 0.00001);
            }
        }
        session
            .project
            .tracks
            .iter_mut()
            .find(|t| t.id == track)
            .unwrap()
            .muted = true;
        assert!(
            session
                .audition_chord(track, chord, &|| false)
                .unwrap()
                .iter()
                .flatten()
                .all(|s| *s == 0.0)
        );
    }
    #[test]
    fn preview_rejects_non_midi_targets_and_cancellation_and_caps_slow_tempo() {
        let (mut session, track) = session();
        let chord = Chord {
            root: 0,
            kind: ChordKind::Major,
        };
        assert!(session.audition_chord(track, chord, &|| true).is_err());
        let audio = session.project.add_track().unwrap();
        assert!(session.audition_chord(audio, chord, &|| false).is_err());
        assert!(
            session
                .audition_chord(Id::new_v4(), chord, &|| false)
                .is_err()
        );
        session.project.tempo_bpm = 10.0;
        assert_eq!(
            session
                .audition_chord(track, chord, &|| false)
                .unwrap()
                .len(),
            9 * 48_000
        );
    }
}
