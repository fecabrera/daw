#![cfg(any(target_os = "macos", target_os = "ios"))]
//! Control-thread bridge for the experimental SwiftUI Timeline. AudioOutput owns the callback.

mod arrangement;
mod catalog;
mod clip_menu;
mod document;
mod edge_edit;
mod editor;
mod effect_lane;
mod effect_modulation;
mod effect_modulation_display;
mod effect_plots;
mod file_drop;
mod instrument;
mod instrument_display;
mod instrument_modulation;
mod midi;
mod modulation_display;
mod note_pitch;
mod placement;
mod plugins;
mod preferences;
mod recording;
mod recovery;
mod sidechain;
mod themes;
mod track_move;
mod transients;
#[cfg(target_os = "macos")]
mod updates;
mod waveforms;

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_audio_can_transfer_components(
    audio: *const TimelineAudio,
    track: *const c_char,
    transfer: *const c_char,
) -> bool {
    let track = unsafe { CStr::from_ptr(track) }
        .to_str()
        .ok()
        .and_then(|track| Id::parse_str(track).ok());
    let transfer = serde_json::from_slice::<instrument::ComponentDrop>(
        unsafe { CStr::from_ptr(transfer) }.to_bytes(),
    );
    let (Some(track), Ok(transfer)) = (track, transfer) else {
        return false;
    };
    let project = unsafe { &*audio }
        .shared
        .reading
        .lock()
        .unwrap()
        .arrangement
        .clone();
    project.is_some_and(|project| transfer.enabled(&project, track))
}

use daw_core::{Edit, Id, Loop, Project, TimeSignature};
use daw_output::{AudioOutput, AudioPreparation, AudioSettings, StereoMeter};
use daw_project::{Session, SessionHistory};
use std::{
    collections::{HashMap, HashSet},
    ffi::{CStr, CString, c_char},
    path::PathBuf,
    ptr,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc::{self, Receiver, RecvTimeoutError, SyncSender},
    },
    time::{Duration, Instant},
};

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct TimelineAudioStatus {
    frame: u64,
    waveform_revision: u64,
    ready: bool,
    playing: bool,
    buffering: bool,
    can_stop: bool,
    can_undo: bool,
    can_redo: bool,
    project_modified: bool,
    recording: bool,
    recording_ready: bool,
    recording_finalizing: bool,
    recording_retained: bool,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct TimelineAudioLevels {
    left: f32,
    right: f32,
    held_left: f32,
    held_right: f32,
    clipped: bool,
}

impl TimelineAudioLevels {
    fn read(meter: &StereoMeter, playing: bool) -> Self {
        let [(left, clipped), (right, _)] = meter.levels();
        let [held_left, held_right] = meter.held_peaks();
        Self {
            left: if playing { left } else { 0.0 },
            right: if playing { right } else { 0.0 },
            held_left,
            held_right,
            clipped,
        }
    }
}

enum Command {
    Toggle,
    Record(recording::Request),
    MidiFocusLost,
    MidiPanic,
    RetryTake,
    ResolveRecovery(recovery::Request),
    Pause,
    Stop,
    Seek(u64),
    Loop(Loop),
    Metronome(bool),
    SetPlayback(preferences::Playback),
    MemoryDetails,
    MasterGain(f32),
    ResetMeter(Option<Id>),
    ResetLayerMeter(Id, Id),
    ResetEffectInputMeter(daw_core::EffectChainTarget),
    CatalogAudition(Option<catalog::Preview>),
    ReleaseAudition,
    Mix(Id, Option<Id>, u32, f32),
    PlaceClips(Box<placement::Request>),
    SetTiming(u64, TimingEdit),
    MoveTracks(track_move::Request),
    History(bool),
    HistoryGroup(bool),
    SetDevices(AudioSettings),
    Document(Box<document::Request>),
    Plugin(Box<plugins::Event>),
    AnalyzeTransients(u64, transients::Request),
    EffectPlots(u64, Vec<effect_plots::Request>),
    EffectBandSolo(Id, Id),
    ResetEffectOutput(Id),
    LoudnessAction(Id, effect_plots::LoudnessAction),
}

impl Command {
    fn guarded_during_recording(&self) -> bool {
        matches!(
            self,
            Self::Seek(_)
                | Self::Loop(_)
                | Self::MasterGain(_)
                | Self::CatalogAudition(Some(_))
                | Self::Mix(..)
                | Self::PlaceClips(_)
                | Self::SetTiming(..)
                | Self::MoveTracks(_)
                | Self::History(_)
                | Self::HistoryGroup(true)
                | Self::SetDevices(_)
                | Self::Document(_)
                | Self::ResolveRecovery(_)
                | Self::Plugin(_)
        )
    }

    fn reject_during_recording(&self, shared: &Shared) {
        let error = "Finish the recording before editing the project.";
        let reply = midi::encode(&serde_json::json!({ "error": error }));
        let mut published = shared.reading.lock().unwrap();
        match self {
            Self::PlaceClips(_) => published.clip_edit = reply.and_then(|s| s.into_string().ok()),
            Self::SetTiming(..) => published.timing_edit = reply,
            Self::MoveTracks(_) => published.track_move = reply,
            Self::History(_) => published.history = reply,
            Self::SetDevices(_) => published.device_reply = reply,
            Self::Document(_) => published.document_reply = reply,
            Self::ResolveRecovery(_) => published.recovery_reply = reply,
            _ => published.error = Some(error.into()),
        }
    }
}

enum TimingEdit {
    Tempo(f32),
    Signature(TimeSignature),
    Arrangement(arrangement::Request),
    CatalogUnits(Box<catalog::UnitRequest>),
}

impl TimingEdit {
    fn command(self, project: &Project, frame: u64) -> Result<Edit, String> {
        Ok(match self {
            Self::Tempo(bpm) if project.timing.tempos.is_empty() => Edit::SetTempo { bpm },
            Self::Tempo(bpm) => {
                let mut events = project.tempo_events();
                let index = events.partition_point(|event| event.start_frame <= frame) - 1;
                events[index].bpm = bpm;
                Edit::SetTempoEvents { events }
            }
            Self::Signature(signature) if project.timing.signatures.is_empty() => {
                Edit::SetTimeSignature { signature }
            }
            Self::Signature(signature) => {
                let mut events = project.signature_events();
                let index = events.partition_point(|event| event.start_frame <= frame) - 1;
                events[index].signature = signature;
                Edit::SetSignatureEvents { events }
            }
            Self::Arrangement(request) => return request.command(project),
            Self::CatalogUnits(request) => {
                return request.edit(project).map_err(|error| error.to_string());
            }
        })
    }
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct TimelineAudioPlotPosition {
    position: f32,
    level: f32,
    active: bool,
}

#[derive(Default)]
struct Reading {
    status: TimelineAudioStatus,
    meters: HashMap<Id, TimelineAudioLevels>,
    layer_meters: HashMap<(Id, Id), TimelineAudioLevels>,
    effect_input_meters: HashMap<daw_core::EffectChainTarget, TimelineAudioLevels>,
    instrument_plots: HashMap<(Id, Id, u8), TimelineAudioPlotPosition>,
    instrument_display: Option<(Id, CString)>,
    master: TimelineAudioLevels,
    error: Option<String>,
    arrangement: Option<Arc<daw_core::Project>>,
    clip_edit: Option<String>,
    timing_edit: Option<CString>,
    track_move: Option<CString>,
    history: Option<CString>,
    waveforms: Option<CString>,
    editor_sources: Option<Arc<waveforms::EditorSources>>,
    device_reply: Option<CString>,
    document_reply: Option<CString>,
    memory_details: Option<CString>,
    effect_plots: Option<(u64, CString)>,
    recording_preview: Option<CString>,
    recording_reply: Option<CString>,
    recording_recoveries: Option<CString>,
    recovery_reply: Option<CString>,
    recording_peaks: HashMap<Id, Arc<std::sync::atomic::AtomicU32>>,
    plugin_snapshot: Option<(Arc<Project>, daw_plugin_host::StateBank)>,
    plugin_patch_pending: bool,
    plugin_capture_requested: bool,
}

struct Shared {
    reading: Mutex<Reading>,
    sidechains: sidechain::Monitors,
    effect_preview: Mutex<Option<EffectPreview>>,
    note_pitch_preview: Mutex<Option<Option<note_pitch::Preview>>>,
    metered_instrument: Mutex<Option<Id>>,
    cancelled: Arc<AtomicBool>,
    cache_interaction: AtomicBool,
    clip_clipboard: Mutex<Option<placement::ClipClipboard>>,
    transients: Arc<transients::State>,
    midi: midi::Service,
    midi_targets: Mutex<Option<Vec<Id>>>,
    input_monitors: Mutex<Option<Vec<recording::Route>>>,
    separation: Mutex<Option<daw_project::SeparationProgress>>,
    export_progress: Mutex<Option<Arc<AtomicU64>>>,
    source_operation: Mutex<Option<Arc<document::SourceOperation>>>,
}

enum EffectPreview {
    Update(Box<catalog::UnitRequest>),
    Clear,
}

pub struct TimelineAudio {
    shared: Arc<Shared>,
    commands: SyncSender<Command>,
}

impl Drop for TimelineAudio {
    fn drop(&mut self) {
        // Drop the stream on its owning thread, without waiting on the Swift main thread.
        self.shared.cancelled.store(true, Ordering::Release);
        if let Some(progress) = self.shared.separation.lock().unwrap().as_ref() {
            progress.cancel.store(true, Ordering::Release);
        }
    }
}

impl TimelineAudio {
    fn open(
        manifest: Option<PathBuf>,
        preferences: preferences::Preferences,
    ) -> std::io::Result<Self> {
        let (commands, receiver) = mpsc::sync_channel(128);
        let shared = Arc::new(Shared {
            reading: Default::default(),
            sidechains: Default::default(),
            effect_preview: Default::default(),
            note_pitch_preview: Default::default(),
            metered_instrument: Default::default(),
            cancelled: Default::default(),
            cache_interaction: Default::default(),
            clip_clipboard: Default::default(),
            transients: Default::default(),
            midi: midi::Service::start(
                preferences.midi.clone(),
                preferences.recovery_root.clone(),
            )?,
            midi_targets: Default::default(),
            input_monitors: Default::default(),
            separation: Default::default(),
            export_progress: Default::default(),
            source_operation: Default::default(),
        });
        let worker_shared = shared.clone();
        let plugin_host = plugins::client();
        std::thread::Builder::new()
            .name("Timeline playback".into())
            .spawn(move || {
                if let Err(error) = run(
                    manifest,
                    preferences,
                    &receiver,
                    &worker_shared,
                    plugin_host,
                ) && !worker_shared.cancelled.load(Ordering::Acquire)
                {
                    worker_shared.reading.lock().unwrap().error = Some(error);
                }
            })?;
        Ok(Self { shared, commands })
    }

    fn send(&self, command: Command) -> bool {
        self.commands.try_send(command).is_ok()
    }
}

struct Playback {
    session: Session,
    history: SessionHistory,
    navigation_revision: u64,
    saved_navigation_revision: u64,
    project_revision: u64,
    recovery_origin: Option<PathBuf>,
    plugin_registry: daw_plugin_host::PluginRegistry,
    output: Option<AudioOutput>,
    idle_preparation: Option<AudioPreparation>,
    idle_preparation_revision: Option<(u64, u64)>,
    cache_editing: bool,
    metronome: bool,
    devices: AudioSettings,
    preferences: preferences::Playback,
    catalog_audition: catalog::Audition,
    live_sampler_needed: bool,
    live_sampler: Option<Receiver<Result<Session, String>>>,
    effect_band_solos: HashSet<(Id, Id)>,
}

impl Playback {
    fn project_modified(&self) -> bool {
        !self.history.is_saved() || self.navigation_revision != self.saved_navigation_revision
    }

    fn ensure_output(&mut self) -> Result<&mut AudioOutput, String> {
        if self.output.is_none() {
            self.idle_preparation_revision = None;
            let output = AudioOutput::with_settings(
                self.session.plan(),
                self.idle_preparation.take(),
                &self.devices,
            )?;
            output.configure_cache(self.preferences.cache, self.cache_editing);
            output.set_metronome(self.metronome);
            output.set_exciter_solos(&self.effect_band_solos);
            self.output = Some(output);
        }
        Ok(self.output.as_mut().expect("output was opened"))
    }

    fn prepare_idle_audio(&mut self) {
        if self.output.is_some() || self.session.project.end() == 0 {
            self.idle_preparation = None;
            self.idle_preparation_revision = None;
            return;
        }
        let revision = (self.project_revision, self.navigation_revision);
        if self.idle_preparation_revision == Some(revision) {
            return;
        }
        self.idle_preparation_revision = Some(revision);
        let plan = self.session.plan();
        if let Some(preparation) = &self.idle_preparation {
            preparation.update_plan(plan);
        } else {
            // Playback can still prepare on demand if the idle worker is unavailable.
            self.idle_preparation =
                AudioPreparation::with_profile(plan, self.preferences.cache).ok();
            self.configure_cache();
        }
    }

    fn configure_cache(&self) {
        if let Some(output) = &self.output {
            output.configure_cache(self.preferences.cache, self.cache_editing);
        }
        if let Some(preparation) = &self.idle_preparation {
            preparation.configure_cache(self.preferences.cache, self.cache_editing);
        }
    }

    fn request_catalog_audition(&mut self, request: Option<catalog::Preview>) {
        self.catalog_audition.request(request, &self.session);
        if let Some(output) = &self.output {
            output.stop_audition();
        }
    }

    fn apply(&mut self, command: Command) -> Result<(), String> {
        match command {
            Command::Toggle => {
                self.request_catalog_audition(None);
                let seek = self.preferences.seek;
                let output = self.ensure_output()?;
                if output.transport_intent().playing {
                    output.pause()
                } else {
                    output.play_with_mode(seek)
                }
            }
            Command::SetPlayback(preferences) => {
                self.preferences = preferences;
                self.configure_cache();
                Ok(())
            }
            Command::Pause => {
                if let Some(output) = &mut self.output
                    && output.transport_intent().playing
                {
                    output.pause()?;
                }
                Ok(())
            }
            Command::Stop => {
                self.request_catalog_audition(None);
                if let Some(output) = &mut self.output {
                    let intent = output.transport_intent();
                    if intent.playing || intent.playback_start.is_some() {
                        return output.stop();
                    }
                }
                self.seek(0)
            }
            Command::Seek(frame) => self.seek(frame),
            Command::Loop(region) => {
                if self.session.project.transport.r#loop == region {
                    return Ok(());
                }
                let mut candidate = self.session.clone();
                candidate.project.transport.r#loop = region;
                self.commit(candidate)
            }
            Command::Metronome(enabled) => {
                self.metronome = enabled;
                if let Some(output) = &self.output {
                    output.set_metronome(enabled);
                }
                Ok(())
            }
            Command::MasterGain(value) => {
                let mut candidate = self.session.clone();
                candidate.project.master.gain_db = value;
                self.commit(candidate)
            }
            Command::ResetMeter(row) => {
                if let Some(output) = &self.output {
                    let meter = match row {
                        None => Some(&output.status.meter),
                        Some(id) => self
                            .session
                            .project
                            .beat_subtrack(id)
                            .and_then(|(_, row)| output.layer_meter(id, row.instrument.main.id))
                            .or_else(|| output.track_meter(id)),
                    };
                    if let Some(meter) = meter {
                        meter.reset();
                    }
                }
                Ok(())
            }
            Command::CatalogAudition(request) => {
                self.request_catalog_audition(request);
                Ok(())
            }
            Command::ReleaseAudition => {
                self.catalog_audition.release();
                Ok(())
            }
            Command::ResetLayerMeter(track, layer) => {
                if let Some(meter) = self
                    .output
                    .as_ref()
                    .and_then(|output| output.layer_meter(track, layer))
                {
                    meter.reset();
                }
                Ok(())
            }
            Command::ResetEffectInputMeter(target) => {
                if let Some(meter) = self
                    .output
                    .as_ref()
                    .and_then(|output| output.effect_input_meter(target))
                {
                    meter.reset();
                }
                Ok(())
            }
            Command::EffectBandSolo(effect, band) => {
                let key = (effect, band);
                if !self.effect_band_solos.remove(&key)
                    && effect_plots::can_solo(&self.session.project, effect, band)
                {
                    self.effect_band_solos.insert(key);
                }
                if let Some(output) = &self.output {
                    output.set_exciter_solos(&self.effect_band_solos);
                }
                Ok(())
            }
            Command::ResetEffectOutput(id) => {
                if let Some(meter) = self
                    .output
                    .as_ref()
                    .and_then(|output| output.effect_output_meter(id))
                {
                    for peak in meter.boost_peaks() {
                        peak.reset_peak();
                    }
                }
                Ok(())
            }
            Command::LoudnessAction(id, action) => {
                if let Some(meter) = self
                    .output
                    .as_ref()
                    .and_then(|output| output.loudness_meter(id))
                {
                    match action {
                        effect_plots::LoudnessAction::Reset => meter.reset(),
                        effect_plots::LoudnessAction::Hold => meter.set_hold(!meter.held()),
                    }
                }
                Ok(())
            }
            Command::Mix(track, subtrack, control, value) => {
                let mut candidate = self.session.clone();
                if set_mix(&mut candidate, track, subtrack, control, value) {
                    self.commit(candidate)?;
                }
                Ok(())
            }
            Command::HistoryGroup(begin) => {
                if begin {
                    self.history.begin_group();
                } else {
                    self.history.finish_group();
                }
                Ok(())
            }
            Command::Record(_)
            | Command::MidiFocusLost
            | Command::MidiPanic
            | Command::RetryTake
            | Command::ResolveRecovery(_)
            | Command::PlaceClips(_)
            | Command::MoveTracks(_)
            | Command::SetTiming(..)
            | Command::History(_)
            | Command::EffectPlots(..)
            | Command::MemoryDetails
            | Command::AnalyzeTransients(..)
            | Command::Document(_)
            | Command::Plugin(_)
            | Command::SetDevices(_) => {
                unreachable!("handled by the worker")
            }
        }
    }

    fn request_sampler_pitch(&mut self, pitch: u8, tracks: Vec<Id>) {
        let mut changed = false;
        for track in tracks {
            let pitches = self.session.live_midi_pitches.entry(track).or_default();
            if let Err(index) = pitches.binary_search(&pitch) {
                pitches.insert(index, pitch);
                changed = true;
            }
        }
        self.live_sampler_needed |= changed;
    }

    fn prepare_live_sampler(&mut self, cancel: &Arc<AtomicBool>) -> Result<(), String> {
        if let Some(pending) = &self.live_sampler {
            let result = match pending.try_recv() {
                Ok(result) => result,
                Err(mpsc::TryRecvError::Empty) => return Ok(()),
                Err(mpsc::TryRecvError::Disconnected) => {
                    Err("Sampler pitch preparation stopped.".into())
                }
            };
            self.live_sampler = None;
            let mut next = result?;
            next.project.transport.playhead_frame = self.session.project.transport.playhead_frame;
            if next.project == self.session.project {
                let mut session = self.session.clone();
                session.sampler_audio = next.sampler_audio;
                self.publish(session)?;
            } else {
                self.live_sampler_needed = true;
            }
        }
        if std::mem::take(&mut self.live_sampler_needed)
            && self
                .session
                .sampler_preparation_needed(&self.session.project)
        {
            let mut next = self.session.clone();
            let cancel = cancel.clone();
            let (send, receive) = mpsc::sync_channel(1);
            std::thread::Builder::new()
                .name("Timeline live Sampler pitches".into())
                .spawn(move || {
                    let result = next
                        .prepare_project_audio(&|| cancel.load(Ordering::Acquire), &|_, _| {})
                        .map(|()| next)
                        .map_err(|error| error.to_string());
                    let _ = send.send(result);
                })
                .map_err(|error| error.to_string())?;
            self.live_sampler = Some(receive);
        }
        Ok(())
    }

    fn set_devices(&mut self, devices: AudioSettings) -> Result<(), String> {
        if devices.output_device != self.devices.output_device {
            let mut plan = self.session.plan();
            let frame = self
                .output
                .as_ref()
                .map_or(plan.project.transport.playhead_frame, |output| {
                    output.transport_intent().frame
                });
            plan.project.transport.playhead_frame = frame;
            // Keep the previous stream until the selected output is ready.
            let output = AudioOutput::with_settings(plan, None, &devices)?;
            output.configure_cache(self.preferences.cache, self.cache_editing);
            output.set_metronome(self.metronome);
            output.set_exciter_solos(&self.effect_band_solos);
            self.session.project.transport.playhead_frame = frame;
            self.output = Some(output);
        }
        self.devices = devices;
        Ok(())
    }

    fn place_clips(
        &mut self,
        request: &placement::Request,
        shared: &Shared,
        note_pitch: &mut note_pitch::Active,
    ) -> Result<String, String> {
        let cancel = &shared.cancelled;
        if request.file.is_some() {
            return Err("Release the source file to import it.".into());
        }
        if let Some(selection) = &request.cut {
            let before = &self.session.project;
            let clipboard = placement::ClipClipboard::capture(before, selection)
                .ok_or("There are no selected clips to cut.")?;
            let after = selection
                .remove(before)
                .map_err(|error| error.to_string())?;
            let reply = placement::reply(before, &after, None, Some(clipboard.token));
            self.replace_project(after, &|| cancel.load(Ordering::Acquire))?;
            *shared.clip_clipboard.lock().unwrap() = Some(clipboard);
            return Ok(reply);
        }
        if let Some(command) = &request.command {
            let (session, selection) = command.apply(&self.session, cancel)?;
            let reply = placement::reply(
                &self.session.project,
                &session.project,
                Some(selection),
                None,
            );
            if command.is_bounce() {
                self.commit_bounce(session, cancel)?;
            } else {
                self.commit(session)?;
            }
            return Ok(reply);
        }
        let (project, selection) = request
            .place(&self.session.project)
            .map_err(|e| e.to_string())?;
        let reply = placement::reply(&self.session.project, &project, selection, None);
        note_pitch.release(
            request.midi_pitch_gesture,
            &project,
            request.midi_pitch_gesture.is_some() && self.session.audio_preparation_needed(&project),
            self.output.as_ref(),
        );
        if let Err(error) = self.replace_project(project, &|| cancel.load(Ordering::Acquire)) {
            note_pitch.rollback_release(self.output.as_ref());
            return Err(error);
        }
        Ok(reply)
    }

    fn replace_project(
        &mut self,
        project: Project,
        cancelled: &(impl Fn() -> bool + Sync),
    ) -> Result<(), String> {
        let mut candidate = self.session.clone();
        candidate.project = project;
        candidate
            .prepare_project_audio(cancelled, &|_, _| {})
            .map_err(|e| e.to_string())?;
        if cancelled() {
            return Err("Timeline edit cancelled".into());
        }
        self.commit(candidate)
    }

    fn set_timing(
        &mut self,
        frame: u64,
        edit: TimingEdit,
        cancelled: &(impl Fn() -> bool + Sync),
    ) -> Result<(), String> {
        if !matches!(edit, TimingEdit::CatalogUnits(_))
            && self
                .output
                .as_ref()
                .is_some_and(|output| output.transport_intent().playing)
        {
            return Err("Stop playback before editing the arrangement.".into());
        }
        if let TimingEdit::CatalogUnits(request) = &edit {
            let mut candidate = self.session.clone();
            let installed = request.prepare_plugins(&mut candidate, cancelled)?;
            let edit = request
                .edit_with_plugins(&candidate.project, installed)
                .map_err(|error| error.to_string())?;
            candidate
                .project
                .edit(edit)
                .map_err(|error| error.to_string())?;
            if !request.edits_components()
                || self.session.audio_preparation_needed(&candidate.project)
            {
                if let Some(output) = &self.output {
                    output.status.performance.media_preparation_requested();
                }
                candidate
                    .prepare_project_audio(cancelled, &|_, _| {})
                    .map_err(|error| error.to_string())?;
            }
            if cancelled() {
                return Err("Timeline edit cancelled".into());
            }
            return self.commit_audition(candidate, request.finishes_preview());
        }
        let project = &self.session.project;
        let edited = project
            .edited(edit.command(project, frame)?)
            .map_err(|error| error.to_string())?;
        self.replace_project(edited, cancelled)
    }

    fn seek(&mut self, frame: u64) -> Result<(), String> {
        if let Some(output) = &mut self.output {
            output.seek_with_mode(frame, self.preferences.seek)?;
        }
        if self.session.project.transport.playhead_frame != frame {
            self.session.project.transport.playhead_frame = frame;
            self.navigation_revision = self.navigation_revision.wrapping_add(1);
        }
        Ok(())
    }

    fn publish(&mut self, candidate: Session) -> Result<(), String> {
        self.publish_audition(candidate, false)
    }

    fn publish_audition(
        &mut self,
        candidate: Session,
        finishing_preview: bool,
    ) -> Result<(), String> {
        if let Some(output) = &mut self.output {
            if finishing_preview {
                output.sync_preview(candidate.plan(), self.preferences.seek)?;
            } else {
                output.sync_with_mode(candidate.plan(), self.preferences.seek)?;
            }
        }
        self.effect_band_solos
            .retain(|&(effect, band)| effect_plots::can_solo(&candidate.project, effect, band));
        if let Some(output) = &self.output {
            output.set_exciter_solos(&self.effect_band_solos);
        }
        if self.session.project != candidate.project {
            self.project_revision = self.project_revision.wrapping_add(1);
        }
        self.session = candidate;
        Ok(())
    }

    fn preview_effect(&mut self, request: Option<catalog::UnitRequest>) -> Result<(), String> {
        let Some(output) = &mut self.output else {
            return Ok(());
        };
        let mut plan = self.session.plan();
        if let Some(request) = request {
            let edit = request
                .edit(&plan.project)
                .map_err(|error| error.to_string())?;
            plan.project = plan
                .project
                .edited(edit)
                .map_err(|error| error.to_string())?;
        }
        output.sync_with_mode(plan, self.preferences.seek)
    }

    fn plugin_event(&mut self, event: plugins::Event, shared: &Shared) -> Result<(), String> {
        use plugins::Event;
        match event {
            Event::Registry(client, registry) => {
                self.plugin_registry = (*registry).clone();
                let mut next = self.session.clone();
                plugins::attach(&mut next, &client, &registry);
                let availability_changed =
                    next.project.hosted_units().iter().any(|(_, settings)| {
                        let identity = &settings.plugin.identity;
                        self.session
                            .plugin_host
                            .as_ref()
                            .is_some_and(|host| host.is_missing(identity))
                            != next
                                .plugin_host
                                .as_ref()
                                .is_some_and(|host| host.is_missing(identity))
                    });
                if availability_changed {
                    self.publish(next)?;
                } else {
                    self.session.plugin_host = next.plugin_host;
                }
                return Ok(());
            }
            Event::Begin => {
                self.history.begin_group();
                return Ok(());
            }
            Event::End => {
                self.history.finish_group();
                return Ok(());
            }
            Event::Preset(preset) => {
                let result = plugins::record_authored_values(
                    &mut self.session,
                    &mut self.history,
                    preset.unit,
                    &preset.values,
                    preset.state_dirty,
                );
                if matches!(result, Ok(true)) {
                    self.publish_plugin_edit(shared);
                }
                preset.published.store(true, Ordering::Release);
                return result.map(|_| ());
            }
            Event::Reload(unit) => {
                let mut next = self.session.clone();
                let Some(mut settings) = next.project.hosted_unit(unit).cloned() else {
                    return Ok(());
                };
                settings.edit_revision = settings.edit_revision.saturating_add(1);
                if let Some(state) = &mut settings.state {
                    state.revision = settings.edit_revision;
                }
                next.project
                    .edit(Edit::SetHosted {
                        unit_id: unit,
                        settings: Box::new(settings),
                    })
                    .map_err(|error| error.to_string())?;
                self.commit(next)?;
            }
            Event::AudioInput(unit, port, route) => {
                let mut next = self.session.clone();
                let Some(mut settings) = next.project.hosted_unit(unit).cloned() else {
                    return Err("Plug-in input is unavailable.".into());
                };
                let existing = settings
                    .audio_inputs
                    .iter()
                    .position(|input| input.port == port);
                if let Some(mut input) = route {
                    if !next
                        .project
                        .hosted_source_available(unit, input.source_track)
                    {
                        return Err("Select an available audio input source.".into());
                    }
                    if let Some(index) = existing {
                        input.id = settings.audio_inputs[index].id;
                        settings.audio_inputs[index] = input;
                    } else {
                        settings.audio_inputs.push(input);
                    }
                } else if let Some(index) = existing {
                    settings.audio_inputs.remove(index);
                } else {
                    return Ok(());
                }
                next.project
                    .edit(Edit::SetHosted {
                        unit_id: unit,
                        settings: Box::new(settings),
                    })
                    .map_err(|error| error.to_string())?;
                self.commit(next)?;
            }
            Event::Captured(before, state) => {
                let mut states = daw_plugin_host::StateBank::default();
                let reference = states
                    .capture(state, before.edit_revision)
                    .map_err(|error| error.to_string())?;
                if !self
                    .session
                    .apply_hosted_state(&before, reference.clone(), &states)
                    .map_err(|error| error.to_string())?
                {
                    return Ok(());
                }
                self.history
                    .apply_hosted_state(&before, reference, &states)
                    .map_err(|error| error.to_string())?;
                if let Some(output) = &mut self.output
                    && let Err(error) =
                        output.sync_with_mode(self.session.plan(), self.preferences.seek)
                {
                    shared.reading.lock().unwrap().error = Some(error);
                }
            }
            Event::Value(id, parameter, value) => {
                // The current processor already received the control change.
                if !plugins::record_authored_values(
                    &mut self.session,
                    &mut self.history,
                    id,
                    &[(parameter, value)],
                    false,
                )? {
                    return Ok(());
                }
            }
            Event::Dirty(id) => {
                if !plugins::record_authored_values(
                    &mut self.session,
                    &mut self.history,
                    id,
                    &[],
                    true,
                )? {
                    return Ok(());
                }
            }
        }
        self.publish_plugin_edit(shared);
        Ok(())
    }

    fn publish_plugin_edit(&mut self, shared: &Shared) {
        let mut published = shared.reading.lock().unwrap();
        published.arrangement = Some(Arc::new(self.session.project.clone()));
        published.plugin_patch_pending = true;
        self.project_revision = self.project_revision.wrapping_add(1);
    }

    fn commit(&mut self, candidate: Session) -> Result<(), String> {
        self.commit_audition(candidate, false)
    }

    fn commit_audition(
        &mut self,
        candidate: Session,
        finishing_preview: bool,
    ) -> Result<(), String> {
        let retain_audition = self
            .catalog_audition
            .retain_released_draw(&self.session.project, &candidate.project);
        if !retain_audition {
            self.request_catalog_audition(None);
        }
        let result = self
            .publish_audition(candidate, finishing_preview)
            .and_then(|()| {
                self.history
                    .record(&self.session)
                    .map_err(|error| error.to_string())
            });
        if retain_audition && result.is_err() {
            self.request_catalog_audition(None);
        }
        result
    }

    fn commit_bounce(&mut self, mut candidate: Session, cancel: &AtomicBool) -> Result<(), String> {
        let mut history = self.history.clone();
        history
            .record(&candidate)
            .map_err(|error| error.to_string())?;
        self.request_catalog_audition(None);
        if let Some(output) = &mut self.output {
            output.sync_reconstructed(candidate.plan())?;
            let revision = output.requested_revision();
            loop {
                output.drain();
                let error = output.take_preparation_error().or_else(|| {
                    (output.status.failed.load(Ordering::Acquire)
                        || output.status.source_failed.load(Ordering::Acquire))
                    .then(|| {
                        output
                            .source_error()
                            .unwrap_or_else(|| "Audio output failed during Bounce.".into())
                    })
                });
                if let Some(error) = error {
                    let _ = output.sync_reconstructed(self.session.plan());
                    return Err(error);
                }
                if output.applied_revision() >= revision && output.current_plan_published() {
                    break;
                }
                if cancel.load(Ordering::Acquire) {
                    let _ = output.sync_reconstructed(self.session.plan());
                    return Err("Bounce cancelled.".into());
                }
                std::thread::sleep(Duration::from_millis(8));
            }
            candidate.project.transport.playhead_frame = output.transport_intent().frame;
        }
        self.session = candidate;
        self.project_revision = self.project_revision.wrapping_add(1);
        self.history = history;
        Ok(())
    }

    fn restore_history(&mut self, redo: bool) -> Result<(), String> {
        let mut history = self.history.clone();
        let mut live = self.session.clone();
        if let Some(output) = &self.output {
            live.project.transport.playhead_frame = output.transport_intent().frame;
        }
        let candidate = if redo {
            history.redo(&live)
        } else {
            history.undo(&live)
        };
        if let Some(candidate) = candidate {
            if candidate.project.audio_quality() != live.project.audio_quality()
                || candidate.project.stretch_engine != live.project.stretch_engine
            {
                self.request_catalog_audition(None);
                self.output = None;
                self.session = candidate;
                self.project_revision = self.project_revision.wrapping_add(1);
            } else {
                self.publish(candidate)?;
            }
            self.history = history;
        }
        Ok(())
    }

    fn refresh(
        &mut self,
        reading: &mut Reading,
        note_pitch: &mut note_pitch::Active,
        metered_instrument: Option<Id>,
        monitoring_midi: bool,
    ) {
        if let Some(result) = self.catalog_audition.advance() {
            let rate = self.session.project.sample_rate_hz;
            if let Err(error) = result.and_then(|preview| match preview {
                catalog::PreparedAudition::Samples(samples) => {
                    self.ensure_output()?.audition(rate, samples)
                }
                catalog::PreparedAudition::Stream(stream) => {
                    self.ensure_output()?.audition_stream(rate, stream)
                }
            }) {
                reading.error = Some(error);
            }
        }
        reading.status = TimelineAudioStatus {
            frame: self.session.project.transport.playhead_frame,
            ready: true,
            can_stop: self.session.project.transport.playhead_frame != 0,
            ..Default::default()
        };
        reading.master = TimelineAudioLevels::default();
        reading.meters.clear();
        reading.layer_meters.clear();
        reading.effect_input_meters.clear();
        reading.instrument_plots.clear();

        let Some(output) = &mut self.output else {
            return;
        };
        output.drain();
        if let Some(error) = output.take_preparation_error() {
            note_pitch.rollback_release(Some(output));
            reading.error = Some(error);
        }
        note_pitch.confirm_publication(output);
        let status = &output.status;
        let frame = output.displayed_frame();
        self.session.project.transport.playhead_frame = frame;

        if status.source_failed.load(Ordering::Relaxed) || status.failed.load(Ordering::Relaxed) {
            reading.error = Some(output.source_error().unwrap_or_else(|| {
                "Audio output failed or disconnected. Playback stopped.".into()
            }));
            reading.status.frame = frame;
            reading.status.can_stop = frame != 0;
            self.output = None;
            return;
        }

        let intent = output.transport_intent();
        reading.status = TimelineAudioStatus {
            frame,
            ready: true,
            playing: intent.playing,
            buffering: intent.playing && !status.playing.load(Ordering::Relaxed)
                || status.buffering.load(Ordering::Relaxed),
            can_stop: intent.playing || intent.playback_start.is_some() || frame != 0,
            ..Default::default()
        };
        let metering = monitoring_midi || intent.playing && status.playing.load(Ordering::Relaxed);
        reading.master = TimelineAudioLevels::read(&status.meter, metering);
        if let Some(track) = metered_instrument
            && let Some(instrument) = self.session.project.instrument_settings(track)
        {
            let mut capture = |id, kind, values: Option<[f32; 2]>| {
                if let Some([position, level]) = values
                    && position.is_finite()
                    && level.is_finite()
                {
                    reading.instrument_plots.insert(
                        (track, id, kind),
                        TimelineAudioPlotPosition {
                            position,
                            level,
                            active: true,
                        },
                    );
                }
            };
            for (id, envelope) in instrument.envelope_destinations() {
                if envelope.present && envelope.enabled && !envelope.collapsed {
                    capture(
                        id.unit,
                        0,
                        output.envelope_plot_position(track, id.layer, Some(id.unit)),
                    );
                }
            }
            for layer in &instrument.layers {
                let id = layer.id;
                let amplitude = &layer.amplitude;
                if amplitude.present
                    && amplitude.enabled
                    && !amplitude.collapsed
                    && amplitude.contour.is_some()
                {
                    capture(id, 1, output.envelope_plot_position(track, id, None));
                }
                if layer
                    .sampler
                    .as_ref()
                    .is_some_and(|s| s.enabled && !s.collapsed && s.input.is_some())
                {
                    capture(
                        id,
                        2,
                        output
                            .sampler_playback_position(track, id)
                            .map(|frame| [frame, 0.0]),
                    );
                }
            }
            for layer in instrument
                .layers
                .iter()
                .map(|layer| layer.id)
                .chain([instrument.main.id])
            {
                if let Some(meter) = output.layer_meter(track, layer) {
                    reading
                        .layer_meters
                        .insert((track, layer), TimelineAudioLevels::read(meter, metering));
                }
            }
        }
        reading.effect_input_meters.extend(
            output
                .effect_input_meters()
                .map(|(target, meter)| (target, TimelineAudioLevels::read(meter, metering))),
        );
        for track in &self.session.project.tracks {
            if let Some(meter) = output.track_meter(track.id) {
                reading
                    .meters
                    .insert(track.id, TimelineAudioLevels::read(meter, metering));
            }
            if let Some(beat) = &track.beat {
                for row in &beat.subtracks {
                    if let Some(meter) = output.layer_meter(row.id, row.instrument.main.id) {
                        reading
                            .meters
                            .insert(row.id, TimelineAudioLevels::read(meter, metering));
                    }
                }
            }
        }
    }
}

fn set_mix(session: &mut Session, id: Id, subtrack: Option<Id>, control: u32, value: f32) -> bool {
    let Some(track) = session
        .project
        .tracks
        .iter_mut()
        .find(|track| track.id == id)
    else {
        // Tracks created by the preview have no arrangement content in the engine.
        return false;
    };
    let (muted, soloed, gain, pan) = if let Some(id) = subtrack {
        let Some(row) = track
            .beat
            .as_mut()
            .and_then(|beat| beat.subtracks.iter_mut().find(|row| row.id == id))
        else {
            return false;
        };
        (
            &mut row.muted,
            &mut row.soloed,
            &mut row.instrument.main.gain_db,
            &mut row.instrument.main.pan,
        )
    } else {
        (
            &mut track.muted,
            &mut track.soloed,
            &mut track.gain_db,
            &mut track.pan,
        )
    };
    match control {
        0 => *muted = value != 0.0,
        1 => *soloed = value != 0.0,
        2 => *gain = value,
        3 => *pan = value,
        _ => return false,
    }
    true
}

fn run(
    manifest: Option<PathBuf>,
    preferences: preferences::Preferences,
    commands: &Receiver<Command>,
    shared: &Shared,
    plugin_host: (
        Arc<daw_plugin_host::HostClient>,
        daw_plugin_host::PluginRegistry,
    ),
) -> Result<(), String> {
    let cancelled = || shared.cancelled.load(Ordering::Acquire);
    let mut session = if let Some(manifest) = manifest {
        preferences::open_session(&manifest, preferences.quality)?
    } else {
        let mut session = Session::default();
        session.project = Project::new_with_audio_quality(preferences.quality.map_or_else(
            daw_core::AudioQuality::default,
            preferences::Quality::into_audio_quality,
        ))
        .map_err(|error| error.to_string())?;
        if preferences.playback.integrated {
            session.project.stretch_engine = daw_core::StretchEngine::INTEGRATED;
        }
        session
    };
    plugins::attach(&mut session, &plugin_host.0, &plugin_host.1);
    session
        .prepare_project_audio(&cancelled, &|_, _| {})
        .map_err(|e| e.to_string())?;
    let waveforms = waveforms::snapshot(&session, &cancelled);
    if cancelled() {
        return Ok(());
    }
    let mut reading = Reading::default();
    for (_, settings) in session.project.hosted_units() {
        if plugin_host.1.resolve(&settings.plugin.identity).is_none() {
            session.warnings.push(format!(
                "Plug-in is missing or unavailable: {}",
                settings.plugin.name
            ));
        }
    }
    if !session.warnings.is_empty() {
        reading.error = Some(session.warnings.join("\n"));
    }
    let mut playback = Playback {
        history: SessionHistory::new(&session, true).map_err(|error| error.to_string())?,
        navigation_revision: 0,
        saved_navigation_revision: 0,
        project_revision: 0,
        recovery_origin: None,
        plugin_registry: plugin_host.1,
        session,
        output: None,
        idle_preparation: None,
        idle_preparation_revision: None,
        cache_editing: false,
        metronome: false,
        devices: preferences.devices,
        preferences: preferences.playback,
        catalog_audition: Default::default(),
        live_sampler_needed: false,
        live_sampler: None,
        effect_band_solos: HashSet::new(),
    };
    {
        let mut published = shared.reading.lock().unwrap();
        published.arrangement = Some(Arc::new(playback.session.project.clone()));
        published.waveforms = waveforms;
    }
    let mut editor_revision = None;
    let mut waveform_revision = 0;
    let mut transients = transients::Worker::default();
    let mut document_jobs = document::Jobs::default();
    let mut next_effect_preview = Instant::now();
    let mut next_instrument_display = Instant::now();
    let mut display_track = None;
    let mut presenting_effect_preview = false;
    let mut midi_routing = MidiRouting::default();
    let mut recording = recording::Recording::default();
    let mut autosave = recovery::Autosave::default();
    let mut recoveries = recovery::Jobs::default();
    let mut note_pitch = note_pitch::Active::default();
    let mut deferred_source_edit = None;
    while !cancelled() {
        let preview = shared.note_pitch_preview.lock().unwrap().take();
        if let Some(preview) = preview {
            note_pitch.update(
                preview,
                playback.session.project.project_id,
                playback.output.as_ref(),
            );
        } else if !playback
            .output
            .as_ref()
            .is_some_and(|output| output.transport_intent().playing)
        {
            note_pitch.cancel(playback.output.as_ref());
            note_pitch.rollback_release(playback.output.as_ref());
        }
        if !recording.busy() && Instant::now() >= next_effect_preview {
            next_effect_preview = Instant::now() + Duration::from_millis(16);
            let preview = shared.effect_preview.lock().unwrap().take();
            match preview {
                Some(EffectPreview::Update(request)) => {
                    presenting_effect_preview |= playback.preview_effect(Some(*request)).is_ok();
                }
                Some(EffectPreview::Clear) if presenting_effect_preview => {
                    if let Err(error) = playback.preview_effect(None) {
                        reading.error = Some(error);
                    }
                    presenting_effect_preview = false;
                }
                _ => {}
            }
        }
        document_jobs.poll(&mut playback, shared);
        let editing = shared.cache_interaction.load(Ordering::Relaxed)
            || presenting_effect_preview
            || playback.history.is_grouping()
            || document_jobs.busy()
            || recoveries.busy()
            || playback.live_sampler.is_some();
        if editing != playback.cache_editing {
            playback.cache_editing = editing;
            playback.configure_cache();
        }
        if let Some(error) = recording.poll(&mut playback, shared) {
            reading.error = Some(error);
        }
        if recoveries.poll(&mut playback, &mut recording, shared) {
            note_pitch.cancel(playback.output.as_ref());
            note_pitch.rollback_release(playback.output.as_ref());
            midi_routing = MidiRouting::default();
            presenting_effect_preview = false;
        }
        if recording.ready
            && !recording.busy()
            && !recording.retained
            && !recoveries.busy()
            && !document_jobs.busy()
            && let Err(error) = autosave.poll(&playback, shared)
        {
            reading.error = Some(error);
        }
        if !presenting_effect_preview
            && !document_jobs.source_busy()
            && let Err(error) = playback.prepare_live_sampler(&shared.cancelled)
        {
            reading.error = Some(error);
        }
        if !document_jobs.busy() && !recoveries.busy() && playback.live_sampler.is_none() {
            playback.prepare_idle_audio();
        }
        if editor_revision != Some(playback.project_revision) {
            let current = shared.reading.lock().unwrap().editor_sources.clone();
            if current
                .as_ref()
                .is_none_or(|index| !index.matches(&playback.session))
            {
                let sources = Arc::new(waveforms::EditorSources::from(&playback.session));
                shared.reading.lock().unwrap().editor_sources = Some(sources);
                waveform_revision = playback.project_revision;
            }
            editor_revision = Some(playback.project_revision);
        }
        transients.pump(&playback.session, &shared.transients, &shared.cancelled);
        let metered_instrument = *shared.metered_instrument.lock().unwrap();
        let monitoring_midi = midi_routing.update(&mut playback, shared);
        playback.refresh(
            &mut reading,
            &mut note_pitch,
            metered_instrument,
            monitoring_midi,
        );
        shared.sidechains.refresh(if reading.status.playing {
            playback.output.as_ref()
        } else {
            None
        });
        if let Err(error) = recording.start_if_ready(&playback, shared, midi_routing.ready()) {
            reading.error = Some(error);
        }
        let update_display = display_track != metered_instrument
            || metered_instrument.is_some() && Instant::now() >= next_instrument_display;
        if update_display {
            display_track = metered_instrument;
            next_instrument_display = Instant::now() + Duration::from_millis(33);
            reading.instrument_display = display_track.and_then(|track| {
                let display = instrument_display::snapshot(
                    &playback.session.project,
                    track,
                    playback.output.as_ref(),
                    reading.status.frame,
                );
                CString::new(serde_json::to_vec(&display).ok()?)
                    .ok()
                    .map(|json| (track, json))
            });
        }
        reading.status.can_undo = playback.history.can_undo();
        reading.status.can_redo = playback.history.can_redo();
        reading.status.project_modified = playback.project_modified();
        {
            let mut published = shared.reading.lock().unwrap();
            published.status = reading.status;
            published.status.waveform_revision = waveform_revision;
            if let Some(project) = published.arrangement.as_ref()
                && published
                    .plugin_snapshot
                    .as_ref()
                    .is_none_or(|(previous, _)| !Arc::ptr_eq(project, previous))
            {
                published.plugin_snapshot =
                    Some((project.clone(), playback.session.plugin_states.clone()));
            }
            recording.publish_status(&mut published);
            published.master = reading.master;
            if update_display {
                published.instrument_display = reading.instrument_display.take();
            }
            std::mem::swap(&mut published.meters, &mut reading.meters);
            std::mem::swap(&mut published.layer_meters, &mut reading.layer_meters);
            std::mem::swap(
                &mut published.effect_input_meters,
                &mut reading.effect_input_meters,
            );
            std::mem::swap(
                &mut published.instrument_plots,
                &mut reading.instrument_plots,
            );
            if let Some(error) = reading.error.take() {
                published.error = Some(error);
            }
        }
        let command = match deferred_source_edit.take() {
            Some(command) if document_jobs.source_busy() => {
                deferred_source_edit = Some(command);
                std::thread::sleep(Duration::from_millis(16));
                continue;
            }
            Some(command) => Ok(command),
            None => commands.recv_timeout(Duration::from_millis(16)),
        };
        match command {
            Ok(command)
                if document_jobs.source_busy()
                    && (command.guarded_during_recording()
                        || matches!(command, Command::HistoryGroup(false))) =>
            {
                // Keep queued edits in order until the source receipt is published.
                deferred_source_edit = Some(command);
            }
            Ok(Command::Record(request)) if !cancelled() => {
                if document_jobs.busy() || recoveries.busy() {
                    reading.error =
                        Some("Wait for the project operation to finish before recording.".into());
                    continue;
                }
                shared.effect_preview.lock().unwrap().take();
                if presenting_effect_preview {
                    if let Err(error) = playback.preview_effect(None) {
                        reading.error = Some(error);
                        continue;
                    }
                    presenting_effect_preview = false;
                }
                match recording.record(request, &mut playback, shared) {
                    Ok(Some(targets)) => {
                        shared.midi_targets.lock().unwrap().take();
                        midi_routing.targets = targets;
                    }
                    Ok(None) => {}
                    Err(error) => reading.error = Some(error),
                }
            }
            Ok(Command::MidiFocusLost) => recording.focus_lost(shared),
            Ok(Command::MidiPanic) => recording.panic(shared),
            Ok(Command::RetryTake) => {
                if let Err(error) = recording.retry(shared) {
                    reading.error = Some(error);
                }
            }
            Ok(Command::ResolveRecovery(request)) => {
                let result = if document_jobs.busy()
                    || recording.busy()
                    || recording.retained
                    || recoveries.busy()
                {
                    Err("Finish the current project operation before using recovery.".into())
                } else if let Some(entry) = recording
                    .recoveries
                    .iter()
                    .find(|entry| entry.id == request.id)
                {
                    recoveries.start(&playback, shared, entry.clone(), request.action)
                } else {
                    Err("This recovery snapshot is no longer available.".into())
                };
                if let Err(error) = result {
                    recovery::Jobs::fail(shared, error);
                }
            }
            Ok(command @ (Command::Toggle | Command::Pause | Command::Stop))
                if recording.busy() =>
            {
                let action = if matches!(command, Command::Stop) {
                    daw_output::MidiAction::Stop
                } else {
                    daw_output::MidiAction::Pause
                };
                match recording.boundary(action, shared) {
                    Ok(true) => {}
                    Ok(false) if !matches!(command, Command::Toggle) => {
                        if let Err(error) = playback.apply(command) {
                            reading.error = Some(error);
                        }
                    }
                    Ok(false) => {}
                    Err(error) => reading.error = Some(error),
                }
            }
            Ok(command)
                if (recording.busy() || recoveries.busy())
                    && command.guarded_during_recording() =>
            {
                command.reject_during_recording(shared);
            }
            Ok(Command::EffectPlots(revision, requests)) if !cancelled() => {
                let plots = effect_plots::snapshot(
                    playback.output.as_ref(),
                    &playback.session.project,
                    &requests,
                    &playback.effect_band_solos,
                );
                if let Ok(plots) = CString::new(plots.to_string()) {
                    shared.reading.lock().unwrap().effect_plots = Some((revision, plots));
                }
            }
            Ok(Command::Plugin(event)) if !cancelled() => {
                if let Err(error) = playback.plugin_event(*event, shared) {
                    reading.error = Some(error);
                }
            }
            Ok(Command::Document(request)) if !cancelled() => {
                document_jobs.start(&mut playback, shared, *request)
            }
            Ok(Command::AnalyzeTransients(revision, clips)) => transients.request(revision, clips),
            Ok(Command::PlaceClips(request)) if !cancelled() => {
                // The last drag sample can arrive after the worker's regular poll.
                let preview = shared.note_pitch_preview.lock().unwrap().take();
                if let Some(preview) = preview {
                    note_pitch.update(
                        preview,
                        playback.session.project.project_id,
                        playback.output.as_ref(),
                    );
                }
                let result = playback.place_clips(&request, shared, &mut note_pitch);
                note_pitch.cancel(playback.output.as_ref());
                let waveforms = if result.is_ok()
                    && request
                        .command
                        .as_ref()
                        .is_some_and(clip_menu::Request::modifies_audio_assets)
                {
                    waveforms::snapshot(&playback.session, &cancelled)
                } else {
                    None
                };
                let mut published = shared.reading.lock().unwrap();
                if waveforms.is_some() {
                    published.waveforms = waveforms;
                }
                published.clip_edit = Some(match result {
                    Ok(reply) => {
                        published.arrangement = Some(Arc::new(playback.session.project.clone()));
                        reply
                    }
                    Err(error) => serde_json::json!({ "error": error }).to_string(),
                });
            }
            Ok(Command::SetDevices(devices)) if !cancelled() => {
                let result = playback.set_devices(devices);
                let reply = serde_json::json!({ "error": result.err() });
                shared.reading.lock().unwrap().device_reply = CString::new(reply.to_string()).ok();
            }
            Ok(Command::SetTiming(frame, edit)) if !cancelled() => {
                let preview_release = matches!(&edit, TimingEdit::CatalogUnits(request) if request.finishes_preview());
                if preview_release {
                    shared.effect_preview.lock().unwrap().take();
                }
                let result = playback.set_timing(frame, edit, &cancelled);
                if preview_release && presenting_effect_preview {
                    if result.is_err()
                        && let Err(error) = playback.preview_effect(None)
                    {
                        reading.error = Some(error);
                    }
                    presenting_effect_preview = false;
                }
                let reply = match result {
                    Ok(()) => serde_json::json!({ "project": playback.session.project }),
                    Err(error) => serde_json::json!({ "error": error }),
                };
                let reply = CString::new(reply.to_string()).ok();
                let mut published = shared.reading.lock().unwrap();
                published.arrangement = Some(Arc::new(playback.session.project.clone()));
                published.timing_edit = reply;
            }
            Ok(Command::MoveTracks(request)) if !cancelled() => {
                let report_tracks = !request.is_move();
                let result = request
                    .apply(&playback.session.project)
                    .and_then(|outcome| {
                        let mut candidate = playback.session.clone();
                        candidate.project = outcome.project;
                        playback.commit(candidate)?;
                        Ok(outcome.selection)
                    });
                let reply = match &result {
                    Ok(selection) => serde_json::json!({
                        "tracks": report_tracks.then_some(&playback.session.project.tracks),
                        "selection": selection,
                    }),
                    Err(error) => serde_json::json!({ "error": error }),
                };
                let reply = CString::new(reply.to_string()).ok();
                let mut published = shared.reading.lock().unwrap();
                if result.is_ok() {
                    published.arrangement = Some(Arc::new(playback.session.project.clone()));
                }
                published.track_move = reply;
            }
            Ok(Command::History(redo)) if !cancelled() => {
                shared.note_pitch_preview.lock().unwrap().take();
                note_pitch.cancel(playback.output.as_ref());
                note_pitch.rollback_release(playback.output.as_ref());
                let quality = playback.session.project.audio_quality();
                let engine = playback.session.project.stretch_engine;
                let result = playback.restore_history(redo);
                let processing_changed = quality != playback.session.project.audio_quality()
                    || engine != playback.session.project.stretch_engine;
                if quality.sample_rate_hz != playback.session.project.sample_rate_hz {
                    *shared.clip_clipboard.lock().unwrap() = None;
                }
                let peaks = processing_changed
                    .then(|| waveforms::snapshot(&playback.session, &cancelled))
                    .flatten();
                let reply = match &result {
                    Ok(()) => {
                        serde_json::json!({ "project": playback.session.project, "processing_changed": processing_changed })
                    }
                    Err(error) => serde_json::json!({ "error": error }),
                };
                let reply = CString::new(reply.to_string()).ok();
                let mut published = shared.reading.lock().unwrap();
                if result.is_ok() {
                    published.arrangement = Some(Arc::new(playback.session.project.clone()));
                }
                if peaks.is_some() {
                    published.waveforms = peaks;
                }
                published.history = reply;
            }
            Ok(Command::MemoryDetails) => {
                let report = preferences::memory_details(
                    &playback.session,
                    &playback.history,
                    playback
                        .output
                        .as_ref()
                        .map(|output| output.status.performance.snapshot())
                        .or_else(|| {
                            playback
                                .idle_preparation
                                .as_ref()
                                .map(AudioPreparation::performance)
                        }),
                    playback.preferences.cache,
                );
                shared.reading.lock().unwrap().memory_details = Some(report);
            }
            Ok(command @ Command::Mix(..)) if !cancelled() => {
                let revision = playback.project_revision;
                match playback.apply(command) {
                    Ok(()) if revision != playback.project_revision => {
                        shared.reading.lock().unwrap().arrangement =
                            Some(Arc::new(playback.session.project.clone()));
                    }
                    Ok(()) => {}
                    Err(error) => reading.error = Some(error),
                }
            }
            Ok(command) => {
                if !cancelled()
                    && let Err(error) = playback.apply(command)
                {
                    reading.error = Some(error);
                }
            }
            Err(RecvTimeoutError::Disconnected) => break,
            Err(RecvTimeoutError::Timeout) => {}
        }
    }
    Ok(())
}

#[derive(Default)]
struct MidiRouting {
    targets: Vec<Id>,
    monitoring: Vec<Id>,
    sent: (Vec<Id>, Vec<Id>),
    attached: Option<std::sync::Weak<daw_output::Status>>,
    pending: Option<daw_output::MidiSender>,
    requested_output: bool,
    input_monitors: Vec<recording::Route>,
    sent_input_monitors: Option<daw_output::monitoring::Request>,
}

impl MidiRouting {
    fn ready(&self) -> bool {
        self.attached.is_some() && self.sent.0 == self.targets && self.sent.1 == self.monitoring
    }

    fn update(&mut self, playback: &mut Playback, shared: &Shared) -> bool {
        if let Some(targets) = shared.midi_targets.lock().unwrap().take() {
            self.targets = targets;
            self.requested_output = false;
        }
        if let Some(next) = shared.input_monitors.lock().unwrap().take()
            && self.input_monitors != next
        {
            self.requested_output = false;
            self.input_monitors = next;
        }
        let input_monitors = daw_output::monitoring::Request {
            device: playback.devices.input_device.clone(),
            routes: self
                .input_monitors
                .iter()
                .filter(|route| {
                    playback.session.project.tracks.iter().any(|track| {
                        track.id == route.track && track.kind == daw_core::TrackKind::Audio
                    })
                })
                .map(|route| (route.track, route.channels))
                .collect(),
        };
        let monitored_tracks = playback.session.project.tracks.iter().filter_map(|track| {
            if track.kind != daw_core::TrackKind::Midi {
                return None;
            }
            track
                .midi_options
                .monitor
                .allows_live_input(self.targets.contains(&track.id))
                .then_some(track.id)
        });
        if !monitored_tracks.clone().eq(self.monitoring.iter().copied()) {
            self.monitoring.clear();
            self.monitoring.extend(monitored_tracks);
            self.requested_output = false;
        }
        let broker = &shared.midi.broker;
        let monitoring = shared.midi.connected() && !self.monitoring.is_empty()
            || !input_monitors.routes.is_empty();
        let attached = self.attached.as_ref().and_then(std::sync::Weak::upgrade);
        if self.attached.is_some()
            && playback.output.as_ref().is_none_or(|output| {
                attached
                    .as_ref()
                    .is_none_or(|old| !Arc::ptr_eq(old, &output.status))
            })
        {
            if broker.send(daw_recording::Command::DetachOutput).is_err() {
                return false;
            }
            self.attached = None;
            self.sent_input_monitors = None;
            self.pending = None;
            self.requested_output = false;
        }
        if monitoring && !self.requested_output {
            self.requested_output = true;
            if let Err(error) = playback.ensure_output() {
                shared.midi.report_error(error);
            }
        } else if !monitoring {
            self.requested_output = false;
        }
        if let Some(output) = &playback.output
            && output.current_plan_published()
            && self.attached.is_none()
        {
            if self.pending.is_none() {
                self.pending = output.take_midi_sender();
            }
            match broker.attach_output(&mut self.pending) {
                Ok(true) => self.attached = Some(Arc::downgrade(&output.status)),
                Ok(false) => {}
                Err(error) => shared.midi.report_error(error.into()),
            }
        } else if playback.output.is_none() {
            self.pending = None;
        }
        if (self.sent.0 != self.targets || self.sent.1 != self.monitoring)
            && broker
                .send(daw_recording::Command::Routes(
                    self.targets.clone(),
                    self.monitoring.clone(),
                ))
                .is_ok()
        {
            self.sent.0.clone_from(&self.targets);
            self.sent.1.clone_from(&self.monitoring);
        }
        if self.attached.is_some()
            && self.sent_input_monitors.as_ref() != Some(&input_monitors)
            && broker
                .send(daw_recording::Command::Monitor(
                    input_monitors.clone(),
                    playback.session.project.sample_rate_hz,
                ))
                .is_ok()
        {
            self.sent_input_monitors = Some(input_monitors);
        }
        monitoring && self.attached.is_some()
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_midi_status(audio: *const TimelineAudio) -> *mut c_char {
    unsafe { &*audio }
        .shared
        .midi
        .snapshot()
        .map_or(ptr::null_mut(), CString::into_raw)
}

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_midi_refresh(audio: *const TimelineAudio) -> bool {
    unsafe { &*audio }.shared.midi.refresh()
}

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_midi_configure(
    audio: *const TimelineAudio,
    preferences: *const c_char,
) -> bool {
    let preferences = unsafe { CStr::from_ptr(preferences) };
    serde_json::from_slice(preferences.to_bytes())
        .is_ok_and(|preferences| unsafe { &*audio }.shared.midi.configure(preferences))
}

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_midi_take_reply(audio: *const TimelineAudio) -> *mut c_char {
    unsafe { &*audio }
        .shared
        .midi
        .take_reply()
        .map_or(ptr::null_mut(), CString::into_raw)
}

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_midi_targets(audio: *const TimelineAudio, targets: *const c_char) {
    let targets = unsafe { CStr::from_ptr(targets) };
    if let Ok(targets) = serde_json::from_slice(targets.to_bytes()) {
        *unsafe { &*audio }.shared.midi_targets.lock().unwrap() = Some(targets);
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_audio_monitor(audio: *const TimelineAudio, routes: *const c_char) {
    let routes = unsafe { CStr::from_ptr(routes) };
    if let Ok(routes) = serde_json::from_slice(routes.to_bytes()) {
        *unsafe { &*audio }.shared.input_monitors.lock().unwrap() = Some(routes);
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_midi_panic(audio: *const TimelineAudio) {
    let audio = unsafe { &*audio };
    if !audio.send(Command::MidiPanic) {
        audio.shared.midi.panic();
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_audio_analyze_transients(
    audio: *const TimelineAudio,
    clips: *const c_char,
) -> u64 {
    let audio = unsafe { &*audio };
    let clips = unsafe { CStr::from_ptr(clips) };
    let Ok(request) = serde_json::from_slice::<transients::Request>(clips.to_bytes()) else {
        return 0;
    };
    let revision = audio.shared.transients.next();
    if audio.send(Command::AnalyzeTransients(revision, request)) {
        revision
    } else {
        0
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_audio_cancel_transients(audio: *const TimelineAudio, revision: u64) {
    unsafe { &*audio }.shared.transients.cancel(revision);
}

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_audio_take_transients(
    audio: *const TimelineAudio,
    revision: u64,
) -> *mut c_char {
    unsafe { &*audio }
        .shared
        .transients
        .take(revision)
        .map_or(ptr::null_mut(), CString::into_raw)
}

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_audio_beat_clip_length_bounds(
    audio: *const TimelineAudio,
    clip: *const c_char,
    minimum: *mut u64,
    maximum: *mut u64,
) -> bool {
    let Ok(id) = unsafe { CStr::from_ptr(clip) }.to_string_lossy().parse() else {
        return false;
    };
    let project = unsafe { &*audio }
        .shared
        .reading
        .lock()
        .unwrap()
        .arrangement
        .clone();
    let Some(bounds) = project.and_then(|project| edge_edit::beat_clip_length_bounds(&project, id))
    else {
        return false;
    };
    unsafe {
        minimum.write(*bounds.start());
        maximum.write(*bounds.end());
    }
    true
}

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_audio_clip_loop_bounds(
    audio: *const TimelineAudio,
    clips: *const c_char,
    left: bool,
    minimum: *mut u64,
    maximum: *mut u64,
) -> bool {
    let Ok(clips) = serde_json::from_slice::<Vec<Id>>(unsafe { CStr::from_ptr(clips) }.to_bytes())
    else {
        return false;
    };
    let reading = &unsafe { &*audio }.shared.reading;
    let Some(project) = reading.lock().unwrap().arrangement.clone() else {
        return false;
    };
    let Some(limits) = edge_edit::loop_bounds(&project, &clips, left) else {
        return false;
    };
    unsafe {
        minimum.write(*limits.start());
        maximum.write(*limits.end());
    }
    true
}

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_audio_midi_trim_bounds(
    audio: *const TimelineAudio,
    clip: *const c_char,
    left: bool,
    minimum: *mut u64,
    maximum: *mut u64,
) -> bool {
    let Ok(id) = unsafe { CStr::from_ptr(clip) }
        .to_string_lossy()
        .parse::<Id>()
    else {
        return false;
    };
    let reading = &unsafe { &*audio }.shared.reading;
    let Some(project) = reading.lock().unwrap().arrangement.clone() else {
        return false;
    };
    let Some(clip) = project
        .tracks
        .iter()
        .flat_map(|track| &track.clips)
        .find(|clip| clip.id == id)
    else {
        return false;
    };
    let edge = if left {
        daw_core::ClipEdge::Left
    } else {
        daw_core::ClipEdge::Right
    };
    let Ok(bounds) = project.midi_pattern_bounds(clip, edge) else {
        return false;
    };
    let limits = bounds.frame_limits();
    unsafe {
        minimum.write(*limits.start());
        maximum.write(*limits.end());
    }
    true
}

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_audio_preview_clips(
    audio: *const TimelineAudio,
    request: *const c_char,
) -> *mut c_char {
    let reading = &unsafe { &*audio }.shared.reading;
    let Some(project) = reading.lock().unwrap().arrangement.clone() else {
        return ptr::null_mut();
    };
    let request = unsafe { CStr::from_ptr(request) };
    let result = serde_json::from_slice::<placement::Request>(request.to_bytes())
        .ok()
        .and_then(|request| request.place(&project).ok())
        .map(|(next, selection)| placement::reply(&project, &next, selection, None))
        .and_then(|json| CString::new(json).ok());
    result.map_or(ptr::null_mut(), CString::into_raw)
}

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_audio_preview_midi_draw(
    audio: *const TimelineAudio,
    request: *const c_char,
) -> *mut c_char {
    let reading = &unsafe { &*audio }.shared.reading;
    let Some(project) = reading.lock().unwrap().arrangement.clone() else {
        return ptr::null_mut();
    };
    let request = unsafe { CStr::from_ptr(request) };
    let result = serde_json::from_slice::<editor::MidiDrawPreview>(request.to_bytes())
        .ok()
        .and_then(|request| request.notes(&project).ok())
        .and_then(|notes| serde_json::to_vec(&notes).ok())
        .and_then(|json| CString::new(json).ok());
    result.map_or(ptr::null_mut(), CString::into_raw)
}

#[unsafe(no_mangle)]
extern "C" fn timeline_audio_fade_gain(
    progress: f32,
    level: f32,
    position: f32,
    opposing: bool,
) -> f32 {
    let fade = daw_core::ClipFade {
        midpoint: level,
        midpoint_position: position,
        ..Default::default()
    };
    if opposing {
        fade.opposing_gain(progress)
    } else {
        fade.gain(progress)
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_audio_place_clips(
    audio: *const TimelineAudio,
    request: *const c_char,
) -> bool {
    let request = unsafe { CStr::from_ptr(request) };
    serde_json::from_slice(request.to_bytes())
        .is_ok_and(|request| unsafe { &*audio }.send(Command::PlaceClips(request)))
}

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_audio_copy_clips(
    audio: *const TimelineAudio,
    selection: *const c_char,
) -> *mut c_char {
    let audio = unsafe { &*audio };
    let selection = unsafe { CStr::from_ptr(selection) };
    let Some(project) = audio.shared.reading.lock().unwrap().arrangement.clone() else {
        return ptr::null_mut();
    };
    let Ok(selection) = serde_json::from_slice(selection.to_bytes()) else {
        return ptr::null_mut();
    };
    let Some(entry) = placement::ClipClipboard::capture(&project, &selection) else {
        return ptr::null_mut();
    };
    let token = CString::new(entry.token.to_string()).expect("UUID has no NUL");
    *audio.shared.clip_clipboard.lock().unwrap() = Some(entry);
    token.into_raw()
}

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_audio_can_paste_clips(
    audio: *const TimelineAudio,
    token: *const c_char,
) -> bool {
    let audio = unsafe { &*audio };
    let Some(project) = audio.shared.reading.lock().unwrap().arrangement.clone() else {
        return false;
    };
    let Ok(token) = unsafe { CStr::from_ptr(token) }
        .to_string_lossy()
        .parse::<Id>()
    else {
        return false;
    };
    audio
        .shared
        .clip_clipboard
        .lock()
        .unwrap()
        .as_ref()
        .is_some_and(|entry| entry.token == token && entry.belongs_to(&project))
}

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_audio_paste_clips(
    audio: *const TimelineAudio,
    token: *const c_char,
    track: *const c_char,
    frame: u64,
) -> bool {
    let audio = unsafe { &*audio };
    let Some(project) = audio.shared.reading.lock().unwrap().arrangement.clone() else {
        return false;
    };
    let parse_id = |value: *const c_char| {
        (!value.is_null())
            .then(|| {
                unsafe { CStr::from_ptr(value) }
                    .to_str()
                    .ok()
                    .and_then(|id| id.parse::<Id>().ok())
            })
            .flatten()
    };
    let Some(token) = parse_id(token) else {
        return false;
    };
    let track = parse_id(track);
    let request = audio
        .shared
        .clip_clipboard
        .lock()
        .unwrap()
        .as_ref()
        .filter(|clipboard| clipboard.token == token)
        .and_then(|clipboard| clipboard.paste(&project, track, frame));
    request.is_some_and(|request| audio.send(Command::PlaceClips(Box::new(request))))
}

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_audio_clip_command_enabled(
    audio: *const TimelineAudio,
    request: *const c_char,
) -> bool {
    let request = unsafe { CStr::from_ptr(request) };
    let arrangement = unsafe { &*audio }
        .shared
        .reading
        .lock()
        .unwrap()
        .arrangement
        .clone();
    arrangement.is_some_and(|project| {
        serde_json::from_slice::<clip_menu::Request>(request.to_bytes())
            .is_ok_and(|request| request.enabled(&project))
    })
}

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_audio_take_clip_edit(audio: *const TimelineAudio) -> *mut c_char {
    unsafe { &*audio }
        .shared
        .reading
        .lock()
        .unwrap()
        .clip_edit
        .take()
        .and_then(|json| CString::new(json).ok())
        .map_or(ptr::null_mut(), CString::into_raw)
}

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_audio_take_waveforms(audio: *mut TimelineAudio) -> *mut c_char {
    unsafe { &*audio }
        .shared
        .reading
        .lock()
        .unwrap()
        .waveforms
        .take()
        .map_or(ptr::null_mut(), CString::into_raw)
}

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_audio_set_devices(
    audio: *mut TimelineAudio,
    devices: *const c_char,
) -> bool {
    let devices = unsafe { CStr::from_ptr(devices) };
    serde_json::from_slice(devices.to_bytes())
        .is_ok_and(|settings| unsafe { &*audio }.send(Command::SetDevices(settings)))
}

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_audio_set_playback(
    audio: *const TimelineAudio,
    settings: *const c_char,
) -> bool {
    serde_json::from_slice(unsafe { CStr::from_ptr(settings) }.to_bytes())
        .is_ok_and(|preferences| unsafe { &*audio }.send(Command::SetPlayback(preferences)))
}

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_audio_cache_interaction(audio: *const TimelineAudio, active: bool) {
    unsafe { &*audio }
        .shared
        .cache_interaction
        .store(active, Ordering::Relaxed);
}

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_audio_request_memory_details(audio: *const TimelineAudio) -> bool {
    unsafe { &*audio }.send(Command::MemoryDetails)
}

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_audio_take_memory_details(
    audio: *const TimelineAudio,
) -> *mut c_char {
    unsafe { &*audio }
        .shared
        .reading
        .lock()
        .unwrap()
        .memory_details
        .take()
        .map_or(ptr::null_mut(), CString::into_raw)
}

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_audio_take_device_reply(audio: *mut TimelineAudio) -> *mut c_char {
    unsafe { &*audio }
        .shared
        .reading
        .lock()
        .unwrap()
        .device_reply
        .take()
        .map_or(ptr::null_mut(), CString::into_raw)
}

// The C header is the ownership contract: Swift keeps one handle on the main
// actor, lends NUL-terminated strings for each call and closes it exactly once.
#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_audio_open(
    manifest: *const c_char,
    preferences: *const c_char,
) -> *mut TimelineAudio {
    let manifest = if manifest.is_null() {
        None
    } else {
        let Ok(path) = unsafe { CStr::from_ptr(manifest) }.to_str() else {
            return ptr::null_mut();
        };
        Some(PathBuf::from(path))
    };
    let Ok(preferences) = serde_json::from_slice(unsafe { CStr::from_ptr(preferences) }.to_bytes())
    else {
        return ptr::null_mut();
    };
    TimelineAudio::open(manifest, preferences)
        .map_or(ptr::null_mut(), |audio| Box::into_raw(Box::new(audio)))
}

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_audio_close(audio: *mut TimelineAudio) {
    drop(unsafe { Box::from_raw(audio) });
}

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_audio_toggle(audio: *const TimelineAudio) -> bool {
    unsafe { &*audio }.send(Command::Toggle)
}

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_audio_pause(audio: *const TimelineAudio) -> bool {
    unsafe { &*audio }.send(Command::Pause)
}

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_audio_stop(audio: *const TimelineAudio) -> bool {
    unsafe { &*audio }.send(Command::Stop)
}

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_audio_seek(audio: *const TimelineAudio, frame: u64) -> bool {
    unsafe { &*audio }.send(Command::Seek(frame))
}

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_audio_move_tracks(
    audio: *const TimelineAudio,
    request: *const c_char,
) -> bool {
    let request = unsafe { CStr::from_ptr(request) };
    serde_json::from_slice(request.to_bytes())
        .is_ok_and(|request| unsafe { &*audio }.send(Command::MoveTracks(request)))
}

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_audio_take_track_move(audio: *const TimelineAudio) -> *mut c_char {
    unsafe { &*audio }
        .shared
        .reading
        .lock()
        .unwrap()
        .track_move
        .take()
        .map_or(ptr::null_mut(), CString::into_raw)
}

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_audio_history(audio: *const TimelineAudio, redo: bool) -> bool {
    unsafe { &*audio }.send(Command::History(redo))
}

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_audio_history_group(
    audio: *const TimelineAudio,
    begin: bool,
) -> bool {
    unsafe { &*audio }.send(Command::HistoryGroup(begin))
}

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_audio_take_history(audio: *const TimelineAudio) -> *mut c_char {
    unsafe { &*audio }
        .shared
        .reading
        .lock()
        .unwrap()
        .history
        .take()
        .map_or(ptr::null_mut(), CString::into_raw)
}

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_audio_set_tempo(
    audio: *const TimelineAudio,
    frame: u64,
    bpm: f32,
) -> bool {
    bpm.is_finite()
        && bpm > 0.0
        && unsafe { &*audio }.send(Command::SetTiming(frame, TimingEdit::Tempo(bpm)))
}

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_audio_set_signature(
    audio: *const TimelineAudio,
    frame: u64,
    numerator: u16,
    denominator: u16,
) -> bool {
    let signature = TimeSignature {
        numerator,
        denominator,
    };
    unsafe { &*audio }.send(Command::SetTiming(frame, TimingEdit::Signature(signature)))
}

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_audio_take_timing_edit(audio: *const TimelineAudio) -> *mut c_char {
    unsafe { &*audio }
        .shared
        .reading
        .lock()
        .unwrap()
        .timing_edit
        .take()
        .map_or(ptr::null_mut(), CString::into_raw)
}

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_audio_edit_arrangement(
    audio: *const TimelineAudio,
    request: *const c_char,
) -> bool {
    let request = unsafe { CStr::from_ptr(request) };
    let Ok(request) = serde_json::from_slice(request.to_bytes()) else {
        return false;
    };
    unsafe { &*audio }.send(Command::SetTiming(0, TimingEdit::Arrangement(request)))
}

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_audio_preview_tempo(
    audio: *const TimelineAudio,
    frame: u64,
    bpm: f32,
    arrangement: *const c_char,
) -> *mut c_char {
    let reading = &unsafe { &*audio }.shared.reading;
    let Some(project) = reading.lock().unwrap().arrangement.clone() else {
        return ptr::null_mut();
    };
    let edit = if arrangement.is_null() {
        TimingEdit::Tempo(bpm)
    } else {
        let Ok(request) = serde_json::from_slice(unsafe { CStr::from_ptr(arrangement) }.to_bytes())
        else {
            return ptr::null_mut();
        };
        TimingEdit::Arrangement(request)
    };
    let Ok(command) = edit.command(&project, frame) else {
        return ptr::null_mut();
    };
    // The Tempo curve only needs conductor data. The edit worker owns track
    // retiming and audio preparation.
    let conductor = Project {
        project_id: project.project_id,
        sample_rate_hz: project.sample_rate_hz,
        tempo_bpm: project.tempo_bpm,
        time_signature: project.time_signature,
        timing: project.timing.clone(),
        markers: project.markers.clone(),
        transport: project.transport.clone(),
        ..Project::default()
    };
    let Ok(next) = conductor.edited(command) else {
        return ptr::null_mut();
    };
    CString::new(
        serde_json::json!({ "bpm": next.tempo_bpm, "events": next.timing.tempos }).to_string(),
    )
    .map_or(ptr::null_mut(), CString::into_raw)
}

#[unsafe(no_mangle)]
extern "C" fn timeline_audio_library_catalog() -> *mut c_char {
    CString::new(catalog::entries(&plugins::catalog()).to_string())
        .map_or(ptr::null_mut(), CString::into_raw)
}

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_audio_can_transfer_effect(
    audio: *const TimelineAudio,
    request: *const c_char,
) -> bool {
    let request = unsafe { CStr::from_ptr(request) };
    let Ok(request) = serde_json::from_slice::<catalog::UnitRequest>(request.to_bytes()) else {
        return false;
    };
    let project = unsafe { &*audio }
        .shared
        .reading
        .lock()
        .unwrap()
        .arrangement
        .clone();
    project.is_some_and(|project| request.can_transfer(&project))
}

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_audio_can_drop_components(
    audio: *const TimelineAudio,
    request: *const c_char,
) -> bool {
    let request = unsafe { CStr::from_ptr(request) };
    let Ok(request) = serde_json::from_slice::<catalog::UnitRequest>(request.to_bytes()) else {
        return false;
    };
    let project = unsafe { &*audio }
        .shared
        .reading
        .lock()
        .unwrap()
        .arrangement
        .clone();
    project.is_some_and(|project| request.can_drop_components(&project))
}

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_audio_add_catalog_units(
    audio: *const TimelineAudio,
    request: *const c_char,
) -> bool {
    let request = unsafe { CStr::from_ptr(request) };
    let Ok(request) = serde_json::from_slice(request.to_bytes()) else {
        return false;
    };
    unsafe { &*audio }.send(Command::SetTiming(
        0,
        TimingEdit::CatalogUnits(Box::new(request)),
    ))
}

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_audio_preview_effect(
    audio: *const TimelineAudio,
    request: *const c_char,
) -> bool {
    let preview = if request.is_null() {
        EffectPreview::Clear
    } else {
        let request = unsafe { CStr::from_ptr(request) };
        let Ok(request) = serde_json::from_slice::<catalog::UnitRequest>(request.to_bytes()) else {
            return false;
        };
        if !request.supports_live_preview() {
            return false;
        }
        EffectPreview::Update(Box::new(request))
    };
    *unsafe { &*audio }.shared.effect_preview.lock().unwrap() = Some(preview);
    true
}

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_audio_audition_chord(
    audio: *const TimelineAudio,
    track: *const c_char,
    key: *const c_char,
) -> bool {
    let request = if track.is_null() || key.is_null() {
        None
    } else {
        let Ok(track) = Id::try_parse_ascii(unsafe { CStr::from_ptr(track) }.to_bytes()) else {
            return false;
        };
        let Some(chord) = unsafe { CStr::from_ptr(key) }
            .to_str()
            .ok()
            .and_then(catalog::chord)
        else {
            return false;
        };
        Some(catalog::Preview::Chord { track, chord })
    };
    unsafe { &*audio }.send(Command::CatalogAudition(request))
}

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_audio_editor_audition(
    audio: *const TimelineAudio,
    request: *const c_char,
) -> bool {
    let request = if request.is_null() {
        None
    } else {
        let Ok(value) = serde_json::from_slice(unsafe { CStr::from_ptr(request) }.to_bytes())
        else {
            return false;
        };
        Some(value)
    };
    unsafe { &*audio }.send(Command::CatalogAudition(request))
}

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_audio_release_audition(audio: *const TimelineAudio) -> bool {
    unsafe { &*audio }.send(Command::ReleaseAudition)
}

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_audio_loop(
    audio: *const TimelineAudio,
    enabled: bool,
    start: u64,
    end: u64,
) -> bool {
    start < end
        && unsafe { &*audio }.send(Command::Loop(Loop {
            enabled,
            start_frame: start,
            end_frame: end,
        }))
}

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_audio_metronome(audio: *const TimelineAudio, enabled: bool) -> bool {
    unsafe { &*audio }.send(Command::Metronome(enabled))
}

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_audio_master_gain(audio: *const TimelineAudio, value: f32) -> bool {
    value.is_finite() && unsafe { &*audio }.send(Command::MasterGain(value))
}

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_audio_mix(
    audio: *const TimelineAudio,
    track: *const c_char,
    subtrack: *const c_char,
    control: u32,
    value: f32,
) -> bool {
    let Ok(track) = Id::try_parse_ascii(unsafe { CStr::from_ptr(track) }.to_bytes()) else {
        return false;
    };
    let subtrack = if subtrack.is_null() {
        None
    } else {
        let Ok(id) = Id::try_parse_ascii(unsafe { CStr::from_ptr(subtrack) }.to_bytes()) else {
            return false;
        };
        Some(id)
    };
    value.is_finite() && unsafe { &*audio }.send(Command::Mix(track, subtrack, control, value))
}

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_audio_status(audio: *const TimelineAudio) -> TimelineAudioStatus {
    unsafe { &*audio }.shared.reading.lock().unwrap().status
}

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_audio_meter(
    audio: *const TimelineAudio,
    row: *const c_char,
) -> TimelineAudioLevels {
    let reading = unsafe { &*audio }.shared.reading.lock().unwrap();
    if row.is_null() {
        reading.master
    } else {
        Id::try_parse_ascii(unsafe { CStr::from_ptr(row) }.to_bytes())
            .ok()
            .and_then(|id| reading.meters.get(&id).copied())
            .unwrap_or_default()
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_audio_reset_meter(
    audio: *const TimelineAudio,
    row: *const c_char,
) -> bool {
    let id = if row.is_null() {
        None
    } else {
        let Ok(id) = Id::try_parse_ascii(unsafe { CStr::from_ptr(row) }.to_bytes()) else {
            return false;
        };
        Some(id)
    };
    unsafe { &*audio }.send(Command::ResetMeter(id))
}

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_audio_instrument_plot_position(
    audio: *const TimelineAudio,
    track: *const c_char,
    id: *const c_char,
    kind: u8,
) -> TimelineAudioPlotPosition {
    let parse = |id| Id::try_parse_ascii(unsafe { CStr::from_ptr(id) }.to_bytes());
    let (Ok(track), Ok(id)) = (parse(track), parse(id)) else {
        return TimelineAudioPlotPosition::default();
    };
    unsafe { &*audio }
        .shared
        .reading
        .lock()
        .unwrap()
        .instrument_plots
        .get(&(track, id, kind))
        .copied()
        .unwrap_or_default()
}

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_audio_instrument_display(
    audio: *const TimelineAudio,
    track: *const c_char,
) -> *mut c_char {
    let Ok(track) = Id::try_parse_ascii(unsafe { CStr::from_ptr(track) }.to_bytes()) else {
        return std::ptr::null_mut();
    };
    unsafe { &*audio }
        .shared
        .reading
        .lock()
        .unwrap()
        .instrument_display
        .as_ref()
        .filter(|(id, _)| *id == track)
        .map_or(std::ptr::null_mut(), |(_, json)| json.clone().into_raw())
}

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_audio_monitor_instrument(
    audio: *const TimelineAudio,
    track: *const c_char,
) {
    let owner = if track.is_null() {
        None
    } else {
        Id::try_parse_ascii(unsafe { CStr::from_ptr(track) }.to_bytes()).ok()
    };
    *unsafe { &*audio }.shared.metered_instrument.lock().unwrap() = owner;
}

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_audio_layer_meter(
    audio: *const TimelineAudio,
    track: *const c_char,
    layer: *const c_char,
) -> TimelineAudioLevels {
    unsafe { instrument_meter_key(track, layer) }
        .and_then(|key| {
            unsafe { &*audio }
                .shared
                .reading
                .lock()
                .unwrap()
                .layer_meters
                .get(&key)
                .copied()
        })
        .unwrap_or_default()
}

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_audio_reset_layer_meter(
    audio: *const TimelineAudio,
    track: *const c_char,
    layer: *const c_char,
) -> bool {
    unsafe { instrument_meter_key(track, layer) }.is_some_and(|(track, layer)| {
        unsafe { &*audio }.send(Command::ResetLayerMeter(track, layer))
    })
}

unsafe fn instrument_meter_key(track: *const c_char, layer: *const c_char) -> Option<(Id, Id)> {
    if track.is_null() || layer.is_null() {
        return None;
    }
    Some((
        Id::try_parse_ascii(unsafe { CStr::from_ptr(track) }.to_bytes()).ok()?,
        Id::try_parse_ascii(unsafe { CStr::from_ptr(layer) }.to_bytes()).ok()?,
    ))
}

unsafe fn effect_input_target(
    track: *const c_char,
    layer: *const c_char,
) -> Option<daw_core::EffectChainTarget> {
    use daw_core::EffectChainTarget::{Layer, Master, Track};
    if !layer.is_null() {
        unsafe { instrument_meter_key(track, layer) }.map(|(track, layer)| Layer { track, layer })
    } else if track.is_null() {
        Some(Master)
    } else {
        Id::try_parse_ascii(unsafe { CStr::from_ptr(track) }.to_bytes())
            .ok()
            .map(Track)
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_audio_effect_input_meter(
    audio: *const TimelineAudio,
    track: *const c_char,
    layer: *const c_char,
) -> TimelineAudioLevels {
    unsafe { effect_input_target(track, layer) }
        .and_then(|target| {
            unsafe { &*audio }
                .shared
                .reading
                .lock()
                .unwrap()
                .effect_input_meters
                .get(&target)
                .copied()
        })
        .unwrap_or_default()
}

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_audio_reset_effect_input_meter(
    audio: *const TimelineAudio,
    track: *const c_char,
    layer: *const c_char,
) -> bool {
    unsafe { effect_input_target(track, layer) }
        .is_some_and(|target| unsafe { &*audio }.send(Command::ResetEffectInputMeter(target)))
}

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_audio_take_error(audio: *const TimelineAudio) -> *mut c_char {
    unsafe { &*audio }
        .shared
        .reading
        .lock()
        .unwrap()
        .error
        .take()
        .and_then(|error| CString::new(error.replace('\0', "�")).ok())
        .map_or(ptr::null_mut(), CString::into_raw)
}

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_audio_free_string(value: *mut c_char) {
    drop(unsafe { CString::from_raw(value) });
}
