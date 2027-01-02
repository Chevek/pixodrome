#!/usr/bin/bash
# Virtual machines to try Pixodrome by hand, on real sessions of Fedora 44 and 45,
# with GNOME and KDE. How to use them: tests/vm/README.md.
#
#   machine.sh install VERSION DESKTOP      a clean Fedora, without any question
#   machine.sh update VERSION DESKTOP       updates the clean one; install does it
#   machine.sh start MACHINE [--hidden] [--no-tpm] [--no-iommu] [--low-memory]
#                                           opens it, created from the clean one
#   machine.sh pixodrome MACHINE [RPM]      installs this RPM, default: the last built
#   machine.sh card MACHINE CARD            shows a false graphics card, until restart
#   machine.sh ssh MACHINE [COMMAND]        as the user; root@MACHINE for root
#   machine.sh screenshot MACHINE FILE.png
#   machine.sh type MACHINE TEXT            types it in the window; $'\n' is Enter
#   machine.sh key MACHINE KEY...           presses keys: ret, tab, ctrl-c, alt-f2...
#   machine.sh click MACHINE X Y            presses the left button there, as in a screenshot
#   machine.sh wait MACHINE                 until its login screen, after start or a restart
#   machine.sh login MACHINE                waits for it, then opens the session of the user
#   machine.sh terminal MACHINE COMMAND     in a terminal of the open session: shows here what
#                                           it writes, and ends with its code
#   machine.sh terminal-open MACHINE COMMAND    the same, without waiting for its end: to answer
#                                           what it asks, by "type"
#   machine.sh terminal-read MACHINE [TEXT [SECONDS]]
#                                           shows what it has written since the last
#                                           "terminal-read", once this extended regexp (of
#                                           Python) is in it, 60 s at most. Its end writes
#                                           "ended with code N"
#   machine.sh ssh-open MACHINE             opens a real terminal by SSH, as the user, kept here
#   machine.sh ssh-type MACHINE TEXT        types it there; $'\n' is Enter
#   machine.sh ssh-read MACHINE [TEXT [SECONDS]]
#                                           shows it, once this extended regexp is on its
#                                           screen, 60 s at most. One that a restart has
#                                           closed can still be read
#   machine.sh boot MACHINE [ID [SECONDS]]  the ID of its present start; with an ID, waits for
#                                           another one, 120 s at most
#   machine.sh mok MACHINE CODE             waits for the blue MOK screen, 120 s at most, then
#                                           chooses "Enroll MOK" and restarts
#   machine.sh age MACHINE                  makes updates wait, with one of the kernel: the kernel and
#                                           a few packages become those of the day Fedora came out
#   machine.sh local-repository MACHINE     installs pixodrome-one, -two and -three from a repository in
#                                           the machine. There, as root, "publish pixodrome-one" brings
#                                           an update of it; that of -three fails as long as /fails exists
#   machine.sh secure-boot MACHINE on|off   turns it on or off in the settings of the firmware, and
#                                           restarts. Closes what is open
#   machine.sh selinux MACHINE              what SELinux refused since the start
#   machine.sh reset MACHINE                forgets all that was done in it
#   machine.sh list
#   machine.sh delete                       deletes all the machines
#
#   VERSION 44|45     DESKTOP gnome|kde
#   MACHINE VERSION-DESKTOP-FIRMWARE, for example 45-gnome-secure-boot
#   FIRMWARE secure-boot: turned on, with the keys of Microsoft
#            setup-mode: without any key, as after they are erased in the firmware
#            off: a firmware without Secure Boot
#   CARD amd|nvidia|nvidia-580|intel: the two of NVIDIA for the current driver and the series 580.
#        That of Intel alone makes Pixodrome propose the software that needs a card to compute
#
# The user is "test", with the password "pixodrome". The files are in
# PIXODROME_VM_DIRECTORY (default: ~/.cache/pixodrome-vm): about 10 GB for each clean
# Fedora, and as much for each machine once Pixodrome is applied. Nothing is
# installed on this computer, and nothing here needs root. The machines reach the
# network, and only this computer reaches them, by SSH.
#
# Each machine has a TPM 2.0, from swtpm, and an IOMMU of the brand of this processor:
# Easy Anti-Cheat asks for both. --no-tpm and --no-iommu leave one out until the machine is
# turned off. The TPM keeps its content between two starts, and "reset" forgets it.
#
# A machine may take 6 GB of memory. None starts with less than 8 GB available, once the
# machines that already run have taken all of theirs: --low-memory starts it all the same.
#
# "key" takes the names of QEMU, which are places on a US keyboard: on a French one,
# ctrl-q presses Ctrl+A. "type" finds the keys of each character by itself.
set -euo pipefail
here="$(cd "$(dirname "$0")/../.." && pwd)"
directory="${PIXODROME_VM_DIRECTORY:-${XDG_CACHE_HOME:-$HOME/.cache}/pixodrome-vm}"
firmware="${PIXODROME_VM_FIRMWARE:-/usr/share/edk2/ovmf}"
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
# Gives these commands to QEMU, one after the other.
monitor() { python3 -I - "$files/monitor" "$@" <<'END'
import re, socket, sys, time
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
for command in sys.argv[2:]:
    s.sendall(command.encode() + b"\n")
    text = answer().decode(errors="replace")
    error = re.search("^(unknown|invalid|Error).*", text, re.MULTILINE)
    if error:
        sys.exit(f"QEMU: {error[0].strip()}")
    print(text)
    if command.startswith("sendkey"):
        time.sleep(0.09)  # else the system in the machine loses some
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
    # "null" never answers systemd: the settings of the installer, still there, cannot hang it.
    timeout 3600 "${qemu[@]}" -display none -monitor none -serial null \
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
    start_as_installed_by_hand >> "$files/log" 2>&1 || {
        kill "$process"
        die "its start cannot be set: see $files/log"
    }
    # The welcome of Plasma would ask for a user, who is already there.
    remote root "touch /etc/plasma-setup-done; dnf clean packages; systemctl poweroff" >> "$files/log" 2>&1 || true
    wait "$process"
    chmod 444 "$base"
    rm -rf "$files"
    echo "Fedora $version $desktop is ready"
}

# As the live image installs Fedora: with "rhgb quiet", and without the console=ttyS0 that the
# installer keeps from its own start, for GRUB too. Otherwise, Plymouth reads a terminal that
# systemd questions, and sometimes waits without end for an answer that systemd has already
# read. Nothing empties the console any more, and the whole start hangs:
# https://gitlab.freedesktop.org/plymouth/plymouth/-/merge_requests/523
start_as_installed_by_hand() {
    remote root bash -euo pipefail -s <<'END'
grubby --update-kernel=ALL --remove-args=console=ttyS0 --args="rhgb quiet"
sed -i -e '/^GRUB_SERIAL_COMMAND=/d' -e 's/^GRUB_TERMINAL=.*/GRUB_TERMINAL_OUTPUT="console"/' /etc/default/grub
grub2-mkconfig -o /boot/grub2/grub.cfg
if grep -rE 'ttyS0|^(serial|terminal_.*serial)' /etc/default/grub /etc/kernel/cmdline /boot/loader/entries /boot/grub2/grub.cfg; then exit 1; fi
grep -q 'rhgb quiet' /etc/kernel/cmdline
# The one of the rescue kernel too.
for entry in /boot/loader/entries/*.conf; do grep -q '^options .*rhgb quiet' "$entry"; done
END
}

# A TPM 2.0, which the firmware measures into as on a real computer. Its state stays with
# the machine, and it stops when QEMU does.
start_tpm() {
    mkdir -p "$files/tpm"
    swtpm socket --tpm2 --tpmstate "dir=$files/tpm" --pid "file=$files/tpm/pid" --daemon \
        --ctrl "type=unixio,path=$files/tpm/socket,terminate" --log "file=$files/tpm/log,truncate" \
        || die "the TPM does not start: is swtpm installed? --no-tpm does without it"
}

# The IOMMU that goes with this processor, which the machine also has. Without dma-remap, the
# kernel of Fedora does not start: the disk controller is refused its own memory.
iommu() {
    if grep -q AuthenticAMD /proc/cpuinfo; then echo amd-iommu,dma-remap=on; else echo intel-iommu; fi
}

# In MB: what is available, less what the running machines have not taken yet. One that has
# just started uses little, and several at once would seem to fit.
# PIXODROME_MEMINFO: another file for the memory, for tests/vm-machine.sh.
free_memory() {
    local free pid size used
    free="$(awk '$1 == "MemAvailable:" { print int($2 / 1024) }' "${PIXODROME_MEMINFO:-/proc/meminfo}")"
    for pid in $(pgrep -x -U "$UID" qemu-system-x86); do
        size="$(tr '\0' '\n' < "/proc/$pid/cmdline" | awk -v ours="$directory/" '
            index($0, ours) { found = 1 } last == "-m" { size = int($0) * 1024 } { last = $0 }
            END { if (found) print size }')" 2> /dev/null || continue
        used="$(awk '$1 == "VmRSS:" { print int($2 / 1024) }' "/proc/$pid/status" 2> /dev/null)" || continue
        [[ -z $size || -z $used ]] || ((used >= size)) || free=$((free - size + used))
    done
    echo "$free"
}

start() {
    parse "${1:-}"
    shift
    local display=(-display "gtk,zoom-to-fit=on") tpm=yes iommu=yes enough=8192 free option
    for option; do
        case $option in
            --hidden) display=(-display none) ;;
            --no-tpm) tpm=no ;;
            --no-iommu) iommu=no ;;
            --low-memory) enough=0 ;;
            *) usage ;;
        esac
    done
    [[ -e $base ]] || die "first: machine.sh install $version $desktop"
    ! is_running || die "$machine is already running"
    free="$(free_memory)"
    [[ $enough == 0 || $free -ge $enough ]] || die "too little memory to start $machine: $free MB available once" \
        "the running machines have taken theirs, $enough needed. Turn one off, or use --low-memory"
    if [[ ! -e $files/disk.qcow2 ]]; then
        mkdir -p "$files"
        chattr +C "$files" 2> /dev/null || true
        cp "$firmware/$keys" "$files/keys.qcow2"
        qemu-img create -q -f qcow2 -F qcow2 -b "$base" "$files/disk.qcow2"
    fi
    hardware "$machine" "$files/keys.qcow2" "$files/disk.qcow2" 6G
    [[ $iommu == no ]] || qemu+=(-device "$(iommu)")
    if [[ $tpm == yes ]]; then
        start_tpm
        # shellcheck disable=SC2054  # the commas are for QEMU
        qemu+=(-chardev "socket,id=tpm,path=$files/tpm/socket"
            -tpmdev emulator,id=tpm0,chardev=tpm -device tpm-crb,tpmdev=tpm0)
    fi
    rm -f "$files/monitor" "$files/qmp"
    setsid "${qemu[@]}" "${display[@]}" -device virtio-vga,xres=1280,yres=800 \
        -device qemu-xhci -device usb-tablet \
        -nic "user,model=virtio-net-pci,hostfwd=tcp:127.0.0.1:$port-:22" \
        -monitor "unix:$files/monitor,server=on,wait=off" \
        -qmp "unix:$files/qmp,server=on,wait=off" > "$files/log" 2>&1 < /dev/null &
    sleep 2
    if ! is_running; then
        # The TPM would wait for QEMU without end.
        [[ $tpm == no || ! -e $files/tpm/pid ]] || kill "$(< "$files/tpm/pid")" 2> /dev/null || true
        die "it does not start: $(< "$files/log")"
    fi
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
    [[ $rpm ]] || rpm="$(find "$here/target/rpm" -name 'pixodrome-[0-9]*.rpm' -printf '%T@ %p\n' | sort -n | tail -n 1 | cut -d' ' -f2-)"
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
        nvidia-580) vendor=0x10de device=0x1b81 ;;
        intel) vendor=0x8086 device=0x56a0 ;;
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

key() {
    parse "${1:-}"
    shift
    [[ $# -gt 0 ]] || usage
    is_running || die "$machine is not running"
    monitor "${@/#/sendkey }" > /dev/null
}

# On the tablet of the machine: nothing is needed in it, and the login screen answers too.
click() {
    parse "${1:-}"
    [[ $# -eq 3 && $2 =~ ^[0-9]+$ && $3 =~ ^[0-9]+$ ]] || usage
    is_running || die "$machine is not running"
    # Its first line gives the size of the screen.
    monitor "screendump $files/screen.ppm" > /dev/null
    python3 -I - "$files/qmp" "$files/screen.ppm" "$2" "$3" <<'END' || die "nothing was pressed"
import json, socket, sys, time
path, screen, *place = sys.argv[1:]
size = [int(n) for n in open(screen, "rb").read(64).split()[1:3]]
place = [int(n) for n in place]
if any(at >= length for at, length in zip(place, size)):
    sys.exit(f"outside of the screen, which has {size[0]} x {size[1]} points")
s = socket.socket(socket.AF_UNIX)
s.settimeout(10)
s.connect(path)
lines = s.makefile()
lines.readline()  # its greeting
def ask(command, **arguments):
    s.sendall(json.dumps({"execute": command, "arguments": arguments}).encode() + b"\n")
    while "return" not in (answer := json.loads(lines.readline())):  # events may come first
        if "error" in answer:
            sys.exit(f"QEMU: {answer['error']['desc']}")
def move(*to):
    ask("input-send-event", events=[
        {"type": "abs", "data": {"axis": axis, "value": round(at * 32767 / (length - 1))}}
        for axis, at, length in zip("xy", to, size)])
    time.sleep(0.2)
def button(down):
    ask("input-send-event", events=[{"type": "btn", "data": {"button": "left", "down": down}}])
    time.sleep(0.1)
ask("qmp_capabilities")
move(max(place[0] - 3, 0), place[1])  # some windows only see a pointer that moves
move(*place)
button(True)
button(False)
END
    rm -f "$files/screen.ppm"
}

# Asks this in the machine every 2 s, for this number of seconds.
wait_for() {
    local end=$((SECONDS + $1)) user="$2"
    shift 2
    until timeout 10 "$0" ssh "$user$machine" "$@" > /dev/null 2>&1; do
        ((SECONDS < end)) || return 1
        sleep 2
    done
}
has_session() { wait_for "$1" "" 'systemctl --user show-environment | grep -q ^WAYLAND_DISPLAY='; }

wait_login() {
    parse "${1:-}"
    is_running || die "$machine is not running"
    # shellcheck disable=SC2016  # for the machine
    wait_for 300 root@ '[[ $(systemctl is-system-running) != stopping ]] && systemctl is-active display-manager' ||
        die "no login screen after 5 minutes: look at a screenshot"
}

login() {
    wait_login "$@"
    ! has_session 0 || { echo "the session is already open"; return; }
    for _ in 1 2 3; do
        sleep 4 # the screen comes a little after its service
        # Chooses the only user under GNOME, wakes the screen under KDE.
        if [[ $desktop == gnome ]]; then key "$machine" ret; else key "$machine" shift; fi
        sleep 2
        type_text "$machine" "$password"$'\n'
        if has_session 20; then
            # What the desktop opens by itself would take the keys meant for a window: the welcome
            # of KDE in a new machine, and the overview of GNOME each time.
            wait_for 60 "" systemctl --user is-active graphical-session.target || true
            if [[ $desktop == kde ]]; then sleep 8; else sleep 4; key "$machine" esc esc; fi
            return
        fi
        key "$machine" esc
    done
    die "the session does not open: look at a screenshot"
}

# Not by SSH alone, which is another trial: Pixodrome would not be in this desktop, and pkexec
# would ask for the password in the terminal.
terminal_open() {
    parse "${1:-}"
    [[ ${2:-} && $# -eq 2 ]] || usage
    has_session 0 || die "no session is open: machine.sh login $machine"
    remote test 'rm -rf ~/.trial; mkdir ~/.trial; cat > ~/.trial/command' <<< "$2"
    remote test 'cat > ~/.trial/run.py' <<'END'
# Keeps what the command writes, without taking its terminal away.
import os, pty, shutil
os.chdir(os.path.expanduser("~"))
with open(".trial/pid", "w") as pid:
    pid.write(str(os.getpid()))
columns, lines = shutil.get_terminal_size()
with open(".trial/output", "wb", 0) as output:
    def read(source):
        data = os.read(source, 4096)
        output.write(data)
        return data
    status = pty.spawn(["bash", "-c", f"stty cols {columns} rows {lines}; exec bash ~/.trial/command"], read)
with open(".trial/code.new", "w") as code:
    code.write(str(os.waitstatus_to_exitcode(status)))
os.rename(".trial/code.new", ".trial/code")
END
    remote test bash -s "$desktop" <<'END'
run='python3 -I ~/.trial/run.py; exec bash'
if [[ $1 == gnome ]]; then window=(ptyxis --new-window --maximize -- bash -c "$run"); else window=(konsole -e bash -c "$run"); fi
systemd-run --user --quiet --collect "${window[@]}"
for _ in {1..100}; do [[ ! -e ~/.trial/output ]] || break; sleep 0.2; done
[[ -e ~/.trial/output ]] || { echo "the terminal does not open" >&2; exit 1; }
END
}

terminal() {
    terminal_open "$@"
    remote test bash -s <<'END'
tail -n +1 -f ~/.trial/output & tail=$!
while kill -0 "$(< ~/.trial/pid)" 2> /dev/null; do sleep 0.5; done
sleep 1.5
kill $tail
[[ -e ~/.trial/code ]] || { echo "the terminal was closed before the end" >&2; exit 1; }
exit "$(< ~/.trial/code)"
END
}

# What was already shown is never searched again: an answer typed since then would otherwise be
# taken for the one to the question before.
terminal_read() {
    parse "${1:-}"
    [[ $# -le 3 && ${3:-60} =~ ^[0-9]+$ ]] || usage
    remote test "python3 -I - $(printf '%q ' "${2:-}" "${3:-60}")" <<'END' || exit 1
import os, re, sys, time
wanted, seconds = re.compile(sys.argv[1], re.M), int(sys.argv[2])
os.chdir(os.path.expanduser("~"))
if not os.path.exists(".trial/output"):
    sys.exit("first: machine.sh terminal-open")
try:
    shown = int(open(".trial/shown").read())
except FileNotFoundError:
    shown = 0

def is_running():
    try:
        os.kill(int(open(".trial/pid").read()), 0)
        return True
    except ProcessLookupError:
        return False

def written(ended):
    with open(".trial/output", "rb") as output:
        output.seek(shown)
        data = output.read()
    text = data.decode(errors="replace")
    text = re.sub(r"\x1b(\[[0-?]*[ -/]*[@-~]|\][^\x07\x1b]*(\x07|\x1b\\)|[@-Z\\^_=>]|[()].)", "", text)
    # A progress bar writes its line again and again: the last time counts.
    text = "\n".join(line.rstrip("\r").rpartition("\r")[2].rstrip() for line in text.split("\n"))
    if ended:
        code = open(".trial/code").read() if os.path.exists(".trial/code") else "unknown: the terminal was closed"
        text = f"{text.rstrip()}\nended with code {code}"
    return shown + len(data), text.strip("\n")

end = time.monotonic() + seconds
while True:
    # In this order: what it writes just before its end is not missed.
    ended = not is_running()
    place, text = written(ended)
    found = wanted.search(text)
    if found or ended or time.monotonic() >= end:
        break
    time.sleep(0.3)
print(text)
if not found:
    sys.exit(f"this has not been written: {sys.argv[1]}")
with open(".trial/shown", "w") as file:
    file.write(str(place))
END
}

# These terminals, one for each machine, are apart from the tmux of the user.
in_tmux() {
    command -v tmux > /dev/null || die "tmux is needed"
    env -u TMUX tmux -S "$directory/terminals" -f /dev/null "$@"
}

ssh_open() {
    parse "${1:-}"
    in_tmux kill-session -t "=$machine" 2> /dev/null || true
    # What it shows stays after the end of the connection.
    in_tmux start-server \; set-option -g remain-on-exit on \; set-option -g history-limit 20000 \; \
        new-session -d -s "$machine" -x 110 -y 45 "$(printf '%q ' "$here/tests/vm/machine.sh" ssh "$machine")"
    ssh_read "$machine" '[$#] *$' 30 > /dev/null || die "no answer by SSH: is $machine started?"
}

ssh_type() {
    parse "${1:-}"
    [[ ${2:-} && $# -eq 2 ]] || usage
    # A terminal gets a carriage return from the Enter key.
    in_tmux send-keys -t "=$machine:" -l -- "${2//$'\n'/$'\r'}" || die "first: machine.sh ssh-open $machine"
}

ssh_read() {
    parse "${1:-}"
    local text="${2:-}" end=$((SECONDS + ${3:-60})) found=yes
    in_tmux has-session -t "=$machine" 2> /dev/null || die "first: machine.sh ssh-open $machine"
    # -J: a line that the terminal cuts is still one.
    until [[ -z $text ]] || in_tmux capture-pane -t "=$machine:" -p -J | grep -qE -e "$text"; do
        if ((SECONDS >= end)) || [[ $(in_tmux display-message -t "=$machine:" -p '#{pane_dead}') == 1 ]]; then
            found=no
            break
        fi
        sleep 0.5
    done
    in_tmux capture-pane -t "=$machine:" -p -S -60 | sed 's/[[:space:]]*$//' | cat -s
    [[ $found == yes ]] || die "this is not on its screen: $text"
}

boot() {
    parse "${1:-}"
    local before="${2:-}" end=$((SECONDS + ${3:-120})) now
    while true; do
        now="$(timeout 10 "$0" ssh "root@$machine" cat /proc/sys/kernel/random/boot_id < /dev/null 2> /dev/null)" || now=""
        [[ -z $now || $now == "$before" ]] || break
        [[ $before || $now ]] || die "no answer by SSH: is $machine started?"
        ((SECONDS < end)) || die "$machine has not restarted"
        sleep 2
    done
    echo "$now"
}

# How much of the screen is black, of the blue of the firmware and of MokManager, and of the grey
# of the firmware, for 1000: these screens have no other way to say that they are there.
colours() {
    monitor "screendump $files/screen.ppm" > /dev/null
    python3 -I - "$files/screen.ppm" <<'END'
import sys
with open(sys.argv[1], "rb") as screen:
    for _ in range(3):  # its header: the format, the size, the number of colours
        screen.readline()
    pixels = screen.read()
some = [pixels[at : at + 3] for at in range(0, len(pixels) - 2, 3 * 97)]
black = sum(max(pixel) < 20 for pixel in some)
blue = sum(red < 40 and green < 40 and 100 < blue < 220 for red, green, blue in some)
grey = sum(min(pixel) > 140 and max(pixel) < 170 for pixel in some)
print(*(1000 * found // max(len(some), 1) for found in (black, blue, grey)))
END
    rm -f "$files/screen.ppm"
}
# Waits until these colours, as an arithmetic condition, are on the screen. Keys pressed before it
# would be lost.
# shellcheck disable=SC2034  # the condition reads them
wait_screen() {
    local condition="$1" end=$((SECONDS + $2)) black blue grey
    while true; do
        read -r black blue grey <<< "$(colours)"
        ((condition)) && break
        ((SECONDS < end)) || die "$3 does not come: look at a screenshot"
        sleep 0.5
    done
}

# The code only has what every keyboard has at the same place: this screen knows no other one.
mok() {
    parse "${1:-}"
    [[ ${2:-} =~ ^[a-z0-9]+$ ]] || usage
    is_running || die "$machine is not running"
    local letters=() i
    # Before it, the system would start without the key.
    wait_screen "blue >= 800" 120 "the MOK screen"
    sleep 1
    for ((i = 0; i < ${#2}; i++)); do letters+=("${2:i:1}"); done
    # Any key opens the menu, within 10 seconds. If it is already open, this one does nothing.
    key "$machine" up
    sleep 1.5
    # "Enroll MOK", "Continue", "Yes", the code, "Reboot": each on its own screen.
    for _ in 1 2 3; do
        key "$machine" down ret
        sleep 1.5
    done
    key "$machine" "${letters[@]}" ret
    sleep 1.5
    key "$machine" ret
}

# on, off, or what prevents any change.
secure_boot_state() {
    local said
    said="$(remote root "mokutil --sb-state 2>&1" < /dev/null)" || true
    case $said in
        *"Setup Mode"*) echo "in Setup Mode, without keys" ;;
        *"SecureBoot enabled"*) echo on ;;
        *"SecureBoot disabled"*) echo off ;;
        *) echo "unknown: $said" ;;
    esac
}
# The box "Attempt Secure Boot", which follows the present state once there are keys.
secure_boot() {
    parse "${1:-}"
    [[ $# -eq 2 && $2 =~ ^(on|off)$ ]] || usage
    is_running || die "$machine is not running"
    local state before some
    state="$(secure_boot_state)"
    [[ $state != "$2" ]] || { echo "Secure Boot is already $2"; return; }
    [[ $state =~ ^(on|off)$ ]] || die "Secure Boot cannot be turned $2: it is $state"
    before="$(boot "$machine")"
    remote root systemctl reboot --firmware-setup < /dev/null || true
    wait_screen "blue > 50 && blue < 200 && black > 750" 90 "the menu of the firmware"
    key "$machine" down ret # "EFI Firmware Setup"
    wait_screen "grey > 600 && blue < 60" 20 "the first page of the firmware"
    sleep 1
    key "$machine" down ret # "Device Manager"
    wait_screen "grey > 600 && blue > 60" 20 "the list of the devices"
    sleep 1
    key "$machine" down down ret # "Secure Boot Configuration"
    sleep 1.5
    key "$machine" down
    sleep 0.5
    some="$(colours)" some="${some#* }" some="${some% *}"
    key "$machine" spc
    # Its message may come late. Enter or Space would close it, then change the box again.
    wait_screen "blue > $some + 10" 15 "the message of the firmware"
    sleep 0.5
    key "$machine" a
    wait_screen "blue < $some + 5" 15 "the box"
    key "$machine" esc
    sleep 1
    key "$machine" esc
    wait_screen "grey > 600 && blue < 60" 20 "the first page of the firmware"
    sleep 0.5
    key "$machine" down down down down ret # "Reset"
    boot "$machine" "$before" 180 > /dev/null
    state="$(secure_boot_state)"
    [[ $state == "$2" ]] || die "Secure Boot is still not $2: $state"
    echo "Secure Boot is $2"
}

# Runs the script of its input in the machine, as root, where "quietly COMMAND" shows what a
# command writes only if it fails.
as_root() {
    { declare -f quietly; cat; } | remote root bash -euo pipefail -s
}
quietly() {
    "$@" > /root/trial.log 2>&1 < /dev/null || { tail -n 20 /root/trial.log >&2; return 1; }
}

# The kernel and the packages of the repository "fedora", which never changes: a clean Fedora has
# the updates, and nothing would wait.
age() {
    parse "${1:-}"
    [[ $# -eq 1 ]] || usage
    is_running || die "$machine is not running"
    local before
    before="$(boot "$machine")"
    echo "Installing the kernel of the first day, then restarting: a few minutes"
    as_root <<'END' || die "the older packages cannot be installed"
version="$(dnf -q --repo=fedora repoquery --latest-limit=1 --qf '%{version}-%{release}.%{arch}\n' kernel-core < /dev/null | tail -n 1)"
[[ -n $version ]]
if [[ $(rpm -q kernel-core | sort -V | tail -n 1) == "kernel-core-$version" ]]; then
    echo "the newest kernel here is already that of the first day: $version" >&2
    exit 1
fi
rpm -q "kernel-core-$version" > /dev/null || quietly dnf --repo=fedora install -y kernel{,-core,-modules,-modules-core,-modules-extra}-"$version"
quietly grubby --set-default "/boot/vmlinuz-$version"
# One that has had no update since stays as it is.
quietly dnf --repo=fedora downgrade -y firefox firefox-langpacks vim-minimal vim-data curl libcurl
END
    remote root systemctl reboot < /dev/null || true
    boot "$machine" "$before" 180 > /dev/null
    as_root <<'END' || die "the newer kernels cannot be removed"
for version in $(rpm -q --qf '%{version}-%{release}.%{arch}\n' kernel-core); do
    [[ $version != "$(uname -r)" ]] || continue
    mapfile -t packages < <(rpm -qa --qf '%{nevra}\n' 'kernel*' | grep -F -e "-$version")
    quietly dnf remove -y --no-autoremove "${packages[@]}"
done
waiting="$(dnf -q --refresh check-upgrade < /dev/null)" || [[ $? == 100 ]]
grep '^kernel-core' <<< "$waiting" || { echo "no update of the kernel waits" >&2; exit 1; }
echo "The kernel is $(uname -r), alone, and $(grep -cE '^[^ ]+\.(x86_64|noarch|i686) ' <<< "$waiting") updates wait"
END
}

local_repository() {
    parse "${1:-}"
    [[ $# -eq 1 ]] || usage
    is_running || die "$machine is not running"
    as_root <<'END' || die "the local repository cannot be made"
quietly dnf install -y rpm-build createrepo_c
rm -rf /root/local-packages
mkdir -p /root/local-packages /srv/local
make() { # NAME VERSION [LINE]...
    printf '%s\n' "Name: $1" "Version: $2" "Release: 1" "Summary: Test" "License: MIT" "BuildArch: noarch" \
        "${@:3}" "%description" "Test" "%files" > /root/local-packages/one.spec
    quietly rpmbuild -bb --define "_rpmdir /root/local-packages" /root/local-packages/one.spec
}
for version in 1 2; do
    make pixodrome-one $version
    make pixodrome-two $version
done
make pixodrome-three 1
make pixodrome-three 2 %pre '[ ! -e /fails ]'
cat > /usr/local/bin/publish <<'P'
#!/usr/bin/bash
# publish NAME...: the version 2 of these packages comes out.
set -euo pipefail
for name; do cp /root/local-packages/noarch/"$name"-2-1.noarch.rpm /srv/local/; done
createrepo_c -q /srv/local
restorecon -R /srv/local
P
chmod +x /usr/local/bin/publish
rm -f /srv/local/*.rpm
cp /root/local-packages/noarch/*-1-1.noarch.rpm /srv/local/
publish
printf '%s\n' '[local]' 'name=Local' 'baseurl=file:///srv/local' 'gpgcheck=0' 'metadata_expire=1' > /etc/yum.repos.d/local.repo
restorecon /etc/yum.repos.d/local.repo
quietly dnf install -y pixodrome-one-1 pixodrome-two-1 pixodrome-three-1
rpm -q pixodrome-one pixodrome-two pixodrome-three
END
}

selinux() {
    parse "${1:-}"
    # Without an input, it would read the one of SSH and wait for ever.
    connect "root@$machine" 'ausearch --input-logs -m avc -ts boot 2>&1 < /dev/null'
}

# The machine has the keyboard of this computer, see kickstart.
type_text() {
    parse "${1:-}"
    [[ ${2:-} ]] || usage
    is_running || die "$machine is not running"
    local layout variant keys
    layout="$(localectl status | awk '/X11 Layout/ {print $3}')"
    variant="$(localectl status | awk '/X11 Variant/ {print $3}')"
    # All of them before the first one: a text is never typed in part.
    keys="$(keys_of "${layout:-us}" "$variant" "$2")" || die "nothing was typed"
    # shellcheck disable=SC2086  # one word for each key
    key "$machine" $keys
}
# The keys of QEMU that write this text, with libxkbcommon, which every desktop has.
keys_of() { python3 -I - "$@" <<'END'
import ctypes, sys
layout, variant, text = sys.argv[1:]
# The keys by their number in Linux, and their names in QEMU.
rows = {
    2: "1 2 3 4 5 6 7 8 9 0 minus equal",
    16: "q w e r t y u i o p bracket_left bracket_right",
    30: "a s d f g h j k l semicolon apostrophe grave_accent",
    43: "backslash z x c v b n m comma dot slash",
    57: "spc",
    86: "less",
}
xkb = ctypes.CDLL("libxkbcommon.so.0")
pointer, number = ctypes.c_void_p, ctypes.c_uint32
class Names(ctypes.Structure):
    _fields_ = [(name, ctypes.c_char_p) for name in ("rules", "model", "layout", "variant", "options")]
xkb.xkb_context_new.restype = xkb.xkb_keymap_new_from_names.restype = pointer
xkb.xkb_keymap_new_from_names.argtypes = [pointer, ctypes.POINTER(Names), ctypes.c_int]
symbols = ctypes.POINTER(number)()
xkb.xkb_keymap_key_get_syms_by_level.argtypes = [pointer, number, number, number, ctypes.POINTER(ctypes.POINTER(number))]
xkb.xkb_keysym_to_utf32.restype = number
xkb.xkb_keysym_to_utf32.argtypes = [number]
names = Names(None, None, layout.encode(), variant.encode(), b"")
keymap = xkb.xkb_keymap_new_from_names(xkb.xkb_context_new(0), ctypes.byref(names), 0)
if not keymap:
    sys.exit(f"unknown keyboard: {layout} {variant}")
keys = {"\n": "ret", "\t": "tab"}
for level, held in enumerate(["", "shift-", "alt_r-", "shift-alt_r-"]):
    for first, row in rows.items():
        for code, name in enumerate(row.split(), first):
            if xkb.xkb_keymap_key_get_syms_by_level(keymap, code + 8, 0, level, ctypes.byref(symbols)) == 1:
                character = xkb.xkb_keysym_to_utf32(symbols[0])
                if character:
                    keys.setdefault(chr(character), held + name)
missing = sorted(set(text) - set(keys))
if missing:
    sys.exit(f"no key of this keyboard writes: {' '.join(map(repr, missing))}")
print(" ".join(keys[character] for character in text))
END
}

reset() {
    parse "${1:-}"
    ! is_running || die "first turn $machine off"
    [[ ! -S $directory/terminals ]] || in_tmux kill-session -t "=$machine" 2> /dev/null || true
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
    [[ ! -S $directory/terminals ]] || in_tmux kill-server 2> /dev/null || true
    rm -rf "${directory:?}"/{base,machines,images,key,key.pub,terminals} "$directory"/install-*
    rmdir "$directory" 2> /dev/null || true
}

action="${1:-}"
[[ $# -eq 0 ]] || shift
case $action in
    install) install_fedora "$@" ;;
    ssh) connect "$@" ;;
    type) type_text "$@" ;;
    wait) wait_login "$@" ;;
    secure-boot | local-repository | ssh-open | ssh-type | ssh-read | terminal-open | terminal-read) "${action/-/_}" "$@" ;;
    update | start | pixodrome | card | screenshot | boot | mok | age | selinux | key | click | login | terminal | reset | list | delete) "$action" "$@" ;;
    *) usage ;;
esac
