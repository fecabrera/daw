//! Shared beat subtrack selection, headers and release-only ordering for both views.
use super::*;
use crate::beat_grid::StepEditMode;
use daw_core::{BeatEdit, BeatResolution, BeatSubtrack, TrackKind};
use egui::Color32;

mod timeline;
pub(super) use timeline::TimelineState;

const STEP_INSETS: Vec2 = Vec2::new(1.0, 2.0);
const SUBTRACK_AUDITION_WIDTH: f32 = 16.0;
pub(super) const SUBTRACK_LANE_HEIGHT: f32 = 32.0;

impl DawUi {
    pub(crate) fn beat_subtrack_meter(
        &self,
        subtrack: Id,
        main: Id,
    ) -> Option<&daw_output::StereoMeter> {
        #[cfg(test)]
        if let Some(meter) = self.timeline_beats.test_meters.get(&(subtrack, main)) {
            return Some(meter);
        }
        self.output
            .as_ref()
            .and_then(|output| output.layer_meter(subtrack, main))
    }
}

pub(super) fn trigger_note_name(pitch: u8) -> String {
    let name = daw_unit_core::note_name(pitch);
    if name.contains('#') {
        format!("{}#", name.replace('#', ""))
    } else {
        name
    }
}

pub(super) fn parse_trigger_note(text: &str) -> Option<f64> {
    let text = text.trim();
    let sharp = text.contains('#');
    let natural = if sharp {
        if let Some(natural) = text.strip_suffix('#') {
            natural.to_owned()
        } else {
            format!("{}{}", text.get(..1)?, text.get(1..)?.strip_prefix('#')?)
        }
    } else {
        text.to_owned()
    };
    daw_unit_core::natural_note(&natural, sharp).map(f64::from)
}

/// Row controls never need source, effect or modulation graphs.
#[derive(Clone)]
pub(super) struct BeatRow {
    id: Id,
    name: String,
    muted: bool,
    soloed: bool,
    trigger_pitch: u8,
    stops: Vec<Id>,
    mix: RowMix,
}
#[derive(Clone, Copy, PartialEq)]
struct RowMix {
    id: Id,
    gain_db: f32,
    pan: f32,
}
impl From<&BeatSubtrack> for BeatRow {
    fn from(row: &BeatSubtrack) -> Self {
        Self {
            id: row.id,
            name: row.name.clone(),
            muted: row.muted,
            soloed: row.soloed,
            trigger_pitch: row.trigger_pitch,
            stops: row.stops.clone(),
            mix: RowMix {
                id: row.instrument.main.id,
                gain_db: row.instrument.main.gain_db,
                pan: row.instrument.main.pan,
            },
        }
    }
}

#[derive(Default)]
pub(super) struct BeatUi {
    track: Option<Id>,
    subtrack_context: bool,
    pub primary: Option<Id>,
    primary_index: usize,
    pub output_selected: bool,
    selected: HashSet<Id>,
    states: std::collections::HashMap<Id, instrument_panel::InstrumentUi>,
    pub step_index: crate::beat_grid::StepIndex,
    pub thumbnails: std::cell::RefCell<crate::beat_thumbnail::Cache>,
    rename: Option<(Id, String, bool)>,
    drag: Option<BeatDrag>,
    step_stroke: Option<crate::beat_grid::StepStroke>,
    step_mode: StepEditMode,
    length_drag: Option<MonitorDrag>,
    length_preview: Option<(Id, u64, u64)>,
    length_cancelled: bool,
    focus: selection_focus::SelectionFocus,
    focused_header: Option<egui::Id>,
    group_viewport: Option<Rect>,
    #[cfg(test)]
    pub headers: std::collections::HashMap<Id, Rect>,
    #[cfg(test)]
    pub header_panels: std::collections::HashMap<Id, Rect>,
    #[cfg(test)]
    pub trigger_pitch_bounds: Option<[Rect; 2]>,
    #[cfg(test)]
    pub steps: std::collections::HashMap<(Id, u32), Rect>,
    #[cfg(test)]
    pub clip_steps: std::collections::HashMap<(Id, Id, u32), Rect>,
    #[cfg(test)]
    pub repeated_steps: Vec<(Id, Id, u32, Rect)>,
    #[cfg(test)]
    pub disabled_steps: Vec<(Id, Rect)>,
    #[cfg(test)]
    pub audition_steps: std::collections::HashMap<Id, Rect>,
    #[cfg(test)]
    pub grid_options: Option<Rect>,
    #[cfg(test)]
    pub subdivision_bounds: Option<Rect>,
    #[cfg(test)]
    pub step_mode_bounds: Option<[Rect; 2]>,
    #[cfg(test)]
    pub subdivision_items: Vec<(BeatResolution, Rect)>,
    #[cfg(test)]
    pub mix_bounds: std::collections::HashMap<Id, [Rect; 4]>,
}
struct BeatDrag {
    pane: BeatDragPane,
    view: ViewMode,
    revision: u64,
    order: Vec<Id>,
    moving: Vec<Id>,
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum BeatDragPane {
    Editor,
    #[cfg(test)]
    Tracks,
}
impl DawUi {
    pub(super) fn beat_step_mode_buttons(&mut self, ui: &mut egui::Ui) {
        let [on_off, velocity] = editor_toolbar::mode_buttons(
            ui,
            ["On/Off", "Velocity"],
            usize::from(self.beat_ui.step_mode == StepEditMode::Velocity),
        );
        if on_off.clicked() {
            self.beat_ui.step_mode = StepEditMode::OnOff;
        } else if velocity.clicked() {
            self.beat_ui.step_mode = StepEditMode::Velocity;
        }
        #[cfg(test)]
        {
            self.beat_ui.step_mode_bounds = Some([on_off.rect, velocity.rect]);
        }
    }

    pub(super) fn beat_subtrack_parent(&self) -> Option<Id> {
        self.beat_ui.track.filter(|&id| {
            self.selected_track.is_none()
                && self.beat_ui.subtrack_context
                && self.session.project.beat(id).is_some()
        })
    }

    pub(super) fn track_context(&self) -> Option<Id> {
        self.selected_track.or_else(|| self.beat_subtrack_parent())
    }

    pub(super) fn clear_beat_subtrack_context(&mut self) {
        if self.beat_ui.subtrack_context {
            self.beat_ui.subtrack_context = false;
            self.beat_ui.output_selected = true;
            self.beat_ui.selected.clear();
        }
    }

    pub(super) fn cancel_beat_reorder(&mut self, pane: Option<BeatDragPane>) {
        if pane.is_none_or(|pane| self.beat_ui.drag.as_ref().is_some_and(|d| d.pane == pane)) {
            self.beat_ui.drag = None;
        }
    }
    #[cfg(test)]
    pub(super) fn beat_reorder_in(&self, pane: BeatDragPane) -> bool {
        self.beat_ui
            .drag
            .as_ref()
            .is_some_and(|drag| drag.pane == pane)
    }
    #[cfg(test)]
    pub(super) fn beat_sampler_waveform(&self, owner: Id, layer: Id) -> Option<Rect> {
        self.instrument_ui
            .samplers
            .iter()
            .chain(
                self.beat_ui
                    .states
                    .values()
                    .flat_map(|state| &state.samplers),
            )
            .find(|bounds| bounds.track == owner && bounds.layer == layer)
            .map(|bounds| bounds.waveform)
    }
    #[cfg(test)]
    pub(super) fn cached_beat_layer_selected(&self, owner: Id, layer: Id) -> bool {
        self.beat_ui
            .states
            .get(&owner)
            .is_some_and(|state| state.selected_layers.contains(&layer))
    }
    pub(super) fn beat_dragging(&self) -> bool {
        self.beat_ui.drag.is_some()
            || self.beat_ui.length_drag.is_some()
            || self.beat_ui.step_stroke.is_some()
    }

    pub(super) fn beat_step_stroke_active(&self) -> bool {
        self.beat_ui.step_stroke.is_some()
    }

    pub(super) fn cancel_unavailable_beat_step_stroke(&mut self, ui: &egui::Ui) {
        if self.beat_ui.step_stroke.as_ref().is_some_and(|stroke| {
            crate::drag::cancelled(ui)
                || !self.edit_environment_available()
                || !self.lower_editor_visible()
                || stroke.view != self.view_mode
                || stroke.revision != self.change_revision
                || Some(stroke.clip) != self.beat_editor_clip_id()
                || !ui.input(|i| i.pointer.primary_down() || i.pointer.primary_released())
                || self.editor_track().is_none_or(|track| {
                    track.kind != TrackKind::Beat
                        || !track.clips.iter().any(|clip| clip.id == stroke.clip)
                })
        }) {
            self.beat_ui.step_stroke = None;
        }
    }
    pub(super) fn beat_sampler_target(&self, pointer: Pos2) -> Option<(Id, Id)> {
        if !self
            .beat_ui
            .group_viewport
            .is_some_and(|r| r.contains(pointer))
        {
            return None;
        }
        self.instrument_ui
            .samplers
            .iter()
            .find(|b| {
                Some(b.track) == self.selected_instrument_owner() && b.panel.contains(pointer)
            })
            .map(|b| (b.track, b.layer))
    }
    pub(super) fn selected_instrument_owner(&self) -> Option<Id> {
        let parent = self.track_context()?;
        if let Some(beat) = self.session.project.beat(parent) {
            if self.beat_ui.track != Some(parent) || self.beat_ui.output_selected {
                return None;
            }
            return self
                .beat_ui
                .primary
                .filter(|id| beat.subtracks.iter().any(|r| r.id == *id))
                .or_else(|| beat.subtracks.first().map(|r| r.id));
        }
        Some(parent)
    }
    pub(super) fn reconcile_beat(&mut self, track: Id) {
        let Some(beat) = self.session.project.beat(track) else {
            return;
        };
        if self.beat_ui.track != Some(track) {
            self.beat_ui = BeatUi {
                track: Some(track),
                output_selected: true,
                ..Default::default()
            };
        }
        self.beat_ui
            .selected
            .retain(|id| beat.subtracks.iter().any(|r| r.id == *id));
        self.beat_ui
            .states
            .retain(|id, _| beat.subtracks.iter().any(|r| r.id == *id));
        if self
            .beat_ui
            .primary
            .is_none_or(|id| !beat.subtracks.iter().any(|r| r.id == id))
        {
            self.beat_ui.primary = beat
                .subtracks
                .iter()
                .find(|r| self.beat_ui.selected.contains(&r.id))
                .or_else(|| {
                    beat.subtracks.get(
                        self.beat_ui
                            .primary_index
                            .min(beat.subtracks.len().saturating_sub(1)),
                    )
                })
                .map(|r| r.id);
        }
        if beat.subtracks.is_empty() {
            self.beat_ui.output_selected = true;
        }
        if let Some(index) = beat
            .subtracks
            .iter()
            .position(|r| Some(r.id) == self.beat_ui.primary)
        {
            self.beat_ui.primary_index = index;
        }
        if self
            .beat_ui
            .rename
            .as_ref()
            .is_some_and(|(id, _, _)| !beat.subtracks.iter().any(|r| r.id == *id))
        {
            self.beat_ui.rename = None;
        }
    }
    pub(super) fn edit_beat(&mut self, track: Id, edit: BeatEdit) {
        self.edit(Edit::Beat {
            track_id: track,
            edit,
        });
    }
    pub(super) fn add_beat_subtrack(&mut self, track: Id) {
        if !self.editing_enabled() {
            return;
        }
        let Some(beat) = self.session.project.beat(track) else {
            return;
        };
        let mut next = beat.clone();
        match next.add_subtrack() {
            Ok(id) => {
                let row = next.subtracks.pop().unwrap();
                self.edit_beat(
                    track,
                    BeatEdit::Add {
                        subtrack: Box::new(row),
                        index: beat.subtracks.len(),
                    },
                );
                self.reconcile_beat(track);
                self.select_beat_subtrack(id, false);
            }
            Err(error) => self.fail(error),
        }
    }
    pub(super) fn clear_layer_selections_except(&mut self, owner: Option<Id>) {
        if owner.is_none() || self.instrument_ui.track != owner {
            self.instrument_ui.clear_layer_selection();
        }
        for (id, state) in &mut self.beat_ui.states {
            if Some(*id) != owner {
                state.clear_layer_selection();
            }
        }
    }
    pub(super) fn has_selected_beat_subtracks(&self) -> bool {
        !self.beat_ui.selected.is_empty()
    }
    pub(super) fn deselect_beat_subtracks(&mut self) {
        self.beat_ui.selected.clear();
    }
    pub(super) fn selected_mixer_beat_row(&self) -> Option<(Id, &BeatSubtrack)> {
        (self.view_mode == ViewMode::Mixer)
            .then(|| self.selected_beat_subtrack())
            .flatten()
            .filter(|(parent, _)| self.timeline_beat_open(*parent))
    }

    pub(super) fn selected_beat_subtrack(&self) -> Option<(Id, &BeatSubtrack)> {
        let parent = self.beat_subtrack_parent()?;
        let beat = self.session.project.beat(parent)?;
        let row = beat
            .subtracks
            .iter()
            .find(|row| Some(row.id) == self.beat_ui.primary && self.beat_subtrack_selected(row.id))
            .or_else(|| {
                beat.subtracks
                    .iter()
                    .find(|row| self.beat_subtrack_selected(row.id))
            })?;
        Some((parent, row))
    }

    pub(super) fn beat_subtrack_delete_parent(&self) -> Option<Id> {
        match self.view_mode {
            ViewMode::Timeline | ViewMode::Instrument => self.selected_beat_subtrack(),
            ViewMode::Mixer => self.selected_mixer_beat_row(),
            #[cfg(test)]
            ViewMode::Edit => None,
        }
        .map(|(parent, _)| parent)
    }

    pub(super) fn selected_beat_subtrack_count(&self) -> usize {
        self.beat_ui.selected.len()
    }

    pub(super) fn beat_subtrack_rename_active(&self) -> bool {
        self.beat_ui.rename.is_some()
    }

    pub(super) fn delete_selected_beat_subtracks(&mut self, parent: Id) {
        let Some(beat) = self.session.project.beat(parent) else {
            return;
        };
        let ids: Vec<_> = beat
            .subtracks
            .iter()
            .filter(|row| self.beat_subtrack_selected(row.id))
            .map(|row| row.id)
            .collect();
        if !ids.is_empty() {
            self.edit_beat(parent, BeatEdit::Remove { ids });
        }
    }

    pub(super) fn duplicate_beat_subtracks(&mut self, parent: Id, clicked: Option<Id>) {
        let Some(beat) = self.session.project.beat(parent) else {
            return;
        };
        let edits = beat
            .subtracks
            .iter()
            .filter(|row| {
                clicked.map_or_else(|| self.beat_subtrack_selected(row.id), |id| id == row.id)
            })
            .map(|row| BeatEdit::Duplicate {
                id: row.id,
                new_id: Id::new_v4(),
            })
            .collect();
        self.edit_beat(parent, BeatEdit::Batch(edits));
    }
    pub(super) fn beat_subtrack_selected(&self, id: Id) -> bool {
        self.beat_ui.selected.contains(&id)
    }
    #[cfg(test)]
    pub(super) fn focus_beat_header(&mut self, ui: &egui::Ui, rect: Rect, focus: egui::Id) {
        self.beat_ui.focused_header = Some(focus);
        ui.ctx().memory_mut(|memory| memory.request_focus(focus));
        self.beat_ui.focus.set(ui, rect, false);
    }
    pub(super) fn beat_select(&mut self, ui: &egui::Ui, id: Id, rect: Rect, focus: egui::Id) {
        self.beat_ui.focused_header = Some(focus);
        ui.ctx().memory_mut(|m| m.request_focus(focus));
        self.select_beat_subtrack(id, ui.input(|i| i.modifiers.shift));
        self.beat_ui.focus.set(ui, rect, false);
    }
    fn select_beat_subtrack(&mut self, id: Id, shift: bool) {
        self.selected_track = None;
        self.selected_tracks.clear();
        self.master_selected = false;
        self.beat_ui.subtrack_context = true;
        self.beat_ui.output_selected = false;
        self.beat_ui.primary = Some(id);
        crate::unit_selection::select(&mut self.beat_ui.selected, id, shift);
    }
    /// Shared name and drag handle. The full header owns its context menu.
    pub(super) fn begin_beat_rename(&mut self, id: Id, name: String) {
        self.beat_ui.rename = Some((id, name, true));
    }
    pub(super) fn beat_renaming(&self, id: Id) -> bool {
        self.beat_ui
            .rename
            .as_ref()
            .is_some_and(|(owner, _, _)| *owner == id)
    }
    pub(super) fn beat_rename_input(
        &mut self,
        ui: &mut egui::Ui,
        track: Id,
        row: &BeatRow,
        font_size: f32,
    ) -> Option<egui::Response> {
        if !self.beat_renaming(row.id) {
            return None;
        }
        let escape_pressed = ui.input(|i| i.key_pressed(egui::Key::Escape));
        let (_, text, focus) = self.beat_ui.rename.as_mut().unwrap();
        let response = rows::name_input(
            ui,
            text,
            ui.make_persistent_id(("beat-name", row.id)),
            font_size,
            focus,
        );
        response.widget_info(|| {
            egui::WidgetInfo::text_edit(
                ui.is_enabled(),
                &row.name,
                text.as_str(),
                "Beat subtrack name",
            )
        });
        let action = if escape_pressed {
            ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
            Some(InlineEditAction::Cancel)
        } else {
            inline_edit_action(ui, &response)
        };
        if let Some(action) = action {
            response.surrender_focus();
            if let Some((id, name, _)) = self.beat_ui.rename.take()
                && action == InlineEditAction::Commit
                && !name.trim().is_empty()
                && name != row.name
            {
                self.edit_beat(track, BeatEdit::Rename { id, name });
            }
        }
        Some(response)
    }
    pub(super) fn select_beat_track_header(&mut self, track: Id, owner: Id, extend: bool) {
        if !extend
            && self.beat_subtrack_parent() == Some(track)
            && self.beat_subtrack_selected(owner)
            && (self.selected_clip.is_some() || !self.selected_clips.is_empty())
        {
            return;
        }
        self.switch_beat_owner(track, owner, extend);
    }

    pub(super) fn switch_beat_owner(&mut self, track: Id, owner: Id, extend: bool) {
        if extend
            || self.beat_subtrack_parent() != Some(track)
            || self.beat_ui.primary != Some(owner)
            || self.beat_ui.selected.len() != 1
        {
            self.clear_timeline_clip_selection();
        }
        self.navigate_beat_owner(track, Some(owner), extend);
    }

    /// Select an owner without substituting a virtual row for the real project track.
    pub(super) fn navigate_beat_owner(&mut self, track: Id, owner: Option<Id>, shift: bool) {
        self.reconcile_beat(track);
        let Some(beat) = self.session.project.beat(track) else {
            return;
        };
        if self.instrument_ui.track != owner {
            if let Some(previous) = self.instrument_ui.track
                && beat.subtracks.iter().any(|row| row.id == previous)
            {
                self.beat_ui
                    .states
                    .insert(previous, std::mem::take(&mut self.instrument_ui));
            }
            self.instrument_ui = owner
                .and_then(|destination| self.beat_ui.states.remove(&destination))
                .unwrap_or_default();
        }
        if let Some(owner) = owner {
            self.select_beat_subtrack(owner, shift);
        } else {
            if self.beat_subtrack_parent() == Some(track) {
                self.select_track(track, false);
            }
            self.beat_ui.output_selected = true;
            self.beat_ui.selected.clear();
        }
        self.clear_layer_selections_except(owner);
    }
    pub(super) fn beat_name(
        &mut self,
        ui: &mut egui::Ui,
        track: Id,
        row: &BeatRow,
    ) -> egui::Response {
        let editing = self.beat_renaming(row.id);
        let response = self
            .beat_rename_input(ui, track, row, rows::NAME_FONT_SIZE)
            .unwrap_or_else(|| {
                rows::name_button(
                    ui,
                    ("beat_name_text", row.id),
                    &row.name,
                    rows::NAME_FONT_SIZE,
                    self.beat_subtrack_selected(row.id),
                    Sense::click_and_drag(),
                    None,
                )
                .0
                .on_hover_text(&row.name)
                .on_hover_cursor(egui::CursorIcon::Grab)
            });
        #[cfg(test)]
        {
            self.beat_ui.headers.insert(row.id, response.rect);
        }
        if response.clicked() {
            response.request_focus();
            self.beat_select(ui, row.id, response.rect, response.id);
        }
        if response.double_clicked() {
            self.beat_ui.rename = Some((row.id, row.name.clone(), true));
        }
        if !editing && response.drag_started() && self.edit_environment_available() {
            self.begin_beat_reorder(
                ui,
                track,
                row.id,
                response.id,
                response.rect,
                BeatDragPane::Editor,
            );
        }

        response
    }
    pub(super) fn begin_beat_reorder(
        &mut self,
        ui: &egui::Ui,
        track: Id,
        id: Id,
        focus: egui::Id,
        rect: Rect,
        pane: BeatDragPane,
    ) {
        let selected = self.beat_ui.selected.clone();
        self.navigate_beat_owner(track, Some(id), false);
        if selected.contains(&id) {
            self.beat_ui.selected = selected;
        }
        self.beat_ui.focused_header = Some(focus);
        ui.memory_mut(|memory| memory.request_focus(focus));
        self.beat_ui.focus.set(ui, rect, false);
        if let Some(beat) = self.session.project.beat(track) {
            let order: Vec<_> = beat.subtracks.iter().map(|row| row.id).collect();
            let moving = order
                .iter()
                .copied()
                .filter(|id| self.beat_ui.selected.contains(id))
                .collect();
            self.beat_ui.drag = Some(BeatDrag {
                pane,
                view: self.view_mode,
                revision: self.change_revision,
                order,
                moving,
            });
        }
    }
    pub(super) fn beat_header_menu(
        &mut self,
        ui: &mut egui::Ui,
        track: Id,
        row: &BeatRow,
        response: &egui::Response,
        rect: Rect,
    ) {
        #[cfg(test)]
        self.beat_ui.header_panels.insert(row.id, rect);
        let enabled = ui.is_enabled() && self.editing_enabled() && !self.beat_dragging();
        let context_click = enabled
            && ui.rect_contains_pointer(rect)
            && ui.input(|i| i.focused && i.pointer.secondary_clicked());
        menus::ContextMenu::new(response)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .open_memory(if !enabled {
                Some(egui::SetOpenCommand::Bool(false))
            } else {
                context_click.then_some(egui::SetOpenCommand::Bool(true))
            })
            .show(|ui| {
                if ui
                    .add(TrackAction::Rename.menu_button(ui.ctx(), "Rename"))
                    .clicked()
                {
                    self.begin_beat_rename(row.id, row.name.clone());
                    ui.close();
                }
                if ui
                    .add(TrackAction::Duplicate.menu_button(ui.ctx(), "Duplicate"))
                    .clicked()
                {
                    self.duplicate_beat_subtracks(track, Some(row.id));
                    ui.close();
                }
                menus::separator(ui);
                let mut pitch = row.trigger_pitch;
                let pitch_row = menus::value_row(ui, "Trigger pitch", 40.0, |ui| {
                    ui.add(
                        egui::DragValue::new(&mut pitch)
                            .speed(0.1)
                            .range(0..=127)
                            .custom_formatter(|value, _| trigger_note_name(value as u8))
                            .custom_parser(parse_trigger_note)
                            .update_while_editing(false),
                    )
                    .on_hover_text(format!("Trigger pitch: {}", trigger_note_name(pitch)))
                });
                #[cfg(test)]
                {
                    self.beat_ui.trigger_pitch_bounds =
                        Some([pitch_row.response.rect, pitch_row.inner.rect]);
                }
                #[cfg(not(test))]
                let _ = pitch_row;
                if pitch != row.trigger_pitch {
                    self.edit_beat(track, BeatEdit::SetPitch { id: row.id, pitch });
                }
                menus::submenu_with_close_behavior(
                    ui,
                    "Stops",
                    egui::PopupCloseBehavior::CloseOnClickOutside,
                    |ui| {
                        let siblings = self
                            .session
                            .project
                            .beat(track)
                            .map(|b| b.subtracks.iter().map(BeatRow::from).collect::<Vec<_>>())
                            .unwrap_or_default();
                        for other in siblings.iter().filter(|r| r.id != row.id) {
                            let mut selected = row.stops.contains(&other.id);
                            if menus::checkbox(ui, &mut selected, &other.name).changed() {
                                let mut targets = row.stops.clone();
                                if selected {
                                    targets.push(other.id);
                                } else {
                                    targets.retain(|id| *id != other.id);
                                }
                                self.edit_beat(
                                    track,
                                    BeatEdit::SetStops {
                                        id: row.id,
                                        targets,
                                    },
                                );
                            }
                        }
                    },
                );
                menus::separator(ui);
                if ui
                    .add(TrackAction::Delete.menu_button(ui.ctx(), "Delete"))
                    .clicked()
                {
                    if self.beat_subtrack_selected(row.id) {
                        self.delete_selected_beat_subtracks(track);
                    } else {
                        self.edit_beat(track, BeatEdit::Remove { ids: vec![row.id] });
                    }
                    ui.close();
                }
            });
    }
    pub(super) fn finish_beat_rows(
        &mut self,
        ui: &mut egui::Ui,
        track: Id,
        rows: &[(Id, Rect)],
        allowed: Rect,
        pane: BeatDragPane,
    ) {
        if crate::drag::cancelled(ui)
            || !self.edit_environment_available()
            || self
                .beat_ui
                .drag
                .as_ref()
                .is_some_and(|d| d.revision != self.change_revision || d.view != self.view_mode)
        {
            self.beat_ui.drag = None;
        }
        // Both panes can display the same beat. Only the gesture's origin owns
        // preview scrolling and release cleanup, including invalid outside drops.
        if let Some(drag) = self.beat_ui.drag.as_ref().filter(|drag| drag.pane == pane) {
            crate::drag::scroll_drag(ui, crate::drag::Axis::Vertical, 360.0, true, ui.clip_rect());
            let pointer = ui
                .input(|i| i.pointer.interact_pos())
                .filter(|p| allowed.contains(*p));
            ui.ctx().set_cursor_icon(if pointer.is_some() {
                egui::CursorIcon::Grabbing
            } else {
                egui::CursorIcon::NotAllowed
            });
            if let Some(pointer) = pointer {
                let slot = rows.partition_point(|(_, r)| pointer.y > r.center().y);
                let y = rows.get(slot).map_or_else(
                    || rows.last().map_or(ui.min_rect().top(), |(_, r)| r.bottom()),
                    |(_, r)| r.top(),
                );
                ui.painter().hline(
                    ui.clip_rect().x_range(),
                    y,
                    Stroke::new(2.0, ui.visuals().selection.bg_fill),
                );
                if ui.input(|i| i.pointer.button_released(egui::PointerButton::Primary))
                    && ui.clip_rect().contains(pointer)
                {
                    let current: Vec<_> = self
                        .session
                        .project
                        .beat(track)
                        .map(|b| b.subtracks.iter().map(|r| r.id).collect())
                        .unwrap_or_default();
                    if current == drag.order {
                        let (index, changed) =
                            crate::drag::group_insertion(&drag.order, &drag.moving, slot);
                        if changed {
                            self.edit_beat(
                                track,
                                BeatEdit::Reorder {
                                    ids: drag.moving.clone(),
                                    index,
                                },
                            );
                        }
                    }
                }
            }
            if ui.input(|i| {
                i.pointer.button_released(egui::PointerButton::Primary) || !i.pointer.primary_down()
            }) {
                self.beat_ui.drag = None;
            }
        }
        let delete = self.beat_ui.drag.is_none()
            && !ui.input(|i| i.pointer.any_down())
            && !self.beat_ui.selected.is_empty()
            && self.beat_ui.focus.owns(ui.ctx())
            && self.beat_ui.focused_header == ui.ctx().memory(|m| m.focused())
            && ui.input(|i| i.focused)
            && self.beat_ui.rename.is_none()
            && !ui.ctx().text_edit_focused()
            && self.edit_environment_available()
            && clip_delete::take_delete(ui.ctx());
        if delete {
            self.delete_selected_beat_subtracks(track);
        }
    }
    pub(super) fn beat_pattern_options(&mut self, ui: &mut egui::Ui, track: &daw_core::Track) {
        self.reconcile_beat(track.id);
        let selected = self.beat_editor_clip_id();
        let active = track.clips.iter().find(|c| Some(c.id) == selected).cloned();
        let mut pattern = active
            .as_ref()
            .and_then(|c| {
                self.session
                    .project
                    .assets
                    .iter()
                    .find(|a| a.id == c.asset_id)
            })
            .and_then(|a| a.beat_pattern.as_ref())
            .map(|s| s.pattern.clone());
        let original = pattern.clone();
        if active.is_none() || ui.input(|i| i.pointer.primary_pressed()) {
            self.beat_ui.length_drag = None;
            self.beat_ui.length_preview = None;
            self.beat_ui.length_cancelled = false;
        }
        if let Some(pattern) = &mut pattern {
            let clip = active.as_ref().unwrap();
            let cancelled = self.beat_ui.length_cancelled
                || !ui.is_enabled()
                || !ui.input(|i| i.focused)
                || ui.input(|i| i.key_pressed(egui::Key::Escape))
                || !self.edit_environment_available()
                || self
                    .beat_ui
                    .length_preview
                    .is_some_and(|(id, revision, _)| {
                        id != clip.id || revision != self.change_revision
                    });
            if cancelled {
                self.beat_ui.length_cancelled = true;
                self.beat_ui.length_drag = None;
                self.beat_ui.length_preview = None;
            }
            let frame = self
                .beat_ui
                .length_preview
                .map_or(clip.length_frames, |(_, _, frames)| frames);
            let tempo = self.session.project.tempo_bpm;
            let rate = self.session.project.sample_rate_hz;
            let signature = self.display_time_signature();
            let (minimum, maximum) = if let Some(repeat) = clip.repeat {
                (
                    repeat.length_frames.min(clip.length_frames),
                    u64::MAX - clip.start_frame,
                )
            } else {
                (
                    1,
                    self.session
                        .project
                        .pattern_trim_bounds(clip, daw_core::ClipEdge::Right)
                        .map_or(clip.length_frames, |b| {
                            b.frame_limits().end() - clip.start_frame
                        }),
                )
            };
            ui.label("Clip length");
            let pill = ui.painter().add(egui::Shape::Noop);
            let monitor = transport_monitor_control(
                ui,
                &musical_time::duration_monitor_at_rate_in_meter(
                    frame,
                    tempo,
                    rate,
                    self.display_time_signature(),
                ),
                &format!(
                    "Clip length in bars and beats: {:.6} seconds, {frame} samples",
                    self.session.project.seconds(frame)
                ),
                0,
                Sense::hover(),
            );
            ui.painter().set(
                pill,
                egui::Shape::rect_filled(
                    monitor.response.rect,
                    11.0,
                    theme::palette(ui.ctx()).input,
                ),
            );
            let responses = musical_sections(ui, &monitor, 0);
            #[cfg(test)]
            {
                self.beat_ui.grid_options = Some(monitor.response.rect);
            }
            if !cancelled
                && let Some(frames) = monitor_drag_position(
                    ui,
                    &responses,
                    &mut self.beat_ui.length_drag,
                    clip.length_frames,
                    &musical_steps(tempo, rate, signature),
                    minimum..=maximum,
                )
            {
                self.beat_ui.length_preview = Some((clip.id, self.change_revision, frames));
            }
            if ui.input(|i| i.pointer.button_released(egui::PointerButton::Primary))
                && let Some((_, _, frames)) = self.beat_ui.length_preview.take()
            {
                self.set_beat_clip_length(clip, frames);
            }
            ui.label("Resolution");
            let mut resolution = pattern.resolution;
            #[cfg(test)]
            {
                self.beat_ui.subdivision_items.clear();
            }
            let dropdown = menus::Dropdown::from_id_salt(("beat-grid", track.id))
                .selected_text(resolution_name_in_meter(
                    resolution,
                    None,
                    self.display_time_signature(),
                ))
                .width(60.0)
                .show_ui(ui, |ui| {
                    for choice in BeatResolution::ALL {
                        let response = ui.selectable_value(
                            &mut resolution,
                            choice,
                            resolution_name_in_meter(choice, None, self.display_time_signature()),
                        );
                        #[cfg(test)]
                        {
                            self.beat_ui.subdivision_items.push((choice, response.rect));
                        }
                        #[cfg(not(test))]
                        let _ = response;
                    }
                });
            #[cfg(test)]
            {
                self.beat_ui.subdivision_bounds = Some(dropdown.response.rect);
            }
            let _ = dropdown;
            if resolution != pattern.resolution
                && let Ok(next) = pattern.with_grid(pattern.bars, resolution)
            {
                *pattern = next;
            }
        }

        if pattern != original
            && let (Some(clip), Some(pattern)) = (active, pattern)
        {
            self.edit(Edit::ReplaceBeatPattern {
                clip_id: clip.id,
                pattern,
            });
        }
    }
    fn set_beat_clip_length(&mut self, clip: &Clip, frames: u64) {
        if !self.editing_enabled() {
            return;
        }
        let frames = frames.clamp(1, u64::MAX - clip.start_frame);
        if frames == clip.length_frames {
            return;
        }
        let edge = daw_core::ClipEdge::Right;
        let next = if clip.repeat.is_some() {
            let Some(candidate) = self.session.project.looped_clip(
                clip,
                edge,
                i128::from(frames) - i128::from(clip.length_frames),
            ) else {
                self.fail("Beat loop exceeds timing bounds");
                return;
            };
            self.session.project.resized_clips(&[candidate], edge)
        } else {
            let mut candidate = clip.clone();
            candidate.length_frames = frames;
            self.session.project.trimmed_clips(&[candidate], edge)
        };
        match next {
            Ok(next) => self.publish_resize(next),
            Err(error) => self.fail(error),
        }
    }
    pub(super) fn beat_grid(&mut self, ui: &mut egui::Ui, track: &daw_core::Track) {
        self.cancel_unavailable_beat_step_stroke(ui);
        self.reconcile_beat(track.id);
        let Some(rows) = self
            .session
            .project
            .beat(track.id)
            .map(|beat| beat.subtracks.iter().map(BeatRow::from).collect::<Vec<_>>())
        else {
            return;
        };
        let selected = self.beat_editor_clip_id();
        let active = track.clips.iter().find(|c| Some(c.id) == selected).cloned();
        let pattern = active
            .as_ref()
            .and_then(|c| {
                self.session
                    .project
                    .assets
                    .iter()
                    .find(|a| a.id == c.asset_id)
            })
            .and_then(|a| a.beat_pattern.as_ref())
            .map(|s| s.pattern.clone());
        let mut changed_pattern = None;
        let mut audition = None;
        let mut direct_audition = None;
        let velocity_mode = self.beat_ui.step_mode == StepEditMode::Velocity;
        let palette = theme::palette(ui.ctx());
        let current_step_outline = ui.visuals().selection.bg_fill;
        let (accent, accent_text) = theme::accent_button_colors(ui.ctx());
        let velocity_text = if accent == settings::AccentColor::SoundDeskLime.color() {
            theme::LIGHT.text
        } else {
            accent_text
        };
        let can_edit = self.editing_enabled() && !crate::drag::cancelled(ui);
        // Use the press position even when egui receives subsequent motion or
        // release in the same frame and hit-tests at a different position.
        let stroke_press = (can_edit && !egui::Popup::is_any_open(ui.ctx()))
            .then(|| {
                ui.input(|i| {
                    i.events.iter().find_map(|event| match event {
                        egui::Event::PointerButton {
                            pos,
                            button: egui::PointerButton::Primary,
                            pressed: true,
                            ..
                        } => Some(*pos),
                        _ => None,
                    })
                })
            })
            .flatten()
            .filter(|&pos| ui.ctx().layer_id_at(pos) == Some(ui.layer_id()));
        let collect_tiles = self.beat_step_stroke_active() || stroke_press.is_some();
        let mut stroke_tiles = Vec::new();
        let mut stroke_started = false;
        self.beat_ui
            .step_index
            .retain(track.clips.iter().map(|c| c.asset_id));
        #[cfg(test)]
        {
            self.beat_ui.headers.clear();
            self.beat_ui.mix_bounds.clear();
            self.beat_ui.steps.clear();
            self.beat_ui.clip_steps.clear();
            self.beat_ui.repeated_steps.clear();
            self.beat_ui.disabled_steps.clear();
            self.beat_ui.audition_steps.clear();
        }
        let clock = self.musical_timeline();
        let width = (ui.available_width()
            - TRACK_WIDTH
            - track_overview::LABEL_WIDTH
            - ui.spacing().scroll.allocated_width())
        .max(1.0);
        let first_frame = clock.frame_at_pixel(0.0).max(0) as u64;
        let last_frame = clock.frame_at_pixel(f64::from(width)).max(0) as u64;
        let mut cells = Vec::new();
        let mut playhead = None;
        if let (Some(clip), Some(pattern)) = (&active, &pattern) {
            self.beat_ui.step_index.prepare(clip.asset_id, pattern);
            cells = crate::beat_grid::editor_cells(
                &self.session.project,
                clip,
                pattern,
                first_frame..last_frame.saturating_add(1),
                self.session.project.sample_rate_hz as f64 / f64::from(self.view_zoom()),
            );
            playhead = crate::beat_grid::editor_playhead(&self.session.project, clip);
        }
        let viewport = ui.available_rect_before_wrap();
        let scroll = egui::ScrollArea::vertical()
            .id_salt("beat-rows")
            .vertical_scroll_offset(self.midi_editor.content.vertical_scroll)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let mut row_bounds = Vec::new();
                for row in &rows {
                    let top = ui.next_widget_position();
                    let height = SUBTRACK_LANE_HEIGHT;
                    let rect = Rect::from_min_size(top, Vec2::new(ui.available_width(), height));
                    row_bounds.push((row.id, rect));
                    // Keep full-list drag geometry while omitting offscreen widgets.
                    // Retain active controls and renames until their normal gesture/focus cleanup.
                    let active_row = self.beat_ui.primary == Some(row.id)
                        && (ui.input(|i| i.pointer.any_down())
                            || ui.ctx().memory(|m| m.focused().is_some()));
                    if !rect.intersects(ui.clip_rect())
                        && !active_row
                        && !self
                            .beat_ui
                            .rename
                            .as_ref()
                            .is_some_and(|(id, _, _)| *id == row.id)
                    {
                        ui.allocate_space(rect.size());
                        continue;
                    }
                    let selected = self.beat_subtrack_selected(row.id);
                    let lane_background = if selected {
                        theme::selected_track_background(ui.ctx())
                    } else {
                        palette.background
                    };
                    if selected {
                        ui.painter().rect_filled(rect, 0.0, lane_background);
                    }
                    let mut row_ui =
                        ui.new_child(egui::UiBuilder::new().id_salt(row.id).max_rect(rect));
                    row_ui.horizontal_top(|ui| {
                        let rect = Rect::from_min_size(
                            ui.next_widget_position(),
                            Vec2::new(TRACK_WIDTH, height),
                        );
                        if selected {
                            ui.painter().rect_filled(
                                rect,
                                0.0,
                                theme::selected_track_header_background(ui.ctx()),
                            );
                        }
                        // The background claims empty header space; child controls keep their
                        // own pointer and keyboard interactions above it.
                        let panel = ui.interact(
                            rect,
                            ui.id().with(("beat-header", row.id)),
                            Sense::click(),
                        );
                        let mut header = ui.new_child(
                            egui::UiBuilder::new()
                                .id_salt(row.id)
                                .max_rect(rect.shrink2(Vec2::new(7.0, 2.0)))
                                .layout(egui::Layout::top_down(egui::Align::Min)),
                        );
                        header.spacing_mut().item_spacing = Vec2::new(mix_controls::GROUP_GAP, 4.0);
                        let mut bus = row.mix;
                        let knob_preview = knobs::KnobPreviewScope::new(ui.ctx());
                        let (mut muted, mut soloed) = (row.muted, row.soloed);
                        let levels = self
                            .beat_subtrack_meter(row.id, row.mix.id)
                            .map_or([(0.0, false); 2], |meter| meter.levels());
                        let ((response, knobs, toggles), cleared) =
                            meters::stereo_panel_with_content(
                                &mut header,
                                height - 4.0,
                                levels,
                                |header| {
                                    drag::guarded(
                                        header,
                                        !self.beat_dragging() && self.edit_environment_available(),
                                        self.edit_environment_available()
                                            && !self.drag_feedback.active(),
                                        |ui| {
                                            mix_controls::named_row(
                                                ui,
                                                (&mut bus.gain_db, &mut bus.pan),
                                                &mut muted,
                                                &mut soloed,
                                                |ui| self.beat_name(ui, track.id, row),
                                            )
                                        },
                                    )
                                    .inner
                                },
                            );
                        meters::reset_on_click(
                            ui,
                            self.beat_subtrack_meter(row.id, row.mix.id),
                            cleared,
                        );
                        #[cfg(test)]
                        {
                            self.beat_ui.headers.insert(row.id, response.rect);
                            self.beat_ui.mix_bounds.insert(
                                row.id,
                                [
                                    toggles[0].rect,
                                    toggles[1].rect,
                                    knobs.bounds[1],
                                    knobs.bounds[0],
                                ],
                            );
                        }
                        let press = ui.input(|i| {
                            i.pointer
                                .primary_pressed()
                                .then(|| i.pointer.press_origin())
                                .flatten()
                        });
                        if ui.is_enabled()
                            && !self.beat_dragging()
                            && self.edit_environment_available()
                            && let Some(pointer) =
                                press.filter(|p| rect.intersect(ui.clip_rect()).contains(*p))
                            && !response.rect.contains(pointer)
                        {
                            let on_control = toggles.iter().any(|r| r.rect.contains(pointer))
                                || knobs.bounds.iter().any(|r| r.contains(pointer));
                            self.select_beat_subtrack(row.id, ui.input(|i| i.modifiers.shift));
                            self.beat_ui.focus.set(ui, rect, false);
                            if on_control {
                                // Keep knob/button keyboard focus and guard header-only Delete.
                                self.beat_ui.focused_header = None;
                            } else {
                                self.beat_ui.focused_header = Some(panel.id);
                                panel.request_focus();
                            }
                        }
                        if panel.double_clicked()
                            && self.edit_environment_available()
                            && !self.beat_dragging()
                            && !self.beat_renaming(row.id)
                        {
                            self.begin_beat_rename(row.id, row.name.clone());
                        }
                        self.beat_header_menu(ui, track.id, row, &panel, rect);
                        #[cfg(not(test))]
                        let _ = (response, knobs, toggles);
                        if knob_preview.has_draft() {
                            self.graph_preview.offer_knob(
                                ui.ctx().cumulative_frame_nr(),
                                graph_preview::Preview::MixKnob {
                                    owner: graph_preview::MixOwner::Beat {
                                        track: track.id,
                                        row: row.id,
                                    },
                                    draft: mix_controls::MixValues::new(
                                        bus.gain_db,
                                        bus.pan,
                                        muted,
                                        soloed,
                                    ),
                                },
                            );
                        } else if bus != row.mix || muted != row.muted || soloed != row.soloed {
                            self.edit_beat(
                                track.id,
                                crate::mix_controls::MixValues::new(
                                    bus.gain_db,
                                    bus.pan,
                                    muted,
                                    soloed,
                                )
                                .beat_edit(row.id),
                            );
                        }
                        ui.advance_cursor_after_rect(rect);
                        let preview_cell = Rect::from_center_size(
                            Pos2::new(
                                rect.right() + track_overview::LABEL_WIDTH * 0.5,
                                top.y + height * 0.5,
                            ),
                            Vec2::new(SUBTRACK_AUDITION_WIDTH + 2.0 * STEP_INSETS.x, height),
                        );
                        let bright =
                            !self.drag_feedback.active() && self.edit_environment_available();
                        let preview = drag::guarded(ui, self.editing_enabled(), bright, |ui| {
                            beat_step_button(
                                ui,
                                beat_step_button_rect(preview_cell),
                                false,
                                Sense::click(),
                            )
                        })
                        .inner
                        .on_hover_text(format!("Audition {}", row.name));
                        preview.widget_info(|| {
                            egui::WidgetInfo::labeled(
                                egui::WidgetType::Button,
                                preview.enabled(),
                                format!("Audition {}", row.name),
                            )
                        });
                        #[cfg(test)]
                        {
                            self.beat_ui.audition_steps.insert(row.id, preview.rect);
                        }
                        if preview.clicked() {
                            direct_audition = Some(row.id);
                        }
                        let grid_clip = Rect::from_min_max(
                            Pos2::new(rect.right() + track_overview::LABEL_WIDTH, top.y),
                            Pos2::new(ui.clip_rect().right(), top.y + height),
                        );
                        ui.set_clip_rect(grid_clip.intersect(ui.clip_rect()));
                        ui.scope(|ui| {
                            // Empty tiles need no text padding. The standard button
                            // margin would make dense, fitted sources overlap.
                            ui.spacing_mut().button_padding = Vec2::ZERO;
                            ui.visuals_mut().selection.bg_fill = if velocity_mode {
                                theme::blend(lane_background, accent, 50)
                            } else {
                                accent
                            };
                            // The generic pressed fill matches the selected fill.
                            // An off step must stay visibly off while held.
                            let widgets = &mut ui.visuals_mut().widgets;
                            widgets.active.weak_bg_fill = widgets.hovered.weak_bg_fill;
                            for cell_data in &cells {
                                let crate::beat_grid::Cell {
                                    tick,
                                    start_frame: frame,
                                    end_frame: end,
                                    step_ticks,
                                    ghost,
                                } = *cell_data;
                                let cell_clip = active.as_ref();
                                ui.scope(|ui| {
                                    let left = self.midi_editor.content.left
                                        + clock.pixel_at_frame(frame) as f32;
                                    let right = self.midi_editor.content.left
                                        + clock.pixel_at_frame(end) as f32;
                                    let cell = Rect::from_min_max(
                                        Pos2::new(left, top.y),
                                        Pos2::new(right, top.y + height),
                                    );
                                    if !cell.intersects(ui.clip_rect()) {
                                        return;
                                    }
                                    let step = cell_clip.and_then(|clip| {
                                        self.beat_ui
                                            .step_index
                                            .get(clip.asset_id, row.id, tick)
                                            .cloned()
                                    });
                                    // Separate source beats without moving their time-mapped
                                    // boundaries. Trimmed cells retain their original grouping.
                                    let beat_ticks = daw_core::MIDI_TICKS_PER_BEAT * 4;
                                    let denominator =
                                        u32::from(self.display_time_signature().denominator);
                                    let extra = 2.0_f32.min(
                                        ((cell.width() - 2.0 * STEP_INSETS.x) * 0.25).max(0.0),
                                    );
                                    let mut tile = cell;
                                    if (tick * denominator).is_multiple_of(beat_ticks) {
                                        tile.min.x += extra;
                                    }
                                    if ((tick + step_ticks) * denominator)
                                        .is_multiple_of(beat_ticks)
                                    {
                                        tile.max.x -= extra;
                                    }
                                    let button_rect = beat_step_button_rect(tile);
                                    let saved_velocity = step.as_ref().map(|step| step.velocity);
                                    let mut focus_step = false;
                                    if collect_tiles && !ghost {
                                        let tile = crate::beat_grid::StrokeTile {
                                            row: row.id,
                                            tick,
                                            bounds: button_rect.intersect(ui.clip_rect()),
                                            button: button_rect,
                                            velocity: saved_velocity,
                                        };
                                        if tile.bounds.is_positive() {
                                            if !stroke_started
                                                && let Some(clip) = cell_clip
                                                && let Some(origin) = stroke_press
                                                && tile.bounds.contains(origin)
                                                && origin.x < tile.bounds.right()
                                            {
                                                self.beat_ui.step_stroke =
                                                    Some(crate::beat_grid::StepStroke::new(
                                                        clip.id,
                                                        self.change_revision,
                                                        self.view_mode,
                                                        self.beat_ui.step_mode,
                                                        &tile,
                                                        origin,
                                                    ));
                                                stroke_started = true;
                                                focus_step = true;
                                            }
                                            stroke_tiles.push(tile);
                                        }
                                    }
                                    let velocity = self
                                        .beat_ui
                                        .step_stroke
                                        .as_ref()
                                        .map_or(saved_velocity, |stroke| {
                                            stroke.preview(row.id, tick, saved_velocity)
                                        });
                                    let paint_playhead = |ui: &egui::Ui, bounds| {
                                        if playhead.is_some_and(|pos| (frame..end).contains(&pos)) {
                                            ui.painter().rect_stroke(
                                                bounds,
                                                2.0,
                                                Stroke::new(1.0, current_step_outline),
                                                egui::StrokeKind::Inside,
                                            );
                                        }
                                    };
                                    if ghost {
                                        let fill = if velocity.is_some() {
                                            ui.visuals().selection.bg_fill
                                        } else {
                                            ui.visuals().widgets.inactive.weak_bg_fill
                                        };
                                        ui.painter().rect_filled(
                                            button_rect,
                                            2.0,
                                            theme::dimmed_repeat_color(ui.ctx(), fill),
                                        );
                                        if velocity_mode && let Some(velocity) = velocity {
                                            paint_step_velocity(
                                                &ui.painter_at(button_rect),
                                                button_rect,
                                                velocity,
                                                theme::dimmed_repeat_color(ui.ctx(), accent),
                                                theme::dimmed_repeat_color(ui.ctx(), velocity_text),
                                            );
                                        }
                                        paint_playhead(ui, button_rect);
                                        #[cfg(test)]
                                        if let Some(clip) = cell_clip {
                                            self.beat_ui.repeated_steps.push((
                                                clip.id,
                                                row.id,
                                                tick,
                                                button_rect,
                                            ));
                                        }
                                        return;
                                    }
                                    let on = velocity.is_some();
                                    let response = beat_step_button(
                                        ui,
                                        button_rect,
                                        on,
                                        Sense::click_and_drag(),
                                    );
                                    if velocity_mode
                                        && can_edit
                                        && cell_clip.is_some()
                                        && response.hovered()
                                        && response.hover_pos().is_some_and(|pos| {
                                            button_rect.contains(pos) && pos.x < button_rect.right()
                                        })
                                    {
                                        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeVertical);
                                    }
                                    let response = if velocity_mode && let Some(velocity) = velocity
                                    {
                                        paint_step_velocity(
                                            &ui.painter_at(response.rect),
                                            response.rect,
                                            velocity,
                                            accent,
                                            velocity_text,
                                        );
                                        response.on_hover_text(format!("Velocity {velocity}"))
                                    } else {
                                        response
                                    };
                                    if focus_step {
                                        response.request_focus();
                                    }
                                    paint_playhead(ui, response.rect);
                                    response.widget_info(|| {
                                        egui::WidgetInfo::selected(
                                            egui::WidgetType::Button,
                                            ui.is_enabled(),
                                            on,
                                            format!("{} step {}", row.name, tick / step_ticks + 1),
                                        )
                                    });
                                    #[cfg(test)]
                                    {
                                        if let Some(clip) = cell_clip {
                                            self.beat_ui
                                                .clip_steps
                                                .insert((clip.id, row.id, tick), response.rect);
                                        }
                                        self.beat_ui.steps.insert((row.id, tick), response.rect);
                                    }
                                    // Pointer clicks are owned by the stroke. Keep keyboard
                                    // and accessibility activation on the button itself.
                                    let keyboard_click = ui.input(|i| {
                                        !i.pointer.button_clicked(egui::PointerButton::Primary)
                                    });
                                    if response.clicked()
                                        && can_edit
                                        && !stroke_started
                                        && keyboard_click
                                        && (!velocity_mode || step.is_none())
                                        && let Some(clip) = cell_clip
                                        && let Some(pattern) = self
                                            .session
                                            .project
                                            .assets
                                            .iter()
                                            .find(|a| a.id == clip.asset_id)
                                            .and_then(|a| a.beat_pattern.as_ref())
                                        && let Ok(next) = pattern.pattern.with_step(
                                            row.id,
                                            tick,
                                            if step.is_some() { None } else { Some(100) },
                                        )
                                    {
                                        changed_pattern = Some((clip.id, next));
                                        if step.is_none() && self.midi_editor.audition_enabled {
                                            audition = Some((row.id, 100));
                                        }
                                    }
                                    if can_edit
                                        && !stroke_started
                                        && let (Some(step), Some(clip)) = (step, cell_clip)
                                    {
                                        let mut menu = menus::ContextMenu::new(&response);
                                        if response.secondary_clicked()
                                            && !response.interact_pointer_pos().is_some_and(|pos| {
                                                button_rect.contains(pos)
                                                    && pos.x < button_rect.right()
                                                    && ui.clip_rect().contains(pos)
                                            })
                                        {
                                            menu = menu.open_memory(None);
                                        }
                                        menu.close_behavior(
                                            egui::PopupCloseBehavior::CloseOnClickOutside,
                                        )
                                        .show(|ui| {
                                            let mut velocity = step.velocity;
                                            ui.label("Velocity");
                                            ui.add(
                                                egui::DragValue::new(&mut velocity).range(1..=127),
                                            );
                                            if velocity != step.velocity
                                                && let Some(pattern) = self
                                                    .session
                                                    .project
                                                    .assets
                                                    .iter()
                                                    .find(|a| a.id == clip.asset_id)
                                                    .and_then(|a| a.beat_pattern.as_ref())
                                                && let Ok(next) = pattern.pattern.with_step(
                                                    row.id,
                                                    tick,
                                                    Some(velocity),
                                                )
                                            {
                                                changed_pattern = Some((clip.id, next));
                                            }
                                        });
                                    }
                                });
                            }
                        });
                    });
                    self.beat_sample_drop_row(ui, row.id, rect);
                    ui.advance_cursor_after_rect(rect);
                }
                // Draw one shared boundary across headers, audition gutter and step grid.
                // Keep it above row fills while retaining full-list reorder geometry.
                for (index, (_, row)) in row_bounds.iter().enumerate() {
                    if row.intersects(ui.clip_rect()) {
                        panels::ControlPanel::row_dividers(
                            ui,
                            *row,
                            index > 0,
                            index + 1 == row_bounds.len(),
                        );
                    }
                }
                self.finish_beat_rows(
                    ui,
                    track.id,
                    &row_bounds,
                    ui.clip_rect(),
                    BeatDragPane::Editor,
                );
                ui.set_min_height(viewport.height() + self.midi_editor.content.vertical_scroll);
            });
        self.midi_editor.content.vertical_scroll = scroll.state.offset.y;
        self.cancel_unavailable_beat_step_stroke(ui);
        if let Some(stroke) = &mut self.beat_ui.step_stroke
            && stroke.trace(ui, &stroke_tiles, stroke_started)
        {
            let stroke = self.beat_ui.step_stroke.take().unwrap();
            if let Some(pattern) = pattern.as_ref() {
                let clip_id = stroke.clip;
                audition = stroke.audition();
                let next = stroke.apply(pattern.clone());
                if next != *pattern {
                    changed_pattern = Some((clip_id, next));
                }
            }
        }
        if self
            .beat_ui
            .step_stroke
            .as_ref()
            .is_some_and(|stroke| stroke.mode == StepEditMode::Velocity)
        {
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeVertical);
        }
        let grid = Rect::from_min_max(
            viewport.min + Vec2::new(TRACK_WIDTH + track_overview::LABEL_WIDTH, 0.0),
            viewport.max,
        );
        if pattern.is_none() {
            ui.painter_at(grid).text(
                grid.min + Vec2::splat(8.0),
                egui::Align2::LEFT_TOP,
                "Select a beat clip to edit its pattern",
                egui::TextStyle::Body.resolve(ui.style()),
                theme::palette(ui.ctx()).secondary,
            );
        }
        if let Some((clip_id, pattern)) = changed_pattern {
            self.editor_select_clip(clip_id, track.id);
            self.edit(Edit::ReplaceBeatPattern { clip_id, pattern });
        }
        if let Some((row, velocity)) = audition {
            self.audition_beat_step(track.id, row, velocity);
        }
        if let Some(row) = direct_audition {
            self.audition_beat_subtrack(track.id, row);
        }
    }
    pub(super) fn beat_instrument_view(&mut self, ui: &mut egui::Ui) {
        let Some(track) = self.track_context() else {
            return;
        };
        self.reconcile_beat(track);
        let Some(snapshot) = self
            .selected_instrument_owner()
            .and_then(|owner| self.session.project.instrument_track(owner))
        else {
            self.beat_ui.group_viewport = None;
            self.empty_instrument_panel(ui, "Select an instrument track");
            return;
        };
        self.beat_ui.group_viewport = Some(ui.max_rect());
        self.instrument_body(ui, snapshot, false);
    }
}
/// Exact audible interval in beats, shared with placeholder geometry.
fn step_length_in_beats(
    resolution: BeatResolution,
    stretch: Option<daw_core::ClipStretch>,
) -> (u128, u128) {
    let (output, input) = stretch.map_or((1, 1), |s| {
        (u128::from(s.output_frames), u128::from(s.source_frames))
    });
    let numerator = u128::from(resolution.step_ticks()) * output;
    let denominator = u128::from(daw_core::MIDI_TICKS_PER_BEAT) * input;
    reduced_fraction(numerator, denominator)
}
fn reduced_fraction(numerator: u128, denominator: u128) -> (u128, u128) {
    let (mut a, mut b) = (numerator, denominator);
    while b != 0 {
        (a, b) = (b, a % b);
    }
    (numerator / a, denominator / a)
}
fn resolution_name_in_meter(
    resolution: BeatResolution,
    stretch: Option<daw_core::ClipStretch>,
    signature: daw_core::TimeSignature,
) -> String {
    let (numerator, denominator) = step_length_in_beats(resolution, stretch);
    let (numerator, denominator) = reduced_fraction(
        numerator * u128::from(signature.denominator),
        denominator * u128::from(signature.numerator) * 4,
    );
    if denominator == 1 {
        return numerator.to_string();
    }
    if numerator <= 999 && denominator <= 999 {
        return format!("{numerator}/{denominator}");
    }
    // Frame-derived stretches can have large exact fractions. Keep captions compact.
    format!("{:.4}", numerator as f64 / denominator as f64)
        .trim_end_matches('0')
        .trim_end_matches('.')
        .to_owned()
}

/// Use the same inset rectangle for hit testing and painting.
fn beat_step_button_rect(cell: Rect) -> Rect {
    cell.shrink2(Vec2::new(
        STEP_INSETS.x.min(cell.width().max(0.0) * 0.25),
        STEP_INSETS.y,
    ))
}

fn beat_step_button(ui: &mut egui::Ui, rect: Rect, selected: bool, sense: Sense) -> egui::Response {
    ui.put(
        rect,
        egui::Button::new("")
            .selected(selected)
            .corner_radius(2)
            .sense(sense),
    )
}

pub(super) fn paint_step_velocity(
    painter: &egui::Painter,
    bounds: Rect,
    velocity: u8,
    accent: Color32,
    text: Color32,
) {
    let track = bounds.shrink(1.0);
    if !track.is_positive() {
        return;
    }
    let level = ((bounds.height() - 4.0) * f32::from(velocity) / 127.0)
        .round()
        .max(1.0)
        .min(track.height());
    let fill = Rect::from_min_max(
        Pos2::new(track.left(), track.bottom() - level),
        track.right_bottom(),
    );
    painter.rect_filled(
        fill,
        egui::CornerRadius {
            sw: 1,
            se: 1,
            ..egui::CornerRadius::ZERO
        },
        accent,
    );
    if track.width() >= 28.0 {
        painter.text(
            track.left_bottom() + Vec2::new(2.0, -1.0),
            egui::Align2::LEFT_BOTTOM,
            velocity.to_string(),
            fonts::semibold(10.0),
            text,
        );
    }
}
