#!/usr/bin/bash
# What tests/containers/converter.sh runs in its container, as an ordinary user: makes short videos,
# converts them with pixodrome-converter, and reads each new file again with ffmpeg.
#
# To add a format or a usage: a line in "conversions" below.
set -euo pipefail
[[ -e /run/.containerenv ]] || { echo "Only in a container" >&2; exit 1; }
here="$(dirname "$0")"
# shellcheck source=tools/resolve/measure.sh
. "$here/measure.sh"
mkdir -p ~/videos ~/new ~/reports
cd ~/videos

# What the user has: two seconds each, whose image always moves.
originals() {
    local image=(-f lavfi -i "testsrc2=s=1280x720:r=30:d=2") sound=(-f lavfi -i "sine=f=440:r=48000:d=2")
    make phone.mp4 "${image[@]}" "${sound[@]}" -c:v libx264 -pix_fmt yuv420p -c:a aac
    # As OBS Studio does, with a track for the game and another for the voice.
    make recording.mkv "${image[@]}" "${sound[@]}" -f lavfi -i "sine=f=880:r=48000:d=2" -map 0 -map 1 -map 2 \
        -c:v libx265 -x265-params log-level=error -pix_fmt yuv420p -c:a aac
}

# convert VIDEO CODECS ARGUMENT...: what pixodrome-converter makes of this video with these arguments
# is one file, which contains these codecs, as ffprobe names them: the image, then each sound track.
# Before it, gap=N: how far the size may be from the estimate, in % (3).
conversions() {
    convert phone.mp4 "dnxhd pcm_s16le" before-editing
    convert recording.mkv "dnxhd pcm_s16le pcm_s16le" before-editing
}

make() { ffmpeg -nostdin -v error "${@:2}" "$1"; }
probe() { ffprobe -v error -of default=noprint_wrappers=1:nokey=1 -show_entries "$1" "$2"; }
holds() { awk "BEGIN { exit !($1) }"; }

# What is wrong with this file, made from this video: nothing if it is right.
problems() {
    local file="$1" video="$2" wanted="$3" codecs before after like volume
    codecs="$(probe stream=codec_name "$file" | xargs)"
    [[ $codecs == "$wanted" ]] || echo "it contains \"$codecs\" instead of \"$wanted\""
    before="$(probe format=duration "$video")" after="$(probe format=duration "$file")"
    holds "($after - $before)^2 <= 0.1^2" || echo "it lasts $after s instead of $before s"
    read -r like volume <<< "$(measure "$file" -i "$video")"
    holds "$like >= 0.95" || echo "its image is not that of the original: $like"
    holds "$volume > -60" || echo "it is silent: $volume dB"
}

# In bytes, from what the converter shows, such as "Estimated size: 24 MB".
estimate() {
    awk -F ': ' '$1 == "Estimated size" { split($2, size, " ")
        print size[1] * 1000 ^ index("kMGT", substr(size[2], 1, 1)); exit }' "$1"
}

# A few at once, as some formats are slow.
count=0
convert() {
    while (($(jobs -pr | wc -l) >= 4)); do wait -n || true; done
    count=$((count + 1))
    report "$(printf %02d "$count")" "${gap:-3}" "$@" &
}
report() {
    local number="$1" gap="$2" video="$3" wanted="$4" code=0 files wrong size said
    shift 4
    local folder=~/new/"$number" shown=~/reports/"$number"
    mkdir "$folder"
    timeout 120 pixodrome-converter "$@" --folder "$folder" "$video" > "$shown.output" 2>&1 <<< y || code=$?
    files=("$folder"/*)
    if [[ $code != 0 || ${#files[@]} != 1 || ! -f ${files[0]} ]]; then
        wrong="the converter ends with $code, and leaves: $(ls "$folder")"$'\n'"$(< "$shown.output")"
    else
        wrong="$(problems "${files[0]}" "$video" "$wanted")"
        size="$(stat -c %s "${files[0]}")" said="$(estimate "$shown.output")"
        holds "${said:-0} > 0 && ($size - ${said:-0})^2 <= ($size * $gap / 100)^2" ||
            wrong+="${wrong:+$'\n'}its size is $size bytes, not about ${said:-unknown}"
    fi
    if [[ -z $wrong ]]; then
        echo "ok   $video, $*: $wanted, $size bytes for $said announced"
    else
        echo "FAIL $video, $*: $wrong"
    fi > "$shown"
}

# The trial itself has to see a wrong file.
sees() {
    local what="$1" expected="$2" found
    shift 2
    make ~/wrong.mov -i ~/new/01/* "$@"
    found="$(problems ~/wrong.mov phone.mp4 "dnxhd pcm_s16le")"
    rm ~/wrong.mov
    if [[ $found == "$expected"* ]]; then
        echo "ok   the trial sees $what"
    else
        echo "FAIL the trial does not see $what: ${found:-nothing}"
    fi
}

originals
sha256sum -- * > ~/before
stat -c '%n %s %Y %a' -- * >> ~/before
conversions
wait
{
    for ((number = 1; number <= count; number++)); do
        cat ~/reports/"$(printf %02d "$number")" || echo "FAIL the conversion $number has no result"
    done
    sees "a silent sound" "it is silent" -c:v copy -c:a pcm_s16le -af volume=0
    sees "another image" "its image is not" -c:v dnxhd -profile:v dnxhr_hq -pix_fmt yuv422p -vf hflip -c:a copy
    sees "a video cut short" "it lasts" -c copy -t 1
    { sha256sum -- *; stat -c '%n %s %Y %a' -- *; } | cmp -s - ~/before && echo "ok   the originals did not change" ||
        echo "FAIL the originals changed"
} | tee ~/result
[[ -s ~/result ]] && ! grep -q '^FAIL' ~/result
