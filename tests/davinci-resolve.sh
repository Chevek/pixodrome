#!/usr/bin/bash
# Tests what installs DaVinci Resolve in the home directory, then removes it: in a fake one, with
# fake files made here. Nothing comes from its publisher.
set -euo pipefail
here="$(cd "$(dirname "$0")/.." && pwd)"
work="$(mktemp -d)"
trap 'chmod -R u+rwx "$work"; rm -rf "$work"' EXIT
export HOME="$work/home" LC_ALL=C.UTF-8
unset XDG_DATA_HOME XDG_CONFIG_HOME
downloads="$HOME/Mes téléchargements"
mkdir -p "$downloads"
script="$here/system/pixodrome-davinci-resolve"

is() {
    if [[ $2 == "$3" ]]; then echo "ok   $1"; else echo "FAIL $1: expected '$2', got '$3'"; exit 1; fi
}
# What this command prints, then its exit code unless it succeeds.
answer() {
    local code=0
    "$script" "$@" 2> "$work/errors" || code=$?
    [[ $code == 0 ]] || echo "fails: $code"
}
refused() { is "$1" "$2
fails: 1" "$(answer judge "$3")"; }

# An export never ends without a sound input: whether that is sure. False tools answer, in place of
# those of this computer.
mkdir "$work/sound"
# shellcheck disable=SC2016  # for the false tools
{
    printf '#!/usr/bin/bash\n[[ "$*" == "--user --quiet is-active "*.service && " $RUNNING " == *" ${*: -1} "* ]]\n' > "$work/sound/systemctl"
    printf '#!/usr/bin/bash\necho "$REMOTE"\n' > "$work/sound/loginctl"
    printf '#!/usr/bin/bash\n: > "%s/sound/asked"\nfor class in $NODES; do printf "        \\"media.class\\": \\"%%s\\",\\n" "$class"; done\nexit "$DUMP"\n' "$work" > "$work/sound/pw-dump"
}
chmod +x "$work/sound"/*
unset SSH_CONNECTION
export RUNNING="pipewire.service wireplumber.service" REMOTE=no NODES="Audio/Device Audio/Sink" DUMP=0
no_input() { PATH="$work/sound:$PATH" answer no-sound-input; }
is "a sound output alone is no input" "" "$(no_input)"
for class in Audio/Source Audio/Source/Virtual Audio/Duplex; do
    is "$class is one" "fails: 1" "$(NODES="$NODES $class" no_input)"
done
is "a program that records is none" "" "$(NODES="$NODES Stream/Input/Audio Video/Source" no_input)"
is "no device is shown yet" "fails: 126" "$(NODES="" no_input)"
is "the sound service does not answer" "fails: 126" "$(DUMP=1 no_input)"
rm "$work/sound/asked"
is "it is not started" "fails: 126" "$(RUNNING=wireplumber.service no_input)"
is "nothing manages the devices" "fails: 126" "$(RUNNING=pipewire.service no_input)"
is "by SSH" "fails: 126" "$(SSH_CONNECTION="192.0.2.1 1 192.0.2.2 22" no_input)"
is "in a session from another computer" "fails: 126" "$(REMOTE=yes no_input)"
is "then it is not even asked, which could start it" no "$([[ -e $work/sound/asked ]] && echo yes || echo no)"
rm "$work/sound/pw-dump"
ln -s /usr/bin/{bash,timeout,grep,realpath,dirname} "$work/sound/"
is "without the tool that asks it" "fails: 126" "$(PATH="$work/sound" answer no-sound-input)"

zip="$downloads/it's \$(the) [file] *.zip" run="$downloads/it's the file.run"
"$here/tests/fake-resolve" "$zip" 21.0.4
"$here/tests/fake-resolve" "$run" 21.0.4
other="it is neither the .zip file of DaVinci Resolve nor the .run file that it contains"
cut="it is not complete: download it again"
studio="it is DaVinci Resolve Studio: Pixodrome only installs the free version"

is "the .zip file" "" "$(answer judge "$zip")"
is "the .run file that it contains" "" "$(answer judge "$run")"
is "nothing has run it nor changed it" 644 "$(stat -c %a "$run")"
"$here/tests/fake-resolve" "$work/studio.zip" 21.0.4 Studio
"$here/tests/fake-resolve" "$work/studio.run" 21.0.4 Studio
refused "the .zip file of Studio" "$studio" "$work/studio.zip"
refused "the .run file of Studio" "$studio" "$work/studio.run"
"$here/tests/fake-appimage" "$work/other"
refused "the AppImage of other software" "$other" "$work/other"
echo page > "$work/page"
(cd "$work" && python3 -I -m zipfile -c other.zip page)
: > "$work/empty"
for file in "$work/page" "$work/empty" "$work/other.zip" /usr/bin/bash; do
    refused "another file: ${file##*/}" "$other" "$file"
done
for file in "$zip" "$run"; do
    head -c -5000 "$file" > "$work/part"
    refused "the ${file##*.} file without its last bytes" "$cut" "$work/part"
    head -c 4000 "$file" > "$work/part"
    refused "only the start of the ${file##*.} file" "$cut" "$work/part"
done
mkdir "$work/tools"
is "without the tools that read it" "fails: 127" "$(PATH="$work/tools" answer judge "$zip")"

store="$HOME/.local/share/pixodrome"
copy="$store/davinci-resolve-projects"
in_store() { (cd "$store" && find . -mindepth 1 -maxdepth 1 -printf '%P\n' | sort | xargs); }
folder="$store/davinci-resolve"
program="$folder/resolve/bin/resolve"
launcher="$folder/launcher"
entry="$HOME/.local/share/applications/pixodrome-davinci-resolve.desktop"
projects="$HOME/.local/share/DaVinciResolve"
prepared="$store/prepared-1-0"
no_space="there is not enough free space in your home directory
fails: 1"
# What the files of Resolve are once they are unpacked, with their rights.
tree() { (cd "$1" && { find . -type f -printf '%m %P\n' -o -printf '%y %m %P %l\n' && find . -type f -exec sha256sum {} +; } | sort); }
unsquashfs -no-xattrs -no-progress -quiet -d "$work/reference" -o "$("$here/system/pixodrome-appimage" "$run")" "$run" > /dev/null
reference="$(tree "$work/reference")"
# Everything of the home directory, but not the downloads.
home() { (cd "$HOME" && find . -mindepth 1 -not -path "./${downloads##*/}*" -not -path './.local/share/pixodrome/davinci-resolve/resolve/*' -not -type d | sort); }
state() {
    local installed=no kept=no
    ! "$script" installed || installed=yes
    ! "$script" kept || kept=yes
    echo "$installed $kept"
}
# As Pixodrome does, before it asks about the license.
prepare() {
    rm -rf "$prepared"
    mkdir -p "$prepared"
    answer prepare "$1" "$prepared"
}
# Then once the user has accepted it.
install() {
    answer install "$prepared"
    rm -rf "$prepared"
}

# Counted here: a folder takes nothing in tmpfs and Btrfs, and one block at least in ext4.
taken="$(find "$work/reference" -type f -printf '%s\n' -o -type d -printf '1\n' |
    awk '{ bytes += int(($1 + 4095) / 4096) * 4096 } END { printf "%.0f\n", bytes }')"
for file in "$run" "$zip"; do
    needed="$("$script" space "$file")"
    [[ $needed -ge $taken ]] || { echo "FAIL the space for ${file##*.}: $needed instead of $taken"; exit 1; }
    echo "ok   the space for the ${file##*.} file"
done

is "the .zip file is prepared" "Taking DaVinci_Resolve_21.0.4_Linux.run out of the .zip file" "$(prepare "$zip")"
is "its license, as a text" 'Nobody Ltd.

IMPORTANT: read this "agreement" & keep it.
1. You may use this software.' "$(cat "$prepared/license.txt")"
is "the .run file is out" "" "$(answer judge "$prepared/resolve.run")"
is "the .run file is prepared" "" "$(prepare "$run")"
is "it is not copied" "$run" "$(readlink "$prepared/resolve.run")"
# A name that says one thing, and a file that is another.
mkdir "$work/renamed"
cp "$work/studio.run" "$work/renamed/DaVinci_Resolve_21.0.4_Linux.run"
(cd "$work/renamed" && python3 -I -m zipfile -c renamed.zip DaVinci_Resolve_21.0.4_Linux.run)
is "Studio under another name" "$studio
fails: 1" "$(prepare "$work/renamed/renamed.zip" | tail -n 2)"
# Its end is there, but not all the rest.
printf 'xxxx' | dd of="$work/renamed/renamed.zip" bs=1 seek=5000 conv=notrunc status=none
is "a .zip file that was damaged" "$cut
fails: 1" "$(prepare "$work/renamed/renamed.zip" | tail -n 2)"
printf '#!/usr/bin/bash\nprintf "Avail\\n1000\\n"\n' > "$work/tools/df"
chmod +x "$work/tools/df"
is "no room once the size is known" "$no_space" "$(PATH="$work/tools:$PATH" prepare "$run")"

is "nothing is there yet" "no no" "$(state)"
is "nothing to repair" "DaVinci Resolve is no longer there: apply this again, and give its file
fails: 1" "$(answer install '')"
is "a prepared file that is gone" "the prepared file is no longer there
fails: 1" "$(answer install "$work/none")"
prepare "$run" > /dev/null
echo "Another text." > "$prepared/license.txt"
is "another license than the one that was shown" "the file has changed since its license was shown
fails: 1" "$(install)"
# What the real one says when the disk is full.
cat > "$work/tools/unsquashfs" <<'END'
#!/usr/bin/bash
[[ " $* " == *" -d "* ]] || exec /usr/bin/unsquashfs "$@"
for argument; do [[ $argument != */prepared-davinci-resolve/resolve ]] || mkdir "$argument"; done
echo "Write on output file failed because No space left on device" >&2
exit 1
END
chmod +x "$work/tools/unsquashfs"
rm "$work/tools/df"
prepare "$run" > /dev/null
is "a disk that is full" "Unpacking DaVinci Resolve
$no_space" "$(PATH="$work/tools:$PATH" install)"
rm "$work/tools/unsquashfs"
printf '#!/usr/bin/bash\necho "cp: error writing: No space left on device" >&2\nexit 1\n' > "$work/tools/cp"
chmod +x "$work/tools/cp"
prepare "$run" > /dev/null
is "a disk that is full from the start" "$no_space" "$(PATH="$work/tools:$PATH" install)"
rm "$work/tools/cp"
is "nothing of all this is left" "" "$(home)"

prepare "$zip" > /dev/null
sum="$(sha256sum < "$zip")"
is "it is installed" "Unpacking DaVinci Resolve" "$(install)"
all="./.local/share/applications/pixodrome-davinci-resolve.desktop
./.local/share/pixodrome/davinci-resolve/icon.png
./.local/share/pixodrome/davinci-resolve/launcher
./.local/share/pixodrome/davinci-resolve/license.txt"
is "all is there, and nothing else" "$all" "$(home)"
is "it is seen" "yes yes" "$(state)"
is "none of its files is changed" "$reference" "$(tree "$folder/resolve")"
is "the .zip file stays" "$sum" "$(sha256sum < "$zip")"
is "the license that was accepted" "1. You may use this software." "$(tail -n 1 "$folder/license.txt")"
# Resolve makes files that every user can change.
is "it is for this user alone" 700 "$(stat -c %a "$folder")"
is "the menu entry" "[Desktop Entry]
Type=Application
Name=DaVinci Resolve
Comment=Edit videos, correct their colors and mix their sound
Exec=\"$launcher\"
TryExec=$launcher
Icon=$folder/icon.png
Terminal=false
Categories=AudioVideo;AudioVideoEditing;Video;
StartupWMClass=resolve" "$(cat "$entry")"
is "its icon" "icon 21.0.4" "$(tail -n 1 "$folder/icon.png")"

# tests/davinci-resolve-launcher.sh tells on which card.
# shellcheck disable=SC2016  # for the false Resolve
is "its launcher opens it" "opened with: it works" "$("$launcher" -c 'echo "opened with: $1"' - "it works")"

for missing in "$entry" "$folder/icon.png" "$launcher"; do
    rm "$missing"
    is "missing: ${missing##*/}" "no yes" "$(state)"
    is "it is repaired without the file" "" "$(answer install '')"
    is "all is there again" "yes yes $all" "$(state) $(home)"
done
sed -i 's#^TryExec=.*#TryExec=/home/before/resolve#' "$entry"
is "an entry for a home directory that was renamed" "no yes" "$(state)"
is "that is repaired too" "yes yes" "$(answer install '')$(state)"
sed -i "s#$launcher#$program#" "$entry"
is "an entry from before the launcher" "no yes" "$(state)"
is "that is repaired without the file" "yes yes $launcher" \
    "$(answer install '')$(state) $(sed -n 's/^TryExec=//p' "$entry")"
echo "# before" >> "$launcher"
is "a launcher that Pixodrome has improved since" "no yes" "$(state)"
is "the new one takes its place" "yes yes" "$(answer install '')$(state)"

is "it is not open" "fails: 1" "$(answer open)"
# Stopped, and never ended by itself. By another way to the same folder, as on a computer whose home
# directories are elsewhere.
ln -s "$work/home" "$work/way"
for name in bin/resolve Onboarding/DaVinci_Resolve_Welcome; do
    "$folder/resolve/$name" -c 'kill -STOP $$' &
    pid=$!
    until [[ $(readlink "/proc/$pid/exe") == */"${name##*/}" ]]; do sleep 0.05; done
    is "it is open: $name" "" "$(answer open)"
    is "and by another way" "" "$(HOME="$work/way" answer open)"
    is "it is not removed then" "DaVinci Resolve is open: close it first
fails: 1" "$(answer remove)"
    kill -KILL "$pid"
    wait "$pid" 2> /dev/null || true
done
is "all of it is still there" "yes yes $all" "$(state) $(home)"

# What the user makes with it, wherever their own folders are.
mkdir -p "$projects"/{"Resolve Project Library/Resolve Projects",configs} "$HOME/.config" "$HOME/Mes vidéos/.gallery" "$HOME/Papiers"
echo project > "$projects/Resolve Project Library/Resolve Projects/Project.db"
printf '%s\n' "Local Database:$projects/Resolve Project Library:*:::DISK" "Big disk:/mnt/Big: disk/Projets:*:::DISK" \
    "Server:192.0.2.1:base:::POSTGRESQL" > "$projects/configs/.dblist"
# shellcheck disable=SC2016  # for the tool that reads it
printf '%s\n' 'XDG_VIDEOS_DIR="$HOME/Mes vidéos"' 'XDG_DOCUMENTS_DIR="$HOME/Papiers"' > "$HOME/.config/user-dirs.dirs"
is "the libraries of the projects" "$projects/Resolve Project Library
$projects/Resolve Project Library
/mnt/Big: disk/Projets" "$(answer libraries)"
is "the folders of the videos" "$HOME/Mes vidéos/Resolve Project Backups
$HOME/Mes vidéos/.gallery
$HOME/Mes vidéos/CacheClip" "$(answer media)"
is "the folder of the documents" "$HOME/Papiers/BlackmagicDesign/DaVinci Resolve" "$(answer documents)"
is "without any setting" "$HOME/Documents/BlackmagicDesign/DaVinci Resolve" "$(XDG_CONFIG_HOME="$work/none" answer documents)"

tables="$folder/resolve/LUT" kept="$projects/Added LUTs"
is "no color table is added" "fails: 1" "$(answer added-tables)"
mkdir -p "$tables/Mes LUT"
echo mine > "$tables/Mes LUT/soir d'été.cube"
echo mine > "$tables/ACES/two.cube"
is "color tables are added" "" "$(answer added-tables)"
# Another one of that name, from an earlier removal.
mkdir -p "$kept/ACES"
echo before > "$kept/ACES/two.cube"
others="$(home | grep -vxF "$all")"
is "it is removed" "" "$(answer remove)"
is "all that the user made stays, with their color tables" "$(sort <<< "$others
./.local/share/DaVinciResolve/Added LUTs/ACES/two.cube.~1~
./.local/share/DaVinciResolve/Added LUTs/Mes LUT/soir d'été.cube")" "$(home)"
is "those of the user, and the former one" "mine mine before" \
    "$(cat "$kept/Mes LUT/soir d'été.cube" "$kept/ACES/two.cube" "$kept/ACES/two.cube.~1~" | xargs)"
is "no folder of it" no "$([[ -e $store ]] && echo yes || echo no)"
is "it is no longer seen" "no no" "$(state)"
is "removed again" "" "$(answer remove)"

prepare "$zip" > /dev/null
install > /dev/null
is "installed again, the color tables of the user are back" "mine mine" \
    "$(cat "$tables/Mes LUT/soir d'été.cube" "$tables/ACES/two.cube" | xargs)"
is "and those of Resolve are the same, with no other one" "$reference" "$(tree "$folder/resolve" | grep -v -e 'Mes LUT' -e 'two.cube\( \|$\)')"
is "the projects are copied before a version that may change them" "project" \
    "$(cat "$copy/Resolve Project Library/Resolve Projects/Project.db")$(answer copied)"
is "and the projects" project "$(cat "$projects/Resolve Project Library/Resolve Projects/Project.db")"

# Its program was deleted, and only the file repairs that.
rm "$program"
is "without its program" "no no" "$(state)"
prepare "$run" > /dev/null
install > /dev/null
is "another one takes its place" "yes yes" "$(state)"
is "with the color tables" mine "$(cat "$tables/ACES/two.cube")"
is "nothing of the former one is left" "davinci-resolve davinci-resolve-projects" "$(in_store)"
# An update: a more recent file among the downloads, whatever is there beside.
sed -i '$a XDG_DOWNLOAD_DIR="$HOME/Mes téléchargements"' "$HOME/.config/user-dirs.dirs"
rm "$zip" "$run"
older="$work/DaVinci_Resolve_21.0.4_Linux.run"
"$here/tests/fake-resolve" "$older" 21.0.4
"$here/tests/fake-resolve" "$work/21.2.zip" 21.2
"$here/tests/fake-resolve" "$work/21.10.run" 21.10
is "without any file" "" "$(answer installed)"
cp "$older" "$downloads/"
is "with the file of the version that is there" "" "$(answer installed)"
"$here/tests/fake-resolve" "$downloads/DaVinci_Resolve_20.3.2_Linux.zip" 20.3.2
"$here/tests/fake-resolve" "$downloads/DaVinci_Resolve_Studio_21.10_Linux.zip" 21.10 Studio
head -c 4000 "$work/21.2.zip" > "$downloads/DaVinci_Resolve_21.2_Linux.zip"
is "with older ones, Studio, and a part of a recent one" "" "$(answer installed)"
rm "$downloads/DaVinci_Resolve_21.2_Linux.zip"
for name in "DaVinci_Resolve_21.2_Linux.zip" "DaVinci_Resolve_21.2_Linux(1).zip" "DaVinci_Resolve_21.10_Linux.run" \
    "DaVinci_Resolve_21.10_Linux (2).run"; do
    cp "$work/$(cut -d _ -f 3 <<< "$name").${name##*.}" "$downloads/$name"
    is "with a more recent one: $name" "fails: 10" "$(answer installed)"
    rm "$downloads/$name"
done
cp "$work/21.2.zip" "$downloads/DaVinci_Resolve_21.2_Linux.zip"
rm "$entry"
is "a missing entry comes before the update" "fails: 1" "$(answer installed)"
is "so it is repaired without the file, and the update is told the next time" "fails: 10" "$(answer install '')$(answer installed)"
rm "$downloads/DaVinci_Resolve_21.2_Linux.zip"
# The same names as in the question of Pixodrome.
mkdir "$work/names"
cp "$here"/system/pixodrome-{appimage,davinci-resolve,davinci-resolve-launcher} "$work/names/"
# shellcheck disable=SC2016  # for the tool itself
printf '#!/usr/bin/bash\nprintf "%%s\\n" "${@:2}" > "%s/names/asked"\n' "$work" > "$work/names/pixodrome-downloaded-file"
chmod +x "$work/names/pixodrome-downloaded-file"
"$work/names/pixodrome-davinci-resolve" installed
is "it looks for the file names of the catalogue" "$(python3 -I -c 'import sys, tomllib
for one in tomllib.load(open(sys.argv[1], "rb"))["modification"]:
    if one["id"] == "davinci-resolve": print(*one["file_names"], sep="\n")' "$here/modifications.toml")" "$(cat "$work/names/asked")"
refused "the version that is there" "it is DaVinci Resolve 21.0.4, which is already installed" "$older"
refused "an older .zip file" "it is DaVinci Resolve 20.3.2, older than the 21.0.4 that is installed: your projects may not open with it" \
    "$downloads/DaVinci_Resolve_20.3.2_Linux.zip"
rm "$downloads"/*
run="$older"

# It is installed in place of the former one, once the projects are copied.
big="$work/Big: disk/Projets" list="$projects/configs/.dblist"
content() { unsquashfs -no-xattrs -no-progress -quiet -d "$2" -o "$("$here/system/pixodrome-appimage" "$1")" "$1" > /dev/null; tree "$2"; }
recent="$(content "$work/21.10.run" "$work/reference-21.10")"
# What Resolve holds, without what the user added.
of_resolve() { tree "$folder/resolve" | grep -v -e 'Mes LUT' -e 'two.cube\( \|$\)' -e '\.license'; }
# The libraries that Resolve shows.
known() { printf '%s\n' "Local Database:$projects/Resolve Project Library:*:::DISK" "$@" > "$list"; }
known "Big disk:$big:*:::DISK"
mkdir -p "$big/Resolve Projects" "$folder/resolve/.license"
echo big > "$big/Resolve Projects/Project.db"
echo clip > "$big/not a project.mov"
echo serial > "$folder/resolve/.license/file"
head -c 5000000 /dev/zero > "$projects/Resolve Project Library/Resolve Projects/Settings"
needed="$("$script" space "$work/21.10.run")" taken="$(du -s --block-size=1 "$work/reference-21.10" | cut -f 1)"
is "the space for an update has the copy of the projects" yes "$([[ $needed -ge $((taken + 5000000)) ]] && echo yes || echo "$needed")"
rm "$projects/Resolve Project Library/Resolve Projects/Settings"
# From the installation above.
before_update="$(tree "$copy")"
unchanged() {
    is "$1: the former version is whole, and opens" "yes yes $reference" "$(state) $(of_resolve)"
    is "$1: the former copy too, and nothing else is there" "davinci-resolve davinci-resolve-projects $before_update" "$(in_store) $(tree "$copy")"
}
prepare "$work/21.10.run" > /dev/null
"$program" -c 'kill -STOP $$' &
pid=$!
until [[ $(readlink "/proc/$pid/exe") == */resolve ]]; do sleep 0.05; done
is "no update while it is open" "DaVinci Resolve is open: close it first
fails: 1" "$(install)"
kill -KILL "$pid"
wait "$pid" 2> /dev/null || true
unchanged "open"

# All of them can be copied, or there is no update.
cannot() {
    echo "your projects must be copied first, and these project libraries cannot be: $1. Connect the disk that is missing. If a library no longer exists, or is on a server, save what you need of it yourself, then remove it from the list in the Project Manager of DaVinci Resolve
fails: 10"
}
unplugged="$work/none/Projets"
known "Big disk:$big:*:::DISK" "Unplugged:$unplugged:*:::DISK" "Office:192.0.2.1:base:::POSTGRESQL"
both="$(cannot '"Unplugged" (not found), "Office" (on a server)')"
is "libraries that cannot be copied" "$both" "$(answer judge "$work/21.10.run")"
is "the .zip file too" "$both" "$(answer judge "$work/21.2.zip")"
cp "$work/21.2.zip" "$downloads/DaVinci_Resolve_21.2_Linux.zip"
is "the update is told all the same" "fails: 10" "$(answer installed)"
rm "$downloads/DaVinci_Resolve_21.2_Linux.zip"
refused "a file of the version that is there says so first" "it is DaVinci Resolve 21.0.4, which is already installed" "$older"
prepare "$work/21.10.run" > /dev/null
is "a disk that was unplugged since" "Unpacking DaVinci Resolve
$both" "$(install)"
unchanged "unplugged"
rm "$entry"
is "a repair needs none of them" "yes yes" "$(answer install '')$(state)"
known "Unplugged:$unplugged:*:::DISK"
mkdir -p "$unplugged"
is "the empty folder where a disk goes" "$(cannot '"Unplugged" (not found)')" "$(answer judge "$work/21.10.run")"
rmdir "$unplugged"
known
mv "$projects/Resolve Project Library" "$work/library"
is "Resolve was never opened" "" "$(answer judge "$work/21.10.run")"
ln -s "$unplugged" "$projects/Resolve Project Library"
is "its own library, on a disk that is not there" "$(cannot '"Local Database" (not found)')" "$(answer judge "$work/21.10.run")"
rm "$projects/Resolve Project Library"
mv "$work/library" "$projects/Resolve Project Library"
known "Big disk:$big:*:::DISK"
# root reads everything.
if [[ $EUID != 0 ]]; then
    chmod 000 "$big/Resolve Projects/Project.db"
    prepare "$work/21.10.run" > /dev/null
    is "projects that cannot be copied" "Unpacking DaVinci Resolve
Copying your projects
your projects could not be copied, so this version of DaVinci Resolve is not installed
fails: 1" "$(install)"
    chmod 600 "$big/Resolve Projects/Project.db"
    unchanged "not copied"
fi
# shellcheck disable=SC2016  # for the tool itself
printf '#!/usr/bin/bash\n[[ "$*" != *"/projects/"* ]] || { echo "cp: No space left on device" >&2; exit 1; }\nexec /usr/bin/cp "$@"\n' > "$work/tools/cp"
chmod +x "$work/tools/cp"
prepare "$work/21.10.run" > /dev/null
is "no room for the copy of the projects" "$no_space" "$(PATH="$work/tools:$PATH" install | tail -n 2)"
rm "$work/tools/cp"
unchanged "no room"

# Since the installation above, the user has removed a color table, and changed two of them. The new
# version has its own one.cube.
rm -r "$tables/Mes LUT"
echo changed > "$tables/ACES/two.cube"
echo my one > "$tables/ACES/one.cube"
sed -i '\#^LUT/ACES/one.cube$#d' "$folder/resolve/filelist.txt"
settings="$(tree "$projects/configs")"
newer="$downloads/DaVinci_Resolve_21.10_Linux.zip"
"$here/tests/fake-resolve" "$newer" 21.10 "" "You may use this newer software."
prepare "$newer" > /dev/null
is "it is updated" "Unpacking DaVinci Resolve
Copying your projects" "$(install | tail -n 2)"
is "nothing more to do" "" "$(answer installed)"
rm "$newer"
is "all the new version, and nothing of the former one" "$(sed '/License.html/d' <<< "$recent")" "$(of_resolve | sed '/License.html/d')"
is "its license" "1. You may use this newer software." "$(tail -n 1 "$folder/license.txt")"
is "its icon" "icon 21.10" "$(tail -n 1 "$folder/icon.png")"
is "the color tables of the user, as they were" "./ACES/one.cube ./ACES/two.cube ./Film Looks.cube changed" \
    "$(cd "$tables" && find . -type f | sort | paste -s -d ' ') $(cat "$tables/ACES/two.cube")"
is "the one that would take the place of another stays with the projects" "my one" "$(cat "$kept/ACES/one.cube")"
is "their .license" serial "$(cat "$folder/resolve/.license/file")"
is "their settings" "$settings" "$(tree "$projects/configs")"
is "a copy of the projects, for them alone" "700 project big" \
    "$(stat -c %a "$copy") $(cat "$copy/Resolve Project Library/Resolve Projects/Project.db" "$copy/Projets/Resolve Projects/Project.db" | xargs)"
is "which is said" "" "$(answer copied)"
is "with nothing that was left out" "fails: 1" "$(answer not-copied)"
is "of nothing else" 2 "$(find "$copy" -type f | wc -l)"
is "and nothing is left" "davinci-resolve davinci-resolve-projects" "$(in_store)"
refused "the former version" "it is DaVinci Resolve 21.0.4, older than the 21.10 that is installed: your projects may not open with it" "$older"
rm "$entry"
is "a repair does not say that it copied them" "fails: 1" "$(answer install '')$(answer copied)"
is "it is removed after an update" "" "$(answer remove)"
is "but not the copy of the projects" "davinci-resolve-projects" "$(in_store)"

# Installed again, when no Resolve can change the list of libraries: it says what is not copied, and
# the former copy of that stays, whatever has its name now.
echo changed > "$projects/Resolve Project Library/Resolve Projects/Project.db"
mkdir -p "$work/second/Projets"
echo other > "$work/second/Projets/Project.db"
mv "$big" "$work/unplugged"
known "Big disk:$big:*:::DISK" "Other:$work/second/Projets:*:::DISK" "Office:192.0.2.1:base:::POSTGRESQL"
prepare "$work/21.10.run" > /dev/null
is "installed again without all of its libraries" 'Unpacking DaVinci Resolve
Copying your projects
These project libraries are not copied: "Big disk" (not found), "Office" (on a server)' "$(install)"
is "which is said" '"Big disk" (not found), "Office" (on a server)' "$(answer copied)$(answer not-copied)"
is "all that can be is copied, and the rest is as it was" "Projets 2/Resolve Projects/Project.db:big
Projets/Project.db:other
Resolve Project Library/Resolve Projects/Project.db:changed" "$(cd "$copy" && grep -r . | sort)"
"$script" remove
rm "$work/second/Projets/Project.db"
mv "$projects/Resolve Project Library" "$work/library"
prepare "$work/21.10.run" > /dev/null
install > /dev/null
is "without anything to copy, the former copy stays, and is not said" "3 fails: 1" "$(find "$copy" -type f | wc -l) $(answer copied)"
mv "$work/library" "$projects/Resolve Project Library"
"$script" remove
rm -r "$copy"

"$script" remove
rm -r "$projects" "$HOME/.config" "$HOME/Mes vidéos" "$HOME/Papiers"

# Killed before each command that it runs, one after the other: Resolve is whole, or it is not there.
# Each command adds its line, and never rewrites the others: those of a pipe start together.
mkdir "$work/killing"
for tool in cat chmod cmp comm cp cut dirname find flock grep head ls mkdir mv od realpath rm rmdir sed sort stat sync tr unsquashfs; do
    # shellcheck disable=SC2016  # for the tool itself
    printf '#!/usr/bin/bash\necho >> "$STARTED"\nmapfile started < "$STARTED"\n((${#started[@]} <= ALLOWED)) || kill -KILL 0\nexec /usr/bin/%s "$@"\n' "$tool" > "$work/killing/$tool"
    chmod +x "$work/killing/$tool"
done
export STARTED="$work/started"
# In a group of its own. Fails once it was not killed.
killed_before() {
    local code=0
    : > "$STARTED"
    (ALLOWED="$1" PATH="$work/killing:$PATH" setsid --wait "$script" "${@:2}" || exit) > "$work/last" 2>&1 || code=$?
    [[ $code != 0 ]] || return 1
    [[ $code == 137 ]] || { echo "FAIL it ends by itself with $code: $(cat "$work/last")"; exit 1; }
}
# The menu entry, as long as it is there. It never waits for the next time that Pixodrome comes.
entry_opens() {
    [[ -e $entry ]] || return 0
    [[ $("$(sed -n 's/^TryExec=//p' "$entry")" -c 'echo open' 2> /dev/null) == open && -s $(sed -n 's/^Icon=//p' "$entry") ]] ||
        { echo "FAIL $1: the menu entry opens nothing, or has no icon"; exit 1; }
}
whole_or_absent() {
    entry_opens "$1"
    if "$script" kept; then
        [[ $(tree "$folder/resolve") == "$reference" ]] || { echo "FAIL $1: a part of it is missing"; exit 1; }
    else
        [[ ! -e $folder ]] || { echo "FAIL $1: a part of it is there"; exit 1; }
    fi
}
prepare "$run" > /dev/null
count=0
while killed_before "$count" install "$prepared"; do
    whole_or_absent "an installation killed after $count commands"
    ! "$script" kept || "$script" remove
    count=$((count + 1))
done
[[ $count -gt 20 ]] || { echo "FAIL killed only $count times"; exit 1; }
is "killed $count times while it was installed, it is whole or absent, and the next time ends it" "yes yes" "$(state)"
rm -r "$prepared"

# The same for four updates in a row, each one killed everywhere: the former version, or the new one,
# always in its menu entry. The copy of the projects is always the whole of one of them. What a kill
# leaves is there for the next one.
library="$projects/Resolve Project Library/Resolve Projects"
mkdir -p "$library" "$work/ready"
"$script" remove
prepare "$run" > /dev/null
install > /dev/null
former="$reference" count=0
for update in 1 2 3 4; do
    version="21.$((9 + update))"
    "$here/tests/fake-resolve" "$work/$version.run" "$version"
    recent="$(content "$work/$version.run" "$work/new-$version")"
    mkdir "$work/ready/$version"
    "$script" prepare "$work/$version.run" "$work/ready/$version"
    echo "before $version" > "$library/Project.db"
    # Pixodrome left one there, before the first version of all this was published.
    [[ $update != 3 ]] || mkdir -p "$folder/projects/Resolve Project Library"
    mv "$store" "$work/former-$version"
    cp -a "$work/former-$version" "$store"
    copied="$(cat "$copy"/*/*/Project.db 2> /dev/null || true)" cut=0
    while killed_before "$cut" install "$work/ready/$version"; do
        when="update $update killed after $cut commands"
        left="$(tree "$folder/resolve")"
        [[ $left == "$former" || $left == "$recent" ]] || { echo "FAIL $when: a part is missing"; exit 1; }
        entry_opens "$when"
        there="$(cat "$copy"/*/*/Project.db 2> /dev/null || true)"
        [[ $there == "$copied" || $there == "before $version" ]] || { echo "FAIL $when: no copy"; exit 1; }
        if [[ $left == "$recent" ]]; then
            [[ $there == "before $version" ]] || { echo "FAIL $when: updated before the copy"; exit 1; }
            rm -r "$store"
            cp -a "$work/former-$version" "$store"
        fi
        cut=$((cut + 1)) count=$((count + 1))
    done
    is "update $update: killed $cut times, one of the two versions is whole, and the next time ends it" "yes yes $recent" \
        "$(state) $(tree "$folder/resolve")"
    is "update $update: a single copy of the projects, and nothing else" "before $version
copy.txt icon.png launcher license.txt resolve
davinci-resolve davinci-resolve-projects" "$(cat "$copy"/*/*/Project.db)
$(find "$folder" -mindepth 1 -maxdepth 1 -printf '%P\n' | sort | xargs)
$(in_store)"
    former="$recent"
done
[[ $count -gt 200 ]] || { echo "FAIL killed only $count times"; exit 1; }
rm -r "$copy" "$projects" "$folder"
prepare "$run" > /dev/null
install > /dev/null
is "and no big file is forgotten" davinci-resolve "$(ls -A "$store")"
echo mine > "$folder/resolve/LUT/mine.cube"
count=0
while killed_before "$count" remove; do
    if "$script" kept; then
        [[ -e $folder/resolve/LUT/mine.cube ]] || { echo "FAIL the color table left first"; exit 1; }
        rm "$folder/resolve/LUT/mine.cube"
        whole_or_absent "a removal killed after $count commands"
        echo mine > "$folder/resolve/LUT/mine.cube"
    else
        whole_or_absent "a removal killed after $count commands"
        prepare "$run" > /dev/null
        install > /dev/null
        echo mine > "$folder/resolve/LUT/mine.cube"
    fi
    count=$((count + 1))
done
is "killed $count times while it was removed, it is whole or absent, and the color table stays" "no no mine" \
    "$(state) $(cat "$kept/mine.cube")"
is "and nothing else stays" no "$([[ -e $store ]] && echo yes || echo no)"

prepare "$run" > /dev/null
is "a home directory that a menu entry cannot hold" "the name of the home directory has a character that a menu entry cannot hold
fails: 1" "$(HOME="$work/\$home" answer install "$prepared")"
is "nor a computer without one" "fails: 126" "$(HOME='' answer installed)"
