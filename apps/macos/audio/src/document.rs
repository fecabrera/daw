use super::{Command, Playback, Shared, TimelineAudio, waveforms};
use daw_core::{AudioQuality, Id, Project, ProjectDisplay, StretchEngine};
use daw_media::{ExportChannels, ExportFormat, ExportSettings, Mp3Bitrate, WavCodec};
use daw_project::source_collection::{
    CollectionOutcome, CollectionPhase, CollectionProgress, CollectionStatus,
    SourceCollectionSnapshot,
};
use daw_project::{SavedSession, SourceCleanup};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    ffi::{CStr, CString, c_char},
    path::PathBuf,
    ptr,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc::{self, Receiver, TryRecvError},
    },
};

#[derive(Deserialize)]
#[serde(tag = "operation", rename_all = "snake_case")]
pub(super) enum Request {
    Settings {
        name: String,
        quality: AudioQuality,
        integrated: bool,
    },
    Save {
        display: Option<ProjectDisplay>,
    },
    SaveAs {
        parent: PathBuf,
        name: String,
        display: Option<ProjectDisplay>,
    },
    Export {
        path: PathBuf,
        overwrite: bool,
        options: ExportOptions,
    },
    Collect {
        display: Option<ProjectDisplay>,
    },
    Cleanup,
    Separate {
        clip: Id,
        models: daw_project::SeparationModels,
    },
    BeatSample {
        subtrack: Id,
        clip: Option<Id>,
        path: Option<PathBuf>,
    },
    LayerSample {
        track: Id,
        layer: Id,
        path: Option<PathBuf>,
        clip: Option<Id>,
        #[serde(default)]
        replace_source: bool,
    },
}

#[derive(Deserialize)]
pub(super) struct ExportOptions {
    format: String,
    quality: u32,
    sample_rate_hz: u32,
    mono: bool,
    bounds: ExportBounds,
    include_tail: bool,
}

#[derive(Deserialize)]
struct ExportBounds {
    start_frame: u64,
    end_frame: u64,
}

impl ExportOptions {
    fn settings(&self) -> Result<ExportSettings, String> {
        let mut settings = ExportSettings {
            format: match self.format.as_str() {
                "wav" => ExportFormat::Wav,
                "mp3" => ExportFormat::Mp3,
                "aac" => ExportFormat::Aac,
                _ => return Err("Unsupported export format.".into()),
            },
            channels: if self.mono {
                ExportChannels::Mono
            } else {
                ExportChannels::Stereo
            },
            sample_rate_hz: Some(self.sample_rate_hz),
            ..ExportSettings::default()
        };
        if settings.format == ExportFormat::Wav {
            settings.wav_codec = match self.quality {
                16 => WavCodec::Pcm16,
                24 => WavCodec::Pcm24,
                32 => WavCodec::Float32,
                _ => return Err("Unsupported WAV encoding.".into()),
            };
        } else {
            let bitrate = match self.quality {
                128 => Mp3Bitrate::Kbps128,
                192 => Mp3Bitrate::Kbps192,
                256 => Mp3Bitrate::Kbps256,
                320 => Mp3Bitrate::Kbps320,
                _ => return Err("Unsupported export bitrate.".into()),
            };
            settings.mp3_bitrate = bitrate;
            settings.aac_bitrate = bitrate;
        }
        Ok(settings)
    }
}

enum Completed {
    Saved(Box<SavedSession>, bool, u64),
    Collected(Box<CollectionOutcome>, u64),
    Cleaned(Option<Box<SourceCleanup>>, Option<Id>),
    CollectionCancelled(Vec<String>),
    Exported(Vec<String>),
    Separated(
        Box<Project>,
        Box<daw_project::PreparedSeparation>,
        Option<CString>,
    ),
    Sample(Box<Project>, Box<daw_project::Session>, Option<CString>),
}

#[derive(Default)]
pub(super) struct SourceOperation {
    cancel: AtomicBool,
    progress: Mutex<Option<CollectionProgress>>,
}

#[derive(Default)]
pub(super) struct Jobs {
    pending: Option<Receiver<Result<Completed, String>>>,
    waiting_for_plugins: Option<(Request, std::time::Instant)>,
    source_pending: bool,
}

impl Jobs {
    pub(super) fn busy(&self) -> bool {
        self.pending.is_some() || self.waiting_for_plugins.is_some()
    }

    pub(super) fn source_busy(&self) -> bool {
        self.source_pending
    }

    pub(super) fn start(&mut self, playback: &mut Playback, shared: &Shared, request: Request) {
        if self.busy() {
            finish(
                playback,
                shared,
                Err("A project file operation is already running.".into()),
            );
            return;
        }
        if matches!(request, Request::Collect { .. } | Request::Cleanup) {
            if playback.live_sampler.is_some() {
                finish(
                    playback,
                    shared,
                    Err("Wait for sample preparation to finish.".into()),
                );
                return;
            }
            playback.history.finish_group();
        }
        if matches!(
            request,
            Request::Save { .. }
                | Request::SaveAs { .. }
                | Request::Export { .. }
                | Request::Collect { .. }
        ) && plugin_capture_needed(playback)
        {
            shared.reading.lock().unwrap().plugin_capture_requested = true;
            self.waiting_for_plugins = Some((request, std::time::Instant::now()));
            return;
        }
        let result = match request {
            Request::Settings {
                name,
                quality,
                integrated,
            } => settings(playback, shared, name, quality, integrated),
            request => match self.spawn(playback, shared, request) {
                Ok(()) => return,
                Err(error) => Err(error),
            },
        };
        finish(playback, shared, result);
    }

    fn spawn(
        &mut self,
        playback: &Playback,
        shared: &Shared,
        request: Request,
    ) -> Result<(), String> {
        let mut live = playback.session.clone();
        let navigation_revision = playback.navigation_revision;
        if let Some(output) = &playback.output {
            live.project.transport.playhead_frame = output.transport_intent().frame;
        }
        let mut separation = None;
        let mut export_progress = None;
        let mut source_operation = None;
        let work: Box<dyn FnOnce() -> Result<Completed, String> + Send> = match request {
            Request::Collect { display } => {
                if live.folder.is_none() || live.recovered_working_copy() {
                    return Err("Save the project before collecting its sources.".into());
                }
                let snapshot = live
                    .source_collection_snapshot(Some(&playback.history), playback.project_revision)
                    .and_then(|snapshot| match display {
                        Some(display) => snapshot.with_display(display),
                        None => Ok(snapshot),
                    })
                    .map_err(message)?;
                let state = Arc::new(SourceOperation::default());
                source_operation = Some(state.clone());
                let closed = shared.cancelled.clone();
                Box::new(move || collect(snapshot, &state, &closed, navigation_revision))
            }
            Request::Cleanup => {
                if live.recovered_working_copy() {
                    return Err("Save As before cleaning up the recovered project.".into());
                }
                let (clipboard, token) = {
                    let clipboard = shared.clip_clipboard.lock().unwrap();
                    let entry = clipboard
                        .as_ref()
                        .filter(|entry| entry.belongs_to(&live.project));
                    (
                        entry.map_or_else(Vec::new, |entry| entry.asset_ids()),
                        entry.map(|entry| entry.token),
                    )
                };
                let history = playback.history.clone();
                let state = Arc::new(SourceOperation::default());
                source_operation = Some(state.clone());
                let closed = shared.cancelled.clone();
                Box::new(move || {
                    SourceCleanup::prepare(live, history, clipboard, || {
                        state.cancel.load(Ordering::Acquire) || closed.load(Ordering::Acquire)
                    })
                    .map(|cleanup| Completed::Cleaned(cleanup.map(Box::new), token))
                    .map_err(|error| format!("Source cleanup failed. {error}"))
                })
            }
            Request::Save { display } => {
                if live.recovered_working_copy() {
                    return Err("Save the recovered project to a new folder.".into());
                }
                let folder = live
                    .folder
                    .clone()
                    .ok_or("Choose a project folder first.")?;
                if let Some(display) = display {
                    live.project.display = display;
                }
                let snapshot = live
                    .save_snapshot(Some(&playback.history))
                    .map_err(message)?;
                Box::new(move || {
                    snapshot
                        .save(&folder)
                        .map(|saved| Completed::Saved(Box::new(saved), false, navigation_revision))
                        .map_err(message)
                })
            }
            Request::SaveAs {
                parent,
                name,
                display,
            } => {
                if let Some(display) = display {
                    live.project.display = display;
                }
                let snapshot = live
                    .save_snapshot(Some(&playback.history))
                    .map_err(message)?;
                Box::new(move || {
                    snapshot
                        .save_new(&parent, &name)
                        .map(|saved| Completed::Saved(Box::new(saved), true, navigation_revision))
                        .map_err(message)
                })
            }
            Request::Export {
                path,
                overwrite,
                options,
            } => {
                let retained = playback
                    .history
                    .export_source_paths(&live)
                    .map_err(message)?;
                let settings = options.settings()?;
                let region = daw_project::ExportRegion {
                    start_frame: options.bounds.start_frame,
                    end_frame: options.bounds.end_frame,
                    include_tail: options.include_tail,
                };
                let progress = Arc::new(AtomicU64::new((-1.0_f64).to_bits()));
                export_progress = Some(progress.clone());
                Box::new(move || {
                    live.export_region_with_retained_sources(
                        &path,
                        overwrite,
                        settings,
                        region,
                        &retained,
                        |frames, total| {
                            if total > 0 {
                                let fraction = frames as f64 / total as f64;
                                progress.store(fraction.to_bits(), Ordering::Relaxed);
                            }
                        },
                    )
                    .map(Completed::Exported)
                    .map_err(message)
                })
            }
            Request::Separate { clip, models } => {
                if !daw_project::SEPARATION_AVAILABLE || !models.is_configured() {
                    return Err("Choose and validate a stem separation model in Settings.".into());
                }
                let before = Box::new(playback.session.project.clone());
                let progress = daw_project::SeparationProgress::default();
                separation = Some(progress.clone());
                Box::new(move || {
                    let stems = live
                        .separate_clip(clip, &models, &progress)
                        .map_err(message)?;
                    let cancelled = || progress.cancel.load(super::Ordering::Acquire);
                    let peaks = waveforms::snapshot(stems.session(), &cancelled);
                    progress.check().map_err(message)?;
                    Ok(Completed::Separated(before, Box::new(stems), peaks))
                })
            }
            Request::BeatSample {
                subtrack,
                clip,
                path,
            } => {
                let before = Box::new(playback.session.project.clone());
                let cancel = shared.cancelled.clone();
                Box::new(move || {
                    let cancelled = || cancel.load(super::Ordering::Acquire);
                    let next = match (clip, path) {
                        (Some(id), None) => {
                            let source = sample_source(&live.project, id)?;
                            live.with_beat_sampler_clip(subtrack, source, &cancelled)
                                .map_err(message)?
                        }
                        (None, Some(path)) => {
                            let data = daw_media::decode_audio_cached(
                                &path,
                                live.project.sample_rate_hz,
                                &cancelled,
                            )
                            .map_err(message)?;
                            live.with_beat_sampler_decoded(subtrack, &path, data, &cancelled)
                                .map_err(message)?
                        }
                        _ => return Err("Choose one audio file or clip.".into()),
                    };
                    let peaks = waveforms::snapshot(&next, &cancelled);
                    if cancelled() {
                        return Err("Sample preparation cancelled.".into());
                    }
                    Ok(Completed::Sample(before, Box::new(next), peaks))
                })
            }
            Request::LayerSample {
                track,
                layer,
                path,
                clip,
                replace_source,
            } => {
                let before = Box::new(playback.session.project.clone());
                let cancel = shared.cancelled.clone();
                Box::new(move || {
                    let cancelled = || cancel.load(super::Ordering::Acquire);
                    let next = match (clip, path) {
                        (Some(id), None) if !replace_source => {
                            let source = sample_source(&live.project, id)?;
                            live.with_sampler_clip_cancellable(track, layer, source, &cancelled)
                        }
                        (None, Some(path)) => {
                            let data = daw_media::decode_audio_cached(
                                &path,
                                live.project.sample_rate_hz,
                                &cancelled,
                            )
                            .map_err(message)?;
                            if replace_source {
                                live.with_layer_sampler_decoded(
                                    track, layer, &path, data, &cancelled,
                                )
                            } else {
                                live.with_sampler_decoded(track, layer, &path, data, &cancelled)
                            }
                        }
                        _ => return Err("Choose one audio file or clip.".into()),
                    }
                    .map_err(message)?;
                    let peaks = waveforms::snapshot(&next, &cancelled);
                    if cancelled() {
                        return Err("Sample preparation cancelled.".into());
                    }
                    Ok(Completed::Sample(before, Box::new(next), peaks))
                })
            }
            _ => unreachable!("handled by the control worker"),
        };
        let (send, receive) = mpsc::channel();
        std::thread::Builder::new()
            .name("Timeline project file".into())
            .spawn(move || {
                let _ = send.send(work());
            })
            .map_err(message)?;
        *shared.separation.lock().unwrap() = separation;
        *shared.export_progress.lock().unwrap() = export_progress;
        self.source_pending = source_operation.is_some();
        *shared.source_operation.lock().unwrap() = source_operation;
        self.pending = Some(receive);
        Ok(())
    }

    pub(super) fn poll(&mut self, playback: &mut Playback, shared: &Shared) {
        if let Some((_, started)) = &self.waiting_for_plugins {
            let waiting = plugin_capture_needed(playback);
            if waiting && started.elapsed() < std::time::Duration::from_secs(4) {
                return;
            }
            let (request, _) = self.waiting_for_plugins.take().unwrap();
            shared.reading.lock().unwrap().plugin_capture_requested = false;
            if waiting {
                finish(playback, shared, Err("Plug-in state capture did not finish. End the parameter gesture and retry.".into()));
            } else {
                self.start(playback, shared, request);
            }
            return;
        }
        let Some(pending) = &self.pending else { return };
        let completed = match pending.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => Err("The project file worker stopped.".into()),
        };
        self.pending = None;
        self.source_pending = false;
        let source_operation = shared.source_operation.lock().unwrap().take();
        let separation = shared.separation.lock().unwrap().take();
        shared.export_progress.lock().unwrap().take();
        let result = completed.and_then(|completed| match completed {
            Completed::Collected(outcome, navigation_revision) => {
                publish_collection(playback, &outcome, navigation_revision)
            }
            Completed::CollectionCancelled(warnings) => Ok(json!({
                "source_status": "Source collection cancelled", "warnings": warnings
            })),
            Completed::Cleaned(cleanup, token) => {
                let cancelled = source_operation.as_ref().is_some_and(|state| state.cancel.load(Ordering::Acquire));
                publish_cleanup(playback, shared, cleanup, token, cancelled)
            }
            Completed::Separated(before, stems, peaks) => {
                if let Some(progress) = separation {
                    progress.check().map_err(message)?;
                }
                publish_media_edit(playback, shared, &before, stems.session().clone(), peaks)?;
                let report = json!({ "project": playback.session.project, "stem_names": stems.stems.names(),
                    "warnings": &stems.warnings, "waveforms_changed": true, "tracks_changed": true });
                stems.publish();
                Ok(report)
            }
            Completed::Sample(before, next, peaks) => {
                publish_media_edit(playback, shared, &before, *next, peaks)?;
                Ok(json!({ "project": playback.session.project, "waveforms_changed": true }))
            }
            Completed::Exported(warnings) => {
                Ok(json!({ "warnings": warnings }))
            }
            Completed::Saved(saved, renamed, navigation_revision) => {
                if renamed && playback.session.project.name != saved.session.project.name {
                    let mut live = playback.session.clone();
                    let mut history = playback.history.clone();
                    live.project.name.clone_from(&saved.session.project.name);
                    history.record(&live).map_err(message)?;
                    saved
                        .apply(&mut live, Some(&mut history))
                        .map_err(message)?;
                    playback.session = live;
                    playback.history = history;
                } else {
                    saved
                        .apply(&mut playback.session, Some(&mut playback.history))
                        .map_err(message)?;
                }
                playback.session.project.display = saved.session.project.display;
                playback.saved_navigation_revision = navigation_revision;
                Ok(json!({ "project": playback.session.project, "saved": true, "folder": playback.session.folder,
                    "message": notice("", &saved.session.warnings) }))
            }
        });
        finish(playback, shared, result);
    }
}

fn plugin_capture_needed(playback: &Playback) -> bool {
    playback
        .session
        .project
        .hosted_units()
        .iter()
        .any(|(_, settings)| {
            settings.state.is_some()
                && !settings.recallable()
                && playback
                    .session
                    .plugin_host
                    .as_ref()
                    .is_some_and(|host| !host.is_missing(&settings.plugin.identity))
        })
}

fn publish_media_edit(
    playback: &mut Playback,
    shared: &Shared,
    before: &Project,
    mut next: daw_project::Session,
    peaks: Option<CString>,
) -> Result<(), String> {
    // Transport navigation is independent of the captured edit.
    let mut current = playback.session.project.clone();
    current.transport.playhead_frame = before.transport.playhead_frame;
    if current != *before {
        return Err("The project changed during audio preparation.".into());
    }
    next.project.transport.playhead_frame = playback.session.project.transport.playhead_frame;
    let mut history = playback.history.clone();
    history.record(&next).map_err(message)?;
    playback.request_catalog_audition(None);
    playback.publish(next)?;
    playback.history = history;
    if peaks.is_some() {
        shared.reading.lock().unwrap().waveforms = peaks;
    }
    Ok(())
}

fn settings(
    playback: &mut Playback,
    shared: &Shared,
    name: String,
    quality: AudioQuality,
    integrated: bool,
) -> Result<Value, String> {
    let name = name.trim();
    if name.is_empty() || name.chars().any(char::is_control) {
        return Err("Enter a valid project name.".into());
    }
    quality.validate().map_err(message)?;
    let engine = if integrated {
        StretchEngine::INTEGRATED
    } else {
        StretchEngine::RUBBER_BAND
    };
    let processing_changed = quality != playback.session.project.audio_quality()
        || engine != playback.session.project.stretch_engine;
    if !processing_changed && name == playback.session.project.name {
        return Ok(json!({}));
    }

    let mut live = playback.session.clone();
    if let Some(output) = &playback.output {
        live.project.transport.playhead_frame = output.transport_intent().frame;
    }
    let rate_changed = quality.sample_rate_hz != live.project.sample_rate_hz;
    let cancelled = || shared.cancelled.load(super::Ordering::Acquire);
    let mut candidate = if processing_changed {
        live.with_processing_settings_cancellable(
            quality.sample_rate_hz,
            quality.buffer_size_frames,
            engine,
            &cancelled,
        )
        .map_err(message)?
    } else {
        live
    };
    candidate.project.name = name.to_owned();
    candidate.project.output_sample_format = quality.output_sample_format;
    candidate.project.validate().map_err(message)?;
    let mut history = playback.history.clone();
    history.finish_group();
    history.record(&candidate).map_err(message)?;
    let peaks = processing_changed
        .then(|| waveforms::snapshot(&candidate, &cancelled))
        .flatten();
    if cancelled() {
        return Err("Project settings cancelled.".into());
    }
    if processing_changed {
        playback.request_catalog_audition(None);
        playback.output = None;
    }
    playback.session = candidate;
    playback.project_revision = playback.project_revision.wrapping_add(1);
    playback.history = history;
    if rate_changed {
        *shared.clip_clipboard.lock().unwrap() = None;
    }
    if peaks.is_some() {
        shared.reading.lock().unwrap().waveforms = peaks;
    }
    Ok(json!({ "project": playback.session.project, "processing_changed": processing_changed }))
}

fn collect(
    snapshot: SourceCollectionSnapshot,
    state: &SourceOperation,
    closed: &AtomicBool,
    navigation_revision: u64,
) -> Result<Completed, String> {
    let cancelled = || state.cancel.load(Ordering::Acquire) || closed.load(Ordering::Acquire);
    let preflight = match snapshot.preflight(None, &cancelled) {
        Ok(preflight) => preflight,
        Err(_) if cancelled() => {
            return Ok(Completed::CollectionCancelled(Vec::new()));
        }
        Err(error) => return Err(message(error)),
    };
    if cancelled() {
        return Ok(Completed::CollectionCancelled(Vec::new()));
    }
    if !preflight.is_ready() {
        let mut details =
            vec!["Required sources could not be verified. No sources were collected.".into()];
        for diagnostic in preflight.diagnostics() {
            let owners = diagnostic
                .owners
                .iter()
                .map(|&index| snapshot.owners()[index].asset_name.as_str())
                .collect::<std::collections::BTreeSet<_>>()
                .into_iter()
                .collect::<Vec<_>>()
                .join(", ");
            details.push(format!(
                "{}\n{}\nAssets: {owners}",
                diagnostic.path.display(),
                diagnostic.message
            ));
        }
        return Err(details.join("\n\n"));
    }
    let plan = preflight.into_plan().map_err(message)?;
    // The playback worker defers project edits and file commands through publication.
    match plan.execute(
        &|_| !closed.load(Ordering::Acquire),
        &cancelled,
        &mut |progress| {
            *state.progress.lock().unwrap() = Some(progress);
            Ok(())
        },
    ) {
        Ok(outcome) => Ok(Completed::Collected(Box::new(outcome), navigation_revision)),
        Err(error) if cancelled() => {
            let warnings = error
                .0
                .split_once("; cleanup warnings: ")
                .map(|(_, warnings)| vec![warnings.into()])
                .unwrap_or_default();
            Ok(Completed::CollectionCancelled(warnings))
        }
        Err(error) => Err(message(error)),
    }
}

fn publish_collection(
    playback: &mut Playback,
    result: &CollectionOutcome,
    navigation_revision: u64,
) -> Result<Value, String> {
    if result.status() == CollectionStatus::RecoveryRequired {
        let path = result
            .recovery_manifest()
            .map(|path| path.display().to_string())
            .unwrap_or_default();
        return Err(format!(
            "Collection needs recovery. The manifest commit could not be confirmed. Keep the project files and the candidate manifest.\n{path}"
        ));
    }
    result
        .apply(&mut playback.session, Some(&mut playback.history), playback.project_revision)
        .map_err(|error| format!("Sources were saved on disk, but the active state was retained. Reopen the saved project to use the collected sources.\n{error}"))?;
    playback.saved_navigation_revision = navigation_revision;
    let progress = result.progress();
    Ok(
        json!({ "project": playback.session.project, "saved": true, "folder": playback.session.folder,
               "source_status": format!("Project sources collected and saved · {} files · {} bytes", progress.files_copied, progress.copied_bytes),
               "warnings": result.warnings() }),
    )
}

fn publish_cleanup(
    playback: &mut Playback,
    shared: &Shared,
    cleanup: Option<Box<SourceCleanup>>,
    token: Option<Id>,
    cancelled: bool,
) -> Result<Value, String> {
    let clipboard = shared.clip_clipboard.lock().unwrap();
    let current = clipboard
        .as_ref()
        .filter(|entry| entry.belongs_to(&playback.session.project));
    if cancelled || current.map(|entry| entry.token) != token {
        return Ok(json!({ "source_status": "Source cleanup cancelled" }));
    }
    let Some(cleanup) = cleanup else {
        return Ok(json!({ "source_status": "No unused project sources" }));
    };
    let removed = cleanup.removed();
    let retired = cleanup.publish(&mut playback.session, &mut playback.history);
    drop(clipboard);
    std::thread::spawn(move || drop(retired));
    playback.project_revision = playback.project_revision.wrapping_add(1);
    let sources = if removed == 1 { "source" } else { "sources" };
    let save = if playback.project_modified() {
        " Save to keep the changes."
    } else {
        ""
    };
    Ok(json!({ "project": playback.session.project,
        "source_status": format!("Removed {removed} unused {sources}.{save}") }))
}

fn notice(summary: &str, warnings: &[String]) -> String {
    std::iter::once(summary)
        .chain(warnings.iter().map(String::as_str))
        .filter(|value| !value.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

fn sample_source(project: &Project, id: Id) -> Result<&daw_core::Clip, String> {
    project
        .tracks
        .iter()
        .flat_map(|track| &track.clips)
        .find(|clip| clip.id == id)
        .ok_or_else(|| "The source clip is unavailable.".into())
}

fn message(error: impl std::fmt::Display) -> String {
    error.to_string()
}

fn finish(playback: &Playback, shared: &Shared, result: Result<Value, String>) {
    let mut reading = shared.reading.lock().unwrap();
    reading.status.project_modified = playback.project_modified();
    reading.arrangement = Some(std::sync::Arc::new(playback.session.project.clone()));
    let payload = result.unwrap_or_else(|error| json!({ "error": error }));
    reading.document_reply = CString::new(payload.to_string()).ok();
}

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_audio_document(
    audio: *const TimelineAudio,
    request: *const c_char,
) -> bool {
    let request = unsafe { CStr::from_ptr(request) };
    serde_json::from_slice::<Request>(request.to_bytes())
        .is_ok_and(|request| unsafe { &*audio }.send(Command::Document(Box::new(request))))
}

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_audio_take_document_reply(
    audio: *const TimelineAudio,
) -> *mut c_char {
    unsafe { &*audio }
        .shared
        .reading
        .lock()
        .unwrap()
        .document_reply
        .take()
        .map_or(ptr::null_mut(), CString::into_raw)
}

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_audio_source_progress(audio: *const TimelineAudio) -> *mut c_char {
    let shared = &unsafe { &*audio }.shared;
    let state = shared.source_operation.lock().unwrap().clone();
    let Some(state) = state else {
        return ptr::null_mut();
    };
    let progress = *state.progress.lock().unwrap();
    let phase = match progress.map(|progress| progress.phase) {
        None => "checking",
        Some(CollectionPhase::Validating) => "validating",
        Some(CollectionPhase::Staging) => "copying",
        Some(CollectionPhase::Verifying) => "verifying",
        Some(
            CollectionPhase::Publishing
            | CollectionPhase::Committed
            | CollectionPhase::RecoveryRequired,
        ) => "saving",
    };
    super::midi::encode(&json!({
        "phase": phase,
        "files_copied": progress.map(|progress| progress.files_copied),
        "total_files": progress.map(|progress| progress.total_files),
        "copied_bytes": progress.map(|progress| progress.copied_bytes),
        "total_copy_bytes": progress.map(|progress| progress.total_copy_bytes),
    }))
    .map_or(ptr::null_mut(), CString::into_raw)
}

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_audio_cancel_source_operation(audio: *const TimelineAudio) -> bool {
    let shared = &unsafe { &*audio }.shared;
    let state = shared.source_operation.lock().unwrap();
    let Some(state) = state.as_ref() else {
        return false;
    };
    state.cancel.store(true, Ordering::Release);
    true
}

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_audio_document_snapshot(audio: *const TimelineAudio) -> *mut c_char {
    let project = unsafe { &*audio }
        .shared
        .reading
        .lock()
        .unwrap()
        .arrangement
        .clone();
    project
        .as_deref()
        .and_then(|project: &Project| serde_json::to_vec(project).ok())
        .and_then(|json| CString::new(json).ok())
        .map_or(ptr::null_mut(), CString::into_raw)
}

#[unsafe(no_mangle)]
extern "C" fn timeline_audio_separation_available() -> bool {
    daw_project::SEPARATION_AVAILABLE
}

#[unsafe(no_mangle)]
extern "C" fn timeline_audio_separation_validation_new() -> *mut daw_project::SeparationProgress {
    Box::into_raw(Box::new(daw_project::SeparationProgress::default()))
}

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_audio_separation_validation_cancel(
    progress: *const daw_project::SeparationProgress,
) {
    unsafe { &*progress }
        .cancel
        .store(true, super::Ordering::Release);
}

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_audio_separation_validation_free(
    progress: *mut daw_project::SeparationProgress,
) {
    drop(unsafe { Box::from_raw(progress) });
}

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_audio_validate_separation_model(
    path: *const c_char,
    coreml: bool,
    progress: *const daw_project::SeparationProgress,
) -> *mut c_char {
    use daw_project::SeparationModelKind as Kind;
    let kind = if coreml { Kind::CoreMl } else { Kind::Cpu };
    let path = unsafe { CStr::from_ptr(path) }.to_string_lossy();
    let result =
        daw_project::validate_separation_model(kind, std::path::Path::new(path.as_ref()), unsafe {
            &*progress
        });
    let reply = match result {
        Ok(info) => {
            json!({ "stems": info.stems.description(), "count": info.stems.names().len(), "bytes": info.file_size_bytes })
        }
        Err(error) => json!({ "error": error.to_string() }),
    };
    super::midi::encode(&reply).map_or(ptr::null_mut(), CString::into_raw)
}

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_audio_export_progress(audio: *const TimelineAudio) -> f64 {
    let shared = &unsafe { &*audio }.shared;
    shared
        .export_progress
        .lock()
        .unwrap()
        .as_ref()
        .map_or(-1.0, |progress| {
            f64::from_bits(progress.load(Ordering::Relaxed))
        })
}

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_audio_separation_progress(audio: *const TimelineAudio) -> f64 {
    let guard = unsafe { &*audio }.shared.separation.lock().unwrap();
    guard.as_ref().map_or(-1.0, |progress| {
        let total = progress.total.load(super::Ordering::Acquire);
        if total == 0 {
            -1.0
        } else {
            (progress.done.load(super::Ordering::Relaxed) as f64 / total as f64).min(1.0)
        }
    })
}

#[unsafe(no_mangle)]
unsafe extern "C" fn timeline_audio_cancel_separation(audio: *const TimelineAudio) {
    if let Some(progress) = unsafe { &*audio }
        .shared
        .separation
        .lock()
        .unwrap()
        .as_ref()
    {
        progress.cancel.store(true, super::Ordering::Release);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cancel_source_collection_before_preflight_reports_cancellation() {
        let snapshot = daw_project::Session::default()
            .source_collection_snapshot(None, 0)
            .unwrap();
        let state = SourceOperation::default();
        state.cancel.store(true, Ordering::Release);
        assert!(matches!(
            collect(snapshot, &state, &AtomicBool::new(false), 0),
            Ok(Completed::CollectionCancelled(warnings)) if warnings.is_empty()
        ));
    }
}
