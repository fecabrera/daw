//! Shared EQ graph. DAW hosts stage transient plans; native editors publish bounded host gestures.
use crate::{drag::AxisLock, layout, rows, spectrum_graph, spectrum_graph::Presentation, theme};
use daw_unit_core::{
    FrequencyResponse, ModulationTargetId, MultibandEqBand, MultibandEqSettings, SpectrumReading,
};
use egui::{Pos2, Rect, Response, Sense, Stroke, Ui, Vec2};
pub const WIDTH: f32 = crate::spectrum_graph::WIDTH;
const POINTS: usize = 160;
#[derive(Clone, Copy)]
pub struct Input<'a> {
    /// Native editors publish normal host parameter gestures while dragging.
    pub live_edits: bool,
    pub spectrum: Option<&'a SpectrumReading>,
    pub sample_rate_hz: u32,
    pub effective: &'a [Option<[f32; 3]>],
    pub output_gain_db: Option<f32>,
    pub response: fn(&MultibandEqBand, u32) -> FrequencyResponse,
}
#[derive(Clone)]
struct Drag {
    bands: Vec<MultibandEqBand>,
    enabled: bool,
    id: daw_unit_core::ModulationTargetId,
    preview: MultibandEqBand,
    anchor: MultibandEqBand,
    last: Pos2,
    direction: AxisLock,
    offset: [f64; 2],
    q: bool,
    frame: u64,
}
#[derive(Clone)]
struct Marquee {
    origin: Pos2,
    previous: Vec<ModulationTargetId>,
    toggle: bool,
    active: bool,
    frame: u64,
}

impl Marquee {
    fn selection(&self, hits: Vec<ModulationTargetId>) -> Vec<ModulationTargetId> {
        if !self.toggle {
            return hits;
        }
        let previous: std::collections::HashSet<_> = self.previous.iter().copied().collect();
        let enclosed: std::collections::HashSet<_> = hits.iter().copied().collect();
        self.previous
            .iter()
            .copied()
            .filter(|id| !enclosed.contains(id))
            .chain(hits.into_iter().filter(|id| !previous.contains(id)))
            .collect()
    }
}

pub struct Bounds {
    pub section: Rect,
    pub plot: Rect,
    pub nodes: Vec<Rect>,
    pub selected: Option<daw_unit_core::ModulationTargetId>,
    pub selected_handles: Vec<daw_unit_core::ModulationTargetId>,
    pub remove: Vec<daw_unit_core::ModulationTargetId>,
    /// Held draft for hosts that stage transient audio plans.
    pub preview: Option<MultibandEqBand>,
    /// Band identity, shared Gain/Frequency/Q index, and gesture response.
    pub edits: Vec<(daw_unit_core::ModulationTargetId, usize, Response)>,
}
impl Default for Bounds {
    fn default() -> Self {
        Self {
            section: Rect::NOTHING,
            plot: Rect::NOTHING,
            nodes: Vec::new(),
            selected: None,
            selected_handles: Vec::new(),
            remove: Vec::new(),
            preview: None,
            edits: Vec::new(),
        }
    }
}
fn x(rect: Rect, hz: f32) -> f32 {
    rect.left() + rect.width() * (hz.clamp(20.0, 20_000.0) / 20.0).log10() / 3.0
}
fn y(rect: Rect, db: f32) -> f32 {
    rect.center().y - rect.height() * db.clamp(-24.0, 24.0) / 48.0
}
fn node_radius(index: usize) -> f32 {
    5.5_f32.max((index + 1).to_string().len() as f32 * 2.5 + 1.5)
}
fn point(rect: Rect, b: &MultibandEqBand) -> Pos2 {
    egui::pos2(
        x(rect, b.frequency_hz),
        y(rect, if b.mode.uses_gain() { b.gain_db } else { 0.0 }),
    )
}
pub fn show(
    ui: &mut Ui,
    s: &mut MultibandEqSettings,
    dimensions: (Presentation, f32),
    input: Input<'_>,
) -> Bounds {
    show_inner(ui, s, dimensions, input, None)
}
type FixedResponse = fn(&daw_unit_core::EqSettings, u32) -> [Vec<f32>; 3];
pub struct FixedInput<'a> {
    pub live_edits: bool,
    pub spectrum: Option<&'a SpectrumReading>,
    pub response: FixedResponse,
    pub effective: Option<[f32; 7]>,
}
/// Fixed shelves reuse graph gestures, with Mid limited to Gain.
pub fn show_equalizer(
    ui: &mut Ui,
    settings: &mut daw_unit_core::EqSettings,
    dimensions: (Presentation, f32),
    input: FixedInput<'_>,
) -> Bounds {
    let mut mapped = fixed_view(settings);
    let original = settings.clone();
    let bounds = show_inner(
        ui,
        &mut mapped,
        dimensions,
        Input {
            live_edits: input.live_edits,
            spectrum: input.spectrum,
            sample_rate_hz: input.spectrum.map_or(48_000, |s| s.sample_rate_hz),
            effective: &[],
            output_gain_db: None,
            response: |_, r| FrequencyResponse::unity(r),
        },
        Some((&original, input.response, input.effective)),
    );
    for (i, b) in mapped.bands.iter().enumerate() {
        apply_fixed_parameters(&mut settings.bands[i], i, b);
    }
    bounds
}
pub(crate) fn apply_fixed_parameters(
    band: &mut daw_unit_core::EqBandSettings,
    index: usize,
    preview: &MultibandEqBand,
) {
    band.gain_db = preview.gain_db;
    if index != 1 {
        band.frequency_hz = preview.frequency_hz;
        band.q = preview.q;
    }
}
fn fixed_view(s: &daw_unit_core::EqSettings) -> MultibandEqSettings {
    MultibandEqSettings {
        enabled: s.enabled,
        bands: s
            .bands
            .iter()
            .enumerate()
            .map(|(i, b)| MultibandEqBand {
                id: daw_unit_core::ModulationTargetId::from_u128(i as u128 + 1),
                enabled: b.enabled,
                mode: [
                    daw_unit_core::EqBandMode::LowShelf,
                    daw_unit_core::EqBandMode::Bell,
                    daw_unit_core::EqBandMode::HighShelf,
                ][i],
                frequency_hz: if i == 1 {
                    (s.bands[0].frequency_hz * s.bands[2].frequency_hz).sqrt()
                } else {
                    b.frequency_hz
                },
                gain_db: b.gain_db,
                q: b.q,
            })
            .collect(),
        ..Default::default()
    }
}
type FixedState<'a> = (
    &'a daw_unit_core::EqSettings,
    FixedResponse,
    Option<[f32; 7]>,
);
fn show_inner(
    ui: &mut Ui,
    s: &mut MultibandEqSettings,
    dimensions: (Presentation, f32),
    input: Input<'_>,
    fixed: Option<FixedState<'_>>,
) -> Bounds {
    let (presentation, height) = dimensions;
    let compact = presentation == Presentation::Compact;
    let id = ui.make_persistent_id("eq-graph-drag");
    let selection = ui.make_persistent_id("eq-graph-selection");
    let marquee_id = id.with("marquee");
    let spectrum_id = ui.make_persistent_id("eq-spectrum-display");
    let frame = ui.ctx().cumulative_frame_nr();
    let mut drag = ui.data_mut(|d| d.get_temp::<Drag>(id));
    let mut marquee = ui.data(|d| d.get_temp::<Marquee>(marquee_id));
    if presentation != Presentation::Expanded
        || crate::drag::cancelled(ui)
        || marquee
            .as_ref()
            .is_some_and(|m| crate::drag::skipped_frame(m.frame, frame))
    {
        marquee = None;
        ui.data_mut(|d| d.remove::<Marquee>(marquee_id));
    }
    let external_change = drag.as_ref().is_some_and(|d| {
        let expected = if input.live_edits {
            Some(&d.preview)
        } else {
            d.bands.iter().find(|b| b.id == d.id)
        };
        !s.bands
            .iter()
            .map(|b| b.id)
            .eq(d.bands.iter().map(|b| b.id))
            || s.bands.iter().find(|b| b.id == d.id) != expected
            || d.enabled != s.enabled
    });
    let cancelled = presentation != Presentation::Expanded
        || crate::drag::cancelled(ui)
        || drag
            .as_ref()
            .is_some_and(|d| crate::drag::skipped_frame(d.frame, frame));
    if external_change || cancelled {
        if input.live_edits
            && !external_change
            && let Some(d) = &drag
            && let Some(original) = d.bands.iter().find(|b| b.id == d.id)
            && let Some(b) = s.bands.iter_mut().find(|b| b.id == d.id)
        {
            *b = original.clone();
        }
        drag = None;
    }
    if presentation == Presentation::Hidden {
        crate::eq_spectrum::clear(ui, spectrum_id);
        ui.data_mut(|d| d.remove::<Drag>(id));
        return Bounds::default();
    }
    let mut selected = ui.data(|d| {
        d.get_temp::<Vec<daw_unit_core::ModulationTargetId>>(selection)
            .unwrap_or_default()
    });
    selected.retain(|id| s.bands.iter().any(|band| band.id == *id));
    let multiselect = fixed.is_none() && !input.live_edits;
    let mut bounds = Bounds::default();
    let mut power_change = None;
    let strip = layout::unit_strip_with_width(ui, height, WIDTH, egui::UiBuilder::new(), |ui| {
        let chart = spectrum_graph::chart(ui, height, compact);
        let plot = spectrum_graph::axes(
            ui,
            chart,
            (-24.0, 24.0),
            &[-24.0, -12.0, 0.0, 12.0, 24.0],
            compact,
        );
        bounds.plot = plot;
        let palette = theme::palette(ui.ctx());
        let accent = theme::accent(ui.ctx());
        let painter = ui.painter_at(chart);
        let font = egui::FontId::proportional(9.0);
        let p = ui.painter_at(plot);
        crate::spectrum_graph::paint(ui, spectrum_id, plot, input.spectrum, s.enabled);
        if !compact {
            let popup_open = multiselect && egui::Popup::is_any_open(ui.ctx());
            let graph_focus = multiselect
                .then(|| ui.interact(plot, id.with("keyboard"), Sense::focusable_noninteractive()));
            let mut handle_focused = false;
            for (i, b) in s.bands.iter().enumerate() {
                let node = point(
                    plot,
                    drag.as_ref()
                        .filter(|d| d.id == b.id)
                        .map_or(b, |d| &d.preview),
                );
                let rect = Rect::from_center_size(node, Vec2::splat((node_radius(i) + 3.0) * 2.0));
                bounds.nodes.push(rect);
                let shown = drag
                    .as_ref()
                    .filter(|d| d.id == b.id)
                    .map_or(b, |d| &d.preview);
                let gain = if shown.mode.uses_gain() {
                    format!(" · Gain: {:+.1} dB", shown.gain_db)
                } else {
                    String::new()
                };
                let label = if fixed.is_some() {
                    ["Low", "Mid", "High"][i].to_owned()
                } else {
                    format!("Band {}", i + 1)
                };
                let description = if fixed.is_some() && i == 1 {
                    format!("{label} · Gain: {:+.1} dB", shown.gain_db)
                } else {
                    format!(
                        "{label} · Frequency: {}{gain} · Q: {:.2}",
                        crate::knobs::format_frequency(shown.frequency_hz),
                        shown.q
                    )
                };
                let response = ui
                    .interact(
                        rect,
                        ui.id().with(("eq-point", b.id)),
                        Sense::click_and_drag(),
                    )
                    .on_hover_cursor(egui::CursorIcon::Grab)
                    .on_hover_text(&description);
                response.widget_info(|| {
                    egui::WidgetInfo::labeled(
                        egui::WidgetType::DragValue,
                        response.enabled(),
                        &description,
                    )
                });
                let primary_drag = response.drag_started_by(egui::PointerButton::Primary);
                if multiselect {
                    let popup = egui::Popup::default_response_id(&response);
                    if response.enabled()
                        && drag.is_none()
                        && marquee.is_none()
                        && ui.input(|i| i.focused)
                    {
                        let mut power = b.enabled;
                        let mut remove = false;
                        crate::menus::ContextMenu::new(&response).show(|ui| {
                            crate::menus::band_power_action(ui, &mut power, "Enable", "Disable");
                            crate::menus::separator(ui);
                            crate::menus::band_remove_action(ui, &mut remove, true, "Remove");
                        });
                        if power != b.enabled || remove {
                            let targets = if selected.contains(&b.id) {
                                selected.clone()
                            } else {
                                vec![b.id]
                            };
                            if remove {
                                bounds.remove = targets;
                            } else {
                                power_change = Some((targets, power));
                            }
                        }
                    } else {
                        egui::Popup::close_id(ui.ctx(), popup);
                    }
                }
                let primary_click = response.clicked();
                if primary_click || primary_drag {
                    if multiselect {
                        response.request_focus();
                    }
                    let shift = ui.input(|i| {
                        if primary_click {
                            for event in i.events.iter().rev() {
                                if let egui::Event::PointerButton {
                                    button: egui::PointerButton::Primary,
                                    pressed: false,
                                    modifiers,
                                    ..
                                } = event
                                {
                                    return modifiers.shift;
                                }
                            }
                        }
                        i.modifiers.shift
                    });
                    if multiselect && shift {
                        let previous = selected.iter().position(|id| *id == b.id);
                        if let Some(index) = previous {
                            selected.remove(index);
                        }
                        if primary_drag || previous.is_none() {
                            selected.push(b.id);
                        }
                    } else {
                        selected.clear();
                        selected.push(b.id);
                    }
                }
                handle_focused |= response.has_focus();
                if primary_drag && drag.is_none() && ui.is_enabled() && ui.input(|i| i.focused) {
                    let last = ui.input(|i| i.pointer.press_origin()).unwrap_or(node);
                    drag = Some(Drag {
                        bands: s.bands.clone(),
                        enabled: s.enabled,
                        id: b.id,
                        preview: b.clone(),
                        anchor: b.clone(),
                        last,
                        direction: AxisLock::new(last, true),
                        offset: [0.0; 2],
                        q: ui.input(|i| i.modifiers.command),
                        frame,
                    });
                }
                if let Some(d) = &mut drag
                    && d.id == b.id
                {
                    let frequency_available = fixed.is_none() || i != 1;
                    let q = ui.input(|i| i.modifiers.command);
                    if q != d.q {
                        // Start the new mode at the current draft, without applying
                        // the previous mode's displacement to another parameter.
                        d.anchor = d.preview.clone();
                        d.offset = [0.0; 2];
                        d.q = q;
                        d.direction = AxisLock::new(d.last, true);
                    }
                    if let Some(pointer) = ui.input(|i| i.pointer.interact_pos()) {
                        let delta = if !d.q && frequency_available && b.mode.uses_gain() {
                            d.direction.delta(pointer)
                        } else {
                            pointer - d.last
                        } * ui.input(|i| if i.modifiers.shift { 0.1 } else { 1.0 });
                        d.last = pointer;
                        d.offset[0] += f64::from(delta.x);
                        d.offset[1] += f64::from(delta.y);
                        for value in &mut d.offset {
                            if value.abs() < 1e-6 {
                                *value = 0.0;
                            }
                        }
                        let original = &d.anchor;
                        if d.q && frequency_available {
                            d.preview.q = (f64::from(original.q)
                                * 100_f64.powf(
                                    d.offset[0] / f64::from(plot.width())
                                        - d.offset[1] / f64::from(plot.height()),
                                ))
                            .clamp(0.1, 10.0) as f32;
                        } else if !d.q {
                            if frequency_available {
                                d.preview.frequency_hz = (f64::from(original.frequency_hz)
                                    * 1000_f64.powf(d.offset[0] / f64::from(plot.width())))
                                .clamp(20.0, 20_000.0)
                                    as f32;
                            }
                            if d.preview.mode.uses_gain() {
                                d.preview.gain_db = (f64::from(original.gain_db)
                                    - 48.0 * d.offset[1] / f64::from(plot.height()))
                                .clamp(-24.0, 24.0)
                                    as f32;
                            }
                        }
                    }
                    d.frame = frame;
                    if input.live_edits || !ui.input(|i| i.pointer.primary_down()) {
                        for (parameter, before, after) in [
                            (1, b.frequency_hz, d.preview.frequency_hz),
                            (0, b.gain_db, d.preview.gain_db),
                            (2, b.q, d.preview.q),
                        ] {
                            // Keep any opened host gestures active across mode
                            // switches. Otherwise a delayed host snapshot can replace
                            // the previous mode's values and cancel this drag.
                            if before != after || input.live_edits {
                                let mut r = response.clone();
                                if before != after {
                                    r.mark_changed();
                                }
                                bounds.edits.push((b.id, parameter, r));
                            }
                        }
                    }
                }
            }
            if let Some(focus) = &graph_focus {
                let press = ui.input(|input| {
                    input.events.iter().find_map(|event| match event {
                        egui::Event::PointerButton {
                            pos,
                            button: egui::PointerButton::Primary,
                            pressed: true,
                            modifiers,
                        } => Some((*pos, modifiers.shift)),
                        _ => None,
                    })
                });
                if drag.is_none()
                    && !popup_open
                    && !crate::drag::cancelled(ui)
                    && !egui::Popup::is_any_open(ui.ctx())
                    && ui.rect_contains_pointer(plot)
                    && let Some((origin, toggle)) = press
                    && plot.contains(origin)
                    && !bounds.nodes.iter().any(|node| node.contains(origin))
                {
                    focus.request_focus();
                    marquee = Some(Marquee {
                        origin,
                        previous: selected.clone(),
                        toggle,
                        active: false,
                        frame,
                    });
                }
                if let Some(m) = &mut marquee {
                    m.frame = frame;
                    let down = ui.input(|i| i.pointer.primary_down());
                    if let Some(end) = ui.input(|i| i.pointer.interact_pos()) {
                        m.active |= crate::drag::crossed_threshold(ui, m.origin);
                        if m.active {
                            let rect = Rect::from_two_pos(m.origin, end);
                            let area =
                                Rect::from_min_size(rect.min, rect.size().max(Vec2::splat(1.0)))
                                    .intersect(plot);
                            selected = m.selection(
                                s.bands
                                    .iter()
                                    .zip(&bounds.nodes)
                                    .filter_map(|(band, node)| {
                                        area.contains(node.center()).then_some(band.id)
                                    })
                                    .collect(),
                            );
                            if down {
                                p.rect(
                                    area,
                                    0.0,
                                    accent.gamma_multiply(0.15),
                                    Stroke::new(1.0, accent),
                                    egui::StrokeKind::Inside,
                                );
                            }
                        } else if !down && !m.toggle {
                            selected.clear();
                        }
                    }
                    if !down {
                        marquee = None;
                    }
                }
            }
            if !popup_open
                && marquee.is_none()
                && drag.is_none()
                && ui.is_enabled()
                && ui.input(|i| i.pointer.primary_clicked() && (!multiselect || !i.modifiers.shift))
                && ui.input(|i| i.pointer.interact_pos()).is_some_and(|p| {
                    (!multiselect || !plot.contains(p))
                        && !bounds.nodes.iter().any(|r| r.contains(p))
                })
            {
                selected.clear();
            }
            if let Some(focus) = graph_focus
                && (handle_focused || focus.has_focus())
                && ui.input(|input| input.focused)
                && !egui::Popup::is_any_open(ui.ctx())
            {
                let delete = ui.input_mut(|input| {
                    let mut delete = false;
                    input.events.retain(|event| {
                        if let egui::Event::Key {
                            key: egui::Key::Delete | egui::Key::Backspace,
                            pressed: true,
                            modifiers,
                            repeat,
                            ..
                        } = event
                            && modifiers.is_none()
                        {
                            delete |= !repeat;
                            return false;
                        }
                        true
                    });
                    delete && !input.pointer.any_down()
                });
                if delete && ui.is_enabled() && drag.is_none() && marquee.is_none() {
                    bounds.remove.clone_from(&selected);
                    focus.request_focus();
                }
            }
        }
        let view: Vec<_> = s
            .bands
            .iter()
            .enumerate()
            .map(|(i, b)| {
                if let Some(d) = &drag
                    && d.id == b.id
                {
                    return d.preview.clone();
                }
                let mut b = b.clone();
                if let Some(Some([gain, hz, q])) = input.effective.get(i)
                    && [*gain, *hz, *q].iter().all(|v| v.is_finite())
                {
                    b.gain_db = *gain;
                    b.frequency_hz = *hz;
                    b.q = *q;
                }
                b
            })
            .collect();
        let mut combined = vec![
            if s.enabled {
                input.output_gain_db.unwrap_or(s.output_gain_db).max(-144.0)
            } else {
                0.0
            };
            POINTS
        ];
        let fixed_curves = fixed.map(|(base, response, effective)| {
            let mut base = base.clone();
            for (i, b) in view.iter().enumerate() {
                apply_fixed_parameters(&mut base.bands[i], i, b);
            }
            if drag.is_none()
                && let Some(v) = effective.filter(|v| v.iter().all(|x| x.is_finite()))
            {
                for (i, j) in [(0, 0), (2, 4)] {
                    base.bands[i].gain_db = v[j];
                    base.bands[i].frequency_hz = v[j + 1];
                    base.bands[i].q = v[j + 2];
                }
                base.bands[1].gain_db = v[3];
            }
            response(&base, input.sample_rate_hz)
        });
        for (i, b) in view.iter().enumerate() {
            let response = (input.response)(b, input.sample_rate_hz);
            let values: Vec<_> = fixed_curves
                .as_ref()
                .map(|curves| curves[i].clone())
                .unwrap_or_else(|| {
                    (0..POINTS)
                        .map(|j| response.db(20.0 * 1000_f32.powf(j as f32 / (POINTS - 1) as f32)))
                        .collect()
                });
            if s.enabled && (b.enabled || fixed.is_some()) {
                for (sum, value) in combined.iter_mut().zip(&values) {
                    *sum += value;
                }
            }
            let color = if selected.contains(&b.id) && s.enabled && b.enabled {
                accent.gamma_multiply(0.6)
            } else {
                palette.secondary.gamma_multiply(0.3)
            };
            let points = values
                .iter()
                .enumerate()
                .map(|(j, v)| {
                    egui::pos2(
                        plot.left() + plot.width() * j as f32 / (POINTS - 1) as f32,
                        y(plot, *v),
                    )
                })
                .collect();
            p.add(egui::Shape::line(points, Stroke::new(1.0, color)));
        }
        p.add(egui::Shape::line(
            combined
                .iter()
                .enumerate()
                .map(|(j, v)| {
                    egui::pos2(
                        plot.left() + plot.width() * j as f32 / (POINTS - 1) as f32,
                        y(plot, *v),
                    )
                })
                .collect(),
            Stroke::new(1.5, palette.secondary),
        ));
        if !compact {
            for (i, b) in view.iter().enumerate() {
                let base = drag
                    .as_ref()
                    .filter(|d| d.id == b.id)
                    .map_or(&s.bands[i], |d| &d.preview);
                let center = point(plot, base);
                let color = crate::spectrum_graph::band_handle(
                    ui,
                    &painter,
                    center,
                    node_radius(i),
                    selected.contains(&b.id),
                    s.enabled && b.enabled,
                );
                painter.text(
                    center,
                    egui::Align2::CENTER_CENTER,
                    (i + 1).to_string(),
                    egui::FontId::proportional(9.0),
                    color,
                );
            }
            if let Some(&selected) = selected.last()
                && let Some(base) = s.bands.iter().find(|b| b.id == selected)
            {
                let b = drag
                    .as_ref()
                    .filter(|d| d.id == selected)
                    .map_or(base, |d| &d.preview);
                let index = s.bands.iter().position(|v| v.id == selected).unwrap() + 1;
                let gain = if b.mode.uses_gain() {
                    format!(" · {:+.1} dB", b.gain_db)
                } else {
                    String::new()
                };
                painter.text(
                    chart.right_top() + Vec2::new(-2.0, 1.0),
                    egui::Align2::RIGHT_TOP,
                    if fixed.is_some() && index == 2 {
                        format!("Mid · {:+.1} dB", b.gain_db)
                    } else {
                        let label = if fixed.is_some() {
                            ["Low", "Mid", "High"][index - 1].to_owned()
                        } else {
                            format!("B{index}")
                        };
                        format!(
                            "{label} · {}{gain} · Q{:.2}",
                            crate::knobs::format_frequency(b.frequency_hz),
                            b.q
                        )
                    },
                    font.clone(),
                    palette.secondary,
                );
            }
        }
        if let Some(d) = &drag
            && ui.input(|i| i.pointer.primary_down())
        {
            bounds.preview = Some(d.preview.clone());
        }
        if let Some(d) = &drag
            && (input.live_edits || !ui.input(|i| i.pointer.primary_down()))
        {
            if let Some(b) = s.bands.iter_mut().find(|b| b.id == d.id) {
                b.frequency_hz = d.preview.frequency_hz;
                b.gain_db = d.preview.gain_db;
                b.q = d.preview.q;
            }
            if !ui.input(|i| i.pointer.primary_down()) {
                drag = None;
            }
        }
        // The normal item gap already separates the graph from its footer.
        if !compact {
            rows::unit_footer(ui, layout::COMPACT_BUTTON_SIZE, |ui| {
                rows::unit_label(ui, "Response")
            });
        }
    });
    bounds.section = strip.response.rect;
    if let Some((targets, enabled)) = power_change {
        s.set_bands_enabled(&targets, enabled);
    }
    bounds.selected = selected.last().copied();
    bounds.selected_handles.clone_from(&selected);
    ui.data_mut(|data| {
        if let Some(d) = drag {
            data.insert_temp(id, d);
        } else {
            data.remove::<Drag>(id);
        }
        if let Some(marquee) = marquee {
            selected = marquee.previous.clone();
            data.insert_temp(marquee_id, marquee);
        } else {
            data.remove::<Marquee>(marquee_id);
        }
        if selected.is_empty() {
            data.remove::<Vec<daw_unit_core::ModulationTargetId>>(selection);
        } else {
            data.insert_temp(selection, selected);
        }
    });
    bounds
}

#[cfg(test)]
mod tests {
    use super::*;
    fn frame(
        ctx: &egui::Context,
        s: &mut MultibandEqSettings,
        events: Vec<egui::Event>,
        focus: bool,
        visible: bool,
        command: bool,
    ) -> Bounds {
        let mut result = None;
        let mut events = events;
        events.insert(
            0,
            egui::Event::ModifiersChanged(egui::Modifiers {
                command,
                mac_cmd: command,
                ..Default::default()
            }),
        );
        let mut out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 400.0))),
                events,
                focused: focus,
                ..Default::default()
            },
            |ui| {
                result = Some(show(
                    ui,
                    s,
                    (
                        if visible {
                            Presentation::Expanded
                        } else {
                            Presentation::Hidden
                        },
                        layout::unit_control_height(),
                    ),
                    Input {
                        live_edits: false,
                        spectrum: None,
                        sample_rate_hz: 48000,
                        effective: &[],
                        output_gain_db: None,
                        response: |_, r| FrequencyResponse::unity(r),
                    },
                ));
            },
        );
        out.textures_delta.clear();
        result.unwrap()
    }
    fn button(p: Pos2, pressed: bool) -> egui::Event {
        egui::Event::PointerButton {
            pos: p,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        }
    }
    #[test]
    fn shift_click_toggles_multiband_handles_without_editing_the_bands() {
        let ctx = egui::Context::default();
        theme::configure(&ctx);
        crate::fonts::configure(&ctx);
        let mut settings = MultibandEqSettings::default();
        settings.bands.push(MultibandEqBand {
            frequency_hz: 3400.0,
            enabled: false,
            ..Default::default()
        });
        let before = settings.clone();
        let [first, second] = [settings.bands[0].id, settings.bands[1].id];
        let graph = frame(&ctx, &mut settings, vec![], true, true, false);
        let [left, right] = [graph.nodes[0].center(), graph.nodes[1].center()];
        let mut click = |point, shift| {
            let modifiers = egui::Modifiers {
                shift,
                ..Default::default()
            };
            let mut result = Bounds::default();
            for pressed in [true, false] {
                result = frame(
                    &ctx,
                    &mut settings,
                    vec![
                        egui::Event::ModifiersChanged(modifiers),
                        egui::Event::PointerMoved(point),
                        egui::Event::PointerButton {
                            pos: point,
                            button: egui::PointerButton::Primary,
                            pressed,
                            modifiers,
                        },
                    ],
                    true,
                    true,
                    false,
                );
            }
            result.selected_handles
        };

        assert_eq!(click(left, false), [first]);
        assert_eq!(click(right, true), [first, second]);
        assert_eq!(click(left, true), [second]);
        assert!(click(right, true).is_empty());
        assert_eq!(click(left, true), [first]);
        assert_eq!(click(right, true), [first, second]);
        assert_eq!(click(left, false), [first]);
        assert!(click(graph.plot.left_top() + Vec2::splat(12.0), false).is_empty());
        assert_eq!(settings, before);
    }

    #[test]
    fn marquee_replaces_or_toggles_handle_centers_without_editing_settings() {
        let ctx = egui::Context::default();
        theme::configure(&ctx);
        crate::fonts::configure(&ctx);
        let mut settings = MultibandEqSettings::default();
        settings.bands.push(MultibandEqBand {
            frequency_hz: 3400.0,
            enabled: false,
            ..Default::default()
        });
        let before = settings.clone();
        let [first, second] = [settings.bands[0].id, settings.bands[1].id];
        let graph = frame(&ctx, &mut settings, vec![], true, true, false);
        let start = graph.nodes[0].center() - Vec2::splat(14.0);
        let one = graph.nodes[0].center() + Vec2::splat(10.0);
        let both = graph.nodes[1].center() + Vec2::splat(14.0);
        let mut step =
            |events| frame(&ctx, &mut settings, events, true, true, false).selected_handles;

        step(vec![egui::Event::PointerMoved(both), button(both, true)]);
        assert_eq!(
            step(vec![egui::Event::PointerMoved(start)]),
            [first, second]
        );
        assert_eq!(step(vec![button(start, false)]), [first, second]);

        step(vec![
            egui::Event::PointerMoved(start),
            egui::Event::PointerButton {
                pos: start,
                pressed: true,
                button: egui::PointerButton::Primary,
                modifiers: egui::Modifiers {
                    shift: true,
                    ..Default::default()
                },
            },
        ]);
        assert_eq!(step(vec![egui::Event::PointerMoved(one)]), [second]);
        assert!(step(vec![egui::Event::PointerMoved(both)]).is_empty());
        assert_eq!(step(vec![egui::Event::PointerMoved(one)]), [second]);
        assert_eq!(step(vec![button(one, false)]), [second]);

        step(vec![egui::Event::PointerMoved(start), button(start, true)]);
        assert_eq!(step(vec![egui::Event::PointerMoved(one)]), [first]);
        assert_eq!(
            step(vec![egui::Event::Key {
                key: egui::Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Default::default(),
            }]),
            [second]
        );
        assert_eq!(step(vec![button(one, false)]), [second]);
        assert_eq!(settings, before);
    }

    #[test]
    fn empty_click_clears_selection_without_changing_parameters() {
        let ctx = egui::Context::default();
        theme::configure(&ctx);
        crate::fonts::configure(&ctx);
        let mut settings = MultibandEqSettings::default();
        let before = settings.clone();
        let bounds = frame(&ctx, &mut settings, vec![], true, true, false);
        let point = bounds.nodes[0].center();
        frame(
            &ctx,
            &mut settings,
            vec![egui::Event::PointerMoved(point), button(point, true)],
            true,
            true,
            false,
        );
        frame(
            &ctx,
            &mut settings,
            vec![button(point, false)],
            true,
            true,
            false,
        );
        assert_eq!(
            frame(&ctx, &mut settings, vec![], true, true, false).selected,
            Some(settings.bands[0].id)
        );
        // Selected handles use the accent; an empty click must remove that paint on this and subsequent frames.
        let empty = bounds.plot.left_top() + Vec2::splat(8.0);
        frame(
            &ctx,
            &mut settings,
            vec![egui::Event::PointerMoved(empty), button(empty, true)],
            true,
            true,
            false,
        );
        assert_eq!(
            frame(
                &ctx,
                &mut settings,
                vec![button(empty, false)],
                true,
                true,
                false
            )
            .selected,
            None
        );
        assert_eq!(
            frame(&ctx, &mut settings, vec![], true, true, false).selected,
            None
        );
        assert_eq!(settings, before);
    }

    #[test]
    fn eq_graph_drafts_commit_by_id_on_release_and_cancel_without_mutating_settings() {
        for cancel in ["release", "escape", "focus", "hidden", "external"] {
            let ctx = egui::Context::default();
            theme::configure(&ctx);
            crate::fonts::configure(&ctx);
            let mut s = MultibandEqSettings::default();
            let original = s.clone();
            let b = frame(&ctx, &mut s, vec![], true, true, false);
            assert_eq!(b.section.width(), WIDTH);
            assert!(b.section.contains_rect(b.plot));
            let start = b.nodes[0].center();
            let end = start + Vec2::new(25.0, -20.0);
            frame(
                &ctx,
                &mut s,
                vec![egui::Event::PointerMoved(start), button(start, true)],
                true,
                true,
                false,
            );
            let first = frame(
                &ctx,
                &mut s,
                vec![egui::Event::PointerMoved(start + Vec2::new(20.0, -5.0))],
                true,
                true,
                false,
            )
            .preview
            .unwrap();
            assert!(first.frequency_hz > original.bands[0].frequency_hz);
            assert_eq!(first.gain_db, original.bands[0].gain_db);
            let below_tolerance = frame(
                &ctx,
                &mut s,
                vec![egui::Event::PointerMoved(start + Vec2::new(22.0, -16.0))],
                true,
                true,
                false,
            )
            .preview
            .unwrap();
            assert_eq!(below_tolerance.gain_db, first.gain_db);
            assert!(below_tolerance.frequency_hz > first.frequency_hz);
            let switched = frame(
                &ctx,
                &mut s,
                vec![egui::Event::PointerMoved(end)],
                true,
                true,
                false,
            )
            .preview
            .unwrap();
            assert_eq!(switched.frequency_hz, below_tolerance.frequency_hz);
            assert!(switched.gain_db > below_tolerance.gain_db);
            assert_eq!(s, original);
            if cancel == "external" {
                s.bands[0].q = 2.0;
            }
            let expected = s.clone();
            let events = if cancel == "escape" {
                vec![egui::Event::Key {
                    key: egui::Key::Escape,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: Default::default(),
                }]
            } else {
                vec![]
            };
            frame(
                &ctx,
                &mut s,
                events,
                cancel != "focus",
                cancel != "hidden",
                false,
            );
            let b = frame(&ctx, &mut s, vec![button(end, false)], true, true, false);
            if cancel == "release" {
                assert_eq!(b.edits.len(), 2);
                assert!(s.bands[0].frequency_hz > original.bands[0].frequency_hz);
                assert!(s.bands[0].gain_db > 0.0);
                assert_eq!(s.bands[0].id, original.bands[0].id);
                assert!(s.valid());
            } else {
                assert_eq!(s, expected, "{cancel}");
                assert!(b.edits.is_empty());
            }
        }
    }
    #[test]
    fn eq_graph_switches_frequency_and_q_without_jumps_and_commits_or_cancels_together() {
        for cancel in [false, true] {
            for mode in [
                daw_unit_core::EqBandMode::Bell,
                daw_unit_core::EqBandMode::HighPass,
            ] {
                let ctx = egui::Context::default();
                theme::configure(&ctx);
                crate::fonts::configure(&ctx);
                let mut s = MultibandEqSettings::default();
                s.bands[0].mode = mode;
                let original = s.clone();
                let start = frame(&ctx, &mut s, vec![], true, true, false).nodes[0].center();
                frame(
                    &ctx,
                    &mut s,
                    vec![egui::Event::PointerMoved(start), button(start, true)],
                    true,
                    true,
                    false,
                );
                let first = start + Vec2::new(20.0, -10.0);
                let draft = frame(
                    &ctx,
                    &mut s,
                    vec![egui::Event::PointerMoved(first)],
                    true,
                    true,
                    false,
                )
                .preview
                .unwrap();
                assert!(draft.frequency_hz > original.bands[0].frequency_hz);
                assert_eq!(draft.q, original.bands[0].q);
                assert_eq!(
                    frame(&ctx, &mut s, vec![], true, true, true)
                        .preview
                        .unwrap(),
                    draft
                );
                let second = first + Vec2::new(10.0, -5.0);
                let q = frame(
                    &ctx,
                    &mut s,
                    vec![egui::Event::PointerMoved(second)],
                    true,
                    true,
                    true,
                )
                .preview
                .unwrap();
                assert!(q.q > draft.q);
                assert_eq!(q.frequency_hz, draft.frequency_hz);
                assert_eq!(q.gain_db, draft.gain_db);
                assert_eq!(
                    frame(&ctx, &mut s, vec![], true, true, false)
                        .preview
                        .unwrap(),
                    q
                );
                let end = second + Vec2::new(-8.0, 4.0);
                let final_draft = frame(
                    &ctx,
                    &mut s,
                    vec![egui::Event::PointerMoved(end)],
                    true,
                    true,
                    false,
                )
                .preview
                .unwrap();
                assert!(final_draft.frequency_hz < q.frequency_hz);
                assert_eq!(final_draft.q, q.q);
                if !mode.uses_gain() {
                    assert_eq!(final_draft.gain_db, original.bands[0].gain_db);
                }
                assert_eq!(s, original);
                if cancel {
                    frame(
                        &ctx,
                        &mut s,
                        vec![egui::Event::Key {
                            key: egui::Key::Escape,
                            physical_key: None,
                            pressed: true,
                            repeat: false,
                            modifiers: Default::default(),
                        }],
                        true,
                        true,
                        false,
                    );
                }
                let result = frame(&ctx, &mut s, vec![button(end, false)], true, true, true);
                if cancel {
                    assert_eq!(s, original);
                    assert!(result.edits.is_empty());
                } else {
                    assert_eq!(s.bands[0], final_draft);
                    assert!(result.edits.iter().any(|(_, p, _)| *p == 1));
                    assert!(result.edits.iter().any(|(_, p, _)| *p == 2));
                }
            }
        }
    }

    #[test]
    fn eq_graph_command_drag_changes_q_in_all_four_directions_without_frequency_or_gain() {
        for delta in [
            Vec2::new(20.0, 0.0),
            Vec2::new(0.0, -20.0),
            Vec2::new(-20.0, 0.0),
            Vec2::new(0.0, 20.0),
        ] {
            for mode in [
                daw_unit_core::EqBandMode::Bell,
                daw_unit_core::EqBandMode::HighPass,
            ] {
                let ctx = egui::Context::default();
                theme::configure(&ctx);
                crate::fonts::configure(&ctx);
                let mut s = MultibandEqSettings::default();
                s.bands[0].mode = mode;
                let original = s.clone();
                let start = frame(&ctx, &mut s, vec![], true, true, true).nodes[0].center();
                frame(
                    &ctx,
                    &mut s,
                    vec![egui::Event::PointerMoved(start), button(start, true)],
                    true,
                    true,
                    true,
                );
                let end = start + delta;
                frame(
                    &ctx,
                    &mut s,
                    vec![egui::Event::PointerMoved(end)],
                    true,
                    true,
                    true,
                );
                frame(&ctx, &mut s, vec![button(end, false)], true, true, true);
                assert_eq!(s.bands[0].frequency_hz, original.bands[0].frequency_hz);
                assert_eq!(s.bands[0].gain_db, original.bands[0].gain_db);
                assert_eq!(s.bands[0].q > original.bands[0].q, delta.x - delta.y > 0.0);
                assert!(s.valid());
            }
        }
    }
}

#[cfg(test)]
#[path = "eq_graph/readiness_tests.rs"]
mod readiness_tests;

#[cfg(test)]
#[path = "eq_graph/fixed_tests.rs"]
mod fixed_tests;
