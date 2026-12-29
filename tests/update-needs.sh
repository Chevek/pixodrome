#!/usr/bin/bash
# Tests what the updates of the system take, with a false dnf and a false root directory, and
# the reading of what dnf shows, that pixodrome-module-build shares.
set -euo pipefail
here="$(cd "$(dirname "$0")/.." && pwd)"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
export PIXODROME_ROOT="$work/root" WORK="$work"
boot="$PIXODROME_ROOT/boot" modules="$PIXODROME_ROOT/lib/modules"
mkdir -p "$work/bin" "$work/scripts" "$boot" "$modules/"{1-old,2-now}.x86_64
cp "$here"/system/pixodrome-{update-needs,dnf-plan} "$work/scripts/"

# As dnf 5.4 shows it: two spaces before each line.
cat > "$work/plan" <<'END'
Package              Arch   Version            Repository      Size
Upgrading:
 app                 x86_64 1:2-1.fc45         updates     10.0 MiB
   replacing app     x86_64 1:1-1.fc45         updates      2.0 KiB
   replacing old-app x86_64 1-1.fc45           fedora     100.0   B
Installing:
 kernel-core         x86_64 3-new              updates      5.0 MiB
Installing dependencies:
 lib                 noarch 1-1.fc45           fedora       1.0 MiB
Installing weak dependencies:
 weak                x86_64 1-1.fc45           fedora       1.0 MiB
Removing:
 kernel-core         x86_64 1-old              updates      5.0 MiB
Removing unused dependencies:
 gone                x86_64 1-1.fc45           fedora       1.0 MiB
Skipping packages with conflicts:
 skipped             x86_64 1-1.fc45           fedora       1.0 MiB

Transaction Summary:
 Installing:         3 packages
END
expected="in app 1:2-1.fc45.x86_64
in kernel-core 3-new.x86_64
in lib 1-1.fc45.noarch
in weak 1-1.fc45.x86_64
out kernel-core 1-old.x86_64
out gone 1-1.fc45.x86_64
replaced 2148"
got="$("$work/scripts/pixodrome-dnf-plan" < "$work/plan")"
[[ $got == "$expected" ]] || { echo "FAIL the plan: $got"; exit 1; }
echo "ok   reads what comes, what leaves and what is replaced"
[[ $("$work/scripts/pixodrome-dnf-plan" < /dev/null) == "replaced 0" ]] || { echo "FAIL an empty plan"; exit 1; }
echo "ok   reads an empty plan"

cat > "$work/bin/dnf" <<'END'
#!/usr/bin/bash
case " $* " in
    *" upgrade "*) cat "$WORK/plan"; cat "$WORK/end" >&2; exit 1 ;;
    *" repoquery "*) shift 6; 
        # The epoch, which nobody has to give.
        while read -r nevra sizes; do
            for package; do [[ ${nevra/1:/} != "$package" ]] || echo "$nevra $sizes"; done
        done < "$WORK/sizes" ;;
esac
END
# shellcheck disable=SC2016
printf '%s\n' '#!/usr/bin/bash' 'echo Avail' 'echo "5000 /dev/${*: -1} ${*: -1}"' > "$work/bin/df"
chmod +x "$work/bin/"*
export PATH="$work/bin:$PATH"
echo "Operation aborted by the user." > "$work/end"
printf '%s\n' "app-1:2-1.fc45.x86_64 100 1000" "kernel-core-3-new.x86_64 200 2000" \
    "lib-1-1.fc45.noarch 10 20" "lib-1-1.fc45.noarch 10 20" "weak-1-1.fc45.x86_64 1 2" > "$work/sizes"
head -c 1000 /dev/zero > "$boot/vmlinuz-1-old.x86_64"
head -c 3000 /dev/zero > "$boot/vmlinuz-2-now.x86_64"; head -c 1000 /dev/zero > "$boot/initramfs-2-now.x86_64.img"

expect() {
    local what="$1" code=0 output
    output="$("$work/scripts/pixodrome-update-needs" | xargs)" || code=$?
    [[ $code == "$2" && $output == "$3" ]] || { echo "FAIL $what: code $code, $output"; exit 1; }
    echo "ok   $what"
}
# 4400 for the new kernel, as the largest one and a tenth, less the one that leaves.
expect "the sizes of the repositories" 0 \
    "download 311 place 311 5000 /dev//var/lib /var/lib place 874 5000 /dev//usr /usr place 3400 5000 /dev//boot /boot"
cat > "$work/scripts/pixodrome-module-build" <<'END'
#!/usr/bin/bash
[[ $1 == space ]] || exit 2
grep -qx "in kernel-core 3-new.x86_64" || exit 2
printf '%s\n' "room 9000 /tmp" "room 7 /usr" "again kernel-core-3-new.x86_64" "headers headers-3-new.x86_64"
END
chmod +x "$work/scripts/pixodrome-module-build"
echo "headers-3-new.x86_64 1000 10000" >> "$work/sizes"
expect "with the module of the NVIDIA driver, its headers and what is downloaded twice" 0 \
    "download 1511 place 1511 5000 /dev//var/lib /var/lib place 10881 5000 /dev//usr /usr place 9000 5000 /dev//tmp /tmp place 3400 5000 /dev//boot /boot"
sed -i 's# /tmp"# /var/tmp"#' "$work/scripts/pixodrome-module-build"
expect "the same, built on the disk" 0 \
    "download 1511 place 1511 5000 /dev//var/lib /var/lib place 10881 5000 /dev//usr /usr place 9000 5000 /dev//var/tmp /var/tmp place 3400 5000 /dev//boot /boot"
sed -i '/^lib/d' "$work/sizes"
expect "unknown if the size of one package is" 1 ""
echo "No network." > "$work/end"
expect "unknown if DNF fails" 1 ""
