use daw_core::*;
use daw_engine::{RenderPlan, Renderer};
use std::cell::Cell;
use std::collections::HashMap;
#[path = "support/allocations.rs"]
mod allocations;
use allocations::{ALLOCATIONS, CountingAllocator, TRACK_ALLOCATIONS};

#[global_allocator]
static ALLOCATOR: CountingAllocator<false> = CountingAllocator;
#[path = "support/midi_plan.rs"]
mod midi_fixture;
use midi_fixture::plan;

#[test]
fn oscillator_glide_matches_live_playback_and_offline_ranges_without_callback_allocations() {
    let off = plan(Waveform::Sine, 48_000);
    let onset = off.project.midi_frame(480) as usize;
    let mut neutral = vec![[0.0; 2]; onset + 5000];
    Renderer::new(off.clone()).render_offline(&mut neutral);
    let mut configured = off.clone();
    let layer = &mut configured.project.tracks[0]
        .instrument
        .as_mut()
        .unwrap()
        .layers[0];
    layer.oscillator_glide.glide_time_ms = 100;
    configured.project.validate().unwrap();
    let mut expected = vec![[0.0; 2]; neutral.len()];
    Renderer::new(configured.clone()).render_offline(&mut expected);
    assert_eq!(&expected[..onset], &neutral[..onset]);
    assert_ne!(&expected[onset..], &neutral[onset..]);

    let mut range = [[0.0; 2]; 128];
    configured.render((onset + 800) as u64, &mut range);
    assert_eq!(range, expected[onset + 800..onset + 928]);
    let mut live = Renderer::new(configured);
    live.play();
    let mut actual = vec![[0.0; 2]; expected.len()];
    ALLOCATIONS.with(|count| count.set(0));
    TRACK_ALLOCATIONS.with(|track| track.set(true));
    for sample in &mut actual {
        *sample = live.next_sample();
    }
    TRACK_ALLOCATIONS.with(|track| track.set(false));
    assert_eq!(ALLOCATIONS.with(Cell::get), 0);
    assert_eq!(&actual[onset..], &expected[onset..]);
}

#[test]
fn oscillator_glide_wraps_clip_repeats_and_transport_loops_without_allocating() {
    let base = plan(Waveform::Sine, 48_000);
    // Both notes end before the loop boundary, so a release tail cannot
    // account for a change in the first note after wrapping.
    let span = base.project.midi_frame(2400);
    let seam = span as usize;
    for transport in [false, true] {
        let mut off = base.clone();
        if transport {
            off.project.transport.r#loop = Loop {
                enabled: true,
                start_frame: 0,
                end_frame: span,
            };
        } else {
            let clip = &mut off.project.tracks[0].clips[0];
            clip.length_frames = 2 * span;
            clip.repeat = Some(ClipLoop {
                length_frames: span,
                phase_frame: 0,
            });
        }
        let mut on = off.clone();
        on.project.tracks[0].instrument.as_mut().unwrap().layers[0]
            .oscillator_glide
            .glide_time_ms = 100;
        let play = |plan: RenderPlan| {
            plan.project.validate().unwrap();
            let mut renderer = Renderer::new(plan);
            let mut output = vec![[0.0; 2]; seam + 1024];
            renderer.play();
            ALLOCATIONS.with(|count| count.set(0));
            TRACK_ALLOCATIONS.with(|track| track.set(true));
            for sample in &mut output {
                *sample = renderer.next_sample();
            }
            TRACK_ALLOCATIONS.with(|track| track.set(false));
            assert_eq!(ALLOCATIONS.with(Cell::get), 0);
            output
        };
        let neutral = play(off);
        let wrapped = play(on.clone());
        assert_eq!(&wrapped[..1024], &neutral[..1024]);
        assert_ne!(
            &wrapped[seam + 512..],
            &neutral[seam + 512..],
            "transport loop = {transport}"
        );
        if !transport {
            let mut chased = [[0.0; 2]; 512];
            on.render(span + 512, &mut chased);
            assert_eq!(chased, wrapped[seam + 512..]);
        }
    }
}

#[test]
fn oscillator_glide_carries_between_touching_clips_without_looping() {
    let base = plan(Waveform::Sine, 48_000);
    let clip_length = base.project.midi_frame(2400);
    for gap in [0, base.project.midi_frame(480)] {
        let mut off = base.clone();
        let clips = &mut off.project.tracks[0].clips;
        clips[0].length_frames = clip_length;
        let mut next = clips[0].clone();
        next.id = Id::new_v4();
        next.start_frame = clip_length + gap;
        clips.push(next);
        off.project.validate().unwrap();

        let mut on = off.clone();
        on.project.tracks[0].instrument.as_mut().unwrap().layers[0]
            .oscillator_glide
            .glide_time_ms = 100;
        let entry = (clip_length + gap) as usize;
        let mut neutral = vec![[0.0; 2]; entry + 1024];
        let mut expected = neutral.clone();
        Renderer::new(off).render_offline(&mut neutral);
        Renderer::new(on.clone()).render_offline(&mut expected);
        assert_eq!(&expected[..1024], &neutral[..1024]);
        assert_eq!(expected[entry + 512..] != neutral[entry + 512..], gap == 0);

        let mut chased = [[0.0; 2]; 512];
        on.render(entry as u64 + 512, &mut chased);
        assert_eq!(chased, expected[entry + 512..]);
        let mut live = Renderer::new(on);
        live.play();
        let mut actual = vec![[0.0; 2]; expected.len()];
        ALLOCATIONS.with(|count| count.set(0));
        TRACK_ALLOCATIONS.with(|track| track.set(true));
        for sample in &mut actual {
            *sample = live.next_sample();
        }
        TRACK_ALLOCATIONS.with(|track| track.set(false));
        assert_eq!(ALLOCATIONS.with(Cell::get), 0);
        assert_eq!(&actual[entry..], &expected[entry..]);
    }
}

#[test]
fn layer_meters_follow_stereo_bus_mix_and_output_before_track_controls_without_allocations() {
    for effects in [false, true] {
        for mode in ["normal", "muted", "solo", "clip-gain"] {
            let mut p = plan(Waveform::Sine, 48_000);
            let track = p.project.tracks[0].id;
            let instrument = p.project.tracks[0].instrument.as_mut().unwrap();
            let mut peer = InstrumentLayerSettings::duplicate_group(&[&instrument.layers[0]])
                .pop()
                .unwrap();
            instrument.layers[0].pan = -1.0;
            instrument.layers[0].gain_db = -6.0;
            instrument.layers[0].muted = mode == "muted";
            instrument.layers[0].soloed = mode == "solo";
            peer.pan = 1.0;
            peer.gain_db = -9.0;
            if effects {
                instrument.layers[0]
                    .effects
                    .push(EffectInstance::equalizer());
            }
            let ids = [instrument.layers[0].id, peer.id, instrument.main.id];
            instrument.layers.push(peer);
            instrument.main.gain_db = -6.0;
            p.project.tracks[0].pan = -1.0;
            p.project.tracks[0].gain_db = -12.0;
            p.project.master.gain_db = -12.0;
            if mode == "clip-gain" {
                p.project.tracks[0].clips[0].gain_db = -6.0;
            }
            let mut renderer = Renderer::new(p.clone());
            renderer.play();
            for _ in 0..512 {
                renderer.next_sample();
            }
            renderer.reset_track_peaks();
            ALLOCATIONS.with(|c| c.set(0));
            TRACK_ALLOCATIONS.with(|c| c.set(true));
            for _ in 0..2048 {
                let audio = renderer.next_sample();
                assert_eq!(
                    audio[1], 0.0,
                    "track pan removes right output, independently of bus meters"
                );
                assert_eq!(renderer.layer_peaks().count(), 3);
            }
            TRACK_ALLOCATIONS.with(|c| c.set(false));
            assert_eq!(ALLOCATIONS.with(Cell::get), 0);
            let peaks: HashMap<_, _> = renderer.layer_peaks().collect();
            let left = peaks[&(track, ids[0])];
            let right = peaks[&(track, ids[1])];
            let output = peaks[&(track, ids[2])];
            assert_eq!(left[1], 0.0);
            assert_eq!(right[0], 0.0);
            assert_eq!(left[0] == 0.0, mode == "muted");
            assert_eq!(right[1] == 0.0, mode == "solo");
            for (actual, expected) in output
                .into_iter()
                .zip([left[0], right[1]].map(|v| v * linear_gain(-6.0)))
            {
                assert!(
                    (actual - expected).abs() < 1e-6,
                    "Output must meter its post-gain layer sum"
                );
            }
            let mut reference = Renderer::new(p);
            let mut audio = vec![[0.0; 2]; 2560];
            reference.render_offline(&mut audio);
            let expected = audio.iter().map(|s| s[0].abs()).fold(0.0_f32, f32::max);
            assert!((output[0] * linear_gain(-24.0) - expected).abs() < 1e-6);
            renderer.reset_track_peaks();
            assert!(renderer.layer_peaks().all(|(_, peak)| peak == [0.0; 2]));
        }
    }
}
#[test]
fn oscillator_output_is_finite_nonzero_and_independent_of_block_size_at_all_rates() {
    for rate in SAMPLE_RATES {
        for waveform in Waveform::ALL {
            let plan = plan(waveform, rate);
            let count = rate as usize;
            let mut expected = vec![[0.0; 2]; count];
            Renderer::new(plan.clone()).render_offline(&mut expected);
            assert!(
                expected
                    .iter()
                    .all(|s| s.iter().all(|x| x.is_finite() && x.abs() < 1.0))
            );
            assert!(expected.iter().any(|s| s[0].abs() > 0.05));
            for size in BUFFER_SIZES {
                let mut renderer = Renderer::new(plan.clone());
                let mut actual = vec![[0.0; 2]; count];
                for block in actual.chunks_mut(size as usize) {
                    renderer.render_offline(block);
                }
                assert_eq!(actual, expected);
            }
        }
    }
}
#[test]
fn playback_matches_export_after_start_ramp_and_pause_preserves_voice_state() {
    let plan = plan(Waveform::Sine, 48_000);
    let mut live = Renderer::new(plan.clone());
    live.play();
    let mut offline = Renderer::new(plan.clone());
    let mut expected = [[0.0; 2]; 500];
    offline.render_offline(&mut expected);
    for (index, sample) in expected.iter().enumerate() {
        let actual = live.next_sample();
        if index >= 240 {
            assert_eq!(actual, *sample);
        }
    }
    live.pause();
    let position = live.playhead;
    for _ in 0..300 {
        live.next_sample();
    }
    assert_eq!(live.playhead, position);
    live.play();
    for _ in 0..300 {
        live.next_sample();
    }
    let mut continuation = [[0.0; 2]; 300];
    offline.render_offline(&mut continuation);
    assert_eq!(live.next_sample(), {
        let mut s = [[0.0; 2]; 1];
        offline.render_offline(&mut s);
        s[0]
    });
    live.seek(0);
    live.stop();
    assert!(!live.playing);
}
#[test]
fn callbacks_note_events_seek_loop_and_renderer_replacement_do_not_allocate() {
    for waveform in Waveform::ALL {
        let mut plan = plan(waveform, 48_000);
        plan.project.tracks[0].instrument.as_mut().unwrap().layers[0]
            .oscillators
            .extend([
                OscillatorSettings {
                    waveform: Waveform::Triangle,
                    transpose: -12,
                    gain_db: -6.0,
                    muted: true,
                    ..Default::default()
                },
                OscillatorSettings {
                    waveform: Waveform::Saw,
                    transpose: 12,
                    gain_db: -18.0,
                    ..Default::default()
                },
            ]);
        plan.project.transport.r#loop = Loop {
            enabled: true,
            start_frame: 0,
            end_frame: 48_000,
        };
        let mut second = InstrumentLayerSettings::default();
        second.oscillators.push(OscillatorSettings::default());
        second.install_amplitude_envelope();
        plan.project.tracks[0]
            .instrument
            .as_mut()
            .unwrap()
            .layers
            .push(second);
        let mut renderer = Renderer::new(plan.clone());
        plan.project.tracks[0].instrument.as_mut().unwrap().layers[0].oscillators[0].gain_db = -3.0;
        plan.project.tracks[0].instrument.as_mut().unwrap().layers[0].oscillators[1].muted = false;
        plan.project.tracks[0].instrument.as_mut().unwrap().layers[0].oscillators[0].transpose = 12;
        plan.project.tracks[0].instrument.as_mut().unwrap().layers[0].envelopes[0].settings =
            EnvelopeSettings::default();
        plan.project.tracks[0].instrument.as_mut().unwrap().layers[1].oscillators[0].gain_db =
            -18.0;
        plan.project.tracks[0].instrument.as_mut().unwrap().layers[1].envelopes[0]
            .settings
            .release
            .time_ms = 400.0;
        plan.project.tracks[0].instrument.as_mut().unwrap().layers[0].gain_db = -9.0;
        plan.project.tracks[0].instrument.as_mut().unwrap().layers[0].pan = -0.6;
        plan.project.tracks[0].instrument.as_mut().unwrap().layers[1].soloed = true;
        let mut updated = Renderer::new(plan);
        ALLOCATIONS.with(|count| count.set(0));
        TRACK_ALLOCATIONS.with(|enabled| enabled.set(true));
        renderer.play();
        for _ in 0..60_000 {
            renderer.next_sample();
        }
        renderer.pause();
        for _ in 0..512 {
            renderer.next_sample();
        }
        updated.inherit(&mut renderer);
        updated.seek(12_000);
        updated.play();
        for _ in 0..512 {
            updated.next_sample();
        }
        updated.stop();
        TRACK_ALLOCATIONS.with(|enabled| enabled.set(false));
        assert_eq!(ALLOCATIONS.with(Cell::get), 0);
    }
}

#[test]
fn instrument_layers_sum_independent_envelopes_and_sources_and_empty_tracks_are_silent() {
    let mut combined = plan(Waveform::Sine, 48_000);
    let instrument = combined.project.tracks[0].instrument.as_mut().unwrap();
    instrument.layers[0].envelopes[0].settings.release.time_ms = 250.0;
    let mut second = InstrumentLayerSettings::default();
    second.oscillators.push(OscillatorSettings {
        waveform: Waveform::Triangle,
        transpose: -12,
        gain_db: -18.0,
        ..Default::default()
    });
    second.install_amplitude_envelope();
    second.envelopes[0].settings.attack.time_ms = 35.0;
    second.envelopes[0].settings.sustain = 0.35;
    second.envelopes[0].settings.release.time_ms = 900.0;
    instrument.layers.push(second);
    instrument.layers.push(InstrumentLayerSettings::default());
    for start in [0, 18_000, 49_000] {
        let mut expected = vec![[0.0; 2]; 48_000];
        for layer in &combined.project.tracks[0]
            .instrument
            .as_ref()
            .unwrap()
            .layers
        {
            let mut single = combined.clone();
            single.project.tracks[0].instrument.as_mut().unwrap().layers = vec![layer.clone()];
            let mut renderer = Renderer::new(single);
            renderer.seek(start);
            let mut samples = vec![[0.0; 2]; expected.len()];
            renderer.render_offline(&mut samples);
            for (sum, sample) in expected.iter_mut().zip(samples) {
                for ch in 0..2 {
                    sum[ch] += sample[ch];
                }
            }
        }
        let mut renderer = Renderer::new(combined.clone());
        renderer.seek(start);
        let mut actual = vec![[0.0; 2]; expected.len()];
        for block in actual.chunks_mut(127) {
            renderer.render_offline(block);
        }
        assert!(
            actual
                .iter()
                .zip(expected)
                .all(|(a, e)| (0..2).all(|ch| (a[ch] - e[ch]).abs() < 1e-6))
        );
        assert!(actual.iter().any(|sample| sample[0].abs() > 1e-5));
    }
    combined.project.tracks[0].instrument = Some(InstrumentSettings::default());
    let mut samples = vec![[1.0; 2]; 96_000];
    Renderer::new(combined).render_offline(&mut samples);
    assert!(samples.iter().all(|s| *s == [0.0; 2]));
}

#[test]
fn adsr_playback_matches_export_and_block_sizes_at_all_project_rates() {
    for rate in SAMPLE_RATES {
        let mut plan = plan(Waveform::Sine, rate);
        let envelope = &mut plan.project.tracks[0].instrument.as_mut().unwrap().layers[0].envelopes
            [0]
        .settings;
        *envelope = EnvelopeSettings::default();
        envelope.attack.shape = CurveShape::Logarithmic;
        envelope.attack.time_ms = 35.0;
        envelope.decay.shape = CurveShape::SCurve;
        envelope.sustain = 0.4;
        envelope.release.time_ms = 300.0;
        let mut expected = vec![[0.0; 2]; rate as usize];
        Renderer::new(plan.clone()).render_offline(&mut expected);
        for size in BUFFER_SIZES {
            let mut renderer = Renderer::new(plan.clone());
            let mut actual = vec![[0.0; 2]; expected.len()];
            for block in actual.chunks_mut(size as usize) {
                renderer.render_offline(block);
            }
            assert_eq!(actual, expected);
        }
        let mut live = Renderer::new(plan);
        live.play();
        for (frame, expected) in expected.iter().enumerate() {
            let actual = live.next_sample();
            if frame >= (rate / 200) as usize {
                assert_eq!(actual, *expected);
            }
        }
    }
}

#[test]
fn live_envelope_edits_preserve_oscillator_phase_and_current_envelope_progress() {
    use daw_envelope::Envelope;
    use daw_oscillator::Oscillator;
    use daw_unit_core::{ProcessingContext, SourceUnit};
    let mut plan = plan(Waveform::Sine, 48_000);
    plan.project
        .assets
        .last_mut()
        .unwrap()
        .midi_pattern
        .as_mut()
        .unwrap()
        .notes
        .truncate(1);
    let mut settings = EnvelopeSettings::default();
    settings.attack.time_ms = 200.0;
    plan.project.tracks[0].instrument.as_mut().unwrap().layers[0].envelopes[0].settings = settings;
    let context = ProcessingContext {
        sample_rate_hz: 48_000,
        max_block_frames: 512,
    };
    let mut source = Oscillator::new(Waveform::Sine, context);
    source.reset();
    source.set_frequency(440.0);
    let mut envelope = Envelope::new(settings, context);
    envelope.note_on();
    let mut live = Renderer::new(plan.clone());
    live.play();
    for _ in 0..3000 {
        live.next_sample();
        source.next_sample();
        envelope.next_sample();
    }
    let gain = linear_gain(-12.0);
    let pan = daw_engine::pan_coefficients(0.0, true);
    for stage in 0..4 {
        match stage {
            0 => {
                settings.attack.time_ms = 100.0;
                settings.attack.shape = CurveShape::Exponential;
            }
            1 => {
                settings.attack.amount = 0.9;
                settings.decay.shape = CurveShape::SCurve;
            }
            2 => {
                settings.sustain = 0.25;
            }
            _ => {
                settings.release.time_ms = 1500.0;
            }
        }
        plan.project.tracks[0].instrument.as_mut().unwrap().layers[0].envelopes[0].settings =
            settings;
        let mut next = Renderer::new(plan.clone());
        next.inherit(&mut live);
        live = next;
        envelope.set_settings(settings);
        for _ in 0..2000 {
            let expected = source.next_sample() * envelope.next_sample() * gain;
            let actual = live.next_sample();
            for ch in 0..2 {
                assert!((actual[ch] - expected * pan[ch]).abs() < 2e-6);
            }
        }
    }
}

#[test]
fn overlapping_release_tails_have_independent_note_envelopes() {
    let mut combined = plan(Waveform::Sine, 48_000);
    combined.project.tracks[0]
        .instrument
        .as_mut()
        .unwrap()
        .layers[0]
        .envelopes[0]
        .settings = EnvelopeSettings::default();
    let clip = combined.project.tracks[0].clips[0].id;
    let notes: Vec<_> = [0, 120, 240]
        .into_iter()
        .enumerate()
        .map(|(index, start_tick)| MidiNote {
            id: Id::from_u128(index as u128 + 50),
            start_tick,
            length_ticks: 60,
            pitch: 60 + index as u8 * 4,
            velocity: 100,
        })
        .collect();
    combined
        .project
        .edit(Edit::ReplaceMidiPattern {
            clip_id: clip,
            pattern: MidiPattern {
                length_ticks: 3840,
                notes: notes.clone(),
            },
        })
        .unwrap();
    let mut actual = vec![[0.0; 2]; 20_000];
    Renderer::new(combined.clone()).render_offline(&mut actual);
    let mut expected = vec![[0.0; 2]; actual.len()];
    for note in notes {
        let mut single = combined.clone();
        single
            .project
            .edit(Edit::ReplaceMidiPattern {
                clip_id: clip,
                pattern: MidiPattern {
                    length_ticks: 3840,
                    notes: vec![note],
                },
            })
            .unwrap();
        let mut samples = vec![[0.0; 2]; expected.len()];
        Renderer::new(single).render_offline(&mut samples);
        for (sum, sample) in expected.iter_mut().zip(samples) {
            for ch in 0..2 {
                sum[ch] += sample[ch];
            }
        }
    }
    assert!(
        actual
            .iter()
            .zip(expected)
            .all(|(a, b)| (0..2).all(|ch| (a[ch] - b[ch]).abs() < 1e-6))
    );
    assert!(
        actual[10_000..12_000]
            .iter()
            .any(|sample| sample[0].abs() > 1e-4)
    );
    assert!(actual[18_000..].iter().all(|sample| *sample == [0.0; 2]));
}

#[test]
fn live_pitch_edits_follow_a_continuous_source_without_restarting_notes() {
    use daw_oscillator::Oscillator;
    use daw_unit_core::{ProcessingContext, SourceUnit};
    for rate in SAMPLE_RATES {
        for waveform in Waveform::ALL
            .into_iter()
            .filter(|waveform| waveform.noise_type().is_none())
        {
            let mut edited = plan(waveform, rate);
            let gain = linear_gain(-12.0);
            let pan = daw_engine::pan_coefficients(0.0, true);
            let mut source = Oscillator::new(
                waveform,
                ProcessingContext {
                    sample_rate_hz: rate,
                    max_block_frames: edited.project.buffer_size_frames,
                },
            );
            source.reset();
            source.set_frequency(440.0);
            let mut live = Renderer::new(edited.clone());
            live.play();
            for _ in 0..4096 {
                live.next_sample();
                source.next_sample();
            }
            let mut frequency = 440.0;
            for pitch in [12, 24, -12, -48, 48, 0] {
                edited.project.tracks[0].instrument.as_mut().unwrap().layers[0].oscillators[0]
                    .transpose = pitch;
                let mut next = Renderer::new(edited.clone());
                next.inherit(&mut live);
                live = next;
                let target = 440.0 * 2.0_f32.powf(f32::from(pitch) / 12.0);
                // Retarget an unfinished ramp, as a fast knob drag does.
                let ramp_frames = rate / 200;
                let frames = if pitch == -48 || pitch == 48 || pitch == 0 {
                    ramp_frames + 128
                } else {
                    53
                };
                for frame in 0..frames {
                    if frame < ramp_frames {
                        frequency += (target - frequency) / (ramp_frames - frame) as f32;
                    }
                    source.set_frequency(frequency);
                    let expected = source.next_sample() * gain;
                    let actual = live.next_sample();
                    for ch in 0..2 {
                        assert!(
                            (actual[ch] - expected * pan[ch]).abs() < 2e-6,
                            "{rate} Hz, {waveform:?}, pitch {pitch}: {} != {}",
                            actual[ch],
                            expected * pan[ch]
                        );
                    }
                }
                if frames >= ramp_frames {
                    assert_eq!(frequency, target);
                }
            }
        }
    }
}

#[test]
fn repeated_source_gain_edits_preserve_pitch_phase_and_other_sources() {
    for rate in SAMPLE_RATES {
        for waveform in Waveform::ALL {
            let mut edited = plan(waveform, rate);
            edited.project.tracks[0].instrument.as_mut().unwrap().layers[0]
                .oscillators
                .push(OscillatorSettings {
                    waveform: Waveform::Triangle,
                    transpose: 12,
                    gain_db: -18.0,
                    ..Default::default()
                });
            let mut first = edited.clone();
            first.project.tracks[0].instrument.as_mut().unwrap().layers[0].oscillators[1].muted =
                true;
            let mut second = edited.clone();
            second.project.tracks[0].instrument.as_mut().unwrap().layers[0].oscillators[0].muted =
                true;
            let mut first = Renderer::new(first);
            let mut second = Renderer::new(second);
            let mut live = Renderer::new(edited.clone());
            live.play();
            first.play();
            second.play();
            for _ in 0..4096 {
                live.next_sample();
                first.next_sample();
                second.next_sample();
            }
            let initial_gain = linear_gain(-12.0);
            let mut gain = initial_gain;
            let mut target = gain;
            let mut remaining = 0;
            let ramp_frames = rate / 200;
            // Changes arrive before earlier ramps finish, then include silence and unmute.
            for (db, muted) in [
                (-6.0, false),
                (-3.0, false),
                (-9.0, false),
                (-18.0, false),
                (SILENT_GAIN_DB, false),
                (0.0, false),
                (0.0, true),
                (-12.0, false),
            ] {
                let source = &mut edited.project.tracks[0].instrument.as_mut().unwrap().layers[0]
                    .oscillators[0];
                source.gain_db = db;
                source.muted = muted;
                let next_target = if muted { 0.0 } else { linear_gain(db) };
                if next_target != target {
                    target = next_target;
                    remaining = ramp_frames;
                }
                let mut next = Renderer::new(edited.clone());
                next.inherit(&mut live);
                live = next;
                let frames = if db == SILENT_GAIN_DB || muted {
                    ramp_frames + 53
                } else {
                    53
                };
                for _ in 0..frames {
                    if remaining > 0 {
                        gain += (target - gain) / remaining as f32;
                        remaining -= 1;
                    }
                    let a = first.next_sample();
                    let b = second.next_sample();
                    let actual = live.next_sample();
                    for ch in 0..2 {
                        let expected = a[ch] * (gain / initial_gain) + b[ch];
                        assert!(
                            (actual[ch] - expected).abs() < 2e-6,
                            "{rate} Hz, {waveform:?}, {db} dB, mute {muted}: {} != {expected}",
                            actual[ch]
                        );
                    }
                }
            }
            for _ in 0..ramp_frames {
                if remaining > 0 {
                    gain += (target - gain) / remaining as f32;
                    remaining -= 1;
                }
                let actual = live.next_sample();
                let a = first.next_sample();
                let b = second.next_sample();
                for ch in 0..2 {
                    assert!((actual[ch] - a[ch] * (gain / initial_gain) - b[ch]).abs() < 2e-6);
                }
            }
            assert_eq!(gain, initial_gain);
        }
    }
}

#[test]
fn multiple_oscillators_sum_independent_sources_for_each_note_and_empty_is_silent() {
    let mut combined = plan(Waveform::Sine, 48_000);
    let settings = vec![
        OscillatorSettings::default(),
        OscillatorSettings {
            waveform: Waveform::Triangle,
            transpose: -12,
            gain_db: -6.0,
            ..Default::default()
        },
        OscillatorSettings {
            waveform: Waveform::Saw,
            transpose: 12,
            gain_db: -18.0,
            ..Default::default()
        },
    ];
    combined.project.tracks[0]
        .instrument
        .as_mut()
        .unwrap()
        .layers[0]
        .oscillators = settings.clone();
    for start in [0, 18_000] {
        let mut expected = vec![[0.0; 2]; 36_000];
        for oscillator in &settings {
            let mut single = combined.clone();
            single.project.tracks[0].instrument.as_mut().unwrap().layers[0].oscillators =
                vec![oscillator.clone()];
            let mut renderer = Renderer::new(single);
            renderer.seek(start);
            let mut samples = vec![[0.0; 2]; expected.len()];
            renderer.render_offline(&mut samples);
            for (sum, sample) in expected.iter_mut().zip(samples) {
                for ch in 0..2 {
                    sum[ch] += sample[ch];
                }
            }
        }
        let mut renderer = Renderer::new(combined.clone());
        renderer.seek(start);
        let mut actual = vec![[0.0; 2]; expected.len()];
        for block in actual.chunks_mut(128) {
            renderer.render_offline(block);
        }
        assert!(
            actual
                .iter()
                .zip(&expected)
                .all(|(a, e)| (0..2).all(|ch| (a[ch] - e[ch]).abs() < 1e-6))
        );
        let mut live = Renderer::new(combined.clone());
        live.seek(start);
        live.play();
        for (index, expected) in actual.iter().enumerate() {
            let sample = live.next_sample();
            if index >= 240 {
                assert_eq!(sample, *expected);
            }
        }
    }
    combined.project.tracks[0]
        .instrument
        .as_mut()
        .unwrap()
        .layers[0]
        .oscillators
        .clear();
    let mut samples = vec![[1.0; 2]; 48_000];
    Renderer::new(combined).render_offline(&mut samples);
    assert!(samples.iter().all(|s| *s == [0.0; 2]));
}

#[test]
fn oscillator_mute_silences_only_its_source_and_unmute_restores_saved_gain() {
    let mut original = plan(Waveform::Sine, 48_000);
    let active = original.project.tracks[0]
        .instrument
        .as_ref()
        .unwrap()
        .layers[0]
        .oscillators[0]
        .clone();
    original.project.tracks[0]
        .instrument
        .as_mut()
        .unwrap()
        .layers[0]
        .oscillators
        .extend([
            OscillatorSettings {
                waveform: Waveform::Saw,
                gain_db: 6.0,
                muted: true,
                ..Default::default()
            },
            OscillatorSettings {
                waveform: Waveform::Square,
                transpose: -12,
                gain_db: 0.0,
                muted: true,
                ..Default::default()
            },
        ]);
    let mut reference = original.clone();
    reference.project.tracks[0]
        .instrument
        .as_mut()
        .unwrap()
        .layers[0]
        .oscillators = vec![active];
    let mut expected = vec![[0.0; 2]; 48_000];
    Renderer::new(reference).render_offline(&mut expected);
    let mut actual = vec![[0.0; 2]; expected.len()];
    Renderer::new(original.clone()).render_offline(&mut actual);
    assert_eq!(actual, expected);
    let mut live = Renderer::new(original.clone());
    live.play();
    for (index, expected) in expected.iter().enumerate() {
        let sample = live.next_sample();
        if index >= 240 {
            assert_eq!(sample, *expected);
        }
    }
    let instrument = original.project.tracks[0].instrument.as_mut().unwrap();
    instrument.layers[0].oscillators[0].muted = true;
    Renderer::new(original.clone()).render_offline(&mut actual);
    assert!(actual.iter().all(|s| *s == [0.0; 2]));
    let instrument = original.project.tracks[0].instrument.as_mut().unwrap();
    instrument.layers[0].oscillators[0].muted = false;
    assert_eq!(instrument.layers[0].oscillators[1].gain_db, 6.0);
    Renderer::new(original).render_offline(&mut actual);
    assert_eq!(actual, expected);
}

#[test]
fn trimmed_clip_does_not_restart_a_release_tail_in_the_gap_and_mute_keeps_processing() {
    let mut original = plan(Waveform::Sine, 48_000);
    original.project.tracks[0].clips[0].length_frames = 18_000;
    original.project.tracks[0]
        .instrument
        .as_mut()
        .unwrap()
        .layers[0]
        .amplitude
        .present = false;
    let mut output = vec![[0.0; 2]; 19_000];
    Renderer::new(original).render_offline(&mut output);
    assert!(output[18_000..].iter().all(|s| *s == [0.0; 2]));
    let plan = plan(Waveform::Sine, 48_000);
    let mut running = Renderer::new(plan.clone());
    running.play();
    for _ in 0..1000 {
        running.next_sample();
    }
    let mut muted_plan = plan.clone();
    muted_plan.project.tracks[0].muted = true;
    let mut muted = Renderer::new(muted_plan);
    muted.inherit(&mut running);
    for _ in 0..4000 {
        muted.next_sample();
    }
    let mut unmuted = Renderer::new(plan.clone());
    unmuted.inherit(&mut muted);
    for _ in 0..1000 {
        unmuted.next_sample();
    }
    let mut expected = Renderer::new(plan);
    let mut samples = vec![[0.0; 2]; 6001];
    expected.render_offline(&mut samples);
    assert_eq!(unmuted.next_sample(), samples[6000]);
}

#[test]
fn polyphonic_playback_and_seek_mix_each_pitch_independently() {
    let mut chord = plan(Waveform::Sine, 48_000);
    let clip = chord.project.tracks[0].clips[0].id;
    let notes: Vec<_> = [69, 72, 76]
        .into_iter()
        .enumerate()
        .map(|(index, pitch)| MidiNote {
            id: Id::from_u128(index as u128 + 100),
            start_tick: 0,
            length_ticks: 1440,
            pitch,
            velocity: 100,
        })
        .collect();
    chord
        .project
        .edit(Edit::ReplaceMidiPattern {
            clip_id: clip,
            pattern: MidiPattern {
                length_ticks: 3840,
                notes: notes.clone(),
            },
        })
        .unwrap();
    for start in [0, 12_000] {
        let mut combined = Renderer::new(chord.clone());
        combined.seek(start);
        let mut actual = vec![[0.0; 2]; 2000];
        combined.render_offline(&mut actual);
        let mut expected = vec![[0.0; 2]; 2000];
        for note in &notes {
            let mut single = chord.clone();
            single
                .project
                .edit(Edit::ReplaceMidiPattern {
                    clip_id: clip,
                    pattern: MidiPattern {
                        length_ticks: 3840,
                        notes: vec![note.clone()],
                    },
                })
                .unwrap();
            let mut renderer = Renderer::new(single);
            renderer.seek(start);
            let mut samples = vec![[0.0; 2]; 2000];
            renderer.render_offline(&mut samples);
            for (sum, sample) in expected.iter_mut().zip(samples) {
                for ch in 0..2 {
                    sum[ch] += sample[ch];
                }
            }
        }
        assert!(actual.iter().zip(expected).all(|(actual,expected)| (0..2).all(|ch| (actual[ch]-expected[ch]).abs()<1e-6)));
    }
}

#[test]
fn layer_renaming_reordering_and_collapse_preserve_live_voices_and_offline_audio() {
    let mut original = plan(Waveform::Sine, 48_000);
    let instrument = original.project.tracks[0].instrument.as_mut().unwrap();
    let mut layer = daw_core::InstrumentLayerSettings {
        name: "Bass".into(),
        ..Default::default()
    };
    layer.oscillators.push(OscillatorSettings {
        waveform: Waveform::Triangle,
        transpose: -12,
        gain_db: -18.0,
        ..Default::default()
    });
    layer.install_amplitude_envelope();
    layer.envelopes[0].settings.attack.time_ms = 500.0;
    instrument.layers.push(layer);
    let mut live = Renderer::new(original.clone());
    let mut reference = Renderer::new(original.clone());
    live.play();
    reference.play();
    for _ in 0..4000 {
        assert_eq!(live.next_sample(), reference.next_sample());
    }
    let mut edited = original.clone();
    let layers = &mut edited.project.tracks[0].instrument.as_mut().unwrap().layers;
    layers[0].name = "Renamed lead".into();
    layers[0].collapsed = true;
    layers[1].collapsed = true;
    layers[0].oscillator_collapsed = true;
    layers[0].envelopes[0].collapsed = true;
    layers[0].amplitude.modulation_open = true;
    layers[1].envelopes[0].collapsed = true;
    layers.reverse();
    let mut replacement = Renderer::new(edited.clone());
    replacement.inherit(&mut live);
    for _ in 0..4000 {
        assert_eq!(replacement.next_sample(), reference.next_sample());
    }
    let mut original_audio = vec![[0.0; 2]; 12000];
    let mut edited_audio = original_audio.clone();
    Renderer::new(original).render_offline(&mut original_audio);
    Renderer::new(edited).render_offline(&mut edited_audio);
    assert_eq!(original_audio, edited_audio);
}

#[test]
fn layer_mixing_controls_route_stereo_and_share_track_solo_precedence() {
    let original = plan(Waveform::Sine, 48_000);
    let mut centered = vec![[0.0; 2]; 8000];
    Renderer::new(original.clone()).render_offline(&mut centered);
    for (muted, soloed, gain_db, pan) in [
        (false, false, 0.0, 0.0),
        (false, false, -6.0, -1.0),
        (false, false, 6.0, 1.0),
        (true, false, 0.0, 0.0),
        (true, true, -3.0, -0.5),
        (false, false, SILENT_GAIN_DB, 0.0),
    ] {
        let mut changed = original.clone();
        let layer = &mut changed.project.tracks[0]
            .instrument
            .as_mut()
            .unwrap()
            .layers[0];
        layer.muted = muted;
        layer.soloed = soloed;
        layer.gain_db = gain_db;
        layer.pan = pan;
        let layer_pan = layer.pan;
        let mut actual = centered.clone();
        Renderer::new(changed.clone()).render_offline(&mut actual);
        let pan = daw_engine::pan_coefficients(pan, true);
        let center = daw_engine::pan_coefficients(0.0, true);
        for (value, source) in actual.iter().zip(&centered) {
            for ch in 0..2 {
                let expected = if mix_audible(muted, soloed, soloed) {
                    source[ch] * linear_gain(gain_db) * pan[ch]
                        / center[ch]
                        / if layer_pan == 0.0 { 1.0 } else { center[ch] }
                } else {
                    0.0
                };
                assert!((value[ch] - expected).abs() < 1e-6);
            }
        }
        let mut live = Renderer::new(changed);
        live.play();
        for (index, expected) in actual.iter().enumerate() {
            let live = live.next_sample();
            let ramp = ((index + 1) as f32 / 240.0).min(1.0);
            assert!((0..2).all(|ch| (live[ch] - expected[ch] * ramp).abs() < 1e-5));
        }
    }
    // Solo excludes peer layers in this instrument, without soloing another track.
    let mut combined = original.clone();
    let instrument = combined.project.tracks[0].instrument.as_mut().unwrap();
    let mut peer = InstrumentLayerSettings::duplicate_group(&[&instrument.layers[0]])
        .pop()
        .unwrap();
    peer.oscillators[0].waveform = Waveform::Triangle;
    peer.gain_db = -6.0;
    peer.pan = 1.0;
    instrument.layers[0].soloed = true;
    instrument.layers.push(peer);
    let mut actual = centered.clone();
    Renderer::new(combined.clone()).render_offline(&mut actual);
    // A panned peer makes this a stereo bus even when Solo excludes it.
    assert!(actual.iter().zip(&centered).all(|(a, b)| {
        (0..2).all(|ch| (a[ch] - b[ch] / std::f32::consts::FRAC_1_SQRT_2).abs() < 1e-6)
    }));
    combined.project.tracks[0]
        .instrument
        .as_mut()
        .unwrap()
        .layers[1]
        .soloed = true;
    let mut single_peer = combined.clone();
    single_peer.project.tracks[0]
        .instrument
        .as_mut()
        .unwrap()
        .layers
        .remove(0);
    let mut expected_peer = centered.clone();
    Renderer::new(single_peer).render_offline(&mut expected_peer);
    Renderer::new(combined).render_offline(&mut actual);
    assert!(actual.iter().zip(centered.iter().zip(expected_peer)).all(
        |(actual, (first, second))| {
            (0..2).all(|ch| {
                (actual[ch] - first[ch] / std::f32::consts::FRAC_1_SQRT_2 - second[ch]).abs() < 1e-6
            })
        }
    ));
}

#[test]
fn live_layer_gain_pan_mute_and_solo_edits_preserve_voices_and_ramp_without_allocations() {
    let original = plan(Waveform::Sine, 48_000);
    let mut current = Renderer::new(original.clone());
    current.play();
    for _ in 0..4000 {
        current.next_sample();
    }
    for (gain, pan, muted, soloed) in [
        (-6.0, -0.5, false, false),
        (0.0, 1.0, false, true),
        (0.0, 1.0, true, false),
        (0.0, 0.0, false, false),
    ] {
        let mut changed = original.clone();
        let layer = &mut changed.project.tracks[0]
            .instrument
            .as_mut()
            .unwrap()
            .layers[0];
        layer.gain_db = gain;
        layer.pan = pan;
        layer.muted = muted;
        layer.soloed = soloed;
        let coefficients = |layer: &InstrumentLayerSettings| {
            let gain = if mix_audible(layer.muted, layer.soloed, layer.soloed) {
                linear_gain(layer.gain_db)
            } else {
                0.0
            };
            let pan = daw_engine::pan_coefficients(layer.pan, true);
            let center = daw_engine::pan_coefficients(0.0, true);
            std::array::from_fn::<_, 2, _>(|ch| gain * pan[ch] / center[ch])
        };
        let before_mono = current.plan.project.tracks[0]
            .instrument
            .as_ref()
            .unwrap()
            .layers[0]
            .pan
            == 0.0;
        let after_mono = layer.pan == 0.0;
        let old_gain = coefficients(
            &current.plan.project.tracks[0]
                .instrument
                .as_ref()
                .unwrap()
                .layers[0],
        );
        let new_gain = coefficients(layer);
        let mut neutral = Renderer::new(original.clone());
        neutral.play();
        for _ in 0..current.playhead {
            neutral.next_sample();
        }
        let mut replacement = Renderer::new(changed.clone());
        let mut reference = Renderer::new(changed);
        reference.play();
        for _ in 0..current.playhead {
            reference.next_sample();
        }
        ALLOCATIONS.with(|count| count.set(0));
        TRACK_ALLOCATIONS.with(|enabled| enabled.set(true));
        replacement.inherit(&mut current);
        for step in 1..=240 {
            let actual = replacement.next_sample();
            let source = neutral.next_sample();
            reference.next_sample();
            let progress = step as f32 / 240.0;
            assert!(
                (0..2).all(|ch| {
                    let gain = old_gain[ch] + (new_gain[ch] - old_gain[ch]) * progress;
                    {
                        let center = std::f32::consts::FRAC_1_SQRT_2;
                        let old_track = if before_mono { center } else { 1.0 };
                        let new_track = if after_mono { center } else { 1.0 };
                        let track = old_track + (new_track - old_track) * progress;
                        (actual[ch] - source[ch] * gain * track / center).abs() < 1e-6
                    }
                }),
                "Active layer controls must ramp over 5 ms without resetting the source"
            );
        }
        for _ in 0..3000 {
            let actual = replacement.next_sample();
            let expected = reference.next_sample();
            assert!((0..2).all(|ch| (actual[ch] - expected[ch]).abs() < 1e-6));
        }
        TRACK_ALLOCATIONS.with(|enabled| enabled.set(false));
        assert_eq!(ALLOCATIONS.with(Cell::get), 0);
        current = replacement;
    }
}

#[test]
fn unit_enable_states_silence_sources_bypass_adsr_and_match_playback_export() {
    for rate in [44_100, 48_000] {
        let gate = plan(Waveform::Sine, rate);
        let mut wet = gate.clone();
        wet.project.tracks[0].instrument.as_mut().unwrap().layers[0].envelopes[0].settings =
            EnvelopeSettings {
                attack: EnvelopeStageSettings {
                    time_ms: 200.0,
                    ..EnvelopeSettings::default().attack
                },
                sustain: 0.25,
                release: EnvelopeStageSettings {
                    time_ms: 700.0,
                    ..EnvelopeSettings::default().release
                },
                ..Default::default()
            };
        let count = rate as usize;
        let mut gate_audio = vec![[0.0; 2]; count];
        Renderer::new(gate.clone()).render_offline(&mut gate_audio);
        for (oscillator_enabled, envelope_enabled, amplitude_enabled) in [
            (false, true, true),
            (false, false, true),
            (true, false, true),
            (true, true, false),
            (true, true, true),
        ] {
            let mut changed = wet.clone();
            let layer = &mut changed.project.tracks[0]
                .instrument
                .as_mut()
                .unwrap()
                .layers[0];
            layer.oscillator_enabled = oscillator_enabled;
            layer.envelopes[0].enabled = envelope_enabled;
            layer.amplitude.enabled = amplitude_enabled;
            let mut audio = vec![[0.0; 2]; count];
            Renderer::new(changed.clone()).render_offline(&mut audio);
            if !oscillator_enabled || (amplitude_enabled && !envelope_enabled) {
                assert!(audio.iter().all(|frame| *frame == [0.0; 2]));
            } else if !amplitude_enabled {
                assert_eq!(audio, gate_audio, "Bypass uses the legacy note gate");
            } else {
                assert!(
                    audio
                        .iter()
                        .zip(&gate_audio)
                        .any(|(a, b)| (a[0] - b[0]).abs() > 0.01)
                );
            }
            let mut live = Renderer::new(changed);
            live.play();
            for (frame, expected) in audio.into_iter().enumerate() {
                let actual = live.next_sample();
                if frame >= rate as usize / 200 {
                    assert_eq!(actual, expected);
                }
            }
        }
        // Disabling one source unit must not silence another layer.
        let mut combined = gate.clone();
        let parent = &combined.project.tracks[0]
            .instrument
            .as_ref()
            .unwrap()
            .layers[0];
        let peer = InstrumentLayerSettings::duplicate_group(&[parent])
            .pop()
            .unwrap();
        let layers = &mut combined.project.tracks[0]
            .instrument
            .as_mut()
            .unwrap()
            .layers;
        layers[0].oscillator_enabled = false;
        layers.push(peer);
        let mut audio = vec![[0.0; 2]; count];
        Renderer::new(combined).render_offline(&mut audio);
        assert_eq!(audio, gate_audio);
    }
}

#[test]
fn live_unit_toggles_ramp_without_resetting_source_or_adsr_and_do_not_allocate() {
    let mut wet = plan(Waveform::Sine, 48_000);
    wet.project.tracks[0].instrument.as_mut().unwrap().layers[0].envelopes[0].settings =
        EnvelopeSettings {
            attack: EnvelopeStageSettings {
                time_ms: 200.0,
                ..EnvelopeSettings::default().attack
            },
            sustain: 0.4,
            ..Default::default()
        };
    let mut current = Renderer::new(wet.clone());
    let mut wet_reference = Renderer::new(wet.clone());
    current.play();
    wet_reference.play();
    for _ in 0..4000 {
        assert_eq!(current.next_sample(), wet_reference.next_sample());
    }
    let mut gain = 1.0;
    let mut mix = 1.0;
    for (oscillator_enabled, envelope_enabled) in [
        (true, false),
        (false, false),
        (true, false),
        (true, true),
        (false, true),
        (true, true),
    ] {
        let mut changed = wet.clone();
        let layer = &mut changed.project.tracks[0]
            .instrument
            .as_mut()
            .unwrap()
            .layers[0];
        layer.oscillator_enabled = oscillator_enabled;
        layer.envelopes[0].enabled = envelope_enabled;
        let next_gain = f32::from(oscillator_enabled);
        let next_mix = f32::from(envelope_enabled);
        let mut replacement = Renderer::new(changed);
        ALLOCATIONS.with(|count| count.set(0));
        TRACK_ALLOCATIONS.with(|enabled| enabled.set(true));
        replacement.inherit(&mut current);
        for step in 1..=740 {
            let actual = replacement.next_sample();
            let wet_sample = wet_reference.next_sample();
            let progress = (step as f32 / 240.0).min(1.0);
            let gain = gain + (next_gain - gain) * progress;
            let mix = mix + (next_mix - mix) * progress;
            for ch in 0..2 {
                let expected = wet_sample[ch] * mix * gain;
                assert!(
                    (actual[ch] - expected).abs() < 1e-6,
                    "Unit toggle must retain phase and ADSR progress and ramp over 5 ms"
                );
            }
        }
        TRACK_ALLOCATIONS.with(|enabled| enabled.set(false));
        assert_eq!(ALLOCATIONS.with(Cell::get), 0);
        gain = next_gain;
        mix = next_mix;
        current = replacement;
    }
}

#[test]
fn midi_track_eq_uses_the_aggregated_instrument_bus_in_playback_and_export() {
    for rate in SAMPLE_RATES {
        let mut source = plan(Waveform::Sine, rate);
        let mut dry = vec![[0.0; 2]; 4096];
        Renderer::new(source.clone()).render_offline(&mut dry);
        let mut effect = EffectInstance::equalizer();
        let EffectSettings::Eq3(settings) = &mut effect.unit else {
            unreachable!()
        };
        settings.bands[1].frequency_hz = 440.0;
        settings.bands[1].gain_db = 12.0;
        source.project.tracks[0].effects.push(effect.clone());
        let mut wet = vec![[0.0; 2]; 4096];
        Renderer::new(source.clone()).render_offline(&mut wet);
        let power = |samples: &[[f32; 2]]| {
            samples[2000..]
                .iter()
                .map(|sample| sample[0] * sample[0])
                .sum::<f32>()
        };
        assert!(power(&wet) > power(&dry) * 4.0);
        let mut live = Renderer::new(source.clone());
        live.play();
        for (frame, sample) in wet.iter().enumerate() {
            let output = live.next_sample();
            if frame > rate as usize / 200 {
                for ch in 0..2 {
                    assert!((output[ch] - sample[ch]).abs() < 1e-6);
                }
            }
        }
        let EffectSettings::Eq3(settings) = &mut source.project.tracks[0].effects[0].unit else {
            unreachable!()
        };
        settings.enabled = false;
        let mut bypass = vec![[0.0; 2]; 4096];
        Renderer::new(source.clone()).render_offline(&mut bypass);
        assert_eq!(bypass, dry);
        let EffectSettings::Eq3(settings) = &mut source.project.tracks[0].effects[0].unit else {
            unreachable!()
        };
        settings.enabled = true;
        settings.bands[1].enabled = false;
        let mut cut = vec![[0.0; 2]; 4096];
        Renderer::new(source).render_offline(&mut cut);
        assert!(power(&cut) < power(&dry) * 0.5);
    }
}

#[test]
fn midi_track_drive_processes_the_instrument_bus_in_playback_and_export() {
    for rate in SAMPLE_RATES {
        let mut source = plan(Waveform::Sine, rate);
        let mut dry = vec![[0.0; 2]; 4096];
        Renderer::new(source.clone()).render_offline(&mut dry);
        let mut effect = EffectInstance::drive();
        let EffectSettings::Drive(settings) = &mut effect.unit else {
            unreachable!()
        };
        settings.gain = 0.8;
        settings.color_shape = DriveColorShape::MidHump;
        source.project.tracks[0].effects.push(effect);
        let mut wet = vec![[0.0; 2]; 4096];
        Renderer::new(source.clone()).render_offline(&mut wet);
        assert!(
            wet.iter()
                .zip(&dry)
                .any(|(wet, dry)| (wet[0] - dry[0]).abs() > 0.01)
        );
        let mut live = Renderer::new(source.clone());
        live.play();
        for (frame, sample) in wet.iter().enumerate() {
            let output = live.next_sample();
            if frame > rate as usize / 200 {
                for channel in 0..2 {
                    assert!((output[channel] - sample[channel]).abs() < 1e-6);
                }
            }
        }
        let EffectSettings::Drive(settings) = &mut source.project.tracks[0].effects[0].unit else {
            unreachable!()
        };
        settings.enabled = false;
        let mut bypass = vec![[0.0; 2]; 4096];
        Renderer::new(source).render_offline(&mut bypass);
        assert_eq!(bypass, dry);
    }
}

#[test]
fn midi_track_auto_filter_processes_the_instrument_bus_in_playback_and_export() {
    for rate in SAMPLE_RATES {
        let mut source = plan(Waveform::Sine, rate);
        // Bypass retains stereo-capable channel semantics. Compare against the
        // same prepared pan law rather than an unprocessed mono instrument.
        let mut dry_source = source.clone();
        let mut identity = EffectInstance::direction_mixer();
        if let EffectSettings::DirectionMixer(settings) = &mut identity.unit {
            settings.enabled = false;
        }
        dry_source.project.tracks[0].effects.push(identity);
        let mut dry = vec![[0.0; 2]; 4096];
        Renderer::new(dry_source).render_offline(&mut dry);
        let mut effect = EffectInstance::auto_filter();
        let EffectSettings::AutoFilter(settings) = &mut effect.unit else {
            unreachable!()
        };
        settings.frequency_hz = 100.0;
        settings.stereo_phase_degrees = -90.0;
        source.project.tracks[0].effects.push(effect);
        let mut wet = vec![[0.0; 2]; 4096];
        Renderer::new(source.clone()).render_offline(&mut wet);
        assert!(
            wet.iter()
                .zip(&dry)
                .any(|(wet, dry)| (wet[0] - dry[0]).abs() > 0.01)
        );
        let mut live = Renderer::new(source.clone());
        live.play();
        for (frame, sample) in wet.iter().enumerate() {
            let output = live.next_sample();
            if frame > rate as usize / 200 {
                for channel in 0..2 {
                    assert!((output[channel] - sample[channel]).abs() < 1e-6);
                }
            }
        }
        let EffectSettings::AutoFilter(settings) = &mut source.project.tracks[0].effects[0].unit
        else {
            unreachable!()
        };
        settings.enabled = false;
        let mut bypass = vec![[0.0; 2]; 4096];
        Renderer::new(source).render_offline(&mut bypass);
        assert_eq!(bypass, dry);
    }
}

#[test]
fn midi_compressor_processes_the_instrument_bus_and_matches_export() {
    for rate in SAMPLE_RATES {
        let dry = plan(Waveform::Sine, rate);
        let mut compressed = dry.clone();
        let mut effect = EffectInstance::compressor();
        let EffectSettings::Compressor(settings) = &mut effect.unit else {
            unreachable!()
        };
        settings.threshold_db = -36.0;
        settings.attack_ms = 0.1;
        settings.detection = CompressorDetection::Rms;
        compressed.project.tracks[0].effects.push(effect);
        let frames = rate as usize / 5;
        let mut expected = vec![[0.0; 2]; frames];
        Renderer::new(compressed.clone()).render_offline(&mut expected);
        let mut untouched = vec![[0.0; 2]; frames];
        Renderer::new(dry).render_offline(&mut untouched);
        assert!(
            expected
                .iter()
                .zip(untouched)
                .any(|(a, b)| (a[0] - b[0]).abs() > 0.01)
        );
        let mut live = Renderer::new(compressed);
        live.play();
        for (frame, expected) in expected.iter().enumerate() {
            let actual = live.next_sample();
            if frame >= rate as usize / 200 {
                for ch in 0..2 {
                    assert!((actual[ch] - expected[ch]).abs() < 1e-6);
                }
            }
        }
    }
}

#[test]
fn limiter_alignment_preserves_midi_notes_and_loop_timing() {
    for rate in [44_100, 96_000] {
        let mut dry = plan(Waveform::Sine, rate);
        let mut wet = dry.clone();
        let mut effect = EffectInstance::limiter();
        let EffectSettings::Limiter(s) = &mut effect.unit else {
            unreachable!()
        };
        s.enabled = false;
        wet.project.tracks[0].effects.push(effect);
        let mut expected = vec![[0.0; 2]; 5000];
        let mut actual = expected.clone();
        Renderer::new(dry.clone()).render_offline(&mut expected);
        Renderer::new(wet.clone()).render_offline(&mut actual);
        assert_eq!(actual, expected);
        for p in [&mut dry.project, &mut wet.project] {
            p.transport.r#loop.enabled = true;
            p.transport.r#loop.start_frame = 0;
            p.transport.r#loop.end_frame = 500;
        }
        let mut a = Renderer::new(dry);
        let mut b = Renderer::new(wet);
        a.play();
        b.play();
        a.ramp = 1.0;
        b.ramp = 1.0;
        for i in 0..2000 {
            assert_eq!(a.next_sample(), b.next_sample(), "{rate}: {i}");
        }
    }
}

#[test]
fn adding_a_zero_latency_track_keeps_the_existing_live_pitch_phase() {
    let initial = plan(Waveform::Sine, 48_000);
    let mut changed = initial.clone();
    changed.project.tracks[0]
        .instrument
        .as_mut()
        .unwrap()
        .layers[0]
        .oscillators[0]
        .transpose = 7;
    let prepare = || {
        let mut old = Renderer::new(initial.clone());
        old.play();
        old.ramp = 1.0;
        for _ in 0..4000 {
            old.next_sample();
        }
        let mut next = Renderer::new(changed.clone());
        next.inherit(&mut old);
        for _ in 0..1000 {
            next.next_sample();
        }
        next
    };
    let mut current = prepare();
    let mut reference = prepare();
    changed.project.add_track().unwrap();
    let mut added = Renderer::new(changed);
    added.inherit(&mut current);
    for i in 0..1000 {
        let actual = added.next_sample();
        let expected = reference.next_sample();
        if i > 250 {
            assert_eq!(actual, expected);
        }
    }
}

#[test]
fn unconnected_generic_envelopes_preserve_audio_and_live_voices_when_added_or_edited() {
    let original = plan(Waveform::Triangle, 48_000);
    let mut live = Renderer::new(original.clone());
    let mut reference = Renderer::new(original.clone());
    live.play();
    reference.play();
    for _ in 0..4000 {
        assert_eq!(live.next_sample(), reference.next_sample());
    }
    let mut edited = original.clone();
    let layer = &mut edited.project.tracks[0].instrument.as_mut().unwrap().layers[0];
    layer.envelopes[1].present = true;
    layer.envelopes[1].settings.attack.time_ms = 432.0;
    layer.envelopes[1].settings.sustain = 0.23;
    layer.envelopes[1].settings.release.time_ms = 777.0;
    layer.envelopes[1].enabled = true;
    layer.envelopes[1].collapsed = true;
    layer.envelopes.push(EnvelopeInstance::default());
    let mut replacement = Renderer::new(edited.clone());
    replacement.inherit(&mut live);
    ALLOCATIONS.with(|count| count.set(0));
    TRACK_ALLOCATIONS.with(|enabled| enabled.set(true));
    for _ in 0..4000 {
        assert_eq!(replacement.next_sample(), reference.next_sample());
    }
    TRACK_ALLOCATIONS.with(|enabled| enabled.set(false));
    ALLOCATIONS.with(|count| assert_eq!(count.get(), 0));
    let mut before = vec![[0.0; 2]; 12000];
    let mut after = before.clone();
    Renderer::new(original).render_offline(&mut before);
    Renderer::new(edited).render_offline(&mut after);
    assert_eq!(before, after);
}

#[test]
fn shared_envelope_modulates_auto_filter_with_playback_export_and_live_edit_parity() {
    for mode in [EnvelopeMode::Retrigger, EnvelopeMode::Legato] {
        let mut source = plan(Waveform::Saw, 48_000);
        let l = &mut source.project.tracks[0].instrument.as_mut().unwrap().layers[0];
        l.envelopes[1].present = true;
        l.envelopes[1].mode = mode;
        l.envelopes[1].settings.attack.time_ms = 400.0;
        let id = ModulationSourceId {
            layer: l.id,
            unit: l.envelopes[1].id,
        };
        let mut effect = EffectInstance::auto_filter();
        let EffectSettings::AutoFilter(f) = &mut effect.unit else {
            panic!()
        };
        f.lfo_enabled = false;
        f.frequency_hz = 100.0;
        let mut route = Modulation::new(ModulationParameter::Frequency);
        route.source = Some(id);
        route.amount = 5.0;
        f.modulations.push(route);
        source.project.tracks[0].effects.push(effect);
        source.project.validate().unwrap();
        let mut wet = vec![[0.0; 2]; 32000];
        Renderer::new(source.clone()).render_offline(&mut wet);
        let mut live = Renderer::new(source.clone());
        live.play();
        ALLOCATIONS.with(|c| c.set(0));
        TRACK_ALLOCATIONS.with(|e| e.set(true));
        for (i, s) in wet.iter().enumerate() {
            let actual = live.next_sample();
            if i > 240 {
                assert!((actual[0] - s[0]).abs() < 1e-6);
            }
        }
        TRACK_ALLOCATIONS.with(|e| e.set(false));
        ALLOCATIONS.with(|c| assert_eq!(c.get(), 0));
        let mut random = [[0.0; 2]; 64];
        source.render(13000, &mut random);
        assert_eq!(&random[..], &wet[13000..13064]);
        let mut dry = source.clone();
        let EffectSettings::AutoFilter(f) = &mut dry.project.tracks[0].effects[0].unit else {
            panic!()
        };
        f.modulations.clear();
        let mut unmodulated = vec![[0.0; 2]; 32000];
        Renderer::new(dry).render_offline(&mut unmodulated);
        assert!(
            wet.iter()
                .zip(&unmodulated)
                .any(|(a, b)| (a[0] - b[0]).abs() > 0.01)
        );
        let mut edited = source.clone();
        edited.project.tracks[0].instrument.as_mut().unwrap().layers[0].envelopes[1]
            .settings
            .attack
            .time_ms = 100.0;
        let EffectSettings::AutoFilter(f) = &mut edited.project.tracks[0].effects[0].unit else {
            panic!()
        };
        f.modulations[0].amount = 2.0;
        let mut replacement = Renderer::new(edited);
        ALLOCATIONS.with(|c| c.set(0));
        TRACK_ALLOCATIONS.with(|e| e.set(true));
        replacement.inherit(&mut live);
        for _ in 0..512 {
            assert!(replacement.next_sample().iter().all(|s| s.is_finite()));
        }
        TRACK_ALLOCATIONS.with(|e| e.set(false));
        ALLOCATIONS.with(|c| assert_eq!(c.get(), 0));
    }
}

#[test]
fn shared_amplitude_releases_the_last_notes_without_reviving_earlier_notes() {
    for mode in [EnvelopeMode::Retrigger, EnvelopeMode::Legato] {
        let mut source = plan(Waveform::Sine, 48_000);
        let clip = source.project.tracks[0].clips[0].id;
        let first = MidiNote {
            id: Id::from_u128(71),
            start_tick: 0,
            length_ticks: 96,
            pitch: 48,
            velocity: 127,
        };
        let second = MidiNote {
            id: Id::from_u128(72),
            start_tick: 48,
            length_ticks: 96,
            pitch: 72,
            velocity: 127,
        };
        source
            .project
            .edit(Edit::ReplaceMidiPattern {
                clip_id: clip,
                pattern: MidiPattern {
                    length_ticks: 3840,
                    notes: vec![first, second.clone()],
                },
            })
            .unwrap();
        let e = &mut source.project.tracks[0].instrument.as_mut().unwrap().layers[0].envelopes[0];
        e.mode = mode;
        e.settings.attack.time_ms = 0.0;
        e.settings.decay.time_ms = 0.0;
        e.settings.sustain = 1.0;
        e.settings.release.time_ms = 500.0;
        let end = source.project.midi_frame(144) as usize;
        let mut both = vec![[0.0; 2]; end + 25_000];
        Renderer::new(source.clone()).render_offline(&mut both);
        let mut only_last = source.clone();
        only_last
            .project
            .edit(Edit::ReplaceMidiPattern {
                clip_id: clip,
                pattern: MidiPattern {
                    length_ticks: 3840,
                    notes: vec![second],
                },
            })
            .unwrap();
        let mut reference = vec![[0.0; 2]; both.len()];
        Renderer::new(only_last).render_offline(&mut reference);
        assert!(
            both[end + 12_000..end + 16_000]
                .iter()
                .any(|s| s[0].abs() > 0.01),
            "Shared release must outlive the legacy 5 ms gate"
        );
        for (a, b) in both[end + 500..].iter().zip(&reference[end + 500..]) {
            assert!(
                (a[0] - b[0]).abs() < 1e-6,
                "An earlier note must not restart during the shared release"
            );
        }
        assert!(both[end + 24_100..].iter().all(|s| s[0].abs() < 1e-6));
        for amount in [0.0, 0.25, 0.5] {
            let mut partial = source.clone();
            partial.project.tracks[0]
                .instrument
                .as_mut()
                .unwrap()
                .layers[0]
                .amplitude
                .modulations[0]
                .amount = amount;
            let mut audio = vec![[0.0; 2]; both.len()];
            Renderer::new(partial).render_offline(&mut audio);
            for (actual, full) in audio[end + 500..].iter().zip(&both[end + 500..]) {
                assert!(
                    (actual[0] - full[0] * amount).abs() < 1e-6,
                    "Partial-depth shared release must fade to zero without a step"
                );
            }
        }
    }
}

#[test]
fn amplitude_envelope_matches_a_full_depth_per_note_route_without_allocating() {
    for (rate, timing) in SAMPLE_RATES
        .into_iter()
        .flat_map(|rate| [EnvelopeTiming::Time, EnvelopeTiming::Note].map(|timing| (rate, timing)))
    {
        let mut routed = plan(Waveform::Sine, rate);
        let layer = &mut routed.project.tracks[0].instrument.as_mut().unwrap().layers[0];
        layer.install_amplitude_envelope();
        layer.amplitude.level = 0.0;
        layer.amplitude.modulations[0].amount = 1.0;
        layer.envelopes[0].settings = EnvelopeSettings {
            timing,
            ..EnvelopeSettings::default()
        };
        let contour = layer.envelopes[0].settings;
        let mut combined = routed.clone();
        let track = combined.project.tracks[0].id;
        let layer = &mut combined.project.tracks[0]
            .instrument
            .as_mut()
            .unwrap()
            .layers[0];
        layer.envelopes[0].present = false;
        layer.amplitude.install(true);
        layer.amplitude.contour = Some(contour);
        let target = daw_engine::ModulationTarget::AmplitudeEnvelope {
            track,
            layer: layer.id,
        };
        combined.project.validate().unwrap();
        let mut reference = Renderer::new(routed);
        let mut actual = Renderer::new(combined);
        reference.play();
        actual.play();
        ALLOCATIONS.with(|count| count.set(0));
        TRACK_ALLOCATIONS.with(|enabled| enabled.set(true));
        for frame in 0..rate * 5 / 4 {
            assert_eq!(
                actual.next_sample(),
                reference.next_sample(),
                "{rate} Hz {timing:?} at {frame}"
            );
        }
        TRACK_ALLOCATIONS.with(|enabled| enabled.set(false));
        assert_eq!(ALLOCATIONS.with(Cell::get), 0);
        assert!(actual.modulation_snapshot(target).is_none());
        for frame in [rate / 8, rate + rate / 20] {
            reference.seek(u64::from(frame));
            actual.seek(u64::from(frame));
            for _ in 0..(rate / 100) {
                assert_eq!(
                    actual.next_sample(),
                    reference.next_sample(),
                    "seek at {frame}"
                );
            }
        }
        if rate == 48_000 && timing == EnvelopeTiming::Time {
            // During release, both units retire their tail once the bypass ramp ends.
            // The public provider can continue independently after that point.
            for enabled in [false, true] {
                for render in [&mut actual, &mut reference] {
                    let mut updated = render.plan.clone();
                    updated.project.tracks[0]
                        .instrument
                        .as_mut()
                        .unwrap()
                        .layers[0]
                        .amplitude
                        .enabled = enabled;
                    let mut next = Renderer::new(updated);
                    next.inherit(render);
                    *render = next;
                }
                for _ in 0..480 {
                    let sample = actual.next_sample();
                    assert_eq!(sample, reference.next_sample());
                    if enabled {
                        assert_eq!(sample, [0.0; 2], "re-enabling revived a retired tail");
                    }
                }
            }
        }
    }
}

#[test]
fn splitting_and_restoring_amplitude_envelope_preserves_held_and_releasing_notes() {
    for (live, prepared_transport) in [(false, false), (true, false), (true, true)] {
        for releasing in [false, true] {
            let mut original = plan(Waveform::Sine, 48_000);
            let track = &mut original.project.tracks[0];
            let track_id = track.id;
            if live {
                track.clips.clear();
            }
            let instrument = track.instrument.as_mut().unwrap();
            let source = EnvelopeInstance::default();
            let mut route = Modulation::new(ModulationParameter::EnvelopeSustain);
            route.source = Some(ModulationSourceId {
                layer: instrument.envelope_lane.id,
                unit: source.id,
            });
            route.amount = -0.25;
            instrument.envelope_lane.envelopes.push(source);
            let layer = &mut instrument.layers[0];
            let layer_id = layer.id;
            layer.amplitude.install(true);
            layer.amplitude.contour.as_mut().unwrap().release.time_ms = 600.0;
            layer.amplitude.modulations.push(route);

            let prepare = |plan| {
                let mut renderer = Renderer::new(plan);
                if live {
                    renderer.prepare_live_midi();
                }
                renderer
            };
            let mut active = prepare(original.clone());
            let mut reference = prepare(original.clone());
            let note = Id::new_v4();
            for renderer in [&mut active, &mut reference] {
                renderer.play();
                if live {
                    renderer.live_midi_route(track_id, true);
                    assert!(renderer.live_midi_note(note, Some((75, 100))));
                }
                let first = if !live && releasing { 49_000 } else { 15_000 };
                for _ in 0..first {
                    renderer.next_sample();
                }
                if live && releasing {
                    renderer.live_midi_note(note, None);
                    for _ in 0..1000 {
                        renderer.next_sample();
                    }
                }
            }
            let mut split = original.clone();
            assert!(
                split.project.tracks[0]
                    .instrument
                    .as_mut()
                    .unwrap()
                    .split_amplitude_envelope(layer_id)
            );
            split.project.validate().unwrap();

            for (index, plan) in [split, original].into_iter().enumerate() {
                let mut next = prepare(plan);
                assert!(next.can_inherit_without_preroll(&active));
                if prepared_transport {
                    next.play();
                    for _ in 0..active.playhead {
                        next.next_sample();
                    }
                }
                ALLOCATIONS.with(|count| count.set(0));
                TRACK_ALLOCATIONS.with(|enabled| enabled.set(true));
                if prepared_transport {
                    next.inherit_live_midi(&mut active);
                } else {
                    next.inherit(&mut active);
                }
                let mut audible = false;
                for _ in 0..1000 {
                    let sample = next.next_sample();
                    audible |= sample[0].abs() > 0.001;
                    assert_eq!(
                        sample,
                        reference.next_sample(),
                        "live={live}, releasing={releasing}, prepared={prepared_transport}"
                    );
                }
                TRACK_ALLOCATIONS.with(|enabled| enabled.set(false));
                assert_eq!(ALLOCATIONS.with(Cell::get), 0);
                assert!(audible);
                if live && !releasing && index == 0 {
                    next.live_midi_note(note, None);
                    reference.live_midi_note(note, None);
                }
                active = next;
            }
        }
    }
}

#[test]
fn modulation_telemetry_tracks_processed_note_values_and_preserves_audio_without_allocations() {
    use daw_engine::ModulationTarget;
    let mut plan = plan(Waveform::Saw, 48_000);
    let track = plan.project.tracks[0].id;
    let instrument = plan.project.tracks[0].instrument.as_mut().unwrap();
    let layer = &mut instrument.layers[0];
    layer.install_amplitude_envelope();
    let envelope = &mut layer.envelopes[0];
    envelope.mode = EnvelopeMode::Legato;
    envelope.settings.attack = EnvelopeStageSettings {
        time_ms: 100.0,
        shape: CurveShape::Linear,
        amount: 0.5,
    };
    envelope.settings.decay.time_ms = 0.0;
    envelope.settings.sustain = 1.0;
    let source = ModulationSourceId {
        layer: layer.id,
        unit: envelope.id,
    };
    layer.amplitude.modulations[0].source = Some(source);
    let amplitude = ModulationTarget::Amplitude {
        track,
        layer: layer.id,
    };
    let mut effect = EffectInstance::auto_filter();
    let filter = ModulationTarget::Effect(effect.id);
    let EffectSettings::AutoFilter(settings) = &mut effect.unit else {
        panic!()
    };
    settings.lfo_enabled = false;
    settings.frequency_hz = 1000.0;
    let mut route = Modulation::new(ModulationParameter::Frequency);
    route.source = Some(source);
    route.amount = 2.0;
    settings.modulations.push(route);
    plan.project.tracks[0].effects.push(effect);
    let mut observed = Renderer::new(plan.clone());
    let mut reference = Renderer::new(plan.clone());
    observed.play();
    reference.play();
    ALLOCATIONS.with(|v| v.set(0));
    TRACK_ALLOCATIONS.with(|v| v.set(true));
    for _ in 0..2400 {
        assert_eq!(observed.next_sample(), reference.next_sample());
        assert!(
            observed
                .modulation_values(filter)
                .unwrap()
                .iter()
                .all(|v| v.is_finite())
        );
        assert!(observed.modulation_values(amplitude).unwrap()[0].is_finite());
    }
    TRACK_ALLOCATIONS.with(|v| v.set(false));
    assert_eq!(ALLOCATIONS.with(Cell::get), 0);
    let values = observed.modulation_values(filter).unwrap();
    assert!((1900.0..2100.0).contains(&values[0]), "{values:?}");
    assert_eq!(values[0], values[1]);
    let gain = observed.modulation_values(amplitude).unwrap()[0];
    assert!((0.49..0.51).contains(&gain), "{gain}");
    let mut edited = plan;
    edited.project.tracks[0].instrument.as_mut().unwrap().layers[0]
        .amplitude
        .modulation_open = true;
    let mut next = Renderer::new(edited);
    next.inherit(&mut observed);
    for _ in 0..2600 {
        assert_eq!(next.next_sample(), reference.next_sample());
    }
    assert!((next.modulation_values(amplitude).unwrap()[0] - 1.0).abs() < 1e-4);
    assert!((next.modulation_values(filter).unwrap()[0] - 4000.0).abs() < 2.0);
    next.pause();
    let held = next.modulation_values(amplitude);
    next.next_sample();
    assert_eq!(next.modulation_values(amplitude), held);
    next.stop();
    assert_eq!(next.modulation_values(amplitude).unwrap()[0], 0.0);
    assert!(
        next.modulation_values(ModulationTarget::Amplitude {
            track,
            layer: Id::new_v4()
        })
        .is_none()
    );
}

#[test]
fn drive_modulation_has_playback_export_seek_and_live_edit_parity_without_allocations() {
    for mode in [EnvelopeMode::Retrigger, EnvelopeMode::Legato] {
        let mut source = plan(Waveform::Saw, 48_000);
        let l = &mut source.project.tracks[0].instrument.as_mut().unwrap().layers[0];
        l.envelopes[1].present = true;
        l.envelopes[1].mode = mode;
        l.envelopes[1].settings.attack.time_ms = 400.0;
        let id = ModulationSourceId {
            layer: l.id,
            unit: l.envelopes[1].id,
        };
        let mut effect = EffectInstance::drive();
        let EffectSettings::Drive(f) = &mut effect.unit else {
            panic!()
        };
        f.gain = 0.0;
        f.color_shape = DriveColorShape::MidHump;
        let mut route = Modulation::new(ModulationParameter::DriveGain);
        route.source = Some(id);
        route.amount = 1.0;
        f.modulations.push(route);
        source.project.tracks[0].effects.push(effect);
        source.project.validate().unwrap();
        let mut wet = vec![[0.0; 2]; 32000];
        Renderer::new(source.clone()).render_offline(&mut wet);
        let target = daw_engine::ModulationTarget::Effect(source.project.tracks[0].effects[0].id);
        let mut live = Renderer::new(source.clone());
        live.play();
        ALLOCATIONS.with(|c| c.set(0));
        TRACK_ALLOCATIONS.with(|e| e.set(true));
        for (i, s) in wet.iter().enumerate() {
            let actual = live.next_sample();
            if i > 240 {
                assert!((actual[0] - s[0]).abs() < 1e-6);
            }
        }
        assert!(
            live.modulation_values(target)
                .unwrap()
                .iter()
                .all(|v| v.is_finite())
        );
        assert!(live.modulation_values(target).unwrap()[1] > 0.1);
        TRACK_ALLOCATIONS.with(|e| e.set(false));
        ALLOCATIONS.with(|c| assert_eq!(c.get(), 0));
        let mut random = [[0.0; 2]; 64];
        source.render(13000, &mut random);
        assert_eq!(&random[..], &wet[13000..13064]);
        let mut dry = source.clone();
        let EffectSettings::Drive(f) = &mut dry.project.tracks[0].effects[0].unit else {
            panic!()
        };
        f.modulations.clear();
        let mut unmodulated = vec![[0.0; 2]; 32000];
        Renderer::new(dry).render_offline(&mut unmodulated);
        assert!(
            wet.iter()
                .zip(&unmodulated)
                .any(|(a, b)| (a[0] - b[0]).abs() > 0.01)
        );
        let mut edited = source.clone();
        edited.project.tracks[0].instrument.as_mut().unwrap().layers[0].envelopes[1]
            .settings
            .attack
            .time_ms = 100.0;
        let EffectSettings::Drive(f) = &mut edited.project.tracks[0].effects[0].unit else {
            panic!()
        };
        f.modulations[0].amount = -0.5;
        let mut replacement = Renderer::new(edited);
        ALLOCATIONS.with(|c| c.set(0));
        TRACK_ALLOCATIONS.with(|e| e.set(true));
        replacement.inherit(&mut live);
        for _ in 0..512 {
            assert!(replacement.next_sample().iter().all(|s| s.is_finite()));
        }
        TRACK_ALLOCATIONS.with(|e| e.set(false));
        ALLOCATIONS.with(|c| assert_eq!(c.get(), 0));
    }
}

#[test]
fn portable_modulation_protocol_preserves_all_destination_apis_without_callback_allocation() {
    use daw_amplitude::Amplitude;
    use daw_auto_filter::AutoFilter;
    use daw_compressor::Compressor;
    use daw_drive::Drive;
    use daw_envelope::Envelope;
    use daw_equalizer::Equalizer;
    use daw_unit_core::{
        EffectUnit, ModulationContext, ModulationDestination, ModulationOutput, ModulationRoute,
        ModulationSource, ProcessingContext, process_modulation,
    };
    for rate in SAMPLE_RATES {
        let context = ProcessingContext {
            sample_rate_hz: rate,
            max_block_frames: 32,
        };
        let source = ModulationSourceId {
            layer: Id::new_v4(),
            unit: Id::new_v4(),
        };
        let mut envelope = Envelope::new(EnvelopeSettings::default(), context);
        let mut output = ModulationOutput::new(source, true, context);
        assert!(envelope.descriptor().provides_modulation());
        assert!(envelope.descriptor().consumes_modulation());
        assert_eq!(
            <Envelope as ModulationDestination>::MODULATION_PARAMETERS,
            &ModulationParameter::ENVELOPE
        );
        assert_eq!(
            Envelope::MODULATION_OUTPUT,
            daw_unit_core::ENVELOPE_MODULATION_OUTPUT
        );
        let amp_settings = AmplitudeSettings {
            present: true,
            ..Default::default()
        };
        let mut amp = Amplitude::new(
            &AmplitudeSettings {
                level: 0.0,
                ..amp_settings.clone()
            },
            context,
        );
        let mut amp_reference = Amplitude::new(&amp_settings, context);
        let mut filter = AutoFilter::new(context, &AutoFilterSettings::default());
        let mut filter_reference = AutoFilter::new(context, &AutoFilterSettings::default());
        let mut compressor = Compressor::new(context, &CompressorSettings::default());
        let mut compressor_reference = Compressor::new(context, &CompressorSettings::default());
        let mut eq = Equalizer::new(context, &EqSettings::default());
        let mut eq_reference = Equalizer::new(context, &EqSettings::default());
        let mut drive = Drive::new(context, &DriveSettings::default());
        let mut drive_reference = Drive::new(context, &DriveSettings::default());
        let mut ott = daw_ott::Ott::new(context, &OttSettings::default());
        let mut ott_reference = daw_ott::Ott::new(context, &OttSettings::default());
        let mut limiter = daw_limiter::Limiter::new(context, &LimiterSettings::default());
        let mut limiter_reference = daw_limiter::Limiter::new(context, &LimiterSettings::default());
        let sample_audio = std::sync::Arc::new(vec![[0.2, -0.1]; rate as usize]);
        let mut sampler =
            daw_sampler::Sampler::new(context, &SamplerSettings::default(), sample_audio.clone());
        let mut sampler_reference =
            daw_sampler::Sampler::new(context, &SamplerSettings::default(), sample_audio);
        sampler.note_on();
        sampler_reference.note_on();
        for descriptor in [
            amp.descriptor(),
            filter.descriptor(),
            drive.descriptor(),
            eq.descriptor(),
            compressor.descriptor(),
            sampler.descriptor(),
            limiter.descriptor(),
            ott.descriptor(),
        ] {
            assert!(descriptor.consumes_modulation());
            assert!(!descriptor.provides_modulation());
        }
        let routes = |parameters: &[ModulationParameter], amounts: &[f32]| {
            parameters
                .iter()
                .zip(amounts)
                .map(|(parameter, amount)| {
                    let mut settings = Modulation::new(*parameter);
                    settings.source = Some(source);
                    settings.amount = *amount;
                    ModulationRoute::new(settings, rate)
                })
                .collect::<Vec<_>>()
        };
        let filter_amounts = [2.0, 0.5, -3.0, -0.25];
        let drive_amounts = [-3.0, 0.15, -0.1, 0.2, 0.5];
        let mut amp_routes = routes(Amplitude::MODULATION_PARAMETERS, &[1.0]);
        let mut filter_routes = routes(AutoFilter::MODULATION_PARAMETERS, &filter_amounts);
        let mut drive_routes = routes(Drive::MODULATION_PARAMETERS, &drive_amounts);
        let eq_amounts = [6.0, 0.5, 0.2, -3.0, 6.0, -0.5, 0.2];
        let mut eq_routes = routes(Equalizer::MODULATION_PARAMETERS, &eq_amounts);
        let compressor_amounts = [-12.0, 2.0, 1.0, -1.0, 3.0, 6.0, -0.25, 0.5];
        let mut compressor_routes = routes(Compressor::MODULATION_PARAMETERS, &compressor_amounts);
        let mut sampler_routes = routes(daw_sampler::Sampler::MODULATION_PARAMETERS, &[-6.0]);
        let ott_amounts = [
            0.5, -0.5, -0.3, 6.0, -3.0, 0.5, -0.5, -0.3, 6.0, -3.0, 0.5, -0.5, -0.3, 6.0, -3.0,
            0.5, -0.5, 6.0, -0.25,
        ];
        let mut ott_routes = routes(daw_ott::Ott::MODULATION_PARAMETERS, &ott_amounts);
        let limiter_amounts = [6.0, -1.0, 2.0, -6.0];
        let mut limiter_routes = routes(
            daw_limiter::Limiter::MODULATION_PARAMETERS,
            &limiter_amounts,
        );
        envelope.note_on();
        ALLOCATIONS.with(|count| count.set(0));
        TRACK_ALLOCATIONS.with(|enabled| enabled.set(true));
        for frame in 0..rate / 20 {
            if frame == rate / 40 {
                envelope.note_off();
                output.set_enabled(false);
            }
            let cached = [output.sample(&mut envelope, Default::default())];
            let input = [0.2 * (frame as f32 * 0.035).sin(), 0.1];
            let c = ModulationContext {
                frame: u64::from(frame),
                ..Default::default()
            };
            let sample =
                process_modulation(&mut sampler, &mut sampler_routes, [0.0; 2], &[], &cached, c);
            assert_eq!(
                process_modulation(&mut limiter, &mut limiter_routes, input, &[], &cached, c),
                limiter_reference.process_modulated(
                    input,
                    limiter_amounts.map(|a| cached[0].value * (a * cached[0].weight))
                )
            );
            assert_eq!(
                process_modulation(&mut ott, &mut ott_routes, input, &[], &cached, c),
                ott_reference.process_modulated(
                    input,
                    ott_amounts.map(|a| cached[0].value * (a * cached[0].weight))
                )
            );
            let neutral = sampler_reference.next_sample();
            for ch in 0..2 {
                assert!((sample[ch] - neutral[ch] * sampler.effective_gain()).abs() < 1e-6);
            }
            assert_eq!(
                process_modulation(&mut eq, &mut eq_routes, input, &[], &cached, c),
                eq_reference.process_modulated(
                    input,
                    eq_amounts.map(|a| cached[0].value * (a * cached[0].weight))
                )
            );
            assert_eq!(
                process_modulation(
                    &mut compressor,
                    &mut compressor_routes,
                    input,
                    &[],
                    &cached,
                    c
                ),
                compressor_reference.process_modulated(
                    input,
                    compressor_amounts.map(|a| cached[0].value * (a * cached[0].weight))
                )
            );
            // All destinations consume one cached output through the same public entry point.
            assert_eq!(
                process_modulation(&mut filter, &mut filter_routes, input, &[], &cached, c),
                filter_reference.process_modulated_at(
                    input,
                    c.frame,
                    c.tempo_bpm,
                    filter_amounts.map(|a| cached[0].value * (a * cached[0].weight))
                )
            );
            assert_eq!(
                process_modulation(&mut drive, &mut drive_routes, input, &[], &cached, c),
                drive_reference.process_modulated(
                    input,
                    drive_amounts.map(|a| cached[0].value * (a * cached[0].weight))
                )
            );
            let factor = cached[0].weight * cached[0].value;
            assert_eq!(
                process_modulation(&mut amp, &mut amp_routes, input[0], &[], &cached, c),
                amp_reference.process(input[0], factor, 1.0)
            );
        }
        TRACK_ALLOCATIONS.with(|enabled| enabled.set(false));
        assert_eq!(ALLOCATIONS.with(Cell::get), 0);
    }
}

fn lfo_plan(restart: LfoRestart, polarity: LfoPolarity) -> RenderPlan {
    let mut p = plan(Waveform::Saw, 48_000);
    let layer = &mut p.project.tracks[0].instrument.as_mut().unwrap().layers[0];
    let mut lfo = LfoInstance::default();
    lfo.settings.restart = restart;
    lfo.settings.polarity = polarity;
    lfo.settings.rate_mode = LfoRateMode::Hz;
    lfo.settings.rate_hz = 3.0;
    lfo.settings.smooth_ms = 7.0;
    let source = ModulationSourceId {
        layer: layer.id,
        unit: lfo.id,
    };
    layer.lfos.push(lfo);
    let mut route = Modulation::new(ModulationParameter::Amplitude);
    route.source = Some(source);
    route.amount = 0.8;
    layer.amplitude.modulations.push(route);
    let mut filter = EffectInstance::auto_filter();
    let EffectSettings::AutoFilter(f) = &mut filter.unit else {
        panic!()
    };
    f.lfo_enabled = false;
    f.frequency_hz = 1500.0;
    let mut route = Modulation::new(ModulationParameter::Frequency);
    route.source = Some(source);
    route.amount = 2.0;
    f.modulations.push(route);
    let mut drive = EffectInstance::drive();
    let EffectSettings::Drive(f) = &mut drive.unit else {
        panic!()
    };
    let mut route = Modulation::new(ModulationParameter::DriveGain);
    route.source = Some(source);
    route.amount = 0.3;
    f.modulations.push(route);
    p.project.tracks[0].effects.extend([filter, drive]);
    p.project.validate().unwrap();
    p
}
#[test]
fn lfo_fanout_has_live_export_block_seek_and_loop_parity_without_extending_note_lifetime() {
    for restart in LfoRestart::ALL {
        for polarity in [LfoPolarity::Unipolar, LfoPolarity::Bipolar] {
            let p = lfo_plan(restart, polarity);
            let mut expected = vec![[0.0; 2]; 52_000];
            Renderer::new(p.clone()).render_offline(&mut expected);
            assert!(expected.iter().flatten().all(|x| x.is_finite()));
            assert!(expected[1000..].iter().any(|s| s[0].abs() > 0.01));
            // Continuous modulation cannot hold a voice after its contour and gate end.
            assert!(expected[50_000..].iter().flatten().all(|x| *x == 0.0));
            let mut live = Renderer::new(p.clone());
            live.play();
            ALLOCATIONS.with(|v| v.set(0));
            TRACK_ALLOCATIONS.with(|v| v.set(true));
            for (i, s) in expected.iter().enumerate() {
                let actual = live.next_sample();
                if i > 240 {
                    assert_eq!(actual, *s, "{restart:?} {polarity:?} {i}");
                }
            }
            live.pause();
            let position = live.playhead;
            for _ in 0..300 {
                live.next_sample();
            }
            assert_eq!(live.playhead, position);
            live.seek(12_345);
            TRACK_ALLOCATIONS.with(|v| v.set(false));
            assert_eq!(ALLOCATIONS.with(Cell::get), 0);
            let mut blocked = vec![[0.0; 2]; expected.len()];
            let mut renderer = Renderer::new(p.clone());
            for block in blocked.chunks_mut(137) {
                renderer.render_offline(block);
            }
            assert_eq!(blocked, expected);
            let mut random = [[0.0; 2]; 128];
            p.render(13_000, &mut random);
            assert_eq!(&random[..], &expected[13_000..13_128]);
            let mut loop_plan = p.clone();
            loop_plan.project.transport.r#loop = Loop {
                enabled: true,
                start_frame: 0,
                end_frame: 24_000,
            };
            let mut looping = Renderer::new(loop_plan);
            looping.play();
            looping.ramp = 1.0;
            let mut first = vec![[0.0; 2]; 24_000];
            for sample in &mut first {
                *sample = looping.next_sample();
            }
            // Note-triggered modes repeat once the loop crossfade and effect history settle.
            for (i, sample) in first.iter().enumerate() {
                let actual = looping.next_sample();
                assert!(actual.iter().all(|s| s.is_finite()));
                if restart != LfoRestart::Transport && i > 2400 {
                    assert!((actual[0] - sample[0]).abs() < 1e-5, "loop {i}");
                }
            }
        }
    }
}

#[test]
fn transport_lfo_keeps_phase_through_loop_wraps_and_note_ons() {
    use daw_engine::ModulationTarget;

    let start = 333;
    let end = 13_451;
    for rate_mode in [LfoRateMode::Hz, LfoRateMode::Note] {
        for modulated_rate in [false, true] {
            let mut linear_plan = lfo_plan(LfoRestart::Transport, LfoPolarity::Bipolar);
            let track = &mut linear_plan.project.tracks[0];
            let target = ModulationTarget::Effect(track.effects[0].id);
            let instrument = track.instrument.as_mut().unwrap();
            let lfo = &mut instrument.layers[0].lfos[0];
            lfo.settings.rate_mode = rate_mode;
            if modulated_rate {
                let mut source = LfoInstance::default();
                source.settings.rate_mode = LfoRateMode::Hz;
                source.settings.rate_hz = 1.25;
                let mut route = Modulation::new(ModulationParameter::LfoRate);
                route.source = Some(ModulationSourceId {
                    layer: instrument.main.id,
                    unit: source.id,
                });
                route.amount = 1.0;
                lfo.modulations.push(route);
                instrument.main.lfos.push(source);
            }
            linear_plan.project.validate().unwrap();
            let mut loop_plan = linear_plan.clone();
            loop_plan.project.transport.r#loop = Loop {
                enabled: true,
                start_frame: start,
                end_frame: end,
            };
            let mut linear = Renderer::new(linear_plan);
            let mut looping = Renderer::new(loop_plan);
            for renderer in [&mut linear, &mut looping] {
                renderer.seek(start);
                renderer.play();
            }

            ALLOCATIONS.with(|v| v.set(0));
            TRACK_ALLOCATIONS.with(|v| v.set(true));
            for elapsed in 0..(end - start) * 3 {
                linear.next_sample();
                looping.next_sample();
                let expected = linear.modulation_values(target).unwrap()[0];
                let actual = looping.modulation_values(target).unwrap()[0];
                assert!(
                    (expected - actual).abs() <= expected.abs() * 1e-6,
                    "{rate_mode:?}, modulated {modulated_rate}, elapsed {elapsed}: {expected} vs {actual}"
                );
            }
            TRACK_ALLOCATIONS.with(|v| v.set(false));
            assert_eq!(ALLOCATIONS.with(Cell::get), 0);

            for renderer in [&mut linear, &mut looping] {
                renderer.seek(start + 500);
                renderer.next_sample();
            }
            assert_eq!(
                linear.modulation_values(target).unwrap()[0],
                looping.modulation_values(target).unwrap()[0],
                "a seek reanchors the LFO after looping"
            );
        }
    }
}

#[test]
fn adding_and_retargeting_lfos_retains_note_phase_and_callback_storage() {
    let p = lfo_plan(LfoRestart::Retrigger, LfoPolarity::Bipolar);
    let mut initial = p.clone();
    let layer = &mut initial.project.tracks[0]
        .instrument
        .as_mut()
        .unwrap()
        .layers[0];
    layer.lfos.clear();
    layer.amplitude.modulations.pop();
    initial.project.tracks[0].effects.clear();
    let mut live = Renderer::new(initial);
    let mut reference = Renderer::new(p.clone());
    live.play();
    reference.play();
    for _ in 0..13_000 {
        live.next_sample();
        reference.next_sample();
    }
    let mut added = Renderer::new(p.clone());
    ALLOCATIONS.with(|v| v.set(0));
    TRACK_ALLOCATIONS.with(|v| v.set(true));
    added.inherit(&mut live);
    for _ in 0..2000 {
        added.next_sample();
        reference.next_sample();
    }
    TRACK_ALLOCATIONS.with(|v| v.set(false));
    assert_eq!(ALLOCATIONS.with(Cell::get), 0);
    // The newly added LFO uses the latest note origin, rather than transport frame zero.
    let target = daw_engine::ModulationTarget::Effect(p.project.tracks[0].effects[0].id);
    assert_eq!(
        added.modulation_values(target),
        reference.modulation_values(target)
    );
    let mut edited = p.clone();
    let lfo = &mut edited.project.tracks[0].instrument.as_mut().unwrap().layers[0].lfos[0];
    lfo.settings.wave = LfoWave::Square;
    lfo.settings.rate_hz = 7.0;
    lfo.settings.phase_degrees = 90.0;
    lfo.enabled = false;
    let mut off = Renderer::new(edited.clone());
    ALLOCATIONS.with(|v| v.set(0));
    TRACK_ALLOCATIONS.with(|v| v.set(true));
    off.inherit(&mut added);
    for _ in 0..1000 {
        assert!(off.next_sample().iter().all(|s| s.is_finite()));
    }
    TRACK_ALLOCATIONS.with(|v| v.set(false));
    assert_eq!(ALLOCATIONS.with(Cell::get), 0);
    assert!((off.modulation_values(target).unwrap()[0] - 1500.0).abs() < 0.1);
    edited.project.tracks[0].instrument.as_mut().unwrap().layers[0].lfos[0].enabled = true;
    let mut on = Renderer::new(edited);
    ALLOCATIONS.with(|v| v.set(0));
    TRACK_ALLOCATIONS.with(|v| v.set(true));
    on.inherit(&mut off);
    on.seek(0);
    for _ in 0..1000 {
        assert!(on.next_sample().iter().all(|s| s.is_finite()));
    }
    TRACK_ALLOCATIONS.with(|v| v.set(false));
    assert_eq!(ALLOCATIONS.with(Cell::get), 0);
}

#[test]
fn main_bus_mixes_the_stereo_layer_sum_before_track_effects_and_matches_live_export_at_all_rates() {
    for rate in SAMPLE_RATES {
        let mut base = plan(Waveform::Sine, rate);
        let mut second = InstrumentLayerSettings {
            pan: 0.3,
            ..Default::default()
        };
        second.oscillators.push(OscillatorSettings {
            waveform: Waveform::Triangle,
            transpose: 12,
            ..Default::default()
        });
        base.project.tracks[0]
            .instrument
            .as_mut()
            .unwrap()
            .layers
            .push(second);
        let mut changed = base.clone();
        let main = &mut changed.project.tracks[0].instrument.as_mut().unwrap().main;
        main.gain_db = -6.0;
        main.pan = -1.0;
        let mut original = vec![[0.0; 2]; 1000];
        let mut actual = original.clone();
        Renderer::new(base).render_offline(&mut original);
        Renderer::new(changed.clone()).render_offline(&mut actual);
        let factor = linear_gain(-6.0) * 2.0_f32.sqrt();
        for (a, b) in actual.iter().zip(&original) {
            assert!((a[0] - b[0] * factor).abs() < 1e-6);
            assert!(a[1].abs() < 1e-8);
        }
        let mut live = Renderer::new(changed);
        live.play();
        for (i, expected) in actual.iter().enumerate() {
            let s = live.next_sample();
            if i > rate as usize / 200 {
                assert_eq!(s, *expected);
            }
        }
    }
}
#[test]
fn main_modulators_use_shared_destinations_and_live_bus_edits_retain_voice_state_without_allocation()
 {
    let mut p = lfo_plan(LfoRestart::Legato, LfoPolarity::Unipolar);
    let original_sources = p.clone();
    let instrument = p.project.tracks[0].instrument.as_mut().unwrap();
    let lfo = instrument.layers[0].lfos.remove(0);
    let old = ModulationSourceId {
        layer: instrument.layers[0].id,
        unit: lfo.id,
    };
    let source = ModulationSourceId {
        layer: instrument.main.id,
        unit: lfo.id,
    };
    instrument.main.lfos.push(lfo);
    for route in &mut instrument.layers[0].amplitude.modulations {
        if route.source == Some(old) {
            route.source = Some(source);
        }
    }
    for effect in &mut p.project.tracks[0].effects {
        match &mut effect.unit {
            EffectSettings::AutoFilter(f) => f
                .modulations
                .iter_mut()
                .for_each(|r| r.source = Some(source)),
            EffectSettings::Drive(f) => f
                .modulations
                .iter_mut()
                .for_each(|r| r.source = Some(source)),
            _ => {}
        }
    }
    p.project.validate().unwrap();
    let mut original_audio = vec![[0.0; 2]; 16000];
    let mut main_audio = original_audio.clone();
    Renderer::new(original_sources).render_offline(&mut original_audio);
    Renderer::new(p.clone()).render_offline(&mut main_audio);
    assert_eq!(
        main_audio, original_audio,
        "Moving the shared source to Main preserves fan-out to all destinations"
    );
    // Isolate the live bus ramp from nonlinear downstream effects.
    p.project.tracks[0].effects.clear();
    let mut live = Renderer::new(p.clone());
    let mut reference = Renderer::new(p.clone());
    live.play();
    reference.play();
    for _ in 0..13000 {
        assert_eq!(live.next_sample(), reference.next_sample());
    }
    let mut changed = p.clone();
    changed.project.tracks[0]
        .instrument
        .as_mut()
        .unwrap()
        .main
        .gain_db = -6.0;
    let mut next = Renderer::new(changed);
    ALLOCATIONS.with(|v| v.set(0));
    TRACK_ALLOCATIONS.with(|v| v.set(true));
    next.inherit(&mut live);
    for i in 0..1000 {
        let a = next.next_sample();
        let b = reference.next_sample();
        if i > 240 {
            assert!((a[0] - b[0] * linear_gain(-6.0)).abs() < 1e-6);
        }
    }
    TRACK_ALLOCATIONS.with(|v| v.set(false));
    assert_eq!(ALLOCATIONS.with(Cell::get), 0);
    // Main envelopes use the same shared note lifecycle and can fan out to layer amplitude.
    let instrument = p.project.tracks[0].instrument.as_mut().unwrap();
    let envelope = EnvelopeInstance {
        mode: EnvelopeMode::Legato,
        settings: EnvelopeSettings {
            release: EnvelopeStageSettings {
                time_ms: 10.0,
                ..EnvelopeSettings::default().release
            },
            ..Default::default()
        },
        ..Default::default()
    };
    let source = ModulationSourceId {
        layer: instrument.main.id,
        unit: envelope.id,
    };
    instrument.main.envelopes.push(envelope);
    let mut route = Modulation::new(ModulationParameter::Amplitude);
    route.source = Some(source);
    route.amount = 1.0;
    instrument.layers[0].amplitude.modulations.push(route);
    p.project.validate().unwrap();
    let mut expected = vec![[0.0; 2]; 52000];
    Renderer::new(p.clone()).render_offline(&mut expected);
    assert!(expected[50_000..].iter().flatten().all(|s| *s == 0.0));
    let mut live = Renderer::new(p);
    live.play();
    ALLOCATIONS.with(|v| v.set(0));
    TRACK_ALLOCATIONS.with(|v| v.set(true));
    for (i, b) in expected.iter().enumerate() {
        let a = live.next_sample();
        if i > 240 {
            assert_eq!(a, *b);
        }
    }
    TRACK_ALLOCATIONS.with(|v| v.set(false));
    assert_eq!(ALLOCATIONS.with(Cell::get), 0);
}

#[test]
fn main_gain_precedes_nonlinear_track_effects() {
    let mut p = plan(Waveform::Saw, 48000);
    let mut drive = EffectInstance::drive();
    let EffectSettings::Drive(settings) = &mut drive.unit else {
        panic!()
    };
    settings.gain = 0.8;
    p.project.tracks[0].effects.push(drive);
    let mut bus = p.clone();
    bus.project.tracks[0]
        .instrument
        .as_mut()
        .unwrap()
        .main
        .gain_db = -12.0;
    let mut layer = p.clone();
    layer.project.tracks[0].instrument.as_mut().unwrap().layers[0].gain_db = -12.0;
    let mut expected = vec![[0.0; 2]; 3000];
    let mut actual = expected.clone();
    let mut post_effect = expected.clone();
    Renderer::new(layer).render_offline(&mut expected);
    Renderer::new(bus).render_offline(&mut actual);
    Renderer::new(p).render_offline(&mut post_effect);
    assert!(
        actual
            .iter()
            .zip(&expected)
            .all(|(a, b)| (a[0] - b[0]).abs() < 1e-6)
    );
    assert!(
        actual
            .iter()
            .zip(&post_effect)
            .any(|(a, b)| (a[0] - b[0] * linear_gain(-12.0)).abs() > 0.01)
    );
}

fn pitch_plan(rate: u32, shared: bool) -> (RenderPlan, [daw_engine::ModulationTarget; 2]) {
    let mut p = plan(Waveform::Sine, rate);
    let track = p.project.tracks[0].id;
    let instrument = p.project.tracks[0].instrument.as_mut().unwrap();
    instrument.layers[0].oscillators.push(OscillatorSettings {
        transpose: -12,
        ..Default::default()
    });
    let source = if shared {
        let mut lfo = LfoInstance::default();
        lfo.settings.rate_mode = LfoRateMode::Hz;
        lfo.settings.rate_hz = 3.0;
        lfo.settings.polarity = LfoPolarity::Bipolar;
        lfo.settings.restart = LfoRestart::Retrigger;
        let source = ModulationSourceId {
            layer: instrument.main.id,
            unit: lfo.id,
        };
        instrument.main.lfos.push(lfo);
        source
    } else {
        let l = &mut instrument.layers[0];
        let e = &mut l.envelopes[1];
        e.present = true;
        e.settings.attack.time_ms = 400.0;
        e.settings.attack.shape = CurveShape::Linear;
        e.settings.decay.time_ms = 0.0;
        e.settings.sustain = 1.0;
        ModulationSourceId {
            layer: l.id,
            unit: e.id,
        }
    };
    let layer = &mut instrument.layers[0];
    let targets = std::array::from_fn(|index| {
        let mut route = Modulation::new(ModulationParameter::Pitch);
        route.source = Some(source);
        route.target = Some(layer.oscillators[index].id);
        route.amount = if index == 0 { 12.0 } else { -6.0 };
        layer.oscillator_modulations.push(route);
        daw_engine::ModulationTarget::Oscillator {
            track,
            layer: layer.id,
            oscillator: layer.oscillators[index].id,
        }
    });
    p.project.validate().unwrap();
    (p, targets)
}

#[test]
fn oscillator_gain_targets_preserve_render_parity_extrema_and_history_without_allocation() {
    for rate in SAMPLE_RATES {
        for shared in [false, true] {
            let (mut p, targets) = pitch_plan(rate, shared);
            let layer = &mut p.project.tracks[0].instrument.as_mut().unwrap().layers[0];
            for route in &mut layer.oscillator_modulations {
                route.parameter = ModulationParameter::OscillatorGain;
            }
            p.project.validate().unwrap();
            let count = (rate as f32 * 0.4) as usize;
            let mut expected = vec![[0.0; 2]; count];
            Renderer::new(p.clone()).render_offline(&mut expected);
            let mut live = Renderer::new(p.clone());
            live.play();
            ALLOCATIONS.with(|v| v.set(0));
            TRACK_ALLOCATIONS.with(|v| v.set(true));
            for (i, sample) in expected.iter().enumerate() {
                let actual = live.next_sample();
                if i >= (rate / 200) as usize {
                    assert_eq!(actual, *sample);
                }
            }
            TRACK_ALLOCATIONS.with(|v| v.set(false));
            assert_eq!(ALLOCATIONS.with(Cell::get), 0);
            let a = live.modulation_values(targets[0]).unwrap();
            let b = live.modulation_values(targets[1]).unwrap();
            assert!(a[0].abs() < 1e-4 && (b[0] + 12.0).abs() < 1e-4);
            if shared {
                assert!((a[2] - a[3]).abs() < 1e-4);
                assert!(((a[2] + 12.0) + 2.0 * (b[2] + 12.0)).abs() < 1e-3);
                assert!((a[2] + 12.0).abs() > 0.5);
            } else {
                assert!(a[3] - a[2] > 7.0, "{a:?}");
                assert!(((a[2] + 12.0) + 2.0 * (b[3] + 12.0)).abs() < 1e-3);
            }
            let mut sought = [[0.0; 2]; 128];
            p.render(count as u64 - 1000, &mut sought);
            assert_eq!(&sought[..], &expected[count - 1000..count - 872]);
            let layer = &mut p.project.tracks[0].instrument.as_mut().unwrap().layers[0];
            layer.oscillators.reverse();
            layer.oscillator_modulations.reverse();
            let mut reference = Renderer::new(live.plan.clone());
            reference.play();
            for _ in 0..count {
                reference.next_sample();
            }
            let mut next = Renderer::new(p.clone());
            ALLOCATIONS.with(|v| v.set(0));
            TRACK_ALLOCATIONS.with(|v| v.set(true));
            next.inherit(&mut live);
            for _ in 0..1000 {
                assert_eq!(next.next_sample(), reference.next_sample());
            }
            TRACK_ALLOCATIONS.with(|v| v.set(false));
            assert_eq!(ALLOCATIONS.with(Cell::get), 0);
            // Stable targets survive reordering. Disabling routes returns to the saved gains.
            let layer = &mut p.project.tracks[0].instrument.as_mut().unwrap().layers[0];
            for route in &mut layer.oscillator_modulations {
                route.enabled = false;
            }
            let mut off = Renderer::new(p);
            off.inherit(&mut next);
            for _ in 0..rate / 20 {
                off.next_sample();
            }
            for target in targets {
                assert!((off.modulation_values(target).unwrap()[2] + 12.0).abs() < 1e-3);
            }
        }
    }
}

#[test]
fn oscillator_pitch_targets_share_local_envelopes_and_main_lfos_with_live_export_and_seek_parity() {
    for rate in SAMPLE_RATES {
        for shared in [false, true] {
            let (p, targets) = pitch_plan(rate, shared);
            let count = (rate as f32 * 0.4) as usize;
            let mut expected = vec![[0.0; 2]; count];
            Renderer::new(p.clone()).render_offline(&mut expected);
            let mut live = Renderer::new(p.clone());
            live.play();
            for (i, sample) in expected.iter().enumerate() {
                let actual = live.next_sample();
                if i >= (rate / 200) as usize {
                    assert_eq!(actual, *sample);
                }
            }
            let a = live.modulation_values(targets[0]).unwrap();
            let b = live.modulation_values(targets[1]).unwrap();
            if shared {
                assert!((a[0] - a[1]).abs() < 1e-4);
                assert!((a[0] + 2.0 * (b[0] + 12.0)).abs() < 1e-4, "{a:?} {b:?}");
                assert!(a[0].abs() > 0.5);
            } else {
                // Overlapping notes have different contour ages, not a single bus pitch.
                assert!(a[1] - a[0] > 7.0, "{a:?}");
                assert!((a[0] + 2.0 * (b[1] + 12.0)).abs() < 1e-4, "{a:?} {b:?}");
                assert!((a[1] + 2.0 * (b[0] + 12.0)).abs() < 1e-4, "{a:?} {b:?}");
            }
            let mut blocked = vec![[0.0; 2]; count];
            let mut renderer = Renderer::new(p.clone());
            for block in blocked.chunks_mut(127) {
                renderer.render_offline(block);
            }
            assert_eq!(blocked, expected);
            let start = count as u64 - 1000;
            let mut sought = [[0.0; 2]; 128];
            p.render(start, &mut sought);
            assert_eq!(&sought[..], &expected[start as usize..start as usize + 128]);
            live.pause();
            let held = live.modulation_values(targets[0]).unwrap();
            for _ in 0..300 {
                live.next_sample();
            }
            assert_eq!(
                &live.modulation_values(targets[0]).unwrap()[..2],
                &held[..2]
            );
            live.stop();
            assert!(live.modulation_values(targets[0]).unwrap()[0].is_nan());
            // Continuous or pitch-only contour sources cannot extend the voice's amplitude gate.
            let mut tail = [[0.0; 2]; 128];
            p.render(u64::from(rate) * 3 / 2, &mut tail);
            assert!(tail.iter().all(|s| *s == [0.0; 2]));
        }
    }
}

#[test]
fn pitch_routing_retargets_by_oscillator_id_without_resetting_phase_or_allocating() {
    let (p, targets) = pitch_plan(48_000, true);
    let mut current = Renderer::new(p.clone());
    let mut reference = Renderer::new(p.clone());
    current.play();
    reference.play();
    for _ in 0..13000 {
        current.next_sample();
        reference.next_sample();
    }
    let mut reordered = p.clone();
    let layer = &mut reordered.project.tracks[0]
        .instrument
        .as_mut()
        .unwrap()
        .layers[0];
    layer.oscillators.reverse();
    layer.oscillator_modulations.reverse();
    layer.oscillator_modulation_open = true;
    let mut next = Renderer::new(reordered.clone());
    ALLOCATIONS.with(|v| v.set(0));
    TRACK_ALLOCATIONS.with(|v| v.set(true));
    next.inherit(&mut current);
    for _ in 0..1500 {
        assert_eq!(next.next_sample(), reference.next_sample());
    }
    TRACK_ALLOCATIONS.with(|v| v.set(false));
    assert_eq!(ALLOCATIONS.with(Cell::get), 0);
    assert_eq!(
        &next.modulation_values(targets[0]).unwrap()[..2],
        &reference.modulation_values(targets[0]).unwrap()[..2]
    );
    // Disable routing, preserving the base transpose, voices, and source phase.
    let layer = &mut reordered.project.tracks[0]
        .instrument
        .as_mut()
        .unwrap()
        .layers[0];
    for route in &mut layer.oscillator_modulations {
        route.enabled = false;
    }
    let mut off = Renderer::new(reordered);
    ALLOCATIONS.with(|v| v.set(0));
    TRACK_ALLOCATIONS.with(|v| v.set(true));
    off.inherit(&mut next);
    for _ in 0..2000 {
        assert!(off.next_sample().iter().all(|v| v.is_finite()));
    }
    TRACK_ALLOCATIONS.with(|v| v.set(false));
    assert_eq!(ALLOCATIONS.with(Cell::get), 0);
    assert!(off.modulation_values(targets[0]).unwrap()[0].abs() < 1e-4);
    assert!((off.modulation_values(targets[1]).unwrap()[0] + 12.0).abs() < 1e-4);
    assert_eq!(
        off.plan.project.tracks[0]
            .instrument
            .as_ref()
            .unwrap()
            .layers[0]
            .oscillators[1]
            .transpose,
        0
    );
}

#[test]
fn pitch_modulation_repeats_deterministically_at_loop_boundaries_without_callback_allocation() {
    let (mut p, _) = pitch_plan(48_000, true);
    p.project.transport.r#loop = Loop {
        enabled: true,
        start_frame: 0,
        end_frame: 24000,
    };
    let mut live = Renderer::new(p);
    live.play();
    live.ramp = 1.0;
    let mut first = vec![[0.0; 2]; 24000];
    for sample in &mut first {
        *sample = live.next_sample();
    }
    ALLOCATIONS.with(|v| v.set(0));
    TRACK_ALLOCATIONS.with(|v| v.set(true));
    for (i, expected) in first.iter().enumerate() {
        let actual = live.next_sample();
        if i > 2400 {
            assert!((actual[0] - expected[0]).abs() < 1e-5, "{i}");
        }
    }
    live.seek(12000);
    for _ in 0..1000 {
        assert!(live.next_sample().iter().all(|v| v.is_finite()));
    }
    TRACK_ALLOCATIONS.with(|v| v.set(false));
    assert_eq!(ALLOCATIONS.with(Cell::get), 0);
}

fn modulated_lfo_plan() -> RenderPlan {
    let mut p = lfo_plan(LfoRestart::Retrigger, LfoPolarity::Bipolar);
    let i = p.project.tracks[0].instrument.as_mut().unwrap();
    let layer = &mut i.layers[0];
    let e = &mut layer.envelopes[0];
    e.present = true;
    e.mode = EnvelopeMode::Legato;
    e.settings.attack.time_ms = 100.0;
    e.settings.sustain = 1.0;
    let source = ModulationSourceId {
        layer: layer.id,
        unit: e.id,
    };
    let lfo = &mut layer.lfos[0];
    lfo.settings.depth = 0.0;
    lfo.modulations.push(Modulation {
        source: Some(source),
        amount: 1.0,
        ..Modulation::new(ModulationParameter::LfoDepth)
    });
    let mut provider = LfoInstance::default();
    provider.settings.rate_mode = LfoRateMode::Hz;
    provider.settings.rate_hz = 0.5;
    lfo.modulations.push(Modulation {
        source: Some(ModulationSourceId {
            layer: i.main.id,
            unit: provider.id,
        }),
        amount: 2.0,
        ..Modulation::new(ModulationParameter::LfoRate)
    });
    i.main.lfos.push(provider);
    p.project.validate().unwrap();
    p
}
#[test]
fn modulated_lfos_match_live_export_blocks_and_graph_order_without_callback_allocations() {
    let p = modulated_lfo_plan();
    let mut expected = vec![[0.0; 2]; 12_000];
    Renderer::new(p.clone()).render_offline(&mut expected);
    let mut blocked = vec![[0.0; 2]; expected.len()];
    let mut blocks = Renderer::new(p.clone());
    for block in blocked.chunks_mut(137) {
        blocks.render_offline(block);
    }
    assert_eq!(expected, blocked);
    let mut random = [[0.0; 2]; 64];
    p.render(7000, &mut random);
    assert_eq!(&random[..], &expected[7000..7064]);
    let i = p.project.tracks[0].instrument.as_ref().unwrap();
    let key = daw_engine::ModulationTarget::Lfo {
        track: p.project.tracks[0].id,
        layer: i.layers[0].id,
        unit: i.layers[0].lfos[0].id,
    };
    let mut live = Renderer::new(p.clone());
    live.play();
    ALLOCATIONS.with(|v| v.set(0));
    TRACK_ALLOCATIONS.with(|v| v.set(true));
    for (frame, expected) in expected.iter().enumerate() {
        let sample = live.next_sample();
        if frame > 240 {
            assert_eq!(sample, *expected);
        }
        assert!(live.modulation_values(key).unwrap()[0].is_finite());
    }
    live.pause();
    let paused = live.playhead;
    for _ in 0..100 {
        live.next_sample();
    }
    assert_eq!(live.playhead, paused);
    live.seek(4000);
    TRACK_ALLOCATIONS.with(|v| v.set(false));
    assert_eq!(ALLOCATIONS.with(Cell::get), 0);
    let values = blocks.modulation_values(key).unwrap();
    assert!(values[0] > 0.9 && values[1] > 3.0, "{values:?}");
    // A direct seek resets accumulated frequency history, consistently on every run.
    let mut sought_a = Renderer::new(p.clone());
    let mut sought_b = Renderer::new(p.clone());
    sought_a.seek(7000);
    sought_b.seek(7000);
    let mut a = [[0.0; 2]; 600];
    let mut b = a;
    sought_a.render_offline(&mut a);
    sought_b.render_offline(&mut b);
    assert_eq!(a, b);
    // Moving the provider before the destination in saved layout changes no samples.
    let mut reordered = p.clone();
    let i = reordered.project.tracks[0].instrument.as_mut().unwrap();
    let provider = i.main.lfos.remove(0);
    let old = ModulationSourceId {
        layer: i.main.id,
        unit: provider.id,
    };
    let new = ModulationSourceId {
        layer: i.layers[0].id,
        unit: provider.id,
    };
    i.layers[0].lfos[0].modulations[1].source = Some(new);
    i.layers[0].lfos.insert(0, provider);
    assert_ne!(old, new);
    let mut moved = vec![[0.0; 2]; expected.len()];
    Renderer::new(reordered).render_offline(&mut moved);
    assert_eq!(moved, expected);
    let mut loop_plan = p;
    // A repeating comparison needs both the LFO and its Rate source to retrigger.
    loop_plan.project.tracks[0]
        .instrument
        .as_mut()
        .unwrap()
        .main
        .lfos[0]
        .settings
        .restart = LfoRestart::Retrigger;
    loop_plan.project.transport.r#loop = Loop {
        enabled: true,
        start_frame: 0,
        end_frame: 12_000,
    };
    let mut looped = Renderer::new(loop_plan);
    looped.play();
    looped.ramp = 1.0;
    let mut first = vec![[0.0; 2]; 12_000];
    for sample in &mut first {
        *sample = looped.next_sample();
    }
    for (frame, sample) in first.iter().enumerate() {
        let actual = looped.next_sample();
        if frame > 2400 {
            assert!((actual[0] - sample[0]).abs() < 1e-5, "loop {frame}");
        }
    }
}
#[test]
fn live_lfo_depth_rate_and_connection_edits_retain_voices_and_prepared_storage() {
    let p = modulated_lfo_plan();
    let mut live = Renderer::new(p.clone());
    live.play();
    for _ in 0..4000 {
        live.next_sample();
    }
    let mut edited = p.clone();
    let lfo = &mut edited.project.tracks[0].instrument.as_mut().unwrap().layers[0].lfos[0];
    lfo.settings.rate_hz = 5.0;
    lfo.settings.depth = 0.2;
    lfo.modulations[0].amount = 0.5;
    lfo.modulations[1].enabled = false;
    let mut next = Renderer::new(edited);
    ALLOCATIONS.with(|v| v.set(0));
    TRACK_ALLOCATIONS.with(|v| v.set(true));
    next.inherit(&mut live);
    for _ in 0..2000 {
        assert!(next.next_sample().into_iter().all(f32::is_finite));
    }
    TRACK_ALLOCATIONS.with(|v| v.set(false));
    assert_eq!(ALLOCATIONS.with(Cell::get), 0);
    assert_eq!(next.playhead, 6000);
    let i = next.plan.project.tracks[0].instrument.as_ref().unwrap();
    let key = daw_engine::ModulationTarget::Lfo {
        track: next.plan.project.tracks[0].id,
        layer: i.layers[0].id,
        unit: i.layers[0].lfos[0].id,
    };
    let values = next.modulation_values(key).unwrap();
    assert!(
        (values[0] - 0.7).abs() < 0.0001 && (values[1] - 5.0).abs() < 0.0001,
        "{values:?}"
    );
}

#[test]
fn note_relative_envelopes_share_live_export_blocks_and_allocation_free_retargeting() {
    for mode in EnvelopeMode::ALL {
        let mut p = plan(Waveform::Saw, 48_000);
        let e = &mut p.project.tracks[0].instrument.as_mut().unwrap().layers[0].envelopes[0];
        e.mode = mode;
        e.settings = EnvelopeSettings {
            timing: EnvelopeTiming::Note,
            attack_note: 0.5,
            decay_note: 0.25,
            ..Default::default()
        };
        p.project.validate().unwrap();
        let mut expected = vec![[0.0; 2]; 60_000];
        Renderer::new(p.clone()).render_offline(&mut expected);
        let mut blocked = expected.clone();
        let mut blocks = Renderer::new(p.clone());
        for block in blocked.chunks_mut(137) {
            blocks.render_offline(block);
        }
        assert_eq!(expected, blocked);
        let mut random = [[0.0; 2]; 64];
        p.render(15_000, &mut random);
        assert_eq!(&random[..], &expected[15_000..15_064]);
        let mut live = Renderer::new(p.clone());
        live.play();
        ALLOCATIONS.with(|v| v.set(0));
        TRACK_ALLOCATIONS.with(|v| v.set(true));
        for (frame, sample) in expected.iter().enumerate() {
            let actual = live.next_sample();
            if frame >= 240 {
                assert_eq!(actual, *sample);
            }
        }
        live.seek(6000);
        for _ in 0..1000 {
            live.next_sample();
        }
        TRACK_ALLOCATIONS.with(|v| v.set(false));
        assert_eq!(ALLOCATIONS.with(Cell::get), 0);
        p.project.tracks[0].instrument.as_mut().unwrap().layers[0].envelopes[0]
            .settings
            .attack_note = 0.75;
        let mut updated = Renderer::new(p);
        ALLOCATIONS.with(|v| v.set(0));
        TRACK_ALLOCATIONS.with(|v| v.set(true));
        updated.inherit(&mut live);
        for _ in 0..1000 {
            assert!(updated.next_sample().into_iter().all(f32::is_finite));
        }
        TRACK_ALLOCATIONS.with(|v| v.set(false));
        assert_eq!(ALLOCATIONS.with(Cell::get), 0);
        assert_eq!(updated.playhead, 8000);
    }
}

fn macro_plan() -> RenderPlan {
    let mut p = plan(Waveform::Saw, 48_000);
    let i = p.project.tracks[0].instrument.as_mut().unwrap();
    let l = &mut i.layers[0];
    l.macro_module.add();
    l.macro_module.add();
    l.macro_module.controls[0].settings.value = 0.25;
    l.macro_module.controls[1].settings.value = 0.6;
    let a = ModulationSourceId {
        layer: l.id,
        unit: l.macro_module.controls[0].id,
    };
    let b = ModulationSourceId {
        layer: l.id,
        unit: l.macro_module.controls[1].id,
    };
    let mut lfo = LfoInstance::default();
    lfo.settings.depth = 0.0;
    lfo.modulations.push(Modulation {
        source: Some(a),
        amount: 1.0,
        ..Modulation::new(ModulationParameter::LfoDepth)
    });
    l.macro_module.modulations.push(Modulation {
        source: Some(ModulationSourceId {
            layer: l.id,
            unit: lfo.id,
        }),
        target: Some(b.unit),
        amount: -0.4,
        ..Modulation::new(ModulationParameter::MacroValue)
    });
    l.lfos.push(lfo);
    l.oscillator_modulations.push(Modulation {
        source: Some(a),
        target: Some(l.oscillators[0].id),
        amount: 12.0,
        ..Modulation::new(ModulationParameter::Pitch)
    });
    l.amplitude.modulations.push(Modulation {
        source: Some(a),
        amount: 0.8,
        ..Modulation::new(ModulationParameter::Amplitude)
    });
    let mut filter = EffectInstance::auto_filter();
    if let EffectSettings::AutoFilter(s) = &mut filter.unit {
        s.lfo_enabled = false;
        s.modulations.push(Modulation {
            source: Some(a),
            amount: 2.0,
            ..Modulation::new(ModulationParameter::Frequency)
        });
    }
    let mut drive = EffectInstance::drive();
    if let EffectSettings::Drive(s) = &mut drive.unit {
        s.modulations.push(Modulation {
            source: Some(b),
            amount: 0.5,
            ..Modulation::new(ModulationParameter::DriveGain)
        });
    }
    p.project.tracks[0].effects = vec![filter, drive];
    p.project.validate().unwrap();
    p
}
#[test]
fn macros_fan_out_through_lfo_dependencies_with_live_export_block_and_layout_parity() {
    let p = macro_plan();
    let mut expected = vec![[0.0; 2]; 52_000];
    Renderer::new(p.clone()).render_offline(&mut expected);
    assert!(expected.iter().flatten().all(|v| v.is_finite()));
    assert!(expected[4000..8000].iter().any(|s| s[0].abs() > 0.01));
    let mut blocks = Renderer::new(p.clone());
    let mut actual = expected.clone();
    for block in actual.chunks_mut(137) {
        blocks.render_offline(block);
    }
    assert_eq!(actual, expected);
    let mut range = [[0.0; 2]; 128];
    p.render(13_000, &mut range);
    assert_eq!(range, expected[13_000..13_128]);
    let i = p.project.tracks[0].instrument.as_ref().unwrap();
    let target = daw_engine::ModulationTarget::Macro {
        track: p.project.tracks[0].id,
        layer: i.layers[0].id,
        unit: i.layers[0].macro_module.controls[0].id,
    };
    let mut live = Renderer::new(p.clone());
    live.play();
    ALLOCATIONS.with(|v| v.set(0));
    TRACK_ALLOCATIONS.with(|v| v.set(true));
    for (frame, sample) in expected.iter().enumerate() {
        let got = live.next_sample();
        if frame > 240 {
            assert_eq!(got, *sample);
        }
        assert_eq!(live.modulation_values(target).unwrap()[0], 0.25);
    }
    live.pause();
    let position = live.playhead;
    for _ in 0..100 {
        live.next_sample();
    }
    assert_eq!(live.playhead, position);
    live.seek(13_000);
    live.play();
    for _ in 0..600 {
        assert!(live.next_sample().iter().all(|v| v.is_finite()));
    }
    TRACK_ALLOCATIONS.with(|v| v.set(false));
    assert_eq!(ALLOCATIONS.with(Cell::get), 0);
    // Display-name and component-layout edits retain audio state and route identities.
    let mut original = Renderer::new(p.clone());
    original.play();
    for _ in 0..1000 {
        original.next_sample();
    }
    let mut named = p.clone();
    named.project.tracks[0].instrument.as_mut().unwrap().layers[0]
        .macro_module
        .controls[0]
        .name = Some("Brightness".into());
    let layer = &named.project.tracks[0].instrument.as_ref().unwrap().layers[0];
    let owner = layer.id;
    let units = [
        InstrumentComponent::Macros,
        InstrumentComponent::Lfo(layer.lfos[0].id),
    ];
    let group = named
        .project
        .component_group_transfer(named.project.tracks[0].id, owner, owner, &units, 1, false)
        .unwrap();
    assert!(group.changed);
    named.project.edit(group.edit).unwrap();
    let mut ordered_audio = vec![[0.0; 2]; expected.len()];
    Renderer::new(named.clone()).render_offline(&mut ordered_audio);
    assert_eq!(ordered_audio, expected);
    let mut renamed = Renderer::new(named);
    ALLOCATIONS.with(|v| v.set(0));
    TRACK_ALLOCATIONS.with(|v| v.set(true));
    renamed.inherit(&mut original);
    for sample in &expected[1000..2000] {
        assert_eq!(renamed.next_sample(), *sample);
    }
    TRACK_ALLOCATIONS.with(|v| v.set(false));
    assert_eq!(ALLOCATIONS.with(Cell::get), 0);
    let mut changed = p.clone();
    changed.project.tracks[0]
        .instrument
        .as_mut()
        .unwrap()
        .layers[0]
        .macro_module
        .controls
        .swap(0, 1);
    let mut reordered = vec![[0.0; 2]; expected.len()];
    Renderer::new(changed).render_offline(&mut reordered);
    assert_eq!(
        reordered, expected,
        "Saved strip order must not change provider order or destinations"
    );
    let mut changed = p;
    let module = &mut changed.project.tracks[0]
        .instrument
        .as_mut()
        .unwrap()
        .layers[0]
        .macro_module;
    module.controls[0].settings.value = 0.75;
    module.controls[1].enabled = false;
    module.modulations[0].amount = -0.1;
    let mut next = Renderer::new(changed);
    ALLOCATIONS.with(|v| v.set(0));
    TRACK_ALLOCATIONS.with(|v| v.set(true));
    next.inherit(&mut live);
    for _ in 0..1000 {
        assert!(next.next_sample().iter().all(|v| v.is_finite()));
    }
    assert_eq!(next.modulation_values(target).unwrap()[0], 0.75);
    TRACK_ALLOCATIONS.with(|v| v.set(false));
    assert_eq!(ALLOCATIONS.with(Cell::get), 0);
}
#[test]
fn unassigned_and_disabled_macro_modules_preserve_audio_and_never_extend_notes() {
    let baseline = plan(Waveform::Square, 48_000);
    let mut p = baseline.clone();
    let l = &mut p.project.tracks[0].instrument.as_mut().unwrap().layers[0];
    l.macro_module.add();
    l.macro_module.controls[0].settings.value = 1.0;
    let mut reference = vec![[0.0; 2]; 52_000];
    let mut actual = reference.clone();
    Renderer::new(baseline.clone()).render_offline(&mut reference);
    Renderer::new(p.clone()).render_offline(&mut actual);
    assert_eq!(reference, actual);
    let l = &mut p.project.tracks[0].instrument.as_mut().unwrap().layers[0];
    l.macro_module.enabled = false;
    l.amplitude.modulations.push(Modulation {
        source: Some(ModulationSourceId {
            layer: l.id,
            unit: l.macro_module.controls[0].id,
        }),
        amount: 1.0,
        ..Modulation::new(ModulationParameter::Amplitude)
    });
    Renderer::new(p.clone()).render_offline(&mut actual);
    assert_eq!(reference, actual);
    p.project.tracks[0].instrument.as_mut().unwrap().layers[0]
        .macro_module
        .enabled = true;
    Renderer::new(p).render_offline(&mut actual);
    assert_ne!(
        reference, actual,
        "Continuous value one raises the additive gain"
    );
    assert!(actual[50_000..].iter().flatten().all(|v| *v == 0.0));
}

#[test]
fn output_cutoff_macro_retargets_the_playing_eq_without_renderer_reconstruction() {
    use daw_engine::{EffectUpdate, ModulationTarget};

    let mut original = plan(Waveform::Saw, 48_000);
    let track = &mut original.project.tracks[0];
    let output = &mut track.instrument.as_mut().unwrap().main;
    output.macro_module.add();
    let source = ModulationSourceId {
        layer: output.id,
        unit: output.macro_module.controls[0].id,
    };
    let mut eq = EffectInstance::multiband_equalizer();
    let EffectSettings::MultibandEq(settings) = &mut eq.unit else {
        unreachable!()
    };
    settings.bands[0].mode = EqBandMode::LowPass;
    let band = settings.bands[0].id;
    settings.modulations.push(Modulation {
        source: Some(source),
        target: Some(band),
        amount: 5.0,
        ..Modulation::new(ModulationParameter::EqBandFrequency)
    });
    let target = ModulationTarget::EffectBand {
        effect: eq.id,
        band,
    };
    track
        .effects
        .extend([eq, EffectInstance::saturator(), EffectInstance::saturator()]);
    original.project.validate().unwrap();
    let mut renderer = Renderer::new(original.clone());
    renderer.play();
    for _ in 0..1024 {
        renderer.next_sample();
    }
    let initial_frequency = renderer.modulation_snapshot(target).unwrap()[1];

    let mut active = original;
    let mut previous_frequency = initial_frequency;
    for value in [0.25, 0.9, 0.0] {
        let mut desired = active.clone();
        desired.project.tracks[0]
            .instrument
            .as_mut()
            .unwrap()
            .main
            .macro_module
            .controls[0]
            .settings
            .value = value;
        let mut update = EffectUpdate::prepare_controls(&active, &desired)
            .expect("an Output Macro value must reach the active renderer through controls");
        assert_eq!(update.prepared_processors(), 0);
        assert!(update.plan().same_processing_plan(&desired));
        assert!(EffectUpdate::prepare(&active, desired.clone()).is_some());

        let frame = renderer.playhead;
        ALLOCATIONS.with(|count| count.set(0));
        TRACK_ALLOCATIONS.with(|track| track.set(true));
        renderer.apply_effect_update(&mut update);
        for _ in 0..512 {
            renderer.next_sample();
        }
        TRACK_ALLOCATIONS.with(|track| track.set(false));
        assert_eq!(ALLOCATIONS.with(Cell::get), 0);
        assert_eq!(renderer.playhead, frame + 512);
        let frequency = renderer.modulation_snapshot(target).unwrap()[1];
        if value == 0.0 {
            assert!(frequency < previous_frequency - 100.0);
            for _ in 0..2048 {
                renderer.next_sample();
            }
            let settled = renderer.modulation_snapshot(target).unwrap()[1];
            assert!((settled - initial_frequency).abs() < 1.0);
        } else {
            assert!(frequency > previous_frequency + 100.0);
        }
        previous_frequency = frequency;
        active = desired;
    }
}

#[test]
fn effect_modulation_shared_providers_match_live_export_blocks_seek_loop_and_updates() {
    use daw_engine::ModulationTarget;
    for (kind, rate) in
        [(0, 48000), (1, 48000)]
            .into_iter()
            .chain(SAMPLE_RATES.into_iter().flat_map(|rate| {
                [
                    (2, rate),
                    (3, rate),
                    (4, rate),
                    (5, rate),
                    (6, rate),
                    (7, rate),
                    (8, rate),
                ]
            }))
    {
        for provider in 0..3 {
            let mut p = plan(Waveform::Saw, rate);
            let instrument = p.project.tracks[0].instrument.as_mut().unwrap();
            let main = &mut instrument.main;
            let source = match provider {
                0 => {
                    let e = EnvelopeInstance {
                        mode: EnvelopeMode::Retrigger,
                        ..Default::default()
                    };
                    let id = ModulationSourceId {
                        layer: main.id,
                        unit: e.id,
                    };
                    main.envelopes.push(e);
                    id
                }
                1 => {
                    let mut lfo = LfoInstance::default();
                    lfo.settings.rate_mode = LfoRateMode::Hz;
                    lfo.settings.rate_hz = 7.0;
                    let id = ModulationSourceId {
                        layer: main.id,
                        unit: lfo.id,
                    };
                    main.lfos.push(lfo);
                    id
                }
                _ => {
                    main.macro_module.add();
                    main.macro_module.controls[0].settings.value = 0.7;
                    ModulationSourceId {
                        layer: main.id,
                        unit: main.macro_module.controls[0].id,
                    }
                }
            };
            let mut effect = [
                EffectInstance::equalizer,
                EffectInstance::compressor,
                EffectInstance::limiter,
                EffectInstance::ott,
                EffectInstance::direction_mixer,
                EffectInstance::stereo_spread,
                EffectInstance::bitcrusher,
                EffectInstance::saturator,
                EffectInstance::filter,
            ][kind]();
            let target = ModulationTarget::Effect(effect.id);
            let parameters = [
                &ModulationParameter::EQUALIZER[..],
                &ModulationParameter::COMPRESSOR[..],
                &ModulationParameter::LIMITER[..],
                &ModulationParameter::OTT[..],
                &ModulationParameter::DIRECTION_MIXER[..],
                &ModulationParameter::STEREO_SPREAD[..],
                &ModulationParameter::BITCRUSHER[..],
                &ModulationParameter::SATURATOR[..],
                &ModulationParameter::FILTER[..],
            ][kind];
            let amounts = [
                &[6.0, 0.5, 0.3, -6.0, 6.0, -0.5, 0.3][..],
                &[-12.0, 2.0, 1.0, -1.0, 3.0, 6.0, -0.25][..],
                &[6.0, -1.0, 2.0, -6.0][..],
                &[
                    0.5, -0.5, -0.3, 6.0, -3.0, 0.5, -0.5, -0.3, 6.0, -3.0, 0.5, -0.5, -0.3, 6.0,
                    -3.0, 0.5, -0.5, 6.0, -0.25,
                ][..],
                &[45.0, 0.5][..],
                &[0.3, 0.3, 0.5, -0.5][..],
                &[6.0, -12.0, 8.0, -6.0, -0.25][..],
                &[12.0, -6.0, -0.25][..],
                &[1.0, 0.5, -6.0, -0.2][..],
            ][kind];
            let routes = match &mut effect.unit {
                EffectSettings::Compressor(s) => &mut s.modulations,
                EffectSettings::Eq3(s) => &mut s.modulations,
                EffectSettings::Limiter(s) => &mut s.modulations,
                EffectSettings::Ott(s) => &mut s.modulations,
                EffectSettings::DirectionMixer(s) => &mut s.modulations,
                EffectSettings::StereoSpread(s) => &mut s.modulations,
                EffectSettings::Bitcrusher(s) => &mut s.modulations,
                EffectSettings::Saturator(s) => &mut s.modulations,
                EffectSettings::Filter(s) => &mut s.modulations,
                _ => unreachable!(),
            };
            *routes = parameters
                .iter()
                .copied()
                .zip(amounts.iter().copied())
                .map(|(parameter, amount)| Modulation {
                    source: Some(source),
                    amount,
                    ..Modulation::new(parameter)
                })
                .collect();
            let cancel = [
                ModulationParameter::EqLowQ,
                ModulationParameter::CompressorKnee,
                ModulationParameter::LimiterLookahead,
                ModulationParameter::OttMidDepth,
                ModulationParameter::DirectionMixerSpread,
                ModulationParameter::StereoSpreadLowerIntensity,
                ModulationParameter::BitcrusherResolution,
                ModulationParameter::SaturatorDrive,
                ModulationParameter::Resonance,
            ][kind];
            for amount in [1.0, -1.0] {
                routes.push(Modulation {
                    source: Some(source),
                    amount,
                    ..Modulation::new(cancel)
                });
            }
            p.project.tracks[0].effects.push(effect);
            p.project.validate().unwrap();
            let mut expected = vec![[0.0; 2]; 4096];
            Renderer::new(p.clone()).render_offline(&mut expected);
            let mut blocks = Renderer::new(p.clone());
            let mut chunked = vec![[0.0; 2]; expected.len()];
            for block in chunked.chunks_mut(127) {
                blocks.render_offline(block);
            }
            assert_eq!(chunked, expected);
            let mut live = Renderer::new(p.clone());
            live.play();
            ALLOCATIONS.with(|c| c.set(0));
            TRACK_ALLOCATIONS.with(|c| c.set(true));
            for (frame, expected) in expected.iter().enumerate() {
                let actual = live.next_sample();
                if frame > rate as usize / 200 {
                    assert_eq!(actual, *expected);
                }
            }
            assert!(
                live.modulation_snapshot(target).unwrap()[..parameters.len()]
                    .iter()
                    .all(|v| v.is_finite())
            );
            let snapshot = live.modulation_snapshot(target).unwrap();
            live.pause();
            for _ in 0..300 {
                live.next_sample();
            }
            live.play();
            live.seek(1000);
            live.stop();
            TRACK_ALLOCATIONS.with(|c| c.set(false));
            assert_eq!(ALLOCATIONS.with(Cell::get), 0);
            let mut random = [[0.0; 2]; 64];
            p.render(3000, &mut random);
            assert_eq!(&random[..], &expected[3000..3064]);
            let mut dry = p.clone();
            for route in dry.project.tracks[0].effects[0].unit.modulations_mut() {
                route.enabled = false;
            }
            let mut unmodulated = vec![[0.0; 2]; expected.len()];
            Renderer::new(dry).render_offline(&mut unmodulated);
            assert!(
                unmodulated
                    .iter()
                    .zip(&expected)
                    .any(|(a, b)| (a[0] - b[0]).abs() > 1e-4)
            );
            let mut uninterrupted = Renderer::new(p.clone());
            uninterrupted.play();
            for _ in 0..4096 {
                uninterrupted.next_sample();
            }
            assert_eq!(
                uninterrupted
                    .modulation_snapshot(target)
                    .unwrap()
                    .map(f32::to_bits),
                snapshot.map(f32::to_bits)
            );
            let mut reordered = p.clone();
            reordered.project.tracks[0].effects[0]
                .unit
                .modulations_mut()
                .reverse();
            match &mut reordered.project.tracks[0].effects[0].unit {
                EffectSettings::Eq3(s) => s.modulation_open = true,
                EffectSettings::Compressor(s) => s.modulation_open = true,
                EffectSettings::Limiter(s) => s.modulation_open = true,
                EffectSettings::Ott(s) => s.modulation_open = true,
                EffectSettings::DirectionMixer(s) => s.modulation_open = true,
                EffectSettings::StereoSpread(s) => s.modulation_open = true,
                EffectSettings::Bitcrusher(s) => s.modulation_open = true,
                EffectSettings::Saturator(s) => s.modulation_open = true,
                EffectSettings::Filter(s) => s.modulation_open = true,
                _ => unreachable!(),
            }
            let mut replacement = Renderer::new(reordered.clone());
            let mut reference = Renderer::new(p.clone());
            reference.play();
            for _ in 0..4096 {
                reference.next_sample();
            }
            ALLOCATIONS.with(|c| c.set(0));
            TRACK_ALLOCATIONS.with(|c| c.set(true));
            replacement.inherit(&mut uninterrupted);
            for _ in 0..512 {
                let actual = replacement.next_sample();
                let expected = reference.next_sample();
                assert!((actual[0] - expected[0]).abs() < 1e-6);
            }
            TRACK_ALLOCATIONS.with(|c| c.set(false));
            assert_eq!(ALLOCATIONS.with(Cell::get), 0);
            let routes = reordered.project.tracks[0].effects[0]
                .unit
                .modulations_mut();
            routes[0].amount *= 0.5;
            routes[1].enabled = false;
            let mut changed = Renderer::new(reordered);
            ALLOCATIONS.with(|c| c.set(0));
            TRACK_ALLOCATIONS.with(|c| c.set(true));
            changed.inherit(&mut replacement);
            for _ in 0..512 {
                assert!(changed.next_sample().iter().all(|v| v.is_finite()));
            }
            TRACK_ALLOCATIONS.with(|c| c.set(false));
            assert_eq!(ALLOCATIONS.with(Cell::get), 0);
            p.project.transport.r#loop = Loop {
                enabled: true,
                start_frame: 500,
                end_frame: 1500,
            };
            let mut a = Renderer::new(p.clone());
            let mut b = Renderer::new(p);
            a.play();
            b.play();
            for _ in 0..4000 {
                assert_eq!(a.next_sample(), b.next_sample());
            }
        }
    }
}

fn sampler_plan(rate: u32, trigger: SamplerTrigger) -> RenderPlan {
    let mut p = plan(Waveform::Sine, rate);
    let track = p.project.tracks[0].id;
    let clip = p.project.tracks[0].clips[0].id;
    p.project
        .edit(Edit::ReplaceMidiPattern {
            clip_id: clip,
            pattern: MidiPattern {
                length_ticks: 3840,
                notes: vec![MidiNote {
                    id: Id::from_u128(1),
                    start_tick: 0,
                    length_ticks: 120,
                    pitch: 20,
                    velocity: 127,
                }],
            },
        })
        .unwrap();
    let asset = Id::new_v4();
    let id = Id::new_v4();
    let length = u64::from(rate) / 5;
    let layer = &mut p.project.tracks[0].instrument.as_mut().unwrap().layers[0];
    layer.oscillators.clear();
    layer.envelopes.clear();
    layer.amplitude = Default::default();
    layer.sampler = Some(SamplerSettings {
        id,
        root_note: 20,
        trigger,
        end_frame: length,
        input: Some(SamplerInput {
            reversed: false,
            asset_id: asset,
            name: "Stereo sample".into(),
            source_offset_frame: 0,
            length_frames: length,
            repeat: None,
            stretch: None,
        }),
        ..Default::default()
    });
    let metadata = SourceMetadata {
        sample_rate_hz: rate,
        channels: 2,
        sample_format: "ieee_float".into(),
        bits_per_sample: 32,
    };
    p.project.assets.push(Asset {
        id: asset,
        name: "sample.wav".into(),
        source: Source {
            kind: "external".into(),
            path: "sample.wav".into(),
            storage: None,
            path_kind: "relative".into(),
        },
        source_metadata: metadata.clone(),
        decoded_frame_count: length,
        midi_pattern: None,
        rendered_audio: None,
        compound_audio: None,
        beat_pattern: None,
    });
    let audio = daw_media::AudioData {
        disk: None,
        sample_rate_hz: rate,
        samples: std::sync::Arc::new(vec![[0.4, -0.2]; length as usize]),
        peaks: Default::default(),
        metadata,
    };
    p.audio.insert(asset, audio.clone());
    p.audio.insert(id, audio);
    assert_eq!(p.project.tracks[0].id, track);
    p.project.validate().unwrap();
    p
}

#[test]
fn sampler_one_shot_gate_stereo_root_playback_and_render_paths_agree_at_all_rates() {
    for rate in SAMPLE_RATES {
        for trigger in [SamplerTrigger::OneShot, SamplerTrigger::Gate] {
            let p = sampler_plan(rate, trigger);
            let mut expected = vec![[0.0; 2]; rate as usize / 3];
            Renderer::new(p.clone()).render_offline(&mut expected);
            assert!(expected[rate as usize / 20][0] > 0.1);
            assert_eq!(
                expected[rate as usize / 10][0] > 0.1,
                trigger == SamplerTrigger::OneShot
            );
            assert!(expected[rate as usize / 4..].iter().all(|s| *s == [0.0; 2]));
            for sample in &expected {
                assert!((sample[0] + sample[1] * 2.0).abs() < 1e-6);
            }
            let mut blocks = Renderer::new(p.clone());
            let mut actual = vec![[0.0; 2]; expected.len()];
            for block in actual.chunks_mut(127) {
                blocks.render_offline(block);
            }
            assert_eq!(actual, expected);
            let mut random = [[0.0; 2]; 64];
            p.render(u64::from(rate / 10), &mut random);
            assert_eq!(
                &random,
                &expected[rate as usize / 10..rate as usize / 10 + 64]
            );
            let mut metadata = p.clone();
            metadata.project.tracks[0]
                .instrument
                .as_mut()
                .unwrap()
                .layers[0]
                .sampler
                .as_mut()
                .unwrap()
                .root_note = 127;
            let asset = metadata.project.tracks[0].clips[0].asset_id;
            metadata
                .project
                .assets
                .iter_mut()
                .find(|a| a.id == asset)
                .unwrap()
                .midi_pattern
                .as_mut()
                .unwrap()
                .notes[0]
                .pitch = 127;
            let mut different_pitch = vec![[0.0; 2]; expected.len()];
            Renderer::new(metadata).render_offline(&mut different_pitch);
            assert_eq!(different_pitch, expected);
            let mut live = Renderer::new(p);
            live.play();
            ALLOCATIONS.with(|c| c.set(0));
            TRACK_ALLOCATIONS.with(|c| c.set(true));
            for (frame, expected) in expected.iter().enumerate() {
                let actual = live.next_sample();
                if frame > rate as usize / 200 {
                    assert_eq!(actual, *expected);
                }
            }
            live.pause();
            for _ in 0..rate / 200 + 1 {
                live.next_sample();
            }
            live.play();
            live.seek(1000);
            live.stop();
            TRACK_ALLOCATIONS.with(|c| c.set(false));
            assert_eq!(ALLOCATIONS.with(Cell::get), 0);
        }
    }
}

#[test]
fn sampler_gain_power_presentation_and_voice_positions_survive_compatible_updates_without_allocation()
 {
    let p = sampler_plan(48000, SamplerTrigger::OneShot);
    let track = p.project.tracks[0].id;
    let layer = p.project.tracks[0].instrument.as_ref().unwrap().layers[0].id;
    let target = daw_engine::ModulationTarget::Sampler { track, layer };
    let mut old = Renderer::new(p.clone());
    let mut reference = Renderer::new(p.clone());
    old.play();
    reference.play();
    for _ in 0..2000 {
        assert_eq!(old.next_sample(), reference.next_sample());
    }
    let mut next_plan = p.clone();
    let s = next_plan.project.tracks[0]
        .instrument
        .as_mut()
        .unwrap()
        .layers[0]
        .sampler
        .as_mut()
        .unwrap();
    s.collapsed = true;
    let mut next = Renderer::new(next_plan.clone());
    ALLOCATIONS.with(|c| c.set(0));
    TRACK_ALLOCATIONS.with(|c| c.set(true));
    next.inherit(&mut old);
    for _ in 0..512 {
        assert_eq!(next.next_sample(), reference.next_sample());
    }
    assert!(next.modulation_snapshot(target).unwrap()[0] > 2000.0);
    TRACK_ALLOCATIONS.with(|c| c.set(false));
    assert_eq!(ALLOCATIONS.with(Cell::get), 0);
    next_plan.project.tracks[0]
        .instrument
        .as_mut()
        .unwrap()
        .layers[0]
        .sampler
        .as_mut()
        .unwrap()
        .enabled = false;
    let mut update = daw_engine::EffectUpdate::prepare(&next.plan, next_plan.clone()).unwrap();
    assert!(next.can_apply_effect_update(&update));
    assert_eq!(update.prepared_processors(), 0);
    ALLOCATIONS.with(|c| c.set(0));
    TRACK_ALLOCATIONS.with(|c| c.set(true));
    next.apply_effect_update(&mut update);
    for _ in 0..512 {
        assert!(next.next_sample().iter().all(|v| v.is_finite()));
    }
    assert_eq!(next.next_sample(), [0.0; 2]);
    assert!(next.modulation_snapshot(target).unwrap()[0] > 2500.0);
    TRACK_ALLOCATIONS.with(|c| c.set(false));
    assert_eq!(ALLOCATIONS.with(Cell::get), 0);
}

#[test]
fn adding_an_empty_sampler_layer_preserves_existing_oscillator_audio_and_track_pan() {
    for pan in [-1.0, -0.4, 0.0, 0.7, 1.0] {
        let mut original = plan(Waveform::Sine, 48000);
        original.project.tracks[0].pan = pan;
        let mut added = original.clone();
        added.project.tracks[0]
            .instrument
            .as_mut()
            .unwrap()
            .layers
            .push(InstrumentLayerSettings {
                sampler: Some(Default::default()),
                ..Default::default()
            });
        let mut before = [[0.0; 2]; 1024];
        let mut after = before;
        Renderer::new(original).render_offline(&mut before);
        Renderer::new(added).render_offline(&mut after);
        assert_eq!(before, after);
    }
}

#[test]
fn sampler_trigger_changes_apply_to_new_notes_without_cutting_or_reviving_existing_notes() {
    for trigger in [SamplerTrigger::OneShot, SamplerTrigger::Gate] {
        for elapsed in [2000, 4000] {
            let p = sampler_plan(48000, trigger);
            let mut old = Renderer::new(p.clone());
            let mut reference = Renderer::new(p.clone());
            old.play();
            reference.play();
            for _ in 0..elapsed {
                assert_eq!(old.next_sample(), reference.next_sample());
            }
            let mut changed = p;
            changed.project.tracks[0]
                .instrument
                .as_mut()
                .unwrap()
                .layers[0]
                .sampler
                .as_mut()
                .unwrap()
                .trigger = match trigger {
                SamplerTrigger::OneShot => SamplerTrigger::Gate,
                SamplerTrigger::Gate => SamplerTrigger::OneShot,
            };
            let mut next = Renderer::new(changed);
            ALLOCATIONS.with(|c| c.set(0));
            TRACK_ALLOCATIONS.with(|c| c.set(true));
            next.inherit(&mut old);
            for _ in elapsed..8500 {
                assert_eq!(next.next_sample(), reference.next_sample());
            }
            TRACK_ALLOCATIONS.with(|c| c.set(false));
            assert_eq!(ALLOCATIONS.with(Cell::get), 0);
        }
    }
}

fn sampler_modulated_plan(rate: u32, trigger: SamplerTrigger, provider: usize) -> RenderPlan {
    let mut p = sampler_plan(rate, trigger);
    let asset = p.project.tracks[0].clips[0].asset_id;
    let pattern = p
        .project
        .assets
        .iter_mut()
        .find(|a| a.id == asset)
        .unwrap()
        .midi_pattern
        .as_mut()
        .unwrap();
    pattern.notes.push(MidiNote {
        id: Id::new_v4(),
        start_tick: 60,
        length_ticks: 120,
        pitch: 20,
        velocity: 127,
    });
    let i = p.project.tracks[0].instrument.as_mut().unwrap();
    let source = match provider {
        0..=2 => {
            let mut env = EnvelopeInstance {
                mode: [
                    EnvelopeMode::PerNote,
                    EnvelopeMode::Retrigger,
                    EnvelopeMode::Legato,
                ][provider],
                ..Default::default()
            };
            env.settings.attack.time_ms = 80.0;
            env.settings.release.time_ms = 80.0;
            let owner = if provider == 0 {
                i.layers[0].id
            } else {
                i.main.id
            };
            let source = ModulationSourceId {
                layer: owner,
                unit: env.id,
            };
            if provider == 0 {
                i.layers[0].envelopes.push(env);
            } else {
                i.main.envelopes.push(env);
            }
            source
        }
        3 => {
            let mut lfo = LfoInstance::default();
            lfo.settings.rate_hz = 5.0;
            let source = ModulationSourceId {
                layer: i.main.id,
                unit: lfo.id,
            };
            i.main.lfos.push(lfo);
            source
        }
        _ => {
            i.main.macro_module.add();
            let control = &mut i.main.macro_module.controls[0];
            control.settings.value = 0.75;
            ModulationSourceId {
                layer: i.main.id,
                unit: control.id,
            }
        }
    };
    let s = i.layers[0].sampler.as_mut().unwrap();
    s.gain_db = -6.0;
    let mut route = Modulation::new(ModulationParameter::SamplerGain);
    route.source = Some(source);
    route.amount = 12.0;
    s.modulations.push(route);
    p.project.validate().unwrap();
    p
}

#[test]
fn sampler_prepared_pitch_banks_switch_notes_and_retarget_without_callback_allocation() {
    for rate in SAMPLE_RATES {
        let mut p = sampler_plan(rate, SamplerTrigger::OneShot);
        p.project.stretch_engine = StretchEngine::INTEGRATED;
        let asset = p.project.tracks[0].clips[0].asset_id;
        let pattern = p
            .project
            .assets
            .iter_mut()
            .find(|a| a.id == asset)
            .unwrap()
            .midi_pattern
            .as_mut()
            .unwrap();
        pattern.notes = [20, 32, 44, 45]
            .into_iter()
            .enumerate()
            .map(|(i, pitch)| MidiNote {
                id: Id::new_v4(),
                start_tick: i as u32 * 120,
                length_ticks: 120,
                pitch,
                velocity: 127,
            })
            .collect();
        let s = p.project.samplers().next().unwrap();
        let prepared = daw_media::PreparedSampler::new_cancellable(
            &p.audio[&s.input.as_ref().unwrap().asset_id],
            s,
            u64::from(rate) / 5,
            p.project.stretch_engine,
            &[20, 32, 44, 45],
            None,
            &|| false,
        )
        .unwrap();
        p.sampler_audio.insert(s.id, prepared);
        let mut expected = vec![[0.0; 2]; rate as usize];
        Renderer::new(p.clone()).render_offline(&mut expected);
        for onset in [0, rate / 16, rate / 8] {
            assert!(expected[(onset + rate / 20) as usize][0] > 0.1);
        }
        assert!(expected[rate as usize * 3 / 20][0] > 0.7);
        assert!(
            expected[rate as usize * 3 / 4..]
                .iter()
                .all(|s| *s == [0.0; 2])
        );
        let mut live = Renderer::new(p.clone());
        let mut next = Renderer::new(p);
        live.play();
        TRACK_ALLOCATIONS.with(|c| c.set(true));
        ALLOCATIONS.with(|c| c.set(0));
        for (i, expected) in expected.iter().enumerate() {
            if i == rate as usize / 8 {
                next.inherit(&mut live);
                std::mem::swap(&mut next, &mut live);
            }
            let actual = live.next_sample();
            if i > rate as usize / 200 {
                assert_eq!(&actual, expected);
            }
        }
        live.seek(u64::from(rate / 3));
        live.pause();
        live.play();
        live.stop();
        TRACK_ALLOCATIONS.with(|c| c.set(false));
        assert_eq!(ALLOCATIONS.with(Cell::get), 0);
    }
}
#[test]
fn sampler_gain_modulation_shares_per_note_and_main_sources_with_live_export_and_random_access() {
    for rate in SAMPLE_RATES {
        for trigger in [SamplerTrigger::OneShot, SamplerTrigger::Gate] {
            for provider in 0..5 {
                let p = sampler_modulated_plan(rate, trigger, provider);
                let mut expected = vec![[0.0; 2]; rate as usize / 3];
                Renderer::new(p.clone()).render_offline(&mut expected);
                let mut neutral = p.clone();
                neutral.project.tracks[0]
                    .instrument
                    .as_mut()
                    .unwrap()
                    .layers[0]
                    .sampler
                    .as_mut()
                    .unwrap()
                    .modulations
                    .clear();
                let mut unmodulated = vec![[0.0; 2]; expected.len()];
                Renderer::new(neutral).render_offline(&mut unmodulated);
                assert_ne!(expected, unmodulated, "provider {provider}");
                let mut blocked = Renderer::new(p.clone());
                let mut actual = vec![[0.0; 2]; expected.len()];
                for block in actual.chunks_mut(127) {
                    blocked.render_offline(block);
                }
                assert_eq!(actual, expected);
                let mut random = [[0.0; 2]; 64];
                p.render(u64::from(rate / 10), &mut random);
                assert_eq!(
                    &random,
                    &expected[rate as usize / 10..rate as usize / 10 + 64]
                );
                let track = p.project.tracks[0].id;
                let layer = p.project.tracks[0].instrument.as_ref().unwrap().layers[0].id;
                let target = daw_engine::ModulationTarget::Sampler { track, layer };
                let mut live = Renderer::new(p);
                live.play();
                ALLOCATIONS.with(|c| c.set(0));
                TRACK_ALLOCATIONS.with(|c| c.set(true));
                let mut distinct_gains = false;
                for (frame, sample) in expected.iter().enumerate() {
                    let actual = live.next_sample();
                    assert!((actual[0] + 2.0 * actual[1]).abs() < 1e-6);
                    if frame > rate as usize / 200 {
                        assert_eq!(actual, *sample);
                    }
                    let snapshot = live.modulation_snapshot(target).unwrap();
                    if snapshot[1].is_finite() {
                        assert!(snapshot[1] <= snapshot[2] && snapshot[2] <= 12.001);
                        distinct_gains |= snapshot[2] - snapshot[1] > 0.1;
                    }
                }
                TRACK_ALLOCATIONS.with(|c| c.set(false));
                assert_eq!(ALLOCATIONS.with(Cell::get), 0);
                if provider == 0 {
                    assert!(distinct_gains);
                }
                assert!(expected[rate as usize / 4..].iter().all(|s| *s == [0.0; 2]));
            }
        }
    }
}
#[test]
fn sampler_gain_route_updates_preserve_positions_smoother_and_route_history_without_allocation() {
    let p = sampler_modulated_plan(48000, SamplerTrigger::OneShot, 0);
    let mut old = Renderer::new(p.clone());
    let mut reference = Renderer::new(p.clone());
    old.play();
    reference.play();
    for _ in 0..2000 {
        assert_eq!(old.next_sample(), reference.next_sample());
    }
    let mut presentation = p.clone();
    let s = presentation.project.tracks[0]
        .instrument
        .as_mut()
        .unwrap()
        .layers[0]
        .sampler
        .as_mut()
        .unwrap();
    s.modulation_open = true;
    s.collapsed = true;
    let mut same = Renderer::new(presentation.clone());
    ALLOCATIONS.with(|c| c.set(0));
    TRACK_ALLOCATIONS.with(|c| c.set(true));
    same.inherit(&mut old);
    for _ in 0..256 {
        assert_eq!(same.next_sample(), reference.next_sample());
    }
    TRACK_ALLOCATIONS.with(|c| c.set(false));
    assert_eq!(ALLOCATIONS.with(Cell::get), 0);
    for change in 0..4 {
        let s = presentation.project.tracks[0]
            .instrument
            .as_mut()
            .unwrap()
            .layers[0]
            .sampler
            .as_mut()
            .unwrap();
        match change {
            0 => {
                let mut r = s.modulations[0];
                r.id = Id::new_v4();
                r.amount = -6.0;
                s.modulations.push(r);
            }
            1 => s.modulations.reverse(),
            2 => s.modulations[0].enabled = false,
            _ => s.modulations.clear(),
        }
        let mut next = Renderer::new(presentation.clone());
        let track = presentation.project.tracks[0].id;
        let layer = presentation.project.tracks[0]
            .instrument
            .as_ref()
            .unwrap()
            .layers[0]
            .id;
        let target = daw_engine::ModulationTarget::Sampler { track, layer };
        let position = same.modulation_snapshot(target).unwrap()[0];
        ALLOCATIONS.with(|c| c.set(0));
        TRACK_ALLOCATIONS.with(|c| c.set(true));
        next.inherit(&mut same);
        assert_eq!(next.modulation_snapshot(target).unwrap()[0], position);
        for _ in 0..256 {
            assert!(next.next_sample().iter().all(|v| v.is_finite()));
        }
        TRACK_ALLOCATIONS.with(|c| c.set(false));
        assert_eq!(ALLOCATIONS.with(Cell::get), 0);
        same = next;
    }
}

#[test]
fn layer_effects_process_voice_sum_before_mix_and_isolate_other_layers() {
    let mut a = plan(Waveform::Saw, 48_000);
    let i = a.project.tracks[0].instrument.as_mut().unwrap();
    i.layers[0].amplitude.present = false;
    i.layers[0].gain_db = -9.0;
    let mut drive = EffectInstance::drive();
    let EffectSettings::Drive(s) = &mut drive.unit else {
        unreachable!()
    };
    s.gain = 0.8;
    i.layers[0].effects.push(drive.clone());
    let mut b = a.clone();
    let i = b.project.tracks[0].instrument.as_mut().unwrap();
    i.layers[0].effects.clear();
    i.layers[0].gain_db = 0.0;
    b.project.tracks[0].effects.push(drive);
    b.project.tracks[0].gain_db = -9.0;
    let mut ra = Renderer::new(a.clone());
    let mut rb = Renderer::new(b);
    let mut processed = vec![[0.0; 2]; 6000];
    let mut reference = processed.clone();
    ra.render_offline(&mut processed);
    rb.render_offline(&mut reference);
    assert!(
        processed
            .iter()
            .zip(&reference)
            .all(|(a, b)| (a[0] - b[0]).abs() < 1e-5)
    );
    // Add a dry parallel layer. Its result must equal the independent dry render.
    let mut parallel = a.clone();
    let mut dry = parallel.project.tracks[0]
        .instrument
        .as_ref()
        .unwrap()
        .layers[0]
        .clone();
    dry.id = Id::new_v4();
    dry.effects.clear();
    dry.pan = 1.0;
    parallel.project.tracks[0]
        .instrument
        .as_mut()
        .unwrap()
        .layers
        .push(dry.clone());
    a.project.tracks[0].instrument.as_mut().unwrap().layers = vec![dry];
    let mut rd = Renderer::new(a);
    let mut rp = Renderer::new(parallel);
    rd.render_offline(&mut reference);
    let mut combined = processed.clone();
    rp.render_offline(&mut combined);
    assert!(
        combined
            .iter()
            .zip(processed.iter().zip(reference))
            .all(|(sum, (wet, dry))| (0..2).all(|ch| (sum[ch]
                - wet[ch] / std::f32::consts::FRAC_1_SQRT_2
                - dry[ch])
                .abs()
                < 1e-5))
    );
}

#[test]
fn layer_effects_share_modulation_meters_latency_and_allocation_free_live_updates() {
    let mut p = plan(Waveform::Sine, 48_000);
    let i = p.project.tracks[0].instrument.as_mut().unwrap();
    let l = &mut i.layers[0];
    l.effects = vec![EffectInstance::drive(), EffectInstance::limiter()];
    let id = l.effects[0].id;
    let mut macro_module = MacroModuleSettings {
        present: true,
        ..Default::default()
    };
    macro_module.controls.push(MacroInstance::default());
    macro_module.controls[0].settings.value = 0.5;
    let source = ModulationSourceId {
        layer: i.main.id,
        unit: macro_module.controls[0].id,
    };
    i.main.macro_module = macro_module;
    let mut route = Modulation::new(ModulationParameter::Volume);
    route.source = Some(source);
    route.amount = -6.0;
    let EffectSettings::Drive(s) = &mut i.layers[0].effects[0].unit else {
        unreachable!()
    };
    s.modulations.push(route);
    p.project.validate().unwrap();
    let mut offline = Renderer::new(p.clone());
    assert!(offline.latency_frames() > 0);
    let mut expected = vec![[0.0; 2]; 2000];
    offline.render_offline(&mut expected);
    let target = daw_engine::ModulationTarget::Effect(id);
    assert!((offline.modulation_values(target).unwrap()[0] + 6.0 * 0.5).abs() < 0.01);
    let mut live = Renderer::new(p.clone());
    live.play();
    let meter = std::sync::Arc::new(std::sync::atomic::AtomicU32::new(0));
    let limiter = p.project.tracks[0].instrument.as_ref().unwrap().layers[0].effects[1].id;
    live.set_effect_meter(limiter, meter.clone());
    let mut samples = vec![[0.0; 2]; 2000];
    ALLOCATIONS.with(|v| v.set(0));
    TRACK_ALLOCATIONS.with(|v| v.set(true));
    for sample in &mut samples {
        *sample = live.next_sample();
    }
    TRACK_ALLOCATIONS.with(|v| v.set(false));
    assert_eq!(ALLOCATIONS.with(Cell::get), 0);
    assert!(samples.iter().flatten().all(|v| v.is_finite()));
    let l = &mut p.project.tracks[0].instrument.as_mut().unwrap().layers[0];
    l.gain_db = -3.0;
    let EffectSettings::Drive(s) = &mut l.effects[0].unit else {
        unreachable!()
    };
    s.gain = 0.5;
    let mut next = Renderer::new(p);
    ALLOCATIONS.with(|v| v.set(0));
    TRACK_ALLOCATIONS.with(|v| v.set(true));
    next.inherit(&mut live);
    for sample in &mut samples {
        *sample = next.next_sample();
    }
    TRACK_ALLOCATIONS.with(|v| v.set(false));
    assert_eq!(ALLOCATIONS.with(Cell::get), 0);
    assert!(samples.iter().flatten().all(|v| v.is_finite()));
}

#[test]
fn layer_effects_reuse_every_processor_and_align_parallel_limiter_latency() {
    for effect in [
        EffectInstance::equalizer(),
        EffectInstance::drive(),
        EffectInstance::auto_filter(),
        EffectInstance::compressor(),
        EffectInstance::ott(),
        EffectInstance::limiter(),
        EffectInstance::direction_mixer(),
        EffectInstance::stereo_spread(),
        EffectInstance::bitcrusher(),
        EffectInstance::saturator(),
    ] {
        let mut layer = plan(Waveform::Saw, 48_000);
        layer.project.tracks[0].instrument.as_mut().unwrap().layers[0]
            .effects
            .push(effect.clone());
        let mut track = layer.clone();
        track.project.tracks[0].instrument.as_mut().unwrap().layers[0]
            .effects
            .clear();
        track.project.tracks[0].effects.push(effect);
        let mut a = Renderer::new(layer.clone());
        let mut b = Renderer::new(track);
        let mut output = vec![[0.0; 2]; 4096];
        let mut reference = output.clone();
        a.render_offline(&mut output);
        b.render_offline(&mut reference);
        assert_eq!(a.latency_frames(), b.latency_frames());
        assert!(
            output
                .iter()
                .zip(reference)
                .all(|(a, b)| (0..2).all(|ch| (a[ch] - b[ch]).abs() < 1e-5))
        );
        let mut seek = Renderer::new(layer);
        let mut sought = [[0.0; 2]; 64];
        seek.render_offline_at(2048, &mut sought);
        assert_eq!(sought.as_slice(), &output[2048..2112]);
    }
    let mut delayed = plan(Waveform::Sine, 48_000);
    let i = delayed.project.tracks[0].instrument.as_mut().unwrap();
    let mut dry = i.layers[0].clone();
    dry.id = Id::new_v4();
    dry.oscillators[0].transpose = 7;
    i.layers.push(dry);
    let mut limiter = EffectInstance::limiter();
    let EffectSettings::Limiter(s) = &mut limiter.unit else {
        unreachable!()
    };
    s.enabled = false;
    i.layers[0].effects.push(limiter);
    let mut direct = delayed.clone();
    direct.project.tracks[0].instrument.as_mut().unwrap().layers[0]
        .effects
        .clear();
    let mut a = Renderer::new(delayed.clone());
    let mut b = Renderer::new(direct);
    let mut output = vec![[0.0; 2]; 4096];
    let mut reference = output.clone();
    a.render_offline(&mut output);
    b.render_offline(&mut reference);
    assert!(
        output
            .iter()
            .zip(reference)
            .all(|(a, b)| (0..2).all(|ch| (a[ch] - b[ch]).abs() < 1e-5))
    );
    // Moving the latency between parallel buses requires control-thread pre-roll.
    let i = delayed.project.tracks[0].instrument.as_mut().unwrap();
    let limiter = i.layers[0].effects.remove(0);
    i.layers[1].effects.push(limiter);
    let next = Renderer::new(delayed);
    assert!(!next.can_inherit_without_preroll(&a));
}

#[test]
fn layer_effects_keep_live_audio_and_history_when_layer_rows_reorder() {
    let mut p = plan(Waveform::Saw, 48_000);
    let i = p.project.tracks[0].instrument.as_mut().unwrap();
    i.layers[0].effects.push(EffectInstance::drive());
    let mut second = i.layers[0].clone();
    second.id = Id::new_v4();
    second.effects = vec![EffectInstance::auto_filter()];
    second.oscillators[0].transpose = 12;
    i.layers.push(second);
    let mut live = Renderer::new(p.clone());
    let mut reference = Renderer::new(p.clone());
    live.play();
    reference.play();
    for _ in 0..1000 {
        assert_eq!(live.next_sample(), reference.next_sample());
    }
    p.project.tracks[0]
        .instrument
        .as_mut()
        .unwrap()
        .layers
        .reverse();
    let mut next = Renderer::new(p);
    next.inherit(&mut live);
    for _ in 0..512 {
        assert_eq!(next.next_sample(), reference.next_sample());
    }
}

#[test]
fn moving_layer_effects_retains_filter_history_without_callback_allocations() {
    for (from, to) in [(0, 1), (0, 2), (2, 1), (3, 1), (0, 3), (3, 2), (2, 3)] {
        let mut p = plan(Waveform::Saw, 48_000);
        let track = p.project.tracks[0].id;
        let i = p.project.tracks[0].instrument.as_mut().unwrap();
        i.layers.push(InstrumentLayerSettings::default());
        let mut effect = EffectInstance::auto_filter();
        let EffectSettings::AutoFilter(s) = &mut effect.unit else {
            unreachable!()
        };
        s.frequency_hz = 100.0;
        s.q = 5.0;
        let id = effect.id;
        let targets = [
            EffectChainTarget::Layer {
                track,
                layer: i.layers[0].id,
            },
            EffectChainTarget::Layer {
                track,
                layer: i.layers[1].id,
            },
            EffectChainTarget::Layer {
                track,
                layer: i.main.id,
            },
            EffectChainTarget::Track(track),
        ];
        let source = targets[from];
        let destination = targets[to];
        p.project.edit(source.edit(vec![effect], true)).unwrap();
        let mut live = Renderer::new(p.clone());
        live.play();
        for _ in 0..1000 {
            live.next_sample();
        }
        let transfer = p
            .project
            .transfer_effects(source, destination, &[id], 0, false)
            .unwrap();
        p.project.edit(transfer.edit).unwrap();
        p.project.tracks[0].instrument.as_mut().unwrap().layers[0].oscillator_enabled = false;
        let mut next = Renderer::new(p);
        assert!(next.can_inherit_without_preroll(&live));
        ALLOCATIONS.with(|v| v.set(0));
        TRACK_ALLOCATIONS.with(|v| v.set(true));
        next.inherit(&mut live);
        let mut energy = 0.0;
        for frame in 0..700 {
            let s = next.next_sample();
            if frame > 300 {
                energy += s[0] * s[0];
            }
        }
        TRACK_ALLOCATIONS.with(|v| v.set(false));
        assert_eq!(ALLOCATIONS.with(Cell::get), 0);
        assert!(
            energy > 1e-7,
            "Moved filter history must ring on the silent destination: {energy}"
        );
    }
}

#[test]
fn main_effect_clock_matches_track_clock_after_parallel_latency_and_nonzero_loop_seek() {
    for rate in SAMPLE_RATES {
        for enabled in [false, true] {
            let mut main = plan(Waveform::Saw, rate);
            let instrument = main.project.tracks[0].instrument.as_mut().unwrap();
            let mut second = instrument.layers[0].clone();
            second.id = Id::new_v4();
            second.oscillators[0].id = Id::new_v4();
            second.oscillators[0].transpose = 7;
            instrument.layers.push(second);
            // Unequal parallel delays exercise the alignment before Main.
            let mut saturator = EffectInstance::saturator();
            let EffectSettings::Saturator(s) = &mut saturator.unit else {
                unreachable!()
            };
            s.enabled = enabled;
            instrument.layers[0].effects.push(saturator);
            let mut limiter = EffectInstance::limiter();
            let EffectSettings::Limiter(s) = &mut limiter.unit else {
                unreachable!()
            };
            s.enabled = enabled;
            instrument.layers[1].effects.push(limiter);
            let mut filter = EffectInstance::auto_filter();
            let EffectSettings::AutoFilter(s) = &mut filter.unit else {
                unreachable!()
            };
            s.frequency_hz = 200.0;
            s.q = 3.0;
            s.rate_mode = LfoRateMode::Hz;
            s.rate_hz = 20.0;
            s.strength_octaves = 4.0;
            s.stereo_phase_degrees = 90.0;
            instrument.main.effects.push(filter.clone());
            let mut track = main.clone();
            track.project.tracks[0]
                .instrument
                .as_mut()
                .unwrap()
                .main
                .effects
                .clear();
            track.project.tracks[0].effects.push(filter);

            // With unity bus gains, moving this processor across Main's boundary
            // must preserve both its input audio and its transport clock.
            let mut expected = vec![[0.0; 2]; 4096];
            Renderer::new(track.clone()).render_offline(&mut expected);
            let mut actual = expected.clone();
            Renderer::new(main.clone()).render_offline(&mut actual);
            assert_eq!(actual, expected, "offline rate={rate} enabled={enabled}");
            let mut sought = [[0.0; 2]; 127];
            Renderer::new(main.clone()).render_offline_at(2048, &mut sought);
            assert_eq!(sought.as_slice(), &expected[2048..2175]);
            assert!(expected.iter().any(|s| s[0].abs() > 1e-4));

            for p in [&mut main, &mut track] {
                p.project.transport.r#loop = Loop {
                    enabled: true,
                    start_frame: 1000,
                    end_frame: 1700,
                };
            }
            let mut a = Renderer::new(main);
            let mut b = Renderer::new(track);
            a.play();
            b.play();
            for tick in 0..4096 {
                if tick == 2000 {
                    // Explicit seek inside the first latency window of the loop.
                    a.seek(1001);
                    b.seek(1001);
                }
                assert_eq!(
                    a.next_sample(),
                    b.next_sample(),
                    "live rate={rate} enabled={enabled} tick={tick}"
                );
                assert_eq!(a.playhead, b.playhead);
            }
        }
    }
}

#[test]
fn main_effects_process_the_layer_sum_before_main_mix_and_share_latency_and_seek() {
    for effect in [EffectInstance::drive(), EffectInstance::limiter()] {
        let mut main = plan(Waveform::Saw, 48_000);
        let i = main.project.tracks[0].instrument.as_mut().unwrap();
        let mut second = i.layers[0].clone();
        second.id = Id::new_v4();
        second.oscillators[0].transpose = 7;
        i.layers.push(second);
        i.main.gain_db = -9.0;
        i.main.effects.push(effect.clone());
        let mut track = main.clone();
        let i = track.project.tracks[0].instrument.as_mut().unwrap();
        i.main.effects.clear();
        i.main.gain_db = 0.0;
        track.project.tracks[0].effects.push(effect);
        track.project.tracks[0].gain_db = -9.0;
        let mut a = Renderer::new(main.clone());
        let mut b = Renderer::new(track);
        let mut output = vec![[0.0; 2]; 4096];
        let mut reference = output.clone();
        a.render_offline(&mut output);
        b.render_offline(&mut reference);
        assert_eq!(a.latency_frames(), b.latency_frames());
        assert!(
            output
                .iter()
                .zip(reference)
                .all(|(a, b)| (0..2).all(|ch| (a[ch] - b[ch]).abs() < 1e-5))
        );
        let mut seek = Renderer::new(main);
        let mut sought = [[0.0; 2]; 64];
        seek.render_offline_at(2048, &mut sought);
        assert_eq!(sought.as_slice(), &output[2048..2112]);
    }
}

#[test]
fn envelope_destinations_share_graph_rendering_history_and_live_route_updates() {
    use daw_unit_core::{LfoInstance, ModulationSourceSettings};
    for mode in EnvelopeMode::ALL {
        let mut p = plan(Waveform::Sine, 48000);
        let track = p.project.tracks[0].id;
        let i = p.project.tracks[0].instrument.as_mut().unwrap();
        i.main.macro_module.add();
        i.main.macro_module.controls[0].settings.value = 0.6;
        let macro_id = ModulationSourceId {
            layer: i.main.id,
            unit: i.main.macro_module.controls[0].id,
        };
        let mut shared = EnvelopeInstance {
            mode: EnvelopeMode::Retrigger,
            ..Default::default()
        };
        shared.settings.attack.time_ms = 1.0;
        shared.settings.decay.time_ms = 0.0;
        shared.settings.sustain = 0.0;
        let mut r = Modulation::new(ModulationParameter::EnvelopeSustain);
        r.source = Some(macro_id);
        r.amount = 0.8;
        shared.modulations.push(r);
        let shared_id = ModulationSourceId {
            layer: i.main.id,
            unit: shared.id,
        };
        i.main.envelopes.push(shared);
        let mut lfo = LfoInstance::default();
        lfo.settings.depth = 0.0;
        let mut r = Modulation::new(ModulationParameter::LfoDepth);
        r.source = Some(shared_id);
        r.amount = 1.0;
        lfo.modulations.push(r);
        let lfo_id = ModulationSourceId {
            layer: i.main.id,
            unit: lfo.id,
        };
        i.main.lfos.push(lfo);
        let layer = &mut i.layers[0];
        let owner = layer.id;
        let e = &mut layer.envelopes[0];
        e.present = true;
        e.mode = mode;
        e.settings = EnvelopeSettings::default();
        e.settings.attack.time_ms = 100.0;
        e.modulation_open = true;
        let mut r = Modulation::new(ModulationParameter::EnvelopeAttack);
        r.source = Some(lfo_id);
        r.amount = 1.0;
        e.modulations.push(r);
        let mut r = Modulation::new(ModulationParameter::EnvelopeAttackCurve);
        r.source = Some(macro_id);
        r.amount = 0.25;
        e.modulations.push(r);
        let id = e.id;
        assert!(
            e.modulation_scope()
                .accepts(daw_unit_core::ModulationScope::Shared)
        );
        p.project.validate().unwrap();
        let mut a = Renderer::new(p.clone());
        let mut b = Renderer::new(p.clone());
        let mut output = vec![[0.0; 2]; 8000];
        let mut blocks = output.clone();
        a.render_offline(&mut output);
        for block in blocks.chunks_mut(37) {
            b.render_offline(block);
        }
        assert_eq!(output, blocks);
        let key = daw_engine::ModulationTarget::Envelope {
            track,
            layer: owner,
            unit: id,
        };
        let reading = a.modulation_snapshot(key).unwrap();
        assert!(reading[0] > 100.0 && reading[1] <= 200.0);
        assert!(reading[8] > 0.5 && reading[9] <= 0.75);
        let position = &reading[daw_engine::ENVELOPE_PLOT_POSITION];
        assert!(position[0] > 0.0 && position[0] < 3.0);
        assert!(position[1] > 0.0 && position[1] <= 1.0);
        let idle = Renderer::new(p.clone());
        assert!(idle.modulation_snapshot(key).is_none_or(|snapshot| {
            snapshot[daw_engine::ENVELOPE_PLOT_POSITION]
                .iter()
                .all(|value| value.is_nan())
        }));
        let mut sought = Renderer::new(p.clone());
        let state = daw_engine::TransportState {
            frame: 6000,
            playing: false,
            paused: false,
            playback_start: None,
        };
        assert!(sought.prepare_transport_cancellable(state, || false));
        let mut restored = [[0.0; 2]; 128];
        sought.render_offline(&mut restored);
        assert_eq!(restored.as_slice(), &output[6000..6128]);
        let mut calls = 0;
        assert!(!sought.prepare_transport_cancellable(state, || {
            calls += 1;
            calls > 2
        }));
        assert_eq!(calls, 3);
        let mut live = Renderer::new(p.clone());
        live.play();
        for _ in 0..3000 {
            live.next_sample();
        }
        p.project.tracks[0].instrument.as_mut().unwrap().layers[0].envelopes[0].modulations[0]
            .amount = -1.0;
        let mut next = Renderer::new(p);
        ALLOCATIONS.with(|v| v.set(0));
        TRACK_ALLOCATIONS.with(|v| v.set(true));
        next.inherit(&mut live);
        for _ in 0..1024 {
            let s = next.next_sample();
            assert!(s.iter().all(|v| v.is_finite()));
        }
        TRACK_ALLOCATIONS.with(|v| v.set(false));
        assert_eq!(ALLOCATIONS.with(Cell::get), 0);
    }
}

#[test]
fn granulizer_shared_modulation_seek_and_compatible_updates_remain_allocation_free() {
    for provider in 0..5 {
        let mut p = sampler_modulated_plan(48000, SamplerTrigger::OneShot, provider);
        let instrument = p.project.tracks[0].instrument.as_mut().unwrap();
        let layer = instrument.layers[0].id;
        let settings = instrument.layers[0].sampler.as_mut().unwrap();
        settings.version = 2;
        settings.granulizer = Some(GranulizerSettings {
            speed: -0.5,
            position_jitter: 0.2,
            pan: 0.5,
            ..Default::default()
        });
        let source = settings.modulations[0].source;
        for parameter in ModulationParameter::GRANULIZER.into_iter().skip(1) {
            let mut route = Modulation::new(parameter);
            route.source = source;
            route.amount = parameter.limit() * 0.1;
            settings.modulations.push(route);
        }
        p.project.validate().unwrap();
        let target = daw_engine::ModulationTarget::Sampler {
            track: p.project.tracks[0].id,
            layer,
        };
        let mut reference = Renderer::new(p.clone());
        let mut old = Renderer::new(p.clone());
        reference.play();
        old.play();
        let mut history = vec![[0.0; 2]; 4000];
        ALLOCATIONS.with(|c| c.set(0));
        TRACK_ALLOCATIONS.with(|c| c.set(true));
        for expected in &mut history {
            *expected = reference.next_sample();
            assert_eq!(old.next_sample(), *expected);
        }
        let snapshot = old.modulation_snapshot(target).unwrap();
        TRACK_ALLOCATIONS.with(|c| c.set(false));
        assert_eq!(ALLOCATIONS.with(Cell::get), 0);
        assert!(snapshot[3..11].iter().all(|v| v.is_finite()));
        assert!(snapshot[11..27].iter().any(|v| v.is_finite()));
        let mut next_plan = p.clone();
        let settings = next_plan.project.tracks[0]
            .instrument
            .as_mut()
            .unwrap()
            .layers[0]
            .sampler
            .as_mut()
            .unwrap();
        settings.collapsed = true;
        settings.modulation_open = true;
        let mut next = Renderer::new(next_plan.clone());
        ALLOCATIONS.with(|c| c.set(0));
        TRACK_ALLOCATIONS.with(|c| c.set(true));
        next.inherit(&mut old);
        for _ in 0..256 {
            assert_eq!(next.next_sample(), reference.next_sample());
        }
        TRACK_ALLOCATIONS.with(|c| c.set(false));
        assert_eq!(ALLOCATIONS.with(Cell::get), 0);
        let settings = next_plan.project.tracks[0]
            .instrument
            .as_mut()
            .unwrap()
            .layers[0]
            .sampler
            .as_mut()
            .unwrap();
        settings.granulizer.as_mut().unwrap().size_ms = 20.0;
        settings.granulizer.as_mut().unwrap().speed = 0.0;
        settings.modulations.reverse();
        let mut edited = Renderer::new(next_plan);
        ALLOCATIONS.with(|c| c.set(0));
        TRACK_ALLOCATIONS.with(|c| c.set(true));
        edited.inherit(&mut next);
        for _ in 0..512 {
            assert!(edited.next_sample().iter().all(|v| v.is_finite()));
        }
        TRACK_ALLOCATIONS.with(|c| c.set(false));
        assert_eq!(ALLOCATIONS.with(Cell::get), 0);
        let mut sought = Renderer::new(p);
        sought.prepare_transport(daw_engine::TransportState {
            frame: 3000,
            playing: true,
            paused: false,
            playback_start: None,
        });
        for (i, expected) in history[3000..4000].iter().enumerate() {
            let actual = sought.next_sample();
            if i >= 240 {
                assert_eq!(actual, *expected);
            }
        }
    }
}

#[test]
fn granulizer_live_offline_and_gate_one_shot_paths_agree_at_every_processing_rate() {
    for rate in SAMPLE_RATES {
        for trigger in [SamplerTrigger::Gate, SamplerTrigger::OneShot] {
            let mut p = sampler_plan(rate, trigger);
            let s = p.project.tracks[0].instrument.as_mut().unwrap().layers[0]
                .sampler
                .as_mut()
                .unwrap();
            s.version = 2;
            s.granulizer = Some(GranulizerSettings {
                speed: 0.0,
                ..Default::default()
            });
            p.project.validate().unwrap();
            let mut expected = vec![[0.0; 2]; rate as usize];
            Renderer::new(p.clone()).render_offline(&mut expected);
            assert!(expected.iter().any(|s| s[0] > 0.1));
            assert!(expected[rate as usize / 2..].iter().all(|s| *s == [0.0; 2]));
            assert!(expected.iter().all(|s| s[0] == -2.0 * s[1]));
            let mut live = Renderer::new(p);
            live.play();
            ALLOCATIONS.with(|c| c.set(0));
            TRACK_ALLOCATIONS.with(|c| c.set(true));
            for (i, expected) in expected.into_iter().enumerate() {
                let actual = live.next_sample();
                if i >= rate as usize / 200 {
                    assert_eq!(actual, expected);
                }
            }
            TRACK_ALLOCATIONS.with(|c| c.set(false));
            assert_eq!(ALLOCATIONS.with(Cell::get), 0);
        }
    }
}

#[test]
fn oscillator_unit_level_scales_all_sources_and_retargets_without_phase_resets_or_allocation() {
    for rate in SAMPLE_RATES {
        let mut original = plan(Waveform::Sine, rate);
        original.project.tracks[0]
            .instrument
            .as_mut()
            .unwrap()
            .layers[0]
            .oscillators
            .push(OscillatorSettings {
                transpose: 7,
                ..Default::default()
            });
        let mut reference = Renderer::new(original.clone());
        let mut current = Renderer::new(original.clone());
        reference.play();
        current.play();
        for _ in 0..rate / 20 {
            assert_eq!(current.next_sample(), reference.next_sample());
        }
        for db in [-12.0, SILENT_GAIN_DB, 0.0] {
            let mut changed = original.clone();
            changed.project.tracks[0]
                .instrument
                .as_mut()
                .unwrap()
                .layers[0]
                .oscillator_level_db = db;
            let mut next = Renderer::new(changed.clone());
            assert!(next.can_inherit_without_preroll(&current));
            let gain = if db == SILENT_GAIN_DB {
                0.0
            } else {
                linear_gain(db)
            };
            ALLOCATIONS.with(|n| n.set(0));
            TRACK_ALLOCATIONS.with(|v| v.set(true));
            next.inherit(&mut current);
            for n in 0..(rate / 200 + 512) {
                let actual = next.next_sample();
                let expected = reference.next_sample();
                if n >= rate / 200 {
                    for ch in 0..2 {
                        assert!(
                            (actual[ch] - expected[ch] * gain).abs() < 0.000002,
                            "{rate}, {db}, {n}: {actual:?} vs {expected:?}"
                        );
                    }
                    if gain == 0.0 {
                        assert_eq!(actual, [0.0; 2]);
                    }
                }
            }
            TRACK_ALLOCATIONS.with(|v| v.set(false));
            assert_eq!(ALLOCATIONS.with(Cell::get), 0);
            current = next;
            let mut offline = vec![[0.0; 2]; 2048];
            Renderer::new(changed).render_offline(&mut offline);
            let mut unscaled = vec![[0.0; 2]; 2048];
            Renderer::new(original.clone()).render_offline(&mut unscaled);
            for (a, b) in offline.iter().zip(unscaled) {
                for ch in 0..2 {
                    assert!((a[ch] - b[ch] * gain).abs() < 0.000002);
                }
            }
        }
    }
}

#[test]
fn oscillator_level_modulation_scales_the_sum_with_live_export_seek_and_allocation_parity() {
    use daw_engine::ModulationTarget;
    for rate in SAMPLE_RATES {
        for shared in [false, true] {
            let mut modulated = plan(Waveform::Sine, rate);
            let track = modulated.project.tracks[0].id;
            let instrument = modulated.project.tracks[0].instrument.as_mut().unwrap();
            let layer = &mut instrument.layers[0];
            layer.oscillators.push(OscillatorSettings {
                transpose: 7,
                ..Default::default()
            });
            layer.oscillator_level_db = -9.0;
            let source = if shared {
                instrument.main.macro_module.add();
                instrument.main.macro_module.controls[0].settings.value = 1.0;
                ModulationSourceId {
                    layer: instrument.main.id,
                    unit: instrument.main.macro_module.controls[0].id,
                }
            } else {
                let envelope = &mut layer.envelopes[0];
                envelope.settings.attack.time_ms = 0.0;
                envelope.settings.decay.time_ms = 0.0;
                envelope.settings.sustain = 1.0;
                ModulationSourceId {
                    layer: layer.id,
                    unit: envelope.id,
                }
            };
            let layer = &mut instrument.layers[0];
            let target = ModulationTarget::OscillatorLevel {
                track,
                layer: layer.id,
            };
            let mut route = Modulation::new(ModulationParameter::Level);
            route.source = Some(source);
            route.amount = 6.0;
            layer.oscillator_modulations.push(route);
            modulated.project.validate().unwrap();
            let mut reference_plan = modulated.clone();
            let layer = &mut reference_plan.project.tracks[0]
                .instrument
                .as_mut()
                .unwrap()
                .layers[0];
            layer.oscillator_modulations.clear();
            layer.oscillator_level_db = -3.0;
            let mut renderer = Renderer::new(modulated.clone());
            let mut reference = Renderer::new(reference_plan);
            renderer.play();
            reference.play();
            ALLOCATIONS.with(|n| n.set(0));
            TRACK_ALLOCATIONS.with(|v| v.set(true));
            for frame in 0..rate / 10 {
                let actual = renderer.next_sample();
                let expected = reference.next_sample();
                if frame > rate / 20 {
                    assert!((actual[0] - expected[0]).abs() < 0.000002);
                }
            }
            let values = renderer.modulation_values(target).unwrap();
            assert!((values[0] + 3.0).abs() < 0.001 && (values[1] + 3.0).abs() < 0.001);
            TRACK_ALLOCATIONS.with(|v| v.set(false));
            assert_eq!(ALLOCATIONS.with(Cell::get), 0);
            let mut offline = vec![[0.0; 2]; (rate / 10) as usize];
            Renderer::new(modulated.clone()).render_offline(&mut offline);
            let mut playback = Renderer::new(modulated.clone());
            playback.play();
            for (frame, sample) in offline.iter().enumerate() {
                let actual = playback.next_sample();
                // Live transport applies a 5 ms start/seek transition; export does not.
                if frame > (rate / 200) as usize {
                    assert!((sample[0] - actual[0]).abs() < 0.000002);
                }
            }
            playback.seek(u64::from(rate / 20));
            reference.seek(u64::from(rate / 20));
            // Live seeks reconstruct notes with fresh oscillator phase. Compare the same seek
            // against the equivalent base Level, then test export random access separately.
            for frame in 0..rate / 20 {
                let actual = playback.next_sample();
                let expected = reference.next_sample();
                if frame > rate / 50 {
                    assert!((expected[0] - actual[0]).abs() < 0.000002);
                }
            }
            let mut random = [[0.0; 2]; 64];
            modulated.render(u64::from(rate / 20), &mut random);
            assert_eq!(
                &random[..],
                &offline[(rate / 20) as usize..(rate / 20) as usize + 64]
            );
            // Disable the route through compatible publication: retain phase and offset history.
            modulated.project.tracks[0]
                .instrument
                .as_mut()
                .unwrap()
                .layers[0]
                .oscillator_modulations[0]
                .enabled = false;
            let mut next = Renderer::new(modulated);
            assert!(next.can_inherit_without_preroll(&renderer));
            ALLOCATIONS.with(|n| n.set(0));
            TRACK_ALLOCATIONS.with(|v| v.set(true));
            next.inherit(&mut renderer);
            for _ in 0..rate / 20 {
                next.next_sample();
            }
            let values = next.modulation_values(target).unwrap();
            TRACK_ALLOCATIONS.with(|v| v.set(false));
            assert_eq!(ALLOCATIONS.with(Cell::get), 0);
            assert!((values[0] + 9.0).abs() < 0.001 && (values[1] + 9.0).abs() < 0.001);
        }
    }
}

#[test]
fn oscillator_output_pitch_transposes_all_sources_and_retains_live_phase_without_allocation() {
    for rate in SAMPLE_RATES {
        for pitch in [-12.0, 0.0, 12.0] {
            let mut common = plan(Waveform::Sine, rate);
            let layer = &mut common.project.tracks[0].instrument.as_mut().unwrap().layers[0];
            layer.oscillators.push(OscillatorSettings {
                transpose: 7,
                ..Default::default()
            });
            layer.oscillator_pitch_semitones = pitch;
            let mut separate = common.clone();
            let layer = &mut separate.project.tracks[0]
                .instrument
                .as_mut()
                .unwrap()
                .layers[0];
            layer.oscillator_pitch_semitones = 0.0;
            for source in &mut layer.oscillators {
                source.transpose += pitch as i8;
            }
            let mut actual = vec![[0.0; 2]; (rate / 20) as usize];
            let mut expected = actual.clone();
            Renderer::new(common.clone()).render_offline(&mut actual);
            Renderer::new(separate).render_offline(&mut expected);
            for (a, b) in actual.iter().zip(expected) {
                assert!((a[0] - b[0]).abs() < 0.00002, "{rate} {pitch}: {a:?} {b:?}");
            }
            let mut current = Renderer::new(common.clone());
            let mut unchanged = Renderer::new(common.clone());
            current.play();
            unchanged.play();
            for _ in 0..rate / 20 {
                assert_eq!(current.next_sample(), unchanged.next_sample());
            }
            common.project.tracks[0].instrument.as_mut().unwrap().layers[0]
                .oscillator_pitch_semitones = 7.0;
            let mut next = Renderer::new(common);
            assert!(next.can_inherit_without_preroll(&current));
            ALLOCATIONS.with(|n| n.set(0));
            TRACK_ALLOCATIONS.with(|v| v.set(true));
            next.inherit(&mut current);
            let a = next.next_sample();
            let b = unchanged.next_sample();
            // The first retarget step must retain the old oscillator phase.
            assert!((a[0] - b[0]).abs() < 0.002);
            for _ in 0..rate / 20 {
                next.next_sample();
            }
            TRACK_ALLOCATIONS.with(|v| v.set(false));
            assert_eq!(ALLOCATIONS.with(Cell::get), 0);
        }
    }
}

#[test]
fn oscillator_output_pitch_modulation_has_live_export_seek_and_telemetry_parity() {
    use daw_engine::ModulationTarget;
    for rate in SAMPLE_RATES {
        for shared in [false, true] {
            let mut plan = plan(Waveform::Sine, rate);
            let track = plan.project.tracks[0].id;
            let instrument = plan.project.tracks[0].instrument.as_mut().unwrap();
            let layer = &mut instrument.layers[0];
            layer.oscillator_pitch_semitones = -12.0;
            layer.oscillators.push(OscillatorSettings {
                transpose: 7,
                ..Default::default()
            });
            let source = if shared {
                instrument.main.macro_module.add();
                instrument.main.macro_module.controls[0].settings.value = 1.0;
                ModulationSourceId {
                    layer: instrument.main.id,
                    unit: instrument.main.macro_module.controls[0].id,
                }
            } else {
                let envelope = &mut layer.envelopes[0];
                envelope.settings.attack.time_ms = 0.0;
                envelope.settings.decay.time_ms = 0.0;
                envelope.settings.sustain = 1.0;
                ModulationSourceId {
                    layer: layer.id,
                    unit: envelope.id,
                }
            };
            let layer = &mut instrument.layers[0];
            let target = ModulationTarget::OscillatorLevel {
                track,
                layer: layer.id,
            };
            let mut route = Modulation::new(ModulationParameter::Pitch);
            route.source = Some(source);
            route.amount = 24.0;
            layer.oscillator_modulations.push(route);
            let mut source_route = Modulation::new(ModulationParameter::Pitch);
            source_route.target = Some(layer.oscillators[0].id);
            source_route.source = Some(source);
            source_route.amount = 3.0;
            layer.oscillator_modulations.push(source_route);
            plan.project.validate().unwrap();
            let mut offline = vec![[0.0; 2]; (rate / 10) as usize];
            Renderer::new(plan.clone()).render_offline(&mut offline);
            let mut playback = Renderer::new(plan.clone());
            playback.play();
            ALLOCATIONS.with(|n| n.set(0));
            TRACK_ALLOCATIONS.with(|v| v.set(true));
            for (frame, sample) in offline.iter().enumerate() {
                let actual = playback.next_sample();
                if frame > (rate / 200) as usize {
                    assert!((actual[0] - sample[0]).abs() < 0.000002);
                }
            }
            let values = playback.modulation_values(target).unwrap();
            TRACK_ALLOCATIONS.with(|v| v.set(false));
            assert_eq!(ALLOCATIONS.with(Cell::get), 0);
            assert!((values[2] - 12.0).abs() < 0.001 && (values[3] - 12.0).abs() < 0.001);
            let mut random = [[0.0; 2]; 64];
            plan.render(u64::from(rate / 20), &mut random);
            assert_eq!(
                &random[..],
                &offline[(rate / 20) as usize..(rate / 20) as usize + 64]
            );
            let mut second = Renderer::new(plan.clone());
            second.play();
            playback.seek(u64::from(rate / 20));
            second.seek(u64::from(rate / 20));
            for frame in 0..rate / 20 {
                let actual = playback.next_sample();
                let expected = second.next_sample();
                // Seek ramps start from each transport's previous output.
                if frame > rate / 50 {
                    assert_eq!(actual, expected);
                }
            }
            plan.project.tracks[0].instrument.as_mut().unwrap().layers[0].oscillator_modulations
                [0]
            .enabled = false;
            let mut next = Renderer::new(plan);
            assert!(next.can_inherit_without_preroll(&playback));
            next.inherit(&mut playback);
            for _ in 0..rate / 20 {
                next.next_sample();
            }
            let values = next.modulation_values(target).unwrap();
            assert!((values[2] + 12.0).abs() < 0.001 && (values[3] + 12.0).abs() < 0.001);
        }
    }
}

#[test]
fn auto_filter_lfo_targets_share_live_export_seek_and_allocation_free_retargeting() {
    for rate in SAMPLE_RATES {
        let mut plan = plan(Waveform::Saw, rate);
        let instrument = plan.project.tracks[0].instrument.as_mut().unwrap();
        instrument.main.macro_module.add();
        instrument.main.macro_module.controls[0].settings.value = 1.0;
        let source = ModulationSourceId {
            layer: instrument.main.id,
            unit: instrument.main.macro_module.controls[0].id,
        };
        let mut effect = EffectInstance::auto_filter();
        let target = daw_engine::ModulationTarget::Effect(effect.id);
        let EffectSettings::AutoFilter(settings) = &mut effect.unit else {
            panic!()
        };
        settings.modulations = [
            (ModulationParameter::AutoFilterStrength, 2.0),
            (ModulationParameter::AutoFilterSyncPhase, 90.0),
            (ModulationParameter::AutoFilterStereoPhase, -90.0),
        ]
        .into_iter()
        .map(|(parameter, amount)| {
            let mut route = Modulation::new(parameter);
            route.source = Some(source);
            route.amount = amount;
            route
        })
        .collect();
        plan.project.tracks[0].effects.push(effect);
        plan.project.validate().unwrap();
        let reopened: daw_core::Project =
            serde_json::from_value(serde_json::to_value(&plan.project).unwrap()).unwrap();
        assert_eq!(reopened, plan.project);
        let mut offline = vec![[0.0; 2]; (rate / 10) as usize];
        Renderer::new(plan.clone()).render_offline(&mut offline);
        let mut live = Renderer::new(plan.clone());
        live.play();
        ALLOCATIONS.with(|n| n.set(0));
        TRACK_ALLOCATIONS.with(|v| v.set(true));
        for (frame, sample) in offline.iter().enumerate() {
            let actual = live.next_sample();
            if frame > (rate / 200) as usize {
                assert!((0..2).all(|ch| (actual[ch] - sample[ch]).abs() < 0.000002));
            }
        }
        let values = live.modulation_snapshot(target).unwrap();
        TRACK_ALLOCATIONS.with(|v| v.set(false));
        assert_eq!(ALLOCATIONS.with(Cell::get), 0);
        assert!(
            (values[5] - 3.0).abs() < 0.001
                && (values[6] - 90.0).abs() < 0.001
                && (values[7] + 90.0).abs() < 0.001
        );
        let mut random = [[0.0; 2]; 64];
        plan.render(u64::from(rate / 20), &mut random);
        assert_eq!(
            &random[..],
            &offline[(rate / 20) as usize..(rate / 20) as usize + 64]
        );
        let mut second = Renderer::new(plan.clone());
        second.play();
        live.seek(u64::from(rate / 20));
        second.seek(u64::from(rate / 20));
        for frame in 0..rate / 20 {
            let actual = live.next_sample();
            let expected = second.next_sample();
            if frame > rate / 50 {
                assert_eq!(actual, expected);
            }
        }
        let EffectSettings::AutoFilter(settings) = &mut plan.project.tracks[0].effects[0].unit
        else {
            panic!()
        };
        for route in &mut settings.modulations {
            route.enabled = false;
        }
        let mut next = Renderer::new(plan);
        assert!(next.can_inherit_without_preroll(&live));
        ALLOCATIONS.with(|n| n.set(0));
        TRACK_ALLOCATIONS.with(|v| v.set(true));
        next.inherit(&mut live);
        for _ in 0..rate / 20 {
            next.next_sample();
        }
        let values = next.modulation_snapshot(target).unwrap();
        TRACK_ALLOCATIONS.with(|v| v.set(false));
        assert_eq!(ALLOCATIONS.with(Cell::get), 0);
        assert!(
            (values[5] - 1.0).abs() < 0.001 && values[6].abs() < 0.001 && values[7].abs() < 0.001
        );
    }
}

#[test]
fn mixed_inline_presentation_order_keeps_audio_and_live_phase_unchanged() {
    use daw_core::InstrumentComponent as C;
    for rate in SAMPLE_RATES {
        let mut original = plan(Waveform::Saw, rate);
        let l = &mut original.project.tracks[0]
            .instrument
            .as_mut()
            .unwrap()
            .layers[0];
        l.macro_module.add();
        l.effects = vec![EffectInstance::auto_filter(), EffectInstance::drive()];
        let a = l.effects[0].id;
        let b = l.effects[1].id;
        let mut reordered = original.clone();
        reordered.project.tracks[0]
            .instrument
            .as_mut()
            .unwrap()
            .layers[0]
            .component_order = vec![C::Oscillators, C::Effect(a), C::Macros, C::Effect(b)];
        reordered.project.validate().unwrap();
        let mut expected = vec![[0.0; 2]; 1024];
        let mut actual = expected.clone();
        Renderer::new(original.clone()).render_offline(&mut expected);
        Renderer::new(reordered.clone()).render_offline(&mut actual);
        assert_eq!(actual, expected);
        let mut current = Renderer::new(original.clone());
        let mut reference = Renderer::new(original);
        current.play();
        reference.play();
        for _ in 0..1024 {
            assert_eq!(current.next_sample(), reference.next_sample());
        }
        let mut next = Renderer::new(reordered);
        assert!(next.can_inherit_without_preroll(&current));
        ALLOCATIONS.with(|n| n.set(0));
        TRACK_ALLOCATIONS.with(|v| v.set(true));
        next.inherit(&mut current);
        for _ in 0..1024 {
            assert_eq!(next.next_sample(), reference.next_sample());
        }
        TRACK_ALLOCATIONS.with(|v| v.set(false));
        assert_eq!(ALLOCATIONS.with(Cell::get), 0);
    }
}

#[test]
fn multiband_shared_modulation_reaches_track_layer_and_main_bands() {
    for owner in ["track", "layer", "main"] {
        let mut plan = plan(Waveform::Saw, 48_000);
        let instrument = plan.project.tracks[0].instrument.as_mut().unwrap();
        let layer = &mut instrument.layers[0];
        layer.envelopes[1].present = true;
        layer.envelopes[1].mode = EnvelopeMode::Retrigger;
        layer.envelopes[1].settings.attack.time_ms = 5.0;
        let source = ModulationSourceId {
            layer: layer.id,
            unit: layer.envelopes[1].id,
        };
        let mut effect = EffectInstance::multiband_equalizer();
        let effect_id = effect.id;
        let EffectSettings::MultibandEq(s) = &mut effect.unit else {
            unreachable!()
        };
        s.bands[0].frequency_hz = 440.0;
        s.bands[0].gain_db = 3.0;
        s.bands.push(Default::default());
        let band = s.bands[0].id;
        let neutral = s.bands[1].id;
        s.modulations.push(Modulation {
            target: Some(band),
            source: Some(source),
            amount: 12.0,
            ..Modulation::new(ModulationParameter::EqBandGain)
        });
        s.modulations.push(Modulation {
            source: Some(source),
            amount: -6.0,
            ..Modulation::new(ModulationParameter::Level)
        });
        match owner {
            "track" => plan.project.tracks[0].effects.push(effect),
            "layer" => layer.effects.push(effect),
            _ => instrument.main.effects.push(effect),
        };
        plan.project.validate().unwrap();
        let mut expected = vec![[0.0; 2]; 2000];
        Renderer::new(plan.clone()).render_offline(&mut expected);
        let mut live = Renderer::new(plan.clone());
        live.play();
        ALLOCATIONS.with(|c| c.set(0));
        TRACK_ALLOCATIONS.with(|e| e.set(true));
        for (i, want) in expected.iter().enumerate() {
            let actual = live.next_sample();
            if i > 240 {
                for ch in 0..2 {
                    assert!((actual[ch] - want[ch]).abs() < 1e-6);
                }
            }
        }
        let a = live
            .modulation_snapshot(daw_engine::ModulationTarget::EffectBand {
                effect: effect_id,
                band,
            })
            .unwrap();
        let b = live
            .modulation_snapshot(daw_engine::ModulationTarget::EffectBand {
                effect: effect_id,
                band: neutral,
            })
            .unwrap();
        let output = live
            .modulation_snapshot(daw_engine::ModulationTarget::Effect(effect_id))
            .unwrap();
        TRACK_ALLOCATIONS.with(|e| e.set(false));
        assert_eq!(ALLOCATIONS.with(Cell::get), 0);
        assert!(a[0] > 3.1, "{owner}: {a:?}");
        assert_eq!(b[0], 0.0);
        assert!(output[0] < -0.1);
        let mut range = [[0.0; 2]; 64];
        plan.render(1000, &mut range);
        assert_eq!(range.as_slice(), &expected[1000..1064]);
    }
}

#[test]
fn live_note_pitch_preview_commit_and_undo_do_not_allocate_on_the_callback() {
    let original = plan(Waveform::Sine, 48_000);
    let track = original.project.tracks[0].id;
    let clip = original.project.tracks[0].clips[0].id;
    let note = Id::from_u128(1);
    let inputs = daw_engine::LiveMidiPitches::prepare(&original.project, &Default::default());
    let mut renderer = Renderer::new(original.clone());
    renderer.bind_live_midi_pitches(&inputs);
    renderer.play();
    for _ in 0..1000 {
        renderer.next_sample();
    }
    let mut changed = original.clone();
    let asset = changed.project.tracks[0].clips[0].asset_id;
    changed
        .project
        .assets
        .iter_mut()
        .find(|a| a.id == asset)
        .unwrap()
        .midi_pattern
        .as_mut()
        .unwrap()
        .notes
        .iter_mut()
        .find(|n| n.id == note)
        .unwrap()
        .pitch = 81;
    let committed = daw_engine::LiveMidiPitches::prepare(&changed.project, &inputs);
    let mut next = Renderer::new(changed);
    next.bind_live_midi_pitches(&committed);
    let mut undo = Renderer::new(original);
    undo.bind_live_midi_pitches(&inputs);
    ALLOCATIONS.with(|c| c.set(0));
    TRACK_ALLOCATIONS.with(|e| e.set(true));
    inputs.set(track, clip, note, 81, true);
    for _ in 0..512 {
        renderer.next_sample();
    }
    inputs.set(track, clip, note, 81, false);
    next.inherit(&mut renderer);
    for _ in 0..512 {
        next.next_sample();
    }
    inputs.set(track, clip, note, 69, false);
    undo.inherit(&mut next);
    for _ in 0..512 {
        undo.next_sample();
    }
    TRACK_ALLOCATIONS.with(|e| e.set(false));
    assert_eq!(ALLOCATIONS.with(Cell::get), 0);
}

#[test]
fn live_sampler_pitch_commit_keeps_cursor_and_is_allocation_free() {
    let mut p = sampler_plan(48_000, SamplerTrigger::OneShot);
    p.project.stretch_engine = StretchEngine::INTEGRATED;
    let track = p.project.tracks[0].id;
    let clip = p.project.tracks[0].clips[0].id;
    let note = Id::from_u128(1);
    let layer = p.project.tracks[0].instrument.as_ref().unwrap().layers[0].id;
    let target = daw_engine::ModulationTarget::Sampler { track, layer };
    let inputs = daw_engine::LiveMidiPitches::prepare(&p.project, &Default::default());
    let mut live = Renderer::new(p.clone());
    live.bind_live_midi_pitches(&inputs);
    live.play();
    for _ in 0..1000 {
        live.next_sample();
    }
    inputs.set(track, clip, note, 32, true);
    for _ in 0..512 {
        live.next_sample();
    }
    let before = live.modulation_snapshot(target).unwrap()[0];
    assert!(before > 1700.0);
    let asset = p.project.tracks[0].clips[0].asset_id;
    let mut pattern = p
        .project
        .assets
        .iter()
        .find(|a| a.id == asset)
        .unwrap()
        .midi_pattern
        .clone()
        .unwrap();
    pattern.notes[0].pitch = 32;
    p.project
        .edit(Edit::ReplaceMidiPattern {
            clip_id: clip,
            pattern,
        })
        .unwrap();
    let sampler = p.project.samplers().next().unwrap();
    let prepared = daw_media::PreparedSampler::new_cancellable(
        &p.audio[&sampler.input.as_ref().unwrap().asset_id],
        sampler,
        9600,
        p.project.stretch_engine,
        &[32],
        None,
        &|| false,
    )
    .unwrap();
    p.sampler_audio.insert(sampler.id, prepared);
    inputs.set(track, clip, note, 32, false);
    let committed = daw_engine::LiveMidiPitches::prepare(&p.project, &inputs);
    let mut next = Renderer::new(p);
    next.bind_live_midi_pitches(&committed);
    ALLOCATIONS.with(|c| c.set(0));
    TRACK_ALLOCATIONS.with(|e| e.set(true));
    next.inherit(&mut live);
    for _ in 0..512 {
        assert!(next.next_sample().iter().all(|v| v.is_finite()));
    }
    let after = next.modulation_snapshot(target).unwrap()[0];
    TRACK_ALLOCATIONS.with(|e| e.set(false));
    assert_eq!(ALLOCATIONS.with(Cell::get), 0);
    assert!(
        after > before && after < before + 800.0,
        "{before} -> {after}"
    );
}

#[test]
fn released_uncached_sampler_pitch_returns_to_prepared_playback_without_shortening() {
    for rate in SAMPLE_RATES {
        let mut p = sampler_plan(rate, SamplerTrigger::OneShot);
        p.project.stretch_engine = StretchEngine::INTEGRATED;
        let track = p.project.tracks[0].id;
        let clip = p.project.tracks[0].clips[0].id;
        let note = Id::from_u128(1);
        let layer = p.project.tracks[0].instrument.as_ref().unwrap().layers[0].id;
        let target = daw_engine::ModulationTarget::Sampler { track, layer };
        let length = u64::from(rate) / 5;
        let sampler = p.project.samplers().next().unwrap();
        let bank = daw_media::PreparedSampler::new_cancellable(
            &p.audio[&sampler.input.as_ref().unwrap().asset_id],
            sampler,
            length,
            p.project.stretch_engine,
            &[20],
            None,
            &|| false,
        )
        .unwrap();
        p.sampler_audio.insert(sampler.id, bank);
        let inputs = daw_engine::LiveMidiPitches::prepare(&p.project, &Default::default());
        let mut live = Renderer::new(p);
        live.bind_live_midi_pitches(&inputs);
        live.play();
        // Two released uncached drags against the same old bank model pause,
        // failure and subsequent editing without a replacement renderer.
        for pitch in [32, 36] {
            inputs.set(track, clip, note, pitch, true);
            for _ in 0..rate / 100 {
                live.next_sample();
            }
            inputs.set(track, clip, note, pitch, false);
            inputs.restore_released(track, clip, note);
            for _ in 0..rate / 100 {
                live.next_sample();
            }
        }
        let before = live.modulation_snapshot(target).unwrap()[0];
        ALLOCATIONS.with(|value| value.set(0));
        TRACK_ALLOCATIONS.with(|value| value.set(true));
        for _ in 0..rate / 100 {
            assert!(live.next_sample()[0] > 0.1);
        }
        let after = live.modulation_snapshot(target).unwrap()[0];
        TRACK_ALLOCATIONS.with(|value| value.set(false));
        assert_eq!(ALLOCATIONS.with(Cell::get), 0);
        assert!((after - before - rate as f32 / 100.0).abs() < 1.0);
        for _ in rate / 20..rate / 8 {
            live.next_sample();
        }
        assert!(
            live.next_sample()[0] > 0.1,
            "{rate}: previous bank ended early"
        );
    }
}

#[path = "support/effect_modulation_parity.rs"]
mod effect_modulation_parity;

#[test]
fn chorus_shared_modulation_reaches_track_layer_and_main_and_roundtrips() {
    for rate in SAMPLE_RATES {
        for owner in ["track", "layer", "main"] {
            effect_modulation_parity::check(
                rate,
                owner,
                EffectInstance::chorus(),
                true,
                |unit, source| {
                    let EffectSettings::Chorus(settings) = unit else {
                        panic!()
                    };
                    settings.modulations = ModulationParameter::CHORUS
                        .into_iter()
                        .zip([2.0, 0.1, 0.2, 1.0, -45.0, 0.25, -3.0, 0.1])
                        .map(|(parameter, amount)| {
                            let mut r = Modulation::new(parameter);
                            r.source = Some(source);
                            r.amount = amount;
                            r
                        })
                        .collect();
                },
                |(), values| {
                    for (actual, expected) in values
                        .iter()
                        .zip([17.0, 0.35, 0.2, 1.6, 45.0, 1.25, -3.0, 0.45])
                    {
                        assert!(
                            (actual - expected).abs() < 0.001,
                            "{owner}: {actual} != {expected}"
                        );
                    }
                },
            );
        }
    }
}

#[path = "support/harmonic_lift_meters.rs"]
mod harmonic_lift_meters;
#[path = "support/source_output_meters.rs"]
mod source_output_meters;

#[path = "support/modulation_lanes.rs"]
mod modulation_lanes;

#[path = "support/beat.rs"]
mod beat;

#[test]
fn releasing_voice_uses_its_own_clips_pitch_across_transport_wrap() {
    const WRAP: usize = 48_000;
    const ATTACK: usize = 12_000;
    for (routed, sampler) in [(false, false), (true, false), (false, true)] {
        for gap in [0, 3_000] {
            let (mut first, pitch) = if sampler {
                let mut p = sampler_plan(48_000, SamplerTrigger::Gate);
                let sampler = p.project.tracks[0].instrument.as_mut().unwrap().layers[0]
                    .sampler
                    .as_mut()
                    .unwrap();
                let length = 48_000;
                sampler.end_frame = length;
                let input = sampler.input.as_mut().unwrap();
                input.length_frames = length;
                let asset = input.asset_id;
                p.project
                    .assets
                    .iter_mut()
                    .find(|a| a.id == asset)
                    .unwrap()
                    .decoded_frame_count = length;
                let audio = p.audio.get_mut(&asset).unwrap();
                audio.samples = std::sync::Arc::new(
                    (0..length)
                        .map(|frame| {
                            let value = (frame as f32 * 0.04).sin() * 0.4;
                            [value, -value]
                        })
                        .collect(),
                );
                p.audio.insert(sampler.id, p.audio[&asset].clone());
                (p, 20)
            } else {
                (plan(Waveform::Sine, 48_000), 69)
            };
            let track = first.project.tracks[0].id;
            let layer = &mut first.project.tracks[0].instrument.as_mut().unwrap().layers[0];
            let layer_id = layer.id;
            layer.amplitude.install(true);
            let contour = layer.amplitude.contour.as_mut().unwrap();
            contour.release.time_ms = 2_000.0;
            contour.release.shape = CurveShape::Linear;
            if routed {
                assert!(
                    first.project.tracks[0]
                        .instrument
                        .as_mut()
                        .unwrap()
                        .split_amplitude_envelope(layer_id)
                );
            }
            let incoming = first.project.tracks[0].clips[0].id;
            first.project.tracks[0].clips[0].start_frame = gap;
            first.project.tracks[0].clips[0].length_frames = 24_000 - gap;
            first.project.tracks[0].clips[0].transpose = 12;
            let outgoing = first.project.add_midi_pattern(track, 24_000).unwrap();
            first.project.tracks[0].clips[1].length_frames = 24_000;
            let pattern = |pitch, start_tick, length_ticks| MidiPattern {
                length_ticks: 3840,
                notes: vec![MidiNote {
                    id: Id::new_v4(),
                    start_tick,
                    length_ticks,
                    pitch,
                    velocity: 127,
                }],
            };
            first
                .project
                .edit(Edit::ReplaceMidiPattern {
                    clip_id: outgoing,
                    pattern: pattern(pitch, 0, 960),
                })
                .unwrap();
            let incoming_pattern = pattern(pitch - 12, 480 - if gap == 0 { 0 } else { 120 }, 240);
            first
                .project
                .edit(Edit::ReplaceMidiPattern {
                    clip_id: incoming,
                    pattern: incoming_pattern.clone(),
                })
                .unwrap();
            first.project.transport.r#loop = Loop {
                enabled: true,
                start_frame: 0,
                end_frame: WRAP as u64,
            };
            let mut second = first.clone();
            let mut transposed = incoming_pattern;
            transposed.notes[0].pitch = pitch;
            second
                .project
                .edit(Edit::ReplaceMidiPattern {
                    clip_id: incoming,
                    pattern: transposed,
                })
                .unwrap();
            let mut reference = Renderer::new(first.clone());
            let mut edited = Renderer::new(first);
            let mut different = Renderer::new(second.clone());
            let mut replacement = Renderer::new(second);
            for renderer in [&mut reference, &mut edited, &mut different] {
                renderer
                    .prepare_fast_seek(daw_engine::TransportState {
                        frame: 24_000,
                        playing: true,
                        paused: false,
                        playback_start: None,
                    })
                    .unwrap();
            }
            let mut peak = 0.0_f32;
            for frame in 24_000..WRAP + ATTACK {
                if frame == WRAP + 600 {
                    assert!(replacement.can_inherit_without_preroll(&edited));
                    ALLOCATIONS.with(|count| count.set(0));
                    TRACK_ALLOCATIONS.with(|flag| flag.set(true));
                    replacement.inherit(&mut edited);
                    TRACK_ALLOCATIONS.with(|flag| flag.set(false));
                    assert_eq!(ALLOCATIONS.with(Cell::get), 0);
                }
                ALLOCATIONS.with(|count| count.set(0));
                TRACK_ALLOCATIONS.with(|flag| flag.set(true));
                let a = reference.next_sample();
                let b = different.next_sample();
                let c = if frame < WRAP + 600 {
                    edited.next_sample()
                } else {
                    replacement.next_sample()
                };
                TRACK_ALLOCATIONS.with(|flag| flag.set(false));
                assert_eq!(ALLOCATIONS.with(Cell::get), 0);
                if frame >= 24_240 {
                    assert_eq!(a, b, "destination pitch reached outgoing voice at {frame}");
                    assert_eq!(
                        a, c,
                        "compatible pitch publication changed outgoing voice at {frame}"
                    );
                }
                if frame >= WRAP + 6_000 {
                    peak = peak.max(a[0].abs());
                }
            }
            assert!(peak > 0.02, "the outgoing note must still be audible");
            let mut changed = false;
            for _ in 0..960 {
                let expected = different.next_sample();
                assert_eq!(replacement.next_sample(), expected);
                changed |= reference.next_sample() != expected;
            }
            assert!(
                changed,
                "the incoming attack uses its own pitch on slot reuse"
            );
        }
    }
}

#[test]
fn ordinary_midi_clip_releases_held_notes_and_preserves_existing_tails() {
    for rate in SAMPLE_RATES {
        for release_ms in [0.0, 200.0, 10_000.0] {
            let mut p = plan(Waveform::Sine, rate);
            let clip = p.project.tracks[0].clips[0].id;
            let layer = &mut p.project.tracks[0].instrument.as_mut().unwrap().layers[0];
            layer.amplitude.install(true);
            let contour = layer.amplitude.contour.as_mut().unwrap();
            contour.release.time_ms = release_ms;
            contour.release.shape = CurveShape::Linear;
            p.project
                .edit(Edit::ReplaceMidiPattern {
                    clip_id: clip,
                    pattern: MidiPattern {
                        length_ticks: 3840,
                        notes: vec![MidiNote {
                            id: Id::new_v4(),
                            start_tick: 0,
                            length_ticks: 960,
                            pitch: 69,
                            velocity: 127,
                        }],
                    },
                })
                .unwrap();
            let off = u64::from(rate) / 2;
            for end in [off - 1, off, off + 1, u64::from(rate)] {
                p.project.tracks[0].clips[0].length_frames = end;
                let mut renderer = Renderer::new(p.clone());
                // Start before note-off so the first sample just outside the clip exercises its reset.
                let start = off - u64::from(rate / 100);
                renderer.seek(start);
                let mut audio = vec![[0.0; 2]; (end - start + u64::from(rate / 50)) as usize];
                renderer.render_offline(&mut audio);
                let interior_tail = (off - start) as usize + (rate / 100) as usize;
                if end > off + 1 {
                    let peak = audio[interior_tail..interior_tail + (rate / 100) as usize]
                        .iter()
                        .map(|s| s[0].abs())
                        .fold(0.0, f32::max);
                    assert_eq!(peak > 0.03, release_ms > 0.0);
                }
                let audible_tail = audio[(end - start) as usize..]
                    .iter()
                    .any(|sample| sample[0].abs() > 0.02);
                assert_eq!(
                    audible_tail,
                    release_ms > 0.0 && (release_ms == 10_000.0 || end < off + u64::from(rate / 5))
                );
                let mut realtime = Renderer::new(p.clone());
                realtime.play();
                for _ in 0..start {
                    realtime.next_sample();
                }
                for expected in audio {
                    assert_eq!(realtime.next_sample(), expected);
                }
            }
            p.project.tracks[0].clips[0].fades.fade_out.length_frames = 32;
            assert!(
                p.project.validate().is_err(),
                "MIDI clips reject custom fades"
            );
        }
    }
}

#[test]
fn adjacent_midi_clip_cannot_replace_the_prior_shared_release() {
    const EDGE: usize = 24_000;
    for mode in [EnvelopeMode::Retrigger, EnvelopeMode::Legato] {
        for length in [840, 1440] {
            let mut outgoing = plan(Waveform::Sine, 48_000);
            let track = outgoing.project.tracks[0].id;
            let clip = outgoing.project.tracks[0].clips[0].id;
            let instrument = outgoing.project.instrument_settings_mut(track).unwrap();
            let layer = &mut instrument.layers[0];
            let owner = layer.id;
            layer.amplitude.install(true);
            let contour = layer.amplitude.contour.as_mut().unwrap();
            contour.release.time_ms = 500.0;
            contour.release.shape = CurveShape::Linear;
            assert!(instrument.split_amplitude_envelope(owner));
            instrument.envelope_lane.envelopes[0].mode = mode;
            let set_note = |p: &mut RenderPlan, clip_id, pitch, length_ticks| {
                p.project
                    .edit(Edit::ReplaceMidiPattern {
                        clip_id,
                        pattern: MidiPattern {
                            length_ticks: 3840,
                            notes: vec![MidiNote {
                                id: Id::new_v4(),
                                start_tick: 0,
                                length_ticks,
                                pitch,
                                velocity: 127,
                            }],
                        },
                    })
                    .unwrap();
            };
            outgoing.project.tracks[0].clips[0].length_frames = EDGE as u64;
            outgoing.project.tracks[0].clips[0].gain_db = -6.0;
            set_note(&mut outgoing, clip, 69, length);
            let mut adjacent = outgoing.clone();
            let next = adjacent
                .project
                .add_midi_pattern(track, EDGE as u64)
                .unwrap();
            adjacent.project.tracks[0].clips[1].gain_db = -96.0;
            set_note(&mut adjacent, next, 77, 960);
            let mut with_next = Renderer::new(adjacent.clone());
            let mut alone = Renderer::new(outgoing);
            let mut audio = vec![[0.0; 2]; EDGE + 12_000];
            let mut expected = audio.clone();
            with_next.render_offline(&mut audio);
            alone.render_offline(&mut expected);
            assert!(expected[EDGE..].iter().any(|sample| sample[0].abs() > 0.03));
            for (actual, expected) in audio.iter().zip(&expected) {
                assert!(
                    (actual[0] - expected[0]).abs() < 0.0001,
                    "{mode:?} gate {length}"
                );
            }
            let mut seek = Renderer::new(adjacent);
            seek.seek((EDGE + 2_000) as u64);
            let mut sought = [[0.0; 2]; 512];
            seek.render_offline(&mut sought);
            assert_eq!(sought, audio[EDGE + 2_000..EDGE + 2_512]);
        }
    }
}

#[test]
fn midi_loop_wrap_retains_one_shots_and_envelope_releases() {
    for rate in SAMPLE_RATES {
        for sampler in [false, true] {
            let mut p = if sampler {
                sampler_plan(rate, SamplerTrigger::OneShot)
            } else {
                plan(Waveform::Sine, rate)
            };
            if !sampler {
                let envelope = &mut p.project.tracks[0].instrument.as_mut().unwrap().layers[0]
                    .envelopes[0]
                    .settings;
                *envelope = EnvelopeSettings::default();
                envelope.release.time_ms = 300.0;
            }
            let clip_id = p.project.tracks[0].clips[0].id;
            let note = MidiNote {
                id: Id::new_v4(),
                start_tick: 3600,
                length_ticks: 240,
                pitch: 20,
                velocity: 127,
            };
            p.project
                .edit(Edit::ReplaceMidiPattern {
                    clip_id,
                    pattern: MidiPattern {
                        length_ticks: 3840,
                        notes: vec![note.clone()],
                    },
                })
                .unwrap();
            p.project.tracks[0].clips[0].start_frame = u64::from(rate / 50);
            p.project.tracks[0].clips[0].gain_db = -12.0;
            let length = p.project.tracks[0].clips[0].length_frames;
            let end = p.project.tracks[0].clips[0].end();
            let mut reference = p.clone();
            reference
                .project
                .edit(Edit::ReplaceMidiPattern {
                    clip_id,
                    pattern: MidiPattern {
                        length_ticks: 7680,
                        notes: vec![note],
                    },
                })
                .unwrap();
            reference.project.tracks[0].clips[0].length_frames = length * 2;
            reference.project.validate().unwrap();
            p.project.transport.r#loop = Loop {
                enabled: true,
                start_frame: 0,
                end_frame: end,
            };
            let mut actual = Renderer::new(p);
            let mut expected = Renderer::new(reference);
            actual.play();
            expected.play();
            let mut energy = 0.0;
            for frame in 0..end + u64::from(rate / 12) {
                ALLOCATIONS.with(|c| c.set(0));
                TRACK_ALLOCATIONS.with(|c| c.set(true));
                let a = actual.next_sample();
                TRACK_ALLOCATIONS.with(|c| c.set(false));
                assert_eq!(ALLOCATIONS.with(Cell::get), 0);
                let b = expected.next_sample();
                if frame > end + u64::from(rate / 100) {
                    energy += a[0].abs();
                    for ch in 0..2 {
                        assert!(
                            (a[ch] - b[ch]).abs() < 1e-5,
                            "{rate} {sampler} {frame}: {a:?} {b:?}"
                        );
                    }
                }
            }
            assert!(energy > 0.01);
        }
    }
}

#[test]
fn midi_clip_repeat_preserves_held_and_releasing_voices_at_the_seam() {
    for mode in [
        EnvelopeMode::PerNote,
        EnvelopeMode::Retrigger,
        EnvelopeMode::Legato,
    ] {
        for note_end in [3720, 3960] {
            let rate = 48_000;
            let mut plan = plan(Waveform::Sine, rate);
            let envelope =
                &mut plan.project.tracks[0].instrument.as_mut().unwrap().layers[0].envelopes[0];
            envelope.mode = mode;
            envelope.settings.release.time_ms = 300.0;
            let clip_id = plan.project.tracks[0].clips[0].id;
            let repeat_start = plan.project.midi_frame(480);
            let phase = plan.project.midi_frame(240);
            let repeat_end = plan.project.midi_frame(3840);
            let repeat_length = repeat_end - repeat_start;
            let seam = repeat_length - phase;
            let set_note = |plan: &mut RenderPlan, end: u32| {
                plan.project
                    .edit(Edit::ReplaceMidiPattern {
                        clip_id,
                        pattern: MidiPattern {
                            length_ticks: 7680,
                            notes: vec![MidiNote {
                                id: Id::from_u128(1),
                                start_tick: 3600,
                                length_ticks: end - 3600,
                                pitch: 57,
                                velocity: 127,
                            }],
                        },
                    })
                    .unwrap();
            };

            set_note(&mut plan, note_end);
            let mut reference = plan.clone();
            set_note(&mut reference, note_end.min(3840));
            let clip = &mut reference.project.tracks[0].clips[0];
            clip.source_offset_frame = repeat_start + phase;
            clip.length_frames = seam + u64::from(rate);
            let clip = &mut plan.project.tracks[0].clips[0];
            clip.source_offset_frame = repeat_start;
            clip.repeat = Some(ClipLoop {
                length_frames: repeat_length,
                phase_frame: phase,
            });
            clip.length_frames = seam + repeat_length;
            plan.project.validate().unwrap();
            reference.project.validate().unwrap();

            let start = seam - u64::from(rate / 100);
            let mut expected = vec![[0.0; 2]; (rate / 10) as usize];
            let mut offline = expected.clone();
            reference.render(start, &mut expected);
            plan.render(start, &mut offline);
            assert!(
                expected[(rate / 100) as usize..]
                    .iter()
                    .any(|s| s[0].abs() > 0.01)
            );
            let mut live = Renderer::new(plan);
            live.play();
            for _ in 0..start {
                live.next_sample();
            }
            ALLOCATIONS.with(|c| c.set(0));
            TRACK_ALLOCATIONS.with(|c| c.set(true));
            for (frame, (expected, offline)) in expected.iter().zip(offline).enumerate() {
                let live = live.next_sample();
                for ch in 0..2 {
                    assert!(
                        (offline[ch] - expected[ch]).abs() < 1e-6,
                        "{mode:?} {note_end} {frame}"
                    );
                    assert_eq!(live[ch], offline[ch]);
                }
            }
            TRACK_ALLOCATIONS.with(|c| c.set(false));
            assert_eq!(ALLOCATIONS.with(Cell::get), 0);
        }
    }
}

#[path = "support/noise.rs"]
mod noise;

#[path = "support/plate_reverb_modulation.rs"]
mod plate_reverb_modulation;

#[path = "support/ambient_reverb_modulation.rs"]
mod ambient_reverb_modulation;

#[path = "support/shimmer_reverb_modulation.rs"]
mod shimmer_reverb_modulation;

#[test]
fn oscillator_unison_preserves_stereo_export_seek_and_allocation_free_tuning_updates() {
    for rate in SAMPLE_RATES {
        let mut p = plan(Waveform::Saw, rate);
        let layer = &mut p.project.tracks[0].instrument.as_mut().unwrap().layers[0];
        layer.oscillator_cents = -25.0;
        layer.oscillators[0].cents = 50.0;
        layer.oscillators[0].unison = OscillatorUnison::Eight;
        layer.oscillators[0].detune_cents = 17.0;
        let mut offline = vec![[0.0; 2]; (rate / 20) as usize];
        Renderer::new(p.clone()).render_offline(&mut offline);
        assert!(offline.iter().any(|v| (v[0] - v[1]).abs() > 0.001));
        let mut current = Renderer::new(p.clone());
        current.play();
        ALLOCATIONS.with(|n| n.set(0));
        TRACK_ALLOCATIONS.with(|v| v.set(true));
        for (n, expected) in offline.iter().enumerate() {
            let actual = current.next_sample();
            if n > (rate / 200) as usize {
                for ch in 0..2 {
                    assert!((actual[ch] - expected[ch]).abs() < 0.000002);
                }
            }
        }
        TRACK_ALLOCATIONS.with(|v| v.set(false));
        assert_eq!(ALLOCATIONS.with(Cell::get), 0);
        let mut reference = Renderer::new(p.clone());
        reference.play();
        current.seek(u64::from(rate / 40));
        reference.seek(u64::from(rate / 40));
        for n in 0..rate / 20 {
            let actual = current.next_sample();
            let expected = reference.next_sample();
            if n > rate / 50 {
                assert_eq!(actual, expected);
            }
        }
        let layer = &mut p.project.tracks[0].instrument.as_mut().unwrap().layers[0];
        layer.oscillator_cents = 75.0;
        layer.oscillators[0].cents = -50.0;
        layer.oscillators[0].width = 0.0;
        layer.oscillators[0].detune_cents = 40.0;
        let mut next = Renderer::new(p.clone());
        assert!(next.can_inherit_without_preroll(&current));
        ALLOCATIONS.with(|n| n.set(0));
        TRACK_ALLOCATIONS.with(|v| v.set(true));
        next.inherit(&mut current);
        for n in 0..rate / 20 {
            let sample = next.next_sample();
            assert!(sample.iter().all(|v| v.is_finite()));
            if n > rate / 200 {
                assert_eq!(sample[0], sample[1]);
            }
        }
        TRACK_ALLOCATIONS.with(|v| v.set(false));
        assert_eq!(ALLOCATIONS.with(Cell::get), 0);
        p.project.tracks[0].instrument.as_mut().unwrap().layers[0].oscillators[0].unison =
            OscillatorUnison::Three;
        // A topology change publishes the prepared voice bank rather than retargeting it.
        let mut changed = Renderer::new(p);
        changed.inherit(&mut next);
        for _ in 0..rate / 20 {
            assert!(changed.next_sample().iter().all(|v| v.is_finite()));
        }
    }
}

#[test]
fn oscillator_cents_width_modulation_has_stereo_live_export_seek_and_allocation_free_history() {
    use daw_engine::ModulationTarget;
    for rate in SAMPLE_RATES {
        for shared in [false, true] {
            let mut p = plan(Waveform::Saw, rate);
            let track = p.project.tracks[0].id;
            let instrument = p.project.tracks[0].instrument.as_mut().unwrap();
            let provider = if shared {
                instrument.main.macro_module.add();
                instrument.main.macro_module.controls[0].settings.value = 1.0;
                ModulationSourceId {
                    layer: instrument.main.id,
                    unit: instrument.main.macro_module.controls[0].id,
                }
            } else {
                let layer = &mut instrument.layers[0];
                layer.envelopes[0].settings.attack.time_ms = 0.0;
                layer.envelopes[0].settings.decay.time_ms = 0.0;
                layer.envelopes[0].settings.sustain = 1.0;
                ModulationSourceId {
                    layer: layer.id,
                    unit: layer.envelopes[0].id,
                }
            };
            let layer = &mut instrument.layers[0];
            layer.oscillators[0].unison = OscillatorUnison::Eight;
            let oscillator = layer.oscillators[0].id;
            let target = ModulationTarget::Oscillator {
                track,
                layer: layer.id,
                oscillator,
            };
            let output = ModulationTarget::OscillatorLevel {
                track,
                layer: layer.id,
            };
            for (parameter, destination, amount) in [
                (ModulationParameter::OscillatorCents, Some(oscillator), 50.0),
                (
                    ModulationParameter::OscillatorWidth,
                    Some(oscillator),
                    -100.0,
                ),
                (ModulationParameter::OscillatorCents, None, 25.0),
            ] {
                let mut route = Modulation::new(parameter);
                route.source = Some(provider);
                route.target = destination;
                route.amount = amount;
                layer.oscillator_modulations.push(route);
            }
            p.project.validate().unwrap();
            let mut offline = vec![[0.0; 2]; (rate / 10) as usize];
            Renderer::new(p.clone()).render_offline(&mut offline);
            let mut live = Renderer::new(p.clone());
            live.play();
            ALLOCATIONS.with(|n| n.set(0));
            TRACK_ALLOCATIONS.with(|v| v.set(true));
            for (n, expected) in offline.iter().enumerate() {
                let actual = live.next_sample();
                if n > (rate / 50) as usize {
                    for ch in 0..2 {
                        assert!((actual[ch] - expected[ch]).abs() < 0.000002);
                    }
                    assert_eq!(actual[0], actual[1]);
                }
            }
            let values = live.modulation_snapshot(target).unwrap();
            let out = live.modulation_snapshot(output).unwrap();
            TRACK_ALLOCATIONS.with(|v| v.set(false));
            assert_eq!(ALLOCATIONS.with(Cell::get), 0);
            for v in &values[4..6] {
                assert!((*v - 50.0).abs() < 0.001);
            }
            for v in &values[6..8] {
                assert!(v.abs() < 0.001);
            }
            for v in &out[4..6] {
                assert!((*v - 25.0).abs() < 0.001);
            }
            let mut reference = Renderer::new(p.clone());
            reference.play();
            live.seek(u64::from(rate / 20));
            reference.seek(u64::from(rate / 20));
            for n in 0..rate / 20 {
                let a = live.next_sample();
                let b = reference.next_sample();
                if n > rate / 50 {
                    assert_eq!(a, b);
                }
            }
            let layer = &mut p.project.tracks[0].instrument.as_mut().unwrap().layers[0];
            assert_eq!(layer.oscillators[0].cents, 0.0);
            assert_eq!(layer.oscillators[0].width, 100.0);
            assert_eq!(layer.oscillator_cents, 0.0);
            layer.oscillator_modulations[0].amount = -100.0;
            layer.oscillator_modulations[1].amount = 100.0;
            layer.oscillator_modulations[2].amount = -100.0;
            let mut next = Renderer::new(p);
            assert!(next.can_inherit_without_preroll(&live));
            let phase_reference = reference.next_sample();
            ALLOCATIONS.with(|n| n.set(0));
            TRACK_ALLOCATIONS.with(|v| v.set(true));
            next.inherit(&mut live);
            let first = next.next_sample();
            for ch in 0..2 {
                assert!((first[ch] - phase_reference[ch]).abs() < 0.002);
            }
            for _ in 0..rate / 20 {
                assert!(next.next_sample().iter().all(|v| v.is_finite()));
            }
            let values = next.modulation_snapshot(target).unwrap();
            let out = next.modulation_snapshot(output).unwrap();
            TRACK_ALLOCATIONS.with(|v| v.set(false));
            assert_eq!(ALLOCATIONS.with(Cell::get), 0);
            for v in &values[4..6] {
                assert!((*v + 100.0).abs() < 0.001);
            }
            for v in &values[6..8] {
                assert!((*v - 100.0).abs() < 0.001);
            }
            for v in &out[4..6] {
                assert!((*v + 100.0).abs() < 0.001);
            }
        }
    }
}

#[test]
fn multiband_effect_spectrum_is_display_only_allocation_free_and_scoped_to_every_bus() {
    use std::sync::Arc;
    for rate in SAMPLE_RATES {
        for (owner, shaped, compressor) in ["track", "layer", "main", "master"]
            .into_iter()
            .flat_map(|owner| {
                [false, true].into_iter().flat_map(move |shaped| {
                    [false, true].map(|compressor| (owner, shaped, compressor))
                })
            })
        {
            let mut p = plan(Waveform::Sine, rate);
            let mut effect = if compressor {
                EffectInstance::multiband_compressor()
            } else {
                EffectInstance::multiband_equalizer()
            };
            if shaped {
                match &mut effect.unit {
                    EffectSettings::MultibandEq(settings) => {
                        settings.bands[0].frequency_hz = 90.0;
                        settings.bands[0].gain_db = 9.0;
                        settings.bands[0].q = 1.6;
                        settings.output_gain_db = -3.0;
                    }
                    EffectSettings::MultibandCompressor(settings) => {
                        settings.bands[0].threshold_db = -36.0;
                        settings.level_db = -3.0;
                    }
                    _ => unreachable!(),
                }
            }
            let id = effect.id;
            match owner {
                "track" => p.project.tracks[0].effects.push(effect),
                "layer" => p.project.tracks[0].instrument.as_mut().unwrap().layers[0]
                    .effects
                    .push(effect),
                "main" => p.project.tracks[0]
                    .instrument
                    .as_mut()
                    .unwrap()
                    .main
                    .effects
                    .push(effect),
                _ => p.project.master.effects.push(effect),
            }
            let meter = Arc::new(daw_unit_core::SpectrumMeter::default());
            let mut actual = Renderer::new(p.clone());
            actual.set_effect_spectrum_meter(id, meter.clone());
            actual.play();
            let mut reference = Renderer::new(p.clone());
            reference.play();
            ALLOCATIONS.with(|n| n.set(0));
            TRACK_ALLOCATIONS.with(|v| v.set(true));
            for _ in 0..rate {
                assert_eq!(actual.next_sample(), reference.next_sample());
            }
            TRACK_ALLOCATIONS.with(|v| v.set(false));
            assert_eq!(ALLOCATIONS.with(Cell::get), 0);
            let reading = meter.reading();
            assert_eq!(reading.sample_rate_hz, rate);
            assert_eq!(reading.valid_branches, daw_unit_core::SPECTRUM_UPPER_READY);
            assert!(
                reading.magnitudes.iter().any(|v| *v > 0.05),
                "{owner} {rate}"
            );
            let mut next = Renderer::new(p);
            ALLOCATIONS.with(|n| n.set(0));
            TRACK_ALLOCATIONS.with(|v| v.set(true));
            next.inherit(&mut actual);
            for _ in 0..1024 {
                assert_eq!(next.next_sample(), reference.next_sample());
            }
            TRACK_ALLOCATIONS.with(|v| v.set(false));
            assert_eq!(ALLOCATIONS.with(Cell::get), 0);
            assert!(meter.reading().magnitudes.iter().any(|v| *v > 0.05));
        }
    }
}

#[test]
fn multiband_eq_spectrum_keeps_published_frames_through_repeated_band_point_updates() {
    use std::sync::Arc;
    for rate in SAMPLE_RATES {
        let mut p = plan(Waveform::Sine, rate);
        let effect = EffectInstance::multiband_equalizer();
        let id = effect.id;
        p.project.tracks[0].effects.push(effect);
        let meter = Arc::new(daw_unit_core::SpectrumMeter::default());
        let mut current = Renderer::new(p.clone());
        current.set_effect_spectrum_meter(id, meter.clone());
        current.play();
        for _ in 0..rate {
            current.next_sample();
        }
        assert!(meter.reading().magnitudes.iter().any(|v| *v > 0.05));
        for step in 0..12 {
            let EffectSettings::MultibandEq(s) = &mut p.project.tracks[0].effects[0].unit else {
                panic!()
            };
            s.bands[0].frequency_hz = 200.0 + step as f32 * 150.0;
            s.bands[0].gain_db = step as f32 * 0.5;
            let mut next = Renderer::new(p.clone());
            next.set_effect_spectrum_meter(id, meter.clone());
            assert!(
                meter.reading().magnitudes.iter().any(|v| *v > 0.05),
                "preparation cleared {rate} {step}"
            );
            ALLOCATIONS.with(|n| n.set(0));
            TRACK_ALLOCATIONS.with(|v| v.set(true));
            next.inherit(&mut current);
            assert!(
                meter.reading().magnitudes.iter().any(|v| *v > 0.05),
                "inheritance cleared {rate} {step}"
            );
            for _ in 0..128 {
                next.next_sample();
            }
            TRACK_ALLOCATIONS.with(|v| v.set(false));
            assert_eq!(ALLOCATIONS.with(Cell::get), 0);
            current = next;
        }
    }
}

#[test]
fn stereo_sampler_uses_unity_center_and_linear_track_balance_in_all_render_paths() {
    for rate in SAMPLE_RATES {
        for pan in [-0.5, 0.0, 0.5] {
            let mut p = sampler_plan(rate, SamplerTrigger::OneShot);
            p.project.tracks[0].pan = pan;
            let coefficients = daw_engine::pan_coefficients(pan, false);
            let expected = [0.4 * coefficients[0], -0.2 * coefficients[1]];
            let frame = u64::from(rate / 20);
            let mut reference = [[0.0; 2]; 1];
            p.render(frame, &mut reference);
            let mut live = Renderer::new(p.clone());
            live.play();
            let mut offline = Renderer::new(p);
            let mut output = vec![[0.0; 2]; frame as usize + 1];
            offline.render_offline(&mut output);
            let mut sample = [0.0; 2];
            for _ in 0..=frame {
                sample = live.next_sample();
            }
            for ch in 0..2 {
                assert!((reference[0][ch] - expected[ch]).abs() < 1e-5);
                assert!((output[frame as usize][ch] - expected[ch]).abs() < 1e-5);
                assert!((sample[ch] - expected[ch]).abs() < 1e-5);
            }
        }
    }
}

#[test]
fn compiled_timing_queries_do_not_allocate_at_saturated_note_and_click_bounds() {
    let clock = MusicalClock::constant(48_000, 120.0, TimeSignature::default());
    ALLOCATIONS.with(|c| c.set(0));
    TRACK_ALLOCATIONS.with(|c| c.set(true));
    assert_eq!(
        clock.frame_for_signed_reference(u64::MAX, i128::MAX, 120.0),
        i128::from(u64::MAX)
    );
    assert!(clock.frame_for_signed_reference(0, i128::MIN, 120.0) < 0);
    let (boundary, _) = clock.beat_at(u64::MAX);
    assert!(boundary > 0);
    TRACK_ALLOCATIONS.with(|c| c.set(false));
    assert_eq!(ALLOCATIONS.with(Cell::get), 0);
}
