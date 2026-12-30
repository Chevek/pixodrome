#!/usr/bin/bash
# Tests what tells that an older kernel of Fedora is kept for the NVIDIA driver, in a fake
# root: only once this driver could not be built for the newest one, never while a kernel only
# waits for akmods. The real build is tried by the case kept_kernel_580xx of
# tests/containers/leftovers.sh.
set -eu
here="$(cd "$(dirname "$0")/.." && pwd)"
export PIXODROME_ROOT; PIXODROME_ROOT="$(mktemp -d)"
trap 'rm -rf "${PIXODROME_ROOT:?}"' EXIT
# shellcheck source=tests/fake-nvidia
. "$here/tests/fake-nvidia"
# shellcheck source=tests/fake-firmware
. "$here/tests/fake-firmware"
fake_grubby
export PATH="$PIXODROME_ROOT/bin:$PATH"
state="$PIXODROME_ROOT/var/lib/pixodrome" logs="$PIXODROME_ROOT/var/cache/akmods/nvidia-580xx"
kept=7.2.15-300.fc45.x86_64 middle=7.3.11-300.fc45.x86_64 newest=7.4.0-300.fc45.x86_64
next=7.4.1-300.fc45.x86_64 cachyos=7.4.2-1.cachyos1.fc45.x86_64
driver=580.196.11

says() {
    local found
    found="$("$here/system/pixodrome-kept-kernel")" || { echo "FAIL $1: it fails"; exit 1; }
    if [[ $found == "$2" ]]; then echo "ok   $1"; else echo "FAIL $1: expected '$2', got '$found'"; exit 1; fi
}
waits() { echo "$1 $2" > "$state/waiting-kernel"; }
# As pixodrome-driver-kernel notes it, or as akmods does by itself.
failed() { printf '%s\n' "${@/%/ $driver}" > "$state/driver-not-built"; }
akmods_failed() { touch "$logs/${2:-$driver}-1-for-$1.failed.log"; }
# These kernels are installed, and the first one has the module.
computer() {
    rm -rf "${PIXODROME_ROOT:?}"/{boot,lib,var}
    mkdir -p "$state" "$logs"
    card 0x10de; driver nvidia-driver-580xx $driver; with_package akmod-nvidia-580xx $driver
    for name in "$@"; do kernel "$name"; done
    module "$1" $driver
}

computer $kept $newest
says "nothing was ever noted" ""
waits $newest $kept
says "the newest kernel only waits for akmods" ""
failed $newest
says "the driver could not be built for it" "$kept $newest $driver"
rm "$state/driver-not-built"; akmods_failed $newest
says "akmods alone could not build it either" "$kept $newest $driver"
mkdir -p "$PIXODROME_ROOT/usr/src/kernels/$newest"; fake pgrep 'exit 1'
log="$logs/$driver-1-for-$newest.failed.log"
echo "akmodsbuild: strip: No space left on device" > "$log"
says "it only ran out of space: the plan tells it in another way" ""
echo "akmodsbuild: error: unknown type name" > "$log"
says "it does not compile" "$kept $newest $driver"
module $newest $driver
says "it has the module since then" ""

computer $kept $middle
waits $middle $kept; failed $middle $newest
says "the newest one was tried, but is not installed" "$kept $newest $driver"
kernel $next
says "a newer one has come, and only waits" ""
akmods_failed $next
says "it failed too" "$kept $next $driver"

computer $kept $newest
waits $newest $kept; failed $newest; driver nvidia-driver-580xx 580.200.01
says "that was another version of the driver" ""
akmods_failed $newest 580.196.11
says "for akmods too" ""

computer $newest $cachyos
waits $cachyos $newest; failed $cachyos
says "the newest kernel of Fedora is no kept kernel, whatever CachyOS does" ""

computer $cachyos $newest
waits $newest $cachyos; failed $newest
says "a kernel of CachyOS is no kept kernel" ""

computer $kept $newest
waits $newest $kept; failed $newest; no_module $kept
says "the kept kernel has no module any more" ""
module $kept $driver; rm "$PIXODROME_ROOT/boot/vmlinuz-$kept"
says "it is gone" ""

computer $kept $newest
waits $newest $kept; failed $newest; driver
says "the driver is gone" ""
driver xorg-x11-drv-nvidia-580xx $driver
says "the driver of RPM Fusion" ""
driver nvidia-driver-580xx $driver; echo x > "$state/nvidia-signed"; module $kept $driver "ublue kernel"
says "the driver of Universal Blue brings its own kernel" ""
rm "$state/nvidia-signed"; card 0x1002
says "the card is gone" ""

# With Secure Boot. The messages about what it refuses are not those of a build that failed.
create_key fedora-ca
create_certified_key fedora fedora-ca
create_key local
arrives() { kernel "$1"; signed_by fedora > "$PIXODROME_ROOT/boot/vmlinuz-$1"; }
secure() {
    computer $kept
    firmware 1; trust "$mok" "$@"; rm -f "$variables/MokNew-$shim"
    arrives $kept; arrives $newest; module $kept $driver local
    waits $newest $kept
}
secure fedora-ca local; failed $newest
says "Secure Boot accepts the kept kernel and its driver" "$kept $newest $driver"
module $newest $driver other
says "the driver was built for the newest one, and Secure Boot refuses it" ""
trust "MokNew-$shim" local; module $newest $driver local
says "or it waits for its key" ""
rm "$state/driver-not-built"; no_module $newest
says "nothing failed" ""
secure fedora-ca; failed $newest
says "Secure Boot refuses the driver of the kept kernel" ""
trust "MokNew-$shim" local
says "its key only waits for the MOK screen" "$kept $newest $driver"
secure local; failed $newest
says "Secure Boot refuses the kept kernel" ""
secure fedora-ca local; failed $newest; rm "$variables/$mok"
says "nothing tells which keys it accepts" ""
firmware 0
says "Secure Boot is off" "$kept $newest $driver"
