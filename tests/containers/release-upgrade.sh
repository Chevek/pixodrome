#!/usr/bin/bash
# Really upgrades a computer that Pixodrome prepared to the next version of Fedora, in rootless
# containers: from each version that Pixodrome accepts to the next one, if it is accepted too. A
# version added to SUPPORTED_FEDORA is thus tried without a change here. Slow and needs the network,
# hence apart from the other tests.
#
#   tests/containers/release-upgrade.sh [OPTION]... [VERSION]... [CASE]...     default: everything
#
#   VERSION         the one before the upgrade: 44 for the upgrade from 44 to 45
#   --jobs N        containers at the same time, all versions together
#   --compilers N   compilers at the same time in each container
#   --part K/N      only one of N parts of the cases, that take about the same time
#   --list          only shows the versions and the cases that would run
#
#   no_nvidia           an AMD card, with what the catalogue installs for it and the tools of
#                       CachyOS. Everything must stay
#   lost_repositories   the same computer, when no other repository than those of Fedora has the
#                       next version: DNF refuses, but GNOME Software and Discover remove what is in
#                       the way. The plan must offer it again
#
# Two results are not the same: "FAIL", for example an upgrade that DNF refuses, and "NOT TRIED", when
# a repository does not answer or a package cannot be downloaded. Both end the script with 1.
#
# The transaction that a restart would run is run at once. So nothing here says that the computer
# starts, and it has no kernel. GNOME Software and Discover are only imitated, by --allowerasing.
#
# The containers, the plan and what is kept between the runs are those of leftovers.sh: its head
# explains them. A new case is a function case_NAME here, its name in all_cases, and a line in
# .github/workflows/containers.yml: tests/containers-common.sh checks that. If it takes more than
# 1 minute, its length goes to minutes.
#
# Never try these commands outside a container: they upgrade the computer.
set -euo pipefail
here="$(cd "$(dirname "$0")/../.." && pwd)"
# shellcheck source=tests/containers/common.sh
. "$here/tests/containers/common.sh"

read -ra accepted <<< "$(sed -n 's/^pub const SUPPORTED_FEDORA: .* = \[\(.*\)\];$/\1/p' "$here/crates/engine/src/analysis.rs" | tr -d ,)"
all_versions=()
for version in "${accepted[@]}"; do
    [[ " ${accepted[*]} " != *" $((version + 1)) "* ]] || all_versions+=("$version")
done
[[ ${#all_versions[@]} -gt 0 ]] || usage "No accepted version is followed by another one: ${accepted[*]}"
all_cases=(no_nvidia lost_repositories)
# For leftovers/runs.sh and leftovers/container.sh.
# shellcheck disable=SC2034
declare -A minutes=([no_nvidia]=2 [lost_repositories]=3) beginnings=()

# Read whole now, as this file is: they may change during the run.
# shellcheck source=tests/containers/leftovers/container.sh
. "$here/tests/containers/leftovers/container.sh"
# shellcheck source=tests/containers/leftovers/runs.sh
. "$here/tests/containers/leftovers/runs.sh"

# ───────────────────────────── The upgrade ─────────────────────────────

# Downloads the upgrade, with these options of DNF. Sets result: ready, refused by DNF, or no-answer
# from a repository. DNF only says the last one for some repositories: it leaves out the others, as that
# of Terra, then refuses the upgrade for want of their packages. So all of them are asked first.
download_upgrade() {
    result=ready
    # makecache removes nothing, and refuses this option.
    ask_dnf "makecache --releasever=$next --refresh '--setopt=*.skip_if_unavailable=False' ${*/#--allowerasing/}"
    [[ $result != refused ]] || fail "the repositories cannot be asked"
    [[ $result != ready ]] || ask_dnf "system-upgrade download -y --releasever=$next $*"
}
ask_dnf() {
    inside "LC_ALL=C dnf $1 > /root/answer 2>&1 || { cat /root/answer; false; }" || {
        result=refused
        ! inside "grep '^Failed to download' /root/answer" || result=no-answer
    }
}

# Upgrades the computer, with these options of DNF, and keeps what it was in before-* of $work.
upgrade() {
    download_upgrade "$@"
    case $result in
        no-answer)
            echo "NOT TRIED Fedora $version, $name: a repository does not answer for Fedora $next"
            tail -n 5 "$work/log"
            exit 1 ;;
        refused) fail "DNF refuses the upgrade to Fedora $next" ;;
    esac
    packages > "$work/before"
    enabled_repositories > "$work/before-repositories"
    ask "done" > "$work/before-done" || fail "no plan"
    # What the restart runs.
    inside 'export DNF_SYSTEM_UPGRADE_NO_REBOOT=1
        dnf offline reboot -y; dnf5 offline _execute' || fail "the transaction of the upgrade fails"
    expect "Fedora is $next" ". /etc/os-release; [[ \$VERSION_ID == $next && \$(rpm -E %fedora) == $next ]]"
    expect_plan fedora "$next"
    expect "dnf check finds no problem" "dnf check"
}

enabled_repositories() { podman exec "$container" dnf -q repo info --json 2>> "$work/log"; }

# What the upgrade removed. A package that a new one replaces, by its content or its name, is not
# among them: Fedora does that in every version.
removed_by_upgrade() {
    podman exec "$container" dnf history info last --json > "$work/upgrade"
    python3 -I -c 'import json, sys
print(*sorted({p["nevra"].rsplit("-", 2)[0] for t in json.load(sys.stdin) for p in t["packages"] if p["action"] == "Remove"}))' \
        < "$work/upgrade"
}
# These packages and no other.
expect_only_removed() {
    local removed expected
    removed="$(removed_by_upgrade)" || fail "the history of DNF cannot be read"
    expected="$(printf '%s\n' "$@" | LC_ALL=C sort | xargs)"
    [[ $removed == "$expected" ]] || fail "expected to remove ${expected:-nothing}, removed ${removed:-nothing}"
    ok "the upgrade removes ${expected:-nothing}"
    echo "     replaced by others: $(packages | comm -23 "$work/before" - | xargs)"
}

# Each repository is still there, with the same settings, and has the packages of the new version.
expect_repositories() {
    enabled_repositories > "$work/after-repositories"
    python3 -I - "$work"/{before,after}-repositories "$version" "$next" <<'END_PYTHON' || fail "the repositories are not the same"
import json, re, sys
before, after = ({repo["id"]: repo for repo in json.load(open(path))} for path in sys.argv[1:3])
old, new = (re.compile(rf"(?<!\d){version}(?!\d)") for version in sys.argv[3:])
wrong = [f"{id} is no longer enabled" for id in before.keys() - after.keys()]
wrong += [f"{id} is enabled" for id in after.keys() - before.keys()]
for id in before.keys() & after.keys():
    for setting in "priority", "exclude_pkgs", "include_pkgs", "pkg_gpgcheck", "repo_gpgcheck":
        was, now = before[id][setting], after[id][setting]
        if was != now:
            wrong.append(f"{setting} of {id} was {was}, and is {now}")
    addresses = [a for a in (*after[id]["base_url"], after[id]["metalink"], after[id]["mirrorlist"]) if a]
    if not addresses or not all(new.search(a) and not old.search(a) for a in addresses):
        wrong.append(f"{id} is not for the new version: {addresses}")
print(*(f"     {line}" for line in wrong), sep="\n", end="\n" if wrong else "")
sys.exit(bool(wrong))
END_PYTHON
    ok "the repositories have the same settings, for Fedora $next"
}

# All that was done before the upgrade.
expect_still_done() {
    local id
    for id in $(< "$work/before-done"); do expect_plan "state $id" "done"; done
}

# The lists of the next version are not for the other cases of this one: find_beginning reads them.
# The packages of both are kept.
note_lists() { inside 'cd /var/cache/libdnf5; ls -d */repodata > /root/lists' || fail "the lists of the repositories cannot be read"; }
forget_new_lists() {
    inside 'cd /var/cache/libdnf5; ls -d */repodata | grep -vxFf /root/lists | xargs -d "\n" rm -r' ||
        fail "the lists of the repositories cannot be removed"
}

# ───────────────────────────── The cases ─────────────────────────────

# A computer with an AMD card, and what the catalogue installs for it.
prepare_amd() {
    local id
    next=$((version + 1))
    start "0x1002 0x744c"
    # Its tools are only offered with a kernel of CachyOS, which stays to do here.
    add_cachyos_kernel
    for id in terra dnf-parallel-downloads multimedia-codecs amd-codecs lact ananicy-cpp sched-ext; do
        # Another one may have needed it.
        [[ $(ask state "$id") == "done" ]] || apply "$id"
        expect_plan "state $id" "done"
    done
    note_lists
}

case_no_nvidia() {
    prepare_amd
    upgrade
    expect_only_removed ""
    expect_repositories
    expect_still_done
    forget_new_lists
}

case_lost_repositories() {
    local id removed lost="'--setopt=terra*.enabled=0' '--setopt=rpmfusion*.enabled=0' '--setopt=copr*.enabled=0'"
    prepare_amd
    download_upgrade --setopt=terra.{metalink,mirrorlist}= --setopt=terra.baseurl=http://127.0.0.1:9/
    [[ $result == no-answer ]] || fail "a repository that does not answer gives: $result"
    ok "a repository that does not answer is not a refused upgrade"
    download_upgrade "$lost"
    [[ $result == refused ]] || fail "without the other repositories, the upgrade is: $result"
    ok "without the other repositories, DNF refuses the upgrade"

    upgrade "$lost" --allowerasing
    removed="$(removed_by_upgrade)" || fail "the history of DNF cannot be read"
    [[ " $removed " == *" rpmfusion-free-release "* && " $removed " == *" terra-release "* ]] ||
        fail "the upgrade only removes ${removed:-nothing}"
    ok "the upgrade removes $removed"
    for id in terra multimedia-codecs amd-codecs; do expect_plan "state $id" to-do; done
    # Now that the repositories answer again.
    for id in multimedia-codecs amd-codecs ananicy-cpp; do apply "$id"; done
    expect_repositories
    expect_still_done
    forget_new_lists
}

read_options "$@"
main; eval exit
