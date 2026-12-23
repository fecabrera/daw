mod bounce;
pub use bounce::{
    BounceMode, BounceOutput, BounceRequest, BounceTarget, BounceTargets, RenderedAudio,
    RenderedFeed, RenderedReturnFeed,
};
mod display;
pub use display::{
    DEFAULT_EDITOR_AUDITION, EditorViewport, EditorViewports, ProjectDisplay, TrackHeight,
};
mod clip_channels;
mod compound_audio;
mod compound_routing;
mod merge;
pub use compound_audio::{
    COMPOUND_AUDIO_VERSION, COMPOUND_METADATA_LIMIT, CompiledAudioEnvelope, CompiledAudioTrack,
    CompoundAudio,
};
mod audio_merge;
pub use clip_channels::ClipChannels;
mod fades;
pub use fades::{ClipFade, ClipFades};
mod conductor_edit;
mod frame_ranges;
mod time_signature;
mod timing;
pub use daw_unit_core::OscillatorUnison;
pub use daw_unit_core::{
    AMBIENT_REVERB_TYPE_ID, AmbientHighPassSlope, AmbientReverbSettings, ReverbFilterSlope,
};
pub use daw_unit_core::{LOUDNESS_TYPE_ID, LoudnessSettings};
pub use daw_unit_core::{
    MULTIBAND_COMPRESSOR_TYPE_ID, MultibandCompressorBand, MultibandCompressorSettings,
};
pub use daw_unit_core::{PLATE_REVERB_TYPE_ID, PlateDriveMode, PlateReverbSettings};
pub use daw_unit_core::{SHIMMER_REVERB_TYPE_ID, ShimmerReverbSettings};
pub use time_signature::TimeSignature;
pub use timing::{
    ArrangementMarker, MusicalClock, SignatureEvent, TIMING_EVENT_LIMIT, TempoEvent, TimingMap,
};
mod builtin_effects;
mod effect_owners;
pub use builtin_effects::{BUILTIN_EFFECTS, EffectCategory, EffectDescriptor};
pub use daw_unit_core::{
    HARMONIC_BAND_NAMES, HARMONIC_FREQUENCY_DEFAULTS, HARMONIC_FREQUENCY_RANGES,
    HARMONIC_LIFT_STATE_VERSION, HARMONIC_LIFT_TYPE_ID, HarmonicBand, HarmonicLiftSettings,
    HarmonicQuality,
};

pub use daw_unit_core::{DRIVE_V2_TYPE_ID, DriveV2Clip, DriveV2ColorShape, DriveV2Settings};
pub use daw_unit_core::{EXCITER_TYPE_ID, ExciterBand, ExciterMode, ExciterSettings};
pub use daw_unit_core::{EqBandMode, MULTIBAND_EQ_TYPE_ID, MultibandEqBand, MultibandEqSettings};
pub use daw_unit_core::{GrainWindow, GranulizerSettings};
pub use daw_unit_core::{NoiseSettings, NoiseType};
pub use daw_unit_core::{SATURATOR_TYPE_ID, SaturatorClipMode, SaturatorSettings, SaturatorShape};
mod audio_sidechain;
pub use audio_sidechain::SidechainSource;
mod hosted;
pub use daw_unit_core::{
    HostedAudioInput, HostedInputChannels, HostedInputId, HostedParameterBinding, HostedRole,
    HostedSettings, HostedSource, HostedStateBlob, HostedStateReference, PluginFormat,
    PluginIdentity,
};
pub mod instrument_catalog;
mod instrument_validation;
mod memory;
mod source_cleanup;
mod source_storage;
pub use source_storage::{SourceStorage, validate_included_source_path};
mod noise;
mod sampler;
pub use daw_unit_core::{BITCRUSHER_TYPE_ID, BitcrusherSettings};
pub use daw_unit_core::{CHORUS_TYPE_ID, ChorusSettings};
pub use daw_unit_core::{
    DIRECTION_MIXER_TYPE_ID, DirectionMixerInput, DirectionMixerSettings, SamplerInput,
    SamplerMode, SamplerSettings, SamplerTrigger,
};
pub use daw_unit_core::{STEREO_SPREAD_TYPE_ID, StereoSpreadSettings};
pub use daw_unit_core::{
    TRANSIENT_SHAPER_TYPE_ID, TransientShaperClipMode, TransientShaperSettings,
};
mod beat;
mod beat_merge;
mod beat_project;
mod beat_resize;
pub use beat_resize::PatternTrimBounds;
mod chords;
pub use beat::{
    BEAT_STATE_VERSION, BeatEdit, BeatInstrument, BeatPattern, BeatPatternSource, BeatResolution,
    BeatStep, BeatSubtrack, BeatTrigger,
};
mod midi;
mod midi_recording;
pub use midi_recording::{RecordedMidiTrack, resolve_midi_targets};
mod midi_trim;
pub use chords::{CHORD_ROOTS, Chord, ChordKind};
mod midi_options;
pub use daw_unit_core::{
    AUTO_FILTER_TYPE_ID, AutoFilterSettings, COMPRESSOR_TYPE_ID, CompressorDetection,
    CompressorSettings, CurveShape, DRIVE_TYPE_ID, DriveColorShape, DriveSettings, EQ_TYPE_ID,
    EXPANDER_TYPE_ID, EffectInstance, EffectSettings, EnvelopeSettings, EnvelopeStageSettings,
    EnvelopeTiming, EqBandSettings, EqSettings, FILTER_TYPE_ID, FilterSettings, FilterShape,
    INSTRUMENT_STATE_VERSION, InstrumentLayerSettings, InstrumentSettings, LIMITER_TYPE_ID,
    LfoRateMode, LfoWave, LimiterMode, LimiterRouting, LimiterSettings, MAX_ENVELOPE_TIME_MS,
    NoteRate, OTT_TYPE_ID, OscillatorInstrumentSettings, OscillatorSettings, OttBandSettings,
    OttSettings, SILENT_GAIN_DB, Waveform,
};
pub use daw_unit_core::{
    AmplitudeSettings, EnvelopeInstance, EnvelopeMode, InstrumentBusSettings, LfoInstance,
    LfoPolarity, LfoRestart, LfoSettings, MacroInstance, MacroModuleSettings, MacroSettings,
    Modulation, ModulationLaneKind, ModulationParameter, ModulationSourceId, ModulationValue,
};
pub use midi::{
    DEFAULT_COUNT_IN_BARS, DEFAULT_COUNT_IN_ENABLED, DEFAULT_DRAW_VELOCITY, MIDI_TICKS_PER_BEAT,
    MidiNote, MidiPattern, MidiPatternBounds, TrackKind, transposed_midi_pitch,
};
pub use midi_options::{MidiMonitor, MidiOptions, MidiScale};
mod audio_quality;
mod audio_settings;
pub use audio_quality::{AudioQuality, SampleFormat};
mod stretch_engine;
pub use stretch_engine::{StretchEngine, StretchEngineId};
mod boundary;
mod component_group;
mod component_transfer;
mod effect_transfer;
mod effects;
mod modulation_lanes;
pub use component_group::ComponentTransfer;
pub use component_transfer::InstrumentComponent;
pub use effect_transfer::{EffectChainTarget, EffectTransfer};
mod looping;
mod placement;
mod portion;
mod split;
pub use split::MidiNoteSplit;
mod resize;
pub use placement::ClipPlacement;
mod track_groups;
mod track_sends;
pub use track_sends::{SendTap, TrackSend};
mod trim;
pub use trim::ClipEdge;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub use uuid::Uuid as Id;
pub const SAMPLE_RATE: u32 = 48_000;
pub const SAMPLE_RATES: [u32; 6] = [44_100, 48_000, 88_200, 96_000, 176_400, 192_000];
pub const BUFFER_SIZES: [u32; 8] = [32, 64, 128, 256, 512, 1024, 2048, 4096];

fn default_buffer_size() -> u32 {
    512
}
pub const DEFAULT_TEMPO_BPM: f32 = 120.0;

fn default_tempo_bpm() -> f32 {
    DEFAULT_TEMPO_BPM
}

/// An opaque display color, independent of the UI toolkit and audio engine.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RgbColor {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

/// The original clip color, retained when explicitly stored in older projects.
pub const LEGACY_CLIP_COLOR: RgbColor = RgbColor {
    r: 43,
    g: 81,
    b: 99,
};

/// Material Design 400 shades, ordered from Deep Orange through Red.
/// https://mui.com/material-ui/customization/color/#color-palette
pub const DEFAULT_TRACK_COLORS: [RgbColor; 16] = [
    rgb(0xff7043), // Deep Orange
    rgb(0xffa726), // Orange
    rgb(0xffca28), // Amber
    rgb(0xffee58), // Yellow
    rgb(0xd4e157), // Lime
    rgb(0x9ccc65), // Light Green
    rgb(0x66bb6a), // Green
    rgb(0x26a69a), // Teal
    rgb(0x26c6da), // Cyan
    rgb(0x29b6f6), // Light Blue
    rgb(0x42a5f5), // Blue
    rgb(0x5c6bc0), // Indigo
    rgb(0x7e57c2), // Deep Purple
    rgb(0xab47bc), // Purple
    rgb(0xec407a), // Pink
    rgb(0xef5350), // Red
];

pub const DEFAULT_TRACK_COLOR: RgbColor = DEFAULT_TRACK_COLORS[0];

const fn rgb(hex: u32) -> RgbColor {
    RgbColor {
        r: (hex >> 16) as u8,
        g: (hex >> 8) as u8,
        b: hex as u8,
    }
}

/// Assign defaults by zero-based track position, repeating after all 16 hues.
pub const fn default_track_color(index: usize) -> RgbColor {
    DEFAULT_TRACK_COLORS[index % DEFAULT_TRACK_COLORS.len()]
}

fn first_track_color() -> RgbColor {
    DEFAULT_TRACK_COLOR
}

fn deserialize_tracks<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<Vec<Track>, D::Error> {
    // Capture the original revision before the portable instrument decoder upgrades it.
    #[derive(Deserialize)]
    struct StoredTrack {
        #[serde(default, deserialize_with = "deserialize_present_color")]
        color: Option<RgbColor>,
        #[serde(default)]
        instrument: Option<serde_json::Value>,
        #[serde(flatten)]
        track: Track,
    }
    fn deserialize_present_color<'de, D: serde::Deserializer<'de>>(
        d: D,
    ) -> std::result::Result<Option<RgbColor>, D::Error> {
        RgbColor::deserialize(d).map(Some)
    }
    Vec::<StoredTrack>::deserialize(deserializer)?
        .into_iter()
        .enumerate()
        .map(|(index, stored)| {
            let mut track = Track {
                color: stored.color.unwrap_or_else(|| default_track_color(index)),
                ..stored.track
            };
            if let Some(saved) = stored.instrument {
                let legacy = saved
                    .get("version")
                    .and_then(serde_json::Value::as_u64)
                    .is_some_and(|v| v < 4);
                let missing_lfo = saved.get("lfo_lane").is_none();
                let missing_envelope = saved.get("envelope_lane").is_none();
                track.instrument =
                    Some(serde_json::from_value(saved).map_err(serde::de::Error::custom)?);
                if legacy {
                    if !track.instrument.as_ref().unwrap().valid() {
                        return Err(serde::de::Error::custom("Invalid legacy instrument"));
                    }
                    modulation_lanes::legacy_owners(&mut track, missing_lfo, missing_envelope);
                    track.collect_modulation_lanes();
                }
            }
            if let Some(instrument) = &mut track.instrument {
                migrate_output_effects(&mut instrument.main, &mut track.effects);
            }
            if let Some(beat) = &mut track.beat {
                migrate_output_effects(&mut beat.output, &mut track.effects);
                for row in &mut beat.subtracks {
                    migrate_output_effects(&mut row.instrument.main, &mut row.effects);
                }
            }
            Ok(track)
        })
        .collect()
}

fn migrate_output_effects(bus: &mut InstrumentBusSettings, destination: &mut Vec<EffectInstance>) {
    if bus.effects.is_empty() {
        return;
    }
    destination.splice(..0, std::mem::take(&mut bus.effects));
    bus.prune_component_order();
}

#[derive(Debug, thiserror::Error)]
#[error("{0}")]
pub struct Error(pub String);
pub type Result<T> = std::result::Result<T, Error>;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Project {
    #[serde(default)]
    pub display: ProjectDisplay,
    #[serde(default)]
    pub stretch_engine: StretchEngine,
    pub project_id: Id,
    pub name: String,
    pub sample_rate_hz: u32,
    #[serde(default)]
    pub output_sample_format: SampleFormat,
    #[serde(default = "default_buffer_size")]
    pub buffer_size_frames: u32,
    #[serde(default = "default_tempo_bpm")]
    pub tempo_bpm: f32,
    #[serde(default)]
    pub time_signature: TimeSignature,
    #[serde(default, skip_serializing_if = "TimingMap::is_empty")]
    pub timing: TimingMap,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub markers: Vec<ArrangementMarker>,
    pub master: Master,
    pub assets: Vec<Asset>,
    #[serde(deserialize_with = "deserialize_tracks")]
    pub tracks: Vec<Track>,
    pub transport: Transport,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Master {
    pub gain_db: f32,
    #[serde(default)]
    pub effects: Vec<EffectInstance>,
    #[serde(default)]
    pub effects_compact: bool,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Asset {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rendered_audio: Option<RenderedAudio>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub compound_audio: Option<CompoundAudio>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub midi_pattern: Option<MidiPattern>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub beat_pattern: Option<BeatPatternSource>,
    pub id: Id,
    pub name: String,
    pub source: Source,
    pub source_metadata: SourceMetadata,
    pub decoded_frame_count: u64,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Source {
    /// None retains legacy ownership inferred from provenance; paths do not imply ownership.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub storage: Option<SourceStorage>,
    pub kind: String,
    pub path: String,
    pub path_kind: String,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SourceMetadata {
    pub sample_rate_hz: u32,
    pub channels: u16,
    pub sample_format: String,
    pub bits_per_sample: u16,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Track {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sends: Vec<TrackSend>,
    /// Stable parent bus identity. None routes directly to Master.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group_id: Option<Id>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    /// Saved disclosure state for track groups and beat folders.
    pub group_collapsed: bool,
    #[serde(default)]
    pub effects: Vec<EffectInstance>,
    #[serde(default)]
    pub effects_compact: bool,
    #[serde(default)]
    pub kind: TrackKind,
    /// Per-track editor constraints; these do not retune saved notes.
    #[serde(default, skip_serializing_if = "MidiOptions::is_default")]
    pub midi_options: MidiOptions,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub instrument: Option<InstrumentSettings>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub beat: Option<Box<BeatInstrument>>,
    pub id: Id,
    pub name: String,
    /// Default color for this track's clips; older projects assign it by track position.
    #[serde(default = "first_track_color")]
    pub color: RgbColor,
    pub gain_db: f32,
    pub pan: f32,
    pub muted: bool,
    pub soloed: bool,
    pub clips: Vec<Clip>,
}

impl Track {
    /// A beat subtrack's solo also selects its parent branch in the project mix.
    pub fn has_solo(&self) -> bool {
        self.soloed
            || self
                .beat
                .as_ref()
                .is_some_and(|beat| beat.subtracks.iter().any(|row| row.soloed))
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Clip {
    #[serde(default, skip_serializing_if = "ClipChannels::is_default")]
    pub channels: ClipChannels,
    #[serde(default, skip_serializing_if = "ClipFades::is_default")]
    pub fades: ClipFades,
    /// Disabled clips retain their content but do not generate audio or note events.
    #[serde(default)]
    pub muted: bool,
    /// Read the audio source range from its last frame to its first.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub reversed: bool,
    pub id: Id,
    pub asset_id: Id,
    pub name: String,
    /// None inherits the containing track's color.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<RgbColor>,
    pub start_frame: u64,
    pub source_offset_frame: u64,
    pub length_frames: u64,
    /// Repeat this source range without duplicating the underlying audio.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repeat: Option<ClipLoop>,
    /// Ratio applied to the original asset. Offsets and loop ranges use stretched frames.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stretch: Option<ClipStretch>,
    /// Clip level in dB, applied before track gain. Zero is unity.
    #[serde(default, skip_serializing_if = "is_unity_gain")]
    pub gain_db: f32,
    /// Playback transpose in semitones. MIDI patterns keep their written pitches.
    #[serde(default, skip_serializing_if = "is_zero_transpose")]
    pub transpose: i8,
}

fn is_unity_gain(gain_db: &f32) -> bool {
    *gain_db == 0.0
}

fn is_zero_transpose(transpose: &i8) -> bool {
    *transpose == 0
}

/// Maximum stored clip gain, including offline normalization.
pub const CLIP_MAX_GAIN_DB: f32 = 60.0;
const CLIP_TRANSPOSE_LIMIT: i8 = 48;

fn clip_name(name: &str) -> Result<&str> {
    let name = name.trim();
    if name.is_empty() || name.chars().any(char::is_control) {
        Err(Error("Clip name must contain visible text".into()))
    } else {
        Ok(name)
    }
}

pub use daw_unit_core::{ClipLoop, ClipStretch};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Transport {
    pub playhead_frame: u64,
    pub r#loop: Loop,
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Loop {
    pub enabled: bool,
    pub start_frame: u64,
    pub end_frame: u64,
}

impl Default for Project {
    fn default() -> Self {
        Self::with_audio_quality(AudioQuality::default())
    }
}

impl Project {
    fn with_audio_quality(quality: AudioQuality) -> Self {
        let time_signature = TimeSignature::default();
        let bar_frames = time_signature
            .frames_per_beat(quality.sample_rate_hz, f64::from(DEFAULT_TEMPO_BPM))
            * f64::from(time_signature.numerator);
        Self {
            display: ProjectDisplay::default(),
            stretch_engine: StretchEngine::default(),
            project_id: Id::new_v4(),
            name: "Untitled".into(),
            sample_rate_hz: quality.sample_rate_hz,
            output_sample_format: quality.output_sample_format,
            buffer_size_frames: quality.buffer_size_frames,
            tempo_bpm: DEFAULT_TEMPO_BPM,
            time_signature,
            timing: TimingMap::default(),
            markers: Vec::new(),
            master: Master {
                gain_db: 0.0,
                effects: vec![],
                effects_compact: false,
            },
            assets: vec![],
            tracks: vec![],
            transport: Transport {
                playhead_frame: 0,
                r#loop: Loop {
                    enabled: false,
                    start_frame: 0,
                    end_frame: bar_frames.ceil() as u64,
                },
            },
        }
    }
}
impl Clip {
    pub fn reverse_audio(&mut self) {
        if let Some(repeat) = &mut self.repeat
            && repeat.phase_frame < repeat.length_frames
        {
            repeat.phase_frame =
                repeat.length_frames - 1 - repeat.position(self.length_frames.saturating_sub(1));
        }
        self.reversed = !self.reversed;
    }

    pub fn source_length(&self, original_frames: u64) -> Option<u64> {
        self.stretch.map_or(Some(original_frames), |stretch| {
            stretch.scale(original_frames)
        })
    }

    /// Rescale the current source position and repeat base without changing the source asset.
    pub fn stretched_to(&self, start: u64, length: u64) -> Option<Self> {
        let change = ClipStretch::new(self.length_frames, length)?;
        let old = self.stretch.unwrap_or(ClipStretch {
            source_frames: 1,
            output_frames: 1,
        });
        // Reduce cross factors before multiplication to keep repeated edits within u64.
        let a = ClipStretch::new(old.source_frames, change.output_frames)?;
        let b = ClipStretch::new(change.source_frames, old.output_frames)?;
        let stretch = ClipStretch::new(
            a.source_frames.checked_mul(b.source_frames)?,
            a.output_frames.checked_mul(b.output_frames)?,
        )?;
        if !stretch.valid() {
            return None;
        }
        let mut clip = self.clone();
        clip.start_frame = start;
        clip.length_frames = length;
        clip.source_offset_frame = change.scale(self.source_offset_frame)?;
        clip.fades.fade_in.length_frames = change.scale(clip.fades.fade_in.length_frames)?;
        clip.fades.fade_out.length_frames = change.scale(clip.fades.fade_out.length_frames)?;
        clip.repeat = match self.repeat {
            Some(repeat) => {
                let length_frames = change.scale(repeat.length_frames)?.max(1);
                Some(ClipLoop {
                    length_frames,
                    phase_frame: change.scale(repeat.phase_frame)?.min(length_frames - 1),
                })
            }
            None => None,
        };
        clip.stretch = (stretch.source_frames != stretch.output_frames).then_some(stretch);
        Some(clip)
    }
    pub fn end(&self) -> u64 {
        self.start_frame.saturating_add(self.length_frames)
    }

    /// Map a timeline position inside a validated clip to its source frame.
    pub fn source_frame(&self, local: u64) -> u64 {
        let (length, offset) = self.repeat.map_or((self.length_frames, local), |repeat| {
            (repeat.length_frames, repeat.position(local))
        });
        self.source_offset_frame
            + if self.reversed {
                length - 1 - offset
            } else {
                offset
            }
    }

    /// Signed source position, including audio handles beyond the clip edges.
    pub fn source_position(&self, local: i128) -> i128 {
        let (length, offset) = self.repeat.map_or((self.length_frames, local), |repeat| {
            (
                repeat.length_frames,
                i128::from(repeat.shifted(local).phase_frame),
            )
        });
        let offset = if self.reversed {
            (i128::from(length) - 1).saturating_sub(offset)
        } else {
            offset
        };
        i128::from(self.source_offset_frame).saturating_add(offset)
    }

    /// Source windows covered by a local interval, with at most one wrap.
    pub fn source_windows(&self, local: u64, count: u64) -> [(u64, u64); 2] {
        let count = count.min(self.length_frames.saturating_sub(local));
        if count == 0 {
            return [(0, 0); 2];
        }
        let Some(repeat) = self.repeat else {
            return [
                (
                    self.source_frame(if self.reversed {
                        local + count - 1
                    } else {
                        local
                    }),
                    count,
                ),
                (0, 0),
            ];
        };
        if count >= repeat.length_frames {
            return [(self.source_offset_frame, repeat.length_frames), (0, 0)];
        }
        let first = count.min(repeat.length_frames - repeat.position(local));
        if self.reversed {
            return [
                (self.source_frame(local + first - 1), first),
                (
                    self.source_offset_frame + repeat.length_frames - (count - first),
                    count - first,
                ),
            ];
        }
        [
            (self.source_frame(local), first),
            (self.source_offset_frame, count - first),
        ]
    }

    /// First local frame and repeat period for a source frame inside the clip.
    pub fn source_occurrence(&self, source: u64) -> Option<(u64, Option<u64>)> {
        let mut offset = source.checked_sub(self.source_offset_frame)?;
        if self.reversed {
            offset = self
                .repeat
                .map_or(self.length_frames, |repeat| repeat.length_frames)
                .checked_sub(offset)?
                .checked_sub(1)?;
        }
        let (first, period) = match self.repeat {
            Some(repeat) if offset < repeat.length_frames => {
                let first = repeat.first_local_frame(offset);
                (first, Some(repeat.length_frames))
            }
            Some(_) => return None,
            None => (offset, None),
        };
        (first < self.length_frames).then_some((first, period))
    }

    /// Restore the original base at one copy, or unwrap a contiguous partial range.
    pub fn restore_source_range(&mut self) {
        let Some(repeat) = self.repeat else {
            return;
        };
        if self.length_frames == repeat.length_frames {
            // Returning to one copy exits looping, including after opposite-edge resizes.
            self.repeat = None;
        } else if self.length_frames <= repeat.length_frames - repeat.phase_frame {
            self.source_offset_frame += if self.reversed {
                repeat.length_frames - repeat.phase_frame - self.length_frames
            } else {
                repeat.phase_frame
            };
            self.repeat = None;
        }
    }
}
/// Shared track/layer solo precedence. Solo overrides mute when any peer is soloed.
pub fn mix_audible(muted: bool, soloed: bool, any_solo: bool) -> bool {
    if any_solo { soloed } else { !muted }
}

pub fn linear_gain(db: f32) -> f32 {
    10.0_f32.powf(db / 20.0)
}
pub fn frames(seconds: f64) -> u64 {
    (seconds.max(0.0) * f64::from(SAMPLE_RATE)).round() as u64
}
pub fn seconds(frames: u64) -> f64 {
    frames as f64 / f64::from(SAMPLE_RATE)
}

impl Project {
    /// Track and Master instances share validation, monitoring, and missing-unit handling.
    pub fn all_effects(&self) -> impl Iterator<Item = &EffectInstance> {
        self.effect_chains().flat_map(|(_, effects)| effects)
    }

    pub fn frames(&self, seconds: f64) -> u64 {
        (seconds.max(0.0) * f64::from(self.sample_rate_hz)).round() as u64
    }

    pub fn seconds(&self, frames: u64) -> f64 {
        frames as f64 / f64::from(self.sample_rate_hz)
    }

    pub fn end(&self) -> u64 {
        self.tracks
            .iter()
            .flat_map(|t| &t.clips)
            .map(Clip::end)
            .max()
            .unwrap_or(0)
    }
    pub fn audible(&self, track: &Track) -> bool {
        self.track_audible(track.id)
    }
    pub fn validate(&self) -> Result<()> {
        self.validate_hosted_units()?;
        self.display.validate()?;
        self.validate_track_groups()?;
        self.validate_sends()?;
        self.sidechain_order()?;
        self.stretch_engine.validate()?;
        let invalid = |text: &str| Error(text.into());
        if !SAMPLE_RATES.contains(&self.sample_rate_hz) {
            return Err(invalid("Unsupported project sample rate"));
        }
        if !BUFFER_SIZES.contains(&self.buffer_size_frames) {
            return Err(invalid("Unsupported project buffer size"));
        }
        self.time_signature.validate()?;
        self.musical_clock()?;
        if !self.tempo_bpm.is_finite() || self.tempo_bpm <= 0.0 {
            return Err(invalid("Tempo must be a positive finite BPM value"));
        }
        if !self.master.gain_db.is_finite() || !linear_gain(self.master.gain_db).is_finite() {
            return Err(invalid("Invalid master gain"));
        }
        let mut ids = std::collections::HashSet::<Uuid>::new();
        ids.insert(self.project_id);
        if self
            .master
            .effects
            .iter()
            .any(|e| e.unit.modulations().iter().any(|r| r.source.is_some()))
        {
            return Err(invalid(
                "Master effects cannot reference instrument envelopes",
            ));
        }
        for effect in self.all_effects() {
            if effect.id.is_nil() || !ids.insert(effect.id) || !effect.unit.valid() {
                return Err(invalid("Invalid effect settings or duplicate effect ID"));
            }
        }
        for a in &self.assets {
            if !ids.insert(a.id) {
                return Err(invalid("Duplicate asset ID"));
            }
            a.source.validate_storage()?;
            if a.compound_audio.is_some() {
                self.validate_compound_asset(a)?;
                continue;
            }
            if a.midi_pattern.is_some() && a.beat_pattern.is_some() {
                return Err(invalid(
                    "A source cannot contain both MIDI and beat content",
                ));
            }
            if let Some(source) = &a.beat_pattern {
                source.validate()?;
                if source.id != a.id
                    || a.source.kind != "beat_pattern"
                    || a.source.path_kind != "embedded"
                    || !a.source.path.is_empty()
                    || a.decoded_frame_count == 0
                    || a.decoded_frame_count == u64::MAX
                    || a.decoded_frame_count != self.midi_frame(source.pattern.length_ticks())
                    || source.pattern.visible_steps().any(|step| {
                        self.midi_frame(step.start_tick + source.pattern.resolution.step_ticks())
                            <= self.midi_frame(step.start_tick)
                    })
                {
                    return Err(invalid("Invalid beat pattern source"));
                }
                continue;
            }
            if let Some(pattern) = &a.midi_pattern {
                pattern.validate()?;
                if a.source.kind != "midi_pattern"
                    || a.source.path_kind != "embedded"
                    || !a.source.path.is_empty()
                    || a.decoded_frame_count == 0
                    || a.decoded_frame_count == u64::MAX
                    || a.decoded_frame_count != self.midi_frame(pattern.length_ticks)
                    || pattern.notes.iter().any(|note| {
                        self.midi_frame(note.start_tick + note.length_ticks)
                            <= self.midi_frame(note.start_tick)
                    })
                {
                    return Err(invalid("Invalid MIDI pattern source"));
                }
                continue;
            }
            if !matches!(
                a.source.kind.as_str(),
                "external" | "generated" | "rendered_audio"
            ) || !matches!(a.source.path_kind.as_str(), "relative" | "absolute")
                || a.source.path.is_empty()
            {
                return Err(invalid("Invalid external source reference"));
            }
            if !(1..=2).contains(&a.source_metadata.channels)
                || a.source_metadata.sample_rate_hz == 0
                || !matches!(
                    (
                        a.source_metadata.sample_format.as_str(),
                        a.source_metadata.bits_per_sample
                    ),
                    ("pcm_int", 16 | 24) | ("ieee_float", 32) | ("mp3" | "aac" | "opus", 0)
                )
            {
                return Err(invalid("Unsupported source metadata"));
            }
        }
        self.validate_compound_graph()?;
        self.validate_rendered_sources()?;
        let assets: std::collections::HashMap<_, _> =
            self.assets.iter().map(|a| (a.id, a)).collect();
        for t in &self.tracks {
            self.validate_beat_track(t, &mut ids)?;
            t.midi_options.validate()?;
            if t.kind != TrackKind::Midi && !t.midi_options.is_default() {
                return Err(invalid("MIDI options require a MIDI track"));
            }
            if !ids.insert(t.id) {
                return Err(invalid("Duplicate track ID"));
            }
            for send in &t.sends {
                if !ids.insert(send.id) {
                    return Err(invalid("Duplicate send ID"));
                }
            }
            if !t.pan.is_finite()
                || !(-1.0..=1.0).contains(&t.pan)
                || !t.gain_db.is_finite()
                || !linear_gain(t.gain_db).is_finite()
            {
                return Err(invalid("Invalid track gain or pan"));
            }
            if t.instrument
                .as_ref()
                .is_some_and(|instrument| t.kind != TrackKind::Midi || !instrument.valid())
            {
                return Err(invalid(
                    "Invalid instrument or source instrument on an audio track",
                ));
            }
            self.validate_samplers(t)?;
            self.validate_noises(t)?;
            let beat_output = t.beat.as_ref().map(|b| b.output_settings());
            instrument_validation::validate_routes(
                t.instrument.as_ref().or(beat_output.as_ref()),
                &t.effects,
            )?;
            for clip in &t.clips {
                self.validate_beat_destination(t.id, clip.asset_id)?;
            }
            let mut previous_end = 0;
            let mut clips = t.clips.iter().collect::<Vec<_>>();
            clips.sort_by_key(|c| c.start_frame);
            for c in clips {
                if !ids.insert(c.id) {
                    return Err(invalid("Duplicate clip ID"));
                }
                let asset = assets
                    .get(&c.asset_id)
                    .ok_or_else(|| invalid("Clip references a missing asset record"))?;
                self.validate_clip_asset(c, asset)?;
                if !t.kind.accepts_asset(asset) {
                    return Err(invalid("Clip source type does not match track type"));
                }
                if c.start_frame < previous_end {
                    return Err(invalid("Clips cannot overlap on the same track"));
                }
                previous_end = c.end();
            }
        }
        let l = &self.transport.r#loop;
        if l.enabled && l.end_frame <= l.start_frame {
            return Err(invalid("Loop end must be after its start"));
        }
        Ok(())
    }
    fn validate_clip(&self, c: &Clip) -> Result<()> {
        let invalid = |s: &str| Error(s.into());
        let a = self
            .assets
            .iter()
            .find(|a| a.id == c.asset_id)
            .ok_or_else(|| invalid("Clip references a missing asset record"))?;
        self.validate_clip_asset(c, a)
    }
    fn validate_clip_asset(&self, c: &Clip, a: &Asset) -> Result<()> {
        let invalid = |s: &str| Error(s.into());
        if a.compound_audio.is_none()
            && a.rendered_audio.is_none()
            && !self.assets.iter().any(|owner| {
                owner
                    .rendered_audio
                    .as_ref()
                    .is_some_and(|r| r.dependencies().any(|id| id == a.id))
            })
            && (c.fades.fade_in.inherit_source || c.fades.fade_out.inherit_source)
        {
            return Err(invalid(
                "Inherited envelopes require a compound audio source",
            ));
        }
        if !a.is_audio() && !c.channels.is_default() {
            return Err(invalid("Channel settings require an audio clip"));
        }
        if c.reversed && !a.is_audio() {
            return Err(invalid("Reverse requires an audio clip"));
        }
        if !c.fades.valid() || (!a.is_audio() && !c.fades.is_default()) {
            return Err(invalid("Invalid audio clip fades"));
        }
        if c.repeat.is_some_and(|repeat| {
            repeat.length_frames == 0 || repeat.phase_frame >= repeat.length_frames
        }) {
            return Err(invalid("Invalid clip loop length or phase"));
        }
        if c.stretch.is_some_and(|stretch| !stretch.valid()) {
            return Err(invalid(
                "Clip stretch must be between 1/8 and 8 times the source duration",
            ));
        }
        let available = c
            .source_length(a.decoded_frame_count)
            .ok_or_else(|| invalid("Stretched source length exceeds supported bounds"))?;
        let source_length = c.repeat.map_or_else(
            || {
                if a.is_audio() {
                    c.length_frames
                } else {
                    self.midi_reference_position(c, c.end())
                }
            },
            |repeat| repeat.length_frames,
        );
        if c.length_frames == 0
            || c.start_frame.checked_add(c.length_frames).is_none()
            || c.source_offset_frame
                .checked_add(source_length)
                .is_none_or(|end| end > available)
        {
            return Err(invalid("Clip range exceeds saved asset bounds"));
        }
        if clip_name(&c.name).is_err() {
            return Err(invalid("Clip name must contain visible text"));
        }
        if !c.gain_db.is_finite() || !(SILENT_GAIN_DB..=CLIP_MAX_GAIN_DB).contains(&c.gain_db) {
            return Err(invalid("Clip gain must be from silence to +60 dB"));
        }
        if !(-CLIP_TRANSPOSE_LIMIT..=CLIP_TRANSPOSE_LIMIT).contains(&c.transpose) {
            return Err(invalid("Clip transpose must be from -48 to +48 semitones"));
        }
        Ok(())
    }
    fn clip_mut(&mut self, id: Id) -> Result<&mut Clip> {
        self.tracks
            .iter_mut()
            .flat_map(|track| &mut track.clips)
            .find(|clip| clip.id == id)
            .ok_or_else(|| Error("Clip not found".into()))
    }
    pub fn add_track(&mut self) -> Result<Id> {
        let id = Id::new_v4();
        self.tracks.push(Track {
            sends: vec![],
            group_id: None,
            group_collapsed: false,
            effects: vec![],
            effects_compact: false,
            kind: TrackKind::Audio,
            midi_options: MidiOptions::default(),
            instrument: None,
            beat: None,
            id,
            name: format!("Audio {}", self.tracks.len() + 1),
            color: default_track_color(self.tracks.len()),
            gain_db: 0.0,
            pan: 0.0,
            muted: false,
            soloed: false,
            clips: vec![],
        });
        Ok(id)
    }
    pub fn edit(&mut self, command: Edit) -> Result<()> {
        *self = self.edited(command)?;
        Ok(())
    }

    /// Prepare one validated transaction without changing the original project.
    /// Hosts can stage media against this value without cloning the model a second time.
    pub fn edited(&self, command: Edit) -> Result<Self> {
        let mut next = self.clone();
        next.apply_edit(command)?;
        next.validate()?;
        Ok(next)
    }

    fn apply_edit(&mut self, command: Edit) -> Result<()> {
        match command {
            Edit::SetHosted { unit_id, settings } => self.replace_hosted(unit_id, *settings)?,
            Edit::AddReturn { track_id, name } => self.insert_return(track_id, name)?,
            Edit::SetTrackSends { track_id, sends } => {
                self.tracks
                    .iter_mut()
                    .find(|t| t.id == track_id)
                    .ok_or_else(|| Error("Track not found".into()))?
                    .sends = sends;
            }
            Edit::ReorderReturns { return_ids } => {
                let mut returns: std::collections::HashMap<_, _> = self
                    .tracks
                    .iter()
                    .filter(|t| t.kind == TrackKind::Return)
                    .map(|t| (t.id, t.clone()))
                    .collect();
                if return_ids.len() != returns.len() {
                    return Err(Error("Invalid Return order".into()));
                }
                let mut ordered = Vec::new();
                for id in return_ids {
                    ordered.push(
                        returns
                            .remove(&id)
                            .ok_or_else(|| Error("Invalid Return order".into()))?,
                    );
                }
                let mut ordered = ordered.into_iter();
                for t in &mut self.tracks {
                    if t.kind == TrackKind::Return {
                        *t = ordered.next().unwrap();
                    }
                }
            }
            Edit::Beat { track_id, edit } => self.beat_mut(track_id)?.edit(edit)?,
            Edit::ReplaceBeatPattern { clip_id, pattern } => {
                self.replace_beat_pattern(clip_id, pattern)?
            }
            Edit::GroupTracks {
                track_ids,
                group_id,
                name,
            } => self.group_tracks(&track_ids, group_id, name)?,
            Edit::UngroupTrack { track_id } => self.ungroup_track(track_id)?,
            Edit::MoveTracks {
                track_ids,
                group_id,
                index,
            } => {
                *self = self.moved_tracks(&track_ids, group_id, index)?;
            }
            Edit::MoveTrack {
                track_id,
                group_id,
                index,
            } => self.move_track(track_id, group_id, index)?,
            Edit::SetGroupCollapsed {
                track_id,
                collapsed,
            } => {
                let group = self
                    .tracks
                    .iter_mut()
                    .find(|t| {
                        t.id == track_id && matches!(t.kind, TrackKind::Group | TrackKind::Beat)
                    })
                    .ok_or_else(|| Error("Track group or beat track not found".into()))?;
                group.group_collapsed = collapsed;
            }
            Edit::SetMasterEffects { effects, compact } => {
                self.master.effects = effects;
                self.master.effects_compact = compact;
            }
            Edit::SetLayerEffects {
                track_id,
                layer_id,
                effects,
                compact,
            } => {
                if let Some(beat) = self.tracks.iter_mut().find_map(|track| {
                    let beat = track.beat.as_mut()?;
                    (beat.output.id == layer_id
                        && (track.id == track_id || beat.output.id == track_id))
                        .then_some(beat)
                }) {
                    beat.output.set_effects(effects, compact);
                    return Ok(());
                }
                let instrument = self
                    .instrument_settings_mut(track_id)
                    .ok_or_else(|| Error("Instrument not found".into()))?;
                if layer_id == instrument.main.id {
                    instrument.main.set_effects(effects, compact);
                } else {
                    instrument
                        .layers
                        .iter_mut()
                        .find(|layer| layer.id == layer_id)
                        .ok_or_else(|| Error("Instrument layer not found".into()))?
                        .set_effects(effects, compact);
                }
            }
            Edit::SetEffects {
                track_id,
                effects,
                compact,
            } => {
                if let Some(row) = self
                    .tracks
                    .iter_mut()
                    .filter_map(|track| track.beat.as_mut())
                    .flat_map(|beat| &mut beat.subtracks)
                    .find(|row| row.id == track_id)
                {
                    row.effects = effects;
                    row.effects_compact = compact;
                    return Ok(());
                }
                let track = self
                    .tracks
                    .iter_mut()
                    .find(|t| t.id == track_id)
                    .ok_or_else(|| Error("Track not found".into()))?;
                track.effects = effects;
                track.effects_compact = compact;
            }
            Edit::ResizeMidiPattern {
                clip_id,
                start_tick,
                end_tick,
            } => {
                self.apply_midi_pattern_resize(clip_id, start_tick, end_tick)?;
            }
            Edit::ReplaceMidiPattern { clip_id, pattern } => {
                self.replace_midi_pattern(clip_id, pattern)?
            }
            Edit::TransferInstrumentComponent {
                track_id,
                source,
                destination,
                destination_index,
                component,
                duplicate,
            } => {
                self.apply_component_transfer(
                    track_id,
                    source,
                    destination,
                    destination_index,
                    component,
                    duplicate,
                )?;
            }
            Edit::SetInstrument {
                track_id,
                instrument,
            } => {
                self.set_instrument_settings(track_id, instrument)?;
            }
            Edit::RemoveInstrumentLayers { track_id, layers } => {
                self.remove_instrument_layers(track_id, &layers)?;
            }
            Edit::Batch(commands) => {
                for command in commands {
                    self.apply_edit(command)?;
                }
            }
            Edit::OverwriteClips(clips) => self.apply_placements(&clips)?,
            Edit::ResizeClips { clips, edge } => self.apply_resizes(&clips, edge)?,
            Edit::TrimBoundary {
                clip_id,
                selected,
                edge,
                delta,
            } => {
                self.apply_trim_boundary(clip_id, &selected, edge, delta)?;
            }
            Edit::StretchClips { clips, edge } => self.apply_stretches(&clips, edge)?,
            Edit::SetMarkers { markers } => {
                self.markers = markers;
                self.validate_timing()?;
            }
            Edit::SetTempoEvents { events } => self.apply_tempo_events(events)?,
            Edit::SetSignatureEvents { mut events } => {
                events.sort_by_key(|e| e.start_frame);
                let origin = events
                    .first()
                    .filter(|e| e.start_frame == 0)
                    .ok_or_else(|| {
                        Error("The origin signature cannot be removed or moved".into())
                    })?;
                if origin.id != self.signature_events()[0].id {
                    return Err(Error(
                        "The origin signature identity must be preserved".into(),
                    ));
                }
                self.time_signature = origin.signature;
                self.timing.signatures = events;
                self.validate_timing()?;
            }
            Edit::SetTimeSignature { signature } => {
                signature.validate()?;
                self.time_signature = signature;
                if let Some(origin) = self.timing.signatures.first_mut() {
                    origin.signature = signature;
                }
            }
            Edit::SetTempo { bpm } => {
                if !bpm.is_finite() || bpm <= 0.0 {
                    return Err(Error("Tempo must be a positive finite BPM value".into()));
                }
                if bpm != self.tempo_bpm && !self.timing.is_empty() {
                    let mut events = self.tempo_events();
                    events[0].bpm = bpm;
                    self.apply_tempo_events(events)?;
                } else if bpm != self.tempo_bpm {
                    // Beat position = frames * BPM / (sample rate * 60).
                    // Audio lengths stay fixed. MIDI ranges scale with their beat-timed notes.
                    let ratio = f64::from(self.tempo_bpm) / f64::from(bpm);
                    let checked_frame = |frame: f64| {
                        // u64::MAX rounds up to 2^64 as f64. Reject before casting.
                        if !frame.is_finite() || frame < 0.0 || frame >= u64::MAX as f64 {
                            return Err(Error("Tempo change exceeds timeline bounds".into()));
                        }
                        Ok(frame as u64)
                    };
                    for track in &mut self.tracks {
                        for clip in &mut track.clips {
                            if matches!(track.kind, TrackKind::Midi | TrackKind::Beat) {
                                clip.length_frames =
                                    checked_frame((clip.length_frames as f64 * ratio).round())?;
                                timing::retime_pattern_source(clip, ratio, checked_frame)?;
                            }
                            clip.start_frame =
                                checked_frame((clip.start_frame as f64 * ratio).round())?;
                        }
                    }
                    timing::retime_pattern_assets(
                        &mut self.assets,
                        self.sample_rate_hz,
                        bpm,
                        checked_frame,
                    )?;
                    self.bound_retimed_midi_sources()?;
                    for marker in &mut self.markers {
                        let end = marker
                            .length_frames
                            .map(|length| {
                                marker
                                    .start_frame
                                    .checked_add(length)
                                    .ok_or_else(|| Error("Section exceeds timeline bounds".into()))
                            })
                            .transpose()?;
                        marker.start_frame =
                            checked_frame((marker.start_frame as f64 * ratio).round())?;
                        marker.length_frames = end
                            .map(|end| {
                                checked_frame((end as f64 * ratio).round()).and_then(|end| {
                                    end.checked_sub(marker.start_frame)
                                        .filter(|length| *length > 0)
                                        .ok_or_else(|| {
                                            Error("Tempo edit makes a section empty".into())
                                        })
                                })
                            })
                            .transpose()?;
                    }
                    let region = &mut self.transport.r#loop;
                    // Match ruler snapping: fractional beat boundaries must not land
                    // in the preceding beat in the selection monitor.
                    region.start_frame = checked_frame((region.start_frame as f64 * ratio).ceil())?;
                    region.end_frame = checked_frame((region.end_frame as f64 * ratio).ceil())?;
                    self.tempo_bpm = bpm;
                }
            }
            Edit::SetMidiOptions { track_id, options } => {
                let track = self
                    .tracks
                    .iter_mut()
                    .find(|t| t.id == track_id)
                    .ok_or_else(|| Error("Track not found".into()))?;
                if track.kind != TrackKind::Midi {
                    return Err(Error("MIDI options require a MIDI track".into()));
                }
                options.validate()?;
                track.midi_options = options;
            }
            Edit::SetTrackName { track_id, name } => {
                if name.trim().is_empty() || name.chars().any(char::is_control) {
                    return Err(Error(
                        "Track name must contain text and no control characters".into(),
                    ));
                }
                self.tracks
                    .iter_mut()
                    .find(|track| track.id == track_id)
                    .ok_or_else(|| Error("Track not found".into()))?
                    .name = name;
            }
            Edit::SetTrackMuted { track_id, muted } => {
                self.tracks
                    .iter_mut()
                    .find(|track| track.id == track_id)
                    .ok_or_else(|| Error("Track not found".into()))?
                    .muted = muted;
            }
            Edit::SetTrackSoloed { track_id, soloed } => {
                self.tracks
                    .iter_mut()
                    .find(|track| track.id == track_id)
                    .ok_or_else(|| Error("Track not found".into()))?
                    .soloed = soloed;
            }
            Edit::SetTrackColor { track_id, color } => {
                self.tracks
                    .iter_mut()
                    .find(|t| t.id == track_id)
                    .ok_or_else(|| Error("Track not found".into()))?
                    .color = color;
            }
            Edit::SetClipColor { clip_id, color } => {
                self.clip_mut(clip_id)?.color = color;
            }
            Edit::SetClipName { clip_id, name } => {
                self.clip_mut(clip_id)?.name = clip_name(&name)?.to_owned();
            }
            Edit::Bounce { request, outputs } => {
                *self = self.bounced(&request, outputs)?;
            }
            Edit::SetClipMuted { clip_id, muted } => {
                self.clip_mut(clip_id)?.muted = muted;
            }
            Edit::ReverseClip(clip_id) => {
                self.clip_mut(clip_id)?.reverse_audio();
            }
            Edit::SetClipChannels { clip_id, channels } => {
                self.clip_mut(clip_id)?.channels = channels;
            }
            Edit::SetClipGain { clip_id, gain_db } => {
                self.clip_mut(clip_id)?.gain_db = gain_db;
            }
            Edit::SetClipFades { clip_id, fades } => {
                self.set_clip_fades(clip_id, fades)?;
            }
            Edit::SetClipTranspose { clip_id, transpose } => {
                self.clip_mut(clip_id)?.transpose = transpose;
            }
            Edit::DeleteTrack(id) => {
                if let Ok(range) = self.track_subtree(id) {
                    self.tracks.drain(range);
                }
                let ids: std::collections::HashSet<_> = self.tracks.iter().map(|t| t.id).collect();
                for t in &mut self.tracks {
                    t.sends.retain(|s| ids.contains(&s.return_id));
                }
            }
            Edit::DuplicateTrack {
                track_id,
                new_track_id,
            } => {
                self.check_hosted_track_copy(&[track_id])?;
                if self
                    .tracks
                    .iter()
                    .any(|t| t.id == track_id && t.kind == TrackKind::Group)
                {
                    self.duplicate_group(track_id, new_track_id)?;
                    return Ok(());
                }
                let index = self
                    .tracks
                    .iter()
                    .position(|track| track.id == track_id)
                    .ok_or_else(|| Error("Track not found".into()))?;
                let copy =
                    track_groups::duplicate_track_settings(&self.tracks[index], new_track_id);
                self.tracks.insert(index + 1, copy);
            }
            Edit::ReorderTrack { track_id, index } => {
                if index >= self.tracks.len() {
                    return Err(Error("Track position is out of bounds".into()));
                }
                let parent = self
                    .tracks
                    .iter()
                    .find(|t| t.id == track_id)
                    .ok_or_else(|| Error("Track not found".into()))?
                    .group_id;
                self.move_track(track_id, parent, index)?;
            }
            Edit::DeleteClip(id) => {
                for t in &mut self.tracks {
                    t.clips.retain(|c| c.id != id);
                }
            }
            Edit::InsertClip { track_id, clip } => {
                self.tracks
                    .iter_mut()
                    .find(|track| track.id == track_id)
                    .ok_or_else(|| Error("Track not found".into()))?
                    .clips
                    .push(clip);
            }
            Edit::Place {
                clip_id,
                track_id,
                start,
                offset,
                length,
                repeat,
            } => {
                let c = self
                    .tracks
                    .iter_mut()
                    .find_map(|t| {
                        t.clips
                            .iter()
                            .position(|c| c.id == clip_id)
                            .map(|i| t.clips.remove(i))
                    })
                    .ok_or_else(|| Error("Clip not found".into()))?;
                let target = self
                    .tracks
                    .iter_mut()
                    .find(|t| t.id == track_id)
                    .ok_or_else(|| Error("Track not found".into()))?;
                target.clips.push(Clip {
                    start_frame: start,
                    source_offset_frame: offset,
                    length_frames: length,
                    repeat,
                    ..c
                });
            }
            Edit::Split { clip_id, at } => {
                let source_advance = self
                    .tracks
                    .iter()
                    .flat_map(|t| &t.clips)
                    .find(|c| c.id == clip_id)
                    .map(|c| {
                        if self
                            .assets
                            .iter()
                            .any(|a| a.id == c.asset_id && !a.is_audio())
                        {
                            self.midi_reference_position(c, at)
                        } else {
                            at.saturating_sub(c.start_frame)
                        }
                    })
                    .unwrap_or(0);
                let t = self
                    .tracks
                    .iter_mut()
                    .find(|t| t.clips.iter().any(|c| c.id == clip_id))
                    .ok_or_else(|| Error("Clip not found".into()))?;
                let c = t.clips.iter_mut().find(|c| c.id == clip_id).unwrap();
                if at <= c.start_frame || at >= c.end() {
                    return Err(Error("Split must be inside the clip".into()));
                }
                let left_len = at - c.start_frame;
                let mut right = Clip {
                    id: Id::new_v4(),
                    start_frame: at,
                    source_offset_frame: if c.repeat.is_some() || c.reversed {
                        c.source_offset_frame
                    } else {
                        c.source_offset_frame + source_advance
                    },
                    length_frames: c.length_frames - left_len,
                    repeat: c
                        .repeat
                        .map(|repeat| repeat.shifted(i128::from(source_advance))),
                    ..c.clone()
                };
                if c.reversed && c.repeat.is_none() {
                    c.source_offset_frame += c.length_frames - left_len;
                }
                c.length_frames = left_len;
                if c.fades.fade_out.inherit_source {
                    c.fades.fade_out = Default::default();
                }
                if right.fades.fade_in.inherit_source {
                    right.fades.fade_in = Default::default();
                }
                t.clips.push(right);
            }
        }
        Ok(())
    }
}

#[derive(Clone, Debug)]
pub enum Edit {
    SetHosted {
        unit_id: Id,
        settings: Box<HostedSettings>,
    },
    SetMarkers {
        markers: Vec<ArrangementMarker>,
    },
    SetTempoEvents {
        events: Vec<TempoEvent>,
    },
    SetSignatureEvents {
        events: Vec<SignatureEvent>,
    },

    Bounce {
        request: BounceRequest,
        outputs: Vec<BounceOutput>,
    },
    AddReturn {
        track_id: Id,
        name: String,
    },
    SetTrackSends {
        track_id: Id,
        sends: Vec<TrackSend>,
    },
    ReorderReturns {
        return_ids: Vec<Id>,
    },
    Beat {
        track_id: Id,
        edit: BeatEdit,
    },
    ReplaceBeatPattern {
        clip_id: Id,
        pattern: BeatPattern,
    },
    GroupTracks {
        track_ids: Vec<Id>,
        group_id: Id,
        name: String,
    },
    UngroupTrack {
        track_id: Id,
    },
    MoveTracks {
        track_ids: Vec<Id>,
        group_id: Option<Id>,
        index: usize,
    },
    MoveTrack {
        track_id: Id,
        group_id: Option<Id>,
        index: usize,
    },
    SetGroupCollapsed {
        track_id: Id,
        collapsed: bool,
    },
    /// Move or copy one installed component within an instrument, remapping references atomically.
    TransferInstrumentComponent {
        track_id: Id,
        source: Id,
        destination: Id,
        /// Final source-strip index for oscillator transfers; otherwise a visible destination unit index.
        destination_index: Option<usize>,
        component: InstrumentComponent,
        duplicate: bool,
    },
    SetMasterEffects {
        effects: Vec<EffectInstance>,
        compact: bool,
    },
    SetLayerEffects {
        track_id: Id,
        layer_id: Id,
        effects: Vec<EffectInstance>,
        compact: bool,
    },
    SetEffects {
        track_id: Id,
        effects: Vec<EffectInstance>,
        compact: bool,
    },
    ResizeMidiPattern {
        clip_id: Id,
        start_tick: i64,
        end_tick: i64,
    },
    ReplaceMidiPattern {
        clip_id: Id,
        pattern: MidiPattern,
    },
    SetInstrument {
        track_id: Id,
        instrument: Option<InstrumentSettings>,
    },
    RemoveInstrumentLayers {
        track_id: Id,
        layers: Vec<Id>,
    },
    /// Apply all commands and validate the final state as one transaction.
    Batch(Vec<Edit>),
    /// Place clips with priority over existing ranges, trimming/splitting neighbors.
    OverwriteClips(Vec<ClipPlacement>),
    /// Resize existing clips and trim or remove intersecting neighbors atomically.
    ResizeClips {
        clips: Vec<Clip>,
        edge: ClipEdge,
    },
    /// Move a touching waveform boundary and trim the remaining selected clips.
    TrimBoundary {
        clip_id: Id,
        selected: Vec<Id>,
        edge: ClipEdge,
        delta: i128,
    },
    /// Apply stretch metadata and trim/remove intersecting neighbors atomically.
    StretchClips {
        clips: Vec<Clip>,
        edge: ClipEdge,
    },
    /// Change musical display and click grouping without retiming content.
    SetTimeSignature {
        signature: TimeSignature,
    },
    /// Retain clip start beat positions, rounding to the nearest sample frame.
    /// Scale loop-selection endpoints too, rounding up as with ruler snapping.
    /// Audio lengths stay unchanged; MIDI ranges retain their beat timing.
    /// Final overlap/bounds validation is transactional.
    SetTempo {
        bpm: f32,
    },
    SetMidiOptions {
        track_id: Id,
        options: MidiOptions,
    },
    SetTrackName {
        track_id: Id,
        name: String,
    },
    SetTrackMuted {
        track_id: Id,
        muted: bool,
    },
    SetTrackSoloed {
        track_id: Id,
        soloed: bool,
    },
    SetTrackColor {
        track_id: Id,
        color: RgbColor,
    },
    SetClipColor {
        clip_id: Id,
        color: Option<RgbColor>,
    },
    SetClipName {
        clip_id: Id,
        name: String,
    },
    SetClipMuted {
        clip_id: Id,
        muted: bool,
    },
    ReverseClip(Id),
    SetClipChannels {
        clip_id: Id,
        channels: ClipChannels,
    },
    SetClipGain {
        clip_id: Id,
        gain_db: f32,
    },
    SetClipFades {
        clip_id: Id,
        fades: ClipFades,
    },
    SetClipTranspose {
        clip_id: Id,
        transpose: i8,
    },
    DeleteTrack(Id),
    /// Insert an empty copy after the original, retaining all track settings.
    DuplicateTrack {
        track_id: Id,
        new_track_id: Id,
    },
    /// Move a whole track to a zero-based position in the resulting track order.
    ReorderTrack {
        track_id: Id,
        index: usize,
    },
    DeleteClip(Id),
    InsertClip {
        track_id: Id,
        clip: Clip,
    },
    Place {
        clip_id: Id,
        track_id: Id,
        start: u64,
        offset: u64,
        length: u64,
        repeat: Option<ClipLoop>,
    },
    Split {
        clip_id: Id,
        at: u64,
    },
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn track_duplication_preserves_settings_and_order_and_rolls_back_invalid_groups() {
        let mut project = Project::default();
        let first = project.add_track().unwrap();
        let second = project.add_track().unwrap();
        let third = project.add_track().unwrap();
        project.tracks[0].name = "Bass".into();
        project.tracks[0].color = RgbColor { r: 3, g: 4, b: 5 };
        project.tracks[0].gain_db = -7.5;
        project.tracks[0].pan = -0.25;
        project.tracks[0].muted = true;
        project.tracks[2].soloed = true;
        let originals = project.tracks.clone();
        let copies = [Id::new_v4(), Id::new_v4()];
        project
            .edit(Edit::Batch(vec![
                Edit::DuplicateTrack {
                    track_id: third,
                    new_track_id: copies[1],
                },
                Edit::DuplicateTrack {
                    track_id: first,
                    new_track_id: copies[0],
                },
            ]))
            .unwrap();
        assert_eq!(
            project
                .tracks
                .iter()
                .map(|track| track.id)
                .collect::<Vec<_>>(),
            [first, copies[0], second, third, copies[1]]
        );
        for (source, copy) in [(0, 1), (2, 4)] {
            let mut expected = originals[source].clone();
            expected.id = project.tracks[copy].id;
            expected.clips.clear();
            assert_eq!(
                format!("{:?}", project.tracks[copy]),
                format!("{expected:?}")
            );
        }
        let before = format!("{project:?}");
        for (track_id, new_track_id) in [
            (Id::new_v4(), Id::new_v4()),
            (third, first),
            (third, project.project_id),
        ] {
            assert!(
                project
                    .edit(Edit::Batch(vec![
                        Edit::DuplicateTrack {
                            track_id: first,
                            new_track_id: Id::new_v4()
                        },
                        Edit::DuplicateTrack {
                            track_id,
                            new_track_id
                        },
                    ]))
                    .is_err()
            );
            assert_eq!(format!("{project:?}"), before);
        }
    }
    #[test]
    fn mute_and_solo_group_commands_are_atomic() {
        let mut project = Project::default();
        let first = project.add_track().unwrap();
        let second = project.add_track().unwrap();
        project
            .edit(Edit::Batch(vec![
                Edit::SetTrackMuted {
                    track_id: first,
                    muted: true,
                },
                Edit::SetTrackSoloed {
                    track_id: second,
                    soloed: true,
                },
            ]))
            .unwrap();
        assert!(project.tracks[0].muted);
        assert!(project.tracks[1].soloed);
        assert!(!project.tracks[0].soloed && !project.tracks[1].muted);
        let before = format!("{project:?}");
        for invalid_solo in [false, true] {
            let invalid = if invalid_solo {
                Edit::SetTrackSoloed {
                    track_id: Id::new_v4(),
                    soloed: true,
                }
            } else {
                Edit::SetTrackMuted {
                    track_id: Id::new_v4(),
                    muted: true,
                }
            };
            assert!(
                project
                    .edit(Edit::Batch(vec![
                        Edit::SetTrackMuted {
                            track_id: first,
                            muted: false
                        },
                        invalid
                    ]))
                    .is_err()
            );
            assert_eq!(format!("{project:?}"), before);
        }
    }
    #[test]
    fn stretch_scales_offsets_and_repeats_and_can_return_to_original_duration() {
        let clip = Clip {
            channels: Default::default(),
            fades: Default::default(),
            reversed: false,
            muted: false,
            id: Id::nil(),
            asset_id: Id::nil(),
            name: "Trimmed".into(),
            color: None,
            start_frame: 100,
            source_offset_frame: 200,
            length_frames: 100,
            repeat: Some(ClipLoop {
                length_frames: 40,
                phase_frame: 10,
            }),
            stretch: None,
            gain_db: 0.0,
            transpose: 0,
        };
        let longer = clip.stretched_to(0, 200).unwrap();
        assert_eq!(longer.source_offset_frame, 400);
        assert_eq!(
            longer.repeat,
            Some(ClipLoop {
                length_frames: 80,
                phase_frame: 20
            })
        );
        assert_eq!(longer.source_length(1000), Some(2000));
        assert_eq!(longer.stretch, ClipStretch::new(1, 2));
        let restored = longer.stretched_to(100, 100).unwrap();
        assert_eq!(restored.stretch, None);
        assert_eq!(restored.source_offset_frame, clip.source_offset_frame);
        assert_eq!(restored.repeat, clip.repeat);
        assert!(clip.stretched_to(0, 12).is_none());
        assert!(clip.stretched_to(0, 801).is_none());
        assert!(clip.stretched_to(0, 0).is_none());
        assert!(
            !ClipStretch {
                source_frames: 0,
                output_frames: 1
            }
            .valid()
        );
        assert_eq!(
            ClipStretch {
                source_frames: 1,
                output_frames: u64::MAX
            }
            .scale(2),
            None
        );
    }
    #[test]
    fn restoring_source_trimming_restores_the_base_and_preserves_partial_audio_ranges() {
        for (length, phase, restored) in [
            (10, 0, true),
            (10, 3, true),
            (7, 3, true),
            (8, 3, false),
            (13, 0, false),
        ] {
            let mut clip = Clip {
                channels: Default::default(),
                fades: Default::default(),
                reversed: false,
                muted: false,
                stretch: None,
                id: Id::nil(),
                asset_id: Id::nil(),
                name: "Trimmed".into(),
                color: None,
                start_frame: 20,
                source_offset_frame: 100,
                length_frames: length,
                repeat: Some(ClipLoop {
                    length_frames: 10,
                    phase_frame: phase,
                }),
                gain_db: 0.0,
                transpose: 0,
            };
            let before = clip.clone();
            clip.restore_source_range();
            assert_eq!(clip.repeat.is_none(), restored);
            assert_eq!(clip.start_frame, before.start_frame);
            assert_eq!(clip.length_frames, before.length_frames);
            assert_eq!(
                clip.source_offset_frame,
                100 + if restored && length < 10 { phase } else { 0 }
            );
            for local in 0..length {
                assert_eq!(
                    clip.source_frame(local),
                    if length == 10 {
                        100 + local
                    } else {
                        before.source_frame(local)
                    }
                );
            }
            let offset = clip.source_offset_frame;
            clip.restore_source_range();
            assert_eq!(clip.source_offset_frame, offset);
        }
    }

    #[test]
    fn clip_loop_phase_wraps_in_both_directions_without_overflow() {
        let repeat = ClipLoop {
            length_frames: 4,
            phase_frame: 3,
        };
        assert_eq!(
            (0..8).map(|n| repeat.position(n)).collect::<Vec<_>>(),
            [3, 0, 1, 2, 3, 0, 1, 2]
        );
        assert_eq!(repeat.shifted(-6).phase_frame, 1);
        assert_eq!(repeat.shifted(10).phase_frame, 1);
        let large = ClipLoop {
            length_frames: u64::MAX,
            phase_frame: u64::MAX - 1,
        };
        assert_eq!(large.position(1), 0);
        assert_eq!(large.position(u64::MAX), u64::MAX - 1);
        assert_eq!(large.shifted(i128::MAX).phase_frame, (u64::MAX - 1) / 2 - 1);
        assert!(large.shifted(i128::MIN).phase_frame < large.length_frames);
    }

    #[test]
    fn tempo_must_be_positive_and_finite() {
        let mut project = Project::default();
        for value in [0.0, -1.0, f32::NAN, f32::INFINITY] {
            project.tempo_bpm = value;
            assert!(project.validate().is_err());
        }
        project.tempo_bpm = 123.45;
        project.validate().unwrap();
    }
    #[test]
    fn new_tracks_cycle_material_400_colors_without_recoloring_existing_tracks() {
        let mut project = Project::default();
        for index in 0..34 {
            project.add_track().unwrap();
            assert_eq!(
                project.tracks[index].color,
                DEFAULT_TRACK_COLORS[index % 16]
            );
        }
        assert_eq!(
            project.tracks[0].color,
            RgbColor {
                r: 255,
                g: 112,
                b: 67
            }
        );
        assert_eq!(
            project.tracks[1].color,
            RgbColor {
                r: 255,
                g: 167,
                b: 38
            }
        );
        assert_eq!(
            project.tracks[15].color,
            RgbColor {
                r: 239,
                g: 83,
                b: 80
            }
        );
        project.tracks[0].color = RgbColor { r: 3, g: 4, b: 5 };
        let removed = project.tracks[4].id;
        let before = project
            .tracks
            .iter()
            .filter(|t| t.id != removed)
            .map(|t| (t.id, t.color))
            .collect::<Vec<_>>();
        project.edit(Edit::DeleteTrack(removed)).unwrap();
        project.add_track().unwrap();
        assert_eq!(
            project.tracks.last().unwrap().color,
            default_track_color(33)
        );
        assert_eq!(
            project.tracks[..33]
                .iter()
                .map(|t| (t.id, t.color))
                .collect::<Vec<_>>(),
            before
        );
        project.validate().unwrap();
    }

    #[test]
    fn many_tracks_validate_and_solo_overrides_mute() {
        let mut p = Project::default();
        for _ in 0..32 {
            p.add_track().unwrap();
        }
        assert_eq!(p.tracks.len(), 32);
        p.validate().unwrap();
        p.tracks[0].muted = true;
        p.tracks[0].soloed = true;
        assert!(p.audible(&p.tracks[0]));
        assert!(p.tracks[1..].iter().all(|t| !p.audible(t)));
    }

    #[test]
    fn clip_settings_persist_and_reject_invalid_values() {
        let mut project = Project::default();
        project.add_track().unwrap();
        let asset_id = Id::new_v4();
        project.assets.push(Asset {
            midi_pattern: None,
            rendered_audio: None,
            compound_audio: None,
            beat_pattern: None,
            id: asset_id,
            name: "Take".into(),
            source: Source {
                kind: "external".into(),
                path: "/music/take.wav".into(),
                storage: None,
                path_kind: "absolute".into(),
            },
            source_metadata: SourceMetadata {
                sample_rate_hz: 48_000,
                channels: 2,
                sample_format: "ieee_float".into(),
                bits_per_sample: 32,
            },
            decoded_frame_count: 1000,
        });
        let clip_id = Id::new_v4();
        project.tracks[0].clips.push(Clip {
            channels: Default::default(),
            fades: Default::default(),
            reversed: false,
            muted: false,
            id: clip_id,
            asset_id,
            name: "Take".into(),
            color: None,
            start_frame: 0,
            source_offset_frame: 0,
            length_frames: 1000,
            repeat: None,
            stretch: None,
            gain_db: 0.0,
            transpose: 0,
        });
        let saved = serde_json::to_string(&project.tracks[0].clips[0]).unwrap();
        assert!(!saved.contains("gain_db"));
        assert!(!saved.contains("transpose"));
        let restored: Clip = serde_json::from_str(&saved).unwrap();
        assert_eq!(restored.gain_db, 0.0);
        assert_eq!(restored.transpose, 0);
        project
            .edit(Edit::SetClipName {
                clip_id,
                name: "  Lead  ".into(),
            })
            .unwrap();
        project
            .edit(Edit::SetClipGain {
                clip_id,
                gain_db: -6.0,
            })
            .unwrap();
        project
            .edit(Edit::SetClipTranspose {
                clip_id,
                transpose: 12,
            })
            .unwrap();
        let clip = &project.tracks[0].clips[0];
        assert_eq!(clip.name, "Lead");
        assert_eq!(clip.gain_db, -6.0);
        assert_eq!(clip.transpose, 12);
        let saved = serde_json::to_string(clip).unwrap();
        let legacy = saved
            .replace(",\"gain_db\":-6.0", "")
            .replace(",\"transpose\":12", "");
        let restored: Clip = serde_json::from_str(&legacy).unwrap();
        assert_eq!(restored.gain_db, 0.0);
        assert_eq!(restored.transpose, 0);
        assert!(
            project
                .edit(Edit::SetClipName {
                    clip_id,
                    name: " \n ".into(),
                })
                .is_err()
        );
        assert!(
            project
                .edit(Edit::SetClipGain {
                    clip_id,
                    gain_db: 60.5,
                })
                .is_err()
        );
        assert!(
            project
                .edit(Edit::SetClipTranspose {
                    clip_id,
                    transpose: 49,
                })
                .is_err()
        );
        assert_eq!(project.tracks[0].clips[0].name, "Lead");
        assert_eq!(project.tracks[0].clips[0].gain_db, -6.0);
        assert_eq!(project.tracks[0].clips[0].transpose, 12);
    }
}
