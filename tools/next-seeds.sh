#!/usr/bin/bash
# Says which seeds the random test tries this night, for .github/workflows/random-machines.yml:
# new ones after a success, the same ones after a failure. Otherwise the success of other machines,
# the next night, would hide a failure that nobody corrected.
#
#   tools/next-seeds.sh        for example 50001-50040
set -euo pipefail
# About 15 minutes on GitHub.
seeds=40
# The one that is running has not succeeded yet. None at all, the first night.
last="$(gh run list --workflow random-machines.yml --branch main --status success --limit 1 \
    --json number --jq '.[0].number // 0')"
[[ $last =~ ^[0-9]+$ ]] || { echo "GitHub does not say which night succeeded last: $last" >&2; exit 1; }
first=$(((last + 1) * 10000 + 1))
echo "$first-$((first + seeds - 1))"
