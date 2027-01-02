# Timeline editor

## Open the editor and choose a track

### Open the lower pane

Double-click an audio, MIDI, or beat clip in the arrangement to open its editor
and apply **Fit Clip**. Double-click again after scrolling or zooming to fit
the same clip. This also works for looped clips and leaves the arrangement
view unchanged.
Use [Timeline Editor](timeline.md#lower-editor) on the left toolbar to show or
hide the pane. The pane header names the editor and shows the active clip or
track. Drag the divider above the header to resize the pane. Use **Close
Timeline Editor** to return the space to the arrangement.

MIDI tracks have an **R** button in its own group after M/S on the same row. Enable several tracks to receive live MIDI together. With none enabled, input follows the selected MIDI track; its R label uses Record red on the regular background. See [live MIDI](../instruments/live-midi.md) and [recording](../editing/midi-recording.md).

For beat tracks, the lower editor shows the [beat step grid](beat-editor.md) and shared subtrack headers.

Selected clips in the Timeline and Audio Editor have a thicker accent outline.
At a crossfade, the boundary follows the owning clip’s fade endpoint.
The Audio Editor draws one outline around the clip and its repetitions.

### See which clips appear in the lower pane

For audio and MIDI tracks, the lower editor shows every clip on the displayed
track. Looped sections after each clip’s first cycle use dimmer versions of their
original colors and are read-only. Edit notes or audio controls in the first
cycle; those source changes also appear in its repetitions. Scrolling to a later
cycle does not make it editable.

For beat tracks, select a clip in the arrangement to see its visible steps.
Trims hide steps outside the clip. A loop shows one editable pass and dimmed
repetitions. Edits to a step appear in every repeat. Beat gaps separate source
beats. Use the arrangement to move, trim, loop, or stretch the clip.

Press Escape to deselect clips and clear a selected time range. The displayed track,
zoom and scroll stay unchanged. Escape first cancels an active edit or drag. In
the beat editor, it first clears selected subtracks; press it again to deselect clips.

## Editor toolbar

The toolbar spans the editor above the options and canvas. Audio shows **Edit**,
**Show transients**, and clip actions. The cross-platform app moves the clip
actions into **Edit** when the window is narrow. Use the vertical zoom control
to change the display height of waveforms without changing their sound.
MIDI has **Edit** and **Draw** modes, Delete Notes, and the audition toggle.
In **Draw**, drag in empty space to draw without holding a modifier.
Beat puts **On/Off**, **Velocity**, clip length, and resolution on the left,
followed by **Edit** and the audition toggle. Fit and zoom are on the right.

## Editor zoom and scroll

The Timeline arrangement and the Audio, MIDI, and Beat editors each keep their own scroll position and zoom. The editors restore these settings when you reopen them or switch between them.
Save the project to carry these views between the Swift and egui apps. The
app also remembers local navigation when you close without saving. A view
saved in the project by another app takes precedence over older local
navigation. The playback toolbar’s zoom control and the scrollbar below the arrangement control the arrangement. **Fit all clips**, immediately left of that zoom control, shows all clips in the arrangement, including gaps between them. It leaves the lower editor’s view unchanged and is disabled when the project has no clips. Use **Fit clip**, the horizontal zoom control, or the bottom scrollbar to adjust the lower editor. Pinch or scroll horizontally over the pane you want to change. Fit clip fills the lower editor width with the selected clip.

Zoom out in either audio or MIDI content to see other clips on that track. A single click selects a clip and keeps the current editor view. Both rulers control the same project loop. In either ruler’s upper band, drag the loop body to move it, drag an edge to resize it, or drag empty space to select a new range. Release the pointer to apply the range during playback. Click the range to turn looping on or off. Hold Shift to bypass snapping. Escape or loss of window focus cancels a drag. Drag in the lower band to preview the playhead. Release to seek, or press Escape to discard the preview. The lower ruler uses its own zoom and scroll, and loop gestures keep both viewports unchanged. Zoom, scroll, and Fit clip do not modify the project. Seeking retains the arrangement ruler’s saved-navigation behavior.

You can pinch, scroll, and use the horizontal zoom slider in the piano roll
with only the MIDI track selected. **Fit clip** requires a selected clip.

On iPad, swipe one finger to pan the piano roll in either direction. Pinch
with two fingers to zoom time around their midpoint. Hold a finger in the
note grid for 0.2 seconds, then drag to select notes inside the box.

The piano roll keeps its time and pitch position and zoom when you select another clip or track, close and reopen the editor, or switch to another editor. Use **Fit clip** to move the time view to the selected MIDI clip.

## Create and edit a pattern

### Draw a MIDI pattern

1. Add a MIDI track from the Track menu. Its first layer starts with a
   sine-wave Oscillator and an enabled Amplitude Envelope. Open **Instrument**
   to change the sound.
2. Select the MIDI track and open **Timeline Editor** to show its piano roll.
3. Hold Command on macOS or Ctrl on Windows/Linux and drag in empty piano-roll space to draw a note. If you start outside an existing clip, the editor previews a clip that grows with the note. Release to create both together. A click draws a grid-sized note. Press Escape to cancel.
4. Drag a note body to move it or an edge to change its length. Double-click a note to delete it.

You can also double-click an empty MIDI lane in the arrangement to create a one-beat pattern. Double-click that clip to open it in the editor.

Double-click an empty part of the lower editor’s pattern header strip to create
a one-beat MIDI clip there as well. The new clip is selected and the current view
stays open. Both views snap the start near the grid or a clip boundary. Hold
Shift to place the clip at the pointer.

### Edit note velocity

The **Velocity** lane sits below the piano roll and follows its time scale.
Each cell shows a note’s velocity as a fill from the bottom, with the number in
the lower left when space permits. Notes that start together share the space
at that position.

Drag up or down in a cell to change one note from 1 to 127. Sweep across the
lane to draw velocities over several notes. Release to apply the stroke as one
undoable edit. Press Escape to discard it. Edit repeated notes in the first
cycle. Their new velocity also applies to each repeat.

### Use pattern headers and the piano keyboard

Each pattern has a named header below the lower ruler and a lighter header when selected. Unselected patterns have a continuous border around their header and visible note area. Click a header to select that pattern without changing zoom or scroll. Use **Fit Clip** to fit the selected pattern to the lower editor width. Headers stay visible when you scroll the piano keys vertically.

The vertical piano keyboard labels each octave on its C key. Click a key
to hear its pitch when the headphones button is on. The theme sets the idle
and pressed key colors and the octave label color. Keys outside the active
scale use dimmed colors and shade toward mid-gray when pressed. Release a key
to restore its idle color. You can change the key and label colors in a
[theme file](../projects/README.md#customize-piano-keys-and-octave-labels).

Use **Vertical zoom** between **Fit clip** and horizontal zoom to change
the height of the keys and notes together from 0.5× to 2×. The editor
starts at 0.5×.

In the piano roll, notes take priority over clip edges. You can resize a note that reaches a clip boundary. Hold Command on macOS or Ctrl on Windows/Linux to draw in empty space at a clip edge; this disables clip-edge dragging beside the notes.

MIDI patterns contain notes. A MIDI track's instrument supplies their sound. Several clips can use the same pattern content.

### Use note commands and shortcut focus

Open **Edit** on the left of the MIDI editor toolbar, or right-click a note, for **Cut**, **Copy**, **Paste**, **Paste Replace**, **Delete**, and **Select All**. Right-click a selected note to keep the group selected.

Opening the lower editor gives it keyboard focus. Close it with the Editor toggle to return shortcut focus to the Timeline clip lane. Switch to Effects Lane to focus the effects. You can also click the clip lane while the editor is open to use clip shortcuts.

On macOS, the Timeline Editor close button also restores Timeline focus.
Opening a MIDI clip focuses the note grid. Click a MIDI clip title to give
the clip selection the editing shortcuts again.

Drag the editor’s top divider to resize it. The pointer shows a vertical resize cursor over the divider when you can resize the pane.

In the MIDI editor, use Command+X, Command+C, Command+V, and Shift+Command+V for Cut, Copy, Paste, and Paste Replace. On Windows and Linux, use Ctrl in place of Command. Use Command+A or Ctrl+A to select all editable notes on the current MIDI track, including notes outside the viewport. When the Timeline clip lanes have focus, Cut, Copy, Paste, and Select All act on clips.

The native macOS Edit menu follows the same focus rules as the shortcuts. Click a MIDI clip title or the Timeline clip area to edit whole clips. Click the note grid to edit notes. Paste Replace is available for selected notes with a compatible note clipboard.

The native Audio and Beat toolbars also have an **Edit** menu. Use **Cut**,
**Copy**, or **Delete** on the current clip selection. **Select All** selects
clips on the displayed track, and **Paste** uses that track and the playhead.
The Beat menu is available even when the track has no patterns.

**Paste** adds notes at the playhead in the active pattern, or at the pattern’s editable start if the playhead is outside it. **Paste Replace** removes the selected notes and starts the pasted group at the earliest selected note. A paste that exceeds the editable pattern range leaves all existing notes in place.

### Edit notes with pointer gestures

Right-click a pattern header or border for clip actions and the selected note’s velocity.

Selecting a clip keeps its notes in their original colors. Selected notes use the same lighter color as that clip’s selected header and have no outline.

A plain empty-space drag selects notes with a rectangle. You can start the
rectangle over a loop repeat and drag into the first cycle to select its notes.
Shift-click toggles individual notes. Shift-drag toggles notes within the
rectangle. Delete or Backspace removes selected notes. Hold Option on macOS or
Ctrl on Windows/Linux while moving notes to copy them. Release with the modifier
held to select the copies. Right-click an unselected note to select it and open
its menu. Escape cancels an active gesture.

When drawing, moving, or resizing notes, the edit snaps within six screen
points of the ruler grid. Bars take priority, followed by beats and visible
subdivisions. Hold Shift for free placement. A click in Draw mode creates
a note one visible subdivision long at the current zoom. Release to add
the note and select it.

On a Mac with haptic feedback, drawing, moving, duplicating, or resizing
notes gives a pulse when the edit snaps to a target. Moving or Option-dragging
notes up or down also gives a pulse each time the dragged note changes pitch,
including with Shift held. Holding the same target gives one pulse.

Click a selected note to keep the group selected. On macOS, the open hand
marks the part of a note you can grab. Either edge shows the horizontal
resize cursor. While moving, press or release Option to switch between
the closed hand and the copy cursor. An edge drag continues to resize.

Moving, resizing, copying, pasting, and changing note velocity preserve
overlapping notes. Loop repeats follow move, resize, and copy previews.

## Track and scale controls

The options panel stays visible beside the piano roll while you scroll. Use the Timeline track headers to select, rename, and mix tracks. The editor and the arrangement each have a horizontal scrollbar. Hover at the bottom edge of the Velocity lane or scroll horizontally to reveal the MIDI Editor horizontal scrollbar. The scrollbar overlays that edge so the piano roll and the Velocity lane stay in place. Hover at the right edge of the piano roll or scroll vertically to reveal its vertical scrollbar. The arrangement scrollbar remains at the bottom of the arrangement.

### Choose a scale and snap notes

For MIDI tracks, **MIDI options** contains the scale controls. Root defaults to **Off**, which disables Scale and Snap to scale. Select a root to enable those controls. Choose a scale to dim the piano keys and unselected notes outside it. Enable **Snap to scale** to constrain newly drawn notes and pitch moves. Major is the initial scale and snapping starts off. Returning Root to Off removes the dimming and bypasses snapping; it retains your scale and snapping choices.

In the native preview, scale dimming includes repeated notes. Held audition
notes light up their piano keys.

### Change note velocity

**MIDI options** contains a horizontal **Velocity** slider. Set velocity from
1 to 127. With multiple notes selected, the slider applies one shared offset,
preserving their velocity differences across patterns. The group stops when
any selected note reaches 1 or 127. Each drag on a selection is one Undo step.
Other notes and other clips that share the source stay unchanged.

In the native macOS editor, drag the slider or double-click its value to enter
a number. When no notes are selected, it sets the velocity of newly drawn
notes. In the egui app, the slider is disabled without a selection.

### Save scale settings and understand pitch edits

Each MIDI track keeps its own Root, Scale, and Snap to scale settings. Save the project to retain them after reopening. Changing these settings marks the project modified and supports Undo/Redo. Duplicating a MIDI track copies its options. Older projects start with Root Off, Major, and snapping off.

Changing the root, scale, or snapping option leaves existing notes unchanged. Drawing snaps to the nearest scale note; equal distances use the lower note. Moving a group snaps the dragged note and keeps the intervals between selected notes. Timing-only moves and edge resizes keep the original pitches. Hold Shift to bypass both grid and scale snapping.

During playback, dragging notes up or down retunes their playing voices, including selected groups. This works with Headphones off. Envelopes, modulation and source progress continue. Releasing commits the pitch; Escape or loss of focus restores it. A Sampler bends its current sample immediately, so playback speed changes during the drag. After preparation, it switches to the committed pitch at the current sample position. A sample that reaches its end stays ended. Granulizer retains its running grains. Timing, duration and copied-note edits still apply on release.

The native macOS editor uses the same pitch preview during playback. Hold
Option to preview a copy while the original notes continue at their saved
pitches.

## Note audition

The circular **Headphones** button centered in the blank area left of the lower MIDI ruler turns note audition on or off. It starts off. When on, press a piano key to hear it through the selected track’s instrument and effects. With playback stopped, an existing note starts sounding as soon as you press it. Drawing a new note starts its preview on press; the note edit still commits on release. While playback is stopped, dragging a note up or down follows its snapped pitch. A changed pitch replaces the previous preview; staying on the same pitch, moving only in time, or resizing an edge does not restart it. Drawing uses the snapped pitch; clip-note previews include clip transpose. Piano keys play their displayed pitch.

Previews use velocity 100 and sustain while the mouse button is held. Releasing sends note-off, even outside the editor. A quick click keeps the previous minimum gate of one beat, capped at half a second. The one-second window after note-off includes both the instrument release and effect tails. Longer tails fade out at the end of that window. A new preview replaces the previous one. Stop, Escape, turning audition off, leaving Editor, changing tracks, losing window focus, or blocked editing cancels it. Sample-based instruments can need preparation time. Empty instruments remain silent. Mute silences the direct preview path; sends follow the normal [send routing](../editing/track-sends.md), including its mute behavior. Previews retain group, Return and Master processing; unrelated clips do not play. Audition itself does not change the project or move the playhead. The toggle is temporary UI state.

In the native macOS editor, VoiceOver announces each key by pitch and octave.
Turn on **Audition Notes** with playback stopped, enter the **Piano Keyboard**
group, and activate a key to play a short preview. The piano roll scrolls to
show the focused key.

In the native editor, press in a note row in **Draw** mode to start the preview.
Hold Command in **Edit** mode to draw in empty space. As you drag, notes of
the same pitch show how they will be trimmed, split, or removed. The preview
also updates the clip’s loop repeats. Release to apply the edit in one Undo
step and let the audition finish. The preview stays visible until the edit
finishes. Press Escape during the drag to cancel the draw.
Shift-clicking empty space in **Edit** mode retains the current note selection.

## Add sound

1. Open Instrument and select the MIDI track and a layer.
2. Add Oscillator or [Sampler](../instruments/sampler.md) from the component catalog.
3. Play the pattern. Use the Amplitude Envelope in Layer 1 to shape each note.

See [Oscillator](../instruments/oscillator.md), [Sampler](../instruments/sampler.md), and [Amplitude](../instruments/amplitude.md) for sound controls.

## Envelope unit

An [Envelope](../instruments/envelope.md) shapes a parameter across Attack, Decay, Sustain, and Release. Its guide explains Time/Note timing and Per note, Retrigger, and Legato modes. Connect it through the receiving unit's [modulation controls](../modulation/README.md).

## MIDI clip releases and repeats

An ordinary MIDI clip edge releases any held notes. Envelope-shaped releases
can continue through a gap or beneath the next clip. Each release keeps its
original clip pitch and gain. The clip keeps its saved length.

During MIDI clip repeats and transport looping, instrument releases and one-shot
samples continue across the seam. New notes can replace a tail if they reuse
the same voice.

## Audio clips

Use [Normalize](../editing/normalize-gain.md) from an audio clip’s context menu to adjust its dry peak or loudness level. Selected audio clips are normalized individually.

The lower audio editor shows the selected track’s clips, including when no clip is selected. Clearing selection keeps the current zoom and scroll. Clips outside the visible range remain available by zooming out or scrolling. The lower editor has its own ruler, horizontal zoom, and scroll. Zoom and scroll remain available without a selected clip; Fit clip requires one. Select a clip in the arrangement to update the Audio Editor selection. Use **Fit Clip** to bring it into view. Zoom out to see other clips on the same track. Both rulers follow the project playhead. Mono uses one waveform lane; stereo shows both channels. Trim offsets, loop phases, and prepared stretch or transpose audio match Timeline. Overview clip clicks keep the arrangement viewport unchanged. Click a waveform in the lower editor to select its clip and update Clip options without changing either viewport’s zoom or scroll. Right-click a waveform to open the same clip context menu as Timeline. Opening the menu keeps the current selection, zoom, and scroll; actions use the clicked clip or its selected group. Missing recordings show “Missing source”.

Zoom in horizontally to see short peaks in more detail. Each repeat shows
the same source detail at the same zoom. For streamed audio, the editor
can show an overview while the detailed samples load.

Click a lower waveform clip header to select the clip at the current zoom and scroll position.

### Move, trim, loop, or stretch audio

The first cycle in the lower waveform editor supports the same clip gestures as the arrangement. Drag a clip header to move the selected clips. Drag a header edge to loop them, or a waveform edge to trim them. Hold Option on macOS or Ctrl on Windows/Linux while dragging either edge to stretch. Hold Shift to bypass snapping. Drag the dividing line between adjacent waveforms to move their shared boundary while keeping their outer endpoints fixed. These gestures preview changes and apply them on release; Escape or focus loss cancels. Zoom and scroll stay unchanged. A failed stretch keeps the original clips and audio. Dragging inside a waveform body does not move or select clips. If a shared-boundary trim removes the selected clip, the remaining clips stay visible at the same zoom and scroll.

Audio clips also share the [fade and crossfade handles](timeline.md#fades-and-crossfades). The midpoint circle moves horizontally and vertically to change the S-curve shape; the area above the curve is greyed out.

In the native macOS preview, drag an audio clip title to move selected clips
on their own tracks. Hold Option to copy the group or Shift to move freely.
When you loop an audio clip, whole repeat lengths within six points take
priority over the grid. Each new snap target gives haptic feedback on
supported Macs.
Drag a rectangle from empty waveform space to select clips. Shift-drag
toggles the clips it touches. Click empty space to seek. When a crossfade
extends a title, that title still belongs to the clip that owns the fade.

### Adjust Clip options

The **Clip options** section shows the same Name, Source, Gain, Transpose, audio channel/polarity and audio fade controls as [Timeline clip settings](timeline.md#clip-settings). Select a clip in the arrangement strip to edit it; with no selection, the panel shows “Select a clip”. Changes appear in both views and support Undo/Redo. Switching tracks or views discards unconfirmed text and audio transpose previews.

Clip options also shows the read-only [source tempo estimate](timeline.md#source-tempo).

### Audio clip repeats

Audio clips repeat only the looped region; track, group and Master effect tails
continue into the next iteration.

### Transient indicators

Enable **Show transients** in the toolbar above the lower audio ruler. Thin
vertical lines mark detected attacks, from the bottom of the clip header to the
clip bottom. They are visual guides and do not capture clicks or drags.
They use the dark palette's beat-grid color in every theme, at a higher opacity
than the subtle grid overlay, to distinguish attacks.

Analysis runs in the background. A spinner indicates work in progress. Results
follow trims, loop phases, stretching and transpose using the displayed source
audio. Changing this view option does not edit the project or affect playback.
Markers describe the prepared source before clip gain, fades and channel controls.
Quiet tonal attacks or hits less than 30 ms apart can be missed.

Results are cached for up to 32 sources. Visible results remain stable. When all
cache entries are visible, **Transient cache full** indicates that other sources
are deferred. Zoom in or scroll to free cache entries for those sources.
If a source exceeds the 128 MiB analysis memory
limit or cannot be analyzed, a short status label and its **Details** action provide the complete error;
editing and playback remain available. Toggle the option off and on to retry a
failed analysis. Original recordings remain unchanged.

## Shared clip operations

### Move or resize clips

Drag a header to move the selected patterns. Drag a header edge to loop them, or an edge beside the notes to trim them. Hold Option on macOS or Ctrl on Windows/Linux while dragging either edge to stretch. Hold Shift to bypass snapping. Changes preview during the drag and apply on release; Escape cancels. These gestures keep the lower editor’s zoom and scroll.

MIDI clip moves, duplicates, trims, and loops in the Timeline and the lower
editor snap within six points. When you drag a header edge to loop a clip,
whole repeat lengths measured from the opposite edge take priority.
Otherwise the grid favors bars, then beats, then subdivisions. On macOS,
each newly reached snap target gives haptic feedback on hardware that supports it.

Trimming a MIDI clip hides notes outside its visible range. It keeps the complete
notes, including notes that cross an edge. Drag the edge back to restore them.
Expansion beyond the original source adds empty space. Hidden notes survive
saving and reopening. Use **Merge** to consolidate only the visible notes into
a new pattern.

### Select clips or a time range

To select several clips, drag a rectangle from empty space in the arrangement,
the audio waveform pane, or the MIDI clip-header strip. Every clip touched by
the rectangle is selected. Hold Shift to toggle clips in the rectangle. Escape
or loss of window focus cancels the selection and restores the previous group.
Dragging a clip still moves it; dragging in the piano-roll note area still selects
notes. The arrangement and lower pane keep their own zoom and scroll.

In the native macOS MIDI editor, title drags preview in both the piano roll
and the arrangement. Hold Option to copy the selected clips, or Shift to
bypass snapping. Release to commit the group in one Undo step. Click a title
to give the clip selection control of Delete and Command+A. Command+X,
Command+C, and Command+V cut, copy, or paste the whole selection. These
shortcuts also work on audio clip selections. Click the MIDI note grid to
restore note shortcuts.

Select a [time range in the Timeline arrangement](timeline.md#select-and-edit-clips). Both the arrangement and the editor support clip selection, copy and paste, split, move, trim, loop, and stretch. Delete or Backspace removes selected clips when clip editing is active and removes the selected range when a time range takes precedence. Click a clip header to return to clip editing. Selecting notes or editing beat steps gives Delete to that pane. Clip deletion supports Undo and keeps source media. Text fields, active gestures, dialogs and unfocused windows retain their keyboard protection.

### Split or merge clips

Use the same **Split** command and shortcut in both panes. Notes
that cross the playhead follow **Split MIDI notes** in Settings. Move clips to
another compatible track or new track space in the arrangement. Moves in the
lower editor stay on the displayed track. Hold Shift to bypass grid snapping.

To join MIDI clips with or without gaps, select them and choose **Merge** from the **Clip**
menu or a selected clip’s context menu. Press **Command+J** on macOS or **Ctrl+J**
on Windows and Linux. See [Merge MIDI clips](timeline.md#merge-midi-clips) for limits.
The same command joins [beat patterns with or without gaps](beat-editor.md#merge-beat-patterns).
Select one looped or trimmed MIDI or beat clip to consolidate its visible range
with **Merge**, using the same menus and shortcut.

## Copy clips to new tracks

Duplicating a clip into empty Timeline track space creates a fresh audio or MIDI track. Group paste also creates fresh tracks when needed. New MIDI tracks start with a sine-wave Oscillator and an enabled Amplitude Envelope in Layer 1. Existing destination tracks keep their instruments.

Copies retain the clip's audio or pattern, name, trim, loop, stretch, and color override. Group timing and track gaps stay intact. Release completes a drag; Escape or focus loss cancels it. Moving MIDI clips to new track space retains their instrument. The separate Duplicate track action copies track settings into an empty track.

## Bounce to audio

See [Bounce clips and tracks](../editing/bounce.md) for rendering selected clips
or full tracks to new audio tracks with disabled originals.
