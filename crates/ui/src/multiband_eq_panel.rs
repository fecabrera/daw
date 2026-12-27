//! Variable-band EQ controls use the common unit shell, knobs, footers and routing strips.
use crate::{
    meters,
    modulation_panel::{self, Source, Target},
    panels, theme,
};
use daw_core::{Id, ModulationParameter as P, MultibandEqSettings};
use egui::{Rect, Ui, Vec2};

#[cfg(test)]
use daw_unit_ui::multiband_eq::CONTROL_SIZE;

pub(super) struct Bounds {
    #[cfg(test)]
    pub output_meter: Rect,
    pub solo_changed: bool,
    pub header: Rect,
    pub power: Rect,
    pub bands: Vec<Rect>,
    pub knobs: Vec<[Rect; 4]>,
    pub band_power: Vec<Rect>,
    pub band_solo: Vec<Rect>,
    pub meters: Vec<Rect>,
    pub add: Rect,
    pub output: Rect,
    pub graph: daw_unit_ui::eq_graph::Bounds,
}

#[cfg(test)]
pub(super) fn show(
    ui: &mut Ui,
    settings: &mut MultibandEqSettings,
    dimensions: (bool, f32),
    sources: &[Source],
    live: impl Fn(Option<Id>) -> Option<daw_engine::ModulationSnapshot>,
    levels: impl Fn(Id) -> f32,
    level: meters::OutputLevel<'_>,
) -> (Bounds, egui::Response) {
    show_audition(
        ui,
        settings,
        dimensions,
        sources,
        live,
        |id| levels(id).into(),
        level,
        (Id::nil(), &mut Default::default()),
        None,
    )
}
#[allow(clippy::too_many_arguments)]
pub(super) fn show_audition<'a>(
    ui: &mut Ui,
    settings: &mut MultibandEqSettings,
    dimensions: (bool, f32),
    sources: &[Source],
    live: impl Fn(Option<Id>) -> Option<daw_engine::ModulationSnapshot>,
    levels: impl Fn(Id) -> meters::OutputLevel<'a>,
    level: meters::OutputLevel<'a>,
    audition: (Id, &mut std::collections::HashSet<(Id, Id)>),
    spectrum: Option<daw_unit_core::SpectrumReading>,
) -> (Bounds, egui::Response) {
    let (effect, solos) = audition;
    let ids: Vec<_> = settings.bands.iter().map(|b| b.id).collect();
    let mut selected: Vec<_> = ids
        .iter()
        .map(|id| solos.contains(&(effect, *id)))
        .collect();
    let (compact, height) = dimensions;
    let mut bounds = Bounds {
        #[cfg(test)]
        output_meter: Rect::NOTHING,
        solo_changed: false,
        header: Rect::NOTHING,
        power: Rect::NOTHING,
        bands: Vec::new(),
        knobs: Vec::new(),
        band_power: Vec::new(),
        band_solo: Vec::new(),
        meters: Vec::new(),
        add: Rect::NOTHING,
        output: Rect::NOTHING,
        graph: Default::default(),
    };
    let mut enabled = settings.enabled;
    let mut collapsed = settings.collapsed;
    let result = panels::PanelStyle {
        margin: 0,
        ..Default::default()
    }
    .unit_in_lane(
        ui,
        ("Multiband EQ", compact),
        height,
        &mut enabled,
        &mut collapsed,
        |ui| {
            body(
                ui,
                settings,
                compact,
                sources,
                &live,
                &levels,
                &mut bounds,
                &mut selected,
                spectrum.as_ref(),
            );
            if !compact {
                let rail = meters::effect_output_level(
                    ui,
                    bounds.output,
                    panels::PanelStyle::default().margin,
                    level,
                    settings.enabled,
                );
                #[cfg(test)]
                {
                    bounds.output_meter = rail;
                }
                #[cfg(not(test))]
                let _ = rail;
            }
        },
    );
    for (id, selected) in ids.into_iter().zip(selected) {
        bounds.solo_changed |= if selected && enabled {
            solos.insert((effect, id))
        } else {
            solos.remove(&(effect, id))
        };
    }
    if !enabled {
        solos.retain(|(e, _)| *e != effect);
    }
    settings.enabled = enabled;
    settings.collapsed = collapsed;
    modulation_panel::toggle(
        ui,
        &result,
        settings.collapsed,
        &mut settings.modulation_open,
    );
    bounds.header = result.header.rect;
    bounds.power = result.power.rect;
    (bounds, result.header)
}
#[allow(clippy::too_many_arguments)]
fn body<'a>(
    ui: &mut Ui,
    settings: &mut MultibandEqSettings,
    compact: bool,
    sources: &[Source],
    live: &impl Fn(Option<Id>) -> Option<daw_engine::ModulationSnapshot>,
    levels: &impl Fn(Id) -> meters::OutputLevel<'a>,
    bounds: &mut Bounds,
    selected: &mut [bool],
    spectrum: Option<&daw_unit_core::SpectrumReading>,
) {
    let body_height = crate::envelope_panel::body_height(compact);
    let effective: Vec<_> = settings
        .bands
        .iter()
        .map(|b| live(Some(b.id)).map(|v| [v[0], v[1], v[2]]))
        .collect();
    let markers: Vec<_> = settings
        .bands
        .iter()
        .map(|band| {
            let routes: Vec<_> = settings
                .modulations
                .iter()
                .copied()
                .filter(|r| r.target == Some(band.id))
                .collect();
            let bases = [band.gain_db, band.frequency_hz, band.q];
            std::array::from_fn(|i| {
                modulation_panel::marker(
                    &routes,
                    sources,
                    P::EQ_BAND[i],
                    bases[i],
                    settings.enabled && band.enabled,
                    None,
                    [live(Some(band.id)).map(|v| v[i]), None],
                )
            })
        })
        .collect();
    let band_levels: Vec<_> = settings.bands.iter().map(|b| levels(b.id)).collect();
    let output_marker = modulation_panel::marker(
        &settings.modulations,
        sources,
        P::Level,
        settings.output_gain_db,
        settings.enabled,
        None,
        [live(None).map(|v| v[0]), None],
    );
    let mut remove = Vec::new();
    let mut add = false;
    let owner = ui.make_persistent_id("eq-band-order");
    let reordering = crate::strip_reorder::active(ui, owner);
    let original = settings.bands.clone();
    let mut slots = Vec::new();
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(0.0, f32::from(theme::TOOLBAR_PADDING));
        let mut shared = ui
            .add_enabled_ui(!reordering, |ui| {
                daw_unit_ui::multiband_eq::show(
                    ui,
                    settings,
                    (compact, body_height),
                    daw_unit_ui::multiband_eq::Controls {
                        graph: daw_unit_ui::eq_graph::Input {
                            live_edits: false,
                            spectrum,
                            sample_rate_hz: spectrum.map_or(48_000, |s| s.sample_rate_hz),
                            effective: &effective,
                            output_gain_db: live(None).map(|v| v[0]),
                            response: daw_equalizer::band_response,
                        },
                        solos: selected,
                        add_enabled: true,
                        markers: &markers,
                        levels: &band_levels,
                        output_marker: output_marker.as_ref(),
                        output_level: None,
                    },
                )
            })
            .inner;
        for (index, (band, response)) in original.iter().zip(&shared.band_responses).enumerate() {
            // Click-only Power can pass drag sensing to its parent, as in Oscillator.
            let control_press = ui
                .input(|i| {
                    if i.pointer.any_down() {
                        i.pointer.press_origin()
                    } else {
                        i.pointer.hover_pos()
                    }
                })
                .is_some_and(|p| {
                    shared.meters.get(index).is_some_and(|r| r.contains(p))
                        || shared.solo[index].contains(p)
                        || shared.power[index].contains(p)
                        || shared.knobs[index].iter().any(|r| r.contains(p))
                });
            if !control_press {
                crate::strip_reorder::arm_bands(ui, owner, response, band.id, &original);
            }
            slots.push((band.id, response.rect));
        }
        remove.append(&mut shared.graph.remove);
        if let Some(index) = shared.remove {
            remove.push(settings.bands[index].id);
        }
        if let Some(button) = shared.add {
            bounds.add = button.rect;
            add = button.clicked();
        }
        bounds.band_power = shared.power;
        bounds.band_solo = shared.solo;
        bounds.meters = shared.meters;
        bounds.bands = shared.bands;
        bounds.knobs = shared.knobs;
        bounds.output = shared.output;
        bounds.graph = shared.graph;
        if settings.modulation_open {
            let targets = modulation_targets(settings);
            modulation_panel::targeted_body(
                ui,
                &mut settings.modulations,
                sources,
                &targets,
                daw_unit_core::ModulationScope::Shared,
                compact,
            );
        }
    });
    if let (Some((_, first)), Some((_, last))) = (slots.first(), slots.last()) {
        crate::strip_reorder::finish_bands(
            ui,
            owner,
            &mut settings.bands,
            &slots,
            first.union(*last).intersect(ui.clip_rect()),
        );
    }
    if !remove.is_empty() {
        settings.remove_bands(&remove);
    }
    if add {
        settings.bands.push(Default::default());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::panels::UNIT_STRIP_WIDTH;
    fn frame(
        ctx: &egui::Context,
        s: &mut MultibandEqSettings,
        events: Vec<egui::Event>,
        compact: bool,
    ) -> Bounds {
        let mut result = None;
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(
                    egui::Pos2::ZERO,
                    Vec2::new(1200.0, 600.0),
                )),
                events,
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    result = Some(
                        show(
                            ui,
                            s,
                            (compact, panels::unit_height(compact)),
                            &[],
                            |_| None,
                            |_| 0.0,
                            0.0.into(),
                        )
                        .0,
                    );
                });
            },
        );
        output.textures_delta.clear();
        result.unwrap()
    }
    #[test]
    fn band_labels_share_the_response_and_output_footer_baseline() {
        for theme in [egui::Theme::Dark, egui::Theme::Light] {
            let ctx = egui::Context::default();
            crate::theme::configure(&ctx);
            crate::fonts::configure(&ctx);
            ctx.set_theme(theme);
            let mut settings = MultibandEqSettings::default();
            settings
                .bands
                .extend([Default::default(), Default::default()]);
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(
                        egui::Pos2::ZERO,
                        Vec2::new(1200.0, 600.0),
                    )),
                    ..Default::default()
                },
                |ui| {
                    show(
                        ui,
                        &mut settings,
                        (false, panels::unit_height(false)),
                        &[],
                        |_| None,
                        |_| 0.0,
                        0.0.into(),
                    );
                },
            );
            output.textures_delta.clear();
            let center = |label| {
                output
                    .shapes
                    .iter()
                    .find_map(|shape| match &shape.shape {
                        egui::Shape::Text(text) if text.galley.text() == label => {
                            Some(text.pos.y + text.galley.size().y * 0.5)
                        }
                        _ => None,
                    })
                    .unwrap_or_else(|| panic!("Missing footer: {label}"))
            };
            let baseline = center("Out");
            for label in ["Response", "B1", "B2", "B3"] {
                assert!(
                    (center(label) - baseline).abs() <= 0.5,
                    "{theme:?}: {label} is not aligned with Out"
                );
            }
        }
    }

    #[test]
    fn graph_band_and_output_strips_have_the_same_standard_height() {
        for theme in [egui::Theme::Dark, egui::Theme::Light] {
            let ctx = egui::Context::default();
            crate::theme::configure(&ctx);
            crate::fonts::configure(&ctx);
            ctx.set_theme(theme);
            let mut settings = MultibandEqSettings::default();
            for compact in [false, true] {
                let bounds = frame(&ctx, &mut settings, vec![], compact);
                for strip in bounds.bands.iter().chain(std::iter::once(&bounds.output)) {
                    assert_eq!(bounds.graph.section.top(), strip.top());
                    assert_eq!(bounds.graph.section.bottom(), strip.bottom());
                }
                assert_eq!(
                    bounds.graph.section.width(),
                    daw_unit_ui::spectrum_graph::WIDTH
                );
                assert!(bounds.graph.section.right() <= bounds.bands[0].left());
                assert!(bounds.graph.plot.is_positive());
                assert_eq!(bounds.graph.nodes.is_empty(), compact);
                assert_eq!(
                    bounds.header.height(),
                    panels::unit_height(compact) - 2.0 * panels::UNIT_VERTICAL_MARGIN
                );
            }
        }
    }
    fn click(ctx: &egui::Context, s: &mut MultibandEqSettings, point: egui::Pos2) {
        for pressed in [true, false] {
            frame(
                ctx,
                s,
                vec![
                    egui::Event::PointerMoved(point),
                    egui::Event::PointerButton {
                        pos: point,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: Default::default(),
                    },
                ],
                false,
            );
        }
    }
    #[test]
    fn multiband_controls_fit_standard_lane_and_add_bands_with_new_ids() {
        for compact in [false, true] {
            let ctx = egui::Context::default();
            theme::configure(&ctx);
            crate::fonts::configure(&ctx);
            let mut s = MultibandEqSettings::default();
            let b = frame(&ctx, &mut s, vec![], compact);
            assert_eq!(b.bands.len(), 1);
            assert_eq!(b.bands[0].width(), UNIT_STRIP_WIDTH);
            if !compact {
                assert!(b.knobs[0].windows(2).all(|r| r[0].bottom() <= r[1].top()));
            }
            assert_eq!(b.output.width(), UNIT_STRIP_WIDTH);
            assert!((b.bands[0].bottom() - b.output.bottom()).abs() < 0.1);
            assert!(b.bands[0].right() <= b.add.left());
            assert!(b.add.right() <= b.output.left());
            assert_eq!(
                b.add.width(),
                icons::COMPACT_BUTTON_SIZE + 2.0 * f32::from(panels::PanelStyle::default().margin)
            );
            assert!((b.add.height() - b.bands[0].height()).abs() < 0.1);
            assert!(
                b.output.bottom() <= panels::unit_height(compact) + 10.0,
                "{:?}",
                b.output
            );
            if !compact {
                for (index, rect) in b.knobs[0].into_iter().enumerate() {
                    assert!(b.bands[0].contains_rect(rect));
                    assert_eq!(
                        rect.width(),
                        if index == 0 {
                            UNIT_STRIP_WIDTH - 2.0 * f32::from(panels::PanelStyle::default().margin)
                        } else {
                            CONTROL_SIZE
                        }
                    );
                    assert!((rect.center().x - b.bands[0].center().x).abs() < 0.1);
                }
                let id = s.bands[0].id;
                click(&ctx, &mut s, b.band_power[0].center());
                assert!(!s.bands[0].enabled);
                click(&ctx, &mut s, b.add.center());
                assert_eq!(s.bands.len(), 2);
                assert_ne!(s.bands[1].id, id);
            }
        }
    }
}

#[cfg(test)]
mod meter_tests {
    use super::*;
    #[test]
    fn every_expanded_band_uses_the_shared_rail_without_moving_controls_and_unit_off_masks_stale_values()
     {
        for compact in [false, true] {
            for enabled in [false, true] {
                let ctx = egui::Context::default();
                theme::configure(&ctx);
                crate::fonts::configure(&ctx);
                let mut s = MultibandEqSettings {
                    enabled,
                    ..Default::default()
                };
                s.bands.push(Default::default());
                s.bands[1].enabled = false;
                let mut bounds = None;
                let mut output = ctx.run_ui(Default::default(), |ui| {
                    egui::CentralPanel::default().show(ui, |ui| {
                        bounds = Some(
                            show(
                                ui,
                                &mut s,
                                (compact, panels::unit_height(compact)),
                                &[],
                                |_| None,
                                |_| 2.0,
                                0.0.into(),
                            )
                            .0,
                        );
                    });
                });
                let bounds = bounds.unwrap();
                assert_eq!(bounds.meters.len(), if compact { 0 } else { 2 });
                for (i, rail) in bounds.meters.iter().enumerate() {
                    assert_eq!(rail.height(), 4.0);
                    assert_eq!(
                        *rail,
                        crate::meters::unit_monitor_rail(
                            bounds.bands[i],
                            panels::PanelStyle::default().margin
                        )
                    );
                    assert!(rail.bottom() < bounds.knobs[i][0].top());
                    let expected = if !enabled {
                        theme::palette(&ctx).input
                    } else if i == 1 {
                        theme::palette(&ctx).secondary
                    } else {
                        theme::palette(&ctx).error
                    };
                    assert!(output.shapes.iter().any(|shape|matches!(&shape.shape,egui::Shape::Rect(rect) if rect.rect==*rail && rect.fill==expected)));
                }
                output.textures_delta.clear();
            }
        }
    }
}

#[cfg(test)]
use crate::icons;

pub(super) fn modulation_targets(settings: &MultibandEqSettings) -> Vec<Target> {
    let mut targets: Vec<_> = settings
        .bands
        .iter()
        .enumerate()
        .flat_map(|(i, b)| {
            P::EQ_BAND.map(|parameter| {
                Target::strip(
                    parameter,
                    b.id,
                    i,
                    format!("Band {}", i + 1),
                    parameter.label(),
                )
            })
        })
        .collect();
    targets.push(Target::flat(P::Level, None, "Output · Gain"));
    targets
}
