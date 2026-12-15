"""Stage SoundDesk's private shared libraries from Ubuntu 24.04 packages."""

import argparse
from pathlib import Path
import re
import shutil
import subprocess


LIBRARIES = {
    "libasound2t64": ("libasound.so.2",),
    "libepoxy0": ("libepoxy.so.0",),
    "libgraphene-1.0-0": ("libgraphene-1.0.so.0",),
    "libgtk-4-1": ("libgtk-4.so.1",),
    "libssl3t64": ("libssl.so.3", "libcrypto.so.3"),
}
DATA_PACKAGES = ("libasound2-data", "libgtk-4-common")


def package_files(package):
    return [Path(name) for name in subprocess.check_output(
        ["dpkg-query", "-L", package], text=True
    ).splitlines()]


def bundle(destination, architecture, local):
    libraries = destination / "lib"
    libraries.mkdir()
    notices = destination / "licenses" / "ubuntu-runtime"
    notices.mkdir()
    sources = set()
    common_licenses = set()
    inventory = ["Ubuntu 24.04 runtime packages", ""]
    for package in (*LIBRARIES, *DATA_PACKAGES):
        sonames = LIBRARIES.get(package)
        installed_package = f"{package}:{architecture}" if sonames else package
        version, source, source_version = subprocess.check_output(
            ["dpkg-query", "-W", "-f=${Version}\t${source:Package}\t${source:Version}", installed_package],
            text=True,
        ).split("\t")
        files = package_files(installed_package)
        notice = Path("/usr/share/doc") / package / "copyright"
        shutil.copyfile(notice, notices / f"{package}-copyright")
        common_licenses.update(
            name.rstrip(".") for name in re.findall(
                r"/usr/share/common-licenses/([A-Za-z0-9.+-]+)", notice.read_text(encoding="utf-8")
            )
        )
        inventory.append(f"{package} {version}\tSource: {source} {source_version}")
        sources.add((source, source_version))
        if sonames:
            for soname in sonames:
                library, = (path for path in files if path.name == soname and path.is_file())
                shutil.copyfile(library, libraries / soname)
        elif package == "libgtk-4-common":
            schemas = destination / "share" / "glib-2.0" / "schemas"
            schemas.mkdir(parents=True)
            for schema in files:
                if schema.suffix == ".xml" and schema.parent == Path("/usr/share/glib-2.0/schemas"):
                    shutil.copyfile(schema, schemas / schema.name)
            subprocess.run(["glib-compile-schemas", "--strict", schemas], check=True)
            if not (schemas / "gschemas.compiled").is_file():
                raise ValueError("GTK settings schemas are missing")
        else:
            alsa_share = Path("/usr/share/alsa")
            for path in files:
                if path.is_relative_to(alsa_share) and path.is_file():
                    bundled = destination / "share" / "alsa" / path.relative_to(alsa_share)
                    bundled.parent.mkdir(parents=True, exist_ok=True)
                    shutil.copyfile(path, bundled)
    if not (destination / "share" / "alsa" / "alsa.conf").is_file():
        raise ValueError("ALSA configuration is missing")
    license_directory = notices / "common-licenses"
    license_directory.mkdir()
    for name in sorted(common_licenses):
        shutil.copyfile(Path("/usr/share/common-licenses") / name, license_directory / name)
    if not local:
        inventory.extend(["", "Matching Ubuntu source packages are in sources/."])
        for source, version in sorted(sources):
            directory = notices / "sources" / source
            directory.mkdir(parents=True, exist_ok=True)
            subprocess.run(
                ["apt-get", "source", "--download-only", "--only-source", f"{source}={version}"],
                cwd=directory, check=True,
            )
    (notices / "PACKAGES.txt").write_text("\n".join(inventory) + "\n", encoding="utf-8")

    executable = destination / "libexec" / "sounddesk"
    executable.parent.mkdir()
    (destination / "sounddesk").rename(executable)
    # RPATH applies to indirect dependencies without changing the environment
    # of programs started by SoundDesk. Keep the real ELF as /proc/self/exe.
    subprocess.run(
        ["patchelf", "--force-rpath", "--set-rpath", "$ORIGIN/../lib", executable], check=True,
    )
    shutil.copyfile(Path(__file__).with_name("launch_ubuntu_sounddesk.sh"), destination / "sounddesk")
    (destination / "sounddesk").chmod(0o755)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("destination", type=Path)
    parser.add_argument("architecture", choices=("amd64", "arm64"))
    parser.add_argument("--local", action="store_true")
    args = parser.parse_args()
    try:
        bundle(args.destination, args.architecture, args.local)
    except (OSError, ValueError, subprocess.SubprocessError) as error:
        parser.exit(1, f"Ubuntu runtime bundle: {error}\n")


if __name__ == "__main__":
    main()
