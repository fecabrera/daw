# Linux GTK window host

## Scope

The normal `daw-desktop` executable runs the shared `DawUi` in a GTK
`ApplicationWindow` and `GLArea` through `egui_glow` on Linux. GTK 4.8 or newer
and desktop OpenGL 3.3 are required. The macOS and Windows entry points retain
eframe and their existing adapters. The headless CLI has no GTK dependency.
The `gtk_titlebar` example and empty `gtk-titlebar` feature remain compatibility
aliases for the former trial commands; neither is required for normal startup.
The example includes both `app_icon` and `gtk_host` from the desktop sources, so
GTK startup and embedded icon registration share the normal launcher implementation.

### Titlebar modes

`GtkWindowControls` supplies actual widgets at both ends of an overlay and
follows GTK's decoration layout. Custom mode reserves their measured widths and
height in the shared header. Empty control groups reserve no width, including
their CSS padding, so the menu, title, and transport toolbar uses the same left margin as
the Windows custom header. CSS scoped to these controls gives the buttons
24-pixel targets with 7 pixels of vertical padding around each group in GTK
logical pixels. The buttons use the current DAW palette for their icons,
hover fills, and pressed fills. GTK retains the button actions, icons,
accessibility, and decoration layout. Custom mode keeps an empty titlebar
widget for GTK's client frame and resize edges.
Native mode clears the custom titlebar with `set_titlebar(None)` so GTK or the
window manager supplies its regular titlebar, above the ordinary DAW menu and separate
transport toolbar. No explicit `GtkHeaderBar` is installed. The UI exposes the Linux titlebar selector only
after this host registers its capability. Fresh Linux settings default to Custom; saved mode choices are retained.

The host applies DAW theme changes to GTK on the main thread outside snapshots.
On GTK 4.20 and later, it sets `gtk-interface-color-scheme` by looking up the
property at runtime. GTK 4.8 through 4.18 use
`gtk-application-prefer-dark-theme`.

The internal GTK capability query compiles only on Windows/Linux, matching its
shared toolbar callers. macOS excludes the helper so strict all-target Clippy
does not report an unused function; warning checks remain enabled.

### Rendering and window lifecycle

GTK objects, GL contexts and painter lifetime stay on the main thread. The
painter is destroyed with a current GLArea context before unloading its GL
library. Worker repaint callbacks publish an atomic deadline; a main-thread
16 ms timer queues rendering when due. Existing audio and project workers remain
shared. GTK input mapping covers pointer buttons/motion, modifiers, keys,
committed IM text, scroll, clipboard text and local file hover/drop. The keyboard
controller forwards key presses and releases before it manually filters them
through the IM context. This preserves printable shortcuts such as Space while
still receiving committed text; no state borrow spans synchronous IM callbacks.

### Settings and native pickers

Application Settings uses a decorated GTK transient window with its own
GLArea, input buffer, painter, texture cache and repaint deadline. It renders
the shared Settings session and forwards clipboard and input method events.
The main window retains file drops, project shortcuts and preference writes.
Reattach the transient after the main-window titlebar recreates its surface.
Release the Settings painter with its own context current. Use a parented
GTK chooser for the Settings model and plugin-folder requests.

### Keyboard and pointer input

GTK BackSpace maps to egui Backspace. Surface scroll units remain points, scaled
by UI zoom; discrete wheel units remain lines. GTK touchpad pinch scale changes
produce egui zoom events; direct touches use egui multitouch zoom instead.

### Touch and window gestures

Direct touchscreen sequences run through a capture controller before GTK click
emulation. Stable sequence IDs feed egui touch events; only the first contact
also supplies pointer presses, movement and release. Remaining contacts do not
create extra clicks. Surface coordinates map into GLArea coordinates and UI zoom.
Cancellation and focus loss cancel active contacts. The primary cancellation
sends Escape to cancel shared editing gestures and releases outside the UI to
clear the held pointer without activating a button. Unused custom-header touches
continue to GTK's native window-drag gesture. Title/unused
header gestures use shared hit-testing for native dragging and double-click
maximize. Root close requests enter the existing unsaved-project guard before
GTK closes. The host saves preferences after the guard accepts the request.
It closes the window from a high-priority idle callback after GTK finishes
its snapshot, so the GLArea stays realized while GTK uses it.

### Titlebar surface recreation

Titlebar switching is deferred until after the current snapshot. The host hides
and unrealizes the window before changing its titlebar, then presents it again,
retaining the session and maximized state. Only one titlebar switch may be queued.
It runs at GLib high-idle priority before the next GTK redraw, so continuous
repaints cannot starve it. Destruction cancels deferred presentation and repaint
polling; a hidden window is not presented by a pending switch.
See [GLib idle source priorities](https://docs.gtk.org/glib/const.PRIORITY_HIGH_IDLE.html).
Managed texture images are cached on
the CPU, including partial updates, and uploaded to each replacement GL painter.
Freed images leave the cache.

## Preferences and packaging

Preferences are written as a JSON document with `settings` and `window` fields
to `daw/settings.json` under GLib's user configuration directory. Loading first
uses that document. If absent, it reads `daw/app.ron` under the XDG data directory,
imports the `daw.settings` JSON value and compatible saved window geometry, and
leaves all original keys/files unchanged. The former GTK trial JSON is a fallback
when no established application preferences are available. The common settings
parser retains existing legacy audio-quality migration. Size, maximized state
and fullscreen state persist; position remains controlled by the compositor.
Writes use temporary-file replacement, at most once per second during ordinary
rendering, with a forced save on an accepted close. Smoke tests bypass preference
loading and saving. Tests use isolated temporary files for all migration cases.

Linux packaging builds the GTK binary without feature flags and includes
`LINUX-REQUIREMENTS.txt`. GTK C libraries remain system dependencies; no GTK C
binaries are bundled. Rust dependency notices use the existing desktop notice
collection. Linux CI installs GTK development headers and runs the real launcher
under Xvfb for Custom/Native surface-switch checks, plus the headless font-license
command. Neither the CLI nor other platforms requires Linux GTK headers.

## Validation

```sh
cargo run -p daw-desktop
cargo run -p daw-desktop -- --smoke-test
cargo clippy -p daw-desktop --all-targets --locked --offline -- -D warnings
cargo test -p daw-ui titlebar::tests --locked --offline
```

The smoke test renders the DAW with continuous repaint requests, switches
Custom → Native → Custom, changes the DAW theme from Dark to Light, checks
GTK custom-titlebar presence, control visibility and caption foregrounds,
and verifies surface recreation. It saves `work/gtk-titlebar/native.png` and
`work/gtk-titlebar/custom.png`, closes Settings, and requests a normal main
window close through the DAW's close guard.
Each transition has a ten-second deadline and must finish with a recreated
renderer before the next step. Failure reports the requested mode, titlebar,
control visibility, pending switch and renderer generation. It does not load or
save preferences, open a user project, initialize MIDI devices or access recovery
storage. Headless CI disables GTK accessibility bus discovery with `GTK_A11Y=none`.
Render failure returns a failing process exit code. The screenshot is an ignored
scratch output.

The host does not establish parity for accessibility of the egui content,
full IM preedit/composition, image clipboard, or additional viewports. GTK owns
accessibility of its window controls. Physical key mapping and held-key behavior
need native verification. Native button clicks, dragging, resize edges, fractional
scaling, unsaved-close interaction, file drops, dialogs and audio device playback
remain native checks on Wayland and X11.
See the [validation record](../validation/README.md) for executed checks.
