use daw_core::Clip;
use daw_media::{AudioData, PEAK_BLOCK_FRAMES, PreviewSample};

pub(super) fn paint_background(
    painter: &egui::Painter,
    body: egui::Rect,
    audio: &AudioData,
    colors: crate::theme::ClipColors,
) {
    let channels = usize::from(audio.metadata.channels).clamp(1, 2);
    if channels == 2 {
        let top = body.center().y;
        if colors.channel != egui::Color32::TRANSPARENT && colors.channel != colors.body {
            painter.rect_filled(
                egui::Rect::from_min_max(egui::pos2(body.left(), top), body.max),
                0.0,
                colors.channel,
            );
        }
        painter.hline(body.x_range(), top, egui::Stroke::new(1.0, colors.header));
    }
}

pub(super) fn paint_peaks(
    painter: &egui::Painter,
    body: egui::Rect,
    audio: &AudioData,
    clip: &Clip,
    frames_per_pixel: f64,
    colors: crate::theme::ClipColors,
    unprepared: Option<daw_core::ClipStretch>,
) {
    paint_peaks_with_gain(
        painter,
        body,
        audio,
        clip,
        frames_per_pixel,
        colors,
        unprepared,
        |_| 1.0,
    );
}

/// Scale cached source peaks at each visible column by the current envelope.
#[allow(clippy::too_many_arguments)]
pub(super) fn paint_peaks_with_gain(
    painter: &egui::Painter,
    body: egui::Rect,
    audio: &AudioData,
    clip: &Clip,
    frames_per_pixel: f64,
    colors: crate::theme::ClipColors,
    unprepared: Option<daw_core::ClipStretch>,
    gain: impl Fn(u64) -> f32,
) {
    paint_source_peaks_with_gain(
        painter,
        body,
        audio,
        clip,
        frames_per_pixel,
        colors,
        unprepared,
        daw_core::ClipChannels::default(),
        gain,
    );
}
/// Source-stage channel operations are intrinsic to compound continuation previews.
#[allow(clippy::too_many_arguments)]
pub(super) fn paint_source_peaks_with_gain(
    painter: &egui::Painter,
    body: egui::Rect,
    audio: &AudioData,
    clip: &Clip,
    frames_per_pixel: f64,
    colors: crate::theme::ClipColors,
    unprepared: Option<daw_core::ClipStretch>,
    source_channels: daw_core::ClipChannels,
    gain: impl Fn(u64) -> f32,
) {
    if !body.intersect(painter.clip_rect()).is_positive() {
        return;
    }
    let mut pending = false;
    let channels = if source_channels.is_default() {
        usize::from(audio.metadata.channels).clamp(1, 2)
    } else {
        2
    };
    let height = body.height() / channels as f32;
    let painter = painter.with_clip_rect(body.intersect(painter.clip_rect()));
    for channel in 0..channels {
        let top = body.top() + height * channel as f32;
        let center = top + height * 0.5;
        for pixel in body.left().max(painter.clip_rect().left()) as i32
            ..=body.right().min(painter.clip_rect().right()) as i32
        {
            let local =
                ((pixel as f64 - f64::from(body.left())) * frames_per_pixel).max(0.0) as u64;
            let input_channel = if source_channels.swapped {
                1 - channel
            } else {
                channel
            };
            let [min, max] = if !(if channel == 0 {
                source_channels.left
            } else {
                source_channels.right
            }) {
                [0.; 2]
            } else {
                read_extrema(
                    audio,
                    clip,
                    local,
                    frames_per_pixel.ceil() as u64 + 1,
                    input_channel,
                    unprepared,
                    &mut pending,
                )
            };
            let [min, max] = if source_channels.inverted {
                [-max, -min]
            } else {
                [min, max]
            };
            let gain = gain(local);
            let [min, max] = [min * gain, max * gain];
            painter.line_segment(
                [
                    egui::pos2(pixel as f32, center - max.clamp(-1.0, 1.0) * height * 0.42),
                    egui::pos2(pixel as f32, center - min.clamp(-1.0, 1.0) * height * 0.42),
                ],
                egui::Stroke::new(1.0, colors.waveform),
            );
        }
    }
    // At coarse zoom, the cached overview already covers the visible windows.
    // Retrying partial block boundaries there can churn the bounded PCM cache.
    if pending && frames_per_pixel < PEAK_BLOCK_FRAMES as f64 {
        painter
            .ctx()
            .request_repaint_after(std::time::Duration::from_millis(50));
    }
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

fn read_extrema(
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

#[cfg(test)]
mod tests {
    use super::*;
    use daw_core::{ClipLoop, Id, SourceMetadata};
    use std::sync::Arc;

    fn audio(samples: Vec<[f32; 2]>) -> AudioData {
        let peaks = samples
            .chunks(PEAK_BLOCK_FRAMES)
            .map(|chunk| {
                let mut peak = [[0.0_f32; 2]; 2];
                for sample in chunk {
                    for channel in 0..2 {
                        peak[channel][0] = peak[channel][0].min(sample[channel]);
                        peak[channel][1] = peak[channel][1].max(sample[channel]);
                    }
                }
                peak
            })
            .collect();
        AudioData {
            disk: None,
            sample_rate_hz: daw_core::SAMPLE_RATE,
            samples: Arc::new(samples),
            peaks: Arc::new(peaks),
            metadata: SourceMetadata {
                sample_rate_hz: 48000,
                channels: 2,
                sample_format: "pcm_int".into(),
                bits_per_sample: 16,
            },
        }
    }

    fn clip(offset: u64, length: u64, repeat: Option<ClipLoop>) -> Clip {
        Clip {
            channels: Default::default(),
            fades: Default::default(),
            reversed: false,
            muted: false,
            stretch: None,
            id: Id::nil(),
            asset_id: Id::nil(),
            name: "Loop".into(),
            color: None,
            start_frame: 0,
            source_offset_frame: offset,
            length_frames: length,
            repeat,
            gain_db: 0.0,
            transpose: 0,
        }
    }

    #[test]
    fn resident_disk_waveform_does_not_request_a_repaint() {
        use std::time::{Duration, Instant};

        // The worker initially prefetches three chunks. Use a later chunk
        // so the test can exercise a cold read without racing that prefetch.
        let start = 4 * daw_media::STREAM_CHUNK_FRAMES;
        let fixture = audio(vec![[0.25, -0.5]; start + 512]);
        let mut writer = daw_media::DiskAudioWriter::new(fixture.frame_count()).unwrap();
        writer.write(&fixture.samples).unwrap();
        let disk = writer
            .finish(fixture.sample_rate_hz, fixture.metadata)
            .unwrap();
        let mut pending = false;
        let clip = clip(start as u64, 512, None);
        let _ = read_extrema(&disk, &clip, 0, 1, 0, None, &mut pending);
        assert!(
            pending,
            "a cold visible range must ask the worker for detail"
        );

        let deadline = Instant::now() + Duration::from_secs(10);
        while matches!(disk.preview_sample(start as u64), PreviewSample::Pending) {
            assert!(
                Instant::now() < deadline,
                "disk waveform detail did not load"
            );
            std::thread::sleep(Duration::from_millis(1));
        }

        assert!(matches!(
            disk.preview_sample(start as u64),
            PreviewSample::Ready([0.25, -0.5])
        ));
        assert!(matches!(
            disk.preview_sample(disk.frame_count()),
            PreviewSample::Unavailable
        ));
        let ctx = egui::Context::default();
        let mut delay = Duration::ZERO;
        for _ in 0..5 {
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                let body = egui::Rect::from_min_size(ui.min_rect().min, egui::vec2(48.0, 48.0));
                paint_peaks(
                    ui.painter(),
                    body,
                    &disk,
                    &clip,
                    4.0,
                    crate::theme::ClipColors {
                        body: egui::Color32::BLACK,
                        header: egui::Color32::BLACK,
                        channel: egui::Color32::BLACK,
                        waveform: egui::Color32::WHITE,
                        selection_header: egui::Color32::WHITE,
                        text: egui::Color32::WHITE,
                    },
                    None,
                );
            });
            output.textures_delta.clear();
            delay = output.viewport_output[&egui::ViewportId::ROOT].repaint_delay;
        }
        assert_eq!(delay, Duration::MAX);
    }

    #[test]
    fn repeated_waveform_windows_match_samples_without_leaking_outside_the_base() {
        let mut samples = vec![[1.0, -1.0]; 1200];
        for (index, sample) in samples[100..900].iter_mut().enumerate() {
            *sample = if index % 7 < 3 {
                [0.25, -0.5]
            } else {
                [-0.5, 0.25]
            };
        }
        let audio = audio(samples);
        for repeat in [
            None,
            Some(ClipLoop {
                length_frames: 800,
                phase_frame: 731,
            }),
        ] {
            let mut clip = clip(100, if repeat.is_some() { 3000 } else { 800 }, repeat);
            for reversed in [false, true] {
                clip.reversed = reversed;
                for local in [0, 1, 68, 69, 255, 500, 799] {
                    for count in [1, 3, 70, 256, 700, 800, 2000] {
                        for channel in 0..2 {
                            let mut expected = [0.0_f32; 2];
                            for frame in local..(local + count).min(clip.length_frames) {
                                let sample =
                                    audio.samples[clip.source_frame(frame) as usize][channel];
                                expected[0] = expected[0].min(sample);
                                expected[1] = expected[1].max(sample);
                            }
                            assert_eq!(extrema(&audio, &clip, local, count, channel), expected);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn tiny_loops_and_shortened_sources_keep_waveform_reads_bounded() {
        let mut clip = clip(
            1,
            u64::MAX,
            Some(ClipLoop {
                length_frames: 2,
                phase_frame: 1,
            }),
        );
        let audio = audio(vec![[1.0; 2], [0.25, -0.5], [-0.5, 0.25]]);
        assert_eq!(extrema(&audio, &clip, 0, u64::MAX, 0), [-0.5, 0.25]);
        assert_eq!(
            extrema(&audio, &clip, u64::MAX - 1, u64::MAX, 1),
            [0.0, 0.25]
        );
        assert_eq!(extrema(&audio, &clip, u64::MAX, 1, 0), [0.0; 2]);
        clip.source_offset_frame = 3;
        assert_eq!(extrema(&audio, &clip, 0, 3000, 0), [0.0; 2]);
        clip.source_offset_frame = 2;
        assert_eq!(extrema(&audio, &clip, 0, 3000, 0), [-0.5, 0.0]);
    }
}
