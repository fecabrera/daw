//! Bounded frame-aligned capture thumbnails shared by both editors.
use audio_analysis::waveform;
use daw_core::Id;
use daw_project::midi_recording::TrackPreview;
use std::sync::Arc;

const MAX_PEAKS: usize = 2048;
const CHUNK_FRAMES: usize = 1024;

#[derive(Clone, serde::Serialize)]
pub struct AudioPreview {
    pub tracks: Vec<(Id, usize)>,
    pub frames: u64,
    pub bin_frames: u64,
    pub peaks: Vec<Vec<[f32; 2]>>,
}

impl AudioPreview {
    fn append_chunk(&mut self, mut samples: &[[f32; 2]]) {
        let routes = self.peaks.len();
        while !samples.is_empty() {
            if self.frames / self.bin_frames == MAX_PEAKS as u64 {
                for peaks in &mut self.peaks {
                    for index in 0..MAX_PEAKS / 2 {
                        peaks[index] = waveform::merge(peaks[2 * index], peaks[2 * index + 1]);
                    }
                    peaks.truncate(MAX_PEAKS / 2);
                }
                self.bin_frames *= 2;
            }
            let index = (self.frames / self.bin_frames) as usize;
            let remaining = self.bin_frames - self.frames % self.bin_frames;
            let length = (samples.len() / routes).min(remaining as usize);
            let (bin, rest) = samples.split_at(length * routes);
            for (route, peaks) in self.peaks.iter_mut().enumerate() {
                let peak = bin[route..].iter().step_by(routes).fold(
                    peaks.get(index).copied().unwrap_or(waveform::EMPTY),
                    |peak, &[left, right]| {
                        waveform::merge(peak, [left.min(right), left.max(right)])
                    },
                );
                if index == peaks.len() {
                    peaks.push(peak);
                } else {
                    peaks[index] = peak;
                }
            }
            self.frames += length as u64;
            samples = rest;
        }
    }
}

pub struct AudioPreviewBuilder {
    waveform: AudioPreview,
    pending: Vec<[f32; 2]>,
    published: Option<Arc<AudioPreview>>,
}

impl AudioPreviewBuilder {
    pub fn new(tracks: Vec<(Id, usize)>, route_count: usize) -> Self {
        let waveform = AudioPreview {
            tracks,
            frames: 0,
            bin_frames: 64,
            peaks: (0..route_count)
                .map(|_| Vec::with_capacity(MAX_PEAKS))
                .collect(),
        };
        Self {
            waveform,
            pending: Vec::with_capacity(CHUNK_FRAMES * route_count),
            published: None,
        }
    }

    pub fn push(&mut self, samples: &[[f32; 2]]) {
        self.pending.extend_from_slice(samples);
        if self.pending.len() == CHUNK_FRAMES * self.waveform.peaks.len() {
            self.waveform.append_chunk(&self.pending);
            self.pending.clear();
            self.published = None;
        }
    }

    pub fn snapshot(&mut self) -> Arc<AudioPreview> {
        self.published
            .get_or_insert_with(|| Arc::new(self.waveform.clone()))
            .clone()
    }
}

#[derive(serde::Serialize)]
pub struct TakePreview {
    pub project: Id,
    pub start: u64,
    pub audio: Option<Arc<AudioPreview>>,
    pub midi: Vec<TrackPreview>,
    pub sealed_at: Option<u64>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn audio_preview_keeps_source_peaks_when_its_history_compacts() {
        let tracks = vec![(Id::new_v4(), 0), (Id::new_v4(), 0)];
        let mut builder = AudioPreviewBuilder::new(tracks.clone(), 2);
        for frame in 0..MAX_PEAKS * 64 + CHUNK_FRAMES {
            let sample = if frame == 74 { [-0.75, 0.5] } else { [0.0; 2] };
            builder.push(&[sample, [0.25; 2]]);
        }
        let preview = builder.snapshot();
        assert_eq!(preview.frames, (MAX_PEAKS * 64 + CHUNK_FRAMES) as u64);
        assert_eq!(preview.tracks, tracks);
        assert_eq!(preview.bin_frames, 128);
        assert_eq!(preview.peaks[0].len(), MAX_PEAKS / 2 + CHUNK_FRAMES / 128);
        assert_eq!(preview.peaks[0][0], [-0.75, 0.5]);
        assert_eq!(preview.peaks[1][0], [0.25; 2]);
        for _ in 0..CHUNK_FRAMES - 1 {
            builder.push(&[[-0.8, 0.2], [0.0; 2]]);
        }
        assert!(Arc::ptr_eq(&preview, &builder.snapshot()));
        builder.push(&[[0.0; 2], [0.0; 2]]);
        let next = builder.snapshot();
        assert_eq!(next.frames, preview.frames + CHUNK_FRAMES as u64);
        assert_eq!(next.peaks[0][preview.peaks[0].len()], [-0.8, 0.2]);
    }
}
