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
for tool in bash cat cmp sort; do ln -s "/usr/bin/$tool" "$PIXODROME_ROOT/bin/$tool"; done
fake() { printf '#!/usr/bin/bash\n%s\n' "$2" > "$PIXODROME_ROOT/bin/$1"; chmod +x "$PIXODROME_ROOT/bin/$1"; }

# Runs the script, which must return this code.
expect() {
    local status=0
    PATH="$PIXODROME_ROOT/bin" "$here/system/pixodrome-nvidia-signed" "${@:3}" >/dev/null 2>&1 || status=$?
    if [[ $status == "$2" ]]; then echo "ok   $1"; else echo "FAIL $1: expected $2, got $status"; exit 1; fi
}
installed() { printf 'series=open\ndigest=%s\nkernel=7.3.9-300.fc45.x86_64\n' "$1" > "$state"; }
# As modinfo answers for the kernel of the state file, and for no other.
signer() { fake modinfo "[[ \"\$*\" == '-k 7.3.9-300.fc45.x86_64 -F signer nvidia' ]] && echo '$1'"; }
skopeo_fails() { fake skopeo "echo 'Error: $2' >&2; exit $1"; }

# The latest image: its digest, then what its labels say of its kernel and of its driver. The
# second one is a long text, as on the registry.
image() {
    local inputs='{"kernel_flavor":"main","kernel_release":"9.9.9","nvidia_akmod_evr":"'"${3-}"'","version":"45"}'
    fake skopeo "$(printf 'printf "%%s\\n" %q %q %q' "$1" "${2-}" "${3+$inputs}")"
}
fake rpm 'case "$*" in
    "-E %fedora") echo 45 ;;
    *" kmod-nvidia") echo 3:620.85.02-3.fc45 ;;
    "-q kernel-devel-matched" | "-e --test kernel-devel-matched akmods") [[ -e $PIXODROME_ROOT/akmods ]] ;;
    *) exit 1 ;;
esac'
kernel=7.3.9-300.fc45.x86_64 driver=3:620.85.02-3.fc45
image sha256:new "$kernel" "$driver"
signer 'ublue kernel'
expect "not installed" 1 check open
installed sha256:new
# What an older version of Pixodrome did not install yet, or installed in another way.
hooks="$PIXODROME_ROOT/etc/kernel/install.d" actions="$PIXODROME_ROOT/etc/dnf/libdnf5-plugins/actions.d"
expect "without the service of nouveau, the titles and the default kernel" 10 check open
follow() {
    ln -sf /usr/bin/install "$PIXODROME_ROOT/bin/"; fake systemctl 'exit 0'
    PATH="$PIXODROME_ROOT/bin" "$here/system/pixodrome-nouveau" install; rm "$PIXODROME_ROOT/bin/install"
    "$here/system/pixodrome-default-kernel" install
    mkdir -p "$hooks" "$actions"
    cp "$here"/system/{96-pixodrome-nvidia-titles.install,pixodrome-driver-module} "$hooks/"
    printf '%s\n' "# The startup menu names the kernels without the NVIDIA driver signed by Universal Blue" \
        "post_transaction:kmod-nvidia:in::/etc/kernel/install.d/96-pixodrome-nvidia-titles.install refresh" \
        "post_transaction:kmod-nvidia:out::/etc/kernel/install.d/96-pixodrome-nvidia-titles.install refresh" \
        > "$actions/pixodrome-nvidia-titles.actions"
}
follow; echo "# older" >> "$hooks/pixodrome-driver-module"
expect "with an older helper" 10 check open
follow; rm "$PIXODROME_ROOT/etc/pixodrome/pixodrome-nouveau"
expect "without the service of nouveau" 10 check open
follow; rm "$hooks/98-pixodrome-driver-default.install"
expect "without the rule of the default kernel" 10 check open
follow; touch "$PIXODROME_ROOT/akmods"
expect "with akmods, that nothing needs any more" 10 check open
rm "$PIXODROME_ROOT/akmods"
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

# Its kernel alone, for the plan: without the network, and whatever else is to be updated.
says_kernel() {
    local found
    found="$(PATH="$PIXODROME_ROOT/bin" "$here/system/pixodrome-nvidia-signed" kernel 2> /dev/null)" || true
    if [[ $found == "$2" ]]; then echo "ok   $1"; else echo "FAIL $1: expected '$2', got '$found'"; exit 1; fi
}
skopeo_fails 1 'the network is not needed'
says_kernel "its kernel" "$kernel"
signer 'fedora_1234'
says_kernel "no kernel once another driver took its place" ""
signer 'ublue kernel'; rm "$state"
says_kernel "no kernel without this driver" ""
installed sha256:new; image sha256:new "$kernel" "$driver"

installed sha256:old
expect "the same versions, built again" 0 check open
expect "update: the same versions, built again" 0 update
image sha256:new 7.3.10-300.fc45.x86_64 "$driver"
expect "newer kernel" 10 check open
image sha256:new "$kernel" 3:620.90-1.fc45
expect "newer driver" 10 check open
image sha256:new "$kernel" 3:620.85.02-10.fc45
expect "driver packaged again" 10 check open
for older in "7.3.8-300.fc45.x86_64 $driver" "$kernel 3:610.99.01-1.fc45" "7.3.8-300.fc45.x86_64 3:620.90-1.fc45"; do
    # shellcheck disable=SC2086
    image sha256:new $older
    expect "older image: $older" 0 check open
    expect "update: older image: $older" 0 update
done
# What goes with the driver is not looked at: only the image says whether the kernel is replaced.
echo "# older" >> "$hooks/pixodrome-driver-module"
expect "an older helper, and an older image" 10 check open
expect "check-image: nothing newer in it" 0 check-image
image sha256:new 7.3.10-300.fc45.x86_64 "$driver"
expect "check-image: a newer kernel" 10 check-image
follow
# The updates of the kernel matter most.
image sha256:new 7.3.10-300.fc45.x86_64 3:610.99.01-1.fc45
expect "newer kernel with an older driver" 10 check open
image sha256:new
expect "no label" 12 check open
expect "update: no label" 12 update
image sha256:new "" "$driver"
expect "no label for the kernel" 12 check open
image sha256:new 7.3.10-300.fc45.x86_64
expect "no label for the driver" 12 check open
image sha256:new "7.3.10-300.fc45.x86_64;true" "$driver"
expect "a label that is not a version" 12 check open
# What is installed is known without any label.
image sha256:old
expect "the very same image, without its labels" 0 check open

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
expect "check-image: image not found" 12 check-image
skopeo_fails 1 'Requesting bearer token: received unexpected HTTP status: 403 Forbidden'
expect "access denied" 12 check open
expect "update: access denied" 12 update
rm "$PIXODROME_ROOT/bin/skopeo"
expect "skopeo missing" 12 check open
