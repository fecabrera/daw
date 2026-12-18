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

## Platform runs

The platform workflow runs after branch pushes and on pull requests to main. Each
platform job reuses its existing test results, runs the evidence scenarios,
and uploads the report and screenshots as a workflow artifact. GitHub Actions
retains the artifacts for 14 days.

The platform Test jobs use the Cargo test profile for Clippy, workspace tests,
and their CLI, plug-in, and GTK binaries. Windows skips Rust debug symbols.
macOS and Linux keep line tables. Package jobs use the release profile.

The macOS evidence build uses the workspace SDK selection for Cargo and full
Xcode for Swift. It builds the Swift screenshot bundle with optimizations
disabled and runs the playback smoke check before recording native screenshots.
Native evidence uses the release Rust audio library. The test-profile library
crashed in CoreAudio device enumeration during local playback validation.
The macOS test job has a 120-minute limit to allow for cold builds and captures
of both apps.

| Check | Evidence |
| --- | --- |
| Workspace tests | Individual results for project and source handling, editing, MIDI, beats, transport, effects, instruments, settings, and audio processing. |
| CLI | Project validation, source collection, compound audio, deterministic exports, and error paths. |
| egui views and catalogs | Each catalog in Timeline, Instrument, and Mixer with the same audio, MIDI, beat, instrument, and effect fixture. |
| egui settings and editors | Each Settings page, all built-in themes, project settings, the MIDI editor, and the Beat Editor. The workflow changes views and theme on the same project. |
| MIDI Velocity lane | Captures five velocity values, including notes that start together, in egui, Native Preview, and the optional iPad simulator run. All three use `timeline-midi-editor.png`. |
| Mixer resize | Default and resized output sections in egui, Native Preview, and the optional iPad simulator run. |
| Mixer Effects Stack | Installed effect rows and their placement between routing and Sends in egui, Native Preview, and the optional iPad simulator run. |
| Built-in units | Every built-in effect and instrument component, using the same project fixtures in egui and Native Preview. The report links screenshots by unit and state, and `unit-states.json` records the settings used for each shot. |
| Native Preview on macOS | Project and playback smoke checks, native windows showing each catalog in Timeline, Instrument, and Mixer, and effect-control screenshots in each built-in theme. |
| Platform checks | Native Audio Unit registration on macOS, GTK window screenshots on Linux, and owned plug-in hosting fixtures in CI. |

The egui workflow screenshots render offscreen at the detected display scale,
with a 1× fallback for headless runs. Native Preview window captures use the
window's backing scale, and its control samples use the main screen's scale.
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

## iPad editor

On an [iPad development host](ipad.md), run `python3 tools/check_workflows.py --screenshots-only --ipad`. The check creates a disposable iPad (A16) simulator and collects a copy of the four-track demo with the desktop CLI. It checks live playback, a master gain edit, undo and redo, Save As and WAV export. It compares the WAV with the CLI export and records Timeline, Project Settings, App Settings, Mixer, Instrument and the export picker under `screenshots/ipad`. Check `project-settings.png` for its title and visible Cancel and Apply buttons. Check `app-settings.png` and the Audio, MIDI and Recording captures for the title of each settings tab. The Timeline captures include a portrait screenshot (`timeline.png`) and the live editor rendered at landscape dimensions (`timeline-landscape.png`). Check both captures for the divider between App Settings and Project Settings and the Undo and Redo group at the top right, view and panel controls together at the bottom left and zoom at the bottom right. Check `history-undone.png` and `history-redone.png` for the available history buttons. Check the Drive, Multiband EQ and Harmonic Lift captures for single-line dropdown labels and `mixer.png` for compact gain and pan fields. Compare `mixer.png` and `mixer-inputs.png` for the full-width input row above the output destination and disabled None on Master. The wide capture tests layout without requiring device rotation. The simulator is deleted afterwards. Check touch input, external Files providers and device audio separately.
