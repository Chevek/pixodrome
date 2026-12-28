#!/usr/bin/bash
# Tests what tells whether system updates wait, with a false dnf.
set -eu
here="$(cd "$(dirname "$0")/.." && pwd)"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
mkdir -p "$work/bin" "$work/scripts"
cp "$here/system/pixodrome-check-updates" "$work/scripts/"
cat > "$work/bin/dnf" <<'END'
#!/usr/bin/bash
echo "$*" >> "$WORK/asked"
for option; do case "$option" in --setopt=logdir=*) logs="${option##*=}" ;; esac; done
case " $* " in
    *" check-upgrade "*)
        : > "$logs/dnf5.log"
        while read -r repository; do
            echo "2026-12-28 WARNING Error loading repo \"$repository\" (skipping due to x)" >> "$logs/dnf5.log"
        done < "$WORK/unreachable"
        exit "$(cat "$WORK/code")" ;;
    *" upgrade --assumeno "*) cat "$WORK/answer" >&2; exit "$(cat "$WORK/upgrade")" ;;
    *) exit 2 ;;
esac
END
# shellcheck disable=SC2016
printf '#!/usr/bin/bash\n[[ $1 == only-held && $(cat) == *"Operation aborted"* && -e $WORK/held ]]\n' \
    > "$work/scripts/pixodrome-module-build"
chmod +x "$work/bin/dnf" "$work/scripts/pixodrome-module-build"
export WORK="$work" PATH="$work/bin:$PATH"

# The code of the search, that of the upgrade and what it says, then the expected code and output.
expect() {
    local what="$1" code=0 output
    echo "$2" > "$work/code"; echo "$3" > "$work/upgrade"; echo "$4" > "$work/answer"
    : > "$work/asked"
    output="$("$work/scripts/pixodrome-check-updates" 2> "$work/errors")" || code=$?
    [[ $code == "$5" && $output == "$6" ]] || { echo "FAIL $what: code $code, $output"; exit 1; }
    echo "ok   $what"
}
aborted="Operation aborted by the user."
: > "$work/unreachable"
expect "nothing waits" 0 0 "" 0 ""
expect "updates wait" 100 1 "$aborted" 100 ""
expect "DNF announces what it cannot install" 100 0 "Nothing to do." 0 ""
touch "$work/held"
expect "only what was held back is left" 100 1 "$aborted" 101 ""
rm "$work/held"
expect "DNF cannot tell" 1 0 "" 1 ""
expect "the upgrade cannot tell" 100 1 "Cannot solve this." 1 ""
grep -qx "Cannot solve this." "$work/errors" || { echo "FAIL the reason is lost"; exit 1; }
printf '%s\n' updates copr:games updates > "$work/unreachable"
expect "the repositories that do not answer are named once" 100 1 "$aborted" 100 $'copr:games\nupdates'
grep -q -- "upgrade --assumeno .*--disable-repo=copr:games --disable-repo=updates" "$work/asked" ||
    { echo "FAIL they are asked again"; exit 1; }
echo "ok   and are not asked again"
