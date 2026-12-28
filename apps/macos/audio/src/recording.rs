//! Native transport and project publication for the shared take worker.
use super::{Playback, Shared, TimelineAudio, midi, waveforms};
use daw_core::{Id, TrackKind};
use daw_output::{
    MidiAction,
    recording::{InputChannels, InputRequest},
};
use daw_project::{Session, SessionHistory, recovery::RecoveryEntry};
use daw_recording::{AudioTake, Command as Capture, Message};
use serde::Deserialize;
use serde_json::json;
use std::{
    collections::{HashMap, HashSet},
    ffi::{CStr, CString, c_char},
    ptr,
    sync::{
        Arc,
        atomic::{AtomicU32, Ordering},
        mpsc::{self, Receiver, TryRecvError},
    },
    time::{Duration, Instant},
};

#[derive(Deserialize)]
pub(super) struct Request {
    selected: Option<Id>,
    armed: HashSet<Id>,
    input_routes: Vec<Route>,
    count_in_bars: u8,
}

#[derive(Deserialize, PartialEq, Eq)]
pub(super) struct Route {
    pub track: Id,
    pub channels: InputChannels,
}

impl Request {
    fn targets(&self, playback: &Playback) -> (Vec<Id>, Option<AudioTake>) {
        let project = &playback.session.project;
        let midi = daw_core::resolve_midi_targets(project, &self.armed, self.selected);
        let any_armed = project.tracks.iter().any(|track| {
            matches!(track.kind, TrackKind::Midi | TrackKind::Audio)
                && self.armed.contains(&track.id)
        });
        let fallback = (!any_armed).then_some(self.selected).flatten();
        let mut routes = Vec::new();
        let mut tracks = Vec::new();
        for track in &project.tracks {
            if track.kind != TrackKind::Audio
                || !(self.armed.contains(&track.id) || fallback == Some(track.id))
            {
                continue;
            }
            let channels = self
                .input_routes
                .iter()
                .find(|route| route.track == track.id)
                .map_or_else(InputChannels::default, |route| route.channels);
            let index = routes
                .iter()
                .position(|&route| route == channels)
                .unwrap_or_else(|| {
                    routes.push(channels);
                    routes.len() - 1
                });
            tracks.push((track.id, index));
        }
        let audio = (!tracks.is_empty()).then(|| AudioTake {
            input: InputRequest {
                device: playback.devices.input_device.clone(),
                routes,
            },
            tracks,
            midi_targets: midi
                .iter()
                .copied()
                .filter(|id| self.armed.contains(id))
                .collect(),
        });
        (midi, audio)
    }
}

struct Start {
    deadline: Instant,
    count_in: u64,
    audio: Option<AudioTake>,
}

struct Publication {
    session: Session,
    history: SessionHistory,
    recovered: bool,
    waveforms: Option<CString>,
}

#[derive(Default)]
pub(super) struct Recording {
    pub ready: bool,
    pub active: bool,
    pub finalizing: bool,
    pub retained: bool,
    pub recoveries: Vec<RecoveryEntry>,
    audio: bool,
    start: Option<Start>,
    revision: u64,
    ack: bool,
    publication: Option<Receiver<Result<Publication, String>>>,
    peaks: HashMap<Id, Arc<AtomicU32>>,
}

impl Recording {
    pub fn busy(&self) -> bool {
        self.start.is_some() || self.active || self.finalizing || self.publication.is_some()
    }

    pub fn record(
        &mut self,
        request: Request,
        playback: &mut Playback,
        shared: &Shared,
    ) -> Result<Option<Vec<Id>>, String> {
        if self.busy() {
            self.boundary(MidiAction::Seal, shared)?;
            return Ok(None);
        }
        if !self.ready || self.retained || self.ack || shared.midi.configuring() {
            return Err("Wait for the recording worker and devices to be ready.".into());
        }
        if playback.session.project.transport.r#loop.enabled {
            return Err("Turn off Loop before recording.".into());
        }
        let (targets, audio) = request.targets(playback);
        if targets.is_empty() && audio.is_none() {
            return Err("Select or arm an Audio or MIDI track before recording.".into());
        }
        if audio
            .as_ref()
            .map_or(!targets.is_empty(), |take| !take.midi_targets.is_empty())
            && !shared.midi.connected()
        {
            return Err("Connect a MIDI input before recording.".into());
        }
        playback.request_catalog_audition(None);
        let transport = playback.ensure_output()?.transport_intent();
        let count_in = if transport.playing || !matches!(request.count_in_bars, 1 | 2 | 4) {
            0
        } else {
            daw_recording::count_in_frames(
                &playback.session.project,
                transport.frame,
                request.count_in_bars,
            )
            .map_err(|e| e.to_string())?
        };
        self.audio = audio.is_some();
        self.start = Some(Start {
            deadline: Instant::now() + Duration::from_secs(10),
            audio,
            count_in,
        });
        Ok(Some(targets))
    }

    pub fn start_if_ready(
        &mut self,
        playback: &Playback,
        shared: &Shared,
        attached: bool,
    ) -> Result<(), String> {
        let Some(start) = &self.start else {
            return Ok(());
        };
        if start.deadline <= Instant::now() || playback.output.is_none() {
            self.start = None;
            self.audio = false;
            return Err("Audio output did not become ready for recording.".into());
        }
        if !attached
            || !playback
                .output
                .as_ref()
                .is_some_and(daw_output::AudioOutput::current_plan_published)
        {
            return Ok(());
        }
        let Start {
            count_in, audio, ..
        } = self.start.take().unwrap();
        self.revision = self.revision.saturating_add(2);
        send(
            shared,
            Capture::Record(playback.session.clone(), self.revision, count_in, audio),
        )?;
        self.active = true;
        Ok(())
    }

    /// Return true when the take worker owns the transport boundary.
    pub fn boundary(&mut self, action: MidiAction, shared: &Shared) -> Result<bool, String> {
        if self.start.take().is_some() {
            self.audio = false;
            return Ok(matches!(action, MidiAction::Seal));
        }
        if self.active {
            if !self.finalizing || matches!(action, MidiAction::Pause | MidiAction::Stop) {
                send(shared, Capture::Boundary(action))?;
                self.finalizing = true;
            }
            return Ok(true);
        }
        Ok(matches!(action, MidiAction::Seal))
    }

    pub fn focus_lost(&mut self, shared: &Shared) {
        if self.audio {
            shared.midi.broker.focus_lost();
        } else {
            self.panic(shared);
        }
    }

    pub fn panic(&mut self, shared: &Shared) {
        self.start = None;
        if self.active && self.boundary(MidiAction::Panic, shared).is_ok() {
            return;
        }
        self.audio = false;
        shared.midi.panic();
    }

    pub fn retry(&mut self, shared: &Shared) -> Result<(), String> {
        if !self.busy() && self.retained {
            send(shared, Capture::Retry)?;
            self.finalizing = true;
        }
        Ok(())
    }

    pub fn remove_recovery(&mut self, shared: &Shared, id: Id) {
        self.recoveries.retain(|entry| entry.id != id);
        self.publish_recoveries(shared);
    }

    pub fn acknowledge_publication(&mut self) {
        self.ack = true;
    }

    pub fn poll(&mut self, playback: &mut Playback, shared: &Shared) -> Option<String> {
        shared.midi.poll_configuration();
        let mut error = None;
        while let Ok(message) = shared.midi.broker.rx.try_recv() {
            let Some(message) = shared.midi.update(message) else {
                continue;
            };
            match message {
                Message::Pitch(pitch, tracks) => playback.request_sampler_pitch(pitch, tracks),
                Message::StorageReady => self.ready = true,
                Message::Recording(active) => {
                    self.active = active;
                    if !active {
                        self.audio = false;
                        self.peaks.clear();
                        self.finalizing = self.publication.is_some();
                        shared.reading.lock().unwrap().recording_preview = None;
                    }
                }
                Message::TakeRetained(retained) => {
                    self.retained = retained;
                    if !retained {
                        self.ack = false;
                    }
                }
                Message::AudioPeak(peaks) => self.peaks = peaks.into_iter().collect(),
                Message::RecordingPreview(preview) if self.active || self.finalizing => {
                    if preview.project == playback.session.project.project_id {
                        shared.reading.lock().unwrap().recording_preview = midi::encode(&preview);
                    }
                }
                Message::Take { base, session } => {
                    if let Err(reason) =
                        self.prepare_publication(playback, shared, session, Some(&base))
                    {
                        self.retained = true;
                        self.finalizing = false;
                        error = Some(reason);
                    }
                }
                Message::Recovered(session) => {
                    if let Err(reason) = self.prepare_publication(playback, shared, session, None) {
                        self.finalizing = false;
                        error = Some(reason);
                    }
                }
                Message::Recoveries(entries) => {
                    self.recoveries = entries;
                    self.publish_recoveries(shared);
                }
                Message::Error(message) => {
                    shared.midi.report_error(message.clone());
                    if !self.active && self.publication.is_none() {
                        self.finalizing = false;
                    }
                    if self.busy() || self.retained || self.ready {
                        error = Some(message);
                    }
                }
                _ => {}
            }
        }
        if let Err(reason) = self.publish_if_ready(playback, shared) {
            self.retained = true;
            error = Some(reason);
        }
        if self.ack && send(shared, Capture::Acknowledge).is_ok() {
            self.ack = false;
        }
        error
    }

    fn prepare_publication(
        &mut self,
        playback: &Playback,
        shared: &Shared,
        mut take: Session,
        base: Option<&str>,
    ) -> Result<(), String> {
        let recovered = base.is_none();
        let mut history = if let Some(base) = base {
            if daw_project::recovery::digest(&playback.session.project)
                .ok()
                .as_deref()
                != Some(base)
            {
                return Err(
                    "The project changed during capture. The take is retained for recovery.".into(),
                );
            }
            take.project.transport = playback.session.project.transport.clone();
            take.project.display = playback.session.project.display;
            if take.project == playback.session.project {
                self.finalizing = false;
                self.ack = true;
                return Ok(());
            }
            let mut live = playback.session.clone();
            live.adopt_recorded_sources(&take);
            live.project = take.project;
            take = live;
            playback.history.clone()
        } else {
            let before = take.recovered_take_before.take();
            SessionHistory::new(before.as_deref().unwrap_or(&take), false)
                .map_err(|e| e.to_string())?
        };
        let (tx, rx) = mpsc::channel();
        let cancelled = shared.cancelled.clone();
        std::thread::Builder::new()
            .name("Timeline take publication".into())
            .spawn(move || {
                let result = (|| {
                    take.prepare_project_audio(&|| cancelled.load(Ordering::Acquire), &|_, _| {})
                        .map_err(|e| e.to_string())?;
                    history.record(&take).map_err(|e| e.to_string())?;
                    let waveforms =
                        waveforms::snapshot(&take, &|| cancelled.load(Ordering::Acquire));
                    Ok(Publication {
                        session: take,
                        history,
                        recovered,
                        waveforms,
                    })
                })();
                let _ = tx.send(result);
            })
            .map_err(|e| e.to_string())?;
        self.publication = Some(rx);
        self.finalizing = true;
        Ok(())
    }

    fn publish_if_ready(&mut self, playback: &mut Playback, shared: &Shared) -> Result<(), String> {
        let Some(pending) = &self.publication else {
            return Ok(());
        };
        let result = match pending.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => return Ok(()),
            Err(TryRecvError::Disconnected) => Err("The take publication worker stopped.".into()),
        };
        self.publication = None;
        self.finalizing = false;
        let Publication {
            mut session,
            history,
            recovered,
            waveforms,
        } = result?;
        if recovered {
            shared.clip_clipboard.lock().unwrap().take();
            playback.output = None;
        } else {
            session.project.transport = playback.session.project.transport.clone();
        }
        playback.publish(session)?;
        playback.history = history;
        let mut published = shared.reading.lock().unwrap();
        published.recording_preview = None;
        published.waveforms = waveforms;
        published.arrangement = Some(Arc::new(playback.session.project.clone()));
        published.recording_reply = midi::encode(&json!({
            "project": playback.session.project,
            "recovered": recovered,
            "folder": playback.session.folder.as_ref().filter(|_| !playback.session.recovered_working_copy()),
        }));
        if recovered {
            self.recoveries
                .retain(|entry| entry.project != playback.session.project.project_id);
            published.recording_recoveries = midi::encode(&self.recoveries);
        }
        self.ack = true;
        Ok(())
    }

    fn publish_recoveries(&self, shared: &Shared) {
        shared.reading.lock().unwrap().recording_recoveries = midi::encode(&self.recoveries);
    }

    pub fn publish_status(&self, reading: &mut super::Reading) {
        reading.status.recording = self.busy();
        reading.status.recording_finalizing = self.finalizing;
        reading.status.recording_ready = self.ready && !self.retained && !self.ack;
        reading.status.recording_retained = self.retained;
        reading.recording_peaks.clone_from(&self.peaks);
    }
}

fn send(shared: &Shared, command: Capture) -> Result<(), String> {
    shared.midi.broker.send(command).map_err(|e| e.to_string())
}

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_audio_record(
    audio: *const TimelineAudio,
    request: *const c_char,
) -> bool {
    let request = unsafe { CStr::from_ptr(request) };
    serde_json::from_slice(request.to_bytes())
        .is_ok_and(|request| unsafe { &*audio }.send(super::Command::Record(request)))
}

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_audio_midi_focus_lost(audio: *const TimelineAudio) {
    let _ = unsafe { &*audio }.send(super::Command::MidiFocusLost);
}

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_audio_retry_take(audio: *const TimelineAudio) -> bool {
    unsafe { &*audio }.send(super::Command::RetryTake)
}

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_audio_recording_peak(
    audio: *const TimelineAudio,
    id: *const c_char,
) -> f32 {
    let id = unsafe { CStr::from_ptr(id) };
    let Some(id) = id.to_str().ok().and_then(|id| id.parse::<Id>().ok()) else {
        return 0.0;
    };
    let reading = unsafe { &*audio }.shared.reading.lock().unwrap();
    reading
        .recording_peaks
        .get(&id)
        .map_or(0.0, |peak| f32::from_bits(peak.load(Ordering::Relaxed)))
}

macro_rules! take_json {
    ($function:ident, $field:ident) => {
        #[unsafe(no_mangle)]
        unsafe extern "C" fn $function(audio: *const TimelineAudio) -> *mut c_char {
            unsafe { &*audio }
                .shared
                .reading
                .lock()
                .unwrap()
                .$field
                .take()
                .map_or(ptr::null_mut(), CString::into_raw)
        }
    };
}
take_json!(timeline_audio_take_recording_reply, recording_reply);
take_json!(timeline_audio_take_recording_preview, recording_preview);

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_audio_recording_recoveries(
    audio: *const TimelineAudio,
) -> *mut c_char {
    let reading = unsafe { &*audio }.shared.reading.lock().unwrap();
    reading
        .recording_recoveries
        .clone()
        .map_or(ptr::null_mut(), CString::into_raw)
}
