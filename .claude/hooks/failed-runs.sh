#!/usr/bin/bash
# At the start of a session, tells Claude Code which workflows of GitHub failed the last time
# they ended on main. A cancelled run says nothing of the code: the one before counts. Says nothing when all is well, or without a network.
cd "$(dirname "$0")/../.." || exit 0
for workflow in checks.yml containers.yml random-machines.yml; do
    timeout 10 gh run list --branch main --workflow "$workflow" --status completed --limit 20 \
        --json workflowName,conclusion,createdAt,url \
        --jq 'map(select(.conclusion != "cancelled" and .conclusion != "skipped"))[:1][] | select(.conclusion == "failure" or .conclusion == "timed_out") | "\(.workflowName) \(.createdAt[:10]) \(.url)"' 2> /dev/null &
done | sed 's/^/The last run on main failed: /'
exit 0
