#!/bin/sh
set -eu
bundle=$(dirname "$(readlink -f -- "$0")")
export XDG_DATA_DIRS="$bundle/share:${XDG_DATA_DIRS:-/usr/local/share:/usr/share}"
export ALSA_CONFIG_DIR="${ALSA_CONFIG_DIR:-$bundle/share/alsa}"
exec "$bundle/libexec/sounddesk" "$@"
