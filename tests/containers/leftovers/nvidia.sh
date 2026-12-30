# shellcheck shell=bash
# The cases of leftovers.sh about the NVIDIA drivers: from RPM Fusion, from Terra, signed, and
# from one series to another.
# To source, not to run.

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
    show_firmware 1
    choices=(--add "$driver" --add secure-boot-mok)
    # Its key was never confirmed: Secure Boot refuses it, and one pass replaces it.
    expect_plan "retained secure-boot-mok $driver" "secure-boot-mok $driver"
    expect_plan "leftover nvidia-rpmfusion" "replaced by $driver"
    expect_plan warnings "older-kernel-possible nvidia-key-missing"
    # For one series, that is what follows. For the other one, the key alone first: the driver in
    # place works once it is confirmed, so it waits for the next pass.
    if [[ -n $series ]]; then
        apply secure-boot-mok
        expect "the key is requested" "grep -q -- --import /root/requests"
        expect_plan "retained secure-boot-mok $driver" secure-boot-mok
        expect_plan "leftover nvidia-rpmfusion" left-in-place
        expect_plan warnings local-key-first
        for package in "${old[@]}"; do expect_installed "$package"; done
        expect "the module of the old driver is there" "modinfo nvidia"
        # The MOK screen is missed: nothing works any less than before.
        inside "rm /root/requests; show-keys" || fail "the request cannot be lost"
        expect_plan "retained secure-boot-mok $driver" "secure-boot-mok $driver"
        enrol_local_key
        expect_plan "state secure-boot-mok" "done"
        choices=(--add "$driver")
        expect_plan "leftover nvidia-rpmfusion" "replaced by $driver"
        expect_plan warnings older-kernel-possible
    fi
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
    if [[ -z $series ]]; then
        expect "the key is requested" "grep -q -- --import /root/requests"
        expect "its key waits for the MOK screen" "status=0; /usr/libexec/pixodrome/pixodrome-signatures module || status=\$?; [[ \$status == 10 ]]"
        enrol_local_key
    fi
    expect "Secure Boot accepts it" "/usr/libexec/pixodrome/pixodrome-signatures module"
    expect_plan "leftover nvidia-rpmfusion" absent
    expect_plan "state $driver" "done"
    expect_plan warnings ""
}

# Installs the driver of RPM Fusion for a series, with these packages.
rpmfusion_driver() {
    echo "$(rpmfusion free); $(rpmfusion nonfree)
        dnf install -y akmods
        kmodgenca --auto
        dnf install -y akmod-nvidia$1 $2
        timeout 900 bash -c 'until modinfo -F version nvidia; do sleep 1; done'"
}

# The 580 series is only tried with the driver of Terra: these cases are slow, and the rest
# is the same.
case_signed_rpmfusion() { replace_by_signed "0x10de 0x2b85" "" rpmfusion; }
case_signed_terra() { replace_by_signed "0x10de 0x2b85" "" terra; }
case_signed_terra_580xx() { replace_by_signed "0x10de 0x1b81" -580xx terra; }

# The unknown key is not the one of akmods: the commands stop, and the driver is not even downloaded.
# The key of akmods stays in /root.
another_key_stops() {
    local commands
    commands="$(ask commands "$1")" || fail "no plan"
    inside "mv /root/enrolled/akmods.der /root/; echo another > /root/enrolled/another.der" || fail "no other key"
    if as_pixodrome "$1" "$commands"; then fail "the commands of $1 succeeded"; fi
    expect "$1: another unknown key stops it, and nothing is asked for" \
        "/usr/libexec/pixodrome/pixodrome-nvidia-signed check-mok 2>&1 | grep 'the unknown key is another one'
        [[ ! -s /root/requests && ! -s /etc/dnf/versionlock.toml ]]; $old_module"
}

# The card, the end of the names of its series, and the driver that is there.
replace_by_signed() {
    local card="$1" series="$2" source="$3" signed="nvidia-signed$2" flavour=open old commands key=universal-blue-key
    local removed=("akmod-nvidia$series.x86_64") removal=akmods-key-removal fedora=kernel-fedora-default modules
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
        use_installed_kernel "$of_the_release"
        choices=(--add "nvidia-driver$series")
        apply_needs "nvidia-driver$series"
        commands="$(terra_commands "$series")"
        install_pixodrome
        prepare "dnf install -y akmods; kmodgenca --auto; $commands"
        # For the current series, the image has packages of the other names.
        old="akmod-nvidia$series"
    fi
    inside "timeout 900 bash -c 'while pgrep -x akmods; do sleep 1; done'" || fail "akmods does not end"
    make_package needs-the-leftover 1 1 "Requires: $old"
    prepare "dnf install -y /root/rpms/needs-the-leftover-*.rpm; $old_module"
    [[ $source == terra ]] || install_pixodrome
    show_unknown_key

    choices=()
    ! ask state "$signed" > /dev/null 2>&1 || fail "$signed is retained by itself"
    choices=(--add "$signed")
    if [[ $source == rpmfusion ]]; then
        # In Setup Mode.
        show_firmware 0 1
        # Its signature is read. No kernel is in /boot in these containers.
        # shellcheck disable=SC2016
        inside 'kernel="$(uname -r)"; cp "/lib/modules/$kernel/vmlinuz" "/boot/vmlinuz-$kernel"' || fail "no kernel in /boot"
        expect_plan "leftover nvidia-rpmfusion" left-in-place
    fi
    # The driver that is there works: the key of the new one comes first, alone.
    expect_plan "retained $key $signed $removal eac-boot-entry" "$key"
    expect_plan "replaced nvidia-driver$series" ""

    another_key_stops "$key"
    inside "mv /root/akmods.der /root/enrolled/" || fail "the key cannot be shown"
    expect "another unknown key next to the one of akmods stops it too" \
        "/usr/libexec/pixodrome/pixodrome-nvidia-signed check-mok 2>&1 | grep 'another unknown key is enrolled'"
    inside "rm /root/enrolled/another.der" || fail "the other key cannot be removed"

    # The first pass changes no package.
    as_pixodrome "$key" "$(ask commands "$key")" || fail "the commands of $key failed"
    expect "only the key of Universal Blue is requested" \
        "[[ \$(cat /root/requests) == '--import /usr/share/pixodrome/keys/ublue-secure-boot.der' && \$(< /root/timeout) == -1 ]]
        $old_module"
    expect_plan "retained $signed $removal" ""
    # The user confirms it on the MOK screen: the second pass can replace the driver.
    inside "rm /root/requests; cp /usr/share/pixodrome/keys/ublue-secure-boot.der /root/enrolled/; show-keys" ||
        fail "the key cannot be enrolled"
    expect_plan "retained $signed $removal" "$signed $removal"
    if [[ $source == terra ]]; then expect_plan "replaced nvidia-driver$series" "$signed"
    else expect_plan "leftover nvidia-rpmfusion" "replaced by $signed"; fi
    expect_plan "later" "$removal"
    another_key_stops "$signed"
    inside "mv /root/akmods.der /root/enrolled/; rm /root/enrolled/another.der" || fail "the key cannot be shown"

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
    # The last two built the module.
    expect_removed "${removed[@]}" "${modules[@]}" akmods.noarch kernel-devel-matched.x86_64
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
    expect "no key is asked for again" "[[ ! -s /root/requests ]]"
    expect_plan "leftover nvidia-rpmfusion" absent
    expect_plan "state $signed" "done"

    # The plan would only repair the driver while a kernel without its module runs.
    restart_on_signed_kernel
    # The key stays as long as the kernel of Fedora is not the default one for sure: this startup
    # menu ignores that choice.
    inside "echo GRUB_DEFAULT=0 > /etc/default/grub" || fail "no startup menu"
    commands="$(ask commands $removal)"
    if as_pixodrome $removal "$commands"; then fail "the key is deleted before the default kernel"; fi
    expect "no deletion of a key is requested yet" "refute grep -e --delete /root/requests"
    # No kernel has its startup image in these containers.
    inside "echo GRUB_DEFAULT=saved > /etc/default/grub; . /var/lib/pixodrome/nvidia-signed
        cp --update=none /lib/modules/\$kernel/vmlinuz /boot/vmlinuz-\$kernel; touch /boot/initramfs-\$kernel.img" || fail "no startup menu"
    apply $fedora
    # The new key is accepted: it is not asked for again.
    as_pixodrome $removal "$commands" || fail "the commands of $removal failed"
    expect "then the deletion of the key of akmods" "[[ \$(cat /root/requests) == '--delete /etc/pki/akmods/certs/public_key.der' ]]"
    # In Setup Mode, Secure Boot is still to turn on.
    if [[ $source == rpmfusion ]]; then expect_plan warnings "eac-entry-later not-ready-for-secure-boot"
    else expect_plan warnings "eac-entry-later"; fi
    ! ask state eac-boot-entry > /dev/null 2>&1 || fail "the EAC entry comes before the restart"
    inside 'rm /root/enrolled/akmods.der; sed -i /^--delete/d /root/requests; show-keys' || fail "the key cannot be forgotten"
    choices=()
    expect_plan "retained $signed eac-boot-entry $removal" "$signed eac-boot-entry"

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
    inside "rm /root/requests; show-keys"
    expect_plan "state $key" to-do
    expect_plan warnings nvidia-key-missing
    expect_plan "to-run $signed" "$key"
    apply_needs_only "$signed"
    expect "the key is asked for again" "[[ \$(cat /root/requests) == '--import /usr/share/pixodrome/keys/ublue-secure-boot.der' ]]"
    inside "rm /root/requests; cp /usr/share/pixodrome/keys/ublue-secure-boot.der /root/enrolled/; show-keys"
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
    prepare "cp /etc/dnf/versionlock.toml /root/locks"
    # As if the newest kernel of Fedora, that akmods brings, was not there yet.
    inside "mv /lib/modules/$new/vmlinuz /root/" || fail "$new cannot be hidden"
    fill_boot
    keeps_signed_driver
    grep -qF "/boot has 20 MiB left" "$work/log" || fail "no reason"
    expect "without room in /boot for this kernel, nothing comes" "refute rpm -q akmods"
    empty_boot
    inside "mv /root/vmlinuz /lib/modules/$new/" || fail "$new cannot come back"
    make_package needs-the-leftover 1 1 "Requires: kmod-nvidia"
    prepare "dnf install -y /root/rpms/needs-the-leftover-*.rpm"
    keeps_signed_driver
    expect "akmods, which came to build the other one, has to leave" \
        "rpm -q akmods; status=0; /usr/libexec/pixodrome/pixodrome-nvidia-signed check $flavour || status=\$?; [[ \$status == 10 ]]"
    prepare "rpm -e needs-the-leftover"
    as_pixodrome "$driver" "$commands" || fail "the commands of $driver failed"
    ok "the commands of $driver succeed"
    expect "dnf check finds no problem" "dnf check"
    expect "only the lock of the user stays" "[[ \$($names) == bash ]]"
    # It came with akmods. Without this package, it lacks most drivers.
    expect "the newest kernel of Fedora is whole" "rpm -q kernel-modules-$new"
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

# The driver of Terra cannot take its place.
keeps_signed_driver() {
    if as_pixodrome "$driver" "$commands"; then fail "the commands of $driver succeeded"; fi
    expect_removed
    expect "a failure keeps the signed driver and its locks" \
        "cmp /root/locks /etc/dnf/versionlock.toml; [[ \$(. /var/lib/pixodrome/nvidia-signed; modinfo -k \$kernel -F signer nvidia) == 'ublue kernel' ]]"
}

restart_with() {
    inside "rm -f /run/pixodrome-next-kernel; sed -i 's/echo .*; else/echo $1; else/' /usr/bin/uname; [[ \$(uname -r) == $1 ]]" ||
        fail "the kernel $1 cannot be shown as the running one"
    echo "$1" > "$work/osrelease"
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
        # As the real one, this kernel has the signature of Fedora.
        cp "$(find /lib/modules -name vmlinuz | head -n 1)" "/boot/vmlinuz-$1"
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
    use_installed_kernel "$of_the_release"
    choices=(--add "nvidia-driver$2")
    apply_needs "nvidia-driver$2"
    commands="$(terra_commands "$2")"
    install_pixodrome
    prepare "dnf install -y akmods; kmodgenca --auto; $commands"
    inside "timeout 900 bash -c 'while pgrep -x akmods; do sleep 1; done'" || fail "akmods does not end"
    # The signed driver needs a firmware that has Secure Boot.
    show_firmware 0
}

# From now on, no module can be built, except for this kernel, even once other headers come.
# A real incompatibility ends one day.
break_headers() {
    # shellcheck disable=SC2016
    inside 'cat > /root/break <<"END"
#!/usr/bin/bash
for header in /usr/src/kernels/*/include/linux/module.h; do
    [[ $header != */"$(cat /root/not-broken)".x86_64/* ]] && ! grep -q "broken on purpose" "$header" || continue
    # Not beside it: a file of no package would keep the directory of the headers.
    cp --parents "$header" /root/kept; echo "#error broken on purpose" >> "$header"
done
END
        mkdir -p /root/kept; chmod +x /root/break; echo "$1" > /root/not-broken; /root/break
        echo "post_transaction:kernel-devel:in::/root/break" > /etc/dnf/libdnf5-plugins/actions.d/break.actions' "$1" || fail "no headers"
}
mend_headers() {
    # shellcheck disable=SC2016
    inside 'rm /etc/dnf/libdnf5-plugins/actions.d/break.actions
        for header in /usr/src/kernels/*/include/linux/module.h; do
            if [[ -e /root/kept$header ]]; then mv "/root/kept$header" "$header"; fi
        done' || fail "no headers"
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
        break_headers none
        everything > "$work/everything"
        if as_pixodrome "$next" "$commands"; then fail "the commands of $next succeeded"; fi
        grep -q "the new NVIDIA driver could not be built: the old one stays" "$work/log" ||
            fail "the commands of $next failed for another reason"
        everything_stays "$next"
        expect "$present still has its module" "[[ -n \$(/usr/libexec/pixodrome/pixodrome-driver-module kernels) ]]"
        ok "the commands of $next keep $present when the new driver builds for no kernel"
        mend_headers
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
# 32 bits may lag behind: they do not matter here. The other arguments are choices to add.
terra_commands() {
    local driver="nvidia-driver$1" commands
    choices=(--add "$driver" "${@:2}")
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
