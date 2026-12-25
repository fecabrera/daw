use super::*;
use daw_core::{MidiNote, MidiPattern, TrackKind, Waveform};
fn draw_frame(app: &mut DawUi, ctx: &egui::Context, mut events: Vec<egui::Event>) {
    let modifiers = egui::Modifiers {
        command: true,
        mac_cmd: cfg!(target_os = "macos"),
        ctrl: !cfg!(target_os = "macos"),
        ..Default::default()
    };
    for event in &mut events {
        if let egui::Event::PointerButton {
            modifiers: value, ..
        } = event
        {
            *value = modifiers;
        }
    }
    events.insert(0, egui::Event::ModifiersChanged(modifiers));
    frame(app, ctx, events);
}
fn draw_click(app: &mut DawUi, ctx: &egui::Context, point: Pos2) {
    draw_frame(
        app,
        ctx,
        vec![egui::Event::PointerMoved(point), button(point, true)],
    );
    frame(
        app,
        ctx,
        vec![
            egui::Event::ModifiersChanged(egui::Modifiers::NONE),
            button(point, false),
        ],
    );
    frame(app, ctx, vec![]);
}
pub(super) fn fixture() -> (DawUi, Id, Id, Id) {
    let (mut app, track, clip, note) = fixture_at_default_zoom();
    // Keep the 18-point pitch rows used by the existing gesture fixtures.
    app.midi_editor.pitch_zoom = 1.0;
    (app, track, clip, note)
}

fn fixture_at_default_zoom() -> (DawUi, Id, Id, Id) {
    let mut app = DawUi {
        instrument_subview: crate::instrument_workspace::InstrumentSubview::Layer,
        ..Default::default()
    };
    let track = app.session.project.add_midi_track().unwrap();
    app.session.project.tracks[0].instrument = Some(daw_core::OscillatorSettings::default().into());
    let clip = app.session.project.add_midi_pattern(track, 0).unwrap();
    let note = Id::new_v4();
    app.session
        .project
        .edit(Edit::ReplaceMidiPattern {
            clip_id: clip,
            pattern: MidiPattern {
                length_ticks: 3840,
                notes: vec![MidiNote {
                    id: note,
                    start_tick: 960,
                    length_ticks: 960,
                    pitch: 60,
                    velocity: 100,
                }],
            },
        })
        .unwrap();
    app.session.project.tracks[0].clips[0].length_frames = 96_000;
    app.select_clip(clip, track, false);
    // Gesture regressions use an explicit 240 px/s working view. Separate tests
    // exercise the initial selected-clip fit and independent viewport controls.
    app.midi_editor.content.clip = Some(clip);
    app.midi_editor.content.fitted = false;
    (app, track, clip, note)
}
#[test]
fn editor_and_timeline_share_clip_painting_and_group_selection() {
    for color_theme in [
        settings::ColorTheme::Dark,
        settings::ColorTheme::Light,
        settings::ColorTheme::Silver,
    ] {
        for override_color in [
            None,
            Some(daw_core::RgbColor {
                r: 40,
                g: 180,
                b: 220,
            }),
        ] {
            let (mut app, track, clip_id, _) = fixture();
            let clip = &mut app.session.project.tracks[0].clips[0];
            clip.color = override_color;
            clip.repeat = Some(daw_core::ClipLoop {
                length_frames: 48_000,
                phase_frame: 0,
            });
            let clip = clip.clone();
            let ctx = context();
            app.set_settings(
                &ctx,
                settings::AppSettings {
                    theme: color_theme,
                    ..Default::default()
                },
            );
            // Include selection membership without a primary clip, as with a group toggle.
            for selection in 0..3 {
                let mut appearances = Vec::new();
                for view in [ViewMode::Timeline, ViewMode::Edit] {
                    app.set_view_mode(view, &ctx);
                    app.selected_track = Some(track);
                    app.selected_clip = (selection == 1).then_some(clip_id);
                    app.selected_clips.clear();
                    if selection == 2 {
                        app.selected_clips.insert(clip_id);
                    }
                    app.zoom = 240.0;
                    app.midi_editor.zoom = 240.0;
                    frame(&mut app, &ctx, vec![]);
                    app.scroll = 0.25;
                    app.midi_editor.scroll = 0.25;
                    let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
                    let lane = app.lane_bounds[&track];
                    let block = if view.has_track_overview() {
                        app.midi_editor.clip_bounds[&clip_id]
                    } else {
                        app.clip_block(lane, &clip, clip.start_frame)
                    };
                    assert!(block.left() < lane.left(), "exercise viewport clipping");
                    let colors =
                        clip_surface(&ctx, app.session.project.tracks[0].color, override_color);
                    let shell = shapes
                        .iter()
                        .filter_map(|shape| match &shape.shape {
                            egui::Shape::Rect(rect) if rect.rect == block => Some(rect),
                            _ => None,
                        })
                        .collect::<Vec<_>>();
                    let body = shell.iter().find(|rect| rect.fill == colors.body).unwrap();
                    let body_shape = shapes.iter().find(|shape| matches!(&shape.shape, egui::Shape::Rect(rect) if rect.rect == block && rect.fill == colors.body)).unwrap();
                    assert_eq!(body_shape.clip_rect, block.shrink(0.5).intersect(lane));
                    let outline = shell.iter().find(|rect| rect.stroke.width > 0.0);
                    let stroke = if selection == 0 {
                        let tint = override_color.unwrap_or(app.session.project.tracks[0].color);
                        Stroke::new(1.0, theme::display_color(tint).gamma_multiply(0.7))
                    } else {
                        Stroke::new(2.0, theme::accent(&ctx))
                    };
                    assert_eq!(outline.map(|rect| rect.stroke), Some(stroke));
                    let header = shapes
                        .iter()
                        .find_map(|shape| match &shape.shape {
                            egui::Shape::Rect(rect)
                                if rect.fill == colors.header && rect.rect.min == block.min =>
                            {
                                Some(rect)
                            }
                            _ => None,
                        })
                        .unwrap();
                    assert_eq!(header.rect.height(), clip_paint::HEADER_HEIGHT);
                    assert_eq!(
                        header.corner_radius,
                        egui::CornerRadius {
                            nw: clip_paint::CORNER_RADIUS,
                            ne: clip_paint::CORNER_RADIUS,
                            sw: 0,
                            se: 0
                        }
                    );
                    let title = shapes
                        .iter()
                        .find_map(|shape| match &shape.shape {
                            egui::Shape::Text(text)
                                if text.galley.text() == clip.name
                                    && text.pos.y >= block.top()
                                    && text.pos.y < header.rect.bottom() =>
                            {
                                Some(text)
                            }
                            _ => None,
                        })
                        .unwrap();
                    assert_eq!(title.pos.x - block.left(), 7.0);
                    assert_eq!(title.fallback_color, colors.text);
                    let notes = shapes
                        .iter()
                        .filter_map(|shape| match &shape.shape {
                            egui::Shape::Rect(rect)
                                if rect.fill == colors.waveform
                                    && rect.rect.top() >= header.rect.bottom()
                                    && rect.rect.bottom() <= block.bottom() =>
                            {
                                Some((
                                    (rect.rect.left() - block.left()).round() as i32,
                                    rect.rect.width().round() as i32,
                                    ((block.bottom() - rect.rect.top())
                                        / (block.height() - clip_paint::HEADER_HEIGHT)
                                        * 1000.0)
                                        .round() as i32,
                                    rect.rect.height().round() as i32,
                                ))
                            }
                            _ => None,
                        })
                        .collect::<Vec<_>>();
                    assert_eq!(notes.len(), 2, "both repeated note previews remain visible");
                    let repeats = shapes
                        .iter()
                        .filter_map(|shape| match &shape.shape {
                            egui::Shape::LineSegment { points, stroke }
                                if stroke.color == colors.text.gamma_multiply(0.25)
                                    && points[0].y == block.top()
                                    && points[1].y == block.bottom() =>
                            {
                                Some((points[0].x - block.left()).round() as i32)
                            }
                            _ => None,
                        })
                        .collect::<Vec<_>>();
                    assert_eq!(repeats, vec![240]);
                    appearances.push((
                        // The two views have different row heights, but retain
                        // the same header, style and normalized source preview.
                        header.rect.height(),
                        body.fill,
                        body.corner_radius,
                        header.fill,
                        header.corner_radius,
                        outline.map(|rect| rect.stroke),
                        title.fallback_color,
                        title.galley.job.sections[0].format.font_id.clone(),
                        title.pos.y - block.top(),
                        notes,
                        repeats,
                    ));
                }
                assert!(appearances.windows(2).all(|pair| pair[0] == pair[1]));
                assert!(!app.dirty);
            }
        }
    }
}

fn pattern(app: &DawUi) -> &MidiPattern {
    let asset = app.session.project.tracks[0].clips[0].asset_id;
    app.session
        .project
        .assets
        .iter()
        .find(|a| a.id == asset)
        .unwrap()
        .midi_pattern
        .as_ref()
        .unwrap()
}

pub(super) fn layer_header_fixture()
-> (DawUi, egui::Context, Vec<daw_core::InstrumentLayerSettings>) {
    let (mut app, _, _, _) = fixture();
    app.instrument_subview = crate::instrument_workspace::InstrumentSubview::Sources;
    // Leave room for direct gestures on multiple rows above the pinned Main bus.
    app.effects_lane_open = false;
    let settings = app.session.project.tracks[0].instrument.as_mut().unwrap();
    compact_instrument_buses(settings);
    settings.layers[0].name = "Lead".into();
    let mut second = daw_core::InstrumentLayerSettings {
        name: "Bass".into(),
        ..Default::default()
    };
    second.oscillators.push(daw_core::OscillatorSettings {
        transpose: -12,
        ..Default::default()
    });
    settings.layers.push(second);
    settings.layers.push(daw_core::InstrumentLayerSettings {
        name: "Layer 3".into(),
        ..Default::default()
    });
    let layers = settings.layers.clone();
    let ctx = context();
    app.set_view_mode(ViewMode::Instrument, &ctx);
    frame(&mut app, &ctx, vec![]);
    (app, ctx, layers)
}
fn layer_key(key: egui::Key) -> egui::Event {
    egui::Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Default::default(),
    }
}
#[test]
fn layer_headers_share_track_geometry_and_leave_the_header_workspace_dark() {
    for color_theme in [settings::ColorTheme::Dark, settings::ColorTheme::Light] {
        let (mut app, ctx, mut layers) = layer_header_fixture();
        app.instrument_subview = crate::instrument_workspace::InstrumentSubview::Sources;
        let envelope_only = daw_core::InstrumentLayerSettings {
            name: "Envelope only".into(),
            envelopes: vec![daw_core::EnvelopeInstance::default()],
            ..Default::default()
        };
        layers.push(envelope_only);
        app.session.project.tracks[0]
            .instrument
            .as_mut()
            .unwrap()
            .layers = layers.clone();
        app.set_settings(
            &ctx,
            settings::AppSettings {
                theme: color_theme,
                ..Default::default()
            },
        );
        let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(640.0, 1600.0));
        let header = app.midi_editor.instrument_header_bounds;
        assert_eq!(header.width(), TRACK_WIDTH);
        let add = app.midi_editor.add_layer_bounds;
        assert!(header.contains_rect(add));
        assert!((header.right() - add.right() - f32::from(theme::TOOLBAR_PADDING)).abs() < 0.1);
        let blank = Pos2::new(header.right() + 40.0, header.center().y);
        assert!(!shapes.iter().any(|s| matches!(&s.shape, egui::Shape::Rect(r) if r.rect.contains(blank) && r.fill == theme::palette(&ctx).panel)));
        let below = Pos2::new(
            unit_title_point(header).x,
            app.midi_editor.layer_bounds[&layers.last().unwrap().id]
                .row
                .bottom()
                + 10.0,
        );
        assert!(shapes.iter().any(|s| matches!(&s.shape, egui::Shape::Rect(r) if r.rect.contains(below) && r.fill == theme::palette(&ctx).panel)));
        for (index, layer) in layers.iter().enumerate() {
            let layer_label = format!("Layer {}", index + 1);
            let bounds = &app.midi_editor.layer_bounds[&layer.id];
            let full_height = app.midi_editor.layer_bounds[&layers[0].id].row.height();
            assert_eq!(bounds.row.height(), full_height, "{}", layer.name);
            assert_eq!(bounds.label.height(), full_height, "{}", layer.name);
            // Missing units do not reserve a placeholder column before installed units.
            let first_unit = if bounds.oscillator_panel != Rect::NOTHING {
                bounds.oscillator_panel
            } else {
                bounds.envelope_panel
            };
            if first_unit != Rect::NOTHING {
                assert!(
                    (first_unit.left() - bounds.label.right() - panels::UNIT_GAP).abs() < 0.01,
                    "{}: unit {} label {}",
                    layer.name,
                    first_unit.left(),
                    bounds.label.right()
                );
            }
            assert_eq!(bounds.label.width(), TRACK_WIDTH);
            assert_eq!(bounds.label.right(), header.right());
            assert_eq!(
                bounds.icon.size(),
                Vec2::new(icons::HEADER_ICON_WIDTH, toolbars::CONTROL_HEIGHT)
            );
            assert_eq!(bounds.icon.left(), bounds.label.left() + 7.0);
            assert!((bounds.name.left() - bounds.icon.right() - 6.0).abs() < 0.1);
            let text = shapes
                .iter()
                .find_map(|s| match &s.shape {
                    egui::Shape::Text(t) if t.galley.text() == layer_label => Some(t),
                    _ => None,
                })
                .unwrap();
            assert!(
                text.galley
                    .job
                    .sections
                    .iter()
                    .all(|s| s.format.font_id.size == rows::NAME_FONT_SIZE)
            );
        }
    }
}
pub(super) fn double_click_unit_header(app: &mut DawUi, ctx: &egui::Context, point: Pos2) {
    let mut output = ctx.run_ui(
        egui::RawInput {
            time: Some(ctx.input(|input| input.time) + 0.6),
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 800.0))),
            ..Default::default()
        },
        |ui| app.show(ui),
    );
    output.textures_delta.clear();
    for _ in 0..2 {
        click_note_or_lane(app, ctx, point);
    }
    frame(app, ctx, vec![]);
}

#[test]
fn unit_power_controls_toggle_on_release_and_remain_visible_when_collapsed() {
    for color_theme in [settings::ColorTheme::Dark, settings::ColorTheme::Light] {
        for accent in [
            settings::AccentColor::DeepOrange,
            settings::AccentColor::Yellow,
        ] {
            for oscillator in [true, false] {
                let (mut app, ctx, layers) = layer_header_fixture();
                app.instrument_subview = crate::instrument_workspace::InstrumentSubview::Sources;
                if !oscillator {
                    app.set_instrument_subview(
                        crate::instrument_workspace::InstrumentSubview::Modulation,
                        &ctx,
                    );
                }
                let id = layers[0].id;
                app.set_settings(
                    &ctx,
                    settings::AppSettings {
                        theme: color_theme,
                        accent,
                        ..Default::default()
                    },
                );
                frame(&mut app, &ctx, vec![]);
                for collapsed in [false, true] {
                    if collapsed {
                        let bounds = &app.midi_editor.layer_bounds[&id];
                        let header = if oscillator {
                            bounds.oscillator_header
                        } else {
                            bounds.envelope_header
                        };
                        double_click_unit_header(&mut app, &ctx, unit_title_point(header));
                    }
                    app.dirty = false;
                    let before = app.session.project.tracks[0].instrument.clone().unwrap();
                    let bounds = &app.midi_editor.layer_bounds[&id];
                    let (header, power) = if oscillator {
                        (bounds.oscillator_header, bounds.oscillator_power)
                    } else {
                        (bounds.envelope_header, bounds.envelope_power)
                    };
                    assert!(header.contains_rect(power));
                    assert_eq!(power.center().x, header.center().x);
                    assert_eq!(power.center().y, header.top() + panels::HEADER_HEIGHT / 2.0);
                    let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
                    let circle = shapes
                        .iter()
                        .find_map(|shape| match &shape.shape {
                            egui::Shape::Circle(circle)
                                if circle.center == power.center()
                                    && (2.0 * circle.radius + circle.stroke.width
                                        - panels::UNIT_POWER_SIZE)
                                        .abs()
                                        < 0.01 =>
                            {
                                Some(circle)
                            }
                            _ => None,
                        })
                        .unwrap();
                    let on = if oscillator {
                        before.layers[0].oscillator_enabled
                    } else {
                        before.layers[0].envelopes[0].enabled
                    };
                    let fill = theme::unit_header_fill(&ctx, on);
                    assert_eq!(fill, theme::palette(&ctx).border);
                    assert!(shapes.iter().any(|shape| matches!(&shape.shape, egui::Shape::Rect(rect) if rect.rect == header && rect.fill == fill)));
                    let color = if on {
                        crate::transport_controls::RECORD_FILL
                    } else {
                        theme::palette(&ctx).secondary
                    };
                    if collapsed {
                        let panel = if oscillator {
                            app.midi_editor.layer_bounds[&id].oscillator_panel
                        } else {
                            app.midi_editor.layer_bounds[&id].envelope_panel
                        };
                        assert!(shapes.iter().any(|shape| matches!(&shape.shape,
                            egui::Shape::Rect(rect) if rect.rect == panel && rect.fill == theme::unit_separator(&ctx))));
                    }
                    let name = if oscillator {
                        "Oscillator"
                    } else {
                        "Envelope 1"
                    };
                    let title = shapes
                        .iter()
                        .find_map(|shape| match &shape.shape {
                            egui::Shape::Text(text)
                                if text.galley.text() == name
                                    && header.contains(text.visual_bounding_rect().center()) =>
                            {
                                Some(text)
                            }
                            _ => None,
                        })
                        .unwrap();
                    let component = if oscillator {
                        daw_core::InstrumentComponent::Oscillators
                    } else {
                        daw_core::InstrumentComponent::Envelope(before.layers[0].envelopes[0].id)
                    };
                    let expected_text = if app
                        .instrument_ui
                        .selected_components
                        .contains(&(id, component))
                    {
                        theme::palette(&ctx).text
                    } else {
                        theme::palette(&ctx).secondary
                    };
                    assert_eq!(title.fallback_color, expected_text);
                    assert_eq!(circle.stroke.color, color);
                    assert_eq!(
                        circle.fill,
                        if on {
                            color
                        } else {
                            egui::Color32::TRANSPARENT
                        }
                    );
                    let point = power.center();
                    frame(
                        &mut app,
                        &ctx,
                        vec![egui::Event::PointerMoved(point), button(point, true)],
                    );
                    assert_eq!(
                        app.session.project.tracks[0].instrument.as_ref().unwrap(),
                        &before
                    );
                    assert!(!app.dirty);
                    frame(&mut app, &ctx, vec![button(point, false)]);
                    let mut expected = before.clone();
                    if oscillator {
                        expected.layers[0].oscillator_enabled = !on;
                    } else {
                        expected.layers[0].envelopes[0].enabled = !on;
                    }
                    assert_eq!(
                        app.session.project.tracks[0].instrument.as_ref().unwrap(),
                        &expected
                    );
                    assert!(app.dirty);
                    let after = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
                    if on {
                        let cap = header;
                        assert!(after.iter().any(|shape| matches!(&shape.shape,
                            egui::Shape::Rect(rect) if rect.rect == cap && rect.fill == theme::unit_header_fill(&ctx, false))));
                        let title = after
                            .iter()
                            .find_map(|shape| match &shape.shape {
                                egui::Shape::Text(text)
                                    if text.galley.text() == name
                                        && header
                                            .contains(text.visual_bounding_rect().center()) =>
                                {
                                    Some(text)
                                }
                                _ => None,
                            })
                            .unwrap();
                        assert_eq!(
                            title.fallback_color,
                            if app
                                .instrument_ui
                                .selected_components
                                .contains(&(id, component))
                                || !oscillator
                            {
                                theme::palette(&ctx).text
                            } else {
                                theme::palette(&ctx).secondary
                            }
                        );
                    }
                    let bounds = &app.midi_editor.layer_bounds[&id];
                    let actual_header = if oscillator {
                        bounds.oscillator_header
                    } else {
                        bounds.envelope_header
                    };
                    assert_eq!(
                        actual_header, header,
                        "Power clicks must not collapse or expand"
                    );
                    // A second quick click remains a toggle, even when interpreted as a double-click.
                    click_note_or_lane(&mut app, &ctx, point);
                    frame(&mut app, &ctx, vec![]);
                    assert_eq!(
                        app.session.project.tracks[0].instrument.as_ref().unwrap(),
                        &before
                    );
                    let bounds = &app.midi_editor.layer_bounds[&id];
                    assert_eq!(
                        if oscillator {
                            bounds.oscillator_header
                        } else {
                            bounds.envelope_header
                        },
                        header
                    );
                    // Restore off for the collapsed presentation's hollow-circle check.
                    click_note_or_lane(&mut app, &ctx, point);
                    frame(&mut app, &ctx, vec![]);
                    let before = app.session.project.tracks[0].instrument.clone().unwrap();
                    app.dirty = false;
                    for enabled in [false, true] {
                        let mut output = ctx.run_ui(
                            egui::RawInput {
                                focused: !enabled,
                                screen_rect: Some(Rect::from_min_size(
                                    Pos2::ZERO,
                                    Vec2::new(1280.0, 800.0),
                                )),
                                events: vec![
                                    egui::Event::PointerMoved(point),
                                    button(point, true),
                                    button(point, false),
                                ],
                                ..Default::default()
                            },
                            |ui| {
                                ui.add_enabled_ui(enabled, |ui| app.show(ui));
                            },
                        );
                        output.textures_delta.clear();
                        assert_eq!(
                            app.session.project.tracks[0].instrument.as_ref().unwrap(),
                            &before
                        );
                        assert!(!app.dirty);
                    }
                    frame(&mut app, &ctx, vec![]);
                }
            }
        }
    }
}

#[test]
fn saved_unit_collapse_restores_in_a_fresh_ui_and_project_replacement_uses_its_own_state() {
    let (mut app, ctx, layers) = layer_header_fixture();
    app.instrument_subview = crate::instrument_workspace::InstrumentSubview::Sources;
    frame(&mut app, &ctx, vec![]);
    let expanded = app.session.project.clone();
    let track = expanded.tracks[0].id;
    let first = layers[0].id;
    let second = layers[1].id;
    let full_width = app.midi_editor.layer_bounds[&first]
        .oscillator_panel
        .width();
    let header = app.midi_editor.layer_bounds[&first].oscillator_header;
    double_click_unit_header(&mut app, &ctx, unit_title_point(header));
    app.set_instrument_subview(
        crate::instrument_workspace::InstrumentSubview::Modulation,
        &ctx,
    );
    frame(&mut app, &ctx, vec![]);
    let header = app.midi_editor.layer_bounds[&first].envelope_header;
    double_click_unit_header(&mut app, &ctx, unit_title_point(header));
    assert!(app.dirty);
    let saved = serde_json::to_vec(&app.session.project).unwrap();
    let mut reopened = DawUi {
        instrument_subview: crate::instrument_workspace::InstrumentSubview::Sources,
        ..Default::default()
    };
    reopened.session.project = serde_json::from_slice(&saved).unwrap();
    reopened.selected_track = Some(track);
    let fresh_ctx = context();
    reopened.set_view_mode(ViewMode::Instrument, &fresh_ctx);
    frame(&mut reopened, &fresh_ctx, vec![]);
    let collapsed_width = panels::UNIT_LEFT_HEADER_WIDTH;
    let bounds = &reopened.midi_editor.layer_bounds[&first];
    assert_eq!(bounds.oscillator_panel.width(), collapsed_width);
    assert!(bounds.oscillators.is_empty());
    assert!(
        bounds
            .envelope_stages
            .iter()
            .all(|rect| *rect == Rect::NOTHING)
    );
    assert!(
        reopened.midi_editor.layer_bounds[&second]
            .oscillator_panel
            .width()
            > collapsed_width
    );
    assert!(
        !reopened.dirty,
        "loading saved presentation must not dirty the project"
    );
    // The same IDs in the same UI context must still obey the replacement project.
    reopened.session.project = expanded;
    frame(&mut reopened, &fresh_ctx, vec![]);
    let bounds = &reopened.midi_editor.layer_bounds[&first];
    assert_eq!(bounds.oscillator_panel.width(), full_width);
    assert!(!bounds.oscillators.is_empty());
    assert!(!reopened.dirty);
}

#[test]
fn layer_mix_controls_stack_and_edit_only_their_layer() {
    for color_theme in [settings::ColorTheme::Dark, settings::ColorTheme::Light] {
        let (mut app, ctx, layers) = layer_header_fixture();
        app.set_instrument_subview(crate::instrument_workspace::InstrumentSubview::All, &ctx);
        app.set_settings(
            &ctx,
            settings::AppSettings {
                theme: color_theme,
                ..Default::default()
            },
        );
        let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
        let first = layers[0].id;
        let original_peer = layers[1].clone();
        let original_track = (
            app.session.project.tracks[0].gain_db,
            app.session.project.tracks[0].pan,
            app.session.project.tracks[0].muted,
            app.session.project.tracks[0].soloed,
        );
        let bounds = &app.midi_editor.layer_bounds[&first];
        assert_eq!(bounds.label.width(), panels::UNIT_STRIP_WIDTH);
        let card = daw_unit_ui::layout::unit_strip_rect(bounds.label);
        assert!(shapes.iter().any(|shape| matches!(&shape.shape,
            egui::Shape::Rect(rect) if rect.rect == card
                && rect.corner_radius == egui::CornerRadius::same(daw_unit_ui::layout::UNIT_STRIP_CORNER_RADIUS)
                && rect.fill == theme::palette(&ctx).panel
        )));
        let next =
            daw_unit_ui::layout::unit_strip_rect(app.midi_editor.layer_bounds[&layers[1].id].label);
        assert_eq!(
            next.left() - card.right(),
            daw_unit_ui::layout::UNIT_STRIP_GAP
        );
        let title_font = crate::fonts::semibold(panels::HEADER_FONT_SIZE);
        assert!(shapes.iter().any(|shape| matches!(&shape.shape,
            egui::Shape::Text(text) if text.galley.text() == "L1"
                && bounds.name.contains(text.visual_bounding_rect().center())
                && text.galley.job.sections.iter().all(|section| section.format.font_id == title_font)
        )));
        let [mute, solo, gain, pan] = bounds.mix_controls;
        assert_eq!(mute.size(), Vec2::splat(icons::COMPACT_BUTTON_SIZE));
        assert_eq!(solo.size(), mute.size());
        assert_eq!(mute.center().y, solo.center().y);
        assert!(bounds.mix_meter.bottom() < gain.top());
        assert!(gain.bottom() < pan.top());
        assert!(pan.bottom() < mute.top());
        assert_eq!(mute.y_range(), bounds.name.y_range());
        let gap = f32::from(theme::TOOLBAR_PADDING);
        assert_eq!(bounds.name.right() + gap, mute.left());
        let row_step = knobs::CHOICE_SIZE + gap;
        assert_eq!(pan.center().y - gain.center().y, row_step);
        assert_eq!(
            mute.center().y - pan.center().y,
            (knobs::CHOICE_SIZE + icons::COMPACT_BUTTON_SIZE) * 0.5 + gap
        );
        for label in ["0.0 dB", "−∞", "+12"] {
            assert!(
                shapes.iter().any(|shape| matches!(&shape.shape,
                    egui::Shape::Text(text) if text.galley.text() == label
                        && gain.contains(text.visual_bounding_rect().center())
                )),
                "missing Gain label {label}"
            );
        }
        let content = bounds
            .label
            .shrink(f32::from(daw_unit_ui::layout::PANEL_MARGIN));
        assert_eq!(bounds.mix_meter.x_range(), content.x_range());
        assert_eq!(bounds.mix_meter.top(), content.top());
        assert_eq!(bounds.name.bottom(), content.bottom());
        assert_eq!(solo.right(), content.right());
        assert_eq!(gain.center().x, bounds.label.center().x);
        assert_eq!(pan.center().x, bounds.label.center().x);
        assert!(bounds.mix_meter.width() > bounds.mix_meter.height());
        assert_eq!(bounds.collapse, Rect::NOTHING);
        assert_eq!(solo.left() - mute.right(), 1.0);
        for peer in &layers[1..] {
            let controls = app.midi_editor.layer_bounds[&peer.id].mix_controls;
            assert_eq!(controls[0].y_range(), mute.y_range());
            assert_eq!(controls[1].y_range(), solo.y_range());
        }
        assert_eq!(gain.size(), Vec2::splat(knobs::CHOICE_SIZE));
        assert_eq!(pan.size(), Vec2::splat(knobs::SIZE));
        let point = mute.center();
        app.dirty = false;
        frame(
            &mut app,
            &ctx,
            vec![egui::Event::PointerMoved(point), button(point, true)],
        );
        assert!(
            !app.session.project.tracks[0]
                .instrument
                .as_ref()
                .unwrap()
                .layers[0]
                .muted
        );
        assert!(!app.dirty);
        frame(&mut app, &ctx, vec![button(point, false)]);
        assert!(
            app.session.project.tracks[0]
                .instrument
                .as_ref()
                .unwrap()
                .layers[0]
                .muted
        );
        assert!(app.dirty);
        click_note_or_lane(&mut app, &ctx, solo.center());
        assert!(
            app.session.project.tracks[0]
                .instrument
                .as_ref()
                .unwrap()
                .layers[0]
                .soloed
        );
        click_note_or_lane(&mut app, &ctx, gain.center());
        frame(&mut app, &ctx, vec![layer_key(egui::Key::ArrowUp)]);
        assert!(
            app.session.project.tracks[0]
                .instrument
                .as_ref()
                .unwrap()
                .layers[0]
                .gain_db
                > 0.0
        );
        click_note_or_lane(&mut app, &ctx, pan.center());
        frame(&mut app, &ctx, vec![layer_key(egui::Key::ArrowRight)]);
        assert!(
            app.session.project.tracks[0]
                .instrument
                .as_ref()
                .unwrap()
                .layers[0]
                .pan
                > 0.0
        );
        let track = &app.session.project.tracks[0];
        assert_eq!(track.instrument.as_ref().unwrap().layers[1], original_peer);
        assert_eq!(
            (track.gain_db, track.pan, track.muted, track.soloed),
            original_track
        );
        assert!(app.error.is_none());
    }
}

#[test]
fn layer_labels_follow_positions_and_double_click_opens_the_numbered_tab() {
    let (mut app, ctx, mut layers) = layer_header_fixture();
    layers[0].macro_module.add();
    app.session.project.tracks[0]
        .instrument
        .as_mut()
        .unwrap()
        .layers
        .clone_from(&layers);
    app.set_instrument_subview(crate::instrument_workspace::InstrumentSubview::All, &ctx);
    frame(&mut app, &ctx, vec![]);
    let first = layers[0].id;
    let second = layers[1].id;
    let start = app.midi_editor.layer_bounds[&first].name.center();
    let end = Pos2::new(
        app.midi_editor.layer_bounds[&second].row.right() - 8.0,
        start.y,
    );
    frame(
        &mut app,
        &ctx,
        vec![egui::Event::PointerMoved(start), button(start, true)],
    );
    frame(
        &mut app,
        &ctx,
        vec![egui::Event::PointerMoved(end), button(end, false)],
    );
    let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
    let mut expected = layers;
    expected.swap(0, 1);
    assert_eq!(
        app.session.project.tracks[0]
            .instrument
            .as_ref()
            .unwrap()
            .layers,
        expected
    );
    for (index, layer) in expected.iter().enumerate() {
        let bounds = app.midi_editor.layer_bounds[&layer.id].name;
        let label = format!("L{}", index + 1);
        assert!(shapes.iter().any(|shape| matches!(&shape.shape,
            egui::Shape::Text(text) if text.galley.text() == label
                && bounds.contains(text.visual_bounding_rect().center())
        )));
        let tab = app.instrument_catalog_bounds.layer_tabs[&layer.id];
        assert!(shapes.iter().any(|shape| matches!(&shape.shape,
            egui::Shape::Text(text) if text.galley.text() == (index + 1).to_string()
                && tab.contains(text.visual_bounding_rect().center())
        )));
    }
    let instrument = app.session.project.tracks[0].instrument.as_ref();
    assert!(
        crate::modulation_panel::sources(instrument)
            .iter()
            .any(|source| source.id.layer == first && source.label == "Macros · Layer 2 · Macro 1")
    );
    let before = app.session.project.clone();
    app.dirty = false;
    let meter = app.midi_editor.layer_bounds[&first].mix_meter.center();
    double_click_unit_header(&mut app, &ctx, meter);
    assert_eq!(
        app.instrument_subview,
        crate::instrument_workspace::InstrumentSubview::All
    );
    let point = app.midi_editor.layer_bounds[&first].name.center();
    double_click_unit_header(&mut app, &ctx, point);
    assert_eq!(
        app.instrument_subview,
        crate::instrument_workspace::InstrumentSubview::Layer
    );
    assert_eq!(app.instrument_ui.layer_page, Some(first));
    assert_eq!(app.instrument_ui.selected_layer, Some(first));
    assert!(!app.instrument_ui.editing_name());
    assert_eq!(app.session.project, before);
    assert!(!app.dirty);
}
#[test]
pub(super) fn layer_headers_preview_and_commit_reorders_and_cancel_invalid_drops() {
    for area in ["icon", "name", "blank", "inset", "gutter", "body"] {
        for action in ["commit", "escape", "window", "outside", "same", "disabled"] {
            let (mut app, ctx, layers) = layer_header_fixture();
            app.effects_lane_open = false;
            frame(&mut app, &ctx, vec![]);
            app.dirty = false;
            let bounds = &app.midi_editor.layer_bounds[&layers[0].id];
            let start = match area {
                "icon" => bounds.icon.center(),
                "name" => bounds.name.center(),
                "blank" => Pos2::new(bounds.name.right() + 10.0, bounds.icon.center().y),
                "inset" => Pos2::new(bounds.label.left() + 2.0, bounds.icon.center().y),
                "gutter" => Pos2::new(bounds.label.right() - 2.0, bounds.label.bottom() - 10.0),
                _ => bounds.label.center(),
            };
            let end = if action == "same" {
                start + Vec2::new(8.0, 0.0)
            } else if action == "outside" {
                Pos2::new(start.x, 10.0)
            } else {
                Pos2::new(
                    start.x,
                    app.instrument_catalog_bounds.layer_viewport.bottom() - 2.0,
                )
            };
            frame(
                &mut app,
                &ctx,
                vec![egui::Event::PointerMoved(start), button(start, true)],
            );
            frame(&mut app, &ctx, vec![egui::Event::PointerMoved(end)]);
            if action != "same" && action != "outside" {
                for _ in 0..45 {
                    frame(&mut app, &ctx, vec![]);
                }
            }
            assert!(app.instrument_ui.dragging());
            assert!(!app.file_action_enabled(FileAction::Import));
            assert!(!app.view_switch_enabled());
            assert_eq!(
                app.session.project.tracks[0]
                    .instrument
                    .as_ref()
                    .unwrap()
                    .layers,
                layers
            );
            assert!(!app.dirty);
            match action {
                "escape" => frame(&mut app, &ctx, vec![layer_key(egui::Key::Escape)]),
                "window" | "disabled" => {
                    let mut output = ctx.run_ui(
                        egui::RawInput {
                            focused: action != "window",
                            screen_rect: Some(Rect::from_min_size(
                                Pos2::ZERO,
                                Vec2::new(1280.0, 800.0),
                            )),
                            ..Default::default()
                        },
                        |ui| {
                            ui.add_enabled_ui(action != "disabled", |ui| app.show(ui));
                        },
                    );
                    output.textures_delta.clear();
                }
                _ => (),
            }
            let release = if action == "commit" {
                let last_row = app.midi_editor.layer_bounds[&layers[2].id].row;
                let viewport = app.instrument_catalog_bounds.layer_viewport;
                Pos2::new(
                    end.x,
                    (last_row.bottom() - 6.0).min(viewport.bottom() - 2.0),
                )
            } else {
                end
            };
            frame(
                &mut app,
                &ctx,
                vec![egui::Event::PointerMoved(release), button(release, false)],
            );
            let expected = if action == "commit" {
                vec![layers[1].clone(), layers[2].clone(), layers[0].clone()]
            } else {
                layers
            };
            assert_eq!(
                app.session.project.tracks[0]
                    .instrument
                    .as_ref()
                    .unwrap()
                    .layers,
                expected,
                "{area}: {action}"
            );
            assert_eq!(app.dirty, action == "commit");
            assert!(!app.instrument_ui.dragging());
        }
    }
}

#[test]
fn layer_shift_selection_toggles_backgrounds_and_keeps_output_exclusive() {
    for theme in [settings::ColorTheme::Dark, settings::ColorTheme::Light] {
        let (mut app, ctx, _) = layer_header_fixture();
        app.set_instrument_subview(
            crate::instrument_workspace::InstrumentSubview::Effects,
            &ctx,
        );
        frame(&mut app, &ctx, vec![]);
        let i = app.session.project.tracks[0].instrument.as_mut().unwrap();
        for l in &mut i.layers {
            l.collapsed = true;
        }
        let ids: Vec<_> = i.layers.iter().map(|l| l.id).collect();
        app.set_settings(
            &ctx,
            settings::AppSettings {
                theme,
                ..Default::default()
            },
        );
        frame(&mut app, &ctx, vec![]);
        app.dirty = false;
        for (index, shift) in [(2, false), (0, true)] {
            let p = app.midi_editor.layer_bounds[&ids[index]].icon.center();
            super::instrument_catalog::click(&mut app, &ctx, p, shift);
        }
        assert_eq!(
            app.instrument_ui.selected_layers,
            HashSet::from([ids[0], ids[2]])
        );
        let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
        for id in [ids[0], ids[2]] {
            let label = app.midi_editor.layer_bounds[&id].label;
            assert!(!shapes.iter().any(|shape| matches!(&shape.shape, egui::Shape::Rect(rect) if rect.rect == label && rect.stroke == theme::selection_outline(&ctx))));
            assert!(shapes.iter().any(|shape| matches!(&shape.shape, egui::Shape::Rect(rect) if rect.rect == label && rect.fill == theme::selected_track_header_background(&ctx))));
        }
        // Repeated Shift-clicks on a name toggle membership without starting Rename.
        for count in [3, 2] {
            let p = app.midi_editor.layer_bounds[&ids[1]].name.center();
            super::instrument_catalog::click(&mut app, &ctx, p, true);
            assert_eq!(app.instrument_ui.selected_layers.len(), count);
            assert!(!app.instrument_ui.editing_name());
        }
        // Shift is also used by controls; it must not toggle layer selection there.
        let p = app.midi_editor.layer_bounds[&ids[0]].mix_controls[2].center();
        super::instrument_catalog::click(&mut app, &ctx, p, true);
        assert_eq!(app.instrument_ui.selected_layers.len(), 2);
        // Toggling the final member off remains empty on later frames.
        for index in [0, 2] {
            let p = app.midi_editor.layer_bounds[&ids[index]].icon.center();
            super::instrument_catalog::click(&mut app, &ctx, p, true);
        }
        assert!(app.instrument_ui.selected_layers.is_empty());
        assert_eq!(app.instrument_ui.selected_layer, None);
        app.set_instrument_subview(
            crate::instrument_workspace::InstrumentSubview::Modulation,
            &ctx,
        );
        frame_sized(&mut app, &ctx, vec![], Vec2::new(1280.0, 1400.0));
        let output = app.instrument_ui.macro_bounds.left_padding().center();
        super::instrument_catalog::click(&mut app, &ctx, output, true);
        let bus = app.session.project.tracks[0]
            .instrument
            .as_ref()
            .unwrap()
            .main
            .id;
        assert_eq!(app.instrument_ui.selected_layers, HashSet::from([bus]));
        app.set_instrument_subview(
            crate::instrument_workspace::InstrumentSubview::Effects,
            &ctx,
        );
        frame(&mut app, &ctx, vec![]);
        let p = app.midi_editor.layer_bounds[&ids[1]].icon.center();
        super::instrument_catalog::click(&mut app, &ctx, p, true);
        assert_eq!(app.instrument_ui.selected_layers, HashSet::from([ids[1]]));
        assert!(!app.dirty);
        // A different track has an independent initial target.
        let other = app.session.project.add_midi_track().unwrap();
        app.select_track(other, false);
        frame(&mut app, &ctx, vec![]);
        assert!(
            ids.iter()
                .all(|id| !app.instrument_ui.selected_layers.contains(id))
        );
    }
}

#[test]
fn selected_layer_groups_move_copy_cancel_and_undo_in_saved_order() {
    for group in [[0, 1], [0, 2]] {
        for action in [
            "move",
            "copy",
            "same",
            "escape",
            "outside",
            "unselected",
            "fast",
        ] {
            let (mut app, ctx, _) = layer_header_fixture();
            app.set_instrument_subview(
                crate::instrument_workspace::InstrumentSubview::Effects,
                &ctx,
            );
            frame(&mut app, &ctx, vec![]);
            let i = app.session.project.tracks[0].instrument.as_mut().unwrap();
            for l in &mut i.layers {
                l.collapsed = true;
                l.macro_module.add();
                l.effects.push(daw_core::EffectInstance::limiter());
            }
            let ids: Vec<_> = i.layers.iter().map(|l| l.id).collect();
            frame(&mut app, &ctx, vec![]);
            // Reverse click order must not determine processing or insertion order.
            for (index, shift) in [(group[1], false), (group[0], true)] {
                let p = app.midi_editor.layer_bounds[&ids[index]].icon.center();
                super::instrument_catalog::click(&mut app, &ctx, p, shift);
            }
            app.history = None;
            app.ensure_history();
            app.dirty = false;
            let original = app.session.project.clone();
            let anchor = if action == "unselected" {
                (0..3).find(|n| !group.contains(n)).unwrap()
            } else {
                group[1]
            };
            let start = app.midi_editor.layer_bounds[&ids[anchor]].icon.center();
            let end = match action {
                "same" => {
                    if group == [0, 1] {
                        start + Vec2::new(8.0, 0.0)
                    } else {
                        Pos2::new(
                            start.x,
                            app.midi_editor.layer_bounds[&ids[1]].row.bottom() - 8.0,
                        )
                    }
                }
                "outside" => Pos2::new(start.x, 5.0),
                "move" => Pos2::new(
                    start.x,
                    app.midi_editor.layer_bounds[&ids[2]].row.bottom() - 8.0,
                ),
                _ => Pos2::new(
                    start.x,
                    app.midi_editor.layer_bounds[&ids[0]].row.top() + 8.0,
                ),
            };
            frame(
                &mut app,
                &ctx,
                vec![egui::Event::PointerMoved(start), button(start, true)],
            );
            if action != "fast" {
                frame(&mut app, &ctx, vec![egui::Event::PointerMoved(end)]);
                assert_eq!(app.session.project.tracks, original.tracks);
                assert!(!app.dirty);
                if action == "escape" {
                    frame(&mut app, &ctx, vec![layer_key(egui::Key::Escape)]);
                }
            }
            let copy = action == "copy" || action == "fast";
            let modifiers = if copy {
                layer_copy_modifiers()
            } else {
                Default::default()
            };
            frame(
                &mut app,
                &ctx,
                vec![
                    egui::Event::PointerMoved(end),
                    egui::Event::ModifiersChanged(modifiers),
                    egui::Event::PointerButton {
                        pos: end,
                        pressed: false,
                        button: egui::PointerButton::Primary,
                        modifiers,
                    },
                ],
            );
            assert!(app.error.is_none(), "{group:?} {action}: {:?}", app.error);
            let current = app.session.project.tracks[0].instrument.as_ref().unwrap();
            let before = original.tracks[0].instrument.as_ref().unwrap();
            if copy {
                assert_eq!(current.layers.len(), 5);
                for (copy, index) in current.layers[..2].iter().zip(group) {
                    assert_ne!(copy.id, ids[index]);
                    assert_eq!(copy.name, before.layers[index].name);
                    assert_eq!(copy.effects[0].unit, before.layers[index].effects[0].unit);
                    assert_ne!(copy.effects[0].id, before.layers[index].effects[0].id);
                }
                assert_eq!(current.layers[2..], before.layers);
                assert_eq!(
                    app.instrument_ui.selected_layers,
                    current.layers[..2].iter().map(|l| l.id).collect()
                );
                assert_eq!(app.instrument_ui.selected_layer, Some(current.layers[1].id));
            } else if action == "move" || action == "unselected" {
                let moving = if action == "unselected" {
                    vec![anchor]
                } else {
                    group.to_vec()
                };
                let order: Vec<_> = if action == "move" {
                    (0..3)
                        .filter(|n| !moving.contains(n))
                        .chain(moving.iter().copied())
                        .collect()
                } else {
                    moving
                        .iter()
                        .copied()
                        .chain((0..3).filter(|n| !moving.contains(n)))
                        .collect()
                };
                let expected: Vec<_> = order
                    .into_iter()
                    .map(|n| before.layers[n].clone())
                    .collect();
                assert_eq!(current.layers, expected);
                assert_eq!(
                    app.instrument_ui.selected_layers,
                    moving.iter().map(|n| ids[*n]).collect()
                );
            } else if action == "same" && group == [0, 2] {
                // Closing a gap between selected members is a real group reorder.
                assert_eq!(
                    current.layers.iter().map(|l| l.id).collect::<Vec<_>>(),
                    vec![ids[1], ids[0], ids[2]]
                );
            } else {
                assert_eq!(current, before, "{group:?} {action}");
                assert!(!app.dirty, "{group:?} {action}");
            }
            app.session.project.validate().unwrap();
            assert!(!app.instrument_ui.dragging());
            if app.dirty {
                let changed = app.session.project.tracks.clone();
                app.perform_history_action(crate::HistoryAction::Undo, &ctx);
                assert_eq!(app.session.project.tracks, original.tracks);
                app.perform_history_action(crate::HistoryAction::Redo, &ctx);
                assert_eq!(app.session.project.tracks, changed);
            }
        }
    }
}

fn layer_copy_modifiers() -> egui::Modifiers {
    egui::Modifiers {
        alt: cfg!(target_os = "macos"),
        ctrl: !cfg!(target_os = "macos"),
        ..Default::default()
    }
}

#[test]
fn layer_drag_duplicates_on_release_and_preserves_the_complete_original() {
    for theme in [settings::ColorTheme::Dark, settings::ColorTheme::Light] {
        for compact in [false, true] {
            for area in ["icon", "name", "blank"] {
                for fast in [false, true] {
                    let (mut app, ctx, _) = layer_header_fixture();
                    let i = app.session.project.tracks[0].instrument.as_mut().unwrap();
                    for l in &mut i.layers {
                        l.collapsed = true;
                    }
                    i.layers[0].collapsed = compact;
                    i.layers[0].macro_module.add();
                    i.layers[0].effects = vec![daw_core::EffectInstance::limiter()];
                    app.set_settings(
                        &ctx,
                        settings::AppSettings {
                            theme,
                            ..Default::default()
                        },
                    );
                    frame(&mut app, &ctx, vec![]);
                    app.history = None;
                    app.ensure_history();
                    let original = app.session.project.clone();
                    let i = original.tracks[0].instrument.as_ref().unwrap();
                    let bounds = &app.midi_editor.layer_bounds[&i.layers[0].id];
                    let start = match area {
                        "icon" => bounds.icon.center(),
                        "name" => bounds.name.center(),
                        _ => Pos2::new(bounds.name.right() + 10.0, bounds.icon.center().y),
                    };
                    let last = app.midi_editor.layer_bounds[&i.layers[2].id].row;
                    let end = Pos2::new(start.x, last.top() + 8.0);
                    frame(
                        &mut app,
                        &ctx,
                        vec![egui::Event::PointerMoved(start), button(start, true)],
                    );
                    if !fast {
                        frame(&mut app, &ctx, vec![egui::Event::PointerMoved(end)]);
                        assert!(app.instrument_ui.dragging());
                        assert_eq!(app.session.project.tracks, original.tracks);
                        assert!(!app.dirty);
                    }
                    let modifiers = layer_copy_modifiers();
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
                    assert!(app.error.is_none(), "{:?}", app.error);
                    assert!(!app.instrument_ui.dragging());
                    let current = app.session.project.tracks[0].instrument.as_ref().unwrap();
                    assert_eq!(current.layers.len(), 4, "{area} {compact} {fast}");
                    assert_eq!(current.layers[0], i.layers[0]);
                    assert_eq!(current.layers[1], i.layers[1]);
                    assert_eq!(current.layers[3], i.layers[2]);
                    assert_eq!(current.main, i.main);
                    let copy = &current.layers[2];
                    assert_ne!(copy.id, i.layers[0].id);
                    assert_eq!(copy.name, i.layers[0].name);
                    assert_eq!(copy.collapsed, compact);
                    assert_eq!(copy.effects[0].unit, i.layers[0].effects[0].unit);
                    assert_ne!(copy.effects[0].id, i.layers[0].effects[0].id);
                    assert_ne!(copy.oscillators[0].id, i.layers[0].oscillators[0].id);
                    assert_ne!(
                        copy.macro_module.controls[0].id,
                        i.layers[0].macro_module.controls[0].id
                    );
                    assert_eq!(app.instrument_ui.selected_layer, Some(copy.id));
                    assert_eq!(
                        app.session.project.tracks[0].clips,
                        original.tracks[0].clips
                    );
                    assert!(app.dirty);
                    app.session.project.validate().unwrap();
                    app.perform_history_action(crate::HistoryAction::Undo, &ctx);
                    assert_eq!(app.session.project.tracks, original.tracks);
                    app.perform_history_action(crate::HistoryAction::Redo, &ctx);
                    assert_eq!(
                        app.session.project.tracks[0]
                            .instrument
                            .as_ref()
                            .unwrap()
                            .layers
                            .len(),
                        4
                    );
                }
            }
        }
    }
}

#[test]
fn layer_copy_modifier_can_be_released_and_invalid_drops_do_not_copy() {
    for action in [
        "move", "escape", "outside", "same", "changed", "disabled", "focus",
    ] {
        let (mut app, ctx, _) = layer_header_fixture();
        app.set_instrument_subview(
            crate::instrument_workspace::InstrumentSubview::Effects,
            &ctx,
        );
        frame(&mut app, &ctx, vec![]);
        for l in &mut app.session.project.tracks[0]
            .instrument
            .as_mut()
            .unwrap()
            .layers
        {
            l.collapsed = true;
        }
        frame(&mut app, &ctx, vec![]);
        let original = app.session.project.tracks[0].instrument.clone().unwrap();
        let bounds = &app.midi_editor.layer_bounds[&original.layers[0].id];
        let start = bounds.icon.center();
        let end = match action {
            "outside" => Pos2::new(start.x, 5.0),
            "same" => start + Vec2::new(8.0, 0.0),
            _ => Pos2::new(
                start.x,
                app.midi_editor.layer_bounds[&original.layers[2].id]
                    .row
                    .top()
                    + 8.0,
            ),
        };
        let modifiers = layer_copy_modifiers();
        frame(
            &mut app,
            &ctx,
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
        frame(&mut app, &ctx, vec![egui::Event::PointerMoved(end)]);
        if action == "changed" {
            app.session.project.tracks[0]
                .instrument
                .as_mut()
                .unwrap()
                .layers
                .swap(1, 2);
        }
        let mut events = vec![];
        if action == "escape" {
            events.push(layer_key(egui::Key::Escape));
        }
        let release_modifiers = if action == "move" {
            Default::default()
        } else {
            modifiers
        };
        events.push(egui::Event::ModifiersChanged(release_modifiers));
        events.push(egui::Event::PointerButton {
            pos: end,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: release_modifiers,
        });
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 800.0))),
                focused: action != "focus",
                events,
                ..Default::default()
            },
            |ui| {
                ui.add_enabled_ui(action != "disabled", |ui| app.show(ui));
            },
        );
        output.textures_delta.clear();
        assert!(app.error.is_none(), "{action}");
        let layers = &app.session.project.tracks[0]
            .instrument
            .as_ref()
            .unwrap()
            .layers;
        let mut expected = original.layers;
        if action == "move" {
            expected.swap(0, 1);
        }
        if action == "changed" {
            expected.swap(1, 2);
        }
        if action == "same" {
            assert_eq!(layers.len(), 4);
            assert_ne!(layers[0].id, expected[0].id);
            assert_eq!(&layers[1..], &expected);
        } else {
            assert_eq!(layers, &expected, "{action}");
        }
        assert_eq!(app.dirty, matches!(action, "move" | "same"), "{action}");
        assert!(!app.instrument_ui.dragging());
    }
}

#[test]
fn layer_control_drags_do_not_reorder_layers() {
    for control in 0..5 {
        let (mut app, ctx, layers) = layer_header_fixture();
        let id = layers[0].id;
        let start = if control == 4 {
            app.midi_editor.layer_bounds[&id].collapse.center()
        } else {
            app.midi_editor.layer_bounds[&id].mix_controls[control].center()
        };
        let end = start + Vec2::new(0.0, -20.0);
        frame(
            &mut app,
            &ctx,
            vec![egui::Event::PointerMoved(start), button(start, true)],
        );
        frame(&mut app, &ctx, vec![egui::Event::PointerMoved(end)]);
        assert!(!app.instrument_ui.dragging(), "control {control}");
        frame(&mut app, &ctx, vec![button(end, false)]);
        assert!(!app.instrument_ui.dragging(), "control {control}");
        let current = &app.session.project.tracks[0]
            .instrument
            .as_ref()
            .unwrap()
            .layers;
        assert_eq!(
            current.iter().map(|layer| layer.id).collect::<Vec<_>>(),
            layers.iter().map(|layer| layer.id).collect::<Vec<_>>()
        );
        assert_eq!(current[1..], layers[1..]);
        if control == 2 {
            assert!(current[0].gain_db > layers[0].gain_db);
        } else if control == 3 {
            assert!(current[0].pan > layers[0].pan);
        }
        assert_eq!(current[0].collapsed, layers[0].collapsed);
    }
}

#[test]
fn dragging_layers_scrolls_the_rows_while_the_instrument_header_stays_fixed() {
    let (mut app, ctx, mut layers) = layer_header_fixture();
    for number in 4..=12 {
        let mut layer = daw_core::InstrumentLayerSettings {
            name: format!("Layer {number}"),
            ..Default::default()
        };
        layer.oscillators.push(Default::default());
        layers.push(layer);
    }
    app.session.project.tracks[0]
        .instrument
        .as_mut()
        .unwrap()
        .layers = layers.clone();
    app.dirty = false;
    let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
    let viewport = shapes
        .iter()
        .find(|s| matches!(&s.shape, egui::Shape::Text(t) if t.galley.text() == "Layer 1" && t.pos.y >= app.midi_editor.layer_bounds[&layers[0].id].row.top()))
        .unwrap()
        .clip_rect;
    let header = app.midi_editor.instrument_header_bounds;
    let first_top = app.midi_editor.layer_bounds[&layers[0].id].row.top();
    let bounds = &app.midi_editor.layer_bounds[&layers[0].id];
    let start = Pos2::new(bounds.name.right() + 10.0, bounds.icon.center().y);
    let end = Pos2::new(start.x, viewport.bottom() - 2.0);
    frame(
        &mut app,
        &ctx,
        vec![egui::Event::PointerMoved(start), button(start, true)],
    );
    frame(&mut app, &ctx, vec![egui::Event::PointerMoved(end)]);
    for _ in 0..25 {
        frame(&mut app, &ctx, vec![]);
    }
    assert!(app.midi_editor.layer_bounds[&layers[0].id].row.top() < first_top - 10.0);
    assert_eq!(app.midi_editor.instrument_header_bounds, header);
    assert_eq!(
        app.session.project.tracks[0]
            .instrument
            .as_ref()
            .unwrap()
            .layers,
        layers
    );
    frame(&mut app, &ctx, vec![layer_key(egui::Key::Escape)]);
    frame(&mut app, &ctx, vec![button(end, false)]);
    assert!(!app.dirty);
    assert!(!app.instrument_ui.dragging());
}

#[test]
fn instrument_rows_stay_blank_until_components_are_added_from_the_catalog() {
    for color_theme in [settings::ColorTheme::Dark, settings::ColorTheme::Light] {
        let mut app = DawUi {
            effects_lane_open: false,
            instrument_subview: crate::instrument_workspace::InstrumentSubview::Layer,
            ..Default::default()
        };
        let track = app.session.project.add_midi_track().unwrap();
        let layer = &mut app
            .session
            .project
            .instrument_settings_mut(track)
            .unwrap()
            .layers[0];
        layer.oscillators.clear();
        layer.amplitude = Default::default();
        app.selected_track = Some(track);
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
        for text in ["Layer", "1"] {
            assert!(shapes.iter().any(|s| matches!(&s.shape,
                egui::Shape::Text(t) if t.galley.text() == text)));
        }
        for text in [
            "No source",
            "No envelope",
            "Add source",
            "Add envelope",
            "Generate sound with an oscillator.",
            "Shape this layer’s volume over time.",
        ] {
            assert!(!shapes.iter().any(|s| matches!(&s.shape,
                egui::Shape::Text(t) if t.galley.text() == text)));
        }
        let first = app.session.project.tracks[0]
            .instrument
            .as_ref()
            .unwrap()
            .layers[0]
            .id;
        let bounds = &app.midi_editor.layer_bounds[&first];
        assert_eq!(bounds.label.left(), bounds.row.left());
        assert_eq!(bounds.row.height(), panels::unit_height(false));
        assert_eq!(bounds.oscillator_panel, Rect::NOTHING);
        assert_eq!(bounds.envelope_panel, Rect::NOTHING);
        assert_eq!(app.midi_editor.add_oscillator_bounds, Rect::NOTHING);
        assert!(bounds.oscillators.is_empty());
        assert!(bounds.envelope_stages.iter().all(|r| *r == Rect::NOTHING));
        assert!(app.instrument_catalog_bounds.layer_add_tab.is_positive());
        let blank = Rect::from_min_max(
            Pos2::new(bounds.label.right(), bounds.row.top()),
            Pos2::new(
                app.instrument_catalog_bounds.layer_viewport.right(),
                bounds.row.bottom(),
            ),
        )
        .shrink(2.0);
        assert!(!shapes.iter().any(|s| matches!(&s.shape,
            egui::Shape::Rect(r) if r.rect.intersects(blank) && r.fill == theme::palette(&ctx).panel)),
            "Empty layer bodies retain the workspace background");
        assert!(!shapes.iter().any(|s| matches!(&s.shape,
            egui::Shape::LineSegment { points, .. } if blank.contains(points[0]) && blank.contains(points[1]))),
            "Empty layer bodies have no card outlines");
        let before = app.session.project.tracks[0].instrument.clone();
        click_note_or_lane(&mut app, &ctx, blank.center());
        assert_eq!(app.session.project.tracks[0].instrument, before);
        assert!(!app.dirty);
        super::instrument_catalog::add_component(&mut app, &ctx, first, 0);
        let owner = app.session.project.tracks[0]
            .instrument
            .as_ref()
            .unwrap()
            .envelope_lane
            .id;
        super::instrument_catalog::add_component(&mut app, &ctx, owner, 1);
        assert!(
            app.session.project.tracks[0]
                .instrument
                .as_ref()
                .unwrap()
                .envelope_lane
                .envelopes[0]
                .present
        );
        assert_eq!(
            app.instrument_ui.modulation_lane_bounds[&owner]
                .envelopes
                .len(),
            1
        );
        app.set_instrument_subview(
            crate::instrument_workspace::InstrumentSubview::Sources,
            &ctx,
        );
        frame(&mut app, &ctx, vec![]);
        assert_eq!(app.midi_editor.layer_bounds[&first].oscillators.len(), 1);
        let add = app.midi_editor.add_layer_bounds.center();
        click_note_or_lane(&mut app, &ctx, add);
        frame(&mut app, &ctx, vec![]);
        let layers = &app.session.project.tracks[0]
            .instrument
            .as_ref()
            .unwrap()
            .layers;
        assert_eq!(layers.len(), 2);
        assert_eq!(layers[0].id, first);
        let second = layers[1].id;
        assert_ne!(first, second);
        assert!(!layers[1].envelopes[0].present);
        assert!(layers[1].oscillators.is_empty());
        assert!(
            (app.midi_editor.layer_bounds[&first].row.bottom()
                - app.midi_editor.layer_bounds[&second].row.top()
                - 1.0)
                .abs()
                < 0.01
        );
        super::instrument_catalog::add_component(&mut app, &ctx, second, 0);
        let layers = &app.session.project.tracks[0]
            .instrument
            .as_ref()
            .unwrap()
            .layers;
        assert_eq!(layers[0].oscillators.len(), 1);
        assert_eq!(layers[1].oscillators.len(), 1);
        assert!(!layers[1].envelopes[0].present);
        let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
        assert!(!shapes.iter().any(|s| matches!(&s.shape,
            egui::Shape::Text(t) if t.galley.text() == "Add source")));
        let pitch = app.midi_editor.oscillator_controls[0][1].center();
        click_note_or_lane(&mut app, &ctx, pitch);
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
        let layers = &app.session.project.tracks[0]
            .instrument
            .as_ref()
            .unwrap()
            .layers;
        assert_eq!(layers[0].oscillators[0].transpose, 0);
        assert_eq!(layers[1].oscillators[0].transpose, 1);
    }
}

fn open_layer_menu(
    app: &mut DawUi,
    ctx: &egui::Context,
    layer: Id,
) -> Vec<egui::epaint::ClippedShape> {
    let point = app.midi_editor.layer_bounds[&layer].label.center();
    for pressed in [true, false] {
        frame(
            app,
            ctx,
            vec![
                egui::Event::PointerMoved(point),
                egui::Event::PointerButton {
                    pos: point,
                    button: egui::PointerButton::Secondary,
                    pressed,
                    modifiers: Default::default(),
                },
            ],
        );
    }
    frame_shapes(app, ctx, vec![], Vec2::new(1280.0, 800.0))
}

#[test]
fn layer_context_menu_orders_actions_and_duplicates_on_release() {
    for collapsed in [false, true] {
        let (mut app, ctx, layers) = layer_header_fixture();
        app.session.project.tracks[0]
            .instrument
            .as_mut()
            .unwrap()
            .layers[1]
            .collapsed = collapsed;
        frame(&mut app, &ctx, vec![]);
        app.history = None;
        app.ensure_history();
        let original = app.session.project.clone();
        let shapes = open_layer_menu(&mut app, &ctx, layers[1].id);
        let items: Vec<_> = ["Duplicate layer", "Delete layer"]
            .into_iter()
            .map(|label| {
                shapes
                    .iter()
                    .find_map(|shape| match &shape.shape {
                        egui::Shape::Text(t) if t.galley.text() == label => {
                            Some(t.pos + t.galley.size() * 0.5)
                        }
                        _ => None,
                    })
                    .expect("layer menu item")
            })
            .collect();
        assert!(items[0].y < items[1].y);
        assert!(!shapes.iter().any(|shape| matches!(&shape.shape,
            egui::Shape::Text(text) if text.galley.text() == "Rename layer"
        )));
        assert!(shapes.iter().any(|shape| matches!(&shape.shape,
                egui::Shape::LineSegment { points, .. } if points[0].y == points[1].y
                    && points[0].y > items[0].y && points[0].y < items[1].y)));
        assert_eq!(app.session.project, original);
        assert!(!app.dirty);
        let point = items[0];
        frame(
            &mut app,
            &ctx,
            vec![egui::Event::PointerMoved(point), button(point, true)],
        );
        assert_eq!(app.session.project, original);
        frame(&mut app, &ctx, vec![button(point, false)]);
        assert!(!egui::Popup::is_any_open(&ctx));
        let actual = &app.session.project.tracks[0]
            .instrument
            .as_ref()
            .unwrap()
            .layers;
        let before = &original.tracks[0].instrument.as_ref().unwrap().layers;
        assert_eq!(actual.len(), 4);
        assert_eq!(&actual[..2], &before[..2]);
        assert_eq!(actual[3], before[2]);
        assert_ne!(actual[2].id, before[1].id);
        assert_ne!(actual[2].oscillators[0].id, before[1].oscillators[0].id);
        assert_eq!(actual[2].name, before[1].name);
        assert_eq!(
            actual[2].oscillators[0].transpose,
            before[1].oscillators[0].transpose
        );
        assert_eq!(app.instrument_ui.selected_layer, Some(actual[2].id));
        assert!(app.dirty);
        app.perform_history_action(HistoryAction::Undo, &ctx);
        assert_eq!(app.session.project, original);
    }
}

#[test]
pub(super) fn instrument_track_rename_shortcut_uses_native_and_keyboard_dispatch() {
    for native in [false, true] {
        let (mut app, ctx, layers) = layer_header_fixture();
        app.instrument_ui.select_layer(layers[1].id);
        let original = app.session.project.clone();
        if native {
            app.perform_track_action(TrackAction::Rename, &ctx);
        } else {
            frame(
                &mut app,
                &ctx,
                vec![egui::Event::Key {
                    key: egui::Key::R,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::COMMAND,
                }],
            );
        }
        assert_eq!(
            app.track_name_edit.as_ref().map(|edit| edit.track),
            Some(original.tracks[0].id)
        );
        assert!(!app.instrument_ui.editing_name());
        assert_eq!(app.session.project, original);
    }
}

#[test]
fn instrument_command_delete_targets_track_with_selected_layers() {
    for native in [false, true] {
        let (mut app, ctx, layers) = layer_header_fixture();
        app.instrument_ui.select_layer(layers[1].id);
        let before = app.session.project.clone();
        if native {
            app.perform_track_action(TrackAction::Delete, &ctx);
        } else {
            frame(
                &mut app,
                &ctx,
                vec![egui::Event::Key {
                    key: egui::Key::Backspace,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::COMMAND,
                }],
            );
        }
        assert!(app.session.project.tracks.is_empty());
        app.perform_history_action(HistoryAction::Undo, &ctx);
        assert_eq!(app.session.project, before);
    }
}

#[test]
fn layer_menu_dismissal_and_rename_shortcut_guards_preserve_the_project() {
    for blocked in ["dismiss", "repeat", "shift", "job", "focus"] {
        let (mut app, ctx, layers) = layer_header_fixture();
        app.instrument_ui.select_layer(layers[1].id);
        let original = app.session.project.clone();
        let (_sender, receiver) = mpsc::channel();
        if blocked == "dismiss" {
            open_layer_menu(&mut app, &ctx, layers[1].id);
            frame(&mut app, &ctx, vec![layer_key(egui::Key::Escape)]);
            assert!(!egui::Popup::is_any_open(&ctx));
        } else {
            if blocked == "job" {
                app.job = Some(receiver);
            }
            if blocked == "repeat" {
                frame(&mut app, &ctx, vec![layer_key(egui::Key::R)]);
            }
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 800.0))),
                focused: blocked != "focus",
                events: vec![egui::Event::Key {
                    key: egui::Key::R,
                    physical_key: None,
                    pressed: true,
                    repeat: blocked == "repeat",
                    modifiers: if blocked == "shift" {
                        egui::Modifiers::COMMAND | egui::Modifiers::SHIFT
                    } else {
                        egui::Modifiers::COMMAND
                    },
                }],
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| app.show(ui));
            output.textures_delta.clear();
            assert!(!app.instrument_ui.editing_name(), "{blocked}");
        }
        assert!(app.track_name_edit.is_none());
        assert_eq!(app.session.project, original);
        assert!(!app.dirty);
    }
}

#[test]
pub(super) fn layer_and_envelope_removal_keep_other_layers_and_guard_the_last_layer() {
    fn menu(app: &mut DawUi, ctx: &egui::Context, point: Pos2, text: &str) -> Pos2 {
        for pressed in [true, false] {
            frame(
                app,
                ctx,
                vec![
                    egui::Event::PointerMoved(point),
                    egui::Event::PointerButton {
                        pos: point,
                        button: egui::PointerButton::Secondary,
                        pressed,
                        modifiers: Default::default(),
                    },
                ],
            );
        }
        frame_shapes(app, ctx, vec![], Vec2::new(1280.0, 800.0))
            .iter()
            .find_map(|s| match &s.shape {
                egui::Shape::Text(t) if t.galley.text() == text => {
                    Some(t.pos + t.galley.size() * 0.5)
                }
                _ => None,
            })
            .expect("context menu item")
    }
    for collapsed in [false, true] {
        let (mut app, _, _, _) = fixture();
        app.effects_lane_open = false;
        let settings = app.session.project.tracks[0].instrument.as_mut().unwrap();
        compact_instrument_buses(settings);
        settings.layers[0].envelopes[0].settings.attack.time_ms = 75.0;
        settings
            .layers
            .push(daw_core::InstrumentLayerSettings::default());
        let first = settings.layers[0].id;
        let second = settings.layers[1].id;
        let ctx = context();
        app.set_view_mode(ViewMode::Instrument, &ctx);
        frame(&mut app, &ctx, vec![]);
        app.set_instrument_subview(
            crate::instrument_workspace::InstrumentSubview::Modulation,
            &ctx,
        );
        frame(&mut app, &ctx, vec![]);
        let header = unit_title_point(app.midi_editor.layer_bounds[&first].envelope_header);
        let header = if collapsed {
            double_click_unit_header(&mut app, &ctx, header);
            app.midi_editor.layer_bounds[&first]
                .envelope_header
                .center()
        } else {
            header
        };
        let remove = menu(&mut app, &ctx, header, "Remove");
        let before = app.session.project.tracks[0].instrument.clone().unwrap();
        frame(
            &mut app,
            &ctx,
            vec![egui::Event::PointerMoved(remove), button(remove, true)],
        );
        assert_eq!(
            app.session.project.tracks[0].instrument.as_ref(),
            Some(&before)
        );
        frame(&mut app, &ctx, vec![button(remove, false)]);
        frame(&mut app, &ctx, vec![]);
        let layers = &app.session.project.tracks[0]
            .instrument
            .as_ref()
            .unwrap()
            .layers;
        assert!(!layers[0].envelopes[0].present);
        assert_eq!(layers[0].envelopes[0].settings.attack.time_ms, 75.0);
        assert_eq!(layers[1], before.layers[1]);
        app.session.project.tracks[0].collect_modulation_lanes();
        let owner = app.session.project.tracks[0]
            .instrument
            .as_ref()
            .unwrap()
            .envelope_lane
            .id;
        frame(&mut app, &ctx, vec![]);
        super::instrument_catalog::add_component(&mut app, &ctx, owner, 1);
        let mut before = before;
        before.collect_modulation_lanes();
        assert_eq!(
            app.session.project.tracks[0].instrument.as_ref(),
            Some(&before)
        );
        app.set_instrument_subview(
            crate::instrument_workspace::InstrumentSubview::Sources,
            &ctx,
        );
        frame(&mut app, &ctx, vec![]);
        let label = app.midi_editor.layer_bounds[&second].label.center();

        let remove = menu(&mut app, &ctx, label, "Delete layer");
        click_note_or_lane(&mut app, &ctx, remove);
        frame(&mut app, &ctx, vec![]);
        assert_eq!(
            app.session.project.tracks[0]
                .instrument
                .as_ref()
                .unwrap()
                .layers,
            vec![before.layers[0].clone()]
        );
        let label = app.midi_editor.layer_bounds[&first].label.center();
        let remove = menu(&mut app, &ctx, label, "Delete layer");
        click_note_or_lane(&mut app, &ctx, remove);
        assert_eq!(
            app.session.project.tracks[0]
                .instrument
                .as_ref()
                .unwrap()
                .layers
                .len(),
            1
        );
    }
}

#[test]
fn envelope_controls_edit_only_the_instrument_and_linear_retains_disabled_amount() {
    use daw_core::CurveShape;
    let (mut app, _, _, _) = fixture();
    compact_instrument_buses(app.session.project.tracks[0].instrument.as_mut().unwrap());
    let ctx = context();
    ctx.data_mut(|d| d.insert_temp(egui::Id::new("test-frame-size"), Vec2::new(1600.0, 800.0)));
    let assets = serde_json::to_value(&app.session.project.assets).unwrap();
    let sources = app.session.project.tracks[0]
        .instrument
        .as_ref()
        .unwrap()
        .layers[0]
        .oscillators
        .clone();
    app.set_view_mode(ViewMode::Instrument, &ctx);
    app.set_instrument_subview(
        crate::instrument_workspace::InstrumentSubview::Modulation,
        &ctx,
    );
    frame(&mut app, &ctx, vec![]);
    let point = |app: &DawUi, stage: usize, row: usize| {
        let strip = app.midi_editor.envelope_stage_bounds[stage];
        Pos2::new(
            strip.center().x,
            strip.top()
                + 10.0
                + knobs::CHOICE_SIZE * 0.5
                + row as f32 * (knobs::CHOICE_SIZE + f32::from(theme::TOOLBAR_PADDING)),
        )
    };
    let arrow = |app: &mut DawUi, key| {
        for pressed in [true, false] {
            frame(
                app,
                &ctx,
                vec![egui::Event::Key {
                    key,
                    physical_key: None,
                    pressed,
                    repeat: false,
                    modifiers: Default::default(),
                }],
            );
        }
    };
    let disabled = point(&app, 0, 2);
    click_note_or_lane(&mut app, &ctx, disabled);
    arrow(&mut app, egui::Key::ArrowUp);
    assert_eq!(
        app.session.project.tracks[0]
            .instrument
            .as_ref()
            .unwrap()
            .layers[0]
            .envelopes[0]
            .settings
            .attack
            .amount,
        0.5
    );
    let shape = point(&app, 0, 1);
    click_note_or_lane(&mut app, &ctx, shape);
    arrow(&mut app, egui::Key::ArrowUp);
    assert_eq!(
        app.session.project.tracks[0]
            .instrument
            .as_ref()
            .unwrap()
            .layers[0]
            .envelopes[0]
            .settings
            .attack
            .shape,
        CurveShape::Exponential
    );
    let amount = point(&app, 0, 2);
    click_note_or_lane(&mut app, &ctx, amount);
    arrow(&mut app, egui::Key::ArrowUp);
    assert!(
        (app.session.project.tracks[0]
            .instrument
            .as_ref()
            .unwrap()
            .layers[0]
            .envelopes[0]
            .settings
            .attack
            .amount
            - 0.51)
            .abs()
            < 1e-6
    );
    let time = point(&app, 0, 0);
    click_note_or_lane(&mut app, &ctx, time);
    arrow(&mut app, egui::Key::ArrowUp);
    assert!(
        (app.session.project.tracks[0]
            .instrument
            .as_ref()
            .unwrap()
            .layers[0]
            .envelopes[0]
            .settings
            .attack
            .time_ms
            - 6.0)
            .abs()
            < 1e-5
    );
    let sustain = point(&app, 2, 0);
    click_note_or_lane(&mut app, &ctx, sustain);
    arrow(&mut app, egui::Key::ArrowDown);
    assert!(
        (app.session.project.tracks[0]
            .instrument
            .as_ref()
            .unwrap()
            .layers[0]
            .envelopes[0]
            .settings
            .sustain
            - 0.79)
            .abs()
            < 1e-6
    );
    click_note_or_lane(&mut app, &ctx, shape);
    arrow(&mut app, egui::Key::ArrowDown);
    assert_eq!(
        app.session.project.tracks[0]
            .instrument
            .as_ref()
            .unwrap()
            .layers[0]
            .envelopes[0]
            .settings
            .attack
            .shape,
        CurveShape::Linear
    );
    click_note_or_lane(&mut app, &ctx, disabled);
    arrow(&mut app, egui::Key::ArrowUp);
    let instrument = app.session.project.tracks[0].instrument.as_ref().unwrap();
    assert!((instrument.layers[0].envelopes[0].settings.attack.amount - 0.51).abs() < 1e-6);
    assert_eq!(instrument.layers[0].oscillators, sources);
    assert_eq!(
        serde_json::to_value(&app.session.project.assets).unwrap(),
        assets
    );
}

#[test]
fn oscillator_glide_knob_commits_one_unit_edit_on_release() {
    use daw_unit_core::OscillatorGlide;

    let (mut app, _, _, _) = fixture();
    let ctx = context();
    app.set_view_mode(ViewMode::Instrument, &ctx);
    frame(&mut app, &ctx, vec![]);
    let saved = |app: &DawUi| {
        app.session.project.tracks[0]
            .instrument
            .as_ref()
            .unwrap()
            .layers[0]
            .oscillator_glide
    };
    let amount = app.midi_editor.oscillator_glide_bounds;
    assert!(amount.is_positive());
    let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
    let footer_y = |label| {
        shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Text(text) if text.galley.text() == label => Some(text.pos.y),
                _ => None,
            })
            .unwrap()
    };
    assert!((footer_y("Glide") - footer_y("Out")).abs() < 0.1);
    let start = amount.center();
    let end = start - Vec2::new(0.0, 20.0);
    frame(
        &mut app,
        &ctx,
        vec![egui::Event::PointerMoved(start), button(start, true)],
    );
    frame(&mut app, &ctx, vec![egui::Event::PointerMoved(end)]);
    assert_eq!(saved(&app), OscillatorGlide::default());
    let preview = app.graph_preview.published_plan(&app.session);
    let auditioned = preview.project.tracks[0]
        .instrument
        .as_ref()
        .unwrap()
        .layers[0]
        .oscillator_glide;
    frame(&mut app, &ctx, vec![button(end, false)]);
    let edited = saved(&app);
    assert!(edited.glide_time_ms > 0);
    assert_eq!(edited, auditioned);
    app.perform_history_action(crate::HistoryAction::Undo, &ctx);
    assert_eq!(saved(&app), OscillatorGlide::default());
    app.perform_history_action(crate::HistoryAction::Redo, &ctx);
    assert_eq!(saved(&app), edited);
}

#[test]
fn oscillator_module_adds_sources_on_the_right_and_removes_the_target_through_its_menu() {
    for dark in [true, false] {
        let (mut app, track, _, _) = fixture();
        let assets = serde_json::to_value(&app.session.project.assets).unwrap();
        let ctx = context();
        if dark {
            ctx.set_visuals(egui::Visuals::dark());
        } else {
            ctx.set_visuals(egui::Visuals::light());
        }
        app.set_view_mode(ViewMode::Instrument, &ctx);
        frame(&mut app, &ctx, vec![]);
        for count in 1..=2 {
            for strip in &app.midi_editor.oscillator_strip_bounds {
                assert!(
                    (strip.width() - daw_unit_ui::layout::unit_columns_width(2)).abs() < 0.1,
                    "strip width must not change when the source count changes: {strip:?}"
                );
            }
            let button = app.midi_editor.add_oscillator_bounds;
            assert!(button.left() > app.midi_editor.oscillator_bounds[count - 1].right());
            let before = app.session.project.tracks[0].instrument.clone();
            frame(
                &mut app,
                &ctx,
                vec![
                    egui::Event::PointerMoved(button.left_top() + Vec2::splat(3.0)),
                    super::button(button.left_top() + Vec2::splat(3.0), true),
                ],
            );
            assert_eq!(
                app.session.project.tracks[0].instrument, before,
                "commit addition on release"
            );
            frame(
                &mut app,
                &ctx,
                vec![super::button(button.left_top() + Vec2::splat(3.0), false)],
            );
            frame(&mut app, &ctx, vec![]);
            assert_eq!(
                app.session.project.tracks[0]
                    .instrument
                    .as_ref()
                    .unwrap()
                    .layers[0]
                    .oscillators
                    .len(),
                count + 1
            );
        }
        let mut settings = app.session.project.tracks[0].instrument.clone().unwrap();
        settings.layers[0].oscillators[0].waveform = Waveform::Saw;
        settings.layers[0].oscillators[1].waveform = Waveform::Square;
        settings.layers[0].oscillators[2].waveform = Waveform::Triangle;
        app.edit(Edit::SetInstrument {
            track_id: track,
            instrument: Some(settings),
        });
        frame(&mut app, &ctx, vec![]);
        let transpose = app.midi_editor.oscillator_controls[1][1].center();
        click_note_or_lane(&mut app, &ctx, transpose);
        for pressed in [true, false] {
            frame(
                &mut app,
                &ctx,
                vec![egui::Event::Key {
                    key: egui::Key::ArrowUp,
                    physical_key: None,
                    pressed,
                    repeat: false,
                    modifiers: Default::default(),
                }],
            );
        }
        let settings = app.session.project.tracks[0].instrument.as_ref().unwrap();
        assert_eq!(
            settings.layers[0]
                .oscillators
                .iter()
                .map(|s| s.transpose)
                .collect::<Vec<_>>(),
            vec![0, 1, 0]
        );
        for index in [1, 0, 0] {
            for strip in &app.midi_editor.oscillator_strip_bounds {
                assert!((strip.width() - daw_unit_ui::layout::unit_columns_width(2)).abs() < 0.1);
            }
            let bounds = app.midi_editor.oscillator_bounds[index];
            // Cover strip padding as well as interactive knob faces.
            let point = if index == 1 {
                let strip = app.midi_editor.oscillator_strip_bounds[index];
                Pos2::new(strip.left() + 3.0, strip.center().y)
            } else {
                Pos2::new(bounds.center().x, bounds.top() + knobs::CHOICE_SIZE * 0.5)
            };
            let before = app.session.project.tracks[0].instrument.clone().unwrap();
            for pressed in [true, false] {
                frame(
                    &mut app,
                    &ctx,
                    vec![
                        egui::Event::PointerMoved(point),
                        egui::Event::PointerButton {
                            pos: point,
                            button: egui::PointerButton::Secondary,
                            pressed,
                            modifiers: Default::default(),
                        },
                    ],
                );
            }
            let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
            let menu = shapes
                .iter()
                .find_map(|s| match &s.shape {
                    egui::Shape::Text(t) if t.galley.text() == "Remove oscillator" => {
                        Some(t.pos + t.galley.size() * 0.5)
                    }
                    _ => None,
                })
                .expect("oscillator context menu");
            assert_eq!(
                app.session.project.tracks[0].instrument.as_ref().unwrap(),
                &before
            );
            click_note_or_lane(&mut app, &ctx, menu);
            frame(&mut app, &ctx, vec![]);
            let mut expected = before;
            expected.layers[0].oscillators.remove(index);
            assert_eq!(
                app.session.project.tracks[0].instrument.as_ref().unwrap(),
                &expected
            );
        }
        assert!(app.midi_editor.oscillator_bounds.is_empty());
        assert_eq!(app.midi_editor.add_oscillator_bounds, Rect::NOTHING);
        let layer = app.session.project.tracks[0]
            .instrument
            .as_ref()
            .unwrap()
            .layers[0]
            .id;
        super::instrument_catalog::add_component(&mut app, &ctx, layer, 0);
        let added = &app.session.project.tracks[0]
            .instrument
            .as_ref()
            .unwrap()
            .layers[0]
            .oscillators;
        assert_eq!(added.len(), 1);
        assert!(!added[0].id.is_nil());
        assert_eq!(
            added[0],
            daw_core::OscillatorSettings {
                id: added[0].id,
                ..Default::default()
            }
        );
        assert_eq!(
            serde_json::to_value(&app.session.project.assets).unwrap(),
            assets
        );
        assert_eq!(app.selected_track, Some(track));
        assert!(app.dirty);
        let mut settings = app.session.project.tracks[0].instrument.clone().unwrap();
        settings.layers[0].oscillators[0].transpose = -24;
        settings.layers[0].oscillators[0].gain_db = daw_core::SILENT_GAIN_DB;
        app.edit(Edit::SetInstrument {
            track_id: track,
            instrument: Some(settings),
        });
        let readouts = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
        for value in ["-24", "−∞ dB"] {
            assert!(
                readouts
                    .iter()
                    .any(|s| matches!(&s.shape, egui::Shape::Text(t) if t.galley.text() == value))
            );
        }
    }
}

#[test]
fn oscillator_strips_have_centered_power_label_pairs_and_a_clickable_add_strip() {
    for dark in [true, false] {
        let (mut app, track, _, _) = fixture();
        app.session.project.tracks[0]
            .instrument
            .as_mut()
            .unwrap()
            .layers[0]
            .oscillators
            .push(Default::default());
        let ctx = context();
        let size = Vec2::new(1280.0, 1000.0);
        ctx.data_mut(|data| data.insert_temp(egui::Id::new("test-frame-size"), size));
        ctx.set_visuals(if dark {
            egui::Visuals::dark()
        } else {
            egui::Visuals::light()
        });
        app.set_view_mode(ViewMode::Instrument, &ctx);
        frame(&mut app, &ctx, vec![]);
        let before = app.session.project.tracks[0].instrument.clone().unwrap();
        let assets = serde_json::to_value(&app.session.project.assets).unwrap();
        for (column, button) in app
            .midi_editor
            .oscillator_bounds
            .iter()
            .zip(&app.midi_editor.oscillator_power_bounds)
        {
            assert_eq!(button.size(), Vec2::splat(icons::COMPACT_BUTTON_SIZE));
            assert!(button.center().x < column.center().x);
            assert!((column.bottom() - button.bottom()).abs() < 0.1);
            assert!(button.top() > column.top() + 3.0 * knobs::CHOICE_SIZE);
        }
        assert_eq!(app.midi_editor.oscillator_power_bounds.len(), 2);
        let shapes = frame_shapes(&mut app, &ctx, vec![], size);
        for (index, (column, button)) in app
            .midi_editor
            .oscillator_bounds
            .iter()
            .zip(&app.midi_editor.oscillator_power_bounds)
            .enumerate()
        {
            let name = format!("Osc {}", index + 1);
            let label = shapes
                .iter()
                .find_map(|shape| match &shape.shape {
                    egui::Shape::Text(text) if text.galley.text() == name => Some(text),
                    _ => None,
                })
                .unwrap();
            let bounds = label.galley.rect.translate(label.pos.to_vec2());
            assert!((button.union(bounds).center().x - column.center().x).abs() < 0.51);
            assert!((bounds.center().y - button.center().y).abs() < 0.51);
            assert!((bounds.left() - button.right() - 8.0).abs() < 0.51);
            assert!(column.contains_rect(bounds));
            assert_eq!(
                label.galley.job.sections[0].format.font_id.size,
                panels::HEADER_FONT_SIZE
            );
            assert_eq!(
                label.galley.job.sections[0].format.color,
                theme::palette(&ctx).text
            );
        }
        let columns = &app.midi_editor.oscillator_strip_bounds;
        let margin = f32::from(panels::PanelStyle::default().margin);
        for (strip, controls) in columns.iter().zip(&app.midi_editor.oscillator_bounds) {
            for padding in [
                controls.left() - strip.left(),
                strip.right() - controls.right(),
                controls.top() - strip.top(),
                strip.bottom() - controls.bottom(),
            ] {
                assert!(
                    (padding - margin).abs() < 0.1,
                    "equal padding on every strip side: {padding}"
                );
            }
        }
        assert!(
            (columns[0].right() - columns[1].left()).abs() < 0.1,
            "strips share one boundary"
        );
        let add_strip = app.midi_editor.add_oscillator_strip_bounds;
        assert_eq!(
            app.midi_editor.add_oscillator_bounds, add_strip,
            "the whole strip is clickable"
        );
        let add_button = Rect::from_center_size(
            add_strip.center(),
            app.midi_editor.oscillator_power_bounds[0].size(),
        );
        assert!(add_strip.contains_rect(add_button) && add_strip.height() > add_button.height());
        let add_circle = shapes
            .iter()
            .find_map(|s| match &s.shape {
                egui::Shape::Circle(c) if c.center == add_button.center() => Some(c),
                _ => None,
            })
            .expect("circular Add control");
        assert_eq!(
            add_circle.radius * 2.0 + add_circle.stroke.width,
            icons::COMPACT_BUTTON_SIZE
        );
        assert_eq!(
            add_circle.stroke,
            egui::Stroke::new(1.0, theme::palette(&ctx).secondary)
        );
        for power in &app.midi_editor.oscillator_power_bounds {
            let power_circle = shapes
                .iter()
                .find_map(|s| match &s.shape {
                    egui::Shape::Circle(c) if c.center == power.center() => Some(c),
                    _ => None,
                })
                .expect("circular Power control");
            assert_eq!(add_circle.radius, power_circle.radius);
            assert_eq!(add_circle.stroke.width, power_circle.stroke.width);
        }
        assert!((add_strip.width() - icons::COMPACT_BUTTON_SIZE - 2.0 * margin).abs() < 0.1);
        let plus: Vec<_> = shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                egui::Shape::LineSegment { points, stroke }
                    if points.iter().all(|point| add_button.contains(*point))
                        && (points[0] + (points[1] - points[0]) * 0.5)
                            .distance(add_button.center())
                            < 0.1 =>
                {
                    Some((points, stroke))
                }
                _ => None,
            })
            .collect();
        assert_eq!(
            plus.len(),
            2,
            "centered horizontal and vertical Plus strokes"
        );
        assert!(
            plus.iter()
                .all(|(_, stroke)| stroke.color == theme::palette(&ctx).secondary)
        );
        assert_eq!(add_circle.fill, egui::Color32::TRANSPARENT);
        assert!((columns[1].right() - add_strip.left()).abs() < 0.1);
        assert!((columns[1].top() - add_strip.top()).abs() < 0.1);
        assert!((columns[1].bottom() - add_strip.bottom()).abs() < 0.1);
        for next in [columns[1], add_strip] {
            let separators = shapes
                .iter()
                .filter(|s| {
                    matches!(&s.shape,
                        egui::Shape::LineSegment { points, stroke, .. }
                            if (points[0].x - next.left()).abs() < 0.1 && points[0].x == points[1].x
                            && (points[0].y - columns[0].top()).abs() < 0.1
                            && (points[1].y - next.bottom()).abs() < 0.1
                            && stroke.width == 1.0 && stroke.color == theme::unit_separator(&ctx)
                    )
                })
                .count();
            assert_eq!(
                separators, 0,
                "rounded strips have no separator lines, including Add"
            );
        }
        assert!(!shapes.iter().any(|s| matches!(&s.shape, egui::Shape::Text(t) if t.galley.text().starts_with("Oscillator "))));
        let red = crate::transport_controls::RECORD_FILL;
        let fill = theme::toggle_fill(theme::palette(&ctx).panel, red);
        for power in &app.midi_editor.oscillator_power_bounds {
            assert!(
                shapes
                    .iter()
                    .any(|s| matches!(&s.shape, egui::Shape::Circle(c)
                if c.center == power.center() && c.fill == fill
                && c.stroke == egui::Stroke::new(1.0, red)))
            );
        }
        let hover_shapes = frame_shapes(
            &mut app,
            &ctx,
            vec![egui::Event::PointerMoved(
                add_strip.left_top() + Vec2::splat(3.0),
            )],
            Vec2::new(1280.0, 800.0),
        );
        assert!(
            hover_shapes
                .iter()
                .any(|s| matches!(&s.shape, egui::Shape::Circle(c)
            if c.center == add_button.center() && c.radius * 2.0 + c.stroke.width == icons::COMPACT_BUTTON_SIZE
            && c.fill == egui::Color32::TRANSPARENT
            && c.stroke.color == theme::palette(&ctx).text))
        );
        assert!(!hover_shapes.iter().any(|s| matches!(&s.shape,
            egui::Shape::Rect(r) if add_strip.contains_rect(r.rect) && r.fill != egui::Color32::TRANSPARENT)));
        assert!(
            hover_shapes
                .iter()
                .filter_map(|shape| match &shape.shape {
                    egui::Shape::LineSegment { points, stroke }
                        if points.iter().all(|point| add_button.contains(*point)) =>
                        Some(stroke.color),
                    _ => None,
                })
                .all(|color| color == theme::palette(&ctx).text)
        );
        frame(
            &mut app,
            &ctx,
            vec![egui::Event::PointerMoved(Pos2::new(1000.0, 700.0))],
        );
        let idle_shapes = frame_shapes(
            &mut app,
            &ctx,
            vec![egui::Event::PointerMoved(Pos2::new(1000.0, 700.0))],
            size,
        );
        assert!(!idle_shapes.iter().any(|s| matches!(&s.shape, egui::Shape::Rect(r) if add_strip.contains_rect(r.rect) && r.fill != egui::Color32::TRANSPARENT)));
        let palette = theme::palette(&ctx);
        let separator = theme::unit_separator(&ctx);
        for channel in 0..3 {
            let contrast =
                separator.to_array()[channel].abs_diff(palette.panel.to_array()[channel]);
            let border_contrast =
                palette.border.to_array()[channel].abs_diff(palette.panel.to_array()[channel]);
            // Light's pale border has only 13 levels of contrast. Its halfway
            // separator remains distinct without meeting the old 8-level floor.
            assert!(
                contrast > 0 && contrast < border_contrast,
                "separator must remain distinct from the panel and below border contrast in both themes"
            );
        }
        let point = app.midi_editor.oscillator_power_bounds[1].center();
        frame(
            &mut app,
            &ctx,
            vec![egui::Event::PointerMoved(point), button(point, true)],
        );
        assert_eq!(
            app.session.project.tracks[0].instrument.as_ref().unwrap(),
            &before
        );
        frame(&mut app, &ctx, vec![button(point, false)]);
        frame(&mut app, &ctx, vec![]);
        let mut expected = before.clone();
        expected.layers[0].oscillators[1].muted = true;
        assert_eq!(
            app.session.project.tracks[0].instrument.as_ref().unwrap(),
            &expected
        );
        assert!(!app.session.project.tracks[0].muted);
        let muted_shapes = frame_shapes(
            &mut app,
            &ctx,
            vec![egui::Event::PointerMoved(Pos2::new(1000.0, 700.0))],
            size,
        );
        assert!(
            muted_shapes
                .iter()
                .any(|s| matches!(&s.shape, egui::Shape::Circle(c)
            if c.center == point && c.fill == theme::toggle_colors(&ctx, false).0
            && c.stroke == egui::Stroke::new(1.0, theme::palette(&ctx).secondary)))
        );
        assert!(muted_shapes.iter().any(|shape| matches!(&shape.shape,
            egui::Shape::Text(text) if text.galley.text() == "Osc 2"
                && text.galley.job.sections[0].format.color == theme::palette(&ctx).secondary)));
        click_note_or_lane(&mut app, &ctx, point);
        assert_eq!(
            app.session.project.tracks[0].instrument.as_ref().unwrap(),
            &before
        );
        assert_eq!(
            serde_json::to_value(&app.session.project.assets).unwrap(),
            assets
        );
        assert_eq!(app.selected_track, Some(track));
        // Both toggles remain undoable, but their final state matches the baseline.
        assert!(!app.dirty);
        assert!(app.history_action_enabled(HistoryAction::Undo, &ctx));
    }
}
#[test]
fn midi_tracks_units_editor_and_clip_copy_use_shared_actions() {
    let (mut app, track, clip, _) = fixture();
    let ctx = context();
    frame(&mut app, &ctx, vec![]);
    app.set_view_mode(ViewMode::Instrument, &ctx);
    frame(&mut app, &ctx, vec![]);
    app.edit(Edit::SetInstrument {
        track_id: track,
        instrument: Some(
            daw_core::OscillatorSettings {
                waveform: Waveform::Saw,
                ..Default::default()
            }
            .into(),
        ),
    });
    assert_eq!(
        app.session.project.tracks[0]
            .instrument
            .as_ref()
            .unwrap()
            .layers[0]
            .oscillators[0]
            .waveform,
        Waveform::Saw
    );
    app.set_view_mode(ViewMode::Timeline, &ctx);
    app.perform_track_action(TrackAction::AddMidi, &ctx);
    assert_eq!(app.session.project.tracks[1].kind, TrackKind::Midi);
    app.open_overview_fixture(clip, track, &ctx);
    frame(&mut app, &ctx, vec![]);
    assert_eq!(app.view_mode, ViewMode::Edit);
    app.perform_clip_action(ClipAction::Copy, &ctx);
    assert!(app.clip_action_enabled(ClipAction::Paste, &ctx));
    app.set_view_mode(ViewMode::Timeline, &ctx);
    app.session.project.transport.playhead_frame = 96_000;
    app.perform_clip_action(ClipAction::Paste, &ctx);
    assert_eq!(app.session.project.tracks[0].clips.len(), 2);
    assert_eq!(
        app.session.project.tracks[0].clips[0].asset_id,
        app.session.project.tracks[0].clips[1].asset_id
    );
    app.set_view_mode(ViewMode::Timeline, &ctx);
    let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
    assert!(
        !shapes.iter().any(
            |s| matches!(&s.shape, egui::Shape::Text(t) if t.galley.text() == "Missing source")
        )
    );
}
#[test]
fn instrument_and_editor_tracks_panels_switch_tracks_without_changing_the_project() {
    let (mut app, first, first_clip, _) = fixture();
    let second = app.session.project.add_midi_track().unwrap();
    let second_clip = app
        .session
        .project
        .add_midi_pattern(second, 48_000)
        .unwrap();
    let empty = app.session.project.add_midi_track().unwrap();
    for (id, name) in [(first, "Lead"), (second, "Bass"), (empty, "Empty")] {
        app.session
            .project
            .tracks
            .iter_mut()
            .find(|t| t.id == id)
            .unwrap()
            .name = name.into();
    }
    app.session
        .project
        .edit(Edit::SetInstrument {
            track_id: second,
            instrument: Some(
                daw_core::OscillatorSettings {
                    waveform: Waveform::Square,
                    ..Default::default()
                }
                .into(),
            ),
        })
        .unwrap();
    let original = format!("{:?}", app.session.project);
    let dirty = app.dirty;
    let ctx = context();
    frame(&mut app, &ctx, vec![]);
    for mode in [ViewMode::Instrument, ViewMode::Edit] {
        app.set_view_mode(mode, &ctx);
        // Edit still follows the active clip after selecting a track in Instrument.
        let current = "Lead";
        let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
        let current_name = shapes
            .iter()
            .filter_map(|s| match &s.shape {
                egui::Shape::Text(t) if t.galley.text() == current => {
                    Some(t.pos + t.galley.size() * 0.5)
                }
                _ => None,
            })
            .min_by(|a, b| a.y.total_cmp(&b.y));
        if mode == ViewMode::Edit {
            let point = current_name.unwrap();
            assert!(app.midi_editor.name_bounds.contains(point));
            assert!(point.x < app.midi_editor.track_bounds.left());
            assert!(app.midi_editor.track_bounds.y_range().contains(point.y));
        } else {
            assert!(current_name.is_none_or(|point| point.y >= app.effects_bounds.toolbar.top()));
        }
        app.track_browser.fixture_enabled = true;
        frame(&mut app, &ctx, vec![]);
        let target = app.track_browser.bounds.toggle.center();
        click_note_or_lane(&mut app, &ctx, target);
        let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
        let bass = shapes
            .iter()
            .find_map(|s| match &s.shape {
                egui::Shape::Text(t) if t.galley.text() == "Bass" => {
                    Some(t.pos + t.galley.size() * 0.5)
                }
                _ => None,
            })
            .unwrap();
        click_note_or_lane(&mut app, &ctx, bass);
        frame(&mut app, &ctx, vec![]);
        assert_eq!(app.selected_track, Some(second));
        if mode == ViewMode::Instrument {
            assert_eq!(app.selected_clip, Some(first_clip));
        } else {
            assert_eq!(app.selected_clip, Some(second_clip));
            assert!(app.midi_editor.clip_bounds.contains_key(&second_clip));
            assert!(!app.midi_editor.clip_bounds.contains_key(&first_clip));
        }
    }
    let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
    let point = shapes
        .iter()
        .find_map(|s| match &s.shape {
            egui::Shape::Text(t) if t.galley.text() == "Empty" => {
                Some(t.pos + t.galley.size() * 0.5)
            }
            _ => None,
        })
        .unwrap();
    click_note_or_lane(&mut app, &ctx, point);
    frame(&mut app, &ctx, vec![]);
    assert_eq!(app.selected_track, Some(empty));
    assert!(app.selected_clip.is_none() && app.selected_clips.is_empty());
    assert_eq!(format!("{:?}", app.session.project), original);
    assert_eq!(app.dirty, dirty);
}

#[test]
fn unit_headers_stay_neutral_and_toolbar_dividers_keep_their_geometry() {
    let (mut app, _, _, _) = fixture();
    let ctx = context();
    frame(&mut app, &ctx, vec![]);
    app.instrument_subview = crate::instrument_workspace::InstrumentSubview::Sources;
    app.set_view_mode(ViewMode::Instrument, &ctx);
    for color_theme in [settings::ColorTheme::Dark, settings::ColorTheme::Light] {
        for accent in [
            settings::AccentColor::DeepOrange,
            settings::AccentColor::Purple,
            settings::AccentColor::Yellow,
        ] {
            app.set_settings(
                &ctx,
                settings::AppSettings {
                    theme: color_theme,
                    page_frame: false,
                    accent,
                    ..Default::default()
                },
            );
            let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
            let header = shapes
                .iter()
                .filter_map(|s| match &s.shape {
                    egui::Shape::Rect(r)
                        if r.fill == theme::unit_header_fill(&ctx, true)
                            && r.rect.width() == panels::UNIT_LEFT_HEADER_WIDTH
                            && r.rect.height() > panels::HEADER_HEIGHT =>
                    {
                        Some(r.rect)
                    }
                    _ => None,
                })
                .min_by(|a, b| a.top().total_cmp(&b.top()))
                .unwrap();
            let text = shapes
                .iter()
                .find_map(|s| match &s.shape {
                    egui::Shape::Text(t) if t.galley.text() == "Oscillator" => Some(t),
                    _ => None,
                })
                .unwrap();
            for section in &text.galley.job.sections {
                assert_eq!(section.format.font_id.size, 11.0);
                assert_eq!(section.format.color, theme::palette(&ctx).secondary);
            }
            let text_center = text.visual_bounding_rect().center();
            assert!((text_center.x - unit_title_point(header).x).abs() < 1.0);
            assert!((text_center.y - header.center().y - panels::HEADER_HEIGHT * 0.5).abs() < 1.0);
            let instrument = app.midi_editor.instrument_header_bounds;
            let heading = shapes
                .iter()
                .find_map(|s| match &s.shape {
                    egui::Shape::Text(t) if t.galley.text() == "Layers" => Some(t),
                    _ => None,
                })
                .unwrap();
            assert!(
                (heading.pos.x - instrument.left() - f32::from(theme::TOOLBAR_PADDING)).abs() < 0.1
            );
            assert!(
                instrument.contains_rect(Rect::from_min_size(heading.pos, heading.galley.size()))
            );
            for section in &heading.galley.job.sections {
                assert_eq!(
                    heading.override_text_color.unwrap_or_else(|| {
                        if section.format.color == egui::Color32::PLACEHOLDER {
                            heading.fallback_color
                        } else {
                            section.format.color
                        }
                    }),
                    theme::palette(&ctx).text
                );
            }
            assert!(
                !shapes.iter().any(|s| matches!(&s.shape,
                egui::Shape::Rect(r) if r.rect.intersect(instrument).is_positive() && r.fill == accent.color()))
            );
            let toolbar_bottom = shapes
                .iter()
                .filter_map(|s| match &s.shape {
                    egui::Shape::Rect(r)
                        if r.fill == theme::palette(&ctx).background
                            && r.rect.width() > 1000.0
                            && r.rect.bottom() <= instrument.top() =>
                    {
                        Some(r.rect.bottom())
                    }
                    _ => None,
                })
                .max_by(f32::total_cmp)
                .unwrap();
            assert!(
                (instrument.top() - toolbar_bottom - 1.0).abs() < 0.1,
                "Only one point separates the toolbar and unit header: {}",
                instrument.top() - toolbar_bottom
            );
            let dividers = shapes.iter().filter(|s| matches!(&s.shape,
                egui::Shape::LineSegment { points, stroke, .. }
                    if points[0].y == points[1].y && (points[0].y - (instrument.top() - 0.5)).abs() < 0.1
                    && (points[1].x - points[0].x).abs() > 1000.0 && stroke.width == 1.0
            )).count();
            assert_eq!(dividers, 1);
        }
    }
}

#[test]
fn piano_roll_velocity_stroke_draws_across_notes_and_commits_on_release() {
    let (mut app, track, clip, first) = fixture();
    let mut original = pattern(&app).clone();
    let second = Id::new_v4();
    let third = Id::new_v4();
    for (id, start_tick, pitch) in [(second, 1920, 64), (third, 1920, 67)] {
        original.notes.push(MidiNote {
            id,
            start_tick,
            pitch,
            length_ticks: 480,
            velocity: 100,
        });
    }
    app.session
        .project
        .edit(Edit::ReplaceMidiPattern {
            clip_id: clip,
            pattern: original.clone(),
        })
        .unwrap();
    let ctx = context();
    app.open_overview_fixture(clip, track, &ctx);
    frame(&mut app, &ctx, vec![]);
    let first_cell = app.midi_editor.velocity_cells[&(clip, first)];
    let second_cell = app.midi_editor.velocity_cells[&(clip, second)];
    let third_cell = app.midi_editor.velocity_cells[&(clip, third)];
    assert!(
        second_cell.right() <= third_cell.left(),
        "Chord notes have separate targets"
    );

    let start = Pos2::new(first_cell.center().x, first_cell.top() + 1.0);
    let end = Pos2::new(third_cell.center().x, third_cell.bottom() - 1.0);
    frame(
        &mut app,
        &ctx,
        vec![button(start, true), egui::Event::PointerMoved(end)],
    );
    assert_eq!(pattern(&app), &original, "A stroke previews until release");
    frame(&mut app, &ctx, vec![button(end, false)]);

    let edited = pattern(&app);
    assert_eq!(edited.notes.len(), 3);
    assert!(edited.notes[0].velocity > edited.notes[1].velocity);
    assert!(edited.notes[1].velocity > edited.notes[2].velocity);
    for (before, after) in original.notes.iter().zip(&edited.notes) {
        assert_eq!(
            (after.id, after.pitch, after.start_tick, after.length_ticks),
            (
                before.id,
                before.pitch,
                before.start_tick,
                before.length_ticks
            )
        );
    }

    let after_stroke = edited.clone();
    let last = Pos2::new(second_cell.center().x, second_cell.top() + 1.0);
    frame(&mut app, &ctx, vec![button(second_cell.center(), true)]);
    frame(
        &mut app,
        &ctx,
        vec![
            egui::Event::PointerMoved(last),
            layer_key(egui::Key::Escape),
        ],
    );
    frame(&mut app, &ctx, vec![button(last, false)]);
    assert_eq!(
        pattern(&app),
        &after_stroke,
        "Escape discards the whole stroke"
    );

    frame(&mut app, &ctx, vec![button(second_cell.center(), true)]);
    frame(
        &mut app,
        &ctx,
        vec![egui::Event::PointerMoved(last), button(last, false)],
    );
    let edited = pattern(&app);
    assert_eq!(edited.notes[0], after_stroke.notes[0]);
    assert_eq!(edited.notes[2], after_stroke.notes[2]);
    assert!(edited.notes[1].velocity > after_stroke.notes[1].velocity);
    app.perform_history_action(HistoryAction::Undo, &ctx);
    assert_eq!(pattern(&app), &after_stroke);
    app.perform_history_action(HistoryAction::Undo, &ctx);
    assert_eq!(pattern(&app), &original);
}

#[test]
fn piano_roll_add_move_resize_cancel_and_delete_preserve_source_until_release() {
    let (mut app, track, clip, note) = fixture();
    let ctx = context();
    app.open_overview_fixture(clip, track, &ctx);
    frame(&mut app, &ctx, vec![]);
    let source = app.session.project.tracks[0].clips[0].asset_id;
    let original = pattern(&app).clone();
    let start = app.midi_editor.note_bounds[&note].center();
    let end = start + Vec2::new(30.0, -18.0);
    frame(
        &mut app,
        &ctx,
        vec![egui::Event::PointerMoved(start), button(start, true)],
    );
    frame(&mut app, &ctx, vec![egui::Event::PointerMoved(end)]);
    assert!(app.midi_editor.dragging());
    assert_eq!(pattern(&app), &original);
    assert!(!app.file_action_enabled(FileAction::Save));
    frame(
        &mut app,
        &ctx,
        vec![egui::Event::PointerMoved(end + Vec2::new(30.0, 0.0))],
    );
    let release = end + Vec2::new(60.0, 0.0);
    frame(
        &mut app,
        &ctx,
        vec![egui::Event::PointerMoved(release), button(release, false)],
    );
    assert_eq!(pattern(&app).notes[0].start_tick, 1680);
    assert_eq!(pattern(&app).notes[0].pitch, 61);
    assert_ne!(app.session.project.tracks[0].clips[0].asset_id, source);
    let rect = app.midi_editor.note_bounds[&note];
    let edge = Pos2::new(rect.right() - 2.0, rect.center().y);
    let end = edge + Vec2::new(30.0, 0.0);
    let before = pattern(&app).clone();
    frame(
        &mut app,
        &ctx,
        vec![egui::Event::PointerMoved(edge), button(edge, true)],
    );
    frame(&mut app, &ctx, vec![egui::Event::PointerMoved(end)]);
    assert_eq!(pattern(&app), &before);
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
    assert_eq!(pattern(&app), &before);
    frame(&mut app, &ctx, vec![]);
    let rect = app.midi_editor.note_bounds[&note];
    let edge = Pos2::new(rect.right() - 2.0, rect.center().y);
    let end = edge + Vec2::new(30.0, 0.0);
    frame(
        &mut app,
        &ctx,
        vec![egui::Event::PointerMoved(edge), button(edge, true)],
    );
    frame(&mut app, &ctx, vec![egui::Event::PointerMoved(end)]);
    assert_eq!(pattern(&app), &before);
    frame(&mut app, &ctx, vec![button(end, false)]);
    assert_eq!(pattern(&app).notes[0].length_ticks, 1200);
    frame(&mut app, &ctx, vec![]);
    let rect = app.midi_editor.note_bounds[&note];
    let edge = Pos2::new(rect.left() + 2.0, rect.center().y);
    let end = edge + Vec2::new(30.0, 0.0);
    frame(
        &mut app,
        &ctx,
        vec![egui::Event::PointerMoved(edge), button(edge, true)],
    );
    frame(&mut app, &ctx, vec![egui::Event::PointerMoved(end)]);
    assert_eq!(pattern(&app).notes[0].start_tick, 1680);
    frame(&mut app, &ctx, vec![button(end, false)]);
    assert_eq!(pattern(&app).notes[0].start_tick, 1920);
    assert_eq!(pattern(&app).notes[0].length_ticks, 960);
    frame(&mut app, &ctx, vec![]);
    let grid = app.midi_editor.grid_bounds;
    let point = Pos2::new(
        grid.left() + 15.0,
        grid.top() + f32::from(127 - 64u8) * 18.0 + 9.0,
    );
    draw_frame(
        &mut app,
        &ctx,
        vec![egui::Event::PointerMoved(point), button(point, true)],
    );
    frame(&mut app, &ctx, vec![button(point, false)]);
    assert_eq!(pattern(&app).notes.len(), 2);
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
    assert_eq!(pattern(&app).notes.len(), 1);
}

#[test]
fn new_destination_tracks_use_fresh_instruments_for_copies_and_preserve_move_sounds() {
    for duplicate in [false, true] {
        let (mut app, first, _, _) = fixture();
        let original = app.session.project.tracks[0].clips[0].clone();
        let second = app.session.project.add_midi_track().unwrap();
        let second_clip = Clip {
            id: Id::new_v4(),
            ..original.clone()
        };
        app.session
            .project
            .edit(Edit::OverwriteClips(vec![daw_core::ClipPlacement {
                track_id: second,
                clip: second_clip.clone(),
            }]))
            .unwrap();
        app.session
            .project
            .edit(Edit::SetInstrument {
                track_id: second,
                instrument: Some(
                    daw_core::OscillatorSettings {
                        waveform: Waveform::Square,
                        ..Default::default()
                    }
                    .into(),
                ),
            })
            .unwrap();
        let before = format!("{:?}", app.session.project);
        // Deliberately visit the lower destination first. The intervening gap stays empty.
        let originals = [original.clone(), second_clip.clone()];
        let previews = vec![
            ClipPreview {
                track: Id::nil(),
                track_index: 4,
                clip: second_clip.clone(),
                valid: true,
                removed: false,
            },
            ClipPreview {
                track: Id::nil(),
                track_index: 2,
                clip: original.clone(),
                valid: true,
                removed: false,
            },
        ];
        assert!(
            app.resolve_move_preview(previews.clone(), duplicate)
                .iter()
                .all(|p| p.valid)
        );
        assert_eq!(format!("{:?}", app.session.project), before);
        app.finish_clip_move(
            &Drag {
                clip: original,
                track: first,
                mode: ClipDragMode::Move,
                origin: Pos2::ZERO,
                duplicate,
                edge_mode: None,
                linked_boundary: false,
                clips: Vec::new(),
            },
            previews,
        );
        assert!(app.error.is_none(), "{:?}", app.error);
        let tracks = &app.session.project.tracks;
        for (index, source) in [(2, 0), (4, 1)] {
            assert_eq!(tracks[index].kind, TrackKind::Midi);
            let instrument = tracks[index].instrument.as_ref().unwrap();
            if duplicate {
                assert_eq!(instrument.layers.len(), 1);
                assert_eq!(instrument.layers[0].oscillators.len(), 1);
                assert!(instrument.layers[0].sampler.is_none());
            } else {
                let original = tracks[source].instrument.as_ref().unwrap();
                assert_ne!(instrument.layers[0].id, original.layers[0].id);
                assert_eq!(
                    super::clip_duplication::without_instrument_ids(instrument),
                    super::clip_duplication::without_instrument_ids(original)
                );
            }
            let placed = &tracks[index].clips[0];
            let mut expected = originals[source].clone();
            assert_eq!(placed.id == expected.id, !duplicate);
            expected.id = placed.id;
            assert_eq!(format!("{placed:?}"), format!("{expected:?}"));
            if duplicate {
                assert_eq!(tracks[source].clips.len(), 1);
                assert_eq!(
                    format!("{:?}", tracks[source].clips[0]),
                    format!("{:?}", originals[source])
                );
            }
        }
        assert_eq!(tracks[3].kind, TrackKind::Audio);
        assert!(tracks[3].clips.is_empty());
        assert_eq!(tracks[0].clips.len(), usize::from(duplicate));
        assert_eq!(tracks[1].clips.len(), usize::from(duplicate));
        app.session.project.validate().unwrap();
    }
}

#[test]
fn group_paste_creates_fresh_midi_tracks_and_retains_existing_destination_instruments() {
    let (mut app, first, first_clip, _) = fixture();
    let second = app.session.project.add_midi_track().unwrap();
    let second_clip = app.session.project.add_midi_pattern(second, 0).unwrap();
    app.session.project.tracks[1].instrument = Some(
        daw_core::OscillatorSettings {
            waveform: Waveform::Square,
            ..Default::default()
        }
        .into(),
    );
    app.selected_clip = Some(first_clip);
    app.selected_clips = HashSet::from([first_clip, second_clip]);
    let ctx = context();
    frame(&mut app, &ctx, vec![]);
    app.perform_clip_action(ClipAction::Copy, &ctx);
    app.select_track(second, false);
    app.session.project.transport.playhead_frame = frames(10.0);
    let before = app.session.project.tracks.clone();
    app.perform_clip_action(ClipAction::Paste, &ctx);
    assert!(app.error.is_none(), "{:?}", app.error);
    assert_eq!(app.session.project.tracks.len(), 3);
    for (track, original) in app.session.project.tracks.iter().zip(&before) {
        assert_eq!(track.instrument, original.instrument);
        assert_eq!(
            format!("{:?}", track.clips[0]),
            format!("{:?}", original.clips[0])
        );
    }
    let fresh = &app.session.project.tracks[2];
    assert_eq!(fresh.kind, TrackKind::Midi);
    let instrument = fresh.instrument.as_ref().unwrap();
    assert_eq!(instrument.layers.len(), 1);
    assert_eq!(instrument.layers[0].oscillators.len(), 1);
    assert_eq!(fresh.clips[0].asset_id, before[1].clips[0].asset_id);
    assert_ne!(fresh.clips[0].id, second_clip);
    assert_eq!(fresh.clips[0].start_frame, frames(10.0));
    assert_eq!(app.selected_track, Some(second));
    assert_eq!(app.session.project.tracks[0].id, first);
    app.session.project.validate().unwrap();
}

fn click_note_or_lane(app: &mut DawUi, ctx: &egui::Context, point: Pos2) {
    frame(
        app,
        ctx,
        vec![egui::Event::PointerMoved(point), button(point, true)],
    );
    frame(app, ctx, vec![button(point, false)]);
}

#[test]
pub(super) fn empty_midi_lane_double_click_creates_one_beat_without_switching_views() {
    let mut app = DawUi::default();
    let ctx = context();
    frame(&mut app, &ctx, vec![]);
    app.perform_track_action(TrackAction::AddMidi, &ctx);
    let track = app.selected_track.unwrap();
    frame(&mut app, &ctx, vec![]);
    let lane = app.lane_bounds[&track];
    let point = Pos2::new(lane.left() + 70.0, lane.center().y);
    click_note_or_lane(&mut app, &ctx, point);
    assert!(app.session.project.tracks[0].clips.is_empty());
    click_note_or_lane(&mut app, &ctx, point);
    assert_eq!(app.view_mode, ViewMode::Timeline);
    let clip = &app.session.project.tracks[0].clips[0];
    assert_eq!(clip.start_frame, 48_000);
    assert_eq!(clip.length_frames, 24_000);
    assert_eq!(pattern(&app).length_ticks, 960);
    assert_eq!(app.selected_clip, Some(clip.id));
    for view in [ViewMode::Instrument, ViewMode::Mixer] {
        app.set_view_mode(view, &ctx);
        let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
        assert!(
            !shapes
                .iter()
                .any(|s| matches!(&s.shape, egui::Shape::Text(t)
            if ["Add MIDI track", "New MIDI pattern"].contains(&t.galley.text())))
        );
        let before = format!("{:?}", app.session.project);
        assert_eq!(
            app.track_action_enabled(TrackAction::AddMidi, &ctx),
            view == ViewMode::Instrument
        );
        assert_eq!(
            app.track_action_enabled(TrackAction::Duplicate, &ctx),
            view == ViewMode::Instrument
        );
        app.add_midi_pattern(track, 96_000, &ctx);
        assert_eq!(format!("{:?}", app.session.project), before);
        let count = app.session.project.tracks.len();
        app.perform_track_action(TrackAction::AddMidi, &ctx);
        if view == ViewMode::Instrument {
            assert_eq!(app.session.project.tracks.len(), count + 1);
            let added = app.session.project.tracks.last().unwrap();
            assert_eq!(added.kind, TrackKind::Midi);
            assert!(added.clips.is_empty());
        } else {
            assert_eq!(format!("{:?}", app.session.project), before);
        }
    }
}

#[test]
fn right_click_on_a_midi_note_leaves_the_pattern_and_selection_intact() {
    let (mut app, track, clip, note) = fixture();
    let ctx = context();
    app.open_overview_fixture(clip, track, &ctx);
    frame(&mut app, &ctx, vec![]);
    let point = app.midi_editor.note_bounds[&note].center();
    click_note_or_lane(&mut app, &ctx, point);
    let before = app.session.project.clone();
    let selected = std::collections::HashSet::from([(clip, note)]);
    assert_eq!(app.midi_editor.selected_notes(), &selected);

    for pressed in [true, false, true, false] {
        frame(
            &mut app,
            &ctx,
            vec![egui::Event::PointerButton {
                pos: point,
                button: egui::PointerButton::Secondary,
                pressed,
                modifiers: Default::default(),
            }],
        );
        assert_eq!(app.session.project, before);
        assert_eq!(app.midi_editor.selected_notes(), &selected);
    }
}

#[test]
fn midi_note_toolbar_and_context_menu_share_clipboard_actions() {
    let (mut app, track, clip, original_id) = fixture();
    let mut source = pattern(&app).clone();
    let second = Id::new_v4();
    source.notes.push(MidiNote {
        id: second,
        start_tick: 1080,
        length_ticks: 480,
        pitch: 64,
        velocity: 90,
    });
    app.session
        .project
        .edit(Edit::ReplaceMidiPattern {
            clip_id: clip,
            pattern: source.clone(),
        })
        .unwrap();
    let ctx = context();
    app.open_overview_fixture(clip, track, &ctx);
    frame(&mut app, &ctx, vec![]);
    assert_eq!(
        app.midi_editor.note_actions_bounds.height(),
        app.midi_editor.content.fit_bounds.height()
    );
    assert!(
        app.midi_editor.note_actions_bounds.right() < app.midi_editor.content.fit_bounds.left()
    );

    let open_context = |app: &mut DawUi, note: Id| {
        let pos = app.midi_editor.note_bounds[&note].center();
        for pressed in [true, false] {
            frame(
                app,
                &ctx,
                vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Secondary,
                        pressed,
                        modifiers: Default::default(),
                    },
                ],
            );
        }
    };
    let open_toolbar = |app: &mut DawUi| {
        let pos = app.midi_editor.note_actions_bounds.center();
        click_note_or_lane(app, &ctx, pos);
    };
    let choose = |app: &mut DawUi, label: &str| {
        let shapes = frame_shapes(app, &ctx, vec![], Vec2::new(1280.0, 800.0));
        let pos = shapes
            .iter()
            .rev()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Text(text) if text.galley.text() == label => {
                    Some(text.pos + text.galley.size() * 0.5)
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("Missing note action {label}"));
        click_note_or_lane(app, &ctx, pos);
        frame(app, &ctx, vec![]);
    };

    let first_pos = app.midi_editor.note_bounds[&original_id].center();
    let second_pos = app.midi_editor.note_bounds[&second].center();
    click_note_or_lane(&mut app, &ctx, first_pos);
    shift_note_click(&mut app, &ctx, second_pos);
    open_context(&mut app, original_id);
    assert_eq!(app.midi_editor.selected_notes().len(), 2);
    let assert_hints = |app: &mut DawUi| {
        let shapes = frame_shapes(app, &ctx, vec![], Vec2::new(1280.0, 800.0));
        for action in ClipboardAction::ALL {
            let shortcut = toolbars::format_menu_shortcut(&ctx, &action.shortcut());
            assert!(
                shapes
                    .iter()
                    .any(|shape| matches!(&shape.shape, egui::Shape::Text(text)
                    if text.galley.text() == shortcut)),
                "Missing hint for {}",
                action.label()
            );
        }
        let shortcut = toolbars::format_menu_shortcut(&ctx, &SELECT_ALL_SHORTCUT);
        for label in ["Select All", shortcut.as_str()] {
            assert!(
                shapes
                    .iter()
                    .any(|shape| matches!(&shape.shape, egui::Shape::Text(text)
                if text.galley.text() == label))
            );
        }
    };
    assert_hints(&mut app);
    choose(&mut app, "Copy");
    assert_eq!(pattern(&app), &source);
    app.session.project.transport.playhead_frame = app.session.project.midi_frame(1920);
    open_toolbar(&mut app);
    assert_hints(&mut app);
    choose(&mut app, "Paste");
    let notes = &pattern(&app).notes;
    assert_eq!(notes.len(), 4);
    assert_eq!(&notes[..2], &source.notes);
    let pasted = notes[2..].to_vec();
    for (note, original) in pasted.iter().zip(&source.notes) {
        assert_eq!(note.start_tick, original.start_tick + 960);
        assert_eq!(note.length_ticks, original.length_ticks);
        assert_eq!(
            (note.pitch, note.velocity),
            (original.pitch, original.velocity)
        );
        assert_ne!(note.id, original.id);
    }
    assert!(
        pasted
            .iter()
            .all(|note| app.midi_editor.selected_notes().contains(&(clip, note.id))),
        "Paste selects the inserted notes"
    );

    open_toolbar(&mut app);
    assert_eq!(app.midi_editor.selected_notes().len(), 2);
    choose(&mut app, "Paste Replace");
    let notes = &pattern(&app).notes;
    assert_eq!(notes.len(), 4);
    assert_eq!(&notes[..2], &source.notes);
    for (note, replaced) in notes[2..].iter().zip(&pasted) {
        assert_eq!(note.start_tick, replaced.start_tick);
        assert_ne!(note.id, replaced.id);
    }
    let replacement = notes[2].id;

    open_context(&mut app, replacement);
    choose(&mut app, "Cut");
    assert_eq!(pattern(&app), &source);
    open_toolbar(&mut app);
    choose(&mut app, "Paste");
    assert_eq!(pattern(&app).notes.len(), 4);
    open_toolbar(&mut app);
    choose(&mut app, "Delete");
    assert_eq!(pattern(&app), &source);
    assert!(app.midi_editor.selected_notes().is_empty());
    open_toolbar(&mut app);
    choose(&mut app, "Select All");
    assert_eq!(app.midi_editor.selected_notes().len(), source.notes.len());
}

#[test]
fn opening_the_lower_midi_editor_routes_shortcuts_immediately() {
    for with_toggle in [false, true] {
        let (mut app, track, clip, note) = fixture();
        let ctx = context();
        frame(&mut app, &ctx, vec![]);
        let lane = app.lane_bounds[&track];
        let source = &app.session.project.tracks[0].clips[0];
        let block = app.clip_block(lane, source, source.start_frame);
        let header = Pos2::new(block.center().x, block.top() + 8.0);
        click_note_or_lane(&mut app, &ctx, header);
        assert!(app.timeline_clips_focused);
        let open_at = if with_toggle {
            app.timeline_editor.toggle_bounds.center()
        } else {
            header
        };
        frame(
            &mut app,
            &ctx,
            vec![egui::Event::PointerMoved(open_at), button(open_at, true)],
        );
        frame(
            &mut app,
            &ctx,
            vec![
                button(open_at, false),
                egui::Event::Key {
                    key: egui::Key::A,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::COMMAND,
                },
            ],
        );
        assert!(app.timeline_editor_visible());
        assert!(!app.timeline_clips_focused);
        assert_eq!(
            app.midi_editor.selected_notes(),
            &HashSet::from([(clip, note)])
        );
        frame(&mut app, &ctx, vec![egui::Event::Copy]);
        assert!(app.note_clipboard_token().is_some());
        assert!(app.clip_clipboard.is_none());
    }
}

#[test]
fn closing_the_lower_midi_editor_restores_arrangement_shortcuts() {
    let (mut app, track, clip, _) = fixture();
    let mut second = app.session.project.tracks[0].clips[0].clone();
    second.id = Id::new_v4();
    second.start_frame = second.end();
    app.session.project.tracks[0].clips.push(second.clone());
    let ctx = context();
    app.open_clip_editor(clip, track, &ctx);
    frame(&mut app, &ctx, vec![]);
    assert_eq!(app.focused_midi_note_track(), Some(track));
    let close_at = app.timeline_editor.toggle_bounds.center();
    frame(
        &mut app,
        &ctx,
        vec![egui::Event::PointerMoved(close_at), button(close_at, true)],
    );
    frame(
        &mut app,
        &ctx,
        vec![
            button(close_at, false),
            egui::Event::Key {
                key: egui::Key::A,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::COMMAND,
            },
        ],
    );
    assert!(!app.timeline_editor_visible());
    assert!(app.timeline_clips_focused);
    assert_eq!(app.selected_clips, HashSet::from([clip, second.id]));
    assert!(app.midi_editor.selected_notes().is_empty());
    frame(&mut app, &ctx, vec![egui::Event::Copy]);
    assert_eq!(app.clip_clipboard.as_ref().unwrap().clips.len(), 2);
    assert!(!app.dirty);
}

#[test]
fn select_all_follows_piano_roll_and_timeline_focus() {
    let (mut app, track, clip, note) = fixture();
    let hidden = Id::new_v4();
    let mut source = pattern(&app).clone();
    source.notes[0].pitch = 69;
    source.notes.push(MidiNote {
        id: hidden,
        start_tick: 0,
        length_ticks: 480,
        pitch: 68,
        velocity: 100,
    });
    app.session
        .project
        .edit(Edit::ReplaceMidiPattern {
            clip_id: clip,
            pattern: source,
        })
        .unwrap();
    let start = app.session.project.midi_frame(960);
    let length = app.session.project.midi_frame(2880);
    let far = Id::new_v4();
    let other = Id::new_v4();
    let original = app.session.project.tracks[0].clips[0].clone();
    app.session.project.tracks[0].clips.push(Clip {
        id: far,
        source_offset_frame: start,
        length_frames: length,
        start_frame: frames(600.0),
        ..original.clone()
    });
    app.session.project.add_midi_track().unwrap();
    app.session.project.tracks[1].clips.push(Clip {
        id: other,
        ..original.clone()
    });
    app.session.project.validate().unwrap();
    let before = app.session.project.clone();
    let ctx = context();
    app.open_clip_editor(clip, track, &ctx);
    frame(&mut app, &ctx, vec![]);
    let pos = app.midi_editor.note_bounds[&note].center();
    click_note_or_lane(&mut app, &ctx, pos);
    let select_all = |app: &mut DawUi| {
        let modifiers = egui::Modifiers::COMMAND;
        let events = [true, false].map(|pressed| egui::Event::Key {
            key: egui::Key::A,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers,
        });
        frame(app, &ctx, events.into());
    };
    select_all(&mut app);
    assert_eq!(
        app.midi_editor.selected_notes(),
        &[(clip, hidden), (clip, note), (far, note)]
            .into_iter()
            .collect()
    );
    assert_eq!(app.selected_clips, HashSet::from([clip]));

    let lane = app.lane_bounds[&track];
    let point = app
        .clip_block(lane, &original, original.start_frame)
        .center();
    click_note_or_lane(&mut app, &ctx, point);
    select_all(&mut app);
    assert_eq!(app.selected_clips, HashSet::from([clip, far, other]));
    assert!(app.midi_editor.selected_notes().is_empty());
    assert_eq!(app.session.project, before);
    assert!(!app.dirty);
}

#[test]
fn clipboard_shortcuts_follow_timeline_and_piano_roll_focus() {
    for mac in [true, false] {
        let (mut app, track, clip, note) = fixture();
        let mut visible = pattern(&app).clone();
        visible.notes[0].pitch = 69;
        app.session
            .project
            .edit(Edit::ReplaceMidiPattern {
                clip_id: clip,
                pattern: visible,
            })
            .unwrap();
        let ctx = context();
        ctx.set_os(if mac {
            egui::os::OperatingSystem::Mac
        } else {
            egui::os::OperatingSystem::Windows
        });
        app.open_clip_editor(clip, track, &ctx);
        frame(&mut app, &ctx, vec![]);
        let note_position = app.midi_editor.note_bounds[&note].center();
        click_note_or_lane(&mut app, &ctx, note_position);
        let key = |action: ClipboardAction, pressed| {
            let shortcut = action.shortcut();
            egui::Event::Key {
                key: shortcut.logical_key,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers: egui::Modifiers {
                    command: true,
                    ctrl: !mac,
                    mac_cmd: mac,
                    shift: shortcut.modifiers.shift,
                    ..Default::default()
                },
            }
        };
        frame(
            &mut app,
            &ctx,
            vec![key(ClipboardAction::Copy, true), egui::Event::Copy],
        );
        assert!(app.clip_clipboard.is_none());
        let note_token = app.note_clipboard_token().unwrap().to_owned();
        app.session.project.transport.playhead_frame = app.session.project.midi_frame(1920);
        frame(
            &mut app,
            &ctx,
            vec![
                key(ClipboardAction::Paste, true),
                egui::Event::Paste(note_token.clone()),
                key(ClipboardAction::Paste, false),
            ],
        );
        assert_eq!(pattern(&app).notes.len(), 2);
        let pasted = pattern(&app).notes[1].id;
        let replace = if mac {
            key(ClipboardAction::PasteReplace, true)
        } else {
            // Winit can translate Ctrl+Shift+V into a Paste event.
            egui::Event::ModifiersChanged(egui::Modifiers {
                ctrl: true,
                command: true,
                shift: true,
                ..Default::default()
            })
        };
        frame(
            &mut app,
            &ctx,
            vec![replace, egui::Event::Paste(note_token)],
        );
        assert_eq!(pattern(&app).notes.len(), 2);
        assert_ne!(pattern(&app).notes[1].id, pasted);
        frame(
            &mut app,
            &ctx,
            vec![
                key(ClipboardAction::PasteReplace, false),
                egui::Event::ModifiersChanged(egui::Modifiers::NONE),
            ],
        );
        frame(
            &mut app,
            &ctx,
            vec![key(ClipboardAction::Cut, true), egui::Event::Cut],
        );
        assert_eq!(pattern(&app).notes[0].id, note);
        assert_eq!(pattern(&app).notes.len(), 1);

        let row = app.lane_bounds[&track];
        let current_clip = &app.session.project.tracks[0].clips[0];
        let position = app
            .clip_block(row, current_clip, current_clip.start_frame)
            .center();
        click_note_or_lane(&mut app, &ctx, position);
        frame(
            &mut app,
            &ctx,
            vec![key(ClipboardAction::Copy, true), egui::Event::Copy],
        );
        assert_eq!(app.clip_clipboard.as_ref().unwrap().clips[0].clip.id, clip);
        frame(
            &mut app,
            &ctx,
            vec![key(ClipboardAction::Cut, true), egui::Event::Cut],
        );
        assert!(app.session.project.tracks[0].clips.is_empty());
        let clip_token = app.clip_clipboard.as_ref().unwrap().token.clone();
        frame(
            &mut app,
            &ctx,
            vec![
                key(ClipboardAction::Paste, true),
                egui::Event::Paste(clip_token),
            ],
        );
        assert_eq!(app.session.project.tracks[0].clips.len(), 1);
        assert_eq!(pattern(&app).notes[0].id, note);
    }
}

#[test]
fn double_click_deletes_only_the_edited_patterns_note() {
    let (mut app, track, clip, note) = fixture();
    let original = app.session.project.tracks[0].clips[0].clone();
    app.session
        .project
        .edit(Edit::InsertClip {
            track_id: track,
            clip: Clip {
                id: Id::new_v4(),
                start_frame: original.end(),
                ..original.clone()
            },
        })
        .unwrap();
    let ctx = context();
    app.open_overview_fixture(clip, track, &ctx);
    frame(&mut app, &ctx, vec![]);
    let point = app.midi_editor.note_bounds[&note].center();
    click_note_or_lane(&mut app, &ctx, point);
    assert_eq!(pattern(&app).notes.len(), 1);
    click_note_or_lane(&mut app, &ctx, point);
    assert!(pattern(&app).notes.is_empty());
    assert_eq!(app.session.project.tracks[0].clips.len(), 2);
    let untouched = app
        .session
        .project
        .assets
        .iter()
        .find(|a| a.id == original.asset_id)
        .unwrap();
    assert_eq!(untouched.midi_pattern.as_ref().unwrap().notes.len(), 1);
}

#[test]
fn edit_reuses_timeline_ruler_loop_seek_and_toolbar_zoom() {
    let (mut app, track, clip, _) = fixture();
    app.session.project.transport.r#loop = Default::default();
    let ctx = context();
    frame(&mut app, &ctx, vec![]);
    let timeline_zoom = app.midi_editor.zoom_bounds;
    let timeline_transform = (app.zoom, app.scroll);
    app.open_overview_fixture(clip, track, &ctx);
    frame(&mut app, &ctx, vec![]);
    assert_eq!(app.midi_editor.zoom_bounds, timeline_zoom);
    let ruler = app.midi_editor.ruler_bounds;
    assert!(
        (ruler.top() - app.midi_editor.panel_bounds.top()).abs() < 0.1,
        "The overview ruler must align with the Editor options header"
    );
    assert!((ruler.height() - RULER_HEIGHT).abs() < 0.1);
    assert!((ruler.left() - app.midi_editor.grid_bounds.left()).abs() < 0.1);
    let seek = Pos2::new(ruler.left() + 180.0, ruler.bottom() - 6.0);
    click_note_or_lane(&mut app, &ctx, seek);
    assert_eq!(app.session.project.transport.playhead_frame, 36_000);
    let start = Pos2::new(ruler.left() + 240.0, ruler.top() + 5.0);
    let end = start + Vec2::new(240.0, 0.0);
    frame(
        &mut app,
        &ctx,
        vec![egui::Event::PointerMoved(start), button(start, true)],
    );
    frame(&mut app, &ctx, vec![egui::Event::PointerMoved(end)]);
    frame(&mut app, &ctx, vec![button(end, false)]);
    let region = &app.session.project.transport.r#loop;
    assert_eq!((region.start_frame, region.end_frame), (48_000, 96_000));
    assert!(app.loop_drag.is_none());
    assert!(app.dirty);
    assert_eq!((app.zoom, app.scroll), timeline_transform);
    app.set_view_mode(ViewMode::Timeline, &ctx);
    assert_eq!(app.session.project.transport.playhead_frame, 36_000);
    assert_eq!(app.session.project.transport.r#loop.end_frame, 96_000);
}

#[test]
fn pattern_edge_resize_previews_commits_and_cancels_preserving_note_timing() {
    let (mut app, track, clip, _) = fixture();
    let ctx = context();
    app.open_overview_fixture(clip, track, &ctx);
    frame(&mut app, &ctx, vec![]);
    let original = format!("{:?}", app.session.project);
    let rect = app.midi_editor.pattern_bounds;
    let start = Pos2::new(rect.right() - 1.0, rect.top() + 24.0);
    let end = start + Vec2::new(60.0, 0.0);
    frame(
        &mut app,
        &ctx,
        vec![egui::Event::PointerMoved(start), button(start, true)],
    );
    frame(&mut app, &ctx, vec![egui::Event::PointerMoved(end)]);
    assert!(app.drag.is_some());
    assert_eq!(format!("{:?}", app.session.project), original);
    assert!(!app.view_switch_enabled());
    assert!(!app.file_action_enabled(FileAction::Save));
    frame(&mut app, &ctx, vec![button(end, false)]);
    assert_eq!(pattern(&app).length_ticks, 4320);
    assert_eq!(
        app.session.project.tracks[0].clips[0].length_frames,
        108_000
    );
    let expanded_source = app.session.project.tracks[0].clips[0].asset_id;
    frame(&mut app, &ctx, vec![]);
    let rect = app.midi_editor.pattern_bounds;
    let start = Pos2::new(rect.left() + 1.0, rect.top() + 24.0);
    let end = start + Vec2::new(120.0, 0.0);
    frame(
        &mut app,
        &ctx,
        vec![egui::Event::PointerMoved(start), button(start, true)],
    );
    frame(&mut app, &ctx, vec![egui::Event::PointerMoved(end)]);
    assert_eq!(pattern(&app).notes[0].start_tick, 960);
    frame(&mut app, &ctx, vec![button(end, false)]);
    assert_eq!(pattern(&app).length_ticks, 4320);
    assert_eq!(pattern(&app).notes[0].start_tick, 960);
    assert_eq!(pattern(&app).notes[0].length_ticks, 960);
    assert_eq!(
        app.session.project.tracks[0].clips[0].asset_id,
        expanded_source
    );
    assert_eq!(
        app.session.project.tracks[0].clips[0].source_offset_frame,
        24_000
    );
    assert_eq!(app.session.project.tracks[0].clips[0].start_frame, 24_000);
    frame(&mut app, &ctx, vec![]);
    let before = format!("{:?}", app.session.project);
    let rect = app.midi_editor.pattern_bounds;
    let start = Pos2::new(rect.right() - 1.0, rect.top() + 24.0);
    let end = start + Vec2::new(60.0, 0.0);
    frame(
        &mut app,
        &ctx,
        vec![egui::Event::PointerMoved(start), button(start, true)],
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
    assert!(app.drag.is_none());
    assert_eq!(format!("{:?}", app.session.project), before);
}

#[test]
fn piano_roll_note_size_and_snapping_follow_zoom_without_a_subdivision_selector() {
    for (zoom, expected_step) in [(30.0, 960), (480.0, 60)] {
        let mut app = DawUi::default();
        let track = app.session.project.add_midi_track().unwrap();
        let clip = app.session.project.add_midi_pattern(track, 0).unwrap();
        let ctx = context();
        app.open_overview_fixture(clip, track, &ctx);
        app.midi_editor.content.zoom = zoom;
        app.midi_editor.content.clip = Some(clip);
        app.midi_editor.content.fitted = false;
        let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
        assert!(
            !shapes
                .iter()
                .any(|s| matches!(&s.shape,egui::Shape::Text(t) if t.galley.text() == "1/16"))
        );
        let grid = app.midi_editor.grid_bounds;
        let row_height = 18.0 * app.midi_editor.pitch_zoom;
        let point = Pos2::new(
            grid.left() + zoom * 0.5 * 0.35,
            grid.top() + (f32::from(127 - 64u8) + 0.5) * row_height,
        );
        draw_click(&mut app, &ctx, point);
        let note = &pattern(&app).notes[0];
        assert_eq!(note.length_ticks, expected_step);
        assert_eq!(note.start_tick % expected_step, 0);
    }
}

#[test]
fn shift_pattern_resize_is_free_and_focus_loss_cancels_the_pending_edit() {
    let (mut app, track, clip, _) = fixture();
    let ctx = context();
    app.open_overview_fixture(clip, track, &ctx);
    frame(&mut app, &ctx, vec![]);
    let rect = app.midi_editor.pattern_bounds;
    let start = Pos2::new(rect.right() - 1.0, rect.top() + 24.0);
    let end = start + Vec2::new(1.0, 0.0);
    shift_frame(
        &mut app,
        &ctx,
        vec![egui::Event::PointerMoved(start), button(start, true)],
        true,
    );
    shift_frame(&mut app, &ctx, vec![egui::Event::PointerMoved(end)], true);
    shift_frame(&mut app, &ctx, vec![button(end, false)], true);
    assert_eq!(pattern(&app).length_ticks, 3848);
    frame(&mut app, &ctx, vec![]);
    let before = format!("{:?}", app.session.project);
    let rect = app.midi_editor.pattern_bounds;
    let start = Pos2::new(rect.right() - 1.0, rect.top() + 24.0);
    let end = start + Vec2::new(60.0, 0.0);
    frame(
        &mut app,
        &ctx,
        vec![egui::Event::PointerMoved(start), button(start, true)],
    );
    frame(&mut app, &ctx, vec![egui::Event::PointerMoved(end)]);
    assert!(app.drag.is_some());
    let mut output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 800.0))),
            focused: false,
            events: vec![egui::Event::WindowFocused(false)],
            ..Default::default()
        },
        |ui| app.show(ui),
    );
    output.textures_delta.clear();
    frame(&mut app, &ctx, vec![button(end, false)]);
    assert!(app.drag.is_none());
    assert_eq!(format!("{:?}", app.session.project), before);
}

#[test]
fn drawing_in_empty_piano_roll_space_previews_and_commits_one_clip() {
    for cancel in [false, true] {
        let mut app = DawUi::default();
        let track = app.session.project.add_midi_track().unwrap();
        let neighbor = app.session.project.add_midi_pattern(track, 48_000).unwrap();
        let ctx = context();
        app.select_track(track, false);
        app.set_timeline_editor_visible(true);
        frame(&mut app, &ctx, vec![]);
        let viewport = app.midi_editor.content.bounds;
        let timeline = app.midi_editor.content.timeline(&app.session.project);
        let at = |frame| {
            Pos2::new(
                viewport.left() + timeline.pixel_at_frame(frame) as f32,
                viewport.center().y,
            )
        };
        let start = at(24_000);
        let end = at(60_000);
        assert!(viewport.contains(start) && viewport.contains(end));
        let original = app.session.project.clone();
        app.dirty = false;
        draw_frame(
            &mut app,
            &ctx,
            vec![egui::Event::PointerMoved(start), button(start, true)],
        );
        assert!(app.midi_editor.dragging());
        let shapes = frame_shapes(
            &mut app,
            &ctx,
            vec![egui::Event::PointerMoved(end)],
            Vec2::new(1280.0, 800.0),
        );
        let right = at(48_000).x;
        assert!(shapes.iter().any(|shape| matches!(
            &shape.shape, egui::Shape::Rect(rect)
                if rect.stroke.color == theme::accent(&ctx)
                    && (rect.rect.left() - start.x).abs() < 1.0
                    && (rect.rect.right() - right).abs() < 1.0
                    && rect.rect.height() >= viewport.height()
        )));
        assert_eq!(app.session.project, original);
        assert!(!app.dirty);
        if cancel {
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
        }
        frame(&mut app, &ctx, vec![button(end, false)]);
        assert!(!app.midi_editor.dragging());
        if cancel {
            assert_eq!(app.session.project, original);
            assert!(!app.dirty);
            continue;
        }
        let clips = &app.session.project.tracks[0].clips;
        let clip = clips.iter().find(|clip| clip.id != neighbor).unwrap();
        assert_eq!(clips.len(), 2);
        assert_eq!((clip.start_frame, clip.end()), (24_000, 48_000));
        assert!(clips.contains(&original.tracks[0].clips[0]));
        let pattern = app
            .session
            .project
            .assets
            .iter()
            .find(|asset| asset.id == clip.asset_id)
            .unwrap()
            .midi_pattern
            .as_ref()
            .unwrap();
        assert_eq!(pattern.notes.len(), 1);
        assert_eq!(pattern.notes[0].start_tick, 0);
        assert_eq!(pattern.notes[0].length_ticks, pattern.length_ticks);
        assert_eq!(app.selected_clip, Some(clip.id));
        assert!(app.dirty);
        app.perform_history_action(HistoryAction::Undo, &ctx);
        assert_eq!(app.session.project, original);
    }
}

#[test]
fn fast_note_click_and_backward_draw_create_clips_on_an_empty_track() {
    for target in [24_000, 12_000] {
        let mut app = DawUi::default();
        let track = app.session.project.add_midi_track().unwrap();
        let ctx = context();
        app.select_track(track, false);
        app.set_timeline_editor_visible(true);
        frame(&mut app, &ctx, vec![]);
        let viewport = app.midi_editor.content.bounds;
        let timeline = app.midi_editor.content.timeline(&app.session.project);
        let at = |frame| {
            Pos2::new(
                viewport.left() + timeline.pixel_at_frame(frame) as f32,
                viewport.center().y,
            )
        };
        let start = at(24_000);
        let end = at(target);
        draw_frame(
            &mut app,
            &ctx,
            vec![
                egui::Event::PointerMoved(start),
                button(start, true),
                egui::Event::PointerMoved(end),
                button(end, false),
            ],
        );
        let clips = &app.session.project.tracks[0].clips;
        assert_eq!(clips.len(), 1);
        assert_eq!(clips[0].start_frame, target);
        if target < 24_000 {
            assert_eq!(clips[0].end(), 24_000);
        }
        let pattern = pattern(&app);
        assert_eq!(pattern.notes.len(), 1);
        assert_eq!(pattern.notes[0].length_ticks, pattern.length_ticks);
        assert!(!app.midi_editor.dragging());
    }
}

#[test]
fn drawing_notes_previews_same_pitch_trims_and_commits_only_on_release() {
    let (mut app, track, clip, note_id) = fixture();
    let mut content = pattern(&app).clone();
    let harmony = MidiNote {
        id: Id::new_v4(),
        pitch: 64,
        velocity: 61,
        ..content.notes[0].clone()
    };
    content.notes.push(harmony.clone());
    app.edit(Edit::ReplaceMidiPattern {
        clip_id: clip,
        pattern: content,
    });
    let ctx = context();
    app.open_overview_fixture(clip, track, &ctx);
    frame(&mut app, &ctx, vec![]);
    let before = format!("{:?}", app.session.project);
    let old_asset = app.session.project.tracks[0].clips[0].asset_id;
    let harmony_position = app.midi_editor.note_bounds[&harmony.id].center();
    click_note_or_lane(&mut app, &ctx, harmony_position);
    assert_eq!(app.midi_editor.draw_velocity, harmony.velocity);
    let grid = app.midi_editor.grid_bounds;
    let y = grid.top() + f32::from(127 - 60u8) * 18.0 + 9.0;
    let start = Pos2::new(grid.left() + 60.0, y);
    let end = Pos2::new(grid.left() + 180.0, y);
    draw_frame(
        &mut app,
        &ctx,
        vec![egui::Event::PointerMoved(start), button(start, true)],
    );
    assert!(app.midi_editor.dragging());
    frame(
        &mut app,
        &ctx,
        vec![
            egui::Event::ModifiersChanged(Default::default()),
            egui::Event::PointerMoved(end),
        ],
    );
    assert_eq!(format!("{:?}", app.session.project), before);
    assert!(!app.file_action_enabled(FileAction::Save));
    frame(&mut app, &ctx, vec![button(end, false)]);
    assert!(!app.midi_editor.dragging());
    let notes = &pattern(&app).notes;
    assert!(notes.contains(&harmony));
    let retained = notes.iter().find(|n| n.id == note_id).unwrap();
    assert_eq!((retained.start_tick, retained.length_ticks), (1440, 480));
    let added = notes
        .iter()
        .find(|n| n.id != note_id && n.pitch == 60)
        .unwrap();
    assert_eq!((added.start_tick, added.length_ticks), (480, 960));
    assert_eq!(added.velocity, harmony.velocity);
    assert_ne!(app.session.project.tracks[0].clips[0].asset_id, old_asset);
    assert_eq!(
        app.session
            .project
            .assets
            .iter()
            .find(|a| a.id == old_asset)
            .unwrap()
            .midi_pattern
            .as_ref()
            .unwrap()
            .notes
            .len(),
        2
    );
    frame(&mut app, &ctx, vec![]);
    let before = format!("{:?}", app.session.project);
    let grid = app.midi_editor.grid_bounds;
    let start = Pos2::new(
        grid.left() + 360.0,
        grid.top() + f32::from(127 - 65u8) * 18.0 + 9.0,
    );
    let end = start - Vec2::new(60.0, 0.0);
    draw_frame(
        &mut app,
        &ctx,
        vec![egui::Event::PointerMoved(start), button(start, true)],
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
    assert_eq!(format!("{:?}", app.session.project), before);
}

#[test]
fn drawing_backwards_keeps_pitch_and_focus_loss_discards_the_preview() {
    let (mut app, track, clip, _) = fixture();
    let ctx = context();
    app.open_overview_fixture(clip, track, &ctx);
    frame(&mut app, &ctx, vec![]);
    let grid = app.midi_editor.grid_bounds;
    let y = grid.top() + f32::from(127 - 65u8) * 18.0 + 9.0;
    let start = Pos2::new(grid.left() + 360.0, y);
    let end = Pos2::new(grid.left() + 240.0, y - 36.0);
    draw_frame(
        &mut app,
        &ctx,
        vec![egui::Event::PointerMoved(start), button(start, true)],
    );
    frame(&mut app, &ctx, vec![egui::Event::PointerMoved(end)]);
    frame(&mut app, &ctx, vec![button(end, false)]);
    let note = pattern(&app).notes.iter().find(|n| n.pitch == 65).unwrap();
    assert_eq!((note.start_tick, note.length_ticks), (1920, 960));
    frame(&mut app, &ctx, vec![]);
    let before = format!("{:?}", app.session.project);
    let grid = app.midi_editor.grid_bounds;
    let start = Pos2::new(
        grid.left() + 60.0,
        grid.top() + f32::from(127 - 67u8) * 18.0 + 9.0,
    );
    let end = start + Vec2::new(60.0, 0.0);
    draw_frame(
        &mut app,
        &ctx,
        vec![egui::Event::PointerMoved(start), button(start, true)],
    );
    frame(&mut app, &ctx, vec![egui::Event::PointerMoved(end)]);
    let mut output = ctx.run_ui(
        egui::RawInput {
            focused: false,
            events: vec![egui::Event::WindowFocused(false)],
            ..Default::default()
        },
        |ui| app.show(ui),
    );
    output.textures_delta.clear();
    frame(&mut app, &ctx, vec![button(end, false)]);
    assert_eq!(format!("{:?}", app.session.project), before);
    assert!(!app.midi_editor.dragging());
}

#[test]
fn pressed_sampler_note_keeps_its_preview_scope_through_insertion_preparation() {
    let (mut app, track, clip, _) = fixture();
    let file = TestWav::new();
    let layer = &mut app.session.project.tracks[0]
        .instrument
        .as_mut()
        .unwrap()
        .layers[0];
    layer.oscillators.clear();
    layer.sampler = Some(Default::default());
    let layer_id = layer.id;
    app.session = app
        .session
        .with_sampler_file(track, layer_id, &file.0)
        .unwrap();
    let ctx = context();
    app.open_overview_fixture(clip, track, &ctx);
    app.midi_editor.audition_enabled = true;
    frame(&mut app, &ctx, vec![]);
    let grid = app.midi_editor.grid_bounds;
    let point = Pos2::new(
        grid.left() + 60.0,
        grid.top() + f32::from(127 - 65u8) * 18.0 + 9.0,
    );
    draw_frame(
        &mut app,
        &ctx,
        vec![egui::Event::PointerMoved(point), button(point, true)],
    );
    assert_eq!(app.chords.audition.note_requests.last(), Some(&(track, 65)));
    frame(&mut app, &ctx, vec![button(point, false)]);
    assert!(app.job.is_none() && app.background_media.running);
    assert!(pattern(&app).notes.iter().any(|note| note.pitch == 65));
    let deadline = std::time::Instant::now() + Duration::from_secs(30);
    while app.background_media.running {
        assert!(
            std::time::Instant::now() < deadline,
            "sampler preparation timed out"
        );
        std::thread::yield_now();
        frame(&mut app, &ctx, vec![]);
    }
    assert!(app.error.is_none(), "{:?}", app.error);
    assert!(pattern(&app).notes.iter().any(|note| note.pitch == 65));
    assert!(app.chords.audition.scoped());
    assert!(!app.chords.audition.allow_note_commit);
    assert_eq!(app.chords.audition.note_requests.len(), 1);
    app.stop();
}

#[test]
fn dragged_note_audition_follows_snapped_pitch_without_repeating_same_pitch() {
    for theme in settings::ColorTheme::ALL {
        for enabled in [false, true] {
            let (mut app, track, clip, note) = fixture();
            app.session.project.tracks[0].midi_options.root = Some(0);
            app.session.project.tracks[0].midi_options.snap = true;
            let ctx = context();
            app.set_settings(
                &ctx,
                settings::AppSettings {
                    theme,
                    ..Default::default()
                },
            );
            app.open_overview_fixture(clip, track, &ctx);
            app.midi_editor.audition_enabled = enabled;
            frame(&mut app, &ctx, vec![]);
            let original = app.session.project.clone();
            let view = (app.midi_editor.content.zoom, app.midi_editor.content.scroll);
            let start = app.midi_editor.note_bounds[&note].center();
            frame(
                &mut app,
                &ctx,
                vec![egui::Event::PointerMoved(start), button(start, true)],
            );
            for (dy, shift, expected) in [
                (-18.0, false, 60),
                (-36.0, false, 62),
                (-38.0, false, 62),
                (18.0, false, 59),
                (-18.0, true, 61),
            ] {
                let point = start + Vec2::new(60.0, dy);
                shift_frame(
                    &mut app,
                    &ctx,
                    vec![egui::Event::PointerMoved(point)],
                    shift,
                );
                if enabled {
                    assert_eq!(
                        app.chords.audition.note_requests.last(),
                        Some(&(track, expected))
                    );
                }
                assert_eq!(app.session.project, original);
            }
            let pitches: Vec<_> = app
                .chords
                .audition
                .note_requests
                .iter()
                .map(|(_, p)| *p)
                .collect();
            assert_eq!(
                pitches,
                if enabled {
                    vec![60, 62, 59, 61]
                } else {
                    vec![]
                }
            );
            let end = start + Vec2::new(60.0, -18.0);
            shift_frame(&mut app, &ctx, vec![button(end, false)], true);
            assert_eq!(
                pattern(&app)
                    .notes
                    .iter()
                    .find(|n| n.id == note)
                    .unwrap()
                    .pitch,
                61
            );
            assert_eq!(
                (app.midi_editor.content.zoom, app.midi_editor.content.scroll),
                view
            );
            if enabled {
                assert!(app.chords.audition.scoped());
                assert!(app.chords.audition.note_released());
            }
            assert_eq!(app.chords.audition.note_requests.len(), pitches.len());
            app.stop();
        }
    }
}

#[test]
fn timing_drags_and_edge_resizes_do_not_retrigger_note_audition() {
    for resize in [false, true] {
        let (mut app, track, clip, note) = fixture();
        let ctx = context();
        app.open_overview_fixture(clip, track, &ctx);
        app.midi_editor.audition_enabled = true;
        frame(&mut app, &ctx, vec![]);
        let rect = app.midi_editor.note_bounds[&note];
        let start = if resize {
            rect.right_center() - Vec2::new(1.0, 0.0)
        } else {
            rect.center()
        };
        let end = start + Vec2::new(60.0, if resize { -54.0 } else { 0.0 });
        frame(
            &mut app,
            &ctx,
            vec![egui::Event::PointerMoved(start), button(start, true)],
        );
        frame(&mut app, &ctx, vec![egui::Event::PointerMoved(end)]);
        frame(&mut app, &ctx, vec![button(end, false)]);
        assert_eq!(app.chords.audition.note_requests, vec![(track, 60)]);
        assert_eq!(pattern(&app).notes[0].pitch, 60);
        assert!(app.chords.audition.scoped());
        app.stop();
    }
}

#[test]
fn audition_starts_on_press_and_releases_outside_the_editor_without_retriggering() {
    let (mut app, track, clip, _) = fixture();
    let ctx = context();
    app.open_overview_fixture(clip, track, &ctx);
    app.midi_editor.audition_enabled = true;
    frame(&mut app, &ctx, vec![]);
    let grid = app.midi_editor.grid_bounds;
    let key = Pos2::new(
        grid.left() - 20.0,
        grid.top() + f32::from(127 - 65u8) * 18.0 + 9.0,
    );
    frame(
        &mut app,
        &ctx,
        vec![egui::Event::PointerMoved(key), button(key, true)],
    );
    assert_eq!(app.chords.audition.note_requests.last(), Some(&(track, 65)));
    assert!(!app.chords.audition.note_released());
    let count = app.chords.audition.note_requests.len();
    for _ in 0..40 {
        frame(&mut app, &ctx, vec![]);
    }
    assert_eq!(app.chords.audition.note_requests.len(), count);
    assert!(!app.chords.audition.note_released());
    frame(&mut app, &ctx, vec![button(Pos2::ZERO, false)]);
    assert!(app.chords.audition.note_released());
    let point = Pos2::new(grid.left() + 60.0, key.y);
    draw_frame(
        &mut app,
        &ctx,
        vec![egui::Event::PointerMoved(point), button(point, true)],
    );
    assert_eq!(app.chords.audition.note_requests.len(), count + 1);
    assert!(!app.chords.audition.note_released());
    assert!(!pattern(&app).notes.iter().any(|note| note.pitch == 65));
    frame(&mut app, &ctx, vec![button(point, false)]);
    assert!(app.chords.audition.note_released());
    assert!(pattern(&app).notes.iter().any(|note| note.pitch == 65));
    assert_eq!(app.chords.audition.note_requests.len(), count + 1);
    app.stop();
}

#[test]
fn piano_keyboard_paints_square_white_keys_and_short_black_keys() {
    check_piano_keyboard_painting(settings::ColorTheme::Dark, 193, 53, 37);
    check_piano_keyboard_painting(settings::ColorTheme::Light, 225, 58, 59);
}

fn check_piano_keyboard_painting(
    theme: settings::ColorTheme,
    pressed_white: u8,
    pressed_black: u8,
    label_gray: u8,
) {
    let (mut app, track, clip, _) = fixture();
    let ctx = context();
    app.set_settings(
        &ctx,
        settings::AppSettings {
            theme,
            ..Default::default()
        },
    );
    app.open_clip_editor(clip, track, &ctx);
    app.timeline_editor.restore_height(420.0);
    frame(&mut app, &ctx, vec![]);
    let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
    let grid = app.midi_editor.content.bounds;
    let left = grid.left() - track_overview::LABEL_WIDTH;
    let c_top = app.midi_editor.grid_bounds.top() + f32::from(127 - 60u8) * 18.0;
    let white = Rect::from_min_max(
        Pos2::new(left, c_top - 9.0),
        Pos2::new(grid.left(), c_top + 18.0),
    );
    let black = Rect::from_min_size(
        Pos2::new(left, c_top - 18.0),
        Vec2::new(track_overview::LABEL_WIDTH / 2.0, 18.0),
    );
    let key = |bounds, gray| {
        shapes
            .iter()
            .position(|shape| {
                matches!(&shape.shape, egui::Shape::Rect(rect)
                if rect.rect == bounds && rect.fill == egui::Color32::from_gray(gray)
                    && rect.corner_radius == egui::CornerRadius::ZERO)
            })
            .unwrap_or_else(|| panic!("missing gray {gray} key at {bounds:?}"))
    };
    let palette = theme::palette(&ctx);
    let white_fill = palette.piano_white_key.r();
    let black_fill = palette.piano_black_key.r();
    assert!(key(white, white_fill) < key(black, black_fill));
    let labels = shapes
        .iter()
        .filter_map(|shape| match &shape.shape {
            egui::Shape::Text(text)
                if (left..grid.left()).contains(&text.pos.x)
                    && text.pos.y >= app.midi_editor.content.bounds.top() =>
            {
                Some((text.galley.text(), text.fallback_color))
            }
            _ => None,
        })
        .collect::<Vec<_>>();
    assert!(labels.contains(&("C4", egui::Color32::from_gray(label_gray))));
    assert!(!labels.iter().any(|(name, _)| *name == "D4"));

    for (bounds, resting, pressed_fill) in [
        (white, white_fill, pressed_white),
        (black, black_fill, pressed_black),
    ] {
        let point = Pos2::new(bounds.right() - 8.0, bounds.bottom() - 5.0);
        let fill = |shapes: &[egui::epaint::ClippedShape]| {
            shapes
                .iter()
                .find_map(|shape| match &shape.shape {
                    egui::Shape::Rect(rect) if rect.rect == bounds => Some(rect.fill.r()),
                    _ => None,
                })
                .unwrap()
        };
        let pressed = frame_shapes(
            &mut app,
            &ctx,
            vec![egui::Event::PointerMoved(point), button(point, true)],
            Vec2::new(1280.0, 800.0),
        );
        assert_eq!(fill(&pressed), pressed_fill);
        let released = frame_shapes(
            &mut app,
            &ctx,
            vec![button(point, false)],
            Vec2::new(1280.0, 800.0),
        );
        assert_eq!(fill(&released), resting);
    }
}

#[test]
fn vertical_zoom_resizes_pitch_rows_without_changing_the_time_view() {
    let (mut app, track, clip, note) = fixture_at_default_zoom();
    let ctx = context();
    app.open_clip_editor(clip, track, &ctx);
    app.timeline_editor.restore_height(300.0);
    frame(&mut app, &ctx, vec![]);
    frame(&mut app, &ctx, vec![]);
    let fit = app.midi_editor.content.fit_bounds;
    let vertical = app.midi_editor.pitch_zoom_bounds;
    let horizontal = app.midi_editor.content.zoom_bounds;
    assert!(fit.right() <= vertical.left() && vertical.right() <= horizontal.left());
    assert!((fit.center().y - vertical.center().y).abs() < 1.0);
    let before = app.midi_editor.note_bounds[&note];
    assert_eq!(app.midi_editor.pitch_zoom, 0.5);
    let center_row = |app: &DawUi| {
        (app.midi_editor.content.bounds.center().y - app.midi_editor.grid_bounds.top())
            / (18.0 * app.midi_editor.pitch_zoom)
    };
    let old_center = center_row(&app);
    let old_time = (app.midi_editor.content.zoom, app.midi_editor.content.scroll);
    click_note_or_lane(
        &mut app,
        &ctx,
        Pos2::new(vertical.left() + 3.0, vertical.center().y),
    );
    assert_eq!(app.midi_editor.pitch_zoom, 0.5);
    assert_eq!(app.midi_editor.note_bounds[&note], before);
    click_note_or_lane(
        &mut app,
        &ctx,
        Pos2::new(vertical.right() - 3.0, vertical.center().y),
    );
    assert!(app.midi_editor.pitch_zoom > 1.5);
    let row_height = 18.0 * app.midi_editor.pitch_zoom;
    let after = app.midi_editor.note_bounds[&note];
    assert!((center_row(&app) - old_center).abs() < 0.1);
    assert_eq!(
        (after.left(), after.right()),
        (before.left(), before.right())
    );
    assert!((after.height() - before.height() - (row_height - 9.0)).abs() < 0.1);
    assert_eq!(
        (app.midi_editor.content.zoom, app.midi_editor.content.scroll),
        old_time
    );
    assert!(!app.dirty);
    assert_eq!(pattern(&app).notes[0].pitch, 60);

    let grid = app.midi_editor.grid_bounds;
    draw_click(
        &mut app,
        &ctx,
        Pos2::new(grid.left() + 40.0, grid.top() + 65.5 * row_height),
    );
    assert!(pattern(&app).notes.iter().any(|note| note.pitch == 62));
    assert!(ctx.input(|input| input.modifiers.is_none()));

    let from = app.midi_editor.note_bounds[&note].center();
    let to = from - Vec2::new(0.0, row_height);
    frame(
        &mut app,
        &ctx,
        vec![egui::Event::PointerMoved(from), button(from, true)],
    );
    frame(&mut app, &ctx, vec![egui::Event::PointerMoved(to)]);
    frame(&mut app, &ctx, vec![button(to, false)]);
    assert_eq!(pattern(&app).notes.len(), 2);
    assert_eq!(
        pattern(&app)
            .notes
            .iter()
            .find(|n| n.id == note)
            .unwrap()
            .pitch,
        61
    );
}

#[test]
fn editor_headphones_toggle_auditions_keys_existing_notes_and_insertions() {
    for theme in settings::ColorTheme::ALL {
        let (mut app, track, clip, note) = fixture();
        let ctx = context();
        app.set_settings(
            &ctx,
            settings::AppSettings {
                theme,
                ..Default::default()
            },
        );
        app.open_overview_fixture(clip, track, &ctx);
        frame(&mut app, &ctx, vec![]);
        let before = app.session.project.clone();
        let dirty = app.dirty;
        let toggle = app.midi_editor.audition_bounds;
        let edit = app.midi_editor.note_actions_bounds;
        assert!(toggle.left() > edit.right());
        assert_eq!(toggle.center().y, edit.center().y);
        assert!(toggle.bottom() < app.midi_editor.content.ruler.top());
        assert!(!app.midi_editor.audition_enabled);
        let note_pos = app.midi_editor.note_bounds[&note].center();
        click_note_or_lane(&mut app, &ctx, note_pos);
        assert!(app.chords.audition.note_requests.is_empty());
        click_note_or_lane(&mut app, &ctx, toggle.center());
        assert!(app.midi_editor.audition_enabled);
        let grid = app.midi_editor.grid_bounds;
        let key = Pos2::new(
            grid.left() - 20.0,
            grid.top() + f32::from(127 - 65u8) * 18.0 + 9.0,
        );
        click_note_or_lane(&mut app, &ctx, key);
        assert_eq!(app.chords.audition.note_requests.last(), Some(&(track, 65)));
        let sharp_y = grid.top() + f32::from(127 - 61u8) * 18.0 + 5.0;
        click_note_or_lane(&mut app, &ctx, Pos2::new(grid.left() - 40.0, sharp_y));
        assert_eq!(app.chords.audition.note_requests.last(), Some(&(track, 61)));
        click_note_or_lane(&mut app, &ctx, Pos2::new(grid.left() - 8.0, sharp_y));
        assert_eq!(app.chords.audition.note_requests.last(), Some(&(track, 62)));
        click_note_or_lane(&mut app, &ctx, note_pos);
        assert_eq!(app.chords.audition.note_requests.last(), Some(&(track, 60)));
        assert_eq!(app.session.project, before);
        assert_eq!(app.dirty, dirty);
        let new_note = Pos2::new(grid.left() + 60.0, key.y);
        draw_click(&mut app, &ctx, new_note);
        assert!(pattern(&app).notes.iter().any(|n| n.pitch == 65));
        assert_eq!(app.chords.audition.note_requests.last(), Some(&(track, 65)));
        let count = app.chords.audition.note_requests.len();
        click_note_or_lane(&mut app, &ctx, toggle.center());
        assert!(!app.midi_editor.audition_enabled);
        click_note_or_lane(&mut app, &ctx, key);
        assert_eq!(app.chords.audition.note_requests.len(), count);
        assert!(!app.chords.audition.preparing());
    }
}

#[test]
fn fast_note_clicks_and_draws_capture_the_press_even_when_release_is_in_the_same_frame() {
    for (delta, expected_length) in [(0.0, 120), (120.0, 960), (999.0, 3360)] {
        let (mut app, track, clip, _) = fixture();
        let ctx = context();
        app.open_overview_fixture(clip, track, &ctx);
        frame(&mut app, &ctx, vec![]);
        let grid = app.midi_editor.grid_bounds;
        let start = Pos2::new(
            grid.left() + 60.0,
            grid.top() + f32::from(127 - 65u8) * 18.0 + 9.0,
        );
        let end = start + Vec2::new(delta, 0.0);
        draw_frame(
            &mut app,
            &ctx,
            vec![
                egui::Event::PointerMoved(start),
                button(start, true),
                egui::Event::PointerMoved(end),
                button(end, false),
            ],
        );
        let note = pattern(&app).notes.iter().find(|n| n.pitch == 65).unwrap();
        assert_eq!((note.start_tick, note.length_ticks), (480, expected_length));
        assert!(!app.midi_editor.dragging());
    }
}

#[test]
fn edit_shows_only_selected_tracks_patterns_with_shared_geometry_and_contiguous_borders() {
    for color_theme in [settings::ColorTheme::Dark, settings::ColorTheme::Light] {
        let (mut app, track, first, note) = fixture();
        let source = app.session.project.tracks[0].clips[0].clone();
        let second = Clip {
            id: Id::new_v4(),
            start_frame: source.end(),
            ..source.clone()
        };
        app.session
            .project
            .edit(Edit::InsertClip {
                track_id: track,
                clip: second.clone(),
            })
            .unwrap();
        let other_track = app.session.project.add_midi_track().unwrap();
        let other_clip = app
            .session
            .project
            .add_midi_pattern(other_track, 0)
            .unwrap();
        let other_note = Id::new_v4();
        app.session
            .project
            .edit(Edit::ReplaceMidiPattern {
                clip_id: other_clip,
                pattern: MidiPattern {
                    length_ticks: 960,
                    notes: vec![MidiNote {
                        id: other_note,
                        start_tick: 0,
                        length_ticks: 960,
                        pitch: 64,
                        velocity: 100,
                    }],
                },
            })
            .unwrap();
        let ctx = context();
        app.set_settings(
            &ctx,
            settings::AppSettings {
                theme: color_theme,
                ..Default::default()
            },
        );
        app.open_overview_fixture(first, track, &ctx);
        frame(&mut app, &ctx, vec![]);
        let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
        let lane = app.midi_editor.track_bounds;
        assert!((lane.top() - app.midi_editor.ruler_bounds.bottom()).abs() < 0.1);
        assert!((lane.left() - app.midi_editor.ruler_bounds.left()).abs() < 0.1);
        assert_eq!(app.midi_editor.clip_bounds.len(), 2);
        assert!(
            !app.midi_editor
                .track_note_bounds
                .contains_key(&(other_clip, other_note))
        );
        let a = app.midi_editor.clip_bounds[&first];
        let b = app.midi_editor.clip_bounds[&second.id];
        assert!((a.right() - b.left()).abs() < 0.1);
        let note_a = app.midi_editor.track_note_bounds[&(first, note)][0];
        let note_b = app.midi_editor.track_note_bounds[&(second.id, note)][0];
        assert!(note_a.top() >= lane.bottom());
        assert!((note_a.left() - a.left() - 120.0).abs() < 0.1);
        assert!((note_b.left() - b.left() - 120.0).abs() < 0.1);
        for (block, clip, selected) in [(a, first, true), (b, second.id, false)] {
            let stroke = Stroke::new(1.0, theme::palette(&ctx).divider);
            assert_eq!(
                shapes
                    .iter()
                    .any(|s| matches!(&s.shape, egui::Shape::Rect(r)
                if r.rect.height() > 56.0 && (r.rect.left() - block.left()).abs() < 0.1
                    && (r.rect.right() - block.right()).abs() < 0.1
                    && (r.rect.top() - app.midi_editor.pattern_header_bounds[&clip].top()).abs() < 0.1
                    && (r.rect.bottom() - app.midi_editor.content.bounds.bottom()).abs() < 0.1
                    && r.stroke == stroke)), !selected
            );
        }
        let transform = (app.midi_editor.zoom, app.midi_editor.scroll);
        click_note_or_lane(&mut app, &ctx, b.center());
        assert_eq!(app.selected_clip, Some(second.id));
        assert_eq!((app.midi_editor.zoom, app.midi_editor.scroll), transform);
        let content_transform = (app.midi_editor.content.zoom, app.midi_editor.content.scroll);
        let old_note = app.midi_editor.track_note_bounds[&(second.id, note)][0];
        app.midi_editor.zoom = 120.0;
        app.midi_editor.scroll = 0.5;
        frame(&mut app, &ctx, vec![]);
        let b = app.midi_editor.clip_bounds[&second.id];
        let note_b = app.midi_editor.track_note_bounds[&(second.id, note)][0];
        assert_eq!(
            (app.midi_editor.content.zoom, app.midi_editor.content.scroll),
            content_transform
        );
        assert_eq!(note_b, old_note);
        assert!((b.left() - lane.left() - 180.0).abs() < 0.1);
    }
}

#[test]
fn editing_an_unselected_pattern_keeps_the_viewport_and_other_source_users() {
    let (mut app, track, first, note) = fixture();
    let source = app.session.project.tracks[0].clips[0].clone();
    let second = Clip {
        id: Id::new_v4(),
        start_frame: source.end(),
        ..source.clone()
    };
    app.session
        .project
        .edit(Edit::InsertClip {
            track_id: track,
            clip: second.clone(),
        })
        .unwrap();
    let ctx = context();
    app.open_overview_fixture(first, track, &ctx);
    frame(&mut app, &ctx, vec![]);
    let rect = app.midi_editor.track_note_bounds[&(second.id, note)][0];
    let start = rect.center();
    let end = start + Vec2::new(30.0, -18.0);
    let original = format!("{:?}", app.session.project);
    let transform = (app.midi_editor.zoom, app.midi_editor.scroll);
    frame(
        &mut app,
        &ctx,
        vec![egui::Event::PointerMoved(start), button(start, true)],
    );
    frame(&mut app, &ctx, vec![egui::Event::PointerMoved(end)]);
    assert!(app.midi_editor.dragging());
    assert_eq!(app.selected_clip, Some(second.id));
    assert_eq!(format!("{:?}", app.session.project), original);
    frame(&mut app, &ctx, vec![button(end, false)]);
    assert_eq!((app.midi_editor.zoom, app.midi_editor.scroll), transform);
    assert_eq!(pattern(&app).notes[0].pitch, 60);
    let edited = app.session.project.tracks[0]
        .clips
        .iter()
        .find(|c| c.id == second.id)
        .unwrap();
    assert_ne!(edited.asset_id, source.asset_id);
    let edited_pattern = app
        .session
        .project
        .assets
        .iter()
        .find(|a| a.id == edited.asset_id)
        .unwrap()
        .midi_pattern
        .as_ref()
        .unwrap()
        .clone();
    assert_eq!(
        (
            edited_pattern.notes[0].start_tick,
            edited_pattern.notes[0].pitch
        ),
        (1200, 61)
    );
    frame(&mut app, &ctx, vec![]);
    let block = app.midi_editor.clip_bounds[&first];
    let grid = app.midi_editor.grid_bounds;
    let point = Pos2::new(
        block.left() + 30.0,
        grid.top() + f32::from(127 - 64u8) * 18.0 + 9.0,
    );
    draw_click(&mut app, &ctx, point);
    assert_eq!(app.selected_clip, Some(first));
    assert_eq!(pattern(&app).notes.len(), 2);
    assert_eq!(edited_pattern.notes.len(), 1);
}

#[test]
fn looped_trimmed_patterns_show_repetitions_but_only_edit_the_first_cycle() {
    let (mut app, track, clip, note) = fixture();
    app.session.project.tracks[0].clips[0].source_offset_frame = 24_000;
    app.session.project.tracks[0].clips[0].repeat = Some(daw_core::ClipLoop {
        length_frames: 48_000,
        phase_frame: 0,
    });
    app.session.project.tracks[0].clips[0].length_frames = 120_000;
    app.session.project.validate().unwrap();
    let ctx = context();
    app.open_overview_fixture(clip, track, &ctx);
    frame(&mut app, &ctx, vec![]);
    let notes = &app.midi_editor.track_note_bounds[&(clip, note)];
    assert_eq!(notes.len(), 3);
    let lane = app.midi_editor.clip_bounds[&clip];
    for (index, rect) in notes.iter().enumerate() {
        assert!((rect.left() - lane.left() - index as f32 * 240.0).abs() < 0.1);
        assert!((rect.width() - 120.0).abs() < 0.1);
    }
    let original_point = notes[0].center() + Vec2::new(150.0, -18.0);
    let repeated_point = notes[1].center();
    let empty_repeated = repeated_point + Vec2::new(150.0, -18.0);
    let before = app.session.project.clone();
    draw_click(&mut app, &ctx, empty_repeated);
    for button_kind in [egui::PointerButton::Primary, egui::PointerButton::Secondary] {
        for pressed in [true, false] {
            frame(
                &mut app,
                &ctx,
                vec![
                    egui::Event::PointerMoved(repeated_point),
                    egui::Event::PointerButton {
                        pos: repeated_point,
                        button: button_kind,
                        pressed,
                        modifiers: Default::default(),
                    },
                ],
            );
        }
    }
    frame(&mut app, &ctx, vec![]);
    assert_eq!(
        app.session.project, before,
        "repeated notes and empty rows are read-only"
    );
    assert!(app.midi_editor.selected_notes().is_empty());

    let notes = &app.midi_editor.track_note_bounds[&(clip, note)];
    let start = notes[1].center() + Vec2::new(0.0, 5.0);
    let within_repeat = notes[1].center() - Vec2::splat(5.0);
    let within_source = notes[0].center() - Vec2::new(0.0, 5.0);
    frame(
        &mut app,
        &ctx,
        vec![egui::Event::PointerMoved(start), button(start, true)],
    );
    frame(
        &mut app,
        &ctx,
        vec![egui::Event::PointerMoved(within_repeat)],
    );
    assert!(app.midi_editor.selecting());
    assert!(app.midi_editor.selected_notes().is_empty());

    // Extend the same rectangle into the first cycle to select the source note.
    frame(
        &mut app,
        &ctx,
        vec![egui::Event::PointerMoved(within_source)],
    );
    assert_eq!(
        app.midi_editor.selected_notes(),
        &HashSet::from([(clip, note)]),
        "{start:?} to {within_source:?}, note regions {:?}",
        app.midi_editor.note_regions
    );
    frame(&mut app, &ctx, vec![button(within_source, false)]);
    assert_eq!(
        app.midi_editor.selected_notes(),
        &HashSet::from([(clip, note)])
    );
    assert_eq!(app.session.project, before);

    draw_click(&mut app, &ctx, original_point);
    let added = pattern(&app)
        .notes
        .iter()
        .find(|n| n.id != note)
        .unwrap()
        .clone();
    assert_eq!((added.start_tick, added.pitch), (2640, 61));
    frame(&mut app, &ctx, vec![]);
    assert!(app.midi_editor.track_note_bounds[&(clip, added.id)].len() >= 2);
}

#[test]
fn left_pattern_extension_moves_the_border_keeps_notes_fixed_and_clamps_at_project_start() {
    let (mut app, track, clip, note) = fixture();
    app.session.project.tracks[0].clips[0].start_frame = 48_000;
    let ctx = context();
    app.open_overview_fixture(clip, track, &ctx);
    frame(&mut app, &ctx, vec![]);
    app.midi_editor.scroll = 0.0;
    frame(&mut app, &ctx, vec![]);
    let original = format!("{:?}", app.session.project);
    let note_x = app.midi_editor.track_note_bounds[&(clip, note)][0].left();
    let block = app.midi_editor.clip_bounds[&clip];
    let start = Pos2::new(block.left() + 1.0, block.top() + 30.0);
    let end = start - Vec2::new(120.0, 0.0);
    frame(
        &mut app,
        &ctx,
        vec![egui::Event::PointerMoved(start), button(start, true)],
    );
    frame(&mut app, &ctx, vec![egui::Event::PointerMoved(end)]);
    assert_eq!(format!("{:?}", app.session.project), original);
    assert!((app.midi_editor.clip_bounds[&clip].left() - block.left() + 120.0).abs() < 0.1);
    assert!((app.midi_editor.track_note_bounds[&(clip, note)][0].left() - note_x).abs() < 0.1);
    frame(&mut app, &ctx, vec![button(end, false)]);
    let current = &app.session.project.tracks[0].clips[0];
    assert_eq!(
        (current.start_frame, current.length_frames),
        (24_000, 120_000)
    );
    assert_eq!(pattern(&app).notes[0].start_tick, 1920);
    frame(&mut app, &ctx, vec![]);
    let rect = app.midi_editor.clip_bounds[&clip];
    let start = Pos2::new(rect.left() + 1.0, rect.top() + 30.0);
    let end = start - Vec2::new(240.0, 0.0);
    frame(
        &mut app,
        &ctx,
        vec![egui::Event::PointerMoved(start), button(start, true)],
    );
    frame(&mut app, &ctx, vec![egui::Event::PointerMoved(end)]);
    frame(&mut app, &ctx, vec![button(end, false)]);
    assert_eq!(app.session.project.tracks[0].clips[0].start_frame, 0);
    assert_eq!(app.session.project.tracks[0].clips[0].end(), 144_000);
    assert!((app.midi_editor.track_note_bounds[&(clip, note)][0].left() - note_x).abs() < 0.1);
}

#[test]
fn dense_repeats_at_minimum_zoom_keep_paint_work_bounded() {
    let (mut app, track, clip, _) = fixture();
    let current = &mut app.session.project.tracks[0].clips[0];
    current.source_offset_frame = 24_000;
    current.repeat = Some(daw_core::ClipLoop {
        length_frames: 1,
        phase_frame: 0,
    });
    current.length_frames = 48_000 * 600;
    app.session.project.validate().unwrap();
    let ctx = context();
    app.open_overview_fixture(clip, track, &ctx);
    app.midi_editor.zoom = MIN_ZOOM;
    let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
    assert!(shapes.len() < 2_000);
    assert!(app.midi_editor.track_note_bounds.is_empty());
    assert!((app.midi_editor.clip_bounds[&clip].width() - 600.0).abs() < 0.1);
    app.midi_editor.zoom = MAX_ZOOM;
    frame(&mut app, &ctx, vec![]);
    assert!(app.midi_editor.clip_bounds.contains_key(&clip));
}

#[test]
fn plain_marquee_selects_pitches_without_editing_and_delete_removes_the_group() {
    let (mut app, track, clip, first) = fixture();
    let second = Id::new_v4();
    let mut content = pattern(&app).clone();
    content.notes.push(MidiNote {
        id: second,
        pitch: 64,
        ..content.notes[0].clone()
    });
    app.edit(Edit::ReplaceMidiPattern {
        clip_id: clip,
        pattern: content,
    });
    let ctx = context();
    app.open_overview_fixture(clip, track, &ctx);
    frame(&mut app, &ctx, vec![]);
    let before = format!("{:?}", app.session.project);
    let dirty = app.dirty;
    let lower = app.midi_editor.note_bounds[&first];
    let upper = app.midi_editor.note_bounds[&second];
    let start = upper.left_top() - Vec2::splat(5.0);
    let end = lower.right_bottom() + Vec2::splat(5.0);
    frame(
        &mut app,
        &ctx,
        vec![egui::Event::PointerMoved(start), button(start, true)],
    );
    frame(&mut app, &ctx, vec![egui::Event::PointerMoved(end)]);
    assert!(app.midi_editor.selecting());
    assert_eq!(
        *app.midi_editor.selected_notes(),
        HashSet::from([(clip, first), (clip, second)])
    );
    assert_eq!(format!("{:?}", app.session.project), before);
    frame(&mut app, &ctx, vec![button(end, false)]);
    assert!(!app.midi_editor.dragging());
    assert_eq!(app.dirty, dirty);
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
    assert!(pattern(&app).notes.is_empty());
    assert!(app.midi_editor.selected_notes().is_empty());
}

#[test]
fn backwards_marquee_spans_pattern_gaps_and_distinguishes_shared_note_ids() {
    let (mut app, track, first, note) = fixture();
    let source = app.session.project.tracks[0].clips[0].clone();
    let second = Clip {
        id: Id::new_v4(),
        start_frame: 120_000,
        ..source.clone()
    };
    app.session
        .project
        .edit(Edit::InsertClip {
            track_id: track,
            clip: second.clone(),
        })
        .unwrap();
    let other = app.session.project.add_midi_track().unwrap();
    let untouched = Clip {
        id: Id::new_v4(),
        ..source
    };
    app.session
        .project
        .edit(Edit::InsertClip {
            track_id: other,
            clip: untouched.clone(),
        })
        .unwrap();
    let ctx = context();
    app.open_overview_fixture(first, track, &ctx);
    frame(&mut app, &ctx, vec![]);
    let a = app.midi_editor.track_note_bounds[&(first, note)][0];
    let b = app.midi_editor.track_note_bounds[&(second.id, note)][0];
    let start = b.right_bottom() + Vec2::splat(5.0);
    let end = a.left_top() - Vec2::splat(5.0);
    // A fast backwards gesture includes both copies but excludes the other track.
    let before = format!("{:?}", app.session.project);
    frame(
        &mut app,
        &ctx,
        vec![
            egui::Event::PointerMoved(start),
            button(start, true),
            egui::Event::PointerMoved(end),
            button(end, false),
        ],
    );
    assert_eq!(
        *app.midi_editor.selected_notes(),
        HashSet::from([(first, note), (second.id, note)])
    );
    assert_eq!(format!("{:?}", app.session.project), before);
    frame(
        &mut app,
        &ctx,
        vec![egui::Event::Key {
            key: egui::Key::Backspace,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Default::default(),
        }],
    );
    for clip in &app.session.project.tracks[0].clips {
        let asset = app
            .session
            .project
            .assets
            .iter()
            .find(|a| a.id == clip.asset_id)
            .unwrap();
        assert!(asset.midi_pattern.as_ref().unwrap().notes.is_empty());
    }
    assert_eq!(
        app.session.project.tracks[1].clips[0].asset_id,
        untouched.asset_id
    );
    let original = app
        .session
        .project
        .assets
        .iter()
        .find(|a| a.id == untouched.asset_id)
        .unwrap();
    assert_eq!(original.midi_pattern.as_ref().unwrap().notes.len(), 1);
}

#[test]
fn marquee_mode_is_latched_and_cancel_restores_the_previous_selection() {
    for lose_focus in [false, true] {
        let (mut app, track, clip, note) = fixture();
        let ctx = context();
        app.open_overview_fixture(clip, track, &ctx);
        frame(&mut app, &ctx, vec![]);
        let bounds = app.midi_editor.note_bounds[&note];
        click_note_or_lane(&mut app, &ctx, bounds.center());
        let before = format!("{:?}", app.session.project);
        let start = bounds.left_top() - Vec2::splat(10.0);
        frame(
            &mut app,
            &ctx,
            vec![egui::Event::PointerMoved(start), button(start, true)],
        );
        // Pressing Command/Ctrl after the gesture starts must not turn it into drawing.
        draw_frame(
            &mut app,
            &ctx,
            vec![egui::Event::PointerMoved(start - Vec2::splat(5.0))],
        );
        assert!(app.midi_editor.selecting());
        assert!(app.midi_editor.selected_notes().is_empty());
        if lose_focus {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    focused: false,
                    events: vec![egui::Event::WindowFocused(false)],
                    ..Default::default()
                },
                |ui| app.show(ui),
            );
            output.textures_delta.clear();
        } else {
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
        frame(&mut app, &ctx, vec![button(start, false)]);
        assert!(!app.midi_editor.dragging());
        assert_eq!(
            *app.midi_editor.selected_notes(),
            HashSet::from([(clip, note)])
        );
        assert_eq!(format!("{:?}", app.session.project), before);
    }
}

#[test]
fn empty_click_clears_selection_without_drawing_and_loop_copies_select_once() {
    let (mut app, track, clip, note) = fixture();
    app.session.project.tracks[0].clips[0].repeat = Some(daw_core::ClipLoop {
        length_frames: 48_000,
        phase_frame: 0,
    });
    let ctx = context();
    app.open_overview_fixture(clip, track, &ctx);
    frame(&mut app, &ctx, vec![]);
    let copies = app.midi_editor.track_note_bounds[&(clip, note)].clone();
    let start = copies[0].left_top() - Vec2::splat(5.0);
    let end = copies[1].right_bottom() + Vec2::splat(5.0);
    let before = format!("{:?}", app.session.project);
    frame(
        &mut app,
        &ctx,
        vec![egui::Event::PointerMoved(start), button(start, true)],
    );
    frame(
        &mut app,
        &ctx,
        vec![egui::Event::PointerMoved(end), button(end, false)],
    );
    assert_eq!(
        *app.midi_editor.selected_notes(),
        HashSet::from([(clip, note)])
    );
    click_note_or_lane(&mut app, &ctx, start);
    assert!(app.midi_editor.selected_notes().is_empty());
    assert_eq!(format!("{:?}", app.session.project), before);
}

fn copy_note_frame(
    app: &mut DawUi,
    ctx: &egui::Context,
    mut events: Vec<egui::Event>,
    duplicate: bool,
    shift: bool,
) {
    let modifiers = egui::Modifiers {
        alt: duplicate && cfg!(target_os = "macos"),
        ctrl: duplicate && !cfg!(target_os = "macos"),
        command: duplicate && !cfg!(target_os = "macos"),
        shift,
        ..Default::default()
    };
    for event in &mut events {
        if let egui::Event::PointerButton {
            modifiers: value, ..
        } = event
        {
            *value = modifiers;
        }
    }
    events.insert(0, egui::Event::ModifiersChanged(modifiers));
    frame(app, ctx, events);
}
fn select_note_box(app: &mut DawUi, ctx: &egui::Context, bounds: Rect) {
    let start = bounds.left_top() - Vec2::splat(5.0);
    let end = bounds.right_bottom() + Vec2::splat(5.0);
    frame(
        app,
        ctx,
        vec![egui::Event::PointerMoved(start), button(start, true)],
    );
    frame(
        app,
        ctx,
        vec![egui::Event::PointerMoved(end), button(end, false)],
    );
    frame(app, ctx, vec![]);
}
fn pattern_for_clip(app: &DawUi, clip: Id) -> &MidiPattern {
    let asset_id = app
        .session
        .project
        .tracks
        .iter()
        .flat_map(|t| &t.clips)
        .find(|c| c.id == clip)
        .unwrap()
        .asset_id;
    app.session
        .project
        .assets
        .iter()
        .find(|a| a.id == asset_id)
        .unwrap()
        .midi_pattern
        .as_ref()
        .unwrap()
}

#[test]
fn modifier_note_drag_previews_stable_copies_and_retains_the_original_source() {
    let (mut app, track, clip, note) = fixture();
    let original = pattern(&app).clone();
    let source = app.session.project.tracks[0].clips[0].clone();
    let second = Clip {
        id: Id::new_v4(),
        start_frame: source.end(),
        ..source
    };
    app.session
        .project
        .edit(Edit::InsertClip {
            track_id: track,
            clip: second.clone(),
        })
        .unwrap();
    let ctx = context();
    app.open_overview_fixture(clip, track, &ctx);
    frame(&mut app, &ctx, vec![]);
    let before = format!("{:?}", app.session.project);
    let start = app.midi_editor.note_bounds[&note].center();
    let end = start + Vec2::new(60.0, -18.0);
    copy_note_frame(
        &mut app,
        &ctx,
        vec![egui::Event::PointerMoved(start), button(start, true)],
        true,
        false,
    );
    copy_note_frame(
        &mut app,
        &ctx,
        vec![egui::Event::PointerMoved(end)],
        true,
        false,
    );
    let selected = app.midi_editor.selected_notes().clone();
    assert_eq!(selected.len(), 1);
    let copy = selected.iter().next().unwrap().1;
    assert_ne!(copy, note);
    assert_eq!(format!("{:?}", app.session.project), before);
    assert!(!app.file_action_enabled(FileAction::Save));
    copy_note_frame(&mut app, &ctx, vec![], true, false);
    assert_eq!(app.midi_editor.selected_notes(), &selected);
    assert!(
        app.midi_editor
            .track_note_bounds
            .contains_key(&(clip, note))
    );
    assert!(
        app.midi_editor
            .track_note_bounds
            .contains_key(&(clip, copy))
    );
    copy_note_frame(&mut app, &ctx, vec![button(end, false)], true, false);
    assert!(!app.midi_editor.dragging());
    let notes = &pattern(&app).notes;
    assert_eq!(notes.len(), 2);
    assert!(notes.contains(&original.notes[0]));
    let copied = notes.iter().find(|n| n.id == copy).unwrap();
    assert_eq!(
        (
            copied.start_tick,
            copied.pitch,
            copied.length_ticks,
            copied.velocity
        ),
        (1440, 61, 960, 100)
    );
    assert_eq!(pattern_for_clip(&app, second.id), &original);
}

#[test]
fn selected_note_groups_duplicate_and_move_with_shared_time_and_pitch_offsets() {
    let (mut app, track, clip, note) = fixture();
    let mut content = pattern(&app).clone();
    let second = MidiNote {
        id: Id::new_v4(),
        start_tick: 2160,
        length_ticks: 480,
        pitch: 64,
        velocity: 37,
    };
    content.notes.push(second.clone());
    app.edit(Edit::ReplaceMidiPattern {
        clip_id: clip,
        pattern: content.clone(),
    });
    let ctx = context();
    app.open_overview_fixture(clip, track, &ctx);
    frame(&mut app, &ctx, vec![]);
    let bounds = app.midi_editor.note_bounds[&note].union(app.midi_editor.note_bounds[&second.id]);
    select_note_box(&mut app, &ctx, bounds);
    assert_eq!(app.midi_editor.selected_notes().len(), 2);
    let start = app.midi_editor.note_bounds[&second.id].center();
    let end = start + Vec2::new(60.0, -18.0);
    copy_note_frame(
        &mut app,
        &ctx,
        vec![egui::Event::PointerMoved(start), button(start, true)],
        true,
        false,
    );
    copy_note_frame(
        &mut app,
        &ctx,
        vec![egui::Event::PointerMoved(end)],
        true,
        false,
    );
    assert_eq!(pattern(&app), &content);
    copy_note_frame(&mut app, &ctx, vec![button(end, false)], true, false);
    let copies = app.midi_editor.selected_notes().clone();
    assert_eq!(copies.len(), 2);
    assert_eq!(pattern(&app).notes.len(), 4);
    for original in &content.notes {
        assert!(pattern(&app).notes.contains(original));
        assert!(
            pattern(&app)
                .notes
                .iter()
                .any(|n| copies.contains(&(clip, n.id))
                    && n.start_tick == original.start_tick + 480
                    && n.pitch == original.pitch + 1
                    && n.length_ticks == original.length_ticks
                    && n.velocity == original.velocity)
        );
    }
    frame(&mut app, &ctx, vec![]);
    let copy_id = pattern(&app)
        .notes
        .iter()
        .find(|n| copies.contains(&(clip, n.id)) && n.velocity == 37)
        .unwrap()
        .id;
    let start = app.midi_editor.note_bounds[&copy_id].center();
    let end = start + Vec2::new(-30.0, 18.0);
    copy_note_frame(
        &mut app,
        &ctx,
        vec![egui::Event::PointerMoved(start), button(start, true)],
        false,
        false,
    );
    copy_note_frame(
        &mut app,
        &ctx,
        vec![egui::Event::PointerMoved(end)],
        false,
        false,
    );
    copy_note_frame(&mut app, &ctx, vec![button(end, false)], false, false);
    assert_eq!(app.midi_editor.selected_notes(), &copies);
    assert_eq!(pattern(&app).notes.len(), 4);
    for original in &content.notes {
        assert!(pattern(&app).notes.contains(original));
        assert!(
            pattern(&app)
                .notes
                .iter()
                .any(|n| copies.contains(&(clip, n.id))
                    && n.start_tick == original.start_tick + 240
                    && n.pitch == original.pitch
                    && n.length_ticks == original.length_ticks
                    && n.velocity == original.velocity)
        );
    }
}

#[test]
fn note_group_copy_clamps_as_a_group_and_zero_displacement_is_a_no_op() {
    let (mut app, track, clip, note) = fixture();
    let mut content = pattern(&app).clone();
    let second = MidiNote {
        id: Id::new_v4(),
        start_tick: 2880,
        pitch: 64,
        ..content.notes[0].clone()
    };
    content.notes.push(second.clone());
    app.edit(Edit::ReplaceMidiPattern {
        clip_id: clip,
        pattern: content.clone(),
    });
    let ctx = context();
    app.open_overview_fixture(clip, track, &ctx);
    frame(&mut app, &ctx, vec![]);
    let bounds = app.midi_editor.note_bounds[&note].union(app.midi_editor.note_bounds[&second.id]);
    select_note_box(&mut app, &ctx, bounds);
    let start = app.midi_editor.note_bounds[&note].center();
    let end = start + Vec2::new(60.0, 0.0);
    let before = format!("{:?}", app.session.project);
    let dirty = app.dirty;
    copy_note_frame(
        &mut app,
        &ctx,
        vec![egui::Event::PointerMoved(start), button(start, true)],
        true,
        false,
    );
    copy_note_frame(
        &mut app,
        &ctx,
        vec![egui::Event::PointerMoved(end)],
        true,
        false,
    );
    copy_note_frame(&mut app, &ctx, vec![button(end, false)], true, false);
    assert_eq!(format!("{:?}", app.session.project), before);
    assert_eq!(app.dirty, dirty);
    frame(&mut app, &ctx, vec![]);
    let start = app.midi_editor.note_bounds[&note].center();
    let end = start + Vec2::new(-500.0, -2000.0);
    copy_note_frame(
        &mut app,
        &ctx,
        vec![egui::Event::PointerMoved(start), button(start, true)],
        true,
        false,
    );
    copy_note_frame(
        &mut app,
        &ctx,
        vec![egui::Event::PointerMoved(end)],
        true,
        false,
    );
    copy_note_frame(&mut app, &ctx, vec![button(end, false)], true, false);
    let copies: Vec<_> = pattern(&app)
        .notes
        .iter()
        .filter(|n| app.midi_editor.selected_notes().contains(&(clip, n.id)))
        .collect();
    assert_eq!(copies.len(), 2);
    assert!(copies.iter().any(|n| n.start_tick == 0 && n.pitch == 123));
    assert!(
        copies
            .iter()
            .any(|n| n.start_tick == 1920 && n.pitch == 127)
    );
    assert!(
        content
            .notes
            .iter()
            .all(|n| pattern(&app).notes.contains(n))
    );
}

#[test]
fn note_copy_modifier_can_change_during_drag_and_shift_bypasses_snapping() {
    for duplicate_on_release in [false, true] {
        let (mut app, track, clip, note) = fixture();
        let ctx = context();
        app.open_overview_fixture(clip, track, &ctx);
        frame(&mut app, &ctx, vec![]);
        let start = app.midi_editor.note_bounds[&note].center();
        let end = start + Vec2::new(13.0, 0.0);
        copy_note_frame(
            &mut app,
            &ctx,
            vec![egui::Event::PointerMoved(start), button(start, true)],
            false,
            true,
        );
        copy_note_frame(
            &mut app,
            &ctx,
            vec![egui::Event::PointerMoved(end)],
            true,
            true,
        );
        let copy = app.midi_editor.selected_notes().iter().next().unwrap().1;
        assert_ne!(copy, note);
        copy_note_frame(&mut app, &ctx, vec![], false, true);
        assert_eq!(
            app.midi_editor.selected_notes(),
            &HashSet::from([(clip, note)])
        );
        copy_note_frame(
            &mut app,
            &ctx,
            vec![button(end, false)],
            duplicate_on_release,
            true,
        );
        let notes = &pattern(&app).notes;
        assert_eq!(notes.len(), if duplicate_on_release { 2 } else { 1 });
        let changed = notes.iter().find(|n| n.start_tick == 1064).unwrap();
        assert_eq!(changed.id, if duplicate_on_release { copy } else { note });
        assert_eq!(
            (changed.pitch, changed.length_ticks, changed.velocity),
            (60, 960, 100)
        );
        if duplicate_on_release {
            assert!(notes.iter().any(|n| n.id == note && n.start_tick == 960));
        }
    }
}

#[test]
fn cancelling_a_note_copy_restores_sources_and_selection() {
    for lose_focus in [false, true] {
        let (mut app, track, clip, note) = fixture();
        let ctx = context();
        app.open_overview_fixture(clip, track, &ctx);
        frame(&mut app, &ctx, vec![]);
        let start = app.midi_editor.note_bounds[&note].center();
        click_note_or_lane(&mut app, &ctx, start);
        let before = format!("{:?}", app.session.project);
        let selected = app.midi_editor.selected_notes().clone();
        let end = start + Vec2::new(60.0, -18.0);
        copy_note_frame(
            &mut app,
            &ctx,
            vec![egui::Event::PointerMoved(start), button(start, true)],
            true,
            false,
        );
        copy_note_frame(
            &mut app,
            &ctx,
            vec![egui::Event::PointerMoved(end)],
            true,
            false,
        );
        assert_ne!(app.midi_editor.selected_notes(), &selected);
        if lose_focus {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    focused: false,
                    events: vec![egui::Event::WindowFocused(false)],
                    ..Default::default()
                },
                |ui| app.show(ui),
            );
            output.textures_delta.clear();
        } else {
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
        copy_note_frame(&mut app, &ctx, vec![button(end, false)], true, false);
        assert!(!app.midi_editor.dragging());
        assert_eq!(format!("{:?}", app.session.project), before);
        assert_eq!(app.midi_editor.selected_notes(), &selected);
    }
}

#[test]
fn group_note_copy_updates_patterns_once_per_clip_and_preserves_stretched_spacing() {
    let (mut app, track, first, note) = fixture();
    let source = app.session.project.tracks[0].clips[0].clone();
    app.session.project.tracks[0].clips[0].repeat = Some(daw_core::ClipLoop {
        length_frames: 48_000,
        phase_frame: 0,
    });
    let second = Clip {
        id: Id::new_v4(),
        start_frame: 96_000,
        length_frames: 192_000,
        stretch: daw_core::ClipStretch::new(1, 2),
        ..source.clone()
    };
    app.session
        .project
        .edit(Edit::InsertClip {
            track_id: track,
            clip: second.clone(),
        })
        .unwrap();
    let ctx = context();
    app.open_overview_fixture(first, track, &ctx);
    frame(&mut app, &ctx, vec![]);
    assert_eq!(app.midi_editor.track_note_bounds[&(first, note)].len(), 2);
    let a = app.midi_editor.track_note_bounds[&(first, note)][0];
    let b = app.midi_editor.track_note_bounds[&(second.id, note)][0];
    select_note_box(&mut app, &ctx, a.union(b));
    assert_eq!(app.midi_editor.selected_notes().len(), 2);
    let start = b.center();
    let end = start + Vec2::new(60.0, -18.0);
    let before = format!("{:?}", app.session.project);
    let assets = app.session.project.assets.len();
    let viewport = (app.midi_editor.zoom, app.midi_editor.scroll);
    copy_note_frame(
        &mut app,
        &ctx,
        vec![egui::Event::PointerMoved(start), button(start, true)],
        true,
        false,
    );
    copy_note_frame(
        &mut app,
        &ctx,
        vec![egui::Event::PointerMoved(end)],
        true,
        false,
    );
    assert_eq!(format!("{:?}", app.session.project), before);
    copy_note_frame(&mut app, &ctx, vec![button(end, false)], true, false);
    assert_eq!(app.selected_clip, Some(second.id));
    assert_eq!((app.midi_editor.zoom, app.midi_editor.scroll), viewport);
    assert_eq!(app.session.project.assets.len(), assets + 2);
    let selected = app.midi_editor.selected_notes();
    let mut ids = HashSet::new();
    for (clip, expected_start) in [(first, 1440), (second.id, 1200)] {
        let pattern = pattern_for_clip(&app, clip);
        assert_eq!(pattern.notes.len(), 2);
        assert!(
            pattern
                .notes
                .iter()
                .any(|n| n.id == note && n.start_tick == 960 && n.pitch == 60)
        );
        let copy = pattern
            .notes
            .iter()
            .find(|n| selected.contains(&(clip, n.id)))
            .unwrap();
        assert_eq!(
            (copy.start_tick, copy.pitch, copy.length_ticks),
            (expected_start, 61, 960)
        );
        assert!(ids.insert(copy.id));
    }
    let original = app
        .session
        .project
        .assets
        .iter()
        .find(|a| a.id == source.asset_id)
        .unwrap();
    assert_eq!(original.midi_pattern.as_ref().unwrap().notes.len(), 1);
    app.session.project.validate().unwrap();
}

#[test]
fn copy_modifier_on_a_note_edge_resizes_without_adding_a_copy() {
    let (mut app, track, clip, note) = fixture();
    let ctx = context();
    app.open_overview_fixture(clip, track, &ctx);
    frame(&mut app, &ctx, vec![]);
    let bounds = app.midi_editor.note_bounds[&note];
    let start = Pos2::new(bounds.right() - 2.0, bounds.center().y);
    let end = start + Vec2::new(30.0, 0.0);
    copy_note_frame(
        &mut app,
        &ctx,
        vec![egui::Event::PointerMoved(start), button(start, true)],
        true,
        false,
    );
    copy_note_frame(
        &mut app,
        &ctx,
        vec![egui::Event::PointerMoved(end)],
        true,
        false,
    );
    copy_note_frame(&mut app, &ctx, vec![button(end, false)], true, false);
    assert_eq!(pattern(&app).notes.len(), 1);
    assert_eq!(
        (
            pattern(&app).notes[0].id,
            pattern(&app).notes[0].length_ticks
        ),
        (note, 1200)
    );
}

#[test]
fn fast_note_drag_copy_captures_the_press_and_commits_on_release() {
    let (mut app, track, clip, note) = fixture();
    let ctx = context();
    app.open_overview_fixture(clip, track, &ctx);
    frame(&mut app, &ctx, vec![]);
    let start = app.midi_editor.note_bounds[&note].center();
    let end = start + Vec2::new(60.0, -18.0);
    copy_note_frame(
        &mut app,
        &ctx,
        vec![
            egui::Event::PointerMoved(start),
            button(start, true),
            egui::Event::PointerMoved(end),
            button(end, false),
        ],
        true,
        false,
    );
    assert_eq!(pattern(&app).notes.len(), 2);
    assert!(!app.midi_editor.dragging());
    assert!(
        pattern(&app)
            .notes
            .iter()
            .any(|n| n.id != note && n.start_tick == 1440 && n.pitch == 61)
    );
}

fn shift_note_click(app: &mut DawUi, ctx: &egui::Context, point: Pos2) {
    shift_frame(
        app,
        ctx,
        vec![egui::Event::PointerMoved(point), button(point, true)],
        true,
    );
    shift_frame(app, ctx, vec![button(point, false)], true);
    frame(app, ctx, vec![]);
}

#[test]
fn shift_click_toggles_notes_across_patterns_without_deleting_on_a_double_click() {
    let (mut app, track, first, note) = fixture();
    let source = app.session.project.tracks[0].clips[0].clone();
    let second = Clip {
        id: Id::new_v4(),
        start_frame: source.end(),
        ..source
    };
    app.session
        .project
        .edit(Edit::InsertClip {
            track_id: track,
            clip: second.clone(),
        })
        .unwrap();
    let ctx = context();
    app.open_overview_fixture(first, track, &ctx);
    frame(&mut app, &ctx, vec![]);
    let before = format!("{:?}", app.session.project);
    let dirty = app.dirty;
    let viewport = (app.midi_editor.zoom, app.midi_editor.scroll);
    let a = app.midi_editor.track_note_bounds[&(first, note)][0].center();
    let b = app.midi_editor.track_note_bounds[&(second.id, note)][0].center();
    shift_note_click(&mut app, &ctx, a);
    assert_eq!(
        app.midi_editor.selected_notes(),
        &HashSet::from([(first, note)])
    );
    shift_note_click(&mut app, &ctx, b);
    assert_eq!(
        app.midi_editor.selected_notes(),
        &HashSet::from([(first, note), (second.id, note)])
    );
    assert_eq!(app.selected_clip, Some(second.id));
    // The same position clicked twice quickly reports a double click; Shift still only toggles.
    shift_note_click(&mut app, &ctx, b);
    assert_eq!(
        app.midi_editor.selected_notes(),
        &HashSet::from([(first, note)])
    );
    shift_note_click(&mut app, &ctx, a);
    assert!(app.midi_editor.selected_notes().is_empty());
    assert_eq!(format!("{:?}", app.session.project), before);
    assert_eq!(app.dirty, dirty);
    assert_eq!((app.midi_editor.zoom, app.midi_editor.scroll), viewport);
}

#[test]
fn shift_marquee_toggles_from_its_original_selection_and_retains_notes_outside_the_box() {
    let (mut app, track, clip, first) = fixture();
    let mut content = pattern(&app).clone();
    let second = MidiNote {
        id: Id::new_v4(),
        pitch: 64,
        ..content.notes[0].clone()
    };
    let outside = MidiNote {
        id: Id::new_v4(),
        pitch: 67,
        ..content.notes[0].clone()
    };
    content.notes.extend([second.clone(), outside.clone()]);
    app.edit(Edit::ReplaceMidiPattern {
        clip_id: clip,
        pattern: content,
    });
    let ctx = context();
    app.open_overview_fixture(clip, track, &ctx);
    frame(&mut app, &ctx, vec![]);
    let a = app.midi_editor.note_bounds[&first];
    let b = app.midi_editor.note_bounds[&second.id];
    let c = app.midi_editor.note_bounds[&outside.id];
    shift_note_click(&mut app, &ctx, a.center());
    shift_note_click(&mut app, &ctx, c.center());
    let before = format!("{:?}", app.session.project);
    let start = b.left_top() - Vec2::splat(5.0);
    let end = a.right_bottom() + Vec2::splat(5.0);
    shift_frame(
        &mut app,
        &ctx,
        vec![egui::Event::PointerMoved(start), button(start, true)],
        true,
    );
    shift_frame(&mut app, &ctx, vec![egui::Event::PointerMoved(end)], true);
    let expected = HashSet::from([(clip, second.id), (clip, outside.id)]);
    assert_eq!(app.midi_editor.selected_notes(), &expected);
    shift_frame(&mut app, &ctx, vec![], true);
    assert_eq!(app.midi_editor.selected_notes(), &expected);
    // Releasing Shift during a box gesture must not change its initial toggle mode.
    shift_frame(&mut app, &ctx, vec![button(end, false)], false);
    assert_eq!(app.midi_editor.selected_notes(), &expected);
    shift_note_click(&mut app, &ctx, start);
    assert_eq!(app.midi_editor.selected_notes(), &expected);
    assert_eq!(format!("{:?}", app.session.project), before);
    // A subsequent ordinary empty click still clears the entire note selection.
    shift_frame(
        &mut app,
        &ctx,
        vec![egui::Event::PointerMoved(start), button(start, true)],
        false,
    );
    shift_frame(&mut app, &ctx, vec![button(start, false)], false);
    assert!(app.midi_editor.selected_notes().is_empty());
}

#[test]
fn shift_marquee_deduplicates_repetitions_and_cancels_back_to_the_previous_selection() {
    for cancel in [false, true] {
        let (mut app, track, first, note) = fixture();
        app.set_effects_lane_visible(false);
        let source = app.session.project.tracks[0].clips[0].clone();
        app.session.project.tracks[0].clips[0].repeat = Some(daw_core::ClipLoop {
            length_frames: 48_000,
            phase_frame: 0,
        });
        let second = Clip {
            id: Id::new_v4(),
            start_frame: source.end(),
            ..source
        };
        app.session
            .project
            .edit(Edit::InsertClip {
                track_id: track,
                clip: second.clone(),
            })
            .unwrap();
        let ctx = context();
        app.open_overview_fixture(first, track, &ctx);
        frame(&mut app, &ctx, vec![]);
        let a = app.midi_editor.track_note_bounds[&(first, note)][0];
        let b = app.midi_editor.track_note_bounds[&(second.id, note)][0];
        assert_eq!(app.midi_editor.track_note_bounds[&(first, note)].len(), 2);
        shift_note_click(&mut app, &ctx, a.center());
        let before = format!("{:?}", app.session.project);
        let start = b.right_bottom() + Vec2::splat(5.0);
        let end = a.left_top() - Vec2::splat(5.0);
        shift_frame(
            &mut app,
            &ctx,
            vec![egui::Event::PointerMoved(start), button(start, true)],
            true,
        );
        shift_frame(&mut app, &ctx, vec![egui::Event::PointerMoved(end)], true);
        assert_eq!(
            app.midi_editor.selected_notes(),
            &HashSet::from([(second.id, note)])
        );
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
        shift_frame(&mut app, &ctx, vec![button(end, false)], true);
        assert!(!app.midi_editor.dragging());
        let expected = if cancel { first } else { second.id };
        assert_eq!(
            app.midi_editor.selected_notes(),
            &HashSet::from([(expected, note)])
        );
        assert_eq!(format!("{:?}", app.session.project), before);
    }
}

#[test]
fn shift_selected_notes_still_move_as_a_group_with_free_time_adjustment() {
    let (mut app, track, clip, first) = fixture();
    let mut content = pattern(&app).clone();
    let second = MidiNote {
        id: Id::new_v4(),
        pitch: 64,
        ..content.notes[0].clone()
    };
    content.notes.push(second.clone());
    app.edit(Edit::ReplaceMidiPattern {
        clip_id: clip,
        pattern: content,
    });
    let ctx = context();
    app.open_overview_fixture(clip, track, &ctx);
    frame(&mut app, &ctx, vec![]);
    let a = app.midi_editor.note_bounds[&first].center();
    let b = app.midi_editor.note_bounds[&second.id].center();
    shift_note_click(&mut app, &ctx, a);
    shift_note_click(&mut app, &ctx, b);
    let selected = app.midi_editor.selected_notes().clone();
    assert_eq!(selected.len(), 2);
    let end = b + Vec2::new(13.0, 0.0);
    shift_frame(
        &mut app,
        &ctx,
        vec![egui::Event::PointerMoved(b), button(b, true)],
        true,
    );
    shift_frame(&mut app, &ctx, vec![egui::Event::PointerMoved(end)], true);
    assert!(pattern(&app).notes.iter().all(|n| n.start_tick == 960));
    shift_frame(&mut app, &ctx, vec![button(end, false)], true);
    assert_eq!(app.midi_editor.selected_notes(), &selected);
    assert!(pattern(&app).notes.iter().all(|n| n.start_tick == 1064));
    assert_eq!(pattern(&app).notes.len(), 2);
}

fn note_resize_fixture() -> (DawUi, Id, Id, Id, Id) {
    let (mut app, track, clip, first) = fixture();
    let mut content = pattern(&app).clone();
    let second = MidiNote {
        id: Id::new_v4(),
        start_tick: 2160,
        length_ticks: 480,
        pitch: 64,
        velocity: 37,
    };
    content.notes.push(second.clone());
    app.edit(Edit::ReplaceMidiPattern {
        clip_id: clip,
        pattern: content,
    });
    (app, track, clip, first, second.id)
}
fn note_edge(bounds: Rect, left: bool) -> Pos2 {
    Pos2::new(
        if left {
            bounds.left() + 2.0
        } else {
            bounds.right() - 2.0
        },
        bounds.center().y,
    )
}

#[test]
fn resizing_selected_note_edges_previews_the_group_and_commits_once() {
    for left in [false, true] {
        let (mut app, track, clip, first, second) = note_resize_fixture();
        let mut content = pattern(&app).clone();
        let unselected = MidiNote {
            id: Id::new_v4(),
            pitch: 67,
            ..content.notes[0].clone()
        };
        content.notes.push(unselected.clone());
        app.edit(Edit::ReplaceMidiPattern {
            clip_id: clip,
            pattern: content,
        });
        let source = app.session.project.tracks[0].clips[0].clone();
        let untouched = Clip {
            id: Id::new_v4(),
            start_frame: source.end(),
            ..source.clone()
        };
        app.session
            .project
            .edit(Edit::InsertClip {
                track_id: track,
                clip: untouched.clone(),
            })
            .unwrap();
        let ctx = context();
        app.open_overview_fixture(clip, track, &ctx);
        frame(&mut app, &ctx, vec![]);
        let bounds =
            app.midi_editor.note_bounds[&first].union(app.midi_editor.note_bounds[&second]);
        select_note_box(&mut app, &ctx, bounds);
        let selected = app.midi_editor.selected_notes().clone();
        let original = pattern(&app).clone();
        let before = format!("{:?}", app.session.project);
        let assets = app.session.project.assets.len();
        let start = note_edge(app.midi_editor.note_bounds[&first], left);
        let end = start + Vec2::new(if left { -30.0 } else { 30.0 }, -18.0);
        frame(
            &mut app,
            &ctx,
            vec![egui::Event::PointerMoved(start), button(start, true)],
        );
        frame(&mut app, &ctx, vec![egui::Event::PointerMoved(end)]);
        assert!(app.midi_editor.dragging());
        assert!(!app.file_action_enabled(FileAction::Save));
        assert_eq!(format!("{:?}", app.session.project), before);
        frame(&mut app, &ctx, vec![]);
        for id in [first, second] {
            let resized = app.midi_editor.note_bounds[&id];
            let n = original.notes.iter().find(|n| n.id == id).unwrap();
            assert!((resized.width() - (n.length_ticks as f32 / 8.0 + 30.0)).abs() < 0.1);
        }
        frame(&mut app, &ctx, vec![button(end, false)]);
        assert!(!app.midi_editor.dragging());
        assert_eq!(app.midi_editor.selected_notes(), &selected);
        assert_eq!(app.session.project.assets.len(), assets + 1);
        assert_eq!(pattern_for_clip(&app, untouched.id), &original);
        assert!(pattern(&app).notes.contains(&unselected));
        for old in original
            .notes
            .iter()
            .filter(|n| selected.contains(&(clip, n.id)))
        {
            let next = pattern(&app).notes.iter().find(|n| n.id == old.id).unwrap();
            assert_eq!(next.length_ticks, old.length_ticks + 240);
            assert_eq!(
                next.start_tick,
                if left {
                    old.start_tick - 240
                } else {
                    old.start_tick
                }
            );
            assert_eq!((next.pitch, next.velocity), (old.pitch, old.velocity));
            if left {
                assert_eq!(
                    next.start_tick + next.length_ticks,
                    old.start_tick + old.length_ticks
                );
            }
        }
        let current = &app.session.project.tracks[0].clips[0];
        assert_eq!(
            (current.start_frame, current.length_frames),
            (source.start_frame, source.length_frames)
        );
    }
}

#[test]
fn group_note_shortening_clamps_at_the_shortest_note_for_both_edges() {
    for left in [false, true] {
        let (mut app, track, clip, first, second) = note_resize_fixture();
        let ctx = context();
        app.open_overview_fixture(clip, track, &ctx);
        frame(&mut app, &ctx, vec![]);
        let bounds =
            app.midi_editor.note_bounds[&first].union(app.midi_editor.note_bounds[&second]);
        select_note_box(&mut app, &ctx, bounds);
        let original = pattern(&app).clone();
        let start = note_edge(app.midi_editor.note_bounds[&first], left);
        let end = start + Vec2::new(if left { 500.0 } else { -500.0 }, 0.0);
        frame(
            &mut app,
            &ctx,
            vec![egui::Event::PointerMoved(start), button(start, true)],
        );
        frame(&mut app, &ctx, vec![egui::Event::PointerMoved(end)]);
        frame(&mut app, &ctx, vec![button(end, false)]);
        assert_eq!(pattern(&app).notes.len(), 2);
        for old in &original.notes {
            let next = pattern(&app).notes.iter().find(|n| n.id == old.id).unwrap();
            assert_eq!(next.length_ticks, old.length_ticks - 479);
            assert_eq!(
                next.start_tick,
                if left {
                    old.start_tick + 479
                } else {
                    old.start_tick
                }
            );
        }
        assert_eq!(
            pattern(&app)
                .notes
                .iter()
                .find(|n| n.id == second)
                .unwrap()
                .length_ticks,
            1
        );
        app.session.project.validate().unwrap();
    }
}

#[test]
fn group_note_expansion_clamps_at_each_pattern_boundary_and_preserves_no_op_sources() {
    for left in [false, true] {
        let (mut app, track, clip, first, second) = note_resize_fixture();
        let mut original = pattern(&app).clone();
        let n = original.notes.iter_mut().find(|n| n.id == second).unwrap();
        n.start_tick = if left { 0 } else { 3360 };
        app.edit(Edit::ReplaceMidiPattern {
            clip_id: clip,
            pattern: original.clone(),
        });
        let ctx = context();
        app.open_overview_fixture(clip, track, &ctx);
        frame(&mut app, &ctx, vec![]);
        // Starting a box before tick zero is outside the viewport, so use Shift-click here.
        let a = app.midi_editor.note_bounds[&first].center();
        let b = app.midi_editor.note_bounds[&second].center();
        shift_note_click(&mut app, &ctx, a);
        shift_note_click(&mut app, &ctx, b);
        assert_eq!(app.midi_editor.selected_notes().len(), 2);
        let before = format!("{:?}", app.session.project);
        let dirty = app.dirty;
        let start = note_edge(app.midi_editor.note_bounds[&first], left);
        let end = start + Vec2::new(if left { -60.0 } else { 60.0 }, 0.0);
        copy_note_frame(
            &mut app,
            &ctx,
            vec![egui::Event::PointerMoved(start), button(start, true)],
            false,
            false,
        );
        copy_note_frame(
            &mut app,
            &ctx,
            vec![egui::Event::PointerMoved(end)],
            false,
            false,
        );
        copy_note_frame(&mut app, &ctx, vec![button(end, false)], false, false);
        assert_eq!(format!("{:?}", app.session.project), before);
        assert_eq!(app.dirty, dirty);
        assert_eq!(pattern(&app), &original);
        assert_eq!(app.midi_editor.selected_notes().len(), 2);
    }
}

#[test]
fn group_note_resize_handles_stretch_and_repeats_per_clip_atomically() {
    for left in [false, true] {
        let (mut app, track, first, note) = fixture();
        let source = app.session.project.tracks[0].clips[0].clone();
        app.session.project.tracks[0].clips[0].repeat = Some(daw_core::ClipLoop {
            length_frames: 48_000,
            phase_frame: 0,
        });
        let second = Clip {
            id: Id::new_v4(),
            start_frame: 96_000,
            length_frames: 192_000,
            stretch: daw_core::ClipStretch::new(1, 2),
            ..source
        };
        app.session
            .project
            .edit(Edit::InsertClip {
                track_id: track,
                clip: second.clone(),
            })
            .unwrap();
        let ctx = context();
        app.open_overview_fixture(first, track, &ctx);
        frame(&mut app, &ctx, vec![]);
        // Keep both clips visible instead of relying on a note at the viewport edge.
        app.midi_editor.content.fitted = false;
        app.midi_editor.content.zoom *= 0.5;
        frame(&mut app, &ctx, vec![]);
        let a = app.midi_editor.track_note_bounds[&(first, note)][0];
        let b = app.midi_editor.track_note_bounds[&(second.id, note)][0];
        assert_eq!(app.midi_editor.track_note_bounds[&(first, note)].len(), 2);
        select_note_box(&mut app, &ctx, a.union(b));
        let selected = app.midi_editor.selected_notes().clone();
        let before = format!("{:?}", app.session.project);
        let assets = app.session.project.assets.len();
        let start = note_edge(b, left);
        let end = start + Vec2::new(15.0, 0.0);
        frame(
            &mut app,
            &ctx,
            vec![egui::Event::PointerMoved(start), button(start, true)],
        );
        frame(&mut app, &ctx, vec![egui::Event::PointerMoved(end)]);
        assert_eq!(format!("{:?}", app.session.project), before);
        frame(&mut app, &ctx, vec![button(end, false)]);
        assert_eq!(app.session.project.assets.len(), assets + 2);
        assert_eq!(app.midi_editor.selected_notes(), &selected);
        for (clip, delta) in [(first, 240), (second.id, 120)] {
            let content = pattern_for_clip(&app, clip);
            assert_eq!(content.notes.len(), 1);
            let n = &content.notes[0];
            assert_eq!(n.id, note);
            assert_eq!(n.start_tick, if left { 960 + delta } else { 960 });
            assert_eq!(n.length_ticks, if left { 960 - delta } else { 960 + delta });
        }
        app.session.project.validate().unwrap();
    }
}

#[test]
fn group_note_resize_with_shift_and_copy_modifier_cancels_and_never_duplicates() {
    for left in [false, true] {
        for lose_focus in [false, true] {
            let (mut app, track, clip, first, second) = note_resize_fixture();
            let ctx = context();
            app.open_overview_fixture(clip, track, &ctx);
            frame(&mut app, &ctx, vec![]);
            let bounds =
                app.midi_editor.note_bounds[&first].union(app.midi_editor.note_bounds[&second]);
            select_note_box(&mut app, &ctx, bounds);
            let selected = app.midi_editor.selected_notes().clone();
            let original = pattern(&app).clone();
            let before = format!("{:?}", app.session.project);
            let start = note_edge(app.midi_editor.note_bounds[&first], left);
            let end = start + Vec2::new(13.0, 0.0);
            copy_note_frame(
                &mut app,
                &ctx,
                vec![egui::Event::PointerMoved(start), button(start, true)],
                true,
                true,
            );
            copy_note_frame(
                &mut app,
                &ctx,
                vec![egui::Event::PointerMoved(end)],
                true,
                true,
            );
            assert_eq!(format!("{:?}", app.session.project), before);
            if lose_focus {
                let mut output = ctx.run_ui(
                    egui::RawInput {
                        focused: false,
                        events: vec![egui::Event::WindowFocused(false)],
                        ..Default::default()
                    },
                    |ui| app.show(ui),
                );
                output.textures_delta.clear();
            } else {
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
            copy_note_frame(&mut app, &ctx, vec![button(end, false)], true, true);
            assert_eq!(format!("{:?}", app.session.project), before);
            assert_eq!(app.midi_editor.selected_notes(), &selected);
            assert!(!app.midi_editor.dragging());
            frame(&mut app, &ctx, vec![]);
            let start = note_edge(app.midi_editor.note_bounds[&first], left);
            let end = start + Vec2::new(13.0, 0.0);
            copy_note_frame(
                &mut app,
                &ctx,
                vec![egui::Event::PointerMoved(start), button(start, true)],
                true,
                true,
            );
            copy_note_frame(
                &mut app,
                &ctx,
                vec![egui::Event::PointerMoved(end)],
                true,
                true,
            );
            copy_note_frame(&mut app, &ctx, vec![button(end, false)], true, true);
            assert_eq!(pattern(&app).notes.len(), 2);
            assert_eq!(app.midi_editor.selected_notes(), &selected);
            for old in &original.notes {
                let next = pattern(&app).notes.iter().find(|n| n.id == old.id).unwrap();
                assert_eq!(
                    next.length_ticks,
                    if left {
                        old.length_ticks - 104
                    } else {
                        old.length_ticks + 104
                    }
                );
                assert_eq!(
                    next.start_tick,
                    if left {
                        old.start_tick + 104
                    } else {
                        old.start_tick
                    }
                );
                assert_eq!((next.pitch, next.velocity), (old.pitch, old.velocity));
            }
        }
    }
}

#[test]
fn off_grid_pattern_edges_snap_to_project_grid_after_scroll_and_stretch() {
    for zoom in [120.0, 240.0] {
        for stretched in [false, true] {
            for (edge, expand) in [
                (daw_core::ClipEdge::Left, false),
                (daw_core::ClipEdge::Left, true),
                (daw_core::ClipEdge::Right, false),
                (daw_core::ClipEdge::Right, true),
            ] {
                let (mut app, track, clip, _) = fixture();
                let current = &mut app.session.project.tracks[0].clips[0];
                current.start_frame = 10_200;
                if stretched {
                    current.stretch = daw_core::ClipStretch::new(2, 3);
                    current.length_frames = 144_000;
                }
                app.session.project.validate().unwrap();
                let original_clip = app.session.project.tracks[0].clips[0].clone();
                let ctx = context();
                app.open_overview_fixture(clip, track, &ctx);
                app.midi_editor.zoom = zoom;
                app.midi_editor.scroll = 0.025;
                frame(&mut app, &ctx, vec![]);
                let original = format!("{:?}", app.session.project);
                let block = app.midi_editor.clip_bounds[&clip];
                let edge_frame = if edge == daw_core::ClipEdge::Left {
                    original_clip.start_frame
                } else {
                    original_clip.end()
                };
                let spacing = if zoom == 120.0 { 6000 } else { 3000 };
                let increasing = (edge == daw_core::ClipEdge::Right) == expand;
                let target = (edge_frame / spacing + if increasing { 2 } else { 0 }) * spacing
                    - if increasing { 0 } else { spacing };
                let origin = Pos2::new(
                    if edge == daw_core::ClipEdge::Left {
                        block.left() + 1.0
                    } else {
                        block.right() - 1.0
                    },
                    block.top() + 30.0,
                );
                // Request a position two pixels past the line, inside the ruler's snap radius.
                let end = origin
                    + Vec2::new(
                        (target as f64 - edge_frame as f64) as f32 / 48_000.0 * zoom + 2.0,
                        0.0,
                    );
                frame(
                    &mut app,
                    &ctx,
                    vec![egui::Event::PointerMoved(origin), button(origin, true)],
                );
                frame(&mut app, &ctx, vec![egui::Event::PointerMoved(end)]);
                assert_eq!(format!("{:?}", app.session.project), original);
                let preview = app.midi_editor.clip_bounds[&clip];
                let preview_edge_x = if edge == daw_core::ClipEdge::Left {
                    preview.left()
                } else {
                    preview.right()
                };
                let target_x = app.midi_editor.track_bounds.left()
                    + (target as f64 / 48_000.0 - app.midi_editor.scroll) as f32 * zoom;
                assert!(
                    (preview_edge_x - target_x).abs() < 0.2,
                    "{preview_edge_x} != {target_x}"
                );
                frame(&mut app, &ctx, vec![button(end, false)]);
                assert!(app.error.is_none(), "{:?}", app.error);
                let result = &app.session.project.tracks[0].clips[0];
                let result_edge = if edge == daw_core::ClipEdge::Left {
                    result.start_frame
                } else {
                    result.end()
                };
                assert!(
                    result_edge.abs_diff(target) <= 19,
                    "{result_edge} != {target}"
                );
                assert_eq!(result.stretch, original_clip.stretch);
                if edge == daw_core::ClipEdge::Left {
                    assert!(result.end().abs_diff(original_clip.end()) <= 19);
                } else {
                    assert_eq!(result.start_frame, original_clip.start_frame);
                }
            }
        }
    }
}

#[test]
fn off_grid_notes_draw_move_and_resize_using_the_project_ruler_grid() {
    for stretched in [false, true] {
        for gesture in ["draw", "move", "start", "end"] {
            let (mut app, track, clip, note_id) = fixture();
            let source = app.session.project.tracks[0].clips[0].asset_id;
            let content = app
                .session
                .project
                .assets
                .iter_mut()
                .find(|a| a.id == source)
                .unwrap()
                .midi_pattern
                .as_mut()
                .unwrap();
            content.notes[0].start_tick = 1000;
            content.notes[0].length_ticks = 900;
            let current = &mut app.session.project.tracks[0].clips[0];
            current.start_frame = 10_200;
            if stretched {
                current.stretch = daw_core::ClipStretch::new(2, 3);
                current.length_frames = 144_000;
            }
            let original_clip = current.clone();
            let original_note = pattern(&app).notes[0].clone();
            let ctx = context();
            app.open_overview_fixture(clip, track, &ctx);
            app.midi_editor.content.scroll = 0.025;
            frame(&mut app, &ctx, vec![]);
            let before = format!("{:?}", app.session.project);
            let note = app.midi_editor.note_bounds[&note_id];
            let target = match gesture {
                "end" => 90_000,
                "start" => 30_000,
                "move" => 60_000,
                _ => 48_000,
            };
            let target_x = app.midi_editor.content.left
                + (target as f64 / 48_000.0 - app.midi_editor.content.scroll) as f32
                    * app.midi_editor.content.zoom;
            if gesture == "draw" {
                let point = Pos2::new(target_x + 2.0, note.center().y - 18.0);
                draw_frame(
                    &mut app,
                    &ctx,
                    vec![egui::Event::PointerMoved(point), button(point, true)],
                );
                assert_eq!(format!("{:?}", app.session.project), before);
                draw_frame(&mut app, &ctx, vec![button(point, false)]);
            } else {
                let origin = match gesture {
                    "start" => Pos2::new(note.left() + 1.0, note.center().y),
                    "end" => Pos2::new(note.right() - 1.0, note.center().y),
                    _ => note.center(),
                };
                let edge_x = if gesture == "end" {
                    note.right()
                } else {
                    note.left()
                };
                let end = origin + Vec2::new(target_x + 2.0 - edge_x, 0.0);
                frame(
                    &mut app,
                    &ctx,
                    vec![egui::Event::PointerMoved(origin), button(origin, true)],
                );
                frame(&mut app, &ctx, vec![egui::Event::PointerMoved(end)]);
                assert_eq!(format!("{:?}", app.session.project), before);
                frame(&mut app, &ctx, vec![button(end, false)]);
            }
            let result = pattern(&app)
                .notes
                .iter()
                .find(|n| {
                    if gesture == "draw" {
                        n.pitch == original_note.pitch + 1
                    } else {
                        n.id == note_id
                    }
                })
                .unwrap();
            let ticks = if gesture == "end" {
                result.start_tick + result.length_ticks
            } else {
                result.start_tick
            };
            let source_frame = app.session.project.midi_frame(ticks);
            let edge = original_clip.start_frame
                + original_clip
                    .stretch
                    .map_or(source_frame, |s| s.scale(source_frame).unwrap());
            assert!(
                edge.abs_diff(target) <= 19,
                "{gesture} / {stretched}: {edge} != {target}"
            );
            if gesture == "draw" {
                let length = app.session.project.midi_frame(result.length_ticks);
                assert_eq!(
                    original_clip
                        .stretch
                        .map_or(length, |s| s.scale(length).unwrap()),
                    3000
                );
            }
        }
    }
}

#[test]
fn oscillator_rows_share_knob_layout_and_edit_the_selected_instrument() {
    for color_theme in [settings::ColorTheme::Dark, settings::ColorTheme::Light] {
        let (mut app, track, _, _) = fixture();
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
        let shapes: Vec<_> = shapes
            .into_iter()
            .filter(|shape| {
                shape
                    .shape
                    .visual_bounding_rect()
                    .intersects(app.midi_editor.oscillator_panel_bounds)
            })
            .collect();
        let mut centers: Vec<_> = shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                egui::Shape::Circle(circle)
                    if (circle.radius - 10.0).abs() < 0.01
                        && app.midi_editor.oscillator_strip_bounds[0].contains(circle.center)
                        && circle.center.x
                            < app.midi_editor.oscillator_strip_bounds[0].center().x
                        && !app
                            .midi_editor
                            .oscillator_power_bounds
                            .iter()
                            .any(|rect| rect.contains(circle.center))
                        && !app
                            .midi_editor
                            .add_oscillator_bounds
                            .contains(circle.center) =>
                {
                    Some(circle.center)
                }
                _ => None,
            })
            .collect();
        centers.sort_by(|a, b| a.y.total_cmp(&b.y));
        assert_eq!(centers.len(), 2);
        // The shape selector occupies the old waveform row without moving Pitch/Gain.
        centers.insert(
            0,
            centers[0] - Vec2::new(0.0, knobs::CHOICE_SIZE + theme::TOOLBAR_PADDING as f32),
        );
        for (index, label) in [(1, "0"), (2, "-12.0 dB")] {
            let reference = shapes
                .iter()
                .find_map(|shape| match &shape.shape {
                    egui::Shape::Text(text) if text.galley.text() == label => {
                        let bounds = text.galley.rect.translate(text.pos.to_vec2());
                        ((bounds.center().x - centers[index].x).abs() < 0.1)
                            .then_some((bounds, text))
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("Missing reference label: {label}"));
            assert!(reference.0.bottom() <= centers[index].y - 15.0 + 0.01);
            assert!(
                Rect::from_center_size(centers[index], Vec2::splat(knobs::CHOICE_SIZE))
                    .contains_rect(reference.0),
                "Label: {:?}, center: {:?}",
                reference.0,
                centers[index]
            );
            assert_eq!(reference.1.fallback_color, theme::palette(&ctx).text);
        }
        let endpoints: Vec<_> = ["−48", "+48"]
            .into_iter()
            .map(|label| {
                let text = shapes
                    .iter()
                    .find_map(|shape| match &shape.shape {
                        egui::Shape::Text(text) if text.galley.text() == label => Some(text),
                        _ => None,
                    })
                    .unwrap_or_else(|| panic!("Missing transpose endpoint label: {label}"));
                let bounds = text.galley.rect.translate(text.pos.to_vec2());
                assert!(
                    Rect::from_center_size(centers[1], Vec2::splat(knobs::CHOICE_SIZE))
                        .contains_rect(bounds)
                );
                assert!(bounds.top() > centers[1].y + 10.0);
                assert_eq!(text.fallback_color, theme::palette(&ctx).text);
                bounds
            })
            .collect();
        assert!(endpoints[0].right() < centers[1].x);
        assert!(endpoints[1].left() > centers[1].x);
        assert!((endpoints[0].top() - endpoints[1].top()).abs() < 0.1);
        // Octave marks follow the transpose scale, independently of its one-semitone steps.
        let marks = |center| {
            shapes
                .iter()
                .filter_map(|shape| match &shape.shape {
                    egui::Shape::LineSegment { points, stroke } => {
                        let [inner, outer] = points.map(|point| point.distance(center));
                        [(11.0, 14.0), (12.0, 13.5)]
                            .into_iter()
                            .any(|(a, b)| (inner - a).abs() < 0.01 && (outer - b).abs() < 0.01)
                            .then_some((points, stroke))
                    }
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        let octave_marks = marks(centers[1]);
        assert_eq!(octave_marks.len(), 9);
        let gain_marks = marks(centers[2]);
        assert_eq!(
            gain_marks.len(),
            13,
            "enable the optional gain scale in Oscillator"
        );
        let unity: Vec<_> = gain_marks
            .iter()
            .filter(|(points, _)| (points[1] - (centers[2] - Vec2::new(0.0, 14.0))).length() < 0.01)
            .collect();
        assert_eq!(unity.len(), 1);
        let secondary = theme::palette(&ctx).secondary;
        assert_eq!(*unity[0].1, Stroke::new(1.0, secondary));
        assert_eq!(
            gain_marks
                .iter()
                .filter(|(_, stroke)| **stroke == Stroke::new(1.0, secondary.gamma_multiply(0.7)))
                .count(),
            12
        );
        for (index, (points, stroke)) in octave_marks.iter().enumerate() {
            let angle = std::f32::consts::PI * (0.75 + index as f32 / 8.0 * 1.5);
            let zero = index == 4;
            let expected = centers[1] + Vec2::angled(angle) * if zero { 14.0 } else { 13.5 };
            assert!((points[1] - expected).length() < 0.01);
            assert_eq!(stroke.width, 1.0);
            assert_eq!(
                stroke.color,
                if zero {
                    secondary
                } else {
                    secondary.gamma_multiply(0.7)
                }
            );
        }
        let waveforms: Vec<_> = shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                egui::Shape::Path(path) if path.points.len() == 129 && path.stroke.width == 1.0 => {
                    Some(path)
                }
                _ => None,
            })
            .collect();
        assert_eq!(waveforms.len(), 1, "show one cycle for the source");
        let bounds = Rect::from_points(&waveforms[0].points);
        assert!(app.midi_editor.oscillator_strip_bounds[0].contains_rect(bounds));
        assert_eq!(
            waveforms[0].stroke.color,
            egui::epaint::ColorMode::Solid(theme::accent(&ctx))
        );
        for center in &centers {
            assert!((center.x - centers[0].x).abs() < 0.1);
        }
        assert!(!shapes.iter().any(|shape| matches!(&shape.shape,
            egui::Shape::Text(text) if matches!(text.galley.text(), "Waveform" | "Pitch" | "Gain" | " semitones" | "-12.0" | " dB")
        )), "Oscillator has no parameter-name labels or separate value column");
        for label in ["−∞", "+12"] {
            let bounds = shapes
                .iter()
                .find_map(|shape| match &shape.shape {
                    egui::Shape::Text(text) if text.galley.text() == label => {
                        Some(text.galley.rect.translate(text.pos.to_vec2()))
                    }
                    _ => None,
                })
                .unwrap();
            assert!(
                Rect::from_center_size(centers[2], Vec2::splat(knobs::CHOICE_SIZE))
                    .contains_rect(bounds)
            );
            assert!(bounds.top() > centers[2].y + 10.0);
        }
        assert!(
            (centers[1].y - centers[0].y - knobs::CHOICE_SIZE - theme::TOOLBAR_PADDING as f32)
                .abs()
                < 0.1
        );
        assert!(
            (centers[2].y - centers[1].y - knobs::CHOICE_SIZE - theme::TOOLBAR_PADDING as f32)
                .abs()
                < 0.1
        );
        let assets = format!("{:?}", app.session.project.assets);
        for point in centers.into_iter().skip(1) {
            click_note_or_lane(&mut app, &ctx, point);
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
        }
        let point = |shapes: &[egui::epaint::ClippedShape], label| {
            shapes
                .iter()
                .find_map(|shape| match &shape.shape {
                    egui::Shape::Text(text) if text.galley.text() == label => {
                        Some(text.galley.rect.translate(text.pos.to_vec2()).center())
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("missing {label}"))
        };
        let selector = point(&shapes, "Sine");
        let size = Vec2::new(1280.0, 800.0);
        let choose = |app: &mut DawUi, group, label| {
            click_note_or_lane(app, &ctx, selector);
            let popup = frame_shapes(app, &ctx, vec![], size);
            assert!(point(&popup, "Basic").y < point(&popup, "Noise").y);
            assert!(!popup.iter().any(|shape| matches!(&shape.shape,
                egui::Shape::Text(text) if text.galley.text() == label)));
            let submenu = point(&popup, group);
            click_note_or_lane(app, &ctx, submenu);
            let popup = frame_shapes(app, &ctx, vec![egui::Event::PointerMoved(submenu)], size);
            click_note_or_lane(app, &ctx, point(&popup, label));
        };
        choose(&mut app, "Basic", "Saw");
        let instrument = app.session.project.tracks[0].instrument.as_ref().unwrap();
        assert_eq!(instrument.layers[0].oscillators[0].waveform, Waveform::Saw);
        assert_eq!(instrument.layers[0].oscillators[0].transpose, 1);
        assert!((instrument.layers[0].oscillators[0].gain_db + 11.9).abs() < 0.001);
        let updated = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
        for label in ["+1", "-11.9 dB"] {
            assert!(
                updated
                    .iter()
                    .any(|s| matches!(&s.shape, egui::Shape::Text(t) if t.galley.text() == label))
            );
        }
        for waveform in [
            Waveform::WhiteNoise,
            Waveform::PinkNoise,
            Waveform::BrownNoise,
        ] {
            choose(&mut app, "Noise", waveform.label());
            let oscillator = &app
                .session
                .project
                .instrument_settings(track)
                .unwrap()
                .layers[0]
                .oscillators[0];
            assert_eq!(oscillator.waveform, waveform);
            assert_eq!(oscillator.transpose, 1);
            assert!((oscillator.gain_db + 11.9).abs() < 0.001);
        }
        assert_eq!(format!("{:?}", app.session.project.assets), assets);
        assert_eq!(app.selected_track, Some(track));
        assert!(app.dirty);
    }
}

// Run identical arrangement actions through both view adapters. Keep these tests
// when changing clip_lane, snapping, resize, placement, or menu dispatch.
fn arrangement_frame(
    app: &mut DawUi,
    ctx: &egui::Context,
    mut events: Vec<egui::Event>,
    copy: bool,
) {
    let modifiers = egui::Modifiers {
        shift: true,
        alt: copy && cfg!(target_os = "macos"),
        ctrl: copy && !cfg!(target_os = "macos"),
        ..Default::default()
    };
    for event in &mut events {
        if let egui::Event::PointerButton {
            modifiers: value, ..
        } = event
        {
            *value = modifiers;
        }
    }
    events.insert(0, egui::Event::ModifiersChanged(modifiers));
    frame(app, ctx, events);
}

#[test]
fn midi_clip_gestures_keep_timeline_editor_parity_and_cancel_without_changes() {
    for mode in [
        ClipDragMode::Move,
        ClipDragMode::TrimLeft,
        ClipDragMode::TrimRight,
        ClipDragMode::LoopLeft,
        ClipDragMode::LoopRight,
        ClipDragMode::StretchRight,
    ] {
        for copy in [false, true] {
            if copy && mode != ClipDragMode::Move {
                continue;
            }
            let mut outcomes = Vec::new();
            for view in [ViewMode::Timeline, ViewMode::Edit] {
                for cancel in [false, true] {
                    let (mut app, track, clip, _) = fixture();
                    app.session.project.tracks[0].clips[0].start_frame = 48_000;
                    let original = app.session.project.tracks[0].clips[0].clone();
                    let ctx = context();
                    if view.has_track_overview() {
                        app.set_view_mode(view, &ctx);
                    }
                    frame(&mut app, &ctx, vec![]);
                    if view.has_track_overview() {
                        app.midi_editor.zoom = 120.0;
                        app.midi_editor.scroll = 0.0;
                    } else {
                        app.zoom = 120.0;
                        app.scroll = 0.0;
                    }
                    frame(&mut app, &ctx, vec![]);
                    let lane = app.lane_bounds[&track];
                    let block = if view.has_track_overview() {
                        app.midi_editor.clip_bounds[&clip]
                    } else {
                        app.clip_block(lane, &original, original.start_frame)
                    };
                    let origin = match mode {
                        ClipDragMode::Move => block.min + Vec2::new(20.0, 10.0),
                        ClipDragMode::TrimLeft => block.min + Vec2::new(1.0, 30.0),
                        ClipDragMode::LoopLeft => block.min + Vec2::new(1.0, 10.0),
                        ClipDragMode::TrimRight => {
                            Pos2::new(block.right() - 1.0, block.top() + 30.0)
                        }
                        _ => Pos2::new(block.right() - 1.0, block.top() + 10.0),
                    };
                    let delta = if mode == ClipDragMode::Move {
                        300.0
                    } else if matches!(mode, ClipDragMode::TrimLeft | ClipDragMode::LoopLeft) {
                        -60.0
                    } else {
                        60.0
                    };
                    let end = origin + Vec2::new(delta, 0.0);
                    let before = format!("{:?}", app.session.project);
                    let modifier = copy || mode == ClipDragMode::StretchRight;
                    arrangement_frame(
                        &mut app,
                        &ctx,
                        vec![egui::Event::PointerMoved(origin), button(origin, true)],
                        modifier,
                    );
                    arrangement_frame(
                        &mut app,
                        &ctx,
                        vec![egui::Event::PointerMoved(end)],
                        modifier,
                    );
                    assert_eq!(app.drag.as_ref().map(|d| d.mode), Some(mode), "{view:?}");
                    assert_eq!(format!("{:?}", app.session.project), before);
                    assert!(!app.file_action_enabled(FileAction::Save));
                    if cancel {
                        arrangement_frame(
                            &mut app,
                            &ctx,
                            vec![egui::Event::Key {
                                key: egui::Key::Escape,
                                physical_key: None,
                                pressed: true,
                                repeat: false,
                                modifiers: Default::default(),
                            }],
                            modifier,
                        );
                    }
                    arrangement_frame(&mut app, &ctx, vec![button(end, false)], modifier);
                    finish_import(&mut app, &ctx);
                    assert!(app.drag.is_none());
                    assert!(app.error.is_none(), "{view:?}/{mode:?}: {:?}", app.error);
                    if cancel {
                        assert_eq!(format!("{:?}", app.session.project), before);
                        continue;
                    }
                    assert!(app.dirty, "{view:?}/{mode:?}/copy={copy}");
                    app.session.project.validate().unwrap();
                    let clips = &app.session.project.tracks[0].clips;
                    assert_eq!(clips.len(), if copy { 2 } else { 1 });
                    if copy {
                        assert_eq!(format!("{:?}", clips[0]), format!("{original:?}"));
                        assert_ne!(clips[1].id, original.id);
                    }
                    let result = clips.iter().max_by_key(|c| c.start_frame).unwrap();
                    let source = app
                        .session
                        .project
                        .assets
                        .iter()
                        .find(|a| a.id == result.asset_id)
                        .unwrap()
                        .midi_pattern
                        .as_ref()
                        .unwrap();
                    outcomes.push((
                        result.start_frame,
                        result.length_frames,
                        result.source_offset_frame,
                        result.repeat,
                        result.stretch,
                        source.length_ticks,
                        source.notes[0].start_tick,
                    ));
                    if mode == ClipDragMode::TrimLeft {
                        assert_eq!(result.start_frame, 24_000);
                        assert_eq!(result.end(), original.end());
                        assert_eq!(
                            result.start_frame
                                + app.session.project.midi_frame(source.notes[0].start_tick),
                            72_000
                        );
                    }
                    if mode == ClipDragMode::TrimRight {
                        assert_eq!(source.length_ticks, 4800);
                    }
                    if mode == ClipDragMode::Move {
                        assert_eq!(result.start_frame, 168_000);
                        assert_eq!(source.length_ticks, 3840);
                    }
                    let clip_count = clips.len();
                    let other = if view == ViewMode::Timeline {
                        ViewMode::Edit
                    } else {
                        ViewMode::Timeline
                    };
                    app.set_view_mode(other, &ctx);
                    frame(&mut app, &ctx, vec![]);
                    assert_eq!(app.session.project.tracks[0].clips.len(), clip_count);
                }
            }
            assert!(
                outcomes.windows(2).all(|pair| pair[0] == pair[1]),
                "{mode:?}/copy={copy}"
            );
        }
    }
}

#[test]
fn empty_midi_editor_lane_creation_and_cross_view_clipboard_use_shared_actions() {
    for view in [ViewMode::Timeline, ViewMode::Edit] {
        let mut app = DawUi::default();
        let ctx = context();
        frame(&mut app, &ctx, vec![]);
        app.perform_track_action(TrackAction::AddMidi, &ctx);
        let track = app.selected_track.unwrap();
        app.set_view_mode(view, &ctx);
        frame(&mut app, &ctx, vec![]);
        if view.has_track_overview() {
            app.midi_editor.zoom = 120.0;
            app.midi_editor.scroll = 0.5;
        } else {
            app.zoom = 120.0;
            app.scroll = 0.5;
        }
        frame(&mut app, &ctx, vec![]);
        let lane = app.lane_bounds[&track];
        let point = Pos2::new(lane.left() + 120.0, lane.center().y);
        click_note_or_lane(&mut app, &ctx, point);
        assert!(app.session.project.tracks[0].clips.is_empty());
        click_note_or_lane(&mut app, &ctx, point);
        assert_eq!(app.view_mode, view);
        let clip = app.session.project.tracks[0].clips[0].clone();
        assert_eq!((clip.start_frame, clip.length_frames), (72_000, 24_000));
        assert_eq!(app.selected_clip, Some(clip.id));
        assert!(app.clip_action_enabled(ClipAction::Copy, &ctx));
        app.perform_clip_action(ClipAction::Copy, &ctx);
        let other = if view == ViewMode::Timeline {
            ViewMode::Edit
        } else {
            ViewMode::Timeline
        };
        app.set_view_mode(other, &ctx);
        app.session.project.transport.playhead_frame = 144_000;
        frame(&mut app, &ctx, vec![]);
        assert!(app.clip_action_enabled(ClipAction::Paste, &ctx));
        app.perform_clip_action(ClipAction::Paste, &ctx);
        assert_eq!(app.session.project.tracks[0].clips.len(), 2);
        let pasted = &app.session.project.tracks[0].clips[1];
        assert_ne!(pasted.id, clip.id);
        assert_eq!(
            (pasted.start_frame, pasted.asset_id),
            (144_000, clip.asset_id)
        );
        app.perform_track_action(TrackAction::Duplicate, &ctx);
        assert_eq!(app.session.project.tracks.len(), 2);
        assert!(app.session.project.tracks[1].clips.is_empty());
        assert_eq!(
            app.session.project.tracks[0].instrument,
            app.session.project.tracks[1].instrument
        );
    }
}

#[test]
fn midi_clip_context_menus_split_and_delete_in_both_views() {
    for view in [ViewMode::Timeline, ViewMode::Edit] {
        let (mut app, track, clip, _) = fixture();
        let ctx = context();
        if view == ViewMode::Edit {
            app.open_overview_fixture(clip, track, &ctx);
        }
        frame(&mut app, &ctx, vec![]);
        app.session.project.transport.playhead_frame = 48_000;
        let asset = app.session.project.tracks[0].clips[0].asset_id;
        let click_menu = |app: &mut DawUi, clip_id: Id, label: &str| {
            frame(app, &ctx, vec![]);
            let current = app
                .session
                .project
                .tracks
                .iter()
                .flat_map(|track| &track.clips)
                .find(|clip| clip.id == clip_id)
                .unwrap()
                .clone();
            let lane = app.lane_bounds[&track];
            let block = if view == ViewMode::Edit {
                app.midi_editor.clip_bounds[&current.id]
            } else {
                app.clip_block(lane, &current, current.start_frame)
            };
            let point = block.center();
            for pressed in [true, false] {
                frame(
                    app,
                    &ctx,
                    vec![
                        egui::Event::PointerMoved(point),
                        egui::Event::PointerButton {
                            pos: point,
                            button: egui::PointerButton::Secondary,
                            pressed,
                            modifiers: Default::default(),
                        },
                    ],
                );
            }
            let shapes = frame_shapes(app, &ctx, vec![], Vec2::new(1280.0, 800.0));
            let item = shapes
                .iter()
                .find_map(|s| match &s.shape {
                    egui::Shape::Text(t) if t.galley.text() == label => {
                        Some(t.pos + t.galley.size() * 0.5)
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("shared clip context action {label}"));
            click_note_or_lane(app, &ctx, item);
            assert!(app.error.is_none(), "{:?}", app.error);
        };
        click_menu(&mut app, clip, "Split");
        assert_eq!(app.session.project.tracks[0].clips.len(), 2);
        let right = app.session.project.tracks[0]
            .clips
            .iter()
            .find(|candidate| candidate.id != clip)
            .unwrap()
            .id;
        app.select_clip(right, track, false);
        click_menu(&mut app, right, "Delete");
        let clips = &app.session.project.tracks[0].clips;
        assert_eq!(clips.len(), 1);
        assert_eq!(
            (clips[0].id, clips[0].length_frames, clips[0].asset_id),
            (clip, 48_000, asset)
        );
        assert_eq!(app.view_mode, view);
    }
}

#[test]
fn layer_collapse_keeps_two_rows_track_height_and_restores_saved_presentation() {
    for color_theme in [settings::ColorTheme::Dark, settings::ColorTheme::Light] {
        let (mut app, ctx, mut layers) = layer_header_fixture();
        app.instrument_subview = crate::instrument_workspace::InstrumentSubview::Sources;
        layers[0].oscillators.resize_with(12, Default::default);
        layers.push(daw_core::InstrumentLayerSettings {
            name: "Envelope only".into(),
            envelopes: vec![daw_core::EnvelopeInstance::default()],
            ..Default::default()
        });
        app.session.project.tracks[0]
            .instrument
            .as_mut()
            .unwrap()
            .layers = layers.clone();
        app.set_settings(
            &ctx,
            settings::AppSettings {
                theme: color_theme,
                ..Default::default()
            },
        );
        frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 1400.0));
        let expanded = app.session.project.clone();
        let widths: Vec<_> = layers
            .iter()
            .map(|layer| {
                let bounds = &app.midi_editor.layer_bounds[&layer.id];
                (
                    bounds.oscillator_panel.width(),
                    bounds.envelope_panel.width(),
                )
            })
            .collect();
        for layer in &layers {
            let bounds = &app.midi_editor.layer_bounds[&layer.id];
            super::instrument_lane_toolbar::assert_toolbar(
                bounds.row,
                bounds.label,
                bounds.toolbar,
                bounds.collapse,
            );
            assert_eq!(bounds.collapse.width(), icons::TOOLBAR_BUTTON_SIZE);
            let point = bounds.collapse.center();
            app.dirty = false;
            frame_shapes(
                &mut app,
                &ctx,
                vec![egui::Event::PointerMoved(point), button(point, true)],
                Vec2::new(1280.0, 1400.0),
            );
            assert!(
                !app.session.project.tracks[0]
                    .instrument
                    .as_ref()
                    .unwrap()
                    .layers
                    .iter()
                    .find(|l| l.id == layer.id)
                    .unwrap()
                    .collapsed
            );
            assert!(!app.dirty);
            frame_shapes(
                &mut app,
                &ctx,
                vec![button(point, false)],
                Vec2::new(1280.0, 1400.0),
            );
            assert!(app.dirty);
            frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 1400.0));
        }
        let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1600.0, 800.0));
        let mut expected = expanded.clone();
        for layer in &mut expected.tracks[0].instrument.as_mut().unwrap().layers {
            layer.collapsed = true;
        }
        assert_eq!(
            serde_json::to_value(&app.session.project).unwrap(),
            serde_json::to_value(&expected).unwrap()
        );
        for (index, layer) in layers.iter().enumerate() {
            let bounds = &app.midi_editor.layer_bounds[&layer.id];
            assert_eq!(bounds.row.height(), ROW_HEIGHT);
            assert_eq!(bounds.label.height(), ROW_HEIGHT);
            assert_eq!(bounds.collapse.width(), icons::TOOLBAR_BUTTON_SIZE);
            super::instrument_lane_toolbar::assert_toolbar(
                bounds.row,
                bounds.label,
                bounds.toolbar,
                bounds.collapse,
            );
            assert_eq!(bounds.oscillator_panel.width(), widths[index].0);
            assert_eq!(bounds.envelope_panel.width(), widths[index].1);
            for panel in [bounds.oscillator_panel, bounds.envelope_panel] {
                if panel != Rect::NOTHING {
                    assert_eq!(
                        panel.height(),
                        ROW_HEIGHT - 2.0 * panels::UNIT_VERTICAL_MARGIN
                    );
                }
            }
            for strip in bounds
                .oscillators
                .iter()
                .chain(&bounds.envelope_stages)
                .filter(|r| **r != Rect::NOTHING)
            {
                assert!(strip.height() < knobs::CHOICE_SIZE);
                assert!(
                    bounds.row.y_range().contains(strip.top())
                        && bounds.row.y_range().contains(strip.bottom())
                );
            }
            if index > 0 {
                assert_eq!(
                    app.midi_editor.layer_bounds[&layers[index - 1].id]
                        .row
                        .bottom()
                        - 1.0,
                    bounds.row.top()
                );
            }
        }
        assert!(shapes.iter().any(|s| matches!(
            &s.shape, egui::Shape::Text(t) if t.galley.text() == "Osc 1"
        )));
        assert!(!shapes.iter().any(|s| matches!(&s.shape, egui::Shape::Text(t) if t.galley.text() == "5.0 ms" || t.galley.text() == "No source")));
        for label in ["No source", "No envelope", "Add source", "Add envelope"] {
            assert!(!shapes.iter().any(|s| matches!(&s.shape,
                egui::Shape::Text(t) if t.galley.text() == label)));
        }
        // Compact footers and catalog additions do not resize the layer.
        let source_power = app.midi_editor.layer_bounds[&layers[0].id].source_powers[0].center();
        click_note_or_lane(&mut app, &ctx, source_power);
        frame(&mut app, &ctx, vec![]);
        assert!(
            app.session.project.tracks[0]
                .instrument
                .as_ref()
                .unwrap()
                .layers[0]
                .oscillators[0]
                .muted
        );
        let empty = layers[2].id;
        for component in [0, 1] {
            let owner = if component == 1 {
                app.session.project.tracks[0]
                    .instrument
                    .as_ref()
                    .unwrap()
                    .envelope_lane
                    .id
            } else {
                empty
            };
            super::instrument_catalog::add_component(&mut app, &ctx, owner, component);
            if component != 1 {
                assert_eq!(
                    app.midi_editor.layer_bounds[&empty].row.height(),
                    ROW_HEIGHT
                );
            }
        }
        let added = &app.session.project.tracks[0]
            .instrument
            .as_ref()
            .unwrap()
            .layers[2];
        assert_eq!(added.oscillators.len(), 1);
        assert!(
            app.session.project.tracks[0]
                .instrument
                .as_ref()
                .unwrap()
                .envelope_lane
                .envelopes[0]
                .present
        );
        let saved = serde_json::to_vec(&app.session.project).unwrap();
        let mut reopened = DawUi {
            instrument_subview: crate::instrument_workspace::InstrumentSubview::Sources,
            ..Default::default()
        };
        reopened.session.project = serde_json::from_slice(&saved).unwrap();
        reopened.selected_track = Some(expanded.tracks[0].id);
        let fresh = context();
        reopened.set_view_mode(ViewMode::Instrument, &fresh);
        frame(&mut reopened, &fresh, vec![]);
        assert!(!reopened.dirty);
        for layer in &layers {
            assert_eq!(
                reopened.midi_editor.layer_bounds[&layer.id].row.height(),
                ROW_HEIGHT
            );
        }
        let point = reopened.midi_editor.layer_bounds[&layers[0].id]
            .collapse
            .center();
        click_note_or_lane(&mut reopened, &fresh, point);
        frame(&mut reopened, &fresh, vec![]);
        assert!(
            reopened.midi_editor.layer_bounds[&layers[0].id]
                .row
                .height()
                > ROW_HEIGHT
        );
        assert_eq!(
            reopened.midi_editor.layer_bounds[&layers[1].id]
                .row
                .height(),
            ROW_HEIGHT
        );
    }
}

#[test]
fn compact_layer_collapse_is_guarded_and_preserves_independent_unit_states_and_order() {
    let (mut app, ctx, mut layers) = layer_header_fixture();
    app.instrument_subview = crate::instrument_workspace::InstrumentSubview::Sources;
    layers[0].oscillator_collapsed = true;
    layers[0].envelopes[0].collapsed = true;
    layers[0].collapsed = true;
    layers[2].collapsed = true;
    app.session.project.tracks[0]
        .instrument
        .as_mut()
        .unwrap()
        .layers = layers.clone();
    frame(&mut app, &ctx, vec![]);
    app.dirty = false;
    let first = layers[0].id;
    let point = app.midi_editor.layer_bounds[&first].collapse.center();
    for disabled in [false, true] {
        for pressed in [true, false] {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    focused: disabled,
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 800.0))),
                    events: vec![egui::Event::PointerMoved(point), button(point, pressed)],
                    ..Default::default()
                },
                |ui| {
                    if disabled {
                        ui.disable();
                    }
                    app.show(ui);
                },
            );
            output.textures_delta.clear();
        }
        assert_eq!(
            app.session.project.tracks[0]
                .instrument
                .as_ref()
                .unwrap()
                .layers,
            layers
        );
        assert!(!app.dirty);
    }
    frame(&mut app, &ctx, vec![]);
    let bounds = &app.midi_editor.layer_bounds[&first];
    let panels = [(bounds.oscillator_panel, "Osc...")];
    let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
    for (panel, name) in panels {
        assert_eq!(
            panel.size(),
            Vec2::new(
                panels::UNIT_LEFT_HEADER_WIDTH,
                ROW_HEIGHT - 2.0 * panels::UNIT_VERTICAL_MARGIN
            )
        );
        let text = shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Text(text) if text.galley.text() == name => Some(text),
                _ => None,
            })
            .unwrap();
        assert_eq!(text.angle, -std::f32::consts::FRAC_PI_2);
        let body = Rect::from_min_max(
            panel.min + Vec2::new(1.0, panels::HEADER_HEIGHT + 1.0),
            panel.max - Vec2::splat(1.0),
        );
        assert!(body.contains_rect(text.visual_bounding_rect()));
    }
    let bounds = &app.midi_editor.layer_bounds[&first];
    // Reordering mixed heights uses actual row bounds and keeps saved states with IDs.
    let start = bounds.icon.center();
    let end = app.midi_editor.layer_bounds[&layers[2].id].row.center() + Vec2::new(0.0, 8.0);
    frame(
        &mut app,
        &ctx,
        vec![egui::Event::PointerMoved(start), button(start, true)],
    );
    frame(&mut app, &ctx, vec![egui::Event::PointerMoved(end)]);
    assert!(app.instrument_ui.dragging());
    frame(&mut app, &ctx, vec![button(end, false)]);
    frame(&mut app, &ctx, vec![]);
    let expected = vec![layers[1].clone(), layers[2].clone(), layers[0].clone()];
    assert_eq!(
        app.session.project.tracks[0]
            .instrument
            .as_ref()
            .unwrap()
            .layers,
        expected
    );
    let point = app.midi_editor.layer_bounds[&first].collapse.center();
    click_note_or_lane(&mut app, &ctx, point);
    frame(&mut app, &ctx, vec![]);
    let bounds = &app.midi_editor.layer_bounds[&first];
    assert!(bounds.row.height() > ROW_HEIGHT);
    assert_eq!(
        bounds.oscillator_panel.width(),
        panels::UNIT_LEFT_HEADER_WIDTH
    );
    app.set_view_mode(ViewMode::Timeline, &ctx);
    frame(&mut app, &ctx, vec![]);
    app.set_view_mode(ViewMode::Instrument, &ctx);
    frame(&mut app, &ctx, vec![]);
    assert_eq!(
        app.midi_editor.layer_bounds[&layers[2].id].row.height(),
        ROW_HEIGHT
    );
}

#[test]
fn scale_options_do_not_retune_existing_notes_and_drawing_uses_the_selected_scale() {
    let (mut app, track, clip, _) = fixture();
    let ctx = context();
    app.open_overview_fixture(clip, track, &ctx);
    frame(&mut app, &ctx, vec![]);
    let original = pattern(&app).clone();
    app.dirty = false;
    app.session.project.tracks[0].midi_options.root = Some(0);
    frame(&mut app, &ctx, vec![]);
    let snap = app.midi_editor.scale_snap_bounds.center();
    click_note_or_lane(&mut app, &ctx, snap);
    assert!(app.session.project.tracks[0].midi_options.snap);
    assert!(app.dirty);
    app.session.project.tracks[0].midi_options.root = Some(2);
    app.session.project.tracks[0].midi_options.scale = daw_core::MidiScale::Minor;
    frame(&mut app, &ctx, vec![]);
    assert_eq!(pattern(&app), &original);
    let grid = app.midi_editor.grid_bounds;
    let point = Pos2::new(
        grid.left() + 60.0,
        grid.top() + f32::from(127 - 61u8) * 18.0 + 9.0,
    );
    draw_frame(
        &mut app,
        &ctx,
        vec![egui::Event::PointerMoved(point), button(point, true)],
    );
    assert_eq!(
        pattern(&app),
        &original,
        "drawing is provisional until release"
    );
    frame(&mut app, &ctx, vec![button(point, false)]);
    assert!(
        pattern(&app)
            .notes
            .iter()
            .any(|n| !original.notes.contains(n) && n.pitch == 60)
    );
    assert!(pattern(&app).notes.contains(&original.notes[0]));
    assert!(app.dirty);
}

#[test]
fn scale_snapped_note_moves_keep_group_intervals_and_shift_can_bypass() {
    for (copy, shift, expected) in [(false, false, 62), (true, false, 62), (false, true, 63)] {
        let (mut app, track, clip, note) = fixture();
        let mut content = pattern(&app).clone();
        let second = MidiNote {
            id: Id::new_v4(),
            start_tick: 2160,
            length_ticks: 480,
            pitch: 64,
            velocity: 37,
        };
        content.notes.push(second.clone());
        app.edit(Edit::ReplaceMidiPattern {
            clip_id: clip,
            pattern: content.clone(),
        });
        app.session.project.tracks[0].midi_options.snap = true;
        app.session.project.tracks[0].midi_options.root = Some(0);
        let ctx = context();
        app.open_overview_fixture(clip, track, &ctx);
        frame(&mut app, &ctx, vec![]);
        let bounds =
            app.midi_editor.note_bounds[&note].union(app.midi_editor.note_bounds[&second.id]);
        select_note_box(&mut app, &ctx, bounds);
        let start = app.midi_editor.note_bounds[&note].center();
        let end = start + Vec2::new(60.0, -54.0);
        copy_note_frame(
            &mut app,
            &ctx,
            vec![egui::Event::PointerMoved(start), button(start, true)],
            copy,
            shift,
        );
        copy_note_frame(
            &mut app,
            &ctx,
            vec![egui::Event::PointerMoved(end)],
            copy,
            shift,
        );
        assert_eq!(pattern(&app), &content);
        copy_note_frame(&mut app, &ctx, vec![button(end, false)], copy, shift);
        let selected = app.midi_editor.selected_notes();
        let mut pitches: Vec<_> = pattern(&app)
            .notes
            .iter()
            .filter(|n| selected.contains(&(clip, n.id)))
            .map(|n| n.pitch)
            .collect();
        pitches.sort();
        assert_eq!(pitches, vec![expected, expected + 4]);
        assert_eq!(pattern(&app).notes.len(), if copy { 4 } else { 2 });
        if copy {
            for original in &content.notes {
                assert!(pattern(&app).notes.contains(original));
            }
        }
    }
}

#[test]
fn scale_snapping_keeps_timing_only_moves_resizes_and_cancelled_moves_at_the_original_pitch() {
    let (mut app, track, clip, note) = fixture();
    let mut original = pattern(&app).clone();
    original.notes[0].pitch = 61;
    app.edit(Edit::ReplaceMidiPattern {
        clip_id: clip,
        pattern: original.clone(),
    });
    app.session.project.tracks[0].midi_options.snap = true;
    app.session.project.tracks[0].midi_options.root = Some(0);
    let ctx = context();
    app.open_overview_fixture(clip, track, &ctx);
    frame(&mut app, &ctx, vec![]);
    let point = app.midi_editor.note_bounds[&note].center();
    let end = point + Vec2::new(60.0, 0.0);
    copy_note_frame(
        &mut app,
        &ctx,
        vec![egui::Event::PointerMoved(point), button(point, true)],
        false,
        false,
    );
    copy_note_frame(
        &mut app,
        &ctx,
        vec![egui::Event::PointerMoved(end)],
        false,
        false,
    );
    copy_note_frame(&mut app, &ctx, vec![button(end, false)], false, false);
    assert_eq!(pattern(&app).notes[0].pitch, 61);
    assert_eq!(
        pattern(&app).notes[0].start_tick,
        original.notes[0].start_tick + 480
    );
    frame(&mut app, &ctx, vec![]);
    let rect = app.midi_editor.note_bounds[&note];
    let edge = Pos2::new(rect.right() - 1.0, rect.center().y);
    let end = edge + Vec2::new(60.0, -54.0);
    copy_note_frame(
        &mut app,
        &ctx,
        vec![egui::Event::PointerMoved(edge), button(edge, true)],
        false,
        false,
    );
    copy_note_frame(
        &mut app,
        &ctx,
        vec![egui::Event::PointerMoved(end)],
        false,
        false,
    );
    copy_note_frame(&mut app, &ctx, vec![button(end, false)], false, false);
    assert_eq!(pattern(&app).notes[0].pitch, 61);
    let before = pattern(&app).clone();
    frame(&mut app, &ctx, vec![]);
    let point = app.midi_editor.note_bounds[&note].center();
    copy_note_frame(
        &mut app,
        &ctx,
        vec![egui::Event::PointerMoved(point), button(point, true)],
        false,
        false,
    );
    copy_note_frame(
        &mut app,
        &ctx,
        vec![egui::Event::PointerMoved(point + Vec2::new(0.0, -54.0))],
        false,
        false,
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
    frame(&mut app, &ctx, vec![button(point, false)]);
    assert_eq!(pattern(&app), &before);
}

#[test]
fn editor_panel_retains_full_height_and_shared_track_controls_in_both_themes() {
    for color_theme in [settings::ColorTheme::Dark, settings::ColorTheme::Light] {
        let (mut app, track, clip, _) = fixture();
        let ctx = context();
        app.set_settings(
            &ctx,
            settings::AppSettings {
                theme: color_theme,
                ..Default::default()
            },
        );
        app.open_overview_fixture(clip, track, &ctx);
        frame(&mut app, &ctx, vec![]);
        let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
        let panel = app.midi_editor.panel_bounds;
        assert_eq!(panel.width(), panels::ControlPanel::WIDTH);
        assert_eq!(panel.top(), app.midi_editor.ruler_bounds.top());
        assert_eq!(
            panel.right() + crate::track_overview::LABEL_WIDTH,
            app.midi_editor.grid_bounds.left()
        );
        assert!(panel.contains_rect(app.midi_editor.name_bounds));
        let heading = shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Text(text)
                    if text.galley.text() == "General" && panel.contains(text.pos) =>
                {
                    Some(text.pos)
                }
                _ => None,
            })
            .expect("MIDI Options General card heading");
        let card = shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Rect(rect)
                    if rect.corner_radius == egui::CornerRadius::same(10)
                        && panel.contains_rect(rect.rect)
                        && rect.rect.contains(heading) =>
                {
                    Some(rect.rect)
                }
                _ => None,
            })
            .expect("MIDI Options uses a settings card");
        for control in [
            app.midi_editor.scale_root_bounds,
            app.midi_editor.scale_mode_bounds,
            app.midi_editor.scale_snap_bounds,
            app.midi_editor.velocity_bounds,
        ] {
            assert!(control.is_positive() && card.contains_rect(control));
        }
        assert!(card.bottom() < panel.bottom());
        let content = pattern(&app).clone();
        let [mute, solo] = app.midi_editor.mix_bounds;
        click_note_or_lane(&mut app, &ctx, mute.center());
        assert!(app.session.project.tracks[0].muted);
        click_note_or_lane(&mut app, &ctx, solo.center());
        assert!(app.session.project.tracks[0].soloed);
        assert_eq!(pattern(&app), &content);
        assert!(app.dirty);
        app.selected_track = None;
        app.selected_clip = None;
        frame(&mut app, &ctx, vec![]);
        assert_eq!(panel, app.midi_editor.panel_bounds);
        let snap = app.midi_editor.scale_snap_bounds.center();
        click_note_or_lane(&mut app, &ctx, snap);
        assert!(
            !app.session.project.tracks[0].midi_options.snap,
            "no track keeps scale controls disabled"
        );
    }
}

#[test]
fn root_off_disables_scale_controls_and_selecting_a_root_enables_them() {
    let (mut app, track, clip, _) = fixture();
    let ctx = context();
    app.open_overview_fixture(clip, track, &ctx);
    frame(&mut app, &ctx, vec![]);
    let before = pattern(&app).clone();
    app.dirty = false;
    assert_eq!(app.session.project.tracks[0].midi_options.root, None);
    let snap = app.midi_editor.scale_snap_bounds.center();
    click_note_or_lane(&mut app, &ctx, snap);
    assert!(!app.session.project.tracks[0].midi_options.snap);
    let scale = app.midi_editor.scale_mode_bounds.center();
    click_note_or_lane(&mut app, &ctx, scale);
    assert!(!egui::Popup::is_any_open(&ctx));
    let root = app.midi_editor.scale_root_bounds.center();
    click_note_or_lane(&mut app, &ctx, root);
    let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
    let c = shapes
        .iter()
        .find_map(|s| match &s.shape {
            egui::Shape::Text(t) if t.galley.text() == "C" => {
                Some(t.visual_bounding_rect().center())
            }
            _ => None,
        })
        .unwrap();
    click_note_or_lane(&mut app, &ctx, c);
    assert_eq!(app.session.project.tracks[0].midi_options.root, Some(0));
    let snap = app.midi_editor.scale_snap_bounds.center();
    click_note_or_lane(&mut app, &ctx, snap);
    assert!(app.session.project.tracks[0].midi_options.snap);
    let root = app.midi_editor.scale_root_bounds.center();
    click_note_or_lane(&mut app, &ctx, root);
    let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
    let off = shapes
        .iter()
        .find_map(|s| match &s.shape {
            egui::Shape::Text(t) if t.galley.text() == "Off" => {
                Some(t.visual_bounding_rect().center())
            }
            _ => None,
        })
        .unwrap();
    click_note_or_lane(&mut app, &ctx, off);
    assert_eq!(app.session.project.tracks[0].midi_options.root, None);
    assert_eq!(
        app.session.project.tracks[0]
            .midi_options
            .snap_pitch(61, 0..=127, false),
        61
    );
    let snap = app.midi_editor.scale_snap_bounds.center();
    click_note_or_lane(&mut app, &ctx, snap);
    assert!(
        app.session.project.tracks[0].midi_options.snap,
        "Off disables the control and retains its choice"
    );
    assert_eq!(pattern(&app), &before);
    assert!(app.dirty);
}

#[test]
fn scale_selection_dims_outside_keys_and_notes_in_both_themes_without_retuning() {
    for (color_theme, white, black) in [
        (settings::ColorTheme::Dark, 218, 26),
        (settings::ColorTheme::Light, 253, 33),
    ] {
        let (mut app, track, clip, in_scale) = fixture();
        let mut content = pattern(&app).clone();
        let outside = MidiNote {
            id: Id::new_v4(),
            start_tick: 0,
            length_ticks: 240,
            pitch: 61,
            velocity: 100,
        };
        content.notes.push(outside.clone());
        app.edit(Edit::ReplaceMidiPattern {
            clip_id: clip,
            pattern: content.clone(),
        });
        let ctx = context();
        app.set_settings(
            &ctx,
            settings::AppSettings {
                theme: color_theme,
                ..Default::default()
            },
        );
        app.open_overview_fixture(clip, track, &ctx);
        frame(&mut app, &ctx, vec![]);
        app.dirty = false;
        // Highlighting is independent from snapping and does not change the source.
        for root in [None, Some(0), Some(1), None] {
            app.session.project.tracks[0].midi_options.root = root;
            let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
            let palette = theme::palette(&ctx);
            for (id, pitch) in [(in_scale, 60), (outside.id, 61)] {
                let rect = app.midi_editor.note_bounds[&id].shrink(1.0);
                let expected = if app.session.project.tracks[0]
                    .midi_options
                    .contains_pitch(pitch)
                {
                    theme::clip_colors(
                        app.session.project.tracks[0].color,
                        app.session.project.tracks[0].clips[0].color,
                    )
                    .header
                } else {
                    palette.secondary
                };
                assert!(
                    shapes
                        .iter()
                        .any(|s| matches!(&s.shape, egui::Shape::Rect(r)
                    if r.rect == rect && r.fill == expected))
                );
            }
            let grid = app.midi_editor.grid_bounds;
            let key_left = app.midi_editor.content.bounds.left() - track_overview::LABEL_WIDTH;
            for (pitch, width, normal, dimmed) in [
                (60, track_overview::LABEL_WIDTH, white, 155),
                (61, track_overview::LABEL_WIDTH / 2.0, black, 68),
            ] {
                let key_center = Pos2::new(
                    key_left + width / 2.0,
                    grid.top() + f32::from(127 - pitch) * 18.0 + 9.0,
                );
                let in_scale = app.session.project.tracks[0]
                    .midi_options
                    .contains_pitch(pitch);
                let expected = egui::Color32::from_gray(if in_scale { normal } else { dimmed });
                assert!(
                    shapes
                        .iter()
                        .any(|s| matches!(&s.shape, egui::Shape::Rect(r)
                    if r.rect.left() == key_left && r.rect.width() == width
                        && r.rect.contains(key_center) && r.fill == expected))
                );
            }
            let small = egui::TextStyle::Small
                .resolve(ctx.global_style().as_ref())
                .size;
            assert!(shapes.iter().any(|s| matches!(&s.shape, egui::Shape::Text(t)
                if t.galley.text() == "Snap to scale"
                    && t.galley.job.sections.iter().all(|section| section.format.font_id.size == small))));
            assert_eq!(pattern(&app), &content);
            assert!(!app.session.project.tracks[0].midi_options.snap);
            assert!(!app.dirty);
        }
    }
}

#[test]
fn editor_section_headers_share_panel_dividers_and_audio_options_show_selection_prompt() {
    for (color_theme, scale) in [settings::ColorTheme::Dark, settings::ColorTheme::Light]
        .into_iter()
        .flat_map(|theme| [1.0, 1.25, 1.5, 2.0].map(move |scale| (theme, scale)))
    {
        let (mut app, midi, clip, _) = fixture();
        let audio = app.session.project.add_track().unwrap();
        let ctx = context();
        ctx.set_pixels_per_point(scale);
        app.set_settings(
            &ctx,
            settings::AppSettings {
                theme: color_theme,
                ..Default::default()
            },
        );
        app.open_overview_fixture(clip, midi, &ctx);
        app.session.project.tracks[0].midi_options.root = Some(9);
        for (track, title, size) in [
            (midi, "MIDI options", Vec2::new(1280.0, 800.0)),
            (audio, "Clip options", Vec2::new(960.0, 680.0)),
            (midi, "MIDI options", Vec2::new(960.0, 680.0)),
            (audio, "Clip options", Vec2::new(1280.0, 800.0)),
        ] {
            app.select_track(track, false);
            app.selected_clip = (track == midi).then_some(clip);
            app.selected_clips.clear();
            let before = format!("{:?}", app.session.project);
            app.dirty = false;
            frame_shapes(&mut app, &ctx, vec![], size);
            let shapes = frame_shapes(&mut app, &ctx, vec![], size);
            let panel = app.midi_editor.panel_bounds;
            let palette = theme::palette(&ctx);
            let has_text = |name: &str| {
                shapes.iter().any(|s| {
                    matches!(&s.shape,
                egui::Shape::Text(t) if t.galley.text() == name && panel.contains(t.pos))
                })
            };
            assert!(has_text("Editor"));
            assert!(has_text(title));
            assert_eq!(has_text("Root"), track == midi);
            assert_eq!(has_text("Snap to scale"), track == midi);
            assert_eq!(has_text("Select a clip"), track == audio);
            for y in [
                panel.top() + toolbars::HEIGHT - 0.5,
                app.midi_editor.content.ruler.top() - toolbars::HEIGHT - 0.5,
                app.midi_editor.content.ruler.top() - 0.5,
            ] {
                assert!(
                    shapes.iter().any(|s| matches!(&s.shape,
                    egui::Shape::LineSegment { points, stroke }
                    if points[0] == Pos2::new(panel.left(), y)
                        && points[1] == Pos2::new(panel.right(), y)
                        && *stroke == Stroke::new(1.0, palette.border))),
                    "missing divider at {y}; panel lines: {:?}",
                    shapes
                        .iter()
                        .filter_map(|s| match &s.shape {
                            egui::Shape::LineSegment { points, .. }
                                if points[0].x == panel.left() && points[1].x == panel.right() =>
                                Some(points[0].y),
                            _ => None,
                        })
                        .collect::<Vec<_>>()
                );
            }
            for boundary in [
                app.midi_editor.content.ruler.top() - toolbars::HEIGHT - 0.5,
                app.midi_editor.content.ruler.top() - 0.5,
            ] {
                assert!(
                    shapes.iter().any(|s| matches!(&s.shape,
                    egui::Shape::LineSegment { points, stroke }
                    if points[0] == Pos2::new(panel.right(), boundary)
                        && points[1] == Pos2::new(size.x, boundary)
                        && *stroke == Stroke::new(1.0, palette.border))),
                    "the lower editor toolbar must continue the options divider at {boundary} (scale {scale})"
                );
            }
            assert_eq!(app.session.project.tracks[0].midi_options.root, Some(9));
            if track == audio {
                assert_eq!(app.midi_editor.scale_root_bounds, Rect::NOTHING);
                assert_eq!(app.midi_editor.scale_mode_bounds, Rect::NOTHING);
                assert_eq!(app.midi_editor.scale_snap_bounds, Rect::NOTHING);
            }
            assert_eq!(format!("{:?}", app.session.project), before);
            assert!(!app.dirty);
        }
    }
}

#[test]
fn per_track_midi_options_mark_dirty_support_history_and_switch_without_inheriting_choices() {
    let (mut app, first, clip, _) = fixture();
    let second = app.session.project.add_midi_track().unwrap();
    let first_options = daw_core::MidiOptions {
        root: Some(0),
        ..Default::default()
    };
    let second_options = daw_core::MidiOptions {
        root: Some(2),
        scale: daw_core::MidiScale::Dorian,
        snap: false,
        ..Default::default()
    };
    app.session.project.tracks[0].midi_options = first_options;
    app.session.project.tracks[1].midi_options = second_options;
    let ctx = context();
    app.open_overview_fixture(clip, first, &ctx);
    frame(&mut app, &ctx, vec![]);
    let source = pattern(&app).clone();
    app.sync_needed = false;
    let snap = app.midi_editor.scale_snap_bounds.center();
    click_note_or_lane(&mut app, &ctx, snap);
    assert!(app.editor_midi_options().snap);
    assert!(app.dirty);
    assert!(
        !app.sync_needed,
        "editor metadata does not rebuild playback"
    );
    assert!(app.job.is_none());
    assert_eq!(pattern(&app), &source);
    app.perform_history_action(HistoryAction::Undo, &ctx);
    frame(&mut app, &ctx, vec![]);
    assert_eq!(app.editor_midi_options(), first_options);
    assert!(!app.dirty);
    app.perform_history_action(HistoryAction::Redo, &ctx);
    frame(&mut app, &ctx, vec![]);
    assert!(app.editor_midi_options().snap);
    let revision = app.change_revision;
    app.selected_clip = None;
    app.select_track(second, false);
    frame(&mut app, &ctx, vec![]);
    assert_eq!(app.editor_midi_options(), second_options);
    assert_eq!(app.change_revision, revision);
    assert!(app.session.project.tracks[0].midi_options.snap);
    assert_eq!(pattern(&app), &source);
    // Check before the next UI frame can consume a renderer-sync request.
    app.sync_needed = false;
    app.edit(Edit::SetMidiOptions {
        track_id: second,
        options: daw_core::MidiOptions {
            root: Some(7),
            ..second_options
        },
    });
    assert!(!app.sync_needed);
    assert!(app.job.is_none());
    assert_eq!(app.editor_midi_options().root, Some(7));
    app.edit(Edit::SetMidiOptions {
        track_id: second,
        options: daw_core::MidiOptions {
            root: Some(7),
            input_channel: Some(3),
            ..second_options
        },
    });
    assert!(app.sync_needed);
    assert!(app.job.is_none());
}

#[test]
fn drawing_uses_each_selected_tracks_saved_scale_constraints() {
    let (mut app, first, first_clip, _) = fixture();
    let second = app.session.project.add_midi_track().unwrap();
    let second_clip = app.session.project.add_midi_pattern(second, 0).unwrap();
    app.session.project.tracks[0].midi_options = daw_core::MidiOptions {
        root: Some(0),
        snap: true,
        ..Default::default()
    };
    app.session.project.tracks[1].midi_options = daw_core::MidiOptions {
        root: Some(2),
        snap: true,
        ..Default::default()
    };
    let ctx = context();
    for (track, clip, expected) in [(first, first_clip, 60), (second, second_clip, 61)] {
        app.open_overview_fixture(clip, track, &ctx);
        frame(&mut app, &ctx, vec![]);
        let grid = app.midi_editor.grid_bounds;
        let point = Pos2::new(
            grid.left() + 30.0,
            grid.top() + f32::from(127 - 61u8) * 18.0 + 9.0,
        );
        let before = pattern_for_clip(&app, clip).notes.clone();
        draw_click(&mut app, &ctx, point);
        assert!(
            pattern_for_clip(&app, clip)
                .notes
                .iter()
                .any(|note| !before.contains(note) && note.pitch == expected)
        );
    }
}

#[test]
fn oscillator_unit_level_occupies_the_last_column_and_edits_only_the_unit_output() {
    for dark in [false, true] {
        let (mut app, _, _, _) = fixture();
        let ctx = context();
        if dark {
            ctx.set_visuals(egui::Visuals::dark());
        } else {
            ctx.set_visuals(egui::Visuals::light());
        }
        app.set_view_mode(ViewMode::Instrument, &ctx);
        frame(&mut app, &ctx, vec![]);
        let output = app.midi_editor.oscillator_output_bounds;
        let knob = app.midi_editor.oscillator_level_bounds;
        let add = app.midi_editor.add_oscillator_strip_bounds;
        let glide = app.midi_editor.oscillator_glide_strip_bounds;
        let source = app.midi_editor.oscillator_strip_bounds[0];
        assert!((output.width() - midi_editor::UNIT_STRIP_WIDTH).abs() < 0.1);
        assert!((glide.left() - add.right()).abs() < 0.1);
        assert!((output.left() - glide.right()).abs() < 0.1);
        assert!((output.top() - source.top()).abs() < 0.1);
        assert!((output.bottom() - source.bottom()).abs() < 0.1);
        assert!(
            (output.right() + panels::HEADER_HEIGHT + daw_unit_ui::layout::UNIT_STRIP_GAP * 0.5
                - app.midi_editor.oscillator_panel_bounds.right())
            .abs()
                < 1.1
        );
        assert!(output.contains_rect(knob));
        let original = app.session.project.tracks[0]
            .instrument
            .as_ref()
            .unwrap()
            .layers[0]
            .oscillators
            .clone();
        super::instrument_catalog::click(&mut app, &ctx, knob.center(), false);
        super::instrument_catalog::key(&mut app, &ctx, egui::Key::ArrowUp, false, false);
        let level = app.session.project.tracks[0]
            .instrument
            .as_ref()
            .unwrap()
            .layers[0]
            .oscillator_level_db;
        assert!(level > 0.0);
        assert_eq!(
            app.session.project.tracks[0]
                .instrument
                .as_ref()
                .unwrap()
                .layers[0]
                .oscillators,
            original
        );
        app.perform_history_action(HistoryAction::Undo, &ctx);
        assert_eq!(
            app.session.project.tracks[0]
                .instrument
                .as_ref()
                .unwrap()
                .layers[0]
                .oscillator_level_db,
            0.0
        );
        app.perform_history_action(HistoryAction::Redo, &ctx);
        let reopened: daw_core::Project =
            serde_json::from_value(serde_json::to_value(&app.session.project).unwrap()).unwrap();
        assert_eq!(
            reopened.tracks[0].instrument.as_ref().unwrap().layers[0].oscillator_level_db,
            level
        );
        let pitch_knob = app.midi_editor.oscillator_pitch_bounds;
        assert!(output.contains_rect(pitch_knob));
        assert!(pitch_knob.top() > knob.bottom());
        super::instrument_catalog::click(&mut app, &ctx, pitch_knob.center(), false);
        super::instrument_catalog::key(&mut app, &ctx, egui::Key::ArrowUp, false, false);
        let layer = &app.session.project.tracks[0]
            .instrument
            .as_ref()
            .unwrap()
            .layers[0];
        assert_eq!(layer.oscillator_pitch_semitones, 1.0);
        assert_eq!(layer.oscillators, original);
        assert_eq!(layer.oscillator_level_db, level);
        app.perform_history_action(HistoryAction::Undo, &ctx);
        assert_eq!(
            app.session.project.tracks[0]
                .instrument
                .as_ref()
                .unwrap()
                .layers[0]
                .oscillator_pitch_semitones,
            0.0
        );
        app.perform_history_action(HistoryAction::Redo, &ctx);
        let reopened: daw_core::Project =
            serde_json::from_value(serde_json::to_value(&app.session.project).unwrap()).unwrap();
        assert_eq!(
            reopened.tracks[0].instrument.as_ref().unwrap().layers[0].oscillator_pitch_semitones,
            1.0
        );
        app.session.project.tracks[0]
            .instrument
            .as_mut()
            .unwrap()
            .layers[0]
            .collapsed = true;
        frame(&mut app, &ctx, vec![]);
        assert_eq!(app.midi_editor.oscillator_level_bounds, Rect::NOTHING);
        assert!(
            (app.midi_editor.oscillator_output_bounds.width() - midi_editor::UNIT_STRIP_WIDTH)
                .abs()
                < 0.1
        );
    }
}

#[test]
fn live_note_pitch_preview_uses_stable_note_ids_and_cancels_without_an_edit() {
    let (mut app, track, clip, note) = fixture();
    let ctx = context();
    app.open_overview_fixture(clip, track, &ctx);
    frame(&mut app, &ctx, vec![]);
    let original = app.session.project.clone();
    let view = (app.midi_editor.content.zoom, app.midi_editor.content.scroll);
    let start = app.midi_editor.note_bounds[&note].center();
    frame(
        &mut app,
        &ctx,
        vec![egui::Event::PointerMoved(start), button(start, true)],
    );
    let end = start + Vec2::new(0.0, -36.0);
    frame(&mut app, &ctx, vec![egui::Event::PointerMoved(end)]);
    app.sync_live_note_pitches(&ctx, true);
    assert_eq!(app.midi_editor.live_pitch_preview(), vec![(clip, note, 62)]);
    assert_eq!(app.session.project, original);
    assert_eq!(
        (app.midi_editor.content.zoom, app.midi_editor.content.scroll),
        view
    );
    app.midi_editor.cancel();
    app.sync_live_note_pitches(&ctx, true);
    assert!(app.midi_editor.live_pitch_preview().is_empty());
    assert_eq!(app.session.project, original);
    assert!(app.chords.audition.note_requests.is_empty());
}

#[test]
fn notes_at_pattern_edges_resize_before_clips() {
    for left in [true, false] {
        let (mut app, track, clip, note) = fixture();
        let mut source = pattern(&app).clone();
        source.notes[0].start_tick = 0;
        source.notes[0].length_ticks = source.length_ticks;
        app.edit(Edit::ReplaceMidiPattern {
            clip_id: clip,
            pattern: source,
        });
        let ctx = context();
        app.open_overview_fixture(clip, track, &ctx);
        frame(&mut app, &ctx, vec![]);
        let original = app.session.project.tracks[0].clips[0].clone();
        let bounds = app.midi_editor.note_bounds[&note];
        let origin = note_edge(bounds, left);
        let end = origin + Vec2::new(if left { 30.0 } else { -30.0 }, 0.0);
        frame(
            &mut app,
            &ctx,
            vec![egui::Event::PointerMoved(origin), button(origin, true)],
        );
        frame(&mut app, &ctx, vec![egui::Event::PointerMoved(end)]);
        assert!(
            app.midi_editor.dragging(),
            "note edge must own the drag: left={left}, bounds={bounds:?}, origin={origin:?}, clip_drag={:?}",
            app.drag.as_ref().map(|d| d.mode)
        );
        assert!(app.drag.is_none(), "clip edge must not own the drag");
        frame(&mut app, &ctx, vec![button(end, false)]);
        assert!(pattern(&app).notes[0].length_ticks < 3840);
        let result = &app.session.project.tracks[0].clips[0];
        assert_eq!(
            (result.start_frame, result.length_frames),
            (original.start_frame, original.length_frames)
        );
    }
}

#[test]
fn drawing_at_pattern_edges_disables_clip_edge_drags() {
    for (left, distance) in [(true, 0.0), (false, 0.0), (true, 30.0), (false, 30.0)] {
        let (mut app, track, clip, _) = fixture();
        let ctx = context();
        app.open_overview_fixture(clip, track, &ctx);
        frame(&mut app, &ctx, vec![]);
        let original = app.session.project.tracks[0].clips[0].clone();
        let header = app.midi_editor.pattern_header_bounds[&clip];
        let grid = app.midi_editor.grid_bounds;
        let origin = Pos2::new(
            if left {
                header.left() + 2.0
            } else {
                header.right() - 2.0
            },
            grid.top() + f32::from(127 - 64u8) * 18.0 + 9.0,
        );
        let end = origin + Vec2::new(if left { distance } else { -distance }, 0.0);
        draw_frame(
            &mut app,
            &ctx,
            vec![egui::Event::PointerMoved(origin), button(origin, true)],
        );
        assert!(app.midi_editor.dragging());
        frame(&mut app, &ctx, vec![egui::Event::PointerMoved(end)]);
        assert!(app.drag.is_none());
        assert_eq!(app.session.project.tracks[0].clips[0], original);
        frame(&mut app, &ctx, vec![button(end, false)]);
        assert!(pattern(&app).notes.iter().any(|note| note.pitch == 64));
        let result = &app.session.project.tracks[0].clips[0];
        assert_eq!(
            (result.start_frame, result.length_frames),
            (original.start_frame, original.length_frames)
        );
    }
}

#[test]
fn noise_catalog_controls_layout_power_and_collapse_follow_source_conventions() {
    for color_theme in [settings::ColorTheme::Dark, settings::ColorTheme::Light] {
        let (mut app, track, _, _) = fixture();
        let ctx = context();
        app.set_settings(
            &ctx,
            settings::AppSettings {
                theme: color_theme,
                ..Default::default()
            },
        );
        let mut instrument = app.session.project.tracks[0].instrument.clone().unwrap();
        let owner = instrument.layers[0].id;
        crate::instrument_catalog::add_components(&mut instrument, owner, &["daw.noise"]);
        assert!(
            instrument.layers[0].noise.is_some() && instrument.layers[0].oscillators.is_empty()
        );
        let main = instrument.main.id;
        crate::instrument_catalog::add_components(&mut instrument, main, &["daw.noise"]);
        assert!(
            instrument
                .main
                .visible_components()
                .iter()
                .all(|c| !c.is_source())
        );
        app.edit(Edit::SetInstrument {
            track_id: track,
            instrument: Some(instrument),
        });
        app.set_view_mode(ViewMode::Instrument, &ctx);
        frame_shapes(&mut app, &ctx, vec![], Vec2::new(1600.0, 800.0));
        let bounds = app.instrument_ui.noises[0].clone();
        assert!((bounds.strips[0].width() - 90.0).abs() < 0.1);
        assert!((bounds.strips[1].width() - 90.0).abs() < 0.1);
        assert!(bounds.panel.contains_rect(bounds.spectrum));
        assert!(bounds.controls.iter().all(|r| r.is_positive()));
        assert!((bounds.controls[1].center().y - bounds.controls[3].center().y).abs() < 0.1);
        assert!(bounds.controls[0].bottom() < bounds.controls[1].top());
        click_note_or_lane(&mut app, &ctx, bounds.controls[0].center());
        let popup = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1600.0, 800.0));
        let pink = popup
            .iter()
            .find_map(|s| match &s.shape {
                egui::Shape::Text(t) if t.galley.text() == "Pink" => {
                    Some(t.galley.rect.translate(t.pos.to_vec2()).center())
                }
                _ => None,
            })
            .unwrap();
        click_note_or_lane(&mut app, &ctx, pink);
        assert_eq!(
            app.session.project.tracks[0]
                .instrument
                .as_ref()
                .unwrap()
                .layers[0]
                .noise
                .as_ref()
                .unwrap()
                .kind,
            daw_core::NoiseType::Pink
        );
        click_note_or_lane(&mut app, &ctx, bounds.power.center());
        assert!(
            !app.session.project.tracks[0]
                .instrument
                .as_ref()
                .unwrap()
                .layers[0]
                .noise
                .as_ref()
                .unwrap()
                .enabled
        );
        let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1600.0, 800.0));
        assert!(shapes.iter().any(|s| matches!(&s.shape,egui::Shape::Path(p) if p.points.len()==65 && p.stroke.color==egui::epaint::ColorMode::Solid(theme::palette(&ctx).secondary))));
        assert!(bounds.header.is_positive());
        let mut instrument = app.session.project.tracks[0].instrument.clone().unwrap();
        instrument.layers[0].collapsed = true;
        app.edit(Edit::SetInstrument {
            track_id: track,
            instrument: Some(instrument),
        });
        frame_shapes(&mut app, &ctx, vec![], Vec2::new(1600.0, 800.0));
        assert!(!app.instrument_ui.noises[0].spectrum.is_positive());
        assert!(
            app.instrument_ui.noises[0]
                .controls
                .iter()
                .all(|r| !r.is_positive())
        );
    }
}

#[test]
fn scrolled_stretched_midi_repeats_keep_dimmed_colors_and_reject_note_edits() {
    for theme in [
        settings::ColorTheme::Dark,
        settings::ColorTheme::Light,
        settings::ColorTheme::Silver,
    ] {
        let (mut app, track, clip, note) = fixture();
        let asset = app.session.project.tracks[0].clips[0].asset_id;
        app.session
            .project
            .assets
            .iter_mut()
            .find(|a| a.id == asset)
            .unwrap()
            .midi_pattern
            .as_mut()
            .unwrap()
            .notes[0]
            .length_ticks = 2880;
        let current = &mut app.session.project.tracks[0].clips[0];
        current.stretch = Some(daw_core::ClipStretch::new(1, 2).unwrap());
        current.repeat = Some(daw_core::ClipLoop {
            length_frames: 192_000,
            phase_frame: 12_000,
        });
        current.length_frames = 480_000;
        app.session.project.validate().unwrap();
        let ctx = context();
        app.set_settings(
            &ctx,
            settings::AppSettings {
                theme,
                ..Default::default()
            },
        );
        app.open_overview_fixture(clip, track, &ctx);
        frame(&mut app, &ctx, vec![]);
        app.midi_editor.content.fitted = false;
        app.midi_editor.content.zoom = 80.0;
        app.midi_editor.content.scroll = 0.0;
        let painted = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
        let repeated = app.midi_editor.track_note_bounds[&(clip, note)][1];
        let boundary = app.midi_editor.track_note_bounds[&(clip, note)][0].right_center()
            + Vec2::new(0.5, 0.0);
        let dimmed = theme::dimmed_repeat_color(
            &ctx,
            theme::clip_colors(
                app.session.project.tracks[0].color,
                app.session.project.tracks[0].clips[0].color,
            )
            .header,
        );
        assert!(
            painted
                .iter()
                .any(|s| matches!(&s.shape, egui::Shape::Rect(r)
            if r.fill == dimmed && r.rect.contains(repeated.center())))
        );
        let before = app.session.project.clone();
        for origin in [
            boundary,
            repeated.center(),
            Pos2::new(repeated.right() - 1.0, repeated.center().y),
        ] {
            let end = origin + Vec2::new(30.0, -18.0);
            frame(
                &mut app,
                &ctx,
                vec![egui::Event::PointerMoved(origin), button(origin, true)],
            );
            frame(&mut app, &ctx, vec![egui::Event::PointerMoved(end)]);
            assert!(app.midi_editor.selecting());
            assert!(app.midi_editor.selected_notes().is_empty());
            assert!(app.drag.is_none());
            frame(&mut app, &ctx, vec![button(end, false)]);
            assert_eq!(app.session.project, before);
            for pressed in [true, false] {
                frame(
                    &mut app,
                    &ctx,
                    vec![
                        egui::Event::PointerMoved(origin),
                        egui::Event::PointerButton {
                            pos: origin,
                            button: egui::PointerButton::Secondary,
                            pressed,
                            modifiers: Default::default(),
                        },
                    ],
                );
            }
            assert_eq!(
                app.session.project, before,
                "repeat-boundary secondary clicks are read-only"
            );
        }
        app.midi_editor.content.scroll = 4.0;
        frame(&mut app, &ctx, vec![]);
        let repeated = app.midi_editor.track_note_bounds[&(clip, note)][0];
        draw_click(&mut app, &ctx, repeated.center() + Vec2::new(0.0, -18.0));
        assert_eq!(
            app.session.project, before,
            "scrolling cannot enable drawing in a repeat"
        );
        assert!(app.midi_editor.selected_notes().is_empty());
    }
}

#[test]
fn midi_clip_selection_preserves_note_colors_and_selected_notes_match_the_header_without_strokes() {
    for color_theme in [
        settings::ColorTheme::Dark,
        settings::ColorTheme::Light,
        settings::ColorTheme::Silver,
    ] {
        for (override_color, muted) in [
            (None, false),
            (
                Some(daw_core::RgbColor {
                    r: 40,
                    g: 180,
                    b: 220,
                }),
                false,
            ),
            (None, true),
            (
                Some(daw_core::RgbColor {
                    r: 40,
                    g: 180,
                    b: 220,
                }),
                true,
            ),
        ] {
            let (mut app, track, clip, note) = fixture();
            app.session.project.tracks[0].clips[0].color = override_color;
            app.session.project.tracks[0].clips[0].muted = muted;
            let other = app.session.project.add_midi_pattern(track, 96_000).unwrap();
            let ctx = context();
            app.set_settings(
                &ctx,
                settings::AppSettings {
                    theme: color_theme,
                    ..Default::default()
                },
            );
            app.open_overview_fixture(clip, track, &ctx);
            frame(&mut app, &ctx, vec![]);
            app.midi_editor.content.fitted = false;
            app.midi_editor.content.zoom = 240.0;
            app.midi_editor.content.scroll = 0.0;
            let before = app.session.project.clone();
            app.dirty = false;
            let colors = theme::clip_colors(app.session.project.tracks[0].color, override_color);
            let selected_fill = if muted {
                theme::GREY_200
            } else {
                colors.selection_header
            };
            for selected_clip in [other, clip] {
                app.editor_select_clip(selected_clip, track);
                let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
                let bounds = app.midi_editor.track_note_bounds[&(clip, note)][0];
                assert!(
                    shapes
                        .iter()
                        .any(|s| matches!(&s.shape, egui::Shape::Rect(r)
                    if r.rect == bounds.shrink(1.0) && r.fill == colors.header)),
                    "clip selection must not recolor unselected notes"
                );
            }
            let point = app.midi_editor.track_note_bounds[&(clip, note)][0].center();
            click_note_or_lane(&mut app, &ctx, point);
            assert!(app.midi_editor.selected_notes().contains(&(clip, note)));
            for root in [None, Some(2)] {
                app.session.project.tracks[0].midi_options.root = root;
                let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
                let bounds = app.midi_editor.track_note_bounds[&(clip, note)][0];
                assert!(
                    shapes
                        .iter()
                        .any(|s| matches!(&s.shape, egui::Shape::Rect(r)
                    if r.rect == bounds.shrink(1.0) && r.fill == selected_fill
                    && r.stroke.width == 0.0)),
                    "selected note uses the Material 200 header shade"
                );
                assert!(
                    !shapes
                        .iter()
                        .any(|s| matches!(&s.shape, egui::Shape::Rect(r)
                    if r.rect == bounds && r.stroke.width > 0.0)),
                    "selected note has no outline"
                );
                let header = app.midi_editor.pattern_header_bounds[&clip];
                assert!(
                    shapes
                        .iter()
                        .any(|s| matches!(&s.shape, egui::Shape::Rect(r)
                    if r.fill == selected_fill && r.rect.contains(unit_title_point(header)))),
                    "selected note and clip header share the same fill"
                );
            }
            app.session.project.tracks[0].midi_options.root = None;
            assert_eq!(app.session.project, before);
            assert!(!app.dirty);
        }
    }
}

#[test]
fn midi_trimming_hides_notes_and_expansion_restores_them_in_both_views() {
    for view in [ViewMode::Timeline, ViewMode::Edit] {
        for left in [false, true] {
            let (mut app, track, clip_id, middle) = fixture();
            let first = Id::new_v4();
            let last = Id::new_v4();
            app.session
                .project
                .edit(Edit::ReplaceMidiPattern {
                    clip_id,
                    pattern: MidiPattern {
                        length_ticks: 3840,
                        notes: vec![
                            MidiNote {
                                id: first,
                                start_tick: 0,
                                length_ticks: 480,
                                pitch: 60,
                                velocity: 100,
                            },
                            MidiNote {
                                id: middle,
                                start_tick: 480,
                                length_ticks: 2880,
                                pitch: 64,
                                velocity: 90,
                            },
                            MidiNote {
                                id: last,
                                start_tick: 3360,
                                length_ticks: 480,
                                pitch: 60,
                                velocity: 80,
                            },
                        ],
                    },
                })
                .unwrap();
            app.session.project.tracks[0].clips[0].start_frame = 48_000;
            let ctx = context();
            app.set_view_mode(view, &ctx);
            frame(&mut app, &ctx, vec![]);
            let before = app.session.project.clone();
            let hidden = if left { first } else { last };
            let drag_edge = |app: &mut DawUi, delta: f32| {
                if view.has_track_overview() {
                    app.midi_editor.zoom = 120.0;
                    app.midi_editor.scroll = 0.0;
                } else {
                    app.zoom = 120.0;
                    app.scroll = 0.0;
                }
                frame(app, &ctx, vec![]);
                let current = app.session.project.tracks[0].clips[0].clone();
                let lane = app.lane_bounds[&track];
                let block = if view.has_track_overview() {
                    app.midi_editor.clip_bounds[&clip_id]
                } else {
                    app.clip_block(lane, &current, current.start_frame)
                };
                let origin = Pos2::new(
                    if left {
                        block.left() + 1.0
                    } else {
                        block.right() - 1.0
                    },
                    block.top() + 30.0,
                );
                let end = origin + Vec2::new(delta, 0.0);
                let unchanged = app.session.project.clone();
                arrangement_frame(
                    app,
                    &ctx,
                    vec![egui::Event::PointerMoved(origin), button(origin, true)],
                    false,
                );
                arrangement_frame(app, &ctx, vec![egui::Event::PointerMoved(end)], false);
                assert_eq!(app.session.project, unchanged);
                arrangement_frame(app, &ctx, vec![button(end, false)], false);
                finish_import(app, &ctx);
                assert!(app.error.is_none(), "{:?}", app.error);
            };
            drag_edge(&mut app, if left { 60.0 } else { -60.0 });
            let cropped = app.session.project.clone();
            assert_eq!(cropped.assets, before.assets);
            assert_eq!(
                cropped.tracks[0].clips[0].asset_id,
                before.tracks[0].clips[0].asset_id
            );
            assert_eq!(cropped.tracks[0].clips[0].length_frames, 72_000);
            if view == ViewMode::Edit {
                assert!(
                    app.midi_editor
                        .track_note_bounds
                        .get(&(clip_id, hidden))
                        .is_none_or(|v| v.is_empty())
                );
                assert!(
                    app.midi_editor
                        .track_note_bounds
                        .get(&(clip_id, middle))
                        .is_some_and(|v| !v.is_empty())
                );
            }
            app.perform_history_action(HistoryAction::Undo, &ctx);
            assert_eq!(app.session.project, before);
            app.perform_history_action(HistoryAction::Redo, &ctx);
            assert_eq!(app.session.project, cropped);
            drag_edge(&mut app, if left { -60.0 } else { 60.0 });
            assert_eq!(app.session.project, before);
            if view == ViewMode::Edit {
                assert!(
                    app.midi_editor
                        .track_note_bounds
                        .get(&(clip_id, hidden))
                        .is_some_and(|v| !v.is_empty())
                );
            }
        }
    }
}

#[test]
fn oscillator_fine_tuning_and_joined_unison_fit_shared_columns() {
    for mode in daw_core::OscillatorUnison::ALL {
        let (mut app, _, _, _) = fixture();
        let source = &mut app.session.project.tracks[0]
            .instrument
            .as_mut()
            .unwrap()
            .layers[0]
            .oscillators[0];
        source.unison = mode;
        source.detune_cents = 99.9;
        let ctx = context();
        app.set_view_mode(ViewMode::Instrument, &ctx);
        frame(&mut app, &ctx, vec![]);
        let controls = app.midi_editor.oscillator_controls[0];
        let strip = app.midi_editor.oscillator_strip_bounds[0];
        for rect in controls {
            assert!(strip.contains_rect(rect), "{strip:?}: {rect:?}");
        }
        for row in 0..3 {
            assert!(
                (controls[row].center().y - controls[row + 3].center().y).abs() < 20.0,
                "{controls:?}"
            );
            assert!(controls[row].right() < controls[row + 3].left());
        }
        assert!(
            (controls[3].width() - 71.0).abs() < 0.6,
            "{:?}",
            controls[3]
        );
        assert!(
            app.midi_editor
                .oscillator_output_bounds
                .contains_rect(app.midi_editor.oscillator_output_cents_bounds)
        );
    }
}

#[test]
fn oscillator_unison_and_detune_preview_audio_and_commit_once() {
    use daw_core::OscillatorUnison::{Off, Three};

    for (label, before, after) in [
        ("1", (Off, 10.0), (Three, 10.0)),
        ("10.0", (Three, 10.0), (Three, 11.0)),
    ] {
        for cancel in [false, true] {
            let (mut app, track, _, _) = fixture();
            app.session
                .project
                .instrument_settings_mut(track)
                .unwrap()
                .layers[0]
                .oscillators[0]
                .unison = before.0;
            let original = app.session.project.clone();
            let ctx = context();
            app.set_view_mode(ViewMode::Instrument, &ctx);
            frame(&mut app, &ctx, vec![]);
            let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
            let bounds = app.midi_editor.oscillator_controls[0][3];
            let start = shapes
                .iter()
                .find_map(|shape| match &shape.shape {
                    egui::Shape::Text(text) if text.galley.text() == label => {
                        let center = text.galley.rect.translate(text.pos.to_vec2()).center();
                        bounds.contains(center).then_some(center)
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("Missing Unison/Detune value {label}"));
            let end = start + Vec2::new(10.0, 0.0);
            let settings = |project: &daw_core::Project| {
                let source = &project.instrument_settings(track).unwrap().layers[0].oscillators[0];
                (source.unison, source.detune_cents)
            };
            let render = |plan| {
                let mut renderer = daw_engine::Renderer::new(plan);
                let mut samples = vec![[0.0; 2]; 30_000];
                renderer.render_offline(&mut samples);
                samples
            };
            frame(
                &mut app,
                &ctx,
                vec![egui::Event::PointerMoved(start), button(start, true)],
            );
            frame(&mut app, &ctx, vec![egui::Event::PointerMoved(end)]);
            frame(&mut app, &ctx, vec![]);
            assert_eq!(app.session.project, original);
            assert!(!app.dirty);
            let preview = app.graph_preview.published_plan(&app.session);
            assert_eq!(settings(&preview.project), after);
            assert_ne!(render(preview), render(app.session.plan()));

            if cancel {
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
                assert_eq!(
                    app.graph_preview.published_plan(&app.session).project,
                    original
                );
            }
            frame(&mut app, &ctx, vec![button(end, false)]);
            assert_eq!(
                app.graph_preview.published_plan(&app.session).project,
                app.session.project
            );
            if cancel {
                assert_eq!(app.session.project, original);
                assert!(!app.dirty);
            } else {
                assert_eq!(settings(&app.session.project), after);
                assert!(app.dirty);
                app.perform_history_action(HistoryAction::Undo, &ctx);
                assert_eq!(app.session.project, original);
                app.perform_history_action(HistoryAction::Redo, &ctx);
                assert_eq!(settings(&app.session.project), after);
            }
        }
    }
}

#[test]
fn midi_velocity_slider_updates_selected_patterns_and_undoes_one_drag() {
    let (mut app, track, clip, note) = fixture();
    let source = app.session.project.tracks[0].clips[0].clone();
    let second = Clip {
        id: Id::new_v4(),
        start_frame: 96_000,
        ..source.clone()
    };
    let untouched = Clip {
        id: Id::new_v4(),
        start_frame: 192_000,
        ..source
    };
    let second_id = second.id;
    let untouched_id = untouched.id;
    app.session.project.tracks[0]
        .clips
        .extend([second, untouched]);
    let original = pattern_for_clip(&app, clip).clone();
    let mut second_original = original.clone();
    second_original.notes[0].velocity = 40;
    app.session
        .project
        .edit(Edit::ReplaceMidiPattern {
            clip_id: second_id,
            pattern: second_original.clone(),
        })
        .unwrap();
    let ctx = context();
    app.open_overview_fixture(clip, track, &ctx);
    frame(&mut app, &ctx, vec![]);
    assert!(app.midi_editor.velocity_bounds.is_positive());
    let draw_slider = app.midi_editor.velocity_bounds;
    click_note_or_lane(
        &mut app,
        &ctx,
        draw_slider.left_center() + Vec2::new(8.0, 0.0),
    );
    assert!(app.midi_editor.selected_notes().is_empty());
    assert_ne!(
        app.midi_editor.draw_velocity,
        daw_core::DEFAULT_DRAW_VELOCITY
    );
    assert_eq!(pattern_for_clip(&app, clip), &original);
    assert_eq!(pattern_for_clip(&app, second_id), &second_original);
    let first_bounds = app.midi_editor.track_note_bounds[&(clip, note)][0];
    let second_bounds = app.midi_editor.track_note_bounds[&(second_id, note)][0];
    select_note_box(&mut app, &ctx, first_bounds.union(second_bounds));
    assert_eq!(
        *app.midi_editor.selected_notes(),
        HashSet::from([(clip, note), (second_id, note)])
    );
    let slider = app.midi_editor.velocity_bounds;
    assert!(slider.is_positive());
    assert!(app.midi_editor.panel_bounds.contains_rect(slider));
    assert!(
        slider.right() <= app.midi_editor.panel_bounds.right() - f32::from(theme::TOOLBAR_PADDING)
    );
    let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
    assert!(shapes.iter().any(|shape| matches!(&shape.shape,
        egui::Shape::Text(text) if text.galley.text() == "100"
            && slider.contains(text.pos)
            && text.galley.job.sections[0].format.font_id.size
                == egui::TextStyle::Small.resolve(&ctx.global_style()).size)));
    assert!(shapes.iter().any(|shape| matches!(&shape.shape,
        egui::Shape::Rect(rect) if rect.rect.height() == toolbars::SLIDER_RAIL_HEIGHT
            && slider.contains_rect(rect.rect))));
    assert!(shapes.iter().any(|shape| matches!(&shape.shape,
        egui::Shape::Rect(rect) if rect.rect.size() == toolbars::SLIDER_THUMB_SIZE
            && rect.fill == egui::Color32::WHITE && slider.contains_rect(rect.rect))));
    let start = Pos2::new(slider.left() + 2.0, slider.center().y);
    let end = Pos2::new(slider.right() - 40.0, slider.center().y);
    frame(
        &mut app,
        &ctx,
        vec![egui::Event::PointerMoved(start), button(start, true)],
    );
    assert_eq!(pattern_for_clip(&app, clip).notes[0].velocity, 61);
    assert_eq!(pattern_for_clip(&app, second_id).notes[0].velocity, 1);
    frame(
        &mut app,
        &ctx,
        vec![egui::Event::PointerMoved(slider.center())],
    );
    frame(&mut app, &ctx, vec![egui::Event::PointerMoved(end)]);
    assert_eq!(pattern_for_clip(&app, clip).notes[0].velocity, 127);
    assert_eq!(pattern_for_clip(&app, second_id).notes[0].velocity, 67);
    // Reverse after reaching the boundary; the initial difference must survive.
    frame(
        &mut app,
        &ctx,
        vec![egui::Event::PointerMoved(slider.center())],
    );
    assert_eq!(
        pattern_for_clip(&app, clip).notes[0].velocity
            - pattern_for_clip(&app, second_id).notes[0].velocity,
        60
    );
    frame(&mut app, &ctx, vec![egui::Event::PointerMoved(end)]);
    frame(&mut app, &ctx, vec![button(end, false)]);
    frame(&mut app, &ctx, vec![]);
    let velocity = pattern_for_clip(&app, clip).notes[0].velocity;
    assert_ne!(velocity, 100);
    assert_eq!(
        pattern_for_clip(&app, second_id).notes[0].velocity,
        velocity - 60
    );
    assert_eq!(pattern_for_clip(&app, untouched_id), &original);
    for id in [clip, second_id] {
        let updated = &pattern_for_clip(&app, id).notes[0];
        assert_eq!(
            (
                updated.id,
                updated.pitch,
                updated.start_tick,
                updated.length_ticks
            ),
            (note, 60, 960, 960)
        );
    }
    app.perform_history_action(crate::HistoryAction::Undo, &ctx);
    assert_eq!(pattern_for_clip(&app, clip), &original);
    assert_eq!(pattern_for_clip(&app, second_id), &second_original);
    app.perform_history_action(crate::HistoryAction::Redo, &ctx);
    assert_eq!(pattern_for_clip(&app, clip).notes[0].velocity, velocity);
    assert_eq!(
        pattern_for_clip(&app, second_id).notes[0].velocity,
        velocity - 60
    );
}

#[test]
fn deselecting_midi_notes_keeps_options_panel_colors_and_geometry_stable() {
    let (mut app, track, clip, note) = fixture();
    let ctx = context();
    app.open_overview_fixture(clip, track, &ctx);
    frame(&mut app, &ctx, vec![]);
    let note_center = app.midi_editor.track_note_bounds[&(clip, note)][0].center();
    click_note_or_lane(&mut app, &ctx, note_center);
    let size = Vec2::new(1280.0, 800.0);
    let before = frame_shapes(&mut app, &ctx, vec![], size);
    let panel = app.midi_editor.panel_bounds;
    let root = app.midi_editor.scale_root_bounds;
    let velocity = app.midi_editor.velocity_bounds;
    let label = |shapes: &[egui::epaint::ClippedShape], name: &str| {
        shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Text(text)
                    if text.galley.text() == name && panel.contains(text.pos) =>
                {
                    Some((text.pos, text.fallback_color, text.opacity_factor))
                }
                _ => None,
            })
            .unwrap()
    };
    let expected_root = label(&before, "Root");
    let expected_scale = label(&before, "Scale");
    let empty = note_center - Vec2::new(0.0, 60.0);
    for events in [
        vec![egui::Event::PointerMoved(empty), button(empty, true)],
        vec![],
        vec![button(empty, false)],
        vec![],
    ] {
        let shapes = frame_shapes(&mut app, &ctx, events, size);
        assert_eq!(label(&shapes, "Root"), expected_root);
        assert_eq!(label(&shapes, "Scale"), expected_scale);
        assert_eq!(app.midi_editor.scale_root_bounds, root);
        assert_eq!(app.midi_editor.velocity_bounds, velocity);
        assert_eq!(app.midi_editor.panel_bounds, panel);
    }
    assert!(app.midi_editor.selected_notes().is_empty());
    assert!(app.midi_editor.velocity_bounds.is_positive());
}
