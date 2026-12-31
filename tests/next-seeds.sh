#!/usr/bin/bash
# Tests tools/next-seeds.sh with a fake GitHub: a night that fails is tried again, until it succeeds.
#
#   tests/next-seeds.sh
set -euo pipefail
here="$(cd "$(dirname "$0")/.." && pwd)"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
mkdir "$work/bin"
# Filters as GitHub does, then with the script's own expression.
cat > "$work/bin/gh" <<E
#!/usr/bin/bash
[[ "\$*" == *"--workflow random-machines.yml --branch main --status success --limit 1 "* ]] || exit 1
jq '[.[] | select(.conclusion == "success")][:1]' "$work/runs.json" | jq -r "\${@: -1}"
E
chmod +x "$work/bin/gh"
# The conclusions of the nights, the first one first.
nights() {
    local conclusion number=0 list='[]'
    for conclusion; do
        number=$((number + 1))
        list="$(jq --arg c "$conclusion" --argjson n "$number" '[{number: $n, conclusion: $c}] + .' <<< "$list")"
    done
    echo "$list" > "$work/runs.json"
}
expect() {
    local got
    got="$(PATH="$work/bin:$PATH" "$here/tools/next-seeds.sh")" || got="an error"
    [[ $got == "$1" ]] || { echo "FAIL $2: $got instead of $1"; exit 1; }
    echo "ok   $2"
}
nights
expect 10001-10040 "the first night has its seeds"
nights success
expect 20001-20040 "new seeds come after a success"
nights success failure
expect 20001-20040 "the seeds of a failed night are tried again"
nights success failure failure cancelled
expect 20001-20040 "and again, as long as no night succeeds"
nights success failure success
expect 40001-40040 "new seeds come once it is corrected"
printf '#!/usr/bin/bash\nexit 1\n' > "$work/bin/gh"
expect "an error" "without an answer from GitHub, the night fails"

# The night has to be told: it stops before GitHub cancels it, and the session looks at it.
workflow="$here/.github/workflows/random-machines.yml"
job="$(sed -n 's/^ *timeout-minutes: \([0-9]*\)$/\1/p' "$workflow")"
trial="$(sed -n 's/.* timeout --kill-after=1m \([0-9]*\)m cargo .*/\1/p' "$workflow")"
[[ -n $job && -n $trial && $((trial + 5)) -le $job ]] || { echo "FAIL GitHub would cancel a night that is too long, and nobody would know"; exit 1; }
grep -q 'random-machines.yml' "$here/.claude/hooks/failed-runs.sh" || { echo "FAIL nobody is told of a failed night"; exit 1; }
echo "ok   a night that fails, or is too long, is told"
