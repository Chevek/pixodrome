#!/usr/bin/bash
# shellcheck disable=SC2016
# Tests what the script of the virtual camera of OBS Studio asks from DNF and from akmods, what it
# finds missing, and what it leaves when it goes. Uses fake tools and a fake root, and no network.
set -euo pipefail
here="$(cd "$(dirname "$0")/.." && pwd)"
export PIXODROME_ROOT; PIXODROME_ROOT="$(mktemp -d)"
trap 'rm -rf "$PIXODROME_ROOT"' EXIT
root="$PIXODROME_ROOT"
mkdir -p "$root"/{bin,boot,var/lib/pixodrome,sys/bus/pci/devices,etc/kernel/install.d,etc/dnf/libdnf5-plugins/actions.d}
old=7.3.10-200.fc44.x86_64 kernel=7.3.11-200.fc44.x86_64 cachyos=7.3.12-1.cachyos1.fc44.x86_64
settings=("$root/etc/modules-load.d/pixodrome-camera.conf" "$root/etc/modprobe.d/pixodrome-camera.conf")
# shellcheck source=tests/fake-firmware
. "$here/tests/fake-firmware"
create_key local -set_serial 0xD11C83243AC35ABDC2857F0423DD30B0
create_key other
# Only the fake tools and these few real ones can be found.
for tool in bash cat grep head ls mkdir od rm sed sha256sum sleep sort stat tail timeout tr xargs; do ln -s "/usr/bin/$tool" "$root/bin/$tool"; done
fake() { printf '#!/usr/bin/bash\nroot="%s"\n%s\n' "$root" "$2" > "$root/bin/$1"; chmod +x "$root/bin/$1"; }
fail() { echo "FAIL $1"; cat "$root/output" "$root/log" 2> /dev/null || true; exit 1; }
expect() { if eval "$2"; then echo "ok   $1"; else fail "$1"; fi; }

fake pgrep 'exit 1'
fake grubby '[[ -s $root/default ]] && echo "/boot/vmlinuz-$(cat "$root/default")"'
fake uname 'cat "$root/in-use"'
# Each line: a kernel, the key that signed the module, or "unsigned", and "own" if the kernel has it.
fake modinfo '[[ $1 == -k ]] && read -r _ signer place < <(grep "^$2 " "$root/modules") || exit 1
case "$3 ${4:-}" in
    "-n "*) if [[ $place == own ]]; then echo "/lib/modules/$2/kernel/drivers/v4l2loopback.ko.zst"; else echo "/lib/modules/$2/extra/v4l2loopback.ko.xz"; fi ;;
    "-F sig_key") [[ $signer == unsigned ]] || cat "$root/keys/$signer.serial" ;;
    "-F sig_id") [[ $signer == unsigned ]] || echo PKCS#7 ;;
esac'
# Without the package of the module, modprobe no longer finds it, even in memory: rmmod does.
fake modprobe 'grep -q "^kmod-v4l2loopback" "$root/packages" && rm -f "$root/loaded"'
fake rmmod '[[ ! -e $root/watched && $1 == v4l2loopback ]] && rm "$root/loaded"'
# akmods succeeds even if it built nothing.
fake akmods 'echo "akmods $*" >> "$root/log"
[[ $1 != --force ]] || shift 2
[[ -e $root/broken ]] || { sed -i "/^$2 /d" "$root/modules"; echo "$2 $(cat "$root/signer")" >> "$root/modules"; echo "kmod-v4l2loopback-$2-0.15.4-1.fc44.x86_64" >> "$root/packages"; }'
# As rpm: a package that another one needs cannot leave without it.
fake rpm 'packages="$root/packages"
case "$1" in
    -q) for name in "${@:2}"; do grep -q "^$name\(-[0-9]\|$\)" "$packages" || exit 1; done ;;
    -qa) shift; while [[ $1 == --* ]]; do [[ $1 != --qf ]] || shift; shift; done
        while read -r p; do for glob; do [[ ${p%-*-*} != $glob ]] || { echo "$p"; break; }; done; done < "$packages" ;;
    -e) for p in "${@:3}"; do grep -q "^$p" "$packages" || exit 1; done
        while read -r needs needed; do
            grep -q "^$needs-[0-9]" "$packages" && [[ " ${*:3}" != *" $needs"* && " ${*:3}" == *" $needed"* ]] && exit 1
        done < "$root/needs"; exit 0 ;;
esac'
fake dnf 'echo "dnf $*" >> "$root/log"
case "$1" in
    repoquery) cat "$root/reasons" ;;
    mark) sed -i "s/^$4 .*/$4 Dependency/" "$root/reasons" ;;
    remove) for p in "${@:4}"; do sed -i "/^$p/d" "$root/packages"; done
        [[ $* != *akmod-modules* ]] || rm "$root/usr/lib/modules-load.d/v4l2loopback.conf" ;;
    install) [[ ! -e $root/offline ]] || exit 1
        [[ $* != *akmod-v4l2loopback* ]] || {
            { printf "%s-0.15.4-1.fc44.x86_64\n" {,akmod-}v4l2loopback v4l2loopback-akmod-modules
            echo akmods-0.6.2-14.fc44.noarch; } >> "$root/packages"
            mkdir -p "$root/usr/lib/modules-load.d"; echo v4l2loopback > "$root/usr/lib/modules-load.d/v4l2loopback.conf"
        }
        for p in "${@:3}"; do
            [[ $p != kernel-devel-matched-* ]] || { echo "$p" >> "$root/packages"; sed -i "s/^kernel-devel-matched .*/kernel-devel-matched User/" "$root/reasons"; }
        done ;;
esac'
printf '%s\n' "akmod-v4l2loopback akmods" "akmod-nvidia akmods" "akmods kernel-devel-matched" "droidcam v4l2loopback-0" > "$root/needs"

# What a package or the user puts there.
loads_it() { mkdir -p "$root/${2:-usr/lib}/modules-load.d"; echo v4l2loopback > "$root/${2:-usr/lib}/modules-load.d/$1"; }
# A computer with these packages, whose akmods came with another package.
computer() {
    rm -f "$root"/boot/* "$root"/{loaded,watched,broken,offline} "$root/var/lib/pixodrome"/* "$root"/etc/*/*.d/* "$root"/etc/dnf/libdnf5-plugins/actions.d/* "${settings[@]}"
    no_firmware
    touch "$root/boot/vmlinuz-$old" "$root/boot/vmlinuz-$kernel" "$root/boot/vmlinuz-0-rescue-0123"
    echo "$kernel" > "$root/default"; echo "$kernel" > "$root/in-use"; echo unsigned > "$root/signer"
    printf '%s Dependency\n' akmods kernel-devel-matched > "$root/reasons"; rm -rf "$root"/{etc,usr/lib}/modules-load.d
    [[ $* != *akmod-modules* ]] || loads_it v4l2loopback.conf
    : > "$root/modules"; : > "$root/log"
    printf '%s\n' "kernel-core-${kernel%.x86_64}.x86_64" "$@" > "$root/packages"
}
run() {
    local status=0
    PATH="$root/bin" "$here/system/pixodrome-camera" "${@:2}" > "$root/output" 2>&1 || status=$?
    [[ $status == "$1" ]] || fail "$2: exit code $status"
}
# Secure Boot is on (1) or off (0), and shim has the key of this computer.
enrolled() { firmware "$1"; trust "$mok" local; cp "$keys/local.der" "$root/var/lib/pixodrome/local-key.der"; echo local > "$root/signer"; }
# With a kernel of CachyOS, that starts by default, and its own module.
with_cachyos() {
    rm -f "$root/etc/kernel/install.d/98-pixodrome-fedora-default.install"
    touch "$root/boot/vmlinuz-$cachyos" "$root/etc/dnf/libdnf5-plugins/actions.d/cachy-default.actions"
    echo "$cachyos" > "$root/default"; echo "$cachyos other own" >> "$root/modules"
}
asked() { grep "^$1" "$root/log" | sed "s/^$1 //" || true; }

camera=({,akmod-}v4l2loopback-0.15.4-1.fc44.x86_64 v4l2loopback-akmod-modules-0.15.4-1.fc44.x86_64
    "kmod-v4l2loopback-$kernel-0.15.4-1.fc44.x86_64")
builders=(akmods-0.6.2-14.fc44.noarch kernel-devel-matched-7.3.11-200.fc44.x86_64)

computer
run 0 install
expect "the headers of the default kernel come first, and no other kernel" \
    '[[ $(asked "dnf install" | sed -n 1p) == "-y help2man kernel-devel-$kernel kernel-devel-matched-$kernel" ]]'
expect "then the module of Terra, and what loads it" \
    '[[ $(asked "dnf install" | sed -n 2p) == "-y --from-repo=terra akmod-v4l2loopback v4l2loopback-akmod-modules" ]]'
expect "akmods builds it for this kernel" '[[ $(asked akmods) == "--kernels $kernel" ]]'
expect "no kernel is ever locked" '! grep -q versionlock "$root/log"'
run 0 missing
expect "nothing is missing" '[[ ! -s $root/output ]]'

computer akmods-0.6.2-14.fc44.noarch "kernel-devel-$kernel" kernel-devel-matched-7.3.11-200.fc44.x86_64 help2man-1.49-1.fc44.noarch
echo "$kernel unsigned" > "$root/modules"
run 0 install
expect "headers that are there are not asked for again" '[[ $(asked "dnf install" | wc -l) == 1 ]]'
expect "a module that is there is not built again" '[[ -z $(asked akmods) ]]'

computer
touch "$root/broken"
run 0 install
expect "a build that fails says where its reason is" 'grep -q "/var/cache/akmods/v4l2loopback" "$root/output"'
run 0 missing
expect "and names what is missing" '[[ $(cat "$root/output") == "module for the kernel $kernel, that could not be built" ]]'

# Built before the key of this computer: akmods never signs again by itself.
for secure_boot in 1 0; do
    computer "${camera[@]}" "${builders[@]}"
    enrolled "$secure_boot"
    echo "$kernel unsigned" > "$root/modules"
    run 0 missing
    expect "Secure Boot $secure_boot: its signature is missing" '[[ $(cat "$root/output") == "signature of its module for the kernel $kernel" ]]'
    run 0 install
    expect "Secure Boot $secure_boot: it is built again, with the key" '[[ $(asked akmods) == "--force --rebuild --kernels $kernel --akmod v4l2loopback" ]]'
    run 0 missing
    expect "Secure Boot $secure_boot: nothing is missing any more" '[[ ! -s $root/output ]]'
done
computer
enrolled 1
run 0 install
expect "with the key, it comes signed at once" '[[ $(asked akmods) == "--kernels $kernel" ]]'
run 0 missing
expect "and Secure Boot accepts it" '[[ ! -s $root/output ]]'

# The plan does not ask for it there.
computer "${camera[@]}" "${builders[@]}"
firmware 1
echo "$kernel unsigned" > "$root/modules"
run 0 install
expect "without a key, it is not built again for nothing" '[[ -z $(asked akmods) ]]'
run 0 missing
expect "Secure Boot refuses it" '[[ $(cat "$root/output") == "signature of its module for the kernel $kernel" ]]'

computer
with_cachyos
firmware 1
run 0 missing
expect "the kernel of CachyOS has its module, but loads it by itself no more than another" '[[ $(cat "$root/output") == "loading at each startup" ]]'
run 0 install
expect "nothing is installed nor built for it" '[[ -z $(asked dnf)$(asked akmods) ]]'
expect "it comes at each startup, with the settings of OBS Studio" \
    '[[ $(cat "${settings[0]}") == v4l2loopback && $(cat "${settings[1]}") == "options v4l2loopback exclusive_caps=1 card_label=\"OBS Virtual Camera\"" ]]'
run 0 missing
expect "nothing is missing with it" '[[ ! -s $root/output ]]'

# Back to the kernel of Fedora.
fedora_again() { echo "$kernel" > "$root/default"; mv "$root"/etc/dnf/libdnf5-plugins/actions.d/cachy-default.actions "$root/etc/kernel/install.d/98-pixodrome-fedora-default.install"; }
fedora_again
run 0 missing
expect "the kernel of Fedora does not have it" '[[ $(cat "$root/output") == "module for the kernel $kernel" ]]'
run 0 install
expect "the one of Terra comes" '[[ $(asked "dnf install" | tail -n 1) == *akmod-v4l2loopback* ]]'
expect "with its own settings only" '[[ ! -e ${settings[0]} && ! -e ${settings[1]} ]]'

# And the other way round: what is there serves both.
with_cachyos
run 0 missing
expect "the kernel of CachyOS needs nothing more" '[[ ! -s $root/output ]]'
: > "$root/log"
run 0 install
expect "and nothing changes" '[[ ! -s $root/log && ! -e ${settings[0]} ]]'

# akmods has built one for this kernel too, which takes the place of its own.
computer "${camera[@]}" "${builders[@]}"
with_cachyos
enrolled 1
echo "$cachyos unsigned" > "$root/modules"
run 0 missing
expect "Secure Boot refuses the one of akmods" '[[ $(cat "$root/output") == "signature of its module for the kernel $cachyos" ]]'
run 0 install
expect "it is built again" '[[ $(asked akmods) == "--force --rebuild --kernels $cachyos --akmod v4l2loopback" ]]'

# Without any choice of Pixodrome, the last kernel installed starts by default.
computer
touch "$root/boot/vmlinuz-$cachyos"
echo "$cachyos" | tee "$root/default" "$root/in-use" > /dev/null
echo "$cachyos other own" > "$root/modules"
run 0 install
run 0 missing
expect "the kernel in use tells which one starts" '[[ ! -s $root/output ]]'
echo 7.4.0-1.custom.x86_64 > "$root/default"
run 1 install
expect "nothing comes for a kernel that nobody knows" '[[ -z $(asked dnf) ]]'

computer
touch "$root/offline"
run 1 install
expect "without the headers, nothing else comes" '[[ $(asked "dnf install" | grep -c .) == 1 ]]'

# That of RPM Fusion, or one that the user made: it works.
for place in "v4l2loopback.conf usr/lib" "mine.conf etc"; do
    computer akmod-v4l2loopback-0.15.4-1.fc44.x86_64
    # shellcheck disable=SC2086
    loads_it $place
    echo "$kernel unsigned" > "$root/modules"
    run 0 missing
    expect "what already loads it at each startup counts ($place)" '[[ ! -s $root/output ]]'
    : > "$root/modules"
    run 1 lost
    expect "nothing says that a kernel or a key changed ($place)" '[[ ! -s $root/output ]]'
    run 0 install
    expect "asked for, its module is built, and no other package takes its place ($place)" \
        '[[ $(asked akmods) == "--kernels $kernel" ]] && ! asked "dnf install" | grep -q terra'
done
mkdir -p "$root/etc/modules-load.d"; ln -s /dev/null "$root/etc/modules-load.d/v4l2loopback.conf"
loads_it v4l2loopback.conf
rm "$root/etc/modules-load.d/mine.conf"
run 0 missing
expect "a setting that the user turned off does not count" '[[ $(cat "$root/output") == "loading at each startup" ]]'

# The user made an older kernel the default one: only root can read it.
computer
echo "$old" > "$root/default"
run 0 install
expect "it is built for the kernel that starts" '[[ $(asked akmods) == "--kernels $old" ]]'
run 0 missing
expect "and the same one is looked at" '[[ ! -s $root/output ]]'

# It is given back without being asked for only once a kernel or the key changed.
computer
touch "$root/broken"
run 0 install
run 1 lost
run 0 missing
expect "a build that failed is told" '[[ $(cat "$root/output") == "module for the kernel $kernel, that could not be built" ]]'
new=7.4.1-200.fc44.x86_64
touch "$root/boot/vmlinuz-$new"
run 0 lost
run 0 missing
expect "a new kernel is another matter" '[[ $(cat "$root/output") == "module for the kernel $new" ]]'
echo "$new" > "$root/default"
run 0 install
run 1 lost
enrolled 0
run 0 lost
run 0 install
run 1 lost
expect "neither a kernel nor a key is tried twice without being asked for" '[[ $(asked akmods | grep -c .) == 3 ]]'

# The display keeps an older kernel, whose driver could be built.
computer akmod-v4l2loopback-0.15.4-1.fc44.x86_64
rm -rf "$root"/{etc,usr/lib}/modules-load.d
echo "$kernel $old" > "$root/var/lib/pixodrome/waiting-kernel"
echo "$old unsigned" > "$root/modules"
run 0 missing
expect "the kernel that waits is not the one that starts" '[[ $(cat "$root/output") == "loading at each startup" ]]'

left() { grep -v '^kernel-core' "$root/packages" || true; }
computer "${camera[@]}" "${builders[@]}"
touch "$root/loaded"
run 0 remove
expect "it leaves with what built it" '[[ -z $(left) ]]'
expect "and nothing else leaves" '! asked "dnf remove" | grep -v clean_requirements_on_remove=False'
expect "its module leaves the memory" '[[ ! -e $root/loaded ]]'

computer "${camera[@]}" "${builders[@]}"
touch "$root/loaded" "$root/watched"
run 0 remove
expect "it leaves too while an app uses it" '[[ -z $(left) ]]'

computer "${camera[@]}" "${builders[@]}" akmod-nvidia-620.85.02-1.fc44.x86_64
run 0 remove
expect "akmods stays for the NVIDIA driver" '[[ $(left | wc -l) == 3 ]]'

computer "${camera[@]}" "${builders[@]}"
printf '%s User\n' akmods kernel-devel-matched > "$root/reasons"
run 0 remove
expect "akmods stays if it was asked for" '[[ $(left) == "$(printf "%s\n" "${builders[@]}")" ]]'

computer "${camera[@]}" "${builders[@]}"
printf '%s\n' "akmods Dependency" "kernel-devel-matched User" > "$root/reasons"
run 0 remove
expect "what the user asked for stays, even if akmods leaves" '[[ $(left) == "${builders[1]}" ]]'

computer
run 0 install
run 0 remove
expect "what only came for it leaves, although it was named" '! left | grep -q -e akmods -e kernel-devel-matched'
expect "in one transaction: nothing is left behind if it is interrupted" '[[ $(asked "dnf remove" | wc -l) == 1 ]]'

computer "${camera[@]}" "${builders[@]}" droidcam-2.1-1.fc44.x86_64
mkdir -p "${settings[@]%/*}"; touch "${settings[@]}"
run 0 needed
run 3 remove
expect "it stays for another package" '[[ -z $(asked "dnf remove") && -e ${settings[0]} && -e ${settings[1]} ]]'

computer
with_cachyos
run 0 install
touch "$root/loaded"
run 0 remove
expect "with the kernel of CachyOS, only its settings leave" '[[ -z $(asked dnf) && ! -e ${settings[0]} && ! -e ${settings[1]} ]]'
expect "and its module leaves the memory" '[[ ! -e $root/loaded ]]'

# An earlier removal was interrupted.
computer
with_cachyos
run 0 install
rm "${settings[0]}"
run 0 remove
expect "what is left of it leaves" '[[ ! -e ${settings[1]} ]]'

computer "${camera[@]}" "${builders[@]}"
run 1 needed
computer
run 1 needed
run 0 remove
expect "without it, nothing is done" '[[ -z $(asked "dnf remove") ]]'
