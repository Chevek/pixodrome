#!/usr/bin/bash
# shellcheck disable=SC2016
# Tests what loads nouveau at startup when the NVIDIA driver is not loaded, in a fake root.
# What the card then displays needs a real one, and was never tried.
set -eu
here="$(cd "$(dirname "$0")/.." && pwd)"
export PIXODROME_ROOT; PIXODROME_ROOT="$(mktemp -d)"
trap 'rm -rf "${PIXODROME_ROOT:?}"' EXIT
# shellcheck source=tests/fake-nvidia
. "$here/tests/fake-nvidia"
export PATH="$PIXODROME_ROOT/bin:$PATH"
kernel=7.3.9-300.fc45.x86_64
fake uname "echo $kernel"
fake systemctl 'echo "$*" >> "$PIXODROME_ROOT/services"'
# Loads a module, unless the firmware refuses its key.
fake modprobe 'echo "$1" >> "$PIXODROME_ROOT/asked"
[[ ! -e $PIXODROME_ROOT/refused-$1 ]] || exit 1
mkdir -p "$PIXODROME_ROOT/sys/module/$1"'

copies="$PIXODROME_ROOT/etc/pixodrome"
unit="$PIXODROME_ROOT/etc/systemd/system/pixodrome-nouveau.service"
fail() { echo "FAIL $*"; exit 1; }
# Starts the computer, then says which modules the service asked for.
starts() {
    local what="$1" wanted="$2" asked
    rm -rf "$PIXODROME_ROOT/sys/module" "$PIXODROME_ROOT/asked"
    [[ -z ${3:-} ]] || mkdir -p "$PIXODROME_ROOT/sys/module/$3"
    bash "$copies/pixodrome-nouveau" start 2> "$PIXODROME_ROOT/messages" || fail "$what: the service failed"
    asked="$(cat "$PIXODROME_ROOT/asked" 2> /dev/null | xargs)"
    [[ $asked == "$wanted" ]] || fail "$what: asked for '$asked', not '$wanted'"
    echo "ok   $what"
}

checks() {
    local answer=yes
    "$here/system/pixodrome-nouveau" check || answer=no
    [[ $answer == "$2" ]] || fail "$1: check says $answer"
    echo "ok   $1"
}
checks "a driver from before this service lacks it" no
"$here/system/pixodrome-nouveau" install
checks "the service is there" yes
echo "# older" >> "$copies/pixodrome-driver-module"; checks "a copy from another version is to renew" no
"$here/system/pixodrome-nouveau" install
echo "# older" >> "$unit"; checks "so is the service" no
rm "$PIXODROME_ROOT/services"; "$here/system/pixodrome-nouveau" install
[[ $(cat "$PIXODROME_ROOT/services") == "enable pixodrome-nouveau.service" ]] || fail "not enabled"
for script in pixodrome-nouveau pixodrome-driver-module; do
    cmp "$here/system/$script" "$copies/$script" || fail "$script is not copied"
done
for line in "After=akmods.service akmods@%v.service systemd-modules-load.service" Before=display-manager.service \
    WantedBy=graphical.target 'ConditionPathExists=!/sys/module/nvidia'; do
    grep -qxF "$line" "$unit" || fail "the service has no $line"
done
echo "ok   installs the service, between akmods and the login screen"

card 0x10de; driver nvidia-driver 620.85.02
starts "the module is missing" nouveau
grep -q 'nouveau takes its place' "$PIXODROME_ROOT/messages" || fail "says nothing"
starts "the module is loaded" "" nvidia
module $kernel 620.85.02
starts "akmods has just built it" nvidia
touch "$PIXODROME_ROOT/refused-nvidia"
starts "it cannot be loaded" "nvidia nouveau"
touch "$PIXODROME_ROOT/refused-nouveau"; rm -rf "$PIXODROME_ROOT/sys/module"
! bash "$copies/pixodrome-nouveau" start 2> "$PIXODROME_ROOT/messages" || fail "succeeds without any driver"
grep -q 'could not take its place' "$PIXODROME_ROOT/messages" || fail "says nothing"
if grep -q 'nouveau takes its place' "$PIXODROME_ROOT/messages"; then fail "says that nouveau took its place"; fi
echo "ok   nouveau cannot be loaded either: says so"
rm "$PIXODROME_ROOT/refused-nouveau"
rm "$PIXODROME_ROOT/refused-nvidia"
module $kernel 610.10
starts "the module of another version" nouveau
driver nvidia-driver-580xx 580.196.07
starts "the driver for older cards" nouveau

mkdir -p "$PIXODROME_ROOT/var/lib/pixodrome"; touch "$PIXODROME_ROOT/var/lib/pixodrome/nvidia-signed"
driver nvidia-driver 620.85.02
no_module $kernel
starts "the signed driver, on another kernel" nouveau
module $kernel 620.85.02 "ublue kernel"
starts "the signed driver, on its kernel" nvidia
rm "$PIXODROME_ROOT/var/lib/pixodrome/nvidia-signed"
no_module $kernel

card 0x1002
starts "without an NVIDIA card" ""
[[ -e $unit ]] || fail "the service is gone with the card"
card 0x10de
cp "$PIXODROME_ROOT/bin/rpm" "$PIXODROME_ROOT/rpm"; fake rpm 'exit 1'
if bash "$copies/pixodrome-nouveau" start 2> /dev/null; then fail "succeeds without an answer of rpm"; fi
[[ -e $unit ]] || fail "the service is gone without an answer of rpm"
echo "ok   without an answer of rpm, it stays"
mv "$PIXODROME_ROOT/rpm" "$PIXODROME_ROOT/bin/rpm"

driver
starts "without a driver" ""
[[ ! -e $unit && ! -e $copies ]] || fail "something stays without the driver"
[[ $(tail -n 1 "$PIXODROME_ROOT/services") == "disable pixodrome-nouveau.service" ]] || fail "not disabled"
echo "ok   it goes with the driver"
