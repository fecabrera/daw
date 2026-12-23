use daw_output::{AudioSettings, PerformanceSnapshot, discover_devices};
use daw_project::{Session, SessionHistory};
use serde::Deserialize;
use std::{
    ffi::{CStr, CString, c_char},
    path::Path,
    ptr,
};

#[derive(Default, Deserialize)]
#[serde(default)]
pub(super) struct Preferences {
    pub(super) devices: AudioSettings,
    pub(super) quality: Option<Quality>,
    pub(super) midi: crate::midi::Preferences,
    pub(super) recovery_root: Option<std::path::PathBuf>,
    pub(super) playback: Playback,
}

#[derive(Clone, Copy, Default, Deserialize)]
#[serde(default)]
pub(super) struct Playback {
    pub seek: daw_output::PlaybackSeek,
    pub cache: daw_engine::CacheProfile,
    pub integrated: bool,
}

#[derive(Clone, Copy, Deserialize)]
pub(super) struct Quality {
    sample_rate_hz: u32,
    buffer_size_frames: u32,
}

impl Quality {
    pub(super) fn into_audio_quality(self) -> daw_core::AudioQuality {
        daw_core::AudioQuality {
            sample_rate_hz: self.sample_rate_hz,
            buffer_size_frames: self.buffer_size_frames,
            ..Default::default()
        }
    }
}

pub(super) fn open_session(manifest: &Path, quality: Option<Quality>) -> Result<Session, String> {
    let mut session = Session::open_document_from_manifest(manifest)
        .map_err(|e| e.to_string())?
        .into_editor_session();
    if let Some(quality) = quality {
        session.project = session
            .project
            .with_audio_settings(quality.sample_rate_hz, quality.buffer_size_frames)
            .map_err(|e| e.to_string())?;
    }
    Ok(session)
}

fn export(result: serde_json::Value) -> *mut c_char {
    CString::new(result.to_string()).map_or(ptr::null_mut(), CString::into_raw)
}

pub(super) fn memory_details(
    session: &Session,
    history: &SessionHistory,
    performance: Option<PerformanceSnapshot>,
    cache: daw_engine::CacheProfile,
) -> CString {
    let history = history.memory_usage();
    let performance = performance.map(|stats| {
        let cache = stats.cache_memory;
        serde_json::json!({
            "output_bytes": stats.output_renderer_bytes,
            "activation_ms": stats.max_request_to_activation_ns as f64 / 1_000_000.0,
            "model_bytes": cache[0], "schedule_bytes": cache[1], "dsp_bytes": cache[2],
            "checkpoint_bytes": cache[3], "warm_cursor_bytes": cache[4],
            "checkpoints": cache[5], "parallel_bytes": cache[8],
        })
    });
    let report = serde_json::json!({
        "profile": cache.name(),
        "checkpoint_limit": cache.policy().checkpoint_bytes,
        "model_bytes": daw_engine::prepared_model_bytes(&session.project, &session.audio,
            &session.stretched_audio, &session.sampler_audio),
        "audio_bytes": daw_media::audio_memory_bytes(),
        "audio_limit": daw_media::AUDIO_MEMORY_BUDGET_BYTES,
        "history_model_bytes": history.current_model_bytes.saturating_add(history.saved_model_bytes),
        "retained_model_bytes": history.retained_model_bytes,
        "retained_audio_bytes": history.retained_audio_bytes,
        "performance": performance,
    });
    CString::new(report.to_string()).expect("serialized JSON does not contain null bytes")
}

/// Defaults used by the desktop controls, without opening a device or project.
#[unsafe(no_mangle)]
extern "C" fn timeline_audio_application_defaults() -> *mut c_char {
    use daw_media::{ExportFormat, ExportSettings};
    use daw_project::{NormalizeMode, NormalizeOptions};
    let quality = daw_core::AudioQuality::default();
    let export_settings = ExportSettings::default();
    let normalization = NormalizeOptions::default();
    let accent = daw_theme::AccentColor::default();
    let accent_colors = daw_theme::AccentColor::ALL.map(|color| {
        let key = serde_json::to_value(color).expect("accent has a serialized name");
        (
            key.as_str().unwrap().to_owned(),
            serde_json::json!(color.rgb()),
        )
    });
    let export_rates = ExportFormat::ALL.map(|format| {
        (
            format.extension().to_owned(),
            serde_json::json!(format.export_sample_rates()),
        )
    });
    export(serde_json::json!({
        "audio_quality": quality,
        "sample_rates": daw_core::SAMPLE_RATES,
        "buffer_sizes": daw_core::BUFFER_SIZES,
        "integrated_stretch": daw_core::StretchEngine::default() == daw_core::StretchEngine::INTEGRATED,
        "seek": daw_output::PlaybackSeek::default(),
        "seek_cache": daw_engine::CacheProfile::default(),
        "count_in_bars": daw_core::DEFAULT_COUNT_IN_BARS,
        "count_in_enabled": daw_core::DEFAULT_COUNT_IN_ENABLED,
        "midi_note_split": daw_core::MidiNoteSplit::default(),
        "midi_draw_velocity": daw_core::DEFAULT_DRAW_VELOCITY,
        "editor_audition": daw_core::DEFAULT_EDITOR_AUDITION,
        "accent": accent,
        "accent_colors": serde_json::Map::from_iter(accent_colors),
        "page_frame_enabled": daw_theme::DEFAULT_PAGE_FRAME_ENABLED,
        "page_frame_width": daw_theme::DEFAULT_PAGE_FRAME_WIDTH,
        "page_frame_corners": daw_theme::DEFAULT_PAGE_FRAME_CORNERS,
        "page_frame_width_limits": [
            *daw_theme::PAGE_FRAME_WIDTH_RANGE.start(),
            *daw_theme::PAGE_FRAME_WIDTH_RANGE.end(),
        ],
        "page_frame_corner_limits": [
            *daw_theme::PAGE_FRAME_CORNERS_RANGE.start(),
            *daw_theme::PAGE_FRAME_CORNERS_RANGE.end(),
        ],
        "mixer_fader_height": daw_theme::DEFAULT_MIXER_FADER_HEIGHT,
        "export_format": export_settings.format.extension(),
        "wav_encoding": export_settings.wav_codec.bits(),
        "mp3_bitrate": export_settings.mp3_bitrate.kbps(),
        "aac_bitrate": export_settings.aac_bitrate.kbps(),
        "export_sample_rate": export_settings.sample_rate_hz,
        "export_rates": serde_json::Map::from_iter(export_rates),
        "export_mono": export_settings.channels == daw_media::ExportChannels::Mono,
        "export_include_tail": daw_project::ExportRegion::DEFAULT_INCLUDE_TAIL,
        "normalize_measure": match normalization.mode {
            NormalizeMode::SamplePeak => "sample_peak",
            NormalizeMode::TruePeak => "true_peak",
            NormalizeMode::Integrated => "integrated",
        },
        "normalize_targets": {
            "sample_peak": NormalizeMode::SamplePeak.default_target(),
            "true_peak": NormalizeMode::TruePeak.default_target(),
            "integrated": NormalizeMode::Integrated.default_target(),
        },
        "normalize_allow_increase": normalization.allow_increase,
        "clip_channels": daw_core::ClipChannels::default(),
        "clip_fade": daw_core::ClipFade::default(),
        "fade_midpoint_position": daw_core::ClipFade::default().midpoint_position,
        "timeline_display": daw_core::ProjectDisplay::default(),
    }))
}

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_audio_export_sample_rate(
    format: *const c_char,
    project_rate: u32,
    explicit_rate: u32,
) -> u32 {
    let format_name = unsafe { CStr::from_ptr(format) }.to_bytes();
    let format = daw_media::ExportFormat::ALL
        .into_iter()
        .find(|format| format.extension().as_bytes() == format_name)
        .unwrap_or_default();
    daw_media::ExportSettings {
        format,
        sample_rate_hz: format
            .export_sample_rates()
            .contains(&explicit_rate)
            .then_some(explicit_rate),
        ..Default::default()
    }
    .output_sample_rate(project_rate)
}

#[unsafe(no_mangle)]
extern "C" fn timeline_audio_catalog() -> *mut c_char {
    let (devices, error) = match discover_devices() {
        Ok(devices) => (devices, None),
        Err(error) => (Default::default(), Some(error)),
    };
    let input_channels = devices.inputs.iter().map(|device| serde_json::json!({
        "device": device.id,
        "channels": device.configurations.iter().map(|config| config.channels).max().unwrap_or(1),
    })).collect::<Vec<_>>();
    export(serde_json::json!({
        "input_channels": input_channels,
        "default_input": devices.default_input,
        "outputs": devices.outputs.into_iter().map(|device| device.id).collect::<Vec<_>>(),
        "inputs": devices.inputs.into_iter().map(|device| device.id).collect::<Vec<_>>(),
        "sample_rates": daw_core::SAMPLE_RATES,
        "buffer_sizes": daw_core::BUFFER_SIZES,
        "error": error,
    }))
}

/// Decode a fresh demo with the same defaults used by the playback worker.
#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_audio_demo_manifest(
    manifest: *const c_char,
    sample_rate_hz: u32,
    buffer_size_frames: u32,
) -> *mut c_char {
    let Ok(path) = unsafe { CStr::from_ptr(manifest) }.to_str() else {
        return ptr::null_mut();
    };
    let quality = Quality {
        sample_rate_hz,
        buffer_size_frames,
    };
    open_session(Path::new(path), Some(quality))
        .ok()
        .and_then(|session| serde_json::to_vec(&session.project).ok())
        .and_then(|data| CString::new(data).ok())
        .map_or(ptr::null_mut(), CString::into_raw)
}
