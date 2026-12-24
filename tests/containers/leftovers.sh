#!/usr/bin/bash
# Really replaces leftovers, or leaves them in place, in rootless containers of
# Fedora 44 and 45: installs them, runs the commands that the plan gives, then
# looks at the packages. Slow and needs the network, hence apart from the other
# tests.
#
#   tests/containers/leftovers.sh [44|45]... [CASE]...     default: everything
#
# A container has neither systemd nor a graphics card: a restarted service is
# only noted, and the card is a fake one, shown through /sys. The modules of the
# NVIDIA driver are really built, for the kernel of the container. The firmware is
# fake too, and so is mokutil: no key is enrolled or deleted.
#
# The signed driver comes from images of about 800 MB, one for each series and
# version of Fedora. They are only downloaded once by run, and kept for the next
# ones in the directory PIXODROME_IMAGES, if it is set.
set -euo pipefail
here="$(cd "$(dirname "$0")/../.." && pwd)"
image=registry.fedoraproject.org/fedora
all_versions=(44 45)
all_cases=(no_answer lact mesa_freeworld kernel_headers intel_drivers codecs_new codecs_rpmfusion codecs_mesa
    nvidia_rpmfusion nvidia_rpmfusion_580xx
    signed_rpmfusion signed_rpmfusion_580xx signed_terra signed_terra_580xx)

# ───────────────────────────── The cases ─────────────────────────────

AMD="0x1002 0x744c"
# Haswell, too old for the recent driver.
OLD_INTEL="0x8086 0x0412"
# The package of the former script. No repository has it.
LACT_LIBADWAITA=https://github.com/ilya-zlobintsev/LACT/releases/download/v0.6.0/lact-libadwaita-0.6.0-0.x86_64.fedora-41.rpm

# Without its database, then without rpm itself, nothing is said to be absent.
case_no_answer() {
    local by_package=(davinci-helper extra-firmware intel-media-driver kernel-cachyos-headers lact-libadwaita lha
        libva-intel-driver mesa-freeworld nvidia-rpmfusion rpmfusion-free-packages unace)
    start "$AMD"
    # The image has no flatpak.
    expect_plan undetermined font-downloader
    # shellcheck disable=SC2016
    inside 'mv "$(rpm -E %_dbpath)" /root/database' || fail "the database cannot be moved"
    expect "rpm -qa succeeds without its database" "[[ -z \$(rpm -qa) ]]"
    expect_unanswered
    # shellcheck disable=SC2016
    inside 'database="$(rpm -E %_dbpath)"; rm -rf "$database"; mv /root/database "$database"; rpm -q rpm
        mv /usr/bin/rpm /root/rpm' || fail "rpm cannot be moved"
    expect_unanswered
    inside 'mv /root/rpm /usr/bin/rpm' || fail "rpm cannot be moved back"
    expect_plan undetermined font-downloader
}

expect_unanswered() {
    expect_plan undetermined "$(printf '%s\n' "${by_package[@]}" font-downloader | LC_ALL=C sort | xargs)"
    expect_plan "leftover lact-libadwaita" "replaced-if-present by lact"
    expect_plan "leftover mesa-freeworld" "replaced-if-present by amd-codecs"
    expect_plan "leftover intel-media-driver" left-in-place
}

case_lact() {
    start "$AMD"
    prepare "dnf install -y $LACT_LIBADWAITA && systemctl enable lactd"
    expect_plan "leftover lact-libadwaita" "replaced by lact"
    expect_plan "state lact" to-do
    apply lact
    expect_installed lact
    expect_removed lact-libadwaita.x86_64
    expect "lactd is enabled" "systemctl is-enabled lactd"
    expect "a restart of lactd is asked for" "grep -qx 'restart lactd' /var/log/services-not-run"
    expect_plan "leftover lact-libadwaita" absent
    expect_plan "state lact" "done"
}

case_mesa_freeworld() {
    local drivers='mesa-{va,vulkan}-drivers-freeworld.{x86_64,i686}' # expanded in the container
    start "$AMD"
    prepare "dnf install -y https://mirrors.rpmfusion.org/free/fedora/rpmfusion-free-release-$version.noarch.rpm
        dnf install -y mesa-dri-drivers.{x86_64,i686}
        dnf install -y --allowerasing $drivers"
    expect_plan "leftover mesa-freeworld" "replaced by amd-codecs"
    expect_plan "state amd-codecs" to-do
    apply amd-codecs
    for package in mesa-{dri,vulkan}-drivers.{x86_64,i686}; do
        expect_installed "$package"
        expect "$package comes from Terra" "[[ \$(rpm -q --qf '%{vendor}' $package) == Terra ]]"
    done
    expect_removed mesa-{va,vulkan}-drivers-freeworld.{x86_64,i686}
    expect_plan "leftover mesa-freeworld" absent
    expect_plan "state amd-codecs" "done"
}

# No repository has the real package any more: this one has its name, its version
# and what it provides, but none of its files.
case_kernel_headers() {
    local leftover=kernel-cachyos-headers
    start "$AMD"
    make_package companion 1 1 ""
    make_package $leftover 6.12.9 "cb1.0.fc$version" "Provides: kernel-headers = 6.12.9"
    prepare "dnf install -y /root/rpms/$leftover-*.rpm"
    expect_plan "leftover $leftover" absent
    make_package $leftover 6.12.9 cb1.0.fc41 "Provides: kernel-headers = 6.12.9
Requires: companion"
    make_package needs-the-leftover 1 1 "Requires: $leftover"
    prepare "rpm -e $leftover
        dnf install -y /root/rpms/$leftover-*.fc41.*.rpm /root/rpms/companion-*.rpm
        dnf mark dependency -y companion
        dnf install -y glibc-devel /root/rpms/needs-the-leftover-*.rpm"
    expect_plan "leftover $leftover" replaced
    expect "a plain dnf swap would take what nothing needs any more" \
        "rpm -e needs-the-leftover; dnf swap --assumeno $leftover kernel-headers 2>&1 | grep -A 1 'Removing unused dependencies' | grep companion
        dnf install -y /root/rpms/needs-the-leftover-*.rpm"
    expect_refused $leftover
    prepare "rpm -e needs-the-leftover"
    apply_leftover $leftover
    expect_installed kernel-headers
    expect "kernel-headers comes from Fedora" "[[ \$(rpm -q --qf '%{vendor}' kernel-headers) == 'Fedora Project' ]]"
    expect_removed $leftover.x86_64
    expect_plan "leftover $leftover" absent
}

case_intel_drivers() {
    local driver
    start "$OLD_INTEL"
    make_package needs-the-leftover 1 1 "Requires: intel-media-driver"
    make_package needs-the-old-one 1 1 "Requires: libva-intel-driver(x86-32)"
    prepare "for part in free nonfree; do
            dnf install -y https://mirrors.rpmfusion.org/\$part/fedora/rpmfusion-\$part-release-$version.noarch.rpm
        done
        dnf install -y {intel-media,libva-intel}-driver.{x86_64,i686} /root/rpms/needs-*.rpm"
    for driver in intel-media-driver libva-intel-driver; do
        expect_plan "leftover $driver" left-in-place
        show_card "$AMD"
        expect_plan "leftover $driver" removed
        # What dnf would do instead, as the libraries came with the drivers.
        expect "dnf remove $driver would take what needs it" \
            "dnf remove --assumeno $driver 2>&1 | grep -q 'Removing dependent packages'"
        expect "dnf remove $driver would take what nothing needs any more" \
            "dnf remove --assumeno {intel-media,libva-intel}-driver 2>&1 | grep -q 'Removing unused dependencies'"
        expect_refused "$driver"
        show_card "$OLD_INTEL"
    done
    show_card "$AMD"
    prepare "rpm -e needs-the-leftover needs-the-old-one"
    for driver in intel-media-driver libva-intel-driver; do
        apply_leftover "$driver"
        expect_removed "$driver".{x86_64,i686}
        expect_plan "leftover $driver" absent
        packages > "$work/before"
    done
}

case_nvidia_rpmfusion() { replace_nvidia "0x10de 0x2b85" ""; }
case_nvidia_rpmfusion_580xx() { replace_nvidia "0x10de 0x1b81" -580xx nvidia-modprobe.x86_64; }

# The card, the end of the names of its series, and what goes away besides the
# packages named xorg-x11-drv-nvidia.
replace_nvidia() {
    local card="$1" series="$2" other_removed=("${@:3}") old new driver="nvidia-driver$2" signer
    old=("xorg-x11-drv-nvidia$series"{,-cuda,-kmodsrc,-power}.x86_64
        "xorg-x11-drv-nvidia$series"{,-cuda}-libs.{x86_64,i686})
    new=("akmod-nvidia$series.x86_64" "$driver.x86_64" "$driver"{,-cuda}-libs.{x86_64,i686})
    start "$card"
    use_installed_kernel
    prepare "$(rpmfusion_driver "$series" "${old[*]}")"
    signer="$(podman exec "$container" modinfo -F signer nvidia)"
    [[ -n $signer ]] || fail "the first module is not signed"

    expect_plan "leftover nvidia-rpmfusion" left-in-place
    choices=(--add "$driver")
    expect_plan "leftover nvidia-rpmfusion" "replaced by $driver"
    if ! same_version_in_terra "$driver-libs"; then
        # DNF refuses to install both. The machine must then keep its driver.
        apply_in_vain "$driver"
        for package in "${old[@]}"; do expect_installed "$package"; done
        expect_removed
        expect "the old module is there" "modinfo nvidia"
        expect "no other package of Terra can replace it later" \
            "grep -qx 'includepkgs=nvidia-driver-selinux' /etc/dnf/repos.override.d/99-config_manager.repo"
        not_tried+=("Fedora $version, $name: Terra has different versions of $driver-libs for x86_64 and i686")
        return
    fi
    apply "$driver"
    for package in "${new[@]}"; do
        expect_installed "$package"
        expect "$package comes from Terra" "[[ \$(rpm -q --qf '%{vendor}' $package) == Terra ]]"
    done
    expect_removed "${old[@]}" "${other_removed[@]}"
    expect "one transaction replaces the driver" \
        "id=\$(dnf history list --contains-pkgs=$driver | awk 'END { print \$1 }')
        dnf history info \$id | grep -E ' Remove +xorg-x11-drv-nvidia$series-[0-9]'"
    expect "the module has the version of the driver" \
        "[[ \$(modinfo -F version nvidia) == \$(rpm -q --qf '%{version}' $driver) ]]"
    expect "the same key signs the module" "[[ \$(modinfo -F signer nvidia) == '$signer' ]]"
    expect_plan "leftover nvidia-rpmfusion" absent
    expect_plan "state $driver" "done"
}

# Installs the driver of RPM Fusion for a series, with these packages.
rpmfusion_driver() {
    echo "$(rpmfusion free); $(rpmfusion nonfree)
        dnf install -y akmods
        kmodgenca --auto
        dnf install -y akmod-nvidia$1 $2
        timeout 900 bash -c 'until modinfo -F version nvidia; do sleep 5; done'"
}

case_signed_rpmfusion() { replace_by_signed "0x10de 0x2b85" "" rpmfusion; }
case_signed_rpmfusion_580xx() { replace_by_signed "0x10de 0x1b81" -580xx rpmfusion; }
case_signed_terra() { replace_by_signed "0x10de 0x2b85" "" terra; }
case_signed_terra_580xx() { replace_by_signed "0x10de 0x1b81" -580xx terra; }

# The card, the end of the names of its series, and the driver that is there.
replace_by_signed() {
    local card="$1" series="$2" source="$3" signed="nvidia-signed$2" flavour=open old commands
    local removed=("akmod-nvidia$series.x86_64") removal=akmods-key-removal modules
    local repository="grep -qx includepkgs=nvidia-driver-selinux /etc/dnf/repos.override.d/99-config_manager.repo"
    local old_module="signer=\$(modinfo -F signer nvidia); [[ \$signer && \$signer != 'ublue kernel' ]]"
    [[ -z $series ]] || flavour=lts
    start "$card"
    if [[ $source == rpmfusion ]]; then
        # An up-to-date machine has the kernel of the image.
        use_installed_kernel
        old="xorg-x11-drv-nvidia$series"
        removed+=("$old"{,-cuda,-kmodsrc,-power}.x86_64 "$old"{,-cuda}-libs.{x86_64,i686})
        prepare "$(rpmfusion_driver "$series" "${removed[*]}")"
    else
        # The kernel of the release. The rest stays up to date: with an older zstd
        # than its library, dracut fails.
        use_installed_kernel "--setopt=updates.excludepkgs=kernel*"
        choices=(--add "nvidia-driver$series")
        apply_needs "nvidia-driver$series"
        commands="$(ask commands "nvidia-driver$series")"
        # The packages for 32 bits may lag behind. They do not matter here.
        if ! same_version_in_terra "nvidia-driver$series-libs"; then
            commands="${commands//" nvidia-driver$series-libs.i686"/}"
            commands="${commands//"-cuda-libs.{x86_64,i686}"/-cuda-libs}"
        fi
        prepare "dnf install -y akmods; kmodgenca --auto; $commands"
        # For the current series, the image has packages of the other names.
        old="akmod-nvidia$series"
    fi
    inside "timeout 900 bash -c 'while pgrep -x akmods; do sleep 5; done'" || fail "akmods does not end"
    make_package needs-the-leftover 1 1 "Requires: $old"
    prepare "dnf install -y /root/rpms/needs-the-leftover-*.rpm; $old_module"
    install_pixodrome
    show_unknown_key

    choices=()
    ! ask state "$signed" > /dev/null 2>&1 || fail "$signed is retained by itself"
    choices=(--add "$signed")
    [[ $source != rpmfusion ]] || expect_plan "leftover nvidia-rpmfusion" "replaced by $signed"
    expect_plan "retained $signed $removal" "$signed $removal"

    # A package needs the old driver: nothing is removed, and it stays usable.
    apply_in_vain "$signed"
    grep -q "requires $old" "$work/log" || fail "the commands of $signed failed for another reason"
    expect_removed
    expect "the old module is there" "$old_module"
    expect "nothing is locked nor noted" "[[ ! -s /etc/dnf/versionlock.toml && ! -e /var/lib/pixodrome/nvidia-signed ]]"
    if [[ $source == terra ]]; then expect "Terra still updates the old driver" "! $repository"
    else expect "Terra cannot replace the old driver" "$repository"; fi
    commands="$(ask commands $removal)"
    if inside "$commands"; then fail "the key is deleted before the driver"; fi
    expect "no key is requested yet" "[[ ! -s /root/requests ]]"

    prepare "rpm -e needs-the-leftover"
    mapfile -t modules < <(grep '^kmod-nvidia-' "$work/before")
    [[ ${#modules[@]} -gt 0 ]] || fail "akmods built no module"
    # The other packages that name their series, as those of the image do not.
    [[ -z $series ]] || mapfile -t -O "${#removed[@]}" removed < <(
        grep -E '^(lib)?nvidia-(.*-)?580xx[-.]' "$work/before")
    apply "$signed"
    expect_removed "${removed[@]}" "${modules[@]}"
    expect "one transaction replaces the driver" \
        "id=\$(dnf history list --contains-pkgs=akmod-nvidia$series | awk 'NR > 1 { print \$1 }' | sort -n | tail -1)
        dnf history info \$id > /tmp/history
        grep -E ' Remove +akmod-nvidia$series-[0-9]' /tmp/history; grep -E ' (Install|Upgrade|Downgrade) +kmod-nvidia-[0-9]' /tmp/history"
    for package in nvidia-driver{,-cuda}.x86_64 nvidia-driver{,-cuda}-libs.{x86_64,i686}; do expect_installed "$package"; done
    expect "the module of Universal Blue has the version of the driver" \
        ". /var/lib/pixodrome/nvidia-signed
        [[ \$(modinfo -k \$kernel -F signer nvidia) == 'ublue kernel' ]]
        [[ \$(modinfo -k \$kernel -F version nvidia) == \$(rpm -q --qf '%{version}' nvidia-driver) ]]"
    expect "this kernel becomes the default one" \
        ". /var/lib/pixodrome/nvidia-signed; [[ \$(cat /root/default-kernel) == --set-default=/boot/vmlinuz-\$kernel ]]"
    expect "the kernel and the driver are locked" \
        "dnf versionlock list > /tmp/locks; grep kernel-core /tmp/locks; grep nvidia-driver /tmp/locks"
    expect "Terra cannot replace this driver" "$repository"
    expect "only the key of Universal Blue is requested" \
        "[[ \$(cat /root/requests) == '--import /usr/share/pixodrome/keys/ublue-secure-boot.der' && \$(< /root/timeout) == -1 ]]"
    expect_plan "leftover nvidia-rpmfusion" absent
    expect_plan "state $signed" "done"

    # The request for the new key is not asked for twice.
    commands="$(ask commands $removal)"
    inside "$commands" || fail "the commands of $removal failed"
    expect "then the deletion of the key of akmods" "[[ \$(tail -n +2 /root/requests) == '--delete /etc/pki/akmods/certs/public_key.der' ]]"
    ! ask state eac-boot-entry > /dev/null 2>&1 || fail "the EAC entry comes before the restart"
    inside 'rm /sys/firmware/efi/efivars/MokListRT-*' || fail "the key cannot be forgotten"
    choices=()
    expect_plan "retained $signed eac-boot-entry $removal" "$signed eac-boot-entry"

    # An update to the same image: the locks are lifted, then put back.
    packages > "$work/before"
    expect "an update changes no package" \
        "sed -i 's/^digest=.*/digest=old/' /var/lib/pixodrome/nvidia-signed
        /usr/libexec/pixodrome/pixodrome-nvidia-signed update; /usr/libexec/pixodrome/pixodrome-nvidia-signed check $flavour
        dnf versionlock list | grep kernel-core; dnf check"
    expect_removed
}

# Whether Terra has this package in the same version for both architectures.
same_version_in_terra() {
    inside "dnf repoquery --repofrompath=wanted,https://repos.fyralabs.com/terra$version-nvidia --repo=wanted \
        --latest-limit=1 --qf '%{version}\n' $1.{x86_64,i686} | sort -u > /tmp/versions
        cat /tmp/versions; [[ -s /tmp/versions ]]" || fail "Terra cannot be read"
    inside "[[ \$(wc -l < /tmp/versions) == 1 ]]"
}

rpmfusion() { echo "dnf install -y https://mirrors.rpmfusion.org/$1/fedora/rpmfusion-$1-release-$version.noarch.rpm"; }
# A package outside the filter, not in the group of the codecs either, in its first
# version: an update exists in both versions of Fedora. Only files, without the
# repository: dnf does not know where it comes from.
OTHER=compat-ffmpeg4
old_other() {
    echo "rpm -q rpmfusion-free-release && known=1 || { known=; $(rpmfusion free); }
        dnf download --resolve --arch=x86_64 --arch=noarch --destdir=/root/other --disablerepo=rpmfusion-free-updates \\
            --setopt=rpmfusion-free.includepkgs= $OTHER
        [[ \$known ]] || dnf remove -y rpmfusion-free-release
        dnf install -y /root/other/*.rpm
        dnf repoquery --installed --qf '%{from_repo}' $OTHER | grep -x @commandline"
}
update_of_other="dnf repoquery --upgrades --refresh $OTHER | grep ."
filter_set="[[ \$(grep -c '^includepkgs=rpmfusion-free-release,ffmpeg,' /etc/dnf/repos.override.d/99-config_manager.repo) == 2 ]]"
no_filter="! grep '^includepkgs=.*ffmpeg' /etc/dnf/repos.override.d/99-config_manager.repo"

# A new machine, then the same with a package of RPM Fusion added in between.
case_codecs_new() {
    start "$AMD"
    prepare "dnf install -y ffmpeg-free"
    expect_plan "leftover rpmfusion-free-packages" absent
    apply multimedia-codecs
    expect "RPM Fusion free is filtered" "$filter_set"
    expect_plan "leftover rpmfusion-free-packages" absent
    expect_plan "state multimedia-codecs" "done"
    # From nonfree only, known to dnf or not.
    inside "$(rpmfusion nonfree); dnf install -y intel-media-driver" || fail "no package from nonfree"
    expect_plan "leftover rpmfusion-free-packages" absent
    run_again multimedia-codecs
    expect "RPM Fusion free is still filtered" "$filter_set"
    expect_plan "state multimedia-codecs" "done"

    inside "$(old_other)" || fail "$OTHER cannot be installed"
    expect "the filter hides the update of $OTHER" "! { $update_of_other; }"
    expect_whole
    expect_plan "state multimedia-codecs" to-do
    # The filter stays if the user refuses what lifts it.
    choices=(--refuse multimedia-codecs)
    expect_plan "reason rpmfusion-free-packages" "multimedia-codecs repository-perhaps-filtered RPM Fusion free"
    choices=()
    apply multimedia-codecs
    expect_updates
}

# A package installed before dnf knows the repository.
case_codecs_rpmfusion() {
    start "$AMD"
    prepare "$(old_other)"
    expect "dnf does not know RPM Fusion" "! dnf repo list --all | grep rpmfusion-free"
    expect_whole
    expect_plan "state multimedia-codecs" to-do
    apply multimedia-codecs
    expect_updates
    run_again multimedia-codecs
    expect_updates
}

# Mesa counts, although it is replaced. The codecs stay done afterwards.
case_codecs_mesa() {
    start "$AMD"
    prepare "$(rpmfusion free)
        dnf install -y mesa-dri-drivers
        dnf install -y --allowerasing mesa-{va,vulkan}-drivers-freeworld"
    expect_whole
    apply multimedia-codecs
    expect "RPM Fusion free is whole" "$no_filter"
    apply amd-codecs
    expect_plan "leftover mesa-freeworld" absent
    expect_plan "state multimedia-codecs" "done"
}

expect_whole() {
    expect_plan "leftover rpmfusion-free-packages" left-in-place
    expect_plan "reason rpmfusion-free-packages" "repository-kept-whole RPM Fusion free"
}

# The updates of the other package can be seen and installed.
expect_updates() {
    expect "RPM Fusion free is whole" "$no_filter"
    expect "the update of $OTHER is visible" "$update_of_other"
    expect "it can be installed" "dnf upgrade --assumeno $OTHER 2>&1 | grep -A3 '^Upgrading' | grep $OTHER"
    expect_whole
    expect_plan "state multimedia-codecs" "done"
}

# ───────────────────────────── The tools ─────────────────────────────

ok() { echo "ok   Fedora $version, $name: $1"; }
fail() {
    echo "FAIL Fedora $version, $name: $1"
    echo "     The last lines of the log:"
    tail -n 40 "$work/log" | sed 's/^/     /'
    exit 1
}

# A new container whose only graphics card is this one: "VENDOR DEVICE".
start() {
    # --init: something must reap akmods, or it would seem to run for ever.
    # Neither the graphics cards nor the firmware of this machine can be seen.
    mkdir -p "$images"
    podman run --detach --rm --init --name "$container" --volume "$images:/var/cache/images:z" \
        --security-opt unmask=/sys/firmware --tmpfs /sys/firmware:rw,notmpcopyup \
        --tmpfs /sys/bus/pci/devices:rw,notmpcopyup "$image:$version" sleep infinity > "$work/log"
    podman cp "$cli" "$container:/usr/local/bin/pixodrome-cli"
    podman cp "$here/modifications.toml" "$container:/root/modifications.toml"
    # shellcheck disable=SC2016
    inside 'cat > /usr/local/bin/systemctl <<"END"
#!/usr/bin/bash
# Nothing runs the services here. The rest works without them.
if [[ $1 == @(start|stop|restart) ]]; then echo "$*" >> /var/log/services-not-run; exit; fi
exec /usr/bin/systemctl "$@"
END
        chmod +x /usr/local/bin/systemctl
        # The image lacks this group, which every real machine has and which the
        # commands of the catalogue upgrade.
        dnf install -y --setopt=install_weak_deps=False @core' || fail "the container is not ready"
    show_card "$1"
}

# Replaces the graphics card of the container.
show_card() {
    local vendor device
    read -r vendor device <<< "$1"
    # shellcheck disable=SC2016
    inside 'card=/sys/bus/pci/devices/0000:00:00.0
        mkdir -p "$card"
        echo "$1" > "$card/vendor"; echo "$2" > "$card/device"; echo 0x030000 > "$card/class"' \
        "$vendor" "$device" || fail "the card cannot be shown"
}

# An empty package: NAME VERSION RELEASE and lines for its description.
make_package() {
    # shellcheck disable=SC2016
    inside 'rpm -q rpm-build || dnf install -y rpm-build
        printf "%s\n" "Name: $1" "Version: $2" "Release: $3" "$4" "Summary: Test" "License: MIT" \
            "%description" "Test" "%files" > "/root/$1.spec"
        rpmbuild -bb --define "_rpmdir /root/rpms" --define "_build_name_fmt %%{NAME}-%%{VERSION}-%%{RELEASE}.%%{ARCH}.rpm" \
            "/root/$1.spec"' "$@" || fail "the package $1 cannot be made"
}

# The files of system/, where the package will put them, and three fake tools. The
# images are checked and downloaded by the real skopeo, but only once. mokutil
# answers as version 0.7.2, for the only enrolled key: the one of akmods.
install_pixodrome() {
    podman exec "$container" mkdir -p /usr/libexec/pixodrome /usr/share/pixodrome
    podman cp "$here/system/keys" "$container:/usr/share/pixodrome/keys"
    podman cp "$here/system/pixodrome-nvidia-signed" "$container:/usr/libexec/pixodrome/"
    # shellcheck disable=SC2016
    inside 'cat > /usr/local/bin/skopeo <<"END"
#!/usr/bin/bash
[[ " $* " == *" copy "* ]] || exec /usr/bin/skopeo "$@"
source="${*: -2:1}" target="${*: -1}"
kept="/var/cache/images/${source##*:}"
if [[ ! -e $kept ]]; then
    /usr/bin/skopeo "${@:1:$#-1}" "dir:$kept.part" || { rm -rf "$kept.part"; exit 1; }
    mv "$kept.part" "$kept"
fi
ln -s "$kept" "${target#dir:}"
END
        cat > /usr/local/bin/mokutil <<"END"
#!/usr/bin/bash
requests=/root/requests; touch "$requests"
is_akmods() { cmp -s "$1" /etc/pki/akmods/certs/public_key.der; }
case $1 in
    --test-key)
        if is_akmods "$2"; then echo "$2 is already enrolled"; exit 1
        elif grep -qxF -- "--import $2" "$requests"; then echo "$2 is already in the enrollment request"; exit 1
        else echo "$2 is not enrolled"; fi ;;
    --import)
        if grep -qxF -- "$*" "$requests"; then echo "SKIP: $2 is already in the enrollment request"; else echo "$*" >> "$requests"; fi ;;
    --delete) if is_akmods "$2"; then echo "$*" >> "$requests"; else echo "SKIP: $2 is not in MokList"; fi ;;
    --timeout) echo "$2" > /root/timeout ;;
    *) exit 1 ;;
esac
END
        # The container has no boot entry.
        printf "#!/usr/bin/bash\necho \"\$*\" > /root/default-kernel\n" > /usr/local/bin/grubby
        chmod +x /usr/local/bin/{skopeo,mokutil,grubby}' || fail "Pixodrome cannot be installed"
}

# Secure Boot is on, and the firmware lists the fingerprint of an unknown key.
show_unknown_key() {
    # shellcheck disable=SC2016
    inside 'cd "$(mkdir -p /sys/firmware/efi/efivars && echo /sys/firmware/efi/efivars)"
        global=8be4df61-93ca-11d2-aa0d-00e098032b8c shim=605dab50-e046-4300-abb6-3dd810dd8b23
        printf "\6\0\0\0\1" > "SecureBoot-$global"
        printf "\6\0\0\0\0" > "SetupMode-$global"
        {
            printf "\6\0\0\0"
            printf "\x26\x16\xc4\xc1\x4c\x50\x92\x40\xac\xa9\x41\xf9\x36\x93\x43\x28"
            printf "\x4c\0\0\0\0\0\0\0\x30\0\0\0"
            head -c 16 /dev/zero; head -c 32 /dev/zero | tr "\0" "\7"
        } > "MokListRT-$shim"' || fail "the firmware cannot be shown"
}

# Installs a kernel, and shows it as the running one instead of the one of the
# host: akmods builds the modules for it, and modinfo looks for them there.
use_installed_kernel() {
    # No rescue entry: the kernel of the release of Fedora 44 lacks a file for it.
    # shellcheck disable=SC2016
    inside 'mkdir -p /etc/dracut.conf.d
        echo "dracut_rescue_image=no" > /etc/dracut.conf.d/99-no-rescue.conf
        dnf install -y --setopt=install_weak_deps=False "$@" kernel-core kernel-devel
        kernel="$(ls /usr/src/kernels)"
        test -d "/lib/modules/$kernel"
        cp /usr/bin/uname /usr/bin/uname.real
        printf "#!/usr/bin/bash\nif [[ \$* == -r ]]; then echo %s; else exec /usr/bin/uname.real \"\$@\"; fi\n" "$kernel" > /tmp/uname
        printf "#!/usr/bin/bash\nexec /usr/sbin/modinfo -k %s \"\$@\"\n" "$kernel" > /tmp/modinfo
        install -m 755 /tmp/uname /usr/bin/uname
        install -m 755 /tmp/modinfo /usr/local/bin/modinfo' "$@" || fail "the kernel cannot be installed"
}

# Runs a script as root in the container, as the commands of the catalogue.
inside() { podman exec --env TARGET_USER=root "$container" bash -e -c "$1" bash "${@:2}" >> "$work/log" 2>&1; }

packages() { podman exec "$container" rpm -qa --qf '%{name}.%{arch}\n' | sort -u; }

# With the versions and the dates of installation.
everything() { podman exec "$container" rpm -qa --qf '%{nevra} %{installtime}\n' | sort; }

prepare() {
    inside "set -o pipefail; $1" || fail "the leftover cannot be installed"
    packages > "$work/before"
}

# Asks the plan, through the command, for one fact.
ask() {
    podman exec --env XDG_CURRENT_DESKTOP=GNOME "$container" \
        pixodrome-cli plan --json --catalogue /root/modifications.toml "${choices[@]}" > "$work/plan.json"
    python3 -I - "$work/plan.json" "$@" <<'END'
import json, sys
plan = json.load(open(sys.argv[1]))
kind, wanted = sys.argv[2], (sys.argv[3:] or [None])[0]
retained = {entry["id"]: entry for entry in plan["retained"]}
if kind == "leftover":
    outcomes = {entry["id"]: entry["outcome"] for entry in plan["leftovers"]}
    outcome = outcomes.get(wanted, {"code": "absent"})
    print(outcome["code"], *(["by", outcome["by"]] if outcome.get("by") else []))
elif kind == "reason":
    reason = next(entry["reason"] for entry in plan["leftovers"] if entry["id"] == wanted)
    print(*(reason[k] for k in sorted(reason)))
elif kind == "undetermined":
    print(*sorted(entry["id"] for entry in plan["leftovers"] if entry["reason"]["code"] == "undetermined"))
elif kind == "leftover-commands":
    print(next(entry["commands"] for entry in plan["leftovers"] if entry["id"] == wanted and entry["to_run"]))
elif kind == "retained":
    # Those that are retained among these, in the order of the plan.
    print(*(id for id in retained if id in sys.argv[3:]))
elif kind == "state":
    print(retained[wanted]["state"]["code"])
elif kind == "to-run":
    # With what it needs, in the order of the plan.
    needed, left = set(), [wanted]
    while left:
        needed.add(id := left.pop())
        left += retained[id]["requires"]
    print(*(id for id, entry in retained.items() if id in needed and entry["to_run"]))
elif kind == "commands":
    print(retained[wanted]["commands"])
END
}

expect_plan() {
    local question answer
    read -ra question <<< "$1"
    answer="$(ask "${question[@]}")" || fail "no plan"
    [[ $answer == "$2" ]] || fail "$1: expected $2, got $answer"
    ok "$1: $2"
}

# Runs the commands of a modification, after those of what it needs.
apply() {
    local commands
    apply_needs "$1"
    commands="$(ask commands "$1")" || fail "no plan"
    inside "$commands" || fail "the commands of $1 failed"
    ok "the commands of $1 succeed"
    expect "dnf check finds no problem" "dnf check"
}

# The same, when the commands of the modification itself must fail.
apply_in_vain() {
    local commands
    apply_needs "$1"
    commands="$(ask commands "$1")" || fail "no plan"
    if inside "$commands"; then fail "the commands of $1 succeeded"; fi
    ok "the commands of $1 fail"
}

# Runs the commands of what a modification needs.
apply_needs() {
    local ids id commands
    ids="$(ask to-run "$1")" || fail "no plan"
    [[ " $ids " == *" $1 "* ]] || fail "$1 is not to run"
    for id in $ids; do
        [[ $id != "$1" ]] || continue
        commands="$(ask commands "$id")" || fail "no plan"
        inside "$commands" || fail "the commands of $id failed"
        ok "the commands of $id succeed"
    done
}

# Runs the own commands of a leftover.
apply_leftover() {
    local commands
    commands="$(ask leftover-commands "$1")" || fail "$1 is not to run"
    inside "$commands" || fail "the commands of $1 failed"
    ok "the commands of $1 succeed"
    expect "dnf check finds no problem" "dnf check"
}

# The own commands of a leftover fail, and not one package changes.
expect_refused() {
    local commands
    commands="$(ask leftover-commands "$1")" || fail "$1 is not to run"
    everything > "$work/everything"
    if inside "$commands"; then fail "the commands of $1 take another package with it"; fi
    tail -n 5 "$work/log" | grep -q "needs-the-" || fail "the commands of $1 failed for another reason"
    everything | cmp -s "$work/everything" - || fail "the failed commands of $1 changed the packages"
    ok "the commands of $1 fail and change nothing when another package needs it"
}

# Runs the commands of a modification that is already done.
run_again() {
    local commands
    commands="$(ask commands "$1")" || fail "no plan"
    inside "$commands" || fail "the commands of $1 failed the second time"
    ok "the commands of $1 succeed again"
}

expect() { if inside "$2"; then ok "$1"; else fail "not true: $1"; fi; }
expect_installed() { expect "$1 is installed" "rpm -q $1"; }

# The packages that are gone since the preparation: these ones and no other.
expect_removed() {
    local gone expected
    gone="$(packages | comm -23 "$work/before" - | xargs)"
    expected="$(printf '%s\n' "$@" | sort | xargs)"
    [[ $gone == "$expected" ]] || fail "expected to remove only $expected, removed $gone"
    ok "only removes ${expected:-nothing}"
}

versions=() cases=()
for argument in "$@"; do
    if [[ " ${all_versions[*]} " == *" $argument "* ]]; then versions+=("$argument")
    elif [[ " ${all_cases[*]} " == *" $argument "* ]]; then cases+=("$argument")
    else echo "Neither a version (${all_versions[*]}) nor a case (${all_cases[*]}): $argument" >&2; exit 2; fi
done
[[ ${#versions[@]} -gt 0 ]] || versions=("${all_versions[@]}")
[[ ${#cases[@]} -gt 0 ]] || cases=("${all_cases[@]}")

[[ $EUID -ne 0 ]] || { echo "Not as root: the containers must be rootless." >&2; exit 2; }
work="$(mktemp -d)"
container="pixodrome-leftovers-$$"
images="${PIXODROME_IMAGES:-$work/images}"
pulled=() choices=() not_tried=()
# Only what this script created.
clean() {
    podman rm --force --ignore --time 0 "$container" > /dev/null
    [[ ${#pulled[@]} -eq 0 ]] || podman rmi "${pulled[@]}" > /dev/null || true
    rm -rf "$work"
}
trap clean EXIT

cargo build --locked --quiet --manifest-path "$here/Cargo.toml" --package pixodrome-cli --target-dir "$here/target"
cli="$here/target/debug/pixodrome-cli"

for version in "${versions[@]}"; do
    if ! podman image exists "$image:$version"; then
        podman pull --quiet "$image:$version" > /dev/null
        pulled+=("$image:$version")
    fi
    for name in "${cases[@]}"; do
        choices=()
        "case_$name"
        podman rm --force --time 0 "$container" > /dev/null
    done
done
if [[ ${#not_tried[@]} -gt 0 ]]; then
    printf 'NOT TRIED %s\n' "${not_tried[@]}"
    exit 1
fi
echo "ok   everything, $(date +%F)"
