#!/usr/bin/bash
# Tests the default kernel with Secure Boot on, in a fake root: never a kernel that this computer
# would refuse, nor one whose NVIDIA driver it would refuse as long as another one can be used.
# What does not depend on the signatures is in driver-default.sh and fedora-default.sh. Real
# signatures and the real grubby: the case signed_default of tests/containers/leftovers.sh.
set -eu
here="$(cd "$(dirname "$0")/.." && pwd)"
export PIXODROME_ROOT; PIXODROME_ROOT="$(mktemp -d)"
trap 'rm -rf "${PIXODROME_ROOT:?}"' EXIT
# shellcheck source=tests/fake-nvidia
. "$here/tests/fake-nvidia"
# shellcheck source=tests/fake-firmware
. "$here/tests/fake-firmware"
fake_akmods_units
fake_grubby
fake pgrep 'exit 1'
# It always succeeds, even when it builds nothing.
fake akmods 'exit 0'
export PATH="$PIXODROME_ROOT/bin:$PATH"
hooks="$PIXODROME_ROOT/etc/kernel/install.d" actions="$PIXODROME_ROOT/etc/dnf/libdnf5-plugins/actions.d"
script="$here/system/pixodrome-default-kernel" said="$PIXODROME_ROOT/said"
old=7.3.9-300.fc45.x86_64 new=7.3.10-300.fc45.x86_64 newest=7.4.0-300.fc45.x86_64
cachyos=7.4.0-3.cachyos1.fc45.x86_64

create_key fedora-ca
create_certified_key fedora fedora-ca
create_key local
create_key other

is() { if [[ $2 == "$3" ]]; then echo "ok   $1"; else echo "FAIL $1: expected '$3', got '$2'. $(cat "$said")"; exit 1; fi; }
starts() { is "$1" "$(cat "$default")" "/boot/vmlinuz-$2"; }
says() { is "and says: $1" "$(grep -cF -- "$1" "$said")" 1; }
# A kernel comes, signed by this key or by nothing, and Fedora makes it the default one.
arrives() { kernel "$1"; signed_by ${2:+"$2"} > "$PIXODROME_ROOT/boot/vmlinuz-$1"; }
# Then the rule of the driver, as kernel-install runs it, or the one of a choice.
follows() { "$hooks/pixodrome-default-kernel" "${@:-driver}" add 2> "$said"; }
result() { if "$script" "$@" 2> "$said"; then echo succeeds; else echo fails; fi; }
# Secure Boot is on, this list of shim, an NVIDIA card with its driver, and no kernel yet.
computer() {
    rm -rf "${PIXODROME_ROOT:?}"/{boot,lib,etc,var,sys}
    mkdir -p "$PIXODROME_ROOT/"{boot,etc/default}
    echo GRUB_DEFAULT=saved > "$PIXODROME_ROOT/etc/default/grub"
    card 0x10de; driver nvidia-driver 620.85.02
    firmware 1; trust "$mok" "$@"
    "$script" install
}

# Without any choice of a kernel.
computer fedora-ca local
arrives $old fedora; module $old 620.85.02 local
arrives $new; module $new 620.85.02 local; follows
starts "a kernel without a signature does not take the place" $old
says "Secure Boot refuses the kernel $new"
arrives $new other; follows
starts "nor one signed by a key that nothing trusts" $old
arrives $new fedora; module $new 620.85.02 other; follows
starts "nor one whose driver is signed by such a key" $old
says "Secure Boot refuses the NVIDIA driver of the kernel $new"
module $new 620.85.02 local; follows
starts "it takes its place once all is accepted" $new
arrives $cachyos; module $cachyos 620.85.02 local; follows
starts "a kernel of CachyOS without a signature" $new
arrives $cachyos local; follows
starts "a kernel of CachyOS signed by the key of this computer" $cachyos

# The newest one is tried again while an older one is kept: only what is accepted ends that.
computer fedora-ca local
arrives $old fedora; module $old 620.85.02 local
arrives $new fedora; result set $old $new > /dev/null
starts "an older kernel is kept" $old
module $new 620.85.02 other; follows
starts "the driver was built for the newest one, but is refused: it stays" $old
is "and the newest one goes on waiting" "$(cat "$PIXODROME_ROOT/var/lib/pixodrome/waiting-kernel")" "$new $old"
module $new 620.85.02 local; follows
starts "the driver is accepted" $new
is "and nothing waits any more" "$(cat "$PIXODROME_ROOT/var/lib/pixodrome/waiting-kernel" 2> /dev/null)" ""

# No kernel counts: one that starts comes before one that does not.
computer fedora-ca
arrives $old fedora; module $old 620.85.02 local
arrives $new fedora; module $new 620.85.02 local
arrives $cachyos; module $cachyos 620.85.02 local; follows
starts "without any driver that is accepted, a kernel that starts" $new
says "Secure Boot refuses the kernel $cachyos"
arrives $newest; module $newest 620.85.02 local; follows
starts "the same with a kernel of Fedora that lost its signature" $new
arrives $newest fedora; no_module $newest; follows
starts "the last one, if none has a driver that is accepted" $newest
is "akmods builds its module at the next start" "$(units)" "akmods@$newest.service"
computer
arrives $old fedora; module $old 620.85.02 local
arrives $new fedora; follows
starts "nothing is accepted: nothing changes" $new
says "the default kernel stays as it is"

# The key of the driver is requested: the kernel that has this driver waits for the MOK screen.
computer fedora-ca
arrives $old fedora; module $old 620.85.02 local
arrives $new fedora
trust "MokNew-$shim" local; follows
starts "a key that waits for the MOK screen" $old
says "waits for its key"
trust "$mok" fedora-ca local; rm "$variables/MokNew-$shim"; follows
starts "then once it is enrolled" $old
module $new 620.85.02 local; follows
starts "until the last one has its module" $new

# A personal key that the firmware already has.
computer fedora-ca; trust "$db" local
arrives $old fedora; module $old 620.85.02 local
arrives $cachyos local; module $cachyos 620.85.02 local; follows
starts "the kernel of CachyOS refuses the driver that this key signed" $old
card 0x1002; touch "$actions/cachy-default.actions"
arrives $new fedora
is "without an NVIDIA card, on request" "$(result cachyos refresh)" succeeds
starts "the kernel that a personal key signed" $cachyos

# The local key signs the kernel and the driver: the kernel of CachyOS becomes the default one, of
# the current series and of the series 580.
lts=6.18.70-1.cachylts1.fc45.x86_64
for case in "nvidia-driver 620.85.02 $cachyos" "nvidia-driver-580xx 580.196.11 $lts"; do
    read -r package version kernel <<< "$case"
    computer fedora-ca local; driver "$package" "$version"
    arrives $old fedora; module $old "$version" local
    arrives "$kernel" local; module "$kernel" "$version" local
    echo "/boot/vmlinuz-$old" > "$default"
    is "$package: CachyOS on request, with the local key" "$(result cachyos refresh)" succeeds
    starts "$package: CachyOS" "$kernel"
    trust "$mok" fedora-ca; trust "$db" local
    is "$package: with a key that only the firmware has" "$(result cachyos refresh)" fails
    starts "$package: the kernel of Fedora, which takes this key" $old
    says "only take a key confirmed on the MOK screen"
done

# The personal key of an older Pixodrome signed the driver, then the local key came: the kernel of
# CachyOS refuses this driver, that akmods can build and sign again.
create_key personal
# shellcheck disable=SC2016
fake akmods 'echo "$*" >> "$PIXODROME_ROOT/akmods-calls"
[[ " $* " != *" --rebuild "* ]] || echo "620.85.02 $(< "$PIXODROME_ROOT/akmods-key")" > "$PIXODROME_ROOT/lib/modules/${*: -1}/nvidia"'
calls() { cat "$PIXODROME_ROOT/akmods-calls" 2> /dev/null || echo none; rm -f "$PIXODROME_ROOT/akmods-calls"; }
former() {
    computer fedora-ca "$@"; trust "$db" personal
    arrives $old fedora; module $old 620.85.02 personal
    arrives $cachyos local; module $cachyos 620.85.02 personal
    mkdir -p "$PIXODROME_ROOT/var/lib/pixodrome"; cp "$PIXODROME_ROOT/keys/local.der" "$PIXODROME_ROOT/var/lib/pixodrome/local-key.der"
    echo "/boot/vmlinuz-$old" > "$default"; echo local > "$PIXODROME_ROOT/akmods-key"; calls > /dev/null
}
former local; follows cachyos
starts "an update does not build it again" $old
is "akmods does nothing then" "$(calls)" none
is "on request, the driver of the personal key is built again" "$(result cachyos refresh)" succeeds
starts "the kernel of CachyOS, which accepts it now" $cachyos
is "for this kernel only" "$(calls)" "--force --rebuild --kernels $cachyos"
is "once accepted, it is not built again" "$(result cachyos refresh; calls)" "succeeds
none"
former; is "the local key is not enrolled" "$(result cachyos refresh)" fails
starts "the kernel of Fedora, which takes the personal key" $old
is "a build would lose the driver: there is none" "$(calls)" none
former local; echo other > "$PIXODROME_ROOT/akmods-key"
is "the new build is refused too" "$(result cachyos refresh)" fails
starts "the kernel of Fedora" $old
fake akmods 'exit 0'

computer fedora-ca; trust "$db" local; card 0x1002; touch "$actions/cachy-default.actions"
arrives $cachyos local; arrives $new fedora; echo "/boot/vmlinuz-$cachyos" > "$default"

# The choices of the user, without an NVIDIA card.
arrives 7.4.1-3.cachyos1.fc45.x86_64; follows cachyos
starts "CachyOS: an update without a signature waits" $cachyos
says "Secure Boot refuses the kernel 7.4.1-3.cachyos1.fc45.x86_64"
rm "$variables/$db"; echo "/boot/vmlinuz-$cachyos" > "$default"; follows cachyos
starts "CachyOS: without its key, the kernel of Fedora" $new
echo "/boot/vmlinuz-$cachyos" > "$default"
is "CachyOS: on request, this is a failure" "$(result cachyos refresh)" fails
starts "CachyOS: which leaves a kernel that starts" $new
arrives $newest; follows fedora
starts "Fedora: only a kernel that starts" $new
echo "/boot/vmlinuz-$cachyos" > "$default"
is "Fedora: on request" "$(result fedora refresh)" succeeds
starts "Fedora: the same" $new

# Without any choice, whatever the card: the CachyOS kernels bring this rule before them.
# Here, Pixodrome installed no driver.
second=7.4.1-3.cachyos1.fc45.x86_64
for case in "0x1002" "0x10de" "0x10de akmod-nvidia 620.85.02"; do
    read -r maker package <<< "$case"
    computer fedora-ca local; card "$maker"; driver "$package"
    comes() { arrives "$@"; "$hooks/98-pixodrome-driver-default.install" add "$1" 2> "$said"; }
    comes $old fedora; comes $cachyos
    starts "$case: a kernel of CachyOS that could not be signed" $old
    says "Secure Boot refuses the kernel $cachyos"
    comes $cachyos local
    starts "$case: once it is signed" $cachyos
    comes $second
    starts "$case: its next version, not signed either" $cachyos
    comes $new fedora
    starts "$case: the last kernel of Fedora, as without Pixodrome" $new
    firmware 0; comes $second
    starts "$case: nothing is refused with Secure Boot off" $second
    firmware 1; comes $second
    trust "$mok" fedora-ca; echo "/boot/vmlinuz-$cachyos" > "$default"; "$hooks/98-pixodrome-driver-default.install" remove $second 2> "$said"
    starts "$case: the key is gone" $new
done
driver
# On request, with a driver that is refused: the kernel starts, and that is what the user asks.
computer fedora-ca
arrives $old fedora; module $old 620.85.02 local
arrives $cachyos
is "Fedora: with a driver that is refused" "$(result fedora refresh)" succeeds
starts "Fedora: it takes the place of a kernel that does not start" $old
says "nouveau"
arrives $new fedora; no_module $old; echo "/boot/vmlinuz-$old" > "$default"
is "Fedora: no module at all, and the present one starts: a failure, as without Secure Boot" "$(result fedora refresh)" fails
starts "Fedora: and nothing changes" $old
echo "/boot/vmlinuz-$cachyos" > "$default"
is "Fedora: no module at all, and the present one does not start" "$(result fedora refresh)" succeeds
starts "Fedora: the last one" $new

# The signed driver: its key was not confirmed on the MOK screen.
computer fedora-ca; mkdir -p "$PIXODROME_ROOT/var/lib/pixodrome"; touch "$PIXODROME_ROOT/var/lib/pixodrome/nvidia-signed"
create_key "ublue kernel"
arrives $old fedora; module $old 620.85.02 "ublue kernel"
arrives $cachyos; follows
starts "signed driver: a kernel that starts all the same" $old
trust "$mok" fedora-ca "ublue kernel"; arrives $new fedora; follows
starts "signed driver: with its key, only its kernel" $old

# The kernel that pixodrome-driver-kernel chose.
computer fedora-ca local
arrives $old fedora; arrives $new
is "a kernel without a signature cannot be set" "$(result set $new)" fails
says "Secure Boot refuses the kernel $new"
is "a signed one can" "$(result set $old)" succeeds
starts "the one of the driver" $old

# The same for one that has just come for the driver, and that Fedora made the default one.
computer fedora-ca local
arrives $new fedora; arrives $old
is "an older one without a signature" "$(result set $old $new)" fails
starts "the one in use takes its place back" $new
arrives $old fedora; module $old 620.85.02 local
is "an older one that is accepted" "$(result set $old $new)" succeeds
starts "it stays" $old
is "and the one in use waits" "$(cat "$PIXODROME_ROOT/var/lib/pixodrome/waiting-kernel")" "$new $old"

# In Setup Mode, the factory keys come back: what only starts without them loses its place now.
computer fedora-ca; firmware 0 1; card 0x1002; touch "$actions/cachy-default.actions"
arrives $new fedora; arrives $cachyos; follows cachyos
starts "Setup Mode: a kernel of CachyOS without a signature" $new
trust "$db" local; arrives $cachyos local; follows cachyos
starts "Setup Mode: nor with a personal key, which the factory keys erase" $new
is "Setup Mode: on request, this is a failure" "$(result cachyos refresh)" fails
trust "$mok" fedora-ca local; follows cachyos
starts "Setup Mode: with the local key" $cachyos
firmware 1; rm "$variables/$db"; follows cachyos
starts "and once the factory keys are back" $cachyos

# What cannot be read is not a refusal: nothing changes, and the reason is told.
unread() { starts "$1: nothing changes" "$2"; says "the default kernel stays as it is"; says "cannot be read"; }
for name in "SecureBoot-$vendor" "$mok"; do
    computer fedora-ca local
    arrives $old fedora; module $old 620.85.02 local
    arrives $new; : > "$variables/$name"
    for choice in driver fedora cachyos; do follows $choice; unread "$choice, ${name%%-*}" $new; done
    is "on request, ${name%%-*}: a failure" "$(result fedora refresh)" fails
    unread "on request, ${name%%-*}" $new
    is "for a driver, ${name%%-*}: a failure" "$(result set $old)" fails
    unread "for a driver, ${name%%-*}" $new
done
computer fedora-ca local
arrives $old fedora; module $old 620.85.02 local
arrives $new fedora; module $new 620.85.02 unreadable; follows
unread "the signature of a module" $new
echo "/boot/vmlinuz-$old" > "$default"; follows
starts "which matters only if this kernel is needed" $old
