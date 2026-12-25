#!/usr/bin/bash
# Builds the local RPM, then installs, uses and removes it in rootless containers
# of Fedora 44 and 45. Needs the network, hence apart from the other tests.
#
#   tests/containers/package.sh [44|45]...     default: both
# shellcheck disable=SC2016  # expanded in the container
set -euo pipefail
here="$(cd "$(dirname "$0")/../.." && pwd)"
versions=("$@")
[[ $# -gt 0 ]] || versions=(44 45)

work="$(mktemp -d)" container="pixodrome-package-$$"
clean() {
    podman rm --force --ignore --time 0 "$container" > /dev/null
    rm -rf "$work"
}
trap clean EXIT
trap 'exit 130' INT TERM

ok() { echo "ok   Fedora $version: $1"; }
fail() {
    echo "FAIL Fedora $version: $1" >&2
    tail -n 30 "$work/log" >&2
    exit 1
}
inside() { podman exec "$container" bash -euo pipefail -c "$1" bash "${@:2}" >> "$work/log" 2>&1; }
expect() { if inside "$2" "${@:3}"; then ok "$1"; else fail "not true: $1"; fi; }

try_version() {
    version="$1"
    : > "$work/log"
    podman run --detach --rm --init --name "$container" "registry.fedoraproject.org/fedora:$version" \
        sleep infinity >> "$work/log" 2>&1 || fail "the container cannot start"
    inside "dnf install -y diffutils findutils" || fail "the tools of this script cannot be installed"
    podman cp "$rpm" "$container:/root/pixodrome.rpm"
    podman cp "$here/system" "$container:/root/system"
    podman cp "$here/modifications.toml" "$container:/root/modifications.toml"

    expect "the package installs, with its dependencies" "dnf install -y /root/pixodrome.rpm"
    expect "it requires libdnf5-plugin-actions" "rpm -q --requires pixodrome | grep -qx libdnf5-plugin-actions
        rpm -q libdnf5-plugin-actions"

    expect "the plan reads the installed catalogue" 'export XDG_CURRENT_DESKTOP=GNOME
        pixodrome-cli plan --json > /root/plan.json
        grep "\"retained\"" /root/plan.json
        cmp /root/modifications.toml /usr/share/pixodrome/modifications.toml
        mv /usr/share/pixodrome/modifications.toml /root/moved.toml
        if pixodrome-cli plan; then exit 1; fi
        mv /root/moved.toml /usr/share/pixodrome/modifications.toml'

    # A new file of system/ that the package forgets fails here.
    expect "every file of system/ is where the catalogue looks for it" 'cd /root/system
        while read -r file; do
            if [[ $file == keys/* ]]; then installed="/usr/share/pixodrome/$file"
            else installed="/usr/libexec/pixodrome/$file"; test -x "$installed"; fi
            cmp "$file" "$installed"
        done < <(find . -type f -printf "%P\n")
        named="$(grep -ohE "/usr/(libexec|share)/pixodrome/[A-Za-z0-9._/-]*[A-Za-z0-9]" /root/modifications.toml | sort -u)"
        [[ -n $named ]]
        for path in $named; do echo "$path"; test -f "$path"; done'

    expect "only root owns and can modify its files" 'rpm -ql pixodrome > /root/files
        [[ -s /root/files ]]
        while read -r path; do
            [[ ! -L $path ]] || { echo "link: $path"; exit 1; }
            read -r owner mode < <(stat -c "%u:%g %a" "$path")
            echo "$owner $mode $path"
            [[ $owner == 0:0 ]] || exit 1
            (( (8#$mode & 8#022) == 0 )) || exit 1
        done < /root/files
        rpm -V pixodrome'

    expect "the licence, the credits and the licences of the crates are included" '
        cd /usr/share/licenses/pixodrome
        grep -q "GNU AFFERO GENERAL PUBLIC LICENSE" LICENSE
        grep -q Cardiac CREDITS
        ls dependencies/serde_json-*/LICENSE-MIT dependencies/winnow-*/LICENSE-MIT'

    # The list of files alone would miss a directory that the package does not own.
    expect "its removal leaves nothing" 'dnf remove -y pixodrome
        while read -r path; do [[ ! -e $path ]] || { echo "left: $path"; exit 1; }; done < /root/files
        left="$(find / -xdev -name "*pixodrome*" -not -path "/root/*" -not -path "/proc/*" -not -path "/sys/*")"
        [[ -z $left ]] || { echo "left: $left"; exit 1; }'
    podman rm --force --time 0 "$container" > /dev/null
}

# The same package for both: it must not depend on the version it was built on.
"$here/packaging/build-rpm.sh" "$work/rpm"
rpm="$(echo "$work"/rpm/pixodrome-*.x86_64.rpm)"
for version in "${versions[@]}"; do try_version "$version"; done
echo "ok   everything, $(date +%F)"
