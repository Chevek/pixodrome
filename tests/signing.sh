#!/usr/bin/bash
# shellcheck disable=SC2016
# Tests that only CachyOS kernels get signed. Uses fake signing tools.
set -eu
here="$(cd "$(dirname "$0")/.." && pwd)"
export PIXODROME_ROOT; PIXODROME_ROOT="$(mktemp -d)"
trap 'rm -rf "$PIXODROME_ROOT"' EXIT
mkdir -p "$PIXODROME_ROOT"/{boot,bin,var/lib/sbctl/keys/db}; touch "$PIXODROME_ROOT"/var/lib/sbctl/keys/db/db.{key,pem}
printf '#!/bin/bash\ngrep -q SIGNED "${@: -1}"\n' > "$PIXODROME_ROOT/bin/sbverify"
printf '#!/bin/bash\necho SIGNED >> "${@: -1}"\n' > "$PIXODROME_ROOT/bin/sbsign"
chmod +x "$PIXODROME_ROOT"/bin/*; export PATH="$PIXODROME_ROOT/bin:$PATH"
for v in 7.3.9-300.fc45.x86_64 7.4.0-1.cachyos1.lto.fc45.x86_64; do
    echo kernel > "$PIXODROME_ROOT/boot/vmlinuz-$v"
    for _ in 1 2; do "$here/system/96-pixodrome-sign.install" add "$v"; done
done
[[ $(grep -c SIGNED "$PIXODROME_ROOT/boot/vmlinuz-7.4.0-1.cachyos1.lto.fc45.x86_64") == 1 ]] && echo "ok   CachyOS kernel signed once"
[[ $(grep -c SIGNED "$PIXODROME_ROOT/boot/vmlinuz-7.3.9-300.fc45.x86_64" || true) == 0 ]] && echo "ok   Fedora kernel untouched"
