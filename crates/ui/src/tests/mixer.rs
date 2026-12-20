use super::*;

#[cfg(any(target_os = "windows", target_os = "linux"))]
#[test]
fn menu_and_view_buttons_share_one_row_with_a_separator() {
    for color_theme in [settings::ColorTheme::Dark, settings::ColorTheme::Light] {
        for mode in ViewMode::ALL {
            for width in [900.0, 1280.0] {
                let mut app = DawUi::default();
                let ctx = context();
                app.set_settings(
                    &ctx,
                    settings::AppSettings {
                        theme: color_theme,
                        ..Default::default()
                    },
                );
                app.view_mode = mode;
                let size = Vec2::new(width, 800.0);
                frame_sized(&mut app, &ctx, vec![], size);
                let shapes = frame_shapes(&mut app, &ctx, vec![], size);
                let label_rect = |label: &str| {
                    shapes
                        .iter()
                        .find_map(|shape| match &shape.shape {
                            egui::Shape::Text(text) if text.galley.text() == label => {
                                Some(Rect::from_min_size(text.pos, text.galley.size()))
                            }
                            _ => None,
                        })
                        .unwrap_or_else(|| panic!("Missing label: {label}"))
                };
                let rects = ViewMode::ALL.map(|mode| label_rect(mode.label()));
                for pair in rects.windows(2) {
                    assert!(pair[0].right() < pair[1].left());
                    assert!((pair[0].center().y - pair[1].center().y).abs() < 0.1);
                }
                assert!(rects.last().unwrap().right() < width);
                assert!(rects[0].bottom() < app.time_bounds[0].top());
                assert!(!shapes.iter().any(|shape| {
                    matches!(&shape.shape, egui::Shape::Text(text) if text.galley.text() == app.window_title)
                }));
                assert!(!shapes.iter().any(|shape| {
                    matches!(&shape.shape, egui::Shape::Text(text)
                        if ["File", "Track", "View"].contains(&text.galley.text()))
                }));
                let timeline_index = 0;
                let menus_right = f32::from(theme::TOOLBAR_PADDING) + 28.0;
                let separators = shapes
                    .iter()
                    .filter(|shape| {
                        matches!(&shape.shape, egui::Shape::LineSegment { points, .. }
                        if (points[0].x - points[1].x).abs() < 0.1
                            && points[0].x > menus_right
                            && points[0].x < rects[timeline_index].left()
                            && points[0].y < rects[timeline_index].center().y
                            && points[1].y > rects[timeline_index].center().y)
                    })
                    .count();
                assert_eq!(separators, 1);

                let project = format!("{:?}", app.session.project);
                let (target, index) = if mode == ViewMode::Timeline {
                    (ViewMode::Mixer, rects.len() - 1)
                } else {
                    (ViewMode::Timeline, timeline_index)
                };
                let point = rects[index].center();
                frame_sized(
                    &mut app,
                    &ctx,
                    vec![egui::Event::PointerMoved(point), button(point, true)],
                    size,
                );
                assert_eq!(app.view_mode, mode);
                frame_sized(&mut app, &ctx, vec![button(point, false)], size);
                assert_eq!(app.view_mode, target);
                assert_eq!(format!("{:?}", app.session.project), project);
                assert!(!app.dirty);
            }
        }
    }
}

#[cfg(any(target_os = "windows", target_os = "linux"))]
#[test]
fn native_toolbar_burger_opens_menus_and_settings_without_project_changes() {
    for color_theme in [settings::ColorTheme::Dark, settings::ColorTheme::Light] {
        let mut app = DawUi::default();
        let ctx = context();
        app.set_settings(
            &ctx,
            settings::AppSettings {
                theme: color_theme,
                titlebar: settings::TitlebarStyle::Native,
                ..Default::default()
            },
        );
        let project = format!("{:?}", app.session.project);
        let timeline = label_point(&mut app, &ctx, "Timeline", None);
        let burger = Pos2::new(f32::from(theme::TOOLBAR_PADDING) + 14.0, timeline.y);
        click(&mut app, &ctx, burger);
        assert!(egui::Popup::is_any_open(&ctx));
        for label in ["File", "Edit", "Clip", "Track", "View"] {
            label_point(&mut app, &ctx, label, None);
        }
        let file = label_point(&mut app, &ctx, "File", None);
        click(&mut app, &ctx, file);
        let settings = label_point(&mut app, &ctx, "Settings…", None);
        click(&mut app, &ctx, settings);
        assert!(app.settings_open);
        assert_eq!(format!("{:?}", app.session.project), project);
        assert!(!app.dirty);
    }
}

#[test]
fn mixer_centers_icon_and_short_or_truncated_label_as_one_group() {
    let (mut app, track) = fixture();
    app.view_mode = ViewMode::Mixer;
    let ctx = context();
    for name in ["A", "Audio 1", "A longer audio track name"] {
        app.session.project.tracks[0].name = name.into();
        let before = app.session.project.clone();
        let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
        let strip = app.mixer_bounds[&track];
        let text = shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Text(t) if t.galley.text() == name => Some(t),
                _ => None,
            })
            .expect("mixer track name");
        let bounds = text.galley.rect.translate(text.pos.to_vec2());
        assert!(
            ((bounds.left() - 20.0 + bounds.right()) / 2.0 - strip.center().x).abs() < 1.0,
            "{name}: {bounds:?}"
        );
        assert!(bounds.right() <= strip.right());
        assert_eq!(app.session.project, before);
        assert!(!app.dirty);
    }
}

#[test]
fn mixer_headers_keep_track_colors_and_use_theme_text_across_selection_states() {
    let (mut app, track) = fixture();
    app.session.project.add_track().unwrap();
    app.view_mode = crate::mixer::ViewMode::Mixer;
    // A clip override must not replace the track's default clip color.
    app.session.project.tracks[0].clips[0].color = Some(daw_core::DEFAULT_TRACK_COLORS[0]);
    let ctx = context();
    for color in [
        daw_core::DEFAULT_TRACK_COLORS[3],
        daw_core::DEFAULT_TRACK_COLORS[11],
        daw_core::LEGACY_CLIP_COLOR,
    ] {
        app.session.project.tracks[0].color = color;
        let colors = theme::clip_colors(color, None);
        for color_theme in settings::ColorTheme::ALL {
            app.set_settings(
                &ctx,
                settings::AppSettings {
                    theme: color_theme,
                    ..Default::default()
                },
            );
            let expected_text = if color_theme == settings::ColorTheme::Light {
                theme::LIGHT.text
            } else {
                egui::Color32::WHITE
            };
            for selected in [false, true] {
                app.selected_track = None;
                app.selected_tracks.clear();
                if selected {
                    app.select_track(track, false);
                }
                let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
                let strip = app.mixer_bounds[&track];
                let name = shapes
                    .iter()
                    .find_map(|shape| match &shape.shape {
                        egui::Shape::Text(text) if text.galley.text() == "Audio 1" => Some(text),
                        _ => None,
                    })
                    .unwrap();
                let point = name.pos + name.galley.rect.center().to_vec2();
                let uri = icons::Lucide::AudioLines
                    .size(16.0)
                    .color(expected_text)
                    .uri();
                let egui::load::TexturePoll::Ready { texture } = ctx
                    .try_load_texture(
                        &uri,
                        egui::TextureOptions::LINEAR,
                        egui::load::SizeHint::Size {
                            width: 16,
                            height: 16,
                            maintain_aspect_ratio: false,
                        },
                    )
                    .unwrap()
                else {
                    panic!("mixer header icon must be ready");
                };
                assert!(shapes.iter().any(|shape| matches!(&shape.shape,
                    egui::Shape::Rect(rect) if rect.brush.as_ref().is_some_and(|brush| brush.fill_texture_id == texture.id)
                        && rect.rect.center().distance(Pos2::new(name.pos.x + name.galley.rect.left() - 12.0, strip.top() + 12.0)) < 1.0
                )), "Mixer icon must use the header text color");
                assert!(
                    ((name.pos.x + name.galley.rect.left() - 20.0
                        + name.pos.x
                        + name.galley.rect.right())
                        / 2.0
                        - strip.center().x)
                        .abs()
                        < 1.0
                );
                assert!((point.y - (strip.top() + 12.0)).abs() < 1.0);
                assert!(
                    name.galley
                        .job
                        .sections
                        .iter()
                        .all(|section| section.format.color == expected_text
                            && section.format.font_id.size == 11.0)
                );
                assert!(shapes.iter().any(|shape| matches!(&shape.shape,
                    egui::Shape::Rect(rect) if rect.fill == colors.header
                        && rect.rect.top() == strip.top()
                        && rect.rect.width() == strip.width()
                        && rect.rect.height() == 24.0
                        && rect.rect.contains(point))));
                for bounds in [strip, app.master_bounds] {
                    let points = [
                        Pos2::new(bounds.left() + 0.5, bounds.top()),
                        Pos2::new(bounds.left() + 0.5, bounds.bottom()),
                    ];
                    // The first strip shares the toolbar/catalog separator; Master owns its divider.
                    assert_eq!(shapes.iter().any(|shape| matches!(&shape.shape,
                            egui::Shape::LineSegment { points: line, stroke }
                                if *line == points && *stroke == egui::Stroke::new(1.0, theme::palette(&ctx).border))),
                        bounds == app.master_bounds);
                }
                assert!(
                    shapes.iter().any(|shape| matches!(&shape.shape,
                        egui::Shape::Rect(rect) if rect.fill == theme::palette(&ctx).panel
                            && rect.rect.width() == 1280.0 && rect.rect.bottom() + 1.0 == strip.top()
                    )),
                    "Mixer must meet the toolbar without a gap"
                );
                assert_eq!(shapes.iter().filter(|shape| matches!(&shape.shape,
                    egui::Shape::LineSegment { points, stroke }
                        if points[0].y == points[1].y && (points[0].y - strip.top()).abs() <= 1.0
                            && *stroke == egui::Stroke::new(1.0, theme::palette(&ctx).border)
                )).count(), 1, "One shared thin top border");
                assert!(!shapes.iter().any(|shape| match &shape.shape {
                    egui::Shape::Path(path) =>
                        path.stroke.color
                            == egui::epaint::ColorMode::Solid(theme::selection_outline(&ctx).color)
                            && path.stroke.width == 2.0,
                    egui::Shape::LineSegment { stroke, .. } =>
                        *stroke == theme::selection_outline(&ctx),
                    _ => false,
                }));
                let background = if selected {
                    theme::selected_track_header_background(&ctx)
                } else {
                    theme::palette(&ctx).panel
                };
                assert!(shapes.iter().any(|shape| matches!(&shape.shape, egui::Shape::Rect(rect) if rect.rect == strip && rect.fill == background)));
                assert!(!app.dirty);
            }
        }
    }
}

fn label_point(app: &mut DawUi, ctx: &egui::Context, label: &str, bounds: Option<Rect>) -> Pos2 {
    frame_shapes(app, ctx, vec![], Vec2::new(1280.0, 800.0))
        .iter()
        .find_map(|shape| match &shape.shape {
            egui::Shape::Text(text) if text.galley.text() == label => {
                let point = text.pos + text.galley.rect.center().to_vec2();
                bounds
                    .is_none_or(|rect| rect.contains(point))
                    .then_some(point)
            }
            _ => None,
        })
        .unwrap_or_else(|| panic!("Missing label: {label}"))
}

fn click(app: &mut DawUi, ctx: &egui::Context, point: Pos2) {
    frame(
        app,
        ctx,
        vec![egui::Event::PointerMoved(point), button(point, true)],
    );
    frame(app, ctx, vec![button(point, false)]);
}

fn key(key: egui::Key) -> egui::Event {
    egui::Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Default::default(),
    }
}

fn replace_text(app: &mut DawUi, ctx: &egui::Context, text: &str) {
    frame(
        app,
        ctx,
        vec![
            egui::Event::Key {
                key: egui::Key::A,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::COMMAND,
            },
            egui::Event::Text(text.into()),
        ],
    );
}

#[test]
fn mixer_numeric_controls_commit_cancel_and_reject_invalid_values() {
    let (mut app, track) = fixture();
    app.set_effects_lane_visible(false);
    app.view_mode = crate::mixer::ViewMode::Mixer;
    let ctx = context();
    frame(&mut app, &ctx, vec![]);
    let strip = app.mixer_bounds[&track];
    let pan = label_point(&mut app, &ctx, "0.00", Some(strip));
    assert!(
        (pan.x - strip.center().x).abs() < 1.0,
        "pan {pan:?} strip {strip:?}"
    );
    click(&mut app, &ctx, pan);
    replace_text(&mut app, &ctx, "0.75");
    frame(&mut app, &ctx, vec![key(egui::Key::Enter)]);
    assert_eq!(app.session.project.tracks[0].pan, 0.75);
    let gain = label_point(&mut app, &ctx, "0.0", Some(strip));
    click(&mut app, &ctx, gain);
    replace_text(&mut app, &ctx, "-9.0");
    click(&mut app, &ctx, strip.center());
    assert_eq!(app.session.project.tracks[0].gain_db, -9.0);
    let gain = label_point(&mut app, &ctx, "-9.0", Some(strip));
    click(&mut app, &ctx, gain);
    replace_text(&mut app, &ctx, "-20.0");
    frame(&mut app, &ctx, vec![key(egui::Key::Escape)]);
    assert_eq!(app.session.project.tracks[0].gain_db, -9.0);
    click(&mut app, &ctx, gain);
    replace_text(&mut app, &ctx, "NaN");
    frame(&mut app, &ctx, vec![key(egui::Key::Enter)]);
    assert_eq!(app.session.project.tracks[0].gain_db, -9.0);
    assert!(app.error.is_some());
}

#[test]
fn switches_views_without_changing_the_project_or_timeline_position() {
    let (mut app, track) = fixture();
    let ctx = context();
    app.zoom = 123.0;
    app.scroll = 7.0;
    app.select_track(track, false);
    app.selected_clip = Some(app.session.project.tracks[0].clips[0].id);
    let project = format!("{:?}", app.session.project);
    let point = label_point(&mut app, &ctx, "Mixer", None);
    click(&mut app, &ctx, point);
    assert!(app.view_mode == crate::mixer::ViewMode::Mixer);
    assert!(!app.dirty);
    assert!(!app.sync_needed);
    assert!(app.timeline_bounds == Rect::NOTHING && app.lane_bounds.is_empty());
    assert!(app.file_drop_target.is_none());
    assert_eq!(format!("{:?}", app.session.project), project);
    assert!(app.track_selected(track));
    let point = label_point(&mut app, &ctx, "Timeline", None);
    click(&mut app, &ctx, point);
    assert!(app.view_mode == crate::mixer::ViewMode::Timeline);
    assert_eq!((app.zoom, app.scroll), (123.0, 7.0));
    assert!(app.lane_bounds.contains_key(&track));
    assert!(app.selected_clip.is_some());
}

#[test]
fn view_menu_checks_one_mode_and_switches_on_release_without_project_changes() {
    fn menu_frame(
        app: &mut DawUi,
        ctx: &egui::Context,
        events: Vec<egui::Event>,
    ) -> egui::FullOutput {
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(600.0, 400.0))),
                events,
                ..Default::default()
            },
            |ui| app.view_menu(ui),
        );
        output.textures_delta.clear();
        output
    }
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
        app.zoom = 123.0;
        app.scroll = 7.0;
        let clip = app.session.project.tracks[0].clips[0].id;
        app.select_clip(clip, track, false);
        let project = format!("{:?}", app.session.project);
        let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
        assert_eq!(
            shapes.iter().any(|shape| matches!(&shape.shape,
                egui::Shape::Text(text) if text.galley.text() == "View"
            )),
            !cfg!(any(target_os = "windows", target_os = "linux"))
        );
        for mode in ViewMode::ALL.into_iter().chain([ViewMode::Timeline]) {
            let output = menu_frame(&mut app, &ctx, vec![]);
            let modes_bottom = output
                .shapes
                .iter()
                .find_map(|shape| match &shape.shape {
                    egui::Shape::Text(text) if text.galley.text() == "Mixer" => {
                        Some(text.pos.y + text.galley.size().y)
                    }
                    _ => None,
                })
                .unwrap();
            let checks: Vec<_> = output
                .shapes
                .iter()
                .filter_map(|shape| match &shape.shape {
                    egui::Shape::Path(path)
                        if path.points.len() == 3
                            && Rect::from_points(&path.points).center().y < modes_bottom =>
                    {
                        Some(path)
                    }
                    _ => None,
                })
                .collect();
            assert_eq!(checks.len(), 1);
            let point = |label: &str| {
                output
                    .shapes
                    .iter()
                    .find_map(|shape| match &shape.shape {
                        egui::Shape::Text(text) if text.galley.text() == label => {
                            Some(text.pos + text.galley.size() * 0.5)
                        }
                        _ => None,
                    })
                    .unwrap()
            };
            let checked = point(app.view_mode().label());
            let check_rect = Rect::from_points(&checks[0].points);
            assert!((check_rect.center().y - checked.y).abs() < 1.0);
            assert!(check_rect.right() < checked.x);
            let destination = point(mode.label());
            let before = app.view_mode();
            menu_frame(
                &mut app,
                &ctx,
                vec![
                    egui::Event::PointerMoved(destination),
                    button(destination, true),
                ],
            );
            assert_eq!(app.view_mode(), before);
            menu_frame(&mut app, &ctx, vec![button(destination, false)]);
            assert_eq!(app.view_mode(), mode);
            assert_eq!(format!("{:?}", app.session.project), project);
            assert_eq!((app.zoom, app.scroll), (123.0, 7.0));
            assert_eq!(app.selected_clips, HashSet::from([clip]));
            assert!(app.track_selected(track));
            assert!(!app.dirty && !app.sync_needed);
        }
    }
}

#[test]
fn menu_and_native_view_dispatch_share_guards_and_draft_cleanup() {
    for busy in [false, true] {
        let (mut app, track) = fixture();
        let ctx = context();
        app.settings_open = !busy;
        let (_sender, receiver) = mpsc::channel();
        if busy {
            app.job = Some(receiver);
        }
        assert!(!app.view_switch_enabled());
        app.set_view_mode(ViewMode::Mixer, &ctx);
        assert_eq!(app.view_mode(), ViewMode::Timeline);
        app.settings_open = false;
        app.job = None;
        app.track_name_edit = Some(TrackNameEdit {
            track,
            text: "Uncommitted".into(),
            focus: true,
        });
        app.inputs.insert(
            track,
            Inputs {
                gain: "-12".into(),
                pan: "0.5".into(),
            },
        );
        assert!(app.view_switch_enabled());
        app.set_view_mode(ViewMode::Mixer, &ctx);
        assert_eq!(app.view_mode(), ViewMode::Mixer);
        assert!(app.track_name_edit.is_none() && app.inputs.is_empty());
        assert!(!app.dirty);
    }
}

#[test]
fn strips_scroll_in_project_order_with_master_pinned_during_resize() {
    let mut app = DawUi::default();
    app.set_effects_lane_visible(false);
    let tracks: Vec<_> = (0..20)
        .map(|_| app.session.project.add_track().unwrap())
        .collect();
    app.view_mode = crate::mixer::ViewMode::Mixer;
    let ctx = context();
    frame(&mut app, &ctx, vec![]);
    let master = app.master_bounds;
    assert_eq!(master.right(), 1280.0 - timeline_toolbar::WIDTH);
    for pair in tracks.windows(2) {
        assert_eq!(
            app.mixer_bounds[&pair[0]].right(),
            app.mixer_bounds[&pair[1]].left()
        );
    }
    let first = app.mixer_bounds[&tracks[0]];
    for _ in 0..3 {
        frame(
            &mut app,
            &ctx,
            vec![
                egui::Event::PointerMoved(first.center()),
                egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: Vec2::new(-200.0, 0.0),
                    modifiers: Default::default(),
                    phase: egui::TouchPhase::Move,
                },
            ],
        );
    }
    assert!(app.mixer_bounds[&tracks[0]].left() < first.left());
    assert_eq!(app.master_bounds, master);
    for size in [Vec2::new(760.0, 500.0), Vec2::new(1400.0, 900.0)] {
        let shapes = frame_shapes(&mut app, &ctx, vec![], size);
        for pair in tracks.windows(2) {
            let strip = app.mixer_bounds[&pair[1]];
            let x = strip.left();
            if x < 1.0 || x + 1.0 >= app.master_bounds.left() {
                continue;
            }
            let dividers = shapes
                .iter()
                .filter(|shape| {
                    matches!(&shape.shape,
                        egui::Shape::LineSegment { points, stroke }
                            if points[0].x == points[1].x && (points[0].x - x).abs() <= 1.0
                                && points[0].y <= strip.center().y && points[1].y >= strip.center().y
                                && *stroke == egui::Stroke::new(1.0, theme::palette(&ctx).border)
                    )
                })
                .count();
            assert_eq!(dividers, 1, "Stacked divider at {x}");
        }
        let status = shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Rect(rect)
                    if rect.fill == theme::palette(&ctx).panel
                        && rect.rect.width() == size.x
                        && rect.rect.bottom() == size.y =>
                {
                    Some(rect.rect)
                }
                _ => None,
            })
            .expect("Status bar background");
        // The shared status separator owns the final point.
        assert!(app.master_bounds.bottom() + 1.0 >= status.top());
        assert!((app.mixer_bounds[&tracks[0]].bottom() - app.master_bounds.bottom()).abs() < 1.0);
        let separators = shapes
            .iter()
            .filter(|shape| {
                matches!(&shape.shape,
                    egui::Shape::LineSegment { points, stroke }
                        if points[0] == Pos2::new(0.0, status.top() - 0.5)
                            && points[1] == Pos2::new(size.x, status.top() - 0.5)
                            && *stroke == egui::Stroke::new(1.0, theme::palette(&ctx).border)
                )
            })
            .count();
        assert_eq!(separators, 1);
        assert_eq!(app.master_bounds.right(), size.x - timeline_toolbar::WIDTH);
        let master_fader = app.mixer_faders[&None];
        let track_fader = app.mixer_faders[&Some(tracks[0])];
        assert!(
            (master_fader.bottom() - track_fader.bottom()).abs() < 1.0,
            "master {master_fader:?}, track {track_fader:?}"
        );
        assert!(app.master_bounds.contains_rect(master_fader));
        assert!(app.mixer_bounds[&tracks[0]].contains_rect(track_fader));
    }
    assert!(!app.dirty);
}

#[test]
fn mixer_tracks_follow_add_group_ungroup_reorder_and_delete() {
    check_track_lifecycle(ViewMode::Mixer);
}

pub(super) fn check_track_lifecycle(view: ViewMode) {
    let mut app = DawUi::default();
    let ctx = context();
    let first = app.session.project.add_track().unwrap();
    app.set_view_mode(view, &ctx);
    frame(&mut app, &ctx, vec![]);
    let add = if view == ViewMode::Instrument {
        TrackAction::AddMidi
    } else {
        TrackAction::Add
    };
    app.perform_track_action(add, &ctx);
    let added = app.session.project.tracks[1].id;
    frame(&mut app, &ctx, vec![]);
    if view == ViewMode::Mixer {
        assert!(app.mixer_bounds[&first].left() < app.mixer_bounds[&added].left());
    }

    app.select_track(first, false);
    app.select_track(added, true);
    app.perform_track_action(TrackAction::Group, &ctx);
    let group = app.session.project.tracks[0].id;
    assert_eq!(app.session.project.tracks[1].group_id, Some(group));
    assert_eq!(app.session.project.tracks[2].group_id, Some(group));
    app.select_track(group, false);
    app.perform_track_action(TrackAction::Ungroup, &ctx);
    assert!(
        app.session
            .project
            .tracks
            .iter()
            .all(|track| track.group_id.is_none())
    );

    if view == ViewMode::Mixer {
        app.select_track(added, false);
        drag_mixer_track(&mut app, &ctx, added, first, |_, _| {});
    } else {
        app.edit(Edit::ReorderTrack {
            track_id: added,
            index: 0,
        });
    }
    frame(&mut app, &ctx, vec![]);
    assert_eq!(app.session.project.tracks[0].id, added);
    if view == ViewMode::Mixer {
        assert!(app.mixer_bounds[&added].left() < app.mixer_bounds[&first].left());
    }
    app.select_track(added, false);
    app.perform_track_action(TrackAction::Delete, &ctx);
    frame(&mut app, &ctx, vec![]);
    assert_eq!(
        app.session
            .project
            .tracks
            .iter()
            .map(|track| track.id)
            .collect::<Vec<_>>(),
        [first]
    );
    if view == ViewMode::Mixer {
        assert!(!app.mixer_bounds.contains_key(&added));
        assert!(app.mixer_bounds.contains_key(&first));
    }
}

#[test]
fn mixer_drag_moves_selected_tracks_into_a_group_and_out_through_the_gutter() {
    let mut app = DawUi::default();
    let ctx = context();
    let first = app.session.project.add_track().unwrap();
    let second = app.session.project.add_track().unwrap();
    let group = app.session.project.add_group_track().unwrap();
    app.set_view_mode(ViewMode::Mixer, &ctx);
    frame(&mut app, &ctx, vec![]);
    app.select_track(first, false);
    app.select_track(second, true);
    let start = app
        .mixer_track_header(first, app.mixer_bounds[&first])
        .center();
    let group_header = app.mixer_track_header(group, app.mixer_bounds[&group]);
    frame(
        &mut app,
        &ctx,
        vec![egui::Event::PointerMoved(start), button(start, true)],
    );
    frame(
        &mut app,
        &ctx,
        vec![egui::Event::PointerMoved(group_header.center())],
    );
    assert_eq!(app.track_drag, Some(first));
    assert!(
        app.session
            .project
            .tracks
            .iter()
            .all(|track| track.group_id.is_none())
    );
    frame(&mut app, &ctx, vec![button(group_header.center(), false)]);
    frame(&mut app, &ctx, vec![]);
    assert_eq!(
        app.session
            .project
            .tracks
            .iter()
            .map(|track| (track.id, track.group_id))
            .collect::<Vec<_>>(),
        [(group, None), (first, Some(group)), (second, Some(group))]
    );
    let start = app
        .mixer_track_header(first, app.mixer_bounds[&first])
        .center();
    let group_strip = app.mixer_bounds[&group];
    let before_group = Pos2::new(group_strip.left() + 5.0, group_strip.top() + 3.0);
    frame(
        &mut app,
        &ctx,
        vec![egui::Event::PointerMoved(start), button(start, true)],
    );
    frame(
        &mut app,
        &ctx,
        vec![egui::Event::PointerMoved(before_group)],
    );
    frame(&mut app, &ctx, vec![button(before_group, false)]);
    assert_eq!(
        app.session
            .project
            .tracks
            .iter()
            .map(|track| (track.id, track.group_id))
            .collect::<Vec<_>>(),
        [(first, None), (second, None), (group, None)]
    );
}

pub(super) fn drag_mixer_track(
    app: &mut DawUi,
    ctx: &egui::Context,
    source: Id,
    destination: Id,
    mut capture: impl FnMut(&mut DawUi, &str),
) {
    capture(app, "mixer-track-drag-before");
    frame(app, ctx, vec![]);
    let original = app.session.project.clone();
    let origin = app
        .mixer_track_header(source, app.mixer_bounds[&source])
        .center();
    let header = app.mixer_track_header(destination, app.mixer_bounds[&destination]);
    let target = Pos2::new(header.left() + header.width() * 0.25, header.center().y);
    for cancel in [true, false] {
        frame(
            app,
            ctx,
            vec![egui::Event::PointerMoved(origin), button(origin, true)],
        );
        frame(app, ctx, vec![egui::Event::PointerMoved(target)]);
        assert_eq!(app.track_drag, Some(source));
        assert_eq!(
            app.session.project, original,
            "A held drag must leave the project unchanged"
        );
        if cancel {
            frame(app, ctx, vec![key(egui::Key::Escape)]);
        } else {
            capture(app, "mixer-track-drag-preview");
        }
        frame(app, ctx, vec![button(target, false)]);
        assert!(app.track_drag.is_none());
        if cancel {
            assert_eq!(app.session.project, original);
        }
    }
    frame(app, ctx, vec![]);
    assert_eq!(app.session.project.tracks[0].id, source);
    assert_eq!(app.session.project.tracks[1].id, destination);
    assert!(app.mixer_bounds[&source].left() < app.mixer_bounds[&destination].left());
    capture(app, "mixer-track-drag-after");
}

#[test]
fn mixer_divider_resizes_all_faders_without_editing_the_project() {
    let (mut app, track) = fixture();
    let ctx = context();
    ctx.data_mut(|data| {
        data.insert_temp(egui::Id::new("test-frame-size"), Vec2::new(1280.0, 841.0))
    });
    app.set_view_mode(ViewMode::Mixer, &ctx);
    frame(&mut app, &ctx, vec![]);
    let before = app.mixer_faders[&Some(track)];
    assert!((before.height() - 150.0).abs() < 1.0);
    let divider = app.mixer_resize_bounds.center().y;
    drag_mixer_divider(&mut app, &ctx, -36.0);
    let expanded = app.mixer_faders[&Some(track)];
    assert!((expanded.height() - before.height() - 36.0).abs() < 1.0);
    assert!(
        (app.mixer_resize_bounds.center().y - divider + 36.0).abs() < 1.0,
        "divider moved from {divider} to {}",
        app.mixer_resize_bounds.center().y
    );
    assert!((expanded.bottom() - before.bottom()).abs() < 1.0);
    assert!((expanded.height() - app.mixer_faders[&None].height()).abs() < 1.0);
    drag_mixer_divider(&mut app, &ctx, 24.0);
    assert!((app.mixer_faders[&Some(track)].height() - expanded.height() + 24.0).abs() < 1.0);
    assert!(!app.dirty);

    let mut reopened = DawUi::default();
    let reopened_context = context();
    let settings = settings::AppSettings::from_json(Some(&app.settings().to_json()));
    reopened.set_settings(&reopened_context, settings);
    reopened.set_view_mode(ViewMode::Mixer, &reopened_context);
    frame(&mut reopened, &reopened_context, vec![]);
    assert!((reopened.mixer_faders[&None].height() - 162.0).abs() < 1.0);

    drag_mixer_divider(&mut app, &ctx, 9.0);
    assert_eq!(app.settings().mixer_fader_height_points, Some(150));
    drag_mixer_divider(&mut app, &ctx, 12.0);
    assert_eq!(app.settings().mixer_fader_height_points, Some(138));
    drag_mixer_divider(&mut app, &ctx, -10.0);
    assert_eq!(app.settings().mixer_fader_height_points, Some(150));
}

pub(super) fn drag_mixer_divider(app: &mut DawUi, ctx: &egui::Context, dy: f32) {
    let x = app
        .mixer_bounds
        .values()
        .map(|strip| strip.center().x)
        .reduce(f32::min)
        .unwrap();
    let start = Pos2::new(x, app.mixer_resize_bounds.center().y);
    let end = start + Vec2::new(0.0, dy);
    frame(app, ctx, vec![egui::Event::PointerMoved(start)]);
    frame(app, ctx, vec![button(start, true)]);
    frame(app, ctx, vec![egui::Event::PointerMoved(end)]);
    frame(app, ctx, vec![button(end, false)]);
    frame(app, ctx, vec![egui::Event::PointerGone]);
}

#[test]
fn mixer_faders_and_buttons_change_shared_values_and_preserve_group_selection() {
    let (mut app, track) = fixture();
    let second = app.session.project.add_track().unwrap();
    app.view_mode = crate::mixer::ViewMode::Mixer;
    app.set_effects_lane_visible(false);
    let ctx = context();
    frame(&mut app, &ctx, vec![]);
    let first_rect = app.mixer_bounds[&track];
    let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
    for label in ["M", "S"] {
        let center =
            shapes
                .iter()
                .find_map(|shape| match &shape.shape {
                    egui::Shape::Text(text) if text.galley.text() == label => {
                        assert!(text.galley.job.sections.iter().all(|section| {
                            section.format.font_id == crate::fonts::semibold(11.0)
                        }));
                        let center = text.pos + text.galley.size() * 0.5;
                        first_rect.contains(center).then_some(center)
                    }
                    _ => None,
                })
                .unwrap();
        let rect = shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Rect(rect)
                    if rect.rect.contains(center) && rect.rect.width() < 30.0 =>
                {
                    Some(rect.rect)
                }
                _ => None,
            })
            .unwrap();
        assert_eq!(rect.size(), Vec2::splat(toolbars::CONTROL_HEIGHT));
        assert!(first_rect.contains_rect(rect));
    }
    click(&mut app, &ctx, first_rect.left_top() + Vec2::new(3.0, 90.0));
    let second_rect = app.mixer_bounds[&second];
    let point = second_rect.left_top() + Vec2::new(3.0, 90.0);
    shift_frame(
        &mut app,
        &ctx,
        vec![egui::Event::PointerMoved(point), button(point, true)],
        true,
    );
    shift_frame(&mut app, &ctx, vec![button(point, false)], true);
    assert!(app.track_selected(track) && app.track_selected(second));
    frame(
        &mut app,
        &ctx,
        vec![egui::Event::ModifiersChanged(Default::default())],
    );
    frame(&mut app, &ctx, vec![key(egui::Key::M)]);
    assert!(app.session.project.tracks.iter().all(|t| t.muted));
    let point = label_point(&mut app, &ctx, "S", Some(first_rect));
    click(&mut app, &ctx, point);
    assert!(app.session.project.tracks[0].soloed);
    assert!(!app.session.project.tracks[1].soloed);
    assert_eq!(app.selected_tracks.len(), 1);
    for id in [Some(track), None] {
        let rect = app.mixer_faders[&id];
        click(
            &mut app,
            &ctx,
            Pos2::new(rect.center().x, rect.top() + 12.0),
        );
    }
    assert!(app.session.project.tracks[0].gain_db > 0.0);
    assert!(app.session.project.master.gain_db > 0.0);
    assert!(app.dirty);
    let gain = app.session.project.tracks[0].gain_db;
    app.view_mode = crate::mixer::ViewMode::Timeline;
    frame(&mut app, &ctx, vec![]);
    assert_eq!(app.session.project.tracks[0].gain_db, gain);
}

#[test]
fn mixer_name_editing_and_out_of_range_gain_survive_display() {
    let (mut app, track) = fixture();
    app.view_mode = crate::mixer::ViewMode::Mixer;
    app.session.project.tracks[0].gain_db = 20.0;
    let ctx = context();
    let point = label_point(&mut app, &ctx, "Audio 1", None);
    assert_eq!(app.session.project.tracks[0].gain_db, 20.0);
    assert!(!app.dirty);
    click(&mut app, &ctx, point);
    click(&mut app, &ctx, point);
    frame(&mut app, &ctx, vec![]);
    assert!(
        app.track_name_edit
            .as_ref()
            .is_some_and(|e| e.track == track)
    );
    frame(
        &mut app,
        &ctx,
        vec![
            egui::Event::Text("Mixer name".into()),
            key(egui::Key::Enter),
        ],
    );
    assert_eq!(app.session.project.tracks[0].name, "Mixer name");
    assert!(app.track_drag.is_none());
}

#[test]
fn view_buttons_keep_the_same_style_across_titlebars_and_pointer_states() {
    use settings::AccentColor::{
        BlueGrey, DeepOrange, DeepPurple, Green, Pink, Red, SoundDeskLime,
    };

    for color_theme in settings::ColorTheme::ALL {
        let lime_text = match color_theme {
            settings::ColorTheme::Dark
            | settings::ColorTheme::Midnight
            | settings::ColorTheme::Graphite => egui::Color32::from_rgb(40, 43, 47),
            settings::ColorTheme::Light | settings::ColorTheme::Silver => egui::Color32::BLACK,
        };
        for (accent, selected_text) in [
            (SoundDeskLime, lime_text),
            (Green, egui::Color32::WHITE),
            (BlueGrey, egui::Color32::WHITE),
            (Red, egui::Color32::WHITE),
            (DeepOrange, egui::Color32::WHITE),
            (Pink, egui::Color32::WHITE),
            (DeepPurple, egui::Color32::WHITE),
        ] {
            for mode in ViewMode::ALL {
                let mut reference_size = None;
                for titlebar in [
                    settings::TitlebarStyle::Custom,
                    settings::TitlebarStyle::Native,
                ] {
                    let mut app = DawUi::default();
                    let ctx = context();
                    app.set_settings(
                        &ctx,
                        settings::AppSettings {
                            theme: color_theme,
                            accent,
                            titlebar,
                            ..Default::default()
                        },
                    );
                    app.view_mode = mode;
                    if cfg!(target_os = "macos") {
                        app.use_native_menu();
                    }
                    let selected_label = mode.label();
                    let point = label_point(&mut app, &ctx, selected_label, None);
                    let unselected_label = if selected_label == "Timeline" {
                        "Mixer"
                    } else {
                        "Timeline"
                    };
                    let unselected_point = label_point(&mut app, &ctx, unselected_label, None);
                    for (phase, (events, hovered)) in [
                        (vec![egui::Event::PointerGone], None),
                        (vec![egui::Event::PointerMoved(point)], Some(selected_label)),
                        (vec![button(point, true)], Some(selected_label)),
                        (vec![button(point, false)], Some(selected_label)),
                        (
                            vec![egui::Event::PointerMoved(unselected_point)],
                            Some(unselected_label),
                        ),
                        (
                            vec![egui::Event::PointerMoved(Pos2::new(1000.0, 500.0))],
                            None,
                        ),
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        let shapes = frame_shapes(&mut app, &ctx, events, Vec2::new(1280.0, 800.0));
                        let fill = accent.color();
                        for label in ViewMode::ALL.map(|mode| mode.label()) {
                            let text = shapes
                                .iter()
                                .find_map(|shape| match &shape.shape {
                                    egui::Shape::Text(text) if text.galley.text() == label => {
                                        Some(text)
                                    }
                                    _ => None,
                                })
                                .unwrap();
                            let expected = if label == selected_label {
                                selected_text
                            } else if hovered == Some(label) {
                                match color_theme {
                                    settings::ColorTheme::Dark | settings::ColorTheme::Midnight => {
                                        egui::Color32::WHITE
                                    }
                                    settings::ColorTheme::Graphite => egui::Color32::from_gray(245),
                                    settings::ColorTheme::Light | settings::ColorTheme::Silver => {
                                        egui::Color32::BLACK
                                    }
                                }
                            } else {
                                theme::palette(&ctx).secondary
                            };
                            assert!(
                                text.galley.job.sections.iter().all(|section| {
                                    let color = text.override_text_color.unwrap_or_else(|| {
                                        if section.format.color == egui::Color32::PLACEHOLDER {
                                            text.fallback_color
                                        } else {
                                            section.format.color
                                        }
                                    });
                                    color == expected
                                }),
                                "{label}: phase={phase}, hovered={hovered:?}, expected={expected:?}, fallback={:?}",
                                text.fallback_color
                            );
                            let center = text.pos + text.galley.rect.center().to_vec2();
                            let hover_backgrounds: Vec<_> = shapes.iter().enumerate().filter(|(_, shape)| matches!(&shape.shape,
                                egui::Shape::Rect(rect) if rect.fill == theme::TOOLBAR_HOVER_FILL && rect.rect.contains(center)
                            )).collect();
                            assert_eq!(
                                hover_backgrounds.len(),
                                usize::from(hovered == Some(label) && label != selected_label),
                                "{label}: hover phase {phase}"
                            );
                            if let Some((index, shape)) = hover_backgrounds.first() {
                                let egui::Shape::Rect(rect) = &shape.shape else {
                                    unreachable!()
                                };
                                assert_eq!(rect.stroke, egui::Stroke::NONE);
                                assert_eq!(rect.corner_radius, egui::CornerRadius::same(5));
                                let text_index = shapes
                                    .iter()
                                    .position(|shape| {
                                        matches!(&shape.shape,
                                            egui::Shape::Text(text) if text.galley.text() == label
                                        )
                                    })
                                    .unwrap();
                                assert!(
                                    *index < text_index,
                                    "Hover fill must stay behind the label"
                                );
                            }
                            if label == selected_label {
                                let center = text.pos + text.galley.rect.center().to_vec2();
                                let background = shapes
                                    .iter()
                                    .find_map(|shape| match &shape.shape {
                                        egui::Shape::Rect(rect)
                                            if rect.fill == fill && rect.rect.contains(center) =>
                                        {
                                            Some(rect)
                                        }
                                        _ => None,
                                    })
                                    .expect("Selected view background");
                                assert_eq!(background.stroke, egui::Stroke::NONE);
                                assert_eq!(background.corner_radius, egui::CornerRadius::same(5));
                                if let Some(size) = reference_size {
                                    assert_eq!(background.rect.size(), size);
                                } else {
                                    reference_size = Some(background.rect.size());
                                }
                            } else {
                                let center = text.pos + text.galley.rect.center().to_vec2();
                                assert!(!shapes.iter().any(|shape| matches!(&shape.shape,
                                    egui::Shape::Rect(rect) if rect.fill == fill && rect.rect.contains(center)
                                )), "Hover must not add the selected background");
                            }
                        }
                        assert!(app.view_mode == mode);
                        assert!(!app.dirty);
                    }
                }
            }
        }
    }
}

#[test]
fn mode_toolbar_uses_platform_titlebar_placement_and_modal_guards() {
    for titlebar in [
        settings::TitlebarStyle::Custom,
        settings::TitlebarStyle::Native,
    ] {
        let mut app = DawUi::default();
        app.settings.titlebar = titlebar;
        if cfg!(target_os = "macos") {
            app.use_native_menu();
        }
        let ctx = context();
        let point = label_point(&mut app, &ctx, "Mixer", None);
        assert!(point.y < app.time_bounds[0].center().y);
        if cfg!(target_os = "macos") && titlebar == settings::TitlebarStyle::Custom {
            let title = app.window_title.clone();
            let title_point = label_point(&mut app, &ctx, &title, None);
            assert!((point.y - title_point.y).abs() < 1.0);
            assert!(point.x > title_point.x);
        }
        app.settings_open = true;
        click(&mut app, &ctx, point);
        assert!(app.view_mode == crate::mixer::ViewMode::Timeline);
    }
}

#[test]
fn fader_scales_fit_the_strips_and_silence_survives_view_changes() {
    for color_theme in [settings::ColorTheme::Dark, settings::ColorTheme::Light] {
        let (mut app, track) = fixture();
        app.set_effects_lane_visible(false);
        let ctx = context();
        app.set_settings(
            &ctx,
            settings::AppSettings {
                theme: color_theme,
                mixer_fader_height_points: Some(220),
                ..Default::default()
            },
        );
        app.set_view_mode(ViewMode::Mixer, &ctx);
        let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
        for id in [Some(track), None] {
            let rect = app.mixer_faders[&id];
            let strip = id.map_or(app.master_bounds, |id| app.mixer_bounds[&id]);
            let inset = rect.width() / 5.0;
            let mut labels = Vec::new();
            for (db, label) in [
                (0.0, "0"),
                (-3.0, "-3"),
                (-6.0, "-6"),
                (-10.0, "-10"),
                (-15.0, "-15"),
                (-20.0, "-20"),
                (-30.0, "-30"),
                (-40.0, "-40"),
                (daw_core::SILENT_GAIN_DB, "−∞"),
                (3.0, "+3"),
                (6.0, "+6"),
                (9.0, "+9"),
                (12.0, "+12"),
            ] {
                let y = egui::lerp(
                    (rect.bottom() - inset)..=(rect.top() + inset),
                    faders::position_for_gain(db),
                );
                let bounds = shapes.iter().find_map(|shape| match &shape.shape {
                    egui::Shape::Text(text) if text.galley.text() == label => {
                        let bounds = text.galley.rect.translate(text.pos.to_vec2());
                        ((bounds.center().y - y).abs() < 0.6
                            && bounds.right() < rect.left()
                            && bounds.left() >= rect.left() - faders::SCALE_WIDTH - 0.1)
                            .then_some(bounds)
                    }
                    _ => None,
                });
                let Some(bounds) = bounds else {
                    assert!(
                        db > 0.0 && db < faders::MAX_GAIN_DB,
                        "Missing fader label {label} on {id:?}"
                    );
                    continue;
                };
                assert!(
                    strip.contains_rect(bounds),
                    "{label}: {bounds:?}, strip: {strip:?}"
                );
                labels.push(bounds);
            }
            labels.sort_by(|a, b| a.top().total_cmp(&b.top()));
            for pair in labels.windows(2) {
                assert!(pair[0].bottom() < pair[1].top());
            }
            let subdivisions = shapes
                .iter()
                .filter(|shape| {
                    matches!(&shape.shape,
                        egui::Shape::LineSegment { points, .. } if
                            (points[1].x - points[0].x - 3.0).abs() < 0.1
                            && (points[1].x - (rect.left() - 3.0)).abs() < 0.1
                            && points[0].y >= rect.top() && points[0].y <= rect.bottom()
                    )
                })
                .count();
            assert!(subdivisions >= 10);
            for db in [1.0, 2.0, 4.0, 5.0, 7.0, 8.0, 10.0, 11.0] {
                let y = egui::lerp(
                    (rect.bottom() - inset)..=(rect.top() + inset),
                    faders::position_for_gain(db),
                );
                assert!(shapes.iter().any(|shape| matches!(&shape.shape,
                    egui::Shape::LineSegment { points, .. } if
                        (points[1].x - points[0].x - 3.0).abs() < 0.1
                        && (points[1].x - (rect.left() - 3.0)).abs() < 0.1
                        && (points[0].y - y).abs() < 0.1
                )));
            }
            let rails: Vec<_> = shapes
                .iter()
                .filter_map(|shape| match &shape.shape {
                    egui::Shape::Rect(shape)
                        if shape.fill == theme::palette(&ctx).input
                            && (shape.rect.width() - 8.0).abs() < 0.1
                            && (shape.rect.height() - rect.height()).abs() < 0.1
                            && strip.contains_rect(shape.rect) =>
                    {
                        Some(shape.rect)
                    }
                    _ => None,
                })
                .collect();
            assert_eq!(rails.len(), 2);
            let rail = rails[0];
            let labels: Vec<_> = shapes
                .iter()
                .filter_map(|shape| match &shape.shape {
                    egui::Shape::Text(text) => {
                        let bounds = text.galley.rect.translate(text.pos.to_vec2());
                        let db = text.galley.text().parse::<i32>().ok()?;
                        (strip.contains_rect(bounds)
                            && bounds.left() > rect.right()
                            && bounds.right() < rail.left())
                        .then_some((db, bounds))
                    }
                    _ => None,
                })
                .collect();
            assert!(labels.len() >= 14);
            assert_eq!(labels.first().unwrap().0, 0);
            assert_eq!(labels.last().unwrap().0, -60);
            for (db, bounds) in labels {
                let y = egui::lerp(rail.bottom()..=rail.top(), (db as f32 + 60.0) / 60.0);
                let expected_top =
                    (y - bounds.height() / 2.0).clamp(rail.top(), rail.bottom() - bounds.height());
                assert!((bounds.top() - expected_top).abs() < 0.6);
            }
            click(&mut app, &ctx, Pos2::new(rect.center().x, rect.bottom()));
            let db = id.map_or(app.session.project.master.gain_db, |_| {
                app.session.project.tracks[0].gain_db
            });
            assert_eq!(db, daw_core::SILENT_GAIN_DB);
            assert_eq!(daw_core::linear_gain(db), 0.0);
        }
        assert!(!app.session.project.tracks[0].muted);
        assert!(!app.session.project.tracks[0].soloed);
        app.set_view_mode(ViewMode::Timeline, &ctx);
        let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
        let lane = app.lane_bounds[&track];
        let track_panel = Rect::from_min_size(
            Pos2::new(lane.left() - TIMELINE_HEADER_SPAN, lane.top()),
            Vec2::new(TRACK_WIDTH, app.track_row_height()),
        );
        for panel in [track_panel, app.master_bounds] {
            let rails: Vec<_> = shapes
                .iter()
                .filter_map(|shape| match &shape.shape {
                    egui::Shape::Rect(shape)
                        if shape.fill == theme::palette(&ctx).input
                            && (shape.rect.width() - 8.0).abs() < 0.1
                            && (shape.rect.height() - (panel.height() - 14.0)).abs() < 0.1
                            && panel.contains_rect(shape.rect) =>
                    {
                        Some(shape.rect)
                    }
                    _ => None,
                })
                .collect();
            assert_eq!(rails.len(), 2);
            assert!((rails[1].right() - rails[0].left() - 20.0).abs() < 0.1);
            assert!(!shapes.iter().any(|shape| matches!(&shape.shape,
                egui::Shape::Text(text) if ["0", "-15", "-30", "-45", "-60"].contains(&text.galley.text())
                    && panel.contains_rect(text.galley.rect.translate(text.pos.to_vec2()))
            )));
            assert!(!shapes.iter().any(|shape| matches!(&shape.shape,
                egui::Shape::LineSegment { points, .. } if panel.contains(points[0])
                    && (points[1].x - (rails[0].left() - 2.0)).abs() < 0.1
                    && (points[0].y - points[1].y).abs() < 0.1
                    && (points[1].x - points[0].x).abs() <= 8.0
            )));
        }
        assert_eq!(
            app.session.project.tracks[0].gain_db,
            daw_core::SILENT_GAIN_DB
        );
        assert_eq!(app.session.project.master.gain_db, daw_core::SILENT_GAIN_DB);
        app.set_view_mode(ViewMode::Mixer, &ctx);
        frame(&mut app, &ctx, vec![]);
        assert_eq!(app.inputs[&track].gain, "−∞");
        assert_eq!(app.master_gain_input, "−∞");
        assert!(app.error.is_none());
    }
}

#[test]
fn gain_and_peak_fields_align_with_marked_columns_in_tracks_and_master() {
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
        app.set_view_mode(ViewMode::Mixer, &ctx);
        let project = format!("{:?}", app.session.project);
        for size in [
            Vec2::new(1280.0, 800.0),
            Vec2::new(700.0, 420.0),
            Vec2::new(500.0, 360.0),
        ] {
            if size.y == 360.0 {
                frame_sized(&mut app, &ctx, vec![], size);
                let strip = app.mixer_bounds[&track];
                for _ in 0..3 {
                    frame_sized(
                        &mut app,
                        &ctx,
                        vec![
                            egui::Event::PointerMoved(strip.min + Vec2::splat(50.0)),
                            egui::Event::MouseWheel {
                                unit: egui::MouseWheelUnit::Point,
                                delta: Vec2::new(0.0, -120.0),
                                modifiers: Default::default(),
                                phase: egui::TouchPhase::Move,
                            },
                        ],
                        size,
                    );
                }
            }
            for id in [Some(track), None] {
                let shapes = frame_shapes(&mut app, &ctx, vec![], size);
                let fader = app.mixer_faders[&id];
                let strip = id.map_or(app.master_bounds, |id| app.mixer_bounds[&id]);
                assert!((strip.width() - 120.0).abs() < 0.1);
                let rails: Vec<_> = shapes
                    .iter()
                    .filter_map(|shape| match &shape.shape {
                        egui::Shape::Rect(shape)
                            if shape.fill == theme::palette(&ctx).input
                                && (shape.rect.width() - 8.0).abs() < 0.1
                                && (shape.rect.height() - fader.height()).abs() < 0.1
                                && strip.contains_rect(shape.rect) =>
                        {
                            Some(shape.rect)
                        }
                        _ => None,
                    })
                    .collect();
                assert_eq!(rails.len(), 2);
                assert!(
                    (rails[0].top() - fader.top()).abs() < 0.1,
                    "{size:?} {id:?}: fader {fader:?}, rails {rails:?}"
                );
                let fader_center = (fader.left() - faders::SCALE_WIDTH + fader.right()) / 2.0;
                let meter_center = (rails[0].left() - meters::SCALE_WIDTH + rails[1].right()) / 2.0;
                let field_bounds = |label: &str, x: f32| {
                    shapes
                        .iter()
                        .find_map(|shape| match &shape.shape {
                            egui::Shape::Text(text) if text.galley.text() == label => {
                                let bounds = text.galley.rect.translate(text.pos.to_vec2());
                                (strip.contains_rect(bounds)
                                    && bounds.bottom() < fader.top()
                                    && fader.top() - bounds.bottom() < 15.0
                                    && (bounds.center().x - x).abs() < 0.6)
                                    .then_some(bounds)
                            }
                            _ => None,
                        })
                        .unwrap_or_else(|| panic!("Missing {label} above {id:?} at {size:?}"))
                };
                let gain = field_bounds("0.0", fader_center);
                let peak = field_bounds("−∞", meter_center);
                assert!((gain.center().y - peak.center().y).abs() < 0.1);
                assert!(gain.right() < peak.left());
                for bounds in [gain, peak] {
                    let field = shapes
                        .iter()
                        .find_map(|shape| match &shape.shape {
                            egui::Shape::Rect(shape)
                                if shape.rect.contains_rect(bounds)
                                    && shape.rect.width() < 50.0 =>
                            {
                                Some(shape.rect)
                            }
                            _ => None,
                        })
                        .unwrap();
                    assert!(strip.contains_rect(field));
                    assert!((field.width() - NUMERIC_WIDTH).abs() < 0.1);
                }
                frame_sized(
                    &mut app,
                    &ctx,
                    vec![
                        egui::Event::PointerMoved(peak.center()),
                        button(peak.center(), true),
                    ],
                    size,
                );
                frame_sized(
                    &mut app,
                    &ctx,
                    vec![button(peak.center(), false), egui::Event::Text("20".into())],
                    size,
                );
                assert!(!ctx.egui_wants_keyboard_input());
                assert_eq!(format!("{:?}", app.session.project), project);
                assert!(!app.dirty);
            }
        }
    }
}

#[test]
fn instrument_and_timeline_use_their_track_scope_without_project_changes() {
    for color_theme in [settings::ColorTheme::Dark, settings::ColorTheme::Light] {
        let (mut app, audio) = fixture();
        app.session.project.tracks[0].name = "Audio only".into();
        let midi = app.session.project.add_midi_track().unwrap();
        app.session.project.tracks[1].name = "MIDI only".into();
        let clip = app.session.project.tracks[0].clips[0].id;
        app.select_clip(clip, audio, false);
        let project = format!("{:?}", app.session.project);
        let ctx = context();
        app.set_settings(
            &ctx,
            settings::AppSettings {
                theme: color_theme,
                ..Default::default()
            },
        );
        app.set_view_mode(ViewMode::Instrument, &ctx);
        let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
        let has = |shapes: &[egui::epaint::ClippedShape], name: &str| {
            shapes
                .iter()
                .any(|s| matches!(&s.shape, egui::Shape::Text(t) if t.galley.text() == name))
        };
        assert!(has(&shapes, "Select an instrument track"));
        assert!(!has(&shapes, "Add source"));
        app.track_browser.fixture_enabled = true;
        frame(&mut app, &ctx, vec![]);
        let point = app.track_browser.bounds.toggle.center();
        click(&mut app, &ctx, point);
        let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
        assert!(has(&shapes, "MIDI only"));
        assert!(has(&shapes, "Audio only"));
        let point = label_point(&mut app, &ctx, "MIDI only", None);
        click(&mut app, &ctx, point);
        assert_eq!(app.selected_track, Some(midi));
        assert_eq!(app.selected_clip, Some(clip));
        let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
        assert!(has(&shapes, "Layers"));
        assert!(!has(&shapes, "Add source"));
        assert!(!has(&shapes, "Add envelope"));
        assert!(app.instrument_catalog_bounds.toggle.is_positive());
        assert!(!has(&shapes, "Units"));
        app.set_view_mode(ViewMode::Timeline, &ctx);
        let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
        assert!(!has(&shapes, "Track effects are not available yet."));
        assert!(app.effects_bounds.strip.is_positive());
        assert_eq!(app.effects_bounds.library.width(), TRACK_WIDTH);
        assert!(!has(&shapes, "Layers"));
        assert!(!has(&shapes, "Add source"));
        let point = label_point(&mut app, &ctx, "MIDI only", None);
        click(&mut app, &ctx, point);
        let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
        assert!(has(&shapes, "Audio only"));
        assert!(has(&shapes, "MIDI only"));
        let point = label_point(&mut app, &ctx, "Audio only", None);
        click(&mut app, &ctx, point);
        assert_eq!(app.selected_track, Some(audio));
        assert_eq!(app.selected_clip, Some(clip));
        assert_eq!(format!("{:?}", app.session.project), project);
        assert!(!app.dirty);
    }
}

#[test]
fn instrument_empty_states_disable_editor_controls_until_midi_selection() {
    use crate::instrument_workspace::InstrumentSubview;

    for color_theme in [
        settings::ColorTheme::Dark,
        settings::ColorTheme::Light,
        settings::ColorTheme::Silver,
    ] {
        for target in ["audio", "group", "none", "master"] {
            let (mut app, audio) = fixture();
            let midi = app.session.project.add_midi_track().unwrap();
            let group = app.session.project.add_group_track().unwrap();
            let ctx = context();
            app.set_settings(
                &ctx,
                settings::AppSettings {
                    theme: color_theme,
                    ..Default::default()
                },
            );
            app.select_track(midi, false);
            app.set_view_mode(ViewMode::Instrument, &ctx);
            frame(&mut app, &ctx, vec![]);
            let header = app.instrument_catalog_bounds.track_column;
            let add = app.instrument_catalog_bounds.layer_add_tab;
            assert!(!app.midi_editor.layer_bounds.is_empty());
            match target {
                "audio" => app.select_track(audio, false),
                "group" => app.select_track(group, false),
                "master" => app.select_master(),
                _ => {
                    app.selected_track = None;
                    app.selected_tracks.clear();
                }
            }
            let before = app.session.project.clone();
            let selected_clip = app.selected_clip;
            let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
            assert_eq!(app.instrument_catalog_bounds.track_column, header);
            assert_eq!(app.instrument_catalog_bounds.layer_add_tab, Rect::NOTHING);
            assert!(app.midi_editor.layer_bounds.is_empty());
            let text = shapes
                .iter()
                .find_map(|shape| match &shape.shape {
                    egui::Shape::Text(t) if t.galley.text() == "Select an instrument track" => {
                        Some(t)
                    }
                    _ => None,
                })
                .expect("empty layer message");
            let bounds = text.galley.rect.translate(text.pos.to_vec2());
            assert!(bounds.left() >= header.right());
            assert!(bounds.top() > header.top());
            assert!(
                text.galley
                    .job
                    .sections
                    .iter()
                    .all(
                        |section| section.format.color == theme::palette(&ctx).secondary
                            && section.format.font_id.size
                                == egui::TextStyle::Small.resolve(&ctx.global_style()).size
                    )
            );
            for _ in 0..2 {
                frame(
                    &mut app,
                    &ctx,
                    vec![
                        egui::Event::PointerMoved(add.center()),
                        button(add.center(), true),
                    ],
                );
                frame(&mut app, &ctx, vec![button(add.center(), false)]);
            }
            for tab in app.instrument_catalog_bounds.subviews {
                super::instrument_catalog::click(&mut app, &ctx, tab.center(), false);
                assert_eq!(app.instrument_subview, InstrumentSubview::All);
            }
            assert_eq!(app.session.project, before);
            assert_eq!(app.selected_clip, selected_clip);
            assert!(!app.dirty);
            app.select_track(midi, false);
            frame(&mut app, &ctx, vec![]);
            assert!(!app.midi_editor.layer_bounds.is_empty());
            let count = app.session.project.tracks[1]
                .instrument
                .as_ref()
                .unwrap()
                .layers
                .len();
            frame(
                &mut app,
                &ctx,
                vec![
                    egui::Event::PointerMoved(add.center()),
                    button(add.center(), true),
                ],
            );
            assert_eq!(
                app.session.project.tracks[1]
                    .instrument
                    .as_ref()
                    .unwrap()
                    .layers
                    .len(),
                count
            );
            frame(&mut app, &ctx, vec![button(add.center(), false)]);
            assert_eq!(
                app.session.project.tracks[1]
                    .instrument
                    .as_ref()
                    .unwrap()
                    .layers
                    .len(),
                count + 1
            );
            assert_eq!(app.session.project.tracks[0], before.tracks[0]);
            assert!(app.dirty);
            let envelopes = app.instrument_catalog_bounds.subviews[1];
            super::instrument_catalog::click(&mut app, &ctx, envelopes.center(), false);
            assert_eq!(app.instrument_subview, InstrumentSubview::Envelopes);
        }
    }
}

#[test]
fn available_views_and_empty_states_support_the_shared_effects_workspace() {
    assert_eq!(
        ViewMode::ALL.map(ViewMode::label),
        ["Timeline", "Instrument", "Mixer"]
    );
    let mut app = DawUi::default();
    let ctx = context();
    for mode in ViewMode::ALL {
        app.set_view_mode(mode, &ctx);
        let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
        assert_eq!(
            app.effects_bounds.library.is_positive(),
            app.effects_catalog_visible()
        );
        assert_eq!(
            app.effects_bounds.strip.is_positive(),
            app.effects_lane_visible()
        );
        assert!(app.effects_bounds.toolbar.is_positive());
        if mode == ViewMode::Instrument {
            assert!(
                shapes
                    .iter()
                    .any(|s| matches!(&s.shape, egui::Shape::Text(t)
                if t.galley.text() == "Select an instrument track"))
            );
        }
        assert!(!app.dirty);
    }
    let mut output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 800.0))),
            ..Default::default()
        },
        |ui| {
            ui.horizontal(|ui| app.view_controls(ui));
            app.view_menu(ui);
        },
    );
    let labels: Vec<_> = output
        .shapes
        .iter()
        .filter_map(|s| match &s.shape {
            egui::Shape::Text(text) => Some(text.galley.text()),
            _ => None,
        })
        .collect();
    assert!(!labels.contains(&"Effects"));
    for mode in ViewMode::ALL {
        assert_eq!(
            labels
                .iter()
                .filter(|label| **label == mode.label())
                .count(),
            2
        );
    }
    output.textures_delta.clear();
}

#[test]
fn numbered_view_shortcuts_switch_with_exact_modifiers_and_preserve_project_state() {
    for os in [
        egui::os::OperatingSystem::Mac,
        egui::os::OperatingSystem::Windows,
        egui::os::OperatingSystem::Nix,
    ] {
        let (mut app, track) = fixture();
        let ctx = context();
        ctx.set_os(os);
        let modifiers = if os.is_mac() {
            egui::Modifiers {
                mac_cmd: true,
                command: true,
                ..Default::default()
            }
        } else {
            egui::Modifiers {
                ctrl: true,
                command: true,
                ..Default::default()
            }
        };
        let event = |mode: ViewMode, repeat, modifiers| egui::Event::Key {
            key: mode.shortcut().logical_key,
            physical_key: None,
            pressed: true,
            repeat,
            modifiers,
        };
        let press = |app: &mut DawUi, mode: ViewMode, repeat, modifiers| {
            frame(app, &ctx, vec![event(mode, repeat, modifiers)]);
            let mut release = event(mode, false, modifiers);
            if let egui::Event::Key { pressed, .. } = &mut release {
                *pressed = false;
            }
            frame(app, &ctx, vec![release]);
        };
        assert_eq!(
            ViewMode::ALL.map(|mode| mode.shortcut().logical_key),
            [egui::Key::Num1, egui::Key::Num2, egui::Key::Num3]
        );
        let clip = app.session.project.tracks[0].clips[0].id;
        app.select_clip(clip, track, false);
        app.zoom = 123.0;
        app.scroll = 7.0;
        let original = serde_json::to_value(&app.session.project).unwrap();
        for mode in ViewMode::ALL.into_iter().chain([ViewMode::Timeline]) {
            press(&mut app, mode, false, modifiers);
            assert_eq!(app.view_mode(), mode);
            assert_eq!(
                serde_json::to_value(&app.session.project).unwrap(),
                original
            );
            assert_eq!(app.selected_clip, Some(clip));
            assert!(app.track_selected(track));
            assert_eq!((app.zoom, app.scroll), (123.0, 7.0));
            assert!(!app.dirty);
        }
        for rejected in [
            egui::Modifiers::NONE,
            modifiers | egui::Modifiers::SHIFT,
            modifiers | egui::Modifiers::ALT,
        ] {
            press(&mut app, ViewMode::Mixer, false, rejected);
            assert_eq!(app.view_mode(), ViewMode::Timeline);
        }
        frame(
            &mut app,
            &ctx,
            vec![event(ViewMode::Mixer, false, modifiers)],
        );
        assert_eq!(app.view_mode(), ViewMode::Mixer);
        app.set_view_mode(ViewMode::Timeline, &ctx);
        frame(
            &mut app,
            &ctx,
            vec![event(ViewMode::Mixer, true, modifiers)],
        );
        assert_eq!(app.view_mode(), ViewMode::Timeline);
        let mut release = event(ViewMode::Mixer, false, modifiers);
        if let egui::Event::Key { pressed, .. } = &mut release {
            *pressed = false;
        }
        frame(&mut app, &ctx, vec![release]);
        app.settings_open = true;
        press(&mut app, ViewMode::Mixer, false, modifiers);
        assert_eq!(app.view_mode(), ViewMode::Timeline);
        app.settings_open = false;
        app.track_drag = Some(track);
        press(&mut app, ViewMode::Mixer, false, modifiers);
        assert_eq!(app.view_mode(), ViewMode::Timeline);
        app.track_drag = None;
        app.track_name_edit = Some(TrackNameEdit {
            track,
            text: "Uncommitted".into(),
            focus: true,
        });
        press(&mut app, ViewMode::Mixer, false, modifiers);
        assert_eq!(app.view_mode(), ViewMode::Mixer);
        assert!(app.track_name_edit.is_none());
        assert_eq!(
            serde_json::to_value(&app.session.project).unwrap(),
            original
        );
        app.use_native_menu();
        press(&mut app, ViewMode::Timeline, false, modifiers);
        assert_eq!(
            app.view_mode(),
            ViewMode::Mixer,
            "Native menu owns this key press"
        );
        app.set_view_mode(ViewMode::Timeline, &ctx);
        press(&mut app, ViewMode::Mixer, false, modifiers);
        assert_eq!(app.view_mode(), ViewMode::Timeline);
        assert!(!app.dirty);
    }
}

#[test]
fn output_spacing_uses_visible_edges_instead_of_widget_slots() {
    for color_theme in [settings::ColorTheme::Dark, settings::ColorTheme::Light] {
        for pan in [-1.0, 0.0, 1.0] {
            let (mut app, track) = fixture();
            let ctx = context();
            app.set_effects_lane_visible(false);
            app.view_mode = ViewMode::Mixer;
            app.set_settings(
                &ctx,
                settings::AppSettings {
                    theme: color_theme,
                    ..Default::default()
                },
            );
            app.session
                .project
                .tracks
                .iter_mut()
                .find(|t| t.id == track)
                .unwrap()
                .pan = pan;
            let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
            let strip = app.mixer_bounds[&track];
            let fader = app.mixer_faders[&Some(track)];
            let field = |text: &str, width: f32, before: f32| {
                let text = shapes
                    .iter()
                    .find_map(|s| match &s.shape {
                        egui::Shape::Text(t) if t.galley.text() == text => {
                            let r = t.galley.rect.translate(t.pos.to_vec2());
                            (strip.contains_rect(r) && r.bottom() < before).then_some(r)
                        }
                        _ => None,
                    })
                    .unwrap_or_else(|| panic!("Missing {text} in {strip:?}"));
                shapes
                    .iter()
                    .find_map(|s| match &s.shape {
                        egui::Shape::Rect(r)
                            if (r.rect.width() - width).abs() < 0.1
                                && r.rect.contains_rect(text) =>
                        {
                            Some(r.visual_bounding_rect())
                        }
                        _ => None,
                    })
                    .expect("visible control frame")
            };
            let pan_field = field(&format!("{pan:.2}"), NUMERIC_WIDTH, fader.top());
            let gain = field("0.0", NUMERIC_WIDTH, fader.top());
            let peak = field("−∞", NUMERIC_WIDTH, fader.top());
            let mute = field("M", 2.0 * toolbars::CONTROL_HEIGHT + 1.0, strip.bottom());
            let divider = shapes
                .iter()
                .filter_map(|s| match &s.shape {
                    egui::Shape::LineSegment { points, stroke }
                        if (points[0].x - strip.left()).abs() < 0.1
                            && (points[1].x - strip.right()).abs() < 0.1
                            && (points[0].y - points[1].y).abs() < 0.1
                            && points[0].y < pan_field.top() =>
                    {
                        Some(points[0].y + stroke.width * 0.5)
                    }
                    _ => None,
                })
                .max_by(f32::total_cmp)
                .expect("send/output divider");
            let pan_face = shapes
                .iter()
                .filter(|s| {
                    matches!(
                        s.shape,
                        egui::Shape::Path(_)
                            | egui::Shape::Circle(_)
                            | egui::Shape::LineSegment { .. }
                    )
                })
                .map(|s| s.shape.visual_bounding_rect())
                .filter(|r| {
                    r.width() < 32.0
                        && r.height() < 32.0
                        && strip.contains_rect(*r)
                        && r.top() > divider
                        && r.bottom() < pan_field.top()
                })
                .fold(Rect::NOTHING, |a, b| a.union(b));
            assert!(pan_face.is_positive());
            let rail = shapes
                .iter()
                .find_map(|s| match &s.shape {
                    egui::Shape::Rect(r)
                        if (r.rect.width() - 8.0).abs() < 0.1
                            && (r.rect.height() - fader.height()).abs() < 0.1
                            && r.rect.left() > fader.right()
                            && strip.contains_rect(r.rect) =>
                    {
                        Some(r.rect)
                    }
                    _ => None,
                })
                .expect("full-height meter rail");
            for (name, gap) in [
                ("divider / pan", pan_face.top() - divider),
                ("pan / field", pan_field.top() - pan_face.bottom()),
                ("pan field / gain fields", gain.top() - pan_field.bottom()),
                ("gain / fader", fader.top() - gain.bottom()),
                ("peak / meter", rail.top() - peak.bottom()),
                ("rail / buttons", mute.top() - fader.bottom()),
                ("bottom padding", strip.bottom() - 1.0 - mute.bottom()),
            ] {
                assert!((gap - 8.0).abs() < 0.15, "{name}: {gap} (pan {pan})");
            }
            assert!((rail.top() - fader.top()).abs() < 0.1);
            assert!((rail.bottom() - fader.bottom()).abs() < 0.1);
            assert!((app.mixer_faders[&None].top() - fader.top()).abs() < 0.1);
        }
    }
}

#[test]
fn mixer_effect_stack_power_name_and_catalog_act_independently() {
    let (mut app, track) = fixture();
    let ctx = context();
    let effect = daw_core::EffectInstance::drive_v2();
    let id = effect.id;
    let target = daw_core::EffectChainTarget::Track(track);
    app.session
        .project
        .edit(target.edit(vec![effect], false))
        .unwrap();
    app.view_mode = ViewMode::Mixer;
    app.set_effects_lane_visible(false);
    frame(&mut app, &ctx, vec![]);
    let strip = app.mixer_bounds[&track];
    let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
    let label = shapes
        .iter()
        .find_map(|shape| match &shape.shape {
            egui::Shape::Text(text) if text.galley.text() == "Drive" => {
                let center = text.pos + text.galley.size() * 0.5;
                strip.contains(center).then_some(center)
            }
            _ => None,
        })
        .expect("Drive is visible in the stack");
    let click = |app: &mut DawUi, point: Pos2| {
        frame(
            app,
            &ctx,
            vec![egui::Event::PointerMoved(point), button(point, true)],
        );
        frame(app, &ctx, vec![button(point, false)]);
    };
    click(&mut app, Pos2::new(strip.left() + 19.0, label.y));
    assert_eq!(
        app.effect_chain(target).unwrap().0[0].unit.enabled(),
        Some(false)
    );
    assert!(!app.effects_lane_visible());

    click(&mut app, Pos2::new(strip.right() - 18.0, label.y));
    let menu = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
    assert!(menu.iter().any(|shape| matches!(&shape.shape,
        egui::Shape::Text(text) if text.galley.text() == "Dynamics")));
    assert_eq!(app.effect_chain(target).unwrap().0[0].id, id);
    assert!(!app.effects_lane_visible());
    egui::Popup::close_all(&ctx);

    click(&mut app, label);
    frame(&mut app, &ctx, vec![]);
    assert!(app.effects_lane_visible());
    assert_eq!(app.selected_effects, HashSet::from([id]));
    assert_eq!(
        app.effect_chain(target).unwrap().0[0].unit.enabled(),
        Some(false)
    );
}

#[test]
fn mixer_effect_name_drag_reorders_the_shared_chain_on_release() {
    let ctx = context();
    check_mixer_effect_drag(&ctx, |_, _| {});
}

pub(super) fn check_mixer_effect_drag(
    ctx: &egui::Context,
    mut capture: impl FnMut(&mut DawUi, &str),
) {
    let mut app = DawUi::default();
    let track = app.session.project.add_track().unwrap();
    let destination = daw_core::EffectChainTarget::Track(track);
    let first = daw_core::EffectInstance::drive_v2();
    let second = daw_core::EffectInstance::compressor();
    app.session
        .project
        .edit(destination.edit(vec![first.clone(), second.clone()], false))
        .unwrap();
    app.set_view_mode(ViewMode::Mixer, ctx);
    app.set_effects_lane_visible(false);
    capture(&mut app, "mixer-effect-drag-before");
    frame(&mut app, ctx, vec![]);
    let strip = app.mixer_bounds[&track];
    let start = label_point(&mut app, ctx, "Compressor", Some(strip));
    let end = label_point(&mut app, ctx, "Drive", Some(strip)) - Vec2::new(0.0, 4.0);
    for cancel in [true, false] {
        frame(
            &mut app,
            ctx,
            vec![egui::Event::PointerMoved(start), button(start, true)],
        );
        frame(&mut app, ctx, vec![egui::Event::PointerMoved(end)]);
        assert_eq!(
            app.effect_chain(destination).unwrap().0,
            [first.clone(), second.clone()]
        );
        if cancel {
            frame(&mut app, ctx, vec![key(egui::Key::Escape)]);
        } else {
            capture(&mut app, "mixer-effect-drag-preview");
        }
        frame(&mut app, ctx, vec![button(end, false)]);
        if cancel {
            assert_eq!(
                app.effect_chain(destination).unwrap().0,
                [first.clone(), second.clone()]
            );
        }
        assert!(
            !app.effects_lane_visible(),
            "Dragging must not focus the effect."
        );
    }
    assert_eq!(
        app.effect_chain(destination).unwrap().0,
        [second.clone(), first]
    );
    let label = label_point(&mut app, ctx, "Compressor", Some(strip));
    click(&mut app, ctx, label);
    frame(&mut app, ctx, vec![]);
    assert!(app.effects_lane_visible());
    assert_eq!(app.selected_effects, HashSet::from([second.id]));
    assert_eq!(app.effects_bounds.chain.first().unwrap().0, second.id);
    capture(&mut app, "mixer-effect-drag-after");
}

#[test]
fn timeline_track_mixer_follows_selection_and_parent_bus() {
    let (mut app, track) = fixture();
    let group = app.session.project.add_group_track().unwrap();
    app.session
        .project
        .edit(Edit::MoveTrack {
            track_id: track,
            group_id: Some(group),
            index: 1,
        })
        .unwrap();
    let ctx = context();
    ctx.data_mut(|data| {
        data.insert_temp(egui::Id::new("test-frame-size"), Vec2::new(1280.0, 960.0))
    });
    frame(&mut app, &ctx, vec![]);
    let before = app.session.project.clone();
    let toggle = app.effects_bounds.track_mixer_toggle.center();
    click(&mut app, &ctx, toggle);
    assert!(app.view_panel_selected(ViewPanel::TrackMixer));
    assert!(!app.clip_settings_visible);
    app.select_track(track, false);
    frame(&mut app, &ctx, vec![]);
    let panel = app.effects_bounds.track_mixer;
    let current = app.mixer_bounds[&track];
    let parent = app.mixer_bounds[&group];
    assert_eq!(current.right(), parent.left());
    assert!(panel.contains_rect(current));
    assert!(panel.contains_rect(parent));
    assert!(app.timeline_bounds.right() <= panel.left());
    assert!(app.lane_bounds.values().all(|r| r.right() <= panel.left()));
    app.select_track(group, false);
    frame(&mut app, &ctx, vec![]);
    assert_eq!(app.mixer_bounds[&group].right(), app.master_bounds.left());
    app.select_master();
    let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
    assert!(shapes.iter().any(|shape| matches!(&shape.shape,
        egui::Shape::Text(text) if text.galley.text() == "Master"
            && app.effects_bounds.track_mixer.contains(text.pos))));
    assert_eq!(app.session.project, before);
    assert!(!app.dirty);
    app.toggle_view_panel(ViewPanel::ClipSettings, &ctx);
    assert!(app.clip_settings_visible);
    assert!(!app.track_mixer_visible);
    app.toggle_view_panel(ViewPanel::TrackMixer, &ctx);
    app.set_view_mode(ViewMode::Mixer, &ctx);
    assert!(!app.view_panel_selected(ViewPanel::TrackMixer));
    app.set_view_mode(ViewMode::Timeline, &ctx);
    assert!(app.view_panel_selected(ViewPanel::TrackMixer));
}

#[test]
fn timeline_track_mixer_edits_both_strips_and_blocks_controls_during_dialogs() {
    let (mut app, track) = fixture();
    let ctx = context();
    app.select_track(track, false);
    frame(&mut app, &ctx, vec![]);
    app.toggle_view_panel(ViewPanel::TrackMixer, &ctx);
    frame(&mut app, &ctx, vec![]);
    let panel = app.effects_bounds.track_mixer;
    // The effects stack can put the lower controls below the viewport.
    frame(
        &mut app,
        &ctx,
        vec![
            egui::Event::PointerMoved(panel.center()),
            egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: Vec2::new(0.0, -240.0),
                modifiers: egui::Modifiers::NONE,
                phase: egui::TouchPhase::Move,
            },
        ],
    );
    frame(&mut app, &ctx, vec![]);
    let mute = label_point(&mut app, &ctx, "M", Some(panel));
    click(&mut app, &ctx, mute);
    assert!(app.session.project.tracks[0].muted);
    for key in [Some(track), None] {
        let fader = app.mixer_faders[&key];
        click(
            &mut app,
            &ctx,
            Pos2::new(fader.center().x, fader.top() + 1.0),
        );
    }
    assert!(app.session.project.tracks[0].gain_db > 0.0);
    assert!(app.session.project.master.gain_db > 0.0);
    let before = app.session.project.clone();
    app.settings_open = true;
    click(&mut app, &ctx, mute);
    assert_eq!(app.session.project, before);
}

#[test]
fn timeline_track_mixer_handles_empty_selection_returns_and_narrow_layouts() {
    let (mut app, _) = fixture();
    let return_track = app.session.project.add_return_track().unwrap();
    let ctx = context();
    frame(&mut app, &ctx, vec![]);
    app.toggle_view_panel(ViewPanel::TrackMixer, &ctx);
    let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
    assert!(shapes.iter().any(|shape| matches!(&shape.shape,
        egui::Shape::Text(text) if text.galley.text() == "Select a track")));
    app.select_track(return_track, false);
    frame(&mut app, &ctx, vec![]);
    assert_eq!(
        app.mixer_bounds[&return_track].right(),
        app.master_bounds.left()
    );
    let before = app.session.project.clone();
    for size in [Vec2::new(900.0, 500.0), Vec2::new(650.0, 400.0)] {
        frame_sized(&mut app, &ctx, vec![], size);
        let panel = app.effects_bounds.track_mixer;
        assert!(panel.is_positive());
        assert!(app.timeline_bounds.right() <= panel.left());
        assert!(panel.right() <= app.effects_bounds.clip_settings_toolbar.left());
        assert!(app.mixer_faders[&Some(return_track)].is_positive());
    }
    assert_eq!(app.session.project, before);
    assert!(!app.dirty);
}

#[test]
fn timeline_track_mixer_placeholder_matches_clip_settings_and_uses_one_toolbar_divider() {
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
        frame(&mut app, &ctx, vec![]);
        app.toggle_view_panel(ViewPanel::ClipSettings, &ctx);
        let clip_shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
        let text = |shapes: &[egui::epaint::ClippedShape], label: &str| {
            shapes
                .iter()
                .find_map(|shape| match &shape.shape {
                    egui::Shape::Text(text) if text.galley.text() == label => Some(text.clone()),
                    _ => None,
                })
                .unwrap_or_else(|| panic!("Missing {label}"))
        };
        let clip_prompt = text(&clip_shapes, "Select a clip");
        let clip_header = text(&clip_shapes, "Clip settings");
        app.toggle_view_panel(ViewPanel::TrackMixer, &ctx);
        let mixer_shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
        let mixer_prompt = text(&mixer_shapes, "Select a track");
        let mixer_header = text(&mixer_shapes, "Track mixer");
        assert_eq!(
            clip_prompt.pos - clip_header.pos,
            mixer_prompt.pos - mixer_header.pos
        );
        assert_eq!(
            clip_prompt.galley.job.sections[0].format,
            mixer_prompt.galley.job.sections[0].format
        );
        for selected in [false, true] {
            if selected {
                app.select_track(track, false);
            }
            let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
            let panel = app.effects_bounds.track_mixer;
            let dividers = shapes
                .iter()
                .filter(|shape| {
                    matches!(&shape.shape,
                        egui::Shape::LineSegment { points, stroke }
                            if (points[0].x - points[1].x).abs() < 0.01
                                && (points[0].x - panel.right()).abs() <= 1.0
                                && (points[0].y - panel.top()).abs() < 0.1
                                && (points[1].y - panel.bottom()).abs() < 0.1
                                && stroke.width == 1.0
                    )
                })
                .count();
            assert_eq!(dividers, 1, "one toolbar divider, selected={selected}");
        }
    }
}

#[test]
fn timeline_track_mixer_keeps_its_panel_header_above_every_selected_strip() {
    for color_theme in [settings::ColorTheme::Dark, settings::ColorTheme::Light] {
        let (mut app, audio) = fixture();
        let group = app.session.project.add_group_track().unwrap();
        let return_track = app.session.project.add_return_track().unwrap();
        let ctx = context();
        app.set_settings(
            &ctx,
            settings::AppSettings {
                theme: color_theme,
                ..Default::default()
            },
        );
        frame(&mut app, &ctx, vec![]);
        app.toggle_view_panel(ViewPanel::TrackMixer, &ctx);
        let before = app.session.project.clone();
        let mut header_position = None;
        for selected in [None, Some(audio), Some(group), Some(return_track), None] {
            if let Some(id) = selected {
                app.select_track(id, false);
            } else if header_position.is_some() {
                app.select_master();
            }
            let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
            let panel = app.effects_bounds.track_mixer;
            let headers: Vec<_> = shapes
                .iter()
                .filter_map(|shape| match &shape.shape {
                    egui::Shape::Text(text)
                        if text.galley.text() == "Track mixer" && panel.contains(text.pos) =>
                    {
                        Some(text.pos)
                    }
                    _ => None,
                })
                .collect();
            assert_eq!(
                headers.len(),
                1,
                "one panel header with selection {selected:?}"
            );
            if let Some(position) = header_position {
                assert_eq!(headers[0], position);
            } else {
                header_position = Some(headers[0]);
            }
            if selected.is_some() || app.master_selected {
                for strip in app
                    .mixer_bounds
                    .values()
                    .chain(std::iter::once(&app.master_bounds))
                {
                    assert!(
                        strip.top() >= panel.top() + toolbars::HEIGHT,
                        "strip must start below the fixed panel header"
                    );
                }
            }
        }
        assert_eq!(app.session.project, before);
        assert!(!app.dirty);
    }
}

#[test]
fn mixer_output_destinations_follow_groups_in_both_views_without_master_rows() {
    for color_theme in [settings::ColorTheme::Dark, settings::ColorTheme::Light] {
        let (mut app, track) = fixture();
        let outer = app.session.project.add_group_track().unwrap();
        let inner = app.session.project.add_group_track().unwrap();
        app.session
            .project
            .edit(Edit::MoveTrack {
                track_id: inner,
                group_id: Some(outer),
                index: 2,
            })
            .unwrap();
        app.session
            .project
            .edit(Edit::MoveTrack {
                track_id: track,
                group_id: Some(inner),
                index: 2,
            })
            .unwrap();
        let root = app.session.project.add_midi_track().unwrap();
        let returns = app.session.project.add_return_track().unwrap();
        app.session
            .project
            .tracks
            .iter_mut()
            .find(|t| t.id == track)
            .unwrap()
            .sends = vec![daw_core::TrackSend::new(returns)];
        let ctx = context();
        app.set_settings(
            &ctx,
            settings::AppSettings {
                theme: color_theme,
                ..Default::default()
            },
        );
        let outer_name = app
            .session
            .project
            .tracks
            .iter()
            .find(|t| t.id == outer)
            .unwrap()
            .name
            .clone();
        let inner_name = app
            .session
            .project
            .tracks
            .iter()
            .find(|t| t.id == inner)
            .unwrap()
            .name
            .clone();
        for view in [ViewMode::Mixer, ViewMode::Timeline] {
            app.set_view_mode(view, &ctx);
            if view == ViewMode::Timeline {
                app.toggle_view_panel(ViewPanel::TrackMixer, &ctx);
            }
            for (id, destination, input) in [
                (track, inner_name.as_str(), "Mono 1"),
                (inner, outer_name.as_str(), "None"),
                (outer, "Master", "None"),
                (root, "Master", "MIDI Input"),
                (returns, "Master", "None"),
            ] {
                app.select_track(id, false);
                let before = app.session.project.clone();
                frame(&mut app, &ctx, vec![]);
                let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
                let strip = app.mixer_bounds[&id];
                assert_destination_row(&shapes, &ctx, strip, Some(destination));
                let input_label = shapes
                    .iter()
                    .find_map(|shape| match &shape.shape {
                        egui::Shape::Text(text)
                            if strip.contains(text.pos) && text.galley.text() == input =>
                        {
                            Some(text)
                        }
                        _ => None,
                    })
                    .expect("mixer input label in its strip");
                let input_center = input_label.pos.x + input_label.galley.size().x / 2.0;
                assert!((input_center - strip.center().x).abs() < 0.6);
                let small = egui::TextStyle::Small.resolve(&ctx.global_style()).size;
                assert!(
                    input_label.galley.job.sections.iter().all(|section| section
                        .format
                        .font_id
                        .size
                        == small)
                );
                assert!(
                    shapes.iter().any(|shape| matches!(&shape.shape,
                        egui::Shape::Text(text) if strip.contains(text.pos)
                            && text.galley.text() == destination && text.pos.y > input_label.pos.y
                    )),
                    "input precedes the destination"
                );
                if app.master_bounds.is_positive()
                    && (view == ViewMode::Mixer
                        || app
                            .effects_bounds
                            .track_mixer
                            .contains(app.master_bounds.min))
                {
                    assert_destination_row(&shapes, &ctx, app.master_bounds, None);
                }
                assert_eq!(app.session.project, before);
                assert!(!app.dirty);
            }
            app.select_master();
            let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
            assert_destination_row(&shapes, &ctx, app.master_bounds, None);
        }
        app.set_view_mode(ViewMode::Mixer, &ctx);
        let long_name = "A group destination name that exceeds the strip width";
        app.session
            .project
            .tracks
            .iter_mut()
            .find(|t| t.id == inner)
            .unwrap()
            .name = long_name.into();
        frame(&mut app, &ctx, vec![]);
        let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
        assert_destination_row(&shapes, &ctx, app.mixer_bounds[&track], Some(long_name));
        app.session
            .project
            .edit(Edit::MoveTrack {
                track_id: track,
                group_id: Some(outer),
                index: 2,
            })
            .unwrap();
        let before = app.session.project.clone();
        let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
        assert_destination_row(&shapes, &ctx, app.mixer_bounds[&track], Some(&outer_name));
        assert_eq!(app.session.project, before);
        assert!(!app.dirty);
    }
}

#[test]
fn centered_mixer_input_menu_selects_midi_channels_and_disables_missing_inputs() {
    let (mut app, _) = fixture();
    let midi = app.session.project.add_midi_track().unwrap();
    let ctx = context();
    app.set_view_mode(ViewMode::Mixer, &ctx);
    frame(&mut app, &ctx, vec![]);

    let master = app.master_bounds;
    let none = label_point(&mut app, &ctx, "None", Some(master));
    click(&mut app, &ctx, none);
    assert!(!egui::Popup::is_any_open(&ctx));
    assert!(!app.dirty);

    let strip = app.mixer_bounds[&midi];
    let output = label_point(&mut app, &ctx, "Master", Some(strip));
    click(&mut app, &ctx, output);
    assert!(!egui::Popup::is_any_open(&ctx));
    assert!(!app.dirty);

    let input = label_point(&mut app, &ctx, "MIDI Input", Some(strip));
    click(&mut app, &ctx, input);
    let channel = label_point(&mut app, &ctx, "Channel 2", None);
    click(&mut app, &ctx, channel);
    let track = app
        .session
        .project
        .tracks
        .iter()
        .find(|t| t.id == midi)
        .unwrap();
    assert_eq!(track.midi_options.input_channel, Some(1));
    assert!(!egui::Popup::is_any_open(&ctx));
}

fn assert_destination_row(
    shapes: &[egui::epaint::ClippedShape],
    ctx: &egui::Context,
    strip: Rect,
    destination: Option<&str>,
) {
    let header_top = shapes
        .iter()
        .find_map(|shape| match &shape.shape {
            egui::Shape::Rect(r)
                if r.stroke.is_empty()
                    && r.rect.width() == strip.width()
                    && r.rect.height() == panels::HEADER_HEIGHT
                    && r.rect.left() == strip.left()
                    && r.rect.top() >= strip.top()
                    && r.rect.top() <= strip.top() + 36.0 =>
            {
                Some(r.rect.top())
            }
            _ => None,
        })
        .expect("fixed-height mixer header");
    let destination_top = header_top + panels::HEADER_HEIGHT + toolbars::CONTROL_HEIGHT + 16.0;
    let row_surface = |top: f32| {
        shapes.iter().find_map(|shape| match &shape.shape {
            egui::Shape::Rect(r)
                if (r.rect.width() - strip.width() + 16.0).abs() < 0.1
                    && (r.rect.height() - toolbars::CONTROL_HEIGHT).abs() < 0.1
                    && r.rect.left() >= strip.left()
                    && r.rect.right() <= strip.right()
                    && (r.rect.top() - top).abs() < 0.1 =>
            {
                Some(r)
            }
            _ => None,
        })
    };
    let destination_surface = row_surface(destination_top);
    let Some(destination) = destination else {
        assert!(destination_surface.is_none());
        assert!(
            shapes.iter().any(|shape| matches!(&shape.shape,
                egui::Shape::Text(text) if strip.contains(text.pos) && text.galley.text() == "None"
                    && text.pos.y < destination_top
            )),
            "Master has no recording input"
        );
        let header =
            Rect::from_min_size(strip.min, Vec2::new(strip.width(), panels::HEADER_HEIGHT));
        assert!(
            shapes.iter().any(|shape| matches!(&shape.shape,
                egui::Shape::Rect(rect) if rect.rect == header
                    && rect.fill == theme::unit_header_fill(ctx, false)
                    && rect.stroke.is_empty()
            )),
            "Master strip header must use the neutral unit-header fill"
        );
        return;
    };
    let output = destination_surface.expect("full-width output surface");
    let input = row_surface(destination_top - toolbars::CONTROL_HEIGHT - 8.0)
        .expect("full-width input surface");
    assert_eq!(input.rect.size(), output.rect.size());
    assert_eq!(input.corner_radius, output.corner_radius);
    let input_disabled = shapes.iter().any(|shape| {
        matches!(&shape.shape,
            egui::Shape::Text(text) if input.rect.contains(text.pos) && text.galley.text() == "None"
        )
    });
    if !input_disabled {
        assert_eq!(input.fill, output.fill);
        assert_eq!(input.stroke, output.stroke);
    }
    let row = output.rect;
    assert!((row.left() - strip.left() - 8.0).abs() < 0.1);
    assert!((strip.right() - row.right() - 8.0).abs() < 0.1);
    if let Some(send) = shapes.iter().find_map(|shape| match &shape.shape {
        egui::Shape::Text(t)
            if t.galley.text() == "Return 1" && strip.contains(t.pos) && t.pos.y > row.bottom() =>
        {
            Some(Rect::from_min_size(t.pos, t.galley.size()))
        }
        _ => None,
    }) {
        let send_border = shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Rect(r)
                    if r.stroke.is_empty()
                        && r.fill == theme::unit_separator(ctx)
                        && r.rect.height() < 30.0
                        && r.rect.contains_rect(send) =>
                {
                    Some(r.rect)
                }
                _ => None,
            })
            .expect("send input group surface");
        assert!(
            (row.left() - send_border.left()).abs() < 0.1,
            "destination {row:?}, send {send_border:?}"
        );
    }
    let text = shapes
        .iter()
        .find_map(|shape| match &shape.shape {
            egui::Shape::Text(text)
                if text.galley.text() == destination && row.contains(text.pos) =>
            {
                Some(text)
            }
            _ => None,
        })
        .expect("destination text in its strip");
    assert!(row.contains_rect(Rect::from_min_size(text.pos, text.galley.size())));
    let small = egui::TextStyle::Small.resolve(&ctx.global_style()).size;
    assert!(
        text.galley
            .job
            .sections
            .iter()
            .all(|s| s.format.font_id.size == small)
    );
    let icon = icons::Lucide::ArrowRight
        .size(icons::TOOLBAR_ICON_SIZE)
        .stroke_width(2.0)
        .color(theme::palette(ctx).secondary);
    let egui::load::TexturePoll::Ready { texture } = ctx
        .try_load_texture(
            &icon.uri(),
            egui::TextureOptions::LINEAR,
            egui::load::SizeHint::Size {
                width: 16,
                height: 16,
                maintain_aspect_ratio: false,
            },
        )
        .unwrap()
    else {
        panic!("output arrow texture");
    };
    assert!(
        shapes
            .iter()
            .any(|shape| matches!(&shape.shape, egui::Shape::Rect(r)
        if r.brush.as_ref().is_some_and(|b| b.fill_texture_id == texture.id)
            && row.contains_rect(r.rect) && r.rect.right() < text.pos.x))
    );
}

#[test]
fn mixer_escape_deselects_tracks_and_master_and_preserves_hidden_clips() {
    for master in [false, true] {
        let (mut app, track) = fixture();
        let second = app.session.project.add_track().unwrap();
        let ctx = context();
        let clip = app.session.project.tracks[0].clips[0].id;
        app.select_clip(clip, track, false);
        app.select_track(second, true);
        if master {
            app.select_master();
        }
        app.view_mode = ViewMode::Mixer;
        frame(&mut app, &ctx, vec![]);
        let before = app.session.project.clone();
        let dirty = app.dirty;
        let clips = app.selected_clips.clone();
        frame(&mut app, &ctx, vec![key(egui::Key::Escape)]);
        assert!(app.selected_track.is_none());
        assert!(app.selected_tracks.is_empty());
        assert!(!app.master_selected);
        assert_eq!(app.selected_clip, Some(clip));
        assert_eq!(app.selected_clips, clips);
        assert_eq!(app.session.project, before);
        assert_eq!(app.dirty, dirty);
    }
}

#[test]
fn mixer_escape_cancels_track_rename_before_deselection() {
    let (mut app, track) = fixture();
    let ctx = context();
    app.view_mode = ViewMode::Mixer;
    app.select_track(track, false);
    app.track_name_edit = Some(TrackNameEdit {
        track,
        text: "Draft".into(),
        focus: true,
    });
    frame(&mut app, &ctx, vec![]);
    let before = app.session.project.clone();
    frame(&mut app, &ctx, vec![key(egui::Key::Escape)]);
    assert_eq!(app.selected_track, Some(track));
    assert_eq!(app.session.project, before);
}

#[test]
fn mixer_master_and_right_toolbar_share_one_divider() {
    for lane in [false, true] {
        let (mut app, _) = fixture();
        let ctx = context();
        app.view_mode = ViewMode::Mixer;
        app.set_effects_lane_visible(lane);
        let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 841.0));
        let master = app.master_bounds;
        let dividers = shapes
            .iter()
            .filter(|shape| {
                matches!(&shape.shape,
                    egui::Shape::LineSegment { points, stroke }
                    if points[0].x == points[1].x
                        && (points[0].x - master.right()).abs() <= 1.0
                        && points[0].y.min(points[1].y) <= master.top() + 1.0
                        && points[0].y.max(points[1].y) >= master.bottom() - 1.0
                        && *stroke == Stroke::new(1.0, theme::palette(&ctx).border)
                )
            })
            .count();
        assert_eq!(dividers, 1, "effects lane open={lane}");
    }
}
