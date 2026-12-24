#!/usr/bin/bash
# shellcheck disable=SC2016
# Tests what the script of the signed driver asks from dnf: one transaction that
# replaces any other NVIDIA driver, and nothing changed when it fails. Uses fake
# tools, a fake image and no network.
set -eu
here="$(cd "$(dirname "$0")/.." && pwd)"
export PIXODROME_ROOT; PIXODROME_ROOT="$(mktemp -d)"
trap 'rm -rf "$PIXODROME_ROOT"' EXIT
root="$PIXODROME_ROOT"
mkdir -p "$root"/{bin,etc/dnf,image/layer}
state="$root/var/lib/pixodrome/nvidia-signed"
locks="$root/etc/dnf/versionlock.toml"
kernel=7.3.10-300.fc45.x86_64
# Only the fake tools and these few real ones can be found.
for tool in bash basename cat cp cut dirname grep mkdir mktemp mv python3 rm sed sleep tar timeout; do
    ln -s "/usr/bin/$tool" "$root/bin/$tool"
done
# Without rm, it would write through the link to the real tool.
fake() { rm -f "$root/bin/$1"; printf '#!/usr/bin/bash\n%s\n' "$2" > "$root/bin/$1"; chmod +x "$root/bin/$1"; }
fail() { echo "FAIL $1"; cat "$root/output" "$root/dnf.log" 2> /dev/null || true; exit 1; }
expect() { if eval "$2"; then echo "ok   $1"; else fail "$1"; fi; }

# An image with one layer, as skopeo writes it.
mkdir -p "$root"/image/layer/{rpms/{kmods,nvidia},kernel-rpms}
echo "KERNEL_VERSION=$kernel" > "$root/image/layer/rpms/kmods/nvidia-vars"
touch "$root/image/layer/rpms/kmods/kmod-nvidia-$kernel-620.85.02-3.fc45.x86_64.rpm" \
    "$root"/image/layer/rpms/nvidia/nvidia-driver{,-libs}-620.85.02-1.fc45.x86_64.rpm
tar -cf "$root/image/abc" -C "$root/image/layer" rpms kernel-rpms
rm -r "$root/image/layer"
echo '{"layers": [{"digest": "sha256:abc"}]}' > "$root/image/manifest.json"
fake skopeo 'case "$*" in
    *inspect*) echo sha256:new ;;
    *copy*) target="${@: -1}"; cp -r "'"$root"'/image" "${target#dir:}" ;;
esac'
fake pgrep 'exit 1'
fake grubby 'echo "$*" > "'"$root"'/grubby"'

# The installed packages, one by line, and the kernels whose module is signed.
installed() { printf '%s\n' "$@" > "$root/packages"; }
fake rpm 'case "$1" in
    -E) echo 45 ;;
    -q) while read -r p; do for name in "${@:2}"; do [[ $p != "$name"-[0-9]* ]] || echo "$p"; done; done < "'"$root"'/packages" ;;
    -qa) while read -r p; do for glob in "${@:2}"; do [[ ${p%-*-*} != $glob ]] || { echo "$p"; break; }; done; done < "'"$root"'/packages" ;;
esac'
fake modinfo '[[ " $(cat "'"$root"'/signed") " == *" $2 "* ]] && echo "ublue kernel" || echo fedora_1234'
# Its transactions fail as many times as asked. A lock changes the file.
fake dnf 'echo "$*" >> "'"$root"'/dnf.log"
if [[ $1 == versionlock ]]; then echo "$*" >> "'"$locks"'"; exit; fi
failures="$(cat "'"$root"'/failures")"
if [[ $failures != 0 ]]; then echo $((failures - 1)) > "'"$root"'/failures"; exit 1; fi
echo "'"$kernel"'" > "'"$root"'/signed"'

# Runs the installation, whose first transactions fail.
run() {
    local status=0
    echo "$1" > "$root/failures"
    : > "$root/dnf.log"; : > "$root/signed"; rm -f "$root/grubby"
    [[ -z ${signed:-} ]] || echo "$signed" > "$root/signed"
    PATH="$root/bin" "$here/system/pixodrome-nvidia-signed" "${@:2}" > "$root/output" 2>&1 || status=$?
    [[ $status == "${expected:-0}" ]] || fail "exit code $status"
}
transactions() { grep -v '^versionlock' "$root/dnf.log"; }
removed() { transactions | sed -n '$s/.*--action=remove \(.*\) --action=install.*/\1/p' | tr " " "\n" | sort; }
sorted() { printf '%s\n' "$@" | sort; }

rpmfusion=(akmod-nvidia-620.85.02-1.fc45.x86_64 kmod-nvidia-7.3.9-300.fc45.x86_64-620.85.02-1.fc45.x86_64
    xorg-x11-drv-nvidia-620.85.02-1.fc45.x86_64 xorg-x11-drv-nvidia-libs-620.85.02-1.fc45.i686)
others=(kernel-core-7.3.9-300.fc45.x86_64 nvidia-gpu-firmware-20261201-1.fc45.noarch nvidia-settings-620.85.02-1.fc45.x86_64)
installed "${rpmfusion[@]}" "${others[@]}"
run 0 install open
expect "RPM Fusion: a single transaction" '[[ $(transactions | wc -l) == 1 ]]'
expect "RPM Fusion: only its own packages are removed" '[[ $(removed) == "$(sorted "${rpmfusion[@]}")" ]]'
expect "the kernel, its module and the driver come together" \
    'transactions | grep "action=install.* kernel-core-$kernel .*/kmod-nvidia-$kernel-.*/nvidia-driver-620"'
expect "nothing else may go" '! transactions | grep -e allowerasing && transactions | grep -q clean_requirements_on_remove=False'
expect "the driver is noted" 'grep -qx "kernel=$kernel" "$state"'
expect "the kernel is locked" 'grep -q "^versionlock add" "$locks"'
expect "the kernel is the default one" 'grep -q "$kernel" "$root/grubby"'

# The kernel has left the repositories of Fedora.
run 1 install open
expect "the kernel of the image comes second" 'transactions | tail -1 | grep "/kernel-rpms/kernel-core-$kernel.rpm "'

terra=(akmod-nvidia-580xx-580.196.11-1.fc45.x86_64 kmod-nvidia-580xx-7.3.9-300.fc45.x86_64-580.196.11-1.fc45.x86_64
    nvidia-driver-580xx-580.196.11-1.fc45.x86_64 nvidia-driver-580xx-cuda-580.196.11-1.fc45.x86_64
    libnvidia-ml-580xx-580.196.11-1.fc45.i686)
installed "${terra[@]}" "${others[@]}"
run 0 install lts
expect "Terra, 580 series: replaced in one transaction" \
    '[[ $(transactions | wc -l) == 1 && $(removed) == "$(sorted "${terra[@]}")" ]]'

# An update keeps the modules of Universal Blue for the other kernels.
installed "kmod-nvidia-7.3.9-300.fc45.x86_64-620.85.02-3.fc45.x86_64" nvidia-driver-620.85.02-1.fc45.x86_64 "${others[@]}"
printf 'series=open\ndigest=sha256:old\nkernel=7.3.9-300.fc45.x86_64\n' > "$state"
signed=7.3.9-300.fc45.x86_64 run 0 update
expect "update: nothing is removed" '! transactions | grep -e action=remove'

# Every transaction fails: the old driver and what the user locked stay.
installed "${rpmfusion[@]}" "${others[@]}"
for before in "" "written by the user"; do
    rm -f "$state" "$locks"
    [[ -z $before ]] || echo "$before" > "$locks"
    expected=1 run 9 install open
    expect "failure: no more than two attempts" '[[ $(transactions | wc -l) == 2 ]]'
    expect "failure: the locks are as before (${before:-none})" '[[ $(cat "$locks" 2> /dev/null) == "$before" ]]'
    expect "failure: no driver is noted, the default kernel stays" '[[ ! -e $state && ! -e $root/grubby ]]'
done
expect "failure: a missing file of locks stays missing" 'rm "$locks"; expected=1 run 9 install open; [[ ! -e $locks ]]'

# akmods would add a module signed on the machine after the transaction.
fake pgrep 'exit 0'
fake timeout 'exit 124'
expected=1 run 0 install open
expect "akmods never ends: nothing is changed" '[[ -z $(transactions) ]]'
echo "ok   everything"
