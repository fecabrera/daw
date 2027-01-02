//! Screenshot evidence from production egui widgets without a desktop or GPU.
use super::*;
use egui::epaint::{ColorImage, Primitive};
use std::{collections::HashMap, fs, path::Path};

#[path = "workflow_units.rs"]
mod units;

const WIDTH: usize = 1280;
const HEIGHT: usize = 800;

fn collect_fixture_sources(folder: &Path) {
    let session = daw_project::Session::open(folder).unwrap();
    let outcome = session
        .source_collection_snapshot(None, 0)
        .unwrap()
        .preflight(None, &|| false)
        .unwrap()
        .into_plan()
        .unwrap()
        .execute(
            &|snapshot| snapshot.is_current(&session, None, 0),
            &|| false,
            &mut |_| Ok(()),
        )
        .unwrap();
    assert_eq!(
        outcome.status(),
        daw_project::source_collection::CollectionStatus::Committed
    );
}

fn capture_timeline_track_selection(output: &Path, demo: &Path, scale: f32) {
    let ctx = context();
    ctx.set_pixels_per_point(scale);
    let mut textures = HashMap::new();
    let mut app = DawUi {
        session: daw_project::Session::open(demo).unwrap(),
        timeline_track_size: 1.0,
        zoom: 40.0,
        ..Default::default()
    };
    let mut prefs = app.settings();
    prefs.theme = settings::ColorTheme::Graphite;
    app.set_settings(&ctx, prefs);
    app.set_effects_lane_visible(false);
    let audio = &app.session.project.tracks[0];
    let (track, clip) = (audio.id, audio.clips[0].id);
    let beat = app.session.project.add_beat_track().unwrap();
    let subtrack = daw_core::BeatSubtrack::new("Kick".into());
    let child = subtrack.id;
    app.session
        .project
        .edit(Edit::Beat {
            track_id: beat,
            edit: daw_core::BeatEdit::Add {
                subtrack: Box::new(subtrack),
                index: 0,
            },
        })
        .unwrap();
    app.session
        .project
        .edit(Edit::SetGroupCollapsed {
            track_id: beat,
            collapsed: false,
        })
        .unwrap();
    let before = app.session.project.clone();
    app.select_clip(clip, track, false);
    capture(
        &mut app,
        &ctx,
        &mut textures,
        output,
        "timeline-track-selection-before",
    );
    let (panel, lane) = {
        let (_, panel, lane) = app.timeline_beats.rows[&child];
        (panel, lane)
    };
    let track_lane = app.lane_bounds[&track];
    let track_header = Pos2::new(app.master_bounds.left() + 85.0, track_lane.top() + 16.0);
    let blank_x = app.timeline_bounds.right() - 60.0;
    let first_clip = &app.session.project.tracks[0].clips[0];
    assert!(
        app.clip_block(track_lane, first_clip, first_clip.start_frame)
            .right()
            < blank_x
    );
    let clip_position = app
        .clip_block(track_lane, first_clip, first_clip.start_frame)
        .center();
    let second = &app.session.project.tracks[1];
    let (second_track, second_clip) = (second.id, second.clips[0].id);
    let second_lane = app.lane_bounds[&second_track];
    let empty_y = (lane.bottom() + app.master_bounds.top()) * 0.5;
    let empty_header = Pos2::new(track_header.x, empty_y);
    let empty_lane = Pos2::new(blank_x, empty_y);
    let master_header = Pos2::new(track_header.x, app.master_bounds.center().y);
    let master_lane = Pos2::new(blank_x, master_header.y);
    let mut click = |app: &mut DawUi, point, stage: &str| {
        capture_ui_frames(
            &ctx,
            &mut textures,
            output,
            &format!("timeline-track-selection-{stage}"),
            [WIDTH, HEIGHT],
            &mut |frame| match frame {
                0 => vec![egui::Event::PointerMoved(point), button(point, true)],
                1 => vec![button(point, false)],
                _ => vec![],
            },
            |ui| show_capture_app(app, ui),
        );
    };
    let assert_clear = |app: &DawUi| {
        assert_eq!(app.track_context(), None);
        assert!(app.selected_tracks.is_empty() && !app.master_selected);
        assert!(!app.has_selected_beat_subtracks());
        assert!(app.selected_clip.is_none() && app.selected_clips.is_empty());
    };

    click(&mut app, track_header, "same-header");
    assert_eq!(app.selected_clips, HashSet::from([clip]));
    click(&mut app, empty_lane, "empty-lane");
    assert_clear(&app);
    click(&mut app, track_header, "track-header");
    assert_eq!(app.selected_track, Some(track));
    click(
        &mut app,
        Pos2::new(blank_x, lane.center().y),
        "subtrack-lane",
    );
    assert!(app.timeline_beat_child_selected(child));
    click(
        &mut app,
        Pos2::new(blank_x, track_lane.center().y),
        "track-lane",
    );
    assert_eq!(app.selected_track, Some(track));
    assert!(!app.has_selected_beat_subtracks());
    assert!(app.selected_clip.is_none() && app.selected_clips.is_empty());
    click(&mut app, clip_position, "clip-before-subtrack");
    assert_eq!(app.selected_clip, Some(clip));
    click(
        &mut app,
        panel.min + Vec2::new(85.0, 16.0),
        "subtrack-header",
    );
    assert!(app.timeline_beat_child_selected(child));
    assert!(app.selected_clip.is_none() && app.selected_clips.is_empty());
    app.selected_clips.insert(clip);
    app.selected_clip = Some(clip);
    click(&mut app, empty_header, "empty-header");
    assert_clear(&app);
    click(&mut app, master_header, "master-header");
    assert!(app.master_selected);
    click(&mut app, clip_position, "clip-before-master");
    assert_eq!(app.selected_track, Some(track));
    assert_eq!(app.selected_clip, Some(clip));
    click(&mut app, master_lane, "master-lane");
    assert!(app.master_selected && app.track_context().is_none());
    assert!(app.selected_clip.is_none() && app.selected_clips.is_empty());
    click(&mut app, empty_lane, "empty-after-master");
    assert_clear(&app);
    let start = Pos2::new(blank_x, track_lane.center().y);
    let end = Pos2::new(clip_position.x, second_lane.center().y);
    capture_ui_frames_after(
        &ctx,
        &mut textures,
        output,
        "timeline-track-selection-marquee-held",
        ([WIDTH, HEIGHT], 3, 0.25),
        &mut |frame| match frame {
            0 => vec![egui::Event::PointerMoved(start), button(start, true)],
            1 => vec![egui::Event::PointerMoved(end)],
            _ => vec![],
        },
        |ui| show_capture_app(&mut app, ui),
    );
    let clips = HashSet::from([clip, second_clip]);
    assert_eq!(app.selected_clips, clips);
    capture_ui_frames(
        &ctx,
        &mut textures,
        output,
        "timeline-track-selection-multi-clip",
        [WIDTH, HEIGHT],
        &mut |frame| match frame {
            0 => vec![button(end, false)],
            _ => vec![],
        },
        |ui| show_capture_app(&mut app, ui),
    );
    let tracks = HashSet::from([track, second_track]);
    assert_eq!(app.selected_clips, clips);
    assert_eq!(app.selected_tracks, tracks);
    capture_ui_frames(
        &ctx,
        &mut textures,
        output,
        "timeline-track-selection-selected-member-header",
        [WIDTH, HEIGHT],
        &mut |frame| match frame {
            0 => vec![
                egui::Event::PointerMoved(track_header),
                button(track_header, true),
            ],
            1 => vec![button(track_header, false)],
            _ => vec![],
        },
        |ui| show_capture_app(&mut app, ui),
    );
    assert_eq!(app.selected_clips, clips);
    assert_eq!(app.selected_tracks, tracks);
    assert_eq!(app.session.project.tracks, before.tracks);
}

fn capture_arrangement_blocks(
    ctx: &egui::Context,
    textures: &mut HashMap<egui::TextureId, ColorImage>,
    output: &Path,
) {
    let mut project = daw_core::Project::default();
    let bar = u64::from(project.sample_rate_hz) * 2;
    project.markers = [(0, "Intro"), (2 * bar, "Verse")]
        .into_iter()
        .map(|(start_frame, name)| daw_core::ArrangementMarker {
            id: Id::new_v4(),
            name: name.into(),
            start_frame,
            length_frames: Some(2 * bar),
        })
        .collect();
    project.timing.signatures = [(0, 4), (2 * bar, 3)]
        .into_iter()
        .map(|(start_frame, numerator)| daw_core::SignatureEvent {
            id: Id::new_v4(),
            start_frame,
            signature: daw_core::TimeSignature {
                numerator,
                denominator: 4,
            },
        })
        .collect();
    project.timing.tempos = [(0, 120.0), (bar, 97.25)]
        .into_iter()
        .map(|(start_frame, bpm)| daw_core::TempoEvent {
            // The outgoing copy has a smaller UUID. Its on-screen order must follow the map.
            id: if start_frame == 0 {
                Id::new_v4()
            } else {
                Id::from_u128(u128::MAX)
            },
            start_frame,
            bpm,
        })
        .collect();
    project.display.arrangement_expanded = true;
    project.validate().unwrap();
    if let Some(root) = std::env::var_os("DAW_WORKFLOW_UNIT_FIXTURES") {
        let directory = PathBuf::from(root).join("arrangement-borders");
        fs::create_dir_all(&directory).unwrap();
        serde_json::to_writer(
            fs::File::create(directory.join("project.json")).unwrap(),
            &project,
        )
        .unwrap();
    }
    let mut app = DawUi::default();
    app.session.project = project;
    app.arrangement.collapsed = false;
    capture(
        &mut app,
        ctx,
        textures,
        output,
        "timeline-arrangement-borders",
    );
    app.session.project.transport.r#loop.enabled = true;
    capture(&mut app, ctx, textures, output, "timeline-loop-active");
    app.session.project.transport.r#loop.enabled = false;
    let ruler = app.arrangement.ruler_bounds;
    let start = Pos2::new(ruler.left() + app.zoom, ruler.bottom() + 16.0);
    let end = start + Vec2::new(app.zoom, 0.0);
    capture_ui_at_size(
        ctx,
        textures,
        output,
        "timeline-arrangement-drag",
        [WIDTH, HEIGHT],
        vec![
            egui::Event::PointerMoved(start),
            button(start, true),
            egui::Event::PointerMoved(end),
        ],
        |ui| show_capture_app(&mut app, ui),
    );
    assert_eq!(app.session.project.markers[0].start_frame, 0);
    frame(
        &mut app,
        ctx,
        vec![
            egui::Event::Key {
                key: egui::Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Default::default(),
            },
            button(end, false),
        ],
    );
    let width = Vec2::new(WIDTH as f32, HEIGHT as f32);
    let shapes = frame_shapes(&mut app, ctx, vec![], width);
    let ruler = app.arrangement.ruler_bounds;
    let tempo_top = ruler.bottom() + range_selection::LANE_HEIGHT;
    let tempo_range = tempo_top..tempo_top + crate::arrangement::TEMPO_LANE_HEIGHT;
    let x = ruler.left() + app.musical_timeline().pixel_at_frame(bar) as f32;
    let node = shapes
        .iter()
        .find_map(|shape| match &shape.shape {
            egui::Shape::Circle(circle)
                if circle.radius == 3.0
                    && (circle.center.x - x).abs() < 0.1
                    && tempo_range.contains(&circle.center.y) =>
            {
                Some(circle.center)
            }
            _ => None,
        })
        .expect("visible tempo point");
    let empty = node + Vec2::new(app.zoom, 0.0);
    let original = app.session.project.tempo_events();
    for (pointer, name) in [(node, "point"), (empty, "preview")] {
        capture_ui_at_size(
            ctx,
            textures,
            output,
            &format!("timeline-tempo-{name}"),
            [WIDTH, HEIGHT],
            vec![egui::Event::PointerMoved(pointer)],
            |ui| show_capture_app(&mut app, ui),
        );
        assert_eq!(app.session.project.tempo_events(), original);
    }
    capture_ui_frames_after(
        ctx,
        textures,
        output,
        "timeline-tempo-inserted",
        ([WIDTH, HEIGHT], 6, 0.05),
        &mut |step| match step {
            0 | 2 => vec![button(empty, true)],
            1 | 3 => vec![button(empty, false)],
            _ => vec![],
        },
        |ui| show_capture_app(&mut app, ui),
    );
    let inserted = app.session.project.tempo_events();
    assert_eq!(inserted.len(), 3);
    assert_eq!(inserted[2].bpm, original[1].bpm);
    let point = Pos2::new(
        ruler.left()
            + app
                .musical_timeline()
                .pixel_at_frame(inserted[2].start_frame) as f32,
        node.y,
    );
    for _ in 0..60 {
        frame(&mut app, ctx, vec![]);
    }
    capture_ui_frames_after(
        ctx,
        textures,
        output,
        "timeline-tempo-removed",
        ([WIDTH, HEIGHT], 6, 0.05),
        &mut |step| match step {
            0 => vec![egui::Event::PointerMoved(point), button(point, true)],
            2 => vec![button(point, true)],
            1 | 3 => vec![button(point, false)],
            _ => vec![],
        },
        |ui| show_capture_app(&mut app, ui),
    );
    assert_eq!(app.session.project.tempo_events(), original);
    let option = egui::Modifiers {
        alt: true,
        ..Default::default()
    };
    let destination = node - Vec2::new(0.0, 12.0);
    capture_ui_frames(
        ctx,
        textures,
        output,
        "timeline-tempo-copy",
        [WIDTH, HEIGHT],
        &mut |step| match step {
            0 => vec![
                egui::Event::ModifiersChanged(option),
                egui::Event::PointerMoved(node),
                button(node, true),
            ],
            1 => vec![egui::Event::PointerMoved(destination)],
            2 => vec![
                button(destination, false),
                egui::Event::ModifiersChanged(Default::default()),
            ],
            _ => vec![],
        },
        |ui| show_capture_app(&mut app, ui),
    );
    let copied = app.session.project.tempo_events();
    assert_eq!(&copied[..2], original.as_slice());
    assert_eq!(copied[2].start_frame, copied[1].start_frame);
    assert_eq!(copied[2].bpm, 109.0);
    let shapes = frame_shapes(&mut app, ctx, vec![], width);
    let ruler = app.arrangement.ruler_bounds;
    let x = ruler.left() + app.musical_timeline().pixel_at_frame(copied[1].start_frame) as f32;
    let merge_source = shapes
        .iter()
        .filter_map(|shape| match &shape.shape {
            egui::Shape::Circle(circle)
                if circle.radius == 3.0
                    && (circle.center.x - x).abs() < 0.1
                    && tempo_range.contains(&circle.center.y)
                    && circle.stroke.is_empty() =>
            {
                Some(circle.center)
            }
            _ => None,
        })
        .max_by(|a, b| a.y.total_cmp(&b.y))
        .expect("visible lower Tempo point");
    let merge_destination = merge_source - Vec2::new(0.0, 12.0);
    capture_ui_frames_after(
        ctx,
        textures,
        output,
        "timeline-tempo-merged",
        ([WIDTH, HEIGHT], 6, 0.05),
        &mut |step| match step {
            0 => vec![egui::Event::PointerMoved(merge_source)],
            1 => vec![button(merge_source, true)],
            2 => vec![egui::Event::PointerMoved(merge_destination)],
            3 => vec![button(merge_destination, false)],
            _ => vec![],
        },
        |ui| show_capture_app(&mut app, ui),
    );
    let merged = app.session.project.tempo_events();
    assert_eq!(
        merged.len(),
        original.len(),
        "Tempo drop published {merged:?}"
    );
    assert_eq!(merged[0], original[0]);
    assert_eq!(merged[1].id, copied[2].id);
    assert_eq!(merged[1].bpm, copied[2].bpm);
    let zoom = app.zoom;
    let offset = app.scroll;
    capture_ui_frames(
        ctx,
        textures,
        output,
        "timeline-arrangement-navigation",
        [WIDTH, HEIGHT],
        &mut |step| match step {
            0 => trackpad_scroll(empty, Vec2::new(-36.0, 0.0)),
            1 => vec![egui::Event::Zoom(1.25)],
            _ => vec![],
        },
        |ui| show_capture_app(&mut app, ui),
    );
    assert!(app.zoom > zoom && app.scroll > offset);
    assert_eq!(app.session.project.tempo_events(), merged);
}

fn capture_clip_release(
    ctx: &egui::Context,
    textures: &mut HashMap<egui::TextureId, ColorImage>,
    output: &Path,
) {
    for duplicate in [false, true] {
        let (mut app, source) = fixture();
        let destination = app.session.project.add_track().unwrap();
        let clip = &mut app.session.project.tracks[0].clips[0];
        let wave = TestWav::new();
        app.session
            .audio
            .insert(clip.asset_id, daw_media::decode_wav(&wave.0).unwrap());
        clip.start_frame = frames(2.0);
        clip.length_frames = frames(1.0);
        let action = if duplicate { "duplicate" } else { "move" };
        if !duplicate {
            app.arrangement.collapsed = false;
            app.session
                .project
                .markers
                .push(daw_core::ArrangementMarker {
                    id: Id::new_v4(),
                    start_frame: 0,
                    name: "Intro".into(),
                    length_frames: Some(frames(2.0)),
                });
        }
        capture(
            &mut app,
            ctx,
            textures,
            output,
            &format!("timeline-clip-{action}-before"),
        );
        if !duplicate {
            let ruler = app.arrangement.ruler_bounds;
            let marker = Pos2::new(ruler.left() + 35.0, ruler.bottom() + 12.0);
            frame(
                &mut app,
                ctx,
                vec![egui::Event::PointerMoved(marker), button(marker, true)],
            );
            frame(&mut app, ctx, vec![button(marker, false)]);
            assert!(app.arrangement_has_focus(ctx));
        }
        let origin = app.lane_bounds[&source].min + Vec2::new(app.zoom * 2.0 + 20.0, 12.0);
        let target = Pos2::new(
            origin.x + app.zoom,
            app.lane_bounds[&destination].top() + 12.0,
        );
        let modifiers = egui::Modifiers {
            alt: duplicate && cfg!(target_os = "macos"),
            ctrl: duplicate && !cfg!(target_os = "macos"),
            ..Default::default()
        };
        frame(
            &mut app,
            ctx,
            vec![
                egui::Event::PointerMoved(origin),
                button_with_modifiers(origin, true, modifiers),
            ],
        );
        for (stage, mut events) in [
            ("preview", vec![egui::Event::PointerMoved(target)]),
            (
                "committed",
                vec![button_with_modifiers(target, false, modifiers)],
            ),
        ] {
            events.insert(0, egui::Event::ModifiersChanged(modifiers));
            capture_ui_at_size(
                ctx,
                textures,
                output,
                &format!("timeline-clip-{action}-{stage}"),
                [WIDTH, HEIGHT],
                events,
                |ui| show_capture_app(&mut app, ui),
            );
        }
        assert_eq!(
            app.session.project.tracks[1].clips[0].start_frame,
            frames(3.0)
        );
        assert_eq!(
            app.session.project.tracks[0].clips.len(),
            usize::from(duplicate)
        );
        frame(
            &mut app,
            ctx,
            vec![egui::Event::ModifiersChanged(egui::Modifiers::NONE)],
        );
    }
}

fn capture_pending_tempo(
    ctx: &egui::Context,
    textures: &mut HashMap<egui::TextureId, ColorImage>,
    output: &Path,
) {
    let (mut app, _file) = super::background_audio::tempo_preparation_fixture();
    capture(
        &mut app,
        ctx,
        textures,
        output,
        "timeline-tempo-preparation-before",
    );
    let mut events = app.session.project.tempo_events();
    let added = Id::new_v4();
    events.push(daw_core::TempoEvent {
        id: added,
        start_frame: 48_000,
        bpm: 90.0,
    });
    app.edit(Edit::SetTempoEvents { events });
    let worker = app
        .job
        .take()
        .expect("Tempo fixture must wait for audio preparation");
    let (hold, pending) = mpsc::channel();
    app.job = Some(pending);
    capture(
        &mut app,
        ctx,
        textures,
        output,
        "timeline-tempo-update-pending",
    );
    let preview = app
        .arrangement
        .pending_tempo_points
        .clone()
        .expect("visible Tempo preview");
    assert!(
        preview
            .iter()
            .any(|point| point.id == added && point.bpm == 90.0)
    );
    assert!(
        !app.session
            .project
            .tempo_events()
            .iter()
            .any(|point| point.id == added)
    );
    app.job = Some(worker);
    drop(hold);
    let deadline = std::time::Instant::now() + Duration::from_secs(30);
    while app.job.is_some() {
        assert!(
            std::time::Instant::now() < deadline,
            "Tempo capture preparation did not finish"
        );
        app.poll();
        std::thread::yield_now();
    }
    assert_eq!(app.session.project.tempo_events(), preview);
}

#[test]
#[ignore = "run through tools/check_workflows.py to collect screenshots"]
fn capture_workflow_evidence() {
    let output =
        PathBuf::from(std::env::var_os("DAW_WORKFLOW_SCREENSHOTS").expect("evidence path"));
    assert!(output.is_absolute() && output.is_dir());
    let ctx = context();
    let scale = std::env::var("DAW_WORKFLOW_DISPLAY_SCALE")
        .ok()
        .and_then(|scale| scale.parse::<f32>().ok())
        .filter(|scale| (1.0..=4.0).contains(scale))
        .unwrap_or(1.0);
    ctx.set_pixels_per_point(scale);
    let demo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/demo");
    let mut app = DawUi {
        session: daw_project::Session::open(&demo).unwrap(),
        ..Default::default()
    };
    let mut clip_power = DawUi {
        session: daw_project::Session::open(&demo).unwrap(),
        ..DawUi::default()
    };
    let [(first_track, first), (second_track, second)] = std::array::from_fn(|index| {
        let track = &clip_power.session.project.tracks[index];
        (track.id, track.clips[0].id)
    });
    clip_power.select_clip(first, first_track, false);
    clip_power.select_clip(second, second_track, true);
    let power_ctx = context();
    power_ctx.set_pixels_per_point(scale);
    let mut power_textures = HashMap::new();
    for stage in ["before", "disabled", "enabled"] {
        if stage != "before" {
            clip_power.perform_clip_menu_action(ClipMenuAction::ToggleMuted, &power_ctx);
        }
        assert!(clip_power.session.project.tracks.iter().all(|track| {
            track.clips.iter().all(|clip| {
                clip.muted == (stage == "disabled" && [first, second].contains(&clip.id))
            })
        }));
        capture(
            &mut clip_power,
            &power_ctx,
            &mut power_textures,
            &output,
            &format!("timeline-clip-power-{stage}"),
        );
    }
    capture_input_monitoring(scale, &output);
    app.settings.page_frame = false;
    let midi = app.session.project.add_midi_track().unwrap();
    let midi_clip = app.session.project.add_midi_pattern(midi, 0).unwrap();
    let beat = app.session.project.add_beat_track().unwrap();
    let beat_clip = app.session.project.add_beat_pattern(beat, 0).unwrap();
    let midi_track = app
        .session
        .project
        .tracks
        .iter_mut()
        .find(|track| track.id == midi)
        .unwrap();
    midi_track.instrument = Some(daw_core::OscillatorSettings::default().into());
    midi_track.effects = vec![
        daw_core::EffectInstance::auto_filter(),
        daw_core::EffectInstance::compressor(),
    ];
    app.session.project.validate().unwrap();
    app.select_track(midi, false);
    app.set_effects_lane_visible(true);
    let mut textures = HashMap::new();

    #[cfg(target_os = "linux")]
    titlebar::enable_linux_custom(&ctx);
    let titlebar_style = app.settings.titlebar;
    for (style, name) in [
        (settings::TitlebarStyle::Custom, "toolbar-custom-titlebar"),
        (settings::TitlebarStyle::Native, "toolbar-native-titlebar"),
    ] {
        app.settings.titlebar = style;
        capture(&mut app, &ctx, &mut textures, &output, name);
    }
    app.settings.titlebar = titlebar_style;
    let original_settings = app.settings();
    let mut light_settings = original_settings.clone();
    light_settings.theme = settings::ColorTheme::Light;
    app.set_settings(&ctx, light_settings);
    capture(
        &mut app,
        &ctx,
        &mut textures,
        &output,
        "toolbar-timeline-light",
    );
    app.set_settings(&ctx, original_settings);

    capture_arrangement_blocks(&ctx, &mut textures, &output);
    capture_pending_tempo(&ctx, &mut textures, &output);
    capture_timeline_track_selection(&output, &demo, scale);

    app.set_effects_lane_visible(false);
    for (size, height, image) in [
        (1.0, 42.0, "timeline-track-height-42"),
        (0.0, 22.0, "timeline-track-height-22"),
    ] {
        app.timeline_track_size = size;
        capture(&mut app, &ctx, &mut textures, &output, image);
        assert_eq!(app.lane_bounds[&midi].height(), height);
    }
    app.timeline_track_size = 2.0;
    app.set_effects_lane_visible(true);

    for (view, name) in [
        (ViewMode::Timeline, "timeline"),
        (ViewMode::Instrument, "instrument"),
        (ViewMode::Mixer, "mixer"),
    ] {
        app.set_view_mode(view, &ctx);
        assert_eq!(app.view_mode, view);
        for (panel, label) in [
            (ViewPanel::EffectsCatalog, "effects"),
            (ViewPanel::Components, "components"),
            (ViewPanel::Chords, "chords"),
            (ViewPanel::Sources, "sources"),
        ] {
            if !app.view_panel_selected(panel) {
                app.toggle_view_panel(panel, &ctx);
            }
            assert!(app.view_panel_selected(panel));
            capture(
                &mut app,
                &ctx,
                &mut textures,
                &output,
                &format!("{name}-{label}"),
            );
            if view == ViewMode::Timeline && panel == ViewPanel::Sources {
                app.settings.page_frame = true;
                capture(
                    &mut app,
                    &ctx,
                    &mut textures,
                    &output,
                    "page-frame-effects-lane",
                );
                app.settings.page_frame_width = 16;
                app.settings.page_frame_corners = 20;
                capture(&mut app, &ctx, &mut textures, &output, "page-frame-custom");
                let defaults = settings::AppSettings::default();
                app.settings.page_frame_width = defaults.page_frame_width;
                app.settings.page_frame_corners = defaults.page_frame_corners;
                app.settings.page_frame = false;
            }
        }
    }

    let original = app.session.project.clone();
    let route = Id::new_v4();
    app.session
        .project
        .edit(Edit::Batch(vec![
            Edit::AddReturn {
                track_id: route,
                name: "Return 1".into(),
            },
            Edit::SetTrackSends {
                track_id: midi,
                sends: vec![daw_core::TrackSend::new(route)],
            },
        ]))
        .unwrap();
    let track = app
        .session
        .project
        .tracks
        .iter_mut()
        .find(|track| track.id == midi)
        .unwrap();
    *track.effects[1].unit.enabled_mut().unwrap() = false;
    app.set_effects_lane_visible(false);
    capture(&mut app, &ctx, &mut textures, &output, "mixer-effect-stack");
    app.set_effects_lane_visible(true);
    app.session.project = original;

    let saved_settings = app.settings();
    let saved_track_size = app.timeline_track_size;
    app.timeline_track_size = 2.0;
    for (accent, name) in [
        (settings::AccentColor::SoundDeskLime, "lime"),
        (settings::AccentColor::Red, "red"),
    ] {
        let mut prefs = saved_settings.clone();
        prefs.accent = accent;
        app.set_settings(&ctx, prefs);
        for (view, label) in [(ViewMode::Timeline, "tracks"), (ViewMode::Mixer, "mixer")] {
            app.set_view_mode(view, &ctx);
            capture(
                &mut app,
                &ctx,
                &mut textures,
                &output,
                &format!("accent-{name}-{label}"),
            );
        }
    }
    app.set_settings(&ctx, saved_settings);
    app.timeline_track_size = saved_track_size;

    capture(
        &mut app,
        &ctx,
        &mut textures,
        &output,
        "mixer-resize-before",
    );
    let fader = app.mixer_faders[&None].height();
    super::mixer::drag_mixer_divider(&mut app, &ctx, 42.0);
    assert!(app.mixer_faders[&None].height() < fader);
    capture(&mut app, &ctx, &mut textures, &output, "mixer-resize-after");
    super::mixer::drag_mixer_divider(&mut app, &ctx, -39.0);
    assert_eq!(app.settings().mixer_fader_height_points, Some(150));
    app.settings.mixer_fader_height_points = None;

    for (theme, name) in [
        (settings::ColorTheme::Dark, "dark"),
        (settings::ColorTheme::Light, "light"),
        (settings::ColorTheme::Silver, "silver"),
        (settings::ColorTheme::Graphite, "graphite"),
        (settings::ColorTheme::Midnight, "midnight"),
    ] {
        let mut prefs = app.settings();
        prefs.theme = theme;
        app.set_settings(&ctx, prefs);
        assert_eq!(app.settings().theme, theme);
        capture(
            &mut app,
            &ctx,
            &mut textures,
            &output,
            &format!("mixer-theme-{name}"),
        );
    }

    let mut prefs = app.settings();
    prefs.theme = settings::ColorTheme::Graphite;
    prefs.page_frame = true;
    app.set_settings(&ctx, prefs);
    app.set_theme_directory(&ctx, Some(output.join("Themes")), |_| Ok(()));
    app.open_settings();
    assert!(app.application_settings_open());
    assert!(!app.settings_enabled());
    app.hosting.scan.available = true;
    app.hosting.scan.inventory = [
        ("Example EQ.vst3", daw_plugin_host::ScanState::Ready),
        (
            "Example Compressor.vst3",
            daw_plugin_host::ScanState::Quarantined(
                "The plug-in scanner exited with status 1.".into(),
            ),
        ),
    ]
    .into_iter()
    .map(|(name, state)| crate::plugin_settings::InventoryEntry {
        name: name.into(),
        path: format!("/Plug-ins/{name}"),
        state,
    })
    .collect();
    for group in settings::Group::ALL {
        app.settings_window.select_group(group);
        let label = group.label().to_ascii_lowercase().replace(' ', "-");
        capture(
            &mut app,
            &ctx,
            &mut textures,
            &output,
            &format!("settings-{label}"),
        );
    }
    app.settings_window
        .select_group(settings::Group::Appearance);
    app.settings.page_frame = false;
    capture(
        &mut app,
        &ctx,
        &mut textures,
        &output,
        "settings-appearance-frame-off",
    );
    app.close_application_settings();
    assert!(!app.application_settings_open());
    app.set_view_mode(ViewMode::Timeline, &ctx);
    app.set_timeline_editor_visible(false);
    app.set_effects_lane_visible(false);
    let audio = &app.session.project.tracks[0];
    let (audio_track, audio_clip) = (audio.id, audio.clips[0].id);
    app.select_clip(audio_clip, audio_track, false);
    app.clip_settings_visible = true;
    capture(
        &mut app,
        &ctx,
        &mut textures,
        &output,
        "timeline-clip-options",
    );
    app.clip_settings_visible = false;
    app.open_clip_editor(audio_clip, audio_track, &ctx);
    capture(
        &mut app,
        &ctx,
        &mut textures,
        &output,
        "timeline-audio-editor",
    );
    let original = app.session.project.tracks[0].clips[0].clone();
    let (zoom, fitted) = (app.midi_editor.content.zoom, app.midi_editor.content.fitted);
    let repeated = &mut app.session.project.tracks[0].clips[0];
    repeated.repeat = Some(daw_core::ClipLoop {
        length_frames: original.length_frames,
        phase_frame: 0,
    });
    repeated.length_frames *= 2;
    app.session.project.validate().unwrap();
    app.midi_editor.content.fitted = false;
    app.midi_editor.content.zoom *= 0.45;
    capture(
        &mut app,
        &ctx,
        &mut textures,
        &output,
        "timeline-audio-editor-repeat",
    );
    app.session.project.tracks[0].clips[0] = original;
    app.midi_editor.content.zoom = zoom;
    app.midi_editor.content.fitted = fitted;
    let notes = [
        (0, 60, 32),
        (240, 62, 64),
        (480, 64, 100),
        (480, 67, 78),
        (720, 65, 127),
    ]
    .into_iter()
    .map(|(start_tick, pitch, velocity)| daw_core::MidiNote {
        id: Id::new_v4(),
        start_tick,
        length_ticks: 220,
        pitch,
        velocity,
    })
    .collect();
    app.session
        .project
        .edit(Edit::ReplaceMidiPattern {
            clip_id: midi_clip,
            pattern: daw_core::MidiPattern {
                length_ticks: 960,
                notes,
            },
        })
        .unwrap();
    app.select_clip(midi_clip, midi, false);
    capture(
        &mut app,
        &ctx,
        &mut textures,
        &output,
        "timeline-midi-editor",
    );
    app.settings.page_frame = true;
    capture(
        &mut app,
        &ctx,
        &mut textures,
        &output,
        "page-frame-midi-editor",
    );
    app.settings.page_frame = false;
    frame(&mut app, &ctx, vec![]);
    let vertical_rail = app.midi_editor.content.bounds.right_center() - Vec2::new(2.0, 0.0);
    capture_ui_at_size(
        &ctx,
        &mut textures,
        &output,
        "timeline-midi-scrollbar-hover",
        [WIDTH, HEIGHT],
        vec![egui::Event::PointerMoved(vertical_rail)],
        |ui| show_capture_app(&mut app, ui),
    );
    let velocity_lane = app.midi_editor.velocity_lane_bounds;
    let grid = app.midi_editor.content.bounds;
    let horizontal_rail = velocity_lane.center_bottom() - Vec2::new(0.0, 2.0);
    capture_ui_at_size(
        &ctx,
        &mut textures,
        &output,
        "timeline-midi-horizontal-scrollbar-hover",
        [WIDTH, HEIGHT],
        vec![egui::Event::PointerMoved(horizontal_rail)],
        |ui| show_capture_app(&mut app, ui),
    );
    assert_eq!(app.midi_editor.velocity_lane_bounds, velocity_lane);
    assert_eq!(app.midi_editor.content.bounds, grid);
    assert_eq!(
        app.midi_editor.content.scrollbar_bounds.bottom(),
        velocity_lane.bottom()
    );
    let ruler = app.midi_editor.content.ruler;
    let start = Pos2::new(ruler.left() + 10.0, ruler.bottom() - 5.0);
    let target = Pos2::new(ruler.center().x, start.y);
    let saved = app.session.project.transport.playhead_frame;
    capture_ui_at_size(
        &ctx,
        &mut textures,
        &output,
        "timeline-midi-editor-playhead-preview",
        [WIDTH, HEIGHT],
        vec![button(start, true), egui::Event::PointerMoved(target)],
        |ui| show_capture_app(&mut app, ui),
    );
    assert!(app.midi_editor.content.playhead_drag.frame().is_some());
    assert_eq!(app.session.project.transport.playhead_frame, saved);
    frame(
        &mut app,
        &ctx,
        vec![
            egui::Event::Key {
                key: egui::Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            },
            button(target, false),
        ],
    );
    app.midi_editor.content.zoom *= 2.0;
    app.midi_editor.content.scroll += 0.25;
    app.midi_editor.pitch_zoom = 0.75;
    capture(
        &mut app,
        &ctx,
        &mut textures,
        &output,
        "piano-viewport-before",
    );
    let piano_position = |app: &DawUi| {
        (
            app.midi_editor.content.scroll,
            app.midi_editor.content.zoom,
            app.midi_editor.piano_scroll_offset(),
        )
    };
    let position = piano_position(&app);
    app.set_timeline_editor_visible(false);
    frame(&mut app, &ctx, vec![]);
    app.set_timeline_editor_visible(true);
    capture(
        &mut app,
        &ctx,
        &mut textures,
        &output,
        "piano-viewport-reopened",
    );
    assert_eq!(piano_position(&app), position);

    let beat_track = app
        .session
        .project
        .tracks
        .iter_mut()
        .find(|track| track.id == beat)
        .unwrap();
    let rows = &mut beat_track.beat.as_mut().unwrap().subtracks;
    rows.extend((1..=16).map(|row| daw_core::BeatSubtrack::new(format!("Subtrack {row}"))));
    let mut pattern = daw_core::BeatPattern::default();
    for (row, tick) in rows.iter().zip((0..3840).step_by(240)) {
        pattern = pattern.with_step(row.id, tick, Some(100)).unwrap();
    }
    app.session
        .project
        .edit(Edit::ReplaceBeatPattern {
            clip_id: beat_clip,
            pattern,
        })
        .unwrap();
    app.open_clip_editor(beat_clip, beat, &ctx);
    capture(
        &mut app,
        &ctx,
        &mut textures,
        &output,
        "timeline-beat-editor",
    );
    app.open_clip_editor(midi_clip, midi, &ctx);
    capture(
        &mut app,
        &ctx,
        &mut textures,
        &output,
        "piano-viewport-returned",
    );
    assert_eq!(piano_position(&app), position);
    for (name, track, clip, other_track, other_clip) in [
        ("audio", audio_track, audio_clip, beat, beat_clip),
        ("beat", beat, beat_clip, audio_track, audio_clip),
    ] {
        app.open_clip_editor(clip, track, &ctx);
        capture_ui_at_size(
            &ctx,
            &mut textures,
            &output,
            &format!("{name}-viewport-initial"),
            [WIDTH, HEIGHT],
            vec![egui::Event::PointerGone],
            |ui| show_capture_app(&mut app, ui),
        );
        app.midi_editor.content.zoom *= 2.0;
        app.midi_editor.content.scroll += 0.25;
        if name == "audio" {
            app.midi_editor.waveform_zoom = 1.75;
        } else {
            app.midi_editor.content.vertical_scroll = 72.0;
        }
        let position = |app: &DawUi| {
            let content = &app.midi_editor.content;
            (
                content.scroll,
                content.zoom,
                content.vertical_scroll,
                app.midi_editor.waveform_zoom,
            )
        };
        capture(
            &mut app,
            &ctx,
            &mut textures,
            &output,
            &format!("{name}-viewport-before"),
        );
        let before = position(&app);
        app.set_timeline_editor_visible(false);
        capture(
            &mut app,
            &ctx,
            &mut textures,
            &output,
            &format!("{name}-viewport-closed"),
        );
        app.set_timeline_editor_visible(true);
        capture(
            &mut app,
            &ctx,
            &mut textures,
            &output,
            &format!("{name}-viewport-reopened"),
        );
        assert_eq!(position(&app), before);
        app.open_clip_editor(other_clip, other_track, &ctx);
        capture(
            &mut app,
            &ctx,
            &mut textures,
            &output,
            &format!("{name}-viewport-switched"),
        );
        app.open_clip_editor(clip, track, &ctx);
        capture(
            &mut app,
            &ctx,
            &mut textures,
            &output,
            &format!("{name}-viewport-returned"),
        );
        assert_eq!(position(&app), before);
    }
    let fixture_root = PathBuf::from(std::env::var_os("DAW_WORKFLOW_UNIT_FIXTURES").unwrap());
    let fixture = fixture_root.join("editor-viewports-egui");
    app.display_save_snapshot().unwrap().save(&fixture).unwrap();
    collect_fixture_sources(&fixture);
    let saved = app.midi_editor.saved_viewports();
    let project = app.session.clone();
    let mut reopened = DawUi::default();
    reopened.set_settings(
        &ctx,
        settings::AppSettings::from_json(Some(&app.settings().to_json())),
    );
    reopened.install_loaded_session(project, false);
    for (name, track, clip) in [
        ("audio", audio_track, audio_clip),
        ("midi", midi, midi_clip),
        ("beat", beat, beat_clip),
    ] {
        reopened.open_clip_editor(clip, track, &ctx);
        capture(
            &mut reopened,
            &ctx,
            &mut textures,
            &output,
            &format!("{name}-viewport-project-reopened"),
        );
        assert_eq!(reopened.midi_editor.saved_viewports(), saved);
    }
    // Preserve the handoff evidence above before exercising intentional refits.
    reopened.timeline_track_size = 0.0;
    for (name, track, clip) in [
        ("audio", audio_track, audio_clip),
        ("midi", midi, midi_clip),
        ("beat", beat, beat_clip),
    ] {
        reopened.open_clip_editor(clip, track, &ctx);
        capture(
            &mut reopened,
            &ctx,
            &mut textures,
            &output,
            &format!("{name}-double-click-before"),
        );
        let lane = reopened.lane_bounds[&track];
        let data = reopened
            .session
            .project
            .tracks
            .iter()
            .find(|row| row.id == track)
            .unwrap()
            .clips
            .iter()
            .find(|c| c.id == clip)
            .unwrap();
        let block = reopened
            .clip_block(lane, data, data.start_frame)
            .intersect(lane);
        assert!(block.is_positive());
        let point = block.center();
        let before = reopened.midi_editor.content.zoom;
        capture_ui_frames_after(
            &ctx,
            &mut textures,
            &output,
            &format!("{name}-double-click-fitted"),
            ([WIDTH, HEIGHT], 7, 0.05),
            &mut |frame| match frame {
                0 => vec![egui::Event::PointerMoved(point)],
                1 | 3 => vec![button(point, true)],
                2 | 4 => vec![button(point, false)],
                _ => vec![],
            },
            |ui| show_capture_app(&mut reopened, ui),
        );
        let content = &reopened.midi_editor.content;
        assert_eq!(content.clip, Some(clip));
        assert_ne!(
            content.zoom, before,
            "{name} double-click must change the restored zoom"
        );
        assert_eq!(content.zoom, content.fit_zoom);
        assert_eq!(content.scroll, content.start);
    }
    app.select_clip(beat_clip, beat, false);
    app.open_project_settings();
    capture(&mut app, &ctx, &mut textures, &output, "project-settings");
    app.cancel_project_prompt();
    let mut prefs = app.settings();
    prefs.record_recent_project(&demo, &app.session.project.name);
    app.set_settings(&ctx, prefs);
    app.show_recent_projects();
    capture(&mut app, &ctx, &mut textures, &output, "open-recent");
    let folder = super::SaveLocation::new();
    let mut new_project = DawUi::default();
    new_project.set_settings(&ctx, app.settings());
    new_project.save(false);
    assert!(new_project.project_name_dialog.is_some());
    new_project.save_named("First Save".into(), Some(folder.0.clone()));
    super::wait_for_save(&mut new_project);
    assert!(new_project.error.is_none(), "{:?}", new_project.error);
    assert_eq!(new_project.recent_projects()[0].name, "First Save");
    new_project.show_recent_projects();
    capture(
        &mut new_project,
        &ctx,
        &mut textures,
        &output,
        "open-recent-after-save",
    );

    let mut settings = daw_unit_core::AudioSidechain::new(daw_core::Id::from_u128(1));
    settings.invert = true;
    settings.attack_ms = 0.0;
    settings.release_ms = 0.0;
    let mut follower = daw_unit_core::SidechainFollower::new(
        settings,
        daw_unit_core::ProcessingContext {
            sample_rate_hz: 48_000,
            max_block_frames: 64,
        },
    );
    for amplitude in [0.05, 0.4, 0.2] {
        follower.feed([amplitude; 2]);
    }
    capture_ui(&ctx, &mut textures, &output, "sidechain-response", |ui| {
        ui.allocate_ui(Vec2::new(250.0, 188.0), |ui| {
            ui.set_width(250.0);
            crate::audio_sidechain_graph::show(ui, &settings, Some(follower.readings()));
        });
    });
    app.session.project.validate().unwrap();
    let capture_ctx = context();
    capture_ctx.set_pixels_per_point(scale);
    let mut editing_textures = HashMap::new();
    super::effects::check_effect_lane_editing(|app, name| {
        capture(app, &capture_ctx, &mut editing_textures, &output, name);
    });
    check_track_panel_keyboard(|app, name| {
        capture(app, &capture_ctx, &mut editing_textures, &output, name);
    });
    let mut layer_app = DawUi::default();
    let track = layer_app.session.project.add_midi_track().unwrap();
    layer_app.select_track(track, false);
    layer_app.set_view_mode(ViewMode::Instrument, &capture_ctx);
    layer_app.set_instrument_subview(
        crate::instrument_workspace::InstrumentSubview::Layer,
        &capture_ctx,
    );
    capture(
        &mut layer_app,
        &capture_ctx,
        &mut editing_textures,
        &output,
        "instrument-layer-add-before",
    );
    let add_tab = layer_app.instrument_catalog_bounds.layer_add_tab;
    assert!(add_tab.is_positive());
    let add = add_tab.center();
    capture_ui_frames(
        &capture_ctx,
        &mut editing_textures,
        &output,
        "instrument-layer-add-after",
        [WIDTH, HEIGHT],
        &mut |settle| match settle {
            0 => vec![egui::Event::PointerMoved(add), button(add, true)],
            1 => vec![button(add, false)],
            _ => vec![],
        },
        |ui| show_capture_app(&mut layer_app, ui),
    );
    let layers = &layer_app
        .session
        .project
        .instrument_settings(track)
        .unwrap()
        .layers;
    assert_eq!(layers.len(), 2);
    assert_eq!(layer_app.instrument_ui.layer_page, Some(layers[1].id));
    assert_eq!(layer_app.instrument_ui.selected_layer, Some(layers[1].id));
    let mut mixer_app = DawUi::default();
    let first = mixer_app.session.project.add_track().unwrap();
    let second = mixer_app.session.project.add_midi_track().unwrap();
    let mixer_ctx = context();
    mixer_ctx.set_pixels_per_point(scale);
    mixer_app.set_view_mode(ViewMode::Mixer, &mixer_ctx);
    // Reuse the input context so the held-pointer preview remains visible.
    let mut drag_textures = HashMap::new();
    super::mixer::drag_mixer_track(&mut mixer_app, &mixer_ctx, second, first, |app, name| {
        if name == "mixer-track-drag-after" {
            // The released drag selects a track and paints its name in the Effects Lane.
            // The input harness discards the texture updates from that frame.
            let result_ctx = context();
            result_ctx.set_pixels_per_point(scale);
            capture(app, &result_ctx, &mut HashMap::new(), &output, name);
        } else {
            capture(app, &mixer_ctx, &mut drag_textures, &output, name);
        }
    });
    println!("EDITING PASS mixer-track-drag");
    let mut nested_app = DawUi::default();
    let nested_ctx = context();
    nested_ctx.set_pixels_per_point(scale);
    let mut nested_textures = HashMap::new();
    super::mixer::drag_nested_mixer_track(&mut nested_app, &nested_ctx, |app, name| {
        capture(app, &nested_ctx, &mut nested_textures, &output, name);
    });
    super::track_sends::check_mixer_stack_overflow(|app, interaction, name| {
        let screenshot = context();
        screenshot.set_pixels_per_point(scale);
        screenshot.memory_mut(|memory| *memory = interaction.memory(Clone::clone));
        fonts::configure(&screenshot);
        let events = interaction
            .input(|input| input.pointer.latest_pos())
            .map(egui::Event::PointerMoved)
            .into_iter()
            .collect();
        capture_ui_at_size(
            &screenshot,
            &mut HashMap::new(),
            &output,
            name,
            [1280, 950],
            events,
            |ui| show_capture_app(app, ui),
        );
    });
    let stack_ctx = context();
    stack_ctx.set_pixels_per_point(scale);
    let stack_result_ctx = context();
    stack_result_ctx.set_pixels_per_point(scale);
    let mut stack_textures = HashMap::new();
    super::mixer::check_mixer_effect_drag(&stack_ctx, |app, name| {
        if name == "mixer-effect-drag-after" {
            // The input harness discards the textures allocated when the Effects Lane opens.
            capture(app, &stack_result_ctx, &mut HashMap::new(), &output, name);
        } else {
            capture(app, &stack_ctx, &mut stack_textures, &output, name);
        }
    });
    println!("EDITING PASS mixer-effect-drag");
    for item in ["effects-add", "effects-reorder", "effects-delete"] {
        println!("EDITING PASS {item}");
    }
    check_editing();
    let (mut grouped, _, _, _) = super::track_groups::grouped_fixture();
    let group_ctx = context();
    group_ctx.set_pixels_per_point(scale);
    let mut group_textures = HashMap::new();
    capture(
        &mut grouped,
        &group_ctx,
        &mut group_textures,
        &output,
        "timeline-group-gutter-before",
    );
    grouped.set_view_mode(ViewMode::Mixer, &group_ctx);
    capture(
        &mut grouped,
        &group_ctx,
        &mut group_textures,
        &output,
        "mixer-aligned-headers",
    );
    let release_ctx = context();
    release_ctx.set_pixels_per_point(scale);
    capture_clip_release(&release_ctx, &mut HashMap::new(), &output);
    let drop_ctx = context();
    drop_ctx.set_pixels_per_point(scale);
    let (mut drop_app, _, _, last) = view_panels::timeline_drop_space_fixture(&drop_ctx);
    let mut drop_textures = HashMap::new();
    capture(
        &mut drop_app,
        &drop_ctx,
        &mut drop_textures,
        &output,
        "timeline-drop-space-initial",
    );
    let track_height = drop_app.track_row_height();
    let old_limit = (drop_app.lane_bounds[&last].bottom() - drop_app.master_bounds.top()).max(0.0);
    for (name, offset) in [
        ("timeline-drop-space-before", old_limit),
        ("timeline-drop-space", old_limit + track_height),
    ] {
        drop_app.track_scroll_restore = Some(offset);
        capture(&mut drop_app, &drop_ctx, &mut drop_textures, &output, name);
    }
    let gap = drop_app.master_bounds.top() - drop_app.lane_bounds[&last].bottom();
    assert!((gap - track_height).abs() <= 1.0, "Trailing space: {gap}");
    capture_knob_release(scale, &output);
    capture_eq_handle_menu(scale, &output);
    capture_eq_handle_selection(scale, &output);
    units::capture_units(&ctx, &mut textures, &output);
}

fn eq_handle_fixture(configure: impl FnOnce(&mut daw_core::MultibandEqSettings)) -> DawUi {
    let mut app = DawUi::default();
    let track = app.session.project.add_track().unwrap();
    let mut effect = daw_core::EffectInstance::multiband_equalizer();
    let daw_core::EffectSettings::MultibandEq(settings) = &mut effect.unit else {
        unreachable!()
    };
    configure(settings);
    app.session.project.tracks[0].effects.push(effect);
    app.select_track(track, false);
    app.set_effects_lane_visible(true);
    app
}

fn capture_input_monitoring(scale: f32, output: &Path) {
    for (view, name) in [
        (ViewMode::Timeline, "timeline"),
        (ViewMode::Mixer, "mixer"),
        (ViewMode::Instrument, "instrument"),
    ] {
        let mut app = DawUi::default();
        let a = app.session.project.add_track().unwrap();
        let b = app.session.project.add_track().unwrap();
        let ctx = context();
        ctx.set_pixels_per_point(scale);
        app.set_view_mode(view, &ctx);
        app.select_track(a, false);
        let mut textures = HashMap::new();
        capture(
            &mut app,
            &ctx,
            &mut textures,
            output,
            &format!("{name}-input-monitor-before"),
        );
        for index in 0..2 {
            let track = &app.session.project.tracks[index];
            let mut arm = app.midi_arm(track).unwrap();
            assert!(!arm.armed && !arm.monitor);
            arm.monitor = true;
            app.apply_midi_arm(track.id, Some(arm));
        }
        app.select_track(b, false);
        assert!(app.session.project.tracks.iter().all(|track| {
            app.midi_arm(track)
                .is_some_and(|arm| arm.monitor && !arm.armed)
        }));
        capture(
            &mut app,
            &ctx,
            &mut textures,
            output,
            &format!("{name}-input-monitor-after"),
        );
        for id in [a, b] {
            let track = app
                .session
                .project
                .tracks
                .iter()
                .find(|track| track.id == id)
                .unwrap();
            let mut arm = app.midi_arm(track).unwrap();
            arm.monitor = false;
            app.apply_midi_arm(id, Some(arm));
        }
        assert!(
            app.session
                .project
                .tracks
                .iter()
                .all(|track| { app.midi_arm(track).is_some_and(|arm| !arm.monitor) })
        );
        capture(
            &mut app,
            &ctx,
            &mut textures,
            output,
            &format!("{name}-input-monitor-off"),
        );
        let midi = app.session.project.add_midi_track().unwrap();
        app.select_track(midi, false);
        assert!(
            app.midi_arm(app.session.project.tracks.last().unwrap())
                .unwrap()
                .monitor
        );
        for (monitor, mode) in [
            (true, daw_core::MidiMonitor::On),
            (false, daw_core::MidiMonitor::Off),
        ] {
            let mut arm = app
                .midi_arm(app.session.project.tracks.last().unwrap())
                .unwrap();
            arm.monitor = monitor;
            arm.monitor_changed = true;
            app.apply_midi_arm(midi, Some(arm));
            let track = app.session.project.tracks.last().unwrap();
            assert_eq!(track.midi_options.monitor, mode);
            let state = if monitor { "on" } else { "off" };
            capture(
                &mut app,
                &ctx,
                &mut textures,
                output,
                &format!("{name}-midi-input-monitor-{state}"),
            );
        }
    }
}

fn capture_eq_handle_menu(scale: f32, output: &Path) {
    for (enabled, state) in [(true, "enabled"), (false, "disabled")] {
        let ctx = context();
        ctx.set_pixels_per_point(scale);
        let mut textures = HashMap::new();
        let mut app = eq_handle_fixture(|settings| settings.bands[0].enabled = enabled);
        capture(
            &mut app,
            &ctx,
            &mut textures,
            output,
            &format!("eq-handle-{state}"),
        );
        let point = app.effects_bounds.multiband_eq_units[0].graph.nodes[0].center();
        capture_ui_frames(
            &ctx,
            &mut textures,
            output,
            &format!("eq-handle-{state}-menu"),
            [WIDTH, HEIGHT],
            &mut |frame| {
                if frame > 1 {
                    return vec![];
                }
                vec![
                    egui::Event::PointerMoved(point),
                    egui::Event::PointerButton {
                        pos: point,
                        button: egui::PointerButton::Secondary,
                        pressed: frame == 0,
                        modifiers: Default::default(),
                    },
                ]
            },
            |ui| show_capture_app(&mut app, ui),
        );
    }
}

fn capture_eq_handle_selection(scale: f32, output: &Path) {
    let ctx = context();
    ctx.set_pixels_per_point(scale);
    let mut textures = HashMap::new();
    let mut app = eq_handle_fixture(|settings| {
        settings.bands.push(daw_core::MultibandEqBand {
            frequency_hz: 3400.0,
            gain_db: 4.0,
            ..Default::default()
        });
    });
    // Lay out the graph before reading the handle positions.
    capture(
        &mut app,
        &ctx,
        &mut textures,
        output,
        "eq-handle-unselected",
    );
    for (index, shift, count, name) in [
        (0, false, 1, "eq-handle-single-selected"),
        (1, true, 2, "eq-handle-multiple-selected"),
        (1, true, 1, "eq-handle-toggled-off"),
    ] {
        let point = app.effects_bounds.multiband_eq_units[0].graph.nodes[index].center();
        let modifiers = egui::Modifiers {
            shift,
            ..Default::default()
        };
        capture_ui_frames(
            &ctx,
            &mut textures,
            output,
            name,
            [WIDTH, HEIGHT],
            &mut |frame| {
                if frame > 1 {
                    return vec![];
                }
                vec![
                    egui::Event::ModifiersChanged(modifiers),
                    egui::Event::PointerMoved(point),
                    egui::Event::PointerButton {
                        pos: point,
                        button: egui::PointerButton::Primary,
                        pressed: frame == 0,
                        modifiers,
                    },
                ]
            },
            |ui| show_capture_app(&mut app, ui),
        );
        assert_eq!(
            app.effects_bounds.multiband_eq_units[0]
                .graph
                .selected_handles
                .len(),
            count
        );
    }
    let graph = &app.effects_bounds.multiband_eq_units[0].graph;
    let left = graph.nodes[0].center();
    let right = graph.nodes[1].center();
    let start = Pos2::new(left.x - 13.0, left.y.min(right.y) - 13.0);
    let bottom = left.y.max(right.y) + 13.0;
    for (shift, end, count, name) in [
        (
            false,
            Pos2::new(right.x + 13.0, bottom),
            2,
            "eq-handle-marquee",
        ),
        (
            true,
            Pos2::new(left.x + 13.0, bottom),
            1,
            "eq-handle-marquee-toggle",
        ),
    ] {
        let modifiers = egui::Modifiers {
            shift,
            ..Default::default()
        };
        let button = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers,
        };
        capture_ui_frames(
            &ctx,
            &mut textures,
            output,
            name,
            [WIDTH, HEIGHT],
            &mut |frame| match frame {
                0 => vec![
                    egui::Event::ModifiersChanged(modifiers),
                    egui::Event::PointerMoved(start),
                    button(start, true),
                ],
                1 => vec![egui::Event::PointerMoved(end)],
                _ => vec![],
            },
            |ui| show_capture_app(&mut app, ui),
        );
        assert_eq!(
            app.effects_bounds.multiband_eq_units[0]
                .graph
                .selected_handles
                .len(),
            count
        );
        frame(&mut app, &ctx, vec![button(end, false)]);
        assert_eq!(
            app.effects_bounds.multiband_eq_units[0]
                .graph
                .selected_handles
                .len(),
            count
        );
    }
}

fn capture_knob_release(scale: f32, output: &Path) {
    let ctx = context();
    ctx.set_pixels_per_point(scale);
    let mut textures = HashMap::new();
    let mut app = DawUi::default();
    let track = app.session.project.add_midi_track().unwrap();
    app.select_track(track, false);
    app.set_view_mode(ViewMode::Instrument, &ctx);
    app.set_instrument_subview(
        crate::instrument_workspace::InstrumentSubview::Sources,
        &ctx,
    );
    let glide = |app: &DawUi| {
        app.session
            .project
            .instrument_settings(track)
            .unwrap()
            .layers[0]
            .oscillator_glide
    };
    let initial = glide(&app);
    capture(&mut app, &ctx, &mut textures, output, "knob-before-drag");
    let knob = app.midi_editor.oscillator_glide_bounds;
    assert!(knob.is_positive());
    let start = knob.center();
    let end = start - Vec2::Y * 20.0;
    capture_ui_frames(
        &ctx,
        &mut textures,
        output,
        "knob-drag-preview",
        [WIDTH, HEIGHT],
        &mut |frame| match frame {
            0 => vec![egui::Event::PointerMoved(start), button(start, true)],
            1 => vec![egui::Event::PointerMoved(end)],
            _ => Vec::new(),
        },
        |ui| show_capture_app(&mut app, ui),
    );
    assert_eq!(glide(&app), initial);
    capture_ui_at_size(
        &ctx,
        &mut textures,
        output,
        "knob-drag-committed",
        [WIDTH, HEIGHT],
        vec![button(end, false)],
        |ui| show_capture_app(&mut app, ui),
    );
    assert!(glide(&app).glide_time_ms > initial.glide_time_ms);
}

fn check_editing() {
    use super::{
        beat, midi, mixer, mixer_beat, placement_overwrite, track_groups, track_shortcuts,
        view_panels,
    };

    let cases: &[(&str, fn())] = &[
        (
            "place-audio",
            view_panels::source_and_arranged_clip_drags_share_timeline_preview_and_empty_lane,
        ),
        (
            "create-midi",
            midi::empty_midi_lane_double_click_creates_one_beat_without_switching_views,
        ),
        (
            "create-beat",
            beat::beat_creation_uses_the_same_action_and_dynamic_pattern_label,
        ),
        ("move-clip", || {
            placement_overwrite::moving_into_a_clip_previews_both_survivors_and_commits_only_on_release();
            super::clip_move_preview_is_painted_at_the_drop_position_without_editing_the_project();
        }),
        (
            "trim-clip",
            super::clip_trim_preview_shows_the_waveform_and_matches_the_committed_range,
        ),
        (
            "stretch-clip",
            super::modified_clip_edges_stretch_with_preview_snap_and_background_commit,
        ),
        ("tracks-timeline", || {
            mixer::check_track_lifecycle(ViewMode::Timeline);
            track_shortcuts::add_track_menus_create_audio_or_midi_on_release();
            track_shortcuts::rename_shortcut_uses_the_existing_editor_in_both_views();
            track_groups::pointer_track_drops_commit_on_release_and_escape_keeps_the_original_tree(
            );
            track_shortcuts::track_menu_deletes_single_or_multiple_tracks_through_the_shared_action(
            );
        }),
        ("tracks-mixer", || {
            mixer::check_track_lifecycle(ViewMode::Mixer);
            track_shortcuts::rename_shortcut_uses_the_existing_editor_in_both_views();
        }),
        ("tracks-instrument", || {
            mixer::check_track_lifecycle(ViewMode::Instrument);
            midi::instrument_track_rename_shortcut_uses_native_and_keyboard_dispatch();
        }),
        ("beat-subtracks", || {
            beat::editor_subtrack_headers_live_in_the_left_panel_and_share_the_instrument_plus();
            beat::editor_blank_subtrack_header_double_click_renames_without_changing_mix();
            beat::editor_subtrack_reorder_owns_its_release_with_tracks_open_or_closed();
            beat::command_delete_removes_selected_subtracks_from_timeline_and_beat_editor();
            mixer_beat::beat_mixer_tracks_current_lane_order_and_removal_without_stale_strip_ids();
        }),
        ("instrument-layers", || {
            beat::selected_subtrack_adds_layers_from_its_layer_tabs();
            midi::layer_headers_preview_and_commit_reorders_and_cancel_invalid_drops();
            midi::layer_and_envelope_removal_keep_other_layers_and_guard_the_last_layer();
        }),
    ];
    for (name, check) in cases {
        check();
        println!("EDITING PASS {name}");
    }
}

#[test]
fn track_panel_arrows_navigate_in_all_views() {
    check_track_panel_keyboard(|_, _| {});
}

fn check_track_panel_keyboard(mut capture: impl FnMut(&mut DawUi, &str)) {
    for (view, name) in [
        (ViewMode::Timeline, "timeline"),
        (ViewMode::Instrument, "instrument"),
        (ViewMode::Mixer, "mixer"),
    ] {
        let mut app = DawUi::default();
        let first = app.session.project.add_midi_track().unwrap();
        let clip = app.session.project.add_midi_pattern(first, 0).unwrap();
        let group = app.session.project.add_group_track().unwrap();
        app.session
            .project
            .add_track_in_group(group, daw_core::TrackKind::Midi)
            .unwrap();
        app.session
            .project
            .edit(daw_core::Edit::SetGroupCollapsed {
                track_id: group,
                collapsed: true,
            })
            .unwrap();
        let second = app.session.project.add_midi_track().unwrap();
        let ctx = context();
        app.set_view_mode(view, &ctx);
        let shapes = frame_shapes(
            &mut app,
            &ctx,
            vec![],
            Vec2::new(WIDTH as f32, HEIGHT as f32),
        );
        let title = &app.session.project.tracks[0].name;
        let name_point = shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Text(text) if text.galley.text() == title => {
                    Some(text.pos + text.galley.size() * 0.5)
                }
                _ => None,
            })
            .expect("visible track name");
        let pos = if view == ViewMode::Mixer {
            let header =
                DawUi::mixer_track_header(app.mixer_bounds[&first], app.mixer_gutter_height());
            Pos2::new(header.right() - 2.0, header.center().y)
        } else {
            name_point
        };
        frame(
            &mut app,
            &ctx,
            vec![egui::Event::PointerMoved(pos), button(pos, true)],
        );
        frame(&mut app, &ctx, vec![button(pos, false)]);
        assert_eq!(app.selected_track, Some(first), "{name}");
        app.select_clip(clip, first, false);
        let before = app.session.project.clone();
        capture(&mut app, &format!("{name}-tracks-keyboard-before"));
        for (key, selected) in [
            (egui::Key::ArrowRight, group),
            (egui::Key::ArrowDown, second),
            (egui::Key::ArrowDown, second),
            (egui::Key::ArrowUp, group),
            (egui::Key::ArrowLeft, first),
            (egui::Key::ArrowDown, group),
            (egui::Key::ArrowDown, second),
        ] {
            frame(
                &mut app,
                &ctx,
                vec![egui::Event::Key {
                    key,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                }],
            );
            assert_eq!(app.selected_track, Some(selected), "{name} {key:?}");
            assert!(
                app.selected_clip.is_none() && app.selected_clips.is_empty(),
                "{name} {key:?}"
            );
        }
        assert_eq!(before, app.session.project);
        capture(&mut app, &format!("{name}-tracks-keyboard-after"));
    }
}

fn capture(
    app: &mut DawUi,
    ctx: &egui::Context,
    textures: &mut HashMap<egui::TextureId, ColorImage>,
    output: &Path,
    name: &str,
) {
    capture_ui(ctx, textures, output, name, |ui| show_capture_app(app, ui));
}

fn show_capture_app(app: &mut DawUi, ui: &mut egui::Ui) {
    // Match the macOS desktop host. Its AppKit menu is outside the capture.
    #[cfg(target_os = "macos")]
    app.use_native_menu();
    app.show(ui);
}

#[cfg(target_os = "macos")]
#[test]
fn capture_uses_macos_menu_host() {
    let ctx = context();
    let mut app = DawUi::default();
    app.settings.titlebar = settings::TitlebarStyle::Native;
    let input = || egui::RawInput {
        screen_rect: Some(Rect::from_min_size(
            Pos2::ZERO,
            Vec2::new(WIDTH as f32, HEIGHT as f32),
        )),
        ..Default::default()
    };
    let has_file_menu = |frame: &egui::FullOutput| {
        frame.shapes.iter().any(
            |shape| matches!(&shape.shape, egui::Shape::Text(text) if text.galley.text() == "File"),
        )
    };
    let mut fallback = ctx.run_ui(input(), |ui| app.show(ui));
    fallback.textures_delta.clear();
    assert!(has_file_menu(&fallback));
    let mut capture = ctx.run_ui(input(), |ui| show_capture_app(&mut app, ui));
    capture.textures_delta.clear();
    assert!(!has_file_menu(&capture));
}

fn capture_ui(
    ctx: &egui::Context,
    textures: &mut HashMap<egui::TextureId, ColorImage>,
    output: &Path,
    name: &str,
    draw: impl FnMut(&mut egui::Ui),
) {
    capture_ui_at_size(
        ctx,
        textures,
        output,
        name,
        [WIDTH, HEIGHT],
        Vec::new(),
        draw,
    );
}

fn capture_ui_at_size(
    ctx: &egui::Context,
    textures: &mut HashMap<egui::TextureId, ColorImage>,
    output: &Path,
    name: &str,
    size: [usize; 2],
    mut events: Vec<egui::Event>,
    draw: impl FnMut(&mut egui::Ui),
) {
    capture_ui_frames(
        ctx,
        textures,
        output,
        name,
        size,
        &mut |_| std::mem::take(&mut events),
        draw,
    );
}

fn capture_ui_frames(
    ctx: &egui::Context,
    textures: &mut HashMap<egui::TextureId, ColorImage>,
    output: &Path,
    name: &str,
    size: [usize; 2],
    events: &mut dyn FnMut(usize) -> Vec<egui::Event>,
    draw: impl FnMut(&mut egui::Ui),
) {
    capture_ui_frames_after(ctx, textures, output, name, (size, 3, 0.25), events, draw);
}

fn capture_ui_frames_after(
    ctx: &egui::Context,
    textures: &mut HashMap<egui::TextureId, ColorImage>,
    output: &Path,
    name: &str,
    ([logical_width, logical_height], frames, interval): ([usize; 2], usize, f64),
    events: &mut dyn FnMut(usize) -> Vec<egui::Event>,
    mut draw: impl FnMut(&mut egui::Ui),
) {
    for settle in 0..frames {
        let time = ctx.input(|input| input.time) + interval;
        let mut frame = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(
                    Pos2::ZERO,
                    Vec2::new(logical_width as f32, logical_height as f32),
                )),
                time: Some(time),
                events: events(settle),
                ..Default::default()
            },
            &mut draw,
        );
        for (id, update) in frame
            .textures_delta
            .set
            .iter()
            .flat_map(|(id, updates)| updates.iter().map(move |update| (id, update)))
        {
            let egui::ImageData::Color(image) = &update.image;
            if let Some([x, y]) = update.pos {
                let texture = textures
                    .get_mut(id)
                    .expect("texture update before allocation");
                for row in 0..image.size[1] {
                    let start = (row + y) * texture.size[0] + x;
                    let width = image.size[0];
                    texture.pixels[start..start + width]
                        .copy_from_slice(&image.pixels[row * width..(row + 1) * width]);
                }
            } else {
                textures.insert(*id, (**image).clone());
            }
        }

        if settle + 1 == frames {
            let primitives = ctx.tessellate(frame.shapes, frame.pixels_per_point);
            assert!(!primitives.is_empty(), "no UI rendered for {name}");
            let scale = frame.pixels_per_point;
            let width = (logical_width as f32 * scale).round() as usize;
            let height = (logical_height as f32 * scale).round() as usize;
            let bounds = Rect::from_min_max(Pos2::ZERO, Pos2::new(width as f32, height as f32));
            let mut pixels = vec![[0.0; 3]; width * height];
            for primitive in primitives {
                let Primitive::Mesh(mesh) = primitive.primitive else {
                    panic!("unsupported paint callback in {name}");
                };
                let texture = &textures[&mesh.texture_id];
                let clip = Rect::from_min_max(
                    primitive.clip_rect.min * scale,
                    primitive.clip_rect.max * scale,
                )
                .intersect(bounds);
                for triangle in mesh.indices.chunks_exact(3) {
                    let vertices = [triangle[0], triangle[1], triangle[2]].map(|index| {
                        let mut vertex = mesh.vertices[index as usize];
                        vertex.pos *= scale;
                        vertex
                    });
                    paint_triangle(&mut pixels, width, vertices, clip, texture);
                }
            }
            let data: Vec<u8> = pixels
                .into_iter()
                .flatten()
                .map(|value| value.round() as u8)
                .collect();
            assert!(
                data.iter().any(|value| *value > 128),
                "blank screenshot for {name}"
            );
            let image = output.join(format!("{name}.png"));
            fs::create_dir_all(image.parent().unwrap()).unwrap();
            let file = fs::File::create(image).unwrap();
            let mut encoder = png::Encoder::new(file, width as u32, height as u32);
            encoder.set_color(png::ColorType::Rgb);
            encoder.set_depth(png::BitDepth::Eight);
            encoder
                .write_header()
                .unwrap()
                .write_image_data(&data)
                .unwrap();
            println!("SCREENSHOT {name}.png");
        }
        for id in &frame.textures_delta.free {
            textures.remove(id);
        }
        frame.textures_delta.clear();
    }
}

fn paint_triangle(
    pixels: &mut [[f32; 3]],
    stride: usize,
    vertices: [egui::epaint::Vertex; 3],
    clip: Rect,
    texture: &ColorImage,
) {
    let [a, b, c] = vertices.map(|vertex| vertex.pos);
    let cross = |a: Vec2, b: Vec2| a.x * b.y - a.y * b.x;
    let area = cross(b - a, c - a);
    if area.abs() < 0.0001 {
        return;
    }
    let x0 = a.x.min(b.x).min(c.x).floor().max(clip.min.x.ceil()) as usize;
    let x1 = a.x.max(b.x).max(c.x).ceil().min(clip.max.x.ceil()) as usize;
    let y0 = a.y.min(b.y).min(c.y).floor().max(clip.min.y.ceil()) as usize;
    let y1 = a.y.max(b.y).max(c.y).ceil().min(clip.max.y.ceil()) as usize;
    let colors = vertices.map(|vertex| vertex.color.to_array());

    for y in y0..y1 {
        for x in x0..x1 {
            let point = Pos2::new(x as f32 + 0.5, y as f32 + 0.5);
            let second = cross(point - a, c - a) / area;
            let third = cross(b - a, point - a) / area;
            let weights = [1.0 - second - third, second, third];
            if weights.iter().any(|weight| *weight < 0.0) {
                continue;
            }
            let uv = vertices
                .iter()
                .zip(weights)
                .fold(Vec2::ZERO, |uv, (vertex, weight)| {
                    uv + vertex.uv.to_vec2() * weight
                });
            let [width, height] = texture.size;
            let tx = ((uv.x * width as f32) as usize).min(width - 1);
            let ty = ((uv.y * height as f32) as usize).min(height - 1);
            let texel = texture.pixels[ty * width + tx].to_array();
            let channel = |index: usize| {
                let tint: f32 = colors
                    .iter()
                    .zip(weights)
                    .map(|(color, weight)| f32::from(color[index]) * weight)
                    .sum();
                f32::from(texel[index]) * tint / 255.0
            };
            let opacity = channel(3) / 255.0;
            for (index, destination) in pixels[y * stride + x].iter_mut().enumerate() {
                *destination = channel(index) + (1.0 - opacity) * *destination;
            }
        }
    }
}
