use super::*;

fn fixture(midi: bool) -> (DawUi, egui::Context, Id, Id, Id) {
    let (mut app, track) = if midi {
        let mut app = DawUi::default();
        let track = app.session.project.add_midi_track().unwrap();
        app.session.project.add_midi_pattern(track, 0).unwrap();
        (app, track)
    } else {
        super::fixture()
    };
    let first = &mut app.session.project.tracks[0].clips[0];
    first.start_frame = 48000;
    first.length_frames = 96000;
    let first_id = first.id;
    let second = Clip {
        id: Id::new_v4(),
        start_frame: 192000,
        length_frames: 24000,
        ..first.clone()
    };
    let second_id = second.id;
    app.session.project.tracks[0].clips.push(second);
    let ctx = context();
    app.open_overview_fixture(first_id, track, &ctx);
    frame(&mut app, &ctx, vec![]);
    app.dirty = false;
    (app, ctx, track, first_id, second_id)
}

fn click(app: &mut DawUi, ctx: &egui::Context, point: Pos2) {
    frame(
        app,
        ctx,
        vec![egui::Event::PointerMoved(point), button(point, true)],
    );
    frame(app, ctx, vec![button(point, false)]);
}

#[test]
fn editor_and_timeline_scrollbars_use_standard_theme_handles_without_clipping() {
    for midi in [false, true] {
        for theme in [settings::ColorTheme::Dark, settings::ColorTheme::Light] {
            let (mut app, ctx, _, _, _) = fixture(midi);
            app.set_settings(
                &ctx,
                settings::AppSettings {
                    theme,
                    ..Default::default()
                },
            );
            ctx.all_styles_mut(|style| {
                style.animation_time = 0.0;
                // A theme override must reach every lane instead of a local preset.
                if theme == settings::ColorTheme::Dark {
                    style.spacing.scroll.bar_width = 8.0;
                }
            });
            frame(&mut app, &ctx, vec![]);
            let panel = app.midi_editor.panel_bounds;
            let overview = Rect::from_min_max(
                Pos2::new(
                    panel.right() + track_overview::LABEL_WIDTH,
                    app.midi_editor.track_bounds.bottom() - SCROLLBAR_HEIGHT,
                ),
                Pos2::new(1280.0, app.midi_editor.track_bounds.bottom()),
            );
            let content = Rect::from_min_max(
                Pos2::new(overview.left(), panel.bottom() - SCROLLBAR_HEIGHT),
                Pos2::new(1280.0, panel.bottom()),
            );
            for view in [ViewMode::Edit, ViewMode::Timeline] {
                app.view_mode = view;
                frame(&mut app, &ctx, vec![]);
                let bands = if view == ViewMode::Edit {
                    if midi {
                        let lane = app.midi_editor.velocity_lane_bounds;
                        assert_eq!(app.midi_editor.content.bounds.bottom(), lane.top());
                        assert_eq!(lane.bottom(), panel.bottom());
                        assert_eq!(app.midi_editor.content.scrollbar_bounds, Rect::NOTHING);
                    } else {
                        assert_eq!(app.midi_editor.content.bounds.bottom(), panel.bottom());
                    }
                    assert_eq!(
                        app.midi_editor.content.ruler.top() - toolbars::HEIGHT,
                        overview.bottom()
                    );
                    vec![overview, content]
                } else {
                    assert_eq!(app.timeline_bounds.bottom(), app.scrollbar_bounds.bottom());
                    vec![app.scrollbar_bounds]
                };
                for band in bands {
                    let pointer = Pos2::new(band.left() + 40.0, band.bottom() - 5.0);
                    for _ in 0..3 {
                        frame(&mut app, &ctx, vec![egui::Event::PointerMoved(pointer)]);
                    }
                    let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
                    let thickness = ctx.global_style().spacing.scroll.bar_width;
                    assert!(shapes.iter().any(|s| matches!(&s.shape,
                        egui::Shape::Rect(r)
                        if r.rect.width() > 30.0
                            && (r.rect.height() - thickness).abs() < 0.01
                            && (r.rect.intersect(s.clip_rect).intersect(band).height() - thickness).abs() < 0.01)),
                        "standard hovered scrollbar handle must remain fully visible in {band:?} (MIDI: {midi}, view: {view:?})");
                }
            }
        }
    }
}

#[test]
fn timeline_double_click_refits_each_editor_after_navigation_and_reopening() {
    for (kind, looped) in [
        daw_core::TrackKind::Audio,
        daw_core::TrackKind::Midi,
        daw_core::TrackKind::Beat,
    ]
    .into_iter()
    .flat_map(|kind| [(kind, false), (kind, true)])
    {
        let (mut app, track, clip) = match kind {
            daw_core::TrackKind::Audio => {
                let (app, track) = super::fixture();
                let clip = app.session.project.tracks[0].clips[0].id;
                (app, track, clip)
            }
            daw_core::TrackKind::Midi => {
                let mut app = DawUi::default();
                let track = app.session.project.add_midi_track().unwrap();
                let clip = app.session.project.add_midi_pattern(track, 0).unwrap();
                (app, track, clip)
            }
            _ => {
                let mut app = DawUi::default();
                let track = app.session.project.add_beat_track().unwrap();
                let clip = app.session.project.add_beat_pattern(track, 0).unwrap();
                // Fit uses the visible clip range, including after a trim.
                app.session.project.tracks[0].clips[0].length_frames /= 2;
                (app, track, clip)
            }
        };
        if looped {
            let data = &mut app.session.project.tracks[0].clips[0];
            data.start_frame = 48000;
            data.repeat = Some(daw_core::ClipLoop {
                length_frames: data.length_frames,
                phase_frame: 0,
            });
            data.length_frames *= 2;
        }
        let ctx = context();
        let project = app.session.project.clone();
        let clip_data = &project.tracks[0].clips[0];
        let duration = project.seconds(clip_data.length_frames);
        frame(&mut app, &ctx, vec![]);
        let view = (app.zoom, app.scroll);
        for attempt in 0..3 {
            if attempt == 2 {
                app.set_timeline_editor_visible(false);
                frame(&mut app, &ctx, vec![]);
            }
            assert_eq!(app.timeline_editor_visible(), attempt == 1);
            let lane = app.lane_bounds[&track];
            let block = app
                .clip_block(lane, clip_data, clip_data.start_frame)
                .intersect(lane);
            let point = Pos2::new(block.center().x, block.top() + 9.0);
            super::midi::double_click_unit_header(&mut app, &ctx, point);
            let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
            assert_eq!(app.view_mode, ViewMode::Timeline);
            assert!(app.timeline_editor_visible());
            assert!(!app.effects_lane_visible());
            assert_eq!(app.selected_clip, Some(clip));
            let content = &app.midi_editor.content;
            for ruler in [app.arrangement.ruler_bounds, content.ruler] {
                assert!(
                    shapes.iter().any(|shape| matches!(&shape.shape,
                        egui::Shape::Rect(surface)
                            if surface.fill == theme::palette(&ctx).panel
                                && surface.rect.y_range() == ruler.y_range()
                                && surface.rect.contains_rect(ruler)
                    )),
                    "{kind:?} ruler and playhead bands share the panel color"
                );
            }
            assert!(!content.fitted);
            assert_eq!(content.scroll, content.start);
            if !looped {
                assert!(
                    (f64::from(content.zoom) * duration - f64::from(content.ruler.width())).abs()
                        < 0.1
                );
            }
            assert_eq!((app.zoom, app.scroll), view);
            assert_eq!(app.session.project, project);
            assert!(!app.dirty);
            let double_click_view = (content.zoom, content.scroll);
            let fit_button = content.fit_bounds.center();
            app.midi_editor.content.zoom *= 2.0;
            app.midi_editor.content.scroll += duration * 0.25;
            click(&mut app, &ctx, fit_button);
            frame(&mut app, &ctx, vec![]);
            let content = &mut app.midi_editor.content;
            assert_eq!(
                (content.zoom, content.scroll),
                double_click_view,
                "{kind:?}, looped={looped}"
            );
            content.zoom *= 2.0;
            content.scroll += duration * 0.25;
        }
    }
}

#[test]
fn lower_clip_header_double_click_keeps_the_editor_in_place() {
    for midi in [false, true] {
        for theme in settings::ColorTheme::ALL {
            let (mut app, ctx, _, first, second) = fixture(midi);
            app.set_settings(
                &ctx,
                settings::AppSettings {
                    theme,
                    ..Default::default()
                },
            );
            let project = app.session.project.clone();
            let overview = (app.midi_editor.zoom, app.midi_editor.scroll);
            if !midi {
                app.midi_editor.content.fitted = false;
                app.midi_editor.content.zoom = 100.0;
                app.midi_editor.content.scroll = 0.0;
                frame(&mut app, &ctx, vec![]);
                let body = app.midi_editor.content.bounds.min + Vec2::new(200.0, 50.0);
                super::midi::double_click_unit_header(&mut app, &ctx, body);
                assert_eq!(
                    (app.midi_editor.content.zoom, app.midi_editor.content.scroll),
                    (100.0, 0.0)
                );
                assert!(!app.midi_editor.content.fitted);
            }
            for (clip, start, duration) in [(first, 1.0, 2.0), (second, 4.0, 0.5)] {
                app.midi_editor.content.fitted = false;
                app.midi_editor.content.zoom = 100.0;
                app.midi_editor.content.scroll = 0.0;
                frame(&mut app, &ctx, vec![]);
                let bounds = app.midi_editor.content.bounds;
                let top = if midi {
                    app.midi_editor.pattern_header_bounds[&clip].top()
                } else {
                    bounds.top()
                };
                let header =
                    Pos2::new(bounds.left() + (start + duration * 0.5) * 100.0, top + 11.0);
                super::midi::double_click_unit_header(&mut app, &ctx, header);
                assert_eq!(app.selected_clip, Some(clip));
                assert!(!app.midi_editor.content.fitted);
                assert_eq!(
                    (app.midi_editor.content.zoom, app.midi_editor.content.scroll),
                    (100.0, 0.0)
                );
                assert_eq!((app.midi_editor.zoom, app.midi_editor.scroll), overview);
            }
            assert_eq!(app.session.project, project);
            assert!(!app.dirty);
        }
    }
}

#[test]
fn overview_clicks_keep_the_editor_in_place() {
    for midi in [false, true] {
        for theme in settings::ColorTheme::ALL {
            let (mut app, ctx, _, first, second) = fixture(midi);
            app.set_settings(
                &ctx,
                settings::AppSettings {
                    theme,
                    ..Default::default()
                },
            );
            app.midi_editor.zoom = 100.0;
            app.midi_editor.scroll = 0.0;
            let project = app.session.project.clone();
            let playhead = app.session.project.transport.playhead_frame;
            for clip in [first, second] {
                app.midi_editor.content.fitted = false;
                app.midi_editor.content.zoom = 300.0;
                app.midi_editor.content.scroll = 0.0;
                // Separate each single click from preceding pointer gestures.
                for _ in 0..40 {
                    frame(&mut app, &ctx, vec![]);
                }
                let point = app.midi_editor.clip_bounds[&clip].center();
                click(&mut app, &ctx, point);
                assert_eq!(app.selected_clip, Some(clip));
                assert_eq!(app.midi_editor.content.zoom, 300.0);
                assert_eq!(app.midi_editor.content.scroll, 0.0);
                super::midi::double_click_unit_header(&mut app, &ctx, point);
                assert_eq!(app.selected_clip, Some(clip));
                assert!(!app.midi_editor.content.fitted);
                assert_eq!(
                    (app.midi_editor.content.zoom, app.midi_editor.content.scroll),
                    (300.0, 0.0)
                );
                assert_eq!((app.midi_editor.zoom, app.midi_editor.scroll), (100.0, 0.0));
            }
            assert_eq!(app.session.project, project);
            assert_eq!(app.session.project.transport.playhead_frame, playhead);
            assert!(!app.dirty);
        }
    }
}

#[test]
fn audio_fit_uses_current_layout_and_keeps_its_position_after_resize() {
    let (mut app, ctx, track, first, second) = fixture(false);
    // A fractional, distant origin must survive scrollbar rounding.
    for clip in &mut app.session.project.tracks[0].clips {
        clip.start_frame += 123_456_789;
    }
    let before = app.session.project.clone();
    let overview = (app.midi_editor.zoom, app.midi_editor.scroll);
    for (clip, length) in [(first, 96000), (second, 24000)] {
        app.select_clip(clip, track, false);
        frame(&mut app, &ctx, vec![]);
        let fit = app.midi_editor.content.fit_bounds.center();
        click(&mut app, &ctx, fit);
        frame(&mut app, &ctx, vec![]);
        let content = &app.midi_editor.content;
        assert!((content.zoom * length as f32 / 48000.0 - content.bounds.width()).abs() < 0.1);
        let start = before.tracks[0]
            .clips
            .iter()
            .find(|c| c.id == clip)
            .unwrap()
            .start_frame;
        assert_eq!(content.scroll, start as f64 / 48000.0);
        let position = (content.zoom, content.scroll);
        frame_sized(&mut app, &ctx, vec![], Vec2::new(900.0, 900.0));
        let content = &app.midi_editor.content;
        assert_eq!((content.zoom, content.scroll), position);
        assert_eq!((app.midi_editor.zoom, app.midi_editor.scroll), overview);
    }
    assert_eq!(app.session.project, before);
    assert!(!app.dirty);
    assert!(app.job.is_none());
}

#[test]
fn content_and_overview_pinch_scroll_and_zoom_controls_are_independent() {
    for midi in [false, true] {
        let (mut app, ctx, _, _, _) = fixture(midi);
        let before = app.session.project.clone();
        let overview = (app.midi_editor.zoom, app.midi_editor.scroll);
        let initial = app.midi_editor.content.zoom;
        let point = app.midi_editor.content.bounds.center();
        frame(
            &mut app,
            &ctx,
            vec![egui::Event::PointerMoved(point), egui::Event::Zoom(2.0)],
        );
        assert!((app.midi_editor.content.zoom - initial * 2.0).abs() < 0.1);
        assert_eq!((app.midi_editor.zoom, app.midi_editor.scroll), overview);
        let content_scroll = app.midi_editor.content.scroll;
        frame(
            &mut app,
            &ctx,
            vec![egui::Event::MouseWheel {
                phase: egui::TouchPhase::Move,
                unit: egui::MouseWheelUnit::Point,
                delta: Vec2::new(-60.0, 0.0),
                modifiers: Default::default(),
            }],
        );
        assert!(app.midi_editor.content.scroll > content_scroll);
        assert_eq!((app.midi_editor.zoom, app.midi_editor.scroll), overview);
        let content = (app.midi_editor.content.zoom, app.midi_editor.content.scroll);
        let point = app.midi_editor.track_bounds.center();
        frame(
            &mut app,
            &ctx,
            vec![egui::Event::PointerMoved(point), egui::Event::Zoom(2.0)],
        );
        assert_eq!(app.midi_editor.zoom, overview.0 * 2.0);
        assert_eq!(
            (app.midi_editor.content.zoom, app.midi_editor.content.scroll),
            content
        );
        let point = app.midi_editor.content.zoom_bounds.left_center() + Vec2::new(2.0, 0.0);
        click(&mut app, &ctx, point);
        assert_ne!(app.midi_editor.content.zoom, content.0);
        let content = (app.midi_editor.content.zoom, app.midi_editor.content.scroll);
        let point = app.midi_editor.zoom_bounds.right_center() - Vec2::new(2.0, 0.0);
        click(&mut app, &ctx, point);
        assert_eq!(
            (app.midi_editor.content.zoom, app.midi_editor.content.scroll),
            content
        );
        let overview = (app.midi_editor.zoom, app.midi_editor.scroll);
        let point = app.midi_editor.content.fit_bounds.center();
        click(&mut app, &ctx, point);
        assert!(app.midi_editor.content.fitted);
        assert_eq!(
            app.midi_editor.content.zoom,
            app.midi_editor.content.fit_zoom
        );
        assert_eq!((app.midi_editor.zoom, app.midi_editor.scroll), overview);
        assert_eq!(app.session.project, before);
        assert!(!app.dirty);
    }
}

#[test]
fn midi_zoom_out_reveals_other_track_patterns_without_changing_overview() {
    let (mut app, ctx, track, first, second) = fixture(true);
    let asset = app.session.project.tracks[0].clips[0].asset_id;
    app.session
        .project
        .assets
        .iter_mut()
        .find(|a| a.id == asset)
        .unwrap()
        .midi_pattern = Some(daw_core::MidiPattern {
        length_ticks: 3840,
        notes: vec![daw_core::MidiNote {
            id: Id::new_v4(),
            start_tick: 0,
            length_ticks: 960,
            pitch: 60,
            velocity: 100,
        }],
    });
    let overview = (app.midi_editor.zoom, app.midi_editor.scroll);
    let content = &mut app.midi_editor.content;
    content.fitted = false;
    content.zoom = content.fit_zoom / 4.0;
    content.scroll = 0.0;
    frame(&mut app, &ctx, vec![]);
    assert!(
        app.midi_editor
            .track_note_bounds
            .keys()
            .any(|(clip, _)| *clip == first)
    );
    assert!(
        app.midi_editor
            .track_note_bounds
            .keys()
            .any(|(clip, _)| *clip == second)
    );
    assert_eq!((app.midi_editor.zoom, app.midi_editor.scroll), overview);
    let view = (app.midi_editor.content.zoom, app.midi_editor.content.scroll);
    let note = app
        .midi_editor
        .track_note_bounds
        .iter()
        .find(|((clip, _), _)| *clip == second)
        .unwrap()
        .1[0]
        .center();
    click(&mut app, &ctx, note);
    frame(&mut app, &ctx, vec![]);
    assert_eq!(app.selected_clip, Some(second));
    assert_eq!(
        (app.midi_editor.content.zoom, app.midi_editor.content.scroll),
        view
    );
    app.select_clip(first, track, false);
    frame(&mut app, &ctx, vec![]);
    assert_eq!(
        (app.midi_editor.content.zoom, app.midi_editor.content.scroll),
        view
    );
}

#[test]
fn audio_zoom_out_reveals_other_track_clips_and_selection_keeps_the_view() {
    let (mut app, ctx, track, first, second) = fixture(false);
    app.session.project.tracks[0].clips[0].name = "First wave".into();
    app.session.project.tracks[0].clips[1].name = "Second wave".into();
    let content = &mut app.midi_editor.content;
    content.fitted = false;
    content.zoom = content.fit_zoom / 4.0;
    content.scroll = 0.0;
    let painted = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
    for name in ["First wave", "Second wave"] {
        assert!(painted.iter().any(|shape| matches!(&shape.shape,
            egui::Shape::Text(text) if text.galley.text() == name
                && text.pos.y >= app.midi_editor.content.bounds.top())));
    }
    let overview = (app.midi_editor.zoom, app.midi_editor.scroll);
    let zoom = app.midi_editor.content.zoom;
    app.select_clip(second, track, false);
    frame(&mut app, &ctx, vec![]);
    assert!(!app.midi_editor.content.fitted);
    assert_eq!(
        (app.midi_editor.content.zoom, app.midi_editor.content.scroll),
        (zoom, 0.0)
    );
    assert_eq!((app.midi_editor.zoom, app.midi_editor.scroll), overview);
    assert_ne!(app.selected_clip, Some(first));
}

#[test]
fn content_ruler_seeks_with_its_own_zoom_and_scroll_for_audio_and_midi() {
    for midi in [false, true] {
        let (mut app, ctx, _, clip, _) = fixture(midi);
        let region = app.session.project.transport.r#loop.clone();
        let content = &mut app.midi_editor.content;
        content.fitted = false;
        content.zoom *= 2.0;
        content.scroll = 1.25;
        frame(&mut app, &ctx, vec![]);
        let view = (app.midi_editor.content.zoom, app.midi_editor.content.scroll);
        let overview = (app.midi_editor.zoom, app.midi_editor.scroll);
        let ruler = app.midi_editor.content.ruler;
        let point = Pos2::new(ruler.left() + view.0 * 0.25, ruler.bottom() - 5.0);
        click(&mut app, &ctx, point);
        assert_eq!(app.session.project.transport.playhead_frame, 72000);
        assert_eq!(app.session.project.transport.r#loop, region);
        assert_eq!(app.selected_clip, Some(clip));
        assert_eq!(
            (app.midi_editor.content.zoom, app.midi_editor.content.scroll),
            view
        );
        assert_eq!((app.midi_editor.zoom, app.midi_editor.scroll), overview);
        assert!(app.dirty); // Seeking persists project navigation, as on the overview ruler.
    }
}

#[test]
fn content_ruler_previews_playhead_until_release_and_escape_discards_it() {
    for midi in [false, true] {
        let (mut app, ctx, _, _, _) = fixture(midi);
        app.session.project.transport.playhead_frame = 48_000;
        frame(&mut app, &ctx, vec![]);
        let ruler = app.midi_editor.content.ruler;
        let start = Pos2::new(ruler.left() + ruler.width() / 4.0, ruler.bottom() - 5.0);
        let target = Pos2::new(ruler.left() + ruler.width() / 2.0, start.y);
        frame(&mut app, &ctx, vec![button(start, true)]);
        let painted = frame_shapes(
            &mut app,
            &ctx,
            vec![egui::Event::PointerMoved(target)],
            Vec2::new(1280.0, 800.0),
        );
        assert_eq!(app.session.project.transport.playhead_frame, 48_000);
        assert!(!app.dirty);
        let preview = app.midi_editor.content.playhead_drag.frame().unwrap();
        assert_ne!(preview, 48_000);
        let viewport = &app.midi_editor.content;
        let x = ruler.left()
            + (app.session.project.seconds(preview) - viewport.scroll) as f32 * viewport.zoom;
        assert!(painted.iter().any(|shape| matches!(&shape.shape,
            egui::Shape::LineSegment { points, stroke }
                if stroke.color == theme::accent(&ctx) && (points[0].x - x).abs() < 0.1
                    && points[1].y > ruler.bottom())));
        frame(&mut app, &ctx, vec![button(target, false)]);
        assert_eq!(app.session.project.transport.playhead_frame, preview);
        assert!(app.midi_editor.content.playhead_drag.frame().is_none());

        frame(
            &mut app,
            &ctx,
            vec![button(target, true), egui::Event::PointerMoved(start)],
        );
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
        assert!(app.midi_editor.content.playhead_drag.frame().is_none());
        frame(&mut app, &ctx, vec![button(start, false)]);
        assert_eq!(app.session.project.transport.playhead_frame, preview);
    }
}

#[test]
fn panning_a_fitted_clip_retains_the_new_content_view_across_frames() {
    for midi in [false, true] {
        let (mut app, ctx, _, _, _) = fixture(midi);
        let overview = (app.midi_editor.zoom, app.midi_editor.scroll);
        let initial = app.midi_editor.content.scroll;
        let point = app.midi_editor.content.bounds.center();
        frame(
            &mut app,
            &ctx,
            vec![
                egui::Event::PointerMoved(point),
                egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: Vec2::new(-60.0, 0.0),
                    modifiers: Default::default(),
                    phase: egui::TouchPhase::Move,
                },
            ],
        );
        assert!(app.midi_editor.content.scroll > initial);
        assert!(!app.midi_editor.content.fitted);
        frame(&mut app, &ctx, vec![]);
        assert!(app.midi_editor.content.scroll > initial);
        assert_eq!((app.midi_editor.zoom, app.midi_editor.scroll), overview);
        assert!(!app.dirty);
    }
}

#[test]
fn fit_all_uses_each_panes_clip_scope_without_changing_content_or_project() {
    for midi in [false, true] {
        let (mut app, ctx, track, _, _) = fixture(midi);
        let mut distant = app.session.project.tracks[0].clips[0].clone();
        distant.id = Id::new_v4();
        distant.start_frame = 480_000;
        let other = app.session.project.add_track().unwrap();
        app.session
            .project
            .tracks
            .last_mut()
            .unwrap()
            .clips
            .push(distant);
        let before = app.session.project.clone();
        let selection = app.selected_clip;
        let content = (app.midi_editor.content.zoom, app.midi_editor.content.scroll);
        app.zoom = 50.0;
        app.scroll = 2.0;
        frame(&mut app, &ctx, vec![]);
        assert!(app.fit_all_bounds.right() < app.midi_editor.zoom_bounds.left());
        let point = app.fit_all_bounds.center();
        click(&mut app, &ctx, point);
        frame(&mut app, &ctx, vec![]);
        let lane = app.midi_editor.track_bounds;
        assert!((app.midi_editor.zoom * 3.5 - lane.width()).abs() < 0.1);
        assert_eq!(app.midi_editor.scroll, 1.0);
        assert_eq!((app.zoom, app.scroll), (50.0, 2.0));
        assert_eq!(
            (app.midi_editor.content.zoom, app.midi_editor.content.scroll),
            content
        );
        let overview = (app.midi_editor.zoom, app.midi_editor.scroll);
        app.view_mode = ViewMode::Timeline;
        frame(&mut app, &ctx, vec![]);
        let point = app.fit_all_bounds.center();
        click(&mut app, &ctx, point);
        frame(&mut app, &ctx, vec![]);
        assert!((app.zoom * 11.0 - app.timeline_bounds.width()).abs() < 0.1);
        assert_eq!(app.scroll, 1.0);
        assert_eq!((app.midi_editor.zoom, app.midi_editor.scroll), overview);
        assert_eq!(app.selected_clip, selection);
        assert_eq!(app.selected_track, Some(track));
        assert_ne!(track, other);
        assert_eq!(app.session.project, before);
        assert!(!app.dirty);
    }
}

#[test]
fn fit_all_keeps_exact_extreme_ranges_and_uses_current_layout_width() {
    for length in [1, 480_000_000] {
        let (mut app, ctx, _, _, _) = fixture(false);
        app.view_mode = ViewMode::Timeline;
        app.session.project.tracks[0].clips.truncate(1);
        let clip = &mut app.session.project.tracks[0].clips[0];
        clip.start_frame = 123_456_789;
        clip.length_frames = length;
        frame(&mut app, &ctx, vec![]);
        // The toolbar records the request before workspace layout resolves it.
        // Change the width on that same frame to reject stale lane measurements.
        app.fit_all_requested = true;
        frame_sized(&mut app, &ctx, vec![], Vec2::new(1400.0, 850.0));
        for _ in 0..3 {
            frame_sized(&mut app, &ctx, vec![], Vec2::new(1400.0, 850.0));
            assert!(
                (app.zoom as f64 * length as f64 / 48000.0 - app.timeline_bounds.width() as f64)
                    .abs()
                    < 0.1
            );
            assert_eq!(app.scroll, 123_456_789.0 / 48000.0);
        }
        // Returning toward the usual zoom range must not jump to its boundary.
        let zoom = app.zoom;
        let factor = if length == 1 { 0.5 } else { 2.0 };
        let point = app.timeline_bounds.center();
        frame_sized(
            &mut app,
            &ctx,
            vec![egui::Event::PointerMoved(point), egui::Event::Zoom(factor)],
            Vec2::new(1400.0, 850.0),
        );
        assert!((app.zoom - zoom * factor).abs() < zoom * 0.0001);
    }
}

#[test]
fn fit_all_is_inactive_without_clips_and_while_settings_are_open() {
    let mut app = DawUi::default();
    let ctx = context();
    frame(&mut app, &ctx, vec![]);
    let before = (app.zoom, app.scroll);
    let point = app.fit_all_bounds.center();
    click(&mut app, &ctx, point);
    assert_eq!((app.zoom, app.scroll), before);
    assert!(!app.fit_all_requested);

    let (mut app, ctx, _, _, _) = fixture(false);
    app.view_mode = ViewMode::Timeline;
    app.settings_open = true;
    frame(&mut app, &ctx, vec![]);
    let before = (app.zoom, app.scroll);
    let point = app.fit_all_bounds.center();
    click(&mut app, &ctx, point);
    assert_eq!((app.zoom, app.scroll), before);
    assert!(!app.fit_all_requested);
}

#[test]
fn piano_roll_keeps_time_zoom_and_pitch_position_through_editor_changes() {
    let mut app = DawUi::default();
    let ctx = context();
    let midi = app.session.project.add_midi_track().unwrap();
    let first = app.session.project.add_midi_pattern(midi, 0).unwrap();
    let second = app.session.project.add_midi_pattern(midi, 192_000).unwrap();
    let audio = app.session.project.add_track().unwrap();
    let beat = app.session.project.add_beat_track().unwrap();
    let beat_clip = app.session.project.add_beat_pattern(beat, 0).unwrap();
    let other_midi = app.session.project.add_midi_track().unwrap();
    let other_clip = app.session.project.add_midi_pattern(other_midi, 0).unwrap();
    app.open_clip_editor(first, midi, &ctx);
    frame(&mut app, &ctx, vec![]);
    app.midi_editor.content.zoom = 320.0;
    app.midi_editor.content.scroll = 2.5;
    app.midi_editor.pitch_zoom = 0.75;
    frame(&mut app, &ctx, vec![]);
    let pointer = app.midi_editor.content.bounds.center();
    let initial_pitch = app.midi_editor.piano_scroll_offset();
    frame(
        &mut app,
        &ctx,
        vec![
            egui::Event::PointerMoved(pointer),
            egui::Event::MouseWheel {
                phase: egui::TouchPhase::Move,
                unit: egui::MouseWheelUnit::Point,
                delta: Vec2::new(0.0, -96.0),
                modifiers: Default::default(),
            },
        ],
    );
    for _ in 0..12 {
        frame(&mut app, &ctx, vec![]);
    }
    let viewport = |app: &DawUi| {
        (
            app.midi_editor.content.zoom,
            app.midi_editor.content.scroll,
            app.midi_editor.pitch_zoom,
            app.midi_editor.piano_scroll_offset(),
        )
    };
    let position = viewport(&app);
    assert_ne!(position.3, initial_pitch);
    let project = app.session.project.clone();

    app.set_timeline_editor_visible(false);
    frame(&mut app, &ctx, vec![]);
    app.set_timeline_editor_visible(true);
    frame(&mut app, &ctx, vec![]);
    assert_eq!(viewport(&app), position);

    app.select_track(audio, false);
    app.selected_clip = None;
    app.selected_clips.clear();
    frame(&mut app, &ctx, vec![]);
    app.midi_editor.content.zoom = 110.0;
    app.midi_editor.content.scroll = 7.0;
    app.open_clip_editor(beat_clip, beat, &ctx);
    frame(&mut app, &ctx, vec![]);
    app.open_clip_editor(second, midi, &ctx);
    frame(&mut app, &ctx, vec![]);
    assert_eq!(viewport(&app), position);
    app.open_clip_editor(other_clip, other_midi, &ctx);
    frame(&mut app, &ctx, vec![]);
    assert_eq!(viewport(&app), position);

    app.open_clip_editor(second, midi, &ctx);
    frame(&mut app, &ctx, vec![]);
    let fit = app.midi_editor.content.fit_bounds.center();
    click(&mut app, &ctx, fit);
    assert_eq!(app.midi_editor.content.scroll, 4.0);
    assert_eq!(app.midi_editor.piano_scroll_offset(), position.3);
    assert_eq!(app.session.project, project);
    assert!(!app.dirty);
}

#[test]
fn midi_pattern_headers_stay_visible_and_select_without_refitting() {
    for color_theme in [settings::ColorTheme::Dark, settings::ColorTheme::Light] {
        let (mut app, ctx, track, first, second) = fixture(true);
        app.set_settings(
            &ctx,
            settings::AppSettings {
                theme: color_theme,
                ..Default::default()
            },
        );
        app.midi_editor.content.fitted = false;
        app.midi_editor.content.zoom = 150.0;
        app.midi_editor.content.scroll = 0.5;
        let before = app.session.project.clone();
        let border = Stroke::new(1.0, theme::palette(&ctx).divider);
        app.dirty = false;
        let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
        let a = app.midi_editor.pattern_header_bounds[&first];
        let b = app.midi_editor.pattern_header_bounds[&second];
        assert_eq!(a.top(), app.midi_editor.content.ruler.bottom());
        assert_eq!(a.bottom(), app.midi_editor.content.bounds.top());
        assert_eq!(b.height(), 22.0);
        for (header, selected) in [(a, true), (b, false)] {
            let stroke = border;
            assert_eq!(
                shapes
                    .iter()
                    .any(|s| matches!(&s.shape, egui::Shape::Rect(r)
                if (r.rect.left() - header.left()).abs() < 0.1
                && (r.rect.right() - header.right()).abs() < 0.1
                && (r.rect.top() - header.top()).abs() < 0.1
                && (r.rect.bottom() - app.midi_editor.content.bounds.bottom()).abs() < 0.1
                && r.rect.height() > 100.0 && r.stroke == stroke)),
                !selected
            );
        }
        // The header/body join must not have its own outlined rectangle or horizontal edge.
        let join = app.midi_editor.content.bounds.top();
        assert!(
            !shapes
                .iter()
                .any(|s| matches!(&s.shape, egui::Shape::Rect(r)
            if r.stroke.width > 0.0
                && r.rect.width() > 20.0
                && ((r.rect.top() - join).abs() < 0.1 || (r.rect.bottom() - join).abs() < 0.1)))
        );
        // Scroll the piano keys vertically; headers remain pinned below the ruler.
        let point = app.midi_editor.content.bounds.center();
        frame(
            &mut app,
            &ctx,
            vec![
                egui::Event::PointerMoved(point),
                egui::Event::MouseWheel {
                    phase: egui::TouchPhase::Move,
                    unit: egui::MouseWheelUnit::Point,
                    delta: Vec2::new(0.0, -120.0),
                    modifiers: Default::default(),
                },
            ],
        );
        assert_eq!(app.midi_editor.pattern_header_bounds[&first], a);
        assert_eq!(app.midi_editor.pattern_header_bounds[&second], b);
        let scrolled = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
        assert!(
            !scrolled
                .iter()
                .any(|s| matches!(&s.shape, egui::Shape::Rect(r)
            if (r.rect.top() - a.top()).abs() < 0.1
                && (r.rect.left() - a.left()).abs() < 0.1
                && (r.rect.right() - a.right()).abs() < 0.1
                && (r.rect.bottom() - app.midi_editor.content.bounds.bottom()).abs() < 0.1
                && r.stroke.width > 0.0))
        );
        let overview = (app.midi_editor.zoom, app.midi_editor.scroll);
        let content = (app.midi_editor.content.zoom, app.midi_editor.content.scroll);
        click(&mut app, &ctx, b.center());
        frame(&mut app, &ctx, vec![]);
        assert_eq!(app.selected_clip, Some(second));
        assert_eq!(app.selected_track, Some(track));
        assert_eq!((app.midi_editor.zoom, app.midi_editor.scroll), overview);
        assert_eq!(
            (app.midi_editor.content.zoom, app.midi_editor.content.scroll),
            content
        );
        assert_eq!(app.midi_editor.pattern_header_bounds[&second], b);
        assert!(!app.midi_editor.dragging());
        assert_eq!(app.session.project, before);
        assert!(!app.dirty);
    }
}

#[test]
fn midi_pattern_header_selection_respects_settings_and_window_focus() {
    let (mut app, ctx, _, first, second) = fixture(true);
    app.midi_editor.content.fitted = false;
    app.midi_editor.content.zoom = 150.0;
    app.midi_editor.content.scroll = 0.0;
    frame(&mut app, &ctx, vec![]);
    let point = app.midi_editor.pattern_header_bounds[&second].center();
    for pressed in [true, false] {
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 800.0))),
                focused: false,
                events: vec![egui::Event::PointerMoved(point), button(point, pressed)],
                ..Default::default()
            },
            |ui| app.show(ui),
        );
        output.textures_delta.clear();
    }
    assert_eq!(app.selected_clip, Some(first));
    app.settings_open = true;
    frame(&mut app, &ctx, vec![]);
    let point = app.midi_editor.pattern_header_bounds[&second].center();
    click(&mut app, &ctx, point);
    assert_eq!(app.selected_clip, Some(first));
}

fn loop_fixture(midi: bool) -> (DawUi, egui::Context, Id, Id, Id) {
    let (mut app, ctx, track, first, second) = fixture(midi);
    if midi {
        // The viewport fixture extends its clip to two seconds; match the saved pattern bounds.
        let ticks = 4 * daw_core::MIDI_TICKS_PER_BEAT;
        let frames = app.session.project.midi_frame(ticks);
        for asset in &mut app.session.project.assets {
            if let Some(pattern) = &mut asset.midi_pattern {
                pattern.length_ticks = ticks;
                asset.decoded_frame_count = frames;
            }
        }
    }
    (app, ctx, track, first, second)
}

fn loop_pointer(app: &DawUi, seconds: f64, upper: bool) -> Pos2 {
    let view = &app.midi_editor.content;
    Pos2::new(
        view.ruler.left() + ((seconds - view.scroll) * f64::from(view.zoom)) as f32,
        if upper {
            view.ruler.top() + 7.0
        } else {
            view.ruler.bottom() - 7.0
        },
    )
}
fn loop_drag(app: &mut DawUi, ctx: &egui::Context, from: f64, to: f64, shift: bool) {
    let start = loop_pointer(app, from, true);
    let end = loop_pointer(app, to, true);
    let modifiers = egui::Modifiers {
        shift,
        ..Default::default()
    };
    frame(
        app,
        ctx,
        vec![
            egui::Event::ModifiersChanged(modifiers),
            egui::Event::PointerMoved(start),
            egui::Event::PointerButton {
                pos: start,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers,
            },
        ],
    );
    frame(app, ctx, vec![egui::Event::PointerMoved(end)]);
    frame(
        app,
        ctx,
        vec![egui::Event::PointerButton {
            pos: end,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers,
        }],
    );
}

#[test]
fn lower_ruler_moves_resizes_creates_and_toggles_the_shared_loop_in_both_editors() {
    for midi in [false, true] {
        for theme in [settings::ColorTheme::Dark, settings::ColorTheme::Light] {
            for (zoom, scroll) in [(150.0, 0.5), (180.0, 1.0)] {
                let (mut app, ctx, _, selected, _) = loop_fixture(midi);
                app.set_settings(
                    &ctx,
                    settings::AppSettings {
                        theme,
                        ..Default::default()
                    },
                );
                app.midi_editor.content.fitted = false;
                app.midi_editor.content.zoom = zoom;
                app.midi_editor.content.scroll = scroll;
                app.midi_editor.zoom = 70.0;
                app.midi_editor.scroll = 0.25;
                app.session.project.transport.playhead_frame = 180000;
                app.session.project.transport.r#loop = daw_core::Loop {
                    start_frame: 72000,
                    end_frame: 144000,
                    enabled: true,
                };
                app.history = None;
                app.dirty = false;
                frame(&mut app, &ctx, vec![]);
                let original = app.session.project.transport.r#loop.clone();
                let overview = (app.midi_editor.zoom, app.midi_editor.scroll);
                let content = (app.midi_editor.content.zoom, app.midi_editor.content.scroll);
                loop_drag(&mut app, &ctx, 2.0, 2.5, false);
                assert_eq!(
                    (
                        app.session.project.transport.r#loop.start_frame,
                        app.session.project.transport.r#loop.end_frame
                    ),
                    (96000, 168000)
                );
                assert!(app.dirty);
                app.perform_history_action(HistoryAction::Undo, &ctx);
                assert_eq!(app.session.project.transport.r#loop, original);
                app.perform_history_action(HistoryAction::Redo, &ctx);
                loop_drag(&mut app, &ctx, 2.0, 2.5, false);
                assert_eq!(
                    (
                        app.session.project.transport.r#loop.start_frame,
                        app.session.project.transport.r#loop.end_frame
                    ),
                    (120000, 168000)
                );
                loop_drag(&mut app, &ctx, 3.5, 4.0, false);
                assert_eq!(
                    (
                        app.session.project.transport.r#loop.start_frame,
                        app.session.project.transport.r#loop.end_frame
                    ),
                    (120000, 192000)
                );
                let point = loop_pointer(&app, 3.0, true);
                click(&mut app, &ctx, point);
                assert!(!app.session.project.transport.r#loop.enabled);
                click(&mut app, &ctx, point);
                assert!(app.session.project.transport.r#loop.enabled);
                loop_drag(&mut app, &ctx, 4.5, 5.0, false);
                assert_eq!(
                    (
                        app.session.project.transport.r#loop.start_frame,
                        app.session.project.transport.r#loop.end_frame
                    ),
                    (216000, 240000)
                );
                assert_eq!(app.session.project.transport.playhead_frame, 180000);
                assert_eq!(app.selected_clip, Some(selected));
                assert_eq!((app.midi_editor.zoom, app.midi_editor.scroll), overview);
                assert_eq!(
                    (app.midi_editor.content.zoom, app.midi_editor.content.scroll),
                    content
                );
                let restored: daw_core::Project =
                    serde_json::from_value(serde_json::to_value(&app.session.project).unwrap())
                        .unwrap();
                assert_eq!(
                    restored.transport.r#loop,
                    app.session.project.transport.r#loop
                );
                app.session.project.validate().unwrap();
            }
        }
    }
}

#[test]
fn lower_ruler_loop_shift_bypasses_snapping_and_tick_seeking_does_not_edit_the_loop() {
    for midi in [false, true] {
        let (mut app, ctx, _, _, _) = loop_fixture(midi);
        app.midi_editor.content.fitted = false;
        app.midi_editor.content.zoom = 200.0;
        app.midi_editor.content.scroll = 0.5;
        app.session.project.transport.r#loop = daw_core::Loop {
            start_frame: 48000,
            end_frame: 96000,
            enabled: true,
        };
        frame(&mut app, &ctx, vec![]);
        loop_drag(&mut app, &ctx, 1.5, 1.625, true);
        assert_eq!(
            (
                app.session.project.transport.r#loop.start_frame,
                app.session.project.transport.r#loop.end_frame
            ),
            (54000, 102000)
        );
        frame(
            &mut app,
            &ctx,
            vec![egui::Event::ModifiersChanged(Default::default())],
        );
        let region = app.session.project.transport.r#loop.clone();
        let point = loop_pointer(&app, 2.5, false);
        click(&mut app, &ctx, point);
        assert_eq!(app.session.project.transport.playhead_frame, 120000);
        assert_eq!(app.session.project.transport.r#loop, region);
    }
}

#[test]
fn lower_ruler_loop_cancel_and_guards_preserve_the_project_and_viewports() {
    for midi in [false, true] {
        for guard in ["escape", "focus", "settings", "disabled"] {
            let (mut app, ctx, _, _, _) = loop_fixture(midi);
            app.midi_editor.content.fitted = false;
            app.midi_editor.content.zoom = 200.0;
            app.midi_editor.content.scroll = 0.5;
            app.session.project.transport.r#loop = daw_core::Loop {
                start_frame: 48000,
                end_frame: 96000,
                enabled: true,
            };
            app.history = None;
            app.dirty = false;
            frame(&mut app, &ctx, vec![]);
            let before = app.session.project.clone();
            let view = (
                app.midi_editor.content.zoom,
                app.midi_editor.content.scroll,
                app.midi_editor.zoom,
                app.midi_editor.scroll,
            );
            let start = loop_pointer(&app, 1.5, true);
            let end = loop_pointer(&app, 2.0, true);
            frame(
                &mut app,
                &ctx,
                vec![egui::Event::PointerMoved(start), button(start, true)],
            );
            frame(&mut app, &ctx, vec![egui::Event::PointerMoved(end)]);
            assert_ne!(app.displayed_loop(), &before.transport.r#loop);
            assert_eq!(
                app.session.project.transport.r#loop,
                before.transport.r#loop
            );
            assert!(!app.dirty);
            let mut focused = true;
            let mut enabled = true;
            let mut events = vec![];
            match guard {
                "escape" => events.push(egui::Event::Key {
                    key: egui::Key::Escape,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: Default::default(),
                }),
                "focus" => {
                    focused = false;
                    events.push(egui::Event::WindowFocused(false));
                }
                "settings" => app.settings_open = true,
                "disabled" => enabled = false,
                _ => unreachable!(),
            }
            let mut output = ctx.run_ui(
                egui::RawInput {
                    focused,
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 800.0))),
                    events,
                    ..Default::default()
                },
                |ui| {
                    ui.add_enabled_ui(enabled, |ui| app.show(ui));
                },
            );
            output.textures_delta.clear();
            assert_eq!(app.session.project, before, "{midi} {guard}");
            assert!(app.loop_drag.is_none());
            assert!(!app.dirty);
            assert_eq!(
                (
                    app.midi_editor.content.zoom,
                    app.midi_editor.content.scroll,
                    app.midi_editor.zoom,
                    app.midi_editor.scroll
                ),
                view
            );
        }
    }
}

#[test]
fn piano_roll_horizontal_navigation_does_not_require_a_selected_clip() {
    for (fitted, empty) in [(true, false), (false, false), (false, true)] {
        let (mut app, ctx, track, first, _) = fixture(true);
        app.set_view_mode(ViewMode::Timeline, &ctx);
        app.set_timeline_editor_visible(true);
        app.midi_editor.content = Default::default();
        if empty {
            app.session.project.tracks[0].clips.clear();
        } else {
            app.session.project.tracks[0].clips[1].start_frame = 120 * 48_000;
        }
        if fitted {
            app.select_clip(first, track, false);
        } else {
            app.selected_clip = None;
            app.selected_clips.clear();
        }
        frame(&mut app, &ctx, vec![]);
        let content = &app.midi_editor.content;
        let original = (content.zoom, content.scroll);
        let before = app.session.project.clone();
        let arrangement = (app.zoom, app.scroll);
        if fitted {
            assert_eq!(
                (content.zoom, content.scroll),
                (content.fit_zoom, content.start)
            );
            frame(
                &mut app,
                &ctx,
                vec![egui::Event::Key {
                    key: egui::Key::Escape,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: Default::default(),
                }],
            );
        }
        let fit = app.midi_editor.content.fit_bounds.center();
        click(&mut app, &ctx, fit);
        let content = &app.midi_editor.content;
        assert_eq!((content.zoom, content.scroll), original);
        assert_eq!(content.end, if empty { 90.0 } else { 150.5 });
        assert!(!content.fitted);

        let point = content.bounds.center();
        let offset = f64::from(point.x - content.ruler.left());
        let anchor = content.scroll + offset / f64::from(content.zoom);
        frame(
            &mut app,
            &ctx,
            vec![egui::Event::PointerMoved(point), egui::Event::Zoom(2.0)],
        );
        let content = &app.midi_editor.content;
        assert_eq!(content.zoom, original.0 * 2.0);
        assert!((content.scroll + offset / f64::from(content.zoom) - anchor).abs() < 0.001);
        let slider = content.zoom_bounds.left_center() + Vec2::new(2.0, 0.0);
        click(&mut app, &ctx, slider);
        let slider_zoom = app.midi_editor.content.zoom;
        assert!(slider_zoom < original.0 * 2.0);
        frame(&mut app, &ctx, vec![]);
        assert_eq!(app.midi_editor.content.zoom, slider_zoom);
        assert_eq!((app.zoom, app.scroll), arrangement);
        assert_eq!(app.selected_track, Some(track));
        assert!(app.selected_clip.is_none() && app.selected_clips.is_empty());
        assert_eq!(app.session.project, before);
        assert!(!app.dirty);
    }
}

#[test]
fn editor_escape_clears_midi_and_audio_clip_groups_and_retains_track() {
    for midi in [false, true] {
        let (mut app, ctx, track, first, second) = fixture(midi);
        app.select_clip(first, track, false);
        app.select_clip(second, track, true);
        frame(&mut app, &ctx, vec![]);
        let before = app.session.project.clone();
        let escape = egui::Event::Key {
            key: egui::Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Default::default(),
        };
        frame(&mut app, &ctx, vec![escape]);
        assert!(app.selected_clip.is_none());
        assert!(app.selected_clips.is_empty());
        assert_eq!(app.selected_track, Some(track));
        assert_eq!(app.session.project, before);
        assert!(!app.dirty);
    }
}

#[test]
fn lower_editor_toolbar_spans_the_sidebar_and_routes_its_controls() {
    let size = Vec2::new(1280.0, 800.0);
    for midi in [false, true] {
        let (mut app, track, clip) = if midi {
            let mut app = DawUi::default();
            let track = app.session.project.add_midi_track().unwrap();
            let clip = app.session.project.add_midi_pattern(track, 0).unwrap();
            (app, track, clip)
        } else {
            let (app, track) = super::fixture();
            let clip = app.session.project.tracks[0].clips[0].id;
            (app, track, clip)
        };
        let ctx = context();
        app.open_clip_editor(clip, track, &ctx);
        frame(&mut app, &ctx, vec![]);
        let shapes = frame_shapes(&mut app, &ctx, vec![], size);
        let header = app.timeline_editor.header_bounds;
        let sidebar = app.midi_editor.panel_bounds;
        let toolbar = Rect::from_min_max(
            Pos2::new(header.left(), header.bottom() + 1.0),
            Pos2::new(header.right(), sidebar.top()),
        );
        let locate = |label: &str| {
            shapes
                .iter()
                .find_map(|shape| match &shape.shape {
                    egui::Shape::Text(text) if text.galley.text() == label => {
                        let center = text.visual_bounding_rect().center();
                        toolbar.contains(center).then_some(center)
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("Missing toolbar control {label}"))
        };
        assert!(locate("Edit").x < sidebar.right());
        assert!(app.midi_editor.content.fit_bounds.left() > sidebar.right());
        assert!(toolbar.contains_rect(app.midi_editor.content.zoom_bounds));
        assert_eq!(sidebar.top(), app.midi_editor.content.ruler.top());

        if midi {
            let before = app.session.project.clone();
            click(&mut app, &ctx, locate("Draw"));
            assert!(app.midi_editor.draw_mode);
            assert_eq!(app.session.project, before);
            let lane = app
                .midi_editor
                .content
                .bounds
                .intersect(app.midi_editor.grid_bounds);
            assert!(lane.is_positive());
            let start = Pos2::new(lane.left() + lane.width() * 0.2, lane.center().y);
            let end = Pos2::new(lane.left() + lane.width() * 0.35, lane.center().y);
            frame(
                &mut app,
                &ctx,
                vec![egui::Event::PointerMoved(start), button(start, true)],
            );
            assert!(
                app.midi_editor.editing_note(),
                "Drawing did not start at {start:?}"
            );
            frame(&mut app, &ctx, vec![egui::Event::PointerMoved(end)]);
            frame(&mut app, &ctx, vec![button(end, false)]);
            assert!(
                app.session.project.assets.iter().any(|asset| {
                    asset
                        .midi_pattern
                        .as_ref()
                        .is_some_and(|pattern| !pattern.notes.is_empty())
                }),
                "Drawing did not commit. Error: {:?}",
                app.error
            );
        } else {
            let transforms = (app.zoom, app.midi_editor.content.zoom);
            click(&mut app, &ctx, locate("Disable"));
            assert!(app.session.project.tracks[0].clips[0].muted);
            assert_eq!((app.zoom, app.midi_editor.content.zoom), transforms);
        }
    }
}

#[test]
fn midi_velocity_fills_the_panel_and_the_scrollbar_pans_without_drawing() {
    let (mut app, ctx, track, clip, _) = fixture(true);
    app.open_clip_editor(clip, track, &ctx);
    frame(&mut app, &ctx, vec![]);
    let lane = app.midi_editor.velocity_lane_bounds;
    let grid = app.midi_editor.content.bounds;
    assert_eq!(lane.bottom(), app.midi_editor.panel_bounds.bottom());
    assert_eq!(app.midi_editor.content.scrollbar_bounds, Rect::NOTHING);

    app.midi_editor.draw_mode = true;
    let before = app.session.project.clone();
    let original_scroll = app.midi_editor.content.scroll;
    let point = Pos2::new(lane.center().x, lane.bottom() - 5.0);
    frame(&mut app, &ctx, vec![egui::Event::PointerMoved(point)]);
    let scrollbar = app.midi_editor.content.scrollbar_bounds;
    assert_eq!(app.midi_editor.velocity_lane_bounds, lane);
    assert_eq!(app.midi_editor.content.bounds, grid);
    assert_eq!(scrollbar.bottom(), lane.bottom());
    click(&mut app, &ctx, point);

    assert!(app.midi_editor.content.scroll > original_scroll);
    assert!(!app.midi_editor.editing_note());
    assert_eq!(app.session.project, before);
    let grid_center = app.midi_editor.content.bounds.center();
    frame(&mut app, &ctx, vec![egui::Event::PointerMoved(grid_center)]);
    assert!(app.midi_editor.content.scrollbar_bounds.is_positive());
    let time = ctx.input(|input| input.time) + 1.1;
    let mut output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 800.0))),
            time: Some(time),
            ..Default::default()
        },
        |ui| app.show(ui),
    );
    output.textures_delta.clear();
    assert_eq!(app.midi_editor.content.scrollbar_bounds, Rect::NOTHING);
    assert_eq!(
        app.midi_editor.velocity_lane_bounds.bottom(),
        app.midi_editor.panel_bounds.bottom()
    );
}

#[test]
fn piano_roll_vertical_scrollbar_reveals_only_at_the_rail_or_during_scroll() {
    let (mut app, ctx, track, clip, _) = fixture(true);
    ctx.all_styles_mut(|style| style.animation_time = 0.0);
    app.open_clip_editor(clip, track, &ctx);
    frame(&mut app, &ctx, vec![]);
    let grid = app.midi_editor.content.bounds;
    let rail = grid.right_center() - Vec2::new(2.0, 0.0);
    let style = ctx.global_style().spacing.scroll;
    let scrollbar_visible = |app: &mut DawUi, elapsed, events| {
        let time = ctx.input(|input| input.time) + elapsed;
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 800.0))),
                time: Some(time),
                events,
                ..Default::default()
            },
            |ui| app.show(ui),
        );
        output.textures_delta.clear();
        output.shapes.iter().any(|shape| {
            matches!(&shape.shape, egui::Shape::Rect(rect)
                if rect.rect.width() <= style.bar_width
                    && rect.rect.height() >= style.handle_min_length
                    && (rect.rect.right() - grid.right()).abs() < 1.0
                    && rect.rect.top() >= grid.top()
                    && rect.rect.bottom() <= grid.bottom()
                    && rect.fill.a() > 0)
        })
    };

    assert!(!scrollbar_visible(
        &mut app,
        0.02,
        vec![egui::Event::PointerMoved(grid.center())]
    ));
    assert!(scrollbar_visible(
        &mut app,
        0.02,
        vec![egui::Event::PointerMoved(rail)]
    ));
    assert!(!scrollbar_visible(
        &mut app,
        0.02,
        vec![egui::Event::PointerMoved(grid.center())]
    ));
    assert!(scrollbar_visible(
        &mut app,
        0.02,
        vec![egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: Vec2::new(0.0, -48.0),
            modifiers: egui::Modifiers::NONE,
            phase: egui::TouchPhase::Move,
        }]
    ));
    assert!(scrollbar_visible(&mut app, 0.2, vec![]));
    for _ in 0..20 {
        scrollbar_visible(&mut app, 0.05, vec![]);
    }
    assert!(!scrollbar_visible(&mut app, 1.1, vec![]));
}

#[test]
fn audio_and_beat_keep_independent_viewports_through_close_and_selection_changes() {
    let (mut app, ctx, audio, first, second) = fixture(false);
    let beat = app.session.project.add_beat_track().unwrap();
    let beat_clip = app.session.project.add_beat_pattern(beat, 0).unwrap();
    let short_beat = app.session.project.add_beat_track().unwrap();
    let short_clip = app.session.project.add_beat_pattern(short_beat, 0).unwrap();
    let tracks = &mut app.session.project.tracks;
    tracks
        .iter_mut()
        .find(|track| track.id == short_beat)
        .unwrap()
        .clips[0]
        .length_frames /= 4;
    let rows = &mut tracks
        .iter_mut()
        .find(|track| track.id == beat)
        .unwrap()
        .beat
        .as_mut()
        .unwrap()
        .subtracks;
    rows.extend((0..24).map(|row| daw_core::BeatSubtrack::new(format!("Row {row}"))));
    let project = app.session.project.clone();
    let viewport = |app: &DawUi| {
        let view = &app.midi_editor.content;
        (view.zoom, view.scroll, view.vertical_scroll)
    };

    app.open_clip_editor(first, audio, &ctx);
    frame(&mut app, &ctx, vec![]);
    app.midi_editor.content.zoom *= 2.0;
    app.midi_editor.content.scroll = 1.5;
    app.midi_editor.waveform_zoom = 2.0;
    let audio_view = viewport(&app);

    app.open_clip_editor(beat_clip, beat, &ctx);
    frame(&mut app, &ctx, vec![]);
    app.midi_editor.content.zoom *= 4.0;
    app.midi_editor.content.scroll = 1.0;
    app.midi_editor.content.vertical_scroll = 96.0;
    frame(&mut app, &ctx, vec![]);
    let beat_view = viewport(&app);
    assert_eq!(beat_view.2, 96.0);

    for (track, clip, expected) in [
        (beat, beat_clip, beat_view),
        (audio, second, audio_view),
        (short_beat, short_clip, beat_view),
        (beat, beat_clip, beat_view),
        (audio, first, audio_view),
    ] {
        app.set_timeline_editor_visible(false);
        frame(&mut app, &ctx, vec![]);
        app.open_clip_editor(clip, track, &ctx);
        frame(&mut app, &ctx, vec![]);
        assert_eq!(viewport(&app), expected);
    }
    assert_eq!(app.midi_editor.waveform_zoom, 2.0);

    app.open_clip_editor(short_clip, short_beat, &ctx);
    frame(&mut app, &ctx, vec![]);
    let fit = app.midi_editor.content.fit_bounds.center();
    click(&mut app, &ctx, fit);
    frame(&mut app, &ctx, vec![]);
    assert_eq!(
        viewport(&app),
        (app.midi_editor.content.fit_zoom, 0.0, 96.0)
    );
    assert_eq!(app.session.project, project);
    assert!(!app.dirty);
}
