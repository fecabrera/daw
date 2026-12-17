#!/bin/sh
set -eu
cd "$(dirname "$0")/../.."
export DEVELOPER_DIR="${DEVELOPER_DIR:-/Applications/Xcode.app/Contents/Developer}"
export IPHONEOS_DEPLOYMENT_TARGET=17.0
export PATH="$(dirname "$(rustup which rustc)"):$PATH"
export TARGET_CXX="$PWD/apps/ipad/ios-cxx"
case "${1:-simulator}" in
    simulator) target=aarch64-apple-ios-sim
        export BINDGEN_EXTRA_CLANG_ARGS_aarch64_apple_ios_sim="--target=arm64-apple-ios17.0-simulator -isysroot $(xcrun --sdk iphonesimulator --show-sdk-path)" ;;
    device) target=aarch64-apple-ios
        export BINDGEN_EXTRA_CLANG_ARGS_aarch64_apple_ios="--target=arm64-apple-ios17.0 -isysroot $(xcrun --sdk iphoneos --show-sdk-path)" ;;
    *) echo "Use simulator or device" >&2; exit 2 ;;
esac
cargo rustc --locked -p daw-macos-audio --crate-type staticlib --target "$target" --profile ipad
