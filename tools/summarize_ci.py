"""Write a CI job summary and link to command logs, including failed jobs."""

import json
import os
from pathlib import Path
import re


def main():
    steps = json.loads(os.environ.get("CI_STEP_RESULTS", "{}"))
    labels = {
        "checkout": "Checkout",
        "setup": "Native build setup",
        "nextest_setup": "Nextest setup",
        "formatting": "Formatting",
        "clippy": "Clippy",
        "tests": "Workspace tests (Nextest)",
        "au_registration": "Native Audio Unit registration",
        "doctests": "Workspace doctests",
        "native_effect_monitoring": "Native Preview effect monitoring",
        "gtk_window": "Linux GTK window modes",
        "plugin_hosting": "External plugin hosting",
        "cli": "Headless CLI",
        "workflow_evidence": "Workflow evidence",
        "windows_package": "Windows build and package",
        "macos_package": "macOS build and package",
        "macos_native_package": "macOS Native Preview build and package",
        "appimage_setup": "Linux package tools and sources",
        "linux_package": "Linux tarball, AppImage, and Flatpak packaging",
        "linux_package_smoke": "Ubuntu tarball and AppImage launch",
        "windows_artifact": "Windows artifact upload",
        "macos_artifact": "macOS artifact upload",
        "macos_native_artifact": "macOS Native Preview artifact upload",
        "linux_artifact": "Linux tarball artifact upload",
        "appimage_artifact": "Linux AppImage artifact upload",
        "flatpak_smoke": "Flatpak install and launch",
        "flatpak_artifact": "Linux Flatpak artifact upload",
        "plugin_packaging_tests": "Plugin packaging tests",
        "plugin_build": "Plugin release build",
        "plugin_tests": "Native plugin tests",
        "plugin_package": "Plugin preview packaging",
        "clap_artifact": "CLAP artifact upload",
        "vst3_artifact": "VST3 artifact upload",
        "plugin_checksums": "Plugin checksum upload",
        "logs": "Log upload",
    }
    lines = [
        f"## {os.environ.get('CI_JOB_LABEL', 'CI job')}",
        f"Result: {os.environ.get('CI_JOB_STATUS', 'unknown')}",
        "", "| Step | Result |", "| --- | --- |",
    ]
    for step, label in labels.items():
        if step in steps:
            lines.append(f"| {label} | {steps[step].get('outcome', 'unknown')} |")
    artifact_url = steps.get("logs", {}).get("outputs", {}).get("artifact-url")
    if artifact_url:
        lines.extend(["", f"[Download command logs]({artifact_url})"])
    evidence_url = steps.get("workflow_evidence_artifact", {}).get("outputs", {}).get("artifact-url")
    if evidence_url:
        lines.extend(["", f"[Download workflow reports and screenshots]({evidence_url})"])
    downloads = {
        'windows_artifact': 'Windows ZIP',
        'macos_artifact': 'macOS disk image',
        'macos_native_artifact': 'macOS Native Preview disk image',
        'linux_artifact': 'Linux tarball',
        'appimage_artifact': 'Linux AppImage',
        'flatpak_artifact': 'Linux Flatpak',
    }
    for step, package in downloads.items():
        url = steps.get(step, {}).get('outputs', {}).get('artifact-url')
        if url:
            lines.extend(['', f'[Download {package} with corresponding source]({url})',
                          'The package includes SOURCE-ACCESS.txt and SoundDesk-source.zip. macOS keeps them in Contents/Resources inside the app bundle.'])
    lines.extend(["", f"Raw runner logs: `gh run view {os.environ.get('GITHUB_RUN_ID', 'RUN_ID')} --log`."])

    if any(step.get("outcome") == "failure" for step in steps.values()):
        # Keep the summary small; the artifact retains the complete command output.
        logs = sorted(Path("work/ci-logs").glob("*.log"), key=lambda path: path.stat().st_mtime)
        if logs:
            log = logs[-1]
            text = log.read_text(encoding="utf-8-sig", errors="replace")
            text = re.sub(r"(?:\x1b|\^\[)\[[0-9;]*[a-zA-Z]", "", text)
            tail = "\n".join(text.splitlines()[-30:])[-12000:]
            lines.extend(["", f"Last command output ({log.name}):", ""])
            lines.extend("    " + line for line in tail.splitlines())
    summary = "\n".join(lines) + "\n"
    destination = os.environ.get("GITHUB_STEP_SUMMARY")
    if destination:
        with Path(destination).open("a", encoding="utf-8") as output:
            output.write(summary)
    else:
        print(summary, end="")


if __name__ == "__main__":
    main()
