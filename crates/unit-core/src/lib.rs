//! Portable contracts and saved settings shared by built-in audio units and their hosts.
mod plugin_meter;
pub use plugin_meter::PluginMeterPrefix;

mod level_history;
pub use level_history::{
    LEVEL_HISTORY_BINS, LEVEL_HISTORY_SECONDS, LevelHistory, LevelHistoryReading,
    LevelHistoryWriter,
};
mod spectrum;
pub use spectrum::{
    FrequencyResponse, SPECTRUM_BASS_READY, SPECTRUM_BINS, SPECTRUM_UPPER_READY, SpectrumCache,
    SpectrumMeter, SpectrumReading, spectrum_frequency,
};
mod multiband_compressor;
pub use multiband_compressor::*;
mod plate_reverb;
pub use plate_reverb::*;
mod ambient_reverb;
mod shimmer_reverb;
pub use ambient_reverb::*;
pub use shimmer_reverb::*;
pub mod gain;
mod loudness;
pub mod memory;
pub use loudness::*;
mod meter;
pub use meter::{
    BandAudition, BandMeter, LEVEL_METER_RELEASE_SECONDS, LevelMonitor, MeterStorage, PeakHold,
    PeakMeter, UnitMeter,
};
mod note_name;
pub use note_name::{natural_note, note_name};
mod audio_range;
pub use audio_range::{ClipLoop, ClipStretch};
mod granulizer;
pub use granulizer::{GrainWindow, GranulizerSettings};
mod noise;
pub use noise::{NoiseSettings, NoiseType};
mod sampler;
pub use sampler::{SamplerInput, SamplerMode, SamplerSettings, SamplerTrigger};
mod instrument_bus;
pub use instrument_bus::InstrumentBusSettings;
mod instrument_components;
mod instrument_copy;
mod modulation_lanes;
pub use instrument_components::InstrumentComponent;
pub use modulation_lanes::ModulationLaneKind;
mod macro_control;
pub use macro_control::*;
mod lfo;
pub use lfo::*;
use serde::{Deserialize, Serialize};
mod auto_filter;
mod filter;
pub use filter::{FILTER_STATE_VERSION, FILTER_TYPE_ID, FilterSettings};
mod modulation;
pub mod ramps;
pub use modulation::*;
mod audio_sidechain;
pub use audio_sidechain::*;
mod exciter;
pub use exciter::*;
mod saturator;
pub use saturator::*;
mod bitcrusher;
mod chorus;
pub use chorus::*;
mod compressor;
pub use bitcrusher::{BITCRUSHER_STATE_VERSION, BITCRUSHER_TYPE_ID, BitcrusherSettings};
mod transient_shaper;
pub use transient_shaper::*;
mod stereo_spread;
pub use stereo_spread::{STEREO_SPREAD_STATE_VERSION, STEREO_SPREAD_TYPE_ID, StereoSpreadSettings};
mod direction_mixer;
pub use direction_mixer::{
    DIRECTION_MIXER_STATE_VERSION, DIRECTION_MIXER_TYPE_ID, DirectionMixerInput,
    DirectionMixerSettings,
};
mod limiter;
pub use limiter::{
    LIMITER_STATE_VERSION, LIMITER_TYPE_ID, LimiterMode, LimiterRouting, LimiterSettings,
};
mod ott;
pub use auto_filter::{
    AUTO_FILTER_STATE_VERSION, AUTO_FILTER_TYPE_ID, AutoFilterSettings, FilterShape, LfoRateMode,
    LfoWave, NoteRate,
};
pub use compressor::{
    COMPRESSOR_STATE_VERSION, COMPRESSOR_TYPE_ID, CompressorDetection, CompressorSettings,
    DynamicsDirection, EXPANDER_TYPE_ID, compressor_gain_reduction_db,
    compressor_shaped_gain_reduction_db,
};
pub use ott::{OTT_STATE_VERSION, OTT_TYPE_ID, OttBandSettings, OttSettings};
mod drive_v2;
pub use drive_v2::{
    DRIVE_V2_STATE_VERSION, DRIVE_V2_TYPE_ID, DriveV2Clip, DriveV2ColorShape, DriveV2Settings,
};
mod drive;
pub use drive::{
    DRIVE_MAX_FREQUENCY_HZ, DRIVE_MAX_VOLUME_DB, DRIVE_MIN_FREQUENCY_HZ, DRIVE_STATE_VERSION,
    DRIVE_TYPE_ID, DriveColorShape, DriveSettings,
};
mod effects;
mod hosted;
mod hosted_settings;
pub use effects::{
    EQ_STATE_VERSION, EQ_TYPE_ID, EffectInstance, EffectSettings, EqBandSettings, EqSettings,
};
pub use hosted::*;
pub use hosted_settings::*;
mod envelope;
pub use envelope::{
    CurveShape, EnvelopeSettings, EnvelopeStageSettings, EnvelopeTiming, MAX_ENVELOPE_TIME_MS,
};

pub const OSCILLATOR_TYPE_ID: &str = "daw.oscillator";
pub const UNIT_STATE_VERSION: u32 = 1;
/// Finite saved dB value whose f32 amplitude is exactly zero.
pub use daw_dsp_support::gain::SILENT_GAIN_DB;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Waveform {
    #[default]
    Sine,
    Saw,
    Square,
    Triangle,
    WhiteNoise,
    PinkNoise,
    BrownNoise,
}
impl Waveform {
    pub const ALL: [Self; 7] = [
        Self::Sine,
        Self::Saw,
        Self::Square,
        Self::Triangle,
        Self::WhiteNoise,
        Self::PinkNoise,
        Self::BrownNoise,
    ];

    pub fn noise_type(self) -> Option<NoiseType> {
        match self {
            Self::WhiteNoise => Some(NoiseType::White),
            Self::PinkNoise => Some(NoiseType::Pink),
            Self::BrownNoise => Some(NoiseType::Brown),
            Self::Sine | Self::Saw | Self::Square | Self::Triangle => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Sine => "Sine",
            Self::Saw => "Saw",
            Self::Square => "Square",
            Self::Triangle => "Triangle",
            Self::WhiteNoise => "White noise",
            Self::PinkNoise => "Pink noise",
            Self::BrownNoise => "Brown noise",
        }
    }
}

mod oscillator;
pub use oscillator::{
    MAX_OSCILLATOR_GLIDE_TIME_MS, OscillatorGlide, OscillatorSettings, OscillatorUnison,
};

pub const INSTRUMENT_STATE_VERSION: u32 = 7;
const AMPLITUDE_ENVELOPE_INSTRUMENT_VERSION: u32 = 6;

/// A parallel layer with per-voice sources and a shared stereo effect bus.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct InstrumentLayerSettings {
    /// Serial stereo bus processors after per-voice Amplitude, before layer mixing.
    pub effects: Vec<EffectInstance>,
    pub id: uuid::Uuid,
    pub name: String,
    /// Presentation only; missing entries follow the canonical component inventory.
    pub component_order: Vec<InstrumentComponent>,
    /// Saved compact presentation; does not change unit or audio settings.
    pub collapsed: bool,
    pub muted: bool,
    pub soloed: bool,
    pub gain_db: f32,
    pub pan: f32,
    pub oscillators: Vec<OscillatorSettings>,
    pub sampler: Option<SamplerSettings>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub noise: Option<NoiseSettings>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hosted: Option<HostedSource>,
    /// Unit enable states retain individual source switches and envelope settings.
    pub oscillator_enabled: bool,
    /// Gain after summing oscillator sources, before per-note Amplitude.
    pub oscillator_level_db: f32,
    /// Common transpose for all oscillator sources, in semitones.
    pub oscillator_pitch_semitones: f32,
    pub oscillator_cents: f32,
    pub oscillator_glide: OscillatorGlide,
    pub oscillator_collapsed: bool,
    pub oscillator_modulation_open: bool,
    pub oscillator_modulations: Vec<Modulation>,
    pub envelopes: Vec<EnvelopeInstance>,
    pub lfos: Vec<LfoInstance>,
    pub macro_module: MacroModuleSettings,
    pub amplitude: AmplitudeSettings,
}
impl Default for InstrumentLayerSettings {
    fn default() -> Self {
        Self {
            effects: Vec::new(),
            id: uuid::Uuid::new_v4(),
            name: "Layer 1".into(),
            component_order: Vec::new(),
            collapsed: false,
            muted: false,
            soloed: false,
            gain_db: 0.0,
            pan: 0.0,
            oscillators: Vec::new(),
            sampler: None,
            noise: None,
            hosted: None,
            oscillator_enabled: true,
            oscillator_level_db: 0.0,
            oscillator_pitch_semitones: 0.0,
            oscillator_cents: 0.0,
            oscillator_glide: OscillatorGlide::default(),
            oscillator_collapsed: false,
            oscillator_modulation_open: false,
            oscillator_modulations: Vec::new(),
            envelopes: (1..=2)
                .map(|id| EnvelopeInstance {
                    id: uuid::Uuid::from_u128(id),
                    present: false,
                    ..Default::default()
                })
                .collect(),
            lfos: Vec::new(),
            macro_module: MacroModuleSettings::default(),
            amplitude: AmplitudeSettings::default(),
        }
    }
}
impl InstrumentLayerSettings {
    pub fn can_install_amplitude_envelope(&self) -> bool {
        self.hosted.is_none() && (!self.amplitude.present || self.amplitude.contour.is_none())
    }

    pub fn valid(&self) -> bool {
        !self.id.is_nil()
            && !self.name.trim().is_empty()
            && self.gain_db.is_finite()
            && 10.0_f32.powf(self.gain_db / 20.0).is_finite()
            && (-1.0..=1.0).contains(&self.pan)
            && self.sampler.as_ref().is_none_or(|s| {
                s.valid()
                    && self.oscillators.is_empty()
                    && self.noise.is_none()
                    && self.hosted.is_none()
            })
            && self.noise.as_ref().is_none_or(|n| {
                n.valid()
                    && self.oscillators.is_empty()
                    && self.sampler.is_none()
                    && self.hosted.is_none()
            })
            && self.hosted.as_ref().is_none_or(|h| {
                h.valid()
                    && self.oscillators.is_empty()
                    && self.sampler.is_none()
                    && self.noise.is_none()
                    && (!self.amplitude.present || self.amplitude.contour.is_none())
            })
            && self.oscillator_glide.valid()
            && self.oscillator_cents.is_finite()
            && (-100.0..=100.0).contains(&self.oscillator_cents)
            && self.oscillator_pitch_semitones.is_finite()
            && (-48.0..=48.0).contains(&self.oscillator_pitch_semitones)
            && self.oscillator_level_db.is_finite()
            && (SILENT_GAIN_DB..=12.0).contains(&self.oscillator_level_db)
            && self.oscillators.iter().all(OscillatorSettings::valid)
            && self.effects.iter().all(|e| e.unit.valid())
            && self.amplitude.valid()
            && self.macro_module.valid()
            && self.valid_component_order()
            && ModulationDestinationSettings::valid_modulations(self)
            && {
                let mut ids = std::collections::HashSet::new();
                self.oscillators.iter().all(|s| ids.insert(s.id))
            }
            && {
                let mut ids = std::collections::HashSet::new();
                self.envelopes
                    .iter()
                    .all(|e| !e.id.is_nil() && ids.insert(e.id) && e.valid())
                    && self.lfos.iter().all(|l| ids.insert(l.id) && l.valid())
                    && self.macro_module.controls.iter().all(|c| ids.insert(c.id))
            }
    }
    /// Remove only this destination and its connections; surviving IDs never change.
    pub fn remove_oscillator(&mut self, id: uuid::Uuid) -> Option<OscillatorSettings> {
        let index = self.oscillators.iter().position(|s| s.id == id)?;
        let removed = self.oscillators.remove(index);
        self.oscillator_modulations.retain(|r| r.target != Some(id));
        Some(removed)
    }
    /// Compatibility constructor: the former amplitude envelope becomes an explicit connection.
    pub fn install_amplitude_envelope(&mut self) {
        if self.envelopes.is_empty() {
            self.envelopes.push(EnvelopeInstance::default());
        }
        let e = &mut self.envelopes[0];
        e.present = true;
        self.amplitude.present = true;
        if self.amplitude.modulations.is_empty() {
            let mut route = Modulation::new(ModulationParameter::Amplitude);
            route.id = uuid::Uuid::from_u128(1);
            route.source = Some(ModulationSourceId {
                layer: self.id,
                unit: e.id,
            });
            if e.enabled && e.mode == EnvelopeMode::PerNote {
                route.amount = self.amplitude.level;
                self.amplitude.level = 0.0;
            } else {
                route.amount = 1.0;
            }
            self.amplitude.modulations.push(route);
        }
    }
}

// Missing names in existing version-2 instruments follow their original row positions.
#[derive(Deserialize)]
struct SavedLayer {
    #[serde(default)]
    hosted: Option<HostedSource>,
    #[serde(default)]
    effects: Vec<EffectInstance>,
    id: uuid::Uuid,
    #[serde(default, deserialize_with = "saved_layer_name")]
    name: Option<String>,
    #[serde(default)]
    component_order: Vec<InstrumentComponent>,
    #[serde(default)]
    collapsed: bool,
    #[serde(default)]
    muted: bool,
    #[serde(default)]
    soloed: bool,
    #[serde(default)]
    gain_db: f32,
    #[serde(default)]
    pan: f32,
    #[serde(deserialize_with = "oscillator::saved_oscillators")]
    oscillators: (Vec<OscillatorSettings>, OscillatorGlide),
    #[serde(default)]
    sampler: Option<SamplerSettings>,
    #[serde(default)]
    noise: Option<NoiseSettings>,
    #[serde(default = "default_unit_enabled")]
    oscillator_enabled: bool,
    #[serde(default)]
    oscillator_level_db: f32,
    #[serde(default)]
    oscillator_pitch_semitones: f32,
    #[serde(default)]
    oscillator_cents: f32,
    #[serde(default)]
    oscillator_glide: Option<OscillatorGlide>,
    #[serde(default = "default_unit_enabled")]
    envelope_enabled: bool,
    #[serde(default)]
    oscillator_collapsed: bool,
    #[serde(default)]
    oscillator_modulation_open: bool,
    #[serde(default)]
    oscillator_modulations: Vec<Modulation>,
    #[serde(default)]
    envelope_collapsed: bool,
    #[serde(default)]
    has_envelope: bool,
    #[serde(default)]
    envelope: EnvelopeSettings,
    #[serde(default)]
    has_filter_envelope: bool,
    #[serde(default)]
    filter_envelope: EnvelopeSettings,
    #[serde(default = "default_unit_enabled")]
    filter_envelope_enabled: bool,
    #[serde(default)]
    filter_envelope_collapsed: bool,
    #[serde(default, deserialize_with = "saved_envelopes")]
    envelopes: Option<Vec<EnvelopeInstance>>,
    #[serde(default)]
    lfos: Vec<LfoInstance>,
    #[serde(default)]
    macro_module: MacroModuleSettings,
    #[serde(default, deserialize_with = "saved_amplitude")]
    amplitude: Option<modulation::SavedAmplitude>,
}
fn saved_envelopes<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<Option<Vec<EnvelopeInstance>>, D::Error> {
    Vec::deserialize(d).map(Some)
}
fn saved_amplitude<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<Option<modulation::SavedAmplitude>, D::Error> {
    modulation::SavedAmplitude::deserialize(d).map(Some)
}
fn saved_layer_name<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<String>, D::Error> {
    String::deserialize(d).map(Some)
}
fn default_unit_enabled() -> bool {
    true
}
impl SavedLayer {
    fn into_settings<E: serde::de::Error>(
        self,
        index: usize,
        envelope_lane: Option<&InstrumentBusSettings>,
    ) -> Result<InstrumentLayerSettings, E> {
        let legacy = self.envelopes.is_none();
        let (amplitude, unboosted_legacy) = self
            .amplitude
            .map(modulation::SavedAmplitude::decode)
            .transpose()?
            .unwrap_or_default();
        let mut layer = InstrumentLayerSettings {
            hosted: self.hosted,
            effects: self.effects,
            id: self.id,
            name: self.name.unwrap_or_else(|| format!("Layer {}", index + 1)),
            component_order: self.component_order,
            collapsed: self.collapsed,
            muted: self.muted,
            soloed: self.soloed,
            gain_db: self.gain_db,
            pan: self.pan,
            oscillators: self.oscillators.0,
            sampler: self.sampler,
            noise: self.noise,
            oscillator_enabled: self.oscillator_enabled,
            oscillator_level_db: self.oscillator_level_db,
            oscillator_pitch_semitones: self.oscillator_pitch_semitones,
            oscillator_cents: self.oscillator_cents,
            oscillator_glide: self.oscillator_glide.unwrap_or(self.oscillators.1),
            oscillator_collapsed: self.oscillator_collapsed,
            oscillator_modulation_open: self.oscillator_modulation_open,
            oscillator_modulations: self.oscillator_modulations,
            envelopes: self.envelopes.unwrap_or_else(|| {
                vec![
                    EnvelopeInstance {
                        id: uuid::Uuid::from_u128(1),
                        present: self.has_envelope,
                        enabled: self.envelope_enabled,
                        collapsed: self.envelope_collapsed,
                        settings: self.envelope,
                        ..Default::default()
                    },
                    EnvelopeInstance {
                        id: uuid::Uuid::from_u128(2),
                        present: self.has_filter_envelope,
                        enabled: self.filter_envelope_enabled,
                        collapsed: self.filter_envelope_collapsed,
                        settings: self.filter_envelope,
                        ..Default::default()
                    },
                ]
            }),
            lfos: self.lfos,
            macro_module: self.macro_module,
            amplitude,
        };
        if unboosted_legacy && layer.amplitude.contour.is_none() {
            layer.migrate_legacy_amplitude_routes(envelope_lane);
        }
        if legacy && self.has_envelope && layer.amplitude.contour.is_none() {
            layer.install_amplitude_envelope();
        }
        Ok(layer)
    }
}
impl<'de> Deserialize<'de> for InstrumentLayerSettings {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        SavedLayer::deserialize(d)?.into_settings(0, None)
    }
}

impl InstrumentLayerSettings {
    fn migrate_legacy_amplitude_routes(&mut self, envelope_lane: Option<&InstrumentBusSettings>) {
        let mut sum = 0.0;
        for route in &self.amplitude.modulations {
            if route.amount == 0.0 {
                continue;
            }
            let envelopes = route.source.and_then(|source| {
                if source.layer == self.id {
                    Some((&self.envelopes, source.unit))
                } else {
                    envelope_lane
                        .filter(|lane| lane.id == source.layer)
                        .map(|lane| (&lane.envelopes, source.unit))
                }
            });
            if !route.enabled
                || route.amount < 0.0
                || !envelopes.is_some_and(|(envelopes, id)| {
                    envelopes.iter().any(|envelope| {
                        envelope.id == id
                            && envelope.present
                            && envelope.enabled
                            && envelope.mode == EnvelopeMode::PerNote
                    })
                })
            {
                return;
            }
            sum += route.amount;
        }
        if sum <= 1.0 {
            let level = self.amplitude.level;
            for route in &mut self.amplitude.modulations {
                route.amount *= level;
            }
            self.amplitude.level = level * (1.0 - sum);
        }
    }
}

/// One track instrument, with parallel layers feeding one output bus.
#[derive(Clone, Debug, PartialEq)]
pub struct InstrumentSettings {
    pub version: u32,
    pub layers: Vec<InstrumentLayerSettings>,
    pub main: InstrumentBusSettings,
    /// Fixed control lanes are boxed to keep project edit payloads bounded.
    pub lfo_lane: Box<InstrumentBusSettings>,
    pub envelope_lane: Box<InstrumentBusSettings>,
}
impl Serialize for InstrumentSettings {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        #[derive(Serialize)]
        struct Saved<'a> {
            version: u32,
            layers: &'a [InstrumentLayerSettings],
            main: &'a InstrumentBusSettings,
            lfo_lane: &'a InstrumentBusSettings,
            envelope_lane: &'a InstrumentBusSettings,
        }
        Saved {
            version: self.version,
            layers: &self.layers,
            main: &self.main,
            lfo_lane: &self.lfo_lane,
            envelope_lane: &self.envelope_lane,
        }
        .serialize(serializer)
    }
}
/// Compatibility name for callers of the original oscillator-only instrument API.
pub type OscillatorInstrumentSettings = InstrumentSettings;
impl Default for InstrumentSettings {
    fn default() -> Self {
        Self {
            version: INSTRUMENT_STATE_VERSION,
            layers: vec![InstrumentLayerSettings::default()],
            main: InstrumentBusSettings::default(),
            lfo_lane: Box::default(),
            envelope_lane: Box::default(),
        }
    }
}
impl From<OscillatorSettings> for InstrumentSettings {
    fn from(oscillator: OscillatorSettings) -> Self {
        let mut instrument = Self::default();
        let layer = &mut instrument.layers[0];
        layer.oscillators.push(oscillator);
        layer.install_amplitude_envelope();
        instrument
    }
}
impl InstrumentSettings {
    /// Expose a private contour in the instrument-wide Envelope lane.
    pub fn split_amplitude_envelope(&mut self, layer_id: uuid::Uuid) -> bool {
        let Some(layer) = self.layers.iter_mut().find(|layer| layer.id == layer_id) else {
            return false;
        };
        let amplitude = &mut layer.amplitude;
        if !amplitude.present {
            return false;
        }
        let Some(settings) = amplitude.contour.take() else {
            return false;
        };
        let envelope = EnvelopeInstance {
            settings,
            modulations: std::mem::take(&mut amplitude.modulations),
            modulation_open: amplitude.modulation_open,
            ..Default::default()
        };
        let mut route = Modulation::new(ModulationParameter::Amplitude);
        route.source = Some(ModulationSourceId {
            layer: self.envelope_lane.id,
            unit: envelope.id,
        });
        route.amount = 1.0;
        amplitude.level = 0.0;
        amplitude.modulations.push(route);
        self.envelope_lane.envelopes.push(envelope);
        true
    }

    /// All installed or retained providers, independent of their concrete DSP type.
    pub fn modulation_sources(&self) -> impl Iterator<Item = ModulationSourceInfo<'_>> {
        self.layers
            .iter()
            .flat_map(|layer| {
                layer
                    .envelopes
                    .iter()
                    .enumerate()
                    .map(|(index, provider)| {
                        provider.modulation_source(layer.id, &layer.name, index)
                    })
                    .chain(layer.lfos.iter().enumerate().map(|(index, provider)| {
                        provider.modulation_source(layer.id, &layer.name, index)
                    }))
                    .chain(layer.macro_module.sources(layer.id, &layer.name))
            })
            .chain(self.main.modulation_sources())
            .chain(
                self.lfo_lane
                    .lfos
                    .iter()
                    .enumerate()
                    .map(|(i, f)| f.modulation_source(self.lfo_lane.id, "LFO", i)),
            )
            .chain(
                self.envelope_lane
                    .envelopes
                    .iter()
                    .enumerate()
                    .map(|(i, e)| e.modulation_source(self.envelope_lane.id, "Envelope", i)),
            )
    }
    pub fn modulation_source(&self, id: ModulationSourceId) -> Option<ModulationSourceInfo<'_>> {
        self.modulation_sources().find(|source| source.id == id)
    }
    pub fn lfo_destinations(&self) -> impl Iterator<Item = (ModulationSourceId, &LfoInstance)> {
        self.layers
            .iter()
            .flat_map(|l| {
                l.lfos.iter().map(move |f| {
                    (
                        ModulationSourceId {
                            layer: l.id,
                            unit: f.id,
                        },
                        f,
                    )
                })
            })
            .chain(self.buses().flat_map(|bus| {
                bus.lfos.iter().map(move |f| {
                    (
                        ModulationSourceId {
                            layer: bus.id,
                            unit: f.id,
                        },
                        f,
                    )
                })
            }))
    }
    pub fn macro_modules(&self) -> impl Iterator<Item = (uuid::Uuid, &MacroModuleSettings)> {
        self.layers
            .iter()
            .map(|l| (l.id, &l.macro_module))
            .chain(std::iter::once((self.main.id, &self.main.macro_module)))
    }
    pub fn envelope_destinations(
        &self,
    ) -> impl Iterator<Item = (ModulationSourceId, &EnvelopeInstance)> {
        self.layers
            .iter()
            .flat_map(|l| {
                l.envelopes.iter().map(move |e| {
                    (
                        ModulationSourceId {
                            layer: l.id,
                            unit: e.id,
                        },
                        e,
                    )
                })
            })
            .chain(self.buses().flat_map(|bus| {
                bus.envelopes.iter().map(move |e| {
                    (
                        ModulationSourceId {
                            layer: bus.id,
                            unit: e.id,
                        },
                        e,
                    )
                })
            }))
    }
    pub fn provider_destinations(
        &self,
    ) -> impl Iterator<Item = (ModulationSourceId, &[Modulation])> {
        self.envelope_destinations()
            .map(|(id, e)| (id, e.modulations.as_slice()))
            .chain(
                self.lfo_destinations()
                    .map(|(id, l)| (id, l.modulations.as_slice()))
                    .chain(self.macro_modules().flat_map(|(layer, module)| {
                        module.controls.iter().map(move |c| {
                            (
                                ModulationSourceId { layer, unit: c.id },
                                module.modulations.as_slice(),
                            )
                        })
                    })),
            )
    }
    pub fn valid(&self) -> bool {
        let mut ids = std::collections::HashSet::new();
        let dependencies: Vec<_> = self.provider_destinations().collect();
        self.version == INSTRUMENT_STATE_VERSION
            && modulation_dependency_order(&dependencies).is_some()
            && dependencies.iter().all(|(destination, routes)| {
                routes
                    .iter()
                    .filter(|r| r.target.is_none_or(|target| target == destination.unit))
                    .all(|r| {
                        r.source.is_none_or(|id| {
                            self.modulation_source(id).is_some_and(|s| {
                                self.modulation_source(*destination)
                                    .is_some_and(|d| d.scope.accepts(s.scope))
                            })
                        })
                    })
            })
            && self.main.valid()
            && self.valid_modulation_lanes()
            && ids.insert(self.lfo_lane.id)
            && ids.insert(self.envelope_lane.id)
            && ids.insert(self.main.id)
            && !self.layers.is_empty()
            && self
                .layers
                .iter()
                .all(|layer| ids.insert(layer.id) && layer.valid())
    }
}
impl<'de> Deserialize<'de> for InstrumentSettings {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        struct Saved {
            version: u32,
            #[serde(default, deserialize_with = "saved_main")]
            main: Option<InstrumentBusSettings>,
            #[serde(default, deserialize_with = "saved_main")]
            lfo_lane: Option<InstrumentBusSettings>,
            #[serde(default, deserialize_with = "saved_main")]
            envelope_lane: Option<InstrumentBusSettings>,
            #[serde(default, deserialize_with = "layers")]
            layers: Option<Vec<SavedLayer>>,
            #[serde(default, deserialize_with = "sources")]
            oscillators: Option<(Vec<OscillatorSettings>, OscillatorGlide)>,
            #[serde(default, deserialize_with = "oscillator::saved_id")]
            id: Option<uuid::Uuid>,
            waveform: Option<Waveform>,
            transpose: Option<i8>,
            gain_db: Option<f32>,
            #[serde(default)]
            muted: bool,
            #[serde(default = "EnvelopeSettings::legacy")]
            envelope: EnvelopeSettings,
        }
        fn saved_main<'de, D: serde::Deserializer<'de>>(
            d: D,
        ) -> Result<Option<InstrumentBusSettings>, D::Error> {
            InstrumentBusSettings::deserialize(d).map(Some)
        }
        // Explicit malformed collections must fail instead of selecting legacy fields.
        fn layers<'de, D: serde::Deserializer<'de>>(
            d: D,
        ) -> Result<Option<Vec<SavedLayer>>, D::Error> {
            Vec::deserialize(d).map(Some)
        }
        fn sources<'de, D: serde::Deserializer<'de>>(
            d: D,
        ) -> Result<Option<(Vec<OscillatorSettings>, OscillatorGlide)>, D::Error> {
            oscillator::saved_oscillators(d).map(Some)
        }
        let saved = Saved::deserialize(deserializer)?;
        if (4..=INSTRUMENT_STATE_VERSION).contains(&saved.version)
            && (saved.lfo_lane.is_none() || saved.envelope_lane.is_none())
        {
            return Err(serde::de::Error::custom(
                "Instrument modulation lanes are missing",
            ));
        }
        if let Some(layers) = saved.layers {
            let layers = layers
                .into_iter()
                .enumerate()
                .map(|(index, layer)| {
                    layer.into_settings::<D::Error>(index, saved.envelope_lane.as_ref())
                })
                .collect::<Result<Vec<_>, _>>()?;
            if saved.version < AMPLITUDE_ENVELOPE_INSTRUMENT_VERSION
                && layers.iter().any(|layer| layer.amplitude.contour.is_some())
            {
                return Err(serde::de::Error::custom(
                    "Amplitude Envelope requires instrument revision 6",
                ));
            }
            let main = saved
                .main
                .unwrap_or_else(|| InstrumentBusSettings::legacy(&layers));
            let (lfo_lane, envelope_lane) =
                Self::saved_modulation_lanes(&layers, &main, saved.lfo_lane, saved.envelope_lane);
            return Ok(Self {
                version: if (2..=INSTRUMENT_STATE_VERSION).contains(&saved.version) {
                    INSTRUMENT_STATE_VERSION
                } else {
                    saved.version
                },
                layers,
                main,
                lfo_lane: Box::new(lfo_lane),
                envelope_lane: Box::new(envelope_lane),
            });
        }
        if saved.version != UNIT_STATE_VERSION {
            return Err(serde::de::Error::custom(
                "Unsupported legacy instrument version",
            ));
        }
        let (oscillators, oscillator_glide) = if let Some(sources) = saved.oscillators {
            sources
        } else {
            (
                vec![OscillatorSettings {
                    id: saved.id.unwrap_or(uuid::Uuid::from_u128(1)),
                    version: saved.version,
                    waveform: saved
                        .waveform
                        .ok_or_else(|| serde::de::Error::missing_field("waveform"))?,
                    transpose: saved
                        .transpose
                        .ok_or_else(|| serde::de::Error::missing_field("transpose"))?,
                    gain_db: saved
                        .gain_db
                        .ok_or_else(|| serde::de::Error::missing_field("gain_db"))?,
                    muted: saved.muted,
                    ..OscillatorSettings::default()
                }],
                OscillatorGlide::default(),
            )
        };
        let mut layer = InstrumentLayerSettings {
            id: uuid::Uuid::from_u128(1),
            oscillators,
            oscillator_glide,
            ..Default::default()
        };
        layer.envelopes[0].settings = saved.envelope;
        layer.install_amplitude_envelope();
        let main = saved
            .main
            .unwrap_or_else(|| InstrumentBusSettings::legacy(std::slice::from_ref(&layer)));
        let (lfo_lane, envelope_lane) = Self::saved_modulation_lanes(
            std::slice::from_ref(&layer),
            &main,
            saved.lfo_lane,
            saved.envelope_lane,
        );
        Ok(Self {
            version: INSTRUMENT_STATE_VERSION,
            layers: vec![layer],
            main,
            lfo_lane: Box::new(lfo_lane),
            envelope_lane: Box::new(envelope_lane),
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PortKind {
    MonoAudio,
    StereoAudio,
    Modulation,
    NoteEvents,
}
#[derive(Clone, Copy, Debug)]
pub struct UnitDescriptor {
    pub type_id: &'static str,
    pub name: &'static str,
    pub is_source: bool,
    pub inputs: &'static [PortKind],
    pub outputs: &'static [PortKind],
}
#[derive(Clone, Copy, Debug)]
pub struct ProcessingContext {
    pub sample_rate_hz: u32,
    pub max_block_frames: u32,
}

/// A prepared mono source. Processing and reset must not allocate, block, or use I/O.
/// Voices and note identity belong to the host, allowing reuse outside a DAW.
pub trait SourceUnit: Send {
    fn descriptor(&self) -> UnitDescriptor;
    fn reset(&mut self);
    fn set_frequency(&mut self, hz: f32);
    fn next_sample(&mut self) -> f32;
}

/// A prepared stereo source with the same callback constraints as mono sources.
/// Hosts own note scheduling; source-specific controls stay in the portable implementation.
pub trait StereoSourceUnit: Send {
    fn descriptor(&self) -> UnitDescriptor;
    fn reset(&mut self);
    fn next_sample(&mut self) -> [f32; 2];
}

/// A prepared stereo effect. All callback methods must be allocation-free and nonblocking.
pub trait EffectUnit: Send {
    /// Conservative audible-tail budget. Musical onset is not alignment delay.
    fn tail_frames(&self) -> u64 {
        0
    }
    /// Owned dynamic processor storage, excluding inline state and shared media.
    /// Hosts query this on a worker when budgeting renderer snapshots.
    fn heap_bytes(&self) -> u64 {
        0
    }

    /// Fixed processing delay. Hosts align parallel paths and prime this many frames.
    fn latency_frames(&self) -> u32 {
        0
    }
    fn descriptor(&self) -> UnitDescriptor;
    fn reset(&mut self);
    fn process_sample(&mut self, input: [f32; 2]) -> [f32; 2];
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn oscillator_gain_accepts_finite_silence_and_rejects_invalid_limits() {
        for gain_db in [SILENT_GAIN_DB, -90.0, -60.0, 0.0, 12.0] {
            assert!(
                OscillatorSettings {
                    gain_db,
                    ..Default::default()
                }
                .valid()
            );
        }
        for gain_db in [
            SILENT_GAIN_DB - 1.0,
            12.1,
            f32::NAN,
            f32::INFINITY,
            f32::NEG_INFINITY,
        ] {
            assert!(
                !OscillatorSettings {
                    gain_db,
                    ..Default::default()
                }
                .valid()
            );
        }
    }
}

#[cfg(test)]
mod instrument_settings_tests {
    use super::*;
    #[test]
    fn legacy_amplitude_routes_convert_once_and_keep_their_identities() {
        let mut instrument = InstrumentSettings::from(OscillatorSettings::default());
        // Newer legacy revisions use the fixed Envelope lane, including Per note sources.
        let layer = &mut instrument.layers[0];
        instrument.envelope_lane.envelopes = std::mem::take(&mut layer.envelopes);
        let mut route = layer.amplitude.modulations[0];
        route.source.as_mut().unwrap().layer = instrument.envelope_lane.id;
        route.amount = 0.5;
        layer.amplitude.modulations[0] = route;
        let mut old = serde_json::to_value(&instrument).unwrap();
        old["version"] = 5.into();
        let amplitude = old["layers"][0]["amplitude"].as_object_mut().unwrap();
        amplitude.remove("level");
        amplitude.insert("level_db".into(), (-6.0).into());

        let migrated: InstrumentSettings = serde_json::from_value(old.clone()).unwrap();
        assert!(migrated.valid());
        let amplitude = &migrated.layers[0].amplitude;
        let expected = daw_dsp_support::gain::amplitude(-6.0) * 0.5;
        assert_eq!(amplitude.level, expected);
        assert_eq!(
            amplitude.modulations,
            [Modulation {
                amount: expected,
                ..route
            }]
        );
        let saved = serde_json::to_value(&migrated).unwrap();
        assert_eq!(saved["version"], 7);
        assert!(saved["layers"][0]["amplitude"].get("level_db").is_none());
        assert_eq!(
            serde_json::from_value::<InstrumentSettings>(saved).unwrap(),
            migrated
        );

        for (db, level) in [(12.0, 1.0), (SILENT_GAIN_DB, 0.0)] {
            let mut old = old.clone();
            let amplitude = &mut old["layers"][0]["amplitude"];
            amplitude["level_db"] = db.into();
            amplitude["modulations"][0]["enabled"] = false.into();
            let reopened: InstrumentSettings = serde_json::from_value(old).unwrap();
            let amplitude = &reopened.layers[0].amplitude;
            assert_eq!(amplitude.level, level);
            assert_eq!(
                amplitude.modulations,
                [Modulation {
                    enabled: false,
                    ..route
                }]
            );
        }
    }

    #[test]
    fn legacy_layer_synthesis_keeps_disabled_envelope_gated_gain() {
        let instrument = InstrumentSettings::default();
        let mut old = serde_json::to_value(&instrument).unwrap();
        old["version"] = 2.into();
        let layer = old["layers"][0].as_object_mut().unwrap();
        layer.remove("envelopes");
        layer.remove("amplitude");
        layer.insert("has_envelope".into(), true.into());
        for enabled in [false, true] {
            old["layers"][0]["envelope_enabled"] = enabled.into();
            let reopened: InstrumentSettings = serde_json::from_value(old.clone()).unwrap();
            let layer = &reopened.layers[0];
            assert_eq!(layer.envelopes[0].enabled, enabled);
            assert_eq!(layer.amplitude.level, if enabled { 0.0 } else { 1.0 });
            assert_eq!(layer.amplitude.modulations[0].amount, 1.0);
        }
    }

    #[test]
    fn amplitude_rejects_ambiguous_and_out_of_bounds_saved_levels() {
        let new = serde_json::to_value(AmplitudeSettings::default()).unwrap();
        for (key, value) in [
            ("level_db", 0.0.into()),
            ("level", serde_json::Value::Null),
            ("level", (-0.1).into()),
            ("level", 1.1.into()),
        ] {
            let mut malformed = new.clone();
            malformed[key] = value;
            assert!(serde_json::from_value::<AmplitudeSettings>(malformed).is_err());
        }
    }

    #[test]
    fn amplitude_envelope_saves_current_revision_and_retains_the_contour_when_removed() {
        let mut instrument = InstrumentSettings::default();
        assert_eq!(serde_json::to_value(&instrument).unwrap()["version"], 7);
        instrument.layers[0].amplitude.install(true);
        let amplitude = &mut instrument.layers[0].amplitude;
        amplitude.contour.as_mut().unwrap().release.time_ms = 450.0;
        amplitude.present = false;
        amplitude.install(true);
        assert_eq!(amplitude.contour.unwrap().release.time_ms, 450.0);
        assert!(instrument.valid());
        let mut saved = serde_json::to_value(&instrument).unwrap();
        assert_eq!(saved["version"], 7);
        assert_eq!(
            serde_json::from_value::<InstrumentSettings>(saved.clone()).unwrap(),
            instrument
        );
        saved["version"] = 6.into();
        let amplitude = saved["layers"][0]["amplitude"].as_object_mut().unwrap();
        amplitude.remove("level");
        amplitude.insert("level_db".into(), 0.0.into());
        assert_eq!(
            serde_json::from_value::<InstrumentSettings>(saved.clone()).unwrap(),
            instrument
        );
        saved["version"] = 5.into();
        assert!(serde_json::from_value::<InstrumentSettings>(saved).is_err());
        instrument.layers[0]
            .amplitude
            .modulations
            .push(Modulation::new(ModulationParameter::Amplitude));
        assert!(!instrument.valid());
    }

    #[test]
    fn oscillator_level_round_trips_defaults_legacy_layers_to_unity_and_validates_bounds() {
        let mut layer = InstrumentLayerSettings::default();
        layer.oscillators.push(OscillatorSettings::default());
        for level in [SILENT_GAIN_DB, -12.0, 0.0, 12.0] {
            layer.oscillator_level_db = level;
            assert!(layer.valid());
            let saved = serde_json::to_value(&layer).unwrap();
            let reopened: InstrumentLayerSettings = serde_json::from_value(saved).unwrap();
            assert_eq!(reopened, layer);
        }
        let mut legacy = serde_json::to_value(&layer).unwrap();
        legacy
            .as_object_mut()
            .unwrap()
            .remove("oscillator_level_db");
        let reopened: InstrumentLayerSettings = serde_json::from_value(legacy).unwrap();
        assert_eq!(reopened.oscillator_level_db, 0.0);
        for level in [f32::NAN, f32::INFINITY, SILENT_GAIN_DB - 1.0, 12.1] {
            layer.oscillator_level_db = level;
            assert!(!layer.valid());
        }
    }
}

#[cfg(test)]
mod oscillator_level_modulation_tests {
    use super::*;
    use crate::ModulationDestinationSettings;
    #[test]
    fn level_routes_validate_roundtrip_copy_and_survive_source_removal() {
        let mut layer = InstrumentLayerSettings::default();
        layer.oscillators.push(OscillatorSettings::default());
        let mut level = Modulation::new(ModulationParameter::Level);
        level.amount = -24.0;
        layer.oscillator_modulations.push(level);
        assert!(layer.valid_modulations());
        let saved = serde_json::to_string(&layer).unwrap();
        let loaded: InstrumentLayerSettings = serde_json::from_str(&saved).unwrap();
        assert_eq!(layer, loaded);
        let copied = layer.duplicate();
        assert_ne!(copied.oscillator_modulations[0].id, level.id);
        assert_eq!(copied.oscillator_modulations[0].target, None);
        assert!(copied.valid_modulations());
        layer.oscillator_modulations[0].target = Some(layer.oscillators[0].id);
        assert!(!layer.valid_modulations());
        layer.oscillator_modulations[0].target = None;
        layer.oscillator_modulations[0].parameter = ModulationParameter::OscillatorGain;
        assert!(!layer.valid_modulations());
        layer.oscillator_modulations[0] = level;
        layer.oscillator_modulations.push(level);
        assert!(!layer.valid_modulations());
        layer.oscillator_modulations.pop();
        layer.oscillator_modulations[0].amount = 24.1;
        assert!(!layer.valid_modulations());
        layer.oscillator_modulations[0] = level;
        layer.remove_oscillator(layer.oscillators[0].id);
        assert_eq!(layer.oscillator_modulations, vec![level]);
    }
}

#[cfg(test)]
mod oscillator_output_pitch_tests {
    use super::*;
    #[test]
    fn output_pitch_roundtrips_defaults_and_coexists_with_source_pitch() {
        let mut layer = InstrumentLayerSettings::default();
        layer.oscillators.push(OscillatorSettings::default());
        for pitch in [-48.0, -0.25, 0.0, 12.0, 48.0] {
            layer.oscillator_pitch_semitones = pitch;
            assert!(layer.valid());
            let saved = serde_json::to_value(&layer).unwrap();
            assert_eq!(
                serde_json::from_value::<InstrumentLayerSettings>(saved).unwrap(),
                layer
            );
        }
        let mut saved = serde_json::to_value(&layer).unwrap();
        saved
            .as_object_mut()
            .unwrap()
            .remove("oscillator_pitch_semitones");
        assert_eq!(
            serde_json::from_value::<InstrumentLayerSettings>(saved)
                .unwrap()
                .oscillator_pitch_semitones,
            0.0
        );
        for pitch in [f32::NAN, f32::INFINITY, -48.1, 48.1] {
            layer.oscillator_pitch_semitones = pitch;
            assert!(!layer.valid());
        }
        layer.oscillator_pitch_semitones = 12.0;
        let unit = Modulation::new(ModulationParameter::Pitch);
        let mut source = Modulation::new(ModulationParameter::Pitch);
        source.target = Some(layer.oscillators[0].id);
        layer.oscillator_modulations = vec![unit, source];
        assert!(layer.valid());
        let copy = layer.duplicate();
        assert_eq!(copy.oscillator_pitch_semitones, 12.0);
        assert!(copy.valid());
        assert_ne!(copy.oscillator_modulations[0].id, unit.id);
        assert_eq!(copy.oscillator_modulations[0].target, None);
        assert_eq!(
            copy.oscillator_modulations[1].target,
            Some(copy.oscillators[0].id)
        );
        layer.remove_oscillator(layer.oscillators[0].id);
        assert_eq!(layer.oscillator_modulations, vec![unit]);
    }
}

mod multiband_eq;
pub use multiband_eq::*;

mod harmonic_lift;
pub use harmonic_lift::*;
