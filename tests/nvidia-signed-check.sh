#!/usr/bin/bash
# shellcheck disable=SC2016
# Tests the exit codes of the signed driver check. Uses fake tools and no network.
set -eu
here="$(cd "$(dirname "$0")/.." && pwd)"
export PIXODROME_ROOT; PIXODROME_ROOT="$(mktemp -d)"
trap 'rm -rf "$PIXODROME_ROOT"' EXIT
mkdir -p "$PIXODROME_ROOT"/{bin,var/lib/pixodrome}
state="$PIXODROME_ROOT/var/lib/pixodrome/nvidia-signed"
# Only the fake tools and these few real ones can be found.
ln -s /usr/bin/bash "$PIXODROME_ROOT/bin/bash"
fake() { printf '#!/usr/bin/bash\n%s\n' "$2" > "$PIXODROME_ROOT/bin/$1"; chmod +x "$PIXODROME_ROOT/bin/$1"; }
expect() {
    local status=0
    PATH="$PIXODROME_ROOT/bin" "$here/system/pixodrome-nvidia-signed" check "${3:-open}" >/dev/null 2>&1 || status=$?
    if [[ $status == "$2" ]]; then echo "ok   $1"; else echo "FAIL $1: expected $2, got $status"; exit 1; fi
}

fake rpm 'echo 45'
fake skopeo 'echo sha256:new'
expect "not installed" 1
printf 'series=open\ndigest=sha256:new\nkernel=7.3.9\n' > "$state"
expect "up to date" 0
# After a change of graphics card, the other series does not suit it.
expect "other series installed" 1 lts
printf 'series=open\ndigest=sha256:old\nkernel=7.3.9\n' > "$state"
expect "update available" 10
fake skopeo 'echo "network is unreachable" >&2; exit 1'
expect "network missing" 11
rm "$PIXODROME_ROOT/bin/skopeo"
expect "skopeo missing" 127
