# MIDI patterns and oscillators

Implementation requirements and design records. For user instructions, see the [user guide](../../docs/views/editor.md).

MIDI tracks use immutable pattern sources, a piano roll in the Timeline editor pane, and layered instruments in Instrument. Audio tracks retain their own source behavior.

## Oscillator waveform display

Each expanded oscillator strip replaces its Waveform knob with a phase-domain
preview and the canonical Small-text Waveform dropdown. Show one cycle of Sine,
Saw, Square or Triangle across 0–100% phase, at a fixed vertical scale. Pitch
changes the cycle duration rather than the displayed cycle count. Keep the same
shape while stopped or playing; do not sample or detect a period from mixed audio.
Exclude Gain, modulation, note phase, other sources, Amplitude and effects. Use
accent color while the source/unit is on and secondary grey when off.

Retain the 52-point first-row allocation: a 26-point graph, a four-point
gap and a standard 22-point selector. Center the 70-point selector over the
52-point graph. Keep the shared 161-point source strip, Pitch/Gain row
positions, footer, Plus and Out geometry. The dropdown uses the shared popup,
Small text and two submenus. Basic lists Sine, Saw, Square, and Triangle.
Noise lists White noise, Pink noise, and Brown noise. Retain accessible selector naming,
source context menus, drag exclusions and release-only project edits. The preview
is read-only; selecting a shape updates that source through the existing instrument
edit. Hide the preview and selector with other controls in compact/collapsed views.

Use a fixed illustrated trace for each noise choice. Its bandwidth varies
with the type, and its appearance follows the shared preview colors.

Draw bounded analytic periodic shapes in the UI. Draw the preview without creating or clocking an audio processor.

The Oscillator header context menu lists Enable or Disable, a shared divider,
Remove oscillator, and the source replacement actions. The header removal
action removes all oscillator strips and their routes from that layer in one
undoable instrument edit. A strip context menu removes only its own oscillator.

## Velocity lane

Pin the Velocity lane below the note grid. Use the piano roll’s horizontal
viewport and show one cell per visible note in the first cycle. Use the Beat
Editor’s bottom-up fill, numeric label, and absolute 1–127 pointer mapping.
Lay out notes with the same visible onset side by side in pitch order.

A stroke changes the notes it crosses. Interpolate pointer samples to include
cells between input events. Preview changes during the stroke. Release to
commit one source edit per changed clip in a single undo step, or press Escape
to cancel. Keep the notes’ selection, pitch, timing, and IDs.

## Selected-note velocity control

Show a horizontal Velocity slider in MIDI options for the current MIDI track.
Keep its row visible but disabled with a default readout of 100 when no valid
notes are selected. Use the standard ControlPanel field row with Small text,
label at the left and slider at the right. Reuse horizontal zoom's 4-point rail
without trailing fill, circular handle and 14-point interaction height. Use Small
text for the 32-point numeric input. Reserve the input and standard control gap
inside the panel inset. Hide the row on other track kinds.

Keep velocity independent of scale snapping. Use integer velocity 1–127; display
the first selected note in track/pattern order when values differ. Apply changes
as one shared offset to all selected notes. Clamp that offset at the group's
minimum and maximum so every velocity stays within 1–127 and all differences
survive, including when reversing a drag at either bound. Commit one batch of
ReplaceMidiPattern edits. Preserve note IDs, timing, pitch, selection and
unselected source users. Reuse pointer history grouping for one Undo step per
drag and the existing asynchronous audio preparation path.

Disable the control during note moves, drawing or blocked editing. A marquee
changes selection only; it must not dim the options panel or track header. Keep
Root Off's disabled Scale/Snap appearance unchanged when selection starts or ends.

## Controls

1. In Timeline, choose Track > Add MIDI track. Keep creation, MIDI paste, and track duplication on the shared guarded actions.
2. Double-click empty space on a MIDI lane in the Timeline arrangement to create a one-beat pattern at the snapped position. Creation selects the clip and stays in the current view. Shift bypasses snapping. Existing saved pattern lengths remain unchanged.
3. Double-click a MIDI clip or choose Edit clip from its context menu to open and fit its pattern in the Timeline editor. The pane shows the selected track’s MIDI patterns on one piano roll. Unselected patterns have a visible border, including contiguous patterns; selected patterns use only the lighter header as their selection indicator. Select a clip in the strip or edit its notes to make it primary without moving the viewport. Select a track in the arrangement to change the track in the editor pane. Audio tracks use the waveform editor described below.
4. Click and drag empty piano-roll space to select all notes that intersect the selection box. Selection can span patterns and gaps on the selected track. Shift-click toggles a note without clearing other selected notes, including notes in other patterns. Shift-drag in empty space toggles the notes inside the box against the selection at the initial press; notes outside it retain their selection. Only first-cycle note regions participate in selection; repeated occurrences are read-only. The box captures its Shift state at the initial press. A Shift-click on empty space keeps the selection; a plain empty-space click clears it. Hold Command on macOS or Ctrl on Windows/Linux while clicking empty space to add a grid-sized note, or while dragging to draw from the start point to the end point. The modifier at the initial press selects the gesture mode; changing it during the drag does not switch modes. The starting row fixes its pitch. Drawing backwards uses the ordered time range. Preview the new note and same-pitch neighbor trims, splits, and removals; commit them together on release. Different pitches retain their notes and can sound together. Drag a note body to change its start and pitch. If the note is selected, move the whole selected group with one time and pitch displacement, including notes in different patterns. Hold Option on macOS or Ctrl on Windows/Linux during the move to duplicate those notes. Copies have new IDs and retain note duration and velocity; originals stay intact. The copy modifier can change during a move, and its state at release decides whether to move or copy. Select the moved notes or copies after release. Clamp the group together at source bounds and the MIDI pitch range to retain its spacing, allowing one-tick rounding between differently stretched patterns. Shift bypasses time snapping. A drag with no effective displacement creates no copies and does not mark a change. Drag either edge of a selected note to resize the whole selected group by one shared project-time change, keeping each note’s opposite edge fixed. Clamp the group when any note reaches a pattern boundary or its one-tick minimum length. Differently stretched patterns round the change to source ticks. Dragging an unselected note edge resizes only that note. Holding the copy modifier on an edge still resizes without duplication. Notes preview until release; changes across patterns commit in one batch. Escape or focus loss cancels a drag and restores the previous note selection. Double-click with the primary button and without Shift to delete a note. Secondary-click a note to open its context menu. A click on a selected note keeps the group; a click on an unselected note selects it. Repeated Shift-clicks toggle selection without deleting notes. Delete/Backspace removes all selected notes in one transaction. With notes selected, Delete and Backspace act on the notes.
5. Subdivisions and snapping use the shared Timeline grid in project time. Pattern edges, note drawing, note moves, and note resizes snap to absolute ruler positions within six logical points, with bars before beats before visible subdivisions. Positions outside that radius remain free. Clamp at source/project bounds before snapping. Shift bypasses snapping for each gesture and can change while dragging. Convert the shared result to source ticks for trimmed, repeated, and stretched patterns. Note gestures retain source limits and one-tick minimums; body-edge clip expansion pads the source instead of stopping at its old length. A click-created note lasts one visible project subdivision, converted to source ticks. Notes clamp to the pattern and MIDI pitch range. Velocity is 1–127, with a default of 100. Select a note and secondary-click the pattern header to adjust velocity or use the note actions; these controls do not add a permanent row above the piano roll. The editor pane shares project time, the playhead, the loop selection, and snapping with the arrangement. Its own ruler, zoom controls, and scrollbar use an independent viewport. The ruler, track strip, pattern borders, notes, and playhead share project time and the same horizontal transform. Display trimmed ranges, stretch timing, and visible repetitions at their arrangement positions; editing a repetition updates that clip’s source. Piano keys stay pinned while notes scroll. Below half a pixel per repetition, show pitch coverage; zoom in to edit individual notes at that density. A note draw started in a gap previews a new clip from the first to the last drawn tick. The preview stays within that gap and follows the current pointer in either direction. Releasing inserts the clip and its note in one transaction and selects both without refitting the viewport. Escape or focus loss discards the preview and retains the previous selection. Seeking and left-edge expansion clamp at project zero.
6. Drag either edge below a pattern’s header in the arrangement or lower piano roll to change its visible range. Shortening retains the source, every hidden note and complete note gates. Expanding restores hidden notes before adding silence beyond the source. Only padding creates a new immutable source; prepending silence shifts all note ticks and adjusts the source offset to preserve project timing within sample-frame rounding. Snap the edge’s project position, rather than rounding the drag distance; off-grid patterns can reach the ruler grid. Left resizing keeps the clip end fixed within tick/source/stretch frame rounding. Preview until release; Escape or focus loss cancels. The minimum visible range is one tick. Shift bypasses snapping.
7. In Instrument, select a MIDI track from the Tracks panel. The Layers panel uses the same neutral toolbar as Tracks, with a left-aligned title and a Plus button on the right to add a layer. Keep the toolbar visible while layers scroll. Tracks and Layers are instances of `panels.rs::ControlPanel`, sharing the 250-point column, full-height background, title/action toolbar, and one continuous right border painted after row content. The Layers title, Plus, and layer headers use that shared column. That column keeps the panel background through its unused space; empty header and unit space to its right use the workspace background (dark in the dark theme). Installed units use the panel background; unused space retains the workspace background. A newly created MIDI track starts with a default Oscillator and an enabled Amplitude Envelope in Layer 1. Every expanded layer has the full shared unit-panel height, including empty, source-only, and control-only layers. Double-click an installed unit header to collapse it into a full-height strip with a regular panel body and a power-only header cap, 26 points wide including its border, with the same centered 11-point title rotated bottom-to-top. Double-click the strip to expand; a single click does not toggle. Retain header context menus and all instrument parameters/audio processing. Collapse is saved per layer and unit in the project as `oscillator_collapsed` and each Envelope instance’s `collapsed` flag. Changing it marks the project modified through the shared instrument edit. Save/reopen and Save As restore it; row moves, view/track switches, and unit removal/re-addition retain it. Older projects with missing flags start expanded. Collapse does not change audio processing. Labels and the component drop area fill that height, and adding or removing units does not resize the row. Add sources, generic Envelope and LFO instances, and Amplitude through the component catalog. Populated Oscillator panels retain their Plus strip. The header’s Plus button appends another empty row; there is no Add layer footer. Each layer header shares the Tracks layout and `mix_controls.rs`: Audio Waveform icon/name on the first row, with adjacent gain/pan knobs without text inputs and M/S at the far right of the second row. Reserve the full name column even for short names, and align Solo and collapse at the same right edge. Keep the 6-point gap between M/S and the 7-point outer inset. Defaults are mute/solo off, 0 dB gain, and centered pan; older saved layers use these defaults. Toggles commit on release and knobs use the standard gain/pan behavior and shared value tooltips; the mix row has no numeric drafts. Solo is scoped to layers in that instrument and follows the shared track rule: solo takes precedence over mute. Apply layer gain and center-normalized equal-power pan after Amplitude, sum layers in stereo, then apply existing track gain/pan. Live mix changes ramp over 5 ms while preserving notes, phases, and envelopes; mute/excluded layers keep processing. Idle voices take new controls immediately. Save mix settings with layer identity and validate gain/pan through the atomic instrument edit. Each layer has independent sources and envelope settings. Missing components have no cards, text, buttons, or reserved widths. Installed components sit directly beside the layer column and one another, with shared thin dividers. The row label is separated from its controls by the same thin divider; units scroll horizontally within the row and layers scroll vertically. Right-click a layer label to remove that layer; keep at least one layer. Right-click an Envelope, LFO, or Amplitude header to remove that component while retaining its settings and connections. These actions commit on release through the shared instrument edit. No source means silence. A source without an active Amplitude modulation connection uses a 5 ms note gate. The Oscillator panel appears after the first source is added. It contains one vertical knob column per oscillator, arranged horizontally. Each strip has an 18-point circular Lucide Power button followed by an 11-point “Osc N” label with a 8-point gap. Center the pair below its knobs. The label uses primary text when on and secondary text when off. Retain the source number in the tooltip and accessibility name. On uses a red-tinted fill with a 1-point border and icon in the transport Record red. Off uses the secondary text color, matching the dim label, for both icon and border. The button controls only that source and provides a tooltip, accessible name, and on/off state. Mute preserves the source gain and settings. One 1-point theme-aware separator blended halfway between the panel and border colors separates every adjacent strip, including the final oscillator and Add, through the full strip body, from just below the unit header to the bottom border. Its contrast is lower than the panel borders. Each oscillator strip uses the shared panel padding equally on all four sides. Each oscillator strip uses the shared two-column geometry: 161 points wide, 19-point equal inner/outer gaps, no internal divider, and one centered Power/name footer, independent of the number of sources. Each strip owns its container and internal padding. All strips have the same height and meet at one separator, without extra gap spacing. The add strip has the same internal padding on all sides and an 18-point circular Plus button centered on both axes. Its visible circle uses the same shared renderer as Power, including border, inactive colors, icon scale, and hover feedback. The painted outer diameter, including the border, is 18 points for both controls. The whole add strip is one button: its background changes on hover/focus, and clicking anywhere in it, including padding, adds one default oscillator on release. Right-click a column or knob and choose Remove oscillator to remove that source. Removing the last source hides that layer’s Oscillator panel; the catalog can add it again. Other layers continue to sound. Scroll horizontally when columns exceed the available width. Its full-width header uses the active view-mode button background when on and the panel border color with muted text when off, with centered text with the mixer strip’s contrast rule, and the mixer strip’s compact height and font size. One thin divider separates the playback toolbar from Instrument, without an extra gap. Stack Waveform preview/dropdown, Pitch, Gain in the left column. Stack the joined Unison/Detune input group, Cents, Width in the right column. Use the shared input-group frame and divider for Unison/Detune, with staged numeric drag and text inputs for both values. Waveform and Unison/Detune use centered 70-point input footprints, standard 22-point height and 11-point text. The Waveform dropdown uses the standard arrow. Unison uses the shared selector label row. Retain 52-point column allocation and the shared strip gaps; input footprints extend equally within each strip’s outer padding. The waveform graph uses the remaining 26 points above a 4-point gap. Unison and Detune commit on release or text commit. Escape or focus loss cancels the draft. Pitch and Gain retain aligned standard knobs without parameter-name labels. Retain parameter names and current values in tooltips and accessibility information. Show the selected waveform name in its dropdown. Do not add pitch/gain value boxes. The Waveform row follows the one-cycle display contract above. Pitch steps by whole semitones and shows reference marks every 12 semitones, with a longer, brighter zero mark and a small current pitch value above it. Label the pitch endpoints “−48” and “+48” below their marks. Gain knobs support optional dB reference ticks; enable them in Oscillator from −∞ through +12 dB, with a stronger unity mark, the current gain in dB above it (−∞ for silence), and −∞/+12 endpoint labels. The panel has no oscillator checkbox or pattern-edit button. Use the dropdown to select Waveform and the knobs to adjust Pitch/Gain; their tooltips show current values. All knob types use the shared base widget, including drag accumulation, bounds or cyclic wrapping, choice diagrams, arrow-key steps, Shift for fine adjustment, and double-click reset. Pitch is −48 to +48 semitones, default 0. Source gain is exact silence (−∞) to +12 dB, default −12 dB, before track gain/pan. The shared gain knob supports Shift for fine adjustment.

Expanded layers keep the shared 244-point unit-panel height, including empty layers. Each layer lane has its own right toolbar, with a top-aligned expand/collapse button, outside its horizontal component scroll area. Reuse `lane_toolbar::bounds` and `show` for the effects lane’s 38-point panel rail, 24-point borderless button, 16-point icon, seven-point inset, hover/focus feedback, shared dividers and release behavior. Remove the button from the left layer header and return that space to the name. Regular layers use Lucide Arrow Up From Line to collapse and Arrow Down From Line to expand; Output uses the reverse directions. Keep toolbar bounds out of component/effect selection, scrolling, insertion and catalog drop regions. Collapsed layers use the shared Tracks row height (68 points): keep the layer header’s two control rows, and show only installed unit headers and their footer rows. Hide all unit knob rows; retain source Power/“Osc N” pairs, envelope stage labels, and Oscillator Plus. Preserve unit widths, enable state, parameters, and each unit’s independent horizontal collapse flag. When both the layer and unit are collapsed, use the first three letters of the unit name followed by three periods (“Osc...”, “Env...”, or “Amp...”) as the vertical strip title; otherwise use the full title. Empty layers retain this height and their full-width catalog drop area. Missing components have no placeholder cards, buttons, or reserved width. Adding units or scrolling horizontally does not change the chosen height. Save the layer’s `collapsed` flag in the project; missing fields default to expanded, including legacy instruments. Toggle on release through the shared instrument edit and mark the project modified. Retain this state through save/reopen, Save As, reorder, and view/track switches without changing playback or export. Disable the button during layer rename/reorder, disabled editing, or focus loss; exclude its press origin from background reorder gestures.

Patterns use the existing clip move, copy/paste, drag duplication, trim, loop, stretch, and overlap rules. Audio sources belong on audio tracks; MIDI sources belong on MIDI tracks. Wrong-type placements fail atomically. Moving a MIDI clip into new timeline space creates a MIDI track with its source track's instrument settings.

Double-click empty space in the lower MIDI clip header strip to create a
one-beat clip with the same snapping, Shift bypass, and selection as the
arrangement. Leave the lower viewport and current view in place. Clicks in
the piano-roll note area retain their note editing behavior.

When dragging a clip header edge to loop it, check whole repeat lengths from
the fixed edge before the grid, within six logical points. Use the saved
repeat length for a repeated clip and the visible length for a new loop. Keep
both header handles available on repeated MIDI clips. Clamp the selected
clips as a group and use the dragged clip to snap. Shift bypasses both repeat
and grid snapping. On supported Macs, pulse once when reaching a different
snap target or when the dragged note changes pitch during a move or copy.

### MIDI note actions

Place the Edit dropdown with a down chevron at the left of the MIDI toolbar.
Match the Fit clip button height. The dropdown and note context menu share Cut, Copy,
Paste, Paste Replace, Delete, and Select All. Cut, Copy, and Delete act on the full note
selection. Paste adds notes at the playhead in the active pattern. If the
playhead is outside the editable occurrence, paste at its start. Paste
Replace removes the selected notes and pastes into the pattern with the
earliest selected onset, starting at that onset.

The clipboard preserves relative musical time, duration, pitch, and velocity
across the selection. Pasted notes have new IDs. Reject a group that extends
past the editable pattern bounds. Cut, Paste, Paste Replace, and Delete each
use one edit.

Show shortcut hints in both menus. Use Command+X for Cut, Command+C for
Copy, Command+V for Paste, and Shift+Command+V for Paste Replace. Use Ctrl
on Windows and Linux. Route clipboard shortcuts to notes while the MIDI
editor has focus. Cut, Copy, and Paste act on clips or the selected time
range when the Timeline clip lanes have focus. Focused text fields keep
their own clipboard shortcuts.

Opening the lower editor transfers shortcut focus from the arrangement.
Closing the editor with its toggle returns focus to the Timeline clip lane.
Opening the Effects Lane takes focus there, including when it replaces
the editor. Clicking the clip lane returns focus there while the editor
is open. The editor’s top divider owns the
resize gesture and shows the vertical resize cursor while it can resize.

Command+A on macOS or Ctrl+A on Windows and Linux selects all editable
notes on the current MIDI track when the piano roll has focus. Include
notes outside the viewport. Count only the editable pass of each pattern
and exclude notes hidden by a trim. When the Timeline clip lanes have
focus, the same shortcut selects all clips. Present Select All in both
note menus and the application Edit menu.

## Editor options panel

Timeline, Instrument, and Mixer are the application views. The
Timeline Editor toggle and Effects Lane toggle share the lower workspace slot.
The editor starts closed. The standalone Editor view and its view shortcut
were removed on 2026-11-20.

Double-clicking an audio, MIDI, or beat clip in the arrangement opens the
Timeline editor, selects the clip, and fits it to the lower canvas. The
**Edit clip** menu action uses the same path. Fit audio and MIDI clips to their
visible Timeline range and beat clips to their full source pattern. Keep the
arrangement's zoom and scroll. An already-open editor refits the clip on
another double-click.

Use the selected track and the active clip on that track. Share the lower
renderer, options, viewport, and edit transactions across audio, MIDI, and
beat tracks. Timeline owns track headers, arrangement selection, and file
drops. Lower clip drags retain their track and content zoom. When the right
Clip settings inspector is open, it owns the shared audio clip settings.
With no supported track selected, the lower pane prompts for one.

Paint a single one-point divider flush with the top of the lower pane. Use an
invisible six-point hit area inside the pane for primary-pointer resizing.
Clamp its movement to keep room for the arrangement and lower controls.
Retain height across pane toggles. Escape, focus loss, or blocked editing
cancels the drag and restores the original height. Pane visibility, fitting,
and resizing are workspace state.

Overlay horizontal scrollbars within Timeline and the lower editor through
the shared timeline scrollbar implementation. Paint them after content, and
keep the content and arrangement viewports independent. In the MIDI editor,
overlay the horizontal scrollbar along the bottom edge of Velocity. Keep
the piano roll and Velocity lane at the same size when the scrollbar appears.

Use `ControlPanel::header` with a bottom `ControlPanel::row_dividers` separator for the options title. Label the lower section MIDI options for MIDI tracks and Clip options for audio tracks. The audio section calls the shared `clip_settings_body` for Name, read-only Source, Gain, Transpose, and the empty-selection prompt. Reuse Timeline’s validation, group edits, history, and release-only audio preparation; keep only section layout in the editor pane adapter. With no selected track, show the lower pane’s track-selection prompt.

`midi_editor_panel.rs` owns layout. Core `midi_options.rs` owns `MidiOptions`, `MidiScale`, validation, and input-only scale constraints. Store Root, Scale, and Snap to scale in each MIDI track’s `midi_options` field. Read the active track directly for controls, painting, and note gestures; do not keep an application-wide copy. `Edit::SetMidiOptions` commits options transactionally and rejects missing/non-MIDI targets or roots outside 0–11. Default missing fields through serde, omit an entirely default options block, and reject non-default options on audio/group tracks in project validation. The shared session history includes these saved fields; UI changes preserve track/clip selection and mark the project modified without preparing audio or requesting a renderer update. Keep save/reopen, Save As, Undo/Redo, track duplication, and track switching consistent. Defaults are Root Off, Major, and snapping off. Root Off disables both Scale and Snap to scale, removes scale dimming, and bypasses pitch constraints while retaining the scale and snapping choices. Provide Off plus all 12 chromatic roots plus Chromatic, Major, Natural minor, Harmonic minor, Melodic minor (ascending form), Dorian, Phrygian, Lydian, Mixolydian, Locrian, Major pentatonic, Minor pentatonic, and Blues scales. Disable scale controls without a MIDI track or during a note gesture. Keep the MIDI options and Clip options headings at the regular text size. Use the shared Small text style for the field labels, dropdowns, and checkbox. With a root selected, paint out-of-scale key rows with the background color, their labels with secondary text, and their note fills with secondary grey, including dense-repeat pitch coverage. Keep note selection fills and interactions; highlighting applies even when snapping is off and never changes source pitches. Root Off restores ordinary key/note colors.

Group Root, Scale, Snap to scale, and Velocity in a General card. Reuse the
Clip Options card and row styles. In the native editor, use the same
trailing-aligned system picker for Root and Scale as for the Clip Options
fade modes.

Snap a new note's initial pitch to the nearest scale pitch in MIDI 0–127, choosing the lower pitch on a tie. A nonzero pitch move snaps the dragged anchor within the full selected group's pitch bounds, then applies one common semitone displacement to preserve intervals. Other group notes can therefore remain outside the scale. If those bounds contain no scale pitch, retain the bounded requested pitch. Timing-only moves, edge resizing, root/scale changes, and snapping toggles never retune notes. Shift bypasses both time and scale snapping. Preserve existing release-only transactions, immutable source isolation, cancellation, and no-op handling; do not add a pattern-wide retuning command.

## Shared clip outlines

The Timeline arrangement and its waveform pane use
paint_clip without a neutral clip-shell stroke. Crop half a logical point at
visual owned edges to leave a one-point gap between touching clips. Crossfades
move that gap to the owner's fade endpoint through clip_fade_header_rect; keep
the logical clip seam continuous. Split logical blocks around the visual gaps
into at most three disjoint paint regions using fixed-size storage. Reuse the
visible fade preview and source-limit calculation. Apply the crop to fills,
headers, waveforms, shading and curves. Keep body corners square at crossfade
logical seams so rounding does not leave a small notch there.
Keep original block geometry for clocks, waveform/note positions and hit tests;
retain full fade-handle hit/paint bounds. Apply this rule to audio, MIDI
and beat assets, including muted clips and missing sources. Selection must not
add a clip outline or border. Resolve header fill through clip_paint::header_colors;
the lighter header is the selection indicator. Selected clip headers use the exact
Material Design 2014 shade 200 of their color family and recalculate readable text
from that shade. theme/material.rs pairs the existing Material 400 track colors
with their 200 shades from the [Material palette](https://mui.com/material-ui/customization/color/#color-palette).
Custom RGB colors use the nearest 400 family by squared RGB distance, with table
order breaking ties. Legacy blue uses Blue Grey 200; muted and missing-source
headers use Grey 200. This replaces the earlier white blend. Keep body, waveform and note colors unchanged.
Resolve the clip override or inherited track color first, including muted neutral
and missing-source headers. Use the shared paint_header selection flag for
The Timeline arrangement, audio editor, lower MIDI headers and crossfade neighbor
headers; sampler preview headers have no clip selection. Shared header fills use a two-point
radius only on the top corners; bottom corners are square at the content seam. Retain
body/header fills, note/waveform previews, loop boundaries, fade curves and
interaction geometry. Shared previews use the same borderless shell. The lower
piano roll's pattern-header and outline contract follows below.

## MIDI note selection colors

Clip selection must not change note fills. Unselected in-scale notes retain their
clip’s normal header color, including inherited track colors and clip overrides.
Out-of-scale unselected notes retain the secondary scale color. Selected notes
in the original cycle use the same resolved Material 200 fill as their clip’s
selected header through clip_paint::header_colors, including the neutral header
shade for muted clips. This selection fill takes precedence over scale dimming.
Omit the selected note stroke; keep ordinary unselected note borders. Note
selection stays keyed by clip/note identity and independent of the primary clip.
Apply the same fill rules to dense-repeat coverage. Later repetitions retain the
dimmed unselected source color and cannot acquire a selection highlight.

## Piano keyboard

Keep a vertical keyboard at the left edge of the piano roll. Draw square
white keys at full gutter width. Each white key ends halfway to its next
white neighbor, with the end keys clipped to MIDI 0–127. Draw the black
keys over the left half of the white keys and align each one to its own
semitone row. Label each C key with its octave near the right edge. Use
the visible key shapes for audition hit testing and dim keys outside the
active scale. The keyboard scrolls vertically with the pitch grid and
stays fixed during horizontal scrolling.

Place Vertical zoom between Fit clip and Horizontal zoom on the MIDI
toolbar. Start at 0.5×. Scale the 18-point reference pitch row height
from 0.5× to 2× and keep the center pitch when the scroll limits permit. Use the scaled
rows for keys, notes, and pitch gestures. Keep the time viewport and
project data unchanged. While a primary press holds a key in the scale, use
the theme's pressed white or black key fill. Shade keys outside the scale
toward mid-gray while pressed. Release restores the scale-aware fill.

## Lower MIDI pattern headers and outlines

Below the content ruler, keep one 22-point pattern-header row outside the vertical piano-roll scroll area. Align its piano-key gutter and reserved vertical-scrollbar width with the note grid. Map every track clip through the lower content clock, including gaps, trims, repeats, and stretching. Reuse `clip_paint::paint_header` for names, theme colors, mute treatment, and clipping. Selected patterns have no selection outline. Use the theme divider for unselected patterns, with one continuous border around the header and visible note viewport after both areas are drawn. Do not stroke a separate header bottom or piano-roll top at their join. Use the fixed header origin and visible scroll-area bottom rather than the clip strip’s fixed row height or the vertically scrolled canvas origin. Lower headers and side borders use `clip_lane_response` for the same clip selection, group move/copy, header-edge looping, body-edge trimming, modifier stretching, tooltips, and context menu as the arrangement. Retain MIDI-only note controls. Give lower header and border responses distinct IDs from the arrangement. Cap side-edge hit areas at one quarter of the pattern width so narrow patterns keep a note-editing area. In the lower piano roll, note hit regions take precedence over clip body-edge trim/stretch regions. Subtract visible note rectangles from edge hit areas, including visible repetitions. Clip press capture must respect the enabled response and its hit rectangle. Command on macOS or Ctrl on Windows/Linux disables lower body-edge clip gestures so drawing can start at either clip boundary. Active note gestures retain ownership if the modifier changes. First-cycle pattern headers and the arrangement retain their clip gestures. Register the remaining edge responses after note backgrounds so empty border areas retain clip context menus. Scope release handling to the pane that started the drag; use its zoom for frame deltas and snapping so preview rendering in the other pane cannot change the edit. Reuse the shared raw previews and core overwrite/trim/resize/stretch transactions to paint candidate headers, outlines, notes, and affected neighbors. Commit only on release and keep worker publication, source isolation, overlap resolution, cancellation, and failure behavior shared. Lower clip gestures, single-click selection, and menu opening retain both viewport transforms and leave fitted mode. A double-click on a lower clip header selects and fits that clip; keep the arrangement transform unchanged. Keep job/dialog, window-focus, popup, and active-gesture guards; viewing, selecting, and cancelled gestures do not edit project data or history. Time-range gestures remain in the arrangement; note drawing, selection, moving, and resizing remain in the piano roll.

## Read-only editor repetitions

In the lower MIDI, audio and beat editors, repetition zero is the editable source
cycle. Later repetitions remain visible in dimmer versions of their original colors and reject pointer
editing. Keep arrangement gestures available in the upper Timeline lanes.
Shared editor_viewport helpers calculate the first cycle’s exclusive end from
clip start, repeat length and repeat phase, clipped to the clip end. Use the
existing project-frame clock; stretch and source offsets retain their saved
mapping. A trimmed first cycle may be shorter than one repeat. Scrolling cannot
change cycle identity.

For MIDI, disable repeated-note widgets and exclude repeated occurrences from
note selection regions. Allow a note selection rectangle to start in a repeated
span and select notes in editable first cycles. Reject note drawing in repeated
spans, including empty rows. Use an exclusive right boundary and check the press
origin so egui’s extended hit radius cannot activate an original control from a
repeated span. Repeated notes cannot select, audition, move,
resize or delete their source note. Blend their original fill 45% toward the editor background through
theme::dimmed_repeat_color, retaining hue and removing the selected-note stroke.
Dense-repeat coverage uses the same treatment.
Clip lower-header and side-edge interaction to the original span. Dim the
repeated header with shared ClipColors::repeated. Original note edits still
update all repetitions through the shared immutable source transaction.

For audio, clip lower-editor clip responses and fade hit geometry to the original
span, and reject clip-marquee starts in repeated spans. Paint original and
repeated sections through the shared clip painter with separate clip rectangles;
use ClipAppearance::Repeated and ClipColors::repeated without mutating saved mute
state. Blend every resolved clip color 45% toward the editor background; preserve
the original hue, including clip color overrides. Keep muted-unit neutral colors
separate from the repeat treatment. Resolve the same prepared audio, loop phase, peaks and transients in both
sections. Viewing and rejected gestures must not change project data or history.

## Independent editor viewports

`editor_viewport.rs` owns the lower waveform/piano-roll viewport. Arrangement and editor zoom and scroll are separate workspace state. Initially fit the selected clip to the actual content width, excluding the piano gutter and vertical scrollbar. A single arrangement clip click selects the clip, scrolls content to its start and leaves fitted mode while preserving content zoom. Apply this to an already-selected clip too. A double-click selects the clip and explicitly restores fitting, even when it is already selected. Keep the arrangement transform and playhead unchanged. Preserve existing additive selection modifiers; lower-content single-click selection and context menus keep both transforms. Lower audio and MIDI header double-clicks select and explicitly fit the clicked clip, including an already-selected clip. Keep waveform-body and note-body double-click behavior unchanged. While fitted, keep fitting after window or selected-range size changes. Fit clip restores this view. Manual zoom/pan retains the chosen view; allow zooming out to reach other clips on the same track for both audio and MIDI. Note-driven primary selection retains that working view and the selected note group.

The playback toolbar zoom and upper scrollbar control the arrangement. **Fit all clips**, immediately left of the playback zoom controls, fits all project clips. Fit the earliest start through the latest exclusive end, retaining gaps. Resolve the one-shot request after current workspace layout and arrangement track initialization, before ruler/clip painting. Permit an exact fit outside the manual zoom limits and retain it on idle frames. Disable fitting without clips, while editing is blocked, during gestures, or without window focus. Do not alter selection, the other viewport, project data, or history. Give content its own Fit clip button, shared compact zoom slider, horizontal scrollbar, and ruler. Place Fit clip immediately to the left of the zoom controls. Fit clip uses the user-supplied `assets/icons/fit-clip-horizontal.svg` geometry at the shared 16-point icon size in a 24-point button, with theme tint, tooltip, and accessible name. Scope shared viewport getters to content only while painting/handling the lower pane; restore the arrangement context before returning. Use distinct scrollbar IDs. Route pinch/swipe only to the pane under the pointer and retain modal, focus, and gesture guards. Both rulers seek and edit the same project loop through the shared ruler painter and interaction handler, using the active pane’s project clock and snapping. Keep project-frame coordinates for note scheduling, source offsets, repeats, stretching, snapping, and seeking. Do not save viewport state or mark view changes as project edits.

When the piano roll displays a MIDI track without a selected clip, retain the
current zoom and scroll within the displayed track’s navigation bounds. Use the
same track extent and zoom limits as the unselected waveform editor, including
the default extent for an empty track. Keep pinch, the horizontal slider and
scrolling active. Disable Fit clip until a clip is selected.

In the native piano roll, a single click that switches between MIDI tracks
retains the horizontal and vertical zoom and scroll offsets. Selecting a clip
on the currently displayed track keeps the usual horizontal reveal.

On iPad, swipe with one finger in the piano-roll body to pan along both axes.
Pinch with two fingers to zoom the time axis around their midpoint. Press
and hold in the note grid, then drag to select notes with a box. Give these
finger gestures priority over note-editing drags inside the body. Taps,
Apple Pencil and pointer edits, and the ruler, clip header and Velocity
gestures retain their own controls. Panning and zooming change only the MIDI
editor viewport.

## Audio waveform display

For an audio track, `audio_editor.rs` replaces the piano-roll area with a waveform view of all clips on the displayed track, independent of clip selection. Reuse `paint_clip` and `waveforms::paint` so channel layout, clip colors/mute, source offsets, repeat phases/markers, prepared stretch/transpose lookup, fallback previews, and missing sources stay consistent with Timeline. Reuse the shared project clock, ruler gutter, grid, playhead, clip painter, and zoom/swipe/scrollbar behavior through the independent content viewport. Resolve clip content after arrangement interactions so selection and committed edits appear in the same frame. Single clicks in the arrangement scroll to the selected clip start without changing zoom; double-clicks fit the selected clip. When zoomed out, paint the other audio clips on the same track too, with the primary selection outlined. Draw only the visible waveform range; do not decode, build peaks, or prepare audio while painting. With no selected clip, keep painting visible clips and their waveforms without selection outlines; retain both viewport transforms, including when leaving fitted mode. Keep the left Clip options prompt. A track with no clips shows an empty grid; no selected track keeps the existing blank editor. Keep zoom/scroll available for a nonempty audio track without a selected clip; disable only Fit clip. Refresh track navigation bounds from the full track extent even with no initial clip selection. Audio waveform clicks select the clip through the shared editor selection helper without refitting or changing either viewport. Hit-test only the visible waveform rectangle, retain focus/modal/gesture guards, and paint selection after hit testing so the outline updates in the same frame. Waveform responses reuse `clip_lane_response` for shared selection, the Timeline context-menu action groups, target resolution, and dispatch. Opening a context menu leaves selection and both viewports unchanged. Render an already-open waveform popup on subsequent frames while blocking interactions under other menus; do not gate away the owning response when any popup is open. Retain the current close-up when selecting a much longer clip; its new fit range must not clamp the existing zoom. The lower audio editor reuses the shared clip handler for header move/copy, header-edge loops, waveform-edge trims, and modifier stretching. Keep response senses stable across frames so header presses can capture a drag. Waveform body drags do not start clip gestures or change selection. Reuse `editor_clip_preview` and `retain_content_view` in `editor_viewport.rs` for both audio and MIDI, including linked boundary trims, affected neighbors, and the existing source/prepared-waveform mapping. Selected clips retain their lighter headers without a selection outline. The three-point shared-boundary test uses the active pane’s zoom, matching its painted edges. Route lower releases through the origin-pane guard and retain both viewports through worker publication, failure, and cancellation. A linked-boundary preview still paints the surviving neighbor when it removes the primary clip. Keep the manual content transform across the resulting empty selection; a later arrangement click scrolls to the selected clip start; a double-click restores fitting. Project data stays unchanged by viewing, selecting, zooming, scrolling, and uncommitted previews.

## Instrument component catalog

Instrument retains its standard `ControlPanel` Layers shell when no MIDI track is selected. Audio/group/Master and no-track states use the same header renderer with Add layer disabled. Show Select a MIDI track as Small secondary text inside the padded control-column body below the header, using the shared empty-panel row height. Retain the panel background, right divider and full workspace header divider. Do not create layers, show stale layer hit bounds, or modify project/clip selection while viewing or clicking disabled controls. A MIDI track without instrument settings uses the same disabled shell with No instrument assigned. Selecting a valid MIDI track restores the normal layer/Output rows and guarded release-only Add layer behavior.

Instrument has a Piano catalog toggle directly below the Effects catalog toggle in the left toolbar. Both use the shared 24×24-point toggle and 16-point icon. Opening either catalog closes the other; closing the active catalog leaves both hidden. The component catalog uses the same 250-point sidebar, header, rows, selection colors, focus rules, and keyboard handling as Effects. It is available in Instrument only.

The catalog groups Oscillator, Sampler, Granulizer, and Noise under Sources; Envelope, LFO, and Macro under Modulators; and Amplitude under Processors. Folders start collapsed and retain their expansion as UI state. See [catalog folders](../editing/components.md#instrument-catalog-folders) for visible-row navigation, selection, and scrolling. Plain click selects one entry; Shift-click toggles membership. Up/Down moves through visible rows without wrapping, and Shift+Up/Down extends or shrinks the component selection range. Double-click adds the clicked component. Enter on a component adds selected components once per press, in visible catalog order. Enter on a folder toggles it. Escape, an empty catalog click (including the header), leaving the pane, or switching views clears catalog selection.

Drag a selected catalog row to carry the selected group in catalog order; dragging an unselected row selects just that component after movement begins. Drop onto a compatible regular layer, Output, or modulation-lane label or body, including an empty or collapsed row. The hovered owner receives the drop even when another owner is selected. A shared selection outline previews the destination, and the layer list scrolls near its top/bottom edges. Preview does not alter project data or selection. Release over a valid owner adds the group through one instrument edit and selects that owner. A group with an incompatible component is rejected atomically. Adding an already-installed Amplitude stays clean.

Drag capture retains the original press, so a move and release arriving in one frame still works. Catalog selection/focus stays with the gesture and returns after release. Escape, focus loss, disabled/modal UI, hidden catalog, track/view/project changes, changed instrument settings, and outside/header/blank-space drops cancel without an edit. Other layer/effect controls and file/view/catalog/track switches remain disabled during the gesture. Components are created only after a valid release.

The first instrument layer is the initial target. Click a numbered tab or a layer mix header to select that layer. All uses the shared unit strip fill in every selection state. Title panels use the neutral fill. Layer selection is UI state and does not modify the project. Reorder and view changes retain the selected layer by stable identity. Removing it selects the first surviving layer. Track changes select that track's first layer; replacing the project clears the target.

Regular layer context menus list Duplicate layer, a divider, then Delete layer. Use the shared context-menu presentation, action-button spacing and unpadded divider. Actions target the clicked layer and execute on item release. Duplicate uses `InstrumentLayerSettings::duplicate_group`, inserts immediately after the original with fresh identities, and reuses the instrument edit and prepared-selection publication path. Opening or dismissing the menu leaves project data unchanged. Retain edit/gesture guards and disable deletion of the last regular layer. Output has no layer context menu. Track rename shortcuts use the shared Track action. Text editing, active layer/control gestures, disabled editing, jobs/dialogs, focus loss and key repeats keep their guards.

Adding Oscillator to an existing Oscillator layer appends one default oscillator. Adding another source family replaces the existing source under the [one-source contract](sampler.md). Adding Envelope or LFO targets its matching [instrument-wide lane](modulation-lanes.md), restores its first removed instance or appends a new independent instance; see [LFO component](lfo.md). Regular layers and Output reject these provider additions. Adding Amplitude restores its retained settings and connections; each layer permits one Amplitude unit. Re-adding installed Amplitude stays clean. The catalog commits changed components together through one `Edit::SetInstrument`. Add missing components through the catalog; populated Oscillator panels retain their Plus strip. Invalid/non-MIDI targets, disabled UI, text editing, other active gestures, jobs/dialogs, and focus loss block additions. Catalog selection and layer selection remain independent of track effects and clip selection.

`catalog.rs` owns common library selection, painting, keyboard input, focus, and press-time drag capture. `drag.rs` shares pointer thresholds, focus restoration, and edge scrolling between Effects and instrument components. `effects_catalog.rs` owns the effect entries; `instrument_catalog.rs` owns component entries and their target-layer edit. `instrument_panel.rs` owns the layer layout and selected-layer presentation.

### Envelope components

Envelope is a generic note-driven modulation source. The instrument-wide Envelope lane holds independent instances, displayed as Envelope 1, Envelope 2, and so on. Each instance retains its stable ID, ADSR, presence, power, and collapse state. Per note creates independent ADSR state for each note. Retrigger uses one shared envelope that restarts on every note-on. Legato restarts only for the first held note. Shared modes release after the last held note ends.

Plain Amplitude is an optional per-voice stage with a linear Level control from 0–100%. It defaults and resets to 100%. Its Level strip uses the shared 90-point strip width, including 10-point padding on each side, in both regular and compact layouts. Opening modulation keeps that width. Its modulation controls and Auto-filter's controls share Source, Parameter, Amount, Power/Mod N footer strips and an oscillator-style Plus strip. Closed Source and Parameter selectors use the standard 11-point unit text in these units. Envelope places its Timing knob and compact Mode dropdown in the first body column. A 10-point icon-free header dot toggles modulation strips on the right while keeping regular controls visible. It shares the unit enable control's painting and 22-point click target, with the theme's secondary color instead of the enable accent. Filled means expanded; hollow means collapsed. Hover/focus shows a circular halo. The receiving unit saves `modulation_open` in the project; toggling marks the project modified through the normal instrument/effect edit. Missing fields default closed. Header controls do not start collapse or reorder gestures. Each connection has its own stable ID and can be removed from its strip's context menu. New connections start with no source, amount zero, and power on. New Envelope instances are unconnected. Removed instances retain their ID/settings; re-addition restores the first removed instance before appending another. Installed Amplitude is a clean no-op when added again.

Assigned parameters show a small status dot beside their base-value readout, using the modulation toggle's secondary theme color. Filled means at least one enabled, nonzero connection has an enabled, available source and an enabled destination, or a nonzero internal LFO is active. Hollow means connections exist but none are active. Hover the dot or knob to list sources, signed amounts, inactive reasons, possible range, and current processed values. Click the dot to open that unit's saved modulation controls; this does not change the base value or start a knob/unit drag.

A thin outer arc shows the possible held-note modulation range. Combine connections to the same source before calculating bounds so opposite amounts cancel. Clamp the arc and live markers to the existing knob scale; hover still reports processed values outside that scale. Keep the original pointer, accent arc, and readout at the base value. Separate moving dots show processed values from callback block snapshots, including smoothing and DSP bounds. They appear during playback; the UI does not run another envelope or simulate phase. Auto-filter Frequency includes its internal bipolar LFO and shows both stereo channels. Amplitude shows the highest active voice gain before velocity, layer gain, and voice summing; it includes the note gate and bypass crossfade. Static Amplitude ranges describe held notes, while live values also follow note attack/release. Telemetry handles are prepared and retired outside the callback; callback publication uses preallocated storage and atomic writes without allocation or locks.

Sources are identified by layer/unit IDs, not list positions. A single source can feed several parameters without advancing more than once per sample. Amplitude accepts per-note or shared envelopes and shared LFOs in its instrument. Auto-filter and Drive accept only shared sources from their own MIDI track; audio tracks and Master have no instrument source. Connected track-effect sources cannot switch to Per note until disconnected. Per-note-to-shared aggregation, cross-track control, oscillator modulation, audio sidechains, and arbitrary graph routing are not implemented.

Plain Amplitude adds the weighted signed contributions to Level and clamps to 0–100%. The [shared gate law](../modulation/contract.md#signal-and-scope-rules) limits the eligible contour tail to the requested gain. Level 0% with one +100% Per note Envelope matches the private contour with the same Envelope inputs and note events. Shared releases stay with the final released voices. Bypass fades to the ordinary gate over 5 ms. Base Level and source/route power changes also ramp over 5 ms. Off envelopes continue advancing. Auto-filter sums offsets for frequency (±6 octaves), resonance (±10 Q), output level (±24 dB), and Dry/Wet (±1), then applies parameter bounds. Its internal LFO remains independent; external offsets use 1 ms smoothing. Drive also exposes Volume (±24 dB), Gain/Tone/Color strength (±1), and Color frequency (±3 octaves), using the same source routing, smoothing, saved visibility, and indicators; see [Drive modulation](../effects/drive.md#envelope-modulation). Modulation Amount is signed and resets to zero.

Instrument revision 7 stores plain Amplitude Level as a linear ratio. The reader accepts older revisions, including the fixed [instrument-wide lanes](modulation-lanes.md) and the revision 6 private contour. It converts old dB values to gain with exact zero for silence and caps boost at unity. For unboosted gain `q` and eligible nonnegative Per note routes totaling `s ≤ 1`, use `q(1−s)` as Level and multiply each Amount by `q`. Eligible routes refer to a present, enabled Per note Envelope on the same layer or the fixed Envelope lane. If any configured nonzero route falls outside that case, keep the converted Level and all old Amounts. Legacy disabled envelopes keep their ordinary gated gain. Synthesized enabled legacy ADSR routes start at zero Level. Keep route and source identities, layer and unit state, and present/retained data. Mixed legacy routing and positive modulation of a zero Level can change sound. Previously unconnected filter envelopes remain additional unconnected instances. Auto-filter and Drive retain their version-1 settings with optional modulation lists; missing lists default empty. Validate IDs, settings, target parameters, finite bounded amounts, source scope, and note-mode compatibility atomically. Removed sources remain valid references but contribute no modulation. Compatible edits and additions retain source/voice state using prepared storage; note-mode/topology changes reconstruct state through the existing renderer transition.

## Arrangement and editor pane parity contract

The arrangement and Timeline editor share project clips, assets, clip selection, and the clipboard. Edits in either pane appear in the other. The lower MIDI editor keeps its own clip headers and zoom/scroll transform. Clip movement inside the editor retains track assignments. The arrangement also permits vertical moves into compatible tracks or new track space. Use the arrangement for one-beat clip creation by double-click and for time-range gestures. Use the piano roll to create a clip by starting a note draw in a gap. Keep piano-roll note gestures separate from clip gestures.

| Gesture or action | Shared behavior |
| --- | --- |
| Empty lane double-click | Create a one-beat pattern, snap its project start, select it, and stay in the current view. A single click does not create a pattern. |
| Clip click / Shift or Command/Ctrl-click | Select the clip / toggle membership in the shared clip selection. |
| Middle of clip header drag | Move the selected group. Use Option on macOS or Ctrl on Windows/Linux to duplicate; release decides move versus copy. |
| Clip body edge drag | Crop or pad the MIDI source and visible range. Left expansion adds empty space before notes while retaining their project times. |
| Clip header edge drag | Loop the visible base range without changing source notes. |
| Modifier edge drag | Stretch the selected group through the shared stretch transaction. |
| Copy / Paste | Share one project clipboard. Copies receive new clip IDs and initially retain the source asset. Subsequent source edits isolate the edited clip. |
| Split at playhead | Use `Project::split_clips` from the Clip menu, Command+T on macOS or Ctrl+T on Windows/Linux, and the clip context menu. Disable the menu command unless Timeline is active and the playhead is strictly inside a selected clip. |
| Time range | Command-drag on macOS or Ctrl-drag on Windows/Linux selects one time span across the lanes it touches. Partial clips, several clips, and silence stay in that span. Move, Option/Ctrl-drag duplicate, copy, and delete use the shared range edit. |
| Clip context menu | Show Split, Merge, and Bounce first, then Separate stems and Normalize, then Edit, Enable or Disable, and Delete. Keep the Clip menu shortcuts. Separate stems is disabled for MIDI clips. Selected MIDI notes also offer velocity and deletion actions. When the clicked clip is selected, split the selected clips that contain the playhead. Otherwise split that clip. |
| Track actions | Share guarded MIDI creation, mute/solo, rename, duplicate, and delete. Track duplication copies settings into new, empty tracks; it does not duplicate clips. |

### Split at the playhead

`Project::split_clips` divides every requested clip that strictly contains the playhead frame and returns the new clip IDs. Clips that do not contain the frame stay unchanged. The original clip keeps its ID and ends at the playhead. The new clip starts there. The edit is one transaction: a missing clip or an invalid pattern leaves the project unchanged.

Audio uses `Edit::Split`. It keeps the source recording, name, and color. A loop keeps its source offset and shifts its phase by the left length. A clip without a loop moves the right piece’s source offset forward by that length. Stretch stays on both pieces.

MIDI notes follow `MidiNoteSplit` from application settings. Split into two is the default. A note whose source frames strictly contain the split becomes two notes: the original ID stays on the first clip, and the new note starts at the split. Preserve first keeps only the first part. Notes that do not cross stay whole on the side that contains them. Non-looping MIDI keeps its stretch and source window. It writes a separate pattern for a piece only when a note crosses, so other clips that share the original pattern are unchanged. A looping clip with a note occurrence crossing the playhead writes two new unlooped patterns from the notes heard on each side. Both pieces retain clip gain and transpose. If no audible occurrence crosses, split only clip geometry and retain the original shared pattern, including repeat phase, source offset and stretch. Repetitions outside the split stay intact. Determine crossing with modular source/phase arithmetic in O(source notes), without enumerating repetitions. When unfolding is required, preflight the exact intersecting occurrence count before allocation. Limit a split transaction to 4,096 unfolded occurrences (at most 8,192 resulting notes), use fallible bounded reservations, and reject excess work without changing the project. Enumerate only intersecting repetitions per source note; silent repetitions must not cause timeline-length work. Application settings store the choice as `midi_note_split` (`split` or `preserve_first`). A missing or unknown value means Split into two.

The Edit command is disabled without a selected clip, when no selected clip contains the playhead, and outside Timeline. The context item is disabled when none of its target clips contain the playhead. Both resulting clips are selected. Undo restores the split in one step.

### Time range

Command-drag on macOS, or Ctrl-drag on Windows and Linux, selects one time span on the lanes the drag rectangle crosses. The pointer uses `CursorIcon::Crosshair`, the same cursor as creating a loop range, while that gesture is available and while the span is being drawn. Clip edges keep their resize cursor unless Command starts a span. The span is UI state. It may include partial clips, several clips, and silence. On macOS, Command always starts a new span. On Windows and Linux, Ctrl-drag that starts inside an existing span moves or duplicates it; Ctrl-drag elsewhere starts a new span. Option-drag on macOS, or Ctrl-drag on Windows and Linux that starts inside the span, duplicates it. The modifier at release decides.

`Project::clip_range_slices` returns the heard pieces through `Clip::retained_range`. Each piece gets a new ID and keeps its timeline position, source offset, loop phase, stretch, name, and color. `Project::without_clip_range` removes that time and keeps the outside pieces. A non-looping piece advances `source_offset_frame`. A loop uses `ClipLoop::shifted`; a partial cycle unwraps when the retained length fits in the remaining phase. MIDI crops the source window and does not rewrite the shared pattern, so other users of that pattern stay unchanged.

Move clears the source span, then places the pieces with `Project::placed_clips`. Duplicate places them without clearing. Copy stores the pieces with an anchor at the span start so paste at the playhead keeps leading silence and gaps. Delete removes the span. A span that contains only silence clears the highlight and leaves the project unchanged. Zero movement is a no-op. Failure leaves the project unchanged. Snapping uses the project grid; Shift bypasses it. A click outside the span, Escape, undo, redo, or selecting a whole clip clears it. Focus loss cancels an in-progress drag.

All clip gestures share project-grid snapping, Shift bypass, selection snapshots, overlap resolution, staged previews, and release handling. Escape, focus loss, or disabled editing cancels a gesture without publishing source/range changes. No-op releases retain asset identity and the modified state. File actions and view switches are disabled during active gestures. MIDI source resizing retains at least one tick and clamps to project zero and supported tick/frame bounds. Audio trims retain their source limits and shared-boundary behavior.

### New tracks for clip copies

Duplicating clips into empty Timeline track space creates fresh tracks of the matching audio or MIDI type. Group paste uses the same rule when it needs more tracks. Use the standard new-track name, color, 0 dB gain, centered pan, mute/solo off, and no effects. A new MIDI track starts with one enabled sine-wave Oscillator at −12 dB and an enabled Amplitude Envelope in Layer 1. Use this default for fresh tracks created through the UI or CLI, including chord drops and clip copies. Add layer creates an empty layer. Loading a saved project preserves its instrument settings, including empty layers. Existing destination tracks retain their settings.

Copies receive new clip IDs and retain their asset, name, source range, loop, stretch, and color override. Group track gaps remain intact. Previews do not create saved tracks; drag release publishes tracks and clips together. Cancellation or invalid placement leaves the project unchanged. Ordinary moves into new track space retain the source MIDI instrument. The explicit Duplicate track action still copies track settings without clips.

### New-track move ownership

Moving clips to new MIDI tracks creates a new processing owner through
`InstrumentSettings::duplicate`. Keep the original track and settings, preserve
external sample assignments, and remap internal source/provider/effect identities
and connections through that shared contract. Preview performs the same validated
placement as release without publishing data. Prepare new Sampler banks through
normal complete-session background publication. Group moves commit once; Escape
retains the original arrangement, and one Undo restores all moved clips/tracks.
Clip copies into new track space use the standard MIDI track defaults.

### Implementation and regression checks

- [clip_lane.rs](../../crates/ui/src/clip_lane.rs) owns common clip-strip hit testing, gesture capture, selection, and context menus. The arrangement and editor pane reuse it. Keep pane-specific code responsible for layout and the active zoom/scroll transform.
- [clip_paint.rs](../../crates/ui/src/clip_paint.rs) owns common clip painting for the Timeline arrangement, editor pane, and drag previews. The editor supplies provisional note patterns through `PreparedClipSource::Midi` so uncommitted edits stay visible. Do not add separate clip shells or note-preview renderers per pane. The piano roll retains its own note-editing layout.
- [midi_editor.rs](../../crates/ui/src/midi_editor.rs) owns the common empty-lane creation adapter and separate piano-roll note gestures. Clipboard and placement actions remain in [lib.rs](../../crates/ui/src/lib.rs); track actions remain in [track_selection.rs](../../crates/ui/src/track_selection.rs).
- [resize.rs](../../crates/ui/src/resize.rs) and [trim.rs](../../crates/ui/src/trim.rs) share resize preview/release calculations. [musical_time.rs](../../crates/ui/src/musical_time.rs) supplies the project grid using the active view transform.
- Core [midi.rs](../../crates/core/src/midi.rs) owns `Project::midi_pattern_bounds` and `Project::trimmed_clips`, including visible-range bounds. Core [midi_trim.rs](../../crates/core/src/midi_trim.rs) owns note-preserving window resizing and source padding. Core [resize.rs](../../crates/core/src/resize.rs) resolves group overlaps. Core [split.rs](../../crates/core/src/split.rs) owns `Project::split_clips` and `MidiNoteSplit`. Use the same split algorithm for the arrangement and the editor pane. Core [portion.rs](../../crates/core/src/portion.rs) owns `Project::clip_range_slices` and `Project::without_clip_range`. UI [portion.rs](../../crates/ui/src/portion.rs) owns the arrangement’s range gesture. A MIDI range crops the source window and leaves the shared pattern unchanged.
- Update the shared [UI MIDI tests](../../crates/ui/src/tests/midi.rs) and [Timeline editor viewport tests](../../crates/ui/src/tests/editor_viewport.rs) when changing clip actions. Keep creation, moves, duplication, trimming, loops, stretch, cancellation, clipboard, and track duplication covered. [Core MIDI tests](../../crates/core/tests/midi.rs) protect source isolation and timing across supported rates, fractional tempos, and stretch ratios. Run the workspace tests, formatting, and Clippy checks before completion.

## Model and ownership

- `TrackKind` defaults to Audio for older manifests. MIDI tracks own one versioned instrument with parallel layers, each containing independently configured oscillators and an optional amplitude envelope; audio tracks reject source instruments in core validation.
- MIDI patterns are embedded assets with stable source IDs. Notes have stable IDs, pitch, velocity, start ticks, and duration ticks. One beat is 960 ticks. New patterns default to 960 ticks (one beat).
- Clip frame ranges, source offsets, repeat bases/phases, and stretch ratios stay separate from pattern content. Pattern edits create a new asset and update only the edited clip's source reference. Other clips and clipboard copies retain the original asset. No-op edits retain the source ID.
- Body-edge trims change clip offsets and lengths without removing, shortening or rebasing notes. Reuse the source ID while the resulting window fits the existing source. Expansion first restores hidden content; pad only beyond the retained source bounds, preserving all hidden note IDs, durations, pitches and velocities. Only padding creates a new source for the edited clip. Prepending silence shifts all source notes and adjusts the offset to retain project timing. Preserve stretch. Repeat bases and looped arrangement lengths retain their existing duration-delta behavior, with phases clamped to the new base. Group resizes prepare each candidate from the original project, then resolve neighbor trims/removals once. Right edges give earlier clips priority; left edges give later clips priority. Other source users remain unchanged.
- Saving includes pattern data and instrument settings in `project.json`. MIDI assets have no file path and are excluded from external-file resolution and overwrite checks. Source recordings remain external references.
- Tempo changes scale MIDI clip starts, durations, offsets, repeats, and derived source-frame bounds. Note ticks stay fixed. Audio clip durations stay fixed. The whole tempo change rejects overlaps, invalid ranges, or overflow atomically.
- Processing-rate changes retain note ticks and musical timing, rescale clip ranges, and rebuild the prepared voices through the existing session replacement path.

## Shared units and rendering

`daw-unit-core` defines backend-independent descriptors, typed ports, versioned oscillator and instrument settings, processing context, and the prepared mono/stereo source lifecycles. Instrument revision 4 stores ordered stable-ID audio layers with names, source lists and optional Amplitude settings with explicit connections, plus fixed instrument-wide Envelope and LFO lane owners. Older layer-owned providers migrate with their assignments. At least one layer is required, and layer IDs must be unique within the instrument. Empty source lists are valid and render silence. New MIDI tracks start with one Oscillator and an enabled Amplitude Envelope in Layer 1. Envelopes and Amplitude are available through the component catalog. Version 1 flat and collection instruments migrate into Layer 1, with their sources and envelope settings intact. A missing legacy envelope retains the previous short gate. Oscillator and envelope unit versions remain unchanged. Each oscillator saves its mute state; missing mute fields default to false, including legacy single-oscillator settings. Validate every source before committing a change. `daw-oscillator` implements that lifecycle with FunDSP. Neither crate depends on the DAW model, UI, or devices. Standalone tools can reuse this source contract; no standalone app is included yet.

The engine prepares note schedules, oscillator state, and voice slots before publication. Events use project sample frames. At a shared frame, note-offs precede note-ons; simultaneous note-ons sort by stable note ID. Each simultaneous note has independent oscillator and envelope state in every layer. All layers receive the same note events. Source gain and pitch changes retain 5 ms parameter ramps. Each source applies its own waveform, pitch, and gain. Muted sources continue advancing with zero output. Sum sources within each layer without automatic normalization, apply the Oscillator unit Level, then apply that layer’s envelope, then sum all layers and apply note velocity before track processing. An absent envelope uses the legacy linear 5 ms attack/release gate, zero Decay, and 100% Sustain. Empty layers contribute zero. Prepare voice slots with capacity for the supported 10 s release range, adjusted for clip stretching, so live release edits cannot steal tails or allocate; reuse slots once those tails end. There is no fixed voice cap or runtime voice stealing. Note-offs affect only their assigned note. Slots never allocate during audio processing.

Each scheduled voice reads pitch, transpose and any active pitch preview from the clip and note that admitted it. Store checked prepared indexes and stable IDs in the voice. Keep that reference on release and across repeat or transport seams, including leading gaps. Clear it on reset, replace it at the next attack, and recheck it on compatible schedule publication. If the origin fails validation, keep the last pitch. Live MIDI and clipless auditions have no scheduled pitch reference.

Seek resets oscillator voices and reconstructs held notes, ADSR stages, and release progress at the new position in project time, including stretched and trimmed clips. Stop resets voices; pause preserves voice state. Ordinary MIDI clip boundaries end held notes and retain qualifying amplitude releases. The ending occurrence keeps its prepared pitch, source state and gain while a following clip admits its own voices. The prepared mixer applies clip gain before shared layer and Main effects on qualifying tracks, which changes the input level of nonlinear effects. Dry peers retain the ordinary edge fade. Continuous clip repeats and transport wraps release held notes and retain voice state across the seam. Mute/solo suppress output while voices keep advancing. Mixer gain/pan and oscillator gain/pitch/mute changes transfer compatible voice state without callback allocation. Oscillator gain and mute changes use 5 ms amplitude ramps; pitch changes use 5 ms frequency ramps. These changes preserve phase, held notes, and envelope progress, including when a new change arrives during a ramp. These changes retain any existing transport transition instead of restarting it. Waveform, unison voice-count, layer/source-count, envelope-presence, and pattern changes publish new prepared state with the existing output transition. The control is named Pitch; the saved `transpose` field remains unchanged for project compatibility.

Clip gain and transpose belong to the clip, not the pattern. Playback multiplies MIDI output by the active clip’s linear gain before Main gain. Transpose is added to each note-on pitch and clamped to MIDI 0–127. The saved pattern stays unchanged. See [Clip settings](../editing/clip-settings.md).

Playback and WAV/MP3 export share sequential oscillator processing, note timing, clip fades, and mixer behavior. Export renders the arrangement once without transport looping or playback start/pause ramps. `RenderPlan::sample_at` and `render` remain prepared-audio lookup APIs; use `Renderer::render_offline` for mixed audio/MIDI rendering.

The Layers column in Instrument matches the Tracks panel’s 250-point width. Its left-aligned title and Plus button sit above layer headers in that column; empty space to their right uses the workspace background. The column retains the panel background below its rows. Each layer header uses the shared `icons::header_icon` Audio Waveform artwork and semibold 13-point position label. Drag the icon, label, or unused layer-header space to reorder layers. Mixing controls keep their own gestures. All drag areas reuse one layer drag handler; the insertion line previews the destination, and viewport edges scroll the rows. Option on macOS or Ctrl on Windows/Linux switches the same gesture to duplication; the modifier at release chooses move or copy. Copy mode shows the Copy cursor and an insertion line even beside the original. Drag activation reuses `drag::press_origin` and `drag::crossed_threshold`, including fast motion/release in one frame; previews do not create identities or settings. Release commits one `Edit::SetInstrument` through the existing history and preparation path. Escape, focus loss, disabled editing, invalidated layer order, or an outside drop cancels. Output is outside the target viewport and cannot be copied. No-op moves keep the project clean. Row order persists with the layer ID and settings. Display each layer’s current position and keep the legacy saved name field for project compatibility. Reordering retains held notes, source phase, and envelope progress; DSP preparation sorts by stable layer ID, independent of row order.

Effects use the shared inline workspaces in Timeline, Instrument, and Mixer. Instrument keeps audio sources pinned first and allows effects between control components in regular layers and Output. LFO and Envelope have dedicated instrument-wide lanes; neither lane accepts effects. See [modular audio units](../architecture/modular-audio-units.md) and [layer effects](layer-effects.md).

Every installed unit has a 10-point circular on/off control at the left of its header, with no visible label or icon. On headers use the active view-mode button background through shared theme helpers; off headers use the panel’s main border color with muted secondary text in expanded and collapsed states. A collapsed unit keeps the regular panel background for its body and shows only the power control in its 24-point header cap; center the vertical title below that cap with regular panel text when on and muted secondary text when off. The circle uses the transport Record red when on. When off, it is hollow with a muted secondary outline. Its hit area is 22 points. In a collapsed strip it remains at the top. Power clicks toggle on release and never collapse or expand the unit, including double-clicks; header double-clicks outside the power control retain collapse behavior. Disabled or unfocused controls do not toggle. The shared `PanelStyle::unit` owns this control and exposes its response for tooltips/accessibility and interaction checks. Unit enable state and collapsed state are saved separately in the project. Older projects default units to enabled and expanded. Oscillator off silences its layer sources without changing their individual settings. Envelope off fades its modulation contribution to neutral; Amplitude off bypasses its gain and modulation through the existing 5 ms note gate. Live source toggles ramp output over 5 ms. Envelope contribution and Amplitude bypass changes fade over 5 ms, retaining held notes, oscillator phase, and envelope progress without callback allocation. Off units remain editable and retain settings when removed/re-added. Playback and export share these states and processing rules.

## Envelope unit

Install Envelope units only in the instrument-wide Envelope lane. Install LFO units only in the LFO lane. Regular layers and Output reject both provider types. Each lane scrolls its units horizontally and uses the shared unit shells, aligned headers and three control rows. See [modulation lanes](modulation-lanes.md). The [Shape plot](envelope.md#ui-telemetry-and-transfers) comes first. The next 90-point strip stacks the Timing knob in row one and the Mode dropdown in row two, with an empty third row. The four ADSR stage strips follow Timing. Use the shared internal padding and full-height separators. Align the expanded strip labels with oscillator Power buttons. The unit keeps the shared 244-point height.

Timing selects **Time** (default) or **Note** with the shared bounded two-way knob. Mode retains its compact dropdown for **Per note / Retrigger / Legato**, below Timing in the same column. When the Envelope feeds a shared destination such as an LFO or track effect, Mode disables **Per note** and permits **Retrigger / Legato**. Header power and collapse remain independent.

In Time timing, Attack and Decay retain their millisecond controls. In Note timing, they each span 0–100% of the triggering note's full duration, in one-percentage-point steps. The initial Note values are 100% Attack and 0% Decay. Each timing keeps its own values when switched. Sustain remains a level and Release always uses milliseconds. Attack and Decay percentages are independent: if their sum exceeds 100%, note-off interrupts the unfinished stage and starts Release from its current level.

Per note resolves duration independently for each voice. Retrigger restarts on each note-on and uses that note's length. Legato uses the first held note's length; overlapping notes neither restart nor rescale it. Shared modes release only after the final held note ends. Note-off precedes note-on at a shared boundary. The host prepares full note lengths in processing-rate frames, including MIDI stretch, before playback. Trimming and direct seeks reconstruct progress from the original note start; they do not fit the envelope to the remaining visible clip. A host with an unknown live-note duration uses the retained Time values rather than predicting note-off.

| Stage | Value | Curve shape | Curve amount | New-envelope default |
| --- | --- | --- | --- | --- |
| Attack | 0 ms–10 s | Linear, Exponential, Logarithmic, S-curve | 0–100% | 5 ms, Linear, 50% retained |
| Decay | 0 ms–10 s | Same choices | 0–100% | 100 ms, Exponential, 50% |
| Sustain | 0–100% held level | Empty row | Empty row | 80% |
| Release | 0 ms–10 s | Same choices | 0–100% | 200 ms, Exponential, 50% |

All controls reuse the shared knob base. Time controls provide more travel for short durations and display ms/s; time, level, and amount readouts stay centered above their knobs, independent of the reset mark and current value. The same shared base labels time endpoints as 0 ms and 10 s, and level/curve-amount endpoints as 0% and 100%. Curve shape is stepped, cycles in both directions, and shows rising or falling diagrams at full curve strength. The project standard for all current and future knob shape icons is 10 by 6 logical points with a 1.25-point stroke. Reuse the shared diagram renderer and size in `knobs.rs`; individual units must not override these dimensions. Amount at zero produces a linear stage; full amount produces the strongest curve. Selecting Linear disables amount but retains it for switching back. Curve changes preserve stage duration and endpoint levels. Double-click resets each control to its new-envelope default; Shift, focus, keyboard, and disabled-input behavior follow the shared knob.

The reusable `daw-envelope` crate produces a 0–1 modulation signal. Each layer owns its settings; each note owns independent envelope state per layer, applied to that layer’s oscillator sum before the layers are mixed. Attack reaches one, Decay reaches Sustain, and Release begins at the current level when note-off arrives, including during Attack or Decay. Zero-length stages advance immediately. Sustain changes during playback ramp over 5 ms. Timing/time/percentage/shape/amount changes retain stage progress and anchor the remaining segment to its current level. Gain, pitch, and unrelated envelope edits retain in-flight stages. Preserve the implicit MIDI start fade. Envelope-shaped voices use their contour at the outer right edge. Internal repeats follow the [clip repeat tail rules](../views/beat-model.md#clip-repeat-tails). Mix export uses the same rendered history within the requested range. Include audio tail adds the reachable release allowance under the existing cap.

Envelope settings are versioned and saved inside their layer. Removing an envelope retains its settings for adding it again; playback uses the short note gate while it is absent. Old flat or collection instruments without an envelope load with the previous linear 5 ms attack/release, zero Decay, and 100% Sustain. Missing `timing`, `attack_note`, and `decay_note` fields default to Time, 1.0, and 0.0, preserving existing audio. Note fractions must be finite and within 0–1, even while Time is selected. Timing and both sets of values save with the Envelope through reopen, Save As, copies, and rate changes. Explicit malformed envelopes never fall back to defaults. Core rejects non-finite/out-of-range settings atomically. Saving records the migrated envelope explicitly.

## Current limits and follow-up work

The accepted [source-container architecture](../architecture/modular-audio-units.md#one-source-container-per-track) gives each MIDI track one instrument containing reusable oscillator units, modulators, and internal processing. The instrument owns routing and note/voice allocation and exposes one output bus to track effects and gain/pan. The current instrument supports parallel layers with oscillator sources, generic Envelope modulators, and an optional Amplitude stage. Oscillator Pitch/Gain, Amplitude, Auto-filter, and Drive own typed modulation connections. The Oscillator module implements multiple sources with a summed output. Layer outputs sum into the track’s single instrument bus. Independent shared [LFO components](lfo.md) also use the same source and destination contract. Internal effects and user-defined graph routing remain planned.

- Pattern length starts at one beat. Body edges trim its visible range or pad the source on expansion; header edges loop the visible range. Both gestures work in the arrangement and lower MIDI editor.
- One oscillator instrument per MIDI track, containing one or more layers, zero or more oscillator sources per layer, and multiple voices for polyphonic patterns. Oscillator frequencies at or above the processing Nyquist limit render silence. No MIDI file import/export, hardware MIDI, live note input, audition keyboard, or note clipboard yet.
- No audio/beat editor, effect chain, graph connections, saved graph layouts, missing-unit fallback, or standalone interface yet. The larger [Units design](../architecture/modular-audio-units.md) remains the source for that scope.
- Native device stability and the full eight-voice workload with representative effects require separate validation. Automated rendering and input tests do not establish device or cross-platform behavior.


Modulation uses the [shared portable source and destination contract](../modulation/contract.md). Source lookup, scope checks, typed route evaluation, and common smoothing belong to `unit-core`; the unit retains its audio processing and final parameter bounds.


## Instrument Main bus — 2026-10-16

The [Output bus](main.md) follows the regular layers in Effects. It receives their stereo sum and applies independent gain and pan before track effects. The Macros row in Modulation uses the same owner. Output starts expanded and saves its row and unit presentation. It cannot be removed or reordered. Missing Output data migrates to neutral settings.

Each oscillator has a stable ID and individual [Pitch and Gain modulation targets](../modulation/oscillator-pitch.md). Its routes use per-note or shared Envelope/LFO values through the shared destination interface. Pitch amounts use signed fractional semitones; Gain amounts use signed dB. Base transpose/gain and waveform phase remain independent of modulation.

## Sampler layer sources — 2026-10-17

A regular instrument layer can use [Sampler](sampler.md) instead of Oscillator. MIDI notes trigger independent stereo sample voices relative to the root note across the full MIDI 0–127 range. MIDI velocity and the existing Amplitude stage shape their output. One-shot continues the source after note-off; Gate follows the note gate/release. Clip boundaries and transport retain their existing behavior. Root note is the saved unshifted MIDI pitch, with the same C−1–G9 names as the piano roll. Existing oscillator layers retain their sound and source lists.

Envelope also supports [typed modulation inputs](envelope.md) for time, note fractions, Sustain, and curve strengths through the shared source/destination contract.

### Layer duplication identities and preparation

`InstrumentLayerSettings::duplicate` and `duplicate_group` share owned-identity copying and source retargeting. The UI calls them only after a valid release. Group copying retargets sources between all copied layers through owner/provider ID pairs, including equal provider UUIDs in different layers. Copy the complete retained layer state. Preserve its legacy name field, mix, source choice, component/effect order, power, collapse, removed-provider retention, and connection settings. Give the layer, oscillators/Sampler, Envelope/LFO/Macro providers, effects, and all routes fresh identities. Retarget provider references within the copied group to the copied owner and provider IDs. Retarget oscillator and Macro destination IDs and Envelope/LFO component-order entries in their own scopes. Inputs from outside the group keep their source IDs; outside consumers keep the original layer sources. Reuse `EffectInstance::duplicate` and the shared layer route iterator, also used by component-transfer consumer remapping. Oscillator destination IDs and provider IDs have separate namespaces; an equal old UUID must not combine their remaps.

Select all copied layers after release, retaining the dragged member as primary. Ordinary reorders retain IDs and clean no-op behavior. Retain immutable Sampler input/asset metadata and process required audio through existing worker preparation before publication. Failure/cancellation keeps the original session and playback. Save/reopen and undo/redo retain the resolved copied IDs and references. No project format or callback/DSP change is required.

### Layer group selection and dragging — 2026-10-21

Keep layer membership and one primary catalog destination in UI state. Plain header clicks select one layer; Shift-click toggles membership using `unit_selection::select`. Allow an empty selection. Paint every selected header through the shared row outline. Output is exclusive and cannot enter a regular-layer group. Mixing controls and component/effect controls retain their own gestures. Track changes clear the previous membership; view changes retain it. Prune missing owners after edits and undo/redo.

Capture a drag group with `unit_selection::drag_group` in saved layer order, independent of click order. Pressing a selected member must not collapse the group before the drag threshold. Dragging an unselected member uses only that member. Reuse `drag::group_insertion` for index correction and no-op detection. Move the whole ordered group or duplicate it with `duplicate_group`; preserve identity on moves. Copies keep links within their new graph and do not retarget consumers outside it. All changes use one `Edit::SetInstrument` through existing history and preparation. Previews and cancelled/no-op moves create no IDs and do not mark a change. Keep the existing insertion line, copy modifier at release, edge scrolling, focus restoration, and cancellation guards.

New Sampler IDs reuse the existing cancellable preparation worker and shared immutable sample input. Publish complete settings and banks together. Keep the live primary layer and selected group unchanged while copied Sampler layers prepare. The shared `prepare_audio_edit` path captures the intended copy selection in `Job::PreparedEdit`; apply it only with the prepared session on success. Restore the live selection after staging the instrument edit, before another Instrument frame can reconcile it against the original session. Failure or cancellation leaves the original selection, session, prepared audio and history unchanged. Synchronous copies still select their new layers on release. Regression coverage includes one- and two-layer copies, a visible busy frame, successful publication, worker errors, cancellation and undo.

### Instrument mix shortcuts and layer deselection

In Instrument, shared M/S action dispatch targets selected project tracks
or selected beat subtracks. Layer mix buttons and context menus dispatch
layer edits. Native and egui track shortcuts share the same guards.

Use the shared text-aware shortcut environment from Timeline. Non-text pane/control focus must not block M/S; text editing, modifier/repeat, disabled/window-focus, jobs/dialogs and active-gesture guards remain. The shared `perform_track_action` entry rejects M/S while any pointer button is held, including native dispatch; release-time menus and focused controls remain usable afterward. Other track actions keep their existing focus rules. Unmodified, non-repeated Escape clears both primary layer and layer membership as UI state, without a project/history edit. Observe it before pane widgets consume it, while allowing catalog Escape behavior to continue. Text entry and gesture cancellation take precedence. `selection_escape_available` reserves Escape for any armed layer gesture, including a fast move/release before activation. Keep `InstrumentUi::dragging` as the active-only predicate for other consumers; use `has_layer_gesture` for this cancellation guard. Retain both primary layer and group when cancelling. Retain the focused text widget ID at frame end and check its previous-frame focus before handling Escape, because egui can release focus at frame start. A later Escape after text editing ends can clear layers. Reconciliation retains an intentionally empty layer selection. Escape does not clear track selection.

## Oscillator unit Level — 2026-10-23

The Oscillator body ends with one standard 90-point Out strip after the Add strip and before optional modulation connections. Its top row contains the shared marked gain knob, named Oscillator level for accessibility; the second row contains output Pitch and the third contains Cents. Retain the shared padding, full-height dividers, compact Out footer, and normal unit height. The knob uses the shared gain range (exact silence through +12 dB), defaults/resets to 0 dB, and retains standard pointer, Shift, keyboard, focus, and Undo/Redo behavior. Compact/collapsed presentation hides the knob without changing its saved value. Output-strip background dragging selects/moves the whole Oscillator unit; the knob retains its own interaction.

Store `oscillator_level_db` in `InstrumentLayerSettings` and its saved-layer adapter. Missing legacy values default to 0 dB, retaining existing sound without an instrument-version change. Reject nonfinite/out-of-range values through normal instrument/core validation. Duplication and whole-layer copies retain Level. Source/unit transfers into an empty Oscillator destination carry the unit shell's Level; merges into an existing unit retain that destination's Level, as with its existing power/presentation settings. Individual source gains, mute switches, and modulation routes remain separate.

The shared MIDI runtime applies Level after the per-voice oscillator sum and before Amplitude, layer effects, and layer mixing. Sampler and Granulizer audio are unaffected by the dormant oscillator setting. Reuse `ModulationRamp` to smooth linear gain over five milliseconds, with an explicit zero target for the silence endpoint. Compatible renderer updates retarget this ramp without resetting oscillator phase, envelopes, source settings, or notes. Idle voices start at the saved target. Checkpoint cloning retains ramp state, and callback processing/retargeting neither allocates nor performs I/O. Per-source Pitch/Gain modulation continues upstream of this unit output control. Level modulation follows the shared destination contract described below.

### Oscillator Level modulation — 2026-10-23

Level is a PerNote destination using the existing typed `ModulationParameter::Level`, signed ±24 dB amount profile, and layer-owned `oscillator_modulations` vector. Unit Level routes omit `target`; Pitch/Gain routes require a valid oscillator UUID. Validate both groups together through `valid_mixed_modulations`, including unique route IDs across groups. No schema version change is required.

The portable `daw-oscillator::OscillatorLevel` stage owns the existing 5 ms linear base ramp, common 1 ms additive offset smoother, final ±96 dB summed offset bound, and +12 dB processed gain ceiling. Exactly zero base gain stays silent. The host prepares a separate untargeted route vector and calls `process_modulation` once per voice/sample before generating oscillators, then applies the resolved Level to their sum. Local and shared sources, including Output, use cached shared resolution. Level does not own note release. Neutral offsets preserve existing output arithmetic.

Compatible renderer changes retain offset smoothing and retarget route history through the shared matcher. Note-on resets offset/route state; idle/reset also takes the current base target. Snapshot/checkpoint clones retain stage state. A stable `OscillatorLevel { track, layer }` telemetry key publishes active voice gain extrema in dB before velocity, Amplitude and layer mixing, using prepared output handles. The UI uses existing Level amount controls, range markers, source metadata and processed dots.

Individual source removal/transfers retain unit Level routes. Whole-unit moves/copies carry them only into an empty destination, matching unit-shell transfer behavior; merges retain the destination's unit routes. Moving a complete unit removes its old unit routes. Copies use fresh route IDs; whole-layer copies also remap owned providers through the existing duplication path. Save/reopen and Undo/Redo use normal instrument transactions.

### Oscillator output Pitch — 2026-10-23

The Out strip's second row contains the shared Pitch knob, named Oscillator output pitch for accessibility. It uses the standard −48..+48 semitone range, zero reset, keyboard/Shift controls, and shared modulation marker. It transposes all sources together while retaining their individual Pitch settings and phase. Persist `oscillator_pitch_semitones` per layer with missing values defaulting to zero. Validation, duplication, shell transfers, history, and compatible playback updates follow Level. Output-strip dragging excludes all three knobs. Compact presentation hides these controls without changing values. See [output Pitch processing and modulation](../modulation/oscillator-pitch.md#oscillator-output-pitch).

## Lower-editor loop ruler — 2026-10-24

Audio and MIDI content reuse `time_ruler_at` from the Timeline arrangement. The caller supplies its gutter/scrollbar-adjusted rectangle, a stable pane-specific widget ID, and the scoped content transform. Retain distinct upper-band loop and lower-band playhead responses. The loop body moves the shared transport range; its edges resize; dragging empty label space creates a range; clicking an existing range toggles enabled state. Reuse `range_selection`, grid snapping, Shift bypass, cursor feedback, tooltips, theme colors, ticks and the playhead marker. Keep the arrangement and content IDs independent so one gesture is interpreted only by its originating ruler.

Loop gestures do not select clips or notes, seek the playhead, refit content, or change either viewport. Preview uses the existing live loop range and sync path; release records one history edit when bounds change. Toggle uses the existing transport command. Escape, disabled editing, blocked jobs/dialogs, or window focus loss restores the original loop and dirty state. Lower-band seeking retains its existing saved-navigation behavior. Loop bounds/enabled state remain project transport data; no new saved fields or audio processing paths are introduced.


## Editor note audition

Place a shared circular 16×16 Lucide Headphones toggle centered horizontally and vertically in the blank gutter left of the lower MIDI ruler. Keep it absent from audio editors, off by default, and in UI state rather than project data. Reuse the existing circular button’s on/off painting, tooltip and accessible state. Register clipped piano-key press regions with pitch labels. Enabled key presses audition the absolute pitch; existing-note presses while playback is stopped audition the pitch with clip transpose clamped to MIDI bounds. Drawing starts preview on press using its snapped pitch, while project edits still commit on release. For note-body moves while playback is stopped, audition the anchor note’s final preview pitch after group bounds and scale snapping, including Shift bypass. Track its last preview pitch and request a replacement only when that pitch changes. Do not retrigger for repeated frames, timing-only movement or edge resizing. Keep the preview scope through the drag’s own commit and optional sample preparation, without restarting on release. Mouse release anywhere sends note-off; a quick click retains the previous one-beat gate capped at 500 ms. Longer presses sustain until release, without a fixed hold limit. Retain the normal one-second release/effect tail and five-millisecond boundary fades.

Reuse the chord preview request worker, output mixer and stale-result scope. Chords keep their existing finite buffer path and duration. `Session::held_note_audition` prepares isolated instrument/bus/Master processing and required sample pitches on the worker. All MIDI/chord and beat previews use one isolated-session builder. Retain the complete routing/owner graph, including Returns, ancestors and sidechain/provider owners. Clear scheduled clips on every track and reset track solos and unrelated beat-subtrack solos. Retain local mute, the previewed beat instrument’s subtrack gating and normal send routing. Unrelated sounding or soloed tracks must not leak into the preview or gate it. `NoteAudition` retains one Renderer and renders bounded device-sized chunks; it must not repeat PCM, restart the source, or allocate a complete held-note recording. The renderer’s audition entry point bypasses clip scheduling after voice/bank preparation and starts one unknown-duration note through the normal per-note/shared controls. Release uses the same normal note-off stages. Keep envelope Note-mode fallback timing, continuous modulation context, sampler behavior and all six project rates shared.

The output stream uses four queued chunks and eight retirement slots. At each device callback, publish its demand in project frames, with the converter input batch and a five-millisecond scheduling floor as lower bounds. The worker waits for the first callback’s size hint before rendering PCM and adapts subsequent batches through the shared atomic hint. Cap each chunk at `NOTE_AUDITION_MAX_CHUNK_FRAMES`; do not size buffers by the hold duration. This keeps project/device rate conversion independent while covering converter batch reads. Worker-side rendering, waiting, allocation and PCM retirement stay outside the callback. The callback consumes chunks without restarting the gain ramp and returns old owners through bounded queues. Retire the stream container through the existing audition-owner path. Queue-full backpressure, producer completion, abandoned consumers, replacement, cancellation and underruns must not block or release final PCM owners on the callback. The hold duration must not increase buffered memory.

The preview scope requires a visible editor pane, enabled audition, and a matching project, track, and revision. Retain note drawing/moving previews through their own note-edit transactions and optional preparation job, retargeting that same scope after publication; it must not restart on release. Other blocked editing, Stop, Escape, focus loss, closing the editor pane or leaving Timeline, track/project changes and disabling the toggle cancel work and stop audio. Treat release separately from cancellation so short clicks still reach their minimum. Previews do not change the live project, prepared caches, transport or history.

## Live note pitch editing

During transport playback, vertical note moves publish pitch previews for each original selected note by project/track/clip/note identity. Do not start replacement audition voices for these presses or moves. Headphones does not gate live retuning. Group bounds, scale snapping, clip transpose and MIDI bounds use the existing editor calculations. Duplicate previews keep their originals unchanged. Timing, duration and structural edits retain the release-only edit path.

`engine::LiveMidiPitches` prepares shared atomic mailboxes on the control/worker thread. Each write replaces the latest pitch, preview state and generation. Bind handles only after worker preparation/warming; cloned runtimes detach them so caches, auditions and exports cannot consume transient input. Read bounded prepared note slots on the callback, without source lookup, allocation, locks or queue backlogs.

The native macOS bridge sends the latest complete drag preview to the playback
worker. The release edit carries the drag ID so the worker can keep only
validated final pitches through schedule publication and restore previews if
preparation fails. The note editor clears the preview when a drag switches to
copying, returns to the saved pitches, or is cancelled.

Release publishes the final pitch and commits the validated editor edit. When required audio is already available, the normal complete schedule acknowledges that generation; later drag writes still apply. When the edit needs background preparation, end its released preview at the last complete schedule's pitch. Do not use the newer editor pitch as the rollback value or continue duration-changing resampling of an old Sampler buffer. Active drags retain their live preview; restoring a released preview cannot overwrite a newer active generation.

Gesture cancellation, Stop, focus loss, closing the editor pane, leaving Timeline, and blocked edits end the transient preview. With pending audio, restore the complete playback schedule's pitch even when the gesture started from a newer editor revision. Cancel or failed background preparation keeps the visible editor edits, history and last complete playable revision. Retry prepares the current editor revision; only complete bank/schedule publication acknowledges its target pitches. Undo/Redo restores editor history and requests its required audio without reviving an older transient preview. See [background preparation](../architecture/background-audio-preparation.md#state-and-user-behavior).

Pitch-only pattern changes retain the schedule topology and compatible runtime. Hash clip properties and sorted note IDs, gates and velocities, excluding pattern asset identity and note pitch. Swap prepared schedules into the playing runtime while retaining voice slots, note age, oscillator phase, envelopes, LFO clocks, route state and smoothing. Retune oscillator base frequency over five milliseconds; existing pitch modulation remains additive. Source/root/range, gate, velocity or topology changes keep their existing reconstruction rules. Reuse portable Sampler/Granulizer retuning. All owner retirement stays outside the callback.

## Live transport loop tails

On a continuous loop wrap, send note-off without resetting the prepared voices.
Retain one-shot sample cursors and envelope releases until normal voice lifecycle
or a new trigger replaces them. Restart event scheduling at the loop source
position without reconstructing and erasing those voices. Preserve the wrap scheduling marker and preceding clip gain across a leading
gap until the first clip resumes. Keep normal seek/reset reconstruction and
nonlooping clip behavior. Reuse the same allocation-free
transport-wrap path as beat instruments, including latency-compensated feed clocks.
Audio clips repeat only the selected range while effects retain their histories.

## Merge MIDI clips

`Project::merge_midi_clips` returns a validated project snapshot and the surviving
clip ID. Accept one or more distinct selected MIDI clips on one track, sorted
by timeline position, with or without gaps. Retain gaps as silence at the existing
MIDI tick precision. Reject overlapping selections and any unselected clip within
the merged span. A single clip can consolidate its visible
range, including loops and trims. Full-length unlooped clips also qualify; do not
infer trim history from current source bounds or require unsaved provenance. Keep the exact outer
frame bounds. Require matching clip gain,
transpose, mute and channel settings. Reject missing IDs, audio, mixed tracks,
intervening unselected clips and incompatible settings without changing the project. Menu availability
uses `can_merge_pattern_clips` for the shared structural rules. Beat sources use
the [beat Merge contract](../views/beat-model.md#merge-beat-patterns).

Reuse split occurrence mapping and pattern construction for source offsets,
stretch ratios, repeat bases/phases and boundary clipping. Convert visible frame
bounds to the nearest MIDI tick, with positive note lengths. Unfold at most 4,096
visible note occurrences across the selection. Reject larger expansions before
publication. Preserve unique note IDs where possible; repeated/shared notes get
fresh IDs inside the resulting pattern. Keep notes separate across joins.

Create one immutable pattern asset; retain all existing assets. Keep the earliest
clip ID, name, color and common playback settings. Span the selection's exact frame
range with zero source offset, no repeat and no stretch. Select only the merged
clip. Publish through existing audio preparation and session history, with one
undo step. Follow the existing background preparation contract for MIDI edits.

Expose Merge in the shared Clip menu and clip context menus in the Timeline arrangement and editor pane. Use Command+J on macOS and Ctrl+J on Windows/Linux. Native macOS menu
callbacks and egui dispatch use the same availability and edit path. Retain text,
window focus, active gesture and blocked-edit guards. Other views disable Merge.

Single-clip consolidation reuses the same bounded occurrence mapping and source
construction as group Merge. Materialize only visible notes, including repeat
phase, source offset, stretch and boundary-clipped gates. Keep the clip identity,
start and length, name/color, gain, transpose and mute. Clear source offset,
repeat and baked stretch. Keep original assets unchanged. Publish one selected
clip through the same preparation/history path and restore its previous source,
trim and loop with one undo. The same guards, menus and Command+J/Ctrl+J apply.

### Retained MIDI trim windows

`Edit::ResizeMidiPattern` and `Project::trimmed_clips` share the window resize in
`midi_trim.rs`. `start_tick` is the signed left-edge change; the signed right-edge
change is `end_tick - saved_pattern.length_ticks`. This anchor stays unchanged
after a trim because the source is retained. Bounds include hidden source space
before charging expansion against the `u32` source-tick limit. A source already
at that limit must still allow hiding and restoring its existing ranges.

Compute new clip start, source offset, visible/base length and looped arrangement
length with checked frame arithmetic. Reject empty windows, timeline overflow or
source-padding overflow atomically. Pad before the source only when the offset
would become negative. Shift every note by the smallest whole-tick padding that
covers the deficit; extend the retained source end only when the new window
requires it. Never crop hidden notes or shorten crossing gates during a trim.
Keep no-op source identity, common group overlap resolution and release-only
publication. Save/reopen and undo/redo retain hidden notes. Merge remains the
explicit operation that writes only visible occurrences into a fresh source.

## Oscillator fine tuning and unison

Each source saves Cents (−100 to +100, default 0), Unison (1–8 whole voices, default 1), Detune (0–100 cents, default 10), and Width (0–100%, default 100). Width uses the shared knob with a percentage readout above its face, matching Plate Reverb Width. Out adds a third-row Cents knob with the same bounds/default. Missing fields preserve legacy sound. The saved `off`, `two`, `four` and `eight` values retain their original voice counts. The additional counts save as `three`, `five`, `six` and `seven`. Core validates finite bounds. Serialization, duplication, transfer and history retain all settings.

Dragging Unison or Detune previews the draft through the shared audio output during playback and live MIDI monitoring. The UI submits a transient render plan for the same project, track, layer and oscillator through the existing graph worker. The project and history change once on release or text commit. Escape, loss of window focus, or leaving the control view restores the saved render settings if a draft is active.

For Basic waveforms, the portable oscillator prepares one backend per internal voice on the control thread. Voices use deterministic distinct initial phases, symmetric detuning from −Detune to +Detune, and symmetric stereo panning scaled by Width. Average the internal voices, then sum independent source strips without normalization. Width zero produces identical channels. One voice retains the original Off samples. Suppress each voice at invalid/nonpositive/Nyquist frequencies. The engine carries stereo through the shared render path.

Source and Out Cents compose with coarse Pitch and shared Pitch modulation. Pitch routes remain addressed by source UUID and apply equally to all internal voices. Cents and Width are typed modulation destinations through the [shared oscillator contract](../modulation/oscillator-pitch.md#cents-and-width-modulation--2026-11-09); Detune remains a base control. Continuous edits use 5 ms ramps and compatible phase/history transfer without callback allocation. Unison voice-count changes use prepared renderer replacement and the existing output transition. Reset and seek retain deterministic phases. The legacy mono source adapter averages the stereo output; the stereo source API and modulation destination expose stereo.


### Oscillator glide

The Glide strip beside Out has one time knob and uses the shared strip
footer. Each Oscillator unit saves one whole-millisecond duration from 0
to 1,000 for all its tonal sources. The default is zero (Off). Dragging
the knob commits one instrument edit on release. Noise ignores glide.
Whole-unit transfers to an empty destination carry the Glide time. A
source strip uses the time set on its containing unit.

When loading an earlier save, use the saved unit time. If there is no unit
setting, use the first nonzero time saved on a source. Ignore legacy mode
and rate fields. The next save stores only the time on the unit.

The ramp moves linearly in semitones over the configured duration. Resolve
the duration at the project sample rate, rounded to the nearest frame with
a minimum of one. Zero duration or interval takes the direct pitch path.
The ramp runs before tuning, modulation, and unison. A settings edit
affects later attacks. The active ramp keeps its original duration through
release and compatible render updates.

Arrangement playback and export pair the current onset group with the last
distinct onset group in the clip pass. On a clip repeat, pair the first
onset with the last onset in the preceding pass. Use the visible portion
of a partial first pass. Precompute repeat pairs so indexed chase uses the
same references.

When two MIDI clips touch on the same track, pair the first visible onset
in the second clip with the last visible onset in the first clip. Use the
scheduled clip bounds, including trim, stretch, and repeat phase. A gap,
muted clip, or clip without visible onsets breaks this connection. Prepare
these pairs for playback, export, and indexed chase.

On a transport wrap, pair the first new onset on each MIDI track with the
last onset played on that track within the loop during the preceding pass.
Keep that reference across gaps and clip boundaries. When the preceding
pass has no onset, the first note or chord starts at its own pitch. Prepare
pairing storage off the audio thread.

Group attacks by stretched reference frame. Pair pitches in ascending
order. When the group sizes differ, choose the nearest available pitch
for each note in the smaller group while leaving room for the remaining
pairs. Unmatched notes start at
their own pitch. Rests preserve the previous group. Apply each clip's
transpose and clamp both pitches before calculating the interval. Indexed
chase initializes the ramp at the note's elapsed age with
the normal restart phase. Fast Play uses this chase for held MIDI notes.
Fast jumps during playback use the score reference for later attacks.
Isolated auditions and fixed-pitch Beat triggers start at their
target pitch.

Live MIDI groups accepted note-ons from each target's first attack through
25 ms later, using the input timestamps in project-rate frames. Each
attack starts immediately. It uses the nearest unused distinct pitch from
the previous group, with ties going to the lower pitch. Untimestamped
attacks use separate groups. Arrangement attacks and releases leave this
history alone. Compatible live handoff preserves it. Reset and live-route
release clear it.

### Noise waveforms

Save White noise, Pink noise, and Brown noise as `white_noise`, `pink_noise`,
and `brown_noise` in the existing oscillator Waveform field. Keep the source
ID, oscillator state version, and other strip settings. A layer's Oscillator
can contain both Basic and noise strips.

Prepare the shared [Noise generator](noise.md#portable-generation) for each
noise strip and seed it from the oscillator and note IDs. Use neutral Color
and unity generator gain. Apply the existing oscillator Gain, Power,
modulation, and output Level path. Width uses the generator's stereo blend
and accepts oscillator Width modulation. Pitch and Cents, including the Out
controls, apply to Basic waveforms. Noise ignores the stored Unison and
Detune values. The strip dims pitch, cents, and the joined unison controls
for noise and enables Width for all noise types.

Carry noise as stereo through mixing. Compatible Width and Gain edits retain
the generator history. Switching waveform uses the existing prepared renderer
replacement. Note start, render, seek, and compatible updates use the
normal voice lifecycle with no callback allocation.

## SwiftUI MIDI editor actions

The native piano roll reads scale identifiers and pitch classes from the
shared MIDI scale definitions. Store root, scale, and snapping in the
track's MIDI options. Preserve input channel and monitor mode. Use project
musical positions for clipboard notes and keep paste inside the editable
source pass. Paste Replace changes the selected notes and the destination
pattern in one undo step. Use the shared isolated render and audition
stream for the keyboard and note preview. Cancel audition when the view
leaves or playback starts.

Pin MIDI Options to the left of the piano roll and align its header with the
ruler. Use the same sidebar width as the native Audio Editor. Keep the selected
note velocity draft in the slider until release. Commit one batch if the
selection and source notes still match. Trimmed-out notes leave the selection
and cannot receive a velocity edit. With no selection, the same slider sets
the velocity of newly drawn notes as editor state. Use secondary note colors for pitches
outside the selected scale, including repeated previews. Highlight the piano
key for the held audition pitch.

Expose all 128 piano keys as named buttons to VoiceOver. Use the same key
geometry for drawing, mouse hit testing, and accessibility. Reveal the key
vertically when VoiceOver moves focus outside the visible keys. Activation
uses the finite audition path, at the key's absolute pitch, with Audition
Notes enabled and the normal audition guards. Announce pitch and velocity
for placed notes. Include clip transpose when auditioning a placed note and
clamp that preview pitch to the MIDI range.

Start held audition on primary pointer press over an existing note in Edit
mode. Use the rendered source-pass geometry to match the pressed note. Keep
the held preview at the same pitch during a timing move or resize, and update
it only when a pitch move changes the effective pitch. Pointer release ends
the held preview and performs selection without replaying the note. Keyboard
and accessibility activation use the finite audition path. Right-clicking
an unselected note selects it before opening the context menu. Retain a
selected group when right-clicking one of its notes. Shift-double-click
retains note selection behavior and does not delete the note.

During a note move, use the live copy modifier to highlight the copies and
use its state on release to decide whether to copy. Preserve their preview
until the edit publishes. Change the selection to the new clip and note IDs
after all copies appear in the published project. A cancelled or rejected
edit retains the originals. Retain the released preview for moves and
resizes through publication as well.

Use the same hit zones for note hover and drag start. Each resize zone is
six points wide or one third of the visible note width, whichever is
smaller. Use the native open hand for the note body and the horizontal
resize cursor for both edges. A move uses the closed hand and switches to
the copy cursor as Option is pressed or released, including with the
pointer held still. An edge drag keeps the resize cursor while Option
changes. Release or cancel the active cursor with the gesture. A plain
click on a selected note retains the group.

Use the ruler's project grid for drawn note endpoints, note moves, and
resizes. Clamp to the editable interval before looking for a grid line.
Choose a line within six logical points in bar, beat, then subdivision
order. Use the nearest line at the chosen priority. Shift bypasses the
grid during preview and at release. Keep the press position for a draw
and preserve the timing of a pitch-only move. Convert the result to
source ticks with the clip clock, including trim, repeat phase, and
stretch. Use one visible subdivision for the length of a click-created
note, converted to source ticks. Select it when its edit publishes.

Use the same six-point grid priority for MIDI clip moves, duplicates, and
body trims in the Timeline and lower editor. Compare both edges of every
moving clip at each grid priority. If no grid line is in range, consider
the destination clip boundaries. Apply the chosen delta to the group.
For a single MIDI trim, query the shared pattern trim bounds at drag start
and clamp before snapping. For a group trim, snap the dragged edge once
without applying the primary clip's source limits to the group.

Give native alignment feedback when a valid snap engages or changes
target. Time and scale targets reached together give one pulse. Shift
clears the snap during the gesture. Leaving a target lets it pulse again
on re-entry. Reset the feedback on release or cancellation. Apply the
same time feedback to Finder placement previews and their final drop.

In the native editor, start a drawn note's held preview on pointer press.
Capture its pitch, velocity, and source anchor at press. Resize the draft
until release, then submit one note edit. While drawing, use the shared MIDI
overwrite rule to preview same-pitch trims, splits, and removals in the
edited clip and its loop repeats. Read the saved source for each projection
without changing it or other clips that share it. Retain the last projection
while its release edit is pending. Show note move, resize, and copy previews
in loop repeats as well. Move, resize, copy, paste, and velocity changes
preserve overlaps. Draw mode can start inside an existing note. A tap uses
the grid subdivision as the default length.
Escape, focus loss, or blocked editing cancels the draft. Keep a released
audition through the commit that adds its exact note ID to the original clip.
Use the existing held-note minimum gate and release.
Plain clicks in empty Edit space clear note selection. Shift-clicks in empty
space retain it.
