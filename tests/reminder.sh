#!/usr/bin/bash
# shellcheck disable=SC2016
# Tests when a new shell recalls the saved choices, with a false home directory and a
# false program: never the configuration of this computer. The program itself is tested
# in crates/cli/tests/resume.rs, and the shells of Fedora in tests/containers/package.sh.
set -eu
here="$(cd "$(dirname "$0")/.." && pwd)"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
file="$here/packaging/pixodrome.sh" saved="$work/home/.local/state/pixodrome/resume.json"
mkdir -p "$work/bin" "$work/other/pixodrome" "$(dirname "$saved")"
program() { printf '#!/usr/bin/bash\n%s\n' "$1" > "$work/bin/pixodrome-cli"; chmod +x "$work/bin/pixodrome-cli"; }
program 'echo "recalled by $*"'

# Runs a command in a terminal, or with its output in a pipe.
cat > "$work/terminal.py" <<'END'
import os, pty, sys
child, terminal = pty.fork()
if child == 0:
    os.execvp(sys.argv[1], sys.argv[1:])
output = b""
while True:
    try:
        read = os.read(terminal, 4096)
    except OSError:  # the other side is closed
        break
    if not read:
        break
    output += read
os.waitpid(child, 0)
sys.stdout.write(output.decode().replace("\r\n", "\n"))
END
clean=(env -i "PATH=$work/bin:/usr/bin:/bin" "HOME=$work/home" TERM=dumb)
terminal=(python3 -I "$work/terminal.py")
interactive=(bash --noprofile --rcfile "$file" -i -c 'echo ready')

expect() {
    local answer what="$1" wanted="$2"; shift 2
    answer="$("$@" 2> /dev/null | paste -sd ,)"
    [[ $answer == "$wanted" ]] || { echo "FAIL $what: expected $wanted, got $answer"; exit 1; }
    echo "ok   $what"
}

expect "nothing is saved" ready "${clean[@]}" "${terminal[@]}" "${interactive[@]}"
touch "$saved"
expect "a new terminal" "recalled by reminder,ready" "${clean[@]}" "${terminal[@]}" "${interactive[@]}"
expect "an interactive shell without a terminal" ready "${clean[@]}" "${interactive[@]}"
expect "a script in a terminal" ready "${clean[@]}" "BASH_ENV=$file" "${terminal[@]}" bash -c 'echo ready'
expect "another state directory, without choices" ready \
    "${clean[@]}" "XDG_STATE_HOME=$work/other" "${terminal[@]}" "${interactive[@]}"
touch "$work/other/pixodrome/resume.json"
expect "another state directory, with choices" "recalled by reminder,ready" \
    "${clean[@]}" "XDG_STATE_HOME=$work/other" "${terminal[@]}" "${interactive[@]}"
expect "a strict shell without a home directory" ready env -i \
    "PATH=$work/bin:/usr/bin:/bin" "${terminal[@]}" bash --norc --noprofile -i -c "set -eu; . '$file'; echo ready"
expect "it leaves no variable" same "${clean[@]}" "${terminal[@]}" bash --norc --noprofile -i -c \
    "names() { compgen -v | grep -vx -e _ -e PIPESTATUS; }; before=1 after=1
    before=\$(names); . '$file' > /dev/null; after=\$(names); [[ \$before == \"\$after\" ]] && echo same"
program 'echo oops >&2; exit 1'
expect "the program fails" ready "${clean[@]}" "${terminal[@]}" "${interactive[@]}"
rm "$work/bin/pixodrome-cli"
expect "the program is not there" ready "${clean[@]}" "PATH=/usr/bin:/bin" "${terminal[@]}" "${interactive[@]}"
if [[ $EUID -ne 0 ]]; then
    program 'echo "recalled by $*"'
    ln -sf /etc/passwd "$saved"
    expect "the file of another user" ready "${clean[@]}" "${terminal[@]}" "${interactive[@]}"
fi
