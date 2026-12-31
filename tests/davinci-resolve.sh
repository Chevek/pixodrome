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
folder="$store/davinci-resolve"
program="$folder/resolve/bin/resolve"
launcher="$folder/launcher"
entry="$HOME/.local/share/applications/pixodrome-davinci-resolve.desktop"
projects="$HOME/.local/share/DaVinciResolve"
prepared="$store/prepared-1-0"
no_space="there is not enough free space in your home directory
fails: 1"
# What the files of Resolve are once they are unpacked, with their rights.
tree() { (cd "$1" && find . -type f -printf '%m %P ' -exec sha256sum {} \; -o -printf '%y %m %P %l\n' | sed 's# \./.*##' | sort); }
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

taken="$(du -s --block-size=1 "$work/reference" | cut -f 1)"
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
is "and those of Resolve are the same" "$reference" "$(tree "$folder/resolve" | grep -v -e 'Mes LUT' -e two.cube)"
is "and the projects" project "$(cat "$projects/Resolve Project Library/Resolve Projects/Project.db")"

# Its program was deleted, and only the file repairs that.
rm "$program"
is "without its program" "no no" "$(state)"
prepare "$run" > /dev/null
install > /dev/null
is "another one takes its place" "yes yes" "$(state)"
is "with the color tables" mine "$(cat "$tables/ACES/two.cube")"
is "nothing of the former one is left" davinci-resolve "$(ls -A "$store")"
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
for file in "$work/21.2.zip" "$work/21.10.run"; do
    cp "$file" "$downloads/DaVinci_Resolve_new_Linux.${file##*.}"
    is "with a more recent one: ${file##*/}" "fails: 10" "$(answer installed)"
    is "and an entry that is missing" "fails: 10" "$(mv "$entry" "$work/entry"; answer installed; mv "$work/entry" "$entry")"
    rm "$downloads/DaVinci_Resolve_new_Linux.${file##*.}"
done
refused "the version that is there" "it is DaVinci Resolve 21.0.4, which is already installed" "$older"
refused "an older .zip file" "it is DaVinci Resolve 20.3.2, older than the 21.0.4 that is installed: your projects may not open with it" \
    "$downloads/DaVinci_Resolve_20.3.2_Linux.zip"
rm "$downloads"/*
run="$older"

# It is installed in place of the former one, once the projects are copied.
copy="$store/davinci-resolve-projects" big="$work/Big: disk/Projets"
content() { unsquashfs -no-xattrs -no-progress -quiet -d "$2" -o "$("$here/system/pixodrome-appimage" "$1")" "$1" > /dev/null; tree "$2"; }
recent="$(content "$work/21.10.run" "$work/reference-21.10")"
# What Resolve holds, without what the user added.
of_resolve() { tree "$folder/resolve" | grep -v -e 'Mes LUT' -e two.cube -e '\.license'; }
printf '%s\n' "Local Database:$projects/Resolve Project Library:*:::DISK" "Big disk:$big:*:::DISK" \
    "Unplugged:$work/none/Projets:*:::DISK" > "$projects/configs/.dblist"
mkdir -p "$big/Resolve Projects" "$folder/resolve/.license"
echo big > "$big/Resolve Projects/Project.db"
echo clip > "$big/not a project.mov"
echo serial > "$folder/resolve/.license/file"
head -c 5000000 /dev/zero > "$projects/Resolve Project Library/Resolve Projects/Settings"
needed="$("$script" space "$work/21.10.run")" taken="$(du -s --block-size=1 "$work/reference-21.10" | cut -f 1)"
is "the space for an update has the copy of the projects" yes "$([[ $needed -ge $((taken + 5000000)) ]] && echo yes || echo "$needed")"
rm "$projects/Resolve Project Library/Resolve Projects/Settings"
settings="$(tree "$projects/configs")"
in_store() { (cd "$store" && find . -mindepth 1 -maxdepth 1 -printf '%P\n' | sort | xargs); }
unchanged() {
    is "$1: the former version is whole, and opens" "yes yes $reference" "$(state) $(of_resolve)"
    is "$1: nothing else is there" "davinci-resolve" "$(ls -A "$store")"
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
chmod 000 "$big/Resolve Projects/Project.db"
prepare "$work/21.10.run" > /dev/null
is "projects that cannot be copied" "Unpacking DaVinci Resolve
a project library cannot be reached: it is not copied
Copying your projects
your projects could not be copied, so DaVinci Resolve is not updated
fails: 1" "$(install)"
chmod 600 "$big/Resolve Projects/Project.db"
unchanged "not copied"
# shellcheck disable=SC2016  # for the tool itself
printf '#!/usr/bin/bash\n[[ "$*" != *"/projects/"* ]] || { echo "cp: No space left on device" >&2; exit 1; }\nexec /usr/bin/cp "$@"\n' > "$work/tools/cp"
chmod +x "$work/tools/cp"
prepare "$work/21.10.run" > /dev/null
is "no room for the copy of the projects" "$no_space" "$(PATH="$work/tools:$PATH" install | tail -n 2)"
rm "$work/tools/cp"
unchanged "no room"
is "no copy is said" "fails: 1" "$(answer copied)"

"$here/tests/fake-resolve" "$downloads/DaVinci_Resolve_21.10_Linux.zip" 21.10 "" "You may use this newer software."
prepare "$downloads/DaVinci_Resolve_21.10_Linux.zip" > /dev/null
is "it is updated" "Unpacking DaVinci Resolve
a project library cannot be reached: it is not copied
Copying your projects" "$(install)"
is "nothing more to do" "" "$(answer installed)"
rm "$downloads"/*
is "all the new version, and nothing of the former one" "$(sed '/License.html/d' <<< "$recent")" "$(of_resolve | sed '/License.html/d')"
is "its license" "1. You may use this newer software." "$(tail -n 1 "$folder/license.txt")"
is "its icon" "icon 21.10" "$(tail -n 1 "$folder/icon.png")"
is "the color tables and .license of the user" "mine mine serial" \
    "$(cat "$tables/Mes LUT/soir d'été.cube" "$tables/ACES/two.cube" "$folder/resolve/.license/file" | xargs)"
is "their settings" "$settings" "$(tree "$projects/configs")"
is "a copy of the projects, for them alone" "700 project big" \
    "$(stat -c %a "$copy") $(cat "$copy/Resolve Project Library/Resolve Projects/Project.db" "$copy/Projets/Resolve Projects/Project.db" | xargs)"
is "which is said" "" "$(answer copied)"
is "of nothing else" 2 "$(find "$copy" -type f | wc -l)"
is "and nothing is left" "davinci-resolve davinci-resolve-projects" "$(in_store)"
refused "the former version" "it is DaVinci Resolve 21.0.4, older than the 21.10 that is installed: your projects may not open with it" "$older"
echo changed > "$projects/Resolve Project Library/Resolve Projects/Project.db"
rm -r "$big"
"$here/tests/fake-resolve" "$work/21.11.run" 21.11
prepare "$work/21.11.run" > /dev/null
install > /dev/null
is "after another update, only the last copy stays" "changed davinci-resolve davinci-resolve-projects" "$(cat "$copy"/*/*/Project.db) $(in_store)"
is "it is removed after an update" "" "$(answer remove)"
is "but not the copy of the projects" "changed davinci-resolve-projects" "$(cat "$copy"/*/*/Project.db) $(in_store)"
rm -r "$store"

"$script" remove
rm -r "$projects" "$HOME/.config" "$HOME/Mes vidéos" "$HOME/Papiers"

# Killed before each command that it runs, one after the other: Resolve is whole, or it is not there.
mkdir "$work/killing"
for tool in cat chmod cmp comm cp cut dirname find flock grep head mkdir mv od realpath rm rmdir sed sort stat sync tr unsquashfs; do
    # shellcheck disable=SC2016  # for the tool itself
    printf '#!/usr/bin/bash\nread -r left < "$LEFT"\necho $((left - 1)) > "$LEFT"\n((left > 0)) || kill -KILL 0\nexec /usr/bin/%s "$@"\n' "$tool" > "$work/killing/$tool"
    chmod +x "$work/killing/$tool"
done
export LEFT="$work/left"
# In a group of its own. Fails once it was not killed.
killed_before() {
    local code=0
    echo "$1" > "$LEFT"
    (PATH="$work/killing:$PATH" setsid --wait "$script" "${@:2}" || exit) > "$work/last" 2>&1 || code=$?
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

# The same for an update: the former one, or the new one, always in its menu entry. The copy of the
# projects is always the whole of one of them.
library="$projects/Resolve Project Library/Resolve Projects"
mkdir -p "$library"
echo now > "$library/Project.db"
"$script" remove
prepare "$run" > /dev/null
install > /dev/null
mkdir -p "$copy/Resolve Project Library/Resolve Projects"
echo before > "$copy/Resolve Project Library/Resolve Projects/Project.db"
prepare "$work/21.10.run" > /dev/null
mv "$store" "$work/former"
count=0
while
    rm -rf "$store"
    cp -a "$work/former" "$store"
    killed_before "$count" install "$prepared"
do
    left="$(tree "$folder/resolve")"
    [[ $left == "$reference" || $left == "$recent" ]] || { echo "FAIL killed after $count commands: a part is missing"; exit 1; }
    entry_opens "an update killed after $count commands"
    [[ $(cat "$copy"/*/*/Project.db) == @(before|now) ]] || { echo "FAIL killed after $count commands: no copy"; exit 1; }
    [[ $left == "$reference" || $(cat "$copy"/*/*/Project.db) == now ]] || { echo "FAIL updated before the copy"; exit 1; }
    count=$((count + 1))
done
is "killed $count times while it was updated, one of the two versions is whole, and the next time ends it" "yes yes $recent now" \
    "$(state) $(tree "$folder/resolve") $(cat "$copy"/*/*/Project.db)"
rm -r "$prepared" "$copy" "$projects" "$folder"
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
