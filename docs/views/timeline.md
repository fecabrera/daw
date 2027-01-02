# Timeline

A narrow gap separates the track headers from the timeline grid. Horizontal
lines continue across the gap below the ruler and between track rows.

Select a track header to focus the track panel. Press Left or Up to select the previous row, or Right or Down to select the next row. The panel scrolls to the selected row. This also works in Instrument and on Mixer strip headers.

## Lower editor

Select an audio, MIDI, or beat clip or track, then click **Timeline Editor**
just above the Effects Lane button in the left toolbar. The lower pane shows
the selected track’s waveform, piano roll, or beat grid while keeping the
arrangement visible above it. Each editor keeps its own scroll position and zoom.
Double-click a clip in the arrangement to open the [Timeline editor](editor.md)
and apply **Fit Clip**, even if the pane is already open.

Drag the divider at the top of the pane up to make the editor taller or down
to give the arrangement more space. Press Escape to cancel a resize. Click the active
Timeline Editor button again to close the pane, or click **Effects Lane** to
switch back to effects. Save the project to keep the editor height for the
next time you open that project, even if the pane is closed when you save.

## Arrangement lanes

The **Markers**, **Tempo** and **Signature** lanes sit below the ruler and above
tracks. They stay visible while tracks scroll vertically. Markers show section
names. Signatures use the same blocks. The Tempo lane is twice as tall and
uses BPM points connected by straight lines.
The playhead line runs from the ruler across the arrangement lanes and tracks.

### Add markers, tempo points, and signatures

Use the **+** button on each lane header to add a section, tempo point or
signature block at the playhead. A new tempo or signature uses the value active
there. If a tempo or signature change already exists at that position, it is
selected. Right-clicking the header offers the same Add action.
Double-click empty lane space to add an event there. A new section appears immediately as **New section**, one bar
long in the active signature. Drag its left or right edge to trim or extend it.
The opposite edge stays fixed. Drag the body to move the complete section.
Section resizing changes only its range; clips stay in place. Double-click
its label to rename it in place. Press Enter to apply; Escape or clicking away
cancels. Double-click a signature event to edit its value.

### Edit tempo points

Hover over an empty part of the Tempo line to preview a point at the snapped
position. Hover over an existing point to highlight it. Double-click empty
Tempo lane space to create a point at the tempo active there. Double-click
an existing point to remove it. You can also select a point and press Delete. Drag up
to increase BPM and down to decrease it in whole-number steps. The transport
BPM control uses the same 1 BPM steps. Hold Shift in either control for slower
movement while keeping those whole-number steps.
Horizontal dragging moves the point in time. The initial drag direction locks
that axis, ignoring small movement on the other axis. Move farther across the
other axis to switch direction; ignored motion does not jump into the value.
Values preview during the gesture
and apply on release; Escape or focus loss cancels. A vertical drag can finish
outside the Tempo lane. The origin point can change BPM but stays at zero and
cannot be deleted. Use a point's **Edit…** context action for numeric entry.

Hold Option (Alt) while dragging a point to create a copy. To create an instant
tempo change, Option-drag up or down without moving horizontally. You can also
drag a point onto another point's position. Two points can share a position
when their BPM values differ. Both points show their BPM labels. The first
point ends the incoming ramp and the second starts the outgoing ramp. The
last point holds its BPM to the end. Release a point at the same position and
BPM as another point to merge them. In the native app, the drag gives haptic
feedback when the points meet.

The edited Tempo curve stays visible while audio prepares. If an edit fails
or is canceled, the lane restores the last confirmed curve.

### Select and resize sections and signatures

Section and signature labels use the unit-header text style. Click to select
one block; Shift-click toggles blocks in the selection. Selected labels become
brighter. Clicking empty lane space clears selection. Selection does not seek
or edit the project. Delete removes the selected blocks in one Undo step.
Right-click a section and choose **Seek here** to seek to it.

Section and signature edges follow clip resize rules. Expanding over a neighbor
trims its covered edge or removes it when fully covered. Drag the dividing line
between touching blocks to move their shared boundary while keeping the pair's
outer edges fixed. Either section can disappear when reduced to zero. The
signature at zero is protected. Start slightly inside the edge to trim only that
block. Selected blocks resize together, using the same requested change.

Signature blocks fill the lane continuously. Each block ends at the next
signature change, and the last extends to the end. Resizing moves the shared
transition; it never leaves an empty gap. Expanding across changes can trim or
remove covered neighbors. The first signature stays at zero. BPM labels use the
standard small-text size.

Release applies the edit. Shift bypasses snapping. Escape, focus loss or release
outside the lane cancels. The tempo and signature at the song origin can change
but cannot move or be deleted. Coincident markers are listed in the context menu.

### Show or hide arrangement lanes

Use the arrangement button at the right of the track toolbar to collapse or
restore the lanes. They start collapsed and use no row. Save or Save As stores
the expanded or collapsed state with the project. Right-click a lane header or
use **View > Arrangement lanes** to choose which lanes to show.

### Timing map playback and compatibility

Tempo changes preserve musical positions for sections, clips and loop endpoints.
Audio clip lengths stay fixed. MIDI notes follow the tempo map, including held
notes across changes. Each signature change begins a new bar without moving
clips or notes. While stopped, the transport tempo and signature controls edit
the event active at the playhead. These controls are read-only during playback.
Maps cannot change during recording. A rejected change leaves the arrangement
unchanged. Projects with older step maps keep their original playback timing.
Each old tempo jump appears as two points at the same position.

Mapped projects require a version of the app that supports timing maps. Older
versions can ignore these events and play the project with a constant tempo.

## Track controls and display

Scroll past the last track to reach the empty drop row above the pinned rows.
Drop a clip there to place it on a new track. Hold a clip near the bottom
edge of the scrolling tracks to reach the drop row during a drag.

### Arm audio and MIDI tracks

Audio and MIDI tracks have an **R** button in its own group after M/S on the same row. A selected Audio track is ready to [record](../editing/audio-recording.md) when no track is armed. Enable R to keep an Audio track armed after you select another track. Enable several tracks to receive live MIDI together. With none enabled, input follows the selected MIDI track; its R label uses Record red on the regular background. See [live MIDI](../instruments/live-midi.md) and [recording](../editing/midi-recording.md).

### Identify and arrange track headers

Timeline arranges audio and MIDI clips on tracks. Use the editor pane for MIDI notes, Instrument for MIDI sounds, and Mixer for track levels. Its horizontal scrollbar floats over the content, like the effects lane’s scrollbar; hover near the bottom of the timeline to reveal and expand it.

Click a track header or a clip-free part of its Timeline lane to select
the track. You can select a beat subtrack, a Return, or Master the same
way. Switching tracks clears the clip selection. If you click elsewhere
and then click the same clip again, you select it without opening its
editor. Click an already selected track header to keep the current clip
selection. Selecting clips across tracks also selects the tracks that
contain them. Click below the track rows
in the Timeline or the track-header column to clear the selection. In Native Preview,
the first click on a Beat or Group row or a clip-free MIDI lane selects
it on release. Double-click a track name to rename it, or double-click a
clip-free MIDI or Beat lane to create a pattern.

Selected tracks use background highlights without a selection outline. Each selected track is highlighted while its musical grid and clips remain visible. Selected track headers use a raised shade; unselected headers retain their normal theme fill.

Audio track headers show a waveform icon; MIDI track headers show a keyboard icon. Master shows a boom box icon. Their names use the same spacing as group headers. Track gain and pan, and Master gain, use compact knobs without text-entry fields. Compact tracks use one row: icon, name, Mute, Solo, then meters. Pan and Gain are hidden in this compact mode, including Master gain. In the expanded layout, the second row places Mute and Solo at the left; Pan then Gain sit at the right, immediately before the level meters. Master uses one row, with its gain knob on the right before the meters when track headers are expanded. Level meter rails align with the top and bottom padding of the other header controls. The Gain arc fills from minimum gain. The Pan arc extends from center toward the current balance. Hover or drag a knob to see its value in the tooltip. Master's meters align with the track meters at the right of the control column. Drag an audio or MIDI icon, track name, or blank header area to move the track. Release applies the move; Escape or focus loss cancels it.

Add and Duplicate sit on the left of the track toolbar. The arrangement toggle
sits on the right. These buttons share the rounded, borderless M/S style.

### Show and select beat subtracks

Click the arrow beside a beat track to show or hide its subtracks. They start collapsed. Subtracks appear inside the parent, with the same indentation and selection style as track groups. Each row has Mute, Solo, Pan, Gain and level meters shared with the beat editor and Instrument. Subtrack names use the same hoverable name buttons as other tracks. A single click selects; double-click the name to rename it. Click a subtrack header to select it; Shift-click selects several. Escape clears subtrack selection. The child timeline lanes stay empty; arrange clips on the parent and edit beat hits in the lower editor pane. The project saves each beat folder’s open/closed state. Expanding or collapsing it supports Undo/Redo, like track groups.

### Mute, solo, and reset level peaks

**M** and **S** share one joined button group with a divider. They remain independent: either or both can be enabled. The same group appears in Instrument, the beat editor, the Tracks panel, and Mixer.

Each L/R meter bar has a held-peak marker. Click either bar or the gap between them to reset both held peaks and the clipping warning. This applies to tracks, groups, Returns and Master. Held levels are shared with Mixer.

### Change track height and layout

Use the **Track height** slider to set track rows from **22 to 126 points**.
The slider snaps at 42, 70, and 98 points. The default is 70 points. Use the
arrow keys for fine adjustments. At 22 points, the header keeps the same name,
Mute, Solo, Record Arm where available, and meters as at 42 points. Clips at
22 points show their titles without waveform or note previews. Drag the upper
half of a clip edge to repeat it or the lower half to trim it.

Below 70 points, the controls share one row. From 70 points, the name moves
above the mix controls. From 98 points in egui, a middle row shows send-level
knobs. Scroll this row horizontally when the knobs do not fit. In egui, the
expand and collapse button switches between 42 and 70 points. Master stays
on one 42-point row. Save the project to retain the track height, horizontal
zoom and scroll positions. These display settings do not change the audio or
add an Undo step.

### Add, duplicate, or bounce tracks

The Tracks header’s Add track (Plus) button opens a dropdown with **Add audio track**, **Add MIDI track**, and **Add beat track**. Choose an item to create and select a new empty track. Opening or dismissing the menu does not add a track.

Use **Track > Add Return** to add a [Return bus](../editing/track-sends.md).
Use **Track > Bounce** to [render selected tracks](../editing/bounce.md).

The Add track and Duplicate track buttons stay available when another pane or non-text control has focus. Duplicate still requires a selected track. Text entry, jobs, dialogs, active gestures, and loss of window focus retain their guards.

### Use shortcuts on tracks and subtracks

Press M to toggle Mute and S to toggle Solo on each selected track. These shortcuts work from any focused pane or control in Timeline, except while you enter text. Dialogs, blocking jobs and active drags still disable them. Release a dragged control before using M/S. Holding a key does not toggle repeatedly.

When beat subtracks are selected in an expanded beat track, M/S toggles each selected subtrack instead of the parent. The group change uses one undo step. Click the beat parent header to return M/S control to the whole track. Mixer uses the same subtrack scope when a beat child strip is selected; selecting its parent returns to whole-track scope.

Right-click a beat subtrack header in the Timeline to rename, duplicate, or
delete that subtrack. Duplicate adds a row below it with the same instrument,
effects, mix, and Stops settings. The new subtrack starts with no beat steps.
Use Command/Ctrl+R to rename one selected subtrack and Command/Ctrl+D to
duplicate the selected subtracks.

Rename (Command/Ctrl+R), Group (Command/Ctrl+G), and Ungroup (Command/Ctrl+Shift+G) also work when another pane or non-text control has focus in Timeline. Text entry, active drags, dialogs and blocking jobs retain their guards. Selection requirements still apply.

Press Escape to clear selected clips or a selected clip time range first. Tracks and Master stay selected. If no clips or clip time range are selected, Escape clears track or Master selection. Text entry, open menus and active gestures take precedence. Holding Escape does not advance through these steps.

Selected Master headers and lanes use the same colors as other selected tracks.

### Toolbar panels

In egui, **Page Frame** is on by default. It applies to the catalog, main workspace, and lower editor or Effects Lane in Timeline, Instrument, and Mixer. Their outer edges meet the toolbars and status bar.
In **Settings > Appearance**, use **Frame width** to set the gap between visible panels from 2 to 20 points and **Page corners** to set their corner radius from 0 to 20 points. Both controls move in 1-point steps. The defaults are 8 points and 10 points. Turn off **Page Frame** to hide the frame. This disables both size controls. Turn the frame on again to use the saved dimensions.

The left toolbar lists **Effects** and **Chords**. The right toolbar runs from the playback toolbar to the status bar, alongside the Timeline and lower pane.

Use the **Return tracks** arrow and **Master track** boom box buttons in the
right toolbar to show or hide the pinned Return rows and Master. The buttons sit
at the bottom, with Returns above Master. Both start enabled. Timeline and
Mixer remember separate choices for the app session. You can also use **View >
Returns** and **View > Master**. Hidden tracks keep processing audio, and their
selection stays unchanged.

The Return and Master toggles stay next to the status bar with the lower pane open or closed.

In the native macOS preview, the title bar groups **Clip Options**, **Track
Mixer**, **Returns**, and **Master** before **Fit Arrangement** and zoom.
Both inspectors open inside the Timeline frame with headers aligned to the
ruler and track toolbar. Scroll the pinned Return
bank independently above Master. Drag its top divider to resize it or drag
Return headers to change their order.

Each view retains its own upper left toolbar panel choice for the app session. Opening a panel closes the other upper panels in that view. Switching views restores that view's choice, including a closed panel. The left toolbar stays available when its panels are closed.

## Import and arrange

### Import and move clips

1. Add an audio or MIDI track from the Track menu or the Tracks header.
2. Use Clip > Import clip for WAV, MP3, AAC, or Opus audio, or drop a supported audio file on an audio track. Dropping into empty Timeline space creates a new audio track.
3. Drag a clip header to move it. Hold Option on macOS or Ctrl on Windows/Linux to copy it.
4. Release to apply the change. Escape or focus loss cancels an active gesture.

### Placement and track type limits

Moves and copies take priority over destination clips. Covered neighbors are trimmed, split, or removed. The preview shows those changes before release. Shift bypasses grid snapping.

Audio clips can move or copy only to audio tracks; MIDI clips can move or copy only to MIDI tracks. This applies over both track headers and timeline lanes. An incompatible destination shows the invalid-action cursor. Releasing there rejects the entire selected group without an error dialog. Continue dragging to a compatible track to complete the move or copy.

Group buses cannot hold clips: dragging onto a bus shows an invalid-action cursor, and releasing there keeps all dragged clips unchanged. Drop clips onto child tracks.

Audio file drags over MIDI tracks or group buses show the invalid-action cursor. Drops there are ignored without an error dialog. Drop audio files onto audio tracks or empty Timeline space instead.

On macOS, the Finder drop preview gives haptic feedback when it reaches a
new snap target. Hold Shift during the drag for free placement.

## Supported imports

Import mono or stereo WAV, MP3, AAC-LC, or Opus clips. AAC-LC can use `.aac` (ADTS),
`.m4a`, or `.mp4` containers. Opus uses Ogg `.opus` or `.ogg` files.
WAV supports PCM16, PCM24, and float32. Audio is converted to the project processing rate, and its waveform is prepared before
the clip is added. The original recording remains unchanged and must remain
available when reopening the project.

HE-AAC, protected audio, other codecs inside MP4 files, and files with more than
two channels are unsupported. Opus supports one mono/stereo stream
with the standard channel mapping (family 0); chained or multiplexed streams
and Ogg Vorbis are unsupported. Recorder files without a final end marker can
load if they end on a complete page. A rejected import leaves the arrangement intact.
M4A/MP4 imports reject metadata above 8 MiB or a single compressed packet above
16 MiB. Malformed table sizes and out-of-file packets return an import error.
Re-encode files that exceed these limits; the failed import leaves the project unchanged.

MP3 encoder delay and padding are removed when the file provides that information.
Opus imports remove encoder delay and end padding and apply the header output gain.
AAC files can retain encoder padding, so their clip length can be slightly longer
than the original uncompressed recording.

## Add chords

### Place a chord by dragging

1. Open **Chords** with the piano button in the left toolbar.
2. Expand a note folder, or choose a root note in the header to show only that note’s chords. **All notes** restores all 12 roots. Sharp names also cover their flat equivalents.
3. Drag a chord onto a MIDI track. Drop below the tracks to create a new MIDI track. A drop on a track header starts at frame zero.
4. Follow the preview of the chord’s name, notes, and one-bar bounds. Covered clips preview their remaining ranges. Release to apply the placement. Hold Shift to bypass grid snapping; Escape or loss of window focus cancels.

Each chord is one 4/4 bar at the project tempo. Its notes sound together for the full bar, with roots from C4 through B4 and velocity 100. The catalog includes major, minor, diminished, augmented, sus2, sus4, major sixth, minor sixth, dominant seventh, major seventh, minor seventh, and half-diminished seventh chords. Double-click the resulting clip to edit its notes in the lower pane.

### Audition and insert from the catalog

Select a MIDI track, then click a chord or select it with Up/Down to hear it through that track’s instrument and effects. A new selection replaces the previous preview. The preview lasts one bar, up to eight seconds, with up to one second for release and effect tails. Track, group, and Master mix controls apply; other tracks’ Solo settings do not block the preview. Empty instruments and muted tracks remain silent. Audition does not insert notes, move the playhead, or change the project. Stop or Escape cancels it; changing tracks, leaving Chords, or losing window focus also stops it. Sample-based instruments may need a short preparation delay.

Double-click a chord to insert it at the playhead on the selected MIDI track. Enter inserts the selected chords there in catalog order, one after another. These actions require a selected MIDI track and keep the playhead in place. Shift-click selects several chords; dragging one selected chord places the whole selection in order.

With catalog focus, Up/Down navigates visible rows. Shift+Up/Down extends or reduces the chord selection. Enter opens or closes a focused note folder, or inserts selected chords when a chord row has focus. Escape clears catalog selection and follows Timeline’s normal track/clip selection behavior.

Chords use the normal clip overwrite rules and Undo/Redo. Audio and group tracks reject chord drops. Catalog browsing and filtering do not change the project; inserted chords save as ordinary MIDI patterns. On playback, a newly created MIDI track uses its default sine-wave Oscillator.

## Navigate and play

### Transport and seeking

Use [Seek mode](../projects/README.md#seek-mode) to choose how playback starts
from a selected position or jumps when you click or drag the ruler. Fast
starts fresh at the destination. Exact reconstructs the notes and effect
tails you would hear in continuous playback.

The egui toolbar groups the elapsed time and bars and beats readouts in one
capsule. The time signature and Tempo share a separate capsule. Its background stays the
same during playback. Pause or stop to edit either value.

Play, Stop and Loop are separate standard buttons. They use the standard hover highlight and keep their green, red and gold active colors.

Playback can start anywhere, including an empty project or silence after the last clip. It continues until you pause or stop. With Loop enabled, it repeats the selected range. Export duration still ends at the last clip.

Press Space to play or pause from any view, pane, or focused control. Text fields take precedence: Space inserts a space while you edit text. Holding Space does not toggle playback repeatedly. Dialogs and blocking background jobs still disable the shortcut.

Seeking and editing notes during playback keep the current audio and playhead running while the change is prepared. A seek then fades to the requested position. A note edit takes effect at the current playback position, without pausing or returning to an earlier position. Changes to effect latency use the same continuous playback behavior.

Recently prepared positions use cached sound state for faster seeks. The first seek, a seek outside the cached range, or a seek after a project edit can still require history reconstruction. This can delay when a change becomes audible. Rapid changes replace pending changes. Pause stops the active audio even while a seek or edit is being prepared; ordinary pause and resume retain the current sound state.

You can change Mute, Solo, Pan, or Gain immediately after Pause or Stop. The
arrangement fades out and stays silent while the mix updates. After Pause, the
playhead holds the position where playback paused.

### Tempo and metronome

The transport toolbar groups **Metronome**, **time signature**, and **Tempo**, in that order, after a divider. Set the **time signature** between Metronome and Tempo. It starts at **4/4**. Drag the upper number up or down in steps of one to change beats per bar. Drag the lower number through **2, 3, 4, 6, 8, 12, 16** to change the beat note value. Double-click either number, type an integer from **1 to 65,535**, and press Enter. The text field keeps the displayed number’s width; longer input scrolls inside it. Escape or clicking elsewhere cancels text entry. The ruler and grid update during the drag. Release to apply the value to the project; Escape or loss of window focus cancels the drag.

The signature is saved with the project and supports Undo/Redo. It updates bar/beat positions, rulers, grids, snapping, and the metronome. Tempo stays in quarter notes per minute. Clips, notes, the playhead, and the loop range keep their exact timing. Existing pattern lengths and source duration settings keep their original durations.

Use **Metronome**, immediately before the time signature, to hear a click on each
beat during playback. A higher click marks the first beat of each bar. In 6/8, it plays six eighth-note clicks per bar. It
follows the project tempo and playhead through seeks and loops, and fades out
when playback pauses or stops. The button uses the standard idle and hover appearance, with a gold active
background. It starts off and remembers its choice
for the app session. It does not change the saved project. The click is a playback
aid; exports retain the project mix.

### Loop playback

The ruler uses the saved time signature, with bars and beats counted from 1. In dark mode, labels outside the loop range use light text. Text on the enabled loop highlight uses dark text for contrast. Click to set the playhead. New projects start with bar 1 selected and Loop off. Use Loop or press Command+L on macOS or Ctrl+L on Windows and Linux to toggle looping. Drag the selection band or an endpoint in the Selection readout to preview a different range. Release the pointer to apply the range during playback. Changing tempo keeps clip starts and the loop range at their musical positions. Audio clip duration stays unchanged; MIDI and beat timing follow tempo.

Click the loop band or either handle in the Timeline, Audio, MIDI, or Beat
ruler to toggle loop playback. Click the lower ruler band to seek. Drag a
handle to resize the loop or drag the band to move it.

At a transport loop boundary, MIDI and beat releases and one-shot samples
continue into the next iteration. Audio clips repeat only the selected loop
region. Track, group and Master effect tails continue across the boundary.

### Zoom and scroll

Use **Fit all clips**, immediately left of the playback toolbar’s zoom control, to show every clip across all tracks. It fits from the earliest clip start to the latest clip end, including gaps. The button is disabled when there are no clips. It changes only the view.

The egui toolbar groups track height and horizontal zoom in one capsule beside Fit all clips.

Horizontal scrolling moves the timeline while track controls stay fixed. Pinch zoom keeps the pointer's time in place where possible. Double-click a clip to open it in the [Timeline editor](editor.md).

Pan or zoom over the Markers, Tempo, and Signature lanes to navigate the
same Timeline view. Vertical scrolling moves track headers and clips together
while the arrangement lanes stay pinned.

On iPad, drag a clip to move it. Swipe through empty space in the clip lanes to pan. Pinch with two fingers to zoom time around their midpoint.

During playback and recording, Timeline scrolls horizontally when the
playhead nears the right edge. Manual scrolling or zooming takes priority.
Follow resumes once the playhead is back in view with room to move, or
when you restart playback.

## Clip menu

Use [Normalize gain](../editing/normalize-gain.md) to set each selected audio clip’s peak or loudness level before effects.

Open **Clip** in the macOS menu bar or the Windows/Linux application menu. Its actions have four groups, separated by lines:

- **Import clip**, **Add MIDI pattern**.
- **Split**, **Merge**, **Bounce**.
- **Separate stems**, **Normalize**, **Reverse**.
- **Edit**, **Disable** or **Enable**, **Delete**.

Choose **Add MIDI pattern** with a MIDI track selected to place a new pattern at the playhead. It follows the same placement rules as other new clips: covered clips are trimmed, split, or removed. Undo restores the previous arrangement. Import clip accepts WAV, MP3, AAC-LC, and Opus audio. Use Command+Shift+I on macOS or Ctrl+Shift+I on Windows/Linux to import a clip.

Edit, Disable and Separate stems use the primary selected clip. Disable changes to **Enable** for a disabled clip. Delete removes all selected clips. Split acts on selected clips that cross the playhead. The Separate stems action requires an audio clip in Timeline and a validated model.

Right-click a clip to open its context menu. **Edit**, **Disable** or **Enable**,
and **Separate stems** use the clicked clip. **Split**, **Merge**, **Bounce**,
**Normalize**, **Reverse**, and **Delete** use the selected group when the
clicked clip belongs to it. Otherwise they use the clicked clip. See
[audio merging](#merge-audio-clips), [MIDI merging](#merge-midi-clips),
[beat merging](beat-editor.md#merge-beat-patterns), and
[Normalize gain](../editing/normalize-gain.md).
In the MIDI Editor, use **Velocity** in MIDI Options to adjust selected notes.
With no notes selected, it sets the velocity of new notes. Clicking a note
also picks up its velocity for drawing. The MIDI and Beat headphone buttons
share one audition setting.

Choose **Reverse** from the **Clip** menu or an audio clip's context menu. It plays the audible slice of each selected audio clip backward, including its trims, time stretch, and repeats. Clip position, duration, transpose, and timeline fades stay in place. Reverse again to restore the original direction, or use Undo to revert the edit.

## Select and edit clips

### Select clips

Clip headers use the saved clip color, or the track color if the clip has no
override. The grid is visible through the tinted body. Selected clips use a
thicker accent outline. At a crossfade, the visual boundary follows the owning
clip’s fade endpoint.

The Audio Editor uses the same rounded outline and tinted title. Stereo clips
show a divider between the two waveform channels. Repeated sections use a
muted tint and waveform. The outline surrounds the full clip in both
selection states.

Click a clip to select it. Shift-click toggles group membership. Drag from
empty space to draw a selection rectangle. Each clip stays highlighted while
the rectangle touches it. Release to select the highlighted clips and their
tracks. Shift-drag toggles those clips against the starting selection.
Press Escape during the drag to restore the starting selection.

On iPad, tap a clip to select it. Hold a finger in the clip lanes for 0.2 seconds, then drag to select the clips inside the box.

### Select and edit a time range

Hold Command on macOS, or Ctrl on Windows and Linux, and drag across the
arrangement to select a time range in every track lane the drag crosses.
The crosshair marks range selection. A range can include part of a clip,
several clips, and silence. Drag inside the range to move its contents.
Hold Option on macOS, or Ctrl on Windows and Linux, while moving to
duplicate the range. On Windows and Linux, Ctrl-drag outside the range
starts a new selection, and Ctrl-drag on a clip edge stretches the clip.
Copy with Command+C or Ctrl+C and paste at the playhead. The copy keeps the
gaps and any leading silence. Delete or Backspace removes the selected
time. Opening the lower editor with its toggle keeps the range selected.
Shift bypasses grid snapping. Escape or a click outside the range clears it.

The pointer shows a forbidden symbol over incompatible targets. Releasing there cancels the whole move or copy and retains the clips, selected range and Undo history.

On macOS, hold Command over a clip edge to see the time range crosshair
before you drag, including at the start of a track.

### Trim, repeat, or stretch clips

Drag a waveform edge to trim. Drag a header edge to repeat the current range. Hold the copy/stretch modifier while dragging an edge to [stretch duration](../audio/time-stretch.md). Group edits preserve relative timing and apply together. Drag the dividing line between touching waveforms to move their shared boundary while keeping their outer endpoints fixed.

MIDI trims retain hidden notes and complete note lengths. Drag an edge back to
restore them; expansion beyond the source adds empty space. Saving and reopening
retain those hidden notes. **Merge** consolidates only the visible range when
you want a new pattern without the hidden content.

### Cut, copy, paste and select all clips

Cut with Command+X on macOS or Ctrl+X on Windows/Linux. Copy with Command+C
or Ctrl+C. Paste with Command+V or Ctrl+V at the playhead on the selected
track. Pasting multiple clips preserves their relative timing and track gaps.
Pasted clips keep their source content, trim, repeats, stretch, and color
override. One Undo restores all the clips removed by Cut.

Click the Timeline clip area to focus it. Press Command+A on macOS or Ctrl+A
on Windows/Linux to select every clip, including clips outside the visible
area.

### Split at the playhead

Choose **Clip > Split** or press Command+T on macOS or Ctrl+T on Windows/Linux to split selected clips at the playhead. It is disabled when no clip is selected, when the playhead is not inside a selected clip, and in Mixer and Instrument. If several clips are selected, every selected clip that crosses the playhead is split together. The original clip ends at the playhead and a new clip starts there. Audio keeps its recording, trim, loop, and stretch. Right-click a clip and choose **Split** to split that clip, or the whole selection when the clicked clip is selected.

MIDI notes that cross the playhead follow Settings > MIDI > Split MIDI notes. Split into two is the default: the note becomes two notes. Preserve first keeps the part before the playhead on the original clip and does not continue it. The choice is saved on this computer, not in the project. Undo restores both pieces in one step. If a looping MIDI clip needs note rewriting, one split operation can unfold up to 4,096 note occurrences across the selection. A larger operation reports an error and leaves the project unchanged. Shorten the looping clips before retrying. Splitting between notes does not have this limit.

### Place clips on new tracks

Duplicating into new track space creates fresh track defaults. Group paste also creates fresh tracks when needed and preserves gaps between tracks. A new MIDI track starts with a sine-wave Oscillator and an enabled Amplitude Envelope in Layer 1. Existing destination tracks keep their settings. Moving MIDI clips to new track space retains their instrument.

### Disable and enable clips

Choose **Enable** or **Disable** from the Clip menu to apply that state to all selected clips. If the selection contains both states, the primary clip determines which action the menu shows. In a context menu, the clicked clip determines the action. Right-click a selected clip to edit the selection, or right-click an unselected clip to edit that clip alone. One Undo restores the previous state of every affected clip.

A disabled clip is silent. Its header and content turn neutral grey, and its translucent body shows the grid underneath in the Timeline and its editor pane.

## Merge audio clips

### Merge a selection or consolidate one clip

Select audio clips on one track and choose **Merge** from the **Clip** menu or a
selected clip's context menu. Press **Command+J** on macOS or **Ctrl+J** on Windows
and Linux for the same command. It works in Timeline and its editor pane.

Clips can touch or have gaps. The result keeps their outer bounds, silent gaps,
gain, fades, stretch, transpose, channel settings and enabled states. Settings
can differ between clips. Select intervening clips too; Merge cannot cover an
unselected clip. Track effects, mixing and routing remain live. Merged bounced
clips retain their captured Pre sends and sidechain feeds through further merges
and clip edits.

The result keeps the first clip's name and color and becomes the selected clip.
Undo restores the original clips in one step. You can also consolidate one
trimmed or looped audio clip. Merging an unchanged complete result again makes
no edit.

### Preparation and source limits

Preparation runs in the background. Failure or cancellation keeps the original
arrangement. The merged clip still needs its original recordings. Use
[Collect sources](../projects/README.md#collect-project-sources) before moving the project
without them. Very complex merges or later operations that need too much
continuous audio report a preparation error; shorten the selection and retry.
Trimming or splitting a merged source can need continuous preparation, where
long silent gaps also count toward the limit.

## Merge MIDI clips

### Merge several MIDI clips

Select two or more MIDI clips on the same track. They can touch or have gaps. Choose **Merge**
from the **Clip** menu or a selected clip's context menu. You can also press
**Command+J** on macOS or **Ctrl+J** on Windows and Linux. The result spans the first selected clip's start to the last selected
clip's end. Gaps remain silent; later notes keep their timeline positions.
Select any intervening clips too: Merge cannot cover an unselected clip.

### Rebuild one trimmed or looped MIDI clip

You can also select one MIDI clip, including a looped or trimmed clip, and use
**Merge**. This rebuilds only its visible notes in one unlooped pattern. Notes
outside the trimmed range stay in the original source. The clip keeps its start,
length, name and color; its source offset resets to zero. Undo restores the trim
and loop.

### MIDI merge requirements and limits

The clips must have matching gain, transpose, enabled state and channel settings.
Merge creates one clip with the first clip's name and color. It keeps the visible
notes, including trimmed and repeated sections, in one unlooped pattern. Notes
remain separate at the old clip boundaries. Source patterns stay unchanged.
The merged clip is selected. Undo restores the original clips in one step.

One merge can contain up to 4,096 visible note occurrences. A larger operation
reports an error and leaves the clips unchanged. Shorten the selection before
retrying.

Beat patterns also support **Merge** with the same command and shortcut. See
[Merge beat patterns](beat-editor.md#merge-beat-patterns) for grid and length limits.

## Fades and crossfades

### Use eligible fade and crossfade handles

Hold Option on macOS or Ctrl on Windows/Linux before dragging an edge to
stretch. While held, fade and crossfade handles and midpoint controls are hidden
and disabled in Timeline and its editor pane. A fade drag already in progress keeps its
gesture until release or cancellation.

Audio clips have square fade handles in the strip between the name header and
waveform. Drag the left or right handle inward to create a fade. Drag it outward
to crossfade with the adjacent audio clip. The join stays at the same timeline
position; the blend uses original audio beyond the trimmed edge. Crossfades
require touching clips with matching mono/stereo layouts. Either or both clips
can loop. A looped clip continues its repeat range and phase through the blend,
including its usual loop-seam fades. A non-looped clip needs unused source audio
beyond the edge that extends into its neighbor. Gaps, muted clips and unavailable
source audio prevent a blend.

### Adjust curves with the pointer

A circle on each curve controls its shape. Drag it horizontally to change its
position within the fade, or vertically to change its level. Neither changes
the fade duration. The S-curve starts at the top of its square handle. Handles
and midpoint controls have transparent bodies with dark borders. Hover over a
fade or crossfade to show its dark curves and vertical guides. The curves also
appear while you drag a fade control. The shading stays visible and meets the
header. Hover anywhere on a clip to show its fade handles and midpoint controls. Clicking a
crossover selects the clip whose header and waveform extend across it. The owning clip’s header and source waveform extend into the neighboring clip
through the overlap region. The original side between the curves keeps its normal brightness. The extended
side between the curves receives two layers of shading; the upper and lower
regions receive one layer.
Drag the crossing point vertically to change the gain where the curves meet, or horizontally to change its time. Raising the crossing can increase the transition level; lowering it can reduce it. Both waveforms keep their colors. Their heights follow the fade curves, including while you drag a handle. Ordinary fades also reduce the displayed waveform height toward silence. Audio waveform bodies and crossfade headers have no extra border;
selected clips keep their lighter header color across the full visible crossfade. Clip
timing stays unchanged. The guide for an ordinary fade marks the fade-in end
or fade-out start. A crossfade has a guide at each edge.
Release commits the change; Escape or loss of window focus cancels. When the dragged clip is selected, these controls edit all selected audio clips.
An unselected clip starts a new selection. Duration drags apply the same time
change to each clip. Midpoint drags apply the same gain and normalized-position
change, preserving relative settings. Each clip stops at its own limits; clips
without a usable adjacent source cannot crossfade. MIDI and beat clips are skipped.
The whole group previews before release and commits as one Undo step. Header looping, waveform trimming and
shared-boundary trimming keep their existing gestures outside the fade handles.

### Set fades in Clip settings

For selected audio clips, **Fade in** and **Fade out** each have a card below
**General**. Labels appear on the left and values on the right. Each card contains Mode (Fade/Crossfade),
Duration in milliseconds, Shape and Position. The Mode selector fills the value
column. Drag numeric values up or down, hold Shift for finer adjustment, or
double-click to type a value. Shape sets the control point level from −70% to +70%; Position sets
its horizontal location from 15% to 85% between the clip edge and duration handle.
Shape 0% with Position 50% gives a balanced S-curve. These settings and the curve
handles edit the same values. For a group, the settings show one selected audio
clip as the reference. Duration, Shape and Position changes apply relative to
each clip's existing value; Mode applies the chosen mode to the selected audio
clips. Each clip retains its own source and duration limits. Fade duration is bounded by the clip. Crossfade duration is bounded by half
each adjacent clip and, for a non-looped owner, the available source audio. Zero duration
keeps the automatic 5 ms anti-click fade. A crossfade replaces the corresponding
neighbor boundary fade. If editing removes an eligible join, its crossfade
becomes inactive and the automatic boundary fade applies.

### Save and reuse fades

Older saved control points outside these ranges are clamped when the project
opens. Fades save with the project, support Undo/Redo, and sound the same in playback
and export. Copies retain their settings; trims and splits retain settings with
durations limited to the surviving clip. Stretch and project-rate changes scale
the saved durations. Loop seams retain their automatic anti-click fades.

## Clip settings

In Timeline, use the headphone-file button in the right toolbar to open Clip settings beside it. The panel can stay open with any catalog on the left. The Components catalog is visible with its controls disabled in Timeline. Closing the inspector gives its space back to the timeline. The inspector panel ends above the lower pane. The toolbar continues to the status bar. Leaving Timeline closes this panel and discards any unconfirmed text. Close the right inspector to use the same audio controls under **Clip options** in the [Timeline editor](editor.md).

### Set channels and polarity

Clip settings groups related fields in **General**, **Fade in**, and **Fade out**
cards. For audio clips, **Channels** and **Polarity** are in General, below
Transpose. The joined **L** and **R** buttons independently enable the
left and right playback channels; both start enabled. The small **Invert**
checkbox beside them swaps the left and right audio signals before these channel
controls. It starts unchecked. Turning
both channels off silences the clip. Mono recordings still
use these controls for the left and right playback outputs. The separate small **Polarity > Invert** checkbox flips the
polarity of both channels; it starts unchecked. It does not reverse audio in time.
These settings affect playback and export without changing the recording.
For a group, a toggle is on when all selected audio clips have it on. Clicking
an off or mixed toggle enables it for all; clicking an on toggle disables it for
all. MIDI and beat clips are skipped. Changes support Undo/Redo and save with the
project. The waveform continues to show the source audio.

### Edit name, gain, and transpose

Select a clip to edit its name, gain, and transpose. The source row shows the audio file name, or MIDI pattern for a MIDI clip. These rows use the smaller catalog text, and the values are aligned to the left. The source is dimmed because it cannot be edited. A long name is shortened with an ellipsis; hover the source to see the full path. Gain is shown in dB, from silence (−∞ dB) to +60 dB, for example 0.0 dB. Transpose is shown in semitones, from −48 to +48, for example 0 semitones.

Drag gain up or down in steps of 0.1 dB. Drag transpose up or down in steps of 1 semitone. Hold Shift while dragging for a finer adjustment: 0.01 dB, or 0.1 semitone. A sideways drag does not change the value. Dragging up from silence starts at −60 dB.

Double-click the name, gain, or transpose to type a value, as with the tempo label. Enter saves it. Escape, or clicking away, restores the previous value. With no clip selected, the fields stay unavailable.

Gain changes the clip's level before the track level. Transpose shifts MIDI notes while they play and leaves the written pattern unchanged. A note that would fall below MIDI note 0 or above 127 plays at that nearest note. Audio transpose changes playback pitch while keeping the clip duration and original recording unchanged. It uses the project's selected [stretch engine](../audio/time-stretch.md#choose-an-engine). For audio, dragging previews the value and releasing starts preparation; Escape cancels the drag. Playback continues with the previous audio until preparation succeeds. Cancel or failure keeps the previous value and audio.

If the selection contains audio, Transpose is unavailable while project audio is preparing or paused. After a preparation error, use Retry and wait for completion before transposing audio. Name, Gain and MIDI-only Transpose remain available.

### Adjust a selection of clips

When several clips are selected, Name and Source are disabled and show “Multiple clips selected”, even when they match. Gain stays editable. Transpose follows the audio-readiness guard above. Each shows the shared value, or “Multiple values” if the selected clips differ. Dragging applies the same change to each clip, preserving their differences across tracks. For example, raising clips at 0 dB and −6 dB by 1 dB gives 1 dB and −5 dB. Movement stops for the whole group when any clip reaches a limit. Typed values set the same value on every selected clip. Undo restores the whole group in one step.

While dragging multiple clips, the label shows only the signed change applied so far, for example “+1.00 dB” or “−2 semitones”. This also applies when the clips start with equal values. The change stops increasing at a group limit. Gain shows two decimal places so fine adjustments remain visible. Releasing the drag restores “Multiple values” for differing values, or the shared value when they match.

Silent clips stay silent when selected with audible clips. The audible clips receive the gain change. If all selected clips are silent, dragging up raises them together from −60 dB, using the usual steps.

If any selected clip contains audio, transpose previews for the whole group until release. All selected clips, including MIDI clips, change together after preparation succeeds. Failure or cancellation keeps the previous settings and audio for the whole group. Changing the selection cancels an unconfirmed text edit or transpose preview.

### Source tempo

The **Source tempo** row below **Source** estimates the BPM of the original
audio. Clips that share one source show the same estimate even if you trim,
stretch, or repeat them. The estimate leaves project tempo and clip timing
unchanged.

Analysis starts in the background when the row is visible. For long recordings,
it samples the start, middle, and end. The detector can measure a pulse from
recurring changes in the audio, including changes in notes or vocal tone when
attacks are soft. When both half and double interpretations fit, the row shows
the supported BPM closest to 100. If competing tempos remain after the
detector checks the audio, it shows **Ambiguous tempo**. If the rhythm is
too weak, it shows **Tempo unavailable**.

For a complete loop, the detector can use its length to suggest a tempo when
the audio supports it. In a percussion loop with competing tempos, it can use
repeated attacks to confirm one tempo. Select clips that share a single audio
source to see one result.

## Track Mixer

Use the sliders button in the right toolbar, or **View > Track Mixer**, to show
the selected track and its parent bus side by side. The parent is the immediate
track group, or Master for a top-level track. The panel follows the current track
when several tracks are selected. Selecting Master shows only its strip. The Track mixer title stays visible above the strips, including when you scroll their controls.

Use the same gain, pan, mute, solo, sends and meters as in [Mixer](mixer.md).
Controls affect the strip shown without changing track selection. Scroll the
panel when its controls do not fit. With no track selected, select a track to
show its controls.

Track Mixer and Clip Settings share the right sidebar. Opening one closes the
other. The left catalog can stay open. Track Mixer starts closed and remembers
its visibility while you switch views during the app session.

## Track groups

Select track headers and choose **Track > Group** to create a shared processing bus. Group and Master labels align left. Use the borderless group arrow to hide or show children. Drag tracks into a group, or move the complete group from its name or blank header area. See [Track groups](../editing/track-groups.md) for routing, shared effects, and Ungroup.

## Add effects

The lower **Effects Lane** header shows the selected track, group, or Master. When no track is selected, the lane is empty and **Add Effect** is unavailable. Use **Add Effect** in the header to open the catalog menu, or **Close Effects Lane** to return the space to the Timeline. In the cross-platform app, the compact button in the header controls the lane height. The effect chain scrolls independently below the header.

Select a track, group, or Master, then use the [Effects catalog](instrument.md#effects). Browse EQ, Filters, Dynamics, Distortion, Imaging, Reverb, and Analysis. Double-click an effect, select effects and press Enter, or drag them into the effects lane. Click a folder to hide or show its entries.

In the native macOS app, translucent effects follow the pointer above the
chain during a catalog drag. The gap between installed effects shows where
the new effects will land. Hold the pointer near a lane edge to scroll.
On a compatible trackpad, knobs with preset choices or stepped values give
a haptic tick when their value changes.

Drag a knob to preview its value and hear compatible parameter changes
during playback. Curves, band thresholds, and crossover lines follow the
relevant knobs as you drag. Release to apply one Undo step, or press
Escape to restore the original value and sound.

Drag an installed effect header from the effects lane onto another track’s header or clip lane to append it to that track’s effects. Audio tracks, MIDI tracks, and groups accept effects. Drop onto the fixed Master block to append effects to Master. Shift-click effects in the same lane first to move them together in chain order. Hold Option on macOS or Ctrl on Windows/Linux to copy the group. The modifier at release determines the action. The target row has an outline during a valid drag. Release to apply the change, or press Escape to cancel.

A drop selects the destination track or Master and the transferred effects. Effects that use modulation sources from another track show a forbidden cursor and reject the whole group without changing either chain. Master cannot use track modulation sources. Remove incompatible source assignments before transferring effects.

In the native macOS app, drag the vertical title of any selected effect to
carry the whole selection. Drop onto a track row in Timeline or a channel
strip in Mixer to append it. The destination highlights when it can accept
every effect. One Undo restores both chains after a move.

### Edit effects on their plots

In the native macOS Effects Lane, hover over a handle to see its values.
Click the handle to select it, or click away to clear the selection.
Drag to preview the curve, knobs, and sound. Release to apply one Undo
step. Press Escape to cancel. Hold Shift for fine adjustment.

- Drag a 3-band EQ or Multiband EQ point to change frequency or gain.
  On points that support both, the first movement selects the axis. Move
  at least 12 points across the other axis to switch. Hold Command
  to adjust Q where available. Mid on 3-band EQ moves vertically.
- Drag a Compressor or Expander handle horizontally to change threshold
  and vertically to change ratio. Hold Command for ratio only or Option
  for threshold only. The same controls apply in Multiband Compressor's
  individual band curves.
- In Multiband Compressor's spectrum view, drag a vertical crossover
  line left or right. Drag a band's horizontal threshold line or its
  round handle up or down.

During playback, Multiband EQ and Multiband Compressor each show a live
output spectrum. Both plots update together when visible, including when
they appear in different Effects Lanes.

## Stem separation

Right-click an audio clip and choose **Stem-separation** to create a group with aligned Drums, Bass, Other, and Vocals tracks. The original stays in place, disabled. Select local models in Settings first. Unsaved projects use temporary stem storage until the first save. See [Stem separation](../audio/stem-separation.md) for setup, progress, cancellation, and file storage.

## Bounce to audio

Use [Bounce clips or Bounce tracks](../editing/bounce.md) to bake sound to new
audio tracks while retaining disabled originals. The progress dialog closes
automatically on success or cancellation. Editing remains disabled until the
result is ready or cleanup is complete; errors remain open with details.
