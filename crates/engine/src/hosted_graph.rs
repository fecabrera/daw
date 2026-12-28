//! Shared live/offline block graph. Source scheduling and provider publication
//! remain in the existing runtime. Foreign DSP has one exclusive block owner.
use super::{
    Renderer,
    hosted_block::{Chain, Controls, Node, Taps},
    latency,
};
use daw_core::{Id, TrackKind};
use daw_plugin_host::{NativeEvent, NativeTransport, Result};

#[derive(Clone, Copy)]
struct Note {
    identity: Id,
    generation: u64,
    key: u8,
    id: i32,
}
struct Notes {
    previous: Vec<Option<Note>>,
    next: i32,
}
impl Notes {
    fn new(capacity: usize) -> Self {
        Self {
            previous: vec![None; capacity],
            next: 0,
        }
    }
    fn capture(&mut self, runtime: &super::midi::MidiTrackRuntime, node: &mut Node, offset: usize) {
        for (slot, (current, key, velocity, generation)) in runtime.block_notes().enumerate() {
            let Some(previous) = self.previous.get_mut(slot) else {
                node.native.fail();
                return;
            };
            if previous.is_some_and(|p| {
                Some(p.identity) == current && p.key == key && p.generation == generation
            }) {
                continue;
            }
            if let Some(old) = previous.take() {
                node.native.note(NativeEvent::Note {
                    offset: offset as u32,
                    on: false,
                    id: old.id,
                    channel: 0,
                    key: i16::from(old.key),
                    velocity: 0.0,
                });
            }
            if let Some(identity) = current {
                let id = self.next;
                self.next = self.next.wrapping_add(1) & i32::MAX;
                *previous = Some(Note {
                    identity,
                    key,
                    id,
                    generation,
                });
                node.native.note(NativeEvent::Note {
                    offset: offset as u32,
                    on: true,
                    id,
                    channel: 0,
                    key: i16::from(key),
                    velocity: f64::from(velocity),
                });
            }
        }
    }
}
struct Source {
    node: Node,
    notes: Notes,
    fade: latency::Delay,
}
struct Layer {
    source: Option<Source>,
    chain: Chain,
    samples: Vec<[f32; 2]>,
}
struct Instrument {
    layers: Vec<Layer>,
    main: Chain,
    gains: Vec<[f32; 2]>,
    fades: Vec<f32>,
}
struct Track {
    chain: Chain,
    instrument: Option<Instrument>,
    samples: Vec<[f32; 2]>,
    mono: Vec<bool>,
    controls: Controls,
}
pub(super) struct HostedGraph {
    tracks: Vec<Track>,
    master: Chain,
    master_controls: Controls,
    taps: Taps,
    capture_taps: Option<Taps>,
    order: Vec<usize>,
    roots: Vec<usize>,
    send_values: Vec<Vec<[f32; 8]>>,
    pub output: Vec<[f32; 2]>,
    pub consumed: usize,
    pub count: usize,
    // Describes the arrangement block even while the monitor block is swapped in.
    pub latency_padding: bool,
    // Monitoring must not consume already-evaluated arrangement samples during pause.
    monitor_output: Vec<[f32; 2]>,
    input_frames: Vec<super::live_audio::InputFrame>,
    monitor_consumed: usize,
    monitor_count: usize,
    pub quantum: usize,
    pub primed: bool,
    pub evaluated: bool,
    active: bool,
    pub clock_delays: Vec<u64>,
    capture: Option<Vec<Vec<Vec<daw_unit_core::ModulationValue>>>>,
    capture_override: bool,
}
impl HostedGraph {
    pub fn prepare(
        renderer: &mut Renderer,
        bank: &mut super::hosted_node::NativeBank,
    ) -> Result<Self> {
        let plan = &renderer.plan;
        let maximum = plan.project.buffer_size_frames as usize;
        let alignment = &renderer.alignment;
        let mut tracks = Vec::new();
        let mut quantum = maximum;
        for (index, track) in plan.project.tracks.iter().enumerate() {
            let instrument_delay = track.instrument.as_ref().map_or(0, |i| {
                super::layer_effects::latency(i, plan.project.sample_rate_hz)
            });
            let chain = Chain::prepare(
                &track.effects,
                plan,
                alignment,
                Some(index),
                instrument_delay,
                bank,
            )?;
            quantum = quantum.min(chain.quantum(maximum));
            let needed = track
                .effects
                .iter()
                .flat_map(|e| e.unit.modulations())
                .chain(track.instrument.iter().flat_map(|i| {
                    i.layers
                        .iter()
                        .flat_map(|l| {
                            l.effects.iter().flat_map(|e| e.unit.modulations()).chain(
                                l.hosted
                                    .iter()
                                    .filter_map(|s| s.settings())
                                    .flat_map(|s| &s.modulations),
                            )
                        })
                        .chain(i.main.effects.iter().flat_map(|e| e.unit.modulations()))
                }))
                .filter_map(|r| r.effective_source())
                .collect();
            let controls = if let Some(runtime) = &renderer.midi[index] {
                Controls::new(runtime.modulation_values(), &needed, maximum)
            } else {
                Controls::new(&renderer.sidechains.values[index], &needed, maximum)
            };
            let instrument = if let (Some(settings), Some(runtime)) =
                (&track.instrument, &mut renderer.midi[index])
            {
                runtime.collect_block_sources(true);
                let mut layers = Vec::new();
                for bus in runtime
                    .layer_effects
                    .iter()
                    .take(runtime.layer_effects.len() - 1)
                {
                    let layer = settings
                        .layers
                        .iter()
                        .find(|l| l.id == bus.id)
                        .expect("prepared layer identity");
                    let source = layer
                        .hosted
                        .as_ref()
                        .and_then(|s| s.settings())
                        .filter(|s| bank.contains_key(&s.id))
                        .map(|s| {
                            Node::prepare(s, plan, alignment, Some(index), 0, bank).map(|node| {
                                Source {
                                    fade: latency::Delay::new(s.id, u64::from(s.latency_frames)),
                                    node,
                                    notes: Notes::new(runtime.block_note_capacity()),
                                }
                            })
                        })
                        .transpose()?;
                    let source_delay = layer
                        .hosted
                        .as_ref()
                        .and_then(|s| s.settings())
                        .map_or(0, |s| u64::from(s.latency_frames));
                    if let Some(source) = &source {
                        quantum = quantum.min(source.node.native.event_quantum());
                    }
                    let chain = Chain::prepare(
                        &layer.effects,
                        plan,
                        alignment,
                        Some(index),
                        source_delay,
                        bank,
                    )?;
                    quantum = quantum.min(chain.quantum(maximum));
                    layers.push(Layer {
                        source,
                        chain,
                        samples: vec![[0.0; 2]; maximum],
                    });
                }
                let main = Chain::prepare(
                    &settings.main.effects,
                    plan,
                    alignment,
                    Some(index),
                    super::layer_effects::parallel_latency(settings, plan.project.sample_rate_hz),
                    bank,
                )?;
                quantum = quantum.min(main.quantum(maximum));
                Some(Instrument {
                    layers,
                    main,
                    gains: vec![[1.0; 2]; maximum],
                    fades: vec![1.0; maximum],
                })
            } else {
                None
            };
            tracks.push(Track {
                chain,
                instrument,
                samples: vec![[0.0; 2]; maximum],
                mono: vec![false; maximum],
                controls,
            });
        }
        let master = Chain::prepare(&plan.project.master.effects, plan, alignment, None, 0, bank)?;
        quantum = quantum.min(master.quantum(maximum));
        let last = plan.project.tracks.len();
        let master_needed = plan
            .project
            .master
            .effects
            .iter()
            .flat_map(|e| e.unit.modulations())
            .filter_map(|r| r.effective_source())
            .collect();
        let mut graph = Self {
            tracks,
            master,
            master_controls: Controls::new(
                &renderer.sidechains.values[last],
                &master_needed,
                maximum,
            ),
            taps: Taps::new(last, maximum),
            capture_taps: None,
            order: plan
                .project
                .sidechain_order()
                .map_err(|e| daw_plugin_host::Error::Invalid(e.to_string()))?,
            roots: plan
                .project
                .tracks
                .iter()
                .enumerate()
                .filter_map(|(i, t)| t.group_id.is_none().then_some(i))
                .collect(),
            send_values: vec![vec![[0.0; 8]; renderer.buses.sends.source_count()]; maximum],
            output: vec![[0.0; 2]; maximum],
            consumed: 0,
            count: 0,
            latency_padding: false,
            monitor_output: vec![[0.0; 2]; maximum],
            input_frames: vec![[0.0; super::live_audio::INPUT_CHANNELS]; maximum],
            monitor_consumed: 0,
            monitor_count: 0,
            quantum,
            primed: false,
            evaluated: false,
            active: false,
            clock_delays: Vec::new(),
            capture: None,
            capture_override: false,
        };
        for track in &mut graph.tracks {
            track.chain.configure_controls(&track.controls);
            if let Some(instrument) = &mut track.instrument {
                instrument.main.configure_controls(&track.controls);
                for layer in &mut instrument.layers {
                    layer.chain.configure_controls(&track.controls);
                    if let Some(source) = &mut layer.source {
                        source.node.configure_controls(&track.controls, 0);
                    }
                }
            }
        }
        graph.master.configure_controls(&graph.master_controls);
        graph.clock_delays = graph
            .nodes_mut()
            .map(|n| n.clock_delay)
            .chain(std::iter::once(0))
            .collect();
        graph.clock_delays.sort_unstable();
        graph.clock_delays.dedup();
        Ok(graph)
    }
    // Bounce owns this bounded worker-only bank. Keep every frame of the reference
    // follower publications so isolation cannot alter external control signals.
    pub fn enable_capture(&mut self, renderer: &Renderer, override_values: bool) {
        self.capture = Some(
            renderer
                .sidechains
                .values
                .iter()
                .map(|v| vec![v.clone(); self.output.len()])
                .collect(),
        );
        self.capture_override = override_values;
        self.capture_taps =
            override_values.then(|| Taps::new(self.tracks.len(), self.output.len()));
    }
    pub fn copy_capture(&mut self, reference: &Self) {
        if let Some(taps) = &mut self.capture_taps {
            taps.clone_from(&reference.taps);
        }
        self.capture
            .as_mut()
            .expect("capture bank")
            .clone_from(reference.capture.as_ref().expect("reference bank"));
    }
    pub fn expose_capture(&self, renderer: &mut Renderer, offset: usize) {
        for index in 0..self.taps.raw.len() {
            renderer.buses.raw[index] = self.taps.raw[index][offset];
            renderer.sidechain_post[index] = self.taps.post[index][offset];
        }
        if let Some(bank) = &self.capture {
            for (values, frames) in renderer.sidechains.values.iter_mut().zip(bank) {
                values.copy_from_slice(&frames[offset]);
            }
        }
    }
    fn capture_controls(
        bank: &mut Option<Vec<Vec<Vec<daw_unit_core::ModulationValue>>>>,
        override_values: bool,
        values: &mut [daw_unit_core::ModulationValue],
        index: usize,
        offset: usize,
    ) {
        if let Some(bank) = bank {
            if override_values {
                values.copy_from_slice(&bank[index][offset]);
            } else {
                bank[index][offset].copy_from_slice(values);
            }
        }
    }
    pub fn heap_bytes(&self) -> u64 {
        use daw_unit_core::memory::vec_bytes;
        let tracks = vec_bytes(&self.tracks)
            + self
                .tracks
                .iter()
                .map(|t| {
                    t.chain.heap_bytes()
                        + t.controls.heap_bytes()
                        + vec_bytes(&t.samples)
                        + vec_bytes(&t.mono)
                        + t.instrument.as_ref().map_or(0, |i| {
                            vec_bytes(&i.layers)
                                + i.main.heap_bytes()
                                + vec_bytes(&i.gains)
                                + vec_bytes(&i.fades)
                                + i.layers
                                    .iter()
                                    .map(|l| {
                                        l.chain.heap_bytes()
                                            + vec_bytes(&l.samples)
                                            + l.source.as_ref().map_or(0, |s| {
                                                s.node.native.heap_bytes()
                                                    + vec_bytes(&s.notes.previous)
                                            })
                                    })
                                    .sum::<u64>()
                        })
                })
                .sum::<u64>();
        tracks
            + self.capture_taps.as_ref().map_or(0, |t| t.heap_bytes())
            + self.master.heap_bytes()
            + self.master_controls.heap_bytes()
            + vec_bytes(&self.output)
            + vec_bytes(&self.monitor_output)
            + vec_bytes(&self.input_frames)
            + vec_bytes(&self.order)
            + vec_bytes(&self.roots)
            + vec_bytes(&self.taps.raw)
            + self.taps.raw.iter().map(vec_bytes).sum::<u64>()
            + vec_bytes(&self.taps.post)
            + self.taps.post.iter().map(vec_bytes).sum::<u64>()
            + vec_bytes(&self.taps.output)
            + self.taps.output.iter().map(vec_bytes).sum::<u64>()
            + vec_bytes(&self.send_values)
            + self.send_values.iter().map(vec_bytes).sum::<u64>()
    }
    fn native(&self) -> impl Iterator<Item = &super::hosted_node::HostedNode> {
        self.nodes().map(|node| &node.native)
    }
    fn nodes(&self) -> impl Iterator<Item = &Node> {
        self.tracks
            .iter()
            .flat_map(|t| {
                t.chain.nodes().chain(t.instrument.iter().flat_map(|i| {
                    i.main.nodes().chain(
                        i.layers
                            .iter()
                            .flat_map(|l| l.chain.nodes().chain(l.source.iter().map(|s| &s.node))),
                    )
                }))
            })
            .chain(self.master.nodes())
    }
    fn native_mut(&mut self) -> impl Iterator<Item = &mut super::hosted_node::HostedNode> {
        self.tracks
            .iter_mut()
            .flat_map(|t| {
                t.chain
                    .native_mut()
                    .chain(t.instrument.iter_mut().flat_map(|i| {
                        i.main.native_mut().chain(i.layers.iter_mut().flat_map(|l| {
                            l.chain
                                .native_mut()
                                .chain(l.source.iter_mut().map(|s| &mut s.node.native))
                        }))
                    }))
            })
            .chain(self.master.native_mut())
    }
    fn nodes_mut(&mut self) -> impl Iterator<Item = &mut Node> {
        self.tracks
            .iter_mut()
            .flat_map(|t| {
                t.chain
                    .nodes_mut()
                    .chain(t.instrument.iter_mut().flat_map(|i| {
                        i.main.nodes_mut().chain(i.layers.iter_mut().flat_map(|l| {
                            l.chain
                                .nodes_mut()
                                .chain(l.source.iter_mut().map(|s| &mut s.node))
                        }))
                    }))
            })
            .chain(self.master.nodes_mut())
    }
    pub fn taps_mut(&mut self) -> impl Iterator<Item = &mut super::captured_taps::Tap> {
        self.nodes_mut().flat_map(|n| n.taps_mut())
    }
    pub fn taps(&self) -> impl Iterator<Item = &super::captured_taps::Tap> {
        self.tracks
            .iter()
            .flat_map(|t| {
                t.chain.taps().chain(t.instrument.iter().flat_map(|i| {
                    i.main.taps().chain(i.layers.iter().flat_map(|l| {
                        l.chain
                            .taps()
                            .chain(l.source.iter().flat_map(|s| s.node.taps()))
                    }))
                }))
            })
            .chain(self.master.taps())
    }
    pub fn compatible(&self, previous: &Self) -> bool {
        self.native().count() == previous.native().count()
            && self
                .native()
                .all(|node| previous.native().any(|old| node.compatible(old)))
    }
    pub fn can_insert(&self, inserted: Id, previous: Option<&Self>) -> bool {
        self.can_insert_group(&[inserted], previous)
    }
    pub fn can_insert_group(&self, inserted: &[Id], previous: Option<&Self>) -> bool {
        inserted
            .iter()
            .all(|id| self.native().any(|node| node.id == *id))
            && self.native().count() == previous.map_or(0, |g| g.native().count()) + inserted.len()
            && self
                .nodes()
                .filter(|node| !inserted.contains(&node.native.id))
                .all(|node| {
                    previous.is_some_and(|graph| {
                        graph.nodes().any(|old| {
                            node.native.compatible(&old.native) && node.can_keep_input_history(old)
                        })
                    })
                })
    }
    pub fn can_remove(&self, removed: Option<Id>, next: Option<&Self>) -> bool {
        let removed_count = usize::from(removed.is_some());
        if removed.is_some_and(|id| !self.native().any(|node| node.id == id))
            || self.native().count() != next.map_or(0, |g| g.native().count()) + removed_count
        {
            return false;
        }
        next.is_none_or(|graph| {
            graph.nodes().all(|node| {
                self.nodes().any(|old| {
                    Some(old.native.id) != removed
                        && node.native.compatible(&old.native)
                        && node.can_keep_input_history(old)
                })
            })
        })
    }
    pub fn inherit_dry_delays(&mut self, previous: &mut Self) {
        self.master.inherit_dry_delays(&mut previous.master);
        for (track, old) in self.tracks.iter_mut().zip(&mut previous.tracks) {
            track.chain.inherit_dry_delays(&mut old.chain);
            if let Some((instrument, old)) = track.instrument.as_mut().zip(old.instrument.as_mut())
            {
                instrument.main.inherit_dry_delays(&mut old.main);
                for (layer, old) in instrument.layers.iter_mut().zip(&mut old.layers) {
                    layer.chain.inherit_dry_delays(&mut old.chain);
                }
            }
        }
    }
    pub fn inherit(&mut self, previous: &mut Self) {
        for node in self.nodes_mut() {
            if let Some(old) = previous
                .nodes_mut()
                .find(|old| node.native.compatible(&old.native))
            {
                node.native.inherit(&mut old.native);
                node.inherit_control_delay(old);
            }
        }
        for source in self
            .tracks
            .iter_mut()
            .filter_map(|t| t.instrument.as_mut())
            .flat_map(|i| &mut i.layers)
            .filter_map(|l| l.source.as_mut())
        {
            if let Some(old) = previous
                .tracks
                .iter_mut()
                .filter_map(|t| t.instrument.as_mut())
                .flat_map(|i| &mut i.layers)
                .filter_map(|l| l.source.as_mut())
                .find(|old| old.node.native.id == source.node.native.id)
            {
                std::mem::swap(&mut source.notes, &mut old.notes);
                std::mem::swap(&mut source.fade, &mut old.fade);
            }
        }
        std::mem::swap(&mut self.output, &mut previous.output);
        self.consumed = previous.consumed;
        self.count = previous.count;
        self.latency_padding = previous.latency_padding;
        std::mem::swap(&mut self.monitor_output, &mut previous.monitor_output);
        self.monitor_consumed = previous.monitor_consumed;
        self.monitor_count = previous.monitor_count;
        self.primed = previous.primed;
    }
    pub fn attach_effect_meter(
        &mut self,
        effect: Id,
        meter: std::sync::Arc<daw_unit_core::BandMeter<3>>,
    ) {
        if let Some(node) = self.native_mut().find(|n| n.effect_id == Some(effect)) {
            node.attach_meter(meter);
        }
    }
    pub fn snapshot(&self, unit: Id, target: Id) -> Option<super::ModulationSnapshot> {
        self.native().find(|n| n.id == unit)?.snapshot(target)
    }
    pub fn fault(&self) -> Option<Id> {
        self.native().find(|n| n.fault()).map(|n| n.id)
    }
    pub fn activate(&mut self) {
        if !self.active {
            for node in self.native_mut() {
                node.native.active.publish(node.native.token);
            }
            self.active = true;
        }
    }
    pub fn invalidate(&mut self) {
        self.count = 0;
        self.consumed = 0;
        self.primed = false;
        self.latency_padding = false;
        self.clear_monitor_output();
    }
    pub fn clear_monitor_output(&mut self) {
        self.monitor_consumed = 0;
        self.monitor_count = 0;
    }
    pub fn swap_monitor_output(&mut self) {
        std::mem::swap(&mut self.output, &mut self.monitor_output);
        std::mem::swap(&mut self.consumed, &mut self.monitor_consumed);
        std::mem::swap(&mut self.count, &mut self.monitor_count);
    }
    pub fn flush(&mut self) {
        for track in &mut self.tracks {
            track.chain.flush();
            if let Some(instrument) = &mut track.instrument {
                instrument.main.flush();
                for layer in &mut instrument.layers {
                    layer.chain.flush();
                    if let Some(source) = &mut layer.source {
                        source.node.native.flush();
                    }
                }
            }
        }
        self.master.flush();
    }
    /// One contiguous graph quantum. The caller splits loop and transport changes.
    #[allow(clippy::too_many_arguments)]
    pub fn render(
        &mut self,
        renderer: &mut Renderer,
        start: u64,
        count: usize,
        live: bool,
        advancing: bool,
        realtime: bool,
        input: Option<&mut dyn super::live_audio::LiveAudioInput>,
    ) {
        let routes = input.map(|input| {
            for frame in &mut self.input_frames[..count] {
                *frame = input.next_frame();
            }
            input.routes()
        });
        self.evaluated = true;
        let region = renderer.loop_region(live && advancing);
        let clock = &renderer.clock;
        let signature = clock.signature_at(start);
        let transport = NativeTransport {
            frame: start,
            quarter: clock.quarter_at(start),
            tempo: f64::from(clock.tempo_at(start)),
            playing: advancing,
            numerator: signature.numerator,
            denominator: signature.denominator,
            loop_quarters: region.map(|(a, b)| (clock.quarter_at(a), clock.quarter_at(b))),
        };
        for values in self.send_values.iter_mut().take(count) {
            renderer.buses.sends.advance(live);
            renderer.buses.sends.save_current(values);
        }
        for &index in &self.order {
            let track = &renderer.plan.project.tracks[index];
            let block = &mut self.tracks[index];
            block.samples[..count].fill([0.0; 2]);
            if let Some(instrument) = &mut block.instrument {
                instrument.fades[..count].fill(0.0);
                instrument.gains[..count].fill([0.0; 2]);
                for layer in &mut instrument.layers {
                    layer.samples[..count].fill([0.0; 2]);
                    if let Some(source) = &mut layer.source {
                        source.node.begin();
                    }
                }
            }
            for offset in 0..count {
                let frame = start.saturating_add(offset as u64);
                for source in 0..self.taps.raw.len() {
                    renderer.buses.raw[source] = self.taps.raw[source][offset];
                    renderer.sidechain_post[source] = self.taps.post[source][offset];
                }
                renderer.sidechains.tick(
                    index,
                    &renderer.buses.raw,
                    &renderer.sidechain_post,
                    frame,
                    region,
                    realtime,
                );
                Self::capture_controls(
                    &mut self.capture,
                    self.capture_override,
                    &mut renderer.sidechains.values[index],
                    index,
                    offset,
                );
                let source_frame =
                    latency::delayed_frame(frame, renderer.alignment.input_frames[index], region);
                let valid = frame >= renderer.alignment.input_frames[index]
                    || region.is_some_and(|(first, _)| frame >= first);
                if let Some(runtime) = &mut renderer.midi[index] {
                    if renderer.sidechains.wrapped(index, source_frame, region) {
                        runtime.wrap_loop();
                    }
                    runtime.publish_sidechains(&renderer.sidechains.values[index]);
                    if valid {
                        if advancing {
                            runtime.sample_in_region(source_frame, region);
                        } else {
                            runtime.sample_live::<false>(source_frame, renderer.paused);
                        }
                    }
                    block.controls.publish(offset, runtime.modulation_values());
                    if let Some(instrument) = &mut block.instrument {
                        if valid {
                            instrument.gains[offset] = runtime.block_output_gain();
                            instrument.fades[offset] = runtime.block_source_fade();
                        }
                        for (layer, sample) in
                            instrument.layers.iter_mut().zip(runtime.block_sources())
                        {
                            if valid {
                                layer.samples[offset] = *sample;
                            }
                            if let Some(source) = &mut layer.source {
                                if valid {
                                    source.notes.capture(runtime, &mut source.node, offset);
                                }
                                source.node.controls(
                                    offset,
                                    &block.controls,
                                    daw_unit_core::ModulationContext {
                                        frame: source_frame,
                                        tempo_bpm: clock.tempo_at(source_frame),
                                        ..Default::default()
                                    },
                                );
                            }
                        }
                    }
                } else {
                    block
                        .controls
                        .publish(offset, &renderer.sidechains.values[index]);
                    if !super::send_routing::is_bus(track.kind) {
                        let mut source = if valid && advancing {
                            renderer.audio_tracks[index].sample(
                                &track.clips,
                                source_frame,
                                realtime,
                            )
                        } else {
                            ([0.0; 2], None)
                        };
                        super::live_audio::mix(
                            track.id,
                            routes.map(|routes| (routes, &self.input_frames[offset])),
                            &mut source,
                        );
                        let (sample, mono) = source;
                        block.samples[offset] = sample;
                        if let Some(mono) = mono {
                            block.mono[offset] = mono;
                        }
                    }
                }
                if super::send_routing::is_bus(track.kind) {
                    renderer.buses.sends.load_current(&self.send_values[offset]);
                    let mut sum = if track.kind == TrackKind::Return {
                        renderer.buses.sends.sum(
                            index,
                            &renderer.buses.raw,
                            live,
                            frame,
                            region,
                            realtime,
                        )
                    } else {
                        [0.0; 2]
                    };
                    for &child in &renderer.buses.children[index] {
                        for (ch, value) in sum.iter_mut().enumerate() {
                            *value += self.taps.output[child][offset][ch];
                        }
                    }
                    block.samples[offset] = sum;
                }
            }
            let content_start =
                latency::delayed_frame(start, renderer.alignment.input_frames[index], region);
            if !super::send_routing::is_bus(track.kind)
                && let (Some(instrument), Some(runtime)) =
                    (&mut block.instrument, &mut renderer.midi[index])
            {
                let regular = instrument.layers.len();
                let parallel = track.instrument.as_ref().map_or(0, |i| {
                    super::layer_effects::parallel_latency(i, renderer.plan.project.sample_rate_hz)
                });
                for (layer, bus) in instrument.layers.iter_mut().zip(&mut runtime.layer_effects) {
                    if let Some(source) = &mut layer.source {
                        layer.samples[..count].fill([0.0; 2]);
                        source.node.inputs(
                            &layer.samples[..count],
                            self.capture_taps.as_ref().unwrap_or(&self.taps),
                            start,
                            region,
                            realtime,
                        );
                        source.node.native.process(
                            &mut layer.samples[..count],
                            NativeTransport {
                                frame: content_start,
                                quarter: clock.quarter_at(content_start),
                                tempo: f64::from(clock.tempo_at(content_start)),
                                numerator: clock.signature_at(content_start).numerator,
                                denominator: clock.signature_at(content_start).denominator,
                                ..transport
                            },
                        );
                        for (sample, fade) in
                            layer.samples.iter_mut().zip(&instrument.fades).take(count)
                        {
                            let fade = source.fade.tick(([*fade; 2], false)).0[0];
                            *sample = sample.map(|v| v * fade);
                            if let Some(meter) = &mut bus.source_output {
                                meter.sample = *sample;
                                if meter.level.is_enabled() {
                                    meter.level.sample_output(*sample);
                                }
                            }
                        }
                    }
                    layer.chain.process(
                        &mut bus.chain,
                        &mut layer.samples[..count],
                        &block.controls,
                        clock,
                        content_start,
                        region,
                        transport,
                        self.capture_taps.as_ref().unwrap_or(&self.taps),
                        realtime,
                    );
                    for offset in 0..count {
                        let sample = bus.delay.tick((layer.samples[offset], false)).0;
                        let sample = bus.mix(sample);
                        bus.meter_sample = sample;
                        for (peak, value) in bus.peak.iter_mut().zip(sample) {
                            *peak = peak.max(value.abs());
                        }
                        for (sum, value) in block.samples[offset].iter_mut().zip(sample) {
                            *sum += value;
                        }
                    }
                }
                let main_bus = &mut runtime.layer_effects[regular];
                instrument.main.process(
                    &mut main_bus.chain,
                    &mut block.samples[..count],
                    &block.controls,
                    clock,
                    content_start,
                    region,
                    transport,
                    self.capture_taps.as_ref().unwrap_or(&self.taps),
                    realtime,
                );
                let _ = parallel; // Main's prepared chain already carries its parallel-stage clock.
                for (sample, gain) in block.samples.iter_mut().zip(&instrument.gains).take(count) {
                    for ch in 0..2 {
                        sample[ch] *= gain[ch];
                        main_bus.peak[ch] = main_bus.peak[ch].max(sample[ch].abs());
                    }
                }
            }
            block.chain.process(
                &mut renderer.effects[index],
                &mut block.samples[..count],
                &block.controls,
                clock,
                content_start,
                region,
                transport,
                self.capture_taps.as_ref().unwrap_or(&self.taps),
                realtime,
            );
            for offset in 0..count {
                let sample = block.samples[offset];
                let mono = block.chain.output_mono(block.mono[offset]);
                self.taps.raw[index][offset] = (sample, mono);

                let (sample, mono) = renderer.alignment.tracks[index].tick((sample, mono));
                let content = latency::delayed_frame(
                    start + offset as u64,
                    renderer.alignment.output_frames[index],
                    region,
                );
                let gain = renderer.buses.clip_gains[index].at(content, region);
                self.taps.output[index][offset] = renderer.gains[index].apply(
                    sample.map(|v| v * gain),
                    mono,
                    live,
                    renderer.ramp,
                );
                self.taps.post[index][offset] = if live {
                    renderer.gains[index].value
                } else {
                    renderer.gains[index].target
                };
            }
        }
        for offset in 0..count {
            let mut sum = [0.0; 2];
            for &root in &self.roots {
                for (ch, value) in sum.iter_mut().enumerate() {
                    *value += self.taps.output[root][offset][ch];
                }
            }
            self.output[offset] = sum;
            for source in 0..self.taps.raw.len() {
                renderer.buses.raw[source] = self.taps.raw[source][offset];
                renderer.sidechain_post[source] = self.taps.post[source][offset];
            }
            let index = self.tracks.len();
            renderer.sidechains.tick(
                index,
                &renderer.buses.raw,
                &renderer.sidechain_post,
                start + offset as u64,
                region,
                realtime,
            );
            Self::capture_controls(
                &mut self.capture,
                self.capture_override,
                &mut renderer.sidechains.values[index],
                index,
                offset,
            );
            self.master_controls
                .publish(offset, &renderer.sidechains.values[index]);
        }
        let content = latency::delayed_frame(start, renderer.alignment.track_max, region);
        self.master.process(
            &mut renderer.master_effects,
            &mut self.output[..count],
            &self.master_controls,
            clock,
            content,
            region,
            transport,
            self.capture_taps.as_ref().unwrap_or(&self.taps),
            realtime,
        );
        self.count = count;
        self.consumed = 0;
        if advancing {
            renderer.alignment.previous_feed =
                Some(latency::advanced_frame(start, (count - 1) as u64, region));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn compare(plan: super::super::RenderPlan) {
        let mut scalar = Renderer::new(plan.clone());
        let mut block = Renderer::new(plan);
        block.hosted = Some(HostedGraph::prepare(&mut block, &mut Default::default()).unwrap());
        let mut expected = vec![[0.0; 2]; 8192];
        let mut actual = vec![[0.0; 2]; 8192];
        scalar.seek(0);
        block.seek(0);
        scalar.render_offline(&mut expected);
        let mut start = 0;
        for size in [1, 17, 32, 513, 4096, 3533] {
            block.render_offline(&mut actual[start..start + size]);
            start += size;
        }
        for (index, (expected, actual)) in expected.iter().zip(&actual).enumerate() {
            for ch in 0..2 {
                assert!(
                    (expected[ch] - actual[ch]).abs() < 1e-6,
                    "frame {index} channel {ch}: {expected:?} {actual:?}"
                );
            }
        }
        assert!(block.snapshot().is_none());
    }
    #[test]
    fn built_in_audio_block_chain_matches_scalar_with_irregular_consumers() {
        for effects in [
            vec![],
            vec![daw_core::EffectInstance::drive()],
            vec![
                daw_core::EffectInstance::saturator(),
                daw_core::EffectInstance::limiter(),
            ],
        ] {
            let mut plan = super::super::tests::plan();
            plan.project.tracks[0].effects = effects;
            compare(plan);
        }
    }
    #[test]
    fn instrument_layer_and_main_blocks_match_the_existing_source_scheduler() {
        let mut plan = super::super::tests::plan();
        plan.project.tracks.clear();
        let id = plan.project.add_midi_track().unwrap();
        plan.project.tracks[0].instrument = Some(daw_core::OscillatorSettings::default().into());
        let clip = plan.project.add_midi_pattern(id, 0).unwrap();
        plan.project
            .edit(daw_core::Edit::ReplaceMidiPattern {
                clip_id: clip,
                pattern: daw_core::MidiPattern {
                    length_ticks: 3840,
                    notes: vec![daw_core::MidiNote {
                        id: Id::new_v4(),
                        start_tick: 0,
                        length_ticks: 1920,
                        pitch: 60,
                        velocity: 100,
                    }],
                },
            })
            .unwrap();
        let track = plan.project.tracks.iter_mut().find(|t| t.id == id).unwrap();
        let instrument = track.instrument.as_mut().unwrap();
        instrument.layers[0]
            .effects
            .push(daw_core::EffectInstance::drive());
        instrument
            .main
            .effects
            .push(daw_core::EffectInstance::saturator());
        compare(plan);
    }

    #[test]
    fn hosted_beat_main_peaks_match_scalar_audio_before_track_effects() {
        use daw_core::{BeatEdit, BeatStep, BeatSubtrack, Edit, EffectInstance};

        let mut plan = super::super::tests::plan();
        plan.project.tracks.clear();
        let track = plan.project.add_beat_track().unwrap();
        let mut row = BeatSubtrack::new("Tone".into());
        let layer = &mut row.instrument.layers[0];
        let layer_key = (row.id, layer.id);
        layer.oscillators.push(Default::default());
        layer.effects.push(EffectInstance::drive());
        let main = &mut row.instrument.main;
        let main_key = (row.id, main.id);
        main.pan = -0.5;
        main.gain_db = 3.0;
        main.effects.push(EffectInstance::drive());
        row.effects.push(EffectInstance::drive());
        plan.project
            .edit(Edit::Beat {
                track_id: track,
                edit: BeatEdit::Add {
                    subtrack: Box::new(row),
                    index: 0,
                },
            })
            .unwrap();
        let clip = plan.project.add_beat_pattern(track, 0).unwrap();
        let mut pattern = plan
            .project
            .assets
            .iter()
            .find_map(|asset| asset.beat_pattern.as_ref())
            .unwrap()
            .pattern
            .clone();
        pattern.steps.push(BeatStep {
            id: Id::new_v4(),
            subtrack_id: main_key.0,
            start_tick: 0,
            velocity: 100,
        });
        plan.project
            .edit(Edit::ReplaceBeatPattern {
                clip_id: clip,
                pattern,
            })
            .unwrap();

        let render = |hosted| {
            let mut renderer = Renderer::new(plan.clone());
            if hosted {
                renderer.hosted =
                    Some(HostedGraph::prepare(&mut renderer, &mut Default::default()).unwrap());
            }
            renderer.play();
            renderer.reset_track_peaks();
            let output: Vec<_> = (0..1024).map(|_| renderer.next_sample()).collect();
            let peak = |key| {
                renderer
                    .layer_peaks()
                    .find(|(owner, _)| *owner == key)
                    .unwrap()
                    .1
            };
            let readings = (peak(layer_key), peak(main_key));
            renderer.reset_track_peaks();
            assert!(renderer.layer_peaks().all(|(_, peak)| peak == [0.0; 2]));
            (output, readings)
        };
        let (scalar, (scalar_layer, scalar_main)) = render(false);
        let (hosted, (hosted_layer, hosted_main)) = render(true);
        assert!(scalar.iter().any(|sample| sample[0].abs() > 0.01));
        assert!(scalar_main[0] > scalar_main[1] && scalar_main[1] > 0.01);
        for (scalar, hosted) in scalar
            .into_iter()
            .chain([scalar_layer, scalar_main])
            .zip(hosted.into_iter().chain([hosted_layer, hosted_main]))
        {
            for (scalar, hosted) in scalar.into_iter().zip(hosted) {
                assert!((scalar - hosted).abs() < 1e-6, "{scalar} vs {hosted}");
            }
        }
    }

    #[test]
    fn paused_hosted_monitor_preserves_pending_arrangement_and_envelope_history() {
        let mut plan = super::super::tests::plan();
        plan.project.tracks.clear();
        let id = plan.project.add_midi_track().unwrap();
        let mut instrument =
            daw_core::InstrumentSettings::from(daw_core::OscillatorSettings::default());
        let layer = &mut instrument.layers[0];
        let envelope = &mut layer.envelopes[0];
        envelope.mode = daw_core::EnvelopeMode::Legato;
        envelope.settings.release.time_ms = 200.0;
        let meter = super::super::ModulationTarget::Envelope {
            track: id,
            layer: layer.id,
            unit: envelope.id,
        };
        plan.project.tracks[0].instrument = Some(instrument);
        let clip_id = plan.project.add_midi_pattern(id, 0).unwrap();
        plan.project
            .edit(daw_core::Edit::ReplaceMidiPattern {
                clip_id,
                pattern: daw_core::MidiPattern {
                    length_ticks: 960,
                    notes: vec![daw_core::MidiNote {
                        id: Id::from_u128(1),
                        start_tick: 0,
                        length_ticks: 120,
                        pitch: 60,
                        velocity: 100,
                    }],
                },
            })
            .unwrap();
        plan.project.transport.playhead_frame = 0;
        let make = || {
            let mut renderer = Renderer::new(plan.clone());
            renderer.hosted =
                Some(HostedGraph::prepare(&mut renderer, &mut Default::default()).unwrap());
            renderer.prepare_live_midi();
            renderer.live_midi_route(id, true);
            renderer.play();
            for _ in 0..3347 {
                renderer.next_sample();
            }
            renderer
        };
        let mut actual = make();
        let mut reference = make();
        let snapshot =
            |render: &Renderer| render.modulation_snapshot(meter).unwrap().map(f32::to_bits);
        assert!(
            actual.modulation_snapshot(meter).unwrap()[super::super::ENVELOPE_PLOT_POSITION.start]
                >= 3.0
        );
        actual.pause();
        for _ in 0..3701 {
            assert_eq!(actual.next_sample(), [0.0; 2]);
        }
        assert_eq!(snapshot(&actual), snapshot(&reference));
        actual.play();
        for _ in 0..941 {
            assert_eq!(actual.next_sample(), reference.next_sample());
        }
        assert_eq!(snapshot(&actual), snapshot(&reference));
    }

    #[test]
    fn finite_audition_gate_follows_the_source_clock_in_hosted_blocks() {
        let mut plan = super::super::tests::plan();
        plan.project.tracks.clear();
        let id = plan.project.add_midi_track().unwrap();
        let mut instrument =
            daw_core::InstrumentSettings::from(daw_core::OscillatorSettings::default());
        instrument.layers[0].envelopes[0].settings.release.time_ms = 100.0;
        instrument.layers[0]
            .effects
            .push(daw_core::EffectInstance::limiter());
        plan.project.tracks[0].instrument = Some(instrument);
        let clip_id = plan.project.add_midi_pattern(id, 0).unwrap();
        plan.project
            .edit(daw_core::Edit::ReplaceMidiPattern {
                clip_id,
                pattern: daw_core::MidiPattern {
                    length_ticks: 960,
                    notes: vec![daw_core::MidiNote {
                        id: Id::from_u128(1),
                        start_tick: 0,
                        length_ticks: 960,
                        pitch: 69,
                        velocity: 127,
                    }],
                },
            })
            .unwrap();
        plan.project.transport.playhead_frame = 0;
        let gate = 3001;
        let mut scalar = Renderer::new(plan.clone());
        let mut block = Renderer::new(plan);
        block.hosted = Some(HostedGraph::prepare(&mut block, &mut Default::default()).unwrap());
        scalar.begin_finite_audition(id, gate);
        block.begin_finite_audition(id, gate);
        let mut expected = vec![[0.0; 2]; 9000];
        let mut actual = expected.clone();
        scalar.render_offline(&mut expected);
        for chunk in actual.chunks_mut(127) {
            block.render_offline(chunk);
        }
        for (actual, expected) in actual.iter().flatten().zip(expected.iter().flatten()) {
            assert!((actual - expected).abs() < 1e-6);
        }
        assert!(
            actual[gate as usize + 300..gate as usize + 1300]
                .iter()
                .flatten()
                .any(|v| v.abs() > 0.01)
        );
        assert!(actual[8500..].iter().flatten().all(|v| *v == 0.0));
    }
}
