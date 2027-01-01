use daw_core::{Clip, CompiledAudioTrack, Id, linear_gain};
use daw_media::{AudioData, PEAK_BLOCK_FRAMES};
use daw_project::Session;
use serde::Serialize;
use std::{collections::HashMap, ffi::CString, sync::Arc};

type Peak = [f32; 2];
type StereoPeak = [Peak; 2];
const MAX_BINS: usize = 768;

#[derive(Serialize)]
pub(super) struct Waveform {
    frame_count: u64,
    channels: Vec<Vec<Peak>>,
}

pub(super) fn source(audio: &AudioData, cancelled: &impl Fn() -> bool) -> Option<Waveform> {
    let source = audio.peaks.as_slice();
    let bins = source.len().min(MAX_BINS);
    if bins == 0 {
        return None;
    }
    let channel_count = usize::from(audio.metadata.channels).clamp(1, 2);
    let mut channels: Vec<_> = (0..channel_count)
        .map(|_| Vec::with_capacity(bins))
        .collect();
    for bin in 0..bins {
        if cancelled() {
            return None;
        }
        let start = bin * source.len() / bins;
        let end = (bin + 1) * source.len() / bins;
        for (channel, output) in channels.iter_mut().enumerate() {
            let peak = source[start..end]
                .iter()
                .fold([0.0_f32; 2], |[min, max], block| {
                    [min.min(block[channel][0]), max.max(block[channel][1])]
                });
            output.push(peak);
        }
    }
    Some(Waveform {
        frame_count: audio.frame_count(),
        channels,
    })
}

/// Reduce the source peaks prepared by the shared project loader. This does
/// not reopen the source or read PCM from streamed audio.
pub(super) fn snapshot(session: &Session, cancelled: &impl Fn() -> bool) -> Option<CString> {
    let mut waveforms = HashMap::new();
    for (id, audio) in &session.audio {
        if let Some(waveform) = source(audio, cancelled) {
            waveforms.insert(*id, waveform);
        }
        if cancelled() {
            return None;
        }
    }
    for (id, view) in &session.compound_views {
        if waveforms.contains_key(id) {
            continue;
        }
        let Some(asset) = session.project.audio_asset(*id) else {
            continue;
        };
        let frames = asset.decoded_frame_count;
        let bins = frames.min(MAX_BINS as u64) as usize;
        let mut channels: Vec<_> = (0..2).map(|_| Vec::with_capacity(bins)).collect();
        for bin in 0..bins {
            if cancelled() {
                return None;
            }
            let edge = |index: usize| (u128::from(frames) * index as u128 / bins as u128) as u64;
            let peak = compound_extrema(session, view, edge(bin), edge(bin + 1), 0);
            for (output, channel) in channels.iter_mut().zip(peak) {
                output.push(channel);
            }
        }
        waveforms.insert(
            *id,
            Waveform {
                frame_count: frames,
                channels,
            },
        );
    }
    serde_json::to_vec(&waveforms)
        .ok()
        .and_then(|bytes| CString::new(bytes).ok())
}

// Query the prepared sparse source in bounded bins. Gaps stay at zero and
// repeated members use at most two source windows, without rendering PCM.
fn compound_extrema(
    session: &Session,
    view: &CompiledAudioTrack,
    start: u64,
    end: u64,
    depth: usize,
) -> StereoPeak {
    let mut result = [[0.0; 2]; 2];
    let clips = &view.track.clips;
    let first = clips.partition_point(|clip| clip.end() <= start);
    for (index, clip) in clips
        .iter()
        .enumerate()
        .skip(first)
        .take_while(|(_, clip)| clip.start_frame < end)
    {
        if clip.muted {
            continue;
        }
        let from = start.max(clip.start_frame);
        let to = end.min(clip.end());
        let local = from - clip.start_frame;
        let mut peak = member_extrema(session, clip, local, to - from, depth + 1);
        if clip.channels.swapped {
            peak.swap(0, 1);
        }
        let mut gain = linear_gain(clip.gain_db);
        for envelope in &view.envelopes[index] {
            gain *= envelope.fades.gain(
                envelope.offset + local,
                envelope.length_frames,
                session.project.sample_rate_hz,
            );
        }
        for (channel, enabled) in [clip.channels.left, clip.channels.right]
            .into_iter()
            .enumerate()
        {
            if enabled {
                let [mut min, mut max] = peak[channel];
                if clip.channels.inverted {
                    [min, max] = [-max, -min];
                }
                result[channel] = union(result[channel], [min * gain, max * gain]);
            }
        }
    }
    result
}

fn member_extrema(
    session: &Session,
    clip: &Clip,
    local: u64,
    count: u64,
    depth: usize,
) -> StereoPeak {
    if depth >= 64 {
        return [[0.0; 2]; 2];
    }
    let audio = session.audio_for_clip(clip);
    let mut result = [[0.0; 2]; 2];
    for (start, count) in clip.source_windows(local, count) {
        if count == 0 {
            continue;
        }
        let end = start.saturating_add(count);
        let peak = if let Some(audio) = audio {
            source_extrema(audio, start, end)
        } else if let Some(view) = session.compound_views.get(&clip.asset_id) {
            let (start, end) = clip.stretch.map_or((start, end), |stretch| {
                (
                    stretch.original_frame(start),
                    stretch.original_frame(end - 1).saturating_add(1),
                )
            });
            compound_extrema(session, view, start, end, depth)
        } else {
            [[0.0; 2]; 2]
        };
        for (result, peak) in result.iter_mut().zip(peak) {
            *result = union(*result, peak);
        }
    }
    result
}

fn source_extrema(audio: &AudioData, start: u64, end: u64) -> StereoPeak {
    let block = PEAK_BLOCK_FRAMES as u64;
    let start = start / block;
    let end = end.min(audio.frame_count()).div_ceil(block);
    audio
        .peaks
        .iter()
        .skip(start as usize)
        .take(end.saturating_sub(start) as usize)
        .fold([[0.0; 2]; 2], |extrema, peak| {
            [union(extrema[0], peak[0]), union(extrema[1], peak[1])]
        })
}

fn union(a: Peak, b: Peak) -> Peak {
    [a[0].min(b[0]), a[1].max(b[1])]
}

/// Retain shared sample buffers, never a playback session or its devices.
/// The worker replaces this index on project edits. Readers release the
/// publication lock before inspecting any samples.
pub(super) struct EditorSources {
    audio: HashMap<Id, AudioData>,
    prepared: daw_media::ClipAudioCache,
    compounds: HashMap<Id, Arc<CompiledAudioTrack>>,
    engine: daw_core::StretchEngine,
    sample_rate_hz: u32,
}

impl EditorSources {
    // Most project revisions only change controls or placement. Each prepared
    // buffer owns immutable peaks, shared by clones of the same source.
    pub fn matches(&self, session: &Session) -> bool {
        self.engine == session.project.stretch_engine
            && self.sample_rate_hz == session.project.sample_rate_hz
            && self.audio.len() == session.audio.len()
            && self.prepared.len() == session.stretched_audio.len()
            && self.compounds.len() == session.compound_views.len()
            && self.audio.iter().all(|(id, data)| {
                session
                    .audio
                    .get(id)
                    .is_some_and(|current| Arc::ptr_eq(&current.peaks, &data.peaks))
            })
            && self.prepared.iter().all(|(key, data)| {
                session
                    .stretched_audio
                    .get(key)
                    .is_some_and(|current| Arc::ptr_eq(&current.audio.peaks, &data.audio.peaks))
            })
            && self.compounds.iter().all(|(id, view)| {
                session
                    .compound_views
                    .get(id)
                    .is_some_and(|current| Arc::ptr_eq(current, view))
            })
    }
}

impl From<&Session> for EditorSources {
    fn from(session: &Session) -> Self {
        Self {
            audio: session.audio.clone(),
            prepared: session.stretched_audio.clone(),
            compounds: session.compound_views.clone(),
            engine: session.project.stretch_engine,
            sample_rate_hz: session.project.sample_rate_hz,
        }
    }
}

#[repr(C)]
struct EditorWindow {
    offset: u64,
    length: u64,
    cycle: u64,
    phase: u64,
    source_frames: u64,
    output_frames: u64,
    reversed: bool,
    transpose: i8,
}

#[repr(C)]
struct EditorPeak {
    minimum: f32,
    maximum: f32,
}

/// Safety: Swift supplies a live audio handle, a terminated asset UUID,
/// two writable planes of `count` peaks and one writable pending flag.
#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_audio_editor_columns(
    audio: *const super::TimelineAudio,
    asset: *const std::ffi::c_char,
    window: EditorWindow,
    first: usize,
    frames_per_point: f64,
    count: usize,
    output: *mut EditorPeak,
    pending: *mut bool,
) -> usize {
    use daw_media::waveform::{Sources, column_window, read_extrema};
    let audio = unsafe { &*audio };
    let Some(index) = audio.shared.reading.lock().unwrap().editor_sources.clone() else {
        return 0;
    };
    let Ok(asset_id) = Id::try_parse_ascii(unsafe { std::ffi::CStr::from_ptr(asset) }.to_bytes())
    else {
        return 0;
    };
    if count == 0
        || window
            .offset
            .checked_add(window.cycle.max(window.length))
            .is_none()
        || window.phase >= window.cycle.max(1)
        || !frames_per_point.is_finite()
        || frames_per_point <= 0.0
    {
        return 0;
    }
    let mut clip = Clip::from(&daw_core::SamplerInput {
        asset_id,
        name: String::new(),
        reversed: window.reversed,
        source_offset_frame: window.offset,
        length_frames: window.length,
        repeat: (window.cycle > 0).then_some(daw_core::ClipLoop {
            length_frames: window.cycle,
            phase_frame: window.phase,
        }),
        stretch: daw_core::ClipStretch::new(window.source_frames, window.output_frames),
    });
    clip.transpose = window.transpose;
    let sources = Sources {
        audio: &index.audio,
        prepared: &index.prepared,
        compounds: &index.compounds,
        engine: index.engine,
        sample_rate_hz: index.sample_rate_hz,
    };
    let prepared = daw_media::clip_audio(&clip, sources.audio, sources.prepared, sources.engine);
    let source = prepared.or_else(|| sources.audio.get(&asset_id));
    let channels = match source {
        Some(data) => usize::from(data.metadata.channels).clamp(1, 2),
        None if sources.compounds.contains_key(&asset_id) => 2,
        None => return 0,
    };
    let output = unsafe { std::slice::from_raw_parts_mut(output, channels * count) };
    let mut waiting = false;
    for (channel, plane) in output.chunks_mut(count).enumerate() {
        for (i, peak) in plane.iter_mut().enumerate() {
            let (local, length) = column_window((first + i) as f64, frames_per_point);
            let [minimum, maximum] = if let Some(data) = source {
                let stretch = if prepared.is_none() {
                    clip.stretch
                } else {
                    None
                };
                read_extrema(data, &clip, local, length, channel, stretch, &mut waiting)
            } else {
                sources.compound_clip_extrema(&clip, local, length, channel, 0, &mut waiting)
            };
            *peak = EditorPeak { minimum, maximum };
        }
    }
    unsafe { *pending = waiting && frames_per_point < PEAK_BLOCK_FRAMES as f64 };
    channels
}
