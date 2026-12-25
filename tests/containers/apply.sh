#!/usr/bin/bash
# Builds the local RPM, then applies a small harmless catalogue with it, in
# rootless containers of Fedora 44 and 45: the real helper, started by the real
# pkexec. Needs the network, hence apart from the other tests.
#
#   tests/containers/apply.sh [44|45]...     default: both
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

# Runs apply in the session of alice, and expects this exit code.
apply() {
    local expected="$1" code=0
    shift
    podman exec --user alice --env XDG_CURRENT_DESKTOP=GNOME --env SECRET=of-alice "$container" \
        pixodrome-cli apply "$@" > "$work/output" 2>&1 < /dev/null || code=$?
    cat "$work/output" >> "$work/log"
    [[ $code == "$expected" ]] || fail "apply $* ends with $code instead of $expected"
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
id = "last"
mode = "optional"
default = false
title = "Last"
windows = "None"
summary = "Would come after the broken one."
commands = "touch /last"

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
    shown "this modification does not declare: dos2unix"
    expect "the script went on, but the modification still fails" "test -e /after-the-script"

    apply 0 --add declared --yes
    shown "- remove dos2unix.x86_64"
    shown "+ install tree.x86_64"
    shown "v downgrade vim-minimal.x86_64"
    shown "^ update vim-minimal.x86_64"
    shown "= reinstall tree.x86_64"
    expect "the declared removals are accepted, and what nothing needs any more stays" \
        "! rpm -q man-db; ! rpm -q dos2unix; rpm -q tree groff-base"

    apply 8 --add no-record --yes
    shown "(no-record): failed: DNF changed packages without the control"
    ok "a dnf that leaves no record is a failure"

    expect "outside Pixodrome, the same removals are not blocked" "
        dnf install -y man-db; dnf remove -y groff-base; ! rpm -q man-db
        /usr/libexec/pixodrome/test-script; ! rpm -q dos2unix"

    apply 8 --add breaks-control --add afterwards --yes
    shown "- Breaks the Control (breaks-control): applied"
    shown "- Afterwards (afterwards): failed: the control that blocks unexpected removals no longer works"
    expect "a control that breaks on the way is noticed" "! test -e /afterwards"

    apply 7 --add declared --yes
    shown "the control that blocks unexpected removals does not work"
    shown "Nothing was changed."
    expect "with the plugin disabled, nothing is applied" "rpm -q tree; ! rpm -q dos2unix"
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
    podman run --detach --rm --init --name "$container" "registry.fedoraproject.org/fedora:$version" \
        sleep infinity >> "$work/log" 2>&1 || fail "the container cannot start"
    podman cp "$rpm" "$container:/root/pixodrome.rpm"
    inside "dnf install -y /root/pixodrome.rpm dbus-daemon python3
        useradd -G wheel alice; echo alice:the-password | chpasswd; touch /old-file" ||
        fail "the container cannot be prepared"
    # Only root can put it there: the helper reads no other catalogue.
    podman cp "$work/catalogue.toml" "$container:/usr/share/pixodrome/modifications.toml"
    inside 'mkdir -p /run/dbus; dbus-daemon --system --fork
        (/usr/lib/polkit-1/polkitd --no-debug > /root/polkitd.log 2>&1 &)
        for _ in {1..50}; do
            pkaction --action-id io.github.chevek.pixodrome.apply && exit; sleep 0.2
        done
        cat /root/polkitd.log; exit 1' || fail "polkit does not know the action"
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

    apply 8 --add broken --add last --yes
    shown "   | before the problem"
    shown "- Broken (broken): failed: one of its commands ended with the error 127"
    shown "- Last (last): not started"
    expect "a failure ends the application, and the report says it" \
        "! test -e /after-the-problem; ! test -e /last"

    code=0
    podman exec --env XDG_CURRENT_DESKTOP=GNOME "$container" pixodrome-cli apply --yes \
        >> "$work/log" 2>&1 < /dev/null || code=$?
    [[ $code == 7 ]] || fail "apply started by root ends with $code"
    expect "root has no session to prepare" "
        PKEXEC_UID=0 /usr/libexec/pixodrome/pixodrome-helper context | grep -x '{.*no-session-user.*}'
        /usr/libexec/pixodrome/pixodrome-helper context | grep -x '{.*no-session-user.*}'
        PKEXEC_UID=1000 /usr/libexec/pixodrome/pixodrome-helper 'touch /injected' | grep -x '{.*unknown.*}'
        ! test -e /injected"

    try_transactions

    podman cp "$work/catalogue.toml" "$container:/usr/share/pixodrome/modifications.toml"
    podman cp "$work/type-password.py" "$container:/root/type-password.py"
    expect "the password is asked once, and again for the next application" "
        rm /etc/polkit-1/rules.d/00-test.rules; sleep 2
        python3 /root/type-password.py; python3 /root/type-password.py"
    podman rm --force --time 0 "$container" > /dev/null
}

# The same package for both, as in package.sh.
"$here/packaging/build-rpm.sh" "$work/rpm"
rpm="$(echo "$work"/rpm/pixodrome-*.x86_64.rpm)"
for version in "${versions[@]}"; do try_version "$version"; done
echo "ok   everything, $(date +%F)"
