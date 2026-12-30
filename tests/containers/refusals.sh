#!/usr/bin/bash
# What the real root helper refuses about the kernel, the driver and the keys, with the real
# catalogue, in rootless containers of Fedora 44 and 45. Needs the network.
#
#   tests/containers/refusals.sh [44|45]...     default: both
#
# The helper is the one of the local RPM, as root, on its own analysis. Around it, everything is
# false: the card, the firmware and its keys, empty packages for the driver and the kernel, and the
# session of alice, that apply.sh opens for real. Nothing can be applied: the control of the DNF
# transactions is taken away, and an accepted list stops there.
# shellcheck disable=SC2016  # expanded in the container
set -euo pipefail
here="$(cd "$(dirname "$0")/../.." && pwd)"
# shellcheck source=tests/containers/common.sh
. "$here/tests/containers/common.sh"
# shellcheck source=tests/containers/leftovers/container.sh
. "$here/tests/containers/leftovers/container.sh"
versions=("$@")
[[ $# -gt 0 ]] || versions=(44 45)

find_shortcuts
work="$(mktemp -d)" container="pixodrome-refusals-$$" name=refusals
clean() {
    podman rm --force --ignore --time 0 "$container" > /dev/null
    rm -rf "$work"
}
trap clean EXIT
trap 'exit 130' INT TERM

AMD="0x1002 0x744c" NVIDIA="0x10de 0x2b85"

# What the helper answers to this list, one line for each reason.
ask_helper() {
    podman exec --env PKEXEC_UID=1000 "$container" /usr/libexec/pixodrome/pixodrome-helper "$@" \
        > "$work/answer" 2>> "$work/log" < /dev/null || true
    { echo "$*"; cat "$work/answer"; } >> "$work/log"
}
# The list, then the only reasons that the helper may give, in order.
refuses() {
    local what="$1" list="$2" reasons="$3"
    # shellcheck disable=SC2086
    ask_helper $list
    grep -qF "\"reasons\":[$reasons]" "$work/answer" || fail "$what: $list"
    ok "$what"
}
accepts() { refuses "$1" "$2" '{"code":"transactions-not-controlled"}'; }

waits_for_the_restart() {
    inside 'printf "{\"modifications\":[\"%s\"]}\n" "$1" > /run/pixodrome-restart.json' "$1" ||
        fail "the restart cannot be expected"
}

start_computer() {
    wait_for_memory "Fedora $version" || fail "the memory is short"
    prepare_image "$version" "dnf upgrade -y --refresh; dnf install -y $(requirements) rpm-build openssl kmod" ||
        fail "the image cannot be prepared"
    podman run --detach --rm --init --name "$container" --label "pixodrome-run=$$" \
        --security-opt unmask=/sys/firmware --tmpfs /sys/firmware:rw,notmpcopyup \
        --tmpfs /sys/class/tpm:rw,notmpcopyup --tmpfs /sys/class/iommu:rw,notmpcopyup \
        --tmpfs /sys/bus/pci/devices:rw,notmpcopyup \
        "$image" sleep infinity >> "$work/log" 2>&1 ||
        fail "the container cannot start"
    podman cp "$rpm" "$container:/root/pixodrome.rpm"
    inside 'dnf upgrade -y --refresh; dnf install -y /root/pixodrome.rpm rpm-build openssl kmod
        mkdir -p -m 750 /etc/pki/akmods/{certs,private}
        openssl req -new -x509 -newkey rsa:2048 -nodes -subj /CN=local -outform DER \
            -keyout /etc/pki/akmods/private/private_key.priv -out /etc/pki/akmods/certs/public_key.der
        mkdir -p /root/enrolled /sys/class/tpm/tpm0 /sys/class/iommu/ivhd0
        echo 2 > /sys/class/tpm/tpm0/tpm_version_major
        useradd alice
        mv /etc/dnf/libdnf5-plugins/actions.d/pixodrome.actions /root/' ||
        fail "the container cannot be prepared"
    podman cp "$here/tests/fake-mokutil" "$container:/usr/bin/mokutil"
    if has_shortcuts; then
        inside 'mv /usr/bin/skopeo /usr/bin/skopeo.real; mkdir -m 1777 /var/cache/inspected' || fail "no registry"
        podman cp "$here/tests/containers/skopeo-once.sh" "$container:/usr/bin/skopeo"
    fi
    # The display manager, whose child has the desktop.
    inside 'cat > /root/session <<"END"
#!/usr/bin/bash
echo $$ > /root/leader
env XDG_CURRENT_DESKTOP=GNOME sleep infinity &
wait
END
        cat > /usr/local/bin/loginctl <<"END"
#!/usr/bin/bash
case "$*" in *Display*) echo 1 ;; *Leader*) cat /root/leader ;; *) exit 1 ;; esac
END
        ln -sf /usr/local/bin/loginctl /usr/bin/loginctl
        # The module of the driver of the tests: its version, then who signed it.
        cat > /usr/bin/modinfo <<"END"
#!/usr/bin/bash
case "$*" in
    *version*) echo 1 ;;
    *sig_key*) cat /root/module-key 2> /dev/null ;;
    *sig_id*) [[ ! -e /root/module-key ]] || echo PKCS#7 ;;
    *) exit 1 ;;
esac
END
        chmod +x /root/session /usr/local/bin/loginctl /usr/bin/modinfo' || fail "no session"
    podman exec --detach "$container" /root/session
    install_show_keys
}

# The plan of alice, with these choices: what it sends to the helper, or the codes of its warnings.
ask_plan() {
    podman exec --user alice --env XDG_CURRENT_DESKTOP=GNOME "$container" pixodrome-cli plan --json "${@:2}" \
        > "$work/plan.json" 2>> "$work/log" || fail "no plan"
    python3 -I -c 'import json, sys
plan = json.load(open(sys.argv[1]))
if sys.argv[2] == "warnings": print(*(w["code"] for w in plan["warnings"]))
else: print(*(e["id"] for e in plan["retained"] + plan["leftovers"] if e["to_run"]))' "$work/plan.json" "$1"
}

# Only root can tell whether an unknown MOK key is the one of akmods. The first list is made without
# this answer: nothing starts, and the next plan has it.
unknown_key_of_another_program() {
    local list choice
    inside 'mv /etc/pki/akmods/certs/public_key.der /root/akmods.der
        openssl req -new -x509 -newkey rsa:2048 -nodes -subj /CN=other -outform DER \
            -keyout /dev/null -out /root/enrolled/other.der
        show-keys' || fail "no other key"
    list="$(ask_plan list --add akmods-key-removal)"
    [[ " $list " == *" akmods-key-removal "* ]] || fail "the removal is not in the list: $list"
    # shellcheck disable=SC2086
    ask_helper $list
    grep -q '{"code":"run-again"}\]' "$work/answer" || fail "nothing says to run it again"
    if grep -q transactions-not-controlled "$work/answer"; then fail "the list is accepted"; fi
    ok "a key that only root can recognize: the list is refused, and the same request can be made again"
    for choice in "" akmods-key-removal; do
        list="$(ask_plan list ${choice:+--add "$choice"})"
        [[ " $list " != *" akmods-key-removal "* ]] || fail "the key of another program would be removed: $list"
        accepts "the next plan is accepted, ${choice:-without any choice}" "$list"
    done
    [[ " $(ask_plan warnings) " == *" other-unknown-key "* ]] || fail "the other key is not announced"
    ok "it names the key of another program"
    inside '[[ $(stat -c %a /var/lib/pixodrome/no-local-key) == 644 && ! -s /var/lib/pixodrome/no-local-key ]]
        rm /root/enrolled/other.der
        mv /root/akmods.der /etc/pki/akmods/certs/public_key.der; show-keys' || fail "the key cannot come back"
}

try_version() {
    version="$1"
    : > "$work/log"
    start_computer
    show_card "$AMD"
    show_firmware 1
    unknown_key_of_another_program
    accepts "the entry of the protected games comes without the local key" eac-boot-entry
    refuses "but not with it in the list" "secure-boot-mok eac-boot-entry" \
        '{"code":"incompatible","ids":["secure-boot-mok","eac-boot-entry"]}'
    refuses "a CachyOS kernel needs the local key" kernel-cachyos-lto \
        '{"code":"missing-prerequisite","id":"kernel-cachyos-lto","candidates":["secure-boot-mok"]}'
    refuses "and this key has to be enrolled" "secure-boot-mok kernel-cachyos-lto" \
        '{"code":"awaiting-local-key","id":"kernel-cachyos-lto"}'
    waits_for_the_restart secure-boot-mok
    refuses "also if an earlier list asked for it" kernel-cachyos-lto \
        '{"code":"awaiting-local-key","id":"kernel-cachyos-lto"}'
    refuses "nor does the entry come once the local key is asked for" eac-boot-entry \
        '{"code":"incompatible-with-computer","id":"eac-boot-entry","with":"secure-boot-mok"}'
    inside 'rm /run/pixodrome-restart.json
        : > /sys/firmware/efi/efivars/SecureBoot-8be4df61-93ca-11d2-aa0d-00e098032b8c' || fail "no doubt"
    refuses "what depends on Secure Boot waits for an answer of the firmware" eac-boot-entry \
        '{"code":"undetermined","id":"eac-boot-entry","detections":["secure-boot"]}'
    accepts "but the kernel of Fedora can always come by default" kernel-fedora-default

    # The kernel that starts by default is the one that the local key signs.
    show_unknown_key
    make_package kernel-cachyos-lto 7.4.0 1 ""
    inside 'dnf install -y /root/rpms/kernel-cachyos-lto-*.rpm
        /usr/libexec/pixodrome/pixodrome-local-key publish' || fail "no kernel"
    refuses "the local key stays while a kernel that it signs may start by default" akmods-key-removal \
        '{"code":"missing-prerequisite","id":"akmods-key-removal","candidates":["kernel-fedora-default"]}'
    accepts "it leaves after the choice of the kernel of Fedora" "kernel-fedora-default akmods-key-removal"
    refuses "a kernel that is not signed yet does not start by default" kernel-cachyos-default \
        '{"code":"missing-prerequisite","id":"kernel-cachyos-default","candidates":["kernel-cachyos-local-signing"]}'

    inside 'dnf remove -y kernel-cachyos-lto; rm /root/enrolled/*; show-keys' || fail "the kernel stays"
    show_card "$NVIDIA"
    make_package terra-release 1 1 ""
    make_package xorg-x11-drv-nvidia 1 1 ""
    inside 'dnf install -y /root/rpms/{terra-release,xorg-x11-drv-nvidia}-*.rpm' || fail "no driver"
    refuses "the entry does not come next to a driver built here" eac-boot-entry \
        '{"code":"incompatible-with-computer","id":"eac-boot-entry","with":"nvidia-rpmfusion"}'
    refuses "the two drivers do not come together" "secure-boot-mok nvidia-driver nvidia-signed" \
        "$(echo '{"code":"missing-prerequisite","id":"nvidia-signed","candidates":["universal-blue-key"]}' \
            '{"code":"incompatible","ids":["secure-boot-mok","nvidia-signed"]}' \
            '{"code":"incompatible","ids":["nvidia-driver","nvidia-signed"]}' \
            '{"code":"awaiting-local-key","id":"nvidia-driver"}' | sed 's/} {/},{/g')"
    # The module has a signature, and this key is nowhere: refused. Nothing works that could be lost.
    inside 'echo 00:01 > /root/module-key' || fail "no signature"
    accepts "a driver that Secure Boot refuses is replaced at once" "universal-blue-key nvidia-signed"
    # The key of Fedora, that shim always has.
    inside 'openssl x509 -inform DER -in /root/fedora-ca.der -noout -serial |
        sed "s/serial=//; s/../&:/g; s/:$//" > /root/module-key' || fail "no key"
    accepts "the key of the next driver can always be asked for" universal-blue-key
    refuses "a driver that works stays until this key is confirmed" "universal-blue-key nvidia-signed" \
        '{"code":"awaiting-universal-blue-key","id":"nvidia-signed"}'

    # Without its base, rpm does not say what is installed.
    inside 'mv /usr/bin/rpm /usr/bin/rpm.real; printf "#!/usr/bin/bash\nexit 1\n" > /usr/bin/rpm
        chmod +x /usr/bin/rpm' || fail "rpm still answers"
    refuses "nor next to a driver that is only perhaps there" eac-boot-entry \
        '{"code":"perhaps-incompatible-with-computer","id":"eac-boot-entry","with":"nvidia-rpmfusion"}'
    inside '[[ -z $(ls -A /var/log/pixodrome) ]]; refute rpm.real -q nvidia-driver' || fail "something was applied"
    ok "nothing was applied"
    podman rm --force --time 0 "$container" > /dev/null
}

# The same package for both, as in package.sh.
"$here/packaging/build-rpm.sh" "$work/rpm"
rpm="$(echo "$work"/rpm/pixodrome-*.x86_64.rpm)"
try_versions "${versions[@]}"
echo "ok   everything, $(date +%F)"
