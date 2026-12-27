#!/usr/bin/bash
# Runs every quick check of the code, and changes nothing on the system.
#
#   tools/check.sh
#
# One line for each check, with what went wrong when it fails. The whole
# messages stay in target/check. The trials in containers (tests/containers) are apart:
# they are slow and need the network.
set -uo pipefail
cd "$(dirname "$0")/.." || exit 1
logs=target/check
rm -rf "$logs"
mkdir -p "$logs"

# Runs a command as the check of this name. The result is a file: this may run in the
# background.
check() {
    local name="$1"
    shift
    if "$@" > "$logs/$name.log" 2>&1; then
        echo "ok      $name"
    else
        touch "$logs/$name.failed"
        echo "FAILED  $name"
    fi
}

scripts() { shellcheck system/pixodrome-* system/*.install tests/*.sh tests/fake-mokutil tests/*/*.sh packaging/*.sh tools/*.sh; }

# cargo already uses every processor, and its commands wait for each other.
check format cargo fmt --check
check shellcheck scripts &
for test in tests/*.sh; do
    check "$(basename "$test" .sh)" bash "$test" &
done
check clippy cargo clippy --locked --all-targets -- -D warnings
check rust-tests cargo test --locked --no-fail-fast
wait

failed=0
for path in "$logs"/*.failed; do
    [[ -e $path ]] || continue
    failed=$((failed + 1))
    log="${path%.failed}.log"
    printf '\n== %s, from %s\n' "$(basename "$log" .log)" "$log"
    # The Rust tests that failed may be far from the end.
    grep -A 15 '^---- .* ----$' "$log" || tail -n 40 "$log"
done
[[ $failed -eq 0 ]] || { printf '\n%s checks failed\n' "$failed"; exit 1; }
echo "All the checks passed"
