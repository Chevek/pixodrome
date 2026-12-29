#!/usr/bin/bash
# shellcheck disable=SC2016
# Tests what keeps the Fedora kernel, or the one of CachyOS, as the default one, in a fake root. Changes nothing
# on the system. The real grubby is tried by the case default_kernel of
# tests/containers/leftovers.sh.
set -eu
here="$(cd "$(dirname "$0")/.." && pwd)"
hook="$here/system/98-pixodrome-fedora-default.install"
export PIXODROME_ROOT; PIXODROME_ROOT="$(mktemp -d)"
trap 'rm -rf "${PIXODROME_ROOT:?}"' EXIT
# shellcheck source=tests/fake-nvidia
. "$here/tests/fake-nvidia"
fake_akmods_units
fake pgrep 'exit 1'
fake_grubby
# Builds what the file "builds" allows. As the real one, it always succeeds.
fake akmods 'if grep -qsxF "$2" "$PIXODROME_ROOT/builds"; then
    mkdir -p "$PIXODROME_ROOT/lib/modules/$2"; echo "620.85.02 akmods" > "$PIXODROME_ROOT/lib/modules/$2/nvidia"; fi'
mkdir -p "$PIXODROME_ROOT"/{boot,etc/default}
echo 'GRUB_DEFAULT=saved' > "$PIXODROME_ROOT/etc/default/grub"
export PATH="$PIXODROME_ROOT/bin:$PATH"

expect() {
    if [[ $2 == "$3" ]]; then echo "ok   $1"; else echo "FAIL $1: expected '$3', got '$2'"; exit 1; fi
}
fails() { if "$hook" "$@" 2> /dev/null; then echo succeeded; else echo failed; fi; }

kernel 7.3.9-300.fc45.x86_64; kernel 7.3.10-300.fc45.x86_64; kernel 0-rescue-abc
kernel 7.4.0-1.cachyos1.lto.fc45.x86_64
"$hook" refresh
expect "takes the newest Fedora kernel" "$(cat "$default")" /boot/vmlinuz-7.3.10-300.fc45.x86_64
kernel 7.4.1-1.cachyos1.lto.fc45.x86_64; "$hook" add 7.4.1-1.cachyos1.lto.fc45.x86_64
expect "stays on Fedora after a CachyOS update" "$(cat "$default")" /boot/vmlinuz-7.3.10-300.fc45.x86_64
kernel 7.3.11-300.fc45.x86_64; "$hook" add 7.3.11-300.fc45.x86_64
expect "follows a Fedora update" "$(cat "$default")" /boot/vmlinuz-7.3.11-300.fc45.x86_64
"$hook" remove 7.3.11-300.fc45.x86_64
expect "falls back when that kernel is removed" "$(cat "$default")" /boot/vmlinuz-7.3.10-300.fc45.x86_64

echo /boot > "$PIXODROME_ROOT/prefix"
expect "accepts the answer of grubby without a partition for /boot" "$(fails refresh)" succeeded
rm "$PIXODROME_ROOT/prefix"

# The entry of Easy Anti-Cheat has the same kernel as the usual one.
eac="$PIXODROME_ROOT/boot/loader/entries/Fedora-pixodrome-eac.conf"
mkdir -p "${eac%/*}"; echo "version 7.3.10-300.fc45.x86_64" > "$eac"
echo /boot/vmlinuz-7.3.9-300.fc45.x86_64 > "$default"
"$hook" remove 7.3.11-300.fc45.x86_64
expect "the entry of Easy Anti-Cheat is not the default one" "$(cat "$default"; ls "$PIXODROME_ROOT/usual")" \
    "/boot/vmlinuz-7.3.10-300.fc45.x86_64
$PIXODROME_ROOT/usual"
rm "$eac"

# Protected Games: only a kernel with the signed module gives a display.
state="$PIXODROME_ROOT/var/lib/pixodrome/nvidia-signed"
mkdir -p "${state%/*}"; touch "$state"; driver nvidia-driver 620.85.02
module 7.3.9-300.fc45.x86_64 620.85.02 "ublue kernel"
"$hook" refresh
expect "NVIDIA: takes the kernel of the signed driver" "$(cat "$default")" /boot/vmlinuz-7.3.9-300.fc45.x86_64
no_module 7.3.9-300.fc45.x86_64
expect "NVIDIA: without that kernel, it says what to do" "$("$hook" refresh 2>&1 | grep -c 'run Pixodrome again')" 1

# A CachyOS kernel comes, which Fedora makes the default one: whatever the choice was before,
# and without any choice, the display stays.
module 7.3.9-300.fc45.x86_64 620.85.02 "ublue kernel"
for choice in cachyos signed; do
    echo /boot/vmlinuz-7.4.1-1.cachyos1.lto.fc45.x86_64 > "$default"
    "$here/system/pixodrome-default-kernel" $choice add 2> /dev/null
    expect "signed driver, choice $choice: only its kernel can be the default one" "$(cat "$default")" /boot/vmlinuz-7.3.9-300.fc45.x86_64
done
no_module 7.3.9-300.fc45.x86_64; echo /boot/vmlinuz-7.4.1-1.cachyos1.lto.fc45.x86_64 > "$default"
"$here/system/pixodrome-default-kernel" cachyos add 2> /dev/null; "$here/system/pixodrome-default-kernel" signed add 2> /dev/null
expect "signed driver: without any kernel for it, nothing changes" "$(cat "$default")" /boot/vmlinuz-7.4.1-1.cachyos1.lto.fc45.x86_64
rm "$state"; module 7.3.9-300.fc45.x86_64 620.85.02; driver
"$here/system/pixodrome-default-kernel" signed add 2> /dev/null
expect "without any driver, its rule does nothing" "$(cat "$default")" /boot/vmlinuz-7.4.1-1.cachyos1.lto.fc45.x86_64
no_module 7.3.9-300.fc45.x86_64

# Performance: the same with the module that akmods builds, for the version of the driver.
fedora=(7.3.9-300.fc45.x86_64 7.3.10-300.fc45.x86_64) cachyos=(7.4.0-1.cachyos1.lto.fc45.x86_64 7.4.1-1.cachyos1.lto.fc45.x86_64)
rm "$PIXODROME_ROOT/boot/vmlinuz-7.3.11-300.fc45.x86_64"
card 0x10de; driver nvidia-driver 620.85.02
module "${fedora[0]}" 620.85.02; module "${cachyos[1]}" 620.85.02
"$hook" add "${fedora[1]}"
expect "Terra: a new Fedora kernel waits for its module" "$(cat "$default")" "/boot/vmlinuz-${fedora[0]}"
expect "Terra: akmods builds it at the next start" "$(units)" "akmods@${fedora[1]}.service"
module "${fedora[1]}" 610.10; "$hook" add
expect "Terra: the module of an older driver does not count" "$(cat "$default")" "/boot/vmlinuz-${fedora[0]}"
module "${fedora[1]}" 620.85.02; "$hook" add
expect "Terra: once built, it becomes the default one" "$(cat "$default")" "/boot/vmlinuz-${fedora[1]}"
expect "Terra: nothing is left to build" "$(units)" ""
no_module "${fedora[1]}"; echo "${fedora[1]}" > "$PIXODROME_ROOT/builds"; "$hook" refresh
expect "Terra: on request, it is built at once" "$(cat "$default")" "/boot/vmlinuz-${fedora[1]}"
rm "$PIXODROME_ROOT/builds"; no_module "${fedora[1]}"
expect "Terra: if it cannot be built, the older one that has it is enough" "$(fails refresh)" succeeded
expect "Terra: and it is the default one" "$(cat "$default")" "/boot/vmlinuz-${fedora[0]}"
no_module "${fedora[0]}"; echo "/boot/vmlinuz-${cachyos[1]}" > "$default"
expect "Terra: no Fedora kernel has it: a failure" "$(fails refresh)" failed
expect "Terra: and nothing has changed" "$(cat "$default")" "/boot/vmlinuz-${cachyos[1]}"
# After an update of the driver, no kernel has its module yet: akmods builds it at startup.
"$hook" add "${cachyos[1]}"
expect "Terra: a CachyOS update does not take the place back meanwhile" "$(cat "$default")" "/boot/vmlinuz-${fedora[1]}"

# The other choice, with the same rules.
choose() { "$here/system/pixodrome-default-kernel" cachyos "$@" 2> /dev/null; }
state_of() { if choose "$@"; then echo succeeded; else echo failed; fi; }
expect "CachyOS: on request, the newest one that has the driver" "$(state_of refresh; cat "$default")" "succeeded
/boot/vmlinuz-${cachyos[1]}"
module "${cachyos[0]}" 620.85.02; no_module "${cachyos[1]}"; echo "/boot/vmlinuz-${cachyos[1]}" > "$default"
choose add
expect "CachyOS: a new kernel waits for its module" "$(cat "$default")" "/boot/vmlinuz-${cachyos[0]}"
expect "CachyOS: akmods builds it at the next start" "$(units | grep -cF "akmods@${cachyos[1]}.service")" 1
no_module "${cachyos[0]}"; module "${fedora[0]}" 620.85.02; echo "/boot/vmlinuz-${cachyos[1]}" > "$default"
choose add
expect "CachyOS: without any, a kernel that has the driver" "$(cat "$default")" "/boot/vmlinuz-${fedora[0]}"
echo "/boot/vmlinuz-${cachyos[1]}" > "$default"
expect "CachyOS: on request, this is a failure" "$(state_of refresh)" failed
expect "CachyOS: which leaves a kernel that has the driver" "$(cat "$default")" "/boot/vmlinuz-${fedora[0]}"
no_module "${fedora[0]}"; choose add
expect "CachyOS: no kernel has it: akmods builds it for the one that starts" "$(cat "$default")" "/boot/vmlinuz-${cachyos[1]}"
echo "${cachyos[1]}" > "$PIXODROME_ROOT/builds"
expect "CachyOS: on request, it is built at once" "$(state_of refresh; cat "$default")" "succeeded
/boot/vmlinuz-${cachyos[1]}"

# The series 580: the LTS kernel, even next to a newer one that still has the driver.
lts=6.18.70-1.cachylts1.fc45.x86_64
kernel "$lts"
driver nvidia-driver-580xx 620.85.02; module "${cachyos[0]}" 620.85.02; echo "$lts" > "$PIXODROME_ROOT/builds"
no_module "${cachyos[1]}"; choose add
expect "580: until the LTS kernel has the driver, another one of CachyOS" "$(cat "$default")" "/boot/vmlinuz-${cachyos[0]}"
expect "580: akmods builds it at the next start" "$(units | grep -cF "akmods@$lts.service")" 1
expect "580: on request, it is built at once" "$(state_of refresh; cat "$default")" "succeeded
/boot/vmlinuz-$lts"
driver nvidia-driver 620.85.02; choose add
expect "the current series: the newest that has the driver" "$(cat "$default")" "/boot/vmlinuz-${cachyos[0]}"
no_module "${cachyos[0]}"; no_module "$lts"; rm "$PIXODROME_ROOT/boot/vmlinuz-$lts"

# A kernel without its startup image does not start.
rm "$PIXODROME_ROOT/boot/initramfs-${cachyos[1]}.img"; card 0x1002; choose add
expect "CachyOS: a kernel without its initramfs waits" "$(cat "$default")" "/boot/vmlinuz-${cachyos[0]}"
rm "$PIXODROME_ROOT/boot/initramfs-${fedora[1]}.img"; "$hook" refresh
expect "Fedora: so does it" "$(cat "$default")" "/boot/vmlinuz-${fedora[0]}"
touch "$PIXODROME_ROOT/boot/initramfs-"{"${cachyos[1]}","${fedora[1]}"}.img; card 0x10de

# The user removes the default kernel: the files are gone when the rule of DNF runs.
rm "$PIXODROME_ROOT/boot/vmlinuz-${cachyos[1]}"; echo "/boot/vmlinuz-${cachyos[1]}" > "$default"
card 0x1002; choose add
expect "CachyOS: once the default kernel is removed, the other one" "$(cat "$default")" "/boot/vmlinuz-${cachyos[0]}"
# Its own signature only: Secure Boot may refuse it.
kernel 7.9.9-1-cachyos-eac; choose add
expect "CachyOS: never its kernel for Easy Anti-Cheat" "$(cat "$default")" "/boot/vmlinuz-${cachyos[0]}"
rm "$PIXODROME_ROOT/boot/vmlinuz-7.9.9-1-cachyos-eac"; kernel "${cachyos[1]}"

# Without the card, or without the driver, only the versions count.
no_module "${cachyos[1]}"; rm "$PIXODROME_ROOT/builds"
for situation in "0x1002 nvidia-driver" "0x10de"; do
    read -r vendor name <<< "$situation"
    card "$vendor"; driver ${name:+"$name" 620.85.02}
    "$hook" add
    expect "$situation: the newest Fedora kernel" "$(cat "$default")" "/boot/vmlinuz-${fedora[1]}"
    choose add
    expect "$situation: the newest CachyOS kernel" "$(cat "$default")" "/boot/vmlinuz-${cachyos[1]}"
done

# Nothing is claimed that is not so.
touch "$PIXODROME_ROOT/broken"; echo /boot/vmlinuz-7.4.1-1.cachyos1.lto.fc45.x86_64 > "$default"
expect "a default that does not change is a failure" "$(fails refresh)" failed
rm "$PIXODROME_ROOT/broken"
echo 'GRUB_DEFAULT=0' > "$PIXODROME_ROOT/etc/default/grub"
expect "a menu with a fixed entry is a failure" "$(fails refresh)" failed
expect "nothing has changed" "$(cat "$default")" /boot/vmlinuz-7.4.1-1.cachyos1.lto.fc45.x86_64
# After an update, CachyOS still follows: GRUB may read this choice again later.
expect "CachyOS: a menu with a fixed entry is a failure too" "$(state_of refresh)" failed
expect "and says why" "$("$here/system/pixodrome-default-kernel" cachyos refresh 2>&1 | grep -c 'always starts the same entry')" 1
expect "nothing has changed either" "$(cat "$default")" /boot/vmlinuz-7.4.1-1.cachyos1.lto.fc45.x86_64
for command in add remove; do
    expect "but it never blocks an update: $command" "$(fails $command; state_of $command)" "succeeded
succeeded"
done
expect "nor the replacement of a driver" "$("$here/system/pixodrome-default-kernel" set "${fedora[1]}" && cat "$default")" "/boot/vmlinuz-${fedora[1]}"
# What has to be true before the local key goes: see pixodrome-local-key-removal.
starts() { if "$here/system/pixodrome-default-kernel" "$1" is-default 2> /dev/null; then echo yes; else echo no; fi; }
echo "/boot/vmlinuz-${fedora[0]}" > "$default"; echo GRUB_DEFAULT=saved > "$PIXODROME_ROOT/etc/default/grub"
expect "a kernel of Fedora is the default one" "$(starts fedora; starts cachyos)" "yes
no"
kept="/boot/vmlinuz-${fedora[0]}"
echo "/boot/vmlinuz-${cachyos[0]}" > "$default"
expect "a kernel of CachyOS is the default one" "$(starts fedora; starts cachyos)" "no
yes"
echo /boot/vmlinuz-7.2.1-100.fc45.x86_64 > "$default"
expect "a kernel that is gone does not count" "$(starts fedora)" no
echo "$kept" > "$default"
echo GRUB_DEFAULT=0 > "$PIXODROME_ROOT/etc/default/grub"
expect "a menu that does not follow it" "$(starts fedora)" no
expect "asking changes nothing" "$(cat "$default")" "$kept"

# This file is a shell script: the same answers as the plan (startup_menu.rs).
while IFS='|' read -r answer text; do
    printf '%b\n' "$text" > "$PIXODROME_ROOT/etc/default/grub"
    expect "GRUB_DEFAULT in $text: $answer" "$(fails refresh)" "$answer"
done <<'END'
succeeded|GRUB_DEFAULT='saved'
succeeded|GRUB_DEFAULT=saved # the last one chosen
succeeded|  GRUB_DEFAULT="saved" # the last one chosen
succeeded|GRUB_DEFAULT=0\nGRUB_DEFAULT=saved
failed|GRUB_DEFAULT=saved\nGRUB_DEFAULT=0
failed|#GRUB_DEFAULT=saved
failed|GRUB_DEFAULT="saved>1"
failed|GRUB_TIMEOUT=5
END
rm "$PIXODROME_ROOT/etc/default/grub"
expect "without this file, a failure" "$(fails refresh)" failed
echo 'GRUB_DEFAULT="saved"' > "$PIXODROME_ROOT/etc/default/grub"
rm "$PIXODROME_ROOT"/boot/vmlinuz-*.fc45.x86_64; kernel 7.4.1-1.cachyos1.lto.fc45.x86_64
expect "without a Fedora kernel, it fails" "$(fails refresh)" failed
expect "and says what to do" "$("$hook" refresh 2>&1 | grep -c 'dnf install kernel-core')" 1
expect "and changes nothing" "$(cat "$default")" /boot/vmlinuz-7.4.1-1.cachyos1.lto.fc45.x86_64
expect "CachyOS is still possible" "$(state_of refresh)" succeeded
rm "$PIXODROME_ROOT/boot/vmlinuz-7.4.1-1.cachyos1.lto.fc45.x86_64"
expect "without a CachyOS kernel, it is not" "$(state_of refresh)" failed
expect "but it never blocks the installation of a kernel" "$(fails add 7.4.1-1.cachyos1.lto.fc45.x86_64)" succeeded
