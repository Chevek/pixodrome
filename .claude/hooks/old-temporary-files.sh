#!/usr/bin/bash
# At the start of a session, tells Claude Code which directories of former sessions still take
# more than 1 GB in /tmp, which is in memory. Deletes nothing. Says nothing when all is well.
#
#   old-temporary-files.sh [DIRECTORY [MB]]
directory="${1:-/tmp/claude-$UID/s}" limit="${2:-1024}"
[[ -d $directory ]] || exit 0
find "$directory" -mindepth 1 -maxdepth 1 -type d -print0 | while IFS= read -r -d '' session; do
    size="$(du -sm "$session" 2> /dev/null | cut -f 1)"
    [[ ${size:-0} -ge $limit ]] || continue
    # Another session may still work there.
    [[ -z $(find "$session" -type f -mmin -720 -print -quit 2> /dev/null) ]] || continue
    echo "A former session left $size MB in memory: $session. Tell the maintainer what it holds, and delete it only if they agree."
done
exit 0
