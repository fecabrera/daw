//! Native settings adapter for the shared MIDI and recording worker.
use daw_core::Id;
use daw_recording::{Command, Message, MidiConnectError, NativeMidi};
use serde::{Deserialize, Serialize};
use std::sync::{Mutex, mpsc};

#[derive(Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub(super) struct Preferences {
    device: Option<String>,
    channel: Option<u8>,
    recording_offset_ms: i16,
}

impl Preferences {
    fn normalized(mut self) -> Self {
        self.channel = self.channel.filter(|&channel| channel < 16);
        self.recording_offset_ms = self.recording_offset_ms.clamp(-200, 200);
        self
    }
}

#[derive(Serialize)]
struct Device {
    id: String,
    name: String,
}

#[derive(Default, Serialize)]
struct Snapshot {
    devices: Vec<Device>,
    connected: bool,
    missing_device: Option<String>,
    error: Option<String>,
}

#[derive(Serialize)]
struct Reply {
    id: Id,
    preferences: Preferences,
    error: Option<String>,
}

#[derive(Deserialize)]
pub(super) struct Configure {
    id: Id,
    preferences: Preferences,
}

struct Pending {
    request: Configure,
    result: mpsc::Receiver<Result<(), MidiConnectError>>,
}

pub(super) struct Service {
    pub broker: std::sync::Arc<daw_recording::Service>,
    snapshot: Mutex<Snapshot>,
    pending: Mutex<Option<Pending>>,
    reply: Mutex<Option<Reply>>,
}

impl Service {
    pub fn start(
        preferences: Preferences,
        recovery_root: Option<std::path::PathBuf>,
    ) -> std::io::Result<Self> {
        let root = recovery_root
            .or_else(|| {
                daw_project::recovery::default_root().map(|root| root.join("timeline-preview"))
            })
            .ok_or_else(|| {
                std::io::Error::other("Recovery storage has no application support folder")
            })?;
        let service = Self {
            broker: std::sync::Arc::new(daw_recording::Service::new(
                Box::<NativeMidi>::default(),
                root,
            )),
            snapshot: Default::default(),
            pending: Default::default(),
            reply: Default::default(),
        };
        let _ = service.configure(Configure {
            id: Id::nil(),
            preferences,
        });
        Ok(service)
    }

    pub fn configure(&self, mut request: Configure) -> bool {
        let mut pending = self.pending.lock().unwrap();
        if pending.is_some() {
            return false;
        }
        request.preferences = request.preferences.normalized();
        let (reply, result) = mpsc::sync_channel(1);
        let preferences = &request.preferences;
        if self
            .broker
            .send(Command::Configure(
                preferences.device.clone(),
                preferences.channel,
                preferences.recording_offset_ms,
                reply,
            ))
            .is_err()
        {
            return false;
        }
        *pending = Some(Pending { request, result });
        true
    }

    pub fn refresh(&self) -> bool {
        self.broker.send(Command::RefreshDevices).is_ok()
    }

    pub fn panic(&self) {
        self.broker.panic();
    }

    pub fn connected(&self) -> bool {
        self.snapshot.lock().unwrap().connected
    }

    pub fn configuring(&self) -> bool {
        self.pending.lock().unwrap().is_some()
    }

    pub fn report_error(&self, error: String) {
        self.snapshot.lock().unwrap().error = Some(error);
    }

    pub fn snapshot(&self) -> Option<std::ffi::CString> {
        encode(&*self.snapshot.lock().unwrap())
    }

    pub fn take_reply(&self) -> Option<std::ffi::CString> {
        self.reply.lock().unwrap().take().as_ref().and_then(encode)
    }

    pub fn poll_configuration(&self) {
        let mut pending = self.pending.lock().unwrap();
        let Some(request) = pending.as_ref() else {
            return;
        };
        let result = match request.result.try_recv() {
            Ok(result) => result,
            Err(mpsc::TryRecvError::Empty) => return,
            Err(mpsc::TryRecvError::Disconnected) => Err(MidiConnectError::Other(
                "The MIDI input worker stopped.".into(),
            )),
        };
        let Configure {
            id,
            mut preferences,
        } = pending.take().unwrap().request;
        let mut snapshot = self.snapshot.lock().unwrap();
        snapshot.missing_device = None;
        let error = match result {
            Ok(()) => None,
            Err(MidiConnectError::Missing(error)) => {
                snapshot.missing_device = preferences.device.take();
                Some(error)
            }
            Err(MidiConnectError::Other(error)) => Some(error),
        };
        snapshot.error.clone_from(&error);
        if id != Id::nil() {
            *self.reply.lock().unwrap() = Some(Reply {
                id,
                preferences,
                error,
            });
        }
    }

    pub fn update(&self, message: Message) -> Option<Message> {
        match message {
            Message::Devices(devices) => {
                self.snapshot.lock().unwrap().devices = devices
                    .into_iter()
                    .map(|device| Device {
                        id: device.id,
                        name: device.name,
                    })
                    .collect();
            }
            Message::Connected(connected) => self.snapshot.lock().unwrap().connected = connected,
            Message::MissingDevice { device, error } => {
                let mut snapshot = self.snapshot.lock().unwrap();
                snapshot.missing_device = Some(device);
                snapshot.error = Some(error);
            }
            message => return Some(message),
        }
        None
    }
}

pub(super) fn encode(value: &impl Serialize) -> Option<std::ffi::CString> {
    std::ffi::CString::new(serde_json::to_vec(value).ok()?).ok()
}
