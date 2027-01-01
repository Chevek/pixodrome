#!/usr/bin/bash
# Builds the local RPM, then accepts the restart that "pixodrome-cli apply" proposes through a real
# SSH session, next to real sessions of GNOME and KDE Plasma without a screen: open, closed, or of
# another user. In rootless containers of Fedora 44 and 45, which really restart: they stop, and
# are started again. Needs the network, hence apart from the other tests.
#
#   tests/containers/restart.sh [44|45]...     default: both
#
# Never try this outside a container: it restarts it.
# shellcheck disable=SC2016  # expanded in the container
set -euo pipefail
here="$(cd "$(dirname "$0")/../.." && pwd)"
# shellcheck source=tests/containers/common.sh
. "$here/tests/containers/common.sh"
versions=("$@")
[[ $# -gt 0 ]] || versions=(44 45)

find_shortcuts
work="$(mktemp -d)" container="pixodrome-restart-$$"
clean() {
    podman rm --force --ignore --time 0 "$container" > /dev/null
    rm -rf "$work"
}
trap clean EXIT
trap 'exit 130' INT TERM

fail() {
    echo "FAIL Fedora $version: $1" >&2
    tail -n 80 "$work/log" >&2
    explain_inotify >&2
    exit 1
}
ok() { echo "ok   Fedora $version: $1"; }
inside() { podman exec "$container" bash -euo pipefail -c "source /root/lib.sh; $1" >> "$work/log" 2>&1; }
expect() { if inside "$2"; then ok "$1"; else fail "not true: $1"; fi; }

# Starts the container, for the first time or after a restart.
start() {
    wait_for_inotify 60 || fail "systemd cannot start"
    podman start "$container" >> "$work/log" 2>&1 || fail "the container cannot start"
    inside 'for _ in {1..100}; do ! systemctl is-active systemd-logind || break; sleep 0.2; done
        systemctl start polkit sshd' || fail "logind and polkit do not start"
    inotify_is_taken
}
# Runs these commands, which must restart the container within a minute and a half.
expect_restart() {
    # Their end is lost with the container.
    inside "$2" || true
    timeout 90 podman wait "$container" >> "$work/log" || fail "no restart: $1"
    podman cp "$container:/root/output" "$work/output"
    cat "$work/output" >> "$work/log"
    ok "$1"
}
shown() { tr -s '[:space:]' ' ' < "$work/output" | grep -qF -- "$1" || fail "not shown: $1"; }

cat > "$work/catalogue.toml" <<'END'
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
END

# terminal.py [TEXT=ANSWER]...: applies the plan as alice, in a terminal by SSH, and gives each
# answer once its text is there.
cat > "$work/terminal.py" <<'END'
import os, pty, select, sys, termios, time

answers = [answer.split("=", 1) for answer in sys.argv[1:]]
child, terminal = pty.fork()
if child == 0:
    # Wide enough for the lines not to be cut: their text is searched.
    termios.tcsetwinsize(0, (40, 400))
    os.execvp("ssh", ["ssh", "-tt", "-i", "/root/key", "-o", "StrictHostKeyChecking=no",
        "alice@localhost", "NO_COLOR=1 pixodrome-cli apply --yes"])
output, limit = b"", time.monotonic() + 240
while time.monotonic() < limit:
    if not select.select([terminal], [], [], 0.2)[0]:
        continue
    try:
        read = os.read(terminal, 4096)
    except OSError:  # the other side is closed
        sys.exit(0)
    os.write(1, read)
    output += read
    if answers and answers[0][0].encode() in output:
        output = b""
        time.sleep(0.5)
        os.write(terminal, answers.pop(0)[1].encode() + b"\n")
sys.exit("terminal.py: the command does not end")
END

# Presses Escape on the screen of GNOME.
cat > "$work/escape.js" <<'END'
const { Gio, GLib } = imports.gi;
const NAME = 'org.gnome.Mutter.RemoteDesktop';
const call = (path, name, method, args) =>
    Gio.DBus.session.call_sync(NAME, path, name, method, args, null, 0, -1, null);
const [session] = call('/org/gnome/Mutter/RemoteDesktop', NAME, 'CreateSession', null).deepUnpack();
call(session, `${NAME}.Session`, 'Start', null);
for (const isPressed of [true, false]) {
    call(session, `${NAME}.Session`, 'NotifyKeyboardKeysym',
        new GLib.Variant('(ub)', [0xff1b, isPressed]));
}
END

cat > "$work/lib.sh" <<'END'
by_ssh() { ssh -i /root/key -o StrictHostKeyChecking=no -o BatchMode=yes alice@localhost "$@"; }
apply() {
    rm -rf /everywhere /run/pixodrome-restart.json
    # tee writes it before the container stops.
    python3 /root/terminal.py "$@" | tee /root/output
    tr -s '[:space:]' ' ' < /root/output > /root/sentences
}
shown() { grep -F -- "$1" /root/sentences; }
# "! command" would not end a script run with "bash -e".
refute() { if "$@"; then echo "succeeds: $*"; return 1; fi; }
eventually() { for _ in {1..150}; do ! "$@" > /dev/null 2>&1 || return 0; sleep 0.2; done; echo "never: $*"; return 1; }
is_on_bus() { runuser -u "$1" -- env "XDG_RUNTIME_DIR=/run/user/$(id -u "$1")" busctl --user status "$2"; }
# Opens a graphical session of this user, as the login screen does: log_in USER GNOME|KDE.
log_in() {
    local program=gnome-session name=org.gnome.Shell
    [[ $2 == GNOME ]] || { program=startplasma-wayland; name=org.kde.plasmashell; }
    systemd-run --unit="session-of-$1" --collect --property=PAMName=login --property="User=$1" \
        --setenv=XDG_SESSION_TYPE=wayland --setenv=XDG_SESSION_CLASS=user --setenv=XDG_SEAT=seat0 \
        --setenv="XDG_CURRENT_DESKTOP=$2" "$program"
    eventually is_on_bus "$1" "$name"
}
logged_out() { refute systemctl is-active session-of-alice && refute is_on_bus alice "$1"; }
END

try_version() {
    version="$1"
    : > "$work/log"
    wait_for_memory "Fedora $version" || fail "the memory is short"
    local packages
    packages="$(requirements) systemd systemd-pam dbus-broker python3 procps-ng util-linux libcap \
        openssh-server openssh-clients gnome-session gnome-shell gjs plasma-workspace kwin mesa-dri-drivers"
    prepare_image "$version" "dnf upgrade -y --refresh
        dnf install -y --setopt=install_weak_deps=False $packages" || fail "the image cannot be prepared"
    podman create --systemd=always --name "$container" "$image" \
        bash -c 'test -e /root/ready || exec sleep infinity; exec /usr/sbin/init' >> "$work/log" 2>&1 ||
        fail "the container cannot be created"
    podman start "$container" >> "$work/log"
    podman cp "$rpm" "$container:/root/pixodrome.rpm"
    podman cp "$work/lib.sh" "$container:/root/lib.sh"
    podman cp "$work/terminal.py" "$container:/root/terminal.py"
    podman cp "$work/escape.js" "$container:/usr/share/escape.js"
    # The unit of polkit has a sandbox that a rootless container cannot set up, and the capability of
    # KWin cannot be given there. Nothing is applied before the updates of the system.
    inside "dnf upgrade -y --refresh
        dnf install -y --setopt=install_weak_deps=False $packages /root/pixodrome.rpm
        setcap -r /usr/bin/kwin_wayland || true" || fail "the packages cannot be installed"
    inside 'useradd -G wheel alice; useradd bob; echo alice:the-password | chpasswd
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
    if (action.id == "io.github.chevek.pixodrome.apply") return "yes";
});
END
        # Without a screen.
        units=/etc/systemd/user
        mkdir -p $units/org.gnome.Shell@.service.d $units/plasma-kwin_wayland.service.d
        printf "[Service]\nExecStart=\nExecStart=%s\nOOMScoreAdjust=\n" \
            "/usr/bin/gnome-shell --headless --virtual-monitor 1280x720" > $units/org.gnome.Shell@.service.d/test.conf
        printf "[Service]\nExecStart=\nExecStart=%s\n" \
            "/usr/bin/kwin_wayland_wrapper --virtual --width 1280 --height 720" > $units/plasma-kwin_wayland.service.d/test.conf
        systemctl set-default multi-user.target
        touch /root/ready' || fail "the container cannot be prepared"
    podman cp "$work/catalogue.toml" "$container:/usr/share/pixodrome/modifications.toml"
    podman stop --time 0 "$container" >> "$work/log" 2>&1
    start

    expect "by SSH, the desktop of another user is not asked, and a wrong password prevents the restart" '
        log_in bob GNOME
        apply "[y/N]:=y" "Password:=wrong"
        shown "Save your work before restarting: all your applications will be closed at once"
        shown "Password:"; shown "The computer did not restart (Call to Reboot failed: Access denied)."
        systemctl is-active session-of-bob; systemctl stop session-of-bob'
    # A session by SSH stays open meanwhile, and the bus of alice with it.
    expect "by SSH, the restart is cancelled on the screen, in GNOME" '
        by_ssh sleep infinity & log_in alice GNOME
        escape() { eventually grep -F "Without an answer" /root/output; sleep 3; by_ssh gjs /usr/share/escape.js; }
        : > /root/output; escape & apply "[y/N]:=y"
        shown "Save your work before restarting, also in GNOME, open on this computer."
        shown "The request goes to GNOME, which you have open"
        shown "Not restarted: it was cancelled in GNOME"; refute shown "Password:"'
    # The request goes on without the command: it is cancelled, or the next case would come too late.
    expect "by SSH, Ctrl+C while GNOME asks tells that it may still restart, and where to cancel it" '
        apply "[y/N]:=y" "Without an answer=$(printf "\003")"
        shown "Interrupted. GNOME may still restart this computer: to prevent that, cancel it on the screen"
        sleep 3; by_ssh gjs /usr/share/escape.js; sleep 2'
    expect_restart "by SSH, GNOME restarts the computer after a minute without an answer" '
        by_ssh sleep infinity & log_in alice GNOME || true
        date +%s > /root/before; apply "[y/N]:=y"'
    shown "The request goes to GNOME, which you have open"

    start
    # Asking it would start its service.
    not_asked='apply "[y/N]:=n"; shown "all your applications will be closed at once"
        refute pgrep -x plasma-shutdown'
    expect "by SSH, KDE Plasma is not asked once the user has logged out of it" '
        by_ssh sleep infinity & log_in alice KDE
        by_ssh gdbus call --session --dest org.kde.Shutdown --object-path /Shutdown --method org.kde.Shutdown.logout
        eventually logged_out org.kde.ksmserver
        '"$not_asked"
    # Its programs stay on the bus: only logind knows.
    expect "nor once its session was ended by force" '
        by_ssh sleep infinity & log_in alice KDE; systemctl stop session-of-alice
        is_on_bus alice org.kde.ksmserver
        '"$not_asked"
    expect_restart "by SSH, KDE Plasma restarts the computer" '
        log_in alice KDE; apply "[y/N]:=y"'
    shown "The request goes to KDE Plasma, which you have open"

    start
    expect_restart "by SSH without a desktop, systemd restarts it after a password in the terminal" '
        apply "[y/N]:=y" "Password:=the-password"'
    shown "all your applications will be closed at once"
    shown "AUTHENTICATION COMPLETE"
    podman rm --force --time 0 "$container" > /dev/null
}

# The same package for both, as in package.sh.
"$here/packaging/build-rpm.sh" "$work/rpm"
rpm="$(echo "$work"/rpm/pixodrome-[0-9]*.x86_64.rpm)"
try_versions "${versions[@]}"
echo "ok   everything, $(date +%F)"
