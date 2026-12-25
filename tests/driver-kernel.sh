#!/usr/bin/bash
# shellcheck disable=SC2016
# Tests for which kernel the NVIDIA driver is built, and which one becomes the default,
# in a fake root. The real tools are tried by the case driver_kernel of
# tests/containers/leftovers.sh.
set -eu
here="$(cd "$(dirname "$0")/.." && pwd)"
export PIXODROME_ROOT; PIXODROME_ROOT="$(mktemp -d)"
trap 'rm -rf "$PIXODROME_ROOT"' EXIT
headers="$PIXODROME_ROOT/usr/src/kernels" plugins="$PIXODROME_ROOT/etc/kernel/install.d"
firmware="$PIXODROME_ROOT/sys/firmware/efi/efivars"
mkdir -p "$PIXODROME_ROOT/bin" "$plugins"
fake() { printf '#!/usr/bin/bash\n%s\n' "$2" > "$PIXODROME_ROOT/bin/$1"; chmod +x "$PIXODROME_ROOT/bin/$1"; }
fake uname 'echo 7.3.9-300.fc45.x86_64'
fake akmods 'echo "built $2" | tee -a "$PIXODROME_ROOT/done"'
fake grubby 'echo "default ${1##*/vmlinuz-}" | tee -a "$PIXODROME_ROOT/done"'
fake dnf 'mkdir -p "$PIXODROME_ROOT/usr/src/kernels/7.3.11-300.fc45.x86_64"; echo "$*" | tee -a "$PIXODROME_ROOT/done"'
export PATH="$PIXODROME_ROOT/bin:$PATH"

fedora=7.3.10-300.fc45.x86_64 cachyos=7.4.0-3.cachyos1.fc45.x86_64
# What the script writes, then what it has done, with these headers.
expect() {
    local answer what="$1" wanted="$2" done="$3"; shift 3
    rm -rf "$headers" "$PIXODROME_ROOT/done"; mkdir -p "$headers"; touch "$PIXODROME_ROOT/done"
    for kernel in "$@"; do mkdir "$headers/$kernel"; done
    answer="$("$here/system/pixodrome-driver-kernel" 2> /dev/null)" || answer=failed
    [[ $answer == "$wanted" ]] || { echo "FAIL $what: expected $wanted, got $answer"; exit 1; }
    [[ $(paste -sd , "$PIXODROME_ROOT/done") == "$done" ]] ||
        { echo "FAIL $what: expected $done, did $(paste -sd , "$PIXODROME_ROOT/done")"; exit 1; }
    echo "ok   $what"
}

secure_boot() { printf '\6\0\0\0%b' "$1" > "$firmware/SecureBoot-8be4df61-93ca-11d2-aa0d-00e098032b8c"; }
expect "without UEFI, the newest" "$cachyos" "built $cachyos,default $cachyos" "$fedora" "$cachyos"
mkdir -p "$firmware"
secure_boot '\0'
expect "the kernel in use has its headers" 7.3.9-300.fc45.x86_64 "" 7.3.9-300.fc45.x86_64 "$cachyos"
expect "without Secure Boot, the newest" "$cachyos" "built $cachyos,default $cachyos" "$fedora" "$cachyos"
expect "no headers at all" failed ""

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
