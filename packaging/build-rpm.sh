#!/usr/bin/bash
# Builds the local RPM from the files of this directory, committed or not.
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

work="$(mktemp -d)" container="pixodrome-rpm-build-$$"
clean() {
    podman rm --force --ignore --time 0 "$container" > /dev/null
    rm -rf "$work"
}
trap clean EXIT
trap 'exit 130' INT TERM

podman build --quiet --tag "$builder" - > /dev/null <<'END'
FROM registry.fedoraproject.org/fedora:44
RUN dnf install -y --setopt=install_weak_deps=False cargo gcc rpm-build && dnf clean all
END

# What git knows or would add, without the files deleted since the last commit, nor
# the other repositories inside this one (worktrees), which git names with a final "/".
(cd "$here" && git ls-files -z --cached --others --exclude-standard |
    while IFS= read -r -d '' file; do [[ ! -e $file || $file == */ ]] || printf '%s\0' "$file"; done |
    tar --create --gzip --null --files-from - --transform 's,^,pixodrome/,' --file "$work/pixodrome.tar.gz")

podman run --detach --rm --init --name "$container" "$builder" sleep infinity > /dev/null
podman exec "$container" mkdir -p /root/rpmbuild/SOURCES /root/rpmbuild/RPMS
podman cp "$work/pixodrome.tar.gz" "$container:/root/rpmbuild/SOURCES/"
podman cp "$here/packaging/pixodrome.spec" "$container:/root/pixodrome.spec"
# A newer build always replaces an older one, even with the same version.
podman exec "$container" rpmbuild -bb --quiet --define "snapshot 0.$(date -u +%Y%m%d%H%M%S)" /root/pixodrome.spec
podman cp "$container:/root/rpmbuild/RPMS/x86_64/." "$output"
echo "Built in $output:"
podman exec "$container" ls /root/rpmbuild/RPMS/x86_64
