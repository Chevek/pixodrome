#!/usr/bin/bash
# Builds the local RPM, then really turns on the GNOME extensions of the catalogue
# in rootless containers of Fedora 44 and 45, with GNOME Shell without a screen:
# the whole application by pkexec, then the next session. Needs the network, hence
# apart from the other tests. Nothing reaches the session of this machine.
#
#   tests/containers/gnome-extensions.sh [44|45]...     default: both
# shellcheck disable=SC2016  # expanded in the container
set -euo pipefail
here="$(cd "$(dirname "$0")/../.." && pwd)"
# shellcheck source=tests/containers/common.sh
. "$here/tests/containers/common.sh"
versions=("$@")
[[ $# -gt 0 ]] || versions=(44 45)

work="$(mktemp -d)" container="pixodrome-gnome-extensions-$$"
clean() {
    podman rm --force --ignore --time 0 "$container" > /dev/null
    rm -rf "$work"
}
trap clean EXIT
trap 'exit 130' INT TERM
find_shortcuts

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
shown() { grep -qF -- "$1" "$work/output" || fail "not shown: $1"; }

# These lists, as the user sees them.
settings='for key in enabled-extensions disabled-extensions disable-user-extensions; do
    as_alice gsettings get org.gnome.shell $key; done'
# Applies in this session with these options, and expects this exit code.
apply() {
    local expected="$1" code=0
    shift
    podman exec --user alice "${session[@]/#/--env=}" "$container" pixodrome-cli apply --yes "$@" \
        > "$work/output" 2>&1 < /dev/null || code=$?
    cat "$work/output" >> "$work/log"
    [[ $code == "$expected" ]] || fail "apply $* ends with $code instead of $expected"
}

# Closes the session of alice if there is one, and opens another one.
log_in() {
    inside "systemctl stop display-manager-test || true
        systemd-run --unit=display-manager-test --collect --setenv=XDG_CURRENT_DESKTOP=GNOME \
            --setenv=XDG_SESSION_TYPE=wayland --setenv=XDG_SESSION_CLASS=user \
            runuser --login --whitelist-environment=XDG_CURRENT_DESKTOP alice --command '
                export ${session[*]}
                mkdir -p -m 700 ~/runtime
                dbus-daemon --session --address=\$DBUS_SESSION_BUS_ADDRESS --nofork --nopidfile &
                while [[ ! -S ~/runtime/bus ]]; do sleep 0.1; done
                gnome-shell --headless --virtual-monitor 1280x720'
        $as_alice
        for _ in {1..60}; do
            if [[ \$(loginctl show-user alice --property=Display --value) ]] &&
                as_alice timeout 5 gnome-extensions list --active | grep .; then exit 0; fi
            sleep 0.5
        done
        journalctl --no-pager --unit=display-manager-test | tail -n 40; exit 1" ||
        fail "GNOME Shell does not start"
}

USER_THEME=user-theme@gnome-shell-extensions.gcampax.github.com
GSCONNECT=gsconnect@andyholmes.github.io
APPINDICATOR=appindicatorsupport@rgcjonas.gmail.com
CAFFEINE=caffeine@patapon.info

# These extensions and no other one, in any order.
active() {
    printf '%s; diff <(as_alice gnome-extensions list --active | sort) <(printf "%%s\\n" %s | sort)' "$as_alice" "$*"
}

try_version() {
    version="$1"
    # In the session of alice, whose message bus has a known place.
    session=(XDG_CURRENT_DESKTOP=GNOME HOME=/home/alice XDG_RUNTIME_DIR=/home/alice/runtime
        DBUS_SESSION_BUS_ADDRESS=unix:path=/home/alice/runtime/bus)
    as_alice="cd /; as_alice() { runuser -u alice -- env ${session[*]} \"\$@\"; }"
    : > "$work/log"
    # The three extensions of the catalogue, exactly as they are there.
    python3 -I -c '
import re, sys
text = open(sys.argv[1]).read()
entries = re.split(r"(?m)^(?=\[\[)", text)
wanted = [e for e in entries if re.search(r"(?m)^check_extensions_off = ", e)]
assert len(wanted) == 3
print("format = 1\n\n" + "".join(re.split(r"(?m)^# ──", e)[0] for e in wanted))
' "$here/modifications.toml" > "$work/catalogue.toml"

    wait_for_memory "Fedora $version" || fail "the memory is short"
    prepare_image "$version" "dnf upgrade -y --refresh
        dnf install -y --setopt=install_weak_deps=False $(requirements) systemd systemd-pam dbus-daemon \
            diffutils gnome-shell gnome-shell-extension-user-theme" || fail "the image cannot be prepared"
    podman run --detach --rm --systemd=always --cap-add=SYS_PTRACE --name "$container" \
        "$image" \
        bash -c 'until [[ -e /ready ]]; do sleep 0.1; done; exec /sbin/init' \
        >> "$work/log" 2>&1 || fail "the container cannot start"
    podman cp "$rpm" "$container:/root/pixodrome.rpm"
    # The first ones ask for more than this container can give. The others would
    # take inotify instances, whose number is limited for all the containers of a user.
    # Nothing is applied before the updates of the system.
    inside "dnf upgrade -y --refresh; dnf install -y --setopt=install_weak_deps=False /root/pixodrome.rpm systemd systemd-pam dbus-daemon \
            diffutils gnome-shell gnome-shell-extension-user-theme
        for unit in polkit gdm systemd-oomd upower udisks2 accounts-daemon systemd-homed rtkit-daemon; do
            ln -s /dev/null /etc/systemd/system/\$unit.service
        done
        # The root helper looks for it, whatever this container has of GNOME.
        mkdir -p /usr/share/wayland-sessions; touch /usr/share/wayland-sessions/gnome.desktop
        useradd -G wheel alice" || fail "the container cannot be prepared"
    podman cp "$work/catalogue.toml" "$container:/usr/share/pixodrome/modifications.toml"
    wait_for_inotify || fail "systemd cannot start"
    inside 'cat > /etc/polkit-1/rules.d/00-test.rules <<END
polkit.addRule(function(action, subject) {
    if (action.id == "io.github.chevek.pixodrome.apply" && subject.user == "alice") return "yes";
});
END
        touch /ready
        for _ in {1..100}; do busctl status org.freedesktop.login1 2> /dev/null && break; sleep 0.2; done
        systemd-run --unit=polkitd-test /usr/lib/polkit-1/polkitd --no-debug
        for _ in {1..50}; do
            pkaction --action-id io.github.chevek.pixodrome.apply 2> /dev/null && exit; sleep 0.2
        done
        journalctl --no-pager | grep -v audit | head -n 90 | tail -n 60; exit 1' || fail "polkit does not know the action"
    inotify_is_taken

    # The user has one extension, and has turned off two others by hand.
    inside "mkdir -p -m 700 /home/alice/runtime; chown alice: /home/alice/runtime
        $as_alice
        as_alice dbus-run-session bash -c '
            gsettings set org.gnome.shell enabled-extensions \"[\\\"$USER_THEME\\\"]\"
            gsettings set org.gnome.shell disabled-extensions \"[\\\"other@example\\\", \\\"$APPINDICATOR\\\"]\"'" ||
        fail "the settings of alice cannot be prepared"
    log_in
    expect "before: only the extension of the user is active" "$(active $USER_THEME)"

    # The helper dies once the packages are there: nothing runs in the session.
    cat > "$work/dying-helper" <<'END'
#!/usr/bin/bash
/root/helper "$@" | grep --line-buffered -v '"event":"report"'
kill -9 $$
END
    podman cp "$work/dying-helper" "$container:/root/dying-helper"
    inside 'cp /usr/libexec/pixodrome/pixodrome-helper /root/helper
        cat /root/dying-helper > /usr/libexec/pixodrome/pixodrome-helper' || fail "the helper cannot be replaced"
    apply 8 --refuse gsconnect --refuse caffeine
    shown "The administrator program ended without a report"
    expect "an interrupted application installs, but changes no setting" "$as_alice
        rpm -q gnome-shell-extension-appindicator
        diff <($settings) <(printf '%s\n' \"['$USER_THEME']\" \"['other@example', '$APPINDICATOR']\" false)"
    inside 'cat /root/helper > /usr/libexec/pixodrome/pixodrome-helper' || fail "the helper cannot come back"

    apply 0 --refuse caffeine
    for id in "(gsconnect)" "(appindicator)"; do shown "$id: applied, active at your next session"; done
    shown "Log out, then in again, to use: gsconnect, appindicator."
    expect "applying again finishes: the lists have the new extensions, and keep the others" "$as_alice
        diff <($settings) <(printf '%s\n' \"['$USER_THEME', '$GSCONNECT', '$APPINDICATOR']\" \"['other@example']\" false)"
    expect "the settings belong to alice, and the copy of the log has their commands" "
        [[ \$(stat -c %U /home/alice/.config/dconf/user) == alice ]]
        cat /home/alice/.local/state/pixodrome/*.log |
            grep -F '\$ /usr/libexec/pixodrome/pixodrome-gnome-extension $GSCONNECT'
        refute test -e /root/.config/dconf/user"
    apply 0 --refuse caffeine
    shown "Nothing to apply."
    expect "not active yet, and yet nothing remains to do" "$(active $USER_THEME)"
    log_in
    expect "all are active at the next session" "$(active $USER_THEME $GSCONNECT $APPINDICATOR)"

    inside "$as_alice; as_alice gsettings set org.gnome.shell disable-user-extensions true" ||
        fail "the extensions cannot be turned off"
    apply 0 --add caffeine
    shown "(caffeine): applied, but not active: you have turned off all GNOME extensions"
    apply 0 --add caffeine
    shown "Nothing to apply."
    expect "the choice to turn off all the extensions stays" "$as_alice
        [[ \$(as_alice gsettings get org.gnome.shell disable-user-extensions) == true ]]"
    inside "$as_alice; as_alice gsettings set org.gnome.shell disable-user-extensions false" ||
        fail "the extensions cannot be turned on again"
    log_in
    expect "the extension is active once the user turns them on again" \
        "$(active $USER_THEME $GSCONNECT $APPINDICATOR $CAFFEINE)"

    # What the fake gsettings of tests/gnome-extension.sh supposes.
    podman cp "$here/tests/gnome-extension.sh" "$container:/root/gnome-extension.sh"
    expect "the real gsettings writes the lists as expected" "$as_alice
        strange=\"\$(sed -n 's/^strange=/strange=/p' /root/gnome-extension.sh)\"
        eval \"\$strange\"
        for list in \"[\$strange]\" '@as []'; do
            as_alice gsettings set org.gnome.shell disabled-extensions \"\$list\"
            as_alice gsettings set org.gnome.shell enabled-extensions \"\$list\"
            [[ \$(as_alice gsettings get org.gnome.shell enabled-extensions) == \"\$list\" ]]
            as_alice /usr/libexec/pixodrome/pixodrome-gnome-extension $CAFFEINE
            [[ \$(as_alice gsettings get org.gnome.shell disabled-extensions) == \"\$list\" ]]
            as_alice gsettings get org.gnome.shell enabled-extensions
        done
        [[ \$(as_alice gsettings get org.gnome.shell enabled-extensions) == \"['$CAFFEINE']\" ]]
        as_alice gsettings set org.gnome.shell disabled-extensions \"['$CAFFEINE']\"
        as_alice /usr/libexec/pixodrome/pixodrome-gnome-extension $CAFFEINE
        [[ \$(as_alice gsettings get org.gnome.shell disabled-extensions) == '@as []' ]]"

    # gsettings only warns, and succeeds.
    inside "$as_alice; as_alice gsettings set org.gnome.shell enabled-extensions '[]'" || fail "no empty list"
    session+=(DBUS_SESSION_BUS_ADDRESS=unix:path=/nowhere)
    apply 8 --refuse gsconnect --refuse appindicator --add caffeine
    shown "(caffeine): failed: its commands succeeded, but its check says that it is still to do"
    ok "a setting that could not be written is a failure"
}

# The same package for both, as in package.sh.
"$here/packaging/build-rpm.sh" "$work/rpm"
rpm="$(echo "$work"/rpm/pixodrome-[0-9]*.x86_64.rpm)"
try_versions "${versions[@]}"
echo "ok   everything, $(date +%F)"
