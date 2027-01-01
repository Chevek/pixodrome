#!/usr/bin/bash
# Converts short videos with pixodrome-converter and the real ffmpeg of RPM Fusion, in rootless
# containers of Fedora 44 and 45, and reads each new file again: codecs, duration, image, sound and
# size. Needs the network.
#
#   tests/containers/converter.sh [--keep DIR] [44|45]...     default: both
#
# --keep DIR: copies the new files to DIR/44 and DIR/45, for tools/resolve.sh import.
# The formats and the usages that it tries: tests/containers/converter-formats.sh.
set -euo pipefail
here="$(cd "$(dirname "$0")/../.." && pwd)"
# shellcheck source=tests/containers/common.sh
. "$here/tests/containers/common.sh"
keep=""
if [[ ${1:-} == --keep ]]; then
    keep="${2:?--keep needs a directory}"
    shift 2
fi
versions=("$@")
[[ $# -gt 0 ]] || versions=(44 45)

work="$(mktemp -d)" container="pixodrome-converter-$$"
clean() {
    podman rm --force --ignore --time 0 "$container" > /dev/null
    rm -rf "$work"
}
trap clean EXIT
trap 'exit 130' INT TERM

fail() {
    echo "FAIL Fedora $version: $1" >&2
    tail -n 30 "$work/log" >&2
    exit 1
}
inside() { podman exec "$container" bash -euo pipefail -c "$1" >> "$work/log" 2>&1; }

# The commands of the catalogue, up to ffmpeg: what follows is for the other programs.
python3 -I -c '
import sys, tomllib
with open(sys.argv[1], "rb") as file:
    entries = {entry["id"]: entry for entry in tomllib.load(file)["modification"]}
before, found, _ = entries["multimedia-codecs"]["commands"].partition("dnf install -y @multimedia")
if not found or "install -y ffmpeg " not in before:
    sys.exit("The commands of multimedia-codecs changed: correct tests/containers/converter.sh")
print(before)
' "$here/modifications.toml" > "$work/ffmpeg.sh"

try_version() {
    version="$1"
    : > "$work/log"
    wait_for_memory "Fedora $version" || fail "the memory is short"
    local tools="dnf install -y --setopt=install_weak_deps=False cargo gcc util-linux"
    prepare_image "$version" "$tools" || fail "the tools cannot be installed"
    # shellcheck disable=SC2154  # image: prepare_image
    # A disk that is soon full, and the memory of a small computer. Not on GitHub, where a container
    # may not have a limit, and where nothing else needs the memory.
    local limit=(--memory 3g)
    [[ -z ${GITHUB_ACTIONS:-} ]] || limit=()
    podman run --detach --rm --init "${limit[@]}" --tmpfs /small:rw,size=8m,mode=1777 --name "$container" "$image" sleep infinity >> "$work/log" 2>&1 ||
        fail "the container cannot start"
    inside "$tools; useradd alice; mkdir /root/source" || fail "the tools cannot be installed"
    podman cp "$work/ffmpeg.sh" "$container:/root/ffmpeg.sh"
    local file
    for file in Cargo.toml Cargo.lock crates; do podman cp "$here/$file" "$container:/root/source/$file"; done
    for file in tests/containers/converter-formats.sh tools/resolve/measure.sh; do
        podman cp "$here/$file" "$container:/home/alice/${file##*/}"
    done

    inside 'cd /root/source; cargo build --locked --quiet --package pixodrome-converter
        install -t /usr/local/bin target/debug/pixodrome-converter' &
    local build=$!
    inside 'bash -euo pipefail /root/ffmpeg.sh; rpm -q --qf "%{name} %{vendor}\n" ffmpeg | grep -x "ffmpeg RPM Fusion"' ||
        fail "the ffmpeg of RPM Fusion cannot be installed as the catalogue does"
    wait "$build" || fail "the converter cannot be built"

    local code=0
    podman exec --user alice --env HOME=/home/alice "$container" bash /home/alice/converter-formats.sh > "$work/result" 2>&1 || code=$?
    sed -E "s/^(ok  |FAIL) /\1 Fedora $version: /" "$work/result"
    if [[ -n $keep ]]; then
        mkdir -p "$keep/$version"
        podman cp "$container:/home/alice/new/." "$keep/$version"
    fi
    # The result says all.
    [[ $code == 0 ]] || { echo "FAIL Fedora $version: a conversion is wrong, or the trial did not end" >&2; exit 1; }
    podman rm --force --time 0 "$container" > /dev/null
}

try_versions "${versions[@]}"
echo "ok   everything, $(date +%F)"
