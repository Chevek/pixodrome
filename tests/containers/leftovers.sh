#!/usr/bin/bash
# Really replaces leftovers, or leaves them in place, in rootless containers of
# Fedora 44 and 45: installs them, runs the commands that the plan gives, then
# looks at the packages. Slow and needs the network, hence apart from the other
# tests.
#
#   tests/containers/leftovers.sh [OPTION]... [44|45]... [CASE]...     default: everything
#
#   --jobs N        containers at the same time, both versions together
#   --compilers N   compilers at the same time in each container
#   --part K/N      only one of N parts of the cases, that take about the same time
#   --list          only shows the versions and the cases that would run
#
# Without --jobs and --compilers, common.sh takes them from the processors, the memory and
# the disk that are free.
#
# A container has neither systemd nor a graphics card: a restarted service is
# only noted, and the card is a fake one, shown through /sys. The modules of the
# NVIDIA driver are really built, for the kernel of the container. The firmware is
# fake too, and so is mokutil: no key is enrolled or deleted.
#
# The commands of the catalogue run under the control of the DNF transactions, as in
# an application: it only accepts the removals that the catalogue declares, and DNF
# must run nothing else than what it accepted. as_pixodrome only imitates the root
# helper, which would refuse these fake machines: apply.sh tries the real one.
#
# Several cases run at the same time, and the longest ones start first. A case that fails
# does not stop the others. Several runs of this script can go on at once.
# What is downloaded is kept for the next cases and the next runs, two weeks at most, in
# PIXODROME_TEST_CACHE (default: ~/.cache/pixodrome-tests): the packages, and the images of
# the signed driver, about 800 MB for each series and version of Fedora. Each case has its
# own copy of the packages, which takes no space on Btrfs or XFS. The lists of the
# repositories are read again at every run, and dnf still checks each package that it takes
# from there. The directory can be deleted when nothing runs.
set -euo pipefail
here="$(cd "$(dirname "$0")/../.." && pwd)"
# shellcheck source=tests/containers/common.sh
. "$here/tests/containers/common.sh"
image=registry.fedoraproject.org/fedora
all_versions=(44 45)
all_cases=(no_answer lact mesa_freeworld kernel_headers intel_drivers codecs_new codecs_rpmfusion codecs_mesa
    nvidia_rpmfusion nvidia_rpmfusion_580xx
    signed_rpmfusion signed_terra signed_terra_580xx
    signed_update series_terra series_signed
    cachyos_settings secure_boot_key akmods_cachyos
    eac_options boot_states default_kernel default_kernel_nvidia lts_580xx refused_kernel driver_kernel flathub)

# ───────────────────────────── The cases ─────────────────────────────

AMD="0x1002 0x744c"
# Haswell, too old for the recent driver.
OLD_INTEL="0x8086 0x0412"
# The package of the former script. No repository has it.
LACT_LIBADWAITA=https://github.com/ilya-zlobintsev/LACT/releases/download/v0.6.0/lact-libadwaita-0.6.0-0.x86_64.fedora-41.rpm

# Without its database, then without rpm itself, nothing is said to be absent.
case_no_answer() {
    local by_package=(davinci-helper extra-firmware intel-media-driver kernel-cachyos-headers lact-libadwaita lha
        libva-intel-driver mesa-freeworld nvidia-rpmfusion other-cachyos-kernel rpmfusion-free-packages unace)
    start "$AMD"
    # The image has no flatpak.
    expect_plan undetermined font-downloader
    # shellcheck disable=SC2016
    inside 'mv "$(rpm -E %_dbpath)" /root/database' || fail "the database cannot be moved"
    expect "rpm -qa succeeds without its database" "[[ -z \$(rpm -qa) ]]"
    expect_unanswered
    # shellcheck disable=SC2016
    inside 'database="$(rpm -E %_dbpath)"; rm -rf "$database"; mv /root/database "$database"; rpm -q rpm
        mv /usr/bin/rpm /root/rpm' || fail "rpm cannot be moved"
    expect_unanswered
    inside 'mv /root/rpm /usr/bin/rpm' || fail "rpm cannot be moved back"
    expect_plan undetermined font-downloader
}

expect_unanswered() {
    expect_plan undetermined "$(printf '%s\n' "${by_package[@]}" font-downloader | LC_ALL=C sort | xargs)"
    expect_plan "leftover lact-libadwaita" "replaced-if-present by lact"
    expect_plan "leftover mesa-freeworld" "replaced-if-present by amd-codecs"
    expect_plan "leftover intel-media-driver" left-in-place
}

case_lact() {
    start "$AMD"
    prepare "dnf install -y $LACT_LIBADWAITA && systemctl enable lactd"
    expect_plan "leftover lact-libadwaita" "replaced by lact"
    expect_plan "state lact" to-do
    apply lact
    expect_installed lact
    expect_removed lact-libadwaita.x86_64
    expect "lactd is enabled" "systemctl is-enabled lactd"
    expect "a restart of lactd is asked for" "grep -qx 'restart lactd' /var/log/services-not-run"
    expect_plan "leftover lact-libadwaita" absent
    expect_plan "state lact" "done"
}

case_mesa_freeworld() {
    local drivers='mesa-{va,vulkan}-drivers-freeworld.{x86_64,i686}' # expanded in the container
    start "$AMD"
    prepare "dnf install -y https://mirrors.rpmfusion.org/free/fedora/rpmfusion-free-release-$version.noarch.rpm
        dnf install -y mesa-dri-drivers.{x86_64,i686}
        dnf install -y --allowerasing $drivers"
    expect_plan "leftover mesa-freeworld" "replaced by amd-codecs"
    expect_plan "state amd-codecs" to-do
    apply amd-codecs
    for package in mesa-{dri,vulkan}-drivers.{x86_64,i686}; do
        expect_installed "$package"
        expect "$package comes from Terra" "[[ \$(rpm -q --qf '%{vendor}' $package) == Terra ]]"
    done
    expect_removed mesa-{va,vulkan}-drivers-freeworld.{x86_64,i686}
    expect_plan "leftover mesa-freeworld" absent
    expect_plan "state amd-codecs" "done"
}

# No repository has the real package any more: this one has its name, its version
# and what it provides, but none of its files.
case_kernel_headers() {
    local leftover=kernel-cachyos-headers
    start "$AMD"
    make_package companion 1 1 ""
    make_package $leftover 6.12.9 "cb1.0.fc$version" "Provides: kernel-headers = 6.12.9"
    prepare "dnf install -y /root/rpms/$leftover-*.rpm"
    expect_plan "leftover $leftover" absent
    make_package $leftover 6.12.9 cb1.0.fc41 "Provides: kernel-headers = 6.12.9
Requires: companion"
    make_package needs-the-leftover 1 1 "Requires: $leftover"
    prepare "rpm -e $leftover
        dnf install -y /root/rpms/$leftover-*.fc41.*.rpm /root/rpms/companion-*.rpm
        dnf mark dependency -y companion
        dnf install -y glibc-devel /root/rpms/needs-the-leftover-*.rpm"
    expect_plan "leftover $leftover" replaced
    expect "a plain dnf swap would take what nothing needs any more" \
        "rpm -e needs-the-leftover; dnf swap --assumeno $leftover kernel-headers 2>&1 | grep -A 1 'Removing unused dependencies' | grep companion
        dnf install -y /root/rpms/needs-the-leftover-*.rpm"
    expect_refused $leftover
    prepare "rpm -e needs-the-leftover"
    apply_leftover $leftover
    expect_installed kernel-headers
    expect "kernel-headers comes from Fedora" "[[ \$(rpm -q --qf '%{vendor}' kernel-headers) == 'Fedora Project' ]]"
    expect_removed $leftover.x86_64
    expect_plan "leftover $leftover" absent
}

case_intel_drivers() {
    local driver
    start "$OLD_INTEL"
    make_package needs-the-leftover 1 1 "Requires: intel-media-driver"
    make_package needs-the-old-one 1 1 "Requires: libva-intel-driver(x86-32)"
    prepare "for part in free nonfree; do
            dnf install -y https://mirrors.rpmfusion.org/\$part/fedora/rpmfusion-\$part-release-$version.noarch.rpm
        done
        dnf install -y {intel-media,libva-intel}-driver.{x86_64,i686} /root/rpms/needs-*.rpm"
    for driver in intel-media-driver libva-intel-driver; do
        expect_plan "leftover $driver" left-in-place
        show_card "$AMD"
        expect_plan "leftover $driver" removed
        # What dnf would do instead, as the libraries came with the drivers.
        expect "dnf remove $driver would take what needs it" \
            "dnf remove --assumeno $driver 2>&1 | grep -q 'Removing dependent packages'"
        expect "dnf remove $driver would take what nothing needs any more" \
            "dnf remove --assumeno {intel-media,libva-intel}-driver 2>&1 | grep -q 'Removing unused dependencies'"
        expect_refused "$driver"
        show_card "$OLD_INTEL"
    done
    show_card "$AMD"
    prepare "rpm -e needs-the-leftover needs-the-old-one"
    for driver in intel-media-driver libva-intel-driver; do
        apply_leftover "$driver"
        expect_removed "$driver".{x86_64,i686}
        expect_plan "leftover $driver" absent
        packages > "$work/before"
    done
}

case_nvidia_rpmfusion() { replace_nvidia "0x10de 0x2b85" ""; }
case_nvidia_rpmfusion_580xx() { replace_nvidia "0x10de 0x1b81" -580xx nvidia-modprobe.x86_64; }

# The card, the end of the names of its series, and what goes away besides the
# packages named xorg-x11-drv-nvidia.
replace_nvidia() {
    local card="$1" series="$2" other_removed=("${@:3}") old new driver="nvidia-driver$2" signer
    old=("xorg-x11-drv-nvidia$series"{,-cuda,-kmodsrc,-power}.x86_64
        "xorg-x11-drv-nvidia$series"{,-cuda}-libs.{x86_64,i686})
    new=("akmod-nvidia$series.x86_64" "$driver.x86_64" "$driver"{,-cuda}-libs.{x86_64,i686})
    start "$card"
    use_installed_kernel
    prepare "$(rpmfusion_driver "$series" "${old[*]}")"
    install_pixodrome
    signer="$(podman exec "$container" modinfo -F signer nvidia)"
    [[ -n $signer ]] || fail "the first module is not signed"

    expect_plan "leftover nvidia-rpmfusion" left-in-place
    choices=(--add "$driver")
    expect_plan "leftover nvidia-rpmfusion" "replaced by $driver"
    if ! same_version_in_terra "$driver-libs"; then
        # DNF refuses to install both. The machine must then keep its driver.
        apply_in_vain "$driver"
        for package in "${old[@]}"; do expect_installed "$package"; done
        expect_removed
        expect "the old module is there" "modinfo nvidia"
        expect "no other package of Terra can replace it later" \
            "grep -qx 'includepkgs=nvidia-driver-selinux' /etc/dnf/repos.override.d/99-config_manager.repo"
        not_tried+=("Fedora $version, $name: Terra has different versions of $driver-libs for x86_64 and i686")
        return
    fi
    apply "$driver"
    for package in "${new[@]}"; do
        expect_installed "$package"
        expect "$package comes from Terra" "[[ \$(rpm -q --qf '%{vendor}' $package) == Terra ]]"
    done
    expect_removed "${old[@]}" "${other_removed[@]}"
    expect "one transaction replaces the driver" \
        "id=\$(dnf history list --contains-pkgs=$driver | awk 'END { print \$1 }')
        dnf history info \$id | grep -E ' Remove +xorg-x11-drv-nvidia$series-[0-9]'"
    expect "the module has the version of the driver" \
        "[[ \$(modinfo -F version nvidia) == \$(rpm -q --qf '%{version}' $driver) ]]"
    expect "the same key signs the module" "[[ \$(modinfo -F signer nvidia) == '$signer' ]]"
    expect_plan "leftover nvidia-rpmfusion" absent
    expect_plan "state $driver" "done"
}

# Installs the driver of RPM Fusion for a series, with these packages.
rpmfusion_driver() {
    echo "$(rpmfusion free); $(rpmfusion nonfree)
        dnf install -y akmods
        kmodgenca --auto
        dnf install -y akmod-nvidia$1 $2
        timeout 900 bash -c 'until modinfo -F version nvidia; do sleep 5; done'"
}

# The 580 series is only tried with the driver of Terra: these cases are slow, and the rest
# is the same.
case_signed_rpmfusion() { replace_by_signed "0x10de 0x2b85" "" rpmfusion; }
case_signed_terra() { replace_by_signed "0x10de 0x2b85" "" terra; }
case_signed_terra_580xx() { replace_by_signed "0x10de 0x1b81" -580xx terra; }

# The card, the end of the names of its series, and the driver that is there.
replace_by_signed() {
    local card="$1" series="$2" source="$3" signed="nvidia-signed$2" flavour=open old commands id
    local removed=("akmod-nvidia$series.x86_64") removal=akmods-key-removal modules
    local repository="grep -qx includepkgs=nvidia-driver-selinux /etc/dnf/repos.override.d/99-config_manager.repo"
    local old_module="signer=\$(modinfo -F signer nvidia); [[ \$signer && \$signer != 'ublue kernel' ]]"
    [[ -z $series ]] || flavour=lts
    start "$card"
    if [[ $source == rpmfusion ]]; then
        # An up-to-date machine has the kernel of the image.
        use_installed_kernel
        old="xorg-x11-drv-nvidia$series"
        removed+=("$old"{,-cuda,-kmodsrc,-power}.x86_64 "$old"{,-cuda}-libs.{x86_64,i686})
        prepare "$(rpmfusion_driver "$series" "${removed[*]}")"
    else
        # The kernel of the release. The rest stays up to date: with an older zstd
        # than its library, dracut fails.
        use_installed_kernel "--setopt=updates.excludepkgs=kernel*"
        choices=(--add "nvidia-driver$series")
        apply_needs "nvidia-driver$series"
        commands="$(terra_commands "$series")"
        install_pixodrome
        prepare "dnf install -y akmods; kmodgenca --auto; $commands"
        # For the current series, the image has packages of the other names.
        old="akmod-nvidia$series"
    fi
    inside "timeout 900 bash -c 'while pgrep -x akmods; do sleep 5; done'" || fail "akmods does not end"
    make_package needs-the-leftover 1 1 "Requires: $old"
    prepare "dnf install -y /root/rpms/needs-the-leftover-*.rpm; $old_module"
    [[ $source == terra ]] || install_pixodrome
    show_unknown_key

    choices=()
    ! ask state "$signed" > /dev/null 2>&1 || fail "$signed is retained by itself"
    choices=(--add "$signed")
    if [[ $source == rpmfusion ]]; then
        # The way of the Setup Mode, in two passes: this usage adds the driver alone first.
        choices=()
        show_firmware 0 1
        expect_plan "usage protected-games" "$signed"
        choices=(--add "$signed")
        expect_plan "leftover nvidia-rpmfusion" "replaced by $signed"
        expect_plan "retained universal-blue-key eac-boot-entry" universal-blue-key
    fi
    expect_plan "retained $signed $removal" "$signed $removal"
    [[ $source != terra ]] || expect_plan "replaced nvidia-driver$series" "$signed"
    expect_plan "later" "$removal"

    # The unknown key is not the one of akmods: the driver is not even downloaded.
    inside "mv /root/enrolled/akmods.der /root/; echo another > /root/enrolled/another.der" || fail "no other key"
    for id in universal-blue-key "$signed"; do
        commands="$(ask commands "$id")"
        if as_pixodrome "$id" "$commands"; then fail "the commands of $id succeeded"; fi
        expect "$id: another unknown key stops it, and nothing is asked for" \
            "/usr/libexec/pixodrome/pixodrome-nvidia-signed check-mok 2>&1 | grep 'the unknown key is another one'
            [[ ! -s /root/requests && ! -s /etc/dnf/versionlock.toml ]]; $old_module"
    done
    inside "rm /root/enrolled/another.der; mv /root/akmods.der /root/enrolled/" || fail "the key cannot be shown"

    # A package needs the old driver: nothing is removed, and it stays usable.
    apply_in_vain "$signed"
    grep -q "requires $old" "$work/log" || fail "the commands of $signed failed for another reason"
    expect_removed
    expect "the old module is there" "$old_module"
    expect "nothing is locked nor noted" "[[ ! -s /etc/dnf/versionlock.toml && ! -e /var/lib/pixodrome/nvidia-signed ]]"
    if [[ $source == terra ]]; then expect "Terra still updates the old driver" "refute $repository"
    else expect "Terra cannot replace the old driver" "$repository"; fi
    commands="$(ask commands $removal)"
    if as_pixodrome $removal "$commands"; then fail "the key is deleted before the driver"; fi
    expect "no deletion of a key is requested" "refute grep -e --delete /root/requests"

    prepare "rpm -e needs-the-leftover"
    mapfile -t modules < <(grep '^kmod-nvidia-' "$work/before")
    [[ ${#modules[@]} -gt 0 ]] || fail "akmods built no module"
    # The other packages that name their series, as those of the image do not.
    [[ -z $series ]] || mapfile -t -O "${#removed[@]}" removed < <(
        grep -E '^(lib)?nvidia-(.*-)?580xx[-.]' "$work/before")
    apply "$signed"
    expect_removed "${removed[@]}" "${modules[@]}"
    expect "one transaction replaces the driver" \
        "id=\$(dnf history list --contains-pkgs=akmod-nvidia$series | awk 'NR > 1 { print \$1 }' | sort -n | tail -1)
        dnf history info \$id > /tmp/history
        grep -E ' Remove +akmod-nvidia$series-[0-9]' /tmp/history; grep -E ' (Install|Upgrade|Downgrade) +kmod-nvidia-[0-9]' /tmp/history"
    for package in nvidia-driver{,-cuda}.x86_64 nvidia-driver{,-cuda}-libs.{x86_64,i686}; do expect_installed "$package"; done
    expect "the module of Universal Blue has the version of the driver" \
        ". /var/lib/pixodrome/nvidia-signed
        [[ \$(modinfo -k \$kernel -F signer nvidia) == 'ublue kernel' ]]
        [[ \$(modinfo -k \$kernel -F version nvidia) == \$(rpm -q --qf '%{version}' nvidia-driver) ]]"
    expect "this kernel becomes the default one" \
        ". /var/lib/pixodrome/nvidia-signed; [[ \$(cat /root/default-kernel) == --set-default=/boot/vmlinuz-\$kernel ]]"
    expect "the kernel and the driver are locked" \
        "dnf versionlock list > /tmp/locks; grep kernel-core /tmp/locks; grep nvidia-driver /tmp/locks"
    expect "Terra cannot replace this driver" "$repository"
    expect "only the key of Universal Blue is requested" \
        "[[ \$(cat /root/requests) == '--import /usr/share/pixodrome/keys/ublue-secure-boot.der' && \$(< /root/timeout) == -1 ]]"
    expect_plan "leftover nvidia-rpmfusion" absent
    expect_plan "state $signed" "done"

    # The plan would only repair the driver while a kernel without its module runs.
    restart_on_signed_kernel
    # The request for the new key is not asked for twice.
    commands="$(ask commands $removal)"
    as_pixodrome $removal "$commands" || fail "the commands of $removal failed"
    expect "then the deletion of the key of akmods" "[[ \$(tail -n +2 /root/requests) == '--delete /etc/pki/akmods/certs/public_key.der' ]]"
    ! ask state eac-boot-entry > /dev/null 2>&1 || fail "the EAC entry comes before the restart"
    inside 'rm /sys/firmware/efi/efivars/MokListRT-*' || fail "the key cannot be forgotten"
    choices=()
    expect_plan "retained $signed eac-boot-entry $removal" "$signed eac-boot-entry"
    [[ $source != rpmfusion ]] || expect_plan "usage protected-games" "eac-boot-entry $signed"

    # The image was built again with the same versions: its real labels say so.
    packages > "$work/before"
    expect "an update changes no package" \
        "sed -i 's/^digest=.*/digest=old/' /var/lib/pixodrome/nvidia-signed
        /usr/libexec/pixodrome/pixodrome-nvidia-signed update | grep -x 'up to date'; /usr/libexec/pixodrome/pixodrome-nvidia-signed check $flavour
        dnf versionlock list | grep kernel-core; dnf check"
    expect_removed
}

# For one series only, as this is slow.
case_signed_update() { update_signed "0x10de 0x2b85" ""; }

# The signed driver changes its version, asks for its key again, then makes way for
# the one of Terra. The first version is an image of small packages.
update_signed() {
    local series="$2" signed="nvidia-signed$2" driver="nvidia-driver$2" flavour=open commands key=universal-blue-key
    local names="dnf versionlock list | sed -n 's/^Package name: //p' | sort"
    local old_kernel="7.0.0-1.fc$version.x86_64"
    local entries=/boot/loader/entries new mark="[no NVIDIA driver] "
    [[ -z $series ]] || flavour=lts
    start "$1"
    use_installed_kernel
    new="$(podman exec "$container" ls /usr/src/kernels)"
    install_pixodrome
    # Its entry in the startup menu, which needs what comes with grubby.
    prepare "mkdir -p /etc/kernel $entries; systemd-machine-id-setup; echo 'root=UUID=test ro' > /etc/kernel/cmdline
        kernel-install add $new /lib/modules/$new/vmlinuz"
    show_firmware 1
    make_old_image "$old_kernel"
    # The user locked a package, and has another one named like those of the driver.
    prepare "dnf install -y nvidia-gpu-firmware; dnf versionlock add bash"

    expect_plan "retained $key $signed" "$key $signed"
    expect_plan warnings older-kernel
    # The small packages of this kernel make no entry.
    inside "sed 's/$new/$old_kernel/g' $entries/*-$new.conf > $entries/test-$old_kernel.conf" || fail "no usual entry"
    apply "$signed"
    expect "the old image is installed" "[[ \$(rpm -q --qf '%{version}' nvidia-driver) == 100 ]]
        grep -x 'kernel=$old_kernel' /var/lib/pixodrome/nvidia-signed"
    expect "only its packages and the kernel are locked" \
        "[[ \$($names | xargs) == 'bash kernel kernel-core kernel-modules kernel-modules-core kernel-modules-extra kmod-nvidia libnvidia-gone nvidia-driver nvidia-driver-libs' ]]"
    expect_title "the new kernel has no driver" "$new" "$mark"
    expect_title "the old one has it" "$old_kernel" ""
    expect "the title follows when the entry is made again" \
        "kernel-install add $new /lib/modules/$new/vmlinuz"
    expect_title "made again" "$new" "$mark"
    expect "DNF does not offer the newer kernel, nor another driver" \
        "dnf upgrade --assumeno > /tmp/upgrade 2>&1 || true; dnf -q check-upgrade >> /tmp/upgrade || [[ \$? == 100 ]]
        refute grep -E '^ *(kernel(-core|-modules.*)?|kmod-nvidia|nvidia-driver.*)[. ]' /tmp/upgrade"
    expect "the module is removed by hand" "cp /etc/dnf/versionlock.toml /root/locks; dnf remove -y kmod-nvidia"
    expect_title "without the module, the usual title is back" "$new" ""
    expect "it comes back" "dnf install -y /root/layer/rpms/kmods/kmod-nvidia-*.rpm; cmp /root/locks /etc/dnf/versionlock.toml"
    expect_title "with the module" "$new" "$mark"
    expect "the key is asked for once, with the code" "[[ \$(cat /root/import-code) == bcdfgh && ! -s /root/leaks && \$(cat /root/requests) == '--import /usr/share/pixodrome/keys/ublue-secure-boot.der' ]]"

    # The request was not confirmed at the restart, then it is.
    restart_with "$old_kernel"
    inside "rm /root/requests"
    expect_plan "state $key" to-do
    expect_plan warnings nvidia-key-missing
    expect_plan "to-run $signed" "$key"
    apply_needs_only "$signed"
    expect "the key is asked for again" "[[ \$(cat /root/requests) == '--import /usr/share/pixodrome/keys/ublue-secure-boot.der' ]]"
    inside "rm /root/requests; cp /usr/share/pixodrome/keys/ublue-secure-boot.der /root/enrolled/"
    expect_plan "state $key" "done"
    expect_plan warnings ""

    # The real image replaces it, whatever is locked.
    inside "rm -r /root/old-image" || fail "the old image cannot be hidden"
    expect_plan "state $signed" update-available
    packages > "$work/before"
    as_pixodrome "$signed" "/usr/libexec/pixodrome/pixodrome-nvidia-signed update" || fail "the update fails"
    ok "the update succeeds"
    expect_removed
    restart_with "$new"
    expect "dnf check finds no problem" "dnf check"
    expect "the driver and its module are the new ones" \
        ". /var/lib/pixodrome/nvidia-signed; [[ \$kernel != $old_kernel ]]
        [[ \$(modinfo -k \$kernel -F signer nvidia) == 'ublue kernel' ]]
        [[ \$(modinfo -k \$kernel -F version nvidia) == \$(rpm -q --qf '%{version}' nvidia-driver) ]]
        dnf versionlock list | grep -x \"evr = \${kernel%.*}\"; refute eval 'dnf versionlock list | grep 7.0.0'"
    expect_title "the new kernel has the driver" "$new" ""
    expect_title "the old one has lost it" "$old_kernel" "$mark"
    expect "the lock of the user stays, and no lock is left behind" \
        "$names > /tmp/names; grep -x bash /tmp/names; refute grep -x -e nvidia-gpu-firmware -e libnvidia-gone /tmp/names"
    expect_plan "state $signed" "done"

    # Then the driver of Terra. Secure Boot would need another key. The running
    # kernel was locked for long: no repository has what builds a module for it.
    show_firmware 0
    restart_with "$old_kernel"
    choices=(--add "$driver")
    apply_needs "$driver"
    expect_plan "replaced $signed" "$driver"
    commands="$(terra_commands "$series")"
    make_package needs-the-leftover 1 1 "Requires: kmod-nvidia"
    prepare "dnf install -y /root/rpms/needs-the-leftover-*.rpm; cp /etc/dnf/versionlock.toml /root/locks"
    if as_pixodrome "$driver" "$commands"; then fail "the commands of $driver succeeded"; fi
    expect_removed
    expect "a failure keeps the signed driver and its locks" \
        "cmp /root/locks /etc/dnf/versionlock.toml; /usr/libexec/pixodrome/pixodrome-nvidia-signed check $flavour"
    prepare "rpm -e needs-the-leftover"
    as_pixodrome "$driver" "$commands" || fail "the commands of $driver failed"
    ok "the commands of $driver succeed"
    expect "dnf check finds no problem" "dnf check"
    expect "only the lock of the user stays" "[[ \$($names) == bash ]]"
    expect "the module is built for the new kernel, which becomes the default one" \
        "kernel=\$(ls /usr/src/kernels); [[ \$(cat /root/default-kernel) == --set-default=/boot/vmlinuz-\$kernel ]]
        ls /lib/modules/\$kernel/vmlinuz"
    expect "the module is built on this machine, for this driver" \
        "[[ \$(modinfo -F signer nvidia) != 'ublue kernel' ]]
        [[ \$(modinfo -F version nvidia) == \$(rpm -q --qf '%{version}' $driver) ]]"
    expect "the driver of Universal Blue is gone" "refute rpm -q kmod-nvidia; [[ ! -e /var/lib/pixodrome/nvidia-signed ]]"
    expect "and nothing changes the titles any more" \
        "refute grep -rF '$mark' $entries; refute ls /etc/kernel/install.d/96-pixodrome-nvidia-titles.install"
    expect_plan "state $driver" "done"
    echo "     Gone: $(packages | comm -23 "$work/before" - | xargs)"
}

restart_with() {
    inside "sed -i 's/echo .*; else/echo $1; else/' /usr/bin/uname; [[ \$(uname -r) == $1 ]]" ||
        fail "the kernel $1 cannot be shown as the running one"
}

# The only one with the module of the signed driver.
restart_on_signed_kernel() {
    restart_with "$(podman exec "$container" sed -n 's/^kernel=//p' /var/lib/pixodrome/nvidia-signed)"
}

expect_title() { expect "$1: the title of $2" "grep -E '^title ' $entries/*-$2.conf | grep -F 'title $3Fedora'"; }

# An image as those of Universal Blue, with an older version, for this kernel. Its
# module is only the name of its signer, that the fake modinfo reads.
make_old_image() {
    local package
    for package in kernel{,-core,-modules,-modules-core,-modules-extra}; do
        make_package "$package" 7.0.0 "1.fc$version" "Provides: installonlypkg(kernel)"
    done
    for package in nvidia-driver nvidia-driver-libs libnvidia-gone; do make_package "$package" 100 1 "Epoch: 3"; done
    make_package kmod-nvidia 100 1 "Epoch: 3" "/usr/lib/modules/$1/nvidia-signer"
    # shellcheck disable=SC2016
    inside 'image=/root/old-image; mkdir -p "$image" /root/layer/{rpms/{kmods,nvidia},kernel-rpms}
        ln -sf /usr/local/bin/modinfo /usr/bin/modinfo
        cd /root/layer
        echo "KERNEL_VERSION=$1" > rpms/kmods/nvidia-vars
        mv /root/rpms/kmod-nvidia-*.rpm "rpms/kmods/kmod-nvidia-$1-100-1.x86_64.rpm"
        mv /root/rpms/*nvidia-*.rpm rpms/nvidia/
        mv /root/rpms/kernel*.rpm kernel-rpms/
        tar -cf "$image/abc" rpms kernel-rpms
        echo "{\"layers\": [{\"digest\": \"sha256:abc\"}]}" > "$image/manifest.json"' "$1" || fail "no old image"
}

# The computer changes its card for one of the other series, four times: every driver takes the
# place of the two of the other series. Without Secure Boot: the keys do not depend on the
# series. These two cases together try all of them.
CURRENT_CARD="0x10de 0x2b85" OLD_CARD="0x10de 0x1b81"
case_series_terra() {
    local entry=/boot/loader/entries/test.conf
    with_terra_driver "$OLD_CARD" -580xx
    show_startup_menu
    # The kernel in use has lost its module: the repair is the driver of the new card.
    inside "rpm -qa 'kmod-nvidia-580xx-*' | xargs rpm -e" || fail "the module cannot be removed"
    repaired=1 change_series "$CURRENT_CARD" nvidia-driver-580xx nvidia-driver
    change_series "$OLD_CARD" nvidia-driver nvidia-signed-580xx
    change_series "$CURRENT_CARD" nvidia-signed-580xx nvidia-signed
    change_series "$OLD_CARD" nvidia-signed nvidia-driver-580xx
}
case_series_signed() {
    local first entry=/boot/loader/entries/test.conf
    with_terra_driver "$OLD_CARD" -580xx
    show_startup_menu
    first="$(podman exec "$container" uname -r)"
    change_series "$CURRENT_CARD" nvidia-driver-580xx nvidia-signed
    change_series "$OLD_CARD" nvidia-signed nvidia-signed-580xx
    # This kernel never had the signed module.
    restart_with "$first"
    repaired=1 change_series "$CURRENT_CARD" nvidia-signed-580xx nvidia-driver
    change_series "$OLD_CARD" nvidia-driver nvidia-driver-580xx
}

# A computer with this card and the driver of Terra: the end of the names of its series.
with_terra_driver() {
    local commands
    start "$1"
    use_installed_kernel "--setopt=updates.excludepkgs=kernel*"
    choices=(--add "nvidia-driver$2")
    apply_needs "nvidia-driver$2"
    commands="$(terra_commands "$2")"
    install_pixodrome
    prepare "dnf install -y akmods; kmodgenca --auto; $commands"
    inside "timeout 900 bash -c 'while pgrep -x akmods; do sleep 5; done'" || fail "akmods does not end"
    # The signed driver needs UEFI.
    show_firmware 0
}

# What the packages of the driver change in the startup menu.
show_startup_menu() {
    inside "mkdir -p ${entry%/*}; echo 'GRUB_CMDLINE_LINUX=\"rhgb quiet\"' > /etc/default/grub
        echo 'options root=UUID=test ro' > $entry; nvidia-boot-update post" || fail "no startup menu"
}

# The new card, the driver that is there, and the one that replaces it. With repaired=1, the
# kernel in use does not have the module of the first one.
change_series() {
    local present="$2" next="$3" commands old new kernel built_before=""
    old="$(driver_package "$present")" new="$(driver_package "$next")"
    show_card "$1"
    choices=()
    if [[ -n ${repaired:-} ]]; then
        [[ "$(ask warnings)" == driver-module-missing* ]] || fail "the plan does not say that the module is missing"
        [[ $next == nvidia-signed* ]] || expect_plan "to-run $next" "$next"
        ok "the plan repairs the display with $next"
    fi
    choices=(--add "$next")
    expect_plan "replaced $present" "$next"
    expect_plan "staying $present" ""
    commands="$(driver_commands "$next")" || fail "no plan"
    apply_needs "$next"

    # Another package needs the old driver: it stays, whole.
    make_package needs-the-leftover 1 1 "Requires: $old = $(podman exec "$container" rpm -q --qf '%{epoch}:%{version}' "$old")"
    prepare "dnf install -y /root/rpms/needs-the-leftover-*.rpm"
    everything > "$work/everything"
    if as_pixodrome "$next" "$commands"; then fail "the commands of $next succeeded"; fi
    grep -q "needs-the-leftover" "$work/log" || fail "the commands of $next failed for another reason"
    everything_stays "$next"
    ok "the commands of $next fail and keep $present when another package needs it"
    prepare "rpm -e needs-the-leftover"
    # The driver of Terra is built here: before the other one leaves, if that one works.
    if [[ $next == nvidia-driver* && -n $(podman exec "$container" /usr/libexec/pixodrome/pixodrome-driver-module kernels) ]]; then
        # shellcheck disable=SC2016
        inside 'for header in /usr/src/kernels/*/include/linux/module.h; do
            cp "$header" "$header.kept"; echo "#error broken on purpose" >> "$header"; done' || fail "no headers"
        everything > "$work/everything"
        if as_pixodrome "$next" "$commands"; then fail "the commands of $next succeeded"; fi
        grep -q "the new NVIDIA driver could not be built: the old one stays" "$work/log" ||
            fail "the commands of $next failed for another reason"
        everything_stays "$next"
        expect "$present still has its module" "[[ -n \$(/usr/libexec/pixodrome/pixodrome-driver-module kernels) ]]"
        ok "the commands of $next keep $present when the new driver builds for no kernel"
        # shellcheck disable=SC2016
        inside 'for header in /usr/src/kernels/*/include/linux/module.h; do mv "$header.kept" "$header"; done' || fail "no headers"
        built_before=1
    fi

    as_pixodrome "$next" "$commands" || fail "the commands of $next failed"
    ok "the commands of $next replace $present"
    expect "dnf check finds no problem" "dnf check"
    python3 -I - "$work/history" "$old" "$new" <<'END' || fail "not in one transaction"
import json, sys
def has(done, name, actions):
    return any(p["action"] in actions and p["nevra"].startswith(name + "-3:") for p in done["packages"])
history = json.load(open(sys.argv[1]))
sys.exit(not any(has(done, sys.argv[2], ("Remove", "Replaced")) and has(done, sys.argv[3], ("Install", "Upgrade", "Downgrade"))
                 for done in history))
END
    ok "one transaction replaces the driver"
    if [[ $built_before ]]; then
        python3 -I - "$work/history" "$new" <<'END' || fail "the module did not come with the driver"
import json, sys
names = [[p["nevra"] for p in done["packages"] if p["action"] in ("Install", "Upgrade", "Downgrade")] for done in json.load(open(sys.argv[1]))]
sys.exit(not any(any(n.startswith(sys.argv[2] + "-3:") for n in done) and any(n.startswith("kmod-nvidia") for n in done) for done in names))
END
        ok "its module comes in the same transaction"
    fi
    expect "nothing of $present is left" \
        "version=\$(rpm -q --qf '%{version}' $new)
        rpm -qa --qf '%{name} %{version}\n' 'akmod-nvidia*' 'kmod-nvidia*' 'nvidia-*' 'libnvidia-*' 'xorg-x11-nvidia*' > /tmp/driver
        refute grep -vE \"^nvidia-(driver-selinux|gpu-firmware) | \$version$\" /tmp/driver"
    # The old packages leave after the new ones have come, with the same files.
    expect "no file of $next is missing" "refute eval 'rpm -V --nodeps $new $new-libs | grep ^missing'"
    expect "nouveau is still kept from starting first" "for file in /etc/default/grub $entry; do grep rd.driver.blacklist=nouveau \$file; done"
    expect "the services of the driver are enabled" \
        "services=\$(cat /usr/lib/systemd/system-preset/*nvidia* | sed -n 's/^enable \(nvidia-.*\.service\)/\1/p')
        # The signed driver of the current series asks for none.
        [[ \$services || $next == nvidia-signed ]]; for service in \$services; do systemctl is-enabled \$service; done"
    # Any module of the first one is gone: only the right version counts.
    # shellcheck disable=SC2016
    kernel="$(podman exec "$container" bash -c 'for kernel in $(ls /usr/lib/modules | sort -rV); do
        ! /usr/libexec/pixodrome/pixodrome-driver-module check "$kernel" || { echo "$kernel"; exit; }; done')"
    [[ -n $kernel ]] || fail "no kernel has the module of $next"
    restart_with "$kernel"
    expect "the module has the version of the driver" \
        "[[ \$(modinfo -k $kernel -F version nvidia) == \$(rpm -q --qf '%{version}' $new) ]]"
    expect_plan "state $next" "done"
    echo "     Gone: $(packages | comm -23 "$work/before" - | xargs)"
}

# The signed drivers of both series have the names of the current one.
driver_package() { if [[ $1 == nvidia-driver-580xx ]]; then echo "$1"; else echo nvidia-driver; fi; }

driver_commands() {
    if [[ $1 == nvidia-driver* ]]; then terra_commands "${1#nvidia-driver}"; else ask commands "$1"; fi
}

# The commands of the driver of Terra for a series, which the plan retains. The packages for
# 32 bits may lag behind: they do not matter here.
terra_commands() {
    local driver="nvidia-driver$1" commands
    choices=(--add "$driver")
    commands="$(ask commands "$driver")" || return
    if ! same_version_in_terra "$driver-libs"; then
        echo "     Without the packages for 32 bits, late in Terra" >&2
        commands="${commands//" $driver-libs.i686"/}"
        commands="${commands//"-cuda-libs.{x86_64,i686}"/-cuda-libs}"
    fi
    echo "$commands"
}

# Whether Terra has this package in the same version for both architectures.
same_version_in_terra() {
    inside "dnf repoquery --repofrompath=wanted,https://repos.fyralabs.com/terra$version-nvidia --repo=wanted \
        --latest-limit=1 --qf '%{version}\n' $1.{x86_64,i686} | sort -u > /tmp/versions
        cat /tmp/versions; [[ -s /tmp/versions ]]" || fail "Terra cannot be read"
    inside "[[ \$(wc -l < /tmp/versions) == 1 ]]"
}

# A Fedora machine has the memory settings that the ones of CachyOS replace.
case_cachyos_settings() {
    start "$AMD"
    use_installed_kernel
    prepare "dnf install -y zram-generator-defaults systemd-oomd-defaults"
    expect_plan "state cachyos-settings" to-do
    apply cachyos-settings
    expect_installed cachyos-settings
    expect_removed zram-generator-defaults.noarch systemd-oomd-defaults.noarch
    # shellcheck disable=SC2016
    expect "the files needed to start are rebuilt" 'test -s "/boot/initramfs-$(uname -r).img" || test -s "/lib/modules/$(uname -r)/initrd"'
    expect_plan "state cachyos-settings" "done"
}

# The firmware is fake: the real sbctl creates the keys, but enrols none. No factory
# keys in it, hence no --firmware-builtin.
case_secure_boot_key() {
    start "$AMD"
    install_pixodrome
    show_firmware 0 1
    choices=(--add secure-boot-key)
    apply_needs secure-boot-key
    fake_sbctl
    expect_plan "state secure-boot-key" to-do
    apply secure-boot-key
    # It would otherwise sign the kernel of Fedora too.
    expect_removed sbctl.x86_64
    expect "the keys were enrolled next to those of Microsoft" \
        "[[ \$(cat /root/sbctl-enrolled) == 'enroll-keys --microsoft' ]]"
    # shellcheck disable=SC2016
    expect "the key stays once sbctl is gone, and akmods signs with it" \
        'cd /etc/pki/akmods
        cmp <(openssl x509 -inform DER -in certs/public_key.der -noout -pubkey) <(openssl pkey -in private/private_key.priv -pubout)
        [[ $(stat -Lc "%a %G" private/private_key.priv) == "640 akmods" ]]'
    expect_plan "state secure-boot-key" "done"

    # Every key of sbctl has the same name.
    enrol_another_key
    expect_plan "state secure-boot-key" to-do
    apply secure-boot-key
    expect_plan "state secure-boot-key" "done"
    # sbctl creates nothing as long as its directory is there.
    inside "rm /var/lib/sbctl/keys/db/db.key" || fail "the private key cannot be removed"
    expect_plan "state secure-boot-key" to-do
    apply secure-boot-key
    expect_plan "state secure-boot-key" "done"
}

# The real one, except for the firmware, which is in Setup Mode. mokutil does not show the
# new key, as the real one to root until the next start.
fake_sbctl() {
    # shellcheck disable=SC2016
    prepare 'dnf install -y sbctl openssl
        cat > /usr/local/bin/sbctl <<"END"
#!/usr/bin/bash
case $1 in
    status) echo "Setup Mode:	✗ Enabled" ;;
    enroll-keys)
        echo "$*" >> /root/sbctl-enrolled
        { printf "\47\0\0\0"; openssl x509 -in /var/lib/sbctl/keys/db/db.pem -outform DER; } \
            > /sys/firmware/efi/efivars/db-d719b2cb-3d3a-4596-a3bc-dad00e67656f ;;
    *) exec /usr/bin/sbctl "$@" ;;
esac
END
        chmod +x /usr/local/bin/sbctl'
}

# In place of ours, as another installation of Linux would.
# shellcheck disable=SC2016
enrol_another_key() {
    inside 'openssl req -new -x509 -newkey rsa:2048 -nodes -subj "/CN=Database Key" -keyout /root/another.key \
        -outform DER -out /root/another.der
        { printf "\47\0\0\0"; cat /root/another.der; } \
            > /sys/firmware/efi/efivars/db-d719b2cb-3d3a-4596-a3bc-dad00e67656f' || fail "another key cannot be enrolled"
}

# The COPR of the LTO kernel replaces the akmods of Fedora by its own. The key must be created
# with both, in the language of the root helper. The one of the COPR stays: only that one
# builds a module for this kernel, with Clang, and it still builds those of Fedora's.
case_akmods_cachyos() {
    local key=/etc/pki/akmods/certs/public_key.der kernel commands
    start "0x10de 0x2b85"
    install_pixodrome
    show_firmware 1
    choices=(--add secure-boot-mok)
    commands="export LC_ALL=C.UTF-8; $(ask commands secure-boot-mok)"
    prepare "dnf install -y akmods"
    expect_key_from "Fedora Project"
    # As after a creation that failed: a private key alone.
    prepare "rm $key; dnf copr enable -y bieszczaders/kernel-cachyos-lto; dnf upgrade -y akmods
        rm -f /etc/pki/akmods/private/private_key.priv /root/requests"
    expect_key_from "Fedora Copr - user bieszczaders"

    inside "$(rpmfusion free)
        echo dracut_rescue_image=no > /etc/dracut.conf.d/99-no-rescue.conf
        dnf install -y --setopt=install_weak_deps=False kernel-core kernel-devel-matched \
            kernel-cachyos-lto-core kernel-cachyos-lto-devel-matched akmod-v4l2loopback" || fail "the kernels cannot be installed"
    for kernel in kernel-core kernel-cachyos-lto-core; do
        expect "akmods builds a module for $kernel, signed with this key" \
            "kernel=\$(rpm -q --qf '%{version}-%{release}.%{arch}\n' $kernel | tail -n 1)
            akmods --force --kernels \$kernel
            module=\$(find /lib/modules/\$kernel/extra -name 'v4l2loopback.ko*')
            serial=\$(openssl x509 -inform DER -in $key -noout -serial | cut -d= -f2)
            [[ -n \$serial && \$(modinfo -F sig_key \$module | tr -d :) == \$serial ]]"
    done
}

# The commands of secure-boot-mok, with the akmods of this vendor.
expect_key_from() {
    expect "akmods comes from $1" "[[ \$(rpm -q --qf '%{vendor}' akmods) == '$1' ]]"
    as_pixodrome secure-boot-mok "$commands" || fail "the commands of secure-boot-mok failed"
    ok "the commands of secure-boot-mok succeed"
    expect "its new key is requested" "openssl x509 -inform DER -in $key -noout; grep -qx -- '--import $key' /root/requests"
}

# The entry for Easy Anti-Cheat without the options that contradict it: real kernels of
# Fedora, whose usual entries keep them, but no start.
# shellcheck disable=SC2016
case_eac_options() {
    local entry=eac-boot-entry entries=/boot/loader/entries first last
    local hook=/etc/kernel/install.d/97-pixodrome-eac.install
    local usual="root=UUID=test iommu=pt ro lockdown=confidentiality intel_iommu=on iommu=pt2 iommu.passthrough=1 iommu=soft,pt quiet"
    local wanted="root=UUID=test ro iommu=pt2 iommu=soft quiet lockdown=integrity iommu.passthrough=0 intel_iommu=on sysctl.kernel.kexec_load_disabled=1"
    start "$AMD"
    install_pixodrome
    show_firmware 0
    first="$(versions_of kernel-core | head -n 1)" last="$(versions_of kernel-core | tail -n 1)"
    [[ $first != "$last" ]] || fail "the kernel needs two versions: $first"
    prepare "mkdir -p /etc/dracut.conf.d /etc/kernel $entries
        echo dracut_rescue_image=no > /etc/dracut.conf.d/99-no-rescue.conf
        systemd-machine-id-setup; echo '$usual' > /etc/kernel/cmdline"
    install_kernel "kernel-core-$first"
    expect_plan "state $entry" to-do
    inside "cp $entries/*-$first.x86_64.conf /root/usual" || fail "no usual entry"
    apply $entry
    expect_eac_options "the entry" "$first"
    expect "the usual entry does not change" "cmp /root/usual $entries/*-$first.x86_64.conf; grep ' iommu=pt ' /root/usual"
    expect_plan "state $entry" "done"

    install_kernel "kernel-core-$last"
    expect_eac_options "after an update of the kernel" "$last"
    expect "the usual entries keep their options" "[[ \$(grep -l ' iommu=pt .* iommu.passthrough=1 ' $entries/*.x86_64.conf | wc -l) == 2 ]]
        cmp /root/usual $entries/*-$first.x86_64.conf"

    # What an older Pixodrome left.
    inside "echo '# older' >> $hook; sed -i 's/^options.*/& iommu=pt/' $entries/*-pixodrome-eac.conf" ||
        fail "the older entry cannot be made"
    expect_plan "state $entry" to-do
    apply $entry
    expect_eac_options "made again" "$last"
    expect_plan "state $entry" "done"

    # An option set on purpose, with grubby as a user would: no entry, but the updates go on.
    local reason=/var/lib/pixodrome/eac-boot-entry-blocked grubby="grubby --update-kernel=ALL"
    inside "rm /usr/bin/grubby; dnf reinstall -y grubby" || fail "grubby cannot be installed"
    expect "an option turns the IOMMU off" "$grubby --args=amd_iommu=off; grep amd_iommu=off $entries/*-$last.x86_64.conf"
    expect_plan "state $entry" "done"
    expect "DNF removes a kernel all the same" "dnf remove -y kernel-core-$first; ! rpm -q kernel-core-$first"
    expect_eac_prevented "after the removal"
    install_kernel "kernel-core-$first"
    expect_eac_prevented "after the installation of a kernel"
    expect_plan "state $entry" to-do
    expect_plan "blocked" "$entry amd_iommu=off"
    apply_in_vain $entry
    tail -n 5 "$work/log" | grep -q "^pixodrome: amd_iommu=off prevents .*--remove-args=amd_iommu=off$" || fail "no option is named"
    expect_eac_prevented "after the failure"
    expect "the advice removes the option" "$grubby --remove-args=amd_iommu=off; ! grep -r amd_iommu $entries /etc/kernel/cmdline"
    apply $entry
    expect_eac_options "without the option" "$last"
    expect "the reason is gone" "[[ ! -e $reason ]]"
    expect_plan "blocked" ""
    expect_plan "state $entry" "done"

    # The same options, added while the entry is there. grubby changes it too, and can take
    # out of it what it needs: --args=intel_iommu=off drops intel_iommu=on everywhere.
    # What the hook advises then has to leave a right entry, and the other values.
    local option options advice
    expect "an entry loses an option that it needs" \
        "$grubby --args=intel_iommu=off; ! grep intel_iommu=on $entries/*-pixodrome-eac.conf"
    inside "$grubby --remove-args=intel_iommu=off" || fail "grubby fails"
    expect "removing the other value does not give it back" \
        "! grep intel_iommu $entries/*-pixodrome-eac.conf"
    expect "the hook does" "$hook refresh"
    expect_eac_options "with intel_iommu=on again" "$last"
    for options in intel_iommu=off iommu=soft,off lsm=lockdown,yama "amd_iommu=off amd_iommu=off"; do
        option="${options%% *}"
        # By hand, as grubby would only leave one value of an option.
        inside "sed -i 's/^options.*/& intel_iommu=on $options/' $entries/*.x86_64.conf $entries/*-pixodrome-eac.conf
            sed -i 's/$/ intel_iommu=on $options/' /etc/kernel/cmdline" || fail "$options cannot be added"
        inside "refute $hook refresh" || fail "$options: the entry is made"
        advice="$(tail -n 5 "$work/log" | sed -n "s/^pixodrome: $option prevents .*: sudo //p")"
        [[ $advice == "grubby --update-kernel=ALL --remove-args="* ]] || fail "$options: no advice: $advice"
        expect "$options: the advice removes it, and nothing else" "$advice
            refute grep -r -e ' $option' $entries /etc/kernel/cmdline
            [[ \$(grep -l ' iommu=pt .*iommu=pt2 .* intel_iommu=on' $entries/*.x86_64.conf | wc -l) == 2 ]]"
        expect "$options: the entry can be made again" "$hook refresh"
        expect_eac_options "$options: made again" "$last"
    done
}

expect_eac_prevented() {
    expect "$1: no entry, and the reason" "[[ -z \$(compgen -G '$entries/*-pixodrome-eac.conf') ]]
        [[ ! -e /var/lib/pixodrome/$entry && \$(cat $reason) == amd_iommu=off ]]"
}

expect_eac_options() {
    expect "$1: starts $2, without the contrary options" "grep '^linux.*$2' $entries/*-pixodrome-eac.conf
        [[ \$(grep '^options' $entries/*-pixodrome-eac.conf) == 'options $wanted' ]]"
}

# What the plan of an ordinary user says about the signature of the kernels and the entry
# for Easy Anti-Cheat: real CachyOS and Fedora kernels, real signatures and real plugins
# of kernel-install, but no start.
# shellcheck disable=SC2016
case_boot_states() {
    local kernel key=secure-boot-key signing=kernel-cachyos-signing entry=eac-boot-entry
    local entries=/boot/loader/entries public=/var/lib/pixodrome
    start "$AMD"
    install_pixodrome
    show_firmware 0 1
    choose_cachyos
    # The repository of sbctl.
    apply_needs secure-boot-key
    fake_sbctl
    prepare "useradd alice
        printf '#!/usr/bin/bash\n' > /usr/sbin/setsebool; chmod +x /usr/sbin/setsebool
        mkdir -p /etc/dracut.conf.d /etc/kernel
        echo dracut_rescue_image=no > /etc/dracut.conf.d/99-no-rescue.conf
        systemd-machine-id-setup; echo 'root=UUID=test ro' > /etc/kernel/cmdline
        install -d -m 700 $entries
        dnf install -y --setopt=install_weak_deps=False kernel-core"
    expect "an ordinary user cannot list the boot entries" "refute runuser -u alice -- ls $entries"
    asker=alice
    expect_plan "state $entry" to-do
    expect_plan "state $signing" to-do
    apply $entry
    expect "the entry is there" "grep -E '^linux.*fc$version' $entries/*-pixodrome-eac.conf"
    expect_plan "state $entry" "done"

    kernel="$(ask retained kernel-cachyos-lto kernel-cachyos-lts)" || fail "no plan"
    apply "$kernel"
    expect_plan "state $signing" to-do
    apply $signing
    expect_plan "state $signing" "done"
    expect "the certificate is public, and the private key is not" \
        "runuser -u alice -- cat $public/personal-key.pem | cmp - /var/lib/sbctl/keys/db/db.pem
        refute grep -r PRIVATE $public
        refute runuser -u alice -- cat /var/lib/sbctl/keys/db/db.key
        refute runuser -u alice -- cat /etc/pki/akmods/private/pixodrome-db.priv"
    expect "the kernel of Fedora is not signed again" \
        "for k in /boot/vmlinuz-*; do [[ \$k == *cachyos* ]] || refute sbverify --cert $public/personal-key.pem \"\$k\"; done"

    # A second kernel, as an update would leave it.
    expect "a kernel comes without the personal signature" 'cp /lib/modules/*cachyos*/vmlinuz /boot/vmlinuz-9.9.9-cachyos.test
        refute sbverify --cert /var/lib/pixodrome/personal-key.pem /boot/vmlinuz-9.9.9-cachyos.test'
    expect_plan "state $signing" to-do
    expect "another key signs it" 'cd /root
        openssl req -new -x509 -newkey rsa:2048 -nodes -subj /CN=other -keyout other.key -out other.pem
        sbsign --key other.key --cert other.pem --output /boot/vmlinuz-9.9.9-cachyos.test /boot/vmlinuz-9.9.9-cachyos.test'
    expect_plan "state $signing" to-do
    apply $signing
    expect_plan "state $signing" "done"
    inside 'rm /boot/vmlinuz-9.9.9-cachyos.test' || fail "the second kernel cannot be removed"
    inside 'for k in /boot/vmlinuz-*cachyos*; do cp "/lib/modules/${k#/boot/vmlinuz-}/vmlinuz" "$k"; done' ||
        fail "the signature cannot be removed"
    expect_plan "state $signing" to-do
    expect "DNF installs the kernel again" "dnf reinstall -y '${kernel}-core'"
    expect_plan "state $signing" "done"

    # What the first version of Pixodrome left: neither the certificate nor the witness.
    inside "rm -r $public" || fail "the public files cannot be removed"
    expect_plan "state $entry" to-do
    expect_plan "state $signing" to-do
    apply $entry
    apply $signing
    expect_plan "state $entry" "done"
    expect_plan "state $signing" "done"

    # A new key: what the old one signed is to sign again.
    inside "rm -r /var/lib/sbctl" || fail "the keys cannot be removed"
    expect_plan "state $signing" to-do
    apply $signing
    expect_plan "state $signing" "done"
    # The same without a public copy, if the firmware has the key of another installation:
    # a single failure, then the plan asks for the right key.
    inside "rm $public/personal-key.pem" || fail "the certificate cannot be removed"
    enrol_another_key
    expect_plan "state $key" "done"
    apply_in_vain $signing
    expect_plan "state $key" to-do
    apply $signing
    expect_plan "state $key" "done"
    expect_plan "state $signing" "done"

    expect "DNF removes the last kernel of Fedora, and the entry goes with it" \
        "dnf remove -y --setopt=protect_running_kernel=False kernel-core
        refute compgen -G '$entries/*-pixodrome-eac.conf'"
    expect_plan "state $entry" to-do
    expect_plan "state $signing" "done"
}

# The real grubby and variables of GRUB, the repository of $kernel, and two versions of
# this kernel and of the one of Fedora, in $old, $newer, $first and $last.
prepare_default_kernel() {
    # grub2-editenv looks for the device of its file, which it calls "overlay" here.
    prepare "rm /usr/bin/grubby; dnf reinstall -y grubby
        dnf install -y --setopt=install_weak_deps=False grub2-tools systemd-udev
        mkdir -p /etc/dracut.conf.d /etc/kernel /boot/grub2 /boot/loader/entries
        echo dracut_rescue_image=no > /etc/dracut.conf.d/99-no-rescue.conf
        systemd-machine-id-setup; echo 'root=UUID=test ro' > /etc/kernel/cmdline
        printf 'GRUB_DEFAULT=saved\nGRUB_ENABLE_BLSCFG=true\n' > /etc/default/grub
        touch /overlay; grub2-editenv /boot/grub2/grubenv create
        dnf copr enable -y bieszczaders/$([[ $kernel == *-lts ]] && echo kernel-cachyos || echo "$kernel")"
    old="$(versions_of "$kernel-core" | tail -n 2 | head -n 1)" newer="$(versions_of "$kernel-core" | tail -n 1)"
    first="$(versions_of kernel-core | head -n 1)" last="$(versions_of kernel-core | tail -n 1)"
    [[ $old != "$newer" && $first != "$last" ]] || fail "each kernel needs two versions: $old, $newer, $first, $last"
}
versions_of() {
    podman exec "$container" dnf -q list --showduplicates "$1" 2>> "$work/log" | awk -v name="$1.x86_64" '$1 == name { print $2 }' | sort -Vu
}
install_kernel() { inside "dnf install -y --setopt=install_weak_deps=False $1" || fail "$1 cannot be installed"; }
# The entry of Easy Anti-Cheat has the same kernel, but it is never the default one.
expect_default() {
    expect "$1: the default kernel is $2" "[[ \$(grubby --default-kernel) == '/boot/vmlinuz-$2.x86_64' ]]
        grub2-editenv list | grep -Fx \"saved_entry=\$(cat /etc/machine-id)-$2.x86_64\""
}

# The kernel that starts by default, with the real grubby and the variables of GRUB:
# what Fedora does by itself, then what each choice keeps after the updates.
case_default_kernel() {
    local cachyos=kernel-cachyos-default fedora=kernel-fedora-default kernel first last old newer
    local keeper=/etc/kernel/install.d/98-pixodrome-fedora-default.install
    local actions=/etc/dnf/libdnf5-plugins/actions.d/cachy-default.actions
    start "$AMD"
    install_pixodrome
    show_firmware 0
    kernel="$(ask retained kernel-cachyos-lto kernel-cachyos-lts)" || fail "no plan"
    prepare_default_kernel

    install_kernel "kernel-core-$first"
    expect_default "Fedora alone" "$first"
    install_kernel "$kernel-core-$old"
    expect_default "Fedora takes the last one installed" "$old"

    apply $cachyos
    # As an older Pixodrome prepared it: the new rule comes when it is applied again.
    # shellcheck disable=SC2016
    inside 'rm /etc/kernel/install.d/pixodrome-*
        echo "post_transaction:kernel*:in::/usr/bin/sh -c /usr/bin/true" > "$1"' "$actions" || fail "no older rule"
    expect_plan "state $cachyos" to-do
    apply $cachyos
    expect_plan "state $cachyos" "done"
    choices=(--add "$fedora")
    expect_plan "state $fedora" to-do
    inside 'install -m 755 /usr/libexec/pixodrome/97-pixodrome-eac.install /etc/kernel/install.d/
        /etc/kernel/install.d/97-pixodrome-eac.install refresh
        ls /boot/loader/entries/*-pixodrome-eac.conf' || fail "no entry for Easy Anti-Cheat"
    apply $fedora
    expect_default "on request" "$first"
    expect_plan "state $fedora" "done"
    install_kernel "$kernel-core-$newer"
    expect_default "after an update of CachyOS" "$first"
    install_kernel "kernel-core-$last"
    expect_default "after an update of Fedora" "$last"
    inside "dnf remove -y --setopt=protect_running_kernel=False kernel-core-$last" || fail "$last cannot be removed"
    expect_default "once this one is removed" "$first"
    install_kernel "kernel-core-$last"
    expect_default "installed again" "$last"
    run_again $fedora

    choices=()
    expect_plan "state $cachyos" to-do
    # Only that the plan installs the kernel whole, unsigned: not that $fedora stays.
    expect_plan warnings unsigned-kernels
    apply $cachyos
    expect_default "CachyOS again" "$newer"
    expect_plan "state $cachyos" "done"
    expect "nothing keeps the Fedora kernel any more" "refute test -e $keeper"
    inside "dnf reinstall -y kernel-core-$last" || fail "$last cannot be installed again"
    expect_default "after an update of Fedora" "$newer"

    # Without a kernel of Fedora, everything stays as it is.
    inside "dnf remove -y --setopt=protect_running_kernel=False kernel-core" || fail "Fedora cannot be removed"
    choices=(--add "$fedora")
    apply_in_vain $fedora
    expect_default "without a kernel of Fedora" "$newer"
    expect "nothing else has changed" "test -e $actions; refute test -e $keeper"
}

# With the NVIDIA driver of Terra, built for real: a kernel only becomes the default one with
# its module, for each choice, and the driver is not done without it.
case_default_kernel_nvidia() {
    local cachyos=kernel-cachyos-default fedora=kernel-fedora-default driver=nvidia-driver
    local kernel=kernel-cachyos first last old newer commands
    start "0x10de 0x2b85"
    install_pixodrome
    show_firmware 0
    prepare_default_kernel
    # Without these headers, akmods would bring those of CachyOS, with their kernel.
    # nouveau is in kernel-modules, which every installation of Fedora has.
    install_kernel "kernel-core-$first kernel-modules-$first kernel-devel-matched-$first"
    show_running_kernel "$first.x86_64"
    choices=(--add "$driver")
    apply_needs "$driver"
    commands="$(terra_commands "")"
    as_pixodrome $driver "$commands" || fail "the commands of $driver failed"
    expect_plan "state $driver" "done"
    expect "a kernel without a module is found" "refute /usr/libexec/pixodrome/pixodrome-driver-module check 7.0.0-1.fc$version.x86_64"
    expect "the module is gone" "rpm -e \$(rpm -qa 'kmod-nvidia-$first*')"
    expect_plan "state $driver" to-do
    as_pixodrome $driver "$commands" || fail "the commands of $driver do not repair it"
    ok "the commands of $driver build it again"
    expect_plan "state $driver" "done"
    expect "names the kernel that has the module" "[[ \$(/usr/libexec/pixodrome/pixodrome-driver-module kernels) == $first.x86_64 ]]"
    expect_nouveau

    choices=()
    install_kernel "$kernel-$old $kernel-core-$old $kernel-devel-matched-$old"
    expect_default "Fedora takes the last one installed, even without its module" "$old"
    apply $cachyos
    expect_default "CachyOS, once its module is built" "$old"
    expect_module "$old"
    install_kernel "$kernel-$newer $kernel-core-$newer $kernel-devel-matched-$newer"
    expect_waiting "$newer" "$old"
    expect_built "$newer"

    choices=(--add "$fedora")
    apply $fedora
    expect_default "Fedora again" "$first"
    install_kernel "kernel-core-$last kernel-devel-matched-$last"
    expect_waiting "$last" "$first"
    expect_built "$last"
}

# The series 580, on a computer that already has the other kernel of CachyOS, for which its
# driver cannot be built: the plan moves it to the LTS one, and removes nothing.
case_lts_580xx() {
    local cachyos=kernel-cachyos-default driver=nvidia-driver-580xx kernel=kernel-cachyos-lts
    local first last old newer current commands
    start "0x10de 0x1b81"
    install_pixodrome
    show_firmware 0
    prepare_default_kernel
    current="$(versions_of kernel-cachyos-core | tail -n 1)"
    install_kernel "kernel-core-$last kernel-modules-$last kernel-devel-matched-$last"
    show_running_kernel "$last.x86_64"
    expect_plan "retained kernel-cachyos-lto kernel-cachyos-gcc $kernel" "$kernel"
    apply_needs "$driver"
    commands="$(terra_commands -580xx)"
    as_pixodrome $driver "$commands" || fail "the commands of $driver failed"
    expect_module "$last"
    choices=()
    install_kernel "kernel-cachyos-$current kernel-cachyos-devel-matched-$current"

    # Only the driver can be applied on this kernel, which will never have it.
    restart_with "$current.x86_64"
    expect_plan "state $driver" to-do
    expect_plan warnings driver-module-missing
    as_pixodrome $driver "$commands" || fail "the commands of $driver failed on $current"
    expect "the driver cannot be built for $current" \
        "refute /usr/libexec/pixodrome/pixodrome-driver-module check '$current.x86_64'"
    expect_default "the kernel of Fedora has the driver" "$last"
    expect_plan "state $driver" "done"

    restart_with "$last.x86_64"
    expect_plan warnings "unsigned-kernels superseded-kernel"
    expect_plan "retained kernel-cachyos-lto kernel-cachyos-gcc $kernel" "$kernel"
    packages > "$work/before"
    apply $kernel
    apply $cachyos
    expect_module "$newer"
    expect_default "the move is done" "$newer"
    expect_removed
    expect_plan "state $kernel" "done"
    expect_plan warnings superseded-kernel
    inside "dnf reinstall -y kernel-cachyos-core-$current" || fail "$current cannot be installed again"
    expect_default "after an update of the other kernel" "$newer"

    restart_with "$newer.x86_64"
    packages > "$work/before"
    # The command that the warning gives.
    expect "the other kernel can be removed" "dnf remove -y kernel-cachyos-core kernel-cachyos-devel; dnf check
        [[ \$(ls /boot/vmlinuz-*cachy*) == /boot/vmlinuz-$newer.x86_64 ]]"
    expect_removed kernel-cachyos{,-core,-modules,-devel,-devel-matched}.x86_64
    expect_default "with the LTS kernel alone" "$newer"
    expect_plan warnings ""
}
# Without the module, nouveau loads all the same: the packages only keep it from loading by
# itself. No service runs here, and no module is really loaded.
expect_nouveau() {
    expect "the service of nouveau starts with the computer" \
        "systemctl is-enabled pixodrome-nouveau.service; systemd-analyze verify pixodrome-nouveau.service"
    expect "nouveau is kept from loading by itself, but not when asked by name" \
        "modprobe --showconfig | grep -qx 'blacklist nouveau'
        modprobe -S '$first.x86_64' -n -v nouveau | grep -q '/nouveau.ko'"
}
expect_module() { expect "$1 has the module of the driver" "/usr/libexec/pixodrome/pixodrome-driver-module check '$1.x86_64'"; }
# Nothing runs the services here: this is the moment before akmods, or an update at startup.
expect_waiting() {
    expect "$1 has no module yet" "refute /usr/libexec/pixodrome/pixodrome-driver-module check '$1.x86_64'"
    expect_default "$1 waits" "$2"
    expect "akmods will build it at startup" "systemctl is-enabled 'akmods@$1.x86_64.service'"
}
# What this service runs.
expect_built() {
    inside "/usr/sbin/akmods --from-kernel-posttrans --kernels '$1.x86_64'" || fail "akmods failed for $1"
    expect_module "$1"
    expect_default "once its module is there" "$1"
    expect "nothing is left to build at startup" "refute compgen -G '/etc/systemd/system/multi-user.target.wants/akmods@*'"
}

# Secure Boot was turned on by hand after the CachyOS kernel: the plan gives the default
# place back to the kernel of Fedora by itself, then to CachyOS once it is signed.
# shellcheck disable=SC2016
case_refused_kernel() {
    local cachyos=kernel-cachyos-default fedora=kernel-fedora-default signing=kernel-cachyos-signing
    local kernel first last old newer
    local keeper=/etc/kernel/install.d/98-pixodrome-fedora-default.install
    local actions=/etc/dnf/libdnf5-plugins/actions.d/cachy-default.actions
    start "$AMD"
    install_pixodrome
    show_firmware 0
    kernel="$(ask retained kernel-cachyos-lto kernel-cachyos-lts)" || fail "no plan"
    prepare_default_kernel
    install_kernel "kernel-core-$first"
    install_kernel "$kernel-core-$old $kernel-$old"
    expect_plan "retained $cachyos $fedora" "$cachyos"
    apply $cachyos
    expect_default "with Secure Boot off" "$old"

    show_firmware 1
    expect_plan warnings refused-kernels
    expect_plan "retained $cachyos $fedora" "$fedora"
    choices=(--refuse "$fedora")
    expect_plan "retained $cachyos $fedora" ""
    choices=()

    # Without a kernel of Fedora, nothing changes. The message tells to install one.
    inside "dnf remove -y --setopt=protect_running_kernel=False kernel-core" || fail "Fedora cannot be removed"
    apply_in_vain $fedora
    expect_default "without a kernel of Fedora" "$old"
    expect "nothing else has changed" "test -e $actions; refute test -e $keeper"
    expect "a kernel of Fedora comes back next to CachyOS" "dnf install -y --setopt=install_weak_deps=False kernel-core"
    inside "dnf remove -y --setopt=protect_running_kernel=False kernel-core
        dnf install -y --setopt=install_weak_deps=False kernel-core-$first" || fail "$first cannot come back"

    apply $fedora
    expect_default "repaired" "$first"
    expect_plan "state $fedora" "done"
    expect_plan warnings refused-kernels
    install_kernel "$kernel-core-$newer"
    expect_default "after an update of CachyOS" "$first"
    install_kernel "kernel-core-$last"
    expect_default "after an update of Fedora" "$last"

    # Without the main package, which is empty, the kernel stays, and is still seen.
    expect_plan "leftover other-cachyos-kernel" absent
    inside "dnf remove -y --setopt=clean_requirements_on_remove=False '$kernel'; rpm -q '$kernel-core'" ||
        fail "$kernel cannot be removed alone"
    expect_plan "leftover other-cachyos-kernel" left-in-place
    expect_plan warnings refused-kernels

    # The command that the warning gives.
    expect "the CachyOS kernels can be removed" "dnf remove -y 'kernel-cachyos*-core' 'kernel-cachyos*-devel'
        refute compgen -G '/boot/vmlinuz-*cachyos*'; refute compgen -G '/boot/loader/entries/*cachyos*'; dnf check"
    expect_default "without CachyOS" "$last"
    expect_plan warnings ""
    install_kernel "$kernel-core-$old $kernel-$old"
    expect_default "CachyOS installed again" "$last"
    expect_plan warnings refused-kernels

    # The way of the Setup Mode, which shows Secure Boot as off.
    show_firmware 0 1
    choose_cachyos
    apply_needs secure-boot-key
    fake_sbctl
    expect_plan "retained $cachyos $fedora" "$cachyos"
    apply $signing
    # Once the key is enrolled, the plan needs no choice any more.
    choices=()
    apply $cachyos
    # akmods, which the key needs, brings the last CachyOS kernel with its headers.
    expect_default "once signed" "$newer"
    show_firmware 1
    expect_plan warnings ""
    expect_plan "state $signing" "done"
    expect_plan "state $cachyos" "done"
    inside "dnf reinstall -y '$kernel-core-$newer'" || fail "$newer cannot be installed again"
    expect_default "after an update of the signed CachyOS" "$newer"
    expect "the update is signed" \
        "sbverify --cert /var/lib/pixodrome/personal-key.pem '/boot/vmlinuz-$newer.x86_64'"
    inside "dnf reinstall -y kernel-core-$last" || fail "$last cannot be installed again"
    expect_default "after an update of Fedora" "$newer"
}

# "Performance" comes after the repair, on a kernel of Fedora without its headers: those of
# CachyOS are there, which satisfy akmods too. The driver must be built for a kernel that
# Secure Boot accepts, and the refused one must not be the default one again.
# shellcheck disable=SC2016
case_driver_kernel() {
    local fedora=kernel-fedora-default driver=nvidia-driver kernel=kernel-cachyos first last old newer
    local fedora_only='^/boot(/boot)?/vmlinuz-[0-9.]+-[0-9]+\.fc[0-9]+\.x86_64$'
    start "0x10de 0x2b85"
    install_pixodrome
    prepare_default_kernel
    install_kernel "kernel-core-$first"
    show_running_kernel "$first.x86_64"
    install_kernel "$kernel-$newer $kernel-core-$newer $kernel-devel-matched-$newer"
    expect_default "CachyOS comes last" "$newer"
    show_firmware 1
    apply $fedora
    expect_default "repaired" "$first"
    expect "only the headers of CachyOS are there" "[[ \$(ls /usr/src/kernels) == *cachyos* && \$(ls /usr/src/kernels | wc -l) == 1 ]]"

    choices=(--add "$driver" --add secure-boot-mok)
    apply $driver
    expect "the default kernel is one of Fedora" "grubby --default-kernel | grep -E '$fedora_only'"
    expect "it has the driver" 'kernel="$(grubby --default-kernel)"; kernel="${kernel##*/vmlinuz-}"
        [[ $(modinfo -k "$kernel" -F version nvidia) == $(rpm -q --qf "%{version}" nvidia-driver) ]]'
}

# Flathub alone among the sources that Fedora suggests, on a new machine, then on one
# where all of them were turned on.
case_flathub() {
    local flathub=third-party-repositories
    local enabled="dnf -q repo list --enabled | awk 'NR > 1 { print \$1 }' | sort > /tmp/enabled"
    local cut="$enabled; refute grep -E 'rpmfusion-nonfree-(nvidia-driver|steam)' /tmp/enabled"
    local remote="flatpak remotes --system --columns=name,filter | grep -xP 'flathub\t-'"
    start "$AMD"
    prepare "dnf install -y --setopt=install_weak_deps=False flatpak fedora-flathub-remote"
    expect "the repositories of RPM Fusion are absent" "refute eval 'dnf repo list --all | grep rpmfusion'"
    expect_plan "state $flathub" to-do
    apply $flathub
    expect "Flathub is there, whole" "$remote"
    expect_plan "state $flathub" "done"

    # What Fedora leaves if its suggestions are declined: Flathub, but turned off.
    prepare "flatpak remote-delete --system --force flathub
        dnf install -y fedora-workstation-repositories
        fedora-third-party disable
        flatpak remotes --system --show-disabled --columns=name,options | grep -P 'flathub\t.*disabled'"
    expect_plan "state $flathub" to-do
    prepare "$enabled; cp /tmp/enabled /root/enabled"
    apply $flathub
    expect "Flathub is there, whole" "$remote"
    expect "no repository is turned on nor off" "$enabled; cmp /tmp/enabled /root/enabled"
    expect_plan "state $flathub" "done"

    prepare "fedora-third-party enable; $enabled; grep -x google-chrome /tmp/enabled
        [[ \$(grep -cE 'rpmfusion-nonfree-(nvidia-driver|steam)' /tmp/enabled) == 2 ]]
        grep -v rpmfusion-nonfree- /tmp/enabled > /root/enabled"
    expect "Flathub is already there" "$remote"
    expect_plan "state $flathub" to-do
    apply $flathub
    expect "both repositories of RPM Fusion are off" "$cut"
    expect "the others stay on" "cmp /tmp/enabled /root/enabled"
    [[ $version != 44 ]] || expect "PyCharm too" "grep PyCharm /tmp/enabled"
    expect_plan "state $flathub" "done"

    prepare "dnf config-manager setopt rpmfusion-nonfree-steam.enabled=1"
    expect_plan "state $flathub" to-do
    apply $flathub
    expect "both repositories of RPM Fusion are off" "$cut"
    expect "a user without rights gets the same answer" \
        "useradd someone; su someone -c 'dnf -q repo list --enabled' | grep google-chrome"
    run_again $flathub
    expect_plan "state $flathub" "done"
}

rpmfusion() { echo "dnf install -y https://mirrors.rpmfusion.org/$1/fedora/rpmfusion-$1-release-$version.noarch.rpm"; }
# A package outside the filter, not in the group of the codecs either, in its first
# version: an update exists in both versions of Fedora. Only files, without the
# repository: dnf does not know where it comes from.
OTHER=compat-ffmpeg4
old_other() {
    echo "rpm -q rpmfusion-free-release && known=1 || { known=; $(rpmfusion free); }
        dnf download --resolve --arch=x86_64 --arch=noarch --destdir=/root/other --disablerepo=rpmfusion-free-updates \\
            --setopt=rpmfusion-free.includepkgs= $OTHER
        [[ \$known ]] || dnf remove -y rpmfusion-free-release
        dnf install -y /root/other/*.rpm
        dnf repoquery --installed --qf '%{from_repo}' $OTHER | grep -x @commandline"
}
update_of_other="dnf repoquery --upgrades --refresh $OTHER | grep ."
filter_set="[[ \$(grep -c '^includepkgs=rpmfusion-free-release,ffmpeg,' /etc/dnf/repos.override.d/99-config_manager.repo) == 2 ]]"
no_filter="refute grep '^includepkgs=.*ffmpeg' /etc/dnf/repos.override.d/99-config_manager.repo"

# A new machine, then the same with a package of RPM Fusion added in between.
case_codecs_new() {
    start "$AMD"
    prepare "dnf install -y ffmpeg-free"
    expect_plan "leftover rpmfusion-free-packages" absent
    apply multimedia-codecs
    expect "RPM Fusion free is filtered" "$filter_set"
    expect_plan "leftover rpmfusion-free-packages" absent
    expect_plan "state multimedia-codecs" "done"
    # From nonfree only, known to dnf or not.
    inside "$(rpmfusion nonfree); dnf install -y intel-media-driver" || fail "no package from nonfree"
    expect_plan "leftover rpmfusion-free-packages" absent
    run_again multimedia-codecs
    expect "RPM Fusion free is still filtered" "$filter_set"
    expect_plan "state multimedia-codecs" "done"

    inside "$(old_other)" || fail "$OTHER cannot be installed"
    expect "the filter hides the update of $OTHER" "refute eval '$update_of_other'"
    expect_whole
    expect_plan "state multimedia-codecs" to-do
    # The filter stays if the user refuses what lifts it.
    choices=(--refuse multimedia-codecs)
    expect_plan "reason rpmfusion-free-packages" "multimedia-codecs repository-perhaps-filtered RPM Fusion free"
    choices=()
    apply multimedia-codecs
    expect_updates
}

# A package installed before dnf knows the repository.
case_codecs_rpmfusion() {
    start "$AMD"
    prepare "$(old_other)"
    expect "dnf does not know RPM Fusion" "refute eval 'dnf repo list --all | grep rpmfusion-free'"
    expect_whole
    expect_plan "state multimedia-codecs" to-do
    apply multimedia-codecs
    expect_updates
    run_again multimedia-codecs
    expect_updates
}

# Mesa counts, although it is replaced. The codecs stay done afterwards.
case_codecs_mesa() {
    start "$AMD"
    prepare "$(rpmfusion free)
        dnf install -y mesa-dri-drivers
        dnf install -y --allowerasing mesa-{va,vulkan}-drivers-freeworld"
    expect_whole
    apply multimedia-codecs
    expect "RPM Fusion free is whole" "$no_filter"
    apply amd-codecs
    expect_plan "leftover mesa-freeworld" absent
    expect_plan "state multimedia-codecs" "done"
}

expect_whole() {
    expect_plan "leftover rpmfusion-free-packages" left-in-place
    expect_plan "reason rpmfusion-free-packages" "repository-kept-whole RPM Fusion free"
}

# The updates of the other package can be seen and installed.
expect_updates() {
    expect "RPM Fusion free is whole" "$no_filter"
    expect "the update of $OTHER is visible" "$update_of_other"
    expect "it can be installed" "dnf upgrade --assumeno $OTHER 2>&1 | grep -A3 '^Upgrading' | grep $OTHER"
    expect_whole
    expect_plan "state multimedia-codecs" "done"
}

# ───────────────────────────── The tools ─────────────────────────────

ok() { echo "ok   Fedora $version, $name: $1"; }
fail() {
    echo "FAIL Fedora $version, $name: $1"
    echo "     The last lines of the log:"
    tail -n 40 "$work/log"
    exit 1
}

# What every case starts from, made again at every run: Fedora as it is today, with
# a group that the image lacks, but that every real machine has and that the
# commands of the catalogue upgrade.
make_base() {
    # Not "podman build": one that is interrupted leaves its containers.
    podman run --detach --init --name "$container" --label "pixodrome-run=$$" \
        --volume "$run/packages-$version:/var/cache/libdnf5:z" "$image:$version" sleep infinity > "$work/log" 2>&1 ||
        fail "the base cannot start"
    # Nothing runs the services here. The rest works without them.
    # shellcheck disable=SC2016
    inside 'mkdir -p /etc/dnf/libdnf5.conf.d && printf "[main]\nkeepcache=1\n" > /etc/dnf/libdnf5.conf.d/90-tests.conf
        printf "%s\n" "#!/usr/bin/bash" \
            "if [[ \$1 == @(start|stop|restart) ]]; then echo \"\$*\" >> /var/log/services-not-run; exit; fi" \
            "exec /usr/bin/systemctl \"\$@\"" > /usr/local/bin/systemctl
        chmod +x /usr/local/bin/systemctl
        dnf install -y --setopt=install_weak_deps=False @core libdnf5-plugin-actions
        mkdir -p /usr/libexec/pixodrome' || fail "the base cannot be made"
    podman commit --quiet "$container" "$base" >> "$work/log" 2>&1 || fail "the base cannot be kept"
}

# A new container whose only graphics card is this one: "VENDOR DEVICE".
start() {
    # --init: something must reap akmods, or it would seem to run for ever.
    # Neither the graphics cards, the firmware, the TPM nor the IOMMU of this machine can be
    # seen: the results must not depend on it.
    podman run --detach --rm --init --name "$container" --label "pixodrome-run=$$" \
        --volume "$run/cpuinfo:/proc/cpuinfo:ro,z" --volume "$cache/images:/var/cache/images:z" \
        --volume "$work/packages:/var/cache/libdnf5:z" \
        --security-opt unmask=/sys/firmware --tmpfs /sys/firmware:rw,notmpcopyup \
        --tmpfs /sys/class/tpm:rw,notmpcopyup --tmpfs /sys/class/iommu:rw,notmpcopyup \
        --tmpfs /sys/bus/pci/devices:rw,notmpcopyup "$base" sleep infinity > "$work/log"
    podman cp "$cli" "$container:/usr/local/bin/pixodrome-cli"
    podman cp "$here/modifications.toml" "$container:/opt/modifications.toml"
    podman cp "$control" "$container:/usr/libexec/pixodrome/"
    podman cp "$here/packaging/pixodrome.actions" "$container:/etc/dnf/libdnf5-plugins/actions.d/"
    inside 'mkdir /sys/class/tpm/tpm0 /sys/class/iommu/ivhd0
        echo 2 > /sys/class/tpm/tpm0/tpm_version_major' || fail "the TPM and the IOMMU cannot be shown"
    show_card "$1"
}

# Replaces the graphics card of the container.
show_card() {
    local vendor device
    read -r vendor device <<< "$1"
    # shellcheck disable=SC2016
    inside 'card=/sys/bus/pci/devices/0000:00:00.0
        mkdir -p "$card"
        echo "$1" > "$card/vendor"; echo "$2" > "$card/device"; echo 0x030000 > "$card/class"' \
        "$vendor" "$device" || fail "the card cannot be shown"
}

# An empty package: NAME VERSION RELEASE, lines for its description, and perhaps the
# path of a file, which names a signer.
make_package() {
    # shellcheck disable=SC2016
    inside 'rpm -q rpm-build || dnf install -y rpm-build
        printf "%s\n" "Name: $1" "Version: $2" "Release: $3" "$4" "Summary: Test" "License: MIT" \
            "%description" "Test" "%install" "[ -z \"$5\" ] || install -D /root/signer \"%{buildroot}$5\"" \
            "%files" "$5" > "/root/$1.spec"
        echo "ublue kernel" > /root/signer
        rpmbuild -bb --define "_rpmdir /root/rpms" --define "_build_name_fmt %%{NAME}-%%{VERSION}-%%{RELEASE}.%%{ARCH}.rpm" \
            "/root/$1.spec"' "$1" "$2" "$3" "$4" "${5:-}" || fail "the package $1 cannot be made"
}

# The files of system/, where the package will put them, and three fake tools. The
# images are checked and downloaded by the real skopeo, but only once: the other containers
# wait for it.
install_pixodrome() {
    local file
    podman exec "$container" mkdir -p /usr/libexec/pixodrome /usr/share/pixodrome /root/enrolled
    podman cp "$here/system/keys" "$container:/usr/share/pixodrome/keys"
    for file in pixodrome-{nvidia-signed,mok,akmods-key,personal-key,driver-kernel,driver-module,module-build,dnf-plan,default-kernel,nouveau} 96-pixodrome-sign.install \
        96-pixodrome-nvidia-titles.install 97-pixodrome-eac.install 98-pixodrome-fedora-default.install; do
        podman cp "$here/system/$file" "$container:/usr/libexec/pixodrome/"
    done
    # shellcheck disable=SC2016
    inside 'dnf install -y skopeo mokutil grubby
        # In place of the real tools: the checks only look there.
        mv /usr/bin/skopeo /usr/bin/skopeo.real
        cat > /usr/bin/skopeo <<"END"
#!/usr/bin/bash
if [[ -e /root/old-image ]]; then
    if [[ " $* " == *" copy "* ]]; then target="${*: -1}"; exec cp -r /root/old-image "${target#dir:}"; fi
    # Its digest and its labels, as they are asked for.
    . /root/layer/rpms/kmods/nvidia-vars
    printf "%s\n" sha256:old "$KERNEL_VERSION" "{\"nvidia_akmod_evr\":\"3:100-1\"}"
    exit
fi
[[ " $* " == *" copy "* ]] || exec /usr/bin/skopeo.real "$@"
source="${*: -2:1}" target="${*: -1}"
kept="/var/cache/images/${source##*:}"
exec 7> "$kept.lock"
flock 7
if [[ ! -e $kept ]]; then
    rm -rf "$kept.part"
    /usr/bin/skopeo.real "${@:1:$#-1}" "dir:$kept.part" || { rm -rf "$kept.part"; exit 1; }
    mv "$kept.part" "$kept"
fi
ln -s "$kept" "${target#dir:}"
END
        # The container has no boot entry.
        printf "#!/usr/bin/bash\n%s\n" "if [[ \$1 == --default-kernel ]]; then cut -d= -f2 /root/default-kernel; else echo \"\$*\" > /root/default-kernel; fi" > /usr/bin/grubby
        chmod +x /usr/bin/{skopeo,grubby}' || fail "Pixodrome cannot be installed"
    podman cp "$here/tests/fake-mokutil" "$container:/usr/bin/mokutil"
    # The build of a module in a service of its own: here, only its user and its directory.
    # shellcheck disable=SC2016
    inside 'cat > /usr/bin/systemd-run <<"END"
#!/usr/bin/bash
for option; do
    case "$option" in --property=WorkingDirectory=*) cd "${option##*=}" ;; --) break ;; esac
    shift
done
exec runuser -u akmods "$@"
END
        chmod +x /usr/bin/systemd-run' || fail "nothing can build a module"
}

# UEFI, with Secure Boot (1) or without it (0), no enrolled key, and perhaps in
# Setup Mode (1).
show_firmware() {
    # shellcheck disable=SC2016
    inside 'cd "$(mkdir -p /sys/firmware/efi/{efivars,mok-variables} && echo /sys/firmware/efi/efivars)"
        global=8be4df61-93ca-11d2-aa0d-00e098032b8c
        printf "\6\0\0\0\\$1" > "SecureBoot-$global"
        printf "\6\0\0\0\\$2" > "SetupMode-$global"' "$1" "${2:-0}" || fail "the firmware cannot be shown"
}

# Secure Boot is on, the key of akmods is enrolled, and the firmware lists the
# fingerprint of an unknown key.
show_unknown_key() {
    show_firmware 1
    # shellcheck disable=SC2016
    inside 'cd /sys/firmware/efi/efivars
        cp /etc/pki/akmods/certs/public_key.der /root/enrolled/akmods.der
        shim=605dab50-e046-4300-abb6-3dd810dd8b23
        {
            printf "\6\0\0\0"
            printf "\x26\x16\xc4\xc1\x4c\x50\x92\x40\xac\xa9\x41\xf9\x36\x93\x43\x28"
            printf "\x4c\0\0\0\0\0\0\0\x30\0\0\0"
            head -c 16 /dev/zero; head -c 32 /dev/zero | tr "\0" "\7"
        } > "MokListRT-$shim"' || fail "the firmware cannot be shown"
}

# Installs a kernel, and shows it as the running one instead of the one of the
# host: akmods builds the modules for it, and modinfo looks for them there.
use_installed_kernel() {
    # No rescue entry: the kernel of the release of Fedora 44 lacks a file for it.
    # shellcheck disable=SC2016
    inside 'mkdir -p /etc/dracut.conf.d
        echo "dracut_rescue_image=no" > /etc/dracut.conf.d/99-no-rescue.conf
        dnf install -y --setopt=install_weak_deps=False "$@" kernel-core kernel-devel
        kernel="$(ls /usr/src/kernels)"
        test -d "/lib/modules/$kernel"' "$@" || fail "the kernel cannot be installed"
    show_running_kernel "$(podman exec "$container" ls /usr/src/kernels)"
}
show_running_kernel() {
    # shellcheck disable=SC2016
    inside 'kernel="$1"
        cp /usr/bin/uname /usr/bin/uname.real
        printf "#!/usr/bin/bash\nif [[ \$* == -r ]]; then echo %s; else exec /usr/bin/uname.real \"\$@\"; fi\n" "$kernel" > /tmp/uname
        printf "#!/usr/bin/bash\n[[ \$1 != -k || ! -e /lib/modules/\$2/nvidia-signer ]] || exec cat /lib/modules/\$2/nvidia-signer\n" > /tmp/modinfo
        printf "exec -a modinfo /usr/bin/kmod -k %s \"\$@\"\n" "$kernel" >> /tmp/modinfo
        install -m 755 /tmp/uname /usr/bin/uname
        install -m 755 /tmp/modinfo /usr/local/bin/modinfo' "$1" || fail "the kernel cannot be shown as the running one"
}

# "! command" would not end a script run with "bash -e".
refute='refute() { if "$@"; then echo "succeeds: $*"; return 1; fi; }'
# Runs a script as root in the container, as the commands of the catalogue: with a
# code for the MOK screen on the input.
inside() { podman exec --interactive --env TARGET_USER=root "$container" bash -e -c "$refute; $1" bash "${@:2}" >> "$work/log" 2>&1 <<< bcdfgh; }

# The same for the commands of the catalogue: the identifier that declares what may be
# removed, then the commands.
as_pixodrome() {
    local removes last status=0
    removes="$(ask removes "$1")" || fail "no plan"
    last="$(podman exec "$container" dnf history list --json)"
    # shellcheck disable=SC2016
    inside 'rm -rf /run/control; mkdir -p -m 700 /run/control
        printf "%s\n" "$1" > /run/control/removes
        PIXODROME_TRANSACTIONS=/run/control exec bash -e -c "$2"' "$removes" "$2" || status=$?
    podman exec "$container" sh -c 'cat /run/control/transactions.jsonl 2> /dev/null || true' > "$work/transactions"
    podman exec "$container" sh -c 'dnf history info --json 1..last' > "$work/history"
    python3 -I - "$work/transactions" "$work/history" "$last" "$1" "${blocked:-}" <<'END' || fail "the control of $1"
import json, sys
records = [json.loads(line) for line in open(sys.argv[1])]
last = max((done["id"] for done in json.loads(sys.argv[3])), default=0)
changes = lambda packages: sorted({(p["action"], p["nevra"]) for p in packages})
allowed = [changes(record["changes"]) for record in records if not record["refusal"]]
for record in records:
    transaction = record["transaction"]
    names = sorted({p["name"] for p in transaction["removed"]})
    if names: print(f"     {sys.argv[4]}, removals:", *names, f"({'refused' if record['refusal'] else 'accepted'})")
wrong = [d for d in json.load(open(sys.argv[2])) if d["id"] > last and changes(d["packages"]) not in allowed]
for done in wrong: print("     not recorded:", done["description"])
sys.exit(bool(wrong) or any(record["refusal"] for record in records) != bool(sys.argv[5]))
END
    return "$status"
}

packages() { podman exec "$container" rpm -qa --qf '%{name}.%{arch}\n' | sort -u; }

# With the versions and the dates of installation.
everything() { podman exec "$container" rpm -qa --qf '%{nevra} %{installtime}\n' | sort; }

# After commands that failed: at most, what builds the module of the driver of Terra came.
everything_stays() {
    local changes
    changes="$(everything | comm -3 "$work/everything" -)"
    [[ $1 != nvidia-driver* ]] || changes="$(grep -vP '^\t' <<< "$changes" || true)"
    [[ -z $changes ]] || fail "the failed commands of $1 changed the packages: $changes"
}

prepare() {
    inside "set -o pipefail; $1" || fail "the leftover cannot be installed"
    packages > "$work/before"
}

# Asks the plan, through the command, for one fact.
ask() {
    podman exec --user "$asker" --env XDG_CURRENT_DESKTOP=GNOME "$container" \
        pixodrome-cli plan --json --catalogue /opt/modifications.toml "${choices[@]}" > "$work/plan.json"
    python3 -I - "$work/plan.json" "$@" <<'END'
import json, sys
plan = json.load(open(sys.argv[1]))
kind, wanted = sys.argv[2], (sys.argv[3:] or [None])[0]
retained = {entry["id"]: entry for entry in plan["retained"]}
if kind == "leftover":
    outcomes = {entry["id"]: entry["outcome"] for entry in plan["leftovers"]}
    outcome = outcomes.get(wanted, {"code": "absent"})
    print(outcome["code"], *(["by", outcome["by"]] if outcome.get("by") else []))
elif kind == "reason":
    reason = next(entry["reason"] for entry in plan["leftovers"] if entry["id"] == wanted)
    print(*(reason[k] for k in sorted(reason)))
elif kind == "undetermined":
    print(*sorted(entry["id"] for entry in plan["leftovers"] if entry["reason"]["code"] == "undetermined"))
elif kind == "leftover-commands":
    print(next(entry["commands"] for entry in plan["leftovers"] if entry["id"] == wanted and entry["to_run"]))
elif kind == "retained":
    # Those that are retained among these, in the order of the plan.
    print(*(id for id in retained if id in sys.argv[3:]))
elif kind == "blocked":
    blocked = [w for w in plan["warnings"] if w["code"] == "eac-entry-blocked"]
    print(*(word for w in blocked for word in [w["id"], *(o["option"] for o in w["options"])]))
elif kind == "usage":
    usages = [u for w in plan["warnings"] if w["code"] == "usage-to-choose" for u in w["usages"]]
    print(*(id for usage in usages if usage["code"] == wanted for id in usage["add"]))
elif kind == "state":
    print(retained[wanted]["state"]["code"])
elif kind == "to-run":
    # With what it needs, in the order of the plan.
    needed, left = set(), [wanted]
    while left:
        needed.add(id := left.pop())
        left += retained[id]["requires"]
        # One of several is enough: those that are retained.
        left += [other for other in retained[id].get("requires_if_secure_boot", []) if other in retained]
    print(*(id for id, entry in retained.items() if id in needed and entry["to_run"]))
elif kind == "later":
    print(*(w["after"] for w in plan["warnings"] if w["code"] == "eac-entry-later"))
elif kind == "applied":
    excluded = {entry["id"]: entry for entry in plan["excluded"]}
    print("yes" if (excluded[wanted]["state"] or {}).get("code") in ("done", "update-available") else "no")
elif kind == "replaced":
    print(*(w["by"] for w in plan["warnings"] if w["code"] == "applied-replaced" and w["applied"] == wanted))
elif kind == "staying":
    print(*(id for w in plan["warnings"] if w["code"] == "applied-incompatible" and w["applied"] == wanted for id in w["with"]))
elif kind == "warnings":
    print(*(warning["code"] for warning in plan["warnings"]))
elif kind == "commands":
    print(retained[wanted]["commands"])
elif kind == "removes":
    leftovers = {entry["id"]: entry for entry in plan["leftovers"]}
    print(*(retained.get(wanted) or leftovers[wanted])["removes"], sep="\n")
END
}

expect_plan() {
    local question answer
    read -ra question <<< "$1"
    answer="$(ask "${question[@]}")" || fail "no plan"
    [[ $answer == "$2" ]] || fail "$1: expected $2, got $answer"
    ok "$1: $2"
}

# In Setup Mode, the plan retains neither the personal key nor what it signs by itself: adds
# what the plan names for CachyOS.
choose_cachyos() {
    local add id
    expect_plan "retained secure-boot-key kernel-cachyos-signing" ""
    add="$(ask usage cachyos)" || fail "no plan"
    [[ -n $add ]] || fail "the plan does not offer CachyOS"
    for id in $add; do choices+=(--add "$id"); done
    expect_plan "retained secure-boot-key kernel-cachyos-signing" "secure-boot-key kernel-cachyos-signing"
}

# Runs the commands of a modification, after those of what it needs.
apply() {
    local commands
    apply_needs "$1"
    commands="$(ask commands "$1")" || fail "no plan"
    as_pixodrome "$1" "$commands" || fail "the commands of $1 failed"
    ok "the commands of $1 succeed"
    expect "dnf check finds no problem" "dnf check"
}

# The same, when the commands of the modification itself must fail.
apply_in_vain() {
    local commands
    apply_needs "$1"
    commands="$(ask commands "$1")" || fail "no plan"
    if as_pixodrome "$1" "$commands"; then fail "the commands of $1 succeeded"; fi
    ok "the commands of $1 fail"
}

# Runs the commands of what a modification needs.
apply_needs() {
    local ids
    ids="$(ask to-run "$1")" || fail "no plan"
    [[ " $ids " == *" $1 "* ]] || fail "$1 is not to run"
    apply_needs_only "$1"
}
# The same for a modification that is done itself.
apply_needs_only() {
    local ids id commands
    ids="$(ask to-run "$1")" || fail "no plan"
    for id in $ids; do
        [[ $id != "$1" ]] || continue
        commands="$(ask commands "$id")" || fail "no plan"
        as_pixodrome "$id" "$commands" || fail "the commands of $id failed"
        ok "the commands of $id succeed"
    done
}

# Runs the own commands of a leftover.
apply_leftover() {
    local commands
    commands="$(ask leftover-commands "$1")" || fail "$1 is not to run"
    as_pixodrome "$1" "$commands" || fail "the commands of $1 failed"
    ok "the commands of $1 succeed"
    expect "dnf check finds no problem" "dnf check"
}

# The own commands of a leftover fail, and not one package changes.
expect_refused() {
    local commands
    commands="$(ask leftover-commands "$1")" || fail "$1 is not to run"
    everything > "$work/everything"
    if as_pixodrome "$1" "$commands"; then fail "the commands of $1 take another package with it"; fi
    tail -n 5 "$work/log" | grep -q "needs-the-" || fail "the commands of $1 failed for another reason"
    everything | cmp -s "$work/everything" - || fail "the failed commands of $1 changed the packages"
    ok "the commands of $1 fail and change nothing when another package needs it"
}

# Runs the commands of a modification that is already done.
run_again() {
    local commands
    commands="$(ask commands "$1")" || fail "no plan"
    as_pixodrome "$1" "$commands" || fail "the commands of $1 failed the second time"
    ok "the commands of $1 succeed again"
}

expect() { if inside "$2"; then ok "$1"; else fail "not true: $1"; fi; }
expect_installed() { expect "$1 is installed" "rpm -q $1"; }

# The packages that are gone since the preparation: these ones and no other.
expect_removed() {
    local gone expected
    gone="$(packages | comm -23 "$work/before" - | xargs)"
    expected="$(printf '%s\n' "$@" | sort | xargs)"
    [[ $gone == "$expected" ]] || fail "expected to remove only $expected, removed $gone"
    ok "only removes ${expected:-nothing}"
}

# About how many minutes the long cases take, with 12 compilers for each, only to share the
# work: a case that is not here counts as 1.
declare -A minutes=([nvidia_rpmfusion]=2 [nvidia_rpmfusion_580xx]=3 [signed_rpmfusion]=3 [signed_terra]=4
    [signed_terra_580xx]=4 [signed_update]=3 [series_terra]=8 [series_signed]=8 [boot_states]=2
    [default_kernel]=1 [default_kernel_nvidia]=8 [lts_580xx]=6 [refused_kernel]=3 [driver_kernel]=3)

# The cases with the longest first, and only those of the part K of N: each case goes, in
# this order, to the part that has the least to do.
share_out() {
    local case part least totals=()
    for ((part = 0; part < $2; part++)); do totals[part]=0; done
    for case in "${cases[@]}"; do echo "${minutes[$case]:-1} $case"; done | sort --stable -k 1,1nr |
        while read -r length case; do
            least=0
            for part in "${!totals[@]}"; do ((totals[part] >= totals[least])) || least=$part; done
            totals[least]=$((totals[least] + length))
            [[ $least != "$(($1 - 1))" ]] || echo "$case"
        done
}

versions=() cases=() part=1/1 list=
while [[ $# -gt 0 ]]; do
    case "$1" in
        --jobs | --compilers) read_bound "$1" "${2:-}"; shift ;;
        --part) part="${2:-}"; shift ;;
        --list) list=1 ;;
        *)  if [[ " ${all_versions[*]} " == *" $1 "* ]]; then versions+=("$1")
            elif [[ " ${all_cases[*]} " == *" $1 "* ]]; then cases+=("$1")
            else usage "Neither a version (${all_versions[*]}) nor a case (${all_cases[*]}): $1"; fi ;;
    esac
    shift
done
[[ ${#versions[@]} -gt 0 ]] || versions=("${all_versions[@]}")
[[ ${#cases[@]} -gt 0 ]] || cases=("${all_cases[@]}")
is_count "${part%/*}" && is_count "${part#*/}" && [[ $part == */* && ${part%/*} -le ${part#*/} ]] ||
    usage "--part needs K/N, such as 2/4: $part"
mapfile -t cases < <(share_out "${part%/*}" "${part#*/}")
tasks=()
for case in "${cases[@]}"; do for version in "${versions[@]}"; do tasks+=("$version $case"); done; done
if [[ -n $list ]]; then printf '%s\n' "${tasks[@]}"; exit; fi
[[ ${#tasks[@]} -gt 0 ]] || usage "No case in the part $part"

[[ $EUID -ne 0 ]] || { echo "Not as root: the containers must be rootless." >&2; exit 2; }
cache="${PIXODROME_TEST_CACHE:-${XDG_CACHE_HOME:-$HOME/.cache}/pixodrome-tests}"
mkdir -p "$cache/images"

cargo build --locked --quiet --manifest-path "$here/Cargo.toml" --package pixodrome-cli --package pixodrome-application \
    --target-dir "$here/target"
cli="$here/target/debug/pixodrome-cli" control="$here/target/debug/pixodrome-transaction-check"

# ───────────────────────── What is downloaded ─────────────────────────

# Copies the files of a directory that find selects: with the same blocks on the disk if it
# can, or else the packages, which nobody changes in place, are the same files.
copy_files() {
    local from="$1" to="$2"
    shift 2
    mkdir -p "$to"
    cd "$from"
    find . -type f "$@" -print0 | xargs -0 --no-run-if-empty cp -p --reflink=always --parents -t "$to" 2> /dev/null || {
        find . -type f "$@" -name '*.rpm' -print0 | xargs -0 --no-run-if-empty cp -pfl --parents -t "$to"
        find . -type f "$@" ! -name '*.rpm' -print0 | xargs -0 --no-run-if-empty cp -pf --parents -t "$to"
    }
    cd - > /dev/null
}

# Runs a command alone on what is kept for this version, by every run or by this one.
alone() {
    local descriptor lock="$1/lock-$version"
    shift
    (
        exec {descriptor}> "$lock"
        flock --timeout 60 "$descriptor" || { echo "waiting for $lock"; flock "$descriptor"; }
        "$@"
    )
}

# The packages for this run, without the old ones nor what dnf knew of the repositories.
take_packages() {
    mkdir -p "$cache/packages-$version"
    find "$cache/packages-$version" -name '*.rpm' -mtime +14 -delete
    copy_files "$cache/packages-$version" "$run/packages-$version" -name '*.rpm'
}

packages_in() { (cd "$1" && find . -name '*.rpm' -size +0 -printf '%P\t%s %T@\n' | sort); }
# After a case: its new packages, for the next cases and the next runs. Each one appears
# whole, in place of any other.
keep_packages() {
    local package kept="$run/packages-$version"
    comm -23 <(packages_in "$work/packages") <(packages_in "$kept") | cut -f 1 > "$work/new-packages"
    while IFS= read -r package; do
        mkdir -p "$(dirname "$kept/$package")" "$(dirname "$cache/packages-$version/$package")"
        ln -f "$work/packages/$package" "$kept/$package"
        mv -f "$work/packages/$package" "$cache/packages-$version/$package"
    done < "$work/new-packages"
}
# The lists of a repository that no other case of this run has read, for the next ones.
keep_lists() {
    local repository kept
    for repository in "$work/packages"/*/; do
        kept="$run/packages-$version/$(basename "$repository")"
        [[ -d $repository/repodata && ! -d $kept/repodata ]] || continue
        mkdir -p "$kept"
        find "$repository" -mindepth 1 -maxdepth 1 ! -name packages -exec cp -a --reflink=auto -t "$kept" {} +
    done
}

# ───────────────────────────── The runs ─────────────────────────────

run_task() {
    version="${1% *}" name="${1#* }"
    case $name in base) try_base ;; *) try_case ;; esac
}

try_base() {
    work="$run/$version-$name" base="$bases:$version" container="pixodrome-leftovers-$$-$version-$name"
    mkdir "$work"
    start_label
    trap clean_base EXIT
    trap 'exit 130' INT TERM
    alone "$cache" take_packages
    if ! podman image exists "$image:$version"; then
        touch "$run/pulled-$version"
        podman pull --quiet "$image:$version" > /dev/null
    fi
    make_base
}
clean_base() {
    local code=$?
    trap '' INT TERM
    podman rm --force --ignore --time 0 "$container" > /dev/null || true
    end_label
    exit "$code"
}

# Only what this case created.
clean() {
    local code=$?
    trap '' INT TERM
    podman rm --force --ignore --time 0 "$container" > /dev/null || true
    if [[ $code != 130 ]]; then alone "$cache" alone "$run" keep_packages || echo "The new packages are not kept"; fi
    if [[ $code == 0 ]]; then alone "$run" keep_lists || echo "The lists of the repositories are not kept"; fi
    end_label
    rm -rf "$work"
    exit "$code"
}

try_case() {
    choices=() not_tried=() asker=root SECONDS=0
    work="$run/$version-$name" base="$bases:$version" container="pixodrome-leftovers-$$-$version-$name"
    mkdir "$work"
    start_label
    trap clean EXIT
    trap 'exit 130' INT TERM
    alone "$run" copy_files "$run/packages-$version" "$work/packages"
    "case_$name"
    echo "     ends after $SECONDS s"
    [[ ${#not_tried[@]} -gt 0 ]] || return 0
    printf 'NOT TRIED %s\n' "${not_tried[@]}"
    exit 1
}

# Only what this run created.
clean_run() {
    local version
    for version in "${versions[@]}"; do
        podman rmi --ignore "$bases:$version" > /dev/null || true
        [[ ! -e $run/pulled-$version ]] || podman rmi --ignore "$image:$version" > /dev/null 2>&1 || true
    done
    rm -rf "$run"
}

# Read whole before it runs, with its last line: this file may change meanwhile.
main() {
    local others="" directory task ready=()
    # What a run that was killed has left. The images are only for the runs that go on.
    for directory in "$cache"/run-*; do
        [[ -d $directory ]] || continue
        if kill -0 "${directory##*-}" 2> /dev/null; then others=1; else rm -rf "$directory"; fi
    done
    [[ -n $others ]] || find "$cache/images" -mindepth 1 -maxdepth 1 -mtime +14 -exec rm -rf {} +

    run="$cache/run-$$" bases="localhost/pixodrome-leftovers-$$"
    mkdir "$run"
    trap clean_run EXIT
    remove_old_computers
    set_bounds "$cache"
    few_processors "$compilers" > "$run/cpuinfo"
    echo "     ${#tasks[@]} cases, $at_once at the same time with $compilers compilers each"

    run_tasks "${versions[@]/%/ base}"
    for task in "${tasks[@]}"; do
        if [[ " ${failed[*]} " == *" ${task% *} base "* ]]; then failed+=("$task"); else ready+=("$task"); fi
    done
    run_tasks "${ready[@]}"
    if [[ ${#failed[@]} -gt 0 ]]; then
        printf 'FAILED or not tried: Fedora %s\n' "${failed[@]}"
        exit 1
    fi
    echo "ok   everything, $(date +%F)"
}
main; eval exit
