#!/usr/bin/bash
# Tests that the personal key is recognised by its certificate, not by its name. Uses
# real certificates and a fake firmware.
set -eu
here="$(cd "$(dirname "$0")/.." && pwd)"
export PIXODROME_ROOT; PIXODROME_ROOT="$(mktemp -d)"
trap 'rm -rf "$PIXODROME_ROOT"' EXIT
export FAKE_MOKUTIL="$PIXODROME_ROOT/firmware"
keys="$PIXODROME_ROOT/var/lib/sbctl/keys/db" public="$PIXODROME_ROOT/var/lib/pixodrome"
mkdir -p "$PIXODROME_ROOT/bin" "$FAKE_MOKUTIL/db" "$keys" "$public"
cp "$here/tests/fake-mokutil" "$PIXODROME_ROOT/bin/mokutil"
export PATH="$PIXODROME_ROOT/bin:$PATH"

expect() {
    local code=0
    "$here/system/pixodrome-personal-key" > /dev/null 2>&1 || code=$?
    if [[ $code == "$2" ]]; then echo "ok   $1"; else echo "FAIL $1: expected $2, got $code"; exit 1; fi
}
# As sbctl does: always the same name.
create() { openssl req -new -x509 -newkey rsa:2048 -nodes -subj "/CN=Database Key" -keyout "$1.key" -out "$1.pem" 2> /dev/null; }
enrol() { rm -f "$FAKE_MOKUTIL"/db/*; openssl x509 -in "$1.pem" -outform DER -out "$FAKE_MOKUTIL/db/key.der"; }
other="$PIXODROME_ROOT/other"
create "$other"; create "$keys/db"

expect "nothing in the firmware" 1
enrol "$keys/db"
expect "enrolled by the first version, without a public copy" 0
cp "$keys/db.pem" "$public/personal-key.pem"
expect "enrolled" 0
echo 2 > "$FAKE_MOKUTIL/hiccups"
expect "enrolled, but mokutil first answers nothing" 0
rm "$FAKE_MOKUTIL/hiccups"
enrol "$other"
expect "the key of another installation, with the same name" 1
enrol "$keys/db"
: > "$public/personal-key.pem"
expect "an empty copy" 1
if [[ $EUID -ne 0 ]]; then
    chmod 000 "$public/personal-key.pem"
    expect "an unreadable copy" 126
fi
rm -f "$public/personal-key.pem"
rm "$keys/db.key"
expect "no private key, and no copy" 1
cp "$keys/db.pem" "$public/personal-key.pem"
expect "no private key" 1
