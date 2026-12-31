#!/usr/bin/bash
# What tools/resolve.sh runs in its container: the packages, a session with a virtual screen, a
# silent microphone, Resolve itself, the clicks and the measures. Never on a real computer.
set -euo pipefail
[[ -e /run/.containerenv ]] || { echo "Only in a container" >&2; exit 1; }
export HOME=/home/tester XDG_RUNTIME_DIR=/tmp/run1000 DISPLAY=:9
export DBUS_SESSION_BUS_ADDRESS="unix:path=$XDG_RUNTIME_DIR/bus"
resolve="$HOME/resolve" results=/tmp/results data="$HOME/.local/share/DaVinciResolve"

packages() {
    local list=(
        # What Resolve asks for.
        alsa-lib apr apr-util fontconfig libglvnd-opengl libXcursor libXi libXinerama libXrandr libXtst
        libXxf86vm libxcrypt-compat libxkbcommon-x11 mesa-libGLU mtdev pulseaudio-libs rocm-opencl
        xcb-util xcb-util-cursor xcb-util-image xcb-util-keysyms xcb-util-renderutil xcb-util-wm
        # What a desktop has, and what could conflict with the libraries of Resolve.
        alsa-plugins-pulseaudio at-spi2-core default-fonts-cjk-sans gtk3 ibus ibus-gtk3 librsvg2
        pipewire pipewire-alsa pipewire-pulseaudio wireplumber
        # What the trials use.
        ImageMagick binutils dbus-daemon mesa-dri-drivers openbox procps-ng pulseaudio-utils unzip
        weston which xdotool xorg-x11-server-Xwayland
    )
    id 1000 > /dev/null 2>&1 || useradd --create-home --uid 1000 tester
    dnf install -y -q "https://mirrors.rpmfusion.org/free/fedora/rpmfusion-free-release-$1.noarch.rpm" > /tmp/dnf.log 2>&1
    dnf install -y -q --allowerasing "${list[@]}" ffmpeg >> /tmp/dnf.log 2>&1 || { tail -n 20 /tmp/dnf.log; exit 1; }
}

unpack() {
    cd "$HOME"
    unzip -p /resolve.zip '*.run' > resolve.run
    chmod +x resolve.run
    ./resolve.run --appimage-extract > /tmp/unpack.log 2>&1
    mv squashfs-root "$resolve"
    rm resolve.run
    echo "Unpacked: $(du -sh "$resolve" | cut -f1)"
}

# The screen is drawn by the card: with a software renderer, Resolve stays at "Loading color page".
session() {
    rm -rf "$XDG_RUNTIME_DIR" /tmp/.X9-lock /tmp/.X11-unix/X9
    mkdir -m 700 "$XDG_RUNTIME_DIR"
    dbus-daemon --session --address="$DBUS_SESSION_BUS_ADDRESS" --fork
    pipewire & sleep 1
    wireplumber & pipewire-pulse &
    DRI_PRIME=1 weston --backend=headless --renderer=gl --socket=wl-trial --width=1920 --height=1080 > /tmp/weston.log 2>&1 &
    sleep 2
    WAYLAND_DISPLAY=wl-trial DRI_PRIME=1 Xwayland :9 -geometry 1920x1080 -retro > /tmp/xwayland.log 2>&1 &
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

# Opens a new project with the settings of a first start.
open() {
    local mic=yes language="" script="" pid
    export DRI_PRIME=1
    while [[ $# -gt 0 ]]; do
        case "$1" in
            --no-microphone) mic=no ;;
            --card) export ROCR_VISIBLE_DEVICES="$2" CUDA_VISIBLE_DEVICES="$2"; shift ;;
            --language) language="$2"; shift ;;
            --script) script="$2"; shift ;;
            *) echo "Unknown option: $1" >&2; exit 2 ;;
        esac
        shift
    done
    rm -rf "$results" "$data" "$HOME/Videos"
    mkdir -p "$results" "$HOME/Videos" "$data/configs" "$data/Fusion/Scripts/Utility"
    [[ -z $script ]] || cp "/tool/$script" "$data/Fusion/Scripts/Utility/"
    for _ in {1..20}; do ! xdotool getdisplaygeometry > /dev/null 2>&1 || break; sleep 0.5; done
    [[ $mic == no ]] || microphone
    start
    if [[ -n $language ]]; then
        # The file only exists after a first start.
        kill -9 "$pid"
        wait "$pid" 2> /dev/null || true
        sleep 1
        sed -i "s#<Language>[^<]*<#<Language>$language<#" "$data/configs/config.user.xml"
        start
    fi
}

# The window that lists the projects, from the second start on: its title follows the language.
lists_projects() {
    local window
    for window in $(xdotool search --onlyvisible --name '.+' 2> /dev/null); do
        [[ $(xdotool getwindowgeometry "$window" 2> /dev/null) != *1350x768* ]] || return 0
    done
    return 1
}

start() {
    # Its output would keep "podman exec" waiting for as long as Resolve is open.
    setsid "$resolve/bin/resolve" > "$results/resolve.log" 2>&1 < /dev/null &
    pid=$!
    for _ in {1..60}; do
        sleep 1
        kill -0 "$pid" 2> /dev/null || { echo "Resolve closed by itself"; tail -n 5 "$results/resolve.log"; exit 1; }
        if xdotool search --name "Welcome to DaVinci" > /dev/null 2>&1; then
            xdotool mousemove 1041 777 click 1 # Continue
        elif xdotool search --name "^DaVinci Resolve - |Project Manager" > /dev/null 2>&1 || lists_projects; then
            sleep 3
            ! lists_projects || steps d:440,332 s:1.5 k:Return # New Project, with the name proposed
            sleep 5
            xdotool mousemove 1075 637 click 1 # closes the news of a more recent version
            sleep 1
            picture open
            grep -aA 3 "Automatic GPU Selection" "$data/logs/ResolveDebug.txt" | grep -ao '"[^"]*"' | sed 's/^/Computes with /' || true
            return
        fi
    done
    picture open
    echo "Resolve did not open a project in 60 s"
    exit 1
}

# How close the image is to the test pattern, from 0 to 1, and the volume: -91 dB is silence.
measure() {
    local like volume
    like="$(ffmpeg -i "$1" -f lavfi -i "testsrc2=s=1280x720:r=$2:d=$3" -lavfi \
        '[0:v]scale=640:360,format=yuv420p[a];[1:v]scale=640:360,format=yuv420p[b];[a][b]ssim' -f null - 2>&1 | grep -oP 'All:\K[0-9.]+' || true)"
    volume="$(ffmpeg -i "$1" -af volumedetect -vn -f null - 2>&1 | grep -oP 'mean_volume: \K[-0-9.]+' || true)"
    echo "${like:-0} ${volume:--91}"
}

export_trial() {
    local size="" last like volume
    open "$@"
    ffmpeg -v error -y -f lavfi -i testsrc2=s=1280x720:r=25:d=4 -f lavfi -i sine=r=48000:d=4 \
        -c:v dnxhd -profile:v dnxhr_hq -pix_fmt yuv422p -c:a pcm_s16le "$HOME/Videos/clip.mov"
    # The Cut page; the clip, whose frame rate becomes the one of the project; a timeline with it.
    steps c:806,1062 s:1.5 c:480,300 k:ctrl+i s:2.5 "t:$HOME/Videos/clip.mov" k:Return s:3 p:import \
        c:1132,618 s:2.5 c:60,150 s:1 k:ctrl+a k:ctrl+n s:2 c:898,554 c:1138,628 s:2.5 p:timeline
    # The Deliver page: name, folder, queue, render.
    steps c:1316,1062 s:3 d:225,168 k:ctrl+a t:export k:Tab c:225,197 k:ctrl+a "t:$HOME/Videos" k:Tab s:1 \
        c:342,1006 s:4 p:queue c:1836,518
    for _ in {1..25}; do
        sleep 1
        last="$size" size="$(stat -c %s "$HOME/Videos/export.mov" 2> /dev/null || true)"
        [[ -z $size || $size != "$last" ]] || break
    done
    picture export
    [[ -n $size ]] || { echo "FAILED  no exported file after 25 s"; exit 1; }
    read -r like volume <<< "$(measure "$HOME/Videos/export.mov" 25 4)"
    echo "Exported: $((size / 1000000)) MB, image $like, sound $volume dB"
    awk -v l="$like" -v v="$volume" 'BEGIN { exit !(l > 0.9 && v > -60) }' || { echo "FAILED  wrong image or no sound"; exit 1; }
    echo "ok      import, timeline and export"
}

libraries() {
    local missing
    missing="$(ldd -r "$resolve/bin/resolve" 2>&1 | grep -E 'not found|undefined symbol' || true)"
    basename "$resolve"/libs/libglib-2.0.so.0.*
    echo "From Fedora, and related to glib: $(ldd "$resolve/bin/resolve" | grep -v "$resolve" | grep -oE 'lib(g(lib|object|io|module|thread)|pango|cairo|rsvg|gdk)[^ ]*' | sort -u | tr '\n' ' ')"
    [[ -z $missing ]] || { echo "$missing"; echo "FAILED  missing libraries or symbols"; exit 1; }
    echo "ok      no missing library, no missing symbol"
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
    local kind name codec sound state file like=- volume=- said="not read"
    IFS='|' read -r kind name codec sound state <<< "$1"
    file="$HOME/Videos/${name//./_}.mov"
    if [[ $kind == READ && -s $file ]]; then
        read -r like volume <<< "$(measure "$file" 24 1)"
        said="$(awk -v l="$like" -v v="$volume" 'BEGIN { print (l > 0.9 ? "image" : "no image") ", " (v > -60 ? "sound" : "silent") }')"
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
    export -f verdict measure
    # shellcheck disable=SC2016  # each bash reads its own line
    grep '^READ' "$results/script.txt" | tr '\n' '\0' | xargs -0 -P 8 -I '{}' bash -c 'verdict "$1"' _ '{}' | sort | tee "$results/formats.txt"
    echo "What it writes: writes.txt"
}

titles() {
    run_script titles.lua
    grep '^TITLE' "$results/script.txt"
    montage -label '%t' "$results"/title-*.png -geometry 480x270+4+4 -tile 4x "$results/titles.png"
    echo "To look at: titles.png. An empty box is a missing letter."
}

case "$1" in
    packages | unpack | session | steps | open | libraries | formats | titles) "$@" ;;
    export) export_trial "${@:2}" ;;
esac
