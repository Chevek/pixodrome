#!/usr/bin/bash
# Tests the checks of the catalogue that do more than ask for packages: neither
# too lax nor too strict, and the exit codes of one of its commands. Uses a fake
# root and fake tools.
set -eu
here="$(cd "$(dirname "$0")/.." && pwd)"
root="$(mktemp -d)"
trap 'rm -rf "$root"' EXIT
mkdir -p "$root"/{bin,etc/dnf}
fake() { printf '#!/usr/bin/bash\n%s\n' "$2" > "$root/bin/$1"; chmod +x "$root/bin/$1"; }

# A script of a modification.
field() {
    python3 -I -c '
import sys, tomllib
catalogue = tomllib.load(open(sys.argv[1], "rb"))
print(next(m[sys.argv[3]] for m in catalogue["modification"] if m["id"] == sys.argv[2]))
' "$here/modifications.toml" "$1" "$2"
}

# The check of a modification, which reads the fake /etc.
check() { field "$1" check | sed "s|/etc/|$root/etc/|g"; }

expect() {
    local script result=no
    script="$(check "$2")"
    if PATH="$root/bin:/usr/bin" bash -c "$script" >/dev/null 2>&1; then result=yes; fi
    if [[ $result == "$3" ]]; then echo "ok   $1"; else echo "FAIL $1: expected $3, got $result"; exit 1; fi
}

configuration() { printf '[main]\n%s\n' "$1" > "$root/etc/dnf/dnf.conf"; }

configuration 'max_parallel_downloads=20'
expect "parallel downloads of the catalogue" dnf-parallel-downloads yes
configuration 'max_parallel_downloads = 10'
expect "parallel downloads chosen by the user" dnf-parallel-downloads yes
configuration 'max_parallel_downloads=3'
expect "parallel downloads as slow as the default" dnf-parallel-downloads no
configuration ''
expect "parallel downloads not set" dnf-parallel-downloads no

configuration 'countme=true'
expect "usage count turned on" countme yes
configuration 'countme = 1'
expect "usage count turned on with a number" countme yes
configuration 'countme=false'
expect "usage count turned off" countme no

# The arguments that name a package, as rpm would answer.
# shellcheck disable=SC2016
packages() {
    fake rpm "installed=' $1 '"'
provides=" '"${2:-}"' "
missing=0
for argument in "$@"; do
    case $argument in
        --whatprovides) installed="$installed$provides" ;;
        -*|%*) ;;
        *) [[ $installed == *" $argument "* ]] || { echo "package $argument is not installed"; missing=$((missing + 1)); } ;;
    esac
done
exit $missing'
}

fake systemctl 'exit 0'
packages lact
expect "LACT from the COPR" lact yes
packages lact-libadwaita lact
expect "LACT from the former script" lact yes
packages other
expect "no LACT" lact no
packages lact
fake systemctl 'exit 1'
expect "LACT without its service" lact no

packages "ffmpeg ffmpeg-libs gstreamer1-plugin-libav gstreamer1-plugin-openh264"
expect "all the codecs" multimedia-codecs yes
packages "ffmpeg ffmpeg-libs"
expect "codecs without GStreamer" multimedia-codecs no

packages "rocm-opencl rocminfo rocm-clinfo rocm-hip rocm-runtime rocm-smi rocm-hip-devel"
fake id 'echo someone wheel video render'
expect "ROCm for a member of both groups" rocm yes
fake id 'echo someone wheel video'
expect "ROCm without access to the graphics card" rocm no

packages "gnome-shell-extension-gsconnect nautilus-gsconnect webextension-gsconnect gnome-shell-extension-appindicator gnome-shell-extension-caffeine"
fake gnome-extensions 'printf "%s\n" gsconnect@andyholmes.github.io appindicatorsupport@rgcjonas.gmail.com caffeine@patapon.info'
for extension in gsconnect appindicator caffeine; do expect "$extension enabled" "$extension" yes; done
fake gnome-extensions 'echo other@example.org'
for extension in gsconnect appindicator caffeine; do expect "$extension installed but not enabled" "$extension" no; done

fake rpm 'case "$*" in *--qf*) echo Terra; echo Terra ;; esac'
expect "Mesa from Terra" amd-codecs yes
fake rpm 'case "$*" in *--qf*) echo Terra; echo "RPM Fusion" ;; esac'
expect "Vulkan driver from elsewhere" amd-codecs no

# dnf returns 100 when updates are available, which is no failure, and 1 on an error.
# Only the fake dnf can be found: nothing real can run.
update="$(field system-up-to-date commands)"
for code in 0 100 1; do
    fake dnf "exit $code"
    result=yes
    PATH="$root/bin" /usr/bin/bash -e -c "$update" >/dev/null 2>&1 || result=no
    expected=$([[ $code == 1 ]] && echo no || echo yes)
    if [[ $result == "$expected" ]]; then echo "ok   dnf check-upgrade returns $code"; else echo "FAIL dnf check-upgrade returns $code: expected $expected, got $result"; exit 1; fi
done
