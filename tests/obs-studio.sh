#!/usr/bin/bash
# Tests what tells where a Flatpak comes from, and what the catalogue makes of it for OBS Studio and
# its plugins, and how each OBS Studio leaves, with a fake Flatpak, a fake RPM and a fake DNF.
set -euo pipefail
here="$(cd "$(dirname "$0")/.." && pwd)"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
export PIXODROME_ROOT="$work/root" PATH="$work/bin:/usr/bin" FAKES="$work" HOME="$work/home"
unset XDG_DATA_HOME FLATPAK_USER_DIR
installation="$PIXODROME_ROOT/var/lib/flatpak"
mkdir -p "$work/bin" "$installation"/{app,runtime}
fail() { echo "FAIL $1"; exit 1; }
is() {
    if [[ $2 == "$3" ]]; then echo "ok   $1"; else fail "$1: expected '$2', got '$3'"; fi
}

# As Flatpak 1.18.6 answers: the same exit code for what is not there and for what it cannot read. It
# refuses what another repository brought, and may say that it succeeds without replacing anything.
cat > "$work/bin/flatpak" <<'END'
#!/usr/bin/bash
[[ ! -e $FAKES/without-flatpak ]] || exit 127
root="$PIXODROME_ROOT/var/lib/flatpak"
kind=app
[[ ${*: -1} != *.Plugin.* ]] || kind=runtime
here="$root/$kind/${*: -1}"
case "$*" in
    "info --system --show-origin "*)
        [[ ! -s $here/origin ]] || { cat "$here/origin"; exit 0; }
        echo "error: $4/*unspecified*/*unspecified* not installed" >&2
        exit 1
        ;;
    "info --user "*) [[ -s ${XDG_DATA_HOME:-$HOME/.local/share}/flatpak/app/$3/origin ]] ;;
    "list --system --runtime --columns=application,origin")
        for origin in "$root"/runtime/*/origin; do
            printf '%s\t%s\n' "$(basename "$(dirname "$origin")")" "$(< "$origin")"
        done
        ;;
    "install --system --noninteractive "*)
        echo "flatpak ${*:4}" >> "$FAKES/changes"
        ! grep -qsx "$*" "$FAKES/unreachable" || exit 1
        ! grep -qsx "$*" "$FAKES/too-old" || exit 0
        [[ $4 == --reinstall || ! -e $here ]] || [[ $(< "$here/origin") == "$4" ]] || exit 1
        mkdir -p "$here"
        echo "${*: -2:1}" > "$here/origin"
        ;;
    "uninstall --system --noninteractive "*)
        echo "flatpak uninstall ${*:4}" >> "$FAKES/changes"
        rm -r "$here"
        # Its plugins leave with it.
        [[ $4 != --app ]] || rm -rf "$root/runtime/$5".Plugin.*
        ;;
    *) exit 99 ;;
esac
END
cat > "$work/bin/rpm" <<'END'
#!/usr/bin/bash
case "$1" in
    -q)
        missing=0
        for package in "${@:2}"; do grep -qx "$package" "$FAKES/packages" || missing=$((missing + 1)); done
        exit "$missing"
        ;;
    -qa) for package in "${@:4}"; do grep -x "$package" "$FAKES/packages" || true; done ;;
    -e)
        [[ $2 == --test && ! -e $FAKES/needed ]] || exit 1
        # Each other package of this name, except the library, needs it.
        printf '%s\n' "${@:3}" > "$FAKES/leaving"
        ! grep '^obs-studio' "$FAKES/packages" | grep -v hook-libs | grep -qvxFf "$FAKES/leaving"
        ;;
    *) exit 99 ;;
esac
END
cat > "$work/bin/dnf" <<'END'
#!/usr/bin/bash
echo "dnf $1 ${*:3}" >> "$FAKES/changes"
case "$1" in
    install) printf '%s\n' "${@:4}" >> "$FAKES/packages" ;;
    remove)
        for package in "${@:3}"; do sed -i "/^$package\(\.x86_64\|\.i686\)\?$/d" "$FAKES/packages"; done
        ;;
esac
END
cat > "$work/bin/pgrep" <<'END'
#!/usr/bin/bash
[[ $* == "-x obs" ]] || exit 99
exit "$(cat "$FAKES/open" 2> /dev/null || echo 1)"
END
cat > "$work/bin/modprobe" <<'END'
#!/usr/bin/bash
echo "modprobe $*" >> "$FAKES/changes"
END
chmod +x "$work"/bin/*
library="obs-studio-plugin-vkcapture-hook-libs"
printf '%s\n' rpm "$library.x86_64" "$library.i686" > "$work/packages"

# An application or one of its plugins, from this repository.
bring() {
    mkdir -p "$installation/$1/$2"
    echo "$3" > "$installation/$1/$2/origin"
}
obs=com.obsproject.Studio
from() {
    local code=0
    "$here/system/pixodrome-flatpak-from" "$@" 2> /dev/null || code=$?
    echo "$code"
}
is "nothing is installed" 1 "$(from flathub $obs)"
bring app $obs fedora
is "the same application of another repository" 1 "$(from flathub $obs)"
is "it has its own origin" 0 "$(from fedora $obs)"
bring app $obs flathub
is "the one of Flathub" 0 "$(from flathub $obs)"
: > "$installation/app/$obs/origin"
is "it is there, but Flatpak cannot tell anything of it" 126 "$(from flathub $obs)"
is "without Flatpak, nothing tells" 127 "$(PATH=/nowhere from flathub $obs)"
bring app $obs flathub

# The script of this field, for OBS Studio or a leftover, with the scripts of this repository.
field() {
    python3 -I -c '
import sys, tomllib
catalogue = tomllib.load(open(sys.argv[1], "rb"))
entries = catalogue["modification"] + catalogue["leftover"]
print(next(entry for entry in entries if entry["id"] == sys.argv[3])[sys.argv[2]])
' "$here/modifications.toml" "$1" "${2:-obs-studio}" |
        sed "s#/usr/libexec/pixodrome/#$here/system/#g" > "$work/field"
    local options=-p
    [[ $1 != *commands ]] || options=-ep
    /usr/bin/bash "$options" "$work/field" 2> /dev/null || echo "fails: $?"
}
plugins=(OBSVkCapture PipeWireAudioCapture BackgroundRemoval MoveTransition WaylandHotkeys GStreamerVaapi
    Gstreamer DroidCam)
is "OBS Studio is there without its plugins" "" "$(field check)"
is "they are all missing" "$(printf 'plugin %s\n' "${plugins[@]}")" "$(field check_parts)"
for plugin in "${plugins[@]}"; do bring runtime "$obs.Plugin.$plugin" flathub; done
bring runtime "$obs.Plugin.SceneSwitcher" flathub
is "nothing is missing" "" "$(field check_parts)"
bring runtime "$obs.Plugin.DroidCam" fedora
printf '%s\n' rpm "$library.x86_64" > "$work/packages"
is "a plugin of another repository and half of the library" \
    $'plugin DroidCam\nlibrary that captures games' "$(field check_parts)"
: > "$installation/runtime/$obs.Plugin.OBSVkCapture/origin"
is "a plugin that Flatpak cannot read" "fails: 126" "$(field check_parts)"
bring runtime "$obs.Plugin.OBSVkCapture" flathub
# RPM answers as if nothing were installed.
: > "$work/packages"
is "RPM cannot read its packages: the library is not said to be missing" $'plugin DroidCam\nfails: 126' "$(field check_parts)"

# The computer as at first, with this OBS Studio of Fedora, or none.
start() {
    rm -rf "$installation"/{app,runtime}/* "$work"/{changes,needed,unreachable,too-old,open,without-flatpak}
    echo rpm > "$work/packages"
    case "$1" in
        package) printf '%s\n' rpm obs-studio obs-studio-libs obs-studio-plugin-vkcapture > "$work/packages" ;;
        flatpak)
            bring app $obs fedora
            bring runtime "$obs.Plugin.DroidCam" fedora
            bring runtime "$obs.Plugin.Browser" fedora
            ;;
    esac
}
applied() { field "${1:-commands}" > /dev/null; if [[ -s $work/changes ]]; then cat "$work/changes"; fi; }
found() {
    local leftover
    for leftover in obs-studio-package obs-studio-fedora-flatpak; do
        [[ $(field check $leftover) == *"fails: "* ]] || echo $leftover
    done
}
origins() { flatpak list --system --runtime --columns=application,origin | cut -f 2 | sort | uniq -c | xargs; }

start none
is "nothing of Fedora is there" "" "$(found)"
own() { field check obs-studio-user | grep fails || echo there; }
is "nor one of the user alone" "fails: 1" "$(own)"
folder="$HOME/.local/share/flatpak"
mkdir -p "$folder/app/$obs"
is "one of the user that Flatpak cannot read" "fails: 126" "$(own)"
echo flathub > "$folder/app/$obs/origin"
is "one of the user alone" there "$(own)"
is "it is not the one of all the users" "fails: 1" "$(field check)"
# Root asks with the rights of the user, but never has these variables: both must answer the same.
is "whatever the session says of its folders" there "$(XDG_DATA_HOME="$work/data" FLATPAK_USER_DIR="$work/data/flatpak" own)"
rm -r "$folder"
mkdir -p "$work/data/flatpak/app/$obs"
is "one in another folder, that root cannot find, is not looked for" "fails: 1" \
    "$(XDG_DATA_HOME="$work/data" FLATPAK_USER_DIR="$work/data/flatpak" own)"
is "none is left" "fails: 1" "$(own)"
is "without Flatpak, there is none" "fails: 1" "$(PATH=/nowhere /usr/bin/bash -p "$work/field" || echo "fails: $?")"

start package
is "the package of Fedora is found" obs-studio-package "$(found)"
is "OBS Studio of Flathub comes first, then the packages leave" \
    "flatpak flathub $obs
dnf remove obs-studio obs-studio-libs obs-studio-plugin-vkcapture" "$(applied | head -n 2)"
is "only the library that captures games is left" "rpm $library.x86_64 $library.i686" "$(xargs < "$work/packages")"
is "nothing is missing" "" "$(field check)$(field check_parts)"

# All those that need it on Fedora 44 and 45, from Fedora, RPM Fusion and Terra (dnf repoquery).
start package
of_fedora=(obs-studio obs-studio-{devel,libs}
    obs-studio-plugin-{browser,distroav,droidcam,pwvideo,vaapi,vkcapture,vlc-video,webkitgtk,x264})
printf '%s\n' rpm "${of_fedora[@]}" > "$work/packages"
is "all its plugins leave with it, those of RPM Fusion too" "dnf remove ${of_fedora[*]}" \
    "$(applied | sed -n 2p)"
is "nothing of it is left" "rpm $library.x86_64 $library.i686" "$(xargs < "$work/packages")"

start package
echo "install --system --noninteractive flathub $obs" > "$work/unreachable"
is "Flathub cannot be reached" "flatpak flathub $obs" "$(applied)"
is "the package stays" obs-studio-package "$(found)"
start package
: > "$work/needed"
is "nothing changes if another package needs those that leave" "" "$(applied)"

start flatpak
is "the Flatpak of Fedora is found" obs-studio-fedora-flatpak "$(found)"
is "it is not the one of Flathub" "fails: 1" "$(field check)"
is "it is replaced at once, never removed first, then its plugins leave" \
    "flatpak --reinstall flathub $obs
flatpak uninstall $obs.Plugin.Browser
flatpak uninstall $obs.Plugin.DroidCam" "$(applied | head -n 3)"
is "nothing is missing" "" "$(field check)$(field check_parts)"
is "all the plugins come from Flathub" "8 flathub" "$(origins)"

start flatpak
echo "install --system --noninteractive --reinstall flathub $obs" > "$work/too-old"
is "Flatpak says that it succeeds, but keeps the one of Fedora" "flatpak --reinstall flathub $obs" "$(applied)"
is "its plugins stay too" "2 fedora" "$(origins)"

for kind in package flatpak; do
    start "$kind"
    echo 0 > "$work/open"
    is "the one of Fedora is open: it says so ($kind)" \
        "OBS Studio is open, perhaps without a window or by another user: quit it, then apply this again
fails: 1" "$(field commands | tail -n 2)"
    is "and nothing changes ($kind)" "" "$(applied)"
    echo 3 > "$work/open"
    is "nothing tells whether it is open: nothing changes ($kind)" "" "$(applied)"
done
start none
echo 0 > "$work/open"
is "there is nothing to replace: what is open does not matter" "flatpak flathub $obs" "$(applied | head -n 1)"

start flatpak
: > "$work/packages"
is "RPM cannot tell whether the packages of Fedora are there: nothing changes" "" "$(applied)"

for kind in package flatpak; do
    start "$kind"
    mkdir -p "$installation/app/$obs"
    : > "$installation/app/$obs/origin"
    is "nothing tells where the Flatpak comes from ($kind)" "fails: 126" "$(field check)"
    is "nothing is replaced on a guess ($kind)" "" "$(applied)"
done

field check > /dev/null
is "without Flatpak, the one of Flathub is not there" 1 "$(code=0; PATH=/nowhere /usr/bin/bash -p "$work/field" || code=$?; echo $code)"

# Wherever it comes from. The library that captures games is there, and the virtual camera with the
# kernel of CachyOS.
with_all() {
    start "$1"
    printf '%s\n' "$library.x86_64" "$library.i686" >> "$work/packages"
    mkdir -p "$PIXODROME_ROOT/etc/modules-load.d"
    echo v4l2loopback > "$PIXODROME_ROOT/etc/modules-load.d/pixodrome-camera.conf"
    if [[ $1 != flathub ]]; then return; fi
    bring app $obs flathub
    bring runtime "$obs.Plugin.SceneSwitcher" flathub
}
# What is left of it, whoever installed it.
remains() {
    grep obs-studio "$work/packages" || true
    find "$installation" "$PIXODROME_ROOT/etc/modules-load.d" -name "$obs*" -o -name '*camera*'
}
for kind in flathub package flatpak; do
    with_all "$kind"
    case $kind in
        package) last="dnf remove $library obs-studio obs-studio-libs obs-studio-plugin-vkcapture" ;;
        *) last=$'dnf remove '"$library"$'\nflatpak uninstall --app '"$obs" ;;
    esac
    is "its camera leaves first, then it does ($kind)" $'modprobe -r v4l2loopback\n'"$last" "$(applied uninstall_commands)"
    is "nothing of it is left ($kind)" "" "$(remains)"
done
with_all flathub
printf '%s\n' "${of_fedora[@]}" >> "$work/packages"
is "both leave" "" "$(applied uninstall_commands > /dev/null; remains)"
with_all package
is "without Flatpak, the packages leave" "" "$(: > "$work/without-flatpak"; applied uninstall_commands > /dev/null; remains)"

with_all package
: > "$work/needed"
before="$(remains)"
is "nothing leaves if another package needs it" "$before" "$(applied uninstall_commands > /dev/null; remains)"
for kind in flathub package; do
    with_all "$kind"
    mkdir -p "$installation/app/$obs"
    : > "$installation/app/$obs/origin"
    before="$(remains)"
    is "nothing leaves if nothing tells where the Flatpak comes from ($kind)" "$before" "$(applied uninstall_commands > /dev/null; remains)"
done
with_all flathub
echo other > "$installation/app/$obs/origin"
is "the Flatpak of an unknown repository stays" $obs "$(applied uninstall_commands > /dev/null; ls "$installation/app")"
