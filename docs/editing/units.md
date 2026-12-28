# Moving and copying units

Use header dragging to arrange installed instrument components and effects. Use Option on macOS or Ctrl on Windows/Linux during a drag to copy instead of move. The modifier held at release determines the action.

## Unit layout

Units have a vertical title header on the left. Double-click it to collapse or expand the unit. The power dot stays at the top of the header. It matches the red Record button when the unit is on and shows a gray outline when the unit is off.

Expanded units have a right header with the modulation dot. Click it to show or hide connection strips. Collapsed units hide the body and right header. Controls appear in rounded strips. Add buttons show a Plus symbol in a circle; it brightens on hover or keyboard focus.

Enabled Power buttons inside units also match the red Record button.

All strip footer labels use semibold text. This includes plain labels, labels beside a Power button, compact footers, and Macro names during rename.

Selected unit titles use the same normal text color as strip labels; unselected titles stay muted. Header backgrounds and power/modulation dot colors do not change with selection. Selection supports the same shortcuts and group actions without adding an outline to the selected unit.

## Add an effect

Open **Effects** from the macOS menubar or choose **Application menu > Effects**
on Windows and Linux. You can also right-click empty space in the Effects Lane
or its toolbar. These menus offer **Add**, **Expand all**, **Collapse all**,
and **Hide effects lane** for the current chain. **Add** uses the catalog
folders and order, with a divider above VST3 and CLAP. The Effects menu can
add effects and change unit expansion while the lane is hidden.

When the lane is hidden, choose **Effects > Show effects lane** to reopen
it. You can also use **View > Effects Lane** or the toolbar button.
Opening the lane gives it keyboard focus for unit selection and removal.
When you close the lane in Timeline, clip shortcuts are available immediately.

In Instrument, effects share the regular layer or Output lane with control components. Click a lane before adding effects from the catalog, or drag catalog effects to an insertion line between control components, including before Macro. Audio sources stay pinned first. Effect selection, removal, reordering, and drag duplication work within that chain. Output has its own inline effect chain. Click the bottom effects lane to target track effects.

In the Swift apps, open a Layer, LFOs, or Envelopes lane and drag a compatible
item from the Components catalog over the lane. A translucent unit preview
with an accent border shows where the drop is accepted.

## Select and remove

Click a unit header or layer tab to select it. While that lane has keyboard focus, press Left or Up to select the previous item and Right or Down to select the next item. This works in Effects, Layers, LFOs, and Envelopes. The lane scrolls to the new selection and stops at either end. A focused control inside a unit keeps its own keyboard shortcuts.

Click a unit to select it. Shift-click adds or removes units from the selection within the same lane. Click empty lane space to focus the lane and clear the selection. You do not need to select a unit first. With that lane focused, Command+A on macOS or Ctrl+A on Windows/Linux selects all installed units in that lane, including units outside the visible area. This works in regular layers, Output, and track or Master effects lanes. Delete or Backspace removes selected units. In the Effects, Layer Effects, LFOs, and Envelopes lanes, right-click a selected unit and choose **Remove** to remove the group in one step. Choose **Remove** on an unselected unit to remove that unit alone.

Select All changes only the unit selection. It does not select units in other lanes or change the project. In a text field, the shortcut selects its text. Unit selection shortcuts are unavailable during active gestures, dialogs, or background work.

Envelope, LFO, Macro, and Amplitude retain settings when removed; add them from the catalog to restore them. Removing Oscillator discards its sources and pitch connections. Removing Sampler discards its sample settings. Removing a component does not delete its external recording.

## Enable or disable

Right-click an installed effect or component header. The first menu item is **Disable** when every target is on, or **Enable** when any target is off. Opening a selected unit's menu applies this action to all selected units in that lane. Opening an unselected unit's menu targets only that unit.

The action keeps the units and their settings. Undo and Redo apply to the group together. The header power control still toggles one unit.

## Move or copy components

Open the Instrument tab for the units you want to move.

1. Select one or more installed units.
2. Drag a selected header to the compatible destination lane.
3. Use the insertion line to choose the position. Drop on a layer label to append.
4. Release to apply the transfer, or press Escape to cancel.

All selected units must be compatible with the destination. A rejected drop leaves the complete group unchanged. Output accepts Macro components. It does not accept audio sources or Amplitude. LFO and Envelope units stay in their dedicated [modulation lanes](../instruments/modulation-lanes.md). Reorder or copy them only within the matching lane type; regular layers and Output do not accept them.

A regular layer can have one source type: Oscillator, Sampler, Granulizer, or Noise. Multiple oscillators can share an Oscillator unit; an occupied sample source or a conflicting source type blocks a source transfer. Use Replace source in the source header menu for an explicit replacement. Only one Amplitude stage is allowed in a layer. Macro transfers merge strips into the destination Macro component.

## Reorder sources, connections, and effects

### Move or copy sources and connections

Drag unused space inside an oscillator strip to change its source order. Drag unused space in a modulation strip to reorder its connections. Parameters and connections stay attached to their source as displayed numbers change.

Hold Option on macOS or Ctrl on Windows/Linux while dragging a modulation strip to copy it within the same unit. In the Swift macOS app, a translucent copy follows the pointer and the other strips slide aside to show where it will land. In the egui app, an insertion line marks the drop. Release with the modifier held to place the copy. It keeps the source, destination, amount, and power settings.

### Move or copy effects

Drag effect headers to reorder selected effects in chain order. Modifier dragging copies the selected effects and keeps the originals. Effect copies retain their settings and source assignments.

An insertion line previews the result. Hold near a lane edge to scroll. Changes take effect on release. Escape, focus loss, or an outside drop cancels. A same-position move makes no change.

Drag an installed effect header to another regular layer, Output, or the track effects lane to move it. Hold Option on macOS or Ctrl on Windows/Linux to duplicate it. If the effect is selected with other effects, the group transfers in its chain order. Release at the insertion line in the destination lane to place the group. Escape or an outside drop cancels.

Effects process in their serial chain order. Moving control components across effects changes their display position, not source processing, the fixed Amplitude stage, or modulation timing.

## Effect changes during playback

### Adjust controls and prepare changes

Ordinary effect controls retain the current filter, delay and modulation history.
Moving compatible effects also retains their state. For example, a reverb can
keep its existing tail after a move while it starts receiving different input.
Downstream effects continue processing the changed sound.

Changes that require preparation run in the background. Playback continues with
the active arrangement until the change is ready. When you remove a built-in
effect such as Saturator, playback bypasses it while the updated chain is
prepared. Controls on compatible units that remain installed can still update
during preparation. Timing or routing changes can take longer. A preparation
failure keeps the active playback and shows an error. The edited settings
remain available for correction or Undo.

### Change the effect chain in Fast or Exact mode

In **Fast** Seek mode, you can add, remove, move, reorder or duplicate built-in
and external effects during playback. Held notes and existing effect tails
continue, including the tails of moved or copied originals. You can copy one
effect or a selection. The copies keep the settings and start with fresh
processing state.
An addition or copy can briefly hold the audible position while the engine fills
added delay. A removal can advance the audible position by the compensated
delay it removes. A move uses the same short timing transition if it
changes the overall delay. A native effect move or removal finishes the
queued audio block before switching. Fast uses the background rebuild when
the routing or plug-in configuration prevents it from transferring state.

**Exact** uses the background rebuild for external effect additions and
removals, and for copies, moves and other edits that require timing reconstruction.
