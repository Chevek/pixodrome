#!/usr/bin/bash
# Makes one clip of one second for each format, in the directory given, for the trial of the
# formats: v-*, whose image is in question, and a-*, whose sound is. In a container only.
#
#   clips.sh DIRECTORY [v|a]     only the images, or only the sounds
set -euo pipefail
mkdir -p "$1"
cd "$1"
only="${2:-}"
clip() {
    local file="$1"
    shift
    [[ $file == "$only"* ]] || return 0
    # A few threads each: they all run at once.
    timeout 60 ffmpeg -v error -y -threads 1 -f lavfi -i testsrc2=s=1280x720:r=24:d=1 -f lavfi -i sine=f=440:r=48000:d=1 \
        -threads 2 -filter_threads 1 "$@" "$file" 2> "$file.log" || { echo "Not made: $file"; rm -f "$file"; }
    rm -f "$file.log"
}
eight=(-pix_fmt yuv420p) ten=(-pix_fmt yuv420p10le) wide=(-pix_fmt yuv422p10le) pcm=(-c:a pcm_s16le) mp3=(-c:a libmp3lame) opus=(-c:a libopus)
x265=(-c:v libx265 -x265-params log-level=error -tag:v hvc1)

clip v-h264.mov -c:v libx264 "${eight[@]}" "${pcm[@]}" &
clip v-h264-10bit.mov -c:v libx264 "${ten[@]}" "${pcm[@]}" &
clip v-h265.mov "${x265[@]}" "${eight[@]}" "${pcm[@]}" &
clip v-h265-10bit.mov "${x265[@]}" "${ten[@]}" "${pcm[@]}" &
clip v-h266.mp4 -c:v libvvenc "${ten[@]}" "${mp3[@]}" &
clip v-av1.mp4 -c:v libsvtav1 "${eight[@]}" "${mp3[@]}" &
clip v-av1-10bit.mkv -c:v libsvtav1 "${ten[@]}" "${pcm[@]}" &
clip v-vp8.mkv -c:v libvpx -b:v 5M "${eight[@]}" "${opus[@]}" &
clip v-vp9.mkv -c:v libvpx-vp9 -b:v 5M "${eight[@]}" "${opus[@]}" &
clip v-mpeg2.mov -c:v mpeg2video -b:v 20M "${eight[@]}" "${pcm[@]}" &
clip v-mpeg4.mov -c:v mpeg4 -b:v 10M "${eight[@]}" "${pcm[@]}" &
clip v-mjpeg.mov -c:v mjpeg -pix_fmt yuvj422p "${pcm[@]}" &
wait
clip v-prores422hq.mov -c:v prores_ks -profile:v 3 "${wide[@]}" "${pcm[@]}" &
clip v-prores4444.mov -c:v prores_ks -profile:v 4 -pix_fmt yuva444p10le "${pcm[@]}" &
clip v-cineform.mov -c:v cfhd "${wide[@]}" "${pcm[@]}" &
clip v-ffv1.mkv -c:v ffv1 "${eight[@]}" "${pcm[@]}" &
clip v-png.mov -c:v png -pix_fmt rgb24 "${pcm[@]}" &
clip v-apv.mov -c:v liboapv "${wide[@]}" "${pcm[@]}" &
clip v-apv.mp4 -c:v liboapv "${wide[@]}" "${mp3[@]}" &
for kind in lb:yuv422p sq:yuv422p hq:yuv422p hqx:yuv422p10le 444:yuv444p10le; do
    clip "v-dnxhr-${kind%:*}.mov" -c:v dnxhd -profile:v "dnxhr_${kind%:*}" -pix_fmt "${kind#*:}" "${pcm[@]}" &
done
wait
dnxhr=(-c:v dnxhd -profile:v dnxhr_lb -pix_fmt yuv422p)
clip v-dnxhr-hq.mxf -c:v dnxhd -profile:v dnxhr_hq -pix_fmt yuv422p "${pcm[@]}" &
clip v-dnxhr-hq.mkv -c:v dnxhd -profile:v dnxhr_hq -pix_fmt yuv422p "${pcm[@]}" &
# Beside an image that Resolve reads: AV1 for the sounds that only fit in .mkv.
for sound in pcm_s16le pcm_s24le pcm_f32le alac libmp3lame aac ac3 eac3; do
    clip "a-$sound.mov" "${dnxhr[@]}" -c:a "$sound" &
done
for sound in flac libopus libvorbis; do
    clip "a-$sound.mkv" -c:v libsvtav1 "${eight[@]}" -c:a "$sound" &
done
wait
