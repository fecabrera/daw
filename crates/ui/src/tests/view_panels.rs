use super::*;

fn menu_frame(app: &mut DawUi, ctx: &egui::Context, events: Vec<egui::Event>) -> egui::FullOutput {
    let mut output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(600.0, 500.0))),
            events,
            ..Default::default()
        },
        |ui| app.view_menu(ui),
    );
    output.textures_delta.clear();
    output
}

fn label(output: &egui::FullOutput, label: &str) -> Pos2 {
    output
        .shapes
        .iter()
        .find_map(|shape| match &shape.shape {
            egui::Shape::Text(text) if text.galley.text() == label => {
                Some(text.pos + text.galley.size() / 2.0)
            }
            _ => None,
        })
        .unwrap_or_else(|| panic!("Missing {label}"))
}

#[test]
fn right_toolbar_reaches_status_and_keeps_inspector_buttons_aligned_across_views() {
    let (mut app, track) = fixture();
    app.settings.page_frame = false;
    let ctx = context();
    app.select_track(track, false);
    let size = Vec2::new(1280.0, 800.0);
    let mut positions = None;
    for (view, clip_enabled, mixer_enabled) in [
        (ViewMode::Timeline, true, true),
        (ViewMode::Instrument, false, true),
        (ViewMode::Mixer, false, false),
    ] {
        app.set_view_mode(view, &ctx);
        app.set_effects_lane_visible(true);
        let shapes = frame_shapes(&mut app, &ctx, vec![], size);
        let rail = app.effects_bounds.clip_settings_toolbar;
        let strip = app.effects_bounds.strip;
        assert!(strip.is_positive());
        assert_eq!(rail.left(), strip.right());
        assert_eq!(rail.right(), size.x);
        assert_eq!(rail.bottom(), app.effects_bounds.toolbar.bottom());
        assert!(shapes.iter().any(|shape| matches!(&shape.shape,
            egui::Shape::LineSegment { points, stroke }
                if points == &[rail.left_top() + Vec2::X * 0.5, rail.left_bottom() + Vec2::X * 0.5]
                    && *stroke == Stroke::new(1.0, theme::palette(&ctx).border)
        )));
        let buttons = [
            app.effects_bounds.clip_settings_toggle,
            app.effects_bounds.track_mixer_toggle,
        ];
        assert_eq!(*positions.get_or_insert(buttons), buttons);
        for (panel, rect, available) in [
            (ViewPanel::ClipSettings, buttons[0], clip_enabled),
            (ViewPanel::TrackMixer, buttons[1], mixer_enabled),
        ] {
            assert!(rail.contains_rect(rect));
            assert_eq!(app.view_panel_enabled(panel, &ctx), available);
            assert!(!app.view_panel_selected(panel));
            super::instrument_catalog::click(&mut app, &ctx, rect.center(), false);
            assert_eq!(app.view_panel_selected(panel), available);
        }
        if view == ViewMode::Timeline {
            app.set_timeline_editor_visible(true);
            frame(&mut app, &ctx, vec![]);
            let header = app.timeline_editor.header_bounds;
            assert_eq!(header.right(), rail.left());
            assert_eq!(app.effects_bounds.clip_settings_toolbar, rail);
        }
    }
}

#[test]
fn outer_toolbars_and_status_share_the_effects_lane_background() {
    let size = Vec2::new(1280.0, 800.0);
    for theme in [settings::ColorTheme::Dark, settings::ColorTheme::Light] {
        let ctx = context();
        let mut app = DawUi::default();
        app.set_settings(
            &ctx,
            settings::AppSettings {
                theme,
                ..app.settings()
            },
        );
        app.set_effects_lane_visible(true);
        for titlebar in [
            settings::TitlebarStyle::Native,
            settings::TitlebarStyle::Custom,
        ] {
            app.settings.titlebar = titlebar;
            frame(&mut app, &ctx, vec![]);
            let shapes = frame_shapes(&mut app, &ctx, vec![], size);
            let strip = app.effects_bounds.strip;
            let left = app.effects_bounds.toolbar;
            let right = app.effects_bounds.clip_settings_toolbar;
            let background = theme::palette(&ctx).background;
            let fills: Vec<_> = shapes
                .iter()
                .filter_map(|shape| match &shape.shape {
                    egui::Shape::Rect(rect) if rect.fill == background => Some(rect.rect),
                    _ => None,
                })
                .collect();
            for bounds in [left, right, strip] {
                assert!(fills.contains(&bounds), "{theme:?} {titlebar:?} {bounds:?}");
            }
            assert!(
                fills
                    .iter()
                    .any(|rect| rect.width() == size.x && rect.bottom() == left.top())
            );
            assert!(
                fills
                    .iter()
                    .any(|rect| rect.width() == size.x && rect.bottom() == size.y)
            );
        }
    }
}

#[test]
fn page_frame_spaces_and_rounds_each_visible_workspace_panel() {
    let (mut app, track) = fixture();
    let ctx = context();
    app.select_track(track, false);
    app.timeline_catalog_visible = true;
    app.set_effects_lane_visible(true);
    let size = Vec2::new(1280.0, 800.0);
    let project = app.session.project.clone();
    app.settings.page_frame = false;
    let old_shapes = frame_shapes(&mut app, &ctx, vec![], size);
    let frames = |shapes: &[egui::epaint::ClippedShape], corners| -> Vec<Rect> {
        shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                egui::Shape::Rect(rect)
                    if rect.corner_radius == egui::CornerRadius::same(corners)
                        && rect.stroke == Stroke::new(1.0, theme::palette(&ctx).border)
                        && rect.fill == egui::Color32::TRANSPARENT =>
                {
                    Some(rect.rect)
                }
                _ => None,
            })
            .collect()
    };
    let defaults = settings::AppSettings::default();
    let corners = defaults.page_frame_corners;
    let gap = f32::from(defaults.page_frame_width);
    assert!(frames(&old_shapes, corners).is_empty());
    app.settings.page_frame = true;
    let shapes = frame_shapes(&mut app, &ctx, vec![], size);
    let [sidebar, main, lower] = frames(&shapes, corners)
        .try_into()
        .expect("three framed panels");
    let rail = app.effects_bounds.toolbar;
    let right = app.effects_bounds.clip_settings_toolbar;
    assert!(!shapes.iter().any(|shape| matches!(&shape.shape,
        egui::Shape::LineSegment { points, .. }
            if (points[0].y == points[1].y
                && (points[0].y == rail.top() + 0.5 || points[0].y == rail.bottom() + 0.5))
                || (points[0].x == points[1].x
                    && (points[0].x == rail.right() - 0.5 || points[0].x == right.left() + 0.5))
    )));
    assert_eq!(sidebar, app.effects_bounds.library);
    assert_eq!(lower, app.effects_bounds.strip);
    assert_eq!(sidebar.left(), rail.right());
    assert_eq!(sidebar.top(), rail.top());
    assert_eq!(main.top(), rail.top());
    assert_eq!(main.right(), right.left());
    assert_eq!(lower.left(), rail.right());
    assert_eq!(lower.right(), right.left());
    assert_eq!(main.left() - sidebar.right(), gap);
    assert_eq!(lower.top() - main.bottom(), gap);
    assert_eq!(app.effects_bounds.lane_toolbar.top(), lower.top());
    assert_eq!(main.right(), app.timeline_bounds.right());
    assert_eq!(main.bottom(), app.timeline_bounds.bottom());
    assert!(
        !app.timeline_bounds
            .contains(Pos2::new(main.center().x, main.bottom() + 4.0))
    );
    assert_eq!(lower.bottom(), app.effects_bounds.toolbar.bottom());
    app.set_timeline_editor_visible(true);
    app.settings.page_frame_width = 17;
    app.settings.page_frame_corners = 13;
    let shapes = frame_shapes(&mut app, &ctx, vec![], size);
    let [sidebar, main, editor] = frames(&shapes, 13)
        .try_into()
        .expect("three framed panels with editor");
    assert_eq!(editor.left(), app.timeline_editor.header_bounds.left());
    assert_eq!(editor.right(), app.timeline_editor.header_bounds.right());
    assert_eq!(main.left() - sidebar.right(), 17.0);
    assert_eq!(editor.top() - main.bottom(), 17.0);
    assert_eq!(app.timeline_editor.header_bounds.top(), editor.top());
    assert_eq!(app.timeline_editor.divider_bounds.top(), main.bottom());
    assert_eq!(app.timeline_editor.divider_bounds.bottom(), editor.top());
    app.timeline_catalog_visible = false;
    app.set_timeline_editor_visible(false);
    let shapes = frame_shapes(&mut app, &ctx, vec![], size);
    let [main] = frames(&shapes, 13)
        .try_into()
        .expect("only the main workspace is visible");
    assert_eq!(main.left(), sidebar.left());
    assert_eq!(main.bottom(), editor.bottom());
    assert_eq!(app.session.project, project);
    assert!(!app.dirty);
}

#[test]
fn instrument_tabs_partition_units_and_keep_the_mixer_independent() {
    use crate::instrument_workspace::InstrumentSubview;
    use daw_core::InstrumentComponent;
    let mut app = DawUi::default();
    let track = app.session.project.add_midi_track().unwrap();
    let instrument = app.session.project.tracks[0].instrument.as_mut().unwrap();
    instrument.layers[0]
        .effects
        .push(daw_core::EffectInstance::drive());
    instrument.layers[0].amplitude.present = true;
    instrument.layers[0].macro_module.add();
    instrument.main.macro_module.add();
    instrument.lfo_lane.lfos.push(Default::default());
    instrument.envelope_lane.envelopes.push(Default::default());
    let mut second = daw_core::InstrumentLayerSettings {
        name: "Second layer".into(),
        ..Default::default()
    };
    second.effects.push(daw_core::EffectInstance::filter());
    let [layer, output] = [instrument.layers[0].id, instrument.main.id];
    let [lfo, envelope] = [instrument.lfo_lane.id, instrument.envelope_lane.id];
    let other = second.id;
    instrument.layers.push(second);
    app.session.project.tracks[0]
        .effects
        .push(daw_core::EffectInstance::drive());
    let ctx = context();
    ctx.data_mut(|data| {
        data.insert_temp(egui::Id::new("test-frame-size"), Vec2::new(1600.0, 1200.0))
    });
    app.select_track(track, false);
    app.set_view_mode(ViewMode::Instrument, &ctx);
    app.set_effects_lane_visible(false);
    frame(&mut app, &ctx, vec![]);
    let before = app.session.project.clone();
    let click = |app: &mut DawUi, rect: Rect| {
        super::instrument_catalog::click(app, &ctx, rect.center(), false);
        frame(app, &ctx, vec![]);
    };
    assert_eq!(app.instrument_subview, InstrumentSubview::All);
    let initial_layer_tab = app.instrument_catalog_bounds.layer_tabs[&layer];
    click(&mut app, initial_layer_tab);
    assert_eq!(app.instrument_subview, InstrumentSubview::Layer);
    let bounds = &app.midi_editor.layer_bounds[&layer];
    let effect = app.instrument_ui.effect_slots[0].2;
    assert!(bounds.oscillator_panel.bottom() < effect.top());
    assert_eq!(bounds.mix_controls, [Rect::NOTHING; 4]);
    assert!(!app.midi_editor.layer_bounds.contains_key(&other));
    assert_eq!(
        app.effects_target(),
        Some(daw_core::EffectChainTarget::Track(track))
    );

    let mixer_toggle = app.effects_bounds.track_mixer_toggle;
    click(&mut app, mixer_toggle);
    let panel = app.effects_bounds.track_mixer;
    assert_eq!(panel.width(), 2.0 * crate::mixer::STRIP_WIDTH);
    assert_eq!(app.midi_editor.layer_bounds[&layer].toolbar, Rect::NOTHING);
    assert_eq!(app.midi_editor.layer_bounds[&layer].collapse, Rect::NOTHING);
    let (owner, viewport) = app.instrument_ui.component_viewports[0];
    assert_eq!(owner, layer);
    assert_eq!(
        viewport.right(),
        app.instrument_catalog_bounds.layer_viewport.right()
    );
    assert!(viewport.right() <= panel.left());

    let [lfos, envelopes] = app.instrument_catalog_bounds.subviews;
    let [first, second] = [layer, other].map(|id| app.instrument_catalog_bounds.layer_tabs[&id]);
    assert_eq!(first.y_range(), second.y_range());
    assert_eq!(
        second.left() - first.right(),
        crate::rows::GROUP_DIVIDER_WIDTH
    );
    assert!(lfos.left() - second.right() > crate::rows::GROUP_DIVIDER_WIDTH);
    assert_eq!(
        envelopes.left() - lfos.right(),
        crate::rows::GROUP_DIVIDER_WIDTH
    );
    click(&mut app, second);
    assert!(!app.midi_editor.layer_bounds.contains_key(&layer));
    assert!(app.midi_editor.layer_bounds.contains_key(&other));
    assert_eq!(app.instrument_ui.effect_slots[0].0, other);

    for (tab, subview, expected) in [
        (lfos, InstrumentSubview::Lfos, lfo),
        (envelopes, InstrumentSubview::Envelopes, envelope),
    ] {
        click(&mut app, tab);
        assert_eq!(app.instrument_subview, subview);
        assert_eq!(app.instrument_ui.modulation_lane_bounds.len(), 1);
        assert!(
            app.instrument_ui
                .modulation_lane_bounds
                .contains_key(&expected)
        );
        assert!(app.instrument_ui.effect_slots.is_empty());
        assert!(app.instrument_ui.source_drop_rows.is_empty());
    }
    let all = app.instrument_catalog_bounds.all_tab;
    click(&mut app, all);
    assert_eq!(app.instrument_subview, InstrumentSubview::All);
    assert!(app.instrument_ui.modulation_lane_bounds.is_empty());
    assert_eq!(
        app.instrument_ui
            .component_slots
            .iter()
            .map(|(owner, component, _)| (*owner, *component))
            .collect::<Vec<_>>(),
        [
            (output, InstrumentComponent::Macros),
            (layer, InstrumentComponent::Macros)
        ]
    );
    click(&mut app, first);
    assert_eq!(app.instrument_subview, InstrumentSubview::Layer);
    assert_eq!(app.instrument_ui.effect_slots[0].0, layer);

    let all = app.instrument_catalog_bounds.all_tab;
    click(&mut app, all);
    assert_eq!(app.instrument_subview, InstrumentSubview::All);
    let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1600.0, 1200.0));
    let [first_mix, second_mix] = [layer, other].map(|id| &app.midi_editor.layer_bounds[&id]);
    let viewport = app.instrument_catalog_bounds.layer_viewport;
    let edge = daw_unit_ui::layout::UNIT_STRIP_GAP * 0.5;
    let group_header = Rect::from_min_size(
        first_mix.row.left_top() - Vec2::X * (panels::UNIT_LEFT_HEADER_WIDTH + edge),
        Vec2::new(panels::UNIT_LEFT_HEADER_WIDTH, first_mix.row.height()),
    );
    assert_eq!(group_header.left() - viewport.left(), panels::UNIT_GAP);
    assert!(shapes.iter().any(|shape| matches!(&shape.shape,
        egui::Shape::Rect(rect) if rect.rect == group_header
            && rect.fill == theme::unit_header_fill(&ctx, false)
    )));
    assert!(shapes.iter().any(|shape| matches!(&shape.shape,
        egui::Shape::Text(text) if text.galley.text() == "Layers"
            && text.angle == -std::f32::consts::FRAC_PI_2
            && group_header.contains_rect(text.visual_bounding_rect())
    )));
    assert_eq!(
        first_mix.row.top() - viewport.top(),
        panels::UNIT_VERTICAL_MARGIN
    );
    assert_eq!(first_mix.row.right(), second_mix.row.left());
    assert_eq!(first_mix.row.y_range(), second_mix.row.y_range());
    for (bounds, title) in [(first_mix, "L1"), (second_mix, "L2")] {
        assert_eq!(bounds.row, bounds.label);
        assert_eq!(bounds.toolbar, Rect::NOTHING);
        assert!(
            bounds
                .mix_controls
                .iter()
                .all(|rect| rect.is_positive() && bounds.label.contains_rect(*rect))
        );
        let [mute, solo, gain, pan] = bounds.mix_controls;
        let gap = f32::from(theme::TOOLBAR_PADDING);
        let margin = f32::from(daw_unit_ui::layout::PANEL_MARGIN);
        assert_eq!(bounds.mix_meter.top(), bounds.row.top() + margin);
        let gain_top = bounds.mix_meter.bottom() + gap;
        let pan_top = gain_top + knobs::CHOICE_SIZE + gap;
        assert!(gain.top() >= gain_top && gain.bottom() <= gain_top + knobs::CHOICE_SIZE);
        assert!(pan.top() >= pan_top && pan.bottom() <= pan_top + knobs::CHOICE_SIZE);
        assert_eq!(mute.top(), pan_top + knobs::CHOICE_SIZE + gap);
        assert_eq!(mute.y_range(), bounds.name.y_range());
        assert_eq!(solo.y_range(), bounds.name.y_range());
        assert_eq!(bounds.name.right() + gap, mute.left());
        assert_eq!(solo.right() + margin, bounds.row.right());
        assert_eq!(solo.bottom() + margin, bounds.row.bottom());
        assert!(shapes.iter().any(|shape| matches!(&shape.shape,
            egui::Shape::Text(text) if text.galley.text() == title
                && bounds.name.contains_rect(text.visual_bounding_rect()))));
    }
    let first_header = first_mix.label;
    let second_header = second_mix.label;
    assert!(!shapes.iter().any(|shape| matches!(&shape.shape,
        egui::Shape::LineSegment { points, stroke }
            if stroke.color == theme::palette(&ctx).border
                && points[0].x == points[1].x
                && (points[0].x - first_header.right()).abs() < 1.0
                && points[0].y <= first_header.top()
                && points[1].y >= first_header.bottom()
    )));
    let first_title = first_mix.name;
    click(&mut app, group_header);
    assert_eq!(app.instrument_ui.selected_layer, None);
    assert_eq!(app.instrument_subview, InstrumentSubview::All);
    click(&mut app, first_title);
    assert_eq!(app.instrument_ui.selected_layer, Some(layer));
    let selected_shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1600.0, 1200.0));
    let card = daw_unit_ui::layout::unit_strip_rect(first_header);
    let fills: Vec<_> = selected_shapes
        .iter()
        .filter_map(|shape| match &shape.shape {
            egui::Shape::Rect(rect) if rect.rect == card => Some(rect.fill),
            _ => None,
        })
        .collect();
    assert_eq!(fills, [theme::palette(&ctx).panel]);
    let add_width = icons::COMPACT_BUTTON_SIZE + 2.0 * f32::from(daw_unit_ui::layout::PANEL_MARGIN);
    let end_header = Rect::from_min_size(
        second_header.right_top() + Vec2::X * (add_width + edge),
        Vec2::new(panels::HEADER_HEIGHT, second_header.height()),
    );
    let backing = Rect::from_min_max(group_header.right_top(), end_header.left_bottom());
    assert!(shapes.iter().any(|shape| matches!(&shape.shape,
        egui::Shape::Rect(rect) if rect.rect == backing && rect.fill == theme::unit_separator(&ctx)
    )));
    assert!(shapes.iter().any(|shape| matches!(&shape.shape,
        egui::Shape::Rect(rect) if rect.rect == end_header
            && rect.fill == theme::unit_header_fill(&ctx, false)
            && rect.corner_radius.ne > 0 && rect.corner_radius.se > 0
            && rect.corner_radius.nw == 0 && rect.corner_radius.sw == 0
    )));
    click(&mut app, end_header);
    assert_eq!(app.instrument_ui.selected_layer, Some(layer));
    assert_eq!(app.instrument_ui.component_slots.len(), 2);
    assert!(app.instrument_ui.effect_slots.is_empty());
    assert_eq!(app.instrument_ui.component_viewports.len(), 2);
    assert!(app.instrument_ui.source_drop_rows.is_empty());
    assert_eq!(app.instrument_catalog_target(), Some((track, layer)));
    assert_eq!(app.effects_bounds.track_mixer, panel);

    app.toggle_view_panel(ViewPanel::EffectsLane, &ctx);
    let effect_shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1600.0, 1200.0));
    assert!(app.effects_bounds.strip.is_positive());
    assert_eq!(app.effects_bounds.chain.len(), 1);
    let effect_shell = panels::unit_shell_rect(app.effects_bounds.chain[0].1);
    assert!(first_header.height() < effect_shell.height());
    let layer_card = daw_unit_ui::layout::unit_strip_rect(first_header);
    assert!(effect_shapes.iter().any(|shape| matches!(&shape.shape,
        egui::Shape::Rect(rect) if effect_shell.contains_rect(rect.rect)
            && rect.rect.width() == layer_card.width()
            && rect.corner_radius == egui::CornerRadius::same(daw_unit_ui::layout::UNIT_STRIP_CORNER_RADIUS)
            && rect.fill == theme::palette(&ctx).panel
    )));
    assert_eq!(app.effects_bounds.track_mixer_toggle, mixer_toggle);
    click(&mut app, second);
    assert_eq!(app.instrument_subview, InstrumentSubview::Layer);
    assert_eq!(app.instrument_ui.effect_slots[0].0, other);
    app.set_view_mode(ViewMode::Timeline, &ctx);
    assert!(!app.view_panel_selected(ViewPanel::TrackMixer));
    app.set_view_mode(ViewMode::Instrument, &ctx);
    assert!(app.view_panel_selected(ViewPanel::TrackMixer));
    assert_eq!(app.session.project, before);
    assert!(!app.dirty);
}

#[test]
fn instrument_all_add_strip_appends_a_layer_on_release() {
    use crate::instrument_workspace::InstrumentSubview;

    let (mut app, ctx, original) = super::midi::layer_header_fixture();
    app.set_instrument_subview(InstrumentSubview::All, &ctx);
    let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
    let track = app.session.project.tracks[0].id;
    let last = app.midi_editor.layer_bounds[&original.last().unwrap().id].row;
    let add_width = icons::COMPACT_BUTTON_SIZE + 2.0 * f32::from(daw_unit_ui::layout::PANEL_MARGIN);
    let add = Rect::from_min_size(last.right_top(), Vec2::new(add_width, last.height()));
    assert!(shapes.iter().any(|shape| matches!(&shape.shape,
        egui::Shape::Circle(circle) if circle.center == add.center()
            && circle.radius * 2.0 + circle.stroke.width == icons::COMPACT_BUTTON_SIZE
    )));
    let plus_color = |shapes: &[egui::epaint::ClippedShape]| {
        shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Circle(circle) if circle.center == add.center() => {
                    Some(circle.stroke.color)
                }
                _ => None,
            })
            .unwrap()
    };
    let title = app.midi_editor.layer_bounds[&original[0].id].name.center();
    let held = frame_shapes(
        &mut app,
        &ctx,
        vec![egui::Event::PointerMoved(title), button(title, true)],
        Vec2::new(1280.0, 800.0),
    );
    assert!(app.instrument_ui.has_layer_gesture());
    assert!(!app.instrument_ui.dragging());
    assert_eq!(plus_color(&held), plus_color(&shapes));
    frame(&mut app, &ctx, vec![button(title, false)]);
    let point = add.left_top() + Vec2::splat(4.0);
    frame(
        &mut app,
        &ctx,
        vec![egui::Event::PointerMoved(point), button(point, true)],
    );
    assert_eq!(
        app.session
            .project
            .instrument_settings(track)
            .unwrap()
            .layers,
        original
    );
    frame(&mut app, &ctx, vec![button(point, false)]);
    frame(&mut app, &ctx, vec![]);
    let layers = &app
        .session
        .project
        .instrument_settings(track)
        .unwrap()
        .layers;
    assert_eq!(layers.len(), original.len() + 1);
    assert_eq!(layers[..original.len()], original);
    let added = layers.last().unwrap();
    assert!(added.visible_units().is_empty());
    assert_eq!(app.instrument_subview, InstrumentSubview::All);
    assert_eq!(app.instrument_ui.selected_layer, Some(added.id));
    assert_eq!(
        app.midi_editor.layer_bounds[&added.id].row.left(),
        last.right()
    );
    app.perform_history_action(HistoryAction::Undo, &ctx);
    assert_eq!(
        app.session
            .project
            .instrument_settings(track)
            .unwrap()
            .layers,
        original
    );
}

#[test]
fn instrument_layer_and_effects_titles_do_not_select_the_layer() {
    use crate::instrument_workspace::InstrumentSubview;
    let mut app = DawUi::default();
    let track = app.session.project.add_midi_track().unwrap();
    let instrument = app.session.project.instrument_settings_mut(track).unwrap();
    instrument.layers[0]
        .effects
        .push(daw_core::EffectInstance::drive());
    let layer = instrument.layers[0].id;
    let ctx = context();
    app.select_track(track, false);
    app.set_view_mode(ViewMode::Instrument, &ctx);
    app.set_effects_lane_visible(false);
    app.set_instrument_subview(InstrumentSubview::Layer, &ctx);
    frame(&mut app, &ctx, vec![]);
    let title = app.midi_editor.layer_bounds[&layer].label;
    for point in [
        title.center(),
        Pos2::new(
            title.center().x,
            app.instrument_ui.effect_slots[0].2.center().y,
        ),
    ] {
        app.instrument_ui.clear_layer_selection();
        super::instrument_catalog::click(&mut app, &ctx, point, false);
        assert!(app.instrument_ui.selected_layers.is_empty());
        assert!(app.instrument_ui.selected_layer.is_none());
    }
}

#[test]
fn beat_parent_uses_the_audio_and_group_instrument_layout_in_every_tab() {
    use crate::instrument_workspace::InstrumentSubview;
    let mut app = DawUi::default();
    let audio = app.session.project.add_track().unwrap();
    let group = app.session.project.add_group_track().unwrap();
    let beat = app.session.project.add_beat_track().unwrap();
    for track in &mut app.session.project.tracks {
        track.effects.push(daw_core::EffectInstance::drive());
    }
    app.session.project.tracks[2]
        .beat
        .as_mut()
        .unwrap()
        .output
        .macro_module
        .add();
    let before = app.session.project.clone();
    let ctx = context();
    app.set_view_mode(ViewMode::Instrument, &ctx);
    app.set_effects_lane_visible(true);
    for subview in [
        InstrumentSubview::Sources,
        InstrumentSubview::Effects,
        InstrumentSubview::Modulation,
    ] {
        app.set_instrument_subview(subview, &ctx);
        let mut layout = None;
        for id in [audio, group, beat] {
            app.select_track(id, false);
            let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 900.0));
            let text = |message| {
                shapes
                    .iter()
                    .find_map(|shape| match &shape.shape {
                        egui::Shape::Text(text) if text.galley.text() == message => Some(text.pos),
                        _ => None,
                    })
                    .unwrap_or_else(|| panic!("Missing {message}"))
            };
            let empty = [text("Layers"), text("Select an instrument track")];
            assert_eq!(layout.get_or_insert(empty), &empty);
            assert!(app.midi_editor.layer_bounds.is_empty());
            assert!(app.instrument_ui.component_viewports.is_empty());
            assert!(app.instrument_catalog_target().is_none());
            assert_eq!(
                app.effects_target(),
                Some(daw_core::EffectChainTarget::Track(id))
            );
            assert_eq!(app.effects_bounds.chain.len(), 1);
        }
    }
    assert_eq!(app.session.project, before);
    assert!(!app.dirty);
}

#[test]
fn panel_menu_availability_and_checks_follow_the_current_view() {
    let (mut app, _) = fixture();
    let ctx = context();
    frame(&mut app, &ctx, vec![]);
    let before = app.session.project.clone();
    for (view, enabled) in [
        (
            ViewMode::Timeline,
            [
                false, true, true, true, true, true, true, true, true, true, true,
            ],
        ),
        (
            ViewMode::Instrument,
            [
                false, true, true, true, true, false, true, true, false, false, false,
            ],
        ),
        (
            ViewMode::Edit,
            [
                true, true, false, true, true, false, false, true, false, false, false,
            ],
        ),
        (
            ViewMode::Mixer,
            [
                false, true, true, true, true, false, false, true, false, true, true,
            ],
        ),
    ] {
        app.set_view_mode(view, &ctx);
        for (panel, available) in ViewPanel::ALL.into_iter().zip(enabled) {
            assert_eq!(
                app.view_panel_enabled(panel, &ctx),
                available,
                "{view:?}: {panel:?}"
            );
            if !available {
                assert!(!app.view_panel_selected(panel));
                app.toggle_view_panel(panel, &ctx);
                assert!(!app.view_panel_selected(panel));
            }
        }
    }
    app.set_view_mode(ViewMode::Timeline, &ctx);
    app.set_effects_catalog_visible(true);
    app.set_view_mode(ViewMode::Mixer, &ctx);
    app.set_effects_catalog_visible(false);
    assert!(!app.view_panel_selected(ViewPanel::EffectsCatalog));
    app.set_view_mode(ViewMode::Timeline, &ctx);
    assert!(app.view_panel_selected(ViewPanel::EffectsCatalog));
    app.settings_open = true;
    assert!(app.view_panel_selected(ViewPanel::EffectsCatalog));
    for panel in ViewPanel::ALL {
        assert!(!app.view_panel_enabled(panel, &ctx));
        let selected = app.view_panel_selected(panel);
        app.toggle_view_panel(panel, &ctx);
        assert_eq!(app.view_panel_selected(panel), selected);
    }
    assert_eq!(app.session.project, before);
    assert!(!app.dirty);
}

#[test]
fn catalogs_open_in_every_view_and_unsupported_contents_ignore_input() {
    use super::instrument_catalog::{click, key};

    let (mut app, _) = fixture();
    let ctx = context();
    frame(&mut app, &ctx, vec![]);
    let before = app.session.project.clone();
    app.instrument_catalog.expand_folders();
    app.chords.catalog.expand_folders();

    for view in ViewMode::ALL {
        app.set_view_mode(view, &ctx);
        frame(&mut app, &ctx, vec![]);
        assert!(
            app.effects_bounds.library_toggle.bottom() < app.instrument_catalog_bounds.toggle.top()
        );
        assert!(app.instrument_catalog_bounds.toggle.bottom() < app.chords.bounds.toggle.top());
        assert!(app.chords.bounds.toggle.bottom() < app.sources_toggle_bounds.top());
        let menu = menu_frame(&mut app, &ctx, vec![]);
        let effects = label(&menu, ViewPanel::EffectsCatalog.label());
        let components = label(&menu, ViewPanel::Components.label());
        let chords = label(&menu, ViewPanel::Chords.label());
        let sources = label(&menu, ViewPanel::Sources.label());
        assert!(effects.y < components.y && components.y < chords.y && chords.y < sources.y);
        frame(&mut app, &ctx, vec![]);
        for panel in [
            ViewPanel::EffectsCatalog,
            ViewPanel::Components,
            ViewPanel::Chords,
        ] {
            let toggle = match panel {
                ViewPanel::EffectsCatalog => app.effects_bounds.library_toggle,
                ViewPanel::Components => app.instrument_catalog_bounds.toggle,
                ViewPanel::Chords => app.chords.bounds.toggle,
                _ => unreachable!(),
            };
            assert!(toggle.is_positive());
            if !app.view_panel_selected(panel) {
                click(&mut app, &ctx, toggle.center(), false);
            }
            assert!(app.view_panel_selected(panel), "{view:?}: {panel:?}");
            if panel.catalog_interactive_in(view) {
                continue;
            }
            let (folder, entry) = match panel {
                ViewPanel::Components => (
                    app.instrument_catalog_bounds.folders[0],
                    app.instrument_catalog_bounds.entries[0],
                ),
                ViewPanel::Chords => (
                    app.chords.bounds.folders[0].1,
                    app.chords.bounds.entries[0].1,
                ),
                _ => unreachable!(),
            };
            assert!(entry.is_positive());
            click(&mut app, &ctx, folder.center(), false);
            click(&mut app, &ctx, entry.center(), false);
            key(&mut app, &ctx, egui::Key::Enter, false, false);
            assert!(app.instrument_catalog.selected_types().is_empty());
            assert!(app.chords.catalog.selected_types().is_empty());
            assert!(app.component_drag.is_none() && app.chords.drag.is_none());
            assert!(match panel {
                ViewPanel::Components => app.instrument_catalog_bounds.entries[0].is_positive(),
                ViewPanel::Chords => !app.chords.bounds.entries.is_empty(),
                _ => unreachable!(),
            });
        }
    }
    app.set_view_mode(ViewMode::Timeline, &ctx);
    frame(&mut app, &ctx, vec![]);
    assert!(app.view_panel_selected(ViewPanel::Chords));
    assert_eq!(app.session.project, before);
    assert!(!app.dirty);
}

#[test]
fn sources_panel_lists_current_project_entries_in_every_view() {
    use super::instrument_catalog::click;

    let (mut app, _) = fixture();
    let mut unused = app.session.project.assets[0].clone();
    unused.id = Id::new_v4();
    unused.name = "Unused source".into();
    app.session.project.assets.push(unused);
    let midi = app.session.project.add_midi_track().unwrap();
    app.session.project.add_midi_pattern(midi, 0).unwrap();
    app.session.project.assets[2].name = "Embedded pattern".into();
    let beat = app.session.project.add_beat_track().unwrap();
    app.session.project.add_beat_pattern(beat, 0).unwrap();
    app.session.project.assets[3].name = "Embedded beat".into();
    app.session.project.assets.rotate_right(1);
    let before = app.session.project.clone();
    let ctx = context();
    let entries = [
        "Missing",
        "Unused source",
        "Embedded pattern",
        "Embedded beat",
    ];
    let folders = ["Audio", "MIDI", "Beats"];
    let catalog_rows = |app: &mut DawUi| {
        frame_shapes(app, &ctx, vec![], Vec2::new(1280.0, 800.0))
            .into_iter()
            .filter_map(|shape| {
                let egui::Shape::Text(text) = shape.shape else {
                    return None;
                };
                // Only inspect catalog text, in the column immediately after the left rail.
                if text.pos.x >= timeline_toolbar::WIDTH + TRACK_WIDTH {
                    return None;
                }
                folders
                    .into_iter()
                    .chain(entries)
                    .find(|name| *name == text.galley.text())
                    .map(|name| (name, text.pos + text.galley.size() / 2.0))
            })
            .collect::<Vec<_>>()
    };
    let toggle_folder = |app: &mut DawUi, name| {
        let point = catalog_rows(app)
            .into_iter()
            .find(|row| row.0 == name)
            .unwrap()
            .1;
        click(app, &ctx, point, false);
    };

    for view in ViewMode::ALL {
        app.set_view_mode(view, &ctx);
        assert!(catalog_rows(&mut app).is_empty());
        assert!(!app.view_panel_selected(ViewPanel::Sources));
        let toggle = app.sources_toggle_bounds.center();
        click(&mut app, &ctx, toggle, false);
        assert!(app.view_panel_selected(ViewPanel::Sources));
        assert!(!app.view_panel_selected(ViewPanel::EffectsCatalog));
        assert!(!app.view_panel_selected(ViewPanel::Components));
        assert!(!app.view_panel_selected(ViewPanel::Chords));
        if view == ViewMode::Timeline {
            assert_eq!(
                catalog_rows(&mut app)
                    .iter()
                    .map(|row| row.0)
                    .collect::<Vec<_>>(),
                folders
            );
            for name in folders {
                toggle_folder(&mut app, name);
            }
        }
        assert_eq!(
            catalog_rows(&mut app)
                .iter()
                .map(|row| row.0)
                .collect::<Vec<_>>(),
            [
                "Audio",
                "Missing",
                "Unused source",
                "MIDI",
                "Embedded pattern",
                "Beats",
                "Embedded beat"
            ]
        );
    }
    app.set_view_mode(ViewMode::Timeline, &ctx);
    assert!(app.view_panel_selected(ViewPanel::Sources));
    toggle_folder(&mut app, "MIDI");
    let rows = catalog_rows(&mut app);
    assert!(!rows.iter().any(|row| row.0 == "Embedded pattern"));
    assert!(rows.iter().any(|row| row.0 == "Embedded beat"));
    toggle_folder(&mut app, "MIDI");
    assert_eq!(app.session.project, before);
    assert!(!app.dirty);

    app.session.project.assets.remove(2);
    assert_eq!(
        catalog_rows(&mut app)
            .iter()
            .map(|row| row.0)
            .collect::<Vec<_>>(),
        [
            "Audio",
            "Missing",
            "MIDI",
            "Embedded pattern",
            "Beats",
            "Embedded beat"
        ]
    );
    app.toggle_view_panel(ViewPanel::Chords, &ctx);
    assert!(!app.view_panel_selected(ViewPanel::Sources));
    assert!(catalog_rows(&mut app).is_empty());
}

#[test]
fn selected_audio_sources_drop_as_one_undoable_edit() {
    use super::instrument_catalog::{click, key};

    let (mut app, audio) = fixture();
    let midi = app.session.project.add_midi_track().unwrap();
    let first = app.session.project.assets[0].id;
    let mut second = app.session.project.assets[0].clone();
    second.id = Id::new_v4();
    second.name = "Additional audio".into();
    let second_id = second.id;
    app.session.project.assets.push(second);
    let (ctx, before) = open_sources_for_drop(&mut app);
    let folder = source_row(&mut app, &ctx, "Audio");
    click(&mut app, &ctx, folder, false);
    let first_row = source_row(&mut app, &ctx, "Missing");
    let second_row = source_row(&mut app, &ctx, "Additional audio");
    click(&mut app, &ctx, first_row, false);
    click(&mut app, &ctx, second_row, true);

    let invalid = app.lane_bounds[&midi].center();
    source_drag_to(&mut app, &ctx, first_row, invalid);
    assert!(app.clip_catalog_drag_active());
    assert_eq!(app.session.project, before);
    frame(&mut app, &ctx, vec![button(invalid, false)]);
    assert_eq!(app.session.project, before);

    let target = app.lane_bounds[&audio].min + Vec2::new(app.zoom * 0.5, 25.0);
    source_drag_to(&mut app, &ctx, first_row, target);
    key(&mut app, &ctx, egui::Key::Escape, false, false);
    frame(&mut app, &ctx, vec![button(target, false)]);
    assert_eq!(app.session.project, before);
    click(&mut app, &ctx, first_row, false);
    click(&mut app, &ctx, second_row, true);
    source_drag_to(&mut app, &ctx, first_row, target);
    let viewport_left = app.timeline_bounds.left();
    let preview = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 900.0));
    assert!(preview.iter().any(|shape| {
        matches!(&shape.shape, egui::Shape::Text(text)
            if text.galley.text() == "Missing" && text.pos.x >= viewport_left)
    }));
    assert_eq!(app.session.project, before);
    assert!(!app.dirty);
    frame(&mut app, &ctx, vec![button(target, false)]);
    wait_for_save(&mut app);
    let after = app.session.project.clone();
    assert_eq!(after.assets, before.assets);
    let clips: Vec<_> = after.tracks[0]
        .clips
        .iter()
        .filter(|clip| app.selected_clips.contains(&clip.id))
        .collect();
    assert_eq!(
        clips.iter().map(|clip| clip.asset_id).collect::<Vec<_>>(),
        [first, second_id]
    );
    assert_eq!(clips[0].end(), clips[1].start_frame);
    assert_eq!(after.tracks[0].clips[0].end(), clips[0].start_frame);
    app.perform_history_action(HistoryAction::Undo, &ctx);
    assert_eq!(app.session.project, before);
}

#[test]
pub(super) fn source_and_arranged_clip_drags_share_timeline_preview_and_empty_lane() {
    use super::instrument_catalog::click;

    let mut app = DawUi::default();
    let track = app.session.project.add_midi_track().unwrap();
    app.session.project.add_midi_pattern(track, 0).unwrap();
    let reference = app.session.project.add_midi_track().unwrap();
    app.session.project.add_midi_pattern(reference, 0).unwrap();
    app.session.project.tracks[1].clips[0].name = "Reference clip".into();
    let (ctx, before) = open_sources_for_drop(&mut app);
    app.zoom = 250.0;
    let folder = source_row(&mut app, &ctx, "MIDI");
    click(&mut app, &ctx, folder, false);
    let lane = app.lane_bounds[&track];
    let new_lane_top = app.lane_bounds[&reference].bottom();
    let target = Pos2::new(lane.left(), new_lane_top + 20.0);
    let original = lane.min + Vec2::new(8.0, 8.0);
    let reference_paint = |shapes: &[egui::epaint::ClippedShape]| {
        shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Text(text) if text.galley.text() == "Reference clip" => Some((
                    text.opacity_factor,
                    text.fallback_color,
                    text.override_text_color,
                )),
                _ => None,
            })
            .expect("Paint the other arranged clip")
    };
    let idle_reference = reference_paint(&frame_shapes(
        &mut app,
        &ctx,
        vec![],
        Vec2::new(1280.0, 900.0),
    ));
    let preview = |app: &mut DawUi, origin| {
        let shapes = frame_shapes(app, &ctx, vec![], Vec2::new(1280.0, 900.0));
        assert_eq!(
            reference_paint(&shapes),
            idle_reference,
            "{origin} dimmed another clip"
        );
        let expected = Rect::from_min_size(
            Pos2::new(lane.left(), new_lane_top),
            Vec2::new(app.zoom * 0.5, app.track_row_height()),
        );
        assert!(
            has_preview_outline(&shapes, expected, theme::accent(&ctx)),
            "{origin} preview missing at {expected:?}"
        );
        shapes
            .into_iter()
            .find_map(|shape| match shape.shape {
                egui::Shape::Text(text)
                    if text.galley.text() == "MIDI pattern" && expected.contains(text.pos) =>
                {
                    Some((text.opacity_factor, shape.clip_rect))
                }
                _ => None,
            })
            .expect("Paint the pattern in the preview lane")
    };
    let row = source_row(&mut app, &ctx, "MIDI pattern");
    source_drag_to(&mut app, &ctx, original, target + Vec2::new(8.0, 0.0));
    let arranged = preview(&mut app, "Arranged clip");
    super::instrument_catalog::key(&mut app, &ctx, egui::Key::Escape, false, false);
    frame(&mut app, &ctx, vec![button(target, false)]);

    source_drag_to(&mut app, &ctx, row, target);
    assert_eq!(preview(&mut app, "Sources"), arranged);
    assert_eq!(app.session.project, before);
    frame(&mut app, &ctx, vec![button(target, false)]);
    wait_for_save(&mut app);
    assert_eq!(app.session.project.tracks.len(), 3);
    let new_track = &app.session.project.tracks[2];
    assert_eq!(new_track.kind, daw_core::TrackKind::Midi);
    assert_eq!(new_track.clips[0].asset_id, before.assets[0].id);
    assert_eq!(new_track.clips[0].start_frame, 0);
    app.perform_history_action(HistoryAction::Undo, &ctx);
    assert_eq!(app.session.project, before);
}

#[test]
fn dragging_a_clip_scrolls_to_the_new_track_space() {
    let ctx = context();
    let (mut app, source, clip, last) = timeline_drop_space_fixture(&ctx);
    let ctx = &ctx;
    frame(&mut app, ctx, vec![]);
    assert!(app.lane_bounds[&last].bottom() >= app.master_bounds.top());
    let before = app.session.project.clone();
    let start = app.lane_bounds[&source].min + Vec2::new(10.0, 10.0);
    let end = Pos2::new(start.x, app.master_bounds.top() - 5.0);
    frame(
        &mut app,
        ctx,
        vec![egui::Event::PointerMoved(start), button(start, true)],
    );
    frame(&mut app, ctx, vec![egui::Event::PointerMoved(end)]);
    for _ in 0..120 {
        if app.master_bounds.top() - app.lane_bounds[&last].bottom() >= app.track_row_height() - 1.0
        {
            break;
        }
        frame(&mut app, ctx, vec![]);
    }

    let gap = app.master_bounds.top() - app.lane_bounds[&last].bottom();
    assert!(
        (gap - app.track_row_height()).abs() <= 1.0,
        "Trailing space: {gap}"
    );
    let target = app
        .timeline_drop_target(end, app.timeline_bounds, false)
        .unwrap();
    assert_eq!(target.track, None);
    assert_eq!(target.lane.top(), app.lane_bounds[&last].bottom());
    assert_eq!(app.session.project, before);

    frame(&mut app, ctx, vec![button(end, false)]);
    wait_for_save(&mut app);
    assert_eq!(app.session.project.tracks.len(), before.tracks.len() + 1);
    assert_eq!(app.session.project.tracks.last().unwrap().clips[0].id, clip);
}

pub(super) fn timeline_drop_space_fixture(ctx: &egui::Context) -> (DawUi, Id, Id, Id) {
    let mut app = DawUi {
        timeline_track_size: 1.0,
        ..Default::default()
    };
    let source = app.session.project.add_midi_track().unwrap();
    let clip = app.session.project.add_midi_pattern(source, 0).unwrap();
    let last = (0..15)
        .map(|_| app.session.project.add_track().unwrap())
        .last()
        .unwrap();
    app.open_clip_editor(clip, source, ctx);
    (app, source, clip, last)
}

#[test]
fn pattern_sources_reuse_midi_and_beat_assets_on_compatible_tracks() {
    use super::instrument_catalog::click;

    let mut app = DawUi::default();
    let midi = app.session.project.add_midi_track().unwrap();
    app.session.project.add_midi_pattern(midi, 0).unwrap();
    let beat = app.session.project.add_beat_track().unwrap();
    app.session.project.add_beat_pattern(beat, 0).unwrap();
    let other = app.session.project.add_beat_track().unwrap();
    let (ctx, before) = open_sources_for_drop(&mut app);
    for (folder, name, track, wrong_track, asset_index) in [
        ("MIDI", "MIDI pattern", midi, beat, 0),
        ("Beats", "Beat pattern", beat, other, 1),
    ] {
        let folder = source_row(&mut app, &ctx, folder);
        click(&mut app, &ctx, folder, false);
        let row = source_row(&mut app, &ctx, name);
        let before_drop = app.session.project.clone();
        let wrong = app.lane_bounds[&wrong_track].center();
        source_drag_to(&mut app, &ctx, row, wrong);
        frame(&mut app, &ctx, vec![button(wrong, false)]);
        assert_eq!(app.session.project, before_drop);
        let target = app.lane_bounds[&track].center();
        source_drag_to(&mut app, &ctx, row, target);
        assert!(app.clip_catalog_drag_active(), "Drag {name} from {row:?}");
        assert_eq!(
            app.clip_drop_track(target, app.timeline_bounds)
                .map(|track| track.id),
            Some(track),
            "Target for {name} at {target:?} in {:?}",
            app.timeline_bounds
        );
        frame(&mut app, &ctx, vec![button(target, false)]);
        wait_for_save(&mut app);
        let placed = app
            .session
            .project
            .tracks
            .iter()
            .find(|entry| entry.id == track)
            .unwrap()
            .clips
            .iter()
            .find(|clip| Some(clip.id) == app.selected_clip)
            .unwrap_or_else(|| panic!("{name} placement failed: {:?}", app.error));
        assert_eq!(placed.asset_id, before.assets[asset_index].id);
        assert_eq!(app.session.project.assets, before.assets);
    }
}

fn open_sources_for_drop(app: &mut DawUi) -> (egui::Context, daw_core::Project) {
    let ctx = context();
    ctx.data_mut(|data| {
        data.insert_temp(egui::Id::new("test-frame-size"), Vec2::new(1280.0, 900.0))
    });
    app.zoom = 36.0;
    app.set_effects_lane_visible(false);
    let before = app.session.project.clone();
    frame(app, &ctx, vec![]);
    app.toggle_view_panel(ViewPanel::Sources, &ctx);
    frame(app, &ctx, vec![]);
    (ctx, before)
}

fn source_row(app: &mut DawUi, ctx: &egui::Context, name: &str) -> Pos2 {
    frame_shapes(app, ctx, vec![], Vec2::new(1280.0, 900.0))
        .iter()
        .find_map(|shape| match &shape.shape {
            egui::Shape::Text(text)
                if text.pos.x < timeline_toolbar::WIDTH + TRACK_WIDTH
                    && text.galley.text() == name =>
            {
                Some(text.pos + text.galley.size() / 2.0)
            }
            _ => None,
        })
        .unwrap_or_else(|| panic!("Missing Sources row {name}"))
}

fn source_drag_to(app: &mut DawUi, ctx: &egui::Context, row: Pos2, target: Pos2) {
    frame(
        app,
        ctx,
        vec![egui::Event::PointerMoved(row), button(row, true)],
    );
    frame(app, ctx, vec![egui::Event::PointerMoved(target)]);
}

#[test]
fn timeline_editor_shares_the_lower_lane_and_resizes_from_its_top_edge() {
    let (mut app, audio) = fixture();
    app.settings.page_frame = false;
    let ctx = context();
    let clip = app.session.project.tracks[0].clips[0].id;
    app.select_clip(clip, audio, false);
    frame(&mut app, &ctx, vec![]);
    let before = app.session.project.clone();
    let timeline_transform = (app.zoom, app.scroll);
    let editor_toggle = app.timeline_editor.toggle_bounds.center();
    let effects_toggle = app.effects_bounds.lane_toggle.center();
    let click = |app: &mut DawUi, pos| {
        super::instrument_catalog::click(app, &ctx, pos, false);
        frame(app, &ctx, vec![]);
    };
    let drag = |app: &mut DawUi, start, end| {
        frame(
            app,
            &ctx,
            vec![egui::Event::PointerMoved(start), button(start, true)],
        );
        frame(app, &ctx, vec![egui::Event::PointerMoved(end)]);
    };

    click(&mut app, editor_toggle);
    assert!(app.view_panel_selected(ViewPanel::EditorPane));
    assert!(!app.view_panel_selected(ViewPanel::EffectsLane));
    assert!(!app.effects_bounds.strip.is_positive());
    assert!(app.midi_editor.content.bounds.is_positive());
    assert_eq!(app.view_mode, ViewMode::Timeline);
    let divider = app.timeline_editor.divider_bounds;
    assert_eq!(
        app.midi_editor.panel_bounds.top(),
        divider.top() + lower_pane::chrome_height(false) + editor_toolbar::HEIGHT
    );
    let header = app.timeline_editor.header_bounds;
    assert_eq!(header.top(), divider.bottom());
    assert_eq!(header.height(), 34.0);
    assert_eq!(
        app.midi_editor.panel_bounds.top(),
        header.bottom() + 1.0 + editor_toolbar::HEIGHT
    );
    assert_eq!(
        app.midi_editor.panel_bounds.height(),
        300.0 - editor_toolbar::HEIGHT
    );
    let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
    assert!(shapes.iter().any(|shape| matches!(&shape.shape,
        egui::Shape::LineSegment { points, stroke }
            if *stroke == Stroke::new(1.0, theme::palette(&ctx).border)
                && points[0] == divider.left_center()
                && points[1] == divider.right_center()
    )));
    let start = app.timeline_editor.divider_bounds.center();
    assert!(app.timeline_bounds.bottom() <= app.timeline_editor.divider_bounds.top());
    for x in [divider.left() + 14.0, start.x, divider.right() - 14.0] {
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 800.0))),
                events: vec![egui::Event::PointerMoved(Pos2::new(x, start.y))],
                ..Default::default()
            },
            |ui| app.show(ui),
        );
        output.textures_delta.clear();
        assert_eq!(
            output.platform_output.cursor_icon,
            egui::CursorIcon::ResizeVertical
        );
    }
    let end = start - Vec2::new(0.0, 80.0);
    drag(&mut app, start, end);
    assert!(app.timeline_editor.resizing());
    assert!((app.timeline_editor.divider_bounds.center().y - end.y).abs() < 1.0);
    assert_eq!(
        app.current_project_display().timeline_editor_height_points,
        300.0
    );
    frame(&mut app, &ctx, vec![button(end, false)]);
    assert!(!app.timeline_editor.resizing());
    assert_eq!(
        app.current_project_display().timeline_editor_height_points,
        380.0
    );
    let resized = app.timeline_editor.divider_bounds;
    let end = resized.center() + Vec2::new(0.0, 40.0);
    drag(&mut app, resized.center(), end);
    assert!(app.timeline_editor.divider_bounds.top() > resized.top());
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
    assert_eq!(app.timeline_editor.divider_bounds, resized);
    frame(&mut app, &ctx, vec![button(end, false)]);
    assert!(!app.timeline_editor.resizing());

    click(&mut app, effects_toggle);
    assert!(app.view_panel_selected(ViewPanel::EffectsLane));
    assert!(!app.view_panel_selected(ViewPanel::EditorPane));
    assert!(app.effects_bounds.strip.is_positive());
    click(&mut app, editor_toggle);
    assert_eq!(app.timeline_editor.divider_bounds, resized);
    frame_sized(&mut app, &ctx, vec![], Vec2::new(1280.0, 400.0));
    assert!(app.midi_editor.panel_bounds.height() < 380.0);
    assert_eq!(
        app.current_project_display().timeline_editor_height_points,
        380.0
    );
    frame(&mut app, &ctx, vec![]);
    assert_eq!(app.timeline_editor.divider_bounds, resized);
    click(&mut app, editor_toggle);
    assert!(!app.view_panel_selected(ViewPanel::EffectsLane));
    assert!(!app.view_panel_selected(ViewPanel::EditorPane));
    assert_eq!(app.selected_clip, Some(clip));
    assert_eq!((app.zoom, app.scroll), timeline_transform);
    assert_eq!(app.session.project, before);
    assert!(!app.dirty);
}

#[test]
fn lower_editor_header_shows_the_active_editor_and_closes_the_panel() {
    let (mut app, audio) = fixture();
    let midi = app.session.project.add_midi_track().unwrap();
    let beat = app.session.project.add_beat_track().unwrap();
    let ctx = context();
    app.session.project.tracks[0].clips[0].name = "Editor clip".into();
    let clip = app.session.project.tracks[0].clips[0].id;
    app.session.project.tracks[1].name = "Keys track".into();
    app.session.project.tracks[2].name = "Drums track".into();
    let cases = [
        (None, "Timeline Editor", None),
        (Some(midi), "MIDI Editor", Some("Keys track")),
        (Some(beat), "Beat Editor", Some("Drums track")),
        (Some(audio), "Audio Editor", Some("Editor clip")),
    ];

    for (track, title, detail) in cases {
        if let Some(track) = track {
            app.select_track(track, false);
            if track == audio {
                app.select_clip(clip, track, false);
            }
        } else {
            app.select_master();
        }
        app.set_timeline_editor_visible(true);
        let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
        let header = app.timeline_editor.header_bounds;
        assert!(header.is_positive());
        for label in std::iter::once(title).chain(detail) {
            assert!(
                shapes.iter().any(|shape| {
                    matches!(&shape.shape, egui::Shape::Text(text)
                    if text.galley.text() == label && header.contains(text.pos))
                }),
                "Missing {label} in the editor header"
            );
        }
        let close = app.timeline_editor.close_bounds;
        assert_eq!(close.size(), Vec2::splat(icons::TOOLBAR_BUTTON_SIZE));
        assert_eq!(close.center().y, header.center().y);
        assert_eq!(header.right() - close.right(), 12.0);
        super::instrument_catalog::click(&mut app, &ctx, close.center(), false);
        assert!(!app.timeline_editor_visible());
        assert!(app.timeline_clips_focused);
    }
    assert_eq!(app.selected_clip, Some(clip));
    assert!(!app.dirty);
}

#[test]
fn editor_divider_reserves_input_without_dimming_until_motion_and_clears_on_release() {
    let (mut app, audio) = fixture();
    let ctx = context();
    app.session.project.tracks[0].name = "Resize test track".into();
    let clip = app.session.project.tracks[0].clips[0].id;
    app.select_clip(clip, audio, false);
    frame(&mut app, &ctx, vec![]);
    app.toggle_view_panel(ViewPanel::EditorPane, &ctx);
    frame(&mut app, &ctx, vec![]);
    let start = app.timeline_editor.divider_bounds.center();
    let size = Vec2::new(1280.0, 800.0);
    let appearance = |shapes: Vec<egui::epaint::ClippedShape>| {
        shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Text(text) if text.galley.text() == "Resize test track" => Some((
                    text.override_text_color.unwrap_or(text.fallback_color),
                    text.opacity_factor,
                )),
                _ => None,
            })
            .expect("Timeline track label")
    };
    let idle = appearance(frame_shapes(
        &mut app,
        &ctx,
        vec![egui::Event::PointerMoved(start)],
        size,
    ));
    let pressed = appearance(frame_shapes(
        &mut app,
        &ctx,
        vec![button(start, true)],
        size,
    ));
    assert!(app.timeline_editor.resizing());
    assert!(!app.view_switch_enabled());
    assert_eq!(pressed, idle);
    let small_move = start - Vec2::Y;
    let fine = appearance(frame_shapes(
        &mut app,
        &ctx,
        vec![egui::Event::PointerMoved(small_move)],
        size,
    ));
    assert_eq!(fine, idle);
    assert!(app.timeline_editor.divider_bounds.center().y < start.y);
    let end = start - Vec2::Y * 40.0;
    let active = appearance(frame_shapes(
        &mut app,
        &ctx,
        vec![egui::Event::PointerMoved(end)],
        size,
    ));
    assert_ne!(active, idle);
    let released = appearance(frame_shapes(&mut app, &ctx, vec![button(end, false)], size));
    assert_eq!(released, idle);
    assert!(!app.timeline_editor.resizing());
    assert!(app.view_switch_enabled());
}

#[test]
fn midi_editor_resize_handle_shows_the_cursor_at_the_visible_edge() {
    let (mut app, track, clip, _) = super::midi::fixture();
    let ctx = context();
    app.open_clip_editor(clip, track, &ctx);
    frame(&mut app, &ctx, vec![]);
    let divider = app.timeline_editor.divider_bounds;
    let start = divider.center();
    let cursor = |app: &mut DawUi, events| {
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
    };
    assert_eq!(
        cursor(&mut app, vec![egui::Event::PointerMoved(start)]),
        egui::CursorIcon::ResizeVertical
    );
    frame(&mut app, &ctx, vec![button(start, true)]);
    let end = start - Vec2::new(0.0, 50.0);
    assert_eq!(
        cursor(&mut app, vec![egui::Event::PointerMoved(end)]),
        egui::CursorIcon::ResizeVertical
    );
    assert!(app.timeline_editor.resizing());
    frame(&mut app, &ctx, vec![button(end, false)]);
    assert_eq!(
        app.timeline_editor.divider_bounds.top(),
        divider.top() - 50.0
    );
}

#[test]
fn timeline_editor_follows_the_selected_track_and_edits_the_shared_beat_pattern() {
    let mut app = DawUi::default();
    let midi = app.session.project.add_midi_track().unwrap();
    let midi_clip = app.session.project.add_midi_pattern(midi, 0).unwrap();
    let note = Id::new_v4();
    let pattern = app.session.project.assets[0].midi_pattern.as_mut().unwrap();
    pattern.notes.push(daw_core::MidiNote {
        id: note,
        start_tick: 0,
        length_ticks: daw_core::MIDI_TICKS_PER_BEAT / 4,
        pitch: 69,
        velocity: 100,
    });
    let beat = app.session.project.add_beat_track().unwrap();
    let row = daw_core::BeatSubtrack::new("Kick".into());
    let row_id = row.id;
    app.session
        .project
        .edit(Edit::Beat {
            track_id: beat,
            edit: daw_core::BeatEdit::Add {
                subtrack: Box::new(row),
                index: 0,
            },
        })
        .unwrap();
    let beat_clip = app.session.project.add_beat_pattern(beat, 0).unwrap();
    let ctx = context();
    app.set_timeline_editor_visible(true);
    app.select_clip(midi_clip, midi, false);
    frame(&mut app, &ctx, vec![]);
    assert_eq!(app.midi_editor.active_track, Some(midi));
    assert!(
        app.midi_editor
            .pattern_header_bounds
            .contains_key(&midi_clip)
    );
    assert!(
        app.midi_editor
            .content
            .bounds
            .intersects(app.midi_editor.note_bounds[&note])
    );
    app.set_view_mode(ViewMode::Edit, &ctx);
    frame(&mut app, &ctx, vec![]);
    assert!(
        app.midi_editor
            .content
            .bounds
            .intersects(app.midi_editor.note_bounds[&note])
    );
    app.set_view_mode(ViewMode::Timeline, &ctx);
    app.select_track(beat, false);
    frame(&mut app, &ctx, vec![]);
    assert_eq!(app.midi_editor.active_track, Some(beat));
    assert_eq!(app.selected_clip, Some(midi_clip));
    app.select_clip(beat_clip, beat, false);
    frame(&mut app, &ctx, vec![]);
    let step = app.beat_ui.steps[&(row_id, 0)].center();
    let before = app.session.project.clone();
    super::instrument_catalog::click(&mut app, &ctx, step, false);
    frame(&mut app, &ctx, vec![]);
    assert_eq!(app.view_mode, ViewMode::Timeline);
    assert!(app.dirty);
    assert_ne!(app.session.project, before);
    assert_eq!(app.selected_clip, Some(beat_clip));
}

#[test]
fn panel_menu_clicks_share_catalog_exclusivity_and_toolbar_state() {
    let (mut app, _) = fixture();
    let ctx = context();
    frame(&mut app, &ctx, vec![]);
    app.set_view_mode(ViewMode::Instrument, &ctx);
    assert!(app.view_panel_selected(ViewPanel::Components));
    assert!(!app.view_panel_selected(ViewPanel::EffectsCatalog));
    let output = menu_frame(&mut app, &ctx, vec![]);
    let point = label(&output, "Effects Catalog");
    menu_frame(
        &mut app,
        &ctx,
        vec![egui::Event::PointerMoved(point), button(point, true)],
    );
    menu_frame(&mut app, &ctx, vec![button(point, false)]);
    assert!(app.view_panel_selected(ViewPanel::EffectsCatalog));
    assert!(!app.view_panel_selected(ViewPanel::Components));
    app.set_view_mode(ViewMode::Mixer, &ctx);
    let before = app.session.project.clone();
    let output = menu_frame(&mut app, &ctx, vec![]);
    let point = label(&output, "Returns");
    menu_frame(
        &mut app,
        &ctx,
        vec![egui::Event::PointerMoved(point), button(point, true)],
    );
    menu_frame(&mut app, &ctx, vec![button(point, false)]);
    assert!(!app.mixer_returns_visible);
    assert_eq!(app.session.project, before);
    assert!(!app.dirty);
}

#[test]
fn panel_items_have_outer_dividers_between_mixer_and_fullscreen() {
    let (mut app, _) = fixture();
    let ctx = context();
    menu_frame(&mut app, &ctx, vec![]);
    let output = menu_frame(&mut app, &ctx, vec![]);
    let mixer = label(&output, "Mixer");
    let first = label(&output, ViewPanel::EffectsCatalog.label());
    let last = label(&output, ViewPanel::ALL.last().unwrap().label());
    let fullscreen = label(&output, "Enter Full Screen");
    assert!(!output.shapes.iter().any(|item| {
        matches!(&item.shape, egui::Shape::Text(text) if text.galley.text() == "Tracks")
    }));
    let dividers: Vec<_> = output
        .shapes
        .iter()
        .filter_map(|shape| match &shape.shape {
            egui::Shape::LineSegment { points, .. }
                if points[0].y == points[1].y && (points[1].x - points[0].x).abs() > 100.0 =>
            {
                Some(points[0].y)
            }
            _ => None,
        })
        .collect();
    assert_eq!(dividers.len(), 2);
    assert!(mixer.y < dividers[0] && dividers[0] < first.y);
    assert!(last.y < dividers[1] && dividers[1] < fullscreen.y);
    let mut previous = mixer.y;
    for panel in ViewPanel::ALL
        .into_iter()
        .filter(|p| *p != ViewPanel::Tracks)
    {
        let point = label(&output, panel.label());
        assert!(point.y > previous);
        previous = point.y;
    }
    let point = fullscreen;
    menu_frame(
        &mut app,
        &ctx,
        vec![egui::Event::PointerMoved(point), button(point, true)],
    );
    let output = menu_frame(&mut app, &ctx, vec![button(point, false)]);
    assert!(
        output.viewport_output[&egui::ViewportId::ROOT]
            .commands
            .iter()
            .any(|command| matches!(command, egui::ViewportCommand::Fullscreen(true)))
    );
}

#[test]
fn layer_tabs_reorder_and_receive_effects_on_release() {
    let mut app = DawUi::default();
    let track = app.session.project.add_midi_track().unwrap();
    let instrument = app.session.project.tracks[0].instrument.as_mut().unwrap();
    instrument.layers[0].collapsed = true;
    let effect = daw_core::EffectInstance::drive();
    let effect_id = effect.id;
    instrument.layers[0].effects.push(effect);
    let second = daw_core::InstrumentLayerSettings {
        collapsed: true,
        name: "Layer 2".into(),
        ..Default::default()
    };
    let [first_id, second_id] = [instrument.layers[0].id, second.id];
    instrument.layers.push(second);
    let ctx = context();
    app.select_track(track, false);
    app.set_view_mode(ViewMode::Instrument, &ctx);
    app.set_instrument_subview(crate::instrument_workspace::InstrumentSubview::Layer, &ctx);
    frame(&mut app, &ctx, vec![]);
    let first = app.instrument_catalog_bounds.layer_tabs[&first_id].center();
    let second = app.instrument_catalog_bounds.layer_tabs[&second_id];
    let end = second.right_center() - Vec2::X * 2.0;
    let drag = |app: &mut DawUi, start, end| {
        let before = app.session.project.clone();
        frame(
            app,
            &ctx,
            vec![egui::Event::PointerMoved(start), button(start, true)],
        );
        frame(app, &ctx, vec![egui::Event::PointerMoved(end)]);
        assert_eq!(app.session.project, before);
        frame(app, &ctx, vec![button(end, false)]);
        frame(app, &ctx, vec![]);
    };
    drag(&mut app, first, end);
    let layers = &app
        .session
        .project
        .instrument_settings(track)
        .unwrap()
        .layers;
    assert_eq!([layers[0].id, layers[1].id], [second_id, first_id]);
    let start = unit_slot_point(app.instrument_ui.effect_slots[0].2);
    let tab = app.instrument_catalog_bounds.layer_tabs[&second_id].center();
    drag(&mut app, start, tab);
    let layers = &app
        .session
        .project
        .instrument_settings(track)
        .unwrap()
        .layers;
    assert_eq!(layers[0].effects[0].id, effect_id);
    assert!(layers[1].effects.is_empty());
    assert_eq!(app.instrument_ui.layer_page, Some(second_id));
    assert!(app.session.project.tracks[0].effects.is_empty());
}

#[test]
fn layer_tab_context_menu_edits_the_clicked_layer_and_duplicate_shortcut_targets_track() {
    let mut app = DawUi::default();
    let track = app.session.project.add_midi_track().unwrap();
    let instrument = app.session.project.tracks[0].instrument.as_mut().unwrap();
    let first = instrument.layers[0].id;
    let layer = daw_core::InstrumentLayerSettings {
        name: "Layer 2".into(),
        ..Default::default()
    };
    let second = layer.id;
    instrument.layers.push(layer);
    let ctx = context();
    ctx.set_os(egui::os::OperatingSystem::Mac);
    app.select_track(track, false);
    app.set_view_mode(ViewMode::Instrument, &ctx);
    frame(&mut app, &ctx, vec![]);
    let size = Vec2::new(1280.0, 800.0);
    for action in ["Mute", "Solo", "Duplicate", "Delete"] {
        let point = app.instrument_catalog_bounds.layer_tabs[&second].center();
        let before = app.session.project.clone();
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
        let shapes = frame_shapes(&mut app, &ctx, vec![], size);
        let label = |name| {
            shapes
                .iter()
                .find_map(|shape| match &shape.shape {
                    egui::Shape::Text(text) if text.galley.text() == name => {
                        Some(text.pos + text.galley.size() * 0.5)
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("Missing {name}"))
        };
        assert_eq!(app.session.project, before);
        let positions = ["Duplicate", "Mute", "Solo", "Delete"].map(label);
        assert!(positions.windows(2).all(|pair| pair[0].y < pair[1].y));
        super::instrument_catalog::click(&mut app, &ctx, label(action), false);
        let layers = &app
            .session
            .project
            .instrument_settings(track)
            .unwrap()
            .layers;
        assert_eq!(
            layers[0],
            before.instrument_settings(track).unwrap().layers[0]
        );
        match action {
            "Mute" => assert!(layers[1].muted),
            "Solo" => assert!(layers[1].soloed),
            "Duplicate" => {
                assert_eq!(layers.len(), 3);
                assert_ne!(layers[2].id, second);
                assert!(layers[2].muted && layers[2].soloed);
                assert_eq!(app.instrument_ui.layer_page, Some(layers[2].id));
            }
            "Delete" => assert!(layers.iter().all(|layer| layer.id != second)),
            _ => unreachable!(),
        }
    }
    let point = app.instrument_catalog_bounds.layer_tabs[&first].center();
    super::instrument_catalog::click(&mut app, &ctx, point, false);
    let modifiers = egui::Modifiers {
        command: true,
        mac_cmd: true,
        ..Default::default()
    };
    for repeat in [false, true] {
        frame(
            &mut app,
            &ctx,
            vec![
                egui::Event::ModifiersChanged(modifiers),
                egui::Event::Key {
                    key: egui::Key::D,
                    physical_key: None,
                    pressed: true,
                    repeat,
                    modifiers,
                },
            ],
        );
        assert_eq!(app.session.project.tracks.len(), 2);
        let layers = &app
            .session
            .project
            .instrument_settings(track)
            .unwrap()
            .layers;
        assert_eq!(layers.len(), 2);
    }
}

#[test]
fn instrument_tab_groups_match_toolbar_spacing_and_round_outer_corners() {
    let mut app = DawUi::default();
    let track = app.session.project.add_midi_track().unwrap();
    let ctx = context();
    app.select_track(track, false);
    app.set_view_mode(ViewMode::Instrument, &ctx);
    let size = Vec2::new(1280.0, 800.0);
    let layer = app
        .session
        .project
        .instrument_settings(track)
        .unwrap()
        .layers[0]
        .id;
    for count in [1, 2] {
        if count == 2 {
            app.session.project.tracks[0]
                .instrument
                .as_mut()
                .unwrap()
                .layers
                .push(daw_core::InstrumentLayerSettings::default());
        }
        let shapes = frame_shapes(&mut app, &ctx, vec![], size);
        let plus = app.instrument_catalog_bounds.layer_add_tab;
        let last = app
            .session
            .project
            .instrument_settings(track)
            .unwrap()
            .layers
            .last()
            .unwrap()
            .id;
        let last = app.instrument_catalog_bounds.layer_tabs[&last];
        assert_eq!(plus.left() - last.right(), crate::rows::GROUP_DIVIDER_WIDTH);
        let lfos = app.instrument_catalog_bounds.subviews[0];
        let column = app.instrument_catalog_bounds.track_column;
        let tab = app.instrument_catalog_bounds.layer_tabs[&layer];
        let all = app.instrument_catalog_bounds.all_tab;
        let (accent_fill, accent_text) = theme::accent_button_colors(&ctx);
        let gap = lfos.left() - plus.right();
        assert_eq!(gap, f32::from(theme::TOOLBAR_PADDING));
        assert_eq!(gap, all.left() - column.right());
        assert_eq!(tab.left() - all.right(), crate::rows::GROUP_DIVIDER_WIDTH);
        assert_eq!(gap, tab.top() - column.top());
        for (label, bounds) in [("All", all), ("1", tab)] {
            assert!(
                shapes
                    .iter()
                    .any(|item| matches!(&item.shape, egui::Shape::Text(text)
                        if text.galley.text() == label && bounds.contains(text.pos)))
            );
        }
        assert!(
            shapes
                .iter()
                .any(|item| matches!(&item.shape, egui::Shape::Text(text)
            if text.galley.text() == "All" && all.contains(text.pos)
                && text.override_text_color.unwrap_or(text.fallback_color) == accent_text))
        );
        assert!(
            shapes
                .iter()
                .any(|item| matches!(&item.shape, egui::Shape::Rect(shape)
            if shape.rect == all && shape.fill == accent_fill
                && [shape.corner_radius.nw, shape.corner_radius.ne,
                    shape.corner_radius.sw, shape.corner_radius.se] == [5, 0, 5, 0]))
        );
        assert!(
            shapes
                .iter()
                .any(|item| matches!(&item.shape, egui::Shape::Rect(shape)
            if shape.rect == plus && shape.fill != egui::Color32::TRANSPARENT
                && [shape.corner_radius.nw, shape.corner_radius.ne,
                    shape.corner_radius.sw, shape.corner_radius.se] == [0, 5, 0, 5]))
        );
        assert!(
            shapes.iter().any(|item| {
                matches!(&item.shape, egui::Shape::Rect(shape)
                if shape.rect == tab
                    && shape.fill != accent_fill
                    && [shape.corner_radius.nw, shape.corner_radius.ne,
                        shape.corner_radius.sw, shape.corner_radius.se] == [0, 0, 0, 0])
            }),
            "{count} layer tabs"
        );
    }
}

#[test]
fn overflowing_layers_scroll_without_moving_add_or_modulation_tabs() {
    let mut app = DawUi::default();
    let track = app.session.project.add_midi_track().unwrap();
    let layers = &mut app.session.project.tracks[0]
        .instrument
        .as_mut()
        .unwrap()
        .layers;
    let first = layers[0].id;
    layers.extend((2..=24).map(|index| daw_core::InstrumentLayerSettings {
        name: format!("Instrument layer {index}"),
        ..Default::default()
    }));
    let last = layers.last().unwrap().id;
    let ctx = context();
    let size = Vec2::new(900.0, 600.0);
    ctx.data_mut(|data| data.insert_temp(egui::Id::new("test-frame-size"), size));
    app.select_track(track, false);
    app.set_view_mode(ViewMode::Instrument, &ctx);
    frame(&mut app, &ctx, vec![]);

    let before = app.instrument_catalog_bounds.layer_tabs[&first];
    let providers = app.instrument_catalog_bounds.subviews;
    let plus = app.instrument_catalog_bounds.layer_add_tab;
    assert!(app.instrument_catalog_bounds.layer_tabs[&last].left() > plus.left());
    assert_eq!(
        providers[0].left() - plus.right(),
        f32::from(theme::TOOLBAR_PADDING)
    );
    assert!(providers[1].right() < size.x - timeline_toolbar::WIDTH);
    for tab in [plus, providers[1]] {
        frame(
            &mut app,
            &ctx,
            trackpad_scroll(tab.center(), Vec2::new(-150.0, 0.0)),
        );
        frame(&mut app, &ctx, vec![]);
        assert_eq!(app.instrument_catalog_bounds.layer_tabs[&first], before);
    }

    frame(
        &mut app,
        &ctx,
        trackpad_scroll(before.center(), Vec2::new(-4000.0, 0.0)),
    );
    frame(&mut app, &ctx, vec![]);
    assert!(app.instrument_catalog_bounds.layer_tabs[&first].right() < before.left());
    assert_eq!(app.instrument_catalog_bounds.subviews, providers);
    assert_eq!(app.instrument_catalog_bounds.layer_add_tab, plus);
    let last = app.instrument_catalog_bounds.layer_tabs[&last];
    assert!((plus.left() - last.right() - rows::GROUP_DIVIDER_WIDTH).abs() < 1.0);

    app.toggle_view_panel(ViewPanel::TrackMixer, &ctx);
    frame(&mut app, &ctx, vec![]);
    assert!(app.instrument_track_mixer_visible);
    assert_eq!(app.instrument_catalog_bounds.subviews, providers);
    assert_eq!(app.instrument_catalog_bounds.layer_add_tab, plus);

    for (tab, subview) in providers.into_iter().zip([
        crate::instrument_workspace::InstrumentSubview::Lfos,
        crate::instrument_workspace::InstrumentSubview::Envelopes,
    ]) {
        super::instrument_catalog::click(&mut app, &ctx, tab.center(), false);
        assert_eq!(app.instrument_subview, subview);
    }
    assert!(!app.dirty);
    super::instrument_catalog::click(&mut app, &ctx, plus.center(), false);
    let layers = &app
        .session
        .project
        .instrument_settings(track)
        .unwrap()
        .layers;
    assert_eq!(layers.len(), 25);
    assert_eq!(
        app.instrument_ui.layer_page,
        layers.last().map(|layer| layer.id)
    );
}

#[test]
fn instrument_track_headers_share_timeline_height_and_disable_horizontal_controls() {
    let mut app = DawUi::default();
    let audio = app.session.project.add_track().unwrap();
    let midi = app.session.project.add_midi_track().unwrap();
    let ctx = context();
    app.select_track(audio, false);
    app.set_view_mode(ViewMode::Instrument, &ctx);
    frame(&mut app, &ctx, vec![]);
    let click = |app: &mut DawUi, point| super::instrument_catalog::click(app, &ctx, point, false);
    let midi_header = app.lane_bounds[&midi];
    assert!(
        app.instrument_catalog_bounds
            .track_column
            .contains_rect(midi_header)
    );
    click(&mut app, midi_header.left_top() + Vec2::new(65.0, 19.0));
    assert_eq!(
        app.effects_target(),
        Some(daw_core::EffectChainTarget::Track(midi))
    );
    assert_eq!(app.instrument_ui.track, Some(midi));

    let zoom = app.zoom;
    let zoom_point = app.midi_editor.zoom_bounds.right_center() - Vec2::X * 2.0;
    click(&mut app, zoom_point);
    assert_eq!(app.zoom, zoom);
    let compact = app.track_rows_bounds.center();
    click(&mut app, compact);
    let compact_height = app.lane_bounds[&midi].height();
    app.set_view_mode(ViewMode::Timeline, &ctx);
    frame(&mut app, &ctx, vec![]);
    assert_eq!(app.lane_bounds[&midi].height(), compact_height);
    let slider = app.track_size_bounds.right_center() - Vec2::X * 2.0;
    click(&mut app, slider);
    let expanded_height = app.lane_bounds[&midi].height();
    assert!(expanded_height > compact_height);
    app.set_view_mode(ViewMode::Instrument, &ctx);
    frame(&mut app, &ctx, vec![]);
    assert_eq!(app.lane_bounds[&midi].height(), expanded_height);
    assert!(!app.dirty);
}

#[test]
fn instrument_has_one_tracks_panel_with_a_divider_below_its_buttons() {
    let mut app = DawUi::default();
    let track = app.session.project.add_midi_track().unwrap();
    let ctx = context();
    app.select_track(track, false);
    app.set_view_mode(ViewMode::Instrument, &ctx);
    let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
    assert_eq!(app.track_browser.bounds.toggle, Rect::NOTHING);
    assert!(!app.view_panel_enabled(ViewPanel::Tracks, &ctx));
    assert!(!app.tracks_panel_visible());
    let column = app.instrument_catalog_bounds.track_column;
    let border = theme::palette(&ctx).border;
    let y = column.top() + toolbars::HEIGHT - 0.5;
    assert_eq!(
        shapes
            .iter()
            .filter(
                |item| matches!(&item.shape, egui::Shape::LineSegment { points, stroke }
            if stroke.color == border && points[0] == Pos2::new(column.left(), y)
                && points[1] == Pos2::new(column.right(), y))
            )
            .count(),
        1
    );
    assert!(column.contains_rect(app.lane_bounds[&track]));
    assert!(app.instrument_catalog_bounds.toggle.is_positive());
    assert!(app.effects_bounds.library_toggle.is_positive());
}

#[test]
fn track_scroll_follows_both_views_and_is_saved_from_instrument() {
    let mut app = DawUi::default();
    let first = app.session.project.add_track().unwrap();
    for _ in 0..19 {
        app.session.project.add_track().unwrap();
    }
    let ctx = context();
    frame(&mut app, &ctx, vec![]);
    let timeline_top = app.lane_bounds[&first].top();
    let timeline_pointer = app.lane_bounds[&first].left_center() - Vec2::new(100.0, 0.0);
    frame(
        &mut app,
        &ctx,
        trackpad_scroll(timeline_pointer, Vec2::new(0.0, -150.0)),
    );
    let offset = app.track_scroll_offset;
    assert!(offset > 0.0);

    app.set_view_mode(ViewMode::Instrument, &ctx);
    frame(&mut app, &ctx, vec![]);
    let column = app.instrument_catalog_bounds.track_column;
    let instrument_top = column.top() + toolbars::HEIGHT;
    assert_eq!(app.track_scroll_offset, offset);
    assert!((app.lane_bounds[&first].top() - (instrument_top - offset)).abs() < 1.0);

    frame(
        &mut app,
        &ctx,
        trackpad_scroll(column.center(), Vec2::new(0.0, -120.0)),
    );
    let updated = app.track_scroll_offset;
    assert!(updated > offset);
    assert_eq!(
        app.current_project_display().vertical_scroll_points,
        updated
    );

    app.set_view_mode(ViewMode::Mixer, &ctx);
    frame(&mut app, &ctx, vec![]);
    app.set_view_mode(ViewMode::Timeline, &ctx);
    frame(&mut app, &ctx, vec![]);
    assert_eq!(app.track_scroll_offset, updated);
    assert!((app.lane_bounds[&first].top() - (timeline_top - updated)).abs() < 1.0);
    assert!(!app.dirty);
}

#[test]
fn instrument_paints_the_expanded_beat_gutter_and_empty_tab_divider() {
    let mut app = DawUi::default();
    let beat = app.session.project.add_beat_track().unwrap();
    let ctx = context();
    for (index, name) in ["Kick", "Snare"].into_iter().enumerate() {
        app.session
            .project
            .edit(Edit::Beat {
                track_id: beat,
                edit: daw_core::BeatEdit::Add {
                    subtrack: Box::new(daw_core::BeatSubtrack::new(name.into())),
                    index,
                },
            })
            .unwrap();
    }
    app.session
        .project
        .edit(Edit::SetGroupCollapsed {
            track_id: beat,
            collapsed: false,
        })
        .unwrap();
    app.select_track(beat, false);
    app.set_view_mode(ViewMode::Instrument, &ctx);
    let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
    let header = app.lane_bounds[&beat];
    let last = app
        .session
        .project
        .beat(beat)
        .unwrap()
        .subtracks
        .last()
        .unwrap();
    let child = app.timeline_beats.rows[&last.id].1;
    let gutter = Rect::from_min_max(
        Pos2::new(header.left(), header.bottom()),
        Pos2::new(child.left(), child.bottom()),
    );
    let color = theme::clip_colors(app.session.project.tracks[0].color, None).body;
    assert!(shapes.iter().any(|item| {
        matches!(&item.shape, egui::Shape::Rect(rect) if rect.rect == gutter && rect.fill == color)
    }));

    let column = app.instrument_catalog_bounds.track_column;
    let y = column.top() + toolbars::HEIGHT - 0.5;
    let border = theme::palette(&ctx).border;
    assert_eq!(
        shapes
            .iter()
            .filter(
                |item| matches!(&item.shape, egui::Shape::LineSegment { points, stroke }
                if stroke.color == border && points[0] == Pos2::new(column.right(), y)
                    && points[1].y == y && points[1].x > column.right() + 100.0)
            )
            .count(),
        1
    );
    let padding = f32::from(theme::TOOLBAR_PADDING);
    let expected = Pos2::new(column.right(), y + 0.5) + Vec2::splat(padding);
    assert!(shapes.iter().any(|item| {
        matches!(&item.shape, egui::Shape::Text(text)
            if text.galley.text() == "Select an instrument track"
                && text.pos.distance(expected) < 1.0)
    }));
}
