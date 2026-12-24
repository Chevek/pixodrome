#!/usr/bin/bash
# Really replaces leftovers, or leaves them in place, in rootless containers of
# Fedora 44 and 45: installs them, runs the commands that the plan gives, then looks at the packages. Slow
# and needs the network, hence apart from the other tests.
#
#   tests/containers/leftovers.sh [44|45]... [CASE]...     default: everything
#
# A container has neither systemd nor a graphics card: a restarted service is
# only noted, and the card is a fake one, shown through /sys.
set -euo pipefail
here="$(cd "$(dirname "$0")/../.." && pwd)"
image=registry.fedoraproject.org/fedora
all_versions=(44 45)
all_cases=(lact mesa_freeworld codecs_new codecs_rpmfusion codecs_mesa)

# ───────────────────────────── The cases ─────────────────────────────

AMD="0x1002 0x744c"
# The package of the former script. No repository has it.
LACT_LIBADWAITA=https://github.com/ilya-zlobintsev/LACT/releases/download/v0.6.0/lact-libadwaita-0.6.0-0.x86_64.fedora-41.rpm

case_lact() {
    start "$AMD"
    prepare "dnf install -y $LACT_LIBADWAITA && systemctl enable lactd"
    expect_plan "leftover lact-libadwaita" "replaced by lact"
    expect_plan "state lact" to-do
    apply lact
    expect_installed lact
    expect_removed lact-libadwaita.x86_64
    expect "lactd is enabled" "systemctl is-enabled lactd"
    expect "a restart of lactd is asked for" "grep -qx 'restart lactd' /var/log/services-not-run"
    expect_plan "leftover lact-libadwaita" absent
    expect_plan "state lact" "done"
}

case_mesa_freeworld() {
    local drivers='mesa-{va,vulkan}-drivers-freeworld.{x86_64,i686}' # expanded in the container
    start "$AMD"
    prepare "dnf install -y https://mirrors.rpmfusion.org/free/fedora/rpmfusion-free-release-$version.noarch.rpm
        dnf install -y mesa-dri-drivers.{x86_64,i686}
        dnf install -y --allowerasing $drivers"
    expect_plan "leftover mesa-freeworld" "replaced by amd-codecs"
    expect_plan "state amd-codecs" to-do
    apply amd-codecs
    for package in mesa-{dri,vulkan}-drivers.{x86_64,i686}; do
        expect_installed "$package"
        expect "$package comes from Terra" "[[ \$(rpm -q --qf '%{vendor}' $package) == Terra ]]"
    done
    expect_removed mesa-{va,vulkan}-drivers-freeworld.{x86_64,i686}
    expect_plan "leftover mesa-freeworld" absent
    expect_plan "state amd-codecs" "done"
}

rpmfusion() { echo "dnf install -y https://mirrors.rpmfusion.org/$1/fedora/rpmfusion-$1-release-$version.noarch.rpm"; }
# A package outside the filter, not in the group of the codecs either, in its first
# version: an update exists in both versions of Fedora. Only files, without the
# repository: dnf does not know where it comes from.
OTHER=compat-ffmpeg4
old_other() {
    echo "rpm -q rpmfusion-free-release && known=1 || { known=; $(rpmfusion free); }
        dnf download --resolve --arch=x86_64 --arch=noarch --destdir=/root/other --disablerepo=rpmfusion-free-updates \\
            --setopt=rpmfusion-free.includepkgs= $OTHER
        [[ \$known ]] || dnf remove -y rpmfusion-free-release
        dnf install -y /root/other/*.rpm
        dnf repoquery --installed --qf '%{from_repo}' $OTHER | grep -x @commandline"
}
update_of_other="dnf repoquery --upgrades --refresh $OTHER | grep ."
filter_set="[[ \$(grep -c '^includepkgs=rpmfusion-free-release,ffmpeg,' /etc/dnf/repos.override.d/99-config_manager.repo) == 2 ]]"
no_filter="! grep '^includepkgs=.*ffmpeg' /etc/dnf/repos.override.d/99-config_manager.repo"

# A new machine, then the same with a package of RPM Fusion added in between.
case_codecs_new() {
    start "$AMD"
    prepare "dnf install -y ffmpeg-free"
    expect_plan "leftover rpmfusion-free-packages" absent
    apply multimedia-codecs
    expect "RPM Fusion free is filtered" "$filter_set"
    expect_plan "leftover rpmfusion-free-packages" absent
    expect_plan "state multimedia-codecs" "done"
    # From nonfree only, known to dnf or not.
    inside "$(rpmfusion nonfree); dnf install -y intel-media-driver" || fail "no package from nonfree"
    expect_plan "leftover rpmfusion-free-packages" absent
    run_again multimedia-codecs
    expect "RPM Fusion free is still filtered" "$filter_set"
    expect_plan "state multimedia-codecs" "done"

    inside "$(old_other)" || fail "$OTHER cannot be installed"
    expect "the filter hides the update of $OTHER" "! { $update_of_other; }"
    expect_whole
    expect_plan "state multimedia-codecs" to-do
    apply multimedia-codecs
    expect_updates
}

# A package installed before dnf knows the repository.
case_codecs_rpmfusion() {
    start "$AMD"
    prepare "$(old_other)"
    expect "dnf does not know RPM Fusion" "! dnf repo list --all | grep rpmfusion-free"
    expect_whole
    expect_plan "state multimedia-codecs" to-do
    apply multimedia-codecs
    expect_updates
    run_again multimedia-codecs
    expect_updates
}

# Mesa counts, although it is replaced. The codecs stay done afterwards.
case_codecs_mesa() {
    start "$AMD"
    prepare "$(rpmfusion free)
        dnf install -y mesa-dri-drivers
        dnf install -y --allowerasing mesa-{va,vulkan}-drivers-freeworld"
    expect_whole
    apply multimedia-codecs
    expect "RPM Fusion free is whole" "$no_filter"
    apply amd-codecs
    expect_plan "leftover mesa-freeworld" absent
    expect_plan "state multimedia-codecs" "done"
}

expect_whole() {
    expect_plan "leftover rpmfusion-free-packages" left-in-place
    expect_plan "reason rpmfusion-free-packages" "repository-kept-whole RPM Fusion free"
}

# The updates of the other package can be seen and installed.
expect_updates() {
    expect "RPM Fusion free is whole" "$no_filter"
    expect "the update of $OTHER is visible" "$update_of_other"
    expect "it can be installed" "dnf upgrade --assumeno $OTHER 2>&1 | grep -A3 '^Upgrading' | grep $OTHER"
    expect_whole
    expect_plan "state multimedia-codecs" "done"
}

# ───────────────────────────── The tools ─────────────────────────────

ok() { echo "ok   Fedora $version, $name: $1"; }
fail() {
    echo "FAIL Fedora $version, $name: $1"
    echo "     The last lines of the log:"
    tail -n 40 "$work/log" | sed 's/^/     /'
    exit 1
}

# A new container whose only graphics card is this one: "VENDOR DEVICE".
start() {
    local vendor device
    read -r vendor device <<< "$1"
    podman run --detach --rm --name "$container" \
        --tmpfs /sys/bus/pci/devices:rw,notmpcopyup "$image:$version" sleep infinity > "$work/log"
    podman cp "$cli" "$container:/usr/local/bin/pixodrome-cli"
    podman cp "$here/modifications.toml" "$container:/root/modifications.toml"
    # shellcheck disable=SC2016
    inside 'card=/sys/bus/pci/devices/0000:00:00.0
        mkdir "$card"
        echo "$1" > "$card/vendor"; echo "$2" > "$card/device"; echo 0x030000 > "$card/class"
        cat > /usr/local/bin/systemctl <<"END"
#!/usr/bin/bash
# Nothing runs the services here. The rest works without them.
if [[ $1 == @(start|stop|restart) ]]; then echo "$*" >> /var/log/services-not-run; exit; fi
exec /usr/bin/systemctl "$@"
END
        chmod +x /usr/local/bin/systemctl
        # The image lacks this group, which every real machine has and which the
        # commands of the catalogue upgrade.
        dnf install -y --setopt=install_weak_deps=False @core' "$vendor" "$device" || fail "the container is not ready"
}

# Runs a script as root in the container, as the commands of the catalogue.
inside() { podman exec --env TARGET_USER=root "$container" bash -e -c "$1" bash "${@:2}" >> "$work/log" 2>&1; }

packages() { podman exec "$container" rpm -qa --qf '%{name}.%{arch}\n' | sort -u; }

prepare() {
    inside "set -o pipefail; $1" || fail "the leftover cannot be installed"
    packages > "$work/before"
}

# Asks the plan, through the command, for one fact.
ask() {
    podman exec --env XDG_CURRENT_DESKTOP=GNOME "$container" \
        pixodrome-cli plan --json --catalogue /root/modifications.toml > "$work/plan.json"
    python3 -I - "$work/plan.json" "$@" <<'END'
import json, sys
plan = json.load(open(sys.argv[1]))
kind, wanted = sys.argv[2:]
retained = {entry["id"]: entry for entry in plan["retained"]}
if kind == "leftover":
    outcomes = {entry["id"]: entry["outcome"] for entry in plan["leftovers"]}
    outcome = outcomes.get(wanted, {"code": "absent"})
    print(outcome["code"], *(["by", outcome["by"]] if "by" in outcome else []))
elif kind == "reason":
    reason = next(entry["reason"] for entry in plan["leftovers"] if entry["id"] == wanted)
    print(*(reason[k] for k in sorted(reason)))
elif kind == "state":
    print(retained[wanted]["state"]["code"])
elif kind == "to-run":
    # With what it needs, in the order of the plan.
    needed, left = set(), [wanted]
    while left:
        needed.add(id := left.pop())
        left += retained[id]["requires"]
    print(*(id for id, entry in retained.items() if id in needed and entry["to_run"]))
elif kind == "commands":
    print(retained[wanted]["commands"])
END
}

expect_plan() {
    local question answer
    read -ra question <<< "$1"
    answer="$(ask "${question[@]}")" || fail "no plan"
    [[ $answer == "$2" ]] || fail "$1: expected $2, got $answer"
    ok "$1: $2"
}

# Runs the commands of a modification, after those of what it needs.
apply() {
    local ids id commands
    ids="$(ask to-run "$1")" || fail "no plan"
    [[ " $ids " == *" $1 "* ]] || fail "$1 is not to run"
    for id in $ids; do
        commands="$(ask commands "$id")" || fail "no plan"
        inside "$commands" || fail "the commands of $id failed"
        ok "the commands of $id succeed"
    done
    inside "dnf check" || fail "dnf check finds a problem"
    ok "dnf check finds no problem"
}

# Runs the commands of a modification that is already done.
run_again() {
    local commands
    commands="$(ask commands "$1")" || fail "no plan"
    inside "$commands" || fail "the commands of $1 failed the second time"
    ok "the commands of $1 succeed again"
}

expect() { if inside "$2"; then ok "$1"; else fail "not true: $1"; fi; }
expect_installed() { expect "$1 is installed" "rpm -q $1"; }

# The packages that are gone since the preparation: these ones and no other.
expect_removed() {
    local gone expected
    gone="$(packages | comm -23 "$work/before" - | xargs)"
    expected="$(printf '%s\n' "$@" | sort | xargs)"
    [[ $gone == "$expected" ]] || fail "expected to remove only $expected, removed $gone"
    ok "only removes $expected"
}

versions=() cases=()
for argument in "$@"; do
    if [[ " ${all_versions[*]} " == *" $argument "* ]]; then versions+=("$argument")
    elif [[ " ${all_cases[*]} " == *" $argument "* ]]; then cases+=("$argument")
    else echo "Neither a version (${all_versions[*]}) nor a case (${all_cases[*]}): $argument" >&2; exit 2; fi
done
[[ ${#versions[@]} -gt 0 ]] || versions=("${all_versions[@]}")
[[ ${#cases[@]} -gt 0 ]] || cases=("${all_cases[@]}")

[[ $EUID -ne 0 ]] || { echo "Not as root: the containers must be rootless." >&2; exit 2; }
work="$(mktemp -d)"
container="pixodrome-leftovers-$$"
pulled=()
# Only what this script created.
clean() {
    podman rm --force --ignore --time 0 "$container" > /dev/null
    [[ ${#pulled[@]} -eq 0 ]] || podman rmi "${pulled[@]}" > /dev/null || true
    rm -rf "$work"
}
trap clean EXIT

cargo build --locked --quiet --manifest-path "$here/Cargo.toml" --package pixodrome-cli --target-dir "$here/target"
cli="$here/target/debug/pixodrome-cli"

for version in "${versions[@]}"; do
    if ! podman image exists "$image:$version"; then
        podman pull --quiet "$image:$version" > /dev/null
        pulled+=("$image:$version")
    fi
    for name in "${cases[@]}"; do
        "case_$name"
        podman rm --force --time 0 "$container" > /dev/null
    done
done
echo "ok   everything, $(date +%F)"
