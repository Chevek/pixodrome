#!/usr/bin/bash
# shellcheck disable=SC2016
# Tests what keeps the Fedora kernel as the default one, in a fake root. Changes nothing
# on the system. The real grubby is tried by the case default_kernel of
# tests/containers/leftovers.sh.
set -eu
here="$(cd "$(dirname "$0")/.." && pwd)"
hook="$here/system/98-pixodrome-fedora-default.install"
export PIXODROME_ROOT; PIXODROME_ROOT="$(mktemp -d)"
trap 'rm -rf "$PIXODROME_ROOT"' EXIT
mkdir -p "$PIXODROME_ROOT"/{boot,bin,etc/default}
default="$PIXODROME_ROOT/default"
echo 'GRUB_DEFAULT=saved' > "$PIXODROME_ROOT/etc/default/grub"

# Remembers the default kernel, as the variables of GRUB do.
cat > "$PIXODROME_ROOT/bin/grubby" <<'STUB'
#!/bin/bash
case $1 in
    --set-default=*) [[ ! -e $PIXODROME_ROOT/broken ]] || exit 0; echo "${1#*=}" > "$PIXODROME_ROOT/default" ;;
    # Without a partition for /boot, the real one answers /boot/boot/vmlinuz-...
    --default-kernel) echo "$(cat "$PIXODROME_ROOT/prefix" 2> /dev/null)$(cat "$PIXODROME_ROOT/default")" ;;
esac
STUB
printf '#!/bin/bash\ncat "${@: -1}"\n' > "$PIXODROME_ROOT/bin/modinfo"
chmod +x "$PIXODROME_ROOT"/bin/*
export PATH="$PIXODROME_ROOT/bin:$PATH"

kernel() { touch "$PIXODROME_ROOT/boot/vmlinuz-$1"; echo "/boot/vmlinuz-$1" > "$default"; }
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

# Protected Games: only a kernel with the signed module gives a display.
mkdir -p "$PIXODROME_ROOT/var/lib/pixodrome" "$PIXODROME_ROOT/lib/modules/7.3.9-300.fc45.x86_64/extra"
touch "$PIXODROME_ROOT/var/lib/pixodrome/nvidia-signed"
echo "ublue kernel" > "$PIXODROME_ROOT/lib/modules/7.3.9-300.fc45.x86_64/extra/nvidia.ko.xz"
"$hook" refresh
expect "NVIDIA: takes the kernel of the signed driver" "$(cat "$default")" /boot/vmlinuz-7.3.9-300.fc45.x86_64
rm "$PIXODROME_ROOT/lib/modules/7.3.9-300.fc45.x86_64/extra/nvidia.ko.xz"
expect "NVIDIA: without that kernel, it says what to do" "$("$hook" refresh 2>&1 | grep -c 'run Pixodrome again')" 1
rm -r "${PIXODROME_ROOT:?}"/{lib,var}

# Nothing is claimed that is not so.
touch "$PIXODROME_ROOT/broken"; echo /boot/vmlinuz-7.4.1-1.cachyos1.lto.fc45.x86_64 > "$default"
expect "a default that does not change is a failure" "$(fails refresh)" failed
rm "$PIXODROME_ROOT/broken"
echo 'GRUB_DEFAULT=0' > "$PIXODROME_ROOT/etc/default/grub"
expect "a menu with a fixed entry is a failure" "$(fails refresh)" failed
expect "nothing has changed" "$(cat "$default")" /boot/vmlinuz-7.4.1-1.cachyos1.lto.fc45.x86_64
echo 'GRUB_DEFAULT="saved"' > "$PIXODROME_ROOT/etc/default/grub"
rm "$PIXODROME_ROOT"/boot/vmlinuz-*.fc45.x86_64; kernel 7.4.1-1.cachyos1.lto.fc45.x86_64
expect "without a Fedora kernel, it fails" "$(fails refresh)" failed
expect "and says what to do" "$("$hook" refresh 2>&1 | grep -c 'dnf install kernel-core')" 1
expect "and changes nothing" "$(cat "$default")" /boot/vmlinuz-7.4.1-1.cachyos1.lto.fc45.x86_64
expect "but it never blocks the installation of a kernel" "$(fails add 7.4.1-1.cachyos1.lto.fc45.x86_64)" succeeded
