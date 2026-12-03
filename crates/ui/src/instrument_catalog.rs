//! Catalog adapter for the components available within an instrument layer.
use super::*;
use crate::instrument_component_drag::{ComponentDrag, ComponentDragSource};
use crate::instrument_workspace::InstrumentSubview;
use daw_core::{ModulationLaneKind, TrackKind};

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Category {
    Sources,
    Modulators,
    Processors,
}
impl Category {
    const ALL: [Self; 3] = [Self::Sources, Self::Modulators, Self::Processors];

    fn name(self) -> &'static str {
        match self {
            Self::Sources => "Sources",
            Self::Modulators => "Modulators",
            Self::Processors => "Processors",
        }
    }
}

/// Register construction once. Available constructors also define valid catalog drop targets.
#[derive(Clone, Copy)]
pub(super) struct Entry {
    pub type_id: &'static str,
    pub name: &'static str,
    category: Category,
    add_layer: fn(&mut daw_core::InstrumentLayerSettings),
    layer_available: fn(&daw_core::InstrumentLayerSettings) -> bool,
    add_main: Option<fn(&mut daw_core::InstrumentBusSettings)>,
    add_provider: Option<fn(&mut daw_core::InstrumentBusSettings)>,
    source: bool,
    provider_lane: Option<ModulationLaneKind>,
    midi_only: bool,
}
impl Entry {
    const fn layer(
        type_id: &'static str,
        name: &'static str,
        category: Category,
        add: fn(&mut daw_core::InstrumentLayerSettings),
    ) -> Self {
        Self {
            type_id,
            name,
            category,
            add_layer: add,
            layer_available: |_| true,
            add_main: None,
            add_provider: None,
            source: false,
            provider_lane: None,
            midi_only: false,
        }
    }
    const fn source(mut self) -> Self {
        self.source = true;
        self
    }
    const fn available_on(
        mut self,
        predicate: fn(&daw_core::InstrumentLayerSettings) -> bool,
    ) -> Self {
        self.layer_available = predicate;
        self
    }
    const fn midi_only(mut self) -> Self {
        self.midi_only = true;
        self
    }
    const fn with_main(mut self, add: fn(&mut daw_core::InstrumentBusSettings)) -> Self {
        self.add_main = Some(add);
        self
    }
    pub(super) fn supports_main(self) -> bool {
        self.add_main.is_some()
    }
    const fn provider(
        type_id: &'static str,
        name: &'static str,
        lane: ModulationLaneKind,
        add: fn(&mut daw_core::InstrumentBusSettings),
    ) -> Self {
        Self {
            provider_lane: Some(lane),
            add_provider: Some(add),
            ..Self::layer(type_id, name, Category::Modulators, |_| {})
        }
    }
    fn can_add(self, settings: &daw_core::InstrumentSettings, owner: Id) -> bool {
        if owner == settings.lfo_lane.id || owner == settings.envelope_lane.id {
            self.provider_lane == settings.modulation_lane_kind(owner)
        } else if self.provider_lane.is_some() {
            false
        } else if owner == settings.main.id {
            self.supports_main()
        } else {
            settings
                .layers
                .iter()
                .any(|layer| layer.id == owner && (self.layer_available)(layer))
        }
    }
    fn add_to(self, settings: &mut daw_core::InstrumentSettings, owner: Id) {
        if settings.modulation_lane_kind(owner).is_some() {
            if let Some(add) = self.add_provider {
                add(settings.bus_mut(owner).unwrap());
            }
        } else if owner == settings.main.id {
            if let Some(add) = self.add_main {
                add(&mut settings.main);
            }
        } else if let Some(layer) = settings.layers.iter_mut().find(|layer| layer.id == owner) {
            if self.source && !(self.type_id == "daw.oscillator" && !layer.oscillators.is_empty()) {
                layer.clear_sources();
            }
            (self.add_layer)(layer);
        }
    }
}

pub(super) const MACRO_TYPE: &str = "daw.macro";

pub(super) const ENTRIES: [Entry; 9] = [
    Entry::layer("daw.oscillator", "Oscillator", Category::Sources, |l| {
        l.oscillators.push(Default::default())
    })
    .source(),
    Entry::provider(
        "daw.envelope",
        "Envelope",
        ModulationLaneKind::Envelope,
        |bus| add_envelope(&mut bus.envelopes),
    ),
    Entry::provider("daw.lfo", "LFO", ModulationLaneKind::Lfo, |bus| {
        add_lfo(&mut bus.lfos)
    }),
    Entry::layer("daw.amplitude", "Amplitude", Category::Processors, |l| {
        l.amplitude.install(false)
    })
    .available_on(|l| !l.amplitude.present || l.amplitude.contour.is_some()),
    Entry::layer(MACRO_TYPE, "Macro", Category::Modulators, |l| {
        l.macro_module.add()
    })
    .with_main(|main| main.macro_module.add()),
    Entry::layer("daw.sampler", "Sampler", Category::Sources, |l| {
        l.sampler = Some(Default::default())
    })
    .source(),
    Entry::layer("daw.granulizer", "Granulizer", Category::Sources, |l| {
        l.sampler = Some(daw_core::SamplerSettings::granular())
    })
    .source(),
    Entry::layer("daw.noise", "Noise", Category::Sources, |l| {
        l.noise = Some(Default::default());
    })
    .source(),
    Entry::layer(
        "daw.amplitude-envelope",
        "Amplitude Envelope",
        Category::Processors,
        |l| l.amplitude.install(true),
    )
    .available_on(daw_core::InstrumentLayerSettings::can_install_amplitude_envelope)
    .midi_only(),
];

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

fn add_envelope(envelopes: &mut Vec<daw_core::EnvelopeInstance>) {
    if let Some(e) = envelopes.iter_mut().find(|e| !e.present) {
        e.present = true;
    } else {
        envelopes.push(Default::default());
    }
}
fn add_lfo(lfos: &mut Vec<daw_core::LfoInstance>) {
    if let Some(l) = lfos.iter_mut().find(|l| !l.present) {
        l.present = true;
    } else {
        lfos.push(Default::default());
    }
}

pub(super) fn add_components(
    settings: &mut daw_core::InstrumentSettings,
    layer_id: Id,
    types: &[&str],
) {
    add_registered(&ENTRIES, settings, layer_id, types);
}

fn add_registered(
    entries: &[Entry],
    settings: &mut daw_core::InstrumentSettings,
    owner: Id,
    types: &[&str],
) {
    if !can_add_registered(entries, settings, owner, types) {
        return;
    }
    for entry in entries {
        if types.contains(&entry.type_id) && entry.can_add(settings, owner) {
            entry.add_to(settings, owner);
        }
    }
}

/// Check registration metadata only; previewing must never construct units or assign IDs.
pub(super) fn can_add_components(
    settings: &daw_core::InstrumentSettings,
    owner: Id,
    types: &[&str],
    midi: bool,
) -> bool {
    (midi
        || !ENTRIES
            .iter()
            .any(|entry| entry.midi_only && types.contains(&entry.type_id)))
        && can_add_registered(&ENTRIES, settings, owner, types)
}

fn can_add_registered(
    entries: &[Entry],
    settings: &daw_core::InstrumentSettings,
    owner: Id,
    types: &[&str],
) -> bool {
    (!(owner == settings.lfo_lane.id || owner == settings.envelope_lane.id)
        || types.iter().all(|id| {
            entries
                .iter()
                .find(|e| e.type_id == *id)
                .is_some_and(|e| e.can_add(settings, owner))
        }))
        && (owner == settings.main.id
            || (entries
                .iter()
                .filter(|e| e.source && types.contains(&e.type_id))
                .count()
                <= 1
                && entries
                    .iter()
                    .filter(|e| e.source && types.contains(&e.type_id))
                    .all(|e| e.can_add(settings, owner))))
        && entries
            .iter()
            .any(|entry| types.contains(&entry.type_id) && entry.can_add(settings, owner))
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

#[cfg(test)]
mod registration_tests {
    use super::*;
    thread_local! { static CONSTRUCTIONS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) }; }

    #[test]
    fn new_registration_enables_placement_without_a_type_allowlist_or_preview_construction() {
        let entries = [
            Entry::layer("test.future", "Future", Category::Modulators, |layer| {
                CONSTRUCTIONS.with(|n| n.set(n.get() + 1));
                layer.macro_module.add();
            })
            .with_main(|main| {
                CONSTRUCTIONS.with(|n| n.set(n.get() + 1));
                main.macro_module.add();
            }),
        ];
        let mut settings = daw_core::InstrumentSettings::default();
        let layer = settings.layers[0].id;
        let main = settings.main.id;
        let before = settings.clone();
        CONSTRUCTIONS.with(|n| n.set(0));
        for owner in [layer, main] {
            assert!(can_add_registered(
                &entries,
                &settings,
                owner,
                &["test.future"]
            ));
            assert!(!can_add_registered(
                &entries,
                &settings,
                owner,
                &["test.unregistered"]
            ));
        }
        assert!(!can_add_registered(
            &entries,
            &settings,
            Id::nil(),
            &["test.future"]
        ));
        assert_eq!(settings, before);
        assert_eq!(CONSTRUCTIONS.with(|n| n.get()), 0);
        for owner in [layer, main] {
            add_registered(&entries, &mut settings, owner, &["test.future"]);
        }
        assert_eq!(CONSTRUCTIONS.with(|n| n.get()), 2);
        assert!(settings.layers[0].macro_module.present && settings.main.macro_module.present);
        assert!(settings.valid());
        let layer_only = [Entry {
            add_main: None,
            ..entries[0]
        }];
        assert!(!can_add_registered(
            &layer_only,
            &settings,
            main,
            &["test.future"]
        ));
        let before = settings.clone();
        add_registered(&layer_only, &mut settings, main, &["test.future"]);
        assert_eq!(settings, before);
        assert_eq!(CONSTRUCTIONS.with(|n| n.get()), 2);
    }
}
