#!/usr/bin/bash
# Installs DaVinci Resolve in a container as Pixodrome does on a computer, drives it with a mouse and
# a keyboard, and checks what it does. Nothing is installed on this computer, and Resolve never enters
# the repository.
#
#   tools/resolve.sh create 45 FILE.zip     a Fedora container where Pixodrome installs this version,
#                                           with the packages of the catalogue alone, about 2 minutes
#   tools/resolve.sh install 45 FILE.zip    gives another file to Pixodrome in this container: a more
#                                           recent version, or any of them once it is uninstalled
#   tools/resolve.sh libraries 45           what Resolve misses in Fedora, without opening it
#   tools/resolve.sh export 45 [OPTION...]  imports a clip, edits it, exports it, checks the result
#   tools/resolve.sh reinstall 45 [OPTION...]    makes a project, has Resolve uninstalled then installed
#                                           again by Pixodrome, and opens the project
#   tools/resolve.sh update 45 FILE.zip     makes a project, gives a more recent file to Pixodrome, and
#                                           opens the project in the new version
#   tools/resolve.sh open 45 [OPTION...]    opens a new project, and leaves it open
#   tools/resolve.sh do 45 STEP...          clicks and types in it, then takes a picture
#   tools/resolve.sh formats 45 [v|a]       which formats it reads and writes (21.0 at most);
#                                           v: only the images, a: only the sounds
#   tools/resolve.sh import 45 FILE...      whether it reads the image and the sound of these files, of a
#                                           few seconds each (21.0 at most)
#   tools/resolve.sh titles 45              a title in each language of Pixodrome (21.0 at most)
#   tools/resolve.sh remove 45              deletes the container
#
# Options: --no-microphone, --language ja_JP, --card N: the AMD card that draws and computes, as ROCm
# counts them from 0, in place of the one that the menu entry chooses.
# Pictures and results go to target/resolve/45. How to use it: tools/resolve/README.md.
set -euo pipefail
cd "$(dirname "$0")/.."

usage() { sed -n '6,28s/^# \{0,3\}//p' "$0" >&2; exit 2; }
[[ $# -ge 2 && $2 =~ ^[0-9]+$ ]] || usage
action="$1" fedora="$2" name="pixodrome-resolve-$2" results="target/resolve/$2"
shift 2

# Nothing here waits for ever: Resolve can hang without a word.
inside() { timeout --foreground "${limit:-300}" podman exec --user 1000 "$name" bash /tool/inside.sh "$@"; }
as_root() { timeout --foreground 900 podman exec --user 0 "$name" bash /tool/inside.sh "$@"; }
# A container that starts again has no session and no Resolve left from the last trial. Nor are
# its pictures kept.
fresh() {
    rm -rf "$results"
    podman restart --time 0 "$name" > /dev/null
    as_root system
    podman exec --detach --user 1000 "$name" bash /tool/inside.sh session > /dev/null
}
# What the trial left in the container, whether it succeeded or not.
collect() {
    local code=$?
    [[ $code != 124 ]] || echo "FAILED  nothing more happened: stopped after ${limit:-300} s"
    mkdir -p "$results"
    podman exec "$name" tar --create --directory /tmp/results . 2> /dev/null | tar --extract --directory "$results" 2> /dev/null || true
    echo "Pictures and results: $results"
    return "$code"
}

# Pixodrome finds it among the downloads of the user, under the name that its publisher gives it.
give() {
    podman exec --user 1000 "$name" bash -c 'mkdir -p ~/Downloads; rm -f ~/Downloads/DaVinci_Resolve_*'
    podman cp "$1" "$name:/home/tester/Downloads/$(basename "$1")"
}
# With the whole catalogue, but without what Resolve does not need: a package that comes with another
# modification would hide one that the catalogue forgets.
install() {
    local others
    others="$(inside plan | python3 -I tools/resolve/others.py)" || { echo "FAILED  no plan"; exit 1; }
    as_root remember before
    # shellcheck disable=SC2086  # one word each
    inside apply $others
    as_root remember after
}

case "$action" in
    create)
        [[ $# -eq 1 && -f $1 ]] || usage
        ! podman container exists "$name" || { echo "Already there: tools/resolve.sh remove $fedora" >&2; exit 1; }
        # shellcheck disable=SC2034  # for common.sh
        here="$PWD" container="$name" work="$(mktemp -d)"
        trap 'rm -rf "$work"' EXIT
        # shellcheck source=tests/containers/common.sh
        . tests/containers/common.sh
        find_shortcuts
        packaging/build-rpm.sh "$work/rpm" > "$work/log" 2>&1 || { tail -n 20 "$work/log"; exit 1; }
        wait_for_memory "Fedora $fedora"
        # The group core: Pixodrome upgrades it, and every Fedora has it, but not this image.
        prepare_image "$fedora" "dnf upgrade -y --refresh
            dnf install -y --setopt=install_weak_deps=False @core $(requirements) systemd" ||
            { tail -n 20 "$work/log"; exit 1; }
        devices=()
        for device in /dev/dri /dev/kfd; do [[ ! -e $device ]] || devices+=(--device "$device"); done
        [[ ! -d /dev/dri/by-path ]] || devices+=(-v /dev/dri/by-path:/dev/dri/by-path:ro)
        # shellcheck disable=SC2154  # image: prepare_image
        # 2,048 processes, the limit of podman, are not enough for Resolve and FFmpeg together.
        podman run --detach --name "$name" --systemd=always --userns=keep-id:uid=1000,gid=1000 --user root \
            --security-opt label=disable --shm-size 2g --pids-limit=-1 "${devices[@]}" \
            -v "$PWD/tools/resolve:/tool:ro" "$image" \
            bash -c 'until [[ -e /ready ]]; do sleep 0.1; done; exec /sbin/init' > /dev/null
        podman cp "$work"/rpm/pixodrome-[0-9]*.x86_64.rpm "$name:/root/pixodrome.rpm"
        as_root computer
        give "$1"
        install
        inside libraries
        as_root tools "$fedora"
        ;;
    install) [[ $# -eq 1 && -f $1 ]] || usage; fresh; give "$1"; install; inside libraries ;;
    update) [[ $# -ge 1 && -f $1 ]] || usage; fresh; trap collect EXIT; give "$1"; limit=600 inside update "${@:2}" ;;
    libraries) podman start "$name" > /dev/null; inside libraries ;;
    open | export | reinstall | formats | titles) fresh; trap collect EXIT; inside "$action" "$@" ;;
    import)
        [[ $# -ge 1 ]] || usage
        for file; do [[ -f $file ]] || { echo "No such file: $file" >&2; exit 2; }; done
        fresh
        trap collect EXIT
        podman exec --user 1000 "$name" bash -c 'rm -rf /tmp/clips; mkdir /tmp/clips'
        # A number: files of several folders can have the same name.
        number=0
        for file; do
            number=$((number + 1))
            podman cp "$file" "$name:/tmp/clips/$number ${file##*/}"
        done
        inside given
        ;;
    do) [[ $# -ge 1 ]] || usage; trap collect EXIT; inside steps "$@" ;;
    remove) podman rm --force --time 0 "$name" ;;
    *) usage ;;
esac
