//! Shared instrument component registration and placement rules.
use crate::{Id, ModulationLaneKind};

#[derive(Clone, Copy, PartialEq)]
pub enum Category {
    Sources,
    Modulators,
    Processors,
}
impl Category {
    pub const ALL: [Self; 3] = [Self::Sources, Self::Modulators, Self::Processors];

    pub fn name(self) -> &'static str {
        match self {
            Self::Sources => "Sources",
            Self::Modulators => "Modulators",
            Self::Processors => "Processors",
        }
    }
}

/// Register construction once. Available constructors also define valid catalog drop targets.
#[derive(Clone, Copy)]
pub struct Entry {
    pub type_id: &'static str,
    pub name: &'static str,
    pub category: Category,
    add_layer: fn(&mut crate::InstrumentLayerSettings),
    layer_available: fn(&crate::InstrumentLayerSettings) -> bool,
    add_main: Option<fn(&mut crate::InstrumentBusSettings)>,
    add_provider: Option<fn(&mut crate::InstrumentBusSettings)>,
    source: bool,
    pub provider_lane: Option<ModulationLaneKind>,
    pub midi_only: bool,
}
impl Entry {
    const fn layer(
        type_id: &'static str,
        name: &'static str,
        category: Category,
        add: fn(&mut crate::InstrumentLayerSettings),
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
        predicate: fn(&crate::InstrumentLayerSettings) -> bool,
    ) -> Self {
        self.layer_available = predicate;
        self
    }
    const fn midi_only(mut self) -> Self {
        self.midi_only = true;
        self
    }
    const fn with_main(mut self, add: fn(&mut crate::InstrumentBusSettings)) -> Self {
        self.add_main = Some(add);
        self
    }
    pub fn supports_main(self) -> bool {
        self.add_main.is_some()
    }
    const fn provider(
        type_id: &'static str,
        name: &'static str,
        lane: ModulationLaneKind,
        add: fn(&mut crate::InstrumentBusSettings),
    ) -> Self {
        Self {
            provider_lane: Some(lane),
            add_provider: Some(add),
            ..Self::layer(type_id, name, Category::Modulators, |_| {})
        }
    }
    pub fn can_add(self, settings: &crate::InstrumentSettings, owner: Id) -> bool {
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
    pub fn add_to(self, settings: &mut crate::InstrumentSettings, owner: Id) {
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

pub const MACRO_TYPE: &str = "daw.macro";

pub const ENTRIES: [Entry; 9] = [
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
        l.sampler = Some(crate::SamplerSettings::granular())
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
    .available_on(crate::InstrumentLayerSettings::can_install_amplitude_envelope)
    .midi_only(),
];

fn add_envelope(envelopes: &mut Vec<crate::EnvelopeInstance>) {
    if let Some(e) = envelopes.iter_mut().find(|e| !e.present) {
        e.present = true;
    } else {
        envelopes.push(Default::default());
    }
}
fn add_lfo(lfos: &mut Vec<crate::LfoInstance>) {
    if let Some(l) = lfos.iter_mut().find(|l| !l.present) {
        l.present = true;
    } else {
        lfos.push(Default::default());
    }
}

pub fn add_components(settings: &mut crate::InstrumentSettings, layer_id: Id, types: &[&str]) {
    add_registered(&ENTRIES, settings, layer_id, types);
}

/// Replace an installed source using the registered Sources menu.
pub fn replace_layer_source(layer: &mut crate::InstrumentLayerSettings, type_id: &str) -> bool {
    let Some(entry) = ENTRIES
        .iter()
        .find(|entry| entry.source && entry.type_id == type_id)
    else {
        return false;
    };
    let current = if !layer.oscillators.is_empty() {
        "daw.oscillator"
    } else if let Some(sampler) = &layer.sampler {
        if sampler.granulizer.is_some() {
            "daw.granulizer"
        } else {
            "daw.sampler"
        }
    } else if layer.noise.is_some() {
        "daw.noise"
    } else if layer.hosted.is_some() {
        "hosted"
    } else {
        return false;
    };
    if current == type_id {
        return false;
    }
    if let Some(sampler) = &mut layer.sampler
        && matches!(type_id, "daw.sampler" | "daw.granulizer")
    {
        let granular = type_id == "daw.granulizer";
        sampler.granulizer = granular.then(crate::GranulizerSettings::default);
        sampler.version = if granular { 2 } else { 1 };
        sampler
            .modulations
            .retain(|route| route.parameter == crate::ModulationParameter::SamplerGain);
        sampler.mode = crate::SamplerMode::Off;
        sampler.trigger = if granular {
            crate::SamplerTrigger::Gate
        } else {
            crate::SamplerTrigger::OneShot
        };
    } else {
        layer.clear_sources();
        (entry.add_layer)(layer);
    }
    true
}

fn add_registered(
    entries: &[Entry],
    settings: &mut crate::InstrumentSettings,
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
pub fn can_add_components(
    settings: &crate::InstrumentSettings,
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
    settings: &crate::InstrumentSettings,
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
        let mut settings = crate::InstrumentSettings::default();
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
