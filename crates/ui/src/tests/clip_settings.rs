use super::*;

fn click(app: &mut DawUi, ctx: &egui::Context, point: Pos2) {
    frame(
        app,
        ctx,
        vec![
            egui::Event::WindowFocused(true),
            egui::Event::PointerMoved(point),
            button(point, true),
        ],
    );
    frame(
        app,
        ctx,
        vec![egui::Event::WindowFocused(true), button(point, false)],
    );
}

fn key_press(app: &mut DawUi, ctx: &egui::Context, key: egui::Key, modifiers: egui::Modifiers) {
    frame(
        app,
        ctx,
        vec![
            egui::Event::WindowFocused(true),
            egui::Event::ModifiersChanged(modifiers),
            egui::Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers,
            },
        ],
    );
    frame(
        app,
        ctx,
        vec![
            egui::Event::Key {
                key,
                physical_key: None,
                pressed: false,
                repeat: false,
                modifiers,
            },
            egui::Event::ModifiersChanged(egui::Modifiers::default()),
        ],
    );
}

fn text_pos(shapes: &[egui::epaint::ClippedShape], label: &str) -> Option<Pos2> {
    fn walk(shape: &egui::Shape, label: &str) -> Option<Pos2> {
        match shape {
            egui::Shape::Text(text) if text.galley.text() == label => Some(text.pos),
            egui::Shape::Vec(shapes) => shapes.iter().find_map(|shape| walk(shape, label)),
            _ => None,
        }
    }
    shapes.iter().find_map(|shape| walk(&shape.shape, label))
}

fn dismiss_error(app: &mut DawUi, ctx: &egui::Context) {
    let shapes = frame_shapes(
        app,
        ctx,
        vec![egui::Event::WindowFocused(true)],
        Vec2::new(1280.0, 800.0),
    );
    let pos = text_pos(&shapes, "OK").expect("error dialog");
    click(app, ctx, pos);
    assert!(app.error.is_none());
    frame(app, ctx, vec![egui::Event::WindowFocused(true)]);
}

fn painted_text(shapes: &[egui::epaint::ClippedShape]) -> Vec<String> {
    fn walk(shape: &egui::Shape, out: &mut Vec<String>) {
        match shape {
            egui::Shape::Text(text) => out.push(text.galley.text().to_string()),
            egui::Shape::Vec(shapes) => {
                for shape in shapes {
                    walk(shape, out);
                }
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    for shape in shapes {
        walk(&shape.shape, &mut out);
    }
    out
}

fn open_field(app: &mut DawUi, ctx: &egui::Context, field: Rect) {
    let point = field.center();
    frame(
        app,
        ctx,
        vec![egui::Event::PointerMoved(point), button(point, true)],
    );
    frame(app, ctx, vec![button(point, false)]);
    assert!(app.clip_settings_draft.is_none());
    frame(app, ctx, vec![button(point, true)]);
    frame(app, ctx, vec![button(point, false)]);
    assert!(
        app.clip_settings_draft.is_some(),
        "double-click did not open the field"
    );
    frame(app, ctx, vec![]);
    assert!(app.clip_settings_draft.is_some());
}

fn replace_field(app: &mut DawUi, ctx: &egui::Context, field: Rect, text: &str, key: egui::Key) {
    open_field(app, ctx, field);
    frame(
        app,
        ctx,
        vec![
            egui::Event::WindowFocused(true),
            egui::Event::Text(text.into()),
        ],
    );
    key_press(app, ctx, key, egui::Modifiers::default());
}

fn pointer(app: &mut DawUi, ctx: &egui::Context, at: Pos2, pressed: bool, shift: bool) {
    let modifiers = egui::Modifiers {
        shift,
        ..Default::default()
    };
    frame(
        app,
        ctx,
        vec![
            egui::Event::WindowFocused(true),
            egui::Event::ModifiersChanged(modifiers),
            egui::Event::PointerMoved(at),
            button(at, pressed),
        ],
    );
}

fn pointer_move(app: &mut DawUi, ctx: &egui::Context, at: Pos2, shift: bool) {
    let modifiers = egui::Modifiers {
        shift,
        ..Default::default()
    };
    frame(
        app,
        ctx,
        vec![
            egui::Event::WindowFocused(true),
            egui::Event::ModifiersChanged(modifiers),
            egui::Event::PointerMoved(at),
        ],
    );
}

#[test]
fn clip_settings_keep_form_spacing_while_catalog_rows_use_shared_list_spacing() {
    for color_theme in [settings::ColorTheme::Dark, settings::ColorTheme::Light] {
        let (mut app, track) = fixture();
        let ctx = context();
        app.set_settings(
            &ctx,
            settings::AppSettings {
                theme: color_theme,
                ..Default::default()
            },
        );
        app.effects_catalog = effects_catalog::catalog();
        let clip = app.session.project.tracks[0].clips[0].id;
        app.select_clip(clip, track, false);
        frame(&mut app, &ctx, vec![]);
        let catalog = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
        let positions = ["EQ", "Filters", "Dynamics", "Distortion", "Imaging"]
            .map(|label| text_pos(&catalog, label).unwrap());
        for pair in positions.windows(2) {
            assert!((pair[1].y - pair[0].y - 28.0).abs() <= 0.5);
        }
        app.timeline_catalog_visible = false;
        app.clip_settings_visible = true;
        frame(&mut app, &ctx, vec![]);
        let form = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
        let form_header = text_pos(&form, "Clip settings").unwrap();
        let general = text_pos(&form, "General").unwrap();
        let first_form_row = text_pos(&form, "Name").unwrap();
        assert!(general.x > form_header.x && general.y < first_form_row.y);
        let font = egui::TextStyle::Small.resolve(&ctx.global_style());
        let row_height = ctx.fonts_mut(|fonts| {
            fonts
                .layout_no_wrap("Ag".into(), font, egui::Color32::WHITE)
                .size()
                .y
        }) + 2.0 * f32::from(theme::TOOLBAR_PADDING);
        for (index, label) in ["Name", "Source", "Source tempo", "Gain", "Transpose"]
            .into_iter()
            .enumerate()
        {
            let actual = text_pos(&form, label).unwrap();
            assert!((actual.x - general.x).abs() <= 0.5, "{label} left inset");
            assert!(
                (actual.y - first_form_row.y - index as f32 * row_height).abs() <= 0.5,
                "{label}: form rows retain their own spacing"
            );
        }

        app.selected_clip = None;
        app.selected_clips.clear();
        let empty = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
        let prompt = text_pos(&empty, "Select a clip").unwrap();
        let header = text_pos(&empty, "Clip settings").unwrap();
        assert!((prompt.x - header.x).abs() <= 0.5);
        assert!(prompt.y > header.y && prompt.y - header.y < first_form_row.y - form_header.y);
    }
}

#[test]
fn right_clip_settings_coexists_with_catalogs_and_edits_the_selected_clip() {
    let (mut app, track) = fixture();
    let ctx = context();
    let clip = app.session.project.tracks[0].clips[0].id;
    let file_name = std::path::Path::new(&app.session.project.assets[0].source.path)
        .file_name()
        .unwrap()
        .to_string_lossy()
        .into_owned();
    frame(&mut app, &ctx, vec![]);
    app.dirty = false;
    let library = app.effects_bounds.library_toggle;
    let toggle = app.effects_bounds.clip_settings_toggle;
    assert_eq!(toggle.size(), Vec2::splat(24.0));
    assert!(toggle.left() > library.right());
    assert!(
        app.effects_bounds
            .clip_settings_toolbar
            .contains_rect(toggle)
    );
    assert!(app.timeline_catalog_visible);
    assert!(!app.clip_settings_visible);
    assert!(app.effects_bounds.library.width() > 0.0);

    click(&mut app, &ctx, toggle.center());
    assert!(app.clip_settings_visible);
    assert!(app.timeline_catalog_visible);
    assert!(!app.view_panel_selected(ViewPanel::Components));
    assert!(!app.dirty);
    assert!(app.effects_bounds.library.is_positive());
    assert_eq!(
        app.effects_bounds.clip_settings.width(),
        panels::ControlPanel::WIDTH
    );
    let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
    let text = painted_text(&shapes);
    assert!(text.iter().any(|line| line == "Clip settings"));
    assert!(text.iter().any(|line| line == "Select a clip"));

    app.select_clip(clip, track, false);
    let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
    let text = painted_text(&shapes);
    for label in [
        "Name",
        "Source",
        "Gain",
        "Transpose",
        "Test",
        "0.0 dB",
        "0 semitones",
    ] {
        assert!(
            text.iter().any(|line| line == label),
            "missing {label} in {text:?}"
        );
    }
    let source_text = shapes.iter().find_map(|shape| match &shape.shape {
        egui::Shape::Text(text)
            if text.galley.text() == file_name
                || text.galley.text().starts_with("daw-missing-") =>
        {
            Some(text)
        }
        _ => None,
    });
    let source_text = source_text.expect("missing source name");
    let gain_text = shapes.iter().find_map(|shape| match &shape.shape {
        egui::Shape::Text(text) if text.galley.text() == "0.0 dB" => Some(text),
        _ => None,
    });
    let gain_text = gain_text.expect("missing gain");
    let palette = theme::palette(&ctx);
    let source_format = &source_text.galley.job.sections[0].format;
    let gain_format = &gain_text.galley.job.sections[0].format;
    assert_eq!(source_format.color, palette.secondary);
    assert_eq!(gain_format.color, palette.text);
    assert_eq!(source_format.font_id.size, 11.0);
    assert_eq!(source_format.font_id.size, gain_format.font_id.size);
    assert!(app.effects_bounds.clip_name.width() > 0.0);
    assert_eq!(
        app.effects_bounds.clip_gain.left(),
        app.effects_bounds.clip_name.left()
    );
    assert_eq!(
        app.effects_bounds.clip_transpose.left(),
        app.effects_bounds.clip_name.left()
    );

    let gain = app.effects_bounds.clip_gain.center();
    pointer(&mut app, &ctx, gain, true, false);
    pointer_move(&mut app, &ctx, gain + Vec2::new(20.0, 0.0), false);
    assert_eq!(app.session.project.tracks[0].clips[0].gain_db, 0.0);
    pointer_move(&mut app, &ctx, gain + Vec2::new(20.0, -10.0), false);
    assert_eq!(app.session.project.tracks[0].clips[0].gain_db, 1.0);
    pointer_move(&mut app, &ctx, gain + Vec2::new(20.0, -20.0), true);
    assert_eq!(app.session.project.tracks[0].clips[0].gain_db, 1.1);
    pointer(&mut app, &ctx, gain + Vec2::new(20.0, -20.0), false, false);
    app.perform_history_action(HistoryAction::Undo, &ctx);
    assert_eq!(app.session.project.tracks[0].clips[0].gain_db, 0.0);

    let transpose = app.effects_bounds.clip_transpose.center();
    pointer(&mut app, &ctx, transpose, true, false);
    pointer_move(&mut app, &ctx, transpose + Vec2::new(20.0, 0.0), false);
    assert_eq!(app.session.project.tracks[0].clips[0].transpose, 0);
    pointer_move(&mut app, &ctx, transpose + Vec2::new(20.0, -2.0), false);
    assert_eq!(app.session.project.tracks[0].clips[0].transpose, 0);
    pointer_move(&mut app, &ctx, transpose + Vec2::new(20.0, -12.0), true);
    assert_eq!(app.session.project.tracks[0].clips[0].transpose, 0);
    pointer_move(&mut app, &ctx, transpose + Vec2::new(20.0, -16.0), true);
    assert_eq!(app.session.project.tracks[0].clips[0].transpose, 0);
    pointer(
        &mut app,
        &ctx,
        transpose + Vec2::new(20.0, -16.0),
        false,
        false,
    );
    assert_eq!(app.session.project.tracks[0].clips[0].transpose, 3);
    app.perform_history_action(HistoryAction::Undo, &ctx);
    assert_eq!(app.session.project.tracks[0].clips[0].transpose, 0);

    let name = app.effects_bounds.clip_name;
    replace_field(&mut app, &ctx, name, "  Lead  ", egui::Key::Enter);
    assert_eq!(app.session.project.tracks[0].clips[0].name, "Lead");
    assert!(app.dirty);
    app.perform_history_action(HistoryAction::Undo, &ctx);
    assert_eq!(app.session.project.tracks[0].clips[0].name, "Test");

    let name = app.effects_bounds.clip_name;
    replace_field(&mut app, &ctx, name, "  Lead  ", egui::Key::Escape);
    assert_eq!(app.session.project.tracks[0].clips[0].name, "Test");

    let gain = app.effects_bounds.clip_gain;
    replace_field(&mut app, &ctx, gain, "-6.0", egui::Key::Enter);
    assert_eq!(app.session.project.tracks[0].clips[0].gain_db, -6.0);
    let gain = app.effects_bounds.clip_gain;
    replace_field(&mut app, &ctx, gain, "99", egui::Key::Enter);
    assert_eq!(
        app.session.project.tracks[0].clips[0].gain_db,
        daw_core::CLIP_MAX_GAIN_DB
    );
    let transpose = app.effects_bounds.clip_transpose;
    replace_field(&mut app, &ctx, transpose, "12", egui::Key::Enter);
    assert_eq!(app.session.project.tracks[0].clips[0].transpose, 12);

    app.dirty = false;
    let gain = app.effects_bounds.clip_gain;
    replace_field(&mut app, &ctx, gain, "nope", egui::Key::Enter);
    assert_eq!(
        app.session.project.tracks[0].clips[0].gain_db,
        daw_core::CLIP_MAX_GAIN_DB
    );
    assert!(app.error.is_some());
    assert!(!app.dirty);
    dismiss_error(&mut app, &ctx);

    app.dirty = false;
    let transpose = app.effects_bounds.clip_transpose;
    replace_field(&mut app, &ctx, transpose, "49", egui::Key::Enter);
    assert_eq!(app.session.project.tracks[0].clips[0].transpose, 12);
    assert!(app.error.is_some());
    assert!(!app.dirty);
    dismiss_error(&mut app, &ctx);

    app.dirty = false;
    let name = app.effects_bounds.clip_name;
    replace_field(&mut app, &ctx, name, "   ", egui::Key::Enter);
    assert_eq!(app.session.project.tracks[0].clips[0].name, "Test");
    assert!(app.error.is_some());
    assert!(!app.dirty);
    dismiss_error(&mut app, &ctx);

    let midi = app.session.project.add_midi_track().unwrap();
    let pattern = app.session.project.add_midi_pattern(midi, 0).unwrap();
    app.select_clip(pattern, midi, false);
    let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
    assert!(
        painted_text(&shapes)
            .iter()
            .any(|line| line == "MIDI pattern")
    );

    let library_toggle = app.effects_bounds.library_toggle.center();
    click(&mut app, &ctx, library_toggle);
    assert!(!app.timeline_catalog_visible);
    assert!(app.clip_settings_visible);
    assert!(!app.effects_bounds.library.is_positive());
    let clip_toggle = app.effects_bounds.clip_settings_toggle.center();
    click(&mut app, &ctx, clip_toggle);
    assert!(!app.clip_settings_visible);
    assert!(!app.timeline_catalog_visible);
    assert_eq!(app.effects_bounds.clip_settings, Rect::NOTHING);
    assert_eq!(app.effects_bounds.library, Rect::NOTHING);

    app.set_view_mode(ViewMode::Instrument, &ctx);
    frame(&mut app, &ctx, vec![]);
    let library = app.effects_bounds.library_toggle;
    let components = app.instrument_catalog_bounds.toggle;
    let clip_toggle = app.effects_bounds.clip_settings_toggle;
    assert_eq!(components.top() - library.bottom(), 7.0);
    assert!(clip_toggle.is_positive());
    assert!(!app.view_panel_enabled(ViewPanel::ClipSettings, &ctx));
    assert!(app.instrument_catalog_visible);
    assert!(!app.clip_settings_visible);
    assert_eq!(app.effects_bounds.clip_settings, Rect::NOTHING);
}

#[test]
fn switching_out_of_timeline_discards_the_open_clip_settings_draft() {
    for mode in [ViewMode::Instrument, ViewMode::Edit, ViewMode::Mixer] {
        let (mut app, track) = fixture();
        let ctx = context();
        let clip = app.session.project.tracks[0].clips[0].id;
        app.select_clip(clip, track, false);
        app.timeline_catalog_visible = false;
        app.clip_settings_visible = true;
        frame(&mut app, &ctx, vec![]);
        let name = app.effects_bounds.clip_name;
        open_field(&mut app, &ctx, name);
        app.dirty = false;
        app.set_view_mode(mode, &ctx);
        assert_eq!(app.view_mode, mode);
        assert!(!app.clip_settings_visible);
        assert!(app.clip_settings_draft.is_none());
        let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
        assert!(
            !painted_text(&shapes)
                .iter()
                .any(|text| text == "Clip settings")
        );
        assert!(!app.view_panel_enabled(ViewPanel::ClipSettings, &ctx));
        if mode != ViewMode::Edit {
            assert_eq!(app.effects_bounds.clip_settings, Rect::NOTHING);
        }
        app.set_view_mode(ViewMode::Timeline, &ctx);
        frame(&mut app, &ctx, vec![]);
        assert!(app.effects_bounds.clip_settings_toggle.is_finite());
        assert!(!app.clip_settings_visible);
        assert_eq!(app.selected_clip, Some(clip));
        assert!(!app.dirty);
    }
}

fn prepared_audio_fixture(engine: daw_core::StretchEngine) -> (DawUi, egui::Context, Id) {
    let (mut app, track) = fixture();
    app.session.project.stretch_engine = engine;
    let asset = &mut app.session.project.assets[0];
    asset.decoded_frame_count = 24000;
    let audio = daw_media::AudioData {
        disk: None,
        samples: std::sync::Arc::new(
            (0..24000)
                .map(|frame| {
                    let value =
                        (frame as f32 * 440.0 * std::f32::consts::TAU / 48000.0).sin() * 0.2;
                    [value, -value]
                })
                .collect(),
        ),
        peaks: Default::default(),
        metadata: asset.source_metadata.clone(),
        sample_rate_hz: 48000,
    };
    app.session.audio.insert(asset.id, audio);
    app.session.project.tracks[0].clips[0].length_frames = 24000;
    let clip = app.session.project.tracks[0].clips[0].id;
    app.select_clip(clip, track, false);
    app.clip_settings_visible = true;
    app.timeline_catalog_visible = false;
    let ctx = context();
    frame(&mut app, &ctx, vec![]);
    (app, ctx, clip)
}

#[test]
fn audio_clip_transpose_drag_prepares_only_on_release_and_publishes_one_undoable_edit() {
    for engine in [
        daw_core::StretchEngine::RUBBER_BAND,
        daw_core::StretchEngine::INTEGRATED,
    ] {
        let (mut app, ctx, clip) = prepared_audio_fixture(engine);
        let asset = app.session.project.tracks[0].clips[0].asset_id;
        let original = app.session.audio[&asset].samples.clone();
        app.session.project.transport.playhead_frame = 4000;
        app.dirty = false;
        let point = app.effects_bounds.clip_transpose.center();
        pointer(&mut app, &ctx, point, true, false);
        pointer_move(&mut app, &ctx, point - Vec2::new(0.0, 12.0), false);
        assert_eq!(app.session.project.tracks[0].clips[0].transpose, 0);
        assert!(app.job.is_none());
        assert!(app.clip_transpose_drag.is_some());
        assert!(!app.dirty);
        pointer(&mut app, &ctx, point - Vec2::new(0.0, 12.0), false, false);
        assert!(app.job.is_some());
        assert_eq!(app.session.project.tracks[0].clips[0].transpose, 0);
        wait_for_save(&mut app);
        assert!(app.error.is_none(), "{:?}", app.error);
        assert_eq!(app.session.project.tracks[0].clips[0].transpose, 12);
        assert_eq!(app.session.project.transport.playhead_frame, 4000);
        assert_eq!(app.selected_clip, Some(clip));
        assert!(app.dirty);
        let current = app.session.project.tracks[0].clips[0].clone();
        let pitched = app
            .session
            .audio_for_clip(&current)
            .unwrap()
            .samples
            .clone();
        assert!(!std::sync::Arc::ptr_eq(&original, &pitched));
        assert_eq!(pitched.len(), original.len());
        app.perform_history_action(HistoryAction::Undo, &ctx);
        assert_eq!(app.session.project.tracks[0].clips[0].transpose, 0);
        assert!(std::sync::Arc::ptr_eq(
            &original,
            &app.session.audio[&asset].samples
        ));
        app.perform_history_action(HistoryAction::Redo, &ctx);
        assert!(std::sync::Arc::ptr_eq(
            &pitched,
            &app.session.audio_for_clip(&current).unwrap().samples
        ));
    }
}

#[test]
fn audio_clip_transpose_cancelled_gestures_workers_and_failed_preparation_keep_the_project() {
    let (mut app, ctx, clip) = prepared_audio_fixture(daw_core::StretchEngine::INTEGRATED);
    app.dirty = false;
    let point = app.effects_bounds.clip_transpose.center();
    pointer(&mut app, &ctx, point, true, false);
    pointer_move(&mut app, &ctx, point - Vec2::new(0.0, 12.0), false);
    key_press(&mut app, &ctx, egui::Key::Escape, Default::default());
    pointer(&mut app, &ctx, point - Vec2::new(0.0, 12.0), false, false);
    assert!(app.job.is_none());
    assert_eq!(app.session.project.tracks[0].clips[0].transpose, 0);
    assert!(!app.dirty);
    // The existing cancellation action drops the receiver, rejecting late results.
    app.edit(Edit::SetClipTranspose {
        clip_id: clip,
        transpose: 12,
    });
    assert!(app.job.is_some());
    app.settings_cancel
        .take()
        .unwrap()
        .store(true, std::sync::atomic::Ordering::Relaxed);
    app.job = None;
    app.poll();
    assert_eq!(app.session.project.tracks[0].clips[0].transpose, 0);
    assert!(!app.dirty);
    let asset = app.session.project.tracks[0].clips[0].asset_id;
    app.session.audio.get_mut(&asset).unwrap().samples =
        std::sync::Arc::new(vec![[f32::NAN; 2]; 24000]);
    app.edit(Edit::SetClipTranspose {
        clip_id: clip,
        transpose: -12,
    });
    wait_for_save(&mut app);
    assert!(app.error.is_some());
    assert_eq!(app.session.project.tracks[0].clips[0].transpose, 0);
    assert!(app.session.stretched_audio.is_empty());
    assert!(!app.dirty);
}

fn group_settings_fixture() -> (DawUi, egui::Context, [Id; 3]) {
    let (mut app, tracks, clips) = multi_clip_fixture();
    app.session.project.tracks[1].clips[0].gain_db = -6.0;
    app.session.project.tracks[1].clips[0].transpose = 12;
    app.select_clip(clips[2], tracks[1], false);
    app.select_clip(clips[0], tracks[0], true);
    app.clip_settings_visible = true;
    app.timeline_catalog_visible = false;
    app.dirty = false;
    let ctx = context();
    frame(&mut app, &ctx, vec![]);
    (app, ctx, clips)
}

fn assert_drag_label(app: &mut DawUi, ctx: &egui::Context, expected: &str, gain: bool) {
    let shapes = frame_shapes(app, ctx, vec![], Vec2::new(1280.0, 800.0));
    assert!(
        painted_text(&shapes).iter().any(|text| text == expected),
        "missing {expected}"
    );
    let width = ctx
        .debug_painter()
        .layout_no_wrap(
            expected.into(),
            egui::TextStyle::Small.resolve(&ctx.style_of(ctx.theme())),
            theme::palette(ctx).text,
        )
        .size()
        .x;
    let bounds = if gain {
        app.effects_bounds.clip_gain
    } else {
        app.effects_bounds.clip_transpose
    };
    assert!(
        width <= bounds.width() + 0.5,
        "change readout was truncated: {width} > {}",
        bounds.width()
    );
}

#[test]
fn clip_settings_group_drag_shows_only_signed_changes_and_restores_idle_values() {
    let (mut app, ctx, _) = group_settings_fixture();
    let point = app.effects_bounds.clip_gain.center();
    pointer(&mut app, &ctx, point, true, true);
    pointer_move(&mut app, &ctx, point - Vec2::new(0.0, 10.0), true);
    assert_drag_label(&mut app, &ctx, "+0.10 dB", true);
    pointer_move(&mut app, &ctx, point + Vec2::new(0.0, 10.0), true);
    assert_drag_label(&mut app, &ctx, "−0.10 dB", true);
    pointer(&mut app, &ctx, point + Vec2::new(0.0, 10.0), false, false);
    assert!(app.clip_settings_change.is_none());
    let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
    assert!(
        painted_text(&shapes)
            .iter()
            .any(|text| text == "Multiple values")
    );

    // Equal starting values also show the group change, rather than the resulting gain.
    app.session.project.tracks[0].clips[0].gain_db = -6.0;
    app.session.project.tracks[1].clips[0].gain_db = -6.0;
    app.history = None;
    frame(&mut app, &ctx, vec![]);
    let point = app.effects_bounds.clip_gain.center();
    pointer(&mut app, &ctx, point, true, false);
    pointer_move(&mut app, &ctx, point - Vec2::new(0.0, 10.0), false);
    assert_drag_label(&mut app, &ctx, "+1.00 dB", true);
    pointer(&mut app, &ctx, point - Vec2::new(0.0, 10.0), false, false);
    let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
    assert!(painted_text(&shapes).iter().any(|text| text == "-5.0 dB"));

    app.session.project.tracks[0].clips[0].transpose = 5;
    app.session.project.tracks[1].clips[0].transpose = 5;
    app.history = None;
    frame(&mut app, &ctx, vec![]);
    let point = app.effects_bounds.clip_transpose.center();
    pointer(&mut app, &ctx, point, true, false);
    pointer_move(&mut app, &ctx, point + Vec2::new(20.0, 0.0), false);
    pointer_move(&mut app, &ctx, point + Vec2::new(20.0, -2.0), false);
    assert_drag_label(&mut app, &ctx, "+2 semitones", false);
    pointer(&mut app, &ctx, point + Vec2::new(20.0, -2.0), false, false);
    let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
    assert!(
        painted_text(&shapes)
            .iter()
            .any(|text| text == "+7 semitones")
    );
}

#[test]
fn clip_settings_group_fields_set_shared_values_and_undo_as_one_edit() {
    let (mut app, ctx, clips) = group_settings_fixture();
    let original = app.session.project.clone();
    let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
    assert_eq!(
        painted_text(&shapes)
            .iter()
            .filter(|text| *text == "Multiple values")
            .count(),
        2
    );
    assert_eq!(
        painted_text(&shapes)
            .iter()
            .filter(|text| *text == "Multiple clips selected")
            .count(),
        2
    );
    // Name and Source stay disabled even if both clips refer to the same asset.
    for point in [
        app.effects_bounds.clip_name.center(),
        app.effects_bounds.clip_source.center(),
    ] {
        click(&mut app, &ctx, point);
        click(&mut app, &ctx, point);
        assert!(app.clip_settings_draft.is_none());
    }
    assert_eq!(app.session.project, original);
    assert!(!app.dirty);
    let gain = app.effects_bounds.clip_gain;
    // The primary already has this value; the other selected clip must still change.
    replace_field(&mut app, &ctx, gain, "0", egui::Key::Enter);
    assert_eq!(app.session.project.tracks[1].clips[0].gain_db, 0.0);
    assert_eq!(
        app.session.project.tracks[0].clips[1],
        original.tracks[0].clips[1]
    );
    assert_eq!(app.selected_clips, HashSet::from([clips[0], clips[2]]));
    app.perform_history_action(HistoryAction::Undo, &ctx);
    assert_eq!(app.session.project, original);
    assert!(!app.history.as_ref().unwrap().can_undo());
    app.perform_history_action(HistoryAction::Redo, &ctx);

    let transpose = app.effects_bounds.clip_transpose;
    replace_field(&mut app, &ctx, transpose, "0", egui::Key::Enter);
    assert_eq!(app.session.project.tracks[1].clips[0].transpose, 0);
    let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
    let texts = painted_text(&shapes);
    assert_eq!(
        texts
            .iter()
            .filter(|text| *text == "Multiple clips selected")
            .count(),
        2
    );
    assert!(!texts.iter().any(|text| text == "Multiple values"));
    assert!(texts.iter().any(|text| text == "0.0 dB"));
    assert!(texts.iter().any(|text| text == "0 semitones"));
    app.perform_history_action(HistoryAction::Undo, &ctx);
    assert_eq!(app.session.project.tracks[1].clips[0].transpose, 12);

    let before = app.session.project.clone();
    app.dirty = false;
    let transpose = app.effects_bounds.clip_transpose;
    replace_field(&mut app, &ctx, transpose, "49", egui::Key::Enter);
    assert_eq!(app.session.project, before);
    assert!(!app.dirty);
    assert!(app.error.is_some());
    dismiss_error(&mut app, &ctx);
    // A common value submitted unchanged creates no project edit.
    let gain = app.effects_bounds.clip_gain;
    replace_field(&mut app, &ctx, gain, "0", egui::Key::Enter);
    assert_eq!(app.session.project, before);
    assert!(!app.dirty);
}

#[test]
fn clip_settings_group_gain_drag_reuses_steps_bounds_and_one_undo_gesture() {
    let (mut app, ctx, _) = group_settings_fixture();
    let original = app.session.project.clone();
    let point = app.effects_bounds.clip_gain.center();
    pointer(&mut app, &ctx, point, true, false);
    pointer_move(&mut app, &ctx, point + Vec2::new(20.0, 0.0), false);
    assert_eq!(app.session.project, original);
    pointer_move(&mut app, &ctx, point + Vec2::new(20.0, -10.0), false);
    pointer_move(&mut app, &ctx, point + Vec2::new(20.0, -20.0), true);
    pointer(&mut app, &ctx, point + Vec2::new(20.0, -20.0), false, false);
    for clip in app.selected_clip_snapshots() {
        let before = original
            .tracks
            .iter()
            .flat_map(|track| &track.clips)
            .find(|before| before.id == clip.clip.id)
            .unwrap();
        assert!((clip.clip.gain_db - before.gain_db - 1.1).abs() < 1e-5);
    }
    assert_eq!(
        app.session.project.tracks[0].clips[1],
        original.tracks[0].clips[1]
    );
    app.perform_history_action(HistoryAction::Undo, &ctx);
    assert_eq!(app.session.project, original);
    assert!(!app.history.as_ref().unwrap().can_undo());
    let gain = app.effects_bounds.clip_gain;
    replace_field(&mut app, &ctx, gain, "99", egui::Key::Enter);
    for clip in app.selected_clip_snapshots() {
        assert_eq!(clip.clip.gain_db, daw_core::CLIP_MAX_GAIN_DB);
    }
}

#[test]
fn clip_settings_group_gain_limit_preserves_offsets_and_reverses_without_lost_motion() {
    let (mut app, ctx, _) = group_settings_fixture();
    app.session.project.tracks[1].clips[0].gain_db = daw_core::CLIP_MAX_GAIN_DB - 1.0;
    app.history = None;
    frame(&mut app, &ctx, vec![]);
    let original = app.session.project.clone();
    let point = app.effects_bounds.clip_gain.center();
    pointer(&mut app, &ctx, point, true, false);
    pointer_move(&mut app, &ctx, point - Vec2::new(0.0, 40.0), false);
    assert_eq!(app.session.project.tracks[0].clips[0].gain_db, 1.0);
    assert_eq!(
        app.session.project.tracks[1].clips[0].gain_db,
        daw_core::CLIP_MAX_GAIN_DB
    );
    assert_drag_label(&mut app, &ctx, "+1.00 dB", true);
    pointer_move(&mut app, &ctx, point - Vec2::new(0.0, 60.0), false);
    assert_eq!(app.session.project.tracks[0].clips[0].gain_db, 1.0);
    assert_drag_label(&mut app, &ctx, "+1.00 dB", true);
    pointer_move(&mut app, &ctx, point - Vec2::new(0.0, 50.0), false);
    assert_eq!(app.session.project.tracks[0].clips[0].gain_db, 0.0);
    assert_eq!(
        app.session.project.tracks[1].clips[0].gain_db,
        daw_core::CLIP_MAX_GAIN_DB - 1.0
    );
    pointer(&mut app, &ctx, point - Vec2::new(0.0, 50.0), false, false);
    assert_eq!(app.session.project, original);
}

#[test]
fn clip_settings_group_gain_keeps_silent_members_silent_and_all_silent_can_rise() {
    for all_silent in [false, true] {
        let (mut app, ctx, _) = group_settings_fixture();
        app.session.project.tracks[0].clips[0].gain_db = daw_core::SILENT_GAIN_DB;
        app.session.project.tracks[1].clips[0].gain_db = if all_silent {
            daw_core::SILENT_GAIN_DB
        } else {
            -6.0
        };
        app.history = None;
        frame(&mut app, &ctx, vec![]);
        let original = app.session.project.clone();
        let point = app.effects_bounds.clip_gain.center();
        pointer(&mut app, &ctx, point, true, false);
        pointer_move(&mut app, &ctx, point - Vec2::new(0.0, 10.0), false);
        pointer(&mut app, &ctx, point - Vec2::new(0.0, 10.0), false, false);
        if all_silent {
            assert_eq!(app.session.project.tracks[0].clips[0].gain_db, -59.0);
            assert_eq!(app.session.project.tracks[1].clips[0].gain_db, -59.0);
        } else {
            assert_eq!(
                app.session.project.tracks[0].clips[0].gain_db,
                daw_core::SILENT_GAIN_DB
            );
            assert_eq!(app.session.project.tracks[1].clips[0].gain_db, -5.0);
        }
        app.perform_history_action(HistoryAction::Undo, &ctx);
        assert_eq!(app.session.project, original);
    }
}

fn mixed_prepared_group(engine: daw_core::StretchEngine) -> (DawUi, egui::Context, [Id; 3]) {
    let (mut app, ctx, first) = prepared_audio_fixture(engine);
    let track = app.session.project.tracks[0].id;
    let other_track = app.session.project.add_track().unwrap();
    let mut other = app.session.project.tracks[0].clips[0].clone();
    other.id = Id::new_v4();
    other.transpose = -12;
    let second = other.id;
    app.session.project.tracks[1].clips.push(other);
    let midi_track = app.session.project.add_midi_track().unwrap();
    let midi = app.session.project.add_midi_pattern(midi_track, 0).unwrap();
    app.session.project.tracks[2].clips[0].transpose = 3;
    app.session.prepare_stretches().unwrap();
    app.select_clip(second, other_track, false);
    app.select_clip(midi, midi_track, true);
    app.select_clip(first, track, true);
    app.history = None;
    app.dirty = false;
    frame(&mut app, &ctx, vec![]);
    (app, ctx, [first, second, midi])
}

#[test]
fn clip_settings_group_transpose_preserves_offsets_and_prepares_audio_and_midi_atomically() {
    for engine in [
        daw_core::StretchEngine::INTEGRATED,
        daw_core::StretchEngine::RUBBER_BAND,
    ] {
        let (mut app, ctx, ids) = mixed_prepared_group(engine);
        let original = app.session.project.clone();
        let point = app.effects_bounds.clip_transpose.center();
        pointer(&mut app, &ctx, point, true, false);
        pointer_move(&mut app, &ctx, point - Vec2::new(0.0, 12.0), false);
        assert_eq!(app.session.project, original);
        assert!(app.job.is_none());
        assert_drag_label(&mut app, &ctx, "+12 semitones", false);
        pointer(&mut app, &ctx, point - Vec2::new(0.0, 12.0), false, false);
        assert!(app.job.is_some());
        assert_eq!(app.session.project, original);
        wait_for_save(&mut app);
        assert!(app.error.is_none(), "{:?}", app.error);
        for clip in app.selected_clip_snapshots() {
            let before = original
                .tracks
                .iter()
                .flat_map(|track| &track.clips)
                .find(|before| before.id == clip.clip.id)
                .unwrap();
            assert_eq!(clip.clip.transpose, before.transpose + 12);
            assert_eq!(clip.clip.length_frames, before.length_frames);
        }
        assert_eq!(app.selected_clips, HashSet::from(ids));
        assert_eq!(app.session.stretched_audio.len(), 1);
        let first = &app.session.project.tracks[0].clips[0];
        let second = &app.session.project.tracks[1].clips[0];
        let prepared = app.session.audio_for_clip(first).unwrap().samples.clone();
        assert!(!std::sync::Arc::ptr_eq(
            &prepared,
            &app.session.audio_for_clip(second).unwrap().samples
        ));
        assert!(std::sync::Arc::ptr_eq(
            &app.session.audio[&second.asset_id].samples,
            &app.session.audio_for_clip(second).unwrap().samples,
        ));
        app.perform_history_action(HistoryAction::Undo, &ctx);
        assert_eq!(app.session.project, original);
        assert!(!app.history.as_ref().unwrap().can_undo());
        app.perform_history_action(HistoryAction::Redo, &ctx);
        assert!(std::sync::Arc::ptr_eq(
            &prepared,
            &app.session
                .audio_for_clip(&app.session.project.tracks[0].clips[0])
                .unwrap()
                .samples
        ));
    }
}

#[test]
fn clip_settings_midi_group_transpose_drag_keeps_live_steps_and_one_undo() {
    let mut app = DawUi::default();
    let track = app.session.project.add_midi_track().unwrap();
    let first = app.session.project.add_midi_pattern(track, 0).unwrap();
    let second = app.session.project.add_midi_pattern(track, 96_000).unwrap();
    app.session.project.tracks[0].clips[1].transpose = -12;
    app.select_clip(second, track, false);
    app.select_clip(first, track, true);
    app.clip_settings_visible = true;
    app.timeline_catalog_visible = false;
    let ctx = context();
    frame(&mut app, &ctx, vec![]);
    let original = app.session.project.clone();
    let point = app.effects_bounds.clip_transpose.center();
    pointer(&mut app, &ctx, point, true, false);
    pointer_move(&mut app, &ctx, point + Vec2::new(20.0, 0.0), false);
    assert_eq!(app.session.project, original);
    pointer_move(&mut app, &ctx, point + Vec2::new(20.0, -2.0), false);
    assert_eq!(app.session.project.tracks[0].clips[0].transpose, 2);
    assert_eq!(app.session.project.tracks[0].clips[1].transpose, -10);
    assert!(app.job.is_none());
    pointer_move(&mut app, &ctx, point + Vec2::new(20.0, -12.0), true);
    assert_eq!(app.session.project.tracks[0].clips[0].transpose, 3);
    assert_eq!(app.session.project.tracks[0].clips[1].transpose, -9);
    assert_drag_label(&mut app, &ctx, "+3 semitones", false);
    pointer(&mut app, &ctx, point + Vec2::new(20.0, -12.0), false, false);
    app.perform_history_action(HistoryAction::Undo, &ctx);
    assert_eq!(app.session.project, original);
    assert!(!app.history.as_ref().unwrap().can_undo());
}

#[test]
fn clip_settings_group_transpose_limits_keep_intervals_and_allow_immediate_reversal() {
    for direction in [-1, 1] {
        let mut app = DawUi::default();
        let track = app.session.project.add_midi_track().unwrap();
        let first = app.session.project.add_midi_pattern(track, 0).unwrap();
        let second = app.session.project.add_midi_pattern(track, 96_000).unwrap();
        app.session.project.tracks[0].clips[1].transpose = 47 * direction;
        app.select_clip(second, track, false);
        app.select_clip(first, track, true);
        app.clip_settings_visible = true;
        app.timeline_catalog_visible = false;
        let ctx = context();
        frame(&mut app, &ctx, vec![]);
        let original = app.session.project.clone();
        let point = app.effects_bounds.clip_transpose.center();
        let sign = f32::from(direction);
        pointer(&mut app, &ctx, point, true, false);
        pointer_move(&mut app, &ctx, point - Vec2::new(0.0, 12.0 * sign), false);
        assert_eq!(app.session.project.tracks[0].clips[0].transpose, direction);
        assert_eq!(
            app.session.project.tracks[0].clips[1].transpose,
            48 * direction
        );
        pointer_move(&mut app, &ctx, point - Vec2::new(0.0, 24.0 * sign), false);
        assert_eq!(app.session.project.tracks[0].clips[0].transpose, direction);
        pointer_move(&mut app, &ctx, point - Vec2::new(0.0, 23.0 * sign), false);
        assert_eq!(app.session.project.tracks[0].clips[0].transpose, 0);
        assert_eq!(
            app.session.project.tracks[0].clips[1].transpose,
            47 * direction
        );
        pointer(
            &mut app,
            &ctx,
            point - Vec2::new(0.0, 23.0 * sign),
            false,
            false,
        );
        assert_eq!(app.session.project, original);
    }

    // Audio preview uses the same group limit, and returning to zero is a clean release.
    let (mut app, ctx, _) = mixed_prepared_group(daw_core::StretchEngine::INTEGRATED);
    app.session.project.tracks[2].clips[0].transpose = 47;
    app.history = None;
    let original = app.session.project.clone();
    let point = app.effects_bounds.clip_transpose.center();
    pointer(&mut app, &ctx, point, true, false);
    pointer_move(&mut app, &ctx, point - Vec2::new(0.0, 12.0), false);
    assert!(app.clip_transpose_drag.is_some());
    assert_eq!(app.session.project, original);
    assert_drag_label(&mut app, &ctx, "+1 semitone", false);
    pointer_move(&mut app, &ctx, point - Vec2::new(0.0, 11.0), false);
    pointer(&mut app, &ctx, point - Vec2::new(0.0, 11.0), false, false);
    assert_eq!(app.session.project, original);
    assert!(app.job.is_none());
    assert!(!app.dirty);
}

#[test]
fn clip_settings_group_selection_changes_cancel_drafts_and_transpose_previews() {
    let (mut app, ctx, ids) = mixed_prepared_group(daw_core::StretchEngine::INTEGRATED);
    let original = app.session.project.clone();
    let gain = app.effects_bounds.clip_gain;
    open_field(&mut app, &ctx, gain);
    frame(&mut app, &ctx, vec![egui::Event::Text("-9".into())]);
    // Change membership while keeping the same primary clip.
    app.selected_clips.remove(&ids[1]);
    key_press(&mut app, &ctx, egui::Key::Enter, Default::default());
    assert!(app.clip_settings_draft.is_none());
    assert_eq!(app.session.project, original);
    let point = app.effects_bounds.clip_transpose.center();
    pointer(&mut app, &ctx, point, true, false);
    pointer_move(&mut app, &ctx, point - Vec2::new(0.0, 12.0), false);
    assert!(app.clip_transpose_drag.is_some());
    app.selected_clips.insert(ids[1]);
    frame(&mut app, &ctx, vec![]);
    assert!(app.clip_transpose_drag.is_none());
    pointer(&mut app, &ctx, point - Vec2::new(0.0, 12.0), false, false);
    assert!(app.job.is_none());
    assert_eq!(app.session.project, original);
    assert!(!app.dirty);

    // Replacing an audio selection with MIDI must not resume the old pointer drag.
    let point = app.effects_bounds.clip_transpose.center();
    pointer(&mut app, &ctx, point, true, false);
    pointer_move(&mut app, &ctx, point - Vec2::new(0.0, 12.0), false);
    app.selected_clip = Some(ids[2]);
    app.selected_clips = HashSet::from([ids[2]]);
    pointer_move(&mut app, &ctx, point - Vec2::new(0.0, 24.0), false);
    pointer(&mut app, &ctx, point - Vec2::new(0.0, 24.0), false, false);
    assert!(app.job.is_none());
    assert_eq!(app.session.project, original);
    assert!(!app.dirty);
    app.selected_clip = Some(ids[0]);
    app.selected_clips = HashSet::from(ids);
    frame(&mut app, &ctx, vec![]);

    // A sideways-only audio drag must not replace differing values with the primary value.
    let point = app.effects_bounds.clip_transpose.center();
    pointer(&mut app, &ctx, point, true, false);
    pointer_move(&mut app, &ctx, point + Vec2::new(20.0, 0.0), false);
    pointer(&mut app, &ctx, point + Vec2::new(20.0, 0.0), false, false);
    assert!(app.job.is_none());
    assert_eq!(app.session.project, original);
    assert!(!app.dirty);
}

#[test]
fn clip_settings_group_transpose_failure_retains_every_selected_clip() {
    let (mut app, ctx, _) = mixed_prepared_group(daw_core::StretchEngine::INTEGRATED);
    let source = app.session.project.assets[0].id;
    let mut broken_asset = app.session.project.assets[0].clone();
    broken_asset.id = Id::new_v4();
    let mut broken_audio = app.session.audio[&source].clone();
    broken_audio.samples = std::sync::Arc::new(vec![[f32::NAN; 2]; 24000]);
    app.session.audio.insert(broken_asset.id, broken_audio);
    app.session.project.tracks[1].clips[0].asset_id = broken_asset.id;
    app.session.project.assets.push(broken_asset);
    let original = app.session.project.clone();
    let transpose = app.effects_bounds.clip_transpose;
    replace_field(&mut app, &ctx, transpose, "7", egui::Key::Enter);
    assert!(app.job.is_some());
    wait_for_save(&mut app);
    assert!(app.error.is_some());
    assert_eq!(app.session.project, original);
    assert!(!app.dirty);
    assert!(!app.history.as_ref().unwrap().can_undo());
}

#[test]
fn editor_audio_options_share_timeline_fields_layout_and_empty_selection_prompt() {
    for color_theme in [settings::ColorTheme::Dark, settings::ColorTheme::Light] {
        let (mut app, track) = fixture();
        let ctx = context();
        app.set_settings(
            &ctx,
            settings::AppSettings {
                theme: color_theme,
                ..Default::default()
            },
        );
        let clip = app.session.project.tracks[0].clips[0].id;
        app.select_clip(clip, track, false);
        app.clip_settings_visible = true;
        app.timeline_catalog_visible = false;
        let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
        let timeline_title = text_pos(&shapes, "Clip settings").unwrap();
        let fields = ["Name", "Source", "Source tempo", "Gain", "Transpose"];
        let timeline_positions = fields.map(|label| text_pos(&shapes, label).unwrap());
        let before = app.session.project.clone();
        app.dirty = false;
        app.open_overview_fixture(clip, track, &ctx);
        let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
        let editor_title = text_pos(&shapes, "Clip options").unwrap();
        for (label, timeline) in fields.into_iter().zip(timeline_positions) {
            let editor = text_pos(&shapes, label).unwrap();
            assert!(((editor.x - editor_title.x) - (timeline.x - timeline_title.x)).abs() <= 0.5);
            assert!(((editor.y - editor_title.y) - (timeline.y - timeline_title.y)).abs() <= 0.5);
        }
        assert_eq!(app.session.project, before);
        assert!(!app.dirty);
        app.selected_clip = None;
        app.selected_clips.clear();
        let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
        assert!(text_pos(&shapes, "Select a clip").is_some());
        assert!(text_pos(&shapes, "Name").is_none());
        assert_eq!(app.effects_bounds.clip_name, Rect::NOTHING);
        assert_eq!(app.effects_bounds.clip_gain, Rect::NOTHING);
        assert!(!app.dirty);
    }
}

#[test]
fn editor_clip_options_edit_name_and_group_gain_through_shared_history() {
    let (mut app, ctx, clip) = prepared_audio_fixture(daw_core::StretchEngine::INTEGRATED);
    let track = app.session.project.tracks[0].id;
    let mut second = app.session.project.tracks[0].clips[0].clone();
    second.id = Id::new_v4();
    second.start_frame = second.length_frames;
    second.gain_db = -3.0;
    let second_id = second.id;
    app.session
        .project
        .edit(Edit::InsertClip {
            track_id: track,
            clip: second,
        })
        .unwrap();
    app.history = None;
    app.open_overview_fixture(clip, track, &ctx);
    frame(&mut app, &ctx, vec![]);
    let source = app.session.project.assets.clone();
    let name = app.effects_bounds.clip_name;
    replace_field(&mut app, &ctx, name, "Editor clip", egui::Key::Enter);
    assert_eq!(app.session.project.tracks[0].clips[0].name, "Editor clip");
    app.selected_clips = [clip, second_id].into_iter().collect();
    frame(&mut app, &ctx, vec![]);
    let gain = app.effects_bounds.clip_gain;
    replace_field(&mut app, &ctx, gain, "-6", egui::Key::Enter);
    assert!(
        app.session.project.tracks[0]
            .clips
            .iter()
            .all(|c| c.gain_db == -6.0)
    );
    assert!(app.job.is_none());
    assert_eq!(app.session.project.assets, source);
    app.perform_history_action(HistoryAction::Undo, &ctx);
    assert_eq!(app.session.project.tracks[0].clips[0].gain_db, 0.0);
    assert_eq!(app.session.project.tracks[0].clips[1].gain_db, -3.0);
    assert_eq!(app.session.project.tracks[0].clips[0].name, "Editor clip");
    app.perform_history_action(HistoryAction::Redo, &ctx);
    app.set_view_mode(ViewMode::Timeline, &ctx);
    app.clip_settings_visible = true;
    frame(&mut app, &ctx, vec![]);
    assert!(
        app.session.project.tracks[0]
            .clips
            .iter()
            .all(|c| c.gain_db == -6.0)
    );
    assert_eq!(app.selected_clip, Some(clip));
}

#[test]
fn editor_audio_transpose_uses_release_only_worker_publication_and_shared_undo() {
    let (mut app, ctx, clip) = prepared_audio_fixture(daw_core::StretchEngine::INTEGRATED);
    let track = app.session.project.tracks[0].id;
    let asset = app.session.project.tracks[0].clips[0].asset_id;
    let original = app.session.audio[&asset].samples.clone();
    app.open_overview_fixture(clip, track, &ctx);
    frame(&mut app, &ctx, vec![]);
    app.dirty = false;
    let point = app.effects_bounds.clip_transpose.center();
    pointer(&mut app, &ctx, point, true, false);
    pointer_move(&mut app, &ctx, point - Vec2::new(0.0, 12.0), false);
    assert_eq!(app.session.project.tracks[0].clips[0].transpose, 0);
    assert!(app.clip_transpose_drag.is_some());
    assert!(app.job.is_none());
    assert!(!app.dirty);
    pointer(&mut app, &ctx, point - Vec2::new(0.0, 12.0), false, false);
    assert!(app.job.is_some());
    assert_eq!(app.session.project.tracks[0].clips[0].transpose, 0);
    wait_for_save(&mut app);
    assert!(app.error.is_none(), "{:?}", app.error);
    assert_eq!(app.session.project.tracks[0].clips[0].transpose, 12);
    assert_eq!(app.selected_clip, Some(clip));
    assert!(app.dirty);
    app.perform_history_action(HistoryAction::Undo, &ctx);
    assert_eq!(app.session.project.tracks[0].clips[0].transpose, 0);
    assert!(std::sync::Arc::ptr_eq(
        &original,
        &app.session.audio[&asset].samples
    ));
    app.perform_history_action(HistoryAction::Redo, &ctx);
    assert_eq!(app.session.project.tracks[0].clips[0].transpose, 12);
}

#[test]
fn editor_clip_options_cancel_drafts_and_audio_previews_on_track_or_view_switches() {
    let (mut app, ctx, clip) = prepared_audio_fixture(daw_core::StretchEngine::INTEGRATED);
    let track = app.session.project.tracks[0].id;
    let midi = app.session.project.add_midi_track().unwrap();
    app.history = None;
    app.open_overview_fixture(clip, track, &ctx);
    frame(&mut app, &ctx, vec![]);
    let before = app.session.project.clone();
    app.dirty = false;
    let name = app.effects_bounds.clip_name;
    open_field(&mut app, &ctx, name);
    frame(
        &mut app,
        &ctx,
        vec![egui::Event::Text("Uncommitted name".into())],
    );
    app.set_view_mode(ViewMode::Timeline, &ctx);
    assert!(app.clip_settings_draft.is_none());
    assert_eq!(app.session.project, before);
    frame(&mut app, &ctx, vec![]);
    for switch_track in [true, false] {
        app.open_overview_fixture(clip, track, &ctx);
        frame(&mut app, &ctx, vec![]);
        let point = app.effects_bounds.clip_transpose.center();
        let end = point - Vec2::new(0.0, 12.0);
        pointer(&mut app, &ctx, point, true, false);
        pointer_move(&mut app, &ctx, end, false);
        assert!(app.clip_transpose_drag.is_some());
        if switch_track {
            app.selected_clip = None;
            app.selected_clips.clear();
            app.select_track(midi, false);
            frame(&mut app, &ctx, vec![]);
        } else {
            app.set_view_mode(ViewMode::Timeline, &ctx);
        }
        assert!(app.clip_transpose_drag.is_none());
        pointer(&mut app, &ctx, end, false, false);
        assert!(app.job.is_none());
        assert_eq!(app.session.project, before);
        assert!(!app.dirty);
    }
}

#[test]
fn right_settings_toolbar_spans_the_workspace_and_reclaims_canvas_space() {
    for color_theme in settings::ColorTheme::ALL {
        for scale in [1.0, 1.5] {
            let (mut app, track) = fixture();
            let ctx = context();
            app.set_settings(
                &ctx,
                settings::AppSettings {
                    theme: color_theme,
                    page_frame: false,
                    ..Default::default()
                },
            );
            ctx.set_pixels_per_point(scale);
            let clip = app.session.project.tracks[0].clips[0].id;
            app.select_clip(clip, track, false);
            let before = app.session.project.clone();
            frame(&mut app, &ctx, vec![]);
            // Let egui apply the requested display scale before comparing frames.
            frame(&mut app, &ctx, vec![]);
            let canvas = app.timeline_bounds;
            let rail = app.effects_bounds.clip_settings_toolbar;
            assert_eq!(rail.width(), timeline_toolbar::WIDTH);
            assert_eq!(rail.top(), app.effects_bounds.toolbar.top() + 1.0);
            assert_eq!(rail.bottom(), app.effects_bounds.toolbar.bottom());
            assert_eq!(rail.left(), app.effects_bounds.strip.right());
            assert_eq!(canvas.right(), rail.left());
            assert_eq!(app.scrollbar_bounds.right(), canvas.right());
            assert!(rail.contains_rect(app.effects_bounds.clip_settings_toggle));
            assert!(
                !app.effects_bounds
                    .toolbar
                    .intersects(app.effects_bounds.clip_settings_toggle)
            );
            assert_eq!(
                app.effects_bounds.library_toggle.top(),
                app.effects_bounds.toolbar.top() + 7.0
            );
            let view = (app.zoom, app.scroll);
            let toggle = app.effects_bounds.clip_settings_toggle.center();
            click(&mut app, &ctx, toggle);
            assert!(app.clip_settings_visible && app.timeline_catalog_visible);
            let inspector = app.effects_bounds.clip_settings;
            assert_eq!(inspector.width(), TRACK_WIDTH);
            assert_eq!(inspector.right(), rail.left());
            assert_eq!(inspector.top(), rail.top());
            assert_eq!(inspector.bottom(), app.effects_bounds.strip.top());
            assert_eq!(app.timeline_bounds.right(), inspector.left());
            assert_eq!(app.timeline_bounds.left(), canvas.left());
            assert_eq!(app.scrollbar_bounds.right(), inspector.left());
            assert_eq!((app.zoom, app.scroll), view);
            for size in [Vec2::new(1280.0, 800.0), Vec2::new(1600.0, 900.0)] {
                frame_sized(&mut app, &ctx, vec![], size);
                assert_eq!(
                    app.effects_bounds.clip_settings_toolbar.bottom(),
                    app.effects_bounds.toolbar.bottom()
                );
                assert_eq!(
                    app.effects_bounds.clip_settings.right(),
                    app.effects_bounds.clip_settings_toolbar.left()
                );
                assert_eq!(
                    app.timeline_bounds.right(),
                    app.effects_bounds.clip_settings.left()
                );
            }
            frame(&mut app, &ctx, vec![]);
            let toggle = app.effects_bounds.clip_settings_toggle.center();
            click(&mut app, &ctx, toggle);
            assert!(!app.clip_settings_visible && app.timeline_catalog_visible);
            assert_eq!(
                app.timeline_bounds.right(),
                app.effects_bounds.clip_settings_toolbar.left()
            );
            assert!(!app.effects_bounds.clip_name.is_positive());
            let lane = app.effects_bounds.lane_toggle.center();
            click(&mut app, &ctx, lane);
            assert!(!app.effects_lane_visible());
            assert_eq!(
                app.effects_bounds.clip_settings_toolbar.bottom(),
                app.effects_bounds.toolbar.bottom()
            );
            assert_eq!(app.session.project, before);
            assert!(!app.dirty);
            for mode in [ViewMode::Edit, ViewMode::Mixer, ViewMode::Instrument] {
                app.set_view_mode(mode, &ctx);
                frame(&mut app, &ctx, vec![]);
                assert_eq!(
                    app.effects_bounds.clip_settings_toolbar.is_positive(),
                    mode != ViewMode::Edit
                );
                assert_eq!(
                    app.effects_bounds.clip_settings_toggle.is_positive(),
                    mode != ViewMode::Edit
                );
            }
        }
    }
}

#[test]
fn right_settings_rail_and_panel_exclude_timeline_input_and_file_drops() {
    let source = super::TestWav::new();
    let (mut app, track) = fixture();
    let ctx = context();
    let clip = app.session.project.tracks[0].clips[0].id;
    app.select_clip(clip, track, false);
    frame(&mut app, &ctx, vec![]);
    let toggle = app.effects_bounds.clip_settings_toggle.center();
    click(&mut app, &ctx, toggle);
    let before = app.session.project.clone();
    let rail = app.effects_bounds.clip_settings_toolbar;
    let panel = app.effects_bounds.clip_settings;
    for point in [rail.center(), panel.left_bottom() + Vec2::new(12.0, -12.0)] {
        click(&mut app, &ctx, point);
        assert_eq!(app.selected_clip, Some(clip));
        assert_eq!(app.session.project, before);
        super::file_frame(&mut app, &ctx, &source.0, point, false);
        assert!(app.file_drop_target.is_none());
        super::file_frame(&mut app, &ctx, &source.0, point, true);
        assert!(app.file_drop_target.is_none());
        assert!(app.job.is_none());
        assert_eq!(app.session.project, before);
        assert!(!app.dirty);
    }
    frame(&mut app, &ctx, vec![]);
    app.settings_open = true;
    click(&mut app, &ctx, toggle);
    assert!(app.clip_settings_visible);
    app.settings_open = false;
    frame(&mut app, &ctx, vec![]);
    click(&mut app, &ctx, toggle);
    assert!(!app.clip_settings_visible);
    assert_eq!(app.session.project, before);
}

#[test]
fn clip_channel_and_polarity_controls_follow_transpose_and_edit_groups_with_undo() {
    let (mut app, track) = fixture();
    let ctx = context();
    let first = app.session.project.tracks[0].clips[0].clone();
    let mut second = first.clone();
    second.id = Id::new_v4();
    second.start_frame = first.end();
    app.session.project.tracks[0].clips.push(second.clone());
    app.select_clip(first.id, track, false);
    app.select_clip(second.id, track, true);
    app.clip_settings_visible = true;
    frame(&mut app, &ctx, vec![]);
    let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
    let bounds = app.effects_bounds.clip_settings;
    let point = |name: &str| {
        shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Text(text)
                    if text.galley.text() == name && bounds.contains(text.pos) =>
                {
                    Some(text.pos + text.galley.size() * 0.5)
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("Missing clip control: {name}"))
    };
    assert!(point("Channels").y > point("Transpose").y);
    assert!(point("Polarity").y > point("Channels").y);
    assert!(point("Fade in").y > point("Polarity").y);
    let palette = theme::palette(&ctx);
    let selected_fill = theme::toggle_fill(palette.button_background, palette.text);
    for channel in ["L", "R"] {
        assert!(
            shapes.iter().any(|shape| {
                matches!(&shape.shape, egui::Shape::Rect(rect)
                if rect.fill == selected_fill && rect.rect.contains(point(channel)))
            }),
            "{channel} uses the neutral selected treatment"
        );
    }
    let before = app.session.project.clone();
    click(&mut app, &ctx, point("L"));
    for clip in &app.session.project.tracks[0].clips {
        assert!(!clip.channels.left);
        assert!(clip.channels.right);
        assert!(!clip.channels.inverted);
    }
    assert_eq!(app.selected_clips.len(), 2);
    click(&mut app, &ctx, point("Invert"));
    assert!(
        app.session.project.tracks[0]
            .clips
            .iter()
            .all(|clip| clip.channels.swapped)
    );
    let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
    let polarity = shapes
        .iter()
        .find_map(|shape| match &shape.shape {
            egui::Shape::Text(text)
                if text.galley.text() == "Polarity" && bounds.contains(text.pos) =>
            {
                Some(text.pos + text.galley.size() * 0.5)
            }
            _ => None,
        })
        .unwrap();
    let polarity_invert = shapes
        .iter()
        .find_map(|shape| match &shape.shape {
            egui::Shape::Text(text)
                if text.galley.text() == "Invert"
                    && bounds.contains(text.pos)
                    && (text.pos.y + text.galley.size().y * 0.5 - polarity.y).abs() < 4.0 =>
            {
                Some(text.pos + text.galley.size() * 0.5)
            }
            _ => None,
        })
        .unwrap();
    click(&mut app, &ctx, polarity_invert);
    for clip in &app.session.project.tracks[0].clips {
        assert!(!clip.channels.left);
        assert!(clip.channels.swapped);
        assert!(clip.channels.inverted);
    }
    app.perform_history_action(HistoryAction::Undo, &ctx);
    assert!(
        app.session.project.tracks[0]
            .clips
            .iter()
            .all(|clip| !clip.channels.inverted && !clip.channels.left)
    );
    app.perform_history_action(HistoryAction::Undo, &ctx);
    app.perform_history_action(HistoryAction::Undo, &ctx);
    assert_eq!(app.session.project, before);
}

#[test]
fn detected_source_tempo_is_read_only_in_clip_settings() {
    let mut app = DawUi::default();
    let ctx = context();
    let mut samples = vec![[0.0; 2]; 192_000];
    for beat in 0..8 {
        samples[400 + beat * 24_000..460 + beat * 24_000].fill([0.6, -0.6]);
    }
    let audio = daw_media::AudioData {
        sample_rate_hz: 48_000,
        samples: std::sync::Arc::new(samples),
        disk: None,
        metadata: daw_core::SourceMetadata {
            sample_rate_hz: 48_000,
            channels: 2,
            sample_format: "ieee_float".into(),
            bits_per_sample: 32,
        },
        peaks: std::sync::Arc::default(),
    };
    let clip = app
        .session
        .import_decoded(std::path::Path::new("pulse.wav"), audio, None, 0)
        .unwrap();
    let track = app.session.project.tracks[0].id;
    app.clip_settings_visible = true;
    app.select_clip(clip, track, false);
    let project = app.session.project.clone();
    let deadline = std::time::Instant::now() + Duration::from_secs(30);
    let point = loop {
        let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
        if let Some(point) = text_pos(&shapes, "≈ 120 BPM") {
            assert!(text_pos(&shapes, "Source").unwrap().y < point.y);
            break point + Vec2::new(15.0, 5.0);
        }
        assert!(
            std::time::Instant::now() < deadline,
            "{:?}",
            painted_text(&shapes)
        );
        std::thread::sleep(Duration::from_millis(10));
    };
    click(&mut app, &ctx, point);
    click(&mut app, &ctx, point);
    assert!(app.clip_settings_draft.is_none());
    assert_eq!(app.session.project, project);
    assert!(!app.dirty);
    assert!(app.output.is_none());
}
