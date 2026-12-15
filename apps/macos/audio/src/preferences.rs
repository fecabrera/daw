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
