#!/usr/bin/env bash
# Run from the workspace root in the hosted Bash shell.
printf '\n%s\n' "$1"
runner_temp="$RUNNER_TEMP"
cargo_directory="${CARGO_HOME:-$HOME/.cargo}"
if [[ "$RUNNER_OS" == Windows ]]; then
  runner_temp="$(cygpath -au "$runner_temp")"
  cargo_directory="$(cygpath -au "$cargo_directory")"
fi
df -h -- . "$runner_temp" || true

for directory in target/debug target/release "$cargo_directory" "$runner_temp"; do
  if [[ -d "$directory" ]]; then
    du -sh -- "$directory" || true
  fi
done
