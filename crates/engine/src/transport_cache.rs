//! Worker-owned checkpoints before latency priming. Never clone DSP on the callback.
use super::parallel_tracks::{GRAIN, ParallelTracks};
use super::{
    CacheProfile, PreparationMode, PreparationStats, RenderPlan, Renderer, TransportState,
};
use std::collections::VecDeque;

// Leave four renderer equivalents for base, warm cursor, active and candidate.
const PREPARATION_BYTES: u64 = 512 * 1024 * 1024;

/// Result of one worker-only tile. A failed candidate must be reconstructed.
pub enum LiveCatchUp {
    Scalar,
    Advanced(u64),
    Cancelled,
    Restart,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct TransportCacheMemory {
    pub renderer: super::RendererMemory,
    pub checkpoint_bytes: u64,
    pub checkpoint_count: usize,
    pub checkpoint_limit: usize,
    pub warming_bytes: u64,
    pub covered_frame: u64,
    pub replayed_frames: u64,
    pub parallel_bytes: u64,
}

/// Exact history for one immutable processing plan. Resource profiles may change
/// without invalidating DSP snapshots.
/// PCM remains shared; processor, note, modulation, and delay state are independent.
/// Checkpoints never contain attached meter handles.
pub struct TransportCache {
    profile: CacheProfile,
    mode: PreparationMode,
    parallel: Option<ParallelTracks>,
    parallel_unavailable: bool,
    parallel_candidate: bool,
    prefix_width: usize,
    stats: PreparationStats,
    base: Renderer,
    checkpoints: VecDeque<(u64, Renderer)>,
    live: bool,
    history: bool,
    interval: u64,
    checkpoint_limit: usize,
    renderer_memory: super::RendererMemory,
    warming: Option<(u64, Renderer)>,
    covered_frame: u64,
    replayed_frames: u64,
}

/// A complete pre-prime checkpoint owned by the preparation worker.
struct AppendCheckpoint {
    renderer: Renderer,
    frame: u64,
    edited: usize,
    repair: u64,
}

impl TransportCache {
    pub fn new(plan: RenderPlan) -> Self {
        Self::with_profile(plan, CacheProfile::default())
    }
    pub fn with_profile(plan: RenderPlan, profile: CacheProfile) -> Self {
        Self::with_mode(plan, profile, PreparationMode::Auto)
    }
    pub fn with_mode(plan: RenderPlan, profile: CacheProfile, mode: PreparationMode) -> Self {
        let plan = plan.prepare_beats();
        let complex_tracks = plan
            .project
            .tracks
            .iter()
            .filter(|t| !super::send_routing::is_bus(t.kind))
            .filter(|t| {
                !t.effects.is_empty()
                    || t.instrument.as_ref().is_some_and(|i| {
                        !i.main.effects.is_empty()
                            || i.layers.iter().any(|l| {
                                !l.effects.is_empty()
                                    || !l.oscillators.is_empty()
                                    || l.sampler.is_some()
                            })
                    })
            })
            .count();
        let slots = std::thread::available_parallelism().map_or(1, |n| n.get());
        let parallel_candidate = plan.project.hosted_units().is_empty()
            && plan
                .project
                .tracks
                .iter()
                .filter(|t| !super::send_routing::is_bus(t.kind))
                .count()
                >= 2
            && (matches!(
                mode,
                PreparationMode::Parallel | PreparationMode::ParallelWithWidth(_)
            ) || (complex_tracks >= 2 && slots >= 2));
        let mut base = Renderer::new(plan);
        // A wider cold prefix reserves a core each for device output and
        // coordination. Keep the reference two-worker pool for other graphs.
        let prefix_width = match mode {
            PreparationMode::ParallelWithWidth(width) => usize::from(width.clamp(2, 4)),
            PreparationMode::Auto
                if slots >= 6 && complex_tracks >= 4 && Self::independent_resident(&base) =>
            {
                3
            }
            _ => 2,
        };
        base.reset_processing();
        let history = base.needs_processing_history();
        let renderer_memory = base.memory_usage();
        let mut cache = Self {
            profile,
            mode,
            parallel: None,
            parallel_unavailable: false,
            parallel_candidate,
            prefix_width,
            stats: PreparationStats::default(),
            base,
            checkpoint_limit: 0,
            renderer_memory,
            warming: None,
            covered_frame: 0,
            replayed_frames: 0,
            checkpoints: VecDeque::new(),
            live: true,
            history,
            interval: 1,
        };
        cache.configure();
        cache
    }
    fn configure(&mut self) {
        let policy = self.profile.policy();
        if self.base.hosted.is_some() {
            self.checkpoint_limit = 0;
            self.interval = 1;
            return;
        }
        let owned = self.renderer_memory.owned_bytes().max(1);
        let entry = owned.saturating_add(2 * std::mem::size_of::<(u64, Renderer)>() as u64);
        self.checkpoint_limit = policy
            .max_checkpoints
            .min((policy.checkpoint_bytes / entry) as usize)
            .min(
                (PREPARATION_BYTES.saturating_sub(self.parallel.as_ref().map_or(0, |p| p.bytes()))
                    / owned)
                    .saturating_sub(4) as usize,
            );
        let minimum = (u128::from(self.base.plan.project.sample_rate_hz)
            * policy.minimum_interval.as_nanos()
            / 1_000_000_000)
            .max(1) as u64;
        self.interval = minimum.max(
            self.base
                .end_frame
                .div_ceil(self.checkpoint_limit.max(1) as u64),
        );
    }
    /// Retain exact snapshots across policy changes. Shrinking samples existing
    /// coverage evenly; increasing density rebuilds optional coverage on the worker.
    pub fn set_profile(&mut self, profile: CacheProfile) {
        if self.profile == profile {
            return;
        }
        let previous_interval = self.interval;
        self.profile = profile;
        if profile == CacheProfile::Light && self.mode == PreparationMode::Auto {
            self.parallel = None;
        }
        self.configure();
        self.trim_checkpoints();
        if self.checkpoint_limit == 0 || self.interval < previous_interval {
            self.warming = None;
            self.covered_frame = 0;
        }
    }
    fn trim_checkpoints(&mut self) {
        let old_len = self.checkpoints.len();
        let keep = self.checkpoint_limit;
        if old_len > keep {
            self.checkpoints
                .make_contiguous()
                .sort_unstable_by_key(|(frame, _)| *frame);
            let mut index = 0;
            self.checkpoints.retain(|_| {
                let selected = index * keep / old_len != (index + 1) * keep / old_len;
                index += 1;
                selected
            });
            self.checkpoints.shrink_to_fit();
        }
    }
    fn use_parallel(&self, frames: u64) -> bool {
        self.mode != PreparationMode::Serial
            && self.parallel_candidate
            && !self.parallel_unavailable
            && (matches!(
                self.mode,
                PreparationMode::Parallel | PreparationMode::ParallelWithWidth(_)
            ) || self.profile != CacheProfile::Light)
            && frames >= 512
    }
    pub fn preparation_stats(&self) -> PreparationStats {
        PreparationStats {
            parallel_bytes: self.parallel.as_ref().map_or(0, |p| p.bytes()),
            workers: self.parallel.as_ref().map_or(0, |p| p.workers()),
            ..self.stats
        }
    }

    /// Use only with a detached renderer returned by this cache, with no competing
    /// live input or bound meters. Resident readers can be preflighted per track.
    pub fn can_parallel_catch_up(&self, renderer: &Renderer) -> bool {
        self.use_parallel(512)
            && renderer.playing
            && !renderer.paused
            && !renderer.recording
            && !renderer.monitor_only
            && !renderer.has_live_midi_routes()
            && !renderer.live_midi_active()
            && Self::independent_resident(renderer)
    }

    fn independent_resident(renderer: &Renderer) -> bool {
        renderer.hosted.is_none()
            && !renderer.sidechains.active()
            && !renderer
                .plan
                .project
                .tracks
                .iter()
                .any(|t| t.kind == daw_core::TrackKind::Return || !t.sends.is_empty())
            && !renderer
                .audio_tracks
                .iter()
                .any(super::schedule::AudioTrack::has_streaming_readers)
            && !renderer.plan.sampler_audio.values().any(|sampler| {
                sampler
                    .duration_variants()
                    .any(|(_, variant)| variant.variants().any(|(_, audio)| audio.disk.is_some()))
            })
    }

    /// Advance one contiguous span. Scalar processing owns audible and feed
    /// wraps and therefore performs the usual note reset and declick.
    pub fn catch_up_tile(
        &mut self,
        renderer: &mut Renderer,
        remaining: u64,
        mut cancelled: impl FnMut() -> bool,
    ) -> LiveCatchUp {
        if remaining < 512 || renderer.prime_pending || renderer.buffering {
            return LiveCatchUp::Scalar;
        }
        let region = renderer.loop_region(true);
        let frame = renderer.playhead;
        let feed = super::latency::advanced_frame(frame, renderer.alignment.total, region);
        if renderer.alignment.total > 0
            && renderer
                .alignment
                .previous_feed
                .is_some_and(|old| feed < old)
        {
            return LiveCatchUp::Scalar;
        }
        let span = if let Some((start, end)) = region {
            if frame < start || frame >= end {
                return LiveCatchUp::Scalar;
            }
            remaining.min(end - frame).min(end - feed)
        } else {
            remaining.min(u64::MAX - feed).min(u64::MAX - frame)
        };
        if span < 512 || !self.can_parallel_catch_up(renderer) {
            return LiveCatchUp::Scalar;
        }
        self.ensure_pool(renderer, 0);
        let Some(pool) = &mut self.parallel else {
            return LiveCatchUp::Scalar;
        };
        if cancelled() {
            return LiveCatchUp::Cancelled;
        }
        let frames = span.min(pool.block());
        match pool.process(renderer, feed..feed + frames, true, true, &mut cancelled) {
            Ok(true) => LiveCatchUp::Advanced(frames),
            Ok(false) => LiveCatchUp::Cancelled,
            Err(()) => {
                self.disable_pool();
                LiveCatchUp::Restart
            }
        }
    }

    fn ensure_pool(&mut self, renderer: &Renderer, prefix_remaining: u64) {
        if self.parallel.is_none() {
            let available = PREPARATION_BYTES
                .saturating_sub(self.renderer_memory.owned_bytes().saturating_mul(4));
            let width = if self.mode == PreparationMode::Auto
                && prefix_remaining < u64::from(renderer.plan.project.sample_rate_hz)
            {
                2
            } else {
                self.prefix_width
            };
            self.parallel = ParallelTracks::new(renderer, available, width);
            if width > 2 && self.parallel.is_none() {
                self.parallel = ParallelTracks::new(renderer, available, 2);
            }
            self.parallel_unavailable = self.parallel.is_none();
            self.configure();
            self.trim_checkpoints();
        }
    }

    fn disable_pool(&mut self) {
        self.parallel = None;
        self.parallel_unavailable = true;
        self.configure();
    }

    /// Check the prepared append again after Beat lowering. A new effect ID
    /// can change generated IDs, so logical edit classification alone is insufficient.
    pub fn matches_predecessor(&self, plan: &RenderPlan) -> bool {
        self.live
            && !self.checkpoints.is_empty()
            && self.base.plan.same_checkpoint_plan(plan, |_| {})
            && self.base.plan.external.offline == plan.external.offline
            && self.base.plan.external.publish == plan.external.publish
    }

    fn append_track(&self, next: &RenderPlan) -> Option<usize> {
        use super::MidiOutputSaturatorEdit;
        let Some(MidiOutputSaturatorEdit::Append(_)) = self.base.plan.midi_output_edit(next) else {
            return None;
        };
        let index = self
            .base
            .plan
            .project
            .tracks
            .iter()
            .zip(&next.project.tracks)
            .position(|(before, after)| before != after)?;
        let before = &self.base.plan.project.tracks[index]
            .instrument
            .as_ref()?
            .main;
        (next.project.tracks[index].group_id.is_none()
            && self.base.plan.same_checkpoint_plan(next, |project| {
                let output = &mut project.tracks[index].instrument.as_mut().unwrap().main;
                output.effects.pop();
                output.component_order.clone_from(&before.component_order);
            }))
        .then_some(index)
    }

    pub fn can_retain_for_append(&self, next: &RenderPlan) -> bool {
        self.live
            && !self.checkpoints.is_empty()
            && next.project.tracks.len() > 1
            && self.append_track(next).is_some()
    }

    /// Take one donor and retire the predecessor cache before allocating the new cache.
    fn take_append_checkpoint(
        mut self,
        next: &Renderer,
        state: TransportState,
        profile: CacheProfile,
    ) -> Option<AppendCheckpoint> {
        if !state.playing
            || state.paused
            || !self.live
            || profile == CacheProfile::Light
            || !Self::independent_resident(&self.base)
            || !Self::independent_resident(next)
            || !next.plan.project.master.effects.is_empty()
            || !next.alignment.captured_sends.is_empty()
            || next
                .plan
                .project
                .all_effects()
                .any(|effect| matches!(effect.unit, daw_core::EffectSettings::Missing { .. }))
        {
            return None;
        }
        let edited = self.append_track(&next.plan)?;
        let old = &self.base.alignment;
        let new = &next.alignment;
        let mut repair = 1;
        for (index, track) in next.plan.project.tracks.iter().enumerate() {
            if index == edited {
                continue;
            }
            if old.input_frames[index] != new.input_frames[index]
                || old.node_frames[index] != new.node_frames[index]
            {
                return None;
            }
            let old_delay = old.tracks[index].frames();
            let new_delay = new.tracks[index].frames();
            if old_delay != new_delay {
                if track.group_id.is_some() {
                    return None;
                }
                repair = repair.max(new_delay as u64 + 1);
            }
        }
        let donor_bytes = self.renderer_memory.owned_bytes();
        if donor_bytes > profile.policy().checkpoint_bytes
            || donor_bytes.saturating_add(next.memory_usage().owned_bytes().saturating_mul(4))
                > PREPARATION_BYTES
        {
            return None;
        }
        let (index, _) = self
            .checkpoints
            .iter()
            .enumerate()
            .filter(|(_, (frame, _))| {
                *frame >= GRAIN && frame.saturating_add(repair) <= state.frame
            })
            .max_by_key(|(_, (frame, _))| *frame)?;
        let (frame, renderer) = self.checkpoints.swap_remove_back(index)?;
        Some(AppendCheckpoint {
            renderer,
            frame,
            edited,
            repair,
        })
    }

    /// Reconstruct the changed root from reset, then resume ordinary replay
    /// once every donated delay edge contains the new graph's exact history.
    fn prepare_append(
        &mut self,
        state: TransportState,
        checkpoint: AppendCheckpoint,
        mut cancelled: impl FnMut() -> bool,
    ) -> Option<Renderer> {
        let AppendCheckpoint {
            renderer: mut donor,
            frame,
            edited,
            repair,
        } = checkpoint;
        let mut renderer = self.base.snapshot()?;
        let block = u64::from(renderer.plan.project.buffer_size_frames.max(1));
        let region = renderer.loop_region(true);
        renderer.suspend_analysis(true);
        for at in 0..frame {
            if at.is_multiple_of(block) && cancelled() {
                return None;
            }
            renderer.sample_leaf(edited, at, region, true, false, (false, None));
        }
        for index in 0..renderer.plan.project.tracks.len() {
            if index == edited {
                continue;
            }
            std::mem::swap(
                &mut renderer.audio_tracks[index],
                &mut donor.audio_tracks[index],
            );
            std::mem::swap(&mut renderer.midi[index], &mut donor.midi[index]);
            std::mem::swap(&mut renderer.effects[index], &mut donor.effects[index]);
            std::mem::swap(&mut renderer.gains[index], &mut donor.gains[index]);
            let delay = &mut renderer.alignment.tracks[index];
            if delay.frames() == donor.alignment.tracks[index].frames() {
                std::mem::swap(delay, &mut donor.alignment.tracks[index]);
            } else {
                delay.skip_reset_prefix(frame);
            }
        }
        drop(donor);
        for at in frame..frame + repair {
            if cancelled() {
                return None;
            }
            renderer.offline_frame(at, true, false);
        }
        self.replayed_frames = state.frame;
        self.stats.reused_prefix_frames = frame;
        if !self.replay(&mut renderer, frame + repair, state.frame, &mut cancelled) {
            self.stats.reused_prefix_frames = 0;
            return None;
        }
        Self::finish_preparation(&mut renderer, state);
        Some(renderer)
    }

    /// Prepare a validated append on the worker. Releasing the previous cache
    /// before creating the new one bounds the transfer to one retained snapshot.
    pub fn prepare_with_predecessor(
        next: &Renderer,
        state: TransportState,
        profile: CacheProfile,
        predecessor: Self,
        allow_reuse: bool,
        cancelled: impl FnMut() -> bool,
    ) -> (Self, Option<Renderer>) {
        let checkpoint = if allow_reuse {
            predecessor.take_append_checkpoint(next, state, profile)
        } else {
            drop(predecessor);
            None
        };
        let mut cache = Self::with_profile(next.plan.clone(), profile);
        let renderer = match checkpoint {
            Some(checkpoint) => cache.prepare_append(state, checkpoint, cancelled),
            None => cache.prepare(state, cancelled),
        };
        (cache, renderer)
    }

    fn start(&self, frame: u64) -> (u64, Renderer) {
        if self.base.hosted.is_some() {
            return (0, Renderer::new(self.base.plan.clone()));
        }
        self.checkpoints
            .iter()
            .filter(|(at, _)| *at <= frame)
            .max_by_key(|(at, _)| *at)
            .map_or_else(
                || (0, self.base.snapshot().expect("built-in cache snapshot")),
                |(at, r)| (*at, r.snapshot().expect("built-in checkpoint")),
            )
    }
    fn replay(
        &mut self,
        renderer: &mut Renderer,
        from: u64,
        to: u64,
        cancelled: &mut impl FnMut() -> bool,
    ) -> bool {
        renderer.suspend_analysis(true);
        let completed = self.replay_inner(renderer, from, to, cancelled);
        renderer.suspend_analysis(false);
        completed
    }
    fn replay_inner(
        &mut self,
        renderer: &mut Renderer,
        from: u64,
        to: u64,
        cancelled: &mut impl FnMut() -> bool,
    ) -> bool {
        let block = u64::from(renderer.plan.project.buffer_size_frames.max(1));
        let mut frame = from;
        while frame < to {
            if cancelled() {
                return false;
            }
            let parallel = self.use_parallel(to - frame);
            let span = if parallel {
                block.max(GRAIN)
            } else {
                block - frame % block
            };
            let until_checkpoint = if self.checkpoint_limit > 0 {
                self.interval - frame % self.interval
            } else {
                u64::MAX
            };
            let end = frame.saturating_add(span.min(until_checkpoint)).min(to);
            if self.use_parallel(end - frame) {
                self.ensure_pool(renderer, to - frame);
            }
            if self.use_parallel(end - frame)
                && let Some(pool) = &mut self.parallel
            {
                match pool.process(renderer, frame..end, self.live, false, cancelled) {
                    Ok(true) => self.stats.parallel_blocks += 1,
                    Ok(false) => return false,
                    Err(()) => {
                        // No partial track state can escape. Reconstruct from a complete
                        // snapshot with the reference path if a preparation worker fails.
                        self.disable_pool();
                        let (restart, fresh) = self.start(frame);
                        if restart < self.stats.reused_prefix_frames {
                            self.stats.reused_prefix_frames = 0;
                        }
                        *renderer = fresh;
                        return self.replay(renderer, restart, to, cancelled);
                    }
                }
            } else {
                self.stats.serial_blocks += 1;
                for sample_frame in frame..end {
                    if sample_frame.is_multiple_of(block) && cancelled() {
                        return false;
                    }
                    renderer.offline_frame(sample_frame, self.live, false);
                }
            }
            if self.checkpoint_limit > 0
                && end.is_multiple_of(self.interval)
                && !self.checkpoints.iter().any(|(at, _)| *at == end)
            {
                if self.checkpoints.len() == self.checkpoint_limit {
                    self.checkpoints.pop_front();
                }
                self.checkpoints
                    .push_back((end, renderer.snapshot().expect("built-in checkpoint")));
            }
            frame = end;
        }
        !cancelled()
    }
    /// Reuse only complete snapshots. Cancelled work cannot publish a partial renderer.
    pub fn prepare(
        &mut self,
        state: TransportState,
        mut cancelled: impl FnMut() -> bool,
    ) -> Option<Renderer> {
        self.stats.reused_prefix_frames = 0;
        self.replayed_frames = 0;
        if self.base.hosted.is_some() {
            let mut renderer = Renderer::try_new(self.base.plan.clone()).ok()?;
            return renderer
                .prepare_hosted_transport(state, &mut cancelled)
                .then_some(renderer);
        }
        let live = state.playing || state.paused;
        if self.live != live {
            self.live = live;
            self.checkpoints.clear();
            self.warming = None;
            self.covered_frame = 0;
        }
        if !self.history {
            let mut renderer = self.base.snapshot().expect("built-in cache snapshot");
            return renderer
                .prepare_transport_cancellable(state, cancelled)
                .then_some(renderer);
        }
        let (from, mut renderer) = self.start(state.frame);
        self.replayed_frames = state.frame - from;
        if !self.replay(&mut renderer, from, state.frame, &mut cancelled) {
            return None;
        }
        Self::finish_preparation(&mut renderer, state);
        Some(renderer)
    }
    fn finish_preparation(renderer: &mut Renderer, state: TransportState) {
        renderer.playhead = state.frame;
        renderer.playing = state.playing;
        renderer.paused = state.paused;
        renderer.playback_start = state.playback_start;
        renderer.prime_latency(state.playing || state.paused, false);
    }
    pub fn memory_usage(&self) -> TransportCacheMemory {
        TransportCacheMemory {
            renderer: self.renderer_memory,
            checkpoint_bytes: self
                .renderer_memory
                .owned_bytes()
                .saturating_mul(self.checkpoints.len() as u64)
                .saturating_add(
                    self.checkpoints.capacity() as u64
                        * std::mem::size_of::<(u64, Renderer)>() as u64,
                ),
            checkpoint_count: self.checkpoints.len(),
            checkpoint_limit: self.checkpoint_limit,
            warming_bytes: if self.warming.is_some() {
                self.renderer_memory.owned_bytes()
            } else {
                0
            },
            covered_frame: self.covered_frame,
            replayed_frames: self.replayed_frames,
            parallel_bytes: self.parallel.as_ref().map_or(0, |p| p.bytes()),
        }
    }
    pub fn can_warm(&self) -> bool {
        self.history && self.checkpoint_limit > 0 && self.covered_frame < self.base.end_frame
    }
    /// Optional work advances one exact cursor through the arrangement. Yield by
    /// wall time and at request boundaries; completed checkpoints remain reusable.
    pub fn warm_step(&mut self, budget: std::time::Duration, mut cancelled: impl FnMut() -> bool) {
        if !self.can_warm() || cancelled() {
            return;
        }
        let (mut frame, mut renderer) = self
            .warming
            .take()
            .unwrap_or_else(|| self.start(self.covered_frame));
        let started = std::time::Instant::now();
        let block = u64::from(self.base.plan.project.buffer_size_frames.max(1));
        while frame < self.base.end_frame && started.elapsed() < budget && !cancelled() {
            let parallel = self.use_parallel(self.base.end_frame - frame);
            let span = if parallel { block.max(GRAIN) } else { block };
            let end = frame.saturating_add(span).min(self.base.end_frame);
            let complete = if parallel {
                self.replay(&mut renderer, frame, end, &mut cancelled)
            } else {
                self.replay(&mut renderer, frame, end, &mut || false)
            };
            if !complete {
                self.covered_frame = frame;
                return;
            }
            frame = end;
        }
        self.covered_frame = frame;
        if frame < self.base.end_frame {
            self.warming = Some((frame, renderer));
        }
    }
    pub fn release_optional_memory(&mut self) {
        self.parallel = None;
        self.checkpoints.clear();
        self.checkpoints.shrink_to_fit();
        self.warming = None;
        self.covered_frame = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn prepared_empty_transport_keeps_play_intent_with_and_without_history() {
        for history in [false, true] {
            let mut p = crate::tests::plan();
            p.project.tracks.clear();
            let mut cache = TransportCache::new(p);
            cache.history = history;
            let mut renderer = cache
                .prepare(
                    TransportState {
                        frame: 1000,
                        playing: true,
                        paused: false,
                        playback_start: Some(1000),
                    },
                    || false,
                )
                .unwrap();
            assert!(renderer.playing);
            for _ in 0..256 {
                assert_eq!(renderer.next_sample(), [0.0; 2]);
            }
            assert_eq!(renderer.playhead, 1256);
            renderer.stop();
            assert_eq!(renderer.playhead, 1000);
        }
    }

    #[test]
    fn failed_track_worker_reconstructs_from_complete_history_with_serial_fallback() {
        use daw_core::*;
        let mut project = Project::default();
        for _ in 0..2 {
            let track_id = project.add_midi_track().unwrap();
            let track = project.tracks.last_mut().unwrap();
            track.instrument = Some(OscillatorSettings::default().into());
            let instrument = track.instrument.as_mut().unwrap();
            let lfo = LfoInstance::default();
            let mut route = Modulation::new(ModulationParameter::EnvelopeAttack);
            route.source = Some(ModulationSourceId {
                layer: instrument.main.id,
                unit: lfo.id,
            });
            route.amount = 1.0;
            instrument.main.lfos.push(lfo);
            instrument.layers[0].envelopes[0].modulations.push(route);
            let clip_id = project.add_midi_pattern(track_id, 0).unwrap();
            project
                .edit(Edit::ReplaceMidiPattern {
                    clip_id,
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
        }
        let plan = RenderPlan {
            external: Default::default(),
            beat_tracks: Default::default(),
            project,
            audio: Default::default(),
            sampler_audio: Default::default(),
            stretched_audio: Default::default(),
        };
        for during_catchup in [false, true] {
            let mut cache = TransportCache::with_mode(
                plan.clone(),
                CacheProfile::Responsive,
                PreparationMode::Parallel,
            );
            let state = TransportState {
                frame: 4096,
                playing: true,
                ..Default::default()
            };
            let mut candidate = cache.prepare(state, || false).unwrap();
            cache.parallel.as_mut().unwrap().disconnect_worker();
            let state = if during_catchup {
                assert!(matches!(
                    cache.catch_up_tile(&mut candidate, 2048, || false),
                    LiveCatchUp::Restart
                ));
                assert!(!cache.can_parallel_catch_up(&candidate));
                state
            } else {
                TransportState {
                    frame: 9000,
                    ..state
                }
            };
            let mut recovered = cache.prepare(state, || false).unwrap();
            let mut reference = Renderer::new(plan.clone());
            reference.prepare_transport(state);
            for _ in 0..512 {
                assert_eq!(
                    recovered.next_sample().map(f32::to_bits),
                    reference.next_sample().map(f32::to_bits)
                );
            }
            assert!(cache.parallel_unavailable);
            assert_eq!(cache.preparation_stats().workers, 0);
        }
    }

    #[test]
    fn profile_changes_keep_valid_snapshots_and_trim_to_the_new_budget() {
        let plan = RenderPlan {
            external: Default::default(),
            beat_tracks: Default::default(),
            project: Default::default(),
            audio: Default::default(),
            sampler_audio: Default::default(),
            stretched_audio: Default::default(),
        };
        let mut cache = TransportCache::with_profile(plan, CacheProfile::Responsive);
        cache.interval = 32;
        let mut renderer = cache.base.snapshot().expect("built-in test snapshot");
        assert!(cache.replay(&mut renderer, 0, 4096, &mut || false));
        assert_eq!(cache.checkpoints.len(), 128);
        let frames: Vec<_> = cache.checkpoints.iter().map(|(at, _)| *at).collect();
        cache.set_profile(CacheProfile::Light);
        assert_eq!(cache.checkpoints.len(), 32);
        assert!(
            cache.memory_usage().checkpoint_bytes <= CacheProfile::Light.policy().checkpoint_bytes
        );
        assert!(cache.checkpoints.iter().all(|(at, _)| frames.contains(at)));
        assert_eq!(cache.start(4096).0, 4096);
        let retained: Vec<_> = cache.checkpoints.iter().map(|(at, _)| *at).collect();
        cache.covered_frame = 4096;
        cache.set_profile(CacheProfile::Responsive);
        assert_eq!(cache.covered_frame, 0);
        assert_eq!(
            cache
                .checkpoints
                .iter()
                .map(|(at, _)| *at)
                .collect::<Vec<_>>(),
            retained
        );
    }

    #[test]
    fn profiles_reduce_slots_for_large_renderers_instead_of_exceeding_byte_limits() {
        for profile in CacheProfile::ALL {
            let project = daw_core::Project {
                name: "x".repeat(4 * 1024 * 1024),
                ..Default::default()
            };
            let cache = TransportCache::with_profile(
                RenderPlan {
                    external: Default::default(),
                    beat_tracks: Default::default(),
                    project,
                    audio: Default::default(),
                    sampler_audio: Default::default(),
                    stretched_audio: Default::default(),
                },
                profile,
            );
            assert!(cache.checkpoint_limit < profile.policy().max_checkpoints);
            assert!(
                cache.renderer_memory.owned_bytes() * cache.checkpoint_limit as u64
                    <= profile.policy().checkpoint_bytes
            );
        }
    }

    #[test]
    fn checkpoint_byte_policy_reserves_working_renderers_and_releases_optional_owners() {
        let mut project = daw_core::Project::default();
        let track = project.add_midi_track().unwrap();
        project.add_midi_pattern(track, 0).unwrap();
        let plan = RenderPlan {
            external: Default::default(),
            beat_tracks: Default::default(),
            project,
            audio: Default::default(),
            sampler_audio: Default::default(),
            stretched_audio: Default::default(),
        };
        let mut cache = TransportCache::new(plan);
        cache.checkpoint_limit = 2;
        cache.interval = 1;
        let mut renderer = cache.base.snapshot().expect("built-in test snapshot");
        assert!(cache.replay(&mut renderer, 0, 10, &mut || false));
        assert_eq!(cache.memory_usage().checkpoint_count, 2);
        assert!(
            cache.memory_usage().checkpoint_bytes
                <= CacheProfile::Balanced.policy().checkpoint_bytes
        );
        cache.release_optional_memory();
        assert_eq!(cache.memory_usage().checkpoint_bytes, 0);
        assert_eq!(cache.memory_usage().warming_bytes, 0);
        assert_eq!(cache.start(10).0, 0);
    }

    #[test]
    fn idle_warming_cancels_at_a_block_and_resumes_from_complete_history() {
        let plan = RenderPlan {
            external: Default::default(),
            beat_tracks: Default::default(),
            project: Default::default(),
            audio: Default::default(),
            sampler_audio: Default::default(),
            stretched_audio: Default::default(),
        };
        let mut cache = TransportCache::new(plan);
        cache.history = true;
        cache.base.end_frame = 2048;
        cache.interval = 512;
        let mut checks = 0;
        cache.warm_step(std::time::Duration::from_secs(1), || {
            checks += 1;
            checks > 2
        });
        assert_eq!(cache.covered_frame, 512);
        assert_eq!(cache.start(512).0, 512);
        cache.warm_step(std::time::Duration::from_secs(1), || false);
        assert_eq!(cache.covered_frame, 2048);
        assert!(!cache.can_warm());
        assert_eq!(cache.memory_usage().warming_bytes, 0);
        assert_eq!(cache.start(2048).0, 2048);
    }

    #[test]
    fn checkpoints_are_bounded_and_cancelled_warming_keeps_completed_states() {
        let plan = RenderPlan {
            external: Default::default(),
            beat_tracks: Default::default(),
            project: Default::default(),
            audio: Default::default(),
            sampler_audio: Default::default(),
            stretched_audio: Default::default(),
        };
        let mut cache = TransportCache::new(plan);
        // A one-frame spacing stresses eviction without a long DSP fixture.
        cache.interval = 1;
        let mut renderer = cache.base.snapshot().expect("built-in test snapshot");
        assert!(cache.replay(&mut renderer, 0, 100, &mut || false));
        assert_eq!(
            cache.checkpoints.len(),
            CacheProfile::Balanced.policy().max_checkpoints
        );
        assert_eq!(cache.start(80).0, 80);
        assert_eq!(cache.start(10).0, 0);
        let before = cache.checkpoints.len();
        assert!(!cache.replay(&mut renderer, 512, 1024, &mut || true));
        assert_eq!(cache.checkpoints.len(), before);
        assert_eq!(cache.start(100).0, 100);
    }
}
