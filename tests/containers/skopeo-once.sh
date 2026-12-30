#!/usr/bin/bash
# Every plan and every list asks the registry of the signed driver the same: once for each
# container, if /var/cache/inspected is there, and each time without it. A failure is not kept.
# The real skopeo is skopeo.real.
answer="/var/cache/inspected/$(sha256sum <<< "$*" | cut -d ' ' -f 1)"
[[ -d ${answer%/*} ]] || exec /usr/bin/skopeo.real "$@"
if [[ ! -e $answer ]]; then /usr/bin/skopeo.real "$@" > "$answer.$$" || exit; mv "$answer.$$" "$answer"; fi
exec cat "$answer"
