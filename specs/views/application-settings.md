# Application Settings

## Navigation and layout

The shared Settings surface has a left sidebar and a right content panel. List
Appearance, Playback, Time stretch, MIDI, Recording, Stem Separation and
Plugins in that order. Highlight the active group with the shared catalog selection
style using the same accent fill and foreground as Close.
Show only that group's controls and advice in the content panel.
Use the theme's text color for page headings and for the Playback and Plugins
subheadings.

Appearance is initially active. Remember navigation in transient application UI
state across dialog reopening and project changes during the same app session.
Do not serialize navigation in AppSettings or projects, mark a project modified,
or add an Undo entry when the active group changes.

Keep existing controls, defaults, preference persistence, native-device actions,
model validation and busy/error guards. A page change must not invoke a hidden
control or change a preference. Changes to actual preferences still apply and
persist through the established app settings path.

Use the same shared catalog body as Instrument’s Components panel
for sidebar padding and row spacing.

Keep the sidebar and Close action visible. Add an edge-to-edge divider above the
footer. The divider between the sidebar and settings runs from below the title
bar to that footer divider, through the content padding. Bound dialog dimensions
to the viewport and scroll the active content panel when required. Retain independent
scroll state per group. Reuse shared field alignment, typography, dropdowns,
buttons and the canonical tooltip presentation. The shared dialog's optional
width override must leave other dialogs' defaults unchanged.

## Appearance layout

In egui, show Accent color, Theme, Themes folder, Page Frame, Frame width,
and Page corners in that order. Where Titlebar is available, put it last
after a separator below Page corners. Disable
the frame width and corner controls in both apps while Page Frame is off.
Keep their saved values.

## Stem Separation

In egui, align Choose and Clear at the right edge of each model row, in
that order. Keep Clear disabled when the model has no selected file.
Truncate long file names before the buttons.

## Playback defaults

Show Audio quality defaults inline in Playback, below a separator after the
device and seek cache controls. Use the shared field alignment. Apply saves
validated defaults for new projects. Cancel or closing Settings discards the
draft. Escape dismisses an open popup first, then discards an unsaved quality
draft when Playback is active. With no active draft it closes Settings.

## Native window and footer

Desktop Settings uses a single native window with regular platform chrome
and a standard close button. macOS WGPU and Windows Glow use a deferred eframe
viewport. Linux uses a GTK transient window. Keep native hosting independent
of the main-window Titlebar preference. Retain the embedded Settings dialog
for hostless use and when the child window fails to start or present.
Retain the session, active group, scroll positions and picker draft on fallback.

Reserve a fixed bottom panel in the native client. Give the Close row the
shared horizontal and vertical padding. Draw its full-width divider at the
top of the footer. Size the sidebar and scrollable page from the remaining
client height so they meet the divider and keep the footer visible as the
window resizes.

Use the same footer in project prompts and reports. Fit the native client
around the content and footer. Keep dialog actions below the divider during
progress and on validation errors. Align Deny at the left and Accept at the
right. Place Cancel immediately to the left of Accept when both are present.
Show only the actions the dialog offers. Use the
[shared accent fill and text color](#accent-color) for Accept, including Close
on an acknowledgement dialog.
Cancel and Deny use neutral buttons. Use the right edge for a progress dialog
that only offers Cancel. Place Open last saved in the secondary position in
the recovery footer.

## Modality and picker ownership

Treat the active native dialog as modal to the main window. The desktop
host keeps the dialog above the owner and blocks owner input at normal
workspace opacity. If another dialog takes over, transfer ownership to the
active dialog. Native pickers retain their own modality. If the desktop host
falls back to an embedded dialog, keep workspace widgets disabled and limit
input to the modal layer.

The compositor moves presented eframe dialogs using their existing frame.
Movement alone does not request a redraw. Resize, scale changes, and content
updates still repaint.

Keep one Settings session and block main-window editing through child
retirement. Repeated Settings requests focus the current session. Native
close and footer Close retire the session through the same state transition.
Keep the Audio quality draft in the Settings session. Errors and model
validation use separate shared native dialogs and take focus when needed.
Return to the same Settings session after dismissal. Queue root close while a Settings picker holds its native
parent, then apply the normal project close guard after the picker resolves.
Discard results from a retired Settings session.

Attach native file and folder choosers to the active Settings window. Use
`FileChooserNative` on GTK and async RFD on eframe. If the eframe Settings
owner is unavailable after a bounded attempt, suspend Settings and use
the verified root window as the chooser owner. Resume the same Settings
session after the chooser returns. Keep the existing validation and commit
paths for received file and directory choices.

Write eframe autosave geometry from the main viewport, including on a
Settings redraw. A watched child reports graphics failure or successful
presentation to root. Contain child surface failures without stopping the
main renderer. The host checks that the child presents within the startup
deadline and uses the embedded surface if it does not.

## Validation

Validate actual group clicks, exclusive page content, preference isolation,
device selection and MIDI-note split interaction, theme/accent behavior, smaller
windows and persistent Close/sidebar visibility. Separate native observations
from headless geometry/interaction checks.

## MIDI and Recording

Keep Split MIDI notes, MIDI input, MIDI channel and input status on MIDI.
Show the count-in duration and enable toggle, Recording offset, Panic, and
retained MIDI take retry on Recording. Keep both pages on the existing MIDI
preference and recording action paths.

The SwiftUI macOS preview uses native Settings tabs and grouped forms for
MIDI and Recording. Store the MIDI note split choice, input identity,
optional channel, count-in duration and enabled state, and recording
offset as application preferences. The native split command uses the saved
choice. The toolbar and the Recording tab share the count-in toggle.
Use the shared MIDI broker, recording worker, and playback bridge for
monitoring, capture and Panic. In the native Recording tab, expose retry
when publication is retained and recovery when interrupted projects exist.
Block changes to the selected input and channel while a take is active.
The native Playback tab applies seek mode and cache profile through the
transport worker. Time Stretch sets the engine for new projects. Open
Memory Details from View to read the current cache policy and estimates
from the session, history, and active output without editing the project.

## Accent color

Show nine circular swatches in a single row to the right of the Accent
color label. Order them Lime, Red, Deep Orange, Amber, Green, Indigo,
Deep Purple, Pink, and Blue Grey. Reduce their spacing and diameter together
when the content narrows. Give the selected swatch a contrasting ring.
Each swatch has a tooltip, an accessible name and selection state, and
supports keyboard activation.

Apply the chosen shade immediately as the main accent for all themed controls.
Use SoundDesk Lime (`#C3E157`) for new settings and retain the Material 400 shades
for the other swatches. Continue to load saved accents, including the legacy
Material Lime under its existing preference value. When the saved accent is
outside the current palette, show its name on label hover and leave the swatches
unselected until the user picks one.

Use the full accent color as the fill for selected Instrument tabs, selected
catalog rows, and dialog Accept buttons. Use white
text and icons for Red, Deep Orange, Pink, Green, and Blue Grey in all themes.
Use charcoal (`#282B2F`) on SoundDesk Lime in dark
themes and black in light themes. For the other accents, use the foreground
with the higher contrast ratio against the fill. Use black if black and white
have equal ratios.

## JSON themes

Load embedded Dark, Light, Silver, Midnight and Graphite templates and discover user overrides from
the absolute per-user directory supplied by the desktop host. Scan at startup
and when the user activates the refresh-cw icon beside the Theme dropdown. Read files on a worker and publish
one catalog on the UI thread. A reload applies edits to the requested theme
without changing the project, audio configuration, or Undo history.

Version 1 accepts a UTF-8 JSON object with optional UTF-8 byte order mark.
Require `version` (integer 1), `id`, `name`, `base` and `colors`. Custom IDs
begin with `user.` and use a 1–48 character lowercase ASCII slug with letters,
digits and hyphens. Start and end the slug with a letter or digit. Trim names
and require 1–48 characters without control characters. A custom theme can
inherit any original stock theme by its ID in `base`. A stock override uses
the matching stock ID and name. Dark and Light use their matching base. Silver
uses `light`. Midnight and Graphite use `dark`. Treat the legacy ID `user.midnight` as
the stock ID `midnight` in theme files and migrate that saved selection to
the built-in choice.

Silver uses the stock ID `silver` in theme files and saved preferences. Use
`#ECECEC` for panels, `#E5E5E5` for the workspace and idle buttons, and
`#D8D8D8` for input surfaces, borders and dividers.
When the saved stock theme is unknown, use Dark and load the other preferences.

Graphite uses the stock ID `graphite` and the Dark widget style. Its panels
use `#323232`, its workspace uses `#292829`, and its dividers use `#434343`.
Primary text uses `#E7E7E7`. Hovered controls and menu items use `#F5F5F5`.

The `colors` object accepts any subset of `background`, `panel`, `input`,
`border`, `divider`, `text`, `hover_text`, `time_unit`, `secondary`, `grid`,
`grid_subdivision`, `button_background`, `piano_white_key`,
`piano_white_key_pressed`, `piano_black_key`, `piano_black_key_pressed`,
and `piano_key_label`. Values
use opaque `#RRGGBB` sRGB colors. Reject unknown or
duplicate keys, nulls, invalid types and unsupported versions. Compare the
resolved foregrounds to background, panel and input. Require 4.5:1 contrast
for primary and custom hover text and 3:1 for secondary text. Keep accent, clip and track colors,
semantic colors, fonts and control geometry in their existing owners.

Use `button_background` for the idle fill of standard framed buttons, joined
toggles and transport buttons. Each stock JSON defines its own value. Omitted
values inherit that role through the normal palette overlays. Hover and
active states, borders, unit headers and unit shells use their own colors.

Set `hover_text` to override the foreground on hovered controls and menu items.
When the role is absent from the resolved palette, each control uses its
standard hover foreground.

Use the piano key roles for the idle and pressed key fills in the active
scale and the octave labels in the MIDI editor. Silver inherits the Light
key fills. Midnight and Graphite use the Dark key fills by default. Light and
Silver use `#3B3B3B` for octave labels. Dark, Midnight and Graphite use
`#252525`.

Apply a unique valid Dark, Light, Midnight or Graphite override over its embedded palette. Resolve
Silver by applying the embedded Silver colors over effective Light, then applying
a unique valid Silver override. If inherited Silver has insufficient contrast and
no valid Silver override fixes it, use original stock Silver and report the issue.
Custom themes inherit original stock palettes. Keep the stock defaults and
theme preference. Persist an optional custom ID separately from the stock
fallback. Retain an unavailable custom ID so repair restores it on reload.

Scan at most 512 direct entries. Accept regular files with an ASCII
case-insensitive JSON extension. Skip directories and symlinks. Reject files
larger than 32 KiB. A missing folder is empty. A folder-wide scan error keeps
the previous catalog, while a bad file is reported and excluded. Reject all
valid files with the same ID and show their paths. Sort stock entries first,
then custom entries by case-insensitive name and ID.

Join the Theme dropdown and the Refresh themes icon in a shared input group.
Show the directory below the Theme dropdown with a Themes folder label on the left.
Place the square-text path-copy icon and folder-open icon at the row's right edge.
In Native Preview, keep the label, path, and actions on one line. Truncate
the middle of the path when space runs short. Use the Fit Arrangement button
style for the two folder actions.
Use the standard toolbar icon size for all three theme actions. Create
the directory if needed before opening it in the desktop
file manager. Show the current fallback and file diagnostics in Appearance.
Apply the resolved palette to egui style, shared painting and native window
appearance. Mark the macOS Metal surface as sRGB so the display converts the
accent and track colors in the same color space as SwiftUI. Keep Dark and
Silver Mixer header text white. Use Light palette text
for Light Mixer headers. Standalone plugin editors retain their appearance API.

Native Preview uses the same catalog, validation, templates, and macOS Themes
folder. Keep its stock fallback and custom ID in app preferences. Import
validates a selected JSON file before installing a copy and selecting it.
Reject conflicts without replacing an existing file. Edit Theme File opens
the installed JSON in its associated app. For a stock theme without an override,
create its template before opening it. Refresh reloads the current selection.
Apply palette roles to native app surfaces, grids, readouts, piano keys, and
app-drawn controls. Scope text colors to text and control labels so system
materials and capsule fills use their native styles. Use macOS styling for
the system Settings tabs and controls.

## Plugins

Keep discovery configuration in this page. Show the resolved standard folders,
saved additional folders with their VST3/CLAP type, and scan status/failures.
Default folders remain included. Additional paths are machine preferences, never
project data. Share them with CLI discovery. Provide Scan folders, Rescan all,
Retry failed and Cancel scan. Run traversal and isolated scan supervision on a
worker; a scan or settings page change must not edit a project or stop playback.

Plugin selection belongs in the existing catalogs. Both Effects and Instrument
components have VST3 and CLAP folders below a divider. Show effects and
instruments in their respective catalogs and preserve their identities on
refresh. Use the shared catalog styling and keyboard navigation. Double-click
or press Enter to add the selected external unit.
