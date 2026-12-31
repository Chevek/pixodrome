#!/usr/bin/bash
# shellcheck disable=SC2016
# Tests what the script of the virtual camera of OBS Studio asks from DNF and from akmods, what it
# finds missing, and what it leaves when it goes. Uses fake tools and a fake root, and no network.
set -euo pipefail
here="$(cd "$(dirname "$0")/.." && pwd)"
export PIXODROME_ROOT; PIXODROME_ROOT="$(mktemp -d)"
trap 'rm -rf "$PIXODROME_ROOT"' EXIT
root="$PIXODROME_ROOT"
mkdir -p "$root"/{bin,boot,var/lib/pixodrome,sys/bus/pci/devices}
old=7.3.10-200.fc44.x86_64 kernel=7.3.11-200.fc44.x86_64 cachyos=7.3.12-cachyos1.fc44.x86_64
# Only the fake tools and these few real ones can be found.
for tool in bash cat grep sed sleep sort tail timeout xargs; do ln -s "/usr/bin/$tool" "$root/bin/$tool"; done
fake() { printf '#!/usr/bin/bash\nroot="%s"\n%s\n' "$root" "$2" > "$root/bin/$1"; chmod +x "$root/bin/$1"; }
fail() { echo "FAIL $1"; cat "$root/output" "$root/log" 2> /dev/null || true; exit 1; }
expect() { if eval "$2"; then echo "ok   $1"; else fail "$1"; fi; }

fake pgrep 'exit 1'
fake grubby '[[ -s $root/default ]] && echo "/boot/vmlinuz-$(cat "$root/default")"'
fake modinfo '[[ $1 == -k ]] && grep -qx "$2" "$root/modules"'
# Without the package of the module, modprobe no longer finds it, even in memory: rmmod does.
fake modprobe 'grep -q "^kmod-v4l2loopback" "$root/packages" && /usr/bin/rm -f "$root/loaded"'
fake rmmod '[[ ! -e $root/in-use && $1 == v4l2loopback ]] && /usr/bin/rm "$root/loaded"'
# akmods succeeds even if it built nothing.
fake akmods 'echo "akmods $*" >> "$root/log"
[[ -e $root/broken ]] || { echo "$2" >> "$root/modules"; echo "kmod-v4l2loopback-$2-0.15.4-1.fc44.x86_64" >> "$root/packages"; }'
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
    repoquery) cat "$root/reason" ;;
    remove) for p in "${@:4}"; do sed -i "/^$p/d" "$root/packages"; done ;;
    install) [[ ! -e $root/offline ]] || exit 1
        [[ $* != *akmod-v4l2loopback* ]] || { printf "%s-0.15.4-1.fc44.x86_64\n" {,akmod-}v4l2loopback v4l2loopback-akmod-modules
            echo akmods-0.6.2-14.fc44.noarch; } >> "$root/packages" ;;
esac'
printf '%s\n' "akmod-v4l2loopback akmods" "akmod-nvidia akmods" "akmods kernel-devel-matched" "droidcam v4l2loopback-0" > "$root/needs"

# A computer with these packages, whose akmods came with another package.
computer() {
    rm -f "$root"/boot/* "$root"/{broken,offline,loaded,in-use} "$root/var/lib/pixodrome"/*
    touch "$root/boot/vmlinuz-$old" "$root/boot/vmlinuz-$kernel" "$root/boot/vmlinuz-0-rescue-0123"
    echo "$kernel" > "$root/default"; echo Dependency > "$root/reason"; : > "$root/modules"; : > "$root/log"
    printf '%s\n' "kernel-core-${kernel%.x86_64}.x86_64" "$@" > "$root/packages"
}
run() {
    local status=0
    PATH="$root/bin" "$here/system/pixodrome-camera" "${@:2}" > "$root/output" 2>&1 || status=$?
    [[ $status == "$1" ]] || fail "$2: exit code $status"
}
asked() { grep "^$1" "$root/log" | sed "s/^$1 //" || true; }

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
echo "$kernel" > "$root/modules"
run 0 install
expect "headers that are there are not asked for again" '[[ $(asked "dnf install" | wc -l) == 1 ]]'
expect "a module that is there is not built again" '[[ -z $(asked akmods) ]]'

computer
touch "$root/broken"
run 0 install
expect "a build that fails says where its reason is" 'grep -q "/var/cache/akmods/v4l2loopback" "$root/output"'
run 0 missing
expect "and names what is missing" '[[ $(cat "$root/output") == "module for the kernel $kernel" ]]'

computer
echo "$cachyos" > "$root/default"
run 1 install
expect "nothing comes for a kernel of CachyOS" '[[ -z $(asked dnf) ]]'

computer
touch "$root/offline"
run 1 install
expect "without the headers, nothing else comes" '[[ $(asked "dnf install" | grep -c .) == 1 ]]'

# The display keeps an older kernel, whose driver could be built.
computer akmod-v4l2loopback-0.15.4-1.fc44.x86_64
echo "$kernel $old" > "$root/var/lib/pixodrome/waiting-kernel"
echo "$old" > "$root/modules"
run 0 missing
expect "the kernel that waits is not the one that starts" '[[ $(cat "$root/output") == "loading at each startup" ]]'

camera=({,akmod-}v4l2loopback-0.15.4-1.fc44.x86_64 v4l2loopback-akmod-modules-0.15.4-1.fc44.x86_64
    "kmod-v4l2loopback-$kernel-0.15.4-1.fc44.x86_64")
builders=(akmods-0.6.2-14.fc44.noarch kernel-devel-matched-7.3.11-200.fc44.x86_64)
left() { grep -v '^kernel-core' "$root/packages" || true; }
computer "${camera[@]}" "${builders[@]}"
touch "$root/loaded"
run 0 remove
expect "it leaves with what built it" '[[ -z $(left) ]]'
expect "and nothing else leaves" '! asked "dnf remove" | grep -v clean_requirements_on_remove=False'
expect "its module leaves the memory" '[[ ! -e $root/loaded ]]'

computer "${camera[@]}" "${builders[@]}"
touch "$root/loaded" "$root/in-use"
run 0 remove
expect "it leaves too while an app uses it" '[[ -z $(left) ]]'

computer "${camera[@]}" "${builders[@]}" akmod-nvidia-620.85.02-1.fc44.x86_64
run 0 remove
expect "akmods stays for the NVIDIA driver" '[[ $(left | wc -l) == 3 ]]'

computer "${camera[@]}" "${builders[@]}"
echo User > "$root/reason"
run 0 remove
expect "akmods stays if it was asked for" '[[ $(left) == "$(printf "%s\n" "${builders[@]}")" ]]'

computer "${camera[@]}" "${builders[@]}" droidcam-2.1-1.fc44.x86_64
run 3 remove
expect "it stays for another package" '[[ -z $(asked "dnf remove") ]]'

computer
run 0 remove
expect "without it, nothing is done" '[[ -z $(asked "dnf remove") ]]'
