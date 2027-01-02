"""Run SoundDesk regression checks and collect evidence outside the checkout."""

import argparse
import ctypes
import datetime
import json
import math
import os
from pathlib import Path
import platform
import re
import shutil
import struct
import subprocess
import sys
import tempfile
import time


ROOT = Path(__file__).resolve().parents[1]
REGISTRATION_TEST = "native_audio_component_registration_and_host_calls"
EDITING_ITEMS = (
    "place-audio", "create-midi", "create-beat", "move-clip", "trim-clip", "stretch-clip",
    "tracks-timeline", "tracks-mixer", "tracks-instrument", "beat-subtracks", "instrument-layers",
    "effects-add", "effects-reorder", "effects-delete", "mixer-track-drag", "mixer-effect-drag",
)
CI_CHECKS = {
    "formatting": ("Formatting", "formatting.log"),
    "clippy": ("Clippy", "clippy.log"),
    "tests": ("Workspace tests", "tests.log"),
    "au_registration": ("Native Audio Unit registration", "au-registration.log"),
    "doctests": ("Doctests", "doctests.log"),
    "native_effect_monitoring": ("Native effect monitoring", "native-effect-monitoring.log"),
    "gtk_window": ("GTK window and settings", "gtk-window.log"),
    "plugin_hosting": ("Plug-in scan, hosting, and graph checks", "hosting-*.log"),
    "cli": ("CLI workflow checks", "cli.log"),
}
TEST_LINE = re.compile(r"^test (.+) \.\.\. (ok|FAILED|ignored)(?:,.*)?$")
NEXTEST_LINE = re.compile(r"^\s*(PASS|FAIL|LEAK|TIMEOUT|SKIP)\s+(?:\[[^\]]+\]\s+)?(.+)$")
ANSI_ESCAPE = re.compile(r"\x1b\[[0-?]*[ -/]*[@-~]")


def png_dimensions(path):
    if not path.is_file():
        return None
    with path.open("rb") as image:
        header = image.read(24)
    if len(header) == 24 and header[:16] == b"\x89PNG\r\n\x1a\n\x00\x00\x00\x0dIHDR":
        width, height = struct.unpack(">II", header[16:])
        if width and height:
            return width, height
    return None


def display_scale():
    try:
        if sys.platform == "darwin":
            scale = float(subprocess.check_output([
                "/usr/bin/osascript", "-l", "JavaScript", "-e",
                'ObjC.import("AppKit"); function run() { return Number($.NSScreen.screens.objectAtIndex(0).backingScaleFactor); }',
            ], stderr=subprocess.DEVNULL, text=True, timeout=5))
        elif sys.platform == "win32":
            from ctypes import wintypes

            monitor_from_point = ctypes.windll.user32.MonitorFromPoint
            monitor_from_point.argtypes = (wintypes.POINT, wintypes.DWORD)
            monitor_from_point.restype = wintypes.HMONITOR
            monitor = monitor_from_point(wintypes.POINT(0, 0), 1)
            factor = ctypes.c_int()
            get_scale = ctypes.windll.shcore.GetScaleFactorForMonitor
            get_scale.argtypes = (wintypes.HMONITOR, ctypes.POINTER(ctypes.c_int))
            scale = factor.value / 100 if get_scale(monitor, ctypes.byref(factor)) == 0 else 1
        elif sys.platform.startswith("linux"):
            scale = gtk_display_scale()
        else:
            scale = 1
    except (OSError, AttributeError, ValueError, subprocess.SubprocessError):
        return 1
    return min(max(scale, 1), 4) if math.isfinite(scale) else 1


def gtk_display_scale():
    if not (os.environ.get("DISPLAY") or os.environ.get("WAYLAND_DISPLAY")):
        return 1
    gtk = ctypes.CDLL("libgtk-4.so.1")
    gtk.gtk_init_check.restype = ctypes.c_int
    if not gtk.gtk_init_check():
        return 1
    glib = ctypes.CDLL("libgio-2.0.so.0")
    gtk.gdk_display_get_default.restype = ctypes.c_void_p
    gtk.gdk_display_get_monitors.argtypes = (ctypes.c_void_p,)
    gtk.gdk_display_get_monitors.restype = ctypes.c_void_p
    glib.g_list_model_get_item.argtypes = (ctypes.c_void_p, ctypes.c_uint)
    glib.g_list_model_get_item.restype = ctypes.c_void_p
    glib.g_object_unref.argtypes = (ctypes.c_void_p,)
    glib.g_object_unref.restype = None
    display = gtk.gdk_display_get_default()
    monitor = glib.g_list_model_get_item(gtk.gdk_display_get_monitors(display), 0) if display else None
    if not monitor:
        return 1
    try:
        scale = getattr(gtk, "gdk_monitor_get_scale", None)
        if scale:
            scale.restype = ctypes.c_double
        else:
            scale = gtk.gdk_monitor_get_scale_factor
            scale.restype = ctypes.c_int
        scale.argtypes = (ctypes.c_void_p,)
        return scale(monitor)
    finally:
        glib.g_object_unref(monitor)


class Evidence:
    def __init__(self, output):
        self.output = output
        self.results = []
        self.units = []
        self.logs = output / "logs"
        self.logs.mkdir()
        self.screenshots = output / "screenshots"
        self.screenshots.mkdir()

    def run(self, key, label, command, *, env=None, timeout=3600):
        print(f"Running {label}", flush=True)
        start = time.monotonic()
        path = self.logs / f"{key}.log"
        command = list(map(str, command))
        error = None
        with path.open("w", encoding="utf-8") as log:
            log.write(f"{subprocess.list2cmdline(command)}\n")
            log.flush()
            try:
                result = subprocess.run(
                    command, cwd=ROOT, env=env, stdout=log, stderr=subprocess.STDOUT,
                    timeout=timeout, check=False,
                )
                status = "passed" if result.returncode == 0 else "failed"
                if result.returncode != 0:
                    error = f"Command exited with status {result.returncode}."
            except (OSError, subprocess.TimeoutExpired) as exc:
                error = str(exc)
                log.write(f"\n{error}\n")
                status = "failed"
        self.results.append({
            "name": label, "status": status, "logs": [self.relative(path)], "error": error,
            "seconds": round(time.monotonic() - start, 2),
        })
        print(f"{status} — {path}", flush=True)
        return status == "passed"

    def relative(self, path):
        return path.relative_to(self.output).as_posix()

    def import_ci(self, steps, directory):
        for key, (label, pattern) in CI_CHECKS.items():
            outcome = steps.get(key, {}).get("outcome", "skipped")
            logs = []
            for source in sorted(directory.glob(pattern)):
                target = self.logs / source.name
                shutil.copyfile(source, target)
                logs.append(self.relative(target))
            self.results.append({
                "name": label,
                "status": {"success": "passed", "failure": "failed", "cancelled": "failed"}.get(outcome, "skipped"),
                "logs": logs,
            })

    @staticmethod
    def native_capture_errors(lines, command_error):
        build_stage = None
        workflow_stage = None
        playback_stage = None
        capture_crash = None
        errors = []
        for line in lines:
            if line.startswith("Native build stage: "):
                build_stage = line.removeprefix("Native build stage: ")
            elif line.startswith("Native workflow stage: "):
                workflow_stage = line.removeprefix("Native workflow stage: ")
            elif line.startswith("Native playback stage: "):
                playback_stage = line.removeprefix("Native playback stage: ")
            elif line.startswith("Native smoke failed: "):
                if line == "Native smoke failed: Run playback smoke." and playback_stage:
                    line += f" Last playback step: {playback_stage}."
                errors.append(line)
            elif line.startswith("Native workflow capture failed: "):
                if not line.startswith("Native workflow capture failed: [") and workflow_stage:
                    line += f" Last capture step: {workflow_stage}."
                    if capture_crash:
                        line += f" {capture_crash}"
                errors.append(line)
            elif build_stage == "Capture native workflow screenshots" and (
                "Precondition failed:" in line or "Fatal error:" in line
            ):
                capture_crash = line
        if errors and build_stage == "Verify native workflow screenshot contents":
            # A smoke failure can be followed by a separate screenshot assertion failure.
            if "Native build passed: Verify native workflow screenshot contents" not in lines:
                errors.append(f"{build_stage}: {command_error}")
        return errors or [f"{build_stage}: {command_error}" if build_stage else command_error]

    def captures(self, name, label, command, *, env=None, required=(), editing=False, checkpoints=()):
        directory = self.screenshots / name
        directory.mkdir()
        env = {**(env or os.environ), "DAW_WORKFLOW_SCREENSHOTS": str(directory)}
        completed = self.run(name, label, command, env=env)
        result = self.results[-1]
        result["capture_app"] = name
        images = sorted(directory.rglob("*.png"))
        result["screenshots"] = [self.relative(path) for path in images]
        log = (self.output / result["logs"][0]).read_text(encoding="utf-8", errors="replace")
        lines = [ANSI_ESCAPE.sub("", line).strip() for line in log.splitlines()]
        errors = []
        incomplete = []
        if not completed:
            errors.extend(self.native_capture_errors(lines, result["error"]))
        expected = {line.partition(" ")[2] for line in lines if line.startswith("SCREENSHOT ")}
        valid = {path.relative_to(directory).as_posix(): dimensions for path in images if (dimensions := png_dimensions(path))}
        result["screenshot_dimensions"] = {self.relative(directory / name): size for name, size in valid.items()}
        missing = sorted(set(required) - valid.keys())
        if missing:
            incomplete.append(f"Missing required screenshots: {', '.join(missing)}.")
        elif not expected or expected != valid.keys() or len(valid) != len(images):
            errors.append("Screenshot receipts are missing or do not match the PNG files.")
        if editing:
            passed = [line.removeprefix("EDITING PASS ") for line in lines if line.startswith("EDITING PASS ")]
            result["editing"] = {
                item: "passed" if passed.count(item) == 1 else
                "no result" if not completed and item not in passed else "failed"
                for item in EDITING_ITEMS
            }
            if sorted(passed) != sorted(EDITING_ITEMS):
                failed = [item for item, status in result["editing"].items() if status != "passed"]
                unexpected = sorted(set(passed) - set(EDITING_ITEMS))
                incomplete.append(f"Editing checklist results are missing, duplicated or unexpected: {', '.join(failed + unexpected)}.")
        if completed:
            errors.extend(incomplete)
        else:
            result["incomplete_evidence"] = incomplete
        if errors:
            result["status"] = "failed"
            result["error"] = " ".join(errors)
            for error in errors:
                print(error, flush=True)
        for checkpoint, receipts in checkpoints:
            missing = sorted(set(receipts) - (valid.keys() & expected))
            status = "failed" if missing else "passed"
            print(f"{status} — {checkpoint}", flush=True)
            self.results.append({
                "name": checkpoint, "status": status, "logs": result["logs"],
                "error": f"Missing verified screenshots: {', '.join(missing)}." if missing else None,
            })

    def check_swift_handoff(self, manifest, env):
        label = "egui opens editor views from the Swift project"
        if not manifest.is_file():
            self.results.append({
                "name": label, "status": "failed", "logs": [],
                "error": "Native capture did not export a Swift project for this run.",
            })
            return
        self.run("swift-editor-handoff", label, [
            "cargo", "test", "--locked", "-p", "daw-ui", "--lib",
            "swift_project_restores_editor_viewports_in_egui", "--", "--ignored",
        ], env=env)

    def record_units(self, index, apps):
        try:
            fixtures = json.loads(index.read_text(encoding="utf-8"))
            expected = [case["image"] for fixture in fixtures for case in fixture["cases"]]
            if not expected or len(expected) != len(set(expected)) or any(not item["cases"] for item in fixtures):
                raise ValueError("Unit screenshot index is empty or contains duplicate images.")
        except (OSError, ValueError) as error:
            self.results.append({"name": "Unit screenshot coverage", "status": "failed", "logs": [],
                                 "error": str(error)})
            return
        self.units = fixtures
        (self.output / "unit-states.json").write_text(json.dumps(fixtures, indent=2) + "\n", encoding="utf-8")
        for app in apps:
            prefix = f"screenshots/{app}/"
            captures = [path.removeprefix(prefix) for result in self.results
                        for path in result.get("screenshots", []) if path.startswith(prefix + "units/")]
            if set(captures) != set(expected):
                missing = sorted(set(expected) - set(captures))
                extra = sorted(set(captures) - set(expected))
                capture = next((result for result in self.results if result.get("capture_app") == app), None)
                if capture and "incomplete_evidence" in capture and not extra:
                    capture["incomplete_evidence"].append(f"Unit screenshots still missing after capture stopped ({len(missing)}).")
                    continue
                self.results.append({"name": f"{app} unit screenshot coverage", "status": "failed", "logs": [],
                                     "error": f"Missing: {', '.join(missing)}. Unexpected: {', '.join(extra)}."})

    def record_gtk(self, directory, result):
        output = self.screenshots / "gtk"
        output.mkdir()
        result["screenshots"] = []
        result["screenshot_dimensions"] = {}
        for name in ("native.png", "custom.png"):
            source = directory / name
            if dimensions := png_dimensions(source):
                destination = output / name
                shutil.copyfile(source, destination)
                path = self.relative(destination)
                result["screenshots"].append(path)
                result["screenshot_dimensions"][path] = dimensions
        if len(result["screenshots"]) != 2:
            result["status"] = "failed"
            result["error"] = "The GTK smoke check did not write both window screenshots."

    def finish(self):
        for result in self.results:
            cases = []
            for file in result["logs"]:
                text = (self.output / file).read_text(encoding="utf-8", errors="replace")
                suite = ""
                for line in text.splitlines():
                    line = ANSI_ESCAPE.sub("", line)
                    if line.lstrip().startswith(("Running ", "Doc-tests ")):
                        suite = line.strip()
                    match = TEST_LINE.fullmatch(line)
                    if match:
                        cases.append(dict(name=match[1], status=match[2], suite=suite))
                    elif match := NEXTEST_LINE.fullmatch(line):
                        cases.append(dict(name=match[2], status=match[1]))
                    elif line.startswith("CLI "):
                        cases.append(dict(name=line))
            if cases:
                result["cases"] = cases
        revision = subprocess.run(
            ["git", "rev-parse", "HEAD"], cwd=ROOT, text=True, capture_output=True, check=False,
        ).stdout.strip()
        report = {
            "platform": platform.platform(), "revision": revision,
            "status": "failed" if any(check["status"] == "failed" for check in self.results) else "passed",
            "started": STARTED, "checks": self.results, "coverage_limits": LIMITS,
        }
        (self.output / "report.json").write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
        lines = ["# SoundDesk workflow evidence", "", report["platform"], "",
                 f"Revision `{revision}`", "", "## Checks", ""]
        for result in self.results:
            links = " ".join(f"[{Path(log).stem}]({log})" for log in result["logs"])
            lines.append(f"- **{result['status']}** {result['name']} {links}".rstrip())
            if result.get("error"):
                lines.append(f"  {result['error']}")
            for detail in result.get("incomplete_evidence", ()):
                lines.append(f"  {detail}")
        editing_checks = [result for result in self.results if "editing" in result]
        if editing_checks:
            labels = [result["name"] for result in editing_checks]
            lines += ["", "## Editing checklist", "", "| Item | " + " | ".join(labels) + " |",
                      "| --- | " + " | ".join("---" for _ in labels) + " |"]
            for item in EDITING_ITEMS:
                states = [result["editing"][item] for result in editing_checks]
                lines.append(f"| {item} | " + " | ".join(states) + " |")
        lines += ["", "## Screenshots", ""]
        for result in self.results:
            for path in result.get("screenshots", []):
                dimensions = result["screenshot_dimensions"].get(path)
                size = f" ({dimensions[0]} × {dimensions[1]} px)" if dimensions else ""
                image = Path(path)
                if "units" not in image.parts:
                    lines.append(f"- [{image.parent.name}/{image.stem}]({path}){size}")
        if self.units:
            lines += ["", "## Unit screenshots", "", "[Fixture settings](unit-states.json)", ""]
            for fixture in self.units:
                lines += [f"### {fixture['label']}", ""]
                for case in fixture["cases"]:
                    image = case["image"]
                    label = Path(image).stem.replace("-", " ")
                    links = []
                    for result in self.results:
                        for app, title in (("egui", "egui"), ("native-macos", "Native Preview")):
                            path = f"screenshots/{app}/{image}"
                            if size := result.get("screenshot_dimensions", {}).get(path):
                                links.append(f"[{title}]({path}) ({size[0]} × {size[1]} px)")
                    lines.append(f"- {label} · {', '.join(links) if links else 'capture missing'}")
                lines.append("")
        lines += ["", "## Coverage limits", "", *(f"- {limit}" for limit in LIMITS), "",
                  "Individual cases are in [the JSON report](report.json) and the suite logs."]
        (self.output / "README.md").write_text("\n".join(lines) + "\n", encoding="utf-8")
        print(f"Evidence: {self.output / 'README.md'}", flush=True)
        return int(report["status"] == "failed")


STARTED = datetime.datetime.now(datetime.timezone.utc).isoformat()
LIMITS = [
    "Screenshots exercise listed UI scenarios. Headless tests, including DSP and CLI cases, have logs.",
    "The suite covers tested workflows and combinations. It does not enumerate every setting value or every combination.",
    "Physical audio and MIDI devices, third-party plug-in editors, model downloads, and installation require separate validation.",
    "Egui workflow screenshots render offscreen. Native Preview captures its macOS window and separate effect-control samples.",
]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output-root", type=Path, default=Path(tempfile.gettempdir()))
    parser.add_argument("--ipad", action="store_true", help="also exercise the Apple Silicon iPad simulator")
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--screenshots-only", action="store_true", help="rerun the screenshot scenarios only")
    mode.add_argument("--ci-logs", type=Path, help="reuse platform CI checks from DAW_WORKFLOW_CI_STEPS and this log directory")
    fixtures = parser.add_mutually_exclusive_group()
    fixtures.add_argument("--export-egui-fixtures", type=Path, help="run egui and save its fixtures for a separate native run")
    fixtures.add_argument("--native-fixtures", type=Path, help="run native macOS evidence with fixtures from a separate egui run")
    args = parser.parse_args()
    parent = args.output_root.resolve()
    if parent.is_relative_to(ROOT):
        parser.error("choose an output root outside the checkout")
    if args.native_fixtures and sys.platform != "darwin":
        parser.error("--native-fixtures requires macOS")
    if args.native_fixtures and (args.ci_logs or args.ipad):
        parser.error("--native-fixtures cannot be combined with --ci-logs or --ipad")
    if args.export_egui_fixtures and args.export_egui_fixtures.resolve().is_relative_to(ROOT):
        parser.error("choose a fixture export directory outside the checkout")
    capture_native = sys.platform == "darwin" and not args.export_egui_fixtures
    apps = [] if args.native_fixtures else ["egui"]
    if capture_native:
        apps.append("native-macos")
    ci_steps = json.loads(os.environ["DAW_WORKFLOW_CI_STEPS"]) if args.ci_logs else None
    parent.mkdir(parents=True, exist_ok=True)
    evidence = Evidence(Path(tempfile.mkdtemp(prefix="sounddesk-workflows-", dir=parent)))
    if github_output := os.environ.get("GITHUB_OUTPUT"):
        with open(github_output, "a", encoding="utf-8") as output:
            print(f"directory={evidence.output}", file=output)
    # The runner tests exercise main() with temporary report directories.
    runner_test_env = os.environ.copy()
    runner_test_env.pop("GITHUB_OUTPUT", None)
    evidence.run("runner-tests", "Workflow evidence runner tests",
                 [sys.executable, "-B", "-m", "unittest", "discover", "-s", "tools", "-p", "test_check_workflows.py"],
                 env=runner_test_env)
    with tempfile.TemporaryDirectory(prefix="sounddesk-scratch-", dir=parent) as scratch:
        # Keep DAW settings and test fixtures away from the user's normal profile.
        local = str(Path(scratch) / "settings")
        capture_env = {**os.environ, "TEMP": scratch, "TMP": scratch, "TMPDIR": scratch,
                       "XDG_CONFIG_HOME": local, "XDG_DATA_HOME": local, "XDG_STATE_HOME": local,
                       "APPDATA": local, "LOCALAPPDATA": local}
        fixture_root = Path(scratch) / "unit-fixtures"
        if args.native_fixtures:
            shutil.copytree(args.native_fixtures, fixture_root)
        capture_env["DAW_WORKFLOW_UNIT_FIXTURES"] = str(fixture_root)
        capture_env["DAW_WORKFLOW_DISPLAY_SCALE"] = str(display_scale())
        if args.ci_logs:
            evidence.import_ci(ci_steps, args.ci_logs)
            if ci_steps.get("gtk_window", {}).get("outcome") == "success":
                result = next(check for check in evidence.results if check["name"] == CI_CHECKS["gtk_window"][0])
                evidence.record_gtk(Path(os.environ["DAW_GTK_SMOKE_SCREENSHOTS"]), result)
        elif not args.screenshots_only and not args.native_fixtures:
            evidence.run("formatting", "Formatting", ["cargo", "fmt", "--all", "--check"])
            evidence.run("clippy", "Clippy", ["cargo", "clippy", "--locked", "--workspace", "--all-targets", "--", "-D", "warnings"])
            for profile, flags in (("debug", []), ("release", ["--release"])):
                command = ["cargo", "test", "--locked", "--workspace", "--no-fail-fast", *flags]
                if sys.platform == "darwin":
                    command += ["--", "--skip", REGISTRATION_TEST]
                evidence.run(f"workspace-{profile}", f"Workspace {profile} tests", command)
            if sys.platform == "darwin":
                evidence.run("au-registration", "Native Audio Unit registration", [
                    "cargo", "test", "--locked", "--workspace", REGISTRATION_TEST, "--", "--test-threads", "1",
                ])
            if evidence.run("cli-build", "CLI build", ["cargo", "build", "--locked", "-p", "daw-cli"]):
                evidence.run("cli", "CLI workflow checks", [sys.executable, ROOT / "tools/check_cli.py"], env=capture_env)
            if sys.platform.startswith("linux"):
                gtk = Path(scratch) / "gtk"
                gtk_env = {**capture_env, "GDK_BACKEND": "x11", "GSK_RENDERER": "cairo",
                           "GTK_A11Y": "none", "LIBGL_ALWAYS_SOFTWARE": "1",
                           "DAW_GTK_SMOKE_SCREENSHOTS": str(gtk)}
                evidence.run("gtk", "GTK window and settings", [
                    "dbus-run-session", "--", "xvfb-run", "-a", "cargo", "run", "--locked",
                    "-p", "daw-desktop", "--", "--smoke-test",
                ], env=gtk_env)
                evidence.record_gtk(gtk, evidence.results[-1])
        egui = [
            "cargo", "test", "--locked", "-p", "daw-ui", "--lib", "capture_workflow_evidence", "--", "--ignored", "--nocapture",
        ]
        if ci_steps and ci_steps.get("nextest_setup", {}).get("outcome") == "success":
            egui = [
                "cargo", "nextest", "run", "--workspace", "--locked", "--cargo-profile", "test",
                "--run-ignored", "only", "--no-tests", "fail", "--success-output", "immediate",
                "-E", "test(=tests::workflow_evidence::capture_workflow_evidence)",
            ]
        effects_editing = tuple(f"effects-lane-{state}.png" for state in ("before", "added", "selected", "reordered", "deleted"))
        mixer_overflow = ("mixer-stack-overflow-idle.png", "mixer-stack-overflow-scrolled.png")
        eq_handle_selection = ("eq-handle-single-selected.png", "eq-handle-multiple-selected.png",
                               "eq-handle-toggled-off.png", "eq-handle-marquee.png",
                               "eq-handle-marquee-toggle.png")
        track_selection = tuple(f"timeline-track-selection-{stage}.png" for stage in (
            "before", "same-header", "multi-clip", "selected-member-header", "marquee-held",
            "empty-lane", "track-header", "subtrack-lane", "track-lane",
            "clip-before-subtrack", "subtrack-header", "empty-header", "master-header",
            "clip-before-master", "master-lane", "empty-after-master",
        ))
        mixer_drag = tuple(f"mixer-{kind}-drag-{state}.png" for kind in ("track", "effect")
                           for state in ("before", "preview", "after"))
        clip_move = ("timeline-clip-move-preview.png", "timeline-clip-move-committed.png")
        pending_clip_move = "timeline-clip-move-pending.png"
        track_keyboard = tuple(f"{view}-tracks-keyboard-{stage}.png"
                               for view in ("timeline", "instrument", "mixer") for stage in ("before", "after"))
        clip_power = tuple(f"timeline-clip-power-{stage}.png" for stage in ("before", "disabled", "enabled"))
        input_monitoring = tuple(f"{view}-input-monitor-{stage}.png"
                                 for view in ("timeline", "mixer", "instrument") for stage in ("before", "after", "off"))
        midi_monitoring = tuple(f"{view}-midi-input-monitor-{mode}.png"
                                for view in ("timeline", "mixer", "instrument") for mode in ("on", "off"))
        nested_mixer_moves = tuple(f"mixer-nested-move-{stage}.png"
                                   for stage in ("before", "into-group", "out-one-level", "above-mixer",
                                                 "empty-group-before", "into-empty-group", "empty-group-after"))
        editing_images = effects_editing + mixer_drag + nested_mixer_moves + clip_move + clip_power + track_selection + track_keyboard + input_monitoring + midi_monitoring + (
            "effects-keyboard-before.png", "effects-keyboard-after.png",
            "instrument-layer-add-before.png", "instrument-layer-add-after.png",
            "timeline-track-height-42.png", "timeline-track-height-22.png",
            "timeline-arrangement-borders.png", "timeline-arrangement-drag.png",
            "timeline-tempo-point.png", "timeline-tempo-preview.png", "timeline-tempo-inserted.png",
            "timeline-tempo-removed.png", "timeline-tempo-copy.png", "timeline-tempo-merged.png",
            "timeline-arrangement-navigation.png",
            "timeline-clip-options.png", "timeline-audio-editor.png", "timeline-audio-editor-repeat.png",
            "timeline-drop-space.png", "timeline-midi-horizontal-scrollbar-hover.png", "mixer-aligned-headers.png",
        )
        piano_return = ("piano-viewport-reopened.png", "piano-viewport-returned.png")
        piano_viewport = ("piano-viewport-before.png",) + piano_return
        editor_refits = tuple(f"{editor}-double-click-{stage}.png" for editor in ("audio", "midi", "beat")
                              for stage in ("before", "fitted"))
        editor_viewports = tuple(f"{editor}-viewport-{stage}.png"
                                 for editor in ("audio", "beat")
                                 for stage in ("before", "reopened", "returned"))
        reopened_viewports = tuple(f"{editor}-viewport-project-reopened.png" for editor in ("audio", "midi", "beat"))
        if not args.native_fixtures:
            evidence.captures("egui", "egui workflow screenshots", egui, env=capture_env,
                              required=editing_images + ("open-recent.png", "open-recent-after-save.png",
                                                          "timeline-group-gutter-before.png",
                                                          "timeline-clip-move-before.png", "timeline-loop-active.png",
                                                          "timeline-tempo-preparation-before.png", "timeline-tempo-update-pending.png",
                                                          "timeline-midi-editor.png", "timeline-midi-scrollbar-hover.png",
                                                          "timeline-beat-editor.png", "toolbar-custom-titlebar.png",
                                                          "toolbar-native-titlebar.png", "toolbar-timeline-light.png",
                                                          "timeline-sources.png",
                                                          "instrument-sources.png", "mixer-sources.png",
                                                          "page-frame-effects-lane.png", "page-frame-midi-editor.png",
                                                          "page-frame-custom.png",
                                                          "settings-appearance.png", "settings-appearance-frame-off.png",
                                                          "settings-stem-separation.png", "settings-plugins.png")
                              + mixer_overflow + ("mixer-stack-overflow-hover.png",)
                              + eq_handle_selection + ("eq-handle-unselected.png",)
                              + tuple(f"eq-handle-{state}{suffix}.png"
                                      for state in ("enabled", "disabled") for suffix in ("", "-menu"))
                              + tuple(f"accent-{accent}-{view}.png"
                                      for accent in ("lime", "red") for view in ("tracks", "mixer"))
                              + piano_viewport + editor_refits + editor_viewports + reopened_viewports + tuple(f"timeline-clip-duplicate-{stage}.png"
                                      for stage in ("before", "preview", "committed")), editing=True)
        if capture_native:
            swift_manifest = Path(scratch) / "editor-viewports-swift.json"
            native_env = {**capture_env, "DAW_EDITOR_VIEWPORT_SWIFT_MANIFEST": str(swift_manifest)}
            native = ["sh", ROOT / "apps/macos/build.sh", "--workflow-evidence"]
            if not args.screenshots_only:
                native.append("--playback")
            label = "Native Preview project and playback evidence" if not args.screenshots_only else "Native Preview project and screenshots"
            grouped_tracks = tuple(f"{view}-tracks-grouped.png" for view in ("timeline", "mixer", "instrument"))
            timeline_gutters = tuple(f"timeline-group-gutter-{stage}.png"
                                     for stage in ("before", "hold", "outside", "enter", "leave"))
            mixer_drag_gutters = tuple(f"mixer-{kind}-child-{stage}.png"
                                       for kind in ("group", "beat") for stage in ("before", "held"))
            timeline_background = tuple(f"timeline-background-{fixture}-{edge}.png"
                                        for fixture in ("empty", "tracks") for edge in ("top", "bottom"))
            egui_handoff = tuple(f"{editor}-viewport-from-egui.png" for editor in ("audio", "midi", "beat"))
            modulation_copy = tuple(f"modulation-copy-{stage}.png"
                                    for stage in ("before", "move-preview", "end-preview", "preview", "after"))
            provider_delete = tuple(f"{lane}-delete-{stage}.png"
                                    for lane in ("lfos", "envelopes") for stage in ("before", "after"))
            prompt_track_selection = tuple(f"timeline-track-selection-{stage}.png" for stage in (
                "beat-header", "group-header", "beat-lane", "group-lane", "midi-lane",
            ))
            evidence.captures("native-macos", label, native, env=native_env,
                              required=editing_images + prompt_track_selection + provider_delete + grouped_tracks
                              + timeline_gutters + mixer_overflow + eq_handle_selection
                              + ("timeline-track-selection-marquee-clips.png",
                                 "timeline-marquee-editor.png", "timeline-marquee-inspector.png", "timeline-marquee-both.png",
                                 "effects-lane-master-selected.png", "effects-lane-selection-cleared.png",
                                 "mixer-stack-overflow-effects-hover.png", "mixer-stack-overflow-sends-hover.png",
                                 "catalog-click-before.png", "catalog-click-after.png", "timeline-tempo-update-pending.png")
                              + piano_viewport + editor_refits + editor_viewports + reopened_viewports + egui_handoff + modulation_copy
                              + timeline_background + mixer_drag_gutters + ("mixer-opened-gutters.png",)
                              + ("project-settings.png", "settings-themes.png", "settings-plugins.png",
                                 "settings-page-frame-on.png", "settings-page-frame-off.png",
                                 "timeline-midi-editor.png", "subtrack-rename-before.png",
                                 "midi-forward-delete-before.png", "midi-forward-delete-after.png",
                                 "effects-lane-frameless.png", "instrument-component-drop.png",
                                 "instrument-layer-component-ghost.png", "instrument-lfos-component-ghost.png",
                                 "instrument-envelopes-component-ghost.png", pending_clip_move), editing=True,
                              checkpoints=(("Swift opens editor views from the egui project", egui_handoff),))
            evidence.check_swift_handoff(swift_manifest, native_env)
        if args.ipad:
            evidence.captures("ipad", "iPad timeline, mixer, instrument, save and export", [
                sys.executable, ROOT / "apps/ipad/workflow.py",
            ], env=capture_env, required=("timeline.png", "timeline-landscape.png",
                                         "toolbar-save.png", "export-settings.png", "timeline-arrangement-borders.png",
                                         "timeline-clip-options.png", "timeline-audio-editor.png",
                                         "multiband-compressor-nine-bands.png", "timeline-midi-editor.png",
                                         "timeline-midi-editor-selecting.png", "timeline-midi-editor-pinched.png",
                                         "timeline-midi-editor-panned.png", "timeline-touch-before.png", "timeline-touch-selecting.png",
                                         "timeline-touch-pinched.png", "timeline-touch-panned.png",
                                         "catalog-effects-drag.png", "catalog-chords-drag.png",
                                         "catalog-sources-drag.png", "catalog-components-lift.png",
                                         "catalog-components-drag.png", "timeline-clip-move-before.png",
                                         pending_clip_move) + clip_move + piano_return + editor_viewports + reopened_viewports)
        evidence.record_units(fixture_root / "index.json", apps)
        if args.export_egui_fixtures and all(check["status"] != "failed" for check in evidence.results):
            try:
                if not (fixture_root / "editor-viewports-egui/project.json").is_file():
                    raise FileNotFoundError("The egui viewport project is missing.")
                shutil.copytree(fixture_root, args.export_egui_fixtures)
            except OSError as error:
                evidence.results.append({"name": "Export egui fixtures", "status": "failed", "logs": [], "error": str(error)})
    return evidence.finish()


if __name__ == "__main__":
    sys.exit(main())
