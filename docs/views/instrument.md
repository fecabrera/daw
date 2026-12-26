# Instruments and effects

MIDI tracks have an **R** button in its own group after M/S on the same row. Enable several tracks to receive live MIDI together. With none enabled, input follows the selected MIDI track; its R label uses Record red on the regular background. See [live MIDI](../instruments/live-midi.md) and [recording](../editing/midi-recording.md).

Use the left toolbar to switch between **Instrument components** and **Effects**. Instrument components opens by default. Its button shows a keyboard with a music note.
The bottom **Effects lane** toggle shares its open or closed state with the other views.

An instrument creates audio from MIDI notes. Effects change audio from an instrument layer, a track, or the project Master. Use Instrument to build a MIDI instrument, and use the Effects catalog in Timeline, Instrument or Mixer to add effects.

Right-click a unit's name rail to open its menu. Use **Disable** or **Enable** to change its power state, **Collapse** or **Expand** to change its panel, and **Remove** to remove it. For a source unit, use **Replace with** to choose a different built-in source. The current type is greyed out. Use **Split into Amplitude and Envelope** on an Amplitude Envelope to move its contour into the Envelopes lane.

In the native macOS app, open **Instrument** between **Timeline** and
**Mixer**, or press Command+2. Select a MIDI track or beat subtrack. In the
layer button group, use **All** for layer mix controls and Macros. Choose
a numbered tab for that layer's sources and effects. Use the **LFOs** and
**Envelopes** group for shared modulation providers. Use the Components
sidebar or the lane's Plus menu to add a unit. Use **Choose Audio Source**
to load an existing project source into Sampler or Granulizer.
Drop an audio file from Finder on an existing Sampler or Granulizer to
replace its audio. Drop it on the layer's tab, strip, or component lane to
install Sampler on that layer.

Drag an installed component by its vertical name rail to reorder it.
Shift-click name rails to move several components together. Drop onto a
compatible layer or modulation tab to move the selection there. Hold Option
to copy. With the component lane focused, press Command+A to select all
its components or Delete to remove the selection.

The native unit strips follow the egui layout. Use the waveform menu and
grouped Unison fields on each oscillator. Drag unoccupied oscillator or
Macro strip space to reorder the strips. Double-click a Macro name in the
footer to rename it. Its footer power button toggles that Macro. Use the
circular Plus after the layer strips to add a layer from **All**.

In Envelope and Amplitude Envelope, drag the handles in **Shape** to
adjust the attack, decay, sustain, release, or curve strength. The plot
and audio preview update during the drag. Release to apply one edit.
Sampler and Granulizer show the input waveform. Drag within it to select
the playback region. Hold Shift to bypass the grid. Click the dot on the
right side of a component to open its modulation connections. Use each
connection's Source and Destination menus and its signed amount knob. The
footer power button toggles the connection.

## Project tracks

### Select tracks and subtracks

The track column in Instrument uses the full Timeline track headers. Select a track or beat subtrack there to open its instrument or effects. Groups and beat subtracks appear indented. The track column stays available when you open a catalog.

The left toolbar and **View** menu list Effects, Instrument components,
Chords, and Sources in that order in Timeline, Instrument, and Mixer. Open one
of these panels at a time. Each view remembers its choice. Effects works in
all three views. Components is interactive in Instrument, and Chords is
interactive in Timeline. In other views, those catalogs open with their
controls disabled. Use Sources to browse and select project sources in all
three views. Drag sources onto tracks in Timeline. See
[Browse sources](../projects/README.md#browse-sources).

Click a group chevron to expand or collapse it. Click the name to select the group. Timeline and Instrument use the same disclosure state.

Click an audio, MIDI or beat track in **Tracks** to select it without leaving Instrument. MIDI tracks show their instrument layers. Audio tracks, groups, and beat parents use the Effects Lane at the bottom. The existing clip selection stays in place. Expand a beat parent in Tracks and select a subtrack to open its [Layers page](beat-editor.md#instrument-layers-and-output) and its Effects Lane.

### Mix and organize tracks

Use **M**, **S**, gain, and pan to adjust each track. Use the header Plus menu, or right-click blank space in Tracks, to add audio, MIDI or beat tracks or an empty group without changing view. With a beat selected, the Plus menu also offers **Add subtrack**. Right-click a beat parent and choose **Add subtrack** to add directly to that beat. The Track menubar also includes **Add group** and **Add subtrack**; Add subtrack requires a selected beat.

The Add buttons in Tracks, Layers and Beat subtracks share the rounded, borderless style of M/S buttons.

Track rows offer the same context menu in Timeline and Instrument. Right-click a group to add an audio, MIDI or beat track or a nested empty group inside it.

Double-click a track or group name, or right-click its row and choose **Rename**. The whole name starts selected. Press Enter to save; Escape or moving focus elsewhere cancels.

Drag a track's name or icon to reorder it. Drop in the middle of a group to add it; drop near a row edge to reorder. Drop at the left edge to move to an outer group, or below the last row to return to Master. A group moves with its children. Subtracks can move only within their original beat track. Release to apply; Escape, focus loss or an outside drop cancels. Controls keep their own gestures.

### Adjust the track column and show Track Mixer

Scroll the track column when the list does not fit. Timeline and Instrument
share the vertical scroll position. Master stays at the bottom.

Use **Track Mixer** below the disabled **Clip Settings** button in the right toolbar, or in **View**, to show the selected track and its output bus. It starts closed and remembers its visibility separately from Timeline.

Use the vertical slider or the compact-row button in the transport toolbar to
change track height. Timeline and Instrument share this setting. The
horizontal slider and Fit All Clips are available in Timeline.

## Instrument tabs

**All** is the first tab in the layer group. It shows rounded layer strips on a shared backing, with the same spacing as the strips in an effect unit. A vertical **Layers** label marks the start of the row. The Output strip at the right controls the combined layers. Scroll horizontally when the strips do not fit. Double-click a layer header or click its numbered tab to edit that layer’s sources, processors, and effects. Layer tabs show each layer’s current position. The footers in **All** show **L1**, **L2**, and so on. Moving, adding, or removing layers updates the numbering. Instrument opens on **All** by default. Scroll the layer group horizontally when its tabs do not fit. The **Add Layer** button stays visible as the last segment of the group.

On macOS, drag a numbered tab in the Instrument header to reorder its layer.
In **All**, you can also drag a layer label or unused strip space. Shift-click
to select several layers, then drag them together. Both rows preview the same
order while you drag in **All**, and each new position gives haptic feedback.
Release to apply the order, press Escape to cancel, or hold Option at release
to copy the dragged layers.

**LFOs** and **Envelopes** stay visible beside the layer tabs. In **All**, the shared Macro unit sits below Layers and starts empty. Use Plus in the Macros header to add the first Macro. Layers with Macros have their own rows below the shared unit. Drop a Macro on a numbered layer tab to add it to that layer.

## Instrument components

The Instrument components catalog shows Sources and Processors on a layer tab. A modulation tab shows its own component type in the Modulators folder. Click its row to hide or show its components. Folder choices remain in place while the application is open.

| Folder | Component | Use |
| --- | --- | --- |
| Sources | [Oscillator](../instruments/oscillator.md) | Combine Basic tones and White, Pink, or Brown noise in one unit. |
| Sources | [Granulizer](../instruments/granulizer.md) | Build overlapping grain textures from a selected audio region. |
| Sources | [Sampler](../instruments/sampler.md) | Play a selected audio region when MIDI notes arrive. |
| Sources | [Noise](../instruments/noise.md) | Generate White, Pink, or Brown noise. |
| Modulators | [Envelope](../instruments/envelope.md) | Shape a parameter over the life of a note. |
| Modulators | [LFO](../instruments/lfo.md) | Repeat a control pattern at a fixed or tempo-related rate. |
| Modulators | [Macro](../instruments/macro.md) | Control several parameters from one knob. |
| Processors | [Amplitude](../instruments/amplitude.md) | Set a layer's note level and connect level modulation. |

Use Up/Down to move through visible folders and components. On a folder, Enter hides or shows its contents; Left closes it and Right opens it. Left on a component closes its folder. Closing a folder deselects its hidden components. Shift-click selects components across open folders, and Shift+Up/Down changes the selection range. Enter on a component adds the selected components. Scroll the catalog when its rows do not fit.

## Layers

### Choose a layer and its components

With an audio track, group, Master, or no track selected, the instrument workspace shows **Select an instrument track**. Select a MIDI track or beat subtrack to show its layer tabs. Select a MIDI track or beat subtrack to edit its instrument layers.

A new MIDI track starts with a sine-wave Oscillator and an enabled Amplitude Envelope in Layer 1. Play MIDI notes or add them to a pattern to hear it. A layer can contain one of Oscillator, Sampler, Granulizer, or Noise. Add components from the Instrument catalog by double-clicking an entry, selecting it and pressing Enter, or dragging it onto a compatible lane.

Use Plus in a lane header to add a component or effect to that lane. The LFOs and Envelopes headers keep their Add controls when empty. The Instrument components catalog keeps the same folders and entries as you switch tabs. Dimmed entries are unavailable on the current tab. Add shared Macros in **All**. Add sources, processors, and layer Macros on a numbered tab. Add LFOs and envelopes on their matching tabs.

### Select layers and use their menus

Layer strips in **All** use the width, padding, and title size of effect unit strips. Click a layer tab to select it. Shift-click layer tabs to change the selection. The [LFO and Envelope lanes](../instruments/modulation-lanes.md) have their own tabs. Each modulation lane accepts only its own provider type and has no audio mix controls. Click a Macro unit to select it.

Right-click a layer tab for **Duplicate**, **Mute**, **Solo**, or **Delete**. These actions apply to the clicked layer.

In **All**, right-click a layer header for **Duplicate layer** and **Delete layer**. Duplicate inserts a copy immediately after that layer. Delete is disabled for the last layer.

Track shortcuts apply to the selected tracks. M toggles track mute and S toggles track solo. Use the layer mix buttons or context menus for layer actions. Use Timeline for clip shortcuts. Escape clears layer selection after text editing or an active gesture ends.

### Move or copy layers

Drag a selected layer tab or layer header to move the selected layers together. They keep their existing order, even if you selected them in a different order. Dragging an unselected layer moves only that layer. Hold Option on macOS or Ctrl on Windows/Linux at release to duplicate the group at the drop position. Escape or dropping outside the layer area cancels the drag. Output and the two modulation lanes cannot be moved or duplicated.

Copies keep their controls, components, effects, and modulation settings. Connections within the copied group point to the copied sources. Inputs from Output or layers outside the group keep their original sources. Existing connections outside the group also keep their original sources.

Moved layers remain selected after release. If copies need sample preparation, the original layers stay selected until preparation succeeds. The copies then become selected. Failure or cancellation keeps the original layers selected. Undo restores the previous arrangement.

On a numbered tab, vertical titles on the left identify **Layer** and **Effects**. Use the Plus strip at the end of the **All** row to add an empty layer and keep the overview open. The Plus button in the tab group adds a layer and opens its tab.

### Add or replace a source

Adding a source from the component catalog replaces the selected layer's source.
Adding Oscillator to an existing Oscillator appends a strip. Other layer settings,
effects and modulators remain. Drop an audio file on a regular layer to install
Sampler with that file; this also replaces Oscillator or Granulizer. These rules
apply to MIDI instruments and beat subtracks. Output and modulation lanes do not
accept source or file drops. Failed or cancelled preparation retains the layer.

### Layer levels

In **All**, each strip shows a horizontal stereo meter above two knob rows, **Gain** and **Pan**. The footer shows the layer number on the left and **M** and **S** on the right. Hover or drag a knob to see its value. Solo applies among the layers of that instrument. The meter shows the layer signal after effects, gain, pan, mute, and solo. Each rail turns red when its level exceeds 0 dBFS. On a numbered tab, scroll the Layer or Effects lane horizontally when units do not fit. Double-click a unit’s left header to collapse or expand that unit.

Layer meters show the shared held-peak marker for each stereo
channel. Peaks remain visible when the signal becomes silent. Click either
rail or the gap between them to reset both held peaks and the clipping warning.
This changes monitoring only.

## Amplitude

[Amplitude](../instruments/amplitude.md) controls the level of notes in a layer. Connect an Envelope to shape attack and release, or an LFO for repeated level changes. Without an active Amplitude contour, notes use a short gate. Turning Amplitude off bypasses its level shaping while retaining note gating.

## Effects

### Browse the Effects catalog

The Effects catalog has the same seven folders in every view:

| Folder | Effects |
| --- | --- |
| EQ | [3-band EQ](../effects/equalizer.md), [Multiband EQ](../effects/multiband-eq.md) |
| Filters | [Filter](../effects/filter.md), [Auto-filter](../effects/auto-filter.md), [Chorus](../effects/chorus.md) |
| Dynamics | [Compressor](../effects/compressor.md), [OTT](../effects/ott.md), [Limiter](../effects/limiter.md), [Multiband Compressor](../effects/multiband-compressor.md), [Transient Shaper](../effects/transient-shaper.md), [Expander](../effects/expander.md) |
| Distortion | [Drive](../effects/drive.md), [Bitcrusher](../effects/bitcrusher.md), [Saturator](../effects/saturator.md), [Multiband Exciter](../effects/exciter.md), [Harmonic Lift](../effects/harmonic-lift.md) |
| Imaging | [Direction Mixer](../effects/direction-mixer.md), [Stereo Spread](../effects/stereo-spread.md) |
| Reverb | [Plate Reverb](../effects/plate-reverb.md), [Ambient Reverb](../effects/ambient-reverb.md), [Shimmer Reverb](../effects/shimmer-reverb.md) |
| Analysis | [Loudness Meter](../effects/loudness-meter.md) |

Folders start collapsed. Click a folder to hide or show its effects. Use Up/Down to move through visible rows. Enter toggles a focused folder; Left closes it and Right opens it. Left on an effect closes its folder. Closing a folder deselects its hidden effects. Each catalog retains its own folder choices while the application is open.

### Add, move, or copy effects

Select the destination track, beat subtrack, or Master before adding an effect. Double-click an effect to add it. Shift-click selects effects across open folders; Enter on an effect adds the selection in folder order. Drag selected effects into the lane to choose their insertion point, then release to add them. The insertion preview appears after the preceding unit’s output meter. Escape or an invalid drop cancels. Scroll when the catalog does not fit.

Open a layer tab, then add effects from the Effects catalog or the Effects row’s context menu. Drag effects to set their order. Drop effects on another layer tab to append them to that layer, or drop them in the bottom Effects Lane to move them to the whole instrument. Shift-click effects in the same lane to select a group. Hold Option on macOS or Ctrl on Windows/Linux to copy it. Click the bottom Effects Lane to target track effects.

In the native macOS app, drag any selected effect by its vertical title
between **Layer Effects** and **Effects Lane**. The translucent group and
the gap show the insertion position. Drop onto another layer tab to
append the group and open that layer.

### Choose where effects process audio

Layer effects process that layer’s notes before its gain and pan. This lets you distort one layer while keeping another layer clean. The bottom Effects Lane processes the combined instrument after the [instrument Output bus](../instruments/main.md). For a beat subtrack, select the subtrack to open its own Effects Lane.

When you open an older project, its Output effects move to the start of the corresponding track or subtrack Effects Lane, in their original order.

Effects run in their left-to-right order. Master effects process the combined track mix.

### Use effect power and meters

The header power control turns a unit on or off. Right-click a header for **Enable** or **Disable** as the first menu item. On a selected unit, this action applies to all selected units in its lane. Double-click its header to collapse or expand it. Off units keep their settings and remain editable. See [moving and copying units](../editing/units.md) and [modulation](../modulation/README.md).

Audio units have a vertical [output meter](../effects/output-meter.md) in the gap
after each unit, including when collapsed. Click a meter to reset its held peak.
Modulation units do not show audio meters.
