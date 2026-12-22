# macOS

[Development guides](README.md)

Run commands from the repository root.

## Prerequisites

Install Rust through Rustup and the native C++ development tools with Clang/libclang. Install CMake for the bundled Opus decoder (for example,
`brew install cmake`).

## Build and run from source

```sh
cargo build -p daw-desktop
cargo run -p daw-desktop
```

## Try SoundDesk (Native Preview)

SoundDesk (Native Preview) uses the same macOS icon and version as
SoundDesk. It opens with a blank project. Use **File** to create, open, save,
export, or close a project. Use
**File > Project > Settings** to edit the current project's name, sample
rate, output bit depth, buffer size, and time stretch engine. The project
folder appears below the name after the first save. Apply saves
the changes to the current session. Use **File > Save** to write them to
disk. Choose **Cancel** to discard the draft.

For a first save or **Save as**, enter a project name and choose a parent
folder. **Project > Collect sources** copies complete external recordings into
the project and saves current changes, including the Timeline layout.
**Project > Clean up sources** removes unused entries from the open project
and leaves media files in place. Save to write the updated source list. Both
commands start immediately and show a progress dialog with a **Cancel** button.
The dialog closes after success or cancellation. If an error occurs, it stays
open and shows the details. Any warnings appear in the project readout tooltip.

**Export** renders WAV, MP3, or AAC
from the enabled loop, active time selection, selected clip span, or full
arrangement, in that order. Drag the bar or beat digits in **Start** and
**End** to adjust the mix range. After choosing a file, the **Export Status**
sheet shows progress, format, destination, and warnings.
Dialog controls and primary actions use the accent from **Settings >
Appearance**. The Settings tabs, system file panels, and alerts use macOS
styling.

Under **Settings > Appearance**, choose **Import…** to add a theme JSON
file from another folder. **Edit Theme File** opens the active theme in your
JSON editor, creating a template first for a stock theme. Save the file and
use **Refresh Themes** beside the picker. Both apps read the same Themes
folder. A missing or invalid custom theme falls back to the previous stock
selection until you repair the file and refresh.

Use the sidebar button to show or hide **Catalogs**. When the page frame is
visible, the sidebar uses the same corners as the timeline, and **Frame width**
sets the gap between them. With the frame off, a divider separates the panels.
Drag between the sidebar and timeline to change the sidebar width. The app
restores the sidebar width and whether each panel was open. Save or Save As
stores the Timeline zoom and scroll, track height, lower editor height, and
arrangement lane expansion with the project.

Use the glass group after the BPM readout to switch between the Timeline
Editor and Effects Lane. Click the active button again to hide the lower
panel. The Effects Lane has a fixed height. The Timeline Editor can resize. The Effects Lane shows the selected track, beat subtrack, or Master
chain. Use **Effects > Add**, the plus menu, or drag from the Effects
catalog to add a unit. **Expand All** and **Collapse All** apply to the current
chain. Drag
its name rail to reorder it. The unit follows the pointer, adjacent units
slide aside, and each new slot gives haptic feedback. Shift-click effect names
to select a group in the lane. Drag the group onto a track row, mixer channel,
or layer tab to append it. Drag between the bottom Effects Lane and Layer
Effects to choose an insertion position. Hold Option to copy the group.
Use the power button
to bypass the unit or right-click the name rail for insert, move, duplicate,
and remove commands. Drag a band's
grip, title, or empty space to reorder the strips in Multiband EQ, Multiband
Compressor, or Exciter. The strip follows the pointer, and adjacent strips
move aside with haptic feedback at each snap. Multiband Compressor keeps its
processing order. Modulation strips reorder the same way, including their
sidechain controls. Use the S button to audition a band. Click an effect's
stereo output meter to clear its held peaks.
Built-in effects show values above the knobs and their ranges below, where
applicable. Click a value to type in the displayed units. In Shimmer Reverb,
choose Time or Sync from Mode to switch the Pre-delay control between
milliseconds and a note division.
Select All Bands or a band number to switch its plot. The Loudness Meter
history selector switches between Momentary and Short term.
Click an effect's modulation dot to show its connection strips. Use the plus
button to add a connection, then choose its source and destination and set
the amount. Choose an audio track source to show its sidechain settings.
Use the switcher to browse **Effects**, **Components**, **Chords**, or
**Sources**. Select one or more effects, components, or chords and press
Return. Double-click adds one entry. Drag an effect onto a track or Master,
or a component onto a MIDI track or beat subtrack. The **Layer** picker
chooses the regular layer for component additions. LFO and Envelope use
their modulation lanes.

Use **Root note** below the Chords tree to filter by root. Select a chord to
hear it through the selected MIDI track. Drop chords or project sources on a
compatible track.
Drop an audio file from Finder onto an audio track or below the last track
to create a track. The preview shows its waveform and the ranges it will
overwrite. It stays visible until the import appears in the Timeline. Hold
Shift to bypass snapping. A drop on an audio track header
starts at frame zero. Drop one audio file onto a beat subtrack to load its
sample. In Instrument, drop one audio file onto a layer tab, strip, or
component lane to install Sampler. A drop on Sampler or Granulizer replaces
its audio while retaining the unit settings.

Drop a MIDI source or chord below the last track to create a MIDI track.
A beat source uses its owning beat instrument.

Use the glass group before **Fit Arrangement** and zoom, or the **View**
menu, to open **Clip Options** or **Track Mixer** inside the Timeline frame.
Both inspector headers align with the ruler and track toolbar.
Drag Gain, Transpose, or a fade value vertically. Double-click a value to
enter it. Fade settings show one selected audio clip as the reference and
apply the change to all selected audio clips in one Undo step.
Drag fade handles in the lower Audio Editor to preview group changes.
Release to apply them, or press Escape to cancel. Right-click a waveform
for the clip menu. Click a clip in Timeline to reveal it in the open
Audio Editor at its current zoom.

Track Mixer shows the selected track beside its output bus. The last two
buttons in the glass group show or hide Returns and Master. Timeline and
Mixer remember their choices separately. Timeline Returns stay above
Master while the arrangement scrolls. Scroll inside the Return bank to see
more tracks. Drag its top divider to resize it or drag track headers to
reorder Returns.

Install the Rust and native prerequisites above. Build with Xcode 27.2 or a
newer stable Xcode and run on macOS 26 or later. The build uses the macOS SDK
and SwiftUI compiler plug-ins in full Xcode. If you only have Command Line
Tools, install and open Xcode before building. The build uses
`/Applications/Xcode.app` for Swift when `DEVELOPER_DIR` is unset or points to
Command Line Tools. Set `DEVELOPER_DIR` to the `Contents/Developer` directory
of a different Xcode installation to use it.

```sh
sh apps/macos/build.sh
open "target/macos/SoundDesk (Native Preview).app"
```

Press Command+, to open **Settings**. In **Appearance**, choose **System**
to follow macOS, or choose **Dark** or **Light**. The preview applies the
setting immediately and remembers it for future launches. Choose an accent
color or a built-in theme in the same tab. Pan and Gain use the accent color.
Active Mute uses Blue Grey. The page frame starts enabled.
Under **Page Frame**, set its width, corner radius, and full-screen behavior.
The top bar counts toward the frame width. The content gains extra space
above it only when the frame width exceeds the top bar height.
The toolbar material surrounds the timeline. Turn on **Tint frame with
accent color** to tint that surface and use **Tint strength** to adjust it.
Press **Option+Command+F** to toggle the frame.

In **Audio**, choose an output device and save an input device for future
recording. Use **Refresh Devices** when a device is connected or removed.
Changing output stops playback at the current position. Use **Apply** under
**Audio Quality Defaults** to set the sample rate and buffer size for new
projects. An opened project uses its saved audio quality.
Choose Fast or Exact seeking and the Light, Balanced, or Responsive seek
cache profile in **Playback**. The native app prepares exact seek history
once the project is ready and reuses the cache when playback starts.
Optional cache work pauses during pointer gestures. In **Time Stretch**,
choose the default engine for new projects.
Use **View > Memory Details** to see estimates for the session, shared audio,
Undo and Redo, and the playback cache.

When a project contains clips, they fill the lane height. Swipe vertically on a trackpad to
scroll through the tracks. Swipe horizontally to pan across time. The mouse
wheel scrolls through tracks. Hold Shift to pan across time, Command to zoom
around the pointer, or Shift and Command to change track height. Pinch to
zoom in time or hold Shift while pinching to change track height. Both zoom sliders
are in the title bar and follow the selected accent color.
Scrollbars overlay the timeline, editors, and catalog. A scrollbar stays visible while
you hover over its area and fades out when you move away.
The glass group in the title bar contains **Play**, **Stop**, **Loop**, and
**Record** in that order. Click **Play** or press Space to play or pause through
the default macOS audio output. **Stop** returns the playhead to the playback
start. Press it again to go to the start of the project.
The timeline follows the playhead as it approaches the right edge. Manual
pan and zoom suspend follow until the playhead returns to the visible area
with room to advance, or you restart playback.
The title bar groups elapsed time with the playhead's bar and beat. Drag an
hour, minute, second, bar, or beat up or down to seek. Pause or stop to edit
the tempo and time signature. Drag the BPM or either signature number up or
down. Double-click a value to edit it in place, then press Enter. Hold Shift
to slow position and tempo drags. Press Escape to cancel text entry or a
time signature drag.
**Metronome** adds an audible click during playback. Under **Settings > MIDI**,
choose the input, channel, and how Split handles MIDI notes that cross the
playhead. Select a MIDI track to monitor it, or use **R** to monitor several
MIDI tracks. Use **MIDI Input** in a track's context menu, its Mixer strip,
or the MIDI Editor header to choose its channel and monitor mode.
**Settings > Recording** saves the count-in length and toggle
and the recording offset. The toggle also appears in the toolbar. Use
**Panic** in Recording or Transport to release live MIDI notes and finish
a take. Disable Loop before pressing **Record**. Press Record again to keep
playing, or use Pause or Stop to finish the take. Timeline shows notes
and waveforms as they are recorded. Use Command+Z to undo the whole take.
See [Record audio](../editing/audio-recording.md) and
[Record MIDI](../editing/midi-recording.md) for routing and recovery.
Click **Fit Arrangement** beside the sliders on the right to return to
the full arrangement.

Click or drag on the ruler to move the playhead. The playhead snaps to the
visible grid. Hold Shift for free placement.
The loop band is above the ruler divider. Bar lines extend into the band. Drag the band to move it, drag a handle
to resize it, or drag outside the band to select a new range. Loop edits snap
to the visible grid. Hold Shift while dragging to move freely. Moving the
whole band keeps its duration. Turn Loop on or
off with Command+L or the toolbar button. In the track headers, **M** sets Mute,
**S** sets Solo. They share one control group. **R** arms an Audio or MIDI
track and is in a separate group. An unarmed selected track shows a red
**R** when it is the only recording destination. Expanded track headers
show Pan and Gain.
The Master row also has a Gain knob. Drag a knob vertically and release it
to apply the change, or double-click to reset it. The stereo meters in the
track headers and Master row show playback levels. Each channel holds its
highest peak. If either channel clips, both rails show a red cap. Click
either rail or the gap between them to reset that meter. Use the arrows beside
beat tracks and groups to show or hide their children. Colored gutters show
the track colors and nesting.

Use the buttons above the track headers to add a track, duplicate selected
tracks without their clips, or show and hide the Markers, Tempo, and
Signature lanes. Shift-click or Command-click to toggle tracks or clips in
the selection. Press Escape or click the blank area below the track headers
to clear the selection. During a drag, Escape
cancels the drag first. Drag a track name or empty space in its header to reorder it.
Drop between rows to reorder at that position, or in the middle of a group
header to move tracks inside it. The dragged headers and lanes follow the
pointer as nearby rows move aside. Release to apply the move. Dragging a
selected header moves the selected tracks together.

Expand the arrangement lanes and stop or pause playback to edit Markers,
Tempo, and Signature. Use **View > Arrangement Lanes** or a lane header's
context menu to show or hide individual lanes. Use a lane's **+** button to add at the playhead, or
double-click an empty lane. Double-click an event or choose **Edit…** in its
context menu. Drag horizontally to move an event. Drag a tempo point
vertically to change BPM. Move 12 points in the other direction during the
same drag to switch between editing BPM and position. Select events and press
Delete to remove them.
The starting tempo and signature stay anchored at the start.

Press **Command+G** to group selected tracks and **Command+Shift+G** to
ungroup a selected group. Right-click a track header to rename, duplicate,
group, ungroup, or delete tracks. Group and beat headers offer actions to
add children. The menu shows the same shortcut hints as the Track menu.
Right-click below the track headers to add a track, group, or return.
Double-click a track name or press **Command+R** to edit it
inline. Press Return to apply the name or Escape to cancel. The menu keeps
the current selection when you right-click a selected header. Choose
**Bounce** or press **Shift+Command+B** to render the selected tracks or
groups to audio. Choose **Input** on an Audio track to select a mono
channel or adjacent stereo pair.
The **Track** menu has the same command order and shortcuts as the main app.
Use the **Clip** menu to import audio, add a MIDI or beat pattern, split,
merge, bounce, normalize, reverse, enable or disable, and delete clips. The
**Transport** menu shares playback and timing toggles with the toolbar.
Select compatible beat clips on one track and press **Command+J** to merge.
Right-click a clip for the edit commands. Right-click a selected clip to use
the current selection or an unselected clip to act on that clip alone.
On Apple silicon, open **Settings > Stem Separation** and choose a CPU or
CoreML HTDemucs ONNX model. The preview validates the file and displays its
stem names, audio format, and size. With both models set, CoreML runs first
and CPU is the fallback. Right-click one audio clip and choose **Separate
stems**. The status sheet shows the processing phase and output format.
Use **Cancel** to stop the operation. A successful run lists the resulting
stems and adds an aligned group in one undoable edit. Close the report after
reviewing any warnings. With no warnings, the report closes when the new
tracks and disabled original clip are published. See [Stem separation](../audio/stem-separation.md).
Press **Command+Z** to undo an edit in the open preview and
**Command+Shift+Z** to redo it. Undo and Redo keep the current playhead
position. A tempo drag counts as one edit.
Drag from empty timeline space to select every clip the box touches. Hold
Shift to toggle those clips. Hold Command while dragging in the lanes to
select a time range, including silence and part of a clip. Hold Shift as
well to bypass grid snapping. Drag inside the range to move it or hold
Option to copy it. In the Edit menu, choose Cut, Copy, or Paste at the playhead.
Command+X, Command+C, and Command+V run the same actions. Delete removes the
selected time. With a whole-clip selection, these actions apply to all selected
clips. Click the Timeline clip area and choose Edit > Select All or press
Command+A to select every clip, including clips outside the visible area.
Drag a clip header to move the selected clips. Hold Option to copy them, or
Shift to bypass snapping. Release
on a compatible track to apply the edit, or below the tracks to create a
destination. The prohibited cursor marks invalid drop locations. A move or
copy takes precedence over clips already at the destination. Escape or loss
of window focus cancels the drag. Clip and mix
changes apply for the preview session.
Hover over a clip edge to see the trim, loop, linked-boundary, or fade cursor.
Hold Option to see the stretch cursor. Hold Shift to see the badge for
free movement on edges that snap.

Double-click a clip, choose **Clip > Edit**, or use the glass editor toggle
after BPM to open the lower editor. Drag the divider to resize its separate
frame. In the audio editor, the toolbar provides Split, Normalize, Reverse,
Enable or Disable, and Show transients. Use **Fit Clip**, the horizontal zoom
slider, and the waveform height slider to inspect the stereo waveform. The
audio ruler and waveform both accept Command-scroll or a trackpad pinch for
horizontal zoom. Hold Shift with either gesture to zoom the waveform height.
Shift-scroll without Command pans horizontally. The audio and MIDI rulers
share the timeline loop range. The audio Clip options
panel shows the focused clip's source and estimated tempo. Edit the Name
field to rename the clip. Type numeric values or use the steppers to adjust
gain, transpose, and fades. Change channels, polarity, and fade mode in the
same panel.
Drag an audio clip edge in the Timeline or Audio Editor to preview the edit
in both views. Drag a body edge to trim, a joint to move the shared boundary,
or a title edge to repeat. Hold Option to stretch or Shift to bypass snapping.
Release to commit the edit. Escape cancels it.
Drag a title in the Audio Editor to move the selected clips along their tracks.
Hold Option to copy the group. Drag from empty space to select clips with a
rectangle. Hold Shift to toggle the clips the rectangle touches. Escape
restores the previous selection if the rectangle is still active.
Click empty space to seek. Each lower editor keeps its scroll and zoom when you reopen it or return from another editor.
The lower editors dim repeated clip cycles and let you scroll through them.
Fit Clip shows the first cycle of a looped clip. The repeated steps reflect
changes to the source pattern. During playback, the lower editors follow the
playhead through those repeats and when the transport loop wraps.
For MIDI, zoom out to see other clips on the same
track. Select notes across clips with Shift-click, a box drag, or Command+A, then
move, resize, change velocity, or delete the selection in one edit.
**Fit Clip** focuses the active clip. **Note height** changes the keyboard
and note rows independently of horizontal zoom. Horizontal panning keeps the
current pitch in view. The piano roll shares the timeline's loop band and
seek ruler, with a divider beside the keyboard. Hold Command while
dragging in an editable clip region to draw a note. Loop repetitions
are visible and read-only. The piano roll uses the selected track’s saved
root, scale, and Snap to scale setting. With the note grid focused, choose
Cut, Copy, Paste, or Paste Replace from the Edit menu. Shift+Command+V runs
Paste Replace at the earliest selected note. If the group exceeds the editable
pattern range, the editor rejects the paste and keeps the existing notes.
Enable the headphones button to hear piano keys and note edits.

Drag a MIDI clip title to move the selected clips. Hold Option to copy or
Shift to bypass snapping. Drag across empty space in the title strip to
select clips. Shift-drag toggles the clips it touches. Command+X, Command+C,
and Command+V act on whole clips when a clip title has focus. They act on
notes when the note grid has focus. Double-click a title to fit the clip or
right-click to open the clip menu. Drag a title edge to loop or a note-grid
edge to trim.
Option-drag an edge to stretch. Timeline and the MIDI editor preview the
same result and release makes one undoable edit.

For beats, click a step to toggle it. In **Velocity**, click or drag across
steps to paint hits. The top of a step sets 127 and the bottom sets 1.
One drag is one undoable edit. Right-click an enabled step for numeric entry.
Use the bar and resolution controls to change the grid.
Use the plus button on the **Subtracks** header to add a row.
Drop an audio file or one arranged audio clip on a subtrack to load its
Sampler. In the editor, right-click a subtrack for its trigger pitch and
**Stops** targets. Its play button previews the instrument, and the
headphones button auditions added hits.
The subtrack headers stay pinned as you pan across the steps.
**Fit Clip** shows the full source of an unlooped clip. For a looped clip,
the dimmed steps begin at the first repeat. Adjust the horizontal zoom
to see individual steps. The beat ruler uses the arrangement's loop handles
and zoom-dependent subdivisions. It counts from the start of the beat pattern.
In each editor, use Shift with the wheel to pan horizontally. Use Command
with the wheel, or pinch, to zoom horizontally. In the piano roll, use
Shift+Command with the wheel or Shift while pinching to change note height.

Hover over an audio clip to show its fade handles. Drag a square inward to
fade or outward into a touching, compatible clip to crossfade. Drag the round
point to change the curve position and gain. Both clips keep their placement
when you adjust a crossfade. The clip that owns the fade extends its header
and border across the blend. Click the blend to select that clip. The next
clip's header starts at the end of the blend. Stereo waveforms show the left
channel on top and the right channel below, including through the blend.

Press Command+O and select a project folder or its `project.json`. MIDI notes
and beat hits appear inside their clips. The ruler follows the saved tempo and
time signature changes. It uses the same zoom levels for grid subdivisions and
labels as the main SoundDesk app. The preview opens at the saved horizontal
zoom. Audio waveforms appear after the project sources are ready. You can see
both channels in a stereo clip before you start playback. Playback supports
project audio, MIDI, and beats with built-in or hosted instruments and effects.
Open **Settings > Plug-ins** to manage VST3 and CLAP search folders, scan, or
retry failed modules. The **Effects** and **Components** catalogs list the
scanned plug-ins. Add an effect to a chain or add an instrument to a regular
layer. **Open Editor** launches the plug-in’s own editor. The native unit also
offers authored parameter and audio-input controls. Save or export uses the
shared plug-in state and render engine. The preview leaves project files
untouched until you save. See [External plug-ins](../plugins.md).
The toolbar shows the project name and edit status beside the sidebar button.
Undo back to the opened version to clear the **Unsaved changes** status.
Use **File > Open Demo** to return to the demo.

Build and run the project-loading smoke checks with
`sh apps/macos/build.sh --check`. Run
`sh apps/macos/build.sh --check-playback` to also exercise playback
through the default macOS audio output.

## Build and run the app bundle

### Create and open a local bundle

Create a local app bundle from the current files without committing:

```sh
sh tools/package_macos.sh debug --local
sh tools/package_macos.sh release --local
```

Open `target/debug/SoundDesk.app` or `target/release/SoundDesk.app`, then select a project
folder with File > Open. Omitting the profile selects `debug`; `--local` may
appear before or after the profile. Both bundles are ad-hoc signed after assembly.
A failed build, signing step or bundle assembly leaves the previous app and
source receipts in place.

### Bundle notices and icon appearance

Local bundles include icons and license notices, plus `LOCAL-BUILD.txt` in
`Contents/Resources`. They omit the corresponding-source archive and manifest
and are for local development. To create a distribution bundle, omit `--local`:
`sh tools/package_macos.sh release`. Distribution packaging requires a clean
committed tracked tree and includes the matching source materials.

The bundle uses a layered Icon Composer icon. Its Default appearance has a
graphite split waveform on a lime background. macOS controls its shape, size
and appearance.
Direct Cargo launches use Icon Composer's static Golden Gate Default export
with transparent margins for the Dock.

## Package a disk image

Create a disk image with `sh tools/package_macos_dmg.sh release`. Use `debug` for
a debug build. The image is `target/<profile>/SoundDesk-macos-arm64.dmg` on Apple Silicon
or `SoundDesk-macos-x64.dmg` on Intel. Open the image and drag SoundDesk to Applications. The
app includes the project license and dependency notices in `Contents/Resources`.

The image is unsigned. The app has an ad-hoc signature, but no Developer ID
signature or Apple notarization. This checks bundle integrity; it does not make
a browser download trusted by Gatekeeper. For a CI build you trust, copy the app
to Applications, try to open it, then use System Settings > Privacy & Security >
Open Anyway if macOS offers it. See [Apple’s guidance](https://support.apple.com/en-lamr/102445).
Do not use this override for a package whose integrity cannot be established.

Stem separation requires Apple Silicon on macOS. Intel builds omit that backend and disable its controls; the other app features remain available.

Finder and the About panel show the app version. The bundle also includes
`Contents/Resources/VERSION.txt`.

### Package Native Preview

Use the same packaging tools with `--native`:

```sh
sh tools/package_macos.sh release --native
sh tools/package_macos_dmg.sh release --native
```

This creates `target/release/SoundDesk (Native Preview).app` or
`target/release/SoundDesk-Native-macos-arm64.dmg` on Apple Silicon.
Intel builds use `x64` in the image name. The image includes the
Applications link and the `SoundDesk-Native-source-metadata` receipt.
The receipt checksums the signed app executable, the audio library, and
the corresponding-source archive. Use a clean committed tree for these
packages.

Add `--local` to either native command to build from the working tree.
The local disk image has `-local` in its name and includes a local-build
notice inside the app. Use the distribution command to include matching
source and the signed-binary receipt. Native Preview uses its own bundle
identifier and macOS 26 minimum. The packager uses ad-hoc signing.

## Distribution verification

Desktop downloads also contain the exact [corresponding source and relinking
materials](README.md#corresponding-source-in-desktop-packages). Distribution packaging requires
a clean committed tracked tree. Keep `SOURCE-ACCESS.txt`, `source-manifest.json`
and `SoundDesk-source.zip` with the binary and licenses. See the linked source guide
for their locations in macOS packages. The source archive includes tracked repository demo
fixtures, but excludes untracked user data and build caches.

## Regenerate the app icon

Use full Xcode with an Icon Composer version that supports design generation
27. Run these steps from the repository root.

1. Open `crates/ui/assets/app-icon/SoundDesk.icon` in Icon Composer, edit it, and save.
2. Regenerate the macOS exports:

   ```sh
   python3 tools/export_app_icons.py --platform macos
   ```

   This updates `Assets.car`, `SoundDesk.icns`, and `macos.png` in
   `crates/ui/assets/app-icon`. Windows/Linux icons are unchanged.
3. Review the source and generated assets. Local builds can use uncommitted
   changes. Distribution packages require a clean committed tracked tree.
4. Rebuild the app bundle:

   ```sh
   sh tools/package_macos.sh debug --local
   ```

   Use `release` for an optimized build.
5. Quit the running app and reopen `target/debug/SoundDesk.app`, or
   `target/release/SoundDesk.app` for a release build, to load the updated icon.

To check the static Cargo-launch icon without creating a bundle, run
`cargo run -p daw-desktop` after regeneration. The layered icon requires the
rebuilt app bundle.
