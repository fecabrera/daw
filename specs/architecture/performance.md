# Prepared rendering and performance

Implemented after the [2026-10-18 audit](../validation/performance-audit-2026-10-18.md). See the [remediation validation](../validation/performance-remediation-2026-10-18.md) for measurements and remaining native checks.

[Saved audio caches and background preparation](background-audio-preparation.md) now extend this baseline. Media preparation has separate editor/playback readiness; DSP seek checkpoints retain their existing exact-history lifecycle.

## Prepared state

`engine::Renderer` prepares the arrangement end, sorted clip ranges, source-buffer bindings, track/effect identity tables, alignment identity tables, and gain/pan/audibility coefficients. Treat its project content as immutable except through the checked [effect transaction](effect-updates.md) path. Compatible effect-only edits prepare and publish targeted controls or chain storage while preserving the renderer. Arrangement and incompatible processing edits publish a new renderer. Changing public project fields directly does not update these caches.

A track range cursor retains both active clips and empty gaps. A discontinuity or range boundary uses binary search. Saved clip order does not determine playback order. Ends remain exclusive. Audio and MIDI use the same range scheduler. Bound audio uses the existing prepared-stretch identity checks, source mapping, repeats, fades, and missing-source silence. Muted sources and effects continue processing when their histories require it.

Offline mixing uses prepared track and Master gains and the same DSP as live playback. `RenderPlan::sample_at` remains exact: effects and MIDI require replay from zero. For multiple ranges, prepare one dedicated renderer at frame zero and use `render_offline_at`. Forward ranges reuse history; backward ranges reset and replay. This does not introduce approximate random access or a persistent disk render cache.

## MIDI restart and idle capacity

Preparation builds sorted note events, per-slot note-on indices, and shared-note prefix metadata. Restart finds the latest note assigned to each slot. It reconstructs gate, envelope, Sampler position, note duration, and release age through the existing unit APIs. Shared Retrigger uses the latest on-event; Legato uses the first on-event in the current or last group. The group's last off-event determines release. This is exact because Envelope note-on resets its contour. No restart replays an arbitrary-length earlier event prefix.

Prepared slots retain stable assignment and maximum release capacity. An idle slot keeps its age counters but bypasses layer/control traversal until a note, applicable shared release, or control retarget requires it. Shared continuous providers still tick once per frame. Layer and oscillator telemetry uses prepared identity indices and still aggregates actual active voices.

## Modulation and inheritance

The [shared modulation contract](../modulation/contract.md) owns source bindings. A `ModulationSourceIndex` describes one publication order and generation. Rebuild it when identities or order change; changing values, ranges, weights, or release ages does not require rebuilding it. Pass the corresponding local/shared indices in `ModulationContext`. Routes cache generation-checked slots, including missing sources. Local sources retain precedence. Slice-only callers remain supported and validate cached hits.

Compatible routes retain ramps by stable route/target identity. Small connection lists use a bounded direct match. Larger lists build a process-randomized hash table in scratch links already stored in the current routes. Collision chains compare full identities. Matching preserves bucket links across swaps and retains incoming summation order. The hash seed is prepared with route construction. Matching has expected linear cost, uses no allocation or destruction, and does not reorder saved routes. Track, effect, delay, layer, and oscillator lookups use prepared identity tables. Destinations with no routes receive neutral inputs directly through the same shared entry point. Their processing and offset smoothers still run, including the decay to neutral after routes are removed. Snapshot reads do not advance DSP. Unused fields remain NaN; meter power and disabled-band color rules remain unchanged.

Limiter caches attack/release coefficients until the effective lookahead or release changes. It retains exact coefficient calculations, modulation, history, fixed bypass latency, and ramps. Other units retain their required bypass processing; no coefficient-rate approximation or SIMD replacement is introduced.

## Output preparation and activation

`output::preparation` has one worker, one latest pending request, and one ready result. Immutable plans use `Arc`; renderer construction and its deep plan copy run on the worker. Superseded work is discarded by generation. A full audio command queue retains the ready renderer for retry. The callback retires old storage through the existing bounded queue; a full retirement queue retains the pending replacement.

Effect controls and compatible chain changes use independent latest-request workers
and a checked transaction against the acknowledged active plan. This allows live
controls on surviving units while structural preparation is pending. New units
and destination storage are prepared off audio; surviving units retain DSP state.
Effect transactions have their own bounded retirement queue, and all old owners
remain in the consumed envelope until control-thread disposal. Timing, graph or
publication-budget incompatibility retains the full preparation path below.
See [targeted effect updates](effect-updates.md) for classification, metadata,
revision, memory, cache and acceptance requirements.

Initial Play, Seek, and Stop prepare transport and latency pre-roll on the worker. The application **Seek mode** defaults to Fast for explicit jumps while playing and when Play prepares a fresh start. Exact uses the existing reconstruction path. Paused and stopped seeks still prepare silent monitoring. A later Play uses the current Seek mode. Stop and renderer rebuilds retain their existing preparation. The application setting persists across restarts. Existing playback continues until a current request is ready. Pause and ordinary resume retain the active pipeline and histories. If preparation is pending, Pause also queues a revision-checked command to stop the current audio on the next callback, without marking the pending plan as applied. The worker still prepares the requested paused position. Stale pause commands cannot stop a later resumed transport. The latest pending seek mode and transport intent survive plan supersession. Activation preserves the 5 ms output transition and original playback-start return position.

For a fast jump, build fresh processing on the worker, set the destination transport, and run only the latency compensation prime. Reset effect and scheduled voice state. Start scheduling at the destination, with note or beat starts on that frame included. Skip earlier note starts and their release history. Normalize out-of-loop destinations to the loop start using the current transport rules. A fresh hosted graph runs its initial alignment prime off the callback. Retain the ordinary live MIDI handoff at activation. Request the startup range from disk readers before publication. Keep the active renderer on a preparation error, timeout, or superseding request. Do not write fast state to the exact-history cache or select it as a timeout fallback for Exact.

Fast Play uses the same destination preparation with indexed reconstruction
for MIDI notes that are still held there. Use the current clip occurrence to
restore the elapsed note age. Prior MIDI releases, earlier beat hits, and
effect history stay cleared. An explicit jump during playback keeps the
next-onset rule.

Fast mode also allows a [single hosted effect insertion](external-plugin-hosting.md#processing-and-state-contracts) to inherit the active renderer without replay when delay compensation remains compatible.

A compatible plan inherits the active state. For an incompatible MIDI edit or latency topology, the callback captures the transport and a monotonic project-sample clock, then returns the replacement for worker preparation. The old renderer keeps playing. The worker reconstructs transport through `TransportCache`, then catches up through the shared `Renderer::next_sample` path. This retains modulation, note scheduling, loop transitions, and latency compensation.

Both desktop apps use the same output admission rules for live edits. Display-only changes to track and clip names or colors, MIDI editor options, and saved panel state adopt the editor model without asking the audio worker to publish a plan. Retain the acknowledged audio base separately. A pending transport or processing revision keeps its original completion condition. Exact checkpoint comparison retains its own media and processing checks.

For stable built-in routing, publish dry mix, send gains and tap targets together. Retain existing delay lines and ramp to the new targets over 5 ms. A live MIDI channel or monitor edit releases only affected live notes. Layer and Main mix controls and unchanged-bank Sampler gain or power update the current voices. Use the ordinary preparation path when ownership, captured feeds, signal routing, or admitted callback work changes.

An edit that changes only velocity in wholly future MIDI clips can patch prepared note onsets in place. The worker checks clip shape, media, notes, and voice slots. The callback checks the current revision, publication, and source input frontier, including latency lookahead, before applying bounded writes. The initial path covers built-in linear playback with no active loop, sends, hosted processors, or sidechain dependencies. A missed frontier uses anchored preparation. Existing voices, effects, and meters retain their state.

Output performance counters distinguish skipped presentation edits, media preparation requests, processor and renderer construction, state transfers, future schedule publication and misses, replay frames, the replay start, donated prefixes, catch-up frames, and request-to-activation timing. These counters describe software preparation. Device and listening measurements use separate checks.

For a loop-only edit in a built-in graph that cannot inherit the active state, the worker reconstructs scheduled notes at the destination and primes latency without replaying the earlier effect history. If the captured playhead lies outside the enabled loop, publish the first frame of the new loop at the next callback boundary. Otherwise, catch up and keep the current playhead. This path requires the same acknowledged graph and prepared media. It leaves explicit Exact seeks and combined arrangement edits on the full history path. Activation uses the existing 5 ms transition and retains the Stop return position.

The worker prepares ahead of the rendered sample clock with an initial 100 ms delivery lead. It checks cancellation at project-buffer intervals and publishes only when at least half that lead remains. The callback activates at the exact prepared project-sample clock, including inside converter input blocks. It retains the 5 ms transition and retires the old renderer through the bounded queue. A late result or full retirement queue leaves old playback running; a missed deadline returns the result for reconstruction from a new active anchor, with delivery lead doubled up to one second. Stale revisions cannot activate. Compatible edits retain the direct inheritance path.

The monotonic clock counts generated project samples independently of seeks, loop wraps, and device conversion. It is published once per callback. Explicit seeks keep their requested position and activate when ready; while both the requested and active transport are playing, the UI displays the active audio position. Pending command intent stays separate so subsequent edits and transport actions retain the requested seek. Background edit preparation does not replace transport intent with a stale captured frame.

Worker pre-roll and catch-up run before effect meters are bound, so preparation cannot publish analysis levels into active meters. Exact history reconstruction still takes time, and a worker that cannot catch up postpones activation while current audio continues. Initial device creation remains synchronous.

Every retry reconciles telemetry and live-control bindings against the candidate's
compiled plan on the worker. Active bindings can predate added tracks or generated
beat rows. Reuse handles for surviving identities, create missing handles, and
remove obsolete bindings before reconstructing the renderer. Renderer construction
returns an error for a missing track meter instead of panicking the preparation
thread. Binding reconciliation never runs in the audio callback.

`engine::TransportCache` retains exact checkpoints before latency priming. Each snapshot owns independent mutable source, envelope, LFO, Macro, route, smoother, filter, delay, and dynamics state; decoded/prepared PCM stays shared. DSP cloning runs only on the worker. `UnitMeter` cloning preserves enable state and detaches publication handles, so snapshots cannot publish into active meters. Cached preparation starts at the closest preceding checkpoint, replays through the existing full renderer, and applies the same latency priming as uncached preparation.

### Idle coverage and exact reuse

The UI starts one device-independent `output::AudioPreparation` worker for a nonempty project. It updates that worker after committed project changes and transfers it to Output on first Play. This retains coverage built before opening an audio device. Once Output exists, its preparation worker continues optional work between requests. Blocking media jobs release idle preparation; it restarts after the job. A failed worker start is retried only after the project revision changes or preparation lifecycle resets; Play can still prepare on demand.

### Seek cache profiles

`engine::CacheProfile` maps to one `CachePolicy`. Engine owns checkpoint sizing/spacing; Output owns the optional-work schedule. All profiles use the same `TransportCache`, renderer, route state, cancellation and priming paths. Profiles are not DSP quality modes.

| Profile | Checkpoint bytes | Maximum entries | Minimum spacing | Quiet time after activity | Work slice / wait | Warm during playback |
| --- | --- | --- | --- | --- | --- | --- |
| Light | 32 MiB | 32 | 1 s | 750 ms | 2 ms / 40 ms | No |
| Balanced (default) | 128 MiB | 64 | 250 ms | 250 ms | 5 ms / 20 ms | Yes |
| Responsive | 256 MiB | 128 | 125 ms | 100 ms | 10 ms / 10 ms | Yes |

`ui::settings::AppSettings.seek_cache` persists the shared enum through existing application storage. Missing profile fields or unknown profile names use Balanced; existing theme/accent/titlebar values survive an unknown profile. This setting does not change project data, history, PCM admission, output-owner limits, device settings or export. Settings changes update the existing idle/output worker without replacing the device or transport. Profile changes use a separate control revision and cannot supersede a required preparation request.

Optional cache construction and checkpoint generation wait until the profile's quiet interval has passed. New plan submissions reset that interval. UI pointer-down state and blocking jobs suppress optional work; release starts a fresh quiet interval. This avoids rebuilding an idle cache for every knob-drag update. Required plan/transport work remains immediate, including while editing, under Light playback gating, or during pressure backoff.

The worker advances an exact cursor through the arrangement in nominal work slices separated by waits from the policy. New requests or control changes interrupt optional work at project-buffer boundaries. Light resumes optional work after playback stops or pauses. The optional scheduler polls playback state at most 100 ms apart when gated. A costly block, renderer construction or checkpoint clone can exceed the work slice; these values are not hard CPU limits or real-time deadlines.

A newly observed callback budget overrun pauses optional work for one second; further overruns extend the pause. This uses existing atomic timing diagnostics and does not interpret the count as a device xrun measurement. It never delays required preparation. No locks, cache construction, DSP cloning or policy traversal are added to the callback.

Completed checkpoints survive cancellation and profile switches. A smaller profile retains an evenly sampled subset in frame order and releases excess owners on the worker. A profile that reduces checkpoint spacing restarts optional coverage to fill gaps, while existing exact snapshots remain usable. Background coverage is useful only for plans whose note/modulation processing requires prefix history; ordinary plans retain the shared direct preparation path.

Checkpoint spacing is the greater of the profile minimum and arrangement duration divided by available slots. Slot selection also reserves four renderer equivalents within the existing 512 MiB preparation allowance for base, warm cursor, active state and candidate. A large renderer can leave zero optional slots. Exact preparation still works without checkpoints. The allowance sizes optional storage; it is not a combined process memory reservation. Profile changes do not discard required DSP history or substitute approximate processing. No cache data is saved to the project.

The output worker reuses a whole cache for the same plan allocation or a
structurally equal plan with the same prepared sample allocations and rates.
Plan comparison ignores the requested playhead, markers and group disclosure.
Note, source, effect, route, tempo and loop edits invalidate whole-plan reuse.
Live/paused and stopped reconstruction use different loop rules and invalidate
each other's checkpoints.

A single Saturator append to a top-level MIDI Instrument Output can borrow
unchanged root state from the acknowledged predecessor's completed live
checkpoint. The preparation worker retains that cache through the append
request. At the playback anchor it takes at most one useful checkpoint and
releases the predecessor cache before building the new cache. The guard requires
the same prepared inputs and root order, resident built-in processing, unchanged
internal delay edges and an empty Master chain. Sends, Returns, sidechains,
unknown units, active live MIDI and recording use ordinary exact preparation.
Light also uses ordinary exact preparation.

The worker replays the edited root from reset and transfers unchanged
subtree state at the checkpoint. It resumes ordinary replay in project order
and fills each changed outgoing root delay with the new graph's exact history.
It waits one further frame after the longest new delay fills before publishing
another checkpoint. It then primes latency and catches up at the existing
project sample clock. Missing, incompatible or over-budget history uses normal
exact preparation. Superseded requests release retained state on the worker.

Exact mode retains the F05 policy. A cold or uncovered Exact seek still needs history work. A worker that cannot outrun playback can leave an incompatible edit pending while old audio continues. `PerformanceSnapshot` records completed request-to-activation durations in logarithmic microsecond buckets and an exact maximum, including worker and delivery time. It also reports warm coverage and frames replayed by the last cached preparation. Cancelled and uncompleted requests are excluded from duration samples. Native end-to-end percentiles under load remain a separate measurement task.

The direct engine `seek`, `play`, and incompatible `inherit` APIs remain synchronous for offline/control-thread callers. Native output uses prepared transport activation and does not call those expensive paths. MIDI loop reconstruction uses the prepared note indices. Device creation still runs in the native Play path; its duration needs a device-specific check.

### Parallel track preparation

TransportCache uses a persistent worker pool for eligible exact-history reconstruction and idle coverage. The cache coordinator dispatches owned track states through bounded channels with one pending batch and space for one completed batch per worker. Mutable DSP moves to the job and returns. PCM stays shared. Each track processes its frames sequentially. Instrument-wide providers, voice/layer processing and Output remain ordered inside that track. Instrument providers stay within their instrument. Audio sidechains can connect tracks, groups and Returns. Projects with sidechains use serial combined-graph replay. See the [sidechain timing contract](../modulation/audio-sidechain-plan.md).

`track_processing::TrackProcessor` is the common source → typed modulation/instrument → track effects → alignment stage for callback playback, offline rendering and cache jobs. Master processing uses the common `Renderer::sample_master` stage. Parallel preparation does not add a separate DSP implementation. The callback never owns the pool, sends jobs, acquires these channel locks, joins threads or waits for preparation. Returned Renderer values carry ordinary DSP state only.

Rendered audio can use parallel preparation in a graph without Return buses or
active audio sidechains. It retains its baked clip boundary handling. A graph
with both rendered audio and a Return uses serial replay so captured Return
feeds follow the shared routing path.

Each dispatch covers up to the greater of 2,048 frames and the project buffer size, split at checkpoint boundaries. Workers return post-gain samples in reusable track buffers. The coordinator sums these buffers in the original project track order, preserving every floating-point addition, then advances the serial Master chain. Only a complete track-and-Master boundary can become a checkpoint. Job assignment uses prior per-track elapsed times to distribute work; this does not change signal order.

Cancellation is polled while waiting for results (1 ms timeout) and at project-buffer boundaries during Master processing. Workers observe an atomic cancellation flag at their own project-buffer boundaries. Cancelled jobs return ownership, but their partial cursor is discarded; later work restores a complete checkpoint. If a worker fails or its channel disconnects, preparation releases the pool and reconstructs the requested result through the serial reference path. No partial renderer can activate. A single costly DSP block can still exceed a nominal slice.

Automatic selection requires at least two nontrivial tracks (source or effect work), at least two available execution slots, and a replay range of at least 512 frames. A new automatic pool can use three workers for a prefix with at least one project second left, four nontrivial tracks and six available execution slots. That path requires resident sources, built-in units and an independent track graph with no sends, Returns or active audio sidechains. It can fall back to two workers and then serial processing when a thread or memory reservation fails. Shorter eligible prefixes and optional coverage can use two workers. Light, single-track or cheap-only workloads, short tails, unavailable threads and insufficient working allowance use serial preparation. `PreparationMode::Serial` supplies the reference path. `Parallel` and `ParallelWithWidth` request a bounded width of up to four workers for tests, subject to the thread and memory admission rules. Profile switches retain exact checkpoints. Choosing Light releases an automatic pool on the preparation thread.

The Output preparation worker can also reuse the pool for live catch-up. Catch-up
uses two workers for detached, playing renderers with resident sources and an
independent graph. Live input, hosted units, sends, Returns and active audio
sidechains use the scalar path. The workers return raw and aligned samples for
the coordinator to apply live gain, bus and Master processing, and output fade
in the normal sample order. Scalar samples own audible and latency-adjusted
loop wraps, incomplete tiles and unsupported streaming states. A failed tile
restarts at the same anchor from complete history and uses the scalar path.
The worker advances the activation clock only after a complete tile.

The pool preflights an estimated maximum of 64 MiB for track buffers, clip/scheduler metadata, channel allowance and one reserved 512 KiB stack per worker. That estimate also reduces the existing 512 MiB preparation working allowance before checkpoint slots are chosen. It is reported separately as parallel preparation memory. Workers take ownership of track DSP for a batch. They share PCM and allocate no full renderer clone per helper. OS/allocator overhead and transient process RSS remain outside this estimate. Source and processor ownership retire outside the callback.

Release comparisons and limits are recorded in [parallel cache validation](../validation/parallel-cache-preparation-2026-10-19.md). Benefits depend on track balance and serial Master cost; two workers do not promise twice the speed or a bounded native seek delay.

### Cold seek cost

Release builds use ThinLTO and one code-generation unit to optimize calls across the shared DSP crates. Debug builds keep their existing profile. This increases release compilation/link work; it does not enable fast math or change processing precision.

Saturator uses mirrored FIR history rings to remove per-tap wrapping while keeping coefficient order, arithmetic order, oversampling, latency, and reset behavior. EQ caches parameter conversion and filter configuration while base values and smoothed modulation offsets remain unchanged. It still advances ramps and modulation smoothing and processes every filter and meter each sample. Changed values and reset invalidate the configuration cache. Neither optimization substitutes approximate history or changes note-edit scheduling.

These changes reduce full reconstruction cost, including the first uncached seek. Delay still scales with the requested history and project complexity; they do not make every cold seek immediate. Idle coverage and strict plan reuse reduce repeated reconstruction work without changing the exact processing reference.

## UI work

Waveform painting returns before peak lookup when the clipped body is empty. Timeline skips offscreen fixed-height track controls with the shared row placeholder, preserving panel/lane bounds for scrolling and drops. Visible rows retain owned editing snapshots; active drags, marquee selection, name editing, and keyboard editing keep normal row construction. This preserves captured interactions instead of virtualizing their controls away.

Playback, pending output preparation, jobs and pending file previews keep their refresh cadence. A 250 ms grace period covers final transitions. Output worker completion wakes the root UI. Input events and interaction repaint requests retain their normal behavior.

MIDI results, plug-in request enqueue and scan completion wake the root after publication. Actions from native Settings that queue root work wake it explicitly, including scan start and cancellation. With no work and closed output, MIDI and the empty plug-in host have no recurring frame request. Use a 16 ms deadline while live meter producers, capture, output publication, control retries or native plug-in instances need service. An open, settled output without these producers uses a 100 ms deadline for callback-only status and retirement. Schedule dirty recovery snapshots at the existing 30-second deadline. On GTK, a worker signals the main context and the owning thread arms the earliest retained repaint deadline. Apply window and caption updates outside the GL snapshot.

In egui, bind each output, media worker, and MIDI inbox to the root when it is
installed. The first root frame binds workers that already exist, then drains
retained results. On installation after that first frame, wake the root to
consume any results that arrived during startup. Keep the existing deadlines
for callback-only status, live work, and pending jobs.

A fine disk waveform requests another paint while a visible preview sample is
pending. The paint uses cached peaks until detail is ready. Resident detail and
unavailable reads need no waveform deadline. The analyzer refreshes while an
attached Loudness Meter has visible telemetry. A clipped workspace meter rail
needs no release frames. The shared Bounce report keeps its deadline until
cleanup ends, then leaves the terminal error visible without requesting frames.

On macOS and iPad, the workspace view supplies the meter row IDs when the
displayed topology changes. The playback task samples those IDs and continues
to drain command results at its existing cadence. The recording presentation
clears observed values once after the take ends. The Sidechain marker settles
independently of changes to the formatted peak readouts.

The stopped scalar MIDI mix can omit unity-gain zero contributions from voices that took the existing idle return. During arrangement playback, the mixer applies the same shortcut to idle live MIDI slots. Keep all 64 prepared live slots per MIDI track and run each voice's age, release ownership and idle-state updates before deciding whether to skip accumulation. A sleeping live slot with no held frames can reuse its cleared layer state. Clear the layers on the first idle transition and on reset. Active voices retain their mix order. Layer and Output processing, sends, effects and Master continue through the normal graph.

Project edits use one staged clone through `Project::edited`. Final validation builds one asset-ID lookup and validates the complete proposed transaction before publication.

## Media admission and cancellation

Decoded/prepared PCM, peaks, and known temporary buffers share a 2 GiB preparation budget. A weak-owner registry counts retained buffers, including those held by retired renderers, without keeping them alive. Reservations include current owners and concurrent jobs. Arithmetic is checked and final PCM reservation is fallible. Sampler region selection, decoding, rate conversion, and stretch adapters participate. A failed or cancelled staged operation leaves the current session intact.

This is not an operating-system memory cap. Native encoder/stretch allocations, DSP state, UI/GPU resources, allocator overhead, and unrelated process memory are outside the PCM registry. FFT setup has a conservative rational-rate scratch estimate; pathological input rates are rejected before converter construction. The Integrated stretch engine retains its own resource checks. Its adapter always reserves the portable working-memory estimate, including zero pitch. Account for copied interleaved input plus the larger of engine processing storage and simultaneous interleaved/stereo output conversion, subtracting final PCM already covered by the shared reservation. Local admission tests include concurrent reservations and exact available-budget boundaries without allocating the represented PCM.

Decoded audio uses verified SHA-256 source content in addition to canonical path, processing rate, file length, and modification time. Same-length replacements with restored timestamps invalidate reuse. Independent assets retain independent IDs while sharing immutable PCM/peaks. A source changed during preparation is rejected. The application also enables the versioned persistent PCM/peak cache described in [background preparation](background-audio-preparation.md); this is complete-buffer reuse, not disk-backed streaming.

Disposable memory entries have a 128 MiB retention limit and yield before required media admission fails. Saved files have a 4 GiB cleanup target, with oldest-written entries removed first after successful writes. Concurrent temporary writes and files that cannot be deleted can exceed that target. Prepared transform work uses two shared execution slots across cached clip/Sampler preparation, export and audition. Independent Sampler pitches use at most two workers with serial fallback. Optional DSP seek warming is suppressed while required media work runs. Speculative neighboring-pitch warming is not enabled.

File previews use two workers and at most 64 waiting requests. Dropping a hover cancels its work; only its owner can consume the result. A full queue reports a retryable error. Decode, resampling, and peak generation check cancellation between bounded work chunks. Offline conversion reuses planar input/output buffers and writes only the exact delay-compensated output range.

## Diagnostics and acceptance

`output::Status::performance.snapshot()` exposes cumulative callback count, log2 duration buckets, maximum callback and command-processing durations, maximum ready-result wait, nominal device-period overruns, and device failures. Callback code only reads the clock and writes preallocated atomics. It does not format or log diagnostics. A snapshot can span concurrent publications; it is diagnostic telemetry, not a transaction.

The overrun budget uses actual callback frame count and device rate. An overrun is not a measured hardware xrun. Ready-result wait excludes renderer construction. Device failure counts reflect CPAL error callbacks; a backend that does not report an xrun cannot supply an xrun count.

Run `tools/performance_audit.py --compare <baseline.json>` for serial release comparisons. An optional `--max-regression <ratio>` gate is intended for controlled hardware; normal functional CI remains independent of timing noise. Results record the source-tree, harness, runner, and lockfile hashes. Native callback/presentation, queue bursts, physical device failure, idle power, and parallel-job resident memory still require controlled hardware runs. Do not claim those results from headless tests.

## Estimated memory policy

Accounting stays on the control/worker threads. `unit-core::memory` supplies capacity-based container/settings estimates; Core accounts for project models; portable units report owned heap storage; Engine separates model, schedules, DSP and shared audio. `EffectUnit::heap_bytes` defaults to zero for inline-only processors. Units with dynamic storage must override it. New model/processor storage must extend its owner's estimate. Hash/tree containers include spare-storage allowances. These are estimates, not allocator or resident-set measurements.

| Owner | Policy | Release/failure behavior |
| --- | --- | --- |
| Shared PCM, disk read-ahead, peaks and known media scratch | Existing 2 GiB `AudioReservation` admission | Shared allocations count once; cancellation/final owner release returns reservations |
| Transport checkpoints | Profile limits: 32–128 entries and estimated 32–256 MiB; working-state allowance described above | Old entries evict first; zero slots disables optional coverage; worker shutdown releases base/cursor/checkpoints |
| Output renderers | Estimated 512 MiB across active, candidate, queued and retired `PreparedRenderer` owners | Atomic leases follow owners until retirement. Failed admission releases the candidate/cache and reports an error; current playback continues |
| Undo/redo | 100 undo entries and estimated 128 MiB of retained models plus audio exclusive to history | Remove oldest undo entries, then farthest redo states if required, without a UI notice. Current/pending/saved states remain intact |

Large sources use [disk-backed audio](disk-backed-audio.md). Private spool bytes are disk storage; bounded read-ahead and peak storage still use shared media admission. Renderer checkpoints share immutable offline pages; live requests belong to each published renderer.

Before a blocking job starts, UI releases device-independent idle preparation. If shared audio usage is within 256 MiB of its limit, it also releases optional undo/redo states. This is a pressure trigger, not a guaranteed 256 MiB reservation: essential/current/audio-output owners can still retain samples. History stores per-snapshot model estimates and refreshes deduplicated audio totals on edits, not every paint. See [history policy](../editing/undo-redo.md).

The Details action beside the processing-rate/buffer status opens a read-only report under the [tooltip contract](../views/tooltips.md). Its concise hover shows estimated shared audio usage. The report retains live session metadata, history metadata and exclusive audio, shared media/scratch, base renderer model/schedule/DSP, checkpoints, warm cursor, parallel preparation storage, and output renderer owners. History-exclusive audio is a subset of shared media, so do not add both categories when estimating a total. Values are independent snapshots, not a transactional memory census.

The output lease is acquired after constructing the candidate; it bounds retained estimated renderer state, not transient construction peaks. Meter handles, allocator fragmentation, native-library storage, GPU allocations, job/save/clipboard metadata and current project growth are not all covered by these budgets. Essential base/current state can exceed optional budgets. No strict process RSS or track-count limit is claimed. Callback publication, timing counters and lease retirement use atomics; accounting traversals, snapshot cloning and final buffer destruction stay outside the callback.
