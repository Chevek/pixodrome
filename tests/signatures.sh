#!/usr/bin/bash
# Tests what tells whether Secure Boot accepts a kernel and its NVIDIA module, with real
# certificates and a fake firmware, in a fake root.
set -eu
here="$(cd "$(dirname "$0")/.." && pwd)"
export PIXODROME_ROOT; PIXODROME_ROOT="$(mktemp -d)"
trap 'rm -rf "${PIXODROME_ROOT:?}"' EXIT
# shellcheck source=tests/fake-nvidia
. "$here/tests/fake-nvidia"
# shellcheck source=tests/fake-firmware
. "$here/tests/fake-firmware"
export PATH="$PIXODROME_ROOT/bin:$PATH"
fedora=7.3.9-300.fc45.x86_64 cachyos=7.4.0-3.cachyos1.fc45.x86_64
mkdir -p "$PIXODROME_ROOT/boot"

# 0: accepted, 1: refused, 10: the key is only requested, 126: no answer.
expect() {
    local code=0
    "$here/system/pixodrome-signatures" "${@:3}" 2> "$PIXODROME_ROOT/reason" || code=$?
    if [[ $code == "$2" && ( $code == 0 || -s $PIXODROME_ROOT/reason ) ]]; then echo "ok   $1"
    else echo "FAIL $1: expected $2, got $code: $(cat "$PIXODROME_ROOT/reason")"; exit 1; fi
}
kernel_signed_by() { signed_by "${@:2}" > "$PIXODROME_ROOT/boot/vmlinuz-$1"; }

create_key fedora-ca
create_certified_key fedora-signer fedora-ca
# With a first bit of one, openssl shows a zero before it, and modinfo does not.
create_key local -set_serial 0xD11C83243AC35ABDC2857F0423DD30B0
create_key other -set_serial 0x481DE8891E3B0FEE09B7261BD8506C36DE0ECDD9

# Without Secure Boot, nothing is refused.
kernel_signed_by "$cachyos"; module "$fedora" 620.85.02 local
expect "no UEFI: the kernel" 0 kernel "$cachyos"
expect "no UEFI: the module" 0 module "$fedora"
firmware 0
expect "Secure Boot off" 0 kernel "$cachyos"
firmware 1
printf '\1' | variable "MokSBStateRT-$shim"
expect "the user turned the validation of shim off" 0 kernel "$cachyos"
printf '\7\0\0\0\1' > "$variables/MokSBStateRT-$shim"
expect "unless shim did not write it" 1 kernel "$cachyos"
rm "$variables/MokSBStateRT-$shim"

# The kernel.
expect "a kernel without a signature" 1 kernel "$cachyos"
kernel_signed_by "$fedora" fedora-signer
expect "a key that nobody certifies here" 1 kernel "$fedora"
trust "$mok" fedora-ca
expect "a key certified by the one of the list of shim" 0 kernel "$fedora"
kernel_signed_by "$cachyos" local
expect "a key that nothing trusts" 1 kernel "$cachyos"
trust "$db" other local
expect "a personal key of the firmware" 0 kernel "$cachyos"
rm "$variables/$db"
trust "MokListRT1-$shim" local
expect "a key of the second part of the list" 0 kernel "$cachyos"
trust "MokDel-$shim" local
expect "a key that goes at the next start" 1 kernel "$cachyos"
trust "$db" local
expect "which the firmware has too" 0 kernel "$cachyos"
rm "$variables/"{"$db","MokDel-$shim","MokListRT1-$shim"}
kernel_signed_by "$cachyos" other fedora-signer
expect "one of two signatures is enough" 0 kernel "$cachyos"
truncate -s -10 "$PIXODROME_ROOT/boot/vmlinuz-$cachyos"
expect "a file that is not whole" 1 kernel "$cachyos"
: > "$PIXODROME_ROOT/boot/vmlinuz-$cachyos"
expect "an empty file" 1 kernel "$cachyos"
rm "$PIXODROME_ROOT/boot/vmlinuz-$cachyos"
expect "no file: nothing is claimed" 126 kernel "$cachyos"

# The one in use, whose name the kernel gives.
fake uname 'echo in-use'
kernel_signed_by in-use local
expect "the kernel in use" 1 kernel
trust "$mok" fedora-ca local
expect "with its key" 0 kernel
trust "$mok" fedora-ca

# The module.
expect "a module signed by a key that nothing trusts" 1 module "$fedora"
trust "MokNew-$shim" local
expect "whose key waits for the MOK screen" 10 module "$fedora"
rm "$variables/MokNew-$shim"
trust "$mok" fedora-ca local
expect "whose key is enrolled" 0 module "$fedora"
module "$cachyos" 620.85.02 local
expect "the same with CachyOS" 0 module "$cachyos"
trust "$mok" fedora-ca; trust "$db" local
expect "a key of the firmware: the kernel of Fedora takes it" 0 module "$fedora"
expect "a key of the firmware: the one of CachyOS does not" 1 module "$cachyos"
module "$fedora" 620.85.02 unsigned
expect "a module without a signature" 1 module "$fedora"
module "$fedora" 620.85.02 unreadable
expect "a signature that modinfo cannot read" 126 module "$fedora"
no_module "$fedora"
expect "no module: nothing is refused" 0 module "$fedora"

# Another module, that akmods builds too.
camera=v4l2loopback
module "$fedora" 620.85.02 local; trust "$mok" fedora-ca local; trust "$db" fedora-ca
other_module "$camera" "$fedora" 0.15.4 unsigned
expect "another module without a signature" 1 module "$fedora" "$camera"
grep -qF "the module $camera of the kernel $fedora" "$PIXODROME_ROOT/reason" || { cat "$PIXODROME_ROOT/reason"; exit 1; }
expect "says nothing of the driver" 0 module "$fedora"
other_module "$camera" "$fedora" 0.15.4 local
expect "another module whose key is enrolled" 0 module "$fedora" "$camera"
trust "$mok" fedora-ca; trust "MokNew-$shim" local
expect "or waits for the MOK screen" 10 module "$fedora" "$camera"
rm "$variables/MokNew-$shim"
other_module "$camera" "$cachyos" 0.15.4 other own
expect "a kernel accepts the module that comes with it" 0 module "$cachyos" "$camera"

# Whose key signed it, whether Secure Boot is on or not.
firmware 0
expect "this key signed it" 0 signed-module "$fedora" "$camera" "$keys/local.der"
expect "another one did not" 1 signed-module "$fedora" "$camera" "$keys/other.der"
other_module "$camera" "$fedora" 0.15.4 unsigned
expect "nothing signed it" 1 signed-module "$fedora" "$camera" "$keys/local.der"
other_module "$camera" "$fedora" 0.15.4 unreadable
expect "its signature cannot be read" 126 signed-module "$fedora" "$camera" "$keys/local.der"
expect "a certificate that is not there" 126 signed-module "$fedora" "$camera" "$keys/none.der"
no_module "$fedora"; firmware 1; trust "$db" local

# A module that is not built yet: the key of akmods, or the copy of its certificate, that everyone
# reads.
certs="$PIXODROME_ROOT/etc/pki/akmods/certs" copy="$PIXODROME_ROOT/var/lib/pixodrome/local-key.der"
mkdir -p "$certs" "${copy%/*}"
expect "no key of this computer" 1 built "$cachyos"
cp "$keys/local.der" "$certs/public_key.der"
expect "a key of the firmware: a kernel of Fedora would take it" 0 built "$fedora"
expect "a key of the firmware: one of CachyOS would not" 1 built "$cachyos"
grep -qF "only take a key confirmed on the MOK screen" "$PIXODROME_ROOT/reason" || { cat "$PIXODROME_ROOT/reason"; exit 1; }
rm "$variables/$db"
expect "a key that nothing trusts" 1 built "$fedora"
trust "MokNew-$shim" local
for kernel in "$fedora" "$cachyos"; do expect "a key that waits for the MOK screen: $kernel" 10 built "$kernel"; done
rm "$variables/MokNew-$shim"; trust "$mok" fedora-ca local
for kernel in "$fedora" "$cachyos"; do expect "the local key is enrolled: $kernel" 0 built "$kernel"; done
trust "MokDel-$shim" local
expect "it goes at the next start" 1 built "$cachyos"
rm "$variables/MokDel-$shim"
mv "$certs/public_key.der" "$copy"
expect "only the copy can be read" 0 built "$cachyos"
if [[ $EUID -ne 0 ]]; then
    chmod 000 "$certs"
    expect "the copy, without root" 0 built "$cachyos"
    rm "$copy"
    expect "without root nor a copy: no answer" 126 built "$cachyos"
    chmod 755 "$certs"
fi
rm -rf "$copy" "$certs"
firmware 0
expect "Secure Boot off: no key is needed" 0 built "$cachyos"
firmware 1

# The driver, wherever it is: one kernel that starts and loads its module is enough.
card 0x10de; driver nvidia-driver 620.85.02
driver_is() { expect "the driver: $1" "$2" driver; }
kernel_signed_by "$fedora" fedora-signer; kernel_signed_by "$cachyos" local
trust "$mok" fedora-ca; trust "$db" local
module "$cachyos" 620.85.02 local; no_module "$fedora"
driver_is "the only kernel that has it refuses a key of the firmware" 1
module "$fedora" 620.85.02 local
driver_is "a kernel of Fedora takes this key" 0
kernel_signed_by "$fedora"
driver_is "but it does not start" 1
kernel_signed_by "$fedora" fedora-signer; module "$fedora" 610.1 local
driver_is "its module is that of another version" 1
module "$fedora" 620.85.02 unreadable
driver_is "nothing tells who signed it" 126
module "$fedora" 620.85.02 other; trust "MokNew-$shim" other
driver_is "its key is only requested" 10
rm "$variables/MokNew-$shim" "$variables/$db"; trust "$mok" fedora-ca local
driver_is "the local key is enrolled: a kernel of CachyOS takes it" 0
no_module "$cachyos"; no_module "$fedora"
driver_is "no kernel has it" 1
trust "$mok" fedora-ca; trust "$db" local

# In Setup Mode, Secure Boot is off, but comes back on with the factory keys. They erase every other
# key of the firmware: only the list of shim is still there afterwards.
kernel_signed_by "$fedora" fedora-signer; kernel_signed_by "$cachyos"
module "$cachyos" 620.85.02 local; module "$fedora" 620.85.02 local
for state in 0 1; do
    firmware $state 1; trust "$mok" fedora-ca; trust "$db" local
    in_setup_mode() { expect "Setup Mode, SecureBoot=$state: $1" "${@:2}"; }
    in_setup_mode "the kernel of Fedora" 0 kernel "$fedora"
    in_setup_mode "a kernel without a signature" 1 kernel "$cachyos"
    kernel_signed_by "$cachyos" local
    in_setup_mode "a kernel that only a personal key signed" 1 kernel "$cachyos"
    in_setup_mode "a module that only a personal key signed" 1 module "$fedora"
    trust "$mok" fedora-ca local
    in_setup_mode "the kernel, once the local key is enrolled" 0 kernel "$cachyos"
    in_setup_mode "the module too" 0 module "$cachyos"
    trust "MokDel-$shim" local
    in_setup_mode "unless this key goes at the next start" 1 kernel "$cachyos"
    rm "$variables/MokDel-$shim"; kernel_signed_by "$cachyos"
done
# All the kernels of CachyOS that are there, for the keys of the firmware alone, and whether Secure
# Boot is on or not: what the personal key of an older Pixodrome signed.
all_cachyos() { expect "every kernel of CachyOS: $1" "$2" cachyos; }
lts=6.18.70-1.cachylts1.fc45.x86_64
for state in 0 1; do
    firmware $state; trust "$mok" fedora-ca other; trust "$db" local
    kernel_signed_by "$cachyos" local; kernel_signed_by "$lts" other local
    kernel_signed_by "$fedora"; kernel_signed_by 7.3.9-1-cachyos-eac
    all_cachyos "both, SecureBoot=$state" 0
    kernel_signed_by "$lts" other
    all_cachyos "only the MOK list has the key of one, SecureBoot=$state" 1
    rm "$PIXODROME_ROOT/boot/vmlinuz-$lts"
    all_cachyos "the only one, SecureBoot=$state" 0
    trust "$db" other
    all_cachyos "this key left the firmware, SecureBoot=$state" 1
    rm "$variables/$db"
    all_cachyos "the firmware has no key, SecureBoot=$state" 1
done
trust "$db" local
if [[ $EUID -ne 0 ]]; then
    chmod 000 "$PIXODROME_ROOT/boot/vmlinuz-$cachyos"
    all_cachyos "unreadable" 126
    kernel_signed_by "$lts"
    all_cachyos "unreadable, and another one is refused" 1
    chmod 644 "$PIXODROME_ROOT/boot/vmlinuz-$cachyos"; rm "$PIXODROME_ROOT/boot/vmlinuz-$lts"
fi
: > "$variables/$db"
all_cachyos "the keys of the firmware cannot be read" 126
trust "$db" local; firmware 0 1
all_cachyos "in Setup Mode, the factory keys erase this key" 1
firmware 1
# The same for the MOK keys alone: the local key, the one before it, or another one.
by_mok_keys() { expect "every kernel of CachyOS, by MOK keys: $1" "$2" cachyos mok; }
kernel_signed_by "$cachyos" local; kernel_signed_by "$lts" other
by_mok_keys "only the firmware has the key of one" 1
trust "$mok" fedora-ca local other
for state in "0" "1" "0 1"; do
    # shellcheck disable=SC2086
    firmware $state; by_mok_keys "each has its own, firmware $state" 0
done
trust "MokDel-$shim" other
by_mok_keys "the next start may remove the key of one" 1
rm "$variables/MokDel-$shim"; mv "$variables/$mok" "$PIXODROME_ROOT/kept"; : > "$variables/$mok"
by_mok_keys "their list cannot be read" 126
mv "$PIXODROME_ROOT/kept" "$variables/$mok"; rm "$PIXODROME_ROOT"/boot/vmlinuz-{"$lts","$cachyos"}
by_mok_keys "there is none" 1
trust "$mok" fedora-ca; firmware 1
all_cachyos "there is none" 1
# The kernels of other programs, one of which may start by default.
others() { expect "the other kernels in Setup Mode: $1" "$2" others; }
firmware 0 1
xanmod=7.4.1-xanmod1.1.fc45.x86_64
rm "$PIXODROME_ROOT/boot/vmlinuz-7.3.9-1-cachyos-eac"
mv "$PIXODROME_ROOT/boot/vmlinuz-in-use" "$PIXODROME_ROOT/kept"
others "none of another program" 0
kernel_signed_by "$cachyos"; kernel_signed_by 0-rescue-0123; kernel_signed_by "$fedora"
others "those of Fedora and of CachyOS are looked at elsewhere" 0
kernel_signed_by "$xanmod"
others "one that nothing signed" 1
kernel_signed_by "$xanmod" local; trust "$db" local
others "one that only a personal key signed" 1
trust "$mok" fedora-ca local
others "one that a MOK key signed" 0
kernel_signed_by 7.3.9-1-cachyos-eac
others "the one of CachyOS for Easy Anti-Cheat" 1
if [[ $EUID -ne 0 ]]; then
    chmod 000 "$PIXODROME_ROOT/boot/vmlinuz-7.3.9-1-cachyos-eac"
    others "one that cannot be read" 126
fi
rm -f "$PIXODROME_ROOT"/boot/vmlinuz-{"$xanmod","$cachyos",0-rescue-0123,7.3.9-1-cachyos-eac}
mv "$PIXODROME_ROOT/kept" "$PIXODROME_ROOT/boot/vmlinuz-in-use"
trust "$mok" fedora-ca; firmware 1
rm "$variables/$db"; kernel_signed_by "$fedora" fedora-signer; firmware 0 1

: > "$variables/$mok"
in_setup_mode "the list of shim cannot be read" 126 kernel "$fedora"
firmware 0; : > "$variables/SetupMode-$vendor"
expect "Secure Boot off, and nothing tells whether it is in Setup Mode" 126 kernel "$fedora"
rm "$variables/SetupMode-$vendor"
expect "the same without this variable" 126 kernel "$fedora"
rm "$variables/SecureBoot-$vendor"
expect "a firmware that does not know Secure Boot" 0 kernel "$fedora"
firmware 1; trust "$mok" fedora-ca; trust "$db" local

# What cannot be read is never a refusal.
kernel_signed_by "$fedora" local; module "$fedora" 620.85.02 other
for name in "$db" "$mok" "SetupMode-$vendor" "SecureBoot-$vendor"; do
    mv "$variables/$name" "$PIXODROME_ROOT/kept"; : > "$variables/$name"
    expect "$name is empty" 126 module "$fedora"
    mv "$PIXODROME_ROOT/kept" "$variables/$name"
done
rm "$variables/$mok"
expect "no list of shim, and nothing says why" 126 module "$fedora"
mkdir "$PIXODROME_ROOT/sys/firmware/efi/mok-variables"
expect "a computer that does not start with shim" 1 module "$fedora"
expect "whose firmware has the key" 0 kernel "$fedora"
rm "$variables"/*
expect "the variables of the firmware are not there" 126 kernel "$fedora"

# A kernel of Fedora that is not installed yet.
no_firmware
expect "no UEFI: a kernel of Fedora can come" 0 fedora
firmware 1; trust "$db" local
trust "$mok" local
expect "without the key of Fedora" 1 fedora
{ printf '\7\0\0\0'; cat "$here/tests/containers/leftovers/fedora-secure-boot-ca.der"; } > "$variables/$mok"
expect "with its real one" 0 fedora
: > "$variables/$mok"
expect "without an answer" 126 fedora

# The local key: only the list of shim counts, whether Secure Boot is on or not.
enrolled() { expect "$1" "$2" enrolled "$keys/local.der"; }
no_firmware
enrolled "no UEFI: no key is enrolled" 1
for state in 0 1; do
    firmware "$state"
    trust "$db" other; trust "$mok" fedora-ca local
    enrolled "Secure Boot $state: the local key is enrolled" 0
    trust "$mok" fedora-ca other
    enrolled "Secure Boot $state: only another key is" 1
done
trust "$db" local
enrolled "a key that only the firmware has" 1
trust "MokNew-$shim" local
enrolled "a key that waits for the MOK screen" 1
rm "$variables/MokNew-$shim"
trust "MokListRT1-$shim" local
enrolled "in the second part of the list" 0
: > "$variables/$db"
enrolled "what the firmware has does not matter" 0
trust "MokDel-$shim" local
enrolled "its deletion is requested" 1
: > "$variables/MokDel-$shim"
enrolled "nothing tells whether it is" 126
rm "$variables/MokDel-$shim"
: > "$variables/MokListRT1-$shim"
enrolled "a part of the list cannot be read" 126
rm "$variables"/MokListRT*
enrolled "no list, and nothing says why" 126
# Without attributes there, and for root only.
mkdir -p "$PIXODROME_ROOT/sys/firmware/efi/mok-variables"
{ head -c 44 /dev/zero; cat "$keys/local.der"; } > "$PIXODROME_ROOT/sys/firmware/efi/mok-variables/MokListRT"
enrolled "root reads the copy that the kernel keeps" 0
if [[ $EUID -ne 0 ]]; then
    chmod 000 "$PIXODROME_ROOT/sys/firmware/efi/mok-variables/MokListRT"
    enrolled "nobody else does" 126
    chmod 600 "$PIXODROME_ROOT/sys/firmware/efi/mok-variables/MokListRT"
fi
expect "no certificate to look for" 126 enrolled "$keys/none.der"
: > "$keys/empty.der"
expect "an empty certificate" 126 enrolled "$keys/empty.der"

# Who signed a file, whatever Secure Boot accepts.
file="$PIXODROME_ROOT/boot/file"
signed() { expect "$1" "$2" signed "$file" "$keys/local.der"; }
no_firmware
signed_by > "$file"; signed "nobody signed it" 1
signed_by other > "$file"; signed "another key signed it" 1
signed_by other local > "$file"; signed "the local key signed it too" 0
truncate -s -10 "$file"; signed "a signature that is not whole" 1
rm "$file"; signed "no file" 126
