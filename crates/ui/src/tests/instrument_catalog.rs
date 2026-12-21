use super::*;

pub(super) fn click(app: &mut DawUi, ctx: &egui::Context, point: Pos2, shift: bool) {
    let modifiers = egui::Modifiers {
        shift,
        ..Default::default()
    };
    frame(
        app,
        ctx,
        vec![
            egui::Event::ModifiersChanged(modifiers),
            egui::Event::PointerMoved(point),
            egui::Event::PointerButton {
                pos: point,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers,
            },
        ],
    );
    frame(
        app,
        ctx,
        vec![egui::Event::PointerButton {
            pos: point,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers,
        }],
    );
    frame(
        app,
        ctx,
        vec![egui::Event::ModifiersChanged(Default::default())],
    );
}

pub(super) fn key(app: &mut DawUi, ctx: &egui::Context, key: egui::Key, shift: bool, repeat: bool) {
    let modifiers = egui::Modifiers {
        shift,
        ..Default::default()
    };
    frame(
        app,
        ctx,
        vec![
            egui::Event::ModifiersChanged(modifiers),
            egui::Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat,
                modifiers,
            },
        ],
    );
    frame(
        app,
        ctx,
        vec![
            egui::Event::Key {
                key,
                physical_key: None,
                pressed: false,
                repeat: false,
                modifiers,
            },
            egui::Event::ModifiersChanged(Default::default()),
        ],
    );
}

fn fixture(theme: settings::ColorTheme) -> (DawUi, egui::Context, Id, [Id; 2]) {
    let mut app = DawUi {
        instrument_subview: crate::instrument_workspace::InstrumentSubview::Sources,
        ..Default::default()
    };
    app.instrument_catalog.expand_folders();
    let track = app.session.project.add_midi_track().unwrap();
    let instrument = app.session.project.tracks[0].instrument.as_mut().unwrap();
    instrument.layers[0].oscillators.clear();
    instrument.layers[0].amplitude = Default::default();
    instrument.layers[0].collapsed = true;
    instrument.layers.push(daw_core::InstrumentLayerSettings {
        collapsed: true,
        ..Default::default()
    });
    let layers = [instrument.layers[0].id, instrument.layers[1].id];
    app.select_track(track, false);
    let ctx = context();
    app.set_settings(
        &ctx,
        settings::AppSettings {
            theme,
            ..Default::default()
        },
    );
    app.set_view_mode(ViewMode::Instrument, &ctx);
    frame(&mut app, &ctx, vec![]);
    app.dirty = false;
    (app, ctx, track, layers)
}

#[test]
fn both_catalogs_start_collapsed_and_retain_independent_expansion_choices() {
    use crate::instrument_workspace::InstrumentSubview;
    for theme in [settings::ColorTheme::Dark, settings::ColorTheme::Light] {
        for view in [ViewMode::Timeline, ViewMode::Instrument] {
            let mut app = DawUi::default();
            let track = app.session.project.add_midi_track().unwrap();
            app.select_track(track, false);
            let ctx = context();
            app.set_settings(
                &ctx,
                settings::AppSettings {
                    theme,
                    ..Default::default()
                },
            );
            app.set_view_mode(view, &ctx);
            if view == ViewMode::Instrument {
                app.set_effects_catalog_visible(true);
            }
            frame(&mut app, &ctx, vec![]);
            app.dirty = false;
            let original = serde_json::to_value(&app.session.project).unwrap();
            assert!(app.effects_bounds.folders.iter().all(Rect::is_positive));
            assert_eq!(
                [
                    app.effects_bounds.entry,
                    app.effects_bounds.auto_filter_entry,
                    app.effects_bounds.compressor_entry,
                    app.effects_bounds.ott_entry,
                    app.effects_bounds.limiter_entry,
                    app.effects_bounds.drive_entry,
                ],
                [Rect::NOTHING; 6]
            );
            let folder = app.effects_bounds.folders[0].center();
            click(&mut app, &ctx, folder, false);
            assert!(app.effects_bounds.entry.is_positive());
            assert_eq!(app.effects_bounds.auto_filter_entry, Rect::NOTHING);
            assert_eq!(app.effects_bounds.chorus_entry, Rect::NOTHING);
            let filters = app.effects_bounds.folders[1].center();
            click(&mut app, &ctx, filters, false);
            assert!(app.effects_bounds.filter_entry.is_positive());
            assert!(app.effects_bounds.auto_filter_entry.is_positive());
            assert!(app.effects_bounds.chorus_entry.is_positive());
            assert_eq!(app.effects_bounds.compressor_entry, Rect::NOTHING);
            assert_eq!(app.effects_bounds.drive_entry, Rect::NOTHING);
            for _ in 0..2 {
                let toggle = app.effects_bounds.library_toggle.center();
                click(&mut app, &ctx, toggle, false);
            }
            assert!(app.effects_bounds.entry.is_positive());
            app.set_view_mode(ViewMode::Instrument, &ctx);
            frame(&mut app, &ctx, vec![]);
            open(&mut app, &ctx);
            assert!(
                app.instrument_catalog_bounds
                    .folders
                    .iter()
                    .all(Rect::is_positive)
            );
            assert_eq!(
                app.instrument_catalog_bounds.entries,
                [Rect::NOTHING; crate::instrument_catalog::ENTRIES.len()]
            );
            let sources = app.instrument_catalog_bounds.folders[0].center();
            click(&mut app, &ctx, sources, false);
            assert!(app.instrument_catalog_bounds.entries[0].is_positive());
            assert!(app.instrument_catalog_bounds.entries[5].is_positive());
            for index in [1, 2, 3, 4, 8] {
                assert_eq!(app.instrument_catalog_bounds.entries[index], Rect::NOTHING);
            }
            let toggle = app.effects_bounds.library_toggle.center();
            click(&mut app, &ctx, toggle, false);
            assert!(app.effects_bounds.entry.is_positive());
            assert_eq!(app.effects_bounds.compressor_entry, Rect::NOTHING);
            assert_eq!(app.effects_bounds.drive_entry, Rect::NOTHING);
            let toggle = app.instrument_catalog_bounds.toggle.center();
            click(&mut app, &ctx, toggle, false);
            assert!(app.instrument_catalog_bounds.entries[0].is_positive());
            assert_eq!(app.instrument_catalog_bounds.entries[1], Rect::NOTHING);
            for index in [1, 2] {
                let folder = app.instrument_catalog_bounds.folders[index].center();
                click(&mut app, &ctx, folder, false);
            }
            let entries = app.instrument_catalog_bounds.entries;
            assert!(entries.iter().all(Rect::is_positive));
            for (subview, enabled) in [
                (InstrumentSubview::Layer, &[0, 3, 5, 6, 7][..]),
                (InstrumentSubview::Lfos, &[2][..]),
                (InstrumentSubview::Envelopes, &[1][..]),
                (InstrumentSubview::All, &[4][..]),
            ] {
                app.set_instrument_subview(subview, &ctx);
                frame(&mut app, &ctx, vec![]);
                assert_eq!(
                    app.instrument_catalog_bounds.entries, entries,
                    "{subview:?}"
                );
                assert_eq!(
                    app.instrument_catalog_bounds.entries_enabled,
                    std::array::from_fn(|index| enabled.contains(&index)),
                    "{subview:?}"
                );
            }
            app.set_instrument_subview(InstrumentSubview::Lfos, &ctx);
            frame(&mut app, &ctx, vec![]);
            let disabled = entries[1].center();
            frame(
                &mut app,
                &ctx,
                vec![egui::Event::PointerMoved(disabled), button(disabled, true)],
            );
            assert!(app.component_drag.is_none());
            frame(&mut app, &ctx, vec![button(disabled, false)]);
            click(&mut app, &ctx, disabled, false);
            assert!(app.instrument_catalog.selection.is_empty());
            let folder = app.instrument_catalog_bounds.folders[1].center();
            click(&mut app, &ctx, folder, false);
            key(&mut app, &ctx, egui::Key::ArrowRight, false, false);
            key(&mut app, &ctx, egui::Key::ArrowDown, false, false);
            assert_eq!(app.instrument_catalog.selection, HashSet::from(["daw.lfo"]));
            assert!(app.component_drag.is_none() && app.effects_drag.is_none());
            assert_eq!(
                serde_json::to_value(&app.session.project).unwrap(),
                original
            );
            assert!(!app.dirty);
        }
    }
}

fn open(app: &mut DawUi, ctx: &egui::Context) {
    if !app.instrument_catalog_visible {
        let point = app.instrument_catalog_bounds.toggle.center();
        click(app, ctx, point, false);
    }
    assert!(app.instrument_catalog_visible);
}

// Install through the catalog when a unit-control test needs an absent component.
pub(super) fn add_component(app: &mut DawUi, ctx: &egui::Context, layer: Id, index: usize) {
    use crate::instrument_workspace::InstrumentSubview;
    let tab = if [1, 2, 4].contains(&index) {
        InstrumentSubview::Modulation
    } else {
        InstrumentSubview::Sources
    };
    if app.instrument_subview != tab {
        app.set_instrument_subview(tab, ctx);
        frame(app, ctx, vec![]);
    }
    if app.instrument_ui.selected_layer != Some(layer) {
        let point = if let Some(bounds) = app.instrument_ui.modulation_lane_bounds.get(&layer) {
            bounds.left_padding().center()
        } else if app.session.project.tracks[0]
            .instrument
            .as_ref()
            .is_some_and(|i| i.main.id == layer)
        {
            app.instrument_ui.macro_bounds.left_padding().center()
        } else if let Some(bounds) = app.midi_editor.layer_bounds.get(&layer) {
            if bounds.name.is_positive() {
                bounds.name.center()
            } else {
                bounds.label.right_top() + Vec2::new(14.0, 16.0)
            }
        } else {
            app.instrument_ui.select_layer(layer);
            return add_component(app, ctx, layer, index);
        };
        click(app, ctx, point, false);
    }
    let was_open = app.instrument_catalog_visible;
    let effects_was_open = app.instrument_effects_catalog_visible;
    if !was_open {
        open(app, ctx);
    }
    if !app.instrument_catalog_bounds.entries[index].is_positive() {
        app.instrument_catalog.expand_folders();
        frame(app, ctx, vec![]);
    }
    // Separate this click from earlier button and context-menu clicks.
    for _ in 0..40 {
        frame(app, ctx, vec![]);
    }
    let point = app.instrument_catalog_bounds.entries[index].center();
    click(app, ctx, point, false);
    key(app, ctx, egui::Key::Enter, false, false);
    if !was_open {
        let point = if effects_was_open {
            app.effects_bounds.library_toggle.center()
        } else {
            app.instrument_catalog_bounds.toggle.center()
        };
        click(app, ctx, point, false);
    }
    frame(app, ctx, vec![]);
}

#[test]
fn instrument_catalog_is_exclusive_and_reuses_the_control_panel_in_both_themes() {
    for theme in [settings::ColorTheme::Dark, settings::ColorTheme::Light] {
        let (mut app, ctx, _, _) = fixture(theme);
        let original = serde_json::to_value(&app.session.project).unwrap();
        let catalog = app.instrument_catalog_bounds.library;
        let toggle = app.instrument_catalog_bounds.toggle;
        assert_eq!(toggle.size(), Vec2::splat(24.0));
        assert_eq!(toggle.left(), app.effects_bounds.library_toggle.left());
        assert_eq!(
            toggle.top() - app.effects_bounds.library_toggle.bottom(),
            7.0
        );
        assert!(app.instrument_catalog_visible);
        assert!(!app.instrument_effects_catalog_visible);
        assert_eq!(app.effects_bounds.library, Rect::NOTHING);
        assert!(catalog.is_positive());
        assert_eq!(
            app.midi_editor.instrument_header_bounds.left() - catalog.right(),
            f32::from(app.settings.page_frame_width)
        );
        let point = app.effects_bounds.library_toggle.center();
        click(&mut app, &ctx, point, false);
        assert!(app.instrument_effects_catalog_visible);
        assert_eq!(app.effects_bounds.library, catalog);
        assert!(!app.instrument_catalog_visible);
        assert_eq!(app.instrument_catalog_bounds.library, Rect::NOTHING);
        open(&mut app, &ctx);
        let point = app.instrument_catalog_bounds.toggle.center();
        click(&mut app, &ctx, point, false);
        assert!(!app.instrument_catalog_visible && !app.instrument_effects_catalog_visible);
        assert_eq!(
            app.midi_editor.instrument_header_bounds.left(),
            app.effects_bounds.toolbar.right()
        );
        app.set_view_mode(ViewMode::Timeline, &ctx);
        frame(&mut app, &ctx, vec![]);
        assert!(app.instrument_catalog_bounds.toggle.is_positive());
        assert_eq!(app.instrument_catalog_bounds.library, Rect::NOTHING);
        assert_eq!(
            serde_json::to_value(&app.session.project).unwrap(),
            original
        );
        assert!(!app.dirty);
    }
}

#[test]
fn catalog_keyboard_adds_selected_components_only_to_the_selected_layer() {
    for theme in [settings::ColorTheme::Dark, settings::ColorTheme::Light] {
        let (mut app, ctx, track, layers) = fixture(theme);
        assert_eq!(app.instrument_ui.selected_layer, Some(layers[0]));
        let point = app.midi_editor.layer_bounds[&layers[1]].name.center();
        click(&mut app, &ctx, point, false);
        assert_eq!(app.instrument_ui.selected_layer, Some(layers[1]));
        assert!(!app.dirty);
        open(&mut app, &ctx);
        app.set_instrument_subview(
            crate::instrument_workspace::InstrumentSubview::Modulation,
            &ctx,
        );
        frame(&mut app, &ctx, vec![]);
        let point = app.instrument_catalog_bounds.entries[1].center();
        click(&mut app, &ctx, point, false);
        key(&mut app, &ctx, egui::Key::ArrowDown, true, false);
        assert_eq!(app.instrument_catalog.selection.len(), 2);
        assert!(!app.dirty);
        key(&mut app, &ctx, egui::Key::Enter, false, false);
        let instrument = app.session.project.tracks[0].instrument.as_ref().unwrap();
        assert_eq!(instrument.lfo_lane.lfos.len(), 1);
        assert_eq!(instrument.envelope_lane.envelopes.len(), 1);
        assert!(
            instrument
                .layers
                .iter()
                .all(|l| l.lfos.is_empty() && l.envelopes.iter().all(|e| !e.present))
        );
        assert_eq!(app.selected_track, Some(track));
        assert!(app.dirty);
        let saved = serde_json::to_value(&app.session.project).unwrap();
        let loaded: daw_core::Project = serde_json::from_value(saved).unwrap();
        loaded.validate().unwrap();
        let expected = app.session.project.clone();
        assert_eq!(loaded, expected);
        frame(
            &mut app,
            &ctx,
            vec![egui::Event::Key {
                key: egui::Key::Enter,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Default::default(),
            }],
        );
        let held = serde_json::to_value(&app.session.project).unwrap();
        app.dirty = false;
        frame(
            &mut app,
            &ctx,
            vec![egui::Event::Key {
                key: egui::Key::Enter,
                physical_key: None,
                pressed: true,
                repeat: true,
                modifiers: Default::default(),
            }],
        );
        assert_eq!(serde_json::to_value(&app.session.project).unwrap(), held);
        assert!(!app.dirty);
        frame(
            &mut app,
            &ctx,
            vec![egui::Event::Key {
                key: egui::Key::Enter,
                physical_key: None,
                pressed: false,
                repeat: false,
                modifiers: Default::default(),
            }],
        );
        // Amplitude is a single retained audio stage; another Envelope is a new modulator.
        app.session.project.tracks[0]
            .instrument
            .as_mut()
            .unwrap()
            .layers[1]
            .amplitude
            .level = 0.5;
        add_component(&mut app, &ctx, layers[1], 3);
        app.dirty = false;
        let original = serde_json::to_value(&app.session.project).unwrap();
        add_component(&mut app, &ctx, layers[1], 3);
        assert_eq!(
            serde_json::to_value(&app.session.project).unwrap(),
            original
        );
        assert!(!app.dirty);
    }
}

#[test]
fn component_double_click_adds_once_and_catalog_focus_and_selection_follow_shared_rules() {
    let (mut app, ctx, _, layers) = fixture(settings::ColorTheme::Dark);
    open(&mut app, &ctx);
    let oscillator = app.instrument_catalog_bounds.entries[0].center();
    // Separate the double-click from the preceding toolbar click.
    for _ in 0..40 {
        frame(&mut app, &ctx, vec![]);
    }
    click(&mut app, &ctx, oscillator, false);
    assert!(!app.dirty);
    click(&mut app, &ctx, oscillator, false);
    assert_eq!(
        app.session.project.tracks[0]
            .instrument
            .as_ref()
            .unwrap()
            .layers[0]
            .oscillators
            .len(),
        1
    );
    app.dirty = false;
    let envelope = app.instrument_catalog_bounds.entries[3].center();
    click(&mut app, &ctx, envelope, true);
    assert_eq!(app.instrument_catalog.selection.len(), 2);
    key(&mut app, &ctx, egui::Key::ArrowUp, false, false);
    assert!(app.instrument_catalog.selection.is_empty()); // Processors folder.
    key(&mut app, &ctx, egui::Key::ArrowUp, false, false);
    assert!(app.instrument_catalog.selection.is_empty()); // Modulators folder.
    key(&mut app, &ctx, egui::Key::ArrowUp, false, false);
    assert_eq!(
        app.instrument_catalog.selection,
        HashSet::from(["daw.noise"])
    );
    key(&mut app, &ctx, egui::Key::ArrowUp, false, false);
    assert_eq!(
        app.instrument_catalog.selection,
        HashSet::from(["daw.granulizer"])
    );
    key(&mut app, &ctx, egui::Key::ArrowUp, false, false);
    assert_eq!(
        app.instrument_catalog.selection,
        HashSet::from(["daw.sampler"])
    );
    key(&mut app, &ctx, egui::Key::ArrowUp, false, false);
    assert_eq!(
        app.instrument_catalog.selection,
        HashSet::from(["daw.oscillator"])
    );
    key(&mut app, &ctx, egui::Key::Escape, false, false);
    assert!(app.instrument_catalog.selection.is_empty());
    click(&mut app, &ctx, envelope, false);
    let blank = app.instrument_catalog_bounds.header.center();
    click(&mut app, &ctx, blank, false);
    assert!(app.instrument_catalog.selection.is_empty());
    click(&mut app, &ctx, oscillator, false);
    let point = app.midi_editor.layer_bounds[&layers[1]].name.center();
    click(&mut app, &ctx, point, false);
    assert!(app.instrument_catalog.selection.is_empty());
    assert_eq!(app.instrument_ui.selected_layer, Some(layers[1]));
    assert!(!app.dirty);
}

#[test]
fn component_addition_is_blocked_without_a_midi_target_and_during_modal_work() {
    for guard in ["none", "audio", "no-instrument", "modal"] {
        let (mut app, ctx, _, _) = fixture(settings::ColorTheme::Dark);
        open(&mut app, &ctx);
        let point = app.instrument_catalog_bounds.entries[0].center();
        click(&mut app, &ctx, point, false);
        match guard {
            "none" => app.selected_track = None,
            "audio" => {
                let audio = app.session.project.add_track().unwrap();
                app.select_track(audio, false);
            }
            "no-instrument" => app.session.project.tracks[0].instrument = None,
            "modal" => app.settings_open = true,
            _ => unreachable!(),
        }
        let original = serde_json::to_value(&app.session.project).unwrap();
        frame(&mut app, &ctx, vec![]);
        key(&mut app, &ctx, egui::Key::Enter, false, false);
        let point = app.instrument_catalog_bounds.entries[0].center();
        click(&mut app, &ctx, point, false);
        click(&mut app, &ctx, point, false);
        assert_eq!(
            serde_json::to_value(&app.session.project).unwrap(),
            original,
            "{guard}"
        );
        assert!(!app.dirty, "{guard}");
    }
}

#[test]
fn selected_layer_identity_survives_reordering_and_views_and_recovers_after_removal() {
    let (mut app, ctx, track, layers) = fixture(settings::ColorTheme::Dark);
    let point = app.midi_editor.layer_bounds[&layers[1]].name.center();
    click(&mut app, &ctx, point, false);
    let mut settings = app.session.project.tracks[0].instrument.clone().unwrap();
    settings.layers[1].name = "Target".into();
    settings.layers.reverse();
    app.session
        .project
        .edit(Edit::SetInstrument {
            track_id: track,
            instrument: Some(settings),
        })
        .unwrap();
    app.set_view_mode(ViewMode::Timeline, &ctx);
    frame(&mut app, &ctx, vec![]);
    app.set_view_mode(ViewMode::Instrument, &ctx);
    frame(&mut app, &ctx, vec![]);
    assert_eq!(app.instrument_ui.selected_layer, Some(layers[1]));
    open(&mut app, &ctx);
    let point = app.instrument_catalog_bounds.entries[0].center();
    click(&mut app, &ctx, point, false);
    key(&mut app, &ctx, egui::Key::Enter, false, false);
    let settings = app.session.project.tracks[0].instrument.as_ref().unwrap();
    assert_eq!(settings.layers[0].id, layers[1]);
    assert_eq!(settings.layers[0].oscillators.len(), 1);
    assert!(settings.layers[1].oscillators.is_empty());
    let mut settings = settings.clone();
    settings.layers.remove(0);
    app.session
        .project
        .edit(Edit::SetInstrument {
            track_id: track,
            instrument: Some(settings),
        })
        .unwrap();
    frame(&mut app, &ctx, vec![]);
    assert_eq!(app.instrument_ui.selected_layer, Some(layers[0]));
    app.pending = Some(Action::CloseProject);
    app.dirty = false;
    app.perform_pending();
    assert_eq!(app.instrument_ui.selected_layer, None);
    assert!(app.instrument_catalog.selection.is_empty());
}

#[test]
fn layer_target_resets_when_tracks_change_and_remains_visible_when_catalog_has_focus() {
    let (mut app, ctx, track, layers) = fixture(settings::ColorTheme::Light);
    let point = app.midi_editor.layer_bounds[&layers[1]].name.center();
    click(&mut app, &ctx, point, false);
    open(&mut app, &ctx);
    let point = app.instrument_catalog_bounds.entries[0].center();
    click(&mut app, &ctx, point, false);
    let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
    let label = app.midi_editor.layer_bounds[&layers[1]].label;
    assert!(shapes.iter().any(|shape| matches!(&shape.shape,
        egui::Shape::Rect(rect) if rect.rect == label && rect.fill == theme::selected_track_header_background(&ctx))));
    let other = app.session.project.add_midi_track().unwrap();
    app.set_view_mode(ViewMode::Timeline, &ctx);
    app.select_track(other, false);
    frame(&mut app, &ctx, vec![]);
    app.select_track(track, false);
    frame(&mut app, &ctx, vec![]);
    app.set_view_mode(ViewMode::Instrument, &ctx);
    frame(&mut app, &ctx, vec![]);
    assert_eq!(app.instrument_ui.selected_layer, Some(layers[0]));
    assert!(app.instrument_catalog.selection.is_empty());
}

fn start_component_drag(app: &mut DawUi, ctx: &egui::Context, index: usize) {
    let source = app.instrument_catalog_bounds.entries[index].center();
    frame(
        app,
        ctx,
        vec![egui::Event::PointerMoved(source), button(source, true)],
    );
    assert!(app.component_drag.is_some());
}

#[test]
fn component_catalog_drags_preview_and_commit_selected_types_to_the_hovered_layer() {
    for theme in [settings::ColorTheme::Dark, settings::ColorTheme::Light] {
        for expanded in [false, true] {
            for fast in [false, true] {
                for label in [false, true] {
                    let (mut app, ctx, _, layers) = fixture(theme);
                    app.effects_lane_open = false;
                    for layer in &mut app.session.project.tracks[0]
                        .instrument
                        .as_mut()
                        .unwrap()
                        .layers
                    {
                        layer.collapsed = !expanded;
                    }
                    frame(&mut app, &ctx, vec![]);
                    open(&mut app, &ctx);
                    let source = app.instrument_catalog_bounds.entries[7].center();
                    click(&mut app, &ctx, source, false);
                    let filter = app.instrument_catalog_bounds.entries[3].center();
                    click(&mut app, &ctx, filter, true);
                    let original = serde_json::to_value(&app.session.project).unwrap();
                    let target = &app.midi_editor.layer_bounds[&layers[1]];
                    let end = if label {
                        target.label.center()
                    } else {
                        Pos2::new(target.toolbar.left() - 20.0, target.row.center().y)
                    };
                    assert!(app.instrument_catalog_bounds.layer_viewport.contains(end));
                    start_component_drag(&mut app, &ctx, 7);
                    assert!(!app.file_action_enabled(FileAction::Save));
                    assert!(!app.view_switch_enabled());
                    assert_eq!(
                        serde_json::to_value(&app.session.project).unwrap(),
                        original
                    );
                    if !fast {
                        let shapes = frame_shapes(
                            &mut app,
                            &ctx,
                            vec![egui::Event::PointerMoved(end)],
                            Vec2::new(1280.0, 800.0),
                        );
                        assert!(app.component_drag.as_ref().unwrap().active);
                        assert_eq!(app.instrument_catalog_bounds.drop_target, Some(layers[1]));
                        let preview = app.instrument_catalog_bounds.drop_bounds;
                        assert!(shapes.iter().any(|shape| matches!(&shape.shape,
                            egui::Shape::Rect(rect) if rect.rect == preview && rect.stroke == theme::selection_outline(&ctx))));
                        assert_eq!(app.instrument_catalog.selection.len(), 2);
                        assert_eq!(app.instrument_ui.selected_layer, Some(layers[0]));
                        assert_eq!(
                            serde_json::to_value(&app.session.project).unwrap(),
                            original
                        );
                        assert!(!app.dirty);
                    }
                    // A move and release together must retain the armed source and group.
                    frame(
                        &mut app,
                        &ctx,
                        vec![egui::Event::PointerMoved(end), button(end, false)],
                    );
                    assert!(app.component_drag.is_none());
                    let instrument = app.session.project.tracks[0].instrument.as_ref().unwrap();
                    assert!(
                        instrument.layers[0].oscillators.is_empty()
                            && !instrument.layers[0].envelopes[0].present
                            && !instrument.layers[0].envelopes[1].present
                    );
                    assert!(instrument.layers[1].noise.is_some());
                    assert!(
                        !instrument.layers[1].envelopes[0].present,
                        "provider entries require their dedicated lanes"
                    );
                    assert!(instrument.layers[1].amplitude.present);
                    assert_eq!(app.instrument_ui.selected_layer, Some(layers[1]));
                    assert_eq!(app.instrument_catalog.selection.len(), 2);
                    assert!(app.session.project.tracks[0].effects.is_empty());
                    assert!(app.dirty);
                }
            }
        }
    }
}

#[test]
fn component_drags_cancel_without_project_edits_on_invalid_context_or_drop() {
    for guard in [
        "escape", "focus", "disabled", "modal", "outside", "header", "empty", "hidden", "view",
        "track", "project", "changed", "removed",
    ] {
        let (mut app, ctx, _, layers) = fixture(settings::ColorTheme::Dark);
        let other = app.session.project.add_midi_track().unwrap();
        open(&mut app, &ctx);
        start_component_drag(&mut app, &ctx, 0);
        let mut end = app.midi_editor.layer_bounds[&layers[1]].label.center();
        frame(&mut app, &ctx, vec![egui::Event::PointerMoved(end)]);
        assert!(app.component_drag.as_ref().unwrap().active);
        match guard {
            "modal" => app.unsaved_prompt = true,
            "outside" => end = app.effects_bounds.strip.center(),
            "header" => end = app.midi_editor.instrument_header_bounds.center(),
            "empty" => {
                end = app.instrument_catalog_bounds.layer_viewport.center_bottom()
                    - Vec2::new(0.0, 5.0)
            }
            "hidden" => app.instrument_catalog_visible = false,
            "view" => app.view_mode = ViewMode::Timeline,
            "track" => app.selected_track = Some(other),
            "project" => app.session = Session::default(),
            "changed" => {
                app.session.project.tracks[0]
                    .instrument
                    .as_mut()
                    .unwrap()
                    .layers[0]
                    .envelopes[0]
                    .settings
                    .release
                    .time_ms = 731.0
            }
            "removed" => {
                app.session.project.tracks[0]
                    .instrument
                    .as_mut()
                    .unwrap()
                    .layers
                    .remove(1);
            }
            _ => {}
        }
        let original = serde_json::to_value(&app.session.project).unwrap();
        let mut events = vec![egui::Event::PointerMoved(end), button(end, false)];
        if guard == "escape" {
            events.push(egui::Event::Key {
                key: egui::Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Default::default(),
            });
        }
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 800.0))),
                focused: guard != "focus",
                events,
                ..Default::default()
            },
            |ui| {
                if guard == "disabled" {
                    ui.disable();
                }
                app.show(ui);
            },
        );
        output.textures_delta.clear();
        assert!(app.component_drag.is_none(), "{guard}");
        assert_eq!(
            serde_json::to_value(&app.session.project).unwrap(),
            original,
            "{guard}"
        );
        assert!(!app.dirty, "{guard}");
    }
}

#[test]
fn component_catalog_drag_scrolls_to_an_offscreen_layer_and_keeps_preview_clean() {
    let (mut app, ctx, _, _) = fixture(settings::ColorTheme::Light);
    let layers = &mut app.session.project.tracks[0]
        .instrument
        .as_mut()
        .unwrap()
        .layers;
    for _ in 0..10 {
        layers.push(daw_core::InstrumentLayerSettings {
            collapsed: true,
            ..Default::default()
        });
    }
    let last = layers.last().unwrap().id;
    frame(&mut app, &ctx, vec![]);
    open(&mut app, &ctx);
    let viewport = app.instrument_catalog_bounds.layer_viewport;
    assert!(app.midi_editor.layer_bounds[&last].row.top() >= viewport.bottom());
    start_component_drag(&mut app, &ctx, 0);
    let edge = Pos2::new(
        viewport.right() - lane_toolbar::WIDTH - 20.0,
        viewport.bottom() - 3.0,
    );
    frame(&mut app, &ctx, vec![egui::Event::PointerMoved(edge)]);
    let original = serde_json::to_value(&app.session.project).unwrap();
    for _ in 0..180 {
        frame(&mut app, &ctx, vec![]);
    }
    assert!(app.instrument_catalog_bounds.layer_scroll > 0.0);
    let visible = app.midi_editor.layer_bounds[&last]
        .row
        .intersect(app.instrument_catalog_bounds.layer_viewport);
    assert!(
        visible.is_positive(),
        "last layer did not scroll into view: {visible:?}"
    );
    assert_eq!(
        serde_json::to_value(&app.session.project).unwrap(),
        original
    );
    assert!(!app.dirty);
    let end = visible.center();
    frame(&mut app, &ctx, vec![egui::Event::PointerMoved(end)]);
    assert_eq!(app.instrument_catalog_bounds.drop_target, Some(last));
    frame(&mut app, &ctx, vec![button(end, false)]);
    let layers = &app.session.project.tracks[0]
        .instrument
        .as_ref()
        .unwrap()
        .layers;
    assert!(
        layers
            .iter()
            .filter(|layer| layer.id != last)
            .all(|layer| layer.oscillators.is_empty())
    );
    assert_eq!(layers.last().unwrap().oscillators.len(), 1);
    assert_eq!(app.instrument_ui.selected_layer, Some(last));
    assert!(app.dirty);
}

#[test]
fn amplitude_double_click_adds_once_to_the_selected_layer() {
    let (mut app, ctx, _, layers) = fixture(settings::ColorTheme::Dark);
    open(&mut app, &ctx);
    for _ in 0..40 {
        frame(&mut app, &ctx, vec![]);
    }
    let point = app.instrument_catalog_bounds.entries[3].center();
    click(&mut app, &ctx, point, false);
    assert!(!app.dirty);
    click(&mut app, &ctx, point, false);
    let instrument = app.session.project.tracks[0].instrument.as_ref().unwrap();
    assert!(instrument.layers[0].amplitude.present);
    assert!(
        !instrument.layers[0].envelopes[0].present && instrument.layers[0].oscillators.is_empty()
    );
    assert!(!instrument.layers[1].amplitude.present);
    assert_eq!(app.instrument_ui.selected_layer, Some(layers[0]));
    app.dirty = false;
    key(&mut app, &ctx, egui::Key::Enter, false, false);
    assert!(!app.dirty);
}

#[test]
fn adding_amplitude_envelope_replaces_plain_amplitude_and_undo_restores_it() {
    let (mut app, ctx, track, layers) = fixture(settings::ColorTheme::Dark);
    let mut instrument = app.session.project.instrument_snapshot(track).unwrap();
    instrument.layers[0].install_amplitude_envelope();
    instrument.layers[0].amplitude.level = 0.35;
    let previous = instrument.layers[0].amplitude.clone();
    let order = instrument.layers[0].visible_units();
    let envelopes = instrument.layers[0].envelopes.clone();
    app.edit(Edit::SetInstrument {
        track_id: track,
        instrument: Some(instrument),
    });

    add_component(&mut app, &ctx, layers[0], 8);
    let instrument = app.session.project.instrument_settings(track).unwrap();
    assert_eq!(
        instrument.layers[0].amplitude.contour,
        Some(daw_core::EnvelopeSettings::default())
    );
    assert_eq!(instrument.layers[0].visible_units(), order);
    assert_eq!(instrument.layers[0].envelopes, envelopes);
    assert!(instrument.layers[0].amplitude.modulations.is_empty());
    assert!(!instrument.layers[1].amplitude.present);

    app.perform_history_action(crate::history::HistoryAction::Undo, &ctx);
    let instrument = app.session.project.instrument_settings(track).unwrap();
    assert_eq!(instrument.layers[0].amplitude, previous);
}

#[test]
fn adding_plain_amplitude_replaces_amplitude_envelope_and_undo_restores_it() {
    let (mut app, ctx, track, layers) = fixture(settings::ColorTheme::Dark);
    let mut instrument = app.session.project.instrument_snapshot(track).unwrap();
    instrument.layers[0].amplitude.install(true);
    let previous = &mut instrument.layers[0].amplitude;
    previous.contour.as_mut().unwrap().release.time_ms = 450.0;
    previous.modulations.push(daw_core::Modulation::new(
        daw_core::ModulationParameter::EnvelopeRelease,
    ));
    let previous = previous.clone();
    let order = instrument.layers[0].visible_units();
    app.edit(Edit::SetInstrument {
        track_id: track,
        instrument: Some(instrument),
    });

    add_component(&mut app, &ctx, layers[0], 3);
    let instrument = app.session.project.instrument_settings(track).unwrap();
    assert_eq!(
        instrument.layers[0].amplitude,
        daw_core::AmplitudeSettings {
            present: true,
            ..Default::default()
        }
    );
    assert_eq!(instrument.layers[0].visible_units(), order);
    assert!(!instrument.layers[1].amplitude.present);

    app.perform_history_action(crate::history::HistoryAction::Undo, &ctx);
    let instrument = app.session.project.instrument_settings(track).unwrap();
    assert_eq!(instrument.layers[0].amplitude, previous);
}

#[test]
fn amplitude_envelope_context_menu_split_preserves_routes_in_one_undo_step() {
    let (mut app, ctx, track, [layer, _]) = fixture(settings::ColorTheme::Dark);
    let instrument = app.session.project.instrument_settings_mut(track).unwrap();
    let provider = daw_core::EnvelopeInstance::default();
    let mut incoming = daw_core::Modulation::new(daw_core::ModulationParameter::EnvelopeRelease);
    incoming.source = Some(daw_core::ModulationSourceId {
        layer: instrument.envelope_lane.id,
        unit: provider.id,
    });
    incoming.amount = 0.5;
    instrument.envelope_lane.envelopes.push(provider);
    instrument.layers[0].collapsed = false;
    let amplitude = &mut instrument.layers[0].amplitude;
    amplitude.install(true);
    amplitude.enabled = false;
    amplitude.contour.as_mut().unwrap().release.time_ms = 412.0;
    amplitude.modulations.push(incoming);
    let before = instrument.clone();
    app.history = None;
    app.set_instrument_subview(crate::instrument_workspace::InstrumentSubview::Layer, &ctx);
    let size = Vec2::new(1600.0, 800.0);
    ctx.data_mut(|data| data.insert_temp(egui::Id::new("test-frame-size"), size));
    frame(&mut app, &ctx, vec![]);
    frame(&mut app, &ctx, vec![]);
    let (_, _, bounds) = app
        .instrument_ui
        .component_bounds
        .iter()
        .find(|(owner, unit, _)| {
            *owner == layer && *unit == daw_core::InstrumentComponent::Amplitude
        })
        .expect("Amplitude Envelope header");
    assert!(bounds.is_positive(), "{bounds:?}");
    let header = bounds.center_bottom() - Vec2::new(0.0, 12.0);
    for pressed in [true, false] {
        frame(
            &mut app,
            &ctx,
            vec![
                egui::Event::PointerMoved(header),
                egui::Event::PointerButton {
                    pos: header,
                    button: egui::PointerButton::Secondary,
                    pressed,
                    modifiers: Default::default(),
                },
            ],
        );
    }
    let shapes = frame_shapes(&mut app, &ctx, vec![], size);
    let split = super::envelope_units::label(&shapes, "Split into Amplitude and Envelope");
    assert_eq!(
        app.session.project.instrument_settings(track),
        Some(&before)
    );
    click(&mut app, &ctx, split, false);
    assert!(ctx.memory(|memory| memory.focused().is_none()));

    let after = app
        .session
        .project
        .instrument_settings(track)
        .unwrap()
        .clone();
    let amplitude = &after.layers[0].amplitude;
    let envelope = after.envelope_lane.envelopes.last().unwrap();
    assert_eq!(
        after.envelope_lane.envelopes.len(),
        before.envelope_lane.envelopes.len() + 1
    );
    assert_eq!(
        envelope.settings,
        before.layers[0].amplitude.contour.unwrap()
    );
    assert_eq!(envelope.modulations, [incoming]);
    assert_eq!(envelope.mode, daw_core::EnvelopeMode::PerNote);
    assert!(envelope.enabled && envelope.present);
    assert!(!amplitude.enabled && amplitude.present && amplitude.contour.is_none());
    assert_eq!(amplitude.level, 0.0);
    assert_eq!(amplitude.modulations.len(), 1);
    assert_eq!(amplitude.modulations[0].amount, 1.0);
    assert_eq!(amplitude.modulations[0].source.unwrap().unit, envelope.id);
    assert_eq!(
        after.layers[0].visible_units(),
        before.layers[0].visible_units()
    );
    app.perform_history_action(crate::history::HistoryAction::Undo, &ctx);
    assert_eq!(
        app.session.project.instrument_settings(track),
        Some(&before)
    );
    assert!(!app.history.as_ref().unwrap().can_undo());
    app.perform_history_action(crate::history::HistoryAction::Redo, &ctx);
    assert_eq!(app.session.project.instrument_settings(track), Some(&after));
}

#[test]
fn installed_unit_header_press_keeps_catalog_folders_at_normal_opacity() {
    for theme in [settings::ColorTheme::Dark, settings::ColorTheme::Light] {
        let (mut app, ctx, track, [layer, _]) = fixture(theme);
        app.session
            .project
            .instrument_settings_mut(track)
            .unwrap()
            .layers[0]
            .oscillators
            .push(Default::default());
        open(&mut app, &ctx);
        let size = Vec2::new(1280.0, 950.0);
        let draw = |app: &mut DawUi, events| frame_shapes(app, &ctx, events, size);
        let folder_style = |shapes: &[egui::epaint::ClippedShape]| {
            shapes
                .iter()
                .find_map(|item| match &item.shape {
                    egui::Shape::Text(text) if text.galley.text() == "Sources" => Some((
                        text.override_text_color,
                        text.fallback_color,
                        text.opacity_factor,
                    )),
                    _ => None,
                })
                .unwrap()
        };
        let before = folder_style(&draw(&mut app, vec![]));
        let header = unit_title_point(app.midi_editor.layer_bounds[&layer].oscillator_header);
        let press = vec![egui::Event::PointerMoved(header), button(header, true)];
        let held = draw(&mut app, press.clone());
        assert!(app.component_drag.is_some());
        assert!(!app.component_drag_active());
        assert_eq!(folder_style(&held), before);
        assert_eq!(folder_style(&draw(&mut app, vec![])), before);
        assert_eq!(
            folder_style(&draw(&mut app, vec![button(header, false)])),
            before
        );

        draw(&mut app, press);
        draw(
            &mut app,
            vec![egui::Event::PointerMoved(header + Vec2::X * 50.0)],
        );
        assert!(app.component_drag_active());
        assert_ne!(folder_style(&draw(&mut app, vec![])), before);
    }
}

#[test]
fn category_catalog_scrolls_in_a_short_viewport_and_keeps_the_header_fixed() {
    for theme in [settings::ColorTheme::Dark, settings::ColorTheme::Light] {
        let (mut app, ctx, _, _) = fixture(theme);
        open(&mut app, &ctx);
        let source = app.instrument_catalog_bounds.entries[0].center();
        click(&mut app, &ctx, source, false);
        let size = Vec2::new(1280.0, 480.0);
        frame_shapes(&mut app, &ctx, vec![], size);
        let header = app.instrument_catalog_bounds.header;
        let library = app.instrument_catalog_bounds.library;
        assert!(app.instrument_catalog_bounds.entries[3].bottom() > library.bottom());
        let pointer = Pos2::new(library.center().x, library.bottom() - 12.0);
        for _ in 0..10 {
            frame_shapes(
                &mut app,
                &ctx,
                vec![
                    egui::Event::PointerMoved(pointer),
                    egui::Event::MouseWheel {
                        unit: egui::MouseWheelUnit::Point,
                        phase: egui::TouchPhase::Move,
                        delta: Vec2::new(0.0, -100.0),
                        modifiers: Default::default(),
                    },
                ],
                size,
            );
        }
        let amplitude = app.instrument_catalog_bounds.entries[3];
        assert!(library.contains_rect(amplitude));
        assert_eq!(app.instrument_catalog_bounds.header, header);
        assert_eq!(
            app.instrument_catalog.selection,
            HashSet::from(["daw.oscillator"])
        );
        frame_shapes(
            &mut app,
            &ctx,
            vec![egui::Event::Key {
                key: egui::Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Default::default(),
            }],
            size,
        );
        for _ in 0..30 {
            frame_shapes(&mut app, &ctx, vec![], size);
        }
        // Each catalog retains its own scroll position.
        for instrument in [false, true] {
            let toggle = if instrument {
                app.instrument_catalog_bounds.toggle.center()
            } else {
                app.effects_bounds.library_toggle.center()
            };
            for pressed in [true, false] {
                frame_shapes(
                    &mut app,
                    &ctx,
                    vec![egui::Event::PointerMoved(toggle), button(toggle, pressed)],
                    size,
                );
            }
            frame_shapes(&mut app, &ctx, vec![], size);
            if instrument {
                assert!(library.contains_rect(app.instrument_catalog_bounds.entries[3]));
            } else {
                assert!(app.effects_bounds.entry.top() >= app.effects_bounds.header.bottom());
            }
        }
        assert!(app.instrument_catalog.selection.is_empty());
        assert!(app.component_drag.is_none());
        assert!(!app.dirty);
    }
}

#[test]
fn category_folders_cannot_toggle_during_disabled_or_modal_ui() {
    for modal in [false, true] {
        let (mut app, ctx, _, _) = fixture(settings::ColorTheme::Dark);
        open(&mut app, &ctx);
        let point = app.instrument_catalog_bounds.folders[0].center();
        let original = serde_json::to_value(&app.session.project).unwrap();
        app.settings_open = modal;
        for pressed in [true, false] {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 800.0))),
                    events: vec![egui::Event::PointerMoved(point), button(point, pressed)],
                    ..Default::default()
                },
                |ui| {
                    if !modal {
                        ui.disable();
                    }
                    app.show(ui);
                },
            );
            output.textures_delta.clear();
        }
        app.settings_open = false;
        frame(&mut app, &ctx, vec![]);
        assert!(app.instrument_catalog_bounds.entries[0].is_positive());
        assert!(app.component_drag.is_none());
        assert_eq!(
            serde_json::to_value(&app.session.project).unwrap(),
            original
        );
        assert!(!app.dirty);
    }
}
