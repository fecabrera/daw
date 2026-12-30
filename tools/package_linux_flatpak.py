"""Package the native Linux release executable as a Flatpak bundle."""

import argparse
import json
from pathlib import Path
import shutil
import subprocess

from package_sources import write_receipt


APP_ID = "org.daw.DAW"
RUNTIME = "org.gnome.Platform"
SDK = "org.gnome.Sdk"
RUNTIME_BRANCH = "51"
APP_BRANCH = "stable"
FLATHUB = "https://dl.flathub.org/repo/flathub.flatpakrepo"


def bundle(package, executable, output, arch):
    app = output.parent / "SoundDesk.Flatpak"
    repository = output.parent / "flatpak-repo"
    files = app / "files"
    binary = files / "bin" / "sounddesk"
    binary.parent.mkdir(parents=True)
    # The native build already produced the executable. Export this payload
    # without downloading a build SDK.
    (app / "metadata").write_text(
        f"[Application]\nname={APP_ID}\n"
        f"runtime={RUNTIME}/{arch}/{RUNTIME_BRANCH}\n"
        f"sdk={SDK}/{arch}/{RUNTIME_BRANCH}\n",
        encoding="utf-8",
    )
    shutil.copyfile(executable, binary)
    binary.chmod(0o755)
    share = files / "share"
    shutil.copytree(package / "share" / "applications", share / "applications")
    shutil.copytree(
        package / "share" / "icons", share / "icons", ignore=shutil.ignore_patterns("scalable"),
    )
    metainfo = share / "metainfo" / f"{APP_ID}.metainfo.xml"
    metainfo.parent.mkdir()
    shutil.copyfile(Path(__file__).with_name("flatpak") / metainfo.name, metainfo)
    subprocess.run(["appstreamcli", "validate", "--no-net", metainfo], check=True)

    docs = share / "doc" / "sounddesk"
    licenses = docs / "licenses"
    licenses.mkdir(parents=True)
    subprocess.run(["sh", "tools/copy_desktop_notices.sh", licenses], check=True)
    for name in ("LICENSE.txt", "VERSION.txt"):
        shutil.copyfile(package / name, docs / name)
    local_marker = package / "LOCAL-BUILD.txt"
    if local_marker.is_file():
        shutil.copyfile(local_marker, docs / local_marker.name)
    else:
        receipt = json.loads((package / "source-manifest.json").read_text(encoding="utf-8"))
        archive = docs / "SoundDesk-source.zip"
        shutil.copyfile(package / archive.name, archive)
        write_receipt(docs, binary, archive, receipt["revision"], receipt["profile"])

    subprocess.run(
        [
            "flatpak", "build-finish", "--command=sounddesk",
            "--socket=wayland", "--socket=fallback-x11", "--share=ipc", "--share=network", "--device=dri",
            "--socket=pulseaudio", "--filesystem=home", app,
        ],
        check=True,
    )
    subprocess.run(
        ["flatpak", "build-export", f"--arch={arch}", repository, app, APP_BRANCH], check=True,
    )
    subprocess.run(
        [
            "flatpak", "build-bundle", f"--arch={arch}", f"--runtime-repo={FLATHUB}",
            repository, output, APP_ID, APP_BRANCH,
        ],
        check=True,
    )


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--arch", required=True, choices=("x86_64", "aarch64"))
    parser.add_argument("package", type=Path, help="staged SoundDesk package")
    parser.add_argument("executable", type=Path, help="original native executable")
    parser.add_argument("output", type=Path, help="Flatpak bundle path")
    args = parser.parse_args()
    try:
        bundle(args.package, args.executable, args.output, args.arch)
    except (OSError, ValueError, subprocess.SubprocessError) as error:
        parser.exit(1, f"Flatpak package: {error}\n")


if __name__ == "__main__":
    main()
