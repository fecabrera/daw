#!/bin/sh
set -eu
cd "$(dirname "$0")/.."
if [ "$(uname -s)" != Darwin ]; then
  echo 'Run this packager on macOS.' >&2
  exit 2
fi
case "$(uname -m)" in
  arm64) architecture=arm64 ;;
  x86_64) architecture=x64 ;;
  *) echo 'Unsupported macOS architecture.' >&2; exit 2 ;;
esac

. tools/package_desktop_posix.sh
package_native_option=1
package_arguments package_macos_dmg.sh "$@"
package_macos_names
if [ "$local_build" = 1 ] && [ "$native_build" = 0 ]; then
  echo 'Local disk images require --native.' >&2
  exit 2
fi
package_read_version
sh tools/package_macos.sh "$@"
staging_directory="$(mktemp -d "$PWD/target/$profile/.daw-dmg.XXXXXX")"
trap 'rm -rf "$staging_directory"' EXIT
trap 'exit 1' HUP INT TERM
mkdir "$staging_directory/image"
bundle="$staging_directory/image/$bundle_name"
cp -R "target/$profile/$bundle_name" "$bundle"
if [ "$local_build" = 0 ]; then
  cp -R "target/$profile/$metadata_name" "$staging_directory/image/$metadata_name"
fi
if [ "$(cat "$bundle/Contents/Resources/VERSION.txt")" != "$app_version" ]; then
  echo 'The staged SoundDesk bundle has a different version. Rebuild the disk image.' >&2
  exit 1
fi
codesign --verify --deep --strict --verbose=2 "$bundle"
ln -s /Applications "$staging_directory/image/Applications"
# Hosted macOS workers can temporarily hold disk-image resources busy.
# Retry only that error; retain diagnostics and never reuse a partial image.
attempt=1
while :; do
  if LC_ALL=C hdiutil create -volname "$volume_name" -srcfolder "$staging_directory/image" \
    -format UDZO "$staging_directory/SoundDesk.dmg" 2>"$staging_directory/create.log"; then
    cat "$staging_directory/create.log" >&2
    break
  else
    status=$?
  fi
  cat "$staging_directory/create.log" >&2
  if [ "$attempt" -ge 5 ] || ! grep -Fq 'Resource busy' "$staging_directory/create.log"; then
    exit "$status"
  fi
  rm -f "$staging_directory/SoundDesk.dmg"
  delay=$((attempt * 2))
  echo "Disk image resources busy; retrying in $delay seconds (attempt $((attempt + 1))/5)." >&2
  sleep "$delay"
  attempt=$((attempt + 1))
done
hdiutil verify "$staging_directory/SoundDesk.dmg"
package_check_version
# Publish only a complete disk image; failures retain the previous artifact.
if [ "$local_build" = 1 ]; then image_name="$image_name-local"; fi
artifact="target/$profile/$image_name-macos-$architecture.dmg"
mv -f "$staging_directory/SoundDesk.dmg" "$artifact"
printf '%s\n' "$artifact"
