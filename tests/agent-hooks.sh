#!/usr/bin/bash
# shellcheck disable=SC2016  # commands to judge, not to run
# Tests what the hooks of Claude Code (.claude/settings.json) refuse, submit to the
# maintainer or accept. None of these commands runs. Most come from real sessions.
set -euo pipefail
here="$(cd "$(dirname "$0")/.." && pwd)"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
command_of() {
    python3 -I -c 'import json, sys
[entry] = json.load(open(sys.argv[1]))["hooks"][sys.argv[2]]
print(entry["hooks"][int(sys.argv[3])]["command"])' "$here/.claude/settings.json" "$1" "${2:-0}"
}
hook="$(command_of PreToolUse)"

# A repository of its own: a branch, words to keep private, and later the checked trees.
repository="$work/repository"
git init -q -b main "$repository"
git -C "$repository" -c user.name=test -c user.email=test@example.org commit -q --allow-empty -m first
commit="$(git -C "$repository" rev-parse HEAD)"
git clone -q --bare "$repository" "$work/origin"
git -C "$repository" remote add origin "$work/origin"
echo "Secret Board 9000" > "$repository/.git/private-words"
mkdir "$work/bin"
cat > "$work/bin/gh" <<E
#!/usr/bin/bash
case "\$*" in
    "pr view"*headRefName*) echo topic ;;
    "pr view"*closingIssuesReferences*) jq -r "\${@: -1}" "$work/closes.json" ;;
    "pr view"*) echo $commit ;;
    "issue list --label needs-triage "*) printf '%s\n' 180 181 ;;
    "pr checks 3 "*) jq -r "\${@: -1}" "$work/checks.json" ;;
    "run list --branch topic "*) jq -r "\${@: -1}" "$work/runs.json" ;;
esac
E
echo '[{"name": "Fedora 44", "bucket": "pass"}, {"name": "Fedora 45", "bucket": "pending"}]' > "$work/checks.json"
# The runs of GitHub on the branch, the last one first: "WORKFLOW CONCLUSION"...
runs() { printf '%s\n' "$@" | jq -Rn '[inputs | split(" ") | {workflowName: .[0], conclusion: .[1]}]' > "$work/runs.json"; }
runs "Checks success"
closes() { echo "{\"closingIssuesReferences\": [$*]}" > "$work/closes.json"; }
closes
chmod +x "$work/bin/gh"

background=""
answer() {
    python3 -I -c 'import json, sys
print(json.dumps({"cwd": sys.argv[2], "tool_input": {"command": sys.argv[1], "run_in_background": bool(sys.argv[3])}}))' \
        "$1" "$repository" "$background" | PATH="$work/bin:$PATH" CLAUDE_PROJECT_DIR="$here" bash -c "$hook" |
        python3 -I -c 'import json, sys
text = sys.stdin.read()
print(json.loads(text)["hookSpecificOutput"]["permissionDecision"] if text else "accepted")'
}
is() {
    local got shown="${2//$'\n'/ }"
    got="$(answer "$2")"
    [[ $got == "$1" ]] || { echo "FAIL $got, not $1: $2"; exit 1; }
    echo "ok   $1: ${shown:0:110}"
}
refused() { is deny "$1"; }
submitted() { is ask "$1"; }
accepted() { is accepted "$1"; }

# Processes found by their command line.
refused "pkill -f 'target/debug/deps/update-'"
refused "pkill -9 -f trial.sh"
refused "pkill -fx trial.sh"
refused "pkill --full trial.sh"
refused $'cd /tmp\npkill -f trial.sh; ls'
refused "ls && pkill -f trial.sh"
refused 'kill $(pgrep -f trial.sh)'
refused 'kill $(cat /dev/null; pgrep -f trial.sh) 2>/dev/null'
refused "P=\$(pgrep -f 'qemu.*x'); [[ \$P ]] && kill \$P"
refused "for p in \$(pgrep -f 'trial.sh 4'); do kill \$p; done"
refused "pgrep -f trial.sh > /tmp/list; xargs kill < /tmp/list"
refused "bash -c 'pkill -f trial.sh'"
accepted "pkill -x swtpm"
accepted "pkill -TERM -P 1234"
accepted "pkill -F /run/a.pid"
accepted "pgrep -af 'leftovers.sh akmods_cachyos'"
accepted "pgrep -af trial.sh; kill 1234"
accepted 'sleep 9 & kill $!; pgrep -f trial.sh'
refused 'pgrep -f trial.sh | while read -r p; do kill "$p"; done'
accepted 'pgrep -af leftovers; kill "$machine"'
accepted 'kill -0 $PID; pgrep -af trial.sh'
accepted "kill 1234; tail -f log"
accepted "grep -rn 'pkill -f' tests"
accepted "podman exec \"\$container\" bash -c 'pkill -f trial.sh'"

# What changes this computer.
refused "cargo run --locked -q -p pixodrome-cli -- apply --yes"
refused "timeout 60 ./target/debug/pixodrome-cli apply"
refused "pixodrome-cli --catalogue modifications.toml apply"
refused "pixodrome-cli uninstall steam --yes"
refused "cargo run --locked -q -p pixodrome-cli -- uninstall steam"
refused "/usr/libexec/pixodrome/pixodrome-helper --update-system"
refused "cargo run -p pixodrome-cli --bin pixodrome-helper -- --update-system"
refused "bash system/pixodrome-gnome-extension UUID"
refused "sudo dnf install tree"
refused "ls | pkexec tee /etc/x"
refused $'echo $((1 << 2))\nsudo ls'
refused $'cat <<< text\nsudo ls'
refused $'cat <<E\ntext\nE\nsudo ls'
accepted "cargo run --locked -q -p pixodrome-cli -- apply --help 2>&1 | head -40"
accepted "cargo run --locked -q -p pixodrome-cli -- plan --catalogue modifications.toml --json"
accepted "cargo run --locked -q -p pixodrome-cli -- uninstall --help"
accepted "cargo test --locked -p pixodrome-cli --test apply"
accepted "cargo test --locked -p pixodrome-cli --test uninstall"
accepted "m type \$'clear; pixodrome-cli apply\\n'"
accepted $'$V type "clear; pixodrome-cli apply --add caffeine\n"'
accepted 'podman exec --user alice "$container" pixodrome-cli apply --yes'
accepted 'grep -rn "checking_updates\|pixodrome-cli apply" tests/containers/*.sh'
accepted $'cat > doc.md <<\'E\'\npixodrome-cli apply\nsudo dnf install tree\npkill -f x\nE\nls'
accepted $'cat > a <<A > b <<-"B"\nsudo x\nA\n\tpkexec y\n\tB\nls'
accepted "cat system/pixodrome-gnome-extension; chmod +x tests/gnome-extension.sh system/pixodrome-gnome-extension"
accepted "bash -n system/pixodrome-gnome-extension"
accepted '$M ssh root@$O "sudo systemctl poweroff"'
accepted "command -v sudo # pkexec, sudo"
refused $'x=$(\n# don\'t\nls)\nsudo ls'
refused $'(( a = 1 << 2 ))\nsudo ls'
refused "cargo run --package=pixodrome-cli -- apply"
refused "eval 'sudo ls'"
accepted "pixodrome-cli script apply --directory system"
accepted "sudo --version"

# A question of dnf that nobody answers.
refused "dnf repoquery --releasever=44 --whatprovides /usr/share/wayland-sessions/gnome.desktop"
refused "timeout 60 dnf -q repoquery tree 2>&1 | head -3"
refused 'version=$(dnf repoquery --latest-limit=1 tree 2> /dev/null)'
refused "dnf5 info tree > /tmp/log"
refused "dnf search a < /dev/null; dnf search b"
accepted "dnf repoquery tree < /dev/null"
accepted "timeout 60 dnf -q repoquery tree </dev/null 2>&1 | head -3"
accepted "bash -c 'dnf repoquery tree < /dev/null'"
accepted "dnf --assumeno repoquery tree"
accepted "dnf --version"
accepted "podman run --rm fedora dnf repoquery tree"
accepted "grep -rn 'dnf repoquery' docs"

# A build in /tmp, which is in memory.
refused "CARGO_TARGET_DIR=/tmp/target cargo test --locked"
refused 'S=/tmp/claude-1000/s/1; export CARGO_TARGET_DIR=$S/target; cargo build --locked'
refused 'S=/tmp/claude-1000/s/1; cargo clippy --target-dir "${S}/target"'
refused $'S=/tmp\nmkdir -p $S/copy\ncd $S/copy && cargo +stable build'
accepted "CARGO_TARGET_DIR=~/.cache/pixodrome-notes/review/target cargo test --locked"
accepted 'S=/tmp/claude-1000/s/1; cargo test --locked > $S/log'
accepted "export CARGO_TARGET_DIR=/tmp/x; unset CARGO_TARGET_DIR; cargo test --locked"
accepted 'cd "$W" && cargo build'
accepted "CARGO_TARGET_DIR=/tmp/target cargo --version"

# Where the work goes.
refused "git push codeberg main"
refused "git -C . push https://codeberg.org/Chevek/Fedora-CCG.git topic"
refused "git push origin HEAD:main"
refused "git push origin main"
refused "git push -q 2>&1"
refused "git push -u origin HEAD"
refused "git checkout main && git push"
refused "git switch main && git merge --no-ff topic && git push"
refused "git checkout -- value && git push"
refused "git push origin @"
refused "git push -o ci.skip origin main"
refused "git push https://github.com/Chevek/pixodrome main"
accepted "git push -qu origin topic"
accepted "git switch -c topic && git push -u origin HEAD"
accepted "git push origin --delete topic"
accepted "git push origin v0.2.0"
accepted "git clone https://codeberg.org/bloudraad/akasia"
git -C "$repository" switch -qc topic
accepted "git push -q"

# Slow trials without their case, and waiting for GitHub.
refused "tests/containers/leftovers.sh"
refused "tests/containers/leftovers.sh 45 > log 2>&1"
refused "bash tests/containers/leftovers.sh --jobs 4 44 45"
refused "tests/containers/nvidia-update.sh 44"
accepted "tests/containers/leftovers.sh 45 lact"
accepted "tests/containers/leftovers.sh --list 44"
accepted 'tests/containers/leftovers.sh 45 "$@"'
accepted "wc -l tests/containers/leftovers.sh"
refused "gh pr checks 115 --watch"
refused "timeout 100 gh run watch 1234"
accepted "gh pr checks 115"
refused "sleep 175; tail -1 trial.log"
refused "sleep 3m && cat trial.log"
refused "sleep 1m 5s"
refused "until [[ -e done ]]; do sleep 60; done"
accepted "sleep 20; tail -1 trial.log"
accepted 'sleep "$pause"'
accepted "podman run --rm fedora sleep 600"
background=1
accepted "gh pr checks 115 --watch"
# A wait that may never end: on 02/01/2027, the first of these loops found itself for 6 hours.
refused "while pgrep -f ticket-277/old-all.sh >/dev/null; do sleep 5; done; cat diff.txt"
refused "until [[ -e done ]]; do sleep 60; done"
refused "while true; do grep -q passed trial.log && break; sleep 5; done"
refused "bash -c 'until [[ -e done ]]; do sleep 5; done'"
accepted "timeout 1800 bash -c 'until [[ -e done ]]; do sleep 60; done'; cat done"
accepted 'until [[ -e done ]] || ((SECONDS > 600)); do sleep 5; done'
accepted "for i in {1..100}; do [[ ! -e done ]] || break; sleep 5; done"
accepted 'while read -r name; do tests/containers/leftovers.sh 45 "$name"; done < names'
accepted 'while IFS= read -r name; do podman rm "$name"; sleep 1; done < names'
accepted "timeout 600 tail --pid=1234 -f /dev/null"
accepted "until grep -q 'a \` alone' log; do sleep 1; ((SECONDS < 60)) || break; done"
accepted "podman exec here bash -c 'until [[ -e done ]]; do sleep 5; done'"
background=""
refused "while pgrep -f old-all.sh > /dev/null; do sleep 5; done"
refused "until ! pgrep -af old-all.sh; do :; done"
refused 'while [[ -n $(pgrep -f old-all.sh) ]]; do sleep 5; done'
refused "while true; do pgrep -f old-all.sh || break; sleep 5; done"
refused "timeout 600 bash -c 'while pgrep -f old-all.sh; do sleep 5; done'"
accepted "while pgrep -x rustc; do sleep 5; done"
accepted "until [[ -e done ]]; do sleep 5; done"
accepted "pgrep -af old-all.sh; while read -r line; do echo x; done < list"
accepted $'cat > wait.sh <<E\nwhile pgrep -f x; do sleep 5; done\nE'

# The code of another command: a failure of tools/check.sh was read as 0.
refused 'tools/check.sh > log; echo "$d $(git log -1 --format=%h) check: $?"'
refused 'tools/check.sh; printf "%s %s\n" "$(date)" $?'
refused 'tools/check.sh; echo `date` ${?}'
refused 'for v in 44 45; do x $v; echo "$(date +%T) $v $?"; done'
accepted 'tools/check.sh; code=$?; echo "$(date) $code"'
accepted 'tools/check.sh; echo "$? $(date)"'
accepted 'tools/check.sh; echo "$((SECONDS / 60)) min, $?"'
accepted 'echo "$(tools/check.sh > log; echo $?) at $(date)"'
accepted "echo 'no \$? here' \"\$(date)\""
accepted "echo 'a \` alone' \$?"

# What others read.
submitted "gh issue create --repo CachyOS/copr-linux-cachyos --title x --body y"
submitted "gh issue comment https://github.com/CachyOS/copr-linux-cachyos/issues/136 --body y"
submitted "gh api repos/terrapkg/packages/issues -f title=x"
submitted "gh api -X POST repos/terrapkg/packages/issues --input file"
submitted "gh pr -R x/y comment 1 --body z"
submitted "gh issue --repo x/y create --title z"
accepted "gh pr create --title x --body 'https://github.com/other/repo/issues/3 explains it'"
accepted "gh issue view 136 -R CachyOS/copr-linux-cachyos"
accepted "gh api repos/ratatui/ratatui/issues/2651"
accepted "gh api -X GET search/issues -f q=x"
accepted "gh api repos/{owner}/{repo}/issues/3/comments -f body=x"
accepted "gh issue create --title x --body y"
accepted "gh issue comment 3 -R Chevek/pixodrome --body y"
refused "gh issue create --title x --body 'A secret  board 9000 with it'"
echo "On a Secret Board 9000" > "$work/body.md"
refused "gh pr edit 3 --body-file $work/body.md"
refused "gh pr edit 3 -F$work/body.md"
refused "cd $work && gh issue create --title x --body-file body.md"
refused "gh issue create --title x --body \"\$(cat $work/body.md)\""
refused "cat $work/body.md | gh issue create --title x --body-file -"
refused "gh api repos/{owner}/{repo}/issues -F body=@$work/body.md"
refused "gh api repos/{owner}/{repo}/issues --input $work/body.md"
refused $'git commit -F - <<E\nTried on a Secret Board 9000\nE'
refused $'gh pr create --title x --body "$(cat <<\'E\'\nIt\'s on a Secret Board 9000 :)\nE\n)"'
accepted $'gh pr create --title x --body "$(cat <<\'E\'\nIt\'s here :) sudo x\nE\n)"; ls'
accepted "cd $HOME; gh issue create --title x --body-file $HOME/x/body.md"
accepted "grep -r 'Secret Board 9000' ."

# A merge: what tools/check.sh accepted, and nothing else.
refused "gh pr merge 3 --merge"
refused "gh pr merge 3 --merge --match-head-commit $commit"
git -C "$repository" rev-parse "$commit^{tree}" > "$repository/.git/checked-trees"
accepted "gh pr merge 3 --merge --delete-branch"
accepted "gh pr merge 3 --merge --match-head-commit $commit"
accepted 'gh pr merge 3 --merge --match-head-commit "$(git rev-parse topic)"'
accepted "gh pr merge -R Chevek/pixodrome 3 --merge"
accepted "gh pr merge --merge --subject 'Merge it' 3"
# What GitHub already refused, even if tools/check.sh passed here.
echo '[{"name": "Fedora 44", "bucket": "fail"}, {"name": "Fedora 45", "bucket": "pending"}]' > "$work/checks.json"
refused "gh pr merge 3 --merge"
refused "gh pr merge 3 --merge --match-head-commit $commit"
refused "gh api -X PUT repos/Chevek/pixodrome/pulls/3/merge"
echo '[{"name": "Fedora 44", "bucket": "cancel"}, {"name": "Fedora 45", "bucket": "pass"}]' > "$work/checks.json"
accepted "gh pr merge 3 --merge"
# It still runs, after a failure that nobody read: on 31/12/2026, a merge followed six of them.
echo '[{"name": "Fedora 44", "bucket": "pending"}]' > "$work/checks.json"
runs "Checks cancelled" "Checks failure" "Checks success"
refused "gh pr merge 3 --merge"
refused "gh api -X PUT repos/Chevek/pixodrome/pulls/3/merge"
refused "gh pr ready 3"
accepted "gh pr ready 3 --undo"
runs "Checks success" "Other success" "Checks failure"
accepted "gh pr merge 3 --merge"
accepted "gh pr ready 3"
# This very content passed: what came before no longer counts.
runs "Checks failure"
echo '[{"name": "Fedora 44", "bucket": "pass"}]' > "$work/checks.json"
accepted "gh pr merge 3 --merge"
echo '[{"name": "Fedora 44", "bucket": "fail"}]' > "$work/checks.json"
refused "gh pr ready 3"
echo '[{"name": "Fedora 44", "bucket": "pass"}]' > "$work/checks.json"
# What GitHub would close with it: "not fixed: #180" once closed a ticket that nobody had triaged.
closes '{"number": 170}, {"number": 180}'
refused "gh pr merge 3 --merge"
refused "gh api -X PUT repos/Chevek/pixodrome/pulls/3/merge"
closes '{"number": 170}, {"number": 18}'
accepted "gh pr merge 3 --merge"
closes
git -C "$repository" switch -q -c closing
for message in "Found and not fixed: #181" "Still open: #181"; do
    git -C "$repository" -c user.name=test -c user.email=test@example.org commit -q --allow-empty -m "$message"
    head="$(git -C "$repository" rev-parse HEAD)"
    case $message in
        Found*) refused "gh pr merge 3 --merge --match-head-commit $head" ;;
        *) accepted "gh pr merge 3 --merge --match-head-commit $head" ;;
    esac
    git -C "$repository" reset -q --hard main
done
git -C "$repository" switch -q main
# main has moved: the result of the merge was never checked.
other="$work/other"
git clone -q "$work/origin" "$other"
echo new > "$other/new"
git -C "$other" add new
git -C "$other" -c user.name=test -c user.email=test@example.org commit -qm second
git -C "$other" push -q origin main
refused "gh pr merge 3 --merge"
refused "gh pr -R Chevek/pixodrome merge 3 --merge"
refused "gh api -X PUT repos/Chevek/pixodrome/pulls/3/merge"
accepted "gh pr merge --help"

# A directory that is not there: what follows would run elsewhere.
refused "cd $work/absent; tests/containers/apply.sh > ../log"
refused $'cd absent\nls'
accepted "cd $work/absent || exit 1; ls"
accepted "cd $work/absent && ls"
accepted "set -e; cd $work/absent; ls"
accepted "mkdir -p $work/absent; cd $work/absent; ls"
accepted "git worktree add -q $work/absent && ls; cd $work/absent; ls"
accepted "cd $work; cd bin; ls"
accepted 'cd "$S"; cd absent; ls'
accepted "cd; cd -; ls"

# Its own failure is told, and never lets a command go by.
for input in null '[]' '{"tool_input": null}' 'not JSON'; do
    CLAUDE_PROJECT_DIR="$here" bash -c "$hook" <<< "$input" | grep -q '"ask".*judged nothing' || { echo "FAIL silent on: $input"; exit 1; }
done
grep -q '"onFailure": "block"' "$here/.claude/settings.json" || { echo "FAIL a hook that cannot start lets everything by"; exit 1; }
echo "ok   a failure of the hook is told"

# A command that it cannot read is for bash to refuse.
accepted "echo 'not closed"
accepted ""

# The start of a session: only a last run that failed.
session="$(command_of SessionStart)"
start_session() { PATH="$work/bin:$PATH" CLAUDE_PROJECT_DIR="$here" bash -c "$session" < /dev/null; }
printf '#!/usr/bin/bash\n[[ $* != *containers.yml* ]] || echo "Containers 2026-12-27 https://example.org/1"\n' > "$work/bin/gh"
[[ $(start_session) == *"Containers 2026-12-27 https://example.org/1"* ]] || { echo "FAIL the failed night is not told"; exit 1; }
echo "ok   a failed night is told"
# The filter of the script itself, on what GitHub would answer.
cat > "$work/bin/gh" <<E
#!/usr/bin/bash
jq -r "\${@: -1}" "$work/runs.json"
E
runs() {
    local conclusion list=()
    for conclusion; do list+=("{\"workflowName\": \"Checks\", \"conclusion\": \"$conclusion\", \"createdAt\": \"2026-12-30\", \"url\": \"u\"}"); done
    (IFS=,; echo "[${list[*]}]") > "$work/runs.json"
}
runs cancelled failure success
[[ $(start_session) == *"Checks 2026-12-30"* ]] || { echo "FAIL a cancelled run hides the failure before it"; exit 1; }
echo "ok   a cancelled run does not hide the failure before it"
runs cancelled success failure
[[ -z $(start_session) ]] || { echo "FAIL a failure that was corrected is told"; exit 1; }
echo "ok   a failure that was corrected is not told"
printf '#!/usr/bin/bash\nexit 1\n' > "$work/bin/gh"
[[ -z $(start_session) ]] || { echo "FAIL something is told without a network"; exit 1; }
echo "ok   without a network, nothing is told"

# Also at the start: what former sessions left in memory.
grep -q 'old-temporary-files.sh"\?$' <<< "$(command_of SessionStart 1)" || { echo "FAIL the former files are not looked for"; exit 1; }
left="$work/sessions"
mkdir -p "$left/former" "$left/small" "$left/open"
# Not a whole number of MB: du rounds up, and some file systems also count the directory.
head -c 2560K /dev/zero | tee "$left/former/target" > "$left/open/target"
echo note > "$left/small/note"
find "$left/former" "$left/small" -exec touch -d "2 days ago" {} +
told="$("$here/.claude/hooks/old-temporary-files.sh" "$left" 2)"
[[ $told == *"left 3 MB in memory: $left/former."* && $told != *"$left/open"* && $told != *"$left/small"* ]] ||
    { echo "FAIL the large files of a former session: $told"; exit 1; }
[[ -e $left/former/target && -z $("$here/.claude/hooks/old-temporary-files.sh" "$work/absent") ]] ||
    { echo "FAIL something was deleted, or told without a directory"; exit 1; }
echo "ok   the large files of a former session are told, and stay"
