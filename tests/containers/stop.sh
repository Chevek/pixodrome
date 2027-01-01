#!/usr/bin/bash
# Builds the local RPM, then stops applications of a small harmless catalogue in
# every way, in rootless containers of Fedora 44 and 45 where systemd, logind and
# polkit really run. The step in progress must end, and the next one not start.
# It also applies a whole plan through a real SSH session, with and without a desktop installed.
# Needs the network, hence apart from the other tests.
#
#   tests/containers/stop.sh [44|45]...     default: both
#
# Never try this outside a container: it asks for the shutdown.
# shellcheck disable=SC2016  # expanded in the container
set -euo pipefail
here="$(cd "$(dirname "$0")/../.." && pwd)"
# shellcheck source=tests/containers/common.sh
. "$here/tests/containers/common.sh"
versions=("$@")
[[ $# -gt 0 ]] || versions=(44 45)

find_shortcuts
work="$(mktemp -d)" container="pixodrome-stop-$$"
clean() {
    podman rm --force --ignore --time 0 "$container" > /dev/null
    rm -rf "$work"
}
trap clean EXIT
trap 'exit 130' INT TERM

fail() {
    echo "FAIL Fedora $version: $1" >&2
    tail -n 60 "$work/log" >&2
    explain_inotify >&2
    exit 1
}
inside() { podman exec "$container" bash -euo pipefail -c "source /root/lib.sh; $1" >> "$work/log" 2>&1; }
expect() { if inside "$2"; then echo "ok   Fedora $version: $1"; else fail "not true: $1"; fi; }

cat > "$work/catalogue.toml" <<'END'
format = 1

[[modification]]
id = "slow"
mode = "auto"
title = "Slow Step"
windows = "None"
summary = "Takes a few seconds, then installs a package."
check = "rpm -q tree"
commands = '''
systemd-inhibit --list --no-legend --no-pager > /root/inhibitors 2>&1 || true
cat /proc/self/cgroup > /root/unit
touch /root/begun
sleep 3
dnf install -y tree
touch /root/ended
'''

[[modification]]
id = "next"
mode = "auto"
title = "Next Step"
windows = "None"
summary = "Must not start after a stop."
check = "test -e /next"
commands = "touch /next"
END

# For the plan by SSH.
cat > "$work/desktops.toml" <<'END'
format = 1

[[modification]]
id = "everywhere"
mode = "auto"
title = "For Every Desktop"
windows = "None"
summary = "Suits every computer."
check = "test -e /everywhere"
commands = "touch /everywhere"
takes_effect = "restart"
# It may ask for a key, but does not: only the warning comes.
check_pending = "false"
mok_request = "false"

[[modification]]
id = "gnome-only"
mode = "auto"
desktops = ["gnome"]
title = "For GNOME"
windows = "None"
summary = "Suits GNOME."
check = "test -e /gnome-only"
commands = "touch /gnome-only"
END

# Root has nothing to do there.
cat > "$work/session.toml" <<'END'
format = 1

[[modification]]
id = "slow"
mode = "auto"
title = "Slow Step"
windows = "None"
summary = "Takes a few seconds in the session."
check = "test -e ~/ended"
user_commands = '''
touch /tmp/begun
sleep 3
echo "still heard"
touch ~/ended
'''

[[modification]]
id = "next"
mode = "auto"
title = "Next Step"
windows = "None"
summary = "Must not start after a stop."
check = "test -e ~/next"
user_commands = "touch ~/next"
END

# In place of the one of Fedora: its transaction lasts long enough to be interrupted.
cat > "$work/tree.spec" <<'END'
Name: tree
Version: 99
Release: 1
Summary: Test
License: MIT
BuildArch: noarch
%description
Test
%install
mkdir -p %{buildroot}/usr/share/slow-tree
echo whole > %{buildroot}/usr/share/slow-tree/file
%pre
touch /root/in-transaction
sleep 5
%files
/usr/share/slow-tree
END

# terminal.py ACTION COMMAND...: the command in a terminal, and this action once
# the slow step has begun, or once the password is asked.
cat > "$work/terminal.py" <<'END'
import os, pty, select, signal, sys, termios, time

action, command = sys.argv[1], sys.argv[2:]
child, terminal = pty.fork()
if child == 0:
    # Wide enough for the lines not to be cut: their text is searched.
    termios.tcsetwinsize(0, (40, 200))
    os.execvp(command[0], command)
output, kept = b"", None

def give_up(missing):
    print(output.decode(errors="replace"))
    sys.exit(f"terminal.py: {missing}, see what was shown above")

# With its other side kept open, the terminal does not tell that the command has ended.
def has_ended():
    return kept is not None and os.waitid(os.P_PID, child, os.WEXITED | os.WNOHANG | os.WNOWAIT)

def read_until(done, seconds, missing):
    global output
    limit = time.monotonic() + seconds
    while not done():
        ended = has_ended()
        if not select.select([terminal], [], [], 0.1)[0]:
            if ended:
                give_up(f"the command has ended before ({ended.si_status}): {missing}")
            if time.monotonic() > limit:
                give_up(f"{missing} after {seconds} s")
            continue
        try:
            output += os.read(terminal, 4096)
        except OSError:  # the other side is closed
            break

if action == "ctrl-c-at-the-password":
    # Another side kept open: the state of the terminal can be read at the end.
    kept = os.open(os.ptsname(terminal), os.O_RDWR | os.O_NOCTTY)
    # Apart, as the search depends on the network.
    search = b"This can take a few minutes..."
    read_until(lambda: output.partition(search)[2].strip(), 180, "the search for updates does not end")
    read_until(lambda: b"Password:" in output, 30, "the password is not asked")
    time.sleep(0.5)
    assert not termios.tcgetattr(kept)[3] & termios.ECHO
    os.write(terminal, b"\x03")
    read_until(lambda: b"Nothing was changed.\r\n" in output, 30, "Ctrl+C is not followed by what was changed")
else:
    limit = time.monotonic() + 30
    while not os.path.exists("/root/begun"):
        if time.monotonic() > limit:
            read_until(lambda: False, 1, "the slow step does not begin")
            give_up("the command ended before the slow step")
        time.sleep(0.05)
    if action == "close":
        os.close(terminal)
    elif action == "kill":
        os.kill(child, signal.SIGKILL)
    else:  # twice, as an impatient user does
        os.write(terminal, b"\x03")
        time.sleep(0.5)
        os.write(terminal, b"\x03")
        read_until(lambda: False, 60, "the command does not end")
code = os.waitstatus_to_exitcode(os.waitpid(child, 0)[1])
if action == "ctrl-c-at-the-password":
    assert termios.tcgetattr(kept)[3] & termios.ECHO, "the terminal hides what is typed"
print(output.decode())
print("ended with", code)
END

cat > "$work/lib.sh" <<'END'
as_alice=(runuser -u alice -- env NO_COLOR=1 HOME=/home/alice XDG_CURRENT_DESKTOP=GNOME XDG_RUNTIME_DIR=/run/user/1000)
apply=("${as_alice[@]}" pixodrome-cli apply --yes)
by_ssh=(ssh -i /root/key -o StrictHostKeyChecking=no -o BatchMode=yes alice@localhost
    env NO_COLOR=1)
catalogue=/usr/share/pixodrome/modifications.toml
in_terminal() { timeout 300 python3 /root/terminal.py "$@" 2>&1 | tee /root/output; }
# pgrep only knows the first 15 characters of a name.
helper_ended() { for _ in {1..100}; do pgrep -x pixodrome-helpe > /dev/null || return 0; sleep 0.2; done; false; }
appears() { for _ in {1..300}; do ! test -e "$1" || return 0; sleep 0.1; done; false; }
begun() { appears /root/begun; }
again() { helper_ended; rm -f /root/{begun,ended,unit,in-transaction} /next; ! rpm -q tree || rpm -e tree; }
# "! command" would not end a script run with "bash -e".
refute() { if "$@"; then echo "succeeds: $*"; return 1; fi; }
# Applies the plan of desktops.toml by SSH, with only these desktops installed: yes, then no to the
# restart, which systemd would do without asking the applications.
apply_by_ssh() {
    local sessions=/usr/share/wayland-sessions name
    helper_ended; rm -rf /everywhere /gnome-only /run/pixodrome-restart.json $sessions; mkdir $sessions
    for name; do touch "$sessions/$name.desktop"; done
    printf 'y\nn\n' | "${by_ssh[@]}" pixodrome-cli apply > /root/output 2>&1 || { cat /root/output; return 1; }
    cat /root/output; tr -s '[:space:]' ' ' < /root/output > /root/sentences
    test -e /everywhere
    grep -F "all your applications will be closed at once, without asking you anything" /root/sentences
    refute grep -F "Restarting." /root/sentences
    grep -F "Warning: this session is remote, and this plan may ask to confirm a key." /root/sentences
}
inhibitors() { systemd-inhibit --list --no-legend --no-pager; }
finished_alone() {
    helper_ended
    cat /root/inhibitors
    grep -q "^Pixodrome .*shutdown:sleep:handle-lid-switch.* block" /root/inhibitors
    # Outside the session of alice, from wherever it was started.
    cat /root/unit; grep -E "/system[.]slice/pixodrome-helper-[0-9]+[.]scope$" /root/unit
    test -e /root/ended; rpm -q tree; refute test -e /next
    [[ -z $(inhibitors) ]]
}
END

try_version() {
    version="$1"
    : > "$work/log"
    wait_for_memory "Fedora $version" || fail "the memory is short"
    prepare_image "$version" "dnf upgrade -y --refresh
        dnf install -y $(requirements) systemd dbus-broker python3 procps-ng util-linux \
            openssh-server openssh-clients rpm-build" || fail "the image cannot be prepared"
    podman run --detach --rm --systemd=always --name "$container" "$image" \
        bash -c 'until test -e /root/ready; do sleep 0.2; done; exec /usr/sbin/init' >> "$work/log" 2>&1 ||
        fail "the container cannot start"
    podman cp "$rpm" "$container:/root/pixodrome.rpm"
    podman cp "$work/lib.sh" "$container:/root/lib.sh"
    podman cp "$work/terminal.py" "$container:/root/terminal.py"
    podman cp "$work/tree.spec" "$container:/root/tree.spec"
    podman cp "$work/desktops.toml" "$container:/root/desktops.toml"
    podman cp "$work/session.toml" "$container:/root/session.toml"
    # The unit of polkit has a sandbox that a rootless container cannot set up. Nothing is
    # applied before the updates of the system.
    inside 'dnf upgrade -y --refresh; dnf install -y /root/pixodrome.rpm systemd dbus-broker python3 procps-ng util-linux \
            openssh-server openssh-clients rpm-build
        rpmbuild -bb --quiet --define "_rpmdir /root/repo" /root/tree.spec
        useradd -G wheel alice; echo alice:the-password | chpasswd
        ssh-keygen -q -t ed25519 -N "" -f /root/key
        install -d -o alice -g alice -m 700 /home/alice/.ssh
        install -o alice -g alice -m 600 /root/key.pub /home/alice/.ssh/authorized_keys
        cat > /etc/systemd/system/polkit.service <<END
[Service]
Type=notify-reload
BusName=org.freedesktop.PolicyKit1
ExecStart=/usr/lib/polkit-1/polkitd --no-debug
User=polkitd
END
        cat > /etc/polkit-1/rules.d/00-test.rules <<END
polkit.addRule(function(action, subject) {
    if (action.id == "io.github.chevek.pixodrome.apply" && subject.user == "alice") return "yes";
});
END' || fail "the container cannot be prepared"
    podman cp "$work/catalogue.toml" "$container:/usr/share/pixodrome/modifications.toml"
    wait_for_inotify || fail "systemd cannot start"
    inside 'touch /root/ready
        for _ in {1..100}; do
            ! systemctl is-active systemd-logind || break; sleep 0.2
        done
        systemctl start polkit sshd user@1000' || fail "logind and polkit do not start"
    inotify_is_taken

    expect "Ctrl+C lets the step end, says so, and starts nothing else" '
        again; in_terminal ctrl-c "${apply[@]}"; finished_alone
        grep -F "Stopping: Slow Step is being finished, and nothing else will start." /root/output
        grep -F -- "- Slow Step (slow): applied" /root/output
        grep -F -- "- Next Step (next): not started" /root/output
        grep -x "ended with 8" /root/output'
    # The terminal sends Ctrl+C to the commands too, unless they are out of its reach.
    expect "so does Ctrl+C without root, which is not even started" '
        again; cp $catalogue /root/; cp /root/session.toml $catalogue; ln -s /tmp/begun /root/begun
        ls /var/log/pixodrome > /root/logs
        in_terminal ctrl-c "${apply[@]}"
        grep -F "Stopping: Slow Step is being finished, and nothing else will start." /root/output
        grep -F "still heard" /root/output
        grep -F -- "- Slow Step (slow): applied" /root/output
        grep -F -- "- Next Step (next): not started" /root/output
        grep -x "ended with 8" /root/output
        test -e /home/alice/ended; refute test -e /home/alice/next
        ls /var/log/pixodrome | diff /root/logs -
        "${apply[@]}" < /dev/null; test -e /home/alice/next
        ls /var/log/pixodrome | diff /root/logs -
        mv /root/modifications.toml $catalogue'
    expect "so does a terminal that closes" '
        again
        in_terminal close setpriv --reuid=alice --regid=alice --init-groups \
            env HOME=/home/alice XDG_CURRENT_DESKTOP=GNOME pixodrome-cli apply --yes
        grep -x "ended with -1" /root/output; finished_alone'
    # runuser, as su, keeps the signal for itself.
    expect "so does a terminal that closes without a signal" '
        again; in_terminal close "${apply[@]}"; finished_alone'
    expect "so does an interface that is killed" '
        again
        "${apply[@]}" > /root/output 2>&1 & begun
        pkill -KILL -x pixodrome-cli; refute test -e /root/ended; finished_alone'
    expect "so does a login session whose terminal closes" '
        again
        in_terminal close runuser -l alice -c "XDG_CURRENT_DESKTOP=GNOME pixodrome-cli apply --yes"
        finished_alone'
    expect "so does the end of a desktop session, with all its applications" '
        again
        "${as_alice[@]}" systemd-run --user -E XDG_CURRENT_DESKTOP=GNOME pixodrome-cli apply --yes
        begun; systemctl stop user@1000; refute pgrep -x pixodrome-cli; refute test -e /root/ended
        finished_alone; systemctl start user@1000'

    expect "so does a session by SSH that is ended by force in the middle of a transaction of DNF" '
        again; cp $catalogue /root/
        sed -i "s|dnf install -y tree|dnf install -y /root/repo/noarch/tree-99-1.noarch.rpm|" $catalogue
        "${by_ssh[@]}" pixodrome-cli apply --yes > /root/output 2>&1 & appears /root/in-transaction
        loginctl terminate-user alice; wait || true; cat /root/output
        refute pgrep -x pixodrome-cli; refute test -e /root/ended; refute rpm -q tree
        finished_alone; rpm -q tree-99; rpm -V tree
        mv /root/modifications.toml $catalogue'

    expect "by SSH, the plan is the one of the only desktop installed" '
        again; cp $catalogue /root/; cp /root/desktops.toml $catalogue
        "${by_ssh[@]}" env > /root/environment; refute grep XDG_CURRENT_DESKTOP /root/environment
        apply_by_ssh gnome; test -e /gnome-only; refute grep -F "You can still use Pixodrome here" /root/sentences'
    # sudo and su forget the variable of SSH: logind still knows.
    expect "by SSH, logind and SSH each tell that the session is remote, and nobody else" '
        remote="loginctl show-session auto --property=Remote --value"
        grep "^SSH_CONNECTION=." /root/environment
        [[ $("${by_ssh[@]}" $remote) == yes ]]
        refute grep yes <<< "$("${as_alice[@]}" $remote 2>&1)"
        rm /everywhere
        "${by_ssh[@]}" env -u SSH_CONNECTION pixodrome-cli apply --yes < /dev/null > /root/output 2>&1
        tr -s "[:space:]" " " < /root/output | grep -F "Warning: this session is remote"'
    # logind then reads and writes a file in place of the variable of the firmware. A restart would
    # end this container, and every case after this one.
    expect "by SSH, a request for the firmware that logind keeps prevents the restart" '
        firmware=/run/systemd/reboot-to-firmware-setup dropin=/run/systemd/system/systemd-logind.service.d
        mkdir -p $dropin; printf "[Service]\nEnvironment=SYSTEMD_REBOOT_TO_FIRMWARE_SETUP=1\n" > $dropin/test.conf
        systemctl daemon-reload; systemctl restart systemd-logind; touch $firmware
        printf "y\n" | "${by_ssh[@]}" pixodrome-cli apply --yes > /root/output 2>&1; tail -n 20 /root/output
        tr -s "[:space:]" " " < /root/output > /root/sentences
        grep -F "its next start would open the firmware settings" /root/sentences
        test -e $firmware
        # The command that it gives, without sudo.
        $(grep -oE "busctl call .* b false" /root/sentences); refute test -e $firmware
        rm -r $dropin; systemctl daemon-reload; systemctl restart systemd-logind'
    expect "by SSH without any desktop, it has what suits every computer, and says so" '
        apply_by_ssh; refute test -e /gnome-only
        grep -F "neither GNOME nor KDE Plasma is installed. You can still use Pixodrome here" /root/sentences'
    expect "by SSH with both, it asks to run Pixodrome in one of them" '
        apply_by_ssh gnome plasma; refute test -e /gnome-only
        grep -F "GNOME and KDE Plasma are both installed" /root/sentences
        rm -r /usr/share/wayland-sessions; mv /root/modifications.toml $catalogue'

    expect "a second application is refused, sleep and shutdown too, and the first one goes on" '
        again
        "${apply[@]}" > /root/first 2>&1 & begun
        code=0; "${apply[@]}" > /root/output 2>&1 || code=$?
        tail -n 2 /root/output; [[ $code == 7 ]]
        grep -F "Pixodrome is already changing this computer or preparing updates," /root/output
        refute "${as_alice[@]}" flock --nonblock /run/pixodrome.lock true
        refute systemctl poweroff --check-inhibitors=yes
        manager="org.freedesktop.login1 /org/freedesktop/login1 org.freedesktop.login1.Manager"
        refute "${as_alice[@]}" busctl call $manager PowerOff b false
        refute "${as_alice[@]}" busctl call $manager Suspend b false
        wait; cat /root/first; grep -F -- "- Next Step (next): applied" /root/first
        [[ -z $(inhibitors) ]]'
    expect "a helper that is killed no longer blocks sleep nor another application" '
        again
        "${apply[@]}" > /root/output 2>&1 & begun
        pkill -KILL -x pixodrome-helpe; wait || true
        grep -F "ended without a report" /root/output; sleep 0.5; [[ -z $(inhibitors) ]]
        flock --nonblock /run/pixodrome.lock true
        # Its step goes on alone, up to the first command that writes to it.
        for _ in {1..100}; do pgrep -f "^/usr/bin/bash -p -e -c" || break; sleep 0.2; done'
    expect "if it cannot leave the session, it warns and goes on" '
        again; mv /usr/bin/busctl /root/
        printf "#!/usr/bin/bash\necho no systemd >&2; exit 1\n" > /usr/bin/busctl
        chmod +x /usr/bin/busctl
        "${apply[@]}" > /root/output 2>&1; tail -n 40 /root/output
        grep -F "did not let Pixodrome run apart from your session (no systemd)" /root/output
        grep -F "do not log out and do not close this session" /root/output
        refute grep pixodrome-helper /root/unit
        grep -F -- "- Next Step (next): applied" /root/output
        mv -f /root/busctl /usr/bin/'
    expect "if sleep cannot be blocked, it warns and goes on" '
        again; mv /usr/bin/systemd-inhibit /root/
        printf "#!/usr/bin/bash\necho no lock >&2; exit 1\n" > /usr/bin/systemd-inhibit
        chmod +x /usr/bin/systemd-inhibit
        "${apply[@]}" > /root/output 2>&1; tail -n 40 /root/output
        grep -F "did not let Pixodrome block sleep and shutdown (no lock)" /root/output
        grep -F "do not put this computer to sleep, turn it off or close its lid" /root/output
        grep -F -- "- Next Step (next): applied" /root/output
        mv -f /root/systemd-inhibit /usr/bin/'
    expect "without logind, it warns and goes on too" '
        again; systemctl mask --runtime --now systemd-logind
        "${apply[@]}" > /root/output 2>&1; tail -n 40 /root/output
        grep -F "did not let Pixodrome block sleep and shutdown" /root/output
        grep -F -- "- Next Step (next): applied" /root/output
        systemctl unmask --runtime systemd-logind; systemctl start systemd-logind'
    expect "Ctrl+C at the password changes nothing, and gives the terminal back" '
        again; rm /etc/polkit-1/rules.d/00-test.rules; sleep 2
        in_terminal ctrl-c-at-the-password "${apply[@]}"
        grep -F "You did not give the password. Nothing was changed." /root/output
        grep -x "ended with 7" /root/output; refute test -e /root/begun'
    podman rm --force --time 0 "$container" > /dev/null
}

# The same package for both, as in package.sh.
"$here/packaging/build-rpm.sh" "$work/rpm"
rpm="$(echo "$work"/rpm/pixodrome-[0-9]*.x86_64.rpm)"
try_versions "${versions[@]}"
echo "ok   everything, $(date +%F)"
