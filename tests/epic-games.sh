#!/usr/bin/bash
# Tests what puts the launcher of Epic Games away in the home directory, then removes it: in a fake
# one, with fake AppImages made here. Nothing comes from Epic Games.
set -euo pipefail
here="$(cd "$(dirname "$0")/.." && pwd)"
work="$(mktemp -d)"
trap 'chmod -R u+rwx "$work"; rm -rf "$work"' EXIT
export HOME="$work/home" LC_ALL=C.UTF-8
unset XDG_DATA_HOME
downloads="$HOME/Mes téléchargements"
mkdir -p "$downloads"
script="$here/system/pixodrome-epic-games"

is() {
    if [[ $2 == "$3" ]]; then echo "ok   $1"; else echo "FAIL $1: expected '$2', got '$3'"; exit 1; fi
}
# What this command prints, then its exit code unless it succeeds.
answer() {
    local code=0
    "$script" "$@" 2> /dev/null || code=$?
    [[ $code == 0 ]] || echo "fails: $code"
}

# Makes a whole AppImage: a program, here bash, marked as one, then the image of its files. $2 is
# the class of its window, $3 the links that it opens, $4 its version.
appimage() {
    local files="$work/files"
    rm -rf "$files" "$work/image"
    mkdir -p "$files"/usr/share/{applications,icons/hicolor/256x256/apps}
    printf '%s\n' '[Desktop Entry]' 'Type=Application' 'Name=Anything' 'Exec=EpicGamesLauncher %u' \
        "StartupWMClass=$2" "MimeType=$3" > "$files/usr/share/applications/launcher.desktop"
    ln -s usr/share/applications/launcher.desktop "$files/launcher.desktop"
    printf '\x89PNG\r\n\x1a\nicon %s' "$4" > "$files/usr/share/icons/hicolor/256x256/apps/EpicGamesLauncher.png"
    head -c 200K /dev/urandom > "$files/program"
    mksquashfs "$files" "$work/image" -comp zstd -quiet -no-progress > /dev/null
    install -m 644 /usr/bin/bash "$1"
    printf 'AI\x02' | dd of="$1" bs=1 seek=8 conv=notrunc status=none
    cat "$work/image" >> "$1"
}
links='x-scheme-handler/com.epicgames.launcher;'
good="$downloads/it's \$(the) launcher.AppImage"
appimage "$good" EpicGamesLauncher "$links" 1

is "the launcher" "" "$(answer judge "$good")"
is "nothing has run it nor changed it" 644 "$(stat -c %a "$good")"
appimage "$work/other" OtherGame 'x-scheme-handler/other;' 1
other="it is an AppImage, but not the one of the Epic Games Launcher
fails: 1"
is "the AppImage of other software" "$other" "$(answer judge "$work/other")"
appimage "$work/other" EpicGamesLauncher 'x-scheme-handler/other;' 1
is "one with the same window only" "$other" "$(answer judge "$work/other")"

size="$(stat -c %s "$good")" program="$(stat -c %s /usr/bin/bash)"
for length in $((size - 5000)) $((program + 100)) $((program + 10)) $((program - 10)) 5000 40; do
    head -c "$length" "$good" > "$work/part"
    is "only its first $length bytes" "it is not complete: download it again
fails: 1" "$(answer judge "$work/part")"
done
echo "a web page" > "$work/page"
: > "$work/empty"
for file in "$work/page" "$work/empty" /usr/bin/bash; do
    is "another file: ${file##*/}" "it is not an AppImage
fails: 1" "$(answer judge "$file")"
done
is "without the tool that reads it" "fails: 127" "$(PATH="$work" answer judge "$good")"

# Everything of the home directory, but not the downloads.
home() { (cd "$HOME" && find . -not -path "./${downloads##*/}*" \( -type f -o -type l \) | sort); }
store="$HOME/.local/share/pixodrome/epic-games"
launcher="$store/EpicGamesLauncher-x86_64.AppImage"
entry="$HOME/.local/share/applications/pixodrome-epic-games.desktop"
all="./.local/share/applications/pixodrome-epic-games.desktop
./.local/share/pixodrome/epic-games/EpicGamesLauncher-x86_64.AppImage
./.local/share/pixodrome/epic-games/icon.png"
# The list of the links that the system makes from the menu entries.
without_list() { grep -vxF ./.local/share/applications/mimeinfo.cache || true; }
state() {
    local installed=no kept=no
    ! "$script" installed || installed=yes
    ! "$script" kept || kept=yes
    echo "$installed $kept"
}
sum() { sha256sum "$1" | cut -d ' ' -f 1; }

is "nothing is there yet" "no no" "$(state)"
is "no file, and nothing to repair" "fails: 1" "$(answer install '' | tail -n 1)"
is "a file that is gone" "the downloaded file is no longer there
fails: 1" "$(answer install "$downloads/none")"
is "a wrong file" "it is not an AppImage
fails: 1" "$(answer install "$work/page")"
is "which stays where it is" "a web page" "$(cat "$work/page")"
is "and nothing is left of it" "" "$(home | without_list)"

content="$(sum "$good")"
is "the launcher is put away" "" "$(answer install "$good")"
is "all is there" "$all" "$(home | without_list)"
is "it is seen" "yes yes" "$(state)"
is "it is the same file, moved" "$content no" "$(sum "$launcher") $([[ -e $good ]] && echo yes || echo no)"
is "the user can run it and change it" 755 "$(stat -c %a "$launcher")"
is "the menu entry" "[Desktop Entry]
Type=Application
Name=Epic Games Launcher
Comment=Install and play games from the Epic Games Store
Exec=\"$launcher\" %u
TryExec=$launcher
Icon=$store/icon.png
Terminal=false
Categories=Game;
MimeType=x-scheme-handler/com.epicgames.launcher;
StartupWMClass=EpicGamesLauncher" "$(cat "$entry")"
is "its icon" "icon 1" "$(tail -n 1 "$store/icon.png")"

for missing in "$entry" "$store/icon.png"; do
    rm "$missing"
    is "missing: ${missing##*/}" "no yes" "$(state)"
    is "it is repaired without the file" "" "$(answer install '')"
    is "all is there again" "yes yes $all" "$(state) $(home | without_list)"
done
chmod a-x "$launcher"
is "it can no longer run" "no yes" "$(state)"
is "that is repaired too" "yes yes" "$(answer install '')$(state)"
sed -i 's#^TryExec=.*#TryExec=/home/before/launcher#' "$entry"
is "an entry for a home directory that was renamed" "no yes" "$(state)"
answer install ''
is "the file itself, chosen again" "yes yes" "$(answer install "$launcher")$(state)"

# The launcher updates itself: another file, with the same name.
appimage "$work/new" EpicGamesLauncher "$links" 2
cat "$work/new" > "$launcher"
is "after its own update" "yes yes" "$(state)"
head -c 1M "$work/new" > "$launcher"
is "an AppImage that was cut" "no no" "$(state)"
rm "$launcher"
is "no AppImage any more" "no no" "$(state)"
is "without it, only the file repairs that" "the launcher is no longer there: apply this again, and give its file
fails: 1" "$(answer install '')"

# One that the user kept elsewhere, after an application that was interrupted.
mkdir -p "$HOME/Applications"
mv "$work/new" "$HOME/Applications/Epic.AppImage"
echo half > "$store/new"
is "another file takes its place" "" "$(answer install "$HOME/Applications/Epic.AppImage")"
is "nothing is left of the interrupted one" "yes yes $all" "$(state) $(home | without_list)"
is "and nothing of the former place" "" "$(ls -A "$HOME/Applications")"

# Several at the same time: each one waits for its turn.
appimage "$downloads/again" EpicGamesLauncher "$links" 3
content="$(sum "$downloads/again")"
for _ in 1 2 3 4; do "$script" install '' & done
"$script" install "$downloads/again"
wait
is "several applications at once" "yes yes $content $all" "$(state) $(sum "$launcher") $(home | without_list)"

is "it is not open" "fails: 1" "$(answer open)"
# Stopped, and never ended by itself.
"$launcher" -c 'kill -STOP $$' &
program=$!
# Until it no longer is this script.
until [[ $(readlink "/proc/$program/exe") == "$launcher" ]]; do sleep 0.05; done
is "it is open" "" "$(answer open)"
# Its own update, while it is open.
cp "$launcher" "$launcher.next"
mv "$launcher.next" "$launcher"
is "it is open, and its file is a new one" "" "$(answer open)"
kill -KILL "$program"
wait "$program" 2> /dev/null || true
is "it is closed" "fails: 1" "$(answer open)"

# What the user made with it, other software, and an AppImage that Pixodrome did not put away.
appimage "$HOME/Applications/Epic.AppImage" EpicGamesLauncher "$links" 4
mkdir -p "$HOME/Games/One" "$HOME/.local/share/com.epicgames.eglv2"
echo saves | tee "$HOME/Games/One/game" "$HOME/.local/share/com.epicgames.eglv2/settings" > "$HOME/.local/share/applications/other.desktop"
others="$(home | without_list | grep -vxF "$all")"
is "it is removed" "" "$(answer remove)"
is "all the rest stays, and nothing else" "$others" "$(home | without_list)"
is "no folder of it either" no "$([[ -e $HOME/.local/share/pixodrome ]] && echo yes || echo no)"
is "it is no longer seen" "no no" "$(state)"
is "removed again" "" "$(answer remove)"
# Interrupted once the menu entry was gone.
"$script" install "$HOME/Applications/Epic.AppImage"
rm "$entry"
is "an interrupted removal ends" "no no" "$(answer remove)$(state)"

# The menu may be elsewhere.
appimage "$work/new" EpicGamesLauncher "$links" 5
export XDG_DATA_HOME="$HOME/data"
is "with another folder for the menu" "yes yes" "$(answer install "$work/new")$(state)"
is "the entry is there" yes "$([[ -e $HOME/data/applications/${entry##*/} && ! -e $entry ]] && echo yes || echo no)"
"$script" remove
is "and it is removed" "no no" "$(state)$(home | grep /data/ | grep -v mimeinfo || true)"
unset XDG_DATA_HOME
appimage "$work/new" EpicGamesLauncher "$links" 6
is "a home directory that a menu entry cannot hold" "the name of the home directory has a character that a menu entry cannot hold
fails: 1" "$(HOME="$work/\$home" answer install "$work/new")"
is "nor a computer without one" "fails: 126" "$(HOME='' answer installed)"
