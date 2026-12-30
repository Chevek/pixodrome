#!/usr/bin/bash
# shellcheck disable=SC2016
# Tests for which kernel the NVIDIA driver is built, and which one becomes the default,
# in a fake root. The real tools are tried by the cases driver_kernel, kept_kernel_580xx and
# no_kernel_580xx of tests/containers/leftovers.sh.
set -eu
here="$(cd "$(dirname "$0")/.." && pwd)"
export PIXODROME_ROOT; PIXODROME_ROOT="$(mktemp -d)"
trap 'rm -rf "${PIXODROME_ROOT:?}"' EXIT
# shellcheck source=tests/fake-nvidia
. "$here/tests/fake-nvidia"
# shellcheck source=tests/fake-firmware
. "$here/tests/fake-firmware"
headers="$PIXODROME_ROOT/usr/src/kernels" plugins="$PIXODROME_ROOT/etc/kernel/install.d"
mkdir -p "$plugins" "$PIXODROME_ROOT/boot"
card 0x10de; driver nvidia-driver 620.85.02
fake uname 'echo 7.3.9-300.fc45.x86_64'
fake pgrep 'exit 1'
# As the real one, it succeeds even if it builds nothing.
fake akmods '[[ ! -e $PIXODROME_ROOT/broken ]] || exit 0
read -r _ version < "$PIXODROME_ROOT/driver"
# The real one of the series 580 fails for the kernels 7.4.
[[ $version != 580.* || $2 != 7.4.* ]] || exit 0
echo "built $2" | tee -a "$PIXODROME_ROOT/done"
mkdir -p "$PIXODROME_ROOT/lib/modules/$2"; echo "$version akmods" > "$PIXODROME_ROOT/lib/modules/$2/nvidia"'
fake grubby 'case $1 in
    --default-kernel) sed -n "s#^default #/boot/vmlinuz-#p" "$PIXODROME_ROOT/done" ;;
    *) echo "default ${1##*/vmlinuz-}" | tee -a "$PIXODROME_ROOT/done" ;;
esac'
export PATH="$PIXODROME_ROOT/bin:$PATH"
# The other scripts, with two fake ones. The real build is that of module-build.sh: here, it
# fails for the kernels in the file "refuses". The real search is that of fedora-kernel.sh.
scripts="$PIXODROME_ROOT/libexec"; mkdir "$scripts"
export system="$here/system"
cp "$here"/system/pixodrome-{driver-kernel,driver-module,unfinished-driver,build-place,default-kernel,signatures} "$scripts/"
cat > "$scripts/pixodrome-module-build" <<'END'
#!/usr/bin/bash
echo "module $*" >> "$PIXODROME_ROOT/done"
case $1 in
    fetch) [[ ! -e $PIXODROME_ROOT/offline ]] || exit 1; echo 630.1 ;;
    build) echo "Still building"; [[ ! -e $PIXODROME_ROOT/no-space ]] || exit 28; [[ ! -e $PIXODROME_ROOT/broken ]] && ! grep -qsxF "$2" "$PIXODROME_ROOT/refuses" ;;
    headers) echo "Complete!" ;;
    built) echo "/work/$2.rpm" ;;
esac
END
cat > "$scripts/pixodrome-fedora-kernel" <<'END'
#!/usr/bin/bash
case $1 in
    latest | archived) cat "$PIXODROME_ROOT/$1" 2> /dev/null ;;
    options) echo "--for=$2" ;;
    packages) echo "kernel-$2" ;;
    room) exec "$system/pixodrome-fedora-kernel" room ;;
esac
END
chmod +x "$scripts"/*
# A kernel comes with its headers, its startup image, and the module given with it.
fake dnf 'echo "$*" | tee -a "$PIXODROME_ROOT/done"
[[ ! -e $PIXODROME_ROOT/fails ]] || exit 1
read -r _ version < "$PIXODROME_ROOT/driver"
for word; do
    [[ $word == kernel-[0-9]* ]] || continue
    kernel="${word#kernel-}"
    mkdir -p "$PIXODROME_ROOT"/{boot,usr/src/kernels/$kernel,lib/modules/$kernel}
    cp "$PIXODROME_ROOT/of-fedora" "$PIXODROME_ROOT/boot/vmlinuz-$kernel"
    touch "$PIXODROME_ROOT/lib/modules/$kernel/vmlinuz"
    [[ -e $PIXODROME_ROOT/full ]] || touch "$PIXODROME_ROOT/boot/initramfs-$kernel.img"
    echo "$version akmods" > "$PIXODROME_ROOT/lib/modules/$kernel/nvidia"
done'

fake kernel-install 'echo "kernel-install $*" >> "$PIXODROME_ROOT/done"; touch "$PIXODROME_ROOT/boot/initramfs-$2.img"'
# The room of /boot, in MiB, where the startup images take 40 MiB.
export free=2000
# And that of /tmp and of the disk, where the driver is built.
export free_tmp=9000 free_disk=9000
fake df 'echo Avail; case "${*: -1}" in /tmp) free=$free_tmp ;; /var/tmp) free=$free_disk ;; esac; echo $((free * 1024 * 1024))'
fake unshare 'echo "on the disk" >> "$PIXODROME_ROOT/done"; while [[ $1 != bash ]]; do shift; done; exec "${@:6}"'

# A kernel that is there, with its headers. Those of Fedora have the signature of this file.
create_key fedora-ca -addext subjectKeyIdentifier=b280c7ae6b884e0f4d2a0d8724c25eaf6c65c326
create_certified_key fedora fedora-ca
signed_by fedora > "$PIXODROME_ROOT/of-fedora"
installed() {
    mkdir -p "$headers/$1" "$PIXODROME_ROOT/lib/modules/$1" "$PIXODROME_ROOT/boot"
    if [[ $1 == *cachy* ]]; then signed_by; else cat "$PIXODROME_ROOT/of-fedora"; fi > "$PIXODROME_ROOT/boot/vmlinuz-$1"
    truncate -s 40M "$PIXODROME_ROOT/boot/initramfs-$1.img"; touch "$PIXODROME_ROOT/lib/modules/$1/vmlinuz"
}

fedora=7.3.10-300.fc45.x86_64 cachyos=7.4.0-3.cachyos1.fc45.x86_64
# What the script writes, then what it has done, with these headers.
expect() {
    local answer what="$1" wanted="$2" done="$3"; shift 3
    rm -rf "${headers:?}" "${PIXODROME_ROOT:?}"/{lib,var} "$PIXODROME_ROOT/done"; mkdir -p "$headers"; touch "$PIXODROME_ROOT/done"
    rm -rf "${PIXODROME_ROOT:?}/boot"
    for kernel in "$@"; do installed "$kernel"; done
    answer="$("$scripts/pixodrome-driver-kernel" 2> "$PIXODROME_ROOT/errors")" || answer=failed
    [[ $answer == "$wanted" ]] || { echo "FAIL $what: expected $wanted, got $answer"; exit 1; }
    [[ $(paste -sd , "$PIXODROME_ROOT/done") == "$done" ]] ||
        { echo "FAIL $what: expected $done, did $(paste -sd , "$PIXODROME_ROOT/done")"; exit 1; }
    echo "ok   $what"
}
# Whether the kernel that counts has the driver, with what the last call has left.
check() {
    local answer=yes before after
    before="$(find "$PIXODROME_ROOT" | sort)"
    "$scripts/pixodrome-driver-kernel" check > /dev/null 2>&1 || answer=no
    after="$(find "$PIXODROME_ROOT" | sort)"
    [[ $answer == "$2" && $before == "$after" ]] || { echo "FAIL $1: expected $2, got $answer"; exit 1; }
    echo "ok   $1"
}

expect "without UEFI, the newest" "$cachyos" "built $cachyos,default $cachyos" "$fedora" "$cachyos"
firmware 0
in_use=7.3.9-300.fc45.x86_64
expect "the kernel in use has its headers" $in_use "built $in_use" $in_use "$cachyos"
check "it has the driver" yes
no_module $in_use
check "its driver is gone" no
rm -r "${headers:?}/$in_use"
check "its headers too: another kernel would have to have the driver" no
module "$cachyos" 620.85.02
check "another kernel has it, but nothing makes it start by default" no
no_module "$cachyos"; installed $in_use
module "$cachyos" 620.85.02
check "another kernel has it, but it can be built for the one in use" no
expect "without Secure Boot, the newest" "$cachyos" "built $cachyos,default $cachyos" "$fedora" "$cachyos"
check "before the restart, the kernel that will start has the driver" yes
fake uname 'echo 7.3.8-300.fc45.x86_64'
check "that choice was made for another kernel" no
fake uname 'echo 7.3.9-300.fc45.x86_64'
no_module "$cachyos"
check "none has it" no
module $in_use 620.85.02
check "the kernel in use has it, without its headers" yes
new=7.3.11-300.fc45.x86_64
# What gets a kernel of Fedora that is not there: its headers, the module, then the rest.
got() { echo "module headers $1,module build $1,module built $1,install -y --for=$1 /work/$1.rpm kernel-$1,default $1"; }
echo $new > "$PIXODROME_ROOT/latest"
expect "no headers at all: the newest one of Fedora" $new "module fetch installed,$(got $new),module copied"
check "it will start, with its driver" yes
rm "$PIXODROME_ROOT/latest"
expect "nor any answer" failed ""
check "neither headers nor driver" no
touch "$PIXODROME_ROOT/broken"
expect "a kernel without the driver does not become the default one" failed "" "$cachyos"
expect "the driver cannot be built for the kernel in use" failed "" $in_use
check "no other kernel has it" no
rm "$PIXODROME_ROOT/broken"

# The series 580: another kernel takes the place of the one for which it cannot be built.
driver nvidia-driver-580xx 580.196.11
fake uname "echo $cachyos"
lts=6.18.70-1.cachylts1.fc45.x86_64
expect "580: the kernel of Fedora, once the one in use has failed" "$fedora" "built $fedora,default $fedora" "$fedora" "$cachyos"
check "580: there is nothing left to repair" yes
driver nvidia-driver-580xx 580.200.01
check "580: until the driver changes" no
driver nvidia-driver-580xx 580.196.11
no_module "$fedora"
check "580: or until no kernel has it" no
expect "580: the LTS kernel first" $lts "built $lts,default $lts" "$fedora" "$cachyos" $lts
echo $new > "$PIXODROME_ROOT/latest"
expect "580: with CachyOS alone, the newest one of Fedora" $new "module fetch installed,$(got $new),module copied" "$cachyos"
check "580: before the restart, there is nothing left to repair" yes

# The kernel that is kept: no recent one has the driver, and the archive of Fedora is the last
# resort. What fails leaves nothing, and is not tried again.
recent=7.4.2-300.fc45.x86_64 last=7.4.3-300.fc45.x86_64 older=7.3.12-300.fc45.x86_64 oldest=7.2.15-300.fc45.x86_64
dropped() { echo "module headers $1,module build $1,module drop $1"; }
echo $last > "$PIXODROME_ROOT/latest"; printf '%s\n' $older $oldest > "$PIXODROME_ROOT/archived"
echo $last > "$PIXODROME_ROOT/refuses"
fake uname "echo $recent"
expect "580: the last one before the kernels 7.4, from the archive" $older \
    "module fetch installed,$(dropped $last),$(got $older),module copied" $recent "$cachyos"
is_noted() { [[ $(cat "$PIXODROME_ROOT/var/lib/pixodrome/$1") == "$2" ]] || { echo "FAIL $1"; cat "$PIXODROME_ROOT/var/lib/pixodrome/$1"; exit 1; }; echo "ok   noted in $1"; }
is_noted driver-not-built "$recent 580.196.11
$cachyos 580.196.11
$last 580.196.11"
is_noted driver-kernel "$recent $older"
check "580: before the restart, the kernel that is kept has the driver" yes
fake uname "echo $older"
check "580: after it too" yes
fake uname "echo $recent"
echo $older >> "$PIXODROME_ROOT/refuses"
expect "580: the branch before it" $oldest \
    "module fetch installed,$(dropped $last),$(dropped $older),$(got $oldest),module copied" $recent
echo $oldest >> "$PIXODROME_ROOT/refuses"
expect "580: no kernel at all, after two tries" failed \
    "module fetch installed,$(dropped $last),$(dropped $older),$(dropped $oldest),module copied" $recent
grep -qF "nor for the older ones tried from its archive" "$PIXODROME_ROOT/errors" || { cat "$PIXODROME_ROOT/errors"; exit 1; }
: > "$PIXODROME_ROOT/done"
"$scripts/pixodrome-driver-kernel" > /dev/null 2>&1 && exit 1
[[ ! -s $PIXODROME_ROOT/done ]] || { echo "FAIL tried again: $(cat "$PIXODROME_ROOT/done")"; exit 1; }
echo "ok   580: the same call builds nothing again"
echo $last > "$PIXODROME_ROOT/refuses"
# What cannot be installed is no reason to download another one, which takes as much room.
touch "$PIXODROME_ROOT/fails"
expect "580: a kernel that cannot be downloaded leaves no headers, and nothing by default" failed \
    "module fetch installed,$(dropped $last),module headers $older,module build $older,module built $older,install -y --for=$older /work/$older.rpm kernel-$older,module drop $older,module copied" $recent
rm "$PIXODROME_ROOT/fails"; touch "$PIXODROME_ROOT/full"
expect "580: without its startup image, it is not the default one" failed \
    "module fetch installed,$(dropped $last),$(got $older | sed 's/,default.*//'),module drop $older,module copied" $recent
grep -qF "sudo dnf remove kernel-core-$older" "$PIXODROME_ROOT/errors" || { cat "$PIXODROME_ROOT/errors"; exit 1; }
rm "$PIXODROME_ROOT/full"
: > "$PIXODROME_ROOT/done"
[[ $("$scripts/pixodrome-driver-kernel" 2> /dev/null) == "$older" ]] || { echo "FAIL once there is room"; exit 1; }
is_done() { [[ $(paste -sd , "$PIXODROME_ROOT/done") == "$2" ]] || { echo "FAIL $1: $(paste -sd , "$PIXODROME_ROOT/done")"; exit 1; }; echo "ok   $1"; }
is_done "580: once there is room, it gets its startup image" "module fetch installed,module headers $older,module build $older,kernel-install add $older /lib/modules/$older/vmlinuz,$(got $older | cut -d, -f3-),module copied"
free=60
expect "580: without enough room for its startup image, nothing comes" failed "" $recent
grep -qF "60 MiB" "$PIXODROME_ROOT/errors" || { cat "$PIXODROME_ROOT/errors"; exit 1; }
free=2000
rm "$PIXODROME_ROOT/archived"
expect "580: the archive does not answer" failed "module fetch installed,$(dropped $last),module copied" $recent
rm "$PIXODROME_ROOT/refuses"; echo $new > "$PIXODROME_ROOT/latest"
fake uname "echo $cachyos"
fake uname 'echo 7.3.9-300.fc45.x86_64'
expect "580: the same order on a kernel without its headers" $lts "built $lts,default $lts" "$fedora" "$cachyos" $lts
fake uname "echo $cachyos"
driver nvidia-driver 620.85.02
expect "the current series: the kernel in use" "$cachyos" "built $cachyos" "$fedora" "$cachyos" $lts
fake uname 'echo 7.3.9-300.fc45.x86_64'
expect "the current series: the newest" "$cachyos" "built $cachyos,default $cachyos" "$fedora" "$cachyos" $lts

touch "$plugins/98-pixodrome-fedora-default.install"
expect "the kernel of Fedora is kept by default" "$fedora" "built $fedora,default $fedora" "$fedora" "$cachyos"
rm "$plugins/98-pixodrome-fedora-default.install"
firmware 1; trust "$mok" fedora-ca
expect "Secure Boot: the newest one of Fedora" "$fedora" "built $fedora,default $fedora" "$fedora" "$cachyos"
expect "Secure Boot: only CachyOS" $new "module fetch installed,$(got $new),module copied" "$cachyos"
signed_by > "$PIXODROME_ROOT/of-fedora"
expect "Secure Boot: nothing is built for a kernel that it refuses, nor made the default one" failed "module fetch installed,$(got $new | sed 's/,default.*//'),module drop $new,module copied" "$fedora" "$cachyos"
signed_by fedora > "$PIXODROME_ROOT/of-fedora"
trust "$mok" fedora
expect "Secure Boot: without the key of Fedora, no kernel of Fedora comes" failed "" "$cachyos"
trust "$mok" fedora-ca; : > "$variables/SecureBoot-$vendor"
expect "Secure Boot, without an answer: the default kernel does not move, and nothing comes" failed "" "$fedora" "$cachyos"
firmware 1

# With the local key, a kernel of CachyOS that it signed counts too: of the current series the
# newest (GCC), of the series 580 the LTS one. Not with a key that is only requested, nor with one
# that only the firmware has, which this kernel refuses for a module.
create_key local
mkdir -p "$PIXODROME_ROOT/etc/pki/akmods/certs"; cp "$keys/local.der" "$PIXODROME_ROOT/etc/pki/akmods/certs/public_key.der"
installed() {
    mkdir -p "$headers/$1" "$PIXODROME_ROOT/lib/modules/$1" "$PIXODROME_ROOT/boot"
    if [[ $1 == *cachy* ]]; then signed_by $signer; else cat "$PIXODROME_ROOT/of-fedora"; fi > "$PIXODROME_ROOT/boot/vmlinuz-$1"
    truncate -s 40M "$PIXODROME_ROOT/boot/initramfs-$1.img"; touch "$PIXODROME_ROOT/lib/modules/$1/vmlinuz"
}
without_headers=7.3.9-300.fc45.x86_64
for case in "nvidia-driver 620.85.02 $cachyos" "nvidia-driver-580xx 580.196.11 $lts"; do
    read -r package version kernel <<< "$case"
    driver "$package" "$version"; fake uname "echo $without_headers"
    signer=local
    trust "$mok" fedora-ca local
    expect "$package, the local key is enrolled: CachyOS" "$kernel" "built $kernel,default $kernel" "$fedora" "$kernel"
    check "$package: before the restart, there is nothing left to repair" yes
    signer=""
    expect "$package, a kernel that nothing signed" "$fedora" "built $fedora,default $fedora" "$fedora" "$kernel"
    signer=local
    trust "$mok" fedora-ca; trust "MokNew-$shim" local
    expect "$package, the key is only requested" "$fedora" "built $fedora,default $fedora" "$fedora" "$kernel"
    rm "$variables/MokNew-$shim"; trust "$db" local
    expect "$package, a key that only the firmware has" "$fedora" "built $fedora,default $fedora" "$fedora" "$kernel"
    grep -qF "only take a key confirmed on the MOK screen" "$PIXODROME_ROOT/errors" || { cat "$PIXODROME_ROOT/errors"; exit 1; }
    fake uname "echo $kernel"
    expect "$package, the same with CachyOS in use" "$fedora" "built $fedora,default $fedora" "$fedora" "$kernel"
    check "$package: the kernel that will start has the driver" yes
    no_module "$fedora"
    check "$package: it has lost it" no
    rm "$variables/$db"; trust "$mok" fedora-ca local
    expect "$package, CachyOS in use, with the local key" "$kernel" "built $kernel" "$fedora" "$kernel"
    trust "$mok" fedora-ca
done
driver nvidia-driver 620.85.02; fake uname "echo $without_headers"; signer=""

touch "$PIXODROME_ROOT/offline"
expect "nothing can be downloaded" failed "module fetch installed,module copied" "$cachyos"
rm "$PIXODROME_ROOT/offline" "$PIXODROME_ROOT/latest"

# Another driver leaves: the module of the new one is built before.
fake dnf 'echo "$*" >> "$PIXODROME_ROOT/done"; [[ ! -e $PIXODROME_ROOT/fails ]] || exit 1
printf "%s\n" "nvidia-driver 630.1" "akmod-nvidia 630.1" > "$PIXODROME_ROOT/driver"'
# The code of the command, then what it did, with these headers. The old driver is the first argument.
replaces() {
    local what="$1" old="$2" wanted="$3" done="$4" code=0; shift 4
    rm -rf "${headers:?}" "${PIXODROME_ROOT:?}/"{lib,var,done}; mkdir -p "$headers"; : > "$PIXODROME_ROOT/done"
    read -ra old <<< "$old"; driver "${old[@]}"
    for kernel in "$@"; do installed "$kernel"; done
    [[ -n ${without:-} ]] || module "$1" "${old[1]:-1}"
    "$scripts/pixodrome-driver-kernel" replace current dnf "do" --action=install new > /dev/null 2>&1 || code=$?
    [[ $code == "$wanted" && $(paste -sd , "$PIXODROME_ROOT/done") == "$done" ]] ||
        { echo "FAIL $what: code $code, did $(paste -sd , "$PIXODROME_ROOT/done")"; exit 1; }
    echo "ok   $what"
}
mkdir -p "$PIXODROME_ROOT/boot"; card 0x10de; firmware 0
old_driver="nvidia-driver-580xx 580.196.11"
replaces "the module of the new driver comes with it" "$old_driver" 0 \
    "module fetch current,module build $in_use,module built $in_use,do --action=install /work/$in_use.rpm --action=install new,module copied" $in_use "$fedora"
echo "$in_use" > "$PIXODROME_ROOT/refuses"
replaces "it does not build for the kernel in use, but for another one" "$old_driver" 0 \
    "module fetch current,module build $in_use,module build $fedora,module built $fedora,do --action=install /work/$fedora.rpm --action=install new,module copied" $in_use "$fedora"
module "$fedora" 630.1; : > "$PIXODROME_ROOT/done"
[[ $("$scripts/pixodrome-driver-kernel" 2> /dev/null | tail -n 1) == "$fedora" && $(cat "$PIXODROME_ROOT/done") == "default $fedora" ]] ||
    { echo "FAIL then: $(cat "$PIXODROME_ROOT/done")"; exit 1; }
echo "ok   then this one becomes the default one, and nothing is built twice"
echo "$fedora" >> "$PIXODROME_ROOT/refuses"
replaces "it builds for no kernel: the old driver stays" "$old_driver" 1 \
    "module fetch current,module build $in_use,module build $fedora,module copied" $in_use "$fedora"
echo $older > "$PIXODROME_ROOT/latest"; echo $oldest > "$PIXODROME_ROOT/archived"; echo $older >> "$PIXODROME_ROOT/refuses"
replaces "an older kernel comes in the same transaction as the driver" "$old_driver" 0 \
    "module fetch current,module build $in_use,$(dropped $older),module headers $oldest,module build $oldest,module built $oldest,do --for=$oldest --action=install /work/$oldest.rpm kernel-$oldest --action=install new,module copied" $in_use
: > "$PIXODROME_ROOT/done"; installed $oldest; module $oldest 630.1
[[ $("$scripts/pixodrome-driver-kernel" 2> /dev/null) == "$oldest" && $(cat "$PIXODROME_ROOT/done") == "default $oldest" ]] ||
    { echo "FAIL then: $(cat "$PIXODROME_ROOT/done")"; exit 1; }
echo "ok   then it becomes the default one"
touch "$PIXODROME_ROOT/fails"
replaces "or not at all, with its headers" "$old_driver" 1 \
    "module fetch current,module build $in_use,$(dropped $older),module headers $oldest,module build $oldest,module built $oldest,do --for=$oldest --action=install /work/$oldest.rpm kernel-$oldest --action=install new,module drop $oldest,module copied" $in_use
rm "$PIXODROME_ROOT/"{fails,latest,archived}
touch "$PIXODROME_ROOT/offline"
replaces "nothing can be downloaded: the old driver stays" "$old_driver" 1 "module fetch current,module copied" $in_use
rm "$PIXODROME_ROOT/"{offline,refuses}
touch "$PIXODROME_ROOT/fails"
replaces "the transaction fails: nothing of the module stays" "$old_driver" 1 \
    "module fetch current,module build $in_use,module built $in_use,do --action=install /work/$in_use.rpm --action=install new,module copied" $in_use
rm "$PIXODROME_ROOT/fails"
replaces "no driver to lose" "" 0 "do --action=install new" $in_use
without=1 replaces "a driver that no kernel can use" "$old_driver" 0 "do --action=install new" $in_use
driver nvidia-driver 620.85.02; with_package akmod-nvidia 620.85.02; : > "$PIXODROME_ROOT/done"
"$scripts/pixodrome-driver-kernel" replace current dnf "do" --action=install new > /dev/null
[[ $(cat "$PIXODROME_ROOT/done") == "do --action=install new" ]] || { echo "FAIL the same driver"; exit 1; }
echo "ok   the same driver is only repaired"

# The package of the driver has akmods build its module in the background: it needs the space first.
free_tmp=800
replaces "without enough space in /tmp, everything that DNF starts builds on the disk" "" 0 "on the disk,do --action=install new" $in_use
replaces "a module built before needs nothing more" "$old_driver" 0 \
    "module fetch current,module build $in_use,module built $in_use,do --action=install /work/$in_use.rpm --action=install new,module copied" $in_use
free_disk=800
replaces "nor on the disk: nothing is downloaded" "$old_driver" 1 "" $in_use
replaces "nothing comes either without a driver to lose" "" 1 "" $in_use
driver nvidia-driver 620.85.02; with_package akmod-nvidia 620.85.02; module $in_use 620.85.02; : > "$PIXODROME_ROOT/done"
"$scripts/pixodrome-driver-kernel" replace current dnf "do" --action=install new
driver nvidia-driver 620.85.02
[[ $(cat "$PIXODROME_ROOT/done") == "do --action=install new" && $("$scripts/pixodrome-driver-kernel" 2> /dev/null) == "$in_use" ]] ||
    { echo "FAIL a driver that is there with its module"; exit 1; }
echo "ok   a driver that is there with its module needs no space"
expect "without the space, no other kernel is tried" failed "" $in_use "$fedora"
grep -qF "Not enough space to build the NVIDIA driver: it takes 900 MiB, and 800 MiB are free on the disk" "$PIXODROME_ROOT/errors" ||
    { cat "$PIXODROME_ROOT/errors"; exit 1; }
[[ ! -e $PIXODROME_ROOT/var/lib/pixodrome/driver-not-built ]] || { echo "FAIL it counts as a kernel that has no driver"; exit 1; }
free_disk=9000
[[ $("$scripts/pixodrome-driver-kernel" 2> /dev/null | tail -n 1) == "$in_use" ]] || { echo "FAIL once there is space"; exit 1; }
echo "ok   once there is space, it is tried again"
free_tmp=9000; touch "$PIXODROME_ROOT/no-space"
replaces "a module cut short: the old driver stays, and no other kernel is tried" "$old_driver" 1 \
    "module fetch current,module build $in_use,module drop $in_use,module copied" $in_use "$fedora"
rm "$PIXODROME_ROOT/no-space"

# akmods alone ran out of space for the last kernel, which waits while the one in use starts.
waits() {
    rm -rf "${headers:?}" "${PIXODROME_ROOT:?}/"{lib,var}; mkdir -p "$headers" "$PIXODROME_ROOT/var/lib/pixodrome" "$PIXODROME_ROOT/var/cache/akmods/nvidia"
    driver nvidia-driver 620.85.02
    installed $in_use; module $in_use 620.85.02; installed "$fedora"
    echo "$fedora $in_use" > "$PIXODROME_ROOT/var/lib/pixodrome/waiting-kernel"
    log="$PIXODROME_ROOT/var/cache/akmods/nvidia/620.85.02-1-for-$fedora.failed.log"
    echo "2026/12/29 akmodsbuild: ${1:-}" > "$log"; touch -d @1000 "$log"
}
finishes() {
    local code=0
    : > "$PIXODROME_ROOT/done"
    "$scripts/pixodrome-driver-kernel" > "$PIXODROME_ROOT/answer" 2> "$PIXODROME_ROOT/errors" || code=$?
    [[ $code == "$2" && $(cat "$PIXODROME_ROOT/answer") == "$in_use" && $(paste -sd , "$PIXODROME_ROOT/done") == "$3" ]] ||
        { echo "FAIL $1: code $code, did $(paste -sd , "$PIXODROME_ROOT/done")"; cat "$PIXODROME_ROOT/errors"; exit 1; }
    echo "ok   $1"
}
waits "error: unknown type name"
check "the driver does not compile for the last kernel: there is nothing to repair" yes
finishes "nor is it built again" 0 ""
free_tmp=800
waits "strip: No space left on device"
check "its build ran out of space: there is something to repair" no
finishes "it is built on the disk, after the kernel in use" 0 "on the disk,built $fedora"
check "then nothing is left to repair" yes
waits "strip: No space left on device"; free_disk=800
finishes "the disk is full too: this fails" 1 ""
grep -qF "it takes 900 MiB, and 800 MiB are free on the disk" "$PIXODROME_ROOT/errors" || { cat "$PIXODROME_ROOT/errors"; exit 1; }
check "and is still to repair" no
free_disk=9000; touch "$PIXODROME_ROOT/broken"
waits "strip: No space left on device"
finishes "with enough space, it does not compile: the kernel in use stays" 0 "on the disk"
is_noted driver-not-built "$fedora 620.85.02"
check "and this is no longer to repair" yes
rm "$PIXODROME_ROOT/broken"
