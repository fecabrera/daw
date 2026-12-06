#!/bin/sh
set -eu

bundle="${1:?Pass the Flatpak bundle path.}"
test_directory=$(mktemp -d)
trap 'rm -rf "$test_directory"' EXIT
trap 'exit 1' HUP INT TERM
export XDG_DATA_HOME="$test_directory/data" XDG_RUNTIME_DIR="$test_directory/run"
mkdir -m 700 "$XDG_RUNTIME_DIR"

flatpak remote-add --user --if-not-exists flathub https://dl.flathub.org/repo/flathub.flatpakrepo
flatpak install --user --noninteractive --bundle "$bundle"
timeout 120s xvfb-run -a flatpak run --user \
  --env=GDK_BACKEND=x11 --env=GSK_RENDERER=cairo --env=GTK_A11Y=none \
  --env=LIBGL_ALWAYS_SOFTWARE=1 org.daw.DAW --smoke-test
