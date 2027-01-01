#!/usr/bin/bash
# Converts short videos with the graphics card of this computer, and reads each new file again. What
# tests/containers/converter-card.sh runs in its container. On a computer with a card that no
# container can use, run it as an ordinary user: it only writes in a new folder of /var/tmp, which it
# removes.
#
#   converter-card-inside.sh [--card FORMAT,...] [--processor FORMAT,...]
#
# --card: what the graphics card must convert, as h264,h265 does with an AMD card and the Mesa of
# Terra. --processor: what it must leave to the processor, without an error. Otherwise, it only says
# who did it.
set -euo pipefail
by_card="" by_processor=""
while [[ $# -gt 0 ]]; do
    case "$1" in
        --card) by_card=",${2:?}," ;;
        --processor) by_processor=",${2:?}," ;;
        *) sed -n '2,/^set /s/^# \{0,1\}//p' "$0"; exit 2 ;;
    esac
    shift 2
done
work="$(mktemp -d /var/tmp/converter-card.XXXXXX)"
trap 'rm -rf "$work"' EXIT
cd "$work"
bad=0
wrong() { echo "FAIL $1"; bad=1 said="    "; }
encode() { ffmpeg -nostdin -v error -y "$@"; }

# original WIDTHxHEIGHT [hdr]: three seconds, as an editor exports them.
original() {
    local pixels=yuv420p colors=""
    [[ -z ${2:-} ]] || pixels=yuv420p10le colors=",setparams=color_primaries=bt2020:color_trc=smpte2084:colorspace=bt2020nc"
    [[ -e $1${2:-}.mkv ]] || encode -f lavfi -i "testsrc2=s=$1:r=30:d=3" -f lavfi -i "sine=d=3" \
        -vf "format=$pixels$colors" -c:v ffv1 -c:a pcm_s16le "$1${2:-}.mkv"
}

# convert VIDEO OPTION...: sets file, who and seconds.
convert() {
    local video="$1" before=$EPOCHREALTIME
    shift
    rm -rf new; mkdir new
    pixodrome-converter after-editing --yes --folder new "$@" "$video" > said 2>&1 || { wrong "$video $*"; cat said; return 1; }
    seconds="$(awk -v a="$before" -v b="$EPOCHREALTIME" 'BEGIN { gsub(",", ".", a); gsub(",", ".", b); printf "%.1f", b - a }')"
    file="$(echo new/*)"
    who="$(grep -oP '^Converted by the \K[^:]*' said)"
    ! grep -q "card failed" said || { wrong "$video $*: the card failed on the way"; cat said; }
}

# try FORMAT SIZE [hdr]
try() {
    local format="$1" size="$2" hdr="${3:-}" pixels=yuv420p name images least shown said=ok
    name="$format $size${hdr:+ HDR}"
    original "$size" "$hdr"
    convert "$size$hdr.mkv" --format "$format" || return 0
    [[ -z $hdr ]] || pixels=yuv420p10le
    # The size of the image itself: the one that the file says can be another.
    shown="$(ffmpeg -nostdin -v info -i "$file" -frames:v 1 -vf showinfo -f null - 2>&1 | grep -oP ' s:\K[0-9]+x[0-9]+' | head -n 1)"
    [[ $shown == "$size" ]] || wrong "$name: the image is $shown"
    # Each image, also for a player that only reads the headers of the file, not those of the images.
    local only=()
    case "$format" in
        h264) only=(-bsf:v "filter_units=remove_types=7-8") ;;
        h265*) only=(-bsf:v "filter_units=remove_types=32-34") ;;
    esac
    encode -i "$file" -map 0:v -c copy "${only[@]}" headers.mp4
    # By their order: a .mkv rounds the time of each one.
    local same="format=$pixels,settb=1/30,setpts=N"
    encode -i headers.mp4 -i "$size$hdr.mkv" -lavfi "[0:v]${same}[a];[1:v]${same}[b];[a][b]ssim=stats_file=like" -f null - 2> errors ||
        wrong "$name: it cannot be read"
    [[ ! -s errors ]] || wrong "$name: $(wc -l < errors) errors, such as $(head -n 1 errors)"
    images="$(wc -l < like)"
    least="$(grep -oP 'All:\K[0-9.]+' like | sort -g | head -n 1)"
    [[ $images == 90 ]] || wrong "$name: $images images instead of 90"
    awk -v like="${least:-0}" 'BEGIN { exit !(like >= 0.95) }' || wrong "$name: another image, ${least:-0}"
    if [[ -n $hdr ]]; then
        ffprobe -v error -select_streams v -show_entries stream=pix_fmt,color_transfer -of csv=p=0 "$file" |
            grep -qx "yuv420p10le,smpte2084" || wrong "$name: HDR is lost"
    fi
    # Each card has its own sizes for AV1.
    if [[ $by_card == *",$format,"* && $who != *card ]]; then wrong "$name: converted by the $who"; fi
    if [[ $by_processor == *",$format,"* && $who != processor ]]; then wrong "$name: converted by the $who"; fi
    printf '%-4s %-26s %-20s image %s, %s s\n' "$said" "$name" "$who" "$least" "$seconds"
}

for size in 1280x720 1920x1080 1080x1920; do
    for format in h264 h265 av1; do try "$format" "$size"; done
done
for size in 1920x1080 3840x2160; do
    for format in h265-10-bit av1; do try "$format" "$size" hdr; done
done

# A limit, with what is the hardest to make small.
encode -f lavfi -i "testsrc2=s=1280x720:r=30:d=60,noise=alls=40:allf=t" -f lavfi -i "sine=d=60" \
    -c:v libx264 -preset ultrafast -crf 14 -pix_fmt yuv420p -c:a pcm_s16le noise.mov
if convert noise.mov --for discord --limit discord=5MB --with card; then
    size="$(stat --format=%s "$file")"
    [[ $size -le 5000000 ]] || wrong "a limit of 5 MB: $size bytes"
    echo "ok   a limit of 5 MB: $size bytes, $who"
fi

# Larger than what any card of today writes. Only asked: the processor would need too much memory.
original 8448x4752
pixodrome-converter after-editing --for copy --with card 8448x4752.mkv <<< n > said 2>&1 || true
if grep -q "^Converted by the processor: no graphics card here can write this$" said; then
    echo "ok   too large for a card: the processor, and the command says it"
else
    wrong "too large for a card"
    cat said
fi
exit "$bad"
