#!/usr/bin/bash
# shellcheck disable=SC2016
# Tests what tells that akmods alone left the module of the NVIDIA driver unfinished, in a fake root:
# a cause is only named if the log of akmods proves it. The real build with a small /tmp is tried by
# the case small_tmp_580xx of tests/containers/leftovers.sh.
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
MiB=$((1024 * 1024))
# In MiB: the size of /tmp, then what is free there and on the disk.
export tmp=2850 free_tmp=2800 free_disk=9000
fake df 'case "$*" in *output=size*/tmp) n=$tmp ;; */var/tmp) n=$free_disk ;; *) n=$free_tmp ;; esac; echo Head; echo $((n * 1024 * 1024))'
fake uname 'echo 7.3.9-300.fc45.x86_64'
fake pgrep '[[ -e $PIXODROME_ROOT/busy ]]'
state="$PIXODROME_ROOT/var/lib/pixodrome" logs="$PIXODROME_ROOT/var/cache/akmods/nvidia-580xx"
old=7.3.9-300.fc45.x86_64 new=7.3.11-300.fc45.x86_64 cachyos=7.4.2-1.cachyos1.fc45.x86_64
driver=580.196.11 needed=$((3000 * MiB))
script="$here/system/pixodrome-unfinished-driver"

says() {
    local what="$1" wanted="$2" found; shift 2
    found="$("$script" "$@")" || { echo "FAIL $what: it fails"; exit 1; }
    if [[ $found == "$wanted" ]]; then echo "ok   $what"; else echo "FAIL $what: expected '$wanted', got '$found'"; exit 1; fi
}
# The old kernel is in use and has the module. The new one came with an update, and waits.
computer() {
    local waits="${1:-$new}" name
    rm -rf "${PIXODROME_ROOT:?}"/{boot,lib,var,usr,busy}
    mkdir -p "$state" "$logs"
    card 0x10de; driver nvidia-driver-580xx $driver; with_package akmod-nvidia-580xx $driver
    for name in $old "$waits"; do kernel "$name"; mkdir -p "$PIXODROME_ROOT/usr/src/kernels/$name"; done
    module $old $driver
    echo "$waits $old" > "$state/waiting-kernel"
}
# What akmods writes when strip fails, as seen on 29/12/2026.
full='2026/12/29 16:09:13 akmodsbuild: /usr/bin/strip: ./lib/modules/x/extra/nvidia-580xx/stEP0l91[.data]: No space left on device'
log() { echo "${3-$full}" > "$logs/$driver-1-for-$1.$2"; }
# akmods installed this one, which is cut short, and calls it a success.
cut_short() {
    module "$1" $driver; with_package "kmod-nvidia-580xx-$1" $driver
    write_module "$PIXODROME_ROOT/lib/modules/$1/extra/nvidia-580xx/nvidia.ko" 100
}
sizes="$((2850 * MiB)) $needed -"

computer
says "the new kernel only waits for akmods" ""
log $new failed.log
says "its build ran out of space in /tmp" "$new $old not-built /tmp $sizes"
touch "$PIXODROME_ROOT/busy"
says "akmods is at work again" ""
rm "$PIXODROME_ROOT/busy"; module $new $driver
says "it has the module since then" ""

computer; log $new failed.log "2026/12/29 16:09:13 akmodsbuild: nvidia.c:12: error: unknown type name"
says "it does not compile" ""
log $new failed.log "error: Error unpacking rpm package kmod-nvidia: cpio: write failed - No space left on device"
says "the disk was full as DNF installed it: /tmp has nothing to do with it" ""
log $new failed.log "2026/12/29 16:09:13 akmodsbuild: error: failed to write to /var/tmp/rpm-tmp.x: No space left on device"
says "so it was for the scripts of rpmbuild" ""
log $new failed.log; echo "$new $driver" > "$state/driver-not-built"
says "Pixodrome could not build it with enough space either: this is not the reason" ""
echo "$new 570.1" > "$state/driver-not-built"
says "that was another version of the driver" "$new $old not-built /tmp $sizes"
driver nvidia-driver-580xx 580.200.01
says "the log is that of another version" ""

# As seen on 30/12/2026: what unpacks the driver of NVIDIA does not say that space ran out.
unpacking='2026/12/30 01:20:37 akmodsbuild: Verifying archive integrity... OK
2026/12/30 01:20:37 akmodsbuild: Uncompressing NVIDIA Accelerated Graphics Driver for Linux-x86_64 580.196.11.....Extraction failed.'
computer; log $new failed.log "$unpacking"
says "it could not be unpacked, and /tmp could hold it: nothing tells why" ""
tmp=1900 free_tmp=1800
says "/tmp cannot hold it, even empty" "$new $old not-built /tmp $((1900 * MiB)) $needed -"
echo "pixodrome: built in /var/tmp" >> "$logs/$driver-1-for-$new.failed.log"
says "it was unpacked on the disk" ""
log $new failed.log "${unpacking#*OK?}"
says "the archive may be damaged" ""
tmp=2850 free_tmp=2800

# A module that is there, and cut short.
computer; cut_short $new
says "it is cut short, and nothing tells why" "$new $old cut-short - $sizes"
log $new log "2026/12/29 16:09:13 akmodsbuild: Finished"
says "nor does its log" "$new $old cut-short - $sizes"
log $new log
says "its log tells it" "$new $old cut-short /tmp $sizes"
echo "$new $driver" > "$state/driver-not-built"
says "it could not be built before: this one was" "$new $old cut-short /tmp $sizes"
rm "$state/driver-not-built"; log $new log ""; log $new failed.log
says "another build that failed does not tell what cut this one" "$new $old cut-short - $sizes"
log $new log
tmp=9000
says "/tmp is large enough for this build: it was full" "$new $old cut-short /tmp $((9000 * MiB)) $needed -"
tmp=2850 free_disk=1200
says "the disk is full too" "$new $old cut-short /tmp $((2850 * MiB)) $needed $((1200 * MiB))"
free_tmp=3000
says "but /tmp has enough now" "$new $old cut-short /tmp $sizes"
free_tmp=2800 free_disk=9000
echo "pixodrome: built in /var/tmp" >> "$logs/$driver-1-for-$new.log"
says "Pixodrome had built it on the disk" "$new $old cut-short /var/tmp $sizes"
rm "$logs"/*

# The kernel in use, as after an update of the driver alone.
log $old failed.log; no_module $old
says "the kernel in use comes first" "$old - not-built /tmp $sizes"
says "not when it is not asked for" "" waiting
module $old $driver
says "the one that waits" "$new $old cut-short - $sizes"
says "it is the only one asked for" "$new $old cut-short - $sizes" waiting

# The kernel that waits lacks something else, or nothing tells which one starts.
rm "$PIXODROME_ROOT/boot/initramfs-$new.img"
says "it has no startup image" ""
kernel $new; rmdir "$PIXODROME_ROOT/usr/src/kernels/$new"
says "it has no headers" ""
mkdir "$PIXODROME_ROOT/usr/src/kernels/$new"; rm "$state/waiting-kernel"
says "no kernel waits" ""

computer $cachyos; cut_short $cachyos
says "a kernel of CachyOS waits too" "$cachyos $old cut-short - $sizes"
driver xorg-x11-drv-nvidia-580xx $driver; with_package "kmod-nvidia-580xx-$cachyos" $driver
says "the driver of RPM Fusion is built in the same way" "$cachyos $old cut-short - $sizes"
echo x > "$state/nvidia-signed"; driver nvidia-driver-580xx $driver
says "the driver of Universal Blue is not built here" ""
rm "$state/nvidia-signed"; card 0x1002
says "the card is gone" ""

# With Secure Boot.
create_key fedora-ca
create_certified_key fedora fedora-ca
create_key local
computer; cut_short $new
mkdir -p "$PIXODROME_ROOT/etc/pki/akmods/certs"; cp "$PIXODROME_ROOT/keys/local.der" "$PIXODROME_ROOT/etc/pki/akmods/certs/public_key.der"
signed_by fedora > "$PIXODROME_ROOT/boot/vmlinuz-$new"
firmware 1; trust "$mok" fedora-ca local; rm -f "$variables/MokNew-$shim"
says "Secure Boot accepts this kernel and what is built here" "$new $old cut-short - $sizes"
trust "$mok" fedora-ca
says "it would refuse the module" ""
trust "$mok" local
says "it refuses the kernel" ""
firmware 0

ran_out() { local answer=yes; "$script" ran-out $new "$2" || answer=no; [[ $answer == "$3" ]] || { echo "FAIL $1: $answer"; exit 1; }; echo "ok   $1"; }
ran_out "no build" 0 no
log $new failed.log
ran_out "a build that ran out of space" 0 yes
ran_out "an older build does not count" $((EPOCHSECONDS + 60)) no
log $new log ""
ran_out "the last one succeeded" 0 no
