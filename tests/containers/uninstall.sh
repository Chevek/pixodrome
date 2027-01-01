#!/usr/bin/bash
# Installs then uninstalls each software of the real catalogue, in rootless containers of Fedora
# 44 and 45, and compares the packages and the data of the user before and after. Needs the network.
#
#   tests/containers/uninstall.sh [--only-resolve] [44|45]...     default: both
#
# --only-resolve: DaVinci Resolve, then the converter that comes with it, and nothing else.
#
# The launcher of Epic Games is a false AppImage: tests/fake-appimage makes it. The file of DaVinci
# Resolve is false too: tests/fake-resolve.
#
# The local RPM, its helper started by the real pkexec, the real DNF and the real packages. As in
# apply.sh, a polkit rule of the container answers for the administrator. The software is never
# started: other programs take its name.
# shellcheck disable=SC2016  # expanded in the container
set -euo pipefail
here="$(cd "$(dirname "$0")/../.." && pwd)"
# shellcheck source=tests/containers/common.sh
. "$here/tests/containers/common.sh"
only_resolve=
if [[ ${1:-} == --only-resolve ]]; then only_resolve=1; shift; fi
versions=("$@")
[[ $# -gt 0 ]] || versions=(44 45)

find_shortcuts
work="$(mktemp -d)" container="pixodrome-uninstall-$$"
clean() {
    podman rm --force --ignore --time 0 "$container" > /dev/null
    rm -rf "$work"
}
trap clean EXIT
trap 'exit 130' INT TERM

ok() { echo "ok   Fedora $version: $1"; }
fail() {
    echo "FAIL Fedora $version: $1" >&2
    tail -n 60 "$work/log" >&2
    explain_inotify >&2
    exit 1
}
refute='refute() { if "$@"; then echo "succeeds: $*"; return 1; fi; }'
inside() { podman exec "$container" bash -euo pipefail -c "$refute; $1" bash "${@:2}" >> "$work/log" 2>&1; }

# Runs uninstall in the session of alice, who answers $answer, and expects this exit code.
answer=""
uninstall() {
    local expected="$1" code=0
    shift
    podman exec --interactive --user alice "$container" \
        pixodrome-cli uninstall "$@" > "$work/output" 2>&1 <<< "$answer" || code=$?
    cat "$work/output" >> "$work/log"
    [[ $code == "$expected" ]] || fail "uninstall $* ends with $code instead of $expected"
}
shown() { grep -qF -- "$1" "$work/output" || fail "not shown: $1"; }

# What the helper answers by itself, without the interface. The end of its input would stop it.
helper() {
    podman exec --env PKEXEC_UID=1000 "$container" bash -c \
        '/usr/libexec/pixodrome/pixodrome-helper "$@" < <(exec sleep 900 2> /dev/null)' bash "$@" \
        > "$work/output" 2>> "$work/log" || true
    cat "$work/output" >> "$work/log"
}

names() { podman exec "$container" rpm -qa --qf '%{name}.%{arch}\n' | sort -u; }
whole() { podman exec "$container" rpm -qa --qf '%{nevra} %{installtime}\n' | sort; }

# What the user made with the software, one folder of games being on another disk.
create_data() {
    inside 'install -d -o alice -g alice /srv/games' || fail "no other folder"
    podman exec --user alice --workdir /home/alice "$container" bash -euo pipefail -c '
        mkdir -p .local/share/Steam/steamapps .config/OpenRGB .config/fastfetch/closed /srv/games/steamapps \
            .var/app/com.obsproject.Studio/config
        head -c 4M /dev/urandom > .var/app/com.obsproject.Studio/config/scenes
        head -c 5M /dev/urandom > .local/share/Steam/steamapps/game
        head -c 3M /dev/urandom > /srv/games/steamapps/game
        head -c 2M /dev/urandom > .config/OpenRGB/test.orp
        printf "\t\t\"path\"\t\t\"%s\"\n" /home/alice/.local/share/Steam /srv/games \
            > .local/share/Steam/steamapps/libraryfolders.vdf
        chmod 000 .config/fastfetch/closed' >> "$work/log" 2>&1 || fail "no data"
}
data() {
    podman exec "$container" bash -c 'find /home/alice/{.local/share/Steam,.config,.var} /srv/games \
        -printf "%p %m %u %T@ " \( -type f -exec sha256sum {} \; -o -printf "\n" \)' | sort
}

# Uninstalls this software: only these packages leave, and nothing else changes.
leaves() {
    local id="$1" before after left files
    shift
    before="$(whole)" files="$(data)"
    uninstall 0 "$id" --yes
    after="$(whole)"
    left="$(comm -23 <(echo "$before") <(echo "$after") | sed 's/-[0-9].*//' | sort -u | xargs)"
    [[ $left == "$*" ]] || fail "$id: what left is \"$left\" instead of \"$*\""
    [[ -z $(comm -13 <(echo "$before") <(echo "$after")) ]] || fail "$id: other packages changed"
    shown "): uninstalled"
    shown "Still on this computer: your own files and settings, and the other packages"
    [[ $(data) == "$files" ]] || fail "$id: the data of the user changed"
    if podman exec "$container" grep -rF /home/alice /var/log/pixodrome >> "$work/log"; then
        fail "root notes the home directory"
    fi
    ok "$id is uninstalled, and only: $left. The data of the user stay"
}
# This is said twice: before it leaves, and in the report.
twice() {
    [[ $(grep -cxF -- "   - $1" "$work/output") == 2 ]] || fail "not said twice: $1"
}
said_twice() { [[ $(grep -cF -- "$1" "$work/output") == 2 ]] || fail "not said twice: $1"; }
steam_leaves() {
    leaves steam "$@"
    twice "games, their saves and settings, 5.0 MiB: /home/alice/.local/share/Steam"
    twice "games in another folder, 3.0 MiB: /srv/games/steamapps"
    [[ $(grep -c '^   - .*: /' "$work/output") == 4 ]] || fail "other data are said"
    ok "Steam: where the games stay, and their size"
}

flatpaks() { podman exec "$container" flatpak list --system --columns=ref,origin | sort; }
# OBS Studio and its plugins come from Flathub, and the library that captures games from Fedora.
obs_studio() {
    local obs=com.obsproject.Studio library=obs-studio-plugin-vkcapture-hook-libs installed before
    # Flatpak refuses to replace a plugin of another repository: one that really fails.
    inside "dnf install -y flatpak
        flatpak remote-add --system --if-not-exists flathub https://dl.flathub.org/repo/flathub.flatpakrepo
        flatpak install --system --noninteractive --no-deps flathub org.gnome.Calculator
        flatpak remote-add --system other https://dl.flathub.org/repo/flathub.flatpakrepo
        flatpak install --system --noninteractive other $obs.Plugin.DroidCam" || fail "Flatpak is not ready"
    before="$(flatpaks | grep -v "$obs")"
    helper third-party-repositories obs-studio
    grep -qF '"outcome":{"code":"parts-missing","parts":["plugin DroidCam"]}' "$work/output" ||
        fail "the plugin that failed is not named"
    ok "a plugin that fails is named, and OBS Studio is there"
    inside "flatpak uninstall --system --noninteractive $obs.Plugin.DroidCam
        flatpak remote-delete --system other" || fail "the other repository stays"
    helper third-party-repositories obs-studio
    grep -qF '"id":"obs-studio","outcome":{"code":"applied"}' "$work/output" || fail "it is not tried again"
    inside "rpm -q $library.x86_64 $library.i686
        refute rpm -q obs-studio; refute rpm -q obs-studio-plugin-vkcapture" || fail "wrong packages"
    installed="$(flatpaks)"
    [[ $(grep "$obs" <<< "$installed" | grep -c "flathub$") == 9 ]] || fail "not all from Flathub: $installed"
    ok "the next application brings it: eight plugins from Flathub, without the OBS Studio of Fedora"

    open_program obs
    is_kept obs-studio "obs-studio is open" software-open
    close_program
    # Added by the user, who even asked Flatpak to keep it.
    inside "flatpak install --system --noninteractive flathub $obs.Plugin.SceneSwitcher
        flatpak pin --system runtime/$obs.Plugin.SceneSwitcher/x86_64/stable" || fail "no other plugin"
    leaves obs-studio "$library"
    twice "scenes and settings, 4.0 MiB: /home/alice/.var/app/$obs"
    shown "all its plugins, even those that you added yourself"
    # The other Flatpak, and all the runtimes.
    [[ $(flatpaks) == "$(grep -v "$obs" <<< "$installed")" ]] || fail "wrong Flatpaks: $(flatpaks)"
    [[ -z $(comm -23 <(echo "$before") <(flatpaks)) ]] || fail "another Flatpak left"
    inside 'env OBS_VKCAPTURE=1 true' || fail "a game with the line cannot start"
    ok "all the plugins leave, and no other Flatpak"

    helper obs-studio
    [[ $(flatpaks) == "$installed" ]] || fail "installed again, it is not the same: $(flatpaks)"
    leaves obs-studio "$library"
    twice "scenes and settings, 4.0 MiB: /home/alice/.var/app/$obs"
    ok "installed again, it is the same"
}

# The user does not have to know where it comes from: the packages of Fedora, then its Flatpak.
obs_studio_of_fedora() {
    local obs=com.obsproject.Studio library=obs-studio-plugin-vkcapture-hook-libs before
    local packages=(obs-studio obs-studio-libs obs-studio-plugin-vkcapture "$library" obs-studio-plugin-webkitgtk)
    inside "dnf install -y --setopt=install_weak_deps=False ${packages[*]}
        printf '%s\\n' 'Name: needs-obs' 'Version: 1' 'Release: 1' 'Summary: Test' 'License: MIT' \
            'BuildArch: noarch' 'Requires: obs-studio-libs' '%description' 'Test' '%files' > /root/needs-obs.spec
        rpmbuild -bb --define '_rpmdir /root/rpms' /root/needs-obs.spec
        dnf install -y /root/rpms/noarch/needs-obs-*.rpm
        runuser -u alice -- mkdir -p /home/alice/.config/obs-studio
        runuser -u alice -- cp /home/alice/.var/app/$obs/config/scenes /home/alice/.config/obs-studio/" ||
        fail "no OBS Studio of Fedora"
    before="$(whole)"
    uninstall 8 obs-studio --yes
    shown "obs-studio-libs is needed by (installed) needs-obs"
    [[ $(whole) == "$before" ]] || fail "the packages changed"
    ok "nothing of the OBS Studio of Fedora leaves if another package needs it"
    inside "dnf remove -y --setopt=clean_requirements_on_remove=0 needs-obs" || fail "it stays"
    leaves obs-studio "${packages[@]}"
    twice "scenes and settings, 4.0 MiB: /home/alice/.config/obs-studio"
    said_twice "OBS Studio from the packages of Fedora keeps its scenes"
    is_kept obs-studio "obs-studio is not installed" not-installed

    # A session bus: Flatpak needs it for this repository.
    inside "flatpak remote-add --system --if-not-exists fedora oci+https://registry.fedoraproject.org
        dbus-run-session flatpak install --system --noninteractive --no-deps fedora $obs $obs.Plugin.DroidCam
        mv /var/lib/flatpak/app/$obs/current/active/deploy /root/deploy" || fail "no Flatpak of Fedora"
    is_kept obs-studio "whether obs-studio is installed is undetermined" installed-undetermined
    inside "mv /root/deploy /var/lib/flatpak/app/$obs/current/active/deploy" || fail "it is not back"
    leaves obs-studio
    twice "scenes and settings, 4.0 MiB: /home/alice/.var/app/$obs"
    said_twice "OBS Studio from the Flatpaks of Fedora keeps its scenes"
    ! grep -i replaced "$work/output" || fail "it is said to be replaced"
    ! flatpaks | grep "$obs" || fail "a Flatpak of it stays"
    ok "the OBS Studio of Fedora leaves too, as packages or as a Flatpak"
}

# Tries to uninstall this software, by the interface then by root alone: nothing changes.
is_kept() {
    local id="$1" text="$2" code="$3" before
    before="$(whole)"
    uninstall 7 "$id" --yes
    shown "Not uninstalled: $text"
    helper --uninstall "$id"
    grep -qF "{\"event\":\"refused\",\"format\":1,\"reasons\":[{\"code\":\"$code\"" "$work/output" ||
        fail "$id: root does not answer $code"
    [[ $(whole) == "$before" ]] || fail "$id: the packages changed"
    ok "refused by both: $text"
}

start_computer() {
    # systemd takes over once everything is installed.
    wait_for_memory "Fedora $version" || fail "the memory is short"
    # The commands of the catalogue upgrade the group core, that this image lacks.
    prepare_image "$version" "dnf upgrade -y --refresh; dnf install -y --setopt=install_weak_deps=False @core
        dnf install -y $(requirements) systemd dbus-daemon rpm-build" ||
        fail "the image cannot be prepared"
    podman run --detach --rm --systemd=always --name "$container" "$image" \
        bash -c 'until [[ -e /ready ]]; do sleep 0.1; done; exec /sbin/init' >> "$work/log" 2>&1 ||
        fail "the container cannot start"
    podman cp "$rpm" "$container:/root/pixodrome.rpm"
    inside "dnf upgrade -y --refresh; dnf install -y /root/pixodrome.rpm systemd dbus-daemon rpm-build
        # It asks for more isolation than this container can give.
        ln -s /dev/null /etc/systemd/system/polkit.service
        useradd -G wheel alice
        cat > /etc/polkit-1/rules.d/00-test.rules <<END
polkit.addRule(function(action, subject) {
    if (action.id == \"io.github.chevek.pixodrome.apply\" && subject.user == \"alice\") return \"yes\";
});
END" || fail "the container cannot be prepared"
    wait_for_inotify || fail "systemd cannot start"
    inside 'touch /ready
        for _ in {1..100}; do busctl status org.freedesktop.login1 && break; sleep 0.2; done
        systemd-run --unit=polkitd-test /usr/lib/polkit-1/polkitd --no-debug
        for _ in {1..50}; do
            pkaction --action-id io.github.chevek.pixodrome.apply && exit; sleep 0.2
        done
        exit 1' || fail "polkit does not know the action"
    inotify_is_taken
}

# alice runs a program of this name, of which pgrep only knows the beginning if it is long.
open_program() {
    inside 'install -D /usr/bin/sleep "/home/alice/programs/$1"
        systemd-run --unit=program --uid=alice "/home/alice/programs/$1" 1000; sleep 0.5; pgrep -x "$2"' "$1" "${2:-$1}" ||
        fail "$1 cannot be open"
}
close_program() { inside 'systemctl stop program' || fail "the program stays open"; }

# What alice has, but not the list of the links that the system makes from the menu entries, nor what
# DNF keeps when it looks for updates.
home() {
    podman exec "$container" find /home/alice -not -name mimeinfo.cache -not -path '*/.local/state/*' \
        -not -path '/home/alice/.cache/*' -type f | sort
}
same_home() { diff <(echo "$1") <(echo "$2") >> "$work/log"; }
as_alice() { inside 'runuser -u alice -- bash -euo pipefail -c "$1"' "$1"; }

# The catalogue only has the entries whose identifier begins like this (a regular expression): the
# rest of the plan is not the subject.
only_have() {
    { echo 'format = 1'; echo; awk -v id="$1" '/^\[\[(modification|leftover)\]\]/ { entry = $0; kept = 0; next }
        entry != "" { kept = $0 ~ "^id = \"(" id ")"; if (kept) print entry; entry = "" } kept' "$here/modifications.toml"
    } > "$work/catalogue.toml"
    podman cp "$work/catalogue.toml" "$container:/usr/share/pixodrome/modifications.toml"
}
have_all() { podman cp "$here/modifications.toml" "$container:/usr/share/pixodrome/modifications.toml"; }

# Without root: its file, given by alice, then the links that it opens, then nothing of it is left.
try_epic_games() {
    local before after packages logs folder=/home/alice/.local/share/pixodrome/epic-games
    podman cp "$here/tests/fake-appimage" "$container:/usr/local/bin/"
    as_alice '/tmp/repository/tests/epic-games.sh' || fail "tests/epic-games.sh fails with the tools of this Fedora"
    ok "the script of the launcher, with the tools of this Fedora"

    only_have epic-games
    as_alice 'mkdir -p ~/Downloads ~/.local/share/com.epicgames.eglv2 ~/Games/One
        echo settings > ~/.local/share/com.epicgames.eglv2/settings; echo game > ~/Games/One/game' || fail "no data"
    before="$(home)" packages="$(whole)" logs="$(podman exec "$container" ls /var/log/pixodrome)"
    as_alice 'fake-appimage ~/Downloads/EpicGamesLauncher-x86_64.AppImage
        cp ~/Downloads/EpicGamesLauncher-x86_64.AppImage ~/Mine.AppImage' || fail "no AppImage"
    podman exec --interactive --user alice "$container" pixodrome-cli apply --add epic-games \
        > "$work/output" 2>&1 <<< $'y\ny' || { cat "$work/output" >> "$work/log"; fail "it is not applied"; }
    cat "$work/output" >> "$work/log"
    shown "Nothing proves where a file comes from"
    shown "- Epic Games Launcher (epic-games): applied"
    inside 'desktop-file-validate /home/alice/.local/share/applications/pixodrome-epic-games.desktop
        [[ ! -e /home/alice/Downloads/EpicGamesLauncher-x86_64.AppImage ]]' || fail "the entry or the file is wrong"
    # bash, which the false one is, first runs this.
    inside 'echo "tr \"\\0\" \" \" < /proc/\$\$/cmdline > /tmp/opened" > /tmp/note
        runuser -u alice -- env BASH_ENV=/tmp/note gio open com.epicgames.launcher://apps/one
        for _ in {1..50}; do [[ -s /tmp/opened ]] && break; sleep 0.1; done
        [[ $(cat /tmp/opened) == "$1/EpicGamesLauncher-x86_64.AppImage com.epicgames.launcher://apps/one " ]]
        [[ $(runuser -u alice -- xdg-mime query default x-scheme-handler/com.epicgames.launcher) == pixodrome-epic-games.desktop ]]' \
        "$folder" || fail "a link does not open the launcher"
    ok "the launcher of Epic Games is in the menu, and opens its links"

    inside 'mv /home/alice/.local/share/applications/pixodrome-epic-games.desktop /root/' || fail "no entry"
    podman exec --user alice "$container" pixodrome-cli apply --add epic-games --yes > "$work/output" 2>&1 ||
        fail "it is not repaired"
    shown "- Epic Games Launcher (epic-games): applied"
    inside 'cmp /root/pixodrome-epic-games.desktop /home/alice/.local/share/applications/pixodrome-epic-games.desktop' ||
        fail "the entry is not the same"
    ok "a missing entry is repaired without the file"

    have_all
    inside 'systemd-run --unit=program --uid=alice "$1/EpicGamesLauncher-x86_64.AppImage" -c "sleep 1000; true"
        sleep 0.5' "$folder" || fail "it cannot be open"
    is_kept epic-games "epic-games is open" software-open
    close_program
    uninstall 7 epic-games
    ! grep -F "Easy Anti-Cheat" "$work/output" || fail "a service that is not there is told"
    inside 'printf "[Service]\nExecStart=/usr/bin/true\n" > /etc/systemd/system/easyanticheat_eos.service'
    uninstall 0 epic-games --yes
    for text in "The Easy Anti-Cheat service stays on this computer" "The shortcuts that the launcher made"; do
        said_twice "$text"
    done
    # A directory takes no space on Btrfs, but 4 KiB on ext4.
    size="$(podman exec "$container" du --summarize --block-size=1K /home/alice/Games | cut -f 1)"
    twice "games, perhaps with those of other launchers, $size.0 KiB: /home/alice/Games"
    after="$(home)"
    same_home "$(sort <<< "$before"$'\n'/home/alice/Mine.AppImage)" "$after" || fail "something of it stays, or something else left"
    inside '[[ ! -e /home/alice/.local/share/pixodrome ]]
        [[ -z $(runuser -u alice -- xdg-mime query default x-scheme-handler/com.epicgames.launcher) ]]' ||
        fail "a link still leads to it"
    # Only the start of its file is left, and nothing recognises it any more.
    as_alice 'cp ~/Mine.AppImage ~/Copy.AppImage
        /usr/libexec/pixodrome/pixodrome-epic-games install ~/Copy.AppImage
        truncate -s 1M "$HOME/.local/share/pixodrome/epic-games/EpicGamesLauncher-x86_64.AppImage"
        ! /usr/libexec/pixodrome/pixodrome-epic-games kept' || fail "the launcher is not cut"
    uninstall 0 epic-games --yes
    [[ $(home) == "$after" ]] || fail "something stays of a launcher that was cut"
    uninstall 7 epic-games --yes
    shown "epic-games is not installed"
    ok "a launcher that was cut leaves too"
    [[ $(whole) == "$packages" ]] || fail "the packages changed"
    [[ $(podman exec "$container" ls /var/log/pixodrome) == "$logs" ]] || fail "root did something"
    ok "the launcher of Epic Games leaves without root. The games, the settings and another AppImage stay"
}

# Its packages by root, then the rest by alice alone, from the false file that she gives.
# This computer may have no graphics card: crates/engine/tests/davinci_resolve.rs tries each one.
only_have_resolve() {
    only_have "davinci-resolve${1:-}"
    sed -i '/^requires_any = /d; /^notice_if_only = /d' "$work/catalogue.toml"
    podman cp "$work/catalogue.toml" "$container:/usr/share/pixodrome/modifications.toml"
}

# What the plan says of DaVinci Resolve, which is there, with the real sound service.
try_sound_input() {
    local packages told="No microphone or other sound input is active"
    packages="$(names)"
    sound() {
        inside 'runuser -u alice -- env XDG_RUNTIME_DIR="/run/user/$(id -u alice)" \
            DBUS_SESSION_BUS_ADDRESS="unix:path=/run/user/$(id -u alice)/bus" bash -euo pipefail -c "$(declare -f refute); $1"' "$1"
    }
    says() {
        sound 'pixodrome-cli plan > /tmp/plan' || fail "no plan"
        podman exec "$container" cat /tmp/plan > "$work/output"
        [[ $(grep -cF "$told" "$work/output") == "$1" ]] || fail "$2"
    }
    inside 'dnf install -y --setopt=install_weak_deps=False pipewire pipewire-utils pipewire-pulseaudio \
            pulseaudio-utils wireplumber systemd-pam
        loginctl enable-linger alice
        for _ in {1..50}; do [[ -S /run/user/$(id -u alice)/bus ]] && exit; sleep 0.2; done; exit 1' ||
        fail "alice has no session"
    sound 'systemctl --user stop wireplumber.service pipewire-pulse.service pipewire.service' || fail "the sound goes on"
    says 0 "it says what it cannot know"
    sound 'refute systemctl --user is-active pipewire.service' || fail "the plan started the sound service"
    # This container has no sound card.
    sound 'systemctl --user start pipewire.service wireplumber.service
        pactl load-module module-null-sink sink_name=speakers
        for _ in {1..50}; do grep -q "Audio/Sink" <<< "$(pw-dump)" && exit; sleep 0.2; done; exit 1' || fail "no output"
    says 1 "it does not say that there is no input"
    sound 'pactl load-module module-null-sink media.class=Audio/Source/Virtual sink_name=microphone channel_map=mono
        for _ in {1..50}; do grep -q "Audio/Source" <<< "$(pw-dump)" && exit; sleep 0.2; done; exit 1' || fail "no input"
    says 0 "it does not see the input"
    inside 'loginctl disable-linger alice; loginctl terminate-user alice || true; rm /tmp/plan
        dnf history undo last -y' || fail "the sound service stays"
    [[ $(names) == "$packages" ]] || fail "other packages than before"
    ok "without a sound input, the plan says that an export would not end, and only if it is sure"
}

try_davinci_resolve() {
    local before packages all data folder=/home/alice/.local/share/pixodrome/davinci-resolve
    local entry=/home/alice/.local/share/applications/pixodrome-davinci-resolve.desktop
    inside 'command -v python3 || dnf install -y python3' || fail "no Python for the false file"
    as_alice '/tmp/repository/tests/davinci-resolve.sh; /tmp/repository/tests/davinci-resolve-launcher.sh' ||
        fail "the tests of its scripts fail with the tools of this Fedora"
    ok "the scripts of DaVinci Resolve, with the tools of this Fedora"

    only_have_resolve
    as_alice 'mkdir -p ~/Downloads ~/.config ~/Films ~/.local/share/DaVinciResolve/"Resolve Project Library"
        echo "XDG_VIDEOS_DIR=\"\$HOME/Films\"" > ~/.config/user-dirs.dirs
        /tmp/repository/tests/fake-resolve ~/Downloads/DaVinci_Resolve_21.0.4_Linux.zip' || fail "no false file"
    before="$(home)" packages="$(names)"
    podman exec --interactive --user alice --env LANG=ja_JP.UTF-8 "$container" \
        pixodrome-cli apply --add davinci-resolve \
        > "$work/output" 2>&1 <<< $'y\ny\ny' || { cat "$work/output" >> "$work/log"; fail "it is not applied"; }
    cat "$work/output" >> "$work/log"
    for text in "It reads neither H.264 nor H.265 video, nor AAC sound" "1. You may use this software." \
        "(davinci-resolve-packages): applied" "- DaVinci Resolve (davinci-resolve): applied" \
        "DaVinci Resolve no longer needs the file that you downloaded: you can delete it." \
        'For a title in Japanese, choose the font "Noto Sans CJK JP" in DaVinci Resolve'; do
        shown "$text"
    done
    if grep -qF "For a title in Chinese" "$work/output"; then fail "another language is advised"; fi
    [[ -n $(podman exec "$container" fc-list "Noto Sans CJK JP") ]] || fail "this font is not there"
    inside 'desktop-file-validate "$1"
        rpm -q default-fonts-cjk-sans libxcrypt-compat
        [[ $(stat -c "%U %a" "$2") == "alice 700" ]]
        refute grep -rF /home/alice /var/log/pixodrome' "$entry" "$folder" || fail "it is not well installed"
    # The libraries that the real 21.0.4 and 21.2.2 ask for, which the false one does not. A desktop
    # hides a package that is missing here: tools/resolve.sh finds what a new version asks for.
    inside 'for library in EGL.so.1 GL.so.1 GLESv2.so.2 GLU.so.1 GLX.so.0 ICE.so.6 OpenCL.so.1 OpenGL.so.0 SM.so.6 \
            X11.so.6 X11-xcb.so.1 Xcomposite.so.1 Xdamage.so.1 Xext.so.6 Xfixes.so.3 Xi.so.6 Xrandr.so.2 \
            Xrender.so.1 Xt.so.6 Xtst.so.6 Xxf86vm.so.1 asound.so.2 atk-bridge-2.0.so.0 atspi.so.0 cairo.so.2 \
            crypt.so.1 cups.so.2 dbus-1.so.3 expat.so.1 fontconfig.so.1 freetype.so.6 gbm.so.1 gomp.so.1 \
            gthread-2.0.so.0 mtdev.so.1 nspr4.so nss3.so pango-1.0.so.0 pulse.so.0 uuid.so.1 xcb-glx.so.0 \
            xcb-icccm.so.4 xcb-image.so.0 xcb-keysyms.so.1 xcb-render-util.so.0 xcb-util.so.1 xcb-xkb.so.1 \
            xkbcommon-x11.so.0 xkbcommon.so.0; do
            rpm -q --whatprovides "lib$library()(64bit)"
        done' || fail "a library of DaVinci Resolve is missing"
    [[ -z $(comm -23 <(echo "$packages") <(names)) ]] || fail "a package left"
    same_home "$before" "$(home | grep -vF -e "$folder/" -e "$entry")" || fail "something else is there"
    ok "DaVinci Resolve is there, in its menu entry, and its file stays"

    # What a power cut leaves goes away the next time, and its file is not asked for.
    all="$(home)"
    inside 'mv "$1" /root/' "$entry" || fail "no entry"
    as_alice 'mkdir ~/.local/share/pixodrome/prepared-davinci-resolve
        truncate -s 1G ~/.local/share/pixodrome/prepared-davinci-resolve/half'
    podman exec --user alice "$container" pixodrome-cli apply --add davinci-resolve --yes > "$work/output" 2>&1 ||
        fail "it is not repaired"
    shown "- DaVinci Resolve (davinci-resolve): applied"
    inside 'cmp "/root/${1##*/}" "$1"' "$entry" || fail "the entry is not the same"
    same_home "$all" "$(home)" || fail "half of a copy stays, or something is missing"
    ok "a missing entry is repaired without the file, and half of a copy is removed"

    as_alice 'head -c 3M /dev/urandom > ~/.local/share/DaVinciResolve/"Resolve Project Library/Project.db"
        rm ~/Downloads/DaVinci_Resolve_*
        /tmp/repository/tests/fake-resolve ~/Downloads/DaVinci_Resolve_21.2.2_Linux.zip 21.2.2 "" "You may use this newer software."' ||
        fail "no false update"
    logs="$(podman exec "$container" ls /var/log/pixodrome)" packages="$(whole)"
    podman exec --user alice "$container" pixodrome-cli plan > "$work/output" 2>&1 || fail "no plan"
    shown "applied, an update is available"
    # Nobody asked for it: an application proposes it, and leaving it is no failure.
    as_alice 'mkdir -p ~/.local/share/DaVinciResolve/configs
        echo "Films:/mnt/films:*:::DISK" > ~/.local/share/DaVinciResolve/configs/.dblist' || fail "no library"
    podman exec --interactive --user alice "$container" pixodrome-cli apply > "$work/output" 2>&1 <<< $'y\n' ||
        { cat "$work/output" >> "$work/log"; fail "leaving the update is a failure"; }
    cat "$work/output" >> "$work/log"
    for text in 'these project libraries cannot be: "Films" (not found)' "Nothing to apply." \
        "DaVinci Resolve is not updated: the version that is already installed stays."; do
        shown "$text"
    done
    podman exec --user alice "$container" pixodrome-cli apply --yes > "$work/output" 2>&1 || fail "--yes fails"
    shown "Nothing to apply."
    inside 'grep -qF "DaVinci Resolve 21.0.4" "$1/resolve/docs/ReadMe.html"
        rm -r ~alice/.local/share/DaVinciResolve/configs' "$folder" || fail "it did not stay"
    ok "without the disk of a project library, it stays, and the reason is said"
    podman exec --interactive --user alice "$container" pixodrome-cli apply \
        > "$work/output" 2>&1 <<< $'y\ny\ny' || { cat "$work/output" >> "$work/log"; fail "it is not updated"; }
    cat "$work/output" >> "$work/log"
    for text in "Found in your downloads folder: /home/alice/Downloads/DaVinci_Resolve_21.2.2_Linux.zip" \
        "1. You may use this newer software." "- DaVinci Resolve (davinci-resolve): applied" \
        "your projects were copied to ~/.local/share/pixodrome/davinci-resolve-projects."; do
        shown "$text"
    done
    inside 'grep -qF "DaVinci Resolve 21.2.2" "$1/resolve/docs/ReadMe.html"
        cmp ~alice/.local/share/DaVinciResolve/"Resolve Project Library/Project.db" "$1-projects/Resolve Project Library/Project.db"' "$folder" || fail "it is not well updated"
    [[ $(whole) == "$packages" && $(podman exec "$container" ls /var/log/pixodrome) == "$logs" ]] || fail "root did something"
    ok "a more recent file updates it without root, once the projects are copied"

    try_sound_input

    have_all
    as_alice 'cd ~/.local/share/DaVinciResolve
        head -c 6M /dev/urandom > "Resolve Project Library/Project.db"
        mkdir ~/Films/"Resolve Project Backups"
        head -c 2M /dev/urandom > ~/Films/"Resolve Project Backups/Backup.db"
        echo mine > ~/.local/share/pixodrome/davinci-resolve/resolve/LUT/mine.cube' || fail "no data"
    inside 'systemd-run --unit=program --uid=alice "$1/resolve/bin/resolve" -c "sleep 1000; true"; sleep 0.5' "$folder" ||
        fail "it cannot be open"
    is_kept davinci-resolve "davinci-resolve is open" software-open
    close_program
    packages="$(whole)"
    data="$(home | grep -vF -e "$folder/" -e "$entry")"
    logs="$(podman exec "$container" ls /var/log/pixodrome)"
    uninstall 0 davinci-resolve --yes
    twice "projects, 6.0 MiB: /home/alice/.local/share/DaVinciResolve/Resolve Project Library"
    twice "backups of projects, gallery images and temporary files, 2.0 MiB: /home/alice/Films/Resolve Project Backups"
    twice "earlier copy of the projects, 3.0 MiB: /home/alice/.local/share/pixodrome/davinci-resolve-projects"
    said_twice "The color tables (LUTs) that you added"
    same_home "$(sort <<< "$data"$'\n'"/home/alice/.local/share/DaVinciResolve/Added LUTs/mine.cube")" "$(home)" ||
        fail "something of it stays, or something else left"
    inside '[[ $(ls -A /home/alice/.local/share/pixodrome) == davinci-resolve-projects ]]' || fail "its folder stays"
    [[ $(whole) == "$packages" ]] || fail "the packages changed"
    [[ $(podman exec "$container" ls /var/log/pixodrome) == "$logs" ]] || fail "root did something"
    is_kept davinci-resolve "davinci-resolve is not installed" not-installed
    ok "DaVinci Resolve leaves without root. The projects, their backups and the color tables of alice stay"

    # The one of its own installer: another program takes its place.
    inside 'install -D /usr/bin/true /opt/resolve/bin/resolve' || fail "no official installation"
    only_have_resolve
    before="$(home)" packages="$(whole)"
    as_alice 'pixodrome-cli apply --add davinci-resolve --yes < /dev/null' || true
    same_home "$before" "$(home)" || fail "a second one is there"
    [[ $(whole) == "$packages" ]] || fail "its packages came"
    is_kept davinci-resolve "davinci-resolve is there in another form" another-form
    uninstall 7 davinci-resolve --yes
    shown 'To remove it yourself, run "sudo /opt/resolve/installer -u"'
    inside '[[ -e /opt/resolve/bin/resolve ]]; rm -r /opt/resolve' || fail "it did not stay"
    have_all
    ok "the one of its installer stays, alone, and the command that removes it is said"
}

# The package is in no public repository before step 8 of the roadmap: this container has its own. The
# codecs come without Terra, which they do not need here: issue 261 would stop them.
try_converter() {
    local packages home folder=/home/alice/.local/share/pixodrome/davinci-resolve
    local rule=/etc/polkit-1/rules.d/00-test.rules
    only_have_resolve "|multimedia-codecs|pixodrome-converter"
    sed -i 's/^requires = \["terra"\]$//' "$work/catalogue.toml"
    podman cp "$work/catalogue.toml" "$container:/usr/share/pixodrome/modifications.toml"
    install_resolve() {
        local code=0
        podman exec --interactive --user alice "$container" pixodrome-cli apply --add davinci-resolve \
            > "$work/output" 2>&1 <<< $'y\ny\ny' || code=$?
        cat "$work/output" >> "$work/log"
        [[ $code == "$1" ]] || fail "apply ends with $code instead of $1"
        shown "- DaVinci Resolve (davinci-resolve): applied"
        inside '[[ -e $1/resolve/bin/resolve ]]' "$folder" || fail "DaVinci Resolve is not there"
    }
    # A repository of Pixodrome, with the packages of this directory.
    serve() {
        serve_packages "$1" || fail "no repository"
        inside 'sed -i "s/^\[local-packages\]/[pixodrome]/" /etc/yum.repos.d/local-packages.repo'
    }
    leaves_without_root() {
        local logs
        logs="$(podman exec "$container" ls /var/log/pixodrome)"
        uninstall 0 davinci-resolve --yes
        [[ $(podman exec "$container" ls /var/log/pixodrome) == "$logs" ]] || fail "root did something"
        ! grep -F Converter "$work/output" || fail "a converter that is not there is named"
    }
    gone() { inside '[[ ! -e $1 ]]' "$folder" || fail "DaVinci Resolve stays"; }

    install_resolve 0
    shown "Why not: not found on this computer: software source of Pixodrome"
    inside 'rpm -q ffmpeg; refute rpm -q pixodrome-converter' || fail "wrong packages"
    leaves_without_root; gone
    ok "without a repository that has the converter, DaVinci Resolve comes and leaves without it, and nothing fails"

    mkdir "$work/empty"
    serve "$work/empty"
    install_resolve 8
    shown "- Pixodrome Converter (pixodrome-converter): failed"
    leaves_without_root; gone
    ok "a package that is not found does not stop DaVinci Resolve, and the report says it"

    serve "$work/rpm"
    packages="$(whole)"
    install_resolve 0
    shown "comes with davinci-resolve, unless you refuse it"
    shown "- Pixodrome Converter (pixodrome-converter): applied"
    [[ $(comm -13 <(echo "$packages") <(whole) | sed 's/-[0-9].*//') == pixodrome-converter ]] || fail "more than its package"
    as_alice 'cd ~/Films
        ffmpeg -v error -f lavfi -i testsrc2=s=320x180:r=30:d=1 -f lavfi -i sine=d=1 -c:v libx264 -c:a aac phone.mp4
        echo y | pixodrome-converter before-editing phone.mp4
        ls *.mov; sha256sum phone.mp4 *.mov > ~/originals' || fail "it converts nothing"
    ok "the converter comes with DaVinci Resolve, and converts a video"
    videos() { as_alice 'cd ~/Films; sha256sum -c ~/originals' || fail "a video changed"; }

    home="$(home)"
    uninstall 0 pixodrome-converter --yes
    said_twice "No video is touched"
    [[ $(whole) == "$packages" ]] || fail "more than the converter left"
    same_home "$home" "$(home)" || fail "a file of alice left"
    videos
    ok "the converter leaves alone: DaVinci Resolve, ffmpeg and the videos stay"

    podman exec --interactive --user alice "$container" pixodrome-cli apply --add pixodrome-converter --yes \
        > "$work/output" 2>&1 || { cat "$work/output" >> "$work/log"; fail "it does not come back"; }
    shown "- Pixodrome Converter (pixodrome-converter): applied"
    open_program pixodrome-converter pixodrome-conve
    is_kept pixodrome-converter "pixodrome-converter is open" software-open
    uninstall 7 davinci-resolve --yes
    shown "Not uninstalled: pixodrome-converter is open"
    close_program
    home="$(home)"
    inside 'sed -i "s/return \"yes\"/return \"no\"/" "$1"; sleep 1' "$rule" || fail "no other rule"
    uninstall 7 davinci-resolve --yes
    shown "Nothing was changed."
    inside 'rpm -q pixodrome-converter; sed -i "s/return \"no\"/return \"yes\"/" "$1"; sleep 1' "$rule" ||
        fail "the converter left without the password"
    same_home "$home" "$(home)" || fail "DaVinci Resolve left without the password"
    ok "without the password, neither leaves"

    uninstall 0 davinci-resolve --yes
    shown "Pixodrome Converter (pixodrome-converter), which leaves with it"
    said_twice "No video is touched"
    [[ $(whole) == "$packages" ]] || fail "more than the converter left"
    gone; videos
    ok "both leave together, and ffmpeg and the videos stay"

    # By the user, with the ffmpeg that it recommends: DNF would take both away.
    inside 'dnf remove -y ffmpeg; refute rpm -q ffmpeg; dnf install -y pixodrome-converter; rpm -q ffmpeg' ||
        fail "the converter does not bring ffmpeg"
    uninstall 0 pixodrome-converter --yes
    inside 'rpm -q ffmpeg; refute rpm -q pixodrome-converter' || fail "ffmpeg left with the converter"
    ok "ffmpeg stays even if it came with the converter"
    have_all
    inside 'rm /etc/yum.repos.d/local-packages.repo'
}

try_version() {
    local id base installed libraries
    version="$1"
    : > "$work/log"
    start_computer
    inside 'install -d /tmp/repository' || fail "no folder"
    podman cp "$here/tests" "$container:/tmp/repository/"
    podman cp "$here/system" "$container:/tmp/repository/"
    podman cp "$here/modifications.toml" "$container:/tmp/repository/"
    # First: it needs neither Terra nor the network.
    [[ -n $only_resolve ]] || try_epic_games
    try_davinci_resolve
    try_converter
    if [[ -n $only_resolve ]]; then
        podman rm --force --time 0 "$container" > /dev/null
        return
    fi
    is_kept steam "steam is not installed" not-installed
    base="$(names)"

    # By Pixodrome, one list.
    helper terra steam openrgb fastfetch
    [[ $(grep -o '"outcome":{"code":"applied"}}' "$work/output" | wc -l) -ge 4 ]] ||
        fail "the software is not installed"
    installed="$(names)"
    create_data

    answer=""
    uninstall 7 steam
    shown "Uninstall Steam? [y/N]"
    shown "Nothing was changed."
    answer="n"
    uninstall 7 steam
    [[ $(names) == "$installed" ]] || fail "it is uninstalled without a yes"
    ok "nothing leaves without a yes"

    for id in steam openrgb fastfetch; do
        open_program "$id"
        is_kept "$id" "$id is open" software-open
        close_program
    done
    inside 'ln -s /var/lib/PackageKit/prepared-update /system-update' || fail "no update"
    is_kept steam "an update is already scheduled" other-update-scheduled
    inside 'rm /system-update' || fail "the update stays"

    # Another package needs it: no name in the catalogue says so, DNF finds it.
    inside 'printf "%s\n" "Name: needs-fastfetch" "Version: 1" "Release: 1" "Summary: Test" "License: MIT" \
            "BuildArch: noarch" "Requires: fastfetch" "%description" "Test" "%files" > /root/needs.spec
        rpmbuild -bb --define "_rpmdir /root/rpms" /root/needs.spec
        dnf install -y /root/rpms/noarch/needs-fastfetch-*.rpm' || fail "no other package"
    before="$(whole)"
    uninstall 8 fastfetch --yes
    shown "DNF was blocked, as other packages need it and would have left with it: needs-fastfetch"
    [[ $(whole) == "$before" ]] || fail "the blocked transaction changed the packages"
    inside 'dnf remove -y --setopt=clean_requirements_on_remove=0 needs-fastfetch' || fail "it stays"
    ok "nothing leaves if another package needs it"

    helper --uninstall terra bash
    grep -qF '[{"code":"not-software","id":"terra"},{"code":"unknown","id":"bash"}]' "$work/output" ||
        fail "root accepts what is not software"
    ok "root refuses what is not software"

    # Its service is not a window to close: the package stops it.
    inside 'printf "[Service]\nExecStart=\nExecStart=/usr/local/bin/openrgb 1000\n" |
            install -D -m 644 /dev/stdin /etc/systemd/system/openrgb.service.d/test.conf
        install /usr/bin/sleep /usr/local/bin/openrgb
        systemctl daemon-reload; systemctl start openrgb; sleep 0.5; pgrep -x openrgb' ||
        fail "the service does not run"
    steam_leaves steam
    leaves openrgb openrgb
    twice "settings and lighting profiles, 2.0 MiB: /home/alice/.config/OpenRGB"
    inside 'refute pgrep -x openrgb' || fail "the service of OpenRGB still runs"
    ok "the service of OpenRGB does not prevent it, and stops"
    leaves fastfetch fastfetch
    twice "settings, size unknown: /home/alice/.config/fastfetch"
    ok "a size that cannot be read is unknown, and prevents nothing"

    libraries="$(comm -13 <(echo "$base") <(names))"
    [[ -n $libraries ]] || fail "nothing says that the libraries stay"
    [[ $(comm -13 <(names) <(echo "$installed") | sed 's/\.[^.]*$//' | xargs) == "fastfetch openrgb steam" ]] ||
        fail "more than the software left"
    ok "$(wc -l <<< "$libraries") packages that came with them stay"
    is_kept fastfetch "fastfetch is not installed" not-installed

    # By the user, without Pixodrome, and with the package of the change of architecture.
    inside 'dnf install -y fastfetch steam steam-arch-transition' || fail "DNF does not install them"
    # What the first uninstallation left is there again.
    steam_leaves steam steam-arch-transition
    leaves fastfetch fastfetch
    obs_studio
    obs_studio_of_fedora
    podman rm --force --time 0 "$container" > /dev/null
}

"$here/packaging/build-rpm.sh" "$work/rpm"
rpm="$(echo "$work"/rpm/pixodrome-[0-9]*.x86_64.rpm)"
try_versions "${versions[@]}"
