//! Oscillator controls with staged edits for host settings and history.
use super::*;
use daw_core::OscillatorUnison;
use daw_unit_core::MAX_OSCILLATOR_GLIDE_TIME_MS;

pub(super) fn glide_time(ui: &mut egui::Ui, millis: &mut u16) -> egui::Response {
    let format = |value| {
        if value == 0.0 {
            "Off".into()
        } else {
            format!("{value:.0} ms")
        }
    };
    let mut value = f32::from(*millis);
    let spec = knobs::KnobSpec::new(
        "Oscillator glide time",
        0.0..=f32::from(MAX_OSCILLATOR_GLIDE_TIME_MS),
        0.0,
        1.0,
    )
    .stepped(1.0)
    .format(format)
    .value_label(format);
    let (response, _) = rows::staged_input(ui, "glide-time", &mut value, |ui, draft| {
        ui.add(knobs::Knob::new(draft, spec))
    });
    *millis = value as u16;
    response
}

/// Single-strip input footprint, centered over a standard knob column.
pub(super) fn input_bounds(rect: Rect) -> Rect {
    let width =
        daw_unit_ui::layout::UNIT_STRIP_WIDTH - 2.0 * f32::from(daw_unit_ui::layout::PANEL_MARGIN);
    Rect::from_center_size(rect.center(), Vec2::new(width, rect.height()))
}

pub(super) fn unison(
    ui: &mut egui::Ui,
    settings: &mut daw_core::OscillatorSettings,
) -> (egui::Response, (OscillatorUnison, f32)) {
    let (rect, row_response) =
        ui.allocate_exact_size(Vec2::splat(knobs::CHOICE_SIZE), egui::Sense::hover());
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(input_bounds(rect).expand2(Vec2::new(rows::GROUP_DIVIDER_WIDTH * 0.5, 0.0)))
            .layout(egui::Layout::top_down(egui::Align::Center)),
    );
    let ui = &mut child;
    let before = (settings.unison, settings.detune_cents);
    let mut preview = before;
    let input = daw_unit_ui::rows::selector_row(ui, "Unison", |ui| {
        let group = rows::input_group(ui, |ui| {
            rows::input_group_edge(ui, false);
            // The joined fields share their outer frame; keep space at the divider.
            ui.spacing_mut().button_padding.x = 2.0;
            ui.spacing_mut().interact_size.x = 30.0;
            ui.style_mut().drag_value_text_style = egui::TextStyle::Small;
            let font = fonts::numeric(egui::TextStyle::Small.resolve(ui.style()).size);
            ui.style_mut()
                .text_styles
                .insert(egui::TextStyle::Small, font);
            let mut voices = settings.unison.voices();
            let (count, voices_preview) =
                rows::staged_input(ui, "unison-voices", &mut voices, |ui, value| {
                    ui.add_sized(
                        [40.0, ui.spacing().interact_size.y],
                        egui::DragValue::new(value)
                            .range(1..=OscillatorUnison::ALL.len())
                            .speed(0.2)
                            .update_while_editing(false),
                    )
                });
            settings.unison = OscillatorUnison::ALL[voices - 1];
            rows::input_group_edge(ui, true);
            let (detune, detune_preview) = ui
                .add_enabled_ui(voices > 1, |ui| {
                    rows::staged_input(ui, "detune", &mut settings.detune_cents, |ui, value| {
                        ui.add_sized(
                            [30.0, ui.spacing().interact_size.y],
                            egui::DragValue::new(value)
                                .range(0.0..=100.0)
                                .speed(0.1)
                                .max_decimals(1)
                                .update_while_editing(false),
                        )
                    })
                })
                .inner;
            preview = (OscillatorUnison::ALL[voices_preview - 1], detune_preview);
            count.widget_info(|| {
                let mut info = egui::WidgetInfo::drag_value(count.enabled(), voices_preview as f64);
                info.label = Some("Unison voices".into());
                info
            });
            detune.widget_info(|| {
                let mut info =
                    egui::WidgetInfo::drag_value(detune.enabled(), f64::from(detune_preview));
                info.label = Some("Unison detune".into());
                info
            });
            (count, detune)
        });
        rows::group_separator(ui, group.response.rect, group.inner.1.rect.left());
        group.response | group.inner.0 | group.inner.1
    });
    let mut response = row_response | input;
    if before != (settings.unison, settings.detune_cents) {
        response.mark_changed();
    }
    (response, preview)
}
