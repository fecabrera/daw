use crate::{catalog::Selection, waveforms};
use daw_core::{
    Asset, Clip, ClipPlacement, Error, Id, Project, SamplerInput, Source, SourceMetadata, TrackKind,
};
use serde::Deserialize;
use serde_json::json;
use std::{
    ffi::{CStr, CString, c_char},
    path::Path,
    ptr,
};

#[derive(Deserialize)]
pub(super) struct Preview {
    track: Option<Id>,
    new_track: Id,
    clip: Id,
    asset: Id,
    frame: u64,
    frames: u64,
    name: String,
    path: String,
    prepared: bool,
}

impl Preview {
    pub fn place(&self, project: &Project) -> daw_core::Result<(Project, Selection)> {
        let mut next = project.clone();
        let track = if let Some(id) = self.track {
            if !next
                .tracks
                .iter()
                .any(|row| row.id == id && row.kind == TrackKind::Audio)
            {
                return Err(Error("Audio drops require an audio track".into()));
            }
            id
        } else {
            next.add_track()?;
            next.tracks.last_mut().expect("audio track was added").id = self.new_track;
            self.new_track
        };
        // This asset is used only to lay out the ghost and its overwritten neighbors.
        next.assets.push(Asset {
            id: self.asset,
            name: self.name.clone(),
            source: Source {
                kind: "external".into(),
                path: self.path.clone(),
                path_kind: "absolute".into(),
                storage: None,
            },
            source_metadata: SourceMetadata {
                sample_rate_hz: project.sample_rate_hz,
                channels: 2,
                sample_format: "ieee_float".into(),
                bits_per_sample: 32,
            },
            decoded_frame_count: self.frames,
            rendered_audio: None,
            compound_audio: None,
            midi_pattern: None,
            beat_pattern: None,
        });
        let mut clip = Clip::from(&SamplerInput {
            reversed: false,
            asset_id: self.asset,
            name: self.name.clone(),
            source_offset_frame: 0,
            length_frames: self.frames,
            repeat: None,
            stretch: None,
        });
        clip.id = self.clip;
        clip.start_frame = self.frame;
        if self.prepared {
            next.edit(daw_core::Edit::OverwriteClips(vec![ClipPlacement {
                track_id: track,
                clip,
            }]))?;
        } else if let Some(row) = next.tracks.iter_mut().find(|row| row.id == track) {
            row.clips.push(clip);
        }
        Ok((
            next,
            Selection {
                track,
                clips: vec![self.clip],
            },
        ))
    }
}

struct TimelineAudioFileProbe {
    json: CString,
    // Keep the weak decoder cache entry alive until the import worker opens it.
    _audio: Option<daw_media::AudioData>,
}

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_audio_probe_file(
    path: *const c_char,
    sample_rate: u32,
) -> *mut TimelineAudioFileProbe {
    let Ok(path) = unsafe { CStr::from_ptr(path) }.to_str() else {
        return ptr::null_mut();
    };
    let (result, audio) = match daw_media::decode_audio_cached(
        Path::new(path),
        sample_rate,
        &|| false,
    ) {
        Ok(audio) => (
            json!({ "frames": audio.frame_count(), "waveform": waveforms::source(&audio, &|| false) }),
            Some(audio),
        ),
        Err(error) => (json!({ "error": error.to_string() }), None),
    };
    CString::new(result.to_string()).map_or(ptr::null_mut(), |json| {
        Box::into_raw(Box::new(TimelineAudioFileProbe {
            json,
            _audio: audio,
        }))
    })
}

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_audio_file_probe_result(
    probe: *const TimelineAudioFileProbe,
) -> *const c_char {
    unsafe { (*probe).json.as_ptr() }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_audio_file_probe_free(probe: *mut TimelineAudioFileProbe) {
    drop(unsafe { Box::from_raw(probe) });
}

#[cfg(test)]
mod tests {
    use super::*;
    use daw_project::Session;
    use std::sync::{Arc, atomic::AtomicBool};

    #[test]
    fn file_preview_and_commit_preserve_uncovered_source_ranges() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../examples/audio/bass.wav");
        let mut session = Session::default();
        let track = session.project.add_track().unwrap();
        let rate = session.project.sample_rate_hz;
        let audio = daw_media::decode_audio_cached(&path, rate, &|| false).unwrap();
        let len = audio.frame_count();
        let mut bed = audio.clone();
        bed.disk = None;
        bed.samples = Arc::new(vec![[0.25; 2]; (3 * len) as usize]);
        let original = session.import_decoded(&path, bed, Some(track), 0).unwrap();
        let mut drop = Preview {
            track: Some(track),
            new_track: Id::new_v4(),
            clip: Id::new_v4(),
            asset: Id::new_v4(),
            frame: len,
            frames: len,
            name: "bass.wav".into(),
            path: path.to_str().unwrap().into(),
            prepared: false,
        };
        let (loading, _) = drop.place(&session.project).unwrap();
        assert!(
            loading.tracks[0]
                .clips
                .iter()
                .any(|clip| clip.id == original && clip.length_frames == 3 * len)
        );

        drop.prepared = true;
        let (preview, selection) = drop.place(&session.project).unwrap();
        let command: super::super::clip_menu::Request = serde_json::from_value(json!({
            "action": "drop_audio", "clips": [], "track": track, "frame": len, "path": path,
        }))
        .unwrap();
        let (committed, placed) = command
            .apply(&session, &Arc::new(AtomicBool::new(false)))
            .unwrap();
        let ranges = |project: &Project| {
            project.tracks[0]
                .clips
                .iter()
                .map(|clip| {
                    (
                        clip.start_frame,
                        clip.length_frames,
                        clip.source_offset_frame,
                    )
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(
            ranges(&preview),
            vec![(0, len, 0), (len, len, 0), (2 * len, len, 2 * len)]
        );
        assert_eq!(ranges(&committed.project), ranges(&preview));
        assert_eq!(selection.clips, [drop.clip]);
        assert_eq!(placed.track, track);
        let clip = committed.project.tracks[0]
            .clips
            .iter()
            .find(|clip| clip.id == placed.clips[0])
            .unwrap();
        assert!(Arc::ptr_eq(
            &audio.samples,
            &committed.audio[&clip.asset_id].samples
        ));
        assert_eq!(session.project.tracks[0].clips.len(), 1);
        assert_eq!(session.project.assets.len(), 1);

        drop.track = Some(session.project.add_midi_track().unwrap());
        assert!(drop.place(&session.project).is_err());
        drop.track = None;
        let (new_track, _) = drop.place(&session.project).unwrap();
        assert_eq!(new_track.tracks.last().unwrap().id, drop.new_track);
        assert_eq!(new_track.tracks.last().unwrap().clips[0].id, drop.clip);
    }
}
