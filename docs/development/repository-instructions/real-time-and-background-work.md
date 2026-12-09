# Real-time and background work

The audio callback must remain nonblocking and must not allocate or perform file I/O.

- Do not decode audio, build peaks, stretch clips, serialize manifests, show dialogs, log, acquire locks, or wait on channels in the callback.
- Prepare renderers, buffers, meter handles, and queue capacity on a control or worker thread. Retire old renderers and final audio owners outside the callback.
- Use the existing bounded `rtrb` queues and atomic status values. Handle queue-full and device-failure paths without blocking the callback.
- All current and future unit meters must reuse `unit-core::UnitMeter` and `meters::unit_reading` for the [shared bypass lifecycle](../../../specs/architecture/modular-audio-units.md#effect-meter-lifecycle). Disabled units clear all their meters, show empty rails and zero numeric readings, and stop updates until re-enabled. Mask queued or stale readings while the unit is off. Retain handles until processor retirement; preserve audio ramps, detector history, and latency.
- Run import, source preparation, project I/O, stretching, and export through the existing worker/job paths. Keep expensive work out of egui painting and input handlers.
- Stage changes and publish them after successful work. Retain current project state on failure or cancellation. Route errors and warnings through the existing UI/CLI reporting paths.

| Rule | Enforcement |
| --- | --- |
| Publish a loop edit on release and keep drag previews out of the audio plan. | UI tests cover the ruler and Selection readout. |
| Prepare a compensated loop-only edit in a built-in graph at its destination. Retain the full-history path for explicit Exact seeks and combined edits. | The output worker uses `DestinationPreparation::LoopEdit` after it verifies the plan and its active publication. The `compensated_loop_edits_skip_effect_history_replay` test checks callback activation inside and outside the edited loop. |
| Interpret VST3 results at the call site according to the operation's contract. Allow `kNotImplemented` for `setProcessing` and for controller component-state synchronization. | The native hosting CI check exercises audio processing and state recall with an owned VST3 fixture that returns `kNotImplemented` for both calls. |
| Deliver writable automatable VST3 edits to the processor when the controller returns `kResultFalse` from `setParamNormalized`. | The native hosting CI check edits a VST3 effect that takes changes only through the processor. It checks output during playback and state recall after a paused edit. |
| Keep the current processor for forward hosted parameter edits. Request background state capture only while transport is idle and the gesture has ended. | The native hosting CI fixture checks that a value-only edit prepares zero processors. The UI hosting test checks that the capture waits for idle transport and gesture completion. |
| Compare a combined VST3 values, titles and latency notification with the prepared configuration before suspending playback. Keep authored edits when the controller value is unchanged. | The native hosting CI fixture checks processed output when matching notifications arrive before and during audio processing. A separate latency notification still suspends the processor. |
