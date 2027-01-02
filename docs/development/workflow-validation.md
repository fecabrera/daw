# Workflow validation

Run the workflow suite after every change on a supported desktop platform.
Install the repository's build prerequisites before running the command.
On Linux the GTK check uses Xvfb, xauth, `dbus-run-session`, and ImageMagick's
`import` command. On macOS
the Native Preview checks use full Xcode.

```sh
python tools/check_workflows.py
```

The command creates a new evidence directory in the system temporary folder.
Use `--output-root` to choose a parent directory outside the checkout.
Open the printed `README.md` for the result, screenshot index, and PNG dimensions. The
`report.json` file includes individual test results from the suite logs.
A failing check or missing screenshot makes the command return an error.
Use `--screenshots-only` to rerun the visual scenarios during development.

## Coverage for new UI and units

Add automated screenshot cases in the same change as each new UI component or
unit. Extend a workflow scenario when it can show the new component. For a
unit, extend the shared fixture matrix with its default state and representative
states for its controls, modes, and interactions. Run the cases in egui and
Native Preview when both apps expose the UI. Use the same fixture settings for
both apps. Confirm the report contains the new screenshots and keep the
generated files outside the checkout.

In the egui evidence, compare the closed and open context menu captures for Oscillator and Amplitude Envelope. The Oscillator menu shows **Replace with**, and the Amplitude Envelope menu shows **Split into Amplitude and Envelope**. The Native Preview window captures exclude macOS context menus.

Compare the egui `eq-handle-enabled.png` and `eq-handle-disabled.png` captures
with their `-menu` captures. Right-clicking a handle shows the matching power
action and Remove. Native project smoke inspects the AppKit menu and dispatches
its actions because the menu appears outside the captured app window.

Compare `eq-handle-single-selected.png`, `eq-handle-multiple-selected.png`,
and `eq-handle-toggled-off.png` in both desktop reports. The workflow
clicks the first band and Shift-clicks the second band twice to add it to
the selection and then remove it.

Compare the `timeline-track-selection-*.png` captures in both desktop
reports. Click the track, Beat subtrack, and Master from their headers and
lanes. Check that the two areas below the scrolling tracks clear all
selection. The fixture also checks that an empty lane clears Master.
Check `timeline-track-selection-marquee-held.png` in both desktop reports.
The rectangle must cover parts of two highlighted clips before release.
In Native Preview, both manual zoom and Fit Arrangement check the live
highlights, primary clip and unchanged track selection as the rectangle
crosses two clips and returns to empty space. Manual zoom checks two widths
with both clips selected and checks the owner tracks on release. A second
drag checks Escape and the subsequent mouse-up. In Fit
Arrangement, mouse-up crosses the second clip. Check the final outlines
and track selection in `timeline-track-selection-marquee-clips.png`.

Check `timeline-marquee-inspector.png`, `timeline-marquee-editor.png` and
`timeline-marquee-both.png` in the native report. Each compact fixture
starts with an empty selection. The visible Clip Options form must follow
the primary clip and the ordered targets while disabled. Release and Escape
must restore editable controls for the final selection. With both panels
open, only the inspector shows the form.

For a timing comparison, use optimized builds with the same window size
and manual zoom. Start with the pane open and no track or clip selected.
Measure the first movement in empty space, first hit, second clip, return
to empty space and next hit separately. Repeat with both panels closed.
To check the cost of unrelated rows, split the clips on the other two
demo tracks in a temporary copy. Keep their total duration fixed. Compare
the same two selected clips in each run. Report SwiftUI update times
separately from frame presentation.

Native Preview checks selection on the first release for Beat and Group
headers and for Beat, Group, and MIDI lanes. The test gives each of those
selections a 250 ms deadline. The subsequent double-clicks must still
create a MIDI pattern, create a Beat pattern, and open a group rename.

The native selection check also toggles the second clip after a header
click and clicks a clip, Master and the same clip again. It checks each
selection with the editor closed. It skips PNG encoding between the rapid
clicks so a high-resolution display cannot hide a false double-click.
Compare `timeline-track-selection-remove-second-clip.png` and
`timeline-track-selection-clip-before-master.png`. Both should show
only the first clip selected with the arrangement at full height.

Compare the Timeline clip power captures in both desktop reports. The
`timeline-clip-power-before.png` capture shows two selected clips.
`timeline-clip-power-disabled.png` shows both selected clips in grey.
`timeline-clip-power-enabled.png` shows their restored track colors.
Unselected clips keep their colors throughout.

Compare `timeline-audio-editor.png` in egui, Native Preview, and iPad evidence
for the clip tint, title, outline, and peak columns. The desktop repeat captures
show the dimmed repeat with its header, border, and grid visible in both channels.
Compare the lower pane header in the Audio, MIDI, and Beat captures for the
editor title, clip or track name, and Close. Check that each toolbar spans the
sidebar and canvas, with Edit actions on the left and Fit and zoom on the right.
The native Beat editor is shown in `subtrack-rename-before.png`. At the
compact window size, the workflow reveals the initially offscreen Beat
subtrack in the Timeline. For each pane it waits for one visible rename
field to own AppKit focus before capturing `subtrack-rename-timeline.png`
or `subtrack-rename-beat-editor.png` and checking the published name.

Compare `audio-viewport-before.png` and `beat-viewport-before.png` with their
`-reopened` and `-returned` captures in egui, native macOS, and iPad Simulator
evidence. The rulers, waveforms, and step rows should line up after reopening
the same editor or switching away and back.

Compare `open-recent.png` and `open-recent-after-save.png` in the egui
workflow. The project saved through the first-save flow appears above the
previous project. The iPad workflow also checks the saved entry and opens it
from Open recent after an app relaunch.

The Audio, MIDI, and Beat `-viewport-project-reopened.png` captures check the
same views after rebuilding the workspace from a saved project. The iPad
check restarts the simulator app and opens a copy at a new path. Native macOS
captures `-viewport-from-egui.png` from a project saved by egui. The egui
handoff test opens the manifest saved by the native workflow.
The macOS evidence app starts with legacy scrollbars and opens the egui
project at the compact CI window size. Both native Beat reopen checks verify
the visible vertical scroll position and the saved viewport values. The Beat
Editor waits for SwiftUI to report enough scroll range before requesting the
offset. The workflow waits for the visible position before taking the capture.

In both desktop apps, compare the Audio, MIDI, and Beat
`-double-click-before.png` and `-double-click-fitted.png` pairs. Each check
double-clicks the arranged clip with its editor already open at a saved zoom
and scroll position. The clip should fill the editor width from its start.
The Fit Clip button must produce the same time range as the double-click.
The macOS workflow opens a fresh workspace for each action so both start at
the same saved position.

Compare egui `effects-lane-added.png` with Native Preview
`effects-lane-frameless.png` for the full-width Effects Lane header and the
unit row below it. The egui interaction tests check that the header stays in
place while the unit row scrolls and that Add and Close act on the lane.

Compare `instrument-layer-add-before.png` with
`instrument-layer-add-after.png` in both desktop apps. The workflow clicks
the Plus button in the Instrument tab bar while Layer 1 is open. The new
layer tab is selected, and the workspace shows its Layer and Layer Effects
lanes.

Compare Native Preview's `modulation-copy-move-preview.png` with
`modulation-copy-preview.png`. The translucent ghost uses the same
grab point, movement, and positioning rules as a regular move.
The workflow checks the rendered Source heading's horizontal position
at the same pointer position in both captures. Neighboring strips slide
aside to show the destination. Compare with
`modulation-copy-end-preview.png` to see the gap change positions.
Compare `modulation-copy-before.png` and `modulation-copy-after.png` to
check that release inserts one copy in the gap. Releasing Option before
mouse-up over Add Modulation leaves the route list intact.

Compare Native Preview's `project-settings.png` with the App Settings
form. Project and Audio use the native grouped form. The title and
Cancel and Apply buttons stay visible outside the scrolling controls.

In Native Preview's `settings-themes.png` and the iPad App Settings
capture, check that Refresh Themes matches the size of the Copy and Open
Themes Folder buttons.

Compare `settings-appearance.png` with `settings-appearance-frame-off.png`
in the egui report. Check the Accent color, Theme, Themes folder, and Page
Frame order. Check the Themes folder label at the left and the two folder
actions at the right. Where available, check that Titlebar follows Page
corners with a separator. Check that both size controls dim while Page
Frame is off.
In Native Preview, compare `settings-page-frame-on.png` with
`settings-page-frame-off.png`. In egui's `settings-stem-separation.png`,
check that Choose and Clear align at the right edge with no model selected.

Compare `settings-plugins.png` in both desktop reports. The failed
plug-in shows a question-mark icon on its row, and the available
plug-in has no error icon. Hovering the question mark shows the error.

## Platform runs

The platform workflow runs after branch pushes and on pull requests to main.
Each Test job reuses its existing test results and runs the egui evidence
scenarios. The macOS Test job also uploads the generated unit projects and the
project saved by egui, with their audio bundled in each project. The **Swift
evidence** job downloads these fixtures, runs
project and playback smoke checks, captures native screenshots, and reports
both project handoffs separately. Swift's handoff checks three verified
editor screenshots. The egui handoff requires a Swift manifest exported
to the current run's scratch directory. Both jobs must pass before
macOS packaging. On Apple Silicon, download the reports from
`workflow-evidence-macOS-ARM64` and `workflow-evidence-swift-macOS-ARM64`.
GitHub Actions retains the reports, screenshots, and fixture artifact for
14 days.

The platform Test jobs use the Cargo test profile for Clippy, workspace tests,
and their CLI, plug-in, and GTK binaries. Windows skips Rust debug symbols.
macOS and Linux keep line tables. Package jobs use the release profile.

The Windows and macOS Test and Build jobs use sccache to reuse Rust compiler
outputs on warm runs. The cache is optional and pull requests use it in
read-only mode. The job logs include compiler cache statistics and disk usage.
Test and Build jobs on all three platforms disable incremental compilation.

The macOS evidence build uses the workspace SDK selection for Cargo and full
Xcode for Swift. It builds the Swift screenshot bundle with optimizations
disabled and runs the playback smoke check before recording native screenshots.
Launch Services starts the evidence app in the foreground so AppKit can
route keyboard events through its key window. In Timeline, Mixer, and
Instrument, the workflow waits for an editable workspace and the
rendered track label. It verifies that selection is empty, clicks the label,
and waits for the expected selection and navigation owner after the
click and each Right, Left, and Right Arrow press. AppKit receives a
key-down and key-up for each press. Each press must reach the shared
track header handler exactly once. The Mixer starts with its headers in view.

Native capture waits for the current fixture and scenario to reach the
workspace. Input checks wait for visible targets and the expected selection,
then verify input dispatch and the published edit. The native MIDI deletion
check opens a separate fixture and clicks the rendered notes to focus the piano
roll. It checks the exact selection and input owner, then sends Forward Delete
and Backspace through AppKit. Compare `midi-forward-delete-before.png` and
`midi-forward-delete-after.png` to see the two selected notes disappear while
the clip stays open. The Mixer overflow check
verifies that each stack uses an auto-hiding native overlay and that only
the hovered stack keeps requesting a scrollbar flash. The viewport handoffs run before the editing checklist.
The playback smoke check covers real devices. Screenshot workspaces use
the default mono input and skip device enumeration on each project open.

The evidence report identifies the build, smoke, capture, or screenshot
verification step that failed. The capture log gives the exact input or
state being checked. Missing screenshots and checklist receipts are listed
separately. If a capture fails with a visible window, the app tries to save
`native-workflow-failure.png`. The playback smoke check has a five-minute
deadline in the evidence job, and the screenshot app has a 15-minute
deadline. A failed smoke run still lets the screenshot app and both
handoffs run.
Native evidence uses the release Rust audio library. The test-profile library
crashed in CoreAudio device enumeration during local playback validation.
Both macOS packages use the same job SDK for Cargo. The Native Preview
packager selects full Xcode for Swift in its build script.
macOS Test has a 120-minute limit. Swift evidence has a 75-minute job limit, with
60 minutes for evidence collection so the job has time to upload partial
output after a timeout. To exercise the split locally, export fixtures with
`--export-egui-fixtures <directory>` and pass the same directory to the next
run with `--native-fixtures <directory>`. Use the same command as CI to
include project smoke, playback smoke, screenshot verification, and both
handoffs.

```sh
python3 tools/check_workflows.py --output-root /tmp/sounddesk-swift-ci \
  --native-fixtures /tmp/sounddesk-egui-fixtures
```

Use `--screenshots-only` for screenshot debugging when playback smoke is
outside the scope of the run.

| Check | Evidence |
| --- | --- |
| Workspace tests | Individual results for project and source handling, editing, MIDI, beats, transport, effects, instruments, settings, and audio processing. |
| CLI | Project validation, source collection, compound audio, deterministic exports, and error paths. |
| Multiband EQ box selection | Compare `eq-handle-toggled-off.png`, `eq-handle-marquee.png`, and `eq-handle-marquee-toggle.png` in both desktop apps. The plain box selects both handles. The Shift box encloses and deselects the first handle, retaining the second. |
| Audio input monitoring | Compare the `{timeline,mixer,instrument}-input-monitor-{before,after,off}.png` captures in both desktop apps. I sits beside R and has an active fill only when enabled. Confirm that turning off the last I button silences its input while the track stays selected. The evidence uses simulated selection and requires no microphone. |
| MIDI input monitoring | Compare the `{timeline,mixer,instrument}-midi-input-monitor-{on,off}.png` captures in both desktop apps. Check the accent on I with MIDI Monitor On and the neutral state with Off while the MIDI track remains selected. |
| egui titlebars | Compare `toolbar-custom-titlebar.png` with `toolbar-native-titlebar.png`. The custom row places the transport controls after the project title and divider. On Windows and Linux, native titlebar mode places the application menu before the divider and transport controls on the same row. |
| egui transport capsules | Compare the readouts and Timeline zoom in both titlebar captures and `toolbar-timeline-light.png` with the editor zoom in `timeline-midi-editor.png`. Fit and row-size controls remain outside the zoom capsule. |
| egui toolbar colors | In `toolbar-custom-titlebar.png`, `toolbar-timeline-light.png`, and `timeline-midi-editor.png`, compare the titlebar, side toolbars, and status bar with the Effects Lane or editor shell. The bars meet without dividers. The readout and zoom capsules and both ruler bands use the panel color. |
| egui Page Frame | Compare `page-frame-effects-lane.png` with `timeline-sources.png`, and `page-frame-midi-editor.png` with `timeline-midi-editor.png`. Check the default 8-point gaps and 10-point corners. Compare `page-frame-custom.png` for 16-point gaps and 20-point corners. The Appearance sliders use the same accent fill and rounded white thumbs as the editor zoom. |
| egui views and catalogs | Each catalog in Timeline, Instrument, and Mixer with the same audio, MIDI, beat, instrument, and effect fixture. Compare the toolbar in `timeline-sources.png`, `instrument-sources.png`, and `mixer-sources.png` for the joined group of three neutral icons after the signature and tempo, with the active view highlighted. |
| egui right toolbar | In `timeline-sources.png`, `instrument-sources.png`, `mixer-sources.png`, and `timeline-midi-editor.png`, check that the right toolbar reaches the status bar and the lower pane ends at the toolbar divider. Clip Settings and Track Mixer stay aligned across the views and dim where unavailable. |
| egui settings and editors | Each Settings page, all built-in themes, project settings, the MIDI editor, and the Beat Editor. The workflow changes views and theme on the same project. |
| Timeline drop space | Compare `timeline-drop-space.png` in egui and Native Preview. With the lower editor open and the tracks scrolled to the end, one track-height of drop space remains above Master. |
| Timeline background | Compare `timeline-background-{empty,tracks}-{top,bottom}.png` from Native Preview. The check exposes each document edge using AppKit bounds and checks the header shade and grid inside the exposed band. Compare the egui `timeline-drop-space-initial.png` and `timeline-drop-space.png` captures for grid alignment as the rows move. |
| Grouped track colors and Mixer alignment | Compare `timeline-group-gutter-before.png` and `mixer-aligned-headers.png` in both desktop apps. Match each Timeline stripe to its Mixer header. Check that an ancestor band adds one quarter of the regular header height. Compare the aligned names and routing controls across the Mixer, including the group children and Master. |
| Grouped Mixer on open | In Native Preview, reopen a saved group with overflowing source and Return banks. Check that both banks align with Master on open and after AppKit restores overlay scrollbars. Check that both banks scroll horizontally. Inspect `mixer-opened-gutters.png` for the visible ancestor band. |
| Native Mixer child drags | Compare `mixer-{group,beat}-child-{before,held}.png`. The header moves with the pointer below its ancestor band. The test checks that the band stays in the Mixer as the strip crosses the end of the band, then checks that a release in the original slot leaves the track and subtrack order intact. |
| Nested Mixer moves | Compare `mixer-nested-move-{before,into-group,out-one-level,above-mixer}.png` in both desktop apps. Check that the divider above a nested group header continues across the gutter on its child strip. Drag a strip onto the nested group header. Start the next two drags with vertical motion only. Release once in the parent gutter and once above the source bank. Check the saved parent after each move. |
| Swift Timeline gutter grouping | Wait for the workspace to publish the group edit and check the saved parent of both tracks before capture. After the last drag preview, clear the preview and wait for the ungroup edit. Each timeout reports the mounted fixture, applied scenario, workspace publication, saved parent match, and edit availability. |
| Empty nested Mixer groups | Compare `mixer-nested-move-{empty-group-before,into-empty-group,empty-group-after}.png` in both desktop apps. Drop a strip on the trailing part of an empty nested group's tinted header, above its title. Check that the group has its first child even when the track's position in the strip order stays the same. |
| Timeline track height | Compare `timeline-track-height-42.png` and `timeline-track-height-22.png` in egui, native macOS, and the optional iPad simulator run. The 22-point capture shows the compact track controls and clip titles. |
| Timeline arrangement blocks | Compare `timeline-arrangement-borders.png` in egui, native macOS, and the optional iPad simulator run. The shared fixture shows two Marker blocks, two Signature blocks, and the Tempo line. Check that Tempo is twice as tall as Markers and Signature. In the native captures, compare the block heights and inset handles with the loop selection above them. Compare the lane Add buttons before and during a Marker move in `timeline-arrangement-drag.png` in both desktop apps. |
| Timeline clip release | Compare `timeline-clip-move-preview.png` with `timeline-clip-move-committed.png`. The egui capture records the mouse-up frame. The macOS and iPad simulator workflows also hold the placement reply for `timeline-clip-move-pending.png`. The clip belongs at the destination in all three states. On iPad, compare `timeline-clip-move-before.png` with these captures to check that a drag from the clip body keeps the Timeline viewport in place. |
| Clip Options | `timeline-clip-options.png` shows the grouped audio clip controls and neutral channel toggles in egui, native macOS, and the optional iPad simulator run. The native captures also show the right-aligned Fade Mode pickers. |
| MIDI Options | `timeline-midi-editor.png` in egui, native macOS and the iPad simulator shows the General card with Root, Scale, Snap to scale and Velocity. The native menus align to the right. Scale and Snap to scale are dimmed while Root is Off. |
| MIDI piano-roll position | Compare `piano-viewport-reopened.png` and `piano-viewport-returned.png` with `piano-viewport-before.png` on desktop. On iPad, compare them with `timeline-midi-editor-panned.png`. The ruler and piano keys should align at the same scroll position and zoom after reopening and switching editors. |
| Timeline zoom and MIDI Options Velocity | In `timeline-midi-editor.png`, compare the Timeline zoom rails and the Velocity rail in MIDI Options with the editor zoom rails. The controls use a rounded thumb and an accent fill. The Velocity value field stays beside its slider. |
| iPad catalog drops | The simulator checks the catalog row hit test, drag direction, preview, cancellation and placement for effects, chords, audio sources and components. Compare `catalog-components-lift.png` with `catalog-components-drag.png` to see the floating entry switch to the unit ghost. The effect and chord drag captures show only the destination preview. |
| Instrument lanes | Compare `units/instrument-lanes/overview.png`, `layer.png`, `lfos-empty.png`, and `envelopes-empty.png` in both apps. Check the shared header, Add placement, Output strip, and empty lane borders. |
| macOS catalog clicks | The native workflow opens EQ by its label, selects the first effect, and closes EQ by its chevron. It checks the state immediately after each mouse release. Compare `catalog-click-before.png` with `catalog-click-after.png`. |
| macOS component drops | The native workflow gives the evidence window focus and dispatches AppKit mouse events from the Components catalog to a layer tab, two same-sized layer lanes, and the LFOs and Envelopes lanes. It checks the preview owner before release, captures the unit ghost for all three lane types, and checks that release installs one unit in the matching lane. An LFO drag over a regular layer shows no ghost and leaves the layer untouched. Compare `instrument-layer-component-ghost.png`, `instrument-lfos-component-ghost.png`, and `instrument-envelopes-component-ghost.png` with the effect drag captures. |
| Native Timeline group gutters | Compare the `before`, `hold`, `outside`, `enter`, and `leave` captures named `timeline-group-gutter-*.png` on macOS and in the iPad simulator. The `hold` case floats a child over its current 22-point row and keeps the group gutter in place. Both apps verify that preview leaves project membership intact. |
| MIDI Velocity lane | `timeline-midi-editor.png` shows five velocity values and the Velocity lane reaching the panel edge. Compare `timeline-midi-horizontal-scrollbar-hover.png` in both desktop apps to see the horizontal scrollbar overlay the bottom edge of Velocity without shifting the piano roll or lane. In egui, `timeline-midi-scrollbar-hover.png` shows the vertical scrollbar at the right edge on hover. |
| iPad lower editor scrollbars | Compare `timeline-midi-editor-panned.png` with `piano-viewport-reopened.png` to see the slim scrollbar at the bottom edge of Velocity after a pan and hidden at rest. `beat-viewport-before.png` shows the same thumb below the Beat grid. |
| iPad Timeline and MIDI touch gestures | Compare the default views with the `selecting`, `pinched`, and `panned` captures for each pane. The simulator drives the gesture callbacks and checks box selection, time zoom at the pinch point, pan, and touch bounds that exclude the ruler. Verify physical touch delivery separately. |
| Mixer resize | Default and resized output sections in egui, Native Preview, and the optional iPad simulator run. |
| Mixer stack overflow | Compare `mixer-stack-overflow-idle.png` and `mixer-stack-overflow-scrolled.png` in both apps. The long stacks scroll independently of the headers and output controls. The native workflow reapplies the legacy scrollbar style and checks that both stacks return to overlays. Compare its `mixer-stack-overflow-effects-hover.png` and `mixer-stack-overflow-sends-hover.png` with the idle capture. egui captures the hovered Effects scrollbar. |
| egui accent controls | Compare `accent-lime-tracks.png` and `accent-red-tracks.png` for the Timeline headers, knobs and zoom rails. Use the matching `accent-*-mixer.png` captures to check the track header tint, neutral glyphs on enabled power buttons and the gain fader fill. |
| Tempo line | Compare `timeline-arrangement-borders.png` with `timeline-tempo-point.png`, `timeline-tempo-preview.png`, and `timeline-tempo-inserted.png` in both apps. Check the ramp, the point highlight, the preview on the line, and the inserted point at the active BPM. Compare `timeline-tempo-removed.png` after double-clicking that point again and `timeline-tempo-copy.png` after Option-dragging vertically to add a distinct BPM at the original frame. Compare `timeline-tempo-merged.png` after dragging one of those points to the other point's BPM. Compare `timeline-arrangement-navigation.png` after panning and zooming over the pinned lanes. |
| Coincident Tempo points | In `timeline-tempo-copy.png`, check that both BPM labels are visible at the shared frame. The native capture checks one haptic request on contact, one on returning after leaving, and no extra request on release. |
| Pending Tempo edits | Compare `timeline-tempo-preparation-before.png` and `timeline-tempo-update-pending.png` in egui. The Sampler fixture holds the audio preparation result while the candidate curve is visible. In Swift, compare `timeline-tempo-update-pending.png` with the preceding `timeline-tempo-merged.png`. The insertion, removal, copy, merge, and BPM update scenarios hold the timing reply and require the same visible points through publication. |
| Clips on multiple tracks | Compare `timeline-track-selection-before.png` with `timeline-track-selection-same-header.png`. The selected clip stays highlighted after clicking its track header. Compare `timeline-track-selection-multi-clip.png` with `timeline-track-selection-selected-member-header.png`. Both clips and their tracks stay selected after clicking a selected header. |
| Clip selection on track switches | In both apps, compare `timeline-track-selection-clip-before-subtrack.png` with `timeline-track-selection-subtrack-header.png`, and `timeline-track-selection-clip-before-master.png` with `timeline-track-selection-master-lane.png`. The selected clip loses its highlight when the new row is selected. The keyboard workflows also verify clip deselection in Timeline, Mixer, and Instrument. |
| Timeline selection colors | In both desktop apps, compare `timeline-track-selection-track-header.png` with `timeline-track-selection-master-header.png`. The selected Master header and lane use the same fills as the selected track header and lane. |
| Master Effects Lane selection | In Swift, compare `effects-lane-master-selected.png` and `effects-lane-selection-cleared.png`. The workflow clicks the Master header, then an empty Timeline lane. Check that clearing the selection hides the Master name, effect, and input meter and disables Add Effect. |
| Effects Lane input meter | Compare `effects-lane-before.png`, `effects-lane-added.png`, and `effects-lane-deleted.png` in both desktop apps. The leading stereo rails appear with an installed effect and disappear when the chain is empty. |
| Mixer Effects Stack | Installed effect rows and their placement between routing and Sends in egui, Native Preview, and the optional iPad simulator run. The native reorder check shows both effect rows in a compact window with the Effects Lane open before starting the drag. |
| Fixed effect strips | Compare `units/effect-harmonic-lift/default.png` and `units/effect-multiband-compressor/nine-bands.png` in egui and Native Preview. The iPad simulator captures `daw.harmonic-lift.png` and `multiband-compressor-nine-bands.png`. Check that the controls stay within their strips and all eight crossover knobs fit in three Split strips. |
| Editing workflows | Clip placement and edges, pattern creation, track and Beat subtrack edits, instrument editing, and Effects Lane editing. See the coverage below. |
| Built-in units | Every built-in effect and instrument component, using the same project fixtures in egui and Native Preview. The report links screenshots by unit and state, and `unit-states.json` records the settings used for each shot. |
| Native Preview on macOS | Project and playback smoke checks, native windows showing each catalog in Timeline, Instrument, and Mixer, and effect-control screenshots in each built-in theme. |
| Platform checks | Native Audio Unit registration on macOS, GTK window screenshots on Linux, and owned plug-in hosting fixtures in CI. |

The egui workflow screenshots render offscreen at the detected display scale,
with a 1× fallback for headless runs. On macOS they use the desktop host's
menu configuration, with the system menu outside the captured window.
Native Preview window captures use the window's backing scale, and its
control samples use the main screen's scale.
On Linux, the GTK smoke test captures the rendered Native and Custom windows at
the Xvfb display scale. When `DAW_GTK_SMOKE_SCREENSHOTS` names an output
directory, the smoke test fails if either PNG cannot be captured or written.
The unit fixtures capture defaults, bypass and collapse where available,
mode and switch changes, representative control values, and open modulation
panels. They include additional bands or controls, loaded and reversed samples,
and representative sidechain mappings. The report checks for every planned PNG
from both apps on macOS. Windows and Linux run the same egui fixtures.
These unit captures show saved editor states. Live signal behavior is covered
by separate playback and DSP checks. Continuous settings and combinations use
representative values.
Physical audio and MIDI devices, external plug-in editors, model downloads,
and update installation require separate verification.

## Editing workflows

The platform suite runs the egui input tests and the macOS project and playback
smoke checks. The screenshot run requires the same 16 editing items from egui
and SwiftUI on macOS. The report shows each app's result per item. A missing
or duplicate result fails the run.

| Workflow | egui | Native macOS |
| --- | --- | --- |
| Place audio and move, trim, and stretch clips | Pointer tests cover source drops, file drops, overlap, trim, and stretch. They check the preview, release, and cancellation. | Playback smoke checks Finder and project source placement, clip move, and trim and stretch against their previews. The native screenshot test checks that dragging an arranged audio clip keeps Timeline active. |
| Create MIDI and Beat clips | Empty lane and Beat creation tests check the new pattern and its selection. | Timeline creates both clip types through the workspace action. Playback smoke checks the resulting patterns and placement. |
| Add, rename, reorder, group, ungroup, and delete tracks | Input tests cover track commands and direct Mixer strip reordering. They also verify that dragging selected strips into and out of a group preserves their order. | The workspace scenario verifies each edit in Timeline, Mixer, and Instrument, including a Mixer header drag. It records `<view>-tracks-grouped.png` for each view. |
| Edit instrument layers, components, and Beat subtracks | Input tests cover layer and component editing, Macro names, and Beat subtrack creation, rename, reorder, and deletion. | Playback smoke checks layer add, reorder and delete, grouping layers for a move, and renaming a Macro. Workspace scenarios cover adding, renaming, reordering and deleting Beat subtracks, with separate focus checks in Timeline and the Beat Editor. |
| Add, reorder, and delete Effects Lane units | The screenshot scenario drives catalog and installed effect drags, then deletes the selection through the keyboard. The input tests also choose Remove on selected and unselected effects and check Undo. | The screenshot scenario invokes add and reorder, clicks two rendered effect headers, and sends Forward Delete through AppKit. It verifies that both effects leave the chain. |

Both desktop apps record `effects-lane-before.png`, `effects-lane-added.png`,
`effects-lane-reordered.png`, `effects-lane-selected.png`, and
`effects-lane-deleted.png`. Compare the selected units in both apps for the
two-point inset accent stroke and seven-point corners. Native scenarios
call the view actions directly except where they explicitly exercise a pointer
or a focused field. Track grouping applies to project tracks. Beat subtracks
stay inside their parent, and instrument layers can be selected and moved together.

The macOS workflow also Shift-clicks two units in each provider lane. It sends
Backspace in LFOs and Forward Delete in Envelopes, then checks that both selected
providers leave their lane. The `lfos-delete-before.png`, `lfos-delete-after.png`,
`envelopes-delete-before.png`, and `envelopes-delete-after.png` screenshots record
both selections and the result.

Both apps press and drag the second Mixer strip before the first. The check
verifies that the saved order stays fixed while the pointer is held and after
Escape. It repeats the drag and verifies the new order after release. See
`mixer-track-drag-before.png`, `mixer-track-drag-preview.png`, and
`mixer-track-drag-after.png`.

Both desktop apps also drag the second effect before the first in the Mixer
stack. They check cancellation and confirm the new order after release.
The native fixture uses the runner's compact window size, leaves the Effects
Lane closed during the drag, and waits for both endpoints to become visible
before sending pointer events.
`mixer-effect-drag-after.png` shows the updated stack and Effects Lane.
The two earlier images record the original stack and the active preview.

## iPad editor

The simulator runs the toolbar Save action after changing master gain and
checks the saved gain in the open project's manifest. The
`toolbar-save.png` capture shows the toolbar after saving.

Check `export-settings.png` for the fitted Export Audio sheet, the full
Channels row, and the Cancel and Export buttons.

Compare `timeline.png` and `timeline-landscape.png` for the File menu
ellipsis and the wide project button group with New, Open, Save, a divider
and the More File actions ellipsis. Undo and Redo appear beside both
presentations.

On an [iPad development host](ipad.md), run `python3 tools/check_workflows.py --screenshots-only --ipad`. The check creates a disposable iPad (A16) simulator and collects a copy of the four-track demo with the desktop CLI. It checks live playback, a master gain edit, undo and redo, Save As and WAV export. It compares the WAV with the CLI export and records Timeline, Project Settings, App Settings, Mixer, Instrument and the export picker under `screenshots/ipad`. Check `project-settings.png` for its title and visible Cancel and Apply buttons. Check `app-settings.png` and the Audio, MIDI and Recording captures for the title of each settings tab. The Timeline captures include a portrait screenshot (`timeline.png`) and the live editor rendered at landscape dimensions (`timeline-landscape.png`). Check both captures for the Undo and Redo group at the top right, view and panel controls together at the bottom left and zoom at the bottom right. Check `history-undone.png` and `history-redone.png` for the available history buttons. Check the Drive, Multiband EQ and Harmonic Lift captures for single-line dropdown labels and `mixer.png` for compact gain and pan fields. Compare `mixer.png` and `mixer-inputs.png` for the full-width input row above the output destination and disabled None on Master. The wide capture tests layout without requiring device rotation. The simulator is deleted afterwards. Check touch input, external Files providers and device audio separately.
