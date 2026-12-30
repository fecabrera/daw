import base64
import json
from pathlib import Path
import re
import sys
import tempfile
import unittest
from unittest.mock import patch

from check_workflows import Evidence, ROOT, display_scale, main


PIXEL_PNG = base64.b64decode(
    "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+aG2UAAAAASUVORK5CYII="
)


class PlatformTestJobTest(unittest.TestCase):
    def test_desktop_and_plugin_platforms_match(self):
        workflows = ROOT / ".github/workflows"
        desktop = (workflows / "build-and-test.yml").read_text(encoding="utf-8")
        plugins = (workflows / "plugins.yml").read_text(encoding="utf-8")
        entries = r"- platform: (.+)\n +runner: (\S+)"
        platforms = dict(re.findall(entries, desktop))
        self.assertEqual(platforms.get("Linux arm64"), "ubuntu-24.04-arm")
        self.assertIn("uses: ./.github/workflows/platform.yml", desktop)
        self.assertEqual(dict(re.findall(entries, plugins)), platforms)
        axis = re.search(r"platform: \[([^\]]+)\]", plugins)
        self.assertIsNotNone(axis)
        self.assertEqual(set(axis.group(1).split(", ")), set(platforms))

    def test_rust_builds_use_the_workspace_test_profile(self):
        workflow = (ROOT / ".github/workflows/platform.yml").read_text(encoding="utf-8")
        test_job = workflow.split("\n  test:\n", 1)[1].split("\n  swift-evidence:\n", 1)[0]
        commands = re.findall(r"\bcargo (?:build|check|clippy|run|test|nextest run)\b[^\n]*", test_job)
        self.assertTrue(commands)
        for command in commands:
            with self.subTest(command=command):
                self.assertRegex(command, r" --(?:cargo-)?profile test\b")

    def test_native_playback_check_precedes_screenshot_capture(self):
        script = (ROOT / "apps/macos/build.sh").read_text(encoding="utf-8")
        self.assertLess(
            script.index('"$build_dir/playback-smoke" "$bundle/'),
            script.index('"$build_dir/project-smoke" --workflow-screenshots'),
        )


class WorkflowEvidenceTest(unittest.TestCase):
    def test_report_preserves_cases_logs_and_failure(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            ci = root / "ci"
            ci.mkdir()
            (ci / "tests.log").write_text(
                "\x1b[32mPASS\x1b[0m [  0.02s] daw-ui tests::transport\n", encoding="utf-8",
            )
            output = root / "evidence"
            output.mkdir()
            evidence = Evidence(output)
            evidence.import_ci({"tests": {"outcome": "success"}}, ci)
            evidence.run("failed", "Failing check", [sys.executable, "-c", "raise SystemExit(4)"])
            self.assertEqual(evidence.finish(), 1)
            report = json.loads((output / "report.json").read_text(encoding="utf-8"))
            tests = next(check for check in report["checks"] if check["name"] == "Workspace tests")
            self.assertEqual(tests["cases"], [{"name": "daw-ui tests::transport", "status": "PASS"}])
            self.assertTrue((output / "logs/tests.log").is_file())

    def test_capture_rejects_missing_png(self):
        with tempfile.TemporaryDirectory() as temp:
            evidence = Evidence(Path(temp))
            evidence.captures("missing", "Missing screenshot", [
                sys.executable, "-c", "print('SCREENSHOT missing.png')",
            ])
            self.assertEqual(evidence.finish(), 1)
            self.assertEqual(evidence.results[-1]["screenshots"], [])

    def test_mixer_keyboard_failure_keeps_the_completed_egui_handoff(self):
        with tempfile.TemporaryDirectory() as temp:
            evidence = Evidence(Path(temp))
            failure = 'Native workflow capture failed: Error(message: "Track keyboard workflow did not select Keys in mixer.")'
            handoff = tuple(f"{editor}-viewport-from-egui.png" for editor in ("audio", "midi", "beat"))
            evidence.captures("native", "Native workflow", [
                sys.executable, "-c", """
import os, pathlib, sys
directory = pathlib.Path(os.environ['DAW_WORKFLOW_SCREENSHOTS'])
for name in sys.argv[3:]:
    (directory / name).write_bytes(bytes.fromhex(sys.argv[2]))
    print('SCREENSHOT', name)
print('EDITING PASS tracks-timeline')
print(sys.argv[1], file=sys.stderr)
sys.exit(1)
""", failure, PIXEL_PNG.hex(), *handoff,
            ], required=handoff + ("mixer-tracks-keyboard-after.png",), editing=True,
                checkpoints=(("Swift opens egui", handoff),))

            index = Path(temp) / "index.json"
            index.write_text(json.dumps([{"label": "Filter", "cases": [{"image": "units/filter/default.png"}]}]))
            evidence.record_units(index, ("native",))
            self.assertEqual(evidence.finish(), 1)
            capture, checkpoint = evidence.results
            self.assertEqual(capture["error"], failure)
            self.assertEqual(capture["editing"]["tracks-timeline"], "passed")
            self.assertEqual(capture["editing"]["tracks-mixer"], "no result")
            self.assertIn("mixer-tracks-keyboard-after.png", capture["incomplete_evidence"][0])
            self.assertIn("Unit screenshots still missing after capture stopped (1).", capture["incomplete_evidence"])
            self.assertEqual(checkpoint["status"], "passed")

    def test_legacy_mixer_failure_reports_missing_handoffs_without_running_cargo(self):
        with tempfile.TemporaryDirectory() as temp:
            evidence = Evidence(Path(temp))
            failure = "Native workflow capture failed: Mixer stack scroller styles: [0, 0]"
            image = "beat-viewport-from-egui.png"
            evidence.captures("native", "Native workflow", [
                sys.executable, "-c", "import sys; print(sys.argv[1]); sys.exit(1)", failure,
            ], required=(image,), checkpoints=(("Swift opens egui", (image,)),))
            with patch.object(evidence, "run") as run:
                evidence.check_swift_handoff(Path(temp) / "editor-viewports-swift.json", {})
                run.assert_not_called()
            capture, forward, reverse = evidence.results
            self.assertEqual(capture["error"], failure)
            self.assertEqual(forward["status"], "failed")
            self.assertIn(image, forward["error"])
            self.assertEqual(reverse["status"], "failed")
            self.assertIn("did not export", reverse["error"])

    def test_native_report_keeps_smoke_and_capture_failures(self):
        lines = [
            "Native build stage: Run playback smoke",
            "Native playback stage: Prepare the device catalog",
            "Native smoke failed: Run playback smoke.",
            "Native build stage: Capture native workflow screenshots",
            "Native workflow stage: Select both LFOs",
            "Precondition failed: Selection fixture is still busy.",
            "Native workflow capture failed: App exited before confirming completion.",
        ]
        self.assertEqual(Evidence.native_capture_errors(lines, "Command exited with status 1."), [
            "Native smoke failed: Run playback smoke. Last playback step: Prepare the device catalog.",
            "Native workflow capture failed: App exited before confirming completion. Last capture step: Select both LFOs. "
            "Precondition failed: Selection fixture is still busy.",
        ])
        self.assertEqual(Evidence.native_capture_errors(
            ["Native build stage: Compile playback smoke"], "Command exited with status 1."),
            ["Compile playback smoke: Command exited with status 1."])

    def test_capture_reports_png_dimensions(self):
        with tempfile.TemporaryDirectory() as temp:
            evidence = Evidence(Path(temp))
            command = [
                sys.executable, "-c",
                "import os, pathlib, sys; "
                "pathlib.Path(os.environ['DAW_WORKFLOW_SCREENSHOTS'], 'window.png').write_bytes(bytes.fromhex(sys.argv[1])); "
                "print('SCREENSHOT window.png')",
                PIXEL_PNG.hex(),
            ]
            evidence.captures("native", "Native window", command, required=("window.png",))
            self.assertEqual(evidence.finish(), 0)
            self.assertEqual(evidence.results[-1]["screenshot_dimensions"], {
                "screenshots/native/window.png": (1, 1),
            })
            evidence.captures("editing-image", "Missing editing screenshot", command, required=("effects-lane-added.png",))
            self.assertEqual(evidence.results[-1]["status"], "failed")
            self.assertIn("effects-lane-added.png", evidence.results[-1]["error"])
            evidence.captures("editing-checks", "Missing editing results", command, editing=True)
            self.assertEqual(evidence.results[-1]["status"], "failed")
            self.assertEqual(evidence.results[-1]["editing"]["effects-add"], "failed")

    def test_unit_coverage_requires_the_same_planned_images_in_both_apps(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            evidence = Evidence(root)
            image = "units/effect-filter/default.png"
            index = root / "index.json"
            index.write_text(json.dumps([{"unit": "effect-filter", "label": "Filter",
                                          "cases": [{"image": image}]}]), encoding="utf-8")
            for app in ("egui", "native-macos"):
                evidence.results.append({
                    "name": app, "status": "passed", "logs": [],
                    "screenshots": [f"screenshots/{app}/{image}"] if app == "egui" else [],
                    "screenshot_dimensions": {f"screenshots/{app}/{image}": (1, 1)} if app == "egui" else {},
                })
            evidence.record_units(index, ("egui", "native-macos"))
            self.assertEqual(evidence.finish(), 1)
            self.assertEqual(evidence.results[-1]["name"], "native-macos unit screenshot coverage")
            self.assertIn(image, evidence.results[-1]["error"])
            self.assertTrue((root / "unit-states.json").is_file())

    def test_split_evidence_passes_the_egui_projects_to_native(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            exported = root / "exported"
            ci_logs = root / "ci"
            ci_logs.mkdir()
            github_output = root / "github-output"
            image = "units/effect-filter/default.png"
            captures = []
            commands = {}

            def capture(evidence, app, label, command, *, env, **_):
                captures.append(app)
                fixtures = Path(env["DAW_WORKFLOW_UNIT_FIXTURES"])
                if app == "egui":
                    self.assertEqual(command[:3], ["cargo", "nextest", "run"])
                    project = fixtures / "editor-viewports-egui"
                    project.mkdir(parents=True)
                    (project / "project.json").write_text("egui project", encoding="utf-8")
                    (fixtures / "index.json").write_text(json.dumps([
                        {"unit": "effect-filter", "label": "Filter", "cases": [{"image": image}]},
                    ]), encoding="utf-8")
                else:
                    self.assertIn("--playback", command)
                    self.assertEqual((fixtures / "editor-viewports-egui/project.json").read_text(), "egui project")
                    swift_manifest = Path(env["DAW_EDITOR_VIEWPORT_SWIFT_MANIFEST"])
                    self.assertFalse(swift_manifest.is_file())
                    self.assertNotEqual(swift_manifest.parent, fixtures)
                    swift_manifest.write_text("swift project", encoding="utf-8")
                evidence.results.append({
                    "name": label, "status": "passed", "logs": [], "screenshots": [f"screenshots/{app}/{image}"],
                    "screenshot_dimensions": {f"screenshots/{app}/{image}": (1, 1)},
                })

            def run(evidence, key, label, command, *, env=None):
                commands[key] = command
                if key == "runner-tests":
                    self.assertNotIn("GITHUB_OUTPUT", env)
                elif key == "swift-editor-handoff":
                    self.assertEqual(Path(env["DAW_EDITOR_VIEWPORT_SWIFT_MANIFEST"]).read_text(), "swift project")
                return True

            with patch("check_workflows.sys.platform", "darwin"), patch("check_workflows.display_scale", return_value=1), \
                 patch.object(Evidence, "captures", capture), patch.object(Evidence, "run", run), \
                 patch.dict("os.environ", {"GITHUB_OUTPUT": str(github_output)}):
                base = ["check_workflows.py", "--output-root", str(root)]
                with patch.dict("os.environ", {"DAW_WORKFLOW_CI_STEPS": '{"nextest_setup":{"outcome":"success"}}'}), \
                     patch.object(sys, "argv", base + ["--ci-logs", str(ci_logs), "--export-egui-fixtures", str(exported)]):
                    self.assertEqual(main(), 0)
                    self.assertEqual(captures, ["egui"])
                    self.assertNotIn("swift-editor-handoff", commands)
                stale_manifest = exported / "editor-viewports-swift.json"
                self.assertFalse(stale_manifest.exists())
                stale_manifest.write_text("stale Swift project", encoding="utf-8")
                with patch.object(sys, "argv", base + ["--native-fixtures", str(exported)]):
                    self.assertEqual(main(), 0)
                    self.assertEqual(captures, ["egui", "native-macos"])
                    self.assertIn("swift_project_restores_editor_viewports_in_egui", commands["swift-editor-handoff"])
                    self.assertNotIn("formatting", commands)
                self.assertEqual(stale_manifest.read_text(encoding="utf-8"), "stale Swift project")
            directories = [Path(line.removeprefix("directory=")) for line in github_output.read_text().splitlines()]
            self.assertEqual(len(directories), 2)
            self.assertTrue(all((directory / "report.json").is_file() for directory in directories))

    def test_macos_display_scale_and_fallback(self):
        with patch("check_workflows.sys.platform", "darwin"), \
             patch("check_workflows.subprocess.check_output", return_value="2\n") as probe:
            self.assertEqual(display_scale(), 2)
            probe.side_effect = OSError("no display")
            self.assertEqual(display_scale(), 1)


if __name__ == "__main__":
    unittest.main()
