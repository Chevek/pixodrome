#!/usr/bin/bash
# shellcheck disable=SC2016
# Tests which kernels of Fedora are proposed, and that its archive is only open for one of
# them, with a fake dnf. The real repositories are tried by the cases kept_kernel_580xx and
# no_kernel_580xx of tests/containers/leftovers.sh.
set -eu
here="$(cd "$(dirname "$0")/.." && pwd)"
export PIXODROME_ROOT; PIXODROME_ROOT="$(mktemp -d)"
trap 'rm -rf "${PIXODROME_ROOT:?}"' EXIT
# shellcheck source=tests/fake-nvidia
. "$here/tests/fake-nvidia"
export PATH="$PIXODROME_ROOT/bin:$PATH"
script="$here/system/pixodrome-fedora-kernel"
is() { [[ $2 == "$3" ]] || { echo "FAIL $1: expected '$3', got '$2'"; exit 1; }; echo "ok   $1"; }
calls() { xargs < "$PIXODROME_ROOT/calls"; : > "$PIXODROME_ROOT/calls"; }
: > "$PIXODROME_ROOT/calls"

# The file "archive" is the state of this repository, as the user or its package has set it.
# The real dnf refuses an option for a repository that does not exist.
fake dnf 'state="$(cat "$PIXODROME_ROOT/archive" 2> /dev/null)" open=
[[ $state != enabled && " $* " != *" --setopt=updates-archive.enabled=1 "* ]] || open=1
[[ $* != *updates-archive.* || -n $state ]] || { echo "No matching repositories" >&2; exit 2; }
case " $* " in
    *" repo list "*) echo "repo id  repo name  status"; echo "fedora  Fedora 45  enabled"
        [[ -z $state ]] || echo "updates-archive  Fedora 45 - x86_64 - Updates Archive  $state" ;;
    *" repoquery "*)
        [[ -z $open || ! -e $PIXODROME_ROOT/offline ]] || exit 1
        case " $* " in
            *" --repo=updates-archive "*) cat "$PIXODROME_ROOT/old" ;;
            *" --latest-limit=1 "*) tail -n 1 "$PIXODROME_ROOT/usual" ;;
            *) wanted="${*: -1}"; cat "$PIXODROME_ROOT/usual" ${open:+"$PIXODROME_ROOT/old"} | grep -xF "${wanted#kernel-core-}" || true ;;
        esac ;;
    *) echo "$*" >> "$PIXODROME_ROOT/calls"
        [[ ! -e $PIXODROME_ROOT/broken ]] || exit 1
        case "$*" in
            *install*fedora-repos-archive)
                if grep -qsx "enabled=0" "$PIXODROME_ROOT"/etc/dnf/repos.override.d/*.repo; then echo disabled; else echo enabled; fi > "$PIXODROME_ROOT/archive"
                [[ ! -e $PIXODROME_ROOT/interrupted ]] || kill -KILL $PPID ;;
        esac ;;
esac'
state() { cat "$PIXODROME_ROOT/archive" 2> /dev/null || echo absent; }

latest=7.4.2-300.fc45.x86_64
printf '%s\n' "$latest" > "$PIXODROME_ROOT/usual"
printf '%s.fc45.x86_64\n' 6.19.14-300 7.1.13-300 7.2.9-300 7.2.15-300 7.2.15-301 7.3.9-300 7.3.12-300 7.4.0-300 7.4.1-300 \
    > "$PIXODROME_ROOT/old"

is "the newest kernel of Fedora" "$("$script" latest)" "$latest"
is "that takes nothing from the archive" "$(calls) $(state)" " absent"
is "the options for it: DNF removes no other kernel" "$("$script" options $latest)" "--setopt=installonly_limit=0"

is "the last version of the two branches before it" "$("$script" archived $latest | xargs)" \
    "7.3.12-300.fc45.x86_64 7.2.15-301.fc45.x86_64"
is "the archive comes from its package, already closed" "$(calls) $(state)" \
    "install -y fedora-repos-archive disabled"
"$script" archived $latest > /dev/null
is "only once" "$(calls)" ""
rm "$PIXODROME_ROOT/archive"; touch "$PIXODROME_ROOT/interrupted"
("$script" archived $latest || true) > /dev/null 2>&1
is "stopped just after its package has come: it is closed all the same" "$(calls) $(state)" "install -y fedora-repos-archive disabled"
rm "$PIXODROME_ROOT/interrupted"
is "the branches are numbers" "$(printf '%s.fc45.x86_64\n' 7.9.4-300 7.10.2-300 7.11.1-300 6.20.1-300 > "$PIXODROME_ROOT/old"
    "$script" archived 7.11.3-300.fc45.x86_64 | xargs)" "7.10.2-300.fc45.x86_64 7.9.4-300.fc45.x86_64"
is "across a new major version" "$("$script" archived 7.9.4-300.fc45.x86_64 | xargs)" "6.20.1-300.fc45.x86_64"

old=7.3.12-300.fc45.x86_64
echo $old > "$PIXODROME_ROOT/old"
opened="--setopt=installonly_limit=0
--setopt=updates-archive.enabled=1
--setopt=updates-archive.skip_if_unavailable=0
--setopt=updates-archive.gpgcheck=1
--setopt=updates-archive.includepkgs=kernel-$old,kernel-core-$old,kernel-modules-$old,kernel-modules-core-$old,kernel-modules-extra-$old,kernel-devel-$old"
is "the archive is open for this kernel only, with its signatures" "$("$script" options $old)" "$opened"
is "it stays closed for one that the usual repositories have" "$("$script" options $latest)" "--setopt=installonly_limit=0"
is "asking changes nothing" "$(calls) $(state)" " disabled"

echo enabled > "$PIXODROME_ROOT/archive"
"$script" archived $latest > /dev/null
is "the user has opened it: this setting stays" "$(calls) $(state)" " enabled"
is "but it only gives this kernel here" "$("$script" options $old)" "$opened"
is "even if another repository has it" "$("$script" options $latest | grep -c includepkgs)" 1
echo disabled > "$PIXODROME_ROOT/archive"

# Neither an answer nor a kernel: nothing on the output, and the reason.
refuses() {
    local answer code=0
    answer="$("$script" archived $latest 2> "$PIXODROME_ROOT/errors")" || code=$?
    [[ -z $answer && $code != 0 ]] || { echo "FAIL $1: code $code, $answer"; exit 1; }
    grep -qF -- "$2" "$PIXODROME_ROOT/errors" || { echo "FAIL $1: $(cat "$PIXODROME_ROOT/errors")"; exit 1; }
    echo "ok   $1"
}
touch "$PIXODROME_ROOT/offline"
refuses "the archive does not answer" "does not answer. Try again later"
rm "$PIXODROME_ROOT/offline"; echo 7.4.1-300.fc45.x86_64 > "$PIXODROME_ROOT/old"
refuses "it has no older branch" "no older kernel"
rm "$PIXODROME_ROOT/archive"; touch "$PIXODROME_ROOT/broken"
refuses "its package cannot come" "could not be added"
rm "$PIXODROME_ROOT/broken"
: > "$PIXODROME_ROOT/usual"
is "no kernel in the usual repositories" "$("$script" latest 2> /dev/null || echo fails)" fails

: > "$PIXODROME_ROOT/driver"
is "its packages, with its headers" "$("$script" packages $old | xargs)" \
    "kernel-$old kernel-core-$old kernel-modules-$old kernel-modules-core-$old kernel-devel-$old"
driver kernel-modules-extra 7.4.2
is "with the other drivers, if another kernel has them" "$("$script" packages $old | xargs)" \
    "kernel-$old kernel-core-$old kernel-modules-$old kernel-modules-core-$old kernel-devel-$old kernel-modules-extra-$old"

# Two startup images of 40 and 60 MiB, and the rescue one, which no other kernel looks like.
mkdir -p "$PIXODROME_ROOT/boot"; truncate -s 40M "$PIXODROME_ROOT/boot/initramfs-$old.img"
truncate -s 60M "$PIXODROME_ROOT/boot/initramfs-$latest.img"; truncate -s 200M "$PIXODROME_ROOT/boot/initramfs-0-rescue-1.img"
export free
fake df 'echo Avail; echo $((free * 1024 * 1024))'
free=95; is "/boot can take one more kernel" "$("$script" room 2>&1 || echo fails)" ""
free=94; is "/boot is too full for one more" "$("$script" room 2>&1 || echo fails)" \
    "pixodrome-fedora-kernel: /boot has 94 MiB left, and one more kernel takes about 95 MiB. Remove a kernel that you no longer use, then try again
fails"
