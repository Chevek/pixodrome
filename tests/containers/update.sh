#!/usr/bin/bash
# Tries the preliminary update in rootless containers of Fedora 44 and 45: the programs of
# the package, started by the real pkexec, the real DNF, and the real start of systemd that
# installs what is armed. The packages are small ones made here. Needs the network, hence
# apart from the other tests.
#
#   tests/containers/update.sh [44|45]...     default: both
#
# Never try this outside a container: it arms an update for the next start.
# shellcheck disable=SC2016  # expanded in the container
set -euo pipefail
here="$(cd "$(dirname "$0")/../.." && pwd)"
# shellcheck source=tests/containers/common.sh
. "$here/tests/containers/common.sh"
image=registry.fedoraproject.org/fedora
all_versions=(44 45)
tools="dnf install -y --setopt=install_weak_deps=False systemd systemd-pam dbus-daemon polkit util-linux procps-ng \
    python3 rpm-build createrepo_c libdnf5-plugin-actions flatpak ostree fwupd fwupd-tests \
    dnf5daemon-server dnf5daemon-client"

ok() { echo "ok   Fedora $version: $1"; }
fail() {
    echo "FAIL Fedora $version: $1"
    tail -n 60 "$work/log" | sed 's/^/     /'
    explain_inotify
    exit 1
}
inside() { podman exec "$container" bash -euo pipefail -c "source /root/lib.sh; $1" >> "$work/log" 2>&1; }
prepare() { inside "$1" || fail "cannot prepare: $1"; }
expect() { if inside "$2"; then ok "$1"; else fail "not true: $1"; fi; }

# Runs apply in the session of alice with these answers, then these options, and expects this
# exit code.
apply() {
    local expected="$1" code=0
    podman exec --interactive --user alice --env XDG_CURRENT_DESKTOP=GNOME "$container" \
        pixodrome-cli apply "${@:3}" > "$work/output" 2>&1 <<< "$2" || code=$?
    cat "$work/output" >> "$work/log"
    [[ $code == "$expected" ]] || fail "apply ends with $code instead of $expected"
}
not_shown() { ! grep -qF -- "$1" "$work/output" || fail "shown: $1"; }
shown() { grep -qF -- "$1" "$work/output" || fail "not shown: $1"; }

library() {
    cat <<'END'
offline=/usr/lib/sysimage/libdnf5/offline
# "! command" would not end a script run with "bash -e".
refute() { if "$@"; then echo "succeeds: $*"; return 1; fi; }
make() {
    printf "%s\n" "Name: $1" "Version: $2" "Release: ${release:-1}" "Summary: Test" "License: MIT" "${@:3}" \
        "%description" "Test" "%files" > /root/one.spec
    rpmbuild -bb --quiet --target "$(uname -m)" --define "_rpmdir /srv/repo" /root/one.spec
    createrepo_c --quiet /srv/repo
}
state() { grep -hx 'status = .*' "$offline/offline-transaction-state.toml"; }
nothing_waits() { ls -l / "$offline"; [[ ! -L /system-update && -z $(ls "$offline") ]]; }
# pgrep only knows the first 15 characters of a name.
helper_ended() { for _ in {1..300}; do pgrep -x pixodrome-helpe > /dev/null || return 0; sleep 0.2; done; false; }
# The question that precedes the restart, or this other text.
prepared() { for _ in {1..300}; do ! grep -qF "${2:-Restart now to install them?}" "$1" || return 0; sleep 0.1; done; false; }
# Once logind answers.
start_polkit() {
    for _ in {1..300}; do busctl status org.freedesktop.login1 > /dev/null 2>&1 && break; sleep 0.2; done
    systemd-run --unit=polkitd-test /usr/lib/polkit-1/polkitd --no-debug
    for _ in {1..300}; do pkaction --action-id io.github.chevek.pixodrome.apply && return; sleep 0.2; done
    false
}
END
}

catalogue() {
    cat <<'END'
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
}

# The next start needs the second one, which fails until /able exists.
unfinished_catalogue() {
    cat <<'END'
format = 1

[[modification]]
id = "settings"
mode = "auto"
title = "Settings"
windows = "None"
summary = "Creates a file."
check = "test -e /settings"
takes_effect = "restart"
commands = "touch /settings"

[[modification]]
id = "kernel"
mode = "auto"
title = "Kernel"
windows = "None"
summary = "Creates a file, if it can."
check = "test -e /kernel"
takes_effect = "restart"
needed_to_start = true
commands = "[[ -e /able ]] && touch /kernel"
END
}

# Ctrl+C at the question that precedes the restart, in a terminal of alice.
interrupt() {
    cat <<'END'
import os, pty, signal

child, terminal = pty.fork()
if child == 0:
    os.initgroups("alice", 1000)
    os.setgid(1000)
    os.setuid(1000)
    os.environ.update(XDG_CURRENT_DESKTOP="GNOME", HOME="/home/alice", USER="alice", NO_COLOR="1")
    os.execvp("pixodrome-cli", ["pixodrome-cli", "apply"])
output, answered = b"", False
while True:
    try:
        output += os.read(terminal, 4096)
    except OSError:  # the other side is closed
        break
    if not answered and b"updates first? [y/N]" in output:
        answered = True
        os.write(terminal, b"y\n")
    if b"install them? [y/N]" in output:
        os.write(terminal, b"\x03")
        break
code = os.waitstatus_to_exitcode(os.waitpid(child, 0)[1])
print(output.decode())
assert code == -signal.SIGINT, code
END
}

# Flatpaks made here: two of the system, one of alice. The new version of one is damaged.
flatpaks() {
    prepare 'mkdir /srv/flatpaks; cd /srv/flatpaks; ostree init --mode=archive-z2 --repo=repo
        export_one() {
            rm -rf build; mkdir -p build/files build/usr build/export
            echo "$1 $2" | tee build/files/version > build/usr/version
            local kind=Application options=()
            [[ $1 != *.Platform ]] || { kind=Runtime; options=(--runtime --files=usr); }
            printf "%s\n" "[$kind]" "name=$1" "runtime=org.test.Platform/$(uname -m)/stable" \
                "sdk=org.test.Platform/$(uname -m)/stable" > build/metadata
            flatpak build-export "${options[@]}" repo build stable
        }
        for name in Platform Ours Broken Mine; do export_one "org.test.$name" 1; done
        flatpak build-update-repo repo
        flatpak remote-add --system --no-gpg-verify test /srv/flatpaks/repo
        flatpak install --system --noninteractive test org.test.Ours org.test.Broken
        chmod -R a+rX .
        runuser -u alice -- env HOME=/home/alice bash -ec "cd; flatpak remote-add --user --no-gpg-verify test /srv/flatpaks/repo
            flatpak install --user --noninteractive test org.test.Mine"
        for name in Ours Broken Mine; do export_one "org.test.$name" 2; done
        flatpak build-update-repo repo
        object="$(ostree --repo=repo ls -C "app/org.test.Broken/$(uname -m)/stable" /files/version | grep -oE "[0-9a-f]{64}")"
        rm "repo/objects/${object:0:2}/${object:2}.filez"
        chmod -R a+rX .
        echo TestDevices=true >> /etc/fwupd/fwupd.conf
        systemd-run --unit=fwupd-test /usr/libexec/fwupd/fwupd
        for _ in {1..150}; do ! fwupdmgr get-updates --json | grep -qF 1.2.4 || break; sleep 0.2; done'
    apply 7 $'y\nn'
    shown "firmware updates are waiting for these devices: Integrated Webcam™ (1.2.2 -> 1.2.4)."
    shown "Flatpak could not update these, or look for their updates: org.test.Broken."
    shown "The updates are cancelled. No system package was installed, but Flatpak applications may already be updated."
    expect "a Flatpak that fails holds back neither the others nor DNF, and firmware is only announced" '
        version() { cat "$1/app/$2/current/active/files/version"; }
        [[ $(version /var/lib/flatpak org.test.Ours) == *" 2" && $(version /var/lib/flatpak org.test.Broken) == *" 1" ]]
        [[ $(version /home/alice/.local/share/flatpak org.test.Mine) == *" 2" ]]
        [[ -z $(find /home/alice/.local/share/flatpak ! -user alice) ]]
        fwupdmgr get-devices --json | grep -F "\"1.2.2\""; nothing_waits'
    prepare 'mv /srv/flatpaks/repo /srv/flatpaks/away'
    apply 7 $'y\nn'
    shown "look for their updates: org.test.Broken, org.test.Mine, org.test.Ours, org.test.Platform."
    prepare 'systemctl stop fwupd-test
        flatpak uninstall --system --all --noninteractive
        runuser -u alice -- env HOME=/home/alice flatpak uninstall --user --all --noninteractive
        dnf remove -y fwupd'
    apply 7 $'y\nn'
    shown "The updates are cancelled. Nothing was installed."
    if grep -qE "Flatpak|firmware updates" "$work/output"; then fail "says something without a Flatpak nor fwupd"; fi
    ok "nothing is said without a Flatpak nor fwupd"
}

# An application left unfinished what the next start needs, then updates came out.
unfinished() {
    local first="your changes come first" why="an earlier application did not finish this, and the next start may depend on it: kernel."
    local link=/var/lib/PackageKit/prepared-update
    podman cp "$work/unfinished.toml" "$container:/usr/share/pixodrome/modifications.toml"
    prepare 'mkdir /root/later; mv /srv/repo/*/app-2-*.rpm /root/later/; createrepo_c --quiet /srv/repo'
    apply 8 "" --yes
    shown "Better not restart yet: kernel is not done"
    prepare 'mv /root/later/*.rpm "/srv/repo/$(uname -m)/"; createrepo_c --quiet /srv/repo
        grep -F "\"unfinished\":[\"kernel\"]" /run/pixodrome-restart.json; ls /var/log/pixodrome > /root/logs'

    apply 10 "" --yes
    shown "system updates are waiting, but $why"
    shown "Run this command without --yes: this time, $first."
    # Another reason to apply than the kernel.
    prepare "rm /settings"
    apply 7 $'y\ny' --refuse kernel
    shown "$why"
    shown "this plan does not apply it again"
    prepare "mkdir -p /var/lib/PackageKit; ln -s $link /system-update"
    apply 7 $'y\ny'
    shown "by Discover or another tool that uses PackageKit, but $why"
    shown "To cancel it, use the tool that scheduled it."
    expect "what the next start needs is unfinished: nothing is proposed, and nothing changes" "
        [[ \$(readlink /system-update) == $link && ! -e /kernel && ! -e /var/tmp/restarts ]]
        ls /var/log/pixodrome | diff /root/logs -; rm /system-update; nothing_waits"

    prepare "touch /able"
    apply 0 $'y\ny'
    shown "This time, $first, without the updates."
    not_shown "Install the system updates first?"
    shown "Restarting."
    expect "it is finished before the updates, then the computer restarts without them" '
        [[ -e /kernel && $(< /var/tmp/restarts) == reboot ]]; rpm -q app-1; nothing_waits
        grep -F "\"unfinished\":[]" /run/pixodrome-restart.json
        rm /var/tmp/restarts /run/pixodrome-restart.json'
    podman cp "$work/catalogue.toml" "$container:/usr/share/pixodrome/modifications.toml"
}

# As a computer that restarts. The container stops by itself after an update.
restart() {
    podman stop --time 10 "$container" >> "$work/log" 2>&1
    podman start "$container" >> "$work/log" 2>&1 || fail "the container does not start again"
}

# The start installs what is armed, then asks for another one, whatever happened.
# A container has the identifier of the start of its host, which does not change.
restart_twice() {
    prepare 'sed -i "s/\"boot_id\":\"[^\"]*\"/\"boot_id\":\"an-earlier-start\"/" /var/lib/pixodrome/update.json
        grep an-earlier-start /var/lib/pixodrome/update.json
        [[ $(stat --format=%a /var/lib/pixodrome/update.json) == 644 ]]'
    restart
    for _ in {1..60}; do
        [[ $(podman inspect --format '{{.State.Running}}' "$container") == true ]] || break
        sleep 1
    done
    [[ $(podman inspect --format '{{.State.Running}}' "$container") == false ]] || fail "the update does not restart the computer"
    podman start "$container" >> "$work/log" 2>&1
}

try() {
    local bytes
    prepare "$tools
        ln -s /dev/null /etc/systemd/system/polkit.service
        useradd --groups systemd-journal alice
        mkdir -p /usr/libexec/pixodrome /usr/share/pixodrome /srv/repo /srv/repos /etc/dnf/libdnf5.conf.d
        install -d -m 700 /var/log/pixodrome
        make app 1; make old-name 1; make stuck 1; dnf install -y /srv/repo/*/*.rpm
        make app 2 %pre '[ ! -e /fails ]'
        # Announced without end, as DNF cannot install it.
        make stuck 2 'Requires: absent'
        mkdir /srv/updates; createrepo_c --quiet /srv/updates
        for repo in fedora:repo updates:updates; do
            printf '%s\n' \"[\${repo%:*}]\" 'name=Test' \"baseurl=file:///srv/\${repo#*:}\" 'gpgcheck=0'
        done > /srv/repos/fedora.repo
        # Its own file asks DNF to fail without it.
        printf '%s\n' '[third]' 'name=Third' 'baseurl=file:///srv/third' 'gpgcheck=0' \
            'skip_if_unavailable=0' > /root/third.repo
        printf '[main]\nreposdir=/srv/repos\n' > /etc/dnf/libdnf5.conf.d/90-tests.conf"
    podman cp "$programs/pixodrome-cli" "$container:/usr/bin/"
    podman cp "$programs/pixodrome-helper" "$container:/usr/libexec/pixodrome/"
    podman cp "$programs/pixodrome-transaction-check" "$container:/usr/libexec/pixodrome/"
    for script in update-needs check-updates dnf-plan; do
        podman cp "$here/system/pixodrome-$script" "$container:/usr/libexec/pixodrome/"
    done
    podman cp "$here/packaging/pixodrome.actions" "$container:/etc/dnf/libdnf5-plugins/actions.d/"
    podman cp "$here/packaging/io.github.chevek.pixodrome.policy" "$container:/usr/share/polkit-1/actions/"
    podman cp "$work/catalogue.toml" "$container:/usr/share/pixodrome/modifications.toml"
    podman cp "$work/interrupt.py" "$container:/root/interrupt.py"
    wait_for_inotify || fail "systemd cannot start"
    # Only the request to restart is noted instead of done.
    prepare 'cat > /etc/polkit-1/rules.d/00-test.rules <<END
polkit.addRule(function(action, subject) {
    if (action.id == "io.github.chevek.pixodrome.apply" && subject.user == "alice") return "yes";
});
END
        mv /usr/bin/systemctl /usr/bin/systemctl-real
        printf "%s\n" "#!/usr/bin/bash" "[[ \${1-} != reboot ]] || { echo \"\$*\" >> /var/tmp/restarts; exit; }" \
            "exec /usr/bin/systemctl-real \"\$@\"" > /usr/bin/systemctl
        chmod +x /usr/bin/systemctl
        rpm -q dnf5 systemd; touch /ready; for _ in {1..600}; do [[ $(< /proc/1/comm) != systemd ]] || exit 0; sleep 0.1; done
        exit 1'
    prepare start_polkit
    inotify_is_taken

    # Whether updates wait, before any password.
    prepare "cp /root/third.repo /srv/repos/; mv /srv/updates /srv/away"
    apply 7 n
    shown "do not answer: updates."
    apply 10 "" --yes
    prepare "mv /srv/away /srv/updates"
    apply 10 "" --yes
    shown "system updates are waiting, and must be installed first."
    shown "may not be up to date: third."
    expect "neither unknown updates nor --yes start the helper" "[[ -z \$(ls /var/log/pixodrome) && ! -e /change ]]"
    prepare "rm /srv/repos/third.repo"

    # Without lists of her own, alice would get those of root, from before the update.
    prepare "mkdir /root/away; mv /srv/repo/*/app-2-*.rpm /root/away/; createrepo_c --quiet /srv/repo
        dnf makecache --refresh; sleep 1; mv /root/away/* /srv/repo/\$(uname -m)/; createrepo_c --quiet /srv/repo
        rm -rf /home/alice/.cache/libdnf5"
    apply 10 "" --yes
    shown "system updates are waiting, and must be installed first."
    ok "the first search of a user does not trust the old lists of root"
    prepare "rm -rf /var/cache/libdnf5"

    # The new kernel would take more than what is left on /boot, a small disk of its own.
    prepare 'kernel="Provides: installonlypkg(kernel)"
        make kernel-core 1 "$kernel"; dnf install -y kernel-core; make kernel-core 2 "$kernel"
        mkdir -p "/lib/modules/1-1.$(uname -m)"
        head -c 12M /dev/zero > "/boot/vmlinuz-1-1.$(uname -m)"'
    apply 7 $'y\ny'
    shown "Not enough space on /boot: 13.2 MiB needed, 8.0 MiB free, 5.2 MiB missing."
    ! grep -qF "Install the system updates first?" "$work/output" || fail "the updates are proposed without space"
    expect "without space on /boot, nothing is downloaded" "[[ ! -L /system-update && ! -e \$offline && ! -e /var/lib/dnf/offline ]]"
    prepare 'dnf remove -y kernel-core; rm -r /srv/repo/*/kernel-core-*.rpm /lib/modules/1-1.* /boot/vmlinuz-1-1.*
        createrepo_c --quiet /srv/repo'

    # Refused before the restart, in every way.
    apply 7 $'y\nn'
    # The size of the file, and what DNF itself says when it prepares it.
    bytes="$(podman exec "$container" bash -c 'stat --format=%s /srv/repo/*/app-2-1.*.rpm')"
    shown "To download: $(awk -v bytes="$bytes" 'BEGIN { printf "%.1f", bytes / 1024 }') KiB."
    shown "Total size of inbound packages is $(awk -v bytes="$bytes" 'BEGIN { printf "%.0f", bytes / 1024 }') KiB."
    ok "the size shown before is that of the real DNF"
    shown "1 package to update, 0 to install, none to remove"
    shown "The updates are cancelled. Nothing was installed."
    expect "a refusal leaves nothing prepared" "nothing_waits; [[ ! -e /var/tmp/restarts ]]"
    expect "neither does an interface that is killed at the question" '
        runuser -u alice -- env HOME=/home/alice XDG_CURRENT_DESKTOP=GNOME pixodrome-cli apply \
            > /root/output 2>&1 < <(echo y; exec sleep 60) &
        prepared /root/output
        [[ $(state) == "status = \"download-complete\"" && ! -L /system-update ]]
        grep -E "/system[.]slice/pixodrome-helper-[0-9]+[.]scope$" "/proc/$(pgrep -x pixodrome-helpe)/cgroup"
        # Sleep and shutdown are not blocked while the user thinks.
        [[ -z $(systemd-inhibit --list --no-legend --no-pager) ]]
        pkill -KILL -x pixodrome-cli; helper_ended; nothing_waits'
    expect "nor Ctrl+C at the question" "python3 /root/interrupt.py; helper_ended; nothing_waits"
    restart
    sleep 5
    expect "a start after that installs nothing" "rpm -q app-1; start_polkit"

    flatpaks
    unfinished

    # The answer is about what was shown, and not about what another dnf prepared since.
    expect "what another dnf prepares meanwhile is cancelled and asked again" '
        mkfifo /root/answers
        runuser -u alice -- env HOME=/home/alice XDG_CURRENT_DESKTOP=GNOME pixodrome-cli apply \
            > /root/output 2>&1 < /root/answers &
        exec 3> /root/answers
        echo y >&3; prepared /root/output
        # As talkative in the journal as dracut for a kernel, after the failure of the other one.
        make new-name 1 "Obsoletes: old-name" %pre "echo a success" %posttrans "for i in {1..40}; do logger line \$i; done"
        dnf upgrade --offline --refresh -y
        echo y >&3; prepared /root/output "Remove these packages, and restart now"
        grep -F "what was prepared has changed before your answer" /root/output
        [[ $(state) == "status = \"download-complete\"" && ! -L /system-update ]]
        echo n >&3; exec 3>&-; helper_ended; cat /root/output; nothing_waits; rm /root/answers'
    expect "so is a preparation that an installation makes useless" '
        make other 1; mkfifo /root/answers
        runuser -u alice -- env HOME=/home/alice XDG_CURRENT_DESKTOP=GNOME pixodrome-cli apply \
            > /root/output 2>&1 < /root/answers &
        exec 3> /root/answers
        echo y >&3; prepared /root/output "Remove these packages, and restart now"
        dnf install -y --refresh other
        echo y >&3; prepared /root/output "what was prepared has changed before your answer"
        exec 3>&-; helper_ended; cat /root/output; nothing_waits'

    # A package that takes the place of another one.
    apply 7 $'y\nn'
    shown "- remove old-name.$(uname -m) 1-1 (another package takes its place)"
    shown "Remove these packages, and restart now to install the updates?"
    shown "The updates are cancelled. Nothing was installed."
    expect "a package replaced by another one can be refused" "nothing_waits; rpm -q old-name"

    # The containers have the kernel of the computer. That of another system has no such name.
    if [[ $(uname -r) =~ ^([^-]+)-([^-]+)\.$(uname -m)$ ]]; then
        prepare "release='${BASH_REMATCH[2]}' make kernel-core '${BASH_REMATCH[1]}' 'Provides: installonlypkg(kernel)'
            dnf install -y --refresh kernel-core; make new-kernel 1 'Obsoletes: kernel-core'"
        apply 7 $'y\ny'
        shown "The updates failed: DNF was blocked, as it would have removed the kernel in use, or the one that starts by default: kernel-core."
        expect "the kernel in use blocks the updates" "nothing_waits; rpm -q kernel-core"
        prepare "rm /srv/repo/*/new-kernel-*.rpm; createrepo_c --quiet /srv/repo"
    fi

    # Discover was first: seen before anything, even the search.
    link=/var/lib/PackageKit/prepared-update
    prepare "mkdir -p /var/lib/PackageKit; ln -s $link /system-update; ls /var/log/pixodrome > /root/logs"
    apply 7 $'n\ny\ny'
    shown "an update is already scheduled for the next restart, by Discover"
    shown "Restart now to install it?"
    not_shown "Looking for system updates"
    apply 10 "" --yes
    apply 7 $'y\nn'
    shown "Restarting."
    expect "the update of Discover stays, and nothing else is prepared" "
        [[ \$(readlink /system-update) == $link && -z \$(ls \$offline) ]]
        ls /var/log/pixodrome | diff /root/logs -; rm /system-update /var/tmp/restarts"

    # It comes during the question. DNF would remove its link with what it prepared itself.
    expect "an update of Discover that comes later is not taken for ours, and stays" "
        mkfifo /root/late
        runuser -u alice -- env HOME=/home/alice XDG_CURRENT_DESKTOP=GNOME pixodrome-cli apply \\
            > /root/output 2>&1 < /root/late &
        exec 3> /root/late
        echo y >&3; prepared /root/output 'Remove these packages, and restart now'
        ln -s $link /system-update
        echo y >&3; exec 3>&-; helper_ended; sleep 1; cat /root/output; rm /root/late
        grep -F 'The updates failed: the next restart would not install them.' /root/output
        [[ \$(readlink /system-update) == $link && -z \$(ls \$offline) && ! -e /var/tmp/restarts ]]
        rm /system-update"

    # Another version of Fedora is kept where the updates are.
    prepare "dnf system-upgrade download --releasever=$((version + 1)) -y
        DNF_SYSTEM_UPGRADE_NO_REBOOT=1 dnf offline reboot -y; cat \$offline/*.toml"
    apply 7 n
    shown "the change to another version of Fedora is already scheduled for the next restart"
    expect "an armed change of version of Fedora stays" '
        [[ $(readlink /system-update) == "$offline" && $(state) == "status = \"ready\"" ]]
        grep -F "system-upgrade" $offline/*.toml; dnf offline clean; nothing_waits'

    # The service that GNOME Software uses. It arms at once.
    expect "GNOME Software prepares its updates" '
        dnf5daemon-client --assumeyes upgrade --offline app; ls -l /; cat $offline/*.toml
        [[ $(readlink /system-update) == "$offline" ]]; refute grep -F "dnf upgrade --offline" $offline/*.toml'
    apply 7 $'y\nn'
    not_shown "already scheduled"
    shown "Remove these packages, and restart now"
    expect "ours takes its place, and a refusal leaves nothing" "nothing_waits"

    # A change that DNF did not make itself: only the start can tell, and refuses the update.
    apply 7 $'y\ny'
    shown "Restarting."
    prepare "rpm -e other; rm /var/tmp/restarts"
    restart_twice
    expect "a package removed after the preparation prevents the updates" "start_polkit; rpm -q app-1; ls -l / \$offline"
    apply 10 "" --yes
    shown " were not installed by the restart: "

    # A failure in the middle of the start.
    prepare "touch /fails; cp /root/third.repo /srv/repos/"
    apply 7 $'y\ny'
    shown "Restarting."
    restart_twice
    expect "a failure of the start leaves the old version" "start_polkit; rpm -q app-1; rm /fails /var/tmp/restarts
        [[ ! -L /system-update && \$(state) == 'status = \"transaction-incomplete\"' ]]"
    apply 10 "" --yes
    shown " failed during the restart."
    shown "| >>> Error in %pre scriptlet: app-"
    not_shown "a success"
    shown "| Transaction failed"
    not_shown "| dnf5-offline-transaction.service"

    # Accepted: the choices are kept.
    apply 7 $'y\ny'
    shown "Removing what was prepared"
    shown "Your choices are saved for 30 days."
    shown "Restarting."
    expect "the update is armed, and the restart asked for" '
        [[ $(readlink /system-update) == "$offline" && $(state) == "status = \"ready\"" ]]
        [[ $(< /var/tmp/restarts) == reboot ]]; rpm -q app-1; ls -l /var/log/pixodrome'
    restart_twice
    expect "the start installs it with the replacement, then restarts" '
        rpm -q app-2 new-name; refute rpm -q old-name; nothing_waits; dnf history list | tee /dev/stderr | grep -F "dnf upgrade --offline"
        start_polkit'

    # Ours is less than 24 hours old, so nothing takes the place of that of GNOME Software.
    expect "GNOME Software prepares newer updates" '
        # It needs every repository, and one is down here. It copies the lists of packages of DNF.
        mv /srv/repos/third.repo /srv/; make app 3; systemctl stop dnf5daemon-server
        dnf clean all; rm -r /var/cache/dnf5daemon-server
        dnf5daemon-client --assumeyes upgrade --offline app
        [[ $(readlink /system-update) == "$offline" && $(state) == "status = \"ready\"" ]]'
    apply 10 "" --yes
    shown "an update is already scheduled for the next restart, by GNOME Software"
    apply 7 $'n\ny'
    shown "Restart now to install it?"
    expect "an application does not cancel them" '
        [[ $(readlink /system-update) == "$offline" && $(state) == "status = \"ready\"" && ! -e /change ]]
        dnf offline clean; nothing_waits; rm /srv/repo/*/app-3-*.rpm; createrepo_c --quiet /srv/repo
        mv /srv/third.repo /srv/repos/'

    apply 0 y
    shown " are installed."
    # Neither the one that cannot be installed, nor the repository that is down.
    not_shown "updates are waiting"
    not_shown "came out since"
    expect "then the application follows, even if a package stays announced" "test -e /change"
}

# ───────────────────────────────── The runs ──────────────────────────────────

versions=()
for argument in "$@"; do
    [[ " ${all_versions[*]} " == *" $argument "* ]] || { echo "Not a version (${all_versions[*]}): $argument" >&2; exit 2; }
    versions+=("$argument")
done
[[ ${#versions[@]} -gt 0 ]] || versions=("${all_versions[@]}")
[[ $EUID -ne 0 ]] || { echo "Not as root: the containers must be rootless." >&2; exit 2; }

cargo build --locked --quiet --manifest-path "$here/Cargo.toml" --package pixodrome-application \
    --package pixodrome-cli --target-dir "$here/target"
programs="$here/target/debug"

# Only what this script created.
clean() {
    podman rm --force --ignore --time 0 "$container" > /dev/null
    [[ -z $pulled ]] || podman rmi --ignore "$pulled" > /dev/null || true
    rm -rf "$work"
}

# One version, in a subshell.
try_version() {
    version="$1" pulled=""
    work="$(mktemp -d)" container="pixodrome-update-$$-$version"
    trap clean EXIT
    trap 'exit 130' INT TERM
    library > "$work/lib.sh"
    catalogue > "$work/catalogue.toml"
    unfinished_catalogue > "$work/unfinished.toml"
    interrupt > "$work/interrupt.py"
    if ! podman image exists "$image:$version"; then
        podman pull --quiet "$image:$version" > /dev/null
        pulled="$image:$version"
    fi
    # systemd takes over once everything is installed.
    # Podman would empty the journal at each start.
    mkdir "$work/journal"
    wait_for_memory "Fedora $version" || fail "the memory is short"
    prepare_image "$version" "$tools" || fail "the image cannot be prepared"
    podman run --detach --volume "$work/journal:/var/log/journal:Z" --systemd=always --tmpfs /boot:size=20M --name "$container" "$image" \
        bash -c 'until [[ -e /ready ]]; do sleep 0.1; done; exec /sbin/init' > "$work/log" 2>&1 ||
        fail "the container cannot start"
    podman cp "$work/lib.sh" "$container:/root/lib.sh"
    try
}

workers=() status=0
trap 'kill "${workers[@]}" 2> /dev/null || true; wait' INT TERM
for version in "${versions[@]}"; do
    try_version "$version" &
    workers+=($!)
done
for worker in "${workers[@]}"; do wait "$worker" || status=1; done
[[ $status -eq 0 ]] || exit 1
echo "ok   everything, $(date +%F)"
