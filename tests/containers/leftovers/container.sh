# shellcheck shell=bash
# What the cases of leftovers.sh and release-upgrade.sh share: the container of a case, its false
# hardware, the plan, the commands of the catalogue and what is expected after them.
# To source, not to run.

ok() { echo "ok   Fedora $version, $name: $1"; }
fail() {
    echo "FAIL Fedora $version, $name: $1"
    echo "     The last lines of the log:"
    tail -n 40 "$work/log"
    exit 1
}

# What every case starts from: Fedora as it is today, with a group that the image lacks, but that
# every real machine has and that the commands of the catalogue upgrade. The arguments are options
# of "podman commit".
make_base() {
    # Not "podman build": one that is interrupted leaves its containers.
    podman run --detach --init --name "$container" --label "pixodrome-run=$$" \
        --volume "$run/packages-$version:/var/cache/libdnf5:z" "${faster[@]}" "$image:$version" sleep infinity > "$work/log" 2>&1 ||
        fail "the base cannot start"
    # Nothing runs the services here. The rest works without them.
    # shellcheck disable=SC2016
    inside 'mkdir -p /etc/dnf/libdnf5.conf.d && printf "[main]\nkeepcache=1\n" > /etc/dnf/libdnf5.conf.d/90-tests.conf
        printf "%s\n" "#!/usr/bin/bash" \
            "if [[ \$1 == @(start|stop|restart) ]]; then echo \"\$*\" >> /var/log/services-not-run; exit; fi" \
            "exec /usr/bin/systemctl \"\$@\"" > /usr/local/bin/systemctl
        chmod +x /usr/local/bin/systemctl
        dnf install -y --setopt=install_weak_deps=False @core libdnf5-plugin-actions
        mkdir -p /usr/libexec/pixodrome' || fail "the base cannot be made"
    if has_shortcuts; then
        podman cp "$here/tests/containers/shortcuts.sh" "$container:/root/"
        inside '/root/shortcuts.sh; install -d -m 1777 /var/cache/inspected' || fail "the base cannot be made"
    fi
    podman commit --quiet "$@" "$container" "$base" >> "$work/log" 2>&1 || fail "the base cannot be kept"
}

# A new container whose only graphics card is this one: "VENDOR DEVICE". Then more options
# of podman, if any.
start() {
    # --init: something must reap akmods, or it would seem to run for ever.
    # Neither the graphics cards, the firmware, the TPM nor the IOMMU of this machine can be
    # seen: the results must not depend on it.
    uname -r > "$work/osrelease"
    find_beginning
    podman run --detach --rm --init --name "$container" --label "pixodrome-run=$$" \
        --volume "$work/osrelease:/proc/sys/kernel/osrelease:ro,z" \
        --volume "$run/cpuinfo:/proc/cpuinfo:ro,z" --volume "$cache/images:/var/cache/images:z" \
        --volume "$work/packages:/var/cache/libdnf5:z" "${faster[@]}" \
        --security-opt unmask=/sys/firmware --tmpfs /sys/firmware:rw,notmpcopyup \
        --tmpfs /sys/class/tpm:rw,notmpcopyup --tmpfs /sys/class/iommu:rw,notmpcopyup \
        --tmpfs /sys/bus/pci/devices:rw,notmpcopyup "${@:2}" "$from" sleep infinity 6>&- > "$work/log"
    # As the installer of Fedora writes it: the startup menu follows the default kernel.
    [[ ${#begun[@]} -gt 0 ]] ||
        inside 'mkdir -p /etc/default; echo GRUB_DEFAULT=saved > /etc/default/grub' || fail "no startup menu"
    make_beginning
    podman cp "$cli" "$container:/usr/local/bin/pixodrome-cli"
    podman cp "$here/modifications.toml" "$container:/opt/modifications.toml"
    podman cp "$control" "$container:/usr/libexec/pixodrome/"
    podman cp "$here/packaging/pixodrome.actions" "$container:/etc/dnf/libdnf5-plugins/actions.d/"
    inside 'mkdir /sys/class/tpm/tpm0 /sys/class/iommu/ivhd0
        echo 2 > /sys/class/tpm/tpm0/tpm_version_major' || fail "the TPM and the IOMMU cannot be shown"
    show_card "$1"
}

# Most cases begin with the same packages, that they do not try: the beginning of this case, in
# beginnings, is made by the first one that needs it. It is kept as an image until the next day, or
# until the lists of the repositories change. Then "once" does not run these commands again, but
# only if the image has the very same ones, in the same order. Sets from, the image where the
# case starts, and begun, what this image has.
find_beginning() {
    local lists=("$work/packages"/{fedora,updates}-*/repodata/repomd.xml) found
    from="$base" begun=() beginning=""
    has_shortcuts && has_room_for_images || return 0
    [[ -n ${beginnings[$name]:-} && -e ${lists[0]} && -e ${lists[-1]} ]] || return 0
    beginning="localhost/pixodrome-leftovers-beginning:$version-$({
        echo "${beginnings[$name]}"
        declare -f start make_beginning beginning_commands first_commands versions_of
        podman image inspect --format '{{.Id}}' "$base"
        cat "${lists[@]}"
    } | sha256sum | cut -c 1-16)"
    # The cases that run side by side wait for the one that makes it.
    exec 6> "$run/lock-${beginning##*:}"
    flock 6
    # By its number: a case that fails takes its name away, below.
    found="$(podman image inspect --format '{{.Id}} {{index .Labels "pixodrome-begun"}}' "$beginning" 2> /dev/null)" || return 0
    exec 6>&-
    read -ra begun <<< "$found"
    from="${begun[0]}" begun=("${begun[@]:1}")
}
make_beginning() {
    local commands done=()
    [[ -n $beginning && $from == "$base" ]] || return 0
    mapfile -d '' -t commands < <(beginning_commands)
    for commands in "${commands[@]}"; do
        inside "$commands" || fail "the beginning cannot be made"
        done+=("$(sum_of "$commands")")
    done
    podman commit --quiet --change "LABEL pixodrome-day=$(date +%F)" --change "LABEL pixodrome-begun=\"${done[*]}\"" \
        "$container" "$beginning" >> "$work/log" 2>&1 || fail "the beginning cannot be kept"
    begun=("${done[@]}")
    exec 6>&-
}
# Perhaps the case fails because of it: the next one makes it again.
forget_beginning() { [[ -z ${beginning:-} ]] || podman untag "$beginning" > /dev/null 2>&1 || true; }
sum_of() { sha256sum <<< "$1" | cut -d ' ' -f 1; }
# The commands of each part of a beginning, as the case gives them to "once".
beginning_commands() {
    local part packages package release commands
    for part in ${beginnings[$name]}; do
        case $part in
            tools | menu | running) commands="$(first_commands "$part")" ;;
            running-release) commands="$(first_commands running "$of_the_release")" ;;
            *)  # The first or the last version of the kernel, then its packages.
                if [[ $part == first:* ]]; then release="$(versions_of kernel-core | head -n 1)"
                else release="$(versions_of kernel-core | tail -n 1)"; fi
                packages=""
                for package in $(tr , ' ' <<< "${part#*:}"); do packages+=" kernel-$package-$release"; done
                commands="$(first_commands kernel "${packages# }")" ;;
        esac
        printf '%s\0' "$commands"
    done
}
of_the_release="--setopt=updates.excludepkgs=kernel*"
# shellcheck disable=SC2016,SC2028  # for the container
first_commands() {
    case $1 in
        tools) echo 'dnf install -y skopeo mokutil grubby' ;;
        # grub2-editenv looks for the device of its file, which it calls "overlay" here, or "tmpfs".
        menu) echo 'dnf install -y --setopt=install_weak_deps=False grub2-tools systemd-udev
            mkdir -p /etc/dracut.conf.d /etc/kernel /boot/grub2 /boot/loader/entries
            echo dracut_rescue_image=no > /etc/dracut.conf.d/99-no-rescue.conf
            systemd-machine-id-setup; echo "root=UUID=test ro" > /etc/kernel/cmdline
            printf "GRUB_DEFAULT=saved\nGRUB_ENABLE_BLSCFG=true\n" > /etc/default/grub
            touch /overlay /tmpfs; grub2-editenv /boot/grub2/grubenv create' ;;
        kernel) echo "dnf install -y --setopt=install_weak_deps=False $2" ;;
        # No rescue entry: the kernel of the release of Fedora 44 lacks a file for it.
        running) echo 'mkdir -p /etc/dracut.conf.d
            echo "dracut_rescue_image=no" > /etc/dracut.conf.d/99-no-rescue.conf
            dnf install -y --setopt=install_weak_deps=False '"${2:-}"' kernel-core kernel-devel
            kernel="$(ls /usr/src/kernels)"
            test -d "/lib/modules/$kernel"' ;;
    esac
}
once() {
    local commands
    commands="$(first_commands "$@")"
    [[ ${#begun[@]} -gt 0 ]] || { inside "$commands"; return; }
    [[ ${begun[0]} == "$(sum_of "$commands")" ]] ||
        fail "the beginning of this case is not the one of its image: $commands"
    begun=("${begun[@]:1}")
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

# An empty package: NAME VERSION RELEASE, lines for its description, and perhaps the
# path of a file, which names a signer.
make_package() {
    # shellcheck disable=SC2016
    inside 'rpm -q rpm-build || dnf install -y rpm-build
        printf "%s\n" "Name: $1" "Version: $2" "Release: $3" "$4" "Summary: Test" "License: MIT" \
            "%description" "Test" "%install" "[ -z \"$5\" ] || install -D /root/signer \"%{buildroot}$5\"" \
            "%files" "$5" > "/root/$1.spec"
        echo "ublue kernel" > /root/signer
        rpmbuild -bb --define "_rpmdir /root/rpms" --define "_build_name_fmt %%{NAME}-%%{VERSION}-%%{RELEASE}.%%{ARCH}.rpm" \
            "/root/$1.spec"' "$1" "$2" "$3" "$4" "${5:-}" || fail "the package $1 cannot be made"
}

# The files of system/, where the package will put them, and three fake tools. The
# images are checked and downloaded by the real skopeo, but only once: the other containers
# wait for it.
install_pixodrome() {
    local file
    podman exec "$container" mkdir -p /usr/libexec/pixodrome /usr/share/pixodrome /root/enrolled
    podman cp "$here/system/keys" "$container:/usr/share/pixodrome/keys"
    for file in pixodrome-{nvidia-signed,mok,akmods-key,local-key,local-key-removal,personal-key,driver-kernel,fedora-kernel,driver-module,module-build,build-place,dnf-plan,default-kernel,kept-kernel,unfinished-driver,signatures,nouveau} 96-pixodrome-sign.install \
        96-pixodrome-nvidia-titles.install 97-pixodrome-eac.install 98-pixodrome-{driver,fedora}-default.install; do
        podman cp "$here/system/$file" "$container:/usr/libexec/pixodrome/"
    done
    once tools || fail "the tools cannot be installed"
    # shellcheck disable=SC2016
    inside '# In place of the real tools: the checks only look there.
        mv /usr/bin/skopeo /usr/bin/skopeo.real
        cat > /usr/bin/skopeo <<"END"
#!/usr/bin/bash
if [[ -e /root/old-image ]]; then
    if [[ " $* " == *" copy "* ]]; then target="${*: -1}"; exec cp -r /root/old-image "${target#dir:}"; fi
    # Its digest and its labels, as they are asked for.
    . /root/layer/rpms/kmods/nvidia-vars
    printf "%s\n" sha256:old "$KERNEL_VERSION" "{\"nvidia_akmod_evr\":\"3:100-1\"}"
    exit
fi
[[ " $* " == *" copy "* ]] || exec /usr/local/bin/skopeo-once "$@"
source="${*: -2:1}" target="${*: -1}"
kept="/var/cache/images/${source##*:}"
exec 7> "$kept.lock"
flock 7
if [[ ! -e $kept ]]; then
    rm -rf "$kept.part"
    /usr/bin/skopeo.real "${@:1:$#-1}" "dir:$kept.part" || { rm -rf "$kept.part"; exit 1; }
    mv "$kept.part" "$kept"
fi
ln -s "$kept" "${target#dir:}"
END
        # The container has no boot entry.
        printf "#!/usr/bin/bash\n%s\n" "if [[ \$1 == --default-kernel ]]; then cut -d= -f2 /root/default-kernel; else echo \"\$*\" > /root/default-kernel; fi" > /usr/bin/grubby
        chmod +x /usr/bin/{skopeo,grubby}' || fail "Pixodrome cannot be installed"
    podman cp "$here/tests/containers/skopeo-once.sh" "$container:/usr/local/bin/skopeo-once"
    podman cp "$here/tests/fake-mokutil" "$container:/usr/bin/mokutil"
    install_show_keys
    # The build of a module in a service of its own: here, only its user and its directory.
    # shellcheck disable=SC2016
    inside 'cat > /usr/bin/systemd-run <<"END"
#!/usr/bin/bash
for option; do
    case "$option" in --property=WorkingDirectory=*) cd "${option##*=}" ;; --) break ;; esac
    shift
done
exec runuser -u akmods "$@"
END
        chmod +x /usr/bin/systemd-run' || fail "nothing can build a module"
}

# UEFI, with Secure Boot (1) or without it (0), no enrolled key, and perhaps in
# Setup Mode (1).
show_firmware() {
    # shellcheck disable=SC2016
    inside 'cd "$(mkdir -p /sys/firmware/efi/{efivars,mok-variables} && echo /sys/firmware/efi/efivars)"
        global=8be4df61-93ca-11d2-aa0d-00e098032b8c
        printf "\6\0\0\0\\$1" > "SecureBoot-$global"
        printf "\6\0\0\0\\$2" > "SetupMode-$global"
        show-keys' "$1" "${2:-0}" || fail "the firmware cannot be shown"
}

# The lists of shim, as the real ones: the key of Fedora, which shim adds by itself, those that
# the fake mokutil enrolled, then those that it asks for. To run again once a test changes them.
install_show_keys() {
    podman cp "$here/tests/containers/leftovers/fedora-secure-boot-ca.der" "$container:/root/fedora-ca.der"
    # shellcheck disable=SC2016
    inside 'cat > /usr/local/bin/show-keys <<"END"
#!/usr/bin/bash
shim=605dab50-e046-4300-abb6-3dd810dd8b23
cd /sys/firmware/efi/efivars 2> /dev/null || exit 0
# Four bytes, the lowest first.
number() { local hex; hex="$(printf %08x "$1")"; printf "\x${hex:6:2}\x${hex:4:2}\x${hex:2:2}\x${hex:0:2}"; }
certificates() {
    local key size
    printf "\7\0\0\0"
    for key; do
        # Some tests enrol a file that is no certificate.
        [[ -e $key && $(od -An -t x1 -N 2 "$key" | tr -d " ") == 3082 ]] || continue
        size="$(stat -Lc %s "$key")"
        printf "\xa1\x59\xc0\xa5\xe4\x94\xa7\x4a\x87\xb5\xab\x15\x5c\x2b\xf0\x72"
        number $((size + 44)); number 0; number $((size + 16)); head -c 16 /dev/zero; cat "$key"
    done
}
certificates /root/fedora-ca.der /root/enrolled/* > "MokListRT-$shim"
# What the next start will ask, that only root can read.
umask 077
for request in "import MokNew" "delete MokDel"; do
    read -r option variable <<< "$request"
    mapfile -t requested < <(sed -n "s/^--$option //p" /root/requests 2> /dev/null)
    if [[ ${#requested[@]} -gt 0 ]]; then certificates "${requested[@]}" > "$variable-$shim"; else rm -f "$variable-$shim"; fi
done
END
        chmod +x /usr/local/bin/show-keys' || fail "the keys cannot be shown"
}

# Secure Boot is on, and the key of akmods is enrolled.
show_unknown_key() {
    show_firmware 1
    enrol_local_key
}

# The user confirmed the key of akmods on the MOK screen: shim lists its certificate.
enrol_local_key() {
    inside 'cp /etc/pki/akmods/certs/public_key.der /root/enrolled/akmods.der; show-keys' || fail "the key cannot be enrolled"
}

# Installs a kernel, and shows it as the running one instead of the one of the
# host: akmods builds the modules for it, and modinfo looks for them there.
use_installed_kernel() {
    once running "$@" || fail "the kernel cannot be installed"
    show_running_kernel "$(podman exec "$container" ls /usr/src/kernels)"
}
show_running_kernel() {
    # What the control of the transactions reads, and that only the host can write here.
    echo "$1" > "$work/osrelease"
    # shellcheck disable=SC2016
    inside 'kernel="$1"
        [[ -e /usr/bin/uname.real ]] || cp /usr/bin/uname /usr/bin/uname.real
        printf "#!/usr/bin/bash\nif [[ \$* == -r ]]; then echo %s; else exec /usr/bin/uname.real \"\$@\"; fi\n" "$kernel" > /tmp/uname
        # A module that is only the name of its signer has the key of Universal Blue.
        cat > /tmp/modinfo <<"END"
#!/usr/bin/bash
if [[ $1 == -k && -e /lib/modules/$2/nvidia-signer ]]; then
    if [[ $4 == sig_key ]]; then
        openssl x509 -inform DER -in /usr/share/pixodrome/keys/ublue-secure-boot.der -noout -serial | cut -d= -f2; exit
    fi
    exec cat "/lib/modules/$2/nvidia-signer"
fi
END
        printf "exec -a modinfo /usr/bin/kmod -k %s \"\$@\"\n" "$kernel" >> /tmp/modinfo
        install -m 755 /tmp/uname /usr/bin/uname
        install -m 755 /tmp/modinfo /usr/local/bin/modinfo' "$1" || fail "the kernel cannot be shown as the running one"
}

# "! command" would not end a script run with "bash -e".
refute='refute() { if "$@"; then echo "succeeds: $*"; return 1; fi; }'
# Runs a script as root in the container, as the commands of the catalogue: with a
# code for the MOK screen on the input.
inside() { podman exec --interactive --env TARGET_USER=root "$container" bash -e -c "$refute; $1" bash "${@:2}" >> "$work/log" 2>&1 <<< bcdfgh; }

# The same for the commands of the catalogue: the identifier that declares what may be
# removed, then the commands. And what may be removed, if an earlier plan said it.
as_pixodrome() {
    local removes last status=0
    removes="${3-$(ask removes "$1")}" || fail "no plan"
    last="$(podman exec "$container" dnf history list --json)"
    # shellcheck disable=SC2016
    inside 'rm -rf /run/control; mkdir -p -m 700 /run/control
        printf "%s\n" "$1" > /run/control/removes
        PIXODROME_TRANSACTIONS=/run/control exec bash -e -c "$2"' "$removes" "$2" || status=$?
    podman exec "$container" sh -c 'cat /run/control/transactions.jsonl 2> /dev/null || true' > "$work/transactions"
    podman exec "$container" sh -c 'dnf history info --json 1..last' > "$work/history"
    python3 -I - "$work/transactions" "$work/history" "$last" "$1" "${blocked:-}" <<'END' || fail "the control of $1"
import json, sys
records = [json.loads(line) for line in open(sys.argv[1])]
last = max((done["id"] for done in json.loads(sys.argv[3])), default=0)
changes = lambda packages: sorted({(p["action"], p["nevra"]) for p in packages})
allowed = [changes(record["changes"]) for record in records if not record["refusal"]]
for record in records:
    transaction = record["transaction"]
    names = sorted({p["name"] for p in transaction["removed"]})
    if names: print(f"     {sys.argv[4]}, removals:", *names, f"({'refused' if record['refusal'] else 'accepted'})")
wrong = [d for d in json.load(open(sys.argv[2])) if d["id"] > last and changes(d["packages"]) not in allowed]
for done in wrong: print("     not recorded:", done["description"])
sys.exit(bool(wrong) or any(record["refusal"] for record in records) != bool(sys.argv[5]))
END
    return "$status"
}

packages() { podman exec "$container" rpm -qa --qf '%{name}.%{arch}\n' | sort -u; }

# With the versions and the dates of installation.
everything() { podman exec "$container" rpm -qa --qf '%{nevra} %{installtime}\n' | sort; }

# After commands that failed: at most, what builds the module of the driver of Terra came.
everything_stays() {
    local changes
    changes="$(everything | comm -3 "$work/everything" -)"
    [[ $1 != nvidia-driver* ]] || changes="$(grep -vP '^\t' <<< "$changes" || true)"
    [[ -z $changes ]] || fail "the failed commands of $1 changed the packages: $changes"
}

prepare() {
    inside "set -o pipefail; $1" || fail "the leftover cannot be installed"
    packages > "$work/before"
}

# Asks the plan, through the command, for one fact.
ask() {
    podman exec --user "$asker" --env XDG_CURRENT_DESKTOP=GNOME "$container" \
        pixodrome-cli plan --json --catalogue /opt/modifications.toml "${choices[@]}" > "$work/plan.json"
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
elif kind == "fedora":
    print(plan["fedora"])
elif kind == "done":
    print(*(id for id, entry in retained.items() if entry["state"]["code"] == "done"))
elif kind == "retained":
    # Those that are retained among these, in the order of the plan.
    print(*(id for id in retained if id in sys.argv[3:]))
elif kind == "cachyos":
    # The one that this computer can have: the plan shows no other.
    print(*(entry["id"] for entry in plan["excluded"] if entry["title"] == "CachyOS Kernel"))
elif kind == "blocked":
    blocked = [w for w in plan["warnings"] if w["code"] == "eac-entry-blocked"]
    print(*(word for w in blocked for word in [w["id"], *(o["option"] for o in w["options"])]))
elif kind == "state":
    print(retained[wanted]["state"]["code"])
elif kind == "to-run":
    # With what it needs, in the order of the plan.
    needed, left = set(), [wanted]
    while left:
        needed.add(id := left.pop())
        left += retained[id]["requires"]
        # One of several is enough: those that are retained.
        for field in ("requires_if_secure_boot", "requires_if_nvidia"):
            left += [other for other in retained[id].get(field, []) if other in retained]
    print(*(id for id, entry in retained.items() if id in needed and entry["to_run"]))
elif kind == "former-key":
    # What comes next to do without the personal key, then what it signed.
    print(*(word for w in plan["warnings"] if w["code"] == "former-personal-key" for word in [w["next"]["code"], *w["signed"]]))
elif kind == "former-modules":
    # Already root here.
    print(*(w["rebuild_modules_command"].replace("sudo ", "") for w in plan["warnings"] if w["code"] == "former-personal-key"))
elif kind == "former-driver":
    print(*(w["next"]["command"].removeprefix("sudo ") for w in plan["warnings"] if w["code"] == "former-personal-key"))
elif kind == "later":
    print(*(w["after"] for w in plan["warnings"] if w["code"] == "eac-entry-later"))
elif kind == "applied":
    excluded = {entry["id"]: entry for entry in plan["excluded"]}
    print("yes" if (excluded[wanted]["state"] or {}).get("code") in ("done", "update-available") else "no")
elif kind == "replaced":
    # It is there, and this plan installs another one of its group.
    entry = next((e for e in plan["excluded"] if e["id"] == wanted), {})
    # Without its module, its state is "to-do", and this warning tells that it is there.
    is_incomplete = any(w["code"] == "driver-module-missing" for w in plan["warnings"])
    is_there = is_incomplete or (entry.get("state") or {}).get("code") in ("done", "update-available")
    reasons = [entry["reason"], *entry["other_reasons"]] if is_there else []
    others = [reason["retained"] for reason in reasons if reason["code"] == "other-choice"]
    print(*(by for by in others if by in retained and retained[by]["to_run"]))
elif kind == "staying":
    print(*(id for w in plan["warnings"] if w["code"] == "applied-incompatible" and w["applied"] == wanted for id in w["with"]))
elif kind == "former-fedora-kernel":
    # The kernel that stayed the one of the former version of Fedora, and what this plan makes of it.
    print(*(word for w in plan["warnings"] if w["code"] == "kernel-of-former-fedora"
            for word in (w["kernel"], w["kernel_fedora"], "replaced" if w["replaced"] else "stays")))
elif kind == "warnings":
    print(*(warning["code"] for warning in plan["warnings"]))
elif kind == "commands":
    print(retained[wanted]["commands"])
elif kind == "removes":
    leftovers = {entry["id"]: entry for entry in plan["leftovers"]}
    print(*(retained.get(wanted) or leftovers[wanted])["removes"], sep="\n")
END
}

expect_plan() {
    local question answer
    read -ra question <<< "$1"
    answer="$(ask "${question[@]}")" || fail "no plan"
    [[ $answer == "$2" ]] || fail "$1: expected $2, got $answer"
    ok "$1: $2"
}

# Adds the CachyOS kernel, which is never selected at first, to the choices, and names it in
# $kernel.
# shellcheck disable=SC2034
add_cachyos_kernel() {
    kernel="$(ask cachyos)" || fail "no plan"
    [[ $kernel == kernel-cachyos-* ]] || fail "one CachyOS kernel expected, got '$kernel'"
    expect_plan "retained $kernel cachyos-settings kernel-cachyos-default" ""
    choices+=(--add "$kernel")
    expect_plan "retained $kernel" "$kernel"
}

# Runs the commands of a modification, after those of what it needs. They are those of one plan, as
# in an application: once its key is requested, the next plan makes some drivers wait.
apply() {
    local commands removes
    commands="$(ask commands "$1")" || fail "no plan"
    removes="$(ask removes "$1")" || fail "no plan"
    apply_needs "$1"
    as_pixodrome "$1" "$commands" "$removes" || fail "the commands of $1 failed"
    ok "the commands of $1 succeed"
    expect "dnf check finds no problem" "dnf check"
}

# The same, when the commands of the modification itself must fail.
apply_in_vain() {
    local commands
    apply_needs "$1"
    commands="$(ask commands "$1")" || fail "no plan"
    if as_pixodrome "$1" "$commands"; then fail "the commands of $1 succeeded"; fi
    ok "the commands of $1 fail"
}

# Runs the commands of what a modification needs.
apply_needs() {
    local ids
    ids="$(ask to-run "$1")" || fail "no plan"
    [[ " $ids " == *" $1 "* ]] || fail "$1 is not to run"
    apply_needs_only "$1"
}
# The same for a modification that is done itself.
apply_needs_only() {
    local ids id commands
    ids="$(ask to-run "$1")" || fail "no plan"
    for id in $ids; do
        [[ $id != "$1" ]] || continue
        commands="$(ask commands "$id")" || fail "no plan"
        as_pixodrome "$id" "$commands" || fail "the commands of $id failed"
        ok "the commands of $id succeed"
    done
}

# Runs the own commands of a leftover.
apply_leftover() {
    local commands
    commands="$(ask leftover-commands "$1")" || fail "$1 is not to run"
    as_pixodrome "$1" "$commands" || fail "the commands of $1 failed"
    ok "the commands of $1 succeed"
    expect "dnf check finds no problem" "dnf check"
}

# The own commands of a leftover fail, and not one package changes.
expect_refused() {
    local commands
    commands="$(ask leftover-commands "$1")" || fail "$1 is not to run"
    everything > "$work/everything"
    if as_pixodrome "$1" "$commands"; then fail "the commands of $1 take another package with it"; fi
    tail -n 5 "$work/log" | grep -q "needs-the-" || fail "the commands of $1 failed for another reason"
    everything | cmp -s "$work/everything" - || fail "the failed commands of $1 changed the packages"
    ok "the commands of $1 fail and change nothing when another package needs it"
}

# Runs the commands of a modification that is already done.
run_again() {
    local commands
    commands="$(ask commands "$1")" || fail "no plan"
    as_pixodrome "$1" "$commands" || fail "the commands of $1 failed the second time"
    ok "the commands of $1 succeed again"
}

expect() { if inside "$2" "${@:3}"; then ok "$1"; else fail "not true: $1"; fi; }
expect_installed() { expect "$1 is installed" "rpm -q $1"; }

# The packages that are gone since the preparation: these ones and no other.
expect_removed() {
    local gone expected
    gone="$(packages | comm -23 "$work/before" - | xargs)"
    expected="$(printf '%s\n' "$@" | sort | xargs)"
    [[ $gone == "$expected" ]] || fail "expected to remove only $expected, removed $gone"
    ok "only removes ${expected:-nothing}"
}
