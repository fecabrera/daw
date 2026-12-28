mod bounce;
mod captured_taps;
pub use bounce::{BounceCapture, BounceFrame, bounce_tail_frames, offline_tail_cap};
mod effect_updates;
mod hosted_block;
mod hosted_control_delay;
mod hosted_graph;
mod hosted_node;
mod hosted_transport;
pub mod live_audio;
pub use effect_updates::{EffectUpdate, EffectUpdateFallback, MidiOutputSaturatorEdit};
mod beat;
mod beat_gain;
mod buses;
mod send_routing;
pub use beat::BeatVoicePlan;
mod cache_policy;
pub use cache_policy::{CachePolicy, CacheProfile};
mod live_edits;
mod memory;
pub use memory::{RendererMemory, prepared_model_bytes};
mod audio_sidechain;
mod continuous_modulation;
mod effects;
mod latency;
mod layer_effects;
mod lfo;
mod midi;
mod source_meters;
pub use source_meters::{SourceOutputStage, SourceOutputTarget};
mod compound_audio;
mod modulation;
mod parallel_tracks;
mod schedule;
pub use compound_audio::CompoundAudioSource;
mod streaming;
mod track_processing;
pub use parallel_tracks::{PreparationMode, PreparationStats};
mod transport_cache;
use daw_core::{Clip, Id, Project, linear_gain};
use daw_media::AudioData;
use std::collections::HashMap;
use std::sync::Arc;
pub use transport_cache::{LiveCatchUp, TransportCache, TransportCacheMemory};

/// Maximum bounded PCM chunk accepted by note-audition hosts.
pub const NOTE_AUDITION_MAX_CHUNK_FRAMES: usize = 1 << 20;

/// Worker endpoint and immutable state owners. No mutable native instance is cloned.
#[derive(Clone, Default)]
pub struct ExternalPreparation {
    pub host: Option<Arc<daw_plugin_host::HostClient>>,
    pub states: daw_plugin_host::StateBank,
    pub offline: bool,
    pub publish: bool,
}
#[derive(Clone)]
pub struct RenderPlan {
    pub external: ExternalPreparation,
    pub beat_tracks: HashMap<Id, BeatVoicePlan>,
    pub project: Project,
    pub audio: HashMap<Id, AudioData>,
    pub sampler_audio: HashMap<Id, daw_media::PreparedSampler>,
    pub stretched_audio: daw_media::ClipAudioCache,
}
impl RenderPlan {
    pub fn audio_for_clip(&self, clip: &Clip) -> Option<&AudioData> {
        daw_media::clip_audio(
            clip,
            &self.audio,
            &self.stretched_audio,
            self.project.stretch_engine,
        )
    }
    fn needs_stateful_render(&self) -> bool {
        self.project
            .assets
            .iter()
            .any(|a| a.compound_audio.is_some() || a.rendered_audio.is_some())
            || self
                .project
                .tracks
                .iter()
                .flat_map(|t| &t.clips)
                .any(|c| c.fades.fade_in.crossfade || c.fades.fade_out.crossfade)
            || self.audio.values().any(|audio| audio.disk.is_some())
            || self
                .stretched_audio
                .values()
                .any(|audio| audio.audio.disk.is_some())
            || self.project.all_effects().next().is_some()
            || self
                .project
                .tracks
                .iter()
                .any(|t| t.kind != daw_core::TrackKind::Audio)
    }
    /// Exact isolated sample. Effects/MIDI require replay from zero: use a persistent
    /// `Renderer::render_offline_at` for sequential or forward-range consumers.
    pub fn sample_at(&self, frame: u64) -> [f32; 2] {
        if self.needs_stateful_render() {
            let mut output = [[0.0; 2]];
            self.render(frame, &mut output);
            return output[0];
        }
        let mut mix = [0.0; 2];
        for t in &self.project.tracks {
            if !self.project.audible(t) {
                continue;
            }
            let gain = linear_gain(t.gain_db);
            if let Some(c) = t
                .clips
                .iter()
                .find(|c| !c.muted && frame >= c.start_frame && frame < c.end())
            {
                let Some(audio) = self.audio_for_clip(c) else {
                    continue;
                };
                let local = frame - c.start_frame;
                let source_frame = c.source_frame(local);
                let Some(source) = audio.samples.get(source_frame as usize) else {
                    continue;
                };
                let source = c.channels.apply(*source);
                let fade = sample_fade(c, local, source_frame, self.project.sample_rate_hz);
                let coefficients = pan_coefficients(t.pan, audio.metadata.channels == 1);
                let clip_gain = linear_gain(c.gain_db);
                for ch in 0..2 {
                    mix[ch] += source[ch] * gain * fade * coefficients[ch] * clip_gain;
                }
            }
        }
        let gain = linear_gain(self.project.master.gain_db);
        [mix[0] * gain, mix[1] * gain]
    }
    pub fn render(&self, start: u64, out: &mut [[f32; 2]]) {
        if self.needs_stateful_render() {
            let mut renderer = Renderer::new(self.clone());
            renderer.seek(0);
            renderer.render_offline_at(start, out);
            return;
        }
        for (i, s) in out.iter_mut().enumerate() {
            *s = self.sample_at(start + i as u64);
        }
    }
}
fn sample_fade(clip: &daw_core::Clip, local: u64, source_frame: u64, sample_rate_hz: u32) -> f32 {
    clip.fades
        .gain(local, clip.length_frames, sample_rate_hz)
        .min(clip_repeat_fade(clip, source_frame, sample_rate_hz))
}
/// Loop-seam fade for dry clip preparation. Outer boundaries remain the
/// responsibility of playback so a baked clip does not receive two fades.
pub fn clip_repeat_fade(clip: &daw_core::Clip, source_frame: u64, sample_rate_hz: u32) -> f32 {
    clip.repeat.map_or(1.0, |repeat| {
        clip_fade_at_rate(
            source_frame - clip.source_offset_frame,
            repeat.length_frames,
            sample_rate_hz,
        )
    })
}

pub fn clip_fade(position: u64, length: u64) -> f32 {
    clip_fade_at_rate(position, length, daw_core::SAMPLE_RATE)
}

pub fn clip_fade_at_rate(position: u64, length: u64, sample_rate_hz: u32) -> f32 {
    let fade = (u64::from(sample_rate_hz) / 200).max(1).min(length / 2);
    if fade == 0 {
        return 0.0;
    }
    ((position as f32 / fade as f32).min((length - 1 - position) as f32 / fade as f32))
        .clamp(0.0, 1.0)
}
pub fn pan_coefficients(pan: f32, mono: bool) -> [f32; 2] {
    if mono {
        let theta = (pan + 1.0) * std::f32::consts::FRAC_PI_4;
        [theta.cos().max(0.0), theta.sin().max(0.0)]
    } else {
        [1.0 - pan.max(0.0), 1.0 + pan.min(0.0)]
    }
}

/// Capacity for the largest current set of processed destination controls.
// Reserve complete parameter/grain snapshots without per-unit callback storage.
pub const MODULATION_SNAPSHOT_SIZE: usize = 32;
/// Envelope readings after the nine min/max parameter pairs.
pub const ENVELOPE_PLOT_POSITION: std::ops::Range<usize> = 18..20;
pub type ModulationSnapshot = [f32; MODULATION_SNAPSHOT_SIZE];
fn parameter_snapshot<const N: usize>(values: [f32; N]) -> ModulationSnapshot {
    std::array::from_fn(|i| values.get(i).copied().unwrap_or(f32::NAN))
}

/// Stable identity for UI parameter telemetry. Layer IDs are scoped to their track.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ModulationTarget {
    Hosted {
        unit: Id,
        parameter: Id,
    },
    Sidechain {
        route: Id,
        source: Id,
    },
    Noise {
        track: Id,
        layer: Id,
    },
    Envelope {
        track: Id,
        layer: Id,
        unit: Id,
    },
    Effect(Id),
    EffectBand {
        effect: Id,
        band: Id,
    },
    /// Playback position in prepared sample frames; shares the atomic telemetry transport.
    Sampler {
        track: Id,
        layer: Id,
    },
    Macro {
        track: Id,
        layer: Id,
        unit: Id,
    },
    Lfo {
        track: Id,
        layer: Id,
        unit: Id,
    },
    OscillatorLevel {
        track: Id,
        layer: Id,
    },
    Oscillator {
        track: Id,
        layer: Id,
        oscillator: Id,
    },
    Amplitude {
        track: Id,
        layer: Id,
    },
    AmplitudeEnvelope {
        track: Id,
        layer: Id,
    },
}

/// Clone only on control/workers: mutable DSP state is independent and meter handles detach.
/// Immutable decoded/prepared audio remains shared.
pub struct Renderer {
    hosted: Option<hosted_graph::HostedGraph>,
    pub clock: Arc<daw_core::MusicalClock>,
    capture_controls: Option<Vec<Vec<daw_unit_core::ModulationValue>>>,
    /// Prepared model. Update only through an effect transaction or renderer inheritance.
    pub plan: RenderPlan,
    /// Content bound for optional seek-cache warming, not a live transport limit.
    end_frame: u64,
    pub recording: bool,
    live_clock: u64,
    monitor_only: bool,
    audio_tracks: Vec<schedule::AudioTrack>,
    track_index: HashMap<Id, usize>,
    effect_tracks: HashMap<Id, Option<usize>>,
    pub playhead: u64,
    pub playing: bool,
    paused: bool,
    playback_start: Option<u64>,
    pub ramp: f32,
    gains: Vec<TrackGains>,
    effects: Vec<effects::EffectChain>,
    master_effects: effects::EffectChain,
    alignment: latency::Alignment,
    buses: buses::Buses,
    sidechains: audio_sidechain::Sidechains,
    sidechain_post: Vec<[f32; 4]>,
    midi: Vec<Option<midi::MidiTrackRuntime>>,
    master: f32,
    master_target: f32,
    master_remaining: u32,
    transition: u32,
    transition_from: [f32; 2],
    previous: [f32; 2],
    latent_held_mix: [f32; 2],
    source_fingerprint: u64,
    rendered_fingerprint: u64,
    effect_fingerprint: u64,
    prime_offset: u64,
    prime_pending: bool,
    latency_fill: u64,
    live_insert_latency: u64,
    effect_moves: Option<Vec<effect_updates::EffectMove>>,
    effect_additions: Option<Vec<Id>>,
    buffering: bool,
}
/// Coherent transport metadata for worker preparation; no DSP ownership crosses threads here.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TransportState {
    pub frame: u64,
    pub playing: bool,
    pub paused: bool,
    pub playback_start: Option<u64>,
}
#[derive(Clone)]
struct TrackGains {
    id: Id,
    value: [f32; 4],
    target: [f32; 4],
    remaining: u32,
    peak: [f32; 2],
}
enum InsertEffect {
    Builtin(Id),
    Hosted(Id),
    Group,
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum StateHandoff {
    Reprime,
    Preserve,
    InsertBuiltin,
    InsertHosted,
    InsertGroup,
    Remove,
    Move,
}
fn source_fingerprint(
    plan: &RenderPlan,
    midi: &[Option<midi::MidiTrackRuntime>],
    audio_tracks: &[schedule::AudioTrack],
) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hash = std::collections::hash_map::DefaultHasher::new();
    plan.project.sample_rate_hz.hash(&mut hash);
    for (index, (track, runtime)) in plan.project.tracks.iter().zip(midi).enumerate() {
        track.id.hash(&mut hash);
        track.group_id.hash(&mut hash);
        for send in &track.sends {
            send.id.hash(&mut hash);
            send.return_id.hash(&mut hash);
        }
        if let Some(runtime) = runtime {
            Some(runtime.fingerprint()).hash(&mut hash);
        } else {
            None::<u64>.hash(&mut hash);
            audio_tracks[index].source_identity().hash(&mut hash);
        }
    }
    hash.finish()
}

impl Renderer {
    /// Worker-only built-in snapshot. Native processing state must be rebuilt
    /// independently and replayed, so hosted graphs have no clone operation.
    pub fn snapshot(&self) -> Option<Self> {
        if self.hosted.is_some() {
            return None;
        }
        Some(Self {
            hosted: None,
            clock: self.clock.clone(),
            capture_controls: self.capture_controls.clone(),
            plan: self.plan.clone(),
            end_frame: self.end_frame,
            recording: self.recording,
            live_clock: self.live_clock,
            monitor_only: self.monitor_only,
            audio_tracks: self.audio_tracks.clone(),
            track_index: self.track_index.clone(),
            effect_tracks: self.effect_tracks.clone(),
            playhead: self.playhead,
            playing: self.playing,
            paused: self.paused,
            playback_start: self.playback_start,
            ramp: self.ramp,
            gains: self.gains.clone(),
            effects: self.effects.clone(),
            master_effects: self.master_effects.clone(),
            alignment: self.alignment.clone(),
            buses: self.buses.clone(),
            sidechains: self.sidechains.clone(),
            sidechain_post: self.sidechain_post.clone(),
            midi: self.midi.clone(),
            master: self.master,
            master_target: self.master_target,
            master_remaining: self.master_remaining,
            transition: self.transition,
            transition_from: self.transition_from,
            previous: self.previous,
            latent_held_mix: self.latent_held_mix,
            source_fingerprint: self.source_fingerprint,
            rendered_fingerprint: self.rendered_fingerprint,
            effect_fingerprint: self.effect_fingerprint,
            prime_offset: self.prime_offset,
            prime_pending: self.prime_pending,
            latency_fill: self.latency_fill,
            live_insert_latency: self.live_insert_latency,
            effect_moves: self.effect_moves.clone(),
            effect_additions: self.effect_additions.clone(),
            buffering: self.buffering,
        })
    }
    pub fn new(plan: RenderPlan) -> Self {
        Self::try_new(plan).expect("renderer preparation failed")
    }
    pub fn try_new(plan: RenderPlan) -> daw_plugin_host::Result<Self> {
        Self::try_new_inner(plan, None)
    }

    /// Prepare the insertion off audio. The new effect starts at the live cursor.
    pub fn try_new_for_builtin_insert(
        plan: RenderPlan,
        effect: Id,
    ) -> daw_plugin_host::Result<Self> {
        Self::try_new_inner(plan, Some(InsertEffect::Builtin(effect)))
    }

    /// Hosted latency is measured by the broker before the delay lines are prepared.
    pub fn try_new_for_hosted_insert(plan: RenderPlan, unit: Id) -> daw_plugin_host::Result<Self> {
        Self::try_new_inner(plan, Some(InsertEffect::Hosted(unit)))
    }

    pub fn try_new_for_effect_additions(plan: RenderPlan) -> daw_plugin_host::Result<Self> {
        Self::try_new_inner(plan, Some(InsertEffect::Group))
    }

    fn try_new_inner(
        plan: RenderPlan,
        insert: Option<InsertEffect>,
    ) -> daw_plugin_host::Result<Self> {
        let mut plan = plan.prepare_beats();
        let mut native = hosted_node::HostedNode::prepare_instances(&mut plan)?;
        let clock = Arc::new(
            plan.project
                .musical_clock()
                .expect("validated render timing"),
        );
        let end_frame = plan.project.end().max(
            plan.beat_tracks
                .values()
                .map(|b| b.logical_end_frame)
                .max()
                .unwrap_or(0),
        );
        let track_index = plan
            .project
            .tracks
            .iter()
            .enumerate()
            .map(|(i, t)| (t.id, i))
            .collect();
        let effect_tracks = plan
            .project
            .tracks
            .iter()
            .enumerate()
            .flat_map(|(i, t)| {
                t.effects
                    .iter()
                    .chain(t.instrument.iter().flat_map(|i| {
                        i.layers
                            .iter()
                            .flat_map(|l| &l.effects)
                            .chain(&i.main.effects)
                    }))
                    .map(move |e| (e.id, Some(i)))
            })
            .chain(plan.project.master.effects.iter().map(|e| (e.id, None)))
            .collect();
        let audio_tracks: Vec<_> = plan
            .project
            .tracks
            .iter()
            .map(|t| schedule::AudioTrack::new(&plan, t))
            .collect();
        let audible = plan.project.track_mix_audible();
        let gains = plan
            .project
            .tracks
            .iter()
            .enumerate()
            .map(|(index, t)| {
                let gate = if audible[index] {
                    linear_gain(t.gain_db)
                } else {
                    0.0
                };
                let [mono, stereo] = track_processing::track_pan_coefficients(t);
                let target = [
                    mono[0] * gate,
                    mono[1] * gate,
                    stereo[0] * gate,
                    stereo[1] * gate,
                ];
                TrackGains {
                    id: t.id,
                    value: target,
                    target,
                    remaining: 0,
                    peak: [0.0; 2],
                }
            })
            .collect();
        let mut effects: Vec<_> = plan
            .project
            .tracks
            .iter()
            .map(|track| {
                effects::EffectChain::new(
                    track,
                    plan.project.sample_rate_hz,
                    plan.project.buffer_size_frames,
                )
            })
            .collect();
        let mut master_effects = effects::EffectChain::chain(
            None,
            &plan.project.master.effects,
            plan.project.sample_rate_hz,
            plan.project.buffer_size_frames,
        );
        for chain in &mut effects {
            chain.clock = Some(clock.clone());
        }
        master_effects.clock = Some(clock.clone());
        let master = linear_gain(plan.project.master.gain_db);
        let playhead = plan.project.transport.playhead_frame;
        let mut midi: Vec<_> = plan
            .project
            .tracks
            .iter()
            .map(|track| {
                midi::MidiTrackRuntime::with_beat_audio(
                    &plan.project,
                    track,
                    &plan.audio,
                    &plan.sampler_audio,
                    plan.beat_tracks.get(&track.id),
                )
            })
            .collect();
        if midi
            .iter()
            .flatten()
            .any(|runtime| runtime.release_capacity_exceeded())
        {
            return Err(daw_plugin_host::Error::Invalid(
                "MIDI clip releases exceed the prepared voice budget".into(),
            ));
        }
        // Prepare source identity off the callback. Mixer/source control changes need only
        // parameter ramps; restarting the output transition would modulate a held sample.
        use std::hash::{Hash, Hasher};
        let source_fingerprint = source_fingerprint(&plan, &midi, &audio_tracks);
        let mut rendered_hash = std::collections::hash_map::DefaultHasher::new();
        for asset in &plan.project.assets {
            if let Some(source) = &asset.rendered_audio {
                asset.id.hash(&mut rendered_hash);
                source.version.hash(&mut rendered_hash);
                source.pre_send_asset.hash(&mut rendered_hash);
                for feed in &source.return_feeds {
                    feed.return_id.hash(&mut rendered_hash);
                    feed.asset.hash(&mut rendered_hash);
                }
                for feed in &source.feeds {
                    feed.provider.hash(&mut rendered_hash);
                    feed.raw_asset.hash(&mut rendered_hash);
                    feed.post_asset.hash(&mut rendered_hash);
                }
            }
        }
        let rendered_fingerprint = rendered_hash.finish();
        let effect_fingerprint = effect_updates::fingerprint(&plan);
        let alignment = latency::Alignment::new(&plan.project);
        let buses = buses::Buses::new(&plan, &alignment);
        let sidechains = audio_sidechain::Sidechains::new(&plan, &alignment);
        for (index, runtime) in midi.iter_mut().enumerate() {
            if let Some(runtime) = runtime {
                runtime.configure_sidechains(&sidechains.values[index]);
                for bus in &mut runtime.layer_effects {
                    bus.chain.clock = Some(clock.clone());
                }
            }
        }
        let sidechain_post = vec![[0.0; 4]; plan.project.tracks.len()];
        let mut renderer = Self {
            hosted: None,
            clock,
            sidechains,
            sidechain_post,
            buses,
            alignment,
            end_frame,
            recording: false,
            live_clock: 0,
            monitor_only: false,
            audio_tracks,
            track_index,
            effect_tracks,
            midi,
            effects,
            master_effects,
            capture_controls: None,
            plan,
            playhead,
            playing: false,
            paused: false,
            playback_start: None,
            ramp: 0.0,
            gains,
            master,
            master_target: master,
            master_remaining: 0,
            transition: 0,
            transition_from: [0.0; 2],
            previous: [0.0; 2],
            latent_held_mix: [0.0; 2],
            source_fingerprint,
            rendered_fingerprint,
            effect_fingerprint,
            prime_offset: 0,
            prime_pending: false,
            latency_fill: 0,
            live_insert_latency: 0,
            effect_moves: None,
            effect_additions: None,
            buffering: false,
        };
        if !renderer.plan.project.hosted_units().is_empty() {
            renderer.hosted = Some(hosted_graph::HostedGraph::prepare(
                &mut renderer,
                &mut native,
            )?);
        }
        if let Some(insert @ (InsertEffect::Builtin(_) | InsertEffect::Hosted(_))) = insert {
            let effect = renderer
                .plan
                .project
                .all_effects()
                .find(|effect| match insert {
                    InsertEffect::Builtin(id) => effect.id == id,
                    InsertEffect::Hosted(id) => matches!(&effect.unit,
                        daw_core::EffectSettings::Hosted(settings) if settings.id == id),
                    InsertEffect::Group => false,
                });
            let (id, delay) = effect.map_or((Id::nil(), 0), |effect| {
                (
                    effect.id,
                    latency::chain_frames(
                        std::slice::from_ref(effect),
                        renderer.plan.project.sample_rate_hz,
                    ),
                )
            });
            renderer.live_insert_latency = delay;
            if delay > 0
                && let Some(&Some(track)) = renderer.effect_tracks.get(&id)
            {
                if let Some(runtime) = &mut renderer.midi[track] {
                    runtime.prepare_effect_insert(id, delay as usize);
                }
                let mut owner = Some(track);
                while let Some(index) = owner {
                    renderer.alignment.tracks[index].prepare_splice(delay as usize);
                    owner = renderer.plan.project.tracks[index]
                        .group_id
                        .and_then(|id| renderer.track_index.get(&id).copied());
                }
            }
        } else if insert.is_none() {
            renderer.prime_latency(false, false);
        }
        Ok(renderer)
    }
    /// Read the last processed parameters without advancing DSP or allocating.
    /// Auto-filter returns cutoff L/R Hz, Q, level dB, wet fraction.
    /// Drive returns Volume dB, Gain, Tone, Color strength, Color frequency Hz. Amplitude returns
    /// the highest voice gain in dB in slot 0. Sampler keeps position in slot 0 and
    /// lowest/highest active gain dB in slots 1/2; unavailable readings are NaN.
    pub fn modulation_values(&self, target: ModulationTarget) -> Option<[f32; 5]> {
        self.modulation_snapshot(target)
            .map(|v| std::array::from_fn(|i| v[i]))
    }
    /// Full readings. EQ/Compressor use their parameter-list order; unused slots contain NaN.
    /// Oscillator adds Cents extrema in 4/5 and Width in 6/7; OscillatorLevel adds Cents in 4/5.
    /// Granulizer uses slot 0 for scan, 1/2 for gain extrema, 3..11 for parameters,
    /// and 11..27 for up to sixteen grain positions from one active voice.
    pub fn modulation_snapshot(&self, target: ModulationTarget) -> Option<ModulationSnapshot> {
        match target {
            ModulationTarget::Hosted { unit, parameter } => {
                self.hosted.as_ref()?.snapshot(unit, parameter)
            }
            ModulationTarget::Sidechain { route, source } => self
                .sidechains
                .readings(route, source)
                .map(parameter_snapshot),
            ModulationTarget::Envelope { track, layer, unit } => {
                let index = *self.track_index.get(&track)?;
                self.midi[index]
                    .as_ref()?
                    .envelope_snapshot(daw_core::ModulationSourceId { layer, unit }, false)
            }

            ModulationTarget::Noise { track, layer } => {
                let index = *self.track_index.get(&track)?;
                self.midi[index]
                    .as_ref()?
                    .noise_snapshot(layer)
                    .map(parameter_snapshot)
            }
            ModulationTarget::Sampler { track, layer } => {
                let index = *self.track_index.get(&track)?;
                let midi = self.midi[index].as_ref()?;
                if !self.plan.project.tracks[index]
                    .instrument
                    .as_ref()?
                    .layers
                    .iter()
                    .any(|l| l.id == layer && l.sampler.is_some())
                {
                    return None;
                }
                if let Some(values) = midi.granular_snapshot(layer) {
                    return Some(values);
                }
                let gain = midi.sampler_gain(layer);
                Some(parameter_snapshot([
                    midi.sampler_position(layer),
                    gain[0],
                    gain[1],
                ]))
            }
            ModulationTarget::EffectBand { effect, band } => {
                match self.effect_tracks.get(&effect)? {
                    Some(index) => self.effects[*index]
                        .band_modulation_values(effect, band)
                        .or_else(|| {
                            self.midi[*index]
                                .as_ref()?
                                .effect_band_snapshot(effect, band)
                        }),
                    None => self.master_effects.band_modulation_values(effect, band),
                }
            }
            ModulationTarget::Effect(id) => match self.effect_tracks.get(&id)? {
                Some(index) => self.effects[*index]
                    .modulation_values(id)
                    .or_else(|| self.midi[*index].as_ref()?.effect_snapshot(id)),
                None => self.master_effects.modulation_values(id),
            },
            ModulationTarget::Macro { track, layer, unit } => {
                let index = *self.track_index.get(&track)?;
                let value = self.midi[index]
                    .as_ref()?
                    .provider_values(daw_core::ModulationSourceId { layer, unit })?[0];
                Some(parameter_snapshot([value]))
            }
            ModulationTarget::Lfo { track, layer, unit } => {
                let index = *self.track_index.get(&track)?;
                let [depth, hz] = self.midi[index]
                    .as_ref()?
                    .provider_values(daw_core::ModulationSourceId { layer, unit })?;
                Some(parameter_snapshot([depth, hz]))
            }
            ModulationTarget::OscillatorLevel { track, layer } => {
                let index = *self.track_index.get(&track)?;
                if !self.plan.project.tracks[index]
                    .instrument
                    .as_ref()?
                    .layers
                    .iter()
                    .any(|l| l.id == layer && !l.oscillators.is_empty())
                {
                    return None;
                }
                Some(parameter_snapshot(
                    self.midi[index].as_ref()?.oscillator_level_values(layer),
                ))
            }
            ModulationTarget::Oscillator {
                track,
                layer,
                oscillator,
            } => {
                let index = *self.track_index.get(&track)?;
                if !self.plan.project.tracks[index]
                    .instrument
                    .as_ref()?
                    .layers
                    .iter()
                    .any(|l| l.id == layer && l.oscillators.iter().any(|s| s.id == oscillator))
                {
                    return None;
                }
                Some(parameter_snapshot(
                    self.midi[index]
                        .as_ref()?
                        .oscillator_values(layer, oscillator),
                ))
            }
            ModulationTarget::Amplitude { track, layer } => {
                let index = *self.track_index.get(&track)?;
                if !self.plan.project.tracks[index]
                    .instrument
                    .as_ref()?
                    .layers
                    .iter()
                    .any(|l| l.id == layer && l.amplitude.present)
                {
                    return None;
                }
                let gain = self.midi[index].as_ref()?.amplitude_gain(layer);
                Some(parameter_snapshot([gain, 0.0, 0.0, 0.0, 0.0]))
            }
            ModulationTarget::AmplitudeEnvelope { track, layer } => {
                self.amplitude_envelope_snapshot(track, layer, false)
            }
        }
    }
    fn amplitude_envelope_snapshot(
        &self,
        track: Id,
        layer: Id,
        live_only: bool,
    ) -> Option<ModulationSnapshot> {
        let index = *self.track_index.get(&track)?;
        self.plan.project.tracks[index]
            .instrument
            .as_ref()?
            .layers
            .iter()
            .find(|l| {
                l.id == layer
                    && l.amplitude.present
                    && l.amplitude.enabled
                    && l.amplitude.contour.is_some()
            })?;
        self.midi[index]
            .as_ref()?
            .amplitude_envelope_snapshot(layer, live_only)
    }
    /// Monitor readings from live MIDI only, excluding paused arrangement state.
    pub fn live_envelope_snapshot(&self, target: ModulationTarget) -> Option<ModulationSnapshot> {
        if let ModulationTarget::AmplitudeEnvelope { track, layer } = target {
            return self.amplitude_envelope_snapshot(track, layer, true);
        }
        let ModulationTarget::Envelope { track, layer, unit } = target else {
            return None;
        };
        self.midi[*self.track_index.get(&track)?]
            .as_ref()?
            .envelope_snapshot(daw_core::ModulationSourceId { layer, unit }, true)
    }
    /// Attach prepared meter handles before publishing a renderer to the callback.
    pub fn set_source_output_peak_meter(
        &mut self,
        target: SourceOutputTarget,
        meter: std::sync::Arc<daw_unit_core::BandMeter<3>>,
    ) {
        if let Some(runtime) = self
            .track_index
            .get(&target.track)
            .and_then(|&i| self.midi[i].as_mut())
        {
            runtime.set_source_output_meter(target, meter);
        }
    }
    /// Attach prepared effect meter handles before callback publication.
    pub fn set_effect_meter(
        &mut self,
        id: Id,
        meter: std::sync::Arc<std::sync::atomic::AtomicU32>,
    ) {
        self.set_effect_peak_meter(
            id,
            std::sync::Arc::new(daw_unit_core::PeakMeter::new(meter)),
        );
    }
    /// Attach current and held readings using the same effect and layer traversal.
    pub fn set_effect_peak_meter(
        &mut self,
        id: Id,
        meter: std::sync::Arc<daw_unit_core::PeakMeter>,
    ) {
        self.master_effects.set_meter(id, &meter);
        for midi in self.midi.iter_mut().flatten() {
            midi.set_effect_meter(id, &meter);
        }
        for effects in &mut self.effects {
            effects.set_meter(id, &meter);
        }
    }
    /// Attach the prepared analysis handle outside the audio callback.
    pub fn set_loudness_meter(
        &mut self,
        id: Id,
        meter: std::sync::Arc<daw_unit_core::LoudnessMeter>,
    ) {
        self.master_effects.set_loudness_meter(id, &meter);
        for midi in self.midi.iter_mut().flatten() {
            midi.set_loudness_meter(id, &meter);
        }
        for chain in &mut self.effects {
            chain.set_loudness_meter(id, &meter);
        }
    }
    /// Bind output monitoring independently of reduction and signed band meters.
    pub fn set_effect_spectrum_meter(
        &mut self,
        id: Id,
        meter: std::sync::Arc<daw_unit_core::SpectrumMeter>,
    ) {
        self.master_effects.set_spectrum_meter(id, &meter);
        for midi in self.midi.iter_mut().flatten() {
            midi.set_effect_spectrum_meter(id, &meter);
        }
        for chain in &mut self.effects {
            chain.set_spectrum_meter(id, &meter);
        }
    }
    pub fn set_effect_output_peak_meter(
        &mut self,
        id: Id,
        meter: std::sync::Arc<daw_unit_core::BandMeter<3>>,
    ) {
        if let Some(graph) = &mut self.hosted {
            graph.attach_effect_meter(id, meter.clone());
        }

        self.master_effects.set_output_meter(id, &meter);
        for midi in self.midi.iter_mut().flatten() {
            midi.set_effect_output_meter(id, &meter);
        }
        for chain in &mut self.effects {
            chain.set_output_meter(id, &meter);
        }
    }
    /// Bind live-only band audition independently of saved project state.
    pub fn bind_exciter_solo(
        &mut self,
        effect: Id,
        band: Id,
        solo: std::sync::Arc<std::sync::atomic::AtomicBool>,
    ) {
        self.master_effects.bind_exciter_solo(effect, band, &solo);
        for midi in self.midi.iter_mut().flatten() {
            midi.bind_exciter_solo(effect, band, &solo);
        }
        for chain in &mut self.effects {
            chain.bind_exciter_solo(effect, band, &solo);
        }
    }
    pub fn set_ott_meter(
        &mut self,
        id: Id,
        meter: std::sync::Arc<[std::sync::atomic::AtomicU32; 3]>,
    ) {
        self.set_band_meter(id, meter);
    }
    /// Attach prepared EQ level or OTT gain-change handles by stable effect identity.
    pub fn set_band_meter(
        &mut self,
        id: Id,
        meter: std::sync::Arc<[std::sync::atomic::AtomicU32; 3]>,
    ) {
        self.set_band_peak_meter(
            id,
            std::sync::Arc::new(daw_unit_core::BandMeter::new(meter)),
        );
    }
    /// Bind a fixed band group or an individual stable EQ band on the control thread.
    pub fn set_target_band_peak_meter(
        &mut self,
        target: ModulationTarget,
        meter: std::sync::Arc<daw_unit_core::BandMeter<3>>,
    ) {
        match target {
            ModulationTarget::Effect(id) => self.set_band_peak_meter(id, meter),
            ModulationTarget::EffectBand { effect, band } => {
                self.master_effects
                    .set_band_level_meter(effect, band, &meter);
                for midi in self.midi.iter_mut().flatten() {
                    midi.set_individual_band_meter(effect, band, &meter);
                }
                for chain in &mut self.effects {
                    chain.set_band_level_meter(effect, band, &meter);
                }
            }
            _ => {}
        }
    }
    /// Attach signed band readings and reduction/boost holds through the shared traversal.
    pub fn set_band_peak_meter(
        &mut self,
        id: Id,
        meter: std::sync::Arc<daw_unit_core::BandMeter<3>>,
    ) {
        self.master_effects.set_band_meter(id, &meter);
        for midi in self.midi.iter_mut().flatten() {
            midi.set_effect_band_meter(id, &meter);
        }
        for effects in &mut self.effects {
            effects.set_band_meter(id, &meter);
        }
    }
    fn source_layout_compatible(&self, old: &Self) -> bool {
        self.source_fingerprint == old.source_fingerprint
            && self.midi.iter().zip(&old.midi).all(|(next, previous)| {
                next.as_ref()
                    .zip(previous.as_ref())
                    .is_none_or(|(next, previous)| next.amplitude_layout_compatible(previous))
            })
    }

    fn can_reuse_midi(
        &self,
        old: &Self,
        next: &midi::MidiTrackRuntime,
        previous: &midi::MidiTrackRuntime,
    ) -> bool {
        next.compatible(previous)
            || (self.hosted.is_none()
                && old.hosted.is_none()
                && next.compatible_procedural_edit(previous))
    }

    /// The native host checks this before callback inheritance. Incompatible latency
    /// needs worker pre-roll; direct/offline users retain synchronous inheritance.
    pub fn can_inherit_without_preroll(&self, old: &Self) -> bool {
        let new_loop = &self.plan.project.transport.r#loop;
        let old_loop = &old.plan.project.transport.r#loop;
        // A new/removed baked source changes ownership of source DSP history.
        // Compare cached worker tags; do not inspect source metadata on the callback.
        self.hosted.as_ref().zip(old.hosted.as_ref()).map_or(
            self.hosted.is_none() && old.hosted.is_none(),
            |(next, previous)| next.compatible(previous) && self.source_layout_compatible(old),
        ) && self.rendered_fingerprint == old.rendered_fingerprint
            && self.alignment.compatible(&old.alignment)
            && self.sidechains.compatible(&old.sidechains)
            && self.midi.iter().enumerate().all(|(index, runtime)| {
                runtime.as_ref().is_none_or(|next| {
                    old.track_index
                        .get(&self.plan.project.tracks[index].id)
                        .and_then(|&i| old.midi[i].as_ref())
                        .is_none_or(|previous| {
                            next.effect_latency_compatible(previous)
                                && (!next.needs_envelope_history()
                                    || self.can_reuse_midi(old, next, previous))
                        })
                })
            })
            && (self.alignment.total == 0
                || (new_loop.enabled == old_loop.enabled
                    && new_loop.start_frame == old_loop.start_frame
                    && new_loop.end_frame == old_loop.end_frame))
    }
    pub fn transport_state(&self) -> TransportState {
        TransportState {
            frame: self.playhead,
            playing: self.playing,
            paused: self.paused,
            playback_start: self.playback_start,
        }
    }
    /// Shared preparation admission for cache workers and direct reconstruction.
    /// A bus chain must retain the history of its complete child mix.
    fn needs_processing_history(&self) -> bool {
        if self.hosted.is_some()
            || self.sidechains.active()
            || self
                .plan
                .project
                .assets
                .iter()
                .any(|a| a.rendered_audio.is_some())
        {
            return true;
        }
        self.plan.project.all_effects().any(|e| {
            matches!(
                e.unit,
                daw_core::EffectSettings::PlateReverb(_)
                    | daw_core::EffectSettings::AmbientReverb(_)
                    | daw_core::EffectSettings::ShimmerReverb(_)
                    | daw_core::EffectSettings::Chorus(_)
                    | daw_core::EffectSettings::HarmonicLift(_)
            )
        }) || self
            .midi
            .iter()
            .flatten()
            .any(|m| m.needs_envelope_history())
            || (self
                .plan
                .project
                .tracks
                .iter()
                .any(|t| send_routing::is_bus(t.kind))
                && self.plan.project.all_effects().next().is_some())
    }
    /// Control/worker thread only: reconstruct sources and alignment at the requested clock.
    pub fn prepare_transport(&mut self, state: TransportState) {
        self.prepare_transport_cancellable(state, || false);
    }
    /// Worker-only playback jump. Start fresh processing at the destination
    /// and feed only the samples required by latency compensation.
    pub fn prepare_fast_seek(&mut self, state: TransportState) -> Result<(), String> {
        self.prepare_live_position(state, Some(midi::DestinationNoteStart::NextOnset))
    }

    /// Worker-only start from rest. Reconstruct held MIDI notes with fresh effects.
    pub fn prepare_fast_play(&mut self, state: TransportState) -> Result<(), String> {
        self.prepare_live_position(state, Some(midi::DestinationNoteStart::HeldNotes))
    }

    /// Reconstruct scheduled notes at the new loop position without replaying effect history.
    pub fn prepare_loop_edit(&mut self, state: TransportState) -> Result<(), String> {
        self.prepare_live_position(state, None)
    }

    fn prepare_live_position(
        &mut self,
        state: TransportState,
        note_start: Option<midi::DestinationNoteStart>,
    ) -> Result<(), String> {
        debug_assert!(state.playing);
        self.playing = true;
        self.paused = false;
        self.playback_start = state.playback_start;
        let region = self.loop_region(true);
        self.playhead = region
            .filter(|(start, end)| state.frame < *start || state.frame >= *end)
            .map_or(state.frame, |(start, _)| start);
        self.reset_processing();
        if let Some(note_start) = note_start {
            for (index, runtime) in self.midi.iter_mut().enumerate() {
                let Some(runtime) = runtime else { continue };
                let mut lead = if self.hosted.is_some() || self.sidechains.active() {
                    self.alignment.input_frames[index]
                } else {
                    0
                };
                if region.is_none() {
                    lead = lead.min(self.playhead);
                }
                let track_id = self.plan.project.tracks[index].id;
                let note_start = if self.plan.beat_tracks.contains_key(&track_id) {
                    midi::DestinationNoteStart::NextOnset
                } else {
                    note_start
                };
                runtime.prepare_destination_start(lead, note_start);
            }
        }
        if self.hosted.is_some() {
            self.prime_fast_hosted_seek();
        } else {
            self.prime_latency(true, false);
        }
        if let Some(unit) = self.hosted_fault() {
            return Err(format!("Plugin seek preparation failed in unit {unit}"));
        }
        self.source_error().map_or(Ok(()), Err)
    }
    pub fn try_prepare_transport_cancellable(
        &mut self,
        state: TransportState,
        mut cancelled: impl FnMut() -> bool,
    ) -> daw_plugin_host::Result<bool> {
        if self.hosted.is_none() {
            return Ok(self.prepare_transport_cancellable(state, cancelled));
        }
        let mut next = Self::try_new(self.plan.clone())?;
        if !next.prepare_hosted_transport(state, &mut cancelled) {
            return Ok(false);
        }
        if let Some(unit) = next.hosted_fault() {
            return Err(daw_plugin_host::Error::Invalid(format!(
                "Plugin history preparation failed in unit {unit}"
            )));
        }
        *self = next;
        Ok(true)
    }
    /// Worker-only history replay. Cancellation is checked once per prepared block.
    pub fn prepare_transport_cancellable(
        &mut self,
        state: TransportState,
        mut cancelled: impl FnMut() -> bool,
    ) -> bool {
        if self.hosted.is_some() {
            return self
                .try_prepare_transport_cancellable(state, cancelled)
                .unwrap_or(false);
        }
        self.playhead = state.frame;
        self.playing = state.playing;
        self.paused = state.paused;
        self.playback_start = state.playback_start;
        self.reset_processing();
        let history = self.needs_processing_history();
        if history {
            let block = u64::from(self.plan.project.buffer_size_frames.max(1));
            self.suspend_analysis(true);
            for frame in 0..state.frame {
                if frame % block == 0 && cancelled() {
                    self.suspend_analysis(false);
                    return false;
                }
                self.offline_frame(frame, self.playing || self.paused, false);
            }
            self.suspend_analysis(false);
        }
        if cancelled() {
            return false;
        }
        self.prime_latency(self.playing || self.paused, false);
        true
    }
    /// Worker-only: discard reconstructed arrangement tails before stopped live monitoring.
    /// Playback must reconstruct transport history again before this renderer resumes.
    pub fn prepare_stopped_monitoring(&mut self) {
        debug_assert!(!self.playing);
        self.reset_processing();
        self.previous = [0.0; 2];
        self.latent_held_mix = [0.0; 2];
        self.transition_from = [0.0; 2];
        self.transition = 0;
    }
    /// Bounded activation of a worker-prepared transport, retaining the output fade.
    pub fn activate_transport(&mut self, old: &Self) {
        self.recording = old.recording;
        self.live_clock = old.live_clock;
        if self.recording {
            self.playing = old.playing;
            self.playhead = old.playhead;
        }
        self.ramp = old.ramp;
        self.previous = old.previous;
        self.transition_from = old.previous;
        self.transition = (self.plan.project.sample_rate_hz / 200).max(1);
    }
    /// Preserve continuous analysis across prepared seeks without taking audio history.
    pub fn inherit_analysis(&mut self, old: &mut Self) {
        if self.plan.project.sample_rate_hz != old.plan.project.sample_rate_hz {
            return;
        }
        self.master_effects
            .inherit_analysis(&mut old.master_effects);
        for (index, track) in self.plan.project.tracks.iter().enumerate() {
            if let Some(&previous) = old.track_index.get(&track.id) {
                self.effects[index].inherit_analysis(&mut old.effects[previous]);
                if let (Some(next), Some(previous)) =
                    (&mut self.midi[index], &mut old.midi[previous])
                {
                    next.inherit_analysis(previous);
                }
            }
        }
    }
    /// Resume an already prepared paused transport without resetting its history.
    pub fn resume(&mut self) {
        if !self.playing {
            self.clear_sidechain_peaks();
        }
        self.playing = true;
        self.paused = false;
    }
    pub fn inherit(&mut self, old: &mut Self) {
        let handoff = if self.can_inherit_without_preroll(old) {
            StateHandoff::Preserve
        } else {
            StateHandoff::Reprime
        };
        self.inherit_current(old, handoff);
    }

    /// Use only for a worker-verified single hosted effect insertion based on
    /// this exact active publication. Keep the evaluated cursor and all existing DSP.
    pub fn try_insert_hosted_effect(&mut self, old: &mut Self, inserted: Id) -> bool {
        if !self.can_edit_effect_live(old, StateHandoff::InsertHosted)
            || old.hosted.as_ref().is_some_and(|graph| !graph.primed)
            || self.midi.iter().enumerate().any(|(index, runtime)| {
                runtime.is_some()
                    && self.alignment.input_frames[index] != old.alignment.input_frames[index]
            })
            || !self
                .hosted
                .as_ref()
                .is_some_and(|graph| graph.can_insert(inserted, old.hosted.as_ref()))
        {
            return false;
        }
        self.inherit_current(old, StateHandoff::InsertHosted);
        self.latency_fill = self.alignment.total - old.alignment.total;
        if let Some((start, end)) = self.loop_region(true)
            && !(start..end).contains(&self.playhead)
        {
            // The scalar renderer can publish the exclusive loop endpoint.
            // Enter the block renderer at the normalized position with its inherited DSP.
            self.playhead = start;
        }
        true
    }

    /// Transfer active DSP for a worker-verified single built-in effect insertion.
    pub fn try_insert_builtin_effect(&mut self, old: &mut Self) -> bool {
        if self.hosted.is_some()
            || old.hosted.is_some()
            || !self.can_edit_effect_live(old, StateHandoff::InsertBuiltin)
        {
            return false;
        }
        self.inherit_current(old, StateHandoff::InsertBuiltin);
        self.latency_fill = self.alignment.total - old.alignment.total;
        true
    }

    /// Live removals use the next unevaluated sample at a native block boundary.
    pub fn pending_hosted_frames(&self) -> usize {
        self.hosted
            .as_ref()
            .map_or(0, |graph| graph.count - graph.consumed)
    }

    pub fn try_remove_effect_live(&mut self, old: &mut Self, native_unit: Option<Id>) -> bool {
        if !self.can_edit_effect_live(old, StateHandoff::Remove)
            || old.pending_hosted_frames() != 0
            || match &old.hosted {
                Some(graph) => {
                    !graph.primed
                        || !graph.can_remove(native_unit, self.hosted.as_ref())
                        || self.midi.iter().enumerate().any(|(index, runtime)| {
                            runtime.is_some()
                                && self.alignment.input_frames[index]
                                    != old.alignment.input_frames[index]
                        })
                }
                None => native_unit.is_some() || self.hosted.is_some(),
            }
        {
            return false;
        }
        self.inherit_current(old, StateHandoff::Remove);
        if self.hosted.is_none() && old.hosted.is_some() {
            for runtime in self.midi.iter_mut().flatten() {
                runtime.collect_block_sources(false);
            }
        }
        self.advance_after_latency_drop(old.alignment.total);
        true
    }

    /// Worker-only storage for a pure effect reorder or transfer.
    pub fn prepare_live_effect_move(&mut self, previous: &RenderPlan) -> bool {
        let Some(moves) = effect_updates::prepare_moves(previous, &self.plan) else {
            return false;
        };
        self.prepare_live_delay_changes(previous);
        self.effect_moves = Some(moves);
        true
    }

    /// Reserve compensation for pure additions without processing earlier audio.
    pub fn prepare_live_effect_additions(&mut self, previous: &RenderPlan) -> bool {
        let mut previous = previous.clone();
        let measured: HashMap<_, _> = self
            .plan
            .project
            .hosted_units()
            .into_iter()
            .map(|(_, settings)| (settings.id, settings))
            .collect();
        let retained: Vec<_> = previous
            .project
            .hosted_units()
            .into_iter()
            .filter_map(|(_, settings)| measured.get(&settings.id).copied())
            .collect();
        // Saved metadata can predate the current rate or plug-in build. Use
        // the broker measurements, then check them against the actual leases
        // and delay storage before transferring anything on the callback.
        for settings in retained {
            if previous
                .project
                .set_prepared_hosted_metadata(
                    settings.id,
                    settings.metadata_rate,
                    settings.latency_frames,
                    settings.tail_frames,
                    settings.output_channels,
                )
                .is_err()
            {
                return false;
            }
        }
        let Some(added) = effect_updates::prepare_additions(&previous, &self.plan) else {
            return false;
        };
        self.prepare_live_delay_changes(&previous);
        self.effect_additions = Some(added);
        true
    }

    fn prepare_live_delay_changes(&mut self, previous: &RenderPlan) {
        self.alignment
            .prepare_move(&latency::Alignment::new(&previous.project));
        for (runtime, track) in self.midi.iter_mut().zip(&previous.project.tracks) {
            if let Some((runtime, instrument)) = runtime.as_mut().zip(track.instrument.as_ref()) {
                runtime.prepare_move_delays(instrument);
            }
        }
    }

    pub fn try_insert_effect_group(&mut self, old: &mut Self) -> bool {
        let Some(added) = &self.effect_additions else {
            return false;
        };
        if self.alignment.total < old.alignment.total
            || !self.can_edit_effect_live(old, StateHandoff::InsertGroup)
            || match (&old.hosted, &self.hosted) {
                (previous, Some(next)) => {
                    previous.as_ref().is_some_and(|graph| !graph.primed)
                        || !next.can_insert_group(added, previous.as_ref())
                        || self.midi.iter().enumerate().any(|(index, runtime)| {
                            runtime.is_some()
                                && self.alignment.input_frames[index]
                                    != old.alignment.input_frames[index]
                        })
                }
                (None, None) => !added.is_empty(),
                _ => true,
            }
        {
            return false;
        }
        self.inherit_current(old, StateHandoff::InsertGroup);
        self.latency_fill = self.alignment.total - old.alignment.total;
        if self.hosted.is_some()
            && let Some((start, end)) = self.loop_region(true)
            && !(start..end).contains(&self.playhead)
        {
            self.playhead = start;
        }
        true
    }

    pub fn try_move_effects_live(&mut self, old: &mut Self) -> bool {
        if self.effect_moves.is_none()
            || old.pending_hosted_frames() != 0
            || !self.can_edit_effect_live(old, StateHandoff::Move)
            || match (&old.hosted, &self.hosted) {
                (Some(previous), Some(next)) => {
                    !previous.primed
                        || !previous.can_remove(None, Some(next))
                        || self.midi.iter().enumerate().any(|(index, runtime)| {
                            runtime.is_some()
                                && self.alignment.input_frames[index]
                                    != old.alignment.input_frames[index]
                        })
                }
                (None, None) => false,
                _ => true,
            }
        {
            return false;
        }
        self.inherit_effect_moves(old);
        self.inherit_current(old, StateHandoff::Move);
        if self.alignment.total > old.alignment.total {
            self.latency_fill = self.alignment.total - old.alignment.total;
        } else {
            self.advance_after_latency_drop(old.alignment.total);
        }
        true
    }

    fn advance_after_latency_drop(&mut self, previous_total: u64) {
        let drop = previous_total - self.alignment.total;
        let region = self.loop_region(true);
        if drop > 0 {
            // Reduce the audible lag while keeping the next source input frame.
            self.playhead = latency::advanced_frame(self.playhead, drop, region);
        }
        if self.hosted.is_none()
            && self.alignment.total == 0
            && !self.sidechains.active()
            && let Some((start, end)) = region
            && (self.playhead >= end
                || self
                    .alignment
                    .previous_feed
                    .is_some_and(|frame| frame > self.playhead))
        {
            self.playhead = latency::advanced_frame(self.playhead.max(start), 0, region);
            for runtime in self.midi.iter_mut().flatten() {
                runtime.wrap_loop();
            }
        }
    }

    fn can_edit_effect_live(&self, old: &Self, handoff: StateHandoff) -> bool {
        if !old.playing
            || old.prime_pending
            || old.latency_fill != 0
            || !self.source_layout_compatible(old)
            || !self.sidechains.compatible(&old.sidechains)
            || ((self.sidechains.active() || !self.alignment.captured_sends.is_empty())
                && self.alignment.input_frames != old.alignment.input_frames)
        {
            return false;
        }
        let Some(delay_cost) = (match handoff {
            StateHandoff::Remove => self.alignment.removal_copy_frames(&old.alignment),
            StateHandoff::Move | StateHandoff::InsertGroup => {
                self.alignment.move_copy_frames(&old.alignment)
            }
            _ => self
                .alignment
                .live_copy_frames(&old.alignment, self.live_insert_latency),
        }) else {
            return false;
        };
        let cost =
            self.midi
                .iter()
                .zip(&old.midi)
                .try_fold(delay_cost, |cost, (next, previous)| {
                    match (next, previous) {
                        (Some(next), Some(previous)) => {
                            let frames = match handoff {
                                StateHandoff::Remove => next.live_removal_copy_frames(previous),
                                StateHandoff::Move | StateHandoff::InsertGroup => {
                                    next.move_copy_frames(previous)
                                }
                                _ => next.live_insert_copy_frames(previous),
                            }?;
                            Some(cost + frames)
                        }
                        (None, None) => Some(cost),
                        _ => None,
                    }
                });
        cost.is_some_and(|frames| frames <= latency::MAX_LIVE_DELAY_COPY)
    }

    fn inherit_current(&mut self, old: &mut Self, handoff: StateHandoff) {
        let aligned = handoff != StateHandoff::Reprime;
        let hosted_insert = handoff == StateHandoff::InsertHosted
            || (handoff == StateHandoff::InsertGroup && self.hosted.is_some());
        let removal = handoff == StateHandoff::Remove;
        let moving = handoff == StateHandoff::Move;
        let resize_clocks = moving || handoff == StateHandoff::InsertGroup;
        let resize_delays = matches!(
            handoff,
            StateHandoff::InsertBuiltin
                | StateHandoff::InsertHosted
                | StateHandoff::InsertGroup
                | StateHandoff::Remove
                | StateHandoff::Move
        );
        let fade_frames = (self.plan.project.sample_rate_hz / 200).max(1);
        self.playhead = old.playhead;
        self.playing = old.playing;
        self.paused = old.paused;
        self.recording = old.recording;
        self.live_clock = old.live_clock;
        self.playback_start = old.playback_start;
        self.latency_fill = old.latency_fill;
        // Equivalent prepared sources retain read-ahead, loop pins and staged PCM.
        // The unused candidate moves into the renderer retired by the host.
        for (index, track) in self.plan.project.tracks.iter().enumerate() {
            if let Some(&previous) = old.track_index.get(&track.id)
                && self.audio_tracks[index].same_source(&old.audio_tracks[previous])
            {
                std::mem::swap(
                    &mut self.audio_tracks[index],
                    &mut old.audio_tracks[previous],
                );
            }
        }
        self.ramp = old.ramp;
        self.master = old.master;
        self.master_remaining = if resize_delays {
            old.master_remaining
        } else {
            fade_frames
        };
        self.previous = old.previous;
        self.latent_held_mix = old.latent_held_mix;
        if hosted_insert
            || (self.source_layout_compatible(old)
                && self.effect_fingerprint == old.effect_fingerprint)
        {
            self.transition_from = old.transition_from;
            self.transition = old.transition;
        } else {
            self.transition_from = old.previous;
            self.transition = fade_frames;
        }
        if aligned && !moving && self.plan.project.sample_rate_hz == old.plan.project.sample_rate_hz
        {
            for (index, track) in self.plan.project.tracks.iter().enumerate() {
                if let Some(&previous) = old.track_index.get(&track.id) {
                    if let Some(next) = &mut self.midi[index] {
                        next.inherit_track_effects(&mut old.effects[previous]);
                    }
                    if let Some(previous) = &mut old.midi[previous] {
                        previous
                            .inherit_into_track_effects(&mut self.effects[index], &track.effects);
                    }
                }
            }
        }
        let reuse_procedural = self.hosted.is_none() && old.hosted.is_none();
        for (index, runtime) in self.midi.iter_mut().enumerate() {
            let track = &self.plan.project.tracks[index];
            let Some(&previous) = old.track_index.get(&track.id) else {
                continue;
            };
            let Some((next, previous_runtime)) = runtime.as_mut().zip(old.midi[previous].as_mut())
            else {
                continue;
            };
            next.live_route(previous_runtime.live_enabled());
            if resize_delays
                || next.compatible(previous_runtime)
                || (reuse_procedural && next.compatible_procedural_edit(previous_runtime))
            {
                if resize_delays {
                    previous_runtime.inherit_live_edit_delays(next, removal, resize_clocks);
                }
                previous_runtime.retarget_controls(next, moving);
                if Self::midi_input_changed(
                    track,
                    &old.plan.project.tracks[previous],
                    previous_runtime.live_enabled(),
                ) {
                    previous_runtime.release_live();
                }
                std::mem::swap(runtime, &mut old.midi[previous]);
            }
        }
        if aligned && self.plan.project.sample_rate_hz == old.plan.project.sample_rate_hz {
            self.alignment
                .inherit(&mut old.alignment, removal, resize_clocks);
            self.buses.sends.inherit(&mut old.buses.sends);
            self.sidechains.inherit(&mut old.sidechains);
            self.master_effects
                .inherit_chain(&mut old.master_effects, &self.plan.project.master.effects);
            for (effects, track) in self.effects.iter_mut().zip(&self.plan.project.tracks) {
                if let Some(&index) = old.track_index.get(&track.id) {
                    effects.inherit_chain(&mut old.effects[index], &track.effects);
                }
            }
        }
        for g in &mut self.gains {
            if let Some(&index) = old.track_index.get(&g.id) {
                g.value = old.gains[index].value;
                g.remaining = if resize_delays && g.target == old.gains[index].target {
                    old.gains[index].remaining
                } else {
                    fade_frames
                };
            } else {
                g.value = [0.0; 4];
                g.remaining = fade_frames;
            }
        }
        if aligned && let Some(next) = self.hosted.as_mut() {
            if let Some(previous) = old.hosted.as_mut() {
                next.inherit(previous);
                if hosted_insert || removal || moving {
                    next.inherit_dry_delays(previous);
                    self.sidechains.inherit_block_clocks(&old.sidechains);
                }
            } else if hosted_insert {
                // The sample renderer already fed the latency lines. The first
                // block starts at the next input sample with the same voice cursor.
                next.primed = true;
                if !self.sidechains.active() {
                    self.sidechains.seed_block_clocks(
                        old.alignment.previous_feed,
                        &self.alignment.input_frames,
                        old.loop_region(true),
                    );
                }
                for runtime in self.midi.iter_mut().flatten() {
                    runtime.collect_block_sources(true);
                }
            }
        }
        if !aligned {
            self.reset_processing();
            self.prime_latency(self.playing || self.paused, true);
        }
    }
    /// Bind transient editor inputs after worker preparation, never during offline rendering.
    pub fn bind_live_midi_pitches(&mut self, inputs: &LiveMidiPitches) {
        if !inputs.matches_project(self.plan.project.project_id) {
            return;
        }
        for (track, runtime) in self.plan.project.tracks.iter().zip(&mut self.midi) {
            if let Some(runtime) = runtime {
                runtime.bind_live_pitches(track.id, inputs);
            }
        }
    }
    /// Start a held note on a fresh, isolated offline audition renderer.
    /// Preparation and UUID creation belong on the worker, never the callback.
    pub fn begin_note_audition(&mut self, track: daw_core::Id, pitch: u8) {
        self.reset_processing();
        if let Some(&index) = self.track_index.get(&track)
            && let Some(runtime) = &mut self.midi[index]
        {
            runtime.begin_note_audition(pitch);
        }
        self.prime_latency(false, false);
    }

    /// Send note-off through normal per-note and shared release stages.
    pub fn release_note_audition(&mut self) {
        for runtime in self.midi.iter_mut().flatten() {
            runtime.end_notes();
        }
    }

    /// Start the prepared beat trigger without resetting it at its clip boundary.
    /// Worker-only, like `begin_note_audition`.
    pub fn begin_beat_audition(&mut self, subtrack: Id) {
        self.reset_processing();
        if let Some(&index) = self.track_index.get(&subtrack)
            && let Some(runtime) = &mut self.midi[index]
        {
            runtime.begin_beat_audition();
        }
        self.prime_latency(false, false);
    }

    /// Worker-only. End the prepared chord or Beat trigger on the source feed
    /// clock, where the gate remains exact with parallel/hosted latency.
    pub fn begin_finite_audition(&mut self, track: Id, gate: u64) {
        self.reset_processing();
        if let Some(&index) = self.track_index.get(&track)
            && let Some(runtime) = &mut self.midi[index]
        {
            runtime.begin_finite_audition(gate);
        }
        self.prime_latency(false, false);
    }

    /// Includes silent attacks and normal per-note/shared release ownership.
    pub fn audition_active(&self) -> bool {
        self.midi
            .iter()
            .flatten()
            .any(|runtime| runtime.audition_active())
    }

    pub fn midi_clip_release_fault(&self) -> bool {
        self.midi
            .iter()
            .flatten()
            .any(midi::MidiTrackRuntime::clip_release_fault)
    }

    pub fn hosted_fault(&self) -> Option<Id> {
        self.hosted.as_ref().and_then(|g| g.fault())
    }
    /// Conservative tail from measured native metadata and portable units.
    pub fn offline_tail_frames(&self) -> u64 {
        self.offline_tail_frames_at(self.plan.project.end())
    }

    pub fn offline_tail_frames_at(&self, end: u64) -> u64 {
        let midi_tail = self
            .plan
            .project
            .tracks
            .iter()
            .zip(&self.midi)
            .filter(|(_, runtime)| runtime.as_ref().is_some_and(|r| r.carries_clip_releases()))
            .map(|(track, _)| {
                bounce::midi_clip_release_bound(track, end, self.plan.project.sample_rate_hz)
            })
            .max()
            .unwrap_or(0);
        self.plan
            .project
            .all_effects()
            .fold(midi_tail, |sum, e| {
                sum.saturating_add(e.unit.tail_frames(self.plan.project.sample_rate_hz))
            })
            .saturating_add(
                self.plan
                    .project
                    .hosted_units()
                    .into_iter()
                    .filter(|(_, s)| s.plugin.role == daw_unit_core::HostedRole::Instrument)
                    .map(|(_, s)| s.tail_frames)
                    .fold(0u64, u64::saturating_add),
            )
    }
    pub fn latency_frames(&self) -> u64 {
        self.alignment.total
    }
    fn loop_region(&self, live: bool) -> Option<(u64, u64)> {
        let region = &self.plan.project.transport.r#loop;
        (live && region.enabled && region.end_frame > region.start_frame)
            .then_some((region.start_frame, region.end_frame))
    }
    fn feed_frame(&mut self, frame: u64, live: bool) -> u64 {
        let region = self.loop_region(live);
        let frame = latency::wrapped_frame(frame, region);
        if live
            && !self.sidechains.active()
            && self.alignment.total > 0
            && self.alignment.previous_feed.is_some_and(|old| frame < old)
        {
            for runtime in self.midi.iter_mut().flatten() {
                runtime.wrap_loop();
            }
        }
        self.alignment.previous_feed = Some(frame);
        frame
    }
    fn reset_processing(&mut self) {
        if let Some(graph) = &mut self.hosted {
            graph.invalidate();
        }
        self.prime_offset = 0;
        self.prime_pending = true;
        self.latency_fill = 0;
        self.alignment.reset();
        self.buses.sends.reset();
        self.sidechains.reset();
        self.master_effects.reset();
        for effects in &mut self.effects {
            effects.reset();
        }
        for runtime in self.midi.iter_mut().flatten() {
            runtime.reset();
        }
    }
    fn suspend_analysis(&mut self, value: bool) {
        self.master_effects.suspend_analysis(value);
        for chain in &mut self.effects {
            chain.suspend_analysis(value);
        }
        for midi in self.midi.iter_mut().flatten() {
            midi.suspend_analysis(value);
        }
    }
    fn prime_latency(&mut self, live: bool, realtime: bool) {
        if self.hosted.is_some() {
            self.alignment.live = live;
            self.prime_pending = false;
            return;
        }
        self.alignment.live = live;
        if self.alignment.total == 0 {
            self.prime_pending = false;
            return;
        }
        let mut start = self.playhead;
        if let Some((first, end)) = self.loop_region(live)
            && (start < first || start >= end)
        {
            start = first;
        }
        self.prime_pending = true;
        self.suspend_analysis(true);
        for offset in self.prime_offset..self.alignment.total {
            let future = latency::advanced_frame(start, offset, self.loop_region(live));
            if realtime && !self.streaming_ready(future, self.loop_region(live)) {
                self.prime_offset = offset;
                self.suspend_analysis(false);
                return;
            }
            let frame = self.feed_frame(future, live);
            self.offline_frame(frame, live, realtime);
        }
        self.suspend_analysis(false);
        self.prime_pending = false;
        self.prime_offset = 0;
    }
    pub fn seek(&mut self, frame: u64) {
        self.try_seek(frame).expect("seek preparation failed");
    }
    /// Native seeks run on a worker with the main broker pumping. A fresh
    /// instance and history replay replace unsupported native DSP snapshots.
    pub fn try_seek(&mut self, frame: u64) -> daw_plugin_host::Result<()> {
        if self
            .hosted
            .as_ref()
            .is_some_and(|g| g.evaluated || frame > 0)
        {
            let mut next = Self::try_new(self.plan.clone())?;
            let state = TransportState {
                frame,
                playing: self.playing,
                paused: self.paused,
                playback_start: self.playback_start,
            };
            next.prepare_hosted_transport(state, &mut || false);
            *self = next;
            return Ok(());
        }
        if frame != 0
            && self
                .midi
                .iter()
                .flatten()
                .any(|r| r.carries_clip_releases())
        {
            self.prepare_transport(TransportState {
                frame,
                ..self.transport_state()
            });
            self.transition_from = self.previous;
            self.transition = (self.plan.project.sample_rate_hz / 200).max(1);
        } else {
            self.reset_seek(frame);
        }
        Ok(())
    }

    fn reset_seek(&mut self, frame: u64) {
        self.reset_processing();
        self.playhead = frame;
        self.prime_latency(self.playing || self.paused, true);
        self.clear_sidechain_peaks();
        self.transition_from = self.previous;
        self.transition = (self.plan.project.sample_rate_hz / 200).max(1);
    }
    /// Control-worker only; memory is included in renderer admission.
    pub fn prepare_live_midi(&mut self) {
        for (track, runtime) in self.plan.project.tracks.iter().zip(&mut self.midi) {
            if track.kind == daw_core::TrackKind::Midi
                && let Some(runtime) = runtime
            {
                runtime.prepare_live();
            }
        }
    }
    pub fn live_midi_route(&mut self, track: Id, enabled: bool) {
        if let Some(&index) = self.track_index.get(&track)
            && let Some(runtime) = &mut self.midi[index]
        {
            runtime.live_route(enabled);
        }
    }
    /// Bounded transfer into an exactly prepared transport. Scheduled DSP remains prepared.
    pub fn inherit_live_midi(&mut self, old: &mut Self) {
        for (index, track) in self.plan.project.tracks.iter().enumerate() {
            if let Some(&previous) = old.track_index.get(&track.id)
                && let Some((next, previous_runtime)) =
                    self.midi[index].as_mut().zip(old.midi[previous].as_mut())
            {
                next.inherit_live(previous_runtime);
                if Self::midi_input_changed(
                    track,
                    &old.plan.project.tracks[previous],
                    next.live_enabled(),
                ) {
                    next.release_live();
                }
            }
        }
    }
    /// A routing edit invalidates held attacks on this track. Scheduled notes
    /// and the live voices on other tracks keep their existing state.
    fn midi_input_changed(
        track: &daw_core::Track,
        previous: &daw_core::Track,
        targeted: bool,
    ) -> bool {
        let next = track.midi_options;
        let old = previous.midi_options;
        next.input_channel != old.input_channel
            || (old.monitor.allows_live_input(targeted)
                && !next.monitor.allows_live_input(targeted))
    }
    pub fn has_live_midi_routes(&self) -> bool {
        self.midi.iter().flatten().any(|r| r.live_enabled())
    }
    pub fn allows_checkpoint_reuse(&self) -> bool {
        self.playing
            && !self.paused
            && !self.recording
            && !self.has_live_midi_routes()
            && !self.live_midi_active()
    }
    pub fn live_midi_note(&mut self, token: Id, attack: Option<(u8, u8)>) -> bool {
        self.live_midi_note_on_channel(token, attack, None)
    }
    pub fn live_midi_note_on_channel(
        &mut self,
        token: Id,
        attack: Option<(u8, u8)>,
        channel: Option<u8>,
    ) -> bool {
        self.live_midi_note_at(token, attack, channel, None)
    }

    /// Deliver an input event with its timestamp in project-rate audio clock frames.
    pub fn live_midi_note_at(
        &mut self,
        token: Id,
        attack: Option<(u8, u8)>,
        channel: Option<u8>,
        onset: Option<u64>,
    ) -> bool {
        let mut ready = true;
        for (track, runtime) in self.plan.project.tracks.iter().zip(&mut self.midi) {
            let Some(runtime) = runtime else { continue };
            let options = track.midi_options;
            if attack.is_some() && !options.accepts_channel(channel) {
                continue;
            }
            runtime.set_live_tempo(self.clock.tempo_at(self.playhead));
            ready &= runtime.live_note_at(token, attack, options.monitor, onset);
        }
        ready
    }
    pub fn panic_live_midi(&mut self) {
        for runtime in self.midi.iter_mut().flatten() {
            runtime.release_live();
        }
    }
    fn live_midi_active(&self) -> bool {
        self.midi.iter().flatten().any(|r| r.live_active())
    }
    pub fn play(&mut self) {
        if !self.playing && !self.paused {
            self.playback_start = Some(self.playhead);
        }
        if !self.paused && self.alignment.total > 0 {
            self.reset_processing();
            self.prime_latency(true, true);
        }
        if !self.playing {
            self.clear_sidechain_peaks();
        }
        self.paused = false;
        self.playing = true;
    }
    pub fn pause(&mut self) {
        if self.playing {
            self.paused = true;
            if let Some(graph) = &mut self.hosted {
                graph.clear_monitor_output();
            }
        }
        self.playing = false;
    }
    /// A playback run still owns its original start until Stop consumes it, including while paused.
    pub fn can_return_to_playback_start(&self) -> bool {
        self.playback_start.is_some()
    }
    pub fn stop(&mut self) {
        let live_was_active = self.live_midi_active();
        self.master_effects.reset();
        for effects in &mut self.effects {
            effects.reset();
        }
        for runtime in self.midi.iter_mut().flatten() {
            runtime.reset();
        }
        self.playing = false;
        self.paused = false;
        if let Some(start) = self.playback_start.take() {
            self.reset_seek(start);
        } else if live_was_active {
            self.transition_from = self.previous;
            self.transition = (self.plan.project.sample_rate_hz / 200).max(1);
        }
    }
    /// Exact range from the current offline history. Forward requests reuse DSP state;
    /// backwards requests reset and replay. Construct a dedicated renderer starting at zero.
    pub fn render_offline_at(&mut self, start: u64, out: &mut [[f32; 2]]) {
        if start < self.playhead {
            self.seek(0);
        }
        let mut scratch = [[0.0; 2]; 512];
        if self.playhead < start {
            self.render_offline(&mut []);
            self.suspend_analysis(true);
            while self.playhead < start {
                let count = (start - self.playhead).min(scratch.len() as u64) as usize;
                self.render_offline(&mut scratch[..count]);
            }
            self.suspend_analysis(false);
        }
        self.render_offline(out);
    }
    pub fn render_offline(&mut self, out: &mut [[f32; 2]]) {
        if self.hosted.is_some() {
            self.hosted_offline(out);
            return;
        }
        if self.prime_pending || (self.alignment.live && self.alignment.total > 0) {
            self.reset_processing();
            self.prime_latency(false, false);
        }
        for sample in out {
            let frame = self.feed_frame(self.playhead.saturating_add(self.alignment.total), false);
            *sample = self.offline_frame(frame, false, false);
            self.playhead = self.playhead.saturating_add(1);
        }
    }
    fn offline_frame(&mut self, frame: u64, live: bool, realtime: bool) -> [f32; 2] {
        let loop_region = self.loop_region(live);
        self.sample_tracks(frame, loop_region, true, false, realtime, None);
        let mix = self.sample_buses(frame, loop_region, false, realtime);
        self.sample_master(mix, frame, loop_region, realtime)
            .map(|value| value * self.master_target)
    }
    fn sample_master(
        &mut self,
        mix: [f32; 2],
        frame: u64,
        loop_region: Option<(u64, u64)>,
        realtime: bool,
    ) -> [f32; 2] {
        let index = self.plan.project.tracks.len();
        self.sidechains.tick(
            index,
            &self.buses.raw,
            &self.sidechain_post,
            frame,
            loop_region,
            realtime,
        );
        self.master_effects
            .sample(
                mix,
                Some(false),
                latency::delayed_frame(frame, self.alignment.track_max, loop_region),
                self.plan.project.tempo_bpm,
                loop_region,
                (
                    &self.sidechains.values[index],
                    self.sidechains
                        .active()
                        .then_some(&self.sidechains.indices[index]),
                ),
            )
            .0
    }
    /// Reset once per output buffer, outside the per-sample loop.
    pub fn reset_track_peaks(&mut self) {
        self.master_effects.input_peak = [0.0; 2];
        for chain in &mut self.effects {
            chain.input_peak = [0.0; 2];
        }
        for runtime in self.midi.iter_mut().flatten() {
            runtime.reset_layer_peaks();
        }
        for g in &mut self.gains {
            g.peak = [0.0; 2];
        }
    }
    /// Start a new display hold after transport preparation, independent of detector history.
    pub fn clear_sidechain_peaks(&mut self) {
        self.sidechains.clear_peaks();
    }
    /// Post-fader stereo peaks before master gain, in project track order.
    pub fn track_peaks(&self) -> impl Iterator<Item = [f32; 2]> + '_ {
        self.gains.iter().map(|g| g.peak)
    }
    /// Peaks at the entry to each installed or empty effect chain.
    pub fn effect_input_peaks(
        &self,
    ) -> impl Iterator<Item = (daw_core::EffectChainTarget, [f32; 2])> + '_ {
        use daw_core::EffectChainTarget::{Layer, Master, Track};
        let tracks = &self.plan.project.tracks;
        std::iter::once((Master, self.master_effects.input_peak))
            .chain(
                tracks
                    .iter()
                    .zip(&self.effects)
                    .map(|(track, chain)| (Track(track.id), chain.input_peak)),
            )
            .chain(tracks.iter().zip(&self.midi).flat_map(|(track, runtime)| {
                runtime.iter().flat_map(move |runtime| {
                    runtime
                        .layer_effect_input_peaks()
                        .map(move |(layer, peak)| {
                            (
                                Layer {
                                    track: track.id,
                                    layer,
                                },
                                peak,
                            )
                        })
                })
            }))
    }
    /// Instrument bus peaks before track effects and track gain, keyed by stable owner IDs.
    pub fn layer_peaks(&self) -> impl Iterator<Item = ((Id, Id), [f32; 2])> + '_ {
        self.plan
            .project
            .tracks
            .iter()
            .zip(&self.midi)
            .flat_map(|(track, runtime)| {
                runtime.iter().flat_map(move |runtime| {
                    runtime
                        .layer_peaks()
                        .map(move |(layer, peak)| ((track.id, layer), peak))
                })
            })
    }
    pub fn next_sample(&mut self) -> [f32; 2] {
        self.next_sample_with_input(None)
    }

    pub fn next_sample_with_input(
        &mut self,
        input: Option<&mut dyn live_audio::LiveAudioInput>,
    ) -> [f32; 2] {
        let input = input.filter(|input| !input.routes().is_empty());
        if self.hosted.is_some() {
            return self.hosted_sample(input);
        }
        if self.playing {
            if self.prime_pending {
                self.prime_latency(true, true);
            }
            let future = latency::advanced_frame(
                self.playhead,
                self.alignment.total - self.latency_fill,
                self.loop_region(true),
            );
            self.buffering =
                self.prime_pending || !self.streaming_ready(future, self.loop_region(true));
            if self.buffering {
                return [0.; 2];
            }
        } else {
            self.buffering = false;
        }

        let input_frame = input.map(|input| {
            let frame = input.next_frame();
            (input.routes(), frame)
        });
        let input = input_frame.as_ref().map(|(routes, frame)| (*routes, frame));
        let monitor = input.is_some() || self.has_live_midi_routes() || self.live_midi_active();
        self.advance_live_ramp(self.playing || monitor);
        let mut mix = [0.0; 2];
        let live = monitor;
        if self.playing || self.ramp > 0.0 && !live {
            let l = &self.plan.project.transport.r#loop;
            if self.playing
                && l.enabled
                && (self.playhead < l.start_frame || self.playhead >= l.end_frame)
            {
                if self.alignment.total == 0 && !self.sidechains.active() {
                    for runtime in self.midi.iter_mut().flatten() {
                        runtime.wrap_loop();
                    }
                }
                self.playhead = l.start_frame;
                self.transition_from = self.previous;
                self.transition = (self.plan.project.sample_rate_hz / 200).max(1);
            }
            let loop_region = self.loop_region(true);
            // A pause exactly at the loop end must leave the wrap for the next playing sample.
            if !self.playing
                && (self.alignment.total > 0
                    || loop_region.is_some_and(|(_, end)| self.playhead >= end))
            {
                mix = self.latent_held_mix;
            } else {
                let frame = if self.playing {
                    let future = latency::advanced_frame(
                        self.playhead,
                        self.alignment.total - self.latency_fill,
                        self.loop_region(true),
                    );
                    self.feed_frame(future, true)
                } else {
                    self.playhead
                };
                if !self.playing {
                    self.suspend_analysis(true);
                }
                self.sample_tracks(frame, loop_region, self.playing, true, true, input);
                mix = self.sample_buses(frame, loop_region, true, true);
                mix = self.sample_master(mix, frame, loop_region, true);
                if !self.playing {
                    self.suspend_analysis(false);
                }
                self.latent_held_mix = mix;
            }
            if self.playing {
                if self.latency_fill != 0 {
                    // Feed the original source cursor into the enlarged delay
                    // lines. Keep the last aligned output until the extra
                    // frames are ready, then use the normal output transition.
                    self.latency_fill -= 1;
                    return self.previous;
                }
                self.playhead = self.playhead.saturating_add(1);
            }
        }
        if !self.playing && live {
            self.monitor_only = true;
            self.sample_tracks(self.live_clock, None, false, true, true, input);
            mix = self.sample_buses(self.live_clock, None, true, true);
            mix = self.sample_master(mix, self.live_clock, None, true);
            self.monitor_only = false;
            self.live_clock = self.live_clock.wrapping_add(1);
        }
        self.finish_live_mix(mix, live)
    }

    fn advance_live_ramp(&mut self, active: bool) {
        let step = 1.0 / (self.plan.project.sample_rate_hz / 200).max(1) as f32;
        let target = if active { 1.0 } else { 0.0 };
        self.ramp = if self.ramp < target {
            (self.ramp + step).min(target)
        } else {
            (self.ramp - step).max(target)
        };
    }

    fn finish_live_mix(&mut self, mut mix: [f32; 2], live: bool) -> [f32; 2] {
        self.advance_live_master();
        for x in &mut mix {
            *x *= self.master
                * if !self.playing && live {
                    1.0
                } else {
                    self.ramp
                };
        }
        self.finish_live_sample(mix, (self.plan.project.sample_rate_hz / 200).max(1) as f32)
    }

    fn advance_live_master(&mut self) {
        if self.master_remaining > 0 {
            self.master += (self.master_target - self.master) / self.master_remaining as f32;
            self.master_remaining -= 1;
        }
    }

    fn finish_live_sample(&mut self, mut mix: [f32; 2], fade_frames: f32) -> [f32; 2] {
        if self.transition > 0 {
            let progress = 1.0 - self.transition as f32 / fade_frames;
            for (ch, value) in mix.iter_mut().enumerate() {
                *value = self.transition_from[ch] * (1.0 - progress) + *value * progress;
            }
            self.transition -= 1;
        }
        self.previous = mix;
        mix
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn mono_power_and_stereo_balance() {
        let center = pan_coefficients(0.0, true);
        assert!((center[0] * center[0] + center[1] * center[1] - 1.0).abs() < 1e-6);
        assert_eq!(pan_coefficients(0.0, false), [1.0, 1.0]);
        assert_eq!(pan_coefficients(1.0, false), [0.0, 1.0]);
    }
    #[test]
    fn clip_fades_cover_short_clips() {
        assert_eq!(clip_fade(0, 1000), 0.0);
        assert_eq!(clip_fade(999, 1000), 0.0);
        assert_eq!(clip_fade(240, 1000), 1.0);
        assert_eq!(clip_fade(50, 100), 0.98);
    }
    #[test]
    fn clip_gain_scales_audio_before_track_gain() {
        let mut plan = plan();
        let unity = plan.sample_at(1000);
        assert!((unity[0] - 0.25).abs() < 1e-5);
        plan.project.tracks[0].clips[0].gain_db = 6.0;
        let louder = plan.sample_at(1000);
        assert!((louder[0] / unity[0] - 10.0_f32.powf(6.0 / 20.0)).abs() < 1e-4);
        let mut track = schedule::AudioTrack::new(&plan, &plan.project.tracks[0]);
        let (scheduled, _) = track.sample(&plan.project.tracks[0].clips, 1000, false);
        assert!((scheduled[0] - louder[0]).abs() < 1e-5);
        plan.project.tracks[0].clips[0].gain_db = daw_core::SILENT_GAIN_DB;
        assert_eq!(plan.sample_at(1000), [0.0, 0.0]);
    }
    #[test]
    fn disabled_audio_clip_is_silent_in_random_and_scheduled_rendering() {
        let mut plan = plan();
        assert_ne!(plan.sample_at(1000), [0.0; 2]);
        let id = plan.project.tracks[0].clips[0].id;
        plan.project
            .edit(daw_core::Edit::SetClipMuted {
                clip_id: id,
                muted: true,
            })
            .unwrap();
        assert_eq!(plan.sample_at(1000), [0.0; 2]);
        let mut track = schedule::AudioTrack::new(&plan, &plan.project.tracks[0]);
        assert_eq!(
            track.sample(&plan.project.tracks[0].clips, 1000, false).0,
            [0.0; 2]
        );
        plan.project
            .edit(daw_core::Edit::SetClipMuted {
                clip_id: id,
                muted: false,
            })
            .unwrap();
        assert_ne!(plan.sample_at(1000), [0.0; 2]);
    }
    #[test]
    fn editable_fades_crossfades_preserve_bounds_and_match_scheduled_render() {
        for left in [false, true] {
            let mut plan = plan();
            let mut first = plan.project.tracks[0].clips[0].clone();
            first.length_frames = 800;
            first.source_offset_frame = 200;
            let mut second = first.clone();
            second.id = Id::new_v4();
            second.start_frame = 800;
            second.source_offset_frame = 1000;
            plan.project.tracks[0].clips = vec![first.clone(), second.clone()];
            let id = if left { second.id } else { first.id };
            let fade = daw_core::ClipFade {
                length_frames: 200,
                midpoint: 0.8,
                midpoint_position: 0.35,
                inherit_source: false,
                crossfade: true,
            };
            let mut fades = daw_core::ClipFades::default();
            if left {
                fades.fade_in = fade;
            } else {
                fades.fade_out = fade;
            }
            let before = plan.project.clone();
            plan.project
                .edit(daw_core::Edit::SetClipFades { clip_id: id, fades })
                .unwrap();
            assert_eq!(plan.project.tracks[0].clips[0].start_frame, 0);
            assert_eq!(plan.project.tracks[0].clips[0].length_frames, 800);
            assert_eq!(plan.project.tracks[0].clips[1].start_frame, 800);
            let json = serde_json::to_string(&plan.project).unwrap();
            assert_eq!(
                serde_json::from_str::<Project>(&json).unwrap(),
                plan.project
            );
            let mut track = schedule::AudioTrack::new(&plan, &plan.project.tracks[0]);
            for frame in 600..1000 {
                let direct = track.sample(&plan.project.tracks[0].clips, frame, false).0;
                let start = if left { 600 } else { 800 };
                let expected = if (start..start + 200).contains(&frame) {
                    let progress = (frame - start) as f32 / 199.0;
                    let progress = if left { progress } else { 1.0 - progress };
                    0.25 * (fade.gain(progress) + fade.opposing_gain(progress))
                } else {
                    0.25
                };
                assert!(
                    (direct[0] - expected).abs() < 0.00001,
                    "transition gain at {frame}"
                );
                assert!((plan.sample_at(frame)[0] - direct[0]).abs() < 0.00001);
            }
            let old = plan.project.clone();
            let mut too_long = fades;
            if left {
                too_long.fade_in.length_frames = 500;
            } else {
                too_long.fade_out.length_frames = 500;
            }
            assert!(
                plan.project
                    .edit(daw_core::Edit::SetClipFades {
                        clip_id: id,
                        fades: too_long
                    })
                    .is_err()
            );
            assert_eq!(plan.project, old);
            let mut invalid = fades;
            invalid.fade_in.midpoint = f32::NAN;
            assert!(
                plan.project
                    .edit(daw_core::Edit::SetClipFades {
                        clip_id: id,
                        fades: invalid
                    })
                    .is_err()
            );
            assert_eq!(plan.project, old);
            for (position, level) in [(0.14, 0.5), (0.86, 0.5), (0.5, 0.149), (0.5, 0.851)] {
                let mut invalid = fades;
                let edge = if left {
                    &mut invalid.fade_in
                } else {
                    &mut invalid.fade_out
                };
                edge.midpoint_position = position;
                edge.midpoint = level;
                assert!(
                    plan.project
                        .edit(daw_core::Edit::SetClipFades {
                            clip_id: id,
                            fades: invalid
                        })
                        .is_err()
                );
                assert_eq!(plan.project, old);
            }
            let scaled = plan.project.with_audio_settings(96_000, 512).unwrap();
            let scaled_clip = scaled.tracks[0].clips.iter().find(|c| c.id == id).unwrap();
            assert_eq!(
                if left {
                    scaled_clip.fades.fade_in.length_frames
                } else {
                    scaled_clip.fades.fade_out.length_frames
                },
                400
            );
            assert_eq!(
                before.tracks[0].clips[0].source_offset_frame,
                plan.project.tracks[0].clips[0].source_offset_frame
            );
        }
        let mut plan = plan();
        let clip = &mut plan.project.tracks[0].clips[0];
        clip.fades.fade_in = daw_core::ClipFade {
            length_frames: 1000,
            midpoint: 0.2,
            midpoint_position: 0.25,
            inherit_source: false,
            crossfade: false,
        };
        assert!((plan.sample_at(250)[0] - 0.05).abs() < 0.00001);
        let mut track = schedule::AudioTrack::new(&plan, &plan.project.tracks[0]);
        assert!(
            (track.sample(&plan.project.tracks[0].clips, 250, false).0[0] - 0.05).abs() < 0.00001
        );
    }

    #[test]
    fn looped_crossfades_follow_phase_and_seam_fades_in_both_directions() {
        for mask in [1, 2, 3] {
            for left in [false, true] {
                let mut plan = plan();
                let mut first = plan.project.tracks[0].clips[0].clone();
                first.source_offset_frame = 0;
                first.length_frames = 800;
                let mut second = first.clone();
                second.id = Id::new_v4();
                second.start_frame = 800;
                second.source_offset_frame = 1000;
                if mask & 1 != 0 {
                    first.repeat = Some(daw_core::ClipLoop {
                        length_frames: 127,
                        phase_frame: 91,
                    });
                }
                if mask & 2 != 0 {
                    second.repeat = Some(daw_core::ClipLoop {
                        length_frames: 173,
                        phase_frame: 39,
                    });
                }
                plan.project.tracks[0].clips = vec![first.clone(), second.clone()];
                let fade = daw_core::ClipFade {
                    length_frames: 200,
                    midpoint: 0.7,
                    midpoint_position: 0.35,
                    inherit_source: false,
                    crossfade: true,
                };
                let mut fades = daw_core::ClipFades::default();
                if left {
                    fades.fade_in = fade;
                } else {
                    fades.fade_out = fade;
                }
                plan.project
                    .edit(daw_core::Edit::SetClipFades {
                        clip_id: if left { second.id } else { first.id },
                        fades,
                    })
                    .unwrap();
                let audio = plan.audio.values_mut().next().unwrap();
                audio.samples = (0..2000)
                    .map(|i| [i as f32 / 4000.0, -(i as f32) / 8000.0])
                    .collect::<Vec<_>>()
                    .into();
                let mut runtime = schedule::AudioTrack::new(&plan, &plan.project.tracks[0]);
                let start = if left { 600 } else { 800 };
                let owner = if left { &second } else { &first };
                let neighbor = if left { &first } else { &second };
                let source = |clip: &Clip, frame: u64| {
                    let local = i128::from(frame) - i128::from(clip.start_frame);
                    let offset = clip.repeat.map_or(local, |r| {
                        (i128::from(r.phase_frame) + local).rem_euclid(i128::from(r.length_frames))
                    });
                    (i128::from(clip.source_offset_frame) + offset) as u64
                };
                for frame in (start..start + 200).chain((start..start + 200).rev()) {
                    let progress = (frame - start) as f32 / 199.0;
                    let progress = if left { progress } else { 1.0 - progress };
                    let a = source(owner, frame);
                    let b = source(neighbor, frame);
                    assert_eq!(
                        owner.extended_source_frame(
                            i128::from(frame) - i128::from(owner.start_frame)
                        ),
                        Some(a)
                    );
                    let expected = a as f32 / 4000.0
                        * clip_repeat_fade(owner, a, 48_000)
                        * fade.gain(progress)
                        + b as f32 / 4000.0
                            * clip_repeat_fade(neighbor, b, 48_000)
                            * fade.opposing_gain(progress);
                    let actual = runtime
                        .sample(&plan.project.tracks[0].clips, frame, false)
                        .0;
                    assert!(
                        (actual[0] - expected).abs() < 1e-6,
                        "mask={mask} left={left} frame={frame}"
                    );
                    assert!((plan.sample_at(frame)[0] - expected).abs() < 1e-6);
                }
                let json = serde_json::to_string(&plan.project).unwrap();
                assert_eq!(
                    serde_json::from_str::<Project>(&json).unwrap(),
                    plan.project
                );
            }
        }
    }

    #[test]
    fn clip_channels_and_polarity_match_direct_scheduled_and_saved_audio() {
        for mono in [false, true] {
            for left in [false, true] {
                for right in [false, true] {
                    for inverted in [false, true] {
                        let mut plan = plan();
                        if mono {
                            plan.project.assets[0].source_metadata.channels = 1;
                            let audio = plan.audio.values_mut().next().unwrap();
                            audio.metadata.channels = 1;
                            audio.samples = vec![[0.25; 2]; 2000].into();
                        }
                        let baseline = plan.sample_at(1000);
                        let id = plan.project.tracks[0].clips[0].id;
                        let channels = daw_core::ClipChannels {
                            left,
                            right,
                            inverted,
                            swapped: false,
                        };
                        plan.project
                            .edit(daw_core::Edit::SetClipChannels {
                                clip_id: id,
                                channels,
                            })
                            .unwrap();
                        let expected = channels.apply(baseline);
                        assert_eq!(plan.sample_at(1000), expected);
                        let mut runtime = schedule::AudioTrack::new(&plan, &plan.project.tracks[0]);
                        let scheduled =
                            runtime.sample(&plan.project.tracks[0].clips, 1000, false).0;
                        assert_eq!(
                            scheduled,
                            channels.apply([0.25, if mono { 0.25 } else { -0.25 }])
                        );
                        let json = serde_json::to_string(&plan.project).unwrap();
                        assert_eq!(
                            serde_json::from_str::<Project>(&json).unwrap(),
                            plan.project
                        );
                        let mut legacy = serde_json::to_value(&plan.project).unwrap();
                        legacy["tracks"][0]["clips"][0]
                            .as_object_mut()
                            .unwrap()
                            .remove("channels");
                        let legacy: Project = serde_json::from_value(legacy).unwrap();
                        assert!(legacy.tracks[0].clips[0].channels.is_default());
                    }
                }
            }
        }
        let mut project = Project::default();
        let track = project.add_midi_track().unwrap();
        project.add_midi_pattern(track, 0).unwrap();
        let before = project.clone();
        let id = project.tracks[0].clips[0].id;
        assert!(
            project
                .edit(daw_core::Edit::SetClipChannels {
                    clip_id: id,
                    channels: daw_core::ClipChannels {
                        inverted: true,
                        swapped: false,
                        ..Default::default()
                    }
                })
                .is_err()
        );
        assert_eq!(project, before);
    }

    #[test]
    fn crossfade_weights_each_clips_channel_mask_and_polarity_separately() {
        for owner_left in [false, true] {
            let mut plan = plan();
            let mut first = plan.project.tracks[0].clips[0].clone();
            first.length_frames = 800;
            first.source_offset_frame = 200;
            first.channels = daw_core::ClipChannels {
                left: true,
                right: false,
                inverted: true,
                swapped: true,
            };
            let mut second = first.clone();
            second.id = Id::new_v4();
            second.start_frame = 800;
            second.source_offset_frame = 1000;
            second.channels = daw_core::ClipChannels {
                left: false,
                right: true,
                inverted: false,
                swapped: false,
            };
            let fade = daw_core::ClipFade {
                length_frames: 200,
                inherit_source: false,
                crossfade: true,
                ..Default::default()
            };
            if owner_left {
                second.fades.fade_in = fade;
            } else {
                first.fades.fade_out = fade;
            }
            plan.project.tracks[0].clips = vec![first, second];
            plan.project.validate().unwrap();
            let mut runtime = schedule::AudioTrack::new(&plan, &plan.project.tracks[0]);
            let start = if owner_left { 600 } else { 800 };
            for frame in start..start + 200 {
                let progress = (frame - start) as f32 / 199.0;
                let g = if owner_left { progress } else { 1.0 - progress };
                let (a, b) = if owner_left {
                    (fade.opposing_gain(g), fade.gain(g))
                } else {
                    (fade.gain(g), fade.opposing_gain(g))
                };
                let expected = [0.25 * a, -0.25 * b];
                assert_eq!(
                    runtime
                        .sample(&plan.project.tracks[0].clips, frame, false)
                        .0,
                    expected
                );
                assert_eq!(plan.sample_at(frame), expected);
            }
        }
    }

    #[test]
    fn swapped_channels_match_direct_and_scheduled_audio() {
        let mut plan = plan();
        plan.project.tracks[0].clips[0].channels.swapped = true;
        assert_eq!(plan.sample_at(1000), [-0.25, 0.25]);
        let mut runtime = schedule::AudioTrack::new(&plan, &plan.project.tracks[0]);
        assert_eq!(
            runtime.sample(&plan.project.tracks[0].clips, 1000, false).0,
            [-0.25, 0.25]
        );
        plan.project.tracks[0].clips[0].channels.left = false;
        plan.project.tracks[0].clips[0].channels.inverted = true;
        assert_eq!(plan.sample_at(1000), [0.0, -0.25]);
    }

    pub(super) fn plan() -> RenderPlan {
        use daw_core::{Asset, Clip, Source, SourceMetadata};
        use std::sync::Arc;
        let mut project = Project::default();
        project.add_track().unwrap();
        let id = Id::new_v4();
        let metadata = SourceMetadata {
            sample_rate_hz: 48_000,
            channels: 2,
            sample_format: "ieee_float".into(),
            bits_per_sample: 32,
        };
        project.assets.push(Asset {
            midi_pattern: None,
            rendered_audio: None,
            compound_audio: None,
            beat_pattern: None,
            id,
            name: "Test".into(),
            source: Source {
                kind: "external".into(),
                path: "/test.wav".into(),
                storage: None,
                path_kind: "absolute".into(),
            },
            source_metadata: metadata.clone(),
            decoded_frame_count: 2000,
        });
        project.tracks[0].clips.push(Clip {
            channels: Default::default(),
            fades: Default::default(),
            reversed: false,
            muted: false,
            stretch: None,
            id: Id::new_v4(),
            asset_id: id,
            name: "Test".into(),
            color: None,
            start_frame: 0,
            source_offset_frame: 0,
            length_frames: 2000,
            repeat: None,
            gain_db: 0.0,
            transpose: 0,
        });
        RenderPlan {
            external: Default::default(),
            beat_tracks: Default::default(),
            sampler_audio: Default::default(),
            stretched_audio: HashMap::new(),
            project,
            audio: HashMap::from([(
                id,
                AudioData {
                    disk: None,
                    sample_rate_hz: daw_core::SAMPLE_RATE,
                    samples: Arc::new(vec![[0.25, -0.25]; 2000]),
                    metadata,
                    peaks: Arc::new(vec![]),
                },
            )]),
        }
    }
    #[test]
    fn processing_rate_keeps_fades_and_live_offline_samples_consistent() {
        for rate in daw_core::SAMPLE_RATES {
            let mut plan = plan();
            plan.project = plan.project.with_audio_settings(rate, 64).unwrap();
            let id = plan.project.assets[0].id;
            plan.audio
                .insert(id, plan.audio[&id].at_sample_rate(rate).unwrap());
            let mut renderer = Renderer::new(plan.clone());
            renderer.play();
            let nominal_fade = u64::from(rate / 200);
            assert_eq!(clip_fade_at_rate(nominal_fade, u64::from(rate), rate), 1.0);
            assert!(
                (clip_fade_at_rate(nominal_fade / 2, u64::from(rate), rate) - 0.5).abs() < 0.01
            );
            for frame in 0..plan.project.end() {
                let sample = renderer.next_sample();
                if frame >= nominal_fade {
                    assert_eq!(sample, plan.sample_at(frame));
                }
            }
        }
    }

    #[test]
    fn repeated_clip_playback_and_render_share_the_trimmed_source_and_fades() {
        let mut plan = plan();
        let id = plan.project.tracks[0].clips[0].asset_id;
        let samples = (0..2000)
            .map(|frame| [frame as f32 / 2000.0, -(frame as f32) / 4000.0])
            .collect::<Vec<_>>();
        plan.audio.get_mut(&id).unwrap().samples = std::sync::Arc::new(samples);
        let original = plan.audio[&id].samples.clone();
        for phase in [0, 375] {
            let clip = &mut plan.project.tracks[0].clips[0];
            clip.source_offset_frame = 400;
            clip.length_frames = 4250;
            clip.repeat = Some(daw_core::ClipLoop {
                length_frames: 1000,
                phase_frame: phase,
            });
            plan.project.validate().unwrap();
            let mut renderer = Renderer::new(plan.clone());
            renderer.play();
            renderer.ramp = 1.0;
            let mut exported = vec![[0.0; 2]; 4250];
            plan.render(0, &mut exported);
            for (local, actual) in exported.iter().enumerate() {
                let position = (local + phase as usize) % 1000;
                let fade = clip_fade(position as u64, 1000).min(clip_fade(local as u64, 4250));
                let expected = original[400 + position].map(|sample| sample * fade);
                assert_eq!(*actual, expected);
                assert_eq!(renderer.next_sample(), expected);
            }
            assert_eq!(renderer.next_sample(), [0.0; 2]);
            assert!(renderer.playing);
            assert!(std::sync::Arc::ptr_eq(&plan.audio[&id].samples, &original));
            plan.audio.clear();
            assert_eq!(plan.sample_at(1000), [0.0; 2]);
            plan.audio.insert(id, renderer.plan.audio[&id].clone());
        }
    }

    #[test]
    fn transport_plays_empty_projects_and_resumes_in_silence() {
        let mut empty = plan();
        empty.project.tracks.clear();
        let mut renderer = Renderer::new(empty);
        renderer.seek(4000);
        renderer.play();
        for _ in 0..512 {
            assert_eq!(renderer.next_sample(), [0.0; 2]);
        }
        assert!(renderer.playing);
        assert_eq!(renderer.playhead, 4512);
        renderer.pause();
        renderer.next_sample();
        assert_eq!(renderer.playhead, 4512);
        renderer.resume();
        renderer.next_sample();
        assert_eq!(renderer.playhead, 4513);
        renderer.stop();
        assert_eq!(renderer.playhead, 4000);
    }

    #[test]
    fn transport_crosses_leading_silence_and_can_start_after_content() {
        let mut p = plan();
        p.project.tracks[0].clips[0].start_frame = 1000;
        let mut renderer = Renderer::new(p);
        renderer.play();
        for _ in 0..1000 {
            assert_eq!(renderer.next_sample(), [0.0; 2]);
        }
        for _ in 0..500 {
            renderer.next_sample();
        }
        assert_eq!(renderer.next_sample(), renderer.plan.sample_at(1500));
        assert_ne!(renderer.previous, [0.0; 2]);
        renderer.stop();
        let mut renderer = Renderer::new(renderer.plan.clone());
        renderer.seek(5000);
        renderer.play();
        for _ in 0..512 {
            assert_eq!(renderer.next_sample(), [0.0; 2]);
        }
        assert!(renderer.playing);
        assert_eq!(renderer.playhead, 5512);
        renderer.stop();
        assert_eq!(renderer.playhead, 5000);
    }

    #[test]
    fn transport_pauses_wraps_and_continues_past_content_end() {
        let mut renderer = Renderer::new(plan());
        renderer.play();
        for _ in 0..600 {
            renderer.next_sample();
        }
        assert_eq!(renderer.playhead, 600);
        let expected = renderer.plan.sample_at(600);
        assert_eq!(renderer.next_sample(), expected);
        renderer.pause();
        for _ in 0..300 {
            renderer.next_sample();
        }
        assert_eq!(renderer.playhead, 601);
        assert_eq!(renderer.next_sample(), [0.0; 2]);
        renderer.seek(900);
        renderer.play();
        renderer.plan.project.transport.r#loop = daw_core::Loop {
            enabled: true,
            start_frame: 500,
            end_frame: 1000,
        };
        for _ in 0..101 {
            renderer.next_sample();
        }
        assert_eq!(renderer.playhead, 501);
        renderer.stop();
        for _ in 0..300 {
            renderer.next_sample();
        }
        assert_eq!(renderer.playhead, 0);
        renderer.plan.project.transport.r#loop.enabled = false;
        renderer.seek(1999);
        renderer.play();
        renderer.next_sample();
        renderer.next_sample();
        assert!(renderer.playing);
        assert_eq!(renderer.playhead, 2001);
        renderer.stop();
        assert_eq!(renderer.playhead, 1999);
        renderer.play();
        renderer.next_sample();
        renderer.next_sample();
        renderer.seek(700);
        renderer.play();
        renderer.next_sample();
        renderer.stop();
        assert_eq!(renderer.playhead, 1999);
    }
    #[test]
    fn stop_returns_to_original_start_after_pause_seek_and_live_edit() {
        let mut renderer = Renderer::new(plan());
        renderer.seek(400);
        renderer.play();
        for _ in 0..260 {
            renderer.next_sample();
        }
        renderer.pause();
        for _ in 0..300 {
            renderer.next_sample();
        }
        assert_eq!(renderer.playhead, 660);
        assert_eq!(renderer.next_sample(), [0.0; 2]);
        renderer.play();
        renderer.seek(850);
        for _ in 0..20 {
            renderer.next_sample();
        }
        let mut next = Renderer::new(plan());
        next.inherit(&mut renderer);
        assert!(next.playing);
        next.pause();
        next.stop();
        assert!(!next.playing);
        assert_eq!(next.playhead, 400);
        for _ in 0..300 {
            next.next_sample();
        }
        assert_eq!(next.next_sample(), [0.0; 2]);

        next.seek(1200);
        next.play();
        for _ in 0..20 {
            next.next_sample();
        }
        next.stop();
        assert_eq!(next.playhead, 1200);
        next.seek(1500);
        next.stop();
        assert_eq!(next.playhead, 1500);
    }
    #[test]
    fn track_peaks_measure_separate_post_fader_channels_before_master() {
        let mut p = plan();
        let mut second = p.project.tracks[0].clone();
        second.id = Id::new_v4();
        second.pan = -1.0;
        p.project.tracks.push(second);
        p.project.tracks[0].gain_db = 20.0;
        p.project.tracks[0].pan = 0.5;
        p.project.master.gain_db = -20.0;
        let mut renderer = Renderer::new(p.clone());
        renderer.playing = true;
        for _ in 0..500 {
            renderer.next_sample();
        }
        assert_eq!(
            renderer.track_peaks().collect::<Vec<_>>(),
            vec![[1.25, 2.5], [0.25, 0.0]]
        );
        assert!(renderer.next_sample().iter().all(|v| v.abs() < 1.0));

        p.project.tracks[0].muted = true;
        let mut muted = Renderer::new(p.clone());
        muted.playing = true;
        for _ in 0..500 {
            muted.next_sample();
        }
        assert_eq!(
            muted.track_peaks().collect::<Vec<_>>(),
            vec![[0.0, 0.0], [0.25, 0.0]]
        );

        p.project.tracks[0].soloed = true;
        let mut solo = Renderer::new(p);
        solo.playing = true;
        for _ in 0..500 {
            solo.next_sample();
        }
        assert_eq!(
            solo.track_peaks().collect::<Vec<_>>(),
            vec![[1.25, 2.5], [0.0, 0.0]]
        );
        solo.playing = false;
        for _ in 0..300 {
            solo.next_sample();
        }
        solo.reset_track_peaks();
        solo.next_sample();
        assert!(solo.track_peaks().all(|peak| peak == [0.0; 2]));
    }
    #[test]
    fn paused_mix_edits_keep_master_silent_with_idle_live_midi_voices() {
        let mut project = plan();
        project.project.add_midi_track().unwrap();
        project
            .project
            .master
            .effects
            .push(daw_core::EffectInstance::limiter());
        let mut renderer = Renderer::new(project.clone());
        renderer.prepare_live_midi();
        renderer.play();
        for _ in 0..512 {
            renderer.next_sample();
        }
        assert!(renderer.next_sample()[0] > 0.1);
        renderer.pause();
        let paused = renderer.transport_state();
        for _ in 0..512 {
            renderer.next_sample();
        }
        assert_eq!(renderer.next_sample(), [0.0; 2]);

        let track = &project.project.tracks[0];
        for changes in [
            (true, false, track.pan, track.gain_db),
            (false, true, track.pan, track.gain_db),
            (false, false, -0.5, track.gain_db),
            (false, false, track.pan, -6.0),
        ] {
            let mut edited = project.clone();
            let track = &mut edited.project.tracks[0];
            (track.muted, track.soloed, track.pan, track.gain_db) = changes;
            let mut next = Renderer::new(edited);
            next.prepare_live_midi();
            assert!(next.can_inherit_without_preroll(&renderer));
            next.inherit(&mut renderer);
            for _ in 0..512 {
                assert_eq!(next.next_sample(), [0.0; 2], "{changes:?}");
            }
            assert_eq!(next.transport_state(), paused);
            renderer = next;
        }
    }

    #[test]
    fn live_controls_reach_offline_targets_after_five_ms() {
        let mut old = Renderer::new(plan());
        old.playing = true;
        for _ in 0..500 {
            old.next_sample();
        }
        let mut next_plan = old.plan.clone();
        next_plan.project.tracks[0].gain_db = -6.0;
        next_plan.project.tracks[0].pan = 0.5;
        next_plan.project.master.gain_db = -6.0;
        let mut next = Renderer::new(next_plan);
        next.inherit(&mut old);
        for _ in 0..240 {
            next.next_sample();
        }
        let target = next.plan.sample_at(next.playhead);
        assert_eq!(next.next_sample(), target);
        let previous = next.previous;
        next.seek(1000);
        assert_eq!(next.next_sample(), previous);
    }
}

mod live_midi_pitch;
pub use live_midi_pitch::LiveMidiPitches;
