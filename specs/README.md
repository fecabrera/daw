# Implementation specifications

This tree contains implementation requirements, architecture, data formats, acceptance criteria, and engineering validation history. User instructions belong in the [user guide](../docs/README.md). Follow the audience and folder rules in [documentation and dependency license instructions](../docs/development/repository-instructions/documentation-and-dependency-licenses.md).

- [Audio analysis](audio/analysis.md): reusable energy/spectral transient detection.

## Architecture and baseline

- [Native iPad editor](architecture/mvp-scope.md#native-ipad-editor)

- [App version and release identity](architecture/app-version.md).

- [External plugin hosting](architecture/external-plugin-hosting.md): active VST3 and CLAP hosting, scanner and runtime ownership, and [open acceptance gates](acceptance/external-plugin-hosting.md).

- [Windows/Linux desktop packaging](architecture/windows-linux-packaging.md): local working-tree ZIPs and distribution source packages.
- [Desktop updates](architecture/desktop-updates.md): release selection, verification, and installation for each package.
- [macOS application packaging](architecture/macos-packaging.md): local working-tree bundles and distribution source packages.
- [Desktop application icons](architecture/app-icons.md): platform artwork, exports and launcher integration.
- [Linux GTK window host](architecture/linux-gtk-titlebar.md): default Linux launcher, actual window controls, preferences migration and validation.

- [MVP scope and architecture](architecture/mvp-scope.md).
- [Basic production workflows roadmap](architecture/production-workflows-roadmap.md): implemented capture, hosting and other workflows, planned monitoring and automation, and native acceptance.
- [Iteration 1 implementation specification](architecture/iteration-1.md).
- [Modular audio units](architecture/modular-audio-units.md).
- [Plugin development tools](architecture/plugin-development-tools.md): Drive contract, validator, feasibility, and native-editor commands.
- [Native AUv2 exports](architecture/auv2-plugin-builds.md): local bindings, all products, Cocoa editors and packaging; [acceptance gates](acceptance/auv2-plugin-builds.md).
- [Separate CLAP/VST3 unit builds](architecture/unit-plugin-builds.md): implementation plan for built-in units with independent plugin exports, starting with Drive and its shared two-strip editor.
- [Drive plugin Phase 0](architecture/drive-plugin-phase0.md): reproducible local probes, narrow-adapter decision, native editor feasibility, baseline/tail policy, and remaining platform/host gates.
- [Drive plugin Phase 1](architecture/drive-plugin-phase1.md): frozen identity, checked manifest/panel bindings, shared parameter mappings, and bounded state compatibility.
- [Drive plugin Phase 2](architecture/drive-plugin-phase2.md): headless CLAP processor, bounded active recall, loaded-binary parity/allocation/CPU evidence, and retained validator rate-policy failure.
- [Drive plugin Phase 3](architecture/drive-plugin-phase3.md): separate VST3 component/controller, normalized linear automation queues, common state publication, SDK validation and remaining release gates.
- [Drive plugin Phase 4: shared editor](architecture/drive-plugin-phase4.md).
- [Saturator and Bitcrusher plugin builds](architecture/saturator-bitcrusher-plugin-builds.md).
- [Drive v2 plugin builds](architecture/drive-v2-plugin-builds.md): separate CLAP/VST3 products, shared three-strip editor, state contract and local validation.
- [Disk-backed audio](architecture/disk-backed-audio.md): bounded source preparation, callback read-ahead, offline reads, ownership and failure behavior.
- [Prepared rendering and performance](architecture/performance.md).
- [Targeted effect updates](architecture/effect-updates.md): asynchronous controls and chain transactions, compatible DSP state, revision checks and full reconstruction fallback.
- [Saved audio caches and background preparation](architecture/background-audio-preparation.md): staged plan for persistent media caches, early editor loading, nonblocking MIDI edits, and bounded background work.
- [Stem-separation native dependency audit](audio/stem-native-dependencies.md): pinned native components, advisories, licenses and platform packaging.
- [Architecture review — 2026-10-19](architecture/review-2026-10-19/README.md): current architecture, pipelines, workflow stages, cache ownership, findings and review decisions.

- [All effect plugin builds](architecture/all-effect-plugin-builds.md): remaining ten products, fixed EQ bank, timing, meters, packaging, and CI.

## Projects and storage

- [Project media source bundling](projects/source-bundling.md): staged plan for explicit collection, source verification, transactional copying, Save As, history, unused source cleanup and portability acceptance.
- [Source bundling Stage 0](projects/source-bundling-stage0.md): storage compatibility, included-path containment, content verification and frozen copying/commit rules.
- [Source bundling Stage 1](projects/source-bundling-stage1.md): history-aware snapshots, read-only inventory/preflight, typed diagnostics, destination proposals and byte totals.
- [Source bundling Stage 2](projects/source-bundling-stage2.md): worker copying, exclusive reservations, relocation receipts, manifest commit, rollback and recovery.
- [Source bundling Stage 3](projects/source-bundling-stage3.md): included-source session I/O, protected-history save snapshots and source receipt application.
- [Source bundling Stage 4](projects/source-bundling-stage4.md): guarded immediate desktop command, worker preflight, status-bar progress, error-only dialogs and lifecycle-safe completion.
- [Namespaced CLI](projects/cli-namespaces.md) defines dotted paths, help, targeting and publication.
- [CLI track creation](projects/cli-track-creation.md): add named empty audio, MIDI and beat tracks through shared project save.
- [CLI source collection](projects/source-bundling-cli.md): headless collection and read-only preflight over the shared backend.
- [Source bundling Stage 5](projects/source-bundling-stage5.md): portability/interruption tests, native acceptance matrix and open release gates.

- [Autosave and recovery](projects/autosave-recovery.md).

## Instruments and editing

- [Clip and track bounce](editing/bounce.md): isolated capture, routing feeds and atomic publication.

- [MIDI patterns, Oscillator, Envelope, and rendering](instruments/midi-patterns.md).
- [Granulizer](instruments/granulizer.md)
- [Noise](instruments/noise.md).
- [Sampler](instruments/sampler.md).
- [Envelope inputs](instruments/envelope.md).
- [Amplitude Envelope](instruments/amplitude-envelope.md).
- [LFO](instruments/lfo.md).
- [Macro](instruments/macro.md).
- [Instrument-wide modulation lanes](instruments/modulation-lanes.md).
- [Instrument Output](instruments/main.md).
- [Per-layer effects](instruments/layer-effects.md): saved stereo bus chains, shared controls, modulation, and latency alignment.
- [Track groups as processing buses](editing/track-groups.md).
- [Track sends and Return tracks](editing/track-sends.md): shared effects, Pre/Post sends, pinned Return banks and routing/latency requirements.
- [Project undo and redo](editing/undo-redo.md).
- [Component editing and registration](editing/components.md).
- [Clip settings](editing/clip-settings.md).
- [Audio clip Merge](editing/audio-merge.md): immutable compound sources, sparse gaps, captured clip edits and live track processing.
- [Audio fades and crossfades](editing/fades.md): edge handles, midpoint shaping, fixed-boundary transitions and shared rendering.
- [Clip gain normalization](editing/normalize-gain.md).
- [Chord catalog](editing/chords.md).
- [Audio recording](editing/audio-recording.md).
- [MIDI recording](editing/midi-recording.md).

### Views

- [Mixer strip output destinations](views/mixer.md).
- [Application Settings](views/application-settings.md): sidebar groups, active-page controls and transient navigation state.
- [View menu panels](views/view-menu.md): shared panel toggles, view availability and checked states.
- [Tooltip presentation](views/tooltips.md): canonical types, concise formats, accessibility and Details reports. See the [acceptance inventory](acceptance/tooltips.md) for shared editor coverage.
- [Canonical dropdowns and catalog spacing](views/dropdowns.md).
- [Instrument project track browser](views/instrument-tracks.md).
- [Beat editor design](views/beat-editor.md): implemented MVP and native acceptance criteria.
- [Beat model and rendering](views/beat-model.md): versioned embedded patterns, scoped instruments, retained hidden hits, rejected cross-track destinations and shared rendering.
- [Beat tracks and editor plan](views/beat-tracks-plan.md): shared subtrack controls, step rows, independent Instrument groups with LFO/Envelope sublanes, creation menus and staged delivery.

- [Timeline editor transient indicators](views/audio-transients.md): optional analysis, marker mapping, caching and display.

- [Timeline display state](views/timeline-display.md): track heights, send rows and saved zoom/scroll.

## Effects

- [Loudness Meter](effects/loudness-meter.md): stereo analysis, history, lifecycle and plugin delivery.

- [3-band EQ](effects/equalizer.md)
- [Multiband EQ](effects/multiband-eq.md)
- [Drive](effects/drive.md)
- [Drive built-in replacement and migration](effects/drive-v2.md)
- [Saturator](effects/saturator.md)
- [Harmonic Lift](effects/harmonic-lift.md)
- [Multiband Exciter](effects/exciter.md)
- [Bitcrusher](effects/bitcrusher.md)
- [Transient Shaper](effects/transient-shaper.md)
- [Filter](effects/filter.md)
- [Auto-filter](effects/auto-filter.md)
- [Compressor](effects/compressor.md)
- [Expander](effects/expander.md)
- [Multiband Compressor](effects/multiband-compressor.md)
- [OTT](effects/ott.md)
- [Limiter](effects/limiter.md)
- [Direction Mixer](effects/direction-mixer.md)
- [Stereo Spread](effects/stereo-spread.md)
- [Chorus](effects/chorus.md)

- [Shimmer Reverb](effects/shimmer-reverb.md): bounded pitch regeneration, shared editor, DSP stability and CLAP/VST3 products.
- [Plate and Ambient Reverb](effects/reverbs.md): shared layouts, portable processing, standalone delivery, tails, and validation limits.

## Modulation and audio

- [Live MIDI input](audio/live-midi.md).

- [AAC-LC export](audio/aac-export.md): portable streaming encoding, rate conversion and ADTS limits.
- [Audio import](audio/import.md): WAV, MP3, AAC-LC and Opus decoding, metadata and preparation limits.
- [Project time signature](audio/time-signature.md): saved meter, transport input, musical display, snapping and metronome grouping.
- [Arrangement markers and timing maps](audio/timing-maps.md): shared clock, source mapping, transactions and Timeline lanes.
- [Playback metronome](audio/metronome.md): transport toggle, sample-clock timing and live monitor output.
- [Audio device preferences](audio/devices.md): machine-local device selection and output format/buffer negotiation.

- [Audio sidechain modulation plan](modulation/audio-sidechain-plan.md): high-priority track/group/Return sources and configurable audio-to-control mapping.
- [Shared modulation contract](modulation/contract.md).
- [Oscillator modulation](modulation/oscillator-pitch.md).
- [Timestretch, offline pitch, and independent implementation rule](audio/timestretch.md).
- [Timestretch acceptance plan](acceptance/timestretch.md).

- [Stem separation implementation](audio/stem-separation.md): local models, CoreML/CPU fallback, atomic import, disabled originals, and persistence.
- [Stem separation backend evaluation](audio/stem-separation-evaluation.md): local quality, speed, memory, model-license evidence and original integration proposal.
- [Charon CoreML benchmark](audio/stem-separation-coreml-evaluation.md): same-audio GPU/CPU quality, startup, memory, same-export control and reused-model measurements.

- [Audio-source tempo detection](audio/source-tempo.md): bounded source-clock analysis and read-only Clip Settings status.
- [Offline OBTAIN](audio/offline-obtain.md): experimental source-clock beat tracking and file comparison.

## Evidence

- [DAW branch and PR review skill](../.agents/skills/daw-review/SKILL.md): compare a branch or PR against its base, or review a full branch snapshot without comparison. Uses independent Documentation, Code Quality and Dependencies reviews, scope gates, separate findings validation, and a PASS/FAIL report that excludes SKIPPED categories.

[Validation history](validation/README.md) records completed checks and unverified behavior. It is historical evidence, not a substitute for current requirements. Keep dates and original results when moving or correcting records.

- [Saved audio caches and background preparation — 2026-10-30](validation/background-audio-preparation-2026-10-30.md): exact saved reuse, nonblocking opening/MIDI edits, resource bounds, benchmark and native limits.

- [Performance audit — 2026-10-18](validation/performance-audit-2026-10-18.md): measured CPU/allocation baselines, scaling findings, proposed remediations, and native verification gaps.

- [Performance remediation — 2026-10-18](validation/performance-remediation-2026-10-18.md): implemented changes, before/after evidence, and remaining checks.

- [Parallel cache preparation validation — 2026-10-19](validation/parallel-cache-preparation-2026-10-19.md).
- [Combined transient detector benchmark](validation/transient-detector-benchmark.md): initial energy/spectral comparison, measurements and limits.
- [Revision-5 real-audio auditions](validation/transient-listening-r5.md): read-only private recording panel, automated checks and pending human ratings.

- [Harmonic-rise regression and revision-6 auditions](validation/transient-harmonic-r6.md)

- [Remaining guitar low-end regression and revision-7 auditions](validation/transient-lowend-r7.md).
