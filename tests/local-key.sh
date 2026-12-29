#!/usr/bin/bash
# shellcheck disable=SC2016
# Tests what everyone can read of the local key: the certificate that akmods signs with, never
# its private key, and the former one as long as it is enrolled. Uses real keys and a fake
# list of shim.
set -eu
here="$(cd "$(dirname "$0")/.." && pwd)"
export PIXODROME_ROOT; PIXODROME_ROOT="$(mktemp -d)"
trap 'rm -rf "$PIXODROME_ROOT"' EXIT
akmods="$PIXODROME_ROOT/etc/pki/akmods" firmware="$PIXODROME_ROOT/sys/firmware/efi/efivars"
public="$PIXODROME_ROOT/var/lib/pixodrome"
copy="$public/local-key.der" former="$public/former-local-key.der"
list="$firmware/MokListRT-605dab50-e046-4300-abb6-3dd810dd8b23"
mkdir -p "$akmods"/{certs,private} "$firmware"

expect() { if eval "$2"; then echo "ok   $1"; else echo "FAIL $1"; ls -l "$public" || true; exit 1; fi; }
publish() { "$here/system/pixodrome-local-key" publish > "$PIXODROME_ROOT/said" 2>&1; }
# As kmodgenca does: a new pair, and links to it.
create() {
    openssl req -new -x509 -newkey rsa:2048 -nodes -subj "/CN=$1" -outform DER \
        -keyout "$akmods/private/$1.priv" -out "$akmods/certs/$1.der" 2> /dev/null
    chmod 640 "$akmods/private/$1.priv"
}
use() {
    ln -sf "$1.der" "$akmods/certs/public_key.der"
    ln -sf "$1.priv" "$akmods/private/private_key.priv"
}
# The attributes, then each certificate after its header, in the variable $list by default.
enrol() {
    local name
    printf '\6\0\0\0' > "${variable:-$list}"
    for name in "$@"; do
        head -c 44 /dev/zero >> "${variable:-$list}"
        cat "$akmods/certs/$name.der" >> "${variable:-$list}"
    done
}
is() { cmp -s "$1" "$akmods/certs/$2.der"; }
# In DER as in the file of akmods, or in PEM. A private key contains its own numbers: the
# whole file would not be found if it was written in another way.
has_secret() {
    local file secret text
    secret="$(openssl pkey -in "$akmods/private/private_key.priv" -noout -text | sed -n '/^privateExponent/,/^prime1/p' | grep '^ ' | tr -d ' :\n')"
    [[ ${#secret} -gt 500 ]] || { echo "FAIL the private key cannot be read"; exit 1; }
    for file in "$public"/*; do
        ! grep -q PRIVATE "$file" || return 0
        text="$(od -An -v -t x1 "$file" | tr -d ' \n')"
        [[ $text != *"${secret#00}"* ]] || return 0
    done
    return 1
}

none="$public/no-local-key"
says_none() { [[ -e $none ]]; }
# Even if the user hides the files that they create.
umask 077
expect "akmods has no key: only this is said" 'publish && [[ $(ls "$public") == no-local-key && ! -s $none ]]'
expect "everyone can know it" '[[ $(stat -c %a "$public" "$none" | xargs) == "755 644" ]]'
expect "again: nothing changes" 'publish && [[ $(ls "$public") == no-local-key ]]'
create other; create first; use first
expect "a key is published" 'publish && is "$copy" first'
expect "everyone can read it" '[[ $(stat -c %a "$public" "$copy" | xargs) == "755 644" ]]'
expect "nothing secret is published" '! has_secret'
expect "nothing else is left" '[[ $(ls "$public") == local-key.der ]]'
expect "again: nothing changes, and nothing is said" 'publish && is "$copy" first && [[ ! -s $PIXODROME_ROOT/said ]]'

# This test would see a secret.
openssl pkey -in "$akmods/private/first.priv" -outform DER -out "$public/leak"
expect "a private key in DER is seen" 'has_secret'
cp "$akmods/private/first.priv" "$public/leak"
expect "a private key in PEM is seen" 'has_secret'
rm "$public/leak"
rm "$copy"
openssl pkey -in "$akmods/private/first.priv" -outform DER -out "$akmods/certs/mistake.der"
ln -sf mistake.der "$akmods/certs/public_key.der"
expect "a private key in place of the certificate is refused" '! publish && [[ -z $(ls "$public") ]]'
cat "$akmods/certs/first.der" "$akmods/certs/mistake.der" > "$akmods/certs/both.der"
ln -sf both.der "$akmods/certs/public_key.der"
expect "a private key after the certificate is left out" 'publish; ! has_secret && { [[ ! -e $copy ]] || is "$copy" first; }'
use first; publish

# akmods makes another key.
enrol other first
create second; use second
expect "the new key takes its place" 'publish && is "$copy" second'
expect "the former one, still enrolled, can be named" 'is "$former" first && [[ $(stat -c %a "$former") == 644 ]]'
expect "it is said" 'grep -q "no longer signs with the same key" "$PIXODROME_ROOT/said"'
enrol other first second
expect "both enrolled: the former one stays" 'publish && is "$copy" second && is "$former" first'
enrol other second
expect "the former one left the list" 'publish && is "$copy" second && [[ ! -e $former ]]'
create third; use third; enrol other
expect "a key that was never enrolled is not kept" 'publish && is "$copy" third && [[ ! -e $former ]]'
variable="${list/ListRT/New}" enrol other third; use second
expect "a key that waits for the MOK screen is kept" 'publish && is "$copy" second && is "$former" third'
rm "${list/ListRT/New}"
enrol third; publish; use third
expect "the former key is used again" 'publish && is "$copy" third && [[ ! -e $former ]]'

# The old copy is there, and the new one cannot be written: the disk is full. Renaming needs no
# room. A copy that nobody could compare must not be believed.
publish_on_full_disk() { (set -o pipefail; ulimit -f 0; "$here/system/pixodrome-local-key" publish 2>&1 | cat > /dev/null); }
enrol other first third; publish; use first
expect "full disk: it fails, and the old copy is no longer the local key" '! publish_on_full_disk && [[ ! -e $copy && ! -e $copy.new ]]'
expect "full disk: the old key can still be named" 'is "$former" third'
expect "then there is room again" 'publish && is "$copy" first && is "$former" third'
expect "full disk, same key: its copy stays" 'publish_on_full_disk; is "$copy" first'
for broken in missing empty; do
    use first; publish
    if [[ $broken == missing ]]; then rm "$akmods/certs/public_key.der"; else : > "$akmods/certs/empty.der"; use empty; fi
    publish || true
    expect "$broken key: the old copy is no longer the local key" '[[ ! -e $copy ]] && is "$former" first'
    # Nothing can be said of a certificate that cannot be read.
    expect "$broken key: only a missing key is said to be missing" \
        'if [[ $broken == missing ]]; then says_none; else ! says_none; fi'
done
use first; publish
if [[ $EUID -ne 0 ]]; then
    use second; chmod 555 "$public"
    expect "nothing can change there: it is a failure" '! publish && is "$copy" first'
    chmod 755 "$public"; use first; publish
fi
enrol third; use third; publish

# Where the list is.
enrol other; variable="${list/RT-/RT1-}" enrol third
use first
expect "the second part of a long list" 'publish && is "$former" third'
rm "$firmware"/*; use second
expect "a list that cannot be read: the former key is kept" 'publish && is "$copy" second && is "$former" first'
mkdir -p "$PIXODROME_ROOT/sys/firmware/efi/mok-variables"
variable="$PIXODROME_ROOT/sys/firmware/efi/mok-variables/MokListRT" enrol other
expect "the copy that the kernel keeps for root" 'publish && [[ ! -e $former ]]'

# The personal key is not a MOK key: the local key is then a former one.
enrol second
cp "$akmods/certs/other.der" "$akmods/certs/pixodrome-db.der"
ln -sf pixodrome-db.der "$akmods/certs/public_key.der"
expect "akmods signs with the personal key" 'publish && [[ ! -e $copy ]] && is "$former" second'
rm "$former"
expect "the personal key is never published as the local key" 'publish && [[ $(ls "$public") == no-local-key ]]'
use first
expect "it is no longer said once akmods has a key" 'publish && [[ $(ls "$public") == local-key.der ]]'
rm "$akmods/certs/public_key.der"; publish
expect "it is said again, next to the former key" '[[ -e $none && ! -e $copy ]]'
use first
publish_on_full_disk || true
expect "full disk: it is no longer said either" '[[ ! -e $none ]]'
expect "another argument is refused" '! "$here/system/pixodrome-local-key" 2> /dev/null'
