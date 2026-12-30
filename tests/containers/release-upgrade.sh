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
#   performance         an NVIDIA card with the driver of Terra, a kernel of CachyOS, and that of
#                       Fedora by default: each new kernel waits for its module
#   protected_games     the same card with the signed driver and Secure Boot: its kernel and itself
#                       stay those of the version before, until its commands run again. The plan
#                       says so, even without the network, until then
#   driver_change       from "Performance" to the signed driver: what built the module leaves, as DNF
#                       would refuse the upgrade because of it. Then back, and again
#
# Two results are not the same: "FAIL", for example an upgrade that DNF refuses, and "NOT TRIED", when
# a repository or the registry of Universal Blue does not answer, a package cannot be downloaded, or
# Universal Blue has nothing newer for the next version. Both end the script with 1.
#
# The transaction that a restart would run is run at once, and so is what akmods does at the next
# start. So nothing here says that the computer starts: neither that a kernel starts, nor that a
# module loads, nor that anything is displayed. The first two cases have no kernel. In the others,
# the card, the kernel in use, the firmware and its keys are false ones; the kernels, the modules,
# grubby and the variables of GRUB are real. GNOME Software and Discover are only imitated, by
# --allowerasing.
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
all_cases=(no_nvidia lost_repositories performance protected_games driver_change)
# For leftovers/runs.sh and leftovers/container.sh.
# shellcheck disable=SC2034
declare -A minutes=([no_nvidia]=2 [lost_repositories]=3 [performance]=5 [protected_games]=4 [driver_change]=4)
# shellcheck disable=SC2034
declare -A beginnings=([performance]="tools menu last:core,modules,devel-matched" [protected_games]="tools menu last:core,modules" [driver_change]="tools menu last:core,modules")

# Read whole now, as this file is: they may change during the run.
# shellcheck source=tests/containers/leftovers/container.sh
. "$here/tests/containers/leftovers/container.sh"
# shellcheck source=tests/containers/leftovers/runs.sh
. "$here/tests/containers/leftovers/runs.sh"
# Only for their tools: the cases of these two are not run here.
# shellcheck source=tests/containers/leftovers/nvidia.sh
. "$here/tests/containers/leftovers/nvidia.sh"
# shellcheck source=tests/containers/leftovers/kernels.sh
. "$here/tests/containers/leftovers/kernels.sh"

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

# Nothing says that the upgrade fails.
end_untried() {
    echo "NOT TRIED Fedora $version, $name: $1"
    tail -n 5 "$work/log"
    exit 1
}

# The upgrade brings the real tools again in place of the false ones, which are all scripts.
keep_false_tools() {
    # shellcheck disable=SC2016
    inside 'mkdir /root/false
        for tool in uname skopeo mokutil systemd-run; do
            if [[ -e /usr/bin/$tool && $(head -c 2 "/usr/bin/$tool" | tr -d "\0") == "#!" ]]; then cp -a "/usr/bin/$tool" /root/false/; fi
        done' || fail "the false tools cannot be kept"
}
put_false_tools_back() {
    # shellcheck disable=SC2016
    inside 'for tool in $(ls /root/false); do
            if cmp -s "/root/false/$tool" "/usr/bin/$tool"; then continue; fi
            if [[ -e /usr/bin/$tool.real ]]; then mv "/usr/bin/$tool" "/usr/bin/$tool.real"; fi
            cp -a "/root/false/$tool" /usr/bin/
        done' || fail "the false tools cannot be put back"
}

# Upgrades the computer, with these options of DNF, and keeps what it was in before-* of $work.
upgrade() {
    download_upgrade "$@"
    case $result in
        no-answer) end_untried "a repository does not answer for Fedora $next" ;;
        refused) fail "DNF refuses the upgrade to Fedora $next" ;;
    esac
    packages > "$work/before"
    enabled_repositories > "$work/before-repositories"
    ask "done" > "$work/before-done" || fail "no plan"
    keep_false_tools
    # What the restart runs.
    inside 'export DNF_SYSTEM_UPGRADE_NO_REBOOT=1
        dnf offline reboot -y; dnf5 offline _execute' || fail "the transaction of the upgrade fails"
    put_false_tools_back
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

# ───────────────────── The computers with an NVIDIA card ─────────────────────

# Runs these commands of a modification, and sets result as download_upgrade does. What does not
# answer may be the registry of Universal Blue too: its messages are those that pixodrome-nvidia-signed
# knows, and those of a server that is overloaded.
try_commands() {
    local before
    before="$(wc -l < "$work/log")"
    result=ready
    ! as_pixodrome "$1" "$2" || return 0
    result=refused
    tail -n "+$((before + 1))" "$work/log" > "$work/answer"
    if grep -E "$broken_download" "$work/answer" >> "$work/log"; then result=no-answer; return; fi
    # DNF leaves out a repository such as that of Terra, even the one that the first command names, then
    # only says that a package is missing.
    inside "dnf makecache --refresh '--setopt=*.skip_if_unavailable=False' \
        --repofrompath 'wanted,https://repos.fyralabs.com/terra\$releasever'" || result=no-answer
}
broken_download='^Failed to download|(dial|read|write) tcp|no such host|i/o timeout|TLS handshake timeout'
broken_download+='|context deadline exceeded|unexpected EOF|toomanyrequests|HTTP status: 5'
expect_commands() {
    try_commands "$1" "$2"
    case $result in
        no-answer) end_untried "what the commands of $1 download does not answer" ;;
        refused) fail "the commands of $1 failed" ;;
    esac
    ok "the commands of $1 succeed"
}
# As apply, with this difference. The second argument: its commands, if they are not those of the plan.
apply_from_network() {
    local ids id commands own
    ids="$(ask to-run "$1")" || fail "no plan"
    own="${2:-$(ask commands "$1")}" || fail "no plan"
    [[ " $ids " == *" $1 "* ]] || fail "$1 is not to run"
    for id in $ids; do
        commands="$own"
        [[ $id == "$1" ]] || commands="$(ask commands "$id")" || fail "no plan"
        expect_commands "$id" "$commands"
    done
    expect "dnf check finds no problem" "dnf check"
    expect_plan "state $1" "done"
}
# From now on, nothing answers under this name, and what the registry has said is forgotten.
hide_host() {
    # shellcheck disable=SC2016
    inside 'echo "127.0.0.1 $1" >> /etc/hosts; rm -rf /var/cache/inspected/*' "$1" || fail "$1 cannot be hidden"
}
show_host() {
    # In place: the file is a mount.
    # shellcheck disable=SC2016
    inside 'grep -vxF "127.0.0.1 $1" /etc/hosts > /root/hosts; cat /root/hosts > /etc/hosts' "$1" || fail "$1 cannot be shown"
}

# A computer with this card, Pixodrome, the startup menu of Fedora with the real grubby, and the last
# kernel of its version, in $last: the packages kernel-... of the second argument.
start_nvidia() {
    local package packages=""
    next=$((version + 1))
    start "$1"
    install_pixodrome
    once menu || fail "no startup menu"
    prepare "rm /usr/bin/grubby; dnf reinstall -y grubby"
    last="$(versions_of kernel-core | tail -n 1)"
    for package in $2; do packages+=" kernel-$package-$last"; done
    install_kernel "${packages# }"
    restart_on "$last"
}
restart_on() {
    inside "rm -f /run/pixodrome-next-kernel"
    show_running_kernel "$1.x86_64"
}

# "Performance" alone, whose module is built for the kernel $last.
apply_performance() {
    local commands
    choices=(--add nvidia-driver)
    # Only a look at Terra can fail here.
    commands="$(terra_commands "")" || end_untried "Terra does not answer"
    apply_from_network nvidia-driver "$commands"
    expect_module "$last"
    expect "this module was built here" "[[ \$(modinfo -k $last.x86_64 -F signer nvidia) != 'ublue kernel' ]]"
}

# "Performance", and the CachyOS kernel next to that of Fedora, which the user keeps by default.
prepare_performance() {
    local driver=nvidia-driver
    start_nvidia "$CURRENT_CARD" "core modules devel-matched"
    show_firmware 0
    choices=(--add "$driver")
    hide_host repos.fyralabs.com
    # Another case may have kept them: DNF would then ask nothing of Terra.
    inside "rm -rf /var/cache/libdnf5/terra*" || fail "what is kept of Terra cannot be removed"
    try_commands terra "$(ask commands terra)"
    [[ $result == no-answer ]] || fail "Terra that does not answer gives: $result"
    ok "Terra that does not answer is not a failure"
    show_host repos.fyralabs.com
    apply_performance
    choices=(--add "$driver" --add kernel-cachyos-gcc --add kernel-fedora-default)
    apply_from_network kernel-cachyos-gcc
    apply_from_network kernel-fedora-default
    expect_module "$last"
    expect_default "before the upgrade" "$last"
    note_lists
}

# "Protected Games" alone, then the restart on its kernel, in $signed.
apply_protected_games() {
    choices=(--add nvidia-signed)
    apply_from_network nvidia-signed
    signed="$(signed_kernel)"
    restart_on "$signed"
    expect_signed_driver "$version" "$signed"
}

# "Protected Games" as it is once everything is done: its key is enrolled, its kernel in use, in
# $signed, and Easy Anti-Cheat has its entry.
prepare_protected_games() {
    local key=universal-blue-key registry=ghcr.io
    start_nvidia "$CURRENT_CARD" "core modules"
    show_firmware 1
    choices=(--add nvidia-signed)
    expect_commands "$key" "$(ask commands "$key")"
    inside "rm /root/requests; cp /usr/share/pixodrome/keys/ublue-secure-boot.der /root/enrolled/; show-keys" ||
        fail "the key cannot be enrolled"
    expect_plan "state $key" "done"
    apply_from_network terra
    hide_host $registry
    try_commands nvidia-signed "$(ask commands nvidia-signed)"
    [[ $result == no-answer ]] || fail "Universal Blue that does not answer gives, before the upgrade: $result"
    ok "Universal Blue that does not answer is not a failure before the upgrade"
    show_host $registry
    apply_protected_games
    apply_from_network eac-boot-entry
    expect_signed_driver "$version" "$signed"
    note_lists
}
signed_kernel() { podman exec "$container" sed -n 's/^kernel=\(.*\)\.x86_64$/\1/p' /var/lib/pixodrome/nvidia-signed; }
# The packages that the signed driver locks, with their versions.
signed_packages() { podman exec "$container" bash -c '. /var/lib/pixodrome/nvidia-signed; rpm -qa $locked | sort'; }

# The kernel, the driver and the locks are together those of this version of Fedora.
expect_signed_driver() {
    [[ $2 == *".fc$1" ]] || fail "the kernel of the signed driver is $2, not one of Fedora $1"
    expect "the driver is that of Fedora $1, with its signed module for $2" \
        "[[ \$(modinfo -k $2.x86_64 -F signer nvidia) == 'ublue kernel' ]]
        [[ \$(modinfo -k $2.x86_64 -F version nvidia) == \$(rpm -q --qf '%{version}' nvidia-driver) ]]
        rpm -q --qf '%{release}\n' nvidia-driver kmod-nvidia | tee /tmp/releases; refute grep -v 'fc$1' /tmp/releases"
    expect "the locks are those of this kernel and of this driver" \
        "dnf versionlock list | sed -n 's/^evr = //p' | sort -u | tee /tmp/locks
        grep -x '$2' /tmp/locks; grep -x \"\$(rpm -q --qf '%{evr}' nvidia-driver)\" /tmp/locks; refute grep -v 'fc$1' /tmp/locks"
    expect_default "with the signed driver" "$2"
}

# Whether Universal Blue has something newer than the driver in place, as the check of the catalogue
# sees it. Sets result: ready, no-answer, or nothing-newer.
look_for_signed() {
    local code=0
    inside "/usr/libexec/pixodrome/pixodrome-nvidia-signed check open" || code=$?
    case $code in
        0) result=nothing-newer ;;
        10) result=ready ;;
        11 | 12) result=no-answer ;;
        *) fail "the signed driver is no longer there" ;;
    esac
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

case_performance() {
    local last new driver
    prepare_performance
    driver="$(driver_version)"
    upgrade
    expect_only_removed ""
    expect_repositories
    new="$(podman exec "$container" rpm -q --qf '%{version}-%{release}\n' kernel-core | grep "\.fc$next\$")" ||
        fail "the upgrade brings no kernel of Fedora $next"
    # Another version of the driver has no module for any kernel: akmods builds it at the next start for
    # this one too, which had the former version (documentations/noyaux.md).
    if [[ $(driver_version) == "$driver" ]]; then expect_module "$last"
    else expect "the driver has changed, and akmods will build it at startup for $last" "systemctl is-enabled 'akmods@$last.x86_64.service'"; fi
    expect_waiting "$new" "$last"
    expect_plan former-fedora-kernel ""
    run_planned_builds
    expect_module "$last"
    expect_module "$new"
    expect_default "once its module is there" "$new"
    expect "nothing is left to build at startup" "refute compgen -G '/etc/systemd/system/multi-user.target.wants/akmods@*'"
    restart_on "$new"
    expect_still_done
    forget_new_lists
}
driver_version() { podman exec "$container" rpm -q --qf '%{version}' nvidia-driver; }
# What the services of akmods that Pixodrome enabled run at the next start.
run_planned_builds() {
    echo "     built at startup: $(podman exec "$container" ls /etc/systemd/system/multi-user.target.wants | grep '^akmods@' | xargs)"
    # shellcheck disable=SC2016
    inside 'for unit in /etc/systemd/system/multi-user.target.wants/akmods@*.service; do
            kernel="${unit##*/akmods@}"
            /usr/sbin/akmods --from-kernel-posttrans --kernels "${kernel%.service}"
        done' || fail "akmods failed"
}

case_protected_games() {
    local last signed registry=ghcr.io
    prepare_protected_games
    expect_plan former-fedora-kernel ""
    signed_packages > "$work/signed"
    upgrade
    expect_only_removed ""
    expect_repositories
    signed_packages | diff "$work/signed" - >> "$work/log" || fail "the upgrade changes the signed driver or its kernel"
    ok "the upgrade keeps the kernel $signed and its driver"
    expect_signed_driver "$version" "$signed"

    hide_host $registry
    look_for_signed
    [[ $result == no-answer ]] || fail "Universal Blue that does not answer gives: $result"
    ok "Universal Blue that does not answer is not a failure after it"
    expect_plan former-fedora-kernel "$signed.x86_64 $version unknown"
    show_host $registry
    look_for_signed
    case $result in
        no-answer) end_untried "Universal Blue does not answer, or has no driver for Fedora $next" ;;
        nothing-newer) end_untried "Universal Blue has no kernel newer than $signed for Fedora $next" ;;
    esac
    expect_plan "state nvidia-signed" update-available
    expect_plan former-fedora-kernel "$signed.x86_64 $version in-this-plan"
    expect_commands nvidia-signed "$(ask commands nvidia-signed)"
    expect "dnf check finds no problem" "dnf check"
    signed="$(signed_kernel)"
    expect_signed_driver "$next" "$signed"
    expect_plan former-fedora-kernel ""
    restart_on "$signed"
    expect_still_done
    expect "Easy Anti-Cheat has an entry with this kernel" "grep -E '^version +$signed' /boot/loader/entries/*-pixodrome-eac.conf"
    forget_new_lists
}

case_driver_change() {
    local last signed builders=(akmods.noarch kernel-devel-matched.x86_64) other=akmod-other
    # Not kernel-devel-matched: it must come by itself.
    start_nvidia "$CURRENT_CARD" "core modules"
    show_firmware 0
    choices=(--add nvidia-driver)
    apply_from_network terra
    expect "nothing that builds a module is there" "refute rpm -q akmods kernel-devel-matched"
    apply_performance
    # As akmods does at its first start.
    expect "akmods has its key" "/usr/libexec/pixodrome/pixodrome-akmods-key; $local_key > /root/key"

    # As long as another module needs akmods, both stay, and DNF refuses.
    make_package $other 1 1 "Requires: akmods"
    prepare "dnf install -y /root/rpms/$other-*.rpm"
    note_lists
    apply_protected_games
    expect_installed "${builders[*]}"
    download_upgrade
    [[ $result != no-answer ]] || end_untried "a repository does not answer for Fedora $next"
    [[ $result == refused ]] || fail "with akmods, the upgrade is: $result"
    expect "because of it, DNF refuses the upgrade" "grep 'kernel-devel-matched-.* requires kernel-core = ' /root/answer"
    forget_new_lists

    # Without this module, it is what an older version of Pixodrome left.
    prepare "rpm -e $other"
    expect_plan "state nvidia-signed" update-available
    expect_commands nvidia-signed "$(ask commands nvidia-signed)"
    expect_removed "${builders[@]}"
    expect_plan "state nvidia-signed" "done"

    apply_performance
    expect "its key is the same" "$local_key | cmp /root/key -"
    packages > "$work/before"
    apply_protected_games
    expect "nothing that builds a module is left" "refute rpm -q akmods kernel-devel-matched"
    expect "the key of akmods is still there" "$local_key | cmp /root/key -"
    upgrade
    expect_only_removed ""
    expect_signed_driver "$version" "$signed"
    forget_new_lists
}
local_key="sha256sum /etc/pki/akmods/certs/public_key.der /etc/pki/akmods/private/private_key.priv"

read_options "$@"
main; eval exit
