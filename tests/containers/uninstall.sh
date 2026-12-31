#!/usr/bin/bash
# Installs then uninstalls each software of the real catalogue, in rootless containers of Fedora
# 44 and 45, and compares the packages before and after. Needs the network.
#
#   tests/containers/uninstall.sh [44|45]...     default: both
#
# The local RPM, its helper started by the real pkexec, the real DNF and the real packages. As in
# apply.sh, a polkit rule of the container answers for the administrator. The software is never
# started: other programs take its name.
# shellcheck disable=SC2016  # expanded in the container
set -euo pipefail
here="$(cd "$(dirname "$0")/../.." && pwd)"
# shellcheck source=tests/containers/common.sh
. "$here/tests/containers/common.sh"
versions=("$@")
[[ $# -gt 0 ]] || versions=(44 45)

find_shortcuts
work="$(mktemp -d)" container="pixodrome-uninstall-$$"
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
refute='refute() { if "$@"; then echo "succeeds: $*"; return 1; fi; }'
inside() { podman exec "$container" bash -euo pipefail -c "$refute; $1" bash "${@:2}" >> "$work/log" 2>&1; }

# Runs uninstall in the session of alice, who answers $answer, and expects this exit code.
answer=""
uninstall() {
    local expected="$1" code=0
    shift
    podman exec --interactive --user alice "$container" \
        pixodrome-cli uninstall "$@" > "$work/output" 2>&1 <<< "$answer" || code=$?
    cat "$work/output" >> "$work/log"
    [[ $code == "$expected" ]] || fail "uninstall $* ends with $code instead of $expected"
}
shown() { grep -qF -- "$1" "$work/output" || fail "not shown: $1"; }

# What the helper answers by itself, without the interface. The end of its input would stop it.
helper() {
    podman exec --env PKEXEC_UID=1000 "$container" bash -c \
        '/usr/libexec/pixodrome/pixodrome-helper "$@" < <(exec sleep 900 2> /dev/null)' bash "$@" \
        > "$work/output" 2>> "$work/log" || true
    cat "$work/output" >> "$work/log"
}

names() { podman exec "$container" rpm -qa --qf '%{name}.%{arch}\n' | sort -u; }
whole() { podman exec "$container" rpm -qa --qf '%{nevra} %{installtime}\n' | sort; }

# Uninstalls this software: only these packages leave, and nothing else changes.
leaves() {
    local id="$1" before after left
    shift
    before="$(whole)"
    uninstall 0 "$id" --yes
    after="$(whole)"
    left="$(comm -23 <(echo "$before") <(echo "$after") | sed 's/-[0-9].*//' | sort -u | xargs)"
    [[ $left == "$*" ]] || fail "$id: what left is \"$left\" instead of \"$*\""
    [[ -z $(comm -13 <(echo "$before") <(echo "$after")) ]] || fail "$id: other packages changed"
    shown "): uninstalled"
    shown "Still on this computer: your own files and settings, and the other packages"
    ok "$id is uninstalled, and only: $left"
}

# Tries to uninstall this software, by the interface then by root alone: nothing changes.
is_kept() {
    local id="$1" text="$2" code="$3" before
    before="$(whole)"
    uninstall 7 "$id" --yes
    shown "Not uninstalled: $text"
    helper --uninstall "$id"
    grep -qF "{\"event\":\"refused\",\"format\":1,\"reasons\":[{\"code\":\"$code\"" "$work/output" ||
        fail "$id: root does not answer $code"
    [[ $(whole) == "$before" ]] || fail "$id: the packages changed"
    ok "refused by both: $text"
}

start_computer() {
    # systemd takes over once everything is installed.
    wait_for_memory "Fedora $version" || fail "the memory is short"
    # The commands of the catalogue upgrade the group core, that this image lacks.
    prepare_image "$version" "dnf upgrade -y --refresh; dnf install -y --setopt=install_weak_deps=False @core
        dnf install -y $(requirements) systemd dbus-daemon rpm-build" ||
        fail "the image cannot be prepared"
    podman run --detach --rm --systemd=always --name "$container" "$image" \
        bash -c 'until [[ -e /ready ]]; do sleep 0.1; done; exec /sbin/init' >> "$work/log" 2>&1 ||
        fail "the container cannot start"
    podman cp "$rpm" "$container:/root/pixodrome.rpm"
    inside "dnf upgrade -y --refresh; dnf install -y /root/pixodrome.rpm systemd dbus-daemon rpm-build
        # It asks for more isolation than this container can give.
        ln -s /dev/null /etc/systemd/system/polkit.service
        useradd -G wheel alice
        cat > /etc/polkit-1/rules.d/00-test.rules <<END
polkit.addRule(function(action, subject) {
    if (action.id == \"io.github.chevek.pixodrome.apply\" && subject.user == \"alice\") return \"yes\";
});
END" || fail "the container cannot be prepared"
    wait_for_inotify || fail "systemd cannot start"
    inside 'touch /ready
        for _ in {1..100}; do busctl status org.freedesktop.login1 && break; sleep 0.2; done
        systemd-run --unit=polkitd-test /usr/lib/polkit-1/polkitd --no-debug
        for _ in {1..50}; do
            pkaction --action-id io.github.chevek.pixodrome.apply && exit; sleep 0.2
        done
        exit 1' || fail "polkit does not know the action"
    inotify_is_taken
}

# alice runs a program of this name.
open_program() {
    inside 'cp /usr/bin/sleep "/home/alice/$1"
        systemd-run --unit=program --uid=alice "/home/alice/$1" 1000; sleep 0.5; pgrep -x "$1"' "$1" ||
        fail "$1 cannot be open"
}
close_program() { inside 'systemctl stop program' || fail "the program stays open"; }

try_version() {
    local id base installed libraries
    version="$1"
    : > "$work/log"
    start_computer
    is_kept steam "steam is not installed" not-installed
    base="$(names)"

    # By Pixodrome, one list.
    helper terra steam openrgb fastfetch
    [[ $(grep -o '"outcome":{"code":"applied"}}' "$work/output" | wc -l) -ge 4 ]] ||
        fail "the software is not installed"
    installed="$(names)"

    answer=""
    uninstall 7 steam
    shown "Uninstall Steam? [y/N]"
    shown "Nothing was changed."
    answer="n"
    uninstall 7 steam
    [[ $(names) == "$installed" ]] || fail "it is uninstalled without a yes"
    ok "nothing leaves without a yes"

    for id in steam openrgb fastfetch; do
        open_program "$id"
        is_kept "$id" "$id is open" software-open
        close_program
    done
    inside 'ln -s /var/lib/PackageKit/prepared-update /system-update' || fail "no update"
    is_kept steam "an update is already scheduled" other-update-scheduled
    inside 'rm /system-update' || fail "the update stays"

    # Another package needs it: no name in the catalogue says so, DNF finds it.
    inside 'printf "%s\n" "Name: needs-fastfetch" "Version: 1" "Release: 1" "Summary: Test" "License: MIT" \
            "BuildArch: noarch" "Requires: fastfetch" "%description" "Test" "%files" > /root/needs.spec
        rpmbuild -bb --define "_rpmdir /root/rpms" /root/needs.spec
        dnf install -y /root/rpms/noarch/needs-fastfetch-*.rpm' || fail "no other package"
    before="$(whole)"
    uninstall 8 fastfetch --yes
    shown "DNF was blocked, as other packages need it and would have left with it: needs-fastfetch"
    [[ $(whole) == "$before" ]] || fail "the blocked transaction changed the packages"
    inside 'dnf remove -y --setopt=clean_requirements_on_remove=0 needs-fastfetch' || fail "it stays"
    ok "nothing leaves if another package needs it"

    helper --uninstall terra bash
    grep -qF '[{"code":"not-software","id":"terra"},{"code":"unknown","id":"bash"}]' "$work/output" ||
        fail "root accepts what is not software"
    ok "root refuses what is not software"

    # Its service is not a window to close: the package stops it.
    inside 'printf "[Service]\nExecStart=\nExecStart=/usr/local/bin/openrgb 1000\n" |
            install -D -m 644 /dev/stdin /etc/systemd/system/openrgb.service.d/test.conf
        install /usr/bin/sleep /usr/local/bin/openrgb
        systemctl daemon-reload; systemctl start openrgb; sleep 0.5; pgrep -x openrgb' ||
        fail "the service does not run"
    leaves steam steam
    leaves openrgb openrgb
    inside 'refute pgrep -x openrgb' || fail "the service of OpenRGB still runs"
    ok "the service of OpenRGB does not prevent it, and stops"
    leaves fastfetch fastfetch

    libraries="$(comm -13 <(echo "$base") <(names))"
    [[ -n $libraries ]] || fail "nothing says that the libraries stay"
    [[ $(comm -13 <(names) <(echo "$installed") | sed 's/\.[^.]*$//' | xargs) == "fastfetch openrgb steam" ]] ||
        fail "more than the software left"
    ok "$(wc -l <<< "$libraries") packages that came with them stay"
    is_kept fastfetch "fastfetch is not installed" not-installed

    # By the user, without Pixodrome, and with the package of the change of architecture.
    inside 'dnf install -y fastfetch steam steam-arch-transition' || fail "DNF does not install them"
    leaves steam steam steam-arch-transition
    leaves fastfetch fastfetch
    podman rm --force --time 0 "$container" > /dev/null
}

"$here/packaging/build-rpm.sh" "$work/rpm"
rpm="$(echo "$work"/rpm/pixodrome-*.x86_64.rpm)"
try_versions "${versions[@]}"
