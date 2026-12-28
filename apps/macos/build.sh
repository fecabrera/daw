#!/bin/sh
set -eu

source_dir=$(cd "$(dirname "$0")" && pwd)
root_dir=$(cd "$source_dir/../.." && pwd)
build_dir="$root_dir/target/macos"
destination="$build_dir/SoundDesk (Native Preview).app"
cargo_profile=release
artifact_profile=release
swift_optimization=-O
build_mode="${1:-}"
workflow_evidence=0
tracked_only=0
if [ "$build_mode" = "--workflow-evidence" ]; then
    workflow_evidence=1
    destination="$build_dir/SoundDesk (Workflow Evidence).app"
    swift_optimization=-Onone
    : "${DAW_WORKFLOW_SCREENSHOTS:?Set the workflow evidence directory}"
    if [ "${2:-}" = "--playback" ]; then
        build_mode=--check-playback
    fi
fi
if [ "$build_mode" = "--package" ]; then
    if [ "$#" -lt 3 ] || [ "$#" -gt 4 ] || { [ "$#" = 4 ] && [ "$4" != "--tracked" ]; }; then
        echo 'Usage: build.sh --package debug|release <absolute bundle path> [--tracked]' >&2
        exit 2
    fi
    if [ "$#" = 4 ]; then tracked_only=1; fi
    case "$2" in
        debug) cargo_profile=dev; artifact_profile=debug ;;
        release) artifact_profile=release ;;
        *) echo 'Unsupported packaging profile.' >&2; exit 2 ;;
    esac
    case "$3" in
        /*.app) destination="$3" ;;
        *) echo 'Provide an absolute .app path.' >&2; exit 2 ;;
    esac
fi
xcode_dir=/Applications/Xcode.app/Contents/Developer
if [ "$workflow_evidence" = 0 ] && [ -z "${DEVELOPER_DIR:-}" ] && [ -d "$xcode_dir" ]; then
    export DEVELOPER_DIR="$xcode_dir"
fi

swift_xcrun() (
    # SwiftUI macros need full Xcode. Keep Cargo on its workspace toolchain.
    if [ -d "$xcode_dir" ]; then
        case "${DEVELOPER_DIR:-}" in
            ''|[!/]*|*/CommandLineTools|*/CommandLineTools/) export DEVELOPER_DIR="$xcode_dir" ;;
        esac
    fi
    exec xcrun --sdk macosx "$@"
)

report_stage() {
    if [ "$workflow_evidence" = 1 ]; then
        printf 'Native build stage: %s\n' "$1"
    fi
}

report_stage 'Check the Xcode toolchain'
if ! swift_xcrun xcodebuild -version >/dev/null; then
    echo 'Native Preview requires full Xcode for SwiftUI compiler plug-ins.' >&2
    echo 'Install and open Xcode, or set DEVELOPER_DIR to the installed Xcode Contents/Developer directory.' >&2
    exit 1
fi

sdk=$(swift_xcrun --show-sdk-path)

compile() {
    swift_xcrun swiftc -swift-version 6 -warnings-as-errors -parse-as-library \
        -sdk "$sdk" -target "$(uname -m)-apple-macosx26.0" \
        -module-cache-path "$build_dir/module-cache" "$@"
}

build_audio_library() {
    cargo build --manifest-path "$root_dir/Cargo.toml" --target-dir "$root_dir/target" \
        --locked --profile "$cargo_profile" -p daw-macos-audio
}

compile_project_smoke() {
    compile "$source_dir/SoundDeskProject.swift" "$source_dir/ProjectClock.swift" \
        "$source_dir/CatalogData.swift" "$source_dir/TrackKnob.swift" "$source_dir/EffectNumber.swift" \
        "$source_dir/EffectLayout.swift" \
        "$source_dir/EffectBandDrag.swift" "$source_dir/EffectPlotDrag.swift" \
        "$source_dir/ClipPattern.swift" "$source_dir/WorkspaceZoom.swift" "$source_dir/TimelineSnapFeedback.swift" \
        "$source_dir/TimelinePlayheadFollow.swift" "$source_dir/TimelineTrackMove.swift" "$source_dir/TimingReadout.swift" \
        "$source_dir/ReturnBank.swift" "$source_dir/TimelineClipPlacement.swift" \
        "$source_dir/EditorClipGestures.swift" "$source_dir/PianoKeyboard.swift" \
        "$source_dir/SoundDeskAppearance.swift" "$source_dir/TimelineGrid.swift" "$source_dir/TimelineLoopBand.swift" \
        "$source_dir/TimelineClipPointer.swift" "$source_dir/SoundDeskPageFrame.swift" \
        "$source_dir/BeatValue.swift" "$source_dir/InlineNameField.swift" \
        "$source_dir/SoundDeskEditCommands.swift" \
        "$source_dir/TimelineClipCommand.swift" "$source_dir/MIDIPreferences.swift" \
        "$source_dir/AudioPreferences.swift" "$source_dir/tests/ProjectSmoke.swift" \
        -import-objc-header "$source_dir/audio/include/TimelineAudio.h" \
        -L "$root_dir/target/$artifact_profile" -ldaw_macos_audio \
        -Xlinker -rpath -Xlinker "$root_dir/target/$artifact_profile" \
        -o "$build_dir/project-smoke"
}

if [ "$build_mode" = "--check-effect-monitor" ]; then
    mkdir -p "$build_dir"
    cargo_profile=test
    artifact_profile=debug
    build_audio_library
    compile_project_smoke
    exec "$build_dir/project-smoke" --effect-monitor
fi

app_version=$(cd "$root_dir" && python3 tools/app_version.py show)

# Publish a fresh bundle so macOS sees the embedded icon on repeated builds.
mkdir -p "$build_dir"
stage=$(mktemp -d "$build_dir/.native-preview.XXXXXX")
bundle="$stage/${destination##*/}"
cleanup() {
    if [ -d "$stage/previous.app" ] && [ ! -e "$destination" ]; then
        mv "$stage/previous.app" "$destination" || return
    fi
    rm -rf "$stage"
}
trap cleanup EXIT
trap 'exit 1' HUP INT TERM

mkdir -p "$bundle/Contents/MacOS" "$bundle/Contents/Frameworks" \
    "$bundle/Contents/Resources/demo" "$bundle/Contents/Resources/audio" "$bundle/Contents/Resources/licenses"
report_stage 'Build the release Rust audio library'
build_audio_library
library=libdaw_macos_audio.dylib
cp "$root_dir/target/$artifact_profile/$library" "$bundle/Contents/Frameworks/$library"
install_name_tool -id "@rpath/$library" "$bundle/Contents/Frameworks/$library"
codesign --force --sign - "$bundle/Contents/Frameworks/$library"
set --
for source in "$source_dir"/*.swift; do
    if [ "$tracked_only" = 1 ] && ! git -C "$root_dir" ls-files --error-unmatch \
        "apps/macos/${source##*/}" >/dev/null 2>&1; then
        continue
    fi
    set -- "$@" "$source"
done
if [ "$workflow_evidence" = 1 ]; then
    set -- -D WORKFLOW_EVIDENCE "$@"
fi
report_stage 'Compile the Swift evidence app'
compile "$swift_optimization" "$@" -import-objc-header "$source_dir/audio/include/TimelineAudio.h" \
    -L "$bundle/Contents/Frameworks" -ldaw_macos_audio \
    -Xlinker -rpath -Xlinker @executable_path/../Frameworks \
    -o "$bundle/Contents/MacOS/SoundDeskTimelinePreview"
# Xcode can migrate these keys to generated build settings. The standalone
# bundle still needs its own identity, executable and recording permission.
report_stage 'Package and sign the Swift evidence app'
plist="$bundle/Contents/Info.plist"
cp "$source_dir/Info.plist" "$plist"
plutil -replace CFBundleExecutable -string SoundDeskTimelinePreview "$plist"
plutil -replace CFBundleIdentifier -string com.sounddesk.timeline-preview "$plist"
plutil -replace CFBundleName -string 'SoundDesk (Native Preview)' "$plist"
plutil -replace CFBundleDisplayName -string 'SoundDesk (Native Preview)' "$plist"
plutil -replace CFBundlePackageType -string APPL "$plist"
plutil -replace NSMicrophoneUsageDescription -string 'SoundDesk uses the selected audio input for recording and input monitoring.' "$plist"
if [ "$workflow_evidence" = 1 ]; then
    /usr/libexec/PlistBuddy -c 'Set :CFBundleIdentifier com.sounddesk.workflow-evidence' "$bundle/Contents/Info.plist"
fi
/usr/libexec/PlistBuddy -c "Add :CFBundleShortVersionString string $app_version" "$bundle/Contents/Info.plist"
/usr/libexec/PlistBuddy -c "Add :CFBundleVersion string $app_version" "$bundle/Contents/Info.plist"
printf '%s\n' "$app_version" > "$bundle/Contents/Resources/VERSION.txt"
cp "$root_dir/crates/ui/assets/app-icon/SoundDesk.icns" "$root_dir/crates/ui/assets/app-icon/Assets.car" \
    "$bundle/Contents/Resources/"
cp "$root_dir/examples/demo/project.json" "$bundle/Contents/Resources/demo/"
cp "$root_dir/examples/audio/"*.wav "$bundle/Contents/Resources/audio/"
cp "$root_dir/LICENSE" "$bundle/Contents/Resources/LICENSE.txt"
(cd "$root_dir" && sh tools/copy_desktop_notices.sh "$bundle/Contents/Resources/licenses")
codesign --force --sign - "$bundle"
codesign --verify --deep --strict "$bundle"
if [ -e "$destination" ]; then mv "$destination" "$stage/previous.app"; fi
mv "$bundle" "$destination"
bundle="$destination"
printf '%s\n' "$bundle"

smoke_failed=0
if [ "$build_mode" = "--check" ] || [ "$build_mode" = "--check-playback" ] || [ "$workflow_evidence" = 1 ]; then
    report_stage 'Compile project smoke'
    compile_project_smoke
    report_stage 'Run project smoke'
    "$build_dir/project-smoke" "$bundle/Contents/Resources/demo/project.json" || {
        if [ "$workflow_evidence" = 0 ]; then exit 1; fi
        echo 'Native smoke failed: Run project smoke.' >&2
        smoke_failed=1
    }
fi

compile_playback_smoke() {
    compile "$source_dir/SoundDeskProject.swift" "$source_dir/ProjectClock.swift" \
        "$source_dir/ClipPattern.swift" "$source_dir/SoundDeskPlayback.swift" "$source_dir/TimelineArrangementEdit.swift" \
        "$source_dir/CatalogData.swift" \
        "$source_dir/AudioPreferences.swift" "$source_dir/MIDIPreferences.swift" "$source_dir/SoundDeskDocument.swift" \
        "$source_dir/SeparationSettings.swift" \
        "$source_dir/SoundDeskAppearance.swift" "$source_dir/SoundDeskPageFrame.swift" "$source_dir/AudioRecording.swift" \
        "$source_dir/TimelineClipPlacement.swift" "$source_dir/TimelineClipCommand.swift" "$source_dir/TimelineFadeGeometry.swift" "$source_dir/TimelineTrackMove.swift" \
        "$source_dir/SidechainResponse.swift" "$source_dir/tests/PlaybackSmoke.swift" -import-objc-header "$source_dir/audio/include/TimelineAudio.h" \
        -L "$bundle/Contents/Frameworks" -ldaw_macos_audio \
        -Xlinker -rpath -Xlinker "$bundle/Contents/Frameworks" \
        -o "$build_dir/playback-smoke"
}

if [ "$build_mode" = "--check-playback" ]; then
    report_stage 'Compile playback smoke'
    if ! compile_playback_smoke; then
        if [ "$workflow_evidence" = 0 ]; then exit 1; fi
        echo 'Native smoke failed: Compile playback smoke.' >&2
        smoke_failed=1
    elif [ "$workflow_evidence" = 1 ]; then
        report_stage 'Run playback smoke'
        DAW_PLAYBACK_SMOKE_DEADLINE=1 "$build_dir/playback-smoke" "$bundle/Contents/Resources/demo/project.json" \
            "$root_dir/vendor/charon-audio/tests/fixtures/identity_4stems.onnx" || {
            echo 'Native smoke failed: Run playback smoke.' >&2
            smoke_failed=1
        }
    else
        "$build_dir/playback-smoke" "$bundle/Contents/Resources/demo/project.json" \
            "$root_dir/vendor/charon-audio/tests/fixtures/identity_4stems.onnx"
    fi
fi

if [ "$workflow_evidence" = 1 ]; then
    # Launch through Launch Services so AppKit can give the window keyboard focus.
    report_stage 'Capture native workflow screenshots'
    status=0
    /usr/bin/open -n -W -a "$bundle" -o "$stage/workflow.stdout" --stderr "$stage/workflow.stderr" \
        --env "DAW_WORKFLOW_SCREENSHOTS=$DAW_WORKFLOW_SCREENSHOTS" \
        --env "DAW_WORKFLOW_UNIT_FIXTURES=${DAW_WORKFLOW_UNIT_FIXTURES:-}" \
        --env "DAW_EDITOR_VIEWPORT_SWIFT_MANIFEST=${DAW_EDITOR_VIEWPORT_SWIFT_MANIFEST:-}" \
        --env "TMPDIR=${TMPDIR:-/tmp}" \
        --args -AppleShowScrollBars Always || status=$?
    for log in "$stage/workflow.stdout" "$stage/workflow.stderr"; do
        if [ -f "$log" ]; then cat "$log"; fi
    done
    if [ "$status" != 0 ] || ! grep -Fxq 'Native workflow capture completed.' "$stage/workflow.stdout"; then
        if ! grep -Fq 'Native workflow capture failed:' "$stage/workflow.stderr" 2>/dev/null; then
            echo "Native workflow capture failed: App exited without confirming completion (Launch Services status $status)." >&2
        fi
        exit 1
    fi
    report_stage 'Verify native workflow screenshot contents'
    "$build_dir/project-smoke" --workflow-screenshots "$DAW_WORKFLOW_SCREENSHOTS" "$root_dir/crates/theme/assets"
    echo 'Native build passed: Verify native workflow screenshot contents'
fi

exit "$smoke_failed"
