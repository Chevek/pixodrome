#!/usr/bin/bash
# Tests the titles that the startup menu gives to the kernels without the driver signed by
# Universal Blue, in a fake root. Changes nothing on the system.
set -eu
here="$(cd "$(dirname "$0")/.." && pwd)"
export PIXODROME_ROOT; PIXODROME_ROOT="$(mktemp -d)"
trap 'rm -rf "$PIXODROME_ROOT"' EXIT
PATH="$PIXODROME_ROOT/bin:$PATH"
# shellcheck source=tests/fake-nvidia
. "$here/tests/fake-nvidia"
entries="$PIXODROME_ROOT/boot/loader/entries" state="$PIXODROME_ROOT/var/lib/pixodrome/nvidia-signed"
hooks="$PIXODROME_ROOT/etc/kernel/install.d"
mkdir -p "$entries" "${state%/*}" "$hooks"
# Where Pixodrome puts them: the hook finds the other one next to it.
cp "$here"/system/{96-pixodrome-nvidia-titles.install,pixodrome-driver-module} "$hooks/"
hook="$hooks/96-pixodrome-nvidia-titles.install"

signed=7.3.10-300.fc45.x86_64 newer=7.3.11-300.fc45.x86_64 cachyos=7.4.0-3.cachyos1.fc45.x86_64
mark="[no NVIDIA driver] "
# As Fedora writes it, with an empty line at the end, and only root can read some of them.
kernel() {
    echo "${2:-$1}" > "$PIXODROME_ROOT/boot/vmlinuz-$1"
    printf 'title Fedora Linux (%s) 45\nversion %s\nlinux /vmlinuz-%s\noptions root=UUID=x ro title\n\n' "$1" "$1" "$1" > "$entries/0123-$1.conf"
    chmod 600 "$entries/0123-$1.conf"
}
title() { sed -n 's/^title //p' "$entries/0123-$1.conf"; }
check() { if [[ $2 == "$3" ]]; then echo "ok   $1"; else echo "FAIL $1: expected '$3', got '$2'"; exit 1; fi; }
# These kernels have the mark, and the others do not.
expect() {
    local file version found=""
    for file in "$entries"/0123-*.conf; do
        version="$(sed -n 's/^version //p' "$file")"
        case "$(title "$version")" in
            "Fedora Linux ($version) 45") ;;
            "${mark}Fedora Linux ($version) 45") found+=" $version" ;;
            *) check "$1" "$(title "$version")" "its title, perhaps with the mark" ;;
        esac
    done
    check "$1" "$found" "${*:2}"
}

card 0x10de; driver nvidia-driver 620.85.02
kernel "$signed"; kernel "$newer"; kernel "$cachyos"
module "$signed" 620.85.02 "ublue kernel"
"$hook" refresh
expect "without the signed driver, nothing changes" ""
touch "$state"
before="$(cat "$entries/0123-$signed.conf")"
"$hook" refresh
expect "the kernels without its module say it" " $newer $cachyos"
check "the one that has it does not change" "$(cat "$entries/0123-$signed.conf")" "$before"
kernel other
check "only the title of the others changes" "$(sed 1d "$entries/0123-$newer.conf" | sed "s/$newer/other/g")" "$(sed 1d "$entries/0123-other.conf")"
check "and not their rights" "$(stat -c %a "$entries/0123-$newer.conf")" 600
rm "$entries/0123-other.conf" "$PIXODROME_ROOT/boot/vmlinuz-other"
"$hook" refresh
expect "a second time, they say it once" " $newer $cachyos"

later=7.3.12-300.fc45.x86_64
kernel "$later"
"$hook" add "$later" /lib/modules /boot
expect "a kernel that arrives says it" " $newer $later $cachyos"
module "$later" 620.90 "ublue kernel"; no_module "$signed"
"$hook" add "$later" /lib/modules /boot
expect "the mark follows the module" " $signed $newer $cachyos"
module "$signed" 620.85.02 "fedora_1234"
"$hook" refresh
expect "a module built here is not the signed driver" " $signed $newer $cachyos"
module "$signed" 620.85.02 "ublue kernel"

# The rescue entry is a copy of a kernel.
kernel 0-rescue-abc "$signed"; "$hook" refresh
expect "the rescue entry has the driver of the kernel that it copies" " $newer $cachyos"
kernel 0-rescue-abc "$newer"; "$hook" refresh
expect "or lacks it as well" " 0-rescue-abc $newer $cachyos"
kernel 0-rescue-abc gone; "$hook" refresh
expect "the kernel that it copies is gone, with its modules" " 0-rescue-abc $newer $cachyos"
rm "$entries/0123-0-rescue-abc.conf" "$PIXODROME_ROOT/boot/vmlinuz-0-rescue-abc"

# The entry of Easy Anti-Cheat has its own rules and its own title.
eac="$entries/Fedora-pixodrome-eac.conf"
printf 'title Fedora (Easy Anti-Cheat) %s\nversion %s\n' "$newer" "$newer" > "$eac"
before="$(cat "$eac")"
"$hook" refresh
check "the entry of Easy Anti-Cheat keeps its title" "$(cat "$eac")" "$before"

no_module "$signed"; no_module "$later"
"$hook" refresh
expect "the module is gone: the titles are back" ""
module "$signed" 620.85.02 "ublue kernel"; "$hook" refresh
expect "it comes back" " $newer $later $cachyos"
"$hook" remove "$signed"
expect "the only kernel that has it is leaving" ""
"$hook" refresh
rm "$state"; "$hook" refresh
expect "the driver is gone: the titles are back" ""
touch "$state"; with_package akmod-nvidia 620.85.02; "$hook" refresh
expect "another driver came by hand: the state file proves nothing" ""
driver nvidia-driver 620.85.02; "$hook" refresh
card 0x1002; "$hook" refresh
expect "the card is gone: the titles are back" ""
card 0x10de

rm -r "${PIXODROME_ROOT:?}/boot"
"$hook" add "$newer"
check "without entries, it does not fail" "$?" 0
