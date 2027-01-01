#!/usr/bin/bash
# What tests/containers/converter.sh runs in its container, as an ordinary user: makes short videos,
# converts them with pixodrome-converter, and reads each new file again with ffmpeg.
#
# To add a format: a line in "conversions" below. To add a use: a line in "uses".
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
    # A phone that films upright, with fewer images in the dark, and 10 bits for HDR.
    local hdr="setparams=color_primaries=bt2020:color_trc=arib-std-b67:colorspace=bt2020nc"
    make hdr.mp4 "${image[@]}" "${sound[@]}" -vf "select=not(between(t\,1\,1.5)*mod(n\,2)),$hdr" \
        -fps_mode vfr -c:v libx265 -x265-params log-level=error -pix_fmt yuv420p10le -c:a aac
    ffmpeg -nostdin -v error -display_rotation 90 -i hdr.mp4 -c copy upright.mp4
    rm hdr.mp4
    make av1.mkv "${image[@]}" "${sound[@]}" -c:v libsvtav1 -svtav1-params preset=10 -pix_fmt yuv420p -c:a libopus 2> /dev/null
    make dnxhr.mkv "${image[@]}" "${sound[@]}" -c:v dnxhd -profile:v dnxhr_hq -pix_fmt yuv422p -c:a pcm_s16le
    # Its images are stored out of order, without saying when each is shown.
    make camera.mpg "${image[@]}" "${sound[@]}" -c:v mpeg2video -b:v 20M -bf 2 -c:a ac3
    # Left half transparent, as a title to put over another video. Black below, as DaVinci Resolve
    # shows it alone: its export can then be compared to it.
    make title.mov "${image[@]}" "${sound[@]}" -vf "format=yuva444p10le,geq=lum='if(lt(X,W/2),64,lum(X,Y))':cb='if(lt(X,W/2),512,cb(X,Y))':\
cr='if(lt(X,W/2),512,cr(X,Y))':a='if(lt(X,W/2),0,1023)'" \
        -c:v prores_ks -threads 4 -profile:v 4 -c:a pcm_s16le
    # A sound of 24 bits that DaVinci Resolve is not known to read.
    make deep.mkv "${image[@]}" "${sound[@]}" -c:v libsvtav1 -svtav1-params preset=10:lp=2 -pix_fmt yuv420p -c:a pcm_s24be 2> /dev/null
    montages "${sound[@]}"
}

# What DaVinci Resolve exports, above 1080p, upright, and in HDR: DNxHR and PCM. The last two show the
# same image as sdr.mkv, whose white becomes the one of paper in HDR.
montages() {
    local sound=("$@") dnxhr=(-c:v dnxhd -threads 4 -c:a pcm_s16le) curve
    make montage.mov -f lavfi -i "testsrc2=s=2560x1440:r=30:d=2" "${sound[@]}" "${dnxhr[@]}" -profile:v dnxhr_hq -pix_fmt yuv422p
    make vertical.mov -f lavfi -i "testsrc2=s=720x1280:r=30:d=2" "${sound[@]}" "${dnxhr[@]}" -profile:v dnxhr_hq -pix_fmt yuv422p
    make sdr.mkv -f lavfi -i "testsrc2=s=1280x720:r=30:d=2" "${sound[@]}" -c:a pcm_s16le -c:v ffv1 \
        -vf "scale=out_color_matrix=bt709,format=yuv444p10le,setparams=color_primaries=bt709:color_trc=bt709:colorspace=bt709:range=tv"
    for curve in pq=smpte2084 hlg=arib-std-b67; do
        make "${curve%=*}.mov" -i sdr.mkv "${dnxhr[@]}" -profile:v dnxhr_hqx -vf "zscale=t=linear:npl=100,format=gbrpf32le,\
zscale=p=bt2020:t=${curve#*=}:m=bt2020nc:r=tv:npl=203,format=yuv422p10le"
    done
}

# convert VIDEO CODECS ARGUMENT...: what pixodrome-converter makes of this video with these arguments
# is one file, which contains these codecs, as ffprobe names them: the image, then each sound track.
# Before it, gap=N: how far the size may be from the estimate, in % (3).
conversions() {
    convert phone.mp4 "dnxhd pcm_s16le" before-editing
    convert recording.mkv "dnxhd pcm_s16le pcm_s16le" before-editing
    convert phone.mp4 "dnxhd pcm_s16le" before-editing --lighter
    convert upright.mp4 "dnxhd pcm_s16le" before-editing
    # Copied: the estimate counts the sound of the original too.
    gap=30 convert av1.mkv "av1 pcm_s16le" before-editing
    convert dnxhr.mkv "dnxhd pcm_s16le" before-editing
    gap=10 convert camera.mpg "mpeg2video pcm_s16le" before-editing
    gap=50 convert deep.mkv "av1 pcm_s24le" before-editing
    # Each format that the user can choose. Except DNxHR, their size depends on the image, and this one
    # is not a filmed one: only the order of magnitude is right.
    convert av1.mkv "dnxhd pcm_s16le" before-editing --format dnxhr-hq
    convert av1.mkv "dnxhd pcm_s16le" before-editing --format dnxhr-sq
    gap=200 convert phone.mp4 "prores pcm_s16le" before-editing --format prores-422-hq
    gap=300 convert title.mov "prores pcm_s16le" before-editing --format prores-4444
    gap=200 convert phone.mp4 "cfhd pcm_s16le" before-editing --format cineform
    gap=900 convert phone.mp4 "ffv1 pcm_s16le" before-editing --format ffv1
    gap=200 convert phone.mp4 "apv pcm_s16le" before-editing --format apv
    gap=900 convert phone.mp4 "av1 pcm_s16le" before-editing --format av1
}

# share VIDEO USES FILE...: what pixodrome-converter makes of this video for these uses is exactly these
# files. Each one: "the end of its name: what it contains", which is the codecs, the width and the
# height, then the colours if the video was in HDR. Instead of the uses, "--format FORMATS", or both. Before it, like=VIDEO: another video that shows what the
# image must be; least=N: how close
# to it, from 0 to 1 (0.95).
uses() {
    share montage.mov share-anywhere,youtube,tiktok-instagram,whatsapp,discord,tv,website,copy \
        "Share Anywhere, TikTok and Instagram, Discord.mp4: h264 aac 1920 1080" \
        "YouTube.mp4: h264 aac 2560 1440" \
        "WhatsApp.mp4: h264 aac 1280 720" \
        "TV.mp4: hevc aac 2560 1440" \
        "Website.webm: vp9 opus 1920 1080" \
        "Copy.mp4: hevc aac 2560 1440"
    share vertical.mov tiktok-instagram,whatsapp,tv \
        "TikTok and Instagram, TV.mp4: h264 aac 720 1280" \
        "WhatsApp.mp4: h264 aac 720 1280"
    # Without HDR, the image must not be grey: a mere copy of its numbers is at 0.88 from it, or 0.92.
    like=sdr.mkv share pq.mov share-anywhere,website \
        "Share Anywhere.mp4: h264 aac 1280 720 bt709 bt709 bt709" \
        "Website.webm: vp9 opus 1280 720 bt709 bt709 bt709"
    like=sdr.mkv share hlg.mov share-anywhere "Share Anywhere.mp4: h264 aac 1280 720 bt709 bt709 bt709"
    share phone.mp4 "--format h264,h264-simple,h265,h265-10-bit,vp9,av1,h266" \
        "H.264.mp4: h264 aac 1280 720" \
        "Simple H.264.mp4: h264 aac 1280 720" \
        "H.265.mp4: hevc aac 1280 720" \
        "H.265 10-bit.mp4: hevc aac 1280 720" \
        "VP9.webm: vp9 opus 1280 720" \
        "AV1.mp4: av1 aac 1280 720" \
        "H.266.mp4: vvc aac 1280 720"
    # So small an image cannot be closer to the original: without any other loss, it is at 0.91. And
    # Xvid does not say how its colours are coded.
    least=0.85 share phone.mp4 "--format mpeg2,xvid" \
        "MPEG-2.mpg: mpeg2video mp2 720 406" \
        "Xvid.avi: mpeg4 mp3 720 406"
    share pq.mov "--for copy --format av1,h266" \
        "Copy.mp4: hevc aac 1280 720 bt2020nc smpte2084 bt2020" \
        "AV1.mp4: av1 aac 1280 720 bt2020nc smpte2084 bt2020" \
        "H.266.mp4: vvc aac 1280 720 bt2020nc smpte2084 bt2020"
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
    holds "$like >= ${least:-0.95}" || echo "its image is not that of the original: $like"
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

share() {
    while (($(jobs -pr | wc -l) >= 4)); do wait -n || true; done
    count=$((count + 1))
    report_uses "$(printf %02d "$count")" "${like:-$1}" "$@" &
}
report_uses() {
    local number="$1" reference="$2" video="$3" uses="$4" code=0 expected file image sound size found wrong
    shift 4
    local folder=~/new/"$number" shown=~/reports/"$number" asked=(--for "$uses") images
    [[ $uses != --* ]] || read -ra asked <<< "$uses"
    mkdir "$folder"
    images="$(count_images "$video")"
    timeout 120 pixodrome-converter after-editing "${asked[@]}" --folder "$folder" "$video" > "$shown.output" 2>&1 <<< y || code=$?
    if [[ $code != 0 || $(find "$folder" -type f | wc -l) != "$#" ]]; then
        echo "FAIL $video for $uses: the converter ends with $code, and leaves: $(ls "$folder")"$'\n'"$(< "$shown.output")" > "$shown"
        return
    fi
    for expected; do
        file="$folder/${video%.*} - ${expected%%: *}"
        read -r image sound size <<< "${expected#*: }"
        wrong="$(problems "$file" "$reference" "$image $sound")"
        found="$(probe stream=width,height,color_space,color_transfer,color_primaries "$file" | xargs)"
        [[ "$found " == "$size "* ]] || wrong+="${wrong:+$'\n'}its image is \"$found\" instead of \"$size\""
        # An encoder can forget the last ones, and the sound hides it.
        found="$(count_images "$file")"
        [[ $found == "$images" ]] || wrong+="${wrong:+$'\n'}it has $found images instead of $images"
        # To play before the end of the download.
        [[ $file != *.mp4 ]] || holds "$(place_of moov "$file") < $(place_of mdat "$file")" ||
            wrong+="${wrong:+$'\n'}its index is not at the start"
        size="$(stat -c %s "$file")"
        [[ $file != *Discord* || $size -le 20000000 ]] && [[ $file != *WhatsApp* || $size -le 64000000 ]] ||
            wrong+="${wrong:+$'\n'}it is over the limit of its service: $size bytes"
        if [[ -z $wrong ]]; then
            echo "ok   $video for ${expected%%: *}: ${expected#*: }, $size bytes"
        else
            echo "FAIL $video for ${expected%%: *}: $wrong"
        fi
    done > "$shown"
}
count_images() {
    ffprobe -v error -select_streams v:0 -count_packets -show_entries stream=nb_read_packets -of csv=p=0 "$1" | head -n 1 | tr -d ,
}
place_of() { grep -abom1 "$1" "$2" | head -n 1 | cut -d : -f 1; }

# A video that is much larger than estimated fills the disk: it is said, and nothing is left.
full_disk() {
    local code=0
    make ~/noise.mov -f lavfi -i "color=gray:s=1280x720:r=30:d=4,noise=alls=60:allf=t" -c:v dnxhd -threads 4 \
        -profile:v dnxhr_hq -pix_fmt yuv422p
    pixodrome-converter after-editing --for copy --folder /small ~/noise.mov > ~/full.output 2>&1 <<< y || code=$?
    if [[ $code == 1 && -z $(ls /small) ]] && grep -q 'for Copy: the disk is full' ~/full.output; then
        echo "ok   a disk that becomes full is said, and nothing is left there"
    else
        echo "FAIL a disk that becomes full: the converter ends with $code, and leaves: $(ls /small)"$'\n'"$(< ~/full.output)"
    fi
    rm ~/noise.mov
}

# A video of ten minutes for the services that limit the size: 20 MB for Discord, 64 MB for WhatsApp. It
# moves enough to need the whole limit, and is small enough to be converted in less than a minute.
long_video() {
    local code=0 name limit file size before after folder=~/new/long wrong
    make ~/long.mov -f lavfi -i "testsrc2=s=640x360:r=25:d=600,noise=alls=12:allf=t" -f lavfi -i "sine=f=440:r=48000:d=600" \
        -c:v libx264 -preset ultrafast -crf 23 -pix_fmt yuv420p -c:a pcm_s16le
    mkdir "$folder"
    timeout 300 pixodrome-converter after-editing --for discord,whatsapp --folder "$folder" ~/long.mov > ~/long.output 2>&1 <<< y || code=$?
    before="$(probe format=duration ~/long.mov)"
    for name in Discord=20000000 WhatsApp=64000000; do
        limit="${name#*=}" name="${name%=*}" wrong=""
        file="$folder/long - $name.mp4"
        if [[ $code != 0 || ! -f $file ]]; then
            echo "FAIL ten minutes for $name: the converter ends with $code"$'\n'"$(< ~/long.output)"
            continue
        fi
        size="$(stat -c %s "$file")" after="$(probe format=duration "$file")"
        # Much less would spoil the image for nothing.
        holds "$size <= $limit && $size >= $limit * 0.8" || wrong+=" its size is $size bytes for a limit of $limit;"
        holds "($after - $before)^2 <= 0.1^2" || wrong+=" it lasts $after s instead of $before s;"
        [[ $(probe stream=codec_name "$file" | xargs) == "h264 aac" ]] || wrong+=" its codecs are wrong;"
        if [[ -z $wrong ]]; then
            echo "ok   ten minutes for $name: $size bytes"
        else
            echo "FAIL ten minutes for $name:$wrong"
        fi
    done
    read_twice "$folder"
    # Already under a limit that would spoil its image: it is copied.
    mkdir "$folder/again"
    if pixodrome-converter after-editing --yes --for discord --limit discord=25MB --folder "$folder/again" \
        "$folder/long - Discord.mp4" > ~/long.output 2>&1 && grep -q 'Image: H.264, copied' ~/long.output &&
        [[ $(image_of "$folder"/again/*) == "$(image_of "$folder/long - Discord.mp4")" ]]; then
        echo "ok   a video already under the limit keeps its image"
    else
        echo "FAIL a video already under the limit: $(< ~/long.output)"
    fi
    rm -r ~/long.mov "$folder"
}
# The same video again for Discord, from two readings: under the limit, whole, and nothing else is left.
read_twice() {
    local folder="$1/twice" code=0 size after
    local file="$folder/long - Discord.mp4"
    mkdir "$folder"
    timeout 300 pixodrome-converter after-editing --yes --for discord --read-twice --folder "$folder" ~/long.mov \
        > ~/twice.output 2>&1 || code=$?
    if [[ $code != 0 || $(ls -A "$folder") != "long - Discord.mp4" ]] || ! grep -q 'Reading 2 of 2' ~/twice.output; then
        echo "FAIL two readings: the converter ends with $code, and leaves: $(ls -A "$folder")"$'\n'"$(< ~/twice.output)"
        return
    fi
    size="$(stat -c %s "$file")" after="$(probe format=duration "$file")"
    if holds "$size <= 20000000 && $size >= 16000000 && ($after - 600)^2 <= 0.1^2" &&
        [[ $(probe stream=codec_name "$file" | xargs) == "h264 aac" ]]; then
        echo "ok   ten minutes read twice for Discord: $size bytes$(grep -q 'made again' ~/twice.output && echo ", made again")"
    else
        echo "FAIL two readings: $size bytes, $after s"
    fi
}

# The system ends ffmpeg when the memory runs out, and only it: this is said, and nothing is left. And
# ffmpeg ends with the converter, even if this one is killed.
killed() {
    local code killed converter ffmpeg score folder=~/new/killed
    mkdir "$folder"
    make ~/busy.mkv -f lavfi -i "testsrc2=s=1280x720:r=30:d=60" -c:v libx264 -preset ultrafast -pix_fmt yuv420p
    for killed in ffmpeg converter; do
        pixodrome-converter after-editing --yes --format h266 --folder "$folder" ~/busy.mkv > ~/killed.output 2>&1 &
        converter=$!
        for _ in {1..200}; do
            ffmpeg="$(grep -lsz -- '^-progress$' /proc/[0-9]*/cmdline | grep -o '[0-9]*' | head -n 1)" || true
            [[ -z $ffmpeg || $(cat "/proc/$ffmpeg/comm" || true) != ffmpeg ]] || break
            sleep 0.05
        done
        # Chosen before any other program. Written just after its start.
        for _ in {1..40}; do
            score="$(< "/proc/$ffmpeg/oom_score_adj")"
            [[ $score != 1000 ]] || break
            sleep 0.05
        done
        kill -KILL "${!killed}"
        code=0
        # Without what bash says of it.
        { wait "$converter" || code=$?; } 2> /dev/null
        for _ in {1..100}; do [[ -e /proc/$ffmpeg ]] || break; sleep 0.05; done
        if [[ -e /proc/$ffmpeg || $score != 1000 ]]; then
            echo "FAIL $killed is killed: ffmpeg goes on, or would not be the first to end ($score)"
        elif [[ $killed == ffmpeg ]] && ! { [[ $code == 1 && -z $(ls "$folder") ]] && grep -q 'the memory ran out' ~/killed.output; }; then
            echo "FAIL ffmpeg is killed: the converter ends with $code, and leaves: $(ls "$folder")"$'\n'"$(< ~/killed.output)"
        else
            echo "ok   $killed is killed: ffmpeg ends, and nothing else goes on"
        fi
    done
    rm -r ~/busy.mkv "$folder"
}
# What is shown, and not what is stored: the messages beside the image are removed from a copy.
image_of() { ffmpeg -nostdin -v error -i "$1" -map 0:v -f md5 -; }

# What the codecs do not say of the video of a phone: HDR in 10 bits, upright, regular.
phone() {
    local file found wanted="720 1280 yuv422p10le bt2020nc arib-std-b67 bt2020 30/1 30/1"
    file="$(grep -l '^ok   upright.mp4' ~/reports/?? | sed 's|/reports/|/new/|')"
    found="$(probe stream=width,height,pix_fmt,r_frame_rate,avg_frame_rate,color_space,color_transfer,color_primaries \
        "$file"/* | grep -v '^0/0$' | xargs)"
    if [[ $found == "$wanted" ]]; then
        echo "ok   upright.mp4: $found"
    else
        echo "FAIL upright.mp4: $found, instead of $wanted"
    fi
}

# What was behind the title can still be seen on the left, and not on the right.
title() {
    local file part found=""
    file="$(grep -l '^ok   title.mov' ~/reports/?? | sed 's|/reports/|/new/|')"
    for part in 0 iw/2; do
        found+="$(ffmpeg -nostdin -v error -i "$file"/* -frames:v 1 -vf "alphaextract,crop=iw/2:ih:$part:0,\
format=gray,signalstats,metadata=print:key=lavfi.signalstats.YAVG:file=-" -f null - |
            sed -n 's/.*YAVG=//p' | tail -n 1) "
    done
    if [[ $found == "0 255 " ]]; then
        echo "ok   title.mov: the transparency is kept"
    else
        echo "FAIL title.mov: the transparency is $found, instead of 0 255"
    fi
}

# When and where it was filmed is kept before editing and in a copy for the user, and never shared.
filmed() {
    local folder=~/new/filmed date=2026-08-15T09:30:00.000000Z found all
    mkdir "$folder"
    make ~/filmed.mp4 -f lavfi -i testsrc2=s=320x240:r=30:d=2 -c:v libx264 -pix_fmt yuv420p \
        -timecode 10:20:30:00 \
        -metadata "creation_time=$date" -metadata location=+48.8584+002.2945/
    pixodrome-converter before-editing --yes --folder "$folder" ~/filmed.mp4 > ~/filmed.output 2>&1 || true
    pixodrome-converter after-editing --yes --for youtube,website,copy --folder "$folder" ~/filmed.mp4 >> ~/filmed.output 2>&1 || true
    found="$(for file in "$folder"/*; do
        echo "${file##* - }=$(probe format_tags=creation_time,location "$file" | xargs)" \
            "$(probe stream_tags=timecode "$file" | sort -u)"
    done | xargs)"
    all="$date +48.8584+002.2945/ 10:20:30:00"
    if [[ $found == "Copy.mp4=$all DaVinci Resolve.mov=$all Website.webm= YouTube.mp4=" ]]; then
        echo "ok   filmed.mp4: when and where are kept before editing and in a copy, and never shared"
    else
        echo "FAIL filmed.mp4: $found"$'\n'"$(< ~/filmed.output)"
    fi
    rm -r ~/filmed.mp4 "$folder"
    iphone
}
# The same for the names that an iPhone gives, and for chapters. The date is in two places: the usual
# one, which DaVinci Resolve reads, and the one of an iPhone.
iphone() {
    local folder=~/new/iphone date=2026-08-15T09:30:00.000000Z name=com.apple.quicktime names found all
    mkdir "$folder"
    printf ';FFMETADATA1\n[CHAPTER]\nTIMEBASE=1/1\nSTART=%s\nEND=%s\ntitle=%s\n' 0 1 Home > ~/chapters
    make ~/iphone.mov -f lavfi -i testsrc2=s=320x240:r=30:d=2 -i ~/chapters -map 0 -map_metadata 1 -c:v libx264 -pix_fmt yuv420p \
        -movflags use_metadata_tags -metadata "creation_time=$date" -metadata "$name.make=Apple" -metadata "$name.model=iPhone 17" \
        -metadata "$name.location.ISO6709=+48.8584+002.2945/" -metadata "$name.creationdate=2026-08-15T11:30:00+0200"
    pixodrome-converter before-editing --yes --folder "$folder" ~/iphone.mov > ~/iphone.output 2>&1 || true
    pixodrome-converter after-editing --yes --for youtube,website,copy --folder "$folder" ~/iphone.mov >> ~/iphone.output 2>&1 || true
    # Of a file that it made itself, too.
    pixodrome-converter after-editing --yes --for copy --folder "$folder" "$folder/iphone - DaVinci Resolve.mov" >> ~/iphone.output 2>&1 || true
    names="creation_time,$name.make,$name.model,$name.location.ISO6709,$name.creationdate"
    found="$(for file in "$folder"/*; do
        echo "${file##* - }=$(ffprobe -v error -show_chapters -show_entries "format_tags=$names:chapter_tags=title" -of json "$file" |
            grep -oE '"(creation_time|com\.[^"]*|title)": "[^";]*' | sed 's/.*: "//' | LC_ALL=C sort | xargs)"
    done | xargs)"
    all="+48.8584+002.2945/ 2026-08-15T09:30:00.000000Z 2026-08-15T11:30:00+0200 Apple Home iPhone 17"
    if [[ $found == "Copy.mp4=$all Copy.mp4=$all DaVinci Resolve.mov=$all Website.webm= YouTube.mp4=" ]]; then
        echo "ok   iphone.mov: the same for the names of an iPhone, and for the chapters"
    else
        echo "FAIL iphone.mov: $found"$'\n'"$(< ~/iphone.output)"
    fi
    rm -r ~/iphone.mov ~/chapters "$folder"
}

# What a camera wrote in the image itself is not shared, even if this image is copied. That of a camera
# that also needs it to start from the middle is converted.
hidden() {
    local kind options expected file found frame folder=~/new/hidden
    mkdir "$folder"
    for kind in closed open; do
        options=(-g 25) expected=copied
        [[ $kind == closed ]] || options+=(-x264-params open-gop=1) expected="converted to H.264"
        make ~/$kind.mts -f lavfi -i testsrc2=s=1280x720:r=25:d=4 -f lavfi -i sine=d=4 -c:v libx264 -b:v 2M "${options[@]}" -pix_fmt yuv420p \
            -bsf:v "h264_metadata=sei_user_data=17ee8c60f84d11d98cd60800200c9a66+2026-08-15 N48.8584 E2.2945" -c:a aac
        pixodrome-converter after-editing --yes --for discord --limit discord=2MB --folder "$folder" ~/$kind.mts > ~/hidden.output 2>&1 || true
        file="$folder/$kind - Discord.mp4"
        found="$(grep -o "^Image: H.264,\? $expected" ~/hidden.output || true)"
        # Each image, one more when it is converted, then one from the middle.
        frame="$(count_images "$file") $(ffmpeg -nostdin -v error -ss 2.5 -i "$file" -map 0:v -frames:v 1 -f framecrc - | grep -vc "^#" || true)"
        if [[ -n $found && $frame =~ ^10[01]\ 1$ && $(grep -ac "N48.8584" ~/$kind.mts) != 0 ]] && ! grep -aq "N48.8584" "$file"; then
            echo "ok   $kind.mts: what the camera hid in its image is not shared"
        else
            echo "FAIL $kind.mts: images $frame; $(< ~/hidden.output)"
        fi
    done
    rm -r ~/closed.mts ~/open.mts "$folder"
}

# DaVinci Resolve already reads what was made: there is nothing more to make.
again() {
    mkdir ~/again
    if pixodrome-converter before-editing --folder ~/again ~/new/01/* < /dev/null > ~/again.output 2>&1 &&
        grep -q 'already reads' ~/again.output && [[ -z $(ls ~/again) ]]; then
        echo "ok   a converted video is not converted again"
    else
        echo "FAIL a converted video is converted again: $(< ~/again.output)"
    fi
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
uses
wait
{
    for ((number = 1; number <= count; number++)); do
        cat ~/reports/"$(printf %02d "$number")" || echo "FAIL the conversion $number has no result"
    done
    phone
    title
    filmed
    hidden
    again
    full_disk
    long_video
    killed
    sees "a silent sound" "it is silent" -c:v copy -c:a pcm_s16le -af volume=0
    sees "another image" "its image is not" -c:v dnxhd -profile:v dnxhr_hq -pix_fmt yuv422p -vf hflip -c:a copy
    sees "a video cut short" "it lasts" -c copy -t 1
    { sha256sum -- *; stat -c '%n %s %Y %a' -- *; } | cmp -s - ~/before && echo "ok   the originals did not change" ||
        echo "FAIL the originals changed"
} | tee ~/result
[[ -s ~/result ]] && ! grep -q '^FAIL' ~/result
