# shellcheck shell=bash
# The cases of leftovers.sh about what the updates do to the kernel that is kept for the NVIDIA
# driver, with real kernels that come one after the other, by DNF alone or by Pixodrome.
# To source, not to run.

# DNF alone: two new kernels before the restart that starts the one that is kept, then two
# others. Nothing locks it. Then the driver can be built for the last one, and Pixodrome tries it.
case_kept_kernel_dnf_580xx() {
    local driver=nvidia-driver-580xx steps kept commands
    start_with_kept_kernel
    dnf_brings "${steps[2]}"
    expect_kernels "before the restart, DNF removes none" "$kept" "${steps[@]:0:3}"
    dnf_brings "${steps[3]}"
    expect_kernels "nor with a second one" "$kept" "${steps[@]:0:4}"

    restart_on "$kept.x86_64"
    dnf_brings "${steps[4]}"
    expect_kernels "after the restart, DNF removes the oldest of the others" "$kept" "${steps[@]:3:2}"
    dnf_brings "${steps[5]}"
    expect_kernels "and once more" "$kept" "${steps[@]:4:2}"
    expect "nothing is locked" "refute grep -rs kernel /etc/dnf/versionlock.toml /etc/dnf/protected.d
        refute grep -rs installonly_limit /etc/dnf/dnf.conf /etc/dnf/libdnf5.conf.d /etc/dnf/repos.override.d"

    pixodrome_updates
    expect "the last kernel was tried again" "grep -F 'could not be built for the kernel ${steps[5]}.x86_64' /root/update"
    expect_kernels "it still does not have the driver" "$kept" "${steps[@]:4:2}"
    expect_announced yes
    mend_headers
    pixodrome_updates
    expect_module "${steps[5]}"
    expect_released "${steps[5]}"

    restart_on "${steps[5]}.x86_64"
    dnf_brings "${steps[6]}"
    expect "the older kernel then leaves as any other" \
        "[[ \$(ls /lib/modules | sort -V | xargs) == '$(printf '%s.x86_64\n' "${steps[@]:4:3}" | xargs)' ]]; refute test -e '/usr/src/kernels/$kept.x86_64'"
}

# Pixodrome alone: a new kernel before the restart, then three others. The driver can only be
# built for the last one.
case_kept_kernel_updates_580xx() {
    local driver=nvidia-driver-580xx steps kept commands
    start_with_kept_kernel
    offer "${steps[2]}"
    inside "mv /run/pixodrome-next-kernel /root/" || fail "nothing tells DNF to remove no kernel"
    if blocked=1 as_pixodrome "$driver" "dnf upgrade -y 'kernel*'"; then fail "DNF is not blocked"; fi
    expect_kernels "the control refuses to remove the default kernel" "$kept" "${steps[@]:0:2}"
    inside "mv /root/pixodrome-next-kernel /run/" || fail "no more old kernels"
    pixodrome_updates
    expect_held_back "${steps[2]}"
    expect_announced yes

    restart_on "$kept.x86_64"
    offer "${steps[3]}"
    pixodrome_updates
    expect_held_back "${steps[3]}"

    # The user starts another one, and the older one goes away.
    restart_on "${steps[1]}.x86_64"
    inside "dnf remove -y kernel-core-$kept kernel-devel-$kept" || fail "$kept cannot be removed"
    expect_plan "state $driver" to-do
    as_pixodrome "$driver" "$commands" || fail "the commands of $driver failed"
    expect_kernels "it comes back from the archive" "$kept" "${steps[@]:0:2}"
    expect_plan "state $driver" "done"

    restart_on "$kept.x86_64"
    offer "${steps[4]}"
    pixodrome_updates
    expect_held_back "${steps[4]}"
    mend_headers
    offer "${steps[5]}"
    pixodrome_updates
    expect_module "${steps[5]}"
    expect_released "${steps[5]}"
    expect "the older kernel, in use, is still there" "test -e '/lib/modules/$kept.x86_64/vmlinuz'; test -e '/usr/src/kernels/$kept.x86_64'"
}

# DNF alone brings a new version of the driver and a new kernel at once, as an update installed at
# the next start: nothing is built before it. The kernel that is kept stays, and has the driver
# again. Then an ordinary computer, whose driver builds for every kernel: the last one still comes.
case_kept_kernel_new_driver_580xx() {
    local driver=nvidia-driver-580xx steps kept commands older
    start_with_kept_kernel
    restart_on "$kept.x86_64"
    podman cp "$here/tests/containers/older-driver.sh" "$container:/root/"
    inside "dnf install -y --setopt=install_weak_deps=False rpm-build; /root/older-driver.sh 580xx" || fail "no older driver"
    older="$(podman exec "$container" cat /root/older-version)"
    older_driver "$kept"
    expect_default "with the driver $older" "$kept"
    dnf_brings_driver "${steps[2]}"
    expect "no kernel has the module of the new driver" "[[ -z \$(/usr/libexec/pixodrome/pixodrome-driver-module kernels) ]]"
    expect_default "the kernel that is kept stays" "$kept"
    expect "the new one waits" "[[ \$(cat /var/lib/pixodrome/waiting-kernel) == '${steps[2]}.x86_64 $kept.x86_64' ]]"
    start_akmods "$kept" "${steps[2]}"
    expect_module "$kept"
    expect_default "after this start, with its driver" "$kept"
    expect_announced yes

    mend_headers
    inside "rm /var/cache/akmods/nvidia-580xx/*.failed.log"
    start_akmods "${steps[2]}"
    expect_released "${steps[2]}"
    restart_on "${steps[2]}.x86_64"
    older_driver "$kept" "${steps[2]}"
    expect_default "an ordinary computer, with the driver $older" "${steps[2]}"
    dnf_brings_driver "${steps[3]}"
    expect_default "the last kernel that had the driver" "${steps[2]}"
    start_akmods "${steps[2]}" "${steps[3]}"
    expect_module "${steps[3]}"
    expect_released "${steps[3]}"
}
# The version of before, built for these kernels.
older_driver() {
    # shellcheck disable=SC2016
    inside 'dnf downgrade -y --setopt=tsflags=noscripts --allowerasing /root/older-packages/*/*.rpm
        older="$(cat /root/older-version)"
        rpm -q "akmod-nvidia-580xx-$older" "nvidia-driver-580xx-$older"
        for kernel; do
            /usr/sbin/akmods --from-kernel-posttrans --kernels "$kernel.x86_64"
            [[ $(modinfo -k "$kernel.x86_64" -F version nvidia) == "$older" ]]
        done' "$@" || fail "no older driver"
}
# In one transaction. The computer restarts before akmods, which its packages start in the
# background, has built anything.
dnf_brings_driver() {
    offer "$1"
    # shellcheck disable=SC2016
    inside 'mv /usr/bin/akmods /root/akmods; ln -s /usr/bin/true /usr/bin/akmods
        dnf upgrade -y "kernel*" "*nvidia*"
        rm /usr/bin/akmods; mv /root/akmods /usr/bin/akmods
        dnf history info --json last | tee /root/last
        grep "kernel-core-0:$1" /root/last; grep "akmod-nvidia-580xx-3:" /root/last
        refute rpm -q "akmod-nvidia-580xx-$(cat /root/older-version)"' "$1" || fail "DNF cannot bring $1 with the driver"
}
# What the services of the next start run, for these kernels.
start_akmods() {
    local kernel
    for kernel; do
        expect "akmods builds the driver for $kernel at the next start" "systemctl is-enabled 'akmods@$kernel.x86_64.service'"
        inside "/usr/sbin/akmods --from-kernel-posttrans --kernels '$kernel.x86_64' || true"
    done
}

dnf_brings() {
    offer "$1"
    inside "dnf upgrade -y 'kernel*'; rpm -q kernel-core-$1" || fail "DNF cannot bring $1"
}
# The older one is the default one, with its module and its headers, next to these others only.
expect_kernels() {
    expect "$1: $2 is still there, with its headers and those of the others" "for directory in /lib/modules /usr/src/kernels; do
            [[ \$(ls \$directory | sort -V | xargs) == '$(printf '%s.x86_64\n' "${@:2}" | xargs)' ]]; done"
    expect_module "$2"
    expect_default "$1" "$2"
}
expect_held_back() {
    expect "$1 is held back" "grep -qx 'kernel $1.x86_64 not-built $1.x86_64' /var/lib/pixodrome/held-back"
    expect_kernels "with $1 held back" "$kept" "${steps[@]:0:2}"
}
# This one takes its place back.
expect_released() {
    expect_default "once the driver can be built for it" "$1"
    expect "no older kernel is kept any more" "refute test -e /var/lib/pixodrome/waiting-kernel"
    expect_announced no
}
# Whether the plan says that an older kernel is kept.
expect_announced() {
    local said=no
    [[ " $(ask warnings) " != *" kernel-kept "* ]] || said=yes
    [[ $said == "$1" ]] || fail "the plan says that an older kernel is kept: $said"
    ok "the plan says that an older kernel is kept: $said"
}

# What the root helper runs for the updates of the system, but at once instead of at the next
# start, and with the control of the transactions: apart from the headers, no removal is declared,
# and none may need the user to confirm it.
pixodrome_updates() {
    # shellcheck disable=SC2016
    inside 'export PIXODROME_TRANSACTIONS=/run/control
        build() { /usr/libexec/pixodrome/pixodrome-module-build "$@"; }
        build_all() {
            local way kernel
            build kernels > /root/kernels
            while read -r way kernel; do [[ $way == ready ]] || build build "$kernel" < /dev/null || return 1; done < /root/kernels
        }
        control() { rm -rf /run/control; mkdir -m 700 /run/control; echo "$1" > /run/control/removes; }
        control kernel-devel
        build needed
        {
            build prepare
            until build_all; do build prepare again; done
            cat /run/control/transactions.jsonl > /root/records 2> /dev/null || true
            control ""; touch /run/control/removals-to-confirm
            if [[ -s /root/kernels || -e /var/lib/pixodrome/held-back ]]; then
                build arguments > /root/arguments; mapfile -t arguments < /root/arguments
                dnf "do" -y "${arguments[@]}" --action=upgrade "*"
            else dnf upgrade -y; fi
        } 2>&1 | tee /root/update
        [[ ${PIPESTATUS[0]} == 0 ]]
        cat /run/control/transactions.jsonl >> /root/records || true
        python3 -I -c "import json, sys; sys.exit(any(r[\"refusal\"] or r[\"transaction\"].get(\"to_confirm\") for r in map(json.loads, open(\"/root/records\"))))"
        control kernel-devel; build clean; rm -r /run/control' || fail "Pixodrome cannot install the updates"
}

# Two kernels, and the driver of the series 580, that builds only for an older one: as many as DNF
# keeps. $steps: these two, then those that come later.
start_with_kept_kernel() {
    local kernel=kernel-cachyos-lts first last old newer
    start "$OLD_CARD"
    install_pixodrome
    show_firmware 0
    prepare_default_kernel
    choose_steps
    # From now on, only "offer" brings a kernel.
    # shellcheck disable=SC2016
    inside 'dnf copr disable bieszczaders/kernel-cachyos
        kernels="kernel,kernel-core,kernel-modules*,kernel-devel*"
        dnf config-manager setopt "fedora.excludepkgs=$kernels" "updates.excludepkgs=$kernels"
        dnf upgrade -y'
    offer "${steps[0]}"
    install_kernel "kernel-core kernel-modules kernel-devel-matched"
    dnf_brings "${steps[1]}"
    show_running_kernel "${steps[1]}.x86_64"
    show_running_kernel_to_dnf
    restart_on "${steps[1]}.x86_64"
    choices=(--add "$driver")
    apply_needs "$driver"
    commands="$(terra_commands -580xx)"
    break_headers "$kept"
    as_pixodrome "$driver" "$commands" || fail "the commands of $driver failed"
    expect_kernels "the driver has come" "$kept" "${steps[@]:0:2}"
}
# DNF asks the system itself, not the command uname, which kernel it must not remove.
show_running_kernel_to_dnf() {
    # shellcheck disable=SC2016
    inside 'printf "%s\n" "#define _GNU_SOURCE" "#include <dlfcn.h>" "#include <stdio.h>" "#include <sys/utsname.h>" \
            "int uname(struct utsname *name) {" \
            "    int result = ((int (*)(struct utsname *))dlsym(RTLD_NEXT, \"uname\"))(name);" \
            "    FILE *file = fopen(\"/etc/running-kernel\", \"r\");" \
            "    if (file) { if (fscanf(file, \"%64s\", name->release) != 1) result = -1; fclose(file); }" \
            "    return result;" "}" > /root/running.c
        gcc -shared -fPIC -o /usr/local/lib/running.so /root/running.c
        printf "#!/usr/bin/bash\nLD_PRELOAD=/usr/local/lib/running.so exec /usr/bin/dnf \"\$@\"\n" > /usr/local/bin/dnf
        chmod +x /usr/local/bin/dnf' || fail "DNF cannot see another running kernel"
}
restart_on() {
    restart_with "$1"
    # shellcheck disable=SC2016
    inside 'echo "$1" > /etc/running-kernel' "$1" || fail "no running kernel"
}
archive() { echo "https://fedoraproject-updates-archive.fedoraproject.org/fedora/$version/x86_64/"; }
# The last branch of which the archive has seven kernels, and the last one of the branch before.
choose_steps() {
    local found
    found="$(podman exec "$container" dnf -q repoquery --repo=trial --qf '%{version}-%{release}\n' kernel-core \
        "--repofrompath=trial,$(archive)" 2>> "$work/log" | sort -Vu |
        awk -F. '{ if ($1 "." $2 != branch) { before = newest; count = 0; branch = $1 "." $2 }
            newest = $0; line = count++ ? line " " $0 : before " " $0; if (count == 7) found = line } END { print found }')"
    read -r kept found <<< "$found"
    read -ra steps <<< "$found"
    [[ ${#steps[@]} == 7 ]] || fail "the archive cannot be read"
}
# This kernel is now the last one of the repositories.
offer() {
    # shellcheck disable=SC2016
    inside 'printf "%s\n" "[steps]" name=steps "baseurl=$1" gpgcheck=1 "gpgkey=file:///etc/pki/rpm-gpg/RPM-GPG-KEY-fedora-\$releasever-\$basearch" \
        "includepkgs=$(printf "%s-$2," kernel{,-core,-modules,-modules-core,-devel,-devel-matched})" > /etc/yum.repos.d/steps.repo' \
        "$(archive)" "$1" || fail "$1 cannot be offered"
}
