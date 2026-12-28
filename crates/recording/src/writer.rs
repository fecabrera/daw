//! Storage has its own worker so slow snapshots and disks cannot stall live note release.
use super::preview::{AudioPreviewBuilder, TakePreview};
use super::service::{AudioTake, Inbox, Message};
use daw_core::Id;
use daw_output::recording::{Capture, ClockPort, MonitorInput};
use daw_output::{MidiAction, MidiReceipt};
use daw_project::{
    SaveSnapshot, Session,
    midi_recording::{CaptureAction, CaptureEvent, TakeJournal},
    recovery::{RecoveryEntry, RecoveryStore},
};
use rtrb::{Producer, RingBuffer};
use std::{
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};

type MonitorRequest = (daw_output::monitoring::Request, u32, Arc<ClockPort>);
type MonitorMailbox = Arc<Mutex<Option<Option<MonitorRequest>>>>;

#[derive(Default)]
struct Monitoring {
    desired: Option<MonitorRequest>,
    active: Option<MonitorInput>,
    published: Option<Arc<ClockPort>>,
    dirty: bool,
    restart: bool,
}

impl Monitoring {
    fn set(&mut self, next: Option<MonitorRequest>) {
        self.restart |= match (&self.desired, &next) {
            (Some((old, old_rate, old_clock)), Some((new, rate, clock))) => {
                !Arc::ptr_eq(old_clock, clock)
                    || old.device != new.device
                    || old_rate != rate
                    || self
                        .active
                        .as_ref()
                        .is_none_or(|input| !input.supports(new))
            }
            _ => true,
        };
        self.desired = next;
        self.dirty = true;
    }

    fn restart(&mut self) {
        if let Some(clock) = &self.published {
            clock.clear_monitor_routes();
        }
        self.active = None;
        self.restart = true;
        self.dirty = true;
    }

    fn update(&mut self, capture: Option<&Capture>, messages: &Inbox) {
        if !self.dirty {
            return;
        }
        let next = self.desired.as_ref();
        if let Some(old_clock) = &self.published
            && next.is_none_or(|(_, _, clock)| !Arc::ptr_eq(clock, old_clock))
        {
            // The previous stream has been stopped before clearing its route list.
            self.active = None;
            old_clock.clear_monitor_routes();
            self.published = None;
        }
        if std::mem::take(&mut self.restart) {
            self.active = None;
            if let Some((request, rate, clock)) = next.filter(|_| capture.is_none()) {
                match MonitorInput::open(clock, *rate, request) {
                    Ok(input) => self.active = Some(input),
                    Err(error) => {
                        let _ = messages.send(Message::Error(format!(
                            "Software input monitoring could not start. {error}"
                        )));
                    }
                }
            }
        }
        if let Some((request, _, clock)) = next {
            let usable = self.active.is_some()
                || capture
                    .is_some_and(|capture| capture.monitor_device_matches(clock, &request.device));
            if !usable {
                clock.clear_monitor_routes();
            }
            self.dirty = !clock.publish_monitor_routes(usable.then_some(request));
            self.published = Some(clock.clone());
        } else {
            self.dirty = false;
        }
    }
}

pub(super) enum Request {
    Begin {
        session: Session,
        targets: Vec<Id>,
        revision: u64,
        count_in: u64,
        audio: Option<(AudioTake, Arc<ClockPort>)>,
    },
    Snapshot(SaveSnapshot, u64, Option<PathBuf>),
    Acknowledge,
    Recover(RecoveryEntry),
    AdoptRecovery(RecoveryEntry, Session, mpsc::SyncSender<Result<(), String>>),
    OpenSaved(RecoveryEntry),
    Discard(RecoveryEntry),
    LeaveProject(Id),
    Retry,
    Shutdown,
}
pub(super) enum Status {
    StorageReady,
    BeginReady(u64),
    Idle,
    Fault,
}
struct StatusSender {
    updates: mpsc::SyncSender<Status>,
    broker: Option<std::thread::Thread>,
}
impl StatusSender {
    fn send(&self, status: Status) -> Result<(), mpsc::SendError<Status>> {
        self.updates.send(status)?;
        if let Some(broker) = &self.broker {
            broker.unpark();
        }
        Ok(())
    }
}

pub(super) struct Writer {
    control: mpsc::SyncSender<Request>,
    events: Producer<MidiReceipt>,
    status: mpsc::Receiver<Status>,
    terminal: Arc<AtomicU64>,
    preview_frame: Arc<AtomicU64>,
    last_frame: u64,
    monitor_mailbox: MonitorMailbox,
    worker: Option<std::thread::JoinHandle<()>>,
}
impl Writer {
    pub fn new(root: PathBuf, messages: Inbox, broker: Option<std::thread::Thread>) -> Self {
        let (control, requests) = mpsc::sync_channel(8);
        let (events, mut receipts) = RingBuffer::<MidiReceipt>::new(32768);
        let (status, updates) = mpsc::sync_channel(8);
        let status = StatusSender {
            updates: status,
            broker,
        };
        let terminal = Arc::new(AtomicU64::new(u64::MAX));
        let terminal_worker = terminal.clone();
        let preview_frame = Arc::new(AtomicU64::new(0));
        let preview_clock = preview_frame.clone();
        let monitor_mailbox: MonitorMailbox = Arc::default();
        let pending_monitor = monitor_mailbox.clone();
        let worker = std::thread::spawn(move || {
            let initialized = (|| {
                let choices = RecoveryStore::scan(&root)?;
                let _ = messages.send(Message::Recoveries(choices));
                RecoveryStore::create(&root)
            })();
            let store = match initialized {
                Ok(s) => s,
                Err(e) => {
                    let _ =
                        messages.send(Message::Error(format!("Recovery storage unavailable: {e}")));
                    return;
                }
            };
            let _ = messages.send(Message::StorageReady);
            let _ = status.send(Status::StorageReady);
            let mut take: Option<TakeJournal> = None;
            let mut audio_capture: Option<Capture> = None;
            let mut monitor = Monitoring::default();
            let mut audio_preview: Option<AudioPreviewBuilder> = None;
            let mut preview_project = Id::nil();
            let mut preview_update = Instant::now();
            let mut audio_end: Option<(u64, Instant)> = None;
            let mut last_midi_frame = 0;
            let mut audio_watermark = 0;
            let mut base = String::new();
            let mut revision = 0;
            let mut retry_base: Option<Session> = None;
            let mut synced = Instant::now();
            let mut interrupted = false;
            loop {
                if let Some(request) = pending_monitor.lock().unwrap().take() {
                    monitor.set(request);
                }
                for _ in 0..8 {
                    let request = match requests.try_recv() {
                        Ok(r) => r,
                        Err(mpsc::TryRecvError::Empty) => break,
                        Err(_) => return,
                    };
                    let recording_request =
                        matches!(&request, Request::Begin { .. } | Request::Retry);
                    let result: Result<(), String> = (|| {
                        match request {
                            Request::Shutdown => {
                                monitor.set(None);
                                monitor.update(None, &messages);
                                let closing = (|| {
                                    if let Some(j) = &mut take {
                                        j.sync()?;
                                    }
                                    store.clean_exit()
                                })();
                                if let Err(error) = closing {
                                    let _ = messages.send(Message::Error(format!(
                                        "Recovery shutdown: {error}"
                                    )));
                                }
                                // A storage failure must retain recovery data, never prevent exit.
                                return Err("__shutdown__".into());
                            }
                            Request::Begin {
                                session,
                                targets,
                                revision: rev,
                                count_in,
                                audio,
                            } => {
                                if take.is_some() {
                                    return Err("A MIDI take is already open".into());
                                }
                                base = daw_project::recovery::digest(&session.project)
                                    .map_err(|e| e.to_string())?;
                                revision = rev;
                                preview_project = session.project.project_id;
                                preview_clock.store(0, Ordering::Relaxed);
                                audio_preview = None;
                                interrupted = false;
                                last_midi_frame = 0;
                                audio_watermark = 0;
                                retry_base = Some(session.clone());
                                audio_end = None;
                                take = Some(if let Some((audio, clock)) = audio {
                                    let stereo: Vec<_> = audio
                                        .input
                                        .routes
                                        .iter()
                                        .map(|route| route.stereo)
                                        .collect();
                                    let project_rate = session.project.sample_rate_hz;
                                    let journal = TakeJournal::begin_audio(
                                        store.clone(),
                                        session,
                                        &targets,
                                        rev,
                                        &stereo,
                                        &audio.tracks,
                                    )
                                    .map_err(|e| e.to_string())?;
                                    monitor.restart();
                                    let request = monitor
                                        .desired
                                        .as_ref()
                                        .filter(|(request, _, output)| {
                                            Arc::ptr_eq(output, &clock)
                                                && request.device == audio.input.device
                                        })
                                        .map(|(request, _, _)| request);
                                    let capture = Capture::open_with_monitor(
                                        &clock,
                                        project_rate,
                                        audio.input,
                                        request,
                                    )
                                    .and_then(|mut capture| {
                                        capture.prepare()?;
                                        Ok(capture)
                                    });
                                    let capture = match capture {
                                        Ok(capture) => capture,
                                        Err(error) => {
                                            journal.cancel_preflight().map_err(|cleanup| {
                                                format!("{error}. Take cleanup: {cleanup}")
                                            })?;
                                            return Err(error);
                                        }
                                    };
                                    let _ = messages.send(Message::AudioPeak(
                                        audio
                                            .tracks
                                            .iter()
                                            .map(|&(id, route)| (id, capture.peaks[route].clone()))
                                            .collect(),
                                    ));
                                    audio_preview =
                                        Some(AudioPreviewBuilder::new(audio.tracks, stereo.len()));
                                    audio_capture = Some(capture);
                                    journal
                                } else {
                                    TakeJournal::begin(store.clone(), session, &targets, rev)
                                        .map_err(|e| e.to_string())?
                                });
                                let _ = status.send(Status::BeginReady(count_in));
                            }
                            Request::Snapshot(snapshot, rev, folder) => {
                                if take.is_none()
                                    && !store.folder.join("active-take").exists()
                                    && !store.folder.join("recovered-pending").exists()
                                {
                                    store
                                        .checkpoint(snapshot, rev, folder, None)
                                        .map_err(|e| e.to_string())?;
                                }
                            }
                            Request::Acknowledge => {
                                TakeJournal::acknowledge(&store).map_err(|e| e.to_string())?;
                                retry_base = None;
                                let _ = messages.send(Message::TakeRetained(false));
                            }
                            Request::LeaveProject(id) => {
                                store.discard_project(id).map_err(|e| e.to_string())?
                            }
                            Request::Discard(entry) => {
                                RecoveryStore::discard(&entry).map_err(|e| e.to_string())?
                            }
                            Request::AdoptRecovery(entry, session, reply) => {
                                let _ = reply.send(adopt_recovery(&store, &entry, &session));
                            }
                            Request::OpenSaved(entry) => {
                                if let Some(folder) = &entry.original_folder {
                                    let s = Session::open_document(folder)
                                        .map_err(|e| e.to_string())?
                                        .into_editor_session();
                                    let _ = messages.send(Message::Recovered(s));
                                }
                                RecoveryStore::discard(&entry).map_err(|e| e.to_string())?;
                            }
                            Request::Recover(entry) => {
                                let s =
                                    RecoveryStore::recover(&entry).map_err(|e| e.to_string())?;
                                adopt_recovery(&store, &entry, &s)?;
                                let _ = messages.send(Message::Recovered(s));
                            }
                            Request::Retry => {
                                let entry = TakeJournal::recover_pending(&store)
                                    .map_err(|e| e.to_string())?
                                    .ok_or("No interrupted MIDI take is available")?;
                                let document = Session::open_document(&entry.generation)
                                    .map_err(|e| e.to_string())?
                                    .into_editor_session();
                                let original = retry_base.as_ref().ok_or(
                                    "Reopen the retained recovery after restarting SoundDesk",
                                )?;
                                let mut candidate = original.clone();
                                candidate.project = document.project.clone();
                                for asset in &mut candidate.project.assets {
                                    if let Some(before) =
                                        original.project.assets.iter().find(|a| a.id == asset.id)
                                    {
                                        asset.source = before.source.clone();
                                    }
                                }
                                candidate
                                    .load_recovered_recordings(&document, original)
                                    .map_err(|e| e.to_string())?;
                                candidate.project.validate().map_err(|e| e.to_string())?;
                                let _ = messages.send(Message::Take {
                                    base: base.clone(),
                                    session: candidate,
                                });
                            }
                        }
                        Ok(())
                    })();
                    if let Err(error) = result {
                        if error == "__shutdown__" {
                            return;
                        }
                        let _ = messages.send(Message::Error(error));
                        if recording_request && take.is_none() {
                            let _ = status.send(Status::Idle);
                            let _ = messages.send(Message::Recording(false));
                        }
                    }
                }
                for _ in 0..4096 {
                    let Ok(receipt) = receipts.pop() else {
                        break;
                    };
                    if interrupted {
                        continue;
                    }
                    let Some(journal) = &mut take else {
                        continue;
                    };
                    if audio_end.is_some() {
                        continue;
                    }
                    let result = match receipt.action {
                        MidiAction::Record { .. } => journal.start(receipt.frame),
                        MidiAction::Route { track, enabled } => journal.event(CaptureEvent {
                            frame: receipt.frame,
                            action: CaptureAction::Route { track, enabled },
                        }),
                        MidiAction::Attack {
                            token,
                            pitch,
                            velocity,
                        } => journal.event(CaptureEvent {
                            frame: receipt.frame,
                            action: CaptureAction::Attack {
                                token,
                                pitch,
                                velocity,
                            },
                        }),
                        MidiAction::ChannelAttack {
                            token,
                            pitch,
                            velocity,
                            channel,
                        } => journal.event(CaptureEvent {
                            frame: receipt.frame,
                            action: CaptureAction::ChannelAttack {
                                token,
                                pitch,
                                velocity,
                                channel,
                            },
                        }),
                        MidiAction::Release { token } => journal.event(CaptureEvent {
                            frame: receipt.frame,
                            action: CaptureAction::Release { token },
                        }),
                        MidiAction::Silence => {
                            let frame = receipt.frame.max(last_midi_frame);
                            journal.event(CaptureEvent {
                                frame,
                                action: CaptureAction::ReleaseAll,
                            })
                        }
                        MidiAction::CaptureWatermark => {
                            audio_watermark = audio_watermark.max(receipt.frame);
                            continue;
                        }
                        _ => {
                            if audio_capture.is_some() {
                                audio_end = Some((receipt.frame, Instant::now()));
                                audio_watermark = receipt.frame;
                            } else {
                                finish(
                                    &mut take,
                                    receipt.frame,
                                    revision,
                                    &base,
                                    &messages,
                                    &status,
                                );
                            }
                            continue;
                        }
                    };
                    if let Err(error) = result {
                        interrupted = true;
                        let _ = status.send(Status::Fault);
                        let _ = messages
                            .send(Message::Error(format!("MIDI take interrupted: {error}")));
                        terminal_worker.store(receipt.frame, Ordering::Release);
                    }
                    last_midi_frame = last_midi_frame.max(receipt.frame);
                }
                if receipts.is_empty() {
                    let cutoff = terminal_worker.swap(u64::MAX, Ordering::AcqRel);
                    if cutoff != u64::MAX {
                        if audio_capture.is_some() {
                            audio_end.get_or_insert((cutoff, Instant::now()));
                        } else {
                            finish(&mut take, cutoff, revision, &base, &messages, &status);
                        }
                    }
                }
                if let (Some(capture), Some(journal)) = (&mut audio_capture, &mut take) {
                    let poll = if interrupted {
                        Ok(())
                    } else {
                        capture.poll_through(audio_watermark, |frame| {
                            journal.audio_frame(frame).map_err(|e| e.to_string())?;
                            if let Some(preview) = &mut audio_preview {
                                preview.push(frame);
                            }
                            Ok(())
                        })
                    };
                    if !interrupted && (capture.faulted() || poll.is_err()) {
                        interrupted = true;
                        let _ = status.send(Status::Fault);
                        let reason = poll.err().unwrap_or_else(|| {
                            "lost or discontinuous capture clock, input, or queue data".into()
                        });
                        let _ = messages
                            .send(Message::Error(format!("Audio take interrupted: {reason}")));
                        audio_end.get_or_insert((
                            capture
                                .origin()
                                .unwrap_or(0)
                                .saturating_add(capture.delivered()),
                            Instant::now(),
                        ));
                    }
                    if let Some((cutoff, since)) = audio_end
                        && (capture.ended()
                            || capture.origin().is_none()
                            || interrupted
                            || since.elapsed() >= Duration::from_secs(2))
                    {
                        if !capture.ended() && capture.origin().is_some() && !interrupted {
                            let _ = messages.send(Message::Error("Audio input ended before the playback tail was verified. The valid recording prefix was kept.".into()));
                        }
                        audio_capture = None;
                        monitor.restart();
                        audio_end = None;
                        let _ = messages.send(Message::AudioPeak(Vec::new()));
                        finish(&mut take, cutoff, revision, &base, &messages, &status);
                    }
                }
                if preview_update.elapsed() >= Duration::from_millis(50) {
                    preview_update = Instant::now();
                    if let Some(journal) = &take
                        && let Some((start, midi)) =
                            journal.midi_preview(preview_clock.load(Ordering::Relaxed))
                    {
                        let _ = messages.send(Message::RecordingPreview(Box::new(TakePreview {
                            project: preview_project,
                            start,
                            audio: audio_preview.as_mut().map(AudioPreviewBuilder::snapshot),
                            midi,
                            sealed_at: audio_end.map(|(frame, _)| frame),
                        })));
                    }
                }
                if synced.elapsed() >= Duration::from_millis(250) {
                    if let Some(j) = &mut take
                        && let Err(error) = j.sync()
                    {
                        interrupted = true;
                        let _ = status.send(Status::Fault);
                        let _ = messages.send(Message::Error(error.to_string()));
                        terminal_worker.store(0, Ordering::Release);
                    }
                    synced = Instant::now();
                }
                monitor.update(audio_capture.as_ref(), &messages);
                if take.is_some() || audio_capture.is_some() || audio_end.is_some() {
                    std::thread::sleep(Duration::from_millis(1));
                } else if monitor.dirty {
                    std::thread::park_timeout(Duration::from_millis(10));
                } else if receipts.is_empty() && terminal_worker.load(Ordering::Acquire) == u64::MAX
                {
                    // All other producers publish before unparking this worker.
                    std::thread::park();
                }
            }
        });
        Self {
            control,
            events,
            status: updates,
            terminal,
            preview_frame,
            last_frame: 0,
            monitor_mailbox,
            worker: Some(worker),
        }
    }
    /// Coalesce routing updates while the worker prepares or finalizes a take.
    pub fn monitor(&self, request: Option<MonitorRequest>) {
        *self.monitor_mailbox.lock().unwrap() = Some(request);
        self.wake();
    }

    pub fn request(&self, request: Request) -> Result<(), String> {
        self.control
            .try_send(request)
            .map_err(|_| "Recovery worker is busy or unavailable".to_owned())?;
        self.wake();
        Ok(())
    }
    pub fn packet(&mut self, receipt: MidiReceipt) -> Result<(), String> {
        if self.events.push(receipt).is_err() {
            self.interrupt(self.last_frame);
            return Err(
                "MIDI recording queue overflow; take interrupted at its accepted prefix".into(),
            );
        }
        self.last_frame = receipt.frame;
        self.wake();
        Ok(())
    }
    pub fn interrupt(&self, frame: u64) {
        self.terminal.store(frame, Ordering::Release);
        self.wake();
    }
    fn wake(&self) {
        if let Some(worker) = &self.worker {
            worker.thread().unpark();
        }
    }
    pub fn preview_frame(&self, frame: u64) {
        self.preview_frame.fetch_max(frame, Ordering::Relaxed);
    }
    pub fn poll(&self) -> Option<Status> {
        self.status.try_recv().ok()
    }
}
fn finish(
    take: &mut Option<TakeJournal>,
    frame: u64,
    revision: u64,
    base: &str,
    messages: &Inbox,
    status: &StatusSender,
) {
    let Some(journal) = take.take() else {
        return;
    };
    match journal.finish(frame, revision.saturating_add(1)) {
        Ok((session, _)) => {
            let _ = messages.send(Message::Take {
                base: base.into(),
                session,
            });
        }
        Err(error) => {
            let _ = messages.send(Message::TakeRetained(true));
            let _ = messages.send(Message::Error(format!(
                "The take is retained for recovery: {error}"
            )));
        }
    }
    let _ = messages.send(Message::Recording(false));
    let _ = status.send(Status::Idle);
}
fn adopt_recovery(store: &RecoveryStore, entry: &RecoveryEntry, s: &Session) -> Result<(), String> {
    if let Some(before) = &s.recovered_take_before {
        let checkpoint = store
            .checkpoint(
                before.save_snapshot(None).map_err(|e| e.to_string())?,
                entry.revision,
                entry.original_folder.clone(),
                None,
            )
            .map_err(|e| e.to_string())?;
        store
            .checkpoint_take(
                s.save_snapshot(None).map_err(|e| e.to_string())?,
                entry.revision.saturating_add(1),
                entry.original_folder.clone(),
                entry.applied_take.unwrap_or_else(Id::new_v4),
                checkpoint.generation,
            )
            .map_err(|e| e.to_string())?;
        daw_project::recovery::mark_recovered_pending(store).map_err(|e| e.to_string())?;
    } else {
        store
            .checkpoint(
                s.save_snapshot(None).map_err(|e| e.to_string())?,
                entry.revision.saturating_add(1),
                entry.original_folder.clone(),
                entry.applied_take,
            )
            .map_err(|e| e.to_string())?;
    }
    RecoveryStore::discard_claimed(entry, s).map_err(|e| e.to_string())?;
    Ok(())
}

impl Drop for Writer {
    fn drop(&mut self) {
        self.wake();
        let _ = self.control.send(Request::Shutdown);
        if let Some(worker) = self.worker.take() {
            worker.thread().unpark();
            let _ = worker.join();
        }
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    fn wait_status(writer: &Writer, ready: impl Fn(Status) -> bool) {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            if writer.poll().is_some_and(&ready) {
                return;
            }
            assert!(Instant::now() < deadline, "storage worker timed out");
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    fn wait_take(inbox: &Inbox) -> Session {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            if let Ok(Message::Take { session, .. }) = inbox.try_recv() {
                return session;
            }
            assert!(Instant::now() < deadline, "take publication timed out");
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    #[test]
    fn pending_whole_take_survives_autosave_and_retry_keeps_its_identities() {
        let root = std::env::temp_dir().join(format!("daw-writer-pending-{}", Id::new_v4()));
        let inbox = Inbox::default();
        let mut writer = Writer::new(root.clone(), inbox.clone(), None);
        wait_status(&writer, |s| matches!(s, Status::StorageReady));
        let mut session = Session::default();
        let a = session.project.add_midi_track().unwrap();
        let b = session.project.add_midi_track().unwrap();
        writer
            .request(Request::Begin {
                session: session.clone(),
                targets: vec![a, b],
                revision: 0,
                count_in: 0,
                audio: None,
            })
            .unwrap();
        wait_status(&writer, |s| matches!(s, Status::BeginReady(0)));
        let token = Id::new_v4();
        for (sequence, (frame, action)) in [
            (0, MidiAction::Record { count_in_frames: 0 }),
            (
                0,
                MidiAction::Attack {
                    token,
                    pitch: 60,
                    velocity: 100,
                },
            ),
        ]
        .into_iter()
        .enumerate()
        {
            writer
                .packet(MidiReceipt {
                    action,
                    frame,
                    clock: frame,
                    sequence: sequence as u64,
                })
                .unwrap();
        }
        writer.preview_frame(12_000);
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            if let Ok(Message::RecordingPreview(preview)) = inbox.try_recv()
                && preview.midi.iter().all(|track| track.end == 12_000)
                && preview.midi.iter().any(|track| !track.notes.is_empty())
            {
                assert_eq!(preview.start, 0);
                assert_eq!(preview.midi.len(), 2);
                for track in &preview.midi {
                    assert_eq!(
                        track.notes,
                        [daw_project::midi_recording::PreviewNote {
                            start: 0,
                            end: 12_000,
                            pitch: 60,
                            held: true,
                        }]
                    );
                }
                break;
            }
            assert!(Instant::now() < deadline, "recording preview timed out");
            std::thread::sleep(Duration::from_millis(5));
        }
        for (sequence, action) in [MidiAction::Release { token }, MidiAction::Seal]
            .into_iter()
            .enumerate()
        {
            writer
                .packet(MidiReceipt {
                    action,
                    frame: 24_000,
                    clock: 24_000,
                    sequence: sequence as u64 + 2,
                })
                .unwrap();
        }
        wait_status(&writer, |s| matches!(s, Status::Idle));
        let first = wait_take(&inbox);
        assert_eq!(first.project.tracks[0].clips.len(), 1);
        assert_eq!(first.project.tracks[1].clips.len(), 1);
        writer
            .request(Request::Snapshot(
                session.save_snapshot(None).unwrap(),
                99,
                None,
            ))
            .unwrap();
        writer.request(Request::Retry).unwrap();
        let retry = wait_take(&inbox);
        assert_eq!(retry.project, first.project);
        let owner = std::fs::read_dir(&root)
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path();
        let generations = std::fs::read_dir(owner)
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.path().join("recovery.json").exists())
            .count();
        assert_eq!(
            generations, 2,
            "autosave must not supersede an unacknowledged take"
        );
        drop(writer);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn storage_failure_during_shutdown_does_not_block_exit() {
        let root = std::env::temp_dir().join(format!("daw-writer-exit-{}", Id::new_v4()));
        let writer = Writer::new(root.clone(), Inbox::default(), None);
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            if matches!(writer.poll(), Some(Status::StorageReady)) {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "recovery writer did not initialize"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
        // Simulate storage disappearing after initialization. No user data is involved.
        std::fs::remove_dir_all(&root).unwrap();
        let (finished, receiver) = mpsc::channel();
        std::thread::spawn(move || {
            drop(writer);
            let _ = finished.send(());
        });
        receiver
            .recv_timeout(Duration::from_secs(5))
            .expect("storage failure must not prevent shutdown");
    }
}
