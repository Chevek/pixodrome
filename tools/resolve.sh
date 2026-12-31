#!/usr/bin/bash
# Opens DaVinci Resolve in a container, drives it with a mouse and a keyboard, and checks what
# it does. Nothing is installed on this computer, and Resolve never enters the repository.
#
#   tools/resolve.sh create 45 FILE.zip     a Fedora container with this version, about a minute
#   tools/resolve.sh libraries 45           what Resolve misses in Fedora, without opening it
#   tools/resolve.sh export 45 [OPTION...]  imports a clip, edits it, exports it, checks the result
#   tools/resolve.sh open 45 [OPTION...]    opens a new project, and leaves it open
#   tools/resolve.sh do 45 STEP...          clicks and types in it, then takes a picture
#   tools/resolve.sh formats 45 [v|a]       which formats it reads and writes (21.0 at most);
#                                           v: only the images, a: only the sounds
#   tools/resolve.sh titles 45              a title in each language of Pixodrome (21.0 at most)
#   tools/resolve.sh remove 45              deletes the container
#
# Options: --no-microphone, --card N (the only card that computes, from 0), --language ja_JP.
# Pictures and results go to target/resolve/45. How to use it: tools/resolve/README.md.
set -euo pipefail
cd "$(dirname "$0")/.."

usage() { sed -n '5,17s/^# \{0,3\}//p' "$0" >&2; exit 2; }
[[ $# -ge 2 && $2 =~ ^[0-9]+$ ]] || usage
action="$1" fedora="$2" name="pixodrome-resolve-$2" results="target/resolve/$2"
shift 2

inside() { podman exec --user 1000 "$name" bash /tool/inside.sh "$@"; }
# A container that starts again has no session and no Resolve left from the last trial. Nor are
# its pictures kept.
fresh() {
    rm -rf "$results"
    podman restart --time 0 "$name" > /dev/null
    podman exec --detach --user 1000 "$name" bash /tool/inside.sh session > /dev/null
}
# What the trial left in the container, whether it succeeded or not.
collect() {
    local code=$?
    mkdir -p "$results"
    podman cp "$name:/tmp/results/." "$results" > /dev/null 2>&1 || true
    echo "Pictures and results: $results"
    return "$code"
}

case "$action" in
    create)
        [[ $# -eq 1 && -f $1 ]] || usage
        devices=()
        for device in /dev/dri /dev/kfd; do [[ ! -e $device ]] || devices+=(--device "$device"); done
        [[ ! -d /dev/dri/by-path ]] || devices+=(-v /dev/dri/by-path:/dev/dri/by-path:ro)
        # 2,048 processes, the limit of podman, are not enough for Resolve and FFmpeg together.
        podman run --detach --name "$name" --userns=keep-id:uid=1000,gid=1000 --user root \
            --security-opt label=disable --shm-size 2g --pids-limit=-1 "${devices[@]}" \
            -v "$PWD/tools/resolve:/tool:ro" -v "$(realpath "$1"):/resolve.zip:ro" \
            "registry.fedoraproject.org/fedora:$fedora" sleep infinity > /dev/null
        podman exec --user 0 "$name" bash /tool/inside.sh packages "$fedora"
        inside unpack
        ;;
    libraries) podman start "$name" > /dev/null; inside libraries ;;
    open | export | formats | titles) fresh; trap collect EXIT; inside "$action" "$@" ;;
    do) [[ $# -ge 1 ]] || usage; trap collect EXIT; inside steps "$@" ;;
    remove) podman rm --force --time 0 "$name" ;;
    *) usage ;;
esac
