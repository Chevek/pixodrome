#!/usr/bin/bash
# shellcheck disable=SC2016
# Tests what tests/vm/machine.sh asks of QEMU and of swtpm, with false ones: no virtual
# machine starts, and nothing changes on the system.
set -euo pipefail
here="$(cd "$(dirname "$0")/.." && pwd)"
work="$(mktemp -d)"
export PIXODROME_VM_DIRECTORY="$work/vm" PIXODROME_VM_FIRMWARE="$work/firmware" CALLS="$work/calls"
# Turns the machine off: the real TPM then stops by itself.
stop() {
    local pid
    for pid in "$CALLS"/*.pid; do
        [[ ! -e $pid ]] || kill "$(< "$pid")" 2> /dev/null || true
        rm -f "$pid"
    done
}
trap 'stop; rm -rf "$work"' EXIT
memory() { echo "MemAvailable: $(($1 * 1048576)) kB" > "$PIXODROME_MEMINFO"; }
export PIXODROME_MEMINFO="$work/meminfo"
memory 30
mkdir -p "$work/bin" "$CALLS" "$PIXODROME_VM_DIRECTORY/base" "$PIXODROME_VM_FIRMWARE"
touch "$PIXODROME_VM_DIRECTORY/base/45-gnome.qcow2"
touch "$PIXODROME_VM_FIRMWARE"/OVMF_{CODE,VARS}_4M{,.secboot}.qcow2

# It answers on its monitor until it is stopped, or fails at once if QEMU_FAILS is there.
cat > "$work/bin/qemu-system-x86_64" <<'END'
#!/usr/bin/python3 -I
import os, socket, sys
calls = os.environ["CALLS"]
open(f"{calls}/qemu", "w").write("\n".join(sys.argv[1:]))
if os.path.exists(f"{calls}/QEMU_FAILS"):
    sys.exit("no KVM here")
open(f"{calls}/qemu.pid", "w").write(str(os.getpid()))
path = next(a for a in sys.argv if a.startswith("unix:")).removeprefix("unix:").split(",")[0]
server = socket.socket(socket.AF_UNIX)
server.bind(path)
server.listen()
while True:
    client = server.accept()[0]
    client.sendall(b"(qemu) ")
    if client.recv(4096):
        client.sendall(b"VM status: running\r\n(qemu) ")
END
# It keeps its state as the real one does, and stays until it is stopped.
cat > "$work/bin/swtpm" <<'END'
#!/usr/bin/bash
printf '%s\n' "$@" > "$CALLS/swtpm"
for argument; do
    case $argument in
        dir=*) state="${argument#dir=}" state="${state%%,*}" ;;
        file=*/pid) pid="${argument#file=}" ;;
    esac
done
[[ ! -e $CALLS/SWTPM_FAILS ]] || exit 1
[[ -e $state/tpm2-00.permall ]] || echo "$RANDOM$RANDOM" > "$state/tpm2-00.permall"
setsid sleep 60 > /dev/null 2>&1 < /dev/null &
echo $! | tee "$CALLS/swtpm.pid" > "$pid"
END
printf '#!/usr/bin/bash\ntouch "${@: -1}"\n' > "$work/bin/qemu-img"
chmod +x "$work/bin"/*
export PATH="$work/bin:$PATH"

machine() { "$here/tests/vm/machine.sh" "$@" 2>&1; }
expect() {
    if [[ $2 == "$3" ]]; then echo "ok   $1"; else echo "FAIL $1: expected '$3', got '$2'"; exit 1; fi
}
asked() { if grep -q -e "$1" "$CALLS/qemu"; then echo yes; else echo no; fi; }
# Gives a process that was just killed the time to stop. In a container, nothing may collect
# it afterwards: it then stays as a zombie, which kill -0 finds as if it still ran.
state_of() {
    local state
    for _ in {1..30}; do
        state="$(sed -n 's/^State:[[:space:]]*//p' "/proc/$1/status" 2> /dev/null || true)"
        if [[ -z $state || $state == [ZX]* ]]; then echo stopped; return; fi
        sleep 0.1
    done
    echo running
}
name=45-gnome-secure-boot
files="$PIXODROME_VM_DIRECTORY/machines/$name"

machine start $name --hidden > /dev/null
expect "the machine has a TPM 2.0" "$(asked '^tpm-crb') $(grep -c '^--tpm2$' "$CALLS/swtpm")" "yes 1"
expect "the machine has an IOMMU" "$(asked '^\(amd\|intel\)-iommu')" yes
identity="$(< "$files/tpm/tpm2-00.permall")"
stop

rm "$CALLS/swtpm"
machine start $name --no-tpm --hidden > /dev/null
expect "--no-tpm leaves only the TPM out" "$(asked tpm) $(asked iommu) $(asked '^none$')" "no yes yes"
expect "--no-tpm starts no TPM" "$([[ -e $CALLS/swtpm ]] && echo started)" ""
stop
machine start $name --hidden --no-iommu > /dev/null
expect "--no-iommu leaves only the IOMMU out" "$(asked '^tpm-crb') $(asked iommu)" "yes no"
expect "the machine keeps its TPM" "$(< "$files/tpm/tpm2-00.permall")" "$identity"
stop

machine reset $name > /dev/null
machine start $name --hidden > /dev/null
expect "reset gives the machine another TPM" "$([[ $(< "$files/tpm/tpm2-00.permall") != "$identity" ]] && echo another)" another
stop

memory 7
refused="$(machine start $name --hidden || true)"
expect "a machine does not start without memory" \
    "$(grep -c '7168 MB available.*--low-memory' <<< "$refused") $([[ -e $CALLS/qemu.pid ]] && echo started)" "1 "
machine start $name --hidden --low-memory > /dev/null
expect "--low-memory starts it all the same" "$([[ -e $CALLS/qemu.pid ]] && echo started)" started
# The false one has taken nearly nothing of its 6 GB.
memory 13
touch "$PIXODROME_VM_DIRECTORY/base/45-kde.qcow2"
expect "what a running machine will still take is counted" \
    "$(machine start 45-kde-off --hidden | grep -c 'too little memory')" 1
stop

# The card that Pixodrome will read, as the machine receives it by SSH.
printf '#!/usr/bin/bash\nprintf "%%s\\n" "$*" > "$CALLS/ssh"\n' > "$work/bin/ssh"
chmod +x "$work/bin/ssh"
for card in "amd 0x1002 0x73bf" "nvidia 0x10de 0x2684" "nvidia-580 0x10de 0x1b81"; do
    machine card $name "${card%% *}" > /dev/null || true
    expect "card ${card%% *}" "$(grep -oE '0x[0-9a-f]{4} 0x[0-9a-f]{4}$' "$CALLS/ssh")" "${card#* }"
    rm -f "$CALLS/ssh"
done

touch "$CALLS/QEMU_FAILS"
expect "a machine that does not start says why" "$(machine start $name --hidden | grep -c 'no KVM here')" 1
expect "it leaves no TPM behind" "$(state_of "$(< "$CALLS/swtpm.pid")")" stopped
rm "$CALLS/QEMU_FAILS"

touch "$CALLS/SWTPM_FAILS"
expect "without swtpm, it says how to do without" "$(machine start $name --hidden | grep -c -e '--no-tpm')" 1
