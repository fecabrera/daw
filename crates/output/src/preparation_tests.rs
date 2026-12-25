use super::*;
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::time::{Duration, Instant};
thread_local! {
    static COUNT_HEAP: Cell<bool> = const { Cell::new(false) };
    static HEAP_BYTES: Cell<usize> = const { Cell::new(0) };
    static HEAP_CALLS: Cell<usize> = const { Cell::new(0) };
}
struct CheckedAllocator;
fn heap_call() {
    COUNT_HEAP.with(|enabled| {
        if enabled.get() {
            HEAP_CALLS.with(|count| count.set(count.get() + 1));
        }
    });
}
// SAFETY: Layouts and pointers are forwarded unchanged to the system allocator.
unsafe impl GlobalAlloc for CheckedAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        heap_call();
        COUNT_HEAP.with(|enabled| {
            if enabled.get() {
                HEAP_BYTES.with(|n| n.set(n.get() + layout.size()));
            }
        });
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        heap_call();
        unsafe { System.dealloc(ptr, layout) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        heap_call();
        COUNT_HEAP.with(|enabled| {
            if enabled.get() {
                HEAP_BYTES.with(|n| n.set(n.get() + size));
            }
        });
        unsafe { System.realloc(ptr, layout, size) }
    }
}
#[global_allocator]
static ALLOCATOR: CheckedAllocator = CheckedAllocator;
pub(super) fn realtime<T>(operation: impl FnOnce() -> T) -> T {
    HEAP_CALLS.with(|n| n.set(0));
    COUNT_HEAP.with(|v| v.set(true));
    let result = operation();
    COUNT_HEAP.with(|v| v.set(false));
    assert_eq!(
        HEAP_CALLS.with(Cell::get),
        0,
        "callback allocated or retired storage"
    );
    result
}
#[track_caller]
pub(super) fn ready(worker: &preparation::Worker) -> preparation::Ready {
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        if let Some(ready) = worker.take() {
            return ready;
        }
        if let Some(error) = worker.take_error() {
            panic!("preparation failed: {error}");
        }
        assert!(Instant::now() < deadline, "preparation did not complete");
        std::thread::sleep(Duration::from_millis(1));
    }
}
#[test]
fn reverb_playback_preparation_advances_and_restart_remains_audible() {
    for effect in [
        daw_core::EffectInstance::plate_reverb(),
        daw_core::EffectInstance::ambient_reverb(),
    ] {
        let mut plan = tests::transport_plan();
        plan.project.tracks[0].effects.push(effect);
        let status = Arc::new(Status::default());
        let bindings = preparation::Bindings::prepare(&plan, &Default::default());
        let worker = preparation::Worker::new(status.clone()).unwrap();
        let (mut producer, consumer) = RingBuffer::new(4);
        let (retire, mut retired) = RingBuffer::new(8);
        let mut callback = Callback::new(
            preparation::initial_plan(&plan),
            &bindings.tracks,
            consumer,
            retire,
            status.clone(),
            44_100,
        )
        .unwrap();
        for frame in [4800, 24_000] {
            let state = TransportState {
                frame,
                playing: true,
                paused: false,
                playback_start: Some(frame),
            };
            let revision = worker.submit(plan.clone(), bindings.clone(), Some(state));
            status.requested_revision.store(revision, Ordering::Release);
            producer
                .push(Command::Plan(ready(&worker).renderer))
                .unwrap();
            realtime(|| callback.update());
            let before = callback.renderer.playhead;
            let mut audible = false;
            for _ in 0..4096 {
                let sample = realtime(|| callback.next());
                assert!(sample.iter().all(|value| value.is_finite()));
                audible |= sample.iter().any(|value| value.abs() > 0.01);
            }
            assert!(audible);
            assert!(callback.renderer.playhead > before);
            assert!(callback.renderer.playing);
            assert_eq!(status.applied_revision.load(Ordering::Acquire), revision);
            assert!(!status.failed.load(Ordering::Relaxed));
            assert!(!status.source_failed.load(Ordering::Relaxed));
            while retired.pop().is_ok() {}
        }
    }
}
#[test]
fn worker_transport_activates_only_latest_revision_and_preserves_pause_resume_start() {
    let mut plan = tests::transport_plan();
    plan.project.tracks[0]
        .effects
        .push(daw_core::EffectInstance::limiter());
    let bindings = preparation::Bindings {
        tracks: track_meters(&plan, &HashMap::new()),
        ..Default::default()
    };
    let worker = preparation::Worker::new(Arc::new(Status::default())).unwrap();
    let (mut producer, consumer) = RingBuffer::new(4);
    let (retire, mut retired) = RingBuffer::new(8);
    let status = Arc::new(Status::default());
    let mut callback = Callback::new(
        plan.clone(),
        &bindings.tracks,
        consumer,
        retire,
        status.clone(),
        48_000,
    )
    .unwrap();
    let mut state = TransportState {
        frame: 8000,
        playing: true,
        paused: false,
        playback_start: Some(4800),
    };
    let stale = worker.submit(plan.clone(), bindings.clone(), Some(state));
    let stale_ready = ready(&worker);
    state.frame = 12_000;
    let revision = worker.submit(plan.clone(), bindings.clone(), Some(state));
    status.requested_revision.store(revision, Ordering::Release);
    producer.push(Command::Plan(stale_ready.renderer)).unwrap();
    realtime(|| callback.update());
    assert_eq!(retired.pop().unwrap().revision, stale);
    assert!(!callback.renderer.playing);
    let prepared = ready(&worker);
    assert!(prepared.renderer.prepared_transport);
    assert_eq!(prepared.renderer.transport_state(), state);
    producer.push(Command::Plan(prepared.renderer)).unwrap();
    realtime(|| callback.update());
    assert_eq!(callback.renderer.transport_state(), state);
    assert_eq!(status.applied_revision.load(Ordering::Acquire), revision);
    for _ in 0..1000 {
        realtime(|| callback.next());
    }
    let at = callback.renderer.playhead;
    status
        .requested_revision
        .store(revision + 1, Ordering::Release);
    producer.push(Command::PauseAt(revision + 1)).unwrap();
    realtime(|| callback.update());
    for _ in 0..300 {
        realtime(|| callback.next());
    }
    assert_eq!(callback.renderer.playhead, at);
    assert!(callback.renderer.transport_state().paused);
    status
        .requested_revision
        .store(revision + 2, Ordering::Release);
    producer.push(Command::ResumeAt(revision + 2)).unwrap();
    realtime(|| callback.update());
    assert_eq!(
        callback.renderer.transport_state().playback_start,
        Some(4800)
    );
    realtime(|| callback.next());
    assert_eq!(callback.renderer.playhead, at + 1);
}
#[test]
fn latency_changes_keep_playing_and_activate_at_the_prepared_sample_clock() {
    for rate in [44_100, 48_000, 96_000] {
        let mut plan = tests::transport_plan();
        let bindings = preparation::Bindings {
            tracks: track_meters(&plan, &HashMap::new()),
            ..Default::default()
        };
        let status = Arc::new(Status::default());
        let worker = preparation::Worker::new(status.clone()).unwrap();
        let (mut producer, consumer) = RingBuffer::new(4);
        let (retire, mut retired) = RingBuffer::new(8);
        let mut callback = Callback::new(
            plan.clone(),
            &bindings.tracks,
            consumer,
            retire,
            status.clone(),
            rate,
        )
        .unwrap();
        callback.renderer.play();
        for _ in 0..512 {
            realtime(|| callback.next());
        }
        let captured = callback.preparation_anchor();
        plan.project.tracks[0]
            .effects
            .push(daw_core::EffectInstance::limiter());
        let revision = worker.submit(plan.clone(), bindings.clone(), None);
        status.requested_revision.store(revision, Ordering::Release);
        producer
            .push(Command::Plan(ready(&worker).renderer))
            .unwrap();
        realtime(|| callback.update());
        let mut returned = retired.pop().unwrap();
        assert_eq!(returned.reprepare, Some(captured));
        assert!(callback.renderer.playing);
        let transport = returned.reprepare.take().unwrap();
        worker.reprepare(
            preparation::Ready {
                revision,
                renderer: returned,
                bindings: bindings.clone(),
            },
            transport,
        );
        // Audio and position continue while the replacement is being prepared.
        for _ in 0..2048 {
            assert!(callback.next()[0] > 0.1);
        }
        assert!(callback.renderer.playhead > captured.transport.frame);
        status
            .rendered_frames
            .store(callback.rendered_frames, Ordering::Release);
        let prepared = ready(&worker);
        let at = prepared.renderer.activate_at.unwrap();
        let expected = captured.transport.frame + at - captured.clock;
        assert_eq!(prepared.renderer.playhead, expected);
        producer.push(Command::Plan(prepared.renderer)).unwrap();
        realtime(|| callback.update());
        while callback.renderer.revision != revision {
            realtime(|| callback.next());
            assert!(callback.renderer.playing);
            assert!(callback.rendered_frames <= at + 4096);
        }
        assert_eq!(
            callback.renderer.playhead,
            captured.transport.frame + callback.rendered_frames - captured.clock
        );
        assert!(callback.renderer.latency_frames() > 0);
        assert_eq!(status.applied_revision.load(Ordering::Acquire), revision);
        assert!(retired.pop().is_ok());
    }
}

#[test]
fn pause_pending_stops_active_audio_before_preparation_without_acknowledging_it() {
    let plan = tests::transport_plan();
    let bindings = preparation::Bindings {
        tracks: track_meters(&plan, &HashMap::new()),
        ..Default::default()
    };
    let worker = preparation::Worker::new(Arc::new(Status::default())).unwrap();
    let (mut producer, consumer) = RingBuffer::new(4);
    let (retire, mut retired) = RingBuffer::new(8);
    let status = Arc::new(Status::default());
    let mut callback = Callback::new(
        plan.clone(),
        &bindings.tracks,
        consumer,
        retire,
        status.clone(),
        48_000,
    )
    .unwrap();
    callback.renderer.play();
    for _ in 0..512 {
        realtime(|| callback.next());
    }
    let at = callback.renderer.playhead;
    let paused = TransportState {
        frame: 8_000,
        playing: false,
        paused: true,
        playback_start: Some(0),
    };
    let revision = worker.submit(plan, bindings, Some(paused));
    status.requested_revision.store(revision, Ordering::Release);
    producer.push(Command::PausePending(revision)).unwrap();
    realtime(|| callback.update());
    assert!(!callback.renderer.playing);
    assert!(callback.renderer.transport_state().paused);
    assert_ne!(status.applied_revision.load(Ordering::Acquire), revision);
    for _ in 0..512 {
        realtime(|| callback.next());
    }
    assert_eq!(callback.renderer.playhead, at);
    producer
        .push(Command::Plan(ready(&worker).renderer))
        .unwrap();
    realtime(|| callback.update());
    assert_eq!(callback.renderer.transport_state(), paused);
    assert_eq!(status.applied_revision.load(Ordering::Acquire), revision);
    retired.pop().unwrap();
    status
        .requested_revision
        .store(revision + 1, Ordering::Release);
    producer.push(Command::ResumeAt(revision + 1)).unwrap();
    producer.push(Command::PausePending(revision)).unwrap();
    realtime(|| callback.update());
    assert!(
        callback.renderer.playing,
        "A stale pending pause must not stop resumed audio"
    );
    assert_eq!(callback.renderer.transport_state().playback_start, Some(0));
}

fn modulated_note_plan() -> RenderPlan {
    use daw_core::*;
    let mut project = Project::default();
    let track = project.add_midi_track().unwrap();
    project.tracks[0].instrument = Some(OscillatorSettings::default().into());
    let instrument = project.tracks[0].instrument.as_mut().unwrap();
    let lfo = LfoInstance::default();
    let source = ModulationSourceId {
        layer: instrument.main.id,
        unit: lfo.id,
    };
    instrument.main.lfos.push(lfo);
    let env = &mut instrument.layers[0].envelopes[0];
    env.settings.attack.time_ms = 40.0;
    let mut route = Modulation::new(ModulationParameter::EnvelopeAttack);
    route.source = Some(source);
    route.amount = 2.0;
    env.modulations.push(route);
    let clip = project.add_midi_pattern(track, 0).unwrap();
    project
        .edit(Edit::ReplaceMidiPattern {
            clip_id: clip,
            pattern: MidiPattern {
                length_ticks: 3840,
                notes: vec![MidiNote {
                    id: Id::new_v4(),
                    start_tick: 0,
                    length_ticks: 960,
                    pitch: 48,
                    velocity: 100,
                }],
            },
        })
        .unwrap();
    project.transport.r#loop = Loop {
        enabled: true,
        start_frame: 0,
        end_frame: 2400,
    };
    RenderPlan {
        external: Default::default(),
        beat_tracks: Default::default(),
        project,
        audio: Default::default(),
        sampler_audio: Default::default(),
        stretched_audio: Default::default(),
    }
}

#[test]
fn procedural_layer_source_edits_sound_on_a_held_note_without_replay() {
    use daw_core::{
        InstrumentLayerSettings, NoiseSettings, OscillatorSettings, OscillatorUnison, Waveform,
    };

    fn layer(plan: &mut RenderPlan) -> &mut InstrumentLayerSettings {
        &mut plan.project.tracks[0].instrument.as_mut().unwrap().layers[0]
    }

    let mut plan = modulated_note_plan();
    plan.project.transport.r#loop.enabled = false;
    layer(&mut plan).oscillators[0].muted = true;

    let mut bindings = preparation::Bindings::prepare(&plan, &Default::default());
    let mut active = PreparedRenderer::new(plan.clone(), &bindings.tracks);
    bindings.attach(&mut active);
    active.play();
    realtime(|| {
        for _ in 0..8192 {
            assert_eq!(active.next_sample(), [0.0; 2]);
        }
    });

    let mut publish = |plan: &RenderPlan| {
        bindings = preparation::Bindings::prepare(plan, &bindings);
        let mut next = PreparedRenderer::new(plan.clone(), &bindings.tracks);
        bindings.attach(&mut next);
        assert!(next.can_inherit_without_preroll(&active));
        let transport = active.transport_state();
        realtime(|| next.inherit(&mut active));
        assert_eq!(next.transport_state(), transport);
        realtime(|| {
            for _ in 0..512 {
                next.next_sample();
            }
            assert!((0..128).any(|_| next.next_sample()[0].abs() > 0.001));
        });
        active = next;
    };
    layer(&mut plan)
        .oscillators
        .push(OscillatorSettings::default());
    publish(&plan);
    layer(&mut plan).oscillators[1].waveform = Waveform::Square;
    publish(&plan);
    layer(&mut plan).oscillators[1].unison = OscillatorUnison::Two;
    publish(&plan);
    layer(&mut plan).oscillators.clear();
    layer(&mut plan).noise = Some(NoiseSettings::default());
    publish(&plan);
}

#[test]
fn oscillator_gain_preparation_keeps_live_gap_meter_readings() {
    let mut plan = modulated_note_plan();
    let track = &mut plan.project.tracks[0];
    let layer = &mut track.instrument.as_mut().unwrap().layers[0];
    layer.amplitude.present = true;
    let source = daw_engine::SourceOutputTarget::for_layer(track.id, layer)
        .unwrap()
        .0;
    let amplitude = daw_engine::SourceOutputTarget::amplitude(track.id, layer.id);
    let drive = daw_core::EffectInstance::drive();
    let compressor = daw_core::EffectInstance::compressor();
    let direction_mixer = daw_core::EffectInstance::direction_mixer();
    let (drive_id, compressor_id, direction_id) = (drive.id, compressor.id, direction_mixer.id);
    layer.effects.extend([drive, compressor]);
    plan.project.master.effects.push(direction_mixer);

    let bindings = preparation::Bindings::prepare(&plan, &Default::default());
    let mut active = PreparedRenderer::new(plan.clone(), &bindings.tracks);
    bindings.attach(&mut active);
    active.play();
    let meters = [
        ("oscillator", &bindings.sources[&source]),
        ("amplitude", &bindings.sources[&amplitude]),
        (
            "drive",
            &bindings.bands[&ModulationTarget::Effect(drive_id)],
        ),
        ("compressor", &bindings.outputs[&compressor_id]),
        ("direction mixer", &bindings.outputs[&direction_id]),
    ];
    for gain_db in [-6.0, -9.0, -12.0] {
        realtime(|| {
            for _ in 0..2048 {
                active.next_sample();
            }
        });
        let before = meters.map(|(_, meter)| {
            let levels = meter.readings();
            let peaks = meter.boost_peaks().each_ref().map(|peak| peak.peak());
            assert!(levels.iter().all(|&v| v > 0.0));
            assert!(peaks.iter().all(|&v| v > 0.0));
            (levels, peaks)
        });
        plan.project.tracks[0].instrument.as_mut().unwrap().layers[0].oscillators[0].gain_db =
            gain_db;
        let next_bindings = preparation::Bindings::prepare(&plan, &bindings);
        let mut next = PreparedRenderer::new(plan.clone(), &next_bindings.tracks);
        next_bindings.attach(&mut next);
        for ((name, meter), (levels, peaks)) in meters.into_iter().zip(before) {
            assert_eq!(
                meter.readings(),
                levels,
                "{name} changed during preparation"
            );
            assert_eq!(meter.boost_peaks().each_ref().map(|p| p.peak()), peaks);
        }

        assert!(next.can_inherit_without_preroll(&active));
        realtime(|| next.inherit(&mut active));
        for ((name, meter), (levels, peaks)) in meters.into_iter().zip(before) {
            assert_eq!(meter.readings(), levels, "{name} changed during handoff");
            assert_eq!(meter.boost_peaks().each_ref().map(|p| p.peak()), peaks);
        }
        active = next;
    }
}

#[test]
fn note_edits_keep_playing_and_preserve_modulation_through_loop_catch_up() {
    let mut plan = modulated_note_plan();
    let bindings = preparation::Bindings {
        tracks: track_meters(&plan, &HashMap::new()),
        ..Default::default()
    };
    let status = Arc::new(Status::default());
    let worker = preparation::Worker::new(status.clone()).unwrap();
    let (mut producer, consumer) = RingBuffer::new(4);
    let (retire, mut retired) = RingBuffer::new(8);
    let mut callback = Callback::new(
        plan.clone(),
        &bindings.tracks,
        consumer,
        retire,
        status.clone(),
        48_000,
    )
    .unwrap();
    callback.renderer.play();
    for _ in 0..1800 {
        realtime(|| callback.next());
    }
    let anchor = callback.preparation_anchor();
    let clip = plan.project.tracks[0].clips[0].id;
    let mut pattern = plan
        .project
        .assets
        .iter()
        .find(|a| a.id == plan.project.tracks[0].clips[0].asset_id)
        .and_then(|a| a.midi_pattern.clone())
        .unwrap();
    pattern.notes.push(daw_core::MidiNote {
        id: Id::new_v4(),
        start_tick: 48,
        length_ticks: 960,
        pitch: 60,
        velocity: 100,
    });
    plan.project
        .edit(daw_core::Edit::ReplaceMidiPattern {
            clip_id: clip,
            pattern,
        })
        .unwrap();
    let revision = worker.submit(plan.clone(), bindings.clone(), None);
    status.requested_revision.store(revision, Ordering::Release);
    producer
        .push(Command::Plan(ready(&worker).renderer))
        .unwrap();
    realtime(|| callback.update());
    assert!(callback.renderer.playing);
    let mut returned = retired.pop().unwrap();
    let captured = returned.reprepare.take().unwrap();
    assert_eq!(anchor, captured);
    worker.reprepare(
        preparation::Ready {
            revision,
            renderer: returned,
            bindings,
        },
        captured,
    );
    for _ in 0..700 {
        realtime(|| callback.next());
    }
    assert!(callback.renderer.playing);
    assert!(
        callback.renderer.playhead < anchor.transport.frame,
        "loop wrapped during preparation"
    );
    status
        .rendered_frames
        .store(callback.rendered_frames, Ordering::Release);
    let prepared = ready(&worker);
    let at = prepared.renderer.activate_at.unwrap();
    let mut reference = Renderer::new(plan);
    reference.prepare_transport(anchor.transport);
    for _ in anchor.clock..at {
        reference.next_sample();
    }
    assert_eq!(
        prepared.renderer.transport_state(),
        reference.transport_state()
    );
    producer.push(Command::Plan(prepared.renderer)).unwrap();
    realtime(|| callback.update());
    while callback.rendered_frames < at {
        realtime(|| callback.next());
    }
    realtime(|| callback.update());
    assert_eq!(callback.renderer.revision, revision);
    // The 5 ms activation fade is intentionally different; subsequent DSP is exact.
    for _ in 0..240 {
        realtime(|| callback.next());
        reference.next_sample();
    }
    let mut audible = false;
    for _ in 0..6000 {
        let actual = realtime(|| callback.next());
        let expected = reference.next_sample();
        assert_eq!(actual, expected);
        audible |= actual[0].abs() > 0.01;
        assert!(callback.renderer.playing);
    }
    assert!(audible);
}

#[test]
fn late_or_blocked_replacements_retry_without_pausing_or_rewinding() {
    let plan = tests::transport_plan();
    let bindings = preparation::Bindings {
        tracks: track_meters(&plan, &HashMap::new()),
        ..Default::default()
    };
    let status = Arc::new(Status::default());
    let worker = preparation::Worker::new(status.clone()).unwrap();
    let (mut producer, consumer) = RingBuffer::new(4);
    let (retire, mut retired) = RingBuffer::new(1);
    let mut callback = Callback::new(
        plan.clone(),
        &bindings.tracks,
        consumer,
        retire,
        status.clone(),
        48_000,
    )
    .unwrap();
    callback.renderer.play();
    let anchor = callback.preparation_anchor();
    let revision = worker.submit(plan.clone(), bindings.clone(), None);
    status.requested_revision.store(revision, Ordering::Release);
    worker.reprepare(ready(&worker), anchor);
    let prepared = ready(&worker);
    let at = prepared.renderer.activate_at.unwrap();
    callback
        .retired
        .push(Box::new(PreparedRenderer::new(plan, &bindings.tracks)))
        .unwrap();
    producer.push(Command::Plan(prepared.renderer)).unwrap();
    realtime(|| callback.update());
    assert!(callback.pending.is_some());
    for _ in 0..at + 100 {
        realtime(|| callback.next());
    }
    retired.pop().unwrap();
    let before = callback.renderer.transport_state();
    realtime(|| callback.update());
    assert_eq!(callback.renderer.transport_state(), before);
    assert!(before.playing);
    let mut late = retired.pop().unwrap();
    assert_eq!(late.reprepare.unwrap().transport, before);
    assert_eq!(late.preparation_lead, 9600);
    let anchor = late.reprepare.take().unwrap();
    worker.reprepare(
        preparation::Ready {
            revision,
            renderer: late,
            bindings,
        },
        anchor,
    );
    status
        .rendered_frames
        .store(callback.rendered_frames, Ordering::Release);
    producer
        .push(Command::Plan(ready(&worker).renderer))
        .unwrap();
    realtime(|| callback.update());
    assert!(callback.scheduled.is_some());
    // A newer pause cancels a scheduled edit, even before its activation time.
    status
        .requested_revision
        .store(revision + 1, Ordering::Release);
    producer.push(Command::PausePending(revision + 1)).unwrap();
    realtime(|| callback.update());
    assert!(callback.scheduled.is_none());
    for _ in 0..12000 {
        realtime(|| callback.next());
    }
    assert!(!callback.renderer.playing);
    assert_eq!(callback.renderer.playhead, before.frame);
    assert_ne!(status.applied_revision.load(Ordering::Acquire), revision);
}

#[test]
fn pending_seek_display_follows_audible_position_until_activation() {
    let playing = TransportState {
        frame: 8000,
        playing: true,
        paused: false,
        playback_start: Some(0),
    };
    let seek = TransportState {
        frame: 20000,
        ..playing
    };
    assert_eq!(displayed_frame(seek, playing), 8000);
    assert_eq!(
        displayed_frame(
            seek,
            TransportState {
                frame: 9000,
                ..playing
            }
        ),
        9000
    );
    assert_eq!(displayed_frame(seek, seek), 20000);
    let paused = TransportState {
        playing: false,
        paused: true,
        ..seek
    };
    assert_eq!(displayed_frame(paused, playing), 20000);
    assert_eq!(displayed_frame(seek, TransportState::default()), 20000);
}

#[test]
fn forward_and_backward_seeks_keep_old_audio_until_prepared_activation() {
    let plan = tests::transport_plan();
    let bindings = preparation::Bindings {
        tracks: track_meters(&plan, &HashMap::new()),
        ..Default::default()
    };
    let status = Arc::new(Status::default());
    let worker = preparation::Worker::new(status.clone()).unwrap();
    let (mut producer, consumer) = RingBuffer::new(4);
    let (retire, mut retired) = RingBuffer::new(8);
    let mut callback = Callback::new(
        plan.clone(),
        &bindings.tracks,
        consumer,
        retire,
        status.clone(),
        48_000,
    )
    .unwrap();
    callback.renderer.play();
    for _ in 0..512 {
        callback.next();
    }
    for frame in [20_000, 4_000] {
        let before = callback.renderer.transport_state();
        let requested = TransportState { frame, ..before };
        let revision = worker.submit(plan.clone(), bindings.clone(), Some(requested));
        status.requested_revision.store(revision, Ordering::Release);
        for _ in 0..512 {
            assert!(realtime(|| callback.next())[0] > 0.1);
        }
        assert_eq!(callback.renderer.playhead, before.frame + 512);
        producer
            .push(Command::Plan(ready(&worker).renderer))
            .unwrap();
        realtime(|| callback.update());
        assert_eq!(callback.renderer.transport_state(), requested);
        for _ in 0..512 {
            assert!(realtime(|| callback.next())[0] > 0.1);
        }
        retired.pop().unwrap();
    }
}

#[test]
fn cached_transport_matches_full_history_with_modulation_effects_and_backward_seeks() {
    let mut plan = modulated_note_plan();
    plan.project.tracks[0]
        .effects
        .push(daw_core::EffectInstance::saturator());
    plan.project.tracks[0]
        .effects
        .push(daw_core::EffectInstance::limiter());
    let mut cache = daw_engine::TransportCache::new(plan.clone());
    let mut state = TransportState {
        frame: 24_000,
        playing: true,
        paused: false,
        playback_start: Some(1800),
    };
    cache.prepare(state, || false).unwrap();
    for frame in [32_123, 14_123, 28_123, 37_123] {
        state.frame = frame;
        let mut cached = cache.prepare(state, || false).unwrap();
        let mut reference = Renderer::new(plan.clone());
        reference.prepare_transport(state);
        assert_eq!(cached.transport_state(), reference.transport_state());
        for _ in 0..4096 {
            assert_eq!(cached.next_sample(), reference.next_sample());
        }
    }
    // Playback/paused reconstruction share live loop rules; stopped seeks do not.
    for (playing, paused) in [(false, true), (false, false), (true, false)] {
        state.playing = playing;
        state.paused = paused;
        let mut cached = cache.prepare(state, || false).unwrap();
        let mut reference = Renderer::new(plan.clone());
        reference.prepare_transport(state);
        for _ in 0..512 {
            assert_eq!(cached.next_sample(), reference.next_sample());
        }
    }
    let mut checks = 0;
    assert!(
        cache
            .prepare(
                TransportState {
                    frame: 96_000,
                    ..state
                },
                || {
                    checks += 1;
                    checks > 2
                }
            )
            .is_none()
    );
    let mut cached = cache.prepare(state, || false).unwrap();
    let mut reference = Renderer::new(plan);
    reference.prepare_transport(state);
    for _ in 0..512 {
        assert_eq!(cached.next_sample(), reference.next_sample());
    }
}

#[test]
fn changed_plans_invalidate_cached_modulation_history() {
    let plan = Arc::new(modulated_note_plan());
    let bindings = preparation::Bindings {
        tracks: track_meters(&plan, &HashMap::new()),
        ..Default::default()
    };
    let status = Arc::new(Status::default());
    let worker = preparation::Worker::new(status).unwrap();
    let state = TransportState {
        frame: 12_123,
        playing: true,
        paused: false,
        playback_start: Some(0),
    };
    worker.submit(plan.clone(), bindings.clone(), Some(state));
    let mut original = ready(&worker).renderer;
    let mut edited = (*plan).clone();
    let env = &mut edited.project.tracks[0].instrument.as_mut().unwrap().layers[0].envelopes[0];
    env.modulations[0].amount = -2.0;
    env.settings.attack.time_ms = 400.0;
    worker.submit(Arc::new(edited.clone()), bindings, Some(state));
    let mut changed = ready(&worker).renderer;
    let mut reference = Renderer::new(edited);
    reference.prepare_transport(state);
    let mut different = false;
    for _ in 0..2048 {
        let actual = changed.next_sample();
        assert_eq!(actual, reference.next_sample());
        different |= actual != original.next_sample();
    }
    assert!(
        different,
        "the edit must not restore the previous plan's envelope history"
    );
}

#[test]
fn renderer_memory_estimate_covers_clone_allocations_for_all_effects_and_modulated_voices() {
    let mut plan = modulated_note_plan();
    plan.project.tracks[0].effects = vec![
        daw_core::EffectInstance::equalizer(),
        daw_core::EffectInstance::drive(),
        daw_core::EffectInstance::auto_filter(),
        daw_core::EffectInstance::compressor(),
        daw_core::EffectInstance::ott(),
        daw_core::EffectInstance::limiter(),
        daw_core::EffectInstance::direction_mixer(),
        daw_core::EffectInstance::stereo_spread(),
        daw_core::EffectInstance::saturator(),
        daw_core::EffectInstance::exciter(),
        daw_core::EffectInstance::bitcrusher(),
    ];
    let renderer = Renderer::new(plan);
    let memory = renderer.memory_usage();
    HEAP_BYTES.with(|n| n.set(0));
    COUNT_HEAP.with(|n| n.set(true));
    let cloned = renderer.snapshot().expect("built-in snapshot");
    COUNT_HEAP.with(|n| n.set(false));
    let actual = HEAP_BYTES.with(Cell::get) as u64;
    assert!(
        memory.owned_bytes() >= actual,
        "estimated {} < allocated {actual}",
        memory.owned_bytes()
    );
    assert!(memory.schedule_bytes > 0 && memory.processor_bytes > 0);
    assert_eq!(
        cloned.memory_usage().shared_audio_bytes,
        memory.shared_audio_bytes
    );
}

#[test]
fn idle_preparation_builds_exact_checkpoints_before_first_seek_and_reuses_them_after_handoff() {
    let mut plan = modulated_note_plan();
    plan.project.tracks[0]
        .effects
        .push(daw_core::EffectInstance::saturator());
    let preparation = AudioPreparation::new(plan.clone()).unwrap();
    let deadline = Instant::now() + Duration::from_secs(30);
    while preparation.performance().cache_memory[6] < plan.project.end() {
        assert!(Instant::now() < deadline, "idle preparation did not finish");
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(preparation.performance().cache_memory[5] > 0);
    let status = preparation.status.clone();
    let worker = preparation.worker;
    // A new Arc with only a changed requested playhead is still the same DSP plan.
    plan.project.transport.playhead_frame = 32_123;
    let bindings = preparation::Bindings {
        tracks: track_meters(&plan, &HashMap::new()),
        ..Default::default()
    };
    let transport = TransportState {
        frame: 32_123,
        playing: true,
        paused: false,
        playback_start: Some(0),
    };
    worker.submit(Arc::new(plan.clone()), bindings, Some(transport));
    let mut prepared = ready(&worker).renderer;
    assert!(status.performance.snapshot().cache_memory[7] < 12_000);
    let mut reference = Renderer::new(plan);
    reference.prepare_transport(transport);
    for _ in 0..1024 {
        assert_eq!(realtime(|| prepared.next_sample()), reference.next_sample());
    }
}

#[test]
fn every_cache_profile_preserves_exact_history_and_required_requests_bypass_optional_gates() {
    use daw_engine::CacheProfile;
    let mut plan = modulated_note_plan();
    plan.project.tracks[0]
        .effects
        .push(daw_core::EffectInstance::saturator());
    for profile in CacheProfile::ALL {
        let preparation = AudioPreparation::with_profile(plan.clone(), profile).unwrap();
        // Neither an active gesture nor Light's playback gate may delay a seek.
        preparation.configure_cache(profile, true);
        preparation.status.playing.store(true, Ordering::Relaxed);
        let worker = preparation.worker;
        let transport = TransportState {
            frame: 32_123,
            playing: true,
            paused: false,
            playback_start: Some(0),
        };
        let bindings = preparation::Bindings {
            tracks: track_meters(&plan, &HashMap::new()),
            ..Default::default()
        };
        let revision = worker.submit(Arc::new(plan.clone()), bindings, Some(transport));
        // A profile change must not cancel or replace the required request.
        worker.configure_cache(CacheProfile::Responsive, true);
        let next = ready(&worker);
        assert_eq!(next.revision, revision);
        let mut prepared = next.renderer;
        let mut reference = Renderer::new(plan.clone());
        reference.prepare_transport(transport);
        for _ in 0..1024 {
            assert_eq!(
                realtime(|| prepared.next_sample()),
                reference.next_sample(),
                "{profile:?}"
            );
        }
        let mut cache = daw_engine::TransportCache::with_profile(plan.clone(), profile);
        cache.warm_step(Duration::from_millis(10), || false);
        let mut cached = cache.prepare(transport, || false).unwrap();
        let mut full = Renderer::new(plan.clone());
        full.prepare_transport(transport);
        for _ in 0..1024 {
            assert_eq!(realtime(|| cached.next_sample()), full.next_sample());
        }
    }
}

#[test]
fn optional_cache_construction_waits_for_editing_and_resumes_after_release() {
    let plan = modulated_note_plan();
    let preparation =
        AudioPreparation::with_profile(plan, daw_engine::CacheProfile::Responsive).unwrap();
    preparation.configure_cache(daw_engine::CacheProfile::Responsive, true);
    // This exceeds Responsive's quiet interval; holding the gesture still blocks
    // construction. The scheduler tests cover exact boundaries without sleeping.
    std::thread::sleep(Duration::from_millis(150));
    assert_eq!(preparation.performance().cache_memory[0], 0);
    preparation.configure_cache(daw_engine::CacheProfile::Responsive, false);
    let deadline = Instant::now() + Duration::from_secs(30);
    while preparation.performance().cache_memory[6] == 0 {
        assert!(
            Instant::now() < deadline,
            "optional preparation did not resume"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(preparation.performance().cache_memory[0] > 0);
}

#[path = "../../engine/tests/support/cache_project.rs"]
mod parallel_fixture;
#[test]
fn parallel_prepared_renderer_keeps_callback_processing_and_activation_allocation_free() {
    let plan = parallel_fixture::midi_project(48_000, 4, 1);
    let worker = preparation::Worker::new(Arc::new(Status::default())).unwrap();
    let bindings = preparation::Bindings {
        tracks: track_meters(&plan, &HashMap::new()),
        ..Default::default()
    };
    let state = TransportState {
        frame: 12000,
        playing: true,
        playback_start: Some(0),
        ..Default::default()
    };
    worker.submit(Arc::new(plan.clone()), bindings, Some(state));
    let mut prepared = ready(&worker).renderer;
    let mut reference = Renderer::new(plan.clone());
    reference.prepare_transport(state);
    for _ in 0..1024 {
        assert_eq!(realtime(|| prepared.next_sample()), reference.next_sample());
    }
    let previous = Renderer::new(plan);
    realtime(|| prepared.activate_transport(&previous));
}

#[test]
fn prepared_audio_clip_transpose_activates_and_runs_without_callback_heap_work() {
    for engine in [
        daw_core::StretchEngine::RUBBER_BAND,
        daw_core::StretchEngine::INTEGRATED,
    ] {
        let mut plan = tests::transport_plan();
        plan.project.stretch_engine = engine;
        let asset = plan.project.tracks[0].clips[0].asset_id;
        plan.audio.get_mut(&asset).unwrap().samples = Arc::new(
            (0..48000)
                .map(|frame| {
                    let tone = (frame as f32 * 440.0 * std::f32::consts::TAU / 48000.0).sin() * 0.2;
                    [tone, -tone]
                })
                .collect(),
        );
        let tracks = track_meters(&plan, &HashMap::new());
        let status = Arc::new(Status::default());
        let (mut producer, consumer) = RingBuffer::new(4);
        let (retire, mut retired) = RingBuffer::new(8);
        let mut callback = Callback::new(
            plan.clone(),
            &tracks,
            consumer,
            retire,
            status.clone(),
            48000,
        )
        .unwrap();
        callback.renderer.play();
        for _ in 0..512 {
            realtime(|| callback.next());
        }
        plan.project.tracks[0].clips[0].transpose = 12;
        let key = daw_media::ClipAudioKey::for_clip(&plan.project.tracks[0].clips[0]).unwrap();
        plan.stretched_audio.insert(
            key,
            key.prepare(&plan.audio[&asset], engine, &|| false).unwrap(),
        );
        let state = TransportState {
            frame: 8000,
            playing: true,
            playback_start: Some(4800),
            ..Default::default()
        };
        let mut reference = Renderer::new(plan.clone());
        reference.prepare_transport(state);
        let worker = preparation::Worker::new(status.clone()).unwrap();
        let revision = worker.submit(
            plan,
            preparation::Bindings {
                tracks,
                ..Default::default()
            },
            Some(state),
        );
        let prepared = ready(&worker);
        status.requested_revision.store(revision, Ordering::Release);
        producer.push(Command::Plan(prepared.renderer)).unwrap();
        realtime(|| callback.update());
        assert!(callback.renderer.playing);
        assert_eq!(callback.renderer.playhead, state.frame);
        for index in 0..1024 {
            let actual = realtime(|| callback.next());
            let expected = reference.next_sample();
            if index > 300 {
                assert_eq!(actual, expected);
            }
        }
        assert!(retired.pop().is_ok());
    }
}

pub(super) fn controlled_output(rate: u32) -> (AudioOutput, Callback) {
    controlled_output_for_plan(rate, tests::transport_plan())
}

pub(super) fn controlled_output_for_plan(rate: u32, plan: RenderPlan) -> (AudioOutput, Callback) {
    let bindings = preparation::Bindings::prepare(&plan, &Default::default());
    let (commands, consumer) = RingBuffer::new(4);
    let (retire, retired) = RingBuffer::new(8);
    let status = Arc::new(Status::default());
    let mut callback = Callback::new(
        plan.clone(),
        &bindings.tracks,
        consumer,
        retire,
        status.clone(),
        rate,
    )
    .unwrap();
    let output = AudioOutput {
        audition: callback.audition_sender.take().unwrap(),
        plan: Arc::new(plan),
        saturator_flight: None,
        desired_transport: None,
        resume_needs_preparation: false,
        project_rate_hz: 48_000,
        buffer_size_frames: 512,
        _stream: None,
        preparation: preparation::Worker::suspended(),
        prepare_revision: 0,
        preparation_failed: false,
        prepared: None,
        commands,
        retired,
        effects: effect_updates::Worker::new().unwrap(),
        controls: effect_updates::Worker::controls().unwrap(),
        retired_effects: callback.effect_receiver.take().unwrap(),
        pending_effects: None,
        pending_controls: None,
        effect_error: None,
        active_plan: None,
        presentation_revision: None,
        active_revision: 0,
        active_publication: 0,
        next_publication: 0,
        published_plans: Default::default(),
        status,
        description: String::new(),
        bindings,
        spectrum_cache: Default::default(),
    };
    (output, callback)
}

#[test]
fn public_stop_silences_audio_before_worker_completion_and_survives_failure() {
    for rate in [44_100, 48_000] {
        for fail in [false, true] {
            let (mut output, mut callback) = controlled_output(rate);
            callback.renderer.play();
            for _ in 0..1024 {
                realtime(|| callback.next());
            }
            output.status.publish_transport(&callback.renderer);
            let audible_frame = callback.renderer.playhead;
            let return_frame = callback.renderer.transport_state().playback_start.unwrap();
            assert!(audible_frame > return_frame);
            output.stop().unwrap();
            let stopped = output.transport_intent();
            assert_eq!(
                stopped,
                TransportState {
                    frame: return_frame,
                    playing: false,
                    paused: false,
                    playback_start: None
                }
            );
            let stop_revision = output.prepare_revision;
            if fail {
                // Failure can be delivered before the callback sees Stop.
                output.preparation.fail_for_test("injected failure");
                assert_eq!(
                    output.take_preparation_error().as_deref(),
                    Some("injected failure")
                );
                assert!(!output.preparing());
                assert_eq!(output.transport_intent(), stopped);
            }
            realtime(|| callback.update());
            assert!(!callback.renderer.playing);
            assert_eq!(callback.index, callback.output_count);
            assert_ne!(
                output.status.applied_revision.load(Ordering::Acquire),
                stop_revision
            );
            for _ in 0..2048 {
                realtime(|| callback.next());
            }
            assert_eq!(callback.renderer.playhead, audible_frame);
            assert!(realtime(|| callback.next())[0].abs() < 1e-6);
            // A later Play must prepare the saved return position, not resume
            // the paused renderer at its old audible frame.
            output.play().unwrap();
            let playing = output.transport_intent();
            assert!(playing.playing);
            assert_eq!(playing.frame, return_frame);
            assert_eq!(playing.playback_start, Some(return_frame));
            let worker = preparation::Worker::new(output.status.clone()).unwrap();
            worker.submit(output.plan.clone(), output.bindings.clone(), Some(playing));
            let mut prepared = ready(&worker);
            prepared.revision = output.prepare_revision;
            prepared.renderer.revision = output.prepare_revision;
            output.prepared = Some(prepared);
            output.drain();
            realtime(|| callback.update());
            assert_eq!(callback.renderer.transport_state(), playing);
        }
    }
}

#[test]
fn mix_edits_do_not_delay_silence_after_pause_or_stop() {
    for rate in [44_100, 48_000] {
        for pause in [false, true] {
            let (mut output, mut callback) = controlled_output(rate);
            output.preparation = preparation::Worker::new(output.status.clone()).unwrap();
            callback.renderer.play();
            realtime(|| {
                for _ in 0..2048 {
                    callback.next();
                }
                assert!(callback.next()[0] > 0.1);
            });
            output.status.publish_transport(&callback.renderer);
            let active = callback.renderer.transport_state();
            let start = active.playback_start.unwrap();
            assert!(active.frame > start);

            let mut plan = (*output.plan).clone();
            if pause {
                output.pause().unwrap();
                plan.project.tracks[0].muted = true;
            } else {
                output.stop().unwrap();
                plan.project.tracks[0].soloed = true;
            }
            let transport_revision = output.requested_revision();
            output.sync(plan).unwrap();
            let mix_revision = output.requested_revision();
            assert!(mix_revision > transport_revision);
            let stopped = TransportState {
                frame: if pause { active.frame } else { start },
                playing: false,
                paused: pause,
                playback_start: pause.then_some(start),
            };
            assert_eq!(output.transport_intent(), stopped);

            // The edit has replaced the pending preparation, but the new
            // renderer cannot install until the host drains the worker.
            realtime(|| callback.update());
            assert!(!output.status.transport().playing);
            assert_eq!(output.applied_revision(), 0);
            realtime(|| {
                for _ in 0..2048 {
                    callback.next();
                }
                assert_eq!(callback.renderer.playhead, active.frame);
                assert!(callback.next()[0].abs() < 1e-6);
            });

            output.prepared = Some(ready(&output.preparation));
            output.drain();
            realtime(|| callback.update());
            assert_eq!(output.applied_revision(), mix_revision);
            assert_eq!(output.status.transport(), stopped);
            assert_eq!(callback.renderer.plan.project.tracks[0].muted, pause);
            assert_ne!(callback.renderer.plan.project.tracks[0].soloed, pause);
            assert!(realtime(|| callback.next())[0].abs() < 1e-6);
        }
    }
}

#[test]
fn knob_auditions_ramp_from_the_playing_value_and_release_keeps_the_target() {
    let original = tests::transport_plan();
    let mut renderer = daw_engine::Renderer::new(original.clone());
    renderer.play();
    for _ in 0..480 {
        realtime(|| renderer.next_sample());
    }
    let mut last = realtime(|| renderer.next_sample())[0];
    assert!((last - 0.25).abs() < 0.001);

    let mut apply = |plan: &RenderPlan, samples: usize| {
        let mut update = daw_engine::EffectUpdate::prepare(&renderer.plan, plan.clone()).unwrap();
        assert_eq!(update.prepared_processors(), 0);
        realtime(|| renderer.apply_effect_update(&mut update));
        for _ in 0..samples {
            let next = realtime(|| renderer.next_sample())[0];
            assert!(
                (last - next).abs() < 0.003,
                "gain jumped from {last} to {next}"
            );
            last = next;
        }
        last
    };

    let mut first = original.clone();
    first.project.tracks[0].gain_db = -6.0;
    let on_first_ramp = apply(&first, 64);
    assert!(on_first_ramp < 0.25);
    let mut final_value = original.clone();
    final_value.project.tracks[0].gain_db = -12.0;
    let settled = apply(&final_value, 480);
    assert!((settled - 0.25 * 10_f32.powf(-12.0 / 20.0)).abs() < 0.001);
    let restored = apply(&original, 480);
    assert!((restored - 0.25).abs() < 0.001);

    let (mut output, _) = controlled_output_for_plan(48_000, original);
    output
        .sync_with_mode(final_value.clone(), PlaybackSeek::Fast)
        .unwrap();
    let revision = output.requested_revision();
    let pending = output.plan.clone();
    output
        .sync_preview(final_value, PlaybackSeek::Fast)
        .unwrap();
    assert_eq!(output.requested_revision(), revision);
    assert!(Arc::ptr_eq(&output.plan, &pending));
}

#[test]
fn mix_edits_keep_the_callback_pause_frame_across_a_loop_wrap() {
    let apply_requested_plan = |output: &mut AudioOutput, callback: &mut Callback| {
        let revision = output.requested_revision();
        let deadline = Instant::now() + Duration::from_secs(30);
        // Drain can enqueue a worker result in the same call that requests
        // reconstruction. Wait for the callback to apply that revision.
        while output.applied_revision() != revision {
            output.drain();
            realtime(|| callback.update());
            if let Some(error) = output.take_preparation_error() {
                panic!("preparation failed for revision {revision}: {error}");
            }
            assert!(
                Instant::now() < deadline,
                "revision {revision} did not activate"
            );
            std::thread::sleep(Duration::from_millis(1));
        }
    };
    for rate in [44_100, 48_000] {
        for reconstruct in [false, true] {
            let mut plan = tests::transport_plan();
            let start = plan.project.transport.playhead_frame;
            plan.project.transport.r#loop = daw_core::Loop {
                enabled: true,
                start_frame: start,
                end_frame: start + 3200,
            };
            let (mut output, mut callback) = controlled_output_for_plan(rate, plan);
            output.active_plan = Some(output.plan.clone());
            output.preparation = preparation::Worker::new(output.status.clone()).unwrap();
            callback.renderer.play();
            realtime(|| {
                for _ in 0..3000 {
                    callback.next_project_sample();
                }
            });
            output.status.publish_transport(&callback.renderer);
            let published = output.transport_intent();
            assert_eq!(published.frame, start + 3000);

            output.pause().unwrap();
            let mut edited = (*output.plan).clone();
            edited.project.tracks[0].muted = true;
            if reconstruct {
                edited
                    .project
                    .master
                    .effects
                    .push(daw_core::EffectInstance::limiter());
            }
            output.sync(edited).unwrap();
            // Commands arrived after the callback drained its queue. Finish a
            // playing block, including the loop wrap, before applying Pause.
            realtime(|| {
                for _ in 0..512 {
                    callback.next_project_sample();
                }
            });
            output.status.publish_transport(&callback.renderer);
            let held = TransportState {
                frame: start + 312,
                playing: false,
                paused: true,
                playback_start: Some(start),
            };
            output.prepared = Some(ready(&output.preparation));
            output.drain();
            realtime(|| callback.update());
            assert_eq!(output.status.transport(), held);
            assert_eq!(output.transport_intent(), held);
            if reconstruct {
                assert!(output.preparing());
                apply_requested_plan(&mut output, &mut callback);
            }
            assert_eq!(output.applied_revision(), output.requested_revision());
            assert_eq!(output.status.transport(), held);
            assert!(callback.renderer.plan.project.tracks[0].muted);
            assert_eq!(output.resume_needs_preparation, reconstruct);

            output.play().unwrap();
            apply_requested_plan(&mut output, &mut callback);
            assert_eq!(
                callback.renderer.transport_state(),
                TransportState {
                    playing: true,
                    paused: false,
                    ..held
                }
            );
        }
    }
}

#[test]
fn loop_edit_updates_the_playing_callback() {
    for with_latency in [false, true] {
        let mut plan = tests::transport_plan();
        plan.project.transport.r#loop = daw_core::Loop {
            enabled: true,
            start_frame: 4_800,
            end_frame: 8_000,
        };
        if with_latency {
            plan.project
                .master
                .effects
                .push(daw_core::EffectInstance::limiter());
        }
        let (mut output, mut callback) = controlled_output_for_plan(48_000, plan);
        output.active_plan = Some(output.plan.clone());
        output.preparation = preparation::Worker::new(output.status.clone()).unwrap();
        callback.renderer.play();
        output.status.publish_transport(&callback.renderer);

        let mut edited = (*output.plan).clone();
        let region = &mut edited.project.transport.r#loop;
        region.start_frame = 12_000;
        region.end_frame = 13_000;
        output.sync(edited).unwrap();
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            output.drain();
            realtime(|| {
                callback.update();
                for _ in 0..512 {
                    callback.next_project_sample();
                }
            });
            output.status.publish_transport(&callback.renderer);
            output
                .status
                .rendered_frames
                .store(callback.rendered_frames, Ordering::Release);
            assert!(callback.renderer.playing);
            assert_eq!(
                callback.renderer.transport_state().playback_start,
                Some(4_800)
            );
            assert!(output.take_preparation_error().is_none());
            if output.applied_revision() == output.requested_revision() {
                break;
            }
            assert!(Instant::now() < deadline, "loop edit did not activate");
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(
            callback.renderer.plan.project.transport.r#loop,
            output.plan.project.transport.r#loop
        );
        let first = callback.renderer.playhead;
        assert!((12_000..=13_000).contains(&first));
        realtime(|| {
            for _ in 0..1_000 {
                callback.next_project_sample();
            }
        });
        assert_eq!(callback.renderer.playhead, first);
    }
}

#[test]
fn compensated_loop_edits_skip_effect_history_replay() {
    for (start, end, jumps) in [(12_000, 13_000, true), (24_000, 50_000, false)] {
        let mut plan = tests::transport_plan();
        plan.project.transport.playhead_frame = 40_000;
        plan.project.transport.r#loop = daw_core::Loop {
            enabled: true,
            start_frame: 32_000,
            end_frame: 48_000,
        };
        plan.project.tracks[0]
            .effects
            .push(daw_core::EffectInstance::shimmer_reverb());
        plan.project
            .master
            .effects
            .push(daw_core::EffectInstance::limiter());
        let (mut output, mut callback) = controlled_output_for_plan(48_000, plan);
        output.active_plan = Some(output.plan.clone());
        output.preparation = preparation::Worker::new(output.status.clone()).unwrap();
        callback.renderer.play();
        output.status.publish_transport(&callback.renderer);
        let anchor = callback.preparation_anchor();

        let mut edited = (*output.plan).clone();
        edited.project.transport.r#loop.start_frame = start;
        edited.project.transport.r#loop.end_frame = end;
        output.sync_with_mode(edited, PlaybackSeek::Exact).unwrap();
        output.prepared = Some(ready(&output.preparation));
        output.drain();
        realtime(|| callback.update());
        assert_eq!(callback.renderer.playhead, anchor.transport.frame);
        assert_eq!(
            output.retired.peek().unwrap().reprepare,
            Some(anchor),
            "the callback must return the loop edit for preparation"
        );
        // Drain can submit the retry and queue its result in the same call.
        let deadline = Instant::now() + Duration::from_secs(30);
        let prepared = loop {
            output.drain();
            if let Ok(Command::Plan(prepared)) = callback.commands.peek() {
                break prepared;
            }
            if let Some(error) = output.take_preparation_error() {
                panic!("loop {start}..{end} preparation failed: {error}");
            }
            assert!(
                Instant::now() < deadline,
                "loop {start}..{end} preparation did not reach the callback"
            );
            std::thread::sleep(Duration::from_millis(1));
        };
        assert_eq!(output.status.performance.snapshot().cache_memory[7], 0);
        let activation = prepared.activate_at;
        if jumps {
            assert!(activation.is_none());
            assert_eq!(prepared.playhead, start);
        } else {
            let clock = activation.expect("the active position needs a scheduled handoff");
            assert_eq!(
                prepared.playhead,
                anchor.transport.frame + clock - anchor.clock
            );
        }
        realtime(|| callback.update());
        if let Some(clock) = activation {
            realtime(|| {
                while callback.rendered_frames < clock {
                    callback.next_project_sample();
                }
                callback.update();
            });
        }
        assert_eq!(output.applied_revision(), output.requested_revision());
        assert_eq!(
            callback.renderer.transport_state().playback_start,
            Some(40_000)
        );
        assert!(callback.renderer.playing);
    }
}

#[test]
fn public_stop_rejects_a_full_queue_without_changing_transport_intent() {
    let (mut output, mut callback) = controlled_output(48_000);
    callback.renderer.play();
    output.status.publish_transport(&callback.renderer);
    let before = output.transport_intent();
    while !output.commands.is_full() {
        output.commands.push(Command::Play).unwrap();
    }
    assert!(output.stop().unwrap_err().contains("queue is full"));
    assert_eq!(output.transport_intent(), before);
    assert_eq!(output.prepare_revision, 0);
    realtime(|| callback.update());
    assert!(callback.renderer.playing);
}

#[test]
fn disk_audio_worker_cache_handoff_keeps_live_reads_prepared_and_callback_heap_free() {
    let resident = tests::transport_plan();
    let mut plan = resident.clone();
    let id = plan.project.assets[0].id;
    let audio = &resident.audio[&id];
    let mut writer = daw_media::DiskAudioWriter::new(audio.frame_count()).unwrap();
    writer.write(&audio.samples).unwrap();
    plan.audio.insert(
        id,
        writer
            .finish(audio.sample_rate_hz, audio.metadata.clone())
            .unwrap(),
    );
    let status = Arc::new(Status::default());
    let worker = preparation::Worker::new(status).unwrap();
    let bindings = preparation::Bindings {
        tracks: track_meters(&plan, &HashMap::new()),
        ..Default::default()
    };
    let state = TransportState {
        frame: 35_000,
        playing: true,
        paused: false,
        playback_start: Some(4800),
    };
    worker.submit(plan, bindings, Some(state));
    let mut prepared = ready(&worker).renderer;
    let mut expected = Renderer::new(resident);
    expected.prepare_transport(state);
    let deadline = Instant::now() + Duration::from_secs(15);
    for _ in 0..1024 {
        let sample = loop {
            let sample = realtime(|| prepared.next_sample());
            if !prepared.buffering() {
                break sample;
            }
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(1));
        };
        assert_eq!(sample, expected.next_sample());
        assert_eq!(prepared.playhead, expected.playhead);
    }
    assert!(prepared.source_error().is_none());
}

#[test]
fn disk_buffering_holds_the_worker_activation_clock_with_the_transport() {
    let mut plan = tests::transport_plan();
    let id = plan.project.assets[0].id;
    let audio = &plan.audio[&id];
    let mut writer = daw_media::DiskAudioWriter::new(audio.frame_count()).unwrap();
    writer.write(&audio.samples).unwrap();
    let disk = writer
        .finish(audio.sample_rate_hz, audio.metadata.clone())
        .unwrap();
    let meters = track_meters(&plan, &HashMap::new());
    let (_producer, consumer) = RingBuffer::new(4);
    let (retire, _retired) = RingBuffer::new(8);
    let mut callback = Callback::new(
        plan.clone(),
        &meters,
        consumer,
        retire,
        Arc::new(Status::default()),
        48_000,
    )
    .unwrap();
    plan.audio.insert(id, disk);
    // Withhold live preparation to make missing disk pages deterministic.
    let mut renderer = Renderer::new(plan);
    renderer.play();
    callback.renderer.renderer = renderer;
    let state = callback.renderer.transport_state();
    let clock = callback.rendered_frames;
    for _ in 0..512 {
        realtime(|| callback.next_project_sample());
    }
    assert!(callback.renderer.buffering());
    assert_eq!(callback.renderer.transport_state(), state);
    assert_eq!(callback.rendered_frames, clock);
    callback.renderer.prepare_streaming().unwrap();
    let deadline = Instant::now() + Duration::from_secs(15);
    while callback.rendered_frames == clock {
        realtime(|| callback.next_project_sample());
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(1));
    }
    assert_eq!(callback.rendered_frames, clock + 1);
    assert_eq!(callback.renderer.playhead, state.frame + 1);
}

#[test]
fn fast_seek_primes_disk_audio_at_the_destination_before_callback_install() {
    let mut plan = tests::transport_plan();
    let id = plan.project.assets[0].id;
    let audio = &plan.audio[&id];
    let mut writer = daw_media::DiskAudioWriter::new(audio.frame_count()).unwrap();
    writer.write(&audio.samples).unwrap();
    let disk = writer
        .finish(audio.sample_rate_hz, audio.metadata.clone())
        .unwrap();
    plan.audio.insert(id, disk);
    let (mut output, mut callback) = controlled_output_for_plan(48_000, plan);
    output.preparation = preparation::Worker::new(output.status.clone()).unwrap();
    callback.renderer.play();
    output.status.publish_transport(&callback.renderer);
    let destination = 40_000;
    output.seek(destination).unwrap();
    let prepared = ready(&output.preparation);
    output
        .commands
        .push(Command::Plan(prepared.renderer))
        .unwrap();
    realtime(|| {
        callback.update();
        assert_eq!(callback.renderer.playhead, destination);
        for _ in 0..output.buffer_size_frames {
            callback.next_project_sample();
            assert!(!callback.renderer.buffering());
        }
        assert_eq!(
            callback.renderer.playhead,
            destination + u64::from(output.buffer_size_frames)
        );
    });
}

#[test]
fn metronome_updates_and_callback_processing_are_allocation_free() {
    for rate in [44_100, 48_000, 96_000] {
        let (output, mut callback) = controlled_output(rate);
        callback.renderer.play();
        for enabled in [true, false, true] {
            output.set_metronome(enabled);
            realtime(|| {
                callback.update();
                for _ in 0..2048 {
                    assert!(callback.next().iter().all(|s| s.is_finite()));
                }
            });
        }
    }
}

#[test]
fn fast_play_reconstructs_the_note_at_a_midi_repeat_destination() {
    use daw_core::*;

    let mut plan = modulated_note_plan();
    let project = &mut plan.project;
    project.edit(Edit::SetTempo { bpm: 94.0 }).unwrap();
    project.transport.r#loop.enabled = false;
    project.tracks[0].instrument.as_mut().unwrap().layers[0]
        .amplitude
        .present = true;
    let clip_id = project.tracks[0].clips[0].id;
    project
        .edit(Edit::ReplaceMidiPattern {
            clip_id,
            pattern: MidiPattern {
                length_ticks: 15_360,
                notes: vec![MidiNote {
                    id: Id::new_v4(),
                    start_tick: 0,
                    length_ticks: 3_840,
                    pitch: 40,
                    velocity: 100,
                }],
            },
        })
        .unwrap();
    let repeat_length = project.midi_frame(15_360) - 1;
    let clip = &mut project.tracks[0].clips[0];
    clip.length_frames = repeat_length * 2;
    clip.repeat = Some(ClipLoop {
        length_frames: repeat_length,
        phase_frame: 0,
    });
    let held_frame = repeat_length + 2;
    let released_frame = repeat_length + project.midi_frame(3_840) + 2;
    project.validate().unwrap();

    for (destination, jump, sounds) in [
        (held_frame, false, true),
        (released_frame, false, false),
        (held_frame, true, false),
    ] {
        let mut plan = plan.clone();
        plan.project.transport.playhead_frame = if jump { 0 } else { destination };
        let (mut output, mut callback) = controlled_output_for_plan(48_000, plan);
        output.preparation = preparation::Worker::new(output.status.clone()).unwrap();
        if jump {
            callback.renderer.play();
        }
        output.status.publish_transport(&callback.renderer);
        if jump {
            output.seek(destination).unwrap();
        } else {
            output.play().unwrap();
        }
        let revision = output.requested_revision();
        let deadline = Instant::now() + Duration::from_secs(10);
        while output.applied_revision() != revision {
            output.drain();
            realtime(|| callback.update());
            assert!(
                Instant::now() < deadline,
                "Fast destination did not activate"
            );
            std::thread::sleep(Duration::from_millis(1));
        }
        assert_eq!(callback.renderer.playhead, destination);
        assert!(callback.renderer.playing);
        let peak = realtime(|| {
            (0..1024)
                .flat_map(|_| callback.next_project_sample())
                .map(f32::abs)
                .fold(0.0, f32::max)
        });
        if sounds {
            assert!(
                peak > 0.001,
                "the held MIDI note must play, peak was {peak}"
            );
        } else {
            assert_eq!(peak, 0.0, "unexpected prior note at frame {destination}");
        }
    }
}

#[test]
fn seek_mode_applies_to_fresh_playback_and_playing_jumps() {
    #[derive(Clone, Copy, Debug)]
    enum Start {
        SavedPosition,
        StoppedSeek,
        PausedSeek,
        PlayingSeek,
    }

    let destination = 6_400;
    for start in [
        Start::SavedPosition,
        Start::StoppedSeek,
        Start::PausedSeek,
        Start::PlayingSeek,
    ] {
        for mode in PlaybackSeek::ALL {
            let mut plan = tests::transport_plan();
            plan.project.tracks[0].clips[0].length_frames = 4_800;
            plan.project.tracks[0]
                .effects
                .push(daw_core::EffectInstance::ambient_reverb());
            if matches!(start, Start::SavedPosition) {
                plan.project.transport.playhead_frame = destination;
            }
            let (mut output, mut callback) = controlled_output_for_plan(48_000, plan);
            output.preparation = preparation::Worker::new(output.status.clone()).unwrap();
            if matches!(start, Start::PausedSeek | Start::PlayingSeek) {
                callback.renderer.play();
            }
            output.status.publish_transport(&callback.renderer);

            if matches!(start, Start::PausedSeek) {
                output.pause().unwrap();
                realtime(|| callback.update());
            }
            if matches!(start, Start::PlayingSeek) {
                match mode {
                    PlaybackSeek::Fast => output.seek(destination),
                    PlaybackSeek::Exact => output.seek_with_mode(destination, mode),
                }
                .unwrap();
            } else {
                if matches!(start, Start::StoppedSeek | Start::PausedSeek) {
                    output.seek(destination).unwrap();
                }
                match mode {
                    PlaybackSeek::Fast => output.play(),
                    PlaybackSeek::Exact => output.play_with_mode(mode),
                }
                .unwrap();
            }

            let revision = output.requested_revision();
            let deadline = Instant::now() + Duration::from_secs(10);
            while output.applied_revision() != revision {
                output.drain();
                realtime(|| callback.update());
                assert!(
                    Instant::now() < deadline,
                    "{start:?} {mode:?} did not activate"
                );
                std::thread::sleep(Duration::from_millis(1));
            }
            assert_eq!(callback.renderer.playhead, destination);
            assert!(callback.renderer.playing);
            let mut peak = 0.0f32;
            for i in 0..4096 {
                let sample = realtime(|| callback.next_project_sample());
                if i >= 240 {
                    peak = peak.max(sample[0].abs()).max(sample[1].abs());
                }
            }
            match mode {
                PlaybackSeek::Fast => assert_eq!(peak, 0.0, "{start:?} retained an old tail"),
                PlaybackSeek::Exact => {
                    assert!(
                        peak > 0.0001,
                        "{start:?} expected a reconstructed tail, got {peak}"
                    );
                }
            }
        }
    }
}

#[test]
fn paused_seek_is_silent_and_play_reconstructs_exact_history_before_resuming() {
    let (mut output, mut callback) = controlled_output(48_000);
    let mut plan = (*output.plan).clone();
    plan.project.tracks[0]
        .effects
        .push(daw_core::EffectInstance::auto_filter());
    output.plan = Arc::new(plan);
    output.preparation = preparation::Worker::new(output.status.clone()).unwrap();
    callback.renderer.play();
    output.status.publish_transport(&callback.renderer);
    output.pause().unwrap();
    realtime(|| callback.update());
    for _ in 0..512 {
        realtime(|| callback.next_project_sample());
    }
    output.seek(12000).unwrap();
    let mut edited = (*output.plan).clone();
    edited.project.tracks[0].gain_db = -3.0;
    output.sync(edited).unwrap();
    let paused_revision = output.prepare_revision;
    let stopped = ready(&output.preparation);
    output
        .commands
        .push(Command::Plan(stopped.renderer))
        .unwrap();
    realtime(|| callback.update());
    assert!(callback.renderer.transport_state().paused);
    assert!(output.resume_needs_preparation);
    output.play_with_mode(PlaybackSeek::Exact).unwrap();
    assert!(output.prepare_revision > paused_revision);
    let state = output.transport_intent();
    assert_eq!(state.frame, 12000);
    assert_eq!(state.playback_start, Some(4800));
    let playing = ready(&output.preparation);
    output
        .commands
        .push(Command::Plan(playing.renderer))
        .unwrap();
    realtime(|| callback.update());
    let mut reference = Renderer::new((*output.plan).clone());
    reference.prepare_transport(state);
    for index in 0..2048 {
        let actual = realtime(|| callback.next_project_sample());
        let expected = reference.next_sample();
        if index > 512 {
            assert_eq!(actual, expected);
        }
    }
    // An ordinary pause can still resume its retained playback history directly.
    output.status.publish_transport(&callback.renderer);
    output.pause().unwrap();
    realtime(|| callback.update());
    assert!(!output.resume_needs_preparation);
    output.play().unwrap();
    realtime(|| callback.update());
    assert!(callback.renderer.playing);
    assert!(output.preparation.take().is_none());
}

#[test]
fn presentation_edits_adopt_the_model_without_issuing_an_audio_revision() {
    let plan = modulated_note_plan();
    let (mut output, mut callback) = controlled_output_for_plan(48_000, plan.clone());
    output.active_plan = Some(output.plan.clone());
    callback.renderer.play();
    output.status.publish_transport(&callback.renderer);

    let mut edited = plan.clone();
    edited.project.tracks[0].name = "Renamed track".into();
    edited.project.tracks[0].clips[0].name = "Renamed clip".into();
    edited.project.tracks[0].clips[0].color = Some(daw_core::RgbColor {
        r: 12,
        g: 24,
        b: 36,
    });
    edited.project.tracks[0].midi_options.root = Some(5);
    output
        .sync_with_mode(edited.clone(), PlaybackSeek::Exact)
        .unwrap();
    assert_eq!(output.requested_revision(), 0);
    assert_eq!(output.plan.project, edited.project);
    assert!(output.current_plan_published());
    output
        .sync_with_mode(plan.clone(), PlaybackSeek::Fast)
        .unwrap();
    assert_eq!(output.requested_revision(), 0);
    assert_eq!(output.plan.project, plan.project);

    let mut pending = plan.clone();
    pending.project.tracks[0].muted = true;
    output.sync(pending.clone()).unwrap();
    let requested = output.requested_revision();
    pending.project.tracks[0].clips[0].name = "Rename during pending edit".into();
    output.sync(pending.clone()).unwrap();
    assert_eq!(output.requested_revision(), requested);
    assert_eq!(output.applied_revision(), 0);
    assert!(!output.current_plan_published());
    assert_eq!(output.plan.project, pending.project);
    assert_eq!(output.status.performance.snapshot().presentation_edits, 3);
    let deadline = Instant::now() + Duration::from_secs(5);
    while !output.current_plan_published() {
        output.drain();
        realtime(|| callback.update());
        assert!(
            Instant::now() < deadline,
            "pending mixer edit never published"
        );
        std::thread::sleep(Duration::from_millis(1));
    }
    assert_eq!(output.applied_revision(), requested);
    assert!(callback.renderer.plan.project.tracks[0].muted);
    assert_eq!(output.plan.project, pending.project);
    pending
        .project
        .master
        .effects
        .push(daw_core::EffectInstance::drive());
    output.sync(pending).unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    while !output.current_plan_published() {
        output.drain();
        realtime(|| callback.update());
        assert!(
            Instant::now() < deadline,
            "metadata blocked the active effect update"
        );
        std::thread::sleep(Duration::from_millis(1));
    }
    assert_eq!(
        output.status.performance.snapshot().renderer_constructions,
        0
    );
}

fn future_velocity_plans() -> (RenderPlan, RenderPlan, u64) {
    let mut base = modulated_note_plan();
    base.project.transport.r#loop.enabled = false;
    let earlier_asset = base.project.tracks[0].clips[0].asset_id;
    let earlier = base
        .project
        .assets
        .iter_mut()
        .find(|asset| asset.id == earlier_asset)
        .unwrap()
        .midi_pattern
        .as_mut()
        .unwrap();
    earlier.notes[0].length_ticks = 3800;
    earlier.notes.push(daw_core::MidiNote {
        id: Id::new_v4(),
        start_tick: 2400,
        length_ticks: 900,
        pitch: 55,
        velocity: 85,
    });
    let track = base.project.tracks[0].id;
    let frame = 96_000;
    let clip = base.project.add_midi_pattern(track, frame).unwrap();
    let asset = base.project.tracks[0]
        .clips
        .iter()
        .find(|c| c.id == clip)
        .unwrap()
        .asset_id;
    let pattern = base
        .project
        .assets
        .iter_mut()
        .find(|a| a.id == asset)
        .unwrap()
        .midi_pattern
        .as_mut()
        .unwrap();
    pattern.notes.push(daw_core::MidiNote {
        id: Id::new_v4(),
        start_tick: 0,
        length_ticks: 480,
        pitch: 48,
        velocity: 35,
    });
    let mut edited = base.clone();
    edited
        .project
        .assets
        .iter_mut()
        .find(|a| a.id == asset)
        .unwrap()
        .midi_pattern
        .as_mut()
        .unwrap()
        .notes[0]
        .velocity = 110;
    (base, edited, frame)
}

#[test]
fn future_velocity_publishes_without_a_renderer_and_keeps_the_unchanged_prefix() {
    for (mode, prefix) in [(PlaybackSeek::Fast, 512), (PlaybackSeek::Exact, 83_000)] {
        let (base, edited, first) = future_velocity_plans();
        let (mut output, mut callback) = controlled_output_for_plan(48_000, base.clone());
        output.active_plan = Some(output.plan.clone());
        callback.renderer.play();
        let mut reference = daw_engine::Renderer::new(edited.clone());
        reference.play();
        realtime(|| {
            for _ in 0..prefix {
                assert_eq!(callback.next_project_sample(), reference.next_sample());
            }
        });
        output.sync_with_mode(edited, mode).unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        while output.applied_revision() != output.requested_revision() {
            output.drain();
            realtime(|| callback.update());
            assert!(Instant::now() < deadline, "future velocity never published");
            std::thread::sleep(Duration::from_millis(1));
        }
        realtime(|| {
            for _ in prefix..first + 640 {
                assert_eq!(callback.next_project_sample(), reference.next_sample());
            }
        });
        let perf = output.status.performance.snapshot();
        assert_eq!(perf.future_schedule_updates, 1);
        assert_eq!(perf.renderer_constructions, 0);
    }
}

#[test]
fn future_velocity_at_the_input_frontier_requests_reconstruction() {
    let (base, edited, first) = future_velocity_plans();
    let (mut output, mut callback) = controlled_output_for_plan(48_000, base);
    output.active_plan = Some(output.plan.clone());
    callback.renderer.play();
    output.sync_with_mode(edited, PlaybackSeek::Exact).unwrap();
    let revision = output.requested_revision();
    realtime(|| {
        for _ in 0..first {
            callback.next_project_sample();
        }
    });
    let deadline = Instant::now() + Duration::from_secs(5);
    while output.status.performance.snapshot().future_schedule_misses == 0 {
        output.drain();
        realtime(|| callback.update());
        assert!(
            Instant::now() < deadline,
            "expired schedule candidate never checked"
        );
        std::thread::sleep(Duration::from_millis(1));
    }
    output.drain();
    assert_ne!(output.requested_revision(), revision);
    assert_ne!(output.applied_revision(), output.requested_revision());
    assert!(callback.renderer.playing);
}
