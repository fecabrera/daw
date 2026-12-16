# Stem separation

## Accepted behavior

The Clip menu and the clip context menu show **Separate stems**.
Require Timeline and an audio clip; retain a disabled item for other clip kinds or views. The menu-bar action uses the primary selected clip. The context action uses the clicked clip, independently of a multi-clip selection. Require at least one validated local model supported by the platform; saved and unsaved projects are supported. The menu and action share one readiness guard without a save-folder prerequisite. Do not bundle, fetch, or redistribute weights. Store machine-local model paths in application Settings, outside the project manifest.

The arranged clip is the input: resolve the shared prepared buffer for the saved stretch engine/revision and transpose, then map trim and repeat coordinates through `Clip::source_frame`. Apply the shared loop-seam fade. Exclude outer fades from the input because normal stem playback supplies them. Do not bake clip gain, track/group/Master mix settings, effects, or modulation. Copy clip gain and the complete saved `ClipFades` to every resulting stem before staged validation. Preserve fade lengths, curve control points and crossfade flags. Ordinary fades apply once through normal playback/export, with the shared effective-duration clamp. New stem tracks have no original adjacent clips: saved crossfade flags are dormant and use the shared automatic boundary fallback until an eligible neighbor exists. Do not synthesize a transition to the original track.

Publish a new processing group and four or six ordinary audio tracks at the end of the track list. The successful model determines the count: Drums/Bass/Other/Vocals, with Guitar/Piano appended for six stems. Start each stem at the original clip start and retain its exact project-frame duration. Retain the original clip's ID and all settings; set only its saved `muted` field. Use one history publication. Generated tracks use normal track mix defaults and shared group processing.

## Stages and ownership

| Stage | Owner | Contract |
| --- | --- | --- |
| Menu and configuration | `daw-ui` | Existing file-action/job/dialog guards; local ONNX pickers; worker validation before acceptance; no inference in painting |
| Snapshot and scheduling | Existing UI `run_job` | Clone Session through shared immutable audio owners; one offline job; keep playback/session on failure |
| Input preparation | `daw-project` | Shared clip-buffer lookup and frame mapping; shared loop fade; cancellable shared resampling to stereo 44.1 kHz |
| Model and separation | `daw-separation` | Pinned Charon revision; private backend types; stream source and output callbacks; finite stereo PCM |
| Encoding | Shared `daw-media::WavEncoder` | Float32 WAV; four or six fixed safe names; ordered blocks; validate exact model-rate output length |
| Project-rate preparation | `daw-project` + media | Decode/resample through shared media code; require the exact ceiling-rounded model-to-project frame count, then trim only the known round-trip surplus to the original duration; encode project-rate Float32 and prepare peaks |
| Import and transaction | `Session::import_decoded`, core edits | New stable IDs, one new track per stem; `GroupTracks` and `SetClipMuted`; validate before publication |
| Publication | UI worker polling | Recheck cancellation, retain current navigation, replace session once and call shared history/render synchronization |
| Status | Shared `job_report` | Same dialog, progress, diagnostics, and completion rules as export; cancel requests an atomic flag |

The separation crate has no UI/device dependency. Dependencies flow project → separation → media. Decoding, model construction, inference, WAV I/O, peaks, and resampling stay on the existing worker. Nothing is added to the audio callback.

Charon runs windows in its existing serial stream pipeline. The adapter retains only one output block per write, not complete model-rate output arrays for every stem. The arranged input and resampled input still need memory; imported project-rate buffers and peaks use the normal shared media path. Large prepared project-rate stems use the shared [disk-backed PCM policy](../architecture/disk-backed-audio.md). Arranged model input and native inference retain their memory limits; there is no fixed total job-memory guarantee.

## Model selection and validation

Retain one CPU model picker, one CoreML model picker, and one separation action. Do not add stem-count slots, actions, or a count setting. Setting a CPU or CoreML path schedules validation through the existing UI worker. Use only that model's explicit provider and preset; do not fall back to a different model during validation. Load the model and run a deterministic, finite, nonzero stereo probe at 44.1 kHz through the production streaming adapter. Charon pads the short input to its model window. Accept the four-stem or six-stem identity list in order, two channels, the model rate, finite output and the exact probe-frame count. Discard output without creating stem files. Exports can have symbolic output dimensions, so validation tries Charon’s four-stem contract, then its six-stem contract if the first fails. Check cancellation between attempts; never parse filenames or error text to determine the count. Return an error if neither complete output contract passes. CoreML validation can create compiled data in the existing user cache.

Do not accept or persist a candidate until validation succeeds. Retain a different previous validated path on failed replacement, and retain the previous path on cancellation. A failed recheck of the currently accepted path clears it, because the file can change in place. Keep validation state only in memory and revalidate saved paths each application start; reject a saved path if that check fails. Ignore a worker result superseded by a settings replacement. Cancellation keeps the receiver until acknowledgement and cannot accept a late success. Model settings and validation do not edit the project or its history.

Successful validation returns `ModelInfo` with the probed `StemSet` and selected file’s byte length. Read file metadata on the worker, check cancellation, and publish the path and information together. Cache details per `ModelKind` in UI validation state; do not persist them in Settings or the project. Retain previous details during a candidate check and on a rejected/cancelled replacement. Clear them with the path, on failed validation of the accepted file, or when a settings replacement invalidates that path. Superseded workers cannot publish old details.

On macOS, an approved quit or update restart cancels model validation and
waits for its worker to return before terminating the app. Shutdown prevents
the launch recheck from starting a second model. This lets ONNX Runtime
finish any active native call before its process-wide resources are released.

Below each validated model selector, use Small secondary text for the stem count, stereo/44.1 kHz format, and decimal-MB file size, followed by the stem names. Align both lines with the selector’s value column and allow wrapping. Do not read model files, load a backend, or infer while painting. Stem names and audio format come from the validated HTDemucs contract; they are not assumed to be standard ONNX metadata. Optional ONNX descriptions, authors and licenses may be absent and are not invented. Native load and inference remain uninterruptible.

Either validated model enables separation, subject to the existing job/dialog guards. Apple Silicon macOS supports CoreML-only, CPU-only, or both; Windows/Linux support CPU. Intel macOS remains unsupported. Clearing one model retains the other. Both validated paths prefer CoreML, with the separate CPU model as optional fallback.

## Backends

Retain Charon revision `bc045cd80f009ea863772c5afef15928101df66f` (0.1.2 source version) and the lockfile. Cargo overrides that Git source with `vendor/charon-audio`; its [patch record](../../vendor/charon-audio/DAW-PATCH.md) identifies the source and the provider-policy compatibility change. Reset ort’s automatic device policy before registering explicit CPU/CoreML providers, so a CPU-only model cannot silently select CoreML. Keep Charon’s processing and low-memory presets unchanged. Set the preset’s public `model.sources` for each attempted contract; Charon validates the actual output tensor against that count. The waveform contract is `mix` [1, 2, 343980] → `stems` [1, S, 2, 343980] at 44.1 kHz, where S is 4 or 6. Six-stem order follows the [HTDemucs six-stem ONNX reference](https://huggingface.co/adowu/htdemucs-6s-onnx/blob/main/infer.py). Default features are disabled; enable the ONNX backend on supported targets and CoreML only on Apple Silicon macOS. Intel macOS builds omit Charon, ort and their native runtime; shared model/progress types remain available, while the project API returns an unsupported-target error before preparation. Settings and the clip menu use shared target availability to disable separation controls with an explanation. Desktop and CLI builds remain available. The default HTDemucs CPU preset uses its in-graph model and low-memory configuration. The optional macOS preset uses the split-transform ONNX model with CoreML CPUAndGPU compute units. CoreML is an execution provider, not a promise that every operation runs on a GPU. ONNX Runtime can assign unsupported nodes to CPU.

Pin the workspace `ort-sys` patch to upstream revision `f2a5f73c9dd9ff3682303481cc792bf4669e3e94`. It retains the `2.0.0-rc.13` binding version used by Charon, while selecting checksum-pinned ONNX Runtime 1.31.0 artifacts containing the model-loading bounds check from upstream [#32609](https://github.com/microsoft/onnxruntime/pull/32609). Runtime 1.30.0 still lacks that check. Keep runtime notices aligned with 1.31.0. A synthetic malformed Loop test runs in a separate process, checks the linked runtime version, and requires the specific clean-rejection error.

On Apple Silicon macOS, the separation crate's build script resolves Apple Clang's compiler runtime through `xcrun` and links `libclang_rt.osx.a`. Static CoreML objects use its platform-availability helper; Rust's native link does not add that library automatically. Keep this prerequisite in the backend crate so desktop, CLI, and tests share it, including thin-LTO release links. Intel macOS and other targets skip this step.

Try CoreML first when its validated path is present, without requiring a CPU path. On a CoreML load, inference, or output-validation error, discard its writers and retry using the separate validated CPU model and fresh files only if that model is selected. Without a CPU fallback, report the CoreML failure and retain the project. Retain a warning. Detect the output count from the model that succeeds, including a CPU fallback whose count differs from CoreML. Before each contract/provider attempt, remove only the six fixed output names in the job’s newly reserved directory. This prevents extra files from a failed six-stem attempt surviving a four-stem fallback. Never remove other files. Do not retry a cancellation. Pass the successful `StemSet` and warnings from the separation adapter to the project importer and status report. Both paths validate stem identities/order, channel count, rate, finite samples, and exact model-rate duration. Whole-process termination or native out-of-memory abort cannot be recovered in-process.

Compiled CoreML data lives under the user cache directory's `DAW/Charon/CoreML/ort-1.31` subtree, keyed by Charon's model-content hash. It is separate from project stems, model locations, and seek caches. Models are loaded per job; a resident model service is not implemented. Cold load can dominate elapsed time. See the [CPU evaluation](stem-separation-evaluation.md) and [CoreML evaluation](stem-separation-coreml-evaluation.md); their timing evidence is not a feature-level latency guarantee.

The shared report uses the platform-neutral loading message “Preparing audio and loading model…”. Do not mention CoreML compilation in this message because Windows, Linux, and CPU-only macOS jobs do not use CoreML. The shared report progress bar fills the available dialog content width. Retain the dialog's existing left and right padding for separation and export reports.

## Files, failure, and persistence

Reserve a portable `stems/<clip name>/` directory with `create_dir`, adding a numeric suffix on collision. Bound the final basename to 255 UTF-8 bytes, including the suffix; truncate only at character boundaries. Save copies use exclusive UUID group reservations under `stems/` through the shared source-save backend; existing in-project groups retain their layout. Never overwrite a pre-existing output directory or source file. Only the job's reserved directory can be removed on failure. An unpublished `PreparedSeparation` owns that directory and removes it on drop, including when the worker receiver disappears. Successful UI publication transfers file ownership to the session. Undo retains those files for Redo; no orphan-file cleaner is introduced. History restoration retargets generated sources by stable asset ID to the latest saved stem locations, so Save As followed by Undo/Redo retains the copied files.

Save workers capture `Session::save_snapshot(history)` and return `SavedSession`. First Save and Save As copy generated sources retained only by current/pending/Undo/Redo owners, even when absent from the written current manifest. Apply the transient source receipt before recording a real name change. Matching uses stable asset ID, original provenance/storage/path and prepared-audio identity. A later save without those assets retains their copied locations in history. Recalculate history memory without evicting/reordering entries during path publication; ordinary edit and preparation-pressure boundaries retain their limits. Failed saves do not retarget history. See [source bundling Stage 3](../projects/source-bundling-stage3.md).

Ordinary Save merges only matching source locations and marks its exact written checkpoint saved. Blocking Save As also accepts its project name. Preserve newer edits, pending gestures, live transport, selections, prepared audio and save/navigation revision guards. Do not replace the live session, request DSP preparation or record relocation as an edit. Report save warnings through existing notices. Regression coverage includes first Save and same-name Save As with separation undone, Redo, ordinary Save during newer edits and a seek, Undo/Redo after removing originals/old folders, stable directories on repeated Save, and temporary-owner release.

Unsaved separation reserves a fresh UUID-named directory under the system temporary directory with exclusive `create_dir`, then reuses the normal `stems/<clip name>/` reservation and preparation pipeline. Temporary generated sources use absolute paths and leave `Session.folder` unset. Private shared directory owners travel with session, worker and history clones; unpublished preparation still owns its job directory. Release only directories created by this process, once the last referencing owner is dropped. History snapshots prune unreferenced owners, and save completion prunes them only after successful manifest publication or shared history retargeting. Protected history-only assets are copied before publication; their temporary owners release only after all retained references move. Include temporary-owner metadata in bounded history accounting. Failure or cancellation removes only the new job storage; failed first Save retains the live temporary sources. Closing/discarding the session and its history releases temporary storage. No crash-recovery or stale-directory sweep is introduced.

The status dialog replaces Destination with a three-line output description immediately below status and progress. Capture the project processing rate and validated primary stem contract at job start. The first line is `Charon · HTDemucs · N stems`; the second lists the stem names; the third is `WAV · IEEE float 32-bit · Stereo · R kHz`, with the captured project rate. Do not add group/track counts, section headings or an alternate fallback row. On success, use the actual successful model's stem set. The status bar and dialog call the same phase-text helper for preparing audio/loading, separating audio, preparing stem tracks, and cancellation. Existing warning/error sections remain available, including CPU fallback warnings. Output format metadata is not a quality score. Export and collection reports retain their destination sections.

Large source and stem PCM follows [disk-backed audio](../architecture/disk-backed-audio.md). Normalize stems in bounded frame blocks, preserve exact model/project frame validation, and release the arranged input before importing outputs. Never clone full decoded stems to normalize their lengths. All output owners remain unpublished until every stem and the project edit succeed.

Generated assets use `Source.kind = "generated"` and project-relative paths in saved manifests. Core validation accepts them under the normal audio-source contract. First Save and Save As copy generated assets into reserved directories in the destination project's `stems` tree before publishing the manifest; failed saves remove only newly reserved copies. External recordings remain referenced through existing save behavior. Existing files are never replaced by generated copies. Missing generated sources fail Save As without replacing the manifest.

Shared file publication rejects an existing non-file destination before replacement on every platform. A directory at `project.json` and its contents must remain in place. Failed first Save retains the unsaved session and temporary stems, removes staged stem copies and temporary manifest files, and permits a later successful save.

If `Session::save_new` fails, remove its empty `assets` and `stems` roots before removing the exclusively created project folder. Use non-recursive directory removal so unrelated contents are retained. A generated-copy failure after partial staging must leave the session, original project and sources unchanged and permit the same project name after the missing source is restored.

`Clip.muted` defaults to false for legacy manifests. `SetClipMuted` is a core transaction, undoable and shared by the context-menu Enable/Disable action. Audio random-access and scheduled rendering skip disabled clips. MIDI scheduling excludes them from events and LFO note history. Mute enters source/history fingerprints so renderer/cache inheritance cannot retain stale active schedules. Split pieces preserve the flag. Disabled clips reuse the disabled-unit design: the shared unit header fill and secondary text color for names, waveforms, and MIDI notes. Body and channel fills retain the neutral panel color at 50% opacity so the existing grid remains visible beneath disabled clips in the Timeline arrangement and audio editor pane. Keep the header opaque and the selection outline unchanged. This neutral palette replaces inherited or overridden clip colors while disabled; it does not reduce the whole painter opacity.

Cancellation checks input preparation, resampling, streaming reads/writes, model-window callbacks, post-inference preparation, and UI publication. Both post-inference reads use the shared cancellable decoder through packet decoding, resampling, and peak construction. Their preparation helper validates the exact expected model-to-project frame count with shared `media::resampled_frames` ceiling arithmetic, then normalizes to the original duration. Do not use a fixed project-frame tolerance; one model-rate frame can span more than two project frames. Model construction and a native inference call are not interruptible. Both the status-bar and report Cancel buttons set the same atomic flag and retain the job receiver until worker acknowledgement. Cancel leaves the report visible until the worker acknowledges it; failed/cancelled reports require Close. The shared UI modal guards block edits and project replacement while the job/report owns the operation.

## Licenses and validation

Models are user-provided. No rights to distribute pretrained weights are assumed. Keep Charon, ONNX Runtime, and new Rust dependency notices in `crates/separation/assets/licenses`; all three platform packaging paths include them. The runtime binaries are build dependencies, distinct from model weights.

Automated regressions use a deterministic injected separation function to test arrangement/import ownership without requiring models. An ignored opt-in project test exercises real local models and WAV input with `DAW_STEM_CPU_MODEL`, optional `DAW_STEM_COREML_MODEL`, `DAW_STEM_INPUT`, and `DAW_STEM_COUNT` (the expected count for this test, default 4; it does not select a runtime contract). It validates, separates, imports, saves, and reopens the project. The weight-free six-stem identity fixture is regenerated by its adjacent Python script under `crates/separation/tests/fixtures` without third-party packages. Never commit weights or test recordings. Executed checks belong in the [validation record](../validation/README.md).

The [native dependency audit](stem-native-dependencies.md) records the exact selected archives, source-derived component inventory, current advisory dispositions, compiler-runtime terms and per-platform packaging requirements. Its ONNX 1.22.0 advisory is a pending remediation item; runtime 1.31.0 alone does not make every transitive component current.

## Native runtime preparation in CI

ARM macOS workers run `tools/prepare_macos_ort.py` before Cargo builds. The helper
downloads the pinned CoreML distribution to a file with bounded curl retries,
verifies its SHA-256 digest, and extracts raw LZMA2/tar into a temporary directory.
It rejects paths outside the destination, links and non-file entries. Only a
complete extraction containing `libonnxruntime.a` is renamed into ort-sys's
checksum-addressed cache. Failures remove temporary files and fail setup. Existing
complete cache entries are reused. The URL and digest match ort-sys revision
`f2a5f73c9dd9ff3682303481cc792bf4669e3e94`; the dependency-pin test requires review
when that revision changes. Cargo retains upstream linking and archive selection.
This avoids decompression directly over the HTTP reader, which failed with
`EINVAL` during the 2026-11-05 macOS package build.

## SwiftUI macOS settings and publication

Use the shared Apple silicon backend and model validator. Validate each
chosen ONNX model on a worker, and retain a previously valid selection
when a replacement fails or is cancelled. Revalidate stored machine-local
paths at startup. Show the detected stem set, format, and file size for
each valid model. Run CoreML first when both models are configured.

The native clip command accepts a single audio clip. Share the backend's
window progress and cancellation with the status sheet. Show preparation,
separation, stem-track preparation, and cancellation. Report the project
sample rate, stereo Float32 WAV format, actual stem names, and any warnings.
Center the preparation spinner and its label in the sheet. Close the
native and egui reports after a successful job without warnings. Keep
warnings, errors, and cancellations visible until the user closes the
report. Selecting CPU directly is a normal result. Warn when CoreML
fails and CPU fallback succeeds. Publish the generated group, disabled
original clip, source peaks, and history together. Refresh the native
Timeline tracks from that publication. Drop unpublished output on
cancellation, failure, or a stale project snapshot.
