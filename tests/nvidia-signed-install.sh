#!/usr/bin/bash
# shellcheck disable=SC2016,SC2034
# Tests what the script of the signed driver asks from dnf: one transaction that
# replaces any other NVIDIA driver, nothing changed when it fails, and the locks on
# its own packages only. Uses fake tools, a fake image and no network.
set -eu
here="$(cd "$(dirname "$0")/.." && pwd)"
export PIXODROME_ROOT; PIXODROME_ROOT="$(mktemp -d)"
trap 'rm -rf "$PIXODROME_ROOT"' EXIT
root="$PIXODROME_ROOT"
mkdir -p "$root"/{bin,etc/dnf,image/layer}
state="$root/var/lib/pixodrome/nvidia-signed"
locks="$root/etc/dnf/versionlock.toml"
kernel=7.3.10-300.fc45.x86_64
# Only the fake tools and these few real ones can be found.
for tool in bash basename cat cmp cp cut dirname grep install mkdir mktemp mv python3 rm sed sha256sum sleep sort tar timeout; do
    ln -s "/usr/bin/$tool" "$root/bin/$tool"
done
# Without rm, it would write through the link to the real tool.
fake() { rm -f "$root/bin/$1"; printf '#!/usr/bin/bash\n%s\n' "$2" > "$root/bin/$1"; chmod +x "$root/bin/$1"; }
fail() { echo "FAIL $1"; cat "$root/output" "$root/dnf.log" 2> /dev/null || true; exit 1; }
expect() { if eval "$2"; then echo "ok   $1"; else fail "$1"; fi; }

# An image with one layer, as skopeo writes it.
mkdir -p "$root"/image/layer/{rpms/{kmods,nvidia},kernel-rpms}
echo "KERNEL_VERSION=$kernel" > "$root/image/layer/rpms/kmods/nvidia-vars"
touch "$root/image/layer/rpms/kmods/kmod-nvidia-$kernel-620.85.02-3.fc45.x86_64.rpm" \
    "$root"/image/layer/rpms/nvidia/nvidia-driver{,-libs}-620.85.02-1.fc45.x86_64.rpm
tar -cf "$root/image/abc" -C "$root/image/layer" rpms kernel-rpms
rm -r "$root/image/layer"
echo '{"layers": [{"digest": "sha256:abc"}]}' > "$root/image/manifest.json"
fake skopeo 'case "$*" in
    *inspect*) [[ ! -e "'"$root"'/no-labels" ]] || { printf "sha256:new\n\n\n"; exit; }
        printf "%s\n" sha256:new "'"$kernel"'" "{\"nvidia_akmod_evr\":\"3:620.85.02-3.fc45\"}" ;;
    *copy*) target="${@: -1}"; cp -r "'"$root"'/image" "${target#dir:}" ;;
esac'
# A user runs a program with this name: only that of root counts.
fake pgrep '[[ $* != "-U 0 -x akmods" ]]'
fake grubby 'case $1 in --default-kernel) cut -d= -f2 "'"$root"'/grubby" ;; *) echo "$*" > "'"$root"'/grubby" ;; esac'

# The installed packages, one by line, and the kernels whose module is signed.
installed() { printf '%s\n' "$@" > "$root/packages"; }
fake rpm 'packages="'"$root"'/packages"
case "$1" in
    -E) echo 45 ;;
    -e) # As rpm: akmods needs the headers, and a module that it builds needs akmods.
        for name in "${@:3}"; do grep -q "^$name\(-[0-9]\|$\)" "$packages" || exit 1; done
        while read -r p; do
            [[ " ${*:3} " != *" kernel-devel-matched "* || $p != akmods-* || " ${*:3} " == *" akmods "* ]] || exit 1
            [[ " ${*:3} " != *" akmods "* || $p != akmod-* || " ${*:3} " == *" $p "* ]] || exit 1
        done < "$packages" ;;
    -qp) for file in "${@: 4}"; do file="${file##*/}"; [[ $file != kmod-nvidia-* ]] || file=kmod-nvidia-1-1; echo "${file%-*-*}"; done ;;
    -q) [[ ${!#} != nvidia-driver ]] || { sed -n "s/^nvidia-driver-\([0-9][0-9.]*\)-.*/\1/p" "$packages" | grep .; exit; }
        [[ $2 != --qf ]] || { while read -r p; do [[ $p != kmod-nvidia-[0-9]* ]] || { p="${p#kmod-nvidia-}"; echo "3:${p%.*}"; }; done < "$packages"; exit; }
        while read -r p; do for name in "${@:2}"; do [[ ${p%-*-*} != "$name" ]] || echo "$p"; done; done < "$packages" | grep . ;;
    -qa) [[ $3 != "[%{filenames}"* ]] || { printf "%s\n" /usr/lib/systemd/system/nvidia-suspend.service /usr/bin/nvidia; exit; }
        names=""; [[ $2 != --qf ]] || { names=1; shift 2; }
        while read -r p; do for glob in "${@:2}"; do [[ ${p%-*-*} != $glob ]] || { [[ -z $names ]] || p="${p%-*-*}"; echo "$p"; break; }; done; done < "$packages" ;;
esac'
fake modinfo '[[ " $(cat "'"$root"'/signed") " == *" $2 "* ]] && echo "ublue kernel" || echo fedora_1234'
# Its transactions fail as many times as asked, and if a lock forbids them. As dnf
# 5.4.10, it only deletes the locks with this exact name, and says nothing of the
# others. A line of the locks: a name and its version.
fake dnf 'root="'"$root"'"; locks="'"$locks"'"; packages="$root/packages"
echo "$*" >> "$root/dnf.log"
[[ $1 != versionlock || ! -e $root/broken-locks ]] || { echo "cannot write the locks" >&2; exit 1; }
if [[ "$1 $2" == "versionlock delete" ]]; then
    [[ -e $locks ]] || exit 0
    for name in "${@:3}"; do while read -r n v; do [[ $n == "$name" ]] || echo "$n $v"; done < "$locks" > "$locks.new"; mv "$locks.new" "$locks"; done
    exit
elif [[ "$1 $2" == "versionlock add" ]]; then
    for p in "${@:3}"; do echo "${p%-*-*} ${p#"${p%-*-*}-"}" >> "$locks"; done
    exit
fi
[[ $1 != repoquery ]] || { echo User; exit; }
if [[ $1 == remove ]]; then
    for name in "${@:2}"; do sed -i "/^$name\(-[0-9]\|$\)/d" "$packages"; done
    exit
fi
failures="$(cat "$root/failures")"
if [[ $failures != 0 ]]; then echo $((failures - 1)) > "$root/failures"; exit 1; fi
action="" new=()
for argument in "$@"; do
    case $argument in
        --action=*) action="${argument#*=}"; continue ;;
        -* | do) continue ;;
    esac
    p="${argument##*/}"; p="${p%.rpm}"
    [[ $p != kmod-nvidia-*-*-*-* ]] || p=kmod-nvidia-"${p#*x86_64-}"
    if [[ $action == install ]]; then
        while read -r n v; do [[ $n != "${p%-*-*}" ]] || { echo "$n is locked" >&2; exit 1; }; done < <(cat "$locks" 2> /dev/null)
        new+=("$p")
    fi
    # Several kernels can be there, but only one version of the others.
    while read -r q; do [[ $q == "$p" || ( $q != kernel* && ${q%-*-*} == "${p%-*-*}" ) ]] || echo "$q"; done < "$packages" > "$packages.new"
    mv "$packages.new" "$packages"
done
printf "%s\n" "${new[@]}" >> "$packages"
echo "'"$kernel"'" > "$root/signed"'

# What the packages of a driver do when they come, that those that leave then undo.
fake nvidia-boot-update 'echo "options $1" >> "'"$root"'/settled"'
fake systemctl 'echo "$*" >> "'"$root"'/settled"'
settled() { [[ "$(cat "$root/settled" 2> /dev/null | while read -r line; do printf "%s;" "$line"; done)" == "$1" ]]; }
again="options post;preset nvidia-suspend.service;"

# The enrolled keys are the files of a directory. --export writes them where it is run.
mkdir -p "$root/enrolled" "$root/etc/pki/akmods/certs"
akmods="$root/etc/pki/akmods/certs/public_key.der"
ublue="$here/system/keys/ublue-secure-boot.der"
# Nothing asks it about one key: if "db" has this key too, it does not tell that shim has it.
fake mokutil 'enrolled="'"$root"'/enrolled"
case $1 in
    --export) [[ ! -e "'"$root"'/no-firmware" ]] || { echo "EFI variables are not supported on this system" >&2; exit 1; }
        i=0; for key in "$enrolled"/*; do [[ ! -e $key ]] || cp "$key" "MOK-000$((i += 1)).der"; done ;;
    *) exit 1 ;;
esac'
export PIXODROME_SHARE="$here/system"

# Runs the installation, whose first transactions fail.
run() {
    local status=0
    echo "$1" > "$root/failures"
    : > "$root/dnf.log"; : > "$root/signed"; rm -f "$root/grubby" "$root/settled"
    [[ -z ${signed:-} ]] || echo "$signed" > "$root/signed"
    PATH="$root/bin" "$here/system/pixodrome-nvidia-signed" "${@:2}" > "$root/output" 2>&1 || status=$?
    [[ $status == "${expected:-0}" ]] || fail "exit code $status"
}
transactions() { grep -v '^versionlock' "$root/dnf.log"; }
removed() { transactions | sed -n '$s/.*--action=remove \(.*\) --action=install.*/\1/p' | tr " " "\n" | sort; }
sorted() { printf '%s\n' "$@" | sort; }

rpmfusion=(akmod-nvidia-620.85.02-1.fc45.x86_64 kmod-nvidia-7.3.9-300.fc45.x86_64-620.85.02-1.fc45.x86_64
    xorg-x11-drv-nvidia-620.85.02-1.fc45.x86_64 xorg-x11-drv-nvidia-libs-620.85.02-1.fc45.i686)
others=(kernel-core-7.3.9-300.fc45.x86_64 nvidia-gpu-firmware-20261201-1.fc45.noarch nvidia-settings-620.85.02-1.fc45.x86_64)
installed "${rpmfusion[@]}" "${others[@]}"
run 0 install open
expect "RPM Fusion: a single transaction" '[[ $(transactions | wc -l) == 1 ]]'
expect "RPM Fusion: only its own packages are removed" '[[ $(removed) == "$(sorted "${rpmfusion[@]}")" ]]'
expect "the kernel, its module and the driver come together" \
    'transactions | grep "action=install.* kernel-core-$kernel .*/kmod-nvidia-$kernel-.*/nvidia-driver-620"'
expect "nothing else may go" '! transactions | grep -e allowerasing && transactions | grep -q clean_requirements_on_remove=False'
expect "the driver is noted" 'grep -qx "kernel=$kernel" "$state"'
image=(kernel{,-core,-modules,-modules-core,-modules-extra} kmod-nvidia nvidia-driver{,-libs})
locked() { cut -d " " -f 1 "$locks" | sort; }
expect "the kernel and the packages of the image are locked, and nothing else" '[[ $(locked) == "$(sorted "${image[@]}")" ]]'
expect "at the version of the image" 'grep -qx "kernel-core $kernel" "$locks" && grep -q "^nvidia-driver 620.85.02-" "$locks"'
expect "the kernel is the default one" 'grep -q "$kernel" "$root/grubby"'

# The startup menu then names the kernels without this driver, as long as it is there.
hooks="$root/etc/kernel/install.d" actions="$root/etc/dnf/libdnf5-plugins/actions.d/pixodrome-nvidia-titles.actions"
expect "the titles of the startup menu follow the kernels" \
    '[[ -x $hooks/96-pixodrome-nvidia-titles.install && -x $hooks/pixodrome-driver-module && -x $hooks/pixodrome-default-kernel ]]'
expect "and the packages of the module" \
    '[[ $(grep -c "^post_transaction:kmod-nvidia:\(in\|out\)::/etc/kernel/install.d/96-pixodrome-nvidia-titles.install refresh$" "$actions") == 2 ]]'
expect "and a new kernel does not become the default one without it" \
    '"$here/system/pixodrome-default-kernel" check'
entry="$root/boot/loader/entries/0123-7.3.11-300.fc45.x86_64.conf"
mkdir -p "${entry%/*}"
printf 'title Fedora Linux\nversion 7.3.11-300.fc45.x86_64\n' > "$entry"
printf 'title Fedora Linux\nversion %s\n' "$kernel" > "${entry%/*}/0123-$kernel.conf"
title() { sed -n 's/^title //p' "$entry"; }

# The kernel has left the repositories of Fedora.
run 1 install open
expect "a kernel without the driver says it in its title" '[[ $(title) == "[no NVIDIA driver] Fedora Linux" ]]'
expect "the kernel of the image comes second" 'transactions | tail -1 | grep "/kernel-rpms/kernel-core-$kernel.rpm "'

# What built the module of the driver of Terra would keep the next version of Fedora out: these headers
# need the kernel of their version, that is locked. It leaves once the new driver is there.
builder=(akmods-0.6.2-14.fc45.noarch kernel-devel-matched-7.3.9-300.fc45.x86_64 kernel-devel-7.3.9-300.fc45.x86_64)
left() { sed -n 's/^remove -y --setopt=clean_requirements_on_remove=False //p' "$root/dnf.log"; }
installed akmod-nvidia-620.85.02-1.fc45.x86_64 "${builder[@]}" "${others[@]}"
run 0 install open
expect "akmods and its headers leave after the driver" \
    '[[ $(left) == "kernel-devel-matched akmods" && $(transactions | tail -1) == remove* ]]'
printf '%s\n' "${builder[@]}" >> "$root/packages"
signed=$kernel run 0 install open
expect "they leave too if an older version of Pixodrome installed this driver" \
    '[[ $(left) == "kernel-devel-matched akmods" && $(transactions | wc -l) == 1 ]]'
printf '%s\n' "${builder[@]}" akmod-VirtualBox-7.2-1.fc45.x86_64 >> "$root/packages"
signed=$kernel run 0 install open
expect "they stay for another module" '[[ -z $(left) ]]'
# This driver does without akmods: the plan says that the virtual camera leaves with it.
camera=({,akmod-}v4l2loopback-0.15.4-1.fc45.x86_64 kmod-v4l2loopback-7.3.9-300.fc45.x86_64-0.15.4-1.fc45.x86_64)
installed "${builder[@]}" "${camera[@]}" "${others[@]}"
run 0 install open
expect "the virtual camera leaves, then what built its module" \
    '[[ $(left) == "$(printf "%s\n" "${camera[*]}" "kernel-devel-matched akmods")" && $(transactions | head -1) == do* ]]'
printf '%s\n' "${builder[1]}" "${others[@]}" > "$root/packages"
signed=$kernel run 0 install open
expect "the headers leave alone without akmods" '[[ $(left) == kernel-devel-matched ]]'

terra=(akmod-nvidia-580xx-580.196.11-1.fc45.x86_64 kmod-nvidia-580xx-7.3.9-300.fc45.x86_64-580.196.11-1.fc45.x86_64
    nvidia-driver-580xx-580.196.11-1.fc45.x86_64 nvidia-driver-580xx-cuda-580.196.11-1.fc45.x86_64
    libnvidia-ml-580xx-580.196.11-1.fc45.i686)
installed "${terra[@]}" "${others[@]}"
run 0 install lts
expect "Terra, 580 series: replaced in one transaction" \
    '[[ $(transactions | wc -l) == 1 && $(removed) == "$(sorted "${terra[@]}")" ]]'
expect "the options and the services that the old packages removed are back" 'settled "$again"'

# What is in the way of the driver of each series: what does not leave by itself, never what
# is shared, nor what is only named alike.
in_the_way() {
    local wanted=""
    [[ $# -le 2 ]] || wanted="$(sorted "${@:3}")"
    run 0 in-the-way "$2"
    expect "in the way of the series $2: $1" '[[ $(cat "$root/output") == "$wanted" ]]'
}
current=(akmod-nvidia-620.85.02-1.fc45.x86_64 kmod-nvidia-7.3.9-300.fc45.x86_64-620.85.02-1.fc45.x86_64
    libnvidia-fbc-620.85.02-1.fc45.i686 nvidia-driver-620.85.02-1.fc45.x86_64 nvidia-driver-common-620.85.02-1.fc45.x86_64
    nvidia-settings-620.85.02-1.fc45.x86_64 xorg-x11-nvidia-620.85.02-1.fc45.x86_64)
shared=(kernel-core-7.3.9-300.fc45.x86_64 libnvidia-container1-1.19.1-1.fc45.x86_64 nvidia-container-toolkit-1.20.3-1.fc45.x86_64
    nvidia-driver-selinux-620.85.02-1.fc45.noarch nvidia-gpu-firmware-20261201-1.fc45.noarch)
terra+=(xorg-x11-nvidia-580xx-580.196.11-1.fc45.x86_64)
installed "${current[@]}" "${shared[@]}"
in_the_way "the same one of Terra" open
in_the_way "the current one of Terra" lts "${current[@]}"
installed "${terra[@]}" "${shared[@]}"
in_the_way "the 580 one of Terra" open "${terra[@]}"
in_the_way "the same one of Terra" lts
installed nvidia-{driver,driver-libs,modprobe}-580.196.11-1.fc45.x86_64 "${shared[@]}"
in_the_way "the signed one of the series 580, that no other package updates" open nvidia-modprobe-580.196.11-1.fc45.x86_64
installed "${rpmfusion[@]}" "${others[@]}"
# Its module stays until the new one, which has the same name.
in_the_way "the current one of RPM Fusion" open "${rpmfusion[@]:2}"
in_the_way "the current one of RPM Fusion" lts "${rpmfusion[@]}" nvidia-settings-620.85.02-1.fc45.x86_64

# The packages of the image replace those with the same names. The others make way.
installed "${current[@]}" "${shared[@]}"
run 0 install lts
expect "Terra, current series, then the signed one of the series 580: one transaction" '[[ $(transactions | wc -l) == 1 ]]'
expect "what the image does not have makes way" \
    '[[ $(removed) == "$(printf "%s\n" "${current[@]}" | grep -v "^nvidia-driver-620" | sort)" ]]'
expect "the services that nvidia-driver-common removed are back, under the same name of driver" 'settled "$again"'

# The module of Universal Blue does not name its kernel.
installed kmod-nvidia-620.85.02-3.fc45.x86_64 nvidia-driver-620.85.02-1.fc45.x86_64 "${others[@]}"
printf 'series=open\ndigest=sha256:old\nkernel=7.3.9-300.fc45.x86_64\n' > "$state"
old=7.3.9-300.fc45.x86_64
# The user locked other packages, one of them with a name like those of the driver.
printf '%s\n' "bash 5.3.15-2" "nvidia-gpu-firmware 20261201-1" "kernel-core $old" "kmod-nvidia 610-1" "nvidia-driver 610-1" \
    "nvidia-gone 610-1" > "$locks"
echo "locked='kernel-core kmod-nvidia nvidia-driver nvidia-gone'" >> "$state"
cp "$locks" "$root/locks-before"; cp "$state" "$root/state-before"
signed=$old expected=1 run 9 update
expect "update that fails: the locks and the state are as before" 'cmp "$locks" "$root/locks-before" && cmp "$state" "$root/state-before"'
signed=$old run 0 update
expect "update: the packages of the same names replace the old ones" '! transactions | grep -e action=remove'
expect "update: no package has undone anything" 'settled ""'
expect "update: a single transaction, that no lock forbids" '[[ $(transactions | wc -l) == 1 ]]'
expect "update: the locks follow, and those of the user stay" '[[ $(locked) == "$(sorted bash nvidia-gpu-firmware "${image[@]}")" ]]'
expect "update: the kernel is locked at its new version" 'grep -qx "kernel-core $kernel" "$locks"'

# The commands of the modification run again, to ask for its key again for example.
signed=$kernel run 0 install open
expect "installing it again: nothing is downloaded nor changed" '[[ ! -s $root/dnf.log ]] && grep -q "up to date" "$root/output"'
sed -i 's/^digest=.*/digest=sha256:old/' "$state"
signed=$kernel run 0 install open
expect "the same versions, built again: neither" '[[ ! -s $root/dnf.log ]]'
sed -i 's/^kernel=.*/kernel=7.3.11-300.fc45.x86_64/' "$state"
signed=7.3.11-300.fc45.x86_64 run 0 install open
expect "an image with an older kernel: neither" '[[ ! -s $root/dnf.log ]]'
touch "$root/no-labels"
signed=7.3.11-300.fc45.x86_64 run 0 install open
expect "an image that does not say its versions: neither, and it says so" \
    '[[ ! -s $root/dnf.log ]] && grep -q "could not look for an update" "$root/output"'
rm "$root/no-labels"
mv "$root/bin/skopeo" "$root/skopeo"
fake skopeo 'echo "Get \"https://ghcr.io/v2/\": dial tcp: lookup ghcr.io: no such host" >&2; exit 1'
signed=7.3.11-300.fc45.x86_64 run 0 install open
expect "without the network: neither, and it says so" \
    '[[ ! -s $root/dnf.log ]] && grep -q "could not look for an update" "$root/output"'
cp "$state" "$root/state-before"
expected=11 run 0 install open
expect "without the network and the driver: a failure" '[[ ! -s $root/dnf.log ]] && cmp "$state" "$root/state-before"'
mv "$root/skopeo" "$root/bin/skopeo"
sed -i "s/^kernel=.*/kernel=$kernel/" "$state"
signed=$kernel run 0 install open

run 0 packages
expect "its packages are named, without the kernel nor those of others" \
    '[[ $(cat "$root/output") == "$(sorted kmod-nvidia-620.85.02-3.fc45.x86_64 nvidia-driver{,-libs}-620.85.02-1.fc45.x86_64)" ]]'

# What the first installation would do to the kernel, said before.
fake uname 'cat "'"$root"'/running"'
mkdir -p "$root/boot"
says_older() {
    local before="$1" status="$2" answer="$3"
    printf '%s\n' "$4" > "$root/running"
    rm -f "$root"/boot/vmlinuz-*
    for file in "${@:5}"; do touch "$root/boot/vmlinuz-$file"; done
    expected=$status run 0 older-kernel open
    expect "$before" '[[ $(grep -v "^pixodrome" "$root/output") == "$answer" && ! -s $root/dnf.log ]]'
}
newer=7.3.11-300.fc45.x86_64
says_older "the same kernel" 0 "" "$kernel" "$kernel" 0-rescue-abc
says_older "an older kernel in use" 0 "" "$old" "$old"
says_older "a newer kernel in use" 10 "$kernel $newer" "$newer" "$newer" "$kernel"
says_older "a newer Fedora kernel for the next start" 10 "$kernel $newer" "$old" "$old" "$newer"
says_older "a newer kernel of CachyOS, not in use" 0 "" "$old" "$old" 7.4.0-3.cachyos1.fc45.x86_64
says_older "a newer kernel of CachyOS in use" 10 "$kernel 7.4.0-3.cachyos1.fc45.x86_64" 7.4.0-3.cachyos1.fc45.x86_64 "$old"
touch "$root/no-labels"
says_older "no label" 12 "" "$kernel" "$kernel"
rm "$root/no-labels"

# Another driver comes instead: `leave` runs its commands without the locks.
cp "$locks" "$root/locks-before"; cp "$state" "$root/state-before"
signed=$kernel expected=1 run 9 leave dnf "do" -y --action=install nvidia-driver-630-1.fc45.x86_64
expect "leaving fails: the titles stay" '[[ $(title) == "[no NVIDIA driver] Fedora Linux" && -e $actions ]]'
expect "leaving fails: the locks and the state are as before" 'cmp "$locks" "$root/locks-before" && cmp "$state" "$root/state-before"'
printf '#!/usr/bin/bash\n[[ -e "%s" ]] || echo "$1" > "%s"\n' "$state" "$root/eac" > "$hooks/97-pixodrome-eac.install"
chmod +x "$hooks/97-pixodrome-eac.install"
signed=$kernel run 0 leave dnf "do" -y --action=install nvidia-driver-630-1.fc45.x86_64
expect "leaving: the entry for Easy Anti-Cheat follows, once the state is gone" '[[ $(cat "$root/eac") == refresh ]]'
rm "$hooks/97-pixodrome-eac.install"
expect "leaving: only the locks of the user stay" '[[ $(locked) == "$(sorted bash nvidia-gpu-firmware)" && ! -e $state ]]'
expect "leaving: the titles are the usual ones, and nothing changes them any more" \
    '[[ $(title) == "Fedora Linux" && ! -e $actions && ! -e $hooks/96-pixodrome-nvidia-titles.install ]]'
expect "leaving: the rule of the default kernel stays for the other driver" '"$here/system/pixodrome-default-kernel" check'
run 0 packages
expect "no package is named without the driver" '[[ ! -s $root/output ]]'
cp "$locks" "$root/locks-before"
run 0 leave dnf "do" -y --action=install nvidia-driver-640-1.fc45.x86_64
expect "leaving what is not there: the command runs, the locks stay" \
    'cmp "$locks" "$root/locks-before" && [[ $(cat "$root/dnf.log") == "do -y --action=install nvidia-driver-640-1.fc45.x86_64" ]]'
installed "${current[@]}"
run 0 leave dnf "do" -y --action=remove "${current[@]}" --action=install "${terra[@]}"
expect "another series of Terra: the options and the services are back too" 'settled "$again"'
expected=7 run 0 leave bash -c "exit 7"
expect "leaving returns the code of the command" true

# An error of dnf about the locks is not hidden, and nothing is replaced.
touch "$root/broken-locks"
expected=1 run 0 install open
expect "locks that dnf cannot write: nothing is changed" '[[ -z $(transactions) ]] && grep -q "cannot write the locks" "$root/output"'
rm "$root/broken-locks"

# Every transaction fails: the old driver and what the user locked stay.
installed "${rpmfusion[@]}" "${others[@]}"
for before in "" "written by the user"; do
    rm -f "$state" "$locks"
    [[ -z $before ]] || echo "$before" > "$locks"
    expected=1 run 9 install open
    expect "failure: no more than two attempts" '[[ $(transactions | wc -l) == 2 ]]'
    expect "failure: the locks are as before (${before:-none})" '[[ $(cat "$locks" 2> /dev/null) == "$before" ]]'
    expect "failure: no driver is noted, the default kernel stays" '[[ ! -e $state && ! -e $root/grubby ]]'
done
expect "failure: a missing file of locks stays missing" 'rm "$locks"; expected=1 run 9 install open; [[ ! -e $locks ]]'

# An unknown key that cannot be removed keeps the games out: the driver is not
# replaced for nothing. The same check comes before the request for the new key.
installed "${rpmfusion[@]}" "${others[@]}"
rm -f "$state" "$locks" "$root"/enrolled/*
refuses() {
    for command in "install open" check-mok; do
        # shellcheck disable=SC2086
        expected=1 run 0 $command
        expect "$1: $command refuses, and dnf is not asked" '[[ ! -s $root/dnf.log ]] && grep -q "'"$2"'" "$root/output"'
    done
}
accepts() {
    for command in "install open" check-mok; do
        rm -f "$state"
        # shellcheck disable=SC2086
        run 0 $command
        expect "$1: $command goes on" true
    done
}
echo another > "$root/enrolled/another"
refuses "no key of akmods" "was not found on this computer"
echo akmods > "$akmods"
refuses "another unknown key" "the unknown key is another one"
# Once the driver is there, only its own key matters.
echo "kernel=$kernel" > "$state"
signed=$kernel run 0 check-mok
expect "another unknown key, with the driver in place: check-mok goes on" true
rm "$state" "$root/enrolled/another"; cp "$akmods" "$root/enrolled/akmods"
accepts "the key of akmods"
echo another > "$root/enrolled/another"
refuses "the key of akmods and another unknown key" "another unknown key is enrolled"
rm "$root/enrolled/another"
# akmods has made another key since: the one that is enrolled can still be removed.
former="$root/var/lib/pixodrome/former-local-key.der"
mv "$akmods" "$former"; echo new > "$akmods"
accepts "the former key of akmods"
cp "$akmods" "$root/enrolled/new"
accepts "both keys of akmods"
echo another > "$root/enrolled/another"
refuses "both keys of akmods and another unknown key" "another unknown key is enrolled"
rm "$root/enrolled/another" "$root/enrolled/new" "$akmods"
accepts "the former key, and akmods has none"
rm "$root/enrolled/akmods" "$former"
accepts "no key"
cp "$ublue" "$root/enrolled/ublue"
accepts "the key of Universal Blue"
touch "$root/no-firmware"
accepts "keys that cannot be read"
# The key of Fedora, that shim adds to the list, has the same fingerprint as in the engine.
fedora="$(sed -n '/Fedora Secure Boot CA/{n;s/[^0-9a-f]//g;p}' "$here/crates/engine/src/detections/mok.rs")"
expect "the key of Fedora is recognised" '[[ ${#fedora} == 64 ]] && grep -q "$fedora" "$here/system/pixodrome-nvidia-signed"'

# akmods would add a module signed on the machine after the transaction.
fake pgrep 'exit 0'
fake timeout 'exit 124'
expected=1 run 0 install open
expect "akmods never ends: nothing is changed" '[[ -z $(transactions) ]]'
echo "ok   everything"
