#!/usr/bin/bash
# Tests what tells where a Flatpak comes from, and what the catalogue makes of it for OBS Studio and
# its plugins, with a fake Flatpak and a fake RPM. Nothing is ever changed.
set -euo pipefail
here="$(cd "$(dirname "$0")/.." && pwd)"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
export PIXODROME_ROOT="$work/root" PATH="$work/bin:/usr/bin" FAKES="$work"
installation="$PIXODROME_ROOT/var/lib/flatpak"
mkdir -p "$work/bin" "$installation"/{app,runtime}
fail() { echo "FAIL $1"; exit 1; }
is() {
    if [[ $2 == "$3" ]]; then echo "ok   $1"; else fail "$1: expected '$2', got '$3'"; fi
}

# As Flatpak 1.18.6 answers: the same exit code for what is not there and for what it cannot read.
cat > "$work/bin/flatpak" <<'END'
#!/usr/bin/bash
[[ $1 == info && $2 == --system && $3 == --show-origin && $# == 4 ]] || exit 99
for kind in app runtime; do
    origin="$PIXODROME_ROOT/var/lib/flatpak/$kind/$4/origin"
    [[ ! -s $origin ]] || { cat "$origin"; exit 0; }
done
echo "error: $4/*unspecified*/*unspecified* not installed" >&2
exit 1
END
cat > "$work/bin/rpm" <<'END'
#!/usr/bin/bash
[[ $1 == -q ]] || exit 99
missing=0
for package in "${@:2}"; do grep -qx "$package" "$FAKES/packages" || missing=$((missing + 1)); done
exit "$missing"
END
chmod +x "$work"/bin/*
library="obs-studio-plugin-vkcapture-hook-libs"
printf '%s\n' "$library.x86_64" "$library.i686" > "$work/packages"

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

# The script of this field, for OBS Studio, with the scripts of this repository.
field() {
    python3 -I -c '
import sys, tomllib
catalogue = tomllib.load(open(sys.argv[1], "rb"))
print(next(m for m in catalogue["modification"] if m["id"] == "obs-studio")[sys.argv[2]])
' "$here/modifications.toml" "$1" | sed "s#/usr/libexec/pixodrome/#$here/system/#g" > "$work/field"
    /usr/bin/bash -p "$work/field" 2> /dev/null || echo "fails: $?"
}
plugins=(OBSVkCapture PipeWireAudioCapture BackgroundRemoval MoveTransition WaylandHotkeys GStreamerVaapi
    Gstreamer DroidCam)
is "OBS Studio is there without its plugins" "" "$(field check)"
is "they are all missing" "$(printf 'plugin %s\n' "${plugins[@]}")" "$(field check_parts)"
for plugin in "${plugins[@]}"; do bring runtime "$obs.Plugin.$plugin" flathub; done
bring runtime "$obs.Plugin.SceneSwitcher" flathub
is "nothing is missing" "" "$(field check_parts)"
bring runtime "$obs.Plugin.DroidCam" fedora
echo "$library.x86_64" > "$work/packages"
is "a plugin of another repository and half of the library" \
    $'plugin DroidCam\nlibrary that captures games' "$(field check_parts)"
: > "$installation/runtime/$obs.Plugin.OBSVkCapture/origin"
is "a plugin that Flatpak cannot read" "fails: 126" "$(field check_parts)"
