# Mixer strip output destinations

For operation, see [Mixer](../../docs/views/mixer.md). Timeline’s Track mixer uses
the same strip renderer; see [View panels](view-menu.md#timeline-track-mixer).

## Track header drag

Dragging a Mixer header previews a new insertion boundary or group. Keep the
saved order and routing fixed until release. Move the selected project tracks
and their descendants in project order. Preserve strip IDs, clip state and
selection. Scroll the source bank near its edges and keep Master pinned.
Escape, loss of focus and a release outside the bank cancel the edit.
The cross-platform app commits one shared `MoveTracks` edit for a valid drop.

## Header text

Track, group, Return and Master names use the shared Outfit Semibold font
(weight 600), in Mixer and Timeline’s Track mixer. Measure the same font when
centering each icon/name pair. Preserve header sizes, colors and truncation.
Timeline track and beat-subtrack name headers use the same font at their existing
size. Inline rename fields keep their existing editing style.

Master strip headers use the shared neutral `unit_header_fill` color in Mixer and
Timeline’s Track mixer, at either selection state. Tint track, group, and
Return headers and their hierarchy gutters by mixing the stored track color
with the strip background. Use 45% track color in dark themes and 32% in light
themes. Mixer strip bodies use
`selected_track_header_background` when selected and `palette.panel` otherwise.
Track, group, beat subtrack, Return and Master header names and icons use standard
palette text in Light mode and white in Dark and Silver. Apply the same colors at
both selection states in Mixer and Timeline’s Track mixer. Selection remains UI
state and retains its existing gestures and effect targeting.

The same Mute and Solo controls appear in track and layer headers. Use Blue
Grey (`#78909C`) for Mute, the transport Loop color for Solo, and the
transport Record color for Record Arm. Use the semantic label color and blend
18% of it into the theme panel for the fill while a button is selected,
pressed, or focused. On a track ready to record, use a red R with the standard
unselected fill, including its normal hover treatment. Retain the disabled
appearance and the recording guards.

## Accepted behavior

Every non-Master strip shows a read-only output-destination row directly below
its colored name header, before the send rack and output controls. Fill the strip’s
available width within the send rows’ horizontal margins. Use the shared strip
padding plus the send row’s `menus::ITEM_PADDING` inset on each side. Keep the
row eight points below the header and retain the standard eight-point gap below it. Use a one-point
theme border, five-point corner radius, standard control height and Small text.
Place Lucide `ArrowRight` before the destination, using the standard 16-point
artwork, a four-point gap and secondary icon color. Center the icon and visible
text together. Truncate long names and expose the complete destination in the
hover text and accessibility label.

Resolve the saved `group_id` against current project tracks each frame. Show the
immediate parent group’s name, including for nested groups. Root audio, MIDI and
beat tracks, root groups and Return tracks show `Master`. Master has no row.
Renaming or reparenting updates the label without stale references. Painting the label
does not change routing, selection, project history or playback.

`ui::mixer::mixer_output_destination` owns this shared presentation. Both Mixer
and Timeline’s Track mixer call it through `mixer_strip`. Include the row and gap
in the shared minimum strip height. Preserve alignment of faders, meters and
bottom controls across tracks, groups, Returns and Master.

## Validation

Check root and nested destinations in both views and themes, Small text, border
width and placement, ArrowRight artwork, long-name truncation, group renaming and
reparenting. Master must have no row. Painting leaves the project and dirty state
unchanged. Retain existing output-spacing and narrow-layout checks. Native
appearance and scaling require separate checks; record results in
[validation history](../validation/README.md).

## Effects Stack

Place the stack below the routing controls. Draw one divider above the stack
and one above the Sends section. Use the send row's joined power and menu
surface. Effects rows span the available width and have no level knob. Both
**+ Effect** and **+ Send** fill the routing-row width. Provide separate
targets for the power button, name, and replacement menu. The native
menu uses the platform's up-and-down chevrons. Use a neutral power glyph
on an accent-tinted button surface when enabled. Bound the Effects and Sends
sections to the vertical space available above the aligned output controls.
Let a short section share its unused space with the other section. Keep
each overflowing channel stack independently scrollable. Use the shared
overlay rails, visible on hover or during scrolling. Keep Add buttons
reachable through the scroll. End the overflowing Effects viewport at the
Sends divider. The outer mixer can scroll if the fixed
controls and minimum stack heights exceed the viewport.

Show each strip's saved chain in processing order. This includes group, beat
parent, beat subtrack, Return, and Master chains. The power button uses the
existing effect bypass edit. The name selects the channel and focuses and
reveals the effect in the Effects Lane without a project edit. **+ Effect**
appends to the chain. The menu beside an existing effect reuses the Effects
Lane catalog and replaces only that position in one Undo step. Keep the
previous effect if the replacement cannot be loaded or its slot disappears.

Drag the name to preview a different position in the same chain. Only a valid
release commits the move as one Undo step. Keep the effect ID, its settings
and the other effects' relative order. Escape, loss of focus and a drop
outside the stack cancel the edit. The Effects Lane renders the same chain
order after the move.

## Output section resize

The divider above Pan resizes the lower section for all strips in the mixer,
including beat subtracks, Returns, and Master. Moving it up increases the
fader and meter height. Moving it down decreases their height. Keep the two
controls aligned and keep send rows above the divider. Use 150 points as the
default height for the Mixer and Track Mixer. Snap to the default when a drag
comes within six points. On macOS, play alignment feedback when the drag
enters the snap range. Store adjustments in application
preferences so they apply across projects and app restarts. Resizing only
changes the application layout.

On iPad, the same divider handles touches over the scrollable source and
Return banks and over Master. Vertical movement from the divider resizes the
shared lower section. Horizontal movement can still scroll a bank, and a
touch outside the divider keeps its normal control or scroll behavior.

## Escape selection

Mixer uses the shared view-level Escape handler. An unmodified, non-repeated
Escape clears the primary track, selected track IDs and Master selection directly,
including when other views retain selected clips. Preserve clip/range selection,
project, history and dirty state. Text editors and active gestures retain
precedence; reuse existing focus, popup, dialog and job guards. Remember Mixer
text focus across frames so cancelling a text field does not also deselect tracks.

## egui right toolbar

Reserve the standard Timeline toolbar width at the right of Mixer, outside strip
scrolling and hit bounds. Paint the standard panel fill and left divider. Place
Return and Master visibility toggles at the bottom, with Returns above Master.
Reuse the View-panel dispatcher, existing visibility state, icons, selected fill,
tooltips, accessibility and guards. Both visibility buttons stay next to the
status bar with the Effects Lane open or closed. Show Clip Settings and Track
Mixer disabled at the top. The effects collapse control stays in the Effects
Lane header. The right toolbar owns the single divider against Master.
Remove both toggles from the playback toolbar.

## Prepared instrument channel policy

Resolve instrument channel semantics during preparation. Auto-filter is stereo-capable
at layer, Output and track positions, including compiled beat-subtrack instruments.
Keep that classification in bypass and at zero Stereo phase because power and
phase modulation can change during playback. Use the existing stereo pan/send
coefficients; do not classify from instantaneous sample equality. Legacy mono
instruments without stereo-capable processing retain the mono pan law.

## Beat subtrack strips

Mixer presents each visible expanded beat parent followed immediately by its
subtracks, in saved lane order. Reuse the group disclosure, saved
`group_collapsed`, colored ancestor gutters, three-level cap and strip width.
Timeline and Mixer share disclosure and Undo/Redo. A collapsed enclosing project
group hides both parent and beat children. Hidden children continue processing.
The parent header is a group-style disclosure/name pair. Child headers use the
existing audio-lines artwork and shared centered semibold name/rename controls.

`mixer::strip` owns one shared strip renderer for project tracks, beat subtracks
and Master. A narrow target binding resolves identity, mix state and meter;
retain existing strip geometry, numeric/fader behavior, M/S, peak-reset controls,
selection fill and boundaries. Do not create synthetic project tracks or copy
mix state into a second model. Use the existing layer meter at
`(subtrack.id, subtrack.instrument.main.id)` and commit child gain, pan, mute and
solo through `Edit::Beat` / `BeatEdit::SetMix`. The child shows its parent name
through the shared output-destination painter. Child strips have no send rack;
the parent retains its sends. Reserve the same rack area and output divider so
faders, meters and bottom controls align with tracks, Returns and Master.

Selection reuses the beat owner/selected-subtrack state. Selecting a child keeps
its project beat parent as `selected_track` and targets the subtrack Main/Output
effect chain through the existing Layer effect target. Plain parent selection
clears child scope and restores parent-track effects. Multi-selection stays
within one beat parent; M/S acts through the shared batched beat mix action.
Rename uses the shared beat name editor. Delete uses the existing beat removal
transaction; the child context menu reuses the beat-header menu. Keep existing
text, recording, focus, drag, popup and job guards. Navigation and painting alone
make no project edit. Stable subtrack IDs own inputs, widget scopes and meter
handles through reorder/removal/restoration. Empty parents show only their own
strip. Do not place child IDs into arrangement clip/drop geometry.

Compute gutter clearance from visible beat children only in Mixer. Preserve the
existing Timeline Track mixer behavior. Keep source horizontal scrolling and
pinned Return/Master banks, output alignment and narrow-layout behavior.

The 2026-11-16 request supersedes the earlier parent-only Mixer restriction in
the beat design. It changes presentation and control access, not beat audio
routing, instrument ownership, callback work or project format.

## Native macOS Mixer

Group Timeline and Mixer with the Editor and Effects toggles in a single
glass capsule. Place the workspace buttons first, followed by a divider
and the two lower-panel buttons. Keep one project and playhead across
both views. Preserve track selection and scroll state when switching.
The Effects Lane follows the selected Mixer channel. The Editor button
returns to Timeline. Mixer exposes Command+3 and Timeline exposes
Command+1 in the View menu.

Show a stereo input meter in the leading gap of the Effects Lane and
Layer Effects lane when the chain contains an effect. Use the
same rails as the meters after each effect. Read the signal before the
first processor and preserve independent left and right peak holds.
Click the input meter to reset both holds. Keep the meter's position
ahead of the first effect as the lane scrolls.

Use 120-point strips with native fields, menus, and vertical sliders.
Align pan, fader, stereo meters, and M/S/R across the source, Return, and
Master banks. Snap fader drags at 0 dB only. Give a haptic tick when the
fader reaches 0 dB or passes a gain scale mark. Share the Timeline meter
readings and reset actions. Place Returns to the right of the scrolling
source bank with their own scroll position. Keep Master pinned and
remember both visibility toggles.
Place the Return and Master toggles in one glass capsule at the trailing
edge of the native Mixer window toolbar. Use neutral selection highlights
in both glass switchers. Draw a single divider between adjacent strips
and along the exposed right edge of the last strip.

Use the parent header’s tint for each ancestor gutter. Each gutter is one
quarter of the regular header height and continues across its descendants.
The tallest header area is 1.25 times the regular height with one visible
nesting level and 1.5 times with two. Align the names
and routing controls at the deepest visible gutter in the Mixer. Fill the
space from each strip's last ancestor band to its name with its own tint.
Start the leading strip divider where that tint begins. Continue the
divider above a nested group header across the matching ancestor band on
its descendants, including across a native drag gap. On macOS, apply the overlay scrollbar
style to the source and Return banks when they mount so the first layout
aligns their full strip height with Master. Keep the controls visually
steady during Group, Ungroup, and disclosure edits for groups and beat tracks.
Keep the project status from
resizing the transport as the edit commits. Show committed values in idle
Mixer fields and keep a draft only during editing. Update native control
appearance only when a displayed property changes. Keep Mixer and Effects
Lane controls visually steady when the window loses focus. Use focus to
gate editing input.

Drag source headers to reorder tracks or move them into or out of groups.
Horizontal motion changes the insertion slot. Vertical motion can start the
drag and chooses a visible nesting level. Drag above the Mixer source bank
to target the top level. Dragging a selected header moves the selection in project
order. Keep the grabbed strip under the pointer. Selected groups and beat
tracks carry all descendants, including hidden descendants, and each strip
moves once. Beat subtrack selections stay within their beat track. The
center of a group header appends to the group, including a nested group.
An empty group accepts its first child anywhere on its own tinted header.
Use the visible header position as strips slide during a native drag.
The slot between an expanded
group header and its first child inserts at the start of that group. Header
edges and ancestor gutters target insertion at their nesting level. A
floating strip starts below its parent gutter. Keep that gutter in the
source slot until the drag targets a different position. Each held branch
starts at its own depth until there is a destination. Carry the gutters
within each moving Group or Beat branch with the branch. Paint uninterrupted
destination ancestor colors across the full snapped gap, including for a collapsed
destination. Animate the source and destination gutter transitions
with the strip snap curve. Anchor the destination bands at the left edge so
they expand from left to right. Cap the combined depth at three levels. Empty space after
the last source strip targets the end of the top-level track list at any
height in the bank. Reuse the Effects Lane drag motion, midpoint snapping,
haptic feedback, edge scrolling, and Escape cancellation. Honor Reduce
Motion. Commit one project history edit on release.

Send controls target saved Return IDs. Use shared send validation and
defaults. Group each send's power toggle and Return menu on one rounded
surface with a divider. Place the gain knob beside the group. Use the
primary text color for the Return and Add Send menus. Keep mixer controls
visually steady while the audio worker applies a send edit. Creating a Return
from its send menu publishes both changes in one history edit. Drag a
Return header to reorder the bank. Catalog effect
drops target channel strips or the shared lower Effects Lane.
