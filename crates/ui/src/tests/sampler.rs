use super::instrument_catalog::{add_component, click, key};
use super::*;

fn fixture(theme: settings::ColorTheme) -> (DawUi, egui::Context, Id) {
    let mut app = DawUi::default();
    let track = app.session.project.add_midi_track().unwrap();
    app.selected_track = Some(track);
    let layer = app.session.project.tracks[0]
        .instrument
        .as_ref()
        .unwrap()
        .layers[0]
        .id;
    let ctx = context();
    app.set_settings(
        &ctx,
        settings::AppSettings {
            theme,
            ..Default::default()
        },
    );
    app.set_view_mode(ViewMode::Instrument, &ctx);
    frame(&mut app, &ctx, vec![]);
    add_component(&mut app, &ctx, layer, 5);
    (app, ctx, layer)
}
fn state(app: &DawUi) -> &daw_core::SamplerSettings {
    app.session.project.tracks[0]
        .instrument
        .as_ref()
        .unwrap()
        .layers[0]
        .sampler
        .as_ref()
        .unwrap()
}
fn type_root(app: &mut DawUi, ctx: &egui::Context, text: &str, commit: egui::Key) {
    let point = app.instrument_ui.samplers[0].root.center();
    click(app, ctx, point, false);
    let id = ctx.memory(|m| m.focused()).unwrap();
    let mut edit = egui::TextEdit::load_state(ctx, id).unwrap();
    edit.cursor
        .set_char_range(Some(egui::text::CCursorRange::two(
            egui::text::CCursor::new(0),
            egui::text::CCursor::new(20),
        )));
    edit.store(ctx, id);
    frame(app, ctx, vec![egui::Event::Text(text.into())]);
    key(app, ctx, commit, false, false);
}
fn choose_duration_mode(app: &mut DawUi, ctx: &egui::Context, text: &str) {
    let menu = app.instrument_ui.samplers[0].duration_unit;
    choose_dropdown(app, ctx, menu, text);
}
fn choose_trigger(app: &mut DawUi, ctx: &egui::Context, text: &str) {
    let menu = app.instrument_ui.samplers[0].trigger;
    choose_dropdown(app, ctx, menu, text);
}
fn choose_dropdown(app: &mut DawUi, ctx: &egui::Context, menu: Rect, text: &str) {
    click(app, ctx, menu.center(), false);
    let shapes = frame_shapes(app, ctx, vec![], Vec2::new(1280.0, 800.0));
    let option = shapes
        .iter()
        .find_map(|s| match &s.shape {
            egui::Shape::Text(t) if t.galley.text() == text && t.pos.y > menu.bottom() => {
                Some(t.pos + t.galley.size() * 0.5)
            }
            _ => None,
        })
        .expect("dropdown option");
    click(app, ctx, option, false);
    wait(app, ctx);
}
fn wait(app: &mut DawUi, ctx: &egui::Context) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    while (app.job.is_some() || app.background_media.running)
        && std::time::Instant::now() < deadline
    {
        std::thread::yield_now();
        frame(app, ctx, vec![]);
    }
    assert!(
        app.job.is_none() && !app.background_media.required,
        "sample job timed out: {:?}",
        app.background_media.error
    );
    assert!(app.error.is_none(), "{:?}", app.error);
}

#[test]
fn sampler_midi_edits_publish_immediately_while_root_edits_remain_transactional() {
    let (mut app, ctx, layer) = fixture(settings::ColorTheme::Dark);
    let file = TestWav::new();
    let track = app.selected_track.unwrap();
    app.session = app
        .session
        .with_sampler_file(track, layer, &file.0)
        .unwrap();
    let clip = app.session.project.add_midi_pattern(track, 0).unwrap();
    let pattern = daw_core::MidiPattern {
        length_ticks: 3840,
        notes: vec![daw_core::MidiNote {
            id: Id::new_v4(),
            start_tick: 0,
            length_ticks: 960,
            pitch: 72,
            velocity: 127,
        }],
    };
    let before = serde_json::to_value(&app.session.project).unwrap();
    app.edit(Edit::ReplaceMidiPattern {
        clip_id: clip,
        pattern,
    });
    assert!(app.job.is_none() && app.background_media.running);
    assert_ne!(serde_json::to_value(&app.session.project).unwrap(), before);
    assert!(!app.media_ready());
    wait(&mut app, &ctx);
    let id = state(&app).id;
    assert_eq!(
        app.session.sampler_audio[&id]
            .variants()
            .map(|(offset, _)| offset)
            .collect::<Vec<_>>(),
        [0, 12]
    );
    let mut instrument = app.session.project.tracks[0].instrument.clone().unwrap();
    instrument.layers[0].sampler.as_mut().unwrap().root_note = 61;
    app.edit(Edit::SetInstrument {
        track_id: track,
        instrument: Some(instrument),
    });
    assert!(app.job.is_some());
    assert_eq!(state(&app).root_note, 60);
    wait(&mut app, &ctx);
    assert_eq!(state(&app).root_note, 61);
    assert_eq!(
        app.session.sampler_audio[&id]
            .variants()
            .map(|(offset, _)| offset)
            .collect::<Vec<_>>(),
        [0, 11]
    );

    let destination = app.session.project.add_midi_track().unwrap();
    let mut sampler = state(&app).clone();
    sampler.id = Id::new_v4();
    sampler.root_note = 60;
    let new_id = sampler.id;
    let layer = &mut app
        .session
        .project
        .instrument_settings_mut(destination)
        .unwrap()
        .layers[0];
    layer.oscillators.clear();
    layer.sampler = Some(sampler);
    app.session.prepare_stretches().unwrap();
    let mut copy = app.session.project.tracks[0].clips[0].clone();
    copy.start_frame = 0;
    app.insert_clips(
        app.session.project.clone(),
        vec![SelectedClip {
            track: destination,
            track_index: 1,
            clip: copy,
        }],
        0,
    );
    assert!(app.job.is_none() && app.background_media.running);
    assert_eq!(app.session.project.tracks[1].clips.len(), 1);
    wait(&mut app, &ctx);
    assert_eq!(app.session.project.tracks[1].clips.len(), 1);
    assert_eq!(app.selected_track, Some(destination));
    assert_eq!(
        app.selected_clip,
        Some(app.session.project.tracks[1].clips[0].id)
    );
    assert_eq!(
        app.session.sampler_audio[&new_id]
            .variants()
            .map(|(offset, _)| offset)
            .collect::<Vec<_>>(),
        [0, 12]
    );
}

#[test]
fn layer_duplication_stages_selection_until_success_and_retains_it_on_failure_or_cancel() {
    for outcome in ["success", "error", "cancel"] {
        for count in [1, 2] {
            let (mut app, ctx, layer) = fixture(settings::ColorTheme::Dark);
            let file = TestWav::new();
            let track = app.selected_track.unwrap();
            app.session = app
                .session
                .with_sampler_file(track, layer, &file.0)
                .unwrap();
            if count == 2 {
                let mut i = app.session.project.tracks[0].instrument.clone().unwrap();
                i.layers.push(i.layers[0].duplicate());
                for l in &mut i.layers {
                    l.collapsed = true;
                }
                app.session = app
                    .session
                    .with_edit(Edit::SetInstrument {
                        track_id: track,
                        instrument: Some(i),
                    })
                    .unwrap();
            }
            frame(&mut app, &ctx, vec![]);
            if count == 2 {
                let second = app.session.project.tracks[0]
                    .instrument
                    .as_ref()
                    .unwrap()
                    .layers[1]
                    .id;
                let p = app.midi_editor.layer_bounds[&second].icon.center();
                click(&mut app, &ctx, p, true);
            }
            app.history = None;
            app.ensure_history();
            app.dirty = false;
            let original = app.session.project.clone();
            let start = app.midi_editor.layer_bounds[&layer].icon.center();
            let end = start + Vec2::new(8.0, 0.0);
            frame(
                &mut app,
                &ctx,
                vec![egui::Event::PointerMoved(start), button(start, true)],
            );
            let previous_primary = app.instrument_ui.selected_layer;
            let previous_group = app.instrument_ui.selected_layers.clone();
            let previous_audio = app.session.sampler_audio.clone();
            let modifiers = egui::Modifiers {
                alt: cfg!(target_os = "macos"),
                ctrl: !cfg!(target_os = "macos"),
                ..Default::default()
            };
            frame(
                &mut app,
                &ctx,
                vec![
                    egui::Event::PointerMoved(end),
                    egui::Event::ModifiersChanged(modifiers),
                    egui::Event::PointerButton {
                        pos: end,
                        button: egui::PointerButton::Primary,
                        pressed: false,
                        modifiers,
                    },
                ],
            );
            assert!(app.job.is_some());
            assert_eq!(app.session.project.tracks, original.tracks);
            assert!(!app.dirty);
            assert_eq!(app.instrument_ui.selected_layer, previous_primary);
            assert_eq!(app.instrument_ui.selected_layers, previous_group);
            // Hold a visible busy frame even if this small sample prepared immediately.
            let prepared = app.job.take().unwrap();
            let (sender, pending) = mpsc::channel();
            app.job = Some(pending);
            frame(&mut app, &ctx, vec![]);
            assert_eq!(app.instrument_ui.selected_layer, previous_primary);
            assert_eq!(app.instrument_ui.selected_layers, previous_group);
            if outcome == "error" {
                sender
                    .send(Err("Injected preparation failure".into()))
                    .unwrap();
                app.poll();
                assert!(app.error.is_some());
            } else if outcome == "cancel" {
                app.settings_cancel
                    .take()
                    .unwrap()
                    .store(true, Ordering::Relaxed);
                app.job = None;
                app.busy.clear();
                // Even a completed result cannot publish after cancellation drops its receiver.
                drop(prepared);
            } else {
                app.job = Some(prepared);
            }
            drop(sender);
            if outcome != "success" {
                frame(&mut app, &ctx, vec![]);
                assert_eq!(app.session.project.tracks, original.tracks);
                assert_eq!(app.instrument_ui.selected_layer, previous_primary);
                assert_eq!(app.instrument_ui.selected_layers, previous_group);
                assert!(!app.dirty);
                assert_eq!(app.session.sampler_audio.len(), previous_audio.len());
                for (id, audio) in &previous_audio {
                    assert!(std::sync::Arc::ptr_eq(
                        &audio.root_audio().samples,
                        &app.session.sampler_audio[id].root_audio().samples
                    ));
                }
                continue;
            }
            wait(&mut app, &ctx);
            let instrument = app.session.project.tracks[0].instrument.as_ref().unwrap();
            assert_eq!(instrument.layers.len(), count * 2);
            let copy = instrument.layers[0].id;
            assert_ne!(copy, layer);
            let group = instrument.layers[..count].iter().map(|l| l.id).collect();
            for (copy, original) in instrument.layers[..count]
                .iter()
                .zip(&instrument.layers[count..])
            {
                let sampler = copy.sampler.as_ref().unwrap();
                assert!(app.session.sampler_audio.contains_key(&sampler.id));
                assert_ne!(sampler.id, original.sampler.as_ref().unwrap().id);
                assert_eq!(sampler.input, original.sampler.as_ref().unwrap().input);
            }
            assert_eq!(app.instrument_ui.selected_layer, Some(copy));
            assert_eq!(app.instrument_ui.selected_layers, group);
            assert!(app.dirty);
            app.perform_history_action(crate::HistoryAction::Undo, &ctx);
            assert_eq!(app.session.project.tracks, original.tracks);
        }
    }
}

#[test]
fn sampler_catalog_root_sharp_controls_and_compact_layout_follow_shared_ui_in_both_themes() {
    for theme in [settings::ColorTheme::Dark, settings::ColorTheme::Light] {
        let (mut app, ctx, _) = fixture(theme);
        assert!(state(&app).input.is_none());
        assert_eq!(state(&app).root_note, 60);
        let b = &app.instrument_ui.samplers[0];
        assert!(b.panel.contains_rect(b.root) && b.panel.contains_rect(b.sharp));
        assert!(!b.gain.intersects(b.waveform));
        assert!(b.duration.is_positive());
        type_root(&mut app, &ctx, "A3", egui::Key::Enter);
        assert_eq!(state(&app).root_note, 57);
        let sharp = app.instrument_ui.samplers[0].sharp.center();
        click(&mut app, &ctx, sharp, false);
        assert_eq!(state(&app).root_note, 58);
        type_root(&mut app, &ctx, "B3", egui::Key::Enter);
        assert_eq!(state(&app).root_note, 58);
        let sharp = app.instrument_ui.samplers[0].sharp.center();
        click(&mut app, &ctx, sharp, false);
        type_root(&mut app, &ctx, "B3", egui::Key::Enter);
        assert_eq!(state(&app).root_note, 59);
        let sharp = app.instrument_ui.samplers[0].sharp.center();
        click(&mut app, &ctx, sharp, false);
        assert_eq!(state(&app).root_note, 59);
        type_root(&mut app, &ctx, "C9", egui::Key::Escape);
        assert_eq!(state(&app).root_note, 59);
        type_root(&mut app, &ctx, "G9", egui::Key::Enter);
        assert_eq!(state(&app).root_note, 127);
        let sharp = app.instrument_ui.samplers[0].sharp.center();
        click(&mut app, &ctx, sharp, false);
        assert_eq!(state(&app).root_note, 127);
        choose_duration_mode(&mut app, &ctx, "Time (ms)");
        assert_eq!(state(&app).mode, daw_core::SamplerMode::Time);
        assert!(app.instrument_ui.samplers[0].duration.is_positive());
        let b = &app.instrument_ui.samplers[0];
        assert!((b.root.center().y - b.sharp.center().y).abs() <= 1.0);
        assert!((b.root.center().y - b.duration.center().y).abs() <= 1.0);
        assert!((b.sharp.left() - b.root.right() - 1.0).abs() < 0.01);
        assert!(b.root_group.contains_rect(b.root) && b.root_group.contains_rect(b.sharp));
        assert!(b.root_group.right() < b.duration.left());
        assert!((b.root_group.height() - toolbars::CONTROL_HEIGHT).abs() < 0.01);
        assert!(
            (b.root_group.height() - b.duration.height()).abs() < 0.01,
            "group {}, duration {}",
            b.root_group.height(),
            b.duration.height()
        );
        assert!((b.root_group.top() - b.duration.top()).abs() < 0.01);
        assert!((b.root_group.bottom() - b.duration.bottom()).abs() < 0.01);
        let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
        assert!(!shapes.iter().any(|s| matches!(&s.shape, egui::Shape::Text(t) if matches!(t.galley.text(), "Root note" | "Duration"))));

        let point = app.instrument_ui.samplers[0].root.center();
        click(&mut app, &ctx, point, false);
        let b = &app.instrument_ui.samplers[0];
        assert!(
            (b.root_group.height() - b.duration.height()).abs() < 0.01,
            "group {}, duration {}",
            b.root_group.height(),
            b.duration.height()
        );
        key(&mut app, &ctx, egui::Key::Escape, false, false);
        choose_trigger(&mut app, &ctx, "Gate");
        assert_eq!(state(&app).trigger, daw_core::SamplerTrigger::Gate);
        let layer_state = &mut app.session.project.tracks[0]
            .instrument
            .as_mut()
            .unwrap()
            .layers[0];
        layer_state.collapsed = true;
        frame(&mut app, &ctx, vec![]);
        let b = &app.instrument_ui.samplers[0];
        assert!(!b.waveform.is_positive() && !b.root.is_positive() && !b.gain.is_positive());
        app.session.project.tracks[0]
            .instrument
            .as_mut()
            .unwrap()
            .layers[0]
            .sampler
            .as_mut()
            .unwrap()
            .collapsed = true;
        frame(&mut app, &ctx, vec![]);
        assert!(!app.instrument_ui.samplers[0].waveform.is_positive());
        let saved = serde_json::to_vec(&app.session.project).unwrap();
        let reopened: daw_core::Project = serde_json::from_slice(&saved).unwrap();
        reopened.validate().unwrap();
        assert_eq!(
            reopened.tracks[0].instrument,
            app.session.project.tracks[0].instrument
        );
    }
}

#[test]
fn sampler_file_drop_and_region_drag_prepare_on_release_and_cancel_without_edits() {
    for theme in [settings::ColorTheme::Dark, settings::ColorTheme::Light] {
        let (mut app, ctx, _) = fixture(theme);
        let file = TestWav::new();
        let pointer = app.instrument_ui.samplers[0].waveform.center();
        file_frame(&mut app, &ctx, &file.0, pointer, true);
        wait(&mut app, &ctx);
        assert!(app.session.project.tracks[0].clips.is_empty());
        assert!(state(&app).input.is_some());
        let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
        let name = &state(&app).input.as_ref().unwrap().name;
        let titles: Vec<_> = shapes
            .iter()
            .filter_map(|s| match &s.shape {
                egui::Shape::Text(t) if t.galley.text() == name => Some(t),
                _ => None,
            })
            .collect();
        assert_eq!(titles.len(), 1);
        let header_top = app.instrument_ui.samplers[0].ruler.bottom();
        assert!((header_top..header_top + 22.0).contains(&titles[0].pos.y));
        let sample = state(&app).id;
        assert_eq!(app.session.audio[&sample].samples.len(), 48000);
        let original_loop = serde_json::to_value(&app.session.project.transport.r#loop).unwrap();
        let bar = app.instrument_ui.samplers[0].range;
        let start = Pos2::new(bar.right(), bar.center().y);
        let end = Pos2::new(bar.center().x, bar.center().y);
        app.dirty = false;
        frame(
            &mut app,
            &ctx,
            vec![egui::Event::PointerMoved(start), button(start, true)],
        );
        frame(&mut app, &ctx, vec![egui::Event::PointerMoved(end)]);
        assert_eq!(state(&app).end_frame, 48000);
        assert!(!app.dirty && app.job.is_none());
        key(&mut app, &ctx, egui::Key::Escape, false, false);
        frame(&mut app, &ctx, vec![button(end, false)]);
        assert_eq!(state(&app).end_frame, 48000);
        assert!(!app.dirty && app.job.is_none());
        frame(
            &mut app,
            &ctx,
            vec![egui::Event::PointerMoved(start), button(start, true)],
        );
        frame(&mut app, &ctx, vec![egui::Event::PointerMoved(end)]);
        frame(&mut app, &ctx, vec![button(end, false)]);
        wait(&mut app, &ctx);
        assert!(state(&app).end_frame < 48000 && app.dirty);
        assert_eq!(
            app.session.audio[&sample].samples.len() as u64,
            state(&app).end_frame
        );
        assert_eq!(
            serde_json::to_value(&app.session.project.transport.r#loop).unwrap(),
            original_loop
        );
    }
}

#[test]
fn sampler_audio_clip_drag_opens_instrument_and_assigns_on_drop_without_moving_the_clip() {
    let (mut app, ctx, _) = fixture(settings::ColorTheme::Dark);
    let midi_track = app.selected_track.unwrap();
    let file = TestWav::new();
    let audio_track = app.session.project.add_track().unwrap();
    app.session.import(&file.0, Some(audio_track), 0).unwrap();
    let source = app.session.project.tracks[1].clips[0].clone();
    app.set_view_mode(ViewMode::Timeline, &ctx);
    app.select_track(audio_track, false);
    frame(&mut app, &ctx, vec![]);
    let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
    let instrument = shapes
        .iter()
        .find_map(|s| match &s.shape {
            egui::Shape::Text(t) if t.galley.text() == "Instrument" => {
                Some(t.pos + t.galley.size() * 0.5)
            }
            _ => None,
        })
        .expect("Instrument view button");
    let start = app
        .clip_block(app.lane_bounds[&audio_track], &source, 0)
        .min
        + Vec2::new(20.0, 12.0);
    frame(
        &mut app,
        &ctx,
        vec![egui::Event::PointerMoved(start), button(start, true)],
    );
    frame(
        &mut app,
        &ctx,
        vec![egui::Event::PointerMoved(start + Vec2::new(10.0, 0.0))],
    );
    assert_eq!(app.view_mode, ViewMode::Timeline);
    assert!(app.drag.is_some());
    app.dirty = false;
    frame(&mut app, &ctx, vec![egui::Event::PointerMoved(instrument)]);
    assert_eq!(app.view_mode, ViewMode::Instrument);
    assert_eq!(app.selected_track, Some(midi_track));
    frame(&mut app, &ctx, vec![]);
    let target = app.instrument_ui.samplers[0].waveform.center();
    frame(&mut app, &ctx, vec![egui::Event::PointerMoved(target)]);
    assert!(state(&app).input.is_none() && !app.dirty);
    frame(&mut app, &ctx, vec![button(target, false)]);
    wait(&mut app, &ctx);
    assert_eq!(
        state(&app).input.as_ref().unwrap().asset_id,
        source.asset_id
    );
    assert!(app.dirty && app.session.project.tracks[0].clips.is_empty());
    assert_eq!(
        serde_json::to_value(&app.session.project.tracks[1].clips[0]).unwrap(),
        serde_json::to_value(source).unwrap()
    );
}

#[test]
fn beat_subtrack_rows_load_audio_files_and_clips_without_changing_the_pattern() {
    for editor in [false, true] {
        for from_clip in [false, true] {
            let mut app = DawUi::default();
            let ctx = context();
            let audio_track = app.session.project.add_track().unwrap();
            let parent = app.session.project.add_beat_track().unwrap();
            let pattern = app.session.project.add_beat_pattern(parent, 0).unwrap();
            let mut row = daw_core::BeatSubtrack::new("Kick".into());
            if editor && from_clip {
                row.instrument.layers[0].sampler = Some(daw_core::SamplerSettings {
                    gain_db: -3.0,
                    ..Default::default()
                });
            } else {
                row.instrument.layers[0]
                    .oscillators
                    .push(Default::default());
            }
            row.instrument.layers.push(Default::default());
            let subtrack = row.id;
            app.session
                .project
                .edit(Edit::Beat {
                    track_id: parent,
                    edit: daw_core::BeatEdit::Add {
                        subtrack: Box::new(row),
                        index: 0,
                    },
                })
                .unwrap();
            let file = TestWav::new();
            let source = if from_clip {
                app.session.import(&file.0, Some(audio_track), 0).unwrap();
                let source = &mut app.session.project.tracks[0].clips[0];
                source.source_offset_frame = 4_800;
                source.length_frames = 30_000;
                source.reversed = true;
                Some(source.clone())
            } else {
                None
            };
            app.select_clip(pattern, parent, false);
            app.set_timeline_editor_visible(editor);
            frame(&mut app, &ctx, vec![]);
            let target = if editor && from_clip {
                app.beat_ui.steps[&(subtrack, 0)].center()
            } else if editor {
                app.beat_ui.header_panels[&subtrack].center()
            } else {
                let toggle = app.timeline_beats.disclosure[&parent].center();
                click(&mut app, &ctx, toggle, false);
                app.timeline_beats.rows[&subtrack].2.center()
            };
            let before = app.session.project.clone();
            let original = before.instrument_settings(subtrack).unwrap();
            if let Some(source) = &source {
                let start = app.clip_block(app.lane_bounds[&audio_track], source, 0).min
                    + Vec2::new(20.0, 12.0);
                frame(
                    &mut app,
                    &ctx,
                    vec![egui::Event::PointerMoved(start), button(start, true)],
                );
                frame(
                    &mut app,
                    &ctx,
                    vec![egui::Event::PointerMoved(start + Vec2::new(9.0, 0.0))],
                );
                assert!(app.drag.is_some());
                frame(&mut app, &ctx, vec![egui::Event::PointerMoved(target)]);
                assert_eq!(app.beat_sample_drop, Some(subtrack));
                assert_eq!(app.session.project, before);
                assert!(app.job.is_none());
                frame(&mut app, &ctx, vec![button(target, false)]);
            } else {
                file_frame(&mut app, &ctx, &file.0, target, false);
                assert_eq!(app.beat_sample_drop, Some(subtrack));
                assert_eq!(app.session.project, before);
                assert!(app.job.is_none());
                file_frame(&mut app, &ctx, &file.0, target, true);
            }
            wait(&mut app, &ctx);
            assert!(app.error.is_none(), "{:?}", app.error);
            if editor {
                assert_eq!(app.selected_track, Some(parent));
                assert_eq!(app.selected_clip, Some(pattern));
            }
            let project = &app.session.project;
            assert_eq!(project.tracks[0], before.tracks[0]);
            assert_eq!(project.tracks[1].clips, before.tracks[1].clips);
            assert_eq!(
                &project.assets[..before.assets.len()],
                before.assets.as_slice()
            );
            assert_eq!(project.transport, before.transport);
            let instrument = project.instrument_settings(subtrack).unwrap();
            assert_eq!(instrument.layers[0].id, original.layers[0].id);
            assert_eq!(instrument.layers[1], original.layers[1]);
            assert!(instrument.layers[0].oscillators.is_empty());
            let sampler = instrument.layers[0].sampler.as_ref().unwrap();
            if let Some(previous) = &original.layers[0].sampler {
                assert_eq!(sampler.id, previous.id);
                assert_eq!(sampler.gain_db, previous.gain_db);
            }
            let input = sampler.input.as_ref().unwrap();
            if let Some(source) = &source {
                assert_eq!(*input, daw_core::SamplerInput::from(source));
            } else {
                assert_eq!(input.length_frames, 48_000);
                assert!(project.audio_asset(input.asset_id).is_some());
            }
            assert_eq!(
                app.session.sampler_audio[&sampler.id]
                    .root_audio()
                    .frame_count(),
                input.length_frames
            );
            app.perform_history_action(HistoryAction::Undo, &ctx);
            assert_eq!(app.session.project, before);
        }
    }
}

#[test]
fn beat_sampler_audio_clip_drag_opens_parent_and_assigns_without_moving_the_clip() {
    for granular in [false, true] {
        let mut app = DawUi::default();
        let ctx = context();
        let parent = app.session.project.add_beat_track().unwrap();
        let mut row = daw_core::BeatSubtrack::new("Sample".into());
        let owner = row.id;
        let layer = row.instrument.layers[0].id;
        row.instrument.layers[0].sampler = Some(if granular {
            daw_core::SamplerSettings::granular()
        } else {
            Default::default()
        });
        app.session
            .project
            .edit(Edit::Beat {
                track_id: parent,
                edit: daw_core::BeatEdit::Add {
                    subtrack: Box::new(row),
                    index: 0,
                },
            })
            .unwrap();
        let file = TestWav::new();
        let audio_track = app.session.project.add_track().unwrap();
        app.session.import(&file.0, Some(audio_track), 0).unwrap();
        let source = app.session.project.tracks[1].clips[0].clone();
        app.set_view_mode(ViewMode::Timeline, &ctx);
        app.select_track(audio_track, false);
        frame(&mut app, &ctx, vec![]);
        let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
        let instrument = shapes
            .iter()
            .find_map(|s| match &s.shape {
                egui::Shape::Text(t) if t.galley.text() == "Instrument" => {
                    Some(t.pos + t.galley.size() * 0.5)
                }
                _ => None,
            })
            .expect("Instrument view button");
        let start = app
            .clip_block(app.lane_bounds[&audio_track], &source, 0)
            .min
            + Vec2::new(20.0, 12.0);
        frame(
            &mut app,
            &ctx,
            vec![egui::Event::PointerMoved(start), button(start, true)],
        );
        frame(
            &mut app,
            &ctx,
            vec![egui::Event::PointerMoved(start + Vec2::new(10.0, 0.0))],
        );
        assert!(app.drag.is_some());
        app.dirty = false;
        frame(&mut app, &ctx, vec![egui::Event::PointerMoved(instrument)]);
        assert_eq!(app.view_mode, ViewMode::Instrument);
        assert!(!app.track_selected(parent));
        assert_eq!(app.track_context(), Some(parent));
        frame(&mut app, &ctx, vec![]);
        let target = app.beat_sampler_waveform(owner, layer).unwrap().center();
        frame(&mut app, &ctx, vec![egui::Event::PointerMoved(target)]);
        assert!(
            app.session
                .project
                .instrument_settings(owner)
                .unwrap()
                .layers[0]
                .sampler
                .as_ref()
                .unwrap()
                .input
                .is_none()
                && !app.dirty
        );
        frame(&mut app, &ctx, vec![button(target, false)]);
        wait(&mut app, &ctx);
        assert_eq!(
            app.session
                .project
                .instrument_settings(owner)
                .unwrap()
                .layers[0]
                .sampler
                .as_ref()
                .unwrap()
                .input
                .as_ref()
                .unwrap()
                .asset_id,
            source.asset_id
        );
        assert!(app.dirty && app.session.project.tracks[0].clips.is_empty());
        assert_eq!(
            serde_json::to_value(&app.session.project.tracks[1].clips[0]).unwrap(),
            serde_json::to_value(source).unwrap()
        );
        assert_eq!(app.sampler_drop_target(target), Some((owner, layer)));
    }
}
#[test]
fn sampler_cancelled_preparation_cannot_publish_a_late_result() {
    let (mut app, ctx, _) = fixture(settings::ColorTheme::Light);
    app.dirty = false;
    let (send, receive) = mpsc::channel();
    let mut next = app.session.clone();
    next.project.name = "Must not publish".into();
    app.run_sampler_job("Preparing sample", move |_| {
        receive.recv().unwrap();
        Ok(next)
    });
    assert!(app.settings_cancel.is_some());
    app.settings_cancel
        .take()
        .unwrap()
        .store(true, Ordering::Relaxed);
    app.job = None;
    app.busy.clear();
    send.send(()).unwrap();
    for _ in 0..5 {
        frame(&mut app, &ctx, vec![]);
    }
    assert_ne!(app.session.project.name, "Must not publish");
    assert!(!app.dirty);
}

#[test]
fn sampler_dropdowns_replace_mode_knobs_and_preserve_standard_strip_geometry() {
    for color in [settings::ColorTheme::Dark, settings::ColorTheme::Light] {
        let (mut app, ctx, _) = fixture(color);
        for (mode, active) in [
            (daw_core::SamplerMode::Off, "Off"),
            (daw_core::SamplerMode::Time, "ms"),
            (daw_core::SamplerMode::Bars, "bars"),
        ] {
            app.session.project.tracks[0]
                .instrument
                .as_mut()
                .unwrap()
                .layers[0]
                .sampler
                .as_mut()
                .unwrap()
                .mode = mode;
            frame(&mut app, &ctx, vec![]);
            let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
            let text = |name: &str| {
                shapes
                    .iter()
                    .find_map(|s| match &s.shape {
                        egui::Shape::Text(t) if t.galley.text() == name => Some(t),
                        _ => None,
                    })
                    .unwrap()
            };
            let rect = |name: &str| {
                let t = text(name);
                Rect::from_min_size(t.pos, t.galley.size())
            };
            let b = &app.instrument_ui.samplers[0];
            assert!(
                b.duration_unit
                    .contains(text(active).pos + text(active).galley.size() * 0.5)
            );
            assert!(b.trigger.contains_rect(rect("One-shot")));
            assert!(
                !shapes
                    .iter()
                    .any(|s| matches!(&s.shape, egui::Shape::Text(t) if t.galley.text() == "Gate"))
            );
            assert!((b.trigger.height() - toolbars::CONTROL_HEIGHT).abs() < 0.01);
            assert!((b.trigger.center().y - b.duration.center().y).abs() < 0.01);
            assert!((b.trigger.width() - 76.0).abs() < 0.01);
            assert!(b.duration.right() < b.trigger.left());
            assert!(
                b.trigger.right() <= b.waveform.right(),
                "root {:?} duration {:?} trigger {:?} wave {:?}",
                b.root_group,
                b.duration,
                b.trigger,
                b.waveform
            );
            let strip = b.controls;
            let footer = rect("Sample");
            assert!((strip.width() - midi_editor::UNIT_STRIP_WIDTH).abs() < 0.01);
            assert!((footer.center().x - strip.center().x).abs() <= 1.0);
            let footer_y = strip.bottom()
                - f32::from(panels::PanelStyle::default().margin)
                - icons::COMPACT_BUTTON_SIZE * 0.5;
            assert!((footer.center().y - footer_y).abs() <= 1.0);
            assert!((b.gain.center().x - strip.center().x).abs() <= 1.0);
            assert!(b.gain.bottom() < footer.top());
            assert!(!strip.intersects(b.trigger));
            assert!(!shapes.iter().any(|s| matches!(&s.shape, egui::Shape::LineSegment { points, stroke }
                if (points[0].x - strip.left()).abs() < 0.01 && (points[1].x - strip.left()).abs() < 0.01
                    && (points[0].y - strip.top()).abs() < 0.01 && (points[1].y - strip.bottom()).abs() < 0.01
                    && stroke.width == 1.0 && stroke.color == theme::unit_separator(&ctx))));
        }
        // Off keeps the dropdown available, but its original-duration readout cannot edit.
        choose_duration_mode(&mut app, &ctx, "Off");
        app.dirty = false;
        let saved = state(&app).clone();
        let value = app.instrument_ui.samplers[0].duration_value.center();
        click(&mut app, &ctx, value, false);
        key(&mut app, &ctx, egui::Key::ArrowUp, false, false);
        assert_eq!(state(&app), &saved);
        assert!(!app.dirty);
        let menu = app.instrument_ui.samplers[0].duration_unit.center();
        click(&mut app, &ctx, menu, false);
        key(&mut app, &ctx, egui::Key::Escape, false, false);
        assert_eq!(state(&app), &saved);
        assert!(!app.dirty);
        choose_duration_mode(&mut app, &ctx, "Off");
        assert!(!app.dirty);
        let file = TestWav::new();
        let target = app.instrument_ui.samplers[0].waveform.center();
        file_frame(&mut app, &ctx, &file.0, target, true);
        wait(&mut app, &ctx);
        let id = state(&app).id;
        choose_duration_mode(&mut app, &ctx, "Bars");
        assert_eq!(state(&app).mode, daw_core::SamplerMode::Bars);
        assert_eq!(state(&app).bars, 1);
        assert_eq!(app.session.audio[&id].samples.len(), 96000);
        choose_duration_mode(&mut app, &ctx, "Time (ms)");
        assert_eq!(state(&app).mode, daw_core::SamplerMode::Time);
        assert_eq!(state(&app).time_ms, 2000.0);
        choose_duration_mode(&mut app, &ctx, "Off");
        assert_eq!(state(&app).mode, daw_core::SamplerMode::Off);
        assert_eq!(app.session.audio[&id].samples.len(), 48000);
        app.dirty = false;
        let saved = state(&app).clone();
        let menu = app.instrument_ui.samplers[0].trigger.center();
        click(&mut app, &ctx, menu, false);
        key(&mut app, &ctx, egui::Key::Escape, false, false);
        assert_eq!(state(&app), &saved);
        assert!(!app.dirty);
        choose_trigger(&mut app, &ctx, "One-shot");
        assert!(!app.dirty);
        let prepared = app.session.audio[&id].samples.clone();
        choose_trigger(&mut app, &ctx, "Gate");
        assert_eq!(state(&app).trigger, daw_core::SamplerTrigger::Gate);
        assert!(app.dirty);
        assert!(std::sync::Arc::ptr_eq(
            &prepared,
            &app.session.audio[&id].samples
        ));
        choose_trigger(&mut app, &ctx, "One-shot");
        assert_eq!(state(&app).trigger, daw_core::SamplerTrigger::OneShot);
    }
}

#[test]
fn sampler_root_drag_steps_through_accidentals_clamps_and_cancels_in_both_themes() {
    for theme in [settings::ColorTheme::Dark, settings::ColorTheme::Light] {
        let (mut app, ctx, _) = fixture(theme);
        let start = app.instrument_ui.samplers[0].root.center();
        let end = start + Vec2::new(10.0, 0.0);
        app.dirty = false;
        frame(
            &mut app,
            &ctx,
            vec![egui::Event::PointerMoved(start), button(start, true)],
        );
        frame(&mut app, &ctx, vec![egui::Event::PointerMoved(end)]);
        assert_eq!(state(&app).root_note, 60);
        assert!(!app.dirty && app.job.is_none());
        frame(&mut app, &ctx, vec![button(end, false)]);
        assert_eq!(state(&app).root_note, 61);
        assert!(app.dirty && app.job.is_none());
        type_root(&mut app, &ctx, "D4", egui::Key::Enter);
        assert_eq!(state(&app).root_note, 63);
        let start = app.instrument_ui.samplers[0].root.center();
        let end = start - Vec2::new(30.0, 0.0);
        app.dirty = false;
        frame(
            &mut app,
            &ctx,
            vec![egui::Event::PointerMoved(start), button(start, true)],
        );
        frame(&mut app, &ctx, vec![egui::Event::PointerMoved(end)]);
        key(&mut app, &ctx, egui::Key::Escape, false, false);
        frame(&mut app, &ctx, vec![button(end, false)]);
        assert_eq!(state(&app).root_note, 63);
        assert!(!app.dirty);
        // Full MIDI bounds remain reachable, with no accidental beyond G9.
        let sharp = app.instrument_ui.samplers[0].sharp.center();
        click(&mut app, &ctx, sharp, false);
        type_root(&mut app, &ctx, "G9", egui::Key::Enter);
        let start = app.instrument_ui.samplers[0].root.center();
        let end = start + Vec2::new(30.0, 0.0);
        frame(
            &mut app,
            &ctx,
            vec![egui::Event::PointerMoved(start), button(start, true)],
        );
        frame(&mut app, &ctx, vec![egui::Event::PointerMoved(end)]);
        frame(&mut app, &ctx, vec![button(end, false)]);
        assert_eq!(state(&app).root_note, 127);
    }
}

#[test]
fn sampler_bars_duration_has_whole_bar_drag_steps_and_a_one_bar_minimum() {
    for theme in [settings::ColorTheme::Dark, settings::ColorTheme::Light] {
        let (mut app, ctx, _) = fixture(theme);
        app.session.project.tracks[0]
            .instrument
            .as_mut()
            .unwrap()
            .layers[0]
            .sampler
            .as_mut()
            .unwrap()
            .mode = daw_core::SamplerMode::Bars;
        frame(&mut app, &ctx, vec![]);
        let start = app.instrument_ui.samplers[0].duration_value.center();
        let end = start + Vec2::new(10.0, 0.0);
        app.dirty = false;
        frame(
            &mut app,
            &ctx,
            vec![egui::Event::PointerMoved(start), button(start, true)],
        );
        frame(&mut app, &ctx, vec![egui::Event::PointerMoved(end)]);
        assert_eq!(state(&app).bars, 1);
        assert!(!app.dirty && app.job.is_none());
        let shows = |shapes: &[egui::epaint::ClippedShape], expected: &str| {
            shapes
                .iter()
                .any(|s| matches!(&s.shape, egui::Shape::Text(t) if t.galley.text() == expected))
        };
        let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
        assert!(
            shows(&shapes, "2"),
            "{:?}",
            shapes
                .iter()
                .filter_map(|s| match &s.shape {
                    egui::Shape::Text(t) => Some(t.galley.text()),
                    _ => None,
                })
                .collect::<Vec<_>>()
        );
        frame(
            &mut app,
            &ctx,
            vec![egui::Event::PointerMoved(end + Vec2::new(10.0, 0.0))],
        );
        let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
        assert!(shows(&shapes, "3"));
        frame(
            &mut app,
            &ctx,
            vec![button(end + Vec2::new(10.0, 0.0), false)],
        );
        assert_eq!(state(&app).bars, 3);
        let start = app.instrument_ui.samplers[0].duration_value.center();
        let end = start - Vec2::new(50.0, 0.0);
        frame(
            &mut app,
            &ctx,
            vec![egui::Event::PointerMoved(start), button(start, true)],
        );
        frame(&mut app, &ctx, vec![egui::Event::PointerMoved(end)]);
        frame(&mut app, &ctx, vec![button(end, false)]);
        assert_eq!(state(&app).bars, 1);
    }
}

#[test]
fn sampler_preview_reuses_standard_local_grid_and_ruler_at_project_tempo() {
    for theme in [settings::ColorTheme::Dark, settings::ColorTheme::Light] {
        let (mut app, ctx, _) = fixture(theme);
        let empty = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
        let empty_preview = app.instrument_ui.samplers[0].waveform;
        assert_eq!(empty_preview.size(), Vec2::new(270.0, 168.0));
        let picker = empty.iter().find_map(|shape| match &shape.shape {
            egui::Shape::Text(text) if text.galley.text() == "Choose Sample" => {
                Some(text.pos + text.galley.size() * 0.5)
            }
            _ => None,
        });
        let picker_center = empty_preview.center_bottom() - Vec2::new(0.0, 23.0);
        assert!(picker.is_some_and(|point| point.distance(picker_center) <= 1.0));
        let file = TestWav::new();
        let target = empty_preview.center();
        file_frame(&mut app, &ctx, &file.0, target, true);
        wait(&mut app, &ctx);
        for tempo in [60.0, 120.0, 210.0] {
            for (mode, time_ms, bars) in [
                (daw_core::SamplerMode::Off, 1000.0, 1),
                (daw_core::SamplerMode::Time, 750.0, 1),
                (daw_core::SamplerMode::Bars, 1000.0, 1),
                (daw_core::SamplerMode::Bars, 1000.0, 2),
            ] {
                let sample = app.session.project.tracks[0]
                    .instrument
                    .as_mut()
                    .unwrap()
                    .layers[0]
                    .sampler
                    .as_mut()
                    .unwrap();
                sample.mode = mode;
                sample.time_ms = time_ms;
                sample.bars = bars;
                app.session.project.tempo_bpm = tempo;
                app.dirty = false;
                let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
                let b = &app.instrument_ui.samplers[0];
                assert_eq!(b.waveform.size(), empty_preview.size());
                let body = Rect::from_min_max(
                    b.ruler.left_bottom() + Vec2::new(0.0, clip_paint::COMPACT_HEIGHT),
                    b.waveform.max,
                );
                let waveform_color =
                    theme::clip_colors(app.session.project.tracks[0].color, None).waveform;
                let first_peak = shapes.iter().position(|s| matches!(&s.shape, egui::Shape::LineSegment { points, stroke }
                    if body.contains(points[0]) && body.contains(points[1]) && stroke.color == waveform_color
                )).expect("waveform peak");
                let sample = state(&app);
                let duration = sample
                    .output_frames(app.session.project.sample_rate_hz, tempo)
                    .unwrap();
                let ratio = duration as f64 / (sample.end_frame - sample.start_frame) as f64;
                let timeline = musical_time::Timeline::at_sample_rate(
                    tempo,
                    (f64::from(body.width()) * f64::from(app.session.project.sample_rate_hz)
                        / (sample.input.as_ref().unwrap().length_frames as f64 * ratio))
                        as f32,
                    0.0,
                    app.session.project.sample_rate_hz,
                );
                if mode == daw_core::SamplerMode::Bars {
                    let one_beat = (f64::from(app.session.project.sample_rate_hz) * 60.0
                        / f64::from(tempo))
                    .round() as u64;
                    assert!(
                        (timeline.pixel_at_frame(one_beat) as f32
                            - body.width() / (4.0 * bars as f32))
                            .abs()
                            < 0.01
                    );
                }
                let palette = theme::palette(&ctx);
                for tick in timeline.ticks(body.width()) {
                    let x = body.left() + tick.x;
                    let color = if tick.bar {
                        palette.border
                    } else if tick.whole_beat {
                        palette.grid
                    } else {
                        palette.grid_subdivision
                    };
                    let grid = shapes.iter().position(|s| matches!(&s.shape, egui::Shape::LineSegment { points, stroke }
                    if (points[0].x - x).abs() < 0.01 && (points[1].x - x).abs() < 0.01
                        && (points[0].y - body.top()).abs() < 0.01 && (points[1].y - body.bottom()).abs() < 0.01
                        && stroke.width == 1.0 && stroke.color == color)).expect("sample grid line");
                    assert!(grid < first_peak);
                    if let Some(label) = tick.label.filter(|_| tick.x + 40.0 < body.width()) {
                        assert!(
                            shapes
                                .iter()
                                .any(|s| matches!(&s.shape, egui::Shape::Text(t)
                        if t.galley.text() == label && (t.pos.x - x - 3.0).abs() < 0.01
                            && b.range.contains(t.pos + t.galley.size() * 0.5)))
                        );
                    }
                }
                assert!(!app.dirty && app.job.is_none());
            }
        }
    }
}

#[test]
fn sampler_duration_input_keeps_fixed_width_and_centered_text_in_display_and_editing() {
    for color in [settings::ColorTheme::Dark, settings::ColorTheme::Light] {
        let (mut app, ctx, _) = fixture(color);
        for (mode, time_ms, bars) in [
            (daw_core::SamplerMode::Bars, 1000.0, 1),
            (daw_core::SamplerMode::Bars, 1000.0, 128),
            (daw_core::SamplerMode::Bars, 1000.0, u32::MAX),
            (daw_core::SamplerMode::Time, 1.0, 1),
            (daw_core::SamplerMode::Time, 123.45, 1),
            (daw_core::SamplerMode::Time, 1e12, 1),
        ] {
            let sample = app.session.project.tracks[0]
                .instrument
                .as_mut()
                .unwrap()
                .layers[0]
                .sampler
                .as_mut()
                .unwrap();
            sample.mode = mode;
            sample.time_ms = time_ms;
            sample.bars = bars;
            for editing in [false, true] {
                frame(&mut app, &ctx, vec![]);
                if editing {
                    let center = app.instrument_ui.samplers[0].duration_value.center();
                    click(&mut app, &ctx, center, false);
                }
                let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
                let bounds = &app.instrument_ui.samplers[0];
                let field = bounds.duration;
                assert!(
                    (field.width() - 121.0).abs() < 0.01,
                    "{field:?}, editing {editing}"
                );
                assert!((field.height() - toolbars::CONTROL_HEIGHT).abs() < 0.01);
                assert!((field.height() - bounds.root_group.height()).abs() < 0.01);
                assert!(
                    (bounds.duration_unit.left() - bounds.duration_value.right() - 1.0).abs()
                        < 0.01
                );
                assert!((bounds.duration_unit.width() - 60.0).abs() < 0.01);
                assert!(
                    field.contains_rect(bounds.duration_value)
                        && field.contains_rect(bounds.duration_unit)
                );
                for component in [bounds.root, bounds.sharp, bounds.duration_value] {
                    let text = shapes
                        .iter()
                        .filter_map(|s| match &s.shape {
                            egui::Shape::Text(t) => {
                                let rect = t.galley.rect.translate(t.pos.to_vec2());
                                if rect.intersects(component) && !t.galley.text().is_empty() {
                                    assert!(t.galley.job.sections.iter().all(|s| {
                                        if component == bounds.duration_value {
                                            s.format.font_id.size > 0.0
                                                && s.format.font_id.size <= 11.0
                                        } else {
                                            (s.format.font_id.size - 11.0).abs() < 0.01
                                        }
                                    }));
                                    Some(rect)
                                } else {
                                    None
                                }
                            }
                            _ => None,
                        })
                        .reduce(|a, b| a.union(b))
                        .unwrap();
                    assert!(
                        (text.center().x - component.center().x).abs() <= 1.0,
                        "{text:?}, component {component:?}, editing {editing}"
                    );
                }
                let label = if mode == daw_core::SamplerMode::Bars {
                    "bars"
                } else {
                    "ms"
                };
                assert!(shapes.iter().any(|s| matches!(&s.shape, egui::Shape::Text(t) if t.galley.text() == label && bounds.duration_unit.contains(t.pos + t.galley.size() * 0.5))));
                if editing {
                    key(&mut app, &ctx, egui::Key::Escape, false, false);
                }
            }
            app.dirty = false;
            let saved = state(&app).clone();
            let label = app.instrument_ui.samplers[0].duration_unit.center();
            click(&mut app, &ctx, label, false);
            assert_eq!(state(&app), &saved);
            assert!(!app.dirty && app.job.is_none());
            key(&mut app, &ctx, egui::Key::Escape, false, false);
        }
    }
}

#[test]
fn sampler_gain_modulation_reuses_header_strips_source_picker_marker_and_saved_visibility() {
    for color in [settings::ColorTheme::Dark, settings::ColorTheme::Light] {
        let (mut app, ctx, _) = fixture(color);
        let layer = &mut app.session.project.tracks[0]
            .instrument
            .as_mut()
            .unwrap()
            .layers[0];
        layer.envelopes[0].present = true;
        let source = daw_core::ModulationSourceId {
            layer: layer.id,
            unit: layer.envelopes[0].id,
        };
        frame(&mut app, &ctx, vec![]);
        let panel = app.instrument_ui.samplers[0].panel;
        let toggle = Pos2::new(panel.right() - 13.0, panel.top() + 12.0);
        app.dirty = false;
        click(&mut app, &ctx, toggle, false);
        frame(&mut app, &ctx, vec![]);
        assert!(state(&app).modulation_open && app.dirty);
        assert!((app.instrument_ui.samplers[0].panel.height() - panel.height()).abs() < 0.01);
        let add = Pos2::new(
            app.instrument_ui.samplers[0].panel.right()
                - panels::HEADER_HEIGHT
                - 2.0
                - (icons::COMPACT_BUTTON_SIZE + 20.0) * 0.5,
            panel.center().y,
        );
        click(&mut app, &ctx, add, false);
        assert_eq!(state(&app).modulations.len(), 1);
        let route = state(&app).modulations[0];
        assert_eq!(route.parameter, daw_core::ModulationParameter::SamplerGain);
        assert!(route.source.is_none() && route.amount == 0.0 && route.enabled);
        let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
        let source_picker = shapes
            .iter()
            .find_map(|s| match &s.shape {
                egui::Shape::Text(t) if t.galley.text() == "None" => {
                    Some(Rect::from_min_size(t.pos, t.galley.size()))
                }
                _ => None,
            })
            .unwrap();
        click(&mut app, &ctx, source_picker.center(), false);
        let submenu = super::envelope_units::source_submenu(&mut app, &ctx, "Layer 1");
        let source_option = super::envelope_units::popup_label(&submenu, "Envelope 1");
        click(&mut app, &ctx, source_option, false);
        wait(&mut app, &ctx);
        assert_eq!(state(&app).modulations[0].source, Some(source));
        let s = app.session.project.tracks[0]
            .instrument
            .as_mut()
            .unwrap()
            .layers[0]
            .sampler
            .as_mut()
            .unwrap();
        s.modulations[0].amount = -12.0;
        s.modulation_open = false;
        frame(&mut app, &ctx, vec![]);
        app.dirty = false;
        let gain = app.instrument_ui.samplers[0].gain;
        let marker = knobs::modulation_marker_rect(gain);
        let base = state(&app).gain_db;
        click(&mut app, &ctx, marker.center(), false);
        frame(&mut app, &ctx, vec![]);
        assert!(state(&app).modulation_open && app.dirty);
        assert_eq!(state(&app).gain_db, base);
        assert!(app.component_drag.is_none());
        let saved = serde_json::to_vec(&app.session.project).unwrap();
        let reopened: daw_core::Project = serde_json::from_slice(&saved).unwrap();
        reopened.validate().unwrap();
        assert_eq!(
            reopened.tracks[0].instrument,
            app.session.project.tracks[0].instrument
        );
        for compact in [false, true] {
            for collapsed in [false, true] {
                let layer = &mut app.session.project.tracks[0]
                    .instrument
                    .as_mut()
                    .unwrap()
                    .layers[0];
                layer.collapsed = compact;
                layer.sampler.as_mut().unwrap().collapsed = collapsed;
                frame(&mut app, &ctx, vec![]);
                let bounds = &app.instrument_ui.samplers[0];
                assert_eq!(bounds.gain.is_positive(), !compact && !collapsed);
                assert_eq!(bounds.controls.is_positive(), !collapsed);
            }
        }
    }
}

#[test]
fn granulizer_catalog_layout_controls_and_source_conflicts_use_shared_sample_shell() {
    for theme in [settings::ColorTheme::Dark, settings::ColorTheme::Light] {
        let mut app = DawUi::default();
        let track = app.session.project.add_midi_track().unwrap();
        app.selected_track = Some(track);
        let layer = app.session.project.tracks[0]
            .instrument
            .as_ref()
            .unwrap()
            .layers[0]
            .id;
        let ctx = context();
        app.set_settings(
            &ctx,
            settings::AppSettings {
                theme,
                ..Default::default()
            },
        );
        app.set_view_mode(ViewMode::Instrument, &ctx);
        frame(&mut app, &ctx, vec![]);
        add_component(&mut app, &ctx, layer, 6);
        assert!(state(&app).granulizer.is_some());
        assert_eq!(state(&app).trigger, daw_core::SamplerTrigger::Gate);
        let bounds = &app.instrument_ui.samplers[0];
        assert!(bounds.grains.iter().all(Rect::is_positive));
        assert!(bounds.loop_toggle.is_positive());
        assert_eq!(bounds.duration, Rect::NOTHING);
        assert!(bounds.grains[0].left() > bounds.waveform.right());
        assert!(bounds.grains[2].left() > bounds.grains[0].right());
        assert!(bounds.grains[5].left() > bounds.grains[2].right());
        assert!(bounds.gain.left() > bounds.grains[5].right());
        let size = bounds.grains[0].center();
        let toggle = bounds.loop_toggle.center();
        click(&mut app, &ctx, size, false);
        key(&mut app, &ctx, egui::Key::ArrowUp, false, false);
        assert!(state(&app).granulizer.unwrap().size_ms > 80.0);
        click(&mut app, &ctx, toggle, false);
        assert!(!state(&app).granulizer.unwrap().looping);
        let original = state(&app).clone();
        let mut instrument = app.session.project.tracks[0].instrument.clone().unwrap();
        crate::instrument_catalog::add_components(
            &mut instrument,
            layer,
            &["daw.sampler", "daw.oscillator"],
        );
        assert_eq!(instrument.layers[0].sampler.as_ref().unwrap(), &original);
        assert!(instrument.layers[0].oscillators.is_empty());
        let main = instrument.main.id;
        crate::instrument_catalog::add_components(&mut instrument, main, &["daw.granulizer"]);
        assert!(instrument.main.visible_components().is_empty());
    }
}

#[test]
fn sample_preview_uses_presentation_color_for_midi_and_nested_sources() {
    for nested in [false, true] {
        for granular in [false, true] {
            let mut app = DawUi::default();
            let parent = if nested {
                app.session.project.add_beat_track().unwrap()
            } else {
                app.session.project.add_midi_track().unwrap()
            };
            let owner = if nested {
                let row = daw_core::BeatSubtrack::new("Colored".into());
                let owner = row.id;
                app.session
                    .project
                    .edit(Edit::Beat {
                        track_id: parent,
                        edit: daw_core::BeatEdit::Add {
                            subtrack: Box::new(row),
                            index: 0,
                        },
                    })
                    .unwrap();
                owner
            } else {
                parent
            };
            app.session.project.tracks[0].color = daw_core::DEFAULT_TRACK_COLORS[3];
            let mut presentation = app.session.project.instrument_track(owner).unwrap();
            let colors = theme::clip_colors(presentation.color, None);
            assert_ne!(
                colors.body,
                theme::clip_colors(daw_core::DEFAULT_TRACK_COLOR, None).body
            );
            // Paint-only input: decoding is not needed to verify the shared header/body colors.
            let sampler = daw_core::SamplerSettings {
                input: Some(daw_core::SamplerInput {
                    reversed: false,
                    asset_id: Id::new_v4(),
                    name: "Color preview".into(),
                    source_offset_frame: 0,
                    length_frames: 48000,
                    repeat: None,
                    stretch: None,
                }),
                end_frame: 48000,
                granulizer: granular.then(Default::default),
                ..Default::default()
            };
            let layer = &mut presentation.instrument.as_mut().unwrap().layers[0];
            layer.oscillators.clear();
            layer.sampler = Some(sampler);
            app.selected_track = Some(parent);
            app.view_mode = ViewMode::Instrument;
            app.instrument_subview = crate::instrument_workspace::InstrumentSubview::Layer;
            if nested {
                app.navigate_beat_owner(parent, Some(owner), false);
            }
            let ctx = context();
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1800.0, 900.0))),
                    ..Default::default()
                },
                |ui| app.instrument_body(ui, presentation.clone(), false),
            );
            let wave = app.instrument_ui.samplers[0].waveform;
            let header = Rect::from_min_max(
                wave.min + Vec2::new(0.0, 38.0),
                Pos2::new(wave.right(), wave.top() + 60.0),
            );
            let body = Rect::from_min_max(header.left_bottom(), wave.max);
            for (rect, color) in [(header, colors.header), (body, colors.body)] {
                assert!(output.shapes.iter().any(|shape| matches!(&shape.shape, egui::Shape::Rect(paint) if paint.rect == rect && paint.fill == color)), "nested={nested}, granular={granular}, rect={rect:?}");
            }
            output.textures_delta.clear();
        }
    }
}

#[test]
fn catalog_source_additions_replace_sources_but_append_oscillator_strips() {
    let (mut app, ctx, layer) = fixture(settings::ColorTheme::Dark);
    let track = app.selected_track.unwrap();
    let effect = daw_core::EffectInstance::drive();
    let effect_id = effect.id;
    let row = &mut app
        .session
        .project
        .instrument_settings_mut(track)
        .unwrap()
        .layers[0];
    row.effects.push(effect);
    row.gain_db = -3.0;
    row.amplitude.present = true;
    add_component(&mut app, &ctx, layer, 0);
    let settings = app.session.project.instrument_settings(track).unwrap();
    assert!(settings.layers[0].sampler.is_none());
    let first = settings.layers[0].oscillators[0].id;
    add_component(&mut app, &ctx, layer, 0);
    let settings = app.session.project.instrument_settings(track).unwrap();
    assert_eq!(settings.layers[0].oscillators.len(), 2);
    assert_eq!(settings.layers[0].oscillators[0].id, first);
    add_component(&mut app, &ctx, layer, 6);
    assert!(state(&app).granulizer.is_some());
    assert!(
        app.session
            .project
            .instrument_settings(track)
            .unwrap()
            .layers[0]
            .oscillators
            .is_empty()
    );
    add_component(&mut app, &ctx, layer, 5);
    assert!(state(&app).granulizer.is_none());
    let row = &app
        .session
        .project
        .instrument_settings(track)
        .unwrap()
        .layers[0];
    assert_eq!(row.effects[0].id, effect_id);
    assert_eq!(row.gain_db, -3.0);
    assert!(row.amplitude.present);
    app.session.project.validate().unwrap();
}

#[test]
fn layer_file_targets_install_sampler_for_midi_and_beat_sources_atomically() {
    for nested in [false, true] {
        for source in 0..4 {
            let mut app = DawUi::default();
            let parent = if nested {
                app.session.project.add_beat_track().unwrap()
            } else {
                app.session.project.add_midi_track().unwrap()
            };
            let owner = if nested {
                let row = daw_core::BeatSubtrack::new("Subtrack".into());
                let id = row.id;
                app.session
                    .project
                    .edit(Edit::Beat {
                        track_id: parent,
                        edit: daw_core::BeatEdit::Add {
                            subtrack: Box::new(row),
                            index: 0,
                        },
                    })
                    .unwrap();
                id
            } else {
                parent
            };
            let layer = &mut app
                .session
                .project
                .instrument_settings_mut(owner)
                .unwrap()
                .layers[0];
            layer.clear_sources();
            match source {
                1 => layer.oscillators.push(Default::default()),
                2 => layer.sampler = Some(Default::default()),
                3 => layer.sampler = Some(daw_core::SamplerSettings::granular()),
                _ => {}
            }
            let layer_id = layer.id;
            app.select_track(parent, false);
            app.view_mode = ViewMode::Instrument;
            app.instrument_subview = crate::instrument_workspace::InstrumentSubview::Layer;
            if nested {
                app.navigate_beat_owner(parent, Some(owner), false);
            }
            let ctx = context();
            frame(&mut app, &ctx, vec![]);
            let rect = app
                .instrument_ui
                .source_drop_rows
                .iter()
                .find(|(id, _)| *id == layer_id)
                .unwrap()
                .1;
            assert_eq!(
                app.sampler_drop_target(rect.center()),
                Some((owner, layer_id))
            );
            let file = TestWav::new();
            app.load_layer_sampler_file((owner, layer_id), file.0.clone());
            wait(&mut app, &ctx);
            let layer = &app
                .session
                .project
                .instrument_settings(owner)
                .unwrap()
                .layers[0];
            assert_eq!(layer.id, layer_id);
            assert!(layer.oscillators.is_empty());
            let sampler = layer.sampler.as_ref().unwrap();
            assert!(sampler.granulizer.is_none() && sampler.input.is_some());
            app.session.project.validate().unwrap();
            let before = app.session.project.clone();
            app.load_layer_sampler_file((owner, layer_id), file.0.with_extension("missing"));
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
            while app.job.is_some() {
                assert!(std::time::Instant::now() < deadline);
                app.poll();
                std::thread::yield_now();
            }
            assert!(app.error.is_some());
            assert_eq!(app.session.project, before);
        }
    }
}

#[test]
fn empty_sampler_controls_match_loaded_preview_geometry() {
    for theme in [settings::ColorTheme::Dark, settings::ColorTheme::Light] {
        for mode in [
            daw_core::SamplerMode::Off,
            daw_core::SamplerMode::Time,
            daw_core::SamplerMode::Bars,
        ] {
            let (mut app, ctx, layer) = fixture(theme);
            app.session.project.tracks[0]
                .instrument
                .as_mut()
                .unwrap()
                .layers[0]
                .sampler
                .as_mut()
                .unwrap()
                .mode = mode;
            frame(&mut app, &ctx, vec![]);
            let b = &app.instrument_ui.samplers[0];
            let origin = b.waveform.min.to_vec2();
            let empty = [b.root_group, b.duration, b.duration_unit, b.trigger]
                .map(|r| r.translate(-origin));
            assert!(
                (b.root_group.top() - b.waveform.bottom() - f32::from(theme::TOOLBAR_PADDING))
                    .abs()
                    < 0.01
            );
            assert!((b.trigger.center().y - b.root_group.center().y).abs() < 0.01);
            let file = TestWav::new();
            let track = app.selected_track.unwrap();
            app.session = app
                .session
                .with_sampler_file(track, layer, &file.0)
                .unwrap();
            frame(&mut app, &ctx, vec![]);
            let b = &app.instrument_ui.samplers[0];
            let origin = b.waveform.min.to_vec2();
            let loaded = [b.root_group, b.duration, b.duration_unit, b.trigger]
                .map(|r| r.translate(-origin));
            assert_eq!(empty, loaded, "mode={mode:?}");
        }
    }
}

#[test]
fn audio_file_drops_on_sample_units_keep_sampler_or_granulizer_settings() {
    for nested in [false, true] {
        for granular in [false, true] {
            let mut app = DawUi::default();
            let parent = if nested {
                app.session.project.add_beat_track().unwrap()
            } else {
                app.session.project.add_midi_track().unwrap()
            };
            let owner = if nested {
                let row = daw_core::BeatSubtrack::new("Sample source".into());
                let id = row.id;
                app.session
                    .project
                    .edit(Edit::Beat {
                        track_id: parent,
                        edit: daw_core::BeatEdit::Add {
                            subtrack: Box::new(row),
                            index: 0,
                        },
                    })
                    .unwrap();
                id
            } else {
                parent
            };
            let layer = &mut app
                .session
                .project
                .instrument_settings_mut(owner)
                .unwrap()
                .layers[0];
            let layer_id = layer.id;
            layer.clear_sources();
            layer.envelopes[0].present = true;
            let mut source = if granular {
                daw_core::SamplerSettings::granular()
            } else {
                Default::default()
            };
            source.root_note = 48;
            source.gain_db = -7.0;
            if let Some(grains) = &mut source.granulizer {
                grains.size_ms = 125.0;
                grains.speed = -0.5;
                grains.seed = 91;
            }
            let mut route = daw_core::Modulation::new(daw_core::ModulationParameter::SamplerGain);
            route.source = Some(daw_core::ModulationSourceId {
                layer: layer_id,
                unit: layer.envelopes[0].id,
            });
            route.amount = 3.0;
            source.modulations.push(route);
            layer.sampler = Some(source.clone());
            app.select_track(parent, false);
            app.view_mode = ViewMode::Instrument;
            app.instrument_subview = crate::instrument_workspace::InstrumentSubview::Layer;
            if nested {
                app.navigate_beat_owner(parent, Some(owner), false);
            }
            let ctx = context();
            frame(&mut app, &ctx, vec![]);
            frame(&mut app, &ctx, vec![]);
            let first = TestWav::new();
            let second = TestWav::new_frames(24000);
            let mut loaded = None;
            for (index, file) in [&first, &second].into_iter().enumerate() {
                let bounds = app
                    .instrument_ui
                    .samplers
                    .iter()
                    .find(|b| b.track == owner && b.layer == layer_id)
                    .unwrap();
                let point = if index == 0 {
                    bounds.panel.center()
                } else {
                    bounds.panel.min + Vec2::new(50.0, 12.0)
                };
                assert_eq!(app.sampler_unit_drop_target(point), Some((owner, layer_id)));
                file_frame(&mut app, &ctx, &file.0, point, true);
                wait(&mut app, &ctx);
                let layer = &app
                    .session
                    .project
                    .instrument_settings(owner)
                    .unwrap()
                    .layers[0];
                assert_eq!(layer.id, layer_id);
                let actual = layer.sampler.as_ref().unwrap();
                assert_eq!(actual.granulizer.is_some(), granular);
                let mut expected = source.clone();
                expected.input = actual.input.clone();
                expected.end_frame = if index == 0 { 48000 } else { 24000 };
                assert_eq!(*actual, expected);
                assert_eq!(
                    actual.input.as_ref().unwrap().name,
                    file.0.file_name().unwrap().to_str().unwrap()
                );
                assert!(app.session.sampler_audio.contains_key(&source.id));
                app.session.project.validate().unwrap();
                if index == 0 {
                    loaded = Some(app.session.project.clone());
                }
            }
            app.perform_history_action(HistoryAction::Undo, &ctx);
            assert_eq!(app.session.project, loaded.unwrap());
        }
    }
}
