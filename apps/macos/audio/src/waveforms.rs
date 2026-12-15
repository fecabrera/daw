use daw_core::{Clip, CompiledAudioTrack, linear_gain};
use daw_media::{AudioData, PEAK_BLOCK_FRAMES};
use daw_project::Session;
use serde::Serialize;
use std::{collections::HashMap, ffi::CString};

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
