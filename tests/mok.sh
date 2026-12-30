#!/usr/bin/bash
# shellcheck disable=SC2016
# Tests what Pixodrome asks the MOK screen for: the commands and the checks of the
# catalogue about its keys, with the real pixodrome-mok, a fake mokutil and a fake
# root. Nothing reaches the firmware of this machine.
set -eu
here="$(cd "$(dirname "$0")/.." && pwd)"
root="$(mktemp -d)"
trap 'rm -rf "${root:?}"' EXIT
export PIXODROME_ROOT="$root" PIXODROME_SHARE="$root/share"
variables="$root/sys/firmware/efi/efivars"
mkdir -p "$root"/{bin,etc/pki/akmods/{certs,private},share/keys} "$variables"
# Only the fake tools and these few real ones can be found.
for tool in bash cat chmod cmp cut fold grep install ln ls mv od openssl paste readlink rm sed sha1sum touch tr; do ln -s "/usr/bin/$tool" "$root/bin/$tool"; done
ln -s "$here"/system/pixodrome-{mok,akmods-key,local-key,local-key-removal,signatures} "$root/bin/"
real_mokutil() { ln -sf "$here/tests/fake-mokutil" "$root/bin/mokutil"; }
real_mokutil
# mv replaces a link, where a redirection would write in the real file.
fake() {
    printf '#!/usr/bin/bash\n%s\n' "$2" > "$root/new"
    chmod +x "$root/new"
    mv -f "$root/new" "$root/bin/$1"
}
fake kmodgenca 'exit 1'
fake pixodrome-nouveau 'exit 0'
fake pixodrome-nvidia-signed 'exit 0'
# Whether the kernel of Fedora is the default one, and what installed the NVIDIA driver.
starts_fedora() { fake pixodrome-default-kernel "[[ \"\$*\" == 'fedora is-default' ]] && exit $1"; }
driver_is() { fake pixodrome-driver-module "[[ \$1 == origin ]] && echo '$1'"; }
starts_fedora 0
driver_is signed
fake rpm 'exit 1'
# It swallows the input, if the commands have not read it yet.
fake dnf 'cat > /dev/null'

akmods="$root/etc/pki/akmods/certs/public_key.der"
ublue="$root/share/keys/ublue-secure-boot.der"
other="$root/other.der"
cp "$here/system/keys/ublue-secure-boot.der" "$ublue"
openssl req -x509 -newkey rsa:2048 -nodes -subj /CN=test -days 1 -keyout "$root/etc/pki/akmods/private/private_key.priv" -outform DER -out "$akmods" 2> /dev/null
echo other > "$other"

ok() { echo "ok   $1"; }
fail() { echo "FAIL $1"; cat "$root/log" 2> /dev/null || true; exit 1; }
expect() { if eval "$2"; then ok "$1"; else fail "$1"; fi; }

# A script of a modification, for the fake root.
field() {
    python3 -I -c '
import sys, tomllib
catalogue = tomllib.load(open(sys.argv[1], "rb"))
print(next(e[sys.argv[3]] for e in catalogue["modification"] if e["id"] == sys.argv[2]))
' "$here/modifications.toml" "$1" "$2" |
        sed "s|/etc/|$root/etc/|g; s|/var/lib/|$root/var/lib/|g; s|/usr/libexec/pixodrome/||g; s|/usr/share/pixodrome/|$root/share/|g"
}
# The lists of shim, for what does not ask mokutil: the keys that the fake one enrolled, and those
# that it is asked to remove.
shim=605dab50-e046-4300-abb6-3dd810dd8b23
show_lists() {
    local deleted
    { head -c 80 /dev/zero; cat "$FAKE_MOKUTIL"/enrolled/* 2> /dev/null || true; } > "$variables/MokListRT-$shim"
    mapfile -t deleted < <(noted requests | sed -n 's/^--delete //p')
    [[ ${#deleted[@]} -eq 0 ]] || { head -c 80 /dev/zero; cat "${deleted[@]}"; } > "$variables/MokDel-$shim"
}
hide_lists() { rm -f "$variables"/Mok{ListRT,Del}-"$shim"; }
# The exit code of a check, with the real tools too.
answer() {
    local code=0
    [[ $1 != secure-boot-mok ]] || show_lists
    PATH="$root/bin:/usr/bin" /usr/bin/bash -c "$(field "$1" "$2")" > /dev/null 2>&1 || code=$?
    [[ $1 != secure-boot-mok ]] || hide_lists
    echo "$code"
}

# A new firmware, that trusts these keys, and where nothing waits.
firmwares=0
enrolled() {
    export FAKE_MOKUTIL="$root/firmware-$((firmwares += 1))"
    mkdir -p "$FAKE_MOKUTIL/enrolled"
    [[ $# -eq 0 ]] || cp "$@" "$FAKE_MOKUTIL/enrolled/"
}
broken() { echo "$1" > "$FAKE_MOKUTIL/broken"; }
# What the file of the fake mokutil says, if there is one.
noted() { cat "$FAKE_MOKUTIL/$1" 2> /dev/null || true; }

# Drawn, as other programs of this machine may show the text of this file.
new_code() { code="$(LC_ALL=C tr -dc bcdefghjklnoprstuvx < /dev/urandom | head -c 12 || true)"; }
new_code
# As the root helper: the code is on the input, one line.
run() {
    local code_of_run=0
    [[ $1 != secure-boot-mok ]] || show_lists
    PATH="$root/bin" /usr/bin/bash -e -c "$(field "$1" commands)" <<< "$code" > "$root/log" 2>&1 || code_of_run=$?
    [[ $1 != secure-boot-mok ]] || hide_lists
    return "$code_of_run"
}
requested() { noted requests | sed "s|$root.*/||" | xargs; }
is_silent() { ! grep -q "$code" "$root/log" || fail "$1: the code is written"; }
# The commands succeed, and these requests wait, with this code and no other.
expect_requests() {
    run "$2" || fail "$2, $1: the commands fail"
    [[ $(requested) == "$3" ]] || fail "$2, $1: expected $3, got $(requested)"
    [[ -z $3 || $(sort -u <(noted import-code) <(noted delete-code)) == "$code" ]] || fail "$2, $1: another code"
    is_silent "$2, $1"
    # The user has nothing to answer.
    ! grep -q "input password" "$root/log" || fail "$2, $1: the questions of mokutil are shown"
    [[ -z $(noted leaks) ]] || fail "$2, $1: the code is in $(noted leaks)"
    ok "$2, $1: ${3:-nothing requested}"
}
expect_failure() {
    if run "$2"; then fail "$2, $1: the commands succeed"; fi
    [[ $(requested) == "$3" ]] || fail "$2, $1: expected $3, got $(requested)"
    is_silent "$2, $1"
    ok "$2, $1: failed, ${3:-nothing requested}"
}

# This test would see a code in the arguments or in the environment.
enrolled
printf '%s\n%s\n' "$code" "$code" | PATH="$root/bin" bash -c 'mokutil --import "$2"; :' bash "$code" "$ublue" > /dev/null
expect "a code in an argument is seen" 'noted leaks | grep -q cmdline'
enrolled
printf '%s\n%s\n' "$code" "$code" | SHOWN="$code" PATH="$root/bin" mokutil --import "$ublue" > /dev/null
expect "a code in the environment is seen" 'noted leaks | grep -q environ'

for id in secure-boot-mok universal-blue-key nvidia-signed nvidia-signed-580xx; do
    key="$ublue"
    [[ $id != secure-boot-mok ]] || key="$akmods"
    import="--import ${key##*/}"
    enrolled "$other"
    expect "$id: a code is needed for a missing key" '[[ $(answer $id mok_request) == 0 ]]'
    expect_requests "key not enrolled" $id "$import"
    expect "the menu waits without a countdown" '[[ $(noted timeout) == -1 ]]'
    # The code of this request may be lost.
    expect "$id: a code is needed for a key that waits" '[[ $(answer $id mok_request) == 0 ]]'
    new_code
    expect_requests "requested before, with another code" $id "$import"
    enrolled "$other"
    broken --timeout
    expect_requests "countdown that stays" $id "$import"
    enrolled "$other"
    broken --import
    expect_failure "request refused" $id ""
    enrolled "$other"
    code=""
    if run $id || [[ -n $(requested) ]]; then fail "$id: a request without a code"; fi
    new_code
    expect "$id: no code, no request" 'grep -q "no code was given" "$root/log"'
    enrolled "$key"
    expect "$id: no code is needed for an enrolled key" '[[ $(answer $id mok_request) == 1 ]]'
    expect_requests "key already enrolled" $id ""
    # It would be gone after the restart, and the driver could not load.
    printf '%s\n' "--import $other" "--delete $key" > "$FAKE_MOKUTIL/requests"
    [[ $id == nvidia-* ]] || expect "$id: a key that waits to be deleted is to do" '[[ $(answer $id check) == 1 ]]'
    expect "$id: no code is needed to cancel a deletion" '[[ $(answer $id mok_request) == 1 ]]'
    run $id < /dev/null || fail "$id: the deletion cannot be cancelled"
    expect "$id: its deletion is cancelled, and nothing else" '[[ $(requested) == "--import other.der" ]]'
    expect "$id: it is said" 'grep -q "The deletion of $key is cancelled" "$root/log"'
    [[ $id == nvidia-* ]] || expect "$id: then it is done" '[[ $(answer $id check) == 0 ]]'
done

# What everyone can know once the certificate is there. Root needs no copy.
copy="$root/var/lib/pixodrome/local-key.der"
known() { [[ $(answer secure-boot-mok check_without_root) == "$1" ]]; }
expect "the request leaves the certificate for everyone" 'cmp "$copy" "$akmods"'
enrolled "$other"
expect "its key is not enrolled" 'known 1'
enrolled "$other" "$akmods"
expect "its key is enrolled" 'known 0'
echo "--delete $copy" > "$FAKE_MOKUTIL/requests"
expect "its key waits to be deleted" 'known 1'
rm "$copy"

# The firmware itself has the key of akmods, and shim does not: it is still to enrol, for the CachyOS
# kernel, but mokutil refuses this certificate. Another one of the same key takes its place, with
# the name and the number that the drivers built before and after carry.
in_db() { mkdir -p "$FAKE_MOKUTIL/db"; cp "$@" "$FAKE_MOKUTIL/db/"; }
cp "$akmods" "$root/first.der"
about() { openssl x509 -inform DER -in "$1" -noout -serial -subject -issuer -pubkey; }
enrolled "$other"
in_db "$root/first.der"
expect "a key that only the firmware has is to do" '[[ $(answer secure-boot-mok check) == 1 ]]'
expect "a code is needed for it" '[[ $(answer secure-boot-mok mok_request) == 0 ]]'
expect_requests "key that only the firmware has" secure-boot-mok "--import public_key.der"
expect "it is another certificate of the same key" '! cmp -s "$akmods" "$root/first.der" && [[ $(about "$akmods") == "$(about "$root/first.der")" ]]'
expect "everyone knows the new one" 'cmp "$copy" "$akmods"'
# shellcheck disable=SC2034  # read by eval
renewed="$(sha1sum < "$akmods")"
new_code
expect_requests "asked again" secure-boot-mok "--import public_key.der"
expect "the certificate is not made again" '[[ $(sha1sum < "$akmods") == "$renewed" ]]'
cp "$akmods" "$FAKE_MOKUTIL/enrolled/"
rm "$FAKE_MOKUTIL/requests"
expect "once it is enrolled, it is done" '[[ $(answer secure-boot-mok check) == 0 ]]'
# In both places: mokutil only names the first one.
enrolled "$akmods" "$other"
in_db "$akmods"
expect "a key in both places is done" '[[ $(answer secure-boot-mok check) == 0 && $(answer secure-boot-mok mok_request) == 1 ]]'
expect_requests "key in both places" secure-boot-mok ""
expect "its certificate stays" '[[ $(sha1sum < "$akmods") == "$renewed" ]]'
mv -f "$root/first.der" "$akmods"
rm "$root/etc/pki/akmods/certs/pixodrome-mok.der" "$copy"
enrolled "$other" "$akmods"
expect "no copy: only root can answer" 'known 126 && [[ $(answer secure-boot-mok check) == 0 ]]'

# The firmware had no room for the list of shim: mokutil then sees no key, and says "not
# enrolled". This is no answer, as for pixodrome-signatures.
if [[ $EUID -ne 0 ]]; then
    enrolled
    kept_list="$root/sys/firmware/efi/mok-variables/MokListRT"
    mkdir "${kept_list%/*}"
    install -m 000 /dev/null "$kept_list"
    expect "check, a list that only root can read" '[[ $(answer universal-blue-key check) == 126 ]]'
    : > "$variables/MokListRT-605dab50-e046-4300-abb6-3dd810dd8b23"
    expect "check, a list that everyone can read" '[[ $(answer universal-blue-key check) == 1 ]]'
    rm -rf "${kept_list%/*}" "$variables"/MokListRT-*
fi

# mokutil can succeed without recording anything.
enrolled
fake mokutil '[[ $1 != --test-key ]] || echo "$2 is not enrolled"; [[ $1 != --import ]] || cat > /dev/null'
expect_failure "request that is not recorded" universal-blue-key ""
expect "it says so" 'grep -q "is not recorded" "$root/log"'
real_mokutil

# The requests of others go too, and the user knows it. Those of Pixodrome do not count.
# shellcheck disable=SC2034  # read by eval
message="Another request was waiting"
enrolled "$akmods"
run universal-blue-key
expect "nothing waited: nothing to say" '! grep -q "$message" "$root/log"'
run universal-blue-key
expect "its own request waited: nothing to say" '! grep -q "$message" "$root/log"'
echo "--import $other" >> "$FAKE_MOKUTIL/requests"
expect_requests "with the request of another program" universal-blue-key "--import ublue-secure-boot.der"
expect "it is said" 'grep -q "$message" "$root/log"'
enrolled "$akmods" "$other"
echo "--delete $other" > "$FAKE_MOKUTIL/requests"
expect_requests "with a deletion asked by another program" universal-blue-key "--import ublue-secure-boot.der"
expect "it is said too" 'grep -q "$message" "$root/log"'
enrolled "$ublue"
echo "--import $other" > "$FAKE_MOKUTIL/requests"
run universal-blue-key
expect "nothing to ask for: the request of another program stays" '[[ $(requested) == "--import other.der" ]]'

# An unknown key that cannot be removed: no useless request for the new one.
enrolled "$other"
fake pixodrome-nvidia-signed '[[ $1 != check-mok ]]'
expect_failure "unknown key that has to stay" universal-blue-key ""
fake pixodrome-nvidia-signed 'exit 0'

# The checks: only the text of mokutil counts. A request that waits is still to do,
# or nothing could replace a code that is lost.
answers() {
    local found
    fake mokutil "[[ \$1 == --test-key ]] || exit 0; $2"
    found="$(answer universal-blue-key "$1")"
    [[ $found == "$3" ]] || fail "$1, $2: expected $3, got $found"
    ok "$1, $2"
}
answers check 'echo "$2 is already enrolled"; exit 1' 0
answers check 'echo "$2 is already in db"; exit 1' 0
answers check 'echo "$2 is already in the enrollment request"; exit 1' 1
answers check 'echo "$2 is not enrolled"' 1
answers mok_request 'echo "$2 is already in db"; exit 1' 1
for text in 'echo "$2 is blocked in dbx"; exit 1' 'echo "EFI variables are not supported on this system" >&2; exit 1' 'exit 0'; do
    answers check "$text" 126
done

fake mokutil '[[ $1 == --test-key ]] || exit 1; echo "$2 is already enrolled"; exit 1'
expect "check, deletions that cannot be read" '[[ $(answer universal-blue-key check) == 126 ]]'

# To the user, mokutil does not show a deletion that waits, and does not say so.
if [[ $EUID -ne 0 ]]; then
    deletions="$variables/MokDel-605dab50-e046-4300-abb6-3dd810dd8b23"
    fake mokutil '[[ $1 == --test-key ]] || exit 0; echo "$2 is already enrolled"; exit 1'
    install -m 000 /dev/null "$deletions"
    expect "check, deletions that only root can read" '[[ $(answer universal-blue-key check) == 126 ]]'
    chmod 644 "$deletions"
    expect "check, deletions that everyone can read" '[[ $(answer universal-blue-key check) == 0 ]]'
    rm "$deletions"
fi

# What only waits for the restart.
pending() {
    local found
    found="$(answer "$2" check_pending)"
    [[ $found == "$3" ]] || fail "$2, $1: expected $3, got $found"
    ok "$2, $1"
}
for id in secure-boot-mok universal-blue-key; do
    fake mokutil 'echo "$2 is already in the enrollment request"; exit 1'
    pending "request recorded" $id 0
    fake mokutil 'echo "$2 is already enrolled"; exit 1'
    pending "enrolled, nothing requested" $id 1
    fake mokutil 'echo "$2 is not enrolled"'
    pending "request not recorded" $id 1
done
fingerprint="$(openssl x509 -inform DER -in "$akmods" -noout -fingerprint -sha1 | sed 's/.*=//; s/.*/\L&/')"
# The answer about the new key, then the deletions requested. That of akmods is enrolled.
removal_pending() {
    fake mokutil "case \$1\$2 in --test-key$akmods) echo \"\$2 is already enrolled\"; exit 1 ;; --test-key*) echo \"\$2 $2\" ;; --list-delete) printf '%s\n' '[key 1]' 'SHA1 Fingerprint: $3' ;; esac"
    pending "$1" akmods-key-removal "$4"
}
removal_pending "both requests recorded" "is already in the enrollment request" "$fingerprint" 0
removal_pending "new key enrolled, deletion recorded" "is already enrolled" "$fingerprint" 0
removal_pending "new key missing" "is not enrolled" "$fingerprint" 1
removal_pending "another deletion" "is already enrolled" "2b:b0:10:e2" 1
mv "$akmods" "$root/kept"
: > "$akmods"
removal_pending "unreadable key" "is already enrolled" "$fingerprint" 126
mv -f "$root/kept" "$akmods"
real_mokutil

# The removal of the key of akmods, and of no other one.
removal="akmods-key-removal"
new="--import ublue-secure-boot.der" old="--delete public_key.der"
for status in 0 10 11 12; do
    fake pixodrome-nvidia-signed "exit $status"
    enrolled "$akmods"
    expect_requests "signed driver whose check returns $status" $removal "$new $old"
done
fake pixodrome-nvidia-signed 'exit 0'
expect "a code is needed" '[[ $(answer $removal mok_request) == 0 ]]'
expect "both requests are seen to wait" '[[ $(answer $removal check_pending) == 0 ]]'
# In one application, after the key that the driver needs: the same code for both.
enrolled "$akmods"
run universal-blue-key
expect_requests "after the request for the new key" $removal "$new $old"
# In a later one, whose code is new.
new_code
expect_requests "requested before, with another code" $removal "$new $old"
enrolled "$akmods" "$ublue"
expect_requests "key of Universal Blue already enrolled" $removal "$old"
enrolled "$other"
expect_failure "another unknown key" $removal ""
expect "it says why" 'grep -q "is not enrolled: the unknown key is another one" "$root/log"'
expect "no code is needed" '[[ $(answer $removal mok_request) == 1 ]]'
enrolled "$akmods"
broken --timeout
expect_requests "countdown that stays" $removal "$new $old"
enrolled "$akmods"
broken --import
expect_failure "new key refused" $removal ""
enrolled "$akmods"
broken --delete
expect_failure "deletion refused" $removal "$new"
for status in 1 126 127; do
    fake pixodrome-nvidia-signed "exit $status"
    enrolled "$akmods"
    expect_failure "check of the signed driver returns $status" $removal ""
done

# Without the signed driver, its key is of no use: one request.
for status in 1 0; do
    fake pixodrome-nvidia-signed "exit $status"
    driver_is ""
    enrolled "$akmods"
    expect_requests "no NVIDIA driver" $removal "$old"
    expect "the only request is seen to wait" '[[ $(answer $removal check_pending) == 0 ]]'
done
# What the key signed would no longer start, or no longer display.
driver_is built
enrolled "$akmods"
expect_failure "driver built on this computer" $removal ""
expect "it says why" 'grep -q "driver built on this computer" "$root/log"'
fake pixodrome-driver-module 'exit 126'
enrolled "$akmods"
expect_failure "unknown driver" $removal ""
driver_is ""
for status in 1 126; do
    starts_fedora $status
    enrolled "$akmods"
    expect_failure "kernel of Fedora by default: $status" $removal ""
    expect "it says what to do" 'grep -q "pixodrome-default-kernel fedora refresh" "$root/log"'
done
starts_fedora 0

# akmods has made another key since: only the one that is enrolled goes, and never an unknown one.
former="$root/var/lib/pixodrome/former-local-key.der"
gone="--delete former-local-key.der"
cp "$akmods" "$former"
openssl req -x509 -newkey rsa:2048 -nodes -subj /CN=new -days 1 -keyout "$root/new.priv" -outform DER -out "$root/new.der" 2> /dev/null
cp "$akmods" "$root/kept"
mv "$root/new.der" "$akmods"
enrolled "$former" "$other"
expect "former key: a code is needed" '[[ $(answer $removal mok_request) == 0 ]]'
expect_requests "only the former key is enrolled" $removal "$gone"
expect "former key: its request is seen to wait" '[[ $(answer $removal check_pending) == 0 ]]'
enrolled "$former" "$akmods" "$other"
expect_requests "both keys are enrolled" $removal "$old $gone"
expect "both requests are seen to wait" '[[ $(answer $removal check_pending) == 0 ]]'
# mokutil names "db" first, and does not say that the list of shim has the key too.
enrolled "$akmods" "$former" "$other"
in_db "$akmods" "$former"
expect "keys that the firmware has too: a code is needed" '[[ $(answer $removal mok_request) == 0 ]]'
expect_requests "keys that the firmware has too" $removal "$old $gone"
expect "their requests are seen to wait" '[[ $(answer $removal check_pending) == 0 ]]'
enrolled "$other"
in_db "$akmods"
expect_failure "key that only the firmware has" $removal ""
enrolled "$former" "$akmods" "$other"
echo "--delete $akmods" > "$FAKE_MOKUTIL/requests"
expect "one of them is missing: not seen to wait" '[[ $(answer $removal check_pending) == 1 ]]'
enrolled "$akmods" "$other"
expect_requests "only the key of today is enrolled" $removal "$old"
# akmods signs with the personal key from now on: this one is not a MOK key to remove.
cp "$akmods" "$root/pixodrome-db.der"
mv "$root/pixodrome-db.der" "${akmods%/*}/"
ln -sf pixodrome-db.der "$akmods"
enrolled "$akmods" "$former"
expect_requests "the personal key stays" $removal "$gone"
enrolled "$akmods"
expect_failure "only the personal key" $removal ""
rm "$akmods" "${akmods%/*}/pixodrome-db.der"
enrolled "$former"
expect_requests "former key, and akmods has none" $removal "$gone"
rm "$former"
enrolled "$other"
expect_failure "no key of akmods" $removal ""
expect "it says why" 'grep -q "was not found on this computer" "$root/log"'
fake pixodrome-nvidia-signed 'exit 0'
driver_is signed

# The key is not there yet: what openssl writes while it creates one is not shown.
dots='printf "%s\n" "CREATING NEW KEY PAIR..." "..+...+++++*.+" "-----" "a message" >&2'
fake kmodgenca "$dots; /usr/bin/cp '$root/kept' '$akmods'"
enrolled
expect_requests "key created" secure-boot-mok "--import $(basename "$akmods")"
expect "the messages stay, without the dots" '[[ $(grep -c "KEY PAIR\.\.\.\|a message" "$root/log") == 2 ]] && ! grep -q "^[-.+*]*$" "$root/log"'

# The akmods of the COPR kernel-cachyos-lto refuses a language without a country, as the one
# of the root helper is.
fake locale 'exit 0'
fake kmodgenca "[[ \$(locale country_ab2) == ?? ]] || exit 7; /usr/bin/cp '$root/kept' '$akmods'"
rm "$akmods"
enrolled
expect_requests "key created by the akmods of CachyOS" secure-boot-mok "--import $(basename "$akmods")"
rm "$akmods"
fake kmodgenca "$dots; exit 1"
enrolled
expect_failure "key not created" secure-boot-mok ""

# akmods signs with the personal key of an older Pixodrome, which mokutil refuses as a MOK key: it
# gets a key of its own. The other one stays, with what it signed.
rm -f "$akmods" "$root/etc/pki/akmods/private/private_key.priv"
personal="$root/etc/pki/akmods/certs/pixodrome-db.der" secret="$root/etc/pki/akmods/private/pixodrome-db.priv"
openssl req -x509 -newkey rsa:2048 -nodes -subj "/CN=Database Key" -days 1 -keyout "$secret" -outform DER -out "$personal" 2> /dev/null
ln -s pixodrome-db.der "$akmods"
ln -s pixodrome-db.priv "$root/etc/pki/akmods/private/private_key.priv"
# shellcheck disable=SC2034  # read by eval
before="$(sha256sum "$personal" "$secret")"
enrolled
mkdir "$FAKE_MOKUTIL/db"
cp "$personal" "$FAKE_MOKUTIL/db/"
fake kmodgenca "exit 7"
expect_failure "personal key, no new key can be created" secure-boot-mok ""
expect "akmods goes on signing with the personal key" '[[ $(readlink "$akmods") == pixodrome-db.der ]]'
# As the real one: only "--force" goes past a key that is there.
fake kmodgenca "[[ \" \$* \" == *' -f '* ]] || exit 0; /usr/bin/cp '$root/kept' '$root/etc/pki/akmods/certs/own.der'; ln -nsf own.der '$akmods'"
expect_requests "akmods signs with the personal key" secure-boot-mok "--import $(basename "$akmods")"
expect "its new key is another one" '[[ $(readlink "$akmods") == own.der ]] && ! cmp -s "$akmods" "$personal"'
expect "the personal key stays whole" '[[ $(sha256sum "$personal" "$secret") == "$before" ]]'
expect "everyone can read the new certificate" 'cmp -s "$akmods" "$root/var/lib/pixodrome/local-key.der"'
# The MOK screen was missed: the same key is asked for again.
rm "$FAKE_MOKUTIL/requests"
fake kmodgenca "exit 7"
expect_requests "asked for again" secure-boot-mok "--import $(basename "$akmods")"
