#!/usr/bin/bash
# Tests what turns on a GNOME extension, and its checks in the catalogue, with a
# fake gsettings: nothing reaches the settings of the user who runs this test.
set -euo pipefail
here="$(cd "$(dirname "$0")/.." && pwd)"
# Written again at each run.
root="$here/target/tmp/gnome-extension"
mkdir -p "$root/bin" "$root/settings"
uuid=caffeine@patapon.info

# Each key is a file, with the text that the real one writes. As the real one, it
# understands [] where a list of texts is expected.
cat > "$root/bin/gsettings" <<END
#!/usr/bin/bash
[[ \$2 == org.gnome.shell && -e "$root/settings/\$3" ]] || { echo "No such key" >&2; exit 1; }
case \$1 in
    get) cat "$root/settings/\$3" ;;
    set)
        echo "\$3" >> "$root/written"
        [[ \$(< "$root/locked") == no ]] || { echo "The key is not writable" >&2; exit 1; }
        value="\$4"
        [[ \$value != "[]" ]] || value="@as []"
        printf '%s\n' "\$value" > "$root/settings/\$3" ;;
esac
END
# shellcheck disable=SC2016  # expanded by the fake rpm
printf '#!/usr/bin/bash\n[[ $(< "%s/installed") == yes ]]\n' "$root" > "$root/bin/rpm"
chmod +x "$root/bin/gsettings" "$root/bin/rpm"
echo yes > "$root/installed"
echo no > "$root/locked"

fail() { echo "FAIL $1"; exit 1; }
value() { printf '%s' "$(< "$root/settings/$1")"; }
settings() {
    printf '%s\n' "$1" > "$root/settings/enabled-extensions"
    printf '%s\n' "$2" > "$root/settings/disabled-extensions"
    echo "${3:-false}" > "$root/settings/disable-user-extensions"
    : > "$root/written"
}
turn_on() { PATH="$root/bin:/usr/bin" "$here/system/pixodrome-gnome-extension" "$@" > /dev/null 2>&1; }
# This check of the modification answers yes or no.
answers() {
    local script result=no
    script="$(python3 -I -c '
import sys, tomllib
catalogue = tomllib.load(open(sys.argv[1], "rb"))
print(next(m[sys.argv[2]] for m in catalogue["modification"] if m["id"] == "caffeine"))
' "$here/modifications.toml" "$2")"
    if PATH="$root/bin:/usr/bin" bash -c "$script" > /dev/null 2>&1; then result=yes; fi
    [[ $result == "$3" ]] || fail "$1: $2 answers $result"
}
# From these two lists to these two others, and the keys written, in order.
expect() {
    settings "$2" "$3"
    turn_on "$uuid" || fail "$1: error"
    [[ $(value enabled-extensions) == "$4" ]] || fail "$1: enabled $(value enabled-extensions)"
    [[ $(value disabled-extensions) == "$5" ]] || fail "$1: disabled $(value disabled-extensions)"
    [[ $(xargs < "$root/written") == "$6" ]] || fail "$1: wrote $(xargs < "$root/written")"
    answers "$1" check yes
    echo "ok   $1"
}

both="disabled-extensions enabled-extensions"
expect "an empty list" "@as []" "@as []" "['$uuid']" "@as []" enabled-extensions
expect "the extensions of the user stay, in their order" "['b@x', 'a@y']" "['c@z']" \
    "['b@x', 'a@y', '$uuid']" "['c@z']" enabled-extensions
expect "already on: nothing is written" "['$uuid', 'a@y']" "@as []" "['$uuid', 'a@y']" "@as []" ""
expect "turned off before, alone" "['a@y']" "['$uuid']" "['a@y', '$uuid']" "@as []" "$both"
expect "turned off before, among others and twice" "@as []" "['$uuid', 'a@y', '$uuid', 'b@x']" \
    "['$uuid']" "['a@y', 'b@x']" "$both"
expect "on and off at once" "['$uuid']" "['$uuid']" "['$uuid']" "@as []" disabled-extensions
expect "a longer name is another extension" "['my-$uuid', '$uuid.old']" "['x$uuid']" \
    "['my-$uuid', '$uuid.old', '$uuid']" "['x$uuid']" enabled-extensions
# As GLib writes them.
strange="\"it's\", 'a\\\\\\\\', '\\\\\"], [', 'back\\\\\\\\slash', 'été', ''"
expect "quotes, commas and backslashes" "[$strange]" "[$strange, '$uuid']" \
    "[$strange, '$uuid']" "[$strange]" "$both"

refuse() {
    if turn_on "${@:2}"; then fail "$1: accepted"; fi
    echo "ok   $1"
}
for text in "" "['a@y'" "['a@y' 'b@x']" "[1, 2]" "nothing"; do
    settings "$text" "@as []"
    refuse "an unexpected list is an error: $text" "$uuid"
    settings "@as []" "$text"
    refuse "the same for the other list: $text" "$uuid"
    [[ ! -s $root/written ]] || fail "$text: written"
done
settings "@as []" "@as []"
for wrong in "" "a'b" "a b" "a@y', 'b@x"; do refuse "not an extension: $wrong" "$wrong"; done
refuse "no extension"
echo yes > "$root/locked"
refuse "a setting locked by an administrator" "$uuid"

settings "['a@y']" "@as []"
answers "not in the list" check no
settings "['$uuid']" "['$uuid']"
answers "also turned off" check no
settings "['$uuid']" "@as []"
answers "extensions allowed" check_extensions_off no
settings "['$uuid']" "@as []" true
answers "applied even if all are turned off" check yes
answers "all turned off" check_extensions_off yes
echo no > "$root/installed"
answers "without the package" check no
echo "ok   the checks of the catalogue"
