#!/usr/bin/bash
# Tests what the trials in containers share, without a container: no case is forgotten when
# they are shared out, on GitHub either, and the room for systemd is waited for.
#
#   tests/containers-common.sh
set -euo pipefail
here="$(cd "$(dirname "$0")/.." && pwd)"
trials="$here/tests/containers" workflow="$here/.github/workflows/containers.yml"
# shellcheck source=tests/containers/common.sh
. "$trials/common.sh"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
fail() { echo "FAIL $1"; exit 1; }
ok() { echo "ok   $1"; }

written="$(sed -n 's/^case_\([a-z0-9_]*\)().*/\1/p' "$trials"/leftovers/*.sh | sort)"
"$trials/leftovers.sh" --list 44 | cut -d ' ' -f 2 | sort > "$work/all"
diff <(echo "$written") "$work/all" || fail "a case of leftovers.sh is not in all_cases"
ok "leftovers.sh runs every case that is written"

twice="$(grep -hoE '^[a-z0-9_]+\(\)' "$trials"/leftovers.sh "$trials"/leftovers/*.sh | sort | uniq -d)"
[[ -z $twice ]] || fail "two functions of leftovers.sh have the same name, and only the last one counts: $twice"
ok "each function of leftovers.sh has its own name"

for parts in 1 2 3 4 7; do
    for ((part = 1; part <= parts; part++)); do "$trials/leftovers.sh" --list --part "$part/$parts" 44; done |
        cut -d ' ' -f 2 | sort | diff "$work/all" - || fail "$parts parts are not all the cases, once each"
done
ok "the parts are all the cases, once each"
for part in 0/2 3/2 2 /2 1/ x/2 1/2/3; do
    if "$trials/leftovers.sh" --list --part "$part" 2> /dev/null; then fail "the part $part is accepted"; fi
done
ok "a part that does not exist is refused"

# What GitHub runs every night, for each version.
for version in 44 45; do
    sed -n "s/.*trial: leftovers, fedora: $version, case: --part \([0-9/]*\) .*/\1/p" "$workflow" > "$work/parts"
    [[ -s $work/parts ]] || fail "GitHub does not try leftovers.sh for Fedora $version"
    while read -r part; do "$trials/leftovers.sh" --list --part "$part" "$version"; done < "$work/parts" |
        cut -d ' ' -f 2 | sort | diff "$work/all" - || fail "GitHub does not try each case of leftovers.sh once for Fedora $version"
done
sed -n 's/.*trial: nvidia-update, fedora: \([0-9]*\), case: \([^ ]*\) .*/\1 \2/p' "$workflow" | sort |
    diff <("$trials/nvidia-update.sh" --list | sort) - || fail "GitHub does not try each case of nvidia-update.sh"
ok "GitHub tries each case of leftovers.sh and of nvidia-update.sh"

# GitHub calls a job that reaches its own limit cancelled, and .claude/hooks/failed-runs.sh is silent
# about that: the trial has to stop first, and fail.
job="$(sed -n 's/^ *timeout-minutes: \([0-9]*\)$/\1/p' "$workflow")"
trial="$(sed -n 's/.*run: timeout --kill-after=2m \([0-9]*\)m tests.*/\1/p' "$workflow")"
[[ -n $job && -n $trial && $((trial + 5)) -le $job ]] || fail "GitHub would cancel a trial that is too long, and nobody would know"
ok "a trial that is too long fails on GitHub, before the job is cancelled"

# Without a version there: a version that Pixodrome accepts later is tried without a change.
written="$(sed -n 's/^case_\([a-z0-9_]*\)().*/\1/p' "$trials/release-upgrade.sh" | sort)"
"$trials/release-upgrade.sh" --list | cut -d ' ' -f 2 | sort -u | diff <(echo "$written") - ||
    fail "a case of release-upgrade.sh is not in all_cases"
sed -n 's/.*trial: release-upgrade, fedora: "", case: \([^ ]*\) .*/\1/p' "$workflow" | sort |
    diff <(echo "$written") - || fail "GitHub does not try each case of release-upgrade.sh"
ok "GitHub tries each case of release-upgrade.sh"
# With other versions than those of today.
upgrades() {
    mkdir -p "$work/accepted/crates/engine/src"
    ln -sfn "$here/tests" "$work/accepted/tests"
    echo "pub const SUPPORTED_FEDORA: [u32; 3] = [$1];" > "$work/accepted/crates/engine/src/analysis.rs"
    bash "$work/accepted/tests/containers/release-upgrade.sh" --list | cut -d ' ' -f 1 | sort -u | xargs
}
[[ $(upgrades "44, 45, 46") == "44 45" && $(upgrades "45, 46") == 45 && $(upgrades "44, 46, 47") == 46 ]] ||
    fail "not each accepted version is upgraded to the next one: $(upgrades "44, 45, 46"), $(upgrades "44, 46, 47")"
ok "each accepted version is upgraded to the next one, if it is accepted too"

# A subshell for each: the cache is a directory of this test.
shortcuts() { (cache="$work/cache"; export GITHUB_ACTIONS="$1" PIXODROME_NO_SHORTCUTS="$2"; find_shortcuts; echo "${#faster[@]}"); }
[[ $(shortcuts true "") == 0 && $(shortcuts "" 1) == 0 && ! -e $work/cache ]] || fail "GitHub has the shortcuts"
[[ $(shortcuts "" "") != 0 && -d $work/cache/compiled/ccache ]] || fail "this computer does not have the shortcuts"
ok "GitHub makes everything again, without the shortcuts"

# Terra answers or not: no request leaves.
terra() {
    local broken="$1"
    curl() { echo "${@: -1}" >> "$work/asked"; [[ ${*: -1} != *"$broken"* ]] || { echo "curl: (22) error: 525" >&2; return 22; }; }
    (ask_terra terra44 terra44-nvidia terra45; echo "goes on")
}
[[ $(terra nothing) == "goes on" && $(grep -c . "$work/asked") == 6 ]] || fail "Terra answers, and the trial does not start"
for broken in "repos.fyralabs.com/terra45/" "tetsudou.fyralabs.com/metalink?repo=terra44-nvidia&"; do
    [[ $(terra "$broken") =~ ^"NOT TRIED terra"4[45a-z-]+": Terra does not answer, https://$broken"[^$'\n']*": curl: (22) error: 525"$ ]] ||
        fail "without $broken: $(terra "$broken")"
done
if (curl() { return 7; }; ask_terra terra45 > /dev/null); then fail "a trial that is not tried succeeds"; fi
ok "a trial is not tried, and does not fail either, when Terra does not answer"

processors="$(grep -c ^processor /proc/cpuinfo)"
[[ $(few_processors 1 | grep -c processor) == 1 ]] || fail "one processor is not shown alone"
[[ $(few_processors 999 | grep -c processor) == "$processors" ]] || fail "all the processors are not shown"
[[ $(few_processors 1 | grep -c ^flags) == $(grep -c -m 1 ^flags /proc/cpuinfo) ]] || fail "the processor is not whole"
ok "a container sees fewer processors, and each one is whole"

# A task that fails does not stop the others, and is known in the end.
run_task() { sleep "0.$1"; [[ $1 != 2 ]] || exit 1; touch "$work/done-$1"; }
at_once=2
run_tasks 3 2 1 4
[[ ${failed[*]} == 2 && -e $work/done-1 && -e $work/done-3 && -e $work/done-4 ]] || fail "the failed tasks are ${failed[*]}"
ok "the task that fails is known, and the others end"

# Both versions run, each with its own files, and one that fails is enough to fail.
clean() { rm -rf "$work"; }
try_version() { echo "$container" >> "$work/names"; cat "$work/names" > "$results/$1"; [[ $1 != "$broken" ]] || exit 1; }
versions_end() {
    local results="$work/results-$1" broken="$1" container=trial
    mkdir "$results"
    (try_versions 44 45) || echo failed
    [[ $(cat "$results"/4[45]) == $'trial-44\ntrial-45' ]] || echo "not each version: $(cat "$results"/*)"
}
[[ -z $(versions_end none) && $(versions_end 44) == failed && $(versions_end 45) == failed ]] ||
    fail "a version that fails is not known: $(versions_end 46)"
ok "the versions run side by side, and the one that fails is known"

# A few cases have the processors for them.
bounds() {
    local count="$1" left="$2" at_once="" compilers=""
    nproc() { echo "$count"; }
    available_memory() { echo "$left"; }
    # Not those of this computer: GitHub has less memory, and no podman.
    reserve() { echo 8; }
    # shellcheck disable=SC2032  # set_bounds calls it
    podman() { echo /; }
    free_disk() { echo 500; }
    set_bounds "$work" "${3:-}"
    echo "$at_once $compilers"
}
[[ $(bounds 32 28) == "8 10" && $(bounds 32 28 1) == "1 32" && $(bounds 32 28 3) == "3 26" ]] ||
    fail "a few cases do not have more compilers: $(bounds 32 28), $(bounds 32 28 1), $(bounds 32 28 3)"
[[ $(bounds 32 10) == "4 "* && $(bounds 4 15) == "2 4" && $(bounds 4 15 1) == "1 4" ]] ||
    fail "a small computer does too much: $(bounds 32 10), $(bounds 4 15), $(bounds 4 15 1)"
ok "the cases side by side follow the memory, and a few of them have more compilers"

# A fixed time would be too short on a slow computer.
until_it_waits() { for _ in {1..600}; do ! grep -q "^waiting: " "$work/output" || return 0; sleep 0.1; done; }

# Another program takes the memory.
memory() { printf '%s\n' "MemTotal: 31457280 kB" "MemAvailable: $(($1 * 1048576)) kB" > "$work/meminfo"; }
export PIXODROME_MEMINFO="$work/meminfo" PIXODROME_MEMORY_WAIT=0
memory 7; failed=(); rm "$work"/done-*
run_tasks 1 > "$work/output" 2>&1
[[ ${failed[*]} == 1 && ! -e $work/done-1 ]] || fail "a task starts without enough memory"
grep -qF "to start 1: 7 GB, 8 GB needed" "$work/output" || fail "the memory is not said"
export PIXODROME_MEMORY_WAIT=60
: > "$work/output"
(until_it_waits; memory 9) &
failed=()
run_tasks 1 3 > "$work/output" 2>&1
[[ ${#failed[@]} == 0 && -e $work/done-1 && -e $work/done-3 ]] || fail "the tasks do not start once there is memory"
grep -q "^waiting: " "$work/output" || fail "it does not say that it waits for memory"
ok "no task starts while the memory is short"

# The limit of the kernel is not changed: only a file that is read in its place.
# shellcheck disable=SC2032,SC2317  # common.sh calls it
podman() { shift; "$@"; }
export PIXODROME_INOTIFY_LIMIT="$work/limit" PIXODROME_INOTIFY_WAIT=0 XDG_RUNTIME_DIR="$work"
echo 100000 > "$work/limit"
[[ -z $(wait_for_inotify 2>&1) && -z $(explain_inotify) ]] || fail "it waits with a high limit"
echo 1 > "$work/limit"
if wait_for_inotify > "$work/output" 2>&1; then fail "it goes on with a low limit"; fi
grep -qF "fs.inotify.max_user_instances = 1," "$work/output" || fail "the limit is not named"
explain_inotify | grep -qF "fs.inotify.max_user_instances = 1," || fail "the limit is not named after a failure"
export PIXODROME_INOTIFY_WAIT=60
: > "$work/output"
(until_it_waits; echo 100000 > "$work/limit") &
wait_for_inotify > "$work/output" 2>&1 || fail "it does not go on when there is room"
grep -q "^waiting: " "$work/output" || fail "it does not say that it waits"
ok "systemd waits for instances of inotify only when they are missing"

# In the script of a container, the result of "! command" counts only at the very end.
if grep -rnE "(^|;|then|do|[\"'])[[:space:]]*! [a-z/\$]" "$here"/tests/containers --include='*.sh' |
    grep -vE '\|\||podman commit|mok_request|shown "|:[[:space:]]*#' > "$work/output"; then
    fail "use refute in place of \"!\", which bash -e ignores"
fi
ok "no container script relies on \"! command\""
