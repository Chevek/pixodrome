#!/usr/bin/bash
# Tests the checks of the catalogue that do more than ask for packages: neither
# too lax nor too strict, and the exit codes of one of its commands. Uses a fake
# root and fake tools.
set -eu
here="$(cd "$(dirname "$0")/.." && pwd)"
root="$(mktemp -d)"
trap 'rm -rf "$root"' EXIT
mkdir -p "$root"/{bin,etc/dnf,etc/yum.repos.d}
fake() { printf '#!/usr/bin/bash\n%s\n' "$2" > "$root/bin/$1"; chmod +x "$root/bin/$1"; }

# A script of a modification or of a leftover.
field() {
    python3 -I -c '
import sys, tomllib
catalogue = tomllib.load(open(sys.argv[1], "rb"))
entries = catalogue["modification"] + catalogue["leftover"]
print(next(e[sys.argv[3]] for e in entries if e["id"] == sys.argv[2]))
' "$here/modifications.toml" "$1" "$2"
}

# The check of a modification or of a leftover, which reads the fake /etc.
check() { field "$1" check | sed "s|/etc/|$root/etc/|g"; }

expect() {
    local script result=no
    script="$(check "$2")"
    if PATH="$root/bin:/usr/bin" bash -c "$script" >/dev/null 2>&1; then result=yes; fi
    if [[ $result == "$3" ]]; then echo "ok   $1"; else echo "FAIL $1: expected $3, got $result"; exit 1; fi
}

# The check says that it cannot answer. The third argument replaces the real tools.
unanswered() {
    local code=0
    PATH="$root/bin:${3:-/usr/bin}" /usr/bin/bash -c "$(check "$2")" >/dev/null 2>&1 || code=$?
    if [[ $code == 126 ]]; then echo "ok   $1"; else echo "FAIL $1: expected 126, got $code"; exit 1; fi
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

# These installed packages, and what they provide. As the real one, rpm -q counts the
# missing packages, and rpm -qa only names the installed ones and always succeeds.
# rpm itself is always there.
# shellcheck disable=SC2016
packages() {
    fake rpm "installed=' rpm $1 '"'
provides=" '"${2:-}"' "
missing=0 format="%{name}-1.0\n" all=
while [[ $# -gt 0 ]]; do
    case $1 in
        -qa) all=1 ;;
        --qf) format="$2"; shift ;;
        --whatprovides) installed="$installed$provides" ;;
        -*|%*) ;;
        *)
            if [[ $installed == *" $1 "* ]]; then
                format_of="${format//"%{name}"/$1}"
                [[ -z $all ]] || printf "${format_of//"%{release}"/$RELEASE}"
            elif [[ -z $all ]]; then
                echo "package $1 is not installed"; missing=$((missing + 1))
            fi ;;
    esac
    shift
done
exit $missing'
}

fake systemctl 'exit 0'
packages lact
expect "LACT from the COPR" lact yes
packages lact-libadwaita lact
expect "LACT from an older package that provides it" lact no
expect "this older package" lact-libadwaita yes
packages other
expect "no LACT" lact no
packages lact
expect "LACT from the COPR is no leftover" lact-libadwaita no
fake systemctl 'exit 1'
expect "LACT without its service" lact no

packages "ffmpeg ffmpeg-libs"
expect "codecs without GStreamer" multimedia-codecs no

# The packages of RPM Fusion free, and the filter that would block their updates.
# The leftover, the check and the commands of the codecs must agree.
free=e06f8ecdd651ff2e nonfree=6a2af96194843c65
codecs="ffmpeg ffmpeg-libs gstreamer1-plugin-libav gstreamer1-plugin-openh264"
override="$root/etc/dnf/repos.override.d/99-config_manager.repo"
mkdir -p "${override%/*}"
# Each argument: VENDOR|NAME|KEY. The codecs are always there.
sources() {
    printf '%s\n' "Fedora Project|bash|RSA/SHA256, Fri Jul 17 00:05:36 2026, Key ID 655a4b02f577861e" > "$root/sources"
    local line
    for line in "$@"; do echo "${line%|*}|RSA/SHA256, Thu Sep 17 16:44:47 2026, Key ID ${line##*|}" >> "$root/sources"; done
    packages "$codecs"
    # shellcheck disable=SC2016
    sed -i "2i case \"\$*\" in '-E %fedora') echo 45; exit ;; -qa*) cat '$root/sources'; exit ;; esac" "$root/bin/rpm"
}
# Only writes what config-manager would, one option by line.
# shellcheck disable=SC2016
fake dnf '[[ $1 == config-manager ]] || exit 0
for option in "${@:3}"; do
    repo="${option%%.*}"
    touch "'"$override"'"
    sed -i "/^\[$repo\]$/,+1d" "'"$override"'"
    [[ $2 == unsetopt ]] || printf "[%s]\n%s\n" "$repo" "${option#*.}" >> "'"$override"'"
done'
# Only these real tools can be found: nothing can change this machine.
mkdir "$root/tools"
for tool in awk cat grep sed touch; do ln -s "/usr/bin/$tool" "$root/tools/$tool"; done
run_codecs() {
    PATH="$root/bin:$root/tools" /usr/bin/bash -e -c \
        "$(field multimedia-codecs commands | sed "s|/etc/|$root/etc/|g")" > /dev/null 2>&1
}
filtered() { grep -c '^includepkgs=rpmfusion-free-release,ffmpeg,' "$override" 2> /dev/null || true; }
# After the commands, once then twice: filtered or whole, as the plan says.
expect_repository() {
    local situation="$1" whole="$2" repositories=2 turn
    [[ $whole == no ]] || repositories=0
    expect "$situation: reported" rpmfusion-free-packages "$whole"
    for turn in first second; do
        run_codecs || { echo "FAIL $situation: the commands failed"; exit 1; }
        [[ $(filtered) == "$repositories" ]] || { echo "FAIL $situation, $turn run: $(filtered) filtered repositories, expected $repositories"; exit 1; }
        echo "ok   $situation, $turn run: $repositories filtered repositories"
        expect "$situation, $turn run: codecs done" multimedia-codecs yes
    done
}
query() { field "$1" "$2" | grep -A3 '^filter='; }
for place in "multimedia-codecs commands" "rpmfusion-free-packages check"; do
    # shellcheck disable=SC2086
    if [[ $(query $place) == "$(query multimedia-codecs check)" ]]; then echo "ok   same question in $place"; else echo "FAIL the question differs in $place"; exit 1; fi
done
listed=()
for name in rpmfusion-free-release ffmpeg ffmpeg-libs libavdevice x264-libs x265-libs vvenc-libs; do listed+=("RPM Fusion|$name|$free"); done
sources
expect_repository "nothing from RPM Fusion" no
sources "${listed[@]}"
expect_repository "only what the filter lets through" no
sources "${listed[@]}" "RPM Fusion|rpmfusion-nonfree-release|$nonfree" "RPM Fusion|steam|$nonfree"
expect_repository "other packages from nonfree only" no
# The repository is filtered from here on: a package came in between.
sources "${listed[@]}" "RPM Fusion|vlc-plugins-freeworld|$free"
expect "filter that blocks updates" multimedia-codecs no
expect_repository "another package from free" yes
sources "RPM Fusion|mesa-va-drivers-freeworld|$free"
expect_repository "Mesa freeworld, to be replaced" yes
# Part of the name of a listed package, then a key that is not known yet.
sources "RPM Fusion|x264|$free"
expect_repository "name close to a listed one" yes
sources "RPM Fusion|vlc-plugins-freeworld|0123456789abcdef"
expect_repository "unknown key of RPM Fusion" yes
# Once this package is gone, a whole repository is no reason to start again.
sources "${listed[@]}"
expect "whole repository that could be filtered" multimedia-codecs yes
# The choice of the user, which lets this package through.
printf '[rpmfusion-free]\nincludepkgs=ffmpeg*,vlc*\n' > "$override"
sources "RPM Fusion|vlc-plugins-freeworld|$free"
expect_repository "filter written by the user" yes
if grep -qx 'includepkgs=ffmpeg\*,vlc\*' "$override"; then echo "ok   filter written by the user, kept"; else echo "FAIL filter written by the user, lost"; exit 1; fi
# rpm -qa says nothing and succeeds without its database.
: > "$root/sources"
rm "$override"
for script in rpmfusion-free-packages multimedia-codecs; do
    unanswered "$script without a package database" "$script"
done
if run_codecs || [[ -e $override ]]; then echo "FAIL codecs applied without a package database"; exit 1; else echo "ok   nothing is filtered without a package database"; fi

packages "rocm-opencl rocminfo rocm-clinfo rocm-hip rocm-runtime rocm-smi rocm-hip-devel"
fake id 'echo someone wheel video render'
expect "ROCm for a member of both groups" rocm yes
fake id 'echo someone wheel video'
expect "ROCm without access to the graphics card" rocm no

packages "gnome-shell-extension-gsconnect nautilus-gsconnect webextension-gsconnect gnome-shell-extension-appindicator gnome-shell-extension-caffeine"
# These lists of extensions turned on and turned off, instead of the settings of this user.
extensions() {
    fake gsettings "case \$3 in enabled-extensions) echo \"$1\" ;; disabled-extensions) echo \"$2\" ;; *) exit 1 ;; esac"
}
all="['gsconnect@andyholmes.github.io', 'appindicatorsupport@rgcjonas.gmail.com', 'caffeine@patapon.info']"
extensions "$all" "['other@example.org']"
for extension in gsconnect appindicator caffeine; do expect "$extension enabled" "$extension" yes; done
extensions "['other@example.org']" "@as []"
for extension in gsconnect appindicator caffeine; do expect "$extension installed but not enabled" "$extension" no; done
extensions "$all" "$all"
for extension in gsconnect appindicator caffeine; do expect "$extension also turned off" "$extension" no; done

fake rpm 'case "$*" in *--qf*) echo Terra; echo Terra ;; esac'
expect "Mesa from Terra" amd-codecs yes
fake rpm 'case "$*" in *--qf*) echo Terra; echo "RPM Fusion" ;; esac'
expect "Vulkan driver from elsewhere" amd-codecs no

# The leftovers.
packages other
for leftover in unace lha davinci-helper; do expect "no $leftover" "$leftover" no; done
packages "unace lha davinci-helper"
for leftover in unace lha davinci-helper; do expect "$leftover installed" "$leftover" yes; done
packages other
copr="$root/etc/yum.repos.d/_copr:copr.fedorainfracloud.org:herzen:davinci-helper.repo"
touch "$copr"
expect "the COPR of DaVinci Helper alone" davinci-helper yes
rm "$copr"

for firmware in b43-firmware broadcom-bt-firmware dvb-firmware-nonfree nouveau-firmware p54pci-firmware; do
    packages "$firmware"
    expect "$firmware alone" extra-firmware yes
done
for driver in mesa-va-drivers-freeworld mesa-vulkan-drivers-freeworld; do
    packages "$driver"
    expect "$driver alone" mesa-freeworld yes
done
packages "mesa-va-drivers mesa-vulkan-drivers"
expect "no Mesa freeworld" mesa-freeworld no
packages "dvb-firmware linux-firmware"
expect "firmware of Fedora only" extra-firmware no

# The headers of another version of Fedora: the installed release, then the
# version of this machine.
headers=kernel-cachyos-headers
releases() {
    packages "$headers"
    sed -i "2i RELEASE='$1'; [[ \$1 != -E ]] || { echo '$2'; exit; }" "$root/bin/rpm"
}
releases cb1.0.fc41 45
expect "headers for Fedora 41 on Fedora 45" $headers yes
releases cb1.0.fc44 45
expect "headers for Fedora 44 on Fedora 45" $headers yes
releases cb1.0.fc44 44
expect "headers for this version of Fedora" $headers no
releases cb1.0.fc45 44
expect "headers for a newer version of Fedora" $headers no
packages other
expect "no CachyOS headers" $headers no
releases cachyos1 45
unanswered "headers that do not name a version of Fedora" $headers
releases cb1.0.fc41 %fedora
unanswered "unknown version of Fedora" $headers

for driver in intel-media-driver libva-intel-driver; do
    packages "$driver"
    expect "$driver installed" "$driver" yes
    packages libva-intel-media-driver
    expect "only the Intel driver of Fedora, not $driver" "$driver" no
done

# The driver of RPM Fusion, never the ones of Terra and Universal Blue, whose
# packages partly have the same names.
nvidia="nvidia-rpmfusion"
for series in "" -580xx -470xx -390xx; do
    packages "akmod-nvidia$series xorg-x11-drv-nvidia$series xorg-x11-drv-nvidia$series-libs"
    expect "NVIDIA driver$series of RPM Fusion" $nvidia yes
done
for series in "" -580xx; do
    packages "akmod-nvidia$series nvidia-driver$series nvidia-driver$series-cuda xorg-x11-nvidia$series"
    expect "NVIDIA driver$series of Terra" $nvidia no
done
packages "kmod-nvidia nvidia-driver nvidia-driver-cuda nvidia-kmod-common xorg-x11-nvidia"
expect "NVIDIA driver signed by Universal Blue" $nvidia no

# Without an answer of rpm, a leftover is not absent. No real rpm among the tools.
by_package=(lact-libadwaita mesa-freeworld kernel-cachyos-headers intel-media-driver libva-intel-driver
    nvidia-rpmfusion rpmfusion-free-packages davinci-helper unace lha extra-firmware)
for leftover in "${by_package[@]}"; do
    fake rpm 'exit 1'
    unanswered "$leftover when rpm fails" "$leftover" "$root/tools"
    # shellcheck disable=SC2016
    fake rpm '[[ $1 == -qa ]]'
    unanswered "$leftover without a package database" "$leftover" "$root/tools"
    rm "$root/bin/rpm"
    unanswered "$leftover without rpm" "$leftover" "$root/tools"
done
touch "$copr"
expect "the COPR of DaVinci Helper, whatever rpm answers" davinci-helper yes
rm "$copr"

flatpaks() { fake flatpak "[[ \$1 == list ]] || exit 1; printf '%s\n' $1"; }
flatpaks "com.example.App org.gustavoperedo.FontDownloader"
expect "Font Downloader installed" font-downloader yes
flatpaks "com.example.App org.gustavoperedo.FontDownloader.Other"
expect "no Font Downloader" font-downloader no
flatpaks ""
expect "no Flatpak application" font-downloader no
fake flatpak 'exit 1'
unanswered "Font Downloader when flatpak fails" font-downloader

extensions=system-wide-extensions
expect "no dconf directory" $extensions no
mkdir -p "$root"/etc/dconf/db/{local,site,distro}.d/locks
expect "dconf without any setting" $extensions no
setting="$root/etc/dconf/db/local.d/00-extensions"
printf '[org/gnome/shell]\nenabled-extensions=["a@example.org"]\n' > "$setting"
expect "extensions enabled for every user" $extensions yes
printf '[org/gnome/shell]\nfavorite-apps=["a"]\n\n[org/cinnamon]\nenabled-extensions=["a"]\n' > "$setting"
expect "other dconf settings" $extensions no
printf '[org/gnome/shell]\n# enabled-extensions=["a"]\n' > "$setting"
expect "extensions in a comment" $extensions no
# Root reads everything.
if [[ $EUID -ne 0 ]]; then
    chmod 000 "$setting"
    unanswered "unreadable dconf setting" $extensions
    chmod 000 "${setting%/*}"
    unanswered "unreadable dconf directory" $extensions
    chmod 755 "${setting%/*}"
fi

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

# A key is only requested if it is not enrolled yet: the driver of RPM Fusion may
# have enrolled the one of akmods. The menu of the next start then waits without a
# countdown, but only for a request, which stays if this fails. The answers are
# those of mokutil 0.7.2. No real tool can run.
mkdir -p "$root/etc/pki/akmods/certs" "$root/share/keys"
akmods="$root/etc/pki/akmods/certs/public_key.der"
ublue="$root/share/keys/ublue-secure-boot.der"
touch "$akmods" "$ublue"
fake dnf 'exit 0'
fake pixodrome-nvidia-signed 'exit 0'
ln -s /usr/bin/grep "$root/bin/grep"
# shellcheck disable=SC2016
fake mokutil 'requests="'"$root"'/requests" enrolled="'"$root"'/enrolled" broken="$(< "'"$root"'/broken")"
[[ $1 == --test-key || $broken != *"$1"* ]] || exit 255
case $1 in
    --test-key)
        if grep -qxF "$2" "$enrolled"; then echo "$2 is already enrolled"; exit 1
        elif grep -qxF -- "--import $2" "$requests"; then echo "$2 is already in the enrollment request"; exit 1
        else echo "$2 is not enrolled"; fi ;;
    --delete) if grep -qxF "$2" "$enrolled"; then echo "$*" >> "$requests"; else echo "SKIP: $2 is not in MokList"; fi ;;
    *) echo "$*" >> "$requests" ;;
esac'
# The commands of a modification, with these enrolled keys: what they request, or
# "failed" and what they requested before.
expect_requests() {
    local result="" script
    script="$(field "$2" commands | sed "s|/etc/|$root/etc/|g; s|/usr/libexec/pixodrome/||; s|/usr/share/pixodrome/|$root/share/|g")"
    printf '%s\n' "${@:4}" > "$root/enrolled"
    : > "$root/requests"
    PATH="$root/bin" /usr/bin/bash -e -c "$script" > "$root/requests.log" 2>&1 || result="failed "
    result+="$(sed "s|$root.*/||" "$root/requests" | xargs)"
    if [[ $result != "$3" ]]; then echo "FAIL $2, $1: expected $3, got $result"; cat "$root/requests.log"; exit 1; fi
    echo "ok   $2, $1: ${result:-nothing requested}"
}
for id in secure-boot-mok universal-blue-key nvidia-signed nvidia-signed-580xx; do
    key="$ublue"
    [[ $id != secure-boot-mok ]] || key="$akmods"
    import="--import ${key##*/}"
    echo none > "$root/broken"
    expect_requests "key already enrolled" $id "" "$key"
    expect_requests "key not enrolled" $id "$import --timeout -1" /another/key
    echo --timeout > "$root/broken"
    expect_requests "countdown that stays" $id "$import" /another/key
    echo --import > "$root/broken"
    expect_requests "no password" $id "failed " /another/key
done

# An unknown key that cannot be removed: no useless request for the new one.
echo none > "$root/broken"
# shellcheck disable=SC2016
fake pixodrome-nvidia-signed '[[ $1 != check-mok ]]'
expect_requests "unknown key that has to stay" universal-blue-key "failed " /another/key
fake pixodrome-nvidia-signed 'exit 0'

# The check of this key: only the text of mokutil counts.
file=/usr/share/pixodrome/keys/ublue-secure-boot.der
answers() { fake mokutil "$2"; PATH="$root/bin:/usr/bin" expect "$1" universal-blue-key "$3"; }
real_mokutil="$(< "$root/bin/mokutil")"
answers "key enrolled" "echo '$file is already enrolled'; exit 1" yes
answers "key in the firmware" "echo '$file is already in db'; exit 1" yes
answers "key requested" "echo '$file is already in the enrollment request'; exit 1" yes
answers "key not enrolled" "echo '$file is not enrolled'" no
for answer in "echo '$file is already in MokListX'; exit 1" "echo 'EFI variables are not supported on this system' >&2; exit 1" 'exit 0'; do
    fake mokutil "$answer"
    unanswered "key: $answer" universal-blue-key
done
printf '%s\n' "$real_mokutil" > "$root/bin/mokutil"

# What only waits for the restart: the text of mokutil 0.7.2 again. The fingerprint
# is the one of a real certificate, which mokutil writes in lowercase.
pending() {
    local script code=0
    script="$(field "$2" check_pending | sed "s|/etc/|$root/etc/|g; s|/usr/share/pixodrome/|$root/share/|g")"
    PATH="$root/bin:/usr/bin" /usr/bin/bash -c "$script" > /dev/null 2>&1 || code=$?
    if [[ $code == "$3" ]]; then echo "ok   $2, $1"; else echo "FAIL $2, $1: expected $3, got $code"; exit 1; fi
}
# shellcheck disable=SC2016
for id in secure-boot-mok universal-blue-key; do
    fake mokutil 'echo "$2 is already in the enrollment request"; exit 1'
    pending "request recorded" $id 0
    fake mokutil 'echo "$2 is already enrolled"; exit 1'
    pending "enrolled, nothing requested" $id 1
    fake mokutil 'echo "$2 is not enrolled"'
    pending "request not recorded" $id 1
done
openssl req -x509 -newkey rsa:2048 -nodes -subj /CN=test -days 1 -keyout /dev/null -outform DER -out "$akmods" 2> /dev/null
fingerprint="$(openssl x509 -inform DER -in "$akmods" -noout -fingerprint -sha1 | sed 's/.*=//; s/.*/\L&/')"
# The answer about the new key, then the deletions requested.
removal_pending() {
    fake mokutil "case \$1 in --test-key) echo \"\$2 $2\" ;; --list-delete) printf '%s\n' '[key 1]' 'SHA1 Fingerprint: $3' ;; esac"
    pending "$1" akmods-key-removal "$4"
}
removal_pending "both requests recorded" "is already in the enrollment request" "$fingerprint" 0
removal_pending "new key enrolled, deletion recorded" "is already enrolled" "$fingerprint" 0
removal_pending "new key missing" "is not enrolled" "$fingerprint" 1
removal_pending "another deletion" "is already enrolled" "2b:b0:10:e2" 1
: > "$akmods"
removal_pending "unreadable key" "is already enrolled" "$fingerprint" 126
printf '%s\n' "$real_mokutil" > "$root/bin/mokutil"

# The repository of Terra is only closed in advance if its driver is not there, and
# always once the signed one is. An interruption during the download leaves it so.
# shellcheck disable=SC2016
fake dnf '[[ $1 != config-manager ]] || echo "$3" >> "'"$root"'/repository"'
for id in nvidia-signed nvidia-signed-580xx; do
    script="$(field $id commands | sed 's|/usr/libexec/pixodrome/||; /mokutil --test-key/d')"
    for driver in "" -580xx none; do
        # As rpm -q, which counts the missing packages.
        fake rpm "[[ \"\$*\" == '-q akmod-nvidia$driver nvidia-driver$driver' ]]"
        for code in 1 0; do
            fake pixodrome-nvidia-signed "exit $code"
            : > "$root/repository"
            PATH="$root/bin" /usr/bin/bash -e -c "$script" > /dev/null 2>&1 || [[ $code == 1 ]]
            closed="$(grep -c 'includepkgs=nvidia-driver-selinux$' "$root/repository" || true)"
            expected=$((1 - code)); [[ $driver != none ]] || expected=$((expected + 1))
            [[ $closed == "$expected" ]] || { echo "FAIL $id, driver $driver, script $code: closed $closed times"; exit 1; }
            echo "ok   $id: the repository, with the driver of Terra ${driver:-current} and an installation that returns $code"
        done
    done
done
rm "$root/bin/rpm"
fake dnf 'exit 0'
fake pixodrome-nvidia-signed 'exit 0'

# The removal of the key of akmods, and of no other one. --delete succeeds without
# a request for a key that is not enrolled.
removal="akmods-key-removal"
new="--import ublue-secure-boot.der --timeout -1" old="--delete public_key.der --timeout -1"
echo none > "$root/broken"
for code in 0 10 11 12; do
    fake pixodrome-nvidia-signed "exit $code"
    expect_requests "signed driver whose check returns $code" $removal "$new $old" "$akmods"
done
expect_requests "key of Universal Blue already enrolled" $removal "$old" "$akmods" "$ublue"
expect_requests "another unknown key" $removal "failed " /another/key
grep -q "is not enrolled: the unknown key is another one" "$root/requests.log"
echo --timeout > "$root/broken"
expect_requests "countdown that stays" $removal "--import ublue-secure-boot.der --delete public_key.der" "$akmods"
echo --import > "$root/broken"
expect_requests "no password for the new key" $removal "failed " "$akmods"
echo --delete > "$root/broken"
expect_requests "no password for the deletion" $removal "failed $new" "$akmods"
echo none > "$root/broken"
for code in 1 126 127; do
    fake pixodrome-nvidia-signed "exit $code"
    expect_requests "check of the signed driver returns $code" $removal "failed " "$akmods"
done
fake pixodrome-nvidia-signed 'exit 0'
rm "$akmods"
expect_requests "no key of akmods" $removal "failed " /another/key
grep -q "was not found on this machine" "$root/requests.log"
