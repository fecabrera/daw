# Beat tracks and step editor

Use beat tracks to build rhythms from independently configured instruments. Mixer shows the parent beat track and expandable subtrack strips. Use the parent for whole-beat controls and each child for its gain, pan, Mute, Solo and its own Effects Lane. You can place that parent inside a [project track group](../editing/track-groups.md).

## Create a beat

### Set up a beat track and pattern

1. Choose **Add beat track** from the Track menu, the Tracks panel Plus menu, or its empty-space context menu.
2. Double-click empty space on that track to create a pattern. Double-click the clip to open the Beat Editor and fit the pattern to the step grid.
3. Click the **Plus** button in the Timeline editor’s **Beat subtracks** header, or choose **Add subtrack** from the Track menu with a beat selected. You can also right-click the beat parent and choose **Add subtrack**. New subtracks start with an empty source layer.
4. Switch to Instrument, open **Tracks**, and select the subtrack. Add Oscillator, Sampler or Granulizer to its layer through the shared component catalog. Each subtrack is an instrument; there is no audio/MIDI type choice.
5. Return to the beat editor pane in Timeline. Click a step to toggle it, or drag across several steps to edit them together. Press Play to hear the pattern.

### View a pattern in the editor

While the pane is open, select a beat clip in the arrangement. The grid starts
at the clip’s visible start and hides parts removed by trimming. For a looped
clip, the grid repeats the loop section through the clip end. Full-color steps
are editable. Faded copies show the other passes and update when you edit a step.
The playhead follows the pass that is playing. Subtrack controls and audition
buttons remain available without a clip selected.

## Load an audio sample

### Drop a file or clip onto a subtrack

Drag one audio file or audio clip onto a subtrack row in the Timeline or Beat
Editor. Expand the parent beat track to show its subtracks in the Timeline.
To drop an audio clip into the Beat Editor, open the editor for the destination
beat track, then drag the audio clip from the arrangement. The Beat Editor stays
visible during the drag and after you drop the clip there.

### How the Sampler uses the drop

The drop loads the first layer’s Sampler or replaces that layer’s source with
a Sampler. A file uses its full recording. A clip uses its visible source
range, and the original clip stays in place. The beat pattern keeps its
existing steps.

## Grid and hit controls

### Clip length and subdivision

Patterns share one grid across all subtracks. **Clip length** uses the transport’s musical-position display, with duration counts starting at zero: `0001.00` means one bar and `0000.02` means two beats. It follows the project time signature, trimming, stretching and repetitions. Drag the bar or beat section up or down to adjust it; hold Shift for slower adjustment. Release to apply, or press Escape to cancel. The tooltip shows the exact duration in seconds and samples, including fractions smaller than one beat.

Use the lower editor's topbar to adjust the clip length and step resolution.

Unlooped sources support up to 16 bars before stretch; stretched and looped clips
can have longer visible durations. **Subdivision** shows each source step’s length
relative to the current time signature. In 4/4 the choices are 1/4, 1/8, 1/16 and
1/32 bar. Clip stretch does not change the source grid or these captions. New
sources have a four-quarter-note span with sixteenth-note steps. Changing the
time signature updates beat grouping and fractions without moving hits.
A shorter source length or coarser subdivision keeps hidden steps stored.
Expand the source or restore the finer subdivision to reveal those steps at
their original positions and velocities.

### Add hits and change velocity

In the native macOS Beat Editor, the toolbar starts with **On/Off** and
**Velocity**, followed by **Clip length** and **Resolution**. After the divider,
**Edit** comes before the audition button and applies to whole clips. The Resolution labels,
beat gaps, and lower ruler follow the time signature at the playhead.

Choose a mode with the two toolbar buttons. A neutral highlight marks the
selected mode. Enabled steps use the current accent color.

- **On/Off** toggles the step you press and every step you drag across. Each step changes once per drag. New hits start at velocity 100.
- **Velocity** sets velocity by where you press or drag inside a step. The top of the tile is 127 and the bottom is 1. Press or drag over an empty step to add a hit, or over a filled step to change its velocity. The inset accent fill rises from the bottom of the tinted tile to show the level. Wider tiles also show the number.

The vertical resize cursor appears when you hover over or drag a step in
Velocity mode. In either mode,
release to apply the stroke as one undoable edit, or press Escape to cancel.
With the headphones button on, the editor previews an added hit at its velocity
when you release.

Right-click an enabled step to change velocity from 1 to 127. Drag the value, or click it, type a number and press Enter. The menu stays open while you edit.

### Trigger pitch and playback

Right-click a subtrack header to set **Trigger pitch**. Its right-aligned value shows a note such as C4 or D3#. Drag to change it in semitones, or click and type a note; D#3 is also accepted. The range is C-1 to G9 (MIDI 0–127), and the default is C4 (60). Enter accepts a typed note; Escape cancels it. Invalid notes retain the current pitch. Every hit on that subtrack uses this pitch, plus any clip transpose.

Each subtrack has one active voice. A new hit replaces its previous voice. Note-off follows one step later; source trigger mode, Envelope and Amplitude settings determine audible duration. A Sampler in One-shot mode can continue after note-off.

### Pattern edit limits

Pattern edits affect only the active clip and create a new source. Other clips keep their previous content. A grid change that would create an invalid source range or overlap another clip is rejected without changing the project. Moving, copying or pasting a beat clip onto a different beat track is currently rejected. Same-track arrangement gestures remain available.

### Navigate the grid

The lower ruler starts at 1.1. Fit shows the clip’s visible step grid. Use the upper
ruler to seek or select a project loop. Wider gaps separate beats according to the
project time signature. Steps have no beat-start dots.

The ruler above the steps follows the same zoom and scroll position as the pattern.
Use the scrollbar below the steps to move through time without moving the
Timeline arrangement or subtrack headers. It remains available without a selected pattern.

### Preview hits and instruments

The gutter between the left panel and the steps contains the same headphones
audition control as the MIDI editor. Audition is off by default. Removing a step
or clicking a disabled step is silent.

Click the standalone step in the gutter before a subtrack’s pattern steps to
preview that instrument. It works with automatic audition off and without a
selected pattern. It does not add hits, change the pattern, or select the subtrack.
The preview lets the instrument finish its release or one-shot playback. It does
not cut the sound at the step boundary. A new preview or Escape stops it.

### Subtrack controls and levels

Subtrack names and mix controls appear in the left panel, with a right-pinned
Plus button in the **Beat subtracks** header. Headers and steps scroll together.
Each header shows the name, followed by mute, solo, pan, gain and the shared
stereo level meter pinned right. The meter reads the instrument Output after
gain and pan, before the subtrack's separate effects chain. Timeline, Mixer,
the Beat editor and Instrument Tracks share its readings. When playback stops,
the live bars fade. Timeline, Mixer and Instrument Tracks keep showing the
held peaks. Click either bar to reset both held peaks and the clipping warning
across views.

## Manage subtracks

### Find and select subtracks

Selected subtracks use the same header and lane colors as selected Timeline
tracks and Instrument layers in Dark, Light and Silver. Each selected subtrack is
highlighted without a selection outline, including when several are selected. Steps
use closely spaced rectangular tiles with small rounded corners. Dividers separate subtrack rows across both headers and the step grid. The separator below the ruler also spans the headers to the left toolbar. Subtrack Mute and Solo use the shared joined M / S
button group; each button remains independent.

The beat editor and Instrument share subtrack names, order, selection, and mix settings. Timeline shows subtrack mix controls in expandable child rows under the beat parent. Edit steps in the beat editor pane. Projects save each Timeline beat folder’s open or closed state. Instrument’s **Tracks** panel lists subtracks below their beat parent.
Subtrack names use the same hoverable name buttons as other tracks and align to the standard left padding. Hover to see the full name. A single click selects; double-click the name to rename it.
Selecting a subtrack highlights only the subtrack. The parent beat track stays
available to the Beat Editor, and the subtrack’s instrument opens when you
switch to Instrument. Click the parent explicitly to select the whole beat track.

- Click a name to select one subtrack; Shift-click headers to toggle group membership. In the beat editor, clicking any part of a subtrack header, including its controls or empty space, selects that subtrack. Press Escape to clear subtrack selection in the beat editor or Instrument. Escape first cancels an active rename or drag.

In the native Beat Editor, the audition column stays beside the subtrack
headers during horizontal scrolling. Its buttons leave the clip and subtrack
selection alone. Each header has a color strip that follows its parent beat
track's color and moves with the subtrack when you reorder it. Click a header
to select its subtrack without losing the clip selection. The header menu can
rename or duplicate one row, or delete the
current selection. Command+D duplicates all selected subtracks in one edit.
Pan and Gain use the same knobs as Timeline, including a snap at center or
0 dB. Listen to changes as you drag. Release to apply the new value, or press
Escape to restore the previous value. The stereo meter keeps its held peaks
after playback stops, even when the beat track is collapsed in Timeline.

### Rename or duplicate subtracks

- Right-click anywhere in a subtrack header, including its controls, meters or empty space, to open its context menu. Opening or dismissing the menu does not change controls or pattern content.
- The menu groups **Rename** and **Duplicate** first, then **Trigger pitch** and **Stops**, then **Delete**. **Duplicate** copies the clicked subtrack’s settings into a new row without beat steps. Use Command/Ctrl+R to rename one selected subtrack or Command/Ctrl+D to duplicate the selected subtracks.
- Double-click a name, double-tap it on iPad, or choose **Rename** from its context menu. In the beat editor, double-clicking the empty header area beside the name also starts renaming. Mix controls retain their own double-click actions. The name uses the same text input as track names and starts with the whole name selected. Enter accepts; Escape or moving focus elsewhere cancels.

Track duplication copies processing settings into fresh subtrack identities and starts with no clips, like audio and MIDI track duplication.

### Reorder or delete subtracks

- Drag a selected name to reorder the selected subtracks together. Release over a subtrack in the same beat track and panel to apply the move. Only the panel where the drag started scrolls at its edges. Moving a subtrack to a different panel, beat track, project group or Master is rejected. Escape, focus loss, closing the originating panel or an outside release cancels it.
- Press **Cmd+Delete** on macOS or **Ctrl+Delete** on Windows and Linux to remove
  the selected subtracks in the Timeline or Beat Editor. One Undo restores the
  group. You can also use the context menu, or press plain Delete/Backspace when a
  subtrack name has keyboard focus. Text fields keep their editing keys.

In the native editor, the dragged headers, steps and repeated steps move
together. Other rows slide into place, with haptic feedback as the drop position
changes. One Undo restores the previous order.
The horizontal scrollbar stays below the step grid while subtracks scroll
vertically. It appears when you scroll or hover at the bottom of the step grid
and hides when idle. It scrolls the Beat Editor without moving the arrangement.
The Beat Editor restores its scroll and zoom when you reopen it or return from
another editor. Use **Fit Clip** or double-click the clip in the arrangement
to fit the pattern again.

Deleting a subtrack removes its stop links. Its old pattern steps remain dormant and do not transfer to a newly added subtrack.

### Mix subtracks

- Use Mute, Solo, Pan and Gain in the beat editor or Instrument. Solo a
  subtrack to hear it through the beat parent and any enclosing groups. The
  regular track Solo rules exclude unrelated branches and keep sends from
  soloed branches feeding their Returns. Within the beat track, only soloed
  subtracks can play. A muted beat subtrack stays silent when soloed.

## Instrument layers and Output

### Edit a subtrack instrument

Select a subtrack in **Tracks** to open its **Layers** page. It uses the same layout as a MIDI instrument, with source layers, individual layer effects, and local modulation lanes. Find the subtrack’s Output controls in **Macros**. To process all layers of the selected subtrack, use the bottom Effects Lane. The Layers Plus button adds a source layer to that subtrack. Each subtrack's modulation sources stay local to its instrument. Selecting another subtrack replaces the visible instrument and its layer selection.

In Instrument’s **Tracks** panel, the beat parent's chevron hides or shows its subtrack rows. Beat parents start expanded. Hiding rows retains playback and the selected instrument.

### Reorder or copy layers

Drag selected source-layer headers to reorder them within the selected subtrack. Hold Option on macOS or Ctrl on Windows/Linux to copy them. Release inside the layer list to apply; Escape, focus loss or an outside release cancels the drag.

### Edit effects for the whole beat track

Select the beat parent in **Tracks** to edit whole-beat effects in the bottom Effects Lane. The Layers pane shows the same empty state as an audio track or group. Select a subtrack to edit its layers and instrument controls. Older projects retain their saved beat Output gain, pan, and Macro settings during playback.

## Stop another subtrack

Right-click a subtrack name and open **Stops**. Select the subtracks that its hits must stop. For example, make Closed hat stop Open hat.

A new hit during a stop fade starts from the current faded level. It does not
restore the previous full level. Layer and Output effect tails continue.

Stops use a 5 ms fade, including for one-shot samples. If both subtracks have a step at the same time, the stopping subtrack wins. Self-links and cycles are rejected. Muted or excluded non-solo subtracks issue no trigger or stop. With simultaneous A→B→C hits, B and C are suppressed; all enabled stop intents apply before hits are admitted.

## Merge beat patterns

### Merge multiple clips

Select two or more beat clips on the same track, with or without gaps. Choose **Merge** from
the **Clip** menu or a selected clip's context menu. Press **Command+J** on macOS
or **Ctrl+J** on Windows and Linux. Use this shortcut in Timeline.

Gaps remain silent and later hits keep their timeline positions. Select any
intervening clips too: Merge cannot cover an unselected clip. Gaps count toward
the merged pattern's length limit and must preserve the common subdivision.

### Rebuild a single clip

Select one beat clip, including a looped or trimmed clip, and use **Merge** to rebuild its visible
hits into one unlooped pattern. It keeps the same clip start and length,
along with lane assignments, velocities, subdivision and stretch. A trim
between grid lines can leave a source offset to keep the hits in time.
Hits outside the trimmed range stay in the original source. Undo
restores the trim and loop. The grid, length and hit limits below also apply to
single clips.

### Merge requirements and limits

The clips must have matching subdivision, stretch, gain, transpose and enabled
state. Trim and loop edges can fall between grid lines when all visible hits
and their durations fit one grid. A hit can also be cut by the start or end
of the merged clip.

The result supports up to 16 source bars before stretch and 4,096 visible hit
occurrences. Merge rejects incompatible settings, a result over those limits,
or hits whose timing or duration would change on the merged grid.

### What Merge preserves

Merge creates one unlooped pattern with the first clip's name and
color. It keeps visible hits, lane assignments and velocities, including repeated
sections. Hidden hits stay in the original sources; they do not enter the merged
pattern. Lane instruments, mix controls and stop connections stay unchanged.
The result retains the common stretch and subdivision, so hit duration stays the
same. Undo restores the original clips in one step.

## Trim and restore beat steps

Trimming either clip edge hides steps outside that range in the arrangement
thumbnail and the lower Beat Editor. Those steps stay silent.
Their positions, lane assignments and velocities remain stored. Drag the clip
edge back to include them in playback, including after saving and reopening.
Undo/Redo restores the previous clip range without changing the stored steps.

Steps hidden by a shorter source length or coarser subdivision also stay stored.
Expand the range or restore the finer subdivision to reveal them. Use **Merge**
when you want a new pattern that contains only the visible hits.

## Trim, loop, or stretch a beat clip

### Resize a clip in Timeline

Use the clip in the Timeline arrangement above the step grid. Drag either
body edge to trim or extend, or drag either header edge to loop the clip.
Hold Option on macOS or Ctrl on Windows/Linux and drag either edge to stretch
the clip. Hold Shift to bypass snapping. Release to apply or press Escape to
cancel. The opposite edge stays fixed.

Resize previews include any neighboring clips that will be trimmed or
removed. Undo restores the complete change.

### How resizing affects the pattern

Extending an unlooped clip past its saved source grows that clip’s pattern up
to 16 bars. Existing hits keep their
timing, and other clips keep their pattern sources. Previously hidden hits can
become visible in the added range. Shortening keeps the pattern content
available for later extension.
The clip can end partway through a bar; **Clip length** follows its visible duration.

## Playback and effect tails

Clip Gain also controls retained subtrack effect tails in a gap. The next unmuted
clip takes over the shared bus gain, including any remaining tails, over up to
5 ms. A following clip or loop boundary can shorten that transition.
Silence applies exactly at the clip start.

When a beat clip repeats or the transport loop restarts, beat one-shots and
release tails continue into the next pass. A new hit on the same subtrack
replaces the previous voice. Configured Stops connections still choke their
targets. Seeking starts playback from the new position.

## Save, move or render a beat project

Beat settings and embedded patterns save with the project. Sampler recordings follow the normal external/included source rules; use **File > Project > Collect sources** before moving a project that references external recordings. The CLI can inspect beat tracks, validate, collect sources and render them through the same engine.
