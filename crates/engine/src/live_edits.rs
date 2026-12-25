//! Worker-validated live edits with bounded callback publication.
use super::*;
use daw_core::{MidiOptions, TrackKind};
use daw_unit_core::memory::vec_bytes;

const MAX_LIVE_WRITES: usize = 4096;

pub(super) struct MixTargets {
    dry: Vec<[f32; 4]>,
    pub(super) sends: send_routing::SendTargets,
    master: f32,
    inputs: Vec<(usize, MidiOptions)>,
    instruments: Vec<(usize, midi::InstrumentMixTargets)>,
}

impl MixTargets {
    pub(super) fn prepare(old: &RenderPlan, next: &RenderPlan) -> Option<Self> {
        let before = &old.project;
        let after = &next.project;
        if !before.hosted_units().is_empty()
            || !after.hosted_units().is_empty()
            || !old.beat_tracks.is_empty()
            || before.tracks.iter().any(|t| t.beat.is_some())
            || before
                .assets
                .iter()
                .any(|asset| asset.rendered_audio.is_some())
        {
            return None;
        }
        let mut inputs = Vec::new();
        let mut instruments = Vec::new();
        if !old.same_live_edit_plan(next, |normalized| {
            normalized.master.gain_db = before.master.gain_db;
            for (index, (track, old)) in
                normalized.tracks.iter_mut().zip(&before.tracks).enumerate()
            {
                (track.gain_db, track.pan, track.muted, track.soloed) =
                    (old.gain_db, old.pan, old.muted, old.soloed);
                if track.midi_options.input_channel != old.midi_options.input_channel
                    || track.midi_options.monitor != old.midi_options.monitor
                {
                    inputs.push((index, old.midi_options));
                    track.midi_options.input_channel = old.midi_options.input_channel;
                    track.midi_options.monitor = old.midi_options.monitor;
                }
                for (send, old) in track.sends.iter_mut().zip(&old.sends) {
                    (send.gain_db, send.enabled, send.tap) = (old.gain_db, old.enabled, old.tap);
                }
                if let (Some(instrument), Some(old)) = (&mut track.instrument, &old.instrument)
                    && let Some(targets) = midi::InstrumentMixTargets::prepare(
                        next,
                        instrument,
                        after.tracks[index].instrument.as_ref().unwrap(),
                        old,
                    )
                {
                    instruments.push((index, targets));
                }
            }
        }) {
            return None;
        }
        let dry = dry_gains(after);
        let sends = send_routing::SendTargets::new(after);
        if dry.len() + sends.len() + inputs.len() > MAX_LIVE_WRITES {
            return None;
        }
        // Voice fanout is checked against the active renderer at publication.
        Some(Self {
            dry,
            sends,
            master: linear_gain(after.master.gain_db),
            inputs,
            instruments,
        })
    }

    pub(super) fn admissible(&self, renderer: &Renderer) -> bool {
        // A routing change can release every reserved live voice on its track.
        let fixed_work = self.dry.len() + self.sends.len() + 128 * self.inputs.len();
        self.instruments
            .iter()
            .try_fold(fixed_work, |work, (track, targets)| {
                let runtime = renderer.midi.get(*track)?.as_ref()?;
                Some(work.saturating_add(targets.callback_work(runtime)))
            })
            .is_some_and(|work| work <= MAX_LIVE_WRITES)
    }

    pub(super) fn apply(&self, renderer: &mut Renderer, project: &Project) {
        let fade = (project.sample_rate_hz / 200).max(1);
        apply_dry_gains(renderer, &self.dry, self.master, fade);
        renderer.buses.sends.apply_targets(&self.sends);
        for &(track, old) in &self.inputs {
            if let Some(runtime) = &mut renderer.midi[track] {
                let current = project.tracks[track].midi_options;
                if current.input_channel != old.input_channel
                    || (old.monitor.allows_live_input(runtime.live_enabled())
                        && !current.monitor.allows_live_input(runtime.live_enabled()))
                {
                    runtime.release_live();
                }
            }
        }
        for (track, targets) in &self.instruments {
            if let Some(runtime) = &mut renderer.midi[*track] {
                targets.apply(runtime, fade);
            }
        }
    }

    pub(super) fn heap_bytes(&self) -> u64 {
        vec_bytes(&self.dry)
            + self.sends.heap_bytes()
            + vec_bytes(&self.inputs)
            + vec_bytes(&self.instruments)
            + self
                .instruments
                .iter()
                .map(|(_, targets)| targets.heap_bytes())
                .sum::<u64>()
    }
}

pub(super) fn dry_gains(project: &Project) -> Vec<[f32; 4]> {
    let audible = project.track_mix_audible();
    project
        .tracks
        .iter()
        .zip(audible)
        .map(|(track, audible)| {
            let [mono, stereo] = track_processing::track_pan_coefficients(track);
            let gain = if audible {
                linear_gain(track.gain_db)
            } else {
                0.0
            };
            [
                mono[0] * gain,
                mono[1] * gain,
                stereo[0] * gain,
                stereo[1] * gain,
            ]
        })
        .collect()
}

pub(super) fn apply_dry_gains(
    renderer: &mut Renderer,
    targets: &[[f32; 4]],
    master: f32,
    fade: u32,
) {
    for (gain, target) in renderer.gains.iter_mut().zip(targets) {
        if gain.target != *target {
            gain.target = *target;
            gain.remaining = fade;
        }
    }
    if renderer.master_target != master {
        renderer.master_target = master;
        renderer.master_remaining = fade;
    }
}

pub(super) struct FutureVelocity {
    first_frame: u64,
    tracks: Vec<(usize, midi::VelocityPatch)>,
}

impl FutureVelocity {
    pub(super) fn prepare(old: &RenderPlan, new: &RenderPlan) -> Option<Self> {
        let before = &old.project;
        let after = &new.project;
        if before.transport.r#loop.enabled
            || !old.beat_tracks.is_empty()
            || before.tracks.len() > MAX_LIVE_WRITES
            || !before.hosted_units().is_empty()
            || before.tracks.iter().any(|t| {
                !matches!(t.kind, TrackKind::Audio | TrackKind::Midi)
                    || t.group_id.is_some()
                    || !t.sends.is_empty()
            })
            || before
                .assets
                .iter()
                .any(|asset| asset.rendered_audio.is_some())
            || !audio_sidechain::specs(before).is_empty()
        {
            return None;
        }
        let mut changed = HashMap::new();
        if !old.same_live_edit_plan(new, |project| {
            for (asset, old) in project.assets.iter_mut().zip(&before.assets) {
                if let (Some(pattern), Some(old)) = (&mut asset.midi_pattern, &old.midi_pattern) {
                    let mut velocities = HashMap::new();
                    for (note, old) in pattern.notes.iter_mut().zip(&old.notes) {
                        if note.velocity != old.velocity {
                            velocities.insert(note.id, note.velocity);
                            note.velocity = old.velocity;
                        }
                    }
                    if !velocities.is_empty() {
                        changed.insert(asset.id, velocities);
                    }
                }
            }
        }) || changed.is_empty()
        {
            return None;
        }
        let mut first_frame = u64::MAX;
        let mut tracks = Vec::new();
        let mut writes = 0;
        for (index, track) in after
            .tracks
            .iter()
            .enumerate()
            .filter(|(_, t)| t.kind == TrackKind::Midi)
        {
            let patch = midi::VelocityPatch::prepare(after, track, &changed, &mut first_frame);
            if !patch.is_empty() {
                writes += patch.len();
                if writes > MAX_LIVE_WRITES {
                    return None;
                }
                tracks.push((index, patch));
            }
        }
        (!tracks.is_empty()).then_some(Self {
            first_frame,
            tracks,
        })
    }

    pub(super) fn admissible(&self, renderer: &Renderer) -> bool {
        renderer.playing
            && !renderer.recording
            && !renderer.prime_pending
            && !renderer.buffering
            && renderer.playhead.saturating_add(renderer.alignment.total) < self.first_frame
            && renderer
                .alignment
                .previous_feed
                .is_none_or(|frame| frame < self.first_frame)
            && self.tracks.iter().all(|(i, patch)| {
                renderer.midi[*i]
                    .as_ref()
                    .is_some_and(|runtime| patch.matches(runtime))
            })
    }

    pub(super) fn apply(&self, renderer: &mut Renderer) {
        for (index, patch) in &self.tracks {
            patch.apply(renderer.midi[*index].as_mut().unwrap());
        }
        // The hash includes the now-current note attributes, not the superseded plan.
        renderer.source_fingerprint =
            source_fingerprint(&renderer.plan, &renderer.midi, &renderer.audio_tracks);
    }

    pub(super) fn heap_bytes(&self) -> u64 {
        vec_bytes(&self.tracks)
            + self
                .tracks
                .iter()
                .map(|(_, patch)| patch.heap_bytes())
                .sum::<u64>()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn live_input_edit_releases_only_the_retargeted_tracks_voices() {
        let mut project = Project::default();
        let first = project.add_midi_track().unwrap();
        let second = project.add_midi_track().unwrap();
        for track in &mut project.tracks {
            track.midi_options.monitor = daw_core::MidiMonitor::On;
        }
        let base = RenderPlan {
            project,
            beat_tracks: Default::default(),
            external: Default::default(),
            audio: Default::default(),
            sampler_audio: Default::default(),
            stretched_audio: Default::default(),
        };
        let mut renderer = Renderer::new(base.clone());
        renderer.prepare_live_midi();
        renderer.play();
        renderer.live_midi_note_on_channel(Id::new_v4(), Some((60, 100)), Some(0));
        let mut edit = base.clone();
        edit.project.tracks[0].midi_options.input_channel = Some(2);
        let mut update = EffectUpdate::prepare(&base, edit).unwrap();
        let transport = renderer.transport_state();
        assert!(renderer.can_apply_effect_update(&update));
        renderer.apply_effect_update(&mut update);
        assert_eq!(transport, renderer.transport_state());
        for _ in 0..8192 {
            renderer.next_sample();
        }
        assert!(
            !renderer.midi[renderer.track_index[&first]]
                .as_ref()
                .unwrap()
                .live_active()
        );
        assert!(
            renderer.midi[renderer.track_index[&second]]
                .as_ref()
                .unwrap()
                .live_active()
        );
    }
}
