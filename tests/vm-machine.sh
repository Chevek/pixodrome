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
trap 'stop; [[ ! -e $work/home/.trial/pid ]] || kill "$(< "$work/home/.trial/pid")" 2> /dev/null || true; tmux -S "$PIXODROME_VM_DIRECTORY/terminals" kill-server 2> /dev/null || true; rm -rf "$work"' EXIT
memory() { echo "MemAvailable: $(($1 * 1048576)) kB" > "$PIXODROME_MEMINFO"; }
export PIXODROME_MEMINFO="$work/meminfo"
memory 30
mkdir -p "$work/bin" "$CALLS" "$PIXODROME_VM_DIRECTORY/base" "$PIXODROME_VM_FIRMWARE"
touch "$PIXODROME_VM_DIRECTORY/base/45-gnome.qcow2"
touch "$PIXODROME_VM_FIRMWARE"/OVMF_{CODE,VARS}_4M{,.secboot}.qcow2

# It answers on its monitor until it is stopped, or fails at once if QEMU_FAILS is there.
cat > "$work/bin/qemu-system-x86_64" <<'END'
#!/usr/bin/python3 -I
import json, os, socket, sys, threading
calls = os.environ["CALLS"]
open(f"{calls}/qemu", "w").write("\n".join(sys.argv[1:]))
if os.path.exists(f"{calls}/QEMU_FAILS"):
    sys.exit("no KVM here")
open(f"{calls}/qemu.pid", "w").write(str(os.getpid()))
def listen(option):
    path = sys.argv[sys.argv.index(option) + 1].removeprefix("unix:").split(",")[0]
    server = socket.socket(socket.AF_UNIX)
    server.bind(path)
    server.listen()
    return server
# Its other control, for the pointer: notes the events that it receives.
def pointer(server):
    while True:
        client = server.accept()[0]
        client.sendall(b'{"QMP": {}}\r\n')
        for line in client.makefile():
            events = json.loads(line)["arguments"].get("events", [])
            with open(f"{calls}/pointer", "a") as noted:
                noted.writelines(f"{e['data'].get('axis', 'down')} {e['data'].get('value', e['data'].get('down'))}\n" for e in events)
            client.sendall(b'{"event": "OTHER"}\r\n{"return": {}}\r\n')
threading.Thread(target=pointer, args=[listen("-qmp")], daemon=True).start()
# The screens of the firmware, with how much of each is blue and grey, for 1000, as the real ones,
# and the key that leads to the next one. The box of Secure Boot changes at Space.
screens = {"": (0, 0), "menu": (74, 0), "page": (4, 870), "devices": (115, 800), "box": (114, 802), "message": (140, 779), "last": (4, 871)}
after = {("menu", "ret"): "page", ("page", "ret"): "devices", ("devices", "ret"): "box", ("box", "spc"): "message",
    ("message", "a"): "box", ("box", "esc"): "devices", ("devices", "esc"): "last", ("last", "ret"): ""}
def screen():
    return open(f"{calls}/screen").read() if os.path.exists(f"{calls}/screen") else ""
def press(key):
    now = after.get((screen(), key))
    if now is None:
        return
    if now == "message" and os.path.exists(f"{calls}/secure-boot"):
        state = open(f"{calls}/secure-boot").read()
        open(f"{calls}/secure-boot", "w").write("disabled" if state == "enabled" else "enabled")
    open(f"{calls}/screen", "w").write(now)
    if not now:
        open(f"{calls}/boot", "a").write("-again")
server = listen("-monitor")
while True:
    client = server.accept()[0]
    client.sendall(b"(qemu) ")
    while asked := client.recv(4096).decode().split():
        if asked[0] == "sendkey":
            open(f"{calls}/keys", "a").write(asked[1] + "\n")
            press(asked[1])
        if asked[0] == "screendump":
            blue, grey = (1000, 0) if os.path.exists(f"{calls}/blue") else screens[screen()]
            rows = [b"\0\0\x99"] * blue + [b"\x98\x98\x98"] * grey + [b"\0\0\0"] * (1000 - blue - grey)
            open(asked[1], "wb").write(b"P6\n1280 800\n255\n" + b"".join(row * 1024 for row in rows))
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
machine click $name 1279 0
expect "a click lands where the screenshot shows it" "$(tail -n 4 "$CALLS/pointer" | paste -sd ' ')" "x 32767 y 0 down True down False"
rm "$CALLS/pointer"
expect "a click outside of the screen is refused" "$(machine click $name 1280 0 | grep -c '1280 x 800') $([[ -e $CALLS/pointer ]] && echo pressed)" "1 "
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
for card in "amd 0x1002 0x73bf" "nvidia 0x10de 0x2684" "nvidia-580 0x10de 0x1b81" "intel 0x8086 0x56a0"; do
    machine card $name "${card%% *}" > /dev/null || true
    expect "card ${card%% *}" "$(grep -oE '0x[0-9a-f]{4} 0x[0-9a-f]{4}$' "$CALLS/ssh")" "${card#* }"
    rm -f "$CALLS/ssh"
done

# The terminal by SSH, a real one: only the machine at the other end is false.
cat > "$work/bin/ssh" <<'END'
#!/usr/bin/bash
case "$*" in
    *boot_id) cat "$CALLS/boot" ;;
    *ausearch*) echo "${@: -1}" > "$CALLS/ssh" ;;
    *sb-state*) if [[ -e $CALLS/secure-boot ]]; then echo "SecureBoot $(< "$CALLS/secure-boot")"; else echo "SecureBoot disabled"; echo "Platform is in Setup Mode"; fi ;;
    *firmware-setup*) printf menu > "$CALLS/screen" ;;
    *) PS1='$ ' exec bash --norc --noprofile -i ;;
esac
END
# In its session, the command runs in a terminal that this test makes, and "type" is a file.
cp "$work/bin/ssh" "$work/ssh"
mkdir "$work/home"
cat > "$work/bin/ssh" <<'END'
#!/usr/bin/bash
# As the real one: its last arguments are one command for a shell.
while [[ $1 != *@* ]]; do shift; done
shift
exec env HOME="${CALLS%/*}/home" bash -c "$*"
END
cat > "$work/bin/systemd-run" <<'END'
#!/usr/bin/bash
mkfifo "$HOME/typed"
setsid python3 -I ~/.trial/run.py <> "$HOME/typed" > /dev/null 2>&1 &
END
printf '#!/usr/bin/bash\necho WAYLAND_DISPLAY=x\n' > "$work/bin/systemctl"
chmod +x "$work/bin/systemd-run" "$work/bin/systemctl"
answer() { printf '%s' "$1" > "$work/home/typed"; }
machine terminal-open $name 'read -p "First? [y/N] " a; echo "<$a>"
printf "10%%\r100%%\n\e[1mbold\e[0m\n"; read -p "Second? [y/N] " b; echo "last <$b>"; exit 3'
expect "a question of the terminal is read" "$(machine terminal-read $name '\[y/N\] *$' 10)" "First? [y/N]"
expect "a question that was read is not found again" \
    "$(machine terminal-read $name '\[y/N\] *$' 1)" "
this has not been written: \[y/N\] *$"
answer $'\n'
expect "the next question is, with what comes before it" "$(machine terminal-read $name 'Second' 10 | paste -sd '|')" \
    "<>|100%|bold|Second? [y/N]"
answer $'y\n'
SECONDS=0
expect "a text that never comes is not waited for after the end" \
    "$(machine terminal-read $name absent 30 | paste -sd '|') $((SECONDS < 15))" "y|last <y>|ended with code 3|this has not been written: absent 1"
expect "it can still be read" "$(machine terminal-read $name 'ended with code' 5 | tail -n 1)" "ended with code 3"
rm "$work/home/typed"
expect "terminal still waits for the end, with its code" "$( (machine terminal $name 'echo here; exit 4'; echo " $?") | tr -d '\r')" $'here\n 4'
mv "$work/ssh" "$work/bin/ssh"
rm "$work/bin/systemctl"

machine ssh-open $name
machine ssh-type $name $'read -p "Your code? " code\n'
machine ssh-read $name 'code\? *$' 10 > /dev/null
machine ssh-type $name $'four words, one answer\n'
machine ssh-type $name $'echo "<$code>"\n'
expect "the terminal by SSH asks, and gets its answer" "$(machine ssh-read $name '^<four' 10 | grep -c '^<four words, one answer>$')" 1
expect "a text that does not come is told, with the screen" \
    "$(machine ssh-read $name absent 1 | grep -cE '^<four|not on its screen: absent')" 2
machine ssh-type $name $'echo last; exit\n'
SECONDS=0
machine ssh-read $name absent 30 > /dev/null && exit 1
expect "a closed terminal is not waited for, and can be read" "$((SECONDS < 15)) $(machine ssh-read $name | grep -c '^last$')" "1 1"
expect "a terminal that is not open is told" "$(machine ssh-type 45-kde-off x | grep -c 'ssh-open 45-kde-off')" 1

echo first > "$CALLS/boot"
expect "the present start" "$(machine boot $name)" first
expect "a machine that has not restarted is told" "$(machine boot $name first 0)" "machine.sh: $name has not restarted"
(sleep 1; echo second > "$CALLS/boot") &
expect "a restart is seen" "$(machine boot $name first 20)" second
machine selinux $name
expect "ausearch does not wait for an input" "$(grep -c '< /dev/null$' "$CALLS/ssh")" 1

machine start $name --hidden > /dev/null
(sleep 1; [[ ! -e $CALLS/keys ]] || touch "$CALLS/early"; touch "$CALLS/blue") &
machine mok $name ab1
expect "no key is pressed before the MOK screen" "$([[ -e $CALLS/early ]] && echo early)" ""
expect "a key is enrolled" "$(paste -sd ' ' "$CALLS/keys")" "up down ret down ret down ret a b 1 ret ret"
expect "a code that no such screen gives is refused" "$(machine mok $name 'A b' | grep -c 'machine.sh mok') $(wc -l < "$CALLS/keys")" "1 12"
rm "$CALLS/blue" "$CALLS/keys"
printf enabled > "$CALLS/secure-boot"
printf first > "$CALLS/boot"
expect "Secure Boot is turned off in the firmware" "$(machine secure-boot $name off) $(machine boot $name)" "Secure Boot is off first-again"
expect "each key is for its own screen" "$(paste -sd ' ' "$CALLS/keys")" \
    "down ret down ret down down ret down spc a esc esc down down down down ret"
expect "nothing is pressed if it is already so" "$(machine secure-boot $name off) $(wc -l < "$CALLS/keys")" "Secure Boot is already off 17"
rm "$CALLS/secure-boot"
expect "without keys, it says why it cannot" "$(machine secure-boot $name on)" \
    "machine.sh: Secure Boot cannot be turned on: it is in Setup Mode, without keys"
stop
machine reset $name > /dev/null
expect "reset closes the terminal" "$(machine ssh-read $name | grep -c 'first: ')" 1

touch "$CALLS/QEMU_FAILS"
expect "a machine that does not start says why" "$(machine start $name --hidden | grep -c 'no KVM here')" 1
expect "it leaves no TPM behind" "$(state_of "$(< "$CALLS/swtpm.pid")")" stopped
rm "$CALLS/QEMU_FAILS"

touch "$CALLS/SWTPM_FAILS"
expect "without swtpm, it says how to do without" "$(machine start $name --hidden | grep -c -e '--no-tpm')" 1
