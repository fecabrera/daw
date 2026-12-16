# Workflow validation

Run the workflow suite after every change on a supported desktop platform.
Install the repository's build prerequisites before running the command.
On Linux the GTK check uses Xvfb, xauth, and `dbus-run-session`. On macOS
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

The platform workflow runs after branch pushes and on pull requests to main. Each
platform job reuses its existing test results, runs the evidence scenarios,
and uploads the report and screenshots as a workflow artifact. GitHub Actions
retains the artifacts for 14 days.

| Check | Evidence |
| --- | --- |
| Workspace tests | Individual results for project and source handling, editing, MIDI, beats, transport, effects, instruments, settings, and audio processing. |
| CLI | Project validation, source collection, compound audio, deterministic exports, and error paths. |
| egui views and catalogs | Each catalog in Timeline, Instrument, and Mixer with the same audio, MIDI, beat, instrument, and effect fixture. |
| egui settings and editors | Each Settings page, all built-in themes, project settings, the MIDI editor, and the Beat Editor. The workflow changes views and theme on the same project. |
| Native Preview on macOS | Project and playback smoke checks, native windows showing each catalog in Timeline, Instrument, and Mixer, and effect-control screenshots in each built-in theme. |
| Platform checks | Native Audio Unit registration on macOS, GTK window screenshots on Linux, and owned plug-in hosting fixtures in CI. |

The egui workflow screenshots render offscreen at the detected display scale,
with a 1× fallback for headless runs. Native Preview window captures use the
window's backing scale, and its control samples use the main screen's scale.
GTK window screenshots use the window's scale, which depends on the Xvfb display
for the automated GTK check.
The suite does not cover every possible combination of settings.
Physical audio and MIDI devices, external plug-in editors, model downloads,
and update installation require separate verification.
