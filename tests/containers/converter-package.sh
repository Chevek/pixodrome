#!/usr/bin/bash
# Builds the local RPMs, then installs the package of the converter without Pixodrome, converts a
# video without root, and removes it, in rootless containers of Fedora 44 and 45. Also which ffmpeg
# DNF brings with it. Needs the network.
#
#   tests/containers/converter-package.sh [44|45]...     default: both
# shellcheck disable=SC2016  # expanded in the container
set -euo pipefail
here="$(cd "$(dirname "$0")/../.." && pwd)"
# shellcheck source=tests/containers/common.sh
. "$here/tests/containers/common.sh"
versions=("$@")
[[ $# -gt 0 ]] || versions=(44 45)

find_shortcuts
work="$(mktemp -d)" container="pixodrome-converter-package-$$"
clean() {
    podman rm --force --ignore --time 0 "$container" > /dev/null
    rm -rf "$work"
}
trap clean EXIT
trap 'exit 130' INT TERM

ok() { echo "ok   Fedora $version: $1"; }
fail() {
    echo "FAIL Fedora $version: $1" >&2
    tail -n 30 "$work/log" >&2
    exit 1
}
inside() { podman exec "$container" bash -euo pipefail -c "$1" >> "$work/log" 2>&1; }
expect() { if inside "$2"; then ok "$1"; else fail "not true: $1"; fi; }

try_version() {
    version="$1"
    : > "$work/log"
    wait_for_memory "Fedora $version" || fail "the memory is short"
    podman run --detach --rm --init --name "$container" "registry.fedoraproject.org/fedora:$version" \
        sleep infinity >> "$work/log" 2>&1 || fail "the container cannot start"
    serve_packages "$work/rpm" || fail "the packages cannot be served"
    # The packages of ffmpeg are downloaded once.
    inside 'echo keepcache=1 >> /etc/dnf/dnf.conf
        dnf install -y util-linux  # runuser
        useradd alice; mkdir /home/alice/videos; chown alice: /home/alice/videos' || fail "no user"

    expect "both packages come from the same build, and neither asks for the other" '
        cd /srv/packages
        [[ $(rpm -qp --qf "%{version}-%{release}" pixodrome-[0-9]*.rpm) == "$(rpm -qp --qf "%{version}-%{release}" pixodrome-converter-*.rpm)" ]]
        asks() { rpm -qp --requires --recommends --suggests --supplements --enhances --conflicts --obsoletes "$@"; }
        asks pixodrome-[0-9]*.rpm > /root/asked; asks pixodrome-converter-*.rpm > /root/asked-by-converter
        grep GLIBC /root/asked; grep GLIBC /root/asked-by-converter
        if grep converter /root/asked || grep pixodrome /root/asked-by-converter; then exit 1; fi
        both="$(comm -12 <(rpm -qpl pixodrome-[0-9]*.rpm | sort) <(rpm -qpl pixodrome-converter-*.rpm | sort))"
        [[ -z $both ]] || { echo "in both: $both"; exit 1; }'

    # Without the repository of RPM Fusion: the package must not bring the ffmpeg of Fedora, which
    # would be in the way of the other one.
    expect "the package installs alone, without RPM Fusion" 'rpm -qa | sort > /root/before
        dnf install -y pixodrome-converter
        rpm -qa | sort | comm -13 /root/before - | tee /dev/stderr > /root/added
        [[ $(wc -l < /root/added) == 1 && $(< /root/added) == pixodrome-converter-* ]]'

    expect "only root can modify its files, and the licences are included" 'rpm -ql pixodrome-converter > /root/files
        grep -qx /usr/bin/pixodrome-converter /root/files
        while read -r path; do
            read -r owner mode < <(stat -c "%u:%g %a" "$path")
            echo "$owner $mode $path"
            [[ $owner == 0:0 ]] || exit 1
            (( (8#$mode & 8#022) == 0 )) || exit 1
        done < /root/files
        rpm -V pixodrome-converter
        cd /usr/share/licenses/pixodrome-converter
        grep -q "GNU AFFERO GENERAL PUBLIC LICENSE" LICENSE
        ls dependencies/serde_json-*/LICENSE-MIT dependencies/rustix-*/LICENSE-MIT
        if ls -d dependencies/winnow-*; then echo "a crate of Pixodrome only"; exit 1; fi'

    # What the command says is then run as it is written, without "sudo", which root does not need.
    expect "without ffmpeg, the command says what to install" '
        cd /home/alice/videos; touch video.mp4
        code=0; runuser -u alice -- pixodrome-converter before-editing video.mp4 2> /root/said || code=$?
        cat /root/said
        [[ $code == 1 && $(ls) == video.mp4 ]]
        grep -q "is not installed" /root/said
        sed -n "s/^ *sudo dnf install /dnf install -y /p" /root/said > /root/advice
        [[ $(wc -l < /root/advice) == 2 ]]; rm video.mp4'
    expect "what it says installs the ffmpeg of RPM Fusion" 'bash -euxo pipefail /root/advice
        rpm -q ffmpeg; command -v ffprobe'

    inside 'cd /home/alice/videos
        make() { runuser -u alice -- ffmpeg -v error -f lavfi -i testsrc2=s=1280x720:r=30:d=2 -f lavfi -i sine=d=2 \
            -pix_fmt yuv420p -c:v "$1" -c:a aac "$2"; }
        make libx264 phone.mp4; make libx265 camera.mp4
        sha256sum phone.mp4 camera.mp4 > /root/originals' || fail "no video to convert"
    expect "it converts a video without root" 'cd /home/alice/videos
        echo y | runuser -u alice -- pixodrome-converter before-editing phone.mp4
        [[ $(ls | wc -l) == 3 ]]
        ls *.mov
        [[ $(stat -c %U *.mov) == alice ]]
        ffprobe -v error -show_entries stream=codec_name -of csv=p=0 *.mov | sort | xargs | tee /dev/stderr | grep -qx "dnxhd pcm_s16le"
        ffmpeg -v error -xerror -i *.mov -f null -
        sha256sum *.mov >> /root/originals'

    # The list of files alone would miss a directory that the package does not own.
    gone='while read -r path; do [[ ! -e $path ]] || { echo "left: $path"; exit 1; }; done < /root/files
        left="$(find / -xdev -name "*pixodrome*" -not -path "/root/*" -not -path "/srv/*" -not -path "/var/cache/*" -not -path "/proc/*" -not -path "/sys/*")"
        [[ -z $left ]] || { echo "left: $left"; exit 1; }
        cd /home/alice/videos; sha256sum -c /root/originals; [[ $(ls | wc -l) == 3 ]]'
    expect "its removal leaves nothing, touches no video and keeps the ffmpeg of the user" "dnf remove -y pixodrome-converter
        $gone; rpm -q ffmpeg"

    # Which ffmpeg comes with the package, by what is already there.
    expect "the ffmpeg of RPM Fusion stays when it is there" 'rpm -qa | sort > /root/before
        dnf install -y pixodrome-converter
        [[ $(rpm -qa | sort | comm -3 /root/before - | xargs) == pixodrome-converter-* ]]'
    expect "with the repository of RPM Fusion, its ffmpeg comes" 'dnf remove -y pixodrome-converter ffmpeg
        if rpm -q ffmpeg; then exit 1; fi
        dnf install -y pixodrome-converter
        rpm -q ffmpeg
        if rpm -q ffmpeg-free; then exit 1; fi'
    expect "the ffmpeg of Fedora is not replaced when it is there" 'dnf swap -y --allowerasing ffmpeg ffmpeg-free
        dnf remove -y pixodrome-converter; dnf install -y ffmpeg-free
        rpm -qa | sort > /root/before
        dnf install -y pixodrome-converter
        [[ $(rpm -qa | sort | comm -3 /root/before - | xargs) == pixodrome-converter-* ]]'
    expect "with that one, the command says what it cannot read, and what to install" 'cd /home/alice/videos
        code=0; runuser -u alice -- pixodrome-converter before-editing camera.mp4 2> /root/said || code=$?
        cat /root/said
        [[ $code == 1 ]]
        grep -q "cannot read H.265" /root/said; grep -q "dnf install ffmpeg --allowerasing" /root/said'
    podman rm --force --time 0 "$container" > /dev/null
}

# The same packages for both: they must not depend on the version they were built on.
"$here/packaging/build-rpm.sh" "$work/rpm"
try_versions "${versions[@]}"
echo "ok   everything, $(date +%F)"
