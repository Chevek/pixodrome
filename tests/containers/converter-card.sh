#!/usr/bin/bash
# Converts short videos with the AMD or Intel graphics card of this computer, in a rootless container
# of Fedora, and reads each new file again. By hand only: GitHub has no graphics card. The screen of
# this computer uses the same one: nothing else should, during the minute that it lasts.
#
#   tests/containers/converter-card.sh [--mesa terra|fedora] [44|45]     default: terra, 45
#   tests/containers/converter-card.sh --in CONTAINER [--mesa terra|fedora]
#
# --mesa: with an AMD card, the driver. The one of Terra, which Pixodrome installs, writes H.264 and
# H.265; the one of Fedora only AV1. --mesa none: says who converts, and expects nothing.
# --in: a container that runs already, with the card, this driver and the ffmpeg of RPM Fusion.
#
# After it, no error of the driver: journalctl -k --since -10min | grep -iE 'amdgpu|i915|xe '
# With an NVIDIA card: tests/containers/converter-card-inside.sh, without a container.
set -euo pipefail
here="$(cd "$(dirname "$0")/../.." && pwd)"
# shellcheck source=tests/containers/common.sh
. "$here/tests/containers/common.sh"
mesa=terra given="" version=45
while [[ $# -gt 0 ]]; do
    case "$1" in
        --mesa) mesa="${2:-}"; shift 2 ;;
        --in) given="${2:?}"; shift 2 ;;
        44 | 45) version="$1"; shift ;;
        *) usage "Unknown: $1" ;;
    esac
done
case "$mesa" in
    terra) expected=(--card "h264,h265") ;;
    fedora) expected=(--processor "h264,h265") ;;
    none) expected=() ;;
    *) usage "--mesa terra, fedora or none" ;;
esac
[[ -n $(echo /dev/dri/renderD*) && -e /dev/dri ]] || { echo "No graphics card here" >&2; exit 1; }

work="$(mktemp -d)" container="${given:-pixodrome-converter-card-$$}"
clean() {
    [[ -n $given ]] || podman rm --force --ignore --time 0 "$container" > /dev/null
    rm -rf "$work"
}
trap clean EXIT
trap 'exit 130' INT TERM
inside() {
    podman exec "$container" bash -euo pipefail -c "$1" >> "$work/log" 2>&1 || { tail -n 30 "$work/log" >&2; echo "FAIL $2" >&2; exit 1; }
}

(cd "$here" && cargo build --locked --quiet --release --package pixodrome-converter)
if [[ -z $given ]]; then
    # The commands of the catalogue: the ffmpeg of RPM Fusion, then the Mesa of Terra.
    python3 -I - "$here/modifications.toml" "$mesa" > "$work/prepare.sh" <<'END'
import sys, tomllib
with open(sys.argv[1], "rb") as file:
    entries = {entry["id"]: entry for entry in tomllib.load(file)["modification"]}
print(entries["multimedia-codecs"]["commands"].partition("dnf install -y @multimedia")[0])
if sys.argv[2] == "terra":
    # Without the update of the group core, that this image lacks and nothing here needs.
    print(entries["terra"]["commands"].replace("dnf upgrade -y @core\n", ""), entries["amd-codecs"]["commands"], sep="\n")
END
    wait_for_memory "Fedora $version"
    podman run --detach --init --memory 3g --device /dev/dri --security-opt label=disable \
        --name "$container" "registry.fedoraproject.org/fedora:$version" sleep infinity > /dev/null
    podman cp "$work/prepare.sh" "$container:/root/prepare.sh"
    # Without the 32-bit packages: nothing here reads them.
    inside 'dnf install -y mesa-dri-drivers util-linux
        sed -i "s/\.{x86_64,i686}//g" /root/prepare.sh
        bash -euo pipefail /root/prepare.sh' "the driver or ffmpeg cannot be installed"
fi
[[ $mesa == none ]] || inside "rpm -q --qf '%{vendor}\n' mesa-dri-drivers | grep -iq $mesa" "the Mesa of $mesa is not there"
podman cp "$here/target/release/pixodrome-converter" "$container:/usr/local/bin/pixodrome-converter"
podman cp "$here/tests/containers/converter-card-inside.sh" "$container:/usr/local/bin/converter-card-inside.sh"
podman exec "$container" bash /usr/local/bin/converter-card-inside.sh "${expected[@]}"
echo "ok   everything, Mesa of $mesa, $(date +%F)"
