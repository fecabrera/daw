use super::*;

fn hold_save(app: &mut DawUi) -> mpsc::Sender<Result<daw_project::SavedSession, String>> {
    let (sender, receiver) = mpsc::channel();
    app.regular_save = Some(regular_save::PendingSave {
        receiver,
        project: app.session.project.project_id,
        revision: app.change_revision,
        navigation_revision: app.navigation_revision,
    });
    sender
}

#[test]
fn regular_save_keeps_workspace_paint_and_effect_selection_stable() {
    for theme in [settings::ColorTheme::Dark, settings::ColorTheme::Light] {
        for view in [
            ViewMode::Timeline,
            ViewMode::Instrument,
            ViewMode::Edit,
            ViewMode::Mixer,
        ] {
            let mut app = DawUi::default();
            let track = app.session.project.add_midi_track().unwrap();
            let clip = app.session.project.add_midi_pattern(track, 0).unwrap();
            app.session.project.tracks[0]
                .instrument
                .as_mut()
                .unwrap()
                .layers[0]
                .oscillators
                .push(Default::default());
            app.session.project.tracks[0]
                .effects
                .push(daw_core::EffectInstance::equalizer());
            app.selected_clip = Some(clip);
            app.selected_clips.insert(clip);
            app.select_track(track, false);
            let ctx = context();
            app.set_settings(
                &ctx,
                settings::AppSettings {
                    theme,
                    ..Default::default()
                },
            );
            for theme in [egui::Theme::Dark, egui::Theme::Light] {
                ctx.style_mut_of(theme, |s| s.animation_time = 0.0);
            }
            app.set_view_mode(view, &ctx);
            app.timeline_catalog_visible = false;
            frame(&mut app, &ctx, vec![]);
            frame(&mut app, &ctx, vec![]);
            if matches!(view, ViewMode::Timeline | ViewMode::Instrument) {
                let point = unit_title_point(app.effects_bounds.units[0].header);
                frame(
                    &mut app,
                    &ctx,
                    vec![egui::Event::PointerMoved(point), button(point, true)],
                );
                frame(&mut app, &ctx, vec![button(point, false)]);
                assert_eq!(app.selected_effects.len(), 1);
            }
            app.mark_dirty();
            let size = Vec2::new(1280.0, 800.0);
            frame_shapes(&mut app, &ctx, vec![], size);
            let workspace = |shapes: Vec<egui::epaint::ClippedShape>| -> Vec<_> {
                shapes
                    .into_iter()
                    .filter(|s| {
                        let rect = s.shape.visual_bounding_rect();
                        rect.is_positive() && rect.top() >= 110.0 && rect.bottom() <= 760.0
                    })
                    .collect()
            };
            let before = workspace(frame_shapes(&mut app, &ctx, vec![], size));
            let effects = app.selected_effects.clone();
            let clips = app.selected_clips.clone();
            let sender = hold_save(&mut app);
            let during = workspace(frame_shapes(&mut app, &ctx, vec![], size));
            assert_eq!(before.len(), during.len(), "{view:?} {theme:?}");
            assert!(
                before
                    .iter()
                    .zip(&during)
                    .all(|(a, b)| a.clip_rect == b.clip_rect && a.shape == b.shape),
                "workspace paint changed: {view:?} {theme:?}"
            );
            assert_eq!(app.selected_effects, effects);
            assert_eq!(app.selected_clips, clips);
            assert!(app.edit_environment_available());
            for action in FileAction::ALL {
                assert!(!app.file_action_enabled(action));
            }
            let mut input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
                ..Default::default()
            };
            input
                .viewports
                .get_mut(&egui::ViewportId::ROOT)
                .unwrap()
                .events
                .push(egui::ViewportEvent::Close);
            let mut output = ctx.run_ui(input, |ui| app.show(ui));
            output.textures_delta.clear();
            assert!(
                output.viewport_output[&egui::ViewportId::ROOT]
                    .commands
                    .contains(&egui::ViewportCommand::CancelClose)
            );
            assert!(!app.allow_close && !app.unsaved_prompt && app.pending.is_none());
            sender.send(Ok(write_snapshot(&app.session))).unwrap();
            app.poll();
            assert!(!app.dirty && app.regular_save.is_none());
        }
    }
}

#[test]
fn regular_save_writes_a_snapshot_and_keeps_later_edits_and_transport() {
    let location = SaveLocation::new();
    let mut app = DawUi::default();
    app.session.project.add_midi_track().unwrap();
    app.session.save(&location.0).unwrap();
    app.mark_dirty();
    app.save(false);
    assert!(app.job.is_none() && app.regular_save.is_some());
    app.session.project.tracks[0].name = "Later edit".into();
    app.changed();
    app.seek(1234);
    wait_for_save(&mut app);
    assert!(app.error.is_none(), "{:?}", app.error);
    assert!(app.dirty);
    assert_eq!(app.session.project.tracks[0].name, "Later edit");
    assert_eq!(app.session.project.transport.playhead_frame, 1234);
    let disk = Session::open(&location.0).unwrap();
    assert_ne!(disk.project.tracks[0].name, "Later edit");
    assert_ne!(disk.project.transport.playhead_frame, 1234);
    app.save(false);
    wait_for_save(&mut app);
    assert!(!app.dirty && app.error.is_none());
    let disk = Session::open(&location.0).unwrap();
    assert_eq!(disk.project.tracks[0].name, "Later edit");
    assert_eq!(disk.project.transport.playhead_frame, 1234);

    // Worker-prepared edits (for example a stretch) also invalidate an in-flight save.
    let written = app.session.clone();
    let sender = hold_save(&mut app);
    let mut prepared = app.session.clone();
    prepared.project.tracks[0].name = "Worker edit".into();
    let (tx, rx) = mpsc::channel();
    app.job = Some(rx);
    tx.send(Ok(Job::Loaded(prepared, true))).unwrap();
    app.poll();
    assert!(app.dirty);
    sender.send(Ok(write_snapshot(&written))).unwrap();
    app.poll();
    assert!(app.dirty);
    assert_eq!(app.session.project.tracks[0].name, "Worker edit");
}

#[test]
fn regular_save_failure_disconnect_and_replaced_project_do_not_publish_old_state() {
    for outcome in ["failure", "disconnect", "replacement"] {
        let mut app = DawUi::default();
        app.mark_dirty();
        let written = app.session.clone();
        let sender = hold_save(&mut app);
        if outcome == "replacement" {
            app.session = Session::default();
        }
        let original = serde_json::to_value(&app.session.project).unwrap();
        match outcome {
            "failure" => sender.send(Err("test save failure".into())).unwrap(),
            "replacement" => sender.send(Ok(write_snapshot(&written))).unwrap(),
            _ => {}
        }
        drop(sender);
        app.poll();
        assert!(app.regular_save.is_none());
        assert!(app.dirty);
        assert_eq!(
            serde_json::to_value(&app.session.project).unwrap(),
            original
        );
        assert_eq!(app.error.is_some(), outcome != "replacement");
    }
}

#[test]
fn regular_save_retargets_generated_sources_without_replacing_newer_edits() {
    for initially_saved in [false, true] {
        let location = SaveLocation::new();
        let wav = TestWav::new();
        let mut app = DawUi::default();
        let original = location.0.join("original");
        if initially_saved {
            app.session.save(&original).unwrap();
        }
        app.ensure_history();
        app.session.import(&wav.0, None, 0).unwrap();
        app.session.project.assets[0].source.kind = "generated".into();
        if initially_saved {
            app.session.save(&original).unwrap();
        }
        app.mark_dirty();
        let ctx = context();
        frame(&mut app, &ctx, vec![]);
        app.perform_history_action(HistoryAction::Undo, &ctx);
        assert!(app.session.project.assets.is_empty());
        let name = app.session.project.name.clone();
        app.save_named(name.clone(), Some(location.0.clone()));
        wait_for_save(&mut app);
        assert!(app.error.is_none(), "{:?}", app.error);
        app.perform_history_action(HistoryAction::Redo, &ctx);
        assert_eq!(app.session.project.assets.len(), 1);
        let destination = location.0.join(name);
        let asset_id = app.session.project.assets[0].id;
        let audio = app.session.audio[&asset_id].samples.clone();

        app.save(false);
        assert!(app.regular_save.is_some());
        // Completion must retarget the current and pending history states while
        // preserving edits and navigation made after the worker snapshot.
        app.history.as_mut().unwrap().begin_group();
        app.session.project.tracks[0].name = "Newer grouped edit".into();
        app.changed();
        app.seek(1234);
        wait_for_save(&mut app);
        assert!(app.error.is_none(), "{:?}", app.error);
        assert!(app.dirty);
        assert_eq!(app.session.project.tracks[0].name, "Newer grouped edit");
        assert_eq!(app.session.project.transport.playhead_frame, 1234);
        assert!(std::sync::Arc::ptr_eq(
            &audio,
            &app.session.audio[&asset_id].samples
        ));
        let written = Session::open(&destination).unwrap();
        let source = written.source_path(&written.project.assets[0]).unwrap();
        assert!(source.starts_with(destination.join("stems")));
        assert_eq!(
            app.session
                .source_path(&app.session.project.assets[0])
                .unwrap(),
            source
        );
        assert_ne!(written.project.tracks[0].name, "Newer grouped edit");
        app.history.as_mut().unwrap().finish_group();
        if initially_saved {
            std::fs::remove_dir_all(&original).unwrap();
        } else {
            std::fs::remove_file(&wav.0).unwrap();
        }
        for action in [HistoryAction::Undo, HistoryAction::Redo] {
            app.perform_history_action(action, &ctx);
            assert_eq!(
                app.session
                    .source_path(&app.session.project.assets[0])
                    .unwrap(),
                source
            );
            assert!(source.is_file());
            assert_eq!(app.session.project.transport.playhead_frame, 1234);
        }
        for _ in 0..2 {
            app.save(false);
            wait_for_save(&mut app);
            assert!(app.error.is_none(), "{:?}", app.error);
            assert!(!app.dirty);
            assert_eq!(
                std::fs::read_dir(destination.join("stems"))
                    .unwrap()
                    .count(),
                1
            );
        }
        let reopened = Session::open(&destination).unwrap();
        assert!(reopened.warnings.is_empty(), "{:?}", reopened.warnings);
        assert_eq!(reopened.project.tracks[0].name, "Newer grouped edit");
    }
}

fn write_snapshot(session: &Session) -> daw_project::SavedSession {
    let folder = SaveLocation::new();
    session
        .save_snapshot(None)
        .unwrap()
        .save(&folder.0)
        .unwrap()
}

#[test]
fn save_as_completion_keeps_live_transport_selection_audio_and_reports_warnings() {
    let location = SaveLocation::new();
    let wav = TestWav::new();
    let mut app = DawUi::default();
    let clip = app.session.import(&wav.0, None, 0).unwrap();
    app.selected_clip = Some(clip);
    app.selected_clips.insert(clip);
    let track = app.session.project.tracks[0].id;
    app.select_track(track, false);
    app.ensure_history();
    app.session.project.transport.playhead_frame = 120;
    let asset = app.session.project.assets[0].id;
    let pcm = app.session.audio[&asset].samples.clone();
    let mut written = app
        .session
        .save_snapshot(app.history.as_ref())
        .unwrap()
        .save_new(&location.0, "Copy")
        .unwrap();
    written
        .session
        .warnings
        .push("Directory durability is uncertain".into());
    app.session.project.transport.playhead_frame = 960;
    app.sync_needed = false;
    let (sender, receiver) = mpsc::channel();
    app.job = Some(receiver);
    sender.send(Ok(Job::Saved(written))).unwrap();
    app.poll();
    assert!(app.error.is_none(), "{:?}", app.error);
    assert_eq!(app.session.project.name, "Copy");
    assert_eq!(app.session.project.transport.playhead_frame, 960);
    assert_eq!(app.selected_clip, Some(clip));
    assert!(app.selected_clips.contains(&clip));
    assert_eq!(app.selected_track, Some(track));
    assert!(std::sync::Arc::ptr_eq(
        &pcm,
        &app.session.audio[&asset].samples
    ));
    assert!(!app.sync_needed);
    assert!(
        app.notices
            .iter()
            .any(|s| s == "Directory durability is uncertain")
    );
    assert!(!app.dirty);
}

#[test]
fn saving_and_reopening_restores_timeline_display_without_audio_edits() {
    let folder = std::env::temp_dir().join(format!("daw-display-{}", Id::new_v4()));
    std::fs::create_dir_all(&folder).unwrap();
    let mut app = DawUi::default();
    let track = app.session.project.add_midi_track().unwrap();
    app.session
        .project
        .add_midi_pattern(track, frames(60.0))
        .unwrap();
    for _ in 0..20 {
        app.session.project.add_midi_track().unwrap();
    }
    let original = app.session.project.clone();
    for (index, size) in [0.0, 0.5, 1.0, 1.5, 2.0, 2.75, 3.0, 3.5, 4.0]
        .into_iter()
        .enumerate()
    {
        let expanded = index % 2 == 0;
        app.arrangement.collapsed = !expanded;
        let expected = track_rows::timeline_height(size);
        app.timeline_track_size = size;
        app.zoom = 150.0;
        app.scroll = 8.0;
        app.track_scroll_offset = 140.0;
        let editor_height = 360.0 + index as f32 * 10.5;
        app.timeline_editor.restore_height(editor_height);
        assert!(!app.timeline_editor_visible());
        let before_save = app.session.project.clone();
        let written = app.display_save_snapshot().unwrap().save(&folder).unwrap();
        assert_eq!(written.session.project.display.horizontal_zoom, 150.0);
        assert_eq!(
            written
                .session
                .project
                .display
                .timeline_editor_height_points,
            editor_height
        );
        assert_eq!(
            written.session.project.display.arrangement_expanded,
            expanded
        );
        assert_eq!(app.session.project, before_save);
        assert!(!app.dirty);
        app.apply_saved_sources(&written).unwrap();
        assert_eq!(app.session.project.display, written.session.project.display);
        assert_eq!((app.zoom, app.scroll), (150.0, 8.0));
        let mut reopened = DawUi::default();
        reopened.arrangement.collapsed = expanded;
        reopened.install_loaded_session(Session::open(&folder).unwrap(), false);
        assert_eq!(reopened.arrangement.collapsed, !expanded);
        assert_eq!(reopened.timeline_editor.saved_height(), editor_height);
        assert!(!reopened.timeline_editor_visible());
        assert_eq!(reopened.timeline_track_size, size);
        assert_eq!(reopened.track_row_height(), expected);
        assert_eq!(
            (reopened.zoom, reopened.scroll, reopened.track_scroll_offset),
            (150.0, 8.0, 140.0)
        );
        let ctx = context();
        frame(&mut reopened, &ctx, vec![]);
        frame(&mut reopened, &ctx, vec![]);
        assert!((reopened.track_scroll_offset - 140.0).abs() < 1.0);
        assert_eq!(reopened.session.project.tracks, original.tracks);
        assert!(!reopened.dirty);
    }
    app.request(Action::New);
    assert_eq!(app.timeline_editor.saved_height(), 300.0);
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
fn project_reopen_restores_all_editor_views_without_saving_navigation() {
    let location = SaveLocation::new();
    let other = SaveLocation::new();
    let wav = TestWav::new();
    let mut original = Session::default();
    let audio_clip = original.import(&wav.0, None, 0).unwrap();
    let audio = original.project.tracks[0].id;
    let midi = original.project.add_midi_track().unwrap();
    let midi_clip = original.project.add_midi_pattern(midi, 0).unwrap();
    let beat = original.project.add_beat_track().unwrap();
    let beat_clip = original.project.add_beat_pattern(beat, 0).unwrap();
    original.project.tracks[2]
        .beat
        .as_mut()
        .unwrap()
        .subtracks
        .extend((0..24).map(|row| daw_core::BeatSubtrack::new(format!("Row {row}"))));
    original.save(&location.0).unwrap();
    original
        .save_snapshot(None)
        .unwrap()
        .save(&other.0)
        .unwrap();
    let manifest = location.0.join("project.json");
    let saved_bytes = std::fs::read(&manifest).unwrap();
    let ctx = context();
    let mut app = DawUi::default();
    app.install_loaded_session(Session::open(&location.0).unwrap(), false);
    for (track, clip) in [(audio, audio_clip), (midi, midi_clip), (beat, beat_clip)] {
        app.open_clip_editor(clip, track, &ctx);
        frame(&mut app, &ctx, vec![]);
        app.midi_editor.content.zoom *= 4.0;
        app.midi_editor.content.scroll = 0.25;
        if track == audio {
            app.midi_editor.waveform_zoom = 3.0;
        } else if track == midi {
            app.midi_editor.pitch_zoom = 1.25;
        } else {
            app.midi_editor.content.vertical_scroll = 96.0;
        }
        frame(&mut app, &ctx, vec![]);
    }
    let saved = app.midi_editor.saved_viewports();
    let written = app.display_save_snapshot().unwrap().save(&other.0).unwrap();
    assert_eq!(written.session.project.display.editor_viewports, saved);
    assert!(!app.dirty);
    app.pending = Some(Action::CloseProject);
    app.perform_pending();
    assert_eq!(app.midi_editor.saved_viewports(), Default::default());
    assert_eq!(std::fs::read(&manifest).unwrap(), saved_bytes);

    let prefs = settings::AppSettings::from_json(Some(&app.settings().to_json()));
    let ctx = context();
    let mut reopened = DawUi::default();
    reopened.set_settings(&ctx, prefs);
    reopened.install_loaded_session(Session::open(&other.0).unwrap(), false);
    assert_eq!(reopened.midi_editor.saved_viewports(), saved);
    reopened.install_loaded_session(Session::open(&location.0).unwrap(), false);
    assert_eq!(reopened.midi_editor.saved_viewports(), saved);
    for (track, clip) in [(audio, audio_clip), (midi, midi_clip), (beat, beat_clip)] {
        reopened.open_clip_editor(clip, track, &ctx);
        frame(&mut reopened, &ctx, vec![]);
        assert_eq!(reopened.midi_editor.saved_viewports(), saved);
    }
    assert!(!reopened.dirty);
    // A subsequently saved project view takes precedence over the prior local view.
    let mut external = Session::open(&location.0).unwrap();
    let mut changed_views = saved;
    changed_views.audio.as_mut().unwrap().scroll = 5.5;
    external.project.display.editor_viewports = changed_views;
    external.save(&location.0).unwrap();
    reopened.install_loaded_session(Session::open(&location.0).unwrap(), false);
    assert_eq!(reopened.midi_editor.saved_viewports(), changed_views);
}

#[test]
#[ignore = "run after the native workflow writes a project manifest"]
fn swift_project_restores_editor_viewports_in_egui() {
    let manifest = PathBuf::from(std::env::var_os("DAW_EDITOR_VIEWPORT_SWIFT_MANIFEST").unwrap());
    let project: daw_core::Project =
        serde_json::from_slice(&std::fs::read(manifest).unwrap()).unwrap();
    let views = project.display.editor_viewports;
    let mut app = DawUi::default();
    let mut session = Session::default();
    session.project = project;
    app.install_loaded_session(session, false);
    let ctx = context();
    for (kind, expected) in [
        (daw_core::TrackKind::Audio, views.audio.unwrap()),
        (daw_core::TrackKind::Midi, views.midi.unwrap()),
        (daw_core::TrackKind::Beat, views.beat.unwrap()),
    ] {
        let track = app
            .session
            .project
            .tracks
            .iter()
            .find(|track| track.kind == kind && !track.clips.is_empty())
            .unwrap();
        app.open_clip_editor(track.clips[0].id, track.id, &ctx);
        frame(&mut app, &ctx, vec![]);
        let view = &app.midi_editor.content;
        assert_eq!(view.zoom, expected.zoom);
        assert!((view.scroll - expected.scroll).abs() * f64::from(view.zoom) < 0.01);
        match kind {
            daw_core::TrackKind::Audio => {
                assert_eq!(app.midi_editor.waveform_zoom, expected.vertical_zoom)
            }
            daw_core::TrackKind::Midi => {
                assert_eq!(app.midi_editor.pitch_zoom, expected.vertical_zoom);
                assert!(
                    (app.midi_editor.piano_scroll_offset() - expected.vertical_scroll.unwrap())
                        .abs()
                        < 1.0
                );
            }
            daw_core::TrackKind::Beat => {
                assert_eq!(view.vertical_scroll, expected.vertical_scroll.unwrap())
            }
            _ => unreachable!(),
        }
    }
    assert!(!app.dirty);
}
