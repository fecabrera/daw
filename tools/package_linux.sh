#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
. tools/package_desktop_posix.sh
package_arguments package_linux.sh "$@"

if [ "$(uname -s)" != Linux ]; then
  echo 'Run this packager on Linux.' >&2
  exit 2
fi
package_source_revision
package_read_version
executable="$(python3 tools/build_desktop.py "$profile" linux)"
mkdir -p "$PWD/target/$profile"
# Name the archive for the validated Rust target, including translated hosts.
build_target="$(basename "$(dirname "$(dirname "$executable")")")"
case "$build_target" in
  x86_64-*-linux-*) architecture=x64; ubuntu_architecture=amd64 ;;
  aarch64-*-linux-*) architecture=arm64; ubuntu_architecture=arm64 ;;
  *) echo 'Unsupported Linux architecture.' >&2; exit 2 ;;
esac
if [ -n "${SOUNDDESK_APPIMAGE_TOOLS:-}" ] && [ "$architecture" != x64 ]; then
  echo 'AppImage packaging currently requires an x64 build.' >&2
  exit 2
fi
if [ "${SOUNDDESK_BUILD_FLATPAK:-0}" = 1 ] && [ "$architecture" != x64 ]; then
  echo 'Flatpak packaging currently requires an x64 build.' >&2
  exit 2
fi

staging_directory="$(mktemp -d "$PWD/target/$profile/.daw-linux.XXXXXX")"
trap 'rm -rf "$staging_directory"' EXIT
trap 'exit 1' HUP INT TERM
package="$staging_directory/SoundDesk"
mkdir -p "$package/licenses"
cp "$executable" "$package/sounddesk"
chmod 755 "$package/sounddesk"
printf '%s\n' "$app_version" > "$package/VERSION.txt"
cp LICENSE "$package/LICENSE.txt"
cp docs/development/linux-runtime.txt "$package/LINUX-REQUIREMENTS.txt"
mkdir -p "$package/share/applications" "$package/share/icons"
cp crates/ui/assets/app-icon/org.daw.DAW.desktop "$package/share/applications/"
cp -R crates/ui/assets/app-icon/hicolor "$package/share/icons/"
sh tools/copy_desktop_notices.sh "$package/licenses"
packaged_binary="$package/sounddesk"
if ( . /etc/os-release && [ "${ID:-}:${VERSION_ID:-}" = ubuntu:24.04 ] ); then
  if [ "$local_build" = 1 ]; then
    python3 tools/bundle_ubuntu_runtime.py "$package" "$ubuntu_architecture" --local
  else
    python3 tools/bundle_ubuntu_runtime.py "$package" "$ubuntu_architecture"
  fi
  packaged_binary="$package/libexec/sounddesk"
fi
if [ "$local_build" = 1 ]; then
  package_local_marker "$package/LOCAL-BUILD.txt"
else
  python3 tools/package_sources.py --revision "$source_revision" --profile "$profile" \
    --destination "$package" --binary "$packaged_binary"
fi
tar -czf "$staging_directory/SoundDesk.tar.gz" -C "$staging_directory" SoundDesk

if [ "${SOUNDDESK_BUILD_FLATPAK:-0}" = 1 ]; then
  python3 -B tools/package_linux_flatpak.py "$package" "$executable" "$staging_directory/SoundDesk.flatpak"
  test -s "$staging_directory/SoundDesk.flatpak"
fi

if [ -n "${SOUNDDESK_APPIMAGE_TOOLS:-}" ]; then
  appdir="$staging_directory/SoundDesk.AppDir"
  mv "$package" "$appdir"
  ln -s share/applications/org.daw.DAW.desktop "$appdir/org.daw.DAW.desktop"
  ln -s share/icons/hicolor/256x256/apps/org.daw.DAW.png "$appdir/org.daw.DAW.png"
  cat > "$appdir/AppRun" <<'LAUNCHER'
#!/bin/sh
exec "$(dirname "$0")/sounddesk" "$@"
LAUNCHER
  chmod 755 "$appdir/AppRun"
  cp -R "$SOUNDDESK_APPIMAGE_TOOLS/runtime-sources" "$appdir/licenses/appimage-runtime"
  APPIMAGE_EXTRACT_AND_RUN=1 ARCH=x86_64 VERSION="$app_version" \
    "$SOUNDDESK_APPIMAGE_TOOLS/appimagetool" --no-appstream \
    --runtime-file "$SOUNDDESK_APPIMAGE_TOOLS/runtime-x86_64" \
    "$appdir" "$staging_directory/SoundDesk.AppImage"
  test -s "$staging_directory/SoundDesk.AppImage"
  test -x "$staging_directory/SoundDesk.AppImage"
fi

package_check_version
# Publish only after all requested formats are complete.
artifact="target/$profile/SoundDesk-linux-$architecture.tar.gz"
mv -f "$staging_directory/SoundDesk.tar.gz" "$artifact"
printf '%s\n' "$artifact"
if [ -n "${SOUNDDESK_APPIMAGE_TOOLS:-}" ]; then
  artifact="target/$profile/SoundDesk-linux-$architecture.AppImage"
  mv -f "$staging_directory/SoundDesk.AppImage" "$artifact"
  printf '%s\n' "$artifact"
fi
if [ "${SOUNDDESK_BUILD_FLATPAK:-0}" = 1 ]; then
  artifact="target/$profile/SoundDesk-linux-$architecture.flatpak"
  mv -f "$staging_directory/SoundDesk.flatpak" "$artifact"
  printf '%s\n' "$artifact"
fi
