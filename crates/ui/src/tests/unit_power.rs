use super::*;
use daw_core::InstrumentComponent as C;

fn click_at(app: &mut DawUi, ctx: &egui::Context, pos: Pos2) {
    for pressed in [true, false] {
        frame(
            app,
            ctx,
            vec![egui::Event::PointerMoved(pos), button(pos, pressed)],
        );
    }
    frame(app, ctx, vec![]);
}

fn open_menu(app: &mut DawUi, ctx: &egui::Context, pos: Pos2, label: &str) -> Pos2 {
    for pressed in [true, false] {
        frame(
            app,
            ctx,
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
    let size = ctx
        .data(|data| data.get_temp::<Vec2>(egui::Id::new("test-frame-size")))
        .unwrap_or(Vec2::new(1280.0, 800.0));
    let shapes = frame_shapes(app, ctx, vec![], size);
    let item = shapes
        .iter()
        .find_map(|s| match &s.shape {
            egui::Shape::Text(t) if t.galley.text() == label => {
                Some(Rect::from_min_size(t.pos, t.galley.size()))
            }
            _ => None,
        })
        .unwrap_or_else(|| {
            panic!(
                "power menu action {label}, at {pos:?}; text: {:?}",
                shapes
                    .iter()
                    .filter_map(|s| if let egui::Shape::Text(t) = &s.shape {
                        Some(t.galley.text())
                    } else {
                        None
                    })
                    .collect::<Vec<_>>()
            )
        });
    item.center()
}

#[test]
fn component_power_menu_changes_selected_group_and_undoes_together() {
    for main in [false, true] {
        for mixed in [false, true] {
            let mut app = DawUi::default();
            let track = app.session.project.add_midi_track().unwrap();
            app.session.project.tracks[0].instrument =
                Some(daw_core::OscillatorSettings::default().into());
            let i = app.session.project.tracks[0].instrument.as_mut().unwrap();
            let owner = if main {
                i.main.macro_module.add();
                i.main.envelopes.push(daw_core::EnvelopeInstance::default());
                i.main.envelopes[0].present = true;
                i.main.envelopes[0].mode = daw_core::EnvelopeMode::Retrigger;
                i.main.envelopes[0].enabled = !mixed;
                i.main.id
            } else {
                i.layers[0].amplitude.present = true;
                i.layers[0].amplitude.enabled = !mixed;
                i.layers[0].id
            };
            let first = if main {
                C::Envelope(i.main.envelopes[0].id)
            } else {
                C::Oscillators
            };
            let second = if main { C::Macros } else { C::Amplitude };
            app.select_track(track, false);
            let ctx = context();
            ctx.data_mut(|data| {
                data.insert_temp(egui::Id::new("test-frame-size"), Vec2::new(1280.0, 1100.0))
            });
            app.set_view_mode(ViewMode::Instrument, &ctx);
            app.set_instrument_subview(
                if main {
                    crate::instrument_workspace::InstrumentSubview::Modulation
                } else {
                    crate::instrument_workspace::InstrumentSubview::Sources
                },
                &ctx,
            );
            for _ in 0..3 {
                frame(&mut app, &ctx, vec![]);
            }
            let rect = app
                .instrument_ui
                .component_bounds
                .iter()
                .find(|(o, c, _)| *o == owner && *c == first)
                .unwrap()
                .2;
            let pos = if main {
                unit_title_point(rect)
            } else {
                app.midi_editor.layer_bounds[&owner]
                    .oscillator_header
                    .center()
            };
            click_at(&mut app, &ctx, pos);
            app.instrument_ui.selected_components =
                [(owner, first), (owner, second)].into_iter().collect();
            let before = app.session.project.clone();
            app.dirty = false;
            let item = open_menu(
                &mut app,
                &ctx,
                pos,
                if mixed { "Enable" } else { "Disable" },
            );
            assert!(!app.dirty);
            assert_eq!(app.instrument_ui.selected_components.len(), 2);
            click_at(&mut app, &ctx, item);
            let mut i = app.session.project.tracks[0].instrument.clone().unwrap();
            for unit in [first, second] {
                let enabled = if main {
                    crate::unit_power::bus_enabled(&mut i.main, unit)
                } else {
                    crate::unit_power::layer_enabled(&mut i.layers[0], unit)
                };
                assert_eq!(enabled.copied(), Some(mixed));
            }
            assert!(app.dirty);
            assert_eq!(app.instrument_ui.selected_components.len(), 2);
            app.perform_history_action(HistoryAction::Undo, &ctx);
            assert_eq!(app.session.project, before);
        }
    }
}

#[test]
fn oscillator_header_menu_separates_power_and_removes_the_whole_unit() {
    let mut app = DawUi::default();
    let track = app.session.project.add_midi_track().unwrap();
    let settings = app.session.project.instrument_settings_mut(track).unwrap();
    let layer = &mut settings.layers[0];
    layer.oscillators.push(Default::default());
    let mut route = daw_core::Modulation::new(daw_core::ModulationParameter::Pitch);
    route.target = Some(layer.oscillators[0].id);
    layer.oscillator_modulations.push(route);
    layer.amplitude.present = true;
    let layer_id = layer.id;
    let before = settings.clone();
    app.select_track(track, false);
    let ctx = context();
    let size = Vec2::new(1280.0, 1100.0);
    ctx.data_mut(|data| data.insert_temp(egui::Id::new("test-frame-size"), size));
    app.set_view_mode(ViewMode::Instrument, &ctx);
    app.set_instrument_subview(
        crate::instrument_workspace::InstrumentSubview::Sources,
        &ctx,
    );
    for _ in 0..3 {
        frame(&mut app, &ctx, vec![]);
    }
    let header = unit_title_point(app.midi_editor.layer_bounds[&layer_id].oscillator_header);
    open_menu(&mut app, &ctx, header, "Disable");
    let shapes = frame_shapes(&mut app, &ctx, vec![], size);
    let row = |label| {
        shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Text(text) if text.galley.text() == label => {
                    Some(Rect::from_min_size(text.pos, text.galley.size()))
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("Missing menu action {label}"))
    };
    let remove = row("Remove");
    let collapse = row("Collapse");
    let replace = row("Replace with");
    assert!(collapse.bottom() < replace.top());
    assert!(replace.bottom() < remove.top());
    for (above, below) in [(collapse, replace), (replace, remove)] {
        assert!(shapes.iter().any(|shape| matches!(&shape.shape,
            egui::Shape::LineSegment { points: [a, b], .. }
                if a.y == b.y && a.y > above.bottom() && a.y < below.top()
                    && a.x <= remove.left() && b.x >= remove.right())));
    }

    frame(
        &mut app,
        &ctx,
        vec![egui::Event::PointerMoved(replace.center())],
    );
    frame(&mut app, &ctx, vec![]);
    let submenu = frame_shapes(&mut app, &ctx, vec![], size);
    let noise = submenu
        .iter()
        .find_map(|shape| match &shape.shape {
            egui::Shape::Text(text) if text.galley.text() == "Noise" => {
                Some(Rect::from_min_size(text.pos, text.galley.size()).center())
            }
            _ => None,
        })
        .expect("Noise in source replacement submenu");
    click_at(&mut app, &ctx, noise);
    let layer = &app
        .session
        .project
        .instrument_settings(track)
        .unwrap()
        .layers[0];
    assert!(layer.noise.is_some() && layer.oscillators.is_empty());
    app.perform_history_action(HistoryAction::Undo, &ctx);
    frame(&mut app, &ctx, vec![]);
    let header = unit_title_point(app.midi_editor.layer_bounds[&layer_id].oscillator_header);
    let remove = open_menu(&mut app, &ctx, header, "Remove");

    assert_eq!(
        app.session.project.instrument_settings(track),
        Some(&before)
    );
    click_at(&mut app, &ctx, remove);
    let mut expected = before.clone();
    expected.layers[0].oscillators.clear();
    expected.layers[0].oscillator_modulations.clear();
    assert_eq!(
        app.session.project.instrument_settings(track),
        Some(&expected)
    );
    app.perform_history_action(HistoryAction::Undo, &ctx);
    assert_eq!(
        app.session.project.instrument_settings(track),
        Some(&before)
    );
    app.perform_history_action(HistoryAction::Redo, &ctx);
    assert_eq!(
        app.session.project.instrument_settings(track),
        Some(&expected)
    );
}

#[test]
fn effect_menu_powers_and_removes_the_group_or_unselected_target() {
    for target in ["track", "master", "layer"] {
        for selected in [false, true] {
            let mut app = DawUi::default();
            let track = app.session.project.add_midi_track().unwrap();
            let effects = vec![
                daw_core::EffectInstance::drive(),
                daw_core::EffectInstance::equalizer(),
            ];
            let ids: Vec<_> = effects.iter().map(|e| e.id).collect();
            let owner = app.session.project.tracks[0]
                .instrument
                .as_ref()
                .unwrap()
                .layers[0]
                .id;
            match target {
                "master" => app.session.project.master.effects = effects,
                "layer" => {
                    app.session.project.tracks[0]
                        .instrument
                        .as_mut()
                        .unwrap()
                        .layers[0]
                        .effects = effects
                }
                _ => app.session.project.tracks[0].effects = effects,
            }
            app.select_track(track, false);
            let ctx = context();
            app.set_view_mode(
                if target == "layer" {
                    ViewMode::Instrument
                } else {
                    ViewMode::Timeline
                },
                &ctx,
            );
            app.master_selected = target == "master";
            if target == "layer" {
                app.set_instrument_subview(
                    crate::instrument_workspace::InstrumentSubview::Effects,
                    &ctx,
                );
            }
            frame(&mut app, &ctx, vec![]);
            let rect = if target == "layer" {
                app.instrument_ui
                    .effect_slots
                    .iter()
                    .find(|(_, id, _)| *id == ids[0])
                    .unwrap()
                    .2
            } else {
                app.effects_bounds.chain[0].1
            };
            let pos = unit_slot_point(rect);
            click_at(&mut app, &ctx, pos);
            let selection: HashSet<_> = if selected {
                ids.iter().copied().collect()
            } else {
                [ids[1]].into_iter().collect()
            };
            app.selected_effects = selection.clone();
            app.instrument_ui.effects_layer = (target == "layer").then_some(owner);
            let before = app.session.project.clone();
            let item = open_menu(&mut app, &ctx, pos, "Disable");
            click_at(&mut app, &ctx, item);
            let mut effects = match target {
                "master" => app.session.project.master.effects.clone(),
                "layer" => app.session.project.tracks[0]
                    .instrument
                    .as_ref()
                    .unwrap()
                    .layers[0]
                    .effects
                    .clone(),
                _ => app.session.project.tracks[0].effects.clone(),
            };
            assert_eq!(app.selected_effects.len(), if selected { 2 } else { 1 });
            assert_eq!(effects[0].unit.enabled_mut().copied(), Some(false));
            assert_eq!(effects[1].unit.enabled_mut().copied(), Some(!selected));
            app.perform_history_action(HistoryAction::Undo, &ctx);
            assert_eq!(app.session.project, before);
            frame(&mut app, &ctx, vec![]);
            click_at(&mut app, &ctx, pos);
            app.selected_effects = selection;
            app.instrument_ui.effects_layer = (target == "layer").then_some(owner);
            let item = open_menu(&mut app, &ctx, pos, "Remove");
            click_at(&mut app, &ctx, item);
            let remaining = match target {
                "master" => &app.session.project.master.effects,
                "layer" => {
                    &app.session.project.tracks[0]
                        .instrument
                        .as_ref()
                        .unwrap()
                        .layers[0]
                        .effects
                }
                _ => &app.session.project.tracks[0].effects,
            };
            let expected = if selected { &ids[2..] } else { &ids[1..] };
            assert_eq!(
                remaining.iter().map(|effect| effect.id).collect::<Vec<_>>(),
                expected
            );
            app.perform_history_action(HistoryAction::Undo, &ctx);
            assert_eq!(app.session.project, before);
        }
    }
}

#[test]
fn every_component_menu_toggles_in_expanded_and_collapsed_rows() {
    for kind in [
        "oscillator",
        "sampler",
        "granulizer",
        "envelope",
        "lfo",
        "macro",
        "amplitude",
    ] {
        for compact in [false, true] {
            let mut app = DawUi::default();
            let track = app.session.project.add_midi_track().unwrap();
            compact_instrument_buses(app.session.project.instrument_settings_mut(track).unwrap());
            let layer = &mut app.session.project.tracks[0]
                .instrument
                .as_mut()
                .unwrap()
                .layers[0];
            layer.collapsed = compact;
            layer.oscillators.clear();
            let unit = match kind {
                "oscillator" => {
                    layer.oscillators.push(Default::default());
                    layer.oscillator_collapsed = compact;
                    C::Oscillators
                }
                "sampler" | "granulizer" => {
                    let mut sample = if kind == "granulizer" {
                        daw_core::SamplerSettings::granular()
                    } else {
                        Default::default()
                    };
                    sample.collapsed = compact;
                    layer.sampler = Some(sample);
                    C::Sampler
                }
                "envelope" => {
                    let e = daw_core::EnvelopeInstance {
                        collapsed: compact,
                        ..Default::default()
                    };
                    let id = e.id;
                    layer.envelopes.push(e);
                    C::Envelope(id)
                }
                "lfo" => {
                    let lfo = daw_core::LfoInstance {
                        collapsed: compact,
                        ..Default::default()
                    };
                    let id = lfo.id;
                    layer.lfos.push(lfo);
                    C::Lfo(id)
                }
                "macro" => {
                    layer.macro_module.add();
                    layer.macro_module.collapsed = compact;
                    C::Macros
                }
                _ => {
                    layer.amplitude.present = true;
                    layer.amplitude.collapsed = compact;
                    C::Amplitude
                }
            };
            let owner = layer.id;
            app.select_track(track, false);
            let ctx = context();
            app.set_view_mode(ViewMode::Instrument, &ctx);
            use crate::instrument_workspace::InstrumentSubview;
            let subview = if matches!(kind, "envelope" | "lfo" | "macro") {
                InstrumentSubview::Modulation
            } else {
                InstrumentSubview::Layer
            };
            app.set_instrument_subview(subview, &ctx);
            for _ in 0..3 {
                frame(&mut app, &ctx, vec![]);
            }
            for label in ["Disable", "Enable"] {
                let header = app
                    .instrument_ui
                    .component_bounds
                    .iter()
                    .rev()
                    .find(|(o, c, _)| *o == owner && *c == unit)
                    .unwrap()
                    .2;
                let before = app.session.project.clone();
                let item = open_menu(&mut app, &ctx, unit_title_point(header), label);
                assert_eq!(app.session.project, before, "opening {kind} menu");
                frame(
                    &mut app,
                    &ctx,
                    vec![egui::Event::PointerMoved(item), button(item, true)],
                );
                assert_eq!(app.session.project, before, "pressing {kind} action");
                frame(&mut app, &ctx, vec![button(item, false)]);
                frame(&mut app, &ctx, vec![]);
                let layer = &mut app.session.project.tracks[0]
                    .instrument
                    .as_mut()
                    .unwrap()
                    .layers[0];
                assert_eq!(
                    crate::unit_power::layer_enabled(layer, unit).copied(),
                    Some(label == "Enable"),
                    "{kind}, compact={compact}"
                );
            }
        }
    }
}

#[test]
fn provider_lanes_remove_selected_units_from_the_menu_or_keyboard() {
    use crate::instrument_workspace::InstrumentSubview;
    for subview in [InstrumentSubview::Lfos, InstrumentSubview::Envelopes] {
        let mut app = DawUi::default();
        let track = app.session.project.add_midi_track().unwrap();
        let instrument = app.session.project.tracks[0].instrument.as_mut().unwrap();
        instrument.lfo_lane.lfos = (0..3)
            .map(|_| daw_core::LfoInstance {
                collapsed: true,
                ..Default::default()
            })
            .collect();
        instrument.envelope_lane.envelopes = (0..3)
            .map(|_| daw_core::EnvelopeInstance {
                collapsed: true,
                ..Default::default()
            })
            .collect();
        let owner = if subview == InstrumentSubview::Lfos {
            instrument.lfo_lane.id
        } else {
            instrument.envelope_lane.id
        };
        let ctx = context();
        app.select_track(track, false);
        app.set_view_mode(ViewMode::Instrument, &ctx);
        app.set_instrument_subview(subview, &ctx);
        let before = app.session.project.clone();
        for via_menu in [true, false] {
            for _ in 0..3 {
                frame(&mut app, &ctx, vec![]);
            }
            let slots: Vec<_> = app
                .instrument_ui
                .component_slots
                .iter()
                .filter_map(|(id, unit, rect)| (*id == owner).then_some((*unit, *rect)))
                .collect();
            let &[(first, rect), (_, _), (last, last_rect)] = slots.as_slice() else {
                panic!("Expected three units in {subview:?}");
            };
            let pos = unit_title_point(rect);
            click_at(&mut app, &ctx, pos);
            let pos_last = unit_title_point(last_rect);
            for pressed in [true, false] {
                frame(
                    &mut app,
                    &ctx,
                    vec![
                        egui::Event::ModifiersChanged(egui::Modifiers::SHIFT),
                        egui::Event::PointerMoved(pos_last),
                        egui::Event::PointerButton {
                            pos: pos_last,
                            button: egui::PointerButton::Primary,
                            pressed,
                            modifiers: egui::Modifiers::SHIFT,
                        },
                    ],
                );
            }
            assert_eq!(
                app.instrument_ui.selected_components,
                [(owner, first), (owner, last)].into_iter().collect()
            );
            frame(
                &mut app,
                &ctx,
                vec![egui::Event::ModifiersChanged(egui::Modifiers::NONE)],
            );
            if via_menu {
                let item = open_menu(&mut app, &ctx, pos, "Remove");
                click_at(&mut app, &ctx, item);
            } else {
                frame(
                    &mut app,
                    &ctx,
                    vec![egui::Event::Key {
                        key: egui::Key::Delete,
                        physical_key: Some(egui::Key::Delete),
                        pressed: true,
                        repeat: false,
                        modifiers: egui::Modifiers::NONE,
                    }],
                );
            }
            frame(&mut app, &ctx, vec![]);
            let bus = app.session.project.tracks[0]
                .instrument
                .as_ref()
                .unwrap()
                .bus(owner)
                .unwrap();
            assert_eq!(bus.visible_components(), [slots[1].0]);
            app.perform_history_action(HistoryAction::Undo, &ctx);
            assert_eq!(app.session.project, before);
        }
    }
}
