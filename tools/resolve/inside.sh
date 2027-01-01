#!/usr/bin/bash
# What tools/resolve.sh runs in its container: the packages, a session with a virtual screen, a
# silent microphone, Resolve itself, the clicks and the measures. Never on a real computer.
set -euo pipefail
[[ -e /run/.containerenv ]] || { echo "Only in a container" >&2; exit 1; }
export HOME=/home/tester XDG_RUNTIME_DIR=/tmp/run1000 DISPLAY=:9
export DBUS_SESSION_BUS_ADDRESS="unix:path=$XDG_RUNTIME_DIR/bus"
script=/usr/libexec/pixodrome/pixodrome-davinci-resolve
# Where Pixodrome puts it.
resolve="$HOME/.local/share/pixodrome/davinci-resolve/resolve" results=/tmp/results data="$HOME/.local/share/DaVinciResolve"
# The packages that Pixodrome brought, and those of a Fedora without anything: the only ones where
# Resolve may find its libraries, whatever the tools of the trials bring afterwards.
packages=/var/lib/resolve-trial
# What Pixodrome was asked to leave out.
options="$HOME/.others"

# Root: Pixodrome and what it needs, a user, and an answer in place of the password.
computer() {
    # shellcheck disable=SC2015  # both failures end here
    { dnf upgrade -y -q --refresh && dnf install -y -q /root/pixodrome.rpm; } > /tmp/dnf.log 2>&1 ||
        { tail -n 20 /tmp/dnf.log; exit 1; }
    id 1000 > /dev/null 2>&1 || useradd --create-home --uid 1000 tester
    usermod -aG wheel "$(id -un 1000)"
    # It asks for more isolation than this container can give.
    ln -s /dev/null /etc/systemd/system/polkit.service
    cat > /etc/polkit-1/rules.d/00-trial.rules <<END
polkit.addRule(function(action, subject) {
    if (action.id == "io.github.chevek.pixodrome.apply" && subject.isInGroup("wheel")) return "yes";
});
END
    touch /ready
    system
}
# At each start of the container.
system() {
    for _ in {1..100}; do ! busctl status org.freedesktop.login1 > /dev/null 2>&1 || break; sleep 0.2; done
    systemd-run --quiet --unit=polkitd-trial /usr/lib/polkit-1/polkitd --no-debug
    for _ in {1..50}; do
        ! pkaction --action-id io.github.chevek.pixodrome.apply > /dev/null 2>&1 || return 0
        sleep 0.2
    done
    echo "FAILED  polkit does not start"
    exit 1
}

# Root: all that is there "before" the first application, then what each one adds.
remember() {
    rpm -qa --qf '%{name}\n' | sort -u > "$packages.$1"
    if [[ $1 == before ]]; then
        [[ -e $packages ]] || cp "$packages.before" "$packages"
    else
        comm -13 "$packages.before" "$packages.after" | sort -u - "$packages" -o "$packages"
    fi
}

plan() { pixodrome-cli plan --json --add davinci-resolve; }
# The user uses the file found among the downloads, agrees to the license, then applies.
apply() {
    mkdir -p "$results"
    echo "$@" > "$options"
    if ! pixodrome-cli apply --add davinci-resolve "$@" > "$results/apply.txt" 2>&1 <<< $'y\ny\ny' ||
        ! grep -qF "(davinci-resolve): applied" "$results/apply.txt" || ! "$script" installed; then
        tail -n 40 "$results/apply.txt"
        echo "FAILED  Pixodrome did not install DaVinci Resolve"
        exit 1
    fi
    echo "ok      installed by Pixodrome: $(du -sh "$resolve" | cut -f1)"
}

# Root: what the trials use. After the libraries were checked.
tools() {
    local list=(
        # What every desktop has.
        at-spi2-core gtk3 ibus ibus-gtk3 librsvg2 mesa-dri-drivers
        pipewire pipewire-alsa pipewire-pulseaudio wireplumber
        # What the trials use.
        ImageMagick binutils dbus-daemon openbox procps-ng pulseaudio-utils weston which xdotool
        xorg-x11-server-Xwayland
    )
    dnf install -y -q "https://mirrors.rpmfusion.org/free/fedora/rpmfusion-free-release-$1.noarch.rpm" > /tmp/dnf.log 2>&1
    dnf install -y -q --allowerasing "${list[@]}" ffmpeg >> /tmp/dnf.log 2>&1 || { tail -n 20 /tmp/dnf.log; exit 1; }
}

# The screen is drawn by the card: with a software renderer, Resolve stays at "Loading color page".
session() {
    rm -rf "$XDG_RUNTIME_DIR" /tmp/.X9-lock /tmp/.X11-unix/X9
    mkdir -m 700 "$XDG_RUNTIME_DIR"
    dbus-daemon --session --address="$DBUS_SESSION_BUS_ADDRESS" --fork
    pipewire & sleep 1
    wireplumber & pipewire-pulse &
    weston --backend=headless --renderer=gl --socket=wl-trial --width=1920 --height=1080 > /tmp/weston.log 2>&1 &
    sleep 2
    WAYLAND_DISPLAY=wl-trial Xwayland :9 -geometry 1920x1080 -retro > /tmp/xwayland.log 2>&1 &
    sleep 1
    exec openbox
}

# Without any input of sound, an export never ends.
microphone() {
    pactl load-module module-null-sink media.class=Audio/Source/Virtual sink_name=mic channel_map=front-left,front-right > /dev/null
    pactl set-default-source mic
}

picture() { import -window root "$results/$1.png"; }

# k:KEYS, c:X,Y click, d:X,Y double click, t:TEXT, s:SECONDS, p:NAME picture. The screen is 1920x1080.
steps() {
    local step value
    for step; do
        value="${step#*:}"
        case "$step" in
            k:*) xdotool key "$value" ;;
            c:*) xdotool mousemove "${value%,*}" "${value#*,}" click 1 ;;
            d:*) xdotool mousemove "${value%,*}" "${value#*,}" click --repeat 2 --delay 120 1 ;;
            t:*) xdotool type --delay 15 "$value" ;;
            s:*) sleep "$value" ;;
            p:*) picture "$value" ;;
            *) echo "Unknown step: $step" >&2; exit 2 ;;
        esac
        sleep 0.4
    done
    picture last
}

# Makes the AMD card of this rank, as ROCm counts them from 0, the only one that draws and computes.
# The menu entry then takes this for a choice of the user, and changes nothing.
use_card() {
    local node rank=-1 name value
    for node in $(printf '%s\n' /sys/class/kfd/kfd/topology/nodes/* | sort -V); do
        local -A of=()
        while read -r name value; do of[$name]="$value"; done < "$node/properties"
        ((${of[simd_count]:-0} > 0)) || continue
        rank=$((rank + 1))
        [[ $rank == "$1" ]] || continue
        printf -v DRI_PRIME 'pci-%04x_%02x_%02x_%x' "${of[domain]}" $((of[location_id] >> 8)) \
            $((of[location_id] >> 3 & 31)) $((of[location_id] & 7))
        export DRI_PRIME ROCR_VISIBLE_DEVICES="$rank"
        return
    done
    [[ $1 == 0 ]] || { echo "No AMD card $1 can compute" >&2; exit 2; }
}

# Reads the options, and has the screen and the microphone ready.
get_ready() {
    local mic=yes card=none
    while [[ $# -gt 0 ]]; do
        case "$1" in
            --no-microphone) mic=no ;;
            --card) card="$2"; shift ;;
            --language) language="$2"; shift ;;
            --script) used="$2"; shift ;;
            *) echo "Unknown option: $1" >&2; exit 2 ;;
        esac
        shift
    done
    [[ $card == none ]] || use_card "$card"
    mkdir -p "$results"
    for _ in {1..20}; do ! xdotool getdisplaygeometry > /dev/null 2>&1 || break; sleep 0.5; done
    [[ $mic == no ]] || microphone
}

# Opens a new project with the settings of a first start.
open() {
    local language="" used=""
    rm -rf "$results" "$data" "$HOME/Videos"
    get_ready "$@"
    mkdir -p "$HOME/Videos" "$data/configs" "$data/Fusion/Scripts/Utility"
    [[ -z $used ]] || cp "/tool/$used" "$data/Fusion/Scripts/Utility/"
    start
    if [[ -n $language ]]; then
        # The file only exists after a first start.
        stop
        sed -i "s#<Language>[^<]*<#<Language>$language<#" "$data/configs/config.user.xml"
        start
    fi
    # New Project, with the name proposed.
    ! lists_projects || steps d:440,332 s:1.5 k:Return
    sleep 5
    xdotool mousemove 1075 637 click 1 # closes the news of a more recent version
    sleep 1
    picture open
    grep -am 1 "Initialized OpenGL" "$data/logs/ResolveDebug.txt" | sed "s/.*on device '\([^(']*[^(' ]\).*/Draws with \1/" || true
    grep -aA 3 "Automatic GPU Selection" "$data/logs/ResolveDebug.txt" | grep -ao '"[^"]*"' | sed 's/^/Computes with /' || true
}

# The window that lists the projects, from the second start on: its title follows the language.
lists_projects() {
    local window
    for window in $(xdotool search --onlyvisible --name '.+' 2> /dev/null); do
        [[ $(xdotool getwindowgeometry "$window" 2> /dev/null) != *1350x768* ]] || return 0
    done
    return 1
}

# By its entry in the menu, as a desktop does.
start() {
    local second
    # Its output would keep "podman exec" waiting for as long as Resolve is open.
    setsid gtk-launch pixodrome-davinci-resolve > "$results/resolve.log" 2>&1 < /dev/null ||
        { cat "$results/resolve.log"; echo "FAILED  the menu entry does not open"; exit 1; }
    for second in {1..60}; do
        sleep 1
        "$script" open || { echo "FAILED  Resolve closed by itself"; tail -n 5 "$results/resolve.log"; exit 1; }
        if xdotool search --name "Welcome to DaVinci" > /dev/null 2>&1; then
            xdotool mousemove 1041 777 click 1 # Continue
            # After an update, the last one is elsewhere: Start, "with your existing settings".
            [[ -z ${is_updated:-} || $second -lt 8 ]] || { sleep 0.5; xdotool mousemove 960 640 click 1; }
        elif xdotool search --name "^DaVinci Resolve - |Project Manager" > /dev/null 2>&1 || lists_projects; then
            sleep 3
            return
        fi
    done
    picture open
    echo "FAILED  Resolve did not open a project in 60 s"
    exit 1
}
# Its processes, and those of its first screen: recent versions only show their command.
opened() {
    local file command
    for file in /proc/[0-9]*/cmdline; do
        command=""
        { IFS= read -r -d '' command < "$file"; } 2> /dev/null || true
        [[ $command != "$resolve"/* ]] || cut -d / -f 3 <<< "$file"
    done
}
stop() {
    opened | xargs --no-run-if-empty kill -9 2> /dev/null || true
    sleep 1
}
# As the user does.
close() {
    steps k:ctrl+q
    for _ in {1..15}; do "$script" open || return 0; sleep 1; done
    echo "FAILED  Resolve does not close"
    exit 1
}

# shellcheck source=tools/resolve/measure.sh
. /tool/measure.sh
# The image of every clip that the trials make: pattern IMAGES_PER_SECOND SECONDS, for measure.
pattern() { reference=(-f lavfi -i "testsrc2=s=1280x720:r=$1:d=$2"); }

# In the project that was just opened: a clip, whose frame rate becomes its own, and a timeline with it.
edit() {
    ffmpeg -v error -y -f lavfi -i testsrc2=s=1280x720:r=25:d=4 -f lavfi -i sine=r=48000:d=4 \
        -c:v dnxhd -profile:v dnxhr_hq -pix_fmt yuv422p -c:a pcm_s16le "$HOME/Videos/clip.mov"
    # The Cut page.
    steps c:806,1062 s:1.5 c:480,300 k:ctrl+i s:2.5 "t:$HOME/Videos/clip.mov" k:Return s:3 p:import \
        c:1132,618 s:2.5 c:60,150 s:1 k:ctrl+a k:ctrl+n s:2 c:898,554 c:1138,628 s:2.5 p:timeline
}
# Exports the timeline that is open under this name, and measures the result.
render() {
    local size="" last like volume reference file="$HOME/Videos/$1.mov"
    # The Deliver page: name, folder, queue, render.
    steps c:1316,1062 s:3 d:225,168 k:ctrl+a "t:$1" k:Tab c:225,197 k:ctrl+a "t:$HOME/Videos" k:Tab s:1 \
        c:342,1006 s:4 p:queue c:1836,518
    for _ in {1..25}; do
        sleep 1
        last="$size" size="$(stat -c %s "$file" 2> /dev/null || true)"
        [[ -z $size || $size != "$last" ]] || break
    done
    picture "$1"
    [[ -n $size ]] || { echo "FAILED  no exported file after 25 s"; exit 1; }
    pattern 25 4
    read -r like volume <<< "$(measure "$file" "${reference[@]}")"
    echo "Exported: $((size / 1000000)) MB, image $like, sound $volume dB"
    awk -v l="$like" -v v="$volume" 'BEGIN { exit !(l > 0.9 && v > -60) }' || { echo "FAILED  wrong image or no sound"; exit 1; }
}
export_trial() {
    open "$@"
    edit
    render export
    loaded
    echo "ok      import, timeline and export"
}

# Fails unless Pixodrome does this with this exit code, and says this.
uninstall() {
    local code=0
    pixodrome-cli uninstall davinci-resolve --yes > "$results/uninstall.txt" 2>&1 || code=$?
    [[ $code == "$1" ]] && grep -qF "$2" "$results/uninstall.txt" && return
    cat "$results/uninstall.txt"
    echo "FAILED  uninstall ends with $code instead of $1"
    exit 1
}
# The projects of the user, and what they hold.
library() { (cd "$data/Resolve Project Library" && find . -type f -exec sha256sum {} + | sort); }
# A new project, with a timeline, saved as "Trial".
make_project() {
    open "$@"
    edit
    steps k:ctrl+s s:2 t:Trial k:Return s:3 p:saved
}
# It is the one after "New Project" in the list.
check_project() {
    start
    steps p:projects d:699,332 s:8 p:reopened
    xdotool search --name "^DaVinci Resolve - Trial$" > /dev/null || { echo "FAILED  the project does not open"; exit 1; }
    render again
}
reinstall() {
    local before
    make_project "$@"
    uninstall 7 "davinci-resolve is open"
    echo "ok      Pixodrome does not uninstall it while it is open"
    close
    before="$(library)"
    uninstall 0 "(davinci-resolve): uninstalled"
    [[ ! -e $resolve && ! -e $HOME/.local/share/applications/pixodrome-davinci-resolve.desktop ]] ||
        { echo "FAILED  something of Resolve is left"; exit 1; }
    [[ -n $before && $(library) == "$before" ]] || { echo "FAILED  the projects changed"; exit 1; }
    echo "ok      uninstalled, and the projects stay"
    # shellcheck disable=SC2046  # one word each
    apply $(cat "$options")
    check_project
    echo "ok      installed again, the project opens and is exported"
}

# The file of a more recent version is already among the downloads.
update() {
    local before former settings="$data/configs/config.user.xml"
    former="$(< "$resolve/docs/ReadMe.html")"
    make_project "$@"
    # Not with "apply": this one must fail.
    # shellcheck disable=SC2046  # one word each
    pixodrome-cli apply --add davinci-resolve $(cat "$options") > "$results/open.txt" 2>&1 <<< y || true
    grep -qF "DaVinci Resolve is open: close it, then answer again." "$results/open.txt" ||
        { tail -n 20 "$results/open.txt"; echo "FAILED  Pixodrome does not ask to close it"; exit 1; }
    echo "ok      Pixodrome does not update it while it is open"
    close
    sed -i 's#<Language>[^<]*<#<Language>fr<#' "$settings"
    mkdir -p "$resolve/LUT/Mine"
    cp "$(find "$resolve/LUT" -name '*.cube' | head -n 1)" "$resolve/LUT/Mine/mine.cube"
    before="$(library)"
    # shellcheck disable=SC2046  # one word each
    apply $(cat "$options")
    [[ $(< "$resolve/docs/ReadMe.html") != "$former" ]] || { echo "FAILED  the same version is there"; exit 1; }
    [[ -n $before && $(library) == "$before" && $(data="$HOME/.local/share/pixodrome/davinci-resolve-projects" library) == "$before" ]] ||
        { echo "FAILED  the projects or their copy are not those of before"; exit 1; }
    [[ -e $resolve/LUT/Mine/mine.cube ]] || { echo "FAILED  a color table is lost"; exit 1; }
    echo "ok      updated, and the projects are copied"
    is_updated=yes
    check_project
    grep -q '<Language>fr<' "$settings" || { echo "FAILED  the settings are lost"; exit 1; }
    echo "ok      the project opens in the new version and is exported. In French: look at reopened.png"
}

# What Resolve has opened by itself, plugins included, comes from Pixodrome too. The sound goes through
# PipeWire, which every desktop has.
loaded() {
    local maps others
    maps="/proc/$(opened | head -n 1)/maps"
    # Recent versions hide it.
    grep -q . "$maps" 2> /dev/null || { echo "Not checked: this version hides what it has opened"; return 0; }
    others="$(awk '$6 ~ "^/usr/lib64/" { print $6 }' "$maps" | sort -u | xargs rpm -qf --qf '%{name}\n' | sort -u |
        grep -vxFf "$packages" -e pipewire-alsa -e pipewire-libs || true)"
    [[ -z $others ]] || { echo "FAILED  packages that Pixodrome did not install: ${others//$'\n'/ }"; exit 1; }
}

# Each library that Resolve asks for, by itself or by what it opens later: in its own files, or in a
# package that Pixodrome brought. Those of the trials do not count.
libraries() {
    local own symbols library path missing=()
    # Those that no Fedora has: the driver of NVIDIA, which comes with the choice of its card, and what
    # the publisher forgot to add for its tool sqlite3 and for its first screen.
    local known='^lib(cuda|nvidia-ml|ncurses|readline|tinfo|Qt5(VirtualKeyboard|RemoteObjects|QuickShapes|QuickParticles|Bodymovin))\.so'
    own="$(find "$resolve" \( -type f -o -type l \) -printf '%f\n' | sort -u)"
    while read -r library path; do
        [[ ! $library =~ $known ]] || continue
        [[ -n $path ]] && rpm -qf --qf '%{name}\n' "$path" | grep -qxFf "$packages" ||
            missing+=("$library${path:+ ($(rpm -qf --qf '%{name}' "$path"), which Pixodrome did not install)}")
    done < <(needed | awk 'NR == FNR { own[$1]; next } !($1 in own)' <(echo "$own") -)
    symbols="$(ldd -r "$resolve/bin/resolve" 2>&1 | grep 'undefined symbol' || true)"
    if [[ -n ${missing[*]}$symbols ]]; then
        printf '%s\n' "${missing[@]}" "$symbols"
        echo "FAILED  missing libraries or symbols"
        exit 1
    fi
    echo "ok      no missing library, no missing symbol"
}
# "NAME PATH", or "NAME" if it is not there. The other programs of the archive do not count: the player
# of Blackmagic RAW, and the settings of the control surfaces, which need root anyway.
needed() {
    find "$resolve" \( -name 'BlackmagicRAW*' -o -name 'DaVinci Control Panels Setup' -o -name 'Fairlight Studio Utility' \) -prune -o \
        -type f \( -name '*.so*' -o -perm -100 \) -print0 | xargs -0 -P 8 -n 20 env LD_LIBRARY_PATH="$resolve/libs" ldd 2> /dev/null |
        awk '$2 == "=>" && $3 !~ "^/home/" { print $1, ($3 ~ "^/" ? $3 : "") }' | sort -u
}

# Runs a script from the menu Workspace > Scripts. The free version refuses scripts since 21.1.
run_script() {
    local second
    open --script "$1"
    [[ -z ${clips:-} ]] || wait "$clips"
    # The menu Workspace, then Scripts, then the only script.
    steps c:647,9 s:1 c:662,482 s:1.5
    xdotool mousemove 740 482; sleep 0.4; xdotool mousemove 858 478 click 1
    for second in {1..240}; do
        sleep 1
        ! grep -q '^END' "$results/script.txt" 2> /dev/null || return 0
        [[ $second -lt 15 || -e $results/script.txt ]] || break
    done
    picture script
    echo "FAILED  the script did not start or did not finish: is this version 21.0 or older?"
    exit 1
}

# One line of the result of the formats: what was in the clip, and what is left once exported.
verdict() {
    local kind name codec sound state file reference like=- volume=- said="not read"
    IFS='|' read -r kind name codec sound state <<< "$1"
    file="$HOME/Videos/${name//./_}.mov"
    if [[ $kind == READ && -s $file ]]; then
        if [[ -n ${given:-} ]]; then reference=(-i "/tmp/clips/$name"); else pattern 24 1; fi
        read -r like volume <<< "$(measure "$file" "${reference[@]}")"
        said="$(awk -v l="$like" -v v="$volume" 'BEGIN { print (l > 0.9 ? "image" : "no image") ", " (v > -60 ? "sound" : "silent") }')"
        # Nothing to read, which is not the fault of Resolve.
        [[ -z ${given:-} || -n $(ffprobe -v error -select_streams a -show_entries stream=index -of csv=p=0 "/tmp/clips/$name") ]] ||
            said="${said/silent/no track}"
    fi
    printf '%-20s %-15s image %-9s sound %-6s %s\n' "$name" "$said" "$like" "$volume" "[$codec / $sound] $state"
}

formats() {
    rm -rf /tmp/clips
    # Made while Resolve opens.
    bash /tool/clips.sh /tmp/clips "${1:-}" &
    clips=$!
    run_script formats.lua
    grep '^WRITES' "$results/script.txt" | sort > "$results/writes.txt"
    verdicts
    echo "What it writes: writes.txt"
}
verdicts() {
    export -f verdict measure pattern
    # shellcheck disable=SC2016  # each bash reads its own line
    grep '^READ' "$results/script.txt" | tr '\n' '\0' | xargs -0 -P 8 -I '{}' bash -c 'verdict "$1"' _ '{}' | sort | tee "$results/formats.txt"
}
# The files that tools/resolve.sh import put in /tmp/clips: Resolve has to read the image and the
# sound of each one.
given() {
    export given=yes
    run_script formats.lua
    verdicts
    [[ $(grep -cE '(^|[^o]) image, (sound|no track) ' "$results/formats.txt") == $(find /tmp/clips -type f | wc -l) ]] ||
        { echo "FAILED  not all is read"; exit 1; }
    echo "ok      the image and the sound of each file are read"
}

titles() {
    run_script titles.lua
    grep '^TITLE' "$results/script.txt"
    montage -label '%t' "$results"/title-*.png -geometry 480x270+4+4 -tile 4x "$results/titles.png"
    echo "To look at: titles.png. An empty box is a missing letter."
}

case "$1" in
    computer | system | remember | plan | apply | tools | session | steps | open | libraries | formats | given | titles) "$@" ;;
    export) export_trial "${@:2}" ;;
    reinstall) reinstall "${@:2}" ;;
    update) update "${@:2}" ;;
esac
