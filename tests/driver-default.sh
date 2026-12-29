#!/usr/bin/bash
# shellcheck disable=SC2016
# Tests what comes with an NVIDIA driver of Pixodrome, in a fake root: no kernel becomes the
# default one without its module, whatever the user has chosen, and nothing more happens once
# the driver is gone. The choices themselves are in fedora-default.sh, and what Secure Boot
# refuses in signed-default.sh. The real tools are tried
# by the cases driver_default of tests/containers/leftovers.sh.
set -eu
here="$(cd "$(dirname "$0")/.." && pwd)"
export PIXODROME_ROOT; PIXODROME_ROOT="$(mktemp -d)"
trap 'rm -rf "${PIXODROME_ROOT:?}"' EXIT
# shellcheck source=tests/fake-nvidia
. "$here/tests/fake-nvidia"
fake_akmods_units
fake_grubby
fake pgrep 'exit 1'
fake akmods 'exit 0'
export PATH="$PIXODROME_ROOT/bin:$PATH"
hooks="$PIXODROME_ROOT/etc/kernel/install.d" actions="$PIXODROME_ROOT/etc/dnf/libdnf5-plugins/actions.d"
rule="$actions/pixodrome-driver-default.actions"
old=7.3.9-300.fc45.x86_64 new=7.3.10-300.fc45.x86_64 newest=7.4.0-300.fc45.x86_64
cachyos=7.4.0-3.cachyos1.fc45.x86_64 lts=6.18.70-1.cachylts1.fc45.x86_64

is() { if [[ $2 == "$3" ]]; then echo "ok   $1"; else echo "FAIL $1: expected '$3', got '$2'"; exit 1; fi; }
starts() { is "$1" "$(cat "$default")" "/boot/vmlinuz-$2"; }
# What Fedora does when a kernel comes, then the rule: Pixodrome itself is not used.
comes() { kernel "$1"; "$hooks/98-pixodrome-driver-default.install" add "$1" "$PIXODROME_ROOT/boot" 2> /dev/null; }
leaves() {
    rm -f "$PIXODROME_ROOT/boot/"{vmlinuz-"$1",initramfs-"$1".img}; no_module "$1"
    [[ -z ${2:-} ]] || echo "/boot/vmlinuz-$2" > "$default"
    "$hooks/98-pixodrome-driver-default.install" remove "$1" 2> /dev/null
}
# akmods installs the module, then DNF runs the rule, as it is written.
built() {
    local command
    module "$1" "${2:-620.85.02}"
    command="$(sed -n 's/^post_transaction:kmod-nvidia\*:in:://p' "$rule")"
    # shellcheck disable=SC2086
    [[ -n $command ]] && "$PIXODROME_ROOT"$command 2> /dev/null
}
# What the rule tells DNF before each command: the plugin splits its line as a shell does.
limit() {
    local command
    command="$(sed -n "s/^pre_base_setup:::://p" "$rule" | sed "s#/run/#$PIXODROME_ROOT/run/#; s/|/\\\\|/g")"
    eval "$command"
}
# A computer with these kernels: the last one is the default one.
computer() {
    rm -rf "${PIXODROME_ROOT:?}"/{boot,lib,var,run,etc/systemd,etc/kernel,etc/dnf,sys}
    mkdir -p "$PIXODROME_ROOT/etc/default"; echo GRUB_DEFAULT=saved > "$PIXODROME_ROOT/etc/default/grub"
    card 0x10de; driver nvidia-driver 620.85.02; with_package akmod-nvidia 620.85.02
    for name in "$@"; do kernel "$name"; done
    "$here/system/pixodrome-default-kernel" install
}
rule_is_there() { if "$here/system/pixodrome-default-kernel" check; then echo yes; else echo no; fi; }

computer $old
module $old 620.85.02
is "the rule is there" "$(rule_is_there)" yes
is "the plugin of the EAC entry does not come with it" "$([[ -e $hooks/97-pixodrome-eac.install ]] || echo none)" none
echo "exit 4" > "$hooks/97-pixodrome-eac.install"; "$here/system/pixodrome-default-kernel" install
is "but the one of an older version, which would stop the others, is replaced" \
    "$(cmp "$here/system/97-pixodrome-eac.install" "$hooks/97-pixodrome-eac.install" && echo same)" same
rm "$hooks/97-pixodrome-eac.install"
comes $new
starts "a new kernel waits for its module" $old
is "akmods builds it at the next start" "$(units)" "akmods@$new.service"
built $new 610.10
starts "the module of another driver does not count" $old
built $new
starts "it takes its place once its module is there" $new
is "nothing is left to build" "$(units)" ""
comes $newest
starts "the next one waits too" $new
comes 7.4.1-300.fc45.x86_64
built $newest
starts "two of them wait: the first one built serves meanwhile" $newest
built 7.4.1-300.fc45.x86_64
starts "then the other one" 7.4.1-300.fc45.x86_64
leaves 7.4.1-300.fc45.x86_64
starts "the default kernel is removed: the next one that has the module" $newest

# Another reason to wait.
computer $old; module $old 620.85.02; module $new 620.85.02
kernel $new; rm "$PIXODROME_ROOT/boot/initramfs-$new.img"
"$hooks/98-pixodrome-driver-default.install" add $new 2> /dev/null
starts "a kernel without its initramfs does not count" $old
rm "$PIXODROME_ROOT/boot/initramfs-$old.img"; echo /boot/vmlinuz-$new > "$default"
built $new
starts "without any usable kernel, nothing changes" $new

# What the user chooses by hand stays, as long as this kernel displays.
computer $old $new; module $new 620.85.02
echo /boot/vmlinuz-$old > "$default"; built $old
starts "a kernel chosen by hand stays" $old
kernel 0-rescue-abc; built $new
starts "and so does the rescue entry" 0-rescue-abc

# No kernel has the module, as after an update of the driver.
computer $old
comes $new
starts "without any module, the new kernel starts" $new
is "and akmods builds its module at this start" "$(units)" "akmods@$new.service"
built $new
starts "once it has it" $new
is "nothing is left to build either" "$(units)" ""

# An update brings another version of the driver and a new kernel at once: no module works any
# more. The kernel that is kept, for which akmods could build the driver, stays, and gets its
# module again. The new one is tried too.
next_driver() { driver "$1" "$2"; with_package "akmod-$1" "$2"; }
akmods_failed() { mkdir -p "$PIXODROME_ROOT/var/cache/akmods/nvidia"; touch "$PIXODROME_ROOT/var/cache/akmods/nvidia/$2-1-for-$1.failed.log"; }
noted() { cat "$PIXODROME_ROOT/var/lib/pixodrome/waiting-kernel" 2> /dev/null || true; }
for choice in none "$hooks/98-pixodrome-fedora-default.install"; do
    computer $old
    [[ $choice == none ]] || touch "$choice"
    next_driver nvidia-driver-580xx 580.196.11; module $old 580.196.11
    comes $new; akmods_failed $new 580.196.11
    next_driver nvidia-driver-580xx 580.200.01
    comes $newest
    starts "a new driver and a new kernel, choice ${choice##*/}: the kernel that is kept" $old
    is "both are built at the next start" "$(units | xargs -n 1 | grep -vF $new | xargs)" "akmods@$old.service akmods@$newest.service"
    is "the new one waits" "$(noted)" "$newest $old"
    akmods_failed $newest 580.200.01; built $old 580.200.01
    starts "the driver only builds for the kernel that is kept" $old
    is "the new one still waits" "$(noted)" "$newest $old"
    built $newest 580.200.01
    starts "until the driver builds for it" $newest
    is "no kernel is kept any more" "$(noted)" ""
done
# The same when the LTS kernel of CachyOS has the driver.
computer $lts; next_driver nvidia-driver-580xx 580.196.11; module $lts 580.196.11
next_driver nvidia-driver-580xx 580.200.01; comes $newest
starts "a new driver and a new kernel of another kind" $lts

# An ordinary computer: the last kernel takes its place as soon as it can.
computer $old; module $old 620.85.02
next_driver nvidia-driver 630.10.01; comes $new
starts "a new driver and a new kernel: the last one that had the driver" $old
built $new 630.10.01
starts "the new kernel, once it has its module" $new
is "nothing waits any more" "$(noted)" ""
computer $old $new; module $old 620.85.02; module $new 620.85.02
next_driver nvidia-driver 630.10.01; comes $newest
starts "of two that had the driver, the last one" $new
akmods_failed $new 630.10.01; akmods_failed $newest 630.10.01; akmods_failed $old 630.10.01
comes 7.4.1-300.fc45.x86_64
starts "none can be built any more: the last kernel" 7.4.1-300.fc45.x86_64
computer $old; module $old 620.85.02; rm "$PIXODROME_ROOT/bin/akmods"
next_driver nvidia-driver 630.10.01; comes $new
starts "nothing builds modules here: the last kernel" $new
fake akmods 'exit 0'

# Other kernels, without any choice.
computer $new; module $new 620.85.02
comes $cachyos
starts "a kernel of CachyOS waits too" $new
built $cachyos
starts "and takes its place too" $cachyos
comes $newest
starts "a kernel of Fedora waits: another one of Fedora keeps its place" $new
leaves $new $newest
starts "without any, one of CachyOS that has the module" $cachyos

# The series 580, whose driver is not built for the last kernels.
computer $old; driver nvidia-driver-580xx 580.196.11; with_package akmod-nvidia-580xx 580.196.11
module $old 580.196.11
comes $newest
starts "580: a new kernel waits" $old
comes $lts; built $lts 580.196.11
starts "580: the LTS kernel does not" $lts

# The kernel that pixodrome-driver-kernel chooses only replaces the one that waits.
computer $old $new; module $old 620.85.02
"$here/system/pixodrome-default-kernel" set $old
starts "the kernel of the driver" $old
built $new
starts "until the other one has it" $new

# An older one that has just come for this driver: Fedora has already made it the default one.
computer $new; comes $old; module $old 620.85.02
"$here/system/pixodrome-default-kernel" set $old $new
starts "the older kernel that is kept" $old
is "the one in use waits" "$(cat "$PIXODROME_ROOT/var/lib/pixodrome/waiting-kernel")" "$new $old"
built $new
starts "and takes its place back once it has its module" $new

# Until the restart, DNF would remove this older kernel first: it is not the one in use.
fake uname "echo $new"
computer $new; is "DNF removes the old kernels" "$(limit)" ""
comes $old; module $old 620.85.02
"$here/system/pixodrome-default-kernel" set $old $new
is "until the kernel that is kept starts, DNF removes none" "$(limit)" conf.installonly_limit=0
rm -r "$PIXODROME_ROOT/run"; fake uname "echo $old"
is "after the restart, it does again" "$(limit)" ""
comes $newest
is "a new kernel that waits changes nothing" "$(limit)" ""
"$here/system/pixodrome-default-kernel" set $old
is "nor does the kernel in use" "$(limit)" ""
rm "$PIXODROME_ROOT/bin/uname"

# The choices of the user: the same rule keeps them, in any order.
computer $old $cachyos $new; module $old 620.85.02; module $cachyos 620.85.02
touch "$actions/cachy-default.actions"; built $new
starts "with the choice of CachyOS" $cachyos
rm "$actions/cachy-default.actions"; touch "$hooks/98-pixodrome-fedora-default.install"
echo /boot/vmlinuz-$cachyos > "$default"; built $new
starts "with the choice of Fedora" $new
no_module $new; built $old
starts "with the choice of Fedora, the one that has the module" $old

# The signed driver has the same rule. An older Pixodrome wrote "signed".
computer $old; mkdir -p "$PIXODROME_ROOT/var/lib/pixodrome"; touch "$PIXODROME_ROOT/var/lib/pixodrome/nvidia-signed"
driver nvidia-driver 620.85.02; module $old 620.85.02 "ublue kernel"
comes $new
starts "signed driver: only its kernel" $old
echo /boot/vmlinuz-$new > "$default"
"$hooks/pixodrome-default-kernel" signed add 2> /dev/null
starts "signed driver: the rule of an older Pixodrome" $old

# Not for the others: Fedora alone decides.
fedora_decides() {
    comes $new
    starts "$1: the last kernel installed" $new
    is "$1: nothing to build" "$(units)" ""
}
computer $old; module $old 620.85.02; card 0x1002; fedora_decides "without an NVIDIA card"
computer $old; module $old 620.85.02; driver; fedora_decides "once the driver is removed"
computer $old; module $old 620.85.02; driver xorg-x11-drv-nvidia 620.85.02; with_package akmod-nvidia 620.85.02
fedora_decides "with the driver of RPM Fusion"

# A menu that always starts the same entry: the plan says it. The driver comes all the same.
for choice in none "$actions/cachy-default.actions" "$hooks/98-pixodrome-fedora-default.install"; do
    computer $old $new; module $old 620.85.02
    echo GRUB_DEFAULT=0 > "$PIXODROME_ROOT/etc/default/grub"
    [[ $choice == none ]] || touch "$choice"
    for request in install "set $old" "driver add"; do
        # shellcheck disable=SC2086
        is "a menu with a fixed entry, choice ${choice##*/}: $request" \
            "$("$here/system/pixodrome-default-kernel" $request 2> /dev/null && echo succeeds)" succeeds
    done
done

# It never stops the installation of a kernel.
computer $old; module $old 620.85.02
fake grubby 'exit 1'
comes $new
is "without an answer of grubby, nothing fails" "$?" 0

# What an older Pixodrome left.
computer $old; echo "# older" >> "$hooks/pixodrome-driver-module"
is "an older script" "$(rule_is_there)" no
computer $old; echo "# older" >> "$rule"
is "an older rule" "$(rule_is_there)" no
rm "$rule"
is "no rule" "$(rule_is_there)" no
