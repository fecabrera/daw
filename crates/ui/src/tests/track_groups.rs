use super::*;
use daw_core::{EffectChainTarget, EffectInstance, TrackKind};
pub(super) fn grouped_fixture() -> (DawUi, egui::Context, Id, [Id; 3]) {
    let (mut app, ids, _) = multi_clip_fixture();
    let ctx = context();
    frame(&mut app, &ctx, vec![]);
    app.select_track(ids[0], false);
    app.select_track(ids[1], true);
    app.perform_track_action(TrackAction::Group, &ctx);
    let group = app.selected_track.unwrap();
    assert_eq!(app.session.project.tracks[0].kind, TrackKind::Group);
    frame(&mut app, &ctx, vec![]);
    (app, ctx, group, ids)
}
#[test]
fn track_color_strips_cover_headers_and_only_the_group_nesting_gutter() {
    for color_theme in settings::ColorTheme::ALL {
        for rows_collapsed in [false, true] {
            let (mut app, ctx, inner, ids) = grouped_fixture();
            let outer = Id::new_v4();
            app.edit(Edit::GroupTracks {
                track_ids: vec![inner, ids[2]],
                group_id: outer,
                name: "Outer".into(),
            });
            for (i, track) in app.session.project.tracks.iter_mut().enumerate() {
                track.color = daw_core::RgbColor {
                    r: 40 + i as u8 * 30,
                    g: 100,
                    b: 170,
                };
            }
            app.timeline_track_size = if rows_collapsed { 1.0 } else { 2.0 };
            app.set_settings(
                &ctx,
                settings::AppSettings {
                    theme: color_theme,
                    ..Default::default()
                },
            );
            app.select_track(outer, false);
            app.select_track(ids[1], true);
            for collapsed in [false, true] {
                app.session
                    .project
                    .tracks
                    .iter_mut()
                    .find(|t| t.id == inner)
                    .unwrap()
                    .group_collapsed = collapsed;
                frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280., 900.));
                app.dirty = false;
                let before = app.session.project.clone();
                let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280., 900.));
                let left = app.timeline_bounds.left() - TIMELINE_HEADER_SPAN;
                for index in app.session.project.visible_tracks() {
                    let track = &app.session.project.tracks[index];
                    let lane = app.lane_bounds[&track.id];
                    let x = left + app.session.project.track_depth(track.id).min(3) as f32 * 8.;
                    let header = Rect::from_min_max(
                        Pos2::new(x, lane.top()),
                        Pos2::new(x + 16., lane.bottom()),
                    );
                    let color = theme::mixer_track_header(&ctx, track.color);
                    let stripe = shapes.iter().position(|s| matches!(&s.shape, egui::Shape::Rect(r) if r.rect == header && r.fill == color)).unwrap();
                    let title = shapes.iter().position(|s| matches!(&s.shape, egui::Shape::Text(t) if t.galley.text() == track.name)).unwrap();
                    assert!(
                        stripe < title,
                        "the stripe must remain behind controls/text"
                    );
                    assert!(shapes[title].clip_rect.left() >= header.right());
                    if let egui::Shape::Text(text) = &shapes[title].shape {
                        assert!(text.pos.x >= header.right());
                    }
                    if track.kind == TrackKind::Group {
                        let bottom = app
                            .session
                            .project
                            .track_subtree(track.id)
                            .unwrap()
                            .filter_map(|i| app.lane_bounds.get(&app.session.project.tracks[i].id))
                            .map(Rect::bottom)
                            .fold(lane.bottom(), f32::max);
                        let gutter = Rect::from_min_max(
                            Pos2::new(x, lane.bottom()),
                            Pos2::new(x + 8., bottom),
                        );
                        let painted = shapes.iter().any(|s| matches!(&s.shape, egui::Shape::Rect(r) if r.rect == gutter && r.fill == color));
                        assert_eq!(painted, bottom > lane.bottom());
                    }
                }
                assert_eq!(app.session.project, before);
                assert!(!app.dirty);
            }
        }
    }
}

#[test]
fn mixer_group_gutters_connect_ancestor_colors_and_keep_header_height_and_output_alignment() {
    for color_theme in settings::ColorTheme::ALL {
        for height in [450.0, 1000.0] {
            let (mut app, ctx, inner, ids) = grouped_fixture();
            let outer = Id::new_v4();
            app.edit(Edit::GroupTracks {
                track_ids: vec![inner, ids[2]],
                group_id: outer,
                name: "Outer".into(),
            });
            app.view_mode = ViewMode::Mixer;
            app.settings.theme = color_theme;
            theme::apply(&ctx, app.settings.clone());
            for (index, track) in app.session.project.tracks.iter_mut().enumerate() {
                track.color = daw_core::DEFAULT_TRACK_COLORS[index];
            }
            for collapsed in [false, true] {
                app.session
                    .project
                    .tracks
                    .iter_mut()
                    .find(|t| t.id == inner)
                    .unwrap()
                    .group_collapsed = collapsed;
                let size = Vec2::new(1500.0, height);
                frame_shapes(&mut app, &ctx, vec![], size);
                app.dirty = false;
                let before = app.session.project.clone();
                let shapes = frame_shapes(&mut app, &ctx, vec![], size);
                let band = panels::HEADER_HEIGHT / 4.0;
                let expected_gutter = if collapsed { band } else { 2.0 * band };
                assert_eq!(app.mixer_gutter_height(), expected_gutter);
                let master =
                    DawUi::mixer_track_header(app.master_bounds, app.mixer_gutter_height());
                let master_title = shapes
                    .iter()
                    .find_map(|shape| match &shape.shape {
                        egui::Shape::Text(text)
                            if text.galley.text() == "Master" && master.contains(text.pos) =>
                        {
                            Some(text)
                        }
                        _ => None,
                    })
                    .unwrap();
                let header_y = master_title.pos.y + master_title.galley.size().y / 2.0;
                let fader_y = app.mixer_faders[&None].top();
                for index in app.session.project.visible_tracks() {
                    let track = &app.session.project.tracks[index];
                    let strip = app.mixer_bounds[&track.id];
                    let mut ancestors = Vec::new();
                    let mut parent = track.group_id;
                    while let Some(id) = parent {
                        let group = app
                            .session
                            .project
                            .tracks
                            .iter()
                            .find(|t| t.id == id)
                            .unwrap();
                        ancestors.push(group);
                        parent = group.group_id;
                    }
                    let header = DawUi::mixer_track_header(strip, app.mixer_gutter_height());
                    let tint = Rect::from_min_max(
                        strip.min + Vec2::new(0.0, ancestors.len().min(3) as f32 * band),
                        Pos2::new(header.right(), header.top()),
                    );
                    let header_color = theme::mixer_track_header(&ctx, track.color);
                    assert!(shapes.iter().any(|s| matches!(&s.shape, egui::Shape::Rect(r) if r.rect == header && r.fill == header_color)));
                    if tint.height() > 0.0 {
                        assert!(shapes.iter().any(|s| matches!(&s.shape, egui::Shape::Rect(r) if r.rect == tint && r.fill == header_color)));
                    }
                    for (level, ancestor) in ancestors.into_iter().rev().take(3).enumerate() {
                        let gutter = Rect::from_min_size(
                            strip.min + Vec2::new(0.0, level as f32 * band),
                            Vec2::new(strip.width(), band),
                        );
                        let color = theme::mixer_track_header(&ctx, ancestor.color);
                        assert!(shapes.iter().any(|s| matches!(&s.shape, egui::Shape::Rect(r) if r.rect == gutter && r.fill == color)));
                        if level > 0 {
                            let y = gutter.top() + 0.5;
                            assert_eq!(shapes.iter().filter(|s| matches!(&s.shape, egui::Shape::LineSegment { points, .. }
                                if *points == [Pos2::new(strip.left(), y), Pos2::new(strip.right(), y)])).count(), 1);
                        }
                        assert!(!shapes.iter().any(|s| matches!(&s.shape, egui::Shape::LineSegment { points, .. }
                            if points[0].x == strip.left() + 0.5 && points[0].y < gutter.bottom() && points[1].y > gutter.top())));
                    }
                    let title = shapes
                        .iter()
                        .find_map(|s| match &s.shape {
                            egui::Shape::Text(t)
                                if t.galley.text() == track.name && header.contains(t.pos) =>
                            {
                                Some(t)
                            }
                            _ => None,
                        })
                        .unwrap();
                    assert!(
                        (title.pos.y + title.galley.size().y / 2.0 - header.center().y).abs() < 1.0
                    );
                    let y = title.pos.y + title.galley.size().y / 2.0;
                    assert!((y - header_y).abs() < 1.0);
                    assert!(
                        title
                            .galley
                            .job
                            .sections
                            .iter()
                            .all(|section| section.format.color == crate::mixer::header_text(&ctx))
                    );
                    let fader = app.mixer_faders[&Some(track.id)];
                    assert_eq!(fader.top(), fader_y);
                }
                assert_eq!(app.session.project, before);
                assert!(!app.dirty);
            }
        }
    }
}

#[test]
fn group_actions_reuse_selection_effect_targets_history_and_collapse_in_both_views() {
    for mode in [ViewMode::Timeline, ViewMode::Mixer] {
        let (mut app, ctx, group, ids) = grouped_fixture();
        let grouped = app.session.project.clone();
        assert_eq!(app.effects_target(), Some(EffectChainTarget::Track(group)));
        app.view_mode = mode;
        app.edit(Edit::SetGroupCollapsed {
            track_id: group,
            collapsed: true,
        });
        frame(&mut app, &ctx, vec![]);
        if mode == ViewMode::Timeline {
            assert!(app.lane_bounds.contains_key(&group));
            assert!(!app.lane_bounds.contains_key(&ids[0]));
            let point = Pos2::new(
                app.timeline_bounds.left() - TIMELINE_HEADER_SPAN
                    + 7.0
                    + toolbars::CONTROL_HEIGHT * 0.5,
                app.lane_bounds[&group].top() + 18.0,
            );
            frame(
                &mut app,
                &ctx,
                vec![egui::Event::PointerMoved(point), button(point, true)],
            );
            frame(&mut app, &ctx, vec![button(point, false)]);
            assert!(!app.session.project.tracks[0].group_collapsed);
            assert!(app.track_drag.is_none());
        }
        app.edit(Edit::SetGroupCollapsed {
            track_id: group,
            collapsed: false,
        });
        frame(&mut app, &ctx, vec![]);
        app.select_track(group, false);
        app.perform_track_action(TrackAction::Ungroup, &ctx);
        assert_eq!(
            app.session
                .project
                .tracks
                .iter()
                .map(|t| t.id)
                .collect::<Vec<_>>(),
            ids
        );
        app.perform_history_action(HistoryAction::Undo, &ctx);
        assert_eq!(app.session.project, grouped);
    }
}
#[test]
fn group_drop_geometry_accepts_children_rejects_cycles_and_allows_root_exit() {
    let (app, _, group, ids) = grouped_fixture();
    let row = app.lane_bounds[&group];
    let inside = Pos2::new(row.left() - 100.0, row.center().y);
    let (parent, index, _) = app.track_drop_target(ids[2], inside).unwrap();
    assert_eq!(parent, Some(group));
    assert_eq!(index, 3);
    assert!(app.track_drop_target(group, inside).is_none());
    let after = Pos2::new(
        row.left() - TIMELINE_HEADER_SPAN + 10.0,
        app.lane_bounds[&ids[2]].bottom() + 1.0,
    );
    let (parent, index, _) = app.track_drop_target(ids[0], after).unwrap();
    assert_eq!(parent, None);
    assert_eq!(index, 3);
    assert!(
        app.file_target(inside, app.timeline_bounds, false)
            .is_none()
    );
}
#[test]
fn group_duplicate_and_delete_skip_selected_descendants() {
    let (mut app, ctx, group, ids) = grouped_fixture();
    app.select_track(ids[0], true);
    app.perform_track_action(TrackAction::Duplicate, &ctx);
    assert_eq!(app.session.project.tracks.len(), 7);
    assert_eq!(app.selected_tracks.len(), 1);
    let copy = app.selected_track.unwrap();
    assert_ne!(copy, group);
    app.select_track(group, false);
    app.select_track(ids[0], true);
    app.perform_track_action(TrackAction::Delete, &ctx);
    assert_eq!(app.session.project.tracks.len(), 4);
    assert!(app.session.project.tracks.iter().any(|t| t.id == copy));
    assert!(!app.session.project.tracks.iter().any(|t| t.id == ids[0]));
}
#[test]
fn group_effects_reuse_catalog_controls_and_atomic_transfers() {
    let (mut app, ctx, group, ids) = grouped_fixture();
    let source = EffectChainTarget::Track(ids[0]);
    let bus = EffectChainTarget::Track(group);
    let drive = EffectInstance::drive();
    let id = drive.id;
    app.edit(source.edit(vec![drive], false));
    let transfer = app
        .session
        .project
        .transfer_effects(source, bus, &[id], 0, false)
        .unwrap();
    app.edit(transfer.edit);
    frame(&mut app, &ctx, vec![]);
    assert_eq!(app.effects_bounds.chain[0].0, id);
    let transfer = app
        .session
        .project
        .transfer_effects(bus, source, &[id], 0, true)
        .unwrap();
    app.edit(transfer.edit);
    assert_ne!(
        app.session.project.effect_chain(source).unwrap().0[0].id,
        id
    );
    assert_eq!(app.session.project.effect_chain(bus).unwrap().0[0].id, id);
}

#[test]
pub(super) fn pointer_track_drops_commit_on_release_and_escape_keeps_the_original_tree() {
    for cancel in [false, true] {
        let (mut app, ctx, group, ids) = grouped_fixture();
        let original = app.session.project.clone();
        let start = Pos2::new(
            app.timeline_bounds.left() - TIMELINE_HEADER_SPAN + 18.0,
            app.lane_bounds[&ids[2]].top() + 18.0,
        );
        let end = Pos2::new(start.x, app.lane_bounds[&group].center().y);
        frame(
            &mut app,
            &ctx,
            vec![egui::Event::PointerMoved(start), button(start, true)],
        );
        frame(
            &mut app,
            &ctx,
            vec![egui::Event::PointerMoved(start + Vec2::new(0.0, -10.0))],
        );
        frame(&mut app, &ctx, vec![egui::Event::PointerMoved(end)]);
        assert_eq!(
            app.session.project, original,
            "preview must not mutate the project"
        );
        assert!(app.track_drag.is_some());
        if cancel {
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
        frame(&mut app, &ctx, vec![button(end, false)]);
        assert!(app.track_drag.is_none());
        if cancel {
            assert_eq!(app.session.project, original);
        } else {
            assert_eq!(
                app.session.project.tracks.last().unwrap().group_id,
                Some(group)
            );
        }
    }
}

#[test]
fn group_and_master_titles_align_with_their_view_and_group_disclosures_have_no_frame() {
    for mode in [ViewMode::Timeline, ViewMode::Mixer] {
        for color_theme in [settings::ColorTheme::Dark, settings::ColorTheme::Light] {
            let (mut app, ctx, group, _) = grouped_fixture();
            app.view_mode = mode;
            app.set_settings(
                &ctx,
                settings::AppSettings {
                    theme: color_theme,
                    ..Default::default()
                },
            );
            for collapsed in [false, true] {
                app.edit(Edit::SetGroupCollapsed {
                    track_id: group,
                    collapsed,
                });
                let original = app.session.project.clone();
                let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
                let (panel, inset) = if mode == ViewMode::Timeline {
                    let lane = app.lane_bounds[&group];
                    (
                        Rect::from_min_max(
                            Pos2::new(lane.left() - TIMELINE_HEADER_SPAN, lane.top()),
                            lane.left_bottom(),
                        ),
                        23.0,
                    )
                } else {
                    (app.mixer_bounds[&group], 4.0)
                };
                let text_bounds = |name: &str, top: f32, bottom: f32| {
                    shapes
                        .iter()
                        .find_map(|shape| {
                            if let egui::Shape::Text(text) = &shape.shape
                                && text.galley.text() == name
                                && text.pos.y >= top
                                && text.pos.y < bottom
                            {
                                Some(text.galley.rect.translate(text.pos.to_vec2()))
                            } else {
                                None
                            }
                        })
                        .unwrap()
                };
                let name = text_bounds("Group 1", panel.top(), panel.bottom());
                let aligned = |name: Rect, panel: Rect| {
                    if mode == ViewMode::Mixer {
                        ((name.left() - 20.0 + name.right()) / 2.0 - panel.center().x).abs() < 1.0
                    } else {
                        (name.left() - panel.left() - inset - 34.0).abs() < 1.0
                    }
                };
                assert!(aligned(name, panel), "{mode:?}: {name:?} {panel:?}");
                let master = text_bounds(
                    "Master",
                    app.master_bounds.top(),
                    app.master_bounds.bottom(),
                );
                if mode == ViewMode::Timeline {
                    assert!((master.left() - app.master_bounds.left() - 7.0 - 34.0).abs() < 1.0);
                } else {
                    assert!(aligned(master, app.master_bounds), "{mode:?}: {master:?}");
                }
                if mode == ViewMode::Timeline {
                    let gain_center = Pos2::new(
                        app.master_bounds.right() - 47.0,
                        app.master_bounds.center().y,
                    );
                    assert!(
                        shapes.iter().any(|shape| matches!(&shape.shape,
                            egui::Shape::Circle(circle) if circle.center.distance(gain_center) < 1.0
                        )),
                        "Master gain must sit before the meters on the single row"
                    );
                }
                let arrow = Pos2::new(
                    if mode == ViewMode::Mixer {
                        name.left() - 12.0
                    } else {
                        panel.left() + inset + 14.0
                    },
                    name.center().y,
                );
                assert!(
                    !shapes.iter().any(|shape| matches!(&shape.shape,
                        egui::Shape::Rect(rect) if rect.rect.contains(arrow)
                            && rect.rect.width() <= 30.0 && rect.rect.height() <= 26.0
                            && rect.stroke.width > 0.0
                    )),
                    "{mode:?}: disclosure must remain borderless"
                );
                assert_eq!(app.session.project, original);
                frame(
                    &mut app,
                    &ctx,
                    vec![egui::Event::PointerMoved(arrow), button(arrow, true)],
                );
                frame(&mut app, &ctx, vec![button(arrow, false)]);
                assert_eq!(app.session.project.tracks[0].group_collapsed, !collapsed);
                assert!(app.track_drag.is_none());
            }
        }
    }
}

#[test]
fn track_and_master_icons_share_group_header_geometry_in_both_views() {
    for mode in [ViewMode::Timeline, ViewMode::Mixer] {
        for color_theme in [settings::ColorTheme::Dark, settings::ColorTheme::Light] {
            for scale in [1.0, 1.5] {
                let (mut app, ctx, group, ids) = grouped_fixture();
                let midi = app.session.project.add_midi_track().unwrap();
                app.edit(Edit::MoveTrack {
                    track_id: midi,
                    group_id: Some(group),
                    index: 3,
                });
                app.view_mode = mode;
                app.set_settings(
                    &ctx,
                    settings::AppSettings {
                        theme: color_theme,
                        ..Default::default()
                    },
                );
                ctx.set_pixels_per_point(scale);
                frame_sized(&mut app, &ctx, vec![], Vec2::new(1600.0, 1400.0));
                let original = app.session.project.clone();
                let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1600.0, 1400.0));
                for (id, icon) in [
                    (Some(group), icons::Lucide::ChevronDown),
                    (Some(ids[0]), icons::Lucide::AudioLines),
                    (Some(midi), icons::Lucide::KeyboardMusic),
                    (None, icons::Lucide::BoomBox),
                ] {
                    let name_text = id
                        .and_then(|id| {
                            app.session
                                .project
                                .tracks
                                .iter()
                                .find(|track| track.id == id)
                        })
                        .map_or("Master", |track| track.name.as_str());
                    let (left, top, bottom, inset, y) = match (mode, id) {
                        (ViewMode::Timeline, Some(id)) => {
                            let lane = app.lane_bounds[&id];
                            (
                                lane.left() - TIMELINE_HEADER_SPAN
                                    + crate::panels::GroupPanel::indent(
                                        app.session.project.track_depth(id),
                                    ),
                                lane.top(),
                                lane.bottom(),
                                23.0,
                                lane.top() + 21.0,
                            )
                        }
                        (ViewMode::Timeline, None) => {
                            let panel = app.master_bounds;
                            (
                                panel.left(),
                                panel.top(),
                                panel.bottom(),
                                7.0,
                                panel.center().y,
                            )
                        }
                        (_, id) => {
                            let strip = id.map_or(app.master_bounds, |id| app.mixer_bounds[&id]);
                            let header =
                                DawUi::mixer_track_header(strip, app.mixer_gutter_height());
                            (
                                strip.left(),
                                header.top(),
                                strip.bottom(),
                                4.0,
                                header.center().y,
                            )
                        }
                    };
                    let name = shapes
                        .iter()
                        .find_map(|shape| match &shape.shape {
                            egui::Shape::Text(text)
                                if text.galley.text() == name_text
                                    && text.pos.y >= top
                                    && text.pos.y < bottom =>
                            {
                                assert!(
                                    text.galley.job.sections.iter().all(|section| {
                                        section.format.font_id.family
                                            == crate::fonts::semibold(12.0).family
                                    }),
                                    "track header {name_text} must use the shared semibold font"
                                );
                                Some(text.galley.rect.translate(text.pos.to_vec2()))
                            }
                            _ => None,
                        })
                        .unwrap_or_else(|| {
                            panic!("missing track name {name_text} in {mode:?} at {scale}×")
                        });
                    if mode == ViewMode::Timeline {
                        assert!((name.left() - left - inset - 34.0).abs() < 1.0);
                    }
                    let color = if mode == ViewMode::Mixer {
                        crate::mixer::header_text(&ctx)
                    } else {
                        theme::palette(&ctx).secondary
                    };
                    let uri = icon.size(16.0).color(color).uri();
                    let egui::load::TexturePoll::Ready { texture } = ctx
                        .try_load_texture(
                            &uri,
                            egui::TextureOptions::LINEAR,
                            egui::load::SizeHint::Size {
                                width: (16.0 * scale) as u32,
                                height: (16.0 * scale) as u32,
                                maintain_aspect_ratio: false,
                            },
                        )
                        .unwrap()
                    else {
                        panic!("track icon must be ready")
                    };
                    let expected_center = Pos2::new(
                        if mode == ViewMode::Mixer {
                            name.left() - 12.0
                        } else {
                            left + inset + 14.0
                        },
                        y,
                    );
                    let icon_rect =
                        shapes
                            .iter()
                            .find_map(|shape| match &shape.shape {
                                egui::Shape::Rect(rect)
                                    if rect.brush.as_ref().is_some_and(|brush| {
                                        brush.fill_texture_id == texture.id
                                    }) && rect.rect.center().distance(expected_center) < 1.0 =>
                                {
                                    Some(rect.rect)
                                }
                                _ => None,
                            })
                            .unwrap_or_else(|| {
                                panic!(
                                    "missing {} on {name_text} in {mode:?} at {scale}×",
                                    icon.name()
                                )
                            });
                    assert!((icon_rect.size() - Vec2::splat(16.0)).length() < 0.1);
                    if mode == ViewMode::Mixer {
                        assert!((name.left() - icon_rect.right() - 4.0).abs() < 1.0);
                        assert!((icon_rect.top() - top - 4.0).abs() < 1.0);
                        assert!(
                            ((icon_rect.left() + name.right()) / 2.0 - left - 60.0).abs() < 1.0,
                            "Mixer must center the icon and label together"
                        );
                    }
                    assert!(!shapes.iter().any(|shape| matches!(&shape.shape,
                        egui::Shape::Rect(rect) if rect.rect.contains(expected_center) && rect.rect.width() <= 30.0 && rect.rect.height() <= 26.0 && rect.stroke.width > 0.0
                    )));
                    if mode == ViewMode::Timeline {
                        let rails: Vec<_> = shapes
                            .iter()
                            .filter_map(|shape| match &shape.shape {
                                egui::Shape::Rect(rect)
                                    if rect.fill == theme::palette(&ctx).input
                                        && (rect.rect.width() - 8.0).abs() < 0.1
                                        && (rect.rect.height() - (bottom - top - 14.0)).abs()
                                            < 0.1
                                        && rect.rect.left() >= left
                                        && rect.rect.top() >= top
                                        && rect.rect.bottom() <= bottom =>
                                {
                                    Some(rect.rect)
                                }
                                _ => None,
                            })
                            .collect();
                        assert_eq!(rails.len(), 2, "{name_text}");
                        assert!(
                            (rails[1].right()
                                - (app.timeline_bounds.left() - TRACK_LANE_GAP - 7.0))
                                .abs()
                                < 1.0,
                            "{name_text} meter must align with the control column's right inset: {:?}",
                            rails[1]
                        );
                    }
                }
                assert_eq!(app.session.project, original);
            }
        }
    }
}

#[test]
fn track_type_icons_reuse_release_only_dragging_and_cancellation() {
    for midi in [false, true] {
        for cancel in [false, true] {
            let mut app = DawUi::default();
            let track = if midi {
                app.session.project.add_midi_track().unwrap()
            } else {
                app.session.project.add_track().unwrap()
            };
            let next = app.session.project.add_track().unwrap();
            let ctx = context();
            frame(&mut app, &ctx, vec![]);
            let original = app.session.project.clone();
            let start = Pos2::new(
                app.timeline_bounds.left() - TIMELINE_HEADER_SPAN + 21.0,
                app.lane_bounds[&track].top() + 18.0,
            );
            let end = Pos2::new(start.x, app.lane_bounds[&next].bottom() - 2.0);
            frame(
                &mut app,
                &ctx,
                vec![egui::Event::PointerMoved(start), button(start, true)],
            );
            frame(&mut app, &ctx, vec![egui::Event::PointerMoved(end)]);
            assert_eq!(app.track_drag, Some(track));
            assert_eq!(app.session.project, original);
            if cancel {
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
            frame(&mut app, &ctx, vec![button(end, false)]);
            assert!(app.track_drag.is_none());
            assert!(app.track_name_edit.is_none());
            if cancel {
                assert_eq!(app.session.project, original);
            } else {
                assert_eq!(
                    app.session
                        .project
                        .tracks
                        .iter()
                        .map(|track| track.id)
                        .collect::<Vec<_>>(),
                    [next, track]
                );
            }
        }
    }
}

#[test]
fn group_name_and_blank_header_drags_move_the_complete_subtree() {
    for start_x in [61.0, 130.0] {
        let (mut app, ctx, group, ids) = grouped_fixture();
        // Keep the entire destination row visible below the taller metadata lanes.
        app.effects_lane_open = false;
        frame(&mut app, &ctx, vec![]);
        let original = app.session.project.clone();
        let header_left = app.timeline_bounds.left() - TIMELINE_HEADER_SPAN;
        let start = Pos2::new(header_left + start_x, app.lane_bounds[&group].top() + 18.0);
        let end = Pos2::new(header_left + 18.0, app.lane_bounds[&ids[2]].bottom() - 2.0);
        assert!(app.timeline_bounds.y_range().contains(end.y));
        frame(
            &mut app,
            &ctx,
            vec![egui::Event::PointerMoved(start), button(start, true)],
        );
        frame(&mut app, &ctx, vec![egui::Event::PointerMoved(end)]);
        assert_eq!(app.track_drag, Some(group));
        assert_eq!(app.session.project, original);
        frame(&mut app, &ctx, vec![button(end, false)]);
        assert!(app.track_drag.is_none());
        assert!(app.track_name_edit.is_none());
        assert_eq!(
            app.session
                .project
                .tracks
                .iter()
                .map(|track| track.id)
                .collect::<Vec<_>>(),
            [ids[2], group, ids[0], ids[1]]
        );
        assert_eq!(app.session.project.tracks[2].group_id, Some(group));
        assert_eq!(app.session.project.tracks[3].group_id, Some(group));
    }
}

#[test]
fn group_shortcuts_share_menu_commands_and_respect_text_focus_and_repeats() {
    for mac in [false, true] {
        let (mut app, ids, _) = multi_clip_fixture();
        let ctx = context();
        app.select_track(ids[0], false);
        app.select_track(ids[1], true);
        frame(&mut app, &ctx, vec![]);
        let event = |shift, repeat| egui::Event::Key {
            key: egui::Key::G,
            physical_key: None,
            pressed: true,
            repeat,
            modifiers: egui::Modifiers {
                command: true,
                ctrl: !mac,
                mac_cmd: mac,
                shift,
                ..Default::default()
            },
        };
        frame(&mut app, &ctx, vec![event(false, false)]);
        assert_eq!(app.session.project.tracks.len(), 4);
        let group = app.selected_track.unwrap();
        frame(&mut app, &ctx, vec![event(false, true)]);
        assert_eq!(app.session.project.tracks.len(), 4);
        app.track_name_edit = Some(TrackNameEdit {
            track: group,
            text: "Bus".into(),
            focus: true,
        });
        frame(&mut app, &ctx, vec![]);
        let grouped = app.session.project.clone();
        frame(&mut app, &ctx, vec![event(true, false)]);
        assert_eq!(app.session.project, grouped);
        app.track_name_edit = None;
        ctx.memory_mut(|m| {
            if let Some(id) = m.focused() {
                m.surrender_focus(id);
            }
        });
        frame(
            &mut app,
            &ctx,
            vec![egui::Event::Key {
                key: egui::Key::G,
                physical_key: None,
                pressed: false,
                repeat: false,
                modifiers: Default::default(),
            }],
        );
        frame(&mut app, &ctx, vec![event(true, false)]);
        assert_eq!(
            app.session
                .project
                .tracks
                .iter()
                .map(|t| t.id)
                .collect::<Vec<_>>(),
            ids
        );
    }
}

#[test]
fn nested_track_panels_share_container_edges_and_keep_timeline_lanes_aligned() {
    for color_theme in [settings::ColorTheme::Dark, settings::ColorTheme::Light] {
        for scale in [1.0, 1.25, 2.0] {
            let (mut app, ctx, inner, ids) = grouped_fixture();
            let outer = Id::new_v4();
            app.edit(Edit::GroupTracks {
                track_ids: vec![inner, ids[2]],
                group_id: outer,
                name: "Outer".into(),
            });
            app.select_track(outer, false);
            app.select_track(inner, true);
            app.select_track(ids[1], true);
            ctx.set_pixels_per_point(scale);
            app.set_settings(
                &ctx,
                settings::AppSettings {
                    theme: color_theme,
                    ..Default::default()
                },
            );
            frame(&mut app, &ctx, vec![]);
            let original = app.session.project.clone();
            for collapsed in [false, true] {
                app.session
                    .project
                    .tracks
                    .iter_mut()
                    .find(|t| t.id == inner)
                    .unwrap()
                    .group_collapsed = collapsed;
                let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
                let left = app.timeline_bounds.left() - TIMELINE_HEADER_SPAN;
                let right = app.timeline_bounds.left();
                assert!(
                    app.lane_bounds
                        .values()
                        .all(|lane| (lane.left() - right).abs() < 0.01),
                    "lane alignment at scale {scale}"
                );
                let outer_rect = Rect::from_min_max(
                    Pos2::new(left, app.lane_bounds[&outer].top()),
                    Pos2::new(right, app.lane_bounds[&ids[2]].bottom()),
                );
                let inner_bottom = if collapsed {
                    app.lane_bounds[&inner].bottom()
                } else {
                    app.lane_bounds[&ids[1]].bottom()
                };
                let inner_rect = Rect::from_min_max(
                    Pos2::new(left + 8.0, app.lane_bounds[&inner].top()),
                    Pos2::new(right, inner_bottom),
                );
                let mut expected = vec![outer_rect, inner_rect];
                if !collapsed {
                    expected.push(Rect::from_min_max(
                        Pos2::new(left + 16.0, app.lane_bounds[&ids[1]].top()),
                        inner_rect.max,
                    ));
                }
                for rect in expected {
                    assert!(!shapes.iter().any(|s| matches!(&s.shape,egui::Shape::Rect(r) if r.rect == rect && r.stroke == theme::selection_outline(&ctx))),"group/child selection must not add an outline {rect:?}");
                }
                assert!(!shapes.iter().any(|s| matches!(&s.shape,
                    egui::Shape::LineSegment {points,stroke} if *stroke == Stroke::new(1.0,theme::palette(&ctx).border)
                        && points[0].x == left+0.5 && points[1].x == left+0.5
                        && points[0].y == outer_rect.top() && points[1].y == outer_rect.bottom()
                )),"root group reuses the workspace left border");
                let y = outer_rect.bottom() - 0.5;
                let bottom_edges = shapes.iter().filter(|s| matches!(&s.shape,egui::Shape::LineSegment {points,stroke} if points[0].y == y && points[1].y == y && points[0].x == left && points[1].x >= right && *stroke == Stroke::new(1.0,theme::palette(&ctx).border))).count();
                assert_eq!(bottom_edges, 1, "one shared bottom edge");
                assert_eq!(app.lane_bounds.contains_key(&ids[0]), !collapsed);
            }
            app.session
                .project
                .tracks
                .iter_mut()
                .find(|t| t.id == inner)
                .unwrap()
                .group_collapsed = false;
            assert_eq!(
                app.session.project, original,
                "layout never edits track data"
            );
        }
    }
}

#[test]
fn inset_child_drops_keep_the_parent_and_group_append_preview_uses_the_container_bottom() {
    let (app, _, group, ids) = grouped_fixture();
    let child = app.lane_bounds[&ids[1]];
    let header_left = child.left() - TIMELINE_HEADER_SPAN;
    let header_x = header_left + 8.0 + 23.0 + toolbars::CONTROL_HEIGHT * 0.5;
    let (parent, index, y) = app
        .track_drop_target(ids[0], Pos2::new(header_x, child.bottom() - 2.0))
        .unwrap();
    assert_eq!((parent, index), (Some(group), 2));
    assert_eq!(y, child.bottom());
    let (parent, _, _) = app
        .track_drop_target(ids[0], Pos2::new(header_left + 10.0, child.bottom() - 2.0))
        .unwrap();
    assert_eq!(parent, None);
    let group_lane = app.lane_bounds[&group];
    let (_, _, y) = app
        .track_drop_target(ids[2], Pos2::new(header_x, group_lane.center().y))
        .unwrap();
    assert_eq!(y, child.bottom());
}

#[test]
fn scrolled_groups_retain_offscreen_headers_and_virtual_child_bounds_without_outlines() {
    let mut app = DawUi::default();
    let ids: Vec<_> = (0..24)
        .map(|_| app.session.project.add_track().unwrap())
        .collect();
    let group = Id::new_v4();
    app.session
        .project
        .edit(Edit::GroupTracks {
            track_ids: ids.clone(),
            group_id: group,
            name: "Group".into(),
        })
        .unwrap();
    app.select_track(group, false);
    let ctx = context();
    app.effects_lane_open = false;
    frame(&mut app, &ctx, vec![]);
    let point = app.lane_bounds[&ids[0]].min + Vec2::splat(20.0);
    frame(
        &mut app,
        &ctx,
        vec![
            egui::Event::PointerMoved(point),
            egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: Vec2::new(0.0, -600.0),
                modifiers: Default::default(),
                phase: egui::TouchPhase::Move,
            },
        ],
    );
    let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
    let left = app.timeline_bounds.left() - TIMELINE_HEADER_SPAN;
    let rect = Rect::from_min_max(
        Pos2::new(left, app.lane_bounds[&group].top()),
        Pos2::new(
            app.timeline_bounds.left(),
            app.lane_bounds[ids.last().unwrap()].bottom(),
        ),
    );
    assert!(!shapes.iter().any(|s| matches!(&s.shape,egui::Shape::Rect(r) if r.rect == rect && r.stroke == theme::selection_outline(&ctx))));
    assert!(rect.top() < app.timeline_bounds.top());
    assert!(rect.bottom() > app.timeline_bounds.bottom());
    assert!(
        app.lane_bounds
            .values()
            .all(|lane| lane.left() == app.timeline_bounds.left())
    );
}

// Exercise the actual drag/release path, including modifier precedence over Copy.
fn clip_drag_frame(
    app: &mut DawUi,
    ctx: &egui::Context,
    pointer: Pos2,
    pressed: Option<bool>,
    duplicate: bool,
) -> egui::CursorIcon {
    let modifiers = egui::Modifiers {
        alt: duplicate && cfg!(target_os = "macos"),
        ctrl: duplicate && !cfg!(target_os = "macos"),
        ..Default::default()
    };
    let mut events = vec![
        egui::Event::ModifiersChanged(modifiers),
        egui::Event::PointerMoved(pointer),
    ];
    if let Some(pressed) = pressed {
        events.push(egui::Event::PointerButton {
            pos: pointer,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers,
        });
    }
    let mut output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 800.0))),
            events,
            ..Default::default()
        },
        |ui| app.show(ui),
    );
    output.textures_delta.clear();
    output.platform_output.cursor_icon
}

#[test]
fn clip_drops_on_group_buses_show_invalid_cursor_and_reject_without_an_edit() {
    for (midi, controls) in [(false, false), (false, true), (true, false), (true, true)] {
        for collapsed in [false, true] {
            for duplicate in [false, true] {
                let (mut app, _) = fixture();
                let child = if midi {
                    app.session.project.add_midi_track().unwrap()
                } else {
                    app.session.project.add_track().unwrap()
                };
                let source = if midi {
                    app.session.project.add_midi_track().unwrap()
                } else {
                    app.session.project.add_track().unwrap()
                };
                let clip = if midi {
                    let id = app.session.project.add_midi_pattern(source, 0).unwrap();
                    app.session.project.tracks[2]
                        .clips
                        .iter()
                        .find(|clip| clip.id == id)
                        .unwrap()
                        .clone()
                } else {
                    let clip = Clip {
                        id: Id::new_v4(),
                        ..app.session.project.tracks[0].clips[0].clone()
                    };
                    app.session.project.tracks[2].clips.push(clip.clone());
                    clip
                };
                let group = Id::new_v4();
                app.session
                    .project
                    .edit(Edit::GroupTracks {
                        track_ids: vec![child],
                        group_id: group,
                        name: "Group".into(),
                    })
                    .unwrap();
                app.session
                    .project
                    .edit(Edit::SetGroupCollapsed {
                        track_id: group,
                        collapsed,
                    })
                    .unwrap();
                let ctx = context();
                frame(&mut app, &ctx, vec![]);
                let block = app.clip_block(app.lane_bounds[&source], &clip, clip.start_frame);
                let start = block.min + Vec2::new(20.0, 12.0);
                let end = Pos2::new(
                    if controls {
                        app.timeline_bounds.left() - 100.0
                    } else {
                        start.x + 40.0
                    },
                    app.lane_bounds[&group].top() + 12.0,
                );
                let before = app.session.project.clone();
                clip_drag_frame(&mut app, &ctx, start, Some(true), duplicate);
                let cursor = clip_drag_frame(&mut app, &ctx, end, None, duplicate);
                assert_eq!(cursor, egui::CursorIcon::NotAllowed);
                let previews = app.clip_drag_previews(app.drag.as_ref().unwrap(), end, false);
                assert_eq!(previews.len(), 1);
                assert_eq!(previews[0].track, group);
                assert!(!previews[0].valid);
                assert_eq!(app.session.project, before);
                clip_drag_frame(&mut app, &ctx, end, Some(false), duplicate);
                assert_eq!(app.session.project, before);
                assert_eq!(app.selected_clips, HashSet::from([clip.id]));
                assert_eq!(app.selected_track, Some(source));
                assert!(app.drag.is_none());
                assert!(app.job.is_none());
                assert!(app.error.is_none());
                assert!(!app.dirty);
                assert!(!app.history.as_ref().unwrap().can_undo());
            }
        }
    }
}

#[test]
fn clip_group_drop_rejects_all_members_when_only_a_secondary_clip_targets_a_bus() {
    for duplicate in [false, true] {
        let (mut app, ctx, group, tracks) = grouped_fixture();
        let first = app.session.project.tracks[1].clips[0].clone();
        let primary = app.session.project.tracks[2].clips[0].clone();
        select_group(&mut app, &ctx, [first.id, primary.id]);
        let before = app.session.project.clone();
        app.history = Some(daw_project::SessionHistory::new(&app.session, true).unwrap());
        app.dirty = false;
        let block = app.clip_block(app.lane_bounds[&tracks[1]], &primary, primary.start_frame);
        let start = block.min + Vec2::new(20.0, 12.0);
        let end = Pos2::new(start.x + 40.0, app.lane_bounds[&group].top() + 12.0);
        clip_drag_frame(&mut app, &ctx, start, Some(true), duplicate);
        let cursor = clip_drag_frame(&mut app, &ctx, end, None, duplicate);
        let drag = app.drag.as_ref().unwrap();
        let raw = app.move_group_preview(drag, end, false).unwrap();
        assert!(
            raw.iter()
                .any(|p| p.clip.id == primary.id && p.track == tracks[0] && p.valid)
        );
        assert!(
            raw.iter()
                .any(|p| p.clip.id == first.id && p.track == group && !p.valid)
        );
        assert!(
            app.clip_drag_previews(drag, end, false)
                .iter()
                .all(|p| !p.valid)
        );
        assert_eq!(cursor, egui::CursorIcon::NotAllowed);
        clip_drag_frame(&mut app, &ctx, end, Some(false), duplicate);
        assert_eq!(app.session.project, before);
        assert_eq!(app.selected_clips, HashSet::from([first.id, primary.id]));
        assert!(app.error.is_none());
        assert!(app.job.is_none());
        assert!(!app.dirty);
        assert!(!app.history.as_ref().unwrap().can_undo());
    }
}

#[test]
fn clip_drag_can_return_from_an_invalid_bus_to_a_valid_child_track() {
    for duplicate in [false, true] {
        let (mut app, ctx, group, tracks) = grouped_fixture();
        let clip = app.session.project.tracks[1].clips[0].clone();
        let block = app.clip_block(app.lane_bounds[&tracks[0]], &clip, clip.start_frame);
        let start = block.min + Vec2::new(20.0, 12.0);
        let invalid = Pos2::new(start.x + 200.0, app.lane_bounds[&group].top() + 12.0);
        clip_drag_frame(&mut app, &ctx, start, Some(true), duplicate);
        let cursor = clip_drag_frame(&mut app, &ctx, invalid, None, duplicate);
        assert_eq!(cursor, egui::CursorIcon::NotAllowed);
        let valid = Pos2::new(invalid.x, app.lane_bounds[&tracks[1]].top() + 12.0);
        let cursor = clip_drag_frame(&mut app, &ctx, valid, None, duplicate);
        assert_eq!(
            cursor,
            if duplicate {
                egui::CursorIcon::Copy
            } else {
                egui::CursorIcon::Grabbing
            }
        );
        let previews = app
            .move_group_preview(app.drag.as_ref().unwrap(), valid, false)
            .unwrap();
        let placed = previews[0].clip.clone();
        clip_drag_frame(&mut app, &ctx, valid, Some(false), duplicate);
        assert!(app.error.is_none());
        assert!(app.job.is_none());
        let target = &app.session.project.tracks[2];
        assert!(
            target
                .clips
                .iter()
                .any(|c| c.start_frame == placed.start_frame && c.name == clip.name)
        );
        assert_eq!(
            app.session.project.tracks[1]
                .clips
                .iter()
                .any(|c| c.id == clip.id),
            duplicate
        );
        app.session.project.validate().unwrap();
    }
}

fn assert_audio_file_drop_rejected(
    app: &mut DawUi,
    ctx: &egui::Context,
    target: Id,
    path: &std::path::Path,
    controls: bool,
    direct: bool,
) {
    frame(app, ctx, vec![]);
    app.history = Some(daw_project::SessionHistory::new(&app.session, true).unwrap());
    app.dirty = false;
    let before = app.session.project.clone();
    let selected_tracks = app.selected_tracks.clone();
    let selected_clips = app.selected_clips.clone();
    let selected = (app.selected_track, app.selected_clip, app.master_selected);
    let lane = app.lane_bounds[&target];
    let pointer = Pos2::new(
        lane.left() + if controls { -100.0 } else { 100.0 },
        lane.center().y,
    );
    if !direct {
        // A rejected hover must also clear a previously valid import target.
        let audio = app
            .session
            .project
            .tracks
            .iter()
            .find(|track| track.kind == TrackKind::Audio && app.lane_bounds.contains_key(&track.id))
            .unwrap()
            .id;
        let valid = app.lane_bounds[&audio].min + Vec2::new(210.0, 12.0);
        file_frame(app, ctx, path, valid, false);
        assert_eq!(app.file_drop_target.as_ref().unwrap().track, Some(audio));
        let output = file_frame_output(app, ctx, path, pointer, false, false);
        assert_eq!(
            output.platform_output.cursor_icon,
            egui::CursorIcon::NotAllowed
        );
        ready_file_hover(app, ctx, path, pointer);
        let output = file_frame_output(app, ctx, path, pointer, false, false);
        assert_eq!(
            output.platform_output.cursor_icon,
            egui::CursorIcon::NotAllowed
        );
        assert!(app.file_drop_target.is_none());
    }
    let output = file_frame_output(app, ctx, path, pointer, true, false);
    assert_eq!(
        output.platform_output.cursor_icon,
        egui::CursorIcon::NotAllowed
    );
    assert!(app.file_drop_target.is_none());
    assert!(app.job.is_none());
    assert!(app.error.is_none());
    assert_eq!(app.session.project, before);
    assert_eq!(app.selected_tracks, selected_tracks);
    assert_eq!(app.selected_clips, selected_clips);
    assert_eq!(
        (app.selected_track, app.selected_clip, app.master_selected),
        selected
    );
    assert!(!app.dirty);
    assert!(!app.history.as_ref().unwrap().can_undo());
    frame(app, ctx, vec![]);
    assert!(app.file_hover.is_none());
    assert!(app.error.is_none());
}

#[test]
fn audio_file_drops_on_group_buses_show_invalid_cursor_and_never_import() {
    let source = TestWav::new();
    for collapsed in [false, true] {
        for controls in [false, true] {
            for direct in [false, true] {
                let (mut app, ctx, group, _) = grouped_fixture();
                app.session
                    .project
                    .edit(Edit::SetGroupCollapsed {
                        track_id: group,
                        collapsed,
                    })
                    .unwrap();
                assert_audio_file_drop_rejected(&mut app, &ctx, group, &source.0, controls, direct);
            }
        }
    }
}

#[test]
fn audio_file_drops_on_midi_tracks_show_invalid_cursor_and_never_import() {
    let source = TestWav::new();
    for nested in [false, true] {
        for controls in [false, true] {
            for direct in [false, true] {
                let (mut app, _) = fixture();
                let midi = app.session.project.add_midi_track().unwrap();
                let clip = app.session.project.add_midi_pattern(midi, 0).unwrap();
                if nested {
                    app.session
                        .project
                        .edit(Edit::GroupTracks {
                            track_ids: vec![midi],
                            group_id: Id::new_v4(),
                            name: "Group".into(),
                        })
                        .unwrap();
                }
                app.select_clip(clip, midi, false);
                let ctx = context();
                assert_audio_file_drop_rejected(&mut app, &ctx, midi, &source.0, controls, direct);
            }
        }
    }
}

fn assert_audio_file_drag_recovers(
    app: &mut DawUi,
    ctx: &egui::Context,
    invalid_track: Id,
    audio_track: Id,
    path: &std::path::Path,
) {
    let lane = app.lane_bounds[&invalid_track];
    let invalid = lane.min + Vec2::new(100.0, 12.0);
    let before = app.session.project.clone();
    ready_file_hover(app, ctx, path, invalid);
    let audio = app
        .file_hover
        .as_ref()
        .unwrap()
        .audio
        .as_ref()
        .unwrap()
        .as_ref()
        .unwrap()
        .samples
        .clone();
    let output = file_frame_output(app, ctx, path, invalid, false, false);
    assert_eq!(
        output.platform_output.cursor_icon,
        egui::CursorIcon::NotAllowed
    );
    assert!(app.file_drop_target.is_none());
    let valid = app.lane_bounds[&audio_track].min + Vec2::new(210.0, 12.0);
    let output = file_frame_output(app, ctx, path, valid, false, false);
    assert_ne!(
        output.platform_output.cursor_icon,
        egui::CursorIcon::NotAllowed
    );
    assert_eq!(
        app.file_drop_target.as_ref().unwrap().track,
        Some(audio_track)
    );
    assert_eq!(app.session.project, before);
    file_frame(app, ctx, path, valid, true);
    finish_import(app, ctx);
    assert!(app.error.is_none());
    let clip = &app
        .session
        .project
        .tracks
        .iter()
        .find(|track| track.id == audio_track)
        .unwrap()
        .clips[0];
    assert!(std::sync::Arc::ptr_eq(
        &audio,
        &app.session.audio[&clip.asset_id].samples
    ));
    app.session.project.validate().unwrap();
}

#[test]
fn audio_file_drag_returns_from_a_group_bus_to_an_audio_track_with_prepared_audio() {
    let source = TestWav::new();
    let (mut app, ctx, group, tracks) = grouped_fixture();
    assert_audio_file_drag_recovers(&mut app, &ctx, group, tracks[2], &source.0);
    assert!(app.session.project.tracks[0].clips.is_empty());
}

#[test]
fn audio_file_drag_returns_from_a_midi_track_to_an_audio_track_with_prepared_audio() {
    let source = TestWav::new();
    let (mut app, _) = fixture();
    let midi = app.session.project.add_midi_track().unwrap();
    let audio = app.session.project.add_track().unwrap();
    let ctx = context();
    frame(&mut app, &ctx, vec![]);
    assert_audio_file_drag_recovers(&mut app, &ctx, midi, audio, &source.0);
    assert!(app.session.project.tracks[1].clips.is_empty());
}

#[test]
fn clip_moves_and_copies_between_audio_and_midi_tracks_reject_without_a_dialog() {
    for (source_midi, controls) in [(false, false), (false, true), (true, false), (true, true)] {
        for nested in [false, true] {
            for duplicate in [false, true] {
                let (mut app, audio) = fixture();
                let midi = app.session.project.add_midi_track().unwrap();
                let midi_clip = app.session.project.add_midi_pattern(midi, 0).unwrap();
                let (source, target, clip) = if source_midi {
                    (
                        midi,
                        audio,
                        app.session.project.tracks[1]
                            .clips
                            .iter()
                            .find(|clip| clip.id == midi_clip)
                            .unwrap()
                            .clone(),
                    )
                } else {
                    (audio, midi, app.session.project.tracks[0].clips[0].clone())
                };
                if nested {
                    app.session
                        .project
                        .edit(Edit::GroupTracks {
                            track_ids: vec![audio, midi],
                            group_id: Id::new_v4(),
                            name: "Group".into(),
                        })
                        .unwrap();
                }
                let ctx = context();
                frame(&mut app, &ctx, vec![]);
                let before = app.session.project.clone();
                let block = app.clip_block(app.lane_bounds[&source], &clip, clip.start_frame);
                let start = block.min + Vec2::new(20.0, 12.0);
                let end = Pos2::new(
                    if controls {
                        app.timeline_bounds.left() - 100.0
                    } else {
                        start.x + 40.0
                    },
                    app.lane_bounds[&target].top() + 12.0,
                );
                clip_drag_frame(&mut app, &ctx, start, Some(true), duplicate);
                let cursor = clip_drag_frame(&mut app, &ctx, end, None, duplicate);
                assert_eq!(cursor, egui::CursorIcon::NotAllowed);
                assert!(
                    app.clip_drag_previews(app.drag.as_ref().unwrap(), end, false)
                        .iter()
                        .all(|preview| !preview.valid)
                );
                clip_drag_frame(&mut app, &ctx, end, Some(false), duplicate);
                assert!(
                    app.error.is_none(),
                    "unexpected drop dialog: {:?}",
                    app.error
                );
                assert_eq!(app.session.project, before);
                assert_eq!(app.selected_clips, HashSet::from([clip.id]));
                assert_eq!(app.selected_track, Some(source));
                assert!(app.drag.is_none());
                assert!(app.job.is_none());
                assert!(!app.dirty);
                assert!(!app.history.as_ref().unwrap().can_undo());
            }
        }
    }
}

#[test]
fn clip_group_drop_rejects_all_members_when_only_a_secondary_clip_targets_midi() {
    for duplicate in [false, true] {
        let (mut app, source) = fixture();
        let target = app.session.project.add_track().unwrap();
        let midi = app.session.project.add_midi_track().unwrap();
        let primary = app.session.project.tracks[0].clips[0].clone();
        let secondary = Clip {
            id: Id::new_v4(),
            start_frame: frames(2.0),
            length_frames: frames(0.5),
            ..primary.clone()
        };
        app.session.project.tracks[1].clips.push(secondary.clone());
        let ctx = context();
        select_group(&mut app, &ctx, [secondary.id, primary.id]);
        let before = app.session.project.clone();
        let block = app.clip_block(app.lane_bounds[&source], &primary, primary.start_frame);
        let start = block.min + Vec2::new(20.0, 12.0);
        let end = Pos2::new(start.x + 40.0, app.lane_bounds[&target].top() + 12.0);
        clip_drag_frame(&mut app, &ctx, start, Some(true), duplicate);
        let cursor = clip_drag_frame(&mut app, &ctx, end, None, duplicate);
        let raw = app
            .move_group_preview(app.drag.as_ref().unwrap(), end, false)
            .unwrap();
        assert!(raw.iter().any(|preview| preview.clip.id == primary.id
            && preview.track == target
            && preview.valid));
        assert!(
            raw.iter()
                .any(|preview| preview.clip.id == secondary.id && preview.track == midi)
        );
        assert_eq!(cursor, egui::CursorIcon::NotAllowed);
        clip_drag_frame(&mut app, &ctx, end, Some(false), duplicate);
        assert!(
            app.error.is_none(),
            "unexpected group drop dialog: {:?}",
            app.error
        );
        assert_eq!(app.session.project, before);
        assert_eq!(
            app.selected_clips,
            HashSet::from([primary.id, secondary.id])
        );
        assert!(app.job.is_none());
        assert!(!app.dirty);
        assert!(!app.history.as_ref().unwrap().can_undo());
    }
}

#[test]
fn clip_drag_can_return_from_an_incompatible_midi_track_to_an_audio_track() {
    for (duplicate, controls) in [(false, false), (false, true), (true, false), (true, true)] {
        let (mut app, source) = fixture();
        let midi = app.session.project.add_midi_track().unwrap();
        let target = app.session.project.add_track().unwrap();
        let clip = app.session.project.tracks[0].clips[0].clone();
        let ctx = context();
        frame(&mut app, &ctx, vec![]);
        let before = app.session.project.clone();
        let block = app.clip_block(app.lane_bounds[&source], &clip, clip.start_frame);
        let start = block.min + Vec2::new(20.0, 12.0);
        let invalid = Pos2::new(
            if controls {
                app.timeline_bounds.left() - 100.0
            } else {
                start.x + 40.0
            },
            app.lane_bounds[&midi].top() + 12.0,
        );
        clip_drag_frame(&mut app, &ctx, start, Some(true), duplicate);
        let cursor = clip_drag_frame(&mut app, &ctx, invalid, None, duplicate);
        assert_eq!(cursor, egui::CursorIcon::NotAllowed);
        assert_eq!(app.session.project, before);
        let valid = Pos2::new(start.x + 40.0, app.lane_bounds[&target].top() + 12.0);
        let cursor = clip_drag_frame(&mut app, &ctx, valid, None, duplicate);
        assert_eq!(
            cursor,
            if duplicate {
                egui::CursorIcon::Copy
            } else {
                egui::CursorIcon::Grabbing
            }
        );
        clip_drag_frame(&mut app, &ctx, valid, Some(false), duplicate);
        assert!(app.error.is_none());
        assert!(app.job.is_none());
        assert_eq!(app.session.project.tracks[2].clips.len(), 1);
        assert!(app.session.project.tracks[1].clips.is_empty());
        assert_eq!(
            app.session.project.tracks[0]
                .clips
                .iter()
                .any(|c| c.id == clip.id),
            duplicate
        );
        if duplicate {
            assert_ne!(app.session.project.tracks[2].clips[0].id, clip.id);
        } else {
            assert_eq!(app.session.project.tracks[2].clips[0].id, clip.id);
        }
        app.session.project.validate().unwrap();
    }
}

#[test]
fn unexpected_missing_clip_metadata_still_reports_a_transaction_error() {
    let (mut app, source) = fixture();
    let target = app.session.project.add_track().unwrap();
    let clip = app.session.project.tracks[0].clips[0].clone();
    let ctx = context();
    frame(&mut app, &ctx, vec![]);
    let before = app.session.project.clone();
    let block = app.clip_block(app.lane_bounds[&source], &clip, clip.start_frame);
    let start = block.min + Vec2::new(20.0, 12.0);
    let end = Pos2::new(start.x + 40.0, app.lane_bounds[&target].top() + 12.0);
    clip_drag_frame(&mut app, &ctx, start, Some(true), false);
    clip_drag_frame(&mut app, &ctx, end, None, false);
    app.drag.as_mut().unwrap().clips[0].clip.asset_id = Id::new_v4();
    clip_drag_frame(&mut app, &ctx, end, Some(false), false);
    assert_eq!(
        app.error.as_deref(),
        Some("Clip references a missing asset record")
    );
    assert_eq!(app.session.project, before);
    assert!(app.job.is_none());
    assert!(!app.dirty);
    assert!(!app.history.as_ref().unwrap().can_undo());
}

#[test]
fn compatible_track_headers_accept_clip_moves_and_copies() {
    for midi in [false, true] {
        for duplicate in [false, true] {
            let (mut app, audio) = fixture();
            let (source, target, clip) = if midi {
                let source = app.session.project.add_midi_track().unwrap();
                let id = app.session.project.add_midi_pattern(source, 0).unwrap();
                let clip = app.session.project.tracks[1]
                    .clips
                    .iter()
                    .find(|clip| clip.id == id)
                    .unwrap()
                    .clone();
                let target = app.session.project.add_midi_track().unwrap();
                (source, target, clip)
            } else {
                let target = app.session.project.add_track().unwrap();
                (
                    audio,
                    target,
                    app.session.project.tracks[0].clips[0].clone(),
                )
            };
            let ctx = context();
            frame(&mut app, &ctx, vec![]);
            let before = app.session.project.clone();
            let block = app.clip_block(app.lane_bounds[&source], &clip, clip.start_frame);
            let start = block.min + Vec2::new(20.0, 12.0);
            let end = Pos2::new(
                app.timeline_bounds.left() - 100.0,
                app.lane_bounds[&target].top() + 12.0,
            );
            clip_drag_frame(&mut app, &ctx, start, Some(true), duplicate);
            let cursor = clip_drag_frame(&mut app, &ctx, end, None, duplicate);
            assert_eq!(
                cursor,
                if duplicate {
                    egui::CursorIcon::Copy
                } else {
                    egui::CursorIcon::Grabbing
                }
            );
            assert_eq!(app.session.project, before);
            clip_drag_frame(&mut app, &ctx, end, Some(false), duplicate);
            finish_import(&mut app, &ctx);
            assert!(app.error.is_none());
            let placed = &app
                .session
                .project
                .tracks
                .iter()
                .find(|track| track.id == target)
                .unwrap()
                .clips;
            assert_eq!(placed.len(), 1);
            assert_eq!(placed[0].asset_id, clip.asset_id);
            assert_eq!(placed[0].start_frame, 0);
            assert_eq!(placed[0].id == clip.id, !duplicate);
            assert_eq!(
                app.session
                    .project
                    .tracks
                    .iter()
                    .find(|track| track.id == source)
                    .unwrap()
                    .clips
                    .iter()
                    .any(|c| c.id == clip.id),
                duplicate
            );
            app.session.project.validate().unwrap();
        }
    }
}
