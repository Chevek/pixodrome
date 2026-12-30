#!/usr/bin/bash
# shellcheck disable=SC2016,SC2034
# Tests which kernels are signed, with which key, and that nothing can leave a damaged one in
# /boot. Real certificates and a fake firmware, in a fake root; fake signing tools, that do what
# the real ones were seen to do (case local_signing of tests/containers/leftovers.sh).
set -eu
here="$(cd "$(dirname "$0")/.." && pwd)"
export PIXODROME_ROOT; PIXODROME_ROOT="$(mktemp -d)"
trap 'rm -rf "${PIXODROME_ROOT:?}"' EXIT
# shellcheck source=tests/fake-firmware
. "$here/tests/fake-firmware"
boot="$PIXODROME_ROOT/boot" akmods="$PIXODROME_ROOT/etc/pki/akmods" public="$PIXODROME_ROOT/var/lib/pixodrome"
sbctl="$PIXODROME_ROOT/var/lib/sbctl/keys/db" hooks="$PIXODROME_ROOT/etc/kernel/install.d"
said="$PIXODROME_ROOT/said" hook="$here/system/96-pixodrome-sign.install"
fedora=7.3.9-300.fc45.x86_64 lto=7.4.0-1.cachyos1.lto.fc45.x86_64 lts=6.18.70-1.cachylts1.fc45.x86_64 eac=7.3.9-1-cachyos-eac
mkdir -p "$boot" "$PIXODROME_ROOT/bin" "$akmods"/{certs,private}
export PATH="$PIXODROME_ROOT/bin:$PATH" here
fake() { { echo '#!/usr/bin/bash'; echo '. "$here/tests/fake-firmware"'; cat; } > "$PIXODROME_ROOT/bin/$1"; chmod +x "$PIXODROME_ROOT/bin/$1"; }
# --cert CERTIFICATE FILE. The real one crashes on a file that is not whole.
fake sbverify <<'END'
wanted="$(openssl x509 -in "$2" -outform DER | od -An -v -t x1 | tr -d ' \n')"
[[ $(od -An -v -t x1 "$3" | tr -d ' \n') == *"$wanted"* ]]
END
# --key KEY --cert CERTIFICATE --output NEW FILE. The other signatures stay.
fake sbsign <<'END'
[[ ! -e $PIXODROME_ROOT/killed ]] || { head -c 100 "$7" > "$6"; kill -9 0; }
certificate="$(openssl x509 -in "$4")"
[[ $(openssl x509 -noout -pubkey <<< "$certificate") == "$(openssl pkey -in "$2" -pubout 2> /dev/null)" ]] ||
    { echo "error in key/certificate chain" >&2; exit 1; }
names=()
for file in "$keys"/*.der; do
    name="$(basename "$file" .der)"
    if sbverify --cert <(openssl x509 -inform DER -in "$file") "$7" ||
        [[ $(openssl x509 -inform DER -in "$file") == "$certificate" ]]; then names+=("$name"); fi
done
echo "Signing Unsigned original image"
# What is damaged stays so.
if [[ $(stat -c %s "$7") -lt 512 ]]; then cat "$7" "$keys/local.der" > "$6"; else signed_by "${names[@]}" > "$6"; fi
# It does not tell that the disk is full.
[[ ! -e $PIXODROME_ROOT/full ]] || truncate -s 700 "$6"
END
fake dnf <<< 'echo "dnf $*" >> "$PIXODROME_ROOT/dnf"'

expect() { if eval "$2"; then echo "ok   $1"; else echo "FAIL $1"; ls -la "$boot"; cat "$said"; exit 1; fi; }
# As kernel-install runs it: a failure would stop the plugins that come next, among them the one
# that chooses the default kernel.
add() { "$hook" add "$1" "$boot/entry" "/lib/modules/$1/vmlinuz" > "$said" 2>&1 || { echo "FAIL the hook fails for $1"; exit 1; }; }
refresh() { "$hook" refresh > "$said" 2>&1; }
kernel() { signed_by "${@:2}" > "$boot/vmlinuz-$1"; }
is() { signed_by "${@:2}" | cmp -s - "$boot/vmlinuz-$1"; }
is_alone() { [[ $(ls -A "$boot") == $(ls "$boot") ]]; }
says() { grep -qF -- "$1" "$said"; }
# As kmodgenca does: links to the last pair.
use() {
    install -m 640 "$keys/$1.der" "$akmods/certs/$1.der"; ln -sf "$akmods/certs/$1.der" "$akmods/certs/public_key.der"
    install -m 640 "$keys/$1.key" "$akmods/private/$1.priv"; ln -sf "$akmods/private/$1.priv" "$akmods/private/private_key.priv"
}
create_key fedora; create_key local; create_key new; create_key personal; create_key cachyos
# Even if the user hides the files that they create.
umask 077

# The local key, enrolled. Secure Boot is off: it may be turned on without Pixodrome.
firmware 0; trust "$mok" fedora local; use local
kernel "$lto"; chmod 755 "$boot/vmlinuz-$lto"
add "$lto"
expect "the local key signs a CachyOS kernel, even with Secure Boot off" 'is "$lto" local && says "$lto is signed with the local key"'
expect "everyone can still read it" '[[ $(stat -c %a "$boot/vmlinuz-$lto") == 755 ]]'
expect "nothing else is left in /boot" is_alone
inode="$(stat -c %i "$boot/vmlinuz-$lto")"
add "$lto"
expect "it is not signed twice" 'is "$lto" local && [[ $(stat -c %i "$boot/vmlinuz-$lto") == "$inode" && ! -s $said ]]'
firmware 1
kernel "$lts"; add "$lts"
expect "the LTS kernel, which has another name, is signed too" 'is "$lts" local'
kernel "$fedora" fedora; kernel "$eac" cachyos
add "$fedora"; add "$eac"
expect "the kernel of Fedora keeps its only signature" 'is "$fedora" fedora'
expect "so does the one of CachyOS for Easy Anti-Cheat" 'is "$eac" cachyos'
add 7.4.1-1.cachyos1.fc45.x86_64
expect "a kernel that is not in /boot" '[[ ! -s $said ]]'
"$hook" remove "$lto" > "$said" 2>&1
expect "nothing is signed when a kernel leaves" 'is "$lto" local && [[ ! -s $said ]]'

# Anyone may lock what they can read: nobody but root can hold a signature back.
kernel "$lto"
exec {held}< "$boot"; flock "$held"
if ! timeout 20 "$hook" add "$lto" > "$said" 2>&1; then echo "FAIL a lock on /boot holds the signature back"; exit 1; fi
expect "a lock that everyone can put on /boot changes nothing" 'is "$lto" local && is_alone'
exec {held}<&-
expect "the one of the signature is for root alone" '[[ $(stat -c %a "$PIXODROME_ROOT/run/pixodrome-signing.lock") == 600 ]]'

# /boot is full, or the computer stops in the middle.
kernel "$lto"; touch "$PIXODROME_ROOT/full"
add "$lto"
expect "full /boot: the kernel stays as it came" 'is "$lto" && is_alone'
expect "full /boot: it is said" 'says "$lto is not signed with the local key" && says "no room"'
expect "full /boot: on request, it is a failure" '! refresh && is "$lto" && is "$lts" local'
rm "$PIXODROME_ROOT/full"; touch "$PIXODROME_ROOT/killed"
{ setsid --wait "$hook" add "$lto" || true; } > "$said" 2>&1
expect "stopped in the middle: the kernel stays as it came" 'is "$lto" && ! is_alone'
expect "what is left is not taken for a kernel" '[[ $(ls "$boot"/vmlinuz-* | wc -l) == 4 ]]'
rm "$PIXODROME_ROOT/killed"
add "$fedora"
expect "the next kernel, even of Fedora, takes away what was left" 'is_alone && is "$lto"'
add "$lto"
expect "then it is signed" 'is "$lto" local && is_alone'
# Fedora copied it to a /boot that was full. To sign it would hide this: its signature is good.
package="$PIXODROME_ROOT/lib/modules/$lto"
mkdir -p "$package"; signed_by > "$package/vmlinuz"
head -c 300 "$package/vmlinuz" > "$boot/vmlinuz-$lto"
add "$lto"
expect "the kernel of the package is signed, not its incomplete copy" 'is "$lto" local'
rm "$package/vmlinuz"
signed_by | head -c 300 > "$boot/vmlinuz-$lto"
add "$lto"
expect "an incomplete kernel, and no other" 'cmp -s "$boot/vmlinuz-$lto" <(signed_by | head -c 300) && is_alone && says "is not signed"'

# The key is not the one that is enrolled, or there is none.
refused() { kernel "$lto"; add "$lto"; expect "$1" 'is "$lto" && is_alone && says "$lto is not signed with the local key: '"$2"'"'; }
use new
refused "akmods made another key" "this key is not enrolled"
expect "on request, it is a failure" '! refresh && is "$lto"'
trust "MokNew-$shim" new
refused "this one only waits for the MOK screen" "this key is not enrolled"
trust "$db" new
refused "this one is only in the firmware" "this key is not enrolled"
rm "$variables/$db" "$variables/MokNew-$shim"
use local
trust "MokDel-$shim" local
refused "the next start may forget it" "the next start may remove this key"
rm "$variables/MokDel-$shim"
mv "$variables/$mok" "$PIXODROME_ROOT/kept"
refused "nothing tells what is enrolled" "the list of the MOK keys cannot be read"
mv "$PIXODROME_ROOT/kept" "$variables/$mok"
rm "$akmods/private/private_key.priv"
refused "the secret part is gone" "its secret part cannot be read"
use local; echo damaged > "$akmods/private/local.priv"
refused "the secret part is damaged" "error in key"
# As on a /boot in FAT, which has no such attributes.
fake cp <<< '/usr/bin/cp "$@"; echo "cp: setting attributes: Operation not supported" >&2'
refused "a warning does not hide why" "error in key"
rm "$PIXODROME_ROOT/bin/cp"
use new; ln -sf "$akmods/certs/local.der" "$akmods/certs/public_key.der"
refused "the secret part is that of another key" "error in key"
use local; echo damaged > "$akmods/certs/local.der"
refused "the certificate is damaged" "its certificate cannot be read"
rm "$akmods/certs/public_key.der"
refused "akmods has no key" "akmods has none"
use local
mv "$PIXODROME_ROOT/bin/sbsign" "$PIXODROME_ROOT/kept"
if ! command -v sbsign > /dev/null; then refused "the tool that signs is gone" "sbsign is missing"; fi
mv "$PIXODROME_ROOT/kept" "$PIXODROME_ROOT/bin/sbsign"
expect "on request, all those that are there" 'kernel "$lto"; kernel "$lts"; refresh && is "$lto" local && is "$lts" local && is "$fedora" fedora && is "$eac" cachyos'

# What signs the next kernels, even without Pixodrome.
"$hook" install > "$said" 2>&1
expect "it is installed with what it needs" 'grep -q "install -y .*sbsigntools" "$PIXODROME_ROOT/dnf" && [[ $(stat -c %a "$hooks"/* | xargs) == "755 755" ]]'
rm "$boot/vmlinuz-$lts"; kernel "$lto"; "$hooks/96-pixodrome-sign.install" add "$lto" > "$said" 2>&1
expect "it signs from there" 'is "$lto" local'
rm "$hooks"/* "$PIXODROME_ROOT/dnf"; trust "$mok" fedora
expect "without an enrolled key, nothing is installed" '"$hook" install && [[ -z $(ls "$hooks") && ! -e $PIXODROME_ROOT/dnf ]]'
trust "$mok" fedora local

# The personal key, that an older Pixodrome put in the firmware, signs nothing any more.
mkdir -p "$sbctl"
openssl x509 -inform DER -in "$keys/personal.der" -out "$sbctl/db.pem"
install -m 400 "$keys/personal.key" "$sbctl/db.key"; trust "$db" personal
kernel "$lto"; add "$lto"
expect "a new kernel only has the signature of the local key" 'is "$lto" local'
kernel "$lto" personal; add "$lto"
expect "a kernel that the personal key signed keeps this signature" 'is "$lto" local personal'
trust "$mok" fedora
refused "the local key is not enrolled" "this key is not enrolled"
kernel "$lto" personal; add "$lto"
expect "what the personal key signed stays as it is" 'is "$lto" personal && is_alone'
cp "$keys/personal.der" "$akmods/certs/pixodrome-db.der"; ln -sf pixodrome-db.der "$akmods/certs/public_key.der"
trust "$mok" fedora personal
refused "akmods signs with the personal key: it is not the local one" "akmods has none of its own"
expect "nothing is published" '[[ ! -e $public ]]'

expect "no secret leaves its place" '[[ $(stat -c %a "$sbctl/db.key" "$akmods/private/local.priv" | xargs) == "400 640" ]] && ! grep -rl "PRIVATE KEY" "$boot"'
