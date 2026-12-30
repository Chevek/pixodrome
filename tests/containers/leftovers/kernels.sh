# shellcheck shell=bash
# The cases of leftovers.sh about kernels: the one that starts by default, and the module of
# the NVIDIA driver in each.
# To source, not to run.

# What the plan of an ordinary user says about the signature of the kernels and the entry
# for Easy Anti-Cheat: real CachyOS and Fedora kernels, real signatures and real plugins
# of kernel-install, but no start.
# shellcheck disable=SC2016
case_boot_states() {
    local kernel signing=kernel-cachyos-local-signing entry=eac-boot-entry
    local entries=/boot/loader/entries public=/var/lib/pixodrome
    start "$AMD"
    install_pixodrome
    show_firmware 1
    kernel="$(ask cachyos)" || fail "no plan"
    prepare "useradd alice
        mkdir -p /etc/dracut.conf.d /etc/kernel
        echo dracut_rescue_image=no > /etc/dracut.conf.d/99-no-rescue.conf
        systemd-machine-id-setup; echo 'root=UUID=test ro' > /etc/kernel/cmdline
        install -d -m 700 $entries
        dnf install -y --setopt=install_weak_deps=False kernel-core"
    expect "an ordinary user cannot list the boot entries" "refute runuser -u alice -- ls $entries"
    asker=alice
    expect_plan "state $entry" to-do
    apply $entry
    expect "the entry is there" "grep -E '^linux.*fc$version' $entries/*-pixodrome-eac.conf"
    expect_plan "state $entry" "done"

    # What the first version of Pixodrome left: no witness.
    inside "rm -r $public" || fail "the public files cannot be removed"
    expect_plan "state $entry" to-do
    apply $entry
    expect_plan "state $entry" "done"
    expect "DNF removes the last kernel of Fedora, and the entry goes with it" \
        "dnf remove -y --setopt=protect_running_kernel=False kernel-core
        refute compgen -G '$entries/*-pixodrome-eac.conf'"
    expect_plan "state $entry" to-do

    # The key of akmods is enrolled, for the CachyOS kernel.
    choices=(--add "$kernel")
    prepare "dnf install -y akmods; /usr/libexec/pixodrome/pixodrome-akmods-key; /usr/libexec/pixodrome/pixodrome-local-key publish"
    enrol_local_key
    apply "$kernel"
    expect_plan "state $signing" "done"
    expect "the certificate is public, and the private key is not" \
        "runuser -u alice -- cat $public/local-key.der | cmp - /etc/pki/akmods/certs/public_key.der
        refute grep -r PRIVATE $public
        refute runuser -u alice -- cat /etc/pki/akmods/private/private_key.priv"

    # A second kernel, as an update would leave it.
    expect "a kernel comes without the local signature" 'cp /lib/modules/*cachyos*/vmlinuz /boot/vmlinuz-9.9.9-cachyos.test'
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

    # The hook of another version of Pixodrome: it is to replace, and the kernels stay signed.
    inside 'echo "# older" >> /etc/kernel/install.d/96-pixodrome-sign.install' || fail "the hook cannot be changed"
    expect_plan "state $signing" update-available
    apply $signing
    expect_plan "state $signing" "done"

    # Its version has "cachylts1", not "cachyos1".
    expect "the hook signs a new LTS kernel" "dnf copr enable -y bieszczaders/kernel-cachyos
        dnf install -y --setopt=install_weak_deps=False kernel-cachyos-lts-core
        openssl x509 -inform DER -in $public/local-key.der -out /root/local.pem
        sbverify --cert /root/local.pem /boot/vmlinuz-*cachylts*"
    expect_plan "state $signing" "done"
}

# The real grubby and variables of GRUB, the repository of $kernel, and two versions of
# this kernel and of the one of Fedora, in $old, $newer, $first and $last.
prepare_default_kernel() {
    # grub2-editenv looks for the device of its file, which it calls "overlay" here, or "tmpfs".
    prepare "rm /usr/bin/grubby; dnf reinstall -y grubby
        dnf install -y --setopt=install_weak_deps=False grub2-tools systemd-udev
        mkdir -p /etc/dracut.conf.d /etc/kernel /boot/grub2 /boot/loader/entries
        echo dracut_rescue_image=no > /etc/dracut.conf.d/99-no-rescue.conf
        systemd-machine-id-setup; echo 'root=UUID=test ro' > /etc/kernel/cmdline
        printf 'GRUB_DEFAULT=saved\nGRUB_ENABLE_BLSCFG=true\n' > /etc/default/grub
        touch /overlay /tmpfs; grub2-editenv /boot/grub2/grubenv create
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
    add_cachyos_kernel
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

    choices=(--add "$kernel")
    expect_plan "state $cachyos" to-do
    # Only that the plan installs the kernel whole, unsigned: not that $fedora stays.
    expect_plan warnings unsigned-kernels
    inside "sed -i 's/^GRUB_DEFAULT=.*/GRUB_DEFAULT=0/' /etc/default/grub" || fail "the menu cannot be changed"
    expect_plan warnings "default-kernel-ignored unsigned-kernels"
    apply_in_vain $cachyos
    inside "sed -i 's/^GRUB_DEFAULT=.*/GRUB_DEFAULT=saved/' /etc/default/grub" || fail "the menu cannot be changed back"
    expect_default "with a fixed entry, nothing changes" "$last"
    apply $cachyos
    expect_default "CachyOS again" "$newer"
    expect_plan "state $cachyos" "done"
    expect "nothing keeps the Fedora kernel any more" "refute test -e $keeper"
    inside "dnf reinstall -y kernel-core-$last" || fail "$last cannot be installed again"
    expect_default "after an update of Fedora" "$newer"
    inside "dnf remove -y --setopt=protect_running_kernel=False $kernel-core-$newer" || fail "$newer cannot be removed"
    expect_default "once this one is removed" "$old"
    install_kernel "$kernel-core-$newer"
    expect_default "installed again" "$newer"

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
    expect_default "without any choice yet, the new kernel waits for its module" "$first"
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

# "Performance" without any choice of a kernel: DNF alone installs the next ones, then even
# without Pixodrome. No service runs here: what akmods does at startup is started by hand.
case_driver_default() { follow_driver "0x10de 0x2b85" ""; }
case_driver_default_580xx() { follow_driver "0x10de 0x1b81" -580xx; }
follow_driver() {
    local driver="nvidia-driver$2" akmod="akmod-nvidia$2" kernel=kernel-cachyos first last old newer commands
    local rule=/etc/dnf/libdnf5-plugins/actions.d/pixodrome-driver-default.actions
    start "$1"
    install_pixodrome
    show_firmware 0
    prepare_default_kernel
    install_kernel "kernel-core-$first kernel-modules-$first kernel-devel-matched-$first"
    show_running_kernel "$first.x86_64"
    choices=(--add "$driver")
    apply_needs "$driver"
    commands="$(terra_commands "$2")"
    as_pixodrome "$driver" "$commands" || fail "the commands of $driver failed"
    expect_plan "state $driver" "done"
    expect_default "with its driver" "$first"

    # As an older Pixodrome applied it: Fedora alone decides, until it is applied again.
    inside "rm $rule /etc/kernel/install.d/98-pixodrome-driver-default.install" || fail "no older version"
    expect_plan "state $driver" to-do
    install_kernel "kernel-core-$last kernel-modules-$last kernel-devel-matched-$last"
    expect_default "without the rule" "$last"
    as_pixodrome "$driver" "$commands" || fail "the commands of $driver do not add the rule"
    expect_plan "state $driver" "done"
    expect_waiting "$last" "$first"

    # The same kernel comes again, and Pixodrome is gone.
    inside "mv /usr/libexec/pixodrome /root/removed; mv /etc/dnf/libdnf5-plugins/actions.d/pixodrome.actions /root/" ||
        fail "Pixodrome cannot be removed"
    inside "dnf reinstall -y kernel-core-$last" || fail "$last cannot be installed again"
    expect_default "without Pixodrome, $last waits" "$first"
    inside "/usr/sbin/akmods --from-kernel-posttrans --kernels '$last.x86_64'" || fail "akmods failed for $last"
    expect_default "without Pixodrome, once its module is there" "$last"

    install_kernel "$kernel-$newer $kernel-core-$newer $kernel-devel-matched-$newer"
    expect_default "a kernel of CachyOS waits too" "$last"
    inside "/usr/sbin/akmods --from-kernel-posttrans --kernels '$newer.x86_64' || true" || fail "akmods cannot run"
    if [[ -z $2 ]]; then
        expect_default "once its module is there" "$newer"
    else
        expect "the driver of the series 580 cannot be built for it" "refute modinfo -k '$newer.x86_64' nvidia"
        expect_default "it goes on waiting" "$last"
    fi

    expect "the user removes the driver" "dnf remove -y $akmod $driver; refute rpm -q $driver"
    # DNF does not install an older kernel again: only what its installation runs.
    inside "kernel-install add '$first.x86_64' '/lib/modules/$first.x86_64/vmlinuz'" || fail "$first cannot come again"
    expect_default "without the driver, Fedora decides again" "$first"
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
    expect_plan cachyos "$kernel"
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
    # The other one is installed, and stays: the LTS one only comes on request.
    expect_plan warnings ""
    expect_plan "retained kernel-cachyos-lto kernel-cachyos-gcc $kernel $cachyos" ""
    choices=(--add "$kernel")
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
# The driver of the series 580 builds for no recent kernel: an older one of Fedora comes from
# its archive and is kept, first on a computer without any driver. On Fedora 44, the first
# branch that is tried fails too.
case_kept_kernel_580xx() {
    local driver=nvidia-driver-580xx kernel=kernel-cachyos-lts branch=1 first last old newer kept commands
    [[ $version != 44 ]] || branch=2
    start_with_kernel "$OLD_CARD"
    kept="$(archived_kernel $branch)"
    choices=(--add "$driver")
    apply_needs $driver
    commands="$(terra_commands -580xx)"
    break_headers "$kept"
    everything > "$work/everything"
    as_pixodrome "$driver" "$commands" || fail "the commands of $driver failed"
    expect_kept "$kept"
    expect "the archive is there, but closed" "dnf repo list --all | grep -E '^updates-archive .* disabled *$'"
    expect "nothing changes for the other packages" "dnf check; dnf upgrade --assumeno 2>&1 | tee /tmp/upgrade
        refute grep updates-archive /tmp/upgrade"
    expect_plan "state $driver" "done"

    # The rest of this case has no Secure Boot: this is what it would answer.
    show_firmware 1
    expect_signature "the kernel of the archive has the signature of Fedora" 0 kernel "$kept.x86_64"
    expect_signature "which can be known before it comes" 0 fedora
    show_firmware 0

    restart_with "$kept.x86_64"
    expect_plan "state $driver" "done"
    expect_plan warnings kernel-kept
    inside "dnf reinstall -y kernel-core-$last" || fail "$last cannot be installed again"
    expect_default "after an update of the newest kernel" "$kept"
    # akmods alone, as after an update by DNF: only its own log tells it.
    inside "rm /var/lib/pixodrome/driver-not-built /var/cache/akmods/nvidia-580xx/*-for-$last.x86_64.failed.log"
    expect_plan warnings ""
    inside "/usr/sbin/akmods --kernels '$last.x86_64' || true"
    expect_plan warnings kernel-kept
    inside "rm /var/cache/akmods/nvidia-580xx/*-for-$last.x86_64.failed.log"
    mend_headers
    inside "/usr/sbin/akmods --from-kernel-posttrans --kernels '$last.x86_64'" || fail "akmods failed for $last"
    expect_default "once the driver can be built for the newest kernel" "$last"
    expect_plan warnings ""
}

# The driver of the series 580 on a computer with 6 GB of memory, whose /tmp is just too small: what
# signs the module would cut it short, and akmods would say that all went well. Then such a module,
# really cut short by a full disk, that is refused and built again. Last, akmods alone does it for a new
# kernel, while the former one starts: the plan says why, and gives its place back to the new one.
# shellcheck disable=SC2016
case_small_tmp_580xx() {
    local driver=nvidia-driver-580xx kernel=kernel-cachyos-lts first last old newer commands size
    # With what it takes to put a directory in place of /tmp.
    start_with_kernel "$OLD_CARD" --tmpfs /tmp:rw,mode=1777,size=2850m --cap-add=SYS_ADMIN
    choices=(--add "$driver")
    apply_needs $driver
    commands="$(terra_commands -580xx)"
    as_pixodrome "$driver" "$commands" || fail "the commands of $driver failed"
    expect_whole_modules "with a small /tmp"
    expect_plan "state $driver" "done"
    expect "nothing of the build stays" '[[ -z $(find /tmp /var/tmp -maxdepth 1 -name "akmods*") ]]'

    # While the largest module is signed, everything but 40 MiB is taken. Then the build looks for
    # the signature of one of the five modules, at random: never of this one here.
    inside 'mount -o remount,size=4g /tmp
        cd "/usr/src/kernels/$(uname -r)/scripts"; mv sign-file sign-file.real
        cat > sign-file <<"END"
#!/usr/bin/bash
if [[ ${*: -1} != */nvidia.ko ]]; then exec "$0.real" "$@"; fi
fallocate -l $(($(df --output=avail -B1 /tmp | tail -n 1) - 40 * 1024 * 1024)) /tmp/akmods-filler
"$0.real" "$@"; code=$?
rm /tmp/akmods-filler
exit $code
END
        chmod +x sign-file
        grep "sort -R" /usr/lib/rpm/brp-kmodsign; sed -i "s,sort -R,grep -v /nvidia.ko," /usr/lib/rpm/brp-kmodsign' || fail "nothing can fill /tmp"
    inside "/usr/libexec/pixodrome/pixodrome-module-build fetch installed" || fail "no source"
    expect "a module cut short before its installation is refused" "code=0
        /usr/libexec/pixodrome/pixodrome-module-build build $last.x86_64 > /root/build || code=\$?
        cat /root/build; [[ \$code == 28 ]]; grep 'is cut short' /root/build
        refute ls /var/lib/pixodrome/module/kmod-*.rpm; /usr/libexec/pixodrome/pixodrome-module-build copied"
    expect_whole_modules "it changes nothing"
    expect "akmods installs it, and says that all went well" \
        "akmods --force --rebuild --kernels $last.x86_64; ls /var/cache/akmods/nvidia-580xx/; refute ls /var/cache/akmods/nvidia-580xx/*.failed.log
        xz -dc /lib/modules/$last.x86_64/extra/nvidia-580xx/nvidia.ko.xz > /root/nvidia.ko; readelf -SW /root/nvidia.ko 2>&1 | grep 'past end of file'"
    expect "akmods does not build it again" "akmods --kernels $last.x86_64; refute /usr/libexec/pixodrome/pixodrome-driver-module check $last.x86_64"
    expect_plan "state $driver" to-do
    expect_plan warnings driver-module-missing
    # What signs the module says nothing when it lacks space, and nothing else did: no cause is named.
    expect_unfinished "$last.x86_64 - cut-short - $((4096 << 20)) $((3000 << 20)) -"
    : > "$work/log"
    if as_pixodrome "$driver" "$commands"; then fail "a module cut short once more is a success"; fi
    grep -q "is cut short, probably as the disk was full" "$work/log" || fail "the reason is not said"
    ok "nor is it accepted once more"
    inside 'cd "/usr/src/kernels/$(uname -r)/scripts"; mv sign-file.real sign-file'
    as_pixodrome "$driver" "$commands" || fail "the commands of $driver do not repair the module"
    expect_whole_modules "the next try builds it again"
    expect_plan "state $driver" "done"

    install_kernel "kernel-core-$first kernel-modules-$first kernel-devel-matched-$first"
    show_running_kernel "$first.x86_64"
    inside "akmods --kernels $first.x86_64" || fail "akmods failed for $first"
    expect_module "$first"
    inside "rpm -e kmod-nvidia-580xx-$last.x86_64; rm /var/cache/akmods/nvidia-580xx/*-for-$last.x86_64.*
        dnf reinstall -y kernel-core-$last" || fail "$last cannot be installed again"
    expect_default "the last kernel waits for its module" "$first"
    expect_plan "state $driver" "done"
    # By how much it is too small decides whether akmods fails, or calls it a success.
    for size in 1500 2850; do
        inside "mount -o remount,size=${size}m /tmp; akmods --from-kernel-posttrans --kernels $last.x86_64 || true"
        expect_unfinished "$last.x86_64 $first.x86_64 (cut-short|not-built) /tmp $((size << 20)) $((3000 << 20)) -"
        expect_plan "state $driver" to-do
        expect_plan warnings driver-unfinished
        expect_default "with a /tmp of $size MiB, akmods could not build it" "$first"
    done
    as_pixodrome "$driver" "$commands" || fail "the commands of $driver do not finish the module"
    expect_module "$last"
    expect_default "Pixodrome builds it on the disk" "$last"
    expect_unfinished ""
    expect_plan "state $driver" "done"
    expect_plan warnings ""
}
# What tells that akmods alone left a module unfinished, and why.
expect_unfinished() {
    local found
    # As in the session: without root, the log of akmods must be readable.
    found="$(podman exec --user nobody "$container" /usr/libexec/pixodrome/pixodrome-unfinished-driver)" || fail "no answer"
    [[ $found =~ ^$1$ ]] || fail "unfinished: expected $1, got $found"
    ok "unfinished: ${found:-nothing}"
}
# As another tool reads the modules.
# shellcheck disable=SC2016
expect_whole_modules() {
    expect "$1: the modules are whole" 'count=0
        for module in /lib/modules/"$(uname -r)"/extra/nvidia-580xx/*.ko.xz; do
            xz -dc "$module" > /root/module.ko; readelf -SW /root/module.ko > /root/sections 2>&1
            refute grep -i "error\|warning" /root/sections; grep -c "\.symtab" /root/sections; modinfo "$module" > /dev/null; ((++count))
        done; ((count == 5))'
    expect_module "$last"
}

# The same when it replaces a driver that works: nothing changes as long as no kernel suits, or
# without an answer of the archive. Then the kernel comes with the driver. The user has opened
# the archive: it stays open.
case_no_kernel_580xx() {
    local driver=nvidia-driver-580xx kernel=kernel-cachyos-lts first last old newer kept commands
    start_with_kernel "$CURRENT_CARD"
    kept="$(archived_kernel 1)"
    choices=(--add nvidia-driver)
    apply_needs nvidia-driver
    commands="$(terra_commands "")"
    as_pixodrome nvidia-driver "$commands" || fail "the commands of nvidia-driver failed"
    expect_module "$last"

    show_card "$OLD_CARD"
    choices=(--add "$driver")
    commands="$(terra_commands -580xx)"
    break_headers none
    fails_without_change "nor for the older ones tried from its archive"
    ok "$driver builds for no kernel: the old driver and its kernel stay"
    inside 'printf "#!/usr/bin/bash\nif [[ \${*: -1} == */tmp ]]; then exec /usr/bin/df \"\$@\"; fi; echo Avail; echo 20971520\n" > /usr/local/bin/df; chmod +x /usr/local/bin/df' || fail "no full /boot"
    fails_without_change "/boot has 20 MiB left, and one more kernel takes about"
    ok "no room in /boot: the old driver and its kernel stay, and nothing is downloaded"
    inside "rm /usr/local/bin/df"
    # Its name in /etc/hosts is not enough on Fedora 45.
    inside "dnf config-manager setopt updates-archive.baseurl=http://127.0.0.1:9/" || fail "the archive still answers"
    fails_without_change "the archive of the older kernels of Fedora does not answer. Try again later"
    ok "the archive does not answer: the old driver and its kernel stay"
    inside "dnf config-manager unsetopt updates-archive.baseurl; dnf config-manager setopt updates-archive.enabled=1" ||
        fail "the archive cannot be opened"
    break_headers "$kept"
    as_pixodrome "$driver" "$commands" || fail "the commands of $driver failed"
    expect_kept "$kept"
    expect "the archive is still open, as the user has set it" "dnf repo list --all | grep -E '^updates-archive .* enabled *$'"
    python3 -I - "$work/history" "$kept" <<'END' || fail "the kernel did not come with the driver"
import json, sys
wanted = {"kernel-core-0:" + sys.argv[2] + ".x86_64", "kmod-nvidia-580xx-", "nvidia-driver-580xx-3:"}
came = [[p["nevra"] for p in done["packages"] if p["action"] == "Install"] for done in json.load(open(sys.argv[1]))]
sys.exit(not any(all(any(n.startswith(w) for n in names) for w in wanted) for names in came))
END
    ok "one transaction brings the kernel, the driver and its module"
    expect_plan "state $driver" "done"
}

# The newest kernel of Fedora, in use, without any driver. DNF knows the archive only here.
start_with_kernel() {
    start "$@"
    install_pixodrome
    show_firmware 0
    prepare_default_kernel
    install_kernel "kernel-core-$last kernel-modules-$last kernel-devel-matched-$last"
    show_running_kernel "$last.x86_64"
}
# The last version of the branch that is this many before that of the newest kernel.
archived_kernel() {
    podman exec "$container" dnf -q repoquery --repo=trial --qf '%{version}-%{release}\n' kernel-core \
        "--repofrompath=trial,https://fedoraproject-updates-archive.fedoraproject.org/fedora/$version/x86_64/" 2>> "$work/log" |
        cat - <(echo "$last") | sort -V |
        awk -F. -v before="$1" '{ if ($1 "." $2 != branch) count++; branch = $1 "." $2; newest[count] = $0 } END { print newest[count - before] }' |
        grep . || fail "the archive cannot be read"
}
# The commands of $driver fail for this reason, and leave everything as it was.
fails_without_change() {
    local reason
    everything > "$work/everything"
    : > "$work/log"
    if as_pixodrome "$driver" "$commands"; then fail "the commands of $driver succeeded"; fi
    for reason in "$1" "the new NVIDIA driver could not be built: the old one stays"; do
        grep -qF -- "$reason" "$work/log" || fail "the commands of $driver failed for another reason than: $reason"
    done
    everything_stays "$driver"
    expect_module "$last"
    expect_default "the driver could not come" "$last"
    expect "no headers are left" "[[ \$(ls /usr/src/kernels) == '$last.x86_64' ]]; dnf repo list --all | grep -E '^updates-archive .* disabled *$'"
}
expect_kept() {
    expect_module "$1"
    expect_default "it is kept" "$1"
    expect "it is noted" "[[ \$(cat /var/lib/pixodrome/waiting-kernel) == '$last.x86_64 $1.x86_64' ]]
        grep '^$last.x86_64 580' /var/lib/pixodrome/driver-not-built"
    # Before the restart, which nothing notes here.
    expect_plan warnings "driver-module-missing kernel-kept"
    # shellcheck disable=SC2016
    expect "only this kernel comes from the archive, signed by Fedora" 'dnf repoquery --installed --qf "%{from_repo} %{name} %{version}-%{release}\n" |
            grep "^updates-archive " | tee /tmp/archived
        [[ $(sort /tmp/archived | cut -d " " -f 2 | xargs) == "kernel kernel-core kernel-devel kernel-modules kernel-modules-core" ]]
        [[ $(cut -d " " -f 3 /tmp/archived | sort -u) == "$1" ]]
        rpm -q --qf "%{name} %{rsaheader:pgpsig}%{openpgp:pgpsig}\n" "kernel-core-$1" | tee /tmp/signature; grep "Key" /tmp/signature' "$1"
    expect "no other headers are left" "[[ \$(ls /usr/src/kernels | xargs) == '$(printf '%s.x86_64\n' "$1" "$last" | sort | xargs)' ]]"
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
    local cachyos=kernel-cachyos-default fedora=kernel-fedora-default signing=kernel-cachyos-local-signing
    local kernel first last old newer
    local keeper=/etc/kernel/install.d/98-pixodrome-fedora-default.install
    local actions=/etc/dnf/libdnf5-plugins/actions.d/cachy-default.actions
    start "$AMD"
    install_pixodrome
    show_firmware 0
    add_cachyos_kernel
    prepare_default_kernel
    install_kernel "kernel-core-$first"
    install_kernel "$kernel-core-$old $kernel-$old"
    # Installed, it needs no choice.
    choices=()
    expect_plan "retained $cachyos $fedora" "$cachyos"
    apply $cachyos
    expect_default "with Secure Boot off" "$old"

    # In Setup Mode, this kernel still starts, but not once the factory keys are back: the plan is
    # the one of a computer with Secure Boot on, and only then names these keys.
    show_firmware 0 1
    show_running_kernel "$old.x86_64"
    expect_plan warnings not-ready-for-secure-boot
    expect_plan "retained $cachyos $fedora" "$fedora"
    apply $fedora
    expect_default "in Setup Mode" "$first"
    # Nothing has started on this kernel yet.
    expect_plan warnings not-ready-for-secure-boot
    show_running_kernel "$first.x86_64"
    expect_plan warnings turn-secure-boot-back-on
    show_firmware 1
    expect_signature "with the factory keys, the default kernel starts" 0 kernel "$first.x86_64"
    expect_signature "and this one would not" 1 kernel "$old.x86_64"
    show_firmware 0
    apply $cachyos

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

    # The user confirmed the local key on the MOK screen.
    prepare "dnf install -y akmods; /usr/libexec/pixodrome/pixodrome-akmods-key; /usr/libexec/pixodrome/pixodrome-local-key publish"
    enrol_local_key
    expect_plan "state $signing" to-do
    apply $signing
    apply $cachyos
    # akmods brings the last CachyOS kernel with its headers.
    expect_default "once signed" "$newer"
    expect_plan warnings protected-games-on-request
    expect_plan "state $signing" "done"
    expect_plan "state $cachyos" "done"
    inside "dnf reinstall -y '$kernel-core-$newer'" || fail "$newer cannot be installed again"
    expect_default "after an update of the signed CachyOS" "$newer"
    expect_locally_signed "the update" "$newer"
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

    # The real module, with the real key of akmods: requested, enrolled, then missed on the
    # MOK screen.
    last="$(podman exec "$container" grubby --default-kernel)" last="${last##*/vmlinuz-}"
    restart_with "$last"
    expect_signature "its key waits for the MOK screen" 10 module
    # This key would sign the CachyOS kernel too, which could then be the default one again.
    expect_plan warnings "refused-kernels local-key-first"
    inside 'cp /etc/pki/akmods/certs/public_key.der /root/enrolled/akmods.der; rm /root/requests; show-keys' ||
        fail "the key cannot be enrolled"
    expect_signature "its key is enrolled" 0 module
    expect_signature "CachyOS has no signature" 1 kernel "$newer.x86_64"
    inside 'rm /root/enrolled/akmods.der; show-keys' || fail "the key cannot be forgotten"
    expect_signature "its key was not confirmed" 1 module
    choices=()
    # Without its key, the plan does not retain the driver.
    expect_plan warnings "refused-kernels nvidia-key-missing"
    expect "a refused driver does not put CachyOS back" "/etc/kernel/install.d/pixodrome-default-kernel fedora add
        /etc/kernel/install.d/pixodrome-default-kernel driver add"
    expect_default "with nouveau" "${last%.x86_64}"
}

# The CachyOS kernel with an NVIDIA card and Secure Boot: "Performance" comes with the request of
# the local key, the kernel once it is enrolled. Then the same key, but only in the firmware. The
# real packages, module, key and signatures, but no start.
case_cachyos_nvidia() { cachyos_with_nvidia "0x10de 0x2b85" "" kernel-cachyos-gcc; }
case_cachyos_nvidia_580xx() { cachyos_with_nvidia "0x10de 0x1b81" -580xx kernel-cachyos-lts; }
# shellcheck disable=SC2016
cachyos_with_nvidia() {
    local driver="nvidia-driver$2" wanted="$3" default=kernel-cachyos-default key=secure-boot-mok
    local kernel=kernel-cachyos first last old newer commands
    local database=/sys/firmware/efi/efivars/db-d719b2cb-3d3a-4596-a3bc-dad00e67656f
    [[ -z $2 ]] || kernel="kernel-cachyos-lts"
    start "$1"
    install_pixodrome
    show_firmware 1
    prepare_default_kernel
    install_kernel "kernel-core-$last kernel-modules-$last kernel-devel-matched-$last"
    show_running_kernel "$last.x86_64"
    expect_plan cachyos "$wanted"
    choices=(--add "$wanted")
    expect_plan "retained $key $driver $wanted $default" "$key $driver"
    expect_plan warnings "local-key-first older-kernel-possible"
    # Those of one plan: once the key is requested, the next one is another.
    commands="$(terra_commands "$2" --add $key)"
    apply_needs "$driver"
    as_pixodrome "$driver" "$commands" || fail "the commands of $driver failed"
    expect_module "$last"
    expect "no CachyOS kernel is" "refute compgen -G '/lib/modules/*cachy*'"
    expect_default "the MOK screen may be missed" "$last"
    expect_signature "its key waits for the MOK screen" 10 module
    expect_signature "a CachyOS kernel would wait for it too" 10 built "$newer.x86_64"

    inside "rm /root/requests" || fail "the request cannot be answered"
    enrol_local_key
    choices=(--add "$wanted")
    expect_plan "retained $key $driver $wanted $default" "$key $driver $wanted $default"
    apply "$wanted"
    expect_locally_signed "the kernel, as it comes," "$newer"
    apply $default
    expect_module "$newer"
    expect_default "with its driver" "$newer"
    expect_signature "Secure Boot accepts the kernel" 0 kernel "$newer.x86_64"
    expect_signature "the kernel accepts the driver" 0 module "$newer.x86_64"
    restart_with "$newer.x86_64"
    for choice in "$wanted" ""; do
        choices=(${choice:+--add "$choice"})
        for id in "$driver" "$wanted" $default; do expect_plan "state $id" "done"; done
        # Not to a user who asks for this kernel.
        if [[ $choice ]]; then expect_plan warnings ""; else expect_plan warnings protected-games-on-request; fi
    done

    # This kernel does not take the keys of the firmware for a module, that of Fedora does.
    inside "rm /root/enrolled/akmods.der; show-keys
        { printf '\\7\\0\\0\\0'; cat /etc/pki/akmods/certs/public_key.der; } > $database" || fail "the firmware cannot have the key"
    expect_signature "a key of the firmware: the kernel starts" 0 kernel "$newer.x86_64"
    expect_signature "but refuses the driver" 1 module "$newer.x86_64"
    expect_signature "the kernel of Fedora takes it" 0 module "$last.x86_64"
    expect_signature "so one kernel can use it" 0 driver
    expect "the driver goes to the kernel of Fedora" "[[ \$(/usr/libexec/pixodrome/pixodrome-driver-kernel) == $last.x86_64 ]]"
    expect_default "with this key" "$last"
}
# What the script answers, with real signatures.
expect_signature() {
    expect "signatures: $1" "code=0; /usr/libexec/pixodrome/pixodrome-signatures ${*:3} || code=\$?; [[ \$code == $2 ]]"
}

# Secure Boot was turned on, and Pixodrome is not used again: DNF alone installs the next
# kernels. Real kernels with their real signatures, and the real grubby.
# shellcheck disable=SC2016
case_signed_default() {
    local cachyos=kernel-cachyos-default kernel first last old newer hooks=/etc/kernel/install.d
    local database=/sys/firmware/efi/efivars/db-d719b2cb-3d3a-4596-a3bc-dad00e67656f
    start "$AMD"
    install_pixodrome
    show_firmware 0
    add_cachyos_kernel
    prepare_default_kernel
    prepare "dnf install -y openssl sbsigntools"
    install_kernel "kernel-core-$first"
    install_kernel "$kernel-core-$old"
    apply $cachyos
    expect_default "with Secure Boot off" "$old"

    # The Setup Mode counts as Secure Boot turned on.
    show_firmware 0 1
    inside "$hooks/pixodrome-default-kernel cachyos add" || fail "the hook fails"
    expect_default "in Setup Mode, a kernel without a signature gives its place back to Fedora" "$first"
    show_firmware 0
    inside "$hooks/pixodrome-default-kernel cachyos add" || fail "the hook fails"
    expect_default "with Secure Boot off again" "$old"

    show_firmware 1
    install_kernel "$kernel-core-$newer"
    expect_default "a kernel without a signature gives its place back to Fedora" "$first"
    expect "and the reason is told" "$hooks/pixodrome-default-kernel cachyos add 2>&1 | grep 'Secure Boot refuses the kernel $newer.x86_64'"
    install_kernel "kernel-core-$last"
    expect_default "then to the last one of Fedora" "$last"

    expect "a personal key of the firmware signs one of them" "own=/root/own
        openssl req -new -x509 -newkey rsa:2048 -nodes -subj /CN=personal -keyout \$own.key -out \$own.pem
        sbsign --key \$own.key --cert \$own.pem --output /boot/vmlinuz-$old.x86_64 /boot/vmlinuz-$old.x86_64
        { printf '\\7\\0\\0\\0'; openssl x509 -in \$own.pem -outform DER; } > $database
        $hooks/pixodrome-default-kernel cachyos add"
    expect_default "this one starts, not the newer one" "$old"

    expect "nothing can be read any more" ": > $database"
    inside "dnf reinstall -y kernel-core-$last" || fail "$last cannot be installed again"
    expect_default "the default kernel is the one that Fedora chose" "$last"
    inside "grubby --set-default=/boot/vmlinuz-$newer.x86_64"
    expect "the reason is told" "$hooks/pixodrome-default-kernel cachyos add 2>&1 | grep 'cannot be read'"
    expect_default "nothing changes" "$newer"
    expect "on request, this is a failure" "refute $hooks/pixodrome-default-kernel cachyos refresh"
    expect_default "nothing changes either" "$newer"
}

# The key of akmods is enrolled: it signs the CachyOS kernels, even while Secure Boot is off.
# DNF alone then installs the next ones, on a /boot of its own that can really be full. Nobody
# chose CachyOS by default: one that is not signed must not become it all the same. Real kernels,
# key, signatures and grubby, but no start.
# shellcheck disable=SC2016
case_local_signing() {
    local signing=kernel-cachyos-local-signing kernel first last old newer
    local hook=/etc/kernel/install.d/96-pixodrome-sign.install fill=/etc/kernel/install.d/95-fill.install
    local list=/sys/firmware/efi/efivars/MokListRT-605dab50-e046-4300-abb6-3dd810dd8b23
    start "$AMD" --tmpfs /boot:rw,size=1500m,mode=755
    install_pixodrome
    show_firmware 0
    add_cachyos_kernel
    prepare_default_kernel
    install_kernel "kernel-core-$first"
    install_kernel "$kernel-core-$old $kernel-$old"
    prepare "dnf install -y akmods; /usr/libexec/pixodrome/pixodrome-akmods-key; /usr/libexec/pixodrome/pixodrome-local-key publish"
    expect_plan "retained $signing" ""
    enrol_local_key
    expect_plan "state $signing" to-do
    inside 'stat -c "%a %U:%G" "$1" > /root/rights' "/boot/vmlinuz-$old.x86_64"
    apply $signing
    expect_plan "state $signing" "done"
    expect_locally_signed "the kernel that was there" "$old"
    expect "its rights stay" '[[ $(stat -c "%a %U:%G" "$1") == "$(< /root/rights)" ]]' "/boot/vmlinuz-$old.x86_64"
    expect_untouched "the kernel of Fedora" "$first.x86_64"

    # From now on, DNF alone.
    show_firmware 1
    install_kernel "$kernel-core-$newer"
    expect_locally_signed "the next one, as DNF installs it" "$newer"
    expect_default "signed before the default kernel is checked" "$newer"
    install_kernel "kernel-core-$last"
    expect_untouched "the next one of Fedora" "$last.x86_64"
    expect_default "the last one installed, as without Pixodrome" "$last"
    expect "signed once only" 'before="$(sha256sum "$1")"; '$hook' refresh; [[ $(sha256sum "$1") == "$before" ]]' \
        "/boot/vmlinuz-$newer.x86_64"
    expect "the one for Easy Anti-Cheat stays as it is" 'eac=9.9.9-1-cachyos-eac; mkdir "/lib/modules/$eac"
        cp "/lib/modules/$1/vmlinuz" "/lib/modules/$eac/"; cp "/lib/modules/$1/vmlinuz" "/boot/vmlinuz-$eac"
        '$hook' add $eac; '$hook' refresh; cmp "/lib/modules/$eac/vmlinuz" "/boot/vmlinuz-$eac"
        rm -r "/lib/modules/$eac" "/boot/vmlinuz-$eac"' "$newer.x86_64"

    # A full /boot, once the kernel and its initramfs are there: 5 MB are left.
    inside 'printf "%s\n" "#!/usr/bin/bash" "[[ \$1 == add ]] || exit 0" "rm -f /boot/filler" \
        "free=\$((\$(stat -f -c \"%a * %S\" /boot)))" "fallocate -l \$((free - 5000000)) /boot/filler" > "$1"
        chmod 755 "$1"' "$fill" || fail "the plugin cannot be written"
    install_again "$newer"
    expect "/boot was full" 'test -s /boot/filler'
    expect_untouched "without room, the kernel is the whole one of its package" "$newer.x86_64"
    expect "nothing else stays in /boot" 'refute test -e /boot/.pixodrome-signing'
    expect_said "not signed with the local key: the signed file is not whole"
    expect_default "Secure Boot would refuse this one" "$old"
    expect "this is a failure on request" "refute $hook refresh"
    expect_untouched "after this failure too" "$newer.x86_64"
    inside 'rm -f /boot/filler "$1"' "$fill"

    # The computer stops while the signed file is written.
    expect "a signature is cut in the middle" 'mv /usr/bin/sbsign /usr/bin/sbsign.real
        printf "%s\n" "#!/usr/bin/bash" "head -c 1000000 /dev/urandom > /boot/.pixodrome-signing" \
            "kill -9 0" > /usr/bin/sbsign
        chmod 755 /usr/bin/sbsign
        setsid --wait '$hook' add "$1" || true
        mv /usr/bin/sbsign.real /usr/bin/sbsign
        [[ $(stat -c %s /boot/.pixodrome-signing) == 1000000 ]]' "$newer.x86_64"
    expect_untouched "after the cut" "$newer.x86_64"
    install_again "$newer"
    expect "what was left is gone" 'refute test -e /boot/.pixodrome-signing'
    expect_locally_signed "the next installation" "$newer"
    expect_default "it can start again" "$newer"

    # Each reason not to sign (in the list of shim, the key of Fedora comes before this one): the installation succeeds, and the kernel is not the default one.
    refuses_to_sign "akmods made another key" "this key is not enrolled as a MOK key" \
        'cp -a /etc/pki/akmods /root/akmods.kept; locale() { echo US; }; export -f locale; kmodgenca -a -f' \
        'rm -r /etc/pki/akmods; mv /root/akmods.kept /etc/pki/akmods'
    refuses_to_sign "its removal is requested" "the next start may remove this key" \
        "{ head -c 4 $list; tail -c +\$((\$(stat -c %s /root/fedora-ca.der) + 49)) $list; } > ${list/MokListRT/MokDel}" "rm ${list/MokListRT/MokDel}" "$last" # nor does it count for the older one
    refuses_to_sign "its secret part is missing" "its secret part cannot be read" \
        'mv /etc/pki/akmods/private /root/private.kept' 'mv /root/private.kept /etc/pki/akmods/private'
    refuses_to_sign "its secret part is damaged" "Can't load key" \
        'key="$(readlink -f /etc/pki/akmods/private/private_key.priv)"; cp -a "$key" /root/key.kept; echo damaged > "$key"' \
        'cp -a /root/key.kept "$(readlink -f /etc/pki/akmods/private/private_key.priv)"; rm /root/key.kept'
    refuses_to_sign "akmods has no key" "akmods has none of its own" \
        'mv /etc/pki/akmods/certs /root/certs.kept' 'mv /root/certs.kept /etc/pki/akmods/certs'

    # Another signature, as an older Pixodrome left it with the personal key.
    expect "a signature that is there stays" 'cd /root
        openssl req -new -x509 -newkey rsa:2048 -nodes -subj /CN=personal -keyout own.key -out own.pem
        sbsign --key own.key --cert own.pem --output "$1" "/lib/modules/$2/vmlinuz"
        '$hook' refresh; sbverify --cert own.pem "$1"; rm own.key' "/boot/vmlinuz-$newer.x86_64" "$newer.x86_64"
    expect_locally_signed "next to the other one" "$newer"

    expect "the secret part is nowhere else" 'key=/etc/pki/akmods/private/private_key.priv
        line="$(sed -n 5p $key)"; [[ ${#line} == 64 ]]; grep -qrF -- "$line" /etc/pki/akmods/private
        refute grep -rlF -- "$line" /boot /etc/kernel /run /tmp /root /usr/libexec /var/lib /var/log /var/tmp
        printf "%s" "$line" > /etc/pki/akmods/private/line'
    podman exec "$container" cat /etc/pki/akmods/private/line > "$work/line"
    if [[ ! -s $work/line ]] || grep -qF -f "$work/line" "$work/log"; then fail "the secret part is in the messages"; fi
    ok "nor in the messages"

    # A computer whose key is already enrolled, and that has never had one of these kernels.
    show_firmware 0
    inside "dnf remove -y --setopt=protect_running_kernel=False 'kernel-cachyos*-core' sbsigntools; rm $hook
        refute compgen -G '/boot/vmlinuz-*cachyos*'" || fail "the kernels cannot be removed"
    apply "$kernel"
    expect_locally_signed "a first kernel, by its own commands" "$newer"
    expect_plan "state $signing" "done"
}
install_again() { inside "dnf reinstall -y '$kernel-core-$1'" || fail "DNF fails with $1"; }
# Whole, with a signature that its key made, whatever else signed it.
# shellcheck disable=SC2016
expect_locally_signed() {
    expect "$1 is signed with the local key" 'openssl x509 -inform DER -in /etc/pki/akmods/certs/public_key.der -out /root/local.pem
        sbverify --cert /root/local.pem "$1"' "/boot/vmlinuz-$2.x86_64"
}
# shellcheck disable=SC2016
expect_untouched() { expect "$1: as in its package" 'cmp "/lib/modules/$1/vmlinuz" "/boot/vmlinuz-$1"' "$2"; }
# In the messages of the last command.
expect_said() {
    if ! tail -n 60 "$work/log" | grep -qF -- "$1"; then fail "not said: $1"; fi
    ok "it is said: $1"
}
# SITUATION REASON CHANGE UNDO [DEFAULT KERNEL]
refuses_to_sign() {
    inside "$3" || fail "$1: cannot be prepared"
    install_again "$newer"
    expect_said "$2"
    expect_untouched "$1" "$newer.x86_64"
    expect_default "$1" "${5:-$old}"
    inside "$4" || fail "$1: cannot be undone"
    install_again "$newer"
    expect_locally_signed "$1, then no more" "$newer"
    expect_default "$1, then no more" "$newer"
}
