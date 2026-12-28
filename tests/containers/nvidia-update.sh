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
# one day. There is no card here, only its line in the list of the devices: nothing says
# that the modules load. The older driver is made of empty packages, except for its module,
# which is a real one. The kernel in use is a fake answer of uname.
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
all_cases=(current-fedora 580xx-fedora current-cachyos 580xx-cachyos-lts current-held)
nvidia=https://download.nvidia.com/XFree86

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
# The helper refuses a user without a desktop: runuser plays the display manager.
log_into_gnome() {
    show_card
    for _ in {1..300}; do busctl status org.freedesktop.login1 > /dev/null 2>&1 && break; sleep 0.2; done
    systemd-run --unit=polkitd-test /usr/lib/polkit-1/polkitd --no-debug
    systemd-run --unit=display-manager-test --collect --setenv=XDG_CURRENT_DESKTOP=GNOME \
        --setenv=XDG_SESSION_TYPE=wayland --setenv=XDG_SESSION_CLASS=user \
        runuser --login --whitelist-environment=XDG_CURRENT_DESKTOP alice --command 'sleep infinity'
    for _ in {1..300}; do
        session="$(loginctl show-user alice --property=Display --value)" && [[ $session ]] &&
            [[ $(loginctl show-session "$session" --property=State --value) != closing ]] &&
            pkaction --action-id io.github.chevek.pixodrome.apply && return
        sleep 0.2
    done
    false
}
# An empty package of the older driver.
empty() {
    printf '%s\n' "Name: $1" "Version: $older" "Release: 1.fc$fedora" "Epoch: 3" "Summary: Test" "License: MIT" "${@:2}" \
        '%description' Test '%files' > /root/one.spec
    rpmbuild -bb --quiet --define '_rpmdir /root/older' /root/one.spec
}
END
}

# The computer before the update. Without systemd, so that several can be made at once.
make_computer() {
    prepare "dnf install -y --nogpgcheck --repofrompath 'terra,https://repos.fyralabs.com/terra\$releasever' terra-release terra-gpg-keys
        dnf install -y --setopt=install_weak_deps=False terra-release-nvidia dnf5-plugins systemd systemd-pam dbus-daemon \
            polkit util-linux procps-ng libdnf5-plugin-actions rpm-build gcc gcc-c++ make openssl kmod elfutils-libelf-devel
        dnf config-manager setopt terra-nvidia.includepkgs=
        # That of a computer whose driver came from Terra.
        rpmkeys --import /etc/pki/rpm-gpg/RPM-GPG-KEY-terra$version-nvidia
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
    # The recipe of Terra, for an older source.
    prepare "older=$older source=$source"'
        fedora="$(rpm -E %fedora)"
        mkdir -p /root/new; cd /root/new
        dnf download --arch x86_64 "akmod-nvidia'"$suffix"'"
        (set +o pipefail; rpm2cpio ./*.rpm | cpio -idm --quiet)
        rpm -i usr/src/akmods/*.src.rpm; cd /root; rm -r /root/new
        specs=(/root/rpmbuild/SPECS/*.spec)
        sed -i "s/^Version:.*/Version: $older/; s/^Release:.*/Release: 1.fc$fedora/" "${specs[0]}"
        curl --fail --silent --show-error --location --output-dir /root/rpmbuild/SOURCES --remote-name "$source"
        rpmbuild -bs --quiet --define "_srcrpmdir /root/older" "${specs[0]}"
        rpmbuild -bb --quiet --nodeps --define "_rpmdir /root/older" "${specs[0]}"
        driver=nvidia-driver'"$suffix"' common=nvidia'"$suffix"'-kmod-common kmod=nvidia'"$suffix"'-kmod
        empty $driver "Requires: $common = 3:$older"
        empty $common "BuildArch: noarch" "Requires: $kmod = 3:$older" "Requires: $driver = 3:$older" \
            "Requires: nvidia-modprobe'"$suffix"'"
        # Its other packages: without them, DNF would mix both series.
        empty $driver-libs; empty $driver-cuda-libs; empty nvidia-modprobe'"$suffix"'
        case $driver in
            *-580xx) for part in cfg gpucomp ml; do empty libnvidia-$part-580xx; done ;;
            *) empty nvidia-driver-common; empty nvidia-driver-selinux ;;
        esac
        kmodgenca -a
        # Terra does not publish that one, which is empty.
        rm /root/older/*/kmod-nvidia*.rpm
        dnf install -y --setopt=tsflags=noscripts /root/older/*/*.rpm
        rpm -q akmod-nvidia'"$suffix"'-$older $driver-$older
        mv /root/older /root/older-packages; rm -r /root/rpmbuild
        for kernel in $(kernels); do
            akmods --kernels "$kernel"
            [[ $(modinfo -k "$kernel" -F version nvidia) == "$older" ]]
        done
        dnf clean packages'
}

# In a computer just made, or in one that was kept.
install_pixodrome() {
    podman exec "$container" mkdir -p /usr/libexec/pixodrome /usr/share/pixodrome
    podman cp "$programs/pixodrome-cli" "$container:/usr/bin/"
    podman cp "$programs/pixodrome-helper" "$container:/usr/libexec/pixodrome/"
    podman cp "$programs/pixodrome-transaction-check" "$container:/usr/libexec/pixodrome/"
    for script in driver-module module-build akmods-key update-needs check-updates dnf-plan; do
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
    # Not enough space for the build, where only it needs so much.
    prepare 'printf "%s\n" "#!/usr/bin/bash" "[[ \"\${*: -1}\" != /tmp ]] || { echo Avail; echo 1048576 tmpfs /tmp; exit; }" \
        "exec /usr/bin/df-real \"\$@\"" > /root/df; chmod +x /root/df
        mv /usr/bin/df /usr/bin/df-real; cp /root/df /usr/bin/df'
    apply 7 y
    shown "Not enough space on /tmp: 900.0 MiB needed, 1.0 MiB free, 899.0 MiB missing."
    ok "says that /tmp is too small"
    prepare 'mv /usr/bin/df-real /usr/bin/df'

    # A user who leaves in the middle of a build.
    expect "leaving ends the build at once, with its compilers and its files" '
        runuser -u alice -- env HOME=/home/alice XDG_CURRENT_DESKTOP=GNOME pixodrome-cli apply \
            > /root/output 2>&1 < <(echo y; exec sleep 900) &
        for _ in {1..900}; do ! pgrep -u akmods -x "cc1|cc1plus" > /dev/null || break; sleep 1; done
        cat /root/output; pgrep -u akmods -c
        pkill -KILL -x pixodrome-cli; SECONDS=0; helper_ended; echo "stopped after $SECONDS s"
        (( SECONDS < 60 )); no_build; nothing_waits'
}

# Starts the updates, then the computer without them. $1 prints the kernel in use then.
restart() {
    prepare "$1 > /root/next; cat /root/next | tee /etc/fake/running; [[ -s /etc/fake/running ]]"
    podman stop --time 10 "$container" >> "$work/log" 2>&1
    podman start "$container" >> "$work/log" 2>&1 || fail "the container does not start again"
    for _ in {1..900}; do
        [[ $(podman inspect --format '{{.State.Running}}' "$container") == true ]] || break
        sleep 1
    done
    [[ $(podman inspect --format '{{.State.Running}}' "$container") == false ]] || fail "the update does not restart the computer"
    podman start "$container" >> "$work/log" 2>&1
    prepare 'log_into_gnome; for _ in {1..600}; do [[ $(systemctl is-active akmods.service) == activating ]] || break; sleep 1; done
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
    apply 7 $'y\ny\nn'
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
    apply 7 $'y\ny\nn'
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

try() {
    prepare 'log_into_gnome
        ls /var/cache/akmods/nvidia*/ > /root/built-before'
    if [[ $name == current-held ]]; then hold_back; return; fi
    [[ $name != current-fedora ]] || leaves_nothing
    apply 7 $'y\ny\nn'
    shown "Building the NVIDIA driver. This can take several minutes. Do not turn off this computer."
    shown "Restarting."
    # The old kernels and their headers are only counted.
    not_shown "Remove these packages"
    expect "the update is armed, with one module for each kernel that stays, and no other file" '
        [[ $(readlink /system-update) == /usr/lib/sysimage/libdnf5/offline ]]
        ls -A "$work"; [[ $(ls -A "$work") == headers ]]
        [[ $(ls /lib/modules) == "$(kernels)" ]]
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
    podman run --detach --volume "$work/journal:/var/log/journal:Z" --systemd=always --cap-add=SYS_PTRACE \
        --label "pixodrome-run=$$" --volume "$run/cpuinfo:/proc/cpuinfo:ro,z" \
        --tmpfs /sys/bus/pci/devices:rw,notmpcopyup --name "$container" "$1" \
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
        echo "$version $flavour $suffix $older $source $(date +%F)"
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
    # All of them take about 20 GB.
    if (($(free_disk "$(podman info --format '{{.Store.GraphRoot}}')") < 20)) ||
        ! podman commit --quiet --change "LABEL pixodrome-day=$(date +%F)" "$container" "$kept" >> "$work/log" 2>&1; then
        echo "The computer is not kept: the next run will make it again"
    fi
    exec {lock}>&-
}

# One case for one version, in a subshell.
run_task() {
    version="${1% *}" name="${1#* }" SECONDS=0
    flavour="${name#*-}"
    [[ $name != current-held ]] || flavour=fedora
    suffix="" older=620.73.04
    source="$nvidia/NVIDIA-kernel-module-source/NVIDIA-kernel-module-source-$older.tar.xz"
    if [[ $name == 580xx-* ]]; then
        suffix=-580xx older=580.196.07
        source="$nvidia/Linux-x86_64/$older/NVIDIA-Linux-x86_64-$older.run"
    fi
    work="$run/$version-$name" container="pixodrome-nvidia-$$-$version-$name"
    mkdir -p "$work/journal"
    start_label
    trap clean EXIT
    trap 'exit 130' INT TERM
    library > "$work/lib.sh"
    start_computer
    install_pixodrome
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
remove_old_computers
set_bounds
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
