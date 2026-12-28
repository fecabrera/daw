//! Device/broker/capture worker. No input or recording loop runs on the UI thread.
use crate::writer::{Request as WriteRequest, Status as WriteStatus, Writer};
use daw_core::Id;
use daw_output::recording::InputRequest;
use daw_output::{MidiAction, MidiSender};
use daw_project::{SaveSnapshot, Session, recovery::RecoveryEntry};
use rtrb::{Producer, RingBuffer};
use std::{
    collections::VecDeque,
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MidiDevice {
    pub id: String,
    pub name: String,
}
pub enum MidiConnectError {
    Missing(String),
    Other(String),
}

impl MidiConnectError {
    fn message(self, device: String) -> Message {
        match self {
            Self::Missing(error) => Message::MissingDevice { device, error },
            Self::Other(error) => Message::Error(error),
        }
    }
}

/// Native implementations live in desktop. Backend calls run only on the broker.
pub trait MidiBackend: Send {
    fn devices(&mut self) -> Result<Vec<MidiDevice>, String>;
    fn connect(&mut self, device: &str, ingress: MidiIngress) -> Result<(), MidiConnectError>;
    fn disconnect(&mut self);
}
#[derive(Clone, Copy)]
struct RawMidi {
    bytes: [u8; 3],
    at: Instant,
    sequence: u64,
    connection: u64,
}
pub struct MidiIngress {
    tx: Producer<RawMidi>,
    sequence: Arc<AtomicU64>,
    connection: u64,
    overflow: Arc<AtomicBool>,
    emergency: Option<Arc<AtomicU64>>,
}
impl MidiIngress {
    /// Native callback entry. Ignore unsupported/system messages; never allocate or wait.
    pub fn receive(&mut self, bytes: &[u8]) {
        if bytes.len() != 3
            || !matches!(bytes[0] & 0xf0, 0x80 | 0x90 | 0xb0)
            || bytes[1] > 127
            || bytes[2] > 127
        {
            return;
        }
        if self
            .tx
            .push(RawMidi {
                bytes: [bytes[0], bytes[1], bytes[2]],
                at: Instant::now(),
                sequence: self.sequence.fetch_add(1, Ordering::AcqRel),
                connection: self.connection,
            })
            .is_err()
        {
            self.overflow.store(true, Ordering::Release);
            if let Some(epoch) = &self.emergency {
                epoch.fetch_add(1, Ordering::AcqRel);
            }
        }
    }
}
pub enum Command {
    Connect(Option<String>, Option<u8>, i16),
    Configure(
        Option<String>,
        Option<u8>,
        i16,
        mpsc::SyncSender<Result<(), MidiConnectError>>,
    ),
    RefreshDevices,
    Output(MidiSender),
    DetachOutput,
    Routes(Vec<Id>, Vec<Id>),
    Monitor(daw_output::monitoring::Request, u32),
    Record(Session, u64, u64, Option<AudioTake>),
    Boundary(MidiAction),
    FocusLost,
    Snapshot(SaveSnapshot, u64, Option<PathBuf>),
    Acknowledge,
    Retry,
    Recover(RecoveryEntry),
    AdoptRecovery(RecoveryEntry, Session, mpsc::SyncSender<Result<(), String>>),
    OpenSaved(RecoveryEntry),
    Discard(RecoveryEntry),
    LeaveProject(Id),
    Shutdown,
}
pub struct AudioTake {
    pub input: InputRequest,
    pub tracks: Vec<(Id, usize)>,
    pub midi_targets: Vec<Id>,
}
pub enum Message {
    StorageReady,
    TakeRetained(bool),
    Devices(Vec<MidiDevice>),
    Connected(bool),
    MissingDevice { device: String, error: String },
    Error(String),
    Recording(bool),
    Take { base: String, session: Session },
    Pitch(u8, Vec<Id>),
    Recoveries(Vec<RecoveryEntry>),
    Recovered(Session),
    AudioPeak(Vec<(Id, Arc<std::sync::atomic::AtomicU32>)>),
    RecordingPreview(Box<crate::preview::TakePreview>),
}
#[derive(Clone, Default)]
pub struct Inbox(Arc<Mutex<InboxState>>);

#[derive(Default)]
struct InboxState {
    queue: VecDeque<Message>,
    wake_ui: Option<Arc<dyn Fn() + Send + Sync>>,
    notifier: Option<std::thread::Thread>,
}
impl Inbox {
    pub fn register(&self, wake_ui: impl Fn() + Send + Sync + 'static) {
        if let Ok(mut state) = self.0.lock()
            && state.wake_ui.is_none()
        {
            state.wake_ui = Some(Arc::new(wake_ui));
        }
        // The registering frame immediately drains retained messages.
    }

    pub fn send(&self, message: Message) -> Result<(), ()> {
        let mut state = self.0.lock().map_err(|_| ())?;
        let queue = &mut state.queue;
        let wake = queue.is_empty();
        // Coalesce transient status. Critical whole-take outcomes stay queued until polled.
        queue.retain(|old| {
            !matches!(
                (old, &message),
                (Message::Devices(_), Message::Devices(_))
                    | (Message::Connected(_), Message::Connected(_))
                    | (Message::Recording(_), Message::Recording(_))
                    | (Message::AudioPeak(_), Message::AudioPeak(_))
                    | (Message::RecordingPreview(_), Message::RecordingPreview(_))
            )
        });
        if queue.len() >= 256 {
            if let Some(index) = queue.iter().position(|m| {
                matches!(
                    m,
                    Message::Pitch(..)
                        | Message::Devices(..)
                        | Message::Error(..)
                        | Message::RecordingPreview(_)
                )
            }) {
                queue.remove(index);
            } else {
                return Err(());
            }
        }
        queue.push_back(message);
        if wake && let Some(notifier) = &state.notifier {
            notifier.unpark();
        }
        Ok(())
    }
    fn notify_ui(&self, stopped: &AtomicBool) {
        loop {
            if stopped.load(Ordering::Acquire) {
                return;
            }
            let wake_ui = self.0.lock().ok().and_then(|state| {
                (!state.queue.is_empty())
                    .then(|| state.wake_ui.clone())
                    .flatten()
            });
            if let Some(wake_ui) = wake_ui {
                wake_ui();
            }
            // No UI lock or platform wake belongs on the live-input broker.
            std::thread::park();
        }
    }

    pub fn try_recv(&self) -> Result<Message, mpsc::TryRecvError> {
        self.0
            .lock()
            .map_err(|_| mpsc::TryRecvError::Disconnected)?
            .queue
            .pop_front()
            .ok_or(mpsc::TryRecvError::Empty)
    }
}
struct Control {
    command: Command,
    at: Instant,
    sequence: u64,
}
enum Work {
    Control(Box<Control>),
    Raw(RawMidi),
}
impl Work {
    fn sequence(&self) -> u64 {
        match self {
            Self::Control(c) => c.sequence,
            Self::Raw(r) => r.sequence,
        }
    }
}
pub enum SendError {
    Full,
    Stopped,
}

impl std::fmt::Display for SendError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Full => "MIDI control queue is full",
            Self::Stopped => "MIDI control service stopped",
        })
    }
}

pub struct Service {
    tx: mpsc::SyncSender<Box<Control>>,
    sequence: Arc<AtomicU64>,
    pub rx: Inbox,
    emergency: Arc<AtomicBool>,
    worker: Option<std::thread::JoinHandle<()>>,
    notifier: Option<std::thread::JoinHandle<()>>,
    notifier_stopped: Arc<AtomicBool>,
}
impl Service {
    pub fn new(mut backend: Box<dyn MidiBackend>, root: PathBuf) -> Self {
        let (tx, commands) = mpsc::sync_channel(32);
        let sequence = Arc::new(AtomicU64::new(0));
        let input_sequence = sequence.clone();
        let messages = Inbox::default();
        let rx = messages.clone();
        let notifier_stopped = Arc::new(AtomicBool::new(false));
        let notifier = {
            let inbox = messages.clone();
            let stopped = notifier_stopped.clone();
            std::thread::spawn(move || inbox.notify_ui(&stopped))
        };
        messages.0.lock().unwrap().notifier = Some(notifier.thread().clone());
        let emergency = Arc::new(AtomicBool::new(false));
        let panic = emergency.clone();
        let worker = std::thread::spawn(move || {
            let result = run(
                &mut *backend,
                root,
                commands,
                &messages,
                panic,
                input_sequence,
            );
            backend.disconnect();
            if let Err(error) = result {
                let _ = messages.send(Message::Error(error));
            }
        });
        Self {
            tx,
            sequence,
            rx,
            emergency,
            worker: Some(worker),
            notifier: Some(notifier),
            notifier_stopped,
        }
    }
    fn enqueue(&self, command: Command) -> Result<(), mpsc::TrySendError<Box<Control>>> {
        self.tx.try_send(Box::new(Control {
            command,
            at: Instant::now(),
            sequence: self.sequence.fetch_add(1, Ordering::AcqRel),
        }))?;
        self.wake();
        Ok(())
    }

    pub fn send(&self, command: Command) -> Result<(), SendError> {
        self.enqueue(command).map_err(|error| match error {
            mpsc::TrySendError::Full(_) => SendError::Full,
            mpsc::TrySendError::Disconnected(_) => SendError::Stopped,
        })
    }

    pub fn is_stopped(&self) -> bool {
        self.worker
            .as_ref()
            .is_none_or(|worker| worker.is_finished())
    }

    pub fn attach_output(&self, pending: &mut Option<MidiSender>) -> Result<bool, &'static str> {
        let Some(sender) = pending.take() else {
            return Ok(false);
        };
        match self.enqueue(Command::Output(sender)) {
            Ok(()) => Ok(true),
            Err(mpsc::TrySendError::Full(control)) => {
                if let Command::Output(sender) = control.command {
                    *pending = Some(sender);
                }
                Ok(false)
            }
            Err(mpsc::TrySendError::Disconnected(_)) => Err("MIDI control service stopped"),
        }
    }

    fn wake(&self) {
        if let Some(worker) = &self.worker {
            worker.thread().unpark();
        }
    }

    pub fn panic(&self) {
        self.emergency.store(true, Ordering::Release);
        self.wake();
    }
    pub fn focus_lost(&self) {
        let _ = self.send(Command::FocusLost);
    }
}
impl Drop for Service {
    fn drop(&mut self) {
        self.panic();
        let _ = self.tx.send(Box::new(Control {
            command: Command::Shutdown,
            at: Instant::now(),
            sequence: self.sequence.fetch_add(1, Ordering::AcqRel),
        }));
        if let Some(worker) = self.worker.take() {
            worker.thread().unpark();
            let _ = worker.join();
        }
        self.notifier_stopped.store(true, Ordering::Release);
        if let Some(notifier) = self.notifier.take() {
            notifier.thread().unpark();
            // A repaint may be waiting for the frame that is currently dropping us.
            // The notifier owns only its inbox and exits after that wake returns.
        }
    }
}
fn run(
    backend: &mut dyn MidiBackend,
    root: PathBuf,
    commands: mpsc::Receiver<Box<Control>>,
    messages: &Inbox,
    panic: Arc<AtomicBool>,
    input_sequence: Arc<AtomicU64>,
) -> Result<(), String> {
    let mut writer = Writer::new(root, messages.clone(), Some(std::thread::current()));
    let mut storage_ready = false;
    let mut take_busy = false;
    let mut record_sent = false;
    let mut capture_started = false;
    let mut audio_take = false;
    let mut cancelled = false;
    let overflow = Arc::new(AtomicBool::new(false));
    let (mut ingress, mut raw) = RingBuffer::new(8192);
    let mut output: Option<MidiSender> = None;
    let mut monitor_requested = false;
    let mut routes = Vec::new();
    let mut monitoring = Vec::new();
    let mut selected_device: Option<String> = None;
    let mut channel = None;
    let mut recording_offset_ms = 0;
    let mut enumeration_error: Option<String> = None;
    let mut known_devices = None;
    let mut connection = 0_u64;
    let mut performance = daw_project::midi_input::MidiPerformance::default();
    let mut last_frame = 0;
    let mut fault_handled = false;
    let mut enumerated = Instant::now() - Duration::from_secs(1);
    let mut refresh_devices = false;
    let mut work = Vec::with_capacity(8224);
    loop {
        while let Some(status) = writer.poll() {
            match status {
                WriteStatus::StorageReady => storage_ready = true,
                WriteStatus::Fault => {
                    if let Some(o) = &output {
                        o.panic();
                    }
                }
                WriteStatus::Idle => {
                    take_busy = false;
                    record_sent = false;
                    capture_started = false;
                    audio_take = false;
                    cancelled = false;
                }
                WriteStatus::BeginReady(count_in_frames) => {
                    if !cancelled && (audio_take || !routes.is_empty()) {
                        if let Some(o) = &mut output {
                            match o.send(MidiAction::Record { count_in_frames }) {
                                Ok(()) => record_sent = true,
                                Err(error) => {
                                    writer.interrupt(last_frame);
                                    let _ = messages.send(Message::Error(error));
                                }
                            }
                        }
                    } else {
                        writer.interrupt(last_frame);
                    }
                }
            }
        }
        if monitor_requested && output.as_ref().is_some_and(MidiSender::output_closed) {
            writer.monitor(None);
            monitor_requested = false;
        }
        let fault = overflow.swap(false, Ordering::AcqRel)
            || output.as_ref().is_some_and(MidiSender::failed);
        let emergency = panic.swap(false, Ordering::AcqRel) || (fault && !fault_handled);
        if fault {
            fault_handled = true;
        }
        if emergency {
            if let Some(o) = &output {
                o.panic();
            }
            performance.silence();
            while raw.pop().is_ok() {}
            if take_busy {
                cancelled = true;
                if fault || !record_sent {
                    writer.interrupt(
                        output
                            .as_mut()
                            .map_or(last_frame, |o| o.last_frame().max(last_frame)),
                    );
                }
            }
            if fault && selected_device.is_some() {
                backend.disconnect();
                selected_device = None;
                let _ = messages.send(Message::Connected(false));
            }
        }
        for _ in 0..32 {
            match commands.try_recv() {
                Ok(c) => work.push(Work::Control(c)),
                Err(mpsc::TryRecvError::Empty) => break,
                Err(_) => return Ok(()),
            }
        }
        for _ in 0..8192 {
            match raw.pop() {
                Ok(packet) => work.push(Work::Raw(packet)),
                Err(_) => break,
            }
        }
        work.sort_unstable_by_key(Work::sequence);
        for event in work.drain(..) {
            let (command, control_at) = match event {
                Work::Control(control) => {
                    let Control { command, at, .. } = *control;
                    (command, at)
                }
                Work::Raw(packet) => {
                    if packet.connection != connection {
                        continue;
                    }
                    if let Some(o) = &mut output {
                        let result = performance.process(packet.bytes, channel, |event| {
                            use daw_project::midi_input::MidiInputEvent;
                            let action = match event {
                                MidiInputEvent::Attack {
                                    token,
                                    pitch,
                                    velocity,
                                } => MidiAction::ChannelAttack {
                                    token,
                                    channel: packet.bytes[0] & 15,
                                    pitch,
                                    velocity,
                                },
                                MidiInputEvent::Release { token } => MidiAction::Release { token },
                                MidiInputEvent::Panic => MidiAction::Panic,
                            };
                            let sent = o.send_at(action, packet.at);
                            if let MidiAction::ChannelAttack { pitch, .. } = action {
                                let _ = messages.send(Message::Pitch(pitch, monitoring.clone()));
                            }
                            sent
                        });
                        if let Err(error) = result {
                            panic.store(true, Ordering::Release);
                            let _ = messages.send(Message::Error(error));
                        }
                    }
                    continue;
                }
            };
            let result: Result<(), String> = (|| {
                match command {
                    Command::LeaveProject(id) => {
                        if monitor_requested {
                            writer.monitor(None);
                            monitor_requested = false;
                        }
                        writer.request(WriteRequest::LeaveProject(id))?;
                    }
                    Command::Shutdown => return Err("__shutdown__".into()),
                    Command::RefreshDevices => refresh_devices = true,
                    command @ (Command::Connect(..) | Command::Configure(..)) => {
                        let (device, filter, offset, reply) = match command {
                            Command::Connect(device, filter, offset) => {
                                (device, filter, offset, None)
                            }
                            Command::Configure(device, filter, offset, reply) => {
                                (device, filter, offset, Some(reply))
                            }
                            _ => unreachable!(),
                        };
                        let requested = device.clone();
                        let result = (|| {
                            if take_busy {
                                return Err(MidiConnectError::Other(
                                    "Finish the take before changing the input".into(),
                                ));
                            }
                            backend.disconnect();
                            selected_device = None;
                            let _ = messages.send(Message::Connected(false));
                            connection = connection.wrapping_add(1);
                            fault_handled = false;
                            if let Some(o) = &mut output {
                                o.reset_input();
                                o.send(MidiAction::Panic).map_err(MidiConnectError::Other)?;
                                for track in &routes {
                                    o.send(MidiAction::Route {
                                        track: *track,
                                        enabled: false,
                                    })
                                    .map_err(MidiConnectError::Other)?;
                                }
                            }
                            performance.disconnect();
                            let (tx, rx) = RingBuffer::new(8192);
                            ingress = tx;
                            raw = rx;
                            channel = filter;
                            recording_offset_ms = offset;
                            if let Some(sender) = &mut output {
                                sender.set_recording_offset_ms(offset);
                            }
                            if let Some(id) = &device
                                && let Err(error) = backend.connect(
                                    id,
                                    MidiIngress {
                                        tx: std::mem::replace(&mut ingress, RingBuffer::new(1).0),
                                        sequence: input_sequence.clone(),
                                        connection,
                                        overflow: overflow.clone(),
                                        emergency: output
                                            .as_ref()
                                            .map(MidiSender::emergency_handle),
                                    },
                                )
                            {
                                return Err(error);
                            }
                            selected_device = device;
                            if let Some(o) = &mut output {
                                for track in &routes {
                                    o.send(MidiAction::Route {
                                        track: *track,
                                        enabled: selected_device.is_some(),
                                    })
                                    .map_err(MidiConnectError::Other)?;
                                }
                            }
                            let _ = messages.send(Message::Connected(selected_device.is_some()));
                            Ok(())
                        })();
                        if let Some(reply) = reply {
                            let _ = reply.try_send(result);
                        } else if let Err(error) = result {
                            let _ = messages.send(error.message(requested.unwrap_or_default()));
                        }
                    }
                    Command::Monitor(request, rate) => {
                        let next = output
                            .as_ref()
                            .filter(|output| !output.output_closed() && !request.routes.is_empty())
                            .map(|output| (request, rate, output.recording_clock()));
                        let requested = next.is_some();
                        if requested || monitor_requested {
                            writer.monitor(next);
                            monitor_requested = requested;
                        }
                    }
                    Command::DetachOutput => {
                        if monitor_requested {
                            writer.monitor(None);
                            monitor_requested = false;
                        }
                        if let Some(previous) = output.take() {
                            previous.panic();
                            if take_busy {
                                cancelled = true;
                                writer.interrupt(last_frame);
                            }
                        }
                    }
                    Command::Output(mut sender) => {
                        sender.set_recording_offset_ms(recording_offset_ms);
                        if let Some(previous) = &output {
                            if monitor_requested {
                                writer.monitor(None);
                                monitor_requested = false;
                            }
                            previous.panic();
                        }
                        if let Some(device) = selected_device.as_ref() {
                            backend.disconnect();
                            connection = connection.wrapping_add(1);
                            performance.disconnect();
                            let (tx, rx) = RingBuffer::new(8192);
                            raw = rx;
                            let connected = backend.connect(
                                device,
                                MidiIngress {
                                    tx,
                                    sequence: input_sequence.clone(),
                                    connection,
                                    overflow: overflow.clone(),
                                    emergency: Some(sender.emergency_handle()),
                                },
                            );
                            if let Err(error) = connected {
                                let message = error.message(device.clone());
                                selected_device = None;
                                let _ = messages.send(Message::Connected(false));
                                let _ = messages.send(message);
                            }
                        }
                        for track in &routes {
                            sender.send(MidiAction::Route {
                                track: *track,
                                enabled: selected_device.is_some(),
                            })?;
                        }
                        output = Some(sender);
                        fault_handled = false;
                    }
                    Command::Routes(next, next_monitoring) => {
                        if let Some(o) = output.as_mut().filter(|_| selected_device.is_some()) {
                            for track in routes.iter().filter(|id| !next.contains(id)) {
                                o.send_at(
                                    MidiAction::Route {
                                        track: *track,
                                        enabled: false,
                                    },
                                    control_at,
                                )?;
                            }
                            for track in next.iter().filter(|id| !routes.contains(id)) {
                                o.send_at(
                                    MidiAction::Route {
                                        track: *track,
                                        enabled: true,
                                    },
                                    control_at,
                                )?;
                            }
                        }
                        routes = next;
                        monitoring = next_monitoring;
                    }
                    Command::Record(session, rev, count_in_frames, audio) => {
                        if take_busy {
                            if let Some(o) = &mut output {
                                o.send(MidiAction::Seal)?;
                            }
                            return Ok(());
                        }
                        let Some(sender) = output.as_ref().filter(|_| storage_ready) else {
                            return Err(
                                "Wait for playback and recovery storage before recording".into()
                            );
                        };
                        if audio.is_none() && selected_device.is_none() {
                            return Err("Connect a MIDI input before recording".into());
                        }
                        if audio.is_none() && routes.is_empty() {
                            return Err(
                                "Select a MIDI track or arm a track before recording".into()
                            );
                        }
                        if audio
                            .as_ref()
                            .is_some_and(|take| !take.midi_targets.is_empty())
                            && selected_device.is_none()
                        {
                            return Err(
                                "Connect the selected MIDI input before starting a mixed take"
                                    .into(),
                            );
                        }
                        let targets = audio
                            .as_ref()
                            .map_or_else(|| routes.clone(), |take| take.midi_targets.clone());
                        audio_take = audio.is_some();
                        writer.request(WriteRequest::Begin {
                            session,
                            targets,
                            revision: rev,
                            count_in: count_in_frames,
                            audio: audio.map(|take| (take, sender.recording_clock())),
                        })?;
                        take_busy = true;
                        record_sent = false;
                        capture_started = false;
                        cancelled = false;
                        let _ = messages.send(Message::Recording(true));
                    }
                    Command::Boundary(action) => {
                        if take_busy && !record_sent {
                            cancelled = true;
                            writer.interrupt(last_frame);
                        }
                        if let Some(o) = &mut output {
                            o.send(action)?;
                        }
                    }
                    Command::FocusLost => {
                        performance.silence();
                        if let Some(o) = &mut output {
                            o.send_at(MidiAction::Silence, control_at)?;
                        }
                    }
                    Command::Snapshot(snapshot, rev, folder) => {
                        writer.request(WriteRequest::Snapshot(snapshot, rev, folder))?
                    }
                    Command::Acknowledge => writer.request(WriteRequest::Acknowledge)?,
                    Command::Retry => writer.request(WriteRequest::Retry)?,
                    Command::Recover(entry) => writer.request(WriteRequest::Recover(entry))?,
                    Command::AdoptRecovery(entry, session, reply) => {
                        writer.request(WriteRequest::AdoptRecovery(entry, session, reply))?
                    }
                    Command::OpenSaved(entry) => writer.request(WriteRequest::OpenSaved(entry))?,
                    Command::Discard(entry) => writer.request(WriteRequest::Discard(entry))?,
                }
                Ok(())
            })();
            if let Err(error) = result {
                if error == "__shutdown__" {
                    if let Some(o) = &output {
                        o.panic();
                    }
                    return Ok(());
                }
                let _ = messages.send(Message::Error(error));
                if !take_busy {
                    let _ = messages.send(Message::Recording(false));
                }
            }
        }
        let refresh_requested = std::mem::take(&mut refresh_devices);
        if refresh_requested || enumerated.elapsed() >= Duration::from_millis(500) {
            match backend.devices() {
                Ok(devices) => {
                    enumeration_error = None;
                    if selected_device
                        .as_ref()
                        .is_some_and(|id| !devices.iter().any(|d| &d.id == id))
                    {
                        panic.store(true, Ordering::Release);
                        backend.disconnect();
                        if let Some(o) = &mut output {
                            for track in &routes {
                                let _ = o.send(MidiAction::Route {
                                    track: *track,
                                    enabled: false,
                                });
                            }
                        }
                        let missing = selected_device.take().unwrap();
                        connection = connection.wrapping_add(1);
                        let _ = messages.send(Message::Connected(false));
                        let _ = messages.send(Message::MissingDevice { device: missing, error: "MIDI input disconnected; held notes released and recording interrupted.".into() });
                    }
                    if (refresh_requested || known_devices.as_ref() != Some(&devices))
                        && messages.send(Message::Devices(devices.clone())).is_ok()
                    {
                        known_devices = Some(devices);
                    }
                }
                Err(error) => {
                    if selected_device.is_some() && enumeration_error.as_ref() != Some(&error) {
                        panic.store(true, Ordering::Release);
                        let _ = messages.send(Message::Error(error.clone()));
                    }
                    enumeration_error = Some(error);
                }
            }
            enumerated = Instant::now();
        }
        if let Some(o) = &mut output {
            while let Some(receipt) = o.receipt() {
                last_frame = receipt.frame;
                match receipt.action {
                    MidiAction::Record { .. } => {
                        performance.silence();
                        capture_started = true;
                    }
                    MidiAction::Seal | MidiAction::Stop | MidiAction::Pause | MidiAction::Panic => {
                        performance.silence();
                    }
                    _ => {}
                }
                if take_busy
                    && (record_sent || capture_started)
                    && (capture_started
                        || matches!(
                            receipt.action,
                            MidiAction::Route { .. }
                                | MidiAction::Seal
                                | MidiAction::Stop
                                | MidiAction::Pause
                                | MidiAction::Panic
                        ))
                    && let Err(error) = writer.packet(receipt)
                {
                    o.panic();
                    let _ = messages.send(Message::Error(error));
                }
            }
            if take_busy && capture_started {
                writer.preview_frame(o.last_frame());
            }
        }
        if selected_device.is_some() || take_busy {
            // Keep the existing ingress and receipt cadence for live input.
            std::thread::sleep(Duration::from_millis(1));
        } else if !panic.load(Ordering::Acquire) {
            let deadline = Duration::from_millis(500).saturating_sub(enumerated.elapsed());
            let health = output
                .as_ref()
                .map_or(deadline, |_| Duration::from_millis(100));
            // The token survives commands or writer status arriving before park.
            std::thread::park_timeout(deadline.min(health));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inbox_retains_early_messages_and_wakes_root_after_each_drain() {
        let inbox = Inbox::default();
        inbox.send(Message::StorageReady).unwrap();
        let (wake, wakes) = mpsc::channel();
        inbox.register(move || {
            let _ = wake.send(());
        });
        assert!(matches!(inbox.try_recv(), Ok(Message::StorageReady)));
        let stopped = Arc::new(AtomicBool::new(false));
        let notifier = {
            let stopped = stopped.clone();
            let inbox = inbox.clone();
            std::thread::spawn(move || inbox.notify_ui(&stopped))
        };
        inbox.0.lock().unwrap().notifier = Some(notifier.thread().clone());

        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            for connected in [true, false] {
                inbox.send(Message::Connected(connected)).unwrap();
                assert_eq!(wakes.recv_timeout(Duration::from_secs(2)), Ok(()));
                assert!(
                    matches!(inbox.try_recv(), Ok(Message::Connected(value)) if value == connected)
                );
                assert!(matches!(inbox.try_recv(), Err(mpsc::TryRecvError::Empty)));
            }
        }));
        stopped.store(true, Ordering::Release);
        notifier.thread().unpark();
        notifier.join().unwrap();
        if let Err(error) = result {
            std::panic::resume_unwind(error);
        }
    }
}
