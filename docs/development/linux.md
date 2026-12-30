# Linux

[Development guides](README.md)

Run commands from the repository root.

## Prerequisites

Install Rust through Rustup, a C++ compiler, CMake, Clang/libclang, GTK 4.8 or newer development libraries, ALSA development libraries, pkg-config, and OpenSSL development headers (for build-time runtime downloads). File dialogs use the XDG Desktop Portal service and the D-Bus client library (`libdbus-1.so.3`). Package names depend on your distribution.

## Build and run the desktop app

```sh
cargo build -p daw-desktop
cargo run -p daw-desktop
```

The Linux desktop uses GTK with OpenGL 3.3. Under **Settings > Appearance > Titlebar**, choose **Custom** for actual GTK window buttons alongside the application menu, project title, and transport toolbar. Choose **Native** for the regular titlebar above the app toolbar. Fresh preferences select Custom; saved choices are retained. Both modes are available on Wayland and X11.

Application Settings opens in a separate GTK window. Its model and plugin
folder choosers use GTK and attach to that window.

Use `linux-arm64` in place of `linux-x64` in the AppImage and Flatpak commands on ARM64.

## Run the tarball

Download `SoundDesk-linux-arm64.tar.gz` for ARM64 or `SoundDesk-linux-x64.tar.gz` for x64 from the [GitHub Actions build](ci.md#download-packages),
extract it, and run `SoundDesk/sounddesk`. Keep the extracted directory together.
The tarball and AppImage target Ubuntu 24.04 Desktop. Both include GTK, ALSA, and OpenSSL
and use the system's graphics drivers and desktop services. The tarball launcher
and the AppImage's extract-and-run mode passed the GTK smoke test under Xvfb on
Ubuntu 24.04. Launch on a clean Ubuntu 24.04 Desktop installation remains
unverified.

## Package a local tarball

Create a local portable tarball from the current files without committing:

```sh
sh tools/package_linux.sh debug --local
sh tools/package_linux.sh release --local
```

Omitting the profile selects `debug`; `--local` may appear before or after the
profile. Local archives include icons, runtime requirements and license notices,
plus `SoundDesk/LOCAL-BUILD.txt`. They omit the corresponding-source archive, access
notice and manifest and are for local development. For distribution, omit
`--local`: `sh tools/package_linux.sh release`.

The archive is `target/<profile>/SoundDesk-linux-x64.tar.gz` on x64 or
`SoundDesk-linux-arm64.tar.gz` on ARM64. Local and distribution builds use the
same output path. The packager finishes preparing every requested format before
it starts replacing the output files. If a replacement fails, earlier
replacements stay in place. Extract the tarball and run `SoundDesk/sounddesk`.
Keep the extracted directory together. The archive preserves executable
permissions and includes dependency notices.

On Ubuntu 24.04, install `patchelf` and the build prerequisites before packaging.
For distribution builds, enable the corresponding Ubuntu source repositories
(`deb-src`) so the packager can download the source that matches each bundled
library. Builds on other Linux distributions use their host's GTK, ALSA, and OpenSSL.

The archive includes `VERSION.txt` beside `sounddesk`.

## Run the AppImage

Download `SoundDesk-linux-x64.AppImage` from the [GitHub Actions build](ci.md#download-packages).
Mark the file executable and launch it in extract-and-run mode.

```sh
chmod +x SoundDesk-linux-x64.AppImage
./SoundDesk-linux-x64.AppImage --appimage-extract-and-run
```

The AppImage contains the SoundDesk executable, icons, licenses, and distribution
source archive. It includes the same runtime libraries as the tarball.
Extract-and-run needs enough temporary storage for the full unpacked AppImage,
including its source archive. The temporary filesystem must allow programs to
run. If it does not meet these requirements, [run the tarball](#run-the-tarball)
from a suitable location. Direct launch through FUSE remains unverified.

To build both packages locally on x64 or ARM64, install `desktop-file-utils`. Download
the pinned AppImage tools to a directory of your choice and pass its absolute
path to the packager.

```sh
sh tools/setup_linux_appimage.sh "$PWD/work/appimage"
SOUNDDESK_APPIMAGE_TOOLS="$PWD/work/appimage" sh tools/package_linux.sh release --local
```

Find the AppImage beside the tarball in `target/release/`.

To rebuild the AppImage launcher with a modified libfuse, extract the AppImage
with `--appimage-extract` and open `squashfs-root/licenses/appimage-runtime/RELINK.md`.
The [relink guide](../../tools/appimage/RELINK.md) uses the source archives in
that directory. Building and launching with modified libfuse remains unverified.

## Install the Flatpak

Download `SoundDesk-linux-x64.flatpak` from the [GitHub Actions build](ci.md#download-packages).
With Flatpak installed, add Flathub for the GNOME runtime, then install and run
SoundDesk.

```sh
flatpak remote-add --user --if-not-exists flathub https://dl.flathub.org/repo/flathub.flatpakrepo
flatpak install --user ./SoundDesk-linux-x64.flatpak
flatpak run org.daw.DAW
```

The first installation downloads the GNOME 51 runtime if needed. SoundDesk
keeps its Flatpak settings in `~/.var/app/org.daw.DAW`. It can access your home
folder for projects and linked audio. See [Install Linux plugins for Flatpak](../plugins.md#install-linux-plugins-for-flatpak)
for plugin locations. SoundDesk uses the desktop audio service for playback
and recording and ALSA for MIDI. Physical audio and MIDI device checks remain
open. The distribution source archive and license notices are under
`/app/share/doc/sounddesk` inside the installed Flatpak.

### Update the Flatpak

Close SoundDesk and download a newer `SoundDesk-linux-x64.flatpak` from the
[GitHub Actions build](ci.md#download-packages). From the download directory,
replace the installed app with the new bundle.

```sh
flatpak install --user --bundle --reinstall ./SoundDesk-linux-x64.flatpak
```

Update the GNOME 51 runtime separately through Flathub.

```sh
flatpak update --user org.gnome.Platform//51
```

### Build a local Flatpak

To build the bundle locally on Ubuntu 24.04 x64 or ARM64, install `flatpak` and
`appstream` alongside the prerequisites for [local packaging](#package-a-local-tarball).

```sh
SOUNDDESK_BUILD_FLATPAK=1 sh tools/package_linux.sh release --local
```

Find the bundle at `target/release/SoundDesk-linux-x64.flatpak`.

## Distribution verification

Desktop downloads also contain the exact [corresponding source and relinking
materials](README.md#corresponding-source-in-desktop-packages). Distribution packaging requires
a clean committed tracked tree. Keep `SOURCE-ACCESS.txt`, `source-manifest.json`
and `SoundDesk-source.zip` with the binary and licenses. See the linked source guide
for their locations in macOS packages. The source archive includes tracked repository demo
fixtures, but excludes untracked user data and build caches.
The Ubuntu packages also keep the bundled libraries' versions, licenses, and
matching source files under `licenses/ubuntu-runtime`.
In the Ubuntu tarball and extracted AppImage, the source archive and receipt
sit beside the `sounddesk` launcher. Resolve `binary_path` in
`source-manifest.json` relative to the manifest directory. It points to
`libexec/sounddesk`, the executable the receipt verifies.

## Application launcher

The app uses a graphite waveform on a rounded lime background. The archive also
includes a desktop entry and icons for a desktop launcher. After extracting it,
run these commands from the extracted `SoundDesk` directory to install for your user:

```sh
mkdir -p "$HOME/.local/bin" "$HOME/.local/share/applications" "$HOME/.local/share/icons"
ln -sfn "$PWD/sounddesk" "$HOME/.local/bin/sounddesk"
cp share/applications/org.daw.DAW.desktop "$HOME/.local/share/applications/"
cp -R share/icons/hicolor "$HOME/.local/share/icons/"
```

Ensure `$HOME/.local/bin` is on your command search path. Keep the extracted
package at the same path as long as you use the launcher. The running app embeds its window
icon; desktop-shell launcher integration requires the installed desktop entry
and icons. Some desktops refresh their launcher cache only after signing in again.

## Regenerate the app icon

The waveform shape comes from `crates/ui/assets/app-icon/SoundDesk.icon/Assets/Waveform.svg`.
Linux and Windows use the default colors from
`crates/ui/assets/app-icon/SoundDesk.icon/icon.json`.
Install `rsvg-convert` from librsvg and
`glib-compile-resources` from GLib, then run from the repository root:

```sh
python3 tools/export_app_icons.py --platform linux
```

This regenerates the scalable SVG, PNG sizes and embedded icon resource. Rebuild
the app and package to use them. Repeat the launcher installation steps above
to update installed icons. Use `--platform desktop` to regenerate Windows too.

## Saved preferences and window checks

The first GTK startup carries over existing application preferences, including
selected audio devices and titlebar mode. If no previous application preferences
exist, it uses choices from the former GTK trial when available. Older preference
files remain unchanged. Window size, maximized state and fullscreen state are
retained across restarts.

Run the native window check without opening a project or changing preferences:

```sh
cargo run -p daw-desktop -- --smoke-test
```

The Linux host currently has limited screen-reader support for the egui content,
full input-method composition, image clipboard support and additional windows.
GTK window buttons retain their toolkit accessibility. Device playback and
fractional scaling need native verification on the target desktop.

See the [GTK host specification](../../specs/architecture/linux-gtk-titlebar.md)
for implementation details and validation commands.
