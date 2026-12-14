use super::*;
fn fixture() -> (DawUi, egui::Context, Id) {
    let mut app = DawUi::default();
    let track = app.session.project.add_track().unwrap();
    let effect = daw_core::EffectInstance::exciter();
    let id = effect.id;
    app.session.project.tracks[0].effects.push(effect);
    app.select_track(track, false);
    app.set_effects_lane_visible(true);
    let ctx = egui::Context::default();
    theme::configure(&ctx);
    fonts::configure(&ctx);
    icons::configure(&ctx);
    (app, ctx, id)
}
fn frame(
    app: &mut DawUi,
    ctx: &egui::Context,
    events: Vec<egui::Event>,
) -> Vec<egui::epaint::ClippedShape> {
    let mut out = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1600.0, 900.0))),
            events,
            ..Default::default()
        },
        |ui| app.show(ui),
    );
    out.textures_delta.clear();
    out.shapes
}
fn click(app: &mut DawUi, ctx: &egui::Context, p: Pos2) {
    for pressed in [true, false] {
        frame(
            app,
            ctx,
            vec![
                egui::Event::PointerMoved(p),
                egui::Event::PointerButton {
                    pos: p,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: Default::default(),
                },
            ],
        );
    }
    frame(app, ctx, vec![]);
}
fn band_menu_item(app: &mut DawUi, ctx: &egui::Context, point: Pos2, label: &str) -> Pos2 {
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
    frame(app, ctx, vec![])
        .iter()
        .find_map(|shape| match &shape.shape {
            egui::Shape::Text(text) if text.galley.text() == label => {
                Some(text.pos + text.galley.size() * 0.5)
            }
            _ => None,
        })
        .unwrap_or_else(|| panic!("Missing Exciter menu item {label}"))
}

#[test]
fn exciter_uses_dropdowns_knobs_shared_footers_and_output_meter_in_all_themes_and_scales() {
    for color in [
        settings::ColorTheme::Dark,
        settings::ColorTheme::Light,
        settings::ColorTheme::Silver,
    ] {
        for scale in [1.0, 1.5] {
            for compact in [false, true] {
                let (mut app, ctx, _) = fixture();
                ctx.set_pixels_per_point(scale);
                app.set_settings(
                    &ctx,
                    settings::AppSettings {
                        theme: color,
                        ..Default::default()
                    },
                );
                app.session.project.tracks[0].effects_compact = compact;
                let shapes = frame(&mut app, &ctx, vec![]);
                let b = &app.effects_bounds.exciter_units[0];
                assert_eq!(b.body.bands.len(), 3);
                assert_eq!(b.body.output.width(), panels::UNIT_STRIP_WIDTH);
                assert!(b.header.height() > 0.0);
                for i in 0..3 {
                    let band = b.body.bands[i];
                    let padding = f32::from(daw_unit_ui::layout::PANEL_MARGIN);
                    assert_eq!(band.width(), panels::unit_columns_width(2));
                    let meter = b.body.band_meters[i];
                    assert_eq!(meter, meters::unit_monitor_rail(band, padding as i8));
                    assert!(shapes.iter().any(|shape| matches!(
                        &shape.shape,
                        egui::Shape::Rect(rail) if rail.rect == meter
                    )));
                    assert!(band.contains_rect(b.body.power[i]));
                    assert!(band.contains_rect(b.body.solo[i]));
                    assert!(b.body.power[i].right() < b.body.solo[i].left());
                    assert_eq!(b.body.power[i].center().y, b.body.solo[i].center().y);
                    if !compact {
                        assert!(band.contains_rect(b.body.modes[i]));
                        for knob in b.body.knobs[i] {
                            assert!(band.contains_rect(knob));
                            assert!((knob.width() - knobs::CHOICE_SIZE).abs() < 0.01);
                        }
                        let [frequency, mix, gain, level] = b.body.knobs[i];
                        assert!(meter.bottom() < b.body.shapes[i].top());
                        assert!(meter.bottom() < b.body.modes[i].top());
                        let gap = f32::from(theme::TOOLBAR_PADDING);
                        let shape = b.body.shapes[i];
                        let mode = b.body.modes[i];
                        assert!((shape.left() - (band.left() + padding)).abs() < 0.01);
                        assert!((mode.right() - (band.right() - padding)).abs() < 0.01);
                        assert!((mode.left() - shape.right() - gap).abs() < 0.01);
                        for (dropdown, label, selected) in [
                            (shape, "Shape", ["Low Shelf", "Mid Shelf", "High Shelf"][i]),
                            (mode, "Clip mode", "Soft"),
                        ] {
                            let label_area = Rect::from_min_max(
                                egui::pos2(dropdown.left(), meter.bottom()),
                                dropdown.right_top(),
                            );
                            assert!(
                                shapes.iter().any(|shape| matches!(
                                    &shape.shape,
                                    egui::Shape::Text(text)
                                        if text.galley.text() == label && !text.galley.elided
                                            && label_area.contains_rect(
                                                text.galley.rect.translate(text.pos.to_vec2()),
                                            )
                                )),
                                "{label} must appear above its dropdown"
                            );
                            assert!(
                                shapes.iter().any(|shape| matches!(
                                    &shape.shape,
                                    egui::Shape::Text(text)
                                        if dropdown.contains(text.pos)
                                            && text.galley.text() == selected
                                            && !text.galley.elided
                                )),
                                "{selected} must fit in its dropdown"
                            );
                        }
                        assert!(b.body.shapes[i].right() < b.body.modes[i].left());
                        assert!(b.body.shapes[i].bottom() < frequency.top());
                        assert!(b.body.modes[i].bottom() < mix.top());
                        let column_step =
                            knobs::CHOICE_SIZE + daw_unit_ui::layout::unit_column_gap();
                        assert!((mix.center().x - frequency.center().x - column_step).abs() < 0.01);
                        assert!((level.center().x - gain.center().x - column_step).abs() < 0.01);
                        assert_eq!(frequency.top(), mix.top());
                        assert_eq!(gain.top(), level.top());
                        assert!(frequency.right() < mix.left());
                        assert!(gain.right() < level.left());
                        assert!(frequency.bottom() < gain.top());
                        assert!(mix.bottom() < level.top());
                        assert!((gain.top() - frequency.bottom() - gap).abs() < 0.01);
                        assert!((level.top() - mix.bottom() - gap).abs() < 0.01);
                        assert!(b.body.knobs[i][2].bottom() < b.body.power[i].top());
                        assert!((band.bottom() - b.body.output.bottom()).abs() < 0.01);
                    }
                }
                if !compact {
                    assert_eq!(b.body.meter, Rect::NOTHING);
                }
                assert!(!app.dirty);
            }
        }
    }
}
#[test]
fn solo_is_ui_only_while_band_power_addition_and_removal_use_project_history() {
    let (mut app, ctx, effect) = fixture();
    frame(&mut app, &ctx, vec![]);
    let original = app.session.project.clone();
    let solo = app.effects_bounds.exciter_units[0].body.solo[1].center();
    click(&mut app, &ctx, solo);
    let daw_core::EffectSettings::Exciter(s) = &original.tracks[0].effects[0].unit else {
        unreachable!()
    };
    assert!(
        app.exciter_audition
            .solos
            .contains(&(effect, s.bands[1].id))
    );
    assert_eq!(app.session.project, original);
    assert!(!app.dirty);
    app.session.project.tracks[0].effects_compact = true;
    frame(&mut app, &ctx, vec![]);
    let solo = app.effects_bounds.exciter_units[0].body.solo[1].center();
    click(&mut app, &ctx, solo);
    assert!(app.exciter_audition.solos.is_empty());
    let other_solo = app.effects_bounds.exciter_units[0].body.solo[0].center();
    click(&mut app, &ctx, solo);
    click(&mut app, &ctx, other_solo);
    assert_eq!(app.exciter_audition.solos.len(), 2);
    assert!(!app.dirty);
    let power = app.effects_bounds.exciter_units[0].body.power[1].center();
    click(&mut app, &ctx, power);
    let daw_core::EffectSettings::Exciter(s) = &app.session.project.tracks[0].effects[0].unit
    else {
        unreachable!()
    };
    assert!(!s.bands[1].enabled);
    assert!(app.dirty);
    let add = app.effects_bounds.exciter_units[0].body.add.center();
    click(&mut app, &ctx, add);
    let daw_core::EffectSettings::Exciter(s) = &app.session.project.tracks[0].effects[0].unit
    else {
        unreachable!()
    };
    assert_eq!(s.bands.len(), 4);
    assert!(s.valid());
    // A different project cannot retain audition even when external IDs are reused.
    app.session.project.project_id = Id::new_v4();
    frame(&mut app, &ctx, vec![]);
    assert!(app.exciter_audition.solos.is_empty());
}
#[test]
fn shape_and_clip_mode_dropdowns_and_removal_preserve_surviving_band_routes() {
    let (mut app, ctx, _) = fixture();
    let daw_core::EffectSettings::Exciter(s) = &mut app.session.project.tracks[0].effects[0].unit
    else {
        unreachable!()
    };
    let removed = s.bands[0].id;
    let retained = s.bands[1].id;
    for id in [removed, retained] {
        let mut r = daw_core::Modulation::new(daw_core::ModulationParameter::ExciterGain);
        r.target = Some(id);
        s.modulations.push(r);
    }
    frame(&mut app, &ctx, vec![]);
    let shape = app.effects_bounds.exciter_units[0].body.shapes[0].center();
    click(&mut app, &ctx, shape);
    let choice = frame(&mut app, &ctx, vec![])
        .iter()
        .find_map(|shape| match &shape.shape {
            egui::Shape::Text(text) if text.galley.text() == "Full Range" => {
                Some(text.pos + text.galley.size() * 0.5)
            }
            _ => None,
        })
        .expect("Shape must expose Full Range");
    click(&mut app, &ctx, choice);
    let mode = app.effects_bounds.exciter_units[0].body.modes[0].center();
    click(&mut app, &ctx, mode);
    let shapes = frame(&mut app, &ctx, vec![]);
    let choice = shapes
        .iter()
        .find_map(|s| match &s.shape {
            egui::Shape::Text(t) if t.galley.text() == "Tube" => {
                Some(t.pos + t.galley.size() * 0.5)
            }
            _ => None,
        })
        .expect("Mode must open a dropdown");
    click(&mut app, &ctx, choice);
    let daw_core::EffectSettings::Exciter(s) = &app.session.project.tracks[0].effects[0].unit
    else {
        unreachable!()
    };
    assert_eq!(s.bands[0].shape, daw_unit_core::ExciterShape::FullRange);
    assert_eq!(s.bands[0].mode, daw_core::ExciterMode::Tube);
    let power = app.effects_bounds.exciter_units[0].body.power[0].center();
    let action = band_menu_item(&mut app, &ctx, power, "Remove band");
    click(&mut app, &ctx, action);
    let daw_core::EffectSettings::Exciter(s) = &app.session.project.tracks[0].effects[0].unit
    else {
        unreachable!()
    };
    assert_eq!(s.bands.len(), 2);
    assert!(s.valid());
    assert_eq!(s.modulations.len(), 1);
    assert_eq!(s.modulations[0].target, Some(retained));
    assert!(s.bands.iter().all(|b| b.id != removed));
}

#[test]
fn exciter_reorder_commits_on_release_moves_shape_and_frequency_and_supports_history() {
    for compact in [false, true] {
        for cancel in [false, true] {
            let (mut app, ctx, _) = fixture();
            let daw_core::EffectSettings::Exciter(settings) =
                &mut app.session.project.tracks[0].effects[0].unit
            else {
                unreachable!()
            };
            settings.bands[0].gain = 6.0 / 36.0;
            let mut route = daw_core::Modulation::new(daw_core::ModulationParameter::ExciterGain);
            route.target = Some(settings.bands[0].id);
            settings.modulations.push(route);
            app.session.project.tracks[0].effects_compact = compact;
            frame(&mut app, &ctx, vec![]);
            app.history = None;
            app.ensure_history();
            let before = app.session.project.clone();
            let bounds = &app.effects_bounds.exciter_units[0].body;
            let start = bounds.bands[0].left_center() + Vec2::new(2.0, 0.0);
            let end = bounds.bands[2].right_center() - Vec2::new(2.0, 0.0);
            let button = |pos, pressed| egui::Event::PointerButton {
                pos,
                pressed,
                button: egui::PointerButton::Primary,
                modifiers: Default::default(),
            };
            frame(
                &mut app,
                &ctx,
                vec![egui::Event::PointerMoved(start), button(start, true)],
            );
            frame(&mut app, &ctx, vec![egui::Event::PointerMoved(end)]);
            assert_eq!(app.session.project, before);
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
            if cancel {
                assert_eq!(app.session.project, before);
                continue;
            }
            let daw_core::EffectSettings::Exciter(old) = &before.tracks[0].effects[0].unit else {
                unreachable!()
            };
            let daw_core::EffectSettings::Exciter(new) =
                &app.session.project.tracks[0].effects[0].unit
            else {
                unreachable!()
            };
            assert_eq!(
                new.bands,
                [
                    old.bands[1].clone(),
                    old.bands[2].clone(),
                    old.bands[0].clone()
                ]
            );
            assert_eq!(new.modulations, old.modulations);
            app.session.project.validate().unwrap();
            let after = app.session.project.clone();
            assert_eq!(
                serde_json::from_slice::<daw_core::Project>(&serde_json::to_vec(&after).unwrap())
                    .unwrap(),
                after
            );
            app.perform_history_action(HistoryAction::Undo, &ctx);
            assert_eq!(app.session.project, before);
            app.perform_history_action(HistoryAction::Redo, &ctx);
            assert_eq!(app.session.project, after);
        }
    }
}
