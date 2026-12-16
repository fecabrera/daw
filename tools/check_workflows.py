"""Run SoundDesk regression checks and collect evidence outside the checkout."""

import argparse
import datetime
import json
import os
from pathlib import Path
import platform
import re
import shutil
import subprocess
import sys
import tempfile
import time


ROOT = Path(__file__).resolve().parents[1]
REGISTRATION_TEST = "native_audio_component_registration_and_host_calls"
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


def is_png(path):
    if not path.is_file():
        return False
    with path.open("rb") as image:
        return image.read(8) == b"\x89PNG\r\n\x1a\n"


class Evidence:
    def __init__(self, output):
        self.output = output
        self.results = []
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

    def captures(self, name, label, command, *, env=None):
        directory = self.screenshots / name
        directory.mkdir()
        env = {**(env or os.environ), "DAW_WORKFLOW_SCREENSHOTS": str(directory)}
        self.run(name, label, command, env=env)
        result = self.results[-1]
        images = sorted(directory.glob("*.png"))
        result["screenshots"] = [self.relative(path) for path in images]
        log = (self.output / result["logs"][0]).read_text(encoding="utf-8", errors="replace")
        lines = (ANSI_ESCAPE.sub("", line).strip() for line in log.splitlines())
        expected = {line.partition(" ")[2] for line in lines if line.startswith("SCREENSHOT ")}
        valid = {path.name for path in images if is_png(path)}
        if not expected or expected != valid or len(valid) != len(images):
            result["status"] = "failed"
            result["error"] = "Screenshot receipts are missing or do not match the PNG files."
            print(result["error"], flush=True)

    def record_gtk(self, directory, result):
        output = self.screenshots / "gtk"
        output.mkdir()
        result["screenshots"] = []
        for name in ("native.png", "custom.png"):
            source = directory / name
            if is_png(source):
                destination = output / name
                shutil.copyfile(source, destination)
                result["screenshots"].append(self.relative(destination))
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
        lines += ["", "## Screenshots", ""]
        for result in self.results:
            for path in result.get("screenshots", []):
                lines.append(f"- [{Path(path).stem}]({path})")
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
    "Egui screenshots render the application controls offscreen. Native Preview screenshots are macOS-only and cover the views named in the report.",
]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output-root", type=Path, default=Path(tempfile.gettempdir()))
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--screenshots-only", action="store_true", help="rerun the screenshot scenarios only")
    mode.add_argument("--ci-logs", type=Path, help="reuse platform CI checks from DAW_WORKFLOW_CI_STEPS and this log directory")
    args = parser.parse_args()
    parent = args.output_root.resolve()
    if parent.is_relative_to(ROOT):
        parser.error("choose an output root outside the checkout")
    ci_steps = json.loads(os.environ["DAW_WORKFLOW_CI_STEPS"]) if args.ci_logs else None
    parent.mkdir(parents=True, exist_ok=True)
    evidence = Evidence(Path(tempfile.mkdtemp(prefix="sounddesk-workflows-", dir=parent)))
    if github_output := os.environ.get("GITHUB_OUTPUT"):
        with open(github_output, "a", encoding="utf-8") as output:
            print(f"directory={evidence.output}", file=output)
    evidence.run("runner-tests", "Workflow evidence runner tests",
                 [sys.executable, "-B", "-m", "unittest", "discover", "-s", "tools", "-p", "test_check_workflows.py"])
    with tempfile.TemporaryDirectory(prefix="scratch-", dir=evidence.output) as scratch:
        # Keep DAW settings and test fixtures away from the user's normal profile.
        local = str(Path(scratch) / "settings")
        capture_env = {**os.environ, "TEMP": scratch, "TMP": scratch, "TMPDIR": scratch,
                       "XDG_CONFIG_HOME": local, "XDG_DATA_HOME": local, "XDG_STATE_HOME": local,
                       "APPDATA": local, "LOCALAPPDATA": local}
        if args.ci_logs:
            evidence.import_ci(ci_steps, args.ci_logs)
            if ci_steps.get("gtk_window", {}).get("outcome") == "success":
                result = next(check for check in evidence.results if check["name"] == CI_CHECKS["gtk_window"][0])
                evidence.record_gtk(Path(os.environ["DAW_GTK_SMOKE_SCREENSHOTS"]), result)
        elif not args.screenshots_only:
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
        evidence.captures("egui", "egui workflow screenshots", egui, env=capture_env)
        if sys.platform == "darwin":
            xcode = Path("/Applications/Xcode.app/Contents/Developer")
            native_env = dict(capture_env)
            selected = Path(native_env.get("DEVELOPER_DIR", ""))
            if xcode.is_dir() and (not selected.is_absolute() or selected.name == "CommandLineTools"):
                native_env["DEVELOPER_DIR"] = str(xcode)
            native = ["sh", ROOT / "apps/macos/build.sh", "--workflow-evidence"]
            if not args.screenshots_only:
                native.append("--playback")
            label = "Native Preview project and playback evidence" if not args.screenshots_only else "Native Preview project and screenshots"
            evidence.captures("native-macos", label, native, env=native_env)
    return evidence.finish()


if __name__ == "__main__":
    sys.exit(main())
