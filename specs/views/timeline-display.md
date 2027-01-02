# Timeline display state

Draw the playhead line from the bottom of the ruler across the arrangement
lanes and track workspace. Draw it over lane content and below the scrollbar.

During playback and recording, follow the displayed playhead in the main
Timeline. Begin scrolling when it reaches the right margin. Use the
smaller of 96 logical points and 20 percent of the viewport width. Scroll
before laying out the ruler,
lanes, clips, and recording previews. Keep the lower editor viewport
independent. Honor existing scroll bounds. Bring a wrapping loop back into
view when the playhead lands left of the viewport. Yield to pointer gestures
and manual pan or zoom. Resume after the playhead reenters the visible
area before the follow margin, or after a transport restart.

Reserve a 16-point gap after the track header column. Align the ruler,
arrangement lanes, track lanes, and horizontal scrollbar at the far edge of
the gap. Keep the Master header at the width of the track header column.
Horizontal separators below the ruler and between rows span the gap.
In the SwiftUI preview, extend each lane's row shading and selection highlight
through the gap.

Use the corresponding Mixer header tint for each Timeline track stripe and
ancestor gutter. Resolve the tint from the active theme and the stored track color.

Draw the neutral track-header background, header divider, and time grid across
the visible main track viewport. Keep these fixed on the vertical axis when
the scroll document moves, including at elastic scroll edges. Use the ruler's
horizontal grid coordinates. Scroll row shading, clips, and row drop targets
with the tracks.

## Shared knob face

Use the Native Preview knob face in the shared egui knob painter for Timeline,
Mixer, instrument, and unit controls. At the standard 28-point size, use a
10-point face radius and a 13-point outer rail radius. Scale those radii with
the control size. Keep the outline, pointer, and reference ticks one point
wide. Use the input surface color for the rail and the selected accent for the
value arc. Tint the face and outline with low-opacity primary text color.
Keep the compact Timeline face at 22 points within its 28-point slot.

Gain fills from the minimum. Pan shows the distance and direction from center.
Keep each parameter's reference marks, labels, and modulation indicators.
Shape and mode selectors use a neutral rail and highlight the selected diagram
or label.

## SwiftUI Timeline Preview appearance

Expose System, Dark, and Light in the native Settings window. Store the
choice in app preferences and apply it to the timeline and Settings windows.
Default to System and follow the macOS appearance in that mode. Use the
selected accent for native controls, clip selection, the playhead, and
the Pan and Gain value arcs. Draw the inactive portions of the knob arcs in
the same color as the level meter rails. Use the matching egui input surface
color for each built-in theme. Native follows the Dark or Light rail color.
Use the egui timeline knob size of 22 points in a 28-point layout slot,
including for Master. Extend each arc inward to meet the knob face. Pan
and gain knobs snap to center and unity and give a haptic tick there.
Fill both zoom sliders with the selected accent.
Size the track toggles to 22 points square, matching egui. Keep Mute and
Solo in the same rounded frame with a short divider. Leave an 8-point gap
before Record Arm. Use egui's Blue Grey and panel blend for active Mute.
Keep the Add Track icon in the primary text color.
A built-in theme sets the timeline surfaces and its matching appearance mode.
Changing to an incompatible mode restores the Native theme. Use the macOS
Settings dialog and its system tab appearance. Use the selected accent for
controls and primary actions in app sheets. Keep secondary buttons neutral.

Place Page Frame in the Appearance tab. Enable it by default and store the
frame toggle, accent tint and strength, width, corner radius, and full-screen
behavior in app preferences. When visible, inset the sides and bottom by
the frame width. Measure the native top bar from the window content layout
rectangle and add only the positive difference between the frame width and
the top bar height above the content. Update the measurement as the window
layout or full-screen state changes. Clip the timeline to the selected
corner radius. Extend the window toolbar material through
the frame surround. The tint option defaults to off. When enabled, apply
the selected accent over the shared material at the selected opacity, from
0 to 100 percent. Default to 18 percent. Toggle the frame with
Option+Command+F and honor the selected full-screen behavior.

Enable egui Page Frame by default and store the toggle, width, and corners in
application preferences. Match the native Appearance sliders in 1-point
steps. Frame width ranges from 2 to 20 points and defaults to 8. Page corners
range from 0 to 20 points and default to 10. Apply the width between the
visible catalog, main workspace, and lower pane. Keep the right inspector
inside the main frame and align outer panel edges to the toolbars and status
bar. Start the lower pane header at its upper border. A hidden panel reserves
no gap.

## SwiftUI Timeline Preview audio settings

Discover devices using the shared output catalog. Persist input and output
identities separately from project data. Open the selected output on the worker
and keep the accepted stream until its replacement opens. Stop at the current
playhead on success. Selecting an input does not open a capture stream. Use the
shared project sample-rate and buffer-size choices as defaults for a fresh
demo. Apply the defaults through the shared project audio-settings transaction.
Use saved project quality for an opened project.

## SwiftUI Timeline Preview playback

Extend the right divider of the track header column through the tracks panel
header and the Markers, Tempo, and Signature headers. Make the Tempo lane and
its header twice as tall as the Markers and Signature lanes. Draw the SwiftUI playhead
as one overlay from the ruler through the arrangement and track lanes. Add a
horizontal divider at the bottom of the loop band. Use the same themed
border color for the divider across the top of Master as for the other
track dividers. Use the
shared Rust project loader, audio preparation, render plan, and audio output.
Apply the main Timeline's follow margin, loop-wrap recentering, and manual
navigation suspension to the SwiftUI viewport. Snap ruler seeks and loop
endpoints to the nearest visible grid line in bounds. Moving a loop snaps the
start and preserves its frame length. Sample Shift for the preview and again
at release to bypass snapping.
Use the loop selection's 3-point corner radius and 1-point inner border for
Marker and Signature blocks. Keep their neutral fills and draw the outline
with the current theme's foreground tones. Increase the border contrast when
the block is selected. On macOS and iPadOS, reuse the loop selection's inset
handles at the visible ends of the boxes. Dim the handles at the first
Signature's fixed start and the final Signature's open end. Use the
clip-trim cursor over resizable edges on desktop. Connect Tempo points with
straight lines, including vertical lines between points at the same frame.
Hover near the line to preview a point at the snapped frame and
its active BPM. Highlight an existing point when it is hovered or when the
preview snaps to it. The preview leaves the project unchanged. Double-click
empty Tempo lane space to insert at the previewed frame and its active BPM.
A double-click removes only the clicked point. The starting point stays
in place. Use a Tempo point's context menu for numeric entry. Hold Option
(Alt) when starting a drag to preview a duplicate and keep the source point.
Commit the copy with a new ID on release. Two points at the same frame must
have different BPM values. Releasing a point at the same frame and BPM as
another point keeps the destination point and merges the dragged point into
it. If the origin takes part in the merge, retain the origin ID. Show both BPM
labels at a shared frame. Separate the labels vertically when the points are
too close for the labels to fit beside them. In the native app, pulse once
when a drag reaches another Tempo point at the same frame and BPM. Pulse
again only after leaving and reaching a match. A matching snap requests one
pulse even when the drag reaches both the frame and BPM on the same sample.
The View menu and arrangement lane headers expose visibility for each lane.
Save and Save As capture the current Timeline zoom, horizontal and vertical
scroll, track height, editor height, and lane expansion in the shared project
display metadata. Reopen at the saved layout. Keep display changes outside
audio edits and Undo.
Give native haptic feedback when a gesture reaches a new snap target in the
ruler, loop band, track height slider, clip edits, or track reordering. Hold
each pulse to one per target until the gesture leaves that target.
The arrangement lanes apply marker, tempo, and signature edits on the
playback worker through the shared project history. Use the lane header
buttons to add at the playhead. Keep their appearance steady during ruler
scrubbing and arrangement block drags. Accept edits after the ruler gesture
ends. Open an event to edit
its label or timing value, drag to move it, and use Delete or the event menu to
remove it.
Keep the starting tempo and signature in place. Shift bypasses position
snapping and reduces BPM drag sensitivity. Use the shared section and
signature edge transactions for boundary edits.
A click in a visible track row selects the track from its header or the
clip-free part of its lane. This includes beat subtracks, Returns, and
pinned Master. Highlight the selected Master across its row. Clicking
below the scrolling track rows in either pane clears track, subtrack,
Master, and clip selection. Clip hits and drag gestures retain their
existing owners. On macOS, use the first click release to select a Beat
or Group row or a clip-free MIDI lane. Use the AppKit click count and the
previous target to recognize a second click on the same name, lane or clip.
Include crossfade hit areas in the clip target. A single click on a clip
after clicking Master or a track header must still select or toggle that
clip, even within the double-click interval. A double-click opens and fits
the clip, renames a track or creates a MIDI or Beat pattern according to
the target.
Shift-click or Command-click toggles membership in the track or clip
selection. Drag the name or empty space of a selected track's header to move
the selected tracks in project order. Drop at row edges to reorder or in the
center of a group to append to that group. Move dragged headers and lanes with
the pointer. Reorder surrounding rows once the leading edge of the dragged
row crosses the midpoint of its neighbor. Respect Reduce Motion for the
surrounding rows. Preserve complete group subtrees and commit on
release through the shared track move transaction. Escape or loss of window focus
cancels the drag.

In the SwiftUI preview, Command+G and Command+Shift+G invoke the shared group
and ungroup edits. Group selects the resulting bus. Ungroup selects its
former direct children. A secondary click on a selected header retains the
selection. A secondary click on an unselected header selects that row. The
native header menu uses the egui action order. Track Bounce from either menu
or Shift+Command+B renders the eligible selection on the playback worker
and publishes the result as one history entry. Input remains disabled.
Dragging from an empty area selects intersecting whole clips. Shift toggles
membership against the selection at the start of the drag. In Swift, let
only the rectangle overlay observe pointer motion. Reuse the displayed row
order, scale and viewport for hit testing, including in Fit Arrangement.
Keep the live clip IDs and primary clip together on the drag. Each clip
observes its own highlight for its outline and accessibility state. Update
only the highlights that change, including those on crossfades. Keep each
clip's observation key stable through release or cancellation. A crossing
must not rebuild unrelated lanes or clips. On macOS, isolate the layout of
audio rows that contain clips. Keep the native view bounded to the visible
page and adjacent pages. Use the full lane for selection and scrolling.
The inspector, lower editor, meter targets and export command use the live
selection. Observe the primary clip separately for editor focus. On a
pinned track, use the primary clip
if it belongs to that track, or the first selected clip on that track.
Adding another clip with the same focus updates the form and the affected
Audio Editor outlines and accessibility states. Keep the waveform viewport
and peak drawing independent of those membership changes.

Use the same initial Audio Editor scale and offset for the ruler, visible
clip window, waveform requests and scroll position. A matching Fit Clip
request takes priority over a saved view. Otherwise restore the saved view,
fit the first cycle on first use, or keep the current time position when
reattaching. Observe saved viewport changes outside the Timeline layout.

Avoid a project search when the selection becomes empty. During a drag,
the last audio view can stay mounted behind the empty prompt. Keep it
out of input, navigation, analysis and accessibility. It must not supply
a selected track, meter target or edit target. Discard it on release or
cancellation. Apply the selection at the release
position even if the last move had the same result. Select the owner tracks
on release. Restore the starting clips and primary on cancellation.

Command-drag
in a track lane selects a time range across visible lanes, with grid
snapping and Shift bypass. Drag within the range to move it, hold Option to
copy, or press Delete to remove only the selected time. Command+X,
Command+C, and Command+V cut, copy, or paste the active range or whole-clip
selection. Paste aligns the earliest whole clip to the playhead and preserves
relative clip timing and track gaps. Cut and paste each commit in one history
step. With the Timeline clip area focused, Command+A selects all clips.
With lower editor clip controls focused, it selects clips on that track.
Expose the same actions and shortcuts in the native Edit menu. Route them to
the focused clip area, MIDI note grid, or native text field. Paste Replace
requires a compatible MIDI clipboard and selected notes. Reject the full note
paste when it exceeds the editable pattern range. With an effects lane focused,
Select All selects its effects. Preview and commit range edits using the shared
clip slicing and placement transactions.
Opening the lower editor transfers keyboard focus to its content. The MIDI
editor starts with note focus. Closing the editor with its close button or a
toggle restores focus to the Timeline clip area. Opening Effects Lane gives
the lane focus. Delete and Forward Delete target clips in the Timeline,
the Audio Editor, or the MIDI clip strip, and notes in the MIDI grid.
The Audio, MIDI, and Beat editor toolbars share a 36-point height and an
8-point leading inset. Align each mode switcher to that inset. In Beat, place
the step mode first, then Clip length and Resolution. Place Edit before
Audition after the divider, as in MIDI.
Show Edit in all three toolbars. The MIDI menu targets notes. Audio and Beat
apply clip commands, paste at the playhead on the displayed track, and scope
Select All to that track. Keep the Beat menu available on empty tracks.
The macOS toolbar groups Timeline and Mixer, a divider, then the Timeline
Editor and Effects Lane toggles in one glass capsule after the BPM readout.
Show selection with a neutral highlight on the glass. The Timeline Editor
toggle shows a waveform with a pencil badge. Click the active toggle again
to hide its panel. The Timeline Editor keeps its resizable
height. The Effects Lane uses the expanded egui unit height of 218 points
plus the native header and lane margins. Choose Edit to open the editor.
In both desktop apps, double-clicking an audio, MIDI, or beat clip in the
arrangement opens its editor and applies Fit Clip. Use the same time range
as the editor button, including for loops. Repeat the fit when the editor
already shows that clip. The Effects Lane shows the shared serial
chain for the selected track, beat subtrack, or Master. Add effects from the
lane menu or Catalogs. Reorder, duplicate, bypass, collapse, and remove units
in the lane. Native controls edit built-in settings through shared project
history, and the EQ graphs use the shared filter responses.
Use the egui unit shell geometry and colors in the native Effects Lane.
Keep the vertical name and power dot on the left and the modulation cap on
the right. Use a uniform background behind the name and power dot in a
collapsed unit. Drag the name rail to reorder the whole unit and its output meter.
Reuse the strip drag behavior with each unit's measured width. Commit the
new order on release. Double-click the name rail to collapse or expand the
unit. Drag units from the Effects catalog into the chain. Show translucent
units with their default controls above the chain. Move the units horizontally
with the pointer at the name rail. Use the same midpoint thresholds as
reordering to slide adjacent units aside and preview the drop position.
Scroll at the lane edges during the drag. Give haptic feedback as the drop
position changes and add the units at that position on release.
Use the modulation dot to expand its connection strips inside the shell. Create,
edit, reorder, duplicate, bypass, or remove connections through the shared
project history. Show native source and destination menus and use the shared
parameter limits for signed amount controls. Audio source selections show
their sidechain controls. Built-in effects use named strips and the shared
SwiftUI knob face for rotary controls. Auto-filter uses diagram selectors
for its shape and waveform, a two-position rate mode control, and a stepped
note-rate knob. Built-in units follow the egui strip and control order. Use
52-point control rows and compact rows in four-control bands. Show editable
values with their units and endpoint labels where specified by the unit.
Center power buttons and titles in a shared 18-point footer. Draw the
power glyph and its button circle around the same center. Keep the lane
controls visually steady while the audio worker applies an effect edit.
Snap a rotary control near its default during a drag and give a haptic tick
when it reaches the default or passes a scale mark. Read effect defaults from
the same catalog state used to create units. Give a haptic tick whenever a
choice or stepped value changes from user input. Commit a drag on release.
Shimmer Reverb's Time and Sync modes share the Pre-delay row, and Dry/Wet
occupies the third output row. Draw the selection outline with the same
radius as the unit shell. Multiband EQ, Multiband Compressor, and Exciter
support reordering from each band's grip, title, empty space, or context
menu. The band follows the pointer. Adjacent bands slide aside and the
snap produces haptic feedback when the destination changes. The compressor
stores display order separately from processing order. Exciter keeps
crossover frequencies attached to their positions.
Use the same drag behavior for modulation strips. Move an audio sidechain's
controls as part of its modulation strip.

The native EQ plots show the combined response, individual band traces,
numbered band markers, and the live spectrum. Compressor and Expander show
transfer curves, detector position, and gain reduction history. Multiband
Compressor switches between the spectrum and crossover view and each
band’s transfer curve. Transient Shaper uses the shared gain preview.
Use the shared EQ and dynamics plot gestures in the native lane. Select
the hovered handle on click or drag and clear selection on an outside
click. Track variable bands by UUID. Show parameter values on hover.
Support EQ axis locking with a 12-point switch distance, Command for Q,
and Shift for fine adjustment. Dynamics curves use Command to lock
threshold and Option to lock ratio. Multiband Compressor draws editable
crossovers and threshold lines in its spectrum view. Clamp crossovers
between adjacent boundaries with a minimum 1 Hz gap.

Keep one temporary draft per gesture. Show the draft in the curve and
knobs and coalesce preview plans on the playback worker. Read modifiers
throughout the gesture. Restore the saved plan on Escape, focus loss,
target invalidation, or dismissal. Commit all changed parameters in one
effect transaction on release.

Loudness Meter shows measured values and switchable Momentary and
Short term history. Hold, Resume, and Reset act on the live meter.
Show the live stereo output in the gap beside each built-in effect. Click
the meter to reset both held peaks. Show live band levels or gain change in
their strip rails. Solo in the three reorderable band banks auditions the
band by ID and remains session state.
During playback, refresh live readings for effects in and near the visible
lane. Pass scroll position to the meter task without invalidating the lane's
layout. Collapsed units request stereo output levels only. Decode snapshots
away from the main thread. Send new spectra directly to the native plot
layers. Core Animation interpolates from the displayed trace toward each
new reading using a close approximation of egui's 35 ms spectrum follower.
Request up to 60 updates per second for the spectrum animation.
Use shape-preserving curves through the measured bins and clear the trace
when the signal is unavailable or the unit leaves the monitored area.
Update the arrangement playhead, readouts, and level meters independently.
Reuse clip waveform artwork when its inputs and size stay the same.

Expose the shared File command order and shortcuts in the native menu.
Open an empty project using the application audio defaults at startup and
after Close project. Show the grid and normal controls in the empty timeline.
Project Settings edits the saved project name, rate, output format, buffer
size, and stretch engine in a draft. Lead with the editable name and show
the saved folder as secondary text beneath it. Keep both in their own
section above the audio controls. Align the dropdowns and the buffer
duration value to the trailing edge of their rows. Use the window frame
material and tint when the frame is enabled. Publish processing changes only after
the project worker prepares the replacement. Route Save, Save As, Export,
Collect sources, and Clean up sources through the shared project operations.
Prompt before replacing or closing an unsaved project.

Remember visibility and preferred size for Catalogs and Timeline Editor in
application preferences. Use the divider between Catalogs and the timeline
to resize the sidebar and the divider above Timeline Editor to change its height.
Audio uses the existing waveform preview and trim transactions. Optional
transient analysis runs on a cancellable worker using the shared detector
and projects markers through the clip's source position, including repeats.
The piano roll shows all MIDI clips on the active track in project time.
Key selection by clip and note ID. Commit multi-clip note edits through one
batch of immutable pattern replacements. Show subsequent loops as
read-only. Keep note height and horizontal zoom independent.
Show dimmed source content in repeated audio, MIDI, and beat clip cycles.
Include those cycles in the lower editors' horizontal scroll range. Fit the
first cycle for audio and MIDI. The beat grid fits the full source when
unlooped, or fits through the first wrap when looped. Begin the read-only
repeat preview at that wrap and end it at the arranged clip end. Follow
playback horizontally through repeats and transport loop wraps using the
arrangement's follow margin and manual-scroll behavior.

Use the arrangement fit control and zoom slider style in the piano roll
and beat grid. The beat Subtracks header uses the same font size as its
rows and contains the Add Subtrack button. The source ruler shares that
header row. Use the shared ruler and its zoom-dependent subdivisions on
the beat source clock. Use native overlay scrollbars for both pattern
editors. Keep the arrangement ruler, track headers and Master row anchored
to the same origin when legacy scrollbars use space.
Move whole clips from their title bars. Preserve their time and track offsets,
with Shift bypassing placement snapping
and Option copying at release. Show the native prohibited cursor whenever
the placement is invalid. Preview and commit through the shared project
placement transaction. Prepare replacement media on the playback worker and
send the updated arrangement to the active audio output.
Use the shared core transactions for waveform trim, repeat, stretch, linked
audio boundaries, and fade edits. Preview the full result, including other
clips and new pattern sources, before preparing the committed result.
Show the cursor for the edge action determined by the clip drag hit test.
Draw the loop and stretch glyphs in black with a white outline on a
transparent cursor image.
Option changes the cursor to stretch. Shift marks movement without snapping
for actions that support it. Command indicates time selection.
Show a vertical line at each visible repeat boundary when the cycle is at
least four points wide. Respect the clip's repeat phase. Use the musical
clock for MIDI and beat clips and sample frames for audio clips.
Merge compatible beat clips through the same command as audio and MIDI.
Use the shared Clip menu groups for the native clip context menu. Right-click
a selected clip to act on its selection, or an unselected clip to act on that
clip. Omit Import and Add pattern. Show Reverse only for audio clips.
Match the track header context menu groups in the main app and use shortcut
hints from the Track menu. Show the relevant creation actions for groups and
beat tracks. Offer track, group, and return creation when right-clicking the
empty area below the track headers.
Audio fade envelopes and transition curves use the shared fade model.
At a crossfade, extend the owner's visible clip over the blend and shorten
the neighbor's visible clip by the same amount. Use the standard clip header,
rounded corners, and selection border at the visible boundaries. Keep the
logical clip edges for editing and playback. Route clicks in the blend to
the owner. Draw the grid and both source waveforms under the header. Keep
separate waveform extrema for stereo channels and apply each source's fade
gain to both of its channels. For every opened project, the playback worker
reduces the shared loader's prepared peaks to bounded source previews and
publishes them before playback. Index previews by the source asset ID and use
the prepared frame count. Build merged audio previews from prepared compound
clip windows and cached peaks on the worker. Preserve stereo and silent gaps.
Use these bounded previews for thumbnails. For the Audio Editor, both
apps use the frame window from `daw_media::waveform::column_window` at each
visible logical point. Read prepared audio through `read_extrema` or walk
a merged clip through `Sources::compound_clip_extrema`. Include the next
sample at column boundaries. Respect the clip end, trims, loop phase,
reverse direction and stretch mapping. Use cached peaks for complete blocks
and nonblocking sample reads for partial blocks. Request another draw only
while fine detail is pending at less than one block per point.
The Swift worker shares immutable buffers with the editor. A source change
invalidates cached columns even when the clip ID and viewport stay the same.
A missing source has no preview. Place the stereo
channels in top and bottom rows. Shade each outer band once, and shade the area between the curves
twice on the extension side and zero times on the original side.
Pass precise scroll events over tracks to the native scroll views. Route
pan and zoom over the pinned Markers, Tempo, and Signature lanes to the main
Timeline viewport. Keep the lanes pinned while vertical pan scrolls the tracks.
Use mouse wheel and pinch events for zoom, with Shift selecting track-height zoom.
The preview worker owns the session and default device
stream. The Swift main actor sends commands and reads transport and stereo
levels from the worker. CoreAudio callbacks stay inside the shared output
implementation. Play opens output after preparation. Pause, Stop, seeks, loop
updates, and the metronome use the shared transport. Send loop and knob
changes on release. Mute and Solo update the opened session. Meter rails use
the output's track, beat subtrack, and Master levels. Draw each held peak as
a one-point line on the same dBFS scale. A stereo clip latch draws a red
three-point cap on each rail. Pause and Stop clear the live fill and retain
the indicators. Clicking either rail or their gap resets the meter through
the shared output handle without creating an Undo entry. Session changes leave the
project files untouched. Recording and third-party plug-in hosting are outside
this preview.

The toolbar position readouts seek by hour, minute, second, bar, or beat.
Dragging up increases the value. Shift reduces the drag speed for position and
tempo. While playback is paused or stopped, drag tempo in 1 BPM steps. Drag
the signature numerator in steps of one, or the denominator through 2, 3,
4, 6, 8, 12, and 16. Preview the signature on the grid and apply it on release.
Double-click a signature number or tempo to edit it in place. Enter applies
the entry. Escape or loss of focus cancels it. Only vertical motion adjusts
tempo. A tempo drag clamps at 1 BPM and responds immediately on reversal.
Use the shared timing edits to update playback and the arrangement together.

## Drag feedback

In the native macOS Audio Editor, clip titles start moves. An active group
keeps each clip on its own track and preserves the spacing between clips.
Apply Timeline's grid and clip-edge snapping at the editor's scale. Shift
bypasses snapping. Option uses stable copy IDs for the whole gesture.
Show the shared placement result in both panes and commit once on release.
Escape or loss of focus discards the preview.

Start a whole-clip marquee in empty waveform space. It selects every clip it
touches. With Shift, toggle those clips against the selection saved at press.
Escape or loss of focus restores that saved selection. A marquee uses the
editor's viewport, never the arrangement's. Clicking empty space seeks to
the project frame under the pointer. Later repeat cycles remain read-only.

The native MIDI editor uses the same move preview, snapping, copy IDs, and
marquee transaction. The MIDI marquee starts in the clip title strip. The
note grid owns its note gestures and notes take precedence over clip edge
targets. Draw mode and Command-draw bypass trim targets. Title edges repeat,
note-grid edges trim, and Option changes an edge drag to stretch. Use
candidate pattern assets when trim changes a source. Render the candidate
headers and notes in the piano roll without changing its zoom or scroll.

Track the primary pointer in input event order. Once motion crosses the drag
threshold, retain that visual state until release or cancellation, even if the
pointer returns to the start. Keep input ownership and release processing
independent so click actions, live adjustments and drop transactions keep their
existing behavior.

Use the visual state for drag-related disabled styling, moving range previews
and Timeline clip source and ghost opacity. During a pending press, preserve
normal brightness for controls blocked only by the gesture. A separate reason
for disabling a control keeps its normal disabled appearance. Remove drag
opacity before painting the release or cancellation frame. External file
previews use the platform hover events and clear on drop.

## Toolbar and sizes

Timeline offers a continuous Track height slider from 0 to 4 with 0.01 steps.
Size 0 is 22 points. From 0 to 1, height is `22 + 20 * size` points. Reduce
vertical padding to keep the compact header's 22-point controls visible.
At 22 points paint the clip title only. Keep the upper half of the clip edge
for repeat and the lower half for trim. From size 1, height is
`28 * size + 14` points. Sizes 1, 2, 3, and 4 retain their
42, 70, 98, and 126-point heights. Size 2 remains the default. Show the decimal value in the tooltip and
accessibility. Pointer input snaps within 0.15 of each whole number. Apply snapping in the slider value setter before painting, so
the handle stays at the integer throughout the snap zone. Keyboard input keeps
its 0.01 steps without snapping, so it can leave an integer.
Place the slider between Fit all clips and horizontal zoom. In egui, share the
editor zoom capsule between the two sliders. Use the same capsule surface for
both paired transport readouts. Keep the row-size and Fit buttons outside the
zoom capsule, separated by a standard divider. The expand/collapse
button sets size 2 below 2, or size 1 otherwise. Size controls remain disabled
during dialogs, jobs, track/name editing and active edit gestures.

Controls use `floor(size)` for their layout. Below 2, center the one-row name
and M/S layout in the available height, with gain/pan hidden. From 2 to below 3,
put icon/name in the top slot and mixing controls in the bottom slot; fractional
height becomes space between them. In egui, at sizes 3 and 4, insert the sends slot
between them. Center 22-point name/buttons and compact knob faces in these slots;
keep standard control sizes and use 7-point outer padding from 42 points.
The bottom slot has
M/S at the left and Pan then Gain at the right. All project tracks and nested beat
rows use the selected height so lanes, meters, previews and scrolling align.
Master remains 42 pt. The lower editor retains its own layout.

Each Timeline row uses one one-point bottom separator, inside the bottom padding
and outside the content slots. Do not add a top separator based on row index or
another bottom separator only for the final row. First, middle and last rows have
equal content and visible surface heights. Resolve the separator inset from the
following visible row’s depth, leaving expanded group/beat gutters open and
closing them at the next sibling/ancestor. Apply the same policy to virtualized
rows and clip preview restoration. The final Return shares the pinned Master’s
boundary rather than adding a coincident line. Keep the outer header width,
colors, hit areas, settings, project audio and undo behavior unchanged.

Render every installed send using the shared 22-point header-knob face in a
28-point slot. Disabled sends remain visible but disabled. Reuse send gain
mapping, silence reset, fine adjustment and capture behavior; identify the
Return in its tooltip. Overflow scrolls horizontally within the middle row;
do not wrap or grow the header. Commit changes with `Edit::SetTrackSends` and
retain send identities, routing, enable flags and other levels. Beat subtracks,
Returns and tracks without sends retain an empty middle row.

## Project persistence

The optional `Project.display` metadata includes `track_height` (legacy strings
compact/regular/large, or a numeric size from 0 to 4), `horizontal_zoom` (logical
points per second), `horizontal_scroll_seconds`, `vertical_scroll_points`, and
`arrangement_expanded`. Missing values default to Regular, 70 pt/s, zero offsets,
and collapsed arrangement lanes. Validation rejects nonfinite heights and
heights outside 0…4, nonfinite or non-positive zoom, and nonfinite or negative
offsets.
Fit all can produce positive zoom outside manual slider limits; retain it.
The saved vertical offset applies to the shared track list in Timeline and
Instrument.

Store Audio, MIDI, and Beat editor views in `display.editor_viewports`.
Horizontal zoom is logical points per second and scroll is the time at the
left edge. Audio and MIDI use project seconds. Beat uses seconds on the
pattern's local reference clock. Vertical scroll is in logical points, and
vertical zoom is the waveform amplitude or MIDI key-height multiplier.
A missing editor view uses the initial fit. Save writes the views as display
metadata. Local navigation preferences apply only while the project's saved
editor views match the baseline from that local session.

Store the preferred lower editor height in `timeline_editor_height_points`,
in logical points. The default is 300 points for new projects and old
manifests without the field. Require a finite, positive value. Capture the
last completed resize even if the editor is hidden. During a resize, capture
the height from before the drag. Clamp the displayed height to the current
window without replacing the preference. Keep panel visibility independent
of the saved height.

Capture current display state in regular Save, blocking Save, Save As and
Collect project sources snapshots. Collection carries save-only presentation
separately from the immutable model/history fingerprint; keep stale-job checks
unchanged and apply the written display metadata only after confirmed publication. Restore it after successful project installation; apply vertical
offset to the main track scroll area once, then record actual clamped scrolling.
New projects reset to defaults. Failed loads retain the current display. These
are presentation values: they do not alter audio, mark an edit, or enter Undo.
Save records them even when there are no audio/model changes. Do not restore
presentation metadata on audio preparation or Undo/Redo. Exclude it from
history checkpoint comparison, as with the navigation-only playhead.

## Checks

Cover all three slider positions, toolbar order, modal/drag guards, row geometry,
lower editor independence, send editing and overflow scrolling. Round-trip real save /
open snapshots for every size and retain legacy/default validation. Native UI
and platform checks are separate from automated egui and project checks.

## Timeline clip selection shortcut

When the Timeline clip area owns keyboard focus, Command+A on macOS or Ctrl+A
on Windows/Linux replaces the time selection with every clip in the project.
Include clips outside the viewport and in collapsed groups. Retain the primary
clip if it is still present. Text fields, other panes, active gestures and
modal dialogs retain their own shortcut handling. Selection does not change
project data or history.
