pub use crate::icons::paint_dot_toggle;
mod amount;
#[cfg(test)]
mod amount_tests;
use crate::theme;
pub use amount::AmountMapping;
use egui::{Pos2, Rect, Response, Sense, Shape, Stroke, Ui, Vec2, Widget};
use std::{f32::consts::PI, ops::RangeInclusive};

pub const SIZE: f32 = 28.0;
pub const CHOICE_SIZE: f32 = 52.0;
const FACE_RADIUS: f32 = 10.0;
const OUTER_RADIUS: f32 = 13.0;
const RAIL_WIDTH: f32 = OUTER_RADIUS - FACE_RADIUS;
const RAIL_RADIUS: f32 = FACE_RADIUS + RAIL_WIDTH / 2.0;
const DETAIL_STROKE_WIDTH: f32 = 1.0;
/// Stroke bounds above the 28-point slot when the knob has an upright reference tick.
pub const CENTER_TICK_TOP_OVERFLOW: f32 = DETAIL_STROKE_WIDTH / 2.0;
/// Visible height from the upright reference tick to the bottom of the face outline.
pub const CENTERED_VISIBLE_HEIGHT: f32 = SIZE / 2.0 + FACE_RADIUS + DETAIL_STROKE_WIDTH;
const TOOLTIP_MIN_WIDTH: f32 = 120.0;
const TOOLTIP_COLUMN_GAP: f32 = 8.0;
const DIAGRAM_SIZE: Vec2 = Vec2::new(10.0, 6.0);

#[derive(Clone, Copy)]
enum ParameterScale {
    Custom {
        position: fn(f32) -> f32,
        value: fn(f32) -> f32,
        step: fn(f32, f32) -> f32,
    },
    Frequency(FrequencyScale),
}

#[derive(Clone, Copy)]
struct FrequencyScale {
    lower: f32,
    upper: f32,
    normalized: bool,
}

impl FrequencyScale {
    fn hertz(self, value: f32) -> f32 {
        if self.normalized {
            self.lower + value * (self.upper - self.lower)
        } else {
            value
        }
    }

    fn parameter_value(self, hertz: f32) -> f32 {
        if self.normalized {
            (hertz - self.lower) / (self.upper - self.lower)
        } else {
            hertz
        }
    }

    fn format(self, value: f32) -> String {
        let hertz = self.hertz(value);
        if self.lower < 20.0 {
            format!("{hertz:.2} Hz")
        } else {
            format_frequency(hertz)
        }
    }
}

impl ParameterScale {
    fn position(self, value: f32) -> f32 {
        match self {
            Self::Custom { position, .. } => position(value),
            Self::Frequency(scale) => {
                (scale.hertz(value) / scale.lower).ln() / (scale.upper / scale.lower).ln()
            }
        }
    }

    fn value(self, position: f32) -> f32 {
        match self {
            Self::Custom { value, .. } => value(position),
            Self::Frequency(scale) => {
                scale.parameter_value(scale.lower * (scale.upper / scale.lower).powf(position))
            }
        }
    }

    fn step(self, value: f32, direction: f32) -> f32 {
        match self {
            Self::Custom { step, .. } => step(value, direction),
            Self::Frequency(scale) => {
                scale.parameter_value(scale.hertz(value) * 2_f32.powf(direction / 24.0))
            }
        }
    }
}

const DEFAULT_FINE_DRAG_SENSITIVITY: f32 = 0.1;

/// A parameter supplies its scale and steps; the base knob owns all interaction and painting.
#[derive(Clone, Copy)]
pub struct KnobSpec {
    name: &'static str,
    display_scale: f32,
    min: f32,
    max: f32,
    reset: f32,
    keyboard_step: f32,
    fine_drag_sensitivity: f32,
    discrete_step: Option<f32>,
    reference_step: Option<f32>,
    reference_values: Option<&'static [f32]>,
    value_label: Option<fn(f32) -> String>,
    endpoint_labels: Option<[&'static str; 2]>,
    two_way_labels: Option<[&'static str; 2]>,
    three_way_labels: Option<[&'static str; 3]>,
    center: Option<f32>,
    scale: Option<ParameterScale>,
    amount_scale: Option<amount::AmountScale>,
    drive: bool,
    bipolar: bool,
    cyclic: bool,
    diagram: Option<fn(f32) -> Vec<Vec2>>,
    format: fn(f32) -> String,
}

impl KnobSpec {
    /// Use a finite increasing range, a reset inside it, and a positive keyboard step.
    pub fn new(
        name: &'static str,
        range: RangeInclusive<f32>,
        reset: f32,
        keyboard_step: f32,
    ) -> Self {
        Self {
            name,
            display_scale: 1.0,
            min: *range.start(),
            max: *range.end(),
            reset,
            keyboard_step,
            fine_drag_sensitivity: DEFAULT_FINE_DRAG_SENSITIVITY,
            discrete_step: None,
            reference_step: None,
            reference_values: None,
            value_label: None,
            endpoint_labels: None,
            two_way_labels: None,
            three_way_labels: None,
            center: None,
            scale: None,
            amount_scale: None,
            drive: false,
            bipolar: false,
            cyclic: false,
            diagram: None,
            format: |value| value.to_string(),
        }
    }

    /// The standard logarithmic frequency control for a parameter stored in hertz.
    pub fn frequency(name: &'static str, range: RangeInclusive<f32>, reset: f32) -> Self {
        let lower = *range.start();
        let upper = *range.end();
        let mut spec = Self::new(name, range, reset, 1.0);
        spec.scale = Some(ParameterScale::Frequency(FrequencyScale {
            lower,
            upper,
            normalized: false,
        }));
        spec
    }

    /// The same frequency control for a parameter stored as a linear 0–1 fraction.
    pub fn normalized_frequency(
        name: &'static str,
        range: RangeInclusive<f32>,
        reset: f32,
    ) -> Self {
        let mut spec = Self::new(name, 0.0..=1.0, reset, 1.0);
        spec.scale = Some(ParameterScale::Frequency(FrequencyScale {
            lower: *range.start(),
            upper: *range.end(),
            normalized: true,
        }));
        spec
    }

    /// The Auto-filter Q scale, from 0.1 to 10 with 24 key steps per doubling.
    pub fn resonance(name: &'static str) -> Self {
        fn format(value: f32) -> String {
            format!("Q {value:.2}")
        }

        Self::new(name, 0.1..=10.0, std::f32::consts::FRAC_1_SQRT_2, 1.0)
            .scale(
                |value| (value / 0.1).log10() / 2.0,
                |position| 0.1 * 100_f32.powf(position),
                |value, direction| value * 2_f32.powf(direction / 24.0),
            )
            .value_label(format)
            .format(format)
            .endpoint_labels("0.1", "10")
    }

    /// A drive parameter stored in dB, with a keyboard step in dB.
    /// A negative lower bound makes the drive bipolar around 0 dB.
    pub fn drive(name: &'static str, db: RangeInclusive<f32>, reset_db: f32, step_db: f32) -> Self {
        Self::drive_parameter(name, db, reset_db, step_db)
    }

    /// A drive parameter stored as a fraction of the positive dB limit.
    /// The reset is in saved units and the keyboard step is in dB.
    pub fn normalized_drive(
        name: &'static str,
        db: RangeInclusive<f32>,
        reset: f32,
        step_db: f32,
    ) -> Self {
        let full_scale = *db.end();
        Self::drive_parameter(
            name,
            *db.start() / full_scale..=1.0,
            reset,
            step_db / full_scale,
        )
    }

    /// Unitless drive intensity for processors without a dB drive parameter.
    pub fn drive_intensity(name: &'static str, reset: f32, step: f32) -> Self {
        Self::drive_parameter(name, 0.0..=1.0, reset, step)
    }

    fn drive_parameter(
        name: &'static str,
        range: RangeInclusive<f32>,
        reset: f32,
        step: f32,
    ) -> Self {
        let mut spec = Self::new(name, range, reset, step);
        spec.drive = true;
        if spec.min < 0.0 {
            spec = spec
                .centered(0.0)
                .bipolar()
                .endpoint_labels("−100%", "+100%");
        } else {
            spec = spec.endpoint_labels("0%", "100%");
        }
        spec
    }

    fn drive_label(self, value: f32) -> String {
        let fraction = match (self.bipolar, value < 0.0) {
            (true, true) => value / -self.min,
            (true, false) => value / self.max,
            (false, _) => (value - self.min) / (self.max - self.min),
        };
        let percent = (fraction * 1000.0).round() / 10.0;
        if percent == 0.0 {
            "0%".into()
        } else if self.bipolar && percent > 0.0 {
            format!("+{percent}%")
        } else {
            format!("{percent}%")
        }
    }

    fn arc_origin(self) -> f32 {
        if self.bipolar {
            self.normalized(if self.drive { 0.0 } else { self.reset })
        } else {
            0.0
        }
    }

    /// Scale the face, diagrams and labels while keeping the shared input behavior.
    pub fn display_scale(mut self, scale: f32) -> Self {
        assert!(scale.is_finite() && scale > 0.0);
        self.display_scale = scale;
        self
    }
    /// Put this value at twelve o'clock, with a linear scale on each side.
    pub fn centered(mut self, center: f32) -> Self {
        self.center = Some(center);
        self
    }
    /// Supply a nonlinear 0–1 scale and a keyboard step in parameter units.
    /// The shared knob still owns drag sensitivity, bounds, focus, and reset.
    pub fn scale(
        mut self,
        position: fn(f32) -> f32,
        value: fn(f32) -> f32,
        step: fn(f32, f32) -> f32,
    ) -> Self {
        self.scale = Some(ParameterScale::Custom {
            position,
            value,
            step,
        });
        self
    }
    /// Set Shift-drag sensitivity relative to normal dragging; other input stays unchanged.
    pub fn fine_drag_sensitivity(mut self, sensitivity: f32) -> Self {
        assert!(sensitivity.is_finite() && sensitivity > 0.0 && sensitivity <= 1.0);
        self.fine_drag_sensitivity = sensitivity;
        self
    }
    /// Quantize values while retaining fractional pointer movement during a drag.
    pub fn stepped(mut self, step: f32) -> Self {
        self.discrete_step = Some(step);
        self
    }
    /// Show reference marks at this interval without changing the parameter's input steps.
    pub fn reference_step(mut self, step: f32) -> Self {
        self.reference_step = Some(step);
        self
    }
    /// Mark specific values inside the range, independently of the parameter's input steps.
    /// These values take precedence over an evenly spaced reference interval.
    pub fn reference_values(mut self, values: &'static [f32]) -> Self {
        self.reference_values = Some(values);
        self
    }
    /// Retain a parameter-specific accessible name when reusing a scale.
    /// Override the reset value while retaining the common parameter mapping.
    pub fn reset_to(mut self, value: f32) -> Self {
        assert!(value.is_finite() && (self.min..=self.max).contains(&value));
        self.reset = value;
        self
    }
    pub fn named(mut self, name: &'static str) -> Self {
        self.name = name;
        self
    }
    /// Show the current value centered above the knob using a compact formatter.
    pub fn value_label(mut self, format: fn(f32) -> String) -> Self {
        self.value_label = Some(format);
        self
    }
    /// Label both range endpoints below their marks, independently of the current value.
    pub fn endpoint_labels(mut self, min: &'static str, max: &'static str) -> Self {
        self.endpoint_labels = Some([min, max]);
        self
    }
    /// Show a bounded two-position selector with upper-corner labels and a neutral arc.
    pub fn two_way_labels(mut self, min: &'static str, max: &'static str) -> Self {
        self.discrete_step = Some(self.max - self.min);
        self.cyclic = false;
        self.two_way_labels = Some([min, max]);
        self.three_way_labels = None;
        self
    }
    /// Three fixed positions over the same neutral upper arc as two-position modes.
    pub fn three_way_labels(
        mut self,
        min: &'static str,
        middle: &'static str,
        max: &'static str,
    ) -> Self {
        self.discrete_step = Some((self.max - self.min) / 2.0);
        self.cyclic = false;
        self.three_way_labels = Some([min, middle, max]);
        self.two_way_labels = None;
        self
    }
    fn mode_labels(&self) -> Option<&[&'static str]> {
        self.three_way_labels
            .as_ref()
            .map(|l| l.as_slice())
            .or_else(|| self.two_way_labels.as_ref().map(|l| l.as_slice()))
    }
    pub fn bipolar(mut self) -> Self {
        self.bipolar = true;
        self
    }
    /// Wrap a stepped range in both directions, including keyboard input.
    pub fn cyclic(mut self) -> Self {
        assert!(self.discrete_step.is_some(), "cyclic knobs require a step");
        self.cyclic = true;
        self
    }
    /// Draw normalized paths at the choice positions of a stepped range, instead of tick marks.
    pub fn diagrams(mut self, diagram: fn(f32) -> Vec<Vec2>) -> Self {
        self.diagram = Some(diagram);
        self
    }
    pub fn format(mut self, format: fn(f32) -> String) -> Self {
        self.format = format;
        self
    }

    fn normalized(self, value: f32) -> f32 {
        if let Some(scale) = self.amount_scale {
            return scale
                .position(value.clamp(self.min, self.max))
                .clamp(0.0, 1.0);
        }
        if let Some(scale) = self.scale {
            return scale.position(value).clamp(0.0, 1.0);
        }
        if self.cyclic {
            return ((value - self.min) / self.period()).rem_euclid(1.0);
        }
        match self.center {
            Some(center) if value <= center => 0.5 * (value - self.min) / (center - self.min),
            Some(center) => 0.5 + 0.5 * (value - center) / (self.max - center),
            None => (value - self.min) / (self.max - self.min),
        }
        .clamp(0.0, 1.0)
    }

    fn value(self, normalized: f32) -> f32 {
        if let Some(scale) = self.amount_scale {
            let value = scale.value(normalized.clamp(0.0, 1.0));
            return self
                .discrete_step
                .map_or(value, |step| (value / step).round() * step)
                .clamp(self.min, self.max);
        }
        if let Some(scale) = self.scale {
            return scale
                .value(normalized.clamp(0.0, 1.0))
                .clamp(self.min, self.max);
        }
        if self.cyclic {
            let step = self.discrete_step.unwrap();
            let value = (normalized.rem_euclid(1.0) * self.period() / step).round() * step;
            return self.min + value.rem_euclid(self.period());
        }
        let normalized = normalized.clamp(0.0, 1.0);
        let value = match self.center {
            Some(center) if normalized <= 0.5 => self.min + normalized * 2.0 * (center - self.min),
            Some(center) => center + (normalized - 0.5) * 2.0 * (self.max - center),
            None => self.min + normalized * (self.max - self.min),
        };
        self.discrete_step
            .map_or(value, |step| {
                self.min + ((value - self.min) / step).round() * step
            })
            .clamp(self.min, self.max)
    }

    fn keyboard_value(self, value: f32, change: f32) -> f32 {
        if self.drive {
            return (value + change * self.keyboard_step).clamp(self.min, self.max);
        }
        if let Some(scale) = self.amount_scale {
            return scale.step(value, change * self.keyboard_step);
        }
        self.scale.map_or_else(
            || (value / self.keyboard_step + change).round() * self.keyboard_step,
            |scale| scale.step(value, change * self.keyboard_step),
        )
    }
    fn period(self) -> f32 {
        self.max - self.min + self.discrete_step.unwrap()
    }

    fn drag_factor(self) -> f32 {
        self.amount_scale.map_or(1.0, |scale| scale.drag_factor())
    }
    fn drag_position(self, position: f32) -> f32 {
        if self.cyclic {
            position.rem_euclid(1.0)
        } else {
            position.clamp(0.0, 1.0)
        }
    }
}

/// Decoration uses parameter units; the base scale maps all marks consistently.
#[derive(Clone, Debug)]
pub struct ModulationMarker {
    pub active: bool,
    pub range: [f32; 2],
    pub live: [Option<f32>; 2],
    pub tooltip: String,
}
/// Standard knob face, focus, drag accumulation, Shift sensitivity, keys, bounds/wrap, and reset.
pub struct Knob<'a> {
    value: &'a mut f32,
    spec: KnobSpec,
    edit_range: Option<RangeInclusive<f32>>,
    modulation: Option<(&'a ModulationMarker, &'a mut bool)>,
    tooltip_name: Option<&'a str>,
    value_text: Option<&'a str>,
}
impl<'a> Knob<'a> {
    pub fn new(value: &'a mut f32, spec: KnobSpec) -> Self {
        Self {
            value,
            spec,
            edit_range: None,
            modulation: None,
            tooltip_name: None,
            value_text: None,
        }
    }
}
impl<'a> Knob<'a> {
    /// Limit edits to a valid subrange while retaining the knob's full display scale.
    pub fn limited_to(mut self, range: RangeInclusive<f32>) -> Self {
        assert!(
            range.start() <= range.end()
                && self.spec.min <= *range.start()
                && *range.end() <= self.spec.max
        );
        self.edit_range = Some(range);
        self
    }
    /// Add local identity to hover without changing the parameter's accessible name.
    pub fn tooltip_name(mut self, name: &'a str) -> Self {
        self.tooltip_name = Some(name);
        self
    }
    /// Main-thread native formatting can supply a bounded cached value label.
    pub fn value_text(mut self, value: &'a str) -> Self {
        self.value_text = Some(value);
        self
    }
    pub fn modulated(mut self, marker: Option<&'a ModulationMarker>, open: &'a mut bool) -> Self {
        self.modulation = marker.map(|m| (m, open));
        self
    }
}
impl Widget for Knob<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        let response = base_knob(
            ui,
            self.value,
            self.spec,
            self.modulation,
            self.tooltip_name,
            self.value_text,
            self.edit_range,
        );
        crate::control_capture::record(ui, &response);
        response
    }
}

#[derive(Clone, Copy)]
enum KnobPreview {
    Draft { changed: bool },
    HostGesture,
}

/// Let this view pass knob drafts through its settings copy.
pub struct KnobPreviewScope {
    ctx: egui::Context,
    outer: Option<KnobPreview>,
}

impl KnobPreviewScope {
    fn key() -> egui::Id {
        egui::Id::new("knob-preview-scope")
    }

    /// Preview through a disposable copy that stays out of project history.
    pub fn new(ctx: &egui::Context) -> Self {
        Self::enter(ctx, KnobPreview::Draft { changed: false })
    }

    /// Stream values within a host gesture. The editor feeds the latest
    /// accepted value back into the control on each frame.
    pub fn for_host_gesture(ctx: &egui::Context) -> Self {
        Self::enter(ctx, KnobPreview::HostGesture)
    }

    fn enter(ctx: &egui::Context, preview: KnobPreview) -> Self {
        let outer = ctx.data_mut(|data| {
            let outer = data.get_temp::<KnobPreview>(Self::key());
            data.insert_temp(Self::key(), preview);
            outer
        });
        Self {
            ctx: ctx.clone(),
            outer,
        }
    }

    pub fn has_draft(&self) -> bool {
        self.ctx.data(|data| {
            matches!(
                data.get_temp::<KnobPreview>(Self::key()),
                Some(KnobPreview::Draft { changed: true })
            )
        })
    }
}

impl Drop for KnobPreviewScope {
    fn drop(&mut self) {
        self.ctx.data_mut(|data| {
            if let Some(outer) = self.outer {
                data.insert_temp(Self::key(), outer);
            } else {
                data.remove::<KnobPreview>(Self::key());
            }
        });
    }
}

/// Read the visible drag value without applying it to the knob's bound value.
pub fn pending_value(response: &Response) -> Option<f32> {
    response.ctx.data(|data| {
        data.get_temp::<KnobDrag>(response.id.with("knob-drag"))
            .map(|drag| drag.value)
    })
}

fn gain_spec() -> KnobSpec {
    KnobSpec::new(
        "Gain",
        daw_unit_core::SILENT_GAIN_DB..=crate::gain::MAX_GAIN_DB,
        0.0,
        0.1,
    )
    .scale(gain_position, gain_at_position, gain_step)
    .format(|value| format!("{} dB", crate::gain::format_gain(value)))
}

fn gain_position(value: f32) -> f32 {
    daw_unit_core::gain::knob_position(f64::from(value)) as f32
}

fn gain_at_position(position: f32) -> f32 {
    daw_unit_core::gain::knob_db(f64::from(position)) as f32
}

fn gain_step(value: f32, delta: f32) -> f32 {
    if value < -60.0 || (value == -60.0 && delta < 0.0) {
        // Step through the amplitude tail, so keys can enter and leave exact silence.
        let position = (gain_position(value) + delta / 120.0).clamp(0.0, 1.0);
        // The log/amplitude round-trip can leave a residual at the zero endpoint.
        gain_at_position(if position <= f32::EPSILON {
            0.0
        } else {
            position
        })
    } else {
        ((value + delta) * 10.0).round() / 10.0
    }
}
fn pan_spec() -> KnobSpec {
    KnobSpec::new("Pan", -1.0..=1.0, 0.0, 0.01)
        .centered(0.0)
        .bipolar()
        .format(|value| format!("{value:.2}"))
}

/// Gain has a fixed 0 dB mark at twelve o'clock; dragging covers silence to +12 dB.
pub fn gain(ui: &mut Ui, value: &mut f32) -> Response {
    gain_scaled(ui, value, 1.0)
}

/// Send gain reuses the standard scale and gestures, with exact silence as reset.
pub fn send_gain(ui: &mut Ui, value: &mut f32) -> Response {
    send_gain_scaled(ui, value, 1.0)
}

/// Compact send controls retain the shared gain scale and silence reset.
pub fn send_gain_scaled(ui: &mut Ui, value: &mut f32, scale: f32) -> Response {
    send_gain_scaled_named(ui, value, scale, "Send level")
}

/// Retain return identity in send hover without duplicating the shared tooltip.
pub fn send_gain_scaled_named(ui: &mut Ui, value: &mut f32, scale: f32, name: &str) -> Response {
    let mut spec = gain_spec();
    spec.name = "Send level";
    spec.reset = daw_unit_core::SILENT_GAIN_DB;
    ui.add(Knob::new(value, spec.display_scale(scale)).tooltip_name(name))
}

/// Scale the gain control while retaining its shared scale, reset and input behavior.
pub fn gain_scaled(ui: &mut Ui, value: &mut f32, scale: f32) -> Response {
    ui.add(Knob::new(value, gain_spec().display_scale(scale)))
}
pub fn marked_gain_spec() -> KnobSpec {
    gain_spec()
        .reference_values(&crate::gain::GAIN_MARKS)
        .value_label(|value| format!("{} dB", crate::gain::format_gain(value)))
        .endpoint_labels("−∞", "+12")
}

/// Optional gain scale marks and current-value label, painted by the shared knob base.
pub fn gain_with_markers(ui: &mut Ui, value: &mut f32) -> Response {
    gain_with_markers_named(ui, value, "Gain")
}

/// Reuse the gain scale while giving output-level controls their own accessible name.
pub fn gain_with_markers_named(ui: &mut Ui, value: &mut f32, name: &'static str) -> Response {
    let mut spec = marked_gain_spec();
    spec.name = name;
    ui.add(Knob::new(value, spec))
}

pub fn format_frequency(value: f32) -> String {
    if value >= 1000.0 {
        format!("{:.1} kHz", value / 1000.0)
    } else {
        format!("{value:.0} Hz")
    }
}

pub fn pan(ui: &mut Ui, value: &mut f32) -> Response {
    pan_scaled(ui, value, 1.0)
}

/// Pan with a value and left/right endpoints for a unit strip.
pub fn pan_with_markers(ui: &mut Ui, value: &mut f32) -> Response {
    ui.add(Knob::new(
        value,
        pan_spec()
            .value_label(|value| format!("{value:.2}"))
            .endpoint_labels("L", "R"),
    ))
}

/// Scale the pan control while retaining its shared scale, reset and input behavior.
pub fn pan_scaled(ui: &mut Ui, value: &mut f32, scale: f32) -> Response {
    ui.add(Knob::new(value, pan_spec().display_scale(scale)))
}
pub fn pitch(ui: &mut Ui, value: &mut i8) -> Response {
    let mut scalar = f32::from(*value);
    let response = ui.add(Knob::new(&mut scalar, pitch_spec()));
    if response.changed() {
        *value = scalar as i8;
    }
    response
}
pub fn pitch_spec() -> KnobSpec {
    KnobSpec::new("Pitch", -48.0..=48.0, 0.0, 1.0)
        .stepped(1.0)
        .reference_step(12.0)
        .value_label(|value| {
            if value > 0.0 {
                format!("+{value:.0}")
            } else {
                format!("{value:.0}")
            }
        })
        .endpoint_labels("−48", "+48")
        .bipolar()
        .format(|value| format!("{value:.0} semitones"))
}
/// Fine tuning shared by per-source and common Oscillator output controls.
pub fn cents_spec() -> KnobSpec {
    KnobSpec::new("Cents", -100.0..=100.0, 0.0, 1.0)
        .bipolar()
        .endpoint_labels("−100", "+100")
        .value_label(|v| {
            if v == 0.0 {
                "0".into()
            } else {
                format!("{v:+.1}")
            }
        })
        .format(|v| format!("{v:+.1} cents"))
}
pub fn waveform(ui: &mut Ui, value: &mut daw_unit_core::Waveform) -> Response {
    let mut scalar = daw_unit_core::Waveform::ALL
        .iter()
        .position(|choice| *choice == *value)
        .unwrap() as f32;
    let response = ui.add(Knob::new(&mut scalar, waveform_spec()));
    if response.changed() {
        *value = daw_unit_core::Waveform::ALL[scalar as usize];
    }
    response
}

fn waveform_spec() -> KnobSpec {
    KnobSpec::new(
        "Waveform",
        0.0..=(daw_unit_core::Waveform::ALL.len() - 1) as f32,
        0.0,
        1.0,
    )
    .stepped(1.0)
    .cyclic()
    .diagrams(waveform_diagram)
    .format(|value| daw_unit_core::Waveform::ALL[value as usize].label().into())
}

fn waveform_diagram(value: f32) -> Vec<Vec2> {
    waveform_path(daw_unit_core::Waveform::ALL[value as usize])
}

pub fn waveform_path(waveform: daw_unit_core::Waveform) -> Vec<Vec2> {
    use daw_unit_core::Waveform;
    match waveform {
        Waveform::Sine => (0..=24)
            .map(|i| {
                let x = i as f32 / 24.0;
                Vec2::new(x - 0.5, -(x * 2.0 * PI).sin() * 0.5)
            })
            .collect(),
        Waveform::Saw => vec![
            Vec2::new(-0.5, 0.5),
            Vec2::new(0.0, -0.5),
            Vec2::new(0.0, 0.5),
            Vec2::new(0.5, -0.5),
        ],
        Waveform::Square => vec![
            Vec2::new(-0.5, 0.5),
            Vec2::new(-0.5, -0.5),
            Vec2::new(0.0, -0.5),
            Vec2::new(0.0, 0.5),
            Vec2::new(0.5, 0.5),
            Vec2::new(0.5, -0.5),
        ],
        Waveform::Triangle => vec![
            Vec2::new(-0.5, 0.5),
            Vec2::new(-0.25, -0.5),
            Vec2::new(0.25, 0.5),
            Vec2::new(0.5, -0.5),
        ],
        Waveform::WhiteNoise | Waveform::PinkNoise | Waveform::BrownNoise => {
            noise_waveform_path(waveform.noise_type().unwrap())
        }
    }
}

/// A fixed illustration of each noise type, independent of audio and playback.
pub fn noise_waveform_path(kind: daw_unit_core::NoiseType) -> Vec<Vec2> {
    let smoothing = match kind {
        daw_unit_core::NoiseType::White => 0.0,
        daw_unit_core::NoiseType::Pink => 0.48,
        daw_unit_core::NoiseType::Brown => 0.78,
    };
    let trace = [
        -0.05, 0.38, -0.43, 0.11, -0.40, -0.27, -0.47, 0.22, 0.43, -0.09, 0.37, 0.45, -0.06, 0.25,
        -0.34, 0.28, -0.40, -0.22, -0.47, 0.09, 0.41, -0.12, 0.31, -0.02,
    ];
    let mut sample = 0.0;
    trace
        .into_iter()
        .enumerate()
        .map(|(i, value)| {
            sample = sample * smoothing + value * (1.0 - smoothing);
            Vec2::new(i as f32 / (trace.len() - 1) as f32 - 0.5, sample)
        })
        .collect()
}

fn time_position(value: f32) -> f32 {
    value.ln_1p() / daw_unit_core::MAX_ENVELOPE_TIME_MS.ln_1p()
}
fn time_at_position(position: f32) -> f32 {
    (position * daw_unit_core::MAX_ENVELOPE_TIME_MS.ln_1p()).exp_m1()
}
pub fn format_time(value: f32) -> String {
    if value < 1000.0 {
        format!("{value:.1} ms")
    } else {
        format!("{:.2} s", value / 1000.0)
    }
}

pub fn envelope_time(ui: &mut Ui, value: &mut f32, name: &'static str, reset: f32) -> Response {
    ui.add(Knob::new(value, envelope_time_spec(name, reset)))
}
pub fn envelope_time_spec(name: &'static str, reset: f32) -> KnobSpec {
    KnobSpec::new(name, 0.0..=daw_unit_core::MAX_ENVELOPE_TIME_MS, reset, 1.0)
        .fine_drag_sensitivity(0.01)
        .scale(time_position, time_at_position, |value, delta| {
            value + delta
        })
        .value_label(format_time)
        .endpoint_labels("0 ms", "10 s")
        .format(format_time)
}

pub fn sustain(ui: &mut Ui, value: &mut f32) -> Response {
    ui.add(Knob::new(
        value,
        crate::parameter_knobs::destination(daw_unit_core::ModulationParameter::EnvelopeSustain),
    ))
}
pub fn curve_amount(ui: &mut Ui, value: &mut f32) -> Response {
    ui.add(Knob::new(
        value,
        crate::parameter_knobs::destination(
            daw_unit_core::ModulationParameter::EnvelopeAttackCurve,
        ),
    ))
}

pub fn curve_shape(
    ui: &mut Ui,
    value: &mut daw_unit_core::CurveShape,
    reset: daw_unit_core::CurveShape,
    falling: bool,
) -> Response {
    let mut scalar = daw_unit_core::CurveShape::ALL
        .iter()
        .position(|shape| shape == value)
        .unwrap() as f32;
    let reset = daw_unit_core::CurveShape::ALL
        .iter()
        .position(|shape| *shape == reset)
        .unwrap() as f32;
    let response = ui.add(Knob::new(
        &mut scalar,
        KnobSpec::new("Curve shape", 0.0..=3.0, reset, 1.0)
            .stepped(1.0)
            .cyclic()
            .diagrams(if falling {
                falling_curve_diagram
            } else {
                rising_curve_diagram
            })
            .format(|value| {
                daw_unit_core::CurveShape::ALL[value as usize]
                    .label()
                    .into()
            }),
    ));
    if response.changed() {
        *value = daw_unit_core::CurveShape::ALL[scalar as usize];
    }
    response
}
fn curve_diagram(value: f32, falling: bool) -> Vec<Vec2> {
    let shape = daw_unit_core::CurveShape::ALL[value as usize];
    (0..=24)
        .map(|i| {
            let t = i as f32 / 24.0;
            let progress = shape.progress(t, 1.0, falling);
            Vec2::new(
                t - 0.5,
                if falling {
                    progress - 0.5
                } else {
                    0.5 - progress
                },
            )
        })
        .collect()
}
fn rising_curve_diagram(value: f32) -> Vec<Vec2> {
    curve_diagram(value, false)
}
fn falling_curve_diagram(value: f32) -> Vec<Vec2> {
    curve_diagram(value, true)
}

/// Common compact unit row with an aligned standard knob.
pub fn row<T>(
    ui: &mut Ui,
    value: &mut T,
    height: f32,
    knob: impl FnOnce(&mut Ui, &mut T) -> Response,
) -> Response {
    crate::rows::centered(ui, height, |ui| {
        ui.add_space(((ui.available_width() - CHOICE_SIZE) * 0.5).max(0.0));
        ui.allocate_ui_with_layout(
            Vec2::new(CHOICE_SIZE, height),
            egui::Layout::top_down(egui::Align::Center),
            |ui| {
                ui.set_min_width(CHOICE_SIZE);
                knob(ui, value)
            },
        )
        .inner
    })
    .inner
}

pub fn modulation_marker_rect(knob: Rect) -> Rect {
    Rect::from_center_size(
        knob.right_top() + Vec2::new(-3.0, 6.0),
        Vec2::new(10.0, 12.0),
    )
}

#[derive(Clone, Copy)]
struct KnobDrag {
    saved: f32,
    position: f32,
    value: f32,
    frame: u64,
}

fn base_knob(
    ui: &mut Ui,
    value: &mut f32,
    spec: KnobSpec,
    mut modulation: Option<(&ModulationMarker, &mut bool)>,
    tooltip_name: Option<&str>,
    value_text: Option<&str>,
    edit_range: Option<RangeInclusive<f32>>,
) -> Response {
    let frequency = match spec.scale {
        Some(ParameterScale::Frequency(scale)) => Some(scale),
        _ => None,
    };
    let natural_size = if frequency.is_some()
        || spec.diagram.is_some()
        || spec.value_label.is_some()
        || spec.endpoint_labels.is_some()
        || spec.mode_labels().is_some()
    {
        CHOICE_SIZE
    } else {
        SIZE
    };
    let scale = spec.display_scale;
    let size = natural_size * scale;
    let (rect, mut response) = ui.allocate_exact_size(Vec2::splat(size), Sense::click_and_drag());
    let paint_rect = Rect::from_center_size(rect.center(), Vec2::splat(natural_size));
    let transform = egui::emath::TSTransform {
        translation: rect.center().to_vec2() * (1.0 - scale),
        scaling: scale,
    };
    let marker_rect = transform * modulation_marker_rect(paint_rect);
    let marker_response = modulation.as_ref().map(|(marker, _)| {
        let response = ui.interact(
            marker_rect,
            response.id.with("modulation-marker"),
            Sense::click(),
        );
        response.widget_info(|| {
            egui::WidgetInfo::selected(
                egui::WidgetType::Button,
                ui.is_enabled(),
                marker.active,
                format!("{} modulation; open controls", spec.name),
            )
        });
        response
            .on_hover_text(format!("Show modulation: {}", spec.name))
            .on_hover_cursor(egui::CursorIcon::PointingHand)
    });
    if marker_response.as_ref().is_some_and(|r| r.clicked())
        && ui.is_enabled()
        && ui.input(|i| i.focused)
    {
        if let Some((_, open)) = modulation.as_mut() {
            **open = true;
        }
        ui.ctx().request_repaint();
    }
    // A marker press never starts a knob drag or a double-click reset.
    let marker_press = marker_response.is_some()
        && ui.input(|i| {
            i.pointer
                .press_origin()
                .is_some_and(|p| marker_rect.contains(p))
        });
    let previous = *value;
    let drag_id = response.id.with("knob-drag");
    let limit = |value: f32| {
        edit_range
            .as_ref()
            .map_or(value, |range| value.clamp(*range.start(), *range.end()))
    };
    let edit_positions = edit_range.as_ref().map(|range| {
        [
            spec.normalized(*range.start()),
            spec.normalized(*range.end()),
        ]
    });
    let frame = ui.ctx().cumulative_frame_nr();
    let (mut draft, preview) = ui.ctx().data(|data| {
        (
            data.get_temp::<KnobDrag>(drag_id),
            data.get_temp::<KnobPreview>(KnobPreviewScope::key()),
        )
    });
    let cancelled = marker_press
        || !ui.is_enabled()
        || ui.input(|input| !input.focused || input.key_pressed(egui::Key::Escape));
    if cancelled
        || draft.is_some_and(|drag| {
            frame > drag.frame + 1
                || (!matches!(preview, Some(KnobPreview::HostGesture)) && drag.saved != previous)
        })
    {
        draft = None;
    }
    let released = response.drag_stopped_by(egui::PointerButton::Primary);
    if !cancelled {
        if response.clicked()
            || response.drag_started()
            || (response.is_pointer_button_down_on()
                && ui.input(|input| input.pointer.button_pressed(egui::PointerButton::Primary)))
        {
            response.request_focus();
        }
        if response.drag_started_by(egui::PointerButton::Primary) {
            draft = Some(KnobDrag {
                saved: previous,
                position: spec.normalized(previous),
                value: previous,
                frame,
            });
        }
        if let Some(drag) = &mut draft
            && (response.dragged() || released)
        {
            drag.frame = frame;
            let fine = ui.input(|input| {
                if input.modifiers.shift {
                    spec.fine_drag_sensitivity
                } else {
                    1.0
                }
            });
            let delta = if released {
                let delta = ui.input(|input| input.pointer.delta());
                let scale = ui
                    .ctx()
                    .layer_transform_from_global(response.layer_id)
                    .map_or(1.0, |transform| transform.scaling);
                delta * scale
            } else {
                response.drag_delta()
            };
            if delta != Vec2::ZERO {
                let normalized = spec.drag_position(
                    drag.position + (delta.x - delta.y) * fine * spec.drag_factor() / 150.0,
                );
                drag.position =
                    edit_positions.map_or(normalized, |[min, max]| normalized.clamp(min, max));
                // Use exact bounds rather than round-tripping an ordered cutoff.
                drag.value = match edit_range.as_ref().zip(edit_positions) {
                    Some((range, [min, _])) if drag.position == min => *range.start(),
                    Some((range, [_, max])) if drag.position == max => *range.end(),
                    _ => limit(spec.value(drag.position)),
                };
            }
        }
        if released && let Some(drag) = draft.take() {
            *value = drag.value;
        }
        if ui.memory(|memory| memory.has_focus(response.id)) {
            ui.memory_mut(|memory| {
                memory.set_focus_lock_filter(
                    response.id,
                    egui::EventFilter {
                        horizontal_arrows: true,
                        vertical_arrows: true,
                        ..Default::default()
                    },
                );
            });
        }
        if response.has_focus() && draft.is_none() {
            let change = ui.input(|input| {
                f32::from(
                    input.key_pressed(egui::Key::ArrowUp)
                        || input.key_pressed(egui::Key::ArrowRight),
                ) - f32::from(
                    input.key_pressed(egui::Key::ArrowDown)
                        || input.key_pressed(egui::Key::ArrowLeft),
                )
            });
            if change != 0.0 {
                let adjusted = spec.keyboard_value(*value, change);
                *value = limit(spec.value(spec.normalized(adjusted)));
            }
        }
        if response.double_clicked() {
            *value = limit(spec.reset);
            draft = None;
        }
    }
    if !response.dragged() || !ui.input(|input| input.pointer.primary_down()) {
        draft = None;
    }
    ui.ctx().data_mut(|data| {
        if let Some(draft) = draft {
            data.insert_temp(drag_id, draft);
        } else {
            data.remove::<KnobDrag>(drag_id);
        }
    });
    let displayed = draft.map_or(*value, |drag| drag.value);
    if draft.is_some()
        && displayed != previous
        && let Some(preview) = preview
    {
        *value = displayed;
        if matches!(preview, KnobPreview::Draft { changed: false }) {
            ui.ctx().data_mut(|data| {
                data.insert_temp(
                    KnobPreviewScope::key(),
                    KnobPreview::Draft { changed: true },
                );
            });
        }
    }
    if *value != previous {
        response.mark_changed();
    }
    response
        .widget_info(|| egui::WidgetInfo::slider(ui.is_enabled(), f64::from(displayed), spec.name));

    if ui.is_rect_visible(rect) {
        // Transform only paint commands. A child UI scope would change subsequent widget IDs
        // when this knob enters or leaves the visible rectangle.
        let paint_start =
            (scale != 1.0).then(|| ui.ctx().graphics_mut(|g| g.entry(ui.layer_id()).next_idx()));
        {
            let rect = paint_rect;
            // Paint-list transforms also transform clips. Invert the clip first so
            // scaled faces retain the caller's viewport, including its outer edges.
            let mut painter = ui.painter().clone();
            painter.set_clip_rect(transform.inverse() * ui.clip_rect());
            let center = rect.center();
            let palette = theme::palette(ui.ctx());
            // Like the SwiftUI face, keep the outline, ticks and pointer one point wide
            // when the control is drawn in a compact slot.
            let detail_width = DETAIL_STROKE_WIDTH / scale;
            let (start, sweep) = if spec.mode_labels().is_some() {
                (-0.75 * PI, 0.5 * PI)
            } else if spec.cyclic {
                (-0.5 * PI, 2.0 * PI)
            } else {
                (0.75 * PI, 1.5 * PI)
            };
            let normalized = spec.normalized(displayed);
            let point = |fraction: f32, radius: f32| {
                let angle = start + fraction * sweep;
                center + Vec2::angled(angle) * radius
            };
            let arc = |from: f32, to: f32, color| {
                let points: Vec<Pos2> = (0..=32)
                    .map(|i| point(from + (to - from) * i as f32 / 32.0, RAIL_RADIUS))
                    .collect();
                painter.add(Shape::line(points, Stroke::new(RAIL_WIDTH, color)));
            };
            if let Some((marker, _)) = &modulation {
                let color = palette.secondary;
                let radius = OUTER_RADIUS + 3.0;
                if marker.active {
                    let [from, to] = marker.range.map(|v| spec.normalized(v));
                    let points = (0..=48)
                        .map(|i| point(from + (to - from) * i as f32 / 48.0, radius))
                        .collect();
                    painter.add(Shape::line(
                        points,
                        Stroke::new(1.0, color.gamma_multiply(0.7)),
                    ));
                    for value in marker.live.into_iter().flatten().filter(|v| v.is_finite()) {
                        painter.circle_filled(point(spec.normalized(value), radius), 2.0, color);
                    }
                }
            }
            let origin = spec.arc_origin();
            painter.circle(
                center,
                FACE_RADIUS,
                palette.text.gamma_multiply(0.05),
                Stroke::new(
                    detail_width,
                    if response.hovered() || response.has_focus() {
                        palette.secondary
                    } else {
                        palette.text.gamma_multiply(0.13)
                    },
                ),
            );
            arc(0.0, 1.0, palette.input);
            if spec.mode_labels().is_none() && !spec.cyclic && normalized != origin {
                arc(
                    origin.min(normalized),
                    origin.max(normalized),
                    theme::accent(ui.ctx()),
                );
            }
            let mark = |fraction, subdued| {
                let (inner, outer, color) = if subdued {
                    (12.0, 13.5, palette.secondary.gamma_multiply(0.7))
                } else {
                    (11.0, 14.0, palette.secondary)
                };
                painter.line_segment(
                    [point(fraction, inner), point(fraction, outer)],
                    Stroke::new(detail_width, color),
                )
            };
            if spec.mode_labels().is_none() {
                if let Some(diagram) = spec.diagram {
                    let step = spec.discrete_step.unwrap();
                    for index in 0..=((spec.max - spec.min) / step).round() as u32 {
                        let choice = spec.min + index as f32 * step;
                        let center = point(spec.normalized(choice), 20.0);
                        let points = diagram(choice)
                            .into_iter()
                            .map(|p| center + p * DIAGRAM_SIZE)
                            .collect();
                        let color = if choice == displayed {
                            theme::accent(ui.ctx())
                        } else {
                            theme::palette(ui.ctx()).secondary
                        };
                        painter.add(Shape::line(points, Stroke::new(1.25, color)));
                    }
                } else if spec.drive {
                    mark(0.5, false);
                } else if let Some(values) = spec.reference_values {
                    for (index, &value) in values.iter().enumerate() {
                        if let Some(scale) = spec.amount_scale {
                            if let Some(magnitude) = scale.reference_amount(value) {
                                if values[..index]
                                    .iter()
                                    .any(|v| scale.reference_amount(*v) == Some(magnitude))
                                {
                                    continue;
                                }
                                mark(spec.normalized(magnitude), magnitude != 0.0);
                                if magnitude > 0.0 {
                                    mark(spec.normalized(-magnitude), true);
                                }
                            }
                        } else if value.is_finite() && (spec.min..=spec.max).contains(&value) {
                            mark(spec.normalized(value), value != spec.reset);
                        }
                    }
                } else if let Some(step) = spec.reference_step.or_else(|| {
                    spec.discrete_step
                        .filter(|step| (spec.max - spec.min) / step <= 15.0)
                }) {
                    for index in 0..=((spec.max - spec.min) / step).round() as u32 {
                        let value = spec.min + index as f32 * step;
                        mark(
                            spec.normalized(value),
                            spec.reference_step.is_some() && value != spec.reset,
                        );
                    }
                } else {
                    mark(spec.normalized(spec.reset), false);
                }
            }
            if let Some(label) = spec
                .drive
                .then(|| spec.drive_label(displayed))
                .or_else(|| spec.value_label.map(|format| format(displayed)))
                .or_else(|| frequency.map(|scale| scale.format(displayed)))
            {
                painter.text(
                    center - Vec2::new(0.0, OUTER_RADIUS + 2.0),
                    egui::Align2::CENTER_BOTTOM,
                    label,
                    crate::fonts::numeric(9.0),
                    theme::palette(ui.ctx()).text,
                );
            }
            let labels = spec
                .endpoint_labels
                .map(|labels| labels.map(std::borrow::Cow::Borrowed))
                .or_else(|| {
                    frequency.map(|scale| {
                        [scale.lower, scale.upper].map(|hertz| {
                            std::borrow::Cow::Owned(if hertz >= 1000.0 {
                                format!("{}k", hertz / 1000.0)
                            } else {
                                hertz.to_string()
                            })
                        })
                    })
                });
            if let Some(labels) = labels {
                for (value, label) in [spec.min, spec.max].into_iter().zip(labels) {
                    let mut anchor = point(spec.normalized(value), OUTER_RADIUS + 4.0);
                    if spec.drive && spec.bipolar {
                        anchor.x += if value < 0.0 { -4.0 } else { 4.0 };
                    }
                    painter.text(
                        anchor,
                        egui::Align2::CENTER_TOP,
                        label.as_ref(),
                        crate::fonts::numeric(9.0),
                        theme::palette(ui.ctx()).text,
                    );
                }
            }
            if let Some(labels) = spec.mode_labels() {
                let font = crate::fonts::numeric(9.0);
                let widths: Vec<_> = labels
                    .iter()
                    .map(|label| {
                        painter
                            .layout_no_wrap(
                                (*label).into(),
                                font.clone(),
                                theme::palette(ui.ctx()).text,
                            )
                            .size()
                            .x
                    })
                    .collect();
                // Long captions can extend within the row padding, without changing the knob center.
                let span = if labels.len() == 2 {
                    widths[0] + widths[1] + 6.0
                } else {
                    2.0 * (widths[0].max(widths[2]) + widths[1] * 0.5 + 4.0)
                }
                .max(rect.width());
                for (index, label) in labels.iter().enumerate() {
                    let (position, align) = if index == 0 {
                        (
                            Pos2::new(rect.center().x - span * 0.5, rect.top()),
                            egui::Align2::LEFT_TOP,
                        )
                    } else if index == labels.len() - 1 {
                        (
                            Pos2::new(rect.center().x + span * 0.5, rect.top()),
                            egui::Align2::RIGHT_TOP,
                        )
                    } else {
                        (rect.center_top(), egui::Align2::CENTER_TOP)
                    };
                    let choice =
                        spec.min + (spec.max - spec.min) * index as f32 / (labels.len() - 1) as f32;
                    painter.text(
                        position,
                        align,
                        *label,
                        font.clone(),
                        if choice == displayed {
                            theme::accent(ui.ctx())
                        } else {
                            theme::palette(ui.ctx()).secondary
                        },
                    );
                }
            }
            painter.line_segment(
                [
                    point(normalized, 2.0 * SIZE / 22.0),
                    point(normalized, 5.0 * SIZE / 22.0),
                ],
                Stroke::new(detail_width, palette.text),
            );
        }
        if let Some(start) = paint_start {
            ui.ctx().graphics_mut(|g| {
                let list = g.entry(ui.layer_id());
                let end = list.next_idx();
                list.transform_range(start, end, transform);
            });
        }
        if let Some((marker, _)) = &modulation {
            crate::icons::paint_dot_toggle(
                ui,
                marker_response.as_ref().unwrap(),
                4.0 * scale,
                marker.active,
                theme::palette(ui.ctx()).secondary,
            );
        }
    }
    let tooltip_value = value_text
        .filter(|_| displayed == previous)
        .map(str::to_owned)
        .unwrap_or_else(|| {
            if spec.drive {
                spec.drive_label(displayed)
            } else {
                frequency.map_or_else(|| (spec.format)(displayed), |scale| scale.format(displayed))
            }
        });
    let tooltip_ui = |ui: &mut Ui| {
        let [name, value] = [
            format!("{}:", tooltip_name.unwrap_or(spec.name)),
            tooltip_value,
        ]
        .map(|text| {
            egui::WidgetText::from(text).into_galley(
                ui,
                Some(egui::TextWrapMode::Extend),
                f32::INFINITY,
                egui::TextStyle::Body,
            )
        });
        // A knob-sized popup must not wrap its value or retain a previous value's narrow width.
        ui.set_width(TOOLTIP_MIN_WIDTH.max(name.size().x + TOOLTIP_COLUMN_GAP + value.size().x));
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = TOOLTIP_COLUMN_GAP;
            ui.label(name);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(value);
            });
        });
    };
    if draft.is_some() {
        response.show_tooltip_ui(tooltip_ui);
        response
    } else {
        response.on_hover_ui(tooltip_ui)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn catalog_q_knobs_use_the_auto_filter_scale_and_keyboard_ratio() {
        use daw_unit_core::ModulationParameter as P;

        for parameter in [P::Resonance, P::EqLowQ, P::EqHighQ, P::EqBandQ] {
            let q = crate::parameter_knobs::destination(parameter);
            assert_eq!([q.value(0.0), q.value(1.0)], [0.1, 10.0]);
            assert_eq!(q.reset, std::f32::consts::FRAC_1_SQRT_2);
            assert_eq!(q.normalized(1.0), 0.5);
            assert!((q.value(0.25) - 0.1 * 10_f32.sqrt()).abs() < 1e-6);
            let next = q.keyboard_value(1.0, 1.0);
            assert!((next - 2_f32.powf(1.0 / 24.0)).abs() < 1e-6);
            assert!((q.keyboard_value(next, -1.0) - 1.0).abs() < 1e-6);
            assert_eq!((q.format)(next), "Q 1.03");
            assert_eq!(q.endpoint_labels, Some(["0.1", "10"]));

            let amount = crate::parameter_knobs::amount(parameter);
            assert_eq!(amount.value(0.5), 0.0);
            assert!((amount.keyboard_value(0.9, 1.0) - (next - 0.1)).abs() < 1e-6);
        }
    }

    #[test]
    fn catalog_drive_knobs_share_percent_arcs_and_keep_parameter_steps() {
        use daw_unit_core::ModulationParameter as P;

        for (parameter, range, reset, step) in [
            (P::DriveGain, [0.0, 1.0], 0.2, 0.01),
            (P::HarmonicDrive, [0.0, 1.0], 0.0, 0.01),
            (P::PlateDrive, [0.0, 12.0], 2.4, 0.12),
            (P::BitcrusherDrive, [0.0, 24.0], 0.0, 0.1),
            (P::SaturatorDrive, [-36.0, 36.0], 0.0, 0.1),
            (P::ExciterGain, [-1.0, 1.0], 0.0, 0.01),
        ] {
            let spec = crate::parameter_knobs::destination(parameter);
            assert!(spec.drive);
            assert_eq!([spec.value(0.0), spec.value(1.0)], range);
            assert_eq!(spec.reset, reset);
            assert!((spec.keyboard_value(0.0, 1.0) - step).abs() < 0.000_001);
            let bipolar = range[0] < 0.0;
            assert_eq!(spec.arc_origin(), if bipolar { 0.5 } else { 0.0 });
            assert_eq!(spec.drive_label(0.0), "0%");
            assert_eq!(
                spec.drive_label(range[1]),
                if bipolar { "+100%" } else { "100%" }
            );
        }

        let asymmetric = super::KnobSpec::drive("Drive", -12.0..=24.0, 3.0, 0.25);
        assert_eq!(asymmetric.arc_origin(), 0.5);
        assert_eq!(asymmetric.normalized(-6.0), 0.25);
        assert_eq!(asymmetric.normalized(12.0), 0.75);
        assert_eq!(asymmetric.drive_label(-6.0), "-50%");
        assert_eq!(asymmetric.drive_label(12.0), "+50%");
        assert_eq!(asymmetric.keyboard_value(23.9, 1.0), 24.0);
        let offset = super::KnobSpec::drive("Drive", 6.0..=30.0, 6.0, 0.1);
        assert_eq!(offset.drive_label(6.0), "0%");
        assert_eq!(offset.drive_label(18.0), "50%");
        for parameter in [P::SaturatorDrive, P::BitcrusherDrive] {
            let amount = crate::parameter_knobs::amount(parameter);
            assert!(!amount.drive);
            assert_eq!(amount.reference_step, Some(6.0));
            assert_eq!((amount.format)(6.0), "+6.0 dB");
        }
    }

    use super::*;

    #[test]
    fn catalog_frequency_knobs_share_the_log_scale_and_keyboard_step() {
        use daw_unit_core::ModulationParameter as P;
        let presets = [
            P::Frequency,
            P::EqBandFrequency,
            P::EqLowFrequency,
            P::EqHighFrequency,
            P::ColorFrequency,
            P::StereoSpreadLowerFrequency,
            P::StereoSpreadUpperFrequency,
            P::OttLowFrequency,
            P::OttHighFrequency,
            P::PlateHighPass,
            P::PlateLowPass,
            P::AmbientTone,
            P::ChorusRate,
            P::LfoRate,
        ];
        let mut specs: Vec<_> = presets
            .into_iter()
            .map(crate::parameter_knobs::destination)
            .collect();
        specs.extend(
            (0..daw_unit_core::HARMONIC_FREQUENCY_RANGES.len())
                .map(crate::parameter_knobs::harmonic_frequency),
        );
        for spec in specs {
            let Some(ParameterScale::Frequency(curve)) = spec.scale else {
                panic!("{} must use the shared frequency scale", spec.name);
            };
            let midpoint = (curve.lower * curve.upper).sqrt();
            assert!((spec.normalized(curve.parameter_value(midpoint)) - 0.5).abs() < 0.000_001);
            let next = spec.keyboard_value(curve.parameter_value(midpoint), 1.0);
            assert!((curve.hertz(next) / midpoint - 2_f32.powf(1.0 / 24.0)).abs() < 0.000_001);
            assert!((curve.hertz(spec.value(0.0)) / curve.lower - 1.0).abs() < 0.000_001);
            assert!((curve.hertz(spec.value(1.0)) / curve.upper - 1.0).abs() < 0.000_001);
        }
    }

    fn frame(
        ctx: &egui::Context,
        value: &mut f32,
        events: Vec<egui::Event>,
        modifiers: egui::Modifiers,
    ) -> egui::Rect {
        spec_frame(ctx, value, events, modifiers, gain_spec(), true)
    }

    pub fn spec_frame(
        ctx: &egui::Context,
        value: &mut f32,
        mut events: Vec<egui::Event>,
        modifiers: egui::Modifiers,
        spec: KnobSpec,
        enabled: bool,
    ) -> egui::Rect {
        let mut rect = egui::Rect::NOTHING;
        events.push(egui::Event::ModifiersChanged(modifiers));
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, Vec2::splat(300.0))),
                events,
                ..Default::default()
            },
            |ui| {
                let response = ui.add_enabled(enabled, Knob::new(value, spec));
                ui.data_mut(|data| data.insert_temp(egui::Id::new("test-knob"), response.id));
                rect = response.rect;
            },
        );
        output.textures_delta.clear();
        rect
    }

    fn preview(ctx: &egui::Context) -> f32 {
        ctx.data(|data| {
            let id = data
                .get_temp::<egui::Id>(egui::Id::new("test-knob"))
                .unwrap();
            data.get_temp::<KnobDrag>(id.with("knob-drag"))
                .unwrap()
                .value
        })
    }

    pub fn pointer(pos: Pos2, pressed: bool) -> egui::Event {
        egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        }
    }

    fn tooltip_frame(
        ctx: &egui::Context,
        value: &mut f32,
        spec: KnobSpec,
        events: Vec<egui::Event>,
        enabled: bool,
        focused: bool,
        marker: Option<&ModulationMarker>,
    ) -> (Response, Vec<egui::epaint::ClippedShape>) {
        let mut response = None;
        let mut open = false;
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(600.0, 400.0))),
                events,
                focused,
                ..Default::default()
            },
            |ui| {
                response = Some(
                    ui.add_enabled(enabled, Knob::new(value, spec).modulated(marker, &mut open)),
                );
            },
        );
        output.textures_delta.clear();
        (response.unwrap(), output.shapes)
    }

    fn tooltip_value_text<'a>(
        shapes: &'a [egui::epaint::ClippedShape],
        name: &egui::epaint::TextShape,
    ) -> Option<&'a egui::epaint::TextShape> {
        let bounds = name.galley.rect.translate(name.pos.to_vec2());
        shapes.iter().find_map(|shape| match &shape.shape {
            Shape::Text(t)
                if t.pos.x >= bounds.right()
                    && (t.galley.rect.translate(t.pos.to_vec2()).center().y
                        - bounds.center().y)
                        .abs()
                        < 1.0 =>
            {
                Some(t)
            }
            _ => None,
        })
    }

    fn knob_tooltips(shapes: &[egui::epaint::ClippedShape], name: &str) -> Vec<String> {
        shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                Shape::Text(t) if t.galley.text() == format!("{name}:") => {
                    tooltip_value_text(shapes, t)
                        .map(|value| format!("{} {}", t.galley.text(), value.galley.text()))
                }
                _ => None,
            })
            .collect()
    }

    #[test]
    fn dragging_knob_tooltips_show_live_name_and_value_outside_the_widget_until_release() {
        for theme in [egui::Theme::Dark, egui::Theme::Light] {
            for spec in [
                gain_spec(),
                pan_spec().display_scale(22.0 / SIZE),
                pitch_spec(),
                waveform_spec(),
            ] {
                let ctx = egui::Context::default();
                crate::fonts::configure(&ctx);
                ctx.set_theme(theme);
                ctx.all_styles_mut(|style| style.interaction.tooltip_delay = 60.0);
                let mut value = spec.reset;
                let rect = tooltip_frame(&ctx, &mut value, spec, vec![], true, true, None)
                    .0
                    .rect;
                let point = rect.center();
                let (_, shapes) = tooltip_frame(
                    &ctx,
                    &mut value,
                    spec,
                    vec![egui::Event::PointerMoved(point), pointer(point, true)],
                    true,
                    true,
                    None,
                );
                assert!(knob_tooltips(&shapes, spec.name).is_empty());
                let mut previous = value;
                for offset in [90.0, 35.0] {
                    let outside = point + Vec2::new(offset, 0.0);
                    assert!(!rect.contains(outside));
                    tooltip_frame(
                        &ctx,
                        &mut value,
                        spec,
                        vec![egui::Event::PointerMoved(outside)],
                        true,
                        true,
                        None,
                    );
                    assert_eq!(value, spec.reset);
                    // Allow egui's popup sizing pass, without waiting for the hover delay.
                    let (response, shapes) =
                        tooltip_frame(&ctx, &mut value, spec, vec![], true, true, None);
                    assert!(response.dragged());
                    let current = ctx.data(|data| {
                        data.get_temp::<KnobDrag>(response.id.with("knob-drag"))
                            .unwrap()
                            .value
                    });
                    assert_ne!(current, previous);
                    assert_eq!(
                        knob_tooltips(&shapes, spec.name),
                        [format!("{}: {}", spec.name, (spec.format)(current))]
                    );
                    previous = current;
                }
                let (_, shapes) = tooltip_frame(
                    &ctx,
                    &mut value,
                    spec,
                    vec![pointer(point + Vec2::new(35.0, 0.0), false)],
                    true,
                    true,
                    None,
                );
                assert!(knob_tooltips(&shapes, spec.name).is_empty());
                assert_eq!(value, previous);
            }
        }
    }

    #[test]
    fn knob_tooltips_keep_a_minimum_width_and_grow_for_longer_values_without_wrapping() {
        fn rects(shape: &Shape, output: &mut Vec<Rect>) {
            match shape {
                Shape::Rect(r) => output.push(r.rect),
                Shape::Vec(shapes) => {
                    for shape in shapes {
                        rects(shape, output);
                    }
                }
                _ => {}
            }
        }
        for dragging in [false, true] {
            for scale in [1.0, 1.5] {
                let ctx = egui::Context::default();
                crate::fonts::configure(&ctx);
                ctx.set_pixels_per_point(scale);
                ctx.all_styles_mut(|style| {
                    style.interaction.tooltip_delay = if dragging { 60.0 } else { 0.0 };
                    style.interaction.tooltip_grace_time = 0.0;
                });
                let spec = KnobSpec::new("Value", 0.0..=1.0, 0.0, 0.01).format(|value| {
                    if value < 0.5 {
                        "1 ms".into()
                    } else {
                        "12345678901234567890.123 milliseconds".into()
                    }
                });
                let mut value = 0.0;
                let point = tooltip_frame(&ctx, &mut value, spec, vec![], true, true, None)
                    .0
                    .rect
                    .center();
                let mut events = vec![egui::Event::PointerMoved(point)];
                if dragging {
                    events.push(pointer(point, true));
                }
                tooltip_frame(&ctx, &mut value, spec, events, true, true, None);
                let mut widths = Vec::new();
                for (next_value, offset) in [(0.0, 35.0), (0.1, 40.0), (1.0, 120.0), (0.2, 35.0)] {
                    if dragging {
                        tooltip_frame(
                            &ctx,
                            &mut value,
                            spec,
                            vec![egui::Event::PointerMoved(point + Vec2::new(offset, 0.0))],
                            true,
                            true,
                            None,
                        );
                    } else {
                        value = next_value;
                    }
                    tooltip_frame(&ctx, &mut value, spec, vec![], true, true, None);
                    let (_, shapes) =
                        tooltip_frame(&ctx, &mut value, spec, vec![], true, true, None);
                    let text = shapes
                        .iter()
                        .find_map(|shape| match &shape.shape {
                            Shape::Text(t) if t.galley.text().starts_with("Value:") => Some(t),
                            _ => None,
                        })
                        .expect("visible tooltip value");
                    assert_eq!(text.galley.rows.len(), 1);
                    let name_bounds = text.galley.rect.translate(text.pos.to_vec2());
                    let value_text =
                        tooltip_value_text(&shapes, text).expect("tooltip value column");
                    assert_eq!(value_text.galley.rows.len(), 1);
                    let value_bounds = value_text.galley.rect.translate(value_text.pos.to_vec2());
                    assert!(value_bounds.left() - name_bounds.right() >= TOOLTIP_COLUMN_GAP - 1.0);
                    let bounds = name_bounds.union(value_bounds);
                    let mut frames = Vec::new();
                    for shape in &shapes {
                        rects(&shape.shape, &mut frames);
                    }
                    let popup = frames
                        .into_iter()
                        .filter(|rect| rect.contains_rect(bounds) && rect.height() < 80.0)
                        .min_by(|a, b| a.area().total_cmp(&b.area()))
                        .expect("tooltip frame");
                    assert!(popup.width() >= TOOLTIP_MIN_WIDTH);
                    assert!(popup.width() >= bounds.width());
                    assert!(
                        ((name_bounds.left() - popup.left())
                            - (popup.right() - value_bounds.right()))
                        .abs()
                            < 1.0,
                        "name and right-aligned value must have equal outer padding: {popup:?}, {name_bounds:?}, {value_bounds:?}"
                    );
                    widths.push(popup.width());
                }
                assert!((widths[0] - widths[1]).abs() < 1.0);
                assert!(widths[2] > widths[0] + 20.0);
                assert!((widths[0] - widths[3]).abs() < 1.0);
            }
        }
    }

    #[test]
    fn hover_tooltips_are_concise_even_for_modulated_knobs() {
        for modulated in [false, true] {
            let ctx = egui::Context::default();
            crate::fonts::configure(&ctx);
            ctx.all_styles_mut(|style| {
                style.interaction.tooltip_delay = 0.0;
                style.interaction.tooltip_grace_time = 0.0;
            });
            let marker = ModulationMarker {
                active: true,
                range: [-12.0, 0.0],
                live: [None, None],
                tooltip: "Envelope 1 modulation details".into(),
            };
            let marker = modulated.then_some(&marker);
            let spec = gain_spec();
            let mut value = -6.0;
            let rect = tooltip_frame(&ctx, &mut value, spec, vec![], true, true, marker)
                .0
                .rect;
            tooltip_frame(
                &ctx,
                &mut value,
                spec,
                vec![egui::Event::PointerMoved(rect.center())],
                true,
                true,
                marker,
            );
            tooltip_frame(&ctx, &mut value, spec, vec![], true, true, marker);
            let (_, shapes) = tooltip_frame(&ctx, &mut value, spec, vec![], true, true, marker);
            assert_eq!(
                knob_tooltips(&shapes, spec.name),
                [format!("Gain: {}", (spec.format)(value))]
            );
            assert!(!shapes.iter().any(|shape| matches!(&shape.shape,
                Shape::Text(t) if t.galley.text().contains("Drag up") || t.galley.text().contains("modulation details"))));
        }
    }

    #[test]
    fn active_knob_tooltips_stop_when_disabled_or_the_window_loses_focus() {
        for (enabled, focused) in [(false, true), (true, false)] {
            let ctx = egui::Context::default();
            crate::fonts::configure(&ctx);
            ctx.all_styles_mut(|style| style.interaction.tooltip_delay = 60.0);
            let spec = gain_spec();
            let mut value = 0.0;
            let point = tooltip_frame(&ctx, &mut value, spec, vec![], true, true, None)
                .0
                .rect
                .center();
            tooltip_frame(
                &ctx,
                &mut value,
                spec,
                vec![egui::Event::PointerMoved(point), pointer(point, true)],
                true,
                true,
                None,
            );
            tooltip_frame(
                &ctx,
                &mut value,
                spec,
                vec![egui::Event::PointerMoved(point + Vec2::new(90.0, 0.0))],
                true,
                true,
                None,
            );
            let (_, shapes) = tooltip_frame(&ctx, &mut value, spec, vec![], true, true, None);
            assert!(!knob_tooltips(&shapes, spec.name).is_empty());
            let previous = value;
            let (_, shapes) = tooltip_frame(
                &ctx,
                &mut value,
                spec,
                vec![egui::Event::PointerMoved(point + Vec2::new(120.0, 0.0))],
                enabled,
                focused,
                None,
            );
            assert_eq!(value, previous);
            assert!(knob_tooltips(&shapes, spec.name).is_empty());
        }
    }

    #[test]
    fn scaled_knobs_keep_shared_drag_behavior_and_allocate_the_scaled_face() {
        let mut results = Vec::new();
        for scale in [1.0, 42.0 / CHOICE_SIZE] {
            let ctx = egui::Context::default();
            crate::fonts::configure(&ctx);
            let spec = marked_gain_spec().display_scale(scale);
            let mut value = -12.0;
            let rect = spec_frame(&ctx, &mut value, vec![], Default::default(), spec, true);
            assert!((rect.width() - CHOICE_SIZE * scale).abs() < 0.001);
            let point = rect.center();
            for events in [
                vec![egui::Event::PointerMoved(point), pointer(point, true)],
                vec![egui::Event::PointerMoved(point - Vec2::new(0.0, 10.0))],
                vec![pointer(point - Vec2::new(0.0, 10.0), false)],
            ] {
                spec_frame(&ctx, &mut value, events, Default::default(), spec, true);
            }
            assert!(value > -12.0);
            results.push(value);
        }
        assert_eq!(results[0], results[1]);
    }

    #[test]
    fn scaled_header_knobs_preserve_a_tight_viewport_clip() {
        for scale in [16.0 / SIZE, 22.0 / SIZE, 1.0, 1.5] {
            let ctx = egui::Context::default();
            let rect = Rect::from_min_size(Pos2::new(80.0, 120.0), Vec2::splat(SIZE * scale));
            let mut value = 0.0;
            let mut output = ctx.run_ui(Default::default(), |ui| {
                let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect));
                child.set_clip_rect(rect);
                pan_scaled(&mut child, &mut value, scale);
            });
            let mut paths = 0;
            let mut detail_strokes = 0;
            for shape in &output.shapes {
                if matches!(shape.shape, Shape::Path(_) | Shape::Circle(_)) {
                    let bounds = shape.shape.visual_bounding_rect();
                    assert!(
                        shape.clip_rect.contains_rect(bounds),
                        "{scale}: {bounds:?} clipped by {:?}",
                        shape.clip_rect
                    );
                    paths += 1;
                }
                if let Shape::LineSegment { stroke, .. } = &shape.shape {
                    assert!((stroke.width - 1.0).abs() < 0.001);
                    detail_strokes += 1;
                }
            }
            output.textures_delta.clear();
            assert!(paths > 0);
            assert_eq!(detail_strokes, 2);
        }
    }

    #[test]
    fn unity_gain_and_center_pan_share_the_top_mark() {
        for parameter in [gain_spec(), pan_spec()] {
            assert_eq!(parameter.normalized(0.0), 0.5);
            assert_eq!(parameter.value(0.5), 0.0);
        }
        assert_eq!(gain_spec().value(0.0), daw_unit_core::SILENT_GAIN_DB);
        assert_eq!(gain_spec().value(1.0), 12.0);
        assert_eq!(pan_spec().value(0.0), -1.0);
        assert_eq!(pan_spec().value(1.0), 1.0);
    }

    #[test]
    fn optional_gain_markers_preserve_the_scale_and_drag_adjustment() {
        let mut changes = Vec::new();
        for spec in [gain_spec(), marked_gain_spec()] {
            let ctx = egui::Context::default();
            crate::fonts::configure(&ctx);
            let mut value = -12.0;
            let mut rect = egui::Rect::NOTHING;
            let mut output = ctx.run_ui(Default::default(), |ui| {
                rect = ui.add(Knob::new(&mut value, spec)).rect;
            });
            let marks: Vec<_> = output
                .shapes
                .iter()
                .filter_map(|shape| match &shape.shape {
                    Shape::LineSegment { points, stroke }
                        if (points[1] - rect.center()).length() > OUTER_RADIUS =>
                    {
                        Some((points, stroke))
                    }
                    _ => None,
                })
                .collect();
            assert_eq!(
                marks.len(),
                if spec.reference_values.is_some() {
                    13
                } else {
                    1
                }
            );
            let unity: Vec<_> = marks
                .iter()
                .filter(|(points, _)| {
                    (points[1] - (rect.center() - Vec2::new(0.0, 14.0))).length() < 0.01
                })
                .collect();
            assert_eq!(unity.len(), 1);
            assert_eq!(unity[0].1.width, 1.0);
            assert_eq!(value, -12.0);
            let point = rect.center();
            spec_frame(
                &ctx,
                &mut value,
                vec![egui::Event::PointerMoved(point), pointer(point, true)],
                Default::default(),
                spec,
                true,
            );
            spec_frame(
                &ctx,
                &mut value,
                vec![egui::Event::PointerMoved(point - Vec2::new(0.0, 10.0))],
                Default::default(),
                spec,
                true,
            );
            changes.push(preview(&ctx));
            assert_eq!(spec.value(0.0), daw_unit_core::SILENT_GAIN_DB);
            assert_eq!(spec.value(0.5), 0.0);
            assert_eq!(spec.value(1.0), 12.0);
            output.textures_delta.clear();
        }
        assert!(changes[0] > -12.0);
        assert_eq!(changes[0], changes[1]);
    }

    #[test]
    fn gain_knob_can_enter_and_leave_exact_silence_with_drag_and_keys() {
        let spec = gain_spec();
        let ctx = egui::Context::default();
        let mut value = daw_unit_core::SILENT_GAIN_DB;
        let point = frame(&ctx, &mut value, vec![], Default::default()).center();
        assert_eq!(crate::gain::linear_gain(value), 0.0);
        frame(
            &ctx,
            &mut value,
            vec![egui::Event::PointerMoved(point), pointer(point, true)],
            Default::default(),
        );
        frame(
            &ctx,
            &mut value,
            vec![pointer(point, false)],
            Default::default(),
        );
        let key = |key| egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Default::default(),
        };
        frame(
            &ctx,
            &mut value,
            vec![key(egui::Key::ArrowUp)],
            Default::default(),
        );
        assert!(value < -60.0 && crate::gain::linear_gain(value) > 0.0);
        frame(
            &ctx,
            &mut value,
            vec![key(egui::Key::ArrowDown)],
            Default::default(),
        );
        assert_eq!(crate::gain::linear_gain(value), 0.0);
        let ctx = egui::Context::default();
        let point = frame(&ctx, &mut value, vec![], Default::default()).center();
        frame(
            &ctx,
            &mut value,
            vec![egui::Event::PointerMoved(point), pointer(point, true)],
            Default::default(),
        );
        frame(
            &ctx,
            &mut value,
            vec![egui::Event::PointerMoved(point - Vec2::new(0.0, 10.0))],
            Default::default(),
        );
        let audible = preview(&ctx);
        assert!(audible < 0.0 && crate::gain::linear_gain(audible) > 0.0);
        assert_eq!(value, daw_unit_core::SILENT_GAIN_DB);
        frame(
            &ctx,
            &mut value,
            vec![egui::Event::PointerMoved(point + Vec2::new(0.0, 200.0))],
            Default::default(),
        );
        assert_eq!(preview(&ctx), daw_unit_core::SILENT_GAIN_DB);
        let mut previous = -1.0;
        for index in 0..=1000 {
            let position = index as f32 / 1000.0;
            let gain = spec.value(position);
            assert!(crate::gain::linear_gain(gain) >= previous);
            assert!((spec.normalized(gain) - position).abs() < 0.00001);
            previous = crate::gain::linear_gain(gain);
        }
    }

    #[test]
    fn gain_drag_uses_incremental_motion_and_shift_reduces_sensitivity() {
        let mut results = Vec::new();
        for fine in [false, true] {
            let ctx = egui::Context::default();
            let mut value = 0.0;
            let modifiers = egui::Modifiers {
                shift: fine,
                ..Default::default()
            };
            let start = frame(&ctx, &mut value, vec![], modifiers).center();
            frame(
                &ctx,
                &mut value,
                vec![egui::Event::PointerMoved(start), pointer(start, true)],
                modifiers,
            );
            let end = start - Vec2::new(0.0, 30.0);
            frame(
                &ctx,
                &mut value,
                vec![egui::Event::PointerMoved(end)],
                modifiers,
            );
            let dragged = preview(&ctx);
            assert!(dragged > 0.0);
            frame(&ctx, &mut value, vec![], modifiers);
            assert_eq!(preview(&ctx), dragged);
            assert_eq!(value, 0.0);
            frame(&ctx, &mut value, vec![pointer(end, false)], modifiers);
            assert_eq!(value, dragged);
            results.push(value);
        }
        assert!(results[1] < results[0]);
    }

    #[test]
    fn knob_release_applies_the_last_movement_and_escape_discards_the_preview() {
        for cancel in [false, true] {
            let ctx = egui::Context::default();
            let mut saved = 0.0;
            let input = egui::Modifiers::NONE;
            let start = frame(&ctx, &mut saved, vec![], input).center();
            frame(
                &ctx,
                &mut saved,
                vec![egui::Event::PointerMoved(start), pointer(start, true)],
                input,
            );
            let held = start - Vec2::Y * 15.0;
            frame(
                &ctx,
                &mut saved,
                vec![egui::Event::PointerMoved(held)],
                input,
            );
            let draft = preview(&ctx);
            assert_eq!(saved, 0.0);
            if cancel {
                frame(
                    &ctx,
                    &mut saved,
                    vec![egui::Event::Key {
                        key: egui::Key::Escape,
                        physical_key: None,
                        pressed: true,
                        repeat: false,
                        modifiers: input,
                    }],
                    input,
                );
            }
            let release = held - Vec2::Y * 15.0;
            frame(
                &ctx,
                &mut saved,
                vec![egui::Event::PointerMoved(release), pointer(release, false)],
                input,
            );
            if cancel {
                assert_eq!(saved, 0.0);
            } else {
                assert!(saved > draft);
            }
            let committed = saved;
            frame(&ctx, &mut saved, vec![], input);
            assert_eq!(saved, committed);
        }
    }

    #[test]
    fn envelope_time_shift_drags_are_continuous_and_hundred_times_finer() {
        use daw_unit_core::ModulationParameter as Parameter;
        for parameter in [
            Parameter::EnvelopeAttack,
            Parameter::EnvelopeDecay,
            Parameter::EnvelopeRelease,
        ] {
            let spec = crate::parameter_knobs::destination(parameter);
            assert_eq!(
                crate::parameter_knobs::amount(parameter).fine_drag_sensitivity,
                DEFAULT_FINE_DRAG_SENSITIVITY
            );
            for initial in [0.0, 100.0, 209.5, 5000.0] {
                let ctx = egui::Context::default();
                crate::fonts::configure(&ctx);
                let mut value = initial;
                let normal = egui::Modifiers::default();
                let fine = egui::Modifiers::SHIFT;
                let start = spec_frame(&ctx, &mut value, vec![], normal, spec, true).center();
                spec_frame(
                    &ctx,
                    &mut value,
                    vec![egui::Event::PointerMoved(start), pointer(start, true)],
                    normal,
                    spec,
                    true,
                );
                let point = start - Vec2::new(0.0, 8.0);
                spec_frame(
                    &ctx,
                    &mut value,
                    vec![egui::Event::PointerMoved(point)],
                    normal,
                    spec,
                    true,
                );
                let before = preview(&ctx);
                spec_frame(&ctx, &mut value, vec![], fine, spec, true);
                assert_eq!(preview(&ctx), before, "pressing Shift must not jump");
                let point = point - Vec2::new(0.0, 1.0);
                spec_frame(
                    &ctx,
                    &mut value,
                    vec![egui::Event::PointerMoved(point)],
                    fine,
                    spec,
                    true,
                );
                let fine_delta = spec.normalized(preview(&ctx)) - spec.normalized(before);
                assert!(preview(&ctx) > before);
                let before = preview(&ctx);
                spec_frame(&ctx, &mut value, vec![], fine, spec, true);
                assert_eq!(
                    preview(&ctx),
                    before,
                    "idle frames must not repeat movement"
                );
                spec_frame(&ctx, &mut value, vec![], normal, spec, true);
                assert_eq!(preview(&ctx), before, "releasing Shift must not jump");
                let point = point - Vec2::new(0.0, 1.0);
                spec_frame(
                    &ctx,
                    &mut value,
                    vec![egui::Event::PointerMoved(point)],
                    normal,
                    spec,
                    true,
                );
                let normal_delta = spec.normalized(preview(&ctx)) - spec.normalized(before);
                assert!((fine_delta / normal_delta - 0.01).abs() < 0.0001);
                spec_frame(
                    &ctx,
                    &mut value,
                    vec![pointer(point, false)],
                    normal,
                    spec,
                    true,
                );
            }
        }
    }

    #[test]
    fn double_click_resets_gain_to_unity() {
        let ctx = egui::Context::default();
        let mut value = -6.0;
        let pos = frame(&ctx, &mut value, vec![], Default::default()).center();
        for _ in 0..2 {
            frame(
                &ctx,
                &mut value,
                vec![egui::Event::PointerMoved(pos), pointer(pos, true)],
                Default::default(),
            );
            frame(
                &ctx,
                &mut value,
                vec![pointer(pos, false)],
                Default::default(),
            );
        }
        assert_eq!(value, 0.0);
    }
    #[test]
    fn stepped_knobs_accumulate_slow_motion_and_shift_can_change_without_a_jump() {
        let ctx = egui::Context::default();
        let spec = KnobSpec::new("Waveform", 0.0..=3.0, 0.0, 1.0).stepped(1.0);
        let mut value = 0.0;
        let start = spec_frame(&ctx, &mut value, vec![], Default::default(), spec, true).center();
        spec_frame(
            &ctx,
            &mut value,
            vec![egui::Event::PointerMoved(start), pointer(start, true)],
            Default::default(),
            spec,
            true,
        );
        for distance in 1..=20 {
            let point = start - Vec2::new(0.0, distance as f32 * 2.0);
            spec_frame(
                &ctx,
                &mut value,
                vec![egui::Event::PointerMoved(point)],
                Default::default(),
                spec,
                true,
            );
            assert_eq!(value, 0.0);
        }
        assert_eq!(
            preview(&ctx),
            1.0,
            "small per-frame drags must accumulate across a detent"
        );
        let fine = egui::Modifiers::SHIFT;
        spec_frame(&ctx, &mut value, vec![], fine, spec, true);
        assert_eq!(preview(&ctx), 1.0);
        let end = start - Vec2::new(0.0, 70.0);
        spec_frame(
            &ctx,
            &mut value,
            vec![egui::Event::PointerMoved(end)],
            fine,
            spec,
            true,
        );
        assert_eq!(preview(&ctx), 1.0);
        spec_frame(
            &ctx,
            &mut value,
            vec![pointer(end, false)],
            fine,
            spec,
            true,
        );
        spec_frame(&ctx, &mut value, vec![], Default::default(), spec, true);
        assert_eq!(value, 1.0);
    }

    #[test]
    fn stepped_keyboard_values_clamp_reset_and_ignore_disabled_input() {
        for spec in [
            KnobSpec::new("Waveform", 0.0..=3.0, 0.0, 1.0).stepped(1.0),
            KnobSpec::new("Stretch mode", 0.0..=2.0, 0.0, 1.0)
                .three_way_labels("Off", "Time", "Bars"),
            KnobSpec::new("Rate mode", 0.0..=1.0, 1.0, 1.0).two_way_labels("Hz", "Note"),
            KnobSpec::new("Pitch", -48.0..=48.0, 0.0, 1.0)
                .stepped(1.0)
                .bipolar(),
        ] {
            let ctx = egui::Context::default();
            crate::fonts::configure(&ctx);
            let mut value = spec.max;
            let point =
                spec_frame(&ctx, &mut value, vec![], Default::default(), spec, true).center();
            spec_frame(
                &ctx,
                &mut value,
                vec![egui::Event::PointerMoved(point), pointer(point, true)],
                Default::default(),
                spec,
                true,
            );
            spec_frame(
                &ctx,
                &mut value,
                vec![pointer(point, false)],
                Default::default(),
                spec,
                true,
            );
            let key = |key, pressed| egui::Event::Key {
                key,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers: Default::default(),
            };
            spec_frame(
                &ctx,
                &mut value,
                vec![key(egui::Key::ArrowUp, true)],
                Default::default(),
                spec,
                true,
            );
            assert_eq!(value, spec.max);
            spec_frame(
                &ctx,
                &mut value,
                vec![
                    key(egui::Key::ArrowUp, false),
                    key(egui::Key::ArrowDown, true),
                ],
                Default::default(),
                spec,
                true,
            );
            assert_eq!(value, spec.max - 1.0);
            spec_frame(
                &ctx,
                &mut value,
                vec![key(egui::Key::ArrowDown, false)],
                Default::default(),
                spec,
                true,
            );
            spec_frame(
                &ctx,
                &mut value,
                vec![key(egui::Key::ArrowDown, true)],
                Default::default(),
                spec,
                false,
            );
            assert_eq!(value, spec.max - 1.0);
            let ctx = egui::Context::default();
            crate::fonts::configure(&ctx);
            let point =
                spec_frame(&ctx, &mut value, vec![], Default::default(), spec, true).center();
            for _ in 0..2 {
                spec_frame(
                    &ctx,
                    &mut value,
                    vec![egui::Event::PointerMoved(point), pointer(point, true)],
                    Default::default(),
                    spec,
                    true,
                );
                spec_frame(
                    &ctx,
                    &mut value,
                    vec![pointer(point, false)],
                    Default::default(),
                    spec,
                    true,
                );
            }
            assert_eq!(value, spec.reset);
        }
    }

    #[test]
    fn waveform_drag_wraps_for_multiple_turns_in_both_directions() {
        let ctx = egui::Context::default();
        let spec = waveform_spec();
        let choices = daw_unit_core::Waveform::ALL.len() as i32;
        let step_distance = 150.0 / choices as f32;
        let two_turns = 2 * choices;
        let mut value = 0.0;
        let point = spec_frame(&ctx, &mut value, vec![], Default::default(), spec, true).center();
        spec_frame(
            &ctx,
            &mut value,
            vec![egui::Event::PointerMoved(point), pointer(point, true)],
            Default::default(),
            spec,
            true,
        );
        for index in (1..=two_turns).chain((-two_turns..two_turns).rev()) {
            let pos = point - Vec2::Y * (index as f32 * step_distance);
            spec_frame(
                &ctx,
                &mut value,
                vec![egui::Event::PointerMoved(pos)],
                Default::default(),
                spec,
                true,
            );
            assert_eq!(preview(&ctx), index.rem_euclid(choices) as f32);
        }
        let pos = point + Vec2::new(0.0, 300.0);
        spec_frame(&ctx, &mut value, vec![], egui::Modifiers::SHIFT, spec, true);
        assert_eq!(
            preview(&ctx),
            0.0,
            "changing Shift must not jump to another choice"
        );
        let end = pos - Vec2::Y * (10.0 * step_distance);
        spec_frame(
            &ctx,
            &mut value,
            vec![egui::Event::PointerMoved(end)],
            egui::Modifiers::SHIFT,
            spec,
            true,
        );
        assert_eq!(preview(&ctx), 1.0);
        spec_frame(
            &ctx,
            &mut value,
            vec![pointer(end, false)],
            egui::Modifiers::SHIFT,
            spec,
            true,
        );
        spec_frame(&ctx, &mut value, vec![], Default::default(), spec, true);
        assert_eq!(value, 1.0, "release must preserve the selected waveform");
    }

    #[test]
    fn waveform_arrow_keys_wrap_and_disabled_input_cannot_change_the_choice() {
        let ctx = egui::Context::default();
        let spec = waveform_spec();
        let choices = daw_unit_core::Waveform::ALL.len() as i32;
        let mut value = 0.0;
        let point = spec_frame(&ctx, &mut value, vec![], Default::default(), spec, true).center();
        spec_frame(
            &ctx,
            &mut value,
            vec![egui::Event::PointerMoved(point), pointer(point, true)],
            Default::default(),
            spec,
            true,
        );
        spec_frame(
            &ctx,
            &mut value,
            vec![pointer(point, false)],
            Default::default(),
            spec,
            true,
        );
        let key = |key, pressed| egui::Event::Key {
            key,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: Default::default(),
        };
        for (key_code, direction) in [(egui::Key::ArrowLeft, -1_i32), (egui::Key::ArrowRight, 1)] {
            let initial = value as i32;
            for index in 1..=2 * choices + 1 {
                spec_frame(
                    &ctx,
                    &mut value,
                    vec![key(key_code, true)],
                    Default::default(),
                    spec,
                    true,
                );
                assert_eq!(
                    value,
                    (initial + direction * index).rem_euclid(choices) as f32
                );
                spec_frame(
                    &ctx,
                    &mut value,
                    vec![key(key_code, false)],
                    Default::default(),
                    spec,
                    true,
                );
            }
        }
        let previous = value;
        spec_frame(
            &ctx,
            &mut value,
            vec![key(egui::Key::ArrowLeft, true)],
            Default::default(),
            spec,
            false,
        );
        assert_eq!(value, previous);
        let ctx = egui::Context::default();
        value = (choices - 1) as f32;
        let point = spec_frame(&ctx, &mut value, vec![], Default::default(), spec, true).center();
        for _ in 0..2 {
            spec_frame(
                &ctx,
                &mut value,
                vec![egui::Event::PointerMoved(point), pointer(point, true)],
                Default::default(),
                spec,
                true,
            );
            spec_frame(
                &ctx,
                &mut value,
                vec![pointer(point, false)],
                Default::default(),
                spec,
                true,
            );
        }
        assert_eq!(value, 0.0);
    }
    #[test]
    fn modulation_decoration_keeps_base_value_and_separates_marker_clicks_from_knob_drags() {
        for enabled in [true, false] {
            let ctx = egui::Context::default();
            crate::fonts::configure(&ctx);
            let marker = ModulationMarker {
                active: true,
                range: [-24.0, 0.0],
                live: [Some(-18.0), None],
                tooltip: "Envelope 1".into(),
            };
            let mut value = -6.0;
            let mut open = false;
            let mut rect = Rect::NOTHING;
            let mut draw = |events| {
                let mut output = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::splat(300.0))),
                        events,
                        ..Default::default()
                    },
                    |ui| {
                        rect = ui
                            .add_enabled(
                                enabled,
                                Knob::new(&mut value, marked_gain_spec())
                                    .modulated(Some(&marker), &mut open),
                            )
                            .rect;
                    },
                );
                output.textures_delta.clear();
                (rect, output.shapes)
            };
            let (rect, shapes) = draw(vec![]);
            let live = rect.center()
                + Vec2::angled(0.75 * PI + marked_gain_spec().normalized(-18.0) * 1.5 * PI) * 16.0;
            assert!(shapes.iter().any(|s| matches!(&s.shape,Shape::Circle(c) if c.radius==2.0 && c.center.distance(live)<1e-4)));
            let point = modulation_marker_rect(rect).center();
            draw(vec![egui::Event::PointerMoved(point), pointer(point, true)]);
            draw(vec![egui::Event::PointerMoved(
                point + Vec2::new(0.0, -20.0),
            )]);
            draw(vec![pointer(point, false)]);
            assert_eq!(value, -6.0);
            // Draw a clean press/release after the moved gesture.
            let mut draw = |events| {
                let mut out = ctx.run_ui(
                    egui::RawInput {
                        events,
                        ..Default::default()
                    },
                    |ui| {
                        ui.add_enabled(
                            enabled,
                            Knob::new(&mut value, marked_gain_spec())
                                .modulated(Some(&marker), &mut open),
                        );
                    },
                );
                out.textures_delta.clear();
            };
            draw(vec![egui::Event::PointerMoved(point), pointer(point, true)]);
            draw(vec![pointer(point, false)]);
            assert_eq!(open, enabled);
            assert_eq!(value, -6.0);
        }
    }
}
