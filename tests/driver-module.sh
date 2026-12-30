#!/usr/bin/bash
# shellcheck disable=SC2016
# Tests whether a kernel has the module of the installed NVIDIA driver, and what builds it,
# in a fake root. The real tools are tried by the case default_kernel_nvidia of
# tests/containers/leftovers.sh.
set -eu
here="$(cd "$(dirname "$0")/.." && pwd)"
export PIXODROME_ROOT; PIXODROME_ROOT="$(mktemp -d)"
trap 'rm -rf "${PIXODROME_ROOT:?}"' EXIT
# shellcheck source=tests/fake-nvidia
. "$here/tests/fake-nvidia"
export PATH="$PIXODROME_ROOT/bin:$PATH"
fake uname 'echo 7.3.9-300.fc45.x86_64'
fake pgrep 'exit 1'
# akmods writes its log during the build: the one of a case, written just before, takes this date. One case has an old log.
fake akmods 'find "$PIXODROME_ROOT/var/cache/akmods" -name "*.log" -mmin -60 -exec touch {} + 2> /dev/null || true
    if [[ $1 == --force ]]; then echo -n "again, " >> "$PIXODROME_ROOT/done"; shift 2; fi
    echo "built $2" >> "$PIXODROME_ROOT/done"; [[ ! -e $PIXODROME_ROOT/broken ]] || exit 0
    if [[ -e $PIXODROME_ROOT/next ]]; then mkdir -p "$PIXODROME_ROOT/lib/modules/$2/extra/nvidia"; cp "$PIXODROME_ROOT/next" "$PIXODROME_ROOT/lib/modules/$2/extra/nvidia/nvidia.ko"; fi
    mkdir -p "$PIXODROME_ROOT/lib/modules/$2"; echo "620.85.02 akmods" > "$PIXODROME_ROOT/lib/modules/$2/nvidia"'
fake_akmods_units
# The free space of /tmp and of the disk, in MiB.
export free_tmp=9000 free_disk=9000
fake df 'echo Avail; case "${*: -1}" in /tmp) echo $((free_tmp * 1024 * 1024)) ;; *) echo $((free_disk * 1024 * 1024)) ;; esac'
# What unshare would mount, without root.
fake unshare 'echo "on the disk" >> "$PIXODROME_ROOT/done"; while [[ $1 != bash ]]; do shift; done
[[ $5 == /var/tmp ]] || exit 9; exec "${@:6}"'

old=7.3.9-300.fc45.x86_64 new=7.3.10-300.fc45.x86_64
script="$here/system/pixodrome-driver-module"
expect() {
    local what="$1" wanted="$2" answer=yes; shift 2
    "$script" "$@" > /dev/null 2>&1 || answer=no
    [[ $answer == "$wanted" ]] || { echo "FAIL $what: expected $wanted, got $answer"; exit 1; }
    echo "ok   $what"
}

card 0x1002; driver nvidia-driver 620.85.02
expect "without an NVIDIA card, no kernel needs a module" yes check $new
card 0x10de 0x040300
expect "the sound output of a card is not a card" yes check $new
card 0x10de
driver
expect "without an NVIDIA driver, no kernel needs a module" yes check $new

for name in nvidia-driver nvidia-driver-580xx xorg-x11-drv-nvidia xorg-x11-drv-nvidia-580xx; do
    driver $name 620.85.02
    no_module $new
    expect "$name: no module" no check $new
    module $new 610.10
    expect "$name: the module of another version" no check $new
    module $new 620.85.02
    expect "$name: its module" yes check $new
done
expect "without a name, the kernel in use" no check
module $old 620.85.02
expect "the kernel in use has it" yes check
no_module $old
mv "$PIXODROME_ROOT/sys" "$PIXODROME_ROOT/hidden"
expect "without an answer about the card, the module counts" no check $old
mv "$PIXODROME_ROOT/hidden" "$PIXODROME_ROOT/sys"

state="$PIXODROME_ROOT/var/lib/pixodrome/nvidia-signed"
mkdir -p "${state%/*}"; touch "$state"; driver nvidia-driver 620.85.02
expect "signed driver: a module built here is not its own" no check $new
module $new 620.85.02 "ublue kernel"
expect "signed driver: its module" yes check $new
expect "signed driver: nothing builds it here" no build $old
[[ ! -e $PIXODROME_ROOT/done ]] || { echo "FAIL something was built"; exit 1; }
origin() { [[ $("$script" origin) == "$2" ]] || { echo "FAIL $1: $("$script" origin)"; exit 1; }; echo "ok   $1"; }
origin "the driver is the signed one" signed
# The user has replaced or removed it by hand: its state file is still there.
no_module $new
driver
expect "signed driver removed by hand: no kernel needs a module" yes check $new
origin "signed driver removed by hand: no driver" ""
for name in "nvidia-driver akmod-nvidia" "xorg-x11-drv-nvidia akmod-nvidia" "nvidia-driver-580xx akmod-nvidia-580xx"; do
    driver "${name% *}" 620.85.02; with_package "${name#* }" 620.85.02
    expect "signed driver replaced by hand by ${name% *}: no module" no check $new
    module $new 620.85.02
    expect "signed driver replaced by hand by ${name% *}: the module built here is its own" yes check $new
    origin "signed driver replaced by hand by ${name% *}: a driver built here" built
    no_module $new
done
driver nvidia-driver 620.85.02
rm "$state"
origin "without the state file, a driver built here" built

expect "builds the module" yes build $new
expect "and it is there" yes check $new
expect "a second time" yes build $new
[[ $(cat "$PIXODROME_ROOT/done") == "built $new" ]] || { echo "FAIL built twice"; exit 1; }
touch "$PIXODROME_ROOT/broken"
expect "akmods succeeds even if it built nothing" no build $old

rm "$PIXODROME_ROOT/broken"

# A module that is cut short, although modinfo answers.
did() { [[ $(paste -sd , "$PIXODROME_ROOT/done") == "$2" ]] || { echo "FAIL $1: $(paste -sd , "$PIXODROME_ROOT/done")"; exit 1; }; echo "ok   $1"; : > "$PIXODROME_ROOT/done"; }
: > "$PIXODROME_ROOT/done"
modules="$PIXODROME_ROOT/lib/modules/$new/extra/nvidia"
write_module "$modules/nvidia.ko"; write_module "$modules/nvidia-uvm.ko"
expect "whole modules" yes check $new
for bytes in 0 63 64 191; do
    write_module "$modules/nvidia-uvm.ko" $bytes
    expect "one that stops after $bytes bytes" no check $new
done
xz --keep "$modules/nvidia.ko"; expect "a whole compressed one" yes whole "$modules/nvidia.ko.xz"
truncate -s -8 "$modules/nvidia.ko.xz"; expect "a compressed file that is cut short" no whole "$modules/nvidia.ko.xz"
rm "$modules/nvidia.ko.xz"; xz "$modules/nvidia-uvm.ko"
expect "a module cut short, then compressed" no check $new
expect "nor is it among those of the plan" no whole "$modules/"*
with_package "kmod-nvidia-$new" 620.85.02
expect "akmods, which believes that it is up to date, will not build it at startup" no rebuildable $new
rm "$modules/nvidia-uvm.ko.xz"; write_module "$modules/nvidia.ko" 100
write_module "$PIXODROME_ROOT/next"
expect "the next try builds it again" yes build $new
did "although akmods believes that it is up to date" "again, built $new"
expect "it is whole" yes check $new
expect "once more" yes build $new
did "nothing is built twice" ""

code() {
    local what="$1" wanted="$2" status=0; shift 2
    "$script" "$@" > "$PIXODROME_ROOT/output" 2>&1 || status=$?
    [[ $status == "$wanted" ]] || { echo "FAIL $what: expected $wanted, got $status"; exit 1; }
    echo "ok   $what"
}
write_module "$modules/nvidia.ko" 100; write_module "$PIXODROME_ROOT/next" 100
code "a new one that is cut short is not a success" 28 build $new
grep -q "cut short" "$PIXODROME_ROOT/output" || { echo "FAIL no reason"; exit 1; }
: > "$PIXODROME_ROOT/done"; write_module "$PIXODROME_ROOT/next"
driver nvidia-driver-580xx 620.85.02; with_package "kmod-nvidia-580xx-$new" 620.85.02
free_tmp=2999
code "/tmp is too small for the series 580" 0 build $new
did "the build is done on the disk" "on the disk,again, built $new"
write_module "$modules/nvidia.ko" 100; free_disk=2999
code "so is the disk" 28 build $new
grep -qF "it takes 3000 MiB, and 2999 MiB are free on the disk" "$PIXODROME_ROOT/output" || { echo "FAIL no reason"; exit 1; }
did "nothing is built" ""
log="$PIXODROME_ROOT/var/cache/akmods/nvidia-580xx/620.85.02-1-for-$new.log"
mkdir -p "${log%/*}"; echo "akmodsbuild: strip: No space left on device" > "$log"
write_module "$PIXODROME_ROOT/next" 100; free_disk=3000
code "the disk is full during the build" 28 build $new
grep -qxF "pixodrome: built in /var/tmp" "$log" || { echo "FAIL its log does not tell where it was"; exit 1; }
expect "what akmods left is cut short" yes cut-short $new
rm "$log" "$PIXODROME_ROOT/next"; rm -r "$modules"; no_module $new; touch "$PIXODROME_ROOT/broken"
echo "akmodsbuild: strip: No space left on device" > "${log%.log}.failed.log"
code "the build fails for want of space: that is not a driver that does not compile" 28 build $new
grep -qF "ran out of space" "$PIXODROME_ROOT/output" || { echo "FAIL no reason"; exit 1; }
touch -d @1000 "${log%.log}.failed.log"
code "it fails now for another reason" 1 build $new
[[ -z $("$script" failures noted) && $("$script" failures) == "$new" ]] || { echo "FAIL failures"; exit 1; }
rm "${log%.log}.failed.log" "$PIXODROME_ROOT/broken"; write_module "$PIXODROME_ROOT/next"
write_module "$modules/nvidia.ko" 100; : > "$PIXODROME_ROOT/done"; free_disk=2999
driver nvidia-driver 620.85.02
code "the current series takes less" 0 build $new
did "in /tmp" "built $new"
free_tmp=9000 free_disk=9000; rm -r "$modules" "$PIXODROME_ROOT/next"

# What the plan and pixodrome-nouveau ask.
mkdir -p "$PIXODROME_ROOT/boot"; touch "$PIXODROME_ROOT/boot/vmlinuz-"{$old,$new,0-rescue-1234}
module $old 620.85.02
[[ $("$script" kernels | xargs) == "$new $old" ]] || { echo "FAIL the kernels that have the module"; exit 1; }
no_module $new
[[ $("$script" kernels) == "$old" ]] || { echo "FAIL the only kernel that has the module"; exit 1; }
no_module $old
[[ -z $("$script" kernels) ]] || { echo "FAIL no kernel has the module"; exit 1; }
echo "ok   names the kernels that have the module, the newest first"
module $new 620.85.02
code "an NVIDIA card and its driver" 0 expected
driver
code "no driver" 10 expected
driver nvidia-driver 620.85.02; card 0x1002
code "no NVIDIA card" 11 expected
card 0x10de
cp "$PIXODROME_ROOT/bin/rpm" "$PIXODROME_ROOT/rpm"; fake rpm 'exit 1'
code "without an answer of rpm, nothing is known" 1 expected
code "and no module is said to be missing" 126 check $old
mv "$PIXODROME_ROOT/rpm" "$PIXODROME_ROOT/bin/rpm"

# What is left for the next start.
waiting() { [[ $(units) == "$2" ]] || { echo "FAIL $1: $(units)"; exit 1; }; echo "ok   $1"; }
expect "asks for a kernel that has it" yes at-startup $new
waiting "nothing to build at startup" ""
expect "asks for a kernel without it" yes at-startup $old
expect "asks twice" yes at-startup $old
waiting "akmods builds it at startup, also when another kernel starts" "akmods@$old.service"
module $old 620.85.02
expect "once it is built" yes at-startup $old
waiting "nothing remains at startup" ""
no_module $old
expect "asks again" yes at-startup $old
rm "$PIXODROME_ROOT/boot/vmlinuz-$old"
expect "after the removal of this kernel" yes at-startup $new
waiting "a removed kernel is forgotten" ""

order() { printf '%s\n' $new 6.18.70-1.cachylts1.fc45.x86_64 $old | "$script" order "$@" | head -n 1; }
[[ $(order) == "$new" && $(order current) == "$new" && $(order 580xx) == *cachylts* ]] || { echo "FAIL order"; exit 1; }
echo "ok   the order of the kernels follows the series, even before its driver comes"
