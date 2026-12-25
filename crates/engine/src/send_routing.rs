//! Prepared auxiliary edges. IDs are resolved and delay storage allocated by workers.
use super::*;
use daw_core::{SendTap, TrackKind};
use daw_unit_core::ModulationRamp as Ramp;

#[derive(Clone)]
struct SourceMix {
    values: [Ramp; 8],
    current: [f32; 8],
}
impl SourceMix {
    fn new(t: &daw_core::Track) -> Self {
        let current = Self::targets(t);
        Self {
            values: current.map(Ramp::new),
            current,
        }
    }
    fn targets(t: &daw_core::Track) -> [f32; 8] {
        let gain = if t.gain_db <= daw_core::SILENT_GAIN_DB {
            0.0
        } else {
            linear_gain(t.gain_db)
        };
        let [mono, stereo] = super::track_processing::track_pan_coefficients(t);
        [
            mono[0],
            mono[1],
            stereo[0],
            stereo[1],
            mono[0] * gain,
            mono[1] * gain,
            stereo[0] * gain,
            stereo[1] * gain,
        ]
    }
    fn advance(&mut self, live: bool) {
        self.current = self
            .values
            .each_mut()
            .map(|r| if live { r.next_value() } else { r.target() });
    }
}
pub(super) struct SendTargets {
    sources: Vec<[f32; 8]>,
    edges: Vec<(f32, f32)>,
}
impl SendTargets {
    pub(super) fn new(project: &Project) -> Self {
        let audible = project.track_send_audible();
        Self {
            sources: project.tracks.iter().map(SourceMix::targets).collect(),
            edges: project
                .tracks
                .iter()
                .zip(audible)
                .flat_map(|(track, audible)| {
                    track
                        .sends
                        .iter()
                        .map(move |send| edge_targets(send, audible))
                })
                .collect(),
        }
    }
    pub(super) fn len(&self) -> usize {
        self.sources.len() + self.edges.len()
    }
    pub(super) fn heap_bytes(&self) -> u64 {
        daw_unit_core::memory::vec_bytes(&self.sources)
            + daw_unit_core::memory::vec_bytes(&self.edges)
    }
}
fn edge_targets(send: &daw_core::TrackSend, audible: bool) -> (f32, f32) {
    let gain = if send.enabled && audible && send.gain_db > daw_core::SILENT_GAIN_DB {
        linear_gain(send.gain_db)
    } else {
        0.0
    };
    (gain, f32::from(send.tap == SendTap::PostFader))
}
#[derive(Clone)]
struct Edge {
    source: usize,
    delay: latency::Delay,
    pre_delay: latency::Delay,
    level: Ramp,
    post: Ramp,
}
#[derive(Clone)]
struct CapturedSend {
    source: usize,
    tap: super::captured_taps::Tap,
    audible: Ramp,
}
#[derive(Clone)]
pub(super) struct Sends {
    sources: Vec<SourceMix>,
    edges: Vec<Edge>,
    incoming: Vec<Vec<usize>>,
    frames: u32,
    captured: Vec<Vec<CapturedSend>>,
    pre_taps: Vec<Option<super::captured_taps::Tap>>,
}
impl Sends {
    pub(super) fn apply_targets(&mut self, targets: &SendTargets) {
        for (source, values) in self.sources.iter_mut().zip(&targets.sources) {
            for (ramp, target) in source.values.iter_mut().zip(*values) {
                ramp.set(target, self.frames);
            }
        }
        for (edge, &(level, post)) in self.edges.iter_mut().zip(&targets.edges) {
            edge.level.set(level, self.frames);
            edge.post.set(post, self.frames);
        }
    }
    pub fn new(plan: &RenderPlan, alignment: &latency::Alignment) -> Self {
        Self::prepare(
            plan,
            alignment,
            &alignment.send_delays,
            &alignment.captured_sends,
            None,
        )
    }

    pub(super) fn prepare(
        plan: &RenderPlan,
        alignment: &latency::Alignment,
        direct: &[(Id, usize, usize, u64)],
        captured: &[(usize, usize)],
        capture_clock: Option<u64>,
    ) -> Self {
        let project = &plan.project;
        let audible = project.track_send_audible();
        let mut has_direct = vec![false; project.tracks.len()];
        for &(_, source, _, _) in direct {
            has_direct[source] = true;
        }
        let mut sends = Self {
            captured: vec![Vec::new(); project.tracks.len()],
            pre_taps: project
                .tracks
                .iter()
                .enumerate()
                .map(|(i, t)| {
                    if !has_direct[i] {
                        None
                    } else {
                        super::captured_taps::Tap::new(
                            plan,
                            t,
                            |r| Some(r.pre_send_asset),
                            alignment.node_frames[i],
                            0,
                        )
                    }
                })
                .collect(),
            sources: if direct.is_empty() && captured.is_empty() {
                Vec::new()
            } else {
                project.tracks.iter().map(SourceMix::new).collect()
            },
            edges: Vec::new(),
            incoming: vec![vec![]; project.tracks.len()],
            frames: (project.sample_rate_hz / 200).max(1),
        };
        for &(id, source, destination, delay) in direct {
            let delay = capture_clock.map_or(delay, |clock| clock - alignment.node_frames[source]);
            let s = project.tracks[source]
                .sends
                .iter()
                .find(|s| s.id == id)
                .unwrap();
            let (level, post) = edge_targets(s, audible[source]);
            let i = sends.edges.len();
            sends.incoming[destination].push(i);
            sends.edges.push(Edge {
                source,
                delay: latency::Delay::new(id, delay),
                pre_delay: latency::Delay::new(id, delay),
                level: Ramp::new(level),
                post: Ramp::new(post),
            });
        }
        for &(source, destination) in captured {
            let return_id = project.tracks[destination].id;
            if let Some(tap) = super::captured_taps::Tap::new(
                plan,
                &project.tracks[source],
                |r| {
                    r.return_feeds
                        .iter()
                        .find(|f| f.return_id == return_id)
                        .map(|f| f.asset)
                },
                capture_clock.unwrap_or(alignment.input_frames[destination]),
                0,
            ) {
                sends.captured[destination].push(CapturedSend {
                    source,
                    tap,
                    audible: Ramp::new(f32::from(audible[source])),
                });
            }
        }
        sends
    }
    pub(super) fn taps_mut(&mut self) -> impl Iterator<Item = &mut super::captured_taps::Tap> {
        self.pre_taps
            .iter_mut()
            .flatten()
            .chain(self.captured.iter_mut().flatten().map(|send| &mut send.tap))
    }
    pub(super) fn taps(&self) -> impl Iterator<Item = &super::captured_taps::Tap> {
        self.pre_taps
            .iter()
            .flatten()
            .chain(self.captured.iter().flatten().map(|send| &send.tap))
    }
    pub(super) fn source_count(&self) -> usize {
        self.sources.len()
    }
    pub(super) fn save_current(&self, out: &mut [[f32; 8]]) {
        for (out, source) in out.iter_mut().zip(&self.sources) {
            *out = source.current;
        }
    }
    pub(super) fn load_current(&mut self, values: &[[f32; 8]]) {
        for (source, value) in self.sources.iter_mut().zip(values) {
            source.current = *value;
        }
    }
    pub fn advance(&mut self, live: bool) {
        for s in &mut self.sources {
            s.advance(live);
        }
    }
    pub fn sum(
        &mut self,
        destination: usize,
        raw: &[latency::Sample],
        live: bool,
        frame: u64,
        region: Option<(u64, u64)>,
        realtime: bool,
    ) -> [f32; 2] {
        let mut sum = [0.0; 2];
        for &i in &self.incoming[destination] {
            let edge = &mut self.edges[i];
            let (sample, mono) = edge.delay.tick(raw[edge.source]);
            let gain = if live {
                edge.level.next_value()
            } else {
                edge.level.target()
            };
            let post = if live {
                edge.post.next_value()
            } else {
                edge.post.target()
            };
            let values = self.sources[edge.source].current;
            let pre = self.pre_taps[edge.source].as_mut().and_then(|tap| {
                let value = edge.pre_delay.tick(tap.sample(frame, region, realtime)).0;
                let clock = latency::delayed_frame(frame, edge.pre_delay.frames() as u64, region);
                tap.active_at(clock, region).then_some(value)
            });
            let base = if mono { 0 } else { 2 };
            for ch in 0..2 {
                // Captured pre-send audio already includes the original pan, but
                // never its fader. Keep the output track's new pan/level live.
                let pre = pre.map_or(sample[ch] * values[base + ch], |v| v[ch] * values[2 + ch]);
                sum[ch] += (pre * (1.0 - post) + sample[ch] * values[base + 4 + ch] * post) * gain;
            }
        }
        for send in &mut self.captured[destination] {
            let sample = send.tap.sample(frame, region, realtime).0;
            let gate = if live {
                send.audible.next_value()
            } else {
                send.audible.target()
            };
            let values = self.sources[send.source].current;
            for ch in 0..2 {
                sum[ch] += sample[ch] * values[6 + ch] * gate;
            }
        }
        sum
    }
    /// Called only after Alignment has verified identical ordered nodes and edges.
    /// Route identity resolution stays on workers; inheritance uses dense indices.
    pub fn inherit(&mut self, old: &mut Self) {
        for (source, old_source) in self.sources.iter_mut().zip(&old.sources) {
            for (r, previous) in source.values.iter_mut().zip(old_source.values) {
                let target = r.target();
                *r = previous;
                r.set(target, self.frames);
            }
        }
        for (edge, previous) in self.edges.iter_mut().zip(&mut old.edges) {
            let target = edge.level.target();
            let post = edge.post.target();
            std::mem::swap(&mut edge.delay, &mut previous.delay);
            std::mem::swap(&mut edge.pre_delay, &mut previous.pre_delay);
            edge.level = previous.level;
            edge.post = previous.post;
            edge.level.set(target, self.frames);
            edge.post.set(post, self.frames);
        }
        for (next, old) in self
            .captured
            .iter_mut()
            .flatten()
            .zip(old.captured.iter().flatten())
        {
            let target = next.audible.target();
            next.audible = old.audible;
            next.audible.set(target, self.frames);
        }
    }
    pub fn reset(&mut self) {
        for e in &mut self.edges {
            e.delay.reset();
            e.pre_delay.reset();
            e.level.reset();
            e.post.reset();
        }
        for send in self.captured.iter_mut().flatten() {
            send.audible.reset();
        }
        for s in &mut self.sources {
            for r in &mut s.values {
                r.reset();
            }
        }
    }
    pub fn heap_bytes(&self) -> u64 {
        use daw_unit_core::memory::vec_bytes;
        vec_bytes(&self.pre_taps)
            + vec_bytes(&self.captured)
            + self.captured.iter().map(vec_bytes).sum::<u64>()
            + self.taps().map(|tap| tap.heap_bytes()).sum::<u64>()
            + vec_bytes(&self.sources)
            + vec_bytes(&self.edges)
            + vec_bytes(&self.incoming)
            + self.incoming.iter().map(vec_bytes).sum::<u64>()
            + self
                .edges
                .iter()
                .map(|e| e.delay.heap_bytes() + e.pre_delay.heap_bytes())
                .sum::<u64>()
    }
}

pub(super) fn is_bus(kind: TrackKind) -> bool {
    matches!(kind, TrackKind::Group | TrackKind::Return)
}
