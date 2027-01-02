# Clip settings

The native macOS preview exposes Clip Options in the title bar's glass
group and the View menu. Use `waveform.badge.gearshape` where available.
Otherwise compose the waveform and gear from system symbols. The panel
opens inside the Timeline frame with the shared inspector header and divider
aligned to the Timeline ruler and track toolbar.
It shares the audio controls with the lower editor. Opening the inspector
hides that editor's fields and leaves its waveform available. Gain,
Transpose, and fade fields use the native vertical readout gesture with
one edit on release. Fade changes use one selected audio clip as the
reference and apply relative changes to the selected audio clips.

While a Swift Timeline selection rectangle is active, update the disabled
fields in place. The inspector uses all selected clips in project order.
The lower audio form requires a selected focus and uses audio clips only.
On an empty hit show only the prompt. Keep the last form at its normal
size behind the prompt until the drag ends. A retained field has no input,
accessibility or analysis target. Reset drafts before editing new targets.
Only the visible form requests source tempo and fade limits. The Audio
Editor requests transient markers separately for the visible clips.
Discard obsolete results when the project, prepared sources or relevant
clips change. Show the validated clip values from submission until the
worker publishes the edit or restores the previous values on failure.

In the native Audio Editor, text fields use the available width to the right
of their labels. Fade mode uses a native system picker with primary text,
aligned at the trailing edge. It offers Crossfade when the selected edge has
audio available for a crossfade or already uses Crossfade. The L/R buttons retain the
Mute/Solo dimensions. The two Invert checkboxes align at the trailing edge.
The Clip options and Subtracks headers share their text style, padding,
height, and bottom divider placement.

Timeline Clip settings occupies a separate 250-point column immediately left of the right toolbar. `timeline_workspace.rs` reserves the panel beside the `timeline_content` canvas. The panel ends at the top of the lower pane when open. The right toolbar continues to the status bar. The left Effects/Chords catalog remains independent. The lower editor pane reuses its fields under the audio track’s Clip options section. The `clip_settings_panel` wrapper supplies Timeline’s title; `clip_settings_body` supplies the shared fields and empty-selection prompt without adding another header. It uses `panels::ControlPanel`, its `padded_body` helper, and `field_row` over the shared field layout. The helper owns horizontal padding and available content width. Form rows use the small-text height plus two standard toolbar padding units, with no extra body top gap or inter-row gap. Rows provide the vertical padding. Catalog rows now follow the independent [canonical list spacing](../views/dropdowns.md#catalog-panels); form baselines and row spacing do not track catalog spacing changes. The empty-selection prompt uses the same inset and row geometry. This supersedes the Library/Gallery Horizontal-only rail described in the 2026-10-14 toolbar sections. Those sections remain the record of that change.

## Visibility

- The right toolbar button uses Lucide `FileHeadphone`. Its tooltip is “Show clip settings”.
- The left Timeline rail contains Effects and Chords, with Gallery Horizontal at the bottom. Remove Clip settings from that rail. The right rail reuses the shared 38-point width, 24-point toggle and seven-point inset. It has one left divider and no duplicate top edge; the shared workspace owns the top separator. Instrument and Mixer show the Clip Settings button disabled.
- Each toggle is a borderless 24-point button. The gap between these buttons is 7 points.
- `clip_settings_visible` defaults to false. The Effects catalog stays the default open panel.
- Clip settings shares its right column with [Track Mixer](../views/view-menu.md#timeline-track-mixer). Opening either inspector closes the other; opening Track Mixer clears Clip settings drafts.
- Clip settings and left catalogs can remain open together. Toggling either side does not change the other’s visibility. Keep normal pane-focus selection cleanup. All panels can be closed.
- Toggling is UI state and does not mark the project modified.
- The Clip settings inspector opens only in Timeline. The Timeline editor displays the shared Clip options body for audio tracks when the right inspector is closed. It uses its own scroll region and the same editing guards. The right inspector owns the shared controls while open. Instrument/Mixer do not display these fields. The shared effects workspace must not clear editor pane field drafts during ordinary repainting; retain the existing selection/view-change cleanup. Switching views discards field drafts and audio transpose previews without a project edit. Track or clip selection changes in Timeline discard drafts for the old selection; entering MIDI options clears clip field state. Reuse `clear_clip_settings_edits` for lifecycle cleanup.
- Hiding the panel returns its width to the inner Timeline canvas, without removing the right rail or changing Timeline zoom/scroll. Keep ruler, lanes, scrolling, clip gestures, file/chord/effect drops and seek hit regions inside that reduced canvas. Right-rail and inspector clicks/drops must not act on the timeline beneath them. Preserve Track/Master control widths; clamp the inspector in very narrow layouts. The right inspector reuses `ControlPanel` and its leading divider; the rail owns their shared trailing divider. Retain the fixed inspector header and scroll only its shared fields.

## Fields

The panel reads the complete selection through `selected_clip_snapshots`, shared with clip group editing. `selected_clip` supplies the primary value; the first snapshot is the fallback if there is no primary. With no selection, it shows “Select a clip” and does not offer editors. Jobs, dialogs, and the existing editing guards disable the fields.

While background audio preparation is required, disable Transpose if any selected clip is audio. Its disabled tooltip states that project audio must finish first. Cancel an active audio Transpose draft or preview when this guard becomes active. Keep Name, Gain and MIDI-only Transpose available. The shared audio-edit admission path also rejects incompatible audio transforms without changing the model, history or pending MIDI revision. This guard applies while preparation is running, paused or failed. Once audio is ready, retain the existing staged transaction below.

Name, source, and gain are labels. Transpose is a label as well. Labels and values use `TextStyle::Small`, the catalog row size, through `egui::Label` with left alignment and truncation. Read-only values use `palette.secondary`: Source always, and every value while editing is disabled. Editable values use primary text. Source does not open an editor. Its tooltip shows the full path when the label is shortened. Name, gain, and transpose follow the transport tempo control: the second click on that value, within egui’s double-click time and distance, replaces the label with a text field of the same width and selects its text. The click record is cleared when the field opens, so the next single click does not open it. Enter commits. Escape or focus loss restores the saved value and closes the field. A single click does not open the field.

| Field | Interaction |
| --- | --- |
| Name | Double-click to edit. Enter commits a trimmed, nonempty name with no control characters through `Edit::SetClipName`. |
| Source | Read-only file name in the secondary color. MIDI clips show “MIDI pattern”. The tooltip shows the path. |
| Source tempo | Read-only BPM estimate below Source for audio clips. See [audio-source tempo detection](../audio/source-tempo.md) for selection, preparation and status. |
| Gain | The label shows the value with a dB suffix, for example `0.0 dB`. Drag vertically in 0.1 dB steps. Shift uses 0.01 dB steps. Horizontal motion does not change the value. Double-click edits the number through `faders::format_gain` / `parse_gain`, including −∞. Typed and dragged values clamp to `SILENT_GAIN_DB..=CLIP_MAX_GAIN_DB` (+60 dB). Dragging up from silence starts at −60 dB. |
| Transpose | The label shows the value with a semitones suffix, for example `0 semitones`. Drag vertically in 1 semitone steps. Shift uses 0.1 semitone steps and keeps the unused fraction until it reaches a whole semitone. Horizontal motion does not change the value. Double-click edits a whole number from −48 to +48. Dragging clamps to that range. Typed values outside it are rejected. |

For multiple selected clips, Name and Source are disabled and show the literal “Multiple clips selected”, including when their values match. While idle, Gain and Transpose show their common value or “Multiple values” when they differ. These numeric fields reuse the same label, drag functions, parser, steps, bounds and inline editor as a single clip. Dragging applies a common signed offset to each clip's value: dB for Gain and whole semitones for Transpose. Typed commits still set one absolute value across the selection; mixed fields start their text editor from the primary value.

Use `bounded_delta` for both numeric drags. It restricts the common offset against every participating clip's remaining range, rather than clamping clips independently and losing their differences. Discard unused transpose fractions when group bounds clip a requested step. Subsequent reverse movement starts at the applied value, with no overshoot to unwind. Gain and MIDI-only transpose apply each incremental offset to current values. Audio transpose accumulates its bounded primary preview; release applies that total offset to each clip's unchanged original value before worker preparation. A return to zero offset needs no job or edit.

Silence has no finite dB difference. With audible and silent clips selected, gain drags retain silent values and use the primary audible gain, or the first audible gain when the primary is silent, as the drag reference. Only audible clips participate in the gain bound calculation and receive the common offset. All-silent selections retain the existing upward-drag admission at −60 dB through the shared gain control.

During a drag with multiple clips selected, show only the signed cumulative applied change: `+1.00 dB` or `−2 semitones`. Apply this display to both equal and differing starting values, including audio previews. Reuse the shared field label and numeric typography without the “Multiple values” prefix or parentheses. Gain uses two decimal places to expose Shift steps; Transpose uses whole semitones. The shared UI-only `DragChange` records field, primary ID, ordered selection IDs and cumulative offset. Feed it only the bounded change actually applied, including preview increments for audio. It never reports discarded pointer overshoot. Reuse the field label and layout; the complete readout must fit the available width. Clear it on release, cancellation, focus/selection changes, disabled editing, hiding the panel, switching views, or entering MIDI options. Idle fields restore `Multiple values` when mixed or the shared numeric value when equal.

Shared gain/transpose edit builders accept a value mapping, omit unchanged clips and emit the existing typed core edits. Relative drags and absolute text commits use these same builders. Submit the complete field change through one `Edit::Batch` and the existing `DawUi::edit` path. A typed value equal to the primary must still update other selected clips that differ. An unchanged selection stays clean and creates no history entry. The existing pointer gesture history groups drag updates into one undo step; a text commit is one transaction. Unselected clips retain their settings.

## Reverse audio clips

Expose Reverse in the Clip menubar and clip context menu. Enable it when the
target clips are all audio. Toggle each target in one undoable edit. Keep the
clip's timeline position, length, fades, transpose, and asset reference.
Play the audible source window backward after stretch and pitch preparation.
Reflect the phase of a phased loop over the visible clip length so the entire
audible sequence reverses. Store direction per clip and default older
projects to forward. Use the same mapping for waveform peaks, subsequent trim
and split edits, playback, and export. Keep disk read-ahead in the direction
of source playback and keep disk I/O off the audio callback.

The open text field stays in UI state. Closing the panel or changing the primary or selection membership discards it without saving. Store primary ID and ordered selected IDs on the field draft and audio transpose preview so a changed group cannot receive an old edit. If any selected clip is audio, transpose previews the entire group in UI state until release, then uses the shared audio worker once for the full batch. A zero-offset release leaves the selection unchanged. Escape, focus loss, selection changes, hiding the panel, switching views, or entering MIDI options discards that preview. MIDI-only selections retain their existing live transpose drag updates.

## Playback

`Clip::gain_db` and `Clip::transpose` are saved on the clip. Zero values are omitted from JSON. Missing values load as zero.

Audio and MIDI playback multiply by the clip’s linear gain before track or Main gain. `RenderPlan::sample_at` and `AudioTrack::sample` apply it on the audio paths. `MidiTrackRuntime::sample_in_region` applies it to the instrument output.

MIDI transpose is added at note-on and clamped to MIDI 0–127. The pattern is not rewritten. `clip_pitch` is the shared conversion.

Audio transpose uses the project-selected Rubber Band R3 or Integrated engine through `PreparedStretch::with_pitch_cancellable`, the same path used by Sampler. Prepare from the original decoded asset with the clip's reduced stretch ratio (unity when absent) and signed semitone offset. Pitch never changes the prepared source length or clip duration; retain source offsets, repeat lengths/phases, start, gain, IDs and colors. No DSP algorithm or engine revision changes.

`daw-media::ClipAudioKey` identifies each asset/ratio/transpose request; `PreparedStretch` additionally checks source allocation, processing rate, engine/revision and pitch revision. Equal requests share buffers. Different pitches cannot alias. `clip_audio` is the common lookup for Session and RenderPlan, serving the prepared samples and peaks together. Missing/stale transformed audio never falls back to the original pitch. Unstretched zero-pitch clips use the original allocation directly.

`project::clip_audio` owns preparation and admission detection. Existing `prepare_stretches_cancellable` callers also prepare pitched, unstretched audio and prune unused variants. The shared `ui::audio_edits` transaction covers clip transforms and existing Sampler edits. It prepares a candidate Session on the existing job worker, then publishes project, all clip/Sampler buffers and peaks together through `Job::PreparedEdit`. Mixed audio/MIDI group changes publish together, including when one audio request fails. Equal requests continue to share prepared buffers. Cancellation, failure and dropped receivers retain the current session and playback. Compatible output publication uses the existing renderer preparation/retirement path; the callback only reads prepared PCM and performs no pitch work or heap operations.

Undo/redo retains complete prepared snapshots. Open, Save As, rate/engine changes, paste and stretch preparation use the same cache. No manifest migration is required: `Clip::transpose` already defaults to zero. Previously saved nonzero audio values now become audible. The original recordings stay unchanged; there is no pitch automation or formant preservation.

## Validation

Reject an empty or control-character name, a non-finite gain or a gain outside silence to +60 dB, and a transpose outside −48..=48. A rejected edit leaves the project unchanged.

## Audio channel and polarity controls

Place Channels and Polarity field rows after Transpose and before the fade-section
divider in the shared Timeline Clip options body. Channels joins the compact 18-point
L and R toggles with 10-point text in the shared input-group frame: 5-point outer
corners, no outline and a 1-point divider that adds to the total width. Each
channel remains independently toggleable. An Invert checkbox follows the group.
Polarity has a separate Invert checkbox. Both checkbox labels use Small text. There is no polarity
selector. Use Small labels and the existing field label width. Show these controls
when the selection includes audio; skip MIDI and beat clips. Selected means all
audio targets have the flag enabled; a mixed flag is explained by the tooltip.
A click sets that flag to the opposite of the all-enabled state on every audio
target, preserving other flags. Commit through one Edit::Batch for one Undo step.
Keep existing disabled UI, dialog and text/gesture guards.

Persist ClipChannels on Clip with left/right enabled, channel swapping disabled
and polarity inversion disabled as
legacy defaults. Omit the default object on serialization. SetClipChannels uses
Project::edit validation; non-default settings on MIDI/beat assets are rejected
atomically. Keep settings through copies, retained ranges, splits, loops,
stretch/rate preparation and generated replacement stems. Original PCM and
prepared audio cache identity are unchanged.

Channel Invert sets the saved swapped flag. Swap the two audio signals before
applying L/R output masks and polarity inversion. For mono the duplicated
signals are identical, so swapping has no audible effect. Missing swapped flags
in existing settings default to false.

Apply channel swapping, masks and sign inversion separately to each audio contribution
before track effects, sends and pan. Mono decoded PCM is duplicated as usual;
L/R mask those two output channels. Crossfade owners and neighbors retain their
own masks/polarity before transition summing. Direct rendering, scheduled live
playback, seeking and export use the same ClipChannels gain mapping, with no
callback allocation, I/O or audio preparation. Source waveforms remain unchanged.

## Audio fade controls

Audio selections also show the shared [fade and crossfade controls](fades.md), including group editing. They use the same saved envelope and curve as clip handles.

## Escape selection

An unmodified, non-repeated Escape clears the selected beat subtracks first
when they own selection. A subsequent press clears clip selection and the
clip time range. With neither selection active, Escape clears the Timeline
track or Master selection. Escape preserves the viewport, project, and history.
Text input, popups, active gestures, jobs, dialogs, and window focus retain
their existing guards. Cancel an active gesture without also clearing selection
on that press.

## CLI clip details

The named-track `tracks` command reports saved clip gain for every clip. Audio
clips additionally report L/R enable flags, swapping and polarity, plus both
fade modes, saved frame/ms durations, metadata-limited effective frame/ms
durations and UI-mapped Shape/Position percentages. Preserve saved values when
showing inactive crossfades and identify their automatic boundary fallback.
Reuse Project::clip_fade_limit for bounds. Inspection does not decode media,
probe source availability, edit the project or prepare audio. Omit audio-only
fields for MIDI/beat clips. The summary track list remains unchanged.

Merged audio uses the [compound source contract](audio-merge.md). Source shows
the retained name and a section-count tooltip. Whole-source transforms prepare
the body and exterior context on workers before publication.
