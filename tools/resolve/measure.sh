# shellcheck shell=bash
# How the trials judge a video that was made: its image and its sound. To source, in a container:
# tools/resolve/inside.sh and tests/containers/converter-formats.sh.

# measure FILE REFERENCE...: how close the image is to that of the reference, from 0 to 1, then the
# volume of the quietest sound track, in dB: -91 is silence, or no sound at all. The reference is what
# ffmpeg opens: -i original.mp4, or -f lavfi -i testsrc2=...
measure() {
    local file="$1" like volume
    shift
    # In the same frame: DaVinci Resolve adds black bars around an image that is not 16:9.
    local frame='scale=640:360:force_original_aspect_ratio=decrease,pad=640:360:-1:-1,setsar=1,format=yuv420p'
    like="$(ffmpeg -nostdin -i "$file" "$@" -lavfi "[0:v]${frame}[a];[1:v]${frame}[b];[a][b]ssim" -f null - 2>&1 |
        grep -oP 'All:\K[0-9.]+' || true)"
    volume="$(ffmpeg -nostdin -i "$file" -map 0:a -af volumedetect -f null - 2>&1 | grep -oP 'mean_volume: \K[-0-9.]+' |
        sort -g | head -n 1 || true)"
    echo "${like:-0} ${volume:--91}"
}
