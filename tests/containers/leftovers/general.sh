# shellcheck shell=bash
# The cases of leftovers.sh about small programs, hardware and repositories.
# To source, not to run.

AMD="0x1002 0x744c"
# Haswell, too old for the recent driver.
OLD_INTEL="0x8086 0x0412"
# The package of the former script. No repository has it.
LACT_LIBADWAITA=https://github.com/ilya-zlobintsev/LACT/releases/download/v0.6.0/lact-libadwaita-0.6.0-0.x86_64.fedora-41.rpm

# Without its database, then without rpm itself, nothing is said to be absent.
case_no_answer() {
    local by_package=(davinci-helper extra-firmware intel-media-driver kernel-cachyos-headers lact-libadwaita lha
        libva-intel-driver mesa-freeworld nvidia-rpmfusion obs-studio-package other-cachyos-kernel
        rpmfusion-free-packages unace)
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

# The virtual camera of OBS Studio, really built for the kernel that starts by default, although Fedora
# has a newer one. Flatpak is a false one: uninstall.sh tries the real OBS Studio.
# shellcheck disable=SC2016
case_virtual_camera() {
    local camera=obs-virtual-camera obs=obs-studio kernel headers library=obs-studio-plugin-vkcapture-hook-libs
    local lost="runuser -u nobody -- /usr/libexec/pixodrome/pixodrome-camera lost"
    local module="modinfo -k \"\$1\" -n v4l2loopback" builders=(akmods.noarch kernel-devel-matched.x86_64)
    start "$AMD"
    install_pixodrome
    show_firmware 0
    once menu || fail "no startup menu"
    prepare "rm /usr/bin/grubby; dnf reinstall -y grubby"
    kernel="$(versions_of kernel-core | head -n 1)"
    install_kernel "kernel-core-$kernel kernel-modules-$kernel"
    expect_default "the only one" "$kernel"
    kernel+=.x86_64 headers="headers=/usr/src/kernels/$kernel/include/uapi/linux/videodev2.h"
    choices=(--add "$obs")
    expect_plan "retained $obs $camera" "$obs $camera"
    expect_plan "state $camera" to-do
    prepare "dnf install -y --setopt=install_weak_deps=False $library.{x86_64,i686}
        printf '#!/usr/bin/bash\necho \"\$*\" >> /root/flatpak\n[[ ! -e /root/obs || \$1 != info ]] || echo flathub\n' > /usr/bin/flatpak
        chmod +x /usr/bin/flatpak"
    podman cp "$here/system/pixodrome-flatpak-from" "$container:/usr/libexec/pixodrome/"
    apply_needs_of_camera

    run_again $camera
    expect "its module is built for this kernel" "$module | grep -F '/extra/v4l2loopback/'" "$kernel"
    expect "nothing signs it" "[[ -z \$(modinfo -k \"\$1\" -F signer v4l2loopback) ]]" "$kernel"
    expect "it comes at each startup, with the settings of OBS Studio" \
        'grep -x v4l2loopback /usr/lib/modules-load.d/v4l2loopback.conf
        modprobe -n -v -S "$1" v4l2loopback | grep -F "exclusive_caps=1 card_label=\"OBS Virtual Camera\""' "$kernel"
    expect "no other kernel came" '[[ $(rpm -q kernel-core --qf "%{version}-%{release}.%{arch}") == "$1" ]]' "$kernel"
    expect "no kernel is locked" '[[ ! -s /etc/dnf/versionlock.toml ]] || refute grep -q kernel /etc/dnf/versionlock.toml'
    expect_removed
    expect_plan "state $camera" "done"

    # At its first start, akmods creates a key: nothing is signed with it before it builds again. Then
    # this key is enrolled, as for a driver.
    prepare "kmodgenca -a -f"
    expect_plan "state $camera" "done"
    prepare "/usr/libexec/pixodrome/pixodrome-local-key publish"
    enrol_local_key
    show_firmware 1
    expect "Secure Boot refuses this module" "[[ \$(/usr/libexec/pixodrome/pixodrome-camera missing) == 'signature of its module for the kernel $kernel' ]]"
    expect_plan "state $camera" parts-missing
    expect "the key changed since it was installed" "$lost"
    expect_plan "retained $obs $camera" "$obs $camera"
    run_again $camera
    last="${kernel%.x86_64}" expect_module_key "it is built again" /etc/pki/akmods/certs/public_key.der
    expect "Secure Boot accepts it" "/usr/libexec/pixodrome/pixodrome-signatures module '$kernel' v4l2loopback"
    expect_plan "state $camera" "done"

    # The build fails: OBS Studio does not need it.
    prepare "$headers; rpm -e kmod-v4l2loopback-$kernel; cp \$headers /root; echo '#error test' >> \$headers"
    expect_plan "state $camera" parts-missing
    run_again $camera
    expect_plan "state $camera" parts-missing
    expect "it is not tried at each plan" "refute $lost"
    expect "akmods says why" 'ls /var/cache/akmods/v4l2loopback/*-for-"$1".failed.log' "$kernel"
    prepare "$headers; cp /root/videodev2.h \$headers"
    run_again $camera
    expect_plan "state $camera" "done"

    # Another module needs akmods, then nothing else does.
    make_package akmod-other 1 1 "Requires: akmods"
    prepare "dnf install -y /root/rpms/akmod-other-*.rpm"
    uninstall $camera
    expect_camera_removed "$kernel"
    prepare "rpm -e akmod-other"
    run_again $camera
    expect_plan "state $camera" "done"
    expect "akmods is still said to have come with it" "[[ \$(dnf repoquery --installed --qf '%{reason}' akmods) == Dependency ]]"

    # Another package needs the camera: OBS Studio leaves without it.
    make_package needs-the-camera 1 1 "Requires: v4l2loopback"
    prepare "dnf install -y /root/rpms/needs-the-camera-*.rpm; touch /root/obs"
    local needed="runuser -u nobody -- /usr/libexec/pixodrome/pixodrome-camera needed"
    expect "without root, it is said first that the camera stays" "$needed"
    uninstall $obs
    expect_removed $library.{x86_64,i686}
    expect_plan "state $camera" "done"
    expect "and once OBS Studio has left" "$needed"
    prepare "rpm -e needs-the-camera; dnf install -y --setopt=install_weak_deps=False $library.{x86_64,i686}"
    expect "then that it does not" "refute $needed"
    uninstall $obs
    expect_camera_removed "$kernel" "${builders[@]}" $library.{x86_64,i686}
    expect "OBS Studio left last" "tail -n 1 /root/flatpak | grep '^uninstall .*com.obsproject.Studio$'; rm /root/obs"

    # What the driver "Protected Games" may remove is enough for it. The user keeps akmods: installing
    # it again would not be enough, as DNF then changes nothing.
    run_again $camera
    prepare "dnf mark user -y akmods"
    as_pixodrome nvidia-signed "/usr/libexec/pixodrome/pixodrome-camera remove" "$(field nvidia-signed removes)" ||
        fail "the driver cannot remove it"
    expect_camera_removed "$kernel"
    expect "dnf check finds no problem" "dnf check"
}
# Without OBS Studio, that a false Flatpak would bring.
apply_needs_of_camera() {
    local commands
    commands="$(ask commands terra)" || fail "no plan"
    as_pixodrome terra "$commands" || fail "the commands of terra failed"
    packages > "$work/before"
}
# The kernel of CachyOS has its own module, signed by its own key: only its settings come, then leave.
# shellcheck disable=SC2016
expect_camera_of_cachyos() {
    local camera=obs-virtual-camera choices=(--add obs-studio)
    expect_plan "state $camera" to-do
    packages > "$work/before"
    run_again $camera
    expect "nothing is installed for it" "refute rpm -q akmod-v4l2loopback; refute rpm -q v4l2loopback-akmod-modules"
    expect "its module comes with the kernel" '[[ $(modinfo -k "$1" -n v4l2loopback) == */kernel/* ]]' "$1"
    expect "it comes at each startup, with the settings of OBS Studio" \
        'grep -x v4l2loopback /etc/modules-load.d/pixodrome-camera.conf
        modprobe -n -v -S "$1" v4l2loopback | grep -F "exclusive_caps=1 card_label=\"OBS Virtual Camera\""' "$1"
    expect_plan "state $camera" "done"
    uninstall $camera
    expect_removed
    expect "neither its settings nor anything of it is left" 'refute compgen -G "/etc/mod*.d/pixodrome-camera.conf"
        modinfo -k "$1" v4l2loopback; [[ -e /etc/pki/akmods/certs/public_key.der ]]' "$1"
    expect_plan "state $camera" to-do
}
field() {
    python3 -I -c '
import sys, tomllib
entry = next(m for m in tomllib.load(open(sys.argv[1], "rb"))["modification"] if m["id"] == sys.argv[2])
value = entry[sys.argv[3]]
print(value if isinstance(value, str) else "\n".join(value))' "$here/modifications.toml" "$1" "$2"
}
uninstall() {
    as_pixodrome "$1" "$(field "$1" uninstall_commands)" "$(field "$1" uninstall_removes)" ||
        fail "the uninstallation of $1 failed"
    ok "$1 is uninstalled"
}
expect_camera_removed() {
    expect_removed {akmod-,}v4l2loopback.x86_64 v4l2loopback-akmod-modules.noarch "kmod-v4l2loopback-$1.x86_64" "${@:2}"
    # shellcheck disable=SC2016
    expect "no module is left" 'refute modinfo -k "$1" v4l2loopback' "$1"
}

# The unrar of Fedora has the same name but does not open an archive with a password. That
# of RPM Fusion is the real one, in an older version: it shows that updates come from Terra.
case_archive_formats() {
    local from_terra="[[ \$(rpm -q --qf '%{vendor}' unrar) == Terra ]]"
    start "$AMD"
    expect_plan "state archive-formats" to-do
    apply archive-formats
    expect_installed 7zip
    expect "a new unrar comes from Terra" "$from_terra"
    expect_plan "state archive-formats" "done"

    prepare "dnf remove -y unrar
        dnf install -y --from-repo=fedora unrar"
    expect_plan "state archive-formats" to-do
    apply archive-formats
    expect "the unrar of Fedora is replaced" "$from_terra"
    expect_plan "state archive-formats" "done"

    prepare "dnf remove -y unrar
        $(rpmfusion nonfree)
        dnf install -y --from-repo=rpmfusion-nonfree unrar
        dnf config-manager setopt rpmfusion-nonfree.enabled=0 rpmfusion-nonfree-updates.enabled=0"
    expect_plan "state archive-formats" "done"
    expect "a plain update takes the one of Terra" "dnf upgrade -y unrar && $from_terra"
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

# A Fedora machine has the memory settings that the ones of CachyOS replace.
case_cachyos_settings() {
    start "$AMD"
    use_installed_kernel
    prepare "dnf install -y zram-generator-defaults systemd-oomd-defaults"
    choices=(--add cachyos-settings)
    expect_plan "state cachyos-settings" to-do
    apply cachyos-settings
    expect_installed cachyos-settings
    expect_removed zram-generator-defaults.noarch systemd-oomd-defaults.noarch
    # shellcheck disable=SC2016
    expect "the files needed to start are rebuilt" 'test -s "/boot/initramfs-$(uname -r).img" || test -s "/lib/modules/$(uname -r)/initrd"'
    expect_plan "state cachyos-settings" "done"
}

# Flathub alone among the sources that Fedora suggests, on a new machine, then on one
# where all of them were turned on.
case_flathub() {
    local flathub=third-party-repositories
    local enabled="dnf -q repo list --enabled | awk 'NR > 1 { print \$1 }' | sort > /tmp/enabled"
    local cut="$enabled; refute grep -E 'rpmfusion-nonfree-(nvidia-driver|steam)' /tmp/enabled"
    local remote="flatpak remotes --system --columns=name,filter | grep -xP 'flathub\t-'"
    start "$AMD"
    prepare "dnf install -y --setopt=install_weak_deps=False flatpak fedora-flathub-remote"
    expect "the repositories of RPM Fusion are absent" "refute eval 'dnf repo list --all | grep rpmfusion'"
    expect_plan "state $flathub" to-do
    apply $flathub
    expect "Flathub is there, whole" "$remote"
    expect_plan "state $flathub" "done"

    # What Fedora leaves if its suggestions are declined: Flathub, but turned off.
    prepare "flatpak remote-delete --system --force flathub
        dnf install -y fedora-workstation-repositories
        fedora-third-party disable
        flatpak remotes --system --show-disabled --columns=name,options | grep -P 'flathub\t.*disabled'"
    expect_plan "state $flathub" to-do
    prepare "$enabled; cp /tmp/enabled /root/enabled"
    apply $flathub
    expect "Flathub is there, whole" "$remote"
    expect "no repository is turned on nor off" "$enabled; cmp /tmp/enabled /root/enabled"
    expect_plan "state $flathub" "done"

    prepare "fedora-third-party enable; $enabled; grep -x google-chrome /tmp/enabled
        [[ \$(grep -cE 'rpmfusion-nonfree-(nvidia-driver|steam)' /tmp/enabled) == 2 ]]
        grep -v rpmfusion-nonfree- /tmp/enabled > /root/enabled"
    expect "Flathub is already there" "$remote"
    expect_plan "state $flathub" to-do
    apply $flathub
    expect "both repositories of RPM Fusion are off" "$cut"
    expect "the others stay on" "cmp /tmp/enabled /root/enabled"
    [[ $version != 44 ]] || expect "PyCharm too" "grep PyCharm /tmp/enabled"
    expect_plan "state $flathub" "done"

    prepare "dnf config-manager setopt rpmfusion-nonfree-steam.enabled=1"
    expect_plan "state $flathub" to-do
    apply $flathub
    expect "both repositories of RPM Fusion are off" "$cut"
    expect "a user without rights gets the same answer" \
        "useradd someone; su someone -c 'dnf -q repo list --enabled' | grep google-chrome"
    run_again $flathub
    expect_plan "state $flathub" "done"
}
