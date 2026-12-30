# GitHub Actions builds

[Development guides](README.md)

The [Test and build workflow](../../.github/workflows/build-and-test.yml) and [Build plugins workflow](../../.github/workflows/plugins.yml) run automatically on pushes to `main` and pull requests that target `main`. You can also run either workflow manually from GitHub Actions.

**Test and build** calls the [platform workflow](../../.github/workflows/platform.yml) separately for Windows x64, macOS arm64, Linux x64, and Linux arm64. Tests run formatting, strict workspace/all-target Clippy, workspace tests, the headless CLI smoke checks, and egui evidence with the pinned Rust toolchain and locked dependencies. On macOS, **Swift evidence** runs on a separate worker once Test passes. The macOS Build job requires both results. Windows and Linux Build jobs require their own Test result. Build packages release binaries on a fresh worker and uploads artifacts retained for 14 days. All jobs use the same [native build setup action](../../.github/actions/setup-build/action.yml).

## Test and build jobs

Nextest 0.9.152 runs workspace unit and integration tests on all four targets.
Cargo runs workspace doctests in a separate step. On Apple Silicon, a separate
Nextest step runs the native Audio Unit registration tests serially. Each step
has its own log. Workspace tests use the Cargo test profile at optimization level
1 with debug assertions and integer overflow checks enabled. Release validation
follows the [repository validation instructions](repository-instructions/build-and-validation-workflow.md#validation).

The headless CLI smoke check reuses the debug CLI from the plugin-hosting build
on all four targets. Linux test jobs use line-table debug information for
the Cargo dev and test profiles and disable incremental compilation to save disk
space. The Linux test log artifact includes `disk-usage.log` with free space
and build directory sizes at several stages of the job.

## Download packages

| Platform | Runner | Download |
| --- | --- | --- |
| Windows x64 | `windows-2025` | `SoundDesk-windows-x64`: portable `SoundDesk.exe`, project license, and dependency notices |
| macOS Apple Silicon | `xcode-27` | `SoundDesk-macos-arm64.dmg` and `SoundDesk-Native-macos-arm64.dmg` |
| Linux x64 | `ubuntu-24.04` | `SoundDesk-linux-x64.tar.gz`, `SoundDesk-linux-x64.AppImage`, and `SoundDesk-linux-x64.flatpak` |
| Linux arm64 | `ubuntu-24.04-arm` | `SoundDesk-linux-arm64.tar.gz`, `SoundDesk-linux-arm64.AppImage`, and `SoundDesk-linux-arm64.flatpak` |

Download artifacts from the workflow run's summary. Windows downloads as a portable ZIP containing the executable and licenses. The macOS disk images and Linux packages upload directly as files. Both macOS apps are ad-hoc signed. The CI packages ship without a trusted publisher signature or macOS notarization. The macOS worker packages Apple Silicon and cross-checks Intel targets with Cargo. Native Preview requires macOS 26 or later.

The Linux tarball and AppImage include GTK, ALSA, and OpenSSL libraries for Ubuntu 24.04 Desktop. Before upload, the Linux build checks the OpenSSL payload and launches both packages under Xvfb in an Ubuntu 24.04 container with the bundled GTK and ALSA libraries' system copies removed. It launches the AppImage in extract-and-run mode. The Linux build also installs the Flatpak in a temporary user installation and runs the same launch check inside its sandbox. See the [Linux launch instructions](linux.md#run-the-tarball) and [Flatpak installation instructions](linux.md#install-the-flatpak). Native desktop interaction and audio-device checks remain separate from CI.

Desktop downloads also contain the exact [corresponding source and relinking
materials](README.md#corresponding-source-in-desktop-packages). Packaging requires
a clean committed tracked tree. Keep `SOURCE-ACCESS.txt`, `source-manifest.json`
and `SoundDesk-source.zip` with the binary and licenses. See the linked source guide
for their locations in macOS packages. The source archive includes tracked repository demo
fixtures, but excludes untracked user data and build caches.

## Create a draft release

### Select a build and start the workflow

Open **Actions > [Draft release](../../.github/workflows/draft-release.yml) > Run workflow**. Enter the numeric run ID
from a completed, successful **Test and build** run in the same repository.
Select a push or manual build whose Windows ZIP, both macOS disk images, and Linux
tarball, AppImage, and Flatpak are still available.

```sh
gh workflow run draft-release.yml -f run_id=123456789
```

The workflow reads `APP_VERSION` at the selected build's commit and prefixes
it with `v` to form the release tag. Older builds without `APP_VERSION` remain
available for download during artifact retention. To draft a release, select
a build from a commit that includes the version file.

### Check package names and available artifacts

The workflow verifies the SHA-256 digest of each desktop artifact and uploads
these nine files, with `vX.X.X` replaced by the release tag.

- `SoundDesk-vX.X.X-windows-x86_64.zip`
- `SoundDesk-vX.X.X-linux-x86_64.tar.gz`
- `SoundDesk-vX.X.X-linux-arm64.tar.gz`
- `SoundDesk-vX.X.X-linux-arm64.AppImage`
- `SoundDesk-vX.X.X-linux-arm64.flatpak`
- `SoundDesk-vX.X.X-linux-x86_64.AppImage`
- `SoundDesk-vX.X.X-linux-x86_64.flatpak`
- `SoundDesk-vX.X.X-macos-arm64.dmg`
- `SoundDesk-Native-vX.X.X-macos-arm64.dmg`

The selected run must provide all nine packages. The desktop packages carry
the corresponding source and relinking materials described above.

### Review and publish the draft

The draft links back to its build. A maintainer reviews and publishes it
under **Releases**. GitHub adds **Source code (zip)** and **Source code (tar.gz)**
from the release tag.
[Standalone plugin previews](plugins.md#ci-builds) use
their separate build workflow.

An existing tag must point to the build's commit. If a draft or published
release already exists for the tag, the workflow stops. If an upload fails
partway, review the incomplete draft before removing it and retrying.

## Read command logs

Workers also upload command logs as `logs-test-<OS>-<architecture>` and `logs-build-<OS>-<architecture>`, including failed jobs, with 14-day retention. Job summaries show step results, a download link, and the last command output on failure. These artifacts contain formatting, Clippy, test, CLI, or packaging output; checkout and external setup-action details remain in the raw runner logs. If the job page shows no steps, retrieve those logs with `gh run view <run-id> --log` from the repository ([GitHub log documentation](https://docs.github.com/en/actions/how-tos/monitor-workflows/use-workflow-run-logs)). A skipped build job has no worker or build logs.
