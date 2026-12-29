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

# A subshell for each: the cache is a directory of this test.
shortcuts() { (cache="$work/cache"; export GITHUB_ACTIONS="$1" PIXODROME_NO_SHORTCUTS="$2"; find_shortcuts; echo "${#faster[@]}"); }
[[ $(shortcuts true "") == 0 && $(shortcuts "" 1) == 0 && ! -e $work/cache ]] || fail "GitHub has the shortcuts"
[[ $(shortcuts "" "") != 0 && -d $work/cache/compiled/ccache ]] || fail "this computer does not have the shortcuts"
ok "GitHub makes everything again, without the shortcuts"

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

# Another program takes the memory.
memory() { printf '%s\n' "MemTotal: 31457280 kB" "MemAvailable: $(($1 * 1048576)) kB" > "$work/meminfo"; }
export PIXODROME_MEMINFO="$work/meminfo" PIXODROME_MEMORY_WAIT=0
memory 7; failed=(); rm "$work"/done-*
run_tasks 1 > "$work/output" 2>&1
[[ ${failed[*]} == 1 && ! -e $work/done-1 ]] || fail "a task starts without enough memory"
grep -qF "to start 1: 7 GB, 8 GB needed" "$work/output" || fail "the memory is not said"
export PIXODROME_MEMORY_WAIT=60
(sleep 1; memory 9) &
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
(sleep 1; echo 100000 > "$work/limit") &
wait_for_inotify > "$work/output" 2>&1 || fail "it does not go on when there is room"
grep -q "^waiting: " "$work/output" || fail "it does not say that it waits"
ok "systemd waits for instances of inotify only when they are missing"

# In the script of a container, the result of "! command" counts only at the very end.
if grep -rnE "(^|;|then|do|[\"'])[[:space:]]*! [a-z/\$]" "$here"/tests/containers --include='*.sh' |
    grep -vE '\|\||podman commit|mok_request|shown "|:[[:space:]]*#' > "$work/output"; then
    fail "use refute in place of \"!\", which bash -e ignores"
fi
ok "no container script relies on \"! command\""
