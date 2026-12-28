use super::*;
fn fixture() -> (DawUi, egui::Context, Id) {
    let mut app = DawUi::default();
    let track = app.session.project.add_track().unwrap();
    let effect = daw_core::EffectInstance::multiband_compressor();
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
#[test]
fn band_controls_fit_shared_geometry_solo_is_not_an_edit_and_band_power_retains_audio_range() {
    for compact in [false, true] {
        for scale in [1.0, 1.5, 2.0] {
            let (mut app, ctx, effect) = fixture();
            ctx.set_pixels_per_point(scale);
            app.session.project.tracks[0].effects_compact = compact;
            frame(&mut app, &ctx, vec![]);
            let b = &app.effects_bounds.multiband_compressor_units[0];
            assert!(b.header.is_positive());
            assert_eq!(b.body.bands.len(), 3);
            assert_eq!(b.body.crossovers.len(), if compact { 0 } else { 2 });
            for (i, band) in b.body.bands.iter().enumerate() {
                assert_eq!(band.width(), daw_unit_ui::layout::unit_columns_width(2));
                assert!(band.contains_rect(b.body.power[i]));
                assert!(band.contains_rect(b.body.solo[i]));
                assert!(
                    band.bottom() <= b.body.output.bottom() + 0.5,
                    "band: {band:?}, output: {:?}",
                    b.body.output
                );
                if !compact {
                    for knob in b.body.knobs[i] {
                        assert!(band.contains_rect(knob));
                    }
                    assert!(band.contains_rect(b.body.modes[i]));
                }
            }
            let solo = b.body.solo[1].center();
            let original = app.session.project.clone();
            app.dirty = false;
            click(&mut app, &ctx, solo);
            assert_eq!(app.session.project, original);
            assert!(!app.dirty);
            let band = app.session.project.tracks[0].effects[0]
                .unit
                .band_ids()
                .nth(1)
                .unwrap();
            assert!(app.exciter_audition.solos.contains(&(effect, band)));
            let power = app.effects_bounds.multiband_compressor_units[0].body.power[1].center();
            click(&mut app, &ctx, power);
            let daw_core::EffectSettings::MultibandCompressor(s) =
                &app.session.project.tracks[0].effects[0].unit
            else {
                unreachable!()
            };
            assert!(!s.bands[1].enabled);
            assert!(app.exciter_audition.solos.contains(&(effect, band)));
            let unit = app.effects_bounds.multiband_compressor_units[0]
                .power
                .center();
            click(&mut app, &ctx, unit);
            assert!(app.exciter_audition.solos.is_empty());
        }
    }
}
#[test]
fn eq_solo_uses_the_same_button_and_never_changes_project_settings() {
    let (mut app, ctx, _) = fixture();
    let eq = daw_core::EffectInstance::multiband_equalizer();
    let effect = eq.id;
    let band = eq.unit.band_ids().next().unwrap();
    app.session.project.tracks[0].effects = vec![eq];
    frame(&mut app, &ctx, vec![]);
    app.dirty = false;
    let original = app.session.project.clone();
    let b = &app.effects_bounds.multiband_eq_units[0];
    assert!(b.bands[0].contains_rect(b.band_solo[0]));
    let point = b.band_solo[0].center();
    click(&mut app, &ctx, point);
    assert_eq!(app.session.project, original);
    assert!(!app.dirty);
    assert!(app.exciter_audition.solos.contains(&(effect, band)));
    let power = app.effects_bounds.multiband_eq_units[0].power.center();
    click(&mut app, &ctx, power);
    assert!(app.exciter_audition.solos.is_empty());
}

fn open_band_menu(
    app: &mut DawUi,
    ctx: &egui::Context,
    point: Pos2,
) -> Vec<egui::epaint::ClippedShape> {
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
}
fn menu_action(app: &mut DawUi, ctx: &egui::Context, point: Pos2, label: &str) {
    let shapes = open_band_menu(app, ctx, point);
    let point = shapes
        .iter()
        .find_map(|s| match &s.shape {
            egui::Shape::Text(t) if t.galley.text() == label => Some(t.pos + t.galley.size() * 0.5),
            _ => None,
        })
        .unwrap_or_else(|| panic!("missing band action: {label}"));
    click(app, ctx, point);
}
#[test]
fn band_context_menu_edits_power_and_removal_but_keeps_solo_temporary() {
    let (mut app, ctx, effect) = fixture();
    frame(&mut app, &ctx, vec![]);
    let band = app.session.project.tracks[0].effects[0]
        .unit
        .band_ids()
        .next()
        .unwrap();
    let point = app.effects_bounds.multiband_compressor_units[0].body.bands[0].left_top()
        + egui::vec2(3.0, 40.0);
    menu_action(&mut app, &ctx, point, "Disable band");
    let daw_core::EffectSettings::MultibandCompressor(s) =
        &app.session.project.tracks[0].effects[0].unit
    else {
        unreachable!()
    };
    assert!(!s.bands[0].enabled);
    assert!(app.dirty);
    let original = app.session.project.clone();
    app.dirty = false;
    let knob = app.effects_bounds.multiband_compressor_units[0].body.knobs[0][0].center();
    menu_action(&mut app, &ctx, knob, "Solo");
    assert!(app.exciter_audition.solos.contains(&(effect, band)));
    assert_eq!(app.session.project, original);
    assert!(!app.dirty);
    let solo = app.effects_bounds.multiband_compressor_units[0].body.solo[0].center();
    menu_action(&mut app, &ctx, solo, "Enable band");
    let daw_core::EffectSettings::MultibandCompressor(s) =
        &app.session.project.tracks[0].effects[0].unit
    else {
        unreachable!()
    };
    assert!(s.bands[0].enabled);
    menu_action(&mut app, &ctx, point, "Remove band");
    let daw_core::EffectSettings::MultibandCompressor(s) =
        &app.session.project.tracks[0].effects[0].unit
    else {
        unreachable!()
    };
    assert_eq!(s.bands.len(), 2);
    assert!(s.valid());
    assert!(!s.bands.iter().any(|b| b.id == band));
    assert!(!app.exciter_audition.solos.contains(&(effect, band)));
    menu_action(&mut app, &ctx, point, "Remove band");
    let original = app.session.project.clone();
    app.dirty = false;
    menu_action(&mut app, &ctx, point, "Remove band");
    assert_eq!(app.session.project, original);
    assert!(!app.dirty);
}

#[test]
fn eq_band_context_menu_keeps_solo_temporary_and_can_remove_the_last_band() {
    let (mut app, ctx, _) = fixture();
    let eq = daw_core::EffectInstance::multiband_equalizer();
    let effect = eq.id;
    let band = eq.unit.band_ids().next().unwrap();
    app.session.project.tracks[0].effects = vec![eq];
    frame(&mut app, &ctx, vec![]);
    let point =
        app.effects_bounds.multiband_eq_units[0].bands[0].left_top() + egui::vec2(3.0, 40.0);
    menu_action(&mut app, &ctx, point, "Disable band");
    let daw_core::EffectSettings::MultibandEq(s) = &app.session.project.tracks[0].effects[0].unit
    else {
        unreachable!()
    };
    assert!(!s.bands[0].enabled);
    let original = app.session.project.clone();
    app.dirty = false;
    let knob = app.effects_bounds.multiband_eq_units[0].knobs[0][0].center();
    menu_action(&mut app, &ctx, knob, "Solo");
    assert_eq!(app.session.project, original);
    assert!(!app.dirty);
    assert!(app.exciter_audition.solos.contains(&(effect, band)));
    let solo = app.effects_bounds.multiband_eq_units[0].band_solo[0].center();
    menu_action(&mut app, &ctx, solo, "Enable band");
    let daw_core::EffectSettings::MultibandEq(s) = &app.session.project.tracks[0].effects[0].unit
    else {
        unreachable!()
    };
    assert!(s.bands[0].enabled);
    menu_action(&mut app, &ctx, point, "Remove band");
    let daw_core::EffectSettings::MultibandEq(s) = &app.session.project.tracks[0].effects[0].unit
    else {
        unreachable!()
    };
    assert!(s.bands.is_empty());
    assert!(s.valid());
    assert!(!app.exciter_audition.solos.contains(&(effect, band)));
    assert!(app.dirty);
}

#[test]
fn eq_plot_handle_menu_toggles_power_and_removes_the_last_band() {
    fn bands(app: &DawUi) -> &[daw_core::MultibandEqBand] {
        let daw_core::EffectSettings::MultibandEq(settings) =
            &app.session.project.tracks[0].effects[0].unit
        else {
            panic!("expected Multiband EQ");
        };
        &settings.bands
    }

    let (mut app, ctx, _) = fixture();
    app.session.project.tracks[0].effects = vec![daw_core::EffectInstance::multiband_equalizer()];
    let original = bands(&app)[0].clone();
    frame(&mut app, &ctx, vec![]);
    let graph = &app.effects_bounds.multiband_eq_units[0].graph;
    let point = graph.nodes[0].center();
    let blank = graph.plot.left_top() + egui::vec2(10.0, 10.0);
    let labels = |shapes: Vec<egui::epaint::ClippedShape>| {
        shapes
            .into_iter()
            .filter_map(|s| match s.shape {
                egui::Shape::Text(t) => Some(t.galley.text().to_owned()),
                _ => None,
            })
            .filter(|label| matches!(label.as_str(), "Enable" | "Disable" | "Remove" | "Solo"))
            .collect::<Vec<_>>()
    };
    assert!(!labels(open_band_menu(&mut app, &ctx, blank)).contains(&"Remove".to_owned()));
    assert_eq!(
        labels(open_band_menu(&mut app, &ctx, point)),
        ["Disable", "Remove"]
    );
    assert_eq!(bands(&app), std::slice::from_ref(&original));
    // Close the observed menu so the helper can open it again.
    click(&mut app, &ctx, blank);
    menu_action(&mut app, &ctx, point, "Disable");
    assert!(!bands(&app)[0].enabled);
    assert_eq!(
        labels(open_band_menu(&mut app, &ctx, point)),
        ["Enable", "Remove"]
    );
    click(&mut app, &ctx, blank);
    menu_action(&mut app, &ctx, point, "Enable");
    assert_eq!(bands(&app), [original]);
    menu_action(&mut app, &ctx, point, "Disable");
    menu_action(&mut app, &ctx, point, "Remove");
    assert!(bands(&app).is_empty());
}

#[test]
fn eq_plot_actions_edit_the_selected_group_in_one_undo_step() {
    fn settings(app: &DawUi) -> &daw_core::MultibandEqSettings {
        let daw_core::EffectSettings::MultibandEq(settings) =
            &app.session.project.tracks[0].effects[0].unit
        else {
            panic!("expected Multiband EQ");
        };
        settings
    }

    let (mut app, ctx, _) = fixture();
    let mut eq = daw_core::EffectInstance::multiband_equalizer();
    let daw_core::EffectSettings::MultibandEq(bands) = &mut eq.unit else {
        unreachable!()
    };
    bands.bands.extend([
        daw_core::MultibandEqBand {
            frequency_hz: 3000.0,
            enabled: false,
            ..Default::default()
        },
        daw_core::MultibandEqBand {
            frequency_hz: 8000.0,
            ..Default::default()
        },
    ]);
    let original = bands.clone();
    app.session.project.tracks[0].effects = vec![eq];
    frame(&mut app, &ctx, vec![]);
    app.history = None;
    app.ensure_history();
    let graph = &app.effects_bounds.multiband_eq_units[0].graph;
    let [first, second, third] = std::array::from_fn(|i| graph.nodes[i].center());
    let select_group = |app: &mut DawUi| {
        click(app, &ctx, first);
        let modifiers = egui::Modifiers {
            shift: true,
            ..Default::default()
        };
        for pressed in [true, false] {
            frame(
                app,
                &ctx,
                vec![
                    egui::Event::ModifiersChanged(modifiers),
                    egui::Event::PointerMoved(second),
                    egui::Event::PointerButton {
                        pos: second,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers,
                    },
                ],
            );
        }
        assert_eq!(
            app.effects_bounds.multiband_eq_units[0]
                .graph
                .selected_handles,
            [original.bands[0].id, original.bands[1].id],
        );
    };
    let undo = |app: &mut DawUi| {
        app.perform_history_action(crate::history::HistoryAction::Undo, &ctx);
        frame(app, &ctx, vec![]);
        assert_eq!(settings(app), &original);
    };
    select_group(&mut app);
    menu_action(&mut app, &ctx, first, "Disable");
    assert!(!settings(&app).bands[0].enabled && !settings(&app).bands[1].enabled);
    assert!(settings(&app).bands[2].enabled);
    undo(&mut app);

    select_group(&mut app);
    menu_action(&mut app, &ctx, second, "Enable");
    assert!(settings(&app).bands.iter().all(|band| band.enabled));
    undo(&mut app);

    select_group(&mut app);
    menu_action(&mut app, &ctx, third, "Remove");
    assert_eq!(settings(&app).bands, original.bands[..2]);
    undo(&mut app);

    select_group(&mut app);
    menu_action(&mut app, &ctx, first, "Remove");
    assert_eq!(settings(&app).bands, original.bands[2..]);
    undo(&mut app);

    select_group(&mut app);
    assert_eq!(
        app.effects_bounds.multiband_eq_units[0]
            .graph
            .selected_handles
            .len(),
        2
    );
    for repeat in [false, true] {
        frame(
            &mut app,
            &ctx,
            vec![egui::Event::Key {
                key: egui::Key::Delete,
                physical_key: Some(egui::Key::Delete),
                pressed: true,
                repeat,
                modifiers: Default::default(),
            }],
        );
        assert_eq!(settings(&app).bands, original.bands[2..]);
    }
    undo(&mut app);
}

#[test]
fn compressor_crossover_graph_previews_without_edits_and_commits_one_undo_step() {
    fn settings(app: &DawUi, master: bool) -> daw_core::MultibandCompressorSettings {
        let effects = if master {
            &app.session.project.master.effects
        } else {
            &app.session.project.tracks[0].effects
        };
        let daw_core::EffectSettings::MultibandCompressor(s) = &effects[0].unit else {
            panic!()
        };
        s.clone()
    }
    fn button(p: Pos2, pressed: bool) -> egui::Event {
        egui::Event::PointerButton {
            pos: p,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        }
    }
    for master in [false, true] {
        for cancel in [false, true] {
            let (mut app, ctx, _) = fixture();
            if master {
                app.session.project.master.effects =
                    std::mem::take(&mut app.session.project.tracks[0].effects);
                app.master_selected = true;
            }
            frame(&mut app, &ctx, vec![]);
            app.dirty = false;
            app.history = None;
            app.ensure_history();
            let original = settings(&app, master);
            let start = app.effects_bounds.multiband_compressor_units[0]
                .body
                .crossover_markers[0]
                .center();
            let end = start + Vec2::new(20.0, 0.0);
            frame(
                &mut app,
                &ctx,
                vec![egui::Event::PointerMoved(start), button(start, true)],
            );
            frame(&mut app, &ctx, vec![egui::Event::PointerMoved(end)]);
            assert_eq!(settings(&app, master), original);
            assert!(!app.dirty);
            let preview = app.graph_preview.published_plan(&app.session);
            let target = if master {
                daw_core::EffectChainTarget::Master
            } else {
                daw_core::EffectChainTarget::Track(app.session.project.tracks[0].id)
            };
            let (chain, _) = preview.project.effect_chain(target).unwrap();
            let daw_core::EffectSettings::MultibandCompressor(s) = &chain[0].unit else {
                panic!()
            };
            assert!(s.bands[0].upper_hz > original.bands[0].upper_hz);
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
                assert_eq!(settings(&app, master), original);
                assert!(!app.dirty);
            } else {
                let changed = settings(&app, master);
                assert!(changed.bands[0].upper_hz > original.bands[0].upper_hz);
                app.perform_history_action(HistoryAction::Undo, &ctx);
                assert_eq!(settings(&app, master), original);
                app.perform_history_action(HistoryAction::Redo, &ctx);
                assert_eq!(settings(&app, master), changed);
            }
        }
    }
}

#[test]
fn compressor_threshold_graph_previews_without_edits_and_commits_one_undo_step() {
    fn settings(app: &DawUi, master: bool) -> daw_core::MultibandCompressorSettings {
        let effects = if master {
            &app.session.project.master.effects
        } else {
            &app.session.project.tracks[0].effects
        };
        let daw_core::EffectSettings::MultibandCompressor(s) = &effects[0].unit else {
            panic!()
        };
        s.clone()
    }
    fn button(p: Pos2, pressed: bool) -> egui::Event {
        egui::Event::PointerButton {
            pos: p,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        }
    }
    for master in [false, true] {
        for cancel in [false, true] {
            let (mut app, ctx, _) = fixture();
            if master {
                app.session.project.master.effects =
                    std::mem::take(&mut app.session.project.tracks[0].effects);
                app.master_selected = true;
            }
            frame(&mut app, &ctx, vec![]);
            app.dirty = false;
            app.history = None;
            app.ensure_history();
            let original = settings(&app, master);
            let start = app.effects_bounds.multiband_compressor_units[0]
                .body
                .threshold_markers[0]
                .center();
            let end = start + Vec2::new(0.0, -15.0);
            frame(
                &mut app,
                &ctx,
                vec![egui::Event::PointerMoved(start), button(start, true)],
            );
            frame(&mut app, &ctx, vec![egui::Event::PointerMoved(end)]);
            assert_eq!(settings(&app, master), original);
            assert!(!app.dirty);
            let preview = app.graph_preview.published_plan(&app.session);
            let target = if master {
                daw_core::EffectChainTarget::Master
            } else {
                daw_core::EffectChainTarget::Track(app.session.project.tracks[0].id)
            };
            let (chain, _) = preview.project.effect_chain(target).unwrap();
            let daw_core::EffectSettings::MultibandCompressor(s) = &chain[0].unit else {
                panic!()
            };
            assert!(s.bands[0].threshold_db > original.bands[0].threshold_db);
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
                assert_eq!(settings(&app, master), original);
                assert!(!app.dirty);
            } else {
                let changed = settings(&app, master);
                assert!(changed.bands[0].threshold_db > original.bands[0].threshold_db);
                app.perform_history_action(HistoryAction::Undo, &ctx);
                assert_eq!(settings(&app, master), original);
                app.perform_history_action(HistoryAction::Redo, &ctx);
                assert_eq!(settings(&app, master), changed);
            }
        }
    }
}

#[test]
fn compressor_curve_previews_without_edits_and_commits_one_undo_step() {
    fn settings(app: &DawUi, master: bool) -> daw_core::CompressorSettings {
        let effects = if master {
            &app.session.project.master.effects
        } else {
            &app.session.project.tracks[0].effects
        };
        let daw_core::EffectSettings::Compressor(s) = &effects[0].unit else {
            panic!()
        };
        s.clone()
    }
    fn button(p: Pos2, pressed: bool) -> egui::Event {
        egui::Event::PointerButton {
            pos: p,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        }
    }
    for master in [false, true] {
        for cancel in [false, true] {
            let (mut app, ctx, _) = fixture();
            app.session.project.tracks[0].effects = vec![daw_core::EffectInstance::compressor()];
            if master {
                app.session.project.master.effects =
                    std::mem::take(&mut app.session.project.tracks[0].effects);
                app.master_selected = true;
            }
            frame(&mut app, &ctx, vec![]);
            app.dirty = false;
            app.history = None;
            app.ensure_history();
            let original = settings(&app, master);
            let start = app.effects_bounds.compressor_units[0].graph.handle.center();
            let end = start + Vec2::new(-15.0, 20.0);
            frame(
                &mut app,
                &ctx,
                vec![egui::Event::PointerMoved(start), button(start, true)],
            );
            frame(&mut app, &ctx, vec![egui::Event::PointerMoved(end)]);
            assert_eq!(settings(&app, master), original);
            assert!(!app.dirty);
            let preview = app.graph_preview.published_plan(&app.session);
            let target = if master {
                daw_core::EffectChainTarget::Master
            } else {
                daw_core::EffectChainTarget::Track(app.session.project.tracks[0].id)
            };
            let (chain, _) = preview.project.effect_chain(target).unwrap();
            let daw_core::EffectSettings::Compressor(s) = &chain[0].unit else {
                panic!()
            };
            assert!(s.threshold_db < original.threshold_db);
            assert!(s.ratio > original.ratio);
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
                assert_eq!(settings(&app, master), original);
                assert!(!app.dirty);
            } else {
                let changed = settings(&app, master);
                assert!(changed.threshold_db < original.threshold_db);
                assert!(changed.ratio > original.ratio);
                app.perform_history_action(HistoryAction::Undo, &ctx);
                assert_eq!(settings(&app, master), original);
                app.perform_history_action(HistoryAction::Redo, &ctx);
                assert_eq!(settings(&app, master), changed);
            }
        }
    }
}
