# shellcheck shell=bash
# What the trials in containers share: how many run at once, with how many compilers, and
# the room for systemd. To source, not to run.

# How many containers run at once, and how many compilers in each: at_once and compilers,
# unless they are already set. A container is counted for 1.5 GB of memory: a compiler takes
# about 150 MB and a transaction of DNF 1 GB, but most of the time a case has less than 0.5 GB
# (30/12/2026). It is counted for 6 GB of disk. The first argument is the
# directory of what is downloaded, if there is one; the second one, how many cases there are: a few of
# them have more compilers each.
#
# Together they may ask for 2.5 times the processors: most of the time, a container downloads,
# installs or waits for one process. With 1.5 times, a module took three times longer to
# build, and the longest case with it.
set_bounds() {
    local processors memory disk storage
    processors="$(nproc)"
    memory=$(($(available_memory) - $(reserve) / 2))
    storage="$(podman info --format '{{.Store.GraphRoot}}')"
    disk="$(smallest "$(free_disk "$storage")" "$(free_disk "${1:-$storage}")")"
    if [[ -z ${at_once:-} ]]; then
        at_once="$(smallest $((processors / 4)) $((memory * 2 / 3)) $((disk / 6)))"
        # A small computer still gains from two: one downloads while the other compiles.
        if ((at_once < 2)); then at_once=$((memory >= 4 && disk >= 12 ? 2 : 1)); fi
        at_once="$(smallest "$at_once" "${2:-$at_once}")"
    fi
    if [[ -z ${compilers:-} ]]; then
        compilers="$(smallest "$processors" $((processors * 5 / 2 / at_once)) $((memory * 5 / at_once)))"
        ((compilers >= 2)) || compilers=2
    fi
}

# What the trials keep between the runs. It can be deleted when nothing runs.
cache="${PIXODROME_TEST_CACHE:-${XDG_CACHE_HOME:-$HOME/.cache}/pixodrome-tests}"

# Whether this run has the shortcuts of shortcuts.sh. GitHub has none: every night, everything is
# made again there. Nor has this computer with PIXODROME_NO_SHORTCUTS=1.
has_shortcuts() { [[ -z ${GITHUB_ACTIONS:-}${PIXODROME_NO_SHORTCUTS:-} ]]; }

# The options of podman for them, as an array, faster: what ccache and depmod have made, and
# HARDLINK=no. This is a setting of the packages of the headers of CachyOS: otherwise they look for
# the files that another kernel already has, one by one, up to 40 s, only to save space on the disk.
# Not in /etc/sysconfig/kernel, which comes with grubby.
# shellcheck disable=SC2034  # for the scripts that start the containers
find_shortcuts() {
    faster=()
    has_shortcuts || return 0
    # For root and akmods of each container.
    mkdir -p "$cache/compiled"/{ccache,depmod}
    chmod 777 "$cache/compiled"/{ccache,depmod}
    find "$cache/compiled/depmod" -mindepth 1 -maxdepth 1 -mtime +14 -exec rm -rf {} +
    # The RPM of the same files is built once, for all the scripts, and what is compiled once for the
    # same sources: packaging/build-rpm.sh.
    export PIXODROME_RPM_CACHE="$cache/rpm"
    mkdir -p "$cache/rpm"
    find "$cache/rpm" -mindepth 1 -maxdepth 1 -mtime +14 ! -name compiled -exec rm -rf {} +
    faster=(--env HARDLINK=no --volume "$cache/compiled:/var/cache/compiled:z")
}

# In GB. Other programs of this computer use the memory too, and what they need changes: no
# container starts while less than the reserve is available, 8 GB or a third of all.
# PIXODROME_MEMINFO: another file for the memory, for tests/containers-common.sh.
memory_of() { awk -v name="$1:" '$1 == name { print int($2 / 1048576) }' "${PIXODROME_MEMINFO:-/proc/meminfo}"; }
available_memory() { memory_of MemAvailable; }
reserve() { smallest 8 $(($(memory_of MemTotal) / 3)); }
# Fails after PIXODROME_MEMORY_WAIT seconds (45 minutes).
wait_for_memory() {
    local said="" waited=0
    while (($(available_memory) < $(reserve))); do
        if ((waited >= ${PIXODROME_MEMORY_WAIT:-2700})); then
            echo "Too little memory is available to start $1: $(available_memory) GB, $(reserve) GB needed" >&2
            return 1
        fi
        [[ -n $said ]] || echo "waiting: $(available_memory) GB of memory available, $(reserve) GB needed to start $1"
        said=1
        sleep 5
        waited=$((waited + 5))
    done
}
free_disk() { df --output=avail --block-size=1G "$1" | tail -n 1 | tr -d ' '; }
smallest() { printf '%s\n' "$@" | sort -n | head -n 1; }
usage() { echo "$1" >&2; exit 2; }
# The options --jobs N and --compilers N, that set these bounds.
read_bound() {
    is_count "${2:-}" || usage "$1 needs a number"
    case "$1" in --jobs) at_once="$2" ;; --compilers) compilers="$2" ;; esac
}
is_count() { [[ $1 =~ ^[1-9][0-9]{0,2}$ ]]; }

# The list of the processors to show in a container, in place of /proc/cpuinfo: this many of
# them. akmodsbuild counts them there for "make -j". Nothing else reaches it: neither the
# variables and macros of rpm nor a quota, and the cgroup cpuset is not for rootless ones.
few_processors() { awk -v left="$1" '{ print } /^$/ && --left == 0 { exit }' /proc/cpuinfo; }

# Makes each line that comes in name its version and case, and writes it whole.
# shellcheck disable=SC2154  # version and name are those of the task
label() {
    local line
    trap '' INT TERM
    while IFS= read -r line || [[ -n $line ]]; do
        [[ $line == *"Fedora $version, $name: "* ]] || line="     Fedora $version, $name: ${line#     }"
        printf '%s\n' "${line:0:2000}"
    done
}

# From now on, all that this subshell writes goes through label, by a file in $work. The end
# of it must be waited for, or its last lines would come after those of the script.
# shellcheck disable=SC2154
start_label() {
    mkfifo "$work/output-lines"
    label < "$work/output-lines" &
    labeller=$!
    exec > "$work/output-lines" 2>&1
}
end_label() { exec >&- 2>&-; wait "$labeller"; }

# Runs "run_task TASK" for each argument, at_once of them at the same time, each in a
# subshell. The ones that fail are added to failed. They give all their containers the label
# pixodrome-run=$$, so that an interruption can remove them at once.
declare -A running=()
failed=()
run_tasks() {
    local task
    trap stop_tasks INT TERM
    for task in "$@"; do
        ((${#running[@]} < at_once)) || end_task
        wait_for_memory "$task" || { failed+=("$task"); continue; }
        run_task "$task" &
        running[$!]="$task"
    done
    while ((${#running[@]} > 0)); do end_task; done
}
end_task() {
    local ended="" code=0 pid
    # One that ended during another command: wait -n may have forgotten it.
    for pid in "${!running[@]}"; do kill -0 "$pid" 2> /dev/null || ended="$pid"; done
    if [[ -n $ended ]]; then wait "$ended" || code=$?; else wait -n -p ended "${!running[@]}" || code=$?; fi
    [[ -n $ended ]] || { echo "Lost: ${running[*]}" >&2; exit 1; }
    [[ $code == 0 ]] || failed+=("${running[$ended]}")
    unset "running[$ended]"
}
# Bash only sees a signal when its command ends: so end what each of them waits for.
stop_tasks() {
    local pid
    trap '' INT TERM
    for pid in "${!running[@]}"; do
        kill "$pid" 2> /dev/null || true
        pkill -TERM -P "$pid" || true
    done
    podman ps --all --quiet --filter "label=pixodrome-run=$$" | xargs --no-run-if-empty podman rm --force --time 0 > /dev/null || true
    wait
    exit 130
}

# Ends the script with 1 if one of these repositories of Terra, such as terra45, does not answer:
# nothing is tried, which is not the same as a failure of Pixodrome. DNF would only say, much later,
# that a package is missing. Terra has two servers: the one of its files, which the first installation
# of the catalogue asks, and the one of the list of its mirrors, which DNF asks then.
ask_terra() {
    local repository url why silent=""
    for repository; do
        for url in "https://repos.fyralabs.com/$repository/repodata/repomd.xml" \
            "https://tetsudou.fyralabs.com/metalink?repo=$repository&arch=x86_64"; do
            why="$(curl -fsS --retry 2 --max-time 20 --output /dev/null "$url" 2>&1)" && continue
            echo "NOT TRIED $repository: Terra does not answer, $url: ${why##*$'\n'}"
            silent=1
        done
    done
    [[ -z $silent ]] || exit 1
}

# Sets image, the Fedora of this version where a trial starts. On this computer, these commands have
# already run there today: the packages of the trial. The trial runs them again all the same, so the
# repositories still answer, and an update of this hour still comes. To call with the $container
# and the $work of the trial.
# shellcheck disable=SC2154
prepare_image() {
    local commands="$2" fedora="registry.fedoraproject.org/fedora:$1"
    image="$fedora"
    has_shortcuts && has_room_for_images || return 0
    podman image exists "$fedora" || podman pull --quiet "$fedora" > /dev/null
    image="localhost/pixodrome-prepared:$1-$({ date +%F; echo "$commands"; podman image inspect --format '{{.Id}}' "$fedora"; } |
        sha256sum | cut -c 1-16)"
    if podman image exists "$image"; then return; fi
    remove_old_computers
    # Not "podman build": one that is interrupted leaves its containers.
    { podman run --detach --init --name "$container" "$fedora" sleep infinity &&
        podman exec "$container" bash -euo pipefail -c "$commands" &&
        podman commit --quiet --change "LABEL pixodrome-day=$(date +%F)" "$container" "$image" &&
        podman rm --force --time 0 "$container"; } >> "$work/log" 2>&1
}
# All the images of a day take about 40 GB, half of them for nvidia-update.sh.
has_room_for_images() { (($(free_disk "$(podman info --format '{{.Store.GraphRoot}}')") >= 20)); }
# What the package of Pixodrome needs, for these commands. Not the other packages of the same file,
# which come after it.
# shellcheck disable=SC2154
requirements() { sed -n -e '/^%package /q' -e 's/^Requires: *//p' "$here/packaging/pixodrome.spec" | xargs; }

# Makes the packages of a directory, such as the one of packaging/build-rpm.sh, a repository of the
# container: "dnf install NAME" then finds them, as in a real one. To call again after a change.
# shellcheck disable=SC2154
serve_packages() {
    { podman exec "$container" bash -euo pipefail -c 'rm -rf /srv/packages
            dnf install -y createrepo_c' &&
        podman cp "$1/." "$container:/srv/packages" &&
        podman exec "$container" bash -euo pipefail -c 'createrepo_c --quiet /srv/packages
            printf "[local-packages]\nname=Local packages\nbaseurl=file:///srv/packages\ngpgcheck=0\nmetadata_expire=0\n" \
                > /etc/yum.repos.d/local-packages.repo'; } >> "$work/log" 2>&1
}

# Runs try_version for these versions side by side, each in a subshell with its own $container and
# its own copy of the files of $work. It ends the script if one fails.
try_versions() {
    local version worker workers=() status=0
    trap 'kill "${workers[@]}" 2> /dev/null || true; wait; exit 130' INT TERM
    for version; do
        try_apart "$version" &
        workers+=($!)
    done
    for worker in "${workers[@]}"; do wait "$worker" || status=1; done
    [[ $status == 0 ]] || exit 1
}
try_apart() {
    trap clean EXIT
    trap 'exit 130' INT TERM
    cp -r "$work" "$work-$1"
    work="$work-$1" container="$container-$1"
    try_version "$1"
}

# The images that the trials keep are only good for one day: the computers of nvidia-update.sh, about
# 3 GB each, the base images and the beginnings of leftovers.sh, and those of prepare_image.
# Those that a container uses stay.
remove_old_computers() {
    local id day
    podman images --filter label=pixodrome-day --format '{{.ID}} {{index .Labels "pixodrome-day"}}' | sort -u |
        while read -r id day; do
            [[ $day == "$(date +%F)" ]] || podman rmi "$id" > /dev/null 2>&1 || true
        done
    # The lists of the repositories are kept for three hours, so what leftovers.sh began with them too.
    podman images --quiet --filter label=pixodrome-begun --filter until=5h | sort -u |
        while read -r id; do podman rmi "$id" > /dev/null 2>&1 || true; done
}

# systemd needs instances of inotify, which the kernel counts for each user, all containers
# and the desktop session together: 128 by default. Without one, it only says "Failed to
# connect to system scope bus: Connection refused". A container with a session takes about
# 20 of them, and GNOME Shell more.
# PIXODROME_INOTIFY_LIMIT: another file for the limit, for tests/containers-common.sh.
inotify_limit() { cat "${PIXODROME_INOTIFY_LIMIT:-/proc/sys/fs/inotify/max_user_instances}"; }
# Those of the containers belong to other users, which only their namespace can read.
free_inotify() {
    local used
    used="$({ find_inotify; podman unshare bash -c "$(declare -f find_inotify); find_inotify"; } | sort -u | wc -l)"
    echo $(($(inotify_limit) - used))
}
# Not with "find": it aborts now and then, when a process ends while it reads /proc.
find_inotify() {
    python3 -I -c '
import glob, os
for path in glob.iglob("/proc/[0-9]*/fd/*"):
    try:
        if os.readlink(path) == "anon_inode:inotify":
            print(path)
    except OSError:
        pass
'
}

# Waits until this many instances are free (40), before systemd starts. Fails after
# PIXODROME_INOTIFY_WAIT seconds (45 minutes). Until inotify_is_taken, no other container
# counts them: systemd takes its own a little later.
wait_for_inotify() {
    local need="${1:-40}" free said="" waited=0
    exec 7> "${XDG_RUNTIME_DIR:-/tmp}/pixodrome-inotify-$UID.lock"
    flock 7
    while free="$(free_inotify)"; ((free < need)); do
        if ((waited >= ${PIXODROME_INOTIFY_WAIT:-2700})); then
            echo "Too few instances of inotify are free for systemd: $free, $need needed. The limit of the kernel," \
                "fs.inotify.max_user_instances = $(inotify_limit), is for all the programs and containers of this user." >&2
            inotify_is_taken
            return 1
        fi
        [[ -n $said ]] || echo "waiting: $need instances of inotify needed by systemd, $free free (fs.inotify.max_user_instances = $(inotify_limit))"
        said=1
        sleep 5
        waited=$((waited + 5))
    done
}
inotify_is_taken() { exec 7>&-; }
# After a failure: says so when they are nearly all taken, the likely reason.
explain_inotify() {
    local free
    free="$(free_inotify)"
    ((free < 10)) || return 0
    echo "Only $free instances of inotify are free: systemd may have failed for that reason" \
        "(fs.inotify.max_user_instances = $(inotify_limit), for all the programs of this user)."
}
