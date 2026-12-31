use super::*;
use crate::mixer::ViewMode;

fn click(app: &mut DawUi, ctx: &egui::Context, point: Pos2) {
    frame(
        app,
        ctx,
        vec![egui::Event::PointerMoved(point), button(point, true)],
    );
    frame(app, ctx, vec![button(point, false)]);
}

fn label_rect(shapes: &[egui::epaint::ClippedShape], panel: Rect, label: &str) -> Rect {
    shapes
        .iter()
        .find_map(|shape| match &shape.shape {
            egui::Shape::Text(t) if t.galley.text() == label => {
                let rect = t.galley.rect.translate(t.pos.to_vec2());
                panel.contains_rect(rect).then_some(rect)
            }
            _ => None,
        })
        .expect("label inside track header")
}

#[test]
fn timeline_size_does_not_change_regular_editor_overviews_or_project_data() {
    assert!(!DawUi::default().track_rows_collapsed());
    for color_theme in [
        settings::ColorTheme::Dark,
        settings::ColorTheme::Light,
        settings::ColorTheme::Silver,
    ] {
        for scale in [1.0, 1.5] {
            let (mut app, audio) = fixture();
            let midi = app.session.project.add_midi_track().unwrap();
            let ctx = context();
            app.set_settings(
                &ctx,
                settings::AppSettings {
                    theme: color_theme,
                    ..Default::default()
                },
            );
            ctx.set_pixels_per_point(scale);
            frame(&mut app, &ctx, vec![]);
            frame(&mut app, &ctx, vec![]);
            assert_eq!(app.lane_bounds[&audio].height(), track_rows::REGULAR_HEIGHT);
            assert!(app.track_rows_bounds.right() < app.fit_all_bounds.left());
            let before = app.session.project.clone();
            let selection = (
                app.selected_track,
                app.selected_clip,
                app.selected_clips.clone(),
            );
            let viewport = (app.zoom, app.scroll);
            let toggle = app.track_rows_bounds.center();
            click(&mut app, &ctx, toggle);
            let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
            assert!(app.track_rows_collapsed());
            assert!(!shapes.iter().any(|shape| matches!(&shape.shape,
                egui::Shape::Circle(c) if app.master_bounds.contains(c.center))));
            for track in [audio, midi] {
                let lane = app.lane_bounds[&track];
                assert_eq!(lane.height(), MASTER_HEIGHT);
                let header = Rect::from_min_size(
                    lane.min - Vec2::new(TIMELINE_HEADER_SPAN, 0.0),
                    Vec2::new(TRACK_WIDTH, MASTER_HEIGHT),
                );
                assert_header_meter_insets(&shapes, header, &ctx);
                let mute = label_rect(&shapes, header, "M");
                let solo = label_rect(&shapes, header, "S");
                assert!(mute.right() <= solo.left());
                assert!((mute.center().y - header.center().y).abs() < 0.1);
                assert!((solo.center().y - header.center().y).abs() < 0.1);
            }
            assert_eq!(
                app.lane_bounds[&audio].bottom(),
                app.lane_bounds[&midi].top()
            );
            assert_eq!(app.session.project, before);
            assert_eq!(
                (
                    app.selected_track,
                    app.selected_clip,
                    app.selected_clips.clone()
                ),
                selection
            );
            assert_eq!((app.zoom, app.scroll), viewport);
            assert!(!app.dirty);
            for track in [audio, midi] {
                app.select_track(track, false);
                app.selected_clip = None;
                app.set_view_mode(ViewMode::Edit, &ctx);
                let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
                let header = app.midi_editor.track_header_bounds;
                assert_eq!(header.height(), ROW_HEIGHT);
                assert_eq!(app.midi_editor.track_bounds.height(), ROW_HEIGHT);
                assert_header_meter_insets(&shapes, header, &ctx);
                assert!(
                    app.midi_editor
                        .track_mix_bounds
                        .iter()
                        .all(|rect| header.contains_rect(*rect))
                );
                assert_eq!(app.track_rows_bounds, Rect::NOTHING);
            }
            app.set_view_mode(ViewMode::Timeline, &ctx);
            frame(&mut app, &ctx, vec![]);
            assert_eq!(app.lane_bounds[&audio].height(), MASTER_HEIGHT);
            assert_eq!(app.session.project, before);
            assert!(!app.dirty);
            for view in [ViewMode::Mixer, ViewMode::Instrument] {
                app.set_view_mode(view, &ctx);
                frame(&mut app, &ctx, vec![]);
                if view == ViewMode::Instrument {
                    assert!(app.track_rows_bounds.is_positive());
                    assert_eq!(app.lane_bounds[&audio].height(), MASTER_HEIGHT);
                } else {
                    assert_eq!(app.track_rows_bounds, Rect::NOTHING);
                }
            }
        }
    }
}

#[test]
fn compact_headers_keep_mixing_controls_and_drop_targets_on_their_track() {
    for editor in [false, true] {
        let (mut app, track) = fixture();
        let other = app.session.project.add_track().unwrap();
        let ctx = context();
        app.select_track(track, false);
        app.timeline_track_size = 1.0;
        if editor {
            app.set_view_mode(ViewMode::Edit, &ctx);
        }
        let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
        let panel = if editor {
            app.midi_editor.track_header_bounds
        } else {
            let lane = app.lane_bounds[&track];
            Rect::from_min_size(
                lane.min - Vec2::new(TIMELINE_HEADER_SPAN, 0.0),
                Vec2::new(TRACK_WIDTH, MASTER_HEIGHT),
            )
        };
        for label in ["M", "S"] {
            click(&mut app, &ctx, label_rect(&shapes, panel, label).center());
        }
        assert!(app.session.project.tracks[0].muted);
        assert!(app.session.project.tracks[0].soloed);
        assert_eq!(
            shapes.iter().any(|shape| matches!(&shape.shape,
            egui::Shape::Circle(c) if panel.contains(c.center))),
            editor
        );
        assert_eq!(app.session.project.tracks[0].pan, 0.0);
        assert_eq!(app.session.project.tracks[0].gain_db, 0.0);
        assert!(!app.session.project.tracks[1].muted);
        assert_eq!(app.session.project.tracks[1].gain_db, 0.0);
        if !editor {
            let lane = app.lane_bounds[&other];
            assert_eq!(
                app.file_target(lane.center(), app.timeline_bounds, false)
                    .unwrap()
                    .track,
                Some(other)
            );
            let below = Pos2::new(lane.center().x, lane.bottom() + 4.0);
            let target = app.file_target(below, app.timeline_bounds, false).unwrap();
            assert_eq!(target.track, None);
            assert_eq!(target.lane.height(), MASTER_HEIGHT);
        }
        assert!(app.error.is_none());
    }
}

#[test]
fn row_toggle_is_blocked_by_dialogs_and_active_track_gestures() {
    {
        let (mut app, track) = fixture();
        let ctx = context();
        frame(&mut app, &ctx, vec![]);
        let before = app.session.project.clone();
        let point = app.track_rows_bounds.center();
        app.settings_open = true;
        click(&mut app, &ctx, point);
        assert!(!app.track_rows_collapsed());
        app.settings_open = false;
        app.track_drag = Some(track);
        frame(
            &mut app,
            &ctx,
            vec![egui::Event::PointerMoved(point), button(point, true)],
        );
        frame(&mut app, &ctx, vec![button(point, false)]);
        assert!(!app.track_rows_collapsed());
        assert_eq!(app.session.project, before);
        assert!(!app.dirty);
    }
}

fn double_click(app: &mut DawUi, ctx: &egui::Context, point: Pos2) {
    // Separate gestures so egui does not classify their clicks as a triple-click.
    let time = ctx.input(|input| input.time) + 1.0;
    let mut output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 800.0))),
            time: Some(time),
            ..Default::default()
        },
        |ui| app.show(ui),
    );
    output.textures_delta.clear();
    for _ in 0..2 {
        frame(
            app,
            ctx,
            vec![egui::Event::PointerMoved(point), button(point, true)],
        );
        frame(app, ctx, vec![button(point, false)]);
    }
}

fn header_point(app: &DawUi, track: Id) -> Pos2 {
    if app.view_mode == ViewMode::Mixer {
        let strip = app.mixer_bounds[&track];
        Pos2::new(strip.right() - 10.0, strip.top() + 12.0)
    } else {
        Pos2::new(
            app.timeline_bounds.left() - TIMELINE_HEADER_SPAN + 110.0,
            app.lane_bounds[&track].top() + 18.0,
        )
    }
}

pub(super) fn assert_header_meter_insets(
    shapes: &[egui::epaint::ClippedShape],
    header: Rect,
    ctx: &egui::Context,
) {
    let mut rails: Vec<_> = shapes
        .iter()
        .filter_map(|shape| match &shape.shape {
            egui::Shape::Rect(rect)
                if rect.fill == theme::palette(ctx).input
                    && rect.rect.width() == 8.0
                    && header.contains_rect(rect.rect) =>
            {
                Some(rect.rect)
            }
            _ => None,
        })
        .collect();
    rails.sort_by(|a, b| a.left().total_cmp(&b.left()));
    assert_eq!(rails.len(), 2);
    for rail in &rails {
        assert_eq!(rail.top() - header.top(), 7.0);
        assert_eq!(header.bottom() - rail.bottom(), 7.0);
    }
    assert_eq!(header.right() - rails[1].right(), 7.0);
    assert_eq!(rails[1].left() - rails[0].right(), 4.0);
}

#[test]
fn track_headers_keep_compact_knobs_and_height_without_numeric_fields() {
    for color_theme in [
        settings::ColorTheme::Dark,
        settings::ColorTheme::Light,
        settings::ColorTheme::Silver,
    ] {
        for scale in [1.0, 1.5] {
            let (mut app, audio) = fixture();
            let midi = app.session.project.add_midi_track().unwrap();
            let before = app.session.project.clone();
            let ctx = context();
            app.set_settings(
                &ctx,
                settings::AppSettings {
                    theme: color_theme,
                    ..Default::default()
                },
            );
            ctx.set_pixels_per_point(scale);
            let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
            let headers = [
                (
                    Rect::from_min_size(
                        Pos2::new(
                            app.lane_bounds[&audio].left() - TIMELINE_HEADER_SPAN,
                            app.lane_bounds[&audio].top(),
                        ),
                        Vec2::new(TRACK_WIDTH, track_rows::REGULAR_HEIGHT),
                    ),
                    true,
                ),
                (
                    Rect::from_min_size(
                        Pos2::new(
                            app.lane_bounds[&midi].left() - TIMELINE_HEADER_SPAN,
                            app.lane_bounds[&midi].top(),
                        ),
                        Vec2::new(TRACK_WIDTH, track_rows::REGULAR_HEIGHT),
                    ),
                    true,
                ),
                (app.master_bounds, false),
            ];
            assert_eq!(app.lane_bounds[&audio].height(), 70.0);
            assert_eq!(app.lane_bounds[&midi].height(), 70.0);
            for (header, has_pan) in headers {
                assert_eq!(header.height(), if has_pan { 70.0 } else { 42.0 });
                assert_header_meter_insets(&shapes, header, &ctx);
                for x in if has_pan {
                    vec![47.0, 79.0]
                } else {
                    vec![21.0]
                } {
                    let center = if has_pan {
                        Pos2::new(header.right() - x, header.top() + 49.0)
                    } else {
                        Pos2::new(header.right() - 47.0, header.center().y)
                    };
                    let radius = 10.0 * knobs::HEADER_SIZE / knobs::SIZE;
                    assert!(shapes.iter().any(|shape| matches!(&shape.shape,
                        egui::Shape::Circle(c) if c.center.distance(center) < 1.0 && (c.radius - radius).abs() < 0.01)),
                        "small knob at {center:?}: {:?}", shapes.iter().filter_map(|s| match &s.shape {
                            egui::Shape::Circle(c) if header.contains(c.center) => Some((c.center, c.radius)), _ => None
                        }).collect::<Vec<_>>());
                    assert!(!shapes.iter().any(|shape| matches!(&shape.shape,
                        egui::Shape::Circle(c) if c.center.distance(center) < 1.0 && (c.radius - 10.0).abs() < 0.01)));
                }
                if !has_pan {
                    let name = shapes
                        .iter()
                        .find_map(|shape| match &shape.shape {
                            egui::Shape::Text(text)
                                if text.galley.text() == "Master" && header.contains(text.pos) =>
                            {
                                Some(text.galley.rect.translate(text.pos.to_vec2()))
                            }
                            _ => None,
                        })
                        .expect("Master label");
                    assert!((name.center().y - header.center().y).abs() < 1.0);
                    assert!(name.right() < header.right() - 47.0 - knobs::HEADER_SIZE / 2.0);
                }
                assert!(!shapes.iter().any(|shape| matches!(&shape.shape,
                    egui::Shape::Rect(r) if r.fill == theme::palette(&ctx).input
                        && (r.rect.width() - NUMERIC_WIDTH).abs() < 1.0 && header.contains_rect(r.rect))),
                    "header numeric fields must be absent");
            }
            assert_eq!(app.session.project, before);
            assert!(!app.dirty);
        }
    }
}

#[test]
fn editor_track_headers_have_only_compact_knobs_and_keep_their_height() {
    for color_theme in [
        settings::ColorTheme::Dark,
        settings::ColorTheme::Light,
        settings::ColorTheme::Silver,
    ] {
        for scale in [1.0, 1.5] {
            for midi in [false, true] {
                let (mut app, audio) = fixture();
                let midi_track = app.session.project.add_midi_track().unwrap();
                let track = if midi { midi_track } else { audio };
                app.selected_clip = None;
                app.selected_clips.clear();
                app.select_track(track, false);
                let ctx = context();
                app.set_settings(
                    &ctx,
                    settings::AppSettings {
                        theme: color_theme,
                        ..Default::default()
                    },
                );
                ctx.set_pixels_per_point(scale);
                app.set_view_mode(ViewMode::Edit, &ctx);
                let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
                let header = app.midi_editor.track_header_bounds;
                let [gain, pan] = app.midi_editor.track_mix_bounds;
                assert_eq!(header.height(), 68.0);
                let name = &app.editor_track().unwrap().name;
                assert!(shapes.iter().any(|shape| matches!(&shape.shape,
                    egui::Shape::Text(text) if text.galley.text() == name
                        && header.contains(text.pos)
                        && text.galley.job.sections.iter().all(|section|
                            section.format.font_id.size == rows::NAME_FONT_SIZE))));
                assert_header_meter_insets(&shapes, header, &ctx);
                let name_bounds = app.midi_editor.name_bounds;
                let meter_left =
                    header.right() - 7.0 - (meters::STEREO_WIDTH - meters::SCALE_WIDTH);
                assert!((meter_left - name_bounds.right() - 6.0).abs() < 1.0);
                assert!(!shapes.iter().any(|shape| matches!(&shape.shape,
                    egui::Shape::Rect(r) if r.fill == theme::palette(&ctx).input
                        && (r.rect.width() - NUMERIC_WIDTH).abs() < 1.0 && header.contains_rect(r.rect))));
                assert_eq!(gain.size(), Vec2::splat(knobs::HEADER_SIZE));
                assert_eq!(pan.size(), gain.size());
                assert!(
                    gain.center()
                        .distance(Pos2::new(header.right() - 47.0, header.top() + 47.0))
                        < 1.0
                );
                assert!(
                    pan.center()
                        .distance(Pos2::new(header.right() - 79.0, header.top() + 47.0))
                        < 1.0
                );
                assert!((gain.left() - pan.right() - 10.0).abs() < 1.0);
                assert!(!app.dirty);
                frame(
                    &mut app,
                    &ctx,
                    vec![
                        egui::Event::PointerMoved(gain.center()),
                        button(gain.center(), true),
                    ],
                );
                frame(&mut app, &ctx, vec![button(gain.center(), false)]);
                frame(
                    &mut app,
                    &ctx,
                    vec![egui::Event::Key {
                        key: egui::Key::ArrowUp,
                        physical_key: None,
                        pressed: true,
                        repeat: false,
                        modifiers: Default::default(),
                    }],
                );
                assert!(
                    app.session
                        .project
                        .tracks
                        .iter()
                        .find(|t| t.id == track)
                        .unwrap()
                        .gain_db
                        > 0.0
                );
                assert!(app.dirty);
                assert_eq!(app.midi_editor.track_header_bounds, header);
            }
        }
    }
}

#[test]
fn header_mute_solo_align_with_knobs_and_stay_on_the_left() {
    for scope in ["timeline", "layer", "editor"] {
        for scale in [1.0, 1.5] {
            let (mut app, audio) = fixture();
            app.instrument_subview = crate::instrument_workspace::InstrumentSubview::Sources;
            let midi = app.session.project.add_midi_track().unwrap();
            let ctx = context();
            ctx.set_pixels_per_point(scale);
            let target = if scope == "layer" { midi } else { audio };
            app.selected_clip = None;
            app.selected_clips.clear();
            app.select_track(target, false);
            app.set_view_mode(
                match scope {
                    "layer" => ViewMode::Instrument,
                    "editor" => ViewMode::Edit,
                    _ => ViewMode::Timeline,
                },
                &ctx,
            );
            frame(&mut app, &ctx, vec![]);
            let layer = app.session.project.tracks[1]
                .instrument
                .as_ref()
                .unwrap()
                .layers[0]
                .id;
            let panel = match scope {
                "layer" => app.midi_editor.layer_bounds[&layer].label,
                "editor" => app.midi_editor.track_header_bounds,
                _ => Rect::from_min_size(
                    Pos2::new(
                        app.lane_bounds[&target].left() - TIMELINE_HEADER_SPAN,
                        app.lane_bounds[&target].top(),
                    ),
                    Vec2::new(TRACK_WIDTH, track_rows::REGULAR_HEIGHT),
                ),
            };
            let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
            for (index, label) in ["M", "S"].into_iter().enumerate() {
                let text = shapes
                    .iter()
                    .find_map(|shape| match &shape.shape {
                        egui::Shape::Text(t)
                            if t.galley.text() == label
                                && panel
                                    .contains_rect(t.galley.rect.translate(t.pos.to_vec2())) =>
                        {
                            Some(t)
                        }
                        _ => None,
                    })
                    .expect("mute/solo label in header");
                let point = text.galley.rect.translate(text.pos.to_vec2()).center();
                let x = panel.left()
                    + if scope == "timeline" { 34.0 } else { 18.0 }
                    + index as f32 * 23.0;
                assert!(
                    point.distance(Pos2::new(
                        x,
                        panel.top() + if scope == "timeline" { 49.0 } else { 47.0 }
                    )) < 1.0,
                    "{scope} {label}: {point:?}, panel {panel:?}"
                );
                frame(
                    &mut app,
                    &ctx,
                    vec![egui::Event::PointerMoved(point), button(point, true)],
                );
                frame(&mut app, &ctx, vec![button(point, false)]);
                let (muted, soloed) = if scope == "layer" {
                    let layer = &app.session.project.tracks[1]
                        .instrument
                        .as_ref()
                        .unwrap()
                        .layers[0];
                    (layer.muted, layer.soloed)
                } else {
                    let track = &app.session.project.tracks[0];
                    (track.muted, track.soloed)
                };
                assert!(if index == 0 { muted } else { soloed });
                assert!(!app.instrument_ui.dragging());
            }
            if scope == "layer" {
                let bounds = &app.midi_editor.layer_bounds[&layer];
                super::instrument_lane_toolbar::assert_toolbar(
                    bounds.row,
                    bounds.label,
                    bounds.toolbar,
                    bounds.collapse,
                );
            }
            assert!(app.error.is_none());
        }
    }
}

#[test]
fn removed_header_fields_do_not_take_text_focus_and_knob_values_reach_the_mixer() {
    let (mut app, track) = fixture();
    let ctx = context();
    frame(&mut app, &ctx, vec![]);
    let origin = Pos2::new(
        app.lane_bounds[&track].left() - TIMELINE_HEADER_SPAN,
        app.lane_bounds[&track].top(),
    );
    let former_input = origin + Vec2::new(129.0, 47.0);
    let before = app.session.project.clone();
    frame(
        &mut app,
        &ctx,
        vec![
            egui::Event::PointerMoved(former_input),
            button(former_input, true),
        ],
    );
    frame(
        &mut app,
        &ctx,
        vec![
            button(former_input, false),
            egui::Event::Text("-6.0".into()),
        ],
    );
    assert!(!ctx.text_edit_focused());
    assert_eq!(app.session.project, before);
    assert!(!app.dirty);
    let gain = origin + Vec2::new(TRACK_WIDTH - 47.0, 47.0);
    frame(
        &mut app,
        &ctx,
        vec![egui::Event::PointerMoved(gain), button(gain, true)],
    );
    frame(&mut app, &ctx, vec![button(gain, false)]);
    frame(
        &mut app,
        &ctx,
        vec![egui::Event::Key {
            key: egui::Key::ArrowUp,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Default::default(),
        }],
    );
    let expected = app.session.project.tracks[0].gain_db;
    assert!(expected > 0.0);
    app.set_view_mode(ViewMode::Mixer, &ctx);
    frame(&mut app, &ctx, vec![]);
    assert_eq!(app.inputs[&track].gain, faders::format_gain(expected));
    assert_eq!(app.session.project.tracks[0].gain_db, expected);
    assert!(app.error.is_none());
}

#[test]
fn smaller_track_and_master_knobs_keep_keyboard_editing_and_double_click_reset() {
    for control in ["gain", "pan", "master"] {
        let (mut app, audio) = fixture();
        let ctx = context();
        frame(&mut app, &ctx, vec![]);
        let origin = if control == "master" {
            app.master_bounds.min
        } else {
            Pos2::new(
                app.lane_bounds[&audio].left() - TIMELINE_HEADER_SPAN,
                app.lane_bounds[&audio].top(),
            )
        };
        let point = if control == "master" {
            Pos2::new(
                app.master_bounds.right() - 47.0,
                app.master_bounds.center().y,
            )
        } else {
            origin
                + Vec2::new(
                    TRACK_WIDTH - if control == "pan" { 79.0 } else { 47.0 },
                    47.0,
                )
        };
        frame(
            &mut app,
            &ctx,
            vec![egui::Event::PointerMoved(point), button(point, true)],
        );
        frame(&mut app, &ctx, vec![button(point, false)]);
        frame(
            &mut app,
            &ctx,
            vec![egui::Event::Key {
                key: egui::Key::ArrowUp,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Default::default(),
            }],
        );
        let value = |app: &DawUi| match control {
            "gain" => app.session.project.tracks[0].gain_db,
            "pan" => app.session.project.tracks[0].pan,
            _ => app.session.project.master.gain_db,
        };
        assert!(value(&app) > 0.0, "{control} keyboard edit");
        assert!(app.dirty);
        frame(
            &mut app,
            &ctx,
            vec![egui::Event::Key {
                key: egui::Key::ArrowUp,
                physical_key: None,
                pressed: false,
                repeat: false,
                modifiers: Default::default(),
            }],
        );
        double_click(&mut app, &ctx, point);
        assert_eq!(value(&app), 0.0);
        assert_eq!(app.lane_bounds[&audio].height(), 70.0);
        assert_eq!(app.master_bounds.height(), 42.0);
    }
}

#[test]
fn blank_track_headers_select_only_their_clips_and_allow_copy() {
    for mode in [ViewMode::Timeline, ViewMode::Mixer] {
        let (mut app, tracks, ids) = multi_clip_fixture();
        let ctx = context();
        app.view_mode = mode;
        app.select_clip(ids[2], tracks[1], false);
        let before = format!("{:?}", app.session.project);
        frame(&mut app, &ctx, vec![]);
        let point = header_point(&app, tracks[0]);
        // A single click switches tracks and clears the old clip selection.
        frame(
            &mut app,
            &ctx,
            vec![egui::Event::PointerMoved(point), button(point, true)],
        );
        frame(&mut app, &ctx, vec![button(point, false)]);
        assert_eq!(app.selected_track, Some(tracks[0]));
        assert!(app.selected_clips.is_empty() && app.selected_clip.is_none());
        double_click(&mut app, &ctx, point);
        assert_eq!(app.selected_clips, HashSet::from([ids[0], ids[1]]));
        assert_eq!(app.selected_clip, Some(ids[0]));
        assert!(app.track_name_edit.is_none());
        app.perform_clip_action(ClipAction::Copy, &ctx);
        assert_eq!(app.clip_clipboard.as_ref().unwrap().clips.len(), 2);
        let point = header_point(&app, tracks[2]);
        double_click(&mut app, &ctx, point);
        assert_eq!(app.selected_track, Some(tracks[2]));
        assert!(app.selected_clips.is_empty());
        assert!(app.selected_clip.is_none());
        assert!(app.track_name_edit.is_none());
        assert!(!app.clip_action_enabled(ClipAction::Copy, &ctx));
        assert!(!app.dirty);
        assert_eq!(format!("{:?}", app.session.project), before);
    }
}

#[test]
fn header_spacing_selects_clips_but_names_and_controls_keep_their_actions() {
    let (mut app, tracks, ids) = multi_clip_fixture();
    let ctx = context();
    frame(&mut app, &ctx, vec![]);
    let y = app.lane_bounds[&tracks[0]].top() + 18.0;
    let left = app.timeline_bounds.left() - TIMELINE_HEADER_SPAN;
    double_click(&mut app, &ctx, Pos2::new(left + 110.0, y)); // Blank name area.
    assert_eq!(app.selected_clips, HashSet::from([ids[0], ids[1]]));
    app.select_clip(ids[2], tracks[1], false);
    double_click(&mut app, &ctx, Pos2::new(left + 34.0, y + 29.0)); // Mute button.
    assert!(app.selected_clips.is_empty() && app.selected_clip.is_none());
    assert!(!app.session.project.tracks[0].muted);
    double_click(&mut app, &ctx, Pos2::new(left + 66.0, y)); // Visible name text.
    assert_eq!(app.track_name_edit.as_ref().unwrap().track, tracks[0]);
    assert!(app.selected_clips.is_empty() && app.selected_clip.is_none());
}

#[test]
fn blank_header_selection_is_blocked_during_jobs_and_dialogs() {
    for mode in [ViewMode::Timeline, ViewMode::Mixer] {
        for dialog in [false, true] {
            let (mut app, tracks, ids) = multi_clip_fixture();
            let ctx = context();
            app.view_mode = mode;
            app.select_clip(ids[2], tracks[1], false);
            frame(&mut app, &ctx, vec![]);
            let point = header_point(&app, tracks[0]);
            let (_sender, receiver) = mpsc::channel();
            if dialog {
                app.settings_open = true;
            } else {
                app.job = Some(receiver);
            }
            double_click(&mut app, &ctx, point);
            assert_eq!(app.selected_clips, HashSet::from([ids[2]]));
            assert_eq!(app.selected_track, Some(tracks[1]));
            assert!(app.track_name_edit.is_none());
            assert!(!app.dirty);
        }
    }
}

#[test]
fn tracks_and_layers_share_the_control_panel_surface_header_and_final_border() {
    for color_theme in [settings::ColorTheme::Dark, settings::ColorTheme::Light] {
        for height in [400.0, 1300.0] {
            let mut app = DawUi {
                instrument_subview: crate::instrument_workspace::InstrumentSubview::Sources,
                ..Default::default()
            };
            let midi = app.session.project.add_midi_track().unwrap();
            let instrument = app.session.project.tracks[0].instrument.as_mut().unwrap();
            for index in 2..=4 {
                instrument.layers.push(daw_core::InstrumentLayerSettings {
                    name: format!("Layer {index}"),
                    ..Default::default()
                });
            }
            for _ in 0..8 {
                app.session.project.add_track().unwrap();
            }
            let ctx = context();
            app.set_settings(
                &ctx,
                settings::AppSettings {
                    theme: color_theme,
                    page_frame: false,
                    ..Default::default()
                },
            );
            app.select_track(midi, false);
            app.selected_tracks.insert(app.session.project.tracks[1].id);
            for view in [ViewMode::Timeline, ViewMode::Instrument] {
                app.set_view_mode(view, &ctx);
                let size = Vec2::new(1280.0, height);
                frame_shapes(&mut app, &ctx, vec![], size);
                let shapes = frame_shapes(&mut app, &ctx, vec![], size);
                let palette = theme::palette(&ctx);
                let column = shapes
                    .iter()
                    .filter_map(|shape| match &shape.shape {
                        egui::Shape::Rect(rect)
                            if rect.fill == palette.panel
                                && rect.rect.width() == TRACK_WIDTH
                                && shape.clip_rect.contains_rect(rect.rect) =>
                        {
                            Some(rect.rect)
                        }
                        _ => None,
                    })
                    .max_by(|a, b| a.height().total_cmp(&b.height()))
                    .unwrap();
                let x = column.right() - 0.5;
                let borders = shapes.iter().enumerate().filter(|(_, shape)| matches!(
                    &shape.shape, egui::Shape::LineSegment { points, stroke }
                        if *points == [Pos2::new(x, column.top()), Pos2::new(x, column.bottom())]
                        && *stroke == Stroke::new(1.0, palette.border)
                )).collect::<Vec<_>>();
                assert_eq!(borders.len(), 1, "one continuous outer border in {view:?}");
                let border_index = borders[0].0;
                assert!(
                    shapes
                        .iter()
                        .enumerate()
                        .filter(|(_, shape)| matches!(
                            &shape.shape, egui::Shape::Rect(rect)
                                if rect.rect.left() <= x && rect.rect.right() >= x
                                    && rect.rect.top() < column.bottom()
                                    && rect.rect.bottom() > column.top()
                        ))
                        .all(|(index, shape)| {
                            // Selection is flush and paints last; neutral rows keep
                            // the common column border above their fills.
                            let selection = matches!(&shape.shape,
                                egui::Shape::Rect(rect) if rect.fill == egui::Color32::TRANSPARENT && rect.stroke == theme::selection_outline(&ctx));
                            if selection { index > border_index } else { index < border_index }
                        }),
                    "only flush selection can paint above the shared column border"
                );
                if view == ViewMode::Timeline {
                    assert!(!shapes.iter().any(|shape| matches!(&shape.shape,
                        egui::Shape::Text(text) if text.galley.text() == "Tracks"
                            && column.x_range().contains(text.pos.x)
                            && app.arrangement.ruler_bounds.y_range().contains(text.pos.y))));
                    assert!(!shapes.iter().any(|shape| matches!(&shape.shape,
                        egui::Shape::Rect(rect) if rect.stroke == theme::selection_outline(&ctx)
                            && rect.rect.right() == column.right())));
                } else {
                    assert!(shapes.iter().any(|shape| matches!(&shape.shape,
                        egui::Shape::Text(text) if text.galley.text() == "Layers"
                            && (text.pos.x - column.left() - f32::from(theme::TOOLBAR_PADDING)).abs() < 0.1)));
                    assert_eq!(
                        app.midi_editor.instrument_header_bounds.width(),
                        column.width()
                    );
                    assert!(
                        app.midi_editor
                            .instrument_header_bounds
                            .contains_rect(app.midi_editor.add_layer_bounds)
                    );
                }
            }
            assert!(!app.dirty);
        }
    }
}

#[test]
fn timeline_row_dividers_share_track_panel_bounds_at_different_scales_and_scroll_offsets() {
    for color_theme in [settings::ColorTheme::Dark, settings::ColorTheme::Light] {
        for scale in [1.0, 1.25, 2.0] {
            let mut app = DawUi::default();
            let tracks = (0..12)
                .map(|_| app.session.project.add_track().unwrap())
                .collect::<Vec<_>>();
            app.selected_track = Some(tracks[0]);
            app.selected_tracks = tracks.iter().copied().collect();
            let ctx = context();
            ctx.set_pixels_per_point(scale);
            app.set_settings(
                &ctx,
                settings::AppSettings {
                    theme: color_theme,
                    ..Default::default()
                },
            );
            let original = format!("{:?}", app.session.project);
            let size = Vec2::new(900.0, 800.0);
            frame_shapes(&mut app, &ctx, vec![], size);
            let first = app.lane_bounds[&tracks[0]];
            for scroll in [false, true] {
                let events = if scroll {
                    vec![
                        egui::Event::PointerMoved(first.min + Vec2::splat(20.0)),
                        egui::Event::MouseWheel {
                            unit: egui::MouseWheelUnit::Point,
                            delta: Vec2::new(0.0, -114.25),
                            modifiers: Default::default(),
                            phase: egui::TouchPhase::Move,
                        },
                    ]
                } else {
                    vec![]
                };
                frame_shapes(&mut app, &ctx, events, size);
                let shapes = frame_shapes(&mut app, &ctx, vec![], size);
                if scroll {
                    assert!(app.lane_bounds[&tracks[0]].top() < first.top());
                }
                let mut visible_rows = 0;
                for track in &tracks {
                    let lane = app.lane_bounds[track];
                    if lane.top() < app.timeline_bounds.top()
                        || lane.bottom() > app.master_bounds.top()
                    {
                        continue;
                    }
                    visible_rows += 1;
                    let panel = shapes
                        .iter()
                        .find_map(|shape| match &shape.shape {
                            egui::Shape::Rect(rect)
                                if rect.fill == theme::track_panel_fill(&ctx, true)
                                    && rect.rect.right() == lane.left() - TRACK_LANE_GAP
                                    && rect.rect.center().y == lane.center().y =>
                            {
                                Some(rect.rect)
                            }
                            _ => None,
                        })
                        .unwrap();
                    assert_eq!(panel.y_range(), lane.y_range());
                    {
                        let y = panel.bottom() - 0.5;
                        let lines = shapes.iter().filter(|shape| matches!(
                            &shape.shape, egui::Shape::LineSegment { points, stroke }
                                if *points == [Pos2::new(panel.left(), y), Pos2::new(lane.right(), y)]
                                    && *stroke == Stroke::new(1.0, theme::palette(&ctx).border)
                        )).count();
                        assert_eq!(lines, 1, "one aligned separator across panel and lane");
                    }
                    assert!(
                        !shapes.iter().any(|shape| matches!(
                            &shape.shape, egui::Shape::LineSegment { points, stroke }
                                if *points == [lane.left_bottom(), lane.right_bottom()]
                                    && *stroke == Stroke::new(1.0, theme::palette(&ctx).border)
                        )),
                        "no separately positioned lane border"
                    );
                }
                assert!(visible_rows > 1);
            }
            assert_eq!(format!("{:?}", app.session.project), original);
            assert!(!app.dirty);
        }
    }
}

#[test]
fn shortened_clip_previews_restore_lane_dividers_at_the_shared_row_coordinates() {
    for color_theme in [settings::ColorTheme::Dark, settings::ColorTheme::Light] {
        for scale in [1.0, 1.25, 2.0] {
            for midi in [false, true] {
                for (index, count) in [(0, 2), (1, 3), (1, 2)] {
                    for left in [false, true] {
                        let (mut app, track) = fixture();
                        let clip = &mut app.session.project.tracks[0].clips[0];
                        clip.start_frame = frames(2.0);
                        clip.source_offset_frame = frames(1.0);
                        clip.length_frames = frames(2.0);
                        if midi {
                            app.session.project.tracks[0].clips.clear();
                            app.session.project.tracks[0].kind = daw_core::TrackKind::Midi;
                            app.session.project.tracks[0].instrument = Some(Default::default());
                            let clip_id = app
                                .session
                                .project
                                .add_midi_pattern(track, frames(2.0))
                                .unwrap();
                            app.session
                                .project
                                .edit(Edit::ReplaceMidiPattern {
                                    clip_id,
                                    pattern: daw_core::MidiPattern {
                                        length_ticks: 3840,
                                        notes: vec![],
                                    },
                                })
                                .unwrap();
                            app.session.project.tracks[0].clips[0].length_frames = frames(2.0);
                        }
                        for _ in 1..count {
                            app.session.project.add_track().unwrap();
                        }
                        app.session.project.tracks.swap(0, index);
                        app.session.project.validate().unwrap();
                        let clip = app.session.project.tracks[index].clips[0].clone();
                        let original = format!("{:?}", app.session.project);
                        let ctx = context();
                        ctx.set_pixels_per_point(scale);
                        app.set_settings(
                            &ctx,
                            settings::AppSettings {
                                theme: color_theme,
                                ..Default::default()
                            },
                        );
                        frame(&mut app, &ctx, vec![]);
                        let lane = app.lane_bounds[&track];
                        let block = app.clip_block(lane, &clip, clip.start_frame);
                        let start = Pos2::new(
                            if left {
                                block.left() + 0.2
                            } else {
                                block.right() - 0.2
                            },
                            block.top() + 40.0,
                        );
                        let end = start + Vec2::new(if left { 0.5 } else { -0.5 } * app.zoom, 0.0);
                        frame(
                            &mut app,
                            &ctx,
                            vec![egui::Event::PointerMoved(start), button(start, true)],
                        );
                        let shapes = frame_shapes(
                            &mut app,
                            &ctx,
                            vec![egui::Event::PointerMoved(end)],
                            Vec2::new(1280.0, 800.0),
                        );
                        let drag = app.drag.as_ref().unwrap();
                        assert_eq!(
                            drag.mode,
                            if left {
                                ClipDragMode::TrimLeft
                            } else {
                                ClipDragMode::TrimRight
                            }
                        );
                        let previews = app.clip_drag_previews(drag, end, false);
                        let preview = previews.iter().find(|p| p.clip.id == clip.id).unwrap();
                        assert!(preview.clip.length_frames < clip.length_frames);
                        let next = app.clip_block(lane, &preview.clip, preview.clip.start_frame);
                        let gap_x = if left {
                            (block.left() + next.left()) * 0.5
                        } else {
                            (block.right() + next.right()) * 0.5
                        };
                        let palette = theme::palette(&ctx);
                        let background = if app.track_selected(track) {
                            theme::selected_track_background(&ctx)
                        } else {
                            palette.background
                        };
                        let mask = shapes.iter().rposition(|s| matches!(&s.shape,egui::Shape::Rect(r) if r.rect == block && r.fill == background)).expect("original clip erased by preview mask");
                        {
                            let y = lane.bottom() - 0.5;
                            let point = Pos2::new(gap_x, y);
                            assert!(shapes[mask+1..].iter().any(|s| s.clip_rect.contains(point) && matches!(&s.shape,egui::Shape::LineSegment {points,stroke} if points[0].y==y && points[1].y==y && points[0].x<=gap_x && points[1].x>=gap_x && *stroke==Stroke::new(1.0,palette.border))), "separator erased during trim: midi={midi}, left={left}, row={index}/{count}, scale={scale}, y={y}");
                        }
                        assert_eq!(format!("{:?}", app.session.project), original);
                        assert!(!app.dirty);
                    }
                }
            }
        }
    }
}

#[test]
fn timeline_track_and_master_selection_share_fills_without_outline() {
    for color_theme in [settings::ColorTheme::Dark, settings::ColorTheme::Light] {
        for master in [false, true] {
            let mut app = DawUi::default();
            let track = app.session.project.add_track().unwrap();
            app.session.project.add_track().unwrap();
            let ctx = context();
            app.set_settings(
                &ctx,
                settings::AppSettings {
                    theme: color_theme,
                    ..Default::default()
                },
            );
            app.select_track(track, false);
            app.master_selected = master;
            app.effects_lane_open = false;
            app.set_view_mode(ViewMode::Timeline, &ctx);
            frame(&mut app, &ctx, vec![]);
            let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
            let rect = if master {
                app.master_bounds
            } else {
                let lane = app.lane_bounds[&track];
                Rect::from_min_max(
                    Pos2::new(lane.left() - TIMELINE_HEADER_SPAN, lane.top()),
                    Pos2::new(lane.left() - TRACK_LANE_GAP, lane.bottom()),
                )
            };
            assert!(!shapes.iter().any(|s| matches!(&s.shape,egui::Shape::Rect(r) if r.rect == rect && r.stroke == theme::selection_outline(&ctx))));
            let fill = theme::track_panel_fill(&ctx, true);
            assert!(shapes.iter().any(
                |s| matches!(&s.shape,egui::Shape::Rect(r) if r.rect == rect && r.fill == fill)
            ));
            let lane_point = Pos2::new(app.timeline_bounds.right() - 60.0, rect.center().y);
            let lane_fill = theme::selected_track_background(&ctx);
            assert!(shapes.iter().any(
                |s| matches!(&s.shape, egui::Shape::Rect(r) if r.rect.contains(lane_point) && r.fill == lane_fill)
            ));
            assert!(!app.dirty);
        }
    }
}

#[test]
fn timeline_size_slider_selects_five_sizes_without_editing_the_project() {
    for theme in settings::ColorTheme::ALL {
        let (mut app, track) = fixture();
        let ctx = context();
        app.set_settings(
            &ctx,
            settings::AppSettings {
                theme,
                ..Default::default()
            },
        );
        frame(&mut app, &ctx, vec![]);
        frame(&mut app, &ctx, vec![]);
        let before = app.session.project.clone();
        let selection = (app.selected_track, app.selected_clip);
        for (fraction, height) in [
            (0.0, 22.0),
            (0.25, MASTER_HEIGHT),
            (0.50, track_rows::REGULAR_HEIGHT),
            (0.75, track_rows::LARGE_HEIGHT),
            (1.0, 4.0 * knobs::SIZE + 14.0),
        ] {
            let slider = app.track_size_bounds;
            assert!(app.fit_all_bounds.right() < slider.left());
            assert!(slider.right() < app.midi_editor.zoom_bounds.left());
            let radius = toolbars::SLIDER_THUMB_SIZE.x * 0.5;
            let x = match fraction {
                0.0 => slider.left() + 1.0,
                1.0 => slider.right() - 1.0,
                fraction => slider.left() + radius + fraction * (slider.width() - 2.0 * radius),
            };
            let point = Pos2::new(x, slider.center().y);
            frame(&mut app, &ctx, vec![egui::Event::PointerMoved(point)]);
            click(&mut app, &ctx, point);
            frame(&mut app, &ctx, vec![]);
            assert_eq!(app.lane_bounds[&track].height(), height);
            assert_eq!(app.session.project, before);
            assert_eq!((app.selected_track, app.selected_clip), selection);
            assert!(!app.dirty);
        }
        app.set_view_mode(ViewMode::Edit, &ctx);
        frame(&mut app, &ctx, vec![]);
        assert_eq!(app.track_row_height(), ROW_HEIGHT);
        assert_eq!(app.track_size_bounds, Rect::NOTHING);
        app.set_view_mode(ViewMode::Timeline, &ctx);
        frame(&mut app, &ctx, vec![]);
        assert_eq!(app.track_row_height(), 4.0 * knobs::SIZE + 14.0);
        frame(&mut app, &ctx, vec![]);
        let point = app.track_rows_bounds.center();
        frame(&mut app, &ctx, vec![egui::Event::PointerMoved(point)]);
        click(&mut app, &ctx, point);
        assert_eq!(app.track_row_height(), MASTER_HEIGHT);
        app.settings_open = true;
        let point = app.track_size_bounds.right_center() - Vec2::new(1.0, 0.0);
        click(&mut app, &ctx, point);
        assert_eq!(app.track_row_height(), MASTER_HEIGHT);
    }
}

#[test]
fn minimum_timeline_height_keeps_compact_track_controls_interactive() {
    let (mut app, track) = fixture();
    let ctx = context();
    app.timeline_track_size = 0.0;
    frame(&mut app, &ctx, vec![]);
    let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
    let lane = app.lane_bounds[&track];
    assert_eq!(lane.height(), 22.0);
    let clip = Rect::from_min_size(lane.min, Vec2::new(100.0, lane.height()));
    assert!(!clip_paint::has_body(clip));
    let compact = app.compact_timeline_clip(clip);
    assert!(compact);
    assert_eq!(
        ClipDragMode::at(clip, clip.left_top() + Vec2::new(0.0, 5.0), compact),
        ClipDragMode::LoopLeft
    );
    assert_eq!(
        ClipDragMode::at(clip, clip.left_bottom() - Vec2::new(0.0, 5.0), compact),
        ClipDragMode::TrimLeft
    );
    assert_eq!(
        ClipDragMode::at(clip, clip.center(), compact),
        ClipDragMode::Move
    );
    let header = Rect::from_min_size(
        lane.min - Vec2::new(TIMELINE_HEADER_SPAN, 0.0),
        Vec2::new(TRACK_WIDTH, lane.height()),
    );
    let name = &app.session.project.tracks[0].name;
    for label in [name.as_str(), "M", "S", "R"] {
        let bounds = label_rect(&shapes, header, label);
        assert!(
            (bounds.center().y - header.center().y).abs() < 1.0,
            "{label} must sit inside the 22-point header"
        );
    }
    for label in ["M", "S"] {
        click(&mut app, &ctx, label_rect(&shapes, header, label).center());
    }
    assert!(app.session.project.tracks[0].muted);
    assert!(app.session.project.tracks[0].soloed);
}

#[test]
fn fractional_track_heights_keep_floor_layout_and_stick_to_whole_sizes() {
    let (mut app, track) = fixture();
    let ctx = context();
    let before = app.session.project.clone();
    for (size, height) in [
        (0.0, 22.0),
        (0.5, 32.0),
        (1.0, 42.0),
        (1.5, 56.0),
        (1.99, 69.72),
        (2.0, 70.0),
        (2.5, 84.0),
        (2.99, 97.72),
        (3.0, 98.0),
    ] {
        app.timeline_track_size = size;
        frame(&mut app, &ctx, vec![]);
        frame(&mut app, &ctx, vec![]);
        assert!((app.lane_bounds[&track].height() - height).abs() < 0.01);
        assert_eq!(app.track_rows_collapsed(), size < 2.0);
        let layout_ctx = context();
        let mut out = layout_ctx.run_ui(Default::default(), |ui| {
            let rows = track_rows::HeaderRows::track_size(ui, size);
            assert_eq!(rows.sends.is_some(), size.floor() == 3.0);
            if size < 2.0 {
                assert_eq!(rows.name.max_rect().top(), rows.mix.max_rect().top());
                assert!(rows.mix.max_rect().height() >= toolbars::CONTROL_HEIGHT);
            } else {
                assert!(rows.mix.max_rect().top() >= rows.name.max_rect().bottom());
            }
        });
        out.textures_delta.clear();
        assert_eq!(app.session.project, before);
        assert!(!app.dirty);
    }
    app.timeline_track_size = 1.5;
    frame(&mut app, &ctx, vec![]);
    let slider = app.track_size_bounds;
    let radius = toolbars::SLIDER_THUMB_SIZE.x * 0.5;
    let center = Pos2::new(
        slider.left() + radius + (slider.width() - 2.0 * radius) / 2.0,
        slider.center().y,
    );
    click(&mut app, &ctx, center + Vec2::new(1.0, 0.0));
    assert_eq!(app.timeline_track_size, 2.0);
    // Pointer snapping must not trap keyboard input at the integer.
    frame(
        &mut app,
        &ctx,
        vec![egui::Event::Key {
            key: egui::Key::ArrowRight,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Default::default(),
        }],
    );
    assert!(
        app.timeline_track_size > 2.0 && app.timeline_track_size < 2.1,
        "keyboard size: {}",
        app.timeline_track_size
    );
    click(&mut app, &ctx, center + Vec2::new(7.0, 0.0));
    assert!(app.timeline_track_size > 2.1 && app.timeline_track_size < 3.0);
    assert_eq!(app.session.project, before);
    assert!(!app.dirty);
}

#[test]
fn track_height_handle_stays_at_integer_through_the_snap_zone() {
    let (mut app, _) = fixture();
    let ctx = context();
    let window = Vec2::new(1280.0, 900.0);
    for whole in [1.0, 2.0, 3.0, 4.0] {
        app.timeline_track_size = whole;
        frame_shapes(&mut app, &ctx, vec![], window);
        let shapes = frame_shapes(&mut app, &ctx, vec![], window);
        let slider = app.track_size_bounds;
        let handle = |shapes: &[egui::epaint::ClippedShape]| {
            shapes
                .iter()
                .find_map(|shape| match &shape.shape {
                    egui::Shape::Rect(rect)
                        if slider.contains_rect(rect.rect)
                            && rect.rect.size() == toolbars::SLIDER_THUMB_SIZE
                            && rect.fill == egui::Color32::WHITE =>
                    {
                        Some(rect.rect.center())
                    }
                    _ => None,
                })
                .unwrap()
        };
        let fixed = handle(&shapes);
        frame_shapes(
            &mut app,
            &ctx,
            vec![egui::Event::PointerMoved(fixed), button(fixed, true)],
            window,
        );
        let points_per_unit = (slider.width() - toolbars::SLIDER_THUMB_SIZE.x) / 4.0;
        for offset in [0.05, 0.1, 0.14, -0.14, -0.1, -0.05, 0.0] {
            let point = fixed + Vec2::new(offset * points_per_unit, 0.0);
            let shapes = frame_shapes(
                &mut app,
                &ctx,
                vec![egui::Event::PointerMoved(point)],
                window,
            );
            assert_eq!(app.timeline_track_size, whole);
            assert_eq!(handle(&shapes), fixed);
        }
        let direction = if whole == 4.0 { -1.0 } else { 1.0 };
        let point = fixed + Vec2::new(7.0 * direction, 0.0);
        let shapes = frame_shapes(
            &mut app,
            &ctx,
            vec![egui::Event::PointerMoved(point)],
            window,
        );
        assert!((app.timeline_track_size - whole) * direction > 0.0);
        assert!((handle(&shapes).x - fixed.x) * direction > 0.0);
        frame_shapes(&mut app, &ctx, vec![button(point, false)], window);
    }
}

#[test]
fn large_timeline_headers_edit_sends_and_scroll_them_between_name_and_mix() {
    let (mut app, track) = fixture();
    let ctx = context();
    for _ in 0..10 {
        let destination = app.session.project.add_return_track().unwrap();
        let mut send = daw_core::TrackSend::new(destination);
        send.gain_db = -12.0;
        app.session
            .project
            .tracks
            .iter_mut()
            .find(|t| t.id == track)
            .unwrap()
            .sends
            .push(send);
    }
    app.timeline_track_size = 3.0;
    frame(&mut app, &ctx, vec![]);
    let before = app.session.project.clone();
    let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
    let (sends_row, positions) = app.timeline_send_bounds[&track].clone();
    let panel = app.lane_bounds[&track].translate(Vec2::new(-TIMELINE_HEADER_SPAN, 0.0));
    let name = label_rect(&shapes, panel, &before.tracks[0].name);
    let mute = label_rect(&shapes, panel, "M");
    assert!(name.bottom() < sends_row.top());
    assert!(sends_row.bottom() < mute.top());
    assert_eq!(positions.len(), 10);
    assert!(positions.last().unwrap().1.right() > sends_row.right());
    assert_eq!(app.session.project, before);
    assert!(!app.dirty);
    let first = positions[0].1.center();
    frame(
        &mut app,
        &ctx,
        vec![egui::Event::PointerMoved(first), button(first, true)],
    );
    let moved = first - Vec2::new(0.0, 20.0);
    frame(&mut app, &ctx, vec![egui::Event::PointerMoved(moved)]);
    frame(&mut app, &ctx, vec![button(moved, false)]);
    let updated = app
        .session
        .project
        .tracks
        .iter()
        .find(|t| t.id == track)
        .unwrap();
    assert!(updated.sends[0].gain_db > -12.0);
    assert!(updated.sends[1..].iter().all(|s| s.gain_db == -12.0));
    assert!(app.track_drag.is_none());
    frame(
        &mut app,
        &ctx,
        vec![
            egui::Event::PointerMoved(sends_row.center()),
            egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                phase: egui::TouchPhase::Move,
                delta: Vec2::new(-180.0, 0.0),
                modifiers: egui::Modifiers::NONE,
            },
        ],
    );
    for _ in 0..5 {
        frame(&mut app, &ctx, vec![]);
    }
    let (_, scrolled) = &app.timeline_send_bounds[&track];
    assert!(scrolled[0].1.left() < positions[0].1.left());
    assert!(scrolled.last().unwrap().1.center().x <= sends_row.right());
}

#[test]
fn first_middle_and_last_headers_have_equal_control_geometry_and_one_bottom_separator() {
    for theme in settings::ColorTheme::ALL {
        for scale in [1.0, 1.25, 2.0] {
            for size in [1.0, 1.5, 2.0, 2.5, 3.0] {
                let mut app = DawUi::default();
                let tracks: Vec<_> = (0..3)
                    .map(|_| app.session.project.add_track().unwrap())
                    .collect();
                app.selected_track = Some(tracks[0]);
                app.selected_tracks = tracks.iter().copied().collect();
                app.timeline_track_size = size;
                let ctx = context();
                app.set_settings(
                    &ctx,
                    settings::AppSettings {
                        theme,
                        ..Default::default()
                    },
                );
                ctx.set_pixels_per_point(scale);
                let before = app.session.project.clone();
                let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 900.0));
                let mut control_offset: Option<Vec2> = None;
                for track in tracks {
                    let lane = app.lane_bounds[&track];
                    let panel = Rect::from_min_max(
                        lane.min - Vec2::new(TIMELINE_HEADER_SPAN, 0.0),
                        Pos2::new(lane.left() - TRACK_LANE_GAP, lane.bottom()),
                    );
                    assert_eq!(panel.height(), size * knobs::SIZE + 14.0);
                    assert_eq!(panel.height() - 14.0, size * knobs::SIZE);
                    assert_header_meter_insets(&shapes, panel, &ctx);
                    let mute = label_rect(&shapes, panel, "M");
                    let offset = mute.center() - panel.min;
                    if let Some(expected) = control_offset {
                        assert!((offset - expected).length() < 0.1);
                    }
                    control_offset = Some(offset);
                    let separators: Vec<_> = shapes
                        .iter()
                        .filter_map(|shape| match &shape.shape {
                            egui::Shape::LineSegment { points, stroke }
                                if *stroke == Stroke::new(1.0, theme::palette(&ctx).border)
                                    && points[0].x == panel.left()
                                    && points[1].x >= lane.right()
                                    && points[0].y >= panel.top()
                                    && points[0].y < panel.bottom()
                                    && points[0].y == points[1].y =>
                            {
                                Some(points[0].y)
                            }
                            _ => None,
                        })
                        .collect();
                    assert_eq!(
                        separators,
                        vec![panel.bottom() - 0.5],
                        "one bottom line in every row"
                    );
                }
                assert_eq!(app.session.project, before);
                assert!(!app.dirty);
            }
        }
    }
}
