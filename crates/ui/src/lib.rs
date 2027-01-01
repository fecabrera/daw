mod hosted_panel;
mod hosting;
mod plugin_settings;
pub use daw_project::recovery::default_root as midi_recovery_root;
pub use hosting::{PluginRequest, PluginSnapshot};
mod midi;
use daw_recording as midi_service;
pub use midi::Preferences as MidiPreferences;
pub const APP_NAME: &str = "SoundDesk";
pub use daw_recording::{MidiBackend, MidiConnectError, MidiDevice, MidiIngress};
pub use transport_controls::TransportAction;
mod bounce;
mod graph_preview;
mod time_signature_control;
mod view_panels;
pub use view_panels::ViewPanel;
mod ambient_reverb_panel;
mod loudness_panel;
mod plate_reverb_panel;
mod shimmer_reverb_panel;
pub use daw_media::{configure_preparation_cache, preparation_cache_directory};
mod audio_edits;
mod audio_preparation;
mod background_audio;
mod clip_delete;
mod clipboard_shortcuts;
pub use clipboard_shortcuts::ClipboardAction;
mod clip_fades;
mod clip_lane;
mod clip_marquee;
mod clip_menu;
mod diagnostic_details;
mod menus;
mod normalize;
mod unit_output_meter;
mod unit_power;
pub use clip_menu::ClipMenuAction;
mod audio_editor;
mod clip_paint;
mod clip_settings;
mod compound_waveform;
mod editor_toolbar;
mod editor_transients;
mod editor_viewport;
mod fit_viewport;
mod history;
mod looping;
mod midi_editor;
mod midi_editor_panel;
mod midi_pattern_headers;
mod placement;
mod portion;
mod range_selection;
mod recording_preview;
mod regular_save;
mod separation_models;
mod source_cleanup;
mod source_tempo;
mod sources_panel;
pub use history::HistoryAction;
mod granulizer_panel;
mod noise_panel;
mod oscillator_controls;
mod oscillator_preview;
mod resize;
mod sampler_panel;
mod stretch;
mod track_groups;
mod track_selection;
mod track_sends;
mod trim;
use daw_core::{Clip, Edit, Id};
#[cfg(test)]
use daw_core::{frames, seconds};
use daw_media::ExportSettings;
use daw_output::AudioOutput;
use daw_project::Session;
use egui::{Pos2, Rect, Sense, Stroke, StrokeKind, Vec2};
use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    sync::{atomic::Ordering, mpsc},
    time::Duration,
};

mod amplitude_panel;
#[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux", test))]
mod application_menu;
mod audio_sidechain;
mod audio_sidechain_graph;
mod auto_filter_panel;
mod beat_editor;
mod beat_grid;
mod beat_thumbnail;
mod bitcrusher_panel;
mod catalog;
mod chord_audition;
mod chords_catalog;
mod chorus_panel;
mod collection;
mod compressor_panel;
pub mod dialogs;
mod direction_mixer_panel;
mod drag;
mod drive_panel;
mod drive_v2_panel;
mod effects_catalog;
mod effects_panel;
pub use effects_panel::{EffectsMenuAction, EffectsMenuAvailability, EffectsMenuFolder};
mod effects_reorder;
mod envelope_panel;
mod equalizer_panel;
mod exciter_panel;
mod export_dialog;
mod export_status;
pub mod faders;
mod file_drop;
pub mod fonts;
mod harmonic_lift_panel;
pub mod icons;
mod instrument_catalog;
mod instrument_component_drag;
mod instrument_main;
mod instrument_panel;
mod instrument_selection;
mod instrument_workspace;
mod job_report;
pub mod knobs;
mod lane_toolbar;
mod layer_effects;
mod lfo_controls;
mod lfo_panel;
mod limiter_panel;
mod lower_pane;
mod macro_panel;
pub mod meters;
mod mix_controls;
mod mixer;
mod modulation_panel;
mod ott_panel;
mod parameter_knobs;
mod project_display;
mod saturator_panel;
mod separation;
mod stereo_spread_panel;
mod strip_reorder;
mod timeline_toolbar;
mod timeline_workspace;
#[cfg(test)]
mod track_browser;
mod track_overview;
mod track_rows;
mod track_selector;
mod transient_shaper_panel;
mod transport_controls;
pub use mixer::ViewMode;
mod arrangement;
mod audio_settings;
mod desktop_window;
mod musical_time;
mod page_frame;
pub mod panels;
pub use desktop_window::{DesktopPicker, DesktopWindow};
mod project_name_dialog;
mod project_prompt;
mod project_settings;
pub mod rows;
mod selection_focus;
mod selection_shortcuts;
pub use selection_shortcuts::{SELECT_ALL_SHORTCUT, take_select_all_shortcut};
pub mod settings;
mod settings_window;
pub use settings_window::SettingsPicker;
pub mod theme;
mod theme_files;
#[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux", test))]
pub mod titlebar;
pub mod toolbars;
mod unit_selection;
mod waveforms;
#[cfg(target_os = "macos")]
pub mod window_drag;
mod worker_result;

const TRACK_WIDTH: f32 = panels::ControlPanel::WIDTH;
const TRACK_LANE_GAP: f32 = 16.0;
const TIMELINE_HEADER_SPAN: f32 = TRACK_WIDTH + TRACK_LANE_GAP;
const ROW_HEIGHT: f32 = toolbars::CONTROL_HEIGHT + 4.0 + knobs::SIZE + 14.0;
const MASTER_HEIGHT: f32 = knobs::SIZE + 14.0;
const RULER_HEIGHT: f32 = toolbars::HEIGHT;
const SCROLLBAR_HEIGHT: f32 = 15.0;
const MIN_ZOOM: f32 = 1.0;
const MAX_ZOOM: f32 = 3000.0;

fn placement_start(
    project: &daw_core::Project,
    raw: i128,
    length: u64,
    track: Option<Id>,
    ignore: Option<Id>,
    snap_zoom: Option<f32>,
) -> u64 {
    let start = raw.clamp(0, i128::from(u64::MAX - length)) as u64;
    let Some(zoom) = snap_zoom.filter(|_| raw == i128::from(start)) else {
        return start;
    };
    let anchors = project
        .tracks
        .iter()
        .filter(|candidate| Some(candidate.id) == track)
        .flat_map(|track| &track.clips)
        .filter(|clip| Some(clip.id) != ignore)
        .flat_map(|clip| [clip.start_frame, clip.end()]);
    musical_time::Timeline::at_sample_rate(project.tempo_bpm, zoom, 0.0, project.sample_rate_hz)
        .with_time_signature(project.time_signature)
        .with_clock(std::sync::Arc::new(
            project.musical_clock().expect("validated timing"),
        ))
        .snap_range(start, length, anchors)
}

fn paint_clip_drag_ghost(
    painter: &egui::Painter,
    block: Rect,
    valid: bool,
    content: impl FnOnce(&egui::Painter),
) {
    let mut ghost = painter.clone();
    ghost.multiply_opacity(0.75);
    content(&ghost);
    let color = if valid {
        theme::accent(painter.ctx())
    } else {
        theme::palette(painter.ctx()).error
    };
    painter.extend(clip_ghost_outline(block, painter.clip_rect(), color));
}

fn clip_ghost_outline(block: Rect, visible: Rect, color: egui::Color32) -> Vec<egui::Shape> {
    if !block.intersects(visible) {
        return Vec::new();
    }
    // Extend outside the visible area so cropped clips keep straight edges
    // without generating dashes across the entire offscreen clip.
    let block = block.intersect(visible.expand(14.0));
    let mut path = Vec::new();
    egui::epaint::tessellator::path::rounded_rectangle(
        &mut path,
        block.shrink(1.0_f32.min(block.width() * 0.25)),
        egui::epaint::CornerRadiusF32::same(f32::from(clip_paint::CORNER_RADIUS) - 1.0),
    );
    if let Some(first) = path.first().copied() {
        path.push(first);
    }
    egui::Shape::dashed_line(&path, Stroke::new(2.0, color), 4.0, 3.0)
}

const NUMERIC_WIDTH: f32 = 36.0;

/// Single-line numeric text plus TextEdit's standard two-point top/bottom margins.
fn numeric_field_height(ui: &egui::Ui) -> f32 {
    let font = fonts::numeric(egui::TextStyle::Small.resolve(ui.style()).size);
    let line_height =
        ui.fonts_mut(|fonts| fonts.row_height(&font)) + ui.spacing().extra_text_line_spacing;
    let mut job =
        egui::text::LayoutJob::simple_singleline("0.00".into(), font, egui::Color32::WHITE);
    for section in &mut job.sections {
        section.format.line_height = Some(line_height);
    }
    ui.fonts_mut(|fonts| fonts.layout_job(job))
        .size()
        .y
        .max(line_height)
        + 4.0
}

fn numeric_field(
    ui: &mut egui::Ui,
    text: &mut String,
    tooltip: &str,
    editable: bool,
) -> egui::Response {
    ui.add(
        egui::TextEdit::singleline(text)
            // Editable values and click-only held peaks use the same frame,
            // independent of the TextEdit interaction state.
            .frame(
                egui::Frame::new()
                    .fill(theme::palette(ui.ctx()).input)
                    .corner_radius(5)
                    .inner_margin(egui::Margin::symmetric(4, 2)),
            )
            .text_color(theme::palette(ui.ctx()).text)
            .font(fonts::numeric(
                egui::TextStyle::Small.resolve(ui.style()).size,
            ))
            .horizontal_align(egui::Align::Center)
            .desired_width(NUMERIC_WIDTH)
            .interactive(editable),
    )
    .on_hover_text(daw_unit_ui::tooltips::parameter(tooltip, text.as_str()))
}

fn numeric_input(ui: &mut egui::Ui, text: &mut String, tooltip: &str) -> egui::Response {
    numeric_field(ui, text, tooltip, true)
}

#[derive(PartialEq, Eq)]
enum InlineEditAction {
    Commit,
    Cancel,
}

fn inline_edit_action(ui: &mut egui::Ui, response: &egui::Response) -> Option<InlineEditAction> {
    if !ui.is_enabled() || !ui.input(|input| input.focused) {
        return Some(InlineEditAction::Cancel);
    }
    if response.has_focus() || response.lost_focus() {
        let (cancel, commit) = ui.input_mut(|input| {
            (
                input.consume_key(egui::Modifiers::NONE, egui::Key::Escape),
                input.consume_key(egui::Modifiers::NONE, egui::Key::Enter),
            )
        });
        if cancel {
            return Some(InlineEditAction::Cancel);
        }
        // Single-line inputs also lose focus on Enter. Commit takes precedence.
        if commit {
            return Some(InlineEditAction::Commit);
        }
        if response.lost_focus() {
            return Some(InlineEditAction::Cancel);
        }
    }
    None
}

#[cfg(test)]
fn transport_time(frame: u64) -> String {
    transport_time_at_rate(frame, daw_core::SAMPLE_RATE)
}

fn transport_time_at_rate(frame: u64, sample_rate_hz: u32) -> String {
    let rate = u64::from(sample_rate_hz);
    let total_seconds = frame / rate;
    let hours = total_seconds / 3600;
    let minutes = total_seconds / 60 % 60;
    let seconds = total_seconds % 60;
    let hundredths = frame % rate * 100 / rate;
    format!("{hours:02}h{minutes:02}m{seconds:02}.{hundredths:02}s")
}

struct MonitorResponse {
    response: egui::Response,
    digit_bounds: Vec<Rect>,
    text: String,
}

fn transport_monitor_width(
    ui: &egui::Ui,
    text: &str,
    minimum_digits: usize,
    font: &egui::FontId,
) -> (f32, f32) {
    // Digits share a fixed advance; unit letters and punctuation keep theirs.
    let digit_count = text.chars().filter(char::is_ascii_digit).count();
    let digit_slots = digit_count.max(minimum_digits);
    ui.fonts_mut(|fonts| {
        let digit_width = "0123456789"
            .chars()
            .map(|c| fonts.glyph_width(font, c))
            .fold(0.0_f32, f32::max)
            .ceil();
        let unit_width: f32 = text
            .chars()
            .filter(|character| !character.is_ascii_digit())
            .map(|c| {
                fonts
                    .layout(
                        c.to_string(),
                        font.clone(),
                        egui::Color32::PLACEHOLDER,
                        f32::INFINITY,
                    )
                    .size()
                    .x
            })
            .sum();
        (
            digit_width,
            digit_slots as f32 * digit_width + unit_width + 2.0 * f32::from(theme::TOOLBAR_PADDING),
        )
    })
}
fn transport_monitor_control(
    ui: &mut egui::Ui,
    text: &str,
    tooltip: &str,
    minimum_digits: usize,
    sense: Sense,
) -> MonitorResponse {
    let font = fonts::semibold(13.0);
    let colors = theme::palette(ui.ctx());
    let digit_count = text.chars().filter(char::is_ascii_digit).count();
    let digit_slots = digit_count.max(minimum_digits);
    let (digit_width, field_width) = transport_monitor_width(ui, text, minimum_digits, &font);
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(field_width, ui.spacing().interact_size.y), sense);
    response
        .widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, ui.is_enabled(), text));
    let response = response.on_hover_text(daw_unit_ui::tooltips::parameter(tooltip, text));
    let painter = ui.painter().with_clip_rect(rect);
    let mut x = rect.left()
        + f32::from(theme::TOOLBAR_PADDING)
        + (digit_slots - digit_count) as f32 * digit_width;
    let mut digit_bounds: Vec<Rect> = Vec::new();
    let mut in_digits = false;
    for character in text.chars() {
        let is_digit = character.is_ascii_digit();
        let color = if is_digit {
            colors.text
        } else {
            colors.time_unit
        };
        let galley = painter.layout_no_wrap(character.to_string(), font.clone(), color);
        let width = if is_digit {
            digit_width
        } else {
            galley.size().x
        };
        if is_digit {
            if in_digits {
                digit_bounds.last_mut().unwrap().max.x = x + width;
            } else {
                digit_bounds.push(Rect::from_min_max(
                    Pos2::new(x, rect.top()),
                    Pos2::new(x + width, rect.bottom()),
                ));
            }
        }
        in_digits = is_digit;
        painter.galley(
            Pos2::new(
                x + (width - galley.size().x) / 2.0,
                rect.center().y - galley.size().y / 2.0,
            ),
            galley,
            color,
        );
        x += width;
    }
    if let Some(first) = digit_bounds.first_mut() {
        first.min.x = rect.left();
    }
    if let Some(last) = digit_bounds.last_mut() {
        last.max.x = rect.right();
    }
    MonitorResponse {
        response,
        digit_bounds,
        text: text.to_owned(),
    }
}

enum Job {
    AudioSettings(Session),
    PreparedEdit {
        session: Session,
        placement: Option<(Id, Vec<Id>)>,
        layer_selection: Option<(Id, Id, HashSet<Id>)>,
    },
    Loaded(Session, bool),
    Document(daw_project::ProjectDocument),
    Saved(daw_project::SavedSession),
    Exported(Vec<String>),
    Separated(daw_project::PreparedSeparation),
    Normalized(Vec<Edit>),
    Bounced(
        Box<
            Result<
                (daw_project::PreparedBounce, daw_project::SessionHistory),
                daw_project::BounceError,
            >,
        >,
    ),
    BounceCleaned(Option<String>),
    ModelValidated(Result<daw_project::SeparationModelInfo, String>),
    SourcesCleaned(
        Id,
        Box<daw_project::Result<Option<daw_project::SourceCleanup>>>,
    ),
    CollectionPreflight(
        Id,
        Result<daw_project::source_collection::CollectionPreflight, String>,
    ),
    Collected(
        Id,
        Result<daw_project::source_collection::CollectionOutcome, String>,
    ),
}

enum Action {
    Recovery(Box<daw_project::recovery::RecoveryEntry>, bool),
    New,
    Open(PathBuf),
    CloseProject,
    CloseWindow,
    InstallUpdate,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileAction {
    New,
    Open,
    Import,
    Save,
    SaveAs,
    CollectSources,
    CleanUpSources,
    Export,
    CloseProject,
}
impl FileAction {
    pub const ALL: [Self; 9] = [
        Self::New,
        Self::Open,
        Self::Import,
        Self::Save,
        Self::SaveAs,
        Self::Export,
        Self::CollectSources,
        Self::CleanUpSources,
        Self::CloseProject,
    ];

    pub const PROJECT_MENU: &'static str = "Project";
    pub const OPEN_RECENT_MENU: &'static str = "Open recent";
    pub const PROJECT_SETTINGS: &'static str = "Settings";
    pub const PROJECT_SOURCE_ACTIONS: [Self; 2] = [Self::CollectSources, Self::CleanUpSources];

    pub fn label(self) -> &'static str {
        match self {
            Self::New => "New project",
            Self::Open => "Open…",
            Self::Import => "Import WAV…",
            Self::Save => "Save",
            Self::SaveAs => "Save as…",
            Self::CollectSources => "Collect sources",
            Self::CleanUpSources => "Clean up sources",
            Self::Export => "Export…",
            Self::CloseProject => "Close project",
        }
    }

    pub fn shortcut(self) -> Option<egui::KeyboardShortcut> {
        let (key, shift) = match self {
            Self::New => (egui::Key::N, false),
            Self::Open => (egui::Key::O, false),
            Self::Import => (egui::Key::I, true),
            Self::Save => (egui::Key::S, false),
            Self::SaveAs => (egui::Key::S, true),
            Self::CollectSources | Self::CleanUpSources => return None,
            Self::Export => (egui::Key::E, true),
            Self::CloseProject => (egui::Key::W, false),
        };
        Some(egui::KeyboardShortcut::new(
            egui::Modifiers {
                shift,
                ..egui::Modifiers::COMMAND
            },
            key,
        ))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClipAction {
    Bounce,
    Copy,
    Paste,
    Split,
    Merge,
}
impl ClipAction {
    pub const ALL: [Self; 5] = [
        Self::Copy,
        Self::Paste,
        Self::Split,
        Self::Merge,
        Self::Bounce,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Copy => "Copy",
            Self::Paste => "Paste",
            Self::Split => "Split at playhead",
            Self::Merge => "Merge",
            Self::Bounce => "Bounce clips",
        }
    }

    pub fn shortcut(self) -> egui::KeyboardShortcut {
        egui::KeyboardShortcut::new(
            egui::Modifiers::COMMAND,
            match self {
                Self::Copy => egui::Key::C,
                Self::Paste => egui::Key::V,
                Self::Split => egui::Key::T,
                Self::Merge => egui::Key::J,
                Self::Bounce => egui::Key::B,
            },
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrackAction {
    Bounce,
    Group,
    Ungroup,
    Add,
    AddMidi,
    AddBeat,
    AddGroup,
    AddReturn,
    AddSubtrack,
    Mute,
    Solo,
    Rename,
    Duplicate,
    Delete,
}
impl TrackAction {
    pub const ALL: [Self; 14] = [
        Self::Add,
        Self::AddMidi,
        Self::AddBeat,
        Self::AddGroup,
        Self::AddReturn,
        Self::AddSubtrack,
        Self::Rename,
        Self::Duplicate,
        Self::Bounce,
        Self::Group,
        Self::Ungroup,
        Self::Mute,
        Self::Solo,
        Self::Delete,
    ];

    pub fn starts_menu_group(self) -> bool {
        matches!(
            self,
            Self::AddGroup | Self::Mute | Self::Rename | Self::Group | Self::Delete
        )
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Group => "Group",
            Self::Ungroup => "Ungroup",
            Self::Add => "Add audio track",
            Self::AddMidi => "Add MIDI track",
            Self::AddBeat => "Add beat track",
            Self::AddGroup => "Add group",
            Self::AddReturn => "Add Return",
            Self::AddSubtrack => "Add subtrack",
            Self::Mute => "Mute",
            Self::Solo => "Solo",
            Self::Rename => "Rename",
            Self::Duplicate => "Duplicate",
            Self::Bounce => "Bounce",
            Self::Delete => "Delete",
        }
    }

    pub fn shortcut(self) -> Option<egui::KeyboardShortcut> {
        let (modifiers, key) = match self {
            Self::Add
            | Self::AddMidi
            | Self::AddBeat
            | Self::AddGroup
            | Self::AddReturn
            | Self::AddSubtrack => {
                return None;
            }
            Self::Bounce => (
                egui::Modifiers::COMMAND | egui::Modifiers::SHIFT,
                egui::Key::B,
            ),
            Self::Group => (egui::Modifiers::COMMAND, egui::Key::G),
            Self::Ungroup => (
                egui::Modifiers::COMMAND | egui::Modifiers::SHIFT,
                egui::Key::G,
            ),
            Self::Mute => (egui::Modifiers::NONE, egui::Key::M),
            Self::Solo => (egui::Modifiers::NONE, egui::Key::S),
            Self::Rename => (egui::Modifiers::COMMAND, egui::Key::R),
            Self::Duplicate => (egui::Modifiers::COMMAND, egui::Key::D),
            Self::Delete => (egui::Modifiers::COMMAND, egui::Key::Delete),
        };
        Some(egui::KeyboardShortcut::new(modifiers, key))
    }
    /// Native menus and egui must consume the same key press exactly once.
    pub fn matches_shortcut(self, key: egui::Key, modifiers: egui::Modifiers) -> bool {
        self.shortcut().is_some_and(|shortcut| {
            let key_matches = shortcut.logical_key == key
                || (self == Self::Delete && key == egui::Key::Backspace);
            key_matches && {
                if matches!(self, Self::Mute | Self::Solo) {
                    !modifiers.command && !modifiers.ctrl && !modifiers.alt && !modifiers.mac_cmd
                } else {
                    modifiers.matches_exact(shortcut.modifiers)
                }
            }
        })
    }

    fn menu_button(self, ctx: &egui::Context, label: &str) -> egui::Button<'static> {
        let button = menus::action_button(label);
        match self.shortcut() {
            Some(shortcut) => button.shortcut_text(toolbars::menu_shortcut_text(ctx, &shortcut)),
            None => button,
        }
    }
}

struct Inputs {
    gain: String,
    pan: String,
}
struct TrackNameEdit {
    track: Id,
    text: String,
    focus: bool,
}
struct TempoEdit {
    text: String,
    focus: bool,
    width: f32,
}
#[derive(Clone)]
enum PositionStep {
    Musical {
        clock: std::sync::Arc<daw_core::MusicalClock>,
        bars: bool,
    },
    Beats {
        count: i64,
        tempo: f32,
        sample_rate_hz: u32,
        signature: daw_core::TimeSignature,
    },
    Frames(u64),
}

impl PositionStep {
    fn shift(&self, frame: u64, steps: i64) -> u64 {
        match self {
            Self::Musical { clock, bars } => {
                let sig = clock.signature_at(frame);
                let q_step = 4.0 / f64::from(sig.denominator)
                    * if *bars { f64::from(sig.numerator) } else { 1.0 };
                clock
                    .ceil_frame_at_quarter(
                        (clock.quarter_at(frame) + steps as f64 * q_step).max(0.0),
                    )
                    .unwrap_or(u64::MAX)
            }
            Self::Beats {
                count,
                tempo,
                sample_rate_hz,
                signature,
            } => musical_time::shift_at_rate_in_meter(
                frame,
                *tempo,
                steps.saturating_mul(*count),
                *sample_rate_hz,
                *signature,
            ),
            Self::Frames(count) => (i128::from(frame) + i128::from(steps) * i128::from(*count))
                .clamp(0, i128::from(u64::MAX)) as u64,
        }
    }
}

fn musical_steps(
    tempo: f32,
    sample_rate_hz: u32,
    signature: daw_core::TimeSignature,
) -> [PositionStep; 2] {
    [
        PositionStep::Beats {
            count: i64::from(signature.numerator),
            tempo,
            sample_rate_hz,
            signature,
        },
        PositionStep::Beats {
            count: 1,
            tempo,
            sample_rate_hz,
            signature,
        },
    ]
}

struct MonitorDrag {
    frame: u64,
    units: f64,
    applied: i64,
    step: PositionStep,
}

fn musical_sections(
    ui: &egui::Ui,
    monitor: &MonitorResponse,
    offset: usize,
) -> [egui::Response; 2] {
    std::array::from_fn(|index| {
        ui.interact(
            monitor.digit_bounds[offset + index],
            monitor.response.id.with(offset + index),
            Sense::drag(),
        )
        .on_hover_cursor(egui::CursorIcon::ResizeVertical)
        .on_hover_text(monitor.text.as_str())
    })
}

fn monitor_drag_position(
    ui: &egui::Ui,
    responses: &[egui::Response],
    drag: &mut Option<MonitorDrag>,
    frame: u64,
    steps: &[PositionStep],
    limits: std::ops::RangeInclusive<u64>,
) -> Option<u64> {
    let active = responses.iter().enumerate().find(|(_, response)| {
        response.dragged_by(egui::PointerButton::Primary)
            && ui.is_enabled()
            && ui.input(|input| input.focused)
    });
    let Some((index, response)) = active else {
        *drag = None;
        return None;
    };
    let state = drag.get_or_insert(MonitorDrag {
        frame,
        units: 0.0,
        applied: 0,
        step: steps[index].clone(),
    });
    let fine = ui.input(|input| if input.modifiers.shift { 0.1 } else { 1.0 });
    state.units -= f64::from(response.drag_delta().y) * fine;
    // Accumulated tenths can fall a rounding error short of a whole unit.
    let steps = (state.units + state.units.signum() * 1e-9).trunc() as i64;
    if steps == state.applied {
        return None;
    }
    let destination = state
        .step
        .shift(state.frame, steps)
        .clamp(*limits.start(), *limits.end());
    state.applied = steps;
    if (destination == *limits.start() && steps < 0) || (destination == *limits.end() && steps > 0)
    {
        state.frame = destination;
        state.units = 0.0;
        state.applied = 0;
    }
    Some(destination)
}
fn clip_copy_modifier(modifiers: egui::Modifiers) -> bool {
    if cfg!(target_os = "macos") {
        modifiers.alt
    } else {
        modifiers.ctrl
    }
}

struct Drag {
    clip: Clip,
    track: Id,
    mode: ClipDragMode,
    origin: Pos2,
    duplicate: bool,
    // Original edge hit, retained while the live modifier selects stretch.
    edge_mode: Option<ClipDragMode>,
    linked_boundary: bool,
    clips: Vec<SelectedClip>,
}
#[derive(Clone)]
struct SelectedClip {
    track: Id,
    track_index: usize,
    clip: Clip,
}
struct Marquee {
    pane: egui::Id,
    origin: Pos2,
    previous: HashSet<Id>,
    primary: Option<Id>,
    toggle: bool,
}
#[derive(Clone, Copy, Debug, PartialEq)]
enum ClipDragMode {
    Fade {
        left: bool,
        shape: bool,
        height: u32,
        frames_per_point: f64,
    },
    Move,
    TrimLeft,
    TrimRight,
    LoopLeft,
    LoopRight,
    StretchLeft,
    StretchRight,
    Body,
}

impl ClipDragMode {
    fn with_stretch_modifier(self, stretch: bool) -> Self {
        if !stretch {
            return self;
        }
        match self {
            Self::TrimLeft | Self::LoopLeft => Self::StretchLeft,
            Self::TrimRight | Self::LoopRight => Self::StretchRight,
            other => other,
        }
    }
    fn at(block: Rect, pointer: Pos2, compact_timeline: bool) -> Self {
        let left = (pointer.x - block.left()).abs();
        let right = (pointer.x - block.right()).abs();
        let title_bottom = block.top() + clip_paint::title_height(block);
        let split = if compact_timeline {
            block.center().y
        } else {
            title_bottom
        };
        let edge_width = if pointer.y < title_bottom {
            // Narrow titles must retain room to start a move between their edges.
            trim::EDGE_RESIZE_RADIUS.min(block.width() * 0.25)
        } else {
            trim::EDGE_RESIZE_RADIUS
        };
        if left.min(right) < edge_width {
            match (pointer.y < split, left <= right) {
                (true, true) => Self::LoopLeft,
                (true, false) => Self::LoopRight,
                (false, true) => Self::TrimLeft,
                (false, false) => Self::TrimRight,
            }
        } else if pointer.y < title_bottom + 6.0 {
            Self::Move
        } else {
            Self::Body
        }
    }
}
#[derive(Clone)]
struct ClipPreview {
    track: Id,
    // Indices beyond the existing tracks describe preview-only destination rows.
    track_index: usize,
    clip: Clip,
    valid: bool,
    removed: bool,
}
#[derive(Clone, Copy)]
enum PreparedClipSource<'a> {
    Audio(&'a daw_media::AudioData),
    Midi(&'a daw_core::MidiPattern),
    Beat(&'a daw_core::BeatPatternSource),
}
struct TimelineDropTarget {
    track: Option<Id>,
    start: u64,
    raw_start: u64,
    snap_zoom: Option<f32>,
    lane: Rect,
}
struct ClipClipboard {
    project: Id,
    clips: Vec<SelectedClip>,
    token: String,
    /// When set, paste aligns this frame to the playhead so leading silence is kept.
    anchor_frame: Option<u64>,
}
#[derive(Clone, Copy)]
enum LoopDragMode {
    Create,
    Start,
    End,
    Move,
}
struct LoopDrag {
    origin: Pos2,
    mode: LoopDragMode,
    preview: daw_core::Loop,
}

pub struct DawUi {
    root_context: Option<egui::Context>,
    hosting: hosting::State,
    midi: midi::State,
    midi_after_take: Option<Action>,
    updater: Option<daw_desktop_update::Updater>,
    graph_preview: graph_preview::State,
    view_mode: mixer::ViewMode,
    midi_editor: midi_editor::MidiEditor,
    editor_transients: editor_transients::State,
    source_tempo: source_tempo::State,
    instrument_ui: instrument_panel::InstrumentUi,
    beat_ui: beat_editor::BeatUi,
    timeline_beats: beat_editor::TimelineState,
    effects_catalog: catalog::Catalog,
    chords: chords_catalog::Chords,
    instrument_catalog: catalog::Catalog,
    instrument_catalog_visible: bool,
    #[cfg(test)]
    track_browser: track_browser::State,
    exciter_audition: exciter_panel::Audition,
    component_drag: Option<instrument_component_drag::ComponentDrag>,
    strip_dragging: bool,
    drag_feedback: drag::Feedback,
    file_hover_visible: bool,
    #[cfg(test)]
    instrument_catalog_bounds: instrument_catalog::Bounds,
    master_selected: bool,
    return_bank_height: f32,
    timeline_returns_visible: bool,
    timeline_master_visible: bool,
    mixer_returns_visible: bool,
    mixer_master_visible: bool,
    #[cfg(test)]
    mixer_resize_bounds: Rect,
    metronome_enabled: bool,
    timeline_catalog_visible: bool,
    timeline_components_visible: bool,
    instrument_chords_visible: bool,
    timeline_sources_visible: bool,
    instrument_sources_visible: bool,
    sources_folders_open: [bool; 3],
    sources_catalog: sources_panel::SourcesCatalog,
    #[cfg(test)]
    sources_toggle_bounds: Rect,
    instrument_effects_catalog_visible: bool,
    #[cfg(test)]
    editor_effects: effects_panel::Visibility,
    mixer_effects: effects_panel::Visibility,
    clip_settings_visible: bool,
    track_mixer_visible: bool,
    instrument_track_mixer_visible: bool,
    instrument_subview: instrument_workspace::InstrumentSubview,
    clip_settings_draft: Option<clip_settings::FieldEdit>,
    clip_transpose_drag: Option<clip_settings::TransposeDrag>,
    clip_settings_change: Option<clip_settings::DragChange>,
    effects_lane_open: bool,
    effects_lane_focus_requested: bool,
    timeline_editor: timeline_workspace::EditorPane,
    effects_lane_focus: selection_focus::SelectionFocus,
    effects_drag: Option<effects_reorder::EffectDrag>,
    selected_effects: HashSet<Id>,
    #[cfg(test)]
    effects_bounds: effects_panel::EffectsUiBounds,
    #[cfg(test)]
    transport_bounds: [Rect; 3],
    #[cfg(test)]
    playback_requests: usize,
    #[cfg(test)]
    metronome_bounds: Rect,
    #[cfg(test)]
    count_in_bounds: Rect,
    #[cfg(test)]
    record_bounds: Rect,
    #[cfg(test)]
    mixer_returns_bounds: Rect,
    #[cfg(test)]
    mixer_master_bounds: Rect,
    #[cfg(test)]
    mixer_bounds: HashMap<Id, Rect>,
    #[cfg(test)]
    mixer_faders: HashMap<Option<Id>, Rect>,
    settings: settings::AppSettings,
    themes: theme_files::Runtime,
    settings_open: bool,
    settings_window: settings_window::SettingsWindow,
    diagnostic_details: Option<diagnostic_details::Report>,
    audio_devices: audio_settings::DevicesState,
    separation_models: separation_models::State,
    project_settings: Option<project_settings::ProjectSettings>,
    pub session: Session,
    background_media: background_audio::State,
    history: Option<daw_project::SessionHistory>,
    output: Option<AudioOutput>,
    selected_track: Option<Id>,
    arrangement: arrangement::State,
    selected_tracks: HashSet<Id>,
    selected_clip: Option<Id>,
    selected_clips: HashSet<Id>,
    selection_text_focus: Option<egui::Id>,
    clip_clipboard: Option<ClipClipboard>,
    inputs: HashMap<Id, Inputs>,
    track_name_edit: Option<TrackNameEdit>,
    master_gain_input: String,
    time_signature_control: time_signature_control::State,
    tempo_edit: Option<TempoEdit>,
    time_drag: Option<MonitorDrag>,
    musical_drag: Option<MonitorDrag>,
    selection_drag: [Option<MonitorDrag>; 2],
    selection_preview: Option<daw_core::Loop>,
    zoom: f32,
    scroll: f64,
    drag: Option<Drag>,
    content_clip_drag: bool,
    track_drag: Option<Id>,
    marquee: Option<Marquee>,
    portion: Option<portion::ClipPortion>,
    portion_drag: Option<portion::PortionDrag>,
    file_hover: Option<file_drop::FileHover>,
    file_drop_target: Option<TimelineDropTarget>,
    beat_sample_drop: Option<Id>,
    loop_drag: Option<LoopDrag>,
    lane_bounds: HashMap<Id, Rect>,
    timeline_bounds: Rect,
    playhead_follow: timeline_workspace::PlayheadFollow,
    timeline_clips_focused: bool,
    fit_all_requested: bool,
    timeline_track_size: f32,
    track_scroll_offset: f32,
    track_scroll_restore: Option<f32>,
    #[cfg(test)]
    track_rows_bounds: Rect,
    #[cfg(test)]
    track_size_bounds: Rect,
    #[cfg(test)]
    timeline_send_bounds: HashMap<Id, (Rect, Vec<(Id, Rect)>)>,
    #[cfg(test)]
    fit_all_bounds: Rect,
    #[cfg(test)]
    scrollbar_bounds: Rect,
    #[cfg(test)]
    master_bounds: Rect,
    #[cfg(test)]
    tempo_bounds: Rect,
    #[cfg(test)]
    view_button_bounds: [Rect; 3],
    #[cfg(test)]
    musical_bounds: [Rect; 2],
    #[cfg(test)]
    time_bounds: [Rect; 3],
    #[cfg(test)]
    selection_bounds: [Rect; 4],
    dirty: bool,
    change_revision: u64,
    navigation_revision: u64,
    saved_navigation_revision: u64,
    regular_save: Option<regular_save::PendingSave>,
    sync_needed: bool,
    audio_preparation: Option<(daw_core::Id, u64, daw_output::AudioPreparation)>,
    audio_preparation_attempt: Option<(daw_core::Id, u64)>,
    repaint_until: Option<std::time::Instant>,
    job: Option<mpsc::Receiver<Result<Job, String>>>,
    placement_preview: Option<daw_core::Project>,
    busy: String,
    settings_cancel: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
    notices: Vec<String>,
    error: Option<String>,
    pending: Option<Action>,
    unsaved_prompt: bool,
    project_prompt_window: project_prompt::ProjectPromptWindow,
    project_name_dialog: Option<project_name_dialog::ProjectNameDialog>,
    overwrite: Option<(PathBuf, export_dialog::Request)>,
    export_settings: ExportSettings,
    export_include_tail: bool,
    export_dialog: Option<export_dialog::Draft>,
    export_status: Option<export_status::ExportStatus>,
    collection_status: Option<collection::Status>,
    source_cleanup: Option<source_cleanup::Pending>,
    cleanup_restore_focus: Option<Option<egui::Id>>,
    source_operation_message: Option<String>,
    collection_input_ready: bool,
    collection_focus: Option<egui::Id>,
    separation_status: Option<separation::Status>,
    bounce_status: Option<bounce::Status>,
    bounce_pending: Option<bounce::Pending>,
    bounce_input_blocked: bool,
    bounce_restore_focus: Option<egui::Id>,
    bounce_suppressed_keys: HashSet<egui::Key>,
    bounce_block_pointer: bool,
    normalize_dialog: Option<normalize::Draft>,
    normalize_progress: Option<daw_project::NormalizeProgress>,
    allow_close: bool,
    native_menu: bool,
    window_title: String,
    #[cfg(any(target_os = "windows", target_os = "linux", test))]
    caption_metrics: titlebar::CaptionMetrics,
    #[cfg(any(target_os = "windows", target_os = "linux", test))]
    header_layout: titlebar::HeaderLayout,
}
impl Default for DawUi {
    fn default() -> Self {
        let display = daw_core::ProjectDisplay::default();
        Self {
            root_context: None,
            hosting: Default::default(),
            midi: Default::default(),
            midi_after_take: None,
            updater: None,
            graph_preview: Default::default(),
            view_mode: mixer::ViewMode::default(),
            chords: Default::default(),
            effects_catalog: effects_catalog::catalog(),
            instrument_catalog: instrument_catalog::catalog(),
            instrument_catalog_visible: true,
            #[cfg(test)]
            track_browser: Default::default(),
            exciter_audition: Default::default(),
            component_drag: None,
            strip_dragging: false,
            drag_feedback: Default::default(),
            file_hover_visible: false,
            #[cfg(test)]
            instrument_catalog_bounds: Default::default(),
            timeline_catalog_visible: true,
            timeline_components_visible: false,
            instrument_chords_visible: false,
            timeline_sources_visible: false,
            instrument_sources_visible: false,
            sources_folders_open: [false; 3],
            sources_catalog: Default::default(),
            #[cfg(test)]
            sources_toggle_bounds: Rect::NOTHING,
            instrument_effects_catalog_visible: false,
            #[cfg(test)]
            editor_effects: Default::default(),
            mixer_effects: Default::default(),
            clip_settings_visible: false,
            track_mixer_visible: false,
            instrument_track_mixer_visible: false,
            instrument_subview: Default::default(),
            clip_settings_draft: None,
            clip_transpose_drag: None,
            clip_settings_change: None,
            effects_lane_open: true,
            effects_lane_focus_requested: false,
            timeline_editor: Default::default(),
            master_selected: false,
            return_bank_height: 180.0,
            timeline_returns_visible: true,
            timeline_master_visible: true,
            mixer_returns_visible: true,
            mixer_master_visible: true,
            #[cfg(test)]
            mixer_resize_bounds: Rect::NOTHING,
            metronome_enabled: false,
            effects_lane_focus: Default::default(),
            effects_drag: None,
            selected_effects: HashSet::new(),
            midi_editor: Default::default(),
            editor_transients: Default::default(),
            source_tempo: Default::default(),
            instrument_ui: Default::default(),
            beat_ui: Default::default(),
            timeline_beats: Default::default(),
            #[cfg(test)]
            effects_bounds: Default::default(),
            #[cfg(test)]
            transport_bounds: [Rect::NOTHING; 3],
            #[cfg(test)]
            playback_requests: 0,
            #[cfg(test)]
            metronome_bounds: Rect::NOTHING,
            #[cfg(test)]
            count_in_bounds: Rect::NOTHING,
            #[cfg(test)]
            record_bounds: Rect::NOTHING,
            #[cfg(test)]
            mixer_returns_bounds: Rect::NOTHING,
            #[cfg(test)]
            mixer_master_bounds: Rect::NOTHING,
            #[cfg(test)]
            mixer_bounds: HashMap::new(),
            #[cfg(test)]
            mixer_faders: HashMap::new(),
            settings: settings::AppSettings::default(),
            themes: theme_files::Runtime::default(),
            settings_open: false,
            settings_window: Default::default(),
            diagnostic_details: None,
            audio_devices: Default::default(),
            separation_models: Default::default(),
            project_settings: None,
            session: Session::default(),
            background_media: Default::default(),
            history: None,
            output: None,
            selected_track: None,
            arrangement: Default::default(),
            selected_tracks: HashSet::new(),
            selected_clip: None,
            selected_clips: HashSet::new(),
            selection_text_focus: None,
            clip_clipboard: None,
            inputs: HashMap::new(),
            track_name_edit: None,
            master_gain_input: "0.0".into(),
            time_signature_control: Default::default(),
            tempo_edit: None,
            musical_drag: None,
            time_drag: None,
            selection_drag: [None, None],
            selection_preview: None,
            zoom: display.horizontal_zoom,
            scroll: display.horizontal_scroll_seconds,
            drag: None,
            content_clip_drag: false,
            track_drag: None,
            marquee: None,
            portion: None,
            portion_drag: None,
            file_hover: None,
            file_drop_target: None,
            beat_sample_drop: None,
            loop_drag: None,
            lane_bounds: HashMap::new(),
            timeline_bounds: Rect::NOTHING,
            playhead_follow: Default::default(),
            timeline_clips_focused: false,
            fit_all_requested: false,
            timeline_track_size: 2.0,
            track_scroll_offset: 0.0,
            track_scroll_restore: None,
            #[cfg(test)]
            track_rows_bounds: Rect::NOTHING,
            #[cfg(test)]
            track_size_bounds: Rect::NOTHING,
            #[cfg(test)]
            timeline_send_bounds: HashMap::new(),
            #[cfg(test)]
            fit_all_bounds: Rect::NOTHING,
            #[cfg(test)]
            scrollbar_bounds: Rect::NOTHING,
            #[cfg(test)]
            master_bounds: Rect::NOTHING,
            #[cfg(test)]
            tempo_bounds: Rect::NOTHING,
            #[cfg(test)]
            view_button_bounds: [Rect::NOTHING; 3],
            #[cfg(test)]
            musical_bounds: [Rect::NOTHING; 2],
            #[cfg(test)]
            time_bounds: [Rect::NOTHING; 3],
            #[cfg(test)]
            selection_bounds: [Rect::NOTHING; 4],
            dirty: false,
            change_revision: 0,
            navigation_revision: 0,
            saved_navigation_revision: 0,
            regular_save: None,
            sync_needed: false,
            audio_preparation: None,
            audio_preparation_attempt: None,
            repaint_until: None,
            job: None,
            placement_preview: None,
            busy: String::new(),
            settings_cancel: None,
            notices: vec![],
            error: None,
            pending: None,
            unsaved_prompt: false,
            project_prompt_window: Default::default(),
            project_name_dialog: None,
            overwrite: None,
            export_settings: ExportSettings::default(),
            export_include_tail: daw_project::ExportRegion::DEFAULT_INCLUDE_TAIL,
            export_dialog: None,
            export_status: None,
            collection_status: None,
            source_cleanup: None,
            cleanup_restore_focus: None,
            source_operation_message: None,
            collection_input_ready: true,
            collection_focus: None,
            separation_status: None,
            bounce_status: None,
            bounce_pending: None,
            bounce_input_blocked: false,
            bounce_restore_focus: None,
            bounce_suppressed_keys: HashSet::new(),
            bounce_block_pointer: false,
            normalize_dialog: None,
            normalize_progress: None,
            allow_close: false,
            native_menu: false,
            window_title: String::new(),
            #[cfg(any(target_os = "windows", target_os = "linux", test))]
            caption_metrics: titlebar::CaptionMetrics::default(),
            #[cfg(any(target_os = "windows", target_os = "linux", test))]
            header_layout: titlebar::HeaderLayout::default(),
        }
    }
}
fn paint_project_playhead(painter: &egui::Painter, x: f32, top: f32, bottom: f32) {
    painter.line_segment(
        [Pos2::new(x, top), Pos2::new(x, bottom)],
        Stroke::new(1.0, theme::accent(painter.ctx())),
    );
}

impl DawUi {
    fn project_playhead_x(&self, left: f32, scroll: f64, zoom: f32) -> f32 {
        let project = &self.session.project;
        let frame = if self.midi_editor.content_active {
            self.midi_editor.content.playhead_drag.frame()
        } else {
            None
        }
        .unwrap_or(project.transport.playhead_frame);
        left + (project.seconds(frame) - scroll) as f32 * zoom
    }

    pub fn settings(&self) -> settings::AppSettings {
        self.settings.clone()
    }

    pub fn set_settings(&mut self, ctx: &egui::Context, settings: settings::AppSettings) {
        let models_changed = self.settings.separation_models != settings.separation_models;
        self.themes.apply(ctx, &settings);
        self.settings = settings;
        ctx.request_repaint();
        if models_changed {
            self.revalidate_separation_models();
        }
        self.configure_audio_cache(false);
    }

    pub fn set_theme_directory(
        &mut self,
        ctx: &egui::Context,
        directory: Option<PathBuf>,
        open_folder: fn(&std::path::Path) -> Result<(), String>,
    ) {
        self.themes.set_directory(ctx, directory, open_folder);
    }

    pub fn settings_shortcut() -> egui::KeyboardShortcut {
        egui::KeyboardShortcut::new(egui::Modifiers::COMMAND, egui::Key::Comma)
    }

    pub fn settings_enabled(&self) -> bool {
        self.settings_available(true)
    }

    fn settings_available(&self, check_drag: bool) -> bool {
        self.file_action_available(FileAction::Import, check_drag)
            && (!check_drag
                || (self.drag.is_none()
                    && self.track_drag.is_none()
                    && self.loop_drag.is_none()
                    && self.marquee.is_none()))
    }

    pub fn open_settings(&mut self) {
        if self.settings_open {
            self.settings_window.focus_requested = true;
        } else if self.settings_enabled() {
            self.settings_window.begin();
            self.settings_open = true;
        }
    }
    pub fn project_settings_enabled(&self) -> bool {
        self.project_settings_available(true)
    }

    fn project_settings_available(&self, check_drag: bool) -> bool {
        self.settings_available(check_drag)
            && self.media_ready()
            && self.track_name_edit.is_none()
            && !self.instrument_ui.editing_name()
            && self.tempo_edit.is_none()
            && (!check_drag
                || (!self.time_signature_control.active()
                    && self.time_drag.is_none()
                    && self.musical_drag.is_none()
                    && self.selection_drag.iter().all(Option::is_none)))
    }

    pub fn open_project_settings(&mut self) {
        if self.project_settings_enabled() {
            self.project_settings = Some(project_settings::ProjectSettings::new(
                &self.session.project,
            ));
        }
    }

    fn rename_project(&mut self, name: String) {
        if let Ok(name) = project_settings::valid_name(&name)
            && self.session.project.name != name
        {
            self.session.project.name = name.to_owned();
            // Naming is project metadata; it does not change the audio render plan.
            self.mark_dirty();
        }
    }

    fn apply_project_settings(&mut self, values: project_settings::Values) {
        let project = &self.session.project;
        if values.sample_rate_hz == project.sample_rate_hz
            && values.buffer_size_frames == project.buffer_size_frames
            && values.output_sample_format == project.output_sample_format
            && values.stretch_engine == project.stretch_engine
        {
            self.rename_project(values.name);
            return;
        }
        let session = self.session.clone();
        let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let worker_cancel = cancel.clone();
        self.run_job("Preparing project audio settings", move || {
            let mut next = session
                .with_processing_settings_cancellable(
                    values.sample_rate_hz,
                    values.buffer_size_frames,
                    values.stretch_engine,
                    &|| worker_cancel.load(Ordering::Relaxed),
                )
                .map_err(|error| error.to_string())?;
            next.project.name = project_settings::valid_name(&values.name)?.to_owned();
            next.project.output_sample_format = values.output_sample_format;
            Ok(Job::AudioSettings(next))
        });
        self.settings_cancel = Some(cancel);
    }

    /// Let the desktop adapter provide file menus and their keyboard shortcuts.
    pub fn use_native_menu(&mut self) {
        self.native_menu = true;
    }

    pub fn new(project: Option<PathBuf>) -> Self {
        Self::new_with_audio_defaults(project, daw_core::AudioQuality::default())
    }
    /// Seed only a new blank project. Opened projects retain their saved quality.
    pub fn new_with_audio_defaults(
        project: Option<PathBuf>,
        defaults: daw_core::AudioQuality,
    ) -> Self {
        Self::new_with_project_defaults(project, defaults, daw_core::StretchEngine::default())
    }
    /// Seed blank projects before opening any saved project asynchronously.
    pub fn new_with_project_defaults(
        project: Option<PathBuf>,
        defaults: daw_core::AudioQuality,
        stretch_engine: daw_core::StretchEngine,
    ) -> Self {
        let mut app = Self::default();
        app.settings.default_stretch_engine = if stretch_engine.validate().is_ok() {
            stretch_engine
        } else {
            Default::default()
        };
        app.settings.audio_quality = if defaults.validate().is_ok() {
            defaults
        } else {
            Default::default()
        };
        app.session.project = daw_core::Project::new_with_audio_quality(app.settings.audio_quality)
            .unwrap_or_default();
        app.session.project.stretch_engine = app.settings.default_stretch_engine;
        if let Some(folder) = project {
            app.open(folder);
        }
        app
    }
    fn fail(&mut self, error: impl ToString) {
        self.error = Some(error.to_string());
    }
    fn changed(&mut self) {
        self.session.plugin_host = self.hosting.client.clone();
        self.repaint_until = Some(std::time::Instant::now() + Duration::from_millis(250));
        self.mark_dirty();
        self.sync_needed = true;
    }
    fn run_job(&mut self, label: &str, job: impl FnOnce() -> Result<Job, String> + Send + 'static) {
        self.release_optional_memory_for_job();
        self.ensure_history();
        if let Some(cancel) = self.settings_cancel.take() {
            cancel.store(true, Ordering::Relaxed);
        }
        self.run_captured_job(label, job);
    }
    fn run_captured_job(
        &mut self,
        label: &str,
        job: impl FnOnce() -> Result<Job, String> + Send + 'static,
    ) {
        let (tx, rx) = mpsc::channel();
        self.placement_preview = None;
        self.arrangement.pending_tempo_points = None;
        self.job = Some(rx);
        self.busy = label.into();
        self.source_operation_message = None;
        std::thread::spawn(move || {
            let _ = tx.send(job());
        });
    }
    fn open(&mut self, folder: PathBuf) {
        self.run_job("Opening project", move || {
            Session::open_document(&folder)
                .map(Job::Document)
                .map_err(|e| e.to_string())
        });
    }
    fn request(&mut self, action: Action) {
        if self.midi.busy() {
            self.midi_after_take = Some(action);
            self.midi_boundary(daw_output::MidiAction::Seal);
            return;
        }
        self.pending = Some(action);
        if self.dirty {
            if !self.unsaved_prompt {
                self.project_prompt_window.begin();
            }
            self.unsaved_prompt = true;
        } else {
            self.perform_pending();
        }
    }
    fn perform_pending(&mut self) {
        if self.pending.is_some() {
            self.remember_editor_viewports();
        }
        match self.pending.take() {
            Some(Action::Recovery(entry, saved)) => {
                self.midi.recovery_running = true;
                self.midi_send(if saved {
                    midi_service::Command::OpenSaved(*entry)
                } else {
                    midi_service::Command::Recover(*entry)
                });
            }
            Some(Action::New | Action::CloseProject) => {
                self.output = None;
                self.reset_background_media();
                self.session = Session::default();
                self.session.project =
                    daw_core::Project::new_with_audio_quality(self.settings.audio_quality)
                        .unwrap_or_default();
                self.session.project.stretch_engine = self.settings.default_stretch_engine;
                self.restore_project_display();
                self.history = None;
                self.saved_navigation_revision = self.navigation_revision;
                self.midi_editor.cancel();
                self.midi_editor.reset_draw_velocity();
                self.midi_editor.reset_editor_viewports();
                self.instrument_ui = Default::default();
                self.instrument_subview = Default::default();
                self.beat_ui = Default::default();
                #[cfg(test)]
                self.cancel_browser_interactions();
                self.instrument_catalog.clear();
                self.component_drag = None;
                self.effects_drag = None;
                self.chords.drag = None;
                self.chords.catalog.clear();
                self.selected_effects.clear();
                self.dirty = false;
                self.inputs.clear();
                self.track_name_edit = None;
                self.master_gain_input = faders::format_gain(self.session.project.master.gain_db);
                self.tempo_edit = None;
                self.time_signature_control = Default::default();
                self.musical_drag = None;
                self.time_drag = None;
                self.selection_drag = [None, None];
                self.selection_preview = None;
                self.master_selected = false;
                self.selected_track = None;
                self.selected_tracks.clear();
                self.selected_clip = None;
                self.selected_clips.clear();
                self.marquee = None;
                self.portion = None;
                self.portion_drag = None;
                self.clip_clipboard = None;
                self.notices.clear();
                self.scroll = 0.0;
                self.playhead_follow = Default::default();
                self.drag = None;
                self.content_clip_drag = false;
                self.track_drag = None;
                self.file_hover = None;
                self.file_drop_target = None;
                self.loop_drag = None;
                self.lane_bounds.clear();
                self.export_dialog = None;
                self.export_status = None;
                self.collection_status = None;
                self.source_cleanup = None;
                self.cleanup_restore_focus = None;
                self.source_operation_message = None;
                self.project_name_dialog = None;
                self.project_settings = None;
                self.overwrite = None;
                self.sync_needed = false;
                self.ensure_history();
            }
            Some(Action::Open(p)) => self.open(p),
            Some(Action::CloseWindow) => self.finish_quit(false),
            Some(Action::InstallUpdate) => self.finish_quit(true),
            None => {}
        }
    }
    fn save(&mut self, save_as: bool) {
        if self.midi.audio_take && self.midi.busy() {
            self.midi.file_after_audio_take = Some(midi::DeferredFileAction::Menu(if save_as {
                FileAction::SaveAs
            } else {
                FileAction::Save
            }));
            return;
        }
        if save_as || self.session.folder.is_none() || self.session.recovered_working_copy() {
            self.project_prompt_window.begin();
            self.project_name_dialog = Some(project_name_dialog::ProjectNameDialog::new(
                self.session.project.name.clone(),
                save_as,
            ));
            self.unsaved_prompt = false;
            return;
        }
        if self.defer_hosted(hosting::Deferred::Save(save_as)) {
            return;
        }
        let folder = self.session.folder.clone().unwrap();
        if self.pending.is_none() && !self.unsaved_prompt {
            self.save_snapshot(folder);
            return;
        }
        let snapshot = match self.display_save_snapshot() {
            Ok(snapshot) => snapshot,
            Err(error) => {
                self.fail(error);
                return;
            }
        };
        self.run_job("Saving project", move || {
            snapshot
                .save(&folder)
                .map(Job::Saved)
                .map_err(|e| e.to_string())
        });
    }
    fn save_named(&mut self, name: String, parent: Option<PathBuf>) {
        self.project_name_dialog = None;
        let Some(parent) = parent else {
            self.pending = None;
            self.unsaved_prompt = false;
            return;
        };
        if self.defer_hosted(hosting::Deferred::SaveNamed(
            name.clone(),
            Some(parent.clone()),
        )) {
            return;
        }
        let snapshot = match self.display_save_snapshot() {
            Ok(snapshot) => snapshot,
            Err(error) => {
                self.fail(error);
                return;
            }
        };
        self.run_job("Saving project", move || {
            snapshot
                .save_new(&parent, &name)
                .map(Job::Saved)
                .map_err(|e| e.to_string())
        });
    }
    fn import(&mut self, path: PathBuf) {
        let track = self
            .selected_track
            .or_else(|| self.session.project.tracks.first().map(|track| track.id));
        self.import_at(
            path,
            track,
            self.session.project.transport.playhead_frame,
            None,
            None,
            false,
        );
    }
    fn import_at(
        &mut self,
        path: PathBuf,
        track: Option<Id>,
        at: u64,
        prepared: Option<file_drop::FileHover>,
        snap_zoom: Option<f32>,
        overwrite: bool,
    ) {
        let mut session = self.session.clone();
        self.run_job("Importing audio and building waveform", move || {
            let audio = match prepared {
                Some(prepared) => prepared.into_audio()?,
                None => {
                    daw_media::decode_audio_cached(&path, session.project.sample_rate_hz, &|| false)
                        .map_err(|error| error.to_string())?
                }
            };
            // A drop can arrive before decoding finishes. Use the actual duration
            // and the release frame's snapping setting on the import worker.
            let at = placement_start(
                &session.project,
                i128::from(at),
                audio.frame_count(),
                track,
                None,
                snap_zoom,
            );
            if overwrite {
                session.import_decoded_overwrite(&path, audio, track, at)
            } else {
                session.import_decoded(&path, audio, track, at)
            }
            .map(|_| Job::Loaded(session, true))
            .map_err(|error| error.to_string())
        });
    }
    fn update_file_hover(&mut self, ctx: &egui::Context) {
        self.file_drop_target = None;
        self.beat_sample_drop = None;
        self.file_hover_visible = ctx.input(|i| i.raw.dropped_files.is_empty());
        let path = if self.file_action_enabled(FileAction::Import) {
            ctx.input(|input| {
                input
                    .raw
                    .hovered_files
                    .first()
                    .and_then(|file| file.path.clone())
                    .or_else(|| {
                        input
                            .raw
                            .dropped_files
                            .first()
                            .map(|file| file.path().to_path_buf())
                    })
            })
        } else {
            None
        };
        match path {
            Some(path) => {
                if self
                    .file_hover
                    .as_ref()
                    .is_none_or(|hover| hover.path != path)
                {
                    self.file_hover = Some(file_drop::FileHover::at_sample_rate(
                        path,
                        self.session.project.sample_rate_hz,
                    ));
                }
                self.file_hover.as_mut().unwrap().poll();
            }
            None => self.file_hover = None,
        }
    }
    fn export_request(&self, settings: ExportSettings) -> export_dialog::Request {
        let project = &self.session.project;
        let looping = &project.transport.r#loop;
        let (start_frame, end_frame) = if looping.enabled && looping.start_frame < looping.end_frame
        {
            (looping.start_frame, looping.end_frame)
        } else if let Some(selection) = &self.portion {
            (selection.start_frame, selection.end_frame)
        } else {
            project
                .tracks
                .iter()
                .flat_map(|track| &track.clips)
                .filter(|clip| self.clip_selected(clip.id))
                .map(|clip| (clip.start_frame, clip.end()))
                .reduce(|(start, end), (next_start, next_end)| {
                    (start.min(next_start), end.max(next_end))
                })
                .unwrap_or_else(|| (0, project.end()))
        };
        export_dialog::Request {
            settings,
            region: daw_project::ExportRegion {
                start_frame,
                end_frame,
                include_tail: self.export_include_tail,
            },
        }
    }

    fn export(&mut self, path: PathBuf, overwrite: bool, request: export_dialog::Request) {
        if self.defer_hosted(hosting::Deferred::Export(path.clone(), overwrite, request)) {
            return;
        }
        let export_dialog::Request { settings, region } = request;
        self.export_settings = settings;
        self.export_include_tail = region.include_tail;
        let retained = self
            .history
            .as_ref()
            .map(|history| history.export_source_paths(&self.session))
            .transpose();
        let mut session = self.session.clone();
        let status = export_status::ExportStatus::new(
            path.clone(),
            settings,
            session.project.sample_rate_hz,
            region.end_frame.saturating_sub(region.start_frame),
            session.warnings.clone(),
        );
        let progress = status.frames.clone();
        let total = status.total.clone();
        self.project_prompt_window.begin();
        self.export_status = Some(status);
        self.run_job(
            &format!("Exporting stereo {}", settings.format.label()),
            move || {
                let retained = retained.map_err(|e| e.to_string())?.unwrap_or_default();
                session
                    .prepare_project_audio(&|| false, &|_, _| {})
                    .map_err(|e| e.to_string())?;
                session
                    .export_region_with_retained_sources(
                        &path,
                        overwrite,
                        settings,
                        region,
                        &retained,
                        |frames, export_total| {
                            total.store(export_total, Ordering::Release);
                            progress.store(frames, Ordering::Relaxed);
                        },
                    )
                    .map(Job::Exported)
                    .map_err(|e| e.to_string())
            },
        );
    }
    fn export_to(&mut self, path: PathBuf, request: export_dialog::Request) {
        if path.exists() {
            self.project_prompt_window.begin();
            self.overwrite = Some((path, request));
        } else {
            self.export(path, false, request);
        }
    }
    fn poll(&mut self) {
        self.poll_background_media();
        self.refresh_collection();
        self.poll_regular_save();
        let message = self.job.as_ref().and_then(|rx| {
            crate::worker_result::poll(rx, || "Background operation stopped unexpectedly".into())
        });
        if let Some(message) = message {
            self.job = None;
            self.placement_preview = None;
            self.arrangement.pending_tempo_points = None;
            self.busy.clear();
            self.settings_cancel = None;
            match message {
                Ok(Job::SourcesCleaned(ticket, result)) => {
                    self.finish_source_cleanup(ticket, *result)
                }
                Ok(Job::CollectionPreflight(ticket, result)) => {
                    self.finish_collection_preflight(ticket, result)
                }
                Ok(Job::Collected(ticket, result)) => self.finish_collection(ticket, result),
                Ok(Job::ModelValidated(result)) => self.finish_model_validation(result),
                Ok(Job::AudioSettings(mut session)) => {
                    let old_rate = self.session.project.sample_rate_hz;
                    let playhead = self
                        .output
                        .as_ref()
                        .map_or(self.session.project.transport.playhead_frame, |output| {
                            output.transport_intent().frame
                        });
                    session.project.transport.playhead_frame = session
                        .project
                        .frames(playhead as f64 / f64::from(old_rate));
                    self.output = None;
                    if old_rate != session.project.sample_rate_hz {
                        self.clip_clipboard = None;
                        self.portion = None;
                        self.portion_drag = None;
                    }
                    self.notices = session.warnings.clone();
                    self.session = session;
                    self.mark_dirty();
                    self.sync_needed = false;
                }
                Ok(Job::PreparedEdit {
                    session,
                    placement,
                    layer_selection,
                }) => {
                    self.notices = session.warnings.clone();
                    self.session = session;
                    if let Some((track, clips)) = placement {
                        self.selected_clip = clips.first().copied();
                        self.selected_clips = clips.into_iter().collect();
                        self.select_tracks_for_clips(Some(track));
                    }
                    if let Some((track, layer, layers)) = layer_selection
                        && self.instrument_ui.track == Some(track)
                        && self.selected_instrument_owner() == Some(track)
                    {
                        self.instrument_ui.selected_layer = Some(layer);
                        self.instrument_ui.selected_layers = layers;
                        self.instrument_ui.layer_page = Some(layer);
                    }
                    self.prune_clip_selection();
                    self.prune_track_selection();
                    self.changed();
                }
                Ok(Job::Loaded(session, dirty)) => self.install_loaded_session(session, dirty),
                Ok(Job::Document(mut document)) => {
                    let notice = document.take_stretch_upgrade_notice();
                    let session = document.into_editor_session();
                    if let Some(folder) = session.folder.as_deref() {
                        self.settings
                            .record_recent_project(folder, &session.project.name);
                    }
                    self.install_loaded_session(session, false);
                    self.background_media.pending_stretch_upgrade_notice = notice;
                    self.background_media.loading = true;
                    self.queue_background_media();
                }
                Ok(Job::Saved(saved)) => {
                    let new_location = saved.session.folder != self.session.folder;
                    if let Err(error) = self.apply_saved_sources(&saved) {
                        self.fail(error);
                        return;
                    }
                    self.project_name_dialog = None;
                    // File relocation preserves live transport, prepared audio,
                    // selections and control state. Save As also accepts its name.
                    self.session.project.name = saved.session.project.name.clone();
                    if new_location && let Some(folder) = self.session.folder.as_deref() {
                        self.settings
                            .record_recent_project(folder, &self.session.project.name);
                    }
                    self.saved_navigation_revision = self.navigation_revision;
                    // Relocation is not an edit. Retarget retained sources before
                    // recording any real name change, so path-only saves keep Redo.
                    self.history_saved(&self.session.clone());
                    self.record_history();
                    self.dirty = false;
                    self.unsaved_prompt = false;
                    self.perform_pending();
                }
                Ok(Job::Normalized(edits)) => self.finish_normalization(Ok(edits)),
                Ok(Job::Bounced(result)) => self.finish_bounce(*result),
                Ok(Job::BounceCleaned(error)) => self.finish_bounce_cleanup(error),
                Ok(Job::Separated(prepared)) => {
                    if let Some(status) = &mut self.separation_status {
                        if status
                            .progress
                            .cancel
                            .load(std::sync::atomic::Ordering::Relaxed)
                        {
                            status.state = job_report::State::Cancelled;
                        } else {
                            if prepared.warnings.is_empty() {
                                self.separation_status = None;
                            } else {
                                status.stems = Some(prepared.stems);
                                status.warnings = prepared.warnings.clone();
                                status.state = job_report::State::Complete;
                            }
                            let mut session = prepared.publish();
                            session.project.transport = self.session.project.transport.clone();
                            self.session = session;
                            self.changed();
                        }
                    }
                }
                Ok(Job::Exported(warnings)) => {
                    if let Some(status) = &mut self.export_status {
                        status.warnings = warnings;
                        status.state = export_status::State::Complete;
                    }
                }
                Err(e) => {
                    if self.bounce_status.is_some() {
                        self.fail_bounce(e);
                    } else if self.normalize_progress.is_some() {
                        self.finish_normalization(Err(e));
                    } else if self.separation_models.running() {
                        self.finish_model_validation(Err(e));
                    } else if self.source_cleanup.is_some() {
                        self.fail_source_cleanup(e);
                    } else if let Some(status) = &mut self.collection_status {
                        Self::collection_error(status, e);
                        self.update_collection_message();
                    } else if let Some(status) = &mut self.separation_status {
                        status.state = if status
                            .progress
                            .cancel
                            .load(std::sync::atomic::Ordering::Relaxed)
                        {
                            job_report::State::Cancelled
                        } else {
                            job_report::State::Failed(e)
                        };
                    } else if let Some(status) = &mut self.export_status {
                        status.state = export_status::State::Failed(e);
                    } else {
                        self.fail(e);
                    }
                    self.pending = None;
                    self.unsaved_prompt = false;
                }
            }
        }
        self.start_next_model_validation();
        self.present_ready_stretch_upgrade_notice();
    }
    fn remember_editor_viewports(&mut self) {
        if let Some(folder) = &self.session.folder {
            self.settings.remember_editor_viewports(
                folder,
                self.midi_editor.saved_viewports(),
                self.session.project.display.editor_viewports,
            );
        }
    }

    fn install_loaded_session(&mut self, session: Session, dirty: bool) {
        if !dirty {
            self.remember_editor_viewports();
            self.reset_background_media();
            self.source_cleanup = None;
            self.cleanup_restore_focus = None;
            self.source_operation_message = None;
        }

        self.loop_drag = None;
        self.selection_drag = [None, None];
        self.selection_preview = None;
        self.track_drag = None;
        if !dirty {
            self.history = None;
            self.saved_navigation_revision = self.navigation_revision;
            self.master_selected = false;
            self.selected_track = None;
            self.selected_tracks.clear();
            self.project_name_dialog = None;
            self.project_settings = None;
            self.selected_clip = None;
            self.selected_clips.clear();
            self.marquee = None;
            self.portion = None;
            self.portion_drag = None;
            self.clip_clipboard = None;
            self.output = None;
            self.inputs.clear();
            self.track_name_edit = None;
            self.master_gain_input = faders::format_gain(session.project.master.gain_db);
            self.tempo_edit = None;
            self.time_signature_control = Default::default();
            self.musical_drag = None;
            self.time_drag = None;
            self.scroll = 0.0;
            self.playhead_follow = Default::default();
            self.midi_editor.cancel();
            self.midi_editor.reset_draw_velocity();
            self.midi_editor.reset_editor_viewports();
            self.instrument_ui = Default::default();
            self.instrument_subview = Default::default();
            self.beat_ui = Default::default();
            #[cfg(test)]
            self.cancel_browser_interactions();
            self.instrument_catalog.clear();
            self.component_drag = None;
            self.effects_drag = None;
            self.selected_effects.clear();
        }
        self.notices = session.warnings.clone();
        self.session = session;
        if !dirty {
            self.restore_project_display();
            let baseline = self.session.project.display.editor_viewports;
            let saved = self.session.folder.as_deref().map_or(baseline, |folder| {
                self.settings.editor_viewports(folder, baseline)
            });
            self.midi_editor.restore_viewports(saved);
        }
        self.prune_clip_selection();
        self.prune_track_selection();
        if dirty {
            if self.selected_track.is_none()
                && !self.master_selected
                && self.beat_subtrack_parent().is_none()
            {
                self.selected_track = self.session.project.tracks.first().map(|track| track.id);
                self.prune_track_selection();
            }
            self.mark_dirty();
        } else {
            self.dirty = false;
        }
        self.ensure_history();
        self.sync_needed = true;
    }
    fn seek(&mut self, frame: u64) {
        if self.midi.busy() {
            return;
        }
        self.session.project.transport.playhead_frame = frame;
        self.navigation_revision = self.navigation_revision.wrapping_add(1);
        self.change_revision = self.change_revision.wrapping_add(1);
        self.dirty = true;
        if let Some(output) = &mut self.output
            && let Err(e) = output.seek_with_mode(frame, self.settings.playback_seek)
        {
            self.fail(e);
        }
    }
    fn play(&mut self) {
        if !self.media_ready() {
            return;
        }
        self.start_audio_playback();
    }
    // UI input tests observe dispatch without opening native audio devices.
    #[cfg(test)]
    fn start_audio_playback(&mut self) {
        self.playback_requests += 1;
    }
    #[cfg(not(test))]
    fn start_audio_playback(&mut self) {
        if self
            .output
            .as_ref()
            .is_some_and(|o| o.status.failed.load(Ordering::Relaxed))
        {
            self.output = None;
        }
        if self.output.is_none() {
            match AudioOutput::with_settings(
                self.session.plan(),
                self.audio_preparation.take().map(|(_, _, p)| p),
                &self.settings.audio,
            ) {
                Ok(output) => self.install_output(output),
                Err(e) => {
                    self.fail(e);
                    return;
                }
            }
        }
        self.sync_exciter_audition();
        if let Some(output) = &self.output {
            output.set_metronome(self.metronome_enabled);
        }
        self.configure_audio_cache(false);
        if let Some(output) = &mut self.output
            && let Err(e) = output.play_with_mode(self.settings.playback_seek)
        {
            self.fail(e);
        }
    }
    fn is_playing(&self) -> bool {
        self.output
            .as_ref()
            .is_some_and(|o| o.transport_intent().playing)
    }
    fn toggle_playback(&mut self) {
        if self.midi_boundary(daw_output::MidiAction::Pause) {
            return;
        }
        if self.is_playing() {
            if let Some(output) = &mut self.output
                && let Err(e) = output.pause()
            {
                self.fail(e);
            }
        } else {
            self.play();
        }
    }
    fn stop_action(&self) -> transport_controls::StopAction {
        if self.midi.busy() {
            return transport_controls::StopAction::Stop;
        }
        if self.chords.audition.preparing() || self.output.as_ref().is_some_and(|o| o.auditioning())
        {
            return transport_controls::StopAction::Stop;
        }
        transport_controls::StopAction::from_transport(
            self.is_playing(),
            self.output
                .as_ref()
                .is_some_and(|output| output.transport_intent().playback_start.is_some()),
            self.session.project.transport.playhead_frame,
        )
    }
    fn stop(&mut self) {
        if self.midi_boundary(daw_output::MidiAction::Stop) {
            return;
        }
        if let Some(service) = &self.midi.service {
            service.panic();
        }
        self.chords.audition.cancel();
        if let Some(output) = &self.output {
            output.stop_audition();
        }
        if let Some(output) = &mut self.output
            && let Err(e) = output.stop()
        {
            self.fail(e);
        }
    }
    fn toggle_looping(&mut self) {
        if self.midi.busy() {
            return;
        }
        let region = &mut self.session.project.transport.r#loop;
        if !region.enabled && region.end_frame <= region.start_frame {
            self.fail("Drag on the time ruler to select a loop region");
        } else {
            region.enabled = !region.enabled;
            self.changed();
        }
    }
    fn commit_loop_selection(&mut self, preview: daw_core::Loop) {
        let region = &mut self.session.project.transport.r#loop;
        if region.enabled && preview.start_frame == preview.end_frame {
            return;
        }
        if (region.start_frame, region.end_frame) != (preview.start_frame, preview.end_frame) {
            region.start_frame = preview.start_frame;
            region.end_frame = preview.end_frame;
            self.changed();
        }
    }
    fn edit(&mut self, command: Edit) {
        if self.midi.busy() {
            return;
        }
        self.ensure_history();
        let editor_options_only = match &command {
            Edit::SetMarkers { .. } => true,
            Edit::SetMidiOptions { track_id, options } => self
                .session
                .project
                .tracks
                .iter()
                .find(|track| track.id == *track_id)
                .is_some_and(|track| {
                    track.midi_options.input_channel == options.input_channel
                        && track.midi_options.monitor == options.monitor
                }),
            _ => false,
        };
        match self.session.project.edited(command) {
            Ok(project) => {
                if !editor_options_only && self.prepare_audio_edit(&project, None) {
                    return;
                }
                self.session.project = project;
                if editor_options_only {
                    self.mark_dirty();
                    return;
                }
                self.prune_project_selection();
                self.changed();
            }
            Err(e) => self.fail(e),
        }
    }
    fn prune_project_selection(&mut self) {
        if self.track_name_edit.as_ref().is_some_and(|edit| {
            !self
                .session
                .project
                .tracks
                .iter()
                .any(|t| t.id == edit.track)
        }) {
            self.track_name_edit = None;
        }
        self.prune_clip_selection();
        self.prune_track_selection();
    }
    fn clip_selected(&self, id: Id) -> bool {
        self.selected_clip == Some(id) || self.selected_clips.contains(&id)
    }
    fn selected_clip_snapshots(&self) -> Vec<SelectedClip> {
        let mut clips: Vec<_> = self
            .session
            .project
            .tracks
            .iter()
            .enumerate()
            .flat_map(|(track_index, track)| {
                track
                    .clips
                    .iter()
                    .filter(|clip| self.clip_selected(clip.id))
                    .map(move |clip| SelectedClip {
                        track: track.id,
                        track_index,
                        clip: clip.clone(),
                    })
            })
            .collect();
        clips.sort_by_key(|entry| (entry.track_index, entry.clip.start_frame));
        clips
    }
    fn select_clip(&mut self, id: Id, track: Id, toggle: bool) {
        self.portion = None;
        if toggle {
            self.selected_clips.extend(self.selected_clip);
            if self.selected_clips.remove(&id) {
                self.selected_clip = self.selected_clip.filter(|primary| *primary != id);
            } else {
                self.selected_clips.insert(id);
                self.selected_clip = Some(id);
            }
            self.select_tracks_for_clips(Some(track));
        } else {
            self.selected_clips = HashSet::from([id]);
            self.selected_clip = Some(id);
            self.select_track(track, false);
        }
    }
    fn select_tracks_for_clips(&mut self, fallback: Option<Id>) {
        let mut tracks = HashSet::new();
        let mut first = None;
        let mut primary_track = None;
        for track in &self.session.project.tracks {
            for clip in &track.clips {
                if self.selected_clips.contains(&clip.id) {
                    tracks.insert(track.id);
                    first.get_or_insert((clip.id, track.id));
                    if self.selected_clip == Some(clip.id) {
                        primary_track = Some(track.id);
                    }
                }
            }
        }
        if let Some((clip, track)) = first {
            if primary_track.is_none() {
                self.selected_clip = Some(clip);
            }
            self.select_track(primary_track.unwrap_or(track), false);
            self.selected_tracks = tracks;
        } else if let Some(track) = fallback {
            self.select_track(track, false);
        }
    }
    fn select_track_clips(&mut self, track: Id) {
        let Some(track_data) = self.session.project.tracks.iter().find(|t| t.id == track) else {
            return;
        };
        self.selected_clips = track_data.clips.iter().map(|clip| clip.id).collect();
        self.selected_clip = track_data
            .clips
            .iter()
            .min_by_key(|clip| clip.start_frame)
            .map(|clip| clip.id);
        self.select_track(track, false);
    }
    fn prune_clip_selection(&mut self) {
        let ids: HashSet<_> = self
            .session
            .project
            .tracks
            .iter()
            .flat_map(|track| &track.clips)
            .map(|clip| clip.id)
            .collect();
        self.selected_clips.retain(|id| ids.contains(id));
        self.selected_clip = self
            .selected_clip
            .filter(|id| ids.contains(id))
            .or_else(|| self.selected_clips.iter().copied().next());
    }
    fn copy_clip(&mut self, ctx: &egui::Context) {
        if self.copy_portion(ctx) {
            return;
        }
        let clips = self.selected_clip_snapshots();
        if clips.is_empty() {
            return;
        }
        let token = format!("{APP_NAME} clips {}", Id::new_v4());
        // Native paste events require a text token; decoded audio stays shared internally.
        ctx.copy_text(token.clone());
        self.clip_clipboard = Some(ClipClipboard {
            project: self.session.project.project_id,
            clips,
            token,
            anchor_frame: None,
        });
    }
    fn paste_clip(&mut self) {
        let Some(clipboard) = self.clip_clipboard.as_ref().filter(|clipboard| {
            clipboard.project == self.session.project.project_id && !clipboard.clips.is_empty()
        }) else {
            return;
        };
        let clips = clipboard.clips.clone();
        let project = &self.session.project;
        let Some(target_index) = self
            .selected_track
            .and_then(|id| project.tracks.iter().position(|track| track.id == id))
            .or_else(|| {
                project
                    .tracks
                    .iter()
                    .position(|track| track.id == clips[0].track)
            })
            .or_else(|| (!project.tracks.is_empty()).then_some(0))
        else {
            self.fail("Select a track before pasting clips");
            return;
        };
        let start = clipboard.anchor_frame.unwrap_or_else(|| {
            clips
                .iter()
                .map(|entry| entry.clip.start_frame)
                .min()
                .unwrap()
        });
        let first_track = clips[0].track_index;
        let mut next = project.clone();
        if let Err(error) = self.prepare_placement_tracks(
            &mut next,
            &clips
                .iter()
                .map(|entry| (target_index + entry.track_index - first_track, &entry.clip))
                .collect::<Vec<_>>(),
            true,
        ) {
            self.fail(error);
            return;
        }
        let mut placements = Vec::new();
        for mut entry in clips {
            entry.track_index = target_index + entry.track_index - first_track;
            entry.track = next.tracks[entry.track_index].id;
            let delta = i128::from(entry.clip.start_frame) - i128::from(start);
            let Some(position) = i128::from(project.transport.playhead_frame)
                .checked_add(delta)
                .filter(|position| (0..=i128::from(u64::MAX)).contains(position))
            else {
                self.fail("Clip placement exceeds the timeline");
                return;
            };
            let position = position as u64;
            entry.clip.start_frame = position;
            placements.push(entry);
        }
        self.insert_clips(next, placements, 0);
    }
    fn insert_clips(
        &mut self,
        mut project: daw_core::Project,
        mut clips: Vec<SelectedClip>,
        primary: usize,
    ) {
        for entry in &mut clips {
            entry.clip.id = Id::new_v4();
        }
        let placements = clips
            .iter()
            .map(|entry| daw_core::ClipPlacement {
                track_id: entry.track,
                clip: entry.clip.clone(),
            })
            .collect();
        match project.edit(Edit::OverwriteClips(placements)) {
            Ok(()) => {
                let mut ids: Vec<_> = clips.iter().map(|entry| entry.clip.id).collect();
                ids.swap(0, primary);
                if self.prepare_audio_edit(&project, Some((clips[primary].track, ids))) {
                    return;
                }
                self.session.project = project;
                self.selected_clip = Some(clips[primary].clip.id);
                self.selected_clips = clips.iter().map(|entry| entry.clip.id).collect();
                self.select_tracks_for_clips(Some(clips[primary].track));
                self.changed();
            }
            Err(error) => self.fail(error),
        }
    }
    fn clip_actions_available(&self, ctx: &egui::Context) -> bool {
        self.clip_actions_allowed(ctx, true)
    }

    fn clip_actions_allowed(&self, ctx: &egui::Context, check_drag: bool) -> bool {
        self.view_mode != ViewMode::Instrument
            && self.edit_shortcuts_allowed(ctx, check_drag)
            && !self.arrangement_has_focus(ctx)
            && (!ctx.egui_wants_keyboard_input()
                || unit_selection::focused_navigation(ctx).is_some_and(|(_, lane)| {
                    matches!(
                        lane,
                        unit_selection::Navigation::Tracks | unit_selection::Navigation::Returns
                    )
                }))
    }

    fn compact_tracks_gesture_active(&self) -> bool {
        #[cfg(test)]
        if self.track_browser.has_gesture() {
            return true;
        }
        false
    }

    fn edit_shortcuts_available(&self, ctx: &egui::Context) -> bool {
        self.edit_shortcuts_allowed(ctx, true)
    }

    fn edit_shortcuts_bright(&self, ctx: &egui::Context) -> bool {
        !self.drag_feedback.active() && self.edit_shortcuts_allowed(ctx, false)
    }

    fn edit_shortcuts_allowed(&self, ctx: &egui::Context, check_drag: bool) -> bool {
        self.editing_available(false, check_drag)
            && !self.instrument_ui.editing_name()
            && ctx.input(|input| input.focused)
            && (!check_drag
                || (!self.timeline_editor.resizing()
                    && !self.compact_tracks_gesture_active()
                    && self.drag.is_none()
                    && self.track_drag.is_none()
                    && self.loop_drag.is_none()
                    && self.marquee.is_none()
                    && self.portion_drag.is_none()))
    }

    pub fn clip_action_enabled(&self, action: ClipAction, ctx: &egui::Context) -> bool {
        self.clip_action_available(action, ctx, true)
    }

    fn clip_action_available(
        &self,
        action: ClipAction,
        ctx: &egui::Context,
        check_drag: bool,
    ) -> bool {
        self.clip_actions_allowed(ctx, check_drag)
            && match action {
                ClipAction::Bounce => {
                    self.selection_shortcut_environment_available(ctx)
                        && self.bounce_request_enabled(daw_core::BounceMode::Clips)
                }
                ClipAction::Copy => {
                    self.portion_has_content()
                        || self
                            .session
                            .project
                            .tracks
                            .iter()
                            .any(|track| track.clips.iter().any(|clip| self.clip_selected(clip.id)))
                }
                ClipAction::Merge => {
                    self.view_mode.has_clip_lanes()
                        && self
                            .session
                            .project
                            .can_merge_clips(&self.selected_clip_ids())
                }
                ClipAction::Split => {
                    self.view_mode.has_clip_lanes()
                        && !self
                            .clips_crossed_by_playhead(&self.selected_clip_ids())
                            .is_empty()
                }
                ClipAction::Paste => self.clip_clipboard.as_ref().is_some_and(|clipboard| {
                    clipboard.project == self.session.project.project_id
                        && !self.session.project.tracks.is_empty()
                        && (self.view_mode.has_clip_lanes()
                            || !clipboard.clips.iter().any(|entry| {
                                self.session.project.assets.iter().any(|asset| {
                                    asset.id == entry.clip.asset_id && asset.midi_pattern.is_some()
                                })
                            }))
                }),
            }
    }

    pub fn perform_clip_action(&mut self, action: ClipAction, ctx: &egui::Context) {
        if !self.clip_action_enabled(action, ctx) {
            return;
        }
        match action {
            ClipAction::Bounce => self.start_bounce(daw_core::BounceMode::Clips, None, ctx),
            ClipAction::Copy => self.copy_clip(ctx),
            ClipAction::Paste => self.paste_clip(),
            ClipAction::Merge => self.merge_clips(&self.selected_clip_ids()),
            ClipAction::Split => {
                let ids = self.selected_clip_ids();
                self.split_at(&ids);
            }
        }
    }

    fn selected_clip_ids(&self) -> Vec<Id> {
        self.session
            .project
            .tracks
            .iter()
            .flat_map(|track| &track.clips)
            .filter(|clip| self.clip_selected(clip.id))
            .map(|clip| clip.id)
            .collect()
    }

    fn clips_crossed_by_playhead(&self, ids: &[Id]) -> Vec<Id> {
        let at = self.session.project.transport.playhead_frame;
        ids.iter()
            .copied()
            .filter(|id| {
                self.session.project.tracks.iter().any(|track| {
                    track
                        .clips
                        .iter()
                        .any(|clip| clip.id == *id && clip.start_frame < at && at < clip.end())
                })
            })
            .collect()
    }

    fn merge_clips(&mut self, ids: &[Id]) {
        if !self.editing_enabled() {
            return;
        }
        let (project, id) = match self.session.project.merged_clips(ids) {
            Ok(merged) => merged,
            Err(error) => {
                self.fail(error);
                return;
            }
        };
        if project == self.session.project {
            if let Some(track) = project
                .tracks
                .iter()
                .find(|t| t.clips.iter().any(|c| c.id == id))
            {
                self.select_clip(id, track.id, false);
            }
            return;
        }
        let track = project
            .tracks
            .iter()
            .find(|track| track.clips.iter().any(|clip| clip.id == id))
            .unwrap()
            .id;
        if self.prepare_audio_edit(&project, Some((track, vec![id]))) {
            return;
        }
        self.session.project = project;
        self.select_clip(id, track, false);
        self.prune_clip_selection();
        self.changed();
    }

    fn split_at(&mut self, ids: &[Id]) {
        if !self.editing_enabled() {
            return;
        }
        let at = self.session.project.transport.playhead_frame;
        let (project, new_ids) =
            match self
                .session
                .project
                .split_clips(ids, at, self.settings.midi_note_split)
            {
                Ok(split) => split,
                Err(error) => {
                    self.fail(error);
                    return;
                }
            };
        if new_ids.is_empty() {
            return;
        }
        let mut selection = Vec::new();
        if let Some(primary) = self.selected_clip {
            selection.push(primary);
        }
        for id in self
            .selected_clips
            .iter()
            .copied()
            .chain(ids.iter().copied())
            .chain(new_ids.iter().copied())
        {
            if !selection.contains(&id) {
                selection.push(id);
            }
        }
        let track = self.selected_track.or_else(|| {
            project.tracks.iter().find_map(|track| {
                track
                    .clips
                    .iter()
                    .any(|clip| clip.id == new_ids[0])
                    .then_some(track.id)
            })
        });
        if self.prepare_audio_edit(&project, track.map(|track| (track, selection.clone()))) {
            return;
        }
        self.session.project = project;
        self.selected_clip = selection.first().copied();
        self.selected_clips = selection.into_iter().collect();
        self.prune_clip_selection();
        self.changed();
    }

    fn clip_shortcuts(&mut self, ctx: &egui::Context) {
        if !self.clip_actions_available(ctx) {
            return;
        }
        self.clipboard_shortcuts(ctx);
        let native_menu = self.native_menu;
        let (split, merge) = ctx.input_mut(|input| {
            (
                !native_menu && input.consume_shortcut(&ClipAction::Split.shortcut()),
                !native_menu && input.consume_shortcut(&ClipAction::Merge.shortcut()),
            )
        });
        if split {
            self.perform_clip_action(ClipAction::Split, ctx);
        }
        if merge {
            self.perform_clip_action(ClipAction::Merge, ctx);
        }
    }
    fn root_waker(ctx: &egui::Context) -> impl Fn() + Send + Sync + 'static {
        let ctx = ctx.clone();
        move || ctx.request_repaint_of(egui::ViewportId::ROOT)
    }

    fn bind_root(&mut self, ctx: &egui::Context) {
        if self.root_context.is_some() {
            return;
        }
        self.root_context = Some(ctx.clone());
        if let Some(output) = &self.output {
            output.set_waker(Self::root_waker(ctx));
        }
        if let Some(worker) = &self.background_media.worker {
            worker.set_waker(Self::root_waker(ctx));
        }
        self.bind_midi_wake();
        // Polling this frame picks up results retained before a context existed.
    }

    fn install_output(&mut self, output: AudioOutput) {
        if let Some(ctx) = &self.root_context {
            output.set_waker(Self::root_waker(ctx));
            // Construction may have published a reply before the wake was installed.
            ctx.request_repaint_of(egui::ViewportId::ROOT);
        }
        self.output = Some(output);
    }

    pub fn show(&mut self, ui: &mut egui::Ui) {
        self.bind_root(ui.ctx());
        self.drag_feedback.update(ui.ctx());
        self.source_tempo.begin_frame();
        if self.view_mode != ViewMode::Timeline {
            self.timeline_clips_focused = false;
        }
        if self.settings_modal() || self.project_prompt_kind().is_some() {
            dialogs::disable_workspace(ui);
        }
        self.themes.poll(ui.ctx(), &self.settings);
        self.sync_settings_theme(ui.ctx());
        self.poll_hosting(ui.ctx());
        self.update_bounce_input_guard(ui.ctx());
        self.update_clip_edge_mode(ui);
        self.editor_transients
            .poll(self.session.project.project_id, ui.ctx());
        if !self.lower_editor_visible() || self.job.is_some() || self.background_media.required {
            self.editor_transients.cancel();
        }
        self.sync_exciter_audition();
        self.collection_input_ready =
            ui.is_enabled() && ui.ctx().input(|i| i.focused) && !ui.ctx().text_edit_focused();
        crate::unit_power::restore_focus(ui.ctx());
        let source_operation = self.source_operation_preserves_selection();
        if !source_operation && !egui::Popup::is_any_open(ui.ctx()) {
            self.collection_focus = ui.ctx().memory(|m| m.focused());
        }
        if !self.lower_editor_visible() {
            self.midi_editor.content.playhead_drag = Default::default();
        }
        // Cancellation below can retire a gesture before Escape reaches selection.
        let selection_escape_available = self.selection_escape_available(ui.ctx())
            && !self.beat_step_stroke_active()
            && self.midi_editor.content.playhead_drag.frame().is_none();
        self.cancel_unavailable_beat_step_stroke(ui);
        self.ensure_history();
        strip_reorder::begin_frame(
            ui,
            egui::Id::new((
                self.session.project.project_id,
                self.selected_track,
                self.view_mode.label(),
            )),
            self.edit_environment_available(),
        );
        self.strip_dragging = strip_reorder::drag_active(ui.ctx());
        self.update_chord_drag(ui);
        self.update_source_drag(ui);
        self.cancel_unavailable_effect_drag(ui);
        self.cancel_unavailable_component_drag(ui);
        if !source_operation
            && (self.view_mode != mixer::ViewMode::Instrument
                || !self.edit_environment_available()
                || !ui.is_enabled()
                || ui.input(|input| !input.focused)
                || self.instrument_ui.track != self.selected_instrument_owner())
        {
            self.instrument_ui.cancel();
        }
        let ctx = ui.ctx().clone();
        self.poll();
        if self.settings.auto_update && self.updater.is_none() {
            self.updater = Some(Self::app_updater());
        }
        if let Some(updater) = &mut self.updater {
            updater.poll(self.settings.auto_update);
            if updater.status().busy {
                ctx.request_repaint_after(Duration::from_millis(100));
            }
        }
        self.poll_midi(ui.ctx());
        self.restart_for_update();
        let midi_selection = (
            self.selected_track,
            self.midi.armed.len(),
            self.midi.audio_armed_count(),
        );
        self.poll_bounce_publication();
        self.poll_audio_devices(&ctx);
        // Publish completed jobs before a new pointer gesture starts its own undo step.
        if ui.is_enabled()
            && self.edit_environment_available()
            && ui.input(|i| i.pointer.any_pressed())
            && let Some(history) = &mut self.history
        {
            history.begin_group();
        }
        if self.instrument_ui.track != self.selected_instrument_owner() {
            self.instrument_ui.cancel();
            self.instrument_ui.track = self.selected_instrument_owner();
            self.instrument_ui.layer_page = None;
            self.instrument_ui.selected_layers.clear();
            self.instrument_ui.selected_layer = self
                .selected_instrument_owner()
                .and_then(|id| self.session.project.instrument_snapshot(id))
                .and_then(|i| i.layers.first().map(|l| l.id).or(Some(i.main.id)));
            self.instrument_catalog.clear();
        }
        if let Some(drag) = &mut self.drag {
            drag.duplicate = drag.mode == ClipDragMode::Move
                && ctx.input(|input| clip_copy_modifier(input.modifiers));
        }
        if ui.is_enabled() {
            self.history_shortcuts(&ctx);
        }
        self.update_file_hover(&ctx);
        if !self.native_menu
            && let Some(action) = self.take_file_shortcut(&ctx)
        {
            self.perform_file_action(action);
        }
        if !self.native_menu
            && (self.settings_enabled() || self.settings_open)
            && ctx.input_mut(|input| input.consume_shortcut(&Self::settings_shortcut()))
        {
            self.open_settings();
        }
        if let Some(output) = &mut self.output {
            output.drain();
            if let Some(error) = output.take_preparation_error() {
                if self.bounce_status.is_some() {
                    if let Some(status) = &mut self.bounce_status {
                        status.state = job_report::State::Failed(error);
                        status.publishing = false;
                    }
                    let _ = output.sync_reconstructed(self.session.plan());
                } else {
                    self.error = Some(error);
                }
            }
            self.session.project.transport.playhead_frame = output.displayed_frame();
            if output.status.source_failed.load(Ordering::Relaxed) {
                let error = output
                    .source_error()
                    .unwrap_or_else(|| "Cannot read prepared disk audio. Playback stopped.".into());
                if let Some(status) = &mut self.bounce_status {
                    status.state = job_report::State::Failed(error);
                    status.progress.cancel.store(true, Ordering::Release);
                } else {
                    self.error = Some(error);
                }
                self.output = None;
            } else if output.status.failed.load(Ordering::Relaxed) {
                let error = "Audio output failed or disconnected. Playback stopped.".to_owned();
                if let Some(status) = &mut self.bounce_status {
                    status.state = job_report::State::Failed(error);
                    status.progress.cancel.store(true, Ordering::Release);
                } else {
                    self.error = Some(error);
                }
                self.output = None;
            }
        }
        self.advance_recording_preview();
        let deferred_close = self.settings_window.take_root_close();
        if !self.allow_close && (deferred_close || ctx.input(|i| i.viewport().close_requested())) {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.request_desktop_close();
        }
        if self.allow_close {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        self.update_window_title(&ctx);
        if ui.is_enabled()
            && (self.edit_environment_available() || self.midi.busy())
            && transport_controls::take_play_pause(&ctx)
        {
            self.toggle_playback();
        }
        if ui.is_enabled() {
            if !self.native_menu
                && self.loop_shortcut_available(&ctx)
                && TransportAction::Loop.take_shortcut(&ctx)
            {
                self.perform_transport_action(TransportAction::Loop);
            }
            if selection_escape_available {
                self.selection_escape(&ctx);
            }
            self.view_shortcuts(&ctx);
        }
        if ui.is_enabled() && (self.settings_modal() || self.project_prompt_kind().is_some()) {
            dialogs::disable_workspace(ui);
        }
        egui::Panel::top("toolbar")
            .frame(egui::Frame::new().fill(
                if cfg!(target_os = "windows")
                    && self.settings.titlebar == settings::TitlebarStyle::Custom
                {
                    egui::Color32::TRANSPARENT
                } else {
                    theme::workspace_chrome(ui.ctx())
                },
            ))
            // The shared workspace owns this edge in every view.
            .show_separator_line(false)
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.add_enabled_ui(self.transport_toolbar_available(), |ui| self.toolbar(ui));
            });
        let status = egui::Panel::bottom("status")
            .show_separator_line(false)
            .frame(
                egui::Frame::side_top_panel(ui.style())
                    .fill(theme::workspace_chrome(ui.ctx()))
                    .outer_margin(egui::Margin {
                        top: i8::from(!self.settings.page_frame),
                        ..egui::Margin::ZERO
                    }),
            );
        let status = status.show(ui, |ui| {
            rows::centered(ui, toolbars::CONTROL_HEIGHT, |ui| {
                if self.job.is_some() {
                    ui.spinner();
                    ui.label(
                        self.normalization_status_text()
                            .or_else(|| self.collection_status_text())
                            .or_else(|| {
                                self.separation_status
                                    .as_ref()
                                    .map(|status| status.running_text().to_owned())
                            })
                            .unwrap_or_else(|| self.busy.clone()),
                    );
                    if self.settings_cancel.is_some()
                        && ui.is_enabled()
                        && ui.button("Cancel").clicked()
                    {
                        if let Some(cancel) = &self.settings_cancel {
                            cancel.store(true, Ordering::Relaxed);
                        }
                        // Keep cancellable maintenance and preparation receivers until
                        // acknowledgement. Their publication paths reject cancelled results.
                        if self.separation_status.is_none()
                            && self.bounce_status.is_none()
                            && !self.bounce_input_blocked
                            && self.normalize_progress.is_none()
                            && self.collection_status.is_none()
                            && self.source_cleanup.is_none()
                            && !self.separation_models.running()
                        {
                            self.settings_cancel = None;
                            // Other preparation jobs reject late publication.
                            self.job = None;
                            self.placement_preview = None;
                            self.arrangement.pending_tempo_points = None;
                            self.busy.clear();
                        }
                    }
                } else if self.background_media.required {
                    self.background_media_status(ui);
                } else if self.regular_save.is_some() {
                    ui.spinner();
                    ui.label("Saving project");
                } else if let Some(message) = self.collection_status_text() {
                    ui.label(message);
                } else {
                    ui.label(if self.dirty {
                        "Unsaved changes"
                    } else {
                        "Ready"
                    });
                }
                ui.separator();
                ui.label(format!(
                    "{} kHz · {} samples · WAV",
                    self.session.project.sample_rate_hz as f32 / 1000.0,
                    self.session.project.buffer_size_frames
                ))
                .on_hover_text(format!(
                    "Estimated audio memory: {:.1} MiB",
                    daw_media::audio_memory_bytes() as f64 / (1024.0 * 1024.0)
                ));
                let details_available =
                    !ui.ctx().text_edit_focused() && self.track_name_edit.is_none();
                if drag::guarded(
                    ui,
                    details_available && self.edit_shortcuts_available(ui.ctx()),
                    details_available && self.edit_shortcuts_bright(ui.ctx()),
                    |ui| diagnostic_details::button(ui, true, "Show memory details"),
                )
                .inner
                .clicked()
                {
                    self.diagnostic_details = Some(diagnostic_details::Report::Memory);
                }
                if let Some(output) = &self.output {
                    ui.separator();
                    ui.label(&output.description);
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add_enabled_ui(
                        self.job.is_none()
                            && self.export_dialog.is_none()
                            && self.overwrite.is_none()
                            && self.export_status.is_none()
                            && self.separation_status.is_none()
                            && self.bounce_status.is_none()
                            && !self.bounce_input_blocked
                            && self.normalize_dialog.is_none()
                            && self.collection_status.is_none()
                            && self.project_name_dialog.is_none()
                            && self.background_media.stretch_upgrade_notice.is_none()
                            && self.project_settings.is_none()
                            && !self.settings_modal()
                            && self.diagnostic_details.is_none(),
                        |ui| self.selection_control(ui),
                    );
                    ui.label("Selection");
                });
            });
            for notice in &self.notices {
                ui.colored_label(theme::palette(ui.ctx()).warning, notice);
            }
            if !self.notices.is_empty() && ui.small_button("Dismiss notices").clicked() {
                self.notices.clear();
            }
        });
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(theme::palette(ui.ctx()).background))
            .show(ui, |ui| {
                ui.add_enabled_ui(
                    self.job.is_none()
                        && self.export_dialog.is_none()
                        && self.overwrite.is_none()
                        && self.export_status.is_none()
                        && self.separation_status.is_none()
                        && self.bounce_status.is_none()
                        && !self.bounce_input_blocked
                        && self.normalize_dialog.is_none()
                        && self.collection_status.is_none()
                        && self.project_name_dialog.is_none()
                        && self.background_media.stretch_upgrade_notice.is_none()
                        && self.project_settings.is_none()
                        && !self.settings_modal()
                        && self.diagnostic_details.is_none(),
                    |ui| self.workspace(ui),
                );
            });
        if !self.settings.page_frame {
            let status = status.response.rect;
            ui.painter().rect_filled(
                Rect::from_min_size(status.min, Vec2::new(status.width(), 1.0)),
                0.0,
                theme::workspace_chrome(ui.ctx()),
            );
            ui.painter().hline(
                (status.left() + timeline_toolbar::WIDTH)
                    ..=self.workspace_right_rail(status).left(),
                status.top() + 0.5,
                Stroke::new(1.0, theme::palette(ui.ctx()).border),
            );
        }
        self.sync_live_note_pitches(&ctx, self.is_playing());
        self.cancel_released_effect_drag(ui);
        strip_reorder::end_frame(&ctx);
        self.strip_dragging = strip_reorder::drag_active(&ctx);
        let wanted = self
            .graph_preview
            .desired(&self.session.project, ctx.cumulative_frame_nr());
        if (self.sync_needed
            || self
                .graph_preview
                .needs_sync(&wanted, self.output.is_some()))
            && self.bounce_pending.is_none()
            && !self.reconcile_background_media()
        {
            match graph_preview::State::plan(&self.session, wanted.as_ref()) {
                Ok(plan) => {
                    let success = self.output.as_mut().is_none_or(|output| {
                        if self.graph_preview.auditioning() && wanted.is_none() {
                            output
                                .sync_preview(plan, self.settings.playback_seek)
                                .is_ok()
                        } else {
                            output
                                .sync_with_mode(plan, self.settings.playback_seek)
                                .is_ok()
                        }
                    });
                    if success {
                        self.sync_needed = false;
                        self.graph_preview.synced(wanted, self.output.is_some());
                    }
                }
                Err(error) => self.error = Some(error),
            }
        }
        if self.background_media.required {
            self.sync_needed = false;
        }
        self.poll_chord_audition(&ctx, ui.is_enabled());
        self.prepare_idle_audio();
        self.remember_editor_viewports();
        self.dialogs(&ctx);
        if !source_operation && !self.source_operation_preserves_selection() {
            self.effects_catalog.clear_if_unfocused(
                &ctx,
                (self.view_mode.has_effects() && self.effects_catalog_visible())
                    && ui.is_enabled()
                    && self.edit_environment_available(),
                self.effects_drag
                    .as_ref()
                    .is_some_and(|drag| drag.is_library()),
            );
            self.chords.catalog.clear_if_unfocused(
                &ctx,
                ViewPanel::Chords.catalog_interactive_in(self.view_mode)
                    && self.chords_visible()
                    && ui.is_enabled()
                    && self.edit_environment_available(),
                self.chords.drag.is_some(),
            );
            self.instrument_catalog.clear_if_unfocused(
                &ctx,
                ViewPanel::Components.catalog_interactive_in(self.view_mode)
                    && self.components_visible()
                    && ui.is_enabled()
                    && self.edit_environment_available(),
                self.component_drag.is_some(),
            );
            if !self.selected_effects.is_empty()
                && !(self.edit_environment_available() && crate::unit_power::keeps_selection(ui))
                && self.effects_lane_focus.lost(
                    &ctx,
                    self.view_mode.has_effects()
                        && (self.effects_lane_visible() || self.view_mode == ViewMode::Instrument)
                        && ui.is_enabled()
                        && self.edit_environment_available(),
                    self.effects_drag
                        .as_ref()
                        .is_some_and(|drag| !drag.is_library()),
                )
            {
                self.selected_effects.clear();
                ctx.request_repaint();
            }
        }
        if self.view_mode == ViewMode::Instrument {
            self.finish_clip_drag(ui);
        }
        if ui.is_enabled() {
            self.apply_timeline_focus(&ctx);
            self.bounce_shortcuts(&ctx);
            self.clip_shortcuts(&ctx);
            self.select_all_shortcuts(&ctx);
            self.track_shortcuts(&ctx);
        }
        if self.job.is_none()
            && self.export_status.is_none()
            && self.separation_status.is_none()
            && self.bounce_status.is_none()
            && !self.bounce_input_blocked
            && self.normalize_dialog.is_none()
            && self.collection_status.is_none()
            && self.project_name_dialog.is_none()
            && self.background_media.stretch_upgrade_notice.is_none()
            && self.project_settings.is_none()
            && !self.settings_modal()
            && self.diagnostic_details.is_none()
        {
            let sampler_file = ctx
                .input(|i| i.pointer.latest_pos())
                .and_then(|p| self.sampler_drop_target(p))
                .zip(ctx.input(|i| i.raw.dropped_files.first().cloned()));
            if self.file_action_enabled(FileAction::Import)
                && let Some(subtrack) = self.beat_sample_drop
                && let Some(dropped) = ctx.input(|i| i.raw.dropped_files.first().cloned())
            {
                self.file_drop_target = None;
                if ctx.input(|i| i.raw.dropped_files.len()) == 1 {
                    self.load_beat_sampler_file(subtrack, dropped.path().to_path_buf());
                } else {
                    self.fail("Drop one audio file onto a beat subtrack");
                }
            } else if self.edit_environment_available()
                && let Some((target, dropped)) = sampler_file
            {
                self.file_drop_target = None;
                if ctx.input(|i| i.raw.dropped_files.len()) > 1 {
                    self.fail("Drop one audio file onto an instrument layer");
                } else {
                    let on_unit = ctx
                        .input(|i| i.pointer.latest_pos())
                        .is_some_and(|pointer| {
                            self.sampler_unit_drop_target(pointer) == Some(target)
                        });
                    if on_unit {
                        self.load_sampler_file(target, dropped.path().to_path_buf());
                    } else {
                        self.load_layer_sampler_file(target, dropped.path().to_path_buf());
                    }
                }
            } else if self.file_action_enabled(FileAction::Import)
                && let Some(dropped) = ctx.input(|i| i.raw.dropped_files.first().cloned())
                && let Some(target) = self.file_drop_target.take()
            {
                let path = dropped.path().to_path_buf();
                let prepared = self.file_hover.take().filter(|hover| hover.path == path);
                self.clear_beat_subtrack_context();
                self.master_selected = false;
                self.selected_track = target.track;
                self.selected_tracks.clear();
                if let Some(track) = target.track {
                    self.select_track(track, false);
                }
                self.import_at(
                    path,
                    target.track,
                    target.raw_start,
                    prepared,
                    target.snap_zoom,
                    true,
                );
            }
            self.delete_clip_shortcut(&ctx, ui.is_enabled());
        }
        if self.hosting.gestures.is_empty()
            && ctx.input(|i| !i.pointer.any_down() || !i.focused)
            && let Some(history) = &mut self.history
        {
            history.finish_group();
        }
        self.configure_audio_cache(
            ctx.input(|i| i.pointer.any_down())
                || self.job.is_some()
                || self.background_media.running,
        );
        if self.midi.service.is_some()
            && midi_selection
                != (
                    self.selected_track,
                    self.midi.armed.len(),
                    self.midi.audio_armed_count(),
                )
        {
            ctx.request_repaint();
        }
        self.schedule_midi_poll(&ctx);
        let now = std::time::Instant::now();
        if self.is_playing()
            || self.output.as_ref().is_some_and(|o| o.preparing())
            || self.job.is_some()
            || self.regular_save.is_some()
            || self.background_media.running
            || self.sync_needed
            || self.file_hover.as_ref().is_some_and(|h| h.audio.is_none())
        {
            self.repaint_until = Some(now + Duration::from_millis(250));
        }
        if self.repaint_until.is_some_and(|until| now < until) {
            ctx.request_repaint_after(Duration::from_millis(16));
        }
        self.collection_input_ready =
            ui.is_enabled() && ctx.input(|i| i.focused) && !ctx.text_edit_focused();
        if !source_operation
            && !self.source_operation_preserves_selection()
            && !egui::Popup::is_any_open(&ctx)
        {
            self.collection_focus = ctx.memory(|m| m.focused());
        }
        // egui may release text focus at frame start when Escape is pressed.
        self.selection_text_focus = ctx
            .memory(|memory| memory.focused())
            .filter(|_| ctx.text_edit_focused());
        self.restore_cleanup_focus(&ctx);
        self.source_tempo.finish_frame(&ctx);
    }
    fn file_menu(&mut self, ui: &mut egui::Ui) {
        ui.set_min_width(220.0);
        for action in FileAction::ALL
            .into_iter()
            .filter(|action| *action != FileAction::Import)
        {
            if action == FileAction::CollectSources {
                menus::separator(ui);
                menus::submenu(ui, FileAction::PROJECT_MENU, |ui| self.project_menu(ui));
            }
            if FileAction::PROJECT_SOURCE_ACTIONS.contains(&action) {
                continue;
            }
            if action == FileAction::CloseProject {
                menus::separator(ui);
                let button = egui::Button::new("Settings…").shortcut_text(
                    toolbars::menu_shortcut_text(ui.ctx(), &Self::settings_shortcut()),
                );
                let bright = !self.drag_feedback.active() && self.settings_available(false);
                if drag::guarded(ui, self.settings_enabled(), bright, |ui| ui.add(button))
                    .inner
                    .clicked()
                {
                    ui.close();
                    self.open_settings();
                }
            }
            if matches!(
                action,
                FileAction::Save | FileAction::Export | FileAction::CloseProject
            ) {
                menus::separator(ui);
            }
            self.file_menu_action(ui, action);
            if action == FileAction::Open {
                self.open_recent_menu(ui);
            }
        }
    }

    fn open_recent_menu(&mut self, ui: &mut egui::Ui) {
        let enabled =
            self.file_action_enabled(FileAction::Open) && !self.recent_projects().is_empty();
        let mut selected = None;
        ui.add_enabled_ui(enabled, |ui| {
            menus::submenu(ui, FileAction::OPEN_RECENT_MENU, |ui| {
                for project in self.recent_projects() {
                    if ui
                        .button(&project.name)
                        .on_hover_text(project.folder.to_string_lossy())
                        .clicked()
                    {
                        selected = Some(project.folder.clone());
                        ui.close();
                    }
                }
            });
        });
        if let Some(folder) = selected {
            self.open_recent_project(folder);
        }
    }

    pub fn recent_projects(&self) -> &[settings::RecentProject] {
        &self.settings.recent_projects
    }

    pub fn open_recent_project(&mut self, folder: std::ffi::OsString) {
        if !self.file_action_enabled(FileAction::Open) {
            return;
        }
        if self.midi.audio_take && self.midi.busy() {
            self.finish_take_then(midi::DeferredFileAction::OpenRecent(folder));
        } else {
            self.request(Action::Open(PathBuf::from(folder)));
        }
    }

    fn finish_take_then(&mut self, action: midi::DeferredFileAction) {
        self.midi.file_after_audio_take = Some(action);
        if !self.midi.finalizing {
            self.midi_boundary(daw_output::MidiAction::Seal);
        }
    }

    fn project_menu(&mut self, ui: &mut egui::Ui) {
        let bright = !self.drag_feedback.active() && self.project_settings_available(false);
        if drag::guarded(ui, self.project_settings_enabled(), bright, |ui| {
            ui.button(FileAction::PROJECT_SETTINGS)
        })
        .inner
        .clicked()
        {
            ui.close();
            self.open_project_settings();
        }
        menus::separator(ui);
        for action in FileAction::ALL
            .into_iter()
            .filter(|action| FileAction::PROJECT_SOURCE_ACTIONS.contains(action))
        {
            self.file_menu_action(ui, action);
        }
    }

    fn file_menu_action(&mut self, ui: &mut egui::Ui, action: FileAction) {
        let mut button = egui::Button::new(action.label());
        if let Some(shortcut) = action.shortcut() {
            button = button.shortcut_text(toolbars::menu_shortcut_text(ui.ctx(), &shortcut));
        }
        let bright = !self.drag_feedback.active() && self.file_action_available(action, false);
        let response = drag::guarded(ui, self.file_action_enabled(action), bright, |ui| {
            ui.add(button)
        })
        .inner;
        let tooltip = toolbars::action_tooltip_text(ui.ctx(), action.label(), action.shortcut());
        let disabled_tooltip = if FileAction::PROJECT_SOURCE_ACTIONS.contains(&action) {
            self.file_action_disabled_hint(action)
                .map_or_else(|| tooltip.clone(), egui::WidgetText::from)
        } else {
            tooltip.clone()
        };
        let response = response
            .on_hover_text(tooltip)
            .on_disabled_hover_text(disabled_tooltip);
        if response.clicked() {
            ui.close();
            self.perform_file_action(action);
        }
    }

    fn edit_menu(&mut self, ui: &mut egui::Ui) {
        ui.set_min_width(220.0);
        self.history_menu(ui);
        for action in ClipboardAction::ALL {
            let button = egui::Button::new(action.label())
                .shortcut_text(toolbars::menu_shortcut_text(ui.ctx(), &action.shortcut()));
            let enabled = self.clipboard_action_enabled(action, ui.ctx());
            let bright = !self.drag_feedback.active()
                && self.clipboard_action_available(action, ui.ctx(), false);
            if drag::guarded(ui, enabled, bright, |ui| ui.add(button))
                .inner
                .clicked()
            {
                self.perform_clipboard_action(action, ui.ctx());
                ui.close();
            }
        }
        menus::separator(ui);
        let select_all = menus::action_button("Select All")
            .shortcut_text(toolbars::menu_shortcut_text(ui.ctx(), &SELECT_ALL_SHORTCUT));
        let bright = !self.drag_feedback.active() && self.select_all_available(ui.ctx(), false);
        if drag::guarded(ui, self.select_all_enabled(ui.ctx()), bright, |ui| {
            ui.add(select_all)
        })
        .inner
        .clicked()
        {
            self.perform_select_all(ui.ctx());
            ui.close();
        }
    }

    pub fn file_action_tooltip(&self, action: FileAction, ctx: &egui::Context) -> String {
        if FileAction::PROJECT_SOURCE_ACTIONS.contains(&action)
            && let Some(hint) = self.file_action_disabled_hint(action)
        {
            return hint.into();
        }
        toolbars::action_tooltip(ctx, action.label(), action.shortcut())
    }

    pub fn file_action_disabled_hint(&self, action: FileAction) -> Option<&'static str> {
        if !self.media_ready()
            && matches!(
                action,
                FileAction::Import
                    | FileAction::SaveAs
                    | FileAction::CollectSources
                    | FileAction::CleanUpSources
            )
        {
            return Some("Wait for project audio preparation");
        }
        if action == FileAction::CleanUpSources && self.session.recovered_working_copy() {
            return Some("Save As before cleaning up the recovered project");
        }
        (action == FileAction::CollectSources && self.session.folder.is_none())
            .then_some("Save the project before collecting its sources")
    }

    pub fn file_action_enabled(&self, action: FileAction) -> bool {
        self.file_action_available(action, true)
    }

    fn file_action_available(&self, action: FileAction, check_drag: bool) -> bool {
        if self.midi.audio_take
            && self.midi.busy()
            && matches!(
                action,
                FileAction::Save
                    | FileAction::SaveAs
                    | FileAction::New
                    | FileAction::Open
                    | FileAction::CloseProject
            )
        {
            return true;
        }
        self.regular_save.is_none()
            && (self.media_ready()
                || !matches!(
                    action,
                    FileAction::Import
                        | FileAction::SaveAs
                        | FileAction::CollectSources
                        | FileAction::CleanUpSources
                ) && (action != FileAction::Save || self.session.folder.is_some()))
            && (self.editing_available(false, check_drag)
                || self.midi.busy() && action == FileAction::Save)
            && (action != FileAction::Export || self.session.project.end() > 0)
            && (action != FileAction::CollectSources || self.collection_enabled())
            && (action != FileAction::CleanUpSources
                || self.source_action_ready()
                    && self.hosting.gestures.is_empty()
                    && !self.hosted_operation_pending()
                    && !self.session.recovered_working_copy())
    }

    // The test-only compact Tracks browser uses the older header layout.
    #[cfg(test)]
    fn unit_header_press_style(&self, ui: &mut egui::Ui) {
        let effect_press = self.effects_drag.as_ref().is_some_and(|drag| !drag.active);
        let component_press = self.component_drag.as_ref().is_some_and(|drag| {
            !drag.active
                && matches!(
                    drag.source,
                    instrument_component_drag::ComponentDragSource::Installed { .. }
                )
        });
        let layer_press = self.instrument_ui.has_layer_gesture() && !self.instrument_ui.dragging();
        if (effect_press || component_press || layer_press) && self.edit_environment_available() {
            ui.visuals_mut().disabled_alpha = 1.0;
        }
    }

    fn component_drag_active(&self) -> bool {
        self.component_drag.as_ref().is_some_and(|drag| drag.active)
    }

    fn effect_drag_active(&self) -> bool {
        self.effects_drag.as_ref().is_some_and(|drag| drag.active)
    }

    fn unit_drag_active(&self) -> bool {
        self.strip_dragging
            || self.component_drag_active()
            || self.effect_drag_active()
            || self.instrument_ui.dragging()
    }

    fn has_library_drag(&self) -> bool {
        self.effects_drag
            .as_ref()
            .is_some_and(|drag| drag.is_library())
            || self.component_drag.as_ref().is_some_and(|drag| {
                matches!(
                    drag.source,
                    instrument_component_drag::ComponentDragSource::Catalog { .. }
                )
            })
    }

    fn editing_enabled(&self) -> bool {
        self.editing_enabled_with_midi_selection(false)
    }

    // Selection does not mutate a pattern. Its inspector can stay enabled
    // without allowing edits during note moves, drawing, or other gestures.
    fn editing_enabled_with_midi_selection(&self, allow_selection: bool) -> bool {
        self.editing_available(allow_selection, true)
    }

    fn editing_available(&self, allow_selection: bool, check_drag: bool) -> bool {
        self.edit_environment_available()
            && (!check_drag
                || (!self.beat_dragging()
                    && !self.unit_drag_active()
                    && !self.has_library_drag()
                    && !self.clip_catalog_drag_active()
                    && self.drag.is_none()
                    && !(if allow_selection {
                        self.midi_editor.editing_note()
                    } else {
                        self.midi_editor.dragging()
                    })))
    }

    // Active gestures must check the environment without rejecting their own drag.
    fn edit_environment_available(&self) -> bool {
        self.edit_environment_available_with_job(false)
    }
    fn edit_environment_available_with_job(&self, allow_job: bool) -> bool {
        !self.midi.busy()
            && !self.midi.recovery_prompt()
            && (self.job.is_none() || allow_job)
            && !self.unsaved_prompt
            && !self.project_prompt_window.open_recent
            && self.overwrite.is_none()
            && self.export_dialog.is_none()
            && self.export_status.is_none()
            && self.separation_status.is_none()
            && self.bounce_status.is_none()
            && !self.bounce_input_blocked
            && self.normalize_dialog.is_none()
            && self.collection_status.is_none()
            && self.project_name_dialog.is_none()
            && self.background_media.stretch_upgrade_notice.is_none()
            && self.project_settings.is_none()
            && self.arrangement.draft.is_none()
            && !self.settings_modal()
            && self.diagnostic_details.is_none()
            && self.error.is_none()
    }

    fn take_file_shortcut(&self, ctx: &egui::Context) -> Option<FileAction> {
        // Match Save as before Save because egui permits extra Shift modifiers.
        FileAction::ALL.into_iter().rev().find(|action| {
            self.file_action_enabled(*action)
                && action.shortcut().is_some_and(|shortcut| {
                    ctx.input_mut(|input| input.consume_shortcut(&shortcut))
                })
        })
    }

    pub fn perform_file_action(&mut self, action: FileAction) {
        if !self.file_action_enabled(action) {
            return;
        }
        if self.midi.audio_take
            && self.midi.busy()
            && matches!(
                action,
                FileAction::New | FileAction::Open | FileAction::CloseProject
            )
        {
            self.finish_take_then(midi::DeferredFileAction::Menu(action));
            return;
        }
        match action {
            FileAction::New => self.request(Action::New),
            FileAction::CloseProject => self.request(Action::CloseProject),
            FileAction::Open => {
                if let Some(p) = rfd::FileDialog::new().pick_folder() {
                    self.request(Action::Open(p));
                }
            }
            FileAction::Import => {
                if let Some(p) = rfd::FileDialog::new()
                    .add_filter("Audio clips", daw_media::IMPORT_EXTENSIONS)
                    .pick_file()
                {
                    self.import(p);
                }
            }
            FileAction::Save => self.save(false),
            FileAction::SaveAs => self.save(true),
            FileAction::CollectSources => self.collect_sources(),
            FileAction::CleanUpSources => self.clean_up_sources(),
            FileAction::Export => {
                self.project_prompt_window.begin();
                self.export_dialog = Some(export_dialog::Draft::new(
                    self.export_request(self.export_settings),
                    self.session.project.end(),
                ));
            }
        }
    }
    fn set_tempo(&mut self, bpm: f32) {
        let events = self.session.project.tempo_events();
        let frame = self.session.project.transport.playhead_frame;
        let active = events
            .partition_point(|e| e.start_frame <= frame)
            .saturating_sub(1);
        if bpm == events[active].bpm {
            return;
        }
        let command = if self.session.project.timing.tempos.is_empty() {
            Edit::SetTempo { bpm }
        } else {
            let mut events = events;
            events[active].bpm = bpm;
            Edit::SetTempoEvents { events }
        };
        let mut candidate = self.session.project.clone();
        if let Err(error) = candidate.edit(command.clone()) {
            self.fail(format!("Tempo change rejected: {error}"));
            return;
        }
        self.edit(command);
    }
    fn timing_readout(&mut self, ui: &mut egui::Ui, playing: bool) {
        ui.add_enabled_ui(self.job.is_none() && !self.midi.busy(), |ui| {
            transport_controls::readout_group(ui, |ui| {
                ui.add_enabled_ui(!playing, |ui| {
                    let signature = self.active_signature();
                    match self.time_signature_control.show(ui, signature) {
                        Ok(Some(signature)) if signature != self.active_signature() => {
                            self.set_active_signature(signature)
                        }
                        Err(error) => self.fail(error),
                        _ => {}
                    }
                    transport_controls::readout_separator(ui);
                    self.tempo_control(ui);
                });
            });
        });
    }

    fn active_tempo(&self) -> f32 {
        self.session
            .project
            .musical_clock()
            .map_or(self.session.project.tempo_bpm, |c| {
                c.tempo_at(self.session.project.transport.playhead_frame)
            })
    }
    fn tempo_control(&mut self, ui: &mut egui::Ui) {
        let previous = self.active_tempo();
        if let Some(mut edit) = self.tempo_edit.take() {
            let mut output = egui::TextEdit::singleline(&mut edit.text)
                .id(ui.make_persistent_id("tempo"))
                .font(fonts::semibold(13.0))
                .text_color(theme::palette(ui.ctx()).text)
                .horizontal_align(egui::Align::Center)
                .desired_width(edit.width)
                .min_size(Vec2::new(edit.width, icons::TOOLBAR_BUTTON_SIZE))
                .show(ui);
            output.response.widget_info(|| {
                egui::WidgetInfo::text_edit(
                    ui.is_enabled(),
                    previous.to_string(),
                    &edit.text,
                    "Tempo (BPM)",
                )
            });
            #[cfg(test)]
            {
                self.tempo_bounds = output.response.rect;
            }
            if edit.focus && ui.is_enabled() {
                output.response.request_focus();
                output
                    .state
                    .cursor
                    .set_char_range(Some(egui::text::CCursorRange::two(
                        egui::text::CCursor::new(0),
                        egui::text::CCursor::new(edit.text.chars().count()),
                    )));
                output.state.store(ui.ctx(), output.response.id);
                edit.focus = false;
            }
            if let Some(action) = inline_edit_action(ui, &output.response) {
                output.response.surrender_focus();
                if action == InlineEditAction::Commit {
                    match edit.text.parse::<f32>() {
                        Ok(value) if value.is_finite() && value > 0.0 => {
                            self.set_tempo(value);
                        }
                        _ => self.fail("Tempo must be a positive finite BPM value"),
                    }
                }
            } else {
                self.tempo_edit = Some(edit);
            }
        } else {
            let response = transport_monitor_control(
                ui,
                &format!("{previous}bpm"),
                "Tempo",
                3,
                Sense::click_and_drag(),
            )
            .response
            .on_hover_cursor(egui::CursorIcon::ResizeVertical);
            #[cfg(test)]
            {
                self.tempo_bounds = response.rect;
            }
            let drag_id = response.id.with("whole-bpm-drag");
            if response.drag_started() {
                ui.data_mut(|data| {
                    data.insert_temp(drag_id, musical_time::TempoValueDrag::new(previous))
                });
            }
            if response.double_clicked() {
                self.tempo_edit = Some(TempoEdit {
                    text: previous.to_string(),
                    focus: true,
                    width: response.rect.width(),
                });
            } else if response.dragged_by(egui::PointerButton::Primary)
                && ui.is_enabled()
                && ui.input(|input| input.focused)
            {
                let delta = response.drag_delta().y;
                if delta != 0.0 {
                    let fine = ui.input(|input| input.modifiers.shift);
                    let value = ui.data_mut(|data| {
                        let mut drag = data
                            .get_temp::<musical_time::TempoValueDrag>(drag_id)
                            .unwrap_or_else(|| musical_time::TempoValueDrag::new(previous));
                        let value = drag.update(delta, fine);
                        data.insert_temp(drag_id, drag);
                        value
                    });
                    if value != previous {
                        self.set_tempo(value);
                    }
                }
            }
            if response.drag_stopped() {
                ui.data_mut(|data| data.remove::<musical_time::TempoValueDrag>(drag_id));
            }
        }
    }
    fn time_control(&mut self, ui: &mut egui::Ui) {
        let frame = self.session.project.transport.playhead_frame;
        let monitor = transport_monitor_control(
            ui,
            &transport_time_at_rate(frame, self.session.project.sample_rate_hz),
            "Time",
            0,
            Sense::hover(),
        );
        let responses: [egui::Response; 3] = std::array::from_fn(|index| {
            // Seconds include the decimal fraction; each unit includes its suffix.
            let right = if index < 2 {
                monitor.digit_bounds[index + 1].left()
            } else {
                monitor.response.rect.right()
            };
            let bounds = Rect::from_min_max(
                monitor.digit_bounds[index].min,
                Pos2::new(right, monitor.response.rect.bottom()),
            );
            ui.interact(bounds, monitor.response.id.with(index), Sense::drag())
                .on_hover_cursor(egui::CursorIcon::ResizeVertical)
                .on_hover_text(monitor.text.as_str())
        });
        #[cfg(test)]
        {
            self.time_bounds = responses.each_ref().map(|response| response.rect);
        }
        let steps = [3600, 60, 1].map(|seconds| {
            PositionStep::Frames(seconds * u64::from(self.session.project.sample_rate_hz))
        });
        if let Some(destination) = monitor_drag_position(
            ui,
            &responses,
            &mut self.time_drag,
            frame,
            &steps,
            0..=u64::MAX,
        ) && destination != frame
        {
            self.seek(destination);
        }
    }
    fn musical_control(&mut self, ui: &mut egui::Ui) {
        let frame = self.session.project.transport.playhead_frame;
        let tempo = self.session.project.tempo_bpm;
        let signature = self.display_time_signature();
        let monitor = transport_monitor_control(
            ui,
            &self.position_text(frame),
            "Bars and beats",
            0,
            Sense::hover(),
        );
        let responses = musical_sections(ui, &monitor, 0);
        #[cfg(test)]
        {
            self.musical_bounds = responses.each_ref().map(|response| response.rect);
        }
        let steps = self.project_musical_steps(tempo, signature);
        if let Some(destination) = monitor_drag_position(
            ui,
            &responses,
            &mut self.musical_drag,
            frame,
            &steps,
            0..=u64::MAX,
        ) && destination != frame
        {
            self.seek(destination);
        }
    }
    fn selection_control(&mut self, ui: &mut egui::Ui) {
        let tempo = self.session.project.tempo_bpm;
        let signature = self.display_time_signature();
        let enabled = ui.is_enabled()
            && ui.input(|input| input.focused && !input.key_pressed(egui::Key::Escape));
        if !enabled {
            self.selection_drag = [None, None];
            self.selection_preview = None;
        }
        let region = self.displayed_loop();
        let text = format!(
            "{}–{}",
            self.position_text(region.start_frame),
            self.position_text(region.end_frame),
        );
        let monitor = transport_monitor_control(ui, &text, "Selection", 0, Sense::hover());
        for endpoint in 0..2 {
            let responses = musical_sections(ui, &monitor, endpoint * 2);
            #[cfg(test)]
            {
                for (section, response) in responses.iter().enumerate() {
                    self.selection_bounds[endpoint * 2 + section] = response.rect;
                }
            }
            if !enabled {
                continue;
            }
            let region = &self.session.project.transport.r#loop;
            let gap = u64::from(region.enabled);
            let (frame, limits) = if endpoint == 0 {
                (region.start_frame, 0..=region.end_frame.saturating_sub(gap))
            } else {
                (
                    region.end_frame,
                    region.start_frame.saturating_add(gap)..=u64::MAX,
                )
            };
            let steps = self.project_musical_steps(tempo, signature);
            let was_dragging = self.selection_drag[endpoint].is_some();
            if !was_dragging
                && !responses
                    .iter()
                    .any(|response| response.drag_started_by(egui::PointerButton::Primary))
            {
                continue;
            }
            if let Some(destination) = monitor_drag_position(
                ui,
                &responses,
                &mut self.selection_drag[endpoint],
                frame,
                &steps,
                limits,
            ) {
                let region = self.selection_preview.get_or_insert_with(|| region.clone());
                if endpoint == 0 {
                    region.start_frame = destination;
                } else {
                    region.end_frame = destination;
                }
            }
            if was_dragging
                && self.selection_drag[endpoint].is_none()
                && let Some(preview) = self.selection_preview.take()
                && responses
                    .iter()
                    .any(|response| response.drag_stopped_by(egui::PointerButton::Primary))
            {
                self.commit_loop_selection(preview);
            }
        }
    }
    fn update_window_title(&mut self, ctx: &egui::Context) {
        let window_title = format!(
            "{}{} - {APP_NAME}",
            self.session.project.name,
            if self.dirty { " *" } else { "" }
        );
        if self.window_title != window_title {
            self.window_title = window_title;
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(self.window_title.clone()));
        }
    }
    fn toolbar(&mut self, ui: &mut egui::Ui) {
        ui.spacing_mut().item_spacing.y = 0.0;
        #[cfg(any(target_os = "windows", target_os = "linux"))]
        {
            self.header_layout = titlebar::HeaderLayout::default();
            let custom_host =
                cfg!(target_os = "windows") || titlebar::linux_custom_available(ui.ctx());
            if custom_host && self.settings.titlebar == settings::TitlebarStyle::Custom {
                self.windows_header(ui);
                return;
            }
        }
        #[cfg(target_os = "macos")]
        if self.settings.titlebar == settings::TitlebarStyle::Custom {
            toolbars::Toolbar::chrome_row(ui, icons::TOOLBAR_BUTTON_SIZE, |ui| {
                // Keep the native macOS window buttons clear of the toolbar.
                ui.add_space(78.0);
                if !self.native_menu {
                    self.application_menu(ui);
                }
                self.custom_title_and_transport(ui);
            });
            return;
        }
        if !cfg!(any(target_os = "windows", target_os = "linux")) && !self.native_menu {
            toolbars::Toolbar::chrome_row(ui, toolbars::CONTROL_HEIGHT, |ui| {
                egui::MenuBar::new().ui(ui, |ui| {
                    ui.menu_button("File", |ui| self.file_menu(ui));
                    ui.menu_button("Edit", |ui| self.edit_menu(ui));
                    ui.menu_button("Clip", |ui| self.clip_menu(ui));
                    ui.menu_button("Track", |ui| self.track_menu(ui));
                    ui.menu_button("Effects", |ui| self.effects_menu(ui));
                    ui.menu_button("Transport", |ui| self.transport_menu(ui));
                    ui.menu_button("View", |ui| self.view_menu(ui));
                    #[cfg(not(any(
                        target_os = "macos",
                        target_os = "windows",
                        target_os = "linux"
                    )))]
                    {
                        ui.separator();
                        ui.add(egui::Label::new(&self.window_title).truncate())
                            .on_hover_text(&self.window_title);
                    }
                });
            });
        }
        #[cfg(not(any(target_os = "windows", target_os = "linux")))]
        {
            let (divider, _) =
                ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
            let divider_y = divider.center().y;
            let bounds = ui.clip_rect();
            ui.painter().line_segment(
                [
                    Pos2::new(bounds.left(), divider_y),
                    Pos2::new(bounds.right(), divider_y),
                ],
                Stroke::new(1.0_f32, theme::palette(ui.ctx()).border),
            );
        }
        toolbars::Toolbar::chrome_row(ui, icons::TOOLBAR_BUTTON_SIZE, |ui| {
            #[cfg(any(target_os = "windows", target_os = "linux"))]
            {
                self.application_menu(ui);
                ui.separator();
            }
            self.transport_buttons(ui);
            self.transport_navigation(ui);
        });
    }

    fn transport_buttons(&mut self, ui: &mut egui::Ui) {
        let playing = self.is_playing();
        let buttons = transport_controls::show(
            ui,
            playing,
            self.stop_action(),
            self.transport_action_selected(TransportAction::Loop),
            self.transport_action_enabled(TransportAction::Play),
            self.transport_action_enabled(TransportAction::Loop),
        );
        #[cfg(test)]
        {
            self.transport_bounds = [buttons.play.rect, buttons.stop.rect, buttons.looping.rect];
        }
        if buttons.play.clicked() {
            self.perform_transport_action(TransportAction::Play);
        }
        if buttons.stop.clicked() {
            self.perform_transport_action(TransportAction::Stop);
        }
        if buttons.looping.clicked() {
            self.perform_transport_action(TransportAction::Loop);
        }
        let record = transport_controls::record(
            ui,
            self.transport_action_selected(TransportAction::Record),
            self.transport_action_enabled(TransportAction::Record),
        );
        #[cfg(test)]
        {
            self.record_bounds = record.rect;
        }
        if record.clicked() {
            self.perform_transport_action(TransportAction::Record);
        }
        ui.add_enabled_ui(self.job.is_none() && !self.midi.busy(), |ui| {
            transport_controls::readout_group(ui, |ui| {
                self.time_control(ui);
                transport_controls::readout_separator(ui);
                self.musical_control(ui);
            });
        });
        ui.separator();
        let metronome = transport_controls::metronome(
            ui,
            self.transport_action_selected(TransportAction::Metronome),
            self.transport_action_enabled(TransportAction::Metronome),
        );
        #[cfg(test)]
        {
            self.metronome_bounds = metronome.rect;
        }
        if metronome.clicked() {
            self.perform_transport_action(TransportAction::Metronome);
        }
        let count_in = transport_controls::count_in(
            ui,
            self.transport_action_selected(TransportAction::CountIn),
            self.transport_action_enabled(TransportAction::CountIn),
        );
        #[cfg(test)]
        {
            self.count_in_bounds = count_in.rect;
        }
        if count_in.clicked() {
            self.perform_transport_action(TransportAction::CountIn);
        }
        self.timing_readout(ui, self.is_playing());
        ui.separator();
        self.view_controls(ui);
    }

    fn navigation_width(&self, ui: &egui::Ui, rail_width: f32) -> f32 {
        let gap = ui.spacing().item_spacing.x;
        let button = (icons::TOOLBAR_ICON_SIZE + 2.0 * ui.spacing().button_padding.x)
            .max(icons::TOOLBAR_BUTTON_SIZE);
        match self.view_mode {
            ViewMode::Timeline | ViewMode::Instrument => {
                let divider = ui
                    .style()
                    .separator_style(&Default::default(), Default::default())
                    .spacing;
                toolbars::zoom_capsule_width(rail_width, true) + 2.0 * button + 3.0 * gap + divider
            }
            ViewMode::Mixer => 0.0,
            #[cfg(test)]
            ViewMode::Edit => toolbars::zoom_capsule_width(rail_width, false) + button + gap,
        }
    }

    fn transport_buttons_width(&self, ui: &egui::Ui) -> f32 {
        let frame = self.session.project.transport.playhead_frame;
        let clock = transport_time_at_rate(frame, self.session.project.sample_rate_hz);
        let position = self.position_text(frame);
        let signature = self.time_signature_control.preview(self.active_signature());
        let signature = format!("{}/{}", signature.numerator, signature.denominator);
        let tempo = format!("{}bpm", self.active_tempo());
        let font = fonts::semibold(13.0);
        let tempo_width = self.tempo_edit.as_ref().map_or_else(
            || transport_monitor_width(ui, &tempo, 3, &font).1,
            |edit| edit.width,
        );
        let monitors = transport_monitor_width(ui, &clock, 0, &font).1
            + transport_monitor_width(ui, &position, 0, &font).1
            + transport_monitor_width(ui, &signature, 0, &font).1
            + tempo_width;
        let divider = ui
            .style()
            .separator_style(&Default::default(), Default::default())
            .spacing;
        let switches = ViewMode::ALL.len() as f32;
        monitors
            + (6.0 + switches) * transport_controls::BUTTON_SIZE.x
            + 2.0
            + (switches - 1.0) * rows::GROUP_DIVIDER_WIDTH
            + 2.0 * divider
            + 10.0 * ui.spacing().item_spacing.x
    }

    fn transport_navigation(&mut self, ui: &mut egui::Ui) {
        #[cfg(test)]
        {
            self.mixer_returns_bounds = Rect::NOTHING;
            self.mixer_master_bounds = Rect::NOTHING;
        }
        #[cfg(test)]
        {
            self.track_rows_bounds = Rect::NOTHING;
            self.track_size_bounds = Rect::NOTHING;
        }
        let horizontal_enabled = self.view_mode.has_clip_lanes();
        let show_track_size = matches!(self.view_mode, ViewMode::Timeline | ViewMode::Instrument);
        if horizontal_enabled || show_track_size {
            let mut zoom = self.view_zoom();
            let clip = ui.clip_rect().with_min_x(ui.next_widget_position().x);
            let rail_width = if show_track_size {
                ((ui.available_width() - self.navigation_width(ui, 0.0)) * 0.5)
                    .min(toolbars::ZOOM_RAIL_WIDTH)
            } else {
                toolbars::ZOOM_RAIL_WIDTH
            };
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.set_clip_rect(clip);
                let (mut sliders, zoom_bounds) =
                    toolbars::zoom_capsule(ui, rail_width, show_track_size);
                let range = MIN_ZOOM.min(zoom)..=MAX_ZOOM.max(zoom);
                let response = sliders
                    .add_enabled_ui(horizontal_enabled, |ui| {
                        toolbars::editor_zoom(
                            ui,
                            &mut zoom,
                            range,
                            rail_width,
                            false,
                            "Horizontal zoom",
                        )
                    })
                    .inner;
                #[cfg(test)]
                {
                    self.midi_editor.zoom_bounds = response.rect;
                }
                #[cfg(not(test))]
                let _ = response;
                if show_track_size {
                    transport_controls::readout_separator(&mut sliders);
                    self.track_size_slider(&mut sliders, rail_width);
                }
                ui.advance_cursor_after_rect(zoom_bounds);
                if show_track_size {
                    ui.separator();
                }
                let available = horizontal_enabled
                    && self.fit_all_range().is_some()
                    && ui.input(|input| input.focused);
                let enabled = available
                    && self.editing_enabled()
                    && self.track_drag.is_none()
                    && self.loop_drag.is_none()
                    && self.marquee.is_none()
                    && self.portion_drag.is_none();
                let bright =
                    available && self.edit_environment_available() && !self.drag_feedback.active();
                let fit = drag::guarded(ui, enabled, bright, |ui| {
                    icons::fit_width_button(ui, "Fit all clips")
                })
                .inner;
                #[cfg(test)]
                {
                    self.fit_all_bounds = fit.rect;
                }
                if fit.clicked() {
                    self.fit_all_requested = true;
                }
                if show_track_size {
                    self.track_rows_button(ui);
                }
            });
            if self.view_mode.has_track_overview() {
                self.midi_editor.zoom = zoom;
            } else if horizontal_enabled {
                self.set_view_zoom(zoom);
            }
        }
    }
    #[cfg(target_os = "macos")]
    fn drag_window(response: egui::Response) {
        if response.drag_started_by(egui::PointerButton::Primary) {
            window_drag::request_window_drag(&response.ctx);
        }
    }
    fn workspace_right_rail(&self, bounds: Rect) -> Rect {
        #[cfg(test)]
        if self.view_mode == ViewMode::Edit {
            return Rect::from_min_max(bounds.right_top(), bounds.right_bottom());
        }
        timeline_toolbar::right_bounds(bounds)
    }

    fn workspace(&mut self, ui: &mut egui::Ui) {
        let bounds = ui.max_rect();
        let rail = Rect::from_min_max(
            bounds.min,
            Pos2::new(bounds.left() + timeline_toolbar::WIDTH, bounds.bottom()),
        );
        let enabled = self.effects_editing_enabled(ui) && !self.unit_drag_active();
        let toggles = timeline_toolbar::show(
            ui,
            rail,
            timeline_toolbar::Catalogs {
                #[cfg(test)]
                tracks: self
                    .compact_tracks_available()
                    .then_some(self.tracks_panel_visible()),
                effects: self.effects_catalog_visible(),
                components: ViewPanel::Components
                    .available_in(self.view_mode)
                    .then_some(self.components_visible()),
                chords: self.chords_visible(),
                sources: self.sources_visible(),
            },
            self.effects_lane_visible(),
            (self.view_mode == ViewMode::Timeline).then_some(self.timeline_editor_visible()),
            (enabled, self.effects_keep_brightness(ui.ctx())),
            !self.settings.page_frame,
        );
        for (panel, clicked) in [
            #[cfg(test)]
            (
                ViewPanel::Tracks,
                toggles.tracks.as_ref().is_some_and(|r| r.clicked()),
            ),
            (ViewPanel::Chords, toggles.chords.clicked()),
            (ViewPanel::Sources, toggles.sources.clicked()),
            (ViewPanel::EffectsCatalog, toggles.library.clicked()),
            (
                ViewPanel::Components,
                toggles.components.as_ref().is_some_and(|r| r.clicked()),
            ),
            (ViewPanel::EffectsLane, toggles.lane.clicked()),
            (
                ViewPanel::EditorPane,
                toggles.editor.as_ref().is_some_and(|r| r.clicked()),
            ),
        ] {
            if clicked {
                self.toggle_view_panel(panel, ui.ctx());
            }
        }
        #[cfg(test)]
        {
            self.chords.bounds.toggle = toggles.chords.rect;
            self.sources_toggle_bounds = toggles.sources.rect;
            self.chords.bounds.filter = Rect::NOTHING;
            self.chords.bounds.folders.clear();
            self.chords.bounds.entries.clear();
            self.instrument_catalog_bounds = Default::default();
            if let Some(response) = &toggles.components {
                self.instrument_catalog_bounds.toggle = response.rect;
            }
            self.track_browser.bounds.toggle =
                toggles.tracks.as_ref().map_or(Rect::NOTHING, |r| r.rect);
            self.effects_bounds.toolbar = rail;
            self.effects_bounds.library_toggle = toggles.library.rect;
            self.effects_bounds.track_mixer_toggle = Rect::NOTHING;
            self.effects_bounds.track_mixer = Rect::NOTHING;
            self.effects_bounds.clip_settings_toggle = Rect::NOTHING;
            self.effects_bounds.clip_settings_toolbar = Rect::NOTHING;
            self.effects_bounds.lane_toggle = toggles.lane.rect;
            self.timeline_editor.toggle_bounds =
                toggles.editor.as_ref().map_or(Rect::NOTHING, |r| r.rect);
        }
        let right_rail = self.workspace_right_rail(bounds);
        if right_rail.is_positive() {
            let top = if self.settings.page_frame {
                right_rail.top()
            } else {
                right_rail.top() + 1.0
            };
            self.right_workspace_toolbar(ui, right_rail.with_min_y(top));
        }
        let content = Rect::from_min_max(rail.right_top(), right_rail.left_bottom());
        let mut workspace = ui.new_child(
            egui::UiBuilder::new()
                .id_salt(("effects-content", self.view_mode.label()))
                .max_rect(content)
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        workspace.set_clip_rect(content.intersect(ui.clip_rect()));
        self.effects_workspace(&mut workspace);
        // The Beat Editor draws after the arrangement. Resolve its target before release.
        if self.beat_sample_editor_context().is_some() {
            self.finish_clip_drag(ui);
        }
        if !self.settings.page_frame {
            ui.painter().hline(
                content.x_range(),
                bounds.top() + 0.5,
                Stroke::new(1.0, theme::palette(ui.ctx()).border),
            );
        }
    }

    fn timeline_content(
        &mut self,
        ui: &mut egui::Ui,
    ) -> Option<(effects_panel::EffectTarget, Rect)> {
        ui.spacing_mut().item_spacing = Vec2::ZERO;
        let bounds = ui.max_rect();
        let header_right = bounds.left() + TRACK_WIDTH;
        let timeline_left = bounds.left() + TIMELINE_HEADER_SPAN;
        let viewport = Rect::from_min_max(Pos2::new(timeline_left, bounds.top()), bounds.max);
        self.apply_fit_all(viewport.width());
        self.timeline_pinch(ui, viewport);
        self.timeline_swipe(ui, viewport);
        let playing = self
            .output
            .as_ref()
            .is_some_and(|output| output.status.playing.load(Ordering::Relaxed))
            && self.is_playing();
        let can_follow = ui.is_enabled()
            && self.drag.is_none()
            && self.track_drag.is_none()
            && self.loop_drag.is_none()
            && self.marquee.is_none()
            && self.portion_drag.is_none()
            && !ui.input(|input| input.pointer.any_down() || input.pointer.any_released());
        self.follow_timeline_playhead(viewport.width(), playing, can_follow);
        let painter = ui.painter().clone();
        let control_panel = panels::ControlPanel::begin(ui, bounds);
        painter.rect_filled(
            Rect::from_min_max(
                Pos2::new(header_right, bounds.top()),
                Pos2::new(timeline_left, bounds.bottom()),
            ),
            0.0,
            theme::palette(ui.ctx()).background,
        );

        let master_rect = Rect::from_min_max(
            Pos2::new(
                bounds.left(),
                (bounds.bottom()
                    - if self.timeline_master_visible {
                        MASTER_HEIGHT
                    } else {
                        0.0
                    })
                .max(bounds.top()),
            ),
            Pos2::new(header_right, bounds.bottom()),
        );
        #[cfg(test)]
        {
            self.master_bounds = if self.timeline_master_visible {
                master_rect
            } else {
                Rect::NOTHING
            };
        }
        if self.timeline_master_visible {
            let mut master_ui = ui.new_child(
                egui::UiBuilder::new()
                    .id_salt("master_track")
                    .max_rect(master_rect),
            );
            master_ui.set_clip_rect(master_rect.intersect(ui.clip_rect()));
            self.master_track(&mut master_ui);
        }

        let return_count = self
            .timeline_clip_project()
            .tracks
            .iter()
            .filter(|t| t.kind == daw_core::TrackKind::Return)
            .count();
        let has_returns = self.timeline_returns_visible && return_count > 0;
        let bank_height = if has_returns {
            self.return_bank_height
                .min(return_count as f32 * self.track_row_height())
                .min((master_rect.top() - bounds.top()) * 0.4)
                .min(
                    (master_rect.top()
                        - bounds.top()
                        - RULER_HEIGHT
                        - beat_editor::SUBTRACK_LANE_HEIGHT
                        - 60.0)
                        .max(0.0),
                )
                .max(0.0)
        } else {
            0.0
        };
        let return_rect = Rect::from_min_max(
            Pos2::new(bounds.left(), master_rect.top() - bank_height),
            Pos2::new(bounds.right(), master_rect.top()),
        );

        // The scrollbar belongs to the timeline viewport, not a window-wide panel.
        let scrollbar_rect = Rect::from_min_max(
            Pos2::new(
                timeline_left,
                (bounds.bottom() - SCROLLBAR_HEIGHT).max(bounds.top()),
            ),
            bounds.max,
        );
        #[cfg(test)]
        {
            self.scrollbar_bounds = scrollbar_rect;
        }
        self.ruler(ui, &control_panel);
        self.arrangement_lanes(ui, return_rect.top());
        let timeline_rect = Rect::from_min_max(
            Pos2::new(timeline_left, ui.cursor().top()),
            Pos2::new(bounds.right(), bounds.bottom()),
        );
        if self.timeline_master_visible && self.master_selected {
            let lane = Rect::from_min_max(
                Pos2::new(header_right, master_rect.top()),
                timeline_rect.max,
            );
            painter.rect_filled(lane, 0.0, theme::selected_track_background(ui.ctx()));
        }
        self.paint_grid(&painter.with_clip_rect(timeline_rect), timeline_rect);
        let background = ui.interact(
            timeline_rect,
            egui::Id::new("clip_selection_box"),
            Sense::click_and_drag(),
        );
        let selected_before_tracks = self.selected_clip;
        let track_before = self.track_context();
        let tracks = self.scrolling_track_rows(ui, return_rect.top(), true);
        let return_rows = if has_returns {
            self.return_timeline_bank(ui, return_rect)
        } else {
            Vec::new()
        };
        self.timeline_bounds = if has_returns {
            Rect::from_min_max(
                timeline_rect.min,
                Pos2::new(timeline_rect.right(), return_rect.top()),
            )
        } else {
            timeline_rect
        };
        self.track_reorder(ui, tracks.inner_rect);
        // A clip interaction or pattern creation already handled this click.
        let clips_viewport = tracks.inner_rect.intersect(timeline_rect);
        if self.selected_clip == selected_before_tracks
            && let Some(pointer) =
                self.timeline_selection(ui, &background, timeline_rect, clips_viewport)
        {
            let extend = ui.input(|input| input.modifiers.shift || input.modifiers.command);
            let rows = if clips_viewport.contains(pointer) {
                tracks.inner.as_slice()
            } else if return_rect.contains(pointer) {
                return_rows.as_slice()
            } else {
                &[]
            };
            if self.timeline_master_visible && master_rect.y_range().contains(pointer.y) {
                if !self.master_selected {
                    self.select_master();
                }
            } else if let Some((id, _)) = rows
                .iter()
                .find(|(_, row)| row.y_range().contains(pointer.y))
            {
                if !extend {
                    self.clear_timeline_clip_selection();
                }
                if let Some(&(parent, _, _)) = self.timeline_beats.rows.get(id) {
                    self.switch_beat_owner(parent, *id, extend);
                } else {
                    self.switch_track(*id, extend);
                }
            } else {
                self.clear_timeline_selection();
            }
            let at = self.selection_frame(
                i128::from(self.ruler_frame(timeline_rect, pointer)),
                0..=u64::MAX,
                musical_time::snap_bypassed(ui),
            );
            self.seek(at);
            ui.ctx().request_repaint();
        }
        let clip_focus_bounds = Rect::from_min_max(
            timeline_rect.min,
            Pos2::new(
                timeline_rect.right(),
                return_rect.top().min(scrollbar_rect.top()),
            ),
        );
        self.update_timeline_clip_focus(ui, clip_focus_bounds);
        if self.timeline_editor_visible()
            && (self.track_context() != track_before
                || ui.input(|i| {
                    i.pointer
                        .press_origin()
                        .is_some_and(|pos| bounds.contains(pos))
                        && i.pointer.primary_pressed()
                }))
        {
            self.midi_editor.delete_clips = true;
            self.midi_editor.clear_note_selection();
        }
        if self.beat_sample_editor_context().is_none() {
            self.finish_clip_drag(ui);
        }
        self.update_portion(ui);
        let clip_viewport = tracks.inner_rect.intersect(timeline_rect);
        self.paint_drag_preview(ui, clip_viewport);
        self.finish_source_drag(ui, clip_viewport);
        self.paint_recording_preview(ui, clip_viewport);
        self.paint_file_hover(ui, clip_viewport);
        // Keep the horizontal separator continuous across the gap.
        painter.hline(
            bounds.x_range(),
            timeline_rect.top() - 0.5,
            Stroke::new(1.0, theme::palette(ui.ctx()).border),
        );

        let track_panels = self.track_panel_containers(&tracks.inner);
        self.paint_track_group_edges(ui, &track_panels, tracks.inner_rect);
        // Pinned rows own one shared boundary across the controls and Timeline.
        // Paint outside their child clips so the upper half of the stroke is retained.
        for top in [
            has_returns.then_some(return_rect.top()),
            self.timeline_master_visible.then_some(master_rect.top()),
        ]
        .into_iter()
        .flatten()
        {
            panels::ControlPanel::pinned_row_divider(
                ui,
                Rect::from_min_max(Pos2::new(bounds.left(), top), bounds.max),
            );
        }
        control_panel.finish(ui);

        // Draw over both the arrangement lanes and the track workspace.
        let playhead_x = self.project_playhead_x(timeline_rect.left(), self.scroll, self.zoom);
        if (timeline_rect.left()..=timeline_rect.right()).contains(&playhead_x) {
            paint_project_playhead(
                &painter,
                playhead_x,
                self.arrangement.ruler_bounds.bottom(),
                timeline_rect.bottom(),
            );
        }
        self.timeline_scrollbar_at(ui, scrollbar_rect, "timeline_scrollbar");
        let pointer = ui.input(|i| i.pointer.latest_pos())?;
        let master = master_rect.intersect(ui.clip_rect());
        if self.timeline_master_visible && master.contains(pointer) {
            return Some((effects_panel::EffectTarget::Master, master));
        }
        for (id, header) in return_rows {
            let row =
                Rect::from_min_max(header.min, Pos2::new(return_rect.right(), header.bottom()))
                    .intersect(return_rect);
            if row.contains(pointer) {
                return Some((effects_panel::EffectTarget::Track(id), row));
            }
        }
        let visible = tracks.inner_rect.intersect(ui.clip_rect());
        if !visible.contains(pointer) {
            return None;
        }
        tracks.inner.iter().find_map(|(id, header)| {
            let row = Rect::from_min_max(header.min, Pos2::new(visible.right(), header.bottom()))
                .intersect(visible);
            let target = effects_panel::EffectTarget::Track(*id);
            row.contains(pointer).then_some((target, row))
        })
    }
    fn master_track(&mut self, ui: &mut egui::Ui) -> Rect {
        let panel = panels::PanelStyle {
            margin: 6,
            ..Default::default()
        }
        .track_frame(ui.ctx(), self.master_selected)
        .fill(theme::track_panel_fill(ui.ctx(), self.master_selected))
        .show(ui, |ui| {
            ui.set_min_width(TRACK_WIDTH - 14.0);
            ui.set_min_height(MASTER_HEIGHT - 14.0);
            ui.spacing_mut().item_spacing = Vec2::new(6.0, 4.0);
            let levels = self
                .output
                .as_ref()
                .map_or([(0.0, false); 2], |output| output.status.meter.levels());
            let held = self
                .output
                .as_ref()
                .map_or([0.0; 2], |output| output.status.meter.held_peaks());
            let cleared = meters::stereo_panel_held(ui, MASTER_HEIGHT - 14.0, levels, held, |ui| {
                rows::centered(ui, knobs::SIZE, |ui| {
                    let gain_width = if self.track_rows_collapsed() {
                        0.0
                    } else {
                        knobs::SIZE + ui.spacing().item_spacing.x
                    };
                    let name_width = (ui.available_width() - gain_width).max(1.0);
                    ui.allocate_ui_with_layout(
                        Vec2::new(name_width, knobs::SIZE),
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| {
                            ui.set_min_width(name_width);
                            self.master_name(ui);
                        },
                    );
                    if self.track_rows_collapsed() {
                        return;
                    }
                    let previous = self.session.project.master.gain_db;
                    let knob = knobs::header_gain(ui, &mut self.session.project.master.gain_db);
                    if let Some(gain) = knobs::pending_value(&knob).filter(|gain| *gain != previous)
                    {
                        self.graph_preview.offer_knob(
                            ui.ctx().cumulative_frame_nr(),
                            graph_preview::Preview::MixKnob {
                                owner: graph_preview::MixOwner::Master,
                                draft: mix_controls::MixValues::new(gain, 0.0, false, false),
                            },
                        );
                    }
                    if knob.changed() {
                        self.master_gain_input =
                            faders::format_gain(self.session.project.master.gain_db);
                    }
                    if self.session.project.master.gain_db != previous {
                        self.changed();
                    }
                });
            });
            meters::reset_on_click(
                ui,
                self.output.as_ref().map(|output| &output.status.meter),
                cleared,
            );
        });
        // The Timeline owns the shared top divider; the status panel owns the bottom.
        self.master_selection_input(ui, panel.response.rect);
        panel.response.rect
    }
    fn timeline_extent(&self) -> f64 {
        if self.midi_editor.content_active {
            return self.midi_editor.content.end;
        }
        let project = self.timeline_clip_project();
        project
            .seconds(project.end().max(self.recording_preview_end()))
            .max(60.0)
            + 30.0
    }
    fn timeline_selection(
        &mut self,
        ui: &egui::Ui,
        response: &egui::Response,
        viewport: Rect,
        clips_viewport: Rect,
    ) -> Option<Pos2> {
        if self
            .marquee
            .as_ref()
            .is_some_and(|marquee| marquee.pane != response.id)
        {
            return None;
        }
        if !ui.is_enabled()
            || !self.editing_enabled()
            || !ui.input(|input| input.focused)
            || ui.input(|input| input.key_pressed(egui::Key::Escape))
        {
            if let Some(marquee) = self.marquee.take() {
                self.selected_clips = marquee.previous;
                self.selected_clip = marquee.primary;
            }
            return None;
        }
        if response.drag_started()
            && let Some(origin) = ui.input(|input| input.pointer.press_origin())
            && viewport.contains(origin)
        {
            if let Some(track) = self.session.project.tracks.iter().find_map(|track| {
                self.lane_bounds
                    .get(&track.id)
                    .is_some_and(|lane| lane.contains(origin))
                    .then_some(track.id)
            }) && self.begin_portion_drag(
                origin,
                self.ruler_frame(viewport, origin),
                track,
                ui.input(|input| input.modifiers),
            ) {
                // Command-drag selects a time range instead of whole clips.
            } else if self.portion_drag.is_none() {
                let mut previous = self.selected_clips.clone();
                if let Some(primary) = self.selected_clip {
                    previous.insert(primary);
                }
                self.marquee = Some(Marquee {
                    pane: response.id,
                    origin,
                    previous,
                    primary: self.selected_clip,
                    toggle: ui.input(|input| input.modifiers.shift || input.modifiers.command),
                });
            }
        }
        if let Some(marquee) = &self.marquee
            && let Some(pointer) = ui.input(|input| input.pointer.latest_pos())
        {
            let rect = Rect::from_two_pos(marquee.origin, pointer).intersect(viewport);
            let mut ids = if marquee.toggle {
                marquee.previous.clone()
            } else {
                HashSet::new()
            };
            for track in &self.session.project.tracks {
                if let Some(lane) = self.lane_bounds.get(&track.id) {
                    for clip in &track.clips {
                        let block = self
                            .clip_block(*lane, clip, clip.start_frame)
                            .intersect(clips_viewport);
                        if block.is_positive()
                            && rect.intersects(block)
                            && (!marquee.toggle || !ids.remove(&clip.id))
                        {
                            ids.insert(clip.id);
                        }
                    }
                }
            }
            self.selected_clips = ids;
            self.selected_clip = self
                .selected_clip
                .filter(|id| self.selected_clips.contains(id))
                .or_else(|| self.selected_clips.iter().copied().next());
            if self.drag_feedback.active() {
                ui.painter_at(viewport).rect_filled(
                    rect,
                    0.0,
                    theme::accent(ui.ctx()).gamma_multiply(0.15),
                );
                ui.painter_at(viewport).rect_stroke(
                    rect,
                    0.0,
                    Stroke::new(1.0, theme::accent(ui.ctx())),
                    StrokeKind::Inside,
                );
            }
            if ui.input(|input| input.pointer.button_released(egui::PointerButton::Primary)) {
                self.marquee = None;
                self.select_tracks_for_clips(None);
            }
        } else if response.clicked() {
            return response
                .interact_pointer_pos()
                .filter(|&pos| viewport.contains(pos));
        }
        None
    }
    fn timeline_pinch(&mut self, ui: &egui::Ui, viewport: Rect) {
        if !ui.is_enabled()
            || !self.editing_enabled()
            || !ui.input(|input| input.focused)
            || !ui.rect_contains_pointer(viewport)
            || self.drag.is_some()
            || self.track_drag.is_some()
            || self.loop_drag.is_some()
            || self.marquee.is_some()
            || self.portion_drag.is_some()
        {
            return;
        }
        let (factor, pointer) = ui.input(|input| (input.zoom_delta(), input.pointer.hover_pos()));
        let Some(pointer) = pointer else {
            return;
        };
        if !factor.is_finite() || factor <= 0.0 || factor == 1.0 {
            return;
        }
        let (minimum_zoom, maximum_zoom) = if self.midi_editor.content_active {
            (
                self.midi_editor.content.minimum_zoom,
                self.midi_editor.content.maximum_zoom,
            )
        } else {
            (
                MIN_ZOOM.min(self.view_zoom()),
                MAX_ZOOM.max(self.view_zoom()),
            )
        };
        let zoom = (self.view_zoom() * factor).clamp(minimum_zoom, maximum_zoom);
        if zoom == self.view_zoom() {
            return;
        }
        let offset = f64::from(pointer.x - viewport.left());
        let anchor = self.view_scroll() + offset / f64::from(self.view_zoom());
        let maximum = (self.timeline_extent() - f64::from(viewport.width()) / f64::from(zoom))
            .max(self.view_scroll_minimum());
        self.set_view_scroll(
            (anchor - offset / f64::from(zoom)).clamp(self.view_scroll_minimum(), maximum),
        );
        self.set_view_zoom(zoom);
        ui.ctx().request_repaint();
    }
    fn timeline_swipe(&mut self, ui: &egui::Ui, viewport: Rect) {
        if !ui.is_enabled()
            || self.midi_editor.dragging()
            || !ui.input(|input| input.focused)
            || !ui.rect_contains_pointer(viewport)
        {
            return;
        }
        let delta = ui.input_mut(|input| std::mem::take(&mut input.smooth_scroll_delta.x));
        if delta == 0.0 {
            return;
        }
        let maximum = (self.timeline_extent()
            - f64::from(viewport.width()) / f64::from(self.view_zoom()))
        .max(self.view_scroll_minimum());
        let scroll = (self.view_scroll() - f64::from(delta) / f64::from(self.view_zoom()))
            .clamp(self.view_scroll_minimum(), maximum);
        if scroll != self.view_scroll() {
            self.set_view_scroll(scroll);
            ui.ctx().request_repaint();
        }
    }
    fn timeline_scrollbar_at(&mut self, ui: &mut egui::Ui, bounds: Rect, id: &'static str) {
        let mut scrollbar_ui = ui.new_child(egui::UiBuilder::new().id_salt(id).max_rect(bounds));
        scrollbar_ui.set_clip_rect(bounds.intersect(ui.clip_rect()));
        self.timeline_scrollbar(&mut scrollbar_ui);
    }
    fn timeline_scrollbar(&mut self, ui: &mut egui::Ui) {
        ui.scope(|ui| {
            let width = ui.available_width();
            let minimum = self.view_scroll_minimum();
            let extent = self.timeline_extent() - minimum;
            let offset = (self.view_scroll() - minimum) * f64::from(self.view_zoom());
            let output = ui
                .scope(|ui| {
                    // The timeline paints only its visible range. This scroll area supplies
                    // the standard scrollbar and measures the full range in pixels.
                    egui::ScrollArea::horizontal()
                        .id_salt((
                            "timeline_horizontal_scroll",
                            self.view_mode.has_track_overview(),
                            self.midi_editor.content_active,
                        ))
                        .max_width(width)
                        .max_height(SCROLLBAR_HEIGHT)
                        .min_scrolled_height(0.0)
                        .auto_shrink([false, true])
                        .scroll_source(egui::scroll_area::ScrollSource::SCROLL_BAR)
                        .horizontal_scroll_offset(offset as f32)
                        .show(ui, |ui| {
                            ui.allocate_space(Vec2::new(
                                (extent as f32 * self.view_zoom()).max(width),
                                SCROLLBAR_HEIGHT,
                            ));
                        })
                })
                .inner;
            let scroll = minimum + f64::from(output.state.offset.x) / f64::from(self.view_zoom());
            // A fitted view can have a large project-time origin. Do not treat
            // the scrollbar's unchanged f32 offset as a manual pan.
            let moved = output.state.offset.x != offset as f32;
            if moved && scroll != self.view_scroll() {
                self.set_view_scroll(scroll);
                ui.ctx().request_repaint();
            }
        });
    }
    fn displayed_loop(&self) -> &daw_core::Loop {
        self.loop_drag
            .as_ref()
            .map(|drag| &drag.preview)
            .or(self.selection_preview.as_ref())
            .unwrap_or(&self.session.project.transport.r#loop)
    }
    fn loop_pixels(&self, rect: Rect) -> (f32, f32) {
        let region = self.displayed_loop();
        let pixel = |frame| {
            rect.left()
                + ((self.session.project.seconds(frame) - self.view_scroll()) as f32)
                    * self.view_zoom()
        };
        (pixel(region.start_frame), pixel(region.end_frame))
    }
    fn loop_drag_mode(&self, rect: Rect, pointer: Pos2) -> LoopDragMode {
        let region = self.displayed_loop();
        if region.end_frame <= region.start_frame {
            return LoopDragMode::Create;
        }
        let (left, right) = self.loop_pixels(rect);
        range_selection::mode(left, right, pointer)
    }

    fn ruler_frame(&self, rect: Rect, pointer: Pos2) -> u64 {
        self.session
            .project
            .frames(self.view_scroll() + f64::from((pointer.x - rect.left()) / self.view_zoom()))
    }
    fn ruler_interaction(
        &mut self,
        ui: &egui::Ui,
        rect: Rect,
        selection: &egui::Response,
        playhead: &egui::Response,
    ) {
        use editor_viewport::EditorPlayheadDrag;
        let editor = self.midi_editor.content_active;
        if editor
            && !ui.input(|input| input.pointer.primary_down() || input.pointer.primary_released())
        {
            self.midi_editor.content.playhead_drag = EditorPlayheadDrag::Idle;
        }
        if !ui.is_enabled()
            || !self.editing_enabled()
            || !ui.input(|input| input.focused)
            || ui.input(|input| input.key_pressed(egui::Key::Escape))
        {
            self.loop_drag = None;
            if editor && self.midi_editor.content.playhead_drag.frame().is_some() {
                self.midi_editor.content.playhead_drag = EditorPlayheadDrag::Cancelled;
            }
            return;
        }
        if selection.drag_started_by(egui::PointerButton::Primary) {
            let origin = ui.input(|input| input.pointer.press_origin()).unwrap();
            self.loop_drag = Some(LoopDrag {
                origin,
                mode: self.loop_drag_mode(rect, origin),
                preview: self.session.project.transport.r#loop.clone(),
            });
        }
        if (selection.dragged_by(egui::PointerButton::Primary)
            || selection.drag_stopped_by(egui::PointerButton::Primary))
            && let Some(pointer) = selection.interact_pointer_pos()
            && let Some(drag) = &self.loop_drag
        {
            let at = self.ruler_frame(rect, pointer);
            let original = &self.session.project.transport.r#loop;
            let unsnapped = musical_time::snap_bypassed(ui);
            let [start, end] = range_selection::preview(
                range_selection::Gesture {
                    mode: drag.mode,
                    origin_frame: self.ruler_frame(rect, drag.origin),
                    at_frame: at,
                    delta_frames: (f64::from(pointer.x - drag.origin.x)
                        / f64::from(self.view_zoom())
                        * f64::from(self.session.project.sample_rate_hz))
                    .round() as i128,
                },
                [original.start_frame, original.end_frame],
                u64::MAX,
                unsnapped,
                |raw, bounds, bypass| self.selection_frame(raw, bounds, bypass),
            );
            if end > start {
                let region = &mut self.loop_drag.as_mut().unwrap().preview;
                region.start_frame = start;
                region.end_frame = end;
            }
        }
        if selection.drag_stopped_by(egui::PointerButton::Primary)
            && let Some(drag) = self.loop_drag.take()
        {
            self.commit_loop_selection(drag.preview);
        }
        if selection.clicked_by(egui::PointerButton::Primary)
            && self.loop_drag.is_none()
            && let Some(pointer) = selection.interact_pointer_pos()
            && !matches!(self.loop_drag_mode(rect, pointer), LoopDragMode::Create)
        {
            self.toggle_looping();
        }
        let primary = egui::PointerButton::Primary;
        let released = playhead.clicked_by(primary) || playhead.drag_stopped_by(primary);
        let dragging = playhead.dragged_by(primary);
        if editor
            && matches!(
                self.midi_editor.content.playhead_drag,
                EditorPlayheadDrag::Cancelled
            )
        {
            return;
        }
        if (released
            || dragging
            || editor
                && playhead.is_pointer_button_down_on()
                && ui.input(|i| i.pointer.primary_down()))
            && let Some(pointer) = playhead.interact_pointer_pos()
        {
            let at = self.selection_frame(
                i128::from(self.ruler_frame(rect, pointer)),
                0..=u64::MAX,
                musical_time::snap_bypassed(ui),
            );
            if editor && !released {
                self.midi_editor.content.playhead_drag = EditorPlayheadDrag::Preview(at);
            } else {
                if editor {
                    self.midi_editor.content.playhead_drag = EditorPlayheadDrag::Idle;
                }
                if at != self.session.project.transport.playhead_frame {
                    self.seek(at);
                }
            }
        }
    }
    fn ruler(&mut self, ui: &mut egui::Ui, control_panel: &panels::ControlPanel) {
        rows::centered(ui, RULER_HEIGHT, |ui| {
            self.timeline_track_buttons(ui, control_panel, true);
            let gap_left = ui.next_widget_position().x;
            ui.add_space(TRACK_LANE_GAP);
            let ruler = self.time_ruler(ui);
            ui.painter().rect_filled(
                ruler.with_min_x(gap_left).with_max_x(ruler.left()),
                0.0,
                theme::palette(ui.ctx()).panel,
            );
            self.arrangement.ruler_bounds = ruler;
        });
    }
    fn timeline_track_buttons(
        &mut self,
        ui: &mut egui::Ui,
        control_panel: &panels::ControlPanel,
        arrangement: bool,
    ) -> Rect {
        control_panel
            .header_row(ui, |ui| {
                self.add_track_dropdown(ui);
                if self
                    .track_action_ui(ui, TrackAction::Duplicate, |ui| {
                        icons::panel_button(
                            ui,
                            icons::Lucide::CopyPlus,
                            self.duplicate_track_tooltip(),
                            true,
                            theme::palette(ui.ctx()).text,
                        )
                    })
                    .clicked()
                {
                    self.perform_track_action(TrackAction::Duplicate, ui.ctx());
                }
                if arrangement {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        self.arrangement_toggle(ui);
                    });
                }
            })
            .response
            .rect
    }
    fn time_ruler(&mut self, ui: &mut egui::Ui) -> Rect {
        let (rect, response) = ui.allocate_exact_size(
            Vec2::new(ui.available_width(), RULER_HEIGHT),
            Sense::hover(),
        );
        ui.painter_at(rect)
            .rect_filled(rect, 0.0, theme::palette(ui.ctx()).panel);
        self.time_ruler_at(ui, rect, response.id);
        rect
    }
    /// Share loop gestures and painting while each pane supplies its own coordinates and ID.
    fn time_ruler_at(&mut self, ui: &egui::Ui, rect: Rect, id: egui::Id) {
        let zoom = self.view_zoom();
        let scroll = self.view_scroll();
        let labels = Rect::from_min_max(
            rect.min,
            Pos2::new(
                rect.right(),
                (rect.top() + range_selection::LANE_HEIGHT).min(rect.bottom()),
            ),
        );
        let ticks = Rect::from_min_max(labels.left_bottom(), rect.max);
        let selection_response = ui
            .interact(labels, id.with("selection"), Sense::click_and_drag())
            .on_hover_text("Loop range");
        let playhead_response = ui
            .interact(ticks, id.with("playhead"), Sense::click_and_drag())
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text("Position playhead");
        self.ruler_interaction(ui, rect, &selection_response, &playhead_response);
        let painter = ui.painter_at(rect);
        let l = self.displayed_loop();
        let (x1, x2) = self.loop_pixels(rect);
        if l.end_frame > l.start_frame {
            range_selection::paint_loop(&painter.with_clip_rect(labels), labels, x1, x2, l.enabled);
        }
        if let Some(pointer) = selection_response.hover_pos() {
            let mode = self
                .loop_drag
                .as_ref()
                .map_or_else(|| self.loop_drag_mode(rect, pointer), |drag| drag.mode);
            ui.ctx().set_cursor_icon(match mode {
                LoopDragMode::Create => egui::CursorIcon::Crosshair,
                LoopDragMode::Start | LoopDragMode::End => egui::CursorIcon::ResizeHorizontal,
                LoopDragMode::Move if selection_response.dragged() => egui::CursorIcon::Grabbing,
                LoopDragMode::Move => egui::CursorIcon::Grab,
            });
        }
        let timeline = self.musical_timeline();
        timeline.paint_ruler_ticks(
            &painter,
            rect,
            labels,
            [l.start_frame, l.end_frame],
            l.enabled,
            true,
        );
        let playhead_x = self.project_playhead_x(rect.left(), scroll, zoom);
        if (rect.left()..=rect.right()).contains(&playhead_x) {
            painter.line_segment(
                [
                    Pos2::new(playhead_x, ticks.top()),
                    Pos2::new(playhead_x, rect.bottom()),
                ],
                Stroke::new(1.0_f32, theme::accent(ui.ctx())),
            );
            painter.add(egui::Shape::convex_polygon(
                vec![
                    Pos2::new(playhead_x - 4.0, rect.bottom() - 13.0),
                    Pos2::new(playhead_x + 4.0, rect.bottom() - 13.0),
                    Pos2::new(playhead_x + 4.0, rect.bottom() - 7.0),
                    Pos2::new(playhead_x, rect.bottom() - 3.0),
                    Pos2::new(playhead_x - 4.0, rect.bottom() - 7.0),
                ],
                theme::accent(ui.ctx()),
                Stroke::NONE,
            ));
        }
    }
    fn master_name(&self, ui: &mut egui::Ui) {
        self.master_name_layout(ui, self.view_mode == ViewMode::Mixer);
    }
    fn master_name_layout(&self, ui: &mut egui::Ui, mixer: bool) {
        let font_size = if mixer {
            panels::HEADER_FONT_SIZE
        } else {
            rows::NAME_FONT_SIZE
        };
        rows::left_aligned(ui, toolbars::CONTROL_HEIGHT, |ui| {
            if mixer {
                self.center_mixer_header(ui, "Master");
            }
            let tint = mixer.then(|| mixer::header_text(ui.ctx()));
            let response = icons::header_icon_tinted(
                ui,
                icons::Lucide::BoomBox,
                Sense::hover(),
                tint,
                if mixer {
                    icons::TOOLBAR_ICON_SIZE
                } else {
                    icons::HEADER_ICON_WIDTH
                },
            );
            response.widget_info(|| {
                egui::WidgetInfo::labeled(egui::WidgetType::Image, ui.is_enabled(), "Master output")
            });
            response.on_hover_text("Master output");
            ui.add(
                egui::Label::new(
                    egui::RichText::new("Master")
                        .font(crate::fonts::semibold(font_size))
                        .color(tint.unwrap_or_else(|| theme::palette(ui.ctx()).text)),
                )
                .halign(egui::Align::Min),
            );
        });
    }
    fn track_name(&mut self, ui: &mut egui::Ui, track: &daw_core::Track) {
        self.track_name_layout(ui, track, self.view_mode == ViewMode::Mixer);
    }
    fn track_name_layout(&mut self, ui: &mut egui::Ui, track: &daw_core::Track, mixer: bool) {
        let tint = mixer.then(|| mixer::header_text(ui.ctx()));
        let icon_width = if mixer {
            icons::TOOLBAR_ICON_SIZE
        } else {
            icons::HEADER_ICON_WIDTH
        };
        rows::left_aligned(ui, toolbars::CONTROL_HEIGHT, |ui| {
            if mixer {
                self.center_mixer_header(ui, &track.name);
            }
            if !mixer
                && matches!(self.view_mode, ViewMode::Timeline | ViewMode::Instrument)
                && track.kind == daw_core::TrackKind::Beat
            {
                self.timeline_beat_disclosure(ui, track.id, icon_width);
            } else if track.kind == daw_core::TrackKind::Group
                || (mixer
                    && self.view_mode == ViewMode::Mixer
                    && track.kind == daw_core::TrackKind::Beat)
            {
                let enabled = self.editing_enabled();
                let bright = self.edit_environment_available() && !self.drag_feedback.active();
                if drag::guarded(ui, enabled, bright, |ui| {
                    icons::disclosure_button(
                        ui,
                        !track.group_collapsed,
                        match (
                            track.kind == daw_core::TrackKind::Beat,
                            track.group_collapsed,
                        ) {
                            (true, true) => "Expand beat subtracks",
                            (true, false) => "Collapse beat subtracks",
                            (false, true) => "Expand group",
                            (false, false) => "Collapse group",
                        },
                        true,
                        tint,
                        icon_width,
                    )
                })
                .inner
                .clicked()
                {
                    self.edit(Edit::SetGroupCollapsed {
                        track_id: track.id,
                        collapsed: !track.group_collapsed,
                    });
                }
            } else {
                let (icon, label) = match track.kind {
                    daw_core::TrackKind::Audio => (icons::Lucide::AudioLines, "Audio track"),
                    daw_core::TrackKind::Midi => (icons::Lucide::KeyboardMusic, "MIDI track"),
                    daw_core::TrackKind::Beat => (icons::Lucide::ListMusic, "Beat track"),
                    daw_core::TrackKind::Return => (icons::Lucide::CornerDownLeft, "Return track"),
                    daw_core::TrackKind::Group => unreachable!(),
                };
                let reorder = if mixer {
                    self.view_mode == ViewMode::Mixer
                } else {
                    matches!(self.view_mode, ViewMode::Timeline | ViewMode::Instrument)
                };
                let response = icons::header_icon_tinted(
                    ui,
                    icon,
                    if reorder {
                        Sense::click_and_drag()
                    } else {
                        Sense::hover()
                    },
                    tint,
                    icon_width,
                );
                response.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::WidgetType::Image, ui.is_enabled(), label)
                });
                if reorder {
                    self.start_track_drag(ui, &response, track.id);
                    self.focus_track_panel(
                        ui,
                        &response,
                        track.kind == daw_core::TrackKind::Return
                            && self.view_mode != ViewMode::Instrument,
                    );
                    response
                        .on_hover_text(label)
                        .on_hover_cursor(egui::CursorIcon::Grab);
                } else {
                    response.on_hover_text(label);
                }
            }
            self.track_name_label(ui, track, mixer);
        });
    }
    fn track_name_input(
        &mut self,
        ui: &mut egui::Ui,
        track: &daw_core::Track,
        font_size: f32,
    ) -> Option<egui::Response> {
        if !self
            .track_name_edit
            .as_ref()
            .is_some_and(|edit| edit.track == track.id)
        {
            return None;
        }
        let mut edit = self.track_name_edit.take().unwrap();
        let response = rows::name_input(
            ui,
            &mut edit.text,
            ui.make_persistent_id(("track_name", track.id)),
            font_size,
            &mut edit.focus,
        );
        response.widget_info(|| {
            egui::WidgetInfo::text_edit(ui.is_enabled(), &track.name, &edit.text, "Track name")
        });
        if let Some(action) = inline_edit_action(ui, &response) {
            response.surrender_focus();
            if action == InlineEditAction::Commit
                && edit.text != track.name
                && let Some(track) = self
                    .session
                    .project
                    .tracks
                    .iter_mut()
                    .find(|t| t.id == edit.track)
            {
                track.name = edit.text;
                self.changed();
            }
        } else {
            self.track_name_edit = Some(edit);
        }
        Some(response)
    }
    fn track_name_label(&mut self, ui: &mut egui::Ui, track: &daw_core::Track, mixer: bool) {
        let inspector =
            mixer && matches!(self.view_mode, ViewMode::Timeline | ViewMode::Instrument);
        let reorder = (!mixer
            && matches!(self.view_mode, ViewMode::Timeline | ViewMode::Instrument))
            || self.view_mode == ViewMode::Mixer;
        let font_size = if mixer {
            panels::HEADER_FONT_SIZE
        } else {
            rows::NAME_FONT_SIZE
        };
        #[cfg(test)]
        let rename_elsewhere = self.browser_track_renaming(track.id);
        #[cfg(not(test))]
        let rename_elsewhere = false;
        if !inspector && !rename_elsewhere && self.track_name_input(ui, track, font_size).is_some()
        {
            return;
        }
        {
            let mixer_colors = mixer.then(|| theme::ClipColors {
                text: mixer::header_text(ui.ctx()),
                ..theme::clip_colors(track.color, None)
            });
            let (response, text_rect) = rows::name_button(
                ui,
                ("track_name_text", track.id),
                &track.name,
                font_size,
                self.track_selected(track.id),
                if inspector {
                    Sense::hover()
                } else {
                    Sense::click_and_drag()
                },
                mixer_colors,
            );
            let response = response
                .on_hover_text(&track.name)
                .on_hover_cursor(if reorder {
                    egui::CursorIcon::Grab
                } else {
                    egui::CursorIcon::PointingHand
                });
            if !inspector
                && response.double_clicked()
                && self.track_name_edit.is_none()
                && !self.instrument_ui.editing_name()
            {
                let on_text = response
                    .interact_pointer_pos()
                    .is_some_and(|pos| text_rect.is_some_and(|rect| rect.contains(pos)));
                if on_text {
                    self.track_name_edit = Some(TrackNameEdit {
                        track: track.id,
                        text: track.name.clone(),
                        focus: true,
                    });
                } else if self.view_mode != ViewMode::Instrument
                    && self.clip_actions_available(ui.ctx())
                {
                    self.select_track_clips(track.id);
                }
            }
            if reorder {
                self.start_track_drag(ui, &response, track.id);
            }
            if !inspector {
                self.focus_track_panel(
                    ui,
                    &response,
                    track.kind == daw_core::TrackKind::Return
                        && self.view_mode != ViewMode::Instrument,
                );
            }
        }
    }
    fn start_track_drag(&mut self, ui: &egui::Ui, response: &egui::Response, track: Id) {
        if response.drag_started_by(egui::PointerButton::Primary)
            && (self.view_mode != ViewMode::Instrument
                || !self
                    .session
                    .project
                    .tracks
                    .iter()
                    .any(|entry| entry.id == track && entry.kind == daw_core::TrackKind::Return))
            && self.editing_enabled()
            && ui.input(|input| input.focused)
            && self.drag.is_none()
            && self.marquee.is_none()
            && self.loop_drag.is_none()
        {
            self.track_drag = Some(track);
            if self.track_selected(track) {
                if self.selected_track != Some(track) {
                    self.clear_timeline_clip_selection();
                }
                self.selected_track = Some(track);
            } else {
                self.switch_track(track, false);
            }
        }
    }
    fn track_reorder(&mut self, ui: &egui::Ui, viewport: Rect) {
        let Some(track_id) = self.track_drag else {
            return;
        };
        if !ui.is_enabled()
            || !self.editing_enabled()
            || ui.input(|input| !input.focused || input.key_pressed(egui::Key::Escape))
        {
            self.track_drag = None;
            return;
        }
        if self
            .session
            .project
            .tracks
            .iter()
            .any(|t| t.id == track_id && t.kind == daw_core::TrackKind::Return)
        {
            return;
        }
        let pointer = ui.input(|input| input.pointer.latest_pos());
        let target = pointer
            .filter(|_| ui.rect_contains_pointer(viewport))
            .and_then(|pointer| self.track_drop_target(track_id, pointer));
        let track_ids = self.track_drag_selection(track_id);
        let changed_target = target
            .filter(|(parent, index, _)| self.track_move_changed(&track_ids, *parent, *index));
        if let Some((_, _, y)) = changed_target {
            ui.painter_at(viewport).line_segment(
                [
                    Pos2::new(viewport.left(), y.clamp(viewport.top(), viewport.bottom())),
                    Pos2::new(viewport.right(), y.clamp(viewport.top(), viewport.bottom())),
                ],
                Stroke::new(2.0, theme::accent(ui.ctx())),
            );
        }
        ui.ctx().set_cursor_icon(if target.is_some() {
            egui::CursorIcon::Grabbing
        } else {
            egui::CursorIcon::NotAllowed
        });
        if ui.input(|i| i.pointer.button_released(egui::PointerButton::Primary)) {
            self.track_drag = None;
            if let Some((group_id, index, _)) = changed_target {
                self.edit(Edit::MoveTracks {
                    track_ids,
                    group_id,
                    index,
                });
            }
        } else if !ui.input(|i| i.pointer.button_down(egui::PointerButton::Primary)) {
            self.track_drag = None;
        }
    }
    fn scroll_track_drag(&self, ui: &egui::Ui) {
        if self.track_drag.is_none()
            || !ui.is_enabled()
            || !self.editing_enabled()
            || ui.input(|input| {
                !input.focused
                    || !input.pointer.button_down(egui::PointerButton::Primary)
                    || input.key_pressed(egui::Key::Escape)
            })
        {
            return;
        }
        let viewport = ui.clip_rect();
        let Some(pointer) = ui
            .input(|input| input.pointer.latest_pos())
            .filter(|_| ui.rect_contains_pointer(viewport))
        else {
            return;
        };
        let edge = 24.0_f32.min(viewport.height() / 2.0);
        let direction = if pointer.y < viewport.top() + edge {
            1.0
        } else if pointer.y > viewport.bottom() - edge {
            -1.0
        } else {
            return;
        };
        let delta = direction * 360.0 * ui.input(|input| input.stable_dt.min(0.05));
        ui.scroll_with_delta_animation(Vec2::new(0.0, delta), egui::style::ScrollAnimation::none());
        ui.ctx().request_repaint();
    }
    fn tracks_kind(&mut self, ui: &mut egui::Ui, returns: bool) -> Vec<(Id, Rect)> {
        let row_height = self.track_row_height();
        let padding = track_rows::timeline_header_padding(row_height);
        let content_height = row_height - 2.0 * padding;
        let header_only = self.view_mode == ViewMode::Instrument;
        if !returns {
            self.reconcile_timeline_beats();
        }
        let project = if header_only {
            &self.session.project
        } else {
            self.timeline_clip_project()
        };
        let tracks: Vec<_> = project
            .visible_tracks()
            .into_iter()
            .filter(|&i| {
                header_only || (project.tracks[i].kind == daw_core::TrackKind::Return) == returns
            })
            .map(|i| (i, project.tracks[i].id))
            .collect();
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            let mut outlines = Vec::with_capacity(tracks.len());
            let mut context_action = None;
            for (row_index, &(index, id)) in tracks.iter().enumerate() {
                let following_depth = tracks
                    .get(row_index + 1)
                    .map_or(0, |(_, next)| self.session.project.track_depth(*next));
                let separator_depth = if self.timeline_beat_open(id)
                    && self
                        .session
                        .project
                        .beat(id)
                        .is_some_and(|beat| !beat.subtracks.is_empty())
                {
                    self.session.project.track_depth(id) + 1
                } else {
                    following_depth
                };
                let row = Rect::from_min_size(
                    ui.next_widget_position(),
                    Vec2::new(ui.available_width(), row_height),
                );
                let panel = panels::GroupPanel::bounds(
                    row,
                    TRACK_WIDTH,
                    self.session.project.track_depth(id),
                );
                let inset = panel.left() - row.left();
                let panel_width = panel.width();
                let interacting = self.drag.is_some()
                    || self.track_drag.is_some()
                    || self.marquee.is_some()
                    || self.track_name_edit.is_some()
                    || ui.ctx().egui_wants_keyboard_input();
                let has_children = self.timeline_beat_open(id);
                if !interacting && !row.intersects(ui.clip_rect().expand(row_height)) {
                    let (panel, lane) =
                        rows::placeholder(ui, id, TRACK_WIDTH, row_height, inset, TRACK_LANE_GAP);
                    self.lane_bounds
                        .insert(id, if header_only { panel } else { lane });
                    outlines.push((id, panel));
                    if !returns || row_index + 1 < tracks.len() {
                        panels::GroupPanel::row_dividers(ui, row, separator_depth, false, true);
                    }
                    if !returns && has_children {
                        outlines.extend(self.timeline_beat_children(ui, id, following_depth));
                    }
                    continue;
                }
                // Only visible/interactive rows need an owned editing snapshot.
                let track = if header_only {
                    &self.session.project
                } else {
                    self.timeline_clip_project()
                }
                .tracks[index]
                    .clone();
                rows::centered_with_id(ui, track.id, row_height, |ui| {
                    ui.add_space(inset);
                    let inner = ui.allocate_ui_with_layout(
                        Vec2::new(panel_width, row_height),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            ui.set_min_width(panel_width);
                            panels::PanelStyle {
                                margin: 6,
                                ..Default::default()
                            }
                            .track_frame(ui.ctx(), self.track_selected(track.id))
                            .fill(theme::track_panel_fill(
                                ui.ctx(),
                                self.track_selected(track.id),
                            ))
                            .inner_margin(egui::Margin {
                                left: 23,
                                right: 7,
                                top: padding as i8,
                                bottom: padding as i8,
                            })
                            .show(ui, |ui| {
                                panels::GroupPanel::track_color_strip(
                                    ui,
                                    panel,
                                    theme::mixer_track_header(ui.ctx(), track.color),
                                );
                                ui.set_min_width(panel_width - 30.0);
                                ui.set_min_height(content_height);
                                ui.spacing_mut().item_spacing = Vec2::new(6.0, 4.0);
                                let levels = self
                                    .output
                                    .as_ref()
                                    .and_then(|output| output.track_meter(track.id))
                                    .map_or([(0.0, false); 2], |meter| meter.levels());
                                let held = self
                                    .output
                                    .as_ref()
                                    .and_then(|output| output.track_meter(track.id))
                                    .map_or([0.0; 2], |meter| meter.held_peaks());
                                let cleared = meters::stereo_panel_held(
                                    ui,
                                    content_height,
                                    levels,
                                    held,
                                    |ui| {
                                        let mut arm = self.midi_arm(&track);
                                        let mut mute = track.muted;
                                        let mut solo = track.soloed;
                                        let mut header_rows =
                                            track_rows::HeaderRows::track_size_with_arm(
                                                ui,
                                                self.timeline_track_size,
                                                track.kind,
                                            );
                                        if let Some(sends) = &mut header_rows.sends {
                                            self.timeline_send_knobs(sends, &track);
                                        }
                                        let header = rows::centered(
                                            &mut header_rows.name,
                                            content_height.min(knobs::SIZE),
                                            |ui| {
                                                let name = ui.allocate_ui_with_layout(
                                                    Vec2::new(
                                                        ui.available_width(),
                                                        toolbars::CONTROL_HEIGHT,
                                                    ),
                                                    egui::Layout::left_to_right(
                                                        egui::Align::Center,
                                                    ),
                                                    |ui| self.track_name(ui, &track),
                                                );
                                                [name.response.rect]
                                            },
                                        );
                                        if !header_only
                                            && ui.is_enabled()
                                            && self.clip_actions_available(ui.ctx())
                                            && ui.rect_contains_pointer(header.response.rect)
                                            && ui.input(|input| {
                                                input.pointer.button_double_clicked(
                                                    egui::PointerButton::Primary,
                                                ) && input.pointer.interact_pos().is_some_and(
                                                    |pos| {
                                                        header
                                                            .inner
                                                            .iter()
                                                            .all(|rect| !rect.contains(pos))
                                                    },
                                                )
                                            })
                                        {
                                            self.select_track_clips(track.id);
                                        }
                                        if self.midi.busy() && arm.is_none() {
                                            header_rows.mix.disable();
                                        }
                                        let mut gain = track.gain_db;
                                        let mut pan = track.pan;
                                        let preview = knobs::KnobPreviewScope::new(ui.ctx());
                                        mix_controls::track_header_row(
                                            &mut header_rows.mix,
                                            (&mut gain, &mut pan),
                                            &mut mute,
                                            &mut solo,
                                            ["Mute", "Solo"],
                                            self.track_rows_collapsed(),
                                            arm.as_mut(),
                                        );
                                        self.apply_midi_arm(track.id, arm);
                                        let mix =
                                            mix_controls::MixValues::new(gain, pan, mute, solo);
                                        if preview.has_draft() {
                                            self.graph_preview.offer_knob(
                                                ui.ctx().cumulative_frame_nr(),
                                                graph_preview::Preview::MixKnob {
                                                    owner: graph_preview::MixOwner::Track(track.id),
                                                    draft: mix,
                                                },
                                            );
                                        } else if mix != mix_controls::MixValues::track(&track) {
                                            if let Some(t) = self
                                                .session
                                                .project
                                                .tracks
                                                .iter_mut()
                                                .find(|t| t.id == track.id)
                                            {
                                                mix.apply(t);
                                            }
                                            self.changed();
                                        }
                                    },
                                );
                                meters::reset_on_click(
                                    ui,
                                    self.output
                                        .as_ref()
                                        .and_then(|output| output.track_meter(track.id)),
                                    cleared,
                                );
                            });
                        },
                    );
                    // Include child controls without taking their pointer interaction.
                    if ui.is_enabled()
                        && (self.editing_enabled() || self.midi.busy())
                        && ui.rect_contains_pointer(inner.response.rect)
                        && ui.input(|input| {
                            input.focused
                                && (input.pointer.button_pressed(egui::PointerButton::Primary)
                                    || input.pointer.button_pressed(egui::PointerButton::Secondary))
                        })
                    {
                        if ui.input(|input| {
                            input.pointer.button_pressed(egui::PointerButton::Secondary)
                        }) {
                            if !self.track_selected(track.id) {
                                self.switch_track(track.id, false);
                            }
                        } else {
                            let toggle =
                                ui.input(|input| input.modifiers.shift || input.modifiers.command);
                            if toggle || !self.track_selected(track.id) {
                                self.switch_track(track.id, toggle);
                            } else if self.selected_clip.is_none() && self.selected_clips.is_empty()
                            {
                                self.selected_track = Some(track.id);
                            }
                        }
                        if track.kind == daw_core::TrackKind::Beat {
                            self.navigate_beat_owner(track.id, None, false);
                        }
                    }
                    if ui.is_enabled()
                        && self.editing_enabled()
                        && self.track_drag.is_none()
                        && ui.rect_contains_pointer(inner.response.rect)
                        && ui.input(|input| {
                            input.focused
                                && input.pointer.button_clicked(egui::PointerButton::Primary)
                                && !input.modifiers.shift
                                && !input.modifiers.command
                        })
                    {
                        self.select_track_header(track.id, false);
                    }
                    outlines.push((track.id, inner.response.rect));
                    let context_click = ui.is_enabled()
                        && self.editing_enabled()
                        && ui.rect_contains_pointer(inner.response.rect)
                        && ui.input(|input| {
                            input.focused
                                && input.pointer.button_clicked(egui::PointerButton::Secondary)
                        });
                    if let Some(action) = menus::ContextMenu::new(&inner.response)
                        .open_memory(context_click.then_some(egui::SetOpenCommand::Bool(true)))
                        .show(|ui| self.track_context_menu(ui, Some(track.id)))
                        .and_then(|response| response.inner)
                    {
                        context_action = Some((track.id, action));
                    }
                    if header_only {
                        self.lane_bounds.insert(track.id, inner.response.rect);
                        panels::GroupPanel::row_dividers(ui, row, separator_depth, false, true);
                    } else {
                        ui.add_space(TRACK_LANE_GAP);
                        self.lane(
                            ui,
                            &track,
                            inner.response.rect,
                            (!returns || row_index + 1 < tracks.len()).then_some(separator_depth),
                        );
                    }
                });
                if !returns {
                    outlines.extend(self.timeline_beat_children(ui, id, following_depth));
                }
            }
            if let Some((track, action)) = context_action {
                // Finish painting before changing the tracks and their control state.
                self.perform_track_row_action(track, action, ui.ctx());
            }
            self.navigate_track_panel(ui, &outlines, returns);
            outlines
        })
        .inner
    }
    fn view_zoom(&self) -> f32 {
        if self.midi_editor.content_active {
            self.midi_editor.content.zoom
        } else if self.view_mode.has_track_overview() {
            self.midi_editor.zoom
        } else {
            self.zoom
        }
    }
    fn set_view_zoom(&mut self, zoom: f32) {
        if self.midi_editor.content_active {
            self.midi_editor.content.zoom = zoom;
            self.midi_editor.content.fitted = false;
        } else if self.view_mode.has_track_overview() {
            self.midi_editor.zoom = zoom;
        } else {
            if zoom != self.zoom {
                self.playhead_follow.suspend();
            }
            self.zoom = zoom;
        }
    }
    fn view_scroll_minimum(&self) -> f64 {
        if self.midi_editor.content_active {
            0.0
        } else if self.view_mode.has_track_overview() {
            self.midi_editor.source_origin.min(0.0)
        } else {
            0.0
        }
    }
    fn view_scroll(&self) -> f64 {
        if self.midi_editor.content_active {
            self.midi_editor.content.scroll
        } else if self.view_mode.has_track_overview() {
            self.midi_editor.scroll
        } else {
            self.scroll
        }
    }
    fn set_view_scroll(&mut self, seconds: f64) {
        if self.midi_editor.content_active {
            if seconds != self.midi_editor.content.scroll {
                self.midi_editor.content.fitted = false;
            }
            self.midi_editor.content.scroll = seconds;
        } else if self.view_mode.has_track_overview() {
            self.midi_editor.scroll = seconds;
        } else {
            if seconds != self.scroll {
                self.playhead_follow.suspend();
            }
            self.scroll = seconds;
        }
    }
    fn active_signature(&self) -> daw_core::TimeSignature {
        self.session
            .project
            .musical_clock()
            .map_or(self.session.project.time_signature, |c| {
                c.signature_at(self.session.project.transport.playhead_frame)
            })
    }
    fn set_active_signature(&mut self, signature: daw_core::TimeSignature) {
        let mut events = self.session.project.signature_events();
        let index = events
            .partition_point(|e| e.start_frame <= self.session.project.transport.playhead_frame)
            .saturating_sub(1);
        if self.session.project.timing.signatures.is_empty() {
            self.edit(Edit::SetTimeSignature { signature });
        } else {
            events[index].signature = signature;
            self.edit(Edit::SetSignatureEvents { events });
        }
    }
    fn project_musical_steps(
        &self,
        tempo: f32,
        signature: daw_core::TimeSignature,
    ) -> [PositionStep; 2] {
        if self.session.project.timing.is_empty() {
            return musical_steps(tempo, self.session.project.sample_rate_hz, signature);
        }
        let clock = std::sync::Arc::new(
            self.session
                .project
                .musical_clock()
                .expect("validated timing"),
        );
        [
            PositionStep::Musical {
                clock: clock.clone(),
                bars: true,
            },
            PositionStep::Musical { clock, bars: false },
        ]
    }
    fn position_text(&self, frame: u64) -> String {
        if self.session.project.timing.is_empty() {
            return musical_time::monitor_at_rate_in_meter(
                frame,
                self.session.project.tempo_bpm,
                self.session.project.sample_rate_hz,
                self.display_time_signature(),
            );
        }
        let (bar, beat) = self
            .session
            .project
            .musical_clock()
            .map_or((1, 1), |c| c.position(frame));
        format!("{bar:04}.{beat:02}")
    }
    fn display_time_signature(&self) -> daw_core::TimeSignature {
        self.time_signature_control.preview(self.active_signature())
    }
    fn musical_timeline(&self) -> musical_time::Timeline {
        let timeline = musical_time::Timeline::at_sample_rate(
            self.session.project.tempo_bpm,
            self.view_zoom(),
            self.view_scroll(),
            self.session.project.sample_rate_hz,
        )
        .with_time_signature(self.display_time_signature());
        if self.midi_editor.content_active
            && self.track_context().is_some_and(|id| {
                self.session
                    .project
                    .tracks
                    .iter()
                    .any(|t| t.id == id && t.kind == daw_core::TrackKind::Beat)
            })
        {
            return timeline;
        }
        if !self.time_signature_control.active() {
            return timeline.with_clock(std::sync::Arc::new(
                self.session
                    .project
                    .musical_clock()
                    .expect("validated UI timing"),
            ));
        }
        let mut project = self.session.project.clone();
        {
            let frame = project.transport.playhead_frame;
            let mut events = project.signature_events();
            let index = events
                .partition_point(|e| e.start_frame <= frame)
                .saturating_sub(1);
            events[index].signature = self.display_time_signature();
            if index == 0 {
                project.time_signature = events[index].signature;
            }
            project.timing.signatures = events;
        }
        timeline.with_clock(std::sync::Arc::new(
            project.musical_clock().expect("validated UI timing"),
        ))
    }
    fn paint_grid(&self, painter: &egui::Painter, rect: Rect) {
        self.musical_timeline().paint_grid(painter, rect);
    }

    fn clip_block(&self, lane: Rect, clip: &Clip, start: u64) -> Rect {
        self.clip_frame_block(lane, start, clip.length_frames)
    }
    fn clip_frame_block(&self, lane: Rect, start: u64, length: u64) -> Rect {
        let left = lane.left()
            + ((self.session.project.seconds(start) - self.view_scroll()) as f32)
                * self.view_zoom();
        let right = left + self.session.project.seconds(length) as f32 * self.view_zoom();
        Rect::from_min_max(
            Pos2::new(left, lane.top()),
            Pos2::new(right.max(left + 2.0), lane.bottom()),
        )
    }
    fn clip_drag_zoom(&self) -> f32 {
        if self.content_clip_drag {
            self.midi_editor.content.zoom
        } else if self.view_mode.has_track_overview() {
            self.midi_editor.zoom
        } else {
            self.zoom
        }
    }
    fn clip_drag_timeline(&self) -> musical_time::Timeline {
        // Snap absolute project frames using the origin pane's scale, even when
        // another pane paints the same drag preview.
        musical_time::Timeline::at_sample_rate(
            self.session.project.tempo_bpm,
            self.clip_drag_zoom(),
            0.0,
            self.session.project.sample_rate_hz,
        )
        .with_time_signature(self.display_time_signature())
        .with_clock(std::sync::Arc::new(
            self.session
                .project
                .musical_clock()
                .expect("validated timing"),
        ))
    }
    fn drag_delta(&self, drag: &Drag, pointer: Pos2) -> i64 {
        (f64::from(pointer.x - drag.origin.x) / f64::from(self.clip_drag_zoom())
            * f64::from(self.session.project.sample_rate_hz))
        .round() as i64
    }
    fn drag_destination(&self, drag: &Drag, pointer: Pos2) -> Id {
        if self.content_clip_drag && self.timeline_editor_visible() {
            return drag.track;
        }
        self.clip_drop_track(pointer, self.timeline_bounds)
            .map_or(drag.track, |track| track.id)
    }
    fn snap_frame(
        &self,
        raw: i128,
        limits: std::ops::RangeInclusive<u64>,
        anchors: impl IntoIterator<Item = u64>,
        unsnapped: bool,
    ) -> u64 {
        self.musical_timeline()
            .snap_bounded(raw, limits, anchors, unsnapped)
    }
    fn clip_edge_frame(
        &self,
        drag: &Drag,
        raw: i128,
        limits: std::ops::RangeInclusive<u64>,
        fixed: u64,
        unsnapped: bool,
    ) -> u64 {
        let clip = &drag.clip;
        let length = clip
            .repeat
            .map_or(clip.length_frames, |repeat| repeat.length_frames);
        let bounded = raw.clamp(0, i128::from(u64::MAX)) as u64;
        if !unsnapped
            && raw == i128::from(bounded)
            && limits.contains(&bounded)
            && matches!(drag.mode, ClipDragMode::LoopLeft | ClipDragMode::LoopRight)
            && let Some(frame) = self.clip_drag_timeline().snap_anchor(
                bounded,
                limits.clone(),
                musical_time::size_boundaries(bounded, fixed, length),
            )
        {
            return frame;
        }
        let anchors = [clip.start_frame, clip.end(), *limits.start(), *limits.end()];
        self.clip_drag_timeline()
            .snap_bounded(raw, limits, anchors, unsnapped)
    }
    fn selection_frame(
        &self,
        raw: i128,
        limits: std::ops::RangeInclusive<u64>,
        unsnapped: bool,
    ) -> u64 {
        let bounded = raw.clamp(0, i128::from(u64::MAX)) as u64;
        let anchors = self.session.project.tracks.iter().flat_map(|track| {
            track.clips.iter().flat_map(|clip| {
                let length = clip
                    .repeat
                    .map_or(clip.length_frames, |repeat| repeat.length_frames);
                [clip.start_frame, clip.end()]
                    .into_iter()
                    .chain(musical_time::size_boundaries(
                        bounded,
                        clip.start_frame,
                        length,
                    ))
                    .filter(move |frame| *frame >= clip.start_frame && *frame <= clip.end())
            })
        });
        self.snap_frame(raw, limits, anchors, unsnapped)
    }
    fn move_group_preview(
        &self,
        drag: &Drag,
        pointer: Pos2,
        unsnapped: bool,
    ) -> Option<Vec<ClipPreview>> {
        if self.timeline_beat_row_at(pointer) {
            return None;
        }
        let tracks = &self.session.project.tracks;
        let anchor_track = tracks.iter().position(|track| track.id == drag.track)?;
        let fallback;
        let clips = if drag.clips.is_empty() {
            fallback = vec![SelectedClip {
                track: drag.track,
                track_index: anchor_track,
                clip: drag.clip.clone(),
            }];
            &fallback
        } else {
            &drag.clips
        };
        let destination = self.drag_destination(drag, pointer);
        let target_track = tracks.iter().position(|track| track.id == destination)?;
        let first_track = clips.iter().map(|entry| entry.track_index).min()?;
        let last_track = clips.iter().map(|entry| entry.track_index).max()?;
        if last_track >= tracks.len() {
            return None;
        }
        let new_tracks = self.timeline_bounds.contains(pointer)
            && self
                .timeline_drop_target(pointer, self.timeline_bounds, true)
                .is_some_and(|target| target.track.is_none());
        let track_delta = if self.view_mode.has_track_overview() || self.content_clip_drag {
            0
        } else {
            if new_tracks {
                // Place the whole group below the last track, preserving track gaps.
                (tracks.len() - first_track) as i128
            } else {
                (target_track as i128 - anchor_track as i128).clamp(
                    -(first_track as i128),
                    (tracks.len() - 1 - last_track) as i128,
                )
            }
        };
        let ignored: HashSet<_> = if drag.duplicate {
            HashSet::new()
        } else {
            clips.iter().map(|entry| entry.clip.id).collect()
        };
        let ranges: Vec<_> = clips
            .iter()
            .map(|entry| {
                let index = (entry.track_index as i128 + track_delta) as usize;
                let anchors = tracks
                    .get(index)
                    .into_iter()
                    .flat_map(|track| &track.clips)
                    .filter(|clip| !ignored.contains(&clip.id))
                    .flat_map(|clip| [clip.start_frame, clip.end()])
                    .collect();
                (entry.clip.start_frame, entry.clip.length_frames, anchors)
            })
            .collect();
        let raw = i128::from(self.drag_delta(drag, pointer));
        let minimum = -i128::from(clips.iter().map(|entry| entry.clip.start_frame).min()?);
        let maximum = clips
            .iter()
            .map(|entry| i128::from(u64::MAX - entry.clip.end()))
            .min()?;
        let mut delta = raw.clamp(minimum, maximum);
        if !unsnapped && delta == raw && delta != 0 {
            delta = self.clip_drag_timeline().snap_group_delta(delta, &ranges);
        }
        let previews: Vec<_> = clips
            .iter()
            .map(|entry| {
                let track_index = (entry.track_index as i128 + track_delta) as usize;
                let destination = tracks.get(track_index);
                let track = destination.map_or(Id::nil(), |track| track.id);
                let asset = self
                    .session
                    .project
                    .assets
                    .iter()
                    .find(|asset| asset.id == entry.clip.asset_id);
                ClipPreview {
                    track,
                    track_index,
                    clip: Clip {
                        start_frame: (i128::from(entry.clip.start_frame) + delta) as u64,
                        ..entry.clip.clone()
                    },
                    valid: destination.is_none_or(|track| {
                        // Missing metadata retains the transaction's normal diagnostics.
                        asset.map_or(
                            !matches!(
                                track.kind,
                                daw_core::TrackKind::Group | daw_core::TrackKind::Return
                            ),
                            |asset| track.kind.accepts_asset(asset),
                        )
                    }),
                    removed: false,
                }
            })
            .collect();
        Some(previews)
    }
    fn clip_drag_previews(&self, drag: &Drag, pointer: Pos2, unsnapped: bool) -> Vec<ClipPreview> {
        if let Some(result) = self.linked_trim_result(drag, pointer, unsnapped) {
            return match result {
                Ok(next) => {
                    let mut requested: HashSet<_> =
                        drag.clips.iter().map(|entry| entry.clip.id).collect();
                    requested.insert(drag.clip.id);
                    if let Some(edge) = drag.mode.resize_edge()
                        && let Some(neighbor) =
                            self.session.project.trim_neighbor(drag.clip.id, edge)
                    {
                        requested.insert(neighbor.id);
                    }
                    self.resize_result_previews(&next, &requested)
                }
                Err(_) => {
                    let mut raw = self.raw_clip_drag_previews(drag, pointer, unsnapped);
                    for preview in &mut raw {
                        preview.valid = false;
                    }
                    raw
                }
            };
        }
        let raw = self.raw_clip_drag_previews(drag, pointer, unsnapped);
        if drag.mode == ClipDragMode::Move {
            self.resolve_move_preview(raw, drag.duplicate)
        } else {
            self.resolve_resize_preview(drag, raw)
        }
    }
    fn raw_clip_drag_previews(
        &self,
        drag: &Drag,
        pointer: Pos2,
        unsnapped: bool,
    ) -> Vec<ClipPreview> {
        if matches!(
            drag.mode,
            ClipDragMode::StretchLeft | ClipDragMode::StretchRight
        ) {
            self.stretch_group_preview(drag, pointer, unsnapped)
        } else if drag.mode == ClipDragMode::Move {
            self.move_group_preview(drag, pointer, unsnapped)
                .unwrap_or_default()
        } else if drag.clips.len() > 1
            && matches!(drag.mode, ClipDragMode::LoopLeft | ClipDragMode::LoopRight)
        {
            self.loop_group_preview(drag, pointer, unsnapped)
        } else if drag.clips.len() > 1
            && matches!(drag.mode, ClipDragMode::TrimLeft | ClipDragMode::TrimRight)
        {
            self.trim_group_preview(drag, pointer, unsnapped)
        } else {
            self.raw_clip_drag_preview(drag, pointer, unsnapped)
                .into_iter()
                .collect()
        }
    }
    fn clip_drag_preview(
        &self,
        drag: &Drag,
        pointer: Pos2,
        unsnapped: bool,
    ) -> Option<ClipPreview> {
        self.clip_drag_previews(drag, pointer, unsnapped)
            .into_iter()
            .find(|preview| preview.clip.id == drag.clip.id)
    }
    fn raw_clip_drag_preview(
        &self,
        drag: &Drag,
        pointer: Pos2,
        unsnapped: bool,
    ) -> Option<ClipPreview> {
        if drag.mode == ClipDragMode::Body {
            return None;
        }
        if drag.mode == ClipDragMode::Move {
            return self
                .move_group_preview(drag, pointer, unsnapped)?
                .into_iter()
                .find(|preview| preview.clip.id == drag.clip.id);
        }
        if drag.clips.len() > 1
            && matches!(drag.mode, ClipDragMode::LoopLeft | ClipDragMode::LoopRight)
        {
            return self
                .loop_group_preview(drag, pointer, unsnapped)
                .into_iter()
                .find(|preview| preview.clip.id == drag.clip.id);
        }
        if drag.clips.len() > 1
            && matches!(drag.mode, ClipDragMode::TrimLeft | ClipDragMode::TrimRight)
        {
            return self
                .trim_group_preview(drag, pointer, unsnapped)
                .into_iter()
                .find(|preview| preview.clip.id == drag.clip.id);
        }
        let track = drag.track;
        self.lane_bounds.get(&track)?;
        let mut clip = drag.clip.clone();
        if let Some(edge) = drag.mode.resize_edge()
            && matches!(drag.mode, ClipDragMode::TrimLeft | ClipDragMode::TrimRight)
            && let Ok(bounds) = self.session.project.pattern_trim_bounds(&clip, edge)
        {
            let delta = i128::from(self.drag_delta(drag, pointer));
            let target = self.clip_drag_timeline().snap_bounded(
                i128::from(bounds.edge_frame()) + delta,
                bounds.frame_limits(),
                std::iter::empty(),
                unsnapped || delta == 0,
            );
            match edge {
                daw_core::ClipEdge::Left => {
                    clip.start_frame = target;
                    clip.length_frames = drag.clip.end() - target;
                }
                daw_core::ClipEdge::Right => clip.length_frames = target - clip.start_frame,
            }
            return Some(ClipPreview {
                track,
                track_index: self
                    .session
                    .project
                    .tracks
                    .iter()
                    .position(|t| t.id == track)?,
                clip,
                valid: true,
                removed: false,
            });
        }
        if matches!(drag.mode, ClipDragMode::TrimLeft | ClipDragMode::TrimRight) {
            // Also restore trimming for clips saved with an unnecessary loop flag.
            clip.restore_source_range();
        }
        let delta = i128::from(self.drag_delta(drag, pointer));
        let start = i128::from(clip.start_frame);
        let offset = i128::from(clip.source_offset_frame);
        let length = i128::from(clip.length_frames);
        // Do not shift an unchanged edge to a nearby grid line.
        let unsnapped = unsnapped || delta == 0;
        // A split or body trim can already be shorter than its saved repeat base.
        // Keep that range intact rather than extending it on an inward header drag.
        let loop_minimum = clip.repeat.map_or(length, |repeat| {
            length.min(i128::from(repeat.length_frames))
        });
        match drag.mode {
            ClipDragMode::TrimLeft if clip.repeat.is_some() => {
                let next = self.clip_edge_frame(
                    drag,
                    start + delta,
                    clip.start_frame..=clip.end() - 1,
                    clip.end(),
                    unsnapped,
                );
                let delta = i128::from(next) - start;
                clip.start_frame = (start + delta) as u64;
                clip.length_frames = (length - delta) as u64;
                clip.repeat = clip.repeat.map(|repeat| repeat.shifted(delta));
            }
            ClipDragMode::TrimLeft => {
                let minimum = (start - offset.min(start)) as u64;
                let next = self.clip_edge_frame(
                    drag,
                    start + delta,
                    minimum..=clip.end() - 1,
                    clip.end(),
                    unsnapped,
                );
                let delta = i128::from(next) - start;
                clip.start_frame = (start + delta) as u64;
                clip.source_offset_frame = (offset + delta) as u64;
                clip.length_frames = (length - delta) as u64;
            }
            ClipDragMode::TrimRight => {
                let source_length = i128::from(
                    self.session
                        .project
                        .assets
                        .iter()
                        .find(|asset| asset.id == clip.asset_id)?
                        .decoded_frame_count,
                );
                let source_length = i128::from(clip.source_length(source_length as u64)?);
                let maximum = if clip.repeat.is_some() {
                    length
                } else {
                    (source_length - offset).min(i128::from(u64::MAX) - start)
                };
                let end = self.clip_edge_frame(
                    drag,
                    start + length + delta,
                    clip.start_frame + 1..=(start + maximum) as u64,
                    clip.start_frame,
                    unsnapped,
                );
                clip.length_frames = end - clip.start_frame;
            }
            ClipDragMode::LoopLeft => {
                let next = self.clip_edge_frame(
                    drag,
                    start + delta,
                    0..=(start + length - loop_minimum) as u64,
                    clip.end(),
                    unsnapped,
                );
                clip = self.session.project.looped_clip(
                    &clip,
                    daw_core::ClipEdge::Left,
                    i128::from(next) - start,
                )?;
            }
            ClipDragMode::LoopRight => {
                let end = self.clip_edge_frame(
                    drag,
                    start + length + delta,
                    (start + loop_minimum) as u64..=u64::MAX,
                    clip.start_frame,
                    unsnapped,
                );
                clip = self.session.project.looped_clip(
                    &clip,
                    daw_core::ClipEdge::Right,
                    i128::from(end) - start - length,
                )?;
            }
            _ => return None,
        }
        if matches!(
            drag.mode,
            ClipDragMode::LoopLeft
                | ClipDragMode::LoopRight
                | ClipDragMode::TrimLeft
                | ClipDragMode::TrimRight
        ) && (clip.start_frame != drag.clip.start_frame
            || clip.length_frames != drag.clip.length_frames)
        {
            clip.restore_source_range();
        }
        let valid = drag.mode.resize_edge().is_some()
            || self.placement_valid(
                Some(track),
                (!drag.duplicate).then_some(clip.id),
                clip.start_frame,
                clip.length_frames,
            );
        Some(ClipPreview {
            track,
            track_index: self
                .session
                .project
                .tracks
                .iter()
                .position(|t| t.id == track)?,
            clip,
            valid,
            removed: false,
        })
    }
    fn placement_valid(
        &self,
        track: Option<Id>,
        ignore: Option<Id>,
        start: u64,
        length: u64,
    ) -> bool {
        length > 0
            && start.checked_add(length).is_some_and(|end| {
                track.is_none_or(|id| {
                    self.session
                        .project
                        .tracks
                        .iter()
                        .find(|track| track.id == id)
                        .is_some_and(|track| {
                            !matches!(
                                track.kind,
                                daw_core::TrackKind::Group | daw_core::TrackKind::Return
                            ) && track.clips.iter().all(|clip| {
                                Some(clip.id) == ignore
                                    || end <= clip.start_frame
                                    || start >= clip.end()
                            })
                        })
                })
            })
    }
    fn paint_file_hover(&mut self, ui: &egui::Ui, viewport: Rect) {
        if !ui.is_enabled()
            || !self.file_action_enabled(FileAction::Import)
            || self.file_hover.is_none()
        {
            return;
        }
        let Some(pointer) = ui.input(|input| input.pointer.latest_pos()) else {
            return;
        };
        let Some(mut target) = self.file_target(pointer, viewport, musical_time::snap_bypassed(ui))
        else {
            // The same target lookup gates both hover feedback and import on release.
            ui.ctx().set_cursor_icon(egui::CursorIcon::NotAllowed);
            return;
        };
        let hover = self.file_hover.as_ref().unwrap();
        let audio = hover.audio.as_ref().and_then(|result| result.as_ref().ok());
        // Until decoding finishes, snap only the known start edge. The loading
        // placeholder width must not act as a clip-duration snap target.
        target.start = placement_start(
            &self.session.project,
            i128::from(target.raw_start),
            audio.map_or(0, |audio| audio.frame_count()),
            target.track,
            None,
            target.snap_zoom,
        );
        let clip = Clip {
            channels: Default::default(),
            fades: Default::default(),
            reversed: false,
            muted: false,
            stretch: None,
            id: Id::nil(),
            asset_id: Id::nil(),
            name: hover.name.clone(),
            color: None,
            start_frame: target.start,
            source_offset_frame: 0,
            length_frames: audio.map_or_else(
                || self.session.project.frames(120.0 / f64::from(self.zoom)),
                |audio| audio.frame_count(),
            ),
            repeat: None,
            gain_db: 0.0,
            transpose: 0,
        };
        let mut neighbors = Vec::new();
        let valid = match &hover.audio {
            Some(Ok(audio)) => {
                let mut session = self.session.clone();
                match session.import_decoded_overwrite(
                    &hover.path,
                    audio.clone(),
                    target.track,
                    target.start,
                ) {
                    Ok(id) => {
                        neighbors =
                            self.placement_neighbors(&session.project, &HashSet::from([id]));
                        true
                    }
                    Err(_) => false,
                }
            }
            Some(Err(_)) => false,
            None => true,
        };
        if !self.file_hover_visible {
            self.file_drop_target = Some(target);
            return;
        }
        self.mask_neighbor_previews(ui, viewport, &neighbors);
        self.paint_preview_clips(ui, viewport, &neighbors);
        let block = self.clip_block(target.lane, &clip, target.start);
        let painter = ui.painter_at(viewport.intersect(target.lane));
        let track_color = target
            .track
            .and_then(|id| {
                self.session
                    .project
                    .tracks
                    .iter()
                    .find(|track| track.id == id)
            })
            .map_or_else(
                || daw_core::default_track_color(self.session.project.tracks.len()),
                |track| track.color,
            );
        let tint = theme::display_color(clip.color.unwrap_or(track_color));
        let colors = theme::timeline_clip_colors(ui.ctx(), tint);
        paint_clip_drag_ghost(&painter, block, valid, |ghost| {
            if let Some(audio) = audio {
                self.paint_clip(
                    ghost,
                    track_color,
                    block,
                    &clip,
                    clip_paint::ClipAppearance::Ghost,
                    Some(PreparedClipSource::Audio(audio)),
                );
            } else {
                ghost.rect_filled(block, clip_paint::CORNER_RADIUS, colors.body);
                clip_paint::paint_timeline_header(ghost, block, &clip.name, colors, true);
                let text = ghost.with_clip_rect(block);
                text.text(
                    Pos2::new(block.center().x, block.top() + 44.0),
                    egui::Align2::CENTER_CENTER,
                    if hover.audio.is_some() {
                        "Unsupported audio"
                    } else {
                        "Loading waveform…"
                    },
                    egui::FontId::proportional(11.0),
                    colors.text,
                );
            }
        });
        self.file_drop_target = Some(target);
    }
    fn preview_lane(&self, preview: &ClipPreview) -> Option<Rect> {
        if preview.track_index < self.session.project.tracks.len() {
            return self.lane_bounds.get(&preview.track).copied();
        }
        let top = self.timeline_new_lane_top(self.timeline_bounds);
        Some(Rect::from_min_size(
            Pos2::new(
                self.timeline_bounds.left(),
                top + (preview.track_index - self.session.project.tracks.len()) as f32
                    * self.track_row_height(),
            ),
            Vec2::new(self.timeline_bounds.width(), self.track_row_height()),
        ))
    }
    fn paint_drag_preview(&self, ui: &egui::Ui, viewport: Rect) {
        let Some(pointer) = ui.input(|input| input.pointer.latest_pos()) else {
            return;
        };
        let Some(drag) = self.drag.as_ref() else {
            return;
        };
        if self.beat_sample_drop.is_some() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Copy);
            return;
        }
        if !self.drag_feedback.active() {
            return;
        }
        let preview_project = self.clip_trim_preview_project(ui);
        let previews = if let Some(project) = &preview_project {
            let requested = drag
                .clips
                .iter()
                .map(|e| e.clip.id)
                .chain(std::iter::once(drag.clip.id))
                .collect();
            self.resize_result_previews(project, &requested)
        } else {
            self.clip_drag_previews(drag, pointer, musical_time::snap_bypassed(ui))
        };
        let incoming_count = if drag.mode == ClipDragMode::Move {
            self.move_group_preview(drag, pointer, musical_time::snap_bypassed(ui))
                .map_or(0, |raw| raw.len())
        } else {
            0
        };
        let mask_neighbors = (drag.mode.resize_edge().is_some()
            || drag.mode.stretch_edge().is_some()
            || drag.mode == ClipDragMode::Move)
            && previews.iter().all(|preview| preview.valid);
        let moving = drag.mode == ClipDragMode::Move;
        if moving && mask_neighbors && incoming_count > 0 && !drag.duplicate {
            for (track, clip) in std::iter::once((drag.track, &drag.clip)).chain(
                drag.clips
                    .iter()
                    .filter(|entry| entry.clip.id != drag.clip.id)
                    .map(|entry| (entry.track, &entry.clip)),
            ) {
                if let Some(lane) = self.lane_bounds.get(&track).copied() {
                    self.mask_clip_preview(ui, viewport, lane, track, clip);
                }
            }
        }
        if mask_neighbors && !moving {
            self.mask_neighbor_previews(ui, viewport, &previews);
        }
        self.paint_placement_preview(
            ui,
            viewport,
            &previews,
            preview_project.as_ref(),
            (mask_neighbors && moving).then_some(incoming_count),
        );
        ui.ctx().set_cursor_icon(
            if drag.mode == ClipDragMode::Move
                && (previews.is_empty() || previews.iter().any(|preview| !preview.valid))
            {
                egui::CursorIcon::NotAllowed
            } else if drag.duplicate {
                egui::CursorIcon::Copy
            } else if drag.mode == ClipDragMode::Move {
                egui::CursorIcon::Grabbing
            } else {
                egui::CursorIcon::ResizeHorizontal
            },
        );
    }

    fn paint_placement_preview(
        &self,
        ui: &egui::Ui,
        viewport: Rect,
        previews: &[ClipPreview],
        project: Option<&daw_core::Project>,
        neighbor_start: Option<usize>,
    ) {
        if let Some(start) = neighbor_start {
            self.mask_neighbor_previews(ui, viewport, &previews[start..]);
        }
        self.paint_preview_clips_from_project(ui, viewport, previews, project, neighbor_start);
    }
    fn paint_preview_clips(&self, ui: &egui::Ui, viewport: Rect, previews: &[ClipPreview]) {
        self.paint_preview_clips_from_project(ui, viewport, previews, None, Some(0));
    }
    fn paint_preview_clips_from_project(
        &self,
        ui: &egui::Ui,
        viewport: Rect,
        previews: &[ClipPreview],
        project: Option<&daw_core::Project>,
        neighbor_start: Option<usize>,
    ) {
        for (index, preview) in previews.iter().enumerate() {
            if preview.removed {
                continue;
            }
            let track_color = self
                .session
                .project
                .tracks
                .get(preview.track_index)
                .map_or_else(
                    || daw_core::default_track_color(preview.track_index),
                    |track| track.color,
                );
            let Some(lane) = self.preview_lane(preview) else {
                continue;
            };
            let block = self.clip_block(lane, &preview.clip, preview.clip.start_frame);
            let viewport = if preview.track_index >= self.session.project.tracks.len() {
                self.timeline_bounds
            } else {
                viewport
            };
            let painter = ui.painter_at(viewport.intersect(lane));
            let source = project
                .and_then(|p| p.assets.iter().find(|a| a.id == preview.clip.asset_id))
                .and_then(|asset| {
                    asset
                        .midi_pattern
                        .as_ref()
                        .map(PreparedClipSource::Midi)
                        .or_else(|| asset.beat_pattern.as_ref().map(PreparedClipSource::Beat))
                });
            if neighbor_start.is_some_and(|start| index >= start) {
                self.paint_clip(
                    &painter,
                    track_color,
                    block,
                    &preview.clip,
                    false.into(),
                    source,
                );
            } else {
                paint_clip_drag_ghost(&painter, block, preview.valid, |ghost| {
                    self.paint_clip(
                        ghost,
                        track_color,
                        block,
                        &preview.clip,
                        clip_paint::ClipAppearance::Ghost,
                        source,
                    );
                });
            }
        }
    }
    fn finish_clip_drag(&mut self, ui: &mut egui::Ui) {
        self.finish_clip_drag_in_view(ui);
        if self.drag.is_none() {
            self.content_clip_drag = false;
            self.timeline_editor.sample_drop_context = None;
        }
    }
    fn finish_clip_drag_in_view(&mut self, ui: &mut egui::Ui) {
        if !ui.is_enabled()
            || !self.edit_environment_available()
            || !ui.input(|input| input.focused)
            || ui.input(|input| input.key_pressed(egui::Key::Escape))
        {
            self.drag = None;
            return;
        }
        if self.drag.is_some() && self.content_clip_drag != self.midi_editor.content_active {
            return;
        }
        if self
            .drag
            .as_ref()
            .is_some_and(|d| matches!(d.mode, ClipDragMode::Fade { .. }))
        {
            if ui.input(|input| input.pointer.button_released(egui::PointerButton::Primary)) {
                let drag = self.drag.take().unwrap();
                let commands = self.fade_drag_edits(&drag, ui.ctx());
                if !commands.is_empty() {
                    self.edit(Edit::Batch(commands));
                }
            }
            return;
        }
        let beat_editor = self.beat_sample_editor_context();
        if ui.input(|input| input.pointer.button_released(egui::PointerButton::Primary))
            && let Some(drag) = self.drag.take()
            && drag.mode != ClipDragMode::Body
        {
            let pointer = ui
                .input(|input| input.pointer.latest_pos())
                .unwrap_or(drag.origin);
            if drag.mode == ClipDragMode::Move {
                if let Some(subtrack) = self.beat_sample_drop {
                    if drag.clips.len() > 1 {
                        self.fail("Drop one audio clip onto a beat subtrack");
                        return;
                    }
                    if let Some((track, active_clip)) = beat_editor {
                        if let Some(id) = active_clip {
                            self.select_clip(id, track, false);
                        } else {
                            self.select_track(track, false);
                            self.selected_clip = None;
                            self.selected_clips.clear();
                        }
                    }
                    let session = self.session.clone();
                    let clip = drag.clip;
                    self.run_sampler_job("Preparing sample", move |cancel| {
                        session
                            .with_beat_sampler_clip(subtrack, &clip, &|| {
                                cancel.load(Ordering::Relaxed)
                            })
                            .map_err(|e| e.to_string())
                    });
                    return;
                }
                if let Some(target) = self.sampler_unit_drop_target(pointer) {
                    if drag.clips.len() > 1 {
                        self.fail("Drop one audio clip onto Sampler or Granulizer");
                        return;
                    }
                    let session = self.session.clone();
                    let clip = drag.clip.clone();
                    self.run_sampler_job("Preparing sample", move |cancel| {
                        session
                            .with_sampler_clip_cancellable(target.0, target.1, &clip, &|| {
                                cancel.load(Ordering::Relaxed)
                            })
                            .map_err(|e| e.to_string())
                    });
                    return;
                }
                if self.view_mode == ViewMode::Instrument {
                    return;
                }
                let previews = self
                    .move_group_preview(&drag, pointer, musical_time::snap_bypassed(ui))
                    .unwrap_or_default();
                self.finish_clip_move(&drag, previews);
                // The lanes were already painted. Present the resolved placement in this frame.
                ui.ctx().request_discard("Paint released clip placement");
                return;
            }
            if drag.mode.resize_edge().is_some() {
                self.finish_clip_resize(&drag, pointer, musical_time::snap_bypassed(ui));
                return;
            }
            if matches!(
                drag.mode,
                ClipDragMode::StretchLeft | ClipDragMode::StretchRight
            ) {
                self.finish_clip_stretch(&drag, pointer, musical_time::snap_bypassed(ui));
                return;
            }
            if let Some(preview) =
                self.clip_drag_preview(&drag, pointer, musical_time::snap_bypassed(ui))
            {
                let c = preview.clip;
                if preview.track == drag.track
                    && (
                        c.start_frame,
                        c.source_offset_frame,
                        c.length_frames,
                        c.repeat,
                    ) == (
                        drag.clip.start_frame,
                        drag.clip.source_offset_frame,
                        drag.clip.length_frames,
                        drag.clip.repeat,
                    )
                {
                    return;
                }
                self.edit(Edit::Place {
                    clip_id: c.id,
                    track_id: preview.track,
                    start: c.start_frame,
                    offset: c.source_offset_frame,
                    length: c.length_frames,
                    repeat: c.repeat,
                });
            }
        }
    }
    fn lane(
        &mut self,
        ui: &mut egui::Ui,
        track: &daw_core::Track,
        panel: Rect,
        separator_depth: Option<usize>,
    ) {
        let track_id = track.id;
        let (rect, _) = ui.allocate_exact_size(
            Vec2::new(ui.available_width(), self.track_row_height()),
            Sense::hover(),
        );
        // Use the laid-out panel bounds rather than a separately centered lane height.
        let rect = Rect::from_min_max(
            Pos2::new(rect.left(), panel.top()),
            Pos2::new(rect.right(), panel.bottom()),
        );
        self.create_midi_pattern_in_empty_lane(ui, track, rect);
        self.lane_bounds.insert(track_id, rect);
        let painter = ui.painter_at(rect);
        let background = if self.track_selected(track_id) {
            theme::selected_track_background(ui.ctx())
        } else {
            theme::palette(ui.ctx()).background
        };
        painter.rect_filled(rect, 0.0, background);
        self.paint_grid(&painter, rect);
        // Keep row separators below clip shells and their selection outlines.
        let row = Rect::from_min_max(
            Pos2::new(rect.left() - TIMELINE_HEADER_SPAN, rect.top()),
            rect.max,
        );
        // Every row owns one bottom separator, independent of list position.
        // Its inset follows the next row so expanded hierarchy gutters stay open.
        // The final Return shares its bottom line with the pinned Master boundary.
        if let Some(depth) = separator_depth {
            panels::GroupPanel::row_dividers(ui, row, depth, false, true);
        }
        for clip in &track.clips {
            let block = self.clip_block(rect, clip, clip.start_frame);
            if !block.intersects(rect) {
                continue;
            }
            let selected = self.clip_selected(clip.id);
            let mut clip_painter = painter.clone();
            if self.drag_feedback.active()
                && self.drag.as_ref().is_some_and(|drag| {
                    !matches!(drag.mode, ClipDragMode::Body | ClipDragMode::Fade { .. })
                        && !drag.duplicate
                        && (drag.clip.id == clip.id
                            || drag.clips.iter().any(|entry| entry.clip.id == clip.id))
                })
            {
                clip_painter.multiply_opacity(0.35);
            }
            self.paint_clip(
                &clip_painter,
                track.color,
                block,
                clip,
                selected.into(),
                None,
            );
            self.clip_lane_interaction(ui, track_id, clip, block, rect);
        }
        let x = rect.left()
            + ((self
                .session
                .project
                .seconds(self.session.project.transport.playhead_frame)
                - self.scroll) as f32)
                * self.zoom;
        if x >= rect.left() && x <= rect.right() {
            painter.line_segment(
                [Pos2::new(x, rect.top()), Pos2::new(x, rect.bottom())],
                Stroke::new(1.0_f32, theme::accent(ui.ctx())),
            );
        }
    }
    fn dialogs(&mut self, ctx: &egui::Context) {
        self.maintain_arrangement_dialog(ctx);
        self.sync_project_prompt();
        if self.settings_open && !self.native_settings_visible() && !self.settings_root_prompt() {
            self.draw_application_settings(ctx, None);
        }
        // A Refresh click can start discovery after this frame's receiver poll.
        if self.audio_devices.busy() {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
        if self.native_project_prompt().is_none() {
            self.draw_project_prompt(ctx, None);
        }
        self.finish_collection_dialog(ctx);
    }
}

#[cfg(test)]
mod tests {
    pub(super) fn compact_instrument_buses(instrument: &mut daw_core::InstrumentSettings) {
        instrument.main.collapsed = true;
        instrument.lfo_lane.collapsed = true;
        instrument.envelope_lane.collapsed = true;
    }

    /// Use the visible title, below the power hit area, in short compact shells.
    fn unit_title_point(header: Rect) -> Pos2 {
        Pos2::new(
            header.center().x,
            header
                .center()
                .y
                .max(header.top() + 33.0)
                .min(header.bottom() - 5.0),
        )
    }
    fn unit_slot_point(slot: Rect) -> Pos2 {
        Pos2::new(
            slot.left() + 12.0,
            slot.center()
                .y
                .max(slot.top() + 45.0)
                .min(slot.bottom() - 17.0),
        )
    }
    fn unit_panel(ctx: &egui::Context, header: Rect) -> Rect {
        unit_geometry(ctx, header).1
    }
    fn unit_modulation_point(ctx: &egui::Context, header: Rect) -> Pos2 {
        let right = unit_geometry(ctx, header).2;
        Pos2::new(right.center().x, right.top() + panels::HEADER_HEIGHT * 0.5)
    }
    fn unit_geometry(ctx: &egui::Context, header: Rect) -> (Rect, Rect, Rect) {
        ctx.data(|d| {
            d.get_temp::<(u64, Vec<(Rect, Rect, Rect)>)>(egui::Id::new("unit-test-geometry"))
        })
        .unwrap()
        .1
        .into_iter()
        .rev()
        .find(|(h, _, _)| *h == header)
        .unwrap_or_else(|| panic!("Missing unit geometry for {header:?}"))
    }
    mod arrangement;
    mod audio_editor;
    mod background_audio;
    mod beat;
    #[path = "bounce.rs"]
    mod bounce_tests;
    mod chords;
    mod clip_duplication;
    mod clip_fades;
    mod clip_menu;
    mod clip_merge;
    mod clip_portion;
    mod clip_settings;
    mod clip_split;
    mod component_transfer;
    mod compressed_import;
    mod editor_delete;
    mod editor_marquee;
    mod editor_transients;
    mod editor_viewport;
    mod effects;
    mod envelope_units;
    mod exciter;
    mod filter;
    mod group_looping;
    mod group_stretch;
    mod history;
    mod instrument_catalog;
    mod instrument_lane_toolbar;
    mod instrument_main;
    mod layer_meters;
    mod lfo;
    mod macros;
    mod menu_shortcuts;
    mod midi;
    mod midi_pattern_gestures;
    mod mixer;
    mod mixer_beat;
    mod modulation_lanes;
    mod multiband_compressor;
    mod multiband_eq_reorder;
    mod normalize;
    mod placement_overwrite;
    mod project_settings;
    mod resize_neighbors;
    mod sampler;
    mod saving;
    mod separation;
    mod source_output_meters;
    mod track_groups;
    mod track_header;
    mod track_sends;
    mod track_shortcuts;
    mod transport;
    mod trim_boundary;
    mod unit_power;
    mod view_panels;
    #[cfg(target_os = "windows")]
    mod windows_titlebar;
    mod workflow_evidence;
    use super::*;

    fn fixture() -> (DawUi, Id) {
        // Existing gesture fixtures exercise expanded tracks; compact tracks have dedicated coverage.
        let mut app = DawUi {
            timeline_track_size: 2.0,
            ..Default::default()
        };
        app.effects_catalog.expand_folders();
        let track = app.session.project.add_track().unwrap();
        let asset = Id::new_v4();
        app.session.project.assets.push(daw_core::Asset {
            midi_pattern: None,
            rendered_audio: None,
            compound_audio: None,
            beat_pattern: None,
            id: asset,
            name: "Missing".into(),
            source: daw_core::Source {
                kind: "external".into(),
                path: std::env::temp_dir()
                    .join(format!("daw-missing-{}.wav", Id::new_v4()))
                    .to_string_lossy()
                    .into_owned(),
                storage: None,
                path_kind: "absolute".into(),
            },
            source_metadata: daw_core::SourceMetadata {
                sample_rate_hz: 48000,
                channels: 2,
                sample_format: "pcm_int".into(),
                bits_per_sample: 16,
            },
            decoded_frame_count: 480000,
        });
        app.session.project.tracks[0].clips.push(Clip {
            channels: Default::default(),
            fades: Default::default(),
            reversed: false,
            muted: false,
            stretch: None,
            id: Id::new_v4(),
            asset_id: asset,
            name: "Test".into(),
            color: None,
            start_frame: 0,
            source_offset_frame: 0,
            length_frames: 480000,
            repeat: None,
            gain_db: 0.0,
            transpose: 0,
        });
        // This fixture represents an opened project with a verified missing source.
        app.session
            .prepare_project_audio(&|| false, &|_, _| {})
            .unwrap();
        (app, track)
    }
    fn multi_clip_fixture() -> (DawUi, [Id; 3], [Id; 3]) {
        let (mut app, first) = fixture();
        let second = app.session.project.add_track().unwrap();
        let third = app.session.project.add_track().unwrap();
        let a = &mut app.session.project.tracks[0].clips[0];
        a.name = "A".into();
        a.start_frame = frames(2.0);
        a.length_frames = frames(0.5);
        let a = a.clone();
        let b = Clip {
            id: Id::new_v4(),
            name: "B".into(),
            start_frame: frames(5.0),
            source_offset_frame: frames(0.25),
            length_frames: frames(0.75),
            ..a.clone()
        };
        let c = Clip {
            id: Id::new_v4(),
            name: "C".into(),
            start_frame: frames(3.0),
            source_offset_frame: frames(0.125),
            repeat: Some(daw_core::ClipLoop {
                length_frames: frames(0.25),
                phase_frame: frames(0.0625),
            }),
            color: Some(daw_core::RgbColor {
                r: 20,
                g: 80,
                b: 160,
            }),
            ..a.clone()
        };
        let ids = [a.id, b.id, c.id];
        app.session.project.tracks[0].clips.push(b);
        app.session.project.tracks[1].clips.push(c);
        (app, [first, second, third], ids)
    }

    #[test]
    fn theme_switches_painted_surfaces_and_text_without_changing_project_or_clip_colors() {
        let (mut app, track) = fixture();
        let source = TestWav::new();
        let audio = daw_media::decode_wav(&source.0).unwrap();
        let clip = app.session.project.tracks[0].clips[0].clone();
        app.session.audio.insert(clip.asset_id, audio);
        app.select_clip(clip.id, track, false);
        let before = format!("{:?}", app.session.project);
        let ctx = context();
        let mut initial_lane = None;
        for color_theme in [
            settings::ColorTheme::Dark,
            settings::ColorTheme::Light,
            settings::ColorTheme::Dark,
        ] {
            let settings = settings::AppSettings {
                theme: color_theme,
                accent: settings::AccentColor::Teal,
                ..Default::default()
            };
            app.set_settings(&ctx, settings.clone());
            frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
            let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
            let clip_colors = clip_surface(&ctx, app.session.project.tracks[0].color, clip.color);
            let palette = theme::palette(&ctx);
            let lane = app.lane_bounds[&track];
            if let Some(initial) = initial_lane {
                assert_eq!(lane, initial);
            }
            initial_lane = Some(lane);
            for fill in [
                palette.background,
                palette.panel,
                palette.input,
                clip_colors.body,
                clip_colors.header,
            ] {
                assert!(
                    shapes
                        .iter()
                        .any(|s| matches!(&s.shape, egui::Shape::Rect(r) if r.fill == fill)),
                    "Missing fill {fill:?} in {color_theme:?}"
                );
            }
            for label in ["Audio 1", "Master"] {
                assert!(shapes.iter().any(|s| matches!(&s.shape, egui::Shape::Text(t)
                    if t.galley.text() == label && (t.fallback_color == palette.text
                        || t.galley.job.sections.iter().all(|section| section.format.color == palette.text)))),
                    "Missing {label} in {color_theme:?}");
            }

            assert!(shapes.iter().any(|s| matches!(&s.shape, egui::Shape::Text(t) if t.galley.text() == "Test" && t.fallback_color == clip_colors.text)));
            assert!(shapes.iter().any(|s| matches!(&s.shape, egui::Shape::LineSegment {stroke, ..} if stroke.color == palette.grid)));
            assert!(shapes.iter().any(|s| matches!(&s.shape, egui::Shape::LineSegment {stroke, ..} if stroke.color == clip_colors.waveform)));
            assert!(!has_preview_outline(
                &shapes,
                app.clip_block(lane, &clip, 0),
                clip_colors.header
            ));
            assert_eq!(format!("{:?}", app.session.project), before);
            assert!(!app.dirty);
        }
        app.set_settings(
            &ctx,
            settings::AppSettings {
                theme: settings::ColorTheme::Light,
                ..Default::default()
            },
        );
        app.session.audio.clear();
        let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
        assert!(
            shapes.iter().any(
                |s| matches!(&s.shape, egui::Shape::Rect(r) if r.fill == theme::LIGHT.missing)
            )
        );
        assert!(shapes.iter().any(|s| matches!(&s.shape, egui::Shape::Text(t) if t.galley.text() == "Test" && t.fallback_color == theme::LIGHT.text)));
        app.open_settings();
        assert!(!app.file_action_enabled(FileAction::New));
        assert_eq!(app.settings().theme, settings::ColorTheme::Light);
    }

    #[test]
    fn settings_block_project_actions_and_accent_changes_survive_project_replacement() {
        let (mut app, track) = fixture();
        let ctx = context();
        let clip = app.session.project.tracks[0].clips[0].id;
        app.select_clip(clip, track, false);
        let before = format!("{:?}", app.session.project);
        let settings = settings::AppSettings {
            accent: settings::AccentColor::Teal,
            ..Default::default()
        };
        app.set_settings(&ctx, settings.clone());
        let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
        let color = settings.accent.color();
        let block = app.clip_block(
            app.lane_bounds[&track],
            &app.session.project.tracks[0].clips[0],
            0,
        );
        assert!(!has_preview_outline(
            &shapes,
            block,
            clip_paint::header_colors(&ctx, theme::ClipColors::default(), true, true).header
        ));
        assert!(shapes.iter().any(|shape| matches!(&shape.shape, egui::Shape::Path(path) if path.stroke.color == egui::epaint::ColorMode::Solid(color))));
        assert!(!app.dirty);
        app.open_settings();
        assert!(app.settings_open);
        assert!(!app.file_action_enabled(FileAction::New));
        assert!(!app.clip_action_enabled(ClipAction::Copy, &ctx));
        app.perform_file_action(FileAction::New);
        frame(
            &mut app,
            &ctx,
            vec![egui::Event::Key {
                key: egui::Key::Space,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Default::default(),
            }],
        );
        assert!(app.output.is_none());
        assert!(app.error.is_none());
        assert_eq!(format!("{:?}", app.session.project), before);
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
        assert!(!app.settings_open);
        app.perform_file_action(FileAction::New);
        assert!(app.session.project.tracks.is_empty());
        assert_eq!(app.settings(), settings);
        assert_eq!(theme::accent(&ctx), color);
    }

    #[test]
    fn settings_file_menu_shortcut_and_native_dispatch_use_the_same_guard() {
        let mut app = DawUi::default();
        let ctx = context();
        let shortcut = DawUi::settings_shortcut();
        let event = || egui::Event::Key {
            key: shortcut.logical_key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: shortcut.modifiers,
        };
        frame(&mut app, &ctx, vec![event()]);
        assert!(app.settings_open);
        app.settings_open = false;
        app.use_native_menu();
        frame(&mut app, &ctx, vec![event()]);
        assert!(!app.settings_open);
        app.open_settings();
        assert!(app.settings_open);
        app.settings_open = false;
        let (_sender, receiver) = mpsc::channel();
        app.job = Some(receiver);
        app.open_settings();
        assert!(!app.settings_open);
        app.job = None;
        app.export_dialog = Some(export_dialog::Draft::new(
            app.export_request(ExportSettings::default()),
            app.session.project.end(),
        ));
        app.open_settings();
        assert!(!app.settings_open);
        app.export_dialog = None;
        let mut shapes = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(900.0, 700.0))),
                ..Default::default()
            },
            |ui| app.file_menu(ui),
        );
        shapes.textures_delta.clear();
        assert!(shapes.shapes.iter().any(|shape| matches!(&shape.shape, egui::Shape::Text(text) if text.galley.text() == "Settings…")));
    }

    #[test]
    fn modified_clip_edges_stretch_with_preview_snap_and_background_commit() {
        for left in [false, true] {
            for header in [false, true] {
                let (mut app, track) = fixture();
                app.session.project.assets[0].decoded_frame_count = frames(2.0);
                let clip = &mut app.session.project.tracks[0].clips[0];
                clip.start_frame = frames(2.0);
                clip.source_offset_frame = frames(0.5);
                clip.length_frames = frames(1.13);
                let original = clip.clone();
                let samples = std::sync::Arc::new(vec![[0.2, -0.2]; frames(2.0) as usize]);
                app.session.audio.insert(
                    clip.asset_id,
                    daw_media::AudioData {
                        disk: None,
                        sample_rate_hz: daw_core::SAMPLE_RATE,
                        samples: samples.clone(),
                        peaks: std::sync::Arc::new(vec![[[-0.2, 0.2]; 2]; 375]),
                        metadata: app.session.project.assets[0].source_metadata.clone(),
                    },
                );
                let ctx = context();
                frame(&mut app, &ctx, vec![]);
                let lane = app.lane_bounds[&track];
                let block = app.clip_block(lane, &original, original.start_frame);
                let origin = Pos2::new(
                    if left {
                        block.left() + 1.0
                    } else {
                        block.right() - 1.0
                    },
                    block.top() + if header { 10.0 } else { 40.0 },
                );
                let modifiers = egui::Modifiers {
                    alt: cfg!(target_os = "macos"),
                    ctrl: !cfg!(target_os = "macos"),
                    ..Default::default()
                };
                let target = if left { 1.751 } else { 4.251 };
                let old_edge = if left { 2.0 } else { 3.13 };
                let end = origin + Vec2::new((target - old_edge) * app.zoom, 0.0);
                let event_button = |pos, pressed| egui::Event::PointerButton {
                    pos,
                    pressed,
                    button: egui::PointerButton::Primary,
                    modifiers,
                };
                frame(
                    &mut app,
                    &ctx,
                    vec![
                        egui::Event::ModifiersChanged(modifiers),
                        egui::Event::PointerMoved(origin),
                        event_button(origin, true),
                    ],
                );
                let shapes = frame_shapes(
                    &mut app,
                    &ctx,
                    vec![egui::Event::PointerMoved(end)],
                    Vec2::new(1280.0, 800.0),
                );
                let drag = app.drag.as_ref().unwrap();
                assert_eq!(
                    drag.mode,
                    if left {
                        ClipDragMode::StretchLeft
                    } else {
                        ClipDragMode::StretchRight
                    }
                );
                assert!(!drag.duplicate);
                let preview = app.clip_drag_preview(drag, end, false).unwrap();
                let free = app.clip_drag_preview(drag, end, true).unwrap();
                assert!(preview.valid);
                assert_ne!(preview.clip.length_frames, free.clip.length_frames);
                assert_eq!(
                    if left {
                        preview.clip.start_frame
                    } else {
                        preview.clip.end()
                    },
                    frames(if left { 1.75 } else { 4.25 })
                );
                assert!(has_preview_outline(
                    &shapes,
                    app.clip_block(lane, &preview.clip, preview.clip.start_frame),
                    theme::accent(&ctx)
                ));
                assert_eq!(app.session.project.tracks[0].clips[0].stretch, None);
                assert!(!app.dirty);
                frame(&mut app, &ctx, vec![event_button(end, false)]);
                assert!(app.job.is_some());
                assert_eq!(
                    app.session.project.tracks[0].clips[0].length_frames,
                    original.length_frames
                );
                wait_for_save(&mut app);
                let placed = &app.session.project.tracks[0].clips[0];
                assert_eq!(placed.stretch, preview.clip.stretch);
                assert_eq!(placed.length_frames, preview.clip.length_frames);
                assert_eq!(placed.start_frame, preview.clip.start_frame);
                assert_eq!(placed.repeat, None);
                assert_eq!(app.session.project.tracks[0].clips.len(), 1);
                assert!(std::sync::Arc::ptr_eq(
                    &app.session.audio[&placed.asset_id].samples,
                    &samples
                ));
                assert!(app.session.audio_for_clip(placed).is_some());
                assert!(app.dirty);
                assert!(app.error.is_none());
                app.session.project.validate().unwrap();
                let trim = Drag {
                    clip: placed.clone(),
                    mode: ClipDragMode::TrimRight,
                    origin: end,
                    track,
                    duplicate: false,
                    edge_mode: None,
                    linked_boundary: false,
                    clips: vec![],
                };
                let restored = app
                    .clip_drag_preview(&trim, end + Vec2::new(2000.0, 0.0), true)
                    .unwrap();
                assert_eq!(
                    restored.clip.source_offset_frame + restored.clip.length_frames,
                    placed.source_length(frames(2.0)).unwrap()
                );
            }
        }
    }

    #[test]
    fn stretch_preview_clamps_start_and_ratio_and_trims_overlap_without_a_job() {
        let (mut app, track) = fixture();
        let original = app.session.project.tracks[0].clips[0].clone();
        app.lane_bounds.insert(
            track,
            Rect::from_min_size(Pos2::ZERO, Vec2::new(1000.0, ROW_HEIGHT)),
        );
        let drag = Drag {
            clip: original.clone(),
            mode: ClipDragMode::StretchLeft,
            origin: Pos2::ZERO,
            track,
            duplicate: false,
            edge_mode: None,
            linked_boundary: false,
            clips: vec![],
        };
        let left = app
            .clip_drag_preview(&drag, Pos2::new(-1000.0, 0.0), true)
            .unwrap();
        assert_eq!(left.clip.start_frame, 0);
        assert_eq!(left.clip.length_frames, original.length_frames);
        let right = Drag {
            mode: ClipDragMode::StretchRight,
            ..drag
        };
        let largest = app
            .clip_drag_preview(&right, Pos2::new(1e7, 0.0), true)
            .unwrap();
        assert_eq!(largest.clip.length_frames, original.length_frames * 8);
        let smallest = app
            .clip_drag_preview(&right, Pos2::new(-1e7, 0.0), true)
            .unwrap();
        assert_eq!(smallest.clip.length_frames, original.length_frames / 8);
        app.session.project.tracks[0].clips.push(Clip {
            id: Id::new_v4(),
            start_frame: original.end(),
            ..original.clone()
        });
        let overlap = app
            .clip_drag_preview(&right, Pos2::new(70.0, 0.0), true)
            .unwrap();
        assert!(overlap.valid);
        let previews = app.clip_drag_previews(&right, Pos2::new(70.0, 0.0), true);
        assert_eq!(previews.len(), 2);
        assert_eq!(previews[1].clip.start_frame, overlap.clip.end());
        assert!(app.job.is_none());
        assert!(!app.dirty);
    }

    #[test]
    fn stretch_cancel_and_processing_failure_keep_the_original_clip() {
        for cancel in [true, false] {
            let (mut app, track) = fixture();
            let clip = &mut app.session.project.tracks[0].clips[0];
            clip.length_frames = frames(0.5);
            let original = clip.clone();
            app.session.audio.insert(
                clip.asset_id,
                daw_media::AudioData {
                    disk: None,
                    sample_rate_hz: daw_core::SAMPLE_RATE,
                    samples: std::sync::Arc::new(vec![[f32::NAN; 2]; 24000]),
                    peaks: std::sync::Arc::new(vec![]),
                    metadata: app.session.project.assets[0].source_metadata.clone(),
                },
            );
            let ctx = context();
            frame(&mut app, &ctx, vec![]);
            let block = app.clip_block(app.lane_bounds[&track], &original, original.start_frame);
            let origin = Pos2::new(block.right() - 1.0, block.top() + 40.0);
            let end = origin + Vec2::new(35.0, 0.0);
            let modifiers = egui::Modifiers {
                alt: cfg!(target_os = "macos"),
                ctrl: !cfg!(target_os = "macos"),
                ..Default::default()
            };
            frame(
                &mut app,
                &ctx,
                vec![
                    egui::Event::ModifiersChanged(modifiers),
                    egui::Event::PointerMoved(origin),
                    egui::Event::PointerButton {
                        pos: origin,
                        pressed: true,
                        button: egui::PointerButton::Primary,
                        modifiers,
                    },
                ],
            );
            frame(&mut app, &ctx, vec![egui::Event::PointerMoved(end)]);
            assert_eq!(app.drag.as_ref().unwrap().mode, ClipDragMode::StretchRight);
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
            frame(
                &mut app,
                &ctx,
                vec![egui::Event::PointerButton {
                    pos: end,
                    pressed: false,
                    button: egui::PointerButton::Primary,
                    modifiers,
                }],
            );
            if cancel {
                assert!(app.job.is_none());
            } else {
                wait_for_save(&mut app);
                assert!(app.error.as_ref().unwrap().contains("invalid samples"));
            }
            assert_eq!(
                format!("{:?}", app.session.project.tracks[0].clips[0]),
                format!("{original:?}")
            );
            assert!(app.session.stretched_audio.is_empty());
            assert!(!app.dirty);
        }
    }
    fn click_clip(app: &mut DawUi, ctx: &egui::Context, id: Id, shift: bool) {
        let (track, clip) = app
            .session
            .project
            .tracks
            .iter()
            .find_map(|track| {
                track
                    .clips
                    .iter()
                    .find(|clip| clip.id == id)
                    .map(|clip| (track.id, clip.clone()))
            })
            .unwrap();
        let block = app.clip_block(app.lane_bounds[&track], &clip, clip.start_frame);
        let point = Pos2::new(block.center().x, block.top() + 12.0);
        shift_frame(
            app,
            ctx,
            vec![egui::Event::PointerMoved(point), button(point, true)],
            shift,
        );
        shift_frame(app, ctx, vec![button(point, false)], shift);
        shift_frame(app, ctx, vec![], false);
    }
    fn select_group<const N: usize>(app: &mut DawUi, ctx: &egui::Context, ids: [Id; N]) {
        frame(app, ctx, vec![]);
        for (index, id) in ids.into_iter().enumerate() {
            click_clip(app, ctx, id, index != 0);
        }
        assert_eq!(app.selected_clips, HashSet::from(ids));
    }
    #[test]
    fn multiple_clips_select_with_shift_click_and_selection_box() {
        let (mut app, tracks, ids) = multi_clip_fixture();
        let ctx = context();
        frame(&mut app, &ctx, vec![]);
        click_clip(&mut app, &ctx, ids[0], false);
        click_clip(&mut app, &ctx, ids[1], true);
        assert_eq!(app.selected_clips, HashSet::from([ids[0], ids[1]]));
        click_clip(&mut app, &ctx, ids[0], true);
        assert_eq!(app.selected_clips, HashSet::from([ids[1]]));
        click_clip(&mut app, &ctx, ids[2], true);
        assert_eq!(app.selected_tracks, HashSet::from([tracks[0], tracks[1]]));
        assert_eq!(app.selected_track, Some(tracks[1]));
        click_clip(&mut app, &ctx, ids[2], true);
        assert_eq!(app.selected_tracks, HashSet::from([tracks[0]]));
        assert_eq!(app.selected_track, Some(tracks[0]));
        let start = app.lane_bounds[&tracks[0]].min + Vec2::new(35.0, 2.0);
        let end = Pos2::new(start.x + 245.0, app.lane_bounds[&tracks[1]].bottom() - 2.0);
        frame(
            &mut app,
            &ctx,
            vec![egui::Event::PointerMoved(start), button(start, true)],
        );
        frame(&mut app, &ctx, vec![egui::Event::PointerMoved(end)]);
        assert!(app.marquee.is_some());
        assert_eq!(app.selected_clips, HashSet::from([ids[0], ids[2]]));
        frame(&mut app, &ctx, vec![button(end, false)]);
        assert!(app.marquee.is_none());
        assert_eq!(app.selected_clips, HashSet::from([ids[0], ids[2]]));
        assert_eq!(app.selected_tracks, HashSet::from([tracks[0], tracks[1]]));
        let start = app.lane_bounds[&tracks[0]].min + Vec2::new(4.5 * 70.0, 2.0);
        let end = app.lane_bounds[&tracks[0]].min + Vec2::new(6.0 * 70.0, ROW_HEIGHT - 2.0);
        shift_frame(
            &mut app,
            &ctx,
            vec![egui::Event::PointerMoved(start), button(start, true)],
            true,
        );
        shift_frame(&mut app, &ctx, vec![egui::Event::PointerMoved(end)], true);
        shift_frame(&mut app, &ctx, vec![button(end, false)], true);
        shift_frame(&mut app, &ctx, vec![], false);
        assert_eq!(app.selected_clips, HashSet::from(ids));
        // The same accent outline follows every selected clip across tracks.
        let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
        for entry in app.selected_clip_snapshots() {
            let block = app.clip_block(
                app.lane_bounds[&entry.track],
                &entry.clip,
                entry.clip.start_frame,
            );
            assert!(
                shapes
                    .iter()
                    .any(|shape| matches!(&shape.shape, egui::Shape::Rect(rect)
                if rect.rect == block && rect.stroke == Stroke::new(2.0, theme::accent(&ctx))))
            );
        }
        assert!(!app.dirty);
        assert_eq!(app.session.project.transport.playhead_frame, 0);
        // Escape restores the selection that existed before a new box drag.
        let start = app.lane_bounds[&tracks[2]].min + Vec2::new(30.0, 2.0);
        let end = start + Vec2::new(80.0, 40.0);
        frame(
            &mut app,
            &ctx,
            vec![egui::Event::PointerMoved(start), button(start, true)],
        );
        frame(&mut app, &ctx, vec![egui::Event::PointerMoved(end)]);
        assert!(app.selected_clips.is_empty());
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
        assert_eq!(app.selected_clips, HashSet::from(ids));
        assert!(app.marquee.is_none());
        frame(&mut app, &ctx, vec![button(end, false)]);
        frame(
            &mut app,
            &ctx,
            vec![egui::Event::PointerMoved(start), button(start, true)],
        );
        frame(&mut app, &ctx, vec![egui::Event::PointerMoved(end)]);
        assert!(app.selected_clips.is_empty());
        assert!(!app.clip_action_enabled(ClipAction::Copy, &ctx));
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 800.0))),
                focused: false,
                ..Default::default()
            },
            |ui| app.show(ui),
        );
        output.textures_delta.clear();
        assert!(app.marquee.is_none());
        assert_eq!(app.selected_clips, HashSet::from(ids));
        frame(&mut app, &ctx, vec![button(end, false)]);
        click_clip(&mut app, &ctx, ids[0], false);
        assert_eq!(app.selected_clips, HashSet::from([ids[0]]));
        let empty = app.lane_bounds[&tracks[2]].min + Vec2::new(30.0, 40.0);
        frame(
            &mut app,
            &ctx,
            vec![egui::Event::PointerMoved(empty), button(empty, true)],
        );
        frame(&mut app, &ctx, vec![button(empty, false)]);
        assert!(app.selected_clips.is_empty());
        assert!(app.selected_clip.is_none());
    }
    #[test]
    fn shift_selection_box_toggles_against_the_original_selection() {
        let (mut app, tracks, ids) = multi_clip_fixture();
        let ctx = context();
        frame(&mut app, &ctx, vec![]);
        click_clip(&mut app, &ctx, ids[0], false);
        click_clip(&mut app, &ctx, ids[1], true);
        let before = format!("{:?}", app.session.project);
        let start = app.lane_bounds[&tracks[0]].min + Vec2::new(35.0, 2.0);
        let end = Pos2::new(start.x + 245.0, app.lane_bounds[&tracks[1]].bottom() - 2.0);
        shift_frame(
            &mut app,
            &ctx,
            vec![egui::Event::PointerMoved(start), button(start, true)],
            true,
        );
        shift_frame(&mut app, &ctx, vec![egui::Event::PointerMoved(end)], true);
        // A is removed, C is added, and B outside the box remains selected.
        assert_eq!(app.selected_clips, HashSet::from([ids[1], ids[2]]));
        for _ in 0..3 {
            shift_frame(&mut app, &ctx, vec![], true);
            assert_eq!(app.selected_clips, HashSet::from([ids[1], ids[2]]));
        }
        // Clips leaving the box return to their state at the start of this gesture.
        let small = start + Vec2::new(20.0, 20.0);
        shift_frame(&mut app, &ctx, vec![egui::Event::PointerMoved(small)], true);
        assert_eq!(app.selected_clips, HashSet::from([ids[0], ids[1]]));
        shift_frame(&mut app, &ctx, vec![egui::Event::PointerMoved(end)], true);
        shift_frame(&mut app, &ctx, vec![button(end, false)], true);
        assert_eq!(app.selected_clips, HashSet::from([ids[1], ids[2]]));
        assert!(app.marquee.is_none());
        shift_frame(&mut app, &ctx, vec![egui::Event::Copy], false);
        let copied: HashSet<_> = app
            .clip_clipboard
            .as_ref()
            .unwrap()
            .clips
            .iter()
            .map(|entry| entry.clip.id)
            .collect();
        assert_eq!(copied, HashSet::from([ids[1], ids[2]]));
        // A new Shift-drag over the same area toggles its members back.
        shift_frame(
            &mut app,
            &ctx,
            vec![egui::Event::PointerMoved(start), button(start, true)],
            true,
        );
        shift_frame(&mut app, &ctx, vec![egui::Event::PointerMoved(end)], true);
        shift_frame(&mut app, &ctx, vec![button(end, false)], true);
        assert_eq!(app.selected_clips, HashSet::from([ids[0], ids[1]]));
        // Toggling all selected members off also clears the primary selection.
        click_clip(&mut app, &ctx, ids[1], true);
        shift_frame(
            &mut app,
            &ctx,
            vec![egui::Event::PointerMoved(start), button(start, true)],
            true,
        );
        let first_row = Pos2::new(end.x, app.lane_bounds[&tracks[0]].bottom() - 2.0);
        shift_frame(
            &mut app,
            &ctx,
            vec![egui::Event::PointerMoved(first_row)],
            true,
        );
        shift_frame(&mut app, &ctx, vec![button(first_row, false)], true);
        assert!(app.selected_clips.is_empty());
        assert!(app.selected_clip.is_none());
        assert!(!app.clip_action_enabled(ClipAction::Copy, &ctx));
        assert_eq!(format!("{:?}", app.session.project), before);
        assert!(!app.dirty);
    }

    #[test]
    fn multiple_clip_copy_paste_resolves_collisions_and_rejects_invalid_ranges() {
        let (mut app, tracks, ids) = multi_clip_fixture();
        let source = TestWav::new();
        let audio = daw_media::decode_wav(&source.0).unwrap();
        let asset = app.session.project.tracks[0].clips[0].asset_id;
        app.session.audio.insert(asset, audio.clone());
        let ctx = context();
        select_group(&mut app, &ctx, ids);
        let original = app.selected_clip_snapshots();
        frame(&mut app, &ctx, vec![egui::Event::Copy]);
        let token = app.clip_clipboard.as_ref().unwrap().token.clone();
        assert_eq!(app.clip_clipboard.as_ref().unwrap().clips.len(), 3);
        assert!(!app.dirty);
        app.selected_track = Some(tracks[2]);
        let mut inserted_ids = HashSet::new();
        for start in [10.13, 20.25] {
            app.session.project.transport.playhead_frame = frames(start);
            frame(&mut app, &ctx, vec![egui::Event::Paste(token.clone())]);
            assert_eq!(app.session.project.tracks.len(), 4);
            assert_eq!(app.selected_clips.len(), 3);
            assert_eq!(app.selected_track, Some(tracks[2]));
            for entry in app.selected_clip_snapshots() {
                let source = original
                    .iter()
                    .find(|source| source.clip.name == entry.clip.name)
                    .unwrap();
                assert_eq!(entry.track_index, 2 + source.track_index);
                assert_eq!(
                    entry.clip.start_frame,
                    frames(start) + source.clip.start_frame - frames(2.0)
                );
                assert_eq!(
                    (
                        entry.clip.asset_id,
                        entry.clip.source_offset_frame,
                        entry.clip.length_frames,
                        entry.clip.repeat,
                        entry.clip.color
                    ),
                    (
                        source.clip.asset_id,
                        source.clip.source_offset_frame,
                        source.clip.length_frames,
                        source.clip.repeat,
                        source.clip.color
                    )
                );
                assert!(!ids.contains(&entry.clip.id));
                assert!(inserted_ids.insert(entry.clip.id));
            }
            assert!(app.dirty);
            assert!(app.error.is_none());
            assert_eq!(app.session.project.transport.playhead_frame, frames(start));
        }
        assert_eq!(app.session.project.assets.len(), 1);
        assert!(std::sync::Arc::ptr_eq(
            &app.session.audio[&asset].samples,
            &audio.samples
        ));
        // Pasting over C resolves its collision and creates needed tracks together.
        app.selected_track = Some(app.session.project.tracks[3].id);
        app.session.project.transport.playhead_frame = frames(11.13);
        app.dirty = false;
        frame(&mut app, &ctx, vec![egui::Event::Paste(token.clone())]);
        assert!(app.error.is_none());
        assert!(app.dirty);
        assert_eq!(app.session.project.tracks.len(), 5);
        assert_eq!(app.selected_clips.len(), 3);
        app.session.project.validate().unwrap();
        app.dirty = false;
        let selection = app.selected_clips.clone();
        app.session.project.transport.playhead_frame = u64::MAX - frames(1.0);
        let before = format!("{:?}", app.session.project);
        app.perform_clip_action(ClipAction::Paste, &ctx);
        assert!(app.error.is_some());
        assert_eq!(format!("{:?}", app.session.project), before);
        assert_eq!(app.selected_clips, selection);
        assert!(!app.dirty);
        assert_eq!(app.clip_clipboard.as_ref().unwrap().token, token);
    }
    #[test]
    fn empty_timeline_clip_drag_previews_and_creates_tracks() {
        fn frame(app: &mut DawUi, ctx: &egui::Context, events: Vec<egui::Event>) {
            frame_sized(app, ctx, events, Vec2::new(1600.0, 1000.0));
        }
        let wav = TestWav::new();
        let audio = daw_media::decode_wav(&wav.0).unwrap();
        for group in [false, true] {
            for duplicate in [false, true] {
                for shift in [false, true] {
                    for (zoom, scroll) in [(70.0, 0.0), (140.0, 1.0)] {
                        let (mut app, tracks, ids) = multi_clip_fixture();
                        // Preserve a gap between selected tracks when adding new rows.
                        let c = app.session.project.tracks[1].clips.pop().unwrap();
                        app.session.project.tracks[2].clips.push(c);
                        app.zoom = zoom;
                        app.scroll = scroll;
                        let asset = app.session.project.tracks[0].clips[0].asset_id;
                        app.session.audio.insert(asset, audio.clone());
                        let ctx = context();
                        if group {
                            select_group(&mut app, &ctx, ids);
                        } else {
                            frame(&mut app, &ctx, vec![]);
                            click_clip(&mut app, &ctx, ids[0], false);
                        }
                        frame(&mut app, &ctx, vec![]);
                        let originals = app.selected_clip_snapshots();
                        let before = format!("{:?}", app.session.project);
                        let block = app.clip_block(
                            app.lane_bounds[&tracks[0]],
                            &originals[0].clip,
                            originals[0].clip.start_frame,
                        );
                        let start = Pos2::new(block.center().x, block.top() + 12.0);
                        let end = Pos2::new(
                            start.x + 5.02 * zoom,
                            if zoom == 140.0 {
                                app.timeline_bounds.bottom() - 1.0
                            } else {
                                app.lane_bounds[&tracks[2]].bottom() + 100.0
                            },
                        );
                        assert!(app.timeline_bounds.contains(end));
                        frame(
                            &mut app,
                            &ctx,
                            vec![egui::Event::PointerMoved(start), button(start, true)],
                        );
                        let modifiers = egui::Modifiers {
                            alt: duplicate && cfg!(target_os = "macos"),
                            ctrl: duplicate && !cfg!(target_os = "macos"),
                            shift,
                            ..Default::default()
                        };
                        let shapes = frame_shapes(
                            &mut app,
                            &ctx,
                            vec![
                                egui::Event::ModifiersChanged(modifiers),
                                egui::Event::PointerMoved(end),
                            ],
                            Vec2::new(1600.0, 1000.0),
                        );
                        let previews =
                            app.clip_drag_previews(app.drag.as_ref().unwrap(), end, shift);
                        assert_eq!(previews.len(), originals.len());
                        let mut blocks = Vec::new();
                        for preview in &previews {
                            let source = originals
                                .iter()
                                .find(|source| source.clip.id == preview.clip.id)
                                .unwrap();
                            assert_eq!(preview.track_index, source.track_index + 3);
                            assert_eq!(preview.track, Id::nil());
                            assert!(preview.valid);
                            assert!(
                                preview.clip.start_frame.abs_diff(
                                    source.clip.start_frame
                                        + frames(if shift { 5.02 } else { 5.0 })
                                ) <= 1
                            );
                            let block = app.clip_block(
                                app.preview_lane(preview).unwrap(),
                                &preview.clip,
                                preview.clip.start_frame,
                            );
                            assert_eq!(
                                has_preview_outline(&shapes, block, theme::accent(&ctx)),
                                block.intersects(app.timeline_bounds),
                            );
                            let colors = clip_surface(
                                &ctx,
                                daw_core::default_track_color(preview.track_index),
                                preview.clip.color,
                            );
                            assert!(shapes.iter().any(|shape| matches!(&shape.shape, egui::Shape::Rect(rect)
                                if rect.rect == block && rect.fill == colors.body.gamma_multiply(0.75))));
                            blocks.push(block);
                        }
                        // Stationary hovering must not create tracks or modify clips.
                        frame(&mut app, &ctx, vec![]);
                        assert_eq!(format!("{:?}", app.session.project), before);
                        assert!(!app.dirty);
                        frame(
                            &mut app,
                            &ctx,
                            vec![egui::Event::PointerButton {
                                pos: end,
                                button: egui::PointerButton::Primary,
                                pressed: false,
                                modifiers,
                            }],
                        );
                        assert!(app.error.is_none());
                        assert!(app.dirty);
                        assert!(app.drag.is_none());
                        assert_eq!(app.session.project.tracks.len(), if group { 6 } else { 4 });
                        for index in 3..app.session.project.tracks.len() {
                            let track = &app.session.project.tracks[index];
                            assert_eq!(track.name, format!("Audio {}", index + 1));
                            assert_eq!(track.color, daw_core::default_track_color(index));
                        }
                        if group {
                            assert!(app.session.project.tracks[4].clips.is_empty());
                        }
                        let placed = app.selected_clip_snapshots();
                        assert_eq!(placed.len(), originals.len());
                        frame(&mut app, &ctx, vec![]);
                        for ((entry, preview), block) in placed.iter().zip(&previews).zip(blocks) {
                            let source = originals
                                .iter()
                                .find(|source| source.clip.id == preview.clip.id)
                                .unwrap();
                            assert_eq!(entry.track_index, preview.track_index);
                            assert_eq!(
                                entry.track,
                                app.session.project.tracks[entry.track_index].id
                            );
                            assert_eq!(
                                app.clip_block(
                                    app.lane_bounds[&entry.track],
                                    &entry.clip,
                                    entry.clip.start_frame
                                ),
                                block
                            );
                            let mut expected = preview.clip.clone();
                            expected.id = entry.clip.id;
                            assert_eq!(format!("{:?}", entry.clip), format!("{expected:?}"));
                            assert_eq!(entry.clip.id == source.clip.id, !duplicate);
                            assert_eq!(
                                app.session.project.tracks[source.track_index]
                                    .clips
                                    .iter()
                                    .any(|clip| clip.id == source.clip.id),
                                duplicate
                            );
                        }
                        assert_eq!(app.session.project.assets.len(), 1);
                        assert!(std::sync::Arc::ptr_eq(
                            &audio.samples,
                            &app.session.audio[&asset].samples
                        ));
                        app.session.project.validate().unwrap();
                    }
                }
            }
        }
    }
    #[test]
    fn empty_timeline_clip_drag_cancellation_and_failure_keep_tracks_unchanged() {
        for duplicate in [false, true] {
            for cancel in [false, true] {
                let (mut app, tracks, ids) = multi_clip_fixture();
                let ctx = context();
                select_group(&mut app, &ctx, ids);
                let clip = app.session.project.tracks[0].clips[0].clone();
                let block = app.clip_block(app.lane_bounds[&tracks[0]], &clip, clip.start_frame);
                let start = Pos2::new(block.center().x, block.top() + 12.0);
                let end = Pos2::new(
                    start.x + app.zoom,
                    app.lane_bounds[&tracks[2]].bottom() + 12.0,
                );
                frame(
                    &mut app,
                    &ctx,
                    vec![egui::Event::PointerMoved(start), button(start, true)],
                );
                let modifiers = egui::Modifiers {
                    alt: duplicate && cfg!(target_os = "macos"),
                    ctrl: duplicate && !cfg!(target_os = "macos"),
                    ..Default::default()
                };
                frame(
                    &mut app,
                    &ctx,
                    vec![
                        egui::Event::ModifiersChanged(modifiers),
                        egui::Event::PointerMoved(end),
                    ],
                );
                assert!(
                    app.clip_drag_previews(app.drag.as_ref().unwrap(), end, false)
                        .iter()
                        .all(|preview| preview.track_index >= 3)
                );
                let before = format!("{:?}", app.session.project);
                if !cancel {
                    // Force final validation to reject a member after staging new tracks.
                    app.drag.as_mut().unwrap().clips[0].clip.source_offset_frame = u64::MAX;
                }
                let mut output = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(Rect::from_min_size(
                            Pos2::ZERO,
                            Vec2::new(1280.0, 800.0),
                        )),
                        focused: !cancel,
                        events: vec![egui::Event::PointerButton {
                            pos: end,
                            button: egui::PointerButton::Primary,
                            pressed: false,
                            modifiers,
                        }],
                        ..Default::default()
                    },
                    |ui| app.show(ui),
                );
                output.textures_delta.clear();
                assert_eq!(format!("{:?}", app.session.project), before);
                assert_eq!(app.selected_clips, HashSet::from(ids));
                assert!(!app.dirty);
                assert!(app.drag.is_none());
                assert_eq!(app.error.is_some(), !cancel);
            }
        }
    }
    #[test]
    fn empty_timeline_clip_drag_can_return_to_existing_tracks_and_clamp_at_zero() {
        for new_track in [false, true] {
            let (mut app, tracks, ids) = multi_clip_fixture();
            let ctx = context();
            frame(&mut app, &ctx, vec![]);
            click_clip(&mut app, &ctx, ids[0], false);
            let clip = app.session.project.tracks[0].clips[0].clone();
            let block = app.clip_block(app.lane_bounds[&tracks[0]], &clip, clip.start_frame);
            let start = Pos2::new(block.center().x, block.top() + 12.0);
            let empty = Pos2::new(start.x, app.lane_bounds[&tracks[2]].bottom() + 12.0);
            frame(
                &mut app,
                &ctx,
                vec![egui::Event::PointerMoved(start), button(start, true)],
            );
            frame(&mut app, &ctx, vec![egui::Event::PointerMoved(empty)]);
            assert_eq!(
                app.clip_drag_previews(app.drag.as_ref().unwrap(), empty, false)[0].track_index,
                3
            );
            // The floating scrollbar no longer excludes a bottom strip from placement.
            assert_eq!(
                app.clip_drag_previews(
                    app.drag.as_ref().unwrap(),
                    Pos2::new(start.x, app.scrollbar_bounds.center().y),
                    false,
                )[0]
                .track_index,
                3
            );
            // Ruler, track controls, and outside the window cannot create tracks.
            for pointer in [
                Pos2::new(start.x, app.timeline_bounds.top() - 10.0),
                Pos2::new(TRACK_WIDTH - 10.0, empty.y),
                Pos2::new(1400.0, empty.y),
            ] {
                assert_eq!(
                    app.clip_drag_previews(app.drag.as_ref().unwrap(), pointer, false)[0]
                        .track_index,
                    0
                );
            }
            let end = if new_track {
                Pos2::new(app.timeline_bounds.left() + 1.0, empty.y)
            } else {
                Pos2::new(start.x, app.lane_bounds[&tracks[2]].top() + 12.0)
            };
            frame(&mut app, &ctx, vec![egui::Event::PointerMoved(end)]);
            let preview = app
                .clip_drag_previews(app.drag.as_ref().unwrap(), end, false)
                .remove(0);
            frame(&mut app, &ctx, vec![button(end, false)]);
            assert!(app.error.is_none());
            assert_eq!(
                app.session.project.tracks.len(),
                if new_track { 4 } else { 3 }
            );
            let placed = &app.session.project.tracks[preview.track_index].clips[0];
            assert_eq!(placed.id, clip.id);
            assert_eq!(
                placed.start_frame,
                if new_track { 0 } else { clip.start_frame }
            );
            assert_eq!(placed.start_frame, preview.clip.start_frame);
        }
    }
    #[test]
    fn group_waveform_trims_preview_and_commit_or_reject_as_one_edit() {
        // Cover both edges, snapping, source clamps independent of the dragged clip,
        // an empty shortest clip and cancellation.
        for left in [true, false] {
            for case in [0, 1, 2, 3, 5, 6] {
                let (mut app, tracks, ids) = multi_clip_fixture();
                app.session.project.assets[0].decoded_frame_count = frames(10.0);
                for track in &mut app.session.project.tracks {
                    for clip in &mut track.clips {
                        clip.repeat = None;
                        clip.source_offset_frame =
                            frames(if clip.id == ids[0] { 0.1 } else { 1.0 });
                    }
                }
                if !left && case == 1 {
                    app.session.project.tracks[0].clips[0].source_offset_frame = frames(9.4);
                }
                app.session.project.validate().unwrap();
                let ctx = context();
                select_group(&mut app, &ctx, ids);
                let original = format!("{:?}", app.session.project);
                let before = app.selected_clip_snapshots();
                let block = app.clip_block(
                    app.lane_bounds[&tracks[0]],
                    &before[0].clip,
                    before[0].clip.start_frame,
                );
                let start = Pos2::new(
                    if left {
                        block.left() + 1.0
                    } else {
                        block.right() - 1.0
                    },
                    block.top() + 40.0,
                );
                let amount = match case {
                    1 => -0.5, // expansion
                    2 => 0.5,  // equal to the shortest clip: reject
                    3 => 0.6,  // beyond the shortest clip: reject
                    6 => 0.23, // Shift bypasses nearby grid
                    _ => 0.23, // snaps to 0.25
                };
                let end = start + Vec2::new(if left { amount } else { -amount } * app.zoom, 0.0);
                frame(
                    &mut app,
                    &ctx,
                    vec![egui::Event::PointerMoved(start), button(start, true)],
                );
                let modifiers = egui::Modifiers {
                    shift: case != 0,
                    ..Default::default()
                };
                let shapes = frame_shapes(
                    &mut app,
                    &ctx,
                    vec![
                        egui::Event::ModifiersChanged(modifiers),
                        egui::Event::PointerMoved(end),
                    ],
                    Vec2::new(1280.0, 800.0),
                );
                let drag = app.drag.as_ref().unwrap();
                assert_eq!(drag.clips.len(), 3);
                let previews = app.clip_drag_previews(drag, end, modifiers.shift);
                assert_eq!(previews.len(), 3);
                let valid = !matches!(case, 2 | 3);
                assert!(
                    previews.iter().all(|preview| preview.valid == valid),
                    "left={left}, case={case}"
                );
                assert_eq!(format!("{:?}", app.session.project), original);
                assert!(!app.dirty);
                for (preview, source) in previews.iter().zip(&before) {
                    if valid {
                        let requested = frames(if case == 0 {
                            0.25
                        } else {
                            f64::from(amount.abs())
                        });
                        let actual = if case == 1 && source.clip.id == ids[0] {
                            frames(0.1)
                        } else {
                            requested
                        };
                        assert_eq!(
                            preview.clip.length_frames,
                            if amount < 0.0 {
                                source.clip.length_frames + actual
                            } else {
                                source.clip.length_frames - actual
                            }
                        );
                        assert_eq!(
                            preview.clip.start_frame,
                            if left {
                                if amount < 0.0 {
                                    source.clip.start_frame - actual
                                } else {
                                    source.clip.start_frame + actual
                                }
                            } else {
                                source.clip.start_frame
                            }
                        );
                        assert_eq!(
                            preview.clip.source_offset_frame,
                            if left {
                                if amount < 0.0 {
                                    source.clip.source_offset_frame - actual
                                } else {
                                    source.clip.source_offset_frame + actual
                                }
                            } else {
                                source.clip.source_offset_frame
                            }
                        );
                    }
                    assert!(has_preview_outline(
                        &shapes,
                        app.clip_block(
                            app.lane_bounds[&preview.track],
                            &preview.clip,
                            preview.clip.start_frame
                        ),
                        if valid {
                            theme::accent(&ctx)
                        } else {
                            theme::palette(&ctx).error
                        }
                    ));
                }
                if case == 5 {
                    frame(
                        &mut app,
                        &ctx,
                        vec![egui::Event::Key {
                            key: egui::Key::Escape,
                            physical_key: None,
                            pressed: true,
                            repeat: false,
                            modifiers,
                        }],
                    );
                }
                frame(
                    &mut app,
                    &ctx,
                    vec![egui::Event::PointerButton {
                        pos: end,
                        button: egui::PointerButton::Primary,
                        pressed: false,
                        modifiers,
                    }],
                );
                assert!(app.drag.is_none());
                assert_eq!(app.selected_clips, HashSet::from(ids));
                if valid && case != 5 {
                    for (placed, preview) in app.selected_clip_snapshots().iter().zip(&previews) {
                        assert_eq!(format!("{:?}", placed.clip), format!("{:?}", preview.clip));
                    }
                    assert!(app.dirty);
                } else {
                    assert_eq!(format!("{:?}", app.session.project), original);
                    assert!(!app.dirty);
                }
            }
        }
    }

    #[test]
    fn group_trim_clamped_and_stationary_releases_leave_project_clean() {
        for left in [true, false] {
            let (mut app, tracks, ids) = multi_clip_fixture();
            app.selected_clips = HashSet::from(ids);
            app.selected_clip = Some(ids[0]);
            // Repeated clips cannot expand with waveform-edge trimming.
            for clip in app
                .session
                .project
                .tracks
                .iter_mut()
                .flat_map(|track| &mut track.clips)
            {
                clip.repeat = Some(daw_core::ClipLoop {
                    length_frames: frames(0.25),
                    phase_frame: 0,
                });
            }
            let ctx = context();
            frame(&mut app, &ctx, vec![]);
            let original = format!("{:?}", app.session.project);
            let clips = app.selected_clip_snapshots();
            let drag = Drag {
                clip: clips[0].clip.clone(),
                track: tracks[0],
                mode: if left {
                    ClipDragMode::TrimLeft
                } else {
                    ClipDragMode::TrimRight
                },
                origin: Pos2::new(500.0, 100.0),
                duplicate: false,
                edge_mode: None,
                linked_boundary: false,
                clips,
            };
            for delta in [0.0, if left { -20.0 } else { 20.0 }] {
                app.finish_clip_resize(&drag, drag.origin + Vec2::new(delta, 0.0), true);
                assert_eq!(format!("{:?}", app.session.project), original);
                assert!(!app.dirty);
                assert!(app.error.is_none());
                assert_eq!(app.selected_clips, HashSet::from(ids));
            }
        }
    }

    #[test]
    fn clip_title_drag_moves_at_normal_and_narrow_zooms() {
        for (zoom, track_size, y) in [(70.0, 2.0, 9.0), (5.0, 2.0, 9.0), (5.0, 0.0, 16.0)] {
            let (mut app, track) = fixture();
            app.zoom = zoom;
            app.timeline_track_size = track_size;
            app.session.project.tracks[0].clips[0].length_frames = frames(1.0);
            let clip = app.session.project.tracks[0].clips[0].clone();
            let ctx = context();
            frame(&mut app, &ctx, vec![]);
            let lane = app.lane_bounds[&track];
            let block = app.clip_block(lane, &clip, clip.start_frame);
            assert_eq!(block.width(), zoom);
            let origin = Pos2::new(block.center().x, block.top() + y);
            let compact = app.compact_timeline_clip(block);
            for x in [block.left() + 0.5, block.right() - 0.5] {
                assert!(
                    ClipDragMode::at(block, Pos2::new(x, origin.y), compact)
                        .resize_edge()
                        .is_some()
                );
            }
            let target = origin + Vec2::new(zoom * 4.0, 0.0);
            frame(&mut app, &ctx, vec![egui::Event::PointerMoved(origin)]);
            frame(&mut app, &ctx, vec![button(origin, true)]);
            frame(&mut app, &ctx, vec![egui::Event::PointerMoved(target)]);
            assert_eq!(
                app.drag.as_ref().map(|drag| drag.mode),
                Some(ClipDragMode::Move),
                "zoom {zoom}, track size {track_size}"
            );
            assert_eq!(app.session.project.tracks[0].clips[0], clip);
            frame(&mut app, &ctx, vec![button(target, false)]);
            assert_eq!(
                app.session.project.tracks[0].clips[0].start_frame,
                frames(4.0)
            );
        }
    }

    #[test]
    fn multiple_clip_drag_move_and_duplicate_preserve_layout_and_preview() {
        for duplicate in [false, true] {
            for across_tracks in [false, true] {
                for shift in [false, true] {
                    let (mut app, tracks, ids) = multi_clip_fixture();
                    let ctx = context();
                    select_group(&mut app, &ctx, ids);
                    let original = app.selected_clip_snapshots();
                    let block = app.clip_block(
                        app.lane_bounds[&tracks[0]],
                        &original[0].clip,
                        original[0].clip.start_frame,
                    );
                    let start = Pos2::new(block.center().x, block.top() + 12.0);
                    let destination = tracks[usize::from(across_tracks)];
                    let end = Pos2::new(
                        start.x + 5.02 * app.zoom,
                        app.lane_bounds[&destination].top() + 12.0,
                    );
                    frame(
                        &mut app,
                        &ctx,
                        vec![egui::Event::PointerMoved(start), button(start, true)],
                    );
                    let modifiers = egui::Modifiers {
                        alt: duplicate && cfg!(target_os = "macos"),
                        ctrl: duplicate && !cfg!(target_os = "macos"),
                        shift,
                        ..Default::default()
                    };
                    let shapes = frame_shapes(
                        &mut app,
                        &ctx,
                        vec![
                            egui::Event::ModifiersChanged(modifiers),
                            egui::Event::PointerMoved(end),
                        ],
                        Vec2::new(1280.0, 800.0),
                    );
                    let drag = app.drag.as_ref().unwrap();
                    assert_eq!(drag.clips.len(), 3);
                    let previews = app.clip_drag_previews(drag, end, shift);
                    assert_eq!(previews.len(), 3);
                    for preview in &previews {
                        let source = original
                            .iter()
                            .find(|source| source.clip.id == preview.clip.id)
                            .unwrap();
                        let destination_index = source.track_index + usize::from(across_tracks);
                        assert_eq!(preview.track, tracks[destination_index]);
                        assert!(
                            preview.clip.start_frame.abs_diff(
                                source.clip.start_frame + frames(if shift { 5.02 } else { 5.0 })
                            ) <= 1
                        );
                        assert!(preview.valid);
                        let lane = app.lane_bounds[&preview.track];
                        let block = app.clip_block(lane, &preview.clip, preview.clip.start_frame);
                        assert_eq!(
                            has_preview_outline(&shapes, block, theme::accent(&ctx)),
                            block.intersects(lane),
                        );
                    }
                    assert_eq!(app.selected_clip_snapshots().len(), 3);
                    assert!(!app.dirty);
                    let release = egui::Event::PointerButton {
                        pos: end,
                        button: egui::PointerButton::Primary,
                        pressed: false,
                        modifiers,
                    };
                    frame(&mut app, &ctx, vec![release]);
                    assert!(app.drag.is_none());
                    assert_eq!(app.selected_clips.len(), 3);
                    for placed in app.selected_clip_snapshots() {
                        let source = original
                            .iter()
                            .find(|source| source.clip.name == placed.clip.name)
                            .unwrap();
                        let preview = previews
                            .iter()
                            .find(|preview| preview.clip.id == source.clip.id)
                            .unwrap();
                        assert_eq!(placed.track, preview.track);
                        assert_eq!(placed.clip.start_frame, preview.clip.start_frame);
                        assert_eq!(
                            (
                                placed.clip.name.as_str(),
                                placed.clip.asset_id,
                                placed.clip.source_offset_frame,
                                placed.clip.length_frames,
                                placed.clip.repeat,
                                placed.clip.color
                            ),
                            (
                                source.clip.name.as_str(),
                                source.clip.asset_id,
                                source.clip.source_offset_frame,
                                source.clip.length_frames,
                                source.clip.repeat,
                                source.clip.color
                            )
                        );
                        assert_eq!(ids.contains(&placed.clip.id), !duplicate);
                    }
                    assert_eq!(
                        app.session
                            .project
                            .tracks
                            .iter()
                            .map(|track| track.clips.len())
                            .sum::<usize>(),
                        if duplicate { 6 } else { 3 }
                    );
                    if duplicate {
                        for source in &original {
                            let saved = app.session.project.tracks[source.track_index]
                                .clips
                                .iter()
                                .find(|clip| clip.id == source.clip.id)
                                .unwrap();
                            assert_eq!(saved.start_frame, source.clip.start_frame);
                        }
                    }
                    assert!(app.dirty);
                    assert!(app.error.is_none());
                    app.session.project.validate().unwrap();
                }
            }
        }
    }
    #[test]
    fn multiple_clip_drag_collisions_clamping_and_focus_loss_are_atomic() {
        for duplicate in [false, true] {
            for cancel in [false, true] {
                let (mut app, tracks, ids) = multi_clip_fixture();
                let ctx = context();
                select_group(&mut app, &ctx, ids);
                if !duplicate {
                    let obstacle = Clip {
                        id: Id::new_v4(),
                        start_frame: frames(8.0),
                        name: "Obstacle".into(),
                        ..app.session.project.tracks[0].clips[0].clone()
                    };
                    app.session.project.tracks[0].clips.push(obstacle);
                }
                let before = format!("{:?}", app.session.project);
                let start =
                    app.lane_bounds[&tracks[0]].min + Vec2::new(2.0 * app.zoom + 17.0, 12.0);
                let end = start + Vec2::new(if duplicate { 0.25 } else { 3.0 } * app.zoom, 0.0);
                frame(
                    &mut app,
                    &ctx,
                    vec![egui::Event::PointerMoved(start), button(start, true)],
                );
                let modifiers = egui::Modifiers {
                    alt: duplicate && cfg!(target_os = "macos"),
                    ctrl: duplicate && !cfg!(target_os = "macos"),
                    shift: true,
                    ..Default::default()
                };
                let shapes = frame_shapes(
                    &mut app,
                    &ctx,
                    vec![
                        egui::Event::ModifiersChanged(modifiers),
                        egui::Event::PointerMoved(end),
                    ],
                    Vec2::new(1280.0, 800.0),
                );
                let previews = app.clip_drag_previews(app.drag.as_ref().unwrap(), end, true);
                assert_eq!(previews.len(), if duplicate { 6 } else { 4 });
                assert_eq!(format!("{:?}", app.session.project), before);
                assert!(!app.dirty);
                for (index, preview) in previews.into_iter().enumerate() {
                    assert!(preview.valid);
                    if preview.removed {
                        continue;
                    }
                    let block = app.clip_block(
                        app.lane_bounds[&preview.track],
                        &preview.clip,
                        preview.clip.start_frame,
                    );
                    if index < ids.len() {
                        assert!(has_preview_outline(&shapes, block, theme::accent(&ctx)));
                    } else {
                        assert!(shapes.iter().any(|shape| matches!(&shape.shape,
                            egui::Shape::Rect(rect) if rect.rect == block && rect.stroke.width == 1.0)));
                    }
                }
                let mut output = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(Rect::from_min_size(
                            Pos2::ZERO,
                            Vec2::new(1280.0, 800.0),
                        )),
                        focused: !cancel,
                        events: vec![egui::Event::PointerButton {
                            pos: end,
                            button: egui::PointerButton::Primary,
                            pressed: false,
                            modifiers,
                        }],
                        ..Default::default()
                    },
                    |ui| app.show(ui),
                );
                output.textures_delta.clear();
                if cancel {
                    assert_eq!(format!("{:?}", app.session.project), before);
                    assert!(!app.dirty);
                } else {
                    assert!(app.dirty);
                    if !duplicate {
                        assert!(
                            !app.session.project.tracks[0]
                                .clips
                                .iter()
                                .any(|clip| clip.name == "Obstacle")
                        );
                    }
                    app.session.project.validate().unwrap();
                }
                if duplicate && !cancel {
                    assert_eq!(app.selected_clips.len(), 3);
                    assert!(app.selected_clips.is_disjoint(&HashSet::from(ids)));
                } else {
                    assert_eq!(app.selected_clips, HashSet::from(ids));
                }
                assert!(app.error.is_none());
            }
        }
        let (mut app, tracks, ids) = multi_clip_fixture();
        let ctx = context();
        select_group(&mut app, &ctx, ids);
        let original = app.selected_clip_snapshots();
        // Drag C left past zero and up past the group's first track. Clamp the group as a unit.
        let block = app.clip_block(
            app.lane_bounds[&tracks[1]],
            &original[2].clip,
            original[2].clip.start_frame,
        );
        let start = Pos2::new(block.center().x, block.top() + 12.0);
        let end = Pos2::new(
            start.x - 5.0 * app.zoom,
            app.lane_bounds[&tracks[0]].top() + 12.0,
        );
        frame(
            &mut app,
            &ctx,
            vec![egui::Event::PointerMoved(start), button(start, true)],
        );
        frame(&mut app, &ctx, vec![egui::Event::PointerMoved(end)]);
        let previews = app.clip_drag_previews(app.drag.as_ref().unwrap(), end, false);
        for preview in &previews {
            let source = original
                .iter()
                .find(|entry| entry.clip.id == preview.clip.id)
                .unwrap();
            assert_eq!(preview.track, source.track);
            assert_eq!(
                preview.clip.start_frame,
                source.clip.start_frame - frames(2.0)
            );
            assert!(preview.valid);
        }
        frame(&mut app, &ctx, vec![button(end, false)]);
        assert!(app.error.is_none());
        assert!(app.dirty);
        assert_eq!(app.selected_clips, HashSet::from(ids));
        // Delete removes every selected clip and clears stale selection IDs.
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
        assert!(
            app.session
                .project
                .tracks
                .iter()
                .all(|track| track.clips.is_empty())
        );
        assert!(app.selected_clips.is_empty());
        assert!(app.selected_clip.is_none());
    }
    pub(super) fn context() -> egui::Context {
        let ctx = egui::Context::default();
        theme::configure(&ctx);
        fonts::configure(&ctx);
        icons::configure(&ctx);
        ctx
    }
    #[cfg(target_os = "macos")]
    #[test]
    fn native_titlebar_removes_custom_header_and_keeps_project_title_in_sync() {
        let mut app = DawUi::default();
        app.use_native_menu();
        app.session.project.name = "Titlebar project".into();
        let ctx = context();
        frame(&mut app, &ctx, vec![]);
        let custom_shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
        let custom_time_top = app.time_bounds[0].top();
        let title_rect = |shapes: &[egui::epaint::ClippedShape], title: &str| {
            shapes.iter().find_map(|shape| match &shape.shape {
                egui::Shape::Text(text) if text.galley.text() == title => {
                    Some(Rect::from_min_size(text.pos, text.galley.size()))
                }
                _ => None,
            })
        };
        let title = title_rect(&custom_shapes, "Titlebar project - SoundDesk").unwrap();
        let play = app.transport_bounds[0];
        assert!(title.right() < play.left());
        assert!((title.center().y - play.center().y).abs() < 1.0);
        assert!(custom_shapes.iter().any(|shape| matches!(&shape.shape,
            egui::Shape::LineSegment { points, .. }
                if points[0].x == points[1].x && points[0].x > title.right()
                    && points[0].x < play.left() && points[0].y < play.center().y
                    && points[1].y > play.center().y
        )));
        let project_before = format!("{:?}", app.session.project);
        app.settings.titlebar = settings::TitlebarStyle::Native;
        frame(&mut app, &ctx, vec![]);
        let native_shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
        assert!(title_rect(&native_shapes, "Titlebar project - SoundDesk").is_none());
        let transport_padding = (toolbars::HEIGHT - icons::TOOLBAR_BUTTON_SIZE) * 0.5;
        assert_eq!(app.transport_bounds[0].top(), transport_padding + 1.0);
        assert_eq!(app.transport_bounds[0].left(), transport_padding);
        assert_eq!(
            app.view_button_bounds[0].center().y,
            app.tempo_bounds.center().y
        );
        assert!(!app.dirty);
        assert_eq!(format!("{:?}", app.session.project), project_before);
        app.session.project.name = "Renamed".into();
        app.dirty = true;
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| app.show(ui));
        output.textures_delta.clear();
        assert!(
            output.viewport_output[&egui::ViewportId::ROOT]
                .commands
                .contains(&egui::ViewportCommand::Title(
                    "Renamed * - SoundDesk".into()
                ))
        );
        app.settings.titlebar = settings::TitlebarStyle::Custom;
        frame(&mut app, &ctx, vec![]);
        let restored = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
        assert!(title_rect(&restored, "Renamed * - SoundDesk").is_some());
        assert_eq!(app.time_bounds[0].top(), custom_time_top);
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn windows_native_title_updates_without_repeating_in_the_menu_row() {
        let mut app = DawUi::default();
        app.session.project.name = "Windows project".into();
        app.dirty = true;
        let ctx = context();
        frame(&mut app, &ctx, vec![]);
        let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(900.0, 600.0));
        assert!(!shapes.iter().any(|shape| {
            matches!(&shape.shape, egui::Shape::Text(text) if text.galley.text() == app.window_title)
        }));
        assert_eq!(
            app.view_button_bounds[0].center().y,
            app.tempo_bounds.center().y
        );
        assert_eq!(app.window_title, "Windows project * - SoundDesk");
        app.dirty = false;
        app.session.project.name = "Renamed".into();
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(900.0, 600.0))),
                ..Default::default()
            },
            |ui| app.show(ui),
        );
        output.textures_delta.clear();
        assert!(
            output.viewport_output[&egui::ViewportId::ROOT]
                .commands
                .contains(&egui::ViewportCommand::Title("Renamed - SoundDesk".into()))
        );
        assert_eq!(app.window_title, "Renamed - SoundDesk");
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn windows_close_requests_preserve_unsaved_changes_and_wait_for_jobs() {
        for busy in [false, true] {
            let mut app = DawUi {
                dirty: true,
                ..Default::default()
            };
            let (_sender, receiver) = mpsc::channel();
            if busy {
                app.job = Some(receiver);
            }
            let ctx = context();
            let mut input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(900.0, 600.0))),
                ..Default::default()
            };
            input
                .viewports
                .get_mut(&egui::ViewportId::ROOT)
                .unwrap()
                .events
                .push(egui::ViewportEvent::Close);
            let mut output = ctx.run_ui(input, |ui| app.show(ui));
            output.textures_delta.clear();
            let commands = &output.viewport_output[&egui::ViewportId::ROOT].commands;
            assert!(commands.contains(&egui::ViewportCommand::CancelClose));
            assert!(!commands.contains(&egui::ViewportCommand::Close));
            assert!(app.dirty);
            assert!(!app.allow_close);
            assert_eq!(app.unsaved_prompt, !busy);
            assert_eq!(app.pending.is_some(), !busy);
        }
    }
    fn start_tempo_edit(app: &mut DawUi, ctx: &egui::Context) {
        frame(app, ctx, vec![]);
        frame(app, ctx, vec![]);
        let monitor = app.tempo_bounds;
        let point = monitor.center();
        frame(
            app,
            ctx,
            vec![egui::Event::PointerMoved(point), button(point, true)],
        );
        frame(app, ctx, vec![button(point, false)]);
        assert!(
            app.tempo_edit.is_none(),
            "single click must retain the monitor"
        );
        frame(app, ctx, vec![button(point, true)]);
        frame(app, ctx, vec![button(point, false)]);
        assert!(app.tempo_edit.is_some());
        frame(app, ctx, vec![]);
        assert!(ctx.egui_wants_keyboard_input());
        assert_eq!(app.tempo_bounds, monitor);
    }
    #[test]
    fn toolbar_tempo_double_click_commits_cancels_and_rejects_invalid_values() {
        let mut app = DawUi::default();
        let key = |key| egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Default::default(),
        };
        for (text, action, expected, changed, invalid) in [
            ("135.5", egui::Key::Enter, 135.5, true, false),
            ("80", egui::Key::Escape, 135.5, false, false),
            ("135.5", egui::Key::Enter, 135.5, false, false),
            ("0", egui::Key::Enter, 135.5, false, true),
            ("-12", egui::Key::Enter, 135.5, false, true),
            ("NaN", egui::Key::Enter, 135.5, false, true),
            ("inf", egui::Key::Enter, 135.5, false, true),
            ("", egui::Key::Enter, 135.5, false, true),
        ] {
            app.dirty = false;
            app.error = None;
            let ctx = context();
            start_tempo_edit(&mut app, &ctx);
            let input = if text.is_empty() {
                key(egui::Key::Backspace)
            } else {
                egui::Event::Text(text.into())
            };
            frame(&mut app, &ctx, vec![input]);
            assert_eq!(app.tempo_edit.as_ref().unwrap().text, text);
            frame(&mut app, &ctx, vec![key(action)]);
            assert_eq!(app.session.project.tempo_bpm, expected);
            assert!(app.tempo_edit.is_none());
            assert_eq!(app.dirty, changed);
            assert_eq!(app.error.is_some(), invalid);
        }
        app.error = None;
        app.dirty = false;
        let ctx = context();
        start_tempo_edit(&mut app, &ctx);
        frame(&mut app, &ctx, vec![egui::Event::Text("99.25".into())]);
        let outside = Pos2::new(30.0, app.tempo_bounds.bottom() + 20.0);
        frame(
            &mut app,
            &ctx,
            vec![egui::Event::PointerMoved(outside), button(outside, true)],
        );
        frame(&mut app, &ctx, vec![button(outside, false)]);
        assert!(app.tempo_edit.is_none());
        assert_eq!(app.session.project.tempo_bpm, 135.5);
        assert!(!app.dirty, "focus loss must cancel without committing");
        assert!(app.error.is_none());

        app.pending = Some(Action::CloseProject);
        app.perform_pending();
        assert!(app.tempo_edit.is_none());
        assert_eq!(app.session.project.tempo_bpm, 120.0);
        let ctx = context();
        start_tempo_edit(&mut app, &ctx);
        let (sender, receiver) = mpsc::channel();
        let mut session = Session::default();
        session.project.tempo_bpm = 87.5;
        sender.send(Ok(Job::Loaded(session, false))).unwrap();
        app.job = Some(receiver);
        app.poll();
        assert!(app.tempo_edit.is_none());
        assert_eq!(app.session.project.tempo_bpm, 87.5);
    }
    #[test]
    fn tempo_entry_and_drag_keep_clip_beats_and_reject_overlap() {
        for drag in [false, true] {
            let (mut app, track) = fixture();
            app.session.project.tracks[0].clips[0].length_frames = frames(1.0);
            let mut second = app.session.project.tracks[0].clips[0].clone();
            second.id = Id::new_v4();
            second.start_frame = frames(1.5);
            second.length_frames = frames(0.25);
            app.session.project.tracks[0].clips.push(second.clone());
            app.session.project.transport.r#loop = daw_core::Loop {
                enabled: true,
                start_frame: frames(0.5),
                end_frame: frames(2.0),
            };
            let ctx = context();
            let key = |key| egui::Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Default::default(),
            };
            frame(&mut app, &ctx, vec![]);
            frame(&mut app, &ctx, vec![]);
            let pointer = app.tempo_bounds.center();
            if drag {
                frame(
                    &mut app,
                    &ctx,
                    vec![egui::Event::PointerMoved(pointer), button(pointer, true)],
                );
                frame(
                    &mut app,
                    &ctx,
                    vec![egui::Event::PointerMoved(pointer - Vec2::new(0.0, 10.0))],
                );
            } else {
                start_tempo_edit(&mut app, &ctx);
                frame(&mut app, &ctx, vec![egui::Event::Text("130".into())]);
                frame(&mut app, &ctx, vec![key(egui::Key::Enter)]);
            }
            assert_eq!(app.session.project.tempo_bpm, 130.0);
            assert_eq!(app.session.project.tracks[0].clips[1].start_frame, 66462);
            assert_eq!(
                app.session.project.tracks[0].clips[1].length_frames,
                second.length_frames
            );
            let region = &app.session.project.transport.r#loop;
            assert!(region.enabled);
            assert_eq!(region.start_frame, 22154);
            assert_eq!(region.end_frame, 88616);
            assert_eq!(musical_time::monitor(region.start_frame, 130.0), "0001.02");
            assert_eq!(musical_time::monitor(region.end_frame, 130.0), "0002.01");
            assert!(app.dirty);
            assert!(app.error.is_none());
            assert_eq!(app.session.project.tracks[0].id, track);
            let before = format!("{:?}", app.session.project);
            app.dirty = false;
            if drag {
                frame(
                    &mut app,
                    &ctx,
                    vec![egui::Event::PointerMoved(pointer - Vec2::new(0.0, 120.0))],
                );
                frame(&mut app, &ctx, vec![button(pointer, false)]);
            } else {
                // Start a distinct double-click sequence, as in the entry tests above.
                let edit_ctx = context();
                start_tempo_edit(&mut app, &edit_ctx);
                frame(&mut app, &edit_ctx, vec![egui::Event::Text("240".into())]);
                frame(&mut app, &edit_ctx, vec![key(egui::Key::Enter)]);
                assert!(app.tempo_edit.is_none());
            }
            assert_eq!(format!("{:?}", app.session.project), before);
            assert!(!app.dirty);
            assert!(!app.sync_needed);
            let error = app.error.as_ref().unwrap();
            assert!(error.contains("Tempo change rejected") && error.contains("overlap"));
        }
    }

    #[test]
    fn tempo_drag_uses_whole_bpm_steps_with_or_without_shift() {
        let (mut app, track) = fixture();
        let ctx = context();
        frame(&mut app, &ctx, vec![]);
        frame(&mut app, &ctx, vec![]);
        let start = app.tempo_bounds.center();
        frame(
            &mut app,
            &ctx,
            vec![egui::Event::PointerMoved(start), button(start, true)],
        );
        let right = start + Vec2::new(20.0, 0.0);
        frame(&mut app, &ctx, vec![egui::Event::PointerMoved(right)]);
        assert_eq!(app.session.project.tempo_bpm, 120.0);
        assert!(!app.dirty, "horizontal motion must not change tempo");

        let up = right - Vec2::new(0.0, 10.0);
        frame(&mut app, &ctx, vec![egui::Event::PointerMoved(up)]);
        assert_eq!(app.session.project.tempo_bpm, 130.0);
        assert!(app.dirty);
        app.dirty = false;
        frame(&mut app, &ctx, vec![]);
        assert_eq!(app.session.project.tempo_bpm, 130.0);
        assert!(!app.dirty, "stationary frames must not repeat the change");

        let fine = egui::Modifiers {
            shift: true,
            ..Default::default()
        };
        let fine_up = up - Vec2::new(0.0, 10.0);
        frame(
            &mut app,
            &ctx,
            vec![
                egui::Event::ModifiersChanged(fine),
                egui::Event::PointerMoved(fine_up),
            ],
        );
        assert_eq!(app.session.project.tempo_bpm, 131.0);
        let fine_down = fine_up + Vec2::new(0.0, 3.0);
        frame(&mut app, &ctx, vec![egui::Event::PointerMoved(fine_down)]);
        assert_eq!(app.session.project.tempo_bpm, 131.0);

        let down = fine_down + Vec2::new(0.0, 10.0);
        frame(
            &mut app,
            &ctx,
            vec![
                egui::Event::ModifiersChanged(Default::default()),
                egui::Event::PointerMoved(down),
            ],
        );
        assert_eq!(app.session.project.tempo_bpm, 121.0);
        frame(&mut app, &ctx, vec![button(down, false)]);
        assert!(app.tempo_edit.is_none());
        assert!(app.error.is_none());
        let clip = &app.session.project.tracks[0].clips[0];
        assert_eq!(app.session.project.tracks[0].id, track);
        assert_eq!(clip.start_frame, 0);
        assert_eq!(clip.length_frames, 480000);
        assert_eq!(clip.source_offset_frame, 0);
        app.session.project.validate().unwrap();
    }
    #[test]
    fn tempo_drag_stays_positive_and_is_disabled_during_background_jobs() {
        let mut app = DawUi::default();
        app.session.project.tempo_bpm = 2.0;
        let ctx = context();
        frame(&mut app, &ctx, vec![]);
        frame(&mut app, &ctx, vec![]);
        let start = app.tempo_bounds.center();
        frame(
            &mut app,
            &ctx,
            vec![egui::Event::PointerMoved(start), button(start, true)],
        );
        let down = start + Vec2::new(0.0, 20.0);
        frame(&mut app, &ctx, vec![egui::Event::PointerMoved(down)]);
        assert_eq!(app.session.project.tempo_bpm, 1.0);
        app.session.project.validate().unwrap();
        app.dirty = false;
        frame(
            &mut app,
            &ctx,
            vec![egui::Event::PointerMoved(down + Vec2::new(0.0, 10.0))],
        );
        assert_eq!(app.session.project.tempo_bpm, 1.0);
        assert!(!app.dirty);

        let (sender, receiver) = mpsc::channel();
        app.job = Some(receiver);
        frame(&mut app, &ctx, vec![egui::Event::PointerMoved(start)]);
        assert_eq!(app.session.project.tempo_bpm, 1.0);
        assert!(!app.dirty);
        frame(&mut app, &ctx, vec![button(start, false)]);
        drop(sender);
    }
    #[test]
    fn musical_monitor_drags_bars_and_beats_with_carry_and_borrow() {
        for tempo in [60.0, 123.5] {
            for section in 0..2 {
                let (mut app, _) = fixture();
                app.session.project.tempo_bpm = tempo;
                let initial = musical_time::shift(0, tempo, 3) + frames(0.1);
                app.session.project.transport.playhead_frame = initial;
                let ctx = context();
                frame(&mut app, &ctx, vec![]);
                frame(&mut app, &ctx, vec![]);
                let start = app.musical_bounds[section].center();
                frame(
                    &mut app,
                    &ctx,
                    vec![egui::Event::PointerMoved(start), button(start, true)],
                );
                // Moving over the other section must retain the original drag unit.
                let right = start + Vec2::new(100.0, 0.0);
                frame(&mut app, &ctx, vec![egui::Event::PointerMoved(right)]);
                assert_eq!(app.session.project.transport.playhead_frame, initial);
                assert!(!app.dirty);
                let up = right - Vec2::new(0.0, 1.0);
                frame(&mut app, &ctx, vec![egui::Event::PointerMoved(up)]);
                let moved = app.session.project.transport.playhead_frame;
                assert_eq!(
                    musical_time::monitor(moved, tempo),
                    if section == 0 { "0002.04" } else { "0002.01" }
                );
                let expected_seconds =
                    if section == 0 { 4.0 } else { 1.0 } * 60.0 / f64::from(tempo);
                assert!((seconds(moved - initial) - expected_seconds).abs() <= 1.0 / 48000.0);
                assert!(app.dirty);
                app.dirty = false;
                frame(&mut app, &ctx, vec![]);
                assert_eq!(app.session.project.transport.playhead_frame, moved);
                assert!(!app.dirty);
                frame(&mut app, &ctx, vec![egui::Event::PointerMoved(right)]);
                assert_eq!(app.session.project.transport.playhead_frame, initial);
                assert_eq!(musical_time::monitor(initial, tempo), "0001.04");
                frame(&mut app, &ctx, vec![button(right, false)]);
                assert!(app.musical_drag.is_none());
                assert_eq!(app.session.project.tempo_bpm, tempo);
                assert_eq!(app.session.project.tracks[0].clips[0].length_frames, 480000);
                assert_eq!(app.session.project.tracks[0].clips[0].start_frame, 0);
                assert!(app.error.is_none());
            }
        }
    }
    #[test]
    fn musical_monitor_shift_drag_keeps_whole_units_and_clamps_at_start() {
        for section in 0..2 {
            let mut app = DawUi::default();
            let ctx = context();
            frame(&mut app, &ctx, vec![]);
            frame(&mut app, &ctx, vec![]);
            let start = app.musical_bounds[section].center();
            frame(
                &mut app,
                &ctx,
                vec![egui::Event::PointerMoved(start), button(start, true)],
            );
            let fine = egui::Modifiers {
                shift: true,
                ..Default::default()
            };
            let halfway = start - Vec2::new(0.0, 5.0);
            frame(
                &mut app,
                &ctx,
                vec![
                    egui::Event::ModifiersChanged(fine),
                    egui::Event::PointerMoved(halfway),
                ],
            );
            assert_eq!(app.session.project.transport.playhead_frame, 0);
            assert!(!app.dirty);
            let up = halfway - Vec2::new(0.0, 5.0);
            for point in 1..=5 {
                frame(
                    &mut app,
                    &ctx,
                    vec![egui::Event::PointerMoved(
                        halfway - Vec2::new(0.0, point as f32),
                    )],
                );
            }
            assert_eq!(
                musical_time::monitor(app.session.project.transport.playhead_frame, 120.0),
                if section == 0 { "0002.01" } else { "0001.02" }
            );
            let down = up + Vec2::new(0.0, 20.0);
            frame(
                &mut app,
                &ctx,
                vec![
                    egui::Event::ModifiersChanged(Default::default()),
                    egui::Event::PointerMoved(down),
                ],
            );
            assert_eq!(app.session.project.transport.playhead_frame, 0);
            let reversed = down - Vec2::new(0.0, 1.0);
            frame(&mut app, &ctx, vec![egui::Event::PointerMoved(reversed)]);
            let moved = app.session.project.transport.playhead_frame;
            assert_eq!(
                musical_time::monitor(moved, 120.0),
                if section == 0 { "0002.01" } else { "0001.02" }
            );
            app.dirty = false;
            let (sender, receiver) = mpsc::channel();
            app.job = Some(receiver);
            frame(
                &mut app,
                &ctx,
                vec![egui::Event::PointerMoved(reversed - Vec2::new(0.0, 20.0))],
            );
            assert_eq!(app.session.project.transport.playhead_frame, moved);
            assert!(!app.dirty);
            assert!(app.musical_drag.is_none());
            frame(&mut app, &ctx, vec![button(reversed, false)]);
            drop(sender);
            app.session.project.validate().unwrap();
        }
    }
    #[test]
    fn selection_monitor_drags_each_endpoint_by_bars_and_beats() {
        for target in 0..4 {
            let (mut app, _) = fixture();
            let tempo = 123.5;
            app.session.project.tempo_bpm = tempo;
            let start_frame = musical_time::shift(0, tempo, 3);
            let end_frame = musical_time::shift(0, tempo, 15);
            let region = &mut app.session.project.transport.r#loop;
            region.start_frame = start_frame;
            region.end_frame = end_frame;
            region.enabled = true;
            let ctx = context();
            frame(&mut app, &ctx, vec![]);
            frame(&mut app, &ctx, vec![]);
            let start = app.selection_bounds[target].center();
            frame(
                &mut app,
                &ctx,
                vec![egui::Event::PointerMoved(start), button(start, true)],
            );
            let left = start - Vec2::new(100.0, 0.0);
            frame(&mut app, &ctx, vec![egui::Event::PointerMoved(left)]);
            assert!(!app.dirty);
            let up = left - Vec2::new(0.0, 1.0);
            frame(&mut app, &ctx, vec![egui::Event::PointerMoved(up)]);
            let region = app.displayed_loop();
            assert_eq!(
                musical_time::monitor(
                    if target < 2 {
                        region.start_frame
                    } else {
                        region.end_frame
                    },
                    tempo
                ),
                ["0002.04", "0002.01", "0005.04", "0005.01"][target],
            );
            assert_eq!(
                if target < 2 {
                    region.end_frame
                } else {
                    region.start_frame
                },
                if target < 2 { end_frame } else { start_frame }
            );
            assert!(region.enabled);
            assert!(!app.dirty);
            frame(&mut app, &ctx, vec![]);
            assert!(!app.dirty);
            frame(&mut app, &ctx, vec![egui::Event::PointerMoved(left)]);
            let region = app.displayed_loop();
            assert_eq!(
                (region.start_frame, region.end_frame),
                (start_frame, end_frame)
            );
            frame(&mut app, &ctx, vec![button(left, false)]);
            assert!(app.selection_drag.iter().all(Option::is_none));
            assert!(app.selection_preview.is_none());
            assert!(!app.dirty);
            assert_eq!(app.session.project.transport.playhead_frame, 0);
            assert_eq!(app.session.project.tracks[0].clips[0].start_frame, 0);
            assert_eq!(app.session.project.tracks[0].clips[0].length_frames, 480000);
            assert!(app.error.is_none());
            app.session.project.validate().unwrap();
        }
    }
    #[test]
    fn selection_monitor_shift_drag_can_create_a_range_without_enabling_loop() {
        for target in 2..4 {
            let mut app = DawUi::default();
            app.session.project.transport.r#loop = Default::default();
            let ctx = context();
            frame(&mut app, &ctx, vec![]);
            frame(&mut app, &ctx, vec![]);
            let start = app.selection_bounds[target].center();
            frame(
                &mut app,
                &ctx,
                vec![egui::Event::PointerMoved(start), button(start, true)],
            );
            let left = start - Vec2::new(100.0, 0.0);
            frame(
                &mut app,
                &ctx,
                vec![
                    egui::Event::PointerMoved(left),
                    egui::Event::ModifiersChanged(egui::Modifiers {
                        shift: true,
                        ..Default::default()
                    }),
                ],
            );
            for point in 1..=9 {
                frame(
                    &mut app,
                    &ctx,
                    vec![egui::Event::PointerMoved(
                        left - Vec2::new(0.0, point as f32),
                    )],
                );
                assert_eq!(app.session.project.transport.r#loop.end_frame, 0);
                assert!(!app.dirty);
            }
            let up = left - Vec2::new(0.0, 10.0);
            frame(&mut app, &ctx, vec![egui::Event::PointerMoved(up)]);
            let region = app.displayed_loop();
            assert_eq!(
                musical_time::monitor(region.end_frame, 120.0),
                if target == 2 { "0002.01" } else { "0001.02" }
            );
            assert_eq!(region.start_frame, 0);
            assert!(!region.enabled);
            assert!(!app.dirty);
            assert_eq!(app.session.project.transport.r#loop.end_frame, 0);
            frame(&mut app, &ctx, vec![button(up, false)]);
            assert!(app.dirty);
            assert_eq!(
                musical_time::monitor(app.session.project.transport.r#loop.end_frame, 120.0),
                if target == 2 { "0002.01" } else { "0001.02" }
            );
        }
    }
    #[test]
    fn selection_monitor_clamps_endpoints_and_blocks_dragging_during_jobs() {
        for enabled in [false, true] {
            for endpoint in 0..2 {
                let mut app = DawUi::default();
                let region = &mut app.session.project.transport.r#loop;
                region.start_frame = frames(2.0);
                region.end_frame = frames(4.0);
                region.enabled = enabled;
                let ctx = context();
                frame(&mut app, &ctx, vec![]);
                frame(&mut app, &ctx, vec![]);
                let start = app.selection_bounds[endpoint * 2 + 1].center();
                frame(
                    &mut app,
                    &ctx,
                    vec![egui::Event::PointerMoved(start), button(start, true)],
                );
                let direction = if endpoint == 0 { -1.0 } else { 1.0 };
                let end = start + Vec2::new(0.0, direction * 20.0);
                frame(&mut app, &ctx, vec![egui::Event::PointerMoved(end)]);
                let region = app.displayed_loop();
                let expected = if endpoint == 0 {
                    frames(4.0) - u64::from(enabled)
                } else {
                    frames(2.0) + u64::from(enabled)
                };
                assert_eq!(
                    if endpoint == 0 {
                        region.start_frame
                    } else {
                        region.end_frame
                    },
                    expected
                );
                assert_eq!(region.enabled, enabled);
                app.session.project.validate().unwrap();
                let farther = end + Vec2::new(0.0, direction * 10.0);
                frame(&mut app, &ctx, vec![egui::Event::PointerMoved(farther)]);
                assert!(!app.dirty);
                let reverse = farther - Vec2::new(0.0, direction);
                frame(&mut app, &ctx, vec![egui::Event::PointerMoved(reverse)]);
                assert_ne!(
                    if endpoint == 0 {
                        app.displayed_loop().start_frame
                    } else {
                        app.displayed_loop().end_frame
                    },
                    expected,
                    "reversing at a range limit must adjust immediately"
                );
                let (sender, receiver) = mpsc::channel();
                app.job = Some(receiver);
                frame(&mut app, &ctx, vec![egui::Event::PointerMoved(start)]);
                let region = &app.session.project.transport.r#loop;
                assert_eq!(
                    (region.start_frame, region.end_frame),
                    (frames(2.0), frames(4.0))
                );
                assert!(!app.dirty);
                assert!(app.selection_drag.iter().all(Option::is_none));
                assert!(app.selection_preview.is_none());
                frame(&mut app, &ctx, vec![button(start, false)]);
                drop(sender);
                app.session.project.validate().unwrap();
            }
        }
    }
    #[test]
    fn time_monitor_drags_hours_minutes_and_seconds_with_carry_and_borrow() {
        for (initial_seconds, direction, expected) in [
            (
                3599.25,
                -1.0,
                ["01h59m59.25s", "01h00m59.25s", "01h00m00.25s"],
            ),
            (
                3600.25,
                1.0,
                ["00h00m00.25s", "00h59m00.25s", "00h59m59.25s"],
            ),
            (
                359999.25,
                -1.0,
                ["100h59m59.25s", "100h00m59.25s", "100h00m00.25s"],
            ),
        ] {
            for (section, expected) in expected.into_iter().enumerate() {
                let (mut app, _) = fixture();
                let initial = frames(initial_seconds) + 17;
                app.session.project.transport.playhead_frame = initial;
                let ctx = context();
                frame(&mut app, &ctx, vec![]);
                frame(&mut app, &ctx, vec![]);
                let start = app.time_bounds[section].center();
                frame(
                    &mut app,
                    &ctx,
                    vec![egui::Event::PointerMoved(start), button(start, true)],
                );
                let right = start + Vec2::new(100.0, 0.0);
                frame(&mut app, &ctx, vec![egui::Event::PointerMoved(right)]);
                assert_eq!(app.session.project.transport.playhead_frame, initial);
                assert!(!app.dirty);
                let moved_pointer = right + Vec2::new(0.0, direction);
                frame(
                    &mut app,
                    &ctx,
                    vec![egui::Event::PointerMoved(moved_pointer)],
                );
                let moved = app.session.project.transport.playhead_frame;
                assert_eq!(transport_time(moved), expected);
                assert_eq!(moved % 48000, initial % 48000);
                assert!(app.dirty);
                app.dirty = false;
                frame(&mut app, &ctx, vec![]);
                assert_eq!(app.session.project.transport.playhead_frame, moved);
                assert!(!app.dirty);
                frame(&mut app, &ctx, vec![egui::Event::PointerMoved(right)]);
                assert_eq!(app.session.project.transport.playhead_frame, initial);
                frame(&mut app, &ctx, vec![button(right, false)]);
                assert!(app.time_drag.is_none());
                assert_eq!(app.session.project.tempo_bpm, 120.0);
                assert_eq!(app.session.project.tracks[0].clips[0].start_frame, 0);
                assert_eq!(app.session.project.tracks[0].clips[0].length_frames, 480000);
                assert!(!app.session.project.transport.r#loop.enabled);
                assert!(app.error.is_none());
                app.session.project.validate().unwrap();
            }
        }
    }
    #[test]
    fn time_monitor_shift_drag_clamps_and_stops_when_disabled() {
        for section in 0..3 {
            let mut app = DawUi::default();
            let initial = frames(0.25) + 17;
            app.session.project.transport.playhead_frame = initial;
            let ctx = context();
            frame(&mut app, &ctx, vec![]);
            frame(&mut app, &ctx, vec![]);
            let start = app.time_bounds[section].center();
            frame(
                &mut app,
                &ctx,
                vec![egui::Event::PointerMoved(start), button(start, true)],
            );
            let right = start + Vec2::new(100.0, 0.0);
            frame(
                &mut app,
                &ctx,
                vec![
                    egui::Event::PointerMoved(right),
                    egui::Event::ModifiersChanged(egui::Modifiers {
                        shift: true,
                        ..Default::default()
                    }),
                ],
            );
            for point in 1..=9 {
                frame(
                    &mut app,
                    &ctx,
                    vec![egui::Event::PointerMoved(
                        right - Vec2::new(0.0, point as f32),
                    )],
                );
                assert_eq!(app.session.project.transport.playhead_frame, initial);
                assert!(!app.dirty);
            }
            let up = right - Vec2::new(0.0, 10.0);
            frame(&mut app, &ctx, vec![egui::Event::PointerMoved(up)]);
            let step = [3600, 60, 1][section] * 48000;
            assert_eq!(app.session.project.transport.playhead_frame, initial + step);
            let down = up + Vec2::new(0.0, 20.0);
            frame(
                &mut app,
                &ctx,
                vec![
                    egui::Event::ModifiersChanged(Default::default()),
                    egui::Event::PointerMoved(down),
                ],
            );
            assert_eq!(app.session.project.transport.playhead_frame, 0);
            let reverse = down - Vec2::new(0.0, 1.0);
            frame(&mut app, &ctx, vec![egui::Event::PointerMoved(reverse)]);
            assert_eq!(app.session.project.transport.playhead_frame, step);
            app.dirty = false;
            let (sender, receiver) = mpsc::channel();
            app.job = Some(receiver);
            frame(&mut app, &ctx, vec![egui::Event::PointerMoved(start)]);
            assert_eq!(app.session.project.transport.playhead_frame, step);
            assert!(!app.dirty);
            assert!(app.time_drag.is_none());
            frame(&mut app, &ctx, vec![button(start, false)]);
            drop(sender);
        }
        let hour = PositionStep::Frames(3600 * 48000);
        assert_eq!(hour.shift(u64::MAX - 10, 1), u64::MAX);
        assert_eq!(hour.shift(0, i64::MIN), 0);
    }
    #[test]
    fn transport_readouts_and_zoom_use_matching_capsules() {
        let mut app = DawUi::default();
        let ctx = context();
        frame(&mut app, &ctx, vec![]);
        let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
        let fill = theme::palette(&ctx).panel;
        let radius = egui::CornerRadius::same(12);
        let input_background = |point| {
            shapes.iter().find_map(|shape| match &shape.shape {
                egui::Shape::Rect(surface)
                    if surface.fill == fill
                        && surface.corner_radius == radius
                        && surface.rect.contains(point) =>
                {
                    Some(surface.rect)
                }
                _ => None,
            })
        };
        let play_button = app.transport_bounds[0];
        for (left, right) in [
            (app.time_bounds[2], app.musical_bounds[0]),
            (app.time_signature_control.bounds[1], app.tempo_bounds),
        ] {
            let background = input_background(left.center()).unwrap();
            assert_eq!(input_background(right.center()), Some(background));
            assert_eq!(background.top(), play_button.top());
            assert_eq!(background.bottom(), play_button.bottom());
            assert_eq!(right.left() - left.right(), 1.0);
            let divider_x = left.right() + 0.5;
            let dividers = shapes.iter().filter(|shape| {
                matches!(&shape.shape, egui::Shape::LineSegment { points, stroke }
                    if points[0].x == divider_x && points[1].x == divider_x
                        && points[0].y > background.top() && points[1].y < background.bottom()
                        && points[0].y < background.center().y && points[1].y > background.center().y
                        && stroke.color == theme::palette(&ctx).border)
            }).count();
            assert_eq!(dividers, 1);
        }
        assert_ne!(
            input_background(app.time_bounds[2].center()),
            input_background(app.tempo_bounds.center())
        );
        assert!(input_background(app.selection_bounds[0].center()).is_none());
        let zoom = input_background(app.midi_editor.zoom_bounds.center()).unwrap();
        assert!(zoom.contains_rect(app.track_size_bounds));
        assert_eq!(zoom.y_range(), play_button.y_range());
        assert!(app.fit_all_bounds.right() < zoom.left());
    }
    #[test]
    fn timing_readout_keeps_its_background_during_playback() {
        let mut app = DawUi::default();
        let ctx = context();
        for playing in [false, true] {
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                ui.horizontal(|ui| app.timing_readout(ui, playing));
            });
            output.textures_delta.clear();
            let fill = theme::palette(&ctx).panel;
            assert!(
                output.shapes.iter().any(|shape| {
                    matches!(&shape.shape, egui::Shape::Rect(surface)
                    if surface.fill == fill
                        && surface.rect.contains(app.time_signature_control.bounds[1].center())
                        && surface.rect.contains(app.tempo_bounds.center()))
                }),
                "missing timing readout background with playing={playing}"
            );
        }
    }
    #[test]
    fn tempo_monitor_reserves_equal_digit_slots() {
        let mut app = DawUi::default();
        let ctx = context();
        frame(&mut app, &ctx, vec![]);
        frame(&mut app, &ctx, vec![]);
        let default = app.tempo_bounds;
        for tempo in [111.0, 888.0, 60.0, 9.0] {
            app.session.project.tempo_bpm = tempo;
            frame(&mut app, &ctx, vec![]);
            assert_eq!(app.tempo_bounds, default);
        }
        app.session.project.tempo_bpm = 120.25;
        frame(&mut app, &ctx, vec![]);
        let fractional = app.tempo_bounds;
        assert!(fractional.width() > default.width());
        app.session.project.tempo_bpm = 888.88;
        frame(&mut app, &ctx, vec![]);
        assert_eq!(app.tempo_bounds, fractional);
    }
    #[test]
    fn track_headers_reorder_tracks_and_preserve_name_alignment_and_cancellation() {
        for cancel in [false, true] {
            let (mut app, tracks, ids) = multi_clip_fixture();
            let ctx = context();
            select_group(&mut app, &ctx, [ids[0], ids[2]]);
            // Exercise a single-track drag with a clip group already present.
            app.select_track(app.selected_track.unwrap(), false);
            let expected_clips = if app.selected_track == Some(tracks[0]) {
                app.selected_clips.clone()
            } else {
                HashSet::new()
            };
            let before = format!("{:?}", app.session.project);
            let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
            let name_bounds = shapes
                .iter()
                .find_map(|shape| match &shape.shape {
                    egui::Shape::Text(text)
                        if text.galley.text() == app.session.project.tracks[0].name =>
                    {
                        Some(text.galley.rect.translate(text.pos.to_vec2()))
                    }
                    _ => None,
                })
                .unwrap();
            let lane = app.lane_bounds[&tracks[0]];
            // Track names follow the same icon slot and gap as group names.
            assert!(
                (name_bounds.left() - (lane.left() - TIMELINE_HEADER_SPAN + 57.0)).abs() < 1.0,
                "name {name_bounds:?}, lane {lane:?}"
            );
            let button_center = |label: &str| {
                shapes
                    .iter()
                    .find_map(|shape| match &shape.shape {
                        egui::Shape::Text(text) if text.galley.text() == label => {
                            assert!(text.galley.job.sections.iter().all(|section| {
                                section.format.font_id == crate::fonts::semibold(11.0)
                            }));
                            Some(text.pos + text.galley.size() * 0.5)
                        }
                        _ => None,
                    })
                    .unwrap()
            };
            let mute = button_center("M");
            let solo = button_center("S");
            for center in [mute, solo] {
                let rect = shapes
                    .iter()
                    .find_map(|shape| match &shape.shape {
                        egui::Shape::Rect(rect)
                            if rect.rect.contains(center) && rect.rect.width() < 30.0 =>
                        {
                            Some(rect.rect)
                        }
                        _ => None,
                    })
                    .unwrap();
                assert_eq!(rect.size(), Vec2::splat(toolbars::CONTROL_HEIGHT));
            }
            assert!((mute.y - (lane.top() + 49.0)).abs() < 1.0);
            assert!((solo.y - mute.y).abs() < 1.0);
            assert!(mute.x < solo.x);
            assert!((solo.x - (lane.left() - TIMELINE_HEADER_SPAN + 57.0)).abs() < 1.0);
            let header = Pos2::new(lane.left() - TIMELINE_HEADER_SPAN + 34.0, lane.top() + 21.0);
            let destination = Pos2::new(header.x, app.lane_bounds[&tracks[2]].bottom() - 10.0);
            frame(
                &mut app,
                &ctx,
                vec![egui::Event::PointerMoved(header), button(header, true)],
            );
            assert_eq!(app.selected_track, Some(tracks[0]));
            frame(&mut app, &ctx, vec![egui::Event::PointerMoved(destination)]);
            assert_eq!(app.track_drag, Some(tracks[0]));
            assert_eq!(format!("{:?}", app.session.project), before);
            assert!(app.track_name_edit.is_none());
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
            frame(&mut app, &ctx, vec![button(destination, false)]);
            assert!(app.track_drag.is_none());
            assert_eq!(app.selected_clips, expected_clips);
            if cancel {
                assert_eq!(format!("{:?}", app.session.project), before);
                assert!(!app.dirty);
            } else {
                assert_eq!(
                    app.session
                        .project
                        .tracks
                        .iter()
                        .map(|track| track.id)
                        .collect::<Vec<_>>(),
                    [tracks[1], tracks[2], tracks[0]]
                );
                assert!(app.dirty);
            }
            let (_tx, rx) = mpsc::channel();
            app.job = Some(rx);
            frame(&mut app, &ctx, vec![]);
            let header = Pos2::new(18.0, app.lane_bounds[&tracks[0]].top() + 18.0);
            frame(
                &mut app,
                &ctx,
                vec![egui::Event::PointerMoved(header), button(header, true)],
            );
            frame(
                &mut app,
                &ctx,
                vec![egui::Event::PointerMoved(header + Vec2::new(0.0, 70.0))],
            );
            assert!(app.track_drag.is_none());
        }
    }
    #[test]
    fn selected_track_drag_moves_the_selection_into_a_group_on_release() {
        let (mut app, tracks, _) = multi_clip_fixture();
        let ctx = context();
        let group = app.session.project.add_group_track().unwrap();
        app.select_track(tracks[0], false);
        app.select_track(tracks[2], true);
        frame(&mut app, &ctx, vec![]);
        let before = app.session.project.clone();
        let start = Pos2::new(
            app.timeline_bounds.left() - TIMELINE_HEADER_SPAN + 110.0,
            app.lane_bounds[&tracks[0]].top() + 18.0,
        );
        let end = Pos2::new(start.x, app.lane_bounds[&group].center().y);
        frame(
            &mut app,
            &ctx,
            vec![egui::Event::PointerMoved(start), button(start, true)],
        );
        frame(&mut app, &ctx, vec![egui::Event::PointerMoved(end)]);
        assert_eq!(app.session.project, before);
        frame(&mut app, &ctx, vec![button(end, false)]);
        assert_eq!(
            app.session
                .project
                .tracks
                .iter()
                .map(|t| t.id)
                .collect::<Vec<_>>(),
            [tracks[1], group, tracks[0], tracks[2]]
        );
        assert_eq!(app.session.project.tracks[2].group_id, Some(group));
        assert_eq!(app.session.project.tracks[3].group_id, Some(group));
        assert!(app.track_selected(tracks[0]) && app.track_selected(tracks[2]));
    }

    #[test]
    fn track_name_drags_preview_and_reorder_whole_tracks() {
        for (source, destination, order) in [
            (0, 2, [1, 2, 0]),
            (2, 0, [2, 0, 1]),
            (0, 1, [1, 0, 2]),
            (1, 0, [1, 0, 2]),
            (2, 1, [0, 2, 1]),
            (1, 2, [0, 2, 1]),
        ] {
            let (mut app, tracks, ids) = multi_clip_fixture();
            let ctx = context();
            select_group(&mut app, &ctx, [ids[0], ids[2]]);
            // Exercise a single-track drag with a clip group already present.
            app.select_track(app.selected_track.unwrap(), false);
            let expected_clips = if app.selected_track == Some(tracks[source]) {
                app.selected_clips.clone()
            } else {
                HashSet::new()
            };
            app.copy_clip(&ctx);
            let token = app.clip_clipboard.as_ref().unwrap().token.clone();
            let before = app.session.project.clone();
            let master = app.master_bounds;
            let start = Pos2::new(
                app.timeline_bounds.left() - TIMELINE_HEADER_SPAN + 110.0,
                app.lane_bounds[&tracks[source]].top() + 18.0,
            );
            let slot = destination + usize::from(destination > source);
            let y = if destination > source {
                app.lane_bounds[&tracks[destination]].bottom() - 10.0
            } else {
                app.lane_bounds[&tracks[destination]].top() + 10.0
            };
            // Reordering can target either the panel or its timeline lane.
            let end = Pos2::new(
                if source == 0 {
                    app.timeline_bounds.left() + 100.0
                } else {
                    app.timeline_bounds.left() - TIMELINE_HEADER_SPAN + 110.0
                },
                y,
            );
            let line_y = if slot == tracks.len() {
                app.lane_bounds[&tracks[2]].bottom()
            } else {
                app.lane_bounds[&tracks[slot]].top()
            };
            frame(
                &mut app,
                &ctx,
                vec![egui::Event::PointerMoved(start), button(start, true)],
            );
            let shapes = frame_shapes(
                &mut app,
                &ctx,
                vec![egui::Event::PointerMoved(end)],
                Vec2::new(1280.0, 800.0),
            );
            assert_eq!(app.track_drag, Some(tracks[source]));
            assert!(shapes.iter().any(|shape| matches!(&shape.shape, egui::Shape::LineSegment { points, stroke }
                if points[0].y == line_y && points[1].y == line_y && stroke.color == theme::accent(&ctx) && stroke.width == 2.0)));
            assert_eq!(format!("{:?}", app.session.project), format!("{before:?}"));
            assert!(!app.dirty);
            assert!(app.track_name_edit.is_none());
            assert!(!app.clip_action_enabled(ClipAction::Copy, &ctx));
            frame(&mut app, &ctx, vec![]);
            assert_eq!(format!("{:?}", app.session.project), format!("{before:?}"));
            frame(&mut app, &ctx, vec![button(end, false)]);
            assert!(app.track_drag.is_none());
            assert_eq!(
                app.session
                    .project
                    .tracks
                    .iter()
                    .map(|track| track.id)
                    .collect::<Vec<_>>(),
                order.map(|index| tracks[index])
            );
            for (index, track) in app.session.project.tracks.iter().enumerate() {
                assert_eq!(
                    format!("{track:?}"),
                    format!("{:?}", before.tracks[order[index]])
                );
            }
            assert_eq!(app.selected_track, Some(tracks[source]));
            assert_eq!(app.selected_clips, expected_clips);
            assert_eq!(app.clip_clipboard.as_ref().unwrap().token, token);
            assert!(app.dirty);
            assert!(app.error.is_none());
            assert_eq!(
                format!("{:?}", app.session.project.transport),
                format!("{:?}", before.transport)
            );
            frame(&mut app, &ctx, vec![]);
            assert_eq!(app.master_bounds, master);
            assert!(
                app.lane_bounds[&tracks[order[0]]].top() < app.lane_bounds[&tracks[order[1]]].top()
            );
            assert!(
                app.lane_bounds[&tracks[order[1]]].top() < app.lane_bounds[&tracks[order[2]]].top()
            );
            assert_eq!(
                app.clip_action_enabled(ClipAction::Copy, &ctx),
                !expected_clips.is_empty()
            );
        }
    }
    #[test]
    fn track_reordering_cancels_and_no_op_drops_do_not_modify_the_project() {
        for cancel in [
            "escape",
            "unfocused",
            "job",
            "dialog",
            "outside",
            "master",
            "same",
        ] {
            let (mut app, tracks, ids) = multi_clip_fixture();
            let ctx = context();
            select_group(&mut app, &ctx, [ids[0], ids[2]]);
            let expected_clips = if app.selected_track == Some(tracks[0]) {
                app.selected_clips.clone()
            } else {
                HashSet::new()
            };
            let start = Pos2::new(
                app.timeline_bounds.left() - TIMELINE_HEADER_SPAN + 110.0,
                app.lane_bounds[&tracks[0]].top() + 18.0,
            );
            let end = Pos2::new(
                app.timeline_bounds.left() - TIMELINE_HEADER_SPAN + 110.0,
                app.lane_bounds[&tracks[2]].bottom() - 10.0,
            );
            let before = format!("{:?}", app.session.project);
            frame(
                &mut app,
                &ctx,
                vec![egui::Event::PointerMoved(start), button(start, true)],
            );
            frame(&mut app, &ctx, vec![egui::Event::PointerMoved(end)]);
            assert!(app.track_drag.is_some());
            let (_sender, receiver) = mpsc::channel();
            if cancel == "job" {
                app.job = Some(receiver);
            }
            if cancel == "dialog" {
                app.error = Some("Test dialog".into());
            }
            let point = match cancel {
                "outside" => Pos2::new(-20.0, end.y),
                "master" => app.master_bounds.center(),
                "same" => start + Vec2::new(10.0, 0.0),
                _ => end,
            };
            let mut events = vec![egui::Event::PointerMoved(point), button(point, false)];
            if cancel == "escape" {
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
                    focused: cancel != "unfocused",
                    events,
                    ..Default::default()
                },
                |ui| app.show(ui),
            );
            output.textures_delta.clear();
            assert!(app.track_drag.is_none(), "{cancel}");
            assert_eq!(format!("{:?}", app.session.project), before, "{cancel}");
            assert!(!app.dirty);
            assert_eq!(app.selected_clips, expected_clips);
            assert_eq!(app.selected_track, Some(tracks[0]));
        }
        let (mut app, _) = fixture();
        let ctx = context();
        frame(&mut app, &ctx, vec![]);
        let start = Pos2::new(
            app.timeline_bounds.left() - TIMELINE_HEADER_SPAN + 110.0,
            app.lane_bounds.values().next().unwrap().top() + 18.0,
        );
        frame(
            &mut app,
            &ctx,
            vec![egui::Event::PointerMoved(start), button(start, true)],
        );
        let end = start + Vec2::new(0.0, 120.0);
        frame(&mut app, &ctx, vec![egui::Event::PointerMoved(end)]);
        frame(&mut app, &ctx, vec![button(end, false)]);
        assert_eq!(app.session.project.tracks.len(), 1);
        assert!(!app.dirty);
    }
    #[test]
    fn track_reordering_scrolls_at_viewport_edges_and_keeps_the_master_pinned() {
        let (mut app, first) = fixture();
        for _ in 0..11 {
            app.session.project.add_track().unwrap();
        }
        let order: Vec<_> = app
            .session
            .project
            .tracks
            .iter()
            .map(|track| track.id)
            .collect();
        let ctx = context();
        let size = Vec2::new(1280.0, 800.0);
        frame_sized(&mut app, &ctx, vec![], size);
        let master = app.master_bounds;
        let start = Pos2::new(
            app.timeline_bounds.left() - TIMELINE_HEADER_SPAN + 110.0,
            app.lane_bounds[&first].top() + 18.0,
        );
        let end = Pos2::new(
            app.timeline_bounds.left() - TIMELINE_HEADER_SPAN + 110.0,
            master.top() - 3.0,
        );
        frame_sized(
            &mut app,
            &ctx,
            vec![egui::Event::PointerMoved(start), button(start, true)],
            size,
        );
        frame_sized(&mut app, &ctx, vec![egui::Event::PointerMoved(end)], size);
        for _ in 0..180 {
            frame_sized(&mut app, &ctx, vec![], size);
        }
        assert_eq!(app.track_drag, Some(first));
        assert_eq!(
            app.session
                .project
                .tracks
                .iter()
                .map(|track| track.id)
                .collect::<Vec<_>>(),
            order
        );
        assert!(app.lane_bounds[&first].top() < start.y - 100.0);
        assert!(app.lane_bounds[order.last().unwrap()].bottom() <= master.top() + 1.0);
        assert_eq!(app.master_bounds, master);
        assert!(!app.dirty);
        frame_sized(&mut app, &ctx, vec![button(end, false)], size);
        assert_eq!(app.session.project.tracks.last().unwrap().id, first);
        assert!(app.dirty);
        assert!(app.track_drag.is_none());
        // Scroll back to the top while dragging the same track upward.
        frame_sized(&mut app, &ctx, vec![], size);
        let start = Pos2::new(
            app.timeline_bounds.left() - TIMELINE_HEADER_SPAN + 110.0,
            app.lane_bounds[&first].top() + 18.0,
        );
        let end = Pos2::new(
            app.timeline_bounds.left() - TIMELINE_HEADER_SPAN + 110.0,
            app.timeline_bounds.top() + 3.0,
        );
        frame_sized(
            &mut app,
            &ctx,
            vec![egui::Event::PointerMoved(start), button(start, true)],
            size,
        );
        frame_sized(&mut app, &ctx, vec![egui::Event::PointerMoved(end)], size);
        for _ in 0..180 {
            frame_sized(&mut app, &ctx, vec![], size);
        }
        assert_eq!(app.track_drag, Some(first));
        assert!(app.lane_bounds[&order[1]].top() >= app.timeline_bounds.top() - 1.0);
        frame_sized(&mut app, &ctx, vec![button(end, false)], size);
        assert_eq!(
            app.session
                .project
                .tracks
                .iter()
                .map(|track| track.id)
                .collect::<Vec<_>>(),
            order
        );
        assert_eq!(app.master_bounds, master);
    }
    #[test]
    fn track_panel_clicks_select_without_consuming_control_interactions() {
        for (name, offset) in [
            ("top border", Vec2::new(2.0, 1.0)),
            ("left padding", Vec2::new(2.0, 40.0)),
            ("right padding", Vec2::new(248.0, 40.0)),
            ("bottom padding", Vec2::new(30.0, 66.0)),
            ("between rows", Vec2::new(60.0, 31.0)),
            ("name", Vec2::new(110.0, 18.0)),
            ("mute", Vec2::new(34.0, 47.0)),
            ("solo", Vec2::new(62.0, 47.0)),
            ("gain knob", Vec2::new(TRACK_WIDTH - 47.0, 47.0)),
            ("pan knob", Vec2::new(TRACK_WIDTH - 79.0, 47.0)),
            ("left meter", Vec2::new(226.0, 20.0)),
            ("right meter", Vec2::new(238.0, 20.0)),
        ] {
            let (mut app, first) = fixture();
            let second = app.session.project.add_track().unwrap();
            let clip = app.session.project.tracks[0].clips[0].id;
            app.select_clip(clip, first, false);
            let ctx = context();
            frame(&mut app, &ctx, vec![]);
            let lane = app.lane_bounds[&second];
            let panel = Rect::from_min_size(
                Pos2::new(lane.left() - TIMELINE_HEADER_SPAN, lane.top()),
                Vec2::new(TRACK_WIDTH, ROW_HEIGHT),
            );
            let point = panel.min + offset;
            let shapes = frame_shapes(
                &mut app,
                &ctx,
                vec![egui::Event::PointerMoved(point), button(point, true)],
                Vec2::new(1280.0, 800.0),
            );
            assert_eq!(app.selected_track, Some(second), "{name}");
            assert!(
                !has_preview_outline(&shapes, panel, theme::accent(&ctx)),
                "{name}"
            );
            assert!(app.selected_clips.is_empty() && app.selected_clip.is_none());
            assert!(!app.dirty);
            if name.ends_with("knob") {
                let moved = point - Vec2::new(0.0, 15.0);
                frame(&mut app, &ctx, vec![egui::Event::PointerMoved(moved)]);
                frame(&mut app, &ctx, vec![button(moved, false)]);
                let track = &app.session.project.tracks[1];
                assert!(if name == "gain knob" {
                    track.gain_db > 0.0
                } else {
                    track.pan > 0.0
                });
                assert!(app.dirty);
            } else {
                frame(&mut app, &ctx, vec![button(point, false)]);
                let track = &app.session.project.tracks[1];
                if matches!(name, "mute" | "solo") {
                    assert_eq!(track.muted, name == "mute", "{name}");
                    assert_eq!(track.soloed, name == "solo", "{name}");
                    assert!(app.dirty);
                }
                if name.ends_with("input") {
                    assert!(ctx.egui_wants_keyboard_input(), "{name}");
                }
            }
            assert_eq!(app.selected_track, Some(second), "after releasing {name}");
            assert!(app.error.is_none());
        }
    }
    #[test]
    fn track_panel_selection_respects_visibility_focus_and_disabled_ui() {
        for blocked in ["job", "unfocused", "outside", "covered", "dialog"] {
            let (mut app, first) = fixture();
            let second = app.session.project.add_track().unwrap();
            app.selected_track = Some(first);
            let ctx = context();
            frame(&mut app, &ctx, vec![]);
            let lane = app.lane_bounds[&second];
            let point = Pos2::new(
                if blocked == "outside" {
                    -20.0
                } else {
                    lane.left() - TIMELINE_HEADER_SPAN + 2.0
                },
                lane.top() + 40.0,
            );
            let (_sender, receiver) = mpsc::channel();
            if blocked == "job" {
                app.job = Some(receiver);
            }
            if blocked == "dialog" {
                app.error = Some("Test dialog".into());
            }
            let cover = |ctx: &egui::Context| {
                egui::Area::new(egui::Id::new("panel_cover"))
                    .order(egui::Order::Foreground)
                    .fixed_pos(point - Vec2::splat(20.0))
                    .show(ctx, |ui| {
                        ui.allocate_exact_size(Vec2::splat(50.0), Sense::click());
                    });
            };
            if blocked == "covered" {
                // Establish a foreground layer over the panel, as with a popup/dialog.
                for _ in 0..2 {
                    let mut output = ctx.run_ui(
                        egui::RawInput {
                            screen_rect: Some(Rect::from_min_size(
                                Pos2::ZERO,
                                Vec2::new(1280.0, 800.0),
                            )),
                            ..Default::default()
                        },
                        |ui| {
                            app.show(ui);
                            cover(ui.ctx());
                        },
                    );
                    output.textures_delta.clear();
                }
            }
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 800.0))),
                    focused: blocked != "unfocused",
                    events: vec![egui::Event::PointerMoved(point), button(point, true)],
                    ..Default::default()
                },
                |ui| {
                    app.show(ui);
                    if blocked == "covered" {
                        cover(ui.ctx());
                    }
                },
            );
            output.textures_delta.clear();
            assert_eq!(app.selected_track, Some(first), "{blocked}");
            assert!(!app.dirty);
        }
    }
    #[test]
    fn track_name_double_click_commits_with_enter_and_cancels_with_escape() {
        let (mut app, track) = fixture();
        let ctx = context();
        frame(&mut app, &ctx, vec![]);
        let name = Pos2::new(
            app.timeline_bounds.left() - TIMELINE_HEADER_SPAN + 66.0,
            app.lane_bounds[&track].top() + 18.0,
        );
        let key = |key| egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Default::default(),
        };
        frame(
            &mut app,
            &ctx,
            vec![egui::Event::PointerMoved(name), button(name, true)],
        );
        frame(&mut app, &ctx, vec![button(name, false)]);
        assert!(app.track_name_edit.is_none());
        assert_eq!(app.selected_track, Some(track));
        frame(&mut app, &ctx, vec![button(name, true)]);
        frame(&mut app, &ctx, vec![button(name, false)]);
        assert_eq!(app.track_name_edit.as_ref().unwrap().track, track);
        frame(&mut app, &ctx, vec![]);
        frame(&mut app, &ctx, vec![egui::Event::Text("Bajo 🎸".into())]);
        assert_eq!(app.track_name_edit.as_ref().unwrap().text, "Bajo 🎸");
        assert_eq!(app.session.project.tracks[0].name, "Audio 1");
        assert!(!app.dirty);
        frame(&mut app, &ctx, vec![key(egui::Key::Enter)]);
        assert!(app.track_name_edit.is_none());
        assert_eq!(app.session.project.tracks[0].name, "Bajo 🎸");
        assert!(app.dirty);

        app.dirty = false;
        for _ in 0..2 {
            frame(
                &mut app,
                &ctx,
                vec![egui::Event::PointerMoved(name), button(name, true)],
            );
            frame(&mut app, &ctx, vec![button(name, false)]);
        }
        frame(&mut app, &ctx, vec![]);
        frame(
            &mut app,
            &ctx,
            vec![egui::Event::Text("Discard this".into())],
        );
        frame(&mut app, &ctx, vec![key(egui::Key::Escape)]);
        assert!(app.track_name_edit.is_none());
        assert_eq!(app.session.project.tracks[0].name, "Bajo 🎸");
        assert!(!app.dirty);
        app.track_name_edit = Some(TrackNameEdit {
            track,
            text: "Bajo 🎸".into(),
            focus: true,
        });
        frame(&mut app, &ctx, vec![]);
        frame(&mut app, &ctx, vec![key(egui::Key::Enter)]);
        assert!(app.track_name_edit.is_none());
        assert!(!app.dirty);
    }
    #[test]
    fn track_name_focus_loss_cancels_and_project_changes_clear_the_draft() {
        let (mut app, track) = fixture();
        let ctx = context();
        app.track_name_edit = Some(TrackNameEdit {
            track,
            text: "Draft".into(),
            focus: true,
        });
        frame(&mut app, &ctx, vec![]);
        let outside = app.lane_bounds[&track].min + Vec2::new(40.0, 40.0);
        frame(
            &mut app,
            &ctx,
            vec![egui::Event::PointerMoved(outside), button(outside, true)],
        );
        frame(&mut app, &ctx, vec![button(outside, false)]);
        assert!(app.track_name_edit.is_none());
        assert_eq!(app.session.project.tracks[0].name, "Audio 1");
        assert!(!app.dirty);
        app.track_name_edit = Some(TrackNameEdit {
            track,
            text: "Draft".into(),
            focus: true,
        });
        app.edit(Edit::DeleteTrack(track));
        assert!(app.track_name_edit.is_none());

        let track = app.session.project.add_track().unwrap();
        app.track_name_edit = Some(TrackNameEdit {
            track,
            text: "Draft".into(),
            focus: true,
        });
        app.pending = Some(Action::CloseProject);
        app.perform_pending();
        assert!(app.track_name_edit.is_none());
    }
    #[test]
    fn inline_label_edits_cancel_on_tab_and_window_focus_loss() {
        for tempo in [false, true] {
            for window_focus_loss in [false, true] {
                let (mut app, track) = fixture();
                let ctx = context();
                if tempo {
                    start_tempo_edit(&mut app, &ctx);
                } else {
                    app.track_name_edit = Some(TrackNameEdit {
                        track,
                        text: "Audio 1".into(),
                        focus: true,
                    });
                    frame(&mut app, &ctx, vec![]);
                }
                frame(&mut app, &ctx, vec![egui::Event::Text("90".into())]);
                if window_focus_loss {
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
                            key: egui::Key::Tab,
                            physical_key: None,
                            pressed: true,
                            repeat: false,
                            modifiers: Default::default(),
                        }],
                    );
                    frame(&mut app, &ctx, vec![]);
                }
                assert!(app.track_name_edit.is_none());
                assert!(app.tempo_edit.is_none());
                assert_eq!(app.session.project.tracks[0].name, "Audio 1");
                assert_eq!(app.session.project.tempo_bpm, 120.0);
                assert!(!app.dirty);
                assert!(app.error.is_none());
            }
        }
    }
    #[test]
    fn modal_dialogs_block_workspace_input_at_full_opacity() {
        for settings in [true, false] {
            let mut app = DawUi::default();
            let ctx = context();
            if settings {
                app.open_settings();
            } else {
                app.unsaved_prompt = true;
            }

            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 800.0))),
                    ..Default::default()
                },
                |ui| {
                    app.show(ui);
                    assert!(!ui.is_enabled());
                    assert_eq!(ui.opacity(), 1.0);
                    assert_eq!(ui.visuals().disabled_alpha, 1.0);
                    assert!(ctx.global_style().visuals.disabled_alpha < 1.0);
                },
            );
            output.textures_delta.clear();
        }
    }

    pub(super) fn frame(app: &mut DawUi, ctx: &egui::Context, events: Vec<egui::Event>) {
        let size = ctx
            .data(|d| d.get_temp::<Vec2>(egui::Id::new("test-frame-size")))
            .unwrap_or(Vec2::new(1280.0, 800.0));
        frame_sized(app, ctx, events, size);
    }
    fn frame_sized(app: &mut DawUi, ctx: &egui::Context, events: Vec<egui::Event>, size: Vec2) {
        frame_shapes(app, ctx, events, size);
    }
    fn frame_shapes(
        app: &mut DawUi,
        ctx: &egui::Context,
        events: Vec<egui::Event>,
        size: Vec2,
    ) -> Vec<egui::epaint::ClippedShape> {
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
                events,
                ..Default::default()
            },
            |ui| app.show(ui),
        );
        // These input tests have no GPU renderer. Discard texture updates explicitly.
        output.textures_delta.clear();
        output.shapes
    }
    pub(super) fn button(pos: Pos2, pressed: bool) -> egui::Event {
        button_with_modifiers(pos, pressed, egui::Modifiers::NONE)
    }
    fn button_with_modifiers(pos: Pos2, pressed: bool, modifiers: egui::Modifiers) -> egui::Event {
        egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers,
        }
    }
    fn shift_drag(
        app: &mut DawUi,
        ctx: &egui::Context,
        start: Pos2,
        end: Pos2,
        shift: bool,
    ) -> Vec<egui::epaint::ClippedShape> {
        frame(
            app,
            ctx,
            vec![egui::Event::PointerMoved(start), button(start, true)],
        );
        shift_frame(app, ctx, vec![egui::Event::PointerMoved(end)], shift)
    }
    fn shift_release(app: &mut DawUi, ctx: &egui::Context, end: Pos2, shift: bool) {
        let modifiers = egui::Modifiers {
            shift,
            ..Default::default()
        };
        frame(app, ctx, vec![button_with_modifiers(end, false, modifiers)]);
    }
    fn shift_frame(
        app: &mut DawUi,
        ctx: &egui::Context,
        mut events: Vec<egui::Event>,
        shift: bool,
    ) -> Vec<egui::epaint::ClippedShape> {
        let modifiers = egui::Modifiers {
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
        frame_shapes(app, ctx, events, Vec2::new(1280.0, 800.0))
    }

    #[test]
    fn clip_edges_snap_preview_and_release_with_dynamic_shift_override() {
        for (zoom, scroll) in [(70.0, 0.0), (140.0, 0.5)] {
            for (mode, target, snapped) in [
                (ClipDragMode::TrimLeft, 2.27, 2.25),
                (ClipDragMode::TrimRight, 4.251, 4.25),
                (ClipDragMode::LoopLeft, 0.8751, 0.87),
                (ClipDragMode::LoopRight, 4.251, 4.26),
            ] {
                for free_release in [false, true] {
                    let (mut app, track) = fixture();
                    app.zoom = zoom;
                    app.scroll = scroll;
                    let clip = &mut app.session.project.tracks[0].clips[0];
                    clip.start_frame = frames(2.0);
                    clip.source_offset_frame = frames(0.5);
                    clip.length_frames = frames(1.13);
                    let original = clip.clone();
                    let left = matches!(mode, ClipDragMode::TrimLeft | ClipDragMode::LoopLeft);
                    let looping = matches!(mode, ClipDragMode::LoopLeft | ClipDragMode::LoopRight);
                    let ctx = context();
                    frame(&mut app, &ctx, vec![]);
                    let lane = app.lane_bounds[&track];
                    let block = app.clip_block(lane, &original, original.start_frame);
                    let start = Pos2::new(
                        if left {
                            block.left() + 1.0
                        } else {
                            block.right() - 1.0
                        },
                        block.top() + if looping { 12.0 } else { 40.0 },
                    );
                    let original_edge = if left {
                        original.start_frame
                    } else {
                        original.end()
                    };
                    let end =
                        start + Vec2::new((target - seconds(original_edge)) as f32 * zoom, 0.0);
                    frame(
                        &mut app,
                        &ctx,
                        vec![egui::Event::PointerMoved(start), button(start, true)],
                    );
                    shift_frame(
                        &mut app,
                        &ctx,
                        vec![egui::Event::PointerMoved(end)],
                        !free_release,
                    );
                    assert_eq!(app.drag.as_ref().unwrap().mode, mode);
                    let before = app
                        .clip_drag_preview(app.drag.as_ref().unwrap(), end, !free_release)
                        .unwrap();
                    // Change Shift at the same pointer position, then release with that state.
                    let shapes = shift_frame(&mut app, &ctx, vec![], free_release);
                    let preview = app
                        .clip_drag_preview(app.drag.as_ref().unwrap(), end, free_release)
                        .unwrap();
                    let edge = |clip: &Clip| if left { clip.start_frame } else { clip.end() };
                    assert_ne!(edge(&before.clip), edge(&preview.clip));
                    let expected = frames(if free_release { target } else { snapped });
                    assert!(
                        edge(&preview.clip).abs_diff(expected) <= 1,
                        "{mode:?}: {} != {expected}",
                        edge(&preview.clip)
                    );
                    assert!(preview.valid);
                    assert!(has_preview_outline(
                        &shapes,
                        app.clip_block(lane, &preview.clip, preview.clip.start_frame),
                        theme::accent(&ctx)
                    ));
                    assert_eq!(
                        app.session.project.tracks[0].clips[0].length_frames,
                        original.length_frames
                    );
                    assert!(!app.dirty);
                    shift_frame(&mut app, &ctx, vec![button(end, false)], free_release);
                    let placed = &app.session.project.tracks[0].clips[0];
                    assert_eq!(
                        (
                            placed.start_frame,
                            placed.length_frames,
                            placed.source_offset_frame,
                            placed.repeat
                        ),
                        (
                            preview.clip.start_frame,
                            preview.clip.length_frames,
                            preview.clip.source_offset_frame,
                            preview.clip.repeat
                        )
                    );
                    if looping {
                        assert_eq!(placed.repeat.unwrap().length_frames, original.length_frames);
                    }
                    assert!(app.dirty);
                    assert!(app.error.is_none());
                    app.session.project.validate().unwrap();
                }
            }
        }
    }

    #[test]
    fn loop_selection_snaps_creation_edges_and_movement_with_shift_override() {
        for (press, target, snapped, raw) in [
            (1.03, 3.27, (1.0, 3.25), (1.03, 3.27)),
            (2.0, 2.27, (2.25, 4.0), (2.27, 4.0)),
            (4.0, 4.27, (2.0, 4.25), (2.0, 4.27)),
            (3.0, 3.27, (2.25, 4.25), (2.27, 4.27)),
        ] {
            for free_release in [false, true] {
                let (mut app, track) = fixture();
                let region = &mut app.session.project.transport.r#loop;
                region.start_frame = frames(2.0);
                region.end_frame = frames(4.0);
                let ctx = context();
                frame(&mut app, &ctx, vec![]);
                let lane = app.lane_bounds[&track];
                let ruler = app.arrangement.ruler_bounds;
                let point =
                    |time: f64| Pos2::new(lane.left() + time as f32 * 70.0, ruler.bottom() - 29.0);
                let start = point(press);
                let end = point(target);
                frame(
                    &mut app,
                    &ctx,
                    vec![egui::Event::PointerMoved(start), button(start, true)],
                );
                shift_frame(
                    &mut app,
                    &ctx,
                    vec![egui::Event::PointerMoved(end)],
                    !free_release,
                );
                shift_frame(&mut app, &ctx, vec![], free_release);
                let region = app.displayed_loop();
                let live = (region.start_frame, region.end_frame);
                let expected = if free_release { raw } else { snapped };
                assert!(live.0.abs_diff(frames(expected.0)) <= 1);
                assert!(live.1.abs_diff(frames(expected.1)) <= 1);
                assert!(!app.dirty);
                let saved = &app.session.project.transport.r#loop;
                assert_eq!(
                    (saved.start_frame, saved.end_frame),
                    (frames(2.0), frames(4.0))
                );
                shift_frame(&mut app, &ctx, vec![button(end, false)], free_release);
                let region = &app.session.project.transport.r#loop;
                assert_eq!((region.start_frame, region.end_frame), live);
                assert!(!region.enabled);
                assert!(app.dirty);
                assert!(app.error.is_none());
                app.session.project.validate().unwrap();
            }
        }
    }

    #[test]
    fn source_bounds_and_clip_size_are_fallbacks_to_grid_snapping() {
        let (mut app, track) = fixture();
        app.session.project.tracks[0].clips[0].length_frames = frames(3.15);
        assert_eq!(
            app.selection_frame(i128::from(frames(3.16)), 0..=u64::MAX, false),
            frames(3.15)
        );
        app.session.project.tracks[0].clips[0].length_frames = frames(3.26);
        assert_eq!(
            app.selection_frame(i128::from(frames(3.26)), 0..=u64::MAX, false),
            frames(3.25)
        );
        let clip = &mut app.session.project.tracks[0].clips[0];
        clip.start_frame = frames(2.0);
        clip.source_offset_frame = frames(0.5);
        clip.length_frames = frames(1.13);
        let ctx = context();
        frame(&mut app, &ctx, vec![]);
        let drag = Drag {
            clip: app.session.project.tracks[0].clips[0].clone(),
            track,
            mode: ClipDragMode::LoopRight,
            origin: Pos2::ZERO,
            duplicate: false,
            edge_mode: None,
            linked_boundary: false,
            clips: Vec::new(),
        };
        let preview = app
            .clip_drag_preview(&drag, Pos2::new((4.251 - 3.13) * 70.0, 0.0), false)
            .unwrap();
        let repeated = Drag {
            clip: preview.clip,
            ..drag
        };
        let returned = app
            .clip_drag_preview(&repeated, Pos2::new((3.15 - 4.26) * 70.0, 0.0), false)
            .unwrap();
        assert_eq!(returned.clip.length_frames, frames(1.13));
        assert_eq!(returned.clip.repeat, None);
        let trim = Drag {
            mode: ClipDragMode::TrimRight,
            clip: returned.clip,
            ..repeated
        };
        let restored = app
            .clip_drag_preview(&trim, Pos2::new(20.0 * 70.0, 0.0), false)
            .unwrap();
        assert_eq!(restored.clip.length_frames, frames(9.5));
        assert_eq!(restored.clip.repeat, None);
        assert_eq!(app.snap_frame(-1, 0..=u64::MAX, [1], false), 0);
        assert_eq!(app.snap_frame(100, 0..=99, [98], false), 99);
    }
    fn shortcut_event(action: FileAction) -> egui::Event {
        let shortcut = action.shortcut().unwrap();
        egui::Event::Key {
            key: shortcut.logical_key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: shortcut.modifiers,
        }
    }
    fn clip_key(key: egui::Key, mac: bool) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers {
                command: true,
                mac_cmd: mac,
                ctrl: !mac,
                ..Default::default()
            },
        }
    }
    #[test]
    fn instrument_ignores_clip_keyboard_and_native_actions() {
        let (mut app, track) = fixture();
        let ctx = context();
        let clip = app.session.project.tracks[0].clips[0].id;
        app.select_clip(clip, track, false);
        frame(&mut app, &ctx, vec![egui::Event::Copy]);
        let token = app.clip_clipboard.as_ref().unwrap().token.clone();
        app.set_view_mode(ViewMode::Instrument, &ctx);
        let before = app.session.project.clone();
        for action in ClipAction::ALL {
            assert!(!app.clip_action_enabled(action, &ctx));
            app.perform_clip_action(action, &ctx);
            frame(
                &mut app,
                &ctx,
                vec![clip_key(action.shortcut().logical_key, true)],
            );
        }
        frame(
            &mut app,
            &ctx,
            vec![
                egui::Event::Copy,
                egui::Event::Paste(token.clone()),
                egui::Event::Key {
                    key: egui::Key::Delete,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: Default::default(),
                },
            ],
        );
        assert_eq!(app.session.project, before);
        assert_eq!(app.clip_clipboard.as_ref().unwrap().token, token);
        assert_eq!(app.selected_clip, Some(clip));
        assert!(!app.dirty);
    }

    #[test]
    fn edit_menu_clicks_copy_and_paste_and_native_actions_share_guards() {
        fn menu_frame(
            app: &mut DawUi,
            ctx: &egui::Context,
            events: Vec<egui::Event>,
        ) -> egui::FullOutput {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(600.0, 400.0))),
                    events,
                    ..Default::default()
                },
                |ui| app.edit_menu(ui),
            );
            output.textures_delta.clear();
            output
        }
        let (mut app, first) = fixture();
        let second = app.session.project.add_track().unwrap();
        let ctx = context();
        menu_frame(&mut app, &ctx, vec![]);
        assert!(!app.clip_action_enabled(ClipAction::Copy, &ctx));
        assert!(!app.clip_action_enabled(ClipAction::Paste, &ctx));
        app.selected_clip = Some(app.session.project.tracks[0].clips[0].id);
        app.selected_track = Some(first);
        assert!(app.clip_action_enabled(ClipAction::Copy, &ctx));
        for action in [ClipAction::Copy, ClipAction::Paste] {
            if action == ClipAction::Paste {
                app.selected_track = Some(second);
                app.session.project.transport.playhead_frame = frames(2.0);
                assert!(app.clip_action_enabled(action, &ctx));
            }
            let output = menu_frame(&mut app, &ctx, vec![]);
            let point = output
                .shapes
                .iter()
                .find_map(|shape| match &shape.shape {
                    egui::Shape::Text(text) if text.galley.text() == action.label() => {
                        Some(text.pos + text.galley.size() * 0.5)
                    }
                    _ => None,
                })
                .expect("menu action label");
            menu_frame(
                &mut app,
                &ctx,
                vec![egui::Event::PointerMoved(point), button(point, true)],
            );
            let output = menu_frame(&mut app, &ctx, vec![button(point, false)]);
            if action == ClipAction::Copy {
                assert!(!app.dirty);
                let token = &app.clip_clipboard.as_ref().unwrap().token;
                assert!(output.platform_output.commands.iter().any(
                    |command| matches!(command, egui::OutputCommand::CopyText(text) if text == token)
                ));
            }
        }
        assert_eq!(app.session.project.tracks[1].clips.len(), 1);
        assert_eq!(
            app.session.project.tracks[1].clips[0].start_frame,
            frames(2.0)
        );
        assert!(app.dirty);
        // Native menu callbacks use the same guarded actions as menu clicks.
        app.error = Some("Blocked".into());
        let token = app.clip_clipboard.as_ref().unwrap().token.clone();
        for action in ClipAction::ALL {
            assert!(!app.clip_action_enabled(action, &ctx));
            app.perform_clip_action(action, &ctx);
        }
        assert_eq!(app.clip_clipboard.as_ref().unwrap().token, token);
        assert_eq!(app.session.project.tracks[1].clips.len(), 1);
        app.error = None;
        app.session.project.transport.playhead_frame = frames(20.0);
        app.perform_clip_action(ClipAction::Paste, &ctx);
        assert_eq!(app.session.project.tracks[1].clips.len(), 2);
        app.track_name_edit = Some(TrackNameEdit {
            track: second,
            text: "Draft".into(),
            focus: true,
        });
        frame(&mut app, &ctx, vec![]);
        for action in ClipAction::ALL {
            assert!(!app.clip_action_enabled(action, &ctx));
            app.perform_clip_action(action, &ctx);
        }
        assert_eq!(app.session.project.tracks[1].clips.len(), 2);
        assert_eq!(app.clip_clipboard.as_ref().unwrap().token, token);
    }

    #[test]
    fn native_clip_copy_paste_preserves_snapshot_and_reuses_source_audio() {
        let source = TestWav::new();
        let audio = daw_media::decode_wav(&source.0).unwrap();
        for color in [
            None,
            Some(daw_core::RgbColor {
                r: 20,
                g: 80,
                b: 160,
            }),
        ] {
            let (mut app, first) = fixture();
            let second = app.session.project.add_track().unwrap();
            let clip = &mut app.session.project.tracks[0].clips[0];
            clip.start_frame = frames(2.0);
            clip.source_offset_frame = frames(0.25);
            clip.length_frames = frames(1.25);
            clip.repeat = Some(daw_core::ClipLoop {
                length_frames: frames(0.5),
                phase_frame: frames(0.125),
            });
            clip.color = color;
            let original = clip.clone();
            app.session.audio.insert(original.asset_id, audio.clone());
            let ctx = context();
            frame(&mut app, &ctx, vec![]);
            let click = app
                .clip_block(app.lane_bounds[&first], &original, original.start_frame)
                .min
                + Vec2::new(20.0, 12.0);
            frame(
                &mut app,
                &ctx,
                vec![egui::Event::PointerMoved(click), button(click, true)],
            );
            frame(&mut app, &ctx, vec![button(click, false)]);
            assert_eq!(app.selected_clip, Some(original.id));
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 800.0))),
                    events: vec![egui::Event::Copy],
                    ..Default::default()
                },
                |ui| app.show(ui),
            );
            let token = app.clip_clipboard.as_ref().unwrap().token.clone();
            assert!(output.platform_output.commands.iter().any(
                |command| matches!(command, egui::OutputCommand::CopyText(text) if text == &token)
            ));
            output.textures_delta.clear();
            assert!(!app.dirty);
            // Deleting the original must not invalidate the copied snapshot or its asset.
            app.edit(Edit::DeleteClip(original.id));
            app.dirty = false;
            app.selected_track = Some(second);
            for start in [frames(4.13), frames(6.25)] {
                app.session.project.transport.playhead_frame = start;
                frame(&mut app, &ctx, vec![egui::Event::Paste(token.clone())]);
                let pasted = app.session.project.tracks[1].clips.last().unwrap();
                assert_ne!(pasted.id, original.id);
                assert_eq!(pasted.start_frame, start);
                assert_eq!(
                    (
                        pasted.asset_id,
                        pasted.source_offset_frame,
                        pasted.length_frames,
                        pasted.repeat,
                        pasted.color,
                        pasted.name.as_str()
                    ),
                    (
                        original.asset_id,
                        original.source_offset_frame,
                        original.length_frames,
                        original.repeat,
                        original.color,
                        original.name.as_str()
                    )
                );
                assert_eq!(app.selected_clip, Some(pasted.id));
                assert_eq!(app.selected_track, Some(second));
                assert_eq!(app.session.project.transport.playhead_frame, start);
                assert!(app.dirty);
                assert!(app.error.is_none());
            }
            assert_ne!(
                app.session.project.tracks[1].clips[0].id,
                app.session.project.tracks[1].clips[1].id
            );
            assert_eq!(app.session.project.assets.len(), 1);
            assert_eq!(app.session.audio.len(), 1);
            assert!(std::sync::Arc::ptr_eq(
                &audio.samples,
                &app.session.audio[&original.asset_id].samples
            ));
            app.session.project.validate().unwrap();
        }
    }
    #[test]
    fn clip_shortcuts_accept_command_and_control_without_duplicate_native_actions() {
        for mac in [false, true] {
            let (mut app, first) = fixture();
            let second = app.session.project.add_track().unwrap();
            let original = app.session.project.tracks[0].clips[0].clone();
            app.selected_clip = Some(original.id);
            app.selected_track = Some(first);
            let ctx = context();
            frame(
                &mut app,
                &ctx,
                vec![clip_key(egui::Key::C, mac), egui::Event::Copy],
            );
            assert!(app.clip_clipboard.is_some());
            assert!(!app.dirty);
            app.selected_track = Some(second);
            app.session.project.transport.playhead_frame = frames(2.0);
            let token = app.clip_clipboard.as_ref().unwrap().token.clone();
            frame(
                &mut app,
                &ctx,
                vec![clip_key(egui::Key::V, mac), egui::Event::Paste(token)],
            );
            assert_eq!(app.session.project.tracks[1].clips.len(), 1);
            assert_eq!(
                app.session.project.tracks[1].clips[0].start_frame,
                frames(2.0)
            );
            app.session.project.transport.playhead_frame = frames(20.0);
            frame(&mut app, &ctx, vec![clip_key(egui::Key::V, mac)]);
            assert_eq!(app.session.project.tracks[1].clips.len(), 2);
            // Ordinary external text must not paste the old internal clip.
            frame(
                &mut app,
                &ctx,
                vec![
                    clip_key(egui::Key::V, mac),
                    egui::Event::Paste("external text".into()),
                ],
            );
            assert_eq!(app.session.project.tracks[1].clips.len(), 2);
            assert!(app.error.is_none());
        }
    }
    #[test]
    fn clip_clipboard_respects_text_editing_busy_dialogs_focus_and_project_changes() {
        for blocked in 0..6 {
            let (mut app, first) = fixture();
            let second = app.session.project.add_track().unwrap();
            app.selected_clip = Some(app.session.project.tracks[0].clips[0].id);
            let ctx = context();
            frame(&mut app, &ctx, vec![egui::Event::Copy]);
            let token = app.clip_clipboard.as_ref().unwrap().token.clone();
            app.selected_track = Some(second);
            let (_sender, receiver) = mpsc::channel();
            match blocked {
                0 => app.job = Some(receiver),
                1 => app.error = Some("Pending error".into()),
                2 => app.unsaved_prompt = true,
                3 => {
                    app.overwrite = Some((
                        PathBuf::from("existing.wav"),
                        app.export_request(ExportSettings::default()),
                    ))
                }
                4 => {}
                _ => {
                    app.track_name_edit = Some(TrackNameEdit {
                        track: first,
                        text: "Audio 1".into(),
                        focus: true,
                    });
                    frame(&mut app, &ctx, vec![]);
                }
            }
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 800.0))),
                    focused: blocked != 4,
                    events: vec![
                        egui::Event::Copy,
                        egui::Event::Paste(if blocked == 5 {
                            "Renamed".into()
                        } else {
                            token.clone()
                        }),
                    ],
                    ..Default::default()
                },
                |ui| app.show(ui),
            );
            output.textures_delta.clear();
            assert!(app.session.project.tracks[1].clips.is_empty());
            assert_eq!(app.clip_clipboard.as_ref().unwrap().token, token);
            assert!(!app.dirty);
            if blocked == 5 {
                assert!(
                    app.track_name_edit
                        .as_ref()
                        .unwrap()
                        .text
                        .contains("Renamed")
                );
                assert_eq!(app.session.project.tracks[0].name, "Audio 1");
            }
        }
        let (mut app, track) = fixture();
        app.selected_clip = Some(app.session.project.tracks[0].clips[0].id);
        app.selected_track = Some(track);
        let ctx = context();
        frame(&mut app, &ctx, vec![egui::Event::Copy]);
        let token = app.clip_clipboard.as_ref().unwrap().token.clone();
        frame(&mut app, &ctx, vec![egui::Event::Paste(token.clone())]);
        assert!(app.error.is_none());
        assert_eq!(app.session.project.tracks[0].clips.len(), 1);
        assert!(app.dirty);
        app.error = None;
        app.pending = Some(Action::New);
        app.perform_pending();
        assert!(app.clip_clipboard.is_none());
        frame(&mut app, &ctx, vec![egui::Event::Paste(token)]);
        assert!(app.session.project.tracks.is_empty());
        assert!(!app.dirty);
    }

    #[test]
    fn new_shortcut_preserves_unsaved_project_and_is_blocked_during_jobs() {
        let (mut app, track) = fixture();
        let ctx = context();
        app.dirty = true;
        frame(&mut app, &ctx, vec![shortcut_event(FileAction::New)]);
        assert!(app.unsaved_prompt);
        assert!(matches!(app.pending, Some(Action::New)));
        assert_eq!(app.session.project.tracks[0].id, track);

        app.unsaved_prompt = false;
        app.pending = None;
        let (_tx, rx) = mpsc::channel();
        app.job = Some(rx);
        frame(&mut app, &ctx, vec![shortcut_event(FileAction::New)]);
        assert!(!app.unsaved_prompt);
        assert!(app.pending.is_none());
        assert_eq!(app.session.project.tracks[0].id, track);
    }

    #[test]
    fn close_project_preserves_unsaved_changes_and_is_blocked_during_jobs() {
        let (mut app, track) = fixture();
        let ctx = context();
        app.dirty = true;
        frame(
            &mut app,
            &ctx,
            vec![shortcut_event(FileAction::CloseProject)],
        );
        assert!(app.unsaved_prompt);
        assert!(matches!(app.pending, Some(Action::CloseProject)));
        assert_eq!(app.session.project.tracks[0].id, track);
        assert!(!app.allow_close);

        // Cancelling retains the original project and its dirty state.
        app.pending = None;
        app.unsaved_prompt = false;
        let (_tx, rx) = mpsc::channel();
        app.job = Some(rx);
        app.perform_file_action(FileAction::CloseProject);
        assert!(app.pending.is_none());
        assert_eq!(app.session.project.tracks[0].id, track);
        assert!(app.dirty);

        app.job = None;
        app.perform_file_action(FileAction::CloseProject);
        app.dirty = false;
        app.unsaved_prompt = false;
        app.perform_pending();
        assert!(app.session.project.tracks.is_empty());
        assert!(app.session.project.assets.is_empty());
        assert!(app.session.folder.is_none());
        assert!(!app.allow_close);
    }

    #[test]
    fn close_project_after_save_resets_the_workspace_without_closing_the_window() {
        let (mut app, _) = fixture();
        let ctx = context();
        frame(&mut app, &ctx, vec![]);
        app.scroll = 20.0;
        app.dirty = true;
        app.perform_file_action(FileAction::CloseProject);
        let saved = app.session.clone();
        let (tx, rx) = mpsc::channel();
        app.job = Some(rx);
        let folder = std::env::temp_dir().join(format!("daw-ui-saved-{}", Id::new_v4()));
        let written = saved.save_snapshot(None).unwrap().save(&folder).unwrap();
        tx.send(Ok(Job::Saved(written))).unwrap();
        let _ = std::fs::remove_dir_all(&folder);
        app.poll();
        assert!(!app.unsaved_prompt);
        assert!(!app.dirty);
        assert!(!app.allow_close);
        assert!(app.pending.is_none());
        assert!(app.session.project.tracks.is_empty());
        assert_eq!(app.session.project.name, "Untitled");
        assert!(app.selected_track.is_none());
        assert!(app.selected_clip.is_none());
        assert!(app.inputs.is_empty());
        assert!(app.lane_bounds.is_empty());
        assert_eq!(app.scroll, 0.0);
    }

    #[test]
    fn save_and_save_as_prompt_for_a_name_and_cancel_without_changes() {
        for save_as in [false, true] {
            for existing in [false, true] {
                if existing && !save_as {
                    continue;
                }
                let (mut app, track) = fixture();
                let ctx = context();
                app.dirty = true;
                if existing {
                    app.session.folder = Some(PathBuf::from("/tmp/existing-project"));
                    app.session.project.name = "Current mix".into();
                }
                let before = format!("{:?}", app.session.project);
                let folder = app.session.folder.clone();
                let action = if save_as {
                    FileAction::SaveAs
                } else {
                    FileAction::Save
                };
                frame(&mut app, &ctx, vec![shortcut_event(action)]);
                frame(&mut app, &ctx, vec![]);
                let draft = app.project_name_dialog.as_ref().unwrap();
                assert_eq!(draft.name, app.session.project.name);
                assert_eq!(draft.save_as, save_as);
                assert!(app.job.is_none());
                assert!(
                    FileAction::ALL
                        .into_iter()
                        .all(|action| !app.file_action_enabled(action))
                );
                let point = Pos2::new(21.0, app.lane_bounds[&track].top() + 47.0);
                frame(
                    &mut app,
                    &ctx,
                    vec![egui::Event::PointerMoved(point), button(point, true)],
                );
                frame(
                    &mut app,
                    &ctx,
                    vec![button(point, false), shortcut_event(FileAction::New)],
                );
                assert_eq!(format!("{:?}", app.session.project), before);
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
                assert!(app.project_name_dialog.is_none());
                assert!(app.pending.is_none());
                assert_eq!(format!("{:?}", app.session.project), before);
                assert_eq!(app.session.folder, folder);
                assert!(app.dirty);
                assert!(app.job.is_none());
                app.save(save_as);
                app.save_named("Draft name".into(), None);
                assert!(app.project_name_dialog.is_none());
                assert_eq!(format!("{:?}", app.session.project), before);
                assert_eq!(app.session.folder, folder);
                assert!(app.dirty);
                assert!(app.job.is_none());
            }
        }
    }

    fn wait_for_save(app: &mut DawUi) {
        let started = std::time::Instant::now();
        while started.elapsed() < Duration::from_secs(30) {
            app.poll();
            if app.job.is_none() && app.regular_save.is_none() {
                return;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        panic!(
            "Background job did not finish within 30 seconds: {}",
            app.busy
        );
    }

    #[test]
    fn saving_a_project_to_a_new_folder_updates_open_recent() {
        let location = SaveLocation::new();
        let mut app = DawUi::default();
        std::fs::create_dir(location.0.join("Occupied")).unwrap();

        app.save_named("Occupied".into(), Some(location.0.clone()));
        wait_for_save(&mut app);
        assert!(app.error.take().is_some());
        assert!(app.recent_projects().is_empty());

        app.save_named("First Save".into(), Some(location.0.clone()));
        wait_for_save(&mut app);
        assert!(app.error.is_none(), "{:?}", app.error);
        assert_eq!(app.recent_projects()[0].name, "First Save");

        app.save_named("Saved Copy".into(), Some(location.0.clone()));
        wait_for_save(&mut app);
        assert!(app.error.is_none(), "{:?}", app.error);
        let saved = settings::AppSettings::from_json(Some(&app.settings.to_json()));
        assert_eq!(saved.recent_projects.len(), 2);
        for (entry, name) in saved
            .recent_projects
            .iter()
            .zip(["Saved Copy", "First Save"])
        {
            assert_eq!(entry.name, name);
            assert_eq!(entry.folder, location.0.join(name).into_os_string());
        }
    }

    #[test]
    fn open_recent_projects_preserves_order_and_uses_the_guarded_open_workflow() {
        let location = SaveLocation::new();
        let projects: Vec<_> = (1..=6)
            .map(|index| location.0.join(format!("Mix {index}")))
            .collect();
        let mut app = DawUi::default();
        for (index, folder) in projects.iter().enumerate() {
            let mut session = Session::default();
            session.project.name = format!("Mix {}", index + 1);
            session.save(folder).unwrap();
            app.open(folder.clone());
            wait_for_save(&mut app);
            assert!(app.error.is_none(), "{:?}", app.error);
        }
        let saved = settings::AppSettings::from_json(Some(&app.settings.to_json()));
        assert_eq!(saved.recent_projects, app.recent_projects());
        let names: Vec<_> = saved
            .recent_projects
            .iter()
            .map(|project| project.name.as_str())
            .collect();
        assert_eq!(names, ["Mix 6", "Mix 5", "Mix 4", "Mix 3", "Mix 2"]);

        app.enable_native_windows();
        app.show_recent_projects();
        let chooser = app.desktop_window().unwrap();
        assert_eq!(chooser.title(), FileAction::OPEN_RECENT_MENU);
        assert!(!app.file_action_enabled(FileAction::Open));
        app.close_desktop_window(chooser);
        assert!(app.desktop_window().is_none());
        assert!(app.file_action_enabled(FileAction::Open));

        let older = saved.recent_projects[4].folder.clone();
        app.midi.audio_take = true;
        app.midi.finalizing = true;
        app.perform_file_action(FileAction::Open);
        app.open_recent_project(older.clone());
        assert!(matches!(app.midi.file_after_audio_take.take(),
            Some(crate::midi::DeferredFileAction::OpenRecent(folder)) if folder == older));
        assert!(app.pending.is_none());
        app.midi.audio_take = false;
        app.midi.finalizing = false;
        app.dirty = true;
        app.open_recent_project(older.clone());
        assert!(app.unsaved_prompt);
        assert!(matches!(&app.pending, Some(Action::Open(folder)) if folder == &projects[1]));
        assert_eq!(app.session.project.name, "Mix 6");
        assert_eq!(app.recent_projects(), saved.recent_projects);

        app.unsaved_prompt = false;
        app.perform_pending();
        wait_for_save(&mut app);
        assert_eq!(app.session.project.name, "Mix 2");
        let names: Vec<_> = app
            .recent_projects()
            .iter()
            .map(|project| project.name.as_str())
            .collect();
        assert_eq!(names, ["Mix 2", "Mix 6", "Mix 5", "Mix 4", "Mix 3"]);

        let before = app.recent_projects().to_vec();
        std::fs::remove_dir_all(&projects[5]).unwrap();
        app.open_recent_project(before[1].folder.clone());
        wait_for_save(&mut app);
        assert!(app.error.is_some());
        assert_eq!(app.session.project.name, "Mix 2");
        assert_eq!(app.recent_projects(), before);
    }

    struct SaveLocation(PathBuf);
    impl SaveLocation {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!("daw-save-test-{}", Id::new_v4()));
            std::fs::create_dir(&path).unwrap();
            Self(path)
        }
    }
    impl Drop for SaveLocation {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn save_as_retargets_stems_before_recording_history_and_preserves_name_edits() {
        for rename in [false, true] {
            let location = SaveLocation::new();
            let wav = TestWav::new();
            let mut app = DawUi::default();
            app.session.import(&wav.0, None, 0).unwrap();
            app.session.project.assets[0].source.kind = "generated".into();
            let original = location.0.join("original");
            app.session.save(&original).unwrap();
            let original_name = app.session.project.name.clone();
            app.ensure_history();
            app.session.project.master.gain_db = -3.0;
            app.mark_dirty();
            app.session = app.history.as_mut().unwrap().undo(&app.session).unwrap();
            assert!(app.history.as_ref().unwrap().can_redo());
            assert!(!app.history.as_ref().unwrap().can_undo());

            let name = if rename {
                "Renamed mix".to_owned()
            } else {
                original_name.clone()
            };
            app.save_named(name.clone(), Some(location.0.clone()));
            wait_for_save(&mut app);
            assert!(app.error.is_none(), "{:?}", app.error);
            assert!(!app.dirty);
            let destination = location.0.join(&name);
            assert_eq!(app.session.folder.as_ref(), Some(&destination));
            // History must use the saved copies, even after the old folder is gone.
            std::fs::remove_dir_all(original).unwrap();
            let history = app.history.as_mut().unwrap();
            assert!(history.is_saved());
            if rename {
                assert!(!history.can_redo(), "a real name edit clears Redo");
                app.session = history.undo(&app.session).unwrap();
                assert_eq!(app.session.project.name, original_name);
                assert!(!history.is_saved());
                assert!(!history.can_undo(), "no relocation-only Undo entry");
                app.session = history.redo(&app.session).unwrap();
                assert_eq!(app.session.project.name, name);
                assert!(history.is_saved());
            } else {
                assert!(history.can_redo(), "relocation alone must preserve Redo");
                assert!(!history.can_undo(), "no relocation-only Undo entry");
                app.session = history.redo(&app.session).unwrap();
                assert_eq!(app.session.project.master.gain_db, -3.0);
                assert!(!history.is_saved());
                app.session = history.undo(&app.session).unwrap();
                assert_eq!(app.session.project.master.gain_db, 0.0);
                assert!(history.is_saved());
                assert!(!history.can_undo());
            }
            assert_eq!(app.session.folder.as_ref(), Some(&destination));
            for asset in &app.session.project.assets {
                let path = app.session.source_path(asset).unwrap();
                assert!(path.starts_with(destination.join("stems")), "{path:?}");
                assert!(path.is_file());
            }
        }
    }

    #[test]
    fn named_save_jobs_update_name_and_folder_only_after_success() {
        let location = SaveLocation::new();
        let wav = TestWav::new();
        let mut app = DawUi::default();
        app.session.import(&wav.0, None, 0).unwrap();
        app.dirty = true;
        let id = app.session.project.project_id;
        app.save(false);
        assert!(app.project_name_dialog.is_some());
        app.save_named("First mix".into(), Some(location.0.clone()));
        assert_eq!(app.session.project.name, "Untitled");
        assert!(app.session.folder.is_none());
        assert!(app.dirty);
        wait_for_save(&mut app);
        assert!(app.error.is_none());
        let first = location.0.join("First mix");
        assert_eq!(app.session.folder, Some(first.clone()));
        assert_eq!(app.session.project.name, "First mix");
        assert_eq!(app.session.project.project_id, id);
        assert!(!app.dirty);
        let original = std::fs::read(first.join("project.json")).unwrap();
        app.save(true);
        assert_eq!(app.project_name_dialog.as_ref().unwrap().name, "First mix");
        app.save_named("Second mix".into(), Some(location.0.clone()));
        assert_eq!(app.session.project.name, "First mix");
        assert_eq!(app.session.folder, Some(first.clone()));
        wait_for_save(&mut app);
        assert!(app.error.is_none());
        let second = location.0.join("Second mix");
        assert_eq!(app.session.folder, Some(second.clone()));
        assert_eq!(app.session.project.name, "Second mix");
        assert_eq!(std::fs::read(first.join("project.json")).unwrap(), original);
        assert_eq!(Session::open(&first).unwrap().project.name, "First mix");
        assert_eq!(Session::open(&second).unwrap().project.name, "Second mix");
        app.session.project.tracks[0].name = "Updated track".into();
        app.dirty = true;
        app.save(false);
        assert!(app.project_name_dialog.is_none());
        assert!(app.regular_save.is_some());
        wait_for_save(&mut app);
        assert!(app.error.is_none());
        assert!(!second.join("Second mix").exists());
        assert_eq!(
            Session::open(&second).unwrap().project.tracks[0].name,
            "Updated track"
        );
        assert_eq!(std::fs::read(first.join("project.json")).unwrap(), original);
    }

    #[test]
    fn save_before_close_waits_for_named_save_and_cancels_on_failure_or_cancellation() {
        for outcome in 0..4 {
            let location = SaveLocation::new();
            let (mut app, _) = fixture();
            let ctx = context();
            app.dirty = true;
            let before = format!("{:?}", app.session.project);
            app.request(Action::CloseProject);
            assert!(app.unsaved_prompt);
            app.save(false);
            assert!(!app.unsaved_prompt);
            assert!(app.project_name_dialog.is_some());
            assert!(matches!(app.pending, Some(Action::CloseProject)));
            match outcome {
                0 => {
                    frame(&mut app, &ctx, vec![]);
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
                1 => app.save_named("Draft".into(), None),
                2 => {
                    app.save_named("Saved mix".into(), Some(location.0.clone()));
                    assert!(!app.session.project.tracks.is_empty());
                    wait_for_save(&mut app);
                    assert_eq!(
                        Session::open(&location.0.join("Saved mix"))
                            .unwrap()
                            .project
                            .name,
                        "Saved mix"
                    );
                    assert!(app.session.project.tracks.is_empty());
                    assert!(!app.dirty);
                }
                _ => {
                    std::fs::create_dir(location.0.join("Occupied")).unwrap();
                    app.save_named("Occupied".into(), Some(location.0.clone()));
                    wait_for_save(&mut app);
                    assert!(app.error.as_ref().unwrap().contains("already exists"));
                    assert!(!location.0.join("Occupied/project.json").exists());
                }
            }
            assert!(app.pending.is_none());
            assert!(!app.unsaved_prompt);
            assert!(app.project_name_dialog.is_none());
            assert!(app.job.is_none());
            assert!(!app.allow_close);
            if outcome != 2 {
                assert_eq!(format!("{:?}", app.session.project), before);
                assert!(app.dirty);
                assert!(app.session.folder.is_none());
            }
        }
    }

    #[test]
    fn export_action_opens_options_and_cancellation_keeps_the_project_unchanged() {
        let (mut app, track) = fixture();
        let ctx = context();
        frame(&mut app, &ctx, vec![]);
        let before = format!("{:?}", app.session.project);
        frame(&mut app, &ctx, vec![shortcut_event(FileAction::Export)]);
        assert_eq!(
            app.export_dialog.as_ref().unwrap().request.settings,
            ExportSettings::default()
        );
        assert!(app.job.is_none());
        assert!(
            FileAction::ALL
                .into_iter()
                .all(|action| !app.file_action_enabled(action))
        );
        app.export_dialog.as_mut().unwrap().request.settings.format = daw_media::ExportFormat::Mp3;
        let point = Pos2::new(21.0, app.lane_bounds[&track].top() + 47.0);
        frame(
            &mut app,
            &ctx,
            vec![egui::Event::PointerMoved(point), button(point, true)],
        );
        frame(&mut app, &ctx, vec![button(point, false)]);
        assert!(!app.session.project.tracks[0].muted);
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
        assert!(app.export_dialog.is_none());
        assert_eq!(app.export_settings, ExportSettings::default());
        assert_eq!(format!("{:?}", app.session.project), before);
        assert!(!app.dirty);
        assert!(app.job.is_none());
        app.perform_file_action(FileAction::Export);
        assert_eq!(
            app.export_dialog.as_ref().unwrap().request.settings,
            ExportSettings::default()
        );
        app.perform_pending();
        app.pending = Some(Action::New);
        app.perform_pending();
        assert!(app.export_dialog.is_none());
    }

    #[test]
    fn export_defaults_follow_loop_time_selection_clips_and_project() {
        let (mut app, track) = fixture();
        let mut second = app.session.project.tracks[0].clips[0].clone();
        second.id = Id::new_v4();
        second.start_frame = second.end() + 1000;
        let clip_range = (second.start_frame, second.end());
        let id = second.id;
        app.session.project.tracks[0].clips.push(second);
        let range = |app: &DawUi| {
            let region = app.export_request(ExportSettings::default()).region;
            assert!(region.include_tail);
            (region.start_frame, region.end_frame)
        };
        assert_eq!(range(&app), (0, clip_range.1));
        app.selected_clip = Some(id);
        assert_eq!(range(&app), clip_range);
        app.portion = Some(portion::ClipPortion {
            tracks: vec![track],
            start_frame: 31,
            end_frame: 67,
        });
        assert_eq!(range(&app), (31, 67));
        app.session.project.transport.r#loop = daw_core::Loop {
            enabled: true,
            start_frame: 100,
            end_frame: clip_range.1 + 1000,
        };
        assert_eq!(range(&app), (100, clip_range.1 + 1000));
    }

    #[test]
    fn timeline_select_all_requires_clip_lane_focus_and_selects_hidden_clips() {
        let (mut app, track) = fixture();
        let mut second = app.session.project.tracks[0].clips[0].clone();
        second.id = Id::new_v4();
        second.start_frame = frames(600.0);
        let other_track = app.session.project.add_track().unwrap();
        app.session.project.tracks[1].clips.push(second.clone());
        let first = app.session.project.tracks[0].clips[0].id;
        let ctx = context();
        let key = || clip_key(egui::Key::A, cfg!(target_os = "macos"));
        let key_up = egui::Event::Key {
            key: egui::Key::A,
            physical_key: None,
            pressed: false,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        frame(&mut app, &ctx, vec![key(), key_up.clone()]);
        assert!(app.selected_clips.is_empty());
        let lane = app.lane_bounds[&track];
        let point = app
            .clip_block(
                lane,
                &app.session.project.tracks[0].clips[0],
                app.session.project.tracks[0].clips[0].start_frame,
            )
            .center();
        frame(
            &mut app,
            &ctx,
            vec![egui::Event::PointerMoved(point), button(point, true)],
        );
        frame(&mut app, &ctx, vec![button(point, false)]);
        assert_eq!(app.selected_clip, Some(first));
        frame(&mut app, &ctx, vec![key(), key_up.clone()]);
        assert_eq!(app.selected_clips, HashSet::from([first, second.id]));
        assert_eq!(app.selected_tracks, HashSet::from([track, other_track]));
        assert_eq!(app.selected_clip, Some(first));
        assert!(!app.dirty);
        let header = Pos2::new(lane.left() - 20.0, point.y);
        frame(
            &mut app,
            &ctx,
            vec![egui::Event::PointerMoved(header), button(header, true)],
        );
        frame(&mut app, &ctx, vec![button(header, false)]);
        app.selected_clips = HashSet::from([first]);
        frame(&mut app, &ctx, vec![key(), key_up]);
        assert_eq!(app.selected_clips, HashSet::from([first]));
    }
    #[test]
    fn export_jobs_use_selected_settings_and_overwrite_retains_them() {
        use daw_media::{ExportChannels, ExportFormat, Mp3Bitrate, WavCodec};
        let wav = TestWav::new();
        let folder = wav.0.parent().unwrap();
        for settings in [
            ExportSettings {
                wav_codec: WavCodec::Pcm16,
                channels: ExportChannels::Mono,
                sample_rate_hz: Some(96_000),
                ..Default::default()
            },
            ExportSettings {
                wav_codec: WavCodec::Float32,
                ..Default::default()
            },
            ExportSettings {
                format: ExportFormat::Mp3,
                mp3_bitrate: Mp3Bitrate::Kbps320,
                ..Default::default()
            },
        ] {
            let mut app = DawUi::default();
            app.session.import(&wav.0, None, 0).unwrap();
            let output = folder.join(format!(
                "export-test-{}.{}",
                Id::new_v4(),
                settings.format.extension()
            ));
            std::fs::write(&output, b"existing").unwrap();
            let request = app.export_request(settings);
            app.export_to(output.clone(), request);
            assert_eq!(app.overwrite, Some((output.clone(), request)));
            assert_eq!(app.export_settings, ExportSettings::default());
            assert!(app.job.is_none());
            assert_eq!(std::fs::read(&output).unwrap(), b"existing");
            app.overwrite = None;
            app.export(output.clone(), true, request);
            assert!(app.job.is_some());
            assert!(app.busy.contains(settings.format.label()));
            for _ in 0..400 {
                app.poll();
                if app.job.is_none() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            assert!(app.job.is_none());
            assert!(app.error.is_none(), "{:?}", app.error);
            let status = app.export_status.as_ref().unwrap();
            assert_eq!(status.state, export_status::State::Complete);
            assert_eq!(status.path, output);
            assert_eq!(status.settings, settings);
            assert_eq!(status.sample_rate_hz, settings.output_sample_rate(48_000));
            assert_eq!(status.frames.load(Ordering::Relaxed), 48000);
            assert!(status.warnings.is_empty());
            let bytes = std::fs::read(&output).unwrap();
            if settings.format == ExportFormat::Mp3 {
                assert_eq!(bytes[0], 0xff);
                assert_eq!(bytes[2] >> 4, 14); // 320 kbps.
            } else {
                let reader = hound::WavReader::open(&output).unwrap();
                assert_eq!(reader.duration(), status.sample_rate_hz);
                assert_eq!(reader.spec().sample_rate, status.sample_rate_hz);
                assert_eq!(
                    reader.spec().channels,
                    if settings.channels == ExportChannels::Mono {
                        1
                    } else {
                        2
                    }
                );
                assert_eq!(
                    reader.spec().bits_per_sample,
                    if settings.wav_codec == WavCodec::Pcm16 {
                        16
                    } else {
                        32
                    }
                );
            }
            app.export_status = None;
            app.perform_file_action(FileAction::Export);
            let reopened = app.export_dialog.take().unwrap();
            assert_eq!(reopened.request.settings, settings);
            assert!(!app.dirty);
            std::fs::remove_file(output).unwrap();
        }
    }
    #[test]
    fn export_status_shows_progress_warnings_and_completion_until_closed() {
        let (mut app, track) = fixture();
        let ctx = context();
        frame(&mut app, &ctx, vec![]);
        let original = format!("{:?}", app.session.project);
        let mut status = export_status::ExportStatus::new(
            PathBuf::from("/tmp/report.wav"),
            ExportSettings::default(),
            48_000,
            10000,
            vec!["Missing source: missing.wav".into()],
        );
        status.frames.store(1000, Ordering::Relaxed);
        status.state = export_status::State::Running;
        app.export_status = Some(status);
        let (tx, rx) = mpsc::channel();
        app.job = Some(rx);
        app.busy = "Exporting stereo WAV".into();
        let has_text = |shapes: &[egui::epaint::ClippedShape], label: &str| {
            shapes.iter().any(|shape| matches!(&shape.shape, egui::Shape::Text(text) if text.galley.text() == label))
        };
        frame(&mut app, &ctx, vec![]);
        let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
        for label in [
            "Export status",
            "Rendering and encoding audio…",
            "10%",
            "Destination",
            "/tmp/report.wav",
            "Warnings",
            "Missing source: missing.wav",
        ] {
            assert!(has_text(&shapes, label), "Missing status item: {label}");
        }
        let close = shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Text(text) if text.galley.text() == "Close" => {
                    Some(text.pos + text.galley.size() * 0.5)
                }
                _ => None,
            })
            .expect("Running export keeps Close in the footer");
        frame(
            &mut app,
            &ctx,
            vec![egui::Event::PointerMoved(close), button(close, true)],
        );
        frame(&mut app, &ctx, vec![button(close, false)]);
        assert!(app.export_status.is_some());
        assert!(
            FileAction::ALL
                .into_iter()
                .all(|action| !app.file_action_enabled(action))
        );
        let point = Pos2::new(21.0, app.lane_bounds[&track].top() + 47.0);
        frame(
            &mut app,
            &ctx,
            vec![egui::Event::PointerMoved(point), button(point, true)],
        );
        frame(&mut app, &ctx, vec![button(point, false)]);
        let escape = egui::Event::Key {
            key: egui::Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Default::default(),
        };
        frame(&mut app, &ctx, vec![escape]);
        assert!(app.export_status.is_some());
        app.export_status
            .as_ref()
            .unwrap()
            .frames
            .store(10000, Ordering::Relaxed);
        let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
        assert!(has_text(&shapes, "Finalizing audio file…"));
        assert!(has_text(&shapes, "99%"));
        tx.send(Ok(Job::Exported(vec![
            "Missing source: missing.wav".into(),
            "Master output clipped".into(),
        ])))
        .unwrap();
        let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
        assert!(app.job.is_none());
        assert_eq!(
            app.export_status.as_ref().unwrap().state,
            export_status::State::Complete
        );
        for label in ["Export complete", "100%", "Master output clipped", "Close"] {
            assert!(has_text(&shapes, label), "Missing completed item: {label}");
        }
        assert!(app.error.is_none());
        assert!(app.notices.is_empty());
        assert!(!app.file_action_enabled(FileAction::Export));
        frame(&mut app, &ctx, vec![shortcut_event(FileAction::New)]);
        assert_eq!(format!("{:?}", app.session.project), original);
        // Long paths and diagnostic lists scroll without moving Close out of the window.
        let status = app.export_status.as_mut().unwrap();
        status.path = PathBuf::from(format!("/tmp/{}report.wav", "directory/".repeat(100)));
        status.warnings = (0..100)
            .map(|index| format!("Missing source: recording-{index}.wav"))
            .collect();
        frame(&mut app, &ctx, vec![]);
        let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
        let close = shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Text(text) if text.galley.text() == "Close" => {
                    Some(text.pos + text.galley.size() * 0.5)
                }
                _ => None,
            })
            .unwrap();
        assert!(egui::Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 800.0)).contains(close));
        frame(
            &mut app,
            &ctx,
            vec![egui::Event::PointerMoved(close), button(close, true)],
        );
        frame(&mut app, &ctx, vec![button(close, false)]);
        assert!(app.export_status.is_none());
        assert!(app.file_action_enabled(FileAction::Export));
        assert_eq!(format!("{:?}", app.session.project), original);
        assert!(!app.dirty);
    }
    #[test]
    fn export_errors_and_worker_disconnect_stay_in_the_status_dialog() {
        for disconnect in [false, true] {
            let (mut app, _) = fixture();
            let ctx = context();
            app.export_status = Some(export_status::ExportStatus::new(
                PathBuf::from("/tmp/report.mp3"),
                ExportSettings {
                    format: daw_media::ExportFormat::Mp3,
                    ..Default::default()
                },
                48_000,
                10000,
                vec!["Missing source: missing.wav".into()],
            ));
            let (tx, rx) = mpsc::channel();
            app.job = Some(rx);
            let error = if disconnect {
                "Background operation stopped unexpectedly"
            } else {
                tx.send(Err("Cannot write export destination".into()))
                    .unwrap();
                "Cannot write export destination"
            };
            drop(tx);
            frame(&mut app, &ctx, vec![]);
            let status = app.export_status.as_ref().unwrap();
            assert_eq!(status.state, export_status::State::Failed(error.into()));
            assert_eq!(status.warnings, ["Missing source: missing.wav"]);
            assert!(app.error.is_none());
            assert!(app.job.is_none());
            let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
            for label in [
                "Export failed",
                "Error",
                error,
                "Warnings",
                "Missing source: missing.wav",
                "Close",
            ] {
                assert!(shapes.iter().any(|shape| matches!(&shape.shape, egui::Shape::Text(text) if text.galley.text() == label)), "Missing failure item: {label}");
            }
            assert!(!app.file_action_enabled(FileAction::Export));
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
            assert!(app.export_status.is_none());
            assert!(app.file_action_enabled(FileAction::Export));
            assert!(!app.dirty);
        }
    }
    #[test]
    fn save_as_shortcut_takes_precedence_and_empty_export_is_disabled() {
        let app = DawUi::default();
        let ctx = context();
        let mut selected = None;
        let mut output = ctx.run_ui(
            egui::RawInput {
                events: vec![shortcut_event(FileAction::SaveAs)],
                ..Default::default()
            },
            |ui| selected = app.take_file_shortcut(ui.ctx()),
        );
        output.textures_delta.clear();
        assert_eq!(selected, Some(FileAction::SaveAs));
        assert!(!app.file_action_enabled(FileAction::Export));
        assert!(app.file_action_enabled(FileAction::Import));
    }

    #[test]
    fn native_menu_owns_shortcuts_and_uses_guarded_file_actions() {
        let (mut app, track) = fixture();
        let ctx = context();
        app.use_native_menu();
        frame(&mut app, &ctx, vec![shortcut_event(FileAction::New)]);
        assert_eq!(app.session.project.tracks[0].id, track);

        app.error = Some("Pending error".into());
        app.perform_file_action(FileAction::New);
        assert_eq!(app.session.project.tracks[0].id, track);
        app.error = None;
        app.perform_file_action(FileAction::New);
        assert!(app.session.project.tracks.is_empty());
    }

    #[test]
    fn timeline_scrollbar_moves_lanes_without_changing_tracks() {
        let (mut app, track) = fixture();
        let ctx = context();
        frame(&mut app, &ctx, vec![]);
        let lane = app.lane_bounds[&track];
        let start = app.scrollbar_bounds.left_center() + Vec2::new(30.0, -1.0);
        let end = start + Vec2::new(80.0, 0.0);
        frame(
            &mut app,
            &ctx,
            vec![egui::Event::PointerMoved(start), button(start, true)],
        );
        frame(&mut app, &ctx, vec![egui::Event::PointerMoved(end)]);
        frame(&mut app, &ctx, vec![button(end, false)]);
        assert!(
            app.scroll > 0.0,
            "scrollbar did not move: {:?}",
            app.scrollbar_bounds
        );
        assert_eq!(app.lane_bounds[&track], lane);
        assert!(!app.dirty);
    }
    fn trackpad_scroll(pointer: Pos2, delta: Vec2) -> Vec<egui::Event> {
        vec![
            egui::Event::PointerMoved(pointer),
            egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: Vec2::ZERO,
                modifiers: Default::default(),
                phase: egui::TouchPhase::Start,
            },
            egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta,
                modifiers: Default::default(),
                phase: egui::TouchPhase::Move,
            },
        ]
    }
    #[test]
    fn timeline_pinch_anchors_zoom_and_paints_it_without_editing() {
        for area in 0..4 {
            let (mut app, track) = fixture();
            app.scroll = 2.0;
            app.session.project.tracks[0].clips[0].start_frame = frames(4.0);
            let original = app.session.project.tracks[0].clips[0].clone();
            let before = format!("{:?}", app.session.project);
            let ctx = context();
            frame(&mut app, &ctx, vec![]);
            let lane = app.lane_bounds[&track];
            let pointer = if area == 3 {
                app.scrollbar_bounds.left_center() + Vec2::new(180.0, 0.0)
            } else {
                lane.min + Vec2::new(180.0, [-29.0, 30.0, 140.0][area])
            };
            let offset = f64::from(pointer.x - lane.left());
            let anchor = app.scroll + offset / f64::from(app.zoom);
            let ui_scale = ctx.zoom_factor();
            for factor in [2.0, 0.5, 1.5] {
                let expected = app.zoom * factor;
                let shapes = frame_shapes(
                    &mut app,
                    &ctx,
                    vec![
                        egui::Event::PointerMoved(pointer),
                        egui::Event::Zoom(factor),
                    ],
                    Vec2::new(1280.0, 800.0),
                );
                assert_eq!(app.zoom, expected);
                assert!((app.scroll + offset / f64::from(app.zoom) - anchor).abs() < 0.00001);
                let block = app.clip_block(lane, &original, original.start_frame);
                assert!(
                    shapes
                        .iter()
                        .any(|shape| matches!(&shape.shape, egui::Shape::Rect(rect)
                    if rect.rect == block && rect.fill == theme::MISSING))
                );
                frame(&mut app, &ctx, vec![]);
                assert_eq!(app.zoom, expected);
                assert!((app.scroll + offset / f64::from(app.zoom) - anchor).abs() < 0.00001);
                assert_eq!(ctx.zoom_factor(), ui_scale);
                assert_eq!(format!("{:?}", app.session.project), before);
                assert!(!app.dirty);
                assert!(app.error.is_none());
            }
        }
    }

    #[test]
    fn timeline_pinch_clamps_zoom_and_scroll_and_respects_input_guards() {
        let (mut app, track) = fixture();
        let ctx = context();
        frame(&mut app, &ctx, vec![]);
        let lane = app.lane_bounds[&track];
        let pointer = lane.min + Vec2::new(180.0, 30.0);
        for (factor, zoom) in [(1_000_000.0, MAX_ZOOM), (0.000001, MIN_ZOOM)] {
            frame(
                &mut app,
                &ctx,
                vec![
                    egui::Event::PointerMoved(pointer),
                    egui::Event::Zoom(factor),
                ],
            );
            assert_eq!(app.zoom, zoom);
            let maximum =
                (app.timeline_extent() - f64::from(lane.width()) / f64::from(zoom)).max(0.0);
            assert!((0.0..=maximum).contains(&app.scroll));
        }
        assert_eq!(app.scroll, 0.0);
        app.zoom = 70.0;
        app.scroll = app.timeline_extent() - f64::from(lane.width()) / f64::from(app.zoom);
        let right = lane.right_center() - Vec2::new(1.0, 0.0);
        frame(
            &mut app,
            &ctx,
            vec![egui::Event::PointerMoved(right), egui::Event::Zoom(0.5)],
        );
        let maximum = app.timeline_extent() - f64::from(lane.width()) / f64::from(app.zoom);
        assert!((app.scroll - maximum).abs() < 0.0001);
        for factor in [0.0, -1.0, f32::NAN, f32::INFINITY] {
            let zoom = app.zoom;
            let scroll = app.scroll;
            frame(
                &mut app,
                &ctx,
                vec![
                    egui::Event::PointerMoved(pointer),
                    egui::Event::Zoom(factor),
                ],
            );
            assert_eq!(app.zoom, zoom);
            assert!((app.scroll - scroll).abs() < 0.0001);
        }
        for blocked in 0..9 {
            let (mut app, track) = fixture();
            let ctx = context();
            let (_sender, receiver) = mpsc::channel();
            frame(&mut app, &ctx, vec![]);
            let mut pointer = app.lane_bounds[&track].min + Vec2::new(80.0, 30.0);
            match blocked {
                0 => pointer.x = 30.0,
                1 => pointer.y = app.transport_bounds[0].center().y,
                2 => pointer.y = app.scrollbar_bounds.bottom() + 10.0,
                3 => app.error = Some("Blocked".into()),
                4 => app.unsaved_prompt = true,
                5 => {
                    app.overwrite = Some((
                        PathBuf::from("blocked.wav"),
                        app.export_request(ExportSettings::default()),
                    ))
                }
                6 => app.job = Some(receiver),
                7 => {
                    app.drag = Some(Drag {
                        clip: app.session.project.tracks[0].clips[0].clone(),
                        track,
                        mode: ClipDragMode::Move,
                        origin: pointer,
                        duplicate: false,
                        edge_mode: None,
                        linked_boundary: false,
                        clips: Vec::new(),
                    })
                }
                _ => {}
            }
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 800.0))),
                    focused: blocked != 8,
                    events: vec![egui::Event::PointerMoved(pointer), egui::Event::Zoom(2.0)],
                    ..Default::default()
                },
                |ui| app.show(ui),
            );
            output.textures_delta.clear();
            assert_eq!(app.zoom, 70.0, "guard {blocked}");
            assert_eq!(app.scroll, 0.0);
            assert!(!app.dirty);
        }
    }

    #[test]
    fn horizontal_trackpad_swipes_scroll_the_timeline_and_clamp_without_editing() {
        for zoom in [70.0, 140.0] {
            for y in [-29.0, 40.0, 90.0] {
                let (mut app, track) = fixture();
                app.zoom = zoom;
                app.session.project.tracks[0].clips[0].start_frame = frames(2.0);
                let original = app.session.project.tracks[0].clips[0].clone();
                let ctx = context();
                frame(&mut app, &ctx, vec![]);
                let lane = app.lane_bounds[&track];
                let pointer = lane.min + Vec2::new(80.0, y);
                let maximum = app.timeline_extent()
                    - f64::from(app.scrollbar_bounds.width()) / f64::from(zoom);
                for (delta, expected) in [
                    (-0.5 * zoom, 0.5),
                    (0.25 * zoom, 0.25),
                    (zoom, 0.0),
                    (-90_000.0, maximum),
                    (90_000.0, 0.0),
                ] {
                    let shapes = frame_shapes(
                        &mut app,
                        &ctx,
                        trackpad_scroll(pointer, Vec2::new(delta, 0.0)),
                        Vec2::new(1280.0, 800.0),
                    );
                    assert!(
                        (app.scroll - expected).abs() < 0.00001,
                        "{} != {expected}",
                        app.scroll
                    );
                    assert_eq!(app.lane_bounds[&track], lane);
                    if expected <= 0.5 {
                        let block = app.clip_block(lane, &original, original.start_frame);
                        assert!(
                            shapes
                                .iter()
                                .any(|shape| matches!(&shape.shape, egui::Shape::Rect(rect)
                            if rect.rect == block && rect.fill == theme::MISSING))
                        );
                    }
                    // The scrollbar retains the swipe position on the next frame.
                    frame(&mut app, &ctx, vec![]);
                    assert!((app.scroll - expected).abs() < 0.00001);
                    assert!(!app.dirty);
                    assert!(app.error.is_none());
                }
                let clip = &app.session.project.tracks[0].clips[0];
                assert_eq!(
                    (
                        clip.start_frame,
                        clip.source_offset_frame,
                        clip.length_frames,
                        clip.repeat
                    ),
                    (
                        original.start_frame,
                        original.source_offset_frame,
                        original.length_frames,
                        original.repeat
                    )
                );
                assert_eq!(app.session.project.transport.playhead_frame, 0);
                assert_eq!(app.session.project.transport.r#loop.start_frame, 0);
                assert_eq!(app.session.project.transport.r#loop.end_frame, frames(2.0));
            }
        }
        // When the full extent fits, swiping must keep the offset at zero.
        let mut app = DawUi {
            zoom: 1.0,
            ..Default::default()
        };
        let ctx = context();
        frame(&mut app, &ctx, vec![]);
        let pointer = app.scrollbar_bounds.center() - Vec2::new(0.0, 100.0);
        frame(
            &mut app,
            &ctx,
            trackpad_scroll(pointer, Vec2::new(-200.0, 0.0)),
        );
        assert_eq!(app.scroll, 0.0);
    }
    #[test]
    fn timeline_swipes_preserve_vertical_scrolling_and_respect_hover_and_disabled_ui() {
        let (mut app, track) = fixture();
        for _ in 0..7 {
            app.session.project.add_track().unwrap();
        }
        app.scroll = 1.0;
        let ctx = context();
        let size = Vec2::new(900.0, 450.0);
        frame_sized(&mut app, &ctx, vec![], size);
        let lane = app.lane_bounds[&track];
        let master = app.master_bounds;
        let pointer = lane.min + Vec2::new(80.0, 40.0);
        // A diagonal swipe keeps its vertical component for the track scroll area.
        frame_sized(
            &mut app,
            &ctx,
            trackpad_scroll(pointer, Vec2::new(-35.0, -80.0)),
            size,
        );
        frame_sized(&mut app, &ctx, vec![], size);
        assert!((app.scroll - 1.5).abs() < 0.00001);
        assert!(app.lane_bounds[&track].top() < lane.top());
        assert_eq!(app.master_bounds, master);
        for pointer in [
            Pos2::new(30.0, pointer.y),
            master.center(),
            Pos2::new(pointer.x, app.transport_bounds[0].center().y),
            Pos2::new(pointer.x, app.scrollbar_bounds.bottom() + 10.0),
        ] {
            frame_sized(
                &mut app,
                &ctx,
                trackpad_scroll(pointer, Vec2::new(-70.0, 0.0)),
                size,
            );
            assert!((app.scroll - 1.5).abs() < 0.00001);
        }
        let (_sender, receiver) = mpsc::channel();
        app.job = Some(receiver);
        frame_sized(
            &mut app,
            &ctx,
            trackpad_scroll(pointer, Vec2::new(-70.0, 0.0)),
            size,
        );
        assert!((app.scroll - 1.5).abs() < 0.00001);
        assert_eq!(app.master_bounds, master);
        assert!(!app.dirty);
        assert!(app.error.is_none());
    }
    #[test]
    fn add_track_button_remains_enabled_beyond_four_tracks() {
        let (mut app, _track) = fixture();
        let ctx = context();
        frame(&mut app, &ctx, vec![]);
        let add = Pos2::new(
            app.arrangement.ruler_bounds.left() - TIMELINE_HEADER_SPAN
                + f32::from(theme::TOOLBAR_PADDING)
                + 14.0,
            app.arrangement.ruler_bounds.center().y,
        );
        for expected in 2..=8 {
            frame(
                &mut app,
                &ctx,
                vec![egui::Event::PointerMoved(add), button(add, true)],
            );
            frame(&mut app, &ctx, vec![button(add, false)]);
            assert_eq!(app.session.project.tracks.len(), expected - 1);
            let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
            let item = shapes
                .iter()
                .find_map(|shape| match &shape.shape {
                    egui::Shape::Text(text) if text.galley.text() == "Add audio track" => {
                        Some(text.pos + text.galley.size() * 0.5)
                    }
                    _ => None,
                })
                .expect("add audio track dropdown item");
            frame(
                &mut app,
                &ctx,
                vec![egui::Event::PointerMoved(item), button(item, true)],
            );
            frame(&mut app, &ctx, vec![button(item, false)]);
            assert_eq!(app.session.project.tracks.len(), expected);
            assert_eq!(
                app.selected_track,
                Some(app.session.project.tracks.last().unwrap().id)
            );
            assert!(app.dirty);
        }
    }
    #[test]
    fn master_stays_pinned_while_tracks_scroll_and_window_resizes() {
        let (mut app, track) = fixture();
        for _ in 0..7 {
            app.session.project.add_track().unwrap();
        }
        let ctx = context();
        // Eight compact tracks must overflow to exercise scrolling.
        let size = Vec2::new(900.0, 450.0);
        frame_sized(&mut app, &ctx, vec![], size);
        let master = app.master_bounds;
        let lane = app.lane_bounds[&track];
        assert_eq!(master.width(), TRACK_WIDTH);
        assert_eq!(master.height(), MASTER_HEIGHT);
        assert_eq!(master.bottom(), app.scrollbar_bounds.bottom());
        frame_sized(
            &mut app,
            &ctx,
            vec![
                egui::Event::PointerMoved(lane.min + Vec2::new(30.0, 40.0)),
                egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: Vec2::new(0.0, -200.0),
                    modifiers: Default::default(),
                    phase: egui::TouchPhase::Move,
                },
            ],
            size,
        );
        frame_sized(&mut app, &ctx, vec![], size);
        assert!(app.lane_bounds[&track].top() < lane.top());
        assert_eq!(app.master_bounds, master);
        assert!(!app.dirty);
        assert_eq!(app.session.project.tracks.len(), 8);

        frame_sized(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
        assert_eq!(app.master_bounds.bottom(), app.scrollbar_bounds.bottom());
        assert!(app.master_bounds.top() > master.top());
        assert_eq!(app.master_bounds.height(), MASTER_HEIGHT);
    }
    #[test]
    fn clip_header_drag_moves_by_total_distance() {
        let (mut app, track) = fixture();
        let ctx = context();
        frame(&mut app, &ctx, vec![]);
        let start = app.lane_bounds[&track].min + Vec2::new(20.0, 12.0);
        frame(
            &mut app,
            &ctx,
            vec![egui::Event::PointerMoved(start), button(start, true)],
        );
        let middle = start + Vec2::new(35.0, 0.0);
        frame(&mut app, &ctx, vec![egui::Event::PointerMoved(middle)]);
        let end = start + Vec2::new(70.0, 0.0);
        frame(&mut app, &ctx, vec![egui::Event::PointerMoved(end)]);
        frame(&mut app, &ctx, vec![button(end, false)]);
        assert_eq!(app.session.project.tracks[0].clips[0].start_frame, 48000);
        assert!(app.dirty);
    }
    #[test]
    fn musical_ruler_seek_and_loop_match_the_project_tempo() {
        let (mut app, track) = fixture();
        app.session.project.tempo_bpm = 60.0;
        let original_clip = app.session.project.tracks[0].clips[0].clone();
        let ctx = context();
        frame(&mut app, &ctx, vec![]);
        frame(&mut app, &ctx, vec![]);
        let lane = app.lane_bounds[&track];
        let bar_two = app
            .musical_timeline()
            .ticks(lane.width())
            .find(|tick| tick.beat == 4.0)
            .unwrap()
            .x;
        let label = Pos2::new(
            lane.left() + bar_two + 3.0,
            app.arrangement.ruler_bounds.bottom() - 10.0,
        );
        frame(
            &mut app,
            &ctx,
            vec![egui::Event::PointerMoved(label), button(label, true)],
        );
        frame(&mut app, &ctx, vec![button(label, false)]);
        assert_eq!(app.session.project.transport.playhead_frame, frames(4.0));
        assert_eq!(
            musical_time::monitor(app.session.project.transport.playhead_frame, 60.0),
            "0002.01"
        );
        let start = Pos2::new(
            lane.left() + bar_two,
            app.arrangement.ruler_bounds.bottom() - 29.0,
        );
        let end = start + Vec2::new(280.0, 0.0);
        frame(
            &mut app,
            &ctx,
            vec![egui::Event::PointerMoved(start), button(start, true)],
        );
        frame(&mut app, &ctx, vec![egui::Event::PointerMoved(end)]);
        frame(&mut app, &ctx, vec![button(end, false)]);
        let region = &app.session.project.transport.r#loop;
        assert_eq!(region.start_frame, frames(4.0));
        assert_eq!(region.end_frame, frames(8.0));
        assert_eq!(musical_time::monitor(region.end_frame, 60.0), "0003.01");
        app.session.project.tempo_bpm = 120.0;
        assert_eq!(musical_time::monitor(region.start_frame, 120.0), "0003.01");
        let clip = &app.session.project.tracks[0].clips[0];
        assert_eq!(clip.start_frame, original_clip.start_frame);
        assert_eq!(clip.length_frames, original_clip.length_frames);
        assert_eq!(clip.source_offset_frame, original_clip.source_offset_frame);
    }
    #[test]
    fn ruler_selects_a_loop_and_track_controls_align() {
        let (mut app, track) = fixture();
        app.session.project.transport.r#loop = Default::default();
        let ctx = context();
        frame(&mut app, &ctx, vec![]);
        let lane = app.lane_bounds[&track];
        let start = Pos2::new(
            lane.left() + 70.0,
            app.arrangement.ruler_bounds.bottom() - 29.0,
        );
        frame(
            &mut app,
            &ctx,
            vec![egui::Event::PointerMoved(start), button(start, true)],
        );
        let end = start + Vec2::new(140.0, 0.0);
        frame(&mut app, &ctx, vec![egui::Event::PointerMoved(end)]);
        frame(&mut app, &ctx, vec![button(end, false)]);
        let region = &app.session.project.transport.r#loop;
        assert_eq!(region.start_frame, 48000);
        assert_eq!(region.end_frame, 144000);
        assert!(app.dirty);
        app.session.project.transport.r#loop.enabled = true;
        app.dirty = false;
        let start = Pos2::new(
            lane.left() + 70.0,
            app.arrangement.ruler_bounds.bottom() - 29.0,
        );
        let end = start + Vec2::new(0.0, 15.0);
        frame(
            &mut app,
            &ctx,
            vec![egui::Event::PointerMoved(start), button(start, true)],
        );
        frame(&mut app, &ctx, vec![egui::Event::PointerMoved(end)]);
        frame(&mut app, &ctx, vec![button(end, false)]);
        app.session.project.validate().unwrap();
        assert_eq!(app.session.project.transport.r#loop.end_frame, 144000);
        assert!(app.error.is_none());
        assert!(!app.dirty);
    }

    #[test]
    fn timeline_gap_keeps_ruler_lanes_and_horizontal_separators_aligned() {
        let (mut app, track) = fixture();
        let next_track = app.session.project.add_track().unwrap();
        let ctx = context();
        let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
        let ruler = app.arrangement.ruler_bounds;
        let lane = app.lane_bounds[&track];
        let next_lane = app.lane_bounds[&next_track];
        let master = app.master_bounds;
        assert_eq!(lane.left() - master.right(), 16.0);
        assert_eq!(ruler.left(), lane.left());
        assert_eq!(next_lane.left(), lane.left());
        assert_eq!(app.scrollbar_bounds.left(), lane.left());
        assert_eq!(ruler.bottom(), lane.top());
        assert_eq!(lane.bottom(), next_lane.top());

        let stroke = Stroke::new(1.0, theme::palette(&ctx).border);
        for (right, y) in [(ruler.right(), lane.top()), (lane.right(), lane.bottom())] {
            let y = y - 0.5;
            assert!(shapes.iter().any(|shape| matches!(&shape.shape,
                egui::Shape::LineSegment { points, stroke: line_stroke }
                    if *line_stroke == stroke
                        && *points == [Pos2::new(master.left(), y), Pos2::new(right, y)]
            )));
        }
    }

    #[test]
    fn ruler_upper_selection_resizes_moves_and_paints_only_in_the_label_band() {
        for (zoom, scroll) in [(70.0, 0.0), (140.0, 1.0)] {
            let (mut app, track) = fixture();
            app.zoom = zoom;
            app.scroll = scroll;
            app.session.project.transport.playhead_frame = frames(8.0);
            let region = &mut app.session.project.transport.r#loop;
            region.start_frame = frames(2.0);
            region.end_frame = frames(5.0);
            region.enabled = true;
            let ctx = context();
            frame(&mut app, &ctx, vec![]);
            let lane = app.lane_bounds[&track];
            let ruler = app.arrangement.ruler_bounds;
            let point = |seconds: f64| {
                Pos2::new(
                    lane.left() + (seconds - scroll) as f32 * zoom,
                    ruler.bottom() - 29.0,
                )
            };
            for (start, end, expected) in [
                (point(2.0), point(3.0), (3.0, 5.0)),
                (point(5.0), point(6.0), (3.0, 6.0)),
                (point(4.0), point(5.0), (4.0, 7.0)),
                (point(5.0), point(-10.0), (0.0, 3.0)),
            ] {
                frame(
                    &mut app,
                    &ctx,
                    vec![egui::Event::PointerMoved(start), button(start, true)],
                );
                frame(&mut app, &ctx, vec![egui::Event::PointerMoved(end)]);
                let region = app.displayed_loop();
                assert_eq!(
                    (region.start_frame, region.end_frame),
                    (frames(expected.0), frames(expected.1))
                );
                frame(&mut app, &ctx, vec![button(end, false)]);
                assert!(app.loop_drag.is_none());
                assert!(app.dirty);
                app.session.project.validate().unwrap();
            }
            let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
            let top = ruler.top() + range_selection::INSET;
            let bottom = ruler.top() + range_selection::LANE_HEIGHT - range_selection::INSET;
            let fill = theme::LOOP_COLOR.gamma_multiply(0.32);
            let band = Rect::from_min_max(
                Pos2::new(point(0.0).x, top),
                Pos2::new(point(3.0).x, bottom),
            );
            assert!(shapes.iter().any(|shape| matches!(&shape.shape, egui::Shape::Rect(rect)
                if rect.rect == band && rect.fill == fill && shape.clip_rect.left() == lane.left())));
            assert!(
                !shapes
                    .iter()
                    .any(|shape| matches!(&shape.shape, egui::Shape::Rect(rect)
                if rect.fill == fill && rect.rect.bottom() > bottom))
            );
            assert!(shapes.iter().any(|shape| matches!(&shape.shape, egui::Shape::Rect(rect)
                if rect.fill == theme::LOOP_COLOR && rect.rect.width() == 2.0 && rect.rect.height() == 8.0)));
            assert_eq!(app.session.project.transport.playhead_frame, frames(8.0));
            assert!(app.session.project.transport.r#loop.enabled);
            assert_eq!(app.session.project.tracks[0].clips[0].start_frame, 0);
            assert_eq!(app.session.project.tracks[0].clips[0].length_frames, 480000);
            assert!(app.error.is_none());
        }
    }
    #[test]
    fn ruler_resizing_clamps_and_interrupted_selection_drags_restore_the_range() {
        for left in [true, false] {
            let (mut app, track) = fixture();
            let region = &mut app.session.project.transport.r#loop;
            region.start_frame = frames(1.0);
            region.end_frame = frames(3.0);
            region.enabled = true;
            let ctx = context();
            frame(&mut app, &ctx, vec![]);
            let lane = app.lane_bounds[&track];
            let start = Pos2::new(
                lane.left() + if left { 70.0 } else { 210.0 },
                app.arrangement.ruler_bounds.bottom() - 29.0,
            );
            let end = start + Vec2::new(if left { 500.0 } else { -500.0 }, 25.0);
            frame(
                &mut app,
                &ctx,
                vec![egui::Event::PointerMoved(start), button(start, true)],
            );
            frame(&mut app, &ctx, vec![egui::Event::PointerMoved(end)]);
            let region = app.displayed_loop();
            assert_eq!(region.end_frame - region.start_frame, 1);
            app.session.project.validate().unwrap();
            frame(&mut app, &ctx, vec![button(end, false)]);
            assert!(app.error.is_none());
        }
        for focus_loss in [false, true] {
            let (mut app, track) = fixture();
            let region = &mut app.session.project.transport.r#loop;
            region.start_frame = frames(1.0);
            region.end_frame = frames(3.0);
            region.enabled = true;
            let ctx = context();
            frame(&mut app, &ctx, vec![]);
            let lane = app.lane_bounds[&track];
            let start = Pos2::new(
                lane.left() + 280.0,
                app.arrangement.ruler_bounds.bottom() - 29.0,
            );
            let end = start + Vec2::new(140.0, 0.0);
            frame(
                &mut app,
                &ctx,
                vec![egui::Event::PointerMoved(start), button(start, true)],
            );
            frame(&mut app, &ctx, vec![egui::Event::PointerMoved(end)]);
            assert_eq!(app.displayed_loop().start_frame, frames(4.0));
            assert!(!app.dirty);
            let (sender, receiver) = mpsc::channel();
            if focus_loss {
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
                app.job = Some(receiver);
                frame(&mut app, &ctx, vec![]);
            }
            let region = &app.session.project.transport.r#loop;
            assert_eq!(
                (region.start_frame, region.end_frame),
                (frames(1.0), frames(3.0))
            );
            assert!(region.enabled);
            assert!(app.loop_drag.is_none());
            assert!(!app.dirty);
            assert!(app.error.is_none());
            drop(sender);
        }
    }
    #[test]
    fn ruler_playhead_marker_drags_live_and_clamps_at_the_track_start() {
        let (mut app, track) = fixture();
        app.scroll = 1.0;
        app.session.project.transport.playhead_frame = frames(2.0);
        app.session.project.transport.r#loop.start_frame = frames(1.0);
        app.session.project.transport.r#loop.end_frame = frames(3.0);
        let ctx = context();
        frame(&mut app, &ctx, vec![]);
        let lane = app.lane_bounds[&track];
        let marker = Pos2::new(
            lane.left() + 70.0,
            app.arrangement.ruler_bounds.bottom() - 10.0,
        );
        frame(
            &mut app,
            &ctx,
            vec![egui::Event::PointerMoved(marker), button(marker, true)],
        );
        let left = marker - Vec2::new(500.0, 0.0);
        frame(&mut app, &ctx, vec![egui::Event::PointerMoved(left)]);
        assert_eq!(app.session.project.transport.playhead_frame, 0);
        let right = marker + Vec2::new(140.0, -25.0);
        frame(&mut app, &ctx, vec![egui::Event::PointerMoved(right)]);
        assert_eq!(app.session.project.transport.playhead_frame, frames(4.0));
        frame(&mut app, &ctx, vec![button(right, false)]);
        let region = &app.session.project.transport.r#loop;
        assert_eq!(
            (region.start_frame, region.end_frame),
            (frames(1.0), frames(3.0))
        );
        assert!(app.loop_drag.is_none());
        assert!(app.error.is_none());
    }
    #[test]
    fn ruler_lower_band_seeks_without_editing_selection() {
        let (mut app, track) = fixture();
        app.session.project.transport.r#loop.start_frame = 48000;
        app.session.project.transport.r#loop.end_frame = 144000;
        let ctx = context();
        frame(&mut app, &ctx, vec![]);
        let lane = app.lane_bounds[&track];
        let start = Pos2::new(
            lane.left() + 280.0,
            app.arrangement.ruler_bounds.bottom() - 10.0,
        );
        // A playhead drag must retain its role when it enters the upper band.
        let end = start + Vec2::new(140.0, -25.0);
        frame(
            &mut app,
            &ctx,
            vec![egui::Event::PointerMoved(start), button(start, true)],
        );
        frame(&mut app, &ctx, vec![egui::Event::PointerMoved(end)]);
        frame(&mut app, &ctx, vec![button(end, false)]);
        let region = &app.session.project.transport.r#loop;
        assert_eq!((region.start_frame, region.end_frame), (48000, 144000));
        assert_eq!(app.session.project.transport.playhead_frame, 288000);
        assert!(app.error.is_none());

        frame(
            &mut app,
            &ctx,
            vec![egui::Event::PointerMoved(start), button(start, true)],
        );
        frame(&mut app, &ctx, vec![button(start, false)]);
        assert_eq!(app.session.project.transport.playhead_frame, 192000);
        let region = &app.session.project.transport.r#loop;
        assert_eq!((region.start_frame, region.end_frame), (48000, 144000));
    }
    #[derive(Debug)]
    struct TestDrop(std::path::PathBuf);
    impl egui::DroppedFile for TestDrop {
        fn path(&self) -> &std::path::Path {
            &self.0
        }
        fn bytes(&self) -> Result<Vec<u8>, String> {
            std::fs::read(&self.0).map_err(|error| error.to_string())
        }
    }
    struct TestWav(std::path::PathBuf);
    impl TestWav {
        fn new() -> Self {
            Self::new_frames(48_000)
        }
        fn new_frames(length: u64) -> Self {
            let path = std::env::temp_dir().join(format!("daw-file-hover-{}.wav", Id::new_v4()));
            let mut writer = hound::WavWriter::create(
                &path,
                hound::WavSpec {
                    channels: 1,
                    sample_rate: 48000,
                    bits_per_sample: 16,
                    sample_format: hound::SampleFormat::Int,
                },
            )
            .unwrap();
            for index in 0..length {
                writer
                    .write_sample(if index % 128 < 64 {
                        8000_i16
                    } else {
                        -8000_i16
                    })
                    .unwrap();
            }
            writer.finalize().unwrap();
            Self(path)
        }
    }
    impl Drop for TestWav {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }
    fn file_frame(
        app: &mut DawUi,
        ctx: &egui::Context,
        path: &std::path::Path,
        pointer: Pos2,
        dropped: bool,
    ) -> Vec<egui::epaint::ClippedShape> {
        file_frame_with_shift(app, ctx, path, pointer, dropped, false)
    }
    fn file_frame_with_shift(
        app: &mut DawUi,
        ctx: &egui::Context,
        path: &std::path::Path,
        pointer: Pos2,
        dropped: bool,
        shift: bool,
    ) -> Vec<egui::epaint::ClippedShape> {
        file_frame_output(app, ctx, path, pointer, dropped, shift).shapes
    }
    fn file_frame_output(
        app: &mut DawUi,
        ctx: &egui::Context,
        path: &std::path::Path,
        pointer: Pos2,
        dropped: bool,
        shift: bool,
    ) -> egui::FullOutput {
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 800.0))),
                events: vec![
                    egui::Event::ModifiersChanged(egui::Modifiers {
                        shift,
                        ..Default::default()
                    }),
                    egui::Event::PointerMoved(pointer),
                ],
                hovered_files: if dropped {
                    vec![]
                } else {
                    vec![egui::HoveredFile {
                        path: Some(path.to_path_buf()),
                        ..Default::default()
                    }]
                },
                dropped_files: if dropped {
                    vec![std::sync::Arc::new(TestDrop(path.to_path_buf()))]
                } else {
                    vec![]
                },
                ..Default::default()
            },
            |ui| app.show(ui),
        );
        output.textures_delta.clear();
        output
    }
    fn ready_file_hover(
        app: &mut DawUi,
        ctx: &egui::Context,
        path: &std::path::Path,
        pointer: Pos2,
    ) -> Vec<egui::epaint::ClippedShape> {
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        loop {
            let shapes = file_frame(app, ctx, path, pointer, false);
            if app
                .file_hover
                .as_ref()
                .is_some_and(|hover| hover.audio.is_some())
            {
                return shapes;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "file preview worker timed out"
            );
            std::thread::yield_now();
        }
    }
    fn finish_import(app: &mut DawUi, ctx: &egui::Context) {
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while app.job.is_some() {
            frame(app, ctx, vec![]);
            assert!(
                std::time::Instant::now() < deadline,
                "file import worker timed out"
            );
            std::thread::yield_now();
        }
    }
    #[test]
    fn file_hover_previews_the_cursor_target_and_drop_reuses_prepared_audio() {
        let source = TestWav::new();
        let (mut app, first) = fixture();
        let second = app.session.project.add_track().unwrap();
        app.selected_track = Some(first);
        app.session.project.transport.playhead_frame = frames(9.0);
        app.zoom = 140.0;
        app.scroll = 1.0;
        let ctx = context();
        frame(&mut app, &ctx, vec![]);
        let lane = app.lane_bounds[&second];
        let point = lane.min + Vec2::new(280.0, 12.0);
        let shapes = ready_file_hover(&mut app, &ctx, &source.0, point);
        let target = app.file_drop_target.as_ref().unwrap();
        assert_eq!(target.track, Some(second));
        assert_eq!(target.start, frames(3.0));
        let block = Rect::from_min_size(
            point - Vec2::new(0.0, 12.0),
            Vec2::new(140.0, app.track_row_height()),
        );
        assert!(has_preview_outline(&shapes, block, theme::accent(&ctx)));
        assert!(shapes.iter().any(
            |shape| matches!(&shape.shape, egui::Shape::LineSegment {stroke, ..}
            if stroke.color == clip_surface(&ctx, app.session.project.tracks[1].color, None).waveform.gamma_multiply(0.75))
        ));
        assert!(app.session.project.tracks[1].clips.is_empty());
        assert_eq!(app.session.project.assets.len(), 1);
        assert!(!app.dirty);
        let audio = app
            .file_hover
            .as_ref()
            .unwrap()
            .audio
            .as_ref()
            .unwrap()
            .as_ref()
            .unwrap()
            .samples
            .clone();
        let moved = point + Vec2::new(140.0, 0.0);
        file_frame(&mut app, &ctx, &source.0, moved, false);
        assert_eq!(app.file_drop_target.as_ref().unwrap().start, frames(4.0));
        file_frame(&mut app, &ctx, &source.0, moved, true);
        finish_import(&mut app, &ctx);
        assert!(app.error.is_none());
        let clip = &app.session.project.tracks[1].clips[0];
        assert_eq!(clip.start_frame, frames(4.0));
        assert_eq!(clip.length_frames, 48000);
        assert!(std::sync::Arc::ptr_eq(
            &audio,
            &app.session.audio[&clip.asset_id].samples
        ));
        assert!(app.dirty);
        assert!(app.file_hover.is_none());
    }
    #[test]
    fn file_drops_snap_either_edge_and_match_preview_with_dynamic_shift() {
        for (target, length, snapped) in [(3.02, 1.13, 3.0), (3.13, 0.89, 3.11), (3.26, 0.72, 3.28)]
        {
            let source = TestWav::new_frames(frames(length));
            for (zoom, scroll) in [(70.0, 0.0), (140.0, 1.0)] {
                for new_track in [false, true] {
                    for free_release in [false, true] {
                        let (mut app, first) = fixture();
                        let track = if new_track {
                            None
                        } else {
                            Some(app.session.project.add_track().unwrap())
                        };
                        app.zoom = zoom;
                        app.scroll = scroll;
                        let ctx = context();
                        frame(&mut app, &ctx, vec![]);
                        let lane = track.map_or_else(
                            || {
                                Rect::from_min_size(
                                    app.lane_bounds[&first].left_bottom(),
                                    app.lane_bounds[&first].size(),
                                )
                            },
                            |track| app.lane_bounds[&track],
                        );
                        let point = Pos2::new(
                            lane.left() + (target - scroll) as f32 * zoom,
                            lane.top() + 12.0,
                        );
                        ready_file_hover(&mut app, &ctx, &source.0, point);
                        file_frame_with_shift(
                            &mut app,
                            &ctx,
                            &source.0,
                            point,
                            false,
                            !free_release,
                        );
                        let before = app.file_drop_target.as_ref().unwrap().start;
                        let shapes = file_frame_with_shift(
                            &mut app,
                            &ctx,
                            &source.0,
                            point,
                            false,
                            free_release,
                        );
                        let preview = app.file_drop_target.as_ref().unwrap();
                        let start = preview.start;
                        assert_ne!(start, before);
                        assert!(
                            start.abs_diff(frames(if free_release { target } else { snapped }))
                                <= 1
                        );
                        assert_eq!(preview.track, track);
                        let block = Rect::from_min_size(
                            Pos2::new(
                                lane.left() + (seconds(start) - scroll) as f32 * zoom,
                                lane.top(),
                            ),
                            Vec2::new(
                                seconds(frames(length)) as f32 * zoom,
                                app.track_row_height(),
                            ),
                        );
                        assert!(has_preview_outline(&shapes, block, theme::accent(&ctx)));
                        let samples = app
                            .file_hover
                            .as_ref()
                            .unwrap()
                            .audio
                            .as_ref()
                            .unwrap()
                            .as_ref()
                            .unwrap()
                            .samples
                            .clone();
                        assert_eq!(app.session.project.assets.len(), 1);
                        assert!(!app.dirty);
                        file_frame_with_shift(&mut app, &ctx, &source.0, point, true, free_release);
                        finish_import(&mut app, &ctx);
                        assert!(app.error.is_none());
                        let clip = &app.session.project.tracks[1].clips[0];
                        assert_eq!(clip.start_frame, start);
                        assert_eq!(clip.length_frames, frames(length));
                        assert_eq!(clip.source_offset_frame, 0);
                        assert_eq!(clip.repeat, None);
                        assert!(std::sync::Arc::ptr_eq(
                            &samples,
                            &app.session.audio[&clip.asset_id].samples
                        ));
                        assert!(app.dirty);
                        app.session.project.validate().unwrap();
                    }
                }
            }
        }
    }
    #[test]
    fn file_loading_snaps_only_the_start_and_direct_drops_use_the_real_duration() {
        let source = TestWav::new_frames(frames(0.72));
        let mut app = DawUi::default();
        let ctx = context();
        frame(&mut app, &ctx, vec![]);
        let point = Pos2::new(
            app.scrollbar_bounds.left() + 3.26 * app.zoom,
            app.timeline_bounds.top() + RULER_HEIGHT + 20.0,
        );
        ready_file_hover(&mut app, &ctx, &source.0, point);
        assert_eq!(app.file_drop_target.as_ref().unwrap().start, frames(3.28));
        // Keep the hover path, but hold its decoded result to simulate a pending worker.
        let audio = app.file_hover.as_mut().unwrap().audio.take();
        file_frame(&mut app, &ctx, &source.0, point, false);
        assert_eq!(app.file_drop_target.as_ref().unwrap().start, frames(3.25));
        assert!(!app.dirty);
        app.file_hover.as_mut().unwrap().audio = audio;
        file_frame(&mut app, &ctx, &source.0, point, true);
        finish_import(&mut app, &ctx);
        assert_eq!(
            app.session.project.tracks[0].clips[0].start_frame,
            frames(3.28)
        );

        let source = TestWav::new_frames(frames(0.89));
        for (zoom, scroll) in [(70.0, 0.0), (140.0, 1.0)] {
            for free_release in [false, true] {
                let mut app = DawUi {
                    zoom,
                    scroll,
                    ..Default::default()
                };
                let ctx = context();
                frame(&mut app, &ctx, vec![]);
                let point = Pos2::new(
                    app.scrollbar_bounds.left() + (3.13 - scroll) as f32 * zoom,
                    app.timeline_bounds.top() + RULER_HEIGHT + 20.0,
                );
                assert!(app.file_hover.is_none());
                file_frame_with_shift(&mut app, &ctx, &source.0, point, true, free_release);
                // Import finishes on a later frame after the release modifiers have changed.
                finish_import(&mut app, &ctx);
                assert!(app.error.is_none());
                let clip = &app.session.project.tracks[0].clips[0];
                assert!(
                    clip.start_frame
                        .abs_diff(frames(if free_release { 3.13 } else { 3.11 }))
                        <= 1
                );
                assert_eq!(clip.length_frames, frames(0.89));
                assert!(app.dirty);
                app.session.project.validate().unwrap();
            }
        }
    }
    #[test]
    fn prepared_file_drop_does_not_snap_the_preview_a_second_time() {
        let source = TestWav::new_frames(frames(1.48));
        let mut app = DawUi::default();
        let ctx = context();
        frame(&mut app, &ctx, vec![]);
        let point = Pos2::new(
            app.scrollbar_bounds.left() + 2.42 * app.zoom,
            app.timeline_bounds.top() + RULER_HEIGHT + 20.0,
        );
        ready_file_hover(&mut app, &ctx, &source.0, point);
        assert_eq!(app.file_drop_target.as_ref().unwrap().start, frames(2.5));
        // Re-snapping 2.5 would pull the end to bar 3 and shift the start to 2.52.
        file_frame(&mut app, &ctx, &source.0, point, true);
        finish_import(&mut app, &ctx);
        assert!(app.error.is_none());
        assert_eq!(
            app.session.project.tracks[0].clips[0].start_frame,
            frames(2.5)
        );
    }
    #[test]
    fn file_drag_over_track_controls_clamps_preview_and_drop_to_track_start() {
        let source = TestWav::new();
        for (zoom, scroll) in [(70.0, 0.0), (140.0, 0.5)] {
            let (mut app, first) = fixture();
            let second = app.session.project.add_track().unwrap();
            app.selected_track = Some(first);
            app.zoom = zoom;
            app.scroll = scroll;
            let ctx = context();
            frame(&mut app, &ctx, vec![]);
            let lane = app.lane_bounds[&second];
            let point = lane.min + Vec2::new(140.0, 12.0);
            ready_file_hover(&mut app, &ctx, &source.0, point);
            assert!(app.file_drop_target.as_ref().unwrap().start > 0);

            let controls = Pos2::new(lane.left() - 120.0, point.y);
            let shapes = file_frame(&mut app, &ctx, &source.0, controls, false);
            let target = app.file_drop_target.as_ref().unwrap();
            assert_eq!(target.track, Some(second));
            assert_eq!(target.start, 0);
            let block = Rect::from_min_size(
                lane.min - Vec2::new(scroll as f32 * zoom, 0.0),
                Vec2::new(zoom, app.track_row_height()),
            );
            assert!(has_preview_outline(&shapes, block, theme::accent(&ctx)));
            assert!(app.session.project.tracks[1].clips.is_empty());
            assert!(!app.dirty);

            file_frame(&mut app, &ctx, &source.0, controls, true);
            finish_import(&mut app, &ctx);
            assert!(app.error.is_none());
            let clip = &app.session.project.tracks[1].clips[0];
            assert_eq!(clip.start_frame, 0);
            assert_eq!(clip.source_offset_frame, 0);
            assert_eq!(clip.length_frames, 48000);
            assert_eq!(app.session.project.tracks[0].clips.len(), 1);
            assert!(app.dirty);
        }
    }
    #[test]
    fn file_drop_on_empty_timeline_previews_and_creates_a_track() {
        let source = TestWav::new();
        let mut app = DawUi::default();
        let ctx = context();
        frame(&mut app, &ctx, vec![]);
        for index in 0..2 {
            let point = Pos2::new(
                app.timeline_bounds.left() + 140.0,
                if index == 0 {
                    app.timeline_bounds.top() + RULER_HEIGHT + 20.0
                } else {
                    app.lane_bounds[&app.session.project.tracks[index - 1].id].bottom() + 20.0
                },
            );
            let shapes = ready_file_hover(&mut app, &ctx, &source.0, point);
            let target = app.file_drop_target.as_ref().unwrap();
            assert_eq!(target.track, None);
            assert_eq!(target.start, frames(2.0));
            let block = Rect::from_min_size(
                Pos2::new(point.x, target.lane.top()),
                Vec2::new(70.0, app.track_row_height()),
            );
            let colors = clip_surface(&ctx, daw_core::default_track_color(index), None);
            assert!(has_preview_outline(&shapes, block, theme::accent(&ctx)));
            assert!(
                shapes
                    .iter()
                    .any(|shape| matches!(&shape.shape, egui::Shape::Rect(rect)
                if rect.rect == block && rect.fill == colors.body.gamma_multiply(0.75)))
            );
            assert_eq!(app.session.project.tracks.len(), index);
            file_frame(&mut app, &ctx, &source.0, point, true);
            finish_import(&mut app, &ctx);
            assert!(app.error.is_none());
            assert_eq!(app.session.project.tracks.len(), index + 1);
            assert_eq!(
                app.session.project.tracks[index].color,
                daw_core::default_track_color(index)
            );
            assert_eq!(app.session.project.tracks[index].clips[0].color, None);
            assert_eq!(
                app.session.project.tracks[index].clips[0].start_frame,
                frames(2.0)
            );
            let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
            assert!(
                shapes
                    .iter()
                    .any(|shape| matches!(&shape.shape, egui::Shape::Rect(rect)
                if rect.rect == block && rect.fill == colors.body))
            );
        }
    }
    #[test]
    fn file_drop_splits_an_existing_clip_while_cancelled_hover_preserves_it() {
        let source = TestWav::new();
        let (mut app, track) = fixture();
        let ctx = context();
        frame(&mut app, &ctx, vec![]);
        let lane = app.lane_bounds[&track];
        let point = lane.min + Vec2::new(70.0, 12.0);
        let shapes = ready_file_hover(&mut app, &ctx, &source.0, point);
        let block = Rect::from_min_size(
            lane.min + Vec2::new(70.0, 0.0),
            Vec2::new(70.0, app.track_row_height()),
        );
        assert!(has_preview_outline(&shapes, block, theme::accent(&ctx)));
        frame(&mut app, &ctx, vec![]);
        assert!(app.file_hover.is_none());
        assert!(app.file_drop_target.is_none());
        assert!(app.job.is_none());
        assert!(!app.dirty);
        ready_file_hover(&mut app, &ctx, &source.0, point);
        file_frame(&mut app, &ctx, &source.0, point, true);
        finish_import(&mut app, &ctx);
        assert!(app.error.is_none());
        assert_eq!(app.session.project.assets.len(), 2);
        let clips = &app.session.project.tracks[0].clips;
        assert_eq!(clips.len(), 3);
        assert_eq!((clips[0].start_frame, clips[0].end()), (0, frames(1.0)));
        assert_eq!(
            (clips[1].start_frame, clips[1].end()),
            (frames(1.0), frames(2.0))
        );
        assert_eq!(
            (clips[2].start_frame, clips[2].end()),
            (frames(2.0), frames(10.0))
        );
        assert_eq!(clips[2].source_offset_frame, frames(2.0));
        assert!(app.dirty);
        app.session.project.validate().unwrap();
    }
    #[test]
    fn direct_file_drop_imports_at_the_cursor_and_drops_outside_the_track_workspace_are_ignored() {
        let source = TestWav::new();
        let mut app = DawUi::default();
        let ctx = context();
        frame(&mut app, &ctx, vec![]);
        let point = Pos2::new(
            app.timeline_bounds.left() + 210.0,
            app.timeline_bounds.top() + RULER_HEIGHT + 20.0,
        );
        file_frame(&mut app, &ctx, &source.0, point, true);
        finish_import(&mut app, &ctx);
        assert!(app.error.is_none());
        assert_eq!(
            app.session.project.tracks[0].clips[0].start_frame,
            frames(3.0)
        );
        app.scroll = 2.0;
        let lane = app.lane_bounds[&app.session.project.tracks[0].id];
        let point = Pos2::new(
            app.timeline_bounds.left() - TIMELINE_HEADER_SPAN + 30.0,
            lane.center().y,
        );
        file_frame(&mut app, &ctx, &source.0, point, true);
        finish_import(&mut app, &ctx);
        assert!(app.error.is_none());
        assert_eq!(app.session.project.tracks[0].clips.len(), 2);
        assert!(
            app.session.project.tracks[0]
                .clips
                .iter()
                .any(|clip| clip.start_frame == 0)
        );
        app.dirty = false;
        let lane = app.lane_bounds[&app.session.project.tracks[0].id];
        let master = app.master_bounds.center();
        for point in [
            Pos2::new(30.0, 20.0),
            Pos2::new(
                app.timeline_bounds.left() - TIMELINE_HEADER_SPAN + 30.0,
                lane.top() - 12.0,
            ),
            Pos2::new(-10.0, lane.center().y),
            master,
            app.effects_bounds.library.center(),
            app.effects_bounds.strip.center(),
        ] {
            file_frame(&mut app, &ctx, &source.0, point, true);
            assert!(app.file_drop_target.is_none());
            assert!(app.job.is_none());
            assert_eq!(app.session.project.assets.len(), 2);
            assert!(!app.dirty);
        }
        frame(&mut app, &ctx, vec![]);
        assert!(app.file_hover.is_none());
    }
    #[test]
    fn invalid_file_hover_is_red_and_import_failure_does_not_create_a_track() {
        let source = TestWav::new();
        std::fs::write(&source.0, b"invalid WAV").unwrap();
        let mut app = DawUi::default();
        let ctx = context();
        frame(&mut app, &ctx, vec![]);
        let point = Pos2::new(
            app.timeline_bounds.left() + 140.0,
            app.timeline_bounds.top() + RULER_HEIGHT + 20.0,
        );
        let shapes = ready_file_hover(&mut app, &ctx, &source.0, point);
        assert!(
            app.file_hover
                .as_ref()
                .unwrap()
                .audio
                .as_ref()
                .unwrap()
                .is_err()
        );
        assert!(shapes.iter().any(
            |shape| matches!(&shape.shape, egui::Shape::LineSegment { stroke, .. }
            if *stroke == Stroke::new(2.0, theme::ERROR))
        ));
        assert!(!app.dirty);
        file_frame(&mut app, &ctx, &source.0, point, true);
        finish_import(&mut app, &ctx);
        assert!(app.error.is_some());
        assert!(app.session.project.tracks.is_empty());
        assert!(app.session.project.assets.is_empty());
        assert!(!app.dirty);
    }
    fn clip_surface(
        ctx: &egui::Context,
        track: daw_core::RgbColor,
        color: Option<daw_core::RgbColor>,
    ) -> theme::ClipColors {
        theme::timeline_clip_colors(ctx, theme::display_color(color.unwrap_or(track)))
    }
    fn has_preview_outline(
        shapes: &[egui::epaint::ClippedShape],
        block: Rect,
        color: egui::Color32,
    ) -> bool {
        let edge = block.shrink(1.0_f32.min(block.width() * 0.25));
        shapes.iter().any(|shape| {
            let egui::Shape::LineSegment {
                points: [a, b],
                stroke,
            } = &shape.shape
            else {
                return false;
            };
            *stroke == Stroke::new(2.0, color)
                && edge.expand(0.05).contains(*a)
                && edge.expand(0.05).contains(*b)
                && a.distance(*b) <= 4.05
                && ((a.y - b.y).abs() < 0.05
                    && ((a.y - edge.top()).abs() < 0.05 || (a.y - edge.bottom()).abs() < 0.05)
                    || (a.x - b.x).abs() < 0.05
                        && ((a.x - edge.left()).abs() < 0.05 || (a.x - edge.right()).abs() < 0.05))
        })
    }
    #[test]
    fn modifier_drag_duplicates_snapshot_with_snapping_and_dynamic_modifiers() {
        for (zoom, scroll) in [(70.0, 0.0), (140.0, 1.0)] {
            for across_tracks in [false, true] {
                for shift in [false, true] {
                    for duplicate in [false, true] {
                        let (mut app, first) = fixture();
                        let second = app.session.project.add_track().unwrap();
                        let destination = if across_tracks { second } else { first };
                        app.zoom = zoom;
                        app.scroll = scroll;
                        let clip = &mut app.session.project.tracks[0].clips[0];
                        clip.start_frame = frames(2.0);
                        clip.source_offset_frame = frames(0.125);
                        clip.length_frames = frames(0.75);
                        clip.repeat = Some(daw_core::ClipLoop {
                            length_frames: frames(0.25),
                            phase_frame: frames(0.0625),
                        });
                        clip.color = Some(daw_core::RgbColor {
                            r: 20,
                            g: 80,
                            b: 160,
                        });
                        let original = clip.clone();
                        let source = TestWav::new();
                        let audio = daw_media::decode_wav(&source.0).unwrap();
                        app.session.audio.insert(original.asset_id, audio.clone());
                        let ctx = context();
                        frame(&mut app, &ctx, vec![]);
                        let start = app
                            .clip_block(app.lane_bounds[&first], &original, original.start_frame)
                            .min
                            + Vec2::new(20.0, 12.0);
                        let end = Pos2::new(
                            start.x + 1.02 * zoom,
                            app.lane_bounds[&destination].top() + 12.0,
                        );
                        frame(
                            &mut app,
                            &ctx,
                            vec![egui::Event::PointerMoved(start), button(start, true)],
                        );
                        // Switch the copy modifier at a stationary pointer; release decides the action.
                        let initial = egui::Modifiers {
                            alt: !duplicate && cfg!(target_os = "macos"),
                            ctrl: !duplicate && !cfg!(target_os = "macos"),
                            shift,
                            ..Default::default()
                        };
                        frame(
                            &mut app,
                            &ctx,
                            vec![
                                egui::Event::ModifiersChanged(initial),
                                egui::Event::PointerMoved(end),
                            ],
                        );
                        assert_eq!(app.drag.as_ref().unwrap().duplicate, !duplicate);
                        let modifiers = egui::Modifiers {
                            alt: duplicate && cfg!(target_os = "macos"),
                            ctrl: duplicate && !cfg!(target_os = "macos"),
                            shift,
                            ..Default::default()
                        };
                        let shapes = frame_shapes(
                            &mut app,
                            &ctx,
                            vec![egui::Event::ModifiersChanged(modifiers)],
                            Vec2::new(1280.0, 800.0),
                        );
                        let preview = app
                            .clip_drag_preview(app.drag.as_ref().unwrap(), end, shift)
                            .unwrap();
                        assert_eq!(app.drag.as_ref().unwrap().duplicate, duplicate);
                        assert_eq!(preview.track, destination);
                        assert!(
                            preview.clip.start_frame.abs_diff(frames(if shift {
                                3.02
                            } else {
                                3.0
                            })) <= 1
                        );
                        assert!(preview.valid);
                        assert!(has_preview_outline(
                            &shapes,
                            app.clip_block(
                                app.lane_bounds[&destination],
                                &preview.clip,
                                preview.clip.start_frame
                            ),
                            theme::accent(&ctx)
                        ));
                        assert_eq!(
                            app.session.project.tracks[0].clips[0].start_frame,
                            original.start_frame
                        );
                        assert!(app.session.project.tracks[1].clips.is_empty());
                        assert!(!app.dirty);
                        let mut release = button(end, false);
                        if let egui::Event::PointerButton {
                            modifiers: value, ..
                        } = &mut release
                        {
                            *value = modifiers;
                        }
                        frame(&mut app, &ctx, vec![release]);
                        let clips = &app.session.project.tracks[usize::from(across_tracks)].clips;
                        let placed = clips.last().unwrap();
                        assert_eq!(placed.start_frame, preview.clip.start_frame);
                        assert_eq!(
                            (
                                placed.asset_id,
                                placed.source_offset_frame,
                                placed.length_frames,
                                placed.repeat,
                                placed.color,
                                &placed.name
                            ),
                            (
                                original.asset_id,
                                original.source_offset_frame,
                                original.length_frames,
                                original.repeat,
                                original.color,
                                &original.name
                            )
                        );
                        if duplicate {
                            assert_ne!(placed.id, original.id);
                            assert_eq!(app.session.project.tracks[0].clips[0].id, original.id);
                            assert_eq!(
                                app.session.project.tracks[0].clips[0].start_frame,
                                original.start_frame
                            );
                            assert_eq!(app.selected_clip, Some(placed.id));
                            assert_eq!(app.selected_track, Some(destination));
                        } else {
                            assert_eq!(placed.id, original.id);
                            assert_eq!(
                                app.session.project.tracks[0].clips.len(),
                                usize::from(!across_tracks)
                            );
                        }
                        assert_eq!(app.session.project.assets.len(), 1);
                        assert!(std::sync::Arc::ptr_eq(
                            &app.session.audio.get(&original.asset_id).unwrap().samples,
                            &audio.samples
                        ));
                        assert!(app.clip_clipboard.is_none());
                        assert!(app.dirty);
                        assert!(app.error.is_none());
                        app.session.project.validate().unwrap();
                    }
                }
            }
        }
    }

    #[test]
    fn modifier_drag_snaps_to_original_edges_resolves_overlap_and_cancels_on_focus_loss() {
        let (mut app, track) = fixture();
        let clip = &mut app.session.project.tracks[0].clips[0];
        clip.start_frame = frames(2.63);
        clip.length_frames = frames(0.5);
        let original = clip.clone();
        let ctx = context();
        frame(&mut app, &ctx, vec![]);
        let origin = app
            .clip_block(app.lane_bounds[&track], &original, original.start_frame)
            .min
            + Vec2::new(20.0, 12.0);
        let drag = Drag {
            clip: original.clone(),
            track,
            mode: ClipDragMode::Move,
            origin,
            duplicate: true,
            edge_mode: None,
            linked_boundary: false,
            clips: Vec::new(),
        };
        let preview = app
            .clip_drag_preview(&drag, origin + Vec2::new(0.51 * app.zoom, 0.0), false)
            .unwrap();
        assert_eq!(preview.clip.start_frame, original.end());
        assert!(preview.valid);
        for cancel in [false, true] {
            let (mut app, track) = fixture();
            let original = app.session.project.tracks[0].clips[0].clone();
            let ctx = context();
            frame(&mut app, &ctx, vec![]);
            let start = app.lane_bounds[&track].min + Vec2::new(20.0, 12.0);
            let end = start + Vec2::new(70.0, 0.0);
            frame(
                &mut app,
                &ctx,
                vec![egui::Event::PointerMoved(start), button(start, true)],
            );
            let modifiers = egui::Modifiers {
                alt: cfg!(target_os = "macos"),
                ctrl: !cfg!(target_os = "macos"),
                ..Default::default()
            };
            let shapes = frame_shapes(
                &mut app,
                &ctx,
                vec![
                    egui::Event::ModifiersChanged(modifiers),
                    egui::Event::PointerMoved(end),
                ],
                Vec2::new(1280.0, 800.0),
            );
            let preview = app
                .clip_drag_preview(app.drag.as_ref().unwrap(), end, false)
                .unwrap();
            assert!(preview.valid);
            assert!(has_preview_outline(
                &shapes,
                app.clip_block(
                    app.lane_bounds[&track],
                    &preview.clip,
                    preview.clip.start_frame
                ),
                theme::accent(&ctx)
            ));
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 800.0))),
                    focused: !cancel,
                    events: vec![egui::Event::PointerButton {
                        pos: end,
                        button: egui::PointerButton::Primary,
                        pressed: false,
                        modifiers,
                    }],
                    ..Default::default()
                },
                |ui| app.show(ui),
            );
            output.textures_delta.clear();
            assert!(app.drag.is_none());
            assert_eq!(
                app.session.project.tracks[0].clips.len(),
                if cancel { 1 } else { 2 }
            );
            assert_eq!(app.session.project.tracks[0].clips[0].id, original.id);
            assert_eq!(
                app.session.project.tracks[0].clips[0].start_frame,
                original.start_frame
            );
            assert_eq!(app.dirty, !cancel);
            assert!(app.error.is_none());
            if !cancel {
                let retained = &app.session.project.tracks[0].clips[0];
                assert_eq!(
                    retained.length_frames,
                    preview.clip.start_frame - original.start_frame
                );
                let copy = &app.session.project.tracks[0].clips[1];
                assert_ne!(copy.id, original.id);
                assert_eq!(copy.start_frame, preview.clip.start_frame);
                assert_eq!(copy.length_frames, original.length_frames);
                app.session.project.validate().unwrap();
            }
        }
    }

    #[test]
    fn clip_move_preview_is_painted_at_the_drop_position_without_editing_the_project() {
        for (zoom, scroll) in [(70.0, 0.0), (140.0, 1.0)] {
            let (mut app, first) = fixture();
            let second = app.session.project.add_track().unwrap();
            app.zoom = zoom;
            app.scroll = scroll;
            app.session.project.tracks[0].clips[0].start_frame = frames(2.0);
            let original = app.session.project.tracks[0].clips[0].clone();
            let ctx = context();
            frame(&mut app, &ctx, vec![]);
            let start =
                app.lane_bounds[&first].min + Vec2::new((2.0 - scroll as f32) * zoom + 20.0, 12.0);
            let end = Pos2::new(start.x + 1.25 * zoom, app.lane_bounds[&second].top() + 12.0);
            frame(
                &mut app,
                &ctx,
                vec![egui::Event::PointerMoved(start), button(start, true)],
            );
            let shapes = frame_shapes(
                &mut app,
                &ctx,
                vec![egui::Event::PointerMoved(end)],
                Vec2::new(1280.0, 800.0),
            );
            let preview = app
                .clip_drag_preview(app.drag.as_ref().unwrap(), end, false)
                .unwrap();
            assert_eq!(preview.track, second);
            assert_eq!(preview.clip.start_frame, frames(3.25));
            assert!(preview.valid);
            let lane = app.lane_bounds[&second];
            let block = Rect::from_min_size(
                lane.min + Vec2::new((3.25 - scroll as f32) * zoom, 0.0),
                Vec2::new(10.0 * zoom, app.track_row_height()),
            );
            assert!(has_preview_outline(&shapes, block, theme::accent(&ctx)));
            assert_eq!(
                app.session.project.tracks[0].clips[0].start_frame,
                original.start_frame
            );
            assert!(app.session.project.tracks[1].clips.is_empty());
            assert!(!app.dirty);
            let shapes = frame_shapes(
                &mut app,
                &ctx,
                vec![button(end, false)],
                Vec2::new(1280.0, 800.0),
            );
            let source = app.clip_block(app.lane_bounds[&first], &original, original.start_frame);
            let clip_body = |bounds| {
                shapes.iter().any(|shape| {
                    matches!(&shape.shape, egui::Shape::Rect(rect)
                        if rect.rect == bounds && rect.fill != egui::Color32::TRANSPARENT)
                })
            };
            assert!(
                clip_body(block),
                "the release frame must paint the destination"
            );
            assert!(!clip_body(source), "the release frame must hide the source");
            assert!(app.drag.is_none());
            assert!(app.session.project.tracks[0].clips.is_empty());
            let placed = &app.session.project.tracks[1].clips[0];
            assert_eq!(placed.start_frame, preview.clip.start_frame);
            assert_eq!(placed.source_offset_frame, original.source_offset_frame);
            assert_eq!(placed.length_frames, original.length_frames);
            assert!(app.error.is_none());
        }
    }

    #[test]
    fn clip_moves_snap_either_edge_and_match_release_with_dynamic_shift() {
        for (zoom, scroll) in [(70.0, 0.0), (140.0, 1.0)] {
            for across_tracks in [false, true] {
                for (target, length, expected) in
                    [(3.02, 1.13, 3.0), (3.13, 0.89, 3.11), (3.26, 0.72, 3.28)]
                {
                    for free_release in [false, true] {
                        let (mut app, track) = fixture();
                        let destination = if across_tracks {
                            app.session.project.add_track().unwrap()
                        } else {
                            track
                        };
                        app.zoom = zoom;
                        app.scroll = scroll;
                        let clip = &mut app.session.project.tracks[0].clips[0];
                        clip.start_frame = frames(2.0);
                        clip.source_offset_frame = frames(0.5);
                        clip.length_frames = frames(length);
                        if length == 0.72 {
                            clip.repeat = Some(daw_core::ClipLoop {
                                length_frames: frames(0.36),
                                phase_frame: frames(0.07),
                            });
                        }
                        let original = clip.clone();
                        let ctx = context();
                        frame(&mut app, &ctx, vec![]);
                        let lane = app.lane_bounds[&track];
                        let start = app.clip_block(lane, &original, original.start_frame).min
                            + Vec2::new(20.0, 12.0);
                        let end = Pos2::new(
                            start.x + (target - 2.0) as f32 * zoom,
                            app.lane_bounds[&destination].top() + 12.0,
                        );
                        frame(
                            &mut app,
                            &ctx,
                            vec![egui::Event::PointerMoved(start), button(start, true)],
                        );
                        shift_frame(
                            &mut app,
                            &ctx,
                            vec![egui::Event::PointerMoved(end)],
                            !free_release,
                        );
                        let before = app
                            .clip_drag_preview(app.drag.as_ref().unwrap(), end, !free_release)
                            .unwrap();
                        let shapes = shift_frame(&mut app, &ctx, vec![], free_release);
                        let preview = app
                            .clip_drag_preview(app.drag.as_ref().unwrap(), end, free_release)
                            .unwrap();
                        assert_ne!(before.clip.start_frame, preview.clip.start_frame);
                        assert!(
                            preview.clip.start_frame.abs_diff(frames(if free_release {
                                target
                            } else {
                                expected
                            })) <= 1
                        );
                        assert_eq!(preview.track, destination);
                        assert!(preview.valid);
                        let block = app.clip_block(
                            app.lane_bounds[&destination],
                            &preview.clip,
                            preview.clip.start_frame,
                        );
                        assert!(has_preview_outline(&shapes, block, theme::accent(&ctx)));
                        assert_eq!(
                            app.session.project.tracks[0].clips[0].start_frame,
                            original.start_frame
                        );
                        assert!(!app.dirty);
                        shift_frame(&mut app, &ctx, vec![button(end, false)], free_release);
                        let placed = app
                            .session
                            .project
                            .tracks
                            .iter()
                            .find(|track| track.id == destination)
                            .unwrap()
                            .clips
                            .iter()
                            .find(|clip| clip.id == original.id)
                            .unwrap();
                        assert_eq!(placed.start_frame, preview.clip.start_frame);
                        assert_eq!(
                            (
                                placed.length_frames,
                                placed.source_offset_frame,
                                placed.repeat
                            ),
                            (
                                original.length_frames,
                                original.source_offset_frame,
                                original.repeat
                            )
                        );
                        assert!(app.dirty);
                        assert!(app.error.is_none());
                        app.session.project.validate().unwrap();
                    }
                }
            }
        }
    }

    #[test]
    fn playhead_clicks_and_drags_snap_to_grid_with_dynamic_shift() {
        for (zoom, scroll) in [(70.0, 0.0), (140.0, 1.0)] {
            for free_release in [false, true] {
                let (mut app, track) = fixture();
                app.zoom = zoom;
                app.scroll = scroll;
                app.session.project.tracks[0].clips[0].length_frames = frames(3.26);
                app.session.project.transport.r#loop.start_frame = frames(1.0);
                app.session.project.transport.r#loop.end_frame = frames(3.0);
                let ctx = context();
                frame(&mut app, &ctx, vec![]);
                let lane = app.lane_bounds[&track];
                let ruler = app.arrangement.ruler_bounds;
                let point = |time: f64| {
                    Pos2::new(
                        lane.left() + (time - scroll) as f32 * zoom,
                        ruler.bottom() - 10.0,
                    )
                };
                let click = point(2.27);
                shift_frame(
                    &mut app,
                    &ctx,
                    vec![egui::Event::PointerMoved(click), button(click, true)],
                    free_release,
                );
                shift_frame(&mut app, &ctx, vec![button(click, false)], free_release);
                let position = if free_release { 2.27 } else { 2.25 };
                assert!(
                    app.session
                        .project
                        .transport
                        .playhead_frame
                        .abs_diff(frames(position))
                        <= 1
                );
                let marker = point(position);
                let end = point(3.27);
                shift_frame(
                    &mut app,
                    &ctx,
                    vec![egui::Event::PointerMoved(marker), button(marker, true)],
                    !free_release,
                );
                shift_frame(
                    &mut app,
                    &ctx,
                    vec![egui::Event::PointerMoved(end)],
                    !free_release,
                );
                let before = app.session.project.transport.playhead_frame;
                shift_frame(&mut app, &ctx, vec![], free_release);
                let live = app.session.project.transport.playhead_frame;
                assert_ne!(live, before);
                assert!(live.abs_diff(frames(if free_release { 3.27 } else { 3.25 })) <= 1);
                shift_frame(&mut app, &ctx, vec![button(end, false)], free_release);
                assert_eq!(app.session.project.transport.playhead_frame, live);
                let background = Pos2::new(point(4.27).x, lane.top() + 40.0);
                shift_frame(
                    &mut app,
                    &ctx,
                    vec![
                        egui::Event::PointerMoved(background),
                        button(background, true),
                    ],
                    free_release,
                );
                shift_frame(
                    &mut app,
                    &ctx,
                    vec![button(background, false)],
                    free_release,
                );
                assert!(
                    app.session
                        .project
                        .transport
                        .playhead_frame
                        .abs_diff(frames(if free_release { 4.27 } else { 4.25 }))
                        <= 1
                );
                let selection = &app.session.project.transport.r#loop;
                assert_eq!(
                    (selection.start_frame, selection.end_frame),
                    (frames(1.0), frames(3.0))
                );
                assert!(!selection.enabled);
                assert!(app.loop_drag.is_none());
                assert_eq!(app.session.project.tracks[0].clips[0].start_frame, 0);
                assert!(app.error.is_none());
            }
        }
    }
    #[test]
    fn moving_left_clamps_the_preview_and_drop_to_the_track_start() {
        for across_tracks in [false, true] {
            let (mut app, first) = fixture();
            let second = app.session.project.add_track().unwrap();
            app.session.project.tracks[0].clips[0].start_frame = frames(2.0);
            let original = app.session.project.tracks[0].clips[0].clone();
            let ctx = context();
            frame(&mut app, &ctx, vec![]);
            let start = app.lane_bounds[&first].min + Vec2::new(180.0, 12.0);
            let target = if across_tracks { second } else { first };
            let lane = app.lane_bounds[&target];
            let end = lane.min + Vec2::new(if across_tracks { 10.0 } else { -100.0 }, 12.0);
            frame(
                &mut app,
                &ctx,
                vec![egui::Event::PointerMoved(start), button(start, true)],
            );
            let shapes = frame_shapes(
                &mut app,
                &ctx,
                vec![egui::Event::PointerMoved(end)],
                Vec2::new(1280.0, 800.0),
            );
            let preview = app
                .clip_drag_preview(app.drag.as_ref().unwrap(), end, false)
                .unwrap();
            assert_eq!(preview.track, target);
            assert_eq!(preview.clip.start_frame, 0);
            assert!(preview.valid);
            let block = Rect::from_min_size(lane.min, Vec2::new(700.0, app.track_row_height()));
            assert!(has_preview_outline(&shapes, block, theme::accent(&ctx)));
            assert_eq!(
                app.session.project.tracks[0].clips[0].start_frame,
                frames(2.0)
            );
            frame(&mut app, &ctx, vec![button(end, false)]);
            let placed = &app
                .session
                .project
                .tracks
                .iter()
                .find(|track| track.id == target)
                .unwrap()
                .clips[0];
            assert_eq!(placed.start_frame, 0);
            assert_eq!(placed.source_offset_frame, original.source_offset_frame);
            assert_eq!(placed.length_frames, original.length_frames);
            assert!(app.error.is_none());
        }
    }
    #[test]
    fn overlapping_move_preview_and_drop_trim_the_existing_clip() {
        let (mut app, first) = fixture();
        let second = app.session.project.add_track().unwrap();
        let mut occupied = app.session.project.tracks[0].clips[0].clone();
        occupied.id = Id::new_v4();
        app.session.project.tracks[1].clips.push(occupied);
        let ctx = context();
        frame(&mut app, &ctx, vec![]);
        let start = app.lane_bounds[&first].min + Vec2::new(20.0, 12.0);
        let lane = app.lane_bounds[&second];
        let end = lane.min + Vec2::new(90.0, 12.0);
        frame(
            &mut app,
            &ctx,
            vec![egui::Event::PointerMoved(start), button(start, true)],
        );
        let shapes = frame_shapes(
            &mut app,
            &ctx,
            vec![egui::Event::PointerMoved(end)],
            Vec2::new(1280.0, 800.0),
        );
        let preview = app
            .clip_drag_preview(app.drag.as_ref().unwrap(), end, false)
            .unwrap();
        assert!(preview.valid);
        let block = Rect::from_min_size(
            lane.min + Vec2::new(70.0, 0.0),
            Vec2::new(700.0, app.track_row_height()),
        );
        assert!(has_preview_outline(&shapes, block, theme::accent(&ctx)));
        assert!(app.error.is_none());
        assert!(!app.dirty);
        frame(&mut app, &ctx, vec![button(end, false)]);
        assert!(app.drag.is_none());
        assert!(app.error.is_none());
        assert!(app.dirty);
        assert!(app.session.project.tracks[0].clips.is_empty());
        assert_eq!(app.session.project.tracks[1].clips.len(), 2);
        assert_eq!(
            app.session.project.tracks[1].clips[0].length_frames,
            frames(1.0)
        );
        assert_eq!(
            app.session.project.tracks[1].clips[1].start_frame,
            frames(1.0)
        );
        app.session.project.validate().unwrap();
    }
    #[test]
    fn active_clips_reveal_the_lane_grid_in_every_theme() {
        let source = TestWav::new();
        let mut audio = daw_media::decode_wav(&source.0).unwrap();
        audio.metadata.channels = 2;
        let pattern = daw_core::MidiPattern {
            notes: vec![daw_core::MidiNote {
                id: Id::new_v4(),
                start_tick: 0,
                length_ticks: 480,
                pitch: 60,
                velocity: 100,
            }],
            ..Default::default()
        };
        let beat = daw_core::BeatPatternSource::new(Id::new_v4(), Default::default()).unwrap();
        for appearance in [
            settings::ColorTheme::Dark,
            settings::ColorTheme::Light,
            settings::ColorTheme::Silver,
        ] {
            for editor in [false, true] {
                for kind in 0..3 {
                    for selected in [false, true] {
                        let (mut app, _) = fixture();
                        let ctx = context();
                        app.set_settings(
                            &ctx,
                            settings::AppSettings {
                                theme: appearance,
                                ..Default::default()
                            },
                        );
                        app.midi_editor.content_active = editor;
                        app.zoom = 180.0;
                        app.scroll = 0.65;
                        app.midi_editor.content.zoom = 280.0;
                        app.midi_editor.content.scroll = 0.73;
                        let mut clip = app.session.project.tracks[0].clips[0].clone();
                        clip.start_frame = frames(0.25);
                        // Long offscreen clips must not generate offscreen tick banks.
                        clip.length_frames = frames(3600.0);
                        clip.color = Some(daw_core::RgbColor {
                            r: 245,
                            g: 190,
                            b: 0,
                        });
                        let lane =
                            Rect::from_min_size(Pos2::new(250.0, 30.0), Vec2::new(500.0, 90.0));
                        let block = app.clip_block(lane, &clip, clip.start_frame);
                        let colors =
                            clip_surface(&ctx, app.session.project.tracks[0].color, clip.color);
                        let palette = theme::palette(&ctx);
                        let prepared = match kind {
                            0 => PreparedClipSource::Audio(&audio),
                            1 => PreparedClipSource::Midi(&pattern),
                            _ => PreparedClipSource::Beat(&beat),
                        };
                        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
                            let painter = ui.painter().with_clip_rect(lane);
                            app.paint_grid(&painter, lane);
                            app.paint_clip(
                                &painter,
                                app.session.project.tracks[0].color,
                                block,
                                &clip,
                                selected.into(),
                                Some(prepared),
                            );
                        });
                        out.textures_delta.clear();
                        let fill = out
                            .shapes
                            .iter()
                            .position(|s| {
                                matches!(&s.shape,
                            egui::Shape::Rect(r) if r.rect == block && r.fill == colors.body)
                            })
                            .unwrap();
                        let grid_line = |shape: &egui::epaint::ClippedShape| {
                            matches!(&shape.shape, egui::Shape::LineSegment { points, stroke }
                                if points[0].x == points[1].x
                                    && [palette.border, palette.grid, palette.grid_subdivision].contains(&stroke.color))
                        };
                        assert!(out.shapes[..fill].iter().any(grid_line));
                        assert!(!out.shapes[fill + 1..].iter().any(grid_line));
                        assert!(colors.body.a() > 0 && colors.body.a() < 255);
                        assert!(out.shapes.iter().any(|s| matches!(&s.shape,
                            egui::Shape::Rect(r) if r.fill == colors.header)));
                        let outline = if selected {
                            Stroke::new(2.0, theme::accent(&ctx))
                        } else {
                            Stroke::new(
                                1.0,
                                theme::display_color(clip.color.unwrap()).gamma_multiply(0.7),
                            )
                        };
                        assert!(out.shapes.iter().any(|s| matches!(&s.shape,
                            egui::Shape::Rect(r) if r.rect == block && r.stroke == outline
                                && r.corner_radius == egui::CornerRadius::same(clip_paint::CORNER_RADIUS))));
                        assert_eq!(app.session.project.tracks[0].clips[0].color, None);
                        assert!(!app.dirty);
                    }
                }
            }
        }
    }

    #[test]
    fn disabled_clips_reveal_the_grid_and_dim_their_tint_and_selection() {
        let source = TestWav::new();
        let mut audio = daw_media::decode_wav(&source.0).unwrap();
        audio.metadata.channels = 2;
        for appearance in [
            settings::ColorTheme::Dark,
            settings::ColorTheme::Light,
            settings::ColorTheme::Silver,
        ] {
            for custom in [
                None,
                Some(daw_core::RgbColor {
                    r: 210,
                    g: 80,
                    b: 35,
                }),
            ] {
                for view in [ViewMode::Timeline, ViewMode::Edit] {
                    let (mut app, track) = fixture();
                    let clip = &mut app.session.project.tracks[0].clips[0];
                    clip.muted = true;
                    clip.color = custom;
                    clip.length_frames = 48_000;
                    let id = clip.id;
                    app.session.audio.insert(clip.asset_id, audio.clone());
                    app.select_clip(id, track, false);
                    app.view_mode = view;
                    let ctx = context();
                    app.set_settings(
                        &ctx,
                        settings::AppSettings {
                            theme: appearance,
                            ..Default::default()
                        },
                    );
                    let colors = clip_surface(&ctx, app.session.project.tracks[0].color, custom);
                    let palette = theme::palette(&ctx);
                    let body = colors.body.gamma_multiply(0.55);
                    frame(&mut app, &ctx, vec![]);
                    let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
                    assert!(shapes.iter().any(
                        |s| matches!(&s.shape, egui::Shape::Rect(r) if r.fill == colors.header.gamma_multiply(0.55))
                    ));
                    assert!(shapes.iter().any(|s| matches!(&s.shape, egui::Shape::LineSegment { stroke, .. } if stroke.color == colors.waveform.gamma_multiply(0.55))));
                    assert!(shapes.iter().any(|s| matches!(&s.shape, egui::Shape::Text(t) if t.galley.text() == "Test" && t.fallback_color == colors.text.gamma_multiply(0.55))));
                    let lane = if view == ViewMode::Edit {
                        app.midi_editor.content.bounds
                    } else {
                        app.lane_bounds[&track]
                    };
                    app.midi_editor.content_active = view == ViewMode::Edit;
                    let block = app.clip_block(lane, &app.session.project.tracks[0].clips[0], 0);
                    app.midi_editor.content_active = false;
                    assert!(shapes.iter().any(|s| matches!(&s.shape, egui::Shape::Rect(r) if r.rect == block && r.stroke == Stroke::new(2.0, theme::accent(&ctx).gamma_multiply(0.55)))));
                    assert!(body.a() > 0 && body.a() < 255);
                    let grid_index = shapes.iter().rposition(|s| matches!(&s.shape, egui::Shape::LineSegment { points, stroke } if points[0].x == points[1].x && points[0].x > block.left() && points[0].x < block.right() && points[0].y <= block.top() && points[1].y >= block.bottom() && [palette.grid, palette.grid_subdivision, palette.border].contains(&stroke.color))).expect("Grid crosses the disabled clip");
                    let egui::Shape::LineSegment { points, .. } = &shapes[grid_index].shape else {
                        unreachable!()
                    };
                    let body_point =
                        Pos2::new(points[0].x, block.bottom() - (block.height() - 22.0) * 0.1);
                    let opaque: Vec<_> = shapes[grid_index + 1..].iter().filter(|s| matches!(&s.shape, egui::Shape::Rect(r) if s.clip_rect.contains(body_point) && r.rect.contains(body_point) && r.fill.a() == 255)).collect();
                    assert!(
                        opaque.is_empty(),
                        "{view:?} {block:?} {body_point:?}: {opaque:?}"
                    );
                    let fills = shapes[grid_index + 1..].iter().filter(|s| matches!(&s.shape, egui::Shape::Rect(r) if s.clip_rect.contains(body_point) && r.rect.contains(body_point) && r.fill == body)).count();
                    assert_eq!(
                        fills, 1,
                        "Retain the background color without doubling channel opacity"
                    );
                }
            }
        }
    }

    #[test]
    fn saved_colors_render_on_clips_previews_and_track_header_strips() {
        let source = TestWav::new();
        let mut audio = daw_media::decode_wav(&source.0).unwrap();
        audio.metadata.channels = 2;
        for custom in [
            None,
            Some(daw_core::RgbColor {
                r: 160,
                g: 70,
                b: 35,
            }),
            Some(daw_core::RgbColor {
                r: 235,
                g: 225,
                b: 190,
            }),
        ] {
            let (mut app, track) = fixture();
            let track_color = daw_core::RgbColor {
                r: 45,
                g: 31,
                b: 55,
            };
            app.edit(Edit::SetTrackColor {
                track_id: track,
                color: track_color,
            });
            let clip_id = app.session.project.tracks[0].clips[0].id;
            app.edit(Edit::SetClipColor {
                clip_id,
                color: custom,
            });
            assert!(app.dirty);
            let clip = &mut app.session.project.tracks[0].clips[0];
            clip.length_frames = 48000;
            let clip = clip.clone();
            app.session.audio.insert(clip.asset_id, audio.clone());
            let ctx = context();
            let colors = clip_surface(&ctx, track_color, custom);
            let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
            let has_fill = |shapes: &[egui::epaint::ClippedShape], color| {
                shapes.iter().any(
                    |shape| matches!(&shape.shape, egui::Shape::Rect(rect) if rect.fill == color),
                )
            };
            let lane = app.lane_bounds[&track];
            assert!(shapes.iter().any(|shape| matches!(&shape.shape, egui::Shape::Rect(rect)
                if rect.fill == theme::PANEL && rect.rect.top() == lane.top() && rect.rect.right() <= lane.left())));
            let stripe = Rect::from_min_max(
                Pos2::new(lane.left() - TIMELINE_HEADER_SPAN, lane.top()),
                Pos2::new(lane.left() - TIMELINE_HEADER_SPAN + 16., lane.bottom()),
            );
            assert!(
                shapes
                    .iter()
                    .any(|shape| matches!(&shape.shape, egui::Shape::Rect(rect)
                if rect.rect == stripe && rect.fill == theme::mixer_track_header(&ctx, track_color)))
            );
            assert!(
                !shapes
                    .iter()
                    .any(|shape| matches!(&shape.shape, egui::Shape::Rect(rect)
                if rect.fill == colors.body && rect.rect.right() <= lane.left() && rect.rect != stripe))
            );
            for color in [colors.body, colors.header] {
                assert!(has_fill(&shapes, color));
            }
            assert!(shapes.iter().any(|shape| matches!(&shape.shape, egui::Shape::LineSegment {stroke, ..} if stroke.color == colors.waveform)));
            assert!(shapes.iter().any(|shape| matches!(&shape.shape, egui::Shape::Text(text) if text.galley.text() == "Test" && text.fallback_color == colors.text)));
            let lane = app.lane_bounds[&track];
            let start = lane.min + Vec2::new(20.0, 12.0);
            let end = start + Vec2::new(140.0, 0.0);
            frame(
                &mut app,
                &ctx,
                vec![egui::Event::PointerMoved(start), button(start, true)],
            );
            let shapes = frame_shapes(
                &mut app,
                &ctx,
                vec![egui::Event::PointerMoved(end)],
                Vec2::new(1280.0, 800.0),
            );
            assert!(has_fill(&shapes, colors.body.gamma_multiply(0.75)));
            assert!(shapes.iter().any(|shape| matches!(&shape.shape, egui::Shape::LineSegment {stroke, ..} if stroke.color == colors.waveform.gamma_multiply(0.75))));
            assert!(has_preview_outline(
                &shapes,
                app.clip_block(lane, &clip, frames(2.0)),
                theme::accent(&ctx)
            ));
            frame(&mut app, &ctx, vec![button(end, false)]);
            assert_eq!(app.session.project.tracks[0].clips[0].color, custom);
            app.edit(Edit::SetTrackColor {
                track_id: track,
                color: daw_core::LEGACY_CLIP_COLOR,
            });
            app.edit(Edit::SetClipColor {
                clip_id,
                color: None,
            });
            let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
            let legacy = clip_surface(&ctx, daw_core::LEGACY_CLIP_COLOR, None);
            for color in [legacy.body, legacy.header] {
                assert!(has_fill(&shapes, color));
            }
            app.session.audio.clear();
            app.edit(Edit::SetClipColor {
                clip_id,
                color: custom,
            });
            let shapes = frame_shapes(&mut app, &ctx, vec![], Vec2::new(1280.0, 800.0));
            assert!(has_fill(&shapes, theme::MISSING));
        }
    }

    #[test]
    fn clip_color_inheritance_follows_track_changes_moves_and_file_drops() {
        let source = TestWav::new();
        let audio = daw_media::decode_wav(&source.0).unwrap();
        let first_color = daw_core::RgbColor {
            r: 120,
            g: 55,
            b: 80,
        };
        let second_color = daw_core::RgbColor {
            r: 40,
            g: 105,
            b: 62,
        };
        let changed_color = daw_core::RgbColor {
            r: 85,
            g: 80,
            b: 145,
        };
        for override_color in [
            None,
            Some(daw_core::RgbColor {
                r: 160,
                g: 75,
                b: 30,
            }),
        ] {
            let (mut app, first) = fixture();
            let second = app.session.project.add_track().unwrap();
            app.session.project.tracks[0].color = first_color;
            app.session.project.tracks[1].color = second_color;
            let clip = &mut app.session.project.tracks[0].clips[0];
            clip.color = override_color;
            clip.length_frames = 48000;
            let clip = clip.clone();
            app.session.audio.insert(clip.asset_id, audio.clone());
            let ctx = context();
            let size = Vec2::new(1280.0, 800.0);
            let shapes = frame_shapes(&mut app, &ctx, vec![], size);
            let has_clip_fill = |shapes: &[egui::epaint::ClippedShape], block, color| {
                shapes.iter().any(|shape| {
                    matches!(&shape.shape, egui::Shape::Rect(rect)
                    if rect.rect == block && rect.fill == color)
                })
            };
            let first_lane = app.lane_bounds[&first];
            let second_lane = app.lane_bounds[&second];
            let start = first_lane.min + Vec2::new(20.0, 12.0);
            let end = Pos2::new(start.x + 140.0, second_lane.top() + 12.0);
            assert!(has_clip_fill(
                &shapes,
                app.clip_block(first_lane, &clip, 0),
                clip_surface(&ctx, first_color, override_color).body
            ));
            frame(
                &mut app,
                &ctx,
                vec![egui::Event::PointerMoved(start), button(start, true)],
            );
            let shapes = frame_shapes(&mut app, &ctx, vec![egui::Event::PointerMoved(end)], size);
            let block = app.clip_block(second_lane, &clip, frames(2.0));
            assert!(has_clip_fill(
                &shapes,
                block,
                clip_surface(&ctx, second_color, override_color)
                    .body
                    .gamma_multiply(0.75)
            ));
            frame(&mut app, &ctx, vec![button(end, false)]);
            assert!(app.session.project.tracks[0].clips.is_empty());
            assert_eq!(app.session.project.tracks[1].clips[0].color, override_color);
            let shapes = frame_shapes(&mut app, &ctx, vec![], size);
            assert!(has_clip_fill(
                &shapes,
                block,
                clip_surface(&ctx, second_color, override_color).body
            ));
            app.edit(Edit::SetTrackColor {
                track_id: second,
                color: changed_color,
            });
            let shapes = frame_shapes(&mut app, &ctx, vec![], size);
            assert!(has_clip_fill(
                &shapes,
                block,
                clip_surface(&ctx, changed_color, override_color).body
            ));
            assert_eq!(app.session.project.tracks[1].clips[0].color, override_color);

            let point = Pos2::new(second_lane.left() - 20.0, second_lane.center().y);
            let new_block = app.clip_block(second_lane, &clip, 0);
            let inherited = clip_surface(&ctx, changed_color, None);
            let loading = file_frame(&mut app, &ctx, &source.0, point, false);
            assert!(
                loading
                    .iter()
                    .any(|shape| matches!(&shape.shape, egui::Shape::Rect(rect)
                if rect.rect.left_top() == second_lane.left_top() && rect.fill == inherited.body.gamma_multiply(0.75)))
            );
            let shapes = ready_file_hover(&mut app, &ctx, &source.0, point);
            assert!(has_clip_fill(
                &shapes,
                new_block,
                inherited.body.gamma_multiply(0.75)
            ));
            file_frame(&mut app, &ctx, &source.0, point, true);
            finish_import(&mut app, &ctx);
            assert!(app.error.is_none());
            let imported = app.session.project.tracks[1]
                .clips
                .iter()
                .find(|c| c.id != clip.id)
                .unwrap();
            assert_eq!(imported.color, None);
            assert_eq!(imported.start_frame, 0);
            let shapes = frame_shapes(&mut app, &ctx, vec![], size);
            assert!(has_clip_fill(&shapes, new_block, inherited.body));
        }
    }

    #[test]
    fn header_edge_drags_preview_and_commit_repeats_of_the_trimmed_clip() {
        let source = TestWav::new();
        let audio = daw_media::decode_wav(&source.0).unwrap();
        for (zoom, scroll) in [(70.0, 0.0), (140.0, 1.0)] {
            for left in [true, false] {
                let (mut app, track) = fixture();
                app.zoom = zoom;
                app.scroll = scroll;
                app.session.project.assets[0].decoded_frame_count = 48000;
                app.session.project.assets[0].source_metadata.channels = 1;
                let clip = &mut app.session.project.tracks[0].clips[0];
                clip.start_frame = frames(2.0);
                clip.source_offset_frame = frames(0.25);
                clip.length_frames = frames(0.5);
                let original = clip.clone();
                app.session.audio.insert(clip.asset_id, audio.clone());
                let ctx = context();
                frame(&mut app, &ctx, vec![]);
                let lane = app.lane_bounds[&track];
                let block = app.clip_block(lane, &original, original.start_frame);
                let start = Pos2::new(
                    if left {
                        block.left() + 1.0
                    } else {
                        block.right() - 1.0
                    },
                    block.top() + 12.0,
                );
                // Cross into the body after pressing: the initial header hit must keep looping.
                let end = start + Vec2::new(if left { -0.75 * zoom } else { 0.75 * zoom }, 28.0);
                frame(
                    &mut app,
                    &ctx,
                    vec![egui::Event::PointerMoved(start), button(start, true)],
                );
                let shapes = frame_shapes(
                    &mut app,
                    &ctx,
                    vec![egui::Event::PointerMoved(end)],
                    Vec2::new(1280.0, 800.0),
                );
                let preview = app
                    .clip_drag_preview(app.drag.as_ref().unwrap(), end, false)
                    .unwrap();
                assert!(preview.valid);
                assert_eq!(
                    preview.clip.start_frame,
                    frames(if left { 1.25 } else { 2.0 })
                );
                assert_eq!(
                    preview.clip.source_offset_frame,
                    original.source_offset_frame
                );
                assert_eq!(preview.clip.length_frames, frames(1.25));
                assert_eq!(
                    preview.clip.repeat,
                    Some(daw_core::ClipLoop {
                        length_frames: frames(0.5),
                        phase_frame: frames(if left { 0.25 } else { 0.0 }),
                    })
                );
                if left {
                    for local in [0, 1, frames(0.25), frames(0.5) - 1] {
                        assert_eq!(
                            preview.clip.source_frame(local + frames(0.75)),
                            original.source_frame(local)
                        );
                    }
                }
                let block = app.clip_block(lane, &preview.clip, preview.clip.start_frame);
                assert!(has_preview_outline(&shapes, block, theme::accent(&ctx)));
                let colors = clip_surface(&ctx, app.session.project.tracks[0].color, None);
                let extension_x = if left {
                    block.left() + 5.0
                } else {
                    block.right() - 5.0
                };
                assert!(shapes.iter().any(|shape| matches!(&shape.shape,
                    egui::Shape::LineSegment { points, stroke } if stroke.color == colors.waveform.gamma_multiply(0.75)
                        && (points[0].x - extension_x).abs() < 2.0 && points[0].y != points[1].y)));
                assert!(shapes.iter().any(|shape| matches!(&shape.shape,
                    egui::Shape::LineSegment { points, stroke } if stroke.color == colors.text.gamma_multiply(0.25).gamma_multiply(0.75)
                        && points[0].y == block.top() && points[1].y == block.bottom())));
                assert_eq!(app.session.project.tracks[0].clips[0].repeat, None);
                assert!(!app.dirty);
                frame(&mut app, &ctx, vec![button(end, false)]);
                let placed = &app.session.project.tracks[0].clips[0];
                assert_eq!(placed.start_frame, preview.clip.start_frame);
                assert_eq!(placed.length_frames, preview.clip.length_frames);
                assert_eq!(placed.repeat, preview.clip.repeat);
                assert!(std::sync::Arc::ptr_eq(
                    &app.session.audio[&placed.asset_id].samples,
                    &audio.samples
                ));
                assert!(app.dirty);
                assert!(app.error.is_none());
                app.session.project.validate().unwrap();

                let again = Drag {
                    clip: placed.clone(),
                    track,
                    mode: ClipDragMode::LoopRight,
                    origin: end,
                    duplicate: false,
                    edge_mode: None,
                    linked_boundary: false,
                    clips: Vec::new(),
                };
                let resized = app
                    .clip_drag_preview(&again, end + Vec2::new(zoom, 0.0), false)
                    .unwrap();
                assert_eq!(resized.clip.length_frames, frames(2.25));
                assert_eq!(resized.clip.repeat, placed.repeat);
                let trim = Drag {
                    mode: ClipDragMode::TrimLeft,
                    ..again
                };
                let trimmed = app
                    .clip_drag_preview(&trim, end + Vec2::new(0.25 * zoom, 0.0), false)
                    .unwrap();
                assert_eq!(trimmed.clip.source_offset_frame, placed.source_offset_frame);
                assert_eq!(trimmed.clip.repeat.unwrap().length_frames, frames(0.5));
                assert_eq!(
                    trimmed.clip.source_frame(0),
                    placed.source_frame(frames(0.25))
                );
                assert_eq!(trimmed.clip.length_frames, frames(1.0));
            }
        }
    }

    #[test]
    fn interrupted_header_loop_drags_leave_the_saved_range_unchanged() {
        for focus_loss in [false, true] {
            let (mut app, track) = fixture();
            let clip = &mut app.session.project.tracks[0].clips[0];
            clip.start_frame = frames(2.0);
            clip.length_frames = frames(1.0);
            let original = clip.clone();
            let ctx = context();
            frame(&mut app, &ctx, vec![]);
            let lane = app.lane_bounds[&track];
            let start = lane.min + Vec2::new(3.0 * app.zoom - 1.0, 12.0);
            let end = start + Vec2::new(app.zoom, 0.0);
            frame(
                &mut app,
                &ctx,
                vec![egui::Event::PointerMoved(start), button(start, true)],
            );
            frame(&mut app, &ctx, vec![egui::Event::PointerMoved(end)]);
            assert!(app.drag.is_some());
            let (sender, receiver) = mpsc::channel();
            if focus_loss {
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
                app.job = Some(receiver);
                frame(&mut app, &ctx, vec![]);
            }
            assert!(app.drag.is_none());
            frame(&mut app, &ctx, vec![button(end, false)]);
            let clip = &app.session.project.tracks[0].clips[0];
            assert_eq!(
                (
                    clip.start_frame,
                    clip.source_offset_frame,
                    clip.length_frames,
                    clip.repeat
                ),
                (
                    original.start_frame,
                    original.source_offset_frame,
                    original.length_frames,
                    original.repeat
                )
            );
            assert!(!app.dirty);
            assert!(app.error.is_none());
            drop(sender);
        }
    }

    #[test]
    fn header_loops_clamp_timeline_and_minimum_length_without_dirtying_no_ops() {
        for (mode, start, delta, expected_start, expected_length) in [
            (ClipDragMode::LoopLeft, frames(2.0), -20.0, 0, frames(2.5)),
            (
                ClipDragMode::LoopLeft,
                frames(2.0),
                20.0,
                frames(2.0),
                frames(0.5),
            ),
            (
                ClipDragMode::LoopRight,
                frames(2.0),
                -20.0,
                frames(2.0),
                frames(0.5),
            ),
            (ClipDragMode::LoopLeft, 0, -20.0, 0, frames(0.5)),
            (
                ClipDragMode::LoopRight,
                frames(2.0),
                0.0,
                frames(2.0),
                frames(0.5),
            ),
            (
                ClipDragMode::LoopRight,
                u64::MAX - frames(1.0),
                20.0,
                u64::MAX - frames(1.0),
                frames(1.0),
            ),
        ] {
            let (mut app, track) = fixture();
            let clip = &mut app.session.project.tracks[0].clips[0];
            clip.start_frame = start;
            clip.source_offset_frame = frames(3.0);
            clip.length_frames = frames(0.5);
            let original = clip.clone();
            let ctx = context();
            frame(&mut app, &ctx, vec![]);
            let origin = app.lane_bounds[&track].center();
            let end = origin + Vec2::new(delta * app.zoom, 0.0);
            app.drag = Some(Drag {
                clip: original.clone(),
                track,
                mode,
                origin,
                duplicate: false,
                edge_mode: None,
                linked_boundary: false,
                clips: Vec::new(),
            });
            let preview = app
                .clip_drag_preview(app.drag.as_ref().unwrap(), end, false)
                .unwrap();
            assert!(preview.valid);
            assert_eq!(preview.clip.start_frame, expected_start);
            assert_eq!(preview.clip.length_frames, expected_length);
            assert_eq!(
                preview.clip.source_offset_frame,
                original.source_offset_frame
            );
            frame(
                &mut app,
                &ctx,
                vec![egui::Event::PointerMoved(end), button(end, false)],
            );
            let placed = &app.session.project.tracks[0].clips[0];
            assert_eq!(placed.start_frame, expected_start);
            assert_eq!(placed.length_frames, expected_length);
            assert_eq!(placed.repeat, preview.clip.repeat);
            let changed = expected_start != start || expected_length != original.length_frames;
            assert_eq!(app.dirty, changed);
            assert_eq!(placed.repeat.is_some(), changed);
            app.session.project.validate().unwrap();
        }
    }

    #[test]
    fn repeated_clip_header_edges_stop_at_the_base_length_in_preview_and_release() {
        for left in [true, false] {
            for initial in [frames(0.25), frames(0.5), frames(1.25)] {
                let (mut app, track) = fixture();
                let clip = &mut app.session.project.tracks[0].clips[0];
                clip.start_frame = frames(2.0);
                clip.source_offset_frame = frames(3.0);
                clip.length_frames = initial;
                clip.repeat = Some(daw_core::ClipLoop {
                    length_frames: frames(0.5),
                    phase_frame: frames(0.25),
                });
                let original = clip.clone();
                let ctx = context();
                frame(&mut app, &ctx, vec![]);
                let lane = app.lane_bounds[&track];
                let block = app.clip_block(lane, &original, original.start_frame);
                let start = Pos2::new(
                    if left {
                        block.left() + 1.0
                    } else {
                        block.right() - 1.0
                    },
                    block.top() + 12.0,
                );
                let end = start
                    + Vec2::new(
                        if left {
                            20.0 * app.zoom
                        } else {
                            -20.0 * app.zoom
                        },
                        0.0,
                    );
                frame(
                    &mut app,
                    &ctx,
                    vec![egui::Event::PointerMoved(start), button(start, true)],
                );
                let shapes = frame_shapes(
                    &mut app,
                    &ctx,
                    vec![egui::Event::PointerMoved(end)],
                    Vec2::new(1280.0, 800.0),
                );
                let preview = app
                    .clip_drag_preview(app.drag.as_ref().unwrap(), end, false)
                    .unwrap();
                let minimum = initial.min(frames(0.5));
                assert!(preview.valid);
                assert_eq!(preview.clip.length_frames, minimum);
                assert_eq!(
                    preview.clip.source_offset_frame,
                    original.source_offset_frame
                );
                if left {
                    assert_eq!(preview.clip.end(), original.end());
                    let repeat = original
                        .repeat
                        .unwrap()
                        .shifted(i128::from(initial - minimum));
                    assert_eq!(
                        preview.clip.repeat,
                        if initial > minimum
                            && (minimum == repeat.length_frames
                                || minimum <= repeat.length_frames - repeat.phase_frame)
                        {
                            None
                        } else {
                            Some(repeat)
                        }
                    );
                } else {
                    assert_eq!(preview.clip.start_frame, original.start_frame);
                    assert_eq!(
                        preview.clip.repeat,
                        if initial > minimum {
                            None
                        } else {
                            original.repeat
                        }
                    );
                }
                assert!(has_preview_outline(
                    &shapes,
                    app.clip_block(lane, &preview.clip, preview.clip.start_frame),
                    theme::accent(&ctx)
                ));
                frame(&mut app, &ctx, vec![button(end, false)]);
                let placed = &app.session.project.tracks[0].clips[0];
                assert_eq!(placed.start_frame, preview.clip.start_frame);
                assert_eq!(placed.length_frames, minimum);
                assert_eq!(placed.repeat, preview.clip.repeat);
                assert_eq!(app.dirty, initial > minimum);
                assert!(app.error.is_none());
                app.session.project.validate().unwrap();
            }
        }
    }

    #[test]
    fn trimming_looping_and_returning_to_the_base_restores_full_source_extension() {
        fn drag_edge(
            app: &mut DawUi,
            ctx: &egui::Context,
            track: Id,
            left: bool,
            header: bool,
            delta: f32,
        ) {
            frame(app, ctx, vec![]);
            let clip = app.session.project.tracks[0].clips[0].clone();
            let lane = app.lane_bounds[&track];
            let block = app.clip_block(lane, &clip, clip.start_frame);
            let start = Pos2::new(
                if left {
                    block.left() + 1.0
                } else {
                    block.right() - 1.0
                },
                block.top() + if header { 12.0 } else { 40.0 },
            );
            let end = start + Vec2::new(delta * app.zoom, 0.0);
            frame(
                app,
                ctx,
                vec![egui::Event::PointerMoved(start), button(start, true)],
            );
            frame(app, ctx, vec![egui::Event::PointerMoved(end)]);
            let preview = app
                .clip_drag_preview(app.drag.as_ref().unwrap(), end, false)
                .unwrap();
            assert!(preview.valid);
            frame(app, ctx, vec![button(end, false)]);
            let placed = &app.session.project.tracks[0].clips[0];
            assert_eq!(placed.start_frame, preview.clip.start_frame);
            assert_eq!(placed.source_offset_frame, preview.clip.source_offset_frame);
            assert_eq!(placed.length_frames, preview.clip.length_frames);
            assert_eq!(placed.repeat, preview.clip.repeat);
            assert!(app.error.is_none());
            app.session.project.validate().unwrap();
        }

        let source = TestWav::new();
        let audio = daw_media::decode_wav(&source.0).unwrap();
        for (left, return_left) in [(false, false), (true, true), (false, true), (true, false)] {
            let (mut app, track) = fixture();
            app.session.project.assets[0].decoded_frame_count = 48000;
            app.session.project.assets[0].source_metadata.channels = 1;
            let clip = &mut app.session.project.tracks[0].clips[0];
            clip.start_frame = frames(2.0);
            clip.length_frames = frames(1.0);
            let original = clip.clone();
            app.session.audio.insert(clip.asset_id, audio.clone());
            let ctx = context();
            drag_edge(&mut app, &ctx, track, true, false, 0.25);
            drag_edge(&mut app, &ctx, track, false, false, -0.25);
            let trimmed = app.session.project.tracks[0].clips[0].clone();
            assert_eq!(trimmed.source_offset_frame, frames(0.25));
            assert_eq!(trimmed.length_frames, frames(0.5));
            drag_edge(
                &mut app,
                &ctx,
                track,
                left,
                true,
                if left { -0.75 } else { 0.75 },
            );
            let looped = app.session.project.tracks[0].clips[0].clone();
            assert!(looped.repeat.is_some());
            drag_edge(
                &mut app,
                &ctx,
                track,
                return_left,
                true,
                if return_left { 0.75 } else { -0.75 },
            );
            let returned = &app.session.project.tracks[0].clips[0];
            assert_eq!(returned.repeat, None);
            let returned_start = if return_left {
                looped.end() - trimmed.length_frames
            } else {
                looped.start_frame
            };
            assert_eq!(returned.start_frame, returned_start);
            assert_eq!(returned.source_offset_frame, trimmed.source_offset_frame);
            assert_eq!(returned.length_frames, trimmed.length_frames);
            drag_edge(&mut app, &ctx, track, true, false, -2.0);
            drag_edge(&mut app, &ctx, track, false, false, 2.0);
            let restored = &app.session.project.tracks[0].clips[0];
            assert_eq!(restored.repeat, None);
            assert_eq!(
                restored.start_frame,
                returned_start - trimmed.source_offset_frame
            );
            assert_eq!(restored.source_offset_frame, original.source_offset_frame);
            assert_eq!(restored.length_frames, original.length_frames);
            assert!(std::sync::Arc::ptr_eq(
                &app.session.audio[&restored.asset_id].samples,
                &audio.samples
            ));
        }

        // Previously saved base-length loops must also allow source extension.
        for phase in [0, frames(0.25)] {
            let (mut app, track) = fixture();
            let clip = &mut app.session.project.tracks[0].clips[0];
            clip.start_frame = frames(2.0);
            clip.source_offset_frame = frames(3.0);
            clip.length_frames = frames(1.0);
            clip.repeat = Some(daw_core::ClipLoop {
                length_frames: frames(1.0),
                phase_frame: phase,
            });
            let ctx = context();
            drag_edge(&mut app, &ctx, track, false, false, 20.0);
            let restored = &app.session.project.tracks[0].clips[0];
            assert_eq!(restored.repeat, None);
            assert_eq!(restored.source_offset_frame, frames(3.0));
            assert_eq!(restored.length_frames, frames(7.0));
        }
    }

    #[test]
    fn clip_trim_preview_shows_the_waveform_and_matches_the_committed_range() {
        let source = TestWav::new();
        let audio = daw_media::decode_wav(&source.0).unwrap();
        for (zoom, scroll) in [(70.0, 0.0), (140.0, 1.0)] {
            for left in [true, false] {
                let (mut app, track) = fixture();
                app.zoom = zoom;
                app.scroll = scroll;
                app.session.project.assets[0].decoded_frame_count = 48000;
                app.session.project.assets[0].source_metadata.channels = 1;
                let clip = &mut app.session.project.tracks[0].clips[0];
                clip.start_frame = frames(2.0);
                clip.source_offset_frame = frames(0.25);
                clip.length_frames = frames(0.5);
                let original = clip.clone();
                app.session.audio.insert(clip.asset_id, audio.clone());
                let ctx = context();
                frame(&mut app, &ctx, vec![]);
                let lane = app.lane_bounds[&track];
                let block = app.clip_block(lane, &original, original.start_frame);
                let start = Pos2::new(
                    if left {
                        block.left() + 1.0
                    } else {
                        block.right() - 1.0
                    },
                    lane.top() + 40.0,
                );
                let end = start + Vec2::new(if left { 0.25 * zoom } else { -0.25 * zoom }, 0.0);
                frame(
                    &mut app,
                    &ctx,
                    vec![egui::Event::PointerMoved(start), button(start, true)],
                );
                let shapes = frame_shapes(
                    &mut app,
                    &ctx,
                    vec![egui::Event::PointerMoved(end)],
                    Vec2::new(1280.0, 800.0),
                );
                let preview = app
                    .clip_drag_preview(app.drag.as_ref().unwrap(), end, false)
                    .unwrap();
                assert!(preview.valid);
                assert_eq!(preview.track, track);
                assert_eq!(
                    preview.clip.start_frame,
                    if left { frames(2.25) } else { frames(2.0) }
                );
                assert_eq!(
                    preview.clip.source_offset_frame,
                    if left { frames(0.5) } else { frames(0.25) }
                );
                assert_eq!(preview.clip.length_frames, frames(0.25));
                let block = app.clip_block(lane, &preview.clip, preview.clip.start_frame);
                assert!(has_preview_outline(&shapes, block, theme::accent(&ctx)));
                assert!(shapes.iter().any(|shape| matches!(&shape.shape, egui::Shape::LineSegment { stroke, .. } if stroke.color == clip_surface(&ctx, app.session.project.tracks[0].color, None).waveform.gamma_multiply(0.75))));
                let unchanged = &app.session.project.tracks[0].clips[0];
                assert_eq!(
                    (
                        unchanged.start_frame,
                        unchanged.source_offset_frame,
                        unchanged.length_frames
                    ),
                    (
                        original.start_frame,
                        original.source_offset_frame,
                        original.length_frames
                    )
                );
                assert!(!app.dirty);
                frame(&mut app, &ctx, vec![button(end, false)]);
                let placed = &app.session.project.tracks[0].clips[0];
                assert_eq!(
                    (
                        placed.start_frame,
                        placed.source_offset_frame,
                        placed.length_frames
                    ),
                    (
                        preview.clip.start_frame,
                        preview.clip.source_offset_frame,
                        preview.clip.length_frames
                    )
                );
                assert!(std::sync::Arc::ptr_eq(
                    &app.session.audio[&placed.asset_id].samples,
                    &audio.samples
                ));
                assert!(app.dirty);
                assert!(app.error.is_none());
                app.session.project.validate().unwrap();
            }
        }
    }
    #[test]
    fn clip_trim_preview_and_release_clamp_source_timeline_and_minimum_length() {
        for (left, start_seconds, offset_seconds, length_seconds, delta, expected) in [
            (true, 5.0, 3.0, 4.0, -20.0, (frames(2.0), 0, frames(7.0))),
            (true, 1.0, 3.0, 4.0, -20.0, (0, frames(2.0), frames(5.0))),
            (
                false,
                2.0,
                3.0,
                4.0,
                20.0,
                (frames(2.0), frames(3.0), frames(7.0)),
            ),
            (
                true,
                2.0,
                3.0,
                4.0,
                20.0,
                (frames(6.0) - 1, frames(7.0) - 1, 1),
            ),
            (false, 2.0, 3.0, 4.0, -20.0, (frames(2.0), frames(3.0), 1)),
            (true, 1.0, 0.0, 4.0, -20.0, (frames(1.0), 0, frames(4.0))),
            (false, 1.0, 0.0, 10.0, 20.0, (frames(1.0), 0, frames(10.0))),
        ] {
            let (mut app, track) = fixture();
            // Keep the ten-second source edge visible beside the two panels and toolbar.
            app.zoom = 60.0;
            let clip = &mut app.session.project.tracks[0].clips[0];
            clip.start_frame = frames(start_seconds);
            clip.source_offset_frame = frames(offset_seconds);
            clip.length_frames = frames(length_seconds);
            let original = (
                clip.start_frame,
                clip.source_offset_frame,
                clip.length_frames,
            );
            let ctx = context();
            frame(&mut app, &ctx, vec![]);
            let lane = app.lane_bounds[&track];
            let block = app.clip_block(
                lane,
                &app.session.project.tracks[0].clips[0],
                frames(start_seconds),
            );
            let start = Pos2::new(
                if left {
                    block.left() + 1.0
                } else {
                    block.right() - 1.0
                },
                lane.top() + 40.0,
            );
            let end = start + Vec2::new(delta * app.zoom, 0.0);
            frame(
                &mut app,
                &ctx,
                vec![egui::Event::PointerMoved(start), button(start, true)],
            );
            let shapes = frame_shapes(
                &mut app,
                &ctx,
                vec![egui::Event::PointerMoved(end)],
                Vec2::new(1280.0, 800.0),
            );
            let preview = app
                .clip_drag_preview(app.drag.as_ref().unwrap(), end, false)
                .unwrap();
            let clip = &preview.clip;
            assert_eq!(
                (
                    clip.start_frame,
                    clip.source_offset_frame,
                    clip.length_frames
                ),
                expected
            );
            assert!(preview.valid);
            assert!(has_preview_outline(
                &shapes,
                app.clip_block(lane, clip, clip.start_frame),
                theme::accent(&ctx)
            ));
            assert!(!app.dirty);
            frame(&mut app, &ctx, vec![button(end, false)]);
            let clip = &app.session.project.tracks[0].clips[0];
            assert_eq!(
                (
                    clip.start_frame,
                    clip.source_offset_frame,
                    clip.length_frames
                ),
                expected
            );
            assert_eq!(app.dirty, expected != original);
            assert!(app.error.is_none());
            app.session.project.validate().unwrap();
        }
    }
    #[test]
    fn overlapping_clip_trim_and_loop_previews_trim_or_remove_neighbors() {
        for (left, header) in [(true, false), (false, false), (true, true), (false, true)] {
            let (mut app, track) = fixture();
            let clip = &mut app.session.project.tracks[0].clips[0];
            clip.start_frame = frames(2.0);
            clip.source_offset_frame = frames(3.0);
            clip.length_frames = frames(4.0);
            let original = clip.clone();
            let mut neighbor = clip.clone();
            neighbor.id = Id::new_v4();
            neighbor.start_frame = frames(if left { 0.0 } else { 7.0 });
            neighbor.source_offset_frame = 0;
            neighbor.length_frames = frames(1.0);
            app.session.project.tracks[0].clips.push(neighbor.clone());
            let ctx = context();
            frame(&mut app, &ctx, vec![]);
            let lane = app.lane_bounds[&track];
            let block = app.clip_block(lane, &original, original.start_frame);
            let start = Pos2::new(
                if left {
                    block.left() + 1.0
                } else {
                    block.right() - 1.0
                },
                lane.top() + if header { 12.0 } else { 40.0 },
            );
            let end = start
                + Vec2::new(
                    if left {
                        -1.5 * app.zoom
                    } else {
                        2.0 * app.zoom
                    },
                    0.0,
                );
            frame(
                &mut app,
                &ctx,
                vec![egui::Event::PointerMoved(start), button(start, true)],
            );
            let shapes = frame_shapes(
                &mut app,
                &ctx,
                vec![egui::Event::PointerMoved(end)],
                Vec2::new(1280.0, 800.0),
            );
            let preview = app
                .clip_drag_preview(app.drag.as_ref().unwrap(), end, false)
                .unwrap();
            assert!(preview.valid);
            assert!(has_preview_outline(
                &shapes,
                app.clip_block(lane, &preview.clip, preview.clip.start_frame),
                theme::accent(&ctx)
            ));
            frame(&mut app, &ctx, vec![button(end, false)]);
            assert!(app.error.is_none());
            assert!(app.dirty);
            let remaining = app.session.project.tracks[0]
                .clips
                .iter()
                .find(|clip| clip.id == neighbor.id);
            if left {
                let remaining = remaining.unwrap();
                assert_eq!(remaining.start_frame, 0);
                assert_eq!(remaining.length_frames, frames(0.5));
                assert_eq!(remaining.source_offset_frame, 0);
            } else {
                assert!(remaining.is_none());
            }
            let clip = app.session.project.tracks[0]
                .clips
                .iter()
                .find(|clip| clip.id == original.id)
                .unwrap();
            assert_eq!(
                (
                    clip.start_frame,
                    clip.source_offset_frame,
                    clip.length_frames
                ),
                (
                    preview.clip.start_frame,
                    preview.clip.source_offset_frame,
                    preview.clip.length_frames
                )
            );
            assert_eq!(clip.repeat, preview.clip.repeat);
            app.session.project.validate().unwrap();
        }
    }
    #[test]
    fn clips_move_between_tracks_and_trim_without_changing_sources() {
        let (mut app, first) = fixture();
        let second = app.session.project.add_track().unwrap();
        let ctx = context();
        frame(&mut app, &ctx, vec![]);
        let start = app.lane_bounds[&first].min + Vec2::new(20.0, 12.0);
        let end = app.lane_bounds[&second].min + Vec2::new(90.0, 12.0);
        frame(
            &mut app,
            &ctx,
            vec![egui::Event::PointerMoved(start), button(start, true)],
        );
        frame(&mut app, &ctx, vec![egui::Event::PointerMoved(end)]);
        frame(&mut app, &ctx, vec![button(end, false)]);
        assert!(app.session.project.tracks[0].clips.is_empty());
        assert_eq!(app.session.project.tracks[1].clips[0].start_frame, 48000);
        frame(&mut app, &ctx, vec![]);
        let start = app.lane_bounds[&second].min + Vec2::new(71.0, 40.0);
        let end = start + Vec2::new(70.0, 0.0);
        frame(
            &mut app,
            &ctx,
            vec![egui::Event::PointerMoved(start), button(start, true)],
        );
        frame(&mut app, &ctx, vec![egui::Event::PointerMoved(end)]);
        frame(&mut app, &ctx, vec![button(end, false)]);
        let clip = &app.session.project.tracks[1].clips[0];
        assert_eq!(
            (
                clip.start_frame,
                clip.source_offset_frame,
                clip.length_frames
            ),
            (96000, 48000, 432000)
        );
        assert_eq!(app.session.project.assets[0].decoded_frame_count, 480000);
    }
}

mod multiband_compressor_panel;
mod multiband_eq_panel;
