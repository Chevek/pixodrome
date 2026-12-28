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
fake akmods 'echo "built $2" >> "$PIXODROME_ROOT/done"; [[ ! -e $PIXODROME_ROOT/broken ]] || exit 0
    mkdir -p "$PIXODROME_ROOT/lib/modules/$2"; echo "620.85.02 akmods" > "$PIXODROME_ROOT/lib/modules/$2/nvidia"'
fake_akmods_units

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

# What the plan and pixodrome-nouveau ask.
code() {
    local what="$1" wanted="$2" status=0; shift 2
    "$script" "$@" > /dev/null 2>&1 || status=$?
    [[ $status == "$wanted" ]] || { echo "FAIL $what: expected $wanted, got $status"; exit 1; }
    echo "ok   $what"
}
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
