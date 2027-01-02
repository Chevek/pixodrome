#!/usr/bin/bash
# Tests tools/compare-output.sh in a small repository, with a false cargo: nothing is compiled.
set -euo pipefail
here="$(cd "$(dirname "$0")/.." && pwd)"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
expect() {
    if [[ $2 == "$3" ]]; then echo "ok   $1"; else echo "FAIL $1: expected '$3', got '$2'"; exit 1; fi
}
mkdir -p "$work/bin" "$work/repository"/{tools,crates/cli/tests/harness}
# Each test "shows" what the file says/NAME holds, with what changes at each run.
cat > "$work/bin/cargo" <<'END'
#!/usr/bin/bash
for said in says/* crates/cli/tests/*.rs; do
    [[ -e $said ]] || continue
    code="$(tr -dc a-z < /dev/urandom | head -c 6)"
    { cat "$said"
        echo "in $CARGO_TARGET_DIR/tmp/pixodrome-$$-1/state, log 2027-01-02_$((RANDOM % 900000 + 100000)).123-4, \"saved_at\":$RANDOM$RANDOM"
        printf 'Take a photo of it: \e[1m%s\e[0m. Type %s\n' "$code" "$code"; } > "$PIXODROME_RECORD/${said##*/}.txt"
done
END
chmod +x "$work/bin/cargo"
export PATH="$work/bin:$PATH"
cd "$work/repository"
cp "$here/tools/compare-output.sh" tools/
echo target > .gitignore
git init -q -b main .
save() { git add . && git -c user.name=test -c user.email=test@example.org commit -q -m "$1"; }
save "without the recording"
echo PIXODROME_RECORD > crates/cli/tests/harness/mod.rs
mkdir says
echo "Installed" > says/one
echo "Restarting." > says/two
save first
compare() { local code=0; tools/compare-output.sh "$@" 2>&1 || code=$?; echo "code $code"; }

expect "what changes at each run is no difference" "$(compare HEAD | paste -sd '|')" "The same: 2 tests, 6 lines|code 0"
echo "Installed, not in git yet" > says/three
: > says/two
found="$(compare HEAD)"
expect "a lost sentence and a new test are found" "$(grep -o '^.*new one' <<< "$found"; tail -n 1 <<< "$found")" \
    $'1 tests show or run something else, 0 are only in the old version, 1 only in the new one\ncode 1'
expect "the sentence is in the differences" "$(grep -c '^-Restarting\.$' target/compare/differences)" 1
git checkout -q says/two
rm says/three says/one
expect "a test that was deleted is found" "$(compare HEAD | grep -o '1 are only in the old version')" "1 are only in the old version"
git checkout -q says/one
echo "mine" > "$work/mine.rs"
expect "a test of one's own is in both, and not in the repository" \
    "$(compare --with "$work/mine.rs" HEAD | paste -sd '|') $(git status --short)" "The same: 3 tests, 9 lines|code 0 "
expect "a version that does not record is refused" "$(compare HEAD~1 | grep -c 'does not record\|code 2')" 2
