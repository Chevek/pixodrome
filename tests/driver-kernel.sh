#!/usr/bin/bash
# shellcheck disable=SC2016
# Tests for which kernel the NVIDIA driver is built, and which one becomes the default,
# in a fake root. The real tools are tried by the case driver_kernel of
# tests/containers/leftovers.sh.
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
fake dnf 'mkdir -p "$PIXODROME_ROOT/usr/src/kernels/7.3.11-300.fc45.x86_64"; echo "$*" | tee -a "$PIXODROME_ROOT/done"'
export PATH="$PIXODROME_ROOT/bin:$PATH"

fedora=7.3.10-300.fc45.x86_64 cachyos=7.4.0-3.cachyos1.fc45.x86_64
# What the script writes, then what it has done, with these headers. The kernels of Fedora are
# signed by the key $signed, or by none.
signed=""
expect() {
    local answer what="$1" wanted="$2" done="$3"; shift 3
    rm -rf "${headers:?}" "${PIXODROME_ROOT:?}"/{lib,var} "$PIXODROME_ROOT/done"; mkdir -p "$headers"; touch "$PIXODROME_ROOT/done"
    for kernel in "$@"; do mkdir "$headers/$kernel"; done
    for kernel in "$fedora" 7.3.11-300.fc45.x86_64; do signed_by ${signed:+"$signed"} > "$PIXODROME_ROOT/boot/vmlinuz-$kernel"; done
    signed_by > "$PIXODROME_ROOT/boot/vmlinuz-$cachyos"
    answer="$("$here/system/pixodrome-driver-kernel" 2> /dev/null)" || answer=failed
    [[ $answer == "$wanted" ]] || { echo "FAIL $what: expected $wanted, got $answer"; exit 1; }
    [[ $(paste -sd , "$PIXODROME_ROOT/done") == "$done" ]] ||
        { echo "FAIL $what: expected $done, did $(paste -sd , "$PIXODROME_ROOT/done")"; exit 1; }
    echo "ok   $what"
}
# Whether the kernel that counts has the driver, with what the last call has left.
check() {
    local answer=yes before after
    before="$(find "$PIXODROME_ROOT" | sort)"
    "$here/system/pixodrome-driver-kernel" check > /dev/null 2>&1 || answer=no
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
no_module "$cachyos"; mkdir "$headers/$in_use"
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
expect "no headers at all" failed ""
check "neither headers nor driver" no
touch "$PIXODROME_ROOT/broken"
expect "a kernel without the driver does not become the default one" failed "install -y kernel-devel-matched kernel-modules" "$cachyos"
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
expect "580: with the headers of CachyOS alone" 7.3.11-300.fc45.x86_64 \
    "install -y kernel-devel-matched kernel-modules,built 7.3.11-300.fc45.x86_64,default 7.3.11-300.fc45.x86_64" "$cachyos"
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
installed="install -y kernel-devel-matched kernel-modules,built 7.3.11-300.fc45.x86_64,default 7.3.11-300.fc45.x86_64"
create_key fedora
firmware 1; trust "$mok" fedora
signed=fedora
expect "Secure Boot: the newest one of Fedora" "$fedora" "built $fedora,default $fedora" "$fedora" "$cachyos"
expect "Secure Boot: only the headers of CachyOS" 7.3.11-300.fc45.x86_64 "$installed" "$cachyos"
signed=""
expect "Secure Boot: nothing is built for a kernel that it refuses" failed "" "$fedora" "$cachyos"
: > "$variables/SecureBoot-$vendor"; signed=fedora
expect "Secure Boot, without an answer: the default kernel does not move" failed "" "$fedora" "$cachyos"
firmware 1
fake dnf 'exit 1'
expect "the headers of Fedora cannot come" failed "" "$cachyos"

# Another driver leaves: the module of the new one is built before. The real build is that of
# module-build.sh; here, it fails for the kernels in the file "refuses".
fake dnf 'echo "$*" >> "$PIXODROME_ROOT/done"; [[ ! -e $PIXODROME_ROOT/fails ]] || exit 1
printf "%s\n" "nvidia-driver 630.1" "akmod-nvidia 630.1" > "$PIXODROME_ROOT/driver"'
scripts="$PIXODROME_ROOT/libexec"; mkdir "$scripts"
cp "$here"/system/pixodrome-{driver-kernel,driver-module,default-kernel,signatures} "$scripts/"
cat > "$scripts/pixodrome-module-build" <<'END'
#!/usr/bin/bash
echo "module $*" >> "$PIXODROME_ROOT/done"
case $1 in
    fetch) [[ ! -e $PIXODROME_ROOT/offline ]] || exit 1; echo 630.1 ;;
    build) ! grep -qsxF "$2" "$PIXODROME_ROOT/refuses" ;;
    built) echo "/work/$2.rpm" ;;
esac
END
chmod +x "$scripts/pixodrome-module-build"
# The code of the command, then what it did, with these headers. The old driver is the first argument.
replaces() {
    local what="$1" old="$2" wanted="$3" done="$4" code=0; shift 4
    rm -rf "${headers:?}" "${PIXODROME_ROOT:?}/"{lib,var,done}; mkdir -p "$headers"; : > "$PIXODROME_ROOT/done"
    read -ra old <<< "$old"; driver "${old[@]}"
    for kernel in "$@"; do mkdir "$headers/$kernel"; touch "$PIXODROME_ROOT/boot/vmlinuz-$kernel"; done
    [[ -n ${without:-} ]] || module "$1" "${old[1]:-1}"
    "$scripts/pixodrome-driver-kernel" replace current dnf "do" --action=install new > /dev/null 2>&1 || code=$?
    [[ $code == "$wanted" && $(paste -sd , "$PIXODROME_ROOT/done") == "$done" ]] ||
        { echo "FAIL $what: code $code, did $(paste -sd , "$PIXODROME_ROOT/done")"; exit 1; }
    echo "ok   $what"
}
card 0x10de; firmware 0
installed="nvidia-driver-580xx 580.196.11"
replaces "the module of the new driver comes with it" "$installed" 0 \
    "module fetch current,module build $in_use,module built $in_use,do --action=install /work/$in_use.rpm --action=install new,module copied" $in_use "$fedora"
echo "$in_use" > "$PIXODROME_ROOT/refuses"
replaces "it does not build for the kernel in use, but for another one" "$installed" 0 \
    "module fetch current,module build $in_use,module build $fedora,module built $fedora,do --action=install /work/$fedora.rpm --action=install new,module copied" $in_use "$fedora"
module "$fedora" 630.1; : > "$PIXODROME_ROOT/done"
[[ $("$scripts/pixodrome-driver-kernel" 2> /dev/null | tail -n 1) == "$fedora" && $(cat "$PIXODROME_ROOT/done") == "default $fedora" ]] ||
    { echo "FAIL then: $(cat "$PIXODROME_ROOT/done")"; exit 1; }
echo "ok   then this one becomes the default one, and nothing is built twice"
echo "$fedora" >> "$PIXODROME_ROOT/refuses"
replaces "it builds for no kernel: the old driver stays" "$installed" 1 \
    "module fetch current,module build $in_use,module build $fedora,module copied" $in_use "$fedora"
touch "$PIXODROME_ROOT/offline"
replaces "nothing can be downloaded: the old driver stays" "$installed" 1 "module fetch current,module copied" $in_use
rm "$PIXODROME_ROOT/"{offline,refuses}
touch "$PIXODROME_ROOT/fails"
replaces "the transaction fails: nothing of the module stays" "$installed" 1 \
    "module fetch current,module build $in_use,module built $in_use,do --action=install /work/$in_use.rpm --action=install new,module copied" $in_use
rm "$PIXODROME_ROOT/fails"
replaces "no driver to lose" "" 0 "do --action=install new" $in_use
without=1 replaces "a driver that no kernel can use" "$installed" 0 "do --action=install new" $in_use
driver nvidia-driver 620.85.02; with_package akmod-nvidia 620.85.02; : > "$PIXODROME_ROOT/done"
"$scripts/pixodrome-driver-kernel" replace current dnf "do" --action=install new > /dev/null
[[ $(cat "$PIXODROME_ROOT/done") == "do --action=install new" ]] || { echo "FAIL the same driver"; exit 1; }
echo "ok   the same driver is only repaired"
