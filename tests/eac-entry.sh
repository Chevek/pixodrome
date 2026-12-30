#!/usr/bin/bash
# shellcheck disable=SC2016
# Tests the Easy Anti-Cheat boot entry in a fake root. Changes nothing on the system.
set -eu
here="$(cd "$(dirname "$0")/.." && pwd)"
hook="$here/system/97-pixodrome-eac.install"
export PIXODROME_ROOT; PIXODROME_ROOT="$(mktemp -d)"
trap 'rm -rf "$PIXODROME_ROOT"' EXIT
entries="$PIXODROME_ROOT/boot/loader/entries"; mkdir -p "$entries"
# shellcheck source=tests/fake-nvidia
. "$here/tests/fake-nvidia"
mv "$PIXODROME_ROOT/bin/rpm" "$PIXODROME_ROOT/bin/fake-rpm"
# The real one compares versions.
fake rpm '[[ $1 != --eval ]] || exec /usr/bin/rpm "$@"; exec "$PIXODROME_ROOT/bin/fake-rpm" "$@"'
export PATH="$PIXODROME_ROOT/bin:$PATH"
eac="$entries/Fedora-pixodrome-eac.conf"
witness="$PIXODROME_ROOT/var/lib/pixodrome/eac-boot-entry"
# Even if the user hides the files that they create.
umask 077
id=0123456789abcdef0123456789abcdef

# As Fedora writes it, with an empty line at the end.
kernel() {
    touch "$PIXODROME_ROOT/boot/vmlinuz-$1"
    printf 'title Fedora Linux (%s)\nversion %s\nlinux /vmlinuz-%s\ninitrd /initramfs-%s.img\noptions root=UUID=x ro quiet\ngrub_class fedora\n\n' "$1" "$1" "$1" "$1" > "$entries/$id-$1.conf"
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
# GRUB reads nothing after an empty line: without its options, the entry does not start.
expect "has no empty line" "$(grep -c '^[[:space:]]*$' "$eac" || true)" 0
# GRUB compares the names as versions of RPM, and the first entry is its default without a
# choice of the user. Usual names start with the identifier of the machine, in hexadecimal.
for machine in 0123 9f00 a000 b906 f123; do
    expect "comes after the entries of the machine $machine" \
        "$(rpm --eval "%{lua:print(rpm.vercmp('$(basename "$eac" -pixodrome-eac.conf)', '$machine'))}")" -1
done
expect "adds the EAC options once" "$(grep -o lockdown=integrity "$eac" | wc -l)" 1
expect "keeps the user options" "$(grep -c '^options root=UUID=x ro quiet lockdown' "$eac")" 1
expect "does not override lsm=, which would drop SELinux" "$(grep -c 'lsm=' "$eac" || true)" 0

# The options of the user, then what the entry has before the ones that it adds.
usual="$entries/$id-7.3.9-300.fc45.x86_64.conf"
added="lockdown=integrity iommu.passthrough=0 intel_iommu=on sysctl.kernel.kexec_load_disabled=1"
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
expect_options "keeps another value of an option that it adds" "sysctl.kernel.kexec_load_disabled=0 ro" "sysctl.kernel.kexec_load_disabled=0 ro"
# An entry made before these options were sorted, when it also had module.sig_enforce=1.
sed -i 's/^options.*/& iommu=pt module.sig_enforce=1/' "$eac"
expect_options "corrects an older entry" "ro iommu=pt" "ro"
expect_options "keeps module.sig_enforce=1 from the user" "ro module.sig_enforce=1" "ro module.sig_enforce=1"
expect_options "back to the usual options" "root=UUID=x ro quiet" "root=UUID=x ro quiet"
# The specification of the boot entries allows several lines of options.
printf 'options iommu=pt\noptions\tdebug\tintel_iommu=on' >> "$usual"; "$hook" refresh
expect "sorts every line of options" "$(grep '^options' "$eac")" "options root=UUID=x ro quiet debug $added"
expect "keeps the other lines" "$(grep -v '^options' "$eac" | cut -d ' ' -f 1 | xargs)" "title version linux initrd grub_class"
kernel 7.3.9-300.fc45.x86_64

# TuneD gives the options of its profile through a variable of GRUB, which every usual entry
# of Fedora names, and writes it as these two files have it.
tuned() {
    mkdir -p "$PIXODROME_ROOT/boot/grub2"
    printf '# GRUB Environment Block\nsaved_entry=x\ntuned_params=%s\ntuned_initrd=\n####' "$1" > "$PIXODROME_ROOT/boot/grub2/grubenv"
    printf 'load_env\nset tuned_params="%s"\nexport tuned_params\nset tuned_initrd=""\n' "$1" > "$PIXODROME_ROOT/boot/grub2/grub.cfg"
}
tuned "skew_tick=1 tsc=reliable"
expect_options "keeps the variable of TuneD" 'ro $tuned_params quiet' 'ro $tuned_params quiet'
tuned ""
expect_options "keeps the variable of TuneD, even empty" 'ro $tuned_params quiet' 'ro $tuned_params quiet'
tuned "skew_tick=1 iommu=pt iommu=soft,pt lockdown=confidentiality tsc=reliable"
expect_options "sorts the options of TuneD" 'ro $tuned_params quiet' "ro skew_tick=1 iommu=soft tsc=reliable quiet"
expect_options "leaves out TuneD where the entry does" 'ro quiet' 'ro quiet'
# GRUB reads grub.cfg after grubenv.
sed -i 's/^tuned_params=.*/tuned_params=/' "$PIXODROME_ROOT/boot/grub2/grubenv"
expect_options "reads grub.cfg first" 'ro $tuned_params' "ro skew_tick=1 iommu=soft tsc=reliable"
tuned "x=1 iommu=pt"; rm "$PIXODROME_ROOT/boot/grub2/grub.cfg"
expect_options "reads grubenv without it" 'ro $tuned_params' "ro x=1"
# Nothing of it runs, and GRUB would read it in another way in an entry: it stays there.
tuned 'iommu=pt x="a b" y=$(touch '"$PIXODROME_ROOT"'/run)'
expect_options "leaves a value with quotes or dollars" 'ro $tuned_params' 'ro $tuned_params'
expect "never runs the value of TuneD" "$([[ -e $PIXODROME_ROOT/run ]] || echo no)" no
rm -r "$PIXODROME_ROOT/boot/grub2"
expect_options "keeps the variable without the files of GRUB" 'ro $tuned_params' 'ro $tuned_params'

# Options that are there on purpose: they prevent the entry, and are never removed.
reason="$witness-blocked"
expect_blocked() {
    # What removes it takes this text only: other values of the option can be right.
    local options="$2" blocking="$3" advice="$4" call status before
    for call in refresh "add 7.3.9-300.fc45.x86_64" "remove 7.2.1-300.fc45.x86_64"; do
        sed -i 's/^options.*/options root=UUID=x ro quiet/' "$usual"; "$hook" refresh
        expect "$1, $call: the entry is there before" "$([[ -e $eac && ! -e $reason ]] && echo yes)" yes
        sed -i "s/^options.*/options $options/" "$usual"
        before="$(cat "$usual")" status=0
        # shellcheck disable=SC2086
        "$hook" $call 2> "$PIXODROME_ROOT/messages" || status=$?
        expect "$1, $call: only Pixodrome gets a failure" "$status" "$([[ $call == refresh ]] && echo 1 || echo 0)"
        expect "$1, $call: no entry" "$(target)" ""
        expect "$1, $call: the reason" "$(xargs < "$reason")" "$blocking"
        expect "$1, $call: everyone can read it" "$(stat -c %a "$reason")" 644
        expect "$1, $call: names the option" \
            "$(grep -cE "^pixodrome: ${blocking%% *} prevents .*: sudo $advice\$" "$PIXODROME_ROOT/messages")" 1
        expect "$1, $call: the usual entry does not change" "$(cat "$usual")" "$before"
    done
    # It was already missing.
    status=0; "$hook" refresh 2> /dev/null || status=$?
    expect "$1: fails again" "$status" 1
}
remove="grubby --update-kernel=ALL --remove-args"
for option in iommu=off amd_iommu=off intel_iommu=off lsm=lockdown,yama; do
    expect_blocked "$option" "root=UUID=x $option quiet" "$option" "$remove=$option"
    # grubby removes one of them each time that it gets it.
    expect_blocked "$option twice" "$option ro iommu=pt $option" "$option $option" "$remove='$option $option'"
done
expect_blocked "off in a list" "ro iommu=soft,off" iommu=soft,off "$remove=iommu=soft,off"
expect_blocked "off and pt" "ro iommu=off,pt" iommu=off,pt "$remove=iommu=off,pt"
expect_blocked "two options" "ro iommu=off quiet lsm=yama" "iommu=off lsm=yama" "$remove=iommu=off"
expect_blocked "the last lsm=" "lsm=yama,bpf ro lsm=yama" lsm=yama "$remove=lsm=yama"
# grubby would remove nothing.
tuned "x=1 amd_iommu=off"
expect_blocked "an option of TuneD" 'ro $tuned_params' "amd_iommu=off tuned" "tuned-adm profile NAME"
expect_blocked "an option of TuneD and of the entry" 'amd_iommu=off ro $tuned_params' "amd_iommu=off amd_iommu=off tuned" "$remove=amd_iommu=off"
tuned 'x="a b" iommu=off'
expect_blocked "an option of TuneD among quotes" 'ro $tuned_params' "iommu=off tuned" "tuned-adm profile NAME"
tuned "lsm=yama,bpf"
expect_blocked "the last lsm= after the one of TuneD" 'ro $tuned_params lsm=yama' lsm=yama "$remove=lsm=yama"
expect_options "the last lsm= is the one of TuneD" 'ro lsm=yama $tuned_params' 'ro lsm=yama $tuned_params'
rm -r "$PIXODROME_ROOT/boot/grub2"
expect_options "makes the entry again without the option" "root=UUID=x ro quiet" "root=UUID=x ro quiet"
expect "forgets the reason" "$([[ -e $reason ]] || echo gone)" gone
for option in iommu=off2 x.iommu=off iommu=soft,off2 amd_iommu=pgtbl_v1 "lsm=yama lsm=yama,bpf" lsm=bpf iommu; do
    expect_options "$option prevents nothing" "ro $option" "ro $option"
done
# A pattern is not a list of files.
expect_options "does not expand a pattern" "ro x=\\* \\*" 'ro x=* *'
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

# A full /boot. kernel-install stops at the first plugin that fails: the one that checks the
# default kernel comes after this one, and would not run.
before="$(cat "$eac")"
fake sed 'echo "sed: couldn'"'"'t flush stdout: No space left on device" >&2; exit 4'
expect "a full disk does not stop the installation of a kernel" \
    "$("$hook" add 7.3.10-300.fc45.x86_64 > /dev/null 2>&1 && echo went on)" "went on"
expect "it is said" "$("$hook" add 7.3.10-300.fc45.x86_64 2>&1 | grep -c '^pixodrome: .* could not be updated$')" 1
expect "nor its removal" "$("$hook" remove 7.3.10-300.fc45.x86_64 > /dev/null 2>&1 && echo went on)" "went on"
expect "on request, this is a failure" "$("$hook" refresh > /dev/null 2>&1 || echo failed)" failed
rm "$PIXODROME_ROOT/bin/sed"
expect "the entry stays as it was" "$(cat "$eac")" "$before"
expect "nothing else stays in /boot" "$(find "$entries" -name '.pixodrome*')" ""

# NVIDIA: only a kernel with the signed module is usable.
card 0x10de; driver nvidia-driver 620.85.02
mkdir -p "$PIXODROME_ROOT/var/lib/pixodrome"; touch "$PIXODROME_ROOT/var/lib/pixodrome/nvidia-signed"
module 7.3.9-300.fc45.x86_64 620.85.02 "ublue kernel"; module 7.3.10-300.fc45.x86_64 620.85.02 "akmods local signing CA"
"$hook" refresh
expect "NVIDIA: skips a locally signed module" "$(target)" /vmlinuz-7.3.9-300.fc45.x86_64
rm -r "$PIXODROME_ROOT/lib/modules"; "$hook" refresh 2>/dev/null
expect "NVIDIA: removes the entry without a signed module" "$(target)" ""
module 7.3.9-300.fc45.x86_64 620.85.02 "ublue kernel"; "$hook" refresh
expect "NVIDIA: the entry comes back with a signed module" "$(target)" /vmlinuz-7.3.9-300.fc45.x86_64
# Another driver replaced it by hand, or by Pixodrome: its module has no recognised key, and
# the old state file proves nothing.
driver nvidia-driver 620.85.02; with_package akmod-nvidia 620.85.02
"$hook" refresh 2> /dev/null
expect "NVIDIA: no entry with a driver built here" "$(target)" ""
rm "$PIXODROME_ROOT/var/lib/pixodrome/nvidia-signed"; "$hook" add 7.3.10-300.fc45.x86_64 2> /dev/null
expect "NVIDIA: even without the state file" "$(target)" ""
card 0x1002; "$hook" refresh
expect "that driver without its card does not matter" "$(target)" /vmlinuz-7.3.10-300.fc45.x86_64
card 0x10de; touch "$PIXODROME_ROOT/var/lib/pixodrome/nvidia-signed"; driver nvidia-driver 620.85.02; "$hook" refresh
# Another cause: the reason would be false.
sed -i 's/^options.*/& iommu=off/' "$usual"; "$hook" remove x 2> /dev/null
expect "NVIDIA: an option prevents it too" "$(cat "$reason")" iommu=off
mv "$PIXODROME_ROOT/lib/modules" "$PIXODROME_ROOT/lib/away"; "$hook" refresh 2> /dev/null
expect "NVIDIA: no usable kernel, so no reason" "$([[ -e $reason ]] || echo gone)" gone
mv "$PIXODROME_ROOT/lib/away" "$PIXODROME_ROOT/lib/modules"; kernel 7.3.9-300.fc45.x86_64; "$hook" refresh
# An entry with its first name.
mv "$eac" "$entries/00000000000000000000000000000000-pixodrome-eac.conf"; "$hook" refresh
expect "an entry with its first name is replaced" "$(find "$entries" -name '*eac*' -printf '%f\n')" Fedora-pixodrome-eac.conf
# An entry made before the witness existed.
rm "$witness"; "$hook" refresh
expect "an older entry gets its witness" "$(target)" /vmlinuz-7.3.9-300.fc45.x86_64
rm "$PIXODROME_ROOT"/boot/vmlinuz-*.fc45.x86_64; "$hook" remove 7.3.9-300.fc45.x86_64 2>/dev/null
expect "no Fedora kernel is left: no entry" "$(target)" ""
