#!/usr/bin/bash
# Builds the local RPMs, Pixodrome and its converter, from the files of this directory, committed or
# not.
#
#   packaging/build-rpm.sh [OUTPUT_DIRECTORY]     default: target/rpm
#
# The build runs in a rootless container of Fedora 44, the oldest supported
# version: the program then also runs on Fedora 45, whose glibc is newer. Nothing
# is installed on this machine. The image with the tools is kept for the next
# builds; to delete it: podman rmi localhost/pixodrome-rpm-builder:44
set -euo pipefail
here="$(cd "$(dirname "$0")/.." && pwd)"
mkdir -p "${1:-$here/target/rpm}"
output="$(cd "${1:-$here/target/rpm}" && pwd)"
builder=localhost/pixodrome-rpm-builder:44

# For the trials: PIXODROME_RPM_CACHE is a directory where each package is kept, and taken again for
# the same files, the same rights and the same tools. With other files, sccache still knows what it
# compiled from the same sources: 10 s in place of 38 s when no Rust file changed (30/12/2026).
work="$(mktemp -d)" container="pixodrome-rpm-build-$$" compiled=()
clean() {
    podman rm --force --ignore --time 0 "$container" > /dev/null
    rm -rf "$work"
}
trap clean EXIT
trap 'exit 130' INT TERM

podman build --quiet --tag "$builder" - > /dev/null <<'END'
FROM registry.fedoraproject.org/fedora:44
RUN dnf install -y --setopt=install_weak_deps=False cargo gcc rpm-build sccache && dnf clean all
END

# What git knows or would add, without the files deleted since the last commit, nor
# the other repositories inside this one (worktrees), which git names with a final "/".
(cd "$here" && git ls-files -z --cached --others --exclude-standard |
    while IFS= read -r -d '' file; do [[ ! -e $file || $file == */ ]] || printf '%s\0' "$file"; done) > "$work/files"
pack() { tar --create --directory "$here" --null --files-from "$work/files" --transform 's,^,pixodrome/,' "$@"; }
if [[ -n ${PIXODROME_RPM_CACHE:-} ]]; then
    kept="$PIXODROME_RPM_CACHE/$({ podman image inspect --format '{{.Id}}' "$builder"
        pack --mtime=@0 --owner=0 --group=0 --numeric-owner; } | sha256sum | cut -d ' ' -f 1)"
    mkdir -p "$PIXODROME_RPM_CACHE/compiled"
    compiled=(--volume "$PIXODROME_RPM_CACHE/compiled:/compiled:z" --env RUSTC_WRAPPER=sccache
        --env SCCACHE_DIR=/compiled --env SCCACHE_CACHE_SIZE=1G)
    # The scripts that run side by side wait for the one that builds it.
    exec 8> "$kept.lock"
    flock 8
    if [[ -d $kept ]]; then
        cp -p "$kept"/*.rpm "$output"
        echo "Already built from the same files, in $output: $(ls "$kept")"
        exit
    fi
fi
pack --gzip --file "$work/pixodrome.tar.gz"

podman run --detach --rm --init --name "$container" "${compiled[@]}" "$builder" sleep infinity > /dev/null 8>&-
podman exec "$container" mkdir -p /root/rpmbuild/SOURCES /root/rpmbuild/RPMS
podman cp "$work/pixodrome.tar.gz" "$container:/root/rpmbuild/SOURCES/"
podman cp "$here/packaging/pixodrome.spec" "$container:/root/pixodrome.spec"
# A newer build always replaces an older one, even with the same version.
podman exec "$container" rpmbuild -bb --quiet --define "snapshot 0.$(date -u +%Y%m%d%H%M%S)" /root/pixodrome.spec
podman cp "$container:/root/rpmbuild/RPMS/x86_64/." "$output"
echo "Built in $output:"
podman exec "$container" ls /root/rpmbuild/RPMS/x86_64
if [[ -n ${kept:-} ]]; then
    rm -rf "$kept.new"
    podman cp "$container:/root/rpmbuild/RPMS/x86_64/." "$kept.new"
    mv "$kept.new" "$kept"
fi
