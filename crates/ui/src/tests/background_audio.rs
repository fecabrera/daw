use super::*;

fn pending_sampler() -> (DawUi, TestWav, Id) {
    let mut app = DawUi::default();
    let track = app.session.project.add_midi_track().unwrap();
    let layer = &mut app.session.project.tracks[0]
        .instrument
        .as_mut()
        .unwrap()
        .layers[0];
    layer.oscillators.clear();
    layer.sampler = Some(Default::default());
    let layer = layer.id;
    let file = TestWav::new();
    app.session = app
        .session
        .with_sampler_file(track, layer, &file.0)
        .unwrap();
    let clip = app.session.project.add_midi_pattern(track, 0).unwrap();
    app.ensure_history();
    (app, file, clip)
}

pub(super) fn tempo_preparation_fixture() -> (DawUi, TestWav) {
    let (mut app, file, _) = pending_sampler();
    let sampler = app.session.project.tracks[0]
        .instrument
        .as_mut()
        .unwrap()
        .layers[0]
        .sampler
        .as_mut()
        .unwrap();
    sampler.mode = daw_core::SamplerMode::Bars;
    sampler.bars = 1;
    app.session.prepare_stretches().unwrap();
    app.arrangement.collapsed = false;
    (app, file)
}

#[test]
fn tempo_edits_keep_the_candidate_visible_until_audio_preparation_is_acknowledged() {
    let (mut app, _file) = tempo_preparation_fixture();
    let ctx = context();
    let id = Id::new_v4();
    for bpm in [Some(90.0), Some(100.0), None] {
        let before = app.session.project.clone();
        let mut events = before.tempo_events();
        events.retain(|event| event.id != id);
        if let Some(bpm) = bpm {
            events.push(daw_core::TempoEvent {
                id,
                start_frame: 48_000,
                bpm,
            });
        }
        if bpm.is_none() {
            // Exercise preparation even when all required BPM variants were cached.
            app.session.sampler_audio.clear();
        }
        let command = Edit::SetTempoEvents { events };
        let expected = before.edited(command.clone()).unwrap().tempo_events();
        app.edit(command);
        let worker = app.job.take().unwrap_or_else(|| {
            panic!("Tempo edit must prepare audio for {bpm:?}: {:?}", app.error)
        });
        let (hold, pending) = mpsc::channel();
        app.job = Some(pending);
        let drawn = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
        assert_eq!(app.session.project, before);
        assert_eq!(
            app.arrangement.pending_tempo_points.as_deref(),
            Some(expected.as_slice())
        );
        let has_label = |bpm| {
            drawn.iter().any(|shape| {
            matches!(&shape.shape, egui::Shape::Text(text) if text.galley.text() == format!("{bpm} BPM"))
        })
        };
        if let Some(bpm) = bpm {
            assert!(has_label(bpm));
        }
        if let Some(previous) = before.tempo_events().iter().find(|event| event.id == id) {
            assert!(!has_label(previous.bpm));
        }
        app.job = Some(worker);
        drop(hold);
        let deadline = std::time::Instant::now() + Duration::from_secs(30);
        while app.job.is_some() {
            assert!(
                std::time::Instant::now() < deadline,
                "Tempo preparation did not finish"
            );
            app.poll();
            std::thread::yield_now();
        }
        assert_eq!(app.session.project.tempo_events(), expected);
        assert!(app.arrangement.pending_tempo_points.is_none());
    }
}

#[test]
fn rejected_audio_preparation_restores_the_confirmed_tempo_curve() {
    let (mut app, _file) = tempo_preparation_fixture();
    let before = app.session.project.clone();
    let mut events = before.tempo_events();
    events.push(daw_core::TempoEvent {
        id: Id::new_v4(),
        start_frame: 48_000,
        bpm: 90.0,
    });
    app.edit(Edit::SetTempoEvents { events });
    let worker = app.job.take().expect("Tempo edit must prepare audio");
    assert_eq!(
        app.arrangement.pending_tempo_points.as_ref().unwrap().len(),
        2
    );
    worker
        .recv_timeout(Duration::from_secs(30))
        .unwrap()
        .unwrap();
    let (reply, receiver) = mpsc::channel();
    reply
        .send(Err("The fixture rejected the prepared Tempo edit".into()))
        .unwrap();
    app.job = Some(receiver);
    app.poll();
    assert_eq!(app.session.project, before);
    assert!(app.arrangement.pending_tempo_points.is_none());
    assert!(app.error.is_some());
}
fn pitch_edit(app: &mut DawUi, clip: Id, pitch: u8) {
    app.edit(Edit::ReplaceMidiPattern {
        clip_id: clip,
        pattern: daw_core::MidiPattern {
            length_ticks: 3840,
            notes: vec![daw_core::MidiNote {
                id: Id::new_v4(),
                start_tick: 0,
                length_ticks: 960,
                pitch,
                velocity: 100,
            }],
        },
    });
}
fn wait_audio(app: &mut DawUi) {
    let deadline = std::time::Instant::now() + Duration::from_secs(30);
    while app.background_media.running {
        assert!(
            std::time::Instant::now() < deadline,
            "{:?}",
            app.background_media.error
        );
        app.poll();
        std::thread::yield_now();
    }
    assert!(app.media_ready(), "{:?}", app.background_media.error);
}

#[test]
fn media_worker_installation_wakes_the_existing_root_before_the_next_pass() {
    let ctx = egui::Context::default();
    let mut app = DawUi::default();
    app.bind_root(&ctx);
    for _ in 0..3 {
        ctx.run_ui(egui::RawInput::default(), |_| {})
            .textures_delta
            .clear();
    }

    let (sender, receiver) = mpsc::channel();
    let ui_thread = std::thread::current().id();
    ctx.set_request_repaint_callback(move |request| {
        if std::thread::current().id() != ui_thread {
            let _ = sender.send(request.viewport_id);
        }
    });
    app.queue_background_media();
    assert_eq!(
        receiver.recv_timeout(Duration::from_secs(30)).unwrap(),
        egui::ViewportId::ROOT,
    );
    wait_audio(&mut app);
}

#[test]
fn stretch_upgrade_opens_a_native_notice_after_preparation_and_other_prompts() {
    struct Folder(std::path::PathBuf);
    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    let folder = Folder(std::env::temp_dir().join(format!("daw-upgrade-notice-{}", Id::new_v4())));
    let file = TestWav::new_frames(4096);
    let mut session = Session::default();
    session.import(&file.0, None, 0).unwrap();
    session.project.stretch_engine = daw_core::StretchEngine::INTEGRATED;
    session.project.tracks[0].clips[0].stretch = daw_core::ClipStretch::new(17, 20);
    session.prepare_stretches().unwrap();
    session.save(&folder.0).unwrap();
    let manifest = folder.0.join("project.json");
    let mut saved: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&manifest).unwrap()).unwrap();
    saved["stretch_engine"]["revision"] = serde_json::json!(4);
    let original = serde_json::to_vec(&saved).unwrap();
    std::fs::write(&manifest, &original).unwrap();

    let mut app = DawUi::default();
    app.enable_native_windows();
    let (tx, rx) = mpsc::channel();
    app.job = Some(rx);
    tx.send(Ok(Job::Document(
        Session::open_document(&folder.0).unwrap(),
    )))
    .unwrap();
    app.poll();
    assert!(!app.media_ready());
    assert!(app.desktop_window().is_none());
    assert!(app.notices.is_empty());

    app.perform_file_action(FileAction::Export);
    let export = app.desktop_window().unwrap();
    wait_audio(&mut app);
    assert_eq!(app.desktop_window(), Some(export));
    assert!(
        app.session
            .audio_for_clip(&app.session.project.tracks[0].clips[0])
            .is_some()
    );
    app.close_desktop_window(export);
    app.poll();
    let upgrade = app.desktop_window().unwrap();
    assert_eq!(upgrade.title(), "Time stretch upgrade");
    assert!(!app.edit_environment_available());
    assert!(app.notices.is_empty());

    let root = context();
    let child = context();
    let mut output = child.run_ui(egui::RawInput::default(), |ui| {
        app.show_desktop_window(upgrade, &root, ui);
    });
    output.textures_delta.clear();
    assert!(output.shapes.iter().any(|shape| matches!(&shape.shape,
        egui::Shape::Text(text)
            if text.galley.text().contains("upgraded from revision 4 to 8")
                && text.galley.text().contains("Save to retain the new revision.")
    )));
    app.close_desktop_window(upgrade);
    app.poll();
    assert!(app.desktop_window().is_none());
    assert!(app.edit_environment_available());
    assert!(!app.dirty);
    assert_eq!(std::fs::read(&manifest).unwrap(), original);
}
#[test]
fn rapid_midi_edits_publish_only_latest_audio_and_keep_history_and_selection() {
    let (mut app, _file, clip) = pending_sampler();
    pitch_edit(&mut app, clip, 64);
    pitch_edit(&mut app, clip, 67);
    assert!(app.job.is_none() && app.background_media.required && app.dirty);
    app.select_clip(clip, app.session.project.tracks[0].id, false);
    let before = app.session.project.clone();
    let revision = app.change_revision;
    wait_audio(&mut app);
    assert_eq!(app.session.project, before);
    assert_eq!(app.change_revision, revision);
    assert_eq!(app.selected_clip, Some(clip));
    let bank = app.session.sampler_audio.values().next().unwrap();
    assert_eq!(
        bank.variants().map(|(pitch, _)| pitch).collect::<Vec<_>>(),
        [0, 7]
    );
    let history = app.history.as_mut().unwrap();
    let previous = history.undo(&app.session).unwrap();
    assert_eq!(
        previous
            .project
            .assets
            .iter()
            .find_map(|a| a.midi_pattern.as_ref().filter(|p| !p.notes.is_empty()))
            .unwrap()
            .notes[0]
            .pitch,
        64
    );
}

#[test]
fn deleting_a_selected_clip_during_preparation_prunes_selection_before_and_after_completion() {
    for keep_survivor in [false, true] {
        let (mut app, _file, first) = pending_sampler();
        let track = app.session.project.tracks[0].id;
        let second = app
            .session
            .project
            .add_midi_pattern(track, 100_000)
            .unwrap();
        app.history = None;
        app.ensure_history();
        pitch_edit(&mut app, first, 64);
        app.background_media.worker.as_ref().unwrap().cancel();
        app.background_media.running = false;
        app.select_clip(second, track, false);
        if keep_survivor {
            app.select_clip(first, track, true);
        }
        app.edit(Edit::DeleteClip(second));
        assert!(
            app.session.project.tracks[0]
                .clips
                .iter()
                .all(|clip| clip.id != second)
        );
        let expected = keep_survivor.then_some(first);
        assert_eq!(app.selected_clip, expected);
        assert_eq!(app.selected_clips, expected.into_iter().collect());
        wait_audio(&mut app);
        assert_eq!(app.selected_clip, expected);
        assert_eq!(app.selected_clips, expected.into_iter().collect());
        if !keep_survivor {
            // Shift-selection cannot carry the deleted primary into the group.
            app.select_clip(first, track, true);
            assert_eq!(app.selected_clip, Some(first));
            assert_eq!(app.selected_clips, HashSet::from([first]));
            app.selected_clip = None;
            app.selected_clips.clear();
            let ctx = context();
            frame(&mut app, &ctx, vec![]);
            // Escape now clears the track in one step, with no invisible clip.
            frame(
                &mut app,
                &ctx,
                vec![egui::Event::Key {
                    key: egui::Key::Escape,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                }],
            );
            assert!(app.selected_track.is_none());
            assert!(app.selected_tracks.is_empty());
        }
    }
}
#[test]
fn failed_audio_keeps_edits_dirty_and_undo_remains_available() {
    let (mut app, _file, clip) = pending_sampler();
    let before = app.session.project.clone();
    pitch_edit(&mut app, clip, 65);
    app.background_media.worker.as_ref().unwrap().cancel();
    let edited = app.session.project.clone();
    app.finish_background_media(Err(daw_project::Error("Injected failure".into())));
    assert_eq!(app.session.project, edited);
    assert!(app.dirty && app.background_media.required);
    assert!(app.error.is_none());
    let ctx = context();
    frame(&mut app, &ctx, vec![]);
    assert!(app.history_action_enabled(HistoryAction::Undo, &ctx));
    app.perform_history_action(HistoryAction::Undo, &ctx);
    assert_eq!(app.session.project.tracks, before.tracks);
    assert!(!app.reconcile_background_media());
    assert!(app.media_ready());
}
#[test]
fn save_records_pending_editor_revision_without_waiting_for_audio() {
    let (mut app, _file, clip) = pending_sampler();
    let folder = std::env::temp_dir().join(format!("daw-pending-save-{}", Id::new_v4()));
    app.session.save(&folder).unwrap();
    app.session.folder = Some(folder.clone());
    pitch_edit(&mut app, clip, 69);
    app.background_media.worker.as_ref().unwrap().cancel();
    app.background_media.running = false;
    app.save_snapshot(folder.clone());
    let deadline = std::time::Instant::now() + Duration::from_secs(15);
    while app.regular_save.is_some() {
        assert!(std::time::Instant::now() < deadline);
        app.poll_regular_save();
        std::thread::yield_now();
    }
    let saved = daw_project::inspect_project(&folder).unwrap();
    assert_eq!(saved.tracks, app.session.project.tracks);
    assert!(
        saved
            .assets
            .iter()
            .filter(|asset| asset.midi_pattern.is_some())
            .eq(app
                .session
                .project
                .assets
                .iter()
                .filter(|asset| asset.midi_pattern.is_some()))
    );
    assert!(app.background_media.required && !app.dirty);
    assert!(app.file_action_enabled(FileAction::Save));
    assert!(!app.file_action_enabled(FileAction::CollectSources));
    std::fs::remove_dir_all(folder).unwrap();
}
#[test]
fn loading_editor_is_interactive_but_play_and_source_operations_are_guarded() {
    let (mut app, _file, _) = pending_sampler();
    app.background_media.loading = true;
    app.background_media.required = true;
    assert!(app.editing_enabled());
    assert!(!app.media_ready());
    assert!(!app.file_action_enabled(FileAction::Import));
    assert!(!app.project_settings_enabled());
    app.play();
    assert!(app.output.is_none());
    let ctx = context();
    frame(&mut app, &ctx, vec![]);
    assert!(app.job.is_none());
    app.reset_background_media();
    assert!(app.media_ready());
}

#[test]
fn export_prepares_the_pending_snapshot_instead_of_rendering_the_previous_bank() {
    let (mut app, _file, clip) = pending_sampler();
    pitch_edit(&mut app, clip, 69);
    app.background_media.worker.as_ref().unwrap().cancel();
    app.background_media.running = false;
    let root = std::env::temp_dir().join(format!("daw-pending-export-{}", Id::new_v4()));
    std::fs::create_dir_all(&root).unwrap();
    let mut reference = app.session.clone();
    reference
        .prepare_project_audio(&|| false, &|_, _| {})
        .unwrap();
    reference.export(&root.join("expected.wav"), false).unwrap();
    app.export(
        root.join("actual.wav"),
        false,
        app.export_request(ExportSettings::default()),
    );
    let deadline = std::time::Instant::now() + Duration::from_secs(30);
    while app.job.is_some() {
        assert!(std::time::Instant::now() < deadline);
        app.poll();
        std::thread::yield_now();
    }
    assert!(app.error.is_none(), "{:?}", app.error);
    assert_eq!(
        std::fs::read(root.join("actual.wav")).unwrap(),
        std::fs::read(root.join("expected.wav")).unwrap()
    );
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn undo_and_redo_after_loading_time_midi_edit_restore_audible_audio() {
    let (mut app, _file, clip) = pending_sampler();
    pitch_edit(&mut app, clip, 60);
    wait_audio(&mut app);
    let folder = std::env::temp_dir().join(format!("daw-loading-history-{}", Id::new_v4()));
    app.session.save(&folder).unwrap();
    app.reset_background_media();
    app.session = Session::open_document(&folder)
        .unwrap()
        .into_editor_session();
    app.history = None;
    app.ensure_history();
    app.background_media.loading = true;
    app.background_media.required = true;
    pitch_edit(&mut app, clip, 64);
    wait_audio(&mut app);

    let ctx = context();
    frame(&mut app, &ctx, vec![]);
    for (action, expected_pitch) in [(HistoryAction::Undo, 60), (HistoryAction::Redo, 64)] {
        assert!(app.history_action_enabled(action, &ctx));
        app.perform_history_action(action, &ctx);
        assert!(!app.media_ready() || !app.session.audio.is_empty());
        frame(&mut app, &ctx, vec![]);
        assert!(!app.media_ready() || !app.session.audio.is_empty());
        let revision = app.change_revision;
        wait_audio(&mut app);
        assert_eq!(app.change_revision, revision);
        let asset_id = app.session.project.tracks[0].clips[0].asset_id;
        let pattern = app
            .session
            .project
            .assets
            .iter()
            .find(|asset| asset.id == asset_id)
            .unwrap()
            .midi_pattern
            .as_ref()
            .unwrap();
        assert_eq!(pattern.notes[0].pitch, expected_pitch);
        let mut output = [[0.0; 2]; 4096];
        daw_engine::Renderer::new(app.session.plan()).render_offline(&mut output);
        assert!(output.iter().flatten().any(|sample| *sample != 0.0));
    }
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn pending_midi_guards_audio_and_mixed_transpose_without_changing_history() {
    let (mut app, file, midi_clip) = pending_sampler();
    let audio_clip = app.session.import(&file.0, None, 0).unwrap();
    app.history = None;
    app.ensure_history();
    pitch_edit(&mut app, midi_clip, 65);

    // Running, paused and failed preparation all retain the same audio edit guard.
    for state in 0..3 {
        if state == 1 {
            app.background_media.worker.as_ref().unwrap().cancel();
            app.background_media.running = false;
        } else if state == 2 {
            app.finish_background_media(Err(daw_project::Error("Injected failure".into())));
        }
        for selection in [vec![audio_clip], vec![audio_clip, midi_clip]] {
            let before = app.session.project.clone();
            let revision = app.change_revision;
            app.edit(Edit::Batch(
                selection
                    .into_iter()
                    .map(|clip_id| Edit::SetClipTranspose {
                        clip_id,
                        transpose: 7,
                    })
                    .collect(),
            ));
            assert_eq!(app.session.project, before);
            assert_eq!(app.change_revision, revision);
            assert!(app.job.is_none());
            assert!(app.background_media.required);
        }
    }

    // Metadata edits stay available and retain the pending MIDI revision.
    let track = &app.session.project.tracks[0];
    let layer = track.instrument.as_ref().unwrap().layers[0].id;
    app.edit(Edit::SetLayerEffects {
        track_id: track.id,
        layer_id: layer,
        effects: vec![daw_core::EffectInstance::drive()],
        compact: false,
    });
    assert_eq!(
        app.session.project.tracks[0]
            .instrument
            .as_ref()
            .unwrap()
            .layers[0]
            .effects
            .len(),
        1
    );
    app.edit(Edit::SetClipGain {
        clip_id: audio_clip,
        gain_db: -6.0,
    });
    app.edit(Edit::SetClipName {
        clip_id: audio_clip,
        name: "Renamed".into(),
    });
    let ctx = context();
    frame(&mut app, &ctx, vec![]);
    app.perform_history_action(HistoryAction::Undo, &ctx);
    assert_ne!(
        app.session.project.tracks.last().unwrap().clips[0].name,
        "Renamed"
    );
    app.perform_history_action(HistoryAction::Redo, &ctx);
    assert_eq!(
        app.session.project.tracks.last().unwrap().clips[0].name,
        "Renamed"
    );
    wait_audio(&mut app);

    // Once ready, the entire audio/MIDI selection follows the staged transaction.
    let before = app.session.project.clone();
    app.edit(Edit::Batch(
        [audio_clip, midi_clip]
            .into_iter()
            .map(|clip_id| Edit::SetClipTranspose {
                clip_id,
                transpose: 7,
            })
            .collect(),
    ));
    assert!(app.job.is_some());
    assert_eq!(app.session.project, before);
    let deadline = std::time::Instant::now() + Duration::from_secs(30);
    while app.job.is_some() {
        assert!(std::time::Instant::now() < deadline);
        app.poll();
        std::thread::yield_now();
    }
    assert!(app.error.is_none(), "{:?}", app.error);
    for clip_id in [audio_clip, midi_clip] {
        assert_eq!(
            app.session
                .project
                .tracks
                .iter()
                .flat_map(|track| &track.clips)
                .find(|clip| clip.id == clip_id)
                .unwrap()
                .transpose,
            7
        );
    }
}

#[test]
fn pending_audio_transpose_control_is_disabled_but_gain_remains_editable() {
    for editor in [false, true] {
        let (mut app, file, midi_clip) = pending_sampler();
        let audio_clip = app.session.import(&file.0, None, 0).unwrap();
        let track = app.session.project.tracks.last().unwrap().id;
        let ctx = context();
        app.select_clip(audio_clip, track, false);
        if editor {
            app.open_overview_fixture(audio_clip, track, &ctx);
        } else {
            app.clip_settings_visible = true;
        }
        pitch_edit(&mut app, midi_clip, 65);
        app.background_media.worker.as_ref().unwrap().cancel();
        app.background_media.running = false;
        frame(&mut app, &ctx, vec![]);
        for (bounds, editable) in [
            (app.effects_bounds.clip_transpose, false),
            (app.effects_bounds.clip_gain, true),
        ] {
            assert!(bounds.is_positive());
            let point = bounds.center();
            for _ in 0..2 {
                frame(
                    &mut app,
                    &ctx,
                    vec![egui::Event::PointerMoved(point), button(point, true)],
                );
                frame(&mut app, &ctx, vec![button(point, false)]);
            }
            assert_eq!(app.clip_settings_draft.is_some(), editable);
        }
        assert!(app.job.is_none());
        assert!(app.background_media.required);
    }
}

#[test]
fn pending_modifier_stretches_preserve_project_history_and_selection_in_both_views() {
    for editor in [false, true] {
        for mixed in [false, true] {
            for state in 0..3 {
                let mut app = DawUi::default();
                let file = TestWav::new();
                let audio_clip = app.session.import(&file.0, None, 0).unwrap();
                let audio_track = app.session.project.tracks[0].id;
                let midi_track = app.session.project.add_midi_track().unwrap();
                let midi_clip = app.session.project.add_midi_pattern(midi_track, 0).unwrap();
                let folder =
                    std::env::temp_dir().join(format!("daw-pending-stretch-{}", Id::new_v4()));
                app.session.save(&folder).unwrap();
                std::fs::write(&file.0, b"invalid audio").unwrap();
                app.session = Session::open_document(&folder)
                    .unwrap()
                    .into_editor_session();
                app.ensure_history();
                let ctx = context();
                app.select_clip(audio_clip, audio_track, false);
                if editor {
                    app.open_overview_fixture(audio_clip, audio_track, &ctx);
                    app.midi_editor.zoom = 120.0;
                    app.midi_editor.scroll = 0.0;
                } else {
                    app.zoom = 120.0;
                    app.scroll = 0.0;
                }
                if mixed {
                    app.select_clip(midi_clip, midi_track, false);
                    app.select_clip(audio_clip, audio_track, true);
                }
                // Hold each pending state without starting a real decoder. The
                // invalid source must never reach the ordinary stretch worker.
                app.background_media.required = true;
                app.background_media.loading = true;
                app.background_media.running = state == 0;
                app.background_media.error = (state == 2).then(|| "Injected failure".into());
                app.sync_needed = false;
                frame(&mut app, &ctx, vec![]);
                let before = app.session.project.clone();
                let revision = app.change_revision;
                let selection = app.selected_clips.clone();
                let clip = &app.session.project.tracks[0].clips[0];
                let block = if editor {
                    app.midi_editor.clip_bounds[&audio_clip]
                } else {
                    app.clip_block(app.lane_bounds[&audio_track], clip, clip.start_frame)
                };
                let origin = Pos2::new(block.right() - 1.0, block.top() + 10.0);
                let end = origin + Vec2::new(30.0, 0.0);
                let modifiers = egui::Modifiers {
                    alt: cfg!(target_os = "macos"),
                    ctrl: !cfg!(target_os = "macos"),
                    shift: true,
                    ..Default::default()
                };
                let press = |pos, pressed| egui::Event::PointerButton {
                    pos,
                    pressed,
                    button: egui::PointerButton::Primary,
                    modifiers,
                };
                frame(
                    &mut app,
                    &ctx,
                    vec![
                        egui::Event::ModifiersChanged(modifiers),
                        egui::Event::PointerMoved(origin),
                        press(origin, true),
                    ],
                );
                frame(&mut app, &ctx, vec![egui::Event::PointerMoved(end)]);
                assert_eq!(
                    app.drag.as_ref().map(|drag| drag.mode),
                    Some(ClipDragMode::StretchRight)
                );
                frame(&mut app, &ctx, vec![press(end, false)]);
                assert!(app.job.is_none());
                assert_eq!(app.session.project, before);
                assert_eq!(app.change_revision, revision);
                assert_eq!(app.selected_clips, selection);
                assert!(!app.history.as_ref().unwrap().can_undo());
                assert!(!app.dirty);
                assert!(
                    app.notices
                        .iter()
                        .any(|notice| notice.contains("Wait for project audio"))
                );
                assert!(
                    app.session
                        .prepare_project_audio(&|| false, &|_, _| {})
                        .is_err()
                );
                std::fs::remove_dir_all(folder).unwrap();
            }
        }
    }
}

#[test]
fn midi_only_modifier_stretch_retains_its_pending_edit_and_prepares_normally() {
    let (mut app, _file, clip) = pending_sampler();
    pitch_edit(&mut app, clip, 65);
    app.background_media.worker.as_ref().unwrap().cancel();
    app.background_media.running = false;
    let track = app.session.project.tracks[0].id;
    app.select_clip(clip, track, false);
    let entry = app.selected_clip_snapshots()[0].clone();
    let original = entry.clip.length_frames;
    let drag = Drag {
        clip: entry.clip,
        track,
        mode: ClipDragMode::StretchRight,
        origin: Pos2::ZERO,
        duplicate: false,
        edge_mode: None,
        linked_boundary: false,
        clips: app.selected_clip_snapshots(),
    };
    app.finish_clip_stretch(&drag, Pos2::new(app.zoom * 0.25, 0.0), true);
    assert!(app.job.is_some());
    assert_eq!(
        app.session.project.tracks[0].clips[0].length_frames,
        original
    );
    let deadline = std::time::Instant::now() + Duration::from_secs(30);
    while app.job.is_some() {
        assert!(std::time::Instant::now() < deadline);
        app.poll();
        std::thread::yield_now();
    }
    assert!(app.error.is_none(), "{:?}", app.error);
    assert_ne!(
        app.session.project.tracks[0].clips[0].length_frames,
        original
    );
    assert!(!app.session.audio_preparation_needed(&app.session.project));
    let asset = app.session.project.tracks[0].clips[0].asset_id;
    let pattern = app
        .session
        .project
        .assets
        .iter()
        .find(|a| a.id == asset)
        .unwrap()
        .midi_pattern
        .as_ref()
        .unwrap();
    assert_eq!(pattern.notes[0].pitch, 65);
}
