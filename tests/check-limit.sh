#!/usr/bin/bash
# Tests that tools/check.sh ends when a check does not, with false checks and a false cargo.
set -euo pipefail
here="$(cd "$(dirname "$0")/.." && pwd)"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
mkdir -p "$work"/{bin,tools,tests}
cp "$here"/tools/{check.sh,private-details.py} "$work/tools/"
printf '#!/usr/bin/bash\n' | tee "$work/bin/cargo" > "$work/bin/shellcheck"
chmod +x "$work/bin"/*
echo 'echo fine' > "$work/tests/quick.sh"
# What it starts must stop too, as a test that cargo runs.
echo 'echo "waits for ever"; sleep 300 & echo $! > pid; wait' > "$work/tests/stuck.sh"
export PATH="$work/bin:$PATH"
fail() { echo "FAIL $1"; cat "$work/output"; exit 1; }
# A zombie has ended: in a container, nothing may collect it.
stops() {
    local state
    for _ in {1..50}; do
        state="$(sed -n 's/^State:[[:space:]]*//p' "/proc/$1/status" 2> /dev/null || true)"
        [[ -n $state && $state != [ZX]* ]] || return 0
        sleep 0.1
    done
    return 1
}

if PIXODROME_CHECK_LIMIT=1 "$work/tools/check.sh" > "$work/output" 2>&1; then fail "a stuck check passes"; fi
grep -qx "FAILED  stuck, stopped after 1 s" "$work/output" || fail "the stuck check is not named"
grep -qx "waits for ever" "$work/output" || fail "what it said is not shown"
grep -qx "ok      quick" "$work/output" || fail "the other check does not pass"
grep -qx "1 checks failed" "$work/output" || fail "not only the stuck check failed"
stops "$(< "$work/pid")" || fail "what the check started still runs"
echo "ok   a stuck check is stopped and named"

rm "$work/pid"
"$work/tools/check.sh" > "$work/output" 2>&1 &
check=$!
for _ in {1..50}; do [[ ! -s $work/pid ]] || break; sleep 0.1; done
kill "$check"
code=0
wait "$check" || code=$?
[[ $code == 130 ]] || fail "an interruption gives $code"
stops "$(< "$work/pid")" || fail "a check goes on after an interruption"
grep -q "^INTERRUPTED by SIGTERM after " "$work/output" || fail "an interruption is not told"
unfinished="$(sed -n 's/^Not finished: //p' "$work/output")"
[[ " $unfinished " == *" stuck "* ]] || fail "the check that was interrupted is not named"
while read -r _ passed; do
    [[ " $unfinished " != *" $passed "* ]] || fail "$passed has passed, but is said not finished"
done < <(grep '^ok ' "$work/output")
if grep -q "All the checks passed" "$work/output"; then fail "an interruption passes"; fi
echo "ok   an interruption stops the checks, and is told with what had not finished"

rm "$work/tests/stuck.sh"
"$work/tools/check.sh" > "$work/output" 2>&1 || fail "good checks fail"
echo "ok   checks that end in time pass"

# What passed is noted: this content, which a commit of it has too, and no other.
git() { command git -c user.name=test -c user.email=test@example.org -C "$work" "$@"; }
git init -q
printf "%s\n" target output > "$work/.gitignore"
"$work/tools/check.sh" > "$work/output" 2>&1 || fail "good checks fail in a repository"
git add --all
git commit -qm "what passed"
grep -qx "$(git rev-parse "HEAD^{tree}")" "$work/.git/checked-trees" || fail "what passed is not noted"
echo 'exit 1' > "$work/tests/wrong.sh"
if "$work/tools/check.sh" > "$work/output" 2>&1; then fail "a failed check passes"; fi
echo "echo more > '$work/added'" > "$work/tests/wrong.sh"
"$work/tools/check.sh" > "$work/output" 2>&1 || fail "a check that adds a file fails"
grep -q "changed during the checks" "$work/output" || fail "a change during the checks is not told"
[[ $(wc -l < "$work/.git/checked-trees") == 1 ]] || fail "more than what passed is noted"
echo "ok   what passed is noted for the merge"
