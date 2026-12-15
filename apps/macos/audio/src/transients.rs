//! Optional lower-editor analysis. One worker handles the latest viewport request.
use daw_core::Id;
use daw_media::{ClipAudioKey, Tempo};
use daw_project::Session;
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    ffi::CString,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    thread::{self, JoinHandle},
};

#[derive(Default)]
pub(super) struct State {
    revision: AtomicU64,
    reply: Mutex<Option<(u64, CString)>>,
}

impl State {
    pub fn next(&self) -> u64 {
        self.revision.fetch_add(1, Ordering::AcqRel) + 1
    }

    pub fn cancel(&self, revision: u64) {
        let _ = self.revision.compare_exchange(
            revision,
            revision + 1,
            Ordering::AcqRel,
            Ordering::Acquire,
        );
    }

    pub fn take(&self, revision: u64) -> Option<CString> {
        let mut reply = self.reply.lock().unwrap();
        if reply.as_ref()?.0 == revision {
            reply.take().map(|(_, payload)| payload)
        } else {
            None
        }
    }

    fn matches(&self, revision: u64) -> bool {
        self.revision.load(Ordering::Acquire) == revision
    }

    fn publish(&self, revision: u64, result: Reply) {
        let mut reply = self.reply.lock().unwrap();
        if self.matches(revision)
            && let Ok(payload) = CString::new(serde_json::to_vec(&result).unwrap_or_default())
        {
            *reply = Some((revision, payload));
        }
    }
}

#[derive(Default)]
pub(super) struct Worker {
    pending: Option<(u64, Request)>,
    active: Option<JoinHandle<()>>,
}

#[derive(Deserialize)]
pub(super) struct Request {
    clips: Vec<Id>,
    focus_clip: Option<Id>,
    tempo_asset: Option<Id>,
}

impl Worker {
    pub fn request(&mut self, revision: u64, request: Request) {
        self.pending = Some((revision, request));
    }

    pub fn pump(&mut self, session: &Session, state: &Arc<State>, shutdown: &Arc<AtomicBool>) {
        if self.active.as_ref().is_some_and(|job| !job.is_finished()) {
            return;
        }
        let Some((revision, request)) = self.pending.take() else {
            return;
        };
        if !state.matches(revision) {
            return;
        }
        let session = session.clone();
        let worker_state = state.clone();
        let shutdown = shutdown.clone();
        self.active = thread::Builder::new()
            .name("Timeline audio analysis".into())
            .spawn(move || {
                let cancelled =
                    || shutdown.load(Ordering::Acquire) || !worker_state.matches(revision);
                let reply = analyze(&session, &request, &cancelled);
                if !cancelled() {
                    worker_state.publish(revision, reply);
                }
            })
            .map_err(|error| {
                state.publish(
                    revision,
                    Reply {
                        error: Some(error.to_string()),
                        ..Reply::default()
                    },
                );
            })
            .ok();
    }
}

#[derive(Default, Serialize)]
struct Reply {
    markers: HashMap<Id, Vec<Marker>>,
    error: Option<String>,
    source_tempo: Option<String>,
    crossfade_limits: Option<[u64; 2]>,
}

#[derive(Serialize)]
struct Marker {
    frame: u64,
    period: Option<u64>,
}

fn analyze(session: &Session, request: &Request, cancelled: &impl Fn() -> bool) -> Reply {
    let mut reply = Reply {
        source_tempo: request
            .tempo_asset
            .map(|id| source_tempo(session, id, cancelled)),
        crossfade_limits: request
            .focus_clip
            .map(|id| [true, false].map(|left| session.project.clip_fade_limit(id, left, true))),
        ..Reply::default()
    };
    let mut analyzed = HashMap::new();
    for clip in session
        .project
        .tracks
        .iter()
        .flat_map(|track| &track.clips)
        .filter(|clip| request.clips.contains(&clip.id))
    {
        if cancelled() {
            break;
        }
        let prepared = session.audio_for_clip(clip);
        let original = session.audio.get(&clip.asset_id);
        let needs_scale = prepared.is_none() && original.is_some();
        let key = (
            clip.asset_id,
            prepared.and_then(|_| ClipAudioKey::for_clip(clip)),
        );
        let markers = analyzed.entry(key).or_insert_with(|| {
            if let Some(audio) = prepared.or(original) {
                daw_media::audio_transients(audio, cancelled).map_err(|error| error.to_string())
            } else {
                session
                    .render_compound_source(clip.asset_id, cancelled)
                    .map_err(|error| error.to_string())
                    .and_then(|audio| {
                        daw_media::audio_transients(&audio, cancelled)
                            .map_err(|error| error.to_string())
                    })
            }
        });
        let markers = match markers {
            Ok(markers) => markers,
            Err(error) => {
                reply.error.get_or_insert_with(|| error.clone());
                continue;
            }
        };
        let mut mapped = Vec::new();
        for &marker in markers.iter() {
            let source = if needs_scale {
                clip.stretch
                    .map_or(Some(marker), |stretch| stretch.scale(marker))
            } else {
                Some(marker)
            };
            if let Some((frame, period)) = source.and_then(|source| clip.source_occurrence(source))
            {
                mapped.push(Marker { frame, period });
            }
        }
        mapped.sort_unstable_by_key(|marker| marker.frame);
        reply.markers.insert(clip.id, mapped);
    }
    reply
}

fn source_tempo(session: &Session, id: Id, cancelled: &impl Fn() -> bool) -> String {
    let tempo = if let Some(audio) = session.audio.get(&id) {
        daw_media::audio_tempo(audio, cancelled).ok()
    } else {
        session
            .render_compound_source(id, cancelled)
            .ok()
            .and_then(|audio| daw_media::audio_tempo(&audio, cancelled).ok())
    };
    match tempo {
        Some(Tempo::Estimate { bpm, .. } | Tempo::OctaveAmbiguous { bpm, .. }) => {
            format!("≈ {bpm:.0} BPM")
        }
        _ => "No estimate".into(),
    }
}
