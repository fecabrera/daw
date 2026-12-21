# View menu panels

## Accepted behavior

The View menu lists Timeline, Instrument, and Mixer, followed by a
separator, all toggleable workspace panels, a second separator, and the
full-screen command. macOS retains AppKit's native full-screen command. The
in-app menu sends the equivalent viewport command.

| Panel | Available views |
| --- | --- |
| Effects Catalog | All |
| Components | All |
| Chords | All |
| Sources | All |
| Clip Settings | Timeline |
| Track Mixer | Timeline, Instrument |
| Effects Lane | All |
| Timeline Editor | Timeline |
| Returns | Timeline, Mixer |
| Master | Timeline, Mixer |

Keep unavailable panel entries visible, disabled and unchecked. A supported
panel's checkmark reads the current view's actual visibility, including when a
job temporarily disables its command. Refresh native menu states every update;
do not cache checks when creating the menu. View switches expose that view's
existing preferences. Preserve the existing Clip Settings reset on leaving
Timeline. Catalogs and inspectors may still show their existing empty-selection
placeholders; menu availability matches the corresponding toolbar panel.

The Effects Lane starts open and shares one visibility setting across Timeline,
Instrument, and Mixer. In Timeline, the editor and Effects Lane share the
lower slot. Opening one hides the other. Each view remembers its own
left panel choice. In every view, the toolbar and View menu list Effects,
Instrument components, Chords, and Sources in that order. They share one
slot. Effects is interactive in all views, Components in Instrument, and
Chords in Timeline. The toolbar and View menu can open or close each panel
in every view. Outside its supported view, the catalog body is disabled,
including folders, filters, selection, shortcuts, scrolling, audition and
drag. Instrument’s full Tracks panel is
always visible. Its Components catalog still follows the selected instrument
tab, and an open Components or Effects catalog still switches with the
Instrument Effects tab.

Sources uses the shared catalog list and row widgets. Its Audio, MIDI, and
Beats folders start collapsed and remember their expansion across views.
Each folder lists live project assets of that type in project order. Entries
include unused assets and references to missing files. Select by asset ID.
Plain click selects one source, and Shift-click toggles membership.

In Timeline, dragging a selected row places its selection in project order.
Dragging an unselected row places that source alone. Every source must fit
the target track kind, and beat patterns must match the destination beat
instrument. Preview full-source clips and overlap changes with the shared
Timeline drop geometry and clip drag preview. The arrangement retains its
normal clip colors. Empty space below the last track previews a new audio
or MIDI track. Beat patterns use their owning track. Commit one undo step
on release. The clips reference the
existing assets. Reject incompatible targets and leave the project unchanged
on cancellation. Instrument and Mixer support browsing and selection.

## Shared state and dispatch

`daw_ui::ViewPanel` owns stable panel metadata and the view-availability matrix.
`DawUi::view_panel_enabled`, `view_panel_selected` and `toggle_view_panel` are the
shared native/in-app menu contract. Toolbar toggles call the same dispatcher.
Retain existing dialog, preparation and active-gesture guards, catalog selection
cleanup, catalog exclusivity and effects-lane selection cleanup. No panel toggle
changes project history, audio routing or processing.

### SwiftUI Timeline Preview

Use a native segmented switcher and 11-point tree text for the four catalogs.
Use the app accent color for the selected segment.
Match the switcher row to the track header height. Place the Chords root note
picker below the tree in a row that matches the Master row height. Put the
label on the left and the picker on the right.
When the page frame is visible, draw a separate frame around the sidebar
with the configured page corners and frame width as the gap to the timeline.
When the page frame is hidden, place the sidebar flush against the timeline
with a divider that matches the timeline borders.
Use the shared effect and component registrations and chord presets. Effects
target a track or Master. Components target regular instrument layers or
their registered modulation lanes. Audition chords through the selected MIDI
instrument. Source and chord drags use the Timeline placement preview and
shared overlap transactions. Commit a compatible drop once on release and
record one Undo entry.
Start a catalog drag from the row under the initial press. A drag from an
unselected row carries that entry. A drag from a selected row carries the
selected entries in catalog order.
On iPad, start the drag by moving right from the entry. The item floats
beside the touch until a compatible destination shows the chord or unit
preview. Audio sources keep their floating label during placement. Vertical
motion scrolls the catalog. Press and hold an entry to open its context menu.

Finder audio drops use the same Timeline geometry, ghost, and overwrite
rules. Decode and build the waveform on a worker. Hold the preview's decoded
audio through import so the shared cache can reuse it. A release before
preparation finishes retains its target and Shift state, then resolves the
snap using the decoded length. The project changes once, on import.

Place Clip Options and Track Mixer, a divider, then Returns and Master
in one glass group in the Timeline title bar. Separate the group from
Fit Arrangement and zoom. Both inspectors sit inside the Timeline frame,
outside its input and drop geometry. Both share the ruler and track toolbar's
header height and bottom divider position. Instrument uses its own glass Track
Mixer toggle. The native View menu mirrors these controls. Timeline
Returns use a resizable, independently scrolling bank above Master.

Native AppKit items use bounded enum tags, no new key equivalents, and the
existing main-thread command queue. Revalidate queued actions against the current
view before toggling. Keep the two panel-section separators before AppKit adds
its full-screen item.

## Validation

Check the availability matrix, checked-state refresh across views, unsupported
and blocked actions, catalog exclusivity, toolbar/menu parity, section ordering
and separators, and full-screen viewport command dispatch. Keep headless texture
delta cleanup and run both debug and release workspace tests. Native macOS menu
appearance and Windows/Linux window behavior require platform checks.

## Timeline Track Mixer

The right toolbar reaches the status bar in Timeline, Instrument, and Mixer.
It shows Clip Settings followed by Track Mixer in fixed positions in all three
views. Clip Settings is enabled in Timeline. Track Mixer is enabled in Timeline
and Instrument. Dim unavailable buttons. Both use the shared View-panel
dispatcher and gesture, job, and dialog guards. The Timeline inspectors are
mutually exclusive. Opening Track Mixer cancels unconfirmed clip
settings. Left catalogs remain independent. Track Mixer starts hidden and retains
its choice across view switches in the app session. Instrument has a separate
visibility choice for the same panel.

Reserve two standard Mixer strip widths (120 logical points each) outside the
Timeline canvas and drop bounds. Keep the right rail available when the inspector
is closed. Constrain the inspector to leave the existing minimum Timeline width;
scroll the strips horizontally and vertically when necessary.

Resolve the primary selected track by stable ID each frame. Show that track on
the left and its immediate `group_id` bus on the right, or Master when ungrouped.
Group and Return tracks follow the same rule. Master selection shows Master once,
with no parent. Always show the standard ControlPanel “Track mixer” header and
its bottom divider, including when a track or Master is selected. Place the
scrolling strips below this fixed panel header. Empty selection shows the
“Select a track” placeholder, using the same padding, small secondary text and
form-row baseline as Clip Settings. Selection and topology
changes must update the strips without stale references.

Reuse the [Mixer output-destination label](mixer.md), `mixer_strip` and its headers, numeric fields, faders, meters, send rack and
control updates. Headers use Mixer geometry, colors and text; inspector names are read-only
and must not start Timeline track drags or duplicate Timeline rename fields. Controls edit their own track without switching selection.
The right toolbar owns the single divider between the inspector and toolbar;
Master must not add a second outer strip border in Timeline.
Panel toggles and rendering do not edit project history or audio routing. All
controls respect blocked editing. No new audio processing or callback work is
introduced.

Validate toolbar/menu parity, inspector exclusivity, parent resolution, Master
selection, control edits, blocked input, view switching and canvas separation with
automated egui frames. Native layout, scrolling and meter motion need UI checks.

## Timeline Return and Master visibility

Timeline reuses Mixer's Return (`CornerDownLeft`) and Master (`BoomBox`) toolbar
buttons in the existing right toolbar. Stack Returns above Master at the bottom,
using the standard toolbar width, button size and inset. Retain Clip settings and
Track Mixer at the top. Place the visibility buttons next to the status bar
with the editor or Effects Lane open or closed. Both buttons use the shared View-panel dispatcher,
selection style, tooltips, accessibility names and editing guards.

Store separate Timeline and Mixer visibility choices in UI state. Default each
to visible and retain them across view switches for the app session. Hidden
Timeline Returns reserve no bank height; hidden Master reserves no pinned row
height. Do not paint or interact with hidden rows, their dividers or drop targets.
Keep selection, project history, audio routing and processing unchanged.

## Instrument right toolbar

Reserve a standard-width right toolbar outside the Instrument canvas and drop
targets. Keep Track Mixer below the disabled Clip Settings button. Its state starts closed and stays
independent of Timeline. Constrain the panel to leave room for lane labels and
the lane-specific collapse buttons.

## Instrument subviews

Show two joined control groups at the top of Instrument. The first group lists
All, the selected instrument’s layers by stable ID, and the Add layer button.
Label each layer tab with its one-based position. Use “Layer N” in headers
and modulation menus. Derive labels from current order and retain stable
IDs for selection and routing. Keep legacy names in saved projects. Round the two outer edges of the group. The second group
contains LFOs and Envelopes and stays visible. When the layer group
does not fit, scroll All and the layer tabs. Pin the Add layer button to the
right edge of the Layer group, beside the modulation group.
Use the toolbar's 8-point padding between the two groups.
At narrow widths, put the Track Mixer below the tab bar when it would cover
the modulation group or leave too little room to scroll the layer tabs.
Place the groups beside the shared Timeline track headers. Disable the
modulation buttons for audio tracks, groups, and beat parents.

- All arranges rounded layer strips side by side in instrument order.
  Use the shared unit strip layout and renderer, with the standard fill
  in every selection state. Use the lighter shell backing around and
  between the strips. Put a passive vertical Layers header
  before the first panel. Follow the last panel with the Oscillator add
  strip and a passive right header in the unit header style. Keep both within the same shell. Activating the add strip appends an empty layer and
  selects it in All. Match the outer insets of the Effects lane. Scroll
  horizontally when the headers overflow the workspace.
  Match the standard unit strip width, content padding, and title font.
  Put the shared horizontal stereo meter above two standard knob rows for
  Gain and Pan. Put the position label `L<N>` at the left of the footer and
  compact Mute and Solo buttons at the right. Size the strip to fit the meter,
  two knob rows, and footer with standard spacing.
  Double-click the header to open
  its numbered tab. Meter and mix controls retain their own interactions.
  Use the same press and drag states for units and layer strips. A
  stationary press keeps unrelated controls available. Drag guards
  take effect after the pointer crosses the movement threshold.
  Reorder within the header row. The header context menu offers
  Duplicate layer and Delete layer.
- All opens by default for a new or opened project. A numbered layer tab
  shows its source and Effects rows.
  The bottom Effects Lane shows the track or beat-subtrack chain.
- LFOs and Envelopes each open their fixed provider lane. All shows the shared
  Macro unit below Layers, followed by rows for layers with Macros. The shared
  unit is visible when empty and starts with zero controls. Drop a Macro on
  a numbered layer tab to target an empty layer. Preview the drop on the tab
  and display the layer row after installation. The Instrument components
  catalog keeps every category and entry across subviews. Expanded folders
  show disabled entries alongside available entries. All enables Macro.
  Numbered tabs enable sources and processors. LFOs and Envelopes enable their
  matching components.
- Layer and Effects use a shared title panel with the
  same 26-point width as the unit left header.
  Center the passive titles vertically, reading from bottom to top. Reuse the
  unit title renderer and keep the neutral panel fill. Continue
  the Tracks toolbar divider under the subview tabs at the same height.
  Extend the scrolling content and drop areas to the right edge. Use the
  saved layer compact state for lane height. Each unit keeps its own collapse
  control.
- The LFOs, Envelopes, and instrument-wide Macros rows use the standard unit
  padding from the left edge and use the full available width.

Instrument uses the Timeline track header controls, including a pinned Master,
with shared vertical scroll. In the macOS preview, the Instrument Tracks
toolbar and subview tabs share the Timeline ruler height. The Instrument
and Effects lanes use the same frame and Add control geometry. Both views
use the same track height in the transport toolbar. The horizontal slider
and Fit All Clips remain visible and disabled in Instrument.

Tab switches change presentation state. Use layer tabs for group selection
and reordering and as cross-layer drop targets.

The layer tab context menu targets the clicked layer. Show Duplicate, a
divider, Mute and Solo, another divider, and Delete. Opening the menu
preserves selection. Disable deletion on the final layer. Use pointer
controls for layer actions. Dispatch keyboard actions through the shared
Track handlers. Clip actions and shortcuts are disabled in Instrument.

Only geometry in the active tab participates in selection and drops. Reuse the
existing lane editors, collapse state, owner IDs and edit transactions. Keep
audio rendering, saved component order and modulation discovery independent of
the active subview.

Draw one full-width bottom divider on the last displayed row in each instrument subview.
Adjacent rows share a single divider.
Clip the dividers to the lane scroll area. New rows start expanded. Loading a
project restores its saved row heights.
