#!/usr/bin/bash
# shellcheck disable=SC2016
# Tests the build of the NVIDIA module before the updates, in a fake root, with fake tools.
# The real ones are tried by tests/containers/nvidia-update.sh.
set -eu
here="$(cd "$(dirname "$0")/.." && pwd)"
export PIXODROME_ROOT; PIXODROME_ROOT="$(mktemp -d)"
trap 'rm -rf "${PIXODROME_ROOT:?}"' EXIT
# shellcheck source=tests/fake-nvidia
. "$here/tests/fake-nvidia"
export PATH="$PIXODROME_ROOT/bin:$PATH"
# Next to a fake program that knows the repositories.
libexec="$PIXODROME_ROOT/libexec"; mkdir "$libexec"
export system="$here/system"
ln -s "$here"/system/pixodrome-{module-build,driver-module,build-place,dnf-plan,akmods-key} "$libexec/"
printf '%s\n' '#!/usr/bin/bash' 'case $1 in options) printf "%s\n" --setopt=installonly_limit=0 "--setopt=from=$2" ;;
    latest) echo 7.3.0-300.fc45.x86_64 ;; packages) printf "%s-$2\n" kernel-core kernel-modules kernel-devel ;;
    room) exec "$system/pixodrome-fedora-kernel" room ;; esac' > "$libexec/pixodrome-fedora-kernel"
chmod +x "$libexec/pixodrome-fedora-kernel"
script="$libexec/pixodrome-module-build"
work="$PIXODROME_ROOT/var/lib/pixodrome/module"
lib="$PIXODROME_ROOT/lib/modules" headers="$PIXODROME_ROOT/usr/src/kernels"
fail() { echo "FAIL $what: $*"; sed 's/^/     /' "$PIXODROME_ROOT/output"; exit 1; }
ok() { echo "ok   $what"; }
runs() { "$script" "$@" > "$PIXODROME_ROOT/output" 2>&1; }
is() { [[ $1 == "$2" ]] || fail "expected '$2', got '$1'"; }
calls() { xargs < "$PIXODROME_ROOT/calls"; : > "$PIXODROME_ROOT/calls"; }

# The installed packages, one on each line: a name, or a name with its version.
fake rpm 'installed="$PIXODROME_ROOT/packages"
case "$1" in
    -qa) cat "$PIXODROME_ROOT/version" ;;
    -qf) echo kernel-core ;;
    -E) echo 45 ;;
    -qpR) cat "$PIXODROME_ROOT/requires" 2> /dev/null || true ;;
    -q) for name in "${@:2}"; do [[ $name != --whatprovides ]] || continue; [[ $name != rpm ]] || continue
        if [[ $name == kernel-devel-uname-r ]]; then grep -q "^kernel-devel-[0-9]" "$installed" || exit 1; continue; fi
        grep -qxF -- "$name" "$installed" || exit 1; done ;;
esac'
# The plan of the update, the headers that come and leave, and the package of the driver.
fake dnf 'excluded=
for word; do [[ $word != --setopt=excludepkgs=* ]] || excluded=${word#*excludepkgs=}; done
case " $* " in
    *" --assumeno "*)
        while IFS= read -r line; do
            read -r name _ <<< "$line"
            for pattern in ${excluded//,/ }; do [[ $line != " "* || $name != $pattern ]] || continue 2; done
            echo "$line"
        done < "$PIXODROME_ROOT/plan"
        echo "Operation aborted by the user." >&2; exit 1 ;;
    *" repoquery "*) [[ ! -e $PIXODROME_ROOT/offline ]] || exit 1; grep -F -- "${*: -1}" "$PIXODROME_ROOT/available" || true; exit ;;
    *" download "*) touch "$3/${*: -1}.rpm" ;;
esac
echo "$1 $(printf "%s\n" "${@:2}" | grep -v "skip_if\|^-y\|^/" | xargs)" >> "$PIXODROME_ROOT/calls"
kernels="$PIXODROME_ROOT/usr/src/kernels"
case "$1" in
    install) [[ ! -e $PIXODROME_ROOT/offline ]] || exit 1; for name; do [[ $name != *-devel-* ]] || {
        echo "$name" >> "$PIXODROME_ROOT/packages"; mkdir -p "$kernels/${name#*-devel-}"; }; done ;;
    remove) for name in "${@:4}"; do
        sed -i "/^$name\$/d" "$PIXODROME_ROOT/packages"; name="${name#*-devel-}"; rmdir "${kernels:?}/${name:?}"; done ;;
esac'
# The key of Terra, once imported, makes the signature valid.
fake rpmkeys 'if [[ $1 == --import ]]; then cp "$2" "$PIXODROME_ROOT/signature"; else cat "$PIXODROME_ROOT/signature"; fi'
fake rpm2cpio 'cat "$1"'
# The package of a module is this module here, and any other one is empty.
fake cpio 'cat > file; if [[ -s file ]]; then mkdir -p lib/modules; mv file lib/modules/nvidia.ko
else rm file; mkdir -p usr/src/akmods; echo new > usr/src/akmods/new.src.rpm; fi'
# The free space of /tmp, of the disk and of /boot, in MiB.
export free_tmp=9000 free_disk=9000 free_boot=2000
fake df 'echo Avail; case "${*: -1}" in /tmp) free=$free_tmp ;; */boot) free=$free_boot ;; *) free=$free_disk ;; esac; echo $((free * 1024 * 1024))'
fake chown 'true'
fake kmodgenca 'echo key >> "$PIXODROME_ROOT/calls"'
fake systemctl 'true'
# akmodsbuild: a kernel without its link, or that is broken, gets nothing.
fake systemd-run 'case " $* " in *" --property=PrivateTmp=yes "*) ;; *) place=" on the disk"
    for word; do [[ $word != --property=BindPaths=*:/tmp ]] || { directory="${word#*=*=}"; [[ -d ${directory%:/tmp} ]] || exit 3; }; done
    [[ $directory == "$PIXODROME_ROOT"/var/tmp/* ]] || exit 3 ;; esac
while [[ $1 != --kernels ]]; do shift; done
kernel=$2 results=$4 log=$6 source=$7
echo "built $kernel from $(cat "$source")$place" >> "$PIXODROME_ROOT/calls"
[[ $(readlink "$PIXODROME_ROOT/lib/modules/$kernel/build") == */usr/src/kernels/$kernel ]] || exit 2
if [[ -e $PIXODROME_ROOT/broken ]]; then
    if [[ -s $PIXODROME_ROOT/broken ]]; then { echo "CC a.o"; cat "$PIXODROME_ROOT/broken"; } > "$log"
    elif [[ ! -e $PIXODROME_ROOT/mute ]]; then printf "%s\n" "CC a.o" "nv.c:1:2: error: unknown thing" > "$log"; fi
    [[ ! -e $PIXODROME_ROOT/stops ]] || "$PIXODROME_ROOT/script" stop
    exit 1
fi
cp "$PIXODROME_ROOT/module.ko" "$results/kmod-nvidia$(cat "$PIXODROME_ROOT/suffix")-$kernel-9-1.x86_64.rpm"'
ln -s "$script" "$PIXODROME_ROOT/script"
write_module "$PIXODROME_ROOT/module.ko"

plan() { printf '%s\n' "$@" "" "Transaction Summary:" " Installing: 9 packages" > "$PIXODROME_ROOT/plan"; }
# Terra, its driver for this series, and these kernels with their headers and their module.
computer() {
    rm -rf "${PIXODROME_ROOT:?}/"{lib,usr,var,calls,broken,stops}
    : > "$PIXODROME_ROOT/calls"; : > "$PIXODROME_ROOT/available"
    printf '%s' "$1" > "$PIXODROME_ROOT/suffix"
    printf '%s\n' "akmod-nvidia$1" "nvidia-driver$1" kernel-core kernel-devel-matched > "$PIXODROME_ROOT/packages"
    echo 620.1 > "$PIXODROME_ROOT/version"
    echo "a.rpm: digests signatures OK" > "$PIXODROME_ROOT/signature"
    mkdir -p "$PIXODROME_ROOT/var/tmp" "$PIXODROME_ROOT/usr/src/akmods" "$PIXODROME_ROOT/etc/pki/akmods/certs"
    touch "$PIXODROME_ROOT/etc/pki/akmods/certs/public_key.der"
    echo installed > "$PIXODROME_ROOT/usr/src/akmods/old.src.rpm"
    ln -s old.src.rpm "$PIXODROME_ROOT/usr/src/akmods/nvidia$1-kmod.latest"
    local kernel
    for kernel in "${@:2}"; do
        mkdir -p "$lib/$kernel" "$headers/$kernel"
        touch "$lib/$kernel/vmlinuz"
        ln -s "/usr/src/kernels/$kernel" "$lib/$kernel/build"
        echo "kernel-devel-$kernel" >> "$PIXODROME_ROOT/packages"
        module "$kernel" 620.1
    done
}
old=7.1.0-300.fc45.x86_64 used=7.2.0-300.fc45.x86_64 new=7.3.0-300.fc45.x86_64
cachy=7.4.0-2.cachylts1.fc45.x86_64
kernel_comes=("Installing:" " kernel-core x86_64 0:7.3.0-300.fc45 updates 1.0 MiB"
    " kernel-modules-core x86_64 0:7.3.0-300.fc45 updates 1.0 MiB")
driver_comes=("Upgrading:" " akmod-nvidia x86_64 3:620.2-1.fc45 terra-nvidia 1.0 MiB"
    "   replacing akmod-nvidia x86_64 3:620.1-1.fc45 terra-nvidia 1.0 MiB")

card 0x10de
what="the driver of Terra and its card"; computer "" $used
runs needed || fail "not needed"; ok
what="no card"; card 0x1002; ! runs needed || fail "needed"; card 0x10de; ok
what="the signed driver, which is not built here"
echo nvidia-driver > "$PIXODROME_ROOT/packages"
! runs needed || fail "needed"; ok
what="another driver, or none"; computer "" $used; echo akmod-nvidia > "$PIXODROME_ROOT/packages"
! runs needed || fail "needed"; ok

what="neither the driver nor a kernel changes"; computer "" $used
plan "Upgrading:" " kernel-headers x86_64 0:7.3.0-300.fc45 updates 1.0 MiB" "Skipping packages with conflicts:" "${kernel_comes[1]}"
runs prepare || fail "fails"
is "$("$script" kernels)" ""; is "$(calls)" ""; ok

what="a new kernel: only its module, from the installed driver"
computer "" $used; plan "${kernel_comes[@]}"
runs prepare || fail "fails"
is "$("$script" kernels)" "build $new"
is "$(calls)" "install --setopt=installonly_limit=0 kernel-devel-$new"
runs build $new || fail "is not built"
is "$(calls)" "built $new from installed"
[[ ! -e $lib/$new ]] || fail "its directory stays"
[[ $(stat --format=%a "$work"/kmod-*.rpm) == 600 && ! -e $work/build ]] || fail "wrong files"
is "$("$script" arguments | xargs)" "--action=install $work/kmod-nvidia-$new-9-1.x86_64.rpm"; ok

what="the key that signs the module is created first, if it is missing"
computer "" $used; plan "${kernel_comes[@]}"; rm "$PIXODROME_ROOT/etc/pki/akmods/certs/public_key.der"
runs prepare || fail "fails"
is "$(calls)" "install --setopt=installonly_limit=0 kernel-devel-$new key"
runs build $new || fail "is not built"; calls > /dev/null; ok

what="a second preparation builds nothing again"
runs prepare || fail "fails"
is "$("$script" kernels)" "ready $new"; is "$(calls)" ""; ok

what="once DNF has the modules, only the note about the headers stays"
runs copied || fail "fails"; is "$(ls "$work")" headers; ok
what="the headers leave at the next update if their kernel did not come"
plan "Upgrading:"; runs prepare || fail "fails"
is "$(calls)" "remove --no-autoremove kernel-devel-$new"; ok

what="the headers of an installed kernel stay"
computer "" $used; plan "${kernel_comes[@]}"; runs prepare; runs copied; calls > /dev/null
mkdir -p "$lib/$new"; touch "$lib/$new/vmlinuz"; plan "Upgrading:"
runs prepare || fail "fails"; is "$(calls)" ""; [[ ! -e $work/headers ]] || fail "still noted"; ok

what="a new driver: a module for each kernel that stays, from its new source"
computer "" $old $used
plan "${driver_comes[@]}" "${kernel_comes[@]}" " kernel-cachyos-lts-core x86_64 0:7.4.0-2.cachylts1.fc45 copr 1.0 MiB" \
    "Removing:" " kernel-core x86_64 0:7.1.0-300.fc45 updates 1.0 MiB"
runs prepare || fail "fails"
# Those that stay come first: if one fails, the new driver waits, and the others need the older one.
is "$("$script" kernels | xargs)" "build $used build $new build $cachy"
is "$(calls)" "install --setopt=installonly_limit=0 kernel-devel-$new kernel-cachyos-lts-devel-$cachy download --destdir akmod-nvidia-620.2-1.fc45.x86_64"
for kernel in $new $cachy $used; do runs build "$kernel" || fail "$kernel is not built"; done
is "$(calls)" "built $new from new built $cachy from new built $used from new"
[[ -L $lib/$used/build && ! -e $lib/$cachy ]] || fail "wrong links"; ok
what="the headers of the kernel that leaves go with it"
is "$("$script" arguments | grep -A9 remove | xargs)" "--action=remove kernel-devel-$old"; ok

what="the 580 series"; computer -580xx $used
plan "${driver_comes[@]//akmod-nvidia/akmod-nvidia-580xx}"
runs prepare || fail "fails"; is "$("$script" kernels)" "build $used"
runs build $used || fail "is not built"
is "$("$script" arguments | xargs)" "--action=install $work/kmod-nvidia-580xx-$used-9-1.x86_64.rpm"; ok

what="a source that nobody signed is refused"; computer "" $used; plan "${driver_comes[@]}"
for signature in "a.rpm: digests OK" "a.rpm: digests SIGNATURES NOT OK"; do
    echo "$signature" > "$PIXODROME_ROOT/signature"
    ! runs prepare || fail "accepted"
    [[ ! -e $work/driver.src.rpm ]] || fail "kept"
done; ok

for folder in usr/share/pki/rpm-gpg etc/pki/rpm-gpg; do
    what="the key of Terra is found in /$folder"; computer "" $used; plan "${driver_comes[@]}"
    echo "a.rpm: digests SIGNATURES NOT OK" > "$PIXODROME_ROOT/signature"
    mkdir -p "$PIXODROME_ROOT/$folder"
    echo "a.rpm: digests signatures OK" > "$PIXODROME_ROOT/$folder/RPM-GPG-KEY-terra45-nvidia"
    runs prepare || fail "the driver is refused"
    rm -r "${PIXODROME_ROOT:?}/$folder"; ok
done

without_headers() { sed -i "/devel-$1/d" "$PIXODROME_ROOT/packages"; rmdir "${headers:?}/${1:?}"; }
what="a kernel without headers that never had the driver is left alone"
computer "" $old $used; plan "${driver_comes[@]}"; without_headers $old; no_module $old
runs prepare || fail "fails"; is "$("$script" kernels)" "build $used"; ok
what="its headers come if they are available"; echo "kernel-devel-$old" > "$PIXODROME_ROOT/available"; calls > /dev/null
runs prepare || fail "fails"
is "$("$script" kernels | xargs)" "build $old build $used"
is "$(calls)" "install --setopt=installonly_limit=0 kernel-devel-$old"; ok

what="a failure says why, and leaves nothing"; computer "" $used; plan "${kernel_comes[@]}"; runs prepare
touch "$PIXODROME_ROOT/broken"
! runs build $new || fail "succeeds"
grep -qx 'nv.c:1:2: error: unknown thing' "$PIXODROME_ROOT/output" || fail "no reason"
grep -q 'CC a.o' "$PIXODROME_ROOT/var/log/pixodrome/nvidia-$new.log" || fail "no log"
is "$(grep -c . "$PIXODROME_ROOT/output")" 3
[[ ! -e $lib/$new && ! -e $work/build && -z $(compgen -G "$work/*nvidia*.rpm") ]] || fail "files stay"
calls > /dev/null; runs clean || fail "cannot clean"
is "$(calls)" "remove --no-autoremove kernel-devel-$new"
[[ ! -e $work && ! -e $headers/$new && -e $headers/$used ]] || fail "wrong files after the cleaning"; ok

what="without an error of a compiler, the end of the messages says why"
runs prepare; echo "cannot write: No space left on device" > "$PIXODROME_ROOT/broken"
! runs build $new || fail "succeeds"
grep -qx 'cannot write: No space left on device' "$PIXODROME_ROOT/output" || fail "no reason"; ok

# What is held back: the packages of the plan that do not come, after the reasons.
held="$PIXODROME_ROOT/var/lib/pixodrome/held-back"
held() { xargs < "$held"; }
fails() { touch "$PIXODROME_ROOT/broken"; ! runs build "$1" || fail "$1 is built"; rm "$PIXODROME_ROOT/broken"; }
again() { : > "$PIXODROME_ROOT/calls"; runs prepare again || fail "fails"; }
kernel_waits="--setopt=excludepkgs=kernel,kernel-core,kernel-modules*,kernel-devel*"
app_comes=("Upgrading:" " app x86_64 0:2-1.fc45 updates 1.0 MiB")

what="the driver does not build for the new kernel: only this kernel waits"
computer "" $used; plan "${kernel_comes[@]}" "${app_comes[@]}" " kernel-tools x86_64 0:7.3.0-300.fc45 updates 1.0 MiB"
runs prepare || fail "fails"; [[ ! -e $held ]] || fail "holds something"
fails $new; again
is "$("$script" kernels)" ""; is "$(calls)" "remove --no-autoremove kernel-devel-$new"
is "$("$script" arguments)" "$kernel_waits"
is "$(held)" "for akmod-nvidia kernel $new not-built $new log $new package kernel-core 7.3.0-300.fc45.x86_64 package kernel-modules-core 7.3.0-300.fc45.x86_64"
[[ $(stat --format=%a "$held") == 644 ]] || fail "not readable by everyone"; ok
what="a build that left no messages names no file, even after one that did"
runs prepare; touch "$PIXODROME_ROOT/mute"; fails $new; rm "$PIXODROME_ROOT/mute"; again
! grep "^log" "$held" || fail "names a log"
[[ ! -e $PIXODROME_ROOT/var/log/pixodrome/nvidia-$new.log ]] || fail "the older log stays"; ok
runs prepare; fails $new; again

only_held() { runs only-held < "$PIXODROME_ROOT/plan"; }
what="nothing else waits, once the rest is installed"
runs copied; ! only_held || fail "the rest is forgotten"; plan "${kernel_comes[@]}"; only_held || fail "it does"; ok
what="a newer kernel deserves another try"
plan "${kernel_comes[@]//7.3.0-300/7.3.1-300}"; ! only_held || fail "it is held too"; ok
what="another driver could build"; plan "${kernel_comes[@]}"
sed -i 's/$/-580xx/' "$PIXODROME_ROOT/packages"; ! only_held || fail "still held"
sed -i 's/-580xx$//' "$PIXODROME_ROOT/packages"; ok
what="the next update tries again"; runs prepare || fail "fails"
is "$("$script" kernels)" "build $new"; [[ ! -e $held ]] || fail "still held"
runs build $new || fail "is not built"; ok

what="the new driver builds for the current kernel only: the new kernel waits, and nothing is built twice"
computer "" $used; plan "${driver_comes[@]}" "${kernel_comes[@]}"; runs prepare
runs build $used || fail "is not built"; fails $new; again
is "$("$script" kernels)" "ready $used"
is "$("$script" arguments | xargs)" "$kernel_waits --action=install $work/kmod-nvidia-$used-9-1.x86_64.rpm"; ok

driver_waits="--setopt=excludepkgs=akmod-nvidia,nvidia-driver"
what="the new driver does not build for the current kernel: it waits, and the new kernel gets the older one"
computer "" $used; plan "${driver_comes[@]}" " nvidia-driver x86_64 3:620.2-4.fc45 terra-nvidia 1.0 MiB" "${kernel_comes[@]}"
runs prepare; fails $used; again
is "$("$script" kernels)" "build $new"; runs build $new || fail "is not built"
is "$(tail -n 1 "$PIXODROME_ROOT/calls")" "built $new from installed"
is "$("$script" arguments | xargs)" "$driver_waits --action=install $work/kmod-nvidia-$new-9-1.x86_64.rpm"
is "$(held)" "for akmod-nvidia driver 620.2-1.fc45 not-built $used log $used package akmod-nvidia 620.2-1.fc45.x86_64 package nvidia-driver 620.2-4.fc45.x86_64"; ok
what="the older driver does not build for the new kernel either: both wait"
computer "" $used; plan "${driver_comes[@]}" "${kernel_comes[@]}"; runs prepare; fails $used; again; fails $new; again
is "$("$script" kernels)" ""; is "$("$script" arguments)" "--setopt=excludepkgs=akmod-nvidia,${kernel_waits#*=*=}"
is "$(grep -v "^package\|^log" "$held" | xargs)" "for akmod-nvidia driver 620.2-1.fc45 not-built $used kernel $new not-built $new"; ok

what="a kernel that waited for the new driver is tried with the older one"
computer "" $old $used; plan "${driver_comes[@]}" "${kernel_comes[@]}" "Removing:" " kernel-core x86_64 0:7.1.0-300.fc45 updates 1.0 MiB"
runs prepare; is "$("$script" kernels | xargs)" "build $used build $new"; runs build $used; fails $new
# It no longer takes the place of the oldest one.
plan "${driver_comes[@]}" "${kernel_comes[@]}"; again
is "$("$script" kernels | xargs)" "build $old ready $used"; fails $old; again
is "$("$script" kernels)" "build $new"; is "$("$script" arguments 2> /dev/null)" "--setopt=excludepkgs=akmod-nvidia"; ok

what="a kernel that never had the driver holds nothing back"
computer "" $old $used; no_module $old; plan "${driver_comes[@]}"; runs prepare; fails $old; again
is "$("$script" kernels)" "build $used"; [[ ! -e $held ]] || fail "holds something"; ok

what="a kernel of CachyOS that the 580 series never builds for only holds back its own updates"
stuck=7.4.0-1.cachyos1.fc45.x86_64 next=7.4.1-1.cachyos1.fc45.x86_64
computer -580xx $used $cachy $stuck; no_module $stuck
plan "${driver_comes[@]//akmod-nvidia/akmod-nvidia-580xx}" " kernel-cachyos-core x86_64 0:${next%.x86_64} copr 1.0 MiB" "${app_comes[1]}"
runs prepare; is "$("$script" kernels | xargs)" "build $used build $stuck build $cachy build $next"
runs build $used; fails $stuck; again; runs build $cachy; fails $next; again
is "$("$script" kernels | xargs)" "ready $used ready $cachy"
is "$("$script" arguments | head -n 1)" "--setopt=excludepkgs=kernel-cachyos,kernel-cachyos-core,kernel-cachyos-modules*,kernel-cachyos-devel*"
is "$(held)" "for akmod-nvidia-580xx kernel $next not-built $next log $next package kernel-cachyos-core $next"; ok

what="a kernel that would lose its driver, without headers any more: the new driver waits"
computer "" $old $used; without_headers $old; plan "${driver_comes[@]}" "${kernel_comes[@]}"
runs prepare || fail "fails"
is "$("$script" kernels)" "build $new"
is "$(head -n 2 "$held" | xargs)" "for akmod-nvidia driver 620.2-1.fc45 no-headers $old"; ok
what="without an answer about these headers, nothing is decided"
computer "" $old $used; without_headers $old; plan "${driver_comes[@]}"; touch "$PIXODROME_ROOT/offline"
! runs prepare || fail "succeeds"; rm "$PIXODROME_ROOT/offline"; ok

what="the newest kernel of Fedora that stays gets the module that it lacks"
computer "" $old $used $cachy; no_module $used; no_module $old; plan "${app_comes[@]}"
is "$("$script" space <<< "in app 0:1-1.x86_64" | head -n 1)" "room 943718400 /tmp"
runs prepare || fail "fails"; is "$("$script" kernels)" "build $used"
runs build $used || fail "is not built"
is "$("$script" arguments | xargs)" "--action=install $work/kmod-nvidia-$used-9-1.x86_64.rpm"; ok
what="not if a newer one comes"; plan "${kernel_comes[@]}"; runs prepare; is "$("$script" kernels)" "build $new"; ok
what="if it does not build, nothing waits for it, and it is not tried again with this driver"
plan "${app_comes[@]}"; runs clean; runs prepare; fails $used; again
is "$("$script" kernels)" ""; [[ ! -e $held ]] || fail "holds something"
runs prepare; is "$("$script" kernels)" ""
is "$(cat "$PIXODROME_ROOT/var/lib/pixodrome/driver-not-built")" "$used 620.1"
echo 620.2 > "$PIXODROME_ROOT/version"; runs prepare; is "$("$script" kernels)" "build $used"; ok
# What pixodrome-default-kernel notes: the kernel that waits, then the one that is kept.
keeps() { mkdir -p "$PIXODROME_ROOT/var/lib/pixodrome"; echo "$1 $2" > "$PIXODROME_ROOT/var/lib/pixodrome/waiting-kernel"; }
failures="$PIXODROME_ROOT/var/lib/pixodrome/driver-not-built"
what="as long as an older kernel is kept, each update tries the newest one again"
computer "" $old $used; no_module $used; keeps $used $old; echo "$used 620.1" > "$failures"; plan "${app_comes[@]}"
is "$("$script" space <<< "in app 0:1-1.x86_64" | head -n 1)" "room 943718400 /tmp"
runs prepare || fail "fails"; is "$("$script" kernels)" "build $used"
fails $used; again; is "$("$script" kernels)" ""; [[ ! -e $held ]] || fail "holds something"
is "$(cat "$failures")" "$used 620.1"
runs prepare; is "$("$script" kernels)" "build $used"
runs build $used || fail "is not built"
is "$("$script" arguments | xargs)" "--action=install $work/kmod-nvidia-$used-9-1.x86_64.rpm"; ok
what="but not after a newer one that has just failed"
computer "" $old $used; no_module $used; keeps $used $old; echo "$used 620.1" > "$failures"; plan "${kernel_comes[@]}"
runs prepare; is "$("$script" kernels)" "build $new"; fails $new; again
is "$("$script" kernels)" ""; is "$(held | cut -d " " -f 3-6)" "kernel $new not-built $new"; ok
what="a kernel of CachyOS that waits does not have the spare one tried again"
computer "" $old $used $cachy; no_module $used; keeps $cachy $used; echo "$used 620.1" > "$failures"; plan "${app_comes[@]}"
runs prepare; is "$("$script" kernels)" ""; ok
what="nor one that has its module, and only waits for its key"
computer "" $old $used; keeps $used $old; echo "$used 620.1" > "$failures"; plan "${app_comes[@]}"
runs prepare; is "$("$script" kernels)" ""; ok
what="with a new driver, the kernel that it is not built for is noted too"
computer "" $old $used; no_module $used; keeps $used $old; echo "$used 620.1" > "$failures"; plan "${driver_comes[@]}"
runs prepare; is "$("$script" kernels | xargs)" "build $old build $used" 
runs build $old; fails $used; again
is "$("$script" kernels)" "ready $old"; is "$(xargs < "$failures")" "$used 620.1 $used 620.2"; ok

what="without its headers either, the update goes on"
computer "" $used; no_module $used; without_headers $used; plan "${app_comes[@]}"
runs prepare || fail "fails"; is "$("$script" kernels)" ""; ok

what="before the driver of the other series, which is not installed yet"
computer -580xx $used; echo akmods >> "$PIXODROME_ROOT/packages"; : > "$PIXODROME_ROOT/suffix"
echo akmod-nvidia-620.2-1.fc45.x86_64 > "$PIXODROME_ROOT/available"
is "$("$script" fetch current)" 620.2
is "$(calls)" "install --setopt=installonly_limit=0 akmods download --destdir --repo=terra-nvidia akmod-nvidia-620.2-1.fc45.x86_64"
runs build $used || fail "is not built"; is "$(calls)" "built $used from new"
is "$("$script" built $used)" "$work/kmod-nvidia-$used-9-1.x86_64.rpm"
runs copied; is "$(ls -A "$work")" ""; ok
what="with what the driver needs to be built, but not what comes with it"
printf '%s\n' /bin/sh akmods "gcc-c++ >= 15" "nvidia-kmod-common >= 3:620.2" "rpmlib(CompressedFileNames) <= 3.0.4-1" > "$PIXODROME_ROOT/requires"
runs fetch current || fail "fails"
is "$(calls)" "install --setopt=installonly_limit=0 akmods download --destdir --repo=terra-nvidia akmod-nvidia-620.2-1.fc45.x86_64 install gcc-c++"
echo gcc-c++ >> "$PIXODROME_ROOT/packages"; runs fetch current || fail "fails"
[[ "$(calls)" != *gcc* ]] || fail "installs it again"; rm "$PIXODROME_ROOT/requires"; ok
what="with the headers of the kernel in use, if they are available"
fake uname "echo $used"; without_headers $used; echo "kernel-devel-$used" >> "$PIXODROME_ROOT/available"; calls > /dev/null
runs fetch current || fail "fails"
is "$(calls | cut -d " " -f 1-4)" "install --setopt=installonly_limit=0 akmods kernel-devel-$used"; ok
what="akmods brings the newest kernel of Fedora, for its headers: whole"
whole="kernel-core-$new kernel-modules-$new kernel-devel-$new"
sed -i /^kernel-devel-matched$/d "$PIXODROME_ROOT/packages"
runs fetch current || fail "fails"
is "$(calls | cut -d " " -f 1-6)" "install --setopt=installonly_limit=0 akmods $whole"; ok
what="without enough room in /boot for this kernel, nothing comes"; free_boot=20
! runs fetch current || fail "succeeds"; is "$(calls)" ""
grep -qF "/boot has 20 MiB left" "$PIXODROME_ROOT/output" || fail "no reason"; ok
what="this kernel is there: only its headers come, which need no room in /boot"
mkdir "$lib/$new"; touch "$lib/$new/vmlinuz"; runs fetch current || fail "fails"; rm -r "${lib:?}/$new"; free_boot=2000; calls > /dev/null; ok
what="with CachyOS alone, akmods needs no kernel of Fedora"
sed -i "/^kernel-core$/d" "$PIXODROME_ROOT/packages"
runs fetch current || fail "fails"
is "$(calls | cut -d " " -f 1-4)" "install --setopt=installonly_limit=0 akmods download"; ok
what="but it does without any headers"
sed -i "/^kernel-devel-/d" "$PIXODROME_ROOT/packages"
rm -r "$PIXODROME_ROOT/usr/src/kernels/"*; fake uname "echo 7.0.0-1.fc45.x86_64"
runs fetch current || fail "fails"
is "$(calls | cut -d " " -f 1-6)" "install --setopt=installonly_limit=0 akmods $whole"; ok
what="for a kernel that is not installed, from the installed driver"
computer -580xx $used; echo 580.196.11 > "$PIXODROME_ROOT/version"
is "$("$script" fetch installed)" 580.196.11; is "$(calls)" ""
runs headers $new || fail "no headers"
is "$(calls)" "install --setopt=installonly_limit=0 --setopt=from=$new kernel-devel-$new"
runs headers $new || fail "fails again"; is "$(calls)" ""
runs build $new || fail "is not built"; is "$(calls)" "built $new from installed"
is "$("$script" built $new)" "$work/kmod-nvidia-580xx-$new-9-1.x86_64.rpm"
[[ ! -e $lib/$new ]] || fail "its directory stays"; ok
what="its headers leave if it does not come, and no others"
runs headers $old || fail "no headers"; calls > /dev/null
runs drop $new || fail "fails"; is "$(calls)" "remove --no-autoremove kernel-devel-$new"
is "$(cat "$work/headers")" "kernel-devel-$old $old"
runs copied; runs clean || fail "fails"; is "$(calls)" "remove --no-autoremove kernel-devel-$old"; ok
what="the headers of an installed kernel stay"; computer -580xx $used; without_headers $used
runs fetch installed; runs headers $used || fail "no headers"; calls > /dev/null
runs drop $used || fail "fails"; is "$(calls)" ""; [[ ! -e $work/headers ]] || fail "stays noted"; ok
what="headers that cannot be downloaded"; computer -580xx $used; runs fetch installed; touch "$PIXODROME_ROOT/offline"
! runs headers $new || fail "succeeds"; [[ ! -e $work/headers ]] || fail "stays noted"; rm "$PIXODROME_ROOT/offline"; ok
what="the next update forgets it"; computer "" $used; plan "${app_comes[@]}"; runs prepare || fail "fails"; [[ ! -e $work/series ]] || fail "stays"; ok

what="a module that is cut short is not kept, and the next update tries again"
computer "" $old $used; no_module $used; plan "${app_comes[@]}"; runs prepare; write_module "$PIXODROME_ROOT/module.ko" 100
code=0; runs build $used || code=$?; is $code 28
grep -q "is cut short" "$PIXODROME_ROOT/output" || fail "no reason"
[[ -z $(compgen -G "$work/*nvidia*.rpm") && ! -e $work/build ]] || fail "it stays"
again; is "$("$script" kernels)" ""; [[ ! -e $PIXODROME_ROOT/var/lib/pixodrome/driver-not-built ]] || fail "it is not tried again"
write_module "$PIXODROME_ROOT/module.ko"; runs prepare; is "$("$script" kernels)" "build $used"; ok

what="/tmp is too small: the module is built on the disk"; free_tmp=899; calls > /dev/null
is "$("$script" space <<< "in app 0:1-1.x86_64" | head -n 1)" "room 943718400 /var/tmp"
runs build $used || fail "is not built"; is "$(calls)" "built $used from installed on the disk"
is "$(ls -A "$PIXODROME_ROOT/var/tmp")" ""; ok
what="the disk too: nothing is built"; free_disk=899; runs clean; runs prepare; calls > /dev/null
is "$("$script" space <<< "in app 0:1-1.x86_64" | head -n 1)" "room 943718400 /var/tmp"
code=0; runs build $used || code=$?; is $code 28; is "$(calls)" ""
grep -q "^Not enough space to build the NVIDIA driver: it takes 900 MiB, and 899 MiB are free" "$PIXODROME_ROOT/output" || fail "no reason"
again; is "$("$script" kernels)" ""; [[ ! -e $PIXODROME_ROOT/var/lib/pixodrome/driver-not-built ]] || fail "it is not tried again"
free_tmp=9000 free_disk=9000; ok
what="what a build that was killed left on the disk goes away"
mkdir "$PIXODROME_ROOT/var/tmp/pixodrome-module.1234"; runs prepare || fail "fails"
is "$(ls -A "$PIXODROME_ROOT/var/tmp")" ""; ok

what="a stop is not a failure to explain"; computer "" $used; plan "${kernel_comes[@]}"; runs prepare
touch "$PIXODROME_ROOT/broken" "$PIXODROME_ROOT/stops"
! runs build $new || fail "succeeds"
[[ ! -s $PIXODROME_ROOT/output && ! -e $lib/$new && ! -e $work/build ]] || fail "says something, or leaves files"; ok

what="the link of a build that was killed goes away"
mkdir -p "$lib/$new"; ln -s /usr/src/kernels/$new "$lib/$new/build"
runs clean || fail "fails"; [[ ! -e $lib/$new && -L $lib/$used/build ]] || fail "wrong links"; ok

what="the space that a new kernel takes"; computer "" $used
is "$("$script" space <<< "in kernel-core 0:$new" | xargs)" \
    "headers kernel-devel-$new room 943718400 /tmp room 25165824 /var/lib room 12582912 /usr"; ok
what="the space for a new driver of the 580 series"; computer -580xx $old $used
is "$(printf '%s\n' "in akmod-nvidia-580xx 3:580.2-1.fc45.x86_64" "out kernel-core 0:$old" | "$script" space | xargs)" \
    "again akmod-nvidia-580xx-580.2-1.fc45.x86_64 room 3145728000 /tmp room 1027604480 /var/lib room 94371840 /usr"; ok
what="no space without a change for the driver, or without it"
is "$("$script" space <<< "in app 0:1-1.x86_64")" ""
: > "$PIXODROME_ROOT/packages"; is "$("$script" space <<< "in kernel-core 0:$new")" ""; ok
