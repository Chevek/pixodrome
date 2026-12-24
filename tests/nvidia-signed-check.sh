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

# Runs the script, which must return this code.
expect() {
    local status=0
    PATH="$PIXODROME_ROOT/bin" "$here/system/pixodrome-nvidia-signed" "${@:3}" >/dev/null 2>&1 || status=$?
    if [[ $status == "$2" ]]; then echo "ok   $1"; else echo "FAIL $1: expected $2, got $status"; exit 1; fi
}
installed() { printf 'series=open\ndigest=%s\nkernel=7.3.9\n' "$1" > "$state"; }
# As modinfo answers for the kernel of the state file, and for no other.
signer() { fake modinfo "[[ \"\$*\" == '-k 7.3.9 -F signer nvidia' ]] && echo '$1'"; }
skopeo_fails() { fake skopeo "echo 'Error: $2' >&2; exit $1"; }

fake rpm 'echo 45'
fake skopeo 'echo sha256:new'
signer 'ublue kernel'
expect "not installed" 1 check open
installed sha256:new
expect "up to date" 0 check open
# After a change of graphics card, the other series does not suit it.
expect "other series installed" 1 check lts

# Another driver took its place, or the kernel was removed: the state file stays.
for command in "check open" update; do
    # shellcheck disable=SC2086
    {
        signer 'fedora_1234'
        expect "$command: module signed by another key" 1 $command
        fake modinfo 'echo "modinfo: ERROR: Module nvidia not found." >&2; exit 1'
        expect "$command: module missing" 1 $command
    }
done
signer 'ublue kernel'
expect "update: up to date" 0 update

installed sha256:old
expect "update available" 10 check open

ping='pinging container registry ghcr.io: Get "https://ghcr.io/v2/"'
for cause in \
    'dial tcp: lookup ghcr.io: no such host' \
    'dial tcp 140.82.121.33:443: connect: network is unreachable' \
    'read tcp 10.0.0.2:4242->140.82.121.33:443: read: connection reset by peer' \
    'net/http: TLS handshake timeout' \
    'context deadline exceeded'; do
    skopeo_fails 1 "$ping: $cause"
    expect "network missing: $cause" 11 check open
done
skopeo_fails 2 'reading manifest main-45 in ghcr.io/ublue-os/akmods-nvidia-open: manifest unknown'
expect "image not found" 12 check open
skopeo_fails 1 'Requesting bearer token: received unexpected HTTP status: 403 Forbidden'
expect "access denied" 12 check open
expect "update: access denied" 12 update
rm "$PIXODROME_ROOT/bin/skopeo"
expect "skopeo missing" 12 check open
