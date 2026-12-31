#!/usr/bin/bash
# Tests what looks for a downloaded file, in a fake home directory. Nothing is ever changed, and no
# file is run.
set -euo pipefail
here="$(cd "$(dirname "$0")/.." && pwd)"
work="$(mktemp -d)"
trap 'chmod -R u+rwx "$work"; rm -rf "$work"' EXIT
export HOME="$work/home" XDG_CONFIG_HOME="$work/home/.config"
downloads="$HOME/Téléchargements"
mkdir -p "$downloads" "$XDG_CONFIG_HOME"
script="$here/system/pixodrome-downloaded-file"

is() {
    if [[ $2 == "$3" ]]; then echo "ok   $1"; else echo "FAIL $1: expected '$2', got '$3'"; exit 1; fi
}
# The paths alone, in order, without the fake directory.
find_files() {
    "$script" find "$@" | tr '\0' '\n' | sed -n "n; s#^$HOME/##; p"
}
# shellcheck disable=SC2016  # it is written so in that file
echo 'XDG_DOWNLOAD_DIR="$HOME/Téléchargements"' > "$XDG_CONFIG_HOME/user-dirs.dirs"

is "an empty folder" "" "$(find_files 'Launcher*.AppImage')"
touch -d 2026-12-01 "$downloads/Launcher-2.AppImage"
touch -d 2026-12-30 "$downloads/launcher (1).appimage"
touch -d 2026-12-15 "$downloads/Launcher-1.AppImage"
touch "$downloads/Launcher-3.AppImage.part" "$downloads/Other.AppImage"
mkdir -p "$downloads/Launcher.AppImage" "$downloads/inside"
touch "$downloads/inside/Launcher-4.AppImage"
is "the most recent first, whatever the case" \
    "Téléchargements/launcher (1).appimage
Téléchargements/Launcher-1.AppImage
Téléchargements/Launcher-2.AppImage" "$(find_files 'Launcher*.AppImage')"
is "several names" "Téléchargements/Other.AppImage
Téléchargements/Launcher-1.AppImage" "$(find_files 'Other*' '*-1.AppImage')"
before="$("$script" find 'Other*' | tr '\0' ' ')"
echo more > "$downloads/Other.AppImage"
touch -d 2026-12-31 "$downloads/Other.AppImage"
if [[ $before == "$("$script" find 'Other*' | tr '\0' ' ')" ]]; then echo "FAIL a changed file is the same"; exit 1; fi
echo "ok   a file that has changed is another one"

rm "$XDG_CONFIG_HOME/user-dirs.dirs"
mkdir "$HOME/Downloads"
touch "$HOME/Downloads/Launcher-5.AppImage"
is "no setting: the usual name" "Downloads/Launcher-5.AppImage" "$(find_files 'Launcher*.AppImage')"
rm -r "$HOME/Downloads"
is "no folder at all" "" "$(find_files 'Launcher*.AppImage')"

judge() {
    local code=0
    "$script" judge "$1" 2> /dev/null || code=$?
    echo "$code"
}
is "a file" 0 "$(judge "$downloads/launcher (1).appimage")"
is "nothing there" 10 "$(judge "$downloads/none")"
is "a folder" 11 "$(judge "$downloads/inside")"
mkfifo "$work/pipe"
is "a pipe, without waiting for it" 11 "$(judge "$work/pipe")"
ln -s "$downloads/Other.AppImage" "$work/link"
is "a link to a file" 0 "$(judge "$work/link")"
# root reads everything.
if [[ $EUID != 0 ]]; then
    chmod 000 "$downloads/Other.AppImage"
    is "a file that the user cannot read" 12 "$(judge "$downloads/Other.AppImage")"
fi

# On the disk where Pixodrome keeps what belongs to the user, before anything is there.
free="$("$script" free)"
is "the free space, in bytes" yes "$([[ $free =~ ^[0-9]+$ ]] && ((free > 0)) && echo yes)"
is "measuring it creates nothing" no "$([[ -e $HOME/.local ]] && echo yes || echo no)"
