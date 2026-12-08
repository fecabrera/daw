# Mixer strip output destinations

For operation, see [Mixer](../../docs/views/mixer.md). Timeline’s Track mixer uses
the same strip renderer; see [View panels](view-menu.md#timeline-track-mixer).

## Header text

Track, group, Return and Master names use the shared Outfit Semibold font
(weight 600), in Mixer and Timeline’s Track mixer. Measure the same font when
centering each icon/name pair. Preserve header sizes, colors and truncation.
Timeline track and beat-subtrack name headers use the same font at their existing
size. Inline rename fields keep their existing editing style.

Master strip headers use the shared neutral `unit_header_fill` color in Mixer and
Timeline’s Track mixer, at either selection state. Track/group/Return header
colors retain their existing behavior. Mixer strip bodies use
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

## Escape selection

Mixer uses the shared view-level Escape handler. An unmodified, non-repeated
Escape clears the primary track, selected track IDs and Master selection directly,
including when other views retain selected clips. Preserve clip/range selection,
project, history and dirty state. Text editors and active gestures retain
precedence; reuse existing focus, popup, dialog and job guards. Remember Mixer
text focus across frames so cancelling a text field does not also deselect tracks.

## Right toolbar

Reserve the standard Timeline toolbar width at the right of Mixer, outside strip
scrolling and hit bounds. Paint the standard panel fill and left divider. Place
Return and Master visibility toggles at the bottom, with Returns above Master.
Reuse the View-panel dispatcher, existing visibility state, icons, selected fill,
tooltips, accessibility and guards. When the effects lane is open, keep both visibility buttons at the bottom of
the upper rail, immediately above the effects lane's right toolbar. When closed,
the upper rail fills the workspace height and the buttons remain at its bottom.
The effects collapse control stays in the lower rail. The upper right toolbar
owns the single divider against Master; Master must not add an adjacent border.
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
