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

# The check of a modification or of a leftover, which reads the fake root.
check() { field "$1" check | sed -E "s#/(etc|boot|var/lib|usr/libexec)/#$root/\1/#g"; }

expect() {
    local script result=no
    script="$(check "$2")"
    if PATH="$root/bin:/usr/bin" bash -c "$script" >/dev/null 2>&1; then result=yes; fi
    if [[ $result == "$3" ]]; then echo "ok   $1"; else echo "FAIL $1: expected $3, got $result"; exit 1; fi
}

# The check says that it cannot answer. The third argument replaces the real tools.
unanswered() { expect_code 126 "$@"; }
# What the check finds is there, but its commands would bring a newer one.
outdated() { expect_code 10 "$@"; }
expect_code() {
    local expected="$1" code=0
    shift
    PATH="$root/bin:${3:-/usr/bin}" /usr/bin/bash -c "$(check "$2")" >/dev/null 2>&1 || code=$?
    if [[ $code == "$expected" ]]; then echo "ok   $1"; else echo "FAIL $1: expected $expected, got $code"; exit 1; fi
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

# Flathub, and the two repositories of RPM Fusion that would duplicate Terra. These
# lists: the enabled remotes of Flatpak, then the enabled and the disabled
# repositories of DNF. As the real one, setopt refuses a repository that is absent.
# shellcheck disable=SC2016,SC2086
third_party() {
    printf '%s\n' $1 > "$root/remotes"; printf '%s\n' $2 > "$root/enabled"; printf '%s\n' $3 > "$root/disabled"
    : > "$root/changes"
    fake flatpak 'case $1 in
    remotes) cat "'"$root"'/remotes" ;;
    remote-add) echo "flatpak $*" >> "'"$root"'/changes" ;;
    remote-modify) echo flathub >> "'"$root"'/remotes" ;;
esac'
    fake dnf 'cd "'"$root"'"
if [[ "$*" == *"repo list --enabled"* ]]; then
    echo "repo id                         repo name"
    while read -r repo; do printf "%-31s Name of %s\n" "$repo" "$repo"; done < enabled
    exit
fi
[[ "$1 $2" == "config-manager setopt" ]] || exit 2
for option in "${@:3}"; do
    repo="${option%.enabled=0}"
    grep -qx "$repo" enabled disabled || exit 1
    echo "$option" >> changes; sed -i "/^$repo$/d" enabled
done'
}
expect_flathub() {
    local situation="$1" before="$2" changes="$3"
    expect "$situation" third-party-repositories "$before"
    PATH="$root/bin:/usr/bin" /usr/bin/bash -e -c "$(field third-party-repositories commands)" > /dev/null 2>&1 ||
        { echo "FAIL $situation: the commands failed"; exit 1; }
    [[ $(xargs < "$root/changes") == "$changes" ]] || { echo "FAIL $situation: changed $(xargs < "$root/changes")"; exit 1; }
    echo "ok   $situation: changes ${changes:-nothing}"
    expect "$situation, then the commands" third-party-repositories yes
}
nvidia_repo=rpmfusion-nonfree-nvidia-driver steam_repo=rpmfusion-nonfree-steam
add="flatpak remote-add --system --if-not-exists flathub https://dl.flathub.org/repo/flathub.flatpakrepo"
third_party "fedora" "fedora updates" "google-chrome $nvidia_repo $steam_repo"
expect_flathub "no Flathub" no "$add"
third_party "fedora flathub" "fedora google-chrome $nvidia_repo $steam_repo" ""
expect_flathub "Flathub with both repositories of RPM Fusion" no "$nvidia_repo.enabled=0 $steam_repo.enabled=0"
third_party "flathub" "fedora $steam_repo" "$nvidia_repo"
expect_flathub "Flathub with the repository of Steam" no "$steam_repo.enabled=0"
third_party "flathub" "fedora $nvidia_repo" ""
expect_flathub "Flathub with the repository of NVIDIA alone" no "$nvidia_repo.enabled=0"
third_party "flathub" "fedora google-chrome rpmfusion-nonfree rpmfusion-nonfree-updates" ""
expect_flathub "Flathub with other repositories" yes ""
fake dnf 'exit 1'
unanswered "Flathub when dnf fails" third-party-repositories

fake fc-match 'echo Selawik'
expect "Selawik in place of Segoe UI" selawik-fonts yes
fake fc-match 'echo "Segoe UI"'
expect "the real Segoe UI" selawik-fonts yes
fake fc-match 'echo "Noto Sans"'
expect "nothing in place of Segoe UI" selawik-fonts no
fake fc-match 'echo "Noto Sans"'
expect "another font in place of Aptos" aptos-fonts no
fake fc-match 'echo Aptos'
expect "Aptos, wherever it comes from" aptos-fonts yes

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

# The signature of the CachyOS kernels: "signed by KEY" in place of a real one.
signing=kernel-cachyos-signing
hooks="$root/etc/kernel/install.d" public="$root/var/lib/pixodrome"
certificate="$public/personal-key.pem"
lto="$root/boot/vmlinuz-7.4.0-1.cachyos1.lto.fc45.x86_64" lts="$root/boot/vmlinuz-6.18.9-1.cachylts1.fc45.x86_64"
mkdir -p "$hooks" "$public" "$root/boot" "$root/usr/libexec/pixodrome"
cp "$here/system/96-pixodrome-sign.install" "$root/usr/libexec/pixodrome/"
# The same for the local key, that shim trusts if this list has it.
enrolled="$root/enrolled"
: > "$enrolled"
cat > "$root/usr/libexec/pixodrome/pixodrome-signatures" <<EOF
#!/usr/bin/bash
case \$1 in
enrolled) grep -qxFf "\$2" "$enrolled" ;;
signed) test -r "\$2" || exit 126; grep -qx "signed by \$(cat "\$3")" "\$2" ;;
esac
EOF
chmod 755 "$root/usr/libexec/pixodrome/pixodrome-signatures"
# shellcheck disable=SC2016
fake sbverify '[[ $1 == --cert && -r $2 && -r $3 ]] && grep -qx "signed by $(cat "$2")" "$3"'
echo personal > "$certificate"
echo "signed by Fedora" > "$root/boot/vmlinuz-7.3.10-300.fc45.x86_64"
echo "signed by personal" | tee "$lto" > "$lts"
expect "signed kernels, but nothing to sign the next ones" $signing no
install -m 755 /dev/null "$hooks/96-pixodrome-sign.install"
outdated "the next ones would be signed by the script of another version" $signing
echo unsigned > "$lts"
expect "this script has left a kernel unsigned" $signing no
echo "signed by personal" > "$lts"
install -m 755 "$here/system/96-pixodrome-sign.install" "$hooks/"
outdated "without what tells the next one which key to use" $signing
install -m 755 "$root/usr/libexec/pixodrome/pixodrome-signatures" "$hooks/"
expect "every CachyOS kernel is signed, not the one of Fedora" $signing yes
echo "signed by CachyOS" > "$root/boot/vmlinuz-7.3.9-1-cachyos-eac"
expect "the one for Easy Anti-Cheat keeps its own signature" $signing yes
rm "$root/boot/vmlinuz-7.3.9-1-cachyos-eac"
echo unsigned > "$lts"
expect "a single CachyOS kernel is not signed" $signing no
echo "signed by another" > "$lts"
expect "a single CachyOS kernel is signed by another key" $signing no
echo local > "$public/local-key.der"
echo "signed by local" > "$lts"
expect "a single one is signed by the local key, which is not enrolled" $signing no
echo local > "$enrolled"
expect "a single one is signed by the local key, which is enrolled" $signing yes
if [[ $EUID -ne 0 ]]; then
    chmod 000 "$lts"
    unanswered "unreadable CachyOS kernel" $signing
fi
rm -f "$lts"
expect "the only CachyOS kernel is signed" $signing yes
rm "$root/bin/sbverify"
if [[ ! -e /usr/bin/sbverify ]]; then expect_code 127 "the tools that sign are gone" $signing; fi
# shellcheck disable=SC2016
fake sbverify '[[ $1 == --cert && -r $2 && -r $3 ]] && grep -qx "signed by $(cat "$2")" "$3"'
rm "$certificate"
expect "prepared before the public certificate existed" $signing no
echo personal > "$certificate"
rm "$lto"
expect "no CachyOS kernel" $signing no

# The local key alone.
signing=kernel-cachyos-local-signing
rm "$certificate"
fake sbsign 'exit 0'
echo "signed by local" | tee "$lto" > "$lts"
expect "both are signed by the local key" $signing yes
echo "signed by CachyOS" > "$root/boot/vmlinuz-7.3.9-1-cachyos-eac"
expect "the one for Easy Anti-Cheat does not count" $signing yes
rm "$root/boot/vmlinuz-7.3.9-1-cachyos-eac"
echo "signed by personal" > "$lts"
expect "one has only the signature of the personal key" $signing no
if [[ $EUID -ne 0 ]]; then
    chmod 000 "$lts"
    unanswered "a kernel that cannot be read" $signing
fi
rm -f "$lts"
echo old > "$hooks/pixodrome-signatures"
outdated "the next one would be judged by the script of another version" $signing
rm "$hooks/pixodrome-signatures"
outdated "nothing would judge the next one" $signing
install -m 755 "$root/usr/libexec/pixodrome/pixodrome-signatures" "$hooks/"
rm "$root/bin/sbsign"
if [[ ! -e /usr/bin/sbsign ]]; then outdated "nothing would sign the next one" $signing; fi
rm "$lto" "$public/local-key.der"

# Two choices for the default kernel: each ends the other. A machine that an older Pixodrome
# prepared has other files, or lacks some: its choice is to do again.
actions="$root/etc/dnf/libdnf5-plugins/actions.d" keeper="$hooks/98-pixodrome-fedora-default.install"
shipped="$root/usr/libexec/pixodrome"
mkdir -p "$actions" "$shipped"
for script in 98-pixodrome-fedora-default.install pixodrome-{default-kernel,driver-module,signatures}; do
    echo "new $script" > "$shipped/$script"
done
expect "nothing keeps the CachyOS kernel as default" kernel-cachyos-default no
expect "nothing keeps the Fedora kernel as default" kernel-fedora-default no
# shellcheck disable=SC2016
echo 'post_transaction:kernel*:in::/usr/bin/sh -c /usr/bin/grubby\ --set-default=/boot/$(ls\ /boot)' > "$actions/cachy-default.actions"
expect "the CachyOS kernel is kept as default by an older Pixodrome" kernel-cachyos-default no
echo 'post_transaction:kernel*:in::/etc/kernel/install.d/pixodrome-default-kernel cachyos add' > "$actions/cachy-default.actions"
install -m 755 "$shipped"/pixodrome-* "$hooks/"
expect "an older rule, that does not follow a removal" kernel-cachyos-default no
echo 'post_transaction:kernel*:out::/etc/kernel/install.d/pixodrome-default-kernel cachyos add' >> "$actions/cachy-default.actions"
rm "$hooks"/pixodrome-*
expect "its scripts are missing" kernel-cachyos-default no
install -m 755 "$shipped"/pixodrome-* "$hooks/"
expect "the CachyOS kernel is kept as default" kernel-cachyos-default yes
for script in pixodrome-driver-module pixodrome-signatures; do
    install -m 755 "$shipped"/pixodrome-* "$hooks/"; echo old > "$hooks/$script"
    expect "the CachyOS kernel is kept with an older $script" kernel-cachyos-default no
done
echo old > "$keeper"
rm "$actions/cachy-default.actions"
expect "the Fedora kernel is kept as default by an older Pixodrome" kernel-fedora-default no
touch "$actions/pixodrome-fedora-default.actions"
expect "the Fedora kernel is kept with older scripts" kernel-fedora-default no
install -m 755 "$shipped"/{98-,}pixodrome-* "$hooks/"
expect "the Fedora kernel is kept as default" kernel-fedora-default yes
echo 'post_transaction:kernel*:out::/etc/kernel/install.d/pixodrome-default-kernel cachyos add' > "$actions/cachy-default.actions"
expect "both are there: not the CachyOS one" kernel-cachyos-default no
expect "both are there: not the Fedora one" kernel-fedora-default no
rm "$actions"/*.actions "$hooks"/{98-,}pixodrome-* "$shipped"/{98-,}pixodrome-*

# The packages of the driver do not say that its module could be built.
# shellcheck disable=SC2016
for series in "" -580xx; do
    driver="nvidia-driver$series"
    packages "akmod-nvidia$series $driver"
    printf '#!/usr/bin/bash\n[[ $1 == check ]]\n' > "$shipped/pixodrome-nouveau"
    chmod +x "$shipped/pixodrome-nouveau"
    printf '#!/usr/bin/bash\n[[ $1 == check ]]\n' > "$shipped/pixodrome-driver-kernel"
    chmod +x "$shipped/pixodrome-driver-kernel"
    printf '#!/usr/bin/bash\nexit 1\n' > "$shipped/pixodrome-default-kernel"
    chmod +x "$shipped/pixodrome-default-kernel"
    expect "$driver from before the rule of the default kernel" "$driver" no
    printf '#!/usr/bin/bash\n[[ $1 == check ]]\n' > "$shipped/pixodrome-default-kernel"
    expect "$driver with its module" "$driver" yes
    printf '#!/usr/bin/bash\nexit 1\n' > "$shipped/pixodrome-nouveau"
    expect "$driver from before the service of nouveau" "$driver" no
    printf '#!/usr/bin/bash\nexit 1\n' > "$shipped/pixodrome-driver-kernel"
    expect "$driver without its module" "$driver" no
    packages "$driver"
    expect "$driver without what builds its module" "$driver" no
done
rm "$shipped"/pixodrome-{driver-kernel,default-kernel,nouveau}

entry=eac-boot-entry shipped="$root/usr/libexec/pixodrome/97-pixodrome-eac.install"
mkdir -p "${shipped%/*}"
echo new > "$shipped"; echo new > "${shipped%/*}/pixodrome-driver-module"
expect "no boot entry for Easy Anti-Cheat" $entry no
install -m 755 "$shipped" "${shipped%/*}/pixodrome-driver-module" "$hooks/"
expect "its entry was removed, or never had a public witness" $entry no
touch "$public/eac-boot-entry"
expect "the boot entry for Easy Anti-Cheat" $entry yes
rm "$hooks/pixodrome-driver-module"
expect "without what tells the NVIDIA driver" $entry no
echo old > "$hooks/97-pixodrome-eac.install"
expect "its entry comes from an older Pixodrome" $entry no
rm "$hooks/97-pixodrome-eac.install"
expect "nothing keeps this entry up to date" $entry no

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

# A CachyOS kernel that no modification shows. As the real one, rpm -qa takes a pattern.
other="other-cachyos-kernel"
# shellcheck disable=SC2016
kernels() {
    fake rpm "installed='rpm $1'"'
if [[ $1 == -q ]]; then [[ " $installed " == *" $2 "* ]]; exit; fi
for name in $installed; do [[ $name != ${!#} ]] || printf "${3//"%{name}"/$name}"; done'
}
all() { printf '%s ' "$1" "$1-core" "$1-modules" "$1-devel" "$1-devel-matched"; }
kernels "kernel kernel-core kernel-modules"
expect "the kernel of Fedora only" $other no
kernels "kernel-core $(all kernel-cachyos)$(all kernel-cachyos-lto)$(all kernel-cachyos-lts)"
expect "the CachyOS kernels of the catalogue" $other no
for name in kernel-cachyos kernel-cachyos-lto kernel-cachyos-lts; do
    kernels "kernel-core $name-core $name-modules"
    expect "$name without its main package" $other yes
done
kernels "$(all kernel-cachyos-lto)kernel-cachyos-core kernel-cachyos-modules"
expect "one kernel without its main package next to another one" $other yes
for name in kernel-cachyos-rt kernel-cachyos-server kernel-cachyos-lts-lto; do
    kernels "kernel-core $(all $name)"
    expect "$name, which the catalogue does not have" $other yes
done
kernels "kernel-core kernel-cachyos-lto kernel-cachyos-lto-devel kernel-cachyos-headers"
expect "packages of CachyOS without a kernel" $other no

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
by_package=(lact-libadwaita mesa-freeworld other-cachyos-kernel kernel-cachyos-headers intel-media-driver libva-intel-driver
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

# The keys and their requests are in mok.sh.

# The repository of Terra is only closed in advance if its driver is not there, and
# always once the signed one is. An interruption during the download leaves it so.
# shellcheck disable=SC2016
fake dnf '[[ $1 != config-manager ]] || echo "$3" >> "'"$root"'/repository"'
fake pixodrome-nouveau 'exit 0'
for id in nvidia-signed nvidia-signed-580xx; do
    script="$(field $id commands | sed 's|/usr/libexec/pixodrome/||; /pixodrome-mok/d')"
    for driver in "" -580xx none; do
        # As rpm -q, which counts the missing packages.
        fake rpm "[[ \"\$*\" == '-q akmod-nvidia$driver nvidia-driver$driver' ]]"
        for code in 1 0; do
            fake pixodrome-nvidia-signed "exit $code"
            : > "$root/repository"
            PATH="$root/bin" /usr/bin/bash -e -c "$script" < /dev/null > /dev/null 2>&1 || [[ $code == 1 ]]
            closed="$(grep -c 'includepkgs=nvidia-driver-selinux$' "$root/repository" || true)"
            expected=$((1 - code)); [[ $driver != none ]] || expected=$((expected + 1))
            [[ $closed == "$expected" ]] || { echo "FAIL $id, driver $driver, script $code: closed $closed times"; exit 1; }
            echo "ok   $id: the repository, with the driver of Terra ${driver:-current} and an installation that returns $code"
        done
    done
done
rm "$root/bin/rpm"

# Only DNF is there: Fedora already lets the system load the drivers of these kernels. Before
# it, what would sign them is prepared, if there is a key for that.
rm "$root/bin"/*
# shellcheck disable=SC2016
fake dnf 'echo "dnf $1"'
# shellcheck disable=SC2016
fake 96-pixodrome-sign.install 'echo "signing $*"'
run() {
    PATH="$root/bin" /usr/bin/bash -e -c "$(field "$1" commands | sed 's|/usr/libexec/pixodrome/||')" > "$root/log" 2>&1
}
for id in kernel-cachyos-lto kernel-cachyos-gcc kernel-cachyos-lts; do
    if run $id && [[ $(head -n 1 "$root/log") == "signing install" ]] && grep -q "^dnf" "$root/log"; then
        echo "ok   $id only needs DNF"
    else
        echo "FAIL $id: $(< "$root/log")"; exit 1
    fi
done

# ntsync is loaded at once. A kernel without it is no failure: another one may have it.
# shellcheck disable=SC2016
fake modprobe 'echo "$*" > "'"$root"'/loaded"'
if ! run ntsync || [[ $(< "$root/loaded") != ntsync ]]; then echo "FAIL ntsync is not loaded at once"; exit 1; fi
echo "ok   ntsync is loaded at once"
fake modprobe 'echo "modprobe: FATAL: Module ntsync not found" >&2; exit 1'
if ! run ntsync || ! grep -q "next start" "$root/log"; then echo "FAIL a kernel without ntsync: $(< "$root/log")"; exit 1; fi
echo "ok   a kernel without ntsync"
fake dnf 'exit 1'
if run ntsync; then echo "FAIL ntsync succeeds without its package"; exit 1; fi
echo "ok   ntsync without its package"
