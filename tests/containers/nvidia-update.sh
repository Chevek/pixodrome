#!/usr/bin/bash
# Tries the update of a computer with the NVIDIA driver of Terra in rootless containers of
# Fedora 44 and 45: an older driver and older kernels, then the real updates of Fedora, of
# Terra and of CachyOS. pixodrome-cli builds the modules, the start of systemd installs
# everything, and akmods must have nothing left to build. Slow, and needs the network, hence
# apart from the other tests.
#
#   tests/containers/nvidia-update.sh [OPTION]... [44|45]... [CASE]...     default: everything
#
#   --jobs N        cases at the same time, both versions together
#   --compilers N   compilers at the same time in each container
#   --remake        makes the computers again, even if this day already has them
#   --list          only shows the versions and the cases that would run
#
# The computer to update takes about 5 minutes to make. It is kept as a local image, without
# the programs of Pixodrome, for the other runs of the day that make it the same way from the
# same image of Fedora. The next run of this script or of leftovers.sh on another day removes
# it. GitHub keeps none.
#
# A case is a series of the driver, then the kernels: fedora alone, or with cachyos or
# cachyos-lts. In current-held, the module does not build, for the new kernel, then for the
# current one too: their headers are broken on purpose, since a real incompatibility ends
# one day. In current-background, the kernel is updated without Pixodrome, which waits for the
# end of its module in the background, then finds the builds that failed. In 580xx-fedora, /tmp
# is as small as on a computer with 6 GB of memory: the module is built on the disk. There is no
# card here, only its line in the list of the devices: nothing says
# that the modules load. The older driver is made of empty packages, except for its module,
# which is a real one. The kernel in use is a fake answer of uname and of /proc.
#
# "NOT TRIED", with the code 1 too: Terra did not answer at the start.
#
# Never try this outside a container: it arms an update for the next start.
# shellcheck disable=SC2016  # expanded in the container
set -euo pipefail
here="$(cd "$(dirname "$0")/../.." && pwd)"
# shellcheck source=tests/containers/common.sh
. "$here/tests/containers/common.sh"
image=registry.fedoraproject.org/fedora
all_versions=(44 45)
# On 27/12/2026, the 580 series did not build for the newest kernel of CachyOS: only for its
# LTS one.
# The longest first, so that none runs alone at the end; the last three find the computers of the others.
all_cases=(580xx-cachyos-lts current-cachyos current-held 580xx-fedora current-fedora current-background)

ok() { echo "ok   Fedora $version, $name: $1"; }
fail() {
    echo "FAIL Fedora $version, $name: $1"
    tail -n 60 "$work/log"
    explain_inotify
    exit 1
}
inside() { podman exec "$container" bash -euo pipefail -c "source /root/lib.sh; $1" >> "$work/log" 2>&1; }
prepare() { inside "$1" || fail "cannot prepare: $1"; }
expect() { if inside "$2"; then ok "$1"; else fail "not true: $1"; fi; }

# Runs apply in the session of alice with these answers, and expects this exit code.
apply() {
    local code=0
    podman exec --interactive --user alice --env XDG_CURRENT_DESKTOP=GNOME "$container" \
        pixodrome-cli apply > "$work/output" 2>&1 <<< "$2" || code=$?
    cat "$work/output" >> "$work/log"
    [[ $code == "$1" ]] || fail "apply ends with $code instead of $1"
}
shown() { grep -qF -- "$1" "$work/output" || fail "not shown: $1"; }
not_shown() { ! grep -qF -- "$1" "$work/output" || fail "shown: $1"; }

library() {
    cat <<'END'
export LC_ALL=C.UTF-8
work=/var/lib/pixodrome/module
kernels() { local kernel; for kernel in /lib/modules/*/vmlinuz; do kernel="${kernel%/vmlinuz}"; echo "${kernel##*/}"; done; }
version_of() { dnf repoquery -q --qf '%{evr}\n' "$@" | sort -V; }
nothing_waits() { ls -l / /usr/lib/sysimage/libdnf5/offline || true; [[ ! -L /system-update && ! -e $work ]]; }
# Nothing of a build is left: neither a process, nor a file, nor the headers of an absent kernel.
# "! command" would not end a script run with "bash -e".
refute() { if "$@"; then echo "succeeds: $*"; return 1; fi; }
no_build() {
    local headers
    if pgrep -u akmods -a; then return 1; fi
    for headers in /usr/src/kernels/*; do [[ -e /lib/modules/${headers##*/}/vmlinuz ]] || { echo "$headers"; return 1; }; done
    [[ $(ls /lib/modules) == "$(kernels)" ]]
}
helper_ended() { for _ in {1..600}; do pgrep -x pixodrome-helpe > /dev/null || return 0; sleep 0.2; done; false; }
# The card. A restart forgets it.
show_card() {
    local card=/sys/bus/pci/devices/0000:01:00.0
    mkdir -p "$card"; echo 0x10de > "$card/vendor"; echo 0x2684 > "$card/device"; echo 0x030000 > "$card/class"
}
# At each start: the card, then polkit once logind answers.
after_start() {
    show_card
    for _ in {1..300}; do busctl status org.freedesktop.login1 > /dev/null 2>&1 && break; sleep 0.2; done
    systemd-run --unit=polkitd-test /usr/lib/polkit-1/polkitd --no-debug
    for _ in {1..300}; do pkaction --action-id io.github.chevek.pixodrome.apply && return; sleep 0.2; done
    false
}
END
}

# The computer before the update. Without systemd, so that several can be made at once.
make_computer() {
    if has_shortcuts; then
        podman cp "$here/tests/containers/shortcuts.sh" "$container:/root/"
        prepare /root/shortcuts.sh
    fi
    prepare "dnf install -y --nogpgcheck --repofrompath 'terra,https://repos.fyralabs.com/terra\$releasever' terra-release terra-gpg-keys
        dnf install -y --setopt=install_weak_deps=False terra-release-nvidia dnf5-plugins systemd systemd-pam dbus-daemon \
            polkit util-linux procps-ng libdnf5-plugin-actions rpm-build gcc gcc-c++ make openssl kmod elfutils-libelf-devel
        dnf config-manager setopt terra-nvidia.includepkgs=
        # That of a computer whose driver came from Terra.
        rpmkeys --import /usr/share/pki/rpm-gpg/RPM-GPG-KEY-terra$version-nvidia
        dnf config-manager setopt terra-nvidia.enabled=1
        ln -s /dev/null /etc/systemd/system/polkit.service
        useradd --groups systemd-journal alice
        install -d -m 700 /var/log/pixodrome
        # uname and grubby say nothing about the kernels installed here.
        mkdir -p /etc/fake /etc/kernel/install.d
        printf '%s\n' '#!/usr/bin/bash' '[[ \$1 == -r ]] && exec cat /etc/fake/running; exec /usr/bin/uname-real \"\$@\"' > /usr/local/bin/uname
        printf '%s\n' '#!/usr/bin/bash' 'echo /boot/vmlinuz-\$(cat /etc/fake/running)' > /usr/local/bin/grubby
        chmod +x /usr/local/bin/*
        # The checks of Pixodrome only look in /usr/bin.
        cp /usr/bin/uname /usr/bin/uname-real; cp --remove-destination /usr/local/bin/uname /usr/bin/uname
        for plugin in 50-dracut 51-dracut-rescue 90-loaderentry 20-grub 99-grub-mkconfig 60-ukify 90-uki-copy; do
            ln -s /dev/null /etc/kernel/install.d/\$plugin.install
        done"
    if [[ $flavour != fedora ]]; then prepare "dnf copr enable -y bieszczaders/kernel-cachyos"; fi
    prepare 'version="$(version_of --repo=fedora kernel-core | tail -n 1)"
        dnf install -y kernel{,-core,-modules,-modules-core,-devel,-devel-matched}-"$version"; kernels > /etc/fake/running
        # Without the headers of a kernel, those of the debug one would come with it.
        dnf install -y --setopt=install_weak_deps=False akmods kmodtool'
    # Two of them: with a limit of two, the update removes the older one.
    case "$flavour" in
        cachyos) prepare 'dnf config-manager setopt installonly_limit=2
            newest="$(version_of kernel-cachyos-core | tail -n 1)"
            for version in $(version_of kernel-cachyos-core | grep "^7\.3\.\|^0:7\.3\." | grep -vxF "$newest" | tail -n 2); do
                dnf install -y kernel-cachyos{,-core,-modules,-devel,-devel-matched}-"$version"
            done
            [[ $(kernels | grep -c cachyos) == 2 ]]
            kernels | grep cachyos | sort -V | head -n 1 > /etc/fake/leaves
            kernels | grep cachyos | sort -V | tail -n 1 > /etc/fake/running' ;;
        cachyos-lts) prepare 'version="$(version_of kernel-cachyos-lts-core | tail -n 2 | head -n 1)"
            dnf install -y kernel-cachyos-lts{,-core,-modules,-devel,-devel-matched}-"$version"
            kernels | grep cachylts > /etc/fake/running' ;;
    esac
    podman cp "$here/tests/containers/older-driver.sh" "$container:/root/"
    prepare "/root/older-driver.sh $series"
    prepare 'kmodgenca -a
        dnf install -y --setopt=tsflags=noscripts /root/older-packages/*/*.rpm
        older="$(< /root/older-version)"
        rpm -q akmod-nvidia'"$suffix"'-"$older" nvidia-driver'"$suffix"'-"$older"
        for kernel in $(kernels); do
            akmods --kernels "$kernel"
            [[ $(modinfo -k "$kernel" -F version nvidia) == "$older" ]]
        done
        dnf clean packages'
}

# The control of the transactions does not ask uname, but this file, that only the host can write
# here: with the kernel of this machine in it, the same version in the container could not leave.
show_running_kernel() { podman exec "$container" cat /etc/fake/running > "$work/osrelease" || fail "no kernel in use"; }

# In a computer just made, or in one that was kept.
install_pixodrome() {
    podman exec "$container" mkdir -p /usr/libexec/pixodrome /usr/share/pixodrome
    podman cp "$programs/pixodrome-cli" "$container:/usr/bin/"
    podman cp "$programs/pixodrome-helper" "$container:/usr/libexec/pixodrome/"
    podman cp "$programs/pixodrome-transaction-check" "$container:/usr/libexec/pixodrome/"
    for script in driver-module module-build build-place akmods-key update-needs check-updates dnf-plan; do
        podman cp "$here/system/pixodrome-$script" "$container:/usr/libexec/pixodrome/"
    done
    podman cp "$here/packaging/pixodrome.actions" "$container:/etc/dnf/libdnf5-plugins/actions.d/"
    podman cp "$here/packaging/io.github.chevek.pixodrome.policy" "$container:/usr/share/polkit-1/actions/"
    # Only the request to restart is noted instead of done.
    prepare 'cat > /etc/polkit-1/rules.d/00-test.rules <<END
polkit.addRule(function(action, subject) {
    if (action.id == "io.github.chevek.pixodrome.apply" && subject.user == "alice") return "yes";
});
END
        cat > /usr/share/pixodrome/modifications.toml <<END
format = 1

[[modification]]
id = "change"
mode = "auto"
title = "Change"
windows = "None"
summary = "Creates a file."
check = "test -e /change"
commands = "touch /change"
END
        mv /usr/bin/systemctl /usr/bin/systemctl-real
        printf "%s\n" "#!/usr/bin/bash" "[[ \${1-} != reboot ]] || { echo \"\$*\" >> /var/tmp/restarts; exit; }" \
            "exec /usr/bin/systemctl-real \"\$@\"" > /usr/bin/systemctl
        chmod +x /usr/bin/systemctl; rpm -q dnf5 akmods systemd'
    ok "a computer to update: $(podman exec "$container" bash -c 'source /root/lib.sh; kernels | xargs'), driver $older"
}

# Refused or stopped: the computer stays as it was. In one case, as a build takes
# a while.
leaves_nothing() {
    # Not enough space for the build, neither in /tmp nor on the disk, where only it needs so much.
    prepare 'printf "%s\n" "#!/usr/bin/bash" \
        "case \"\${*: -1}\" in /tmp | /var/tmp) echo Avail; if [[ \"\$*\" == *target* ]]; then echo 1048576 full /var/tmp; else echo 1048576; fi; exit ;; esac" \
        "exec /usr/bin/df-real \"\$@\"" > /root/df; chmod +x /root/df
        mv /usr/bin/df /usr/bin/df-real; cp /root/df /usr/bin/df'
    apply 7 y
    shown "Not enough space on /var/tmp: 900.0 MiB needed, 1.0 MiB free, 899.0 MiB missing."
    ok "says that /tmp and the disk are too small"
    prepare 'mv /usr/bin/df-real /usr/bin/df'

    # A user who leaves in the middle of a build. ccache would hardly start a compiler.
    prepare '[[ ! -e /etc/ccache.conf ]] || echo "disable = true" >> /etc/ccache.conf'
    expect "leaving ends the build at once, with its compilers and its files" '
        runuser -u alice -- env HOME=/home/alice XDG_CURRENT_DESKTOP=GNOME pixodrome-cli apply \
            > /root/output 2>&1 < <(echo y; exec sleep 900) &
        for _ in {1..900}; do ! pgrep -u akmods -x "cc1|cc1plus" > /dev/null || break; sleep 1; done
        cat /root/output; pgrep -u akmods -c
        pkill -KILL -x pixodrome-cli; SECONDS=0; helper_ended; echo "stopped after $SECONDS s"
        (( SECONDS < 60 )); no_build; nothing_waits'
    prepare '[[ ! -e /etc/ccache.conf ]] || sed -i "/^disable/d" /etc/ccache.conf'
}

# Starts the updates, then the computer without them. $1 prints the kernel in use then.
restart() {
    prepare "$1 > /root/next; cat /root/next | tee /etc/fake/running; [[ -s /etc/fake/running ]]"
    show_running_kernel
    podman stop --time 10 "$container" >> "$work/log" 2>&1
    podman start "$container" >> "$work/log" 2>&1 || fail "the container does not start again"
    for _ in {1..900}; do
        [[ $(podman inspect --format '{{.State.Running}}' "$container") == true ]] || break
        sleep 1
    done
    [[ $(podman inspect --format '{{.State.Running}}' "$container") == false ]] || fail "the update does not restart the computer"
    podman start "$container" >> "$work/log" 2>&1
    prepare 'after_start; for _ in {1..600}; do [[ $(systemctl is-active akmods.service) == activating ]] || break; sleep 1; done
        systemctl show akmods.service --property=ActiveState,Result; dnf history list | head -n 3'
}

# The module does not build for the new kernel, then for the current one either.
hold_back() {
    local new current code=0
    # Any headers that come from now on for a kernel that is not there yet.
    prepare 'cat > /root/break <<"END"
#!/usr/bin/bash
for header in /usr/src/kernels/*/include/linux/module.h; do
    kernel="${header#/usr/src/kernels/}" kernel="${kernel%%/*}"
    [[ -e /lib/modules/$kernel/vmlinuz ]] || grep -q "broken on purpose" "$header" || echo "#error broken on purpose" >> "$header"
done
END
        chmod +x /root/break
        echo "post_transaction:kernel-devel:in::/root/break" > /etc/dnf/libdnf5-plugins/actions.d/break.actions
        kernels > /root/kernels
        new="$(version_of kernel-core | tail -n 1)"; echo "${new#*:}.$(uname -m)" > /root/new
        refute grep -xF "$(< /root/new)" /root/kernels'
    new="$(podman exec "$container" cat /root/new)" current="$(podman exec "$container" cat /etc/fake/running)"
    apply 7 $'y\ny'
    shown "The NVIDIA driver could not be built for the Linux kernel $new."
    shown "broken on purpose"
    shown "Held back: the Linux kernel $new, as the NVIDIA driver could not be built for it."
    shown "The messages of the build: /var/log/pixodrome/nvidia-$new.log"
    shown " kernel-core "
    not_shown "Held back: the NVIDIA driver"
    shown "Restarting."
    expect "the log of the build is there, and the headers of the new kernel are not" '
        grep "broken on purpose" /var/log/pixodrome/nvidia-"$(< /root/new)".log; no_build
        [[ $(readlink /system-update) == /usr/lib/sysimage/libdnf5/offline ]]
        cat /var/lib/pixodrome/held-back'
    restart 'cat /etc/fake/running'
    expect "everything else is up to date, with the new driver on the kernel that stays" '
        kernels | diff /root/kernels -
        driver="$(rpm -q --qf "%{version}" nvidia-driver)"; [[ $driver != '"$older"' ]]
        /usr/libexec/pixodrome/pixodrome-driver-module check "$(< /etc/fake/running)"
        dnf upgrade --assumeno > /root/left 2>&1 || true; cat /root/left; grep "^ kernel-core " /root/left
        refute grep -E "^ (akmod-)?nvidia" /root/left; no_build'

    # Nothing else is left: the application may start, even after more than a day.
    prepare 'mv /var/lib/pixodrome/update.json /root/'
    podman exec --user alice --env XDG_CURRENT_DESKTOP=GNOME "$container" pixodrome-cli apply --yes \
        > "$work/output" 2>&1 || code=$?
    cat "$work/output" >> "$work/log"
    [[ $code == 0 ]] || fail "apply --yes ends with $code"
    shown "The rest of the system is up to date."
    shown "Held back: the Linux kernel $new"
    expect "what is held back does not prevent an application" 'test -e /change; rm /change'

    # Back to the older driver. The new one now fails for the current kernel, which stays,
    # and the older one builds for the new kernel.
    prepare 'rm /etc/dnf/libdnf5-plugins/actions.d/break.actions
        dnf downgrade -y --setopt=tsflags=noscripts --allowerasing /root/older-packages/*/*.rpm
        rpm -q akmod-nvidia-'"$older"'
        akmods --force --kernels "$(< /etc/fake/running)"
        [[ $(modinfo -k "$(< /etc/fake/running)" -F version nvidia) == '"$older"' ]]
        echo "#error broken on purpose" >> /usr/src/kernels/"$(< /etc/fake/running)"/include/linux/module.h
        ls /var/cache/akmods/nvidia*/ > /root/built-before'
    apply 7 $'y\ny'
    shown "Held back: the NVIDIA driver "
    shown "as it could not be built for the Linux kernel $current, which stays."
    not_shown "Held back: the Linux kernel"
    shown "Restarting."
    restart 'cat /root/new'
    expect "the new kernel came with the older driver, and the current one keeps its own" '
        rpm -q nvidia-driver-'"$older"' akmod-nvidia-'"$older"'; kernels | grep -xF "$(< /root/new)"
        for kernel in $(kernels); do [[ $(modinfo -k "$kernel" -F version nvidia) == '"$older"' ]]; done
        ls /var/cache/akmods/nvidia*/ | diff /root/built-before -; no_build'
}

# The user updates the kernel alone: akmods builds its module in the background, for the older
# driver. Here, it only fails on purpose.
build_in_background() {
    local wait="Wait for its end, for 30 minutes at most?" first="Install the system updates first?"
    local changed="has not restarted since these packages changed: kernel-core"
    local not_built="the NVIDIA driver could not be built for this version of the Linux kernel"
    # With ccache, it could end before anybody looks.
    prepare '[[ ! -e /etc/ccache.conf ]] || echo "disable = true" >> /etc/ccache.conf
        cat > /root/is-building <<"END"
#!/usr/bin/bash
[[ -n $(systemctl list-jobs --no-legend "akmods@*") ]] || pgrep -U 0 -x akmods
END
        cat > /root/build-again <<"END"
#!/usr/bin/bash
# As the hook of akmods does for a new kernel. Otherwise, it installs again the package that it kept.
rm -f /var/cache/akmods/nvidia*/*"$(< /root/new)"*
rpm -qa "kmod-nvidia*-$(< /root/new)*" | xargs --no-run-if-empty rpm -e
systemctl restart --no-block "akmods@$(< /root/new).service"
END
        chmod +x /root/is-building /root/build-again
        new="$(version_of kernel-core | tail -n 1)"; echo "${new#*:}.$(uname -m)" > /root/new
        refute grep -xF "$(< /root/new)" <<< "$(kernels)"
        dnf upgrade -y "kernel*"; kernels | grep -xF "$(< /root/new)"
        # The plugin of kernel-install that does it is not used here.
        for kernel in $(kernels); do cp "/lib/modules/$kernel/vmlinuz" "/boot/vmlinuz-$kernel"; done'
    new="$(podman exec "$container" cat /root/new)"
    expect "akmods builds the module of the new kernel in the background" '
        /root/is-building; refute /usr/libexec/pixodrome/pixodrome-driver-module check "$(< /root/new)"'

    expect "Ctrl+C ends the wait, not the build" '
        runuser -u alice -- env HOME=/home/alice XDG_CURRENT_DESKTOP=GNOME pixodrome-cli apply \
            > /root/output 2>&1 < <(echo y; exec sleep 900) &
        for _ in {1..900}; do ! grep -q "^Waiting for the end of the build" /root/output || break; sleep 0.2; done
        cat /root/output; pkill -INT -x pixodrome-cli
        for _ in {1..50}; do pgrep -x pixodrome-cli > /dev/null || break; sleep 0.1; done
        refute pgrep -x pixodrome-cli; /root/is-building
        # What looked at the build for Pixodrome goes too.
        sleep 11; refute pgrep -u alice -f akmods; nothing_waits'
    apply 7 $'y\nn'
    shown "Do not restart yet: the build of a driver for this computer"
    shown "$wait"
    shown "The build has ended."
    shown "$first"
    not_shown "$not_built"
    expect "waits for the end of a real build, whose module is there" '
        refute /root/is-building; /usr/libexec/pixodrome/pixodrome-driver-module check "$(< /root/new)"
        [[ $(modinfo -k "$(< /root/new)" -F version nvidia) == '"$older"' ]]'

    prepare 'echo "#error broken on purpose" >> /usr/src/kernels/"$(< /root/new)"/include/linux/module.h
        /root/build-again'
    apply 7 $'y\nn'
    shown "$wait"
    shown "$not_built, the core of the system: $new."
    shown "$first"
    expect "a build that failed is told, although systemd calls it a success" '
        refute /root/is-building
        systemctl show "akmods@$(< /root/new).service" --property=Result,ExecMainStatus | tee /root/result
        grep -xF Result=success /root/result
        refute /usr/libexec/pixodrome/pixodrome-driver-module check "$(< /root/new)"'

    # Nothing else to install: only the restart is left to propose. akmods still installs its own package.
    prepare 'dnf config-manager setopt "*.excludepkgs=*"; /root/build-again'
    apply 7 $'y\ny'
    shown "$wait"
    shown "$not_built, the core of the system: $new."
    shown "Run this command again: its new plan repairs the driver if it can."
    not_shown "$first"
    not_shown "$changed"
    expect "on a system that is up to date, no restart is proposed after a failure" '
        refute test -e /var/tmp/restarts; refute test -e /change; nothing_waits'
    # The settings of the firmware end with a restart too.
    local state turn
    for state in 0 1; do
        prepare 'mkdir -p /sys/firmware/efi/efivars; cd /sys/firmware/efi/efivars
            global=8be4df61-93ca-11d2-aa0d-00e098032b8c
            printf "\6\0\0\0\00'"$state"'" > "SecureBoot-$global"; printf "\6\0\0\0\0" > "SetupMode-$global"'
        if [[ $state == 0 ]]; then turn="Keep Secure Boot off, or turn it on?"; else turn="Keep Secure Boot on, or turn it off?"; fi
        apply 7 $'c\ny\ny'
        shown "$turn"
        shown "Do not restart yet: $not_built, the core of the system: $new."
        shown "Nothing was changed."
        not_shown "firmware settings?"
    done
    prepare 'rm -r /sys/firmware/efi'
    expect "nor is Secure Boot changed then, although systemd does not remember this failure" '
        refute test -e /var/tmp/restarts; refute test -e /change'
    # As the user is told to do. For systemd, nothing failed. This change waits for a restart.
    local catalogue=/usr/share/pixodrome/modifications.toml
    prepare "sed -i 's|^commands = .touch /change.|takes_effect = \"restart\"\n&|' $catalogue; grep takes_effect $catalogue"
    apply 0 $'y\ny'
    not_shown "$wait"
    shown "$not_built, the core of the system: $new. The display may not work with it. It is better not to restart for now."
    shown "$changed"
    not_shown "Restart now?"
    shown "Result: applied, active after the restart"
    shown "Do not restart yet: $not_built, the core of the system: $new."
    expect "this failure is still told once the build has ended, before and after the application, although systemd does not remember it" '
        test -e /change; refute test -e /var/tmp/restarts'
    prepare "rm /change /run/pixodrome-restart.json; sed -i /^takes_effect/d $catalogue"
    # Without its headers, the service itself fails, and systemd remembers it.
    prepare 'sed -i "/broken on purpose/d" /usr/src/kernels/"$(< /root/new)"/include/linux/module.h
        mv /usr/src/kernels/"$(< /root/new)" /root/headers; /root/build-again
        for _ in {1..300}; do /root/is-building || break; sleep 0.2; done
        systemctl is-failed "akmods@$(< /root/new).service"'
    apply 7 n
    not_shown "$wait"
    shown "$not_built, the core of the system: $new. The display may not work with it. It is better not to restart for now."
    shown "$changed"
    not_shown "Restart now?"
    shown "Apply 1 change to this computer?"
    ok "a failure that systemd remembers prevents the restart, not the application"
    prepare 'mv /root/headers /usr/src/kernels/"$(< /root/new)"; akmods --kernels "$(< /root/new)"
        /usr/libexec/pixodrome/pixodrome-driver-module check "$(< /root/new)"
        systemctl is-failed "akmods@$(< /root/new).service"'
    apply 7 $'n\nn'
    not_shown "$not_built"
    shown "Restart now?"
    ok "once something else repaired it, this failure no longer counts"

    prepare '/root/build-again'
    apply 7 $'y\ny'
    shown "The build has ended."
    shown "$changed"
    shown "Restarting."
    expect "once it succeeds, the restart is proposed" 'cat /var/tmp/restarts; refute test -e /change'
}

try() {
    prepare 'after_start
        ls /var/cache/akmods/nvidia*/ > /root/built-before'
    if [[ $name == current-held ]]; then hold_back; return; fi
    if [[ $name == current-background ]]; then build_in_background; return; fi
    [[ $name != current-fedora ]] || leaves_nothing
    [[ $name != 580xx-fedora ]] || prepare 'mount -o remount,size=2850m /tmp; df -m /tmp'
    apply 7 $'y\ny'
    shown "Building the NVIDIA driver. This can take several minutes. Do not turn off this computer."
    shown "Restarting."
    # The old kernels and their headers are only counted.
    not_shown "Remove these packages"
    expect "the update is armed, with one module for each kernel that stays, and no other file" '
        [[ $(readlink /system-update) == /usr/lib/sysimage/libdnf5/offline ]]
        ls -A "$work"; [[ $(ls -A "$work") == headers ]]
        [[ $(ls /lib/modules) == "$(kernels)" ]]
        # A build that was stopped leaves its files in /tmp here: without rights, it has no /tmp of its own.
        [[ -z $(find /var/tmp -maxdepth 1 -name "pixodrome-module.*" -o -maxdepth 1 -name "akmods*") ]]
        find /var/lib/dnf/offline /usr/lib/sysimage/libdnf5/offline -name "kmod-nvidia*.rpm" | tee /root/modules
        mkdir /root/kept; cd /root/kept
        while read -r package; do (set +o pipefail; rpm2cpio "$package" | cpio -idm --quiet); done < /root/modules
        find . -name "nvidia.ko*" | sort | xargs sha256sum | sed -E "s, [^ ]*/modules/([^/]*)/.*, \1," | tee /root/sums
        if [[ -e /etc/fake/leaves ]]; then refute grep -F "$(< /etc/fake/leaves)" /root/sums; fi'
    # The next one that starts is the newest of the same kind.
    case "$flavour" in fedora) kind='[-][0-9]*\.fc' ;; cachyos) kind='\.cachyos' ;; cachyos-lts) kind='\.cachylts' ;; esac
    restart "awk '{ print \$2 }' /root/sums | grep '$kind' | sort -V | tail -n 1"
    expect "each kernel has the module that was built before, for the new driver" '
        driver="$(rpm -q --qf "%{version}" nvidia-driver'"$suffix"')"; [[ $driver != '"$older"' ]]
        kernels; [[ $(kernels | sort) == "$(awk "{ print \$2 }" /root/sums | sort)" ]]
        for kernel in $(kernels); do
            /usr/libexec/pixodrome/pixodrome-driver-module check "$kernel"
            [[ $(modinfo -k "$kernel" -F version nvidia) == "$driver" ]]
            sum="$(sha256sum /lib/modules/"$kernel"/extra/nvidia*/nvidia.ko* | cut -d " " -f 1)"
            grep -xF "$sum  $kernel" /root/sums
        done'
    expect "akmods built nothing again" '
        ls /var/cache/akmods/nvidia*/ | diff /root/built-before -
        journalctl --no-pager --boot --unit "akmods*" --output cat; refute pgrep -U 0 -x akmods'
    if [[ $flavour == cachyos ]]; then
        expect "the headers of the kernel that left went with it" '
            leaves="$(< /etc/fake/leaves)"; [[ ! -e /lib/modules/$leaves/vmlinuz && ! -e /usr/src/kernels/$leaves ]]
            [[ $(rpm -q kernel-cachyos-devel | wc -l) == 2 ]]'
    fi
    expect "no headers are left without their kernel" no_build
}

# ───────────────────────────────── The runs ──────────────────────────────────

versions=() cases=() remake="" list=""
while [[ $# -gt 0 ]]; do
    case "$1" in
        --jobs | --compilers) read_bound "$1" "${2:-}"; shift ;;
        --remake) remake=1 ;;
        --list) list=1 ;;
        *)  if [[ " ${all_versions[*]} " == *" $1 "* ]]; then versions+=("$1")
            elif [[ " ${all_cases[*]} " == *" $1 "* ]]; then cases+=("$1")
            else usage "Neither a version (${all_versions[*]}) nor a case (${all_cases[*]}): $1"; fi ;;
    esac
    shift
done
[[ ${#versions[@]} -gt 0 ]] || versions=("${all_versions[@]}")
[[ ${#cases[@]} -gt 0 ]] || cases=("${all_cases[@]}")
tasks=()
for case in "${cases[@]}"; do for version in "${versions[@]}"; do tasks+=("$version $case"); done; done
if [[ -n $list ]]; then printf '%s\n' "${tasks[@]}"; exit; fi
[[ $EUID -ne 0 ]] || { echo "Not as root: the containers must be rootless." >&2; exit 2; }
terra=("${versions[@]/#/terra}")
ask_terra "${terra[@]}" "${terra[@]/%/-nvidia}"

cargo build --locked --quiet --manifest-path "$here/Cargo.toml" --package pixodrome-application \
    --package pixodrome-cli --target-dir "$here/target"
programs="$here/target/debug"

# Only what this case created.
clean() {
    local code=$?
    trap '' INT TERM
    podman rm --force --ignore --time 0 "$container" > /dev/null || true
    end_label
    rm -rf "${work:?}"
    exit "$code"
}

# The container, from an image. systemd takes over once everything is installed.
start_container() {
    local capabilities=()
    # There, systemd puts a directory of the disk in place of /tmp.
    [[ $name != 580xx-fedora ]] || capabilities=(--cap-add=SYS_ADMIN)
    uname -r > "$work/osrelease"
    podman run --detach --volume "$work/journal:/var/log/journal:Z" --systemd=always "${capabilities[@]}" \
        --volume "$work/osrelease:/proc/sys/kernel/osrelease:ro,z" \
        --label "pixodrome-run=$$" --volume "$run/cpuinfo:/proc/cpuinfo:ro,z" \
        --security-opt unmask=/sys/firmware --tmpfs /sys/firmware:rw,notmpcopyup \
        --tmpfs /sys/bus/pci/devices:rw,notmpcopyup "${faster[@]}" --name "$container" "$1" \
        bash -c 'until [[ -e /ready ]]; do sleep 0.1; done; exec /sbin/init' >> "$work/log" 2>&1 ||
        fail "the container cannot start"
    podman cp "$work/lib.sh" "$container:/root/lib.sh"
}

# The computer to update: the one of this day if it is there, or else a new one, that is kept.
# The cases with the same one wait for the first of them to make it.
start_computer() {
    local kept lock recipe
    if [[ -n ${GITHUB_ACTIONS:-} ]]; then start_container "$image:$version"; make_computer; return; fi
    recipe="$(
        declare -f library make_computer inside prepare start_container
        echo "$version $flavour $suffix $(date +%F)"
        cat "$here/tests/containers/older-driver.sh"
        if has_shortcuts; then cat "$here/tests/containers/shortcuts.sh"; fi
        podman image inspect --format '{{.Id}}' "$image:$version"
    )"
    kept="localhost/pixodrome-nvidia-computer:$version-$flavour$suffix-$(sha256sum <<< "$recipe" | cut -c 1-16)"
    exec {lock}> "$locks/${kept##*:}"
    flock --nonblock "$lock" || { echo "waiting for the same computer, that another case makes"; flock "$lock"; }
    # Made again once in this run, not by each of its cases.
    if [[ -n $remake && ! -e $run/${kept##*:} ]]; then podman rmi --ignore "$kept" > /dev/null || fail "$kept is in use"; fi
    touch "$run/${kept##*:}"
    if podman image exists "$kept"; then
        exec {lock}>&-
        start_container "$kept"
        # As in a new one, DNF has just read the lists.
        prepare "dnf makecache --refresh"
        ok "starts from the computer already made today"
        return
    fi
    # Without the lock for the container, which lives longer.
    start_container "$image:$version" {lock}>&-
    make_computer
    if ! has_room_for_images ||
        ! podman commit --quiet --change "LABEL pixodrome-day=$(date +%F)" "$container" "$kept" >> "$work/log" 2>&1; then
        echo "The computer is not kept: the next run will make it again"
    fi
    exec {lock}>&-
}

# One case for one version, in a subshell.
run_task() {
    version="${1% *}" name="${1#* }" SECONDS=0
    flavour="${name#*-}"
    [[ $name != current-held && $name != current-background ]] || flavour=fedora
    suffix="" series=current
    if [[ $name == 580xx-* ]]; then suffix=-580xx series=580xx; fi
    work="$run/$version-$name" container="pixodrome-nvidia-$$-$version-$name"
    mkdir -p "$work/journal"
    start_label
    trap clean EXIT
    trap 'exit 130' INT TERM
    library > "$work/lib.sh"
    start_computer
    older="$(podman exec "$container" cat /root/older-version)"
    show_running_kernel
    install_pixodrome
    # With this right, systemd also tries to isolate logind, which a container does not allow.
    [[ $name != 580xx-fedora ]] || prepare 'mkdir -p /etc/systemd/system/systemd-logind.service.d
        printf "%s\n" "[Service]" PrivateTmp=no PrivateDevices=no ReadWritePaths= \
            Protect{System,Home,KernelModules,KernelLogs,Clock,Hostname,ControlGroups}=no \
            > /etc/systemd/system/systemd-logind.service.d/90-container.conf'
    wait_for_inotify || fail "systemd cannot start"
    prepare 'touch /ready; for _ in {1..600}; do [[ $(< /proc/1/comm) != systemd ]] || exit 0; sleep 0.1; done; exit 1'
    prepare 'for _ in {1..300}; do ! busctl status org.freedesktop.login1 || break; sleep 0.2; done'
    inotify_is_taken
    try
    echo "     ends after $SECONDS s"
}

# Only what this run created.
clean_run() {
    local version
    for version in "${versions[@]}"; do
        [[ ! -e $run/pulled-$version ]] || podman rmi --ignore "$image:$version" > /dev/null 2>&1 || true
    done
    rm -rf "$run"
}

run="$(mktemp -d)" locks="${XDG_RUNTIME_DIR:-/tmp}/pixodrome-computers-$UID"
trap clean_run EXIT
mkdir -p "$locks"
find_shortcuts
remove_old_computers
set_bounds "" "${#tasks[@]}"
few_processors "$compilers" > "$run/cpuinfo"
echo "     ${#tasks[@]} cases, $at_once at the same time with $compilers compilers each"
for version in "${versions[@]}"; do
    if ! podman image exists "$image:$version"; then
        touch "$run/pulled-$version"
        podman pull --quiet "$image:$version" > /dev/null
    fi
done
run_tasks "${tasks[@]}"
if [[ ${#failed[@]} -gt 0 ]]; then
    printf 'FAILED: Fedora %s\n' "${failed[@]}"
    exit 1
fi
echo "ok   everything, $(date +%F)"
