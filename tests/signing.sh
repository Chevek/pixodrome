#!/usr/bin/bash
# shellcheck disable=SC2016
# Tests that only CachyOS kernels get signed. Uses fake signing tools.
set -eu
here="$(cd "$(dirname "$0")/.." && pwd)"
export PIXODROME_ROOT; PIXODROME_ROOT="$(mktemp -d)"
trap 'rm -rf "$PIXODROME_ROOT"' EXIT
mkdir -p "$PIXODROME_ROOT"/{boot,bin,var/lib/sbctl/keys/db};
keys="$PIXODROME_ROOT/var/lib/sbctl/keys/db"
# shellcheck disable=SC2034  # read by expect
public="$PIXODROME_ROOT/var/lib/pixodrome"
echo "private key" > "$keys/db.key"; echo certificate > "$keys/db.pem"; chmod 400 "$keys"/db.*
printf '#!/bin/bash\ngrep -q SIGNED "${@: -1}"\n' > "$PIXODROME_ROOT/bin/sbverify"
printf '#!/bin/bash\necho SIGNED >> "${@: -1}"\n' > "$PIXODROME_ROOT/bin/sbsign"
chmod +x "$PIXODROME_ROOT"/bin/*; export PATH="$PIXODROME_ROOT/bin:$PATH"
expect() { if eval "$2"; then echo "ok   $1"; else echo "FAIL $1"; exit 1; fi; }
"$here/system/96-pixodrome-sign.install" add 7.3.9-300.fc45.x86_64
expect "nothing is published for a Fedora kernel" '[[ ! -e $public ]]'
# Even if the user hides the files that they create.
umask 077
for v in 7.3.9-300.fc45.x86_64 7.4.0-1.cachyos1.lto.fc45.x86_64; do
    echo kernel > "$PIXODROME_ROOT/boot/vmlinuz-$v"
    for _ in 1 2; do "$here/system/96-pixodrome-sign.install" add "$v"; done
done
[[ $(grep -c SIGNED "$PIXODROME_ROOT/boot/vmlinuz-7.4.0-1.cachyos1.lto.fc45.x86_64") == 1 ]] && echo "ok   CachyOS kernel signed once"
[[ $(grep -c SIGNED "$PIXODROME_ROOT/boot/vmlinuz-7.3.9-300.fc45.x86_64" || true) == 0 ]] && echo "ok   Fedora kernel untouched"
lts=6.18.70-1.cachylts1.fc45.x86_64
echo kernel > "$PIXODROME_ROOT/boot/vmlinuz-$lts"
"$here/system/96-pixodrome-sign.install" add "$lts"
expect "the LTS kernel, which has another name, is signed" 'grep -q SIGNED "$PIXODROME_ROOT/boot/vmlinuz-$lts"'
eac=7.3.9-1-cachyos-eac
echo kernel > "$PIXODROME_ROOT/boot/vmlinuz-$eac"
"$here/system/96-pixodrome-sign.install" add "$eac"
expect "the CachyOS kernel for Easy Anti-Cheat keeps its only signature" '[[ $(cat "$PIXODROME_ROOT/boot/vmlinuz-$eac") == kernel ]]'
expect "everyone can read the certificate" '[[ $(stat -c %a "$public" "$public/personal-key.pem" | xargs) == "755 644" ]] && cmp "$keys/db.pem" "$public/personal-key.pem"'
expect "the private key stays where it is, for root only" '[[ $(stat -c %a "$keys/db.key") == 400 ]] && ! grep -r "private key" "$public"'
chmod 600 "$keys/db.pem"; echo "new certificate" > "$keys/db.pem"
"$here/system/96-pixodrome-sign.install" add 7.4.0-1.cachyos1.lto.fc45.x86_64
expect "the certificate follows a new key, even if the kernel needs no signature" 'cmp "$keys/db.pem" "$public/personal-key.pem"'
