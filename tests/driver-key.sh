#!/usr/bin/bash
# Tests that a driver built before its key was trusted is recognised, and built again. Uses
# real certificates, with a fake firmware, fake modules and a fake akmods.
set -eu
here="$(cd "$(dirname "$0")/.." && pwd)"
export PIXODROME_ROOT; PIXODROME_ROOT="$(mktemp -d)"
trap 'rm -rf "$PIXODROME_ROOT"' EXIT
export FAKE_MOKUTIL="$PIXODROME_ROOT/firmware"
sbctl="$PIXODROME_ROOT/var/lib/sbctl/keys/db" public="$PIXODROME_ROOT/var/lib/pixodrome"
modules="$PIXODROME_ROOT/lib/modules"
mkdir -p "$PIXODROME_ROOT/bin" "$FAKE_MOKUTIL"/{db,enrolled} "$sbctl" "$public" "$modules"/{1,2,3,4}
cp "$here/tests/fake-mokutil" "$PIXODROME_ROOT/bin/mokutil"
# The number of the key, as the real modinfo shows it: in capitals, twenty bytes a line.
cat > "$PIXODROME_ROOT/bin/modinfo" <<'END'
#!/usr/bin/bash
[[ "$1 $3 $4 $5" == "-k -F sig_key nvidia" ]] || exit 2
module="$PIXODROME_ROOT/lib/modules/$2/nvidia"
[[ -e $module ]] || exit 1
fold -w 2 "$module" | paste -sd : | fold -w 60
END
cat > "$PIXODROME_ROOT/bin/akmods" <<'END'
#!/usr/bin/bash
[[ "$1 $2 $3" == "--force --rebuild --kernels" ]] || exit 2
echo "$4" >> "$PIXODROME_ROOT/rebuilt"
[[ ! -e $PIXODROME_ROOT/cannot-build ]] || exit 1
cp "$PIXODROME_ROOT/new.serial" "$PIXODROME_ROOT/lib/modules/$4/nvidia"
END
chmod +x "$PIXODROME_ROOT"/bin/*
export PATH="$PIXODROME_ROOT/bin:$PATH"

expect() {
    local code=0
    "$here/system/pixodrome-driver-key" "$2" > /dev/null 2>&1 || code=$?
    if [[ $code == "$3" ]]; then echo "ok   $1"; else echo "FAIL $1: expected $3, got $code"; exit 1; fi
}
create() {
    openssl req -new -x509 -newkey rsa:2048 -nodes -subj "/CN=$1" -set_serial "$2" \
        -keyout "$PIXODROME_ROOT/$1.key" -out "$PIXODROME_ROOT/$1.pem" 2> /dev/null
    openssl x509 -in "$PIXODROME_ROOT/$1.pem" -noout -serial | cut -d = -f 2 | tr -d '\n' > "$PIXODROME_ROOT/$1.serial"
}
enrol() { openssl x509 -in "$PIXODROME_ROOT/$1.pem" -outform DER -out "$FAKE_MOKUTIL/$2/$1.der"; }
create old 0x481DE8891E3B0FEE09B7261BD8506C36DE0ECDD9
# Its first bit is one: openssl shows a zero before it.
create new 0xD11C83243AC35ABDC2857F0423DD30B0

touch "$modules"/{1,2,3}/vmlinuz
expect "no driver built here" check 0
cp "$PIXODROME_ROOT/old.serial" "$modules/1/nvidia"
# The kernel 4 was removed.
cp "$PIXODROME_ROOT/old.serial" "$modules/4/nvidia"
expect "a key that nothing trusts" check 1
enrol old enrolled
expect "the key of the MOK list" check 0
rm "$FAKE_MOKUTIL"/enrolled/*
enrol new db
expect "a driver built with an older key" check 1
cp "$PIXODROME_ROOT/new.serial" "$modules/2/nvidia"
expect "a single kernel of two" check 1
touch "$PIXODROME_ROOT/cannot-build"
expect "a build that fails" rebuild 1
rm "$PIXODROME_ROOT/cannot-build" "$PIXODROME_ROOT/rebuilt"
expect "built again" rebuild 0
[[ $(cat "$PIXODROME_ROOT/rebuilt") == 1 ]] || { echo "FAIL only the kernel 1 is to build again"; exit 1; }
expect "the key of the firmware signed it" check 0
: > "$modules/2/nvidia"
expect "no signature" check 1
rm "$FAKE_MOKUTIL"/db/* "$modules/2/nvidia"
expect "a key that left the firmware" check 1
# What an older Pixodrome left of its personal key: nothing enrols it again.
cp "$PIXODROME_ROOT/new.pem" "$public/personal-key.pem"; touch "$sbctl/db.key"
expect "it does not come back" check 1

# In Setup Mode, the factory keys come back, and erase the personal key.
setup_mode="$PIXODROME_ROOT/sys/firmware/efi/efivars/SetupMode-8be4df61-93ca-11d2-aa0d-00e098032b8c"
mkdir -p "${setup_mode%/*}"
enrol new db
printf '\6\0\0\0\1' > "$setup_mode"
expect "Setup Mode: a key that only the firmware has" check 1
rm "$FAKE_MOKUTIL"/db/*; enrol new enrolled
expect "Setup Mode: a key of the MOK list" check 0
rm "$FAKE_MOKUTIL"/enrolled/*; enrol new db
printf '\6\0\0\0\0' > "$setup_mode"
expect "out of Setup Mode" check 0

# From the personal key to the local key: both are accepted, and only the second one is to stay.
local_copy="$public/local-key.der" akmods="$PIXODROME_ROOT/etc/pki/akmods/certs"
mkdir -p "$akmods"
rm -f "$modules"/*/nvidia "$PIXODROME_ROOT/rebuilt"
expect "no copy of the local key: no answer" check-local 126
create own 0xC31C83243AC35ABDC2857F0423DD30B1
openssl x509 -in "$PIXODROME_ROOT/own.pem" -outform DER -out "$local_copy"
cp "$local_copy" "$akmods/public_key.der"
expect "no driver built here, so none to build again" check-local 0
enrol new db; enrol own enrolled
cp "$PIXODROME_ROOT/new.serial" "$modules/1/nvidia"; cp "$PIXODROME_ROOT/own.serial" "$modules/2/nvidia"
expect "the personal key signed a driver, which is accepted" check 0
expect "but not with the local key" check-local 1
cp "$PIXODROME_ROOT/own.serial" "$PIXODROME_ROOT/new.serial"
shim=605dab50-e046-4300-abb6-3dd810dd8b23 variables="$PIXODROME_ROOT/sys/firmware/efi/efivars"
mkdir -p "$variables"
head -c 80 /dev/zero > "$variables/MokListRT-$shim"
expect "the local key is not enrolled: nothing is built" rebuild-local 1
[[ ! -e $PIXODROME_ROOT/rebuilt ]] || { echo "FAIL a driver was built with a key that Secure Boot refuses"; exit 1; }
cat "$local_copy" >> "$variables/MokListRT-$shim"
expect "built again with the local key" rebuild-local 0
[[ $(cat "$PIXODROME_ROOT/rebuilt") == 1 ]] || { echo "FAIL only the kernel 1 is to build again"; exit 1; }
expect "the local key signed it" check-local 0
