#!/usr/bin/bash
# Virtual machines to try Pixodrome by hand, on real sessions of Fedora 44 and 45,
# with GNOME and KDE. The steps are in documentations/essai-machine-virtuelle.md.
#
#   machine.sh install VERSION DESKTOP      a clean Fedora, without any question
#   machine.sh update VERSION DESKTOP       updates the clean one; install does it
#   machine.sh start MACHINE [--hidden]     opens it, created from the clean one
#   machine.sh pixodrome MACHINE [RPM]      installs this RPM, default: the last built
#   machine.sh card MACHINE amd|nvidia      shows a false graphics card, until restart
#   machine.sh ssh MACHINE [COMMAND]        as the user; root@MACHINE for root
#   machine.sh screenshot MACHINE FILE.png
#   machine.sh reset MACHINE                forgets all that was done in it
#   machine.sh list
#   machine.sh delete                       deletes all the machines
#
#   VERSION 44|45     DESKTOP gnome|kde
#   MACHINE VERSION-DESKTOP-FIRMWARE, for example 45-gnome-secure-boot
#   FIRMWARE secure-boot: turned on, with the keys of Microsoft
#            setup-mode: without any key, as after they are erased in the firmware
#            off: a firmware without Secure Boot
#
# The user is "test", with the password "pixodrome". The files are in
# PIXODROME_VM_DIRECTORY (default: ~/.cache/pixodrome-vm): about 10 GB for each clean
# Fedora, and as much for each machine once Pixodrome is applied. Nothing is
# installed on this computer, and nothing here needs root. The machines reach the
# network, and only this computer reaches them, by SSH.
set -euo pipefail
here="$(cd "$(dirname "$0")/../.." && pwd)"
directory="${PIXODROME_VM_DIRECTORY:-${XDG_CACHE_HOME:-$HOME/.cache}/pixodrome-vm}"
firmware=/usr/share/edk2/ovmf
password=pixodrome

die() { echo "machine.sh: $*" >&2; exit 1; }
usage() { sed -n '2,/^set /{/^set /d;s/^# \{0,1\}//;p}' "$0"; exit 2; }

parse() {
    [[ ${1:-} =~ ^(44|45)-(gnome|kde)-(secure-boot|setup-mode|off)$ ]] || die "not a machine: ${1:-}"
    machine="$1" version="${BASH_REMATCH[1]}" desktop="${BASH_REMATCH[2]}"
    local mode="${BASH_REMATCH[3]}" number=0
    [[ $desktop == gnome ]] || number=3
    case $mode in setup-mode) number=$((number + 1)) ;; off) number=$((number + 2)) ;; esac
    port="22$version$number"
    code=OVMF_CODE_4M.secboot.qcow2 keys=OVMF_VARS_4M.qcow2
    case $mode in secure-boot) keys=OVMF_VARS_4M.secboot.qcow2 ;; off) code=OVMF_CODE_4M.qcow2 ;; esac
    base="$directory/base/$version-$desktop.qcow2"
    files="$directory/machines/$machine"
}
is_running() { [[ -S $files/monitor ]] && monitor "info status" > /dev/null 2>&1; }
monitor() { python3 -I - "$files/monitor" "$1" <<'END'
import socket, sys
s = socket.socket(socket.AF_UNIX)
s.settimeout(10)
s.connect(sys.argv[1])
def answer():
    text = b""
    while not text.endswith(b"(qemu) "):
        part = s.recv(4096)
        if not part:
            break
        text += part
    return text
answer()
s.sendall(sys.argv[2].encode() + b"\n")
print(answer().decode(errors="replace"))
END
}

# Common to the installation and to the machines.
hardware() {
    qemu=(qemu-system-x86_64 -name "$1" -machine "q35,smm=on,accel=kvm" -cpu host
        -global "driver=cfi.pflash01,property=secure,value=on"
        -drive "if=pflash,unit=0,format=qcow2,readonly=on,file=$firmware/$code"
        -drive "if=pflash,unit=1,format=qcow2,file=$2"
        -drive "if=virtio,format=qcow2,discard=unmap,file=$3"
        -device virtio-rng-pci -m "$4" -smp 6)
}

# Asks for nothing: the same groups of packages as the live images, up to date.
kickstart() {
    local group layout
    group="@^workstation-product-environment"
    [[ $desktop == gnome ]] || group="@^kde-desktop-environment"
    # The keyboard of this computer, as QEMU sends the keys and not the letters.
    layout="$(localectl status | awk '/X11 Layout/ {l=$3} /X11 Variant/ {v=$3} END {if (l == "") l="us"; print v == "" ? l : l " (" v ")"}')"
    cat <<END
text
lang ${LANG:-en_US.UTF-8}
keyboard --xlayouts='$layout'
timezone $(timedatectl show --property=Timezone --value) --utc
network --bootproto=dhcp --hostname=pixodrome-$version-$desktop
url --metalink=https://mirrors.fedoraproject.org/metalink?repo=fedora-$version&arch=x86_64
repo --name=updates --metalink=https://mirrors.fedoraproject.org/metalink?repo=updates-released-f$version&arch=x86_64
zerombr
clearpart --all --initlabel --disklabel=gpt
autopart --type=btrfs
rootpw --lock
user --name=test --gecos="Test" --groups=wheel --password=$password --plaintext
sshkey --username=test "$(< "$directory/key.pub")"
sshkey --username=root "$(< "$directory/key.pub")"
services --enabled=sshd
firstboot --disable
xconfig --startxonboot
poweroff
%packages
$group
openssh-server
%end
%post
install -d -o test -g test -m 700 /home/test/.config
echo yes > /home/test/.config/gnome-initial-setup-done
chown test:test /home/test/.config/gnome-initial-setup-done
restorecon -R /home/test
%end
END
}

# The installer of Fedora: from a mirror, with the checksums of the main server.
installer() {
    local release="pub/fedora/linux/releases/$version/Everything/x86_64/os" file path
    mkdir -p "$images"
    exec {lock}> "$images/lock"
    flock "$lock" # two installations share it
    curl -fsS -o "$images/.treeinfo" "https://dl.fedoraproject.org/$release/.treeinfo"
    for path in images/pxeboot/vmlinuz images/pxeboot/initrd.img images/install.img; do
        file="$images/${path##*/}"
        is_whole "$path" "$file" && continue
        echo "Downloading $path of Fedora $version"
        curl -fsSL --retry 3 -o "$file" "https://download.fedoraproject.org/$release/$path"
        is_whole "$path" "$file" || die "$file is damaged"
    done
    exec {lock}>&-
}
is_whole() {
    [[ -e $2 ]] && grep -qxF "$1 = sha256:$(sha256sum "$2" | cut -d' ' -f1)" "$images/.treeinfo"
}

install_fedora() {
    [[ ${1:-} =~ ^4[45]$ && ${2:-} =~ ^(gnome|kde)$ ]] || usage
    parse "$1-$2-setup-mode"
    [[ ! -e $base ]] || die "$base is already there"
    local work="$directory/install-$version-$desktop" images="$directory/images/$version"
    mkdir -p "$directory/base" "$work"
    chmod 700 "$directory"
    # Without copy on write, which is slow for the disk of a machine on Btrfs.
    chattr +C "$directory/base" "$work" 2> /dev/null || true
    [[ -e $directory/key ]] || ssh-keygen -q -t ed25519 -N "" -C pixodrome-vm -f "$directory/key"
    installer
    kickstart > "$work/ks.cfg"
    xorriso -as mkisofs -quiet -V PIXODROME -o "$work/installer.iso" -graft-points \
        "ks.cfg=$work/ks.cfg" ".treeinfo=$images/.treeinfo" \
        "images/install.img=$images/install.img" 2> /dev/null
    qemu-img create -q -f qcow2 "$work/disk.qcow2" 60G
    cp "$firmware/$keys" "$work/keys.qcow2"
    echo "Installing Fedora $version $desktop: follow it in $work/log"
    hardware "install-$version-$desktop" "$work/keys.qcow2" "$work/disk.qcow2" 4G
    timeout 3600 "${qemu[@]}" -display none -serial "file:$work/log" -monitor none -no-reboot \
        -nic user,model=virtio-net-pci -cdrom "$work/installer.iso" \
        -kernel "$images/vmlinuz" -initrd "$images/initrd.img" \
        -append "inst.stage2=hd:LABEL=PIXODROME inst.ks=hd:LABEL=PIXODROME:/ks.cfg inst.text inst.cmdline console=ttyS0" \
        || die "the installation failed: see $work/log"
    [[ $(qemu-img info --output=json "$work/disk.qcow2" | python3 -I -c 'import json, sys; print(json.load(sys.stdin)["actual-size"] >> 30)') -ge 3 ]] \
        || die "the installation is not complete: see $work/log"
    mv "$work/disk.qcow2" "$base"
    rm -rf "$work"
    update "$@"
}

# The installer leaves the updates out. They come once Fedora runs, as for a user.
update() {
    [[ ${1:-} =~ ^4[45]$ && ${2:-} =~ ^(gnome|kde)$ ]] || usage
    parse "$1-$2-off"
    [[ -e $base ]] || die "first: machine.sh install $version $desktop"
    [[ -z $(find "$directory/machines" -mindepth 1 -maxdepth 1 -name "$version-$desktop-*" 2> /dev/null) ]] \
        || die "first reset the machines $version-$desktop-*: they depend on it"
    local process
    files="$directory/update-$version-$desktop"
    mkdir -p "$files"
    chmod 644 "$base"
    cp "$firmware/$keys" "$files/keys.qcow2"
    hardware "update-$version-$desktop" "$files/keys.qcow2" "$base" 4G
    echo "Updating Fedora $version $desktop"
    timeout 3600 "${qemu[@]}" -display none -monitor none \
        -nic "user,model=virtio-net-pci,hostfwd=tcp:127.0.0.1:$port-:22" > "$files/log" 2>&1 < /dev/null &
    process=$!
    for _ in {1..60}; do
        ! timeout 10 "$0" ssh "root@$machine" true || break
        kill -0 "$process" 2> /dev/null || die "it does not start: $(< "$files/log")"
        sleep 3
    done
    # Again later if the mirrors are being synchronised.
    remote root "for i in 1 2 3 4; do dnf upgrade -y --refresh && exit; sleep 60; done; exit 1" >> "$files/log" 2>&1 || {
        kill "$process"
        die "the update failed: see $files/log"
    }
    # The welcome of Plasma would ask for a user, who is already there.
    remote root "touch /etc/plasma-setup-done; dnf clean packages; systemctl poweroff" >> "$files/log" 2>&1 || true
    wait "$process"
    chmod 444 "$base"
    rm -rf "$files"
    echo "Fedora $version $desktop is ready"
}

start() {
    parse "${1:-}"
    [[ -e $base ]] || die "first: machine.sh install $version $desktop"
    ! is_running || die "$machine is already running"
    if [[ ! -e $files/disk.qcow2 ]]; then
        mkdir -p "$files"
        chattr +C "$files" 2> /dev/null || true
        cp "$firmware/$keys" "$files/keys.qcow2"
        qemu-img create -q -f qcow2 -F qcow2 -b "$base" "$files/disk.qcow2"
    fi
    local display=(-display "gtk,zoom-to-fit=on")
    [[ ${2:-} != --hidden ]] || display=(-display none)
    hardware "$machine" "$files/keys.qcow2" "$files/disk.qcow2" 6G
    rm -f "$files/monitor"
    setsid "${qemu[@]}" "${display[@]}" -device virtio-vga,xres=1280,yres=800 \
        -device qemu-xhci -device usb-tablet \
        -nic "user,model=virtio-net-pci,hostfwd=tcp:127.0.0.1:$port-:22" \
        -monitor "unix:$files/monitor,server=on,wait=off" > "$files/log" 2>&1 < /dev/null &
    sleep 2
    is_running || die "it does not start: $(< "$files/log")"
    echo "$machine is running. User test, password $password"
}

# As the user, or as root with root@MACHINE.
connect() {
    local user=test target="${1:-}"
    shift
    [[ $target != root@* ]] || { user=root; target="${target#root@}"; }
    parse "$target"
    remote "$user" "$@"
}
remote() {
    local user="$1"
    shift
    # The key of the machine changes with each new one: it is on this computer.
    ssh -q -i "$directory/key" -o IdentitiesOnly=yes -o StrictHostKeyChecking=no \
        -o UserKnownHostsFile=/dev/null -o ConnectTimeout=5 \
        -o ServerAliveInterval=15 -o ServerAliveCountMax=8 -p "$port" "$user@127.0.0.1" "$@"
}

pixodrome() {
    parse "${1:-}"
    local rpm="${2:-}"
    [[ $rpm ]] || rpm="$(find "$here/target/rpm" -name 'pixodrome-*.rpm' -printf '%T@ %p\n' | sort -n | tail -n 1 | cut -d' ' -f2-)"
    [[ -r $rpm ]] || die "no RPM: first run packaging/build-rpm.sh"
    connect "root@$machine" "cat > /root/pixodrome.rpm" < "$rpm"
    connect "root@$machine" "dnf install -y /root/pixodrome.rpm && rpm -q pixodrome"
}

# Pixodrome reads the cards in /sys: this one is only there, and has no driver.
card() {
    parse "${1:-}"
    local vendor device
    case ${2:-} in
        amd) vendor=0x1002 device=0x73bf ;;
        nvidia) vendor=0x10de device=0x2684 ;;
        *) usage ;;
    esac
    connect "root@$machine" bash -euo pipefail -s "$vendor" "$device" <<'END'
devices=/sys/bus/pci/devices false=/run/pixodrome-false-card
mountpoint -q $devices && umount $devices
rm -rf $false
mkdir -p $false/ff:00.0
for path in $devices/*; do ln -s "$(readlink -f "$path")" "$false/${path##*/}"; done
mv $false/ff:00.0 $false/0000:ff:00.0
echo "$1" > $false/0000:ff:00.0/vendor
echo "$2" > $false/0000:ff:00.0/device
echo 0x030000 > $false/0000:ff:00.0/class
chcon -R -t sysfs_t $false
mount --bind $false $devices
echo "This card is there until the restart: $1 $2"
END
}

screenshot() {
    parse "${1:-}"
    [[ ${2:-} ]] || usage
    monitor "screendump $(realpath "$2") -f png" > /dev/null
}

reset() {
    parse "${1:-}"
    ! is_running || die "first turn $machine off"
    rm -rf "$files"
    echo "$machine is forgotten: start creates it again"
}

list() {
    local path state
    for path in "$directory"/base/*.qcow2; do
        [[ ! -e $path ]] || echo "clean    $(du -h "$path" | cut -f1)  $(basename "$path" .qcow2)"
    done
    for path in "$directory"/machines/*/; do
        [[ -d $path ]] || continue
        parse "$(basename "$path")"
        state=off
        ! is_running || state=running
        echo "$state  $(du -sh "$path" | cut -f1)  $machine"
    done
}

delete() {
    local path
    for path in "$directory"/machines/*/; do
        [[ -d $path ]] || continue
        parse "$(basename "$path")"
        ! is_running || die "first turn $machine off"
    done
    rm -rf "${directory:?}"/{base,machines,images,key,key.pub} "$directory"/install-*
    rmdir "$directory" 2> /dev/null || true
}

action="${1:-}"
[[ $# -eq 0 ]] || shift
case $action in
    install) install_fedora "$@" ;;
    ssh) connect "$@" ;;
    update | start | pixodrome | card | screenshot | reset | list | delete) "$action" "$@" ;;
    *) usage ;;
esac
