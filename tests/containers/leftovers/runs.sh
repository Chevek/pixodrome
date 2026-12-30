# shellcheck shell=bash
# How leftovers.sh and release-upgrade.sh run their cases: which ones, several at the same time,
# what they download and keep, and how each one ends. The script gives all_versions, all_cases,
# minutes and beginnings, and the functions case_NAME. Then: read_options "$@"; main; eval exit
# To source, not to run.

image=registry.fedoraproject.org/fedora

# The cases with the longest first, and only those of the part K of N: each case goes, in
# this order, to the part that has the least to do.
share_out() {
    local case part least totals=()
    for ((part = 0; part < $2; part++)); do totals[part]=0; done
    for case in "${cases[@]}"; do echo "${minutes[$case]:-1} $case"; done | sort --stable -k 1,1nr |
        while read -r length case; do
            least=0
            for part in "${!totals[@]}"; do ((totals[part] >= totals[least])) || least=$part; done
            totals[least]=$((totals[least] + length))
            [[ $least != "$(($1 - 1))" ]] || echo "$case"
        done
}

# Sets the tasks: for each case, each version.
read_options() {
    local case version
    versions=() cases=() part=1/1 list=
    while [[ $# -gt 0 ]]; do
        case "$1" in
            --jobs | --compilers) read_bound "$1" "${2:-}"; shift ;;
            --part) part="${2:-}"; shift ;;
            --list) list=1 ;;
            *)  if [[ " ${all_versions[*]} " == *" $1 "* ]]; then versions+=("$1")
                elif [[ " ${all_cases[*]} " == *" $1 "* ]]; then cases+=("$1")
                else usage "Neither a version (${all_versions[*]}) nor a case (${all_cases[*]}): $1"; fi ;;
        esac
        shift
    done
    [[ ${#versions[@]} -gt 0 ]] || versions=("${all_versions[@]}")
    [[ ${#cases[@]} -gt 0 ]] || cases=("${all_cases[@]}")
    is_count "${part%/*}" && is_count "${part#*/}" && [[ $part == */* && ${part%/*} -le ${part#*/} ]] ||
        usage "--part needs K/N, such as 2/4: $part"
    mapfile -t cases < <(share_out "${part%/*}" "${part#*/}")
    tasks=()
    for case in "${cases[@]}"; do for version in "${versions[@]}"; do tasks+=("$version $case"); done; done
    if [[ -n $list ]]; then printf '%s\n' "${tasks[@]}"; exit; fi
    [[ ${#tasks[@]} -gt 0 ]] || usage "No case in the part $part"
}

# Sets cli and control, the programs that the cases use.
build_programs() {
    [[ $EUID -ne 0 ]] || { echo "Not as root: the containers must be rootless." >&2; exit 2; }
    mkdir -p "$cache/images"
    find_shortcuts

    cargo build --locked --quiet --manifest-path "$here/Cargo.toml" --package pixodrome-cli --package pixodrome-application \
        --target-dir "$here/target"
    cli="$here/target/debug/pixodrome-cli" control="$here/target/debug/pixodrome-transaction-check"
}

# ───────────────────────── What is downloaded ─────────────────────────

# Copies the files of a directory that find selects: with the same blocks on the disk if it
# can, or else the packages, which nobody changes in place, are the same files.
copy_files() {
    local from="$1" to="$2"
    shift 2
    mkdir -p "$to"
    cd "$from"
    find . -type f "$@" -print0 | xargs -0 --no-run-if-empty cp -p --reflink=always --parents -t "$to" 2> /dev/null || {
        find . -type f "$@" -name '*.rpm' -print0 | xargs -0 --no-run-if-empty cp -pfl --parents -t "$to"
        find . -type f "$@" ! -name '*.rpm' -print0 | xargs -0 --no-run-if-empty cp -pf --parents -t "$to"
    }
    cd - > /dev/null
}

# Runs a command alone on what is kept for this version, by every run or by this one.
alone() {
    local descriptor lock="$1/lock-$version"
    shift
    (
        exec {descriptor}> "$lock"
        flock --timeout 60 "$descriptor" || { echo "waiting for $lock"; flock "$descriptor"; }
        "$@"
    )
}

# The packages for this run, without the old ones, and the lists of the repositories if they are
# recent.
take_packages() {
    mkdir -p "$cache/packages-$version" "$cache/lists-$version"
    find "$cache/packages-$version" -name '*.rpm' -mtime +14 -delete
    copy_files "$cache/packages-$version" "$run/packages-$version" -name '*.rpm'
    find "$cache/lists-$version" -mindepth 2 -maxdepth 2 -name repodata -mmin +180 -printf '%h\0' | xargs -0r rm -rf
    ! has_shortcuts || cp -a --reflink=auto "$cache/lists-$version/." "$run/packages-$version"
}

packages_in() { (cd "$1" && find . -name '*.rpm' -size +0 -printf '%P\t%s %T@\n' | sort); }
# After a case: its new packages, for the next cases and the next runs. Each one appears
# whole, in place of any other.
keep_packages() {
    local package kept="$run/packages-$version"
    comm -23 <(packages_in "$work/packages") <(packages_in "$kept") | cut -f 1 > "$work/new-packages"
    while IFS= read -r package; do
        mkdir -p "$(dirname "$kept/$package")" "$(dirname "$cache/packages-$version/$package")"
        ln -f "$work/packages/$package" "$kept/$package"
        mv -f "$work/packages/$package" "$cache/packages-$version/$package"
    done < "$work/new-packages"
}
# The lists of a repository that no other case has read, for the next ones of this run, or of the
# next runs: the first argument is their directory.
keep_lists() {
    local repository kept
    for repository in "${2:-$work/packages}"/*/; do
        kept="$1/$(basename "$repository")"
        [[ -d $repository/repodata && ! -d $kept/repodata ]] || continue
        mkdir -p "$kept"
        find "$repository" -mindepth 1 -maxdepth 1 ! -name packages -exec cp -a --reflink=auto -t "$kept" {} +
    done
}

# ───────────────────────────── The runs ─────────────────────────────

run_task() {
    version="${1% *}" name="${1#* }"
    case $name in base) try_base ;; *) try_case ;; esac
}

try_base() {
    local recipe kept
    work="$run/$version-$name" base="$bases:$version" container="pixodrome-leftovers-$$-$version-$name"
    mkdir "$work"
    start_label
    trap clean_base EXIT
    trap 'exit 130' INT TERM
    alone "$cache" take_packages
    if ! podman image exists "$image:$version"; then
        touch "$run/pulled-$version"
        podman pull --quiet "$image:$version" > /dev/null
    fi
    if ! has_shortcuts; then make_base; return; fi
    # The one of this day, if it is there: made the same way, from the same image of Fedora.
    recipe="$(
        declare -f make_base inside
        date +%F
        cat "$here/tests/containers/shortcuts.sh"
        podman image inspect --format '{{.Id}}' "$image:$version"
    )"
    kept="localhost/pixodrome-leftovers-base:$version-$(sha256sum <<< "$recipe" | cut -c 1-16)"
    if podman image exists "$kept"; then podman tag "$kept" "$base"
    else
        make_base --change "LABEL pixodrome-day=$(date +%F)"
        podman tag "$base" "$kept"
    fi
    # The lists that find_beginning looks at, read once for all the cases.
    compgen -G "$run/packages-$version/updates-*/repodata/repomd.xml" > /dev/null ||
        podman run --rm --name "$container" --label "pixodrome-run=$$" \
            --volume "$run/packages-$version:/var/cache/libdnf5:z" "$base" dnf makecache >> "$work/log" 2>&1 ||
        fail "the lists of the repositories cannot be read"
    alone "$cache" keep_lists "$cache/lists-$version" "$run/packages-$version"
}
clean_base() {
    local code=$?
    trap '' INT TERM
    podman rm --force --ignore --time 0 "$container" > /dev/null || true
    end_label
    exit "$code"
}

# Only what this case created.
clean() {
    local code=$?
    trap '' INT TERM
    podman rm --force --ignore --time 0 "$container" > /dev/null || true
    if [[ $code != 130 ]]; then alone "$cache" alone "$run" keep_packages || echo "The new packages are not kept"; fi
    if [[ $code == 0 ]]; then
        alone "$run" keep_lists "$run/packages-$version" || echo "The lists of the repositories are not kept"
        ! has_shortcuts || alone "$cache" keep_lists "$cache/lists-$version" || echo "The lists of the repositories are not kept"
    # Perhaps because of them: a repository may have removed a package since.
    elif [[ $code != 130 ]]; then
        alone "$cache" rm -rf "$cache/lists-$version"
        forget_beginning
    fi
    end_label
    rm -rf "$work"
    exit "$code"
}

try_case() {
    choices=() not_tried=() asker=root SECONDS=0
    work="$run/$version-$name" base="$bases:$version" container="pixodrome-leftovers-$$-$version-$name"
    mkdir "$work"
    start_label
    trap clean EXIT
    trap 'exit 130' INT TERM
    alone "$run" copy_files "$run/packages-$version" "$work/packages"
    "case_$name"
    [[ ${#begun[@]} == 0 ]] || fail "its beginning has more than this case"
    echo "     ends after $SECONDS s"
    [[ ${#not_tried[@]} -gt 0 ]] || return 0
    printf 'NOT TRIED %s\n' "${not_tried[@]}"
    exit 1
}

# Only what this run created.
clean_run() {
    local version
    for version in "${versions[@]}"; do
        podman rmi --ignore "$bases:$version" > /dev/null || true
        [[ ! -e $run/pulled-$version ]] || podman rmi --ignore "$image:$version" > /dev/null 2>&1 || true
    done
    rm -rf "$run"
}

# Read whole before it runs, with its last line: this file may change meanwhile.
main() {
    local others="" directory task ready=()
    build_programs
    # What a run that was killed has left. The images are only for the runs that go on.
    for directory in "$cache"/run-*; do
        [[ -d $directory ]] || continue
        if kill -0 "${directory##*-}" 2> /dev/null; then others=1; else rm -rf "$directory"; fi
    done
    [[ -n $others ]] || find "$cache/images" -mindepth 1 -maxdepth 1 -mtime +14 -exec rm -rf {} +

    run="$cache/run-$$" bases="localhost/pixodrome-leftovers-$$"
    mkdir "$run"
    trap clean_run EXIT
    remove_old_computers
    set_bounds "$cache" "${#tasks[@]}"
    few_processors "$compilers" > "$run/cpuinfo"
    echo "     ${#tasks[@]} cases, $at_once at the same time with $compilers compilers each"

    run_tasks "${versions[@]/%/ base}"
    for task in "${tasks[@]}"; do
        if [[ " ${failed[*]} " == *" ${task% *} base "* ]]; then failed+=("$task"); else ready+=("$task"); fi
    done
    run_tasks "${ready[@]}"
    if [[ ${#failed[@]} -gt 0 ]]; then
        printf 'FAILED or not tried: Fedora %s\n' "${failed[@]}"
        exit 1
    fi
    echo "ok   everything, $(date +%F)"
}
