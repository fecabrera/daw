//! Frame-accurate clip previews shared by the desktop editors.
use crate::{AudioData, PEAK_BLOCK_FRAMES, PreviewSample};
use daw_core::Clip;

/// Both editors include the next sample at the column boundary.
pub fn column_window(x: f64, frames_per_point: f64) -> (u64, u64) {
    (
        (x * frames_per_point).max(0.0) as u64,
        (frames_per_point.ceil() as u64).saturating_add(1),
    )
}

/// Inspect a visible timeline window without reading outside the clip's source range.
pub fn extrema(audio: &AudioData, clip: &Clip, local: u64, count: u64, channel: usize) -> [f32; 2] {
    preview_extrema(audio, clip, local, count, channel, None)
}

/// Before the worker finishes, display the original waveform at the proposed ratio.
pub fn preview_extrema(
    audio: &AudioData,
    clip: &Clip,
    local: u64,
    count: u64,
    channel: usize,
    unprepared: Option<daw_core::ClipStretch>,
) -> [f32; 2] {
    read_extrema(audio, clip, local, count, channel, unprepared, &mut false)
}

pub fn read_extrema(
    audio: &AudioData,
    clip: &Clip,
    local: u64,
    count: u64,
    channel: usize,
    unprepared: Option<daw_core::ClipStretch>,
    pending: &mut bool,
) -> [f32; 2] {
    let mut read = |start: u64, count: u64| {
        if let Some(stretch) = unprepared {
            if count == 0 {
                return [0.0; 2];
            }
            let first = stretch.original_frame(start);
            let last = stretch.original_frame(start.saturating_add(count - 1));
            source_extrema(
                audio,
                first,
                last.saturating_sub(first) + 1,
                channel,
                pending,
            )
        } else {
            source_extrema(audio, start, count, channel, pending)
        }
    };
    clip.source_windows(local, count)
        .into_iter()
        .fold([0.0_f32; 2], |result, (start, count)| {
            let peak = read(start, count);
            audio_analysis::waveform::merge(result, peak)
        })
}

/// At most two source intervals cover a visible local window. Whole repeated
/// bases need inspection once, regardless of how many copies cover the window.
fn source_extrema(
    audio: &AudioData,
    start: u64,
    count: u64,
    channel: usize,
    pending: &mut bool,
) -> [f32; 2] {
    let end = start.saturating_add(count).min(audio.frame_count()) as usize;
    let mut position = start.min(audio.frame_count()) as usize;
    let mut result = [0.0_f32; 2];
    while position < end {
        // Cache full peak blocks; inspect partial boundary blocks exactly.
        if position.is_multiple_of(PEAK_BLOCK_FRAMES)
            && end - position >= PEAK_BLOCK_FRAMES
            && let Some(peak) = audio.peaks.get(position / PEAK_BLOCK_FRAMES)
        {
            result = audio_analysis::waveform::merge(result, peak[channel]);
            position += PEAK_BLOCK_FRAMES;
        } else {
            let detail = audio.preview_sample(position as u64);
            if let PreviewSample::Ready(sample) = detail {
                result = audio_analysis::waveform::include(result, sample[channel]);
            } else {
                *pending |= matches!(detail, PreviewSample::Pending);
                if let Some(peak) = audio.peaks.get(position / PEAK_BLOCK_FRAMES) {
                    result = audio_analysis::waveform::merge(result, peak[channel]);
                }
            }
            position += 1;
        }
    }
    result
}

/// Prepared sources and sparse clocks used to inspect merged clips.
pub struct Sources<'a> {
    pub audio: &'a std::collections::HashMap<daw_core::Id, AudioData>,
    pub prepared: &'a crate::ClipAudioCache,
    pub compounds:
        &'a std::collections::HashMap<daw_core::Id, std::sync::Arc<daw_core::CompiledAudioTrack>>,
    pub engine: daw_core::StretchEngine,
    pub sample_rate_hz: u32,
}

impl Sources<'_> {
    pub fn compound_clip_extrema(
        &self,
        clip: &Clip,
        local: u64,
        count: u64,
        channel: usize,
        depth: usize,
        pending: &mut bool,
    ) -> [f32; 2] {
        if depth >= 64
            || (depth > 0
                && (clip.muted
                    || !(if channel == 0 {
                        clip.channels.left
                    } else {
                        clip.channels.right
                    })))
        {
            return [0.0; 2];
        }
        let input_channel = if depth > 0 && clip.channels.swapped {
            1 - channel
        } else {
            channel
        };
        let mut result = [0.0_f32; 2];
        if let Some(audio) = crate::clip_audio(clip, self.audio, self.prepared, self.engine) {
            result = read_extrema(audio, clip, local, count, input_channel, None, pending);
        } else if let Some(view) = self.compounds.get(&clip.asset_id) {
            for (start, length) in clip.source_windows(local, count) {
                if length == 0 {
                    continue;
                }
                let (start, end) = if let Some(stretch) = clip.stretch {
                    (
                        stretch.original_frame(start),
                        stretch
                            .original_frame(start.saturating_add(length - 1))
                            .saturating_add(1),
                    )
                } else {
                    (start, start.saturating_add(length))
                };
                let first = view.track.clips.partition_point(|c| c.end() <= start);
                for (index, member) in view
                    .track
                    .clips
                    .iter()
                    .enumerate()
                    .skip(first)
                    .take_while(|(_, c)| c.start_frame < end)
                {
                    let from = start.max(member.start_frame);
                    let to = end.min(member.end());
                    let peak = self.compound_clip_extrema(
                        member,
                        from - member.start_frame,
                        to - from,
                        input_channel,
                        depth + 1,
                        pending,
                    );
                    let mut scale = 1.0;
                    for clock in &view.envelopes[index] {
                        scale *= clock.fades.gain(
                            clock.offset + from - member.start_frame,
                            clock.length_frames,
                            self.sample_rate_hz,
                        );
                    }
                    result =
                        audio_analysis::waveform::merge(result, [peak[0] * scale, peak[1] * scale]);
                }
            }
        }
        // Match ordinary source waveforms: wrapper controls do not alter the source preview.
        let scale = if depth == 0 {
            1.0
        } else {
            daw_core::linear_gain(clip.gain_db) * if clip.channels.inverted { -1.0 } else { 1.0 }
        };
        if scale < 0.0 {
            [result[1] * scale, result[0] * scale]
        } else {
            [result[0] * scale, result[1] * scale]
        }
    }
}
