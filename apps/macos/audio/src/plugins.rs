//! AppKit-thread hosting. Worker requests use the same broker as the egui host.
use super::{Command, TimelineAudio, midi};
use daw_core::{Edit, HostedSettings, Id, Project};
use daw_plugin_host::{
    HostClient, HostService, NativeNotification, PluginIdentity, PluginRegistry, ScanMode,
    StateBank,
};
use daw_project::{Session, SessionHistory};
use serde_json::json;
use std::{
    cell::RefCell,
    collections::{HashMap, HashSet, VecDeque},
    ffi::{CStr, CString, c_char},
    ptr,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};

thread_local! {
    static HOST: RefCell<Option<Hosting>> = const { RefCell::new(None) };
}

#[cfg(target_os = "macos")]
use daw_plugin_host::CocoaEditorWindow;

struct Editor {
    #[cfg(target_os = "macos")]
    window: CocoaEditorWindow,
    native: Id,
    #[cfg(target_os = "macos")]
    size: (u32, u32),
    #[cfg(target_os = "macos")]
    focused: bool,
    #[cfg(target_os = "macos")]
    scale: f64,
}

type ScanResult = daw_plugin_host::Result<(PluginRegistry, Vec<String>)>;

struct Hosting {
    service: HostService,
    client: Arc<HostClient>,
    scan: Option<(mpsc::Receiver<ScanResult>, Arc<AtomicBool>)>,
    notice: Option<String>,
    catalog_revision: u64,
    editors: HashMap<Id, Editor>,
    edits: HashSet<(Id, u32)>,
    captures: HashMap<Id, (Id, Instant)>,
    captured: HashMap<Id, HostedSettings>,
    bases: HashMap<(Id, u32), u64>,
    previews: HashSet<(Id, u32)>,
    restart_capture: HashSet<Id>,
    owner: Option<Id>,
    retained_units: HashSet<Id>,
    attached_revision: Option<u64>,
    pending_edits: VecDeque<Event>,
    submitted_presets: Vec<(Id, Arc<AtomicBool>)>,
    telemetry: HashMap<Id, PluginReadings>,
}

struct PluginReadings {
    instance: Id,
    values: HashMap<u32, f64>,
}

pub(super) struct PresetEdit {
    pub unit: Id,
    pub values: Vec<(u32, f64)>,
    pub state_dirty: bool,
    pub published: Arc<AtomicBool>,
}

impl PresetEdit {
    fn new(unit: Id) -> Self {
        Self {
            unit,
            values: Vec::new(),
            state_dirty: false,
            published: Arc::new(AtomicBool::new(false)),
        }
    }
}

pub(super) enum Event {
    Begin,
    End,
    Value(Id, u32, f64),
    Dirty(Id),
    Preset(PresetEdit),
    Captured(Box<HostedSettings>, daw_plugin_host::NativeState),
    Registry(Arc<HostClient>, Box<PluginRegistry>),
    Reload(Id),
    AudioInput(
        Id,
        daw_core::HostedInputId,
        Option<daw_core::HostedAudioInput>,
    ),
}

pub(super) fn record_authored_values(
    session: &mut Session,
    history: &mut SessionHistory,
    unit: Id,
    values: &[(u32, f64)],
    state_dirty: bool,
) -> Result<bool, String> {
    let Some(mut settings) = session.project.hosted_unit(unit).cloned() else {
        return Ok(false);
    };
    let revision = settings.edit_revision.saturating_add(1);
    let mut changed = state_dirty;
    for &(id, value) in values {
        if let Some(binding) = settings
            .parameters
            .iter_mut()
            .find(|binding| binding.definition.id == id && !binding.definition.read_only)
            && let Some(value) = binding.definition.domain.constrain(value)
            && value != binding.base_value
        {
            binding.base_value = value;
            binding.edit_revision = revision;
            changed = true;
        }
    }
    if !changed {
        return Ok(false);
    }
    settings.edit_revision = revision;
    // Apply the complete preset through one edit. A later opaque-state receipt
    // can update this revision in history without producing another Undo step.
    session
        .project
        .edit(Edit::SetHosted {
            unit_id: unit,
            settings: Box::new(settings),
        })
        .map_err(|error| error.to_string())?;
    history.record(session).map_err(|error| error.to_string())?;
    Ok(true)
}

impl Hosting {
    fn new() -> Self {
        let registry = daw_plugin_host::default_registry_path()
            .and_then(|path| PluginRegistry::load(&path))
            .unwrap_or_default();
        let (service, client) = HostService::new(registry);
        Self {
            service,
            client,
            scan: None,
            notice: None,
            catalog_revision: 0,
            editors: HashMap::new(),
            edits: HashSet::new(),
            captures: HashMap::new(),
            captured: HashMap::new(),
            bases: HashMap::new(),
            previews: HashSet::new(),
            restart_capture: HashSet::new(),
            owner: None,
            retained_units: HashSet::new(),
            attached_revision: None,
            pending_edits: VecDeque::new(),
            submitted_presets: Vec::new(),
            telemetry: HashMap::new(),
        }
    }

    fn start_scan(&mut self, mode: ScanMode) {
        if self.scan.is_some() {
            return;
        }
        let cancel = Arc::new(AtomicBool::new(false));
        let flag = cancel.clone();
        let (send, receive) = mpsc::sync_channel(1);
        self.notice = None;
        self.scan = Some((receive, cancel));
        std::thread::spawn(move || {
            let result = std::env::current_exe().map_err(Into::into).and_then(|exe| {
                let roots = daw_plugin_host::configured_search_roots()?;
                daw_plugin_host::refresh_registry(&exe, &roots, mode, || {
                    flag.load(Ordering::Acquire)
                })
            });
            let _ = send.send(result);
        });
    }

    fn poll_scan(&mut self) {
        let Some((receive, _)) = &self.scan else {
            return;
        };
        let result = match receive.try_recv() {
            Ok(result) => result,
            Err(mpsc::TryRecvError::Empty) => return,
            Err(mpsc::TryRecvError::Disconnected) => Err(daw_plugin_host::Error::Invalid(
                "Plugin scan worker stopped".into(),
            )),
        };
        self.scan = None;
        match result {
            Ok((registry, warnings)) => {
                self.service.registry = registry;
                self.catalog_revision = self.catalog_revision.wrapping_add(1);
                self.notice = (!warnings.is_empty()).then(|| warnings.join("\n"));
            }
            Err(error) => self.notice = Some(error.to_string()),
        }
    }

    fn close_editor(&mut self, unit: Id) {
        if let Some(editor) = self.editors.remove(&unit) {
            let _ = self.service.native.close_editor(editor.native);
        }
    }

    fn input_ports(
        &mut self,
        settings: &HostedSettings,
        states: &StateBank,
    ) -> daw_plugin_host::Result<serde_json::Value> {
        use daw_core::{HostedInputId, HostedRole, PluginFormat};
        let id = self.service.control_instance(settings, states)?;
        let metadata = self.service.native.metadata(id)?;
        let ports = metadata
            .inputs
            .iter()
            .enumerate()
            .filter(|(_, port)| !port.main || settings.plugin.role == HostedRole::Instrument)
            .map(|(index, port)| {
                let key = match settings.plugin.identity.format() {
                    PluginFormat::Clap => HostedInputId::Clap { id: port.id },
                    PluginFormat::Vst3 => HostedInputId::Vst3 {
                        index: index as u32,
                        layout: metadata.audio_layout_signature(),
                    },
                };
                json!({"key": serde_json::to_string(&key).unwrap(), "name": port.name})
            })
            .collect::<Vec<_>>();
        Ok(json!({"ports": ports, "editor": metadata.editor_supported}))
    }

    #[cfg(target_os = "ios")]
    fn open_editor(&mut self, _: &HostedSettings, _: &StateBank) -> daw_plugin_host::Result<()> {
        Err(daw_plugin_host::Error::Invalid(
            "Desktop plugin editors require macOS".into(),
        ))
    }

    #[cfg(target_os = "macos")]
    fn open_editor(
        &mut self,
        settings: &HostedSettings,
        states: &StateBank,
    ) -> daw_plugin_host::Result<()> {
        self.close_editor(settings.id);
        let native = self.service.control_instance(settings, states)?;
        let window = CocoaEditorWindow::new(&settings.plugin.name)
            .map_err(daw_plugin_host::Error::Invalid)?;
        let scale = window.scale(1.0);
        // The retained window owns its content view until close_editor detaches it.
        let size = unsafe {
            self.service
                .native
                .open_editor(native, window.parent(), scale, |w, h| window.resize(w, h))
        }?;
        window.resize(size.0, size.1);
        window.resizable(
            self.service
                .native
                .editor_resizable(native)
                .unwrap_or(false),
        );
        window.show();
        let _ = self.service.native.editor_focus(native, true);
        self.editors.insert(
            settings.id,
            Editor {
                window,
                native,
                size,
                focused: true,
                scale,
            },
        );
        Ok(())
    }

    fn close_project(&mut self) {
        for (_, editor) in self.editors.drain() {
            let _ = self.service.native.close_editor(editor.native);
        }
        for (_, (native, _)) in self.captures.drain() {
            let _ = self.service.native.resume(native);
        }
        self.edits.clear();
        self.bases.clear();
        self.previews.clear();
        self.restart_capture.clear();
        self.captured.clear();
        self.pending_edits.clear();
        self.submitted_presets.clear();
        self.telemetry.clear();
        if self.owner.take().is_some() {
            self.service.retain_units(&HashSet::new());
        }
        self.retained_units.clear();
        self.attached_revision = None;
    }

    fn submit_edits(&mut self, audio: &TimelineAudio) {
        while let Some(event) = self.pending_edits.pop_front() {
            let receipt = match &event {
                Event::Preset(preset) => Some((preset.unit, preset.published.clone())),
                _ => None,
            };
            match audio.commands.try_send(Command::Plugin(Box::new(event))) {
                Ok(()) => self.submitted_presets.extend(receipt),
                Err(mpsc::TrySendError::Full(Command::Plugin(event))) => {
                    self.pending_edits.push_front(*event);
                    break;
                }
                Err(_) => break,
            }
        }
    }

    fn record_telemetry(&mut self, project: &Project, unit: Id, parameter: u32, value: f64) {
        if let Some(instance) = self.service.current_native(unit)
            && value.is_finite()
            && project.hosted_unit(unit).is_some_and(|settings| {
                settings.enabled
                    && settings.parameters.iter().any(|binding| {
                        binding.definition.id == parameter && binding.definition.read_only
                    })
            })
        {
            let readings = self
                .telemetry
                .entry(unit)
                .or_insert_with(|| PluginReadings {
                    instance,
                    values: HashMap::new(),
                });
            if readings.instance != instance {
                readings.instance = instance;
                readings.values.clear();
            }
            readings.values.insert(parameter, value);
        }
    }

    fn pump(&mut self, audio: Option<&TimelineAudio>) {
        self.poll_scan();
        let mut notifications = Vec::new();
        self.service
            .pump(|unit, event| notifications.push((unit, event)));
        let Some(audio) = audio else {
            self.close_project();
            return;
        };
        // Observe receipts before reading the project. The worker publishes
        // its new bases before it acknowledges a preset.
        self.submitted_presets
            .retain(|(_, published)| !published.load(Ordering::Acquire));
        let (project, playing, recording, capture_requested, states) = {
            let reading = audio.shared.reading.lock().unwrap();
            (
                reading.arrangement.clone(),
                reading.status.playing,
                reading.status.recording,
                reading.plugin_capture_requested,
                reading.plugin_snapshot.clone(),
            )
        };
        #[cfg(target_os = "ios")]
        drop(states);
        let Some(project) = project else { return };
        if self.owner != Some(project.project_id) {
            self.close_project();
            self.owner = Some(project.project_id);
        }
        if !recording
            && self.attached_revision != Some(self.catalog_revision)
            && audio.send(Command::Plugin(Box::new(Event::Registry(
                self.client.clone(),
                Box::new(self.service.registry.clone()),
            ))))
        {
            self.attached_revision = Some(self.catalog_revision);
        }
        let units = project.hosted_units();
        let ids: HashSet<_> = units.iter().map(|(_, settings)| settings.id).collect();
        let mut preset: Option<PresetEdit> = None;
        let mut completed_edits = Vec::new();
        for (unit, event) in notifications {
            match event {
                NativeNotification::PresetBegin => preset = Some(PresetEdit::new(unit)),
                NativeNotification::PresetEnd => {
                    if preset.as_ref().is_some_and(|edit| edit.unit == unit)
                        && let Some(edit) = preset.take()
                        && ids.contains(&unit)
                    {
                        completed_edits.push(Event::Preset(edit));
                    }
                }
                NativeNotification::Telemetry(parameter, value) => {
                    self.record_telemetry(&project, unit, parameter, value);
                }
                NativeNotification::Begin(parameter) => {
                    let first = self.edits.is_empty();
                    self.edits.insert((unit, parameter));
                    if first {
                        completed_edits.push(Event::Begin);
                    }
                }
                NativeNotification::End(parameter) => {
                    if self.edits.remove(&(unit, parameter)) && self.edits.is_empty() {
                        completed_edits.push(Event::End);
                    }
                }
                NativeNotification::Value(parameter, value) => {
                    if let Some(native) = self.service.current_native(unit) {
                        self.bases.insert((native, parameter), value.to_bits());
                    }
                    if let Some(edit) = preset.as_mut().filter(|edit| edit.unit == unit) {
                        edit.values.push((parameter, value));
                    } else {
                        completed_edits.push(Event::Value(unit, parameter, value));
                    }
                }
                NativeNotification::StateDirty => {
                    if let Some(edit) = preset.as_mut().filter(|edit| edit.unit == unit) {
                        edit.state_dirty = true;
                    } else {
                        completed_edits.push(Event::Dirty(unit));
                    }
                }
                NativeNotification::Restart(_) => {
                    if project
                        .hosted_unit(unit)
                        .is_some_and(|settings| settings.state.is_some())
                    {
                        self.restart_capture.insert(unit);
                        if let Some(Event::Preset(edit)) = completed_edits.last_mut()
                            && edit.unit == unit
                        {
                            edit.state_dirty = true;
                        } else {
                            completed_edits.push(Event::Dirty(unit));
                        }
                    } else {
                        self.close_editor(unit);
                        if self.service.reopen(unit).is_ok() {
                            completed_edits.push(Event::Reload(unit));
                        }
                    }
                }
                #[cfg(target_os = "macos")]
                NativeNotification::Resize(w, h) => {
                    if let Some(editor) = self.editors.get_mut(&unit)
                        && let Ok(size) = self.service.native.resize_editor(editor.native, w, h)
                    {
                        editor.window.resize(size.0, size.1);
                        editor.size = size;
                    }
                }
                NativeNotification::EditorClosed => self.close_editor(unit),
                NativeNotification::Fault => {
                    self.telemetry.remove(&unit);
                    let error = format!("Plug-in processing failed in unit {unit}.");
                    audio.shared.reading.lock().unwrap().error = Some(error.clone());
                    self.notice = Some(error);
                }
                _ => {}
            }
        }
        self.pending_edits.extend(completed_edits);
        self.pending_edits.retain(|event| match event {
            Event::Preset(edit) => {
                ids.contains(&edit.unit) && (!edit.values.is_empty() || edit.state_dirty)
            }
            _ => true,
        });
        self.submit_edits(audio);
        #[cfg(target_os = "macos")]
        {
            let mut closing = Vec::new();
            let mut reattach = Vec::new();
            for (&id, editor) in &mut self.editors {
                if !ids.contains(&id) || !editor.window.visible() {
                    closing.push(id);
                    continue;
                }
                if self
                    .service
                    .current_native(id)
                    .is_some_and(|native| native != editor.native)
                {
                    reattach.push(id);
                    continue;
                }
                let scale = editor.window.scale(1.0);
                if scale != editor.scale {
                    let _ = self.service.native.editor_scale(editor.native, scale);
                    editor.scale = scale;
                }
                let size = editor.window.size();
                if size != editor.size {
                    if let Ok(size) =
                        self.service
                            .native
                            .resize_editor(editor.native, size.0, size.1)
                    {
                        editor.size = size;
                    }
                    editor.window.resize(editor.size.0, editor.size.1);
                }
                let focused = editor.window.focused();
                if focused != editor.focused {
                    let _ = self.service.native.editor_focus(editor.native, focused);
                    editor.focused = focused;
                }
            }
            for id in closing {
                self.close_editor(id);
            }
            if let Some((_, states)) = states {
                for id in reattach {
                    if let Some(settings) = project.hosted_unit(id)
                        && let Err(error) = self.open_editor(settings, &states)
                    {
                        self.notice = Some(error.to_string());
                    }
                }
            }
        }
        if !self.retained_units.is_subset(&ids) {
            self.service.retain_units(&ids);
        }
        self.captured.retain(|id, _| ids.contains(id));
        self.retained_units = ids;
        self.telemetry.retain(|unit, readings| {
            self.service.current_native(*unit) == Some(readings.instance)
                && project
                    .hosted_unit(*unit)
                    .is_some_and(|settings| settings.enabled)
        });
        self.bases
            .retain(|(id, _), _| self.service.native.metadata(*id).is_ok());
        let gesture_active = !self.edits.is_empty();
        for (_, settings) in units {
            let Some(native) = self.service.current_native(settings.id) else {
                continue;
            };
            if self
                .pending_edits
                .iter()
                .any(|event| matches!(event, Event::Preset(edit) if edit.unit == settings.id))
                || self
                    .submitted_presets
                    .iter()
                    .any(|(unit, _)| *unit == settings.id)
            {
                if let Some((suspended, _)) = self.captures.remove(&settings.id) {
                    let _ = self.service.native.resume(suspended);
                }
                continue;
            }
            for binding in &settings.parameters {
                let key = (native, binding.definition.id);
                if self.previews.contains(&(settings.id, key.1)) {
                    continue;
                }
                let value = binding.base_value;
                if !binding.definition.read_only && self.bases.get(&key) != Some(&value.to_bits()) {
                    // Fresh instances already contain the saved state and edited bases.
                    if self.bases.contains_key(&key) {
                        let _ = self.service.native.set_parameter(native, key.1, value);
                    }
                    self.bases.insert(key, value.to_bits());
                }
            }
            if recording
                || !self.previews.is_empty()
                || (playing && !capture_requested && !self.restart_capture.contains(&settings.id))
                || gesture_active
                || settings.recallable()
                || settings.state.is_none()
                || self.captured.get(&settings.id) == Some(settings)
            {
                if let Some((suspended, _)) = self.captures.remove(&settings.id) {
                    let _ = self.service.native.resume(suspended);
                }
                continue;
            }
            let (suspended, started) = *self
                .captures
                .entry(settings.id)
                .or_insert((native, Instant::now()));
            match self.service.native.request_suspend(suspended) {
                Ok(false) if started.elapsed() < Duration::from_secs(2) => continue,
                Ok(true) => match self.service.native.save_state(suspended) {
                    Ok(state) => {
                        if audio.send(Command::Plugin(Box::new(Event::Captured(
                            Box::new(settings.clone()),
                            state,
                        )))) {
                            self.captured.insert(settings.id, settings.clone());
                            self.restart_capture.remove(&settings.id);
                        }
                    }
                    Err(error) => self.notice = Some(error.to_string()),
                },
                _ => {
                    self.notice =
                        Some("Plugin state capture did not reach a processing boundary".into())
                }
            }
            let _ = self.service.native.resume(suspended);
            self.captures.remove(&settings.id);
        }
    }
}

fn with_host<R>(function: impl FnOnce(&mut Hosting) -> R) -> R {
    HOST.with(|host| function(host.borrow_mut().get_or_insert_with(Hosting::new)))
}

pub(super) fn client() -> (Arc<HostClient>, PluginRegistry) {
    with_host(|host| (host.client.clone(), host.service.registry.clone()))
}

pub(super) fn catalog() -> PluginRegistry {
    with_host(|host| host.service.registry.clone())
}

pub(super) fn attach(
    session: &mut daw_project::Session,
    client: &HostClient,
    registry: &PluginRegistry,
) {
    let missing = session
        .project
        .hosted_units()
        .into_iter()
        .filter(|(_, settings)| registry.resolve(&settings.plugin.identity).is_none())
        .map(|(_, settings)| settings.plugin.identity.clone())
        .collect::<HashSet<_>>();
    session.plugin_host = Some(Arc::new(client.allow_missing(missing)));
}

pub(super) fn identity(key: &str) -> Option<PluginIdentity> {
    serde_json::from_str(key.strip_prefix("hosted:")?).ok()
}

pub(super) fn install(
    session: &mut daw_project::Session,
    identity: PluginIdentity,
    cancelled: &impl Fn() -> bool,
) -> Result<HostedSettings, String> {
    let host = session
        .plugin_host
        .as_ref()
        .ok_or("Plugin host is unavailable.")?;
    let receive = host
        .install(
            identity,
            session.project.sample_rate_hz,
            session.project.buffer_size_frames,
        )
        .map_err(|error| error.to_string())?;
    let installed = loop {
        if cancelled() {
            return Err("Plugin installation cancelled.".into());
        }
        match receive.recv_timeout(Duration::from_millis(25)) {
            Ok(result) => break result.map_err(|error| error.to_string())?,
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(_) => return Err("Plugin installation was interrupted.".into()),
        }
    };
    session.plugin_states.merge(&installed.states);
    Ok(installed.settings)
}

#[unsafe(no_mangle)]
extern "C" fn timeline_plugins_dispatch_scan() {
    daw_plugin_host::dispatch_embedded_scan();
}

#[unsafe(no_mangle)]
extern "C" fn timeline_plugins_scan(mode: u8) {
    with_host(|host| match mode {
        3 => {
            if let Some((_, cancel)) = &host.scan {
                cancel.store(true, Ordering::Release);
            }
        }
        1 => host.start_scan(ScanMode::Rescan),
        2 => host.start_scan(ScanMode::RetryFailed),
        _ => host.start_scan(ScanMode::Changed),
    });
}

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_plugins_pump(audio: *const TimelineAudio) -> u64 {
    with_host(|host| {
        host.pump(unsafe { audio.as_ref() });
        host.catalog_revision
    })
}

#[unsafe(no_mangle)]
extern "C" fn timeline_plugins_status() -> *mut c_char {
    with_host(|host| {
        let roots = daw_plugin_host::configured_search_roots().unwrap_or_default();
        let entries = &host.service.registry.entries;
        midi::encode(&json!({
            "running": host.scan.is_some(),
            "notice": host.notice,
            "roots": roots,
            "defaults": daw_plugin_host::default_search_roots().unwrap_or_default(),
            "entries": entries,
        }))
        .map_or(ptr::null_mut(), CString::into_raw)
    })
}

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_plugins_editor(
    audio: *const TimelineAudio,
    unit: *const c_char,
) -> *mut c_char {
    let audio = unsafe { &*audio };
    let Ok(unit) = Id::try_parse_ascii(unsafe { CStr::from_ptr(unit) }.to_bytes()) else {
        return ptr::null_mut();
    };
    let snapshot = audio.shared.reading.lock().unwrap().plugin_snapshot.clone();
    let result = snapshot
        .as_ref()
        .ok_or("Plugin state is unavailable.".to_string())
        .and_then(|(project, states): &(Arc<Project>, StateBank)| {
            let settings = project.hosted_unit(unit).ok_or("Plugin is unavailable.")?;
            with_host(|host| host.open_editor(settings, states)).map_err(|error| error.to_string())
        });
    result
        .err()
        .and_then(|error| CString::new(error.replace('\0', "�")).ok())
        .map_or(ptr::null_mut(), CString::into_raw)
}

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_plugins_take_edit(audio: *const TimelineAudio) -> bool {
    std::mem::take(
        &mut unsafe { &*audio }
            .shared
            .reading
            .lock()
            .unwrap()
            .plugin_patch_pending,
    )
}

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_plugins_telemetry(
    audio: *const TimelineAudio,
    unit: *const c_char,
) -> *mut c_char {
    let Ok(unit) = Id::try_parse_ascii(unsafe { CStr::from_ptr(unit) }.to_bytes()) else {
        return ptr::null_mut();
    };
    let project = unsafe { &*audio }
        .shared
        .reading
        .lock()
        .unwrap()
        .arrangement
        .clone();
    let Some(project) = project.filter(|project| {
        project
            .hosted_unit(unit)
            .is_some_and(|settings| settings.enabled)
    }) else {
        return ptr::null_mut();
    };
    with_host(|host| {
        host.telemetry
            .get(&unit)
            .filter(|readings| {
                host.owner == Some(project.project_id)
                    && host.service.current_native(unit) == Some(readings.instance)
            })
            .and_then(|readings| midi::encode(&readings.values))
            .map_or(ptr::null_mut(), CString::into_raw)
    })
}

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_plugins_parameter(
    audio: *const TimelineAudio,
    unit: *const c_char,
    parameter: u32,
    value: f64,
    mode: u8,
) -> *mut c_char {
    let audio = unsafe { &*audio };
    let Ok(unit) = Id::try_parse_ascii(unsafe { CStr::from_ptr(unit) }.to_bytes()) else {
        return ptr::null_mut();
    };
    let result = with_host(|host| {
        let snapshot = {
            let reading = audio.shared.reading.lock().unwrap();
            if reading.status.recording || reading.status.recording_finalizing {
                return Err("Finish recording before editing a plug-in.".into());
            }
            reading.plugin_snapshot.clone()
        };
        let (project, states) = snapshot.ok_or("Plugin state is unavailable.")?;
        let settings = project.hosted_unit(unit).ok_or("Plugin is unavailable.")?;
        let native = host
            .service
            .control_instance(settings, &states)
            .map_err(|e| e.to_string())?;
        let binding = settings
            .parameters
            .iter()
            .find(|binding| binding.definition.id == parameter)
            .filter(|binding| !binding.definition.read_only)
            .ok_or("Plug-in parameter is unavailable.")?;
        let value = if mode == 2 {
            binding.base_value
        } else {
            binding
                .definition
                .domain
                .constrain(value)
                .ok_or("Invalid plug-in parameter value.")?
        };
        host.service
            .native
            .set_parameter(native, parameter, value)
            .map_err(|error| error.to_string())?;
        host.bases.insert((native, parameter), value.to_bits());
        if mode == 1 {
            host.previews.insert((unit, parameter));
            return Ok(());
        }
        host.previews.remove(&(unit, parameter));
        if mode == 2 {
            return Ok(());
        }
        if audio.send(Command::Plugin(Box::new(Event::Value(
            unit, parameter, value,
        )))) {
            Ok(())
        } else {
            Err("The audio worker could not accept the parameter edit.".into())
        }
    });
    result
        .err()
        .and_then(|error: String| CString::new(error.replace('\0', "�")).ok())
        .map_or(ptr::null_mut(), CString::into_raw)
}

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_plugins_reload(
    audio: *const TimelineAudio,
    unit: *const c_char,
) -> bool {
    let audio = unsafe { &*audio };
    let Ok(unit) = Id::try_parse_ascii(unsafe { CStr::from_ptr(unit) }.to_bytes()) else {
        return false;
    };
    with_host(|host| {
        if audio.shared.reading.lock().unwrap().status.recording {
            return false;
        }
        host.close_editor(unit);
        host.previews.retain(|(owner, _)| *owner != unit);
        host.service.reopen(unit).is_ok()
            && audio.send(Command::Plugin(Box::new(Event::Reload(unit))))
    })
}

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_plugins_set_folders(folders: *const c_char) -> *mut c_char {
    let bytes = unsafe { CStr::from_ptr(folders) }.to_bytes();
    let result = serde_json::from_slice::<Vec<daw_plugin_host::SearchRoot>>(bytes)
        .map_err(daw_plugin_host::Error::from)
        .and_then(|roots| daw_plugin_host::save_plugin_folders(&roots));
    match result {
        Ok(()) => {
            with_host(|host| host.start_scan(ScanMode::Changed));
            ptr::null_mut()
        }
        Err(error) => CString::new(error.to_string())
            .ok()
            .map_or(ptr::null_mut(), CString::into_raw),
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_plugins_inputs(
    audio: *const TimelineAudio,
    unit: *const c_char,
) -> *mut c_char {
    let audio = unsafe { &*audio };
    let Ok(unit) = Id::try_parse_ascii(unsafe { CStr::from_ptr(unit) }.to_bytes()) else {
        return ptr::null_mut();
    };
    let snapshot = audio.shared.reading.lock().unwrap().plugin_snapshot.clone();
    let Some((project, states)) = snapshot else {
        return ptr::null_mut();
    };
    let Some(settings) = project.hosted_unit(unit) else {
        return ptr::null_mut();
    };
    let mut info = with_host(|host| host.input_ports(settings, &states))
        .unwrap_or_else(|error| json!({"ports": [], "editor": false, "error": error.to_string()}));
    info["routes"] = json!(
        settings
            .audio_inputs
            .iter()
            .filter_map(|route| serde_json::to_string(&route.port)
                .ok()
                .map(|key| (key, route)))
            .collect::<HashMap<_, _>>()
    );
    info["tracks"] = json!(
        project
            .tracks
            .iter()
            .map(|track| json!({
                "id": track.id, "name": track.name,
                "available": project.hosted_source_available(unit, track.id),
            }))
            .collect::<Vec<_>>()
    );
    midi::encode(&info).map_or(ptr::null_mut(), CString::into_raw)
}

#[derive(serde::Deserialize)]
struct InputRequest {
    unit: Id,
    key: String,
    source_track: Option<Id>,
    tap: daw_unit_core::SidechainTap,
    channels: daw_core::HostedInputChannels,
    gain_db: f32,
    enabled: bool,
}

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_plugins_route(
    audio: *const TimelineAudio,
    request: *const c_char,
) -> bool {
    let Ok(request) =
        serde_json::from_slice::<InputRequest>(unsafe { CStr::from_ptr(request) }.to_bytes())
    else {
        return false;
    };
    let Ok(port) = serde_json::from_str::<daw_core::HostedInputId>(&request.key) else {
        return false;
    };
    let route = request
        .source_track
        .map(|source_track| daw_core::HostedAudioInput {
            id: Id::new_v4(),
            port: port.clone(),
            source_track,
            tap: request.tap,
            channels: request.channels,
            gain_db: request.gain_db,
            enabled: request.enabled,
        });
    unsafe { &*audio }.send(Command::Plugin(Box::new(Event::AudioInput(
        request.unit,
        port,
        route,
    ))))
}

#[cfg(test)]
mod tests {
    use super::*;
    use daw_core::{EffectInstance, EffectSettings, HostedParameterBinding, HostedRole};
    use daw_plugin_host::NativeState;
    use daw_unit_core::{HostedParameter, HostedParameterDomain, HostedPluginDescriptor};

    #[test]
    fn preset_undo_includes_all_authored_values_and_the_captured_state() {
        let mut session = Session::default();
        let track = session.project.add_track().unwrap();
        let mut settings = HostedSettings::new(
            HostedPluginDescriptor {
                identity: PluginIdentity::Clap("org.sounddesk.preset-fixture".into()),
                name: "Preset fixture".into(),
                vendor: "SoundDesk".into(),
                version: "1".into(),
                role: HostedRole::Effect,
            },
            [10, 20, 30]
                .map(|id| {
                    HostedParameterBinding::new(
                        HostedParameter {
                            id,
                            name: format!("Parameter {id}"),
                            module: String::new(),
                            domain: HostedParameterDomain::Normalized { step_count: 0 },
                            default_value: 0.5,
                            automatable: id != 30,
                            modulatable: false,
                            read_only: id == 30,
                            hidden: false,
                        },
                        0.5,
                    )
                })
                .into(),
        );
        settings.state = Some(
            session
                .plugin_states
                .capture(NativeState::Clap(vec![1]), 0)
                .unwrap(),
        );
        session
            .project
            .edit(Edit::SetEffects {
                track_id: track,
                effects: vec![EffectInstance {
                    id: Id::new_v4(),
                    unit: EffectSettings::Hosted(settings.clone()),
                }],
                compact: false,
            })
            .unwrap();
        let mut history = SessionHistory::new(&session, true).unwrap();
        let id = settings.id;
        assert!(
            !record_authored_values(&mut session, &mut history, id, &[(30, 0.9)], false).unwrap()
        );
        assert!(!history.can_undo());
        assert!(
            record_authored_values(
                &mut session,
                &mut history,
                id,
                &[(10, 0.25), (20, 0.75), (30, 0.9), (20, f64::NAN)],
                true,
            )
            .unwrap()
        );
        let preset = session.project.hosted_unit(id).unwrap().clone();
        assert_eq!(preset.edit_revision, settings.edit_revision + 1);
        let mut bank = StateBank::default();
        let state = NativeState::Clap(vec![2, 3]);
        let reference = bank.capture(state.clone(), preset.edit_revision).unwrap();
        assert!(
            session
                .apply_hosted_state(&preset, reference.clone(), &bank)
                .unwrap()
        );
        history
            .apply_hosted_state(&preset, reference, &bank)
            .unwrap();

        let original = history.undo(&session).unwrap();
        assert_eq!(original.project.hosted_unit(id).unwrap(), &settings);
        assert!(!history.can_undo());
        let recalled = history.redo(&original).unwrap();
        let unit = recalled.project.hosted_unit(id).unwrap();
        assert_eq!(
            unit.parameters
                .iter()
                .map(|p| p.base_value)
                .collect::<Vec<_>>(),
            [0.25, 0.75, 0.5]
        );
        assert_eq!(
            recalled
                .plugin_states
                .restore(unit.plugin.identity.format(), unit.state.as_ref().unwrap())
                .unwrap(),
            state
        );
    }
}
