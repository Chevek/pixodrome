#!/usr/bin/bash
# Builds the local RPM, then applies a small harmless catalogue with it, in
# rootless containers of Fedora 44 and 45: the real helper, started by the real
# pkexec. Needs the network, hence apart from the other tests.
#
#   tests/containers/apply.sh [44|45]...     default: both
#
# systemd runs there for logind, and runuser plays the display manager: like GDM or
# SDDM, it opens the session as root and gives its desktop to its child.
#
# No desktop here, so no password dialog: a polkit rule of the container answers
# for the administrator, then a last run types the password in a terminal, where
# pkexec asks for it itself.
# shellcheck disable=SC2016  # expanded in the container
set -euo pipefail
here="$(cd "$(dirname "$0")/../.." && pwd)"
versions=("$@")
[[ $# -gt 0 ]] || versions=(44 45)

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
    exit 1
}
inside() { podman exec "$container" bash -euo pipefail -c "$1" >> "$work/log" 2>&1; }
expect() { if inside "$2"; then ok "$1"; else fail "not true: $1"; fi; }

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
# Opens the graphical session of alice on this desktop, instead of any other one.
log_into() {
    inside "systemctl stop display-manager-test || true
        systemd-run --unit=display-manager-test --collect --setenv=XDG_CURRENT_DESKTOP=$1 \
            --setenv=XDG_SESSION_TYPE=wayland --setenv=XDG_SESSION_CLASS=user \
            runuser --login --whitelist-environment=XDG_CURRENT_DESKTOP alice \
            --command 'sleep infinity'
        for _ in {1..50}; do
            session=\$(loginctl show-user alice --property=Display --value) && [[ \$session ]] &&
                [[ \$(loginctl show-session \$session --property=State --value) != closing ]] &&
                exit
            sleep 0.2
        done
        exit 1" || fail "no $1 session"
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
check = '[[ $(id -un) == alice && $HOME == /home/alice ]] && id -nG "$(id -un)" | grep -qw games'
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

# As in the real catalogue, with a fake mokutil.
[[modification]]
id = "key"
mode = "optional"
default = false
title = "Key"
windows = "None"
summary = "Asks to trust a key."
check = "mokutil --test-key /usr/share/pixodrome/keys/ublue-secure-boot.der | grep -q 'already enrolled'"
check_needs_root = true
takes_effect = "restart"
check_pending = "mokutil --test-key /usr/share/pixodrome/keys/ublue-secure-boot.der | grep -q 'already in the enrollment request'"
mok_request = "! mokutil --test-key /usr/share/pixodrome/keys/ublue-secure-boot.der | grep -q 'already enrolled'"
commands = '''
read -r code || true # given by Pixodrome
printf '%s\n' "$code" | /usr/libexec/pixodrome/pixodrome-mok --enroll /usr/share/pixodrome/keys/ublue-secure-boot.der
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

[[leftover]]
id = "old-file"
title = "Old File"
explanation = "A file from before."
check = "test -e /old-file"
action = "remove"
summary = "Removes the old file."
commands = "rm /old-file"
END

# apply in a terminal of alice, who types her password when asked.
cat > "$work/type-password.py" <<'END'
import os, pty

child, terminal = pty.fork()
if child == 0:
    os.initgroups("alice", 1000)
    os.setgid(1000)
    os.setuid(1000)
    os.environ.update(XDG_CURRENT_DESKTOP="GNOME", HOME="/home/alice", USER="alice")
    os.execvp("pixodrome-cli", ["pixodrome-cli", "apply", "--yes"])
output, asked = b"", 0
while True:
    try:
        output += os.read(terminal, 4096)
    except OSError:  # the other side is closed
        break
    if output.count(b"Password:") > asked:
        asked += 1
        os.write(terminal, b"the-password\n")
print(output.decode())
code = os.waitstatus_to_exitcode(os.waitpid(child, 0)[1])
assert (code, asked) == (0, 1), (code, asked)
END

try_version() {
    version="$1"
    : > "$work/log"
    # systemd takes over once everything is installed. Outside of a container, root
    # may always read the environment of a process of alice.
    podman run --detach --rm --systemd=always --cap-add=SYS_PTRACE --name "$container" \
        "registry.fedoraproject.org/fedora:$version" \
        bash -c 'until [[ -e /ready ]]; do sleep 0.1; done; exec /sbin/init' \
        >> "$work/log" 2>&1 || fail "the container cannot start"
    podman cp "$rpm" "$container:/root/pixodrome.rpm"
    # polkit.service asks for more isolation than this container can give.
    inside "dnf install -y /root/pixodrome.rpm systemd dbus-daemon python3
        ln -s /dev/null /etc/systemd/system/polkit.service
        useradd -G wheel alice; echo alice:the-password | chpasswd; touch /old-file" ||
        fail "the container cannot be prepared"
    # Only root can put it there: the helper reads no other catalogue.
    podman cp "$work/catalogue.toml" "$container:/usr/share/pixodrome/modifications.toml"
    inside 'touch /ready
        for _ in {1..100}; do busctl status org.freedesktop.login1 && break; sleep 0.2; done
        systemd-run --unit=polkitd-test /usr/lib/polkit-1/polkitd --no-debug
        for _ in {1..50}; do
            pkaction --action-id io.github.chevek.pixodrome.apply && exit; sleep 0.2
        done
        journalctl --no-pager --unit=polkitd-test; exit 1' || fail "polkit does not know the action"
    expect "an administrator must authenticate each time" '
        shown="$(pkaction --verbose --action-id io.github.chevek.pixodrome.apply)"
        echo "$shown"
        [[ $(grep -cE "implicit (any|inactive|active): +auth_admin$" <<< "$shown") == 3 ]]'

    apply 7
    shown "Apply 4 changes to this machine? [y/N]"
    expect "nothing starts without an answer" "test -e /old-file; ! rpm -q tree"

    apply 7 --yes
    shown "Nothing was changed."
    expect "--yes does not replace the authorisation" "test -e /old-file; ! rpm -q tree"

    inside 'cat > /etc/polkit-1/rules.d/00-test.rules <<END
polkit.addRule(function(action, subject) {
    if (action.id == "io.github.chevek.pixodrome.apply" && subject.user == "alice") return "yes";
});
END
        sleep 2' || fail "the rule cannot be written"
    apply 7 --yes
    shown "it found no GNOME or KDE Plasma session opened for you by the login screen"
    log_into KDE
    # The interface still announces GNOME.
    apply 7 --add gnome-only --yes
    shown "gnome-only is made for another desktop: GNOME"
    expect "the desktop comes from the display manager, and a refusal runs nothing" "
        test -e /old-file; ! rpm -q tree; ! test -e /gnome-only; ! test -e /var/lib/pixodrome-test"
    log_into GNOME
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
        test -e /old-file; ! rpm -q tree; ! test -e /var/lib/pixodrome-test"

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
        id -nG alice | grep -w games; rpm -q tree; ! test -e /old-file'

    shown "Log of this application: /home/alice/.local/state/pixodrome/"
    expect "the log has everything, for root only, and the copy is for alice only" '
        cd /var/log/pixodrome
        [[ $(stat -c "%U:%G %a" . *) == "$(printf "root:root %s\n" 700 600)" ]]
        cat ./*.log
        for text in "$ dnf install -y tree" "| Complete!" " after " "report {"; do
            grep -F -- "$text" ./*.log
        done
        ! setpriv --reuid=alice --regid=alice --init-groups ls /var/log/pixodrome
        cd /home/alice/.local/state/pixodrome
        [[ $(stat -c "%U:%G %a" . *) == "$(printf "alice:alice %s\n" 700 600)" ]]
        grep -F "| Complete!" ./*.log'

    # The answer of dnf depends on the day, but there must be one.
    if grep -q "could not find out whether" "$work/output"; then fail "the system updates are unknown"; fi
    ok "a user can look for the system updates"

    # Never the real one: it notes what it is asked, and finds no build.
    inside 'printf "#!/usr/bin/bash\n[[ \$1 != reboot ]] || echo \"\$*\" >> /tmp/restarts\n" > /root/systemctl
        chmod +x /root/systemctl; rm -f /usr/bin/systemctl; cp /root/systemctl /usr/bin/systemctl' ||
        fail "systemctl cannot be replaced"
    apply 0 --add request --yes
    shown "- Request (request): requested, not active yet"
    shown "Waiting for a driver"
    shown "Restart now? [y/N]"
    expect "no restart without an answer, and the build was over before the question" \
        "test -e /built; ! test -e /tmp/restarts"
    answer=y
    apply 0 --add request --yes
    answer=""
    expect "the restart that the user accepts" '[[ $(< /tmp/restarts) == reboot ]]'

    # The code of the MOK screen, twice: the second one replaces the first.
    podman cp "$here/tests/fake-mokutil" "$container:/usr/bin/mokutil"
    inside "mkdir /root/enrolled; touch /root/codes" || fail "the firmware cannot be simulated"
    for answer in $'n\ny' $'y\ny'; do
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
    shown "- Dependent (dependent): skipped, because this failed: Broken"
    shown "- Last (last): applied"
    expect "a failure only stops what depends on it, and the report says it" \
        "! test -e /after-the-problem; ! test -e /dependent; test -e /last"
    # Without the broken one. Only root can check the context: it is skipped there.
    apply 0 --add last --yes
    shown "- Context of the Commands (context): already done, nothing was run"
    ! grep -E "^- .*\((group|package|last|old-file)\)" "$work/output" ||
        fail "what is already done runs again"
    ok "the next application only does what remains"

    code=0
    podman exec --env XDG_CURRENT_DESKTOP=GNOME "$container" pixodrome-cli apply --yes \
        >> "$work/log" 2>&1 < /dev/null || code=$?
    [[ $code == 7 ]] || fail "apply started by root ends with $code"
    expect "root has no session to prepare" "
        PKEXEC_UID=0 /usr/libexec/pixodrome/pixodrome-helper context | grep -x '{.*no-session-user.*}'
        /usr/libexec/pixodrome/pixodrome-helper context | grep -x '{.*no-session-user.*}'
        PKEXEC_UID=1000 /usr/libexec/pixodrome/pixodrome-helper 'touch /injected' | grep -x '{.*unknown.*}'
        ! test -e /injected"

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
    expect "the package removes its logs, but not the copies of alice" "
        dnf remove -y pixodrome
        ! test -e /var/log/pixodrome; ls /home/alice/.local/state/pixodrome/*.log"
    podman rm --force --time 0 "$container" > /dev/null
}

# The same package for both, as in package.sh.
"$here/packaging/build-rpm.sh" "$work/rpm"
rpm="$(echo "$work"/rpm/pixodrome-*.x86_64.rpm)"
for version in "${versions[@]}"; do try_version "$version"; done
echo "ok   everything, $(date +%F)"
