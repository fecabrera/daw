use super::*;
use daw_core::{ArrangementMarker, TempoEvent};

const LANE_HEIGHTS: [f32; 3] = [
    range_selection::LANE_HEIGHT,
    2.0 * range_selection::LANE_HEIGHT,
    range_selection::LANE_HEIGHT,
];

fn lane_center(index: usize) -> f32 {
    LANE_HEIGHTS[..index].iter().sum::<f32>() + LANE_HEIGHTS[index] / 2.0
}

fn expanded_fixture() -> (DawUi, Id) {
    let (mut app, track) = fixture();
    app.arrangement.collapsed = false;
    (app, track)
}

#[test]
fn track_toolbar_collapses_arrangement_without_leaving_a_row() {
    let (mut app, track) = fixture();
    let ctx = context();
    frame(&mut app, &ctx, vec![]);
    let ruler = app.arrangement.ruler_bounds;
    assert_eq!(app.lane_bounds[&track].top(), ruler.bottom());
    let open_top = ruler.bottom() + 4.0 * range_selection::LANE_HEIGHT;
    let project = app.session.project.clone();
    let toggle = Pos2::new(
        ruler.left() - TRACK_LANE_GAP - f32::from(theme::TOOLBAR_PADDING) - 14.0,
        ruler.center().y,
    );
    for expected_top in [open_top, ruler.bottom()] {
        frame(
            &mut app,
            &ctx,
            vec![egui::Event::PointerMoved(toggle), button(toggle, true)],
        );
        frame(&mut app, &ctx, vec![button(toggle, false)]);
        assert_eq!(app.lane_bounds[&track].top(), expected_top);
        assert_eq!(app.arrangement.ruler_bounds, ruler);
        assert_eq!(app.session.project, project);
        assert!(!app.dirty);
    }
}

#[test]
fn lane_headers_use_semibold_labels_and_offer_only_visibility_actions() {
    let size = Vec2::new(1280.0, 800.0);
    let names = ["Markers", "Tempo", "Signature"];
    for lane in 0..names.len() {
        let (mut app, track) = expanded_fixture();
        let ctx = context();
        ctx.all_styles_mut(|style| style.animation_time = 0.0);
        let shapes = frame_shapes(&mut app, &ctx, vec![], size);
        for name in names {
            assert!(shapes.iter().any(|shape| matches!(&shape.shape,
                egui::Shape::Text(text) if text.galley.text() == name
                    && text.galley.job.sections[0].format.font_id == fonts::semibold(12.0))));
        }
        let ruler = app.arrangement.ruler_bounds;
        let point = Pos2::new(
            ruler.left() - TIMELINE_HEADER_SPAN + 25.0,
            ruler.bottom() + lane_center(lane),
        );
        let track_top = app.lane_bounds[&track].top();
        frame(
            &mut app,
            &ctx,
            vec![egui::Event::PointerMoved(point), button(point, true)],
        );
        frame(&mut app, &ctx, vec![button(point, false)]);
        assert!(!app.arrangement.collapsed);
        assert_eq!(app.lane_bounds[&track].top(), track_top);

        let secondary = |pressed| egui::Event::PointerButton {
            pos: point,
            button: egui::PointerButton::Secondary,
            pressed,
            modifiers: Default::default(),
        };
        frame(&mut app, &ctx, vec![secondary(true)]);
        frame(&mut app, &ctx, vec![secondary(false)]);
        let shapes = frame_shapes(&mut app, &ctx, vec![], size);
        assert!(egui::Popup::is_any_open(&ctx));
        let labels: Vec<_> = shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                egui::Shape::Text(text) => Some(text.galley.text()),
                _ => None,
            })
            .collect();
        for name in names {
            assert_eq!(labels.iter().filter(|&&label| label == name).count(), 2);
        }
        for removed in [
            "Collapse lanes",
            "Previous marker",
            "Next marker",
            "Add section at playhead",
            "Add tempo point at playhead",
            "Add time signature at playhead",
        ] {
            assert!(!labels.contains(&removed));
        }
        let label = shapes
            .iter()
            .rev()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Text(text) if text.galley.text() == names[lane] => {
                    Some(Rect::from_min_size(text.pos, text.galley.size()))
                }
                _ => None,
            })
            .expect("visibility menu label");
        let padding = f32::from(menus::ITEM_PADDING);
        let margin = f32::from(menus::OUTER_MARGIN);
        let icon_width = ctx.global_style().spacing.icon_width;
        let row_left = label.left() - 2.0 * padding - margin - icon_width;
        let edge = Pos2::new(row_left + menus::MIN_WIDTH - 2.0, label.center().y);
        let hovered = frame_shapes(&mut app, &ctx, vec![egui::Event::PointerMoved(edge)], size);
        let row = hovered
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Rect(row)
                    if row.fill == daw_unit_ui::theme::TOOLBAR_HOVER_FILL
                        && row.rect.contains(edge)
                        && row.rect.width() >= menus::MIN_WIDTH =>
                {
                    Some(row.rect)
                }
                _ => None,
            })
            .expect("full-width hover highlight");
        let checkbox = hovered
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Rect(mark)
                    if (mark.rect.width() - icon_width).abs() < 0.1
                        && (mark.rect.center().y - label.center().y).abs() < 1.0
                        && row.contains(mark.rect.center())
                        && mark.rect.right() < label.left() =>
                {
                    Some(mark.rect)
                }
                _ => None,
            })
            .expect("checkbox indicator");
        let inset = checkbox.left() - row.left() + margin;
        assert!((inset - padding - margin).abs() < 0.1);
        assert!((label.left() - checkbox.right() - inset).abs() < 0.1);
        super::instrument_catalog::click(&mut app, &ctx, edge, false);
        frame(&mut app, &ctx, vec![]);
        assert_eq!(
            app.lane_bounds[&track].top(),
            track_top - LANE_HEIGHTS[lane]
        );
        assert!(!app.dirty);
    }
}

#[test]
fn metadata_lanes_follow_the_ruler_and_marker_drags_commit_or_cancel() {
    let (mut app, track) = expanded_fixture();
    let marker = Id::new_v4();
    app.session.project.markers = vec![ArrangementMarker {
        id: marker,
        start_frame: frames(1.0),
        name: "Verse".into(),
        length_frames: Some(96_000),
    }];
    app.session.project.transport.playhead_frame = frames(2.0);
    let ctx = context();
    let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
    let ruler = app.arrangement.ruler_bounds;
    let palette = theme::palette(&ctx);
    assert_eq!(ruler.bottom(), app.effects_bounds.header.bottom());
    assert!(shapes.iter().any(|shape|matches!(&shape.shape,egui::Shape::LineSegment{points,stroke} if *stroke==Stroke::new(1.0,theme::palette(&ctx).border)&&points[0].x==ruler.left()-TIMELINE_HEADER_SPAN&&points[1].x==ruler.right()&&points[0].y==app.effects_bounds.header.bottom()-0.5&&points[1].y==points[0].y)));
    let playhead_x = ruler.left() + 2.0 * app.zoom;
    let marker_fill = shapes
        .iter()
        .position(|shape| {
            matches!(&shape.shape, egui::Shape::Rect(rect)
                if rect.fill == theme::palette(&ctx).border.gamma_multiply(0.35)
                    && rect.corner_radius == egui::CornerRadius::same(3)
                    && rect.stroke == Stroke::new(1.0, palette.secondary.gamma_multiply(0.65))
                    && rect.rect.x_range().contains(playhead_x)
                    && rect.rect.top() == ruler.bottom() + range_selection::INSET
                    && rect.rect.bottom() == ruler.bottom() + range_selection::LANE_HEIGHT - range_selection::INSET)
        })
        .expect("marker fill under the playhead");
    assert!(shapes[marker_fill + 1..].iter().any(|shape| {
        matches!(&shape.shape, egui::Shape::LineSegment { points, stroke }
            if *stroke == Stroke::new(1.0, theme::accent(&ctx))
                && points[0] == Pos2::new(playhead_x, ruler.bottom())
                && points[1] == Pos2::new(playhead_x, app.timeline_bounds.bottom()))
    }));
    assert_eq!(
        app.lane_bounds[&track].top() - ruler.bottom(),
        4.0 * range_selection::LANE_HEIGHT
    );
    let origin = Pos2::new(ruler.left() + app.zoom + 12.0, ruler.bottom() + 12.0);
    let first_track_top = app.lane_bounds[&track].top();
    let add_icons = |shapes: &[egui::epaint::ClippedShape]| {
        let header_right = ruler.left() - TRACK_LANE_GAP;
        let controls = Rect::from_min_max(
            Pos2::new(
                header_right - 8.0 - icons::COMPACT_BUTTON_SIZE,
                ruler.bottom(),
            ),
            Pos2::new(header_right - 8.0, first_track_top),
        );
        shapes
            .iter()
            .filter_map(|shape| {
                let egui::Shape::Rect(rect) = &shape.shape else {
                    return None;
                };
                (rect.brush.is_some() && controls.contains_rect(rect.rect)).then_some(rect.fill)
            })
            .collect::<Vec<_>>()
    };
    let before = add_icons(&shapes);
    assert_eq!(before.len(), 3);
    frame(
        &mut app,
        &ctx,
        vec![egui::Event::PointerMoved(origin), button(origin, true)],
    );
    let end = origin + Vec2::new(app.zoom, 0.0);
    let preview = frame_shapes(
        &mut app,
        &ctx,
        vec![egui::Event::PointerMoved(end)],
        Vec2::new(1280.0, 800.0),
    );
    assert_eq!(add_icons(&preview), before);
    assert_eq!(app.session.project.markers[0].start_frame, frames(1.0));
    frame(&mut app, &ctx, vec![button(end, false)]);
    assert_eq!(app.session.project.markers[0].start_frame, frames(2.0));
    app.perform_history_action(HistoryAction::Undo, &ctx);
    assert_eq!(app.session.project.markers[0].start_frame, frames(1.0));
    frame(&mut app, &ctx, vec![]);
    frame(
        &mut app,
        &ctx,
        vec![egui::Event::PointerMoved(origin), button(origin, true)],
    );
    frame(&mut app, &ctx, vec![egui::Event::PointerMoved(end)]);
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
    frame(&mut app, &ctx, vec![button(end, false)]);
    assert_eq!(app.session.project.markers[0].start_frame, frames(1.0));
}
#[test]
fn mapped_ruler_and_editor_grid_share_frame_geometry_and_active_transport_values() {
    let mut app = DawUi::default();
    let mut events = app.session.project.tempo_events();
    events.push(TempoEvent {
        id: Id::new_v4(),
        start_frame: 48_000,
        bpm: 60.0,
    });
    app.session
        .project
        .edit(Edit::SetTempoEvents { events })
        .unwrap();
    app.session.project.transport.playhead_frame = 96_000;
    let timeline = app.musical_timeline();
    assert!((timeline.pixel_at_frame(96_000) - 140.0).abs() < 0.001);
    assert_eq!(app.position_text(96_000), "0001.03");
    app.set_tempo(90.0);
    assert_eq!(app.session.project.tempo_bpm, 120.0);
    assert_eq!(app.session.project.timing.tempos[1].bpm, 90.0);
}

#[test]
fn new_sections_have_default_names_and_rename_inline_with_commit_and_cancel() {
    fn double_click(app: &mut DawUi, ctx: &egui::Context, point: Pos2) {
        for _ in 0..2 {
            frame(
                app,
                ctx,
                vec![egui::Event::PointerMoved(point), button(point, true)],
            );
            frame(app, ctx, vec![button(point, false)]);
        }
        frame(app, ctx, vec![]);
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
    let (mut app, _) = expanded_fixture();
    let ctx = context();
    frame(&mut app, &ctx, vec![]);
    let ruler = app.arrangement.ruler_bounds;
    let point = Pos2::new(ruler.left() + 70.0, ruler.bottom() + 16.0);
    double_click(&mut app, &ctx, point);
    assert_eq!(app.session.project.markers.len(), 1);
    assert_eq!(app.session.project.markers[0].name, "New section");
    assert_eq!(app.session.project.markers[0].length_frames, Some(96_000));
    assert!(!ctx.text_edit_focused());
    let marker = app.session.project.markers[0].clone();
    let tracks = app.session.project.tracks.clone();
    for _ in 0..60 {
        frame(&mut app, &ctx, vec![]);
    }
    double_click(&mut app, &ctx, point + Vec2::new(10.0, 0.0));
    assert!(ctx.text_edit_focused());
    frame(&mut app, &ctx, vec![egui::Event::Text("Verse 🎹".into())]);
    assert_eq!(
        app.session.project.markers[0], marker,
        "Typing only changes the draft"
    );
    frame(&mut app, &ctx, vec![key(egui::Key::Enter)]);
    assert_eq!(app.session.project.markers[0].id, marker.id);
    assert_eq!(
        app.session.project.markers[0].start_frame,
        marker.start_frame
    );
    assert_eq!(app.session.project.markers[0].name, "Verse 🎹");
    app.perform_history_action(HistoryAction::Undo, &ctx);
    assert_eq!(app.session.project.markers[0], marker);
    for _ in 0..60 {
        frame(&mut app, &ctx, vec![]);
    }
    double_click(&mut app, &ctx, point + Vec2::new(10.0, 0.0));
    assert!(ctx.text_edit_focused());
    frame(&mut app, &ctx, vec![egui::Event::Text("Discard".into())]);
    frame(&mut app, &ctx, vec![key(egui::Key::Escape)]);
    frame(&mut app, &ctx, vec![]);
    assert!(!ctx.text_edit_focused());
    assert_eq!(app.session.project.markers[0], marker);
    assert_eq!(app.session.project.tracks, tracks);
}

#[test]
fn section_edges_resize_on_release_and_cancel_without_changing_tracks() {
    let (mut app, _) = expanded_fixture();
    let marker = ArrangementMarker {
        id: Id::new_v4(),
        start_frame: 48_000,
        name: "Verse".into(),
        length_frames: Some(96_000),
    };
    app.session.project.markers = vec![marker.clone()];
    let tracks = app.session.project.tracks.clone();
    let ctx = context();
    frame(&mut app, &ctx, vec![]);
    let ruler = app.arrangement.ruler_bounds;
    let y = ruler.bottom() + 16.0;
    let right = Pos2::new(ruler.left() + 3.0 * app.zoom - 2.0, y);
    let end = right + Vec2::new(app.zoom, 0.0);
    frame(
        &mut app,
        &ctx,
        vec![egui::Event::PointerMoved(right), button(right, true)],
    );
    frame(&mut app, &ctx, vec![egui::Event::PointerMoved(end)]);
    assert_eq!(app.session.project.markers[0], marker);
    frame(&mut app, &ctx, vec![button(end, false)]);
    assert_eq!(
        app.session.project.markers[0].start_frame,
        marker.start_frame
    );
    assert_eq!(app.session.project.markers[0].length_frames, Some(144_000));
    app.perform_history_action(HistoryAction::Undo, &ctx);
    frame(&mut app, &ctx, vec![]);
    let left = Pos2::new(ruler.left() + app.zoom + 2.0, y);
    let end = left + Vec2::new(app.zoom * 0.5, 0.0);
    frame(
        &mut app,
        &ctx,
        vec![egui::Event::PointerMoved(left), button(left, true)],
    );
    frame(&mut app, &ctx, vec![egui::Event::PointerMoved(end)]);
    assert_eq!(app.session.project.markers[0], marker);
    frame(&mut app, &ctx, vec![button(end, false)]);
    assert_eq!(app.session.project.markers[0].start_frame, 72_000);
    assert_eq!(app.session.project.markers[0].length_frames, Some(72_000));
    assert_eq!(app.session.project.markers[0].id, marker.id);
    assert_eq!(app.session.project.markers[0].name, marker.name);
    app.perform_history_action(HistoryAction::Undo, &ctx);
    frame(&mut app, &ctx, vec![]);
    frame(
        &mut app,
        &ctx,
        vec![egui::Event::PointerMoved(right), button(right, true)],
    );
    frame(&mut app, &ctx, vec![egui::Event::PointerMoved(end)]);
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
    frame(&mut app, &ctx, vec![button(end, false)]);
    assert_eq!(app.session.project.markers[0], marker);
    assert_eq!(app.session.project.tracks, tracks);
}

#[test]
fn signature_edges_move_shared_boundaries_and_keep_origin_fixed() {
    use daw_core::{SignatureEvent, TimeSignature};
    let (mut app, _) = expanded_fixture();
    let mut events = app.session.project.signature_events();
    events.push(SignatureEvent {
        id: Id::new_v4(),
        start_frame: 96_000,
        signature: TimeSignature {
            numerator: 3,
            denominator: 4,
        },
    });
    events.push(SignatureEvent {
        id: Id::new_v4(),
        start_frame: 192_000,
        signature: TimeSignature::default(),
    });
    app.session
        .project
        .edit(Edit::SetSignatureEvents {
            events: events.clone(),
        })
        .unwrap();
    let tracks = app.session.project.tracks.clone();
    let ctx = context();
    frame(&mut app, &ctx, vec![]);
    let ruler = app.arrangement.ruler_bounds;
    let y = ruler.bottom() + lane_center(2);
    // The origin block's right edge moves the following change.
    let right = Pos2::new(ruler.left() + 2.0 * app.zoom - 2.0, y);
    let end = right + Vec2::new(app.zoom * 0.5, 0.0);
    frame(&mut app, &ctx, vec![egui::Event::PointerMoved(right)]);
    let hovered = ctx.run_ui(egui::RawInput::default(), |ui| app.show(ui));
    assert_eq!(
        hovered.platform_output.cursor_icon,
        egui::CursorIcon::ResizeHorizontal,
    );
    frame(
        &mut app,
        &ctx,
        vec![egui::Event::PointerMoved(right), button(right, true)],
    );
    frame(&mut app, &ctx, vec![egui::Event::PointerMoved(end)]);
    assert_eq!(app.session.project.signature_events(), events);
    frame(&mut app, &ctx, vec![button(end, false)]);
    assert_eq!(
        app.session.project.signature_events()[1].start_frame,
        120_000
    );
    assert_eq!(app.session.project.signature_events()[0].id, events[0].id);
    assert_eq!(app.session.project.signature_events()[0].start_frame, 0);
    app.perform_history_action(HistoryAction::Undo, &ctx);
    frame(&mut app, &ctx, vec![]);
    let left = Pos2::new(ruler.left() + 2.0 * app.zoom + 2.0, y);
    let end = left - Vec2::new(app.zoom * 0.5, 0.0);
    frame(
        &mut app,
        &ctx,
        vec![egui::Event::PointerMoved(left), button(left, true)],
    );
    frame(&mut app, &ctx, vec![egui::Event::PointerMoved(end)]);
    frame(&mut app, &ctx, vec![button(end, false)]);
    assert_eq!(
        app.session.project.signature_events()[1].start_frame,
        72_000
    );
    assert_eq!(app.session.project.signature_events()[0].id, events[0].id);
    assert_eq!(app.session.project.signature_events()[0].start_frame, 0);
    assert_eq!(app.session.project.signature_events()[2].id, events[2].id);
    assert_eq!(
        app.session.project.signature_events()[2].start_frame,
        events[2].start_frame
    );
    assert_eq!(app.session.project.tracks, tracks);
}

#[test]
fn section_selection_reuses_unit_header_typography_shift_and_empty_space_rules() {
    let (mut app, _) = expanded_fixture();
    let originals: Vec<_> = [(48_000, "Alpha"), (144_000, "Beta")]
        .into_iter()
        .map(|(start_frame, name)| ArrangementMarker {
            id: Id::new_v4(),
            start_frame,
            length_frames: Some(48_000),
            name: name.into(),
        })
        .collect();
    app.session.project.markers = originals.clone();
    app.dirty = false;
    let ctx = context();
    let draw = |app: &mut DawUi| frame_shapes(app, &ctx, vec![], Vec2::new(1280.0, 800.0));
    let check = |shapes: &[egui::epaint::ClippedShape], name: &str, selected| {
        let text = shapes
            .iter()
            .find_map(|shape| {
                if let egui::Shape::Text(text) = &shape.shape {
                    (text.galley.text() == name).then_some(text)
                } else {
                    None
                }
            })
            .unwrap();
        assert_eq!(
            text.galley.job.sections[0].format.font_id,
            fonts::semibold(panels::HEADER_FONT_SIZE)
        );
        assert_eq!(
            text.galley.job.sections[0].format.color,
            panels::unit_header_text(&ctx, selected)
        );
    };
    let shapes = draw(&mut app);
    check(&shapes, "Alpha", false);
    check(&shapes, "Beta", false);
    let ruler = app.arrangement.ruler_bounds;
    let alpha = Pos2::new(ruler.left() + app.zoom * 1.5, ruler.bottom() + 16.0);
    let beta = Pos2::new(ruler.left() + app.zoom * 3.5, alpha.y);
    frame(
        &mut app,
        &ctx,
        vec![egui::Event::PointerMoved(alpha), button(alpha, true)],
    );
    frame(&mut app, &ctx, vec![button(alpha, false)]);
    let shapes = draw(&mut app);
    check(&shapes, "Alpha", true);
    check(&shapes, "Beta", false);
    assert!(!app.dirty);
    assert_eq!(app.session.project.transport.playhead_frame, 0);
    let shift = egui::Modifiers {
        shift: true,
        ..Default::default()
    };
    for pressed in [true, false] {
        frame(
            &mut app,
            &ctx,
            vec![
                egui::Event::ModifiersChanged(shift),
                egui::Event::PointerMoved(beta),
                egui::Event::PointerButton {
                    pos: beta,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: shift,
                },
            ],
        );
    }
    frame(
        &mut app,
        &ctx,
        vec![egui::Event::ModifiersChanged(Default::default())],
    );
    let shapes = draw(&mut app);
    check(&shapes, "Alpha", true);
    check(&shapes, "Beta", true);
    assert!(!shapes.iter().any(|s| matches!(&s.shape,egui::Shape::Rect(r) if r.stroke == theme::selection_outline(&ctx) && r.rect.top() >= ruler.bottom() && r.rect.bottom() <= ruler.bottom()+32.0)));
    frame(
        &mut app,
        &ctx,
        vec![egui::Event::Key {
            key: egui::Key::Delete,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Default::default(),
        }],
    );
    assert!(app.session.project.markers.is_empty());
    app.perform_history_action(HistoryAction::Undo, &ctx);
    assert_eq!(app.session.project.markers, originals);
    frame(&mut app, &ctx, vec![]);
    frame(
        &mut app,
        &ctx,
        vec![egui::Event::PointerMoved(alpha), button(alpha, true)],
    );
    frame(&mut app, &ctx, vec![button(alpha, false)]);
    let empty = Pos2::new(ruler.left() + app.zoom * 6.0, alpha.y);
    frame(
        &mut app,
        &ctx,
        vec![egui::Event::PointerMoved(empty), button(empty, true)],
    );
    frame(&mut app, &ctx, vec![button(empty, false)]);
    let shapes = draw(&mut app);
    check(&shapes, "Alpha", false);
    check(&shapes, "Beta", false);
    frame(
        &mut app,
        &ctx,
        vec![egui::Event::PointerMoved(alpha), button(alpha, true)],
    );
    frame(&mut app, &ctx, vec![button(alpha, false)]);
    app.set_view_mode(ViewMode::Edit, &ctx);
    frame(&mut app, &ctx, vec![]);
    app.set_view_mode(ViewMode::Timeline, &ctx);
    let shapes = draw(&mut app);
    check(&shapes, "Alpha", false);
}

#[test]
fn section_shared_boundary_can_remove_its_owner_and_ordinary_edges_overwrite() {
    let (mut app, _) = expanded_fixture();
    let originals: Vec<_> = [48_000, 96_000, 144_000]
        .into_iter()
        .map(|start_frame| ArrangementMarker {
            id: Id::new_v4(),
            start_frame,
            length_frames: Some(48_000),
            name: format!("Section {start_frame}"),
        })
        .collect();
    app.session.project.markers = originals.clone();
    let tracks = app.session.project.tracks.clone();
    let ctx = context();
    frame(&mut app, &ctx, vec![]);
    let ruler = app.arrangement.ruler_bounds;
    let edge = Pos2::new(ruler.left() + app.zoom * 2.0 - 1.0, ruler.bottom() + 16.0);
    let end = edge - Vec2::new(app.zoom * 1.5, 0.0);
    frame(
        &mut app,
        &ctx,
        vec![egui::Event::PointerMoved(edge), button(edge, true)],
    );
    frame(&mut app, &ctx, vec![egui::Event::PointerMoved(end)]);
    frame(&mut app, &ctx, vec![]);
    assert_eq!(app.session.project.markers, originals);
    frame(&mut app, &ctx, vec![button(end, false)]);
    assert_eq!(app.session.project.markers.len(), 2);
    assert_eq!(app.session.project.markers[0].id, originals[1].id);
    assert_eq!(app.session.project.markers[0].start_frame, 48_000);
    assert_eq!(app.session.project.markers[0].length_frames, Some(96_000));
    app.perform_history_action(HistoryAction::Undo, &ctx);
    frame(&mut app, &ctx, vec![]);
    let edge = Pos2::new(ruler.left() + app.zoom * 2.0 - 6.0, edge.y);
    let end = edge + Vec2::new(app.zoom * 2.0, 0.0);
    frame(
        &mut app,
        &ctx,
        vec![egui::Event::PointerMoved(edge), button(edge, true)],
    );
    frame(&mut app, &ctx, vec![egui::Event::PointerMoved(end)]);
    frame(&mut app, &ctx, vec![]);
    assert_eq!(app.session.project.markers, originals);
    frame(&mut app, &ctx, vec![button(end, false)]);
    assert_eq!(app.session.project.markers.len(), 1);
    assert_eq!(app.session.project.markers[0].id, originals[0].id);
    assert_eq!(app.session.project.markers[0].length_frames, Some(144_000));
    assert_eq!(app.session.project.tracks, tracks);
}

#[test]
fn signature_spans_remain_continuous_through_resize_and_the_final_value_fills_the_lane() {
    use daw_core::{SignatureEvent, TimeSignature};
    let (mut app, _) = expanded_fixture();
    let mut events = app.session.project.signature_events();
    for (start_frame, numerator) in [(96_000, 3), (192_000, 5)] {
        events.push(SignatureEvent {
            id: Id::new_v4(),
            start_frame,
            signature: TimeSignature {
                numerator,
                denominator: 4,
            },
        });
    }
    app.session
        .project
        .edit(Edit::SetSignatureEvents {
            events: events.clone(),
        })
        .unwrap();
    let ctx = context();
    let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
    let ruler = app.arrangement.ruler_bounds;
    let top = ruler.bottom() + 3.0 * range_selection::LANE_HEIGHT;
    let fills_end = |shapes: &[egui::epaint::ClippedShape]| {
        shapes.iter().any(|shape| matches!(&shape.shape,egui::Shape::Rect(r) if r.rect.top()==top + range_selection::INSET && r.rect.right()==ruler.right() && r.fill==theme::palette(&ctx).border.gamma_multiply(0.35)))
    };
    assert!(fills_end(&shapes));
    let bpm = shapes
        .iter()
        .find_map(|shape| match &shape.shape {
            egui::Shape::Text(text) if text.galley.text() == "120 BPM" => Some(text),
            _ => None,
        })
        .unwrap();
    assert_eq!(
        bpm.galley.job.sections[0].format.font_id,
        egui::TextStyle::Small.resolve(&ctx.global_style())
    );
    let edge = Pos2::new(ruler.left() + 2.0 * app.zoom - 6.0, top + 15.0);
    let end = edge + Vec2::new(app.zoom * 2.0, 0.0);
    frame(
        &mut app,
        &ctx,
        vec![egui::Event::PointerMoved(edge), button(edge, true)],
    );
    frame(&mut app, &ctx, vec![egui::Event::PointerMoved(end)]);
    frame(&mut app, &ctx, vec![button(end, false)]);
    let result = app.session.project.signature_events();
    assert_eq!(result.len(), 2);
    assert_eq!(result[1].start_frame, 192_000);
    assert_eq!(result[1].id, events[2].id);
    let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
    assert!(fills_end(&shapes));
    // Ordinary shrinking pulls the following change back instead of leaving a gap.
    let edge = Pos2::new(ruler.left() + 4.0 * app.zoom - 6.0, edge.y);
    let end = edge - Vec2::new(app.zoom, 0.0);
    frame(
        &mut app,
        &ctx,
        vec![egui::Event::PointerMoved(edge), button(edge, true)],
    );
    frame(&mut app, &ctx, vec![egui::Event::PointerMoved(end)]);
    frame(&mut app, &ctx, vec![button(end, false)]);
    assert_eq!(
        app.session.project.signature_events()[1].start_frame,
        144_000
    );
    assert_eq!(
        app.session
            .project
            .musical_clock()
            .unwrap()
            .signature_at(400_000)
            .numerator,
        5
    );
    let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
    assert!(fills_end(&shapes));
    app.perform_history_action(HistoryAction::Undo, &ctx);
    assert_eq!(app.session.project.signature_events(), result);
}

fn tempo_point(app: &mut DawUi, ctx: &egui::Context, start_frame: u64) -> Pos2 {
    let shapes = frame_shapes(app, ctx, vec![], Vec2::new(1280.0, 800.0));
    let ruler = app.arrangement.ruler_bounds;
    let x = ruler.left() + app.musical_timeline().pixel_at_frame(start_frame) as f32;
    shapes
        .iter()
        .find_map(|shape| match &shape.shape {
            egui::Shape::Circle(circle)
                if circle.radius == 3.0
                    && (circle.center.x - x).abs() < 0.1
                    && circle.center.y > ruler.bottom() + range_selection::LANE_HEIGHT
                    && circle.center.y < ruler.bottom() + 3.0 * range_selection::LANE_HEIGHT =>
            {
                Some(circle.center)
            }
            _ => None,
        })
        .unwrap()
}
fn tempo_key(key: egui::Key) -> egui::Event {
    egui::Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Default::default(),
    }
}
#[test]
fn tempo_hover_previews_on_the_line_and_highlights_existing_points_without_editing() {
    let (mut app, _) = expanded_fixture();
    let ctx = context();
    let mut events = app.session.project.tempo_events();
    events.push(daw_core::TempoEvent {
        id: Id::new_v4(),
        start_frame: 96_000,
        bpm: 97.25,
    });
    app.session
        .project
        .edit(Edit::SetTempoEvents {
            events: events.clone(),
        })
        .unwrap();
    let events = app.session.project.tempo_events();
    let clock = app.session.project.musical_clock().unwrap();
    let point = tempo_point(&mut app, &ctx, events[1].start_frame);
    let origin = tempo_point(&mut app, &ctx, 0);
    let empty = origin.lerp(point, 0.5);
    let hover = |app: &mut DawUi, target| {
        frame_shapes(
            app,
            &ctx,
            vec![egui::Event::PointerMoved(target)],
            Vec2::new(1280.0, 800.0),
        )
    };
    let highlighted = hover(&mut app, point);
    let preview = hover(&mut app, empty);
    let accent = theme::accent(&ctx);
    assert!(
        highlighted
            .iter()
            .any(|shape| matches!(&shape.shape, egui::Shape::Circle(circle)
        if circle.center == point && circle.radius == 5.0 && circle.stroke.color == accent))
    );
    assert!(
        preview
            .iter()
            .any(|shape| matches!(&shape.shape, egui::Shape::Circle(circle)
        if circle.radius == 3.0 && circle.center.y > origin.y && circle.center.y < point.y
            && circle.stroke.color == accent))
    );
    let away = hover(&mut app, empty - Vec2::new(0.0, 14.0));
    assert!(
        !away
            .iter()
            .any(|shape| matches!(&shape.shape, egui::Shape::Circle(circle)
        if circle.radius == 3.0 && circle.stroke.color == accent))
    );
    assert_eq!(app.session.project.tempo_events(), events);
    assert!(!app.dirty);

    for _ in 0..2 {
        frame(
            &mut app,
            &ctx,
            vec![egui::Event::PointerMoved(empty), button(empty, true)],
        );
        frame(&mut app, &ctx, vec![button(empty, false)]);
    }
    let edited = app.session.project.tempo_events();
    assert_eq!(edited.len(), 3);
    assert_eq!(edited[0], events[0]);
    assert_eq!(edited[2].id, events[1].id);
    assert_eq!(edited[1].bpm, clock.tempo_at(edited[1].start_frame));
    assert!(app.arrangement.draft.is_none());
}

#[test]
fn option_drag_and_merge_tempo_points_follow_map_order_at_the_same_frame() {
    let (mut app, _) = expanded_fixture();
    let ctx = context();
    let mut original = app.session.project.tempo_events();
    original.push(TempoEvent {
        id: Id::from_u128(u128::MAX),
        start_frame: 96_000,
        bpm: 120.0,
    });
    app.session
        .project
        .edit(Edit::SetTempoEvents {
            events: original.clone(),
        })
        .unwrap();
    let point = tempo_point(&mut app, &ctx, 96_000);
    let target = point - Vec2::new(0.0, 12.0);
    let option = egui::Modifiers {
        alt: true,
        ..Default::default()
    };
    frame(
        &mut app,
        &ctx,
        vec![
            egui::Event::ModifiersChanged(option),
            egui::Event::PointerMoved(point),
            button(point, true),
        ],
    );
    frame(&mut app, &ctx, vec![egui::Event::PointerMoved(target)]);
    assert_eq!(app.session.project.tempo_events(), original);
    frame(
        &mut app,
        &ctx,
        vec![
            button(target, false),
            egui::Event::ModifiersChanged(Default::default()),
        ],
    );
    let events = app.session.project.tempo_events();
    assert_eq!(&events[..2], original.as_slice());
    assert_eq!((events[2].start_frame, events[2].bpm), (96_000, 132.0));
    assert_ne!(events[2].id, original[1].id);
    let lower = tempo_point(&mut app, &ctx, 96_000);
    let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
    let label = |value| {
        shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Text(text) if text.galley.text() == value && text.pos.x > lower.x => {
                    Some(Rect::from_min_size(text.pos, text.galley.size()))
                }
                _ => None,
            })
            .expect("each coincident tempo point has a label")
    };
    assert!(label("132 BPM").bottom() <= label("120 BPM").top());
    let moved = lower - Vec2::new(0.0, 12.0);
    frame(
        &mut app,
        &ctx,
        vec![egui::Event::PointerMoved(lower), button(lower, true)],
    );
    frame(&mut app, &ctx, vec![egui::Event::PointerMoved(moved)]);
    assert_eq!(app.session.project.tempo_events(), events);
    frame(&mut app, &ctx, vec![button(moved, false)]);
    let merged = app.session.project.tempo_events();
    assert_eq!(merged.len(), original.len());
    assert_eq!((merged[1].id, merged[1].bpm), (events[2].id, events[2].bpm));
    app.perform_history_action(HistoryAction::Undo, &ctx);
    assert_eq!(app.session.project.tempo_events(), events);
    app.perform_history_action(HistoryAction::Undo, &ctx);
    assert_eq!(app.session.project.tempo_events(), original);
}

#[test]
fn arrangement_lanes_pan_and_zoom_the_shared_view_without_editing() {
    let (mut app, track) = expanded_fixture();
    for _ in 0..20 {
        app.session.project.add_track().unwrap();
    }
    let ctx = context();
    let size = Vec2::new(1280.0, 650.0);
    let project = app.session.project.clone();
    frame_sized(&mut app, &ctx, vec![], size);
    let ruler = app.arrangement.ruler_bounds;
    for index in 0..3 {
        let pointer = Pos2::new(ruler.left() + 140.0, ruler.bottom() + lane_center(index));
        let before = app.track_scroll_offset;
        let time_before = app.scroll;
        frame_sized(
            &mut app,
            &ctx,
            trackpad_scroll(pointer, Vec2::new(-32.0, -24.0)),
            size,
        );
        assert!(app.scroll > time_before);
        assert!(app.track_scroll_offset > before);
        let zoom_before = app.zoom;
        let x = f64::from(pointer.x - ruler.left());
        let anchor = app.scroll + x / f64::from(zoom_before);
        frame_sized(&mut app, &ctx, vec![egui::Event::Zoom(1.25)], size);
        assert!(app.zoom > zoom_before);
        assert!((app.scroll + x / f64::from(app.zoom) - anchor).abs() < 0.0001);
        assert_eq!(app.arrangement.ruler_bounds, ruler);
        assert!(
            app.lane_bounds[&track].top() < ruler.bottom() + 4.0 * range_selection::LANE_HEIGHT
        );
    }
    assert_eq!(app.session.project, project);
    assert!(!app.dirty);
}

#[test]
fn tempo_double_click_creates_and_removes_points_without_a_dialog() {
    let (mut app, _) = expanded_fixture();
    let ctx = context();
    frame(&mut app, &ctx, vec![]);
    let tracks = app.session.project.tracks.clone();
    let ruler = app.arrangement.ruler_bounds;
    for seconds in [2.0, 3.0] {
        // Separate independent double-click sequences from egui's triple-click window.
        for _ in 0..60 {
            frame(&mut app, &ctx, vec![]);
        }
        let point = Pos2::new(
            ruler.left() + app.zoom * seconds,
            ruler.bottom() + lane_center(1),
        );
        for _ in 0..2 {
            frame(
                &mut app,
                &ctx,
                vec![egui::Event::PointerMoved(point), button(point, true)],
            );
            frame(&mut app, &ctx, vec![button(point, false)]);
        }
        frame(&mut app, &ctx, vec![]);
        assert!(!ctx.text_edit_focused());
        assert!(app.error.is_none());
    }
    let events = app.session.project.tempo_events();
    assert_eq!(events.len(), 3);
    assert_eq!(events[1].start_frame, 96_000);
    assert_eq!(events[2].start_frame, 144_000);
    assert_eq!(events[1].bpm, 120.0);
    let point = tempo_point(&mut app, &ctx, 96_000);
    for _ in 0..60 {
        frame(&mut app, &ctx, vec![]);
    }
    for _ in 0..2 {
        frame(
            &mut app,
            &ctx,
            vec![egui::Event::PointerMoved(point), button(point, true)],
        );
        frame(&mut app, &ctx, vec![button(point, false)]);
    }
    assert!(app.arrangement.draft.is_none());
    assert_eq!(
        app.session.project.tempo_events(),
        vec![events[0], events[2]]
    );
    assert_eq!(app.session.project.tracks, tracks);
    for _ in 0..2 {
        frame(&mut app, &ctx, vec![]);
    }
    frame(&mut app, &ctx, vec![tempo_key(egui::Key::Delete)]);
    assert_eq!(
        app.session.project.tracks, tracks,
        "Deleting an empty tempo selection must not delete clips"
    );
    app.perform_history_action(HistoryAction::Undo, &ctx);
    assert_eq!(app.session.project.tempo_events(), events);
    let origin = tempo_point(&mut app, &ctx, 0) + Vec2::new(2.0, 0.0);
    frame(
        &mut app,
        &ctx,
        vec![egui::Event::PointerMoved(origin), button(origin, true)],
    );
    frame(&mut app, &ctx, vec![button(origin, false)]);
    frame(&mut app, &ctx, vec![tempo_key(egui::Key::Delete)]);
    assert_eq!(app.session.project.tempo_events(), events);
    assert!(app.error.is_none());
    let origin = tempo_point(&mut app, &ctx, 0) + Vec2::new(2.0, 0.0);
    for _ in 0..60 {
        frame(&mut app, &ctx, vec![]);
    }
    for _ in 0..2 {
        frame(
            &mut app,
            &ctx,
            vec![egui::Event::PointerMoved(origin), button(origin, true)],
        );
        frame(&mut app, &ctx, vec![button(origin, false)]);
    }
    assert_eq!(app.session.project.tempo_events(), events);
}
#[test]
fn tempo_vertical_drag_previews_then_commits_and_allows_vertical_release_outside_the_row() {
    let (mut app, _) = expanded_fixture();
    let mut events = app.session.project.tempo_events();
    let id = Id::new_v4();
    events.push(TempoEvent {
        id,
        start_frame: 96_000,
        bpm: 120.0,
    });
    app.session
        .project
        .edit(Edit::SetTempoEvents {
            events: events.clone(),
        })
        .unwrap();
    let ctx = context();
    let point = tempo_point(&mut app, &ctx, 96_000);
    let up = point - Vec2::new(0.0, 10.0);
    frame(
        &mut app,
        &ctx,
        vec![egui::Event::PointerMoved(point), button(point, true)],
    );
    frame(&mut app, &ctx, vec![egui::Event::PointerMoved(up)]);
    let preview = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
    assert!(preview.iter().any(
        |shape| matches!(&shape.shape,egui::Shape::Text(text) if text.galley.text()=="130 BPM")
    ));
    assert_eq!(app.session.project.tempo_events(), events);
    let fine = egui::Modifiers {
        shift: true,
        ..Default::default()
    };
    let fine_up = up - Vec2::new(0.0, 10.0);
    frame(
        &mut app,
        &ctx,
        vec![
            egui::Event::ModifiersChanged(fine),
            egui::Event::PointerMoved(fine_up),
        ],
    );
    frame(&mut app, &ctx, vec![button(fine_up, false)]);
    let changed = app.session.project.tempo_events();
    assert_eq!(changed[1].id, id);
    assert_eq!(changed[1].start_frame, 91_793);
    assert_eq!(changed[1].bpm, 131.0);
    assert!(app.error.is_none());
    frame(
        &mut app,
        &ctx,
        vec![egui::Event::ModifiersChanged(Default::default())],
    );
    app.perform_history_action(HistoryAction::Undo, &ctx);
    assert_eq!(app.session.project.tempo_events(), events);
    let point = tempo_point(&mut app, &ctx, 96_000);
    let right = point + Vec2::new(app.zoom * 0.5, 0.0);
    frame(
        &mut app,
        &ctx,
        vec![egui::Event::PointerMoved(point), button(point, true)],
    );
    frame(&mut app, &ctx, vec![egui::Event::PointerMoved(right)]);
    frame(&mut app, &ctx, vec![button(right, false)]);
    assert_eq!(app.session.project.tempo_events()[1].start_frame, 120_000);
    assert_eq!(app.session.project.tempo_events()[1].bpm, 120.0);
    app.perform_history_action(HistoryAction::Undo, &ctx);
    let point = tempo_point(&mut app, &ctx, 96_000);
    let down = point + Vec2::new(0.0, 40.0);
    frame(
        &mut app,
        &ctx,
        vec![egui::Event::PointerMoved(point), button(point, true)],
    );
    frame(&mut app, &ctx, vec![egui::Event::PointerMoved(down)]);
    assert_eq!(app.session.project.tempo_events(), events);
    frame(&mut app, &ctx, vec![button(down, false)]);
    assert_eq!(app.session.project.tempo_events()[1].bpm, 80.0);
    app.perform_history_action(HistoryAction::Undo, &ctx);
    let point = tempo_point(&mut app, &ctx, 96_000);
    let up = point - Vec2::new(0.0, 8.0);
    frame(
        &mut app,
        &ctx,
        vec![egui::Event::PointerMoved(point), button(point, true)],
    );
    frame(&mut app, &ctx, vec![egui::Event::PointerMoved(up)]);
    frame(&mut app, &ctx, vec![tempo_key(egui::Key::Escape)]);
    frame(&mut app, &ctx, vec![button(up, false)]);
    assert_eq!(app.session.project.tempo_events(), events);
    assert!(app.error.is_none());
}
#[test]
fn origin_tempo_point_changes_bpm_without_moving_and_stays_positive() {
    let mut app = DawUi::default();
    app.arrangement.collapsed = false;
    let ctx = context();
    let point = tempo_point(&mut app, &ctx, 0) + Vec2::new(2.0, 0.0);
    let up = point + Vec2::new(35.0, -10.0);
    frame(
        &mut app,
        &ctx,
        vec![egui::Event::PointerMoved(point), button(point, true)],
    );
    frame(&mut app, &ctx, vec![egui::Event::PointerMoved(up)]);
    frame(&mut app, &ctx, vec![button(up, false)]);
    assert_eq!(app.session.project.tempo_events()[0].start_frame, 0);
    assert_eq!(app.session.project.tempo_bpm, 130.0);
    let point = tempo_point(&mut app, &ctx, 0) + Vec2::new(2.0, 0.0);
    let down = point + Vec2::new(0.0, 200.0);
    frame(
        &mut app,
        &ctx,
        vec![egui::Event::PointerMoved(point), button(point, true)],
    );
    frame(&mut app, &ctx, vec![egui::Event::PointerMoved(down)]);
    frame(&mut app, &ctx, vec![button(down, false)]);
    assert_eq!(app.session.project.tempo_bpm, 1.0);
    app.session.project.validate().unwrap();
    assert!(app.error.is_none());
}

#[test]
fn horizontal_tempo_point_drag_preserves_fractional_bpm_exactly() {
    let (mut app, _) = expanded_fixture();
    let mut events = app.session.project.tempo_events();
    events.push(TempoEvent {
        id: Id::new_v4(),
        start_frame: 96_000,
        bpm: 123.456,
    });
    app.session
        .project
        .edit(Edit::SetTempoEvents { events })
        .unwrap();
    let ctx = context();
    let frame_before = app.session.project.tempo_events()[1].start_frame;
    let clock = app.session.project.musical_clock().unwrap();
    let snapped = app.musical_timeline().snap_bounded(
        i128::from(frame_before + 24_000),
        0..=u64::MAX,
        [],
        false,
    );
    let point = tempo_point(&mut app, &ctx, frame_before);
    let right = point + Vec2::new(app.zoom * 0.5, 0.0);
    frame(
        &mut app,
        &ctx,
        vec![egui::Event::PointerMoved(point), button(point, true)],
    );
    frame(&mut app, &ctx, vec![egui::Event::PointerMoved(right)]);
    frame(&mut app, &ctx, vec![]);
    frame(&mut app, &ctx, vec![button(right, false)]);
    let changed = app.session.project.tempo_events()[1];
    assert!(changed.start_frame > frame_before);
    let placed = app
        .session
        .project
        .musical_clock()
        .unwrap()
        .quarter_at(changed.start_frame);
    assert!((placed - clock.quarter_at(snapped)).abs() < 1.0 / 24_000.0);
    assert_eq!(app.session.project.tempo_events()[1].bpm, 123.456);
    assert!(app.error.is_none());
}

#[test]
fn tempo_direction_lock_ignores_perpendicular_jitter_on_both_axes() {
    for vertical in [true, false] {
        let (mut app, _) = expanded_fixture();
        let mut events = app.session.project.tempo_events();
        events.push(TempoEvent {
            id: Id::new_v4(),
            start_frame: 96_000,
            bpm: 120.0,
        });
        app.session
            .project
            .edit(Edit::SetTempoEvents {
                events: events.clone(),
            })
            .unwrap();
        let ctx = context();
        let point = tempo_point(&mut app, &ctx, 96_000);
        let end = point
            + if vertical {
                Vec2::new(10.0, -20.0)
            } else {
                Vec2::new(35.0, 10.0)
            };
        frame(
            &mut app,
            &ctx,
            vec![egui::Event::PointerMoved(point), button(point, true)],
        );
        frame(&mut app, &ctx, vec![egui::Event::PointerMoved(end)]);
        frame(&mut app, &ctx, vec![]);
        assert_eq!(app.session.project.tempo_events(), events);
        frame(&mut app, &ctx, vec![button(end, false)]);
        let changed = app.session.project.tempo_events()[1];
        assert_eq!(changed.start_frame, if vertical { 88_615 } else { 120_000 });
        assert_eq!(changed.bpm, if vertical { 140.0 } else { 120.0 });
        app.perform_history_action(HistoryAction::Undo, &ctx);
        assert_eq!(app.session.project.tempo_events(), events);
    }
}
#[test]
fn tempo_direction_lock_switches_after_deliberate_cross_axis_motion_without_replaying_jitter() {
    for vertical_first in [true, false] {
        let (mut app, _) = expanded_fixture();
        let mut events = app.session.project.tempo_events();
        events.push(TempoEvent {
            id: Id::new_v4(),
            start_frame: 96_000,
            bpm: 120.0,
        });
        app.session
            .project
            .edit(Edit::SetTempoEvents {
                events: events.clone(),
            })
            .unwrap();
        let ctx = context();
        let point = tempo_point(&mut app, &ctx, 96_000);
        let moves = if vertical_first {
            [
                Vec2::new(0.0, -10.0),
                Vec2::new(20.0, -10.0),
                Vec2::new(35.0, -9.0),
            ]
        } else {
            [
                Vec2::new(35.0, 0.0),
                Vec2::new(36.0, -20.0),
                Vec2::new(37.0, -25.0),
            ]
        };
        frame(
            &mut app,
            &ctx,
            vec![egui::Event::PointerMoved(point), button(point, true)],
        );
        for delta in moves {
            frame(
                &mut app,
                &ctx,
                vec![egui::Event::PointerMoved(point + delta)],
            );
        }
        assert_eq!(app.session.project.tempo_events(), events);
        let end = point + moves[2];
        frame(&mut app, &ctx, vec![button(end, false)]);
        let changed = app.session.project.tempo_events()[1];
        if vertical_first {
            assert!(changed.start_frame > 96_000);
            assert_eq!(changed.bpm, 130.0);
        } else {
            assert_eq!(changed.start_frame, 113_834);
            assert_eq!(changed.bpm, 133.0);
        }
        assert!(app.error.is_none());
        app.perform_history_action(HistoryAction::Undo, &ctx);
        assert_eq!(app.session.project.tempo_events(), events);
    }
}

#[test]
fn lane_plus_buttons_add_at_the_playhead_without_collapsing_or_opening_dialogs() {
    for lane in 0..3 {
        let (mut app, track) = expanded_fixture();
        app.session.project.transport.playhead_frame = 48_000;
        if lane == 1 {
            let mut events = app.session.project.tempo_events();
            events.push(TempoEvent {
                id: Id::new_v4(),
                start_frame: 24_000,
                bpm: 90.0,
            });
            app.session
                .project
                .edit(Edit::SetTempoEvents { events })
                .unwrap();
        } else if lane == 2 {
            let mut events = app.session.project.signature_events();
            events.push(daw_core::SignatureEvent {
                id: Id::new_v4(),
                start_frame: 24_000,
                signature: daw_core::TimeSignature {
                    numerator: 3,
                    denominator: 4,
                },
            });
            app.session
                .project
                .edit(Edit::SetSignatureEvents { events })
                .unwrap();
        }
        let before = app.session.project.clone();
        let ctx = context();
        frame(&mut app, &ctx, vec![]);
        let ruler = app.arrangement.ruler_bounds;
        let point = Pos2::new(
            ruler.left() - TRACK_LANE_GAP - 8.0 - icons::COMPACT_BUTTON_SIZE * 0.5,
            ruler.bottom() + lane_center(lane),
        );
        let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
        assert!(shapes.iter().any(|shape|matches!(&shape.shape,egui::Shape::Rect(rect) if rect.rect.center()==point && rect.rect.size()==Vec2::splat(icons::COMPACT_BUTTON_SIZE))));
        let click = |app: &mut DawUi| {
            frame(
                app,
                &ctx,
                vec![egui::Event::PointerMoved(point), button(point, true)],
            );
            frame(app, &ctx, vec![button(point, false)]);
            frame(app, &ctx, vec![]);
        };
        click(&mut app);
        assert!(!ctx.text_edit_focused());
        assert!(app.error.is_none());
        assert_eq!(
            app.lane_bounds[&track].top() - ruler.bottom(),
            4.0 * range_selection::LANE_HEIGHT
        );
        match lane {
            0 => {
                assert_eq!(app.session.project.markers.len(), 1);
                assert_eq!(app.session.project.markers[0].start_frame, 48_000);
                assert_eq!(app.session.project.markers[0].name, "New section");
                assert_eq!(app.session.project.markers[0].length_frames, Some(96_000));
            }
            1 => {
                let events = app.session.project.tempo_events();
                assert_eq!(events.len(), 3);
                assert_eq!(events[2].start_frame, 48_000);
                assert_eq!(events[2].bpm, 90.0);
                click(&mut app);
                assert_eq!(app.session.project.tempo_events(), events);
            }
            _ => {
                let events = app.session.project.signature_events();
                assert_eq!(events.len(), 3);
                assert_eq!(events[2].start_frame, 48_000);
                assert_eq!(
                    events[2].signature,
                    daw_core::TimeSignature {
                        numerator: 3,
                        denominator: 4
                    }
                );
                click(&mut app);
                assert_eq!(app.session.project.signature_events(), events);
            }
        }
        app.perform_history_action(HistoryAction::Undo, &ctx);
        assert_eq!(app.session.project, before);
    }
}
#[test]
fn lane_plus_buttons_are_disabled_during_conflicting_jobs() {
    let (mut app, _) = expanded_fixture();
    app.session.project.transport.playhead_frame = 48_000;
    let before = app.session.project.clone();
    let ctx = context();
    frame(&mut app, &ctx, vec![]);
    let ruler = app.arrangement.ruler_bounds;
    let (sender, receiver) = mpsc::channel();
    app.job = Some(receiver);
    for lane in 0..3 {
        let point = Pos2::new(
            ruler.left() - TRACK_LANE_GAP - 8.0 - icons::COMPACT_BUTTON_SIZE * 0.5,
            ruler.bottom() + lane_center(lane),
        );
        frame(
            &mut app,
            &ctx,
            vec![egui::Event::PointerMoved(point), button(point, true)],
        );
        frame(&mut app, &ctx, vec![button(point, false)]);
        assert_eq!(app.session.project, before);
    }
    drop(sender);
}

#[test]
fn clip_title_can_take_pointer_input_after_selecting_a_marker() {
    let (mut app, track) = expanded_fixture();
    app.session.project.markers.push(ArrangementMarker {
        id: Id::new_v4(),
        start_frame: 0,
        name: "Intro".into(),
        length_frames: Some(frames(2.0)),
    });
    let ctx = context();
    frame(&mut app, &ctx, vec![]);
    let ruler = app.arrangement.ruler_bounds;
    let marker = Pos2::new(ruler.left() + 35.0, ruler.bottom() + 12.0);
    frame(
        &mut app,
        &ctx,
        vec![egui::Event::PointerMoved(marker), button(marker, true)],
    );
    frame(&mut app, &ctx, vec![button(marker, false)]);
    assert!(app.arrangement_has_focus(&ctx));

    let origin = app.lane_bounds[&track].min + Vec2::new(24.0, 9.0);
    let target = origin + Vec2::new(app.zoom * 2.0, 0.0);
    frame(&mut app, &ctx, vec![egui::Event::PointerMoved(origin)]);
    frame(&mut app, &ctx, vec![button(origin, true)]);
    frame(&mut app, &ctx, vec![egui::Event::PointerMoved(target)]);
    assert_eq!(
        app.drag.as_ref().map(|drag| drag.mode),
        Some(ClipDragMode::Move)
    );
    assert!(!app.arrangement_has_focus(&ctx));
    frame(&mut app, &ctx, vec![button(target, false)]);
    assert_eq!(
        app.session.project.tracks[0].clips[0].start_frame,
        frames(2.0)
    );
}
