#!/usr/bin/bash
# Builds the local RPM, then installs, uses, removes and updates it in rootless
# containers of Fedora 44 and 45. Needs the network, hence apart from the other tests.
#
#   tests/containers/package.sh [44|45]...     default: both
# shellcheck disable=SC2016  # expanded in the container
set -euo pipefail
here="$(cd "$(dirname "$0")/../.." && pwd)"
# shellcheck source=tests/containers/common.sh
. "$here/tests/containers/common.sh"
versions=("$@")
[[ $# -gt 0 ]] || versions=(44 45)

find_shortcuts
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
    wait_for_memory "Fedora $version" || fail "the memory is short"
    podman run --detach --rm --init --name "$container" "registry.fedoraproject.org/fedora:$version" \
        sleep infinity >> "$work/log" 2>&1 || fail "the container cannot start"
    inside "dnf install -y diffutils findutils" || fail "the tools of this script cannot be installed"
    podman cp "$rpm" "$container:/root/pixodrome.rpm"
    podman cp "$older_rpm" "$container:/root/older.rpm"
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

    # alice has choices saved before an earlier start of the computer, bob has none.
    inside 'dnf install -y openssh-clients openssh-server util-linux-script
        useradd alice; useradd bob
        usermod --password "*" alice  # locked, sshd would refuse it
        saved=/home/alice/.local/state/pixodrome/resume.json
        runuser -u alice -- mkdir -p "$(dirname "$saved")"
        printf "{\"format\":1,\"saved_at\":%s,\"boot_id\":\"earlier\",\"awaited\":\"restart\",\"remaining\":[],\"added\":[],\"refused\":[]}" \
            "$(date +%s)" | runuser -u alice -- tee "$saved"
        ssh-keygen -A
        runuser -u alice -- ssh-keygen -q -t ed25519 -N "" -f /home/alice/.ssh/id_ed25519
        runuser -u alice -- cp /home/alice/.ssh/id_ed25519.pub /home/alice/.ssh/authorized_keys
        mkdir -p /run/sshd
        /usr/sbin/sshd -p 2222 -o UsePAM=no' || fail "the users of the reminder cannot be created"
    # The shells of Fedora read it by themselves, with their own files.
    expect "a new terminal recalls the saved choices, once and only to their user" '
        shown() { runuser -l "$1" -c "script -qec \"$2\" /dev/null < /dev/null" | tee /dev/stderr | grep -c "apply --resume" || true; }
        [[ $(shown alice "bash -i -c true") == 1 ]]
        [[ $(shown alice "bash -l -i -c true") == 1 ]]
        [[ $(shown bob "bash -i -c true") == 0 ]]'
    expect "scp and the commands of ssh stay silent" '
        remote() { runuser -u alice -- "$1" -o StrictHostKeyChecking=no "${@:2}" 2>> /root/ssh.err || { cat /root/ssh.err; exit 1; }; }
        [[ $(remote ssh -p 2222 alice@localhost echo done) == "done" ]]
        remote scp -O -P 2222 alice@localhost:/etc/os-release /home/alice/copied
        cmp /etc/os-release /home/alice/copied
        if grep "apply --resume" /root/ssh.err; then exit 1; fi
        [[ $(remote ssh -tt -p 2222 alice@localhost "bash -i -c true" | grep -c "apply --resume") == 1 ]]
        [[ $(runuser -l alice -c "echo done") == "done" ]]'
    inside 'pkill -x sshd || true; userdel -r alice; userdel -r bob' || fail "the users of the reminder cannot be removed"

    # The list of files alone would miss a directory that the package does not own.
    expect "its removal leaves nothing" 'dnf remove -y pixodrome
        while read -r path; do [[ ! -e $path ]] || { echo "left: $path"; exit 1; }; done < /root/files
        left="$(find / -xdev -name "*pixodrome*" -not -path "/root/*" -not -path "/proc/*" -not -path "/sys/*")"
        [[ -z $left ]] || { echo "left: $left"; exit 1; }'

    expect "the older package installs, with what the newer one no longer has" 'dnf install -y /root/older.rpm
        test -x /usr/libexec/pixodrome/pixodrome-older
        if cmp /root/modifications.toml /usr/share/pixodrome/modifications.toml; then exit 1; fi'
    # As a change by hand: this file controls the DNF transactions.
    inside 'echo "a log" > /var/log/pixodrome/older.log
        echo "# changed" >> /etc/dnf/libdnf5-plugins/actions.d/pixodrome.actions' || fail "the older package cannot be used"
    expect "the newer package replaces it" 'dnf upgrade -y /root/pixodrome.rpm
        [[ $(rpm -q pixodrome) == "$(rpm -qp /root/pixodrome.rpm)" ]]'
    expect "the update leaves the files of the newer package only, unchanged" 'rpm -ql pixodrome | cmp - /root/files
        rpm -V pixodrome
        [[ ! -e /usr/libexec/pixodrome/pixodrome-older ]]
        cmp /root/modifications.toml /usr/share/pixodrome/modifications.toml
        left="$(find / -xdev -name "*pixodrome*.rpm?*" -not -path "/root/*" -not -path "/proc/*")"
        [[ -z $left ]] || { echo "left: $left"; exit 1; }'
    expect "the update keeps the logs" '[[ $(cat /var/log/pixodrome/older.log) == "a log" ]]
        [[ $(stat -c "%u:%g %a" /var/log/pixodrome) == "0:0 700" ]]'
    expect "the plan still works after the update" 'XDG_CURRENT_DESKTOP=GNOME pixodrome-cli plan --json | grep "\"retained\""'
    podman rm --force --time 0 "$container" > /dev/null
}

# The files of this directory, with another catalogue and one more script: what an
# older version can have. It is built first, as its number comes from the time.
mkdir "$work/older"
tar --create --directory "$here" --exclude ./.git --exclude ./target --exclude ./.claude . |
    tar --extract --directory "$work/older"
git init --quiet "$work/older"
sed -i 's/^Release: .*/Release: 0/' "$work/older/packaging/pixodrome.spec"
echo "# older" >> "$work/older/modifications.toml"
printf '#!/usr/bin/bash\n' > "$work/older/system/pixodrome-older"
"$work/older/packaging/build-rpm.sh" "$work/older-rpm"
older_rpm="$(echo "$work"/older-rpm/pixodrome-*.x86_64.rpm)"

# The same package for both: it must not depend on the version it was built on.
"$here/packaging/build-rpm.sh" "$work/rpm"
rpm="$(echo "$work"/rpm/pixodrome-*.x86_64.rpm)"
for version in "${versions[@]}"; do try_version "$version"; done
echo "ok   everything, $(date +%F)"
