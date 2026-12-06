# Windows and Linux desktop packaging

## Distribution and local modes

Distribution mode remains the default. It checks the clean committed tracked
tree before building, then includes the source archive, manifest and access
notice through `tools/package_sources.py`.

Local mode builds the current working tree without checking Git state or
vendoring source dependencies. It adds `SoundDesk/LOCAL-BUILD.txt` and omits
`SoundDesk-source.zip`, `source-manifest.json` and `SOURCE-ACCESS.txt`. It retains the
executable, project license, dependency notices and platform resources. It does
not commit, modify the index or collect user data.

## Linux inputs and outputs

Linux accepts `tools/package_linux.sh [debug|release] [--local]`. The profile
defaults to debug and the flag can precede or follow it. Reject unknown
arguments and duplicate profiles with exit code 2 before building. The native
host check remains required. The build helper overrides Cargo target-directory
and target settings and validates the native executable. Both modes produce
`SoundDesk-linux-<arch>.tar.gz`, with `SoundDesk/sounddesk`, runtime requirements,
the SoundDesk desktop entry, and hicolor icons. The desktop ID stays stable.

Ubuntu 24.04 packages copy the native GTK, Graphene, Epoxy and ALSA shared
libraries into `lib/` and copy the GTK schemas and ALSA data into `share/`. The
root `sounddesk` launcher preserves arguments and the working directory. It
resolves symbolic links to find those resources and executes
`libexec/sounddesk`. The ELF runtime search path resolves direct and indirect
packaged libraries, including when the app launches its own embedded plugin
scanner. The source receipt hashes `libexec/sounddesk`. Other Linux build hosts
retain the native binary at `sounddesk`.

Keep the package versions and Ubuntu copyright files under
`licenses/ubuntu-runtime`. Distribution builds also include each exact Ubuntu
source package from signed APT source indexes. The host supplies the loader,
C/C++ runtime, remaining Ubuntu desktop libraries, graphics drivers, D-Bus and
desktop services. The shipped launcher never installs system packages.

On x64, setting `SOUNDDESK_APPIMAGE_TOOLS` to the directory prepared by
`tools/setup_linux_appimage.sh` also produces `SoundDesk-linux-x64.AppImage`.
Both formats use the same executable and staged SoundDesk files. The AppImage
adds a root launcher that forwards arguments and preserves the working
directory, a desktop entry and icon link, and the embedded runtime's notices
and source materials under `licenses/appimage-runtime`. The setup script verifies the pinned tool, runtime, and source
downloads by SHA-256.

The Linux x64 build job uploads each format separately. It runs the GTK smoke
test for the tarball and AppImage under Xvfb in an Ubuntu 24.04 container after removing the
packages that provide the bundled runtime files. It uses extract-and-run for
the AppImage.

On x64, setting `SOUNDDESK_BUILD_FLATPAK=1` also produces
`SoundDesk-linux-x64.flatpak`. The Flatpak uses the original native build at
`/app/bin/sounddesk` and the GNOME 51 runtime from Flathub. Use
`org.daw.DAW` for the application ID, desktop entry, metainfo, and icon.
The distribution package reuses the same SoundDesk source archive and writes
a receipt for the executable inside the Flatpak. Keep both with the project
license, dependency notices, and version marker under `/app/share/doc/sounddesk`.

The Flatpak allows Wayland, X11 fallback, graphics acceleration, audio and MIDI
through the PulseAudio permission, and home folder access for existing projects,
linked audio and user plugins. File selection can use the desktop portal.
Before upload, Linux CI installs the bundle and its runtime in a temporary
user installation and runs the GTK smoke test inside the Flatpak sandbox.

## Windows inputs and outputs

Windows accepts `tools/package_windows.ps1 [debug|release] --local` and the
standard `-Local` spelling. The switch's `-local` alias handles `powershell.exe
-File`; positional normalization also handles direct PowerShell calls with
`--local`. Preserve debug/release validation and reject extra profiles or unknown
arguments before building. Keep PowerShell 5.1 compatibility. Local mode does
not invoke the Python source-packaging helper.
Cargo still reports the executable path; the archive is placed beside it,
including configured target-directory paths. Package `SoundDesk/SoundDesk.exe`
inside `SoundDesk.zip`. The executable's version resource identifies SoundDesk
in Windows file properties.

Resolve the reported executable to its filesystem provider path before .NET I/O.
Build ZIP entry names by walking the staged directory tree from the explicit
`SoundDesk/` prefix and appending each item's name with `/`. Do not slice absolute
paths by character offsets: provider aliases, short paths and normalized paths
can have different representations. Preserve literal spaces, Unicode, `%` and
`#` in entry names. Keep PowerShell 5.1 compatibility and validate the executable,
local marker and dependency-notice hashes inside the archive.

## Staging and publication

Both modes build in fresh staging directories. Staging failures preserve all
previous output files. Fresh staging excludes stale distribution metadata from
local packages and excludes the local marker from distributions.

Linux stages and validates every requested format before replacing the output
files one at a time. If a replacement fails, earlier replacements stay in place
and later files keep their previous contents. CI skips package uploads when
the packaging step fails. Windows replaces or moves its single ZIP. The
packagers remove the staging directories after success or failure.

## Verification

POSIX fixtures cover both Linux modes, contents, native-target selection and
preservation of existing artifacts when staging fails. PowerShell fixtures
exercise the Windows script with fake Cargo output, a source helper that fails
if called locally, argument spellings, profiles, notices, omitted source
metadata and failure preservation. PowerShell fixtures on macOS do not replace
native Windows PowerShell 5.1/MSVC checks.
