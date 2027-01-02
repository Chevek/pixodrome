#!/usr/bin/bash
# Shows what a change alters in what "pixodrome-cli apply" writes and runs, in all the tests of
# crates/cli/tests that use its harness: a lost sentence, another order, one more command. The tests
# themselves would not see it.
#
#   tools/compare-output.sh [--with FILE.rs]... [COMMIT]     default: the last commit shared with main
#
# Compares the tests of this commit and of the files as they are now, committed or not. Ends with 1 if
# something differs: the differences are in target/compare/differences.
#
# --with: a file of tests of your own, added to both, for the situations that no test has yet. It is
# written like those of crates/cli/tests ("mod harness;"), and stays out of the repository.
#
# A few minutes the first time, then less: target/compare keeps what is compiled, a few GB. Delete it
# at the end. The recording is in crates/cli/tests/harness: a commit from before it cannot be compared.
set -euo pipefail
cd "$(dirname "$0")/.."
usage() { sed -n '2,/^set /{/^set /d;s/^# \{0,1\}//;p}' "$0"; exit 2; }
extra=()
while [[ ${1:-} == -* ]]; do
    [[ $1 == --with && -f ${2:-} ]] || usage
    extra+=("$2")
    shift 2
done
[[ $# -le 1 ]] || usage
commit="$(git rev-parse --verify --quiet "${1:-$(git merge-base HEAD origin/main)}^{commit}")" || { echo "No such commit: $1" >&2; exit 2; }
harness=crates/cli/tests/harness/mod.rs
git show "$commit:$harness" | grep -q PIXODROME_RECORD || { echo "$commit does not record what the tests show: see the head of $0" >&2; exit 2; }
directory="$PWD/target/compare"
mkdir -p "$directory"

# Files with the time of now (-m): cargo would keep what it compiled from a later version.
copy() {
    rm -rf "${directory:?}/$1"
    mkdir -p "$directory/$1"
    tar -x -m -C "$directory/$1"
    [[ ${#extra[@]} -eq 0 ]] || cp "${extra[@]}" "$directory/$1/crates/cli/tests/"
}
git archive "$commit" | copy old
# Those that were deleted are still in the index.
git ls-files -z --cached --others --exclude-standard | while IFS= read -r -d '' file; do [[ ! -e $file ]] || printf '%s\0' "$file"; done |
    tar -c --null -T - | copy new

# A test that fails still says what it showed: the result of the tests is for tools/check.sh.
record() {
    local code=0
    rm -rf "${directory:?}/$1-output"
    mkdir "$directory/$1-output"
    (cd "$directory/$1" && PIXODROME_RECORD="$directory/$1-output" CARGO_TARGET_DIR="$directory/$1-target" \
        cargo test --locked --no-fail-fast --quiet --package pixodrome-cli --tests) > "$directory/$1.log" 2>&1 || code=$?
    if [[ -z $(ls -A "$directory/$1-output") ]]; then
        tail -n 30 "$directory/$1.log" >&2
        echo "The $1 version shows nothing: see $directory/$1.log" >&2
        return 1
    fi
    [[ $code == 0 ]] || echo "Some tests of the $1 version fail, and may show less: see $directory/$1.log"
}
record old & old=$!
record new & new=$!
code=0
wait "$old" || code=2
wait "$new" || code=2
[[ $code == 0 ]] || exit 2

# Without what changes at each run: the directories, the dates, the codes of the MOK screen.
python3 -I - "$directory"/{old,new}-output <<'END'
import re, sys
from pathlib import Path
for path in (path for directory in sys.argv[1:] for path in Path(directory).iterdir()):
    text = path.read_text()
    text = re.sub(r'/[^ "\n]*/tmp/pixodrome-\d+-\d+', "DIRECTORY", text)
    text = re.sub(r"\d{4}-\d\d-\d\d_\d{6}\.\d+(-\d+)?", "DATE", text)
    text = re.sub(r'(saved_at\\?":)\d+', r"\1DATE", text)
    plain = re.sub(r"\x1b\[[0-9;]*m", "", text)
    codes = set(re.findall(r"(?:photo of it|restart the computer|code): ([a-z]{6})\b", plain))
    path.write_text(re.sub(r"(?:\b|(?<=m))[a-z]{6}\b", lambda word: "CODE" if word[0] in codes else word[0], text))
END
cd "$directory"
if diff --recursive --unified=2 old-output new-output > differences; then
    echo "The same: $(find new-output -type f | wc -l) tests, $(cat new-output/* | wc -l) lines"
    exit
fi
echo "$(grep -c '^diff ' differences || true) tests show or run something else, $(grep -c '^Only in old' differences || true) are only in the old version," \
    "$(grep -c '^Only in new' differences || true) only in the new one: see $directory/differences"
exit 1
