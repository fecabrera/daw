use super::*;

pub(super) fn velocity_fingerprint(project: &Project, track: &Track) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hash = std::collections::hash_map::DefaultHasher::new();
    for clip in track.clips.iter().filter(|clip| !clip.muted) {
        if let Some(pattern) = project
            .assets
            .iter()
            .find(|asset| asset.id == clip.asset_id)
            .and_then(|asset| asset.midi_pattern.as_ref())
        {
            let mut notes: Vec<_> = pattern.notes.iter().collect();
            notes.sort_unstable_by_key(|note| note.id);
            for note in notes {
                (note.id, note.velocity).hash(&mut hash);
            }
        }
    }
    hash.finish()
}

pub(crate) struct VelocityPatch {
    fingerprint: u64,
    events: Vec<(usize, Id, usize, Id, u8)>,
}
impl VelocityPatch {
    pub(crate) fn prepare(
        project: &Project,
        track: &Track,
        changes: &std::collections::HashMap<Id, std::collections::HashMap<Id, u8>>,
        first_frame: &mut u64,
    ) -> Self {
        let mut events = Vec::new();
        let clips = track
            .clips
            .iter()
            .filter(|clip| !clip.muted)
            .filter_map(|clip| {
                let pattern = project
                    .assets
                    .iter()
                    .find(|asset| asset.id == clip.asset_id)?
                    .midi_pattern
                    .as_ref()?;
                Some((clip, pattern))
            });
        for (index, (clip, pattern)) in clips.enumerate() {
            let Some(velocities) = changes.get(&clip.asset_id) else {
                continue;
            };
            *first_frame = (*first_frame).min(clip.start_frame);
            let mut ordered = Vec::with_capacity(pattern.notes.len() * 2);
            for note in &pattern.notes {
                let start = project.midi_frame(note.start_tick);
                let end = project
                    .midi_frame(note.start_tick + note.length_ticks)
                    .max(start + 1);
                ordered.extend([(start, true, note.id), (end, false, note.id)]);
            }
            ordered.sort_unstable();
            for (event, (_, on, id)) in ordered.into_iter().enumerate() {
                if on && let Some(&velocity) = velocities.get(&id) {
                    events.push((index, clip.id, event, id, velocity));
                }
            }
        }
        Self {
            fingerprint: velocity_fingerprint(project, track),
            events,
        }
    }
    pub(crate) fn is_empty(&self) -> bool {
        self.events.is_empty()
    }
    pub(crate) fn len(&self) -> usize {
        self.events.len()
    }
    pub(crate) fn heap_bytes(&self) -> u64 {
        daw_unit_core::memory::vec_bytes(&self.events)
    }
    pub(crate) fn matches(&self, runtime: &MidiTrackRuntime) -> bool {
        self.events.iter().all(|&(clip, clip_id, event, note, _)| {
            runtime.clips.get(clip).is_some_and(|clip| {
                clip.clip.id == clip_id
                    && clip
                        .events
                        .get(event)
                        .is_some_and(|event| event.note == note && event.on.is_some())
            })
        })
    }
    pub(crate) fn apply(&self, runtime: &mut MidiTrackRuntime) {
        for &(clip, _, event, _, velocity) in &self.events {
            runtime.clips[clip].events[event].on.as_mut().unwrap().1 = velocity;
        }
        runtime.velocity_fingerprint = self.fingerprint;
    }
}

struct LayerMixTarget {
    index: usize,
    gain: [f32; 2],
    sampler: Option<(f32, bool)>,
}

pub(crate) struct InstrumentMixTargets {
    main: [f32; 2],
    layers: Vec<LayerMixTarget>,
    live_ready: Option<[bool; 128]>,
}
impl InstrumentMixTargets {
    pub(crate) fn prepare(
        plan: &crate::RenderPlan,
        instrument: &mut daw_core::InstrumentSettings,
        desired: &daw_core::InstrumentSettings,
        old: &daw_core::InstrumentSettings,
    ) -> Option<Self> {
        let mut changed =
            (instrument.main.gain_db, instrument.main.pan) != (old.main.gain_db, old.main.pan);
        let main = bus_gains(instrument.main.gain_db, instrument.main.pan);
        (instrument.main.gain_db, instrument.main.pan) = (old.main.gain_db, old.main.pan);
        let any_solo = instrument.layers.iter().any(|layer| layer.soloed);
        let mut layers: Vec<_> = instrument.layers.iter_mut().collect();
        layers.sort_unstable_by_key(|layer| layer.id);
        let mut targets = Vec::new();
        let mut sampler_power = false;
        for (index, layer) in layers.into_iter().enumerate() {
            let old = old
                .layers
                .iter()
                .find(|candidate| candidate.id == layer.id)?;
            let gain = layer_gains(layer, any_solo);
            changed |= (layer.gain_db, layer.pan, layer.muted, layer.soloed)
                != (old.gain_db, old.pan, old.muted, old.soloed);
            (layer.gain_db, layer.pan, layer.muted, layer.soloed) =
                (old.gain_db, old.pan, old.muted, old.soloed);
            let sampler = match (&mut layer.sampler, &old.sampler) {
                (Some(sample), Some(old))
                    if (sample.gain_db, sample.enabled) != (old.gain_db, old.enabled) =>
                {
                    sampler_power |= sample.enabled != old.enabled;
                    let target = (daw_sampler::Sampler::gain_target(sample), sample.enabled);
                    (sample.gain_db, sample.enabled) = (old.gain_db, old.enabled);
                    changed = true;
                    Some(target)
                }
                _ => None,
            };
            targets.push(LayerMixTarget {
                index,
                gain,
                sampler,
            });
        }
        let live_ready = sampler_power.then(|| {
            std::array::from_fn(|pitch| {
                desired
                    .layers
                    .iter()
                    .filter_map(|layer| layer.sampler.as_ref())
                    .all(|sampler| {
                        !sampler.enabled
                            || if let Some(audio) = plan.sampler_audio.get(&sampler.id) {
                                audio.variants().any(|(offset, _)| {
                                    i16::from(sampler.root_note) + i16::from(offset) == pitch as i16
                                })
                            } else {
                                plan.audio.contains_key(&sampler.id)
                                    && pitch == usize::from(sampler.root_note)
                            }
                    })
            })
        });
        changed.then_some(Self {
            main,
            layers: targets,
            live_ready,
        })
    }
    pub(crate) fn callback_work(&self, runtime: &MidiTrackRuntime) -> usize {
        self.layers
            .len()
            .saturating_mul(1 + runtime.voices.len() + runtime.live_voices.len())
    }
    pub(crate) fn heap_bytes(&self) -> u64 {
        daw_unit_core::memory::vec_bytes(&self.layers)
    }
    pub(crate) fn apply(&self, runtime: &mut MidiTrackRuntime, fade: u32) {
        let idle = runtime
            .voices
            .iter()
            .chain(&runtime.live_voices)
            .all(|voice| !voice.active_last_sample);
        if self.main != runtime.main_target {
            runtime.main_target = self.main;
            runtime.main_remaining = fade;
        }
        if let Some(ready) = self.live_ready {
            runtime.live_ready = ready;
        }
        for target in &self.layers {
            let bus = &mut runtime.layer_effects[target.index];
            bus.set_gain_target(target.gain, fade, idle);
            if let Some((_, enabled)) = target.sampler
                && let Some(output) = &mut bus.source_output
            {
                output.level.set_enabled(enabled);
            }
            for voice in runtime.voices.iter_mut().chain(&mut runtime.live_voices) {
                let layer = &mut voice.layers[target.index];
                if layer.gain_target != target.gain {
                    layer.gain_target = target.gain;
                    if idle {
                        layer.gain = target.gain;
                    }
                    layer.gain_remaining = if idle { 0 } else { fade };
                }
                if let Some((gain, _)) = target.sampler
                    && let Some(sampler) = &mut layer.sampler
                {
                    sampler.set_gain_target(gain);
                }
            }
        }
    }
}
