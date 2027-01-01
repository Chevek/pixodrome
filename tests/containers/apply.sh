#!/usr/bin/bash
# Builds the local RPM, then applies a small harmless catalogue with it, in
# rootless containers of Fedora 44 and 45: the real helper, started by the real
# pkexec. Needs the network, hence apart from the other tests.
#
#   tests/containers/apply.sh [44|45]...     default: both
#
# systemd runs there for logind. No session is open: the root helper asks for none.
#
# No desktop here, so no password dialog: a polkit rule of the container answers
# for the administrator, then a last run types the password in a terminal, where
# pkexec asks for it itself.
#
# A second catalogue tries the control of the DNF transactions (ADR 0007), with the
# real DNF and small packages of Fedora.
# shellcheck disable=SC2016  # expanded in the container
set -euo pipefail
here="$(cd "$(dirname "$0")/../.." && pwd)"
# shellcheck source=tests/containers/common.sh
. "$here/tests/containers/common.sh"
versions=("$@")
[[ $# -gt 0 ]] || versions=(44 45)

find_shortcuts
work="$(mktemp -d)" container="pixodrome-apply-$$"
clean() {
    podman rm --force --ignore --time 0 "$container" > /dev/null
    rm -rf "$work"
}
trap clean EXIT
trap 'exit 130' INT TERM

ok() { echo "ok   Fedora $version: $1"; }
fail() {
    echo "FAIL Fedora $version: $1" >&2
    tail -n 60 "$work/log" >&2
    explain_inotify >&2
    exit 1
}
# "! command" would not end a script run with "bash -e".
refute='refute() { if "$@"; then echo "succeeds: $*"; return 1; fi; }'
inside() { podman exec "$container" bash -euo pipefail -c "$refute; $1" >> "$work/log" 2>&1; }
expect() { if inside "$2"; then ok "$1"; else fail "not true: $1"; fi; }

# A file that alice downloads, in a folder with a name of her language.
try_downloaded_file() {
    inside '
        printf "#!/usr/bin/bash\necho \"\$1 [\${LC_ALL-}]\" >> /tmp/pages; exec sleep 60\n" > /usr/bin/xdg-open
        chmod +x /usr/bin/xdg-open
        runuser -u alice -- bash -c "
            mkdir -p ~/.config ~/Téléchargements
            echo '"'"'XDG_DOWNLOAD_DIR=\"\$HOME/Téléchargements\"'"'"' > ~/.config/user-dirs.dirs"' ||
        fail "no downloads folder"
    answer=$'\ny'
    apply 8 --add launcher
    shown "The page opens in your browser."
    shown "- Launcher (launcher): skipped: only you can download the file that it needs"
    shown "- Launcher Libraries (launcher-libraries): skipped: it only comes for what is left out: Launcher"
    expect "nothing is installed for the launcher without its file" "refute test -e /launcher-libraries"
    expect "the page opens with the language of alice, and stays open" '
        [[ $(cat /tmp/pages) == "https://launcher.example/ []" ]]; pkill -x sleep'
    inside 'runuser -u alice -- bash -c "
        cd ~/Téléchargements; echo launcher > \"Launcher (1).AppImage\"; echo other > other.bin"'
    answer=$'~/Téléchargements/other.bin\ny\ny'
    apply 0 --add launcher
    shown "This file cannot be used: it is another program. Nothing was changed."
    shown "Found in your downloads folder: /home/alice/Téléchargements/Launcher (1).AppImage"
    shown "- Launcher (launcher): applied"
    shown "- Launcher Libraries (launcher-libraries): applied"
    expect "the downloaded file goes to the session alone, and no log has its path" '
        [[ $(stat -c %U /home/alice/launcher) == alice && $(wc -l < /tmp/pages) == 1 ]]
        refute grep -rF "Launcher (1)" /var/log/pixodrome /home/alice/.local/state/pixodrome'
    answer=""
}

# Its license comes in the file, and is read once this file is prepared.
try_license() {
    podman cp "$work/in-terminal.py" "$container:/root/in-terminal.py"
    podman cp "$work/nothing-left" "$container:/root/nothing-left"
    inside 'runuser -u alice -- bash -c "echo editor > ~/Téléchargements/Editor.zip"' ||
        fail "no file with a license"
    expect "Ctrl+C at the license, or while the file is prepared, leaves nothing and says nothing more" '
        python3 /root/in-terminal.py "of this license?" interrupt > /root/output
        cat /root/output; grep -x "ended by 2" /root/output; bash /root/nothing-left
        grep -F "2. You may not sell it." /root/output
        echo 60 > /tmp/slow
        python3 /root/in-terminal.py "| gigabytes" interrupt > /root/output
        cat /root/output; grep -x "ended by 2" /root/output; bash /root/nothing-left
        refute grep -F "cannot be shown" /root/output; refute pgrep -x sleep; rm /tmp/slow'
    expect "so does a terminal that closes, and an interface that is killed" '
        python3 /root/in-terminal.py "of this license?" close; bash /root/nothing-left
        python3 /root/in-terminal.py "of this license?" kill; bash /root/nothing-left
        echo 60 > /tmp/slow
        python3 /root/in-terminal.py "| gigabytes" close; bash /root/nothing-left
        refute pgrep -x sleep; rm /tmp/slow
        refute test -e /home/alice/.local/share/pixodrome'
    expect "what is typed before the license is shown does not accept it" '
        echo 2 > /tmp/slow
        python3 /root/in-terminal.py "| gigabytes" type-yes > /root/output
        cat /root/output; rm /tmp/slow
        grep -F "Left out: Editor" /root/output'
    answer=$'y\n\ny'
    apply 8 --add editor
    shown "- Editor (editor): skipped: you did not accept its license"
    answer=$'y\ny\ny'
    apply 0 --add editor
    shown "Space needed for this and to install Editor: 1.0 MiB. Free: "
    shown "- Editor (editor): applied"
    expect "the accepted text stays with the software, and no log has the file nor its preparation" '
        [[ $(ls /home/alice/.local/share/pixodrome) == editor ]]
        [[ $(ls /home/alice/.local/share/pixodrome/editor) == $'"'"'editor.run\nlicense.txt'"'"' ]]
        refute grep -rE "Editor\.zip|prepared-" /var/log/pixodrome /home/alice/.local/state/pixodrome'
    answer=""
}

# Runs apply in the session of alice, who answers $answer, and expects this exit code.
answer=""
apply() {
    local expected="$1" code=0
    shift
    podman exec --interactive --user alice --env XDG_CURRENT_DESKTOP=GNOME --env SECRET=of-alice "$container" \
        pixodrome-cli apply "$@" > "$work/output" 2>&1 <<< "$answer" || code=$?
    cat "$work/output" >> "$work/log"
    [[ $code == "$expected" ]] || fail "apply $* ends with $code instead of $expected"
}
# These desktops are installed, and no other: the file that each of them leaves is enough.
install_desktops() {
    inside "rm -rf /usr/share/wayland-sessions; mkdir /usr/share/wayland-sessions
        for name in $*; do touch /usr/share/wayland-sessions/\$name.desktop; done" || fail "no desktop: $*"
}
shown() { grep -qF -- "$1" "$work/output" || fail "not shown: $1"; }

cat > "$work/catalogue.toml" <<'END'
format = 1

[[modification]]
id = "context"
mode = "essential"
title = "Context of the Commands"
windows = "None"
summary = "Notes who runs the commands, and with what."
# Kept from a user, but not from root.
check = "test -s /var/lib/pixodrome-test/context"
check_needs_root = true
commands = '''
mkdir -p -m 700 /var/lib/pixodrome-test
{ id -un; echo "$TARGET_USER"; pwd; echo "[${SECRET-}]"; cat; } > /var/lib/pixodrome-test/context
'''

[[modification]]
id = "group"
mode = "auto"
requires = ["context"]
title = "Group of the User"
windows = "None"
summary = "Adds the user to a group."
check = '[[ $(id -un) == alice && $HOME == /home/alice && -z ${XDG_RUNTIME_DIR-} ]] && id -nG "$(id -un)" | grep -qw games'
commands = 'usermod -a -G games "$TARGET_USER"'

[[modification]]
id = "package"
mode = "auto"
title = "A Small Package"
windows = "None"
summary = "Installs tree."
check = "rpm -q tree"
commands = "dnf install -y tree"

[[modification]]
id = "request"
mode = "optional"
default = false
title = "Request"
windows = "None"
summary = "Asks for something at the next start, and leaves a build in the background."
check = "test -e /never-before-the-restart"
takes_effect = "restart"
check_pending = "test -e /requested"
commands = '''
touch /requested
printf '#!/usr/bin/bash\nsleep 6\ntouch /built\n' > /root/akmods
chmod +x /root/akmods
/root/akmods &
'''

# As in the real catalogue, with a fake mokutil. Like the real one, it does not show the
# requests to the user, and does not say so.
[[modification]]
id = "key"
mode = "optional"
default = false
title = "Key"
windows = "None"
summary = "Asks to trust a key."
check = "mokutil --test-key /usr/share/pixodrome/keys/ublue-secure-boot.der | grep -q 'already enrolled'"
takes_effect = "restart"
check_pending = "mokutil --test-key /usr/share/pixodrome/keys/ublue-secure-boot.der | grep -q 'already in the enrollment request'"
mok_request = "! mokutil --test-key /usr/share/pixodrome/keys/ublue-secure-boot.der | grep -q 'already enrolled'"
commands = '''
read -r code || true # given by Pixodrome
printf '%s\n' "$code" | /usr/libexec/pixodrome/pixodrome-mok --enroll /usr/share/pixodrome/keys/ublue-secure-boot.der
'''

# What the session of the user could leave to root, see hostile.py.
[[modification]]
id = "inherited"
mode = "optional"
default = false
title = "Inherited"
windows = "None"
summary = "Notes how the commands run, for longer than an alarm of the user."
check = "test -s /inherited"
commands = '''
sleep 4
{
    umask; ulimit -t; ulimit -f; ulimit -v; nice; cat /proc/self/oom_score_adj
    chrt --pid $$ | sed 's/.*: //' | head -n 1; grep -E '^(SigBlk|SigIgn|Cpus_allowed)' /proc/self/status
} > /inherited
'''

[[modification]]
id = "broken"
mode = "optional"
default = false
title = "Broken"
windows = "None"
summary = "Always fails."
commands = '''
echo "before the problem"
no-such-command
touch /after-the-problem
'''

[[modification]]
id = "dependent"
mode = "optional"
default = false
requires = ["broken"]
title = "Dependent"
windows = "None"
summary = "Needs the broken one."
commands = "touch /dependent"

[[modification]]
id = "last"
mode = "optional"
default = false
title = "Last"
windows = "None"
summary = "Comes after the broken one, without needing it."
check = "test -e /last"
commands = "touch /last"

[[modification]]
id = "gnome-only"
mode = "optional"
default = false
desktops = ["gnome"]
title = "For GNOME"
windows = "None"
summary = "Would come on GNOME only."
check = "test -e /gnome-only"
commands = "touch /gnome-only"

[[modification]]
id = "no-such-machine"
mode = "auto"
when = ["cpu-x86-64-v2-only", "cpu-x86-64-v3"]
title = "For No Machine"
windows = "None"
summary = "Needs two levels of processor that exclude each other."
commands = "touch /no-such-machine"

[[modification]]
id = "crash"
mode = "optional"
default = false
title = "Crash"
windows = "None"
summary = "Kills the administrator program."
commands = "echo just before; sleep 1; kill -9 $PPID; sleep 1"

[[modification]]
id = "launcher-libraries"
mode = "optional"
default = false
on_demand = true
title = "Launcher Libraries"
windows = "None"
summary = "Installs what only the launcher needs."
check = "test -e /launcher-libraries"
commands = "touch /launcher-libraries"

# Only needs the user, who downloads its file.
[[modification]]
id = "launcher"
mode = "optional"
default = false
requires = ["launcher-libraries"]
title = "Launcher"
windows = "None"
summary = "Keeps the downloaded file."
guided = "downloaded-file"
file_page = "https://launcher.example/"
file_names = ["Launcher*.AppImage"]
check_file = 'grep -qx launcher "$DOWNLOADED_FILE" || { echo "it is another program"; exit 1; }'
check = "test -s ~/launcher"
user_commands = 'mv "$DOWNLOADED_FILE" ~/launcher'

[[modification]]
id = "editor"
mode = "optional"
default = false
title = "Editor"
windows = "None"
summary = "Keeps what is in the downloaded file."
guided = "downloaded-file"
file_page = "https://editor.example/"
file_names = ["Editor*.zip"]
check_file = 'grep -qx editor "$DOWNLOADED_FILE"'
space_needed = "echo 1048576"
prepare_file = '''
cp "$DOWNLOADED_FILE" "$PREPARED_FOLDER/editor.run"
printf '%s\n' '1. You may use it.' '2. You may not sell it.' > "$PREPARED_FOLDER/license.txt"
echo gigabytes
[[ ! -e /tmp/slow ]] || sleep "$(< /tmp/slow)"
'''
accepted_license = "~/.local/share/pixodrome/editor/license.txt"
check = "test -s ~/.local/share/pixodrome/editor/editor.run"
user_commands = '''
mkdir ~/.local/share/pixodrome/editor
mv "$PREPARED_FOLDER"/{editor.run,license.txt} ~/.local/share/pixodrome/editor
'''

[[leftover]]
id = "old-file"
title = "Old File"
explanation = "A file from before."
check = "test -e /old-file"
action = "remove"
summary = "Removes the old file."
commands = "rm /old-file"
END

cat > "$work/transactions.toml" <<'END'
format = 1

[[modification]]
id = "unexpected"
mode = "optional"
default = false
title = "Unexpected Removal"
windows = "None"
summary = "Declares one removal, but another package needs it."
commands = "dnf remove -y groff-base"
removes = ["groff-base"]

[[modification]]
id = "script"
mode = "optional"
default = false
title = "Script"
windows = "None"
summary = "Runs a script that hides its errors."
commands = "/usr/libexec/pixodrome/test-script; touch /after-the-script"

[[modification]]
id = "declared"
mode = "optional"
default = false
title = "Declared Removals"
windows = "None"
summary = "Replaces packages in every way."
commands = '''
dnf remove -y man-db
dnf swap -y dos2unix tree
dnf downgrade -y vim-minimal
dnf upgrade -y vim-minimal
dnf reinstall -y tree
dnf mark dependency -y tree
dnf mark user -y tree
dnf install -y tree
'''
removes = ["man-db", "dos2*"]

[[modification]]
id = "no-record"
mode = "optional"
default = false
title = "No Record"
windows = "None"
summary = "Runs DNF without its plugins."
commands = "dnf --no-plugins install -y dos2unix"

[[modification]]
id = "breaks-control"
mode = "optional"
default = false
title = "Breaks the Control"
windows = "None"
summary = "Disables the plugin."
commands = "sed -i 's/^enabled.*/enabled = 0/' /etc/dnf/libdnf5-plugins/actions.conf"

[[modification]]
id = "afterwards"
mode = "optional"
default = false
requires = ["breaks-control"]
title = "Afterwards"
windows = "None"
summary = "Comes after the control is broken."
commands = "touch /afterwards"
END

# apply in a terminal of alice, who types her password when asked.
cat > "$work/type-password.py" <<'END'
import os, pty, time

child, terminal = pty.fork()
if child == 0:
    os.initgroups("alice", 1000)
    os.setgid(1000)
    os.setuid(1000)
    os.environ.update(XDG_CURRENT_DESKTOP="GNOME", HOME="/home/alice", USER="alice")
    os.execvp("pixodrome-cli", ["pixodrome-cli", "apply", "--yes"])
output, asked, refused = b"", 0, False
while True:
    try:
        output += os.read(terminal, 4096)
    except OSError:  # the other side is closed
        break
    if output.count(b"Password:") > asked:
        asked += 1
        # The agent of polkit then turns the echo off, and forgets what was typed before.
        time.sleep(1)
        os.write(terminal, b"the-password\n")
    # The request of an earlier application still waits for a restart.
    if not refused and b"Your answer [y/N]:" in output:
        refused = True
        os.write(terminal, b"n\n")
print(output.decode())
code = os.waitstatus_to_exitcode(os.waitpid(child, 0)[1])
assert (code, asked) == (0, 1), (code, asked)
END

# Whether nothing remains of the preparation of a file, soon after the end of an application.
cat > "$work/nothing-left" <<'END'
for _ in {1..50}; do
    [[ -n $(find /home/alice/.local/share -name "prepared-*") ]] ||
        pgrep -f pixodrome-prepared > /dev/null || exit 0
    sleep 0.1
done
exit 1
END

# alice gives her file, then this happens in her terminal once a text is shown.
cat > "$work/in-terminal.py" <<'END'
import os, pty, signal, sys, time

awaited, what = sys.argv[1].encode(), sys.argv[2]
child, terminal = pty.fork()
if child == 0:
    os.initgroups("alice", 1000)
    os.setgid(1000)
    os.setuid(1000)
    os.environ.update(XDG_CURRENT_DESKTOP="GNOME", HOME="/home/alice", USER="alice")
    os.execvp("pixodrome-cli", ["pixodrome-cli", "apply", "--add", "editor"])
output, given, done = b"", False, False
signal.alarm(60)  # a question that nobody expects would wait for ever
while True:
    try:
        output += os.read(terminal, 4096)
    except OSError:  # the other side is closed
        break
    if not given and b"y: use this file" in output and b"Your answer:" in output:
        given = True
        os.write(terminal, b"y\n")
    if not done and awaited in output:
        done = True
        time.sleep(0.3)
        if what == "interrupt":
            os.write(terminal, b"\x03")
        elif what == "kill":
            os.kill(child, signal.SIGKILL)
        elif what == "type-yes":
            os.write(terminal, b"y\ny\n")
            awaited, what, done = b"of this license?", "refuse", False
        elif what == "refuse":
            os.write(terminal, b"\n")
            awaited, what, done = b"to this computer?", "decline", False
        elif what == "decline":
            os.write(terminal, b"\n")
        else:
            os.close(terminal)
            break
print(output.decode())
print("ended by", -os.waitstatus_to_exitcode(os.waitpid(child, 0)[1]))
assert done
END

# What an ordinary user can prepare before pkexec, which clears none of it.
cat > "$work/hostile.py" <<'END'
import os, resource, signal

os.umask(0)
for number in signal.valid_signals() - {signal.SIGKILL, signal.SIGSTOP, signal.SIGALRM}:
    signal.signal(number, signal.SIG_IGN)
signal.pthread_sigmask(signal.SIG_BLOCK, {signal.SIGTERM, signal.SIGUSR1})
for limit, value in ((resource.RLIMIT_CPU, 20), (resource.RLIMIT_FSIZE, 1 << 20), (resource.RLIMIT_AS, 1 << 31)):
    # A container could not raise a hard limit again.
    resource.setrlimit(limit, (value, resource.RLIM_INFINITY))
os.sched_setaffinity(0, {min(os.sched_getaffinity(0))})
with open("/proc/self/oom_score_adj", "w") as file:
    file.write("900")
signal.alarm(3)
os.execv("/usr/bin/pkexec", ["pkexec", "/usr/libexec/pixodrome/pixodrome-helper", "inherited"])
END

packages() { podman exec "$container" rpm -qa --qf '%{nevra} %{installtime}\n' | sort; }

# Applies this, which must fail without changing one package.
expect_blocked() {
    local before
    before="$(packages)"
    apply 8 --add "$1" --yes
    [[ $(packages) == "$before" ]] || fail "$1 changed the packages"
}

try_transactions() {
    local plugin=/etc/dnf/libdnf5-plugins/actions.conf
    podman cp "$work/transactions.toml" "$container:/usr/share/pixodrome/modifications.toml"
    # groff-base is only there because man-db needs it.
    inside 'dnf install -y man-db dos2unix; dnf remove -y tree
        printf "%s\n" "#!/usr/bin/bash" "dnf remove -y dos2unix || true" > /usr/libexec/pixodrome/test-script
        chmod +x /usr/libexec/pixodrome/test-script' || fail "the packages cannot be installed"

    expect_blocked unexpected
    shown "- remove groff-base.x86_64"
    shown "- remove man-db.x86_64"
    shown "! blocked, nothing of it is done: man-db"
    shown "- Unexpected Removal (unexpected): failed: DNF was blocked"
    ok "an unexpected removal is blocked, named, and changes nothing"

    expect_blocked script
    shown "(script): failed: DNF was blocked"
    shown "or the one that starts by default: dos2unix"
    expect "the script went on, but the modification still fails" "test -e /after-the-script"

    apply 0 --add declared --yes
    shown "- remove dos2unix.x86_64"
    shown "+ install tree.x86_64"
    shown "v downgrade vim-minimal.x86_64"
    shown "^ update vim-minimal.x86_64"
    shown "= reinstall tree.x86_64"
    expect "the declared removals are accepted, and what nothing needs any more stays" \
        "refute rpm -q man-db; refute rpm -q dos2unix; rpm -q tree groff-base"

    apply 8 --add no-record --yes
    shown "(no-record): failed: DNF changed packages without the control"
    ok "a dnf that leaves no record is a failure"

    expect "outside Pixodrome, the same removals are not blocked" "
        dnf install -y man-db; dnf remove -y groff-base; refute rpm -q man-db
        /usr/libexec/pixodrome/test-script; refute rpm -q dos2unix"

    apply 8 --add breaks-control --add afterwards --yes
    shown "- Breaks the Control (breaks-control): applied"
    shown "- Afterwards (afterwards): failed: the control that blocks unexpected removals no longer works"
    expect "a control that breaks on the way is noticed" "refute test -e /afterwards"

    apply 7 --add declared --yes
    shown "the control that blocks unexpected removals does not work"
    shown "Nothing was changed."
    expect "with the plugin disabled, nothing is applied" "rpm -q tree; refute rpm -q dos2unix"
    inside "sed -i 's/^enabled.*/enabled = 1/' $plugin
        sed -i 's/ raise_error=1//' /etc/dnf/libdnf5-plugins/actions.d/pixodrome.actions" || fail "the plugin cannot be enabled"
    apply 7 --add declared --yes
    ok "nor if DNF ignores the refusals"
    inside "mv /etc/dnf/libdnf5-plugins/actions.d/pixodrome.actions /root/" || fail "the control cannot be moved"
    apply 7 --add declared --yes
    ok "nor without the file of the control"
    inside "dnf reinstall -y /root/pixodrome.rpm" || fail "the package cannot be installed again"
}

try_version() {
    version="$1"
    : > "$work/log"
    # systemd takes over once everything is installed.
    wait_for_memory "Fedora $version" || fail "the memory is short"
    prepare_image "$version" "dnf upgrade -y --refresh; dnf install -y $(requirements) systemd dbus-daemon python3 openssl" ||
        fail "the image cannot be prepared"
    podman run --detach --rm --systemd=always --name "$container" \
        "$image" \
        bash -c 'until [[ -e /ready ]]; do sleep 0.1; done; exec /sbin/init' \
        >> "$work/log" 2>&1 || fail "the container cannot start"
    podman cp "$rpm" "$container:/root/pixodrome.rpm"
    # polkit.service asks for more isolation than this container can give. Nothing is applied
    # before the updates of the system.
    inside "dnf upgrade -y --refresh; dnf install -y /root/pixodrome.rpm systemd dbus-daemon python3 openssl
        # As akmods leaves them.
        mkdir -p -m 750 /etc/pki/akmods/{certs,private}
        openssl req -new -x509 -newkey rsa:2048 -nodes -subj /CN=local -outform DER \
            -keyout /etc/pki/akmods/private/private_key.priv -out /etc/pki/akmods/certs/public_key.der
        ln -s /dev/null /etc/systemd/system/polkit.service
        useradd -G wheel alice; echo alice:the-password | chpasswd; touch /old-file" ||
        fail "the container cannot be prepared"
    # Only root can put it there: the helper reads no other catalogue.
    podman cp "$work/catalogue.toml" "$container:/usr/share/pixodrome/modifications.toml"
    wait_for_inotify || fail "systemd cannot start"
    inside 'touch /ready
        for _ in {1..100}; do busctl status org.freedesktop.login1 && break; sleep 0.2; done
        systemd-run --unit=polkitd-test /usr/lib/polkit-1/polkitd --no-debug
        for _ in {1..50}; do
            pkaction --action-id io.github.chevek.pixodrome.apply && exit; sleep 0.2
        done
        journalctl --no-pager --unit=polkitd-test; exit 1' || fail "polkit does not know the action"
    inotify_is_taken
    expect "an administrator must authenticate each time" '
        shown="$(pkaction --verbose --action-id io.github.chevek.pixodrome.apply)"
        echo "$shown"
        [[ $(grep -cE "implicit (any|inactive|active): +auth_admin$" <<< "$shown") == 3 ]]'

    apply 7
    shown "Apply 4 changes to this computer? [y/N]"
    expect "nothing starts without an answer" "test -e /old-file; refute rpm -q tree"

    apply 7 --yes
    shown "Nothing was changed."
    expect "--yes does not replace the authorisation" "test -e /old-file; refute rpm -q tree"

    inside 'cat > /etc/polkit-1/rules.d/00-test.rules <<END
polkit.addRule(function(action, subject) {
    if (action.id == "io.github.chevek.pixodrome.apply" && subject.user == "alice") return "yes";
});
END
        sleep 2' || fail "the rule cannot be written"
    install_desktops plasma gnome-classic
    # The interface announces GNOME.
    apply 7 --add gnome-only --yes
    shown "gnome-only is made only for GNOME, which is not installed"
    expect "only an installed desktop counts, and a refusal runs nothing" "
        test -e /old-file; refute rpm -q tree; refute test -e /gnome-only; refute test -e /var/lib/pixodrome-test"
    # Without any, all that is for no desktop still comes.
    install_desktops
    expect "the helper refuses what an interface should not send" "
        refuses() {
            PKEXEC_UID=1000 /usr/libexec/pixodrome/pixodrome-helper \"\${@:2}\" | tee /dev/stderr |
                grep -x \"{.*\\\"refused\\\".*\\\"\$1\\\".*}\"
        }
        refuses not-detected no-such-machine
        refuses duplicate context context
        refuses missing-prerequisite group
        refuses wrong-order group context
        refuses wrong-order context old-file package
        cmp /etc/pki/akmods/certs/public_key.der /var/lib/pixodrome/local-key.der
        rm /var/lib/pixodrome/local-key.der
        test -e /old-file; refute rpm -q tree; refute test -e /var/lib/pixodrome-test"

    apply 0 --yes
    for line in "[1/4] Context of the Commands (3 left after it)" "Complete!" \
        "- Context of the Commands (context): applied" "- Group of the User (group): applied" \
        "- A Small Package (package): applied" "- Old File (old-file): applied"; do
        shown "$line"
    done
    ok "the helper started by pkexec applies the whole plan"
    expect "the commands run as root, with nothing from the user but the name" '
        cat /var/lib/pixodrome-test/context
        [[ $(xargs < /var/lib/pixodrome-test/context) == "root alice / []" ]]
        id -nG alice | grep -w games; rpm -q tree; refute test -e /old-file'

    expect "everyone can read the certificate of the local key, and nothing else of it" '
        kept=/var/lib/pixodrome/local-key.der
        cmp /etc/pki/akmods/certs/public_key.der $kept
        [[ $(stat -c "%U:%G %a" $kept) == "root:root 644" ]]
        runuser -u alice -- openssl x509 -inform DER -in $kept -noout -subject
        refute runuser -u alice -- test -r /etc/pki/akmods/certs/public_key.der
        refute grep -rq PRIVATE /var/lib/pixodrome'

    shown "Log of this application: /home/alice/.local/state/pixodrome/"
    expect "the log has everything, for root only, and the copy is for alice only" '
        cd /var/log/pixodrome
        [[ $(stat -c "%U:%G %a" . *) == "$(printf "root:root %s\n" 700 600)" ]]
        cat ./*.log
        for text in "$ dnf install -y tree" "| Complete!" " after " "report {"; do
            grep -F -- "$text" ./*.log
        done
        refute setpriv --reuid=alice --regid=alice --init-groups ls /var/log/pixodrome
        cd /home/alice/.local/state/pixodrome
        [[ $(stat -c "%U:%G %a" . *) == "$(printf "alice:alice %s\n" 700 600)" ]]
        grep -F "| Complete!" ./*.log'

    # The answer of dnf depends on the day, but there must be one.
    if grep -q "could not find out whether" "$work/output"; then fail "the system updates are unknown"; fi
    ok "a user can look for the system updates"

    podman cp "$work/hostile.py" "$container:/hostile.py"
    # In a shell, as pkexec wants a parent. Its input stays open, or nothing would start.
    podman exec --user alice "$container" bash -c 'python3 /hostile.py < <(exec sleep 30 2> /dev/null); true' \
        > "$work/output" 2>&1 || true
    cat "$work/output" >> "$work/log"
    shown '{"id":"inherited","outcome":{"code":"applied"}}'
    expect "root gets neither the umask, the limits, the signals nor the processors of the user" '
        cat /inherited
        [[ $(head -n 4 /inherited | xargs) == "0022 unlimited unlimited unlimited" ]]
        grep -x "SigBlk:.0*" /inherited; grep -x "SigIgn:.0*" /inherited
        grep -x "$(grep "^Cpus_allowed_list" /proc/self/status)" /inherited'

    # Never the real one: it notes what it is asked, and finds no build.
    inside 'printf "#!/usr/bin/bash\n[[ \$1 != reboot ]] || echo \"\$*\" >> /tmp/restarts\n" > /root/systemctl
        chmod +x /root/systemctl; rm -f /usr/bin/systemctl; cp /root/systemctl /usr/bin/systemctl' ||
        fail "systemctl cannot be replaced"
    apply 0 --add request --yes
    shown "- Request (request): requested, not active yet"
    shown "Waiting for a driver"
    shown "Restart now?"
    shown "y: restart normally"
    expect "no restart without an answer, and the build was over before the question" \
        "test -e /built; refute test -e /tmp/restarts"
    answer=y
    apply 0 --add request --yes
    answer=""
    expect "the restart that the user accepts" '[[ $(< /tmp/restarts) == reboot ]]'

    # The code of the MOK screen, twice: the second one replaces the first.
    podman cp "$here/tests/fake-mokutil" "$container:/usr/bin/mokutil"
    inside "mkdir /root/enrolled; touch /root/codes" || fail "the firmware cannot be simulated"
    for answer in n $'y\ny'; do
        apply 0 --add key --yes
        shown "- Key (key): requested, not active yet"
        mok_code="$(sed -n 's/.*or take a photo of it: //p' "$work/output")"
        [[ $mok_code =~ ^[bcdefghjklnoprstuvx]{6}$ ]] || fail "no code is shown"
        [[ $(grep -c "$mok_code" "$work/output") -ge 2 ]] || fail "the code is not shown again"
        shown "Have you written down or photographed this code? [y/N]"
        # On the input: grep would find itself in the list of the processes.
        podman exec --interactive "$container" bash -euo pipefail -c '
            read -r code
            [[ $(< /root/import-code) == "$code" && $(wc -l < /root/requests) == 1 ]]
            echo "$code" >> /root/codes
            if grep -rF -f <(cat /root/codes) /var/log /home/alice/.local /run/log; then exit 1; fi
            [[ -e /root/leaks && ! -s /root/leaks ]]' <<< "$mok_code" >> "$work/log" 2>&1 ||
            fail "the code is not the one of the request, or it is written somewhere"
    done
    answer=""
    ok "mokutil has the code that is shown, which no log and no process has"
    expect "each application has its code, and the restart waits until it is noted" '
        [[ $(sort -u /root/codes | wc -l) == 2 && $(xargs < /tmp/restarts) == "reboot reboot" ]]'

    # The loop above has looked for the code in it.
    expect "the choices are saved before that restart, for alice only" '
        saved=/home/alice/.local/state/pixodrome/resume.json
        [[ $(stat -c "%U:%G %a" "$saved") == "alice:alice 600" ]]
        grep -F "\"remaining\":[\"key\"],\"added\":[\"key\"],\"refused\":[]" "$saved"'

    # Recalled to anyone, without the code.
    recalls() {
        podman exec --user alice --env XDG_CURRENT_DESKTOP=GNOME "$container" pixodrome-cli plan \
            > "$work/output" 2>&1 < /dev/null || fail "no plan"
        cat "$work/output" >> "$work/log"
        shown "Warning: a restart is still expected, for: $1."
    }
    recalls "request, key"
    shown "a blue screen in English will ask for the code that Pixodrome gave you"
    expect "a refused restart is recalled without root, by a file that only root can write" '
        [[ $(stat -c "%U:%G %a" /run/pixodrome-restart.json) == "root:root 644" ]]
        refute grep -F -f /root/codes /run/pixodrome-restart.json'

    inside "rm /run/pixodrome-restart.json" || fail "nothing was recorded"
    apply 8 --add request --add crash --yes
    recalls request
    ok "even if the administrator program is killed before its report"
    apply 8 --add crash --yes
    shown "The administrator program ended without a report"
    expect "a crash leaves both logs, up to its last line" '
        for directory in /var/log/pixodrome /home/alice/.local/state/pixodrome; do
            files=("$directory"/*.log); tail -n 1 "${files[-1]}" | grep -x ".*| just before"
        done'

    apply 8 --add dependent --add last --yes
    shown "   | before the problem"
    shown "- Broken (broken): failed: one of its commands ended with the error 127"
    shown "bash: line 2: no-such-command: command not found"
    shown "- Dependent (dependent): skipped, because this is not done: Broken"
    shown "- Last (last): applied"
    expect "a failure only stops what depends on it, and the report says it" \
        "refute test -e /after-the-problem; refute test -e /dependent; test -e /last"
    # Without the broken one. Only root can check the context: it is skipped there.
    apply 0 --add last --yes
    shown "- Context of the Commands (context): already done, nothing was run"
    ! grep -E "^- .*\((group|package|last|old-file)\)" "$work/output" ||
        fail "what is already done runs again"
    ok "the next application only does what remains"
    try_downloaded_file
    try_license

    code=0
    podman exec --env XDG_CURRENT_DESKTOP=GNOME "$container" pixodrome-cli apply --yes \
        >> "$work/log" 2>&1 < /dev/null || code=$?
    [[ $code == 7 ]] || fail "apply started by root ends with $code"
    expect "root has no session to prepare" "
        PKEXEC_UID=0 /usr/libexec/pixodrome/pixodrome-helper context | grep -x '{.*no-session-user.*}'
        /usr/libexec/pixodrome/pixodrome-helper context | grep -x '{.*no-session-user.*}'
        PKEXEC_UID=1000 /usr/libexec/pixodrome/pixodrome-helper 'touch /injected' | grep -x '{.*unknown.*}'
        refute test -e /injected"

    try_transactions
    # Everything there is optional. The package has just put the real catalogue back.
    podman cp "$work/transactions.toml" "$container:/usr/share/pixodrome/modifications.toml"
    apply 0 --yes
    shown "Nothing to apply."
    shown "Restart expected: it is still needed for request."
    shown "Restart now?"
    ok "the restart is proposed again when nothing is left to apply"

    podman cp "$work/catalogue.toml" "$container:/usr/share/pixodrome/modifications.toml"
    podman cp "$work/type-password.py" "$container:/root/type-password.py"
    expect "the password is asked once, and again for the next application" "
        rm /etc/polkit-1/rules.d/00-test.rules; sleep 2
        python3 /root/type-password.py; python3 /root/type-password.py"

    expect "the last ten logs are kept" "
        for _ in {1..12}; do PKEXEC_UID=1000 /usr/libexec/pixodrome/pixodrome-helper package; done
        [[ \$(find /var/log/pixodrome -type f | wc -l) == 10 ]]"
    expect "nothing starts if the directory of the logs leads elsewhere" "
        mv /var/log/pixodrome /root/logs; ln -s /root/logs /var/log/pixodrome
        PKEXEC_UID=1000 /usr/libexec/pixodrome/pixodrome-helper package | grep -x '{.*log-not-writable.*}'
        [[ \$(find /root/logs -type f | wc -l) == 10 ]]
        rm /var/log/pixodrome; mv /root/logs /var/log/pixodrome"
    recalls request
    podman restart --time 0 "$container" >> "$work/log" 2>&1 || fail "the container cannot restart"
    podman exec --user alice --env XDG_CURRENT_DESKTOP=GNOME "$container" pixodrome-cli plan \
        > "$work/output" 2>&1 < /dev/null || fail "no plan after the restart"
    ! grep -F "restart is still expected" "$work/output" || fail "the restart is recalled after it"
    ok "nothing is recalled any more once the container has restarted"

    expect "the package removes its logs, but not the copies of alice" "
        dnf remove -y pixodrome
        refute test -e /var/log/pixodrome; ls /home/alice/.local/state/pixodrome/*.log"
    podman rm --force --time 0 "$container" > /dev/null
}

# The same package for both, as in package.sh.
"$here/packaging/build-rpm.sh" "$work/rpm"
rpm="$(echo "$work"/rpm/pixodrome-[0-9]*.x86_64.rpm)"
try_versions "${versions[@]}"
echo "ok   everything, $(date +%F)"
