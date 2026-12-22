"""Run a disposable iPad simulator with a self-contained copy of the demo."""
import hashlib
import os
from pathlib import Path
import plistlib
import shutil
import subprocess
import tempfile
import time
import wave

ROOT = Path(__file__).resolve().parents[2]
os.environ.setdefault("DEVELOPER_DIR", "/Applications/Xcode.app/Contents/Developer")


def sim(*args):
    return subprocess.check_output(["xcrun", "simctl", *args], text=True, timeout=180).strip()


def main():
    output = Path(os.environ["DAW_WORKFLOW_SCREENSHOTS"]).resolve()
    if output.is_relative_to(ROOT):
        raise ValueError("Choose a screenshot directory outside the checkout")
    output.mkdir(parents=True, exist_ok=True)
    subprocess.run(["cargo", "build", "--locked", "-p", "daw-cli"], cwd=ROOT, check=True)
    derived = ROOT / "target/xcode-sim"
    subprocess.run(["xcodebuild", "-quiet", "-project", "SoundDesk.xcodeproj",
                    "-scheme", "SoundDesk iPadOS", "-destination", "generic/platform=iOS Simulator",
                    "-derivedDataPath", derived, "build"], cwd=ROOT, check=True)
    app = derived / "Build/Products/Debug-iphonesimulator/SoundDesk.app"
    with (app / "Info.plist").open("rb") as info:
        bundle = plistlib.load(info)["CFBundleIdentifier"]
    device = sim("create", "SoundDesk evidence", "iPad (A16)")

    def capture(name):
        sim("io", device, "screenshot", output / name)
        print("SCREENSHOT", name, flush=True)

    def wait_for_stage(name):
        for _ in range(120):
            if (docs / "failure").exists():
                capture("failure.png")
                raise RuntimeError((docs / "failure").read_text())
            if (docs / "stage").exists() and (docs / "stage").read_text() == name:
                break
            time.sleep(0.5)
        else:
            capture("timeout.png")
            raise RuntimeError(f"Editor failed to reach {name}")
    try:
        sim("boot", device)
        sim("bootstatus", device, "-b")
        sim("install", device, app)
        home = Path(sim("get_app_container", device, bundle, "data"))
        demo = home / "Documents/WorkflowDemo"
        with tempfile.TemporaryDirectory() as scratch:
            root = Path(scratch)
            shutil.copytree(ROOT / "examples/demo", root / "demo")
            shutil.copytree(ROOT / "examples/audio", root / "audio")
            cli = [ROOT / "target/debug/daw-cli", "--project", root / "demo"]
            subprocess.run([*cli, "project.source.collect"], check=True)
            reference = root / "desktop.wav"
            subprocess.run([*cli, "project.export.mix", "--output", reference], check=True)
            expected = hashlib.sha256(reference.read_bytes()).digest()
            shutil.copytree(root / "demo", demo)
        sim("launch", device, bundle, "--workflow-demo")
        docs = home / "Documents"
        for name in (
            "timeline", "project-settings", "export-settings", "app-settings", "app-settings-audio",
            "app-settings-midi", "app-settings-recording", "mixer", "history-undone",
            "history-redone", "toolbar-save", "instrument", "mixer-inputs", "mixer-resize-before",
            "mixer-resize-after", "timeline-track-height-42", "timeline-track-height-22",
            "timeline-group-gutter-before", "timeline-group-gutter-hold", "timeline-group-gutter-outside",
            "timeline-group-gutter-enter", "timeline-group-gutter-leave",
            "daw.drive-v2", "daw.multiband-eq",
            "daw.harmonic-lift", "multiband-compressor-nine-bands", "timeline-clip-options",
            "timeline-audio-editor", "mixer-effect-stack", "timeline-midi-editor",
            "timeline-midi-editor-playhead-preview", "timeline-midi-editor-selecting", "timeline-midi-editor-pinched",
            "timeline-midi-editor-panned", "piano-viewport-reopened", "piano-viewport-returned",
            "catalog-effects-drag", "catalog-chords-drag",
            "catalog-sources-drag", "catalog-components-lift", "catalog-components-drag",
            "timeline-clip-move-before", "timeline-clip-move-preview", "timeline-clip-move-pending", "timeline-clip-move-committed",
            "timeline-touch-before", "timeline-touch-selecting", "timeline-touch-pinched", "timeline-touch-panned",
            "audio-viewport-before", "audio-viewport-reopened", "audio-viewport-returned",
            "beat-viewport-before", "beat-viewport-reopened", "beat-viewport-returned",
            "export",
        ):
            wait_for_stage(name)
            if name == "export":
                time.sleep(6)
            capture(name + ".png")
            (docs / (name + ".done")).touch()
        wide = "timeline-landscape.png"
        shutil.copyfile(docs / wide, output / wide)
        print("SCREENSHOT", wide, flush=True)
        if not (docs / "Saved Demo/project.json").is_file():
            raise RuntimeError("Save As failed")
        mix = docs / "Demo.wav"
        with wave.open(str(mix)) as wav:
            if (wav.getnchannels(), wav.getframerate(), wav.getsampwidth()) != (2, 48000, 3):
                raise ValueError("Unexpected demo mix format")
            if not any(wav.readframes(wav.getnframes())):
                raise ValueError("Silent demo mix")
        if hashlib.sha256(mix.read_bytes()).digest() != expected:
            raise ValueError("Simulator mix differs from the desktop CLI export")
        print("Matching demo WAV SHA-256", expected.hex())
        sim("terminate", device, bundle)
        sim("launch", device, bundle, "--workflow-open-recent")
        for _ in range(120):
            if (docs / "failure").exists():
                raise RuntimeError((docs / "failure").read_text())
            if (docs / "recent-reopen-verified").exists():
                break
            time.sleep(0.5)
        else:
            raise RuntimeError("Open recent verification did not finish")
        print("Reopened the saved project from Open recent after relaunch", flush=True)
        sim("terminate", device, bundle)
        # Reopen a copy at a new path so the app must read the project display.
        shutil.copytree(docs / "Saved Demo", docs / "Reopened Demo")
        sim("launch", device, bundle, "--workflow-demo", "--workflow-editor-reopen")
        for editor in ("audio", "midi", "beat"):
            name = f"{editor}-viewport-project-reopened"
            wait_for_stage(name)
            capture(name + ".png")
            (docs / (name + ".done")).touch()
        for _ in range(120):
            if (docs / "failure").exists():
                raise RuntimeError((docs / "failure").read_text())
            if (docs / "editor-reopen-verified").exists():
                break
            time.sleep(0.5)
        else:
            raise RuntimeError("Project reopen verification did not finish")
        if fixtures := os.environ.get("DAW_WORKFLOW_UNIT_FIXTURES"):
            sim("terminate", device, bundle)
            shutil.rmtree(demo)
            shutil.copytree(Path(fixtures) / "arrangement-borders", demo)
            for name in ("stage", "timeline.done", wide):
                (docs / name).unlink()
            sim("launch", device, bundle, "--workflow-demo")
            wait_for_stage("timeline")
            (docs / "timeline.done").touch()
            wait_for_stage("project-settings")
            arrangement = "timeline-arrangement-borders.png"
            shutil.copyfile(docs / wide, output / arrangement)
            print("SCREENSHOT", arrangement, flush=True)
    finally:
        sim("delete", device)


if __name__ == "__main__":
    main()
