//! Autosave and crash recovery on the shared project storage worker.
use super::{Command, Playback, Shared, TimelineAudio, midi, plugins, recording, waveforms};
use daw_core::Id;
use daw_project::{
    Session, SessionHistory,
    recovery::{RecoveryEntry, RecoveryStore},
};
use daw_recording::Command as Storage;
use serde::Deserialize;
use serde_json::json;
use std::{
    ffi::{CStr, CString, c_char},
    ptr,
    sync::{
        Arc,
        atomic::Ordering,
        mpsc::{self, Receiver, RecvTimeoutError, TryRecvError},
    },
    time::{Duration, Instant},
};

const SNAPSHOT_INTERVAL: Duration = Duration::from_secs(30);

pub(super) struct Autosave {
    last_write: Instant,
    revision: u64,
    dirty_project: Option<Id>,
    last: Option<(u64, u64)>,
}

impl Default for Autosave {
    fn default() -> Self {
        Self {
            last_write: Instant::now(),
            revision: 0,
            dirty_project: None,
            last: None,
        }
    }
}

impl Autosave {
    pub fn poll(&mut self, playback: &Playback, shared: &Shared) -> Result<(), String> {
        let session = &playback.session;
        let project_id = session.project.project_id;
        let modified = playback.project_modified();
        if shared.midi.broker.is_stopped() {
            return Ok(());
        }
        if let Some(project) = self.dirty_project
            && (project != project_id || !modified)
        {
            shared
                .midi
                .broker
                .send(Storage::LeaveProject(project))
                .map_err(|error| error.to_string())?;
            self.dirty_project = None;
            self.last = None;
        }
        if !modified {
            return Ok(());
        }
        self.dirty_project = Some(project_id);
        let identity = (playback.project_revision, playback.navigation_revision);
        if self.last == Some(identity)
            || playback.history.is_grouping()
            || self.last_write.elapsed() < SNAPSHOT_INTERVAL
        {
            return Ok(());
        }
        self.last_write = Instant::now();
        let snapshot = session
            .save_snapshot(Some(&playback.history))
            .map_err(|error| error.to_string())?;
        let folder = if session.recovered_working_copy() {
            playback.recovery_origin.clone()
        } else {
            session.folder.clone()
        };
        match shared
            .midi
            .broker
            .send(Storage::Snapshot(snapshot, self.revision, folder))
        {
            Ok(()) => {
                self.revision = self.revision.saturating_add(1);
                self.last = Some(identity);
                Ok(())
            }
            Err(error) => Err(error.to_string()),
        }
    }
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Action {
    Recover,
    OpenSaved,
    Discard,
}

#[derive(Deserialize)]
pub(super) struct Request {
    pub id: Id,
    pub action: Action,
}

struct Restored {
    session: Session,
    history: SessionHistory,
    waveforms: Option<CString>,
    recovered: bool,
}

#[derive(Default)]
pub(super) struct Jobs {
    pending: Option<Pending>,
}

struct Pending {
    entry: RecoveryEntry,
    result: Receiver<Result<Option<Restored>, String>>,
}

impl Jobs {
    pub fn busy(&self) -> bool {
        self.pending.is_some()
    }

    pub fn start(
        &mut self,
        playback: &Playback,
        shared: &Shared,
        entry: RecoveryEntry,
        action: Action,
    ) -> Result<(), String> {
        let broker = shared.midi.broker.clone();
        let registry = playback.plugin_registry.clone();
        let host = playback.session.plugin_host.clone();
        let cancelled = shared.cancelled.clone();
        let (send, receive) = mpsc::sync_channel(1);
        let choice = entry.clone();
        std::thread::Builder::new()
            .name("Timeline project recovery".into())
            .spawn(move || {
                let result = (|| {
                    if matches!(action, Action::Discard) {
                        RecoveryStore::discard(&choice).map_err(|error| error.to_string())?;
                        return Ok(None);
                    }
                    let recovered = matches!(action, Action::Recover);
                    let mut session = if recovered {
                        RecoveryStore::recover(&choice)
                    } else {
                        let folder = choice
                            .original_folder
                            .as_ref()
                            .ok_or("This project has no manual save.")?;
                        Session::open_document(folder)
                            .map(|document| document.into_editor_session())
                    }
                    .map_err(|error| error.to_string())?;
                    if let Some(host) = &host {
                        plugins::attach(&mut session, host, &registry);
                    }
                    let stopped = || cancelled.load(Ordering::Acquire);
                    session
                        .prepare_project_audio(&stopped, &|_, _| {})
                        .map_err(|error| error.to_string())?;
                    let waveforms = waveforms::snapshot(&session, &stopped);
                    if stopped() {
                        return Err("Project recovery cancelled.".into());
                    }
                    let before = session.recovered_take_before.as_deref().unwrap_or(&session);
                    let mut history = SessionHistory::new(before, !recovered)
                        .map_err(|error| error.to_string())?;
                    history
                        .record(&session)
                        .map_err(|error| error.to_string())?;
                    if recovered {
                        // Transfer the durable checkpoint only after preparing the full editor state.
                        let (receipt, answer) = mpsc::sync_channel(1);
                        broker
                            .send(Storage::AdoptRecovery(choice, session.clone(), receipt))
                            .map_err(|error| error.to_string())?;
                        loop {
                            match answer.recv_timeout(Duration::from_millis(50)) {
                                Ok(result) => {
                                    result?;
                                    break;
                                }
                                Err(RecvTimeoutError::Timeout) if !stopped() => continue,
                                _ => return Err("The recovery storage worker stopped.".into()),
                            }
                        }
                        session.recovered_take_before = None;
                    } else {
                        RecoveryStore::discard(&choice).map_err(|error| error.to_string())?;
                    }
                    Ok(Some(Restored {
                        session,
                        history,
                        waveforms,
                        recovered,
                    }))
                })();
                let _ = send.send(result);
            })
            .map_err(|error| error.to_string())?;
        self.pending = Some(Pending {
            entry,
            result: receive,
        });
        Ok(())
    }

    pub fn poll(
        &mut self,
        playback: &mut Playback,
        recording: &mut recording::Recording,
        shared: &Shared,
    ) -> bool {
        let Some(pending) = self.pending.as_ref() else {
            return false;
        };
        let outcome = match pending.result.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => return false,
            Err(TryRecvError::Disconnected) => Err("The project recovery worker stopped.".into()),
        };
        let entry = self.pending.take().unwrap().entry;
        match outcome {
            Err(error) => {
                Self::fail(shared, error);
                false
            }
            Ok(None) => {
                recording.remove_recovery(shared, entry.id);
                shared.reading.lock().unwrap().recovery_reply =
                    midi::encode(&json!({ "opened": false }));
                false
            }
            Ok(Some(restored)) => {
                playback.request_catalog_audition(None);
                playback.output = None;
                playback.session = restored.session;
                playback.history = restored.history;
                playback.navigation_revision = 0;
                playback.saved_navigation_revision = 0;
                playback.project_revision = playback.project_revision.wrapping_add(1);
                playback.recovery_origin = if restored.recovered {
                    entry.original_folder
                } else {
                    None
                };
                playback.live_sampler = None;
                playback.live_sampler_needed = false;
                playback.effect_band_solos.clear();
                shared.clip_clipboard.lock().unwrap().take();
                shared.effect_preview.lock().unwrap().take();
                shared.midi_targets.lock().unwrap().take();
                let folder = if restored.recovered {
                    None
                } else {
                    playback.session.folder.as_deref()
                };
                recording.remove_recovery(shared, entry.id);
                let mut published = shared.reading.lock().unwrap();
                published.arrangement = Some(Arc::new(playback.session.project.clone()));
                published.waveforms = restored.waveforms;
                published.status.project_modified = restored.recovered;
                published.recovery_reply = midi::encode(&json!({
                    "opened": true, "folder": folder, "warnings": playback.session.warnings,
                }));
                drop(published);
                if restored.recovered {
                    recording.acknowledge_publication();
                }
                true
            }
        }
    }

    pub fn fail(shared: &Shared, error: impl Into<String>) {
        shared.reading.lock().unwrap().recovery_reply =
            midi::encode(&json!({ "opened": false, "error": error.into() }));
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_audio_resolve_recovery(
    audio: *const TimelineAudio,
    request: *const c_char,
) -> bool {
    let request = unsafe { CStr::from_ptr(request) };
    serde_json::from_slice(request.to_bytes())
        .is_ok_and(|request| unsafe { &*audio }.send(Command::ResolveRecovery(request)))
}

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_audio_take_recovery_reply(
    audio: *const TimelineAudio,
) -> *mut c_char {
    unsafe { &*audio }
        .shared
        .reading
        .lock()
        .unwrap()
        .recovery_reply
        .take()
        .map_or(ptr::null_mut(), CString::into_raw)
}

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_audio_stop_recovery_storage(audio: *const TimelineAudio) -> bool {
    let audio = unsafe { &*audio };
    audio.shared.midi.broker.is_stopped()
        || audio.shared.midi.broker.send(Storage::Shutdown).is_ok()
}

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_audio_recovery_storage_stopped(audio: *const TimelineAudio) -> bool {
    unsafe { &*audio }.shared.midi.broker.is_stopped()
}
