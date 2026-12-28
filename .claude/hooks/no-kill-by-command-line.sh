#!/usr/bin/bash
# Claude Code asks this before each command of its Bash tool (.claude/settings.json), with
# the command as JSON. Refuses to stop processes found by their whole command line: the
# shell that runs the command has the same words in its own, and stops itself first.
command="$(python3 -I -c 'import json, sys; print(json.load(sys.stdin)["tool_input"]["command"])')" || exit 0
starts='(^|[;&|({]|\b(do|then|else|sudo|xargs))[[:space:]]*'
by_line='[^;&|]*[[:space:]](-[a-zA-Z]*f[a-zA-Z]*|--full)([[:space:]]|$)'
if grep -qE "${starts}pkill$by_line|${starts}kill[^;&|]*(\\\$\(|\`)[[:space:]]*pgrep$by_line" <<< "$command"; then
    echo "pkill -f also stops the shell that runs it, whose command line holds the same words, and the" \
        "processes of others. Keep the number of what you start (\$!) and use: kill NUMBER. For a" \
        "background task, use TaskStop." >&2
    exit 2
fi
