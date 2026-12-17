#!/bin/sh
set -eu
cd "$SRCROOT"
export PATH="/opt/homebrew/bin:$HOME/.cargo/bin:/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin"
# Xcode exports its own build directories and SDK flags. Cargo selects these per target.
unset SDKROOT ARCHS CFLAGS CXXFLAGS LDFLAGS MACOSX_DEPLOYMENT_TARGET
case "$PLATFORM_NAME" in
    iphoneos) sh apps/ipad/build-audio.sh device ;;
    iphonesimulator) sh apps/ipad/build-audio.sh simulator ;;
    macosx)
        export SDKROOT="$(xcrun --sdk macosx --show-sdk-path)"
        profile=debug
        cargo_profile=dev
        if [ "$CONFIGURATION" = Release ]; then profile=release; cargo_profile=release; fi
        cargo build --locked --profile "$cargo_profile" -p daw-macos-audio
        frameworks="$TARGET_BUILD_DIR/$FRAMEWORKS_FOLDER_PATH"
        resources="$TARGET_BUILD_DIR/$UNLOCALIZED_RESOURCES_FOLDER_PATH"
        library=libdaw_macos_audio.dylib
        mkdir -p "$frameworks" "$resources/demo" "$resources/audio" "$resources/licenses"
        cp "target/$profile/$library" "$frameworks/$library"
        install_name_tool -id "@rpath/$library" "$frameworks/$library"
        codesign --force --sign "${EXPANDED_CODE_SIGN_IDENTITY:--}" "$frameworks/$library"
        python3 tools/app_version.py show > "$resources/VERSION.txt"
        cp crates/ui/assets/app-icon/SoundDesk.icns crates/ui/assets/app-icon/Assets.car "$resources/"
        cp examples/demo/project.json "$resources/demo/"
        cp examples/audio/*.wav "$resources/audio/"
        cp LICENSE "$resources/LICENSE.txt"
        sh tools/copy_desktop_notices.sh "$resources/licenses"
        ;;
    *) exit 2 ;;
esac
