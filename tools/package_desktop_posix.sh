# Common parsing and source preflight for the POSIX package entry points.
package_arguments() {
  package_script="$1"
  shift
  profile=debug
  profile_set=0
  local_build=0
  native_build=0
  usage() {
    printf 'Usage: sh tools/%s [debug|release] [--local]%s\n' "$package_script" "${package_native_option:+ [--native]}"
  }
  for argument in "$@"; do
    case "$argument" in
      debug|release)
        if [ "$profile_set" = 1 ]; then usage >&2; exit 2; fi
        profile="$argument"
        profile_set=1
        ;;
      --local) local_build=1 ;;
      --native)
        if [ -z "${package_native_option:-}" ]; then usage >&2; exit 2; fi
        native_build=1
        ;;
      --help|-h) usage; exit 0 ;;
      *) usage >&2; exit 2 ;;
    esac
  done
}

package_macos_names() {
  if [ "$native_build" = 1 ]; then
    bundle_name='SoundDesk (Native Preview).app'
    executable_name=SoundDeskTimelinePreview
    metadata_name=SoundDesk-Native-source-metadata
    image_name=SoundDesk-Native
    volume_name='SoundDesk (Native Preview)'
  else
    bundle_name=SoundDesk.app
    executable_name=SoundDesk
    metadata_name=SoundDesk-source-metadata
    image_name=SoundDesk
    volume_name=SoundDesk
  fi
}

package_source_revision() {
  if [ "$local_build" = 0 ]; then
    source_revision="$(python3 tools/package_sources.py --revision-only)"
  fi
}

package_read_version() {
  app_version="$(python3 tools/app_version.py show)"
}

package_check_version() {
  current_version="$(python3 tools/app_version.py show)" || return 1
  if [ "$current_version" != "$app_version" ]; then
    echo 'APP_VERSION changed while packaging. Rebuild the package.' >&2
    return 1
  fi
}

package_local_marker() {
  cat > "$1" <<'NOTE'
Local development build from the current working tree, including uncommitted changes.
No corresponding-source archive is included. This is not a distribution package.
Keep LICENSE.txt and the licenses directory with this app.
NOTE
}
