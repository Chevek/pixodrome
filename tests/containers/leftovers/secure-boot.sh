# shellcheck shell=bash
# The cases of leftovers.sh about keys, signatures and what Easy Anti-Cheat asks for.
# To source, not to run.

# The personal key of an older Pixodrome, which nothing enrols any more: it only counts where it
# is, with its private key.
case_secure_boot_key() {
    local kernel
    start "$AMD"
    install_pixodrome
    give_personal_key
    expect "the keys were enrolled next to those of Microsoft" \
        "[[ \$(cat /root/sbctl-enrolled) == 'enroll-keys --microsoft' ]]"
    # shellcheck disable=SC2016
    expect "the key stays once sbctl is gone, and akmods signs with it" \
        'cd /etc/pki/akmods
        cmp <(openssl x509 -inform DER -in certs/public_key.der -noout -pubkey) <(openssl pkey -in private/private_key.priv -pubout)
        [[ $(stat -Lc "%a %G" private/private_key.priv) == "640 akmods" ]]'
    show_firmware 1
    add_cachyos_kernel
    expect_plan "retained secure-boot-key kernel-cachyos-signing" "secure-boot-key kernel-cachyos-signing"
    expect_plan "state secure-boot-key" "done"
    # The factory keys are about to erase it.
    show_firmware 0 1
    expect_plan "retained secure-boot-key kernel-cachyos-signing" ""
    expect_plan "leftover former-personal-key" left-in-place
    show_firmware 1

    # Every key of sbctl has the same name.
    inside "cp $firmware_keys /root/firmware-keys" || fail "the key of the firmware cannot be kept"
    enrol_another_key
    expect_plan "retained secure-boot-key secure-boot-mok" secure-boot-mok
    expect_plan "leftover former-personal-key" absent
    inside "cp /root/firmware-keys $firmware_keys" || fail "the key of the firmware cannot come back"
    expect_plan "state secure-boot-key" "done"
    inside "rm /var/lib/sbctl/keys/db/db.key" || fail "the private key cannot be removed"
    expect_plan "retained secure-boot-key secure-boot-mok" secure-boot-mok
}

firmware_keys=/sys/firmware/efi/efivars/db-d719b2cb-3d3a-4596-a3bc-dad00e67656f

# What an older Pixodrome did in Setup Mode: the commands of the catalogue, which no plan runs any
# more. The firmware is fake: the real sbctl creates the keys, but enrols none. No factory keys in
# it, hence no --firmware-builtin.
give_personal_key() {
    local commands removes
    # The repository of sbctl.
    apply terra
    show_firmware 0 1
    fake_sbctl
    commands="$(personal_key_field commands)" || fail "no commands"
    removes="$(personal_key_field removes)" || fail "no commands"
    as_pixodrome secure-boot-key "$commands" "$removes" || fail "the commands of secure-boot-key failed"
    ok "an older Pixodrome gave a personal key"
    # It would otherwise sign the kernel of Fedora too.
    expect "sbctl is gone" "refute rpm -q sbctl"
}
personal_key_field() {
    python3 -I - "$here/modifications.toml" "$1" <<'END'
import sys, tomllib
modifications = tomllib.load(open(sys.argv[1], "rb"))["modification"]
value = next(m for m in modifications if m["id"] == "secure-boot-key").get(sys.argv[2], [])
print(value if isinstance(value, str) else "\n".join(value))
END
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

# The CachyOS kernel with Secure Boot, on AMD: the key first, asked for again if the MOK screen is
# missed, then the kernel, which comes signed. The real packages and signatures, but no start.
# shellcheck disable=SC2016
case_cachyos_local_key() {
    local kernel default=kernel-cachyos-default key=secure-boot-mok signing=kernel-cachyos-local-signing
    local first last old newer try certificate=/etc/pki/akmods/certs/public_key.der
    start "$AMD"
    install_pixodrome
    show_firmware 1
    kernel="$(ask cachyos)" || fail "no plan"
    prepare_default_kernel
    install_kernel "kernel-core-$last"
    expect_plan "retained $key $kernel $default eac-boot-entry" eac-boot-entry
    choices=(--add "$kernel")
    # akmods comes with the key. The repository of the kernel is there, as once it was removed.
    for try in first second; do
        expect_plan "retained $key $kernel $default eac-boot-entry" "$key"
        expect_plan warnings local-key-first
        apply $key
        expect "the $try request is there" "grep -qx -- '--import $certificate' /root/requests"
        expect "no CachyOS kernel is" "refute compgen -G '/lib/modules/*cachy*'"
        expect_default "the MOK screen may be missed" "$last"
        inside "rm /root/requests; show-keys" || fail "the request cannot be lost"
        # Now the firmware itself has this certificate, which mokutil then refuses to enrol: only
        # the list of shim counts.
        [[ $try == second ]] || inside "mkdir /root/db; cp $certificate /root/db/first.der" || fail "db cannot be shown"
    done
    expect "this certificate is another one of the same key" "refute cmp $certificate /root/db/first.der
        for file in $certificate /root/db/first.der; do openssl x509 -inform DER -in \$file -noout -pubkey -serial | sha256sum; done | uniq | wc -l | grep -qx 1"
    enrol_local_key
    expect_plan "state $key" "done"
    expect_plan "retained $kernel $default eac-boot-entry" "$kernel $default"
    expect_plan warnings ""
    apply "$kernel"
    expect_locally_signed "the kernel, as it comes," "$newer"
    expect_signature "Secure Boot accepts it" 0 kernel "$newer.x86_64"
    expect_untouched "the kernel of Fedora" "$last.x86_64"
    apply $default
    expect_default "with its signature" "$newer"
    choices=()
    expect_plan "state $kernel" "done"
    expect_plan "state $default" "done"
    expect_plan "state $signing" "done"
    expect_plan "retained eac-boot-entry kernel-fedora-default" ""
    expect_plan warnings protected-games-on-request
    back_to_the_protected_games
}

# From there, back to the entry for Easy Anti-Cheat: the kernel of Fedora by default, then the
# local key goes, and it alone. The CachyOS kernel stays, and is refused.
# shellcheck disable=SC2016
back_to_the_protected_games() {
    local removal=akmods-key-removal fedora=kernel-fedora-default former=/var/lib/pixodrome/former-local-key.der commands
    choices=(--add "$removal")
    expect_plan "retained $fedora $removal" "$fedora $removal"
    expect_plan warnings "refused-kernels eac-entry-later"
    commands="$(ask commands $removal)" || fail "no plan"
    if as_pixodrome $removal "$commands"; then fail "the key goes while the CachyOS kernel is the default one"; fi
    expect "nothing is asked for" "[[ ! -s /root/requests ]]"

    # akmods makes another key, and another program had its own enrolled.
    expect "akmods has another key" 'cp /etc/pki/akmods/certs/public_key.der /root/former.der
        locale() { echo US; }; export -f locale; kmodgenca -a -f; refute cmp /etc/pki/akmods/certs/public_key.der /root/former.der
        /usr/libexec/pixodrome/pixodrome-local-key publish; cmp /root/former.der '$former
    expect "another program too" 'openssl req -new -x509 -newkey rsa:2048 -nodes -subj /CN=other -keyout /dev/null \
        -outform DER -out /root/enrolled/other.der; show-keys'
    expect_plan warnings "refused-kernels other-unknown-key"
    apply $removal
    expect_default "before the key goes" "$last"
    expect "only the former local key goes" "[[ \$(< /root/requests) == '--delete $former' ]]"
    inside "rm /root/enrolled/other.der; show-keys" || fail "the other key stays"

    choices=()
    expect_plan "retained secure-boot-mok $signing $default eac-boot-entry" ""
    expect_plan warnings "refused-kernels eac-entry-later"
    expect "the MOK screen is missed" "rm /root/requests; show-keys"
    expect_default "it starts all the same" "$last"
    choices=(--add "$removal")
    apply $removal
    expect "the request is made again" "[[ \$(< /root/requests) == '--delete $former' ]]"

    expect "it is confirmed" "rm /root/requests /root/enrolled/akmods.der; show-keys"
    choices=()
    expect_plan "retained secure-boot-mok $signing $default eac-boot-entry" eac-boot-entry
    expect_plan warnings refused-kernels
    expect_signature "Secure Boot refuses the CachyOS kernel" 1 kernel "$newer.x86_64"
    apply eac-boot-entry
    expect "the entry has the kernel of Fedora" "grep -x 'version $last.x86_64' /boot/loader/entries/*-pixodrome-eac.conf"
}

# A computer that an older Pixodrome gave a personal key, on AMD: the way to the local key, as the
# plan says it. The CachyOS kernel and the modules that the personal key signed lose nothing before
# they have the other signature. The real packages, keys and signatures, but no start.
# shellcheck disable=SC2016
case_former_personal_key() {
    local kernel default=kernel-cachyos-default key=secure-boot-mok signing=kernel-cachyos-local-signing
    local first last old newer try certificate=/etc/pki/akmods/certs/public_key.der
    local personal=/etc/pki/akmods/certs/pixodrome-db.der leftover=former-personal-key
    start "$AMD"
    install_pixodrome
    show_firmware 1
    kernel="$(ask cachyos)" || fail "no plan"
    prepare_default_kernel
    install_kernel "kernel-core-$last kernel-devel-matched-$last"
    give_personal_key
    show_firmware 1
    choices=(--add "$kernel")
    apply "$kernel"
    apply kernel-cachyos-signing
    apply $default
    expect_default "signed with the personal key" "$newer"
    # The one of Terra does not bring help2man, without which it cannot be built (29/12/2026).
    prepare "$(rpmfusion free); dnf install -y --disablerepo=terra akmod-v4l2loopback; akmods --force --kernels '$last.x86_64'"
    expect_module_key "akmods builds a module" "$personal"
    choices=()
    show_firmware 0
    expect_plan "leftover $leftover" left-in-place
    expect_plan former-key "turn-secure-boot-on $kernel"

    # The firmware of the next start shows its key to mokutil too.
    show_firmware 1
    inside "mkdir -p /root/db; cp $personal /root/db/personal.der" || fail "db cannot be shown"
    expect_plan "leftover $leftover" left-in-place
    expect_plan former-key "ask-for-local-key $kernel"
    expect_plan "retained $kernel $default" "$kernel $default"
    expect_plan "state $default" "done"
    keep_what_is_signed
    for try in first second; do
        choices=(--add "$key")
        expect_plan "to-run $key" "$key"
        expect_plan former-key "confirm-local-key $kernel"
        apply $key
        expect "the $try request is for a key of its own" "grep -qx -- '--import $certificate' /root/requests
            [[ \$(readlink $certificate) != pixodrome-db.der ]]
            refute cmp <(openssl x509 -inform DER -in $certificate -noout -pubkey) <(openssl x509 -inform DER -in $personal -noout -pubkey)"
        expect "everyone can read its certificate" "cmp $certificate /var/lib/pixodrome/local-key.der"
        [[ $try == first ]] || expect "the second request is for the same key" "cmp $certificate /root/first.der"
        inside "cp $certificate /root/first.der" || fail "no certificate"
        expect "nothing that the personal key signed has changed, nor this key" "sha256sum --check /root/signed"
        expect_signature "Secure Boot accepts the kernel" 0 kernel "$newer.x86_64"
        expect_default "nothing is confirmed yet" "$newer"
        # An update comes before the MOK screen.
        inside "dnf reinstall -y $kernel-core-$newer" || fail "$newer cannot be installed again"
        expect_personally_signed "the kernel of an update" "$newer"
        expect_default "after this update" "$newer"
        keep_what_is_signed
        # This screen is missed.
        inside "rm /root/requests; show-keys" || fail "the request cannot be lost"
        choices=()
        expect_plan former-key "ask-for-local-key $kernel"
    done

    enrol_local_key
    expect_plan "state $signing" to-do
    expect_plan former-key "sign-kernels $kernel"
    apply $signing
    expect_locally_signed "the kernel that was there" "$newer"
    expect_personally_signed "both signatures stay: it" "$newer"
    expect_default "with both" "$newer"
    expect_plan former-key restore-factory-keys
    expect_module_key "the module is still the one of before" "$personal"
    expect "the command of the plan builds it again" "$(ask former-modules)"
    expect_module_key "the local key signs the module" "$certificate"

    # The factory keys come back.
    inside "rm /sys/firmware/efi/efivars/db-* /root/db/personal.der" || fail "db cannot be restored"
    expect_signature "Secure Boot still accepts the kernel" 0 kernel "$newer.x86_64"
    expect_plan "leftover $leftover" absent
    expect_plan former-key ""
    expect_plan "state $signing" "done"
    expect_plan "state $default" "done"
    inside "dnf reinstall -y $kernel-core-$newer" || fail "$newer cannot be installed again"
    expect_locally_signed "the kernel of the next update" "$newer"
    expect_default "without the personal key" "$newer"
}

# The driver "Performance", built and signed by akmods with the personal key: only the command that
# the plan gives builds it again, and not before the local key is enrolled. Except for the CachyOS
# kernel that is to start by default, which refuses it.
# shellcheck disable=SC2016
case_former_personal_key_driver() {
    local driver=nvidia-driver key=secure-boot-mok default=kernel-cachyos-default signing=kernel-cachyos-local-signing
    local kernel=kernel-cachyos first last old newer module certificate=/etc/pki/akmods/certs/public_key.der
    local script=/usr/libexec/pixodrome/pixodrome-driver-key personal=/etc/pki/akmods/certs/pixodrome-db.der
    start "0x10de 0x2b85"
    install_pixodrome
    podman cp "$here/system/pixodrome-driver-key" "$container:$script"
    prepare_default_kernel
    install_kernel "kernel-core-$last kernel-modules-$last kernel-devel-matched-$last"
    show_running_kernel "$last.x86_64"
    show_firmware 1
    give_personal_key
    show_firmware 1
    choices=(--add "$driver")
    apply "$driver"
    # With Secure Boot off, a CachyOS kernel came next to it.
    install_kernel "$kernel-$newer $kernel-core-$newer $kernel-devel-matched-$newer"
    inside "akmods --kernels '$newer.x86_64'; grubby --set-default '/boot/vmlinuz-$last.x86_64'" || fail "no module for $newer"
    for module in "$last" "$newer"; do expect_driver_key "akmods builds the driver of $module" "$personal" "$module"; done
    show_firmware 1
    inside "mkdir -p /root/db; cp $personal /root/db/personal.der" || fail "db cannot be shown"
    expect_signature "Secure Boot accepts it" 0 module "$last.x86_64"
    choices=()
    expect_plan former-key "ask-for-local-key kernel-cachyos-gcc $driver"
    choices=(--add "$key")
    apply "$key"
    expect "it is not built again before the MOK screen" "refute $script rebuild-local"
    expect_driver_key "the driver is still the one of before" "$personal" "$last"
    expect_signature "Secure Boot still accepts it" 0 module "$last.x86_64"

    enrol_local_key
    choices=(--add kernel-cachyos-gcc)
    expect_plan former-key "sign-kernels kernel-cachyos-gcc $driver"
    apply "$signing"
    expect_locally_signed "the kernel of CachyOS" "$newer"
    expect_signature "it refuses the driver of the personal key" 1 module "$newer.x86_64"
    apply "$default"
    expect_driver_key "its driver is built again" "$certificate" "$newer"
    expect_signature "which it accepts" 0 module "$newer.x86_64"
    expect_default "with its driver" "$newer"
    expect_driver_key "that of Fedora is still the one of before" "$personal" "$last"
    choices=()
    expect_plan former-key "rebuild-driver $driver"
    expect "the command of the plan builds it again" "$(ask former-driver)"
    expect_driver_key "the local key signs it" "$certificate" "$last"
    expect_plan former-key restore-factory-keys
    inside "rm /sys/firmware/efi/efivars/db-* /root/db/personal.der" || fail "db cannot be restored"
    expect_signature "Secure Boot accepts it without the personal key" 0 module "$last.x86_64"
    expect_plan "leftover former-personal-key" absent
    expect_plan "state $driver" "done"
}

# The CachyOS kernels, the module of akmods, and both halves of the personal key.
# shellcheck disable=SC2016
keep_what_is_signed() {
    inside 'sha256sum /boot/vmlinuz-*cachy* $(find /lib/modules -name "v4l2loopback.ko*") /var/lib/sbctl/keys/db/db.* \
        /etc/pki/akmods/{certs,private}/pixodrome-db.* > /root/signed' || fail "no signed file"
}
# shellcheck disable=SC2016
expect_personally_signed() {
    expect "$1 is signed with the personal key" 'sbverify --cert /var/lib/sbctl/keys/db/db.pem "$1"' "/boot/vmlinuz-$2.x86_64"
}
# WHAT CERTIFICATE. Of $last, the only kernel of Fedora.
# shellcheck disable=SC2016
expect_module_key() {
    expect "$1, signed by $2" 'module="$(find "/lib/modules/$2" -name "v4l2loopback.ko*")"
        serial="$(openssl x509 -inform DER -in "$1" -noout -serial | cut -d= -f2)"
        [[ -n $serial && $(modinfo -F sig_key "$module" | tr -d :) == "$serial" ]]' "$2" "$last.x86_64"
}
# WHAT CERTIFICATE KERNEL
# shellcheck disable=SC2016
expect_driver_key() {
    expect "$1, signed by $2" 'serial="$(openssl x509 -inform DER -in "$1" -noout -serial | cut -d= -f2)"
        [[ -n $serial && $(modinfo -k "$2" -F sig_key nvidia | tr -d :) == "$serial" ]]' "$2" "$3.x86_64"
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
    # The new one, if akmods made another key since.
    expect "everyone can read its certificate, and nothing secret" "cmp $key /var/lib/pixodrome/local-key.der
        [[ \$(stat -c %a /var/lib/pixodrome /var/lib/pixodrome/local-key.der | xargs) == '755 644' ]]
        refute grep -rq PRIVATE /var/lib/pixodrome"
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
    expect "DNF removes a kernel all the same" "dnf remove -y kernel-core-$first; refute rpm -q kernel-core-$first"
    expect_eac_prevented "after the removal"
    install_kernel "kernel-core-$first"
    expect_eac_prevented "after the installation of a kernel"
    expect_plan "state $entry" to-do
    expect_plan "blocked" "$entry amd_iommu=off"
    apply_in_vain $entry
    tail -n 5 "$work/log" | grep -q "^pixodrome: amd_iommu=off prevents .*--remove-args=amd_iommu=off$" || fail "no option is named"
    expect_eac_prevented "after the failure"
    expect "the advice removes the option" "$grubby --remove-args=amd_iommu=off; refute grep -r amd_iommu $entries /etc/kernel/cmdline"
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
        "$grubby --args=intel_iommu=off; refute grep intel_iommu=on $entries/*-pixodrome-eac.conf"
    inside "$grubby --remove-args=intel_iommu=off" || fail "grubby fails"
    expect "removing the other value does not give it back" \
        "refute grep intel_iommu $entries/*-pixodrome-eac.conf"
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
