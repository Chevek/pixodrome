#!/usr/bin/bash
# shellcheck disable=SC2016
# Tests the Easy Anti-Cheat boot entry in a fake root. Changes nothing on the system.
set -eu
here="$(cd "$(dirname "$0")/.." && pwd)"
hook="$here/system/97-pixodrome-eac.install"
export PIXODROME_ROOT; PIXODROME_ROOT="$(mktemp -d)"
trap 'rm -rf "$PIXODROME_ROOT"' EXIT
entries="$PIXODROME_ROOT/boot/loader/entries"; mkdir -p "$entries" "$PIXODROME_ROOT/bin"
eac="$entries/00000000000000000000000000000000-pixodrome-eac.conf"
id=0123456789abcdef0123456789abcdef

kernel() {
    touch "$PIXODROME_ROOT/boot/vmlinuz-$1"
    printf 'title Fedora Linux (%s)\nversion %s\nlinux /vmlinuz-%s\ninitrd /initramfs-%s.img\noptions root=UUID=x ro quiet\ngrub_class fedora\n' "$1" "$1" "$1" "$1" > "$entries/$id-$1.conf"
}
expect() { if [[ $2 == "$3" ]]; then echo "ok   $1"; else echo "FAIL $1: expected '$3', got '$2'"; exit 1; fi; }
target() { sed -n 's/^linux //p' "$eac" 2>/dev/null || true; }

kernel 7.3.9-300.fc45.x86_64; kernel 7.4.0-1.cachyos1.lto.fc45.x86_64; kernel 0-rescue-abc
"$hook" refresh
expect "ignores CachyOS and rescue kernels" "$(target)" /vmlinuz-7.3.9-300.fc45.x86_64
expect "adds the EAC options once" "$(grep -o lockdown=integrity "$eac" | wc -l)" 1
expect "keeps the user options" "$(grep -c '^options root=UUID=x ro quiet lockdown' "$eac")" 1
expect "does not override lsm=, which would drop SELinux" "$(grep -c 'lsm=' "$eac" || true)" 0

kernel 7.3.10-300.fc45.x86_64; "$hook" add 7.3.10-300.fc45.x86_64
expect "follows a new Fedora kernel" "$(target)" /vmlinuz-7.3.10-300.fc45.x86_64
kernel 7.4.1-1.cachyos1.fc45.x86_64; "$hook" add 7.4.1-1.cachyos1.fc45.x86_64
expect "stays on Fedora after a CachyOS update" "$(target)" /vmlinuz-7.3.10-300.fc45.x86_64
expect "still adds the options once" "$(grep -o lockdown=integrity "$eac" | wc -l)" 1
expect "keeps a single entry" "$(find "$entries" -name '*eac*' | wc -l)" 1
"$hook" remove 7.3.10-300.fc45.x86_64
expect "falls back when that kernel is removed" "$(target)" /vmlinuz-7.3.9-300.fc45.x86_64
expect "leaves normal entries alone" "$(grep -L lockdown "$entries/$id"-* | wc -l)" 5

# NVIDIA: only a kernel with the signed module is usable.
printf '#!/bin/bash\ncat "${@: -1}"\n' > "$PIXODROME_ROOT/bin/modinfo"; chmod +x "$PIXODROME_ROOT/bin/modinfo"
export PATH="$PIXODROME_ROOT/bin:$PATH"
module() { mkdir -p "$PIXODROME_ROOT/lib/modules/$1/extra"; echo "$2" > "$PIXODROME_ROOT/lib/modules/$1/extra/nvidia.ko.xz"; }
mkdir -p "$PIXODROME_ROOT/var/lib/pixodrome"; touch "$PIXODROME_ROOT/var/lib/pixodrome/nvidia-signed"
module 7.3.9-300.fc45.x86_64 "ublue kernel"; module 7.3.10-300.fc45.x86_64 "akmods local signing CA"
"$hook" refresh
expect "NVIDIA: skips a locally signed module" "$(target)" /vmlinuz-7.3.9-300.fc45.x86_64
rm -r "$PIXODROME_ROOT/lib/modules"; "$hook" refresh 2>/dev/null
expect "NVIDIA: removes the entry without a signed module" "$(target)" ""
