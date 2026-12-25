#!/usr/bin/bash
# Tests that the personal key is recognised by its certificate, not by its name. Uses
# real certificates and a fake firmware.
set -eu
here="$(cd "$(dirname "$0")/.." && pwd)"
export PIXODROME_ROOT; PIXODROME_ROOT="$(mktemp -d)"
trap 'rm -rf "$PIXODROME_ROOT"' EXIT
firmware="$PIXODROME_ROOT/sys/firmware/efi/efivars"
database="$firmware/db-d719b2cb-3d3a-4596-a3bc-dad00e67656f"
keys="$PIXODROME_ROOT/var/lib/sbctl/keys/db" public="$PIXODROME_ROOT/var/lib/pixodrome"
mkdir -p "$PIXODROME_ROOT/bin" "$firmware" "$keys" "$public"
# As the real one answers to root until the next start: without the new key.
printf '#!/usr/bin/bash\n' > "$PIXODROME_ROOT/bin/mokutil"
chmod +x "$PIXODROME_ROOT/bin/mokutil"
export PATH="$PIXODROME_ROOT/bin:$PATH"

expect() {
    local code=0
    "$here/system/pixodrome-personal-key" > /dev/null 2>&1 || code=$?
    if [[ $code == "$2" ]]; then echo "ok   $1"; else echo "FAIL $1: expected $2, got $code"; exit 1; fi
}
# As sbctl does: always the same name.
create() { openssl req -new -x509 -newkey rsa:2048 -nodes -subj "/CN=Database Key" -keyout "$1.key" -out "$1.pem" 2> /dev/null; }
# The attributes, then each certificate after its header.
enrol() {
    local name
    printf '\x27\0\0\0' > "$database"
    for name in "$@"; do
        head -c 44 /dev/zero >> "$database"
        openssl x509 -in "$name.pem" -outform DER >> "$database"
    done
}
other="$PIXODROME_ROOT/other" microsoft="$PIXODROME_ROOT/microsoft"
create "$other"; create "$keys/db"
openssl req -new -x509 -newkey rsa:2048 -nodes -subj "/CN=Microsoft" -keyout "$microsoft.key" -out "$microsoft.pem" 2> /dev/null

expect "the variables of the firmware are not there" 126
touch "$firmware/SetupMode-8be4df61-93ca-11d2-aa0d-00e098032b8c"
expect "nothing in the firmware" 1
enrol "$microsoft"
expect "only the key of Microsoft, without a public copy" 1
enrol "$keys/db" "$microsoft"
expect "enrolled by the first version, without a public copy" 0
cp "$keys/db.pem" "$public/personal-key.pem"
expect "enrolled" 0
enrol "$microsoft" "$keys/db"
expect "enrolled after that of Microsoft" 0
enrol "$other" "$microsoft"
expect "the key of another installation, with the same name" 1
enrol "$keys/db"
: > "$public/personal-key.pem"
expect "an empty copy" 1
if [[ $EUID -ne 0 ]]; then
    chmod 000 "$public/personal-key.pem"
    expect "an unreadable copy" 126
    chmod 644 "$public/personal-key.pem"
    cp "$keys/db.pem" "$public/personal-key.pem"
    chmod 000 "$database"
    expect "an unreadable firmware" 126
    chmod 644 "$database"
fi
rm -f "$public/personal-key.pem"
rm "$keys/db.key"
expect "no private key, and no copy" 1
cp "$keys/db.pem" "$public/personal-key.pem"
expect "no private key" 1
