//! Catalog adapter for the components available within an instrument layer.
use super::*;
use crate::instrument_component_drag::{ComponentDrag, ComponentDragSource};
use crate::instrument_workspace::InstrumentSubview;
use daw_core::{ModulationLaneKind, TrackKind};

use daw_core::instrument_catalog::Category;
pub(super) use daw_core::instrument_catalog::{ENTRIES, add_components, can_add_components};

pub(super) fn catalog() -> catalog::Catalog {
    catalog::Catalog::new(ENTRIES.map(|entry| (entry.type_id, entry.name))).with_folders(
        Category::ALL.map(|category| {
            (
                category.name(),
                ENTRIES
                    .iter()
                    .filter(|entry| entry.category == category)
                    .map(|entry| entry.type_id)
                    .collect(),
            )
        }),
    )
}

#[cfg(test)]
pub(crate) struct Bounds {
    pub toggle: Rect,
    pub subviews: [Rect; InstrumentSubview::PROVIDERS.len()],
    pub all_tab: Rect,
    pub layer_tabs: HashMap<Id, Rect>,
    pub layer_add_tab: Rect,
    pub track_column: Rect,
    pub library: Rect,
    pub header: Rect,
    pub entries: [Rect; ENTRIES.len()],
    pub entries_enabled: [bool; ENTRIES.len()],
    pub folders: [Rect; Category::ALL.len()],
    pub drop_target: Option<Id>,
    pub drop_bounds: Rect,
    pub layer_viewport: Rect,
    pub layer_scroll: f32,
    pub lane_headers: Vec<(String, Rect, Rect)>,
}

#[cfg(test)]
impl Default for Bounds {
    fn default() -> Self {
        Self {
            toggle: Rect::NOTHING,
            subviews: [Rect::NOTHING; InstrumentSubview::PROVIDERS.len()],
            all_tab: Rect::NOTHING,
            layer_tabs: HashMap::new(),
            layer_add_tab: Rect::NOTHING,
            track_column: Rect::NOTHING,
            library: Rect::NOTHING,
            header: Rect::NOTHING,
            entries: [Rect::NOTHING; ENTRIES.len()],
            entries_enabled: [false; ENTRIES.len()],
            folders: [Rect::NOTHING; Category::ALL.len()],
            drop_target: None,
            drop_bounds: Rect::NOTHING,
            layer_viewport: Rect::NOTHING,
            layer_scroll: 0.0,
            lane_headers: Vec::new(),
        }
    }
}

impl DawUi {
    fn instrument_catalog_destinations(
        &self,
        target: Option<(Id, Id)>,
    ) -> [Option<Id>; ENTRIES.len()] {
        let Some((track, owner)) = target else {
            return [None; ENTRIES.len()];
        };
        let Some(instrument) = self.session.project.instrument_settings(track) else {
            return [None; ENTRIES.len()];
        };
        let subview = self.instrument_subview;
        let midi = self
            .session
            .project
            .tracks
            .iter()
            .any(|t| t.id == track && t.kind == TrackKind::Midi);
        ENTRIES.map(|entry| {
            if entry.midi_only && !midi {
                return None;
            }
            let destination = match entry.provider_lane {
                Some(kind) if subview.combined_modulation() => match kind {
                    ModulationLaneKind::Lfo => instrument.lfo_lane.id,
                    ModulationLaneKind::Envelope => instrument.envelope_lane.id,
                },
                Some(_)
                    if matches!(
                        subview,
                        InstrumentSubview::Lfos | InstrumentSubview::Envelopes
                    ) =>
                {
                    owner
                }
                None if entry.category == Category::Modulators
                    && entry.supports_main()
                    && subview.shows(daw_core::InstrumentComponent::Macros) =>
                {
                    if instrument.modulation_lane_kind(owner).is_some() {
                        instrument.main.id
                    } else {
                        owner
                    }
                }
                None if !subview.shows(daw_core::InstrumentComponent::Macros)
                    && !subview.is_modulation()
                    && entry.category != Category::Modulators =>
                {
                    owner
                }
                _ => return None,
            };
            entry
                .can_add(instrument, destination)
                .then_some(destination)
        })
    }

    pub(super) fn instrument_catalog_panel(
        &mut self,
        ui: &mut egui::Ui,
        panel: &panels::ControlPanel,
        bounds: Rect,
        allowed: bool,
    ) {
        let subview = self.instrument_subview;
        let target = self.instrument_catalog_target();
        let destinations = self.instrument_catalog_destinations(target);
        self.instrument_catalog.disable_entries(
            ENTRIES
                .iter()
                .zip(destinations)
                .filter_map(|(entry, destination)| destination.is_none().then_some(entry.type_id)),
        );
        let enabled = allowed && !self.effect_drag_active();
        let pointer_enabled = enabled && !self.component_drag_active();
        self.instrument_catalog.enable_external(
            subview != InstrumentSubview::All
                && !subview.is_modulation()
                && target.is_some_and(|(track, owner)| {
                    self.session
                        .project
                        .instrument_settings(track)
                        .is_some_and(|i| i.layers.iter().any(|l| l.id == owner))
                }),
        );
        let output = self.instrument_catalog.show_with_header(
            ui,
            panel,
            bounds,
            ("Instrument components", "components"),
            catalog::Interaction {
                rows_enabled: pointer_enabled,
                keep_brightness: self.effects_keep_brightness(ui.ctx()),
                keyboard_enabled: enabled
                    && self.component_drag.is_none()
                    && !ui.input(|input| input.pointer.primary_down()),
                clear_on_empty: pointer_enabled && !self.has_library_drag(),
                empty_enabled: allowed,
            },
            |_| egui::Rect::NOTHING,
        );
        if let Some(identity) = output.external_add.clone() {
            self.add_external_plugin(identity);
        }
        if enabled
            && self.effects_drag.is_none()
            && self.component_drag.is_none()
            && let Some((track, _)) = target
        {
            for (index, response) in &output.rows {
                if let Some(start) = self.instrument_catalog.start_drag(ui, response, *index)
                    && let Some(instrument) = self.session.project.instrument_snapshot(track)
                {
                    self.component_drag = Some(ComponentDrag {
                        project: self.session.project.project_id,
                        track,
                        instrument,
                        source: ComponentDragSource::Catalog {
                            types: start.types,
                            index: start.index,
                        },
                        origin: start.origin,
                        focus: start.focus,
                        active: false,
                    });
                    break;
                }
            }
        }
        #[cfg(test)]
        {
            self.instrument_catalog_bounds.library = bounds;
            self.instrument_catalog_bounds.header = output.header;
            self.instrument_catalog_bounds.entries = [Rect::NOTHING; ENTRIES.len()];
            self.instrument_catalog_bounds.entries_enabled = [false; ENTRIES.len()];
            for (index, response) in &output.rows {
                self.instrument_catalog_bounds.entries[*index] = response.rect;
                self.instrument_catalog_bounds.entries_enabled[*index] = response.enabled();
            }
            for (index, response) in &output.folders {
                if let Some(bounds) = self.instrument_catalog_bounds.folders.get_mut(*index) {
                    *bounds = response.rect;
                }
            }
        }
        #[cfg(not(test))]
        {
            let _ = output.header;
        }
        if enabled
            && output.external_add.is_none()
            && (output.add_selected || output.double_clicked.is_some())
            && let Some((track_id, layer_id)) = target
        {
            let mut settings = self.session.project.instrument_snapshot(track_id).unwrap();
            let original = settings.clone();
            let types: Vec<_> = self.instrument_catalog.selected_types();
            if subview.is_modulation() {
                for (entry, destination) in ENTRIES.iter().zip(destinations) {
                    if let Some(owner) = destination
                        && types.contains(&entry.type_id)
                    {
                        entry.add_to(&mut settings, owner);
                    }
                }
            } else {
                add_components(&mut settings, layer_id, &types);
            }
            if settings != original {
                self.edit(Edit::SetInstrument {
                    track_id,
                    instrument: Some(settings),
                });
            }
        }
    }

    pub(super) fn instrument_catalog_target(&self) -> Option<(Id, Id)> {
        let track = self.selected_instrument_owner()?;
        let instrument = self.session.project.instrument_settings(track)?;
        let subview = self.instrument_subview;
        if subview.shows(daw_core::InstrumentComponent::Macros) {
            let owner = self.instrument_ui.selected_layer.filter(|owner| {
                self.instrument_ui.track == Some(track)
                    && (instrument.bus(*owner).is_some()
                        || instrument.layers.iter().any(|layer| {
                            layer.id == *owner
                                && (subview != InstrumentSubview::All || layer.macro_module.present)
                        }))
            });
            return Some((track, owner.unwrap_or(instrument.main.id)));
        }
        match subview {
            InstrumentSubview::Effects => return None,
            InstrumentSubview::Lfos => return Some((track, instrument.lfo_lane.id)),
            InstrumentSubview::Envelopes => return Some((track, instrument.envelope_lane.id)),
            InstrumentSubview::Layer => {
                return self
                    .visible_instrument_layer(instrument)
                    .map(|layer| (track, layer));
            }
            _ => {}
        }
        let layer = instrument
            .layers
            .iter()
            .find(|layer| {
                self.instrument_ui.track == Some(track)
                    && Some(layer.id) == self.instrument_ui.selected_layer
            })
            .or_else(|| instrument.layers.first())?;
        Some((track, layer.id))
    }
}
