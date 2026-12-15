# Run outside SoundDesk so the current session can close before installation.
set -eu
work=$SOUNDDESK_UPDATE_WORK
target=$SOUNDDESK_UPDATE_TARGET
mode=$SOUNDDESK_UPDATE_MODE
launcher=$SOUNDDESK_UPDATE_LAUNCHER
expected=$SOUNDDESK_UPDATE_CURRENT
old_image=
if [ "$mode" = image ]; then
    old_image=$(stat -Lc '%d:%i:%s:%Y' "$target")
fi
attempt=0
while kill -0 "$SOUNDDESK_UPDATE_PID" 2>/dev/null; do
    [ "$attempt" -lt 120 ] || exit 1
    attempt=$((attempt + 1))
    sleep 1
done

case "$mode" in
    bundle) version_file="$target/Contents/Resources/VERSION.txt"; replacement="$work/replacement.app" ;;
    image) version_file=; replacement="$work/replacement.AppImage" ;;
    portable) version_file="$target/VERSION.txt"; replacement="$work/SoundDesk" ;;
    *) exit 1 ;;
esac
if [ "$mode" = portable ]; then
    lock="$target/.sounddesk-install-lock"
else
    lock="$target.sounddesk-install-lock"
fi
mkdir "$lock"
trap 'rmdir "$lock"' EXIT
if [ -n "$version_file" ]; then
    [ "$(cat "$version_file")" = "$expected" ] || exit 1
else
    [ "$(stat -Lc '%d:%i:%s:%Y' "$target")" = "$old_image" ] || exit 1
fi

backup="$work/previous"
if [ "$mode" = portable ]; then
    mkdir "$backup"
    published= old=
    # Only package-owned entries can be replaced. Keep projects and other files beside the app.
    entries='sounddesk libexec lib share licenses LICENSE.txt LINUX-REQUIREMENTS.txt SOURCE-ACCESS.txt SoundDesk-source.zip source-manifest.json VERSION.txt'
    rollback_portable() {
        for item in $published; do mv "$target/$item" "$replacement/$item" || :; done
        for item in $old; do mv "$backup/$item" "$target/$item" || :; done
    }
    trap 'rollback_portable; exit 1' HUP INT TERM
    for item in $entries; do
        if [ -e "$replacement/$item" ]; then
            if [ -e "$target/$item" ] || [ -L "$target/$item" ]; then
                mv "$target/$item" "$backup/$item" || { rollback_portable; exit 1; }
                old="$old $item"
            fi
            mv "$replacement/$item" "$target/$item" || { rollback_portable; exit 1; }
            published="$published $item"
        fi
    done
    trap - HUP INT TERM
else
    mv "$target" "$backup"
    trap 'mv "$backup" "$target"; exit 1' HUP INT TERM
    if ! mv "$replacement" "$target"; then
        mv "$backup" "$target"
        exit 1
    fi
    trap - HUP INT TERM
fi

rmdir "$lock"
trap - EXIT
cd /
rm -rf "$work"
if [ "$SOUNDDESK_UPDATE_RESTART" = yes ]; then
    case "$mode" in
        bundle) /usr/bin/open -n "$target" ;;
        image) env -u APPIMAGE -u APPDIR -u LD_LIBRARY_PATH "$target" >/dev/null 2>&1 & ;;
        portable) "$target/$launcher" >/dev/null 2>&1 & ;;
    esac
fi
