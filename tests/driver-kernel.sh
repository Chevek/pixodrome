#!/usr/bin/bash
# shellcheck disable=SC2016
# Tests for which kernel the NVIDIA driver is built, and which one becomes the default,
# in a fake root. The real tools are tried by the case driver_kernel of
# tests/containers/leftovers.sh.
set -eu
here="$(cd "$(dirname "$0")/.." && pwd)"
export PIXODROME_ROOT; PIXODROME_ROOT="$(mktemp -d)"
trap 'rm -rf "${PIXODROME_ROOT:?}"' EXIT
# shellcheck source=tests/fake-nvidia
. "$here/tests/fake-nvidia"
headers="$PIXODROME_ROOT/usr/src/kernels" plugins="$PIXODROME_ROOT/etc/kernel/install.d"
firmware="$PIXODROME_ROOT/sys/firmware/efi/efivars"
mkdir -p "$plugins"
card 0x10de; driver nvidia-driver 620.85.02
fake uname 'echo 7.3.9-300.fc45.x86_64'
fake pgrep 'exit 1'
# As the real one, it succeeds even if it builds nothing.
fake akmods '[[ ! -e $PIXODROME_ROOT/broken ]] || exit 0
echo "built $2" | tee -a "$PIXODROME_ROOT/done"
mkdir -p "$PIXODROME_ROOT/lib/modules/$2"; echo "620.85.02 akmods" > "$PIXODROME_ROOT/lib/modules/$2/nvidia"'
fake grubby 'case $1 in
    --default-kernel) sed -n "s#^default #/boot/vmlinuz-#p" "$PIXODROME_ROOT/done" ;;
    *) echo "default ${1##*/vmlinuz-}" | tee -a "$PIXODROME_ROOT/done" ;;
esac'
fake dnf 'mkdir -p "$PIXODROME_ROOT/usr/src/kernels/7.3.11-300.fc45.x86_64"; echo "$*" | tee -a "$PIXODROME_ROOT/done"'
export PATH="$PIXODROME_ROOT/bin:$PATH"

fedora=7.3.10-300.fc45.x86_64 cachyos=7.4.0-3.cachyos1.fc45.x86_64
# What the script writes, then what it has done, with these headers.
expect() {
    local answer what="$1" wanted="$2" done="$3"; shift 3
    rm -rf "${headers:?}" "${PIXODROME_ROOT:?}/lib" "$PIXODROME_ROOT/done"; mkdir -p "$headers"; touch "$PIXODROME_ROOT/done"
    for kernel in "$@"; do mkdir "$headers/$kernel"; done
    answer="$("$here/system/pixodrome-driver-kernel" 2> /dev/null)" || answer=failed
    [[ $answer == "$wanted" ]] || { echo "FAIL $what: expected $wanted, got $answer"; exit 1; }
    [[ $(paste -sd , "$PIXODROME_ROOT/done") == "$done" ]] ||
        { echo "FAIL $what: expected $done, did $(paste -sd , "$PIXODROME_ROOT/done")"; exit 1; }
    echo "ok   $what"
}
# Whether the kernel that counts has the driver, with what the last call has left.
check() {
    local answer=yes before after
    before="$(find "$PIXODROME_ROOT" | sort)"
    "$here/system/pixodrome-driver-kernel" check > /dev/null 2>&1 || answer=no
    after="$(find "$PIXODROME_ROOT" | sort)"
    [[ $answer == "$2" && $before == "$after" ]] || { echo "FAIL $1: expected $2, got $answer"; exit 1; }
    echo "ok   $1"
}

secure_boot() { printf '\6\0\0\0%b' "$1" > "$firmware/SecureBoot-8be4df61-93ca-11d2-aa0d-00e098032b8c"; }
expect "without UEFI, the newest" "$cachyos" "built $cachyos,default $cachyos" "$fedora" "$cachyos"
mkdir -p "$firmware"
secure_boot '\0'
in_use=7.3.9-300.fc45.x86_64
expect "the kernel in use has its headers" $in_use "built $in_use" $in_use "$cachyos"
check "it has the driver" yes
no_module $in_use
check "its driver is gone" no
module "$cachyos" 620.85.02
check "another kernel has it, but it can be built for the one in use" no
expect "without Secure Boot, the newest" "$cachyos" "built $cachyos,default $cachyos" "$fedora" "$cachyos"
check "before the restart, the kernel that will start has the driver" yes
no_module "$cachyos"
check "none has it" no
module $in_use 620.85.02
check "the kernel in use has it, without its headers" yes
expect "no headers at all" failed ""
check "neither headers nor driver" no
touch "$PIXODROME_ROOT/broken"
expect "a kernel without the driver does not become the default one" failed "" "$cachyos"
expect "the driver cannot be built for the kernel in use" failed "" $in_use
rm "$PIXODROME_ROOT/broken"

touch "$plugins/98-pixodrome-fedora-default.install"
expect "the kernel of Fedora is kept by default" "$fedora" "built $fedora,default $fedora" "$fedora" "$cachyos"
rm "$plugins/98-pixodrome-fedora-default.install"
installed="install -y kernel-devel-matched,built 7.3.11-300.fc45.x86_64,default 7.3.11-300.fc45.x86_64"
for answer in '\1' ''; do
    secure_boot "$answer"
    expect "Secure Boot (${answer:-no answer}): the newest one of Fedora" "$fedora" "built $fedora,default $fedora" "$fedora" "$cachyos"
    expect "Secure Boot (${answer:-no answer}): only the headers of CachyOS" 7.3.11-300.fc45.x86_64 "$installed" "$cachyos"
done
fake dnf 'exit 1'
expect "the headers of Fedora cannot come" failed "" "$cachyos"
