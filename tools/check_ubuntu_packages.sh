#!/bin/sh
# Run in a disposable Ubuntu 24.04 container with the CI artifacts at /packages.
set -eu
if [ ! -f /.dockerenv ]; then
  echo 'Run this check inside a disposable Ubuntu Docker container.' >&2
  exit 2
fi

export DEBIAN_FRONTEND=noninteractive
apt-get update -qq
apt-get install -y --no-install-recommends \
  dbus-x11 fonts-dejavu-core libasound2t64 libegl-mesa0 libgl1 libgl1-mesa-dri \
  libglx-mesa0 libgtk-4-1 xauth xvfb

# Resolve the normal Ubuntu desktop dependency closure above, then remove the
# providers that must come from the package under test.
dpkg --remove --force-depends \
  libasound2t64 libasound2-data libepoxy0 libgraphene-1.0-0 libgtk-4-1 libgtk-4-common

case "$(uname -m)" in
  x86_64) arch=x64 ;;
  aarch64) arch=arm64 ;;
  *) exit 2 ;;
esac
work_directory=$(mktemp -d)
cd "$work_directory"
tar -xzf /packages/SoundDesk-linux-$arch.tar.gz
test -s SoundDesk/lib/libssl.so.3
test -s SoundDesk/lib/libcrypto.so.3
cp /packages/SoundDesk-linux-$arch.AppImage .
chmod +x SoundDesk-linux-$arch.AppImage

export GDK_BACKEND=x11 GSK_RENDERER=cairo GTK_A11Y=none LIBGL_ALWAYS_SOFTWARE=1
timeout 120s dbus-run-session -- xvfb-run -a ./SoundDesk/sounddesk --smoke-test
timeout 120s dbus-run-session -- xvfb-run -a \
  ./SoundDesk-linux-$arch.AppImage --appimage-extract-and-run --smoke-test
