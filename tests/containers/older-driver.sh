#!/usr/bin/bash
# Makes an older version of the NVIDIA driver of Terra, which only keeps the last one: its
# akmod, with the recipe of Terra, then empty packages in place of the others. In
# /root/older-packages. Only in a container of nvidia-update.sh or leftovers.sh, that knows
# the repository terra-nvidia.
#
#   older-driver.sh current|580xx
set -euo pipefail
[[ -e /run/.containerenv && ! -e /root/older-packages ]] || { echo "only once, in a container" >&2; exit 1; }
nvidia=https://download.nvidia.com/XFree86
case "$1" in
    current) suffix="" older=620.73.04
        source="$nvidia/NVIDIA-kernel-module-source/NVIDIA-kernel-module-source-$older.tar.xz" ;;
    580xx) suffix=-580xx older=580.196.07
        source="$nvidia/Linux-x86_64/$older/NVIDIA-Linux-x86_64-$older.run" ;;
esac
fedora="$(rpm -E %fedora)" driver="nvidia-driver$suffix" common="nvidia$suffix-kmod-common"

empty() {
    printf '%s\n' "Name: $1" "Version: $older" "Release: 1.fc$fedora" "Epoch: 3" "Summary: Test" "License: MIT" "${@:2}" \
        '%description' Test '%files' > /root/one.spec
    rpmbuild -bb --quiet --define '_rpmdir /root/older' /root/one.spec
}

mkdir -p /root/new; cd /root/new
dnf download --arch x86_64 "akmod-nvidia$suffix"
(set +o pipefail; rpm2cpio ./*.rpm | cpio -idm --quiet)
rpm -i usr/src/akmods/*.src.rpm; cd /root; rm -r /root/new
specs=(/root/rpmbuild/SPECS/*.spec)
sed -i "s/^Version:.*/Version: $older/; s/^Release:.*/Release: 1.fc$fedora/" "${specs[0]}"
curl --fail --silent --show-error --location --output-dir /root/rpmbuild/SOURCES --remote-name "$source"
rpmbuild -bs --quiet --define "_srcrpmdir /root/older" "${specs[0]}"
rpmbuild -bb --quiet --nodeps --define "_rpmdir /root/older" "${specs[0]}"
empty "$driver" "Requires: $common = 3:$older"
empty "$common" "BuildArch: noarch" "Requires: nvidia$suffix-kmod = 3:$older" "Requires: $driver = 3:$older" \
    "Requires: nvidia-modprobe$suffix"
# Its other packages: without them, DNF would mix both series.
empty "$driver-libs"; empty "$driver-cuda-libs"; empty "nvidia-modprobe$suffix"
if [[ $suffix ]]; then for part in cfg gpucomp ml; do empty "libnvidia-$part-580xx"; done
else empty nvidia-driver-common; empty nvidia-driver-selinux; fi
# Terra does not publish that one, which is empty.
rm /root/older/*/kmod-nvidia*.rpm
mv /root/older /root/older-packages; rm -r /root/rpmbuild
echo "$older" > /root/older-version
