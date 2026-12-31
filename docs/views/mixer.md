# Mixer

Mixer controls track levels and the final project output. It uses the same track settings as Timeline, so edits in either view apply to playback and export.

In the native macOS app, click **Mixer** in the glass workspace control
or press Command+3. Press Command+1 to return to **Timeline**. **Effects**
opens the selected channel's Effects Lane in either workspace. **Editor**
returns to Timeline and opens its lower editor.

## Track controls

### Identify tracks and recording controls

Audio and MIDI tracks have an **R** button in its own group after M/S on the same row. A selected Audio track is ready to [record](../editing/audio-recording.md) when no track is armed. Enable R to keep an Audio track armed after you select another track. Enable several tracks to receive live MIDI together. With none enabled, input follows the selected MIDI track; its R label uses Record red on the regular background. See [live MIDI](../instruments/live-midi.md) and [recording](../editing/midi-recording.md).

Selected tracks use a highlighted strip background without a selection outline. Switching strips clears the clip selection.

Audio track headers show a waveform icon. MIDI track headers show a keyboard icon. Master shows a boom box icon. Each header centers its icon and semibold name together. In Light mode, header names and icons use the standard dark text color. In Dark and Silver modes, they use white. Selected strips use the selection background. The icon-to-label gap matches the vertical padding around the icon. Master uses the neutral unit-header background color.

Nested tracks have a colored gutter above their headers. Each gutter connects to its parent header and uses that parent’s color. The Timeline track stripe uses the same tint as its Mixer header. Each visible Group or Beat nesting level adds one quarter of the regular header height, up to three levels. Names, routing controls, and lower output controls align across tracks, Returns, and Master.

Drag a track header left or right to reorder its
strip. Drag the header upward to move a track out of its group. Command-click,
Ctrl-click on Windows or Linux, or Shift-click to select several strips. Drag any
selected header to move the selection together in its original order.
Drop on the center of a group header to add tracks at the end of the group.
Drag into the gap between an expanded group header and its first child to
add tracks at the start. To move out,
drop in the empty space to the right of the last strip, or drag above the
Mixer source bank to reach the top level. The center of a nested group header
accepts tracks into that group. Drop on the tinted header of an empty group
to add its first track. A group or beat track moves
with its children. In the native macOS Mixer, Beat subtracks reorder within their beat track.
The native app gives haptic feedback as neighboring strips slide aside. A
held Group or Beat child floats below the ancestor gutter in the Mixer. The gutters
expand and shrink as you drag into or out of a group. The cross-platform
app marks the insertion boundary or highlights the destination group during the drag.
Release to commit the move, or press Escape to cancel.

The input selector sits below the strip header. It matches the output destination row’s width and height. In egui, both labels use the same text size, and the input label is centered. Audio tracks show their recording channels. **MIDI Input** lets you choose the track’s input channel and monitoring mode. Master, groups, Returns and beat strips show a disabled **None**.

Each non-Master strip shows its output destination below the input selector, with a right-arrow icon and a read-only label. In egui, the two rows use the same background and border. A track or nested group shows its immediate parent group’s name. Root tracks, root groups and Returns show **Master**. The same routing rows appear in Timeline’s Track mixer.

### Manage effects on a strip

The Effects Stack sits between routing and Sends. It shows the effects in
processing order for that strip, including for a beat subtrack, Return, or
Master. Use **+ Effect** to add an effect to the end of the stack.

- Use the power button to enable or bypass an effect.
- Click or tap the effect name to open the Effects Lane and focus that effect.
- Drag the effect name up or down within its stack to change the processing
  order. On iPad, hold the name briefly before dragging. Release to apply the
  new order. On desktop, press Escape to cancel.
- Open the menu beside the name to replace that effect in the same position.
  This menu uses the same catalog as **Add Effect** in the Effects Lane. Use
  Undo to restore the previous effect and its settings.

When the strips run out of vertical space, scroll within Effects or Sends
to reach the rest of that stack. Each overflowing stack shows its scrollbar
while you hover or scroll. The channel headers and output controls stay in
place as you scroll a stack.

The meter before the first effect shows the signal entering the selected
effects chain. Click it to reset both peak holds.

### Set gain and pan

Output controls have equal visible vertical gaps and outer padding. They stay aligned across tracks, Returns and Master. Gain uses a vertical fader on tracks, groups and Master. Drag it from exact silence (−∞) to +12 dB. Hold Shift for finer adjustment, or double-click the fader to reset it to 0 dB. Pan uses a knob on tracks and groups to position mono audio or balance stereo audio. Stereo Sampler, Noise, unison and stereo instrument buses retain unity per channel at centered track balance. Plain mono oscillator instruments retain equal-power pan. Master has no Pan knob.

Use numeric fields for precise values. Press Enter or leave the field to apply a valid value; Escape cancels the draft. Gain accepts a finite dB value or `−∞` for exact silence. Track and group numeric gain can exceed the fader's travel range; Master input clamps to silence through +12 dB. Very low finite values keep a numeric readout. Pan accepts −1 (left) through +1 (right), with 0 at center.

### Mute, solo, and use track shortcuts

Mute and Solo use one joined, borderless **M / S** button group with rounded outer corners, semibold labels and a thin separator. The buttons share this style with track and layer headers. Each button toggles independently. Mute uses blue-gray and Solo uses gold. The label and fill use those colors when the button is on, pressed, or focused.

Record Arm has its own **R** button. A red label on the regular button fill marks a track that is ready to record. The button uses a red tint when armed, pressed, or focused.

Mute silences a track’s direct output; its sends remain active. Solo plays the selected soloed tracks and excludes the others. Solo takes priority over mute: a track with both enabled plays. Select several tracks to apply Mute or Solo together from the Track menu or with M and S.

Press Escape to deselect tracks, groups and Master. Active edits and drags cancel first. Clip selection in other views stays unchanged.

Track shortcuts work from other Mixer panes and non-text controls: Mute (M), Solo (S), Rename (Command/Ctrl+R), Group (Command/Ctrl+G), and Ungroup (Command/Ctrl+Shift+G). Text entry, active gestures, dialogs and blocking jobs retain their guards. Selection requirements still apply.

### Resize faders and meters

Drag the horizontal divider above Pan up to make the faders and meters taller,
or down to make them shorter. On iPad, drag with a finger or pointer. The
strips resize together, including Returns and Master. The divider snaps to
the 150-point default. On macOS, a haptic tick marks the snap. The Mixer and
Track Mixer remember your chosen height across projects and app restarts.

### Read and reset track meters

Meters rise immediately with new peaks and fall gradually with a 300 ms release,
so dynamic passages remain readable. This applies to track, group, Return,
instrument-layer and Master meters in every view. Each L/R bar has a held-peak marker that stays at its highest level until reset. The peak readout shows the higher of the two held levels. Its read-only field uses the same rounded surface as the gain field. Click either bar, the gap between L and R, or the peak readout to reset both held peaks and the clipping warning. Reduce gain if the project output clips.

## Track groups

[Track groups](../editing/track-groups.md) have the same controls and meters as tracks. Select a group to edit its shared effects. Group and Master center their icons and labels together. A group's borderless arrow hides or shows child strips. Hidden children keep playing. Create or ungroup through the Track menu or context menu. Drag tracks between groups in Timeline or the native macOS Mixer.

## Beat tracks

Beat tracks show their subtracks immediately after the parent, with the same
colored gutters, headers and collapse arrow as track groups. Click the parent's
arrow to hide or show them. Timeline and Mixer share this saved collapse state.
Hidden subtracks keep playing.

Each child strip controls that subtrack's gain, pan, Mute and Solo, with the same
fader, numeric fields and stereo meters as other strips. Solo stays within the
beat instrument. The output label names the parent beat track. Use the parent
strip for whole-beat controls and sends.

Select a child to edit its Effects Lane. Shift-click or Command/Ctrl-click
selects several subtracks within the same beat track. M and S toggle the selected
subtracks together. Rename and Delete operate on the selected subtrack; removing
subtracks uses one Undo step. Click the parent strip to return to whole-track
controls and effects.

## Sends and Returns

Send rows always appear above Pan, with a grouped power button and Return dropdown on the left and a small level knob on the right. Send stacks align at the bottom of their section, with **+ Send** aligned above the output divider. The stack grows upward with its rows; scroll Mixer vertically if needed. Add a send to an existing Return or create an empty Return with **+ Send > New Return**. Use the **Return Tracks** arrow icon in the Mixer toolbar to show or hide the Return strips. It starts enabled and remembers your choice while you switch views. Hidden Returns keep processing audio. Use the **Master Track** toggle next to it to show or hide Master. Both toggles start enabled, remember their state across view switches, and are also available in the View menu. Hidden strips keep processing audio. Returns stay at the right, immediately left of Master when it is shown. Their bank expands to fit all Returns when space permits, with standard strip widths and independent scrolling for overflow. Master stays pinned and source tracks retain a usable viewport. See [track sends and Returns](../editing/track-sends.md) for routing, defaults and Solo behavior.

## Master

Master controls the combined track mix. Master effects run before Master gain. Any gain after a Limiter can raise its output above the limiter ceiling.

The project Master is separate from [Instrument Output](../instruments/main.md), which controls the layers of one MIDI instrument. See [instruments and effects](instrument.md) for effect placement.

### Show Returns and Master

Master stays at the right while tracks scroll, unless you hide it with its toolbar toggle.

In the native macOS app, the **Return Tracks** and **Master Track**
toggles share one glass control at the top right of the Mixer window.

In egui, the Return and Master toggles stay next to the status bar with the Effects Lane open or closed. Clip Settings and Track Mixer stay visible and disabled at the top of the right toolbar.

## Effects toolbar

Use the left **Effects** button to open Mixer’s effects catalog. Components
and Chords can also occupy that slot with their controls disabled. Use the bottom
**Effects lane** button to show the selected track’s or Master’s effect chain.
The lane starts open and its visibility carries across all views.

Select a track, group, beat subtrack or Master to change the effect target. A beat subtrack and its parent each have their own effects chain. Add effects from the catalog and use the same unit controls, reordering and compact mode as Timeline. The lane sits below the mixer. Toggling panels changes only the workspace layout.

## Bounce to audio

See [Bounce clips and tracks](../editing/bounce.md) for rendering selected clips
or full tracks to new audio tracks with disabled originals.
