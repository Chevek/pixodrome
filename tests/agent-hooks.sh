#!/usr/bin/bash
# shellcheck disable=SC2016  # commands to judge, not to run
# Tests which commands the hook of Claude Code refuses. None of them runs.
set -euo pipefail
here="$(cd "$(dirname "$0")/.." && pwd)"
hook="$(python3 -I -c 'import json, sys
print(json.load(open(sys.argv[1]))["hooks"]["PreToolUse"][0]["hooks"][0]["command"])' "$here/.claude/settings.json")"
answer() {
    python3 -I -c 'import json, sys; print(json.dumps({"tool_input": {"command": sys.argv[1]}}))' "$1" |
        CLAUDE_PROJECT_DIR="$here" bash -c "$hook" 2>&1 && echo accepted
}
refused() { [[ $(answer "$1") == *"kill NUMBER"* ]] || { echo "FAIL not refused: $1"; exit 1; }; echo "ok   refused: ${1//$'\n'/ }"; }
accepted() { [[ $(answer "$1") == accepted ]] || { echo "FAIL not accepted: $1"; exit 1; }; echo "ok   accepted: ${1//$'\n'/ }"; }

refused "pkill -f 'target/debug/deps/update-'"
refused "pkill -9 -f trial.sh"
refused "pkill -fx trial.sh"
refused "pkill --full trial.sh"
refused $'cd /tmp\npkill -f trial.sh; ls'
refused "ls && pkill -f trial.sh"
refused 'kill $(pgrep -f trial.sh)'
accepted "pkill -x swtpm"
accepted "pkill -TERM -P 1234"
accepted "pkill -F /run/a.pid"
accepted "pgrep -f trial.sh"
accepted "kill 1234; tail -f log"
accepted "grep -rn 'pkill -f' tests"
