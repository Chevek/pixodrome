#!/usr/bin/bash
# Runs every quick check of the code, and changes nothing on the system.
#
#   tools/check.sh
#
# One line for each check, with what went wrong when it fails. The whole
# messages stay in target/check. The trials in containers (tests/containers) are apart:
# they are slow and need the network.
#
# A check that takes more than 10 minutes is stopped with all that it started, and fails:
# PIXODROME_CHECK_LIMIT sets another limit, in seconds.
#
# Interrupted, it ends with 130, and says by which signal and what had not finished.
#
# What passed is noted in .git/checked-trees, as the name that git gives to this content. The
# hook of Claude Code only lets it merge that (.claude/hooks/judge-command.py).
set -uo pipefail
# Each check in its own group: otherwise, those in the background would ignore Ctrl+C.
set -m
cd "$(dirname "$0")/.." || exit 1
logs=target/check limit="${PIXODROME_CHECK_LIMIT:-600}"
rm -rf "$logs"
mkdir -p "$logs"

# The name of the content of all the files, committed or not. The index of git stays as it is.
content() {
    local index="$PWD/$logs/index"
    # A new repository has none yet.
    cp "$(git rev-parse --git-path index)" "$index" || true
    GIT_INDEX_FILE="$index" git add --all &&
        GIT_INDEX_FILE="$index" git write-tree
}
checked="$(content 2> /dev/null)" || checked=""

# Every check, for an interruption. This one starts last, once clippy has ended.
names=(rust-tests)
# Starts a command as the check of this name, in the background. The result is a file.
check() {
    [[ $1 == rust-tests ]] || names+=("$1")
    run_check "$@" &
}
run_check() {
    local name="$1" pid code=0 why=""
    shift
    timeout --kill-after=10 "$limit" "$@" > "$logs/$name.log" 2>&1 &
    pid=$!
    trap 'kill "$pid"; exit 130' TERM
    wait "$pid" || code=$?
    if [[ $code == 0 ]]; then
        : > "$logs/$name.passed"
        echo "ok      $name"
    else
        # 137: it did not stop when asked to.
        [[ $code != 124 && $code != 137 ]] || why=", stopped after $limit s"
        echo "$why" > "$logs/$name.failed"
        echo "FAILED  $name$why"
    fi
}
# Without waiting for them: when the signal arrives while a check starts, bash 5.3 can stay in
# this "wait" for ever and fill the disk with "pid ... is not a child of this shell".
interrupted() {
    local name unfinished=()
    trap "" INT TERM
    # Some may have just ended.
    # shellcheck disable=SC2046
    kill $(jobs -p) 2> /dev/null
    for name in "${names[@]}"; do
        [[ -e $logs/$name.passed || -e $logs/$name.failed ]] || unfinished+=("$name")
    done
    printf '\nINTERRUPTED by SIG%s after %s s: this proves nothing, run it again\n' "$1" "$SECONDS"
    echo "Not finished: ${unfinished[*]}"
    exit 130
}
trap 'interrupted INT' INT
trap 'interrupted TERM' TERM

scripts=(shellcheck -x system/pixodrome-* system/*.install tests/*.sh tests/fake-* tests/*/*.sh packaging/*.sh tools/*.sh tools/*/*.sh .claude/hooks/*.sh)

# cargo already uses every processor, and its commands wait for each other.
check format cargo fmt --check
check shellcheck "${scripts[@]}"
check private-details tools/private-details.py
# Its cases are in files that only make sense with it.
check shellcheck-leftovers shellcheck -x -a tests/containers/leftovers.sh
check shellcheck-release-upgrade shellcheck -x -a tests/containers/release-upgrade.sh
for test in tests/*.sh; do
    check "$(basename "$test" .sh)" bash "$test"
done
check clippy cargo clippy --locked --all-targets -- -D warnings
wait $!
check rust-tests cargo test --locked --no-fail-fast
wait

failed=0
for path in "$logs"/*.failed; do
    [[ -e $path ]] || continue
    failed=$((failed + 1))
    log="${path%.failed}.log"
    printf '\n== %s%s, from %s\n' "$(basename "$log" .log)" "$(< "$path")" "$log"
    # The Rust tests that failed may be far from the end.
    grep -A 15 '^---- .* ----$' "$log" || tail -n 40 "$log"
done
[[ $failed -eq 0 ]] || { printf '\n%s checks failed\n' "$failed"; exit 1; }
echo "All the checks passed"
if [[ -n $checked && $(content 2> /dev/null) == "$checked" ]]; then
    trees="$(git rev-parse --git-common-dir)/checked-trees"
    { tail -n 99 "$trees" 2> /dev/null; echo "$checked"; } > "$logs/trees" && mv "$logs/trees" "$trees"
elif [[ -n $checked ]]; then
    echo "The files changed during the checks: this does not allow a merge"
fi
