#!/usr/bin/bash
# Tests what finds the data of the user and measures them, in a fake home directory, and what the
# catalogue says of the software that has them. Nothing is ever changed.
# shellcheck disable=SC2088  # the script expands ~/ itself
set -euo pipefail
here="$(cd "$(dirname "$0")/.." && pwd)"
work="$(mktemp -d)"
trap 'chmod -R u+rwx "$work"; rm -rf "$work"' EXIT
export HOME="$work/home"
mkdir -p "$HOME"
script="$here/system/pixodrome-user-data"

# Each place on its line, then where it really is, without the fake directory.
places() {
    local code=0
    "$script" places "$@" > "$work/answer" 2> /dev/null || code=$?
    [[ $code == 0 ]] || { echo "fails: $code"; return; }
    tr '\0' '\n' < "$work/answer" | sed "s#^$work##" | paste -d '>' - -
}
is() {
    if [[ $2 == "$3" ]]; then echo "ok   $1"; else echo "FAIL $1: expected '$2', got '$3'"; exit 1; fi
}

is "nothing was ever there" "" "$(places '~/.config/game' "$work/none/at all")"
mkdir -p "$HOME/.config/game"
is "an empty directory holds nothing" "" "$(places '~/.config/game')"
echo 1234 > "$HOME/.config/game/settings"
is "a directory of the user" "/home/.config/game>/home/.config/game" "$(places '~/.config/game')"
is "a file" "/home/.config/game/settings>/home/.config/game/settings" "$(places '~/.config/game/settings')"

disk="$work/disk/it's \$(big) *"
mkdir -p "$disk/games"
echo game > "$disk/games/one"
ln -s "$disk/games" "$HOME/games"
is "a link, and names that mean something to bash" \
    "/home/games>${disk#"$work"}/games
${disk#"$work"}>${disk#"$work"}" "$(places '~/games' '~/none' "$disk")"
ln -s /nowhere/games "$HOME/unplugged"
is "a link to a disk that is not there" "/home/unplugged>/nowhere/games" "$(places '~/unplugged')"

size="$("$script" size "$HOME/games")"
[[ $size =~ ^[0-9]+$ && $size -gt 0 ]] || { echo "FAIL size of a link: $size"; exit 1; }
echo "ok   the size is the one of what the link leads to"
if "$script" size "$HOME/unplugged" 2> /dev/null; then echo "FAIL a size for nothing"; exit 1; fi
echo "ok   no size for what cannot be read"
# root reads everything.
if [[ $EUID != 0 ]]; then
    mkdir -p "$HOME/closed/inside"
    chmod 000 "$HOME/closed"
    is "nothing tells what a closed directory holds" "fails: 126" "$(places '~/closed/inside/data')"
    is "but it is there" "/home/closed>/home/closed" "$(places '~/closed')"
    if "$script" size "$HOME/closed" > /dev/null 2>&1; then echo "FAIL a size for a closed directory"; exit 1; fi
    echo "ok   nor a size that leaves something out"
fi
is "no home directory" "fails: 126" "$(HOME='' places '~/games')"

# The folders of the games that this software writes down, here the one of $software.
software=steam
find_folders() {
    python3 -I -c '
import sys, tomllib
catalogue = tomllib.load(open(sys.argv[1], "rb"))
software = next(m for m in catalogue["modification"] if m["id"] == sys.argv[2])
print(next(data["find"] for data in software["user_data"] if "find" in data))
' "$here/modifications.toml" "$software" > "$work/find"
    /usr/bin/bash -p "$work/find" || echo "fails: $?"
}
steam="$HOME/.local/share/Steam"
is "Steam never started" "" "$(find_folders)"
mkdir -p "$steam"/{config,steamapps}
cat > "$steam/steamapps/libraryfolders.vdf" <<END
"libraryfolders"
{
	"0"
	{
		"path"		"/home/alice/.local/share/Steam"
		"label"		""
		"apps"
		{
			"228980"		"1234"
		}
	}
	"1"
	{
		"path"		"/run/media/alice/Big disk/SteamLibrary"
		"label"		"path"
	}
}
END
expected="/home/alice/.local/share/Steam/steamapps
/run/media/alice/Big disk/SteamLibrary/steamapps"
is "the folders of the games of Steam" "$expected" "$(find_folders)"
cp "$steam/steamapps/libraryfolders.vdf" "$steam/config/"
is "each of them once" "$expected" "$(find_folders)"
if [[ $EUID != 0 ]]; then
    chmod 000 "$steam/config/libraryfolders.vdf"
    [[ $(find_folders 2> /dev/null) == *"fails: 1" ]] || { echo "FAIL an unreadable list is not told"; exit 1; }
    echo "ok   a list that cannot be read is told"
fi

# The same for the launcher of Epic Games: a line for each change, the last one for a game that left.
software=epic-games list="$HOME/.local/share/com.epicgames.eglv2/installations.jsonl"
is "Epic Games never started" "" "$(find_folders)"
mkdir -p "${list%/*}"
cat > "$list" <<'END'
{"version":1,"writtenAt":"2026-12-31T10:00:00Z","entries":2}
{"installationId":"A1","complete":false,"dir":"/home/alice/Games/One","platform":"Windows","version":"1.0"}
{"installationId":"A1","complete":true,"dir":"/home/alice/Games/One","platform":"Windows","version":"1.0"}
{"installationId":"B2","complete":true,"dir":"/mnt/Big \"disk\"/Été","launchCommand":"-a \"b\"","version":"1.0"}
{"installationId":"C3","writtenAt":"2026-12-31T11:00:00Z","deleted":true}
END
is "the folders of the games of Epic Games" "/home/alice/Games/One
/mnt/Big \"disk\"/Été" "$(LC_ALL=C.UTF-8 find_folders)"
