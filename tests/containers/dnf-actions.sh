#!/usr/bin/bash
# Tries the control of the DNF transactions (ADR 0007) in rootless containers of
# Fedora 44 and 45: the program and the file that the package installs, with the real
# DNF, RPM and actions plugin of libdnf5. The packages are small ones made here, and
# so are the kernels. Needs the network, hence apart from the other tests.
#
#   tests/containers/dnf-actions.sh [44|45]...     default: both
#
# A dnf belongs to Pixodrome when PIXODROME_TRANSACTIONS is in its environment. It
# names a directory with:
#   removes              the names of the packages that may be removed, one per line
#   transactions.jsonl   what the control read and answered, one line per transaction
set -euo pipefail
here="$(cd "$(dirname "$0")/../.." && pwd)"
# shellcheck source=tests/containers/common.sh
. "$here/tests/containers/common.sh"
image=registry.fedoraproject.org/fedora
all_versions=(44 45)
tools="dnf install -y --setopt=install_weak_deps=False rpm-build createrepo_c python3"

# ───────────────────────── What runs in the container ─────────────────────────

# Whether the control works: absent, disabled, no-answer or blocks. Nothing is ever
# removed: --assumeno stops DNF if the hook does not.
# shellcheck disable=SC2016
STATE='
if ! rpm -q libdnf5-plugin-actions > /dev/null || [[ ! -e /usr/lib64/libdnf5/plugins/actions.so ]]; then echo absent; exit; fi
# A disabled plugin is listed too, as version 0.0.0.
loaded="$(LC_ALL=C dnf --version | sed -n "/^Loaded libdnf5 plugins:/,\$p" | grep -A 1 "name: actions\$" || true)"
if [[ $loaded != *version:* || $loaded == *"version: 0.0.0"* ]]; then echo disabled; exit; fi
directory="$(mktemp -d)"; touch "$directory/removes"
# Its own message must come back through DNF: --assumeno fails in every case.
answer="$(PIXODROME_TRANSACTIONS="$directory" dnf remove --assumeno libdnf5-plugin-actions 2>&1 || true)"
if [[ $answer == *"Pixodrome ["*libdnf5-plugin-actions* ]] && grep -q libdnf5-plugin-actions "$directory/transactions.jsonl"
then echo blocks; else echo no-answer; fi
rm -r "$directory"
'

# Packages of nothing: NAME VERSION ARCH, then lines for the description.
# shellcheck disable=SC2016
PACKAGES='
make() {
    printf "%s\n" "Name: $1" "Version: $2" "Release: 1" "Summary: Test" "License: MIT" "${@:4}" \
        "%description" "Test" "%files" > /root/one.spec
    rpmbuild -bb --quiet --target "$3" --define "_rpmdir /root/repo" /root/one.spec
}
machine="$(uname -m)"
for number in 1 2; do make updated $number "$machine"; done
make changes-arch 1 noarch; make changes-arch 2 "$machine"
make old-name 1 "$machine"; make new-name 1 "$machine" "Obsoletes: old-name"
make application 1 "$machine" "Requires: library"; make library 1 "$machine"
make rival 1 "$machine" "Conflicts: library"
make alone 1 "$machine"
make starts-later 1 "$machine" "%posttrans" "echo \"\$PIXODROME_TRANSACTIONS\" > /root/inherited"
for number in 1 2 3 4 5; do
    make kernel-core $number "$machine" "Provides: installonlypkg(kernel)" "Provides: kernel-uname-r = $number-1.$machine"
    make kmod-test-$number 1 "$machine" "Requires: kernel-uname-r = $number-1.$machine"
done
createrepo_c --quiet /root/repo
printf "%s\n" "[local]" "name=local" "baseurl=file:///root/repo" "gpgcheck=0" > /root/local.repo
'

# ───────────────────────────────── The tools ─────────────────────────────────

ok() { echo "ok   Fedora $version: $1"; }
fail() {
    echo "FAIL Fedora $version: $1"
    echo "     The last lines of the log:"
    tail -n 40 "$work/log" | sed 's/^/     /'
    exit 1
}

# "! command" would not end a script run with "bash -e".
refute='refute() { if "$@"; then echo "succeeds: $*"; return 1; fi; }'
inside() { podman exec "$container" bash -e -o pipefail -c "$refute; $1" bash "${@:2}" >> "$work/log" 2>&1; }

# With the number that RPM gives to each installation: two of them can end in the same second.
installed() { podman exec "$container" rpm -qa --qf '%{nevra} %{dbinstance}\n' | sort; }

prepare() { inside "$1" || fail "cannot prepare: $1"; }

expect() { if inside "$2"; then ok "$1"; else fail "$1"; fi; }

# As Pixodrome does: the declared packages, then the commands.
as_pixodrome() {
    # shellcheck disable=SC2016
    inside 'rm -rf /run/transactions; mkdir /run/transactions; printf "%s\n" $1 > /run/transactions/removes
        export PIXODROME_TRANSACTIONS=/run/transactions
        eval "$2"' "$1" "$2"
}

# What the control read, for each transaction: "NAME VERSION KIND" of each package,
# sorted, without the old versions.
read_packages() {
    podman exec "$container" python3 -I -c '
import json
for line in open("/run/transactions/transactions.jsonl"):
    transaction = json.loads(line)["transaction"]
    kinds = [(p, p["cause"]) for p in transaction["removed"]] + [(p, "install") for p in transaction["installed"]]
    kinds += [(p, "{} from {}".format(p["change"], p["from"])) for p in transaction["updated"]]
    print(", ".join(sorted("{} {} {}".format(p["name"], p["version"], kind) for p, kind in kinds)))' 2>> "$work/log"
}

expect_read() {
    local read
    read="$(read_packages)" || fail "the hook wrote nothing"
    [[ $read == "$1" ]] || fail "expected to read: $1, got: $read"
    ok "it reads: $1"
}

# DECLARED, COMMANDS, what the hook must read.
expect_accepted() {
    local before
    before="$(installed)"
    as_pixodrome "$1" "$2" || fail "blocked: $2"
    [[ $(installed) != "$before" ]] || fail "nothing changed: $2"
    ok "accepted, with \"$1\" declared: $2"
    expect_read "$3"
}

# DECLARED, COMMANDS, the packages that the message must name.
expect_blocked() {
    local before
    before="$(installed)"
    : > "$work/log"
    if as_pixodrome "$1" "$2"; then fail "not blocked: $2"; fi
    grep -q "Pixodrome \[transactions\] blocks these removals, not declared .*: ${3// /, }\$" "$work/log" || fail "failed for another reason: $2"
    [[ $(installed) == "$before" ]] || fail "blocked, but something changed: $2"
    ok "blocked because of \"$3\", and nothing changed: $2"
}

# The control is broken in some way: WHY, how to break it. It must block all the same.
expect_closed() {
    local before
    before="$(installed)"
    prepare "cp /usr/libexec/pixodrome/pixodrome-transaction-check /root/kept; $2"
    if as_pixodrome "alone" "dnf remove -y alone"; then fail "$1: the transaction goes on"; fi
    [[ $(installed) == "$before" ]] || fail "$1: something changed"
    ok "$1: the transaction is blocked"
    expect_state no-answer
    expect "$1: dnf outside Pixodrome works" "dnf remove -y alone; dnf install -y alone"
    prepare "mv /root/kept /usr/libexec/pixodrome/pixodrome-transaction-check; chmod +x /usr/libexec/pixodrome/pixodrome-transaction-check"
}

# Here DNF goes on, whatever the hook says: only asking for the state finds it.
expect_open() {
    prepare "$2"
    as_pixodrome "" "dnf remove -y alone" || fail "$1: the transaction is blocked"
    ok "$1: the transaction is NOT blocked, a control beforehand is needed"
    prepare "dnf install -y alone"
    expect_state "$3"
    prepare "$4"
    expect_state blocks
}

expect_state() {
    local before state
    before="$(installed)"
    state="$(podman exec "$container" bash -c "$STATE" 2>> "$work/log")" || fail "no state"
    [[ $state == "$1" ]] || fail "expected the state $1, got $state"
    [[ $(installed) == "$before" ]] || fail "asking for the state changed something"
    ok "the state is $1"
}

# ───────────────────────────────── The trial ─────────────────────────────────

try() {
    local actions=/etc/dnf/libdnf5-plugins/actions.d/pixodrome.actions command
    prepare "$tools"
    prepare "$PACKAGES"
    expect_state absent
    # Then only the packages made here: DNF needs no network any more.
    prepare "dnf install -y libdnf5-plugin-actions; cp /etc/dnf/dnf.conf /root/
        mkdir -p /root/repos /etc/dnf/libdnf5.conf.d; mv /root/local.repo /root/repos/
        printf '[main]\nreposdir=/root/repos\n' > /etc/dnf/libdnf5.conf.d/90-tests.conf"
    expect_state no-answer
    prepare "mkdir -p /usr/libexec/pixodrome"
    podman cp "$here/packaging/pixodrome.actions" "$container:$actions"
    podman cp "$program" "$container:/usr/libexec/pixodrome/"
    expect_state blocks
    podman exec "$container" rpm -q dnf5 libdnf5-plugin-actions rpm

    # Every action.
    expect_accepted "" "dnf install -y --exclude=new-name updated-1 changes-arch-1 old-name application alone" \
        "alone 1-1 install, application 1-1 install, changes-arch 1-1 install, library 1-1 install, old-name 1-1 install, updated 1-1 install"
    expect_accepted "" "dnf upgrade -y updated" "updated 2-1 upgrade from 1-1"
    expect_accepted "" "dnf downgrade -y updated" "updated 1-1 downgrade from 2-1"
    expect_accepted "" "dnf reinstall -y alone" "alone 1-1 reinstall from 1-1"
    expect_accepted "" "dnf upgrade -y changes-arch" "changes-arch 2-1 upgrade from 1-1"
    expect_blocked "" "dnf install -y new-name" old-name
    expect_accepted old-name "dnf install -y new-name" "new-name 1-1 install, old-name 1-1 replaced"

    # A removal, whichever way it comes.
    expect_blocked "" "dnf remove -y alone" alone
    expect_blocked "library" "dnf remove -y library" application
    expect_blocked "" "dnf install -y --allowerasing rival" "application library"
    expect_blocked "library" "dnf swap -y library rival --allowerasing" application
    expect_blocked "application" "dnf remove -y --setopt=clean_requirements_on_remove=True application" library
    expect "outside Pixodrome, dnf still removes what nothing needs any more" \
        "{ dnf remove --assumeno application 2>&1 || true; } | grep -A 1 'unused dependencies' | grep library"
    # The library stays, although nothing needs it any more.
    expect_accepted "application" "dnf remove -y application" \
        "application 1-1 removed"
    expect_accepted "library" "dnf swap -y library rival" "library 1-1 removed, rival 1-1 install"

    # A script that Pixodrome runs, then the same outside Pixodrome.
    prepare "printf '%s\n' '#!/usr/bin/bash' 'dnf remove -y alone' > /root/script; chmod +x /root/script"
    expect_blocked "" "/root/script" alone
    expect "the same script outside Pixodrome is not blocked" "/root/script; refute rpm -q alone"
    prepare "dnf install -y alone"
    expect "an empty variable still counts as Pixodrome" "refute env PIXODROME_TRANSACTIONS= dnf remove -y alone; rpm -q alone"
    expect "env -i takes a dnf out of the control" "PIXODROME_TRANSACTIONS=/run/transactions env -i /usr/bin/dnf remove -y alone; refute rpm -q alone"
    prepare "dnf install -y alone"
    # As akmod-nvidia, which starts akmods in the background, and akmods starts dnf.
    expect_accepted "" "dnf install -y starts-later" "starts-later 1-1 install"
    expect "what a package runs at its installation counts as Pixodrome too" "grep -x /run/transactions /root/inherited"

    # The old kernels. The first one has a module of its own.
    prepare "dnf install -y kernel-core-1 kmod-test-1; dnf install -y kernel-core-2; dnf install -y kernel-core-3"
    expect_accepted "" "dnf upgrade -y kernel-core" \
        "kernel-core 1-1 old-kernel, kernel-core 5-1 install, kmod-test-1 1-1 old-kernel"
    expect_blocked "" "dnf remove -y kernel-core-2" kernel-core
    expect_blocked "" "dnf do -y --action=remove kernel-core-2 --action=remove kernel-core-3 --action=install kernel-core-4" kernel-core

    # Broken controls.
    expect_closed "the hook is missing" "rm /usr/libexec/pixodrome/pixodrome-transaction-check"
    expect_closed "the hook cannot be executed" "chmod -x /usr/libexec/pixodrome/pixodrome-transaction-check"
    expect_closed "the hook fails" "printf '#!/usr/bin/sh\nexit 3\n' > /usr/libexec/pixodrome/pixodrome-transaction-check"
    expect_closed "the hook is killed" "printf '#!/usr/bin/sh\nkill -9 \$\$\n' > /usr/libexec/pixodrome/pixodrome-transaction-check"
    # A plugin that never answers is tried in crates/application/tests.
    expect_closed "the hook answers nonsense" "printf '#!/usr/bin/sh\necho nonsense\n' > /usr/libexec/pixodrome/pixodrome-transaction-check"
    expect "the declared removals cannot be read: the transaction is blocked" \
        "refute env PIXODROME_TRANSACTIONS=/nowhere dnf remove -y alone; rpm -q alone"

    # What lets everything through.
    expect_open "the plugin is disabled in its file" \
        "sed -i 's/^enabled.*/enabled = 0/' /etc/dnf/libdnf5-plugins/actions.conf" disabled \
        "sed -i 's/^enabled.*/enabled = 1/' /etc/dnf/libdnf5-plugins/actions.conf"
    expect_open "all plugins are disabled in dnf.conf" \
        "printf '[main]\nplugins=0\n' > /etc/dnf/dnf.conf" disabled "cp /root/dnf.conf /etc/dnf/dnf.conf"
    expect_open "the .actions file is missing" "mv $actions /root/kept" no-answer "mv /root/kept $actions"
    expect_open "raise_error is missing" "cp $actions /root/kept; sed -i 's/ raise_error=1//' $actions" no-answer \
        "mv /root/kept $actions"
    expect_open "the hook accepts everything" \
        "cp /usr/libexec/pixodrome/pixodrome-transaction-check /root/kept; printf '#!/usr/bin/sh\n' > /usr/libexec/pixodrome/pixodrome-transaction-check" no-answer \
        "mv /root/kept /usr/libexec/pixodrome/pixodrome-transaction-check"
    # The plugin only logs it, then forgets the line.
    # shellcheck disable=SC2016
    expect_open "the line has an unknown variable" "cp $actions /root/kept; sed -i '/^goal/s/\$/ \${nope}/' $actions" no-answer \
        "mv /root/kept $actions"
    # The state cannot see these: they only concern one command.
    for command in "dnf --no-plugins" "dnf --disable-plugin=actions" "dnf --setopt=pluginconfpath=/nowhere" \
        "env LIBDNF_PLUGINS_CONFIG_DIR=/nowhere dnf"; do
        as_pixodrome "" "$command remove -y alone" || fail "$command is blocked"
        expect "$command is NOT controlled, and the hook leaves no trace" \
            "refute rpm -q alone; [[ ! -e /run/transactions/transactions.jsonl ]]"
        prepare "dnf install -y alone"
    done
    expect "a syntax error in the file of another program: no dnf works" \
        "echo nonsense > /etc/dnf/libdnf5-plugins/actions.d/another.actions; refute dnf remove -y alone; rpm -q alone
        rm /etc/dnf/libdnf5-plugins/actions.d/another.actions"
    # Nothing to do: the hook is called all the same.
    as_pixodrome "" "dnf install -y alone" || fail "nothing to do, but blocked"
    expect_read ""
    prepare "mv /usr/lib64/libdnf5/plugins/actions.so /root/"
    expect_state absent
    expect "without the file of the plugin, no dnf works" "refute dnf remove -y alone; rpm -q alone"
}

# ───────────────────────────────── The runs ──────────────────────────────────

cargo build --locked --quiet --manifest-path "$here/Cargo.toml" --package pixodrome-application --target-dir "$here/target"
program="$here/target/debug/pixodrome-transaction-check"

versions=()
for argument in "$@"; do
    [[ " ${all_versions[*]} " == *" $argument "* ]] || { echo "Not a version (${all_versions[*]}): $argument" >&2; exit 2; }
    versions+=("$argument")
done
[[ ${#versions[@]} -gt 0 ]] || versions=("${all_versions[@]}")
[[ $EUID -ne 0 ]] || { echo "Not as root: the containers must be rootless." >&2; exit 2; }

# Only what this script created.
clean() {
    podman rm --force --ignore --time 0 "$container" > /dev/null
    [[ -z $pulled ]] || podman rmi --ignore "$pulled" > /dev/null || true
    rm -rf "$work"
}

# One version, in a subshell.
try_version() {
    version="$1" pulled=""
    work="$(mktemp -d)" container="pixodrome-dnf-actions-$$-$version"
    trap clean EXIT
    trap 'exit 130' INT TERM
    if ! podman image exists "$image:$version"; then
        podman pull --quiet "$image:$version" > /dev/null
        pulled="$image:$version"
    fi
    wait_for_memory "Fedora $version" || fail "the memory is short"
    prepare_image "$version" "$tools" || fail "the image cannot be prepared"
    podman run --detach --rm --init --name "$container" "$image" sleep infinity > "$work/log"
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
