#!/usr/bin/bash
# Really replaces leftovers, or leaves them in place, in rootless containers of
# Fedora 44 and 45: installs them, runs the commands that the plan gives, then
# looks at the packages. Slow and needs the network, hence apart from the other
# tests.
#
#   tests/containers/leftovers.sh [OPTION]... [44|45]... [CASE]...     default: everything
#
#   --jobs N        containers at the same time, both versions together
#   --compilers N   compilers at the same time in each container
#   --part K/N      only one of N parts of the cases, that take about the same time
#   --list          only shows the versions and the cases that would run
#
# Without --jobs and --compilers, common.sh takes them from the processors, the memory and
# the disk that are free.
#
# A container has neither systemd nor a graphics card: a restarted service is
# only noted, and the card is a fake one, shown through /sys. The modules of the
# NVIDIA driver are really built, for the kernel of the container. The firmware is
# fake too, and so is mokutil: no key is enrolled or deleted.
#
# The commands of the catalogue run under the control of the DNF transactions, as in
# an application: it only accepts the removals that the catalogue declares, and DNF
# must run nothing else than what it accepted. as_pixodrome only imitates the root
# helper, which would refuse these fake machines: apply.sh tries the real one.
#
# The cases are in leftovers/, by subject, with their common tools in leftovers/container.sh. What
# runs them is in leftovers/runs.sh.
#
# Several cases run at the same time, and the longest ones start first. A case that fails
# does not stop the others. Several runs of this script can go on at once.
# What is downloaded is kept for the next cases and the next runs, two weeks at most, in
# PIXODROME_TEST_CACHE (default: ~/.cache/pixodrome-tests): the packages, and the images of
# the signed driver, about 800 MB for each series and version of Fedora. Each case has its
# own copy of the packages, which takes no space on Btrfs or XFS, and dnf still checks each package
# that it takes from there. The directory can be deleted when nothing runs.
#
# On this computer, the shortcuts of shortcuts.sh are in every container. The lists of the
# repositories are read again after three hours, or as soon as a case fails. The base image is made
# again every day. On GitHub, or with PIXODROME_NO_SHORTCUTS=1, every run reads and makes all that.
set -euo pipefail
here="$(cd "$(dirname "$0")/../.." && pwd)"
# shellcheck source=tests/containers/common.sh
. "$here/tests/containers/common.sh"
all_versions=(44 45)
all_cases=(no_answer lact virtual_camera archive_formats mesa_freeworld kernel_headers intel_drivers codecs_new codecs_rpmfusion codecs_mesa
    nvidia_rpmfusion nvidia_rpmfusion_580xx
    signed_rpmfusion signed_terra signed_terra_580xx
    signed_update series_terra series_signed
    cachyos_settings akmods_cachyos cachyos_local_key
    former_personal_key former_personal_key_driver
    eac_options boot_states default_kernel default_kernel_nvidia driver_default driver_default_580xx lts_580xx small_tmp_580xx kept_kernel_580xx no_kernel_580xx kept_kernel_dnf_580xx kept_kernel_updates_580xx kept_kernel_new_driver_580xx refused_kernel signed_default local_signing driver_kernel cachyos_nvidia cachyos_nvidia_580xx flathub obs_studio)

# Read whole now, as this file is: they may change during the run.
# shellcheck source=tests/containers/leftovers/container.sh
. "$here/tests/containers/leftovers/container.sh"
# shellcheck source=tests/containers/leftovers/runs.sh
. "$here/tests/containers/leftovers/runs.sh"
# shellcheck source=tests/containers/leftovers/general.sh
. "$here/tests/containers/leftovers/general.sh"
# shellcheck source=tests/containers/leftovers/multimedia.sh
. "$here/tests/containers/leftovers/multimedia.sh"
# shellcheck source=tests/containers/leftovers/nvidia.sh
. "$here/tests/containers/leftovers/nvidia.sh"
# shellcheck source=tests/containers/leftovers/secure-boot.sh
. "$here/tests/containers/leftovers/secure-boot.sh"
# shellcheck source=tests/containers/leftovers/kernels.sh
. "$here/tests/containers/leftovers/kernels.sh"
# shellcheck source=tests/containers/leftovers/kept-kernel.sh
. "$here/tests/containers/leftovers/kept-kernel.sh"
# shellcheck source=tests/containers/leftovers/software.sh
. "$here/tests/containers/leftovers/software.sh"

# About how many minutes the long cases take, with 12 compilers for each, only to share the
# work: a case that is not here counts as 1. Those that weigh more on GitHub, with 4 slower ones,
# count for that: series_signed took 65 minutes there.
declare -A minutes=([nvidia_rpmfusion]=2 [nvidia_rpmfusion_580xx]=3 [signed_rpmfusion]=3 [signed_terra]=4
    [signed_terra_580xx]=4 [signed_update]=3 [series_terra]=8 [series_signed]=14 [boot_states]=2
    [default_kernel]=1 [default_kernel_nvidia]=10 [driver_default]=6 [driver_default_580xx]=5 [lts_580xx]=6 [small_tmp_580xx]=8 [kept_kernel_580xx]=6 [no_kernel_580xx]=8 [kept_kernel_dnf_580xx]=9 [kept_kernel_updates_580xx]=11 [kept_kernel_new_driver_580xx]=14 [refused_kernel]=3 [local_signing]=5 [cachyos_local_key]=3 [former_personal_key]=3 [former_personal_key_driver]=8 [driver_kernel]=3 [virtual_camera]=2 [cachyos_nvidia]=5 [cachyos_nvidia_580xx]=5)

# What a case does first and does not try, on this computer: find_beginning in container.sh. The parts
# are the ones of first_commands, or a kernel: first or last, then its packages. Nothing of Pixodrome
# is active yet, so these packages come as on any Fedora. Only the tools for a case that checks a plan
# before its first kernel, or how this kernel comes, or that has a tmpfs for /boot.
whole=core,modules,devel-matched
declare -A beginnings=([boot_states]=tools [default_kernel]=tools [refused_kernel]=tools [signed_default]=tools
    [local_signing]=tools [akmods_cachyos]=tools [eac_options]=tools [kept_kernel_dnf_580xx]="tools menu"
    [kept_kernel_updates_580xx]="tools menu" [kept_kernel_new_driver_580xx]="tools menu"
    [virtual_camera]="tools menu first:core,modules" [driver_kernel]="tools menu first:core" [cachyos_local_key]="tools menu last:core"
    [default_kernel_nvidia]="tools menu first:$whole" [driver_default]="tools menu first:$whole"
    [driver_default_580xx]="tools menu first:$whole" [lts_580xx]="tools menu last:$whole"
    [small_tmp_580xx]="tools menu last:$whole" [kept_kernel_580xx]="tools menu last:$whole"
    [no_kernel_580xx]="tools menu last:$whole" [cachyos_nvidia]="tools menu last:$whole"
    [cachyos_nvidia_580xx]="tools menu last:$whole" [former_personal_key_driver]="tools menu last:$whole"
    [former_personal_key]="tools menu last:core,devel-matched"
    [nvidia_rpmfusion]=running [nvidia_rpmfusion_580xx]=running [signed_rpmfusion]=running [cachyos_settings]=running
    [signed_update]="running tools" [signed_terra]=running-release [signed_terra_580xx]=running-release
    [series_terra]=running-release [series_signed]=running-release)

read_options "$@"
main; eval exit
