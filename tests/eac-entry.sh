#!/usr/bin/bash
# shellcheck disable=SC2016
# Tests the Easy Anti-Cheat boot entry in a fake root. Changes nothing on the system.
set -eu
here="$(cd "$(dirname "$0")/.." && pwd)"
hook="$here/system/97-pixodrome-eac.install"
export PIXODROME_ROOT; PIXODROME_ROOT="$(mktemp -d)"
trap 'rm -rf "$PIXODROME_ROOT"' EXIT
entries="$PIXODROME_ROOT/boot/loader/entries"; mkdir -p "$entries" "$PIXODROME_ROOT/bin"
eac="$entries/00000000000000000000000000000000-pixodrome-eac.conf"
witness="$PIXODROME_ROOT/var/lib/pixodrome/eac-boot-entry"
# Even if the user hides the files that they create.
umask 077
id=0123456789abcdef0123456789abcdef

kernel() {
    touch "$PIXODROME_ROOT/boot/vmlinuz-$1"
    printf 'title Fedora Linux (%s)\nversion %s\nlinux /vmlinuz-%s\ninitrd /initramfs-%s.img\noptions root=UUID=x ro quiet\ngrub_class fedora\n' "$1" "$1" "$1" "$1" > "$entries/$id-$1.conf"
}
expect() {
    if [[ $2 == "$3" ]]; then echo "ok   $1"; else echo "FAIL $1: expected '$3', got '$2'"; exit 1; fi
    # What everyone can read always says whether the entry is there.
    if [[ -e $eac && $(stat -c %a "$witness" "${witness%/*}" 2>/dev/null | xargs) != "644 755" ]]; then
        echo "FAIL $1: the entry has no public witness"; exit 1
    elif [[ ! -e $eac && -e $witness ]]; then echo "FAIL $1: the witness of a missing entry"; exit 1; fi
}
target() { sed -n 's/^linux //p' "$eac" 2>/dev/null || true; }

kernel 7.3.9-300.fc45.x86_64; kernel 7.4.0-1.cachyos1.lto.fc45.x86_64; kernel 0-rescue-abc
"$hook" refresh
expect "ignores CachyOS and rescue kernels" "$(target)" /vmlinuz-7.3.9-300.fc45.x86_64
expect "adds the EAC options once" "$(grep -o lockdown=integrity "$eac" | wc -l)" 1
expect "keeps the user options" "$(grep -c '^options root=UUID=x ro quiet lockdown' "$eac")" 1
expect "does not override lsm=, which would drop SELinux" "$(grep -c 'lsm=' "$eac" || true)" 0

# The options of the user, then what the entry has before the ones that it adds.
usual="$entries/$id-7.3.9-300.fc45.x86_64.conf"
added="lockdown=integrity iommu.passthrough=0 intel_iommu=on module.sig_enforce=1 sysctl.kernel.kexec_load_disabled=1"
expect_options() {
    local before
    sed -i "s/^options.*/options $2/" "$usual"
    before="$(cat "$usual")"
    "$hook" refresh
    expect "$1" "$(grep '^options' "$eac")" "options $3 $added"
    expect "$1: the usual entry does not change" "$(cat "$usual")" "$before"
}
for option in iommu=pt iommu.passthrough=1 lockdown=confidentiality; do
    expect_options "drops $option" "root=UUID=x ro $option quiet" "root=UUID=x ro quiet"
    expect_options "drops $option at both ends" "$option root=UUID=x ro $option" "root=UUID=x ro"
    expect_options "drops $option twice in a row" "root=UUID=x $option $option ro" "root=UUID=x ro"
    expect_options "keeps what only looks like $option" "ro ${option}2 x$option x.$option" \
        "ro ${option}2 x$option x.$option"
done
# The kernel reads iommu= as a list.
expect_options "drops pt from a list, not the other values" \
    "iommu=soft,pt ro iommu=pt,force iommu=soft,pt,pt,merge iommu=pt,pt quiet" "iommu=soft ro iommu=force iommu=soft,merge quiet"
expect_options "keeps a list where a value only looks like pt" "ro iommu=soft,pt2 x.iommu=soft,pt" "ro iommu=soft,pt2 x.iommu=soft,pt"
for option in $added; do
    expect_options "has $option only once" "$option root=UUID=x $option $option ro" "root=UUID=x ro"
done
expect_options "drops them all, and keeps the others in their order" \
    "zswap.enabled=1 iommu=pt root=UUID=x lockdown=confidentiality intel_iommu=on ro iommu.passthrough=1 rd.luks.uuid=y iommu=pt quiet \$tuned_params" \
    "zswap.enabled=1 root=UUID=x ro rd.luks.uuid=y quiet \$tuned_params"
expect_options "keeps another value of an option that it adds" "module.sig_enforce=0 ro" "module.sig_enforce=0 ro"
# An entry made before these options were sorted.
sed -i 's/^options.*/& iommu=pt/' "$eac"
expect_options "corrects an older entry" "ro iommu=pt" "ro"
expect_options "back to the usual options" "root=UUID=x ro quiet" "root=UUID=x ro quiet"
# The specification of the boot entries allows several lines of options.
printf 'options iommu=pt\noptions\tdebug\tintel_iommu=on' >> "$usual"; "$hook" refresh
expect "sorts every line of options" "$(grep '^options' "$eac")" "options root=UUID=x ro quiet debug $added"
expect "keeps the other lines" "$(grep -v '^options' "$eac" | cut -d ' ' -f 1 | xargs)" "title version linux initrd grub_class"
kernel 7.3.9-300.fc45.x86_64

kernel 7.3.10-300.fc45.x86_64; "$hook" add 7.3.10-300.fc45.x86_64
expect "follows a new Fedora kernel" "$(target)" /vmlinuz-7.3.10-300.fc45.x86_64
kernel 7.4.1-1.cachyos1.fc45.x86_64; "$hook" add 7.4.1-1.cachyos1.fc45.x86_64
expect "stays on Fedora after a CachyOS update" "$(target)" /vmlinuz-7.3.10-300.fc45.x86_64
expect "still adds the options once" "$(grep -o lockdown=integrity "$eac" | wc -l)" 1
expect "keeps a single entry" "$(find "$entries" -name '*eac*' | wc -l)" 1
"$hook" remove 7.3.10-300.fc45.x86_64
expect "falls back when that kernel is removed" "$(target)" /vmlinuz-7.3.9-300.fc45.x86_64
expect "leaves normal entries alone" "$(grep -L lockdown "$entries/$id"-* | wc -l)" 5

# NVIDIA: only a kernel with the signed module is usable.
printf '#!/bin/bash\ncat "${@: -1}"\n' > "$PIXODROME_ROOT/bin/modinfo"; chmod +x "$PIXODROME_ROOT/bin/modinfo"
export PATH="$PIXODROME_ROOT/bin:$PATH"
module() { mkdir -p "$PIXODROME_ROOT/lib/modules/$1/extra"; echo "$2" > "$PIXODROME_ROOT/lib/modules/$1/extra/nvidia.ko.xz"; }
mkdir -p "$PIXODROME_ROOT/var/lib/pixodrome"; touch "$PIXODROME_ROOT/var/lib/pixodrome/nvidia-signed"
module 7.3.9-300.fc45.x86_64 "ublue kernel"; module 7.3.10-300.fc45.x86_64 "akmods local signing CA"
"$hook" refresh
expect "NVIDIA: skips a locally signed module" "$(target)" /vmlinuz-7.3.9-300.fc45.x86_64
rm -r "$PIXODROME_ROOT/lib/modules"; "$hook" refresh 2>/dev/null
expect "NVIDIA: removes the entry without a signed module" "$(target)" ""
module 7.3.9-300.fc45.x86_64 "ublue kernel"; "$hook" refresh
expect "NVIDIA: the entry comes back with a signed module" "$(target)" /vmlinuz-7.3.9-300.fc45.x86_64
# An entry made before the witness existed.
rm "$witness"; "$hook" refresh
expect "an older entry gets its witness" "$(target)" /vmlinuz-7.3.9-300.fc45.x86_64
rm "$PIXODROME_ROOT"/boot/vmlinuz-*.fc45.x86_64; "$hook" remove 7.3.9-300.fc45.x86_64 2>/dev/null
expect "no Fedora kernel is left: no entry" "$(target)" ""
