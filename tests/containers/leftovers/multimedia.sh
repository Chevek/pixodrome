# shellcheck shell=bash
# The cases of leftovers.sh about codecs and Mesa, with RPM Fusion.
# To source, not to run.

case_mesa_freeworld() {
    local drivers='mesa-{va,vulkan}-drivers-freeworld.{x86_64,i686}' # expanded in the container
    start "$AMD"
    prepare "dnf install -y https://mirrors.rpmfusion.org/free/fedora/rpmfusion-free-release-$version.noarch.rpm
        dnf install -y mesa-dri-drivers.{x86_64,i686}
        dnf install -y --allowerasing $drivers"
    expect_plan "leftover mesa-freeworld" "replaced by amd-codecs"
    expect_plan "state amd-codecs" to-do
    apply amd-codecs
    for package in mesa-{dri,vulkan}-drivers.{x86_64,i686}; do
        expect_installed "$package"
        expect "$package comes from Terra" "[[ \$(rpm -q --qf '%{vendor}' $package) == Terra ]]"
    done
    expect_removed mesa-{va,vulkan}-drivers-freeworld.{x86_64,i686}
    expect_plan "leftover mesa-freeworld" absent
    expect_plan "state amd-codecs" "done"
}

rpmfusion() { echo "dnf install -y https://mirrors.rpmfusion.org/$1/fedora/rpmfusion-$1-release-$version.noarch.rpm"; }
# A package outside the filter, not in the group of the codecs either, in its first
# version: an update exists in both versions of Fedora. Only files, without the
# repository: dnf does not know where it comes from.
OTHER=compat-ffmpeg4
old_other() {
    echo "rpm -q rpmfusion-free-release && known=1 || { known=; $(rpmfusion free); }
        dnf download --resolve --arch=x86_64 --arch=noarch --destdir=/root/other --disablerepo=rpmfusion-free-updates \\
            --setopt=rpmfusion-free.includepkgs= $OTHER
        [[ \$known ]] || dnf remove -y rpmfusion-free-release
        dnf install -y /root/other/*.rpm
        dnf repoquery --installed --qf '%{from_repo}' $OTHER | grep -x @commandline"
}
update_of_other="dnf repoquery --upgrades --refresh $OTHER | grep ."
filter_set="[[ \$(grep -c '^includepkgs=rpmfusion-free-release,ffmpeg,' /etc/dnf/repos.override.d/99-config_manager.repo) == 2 ]]"
no_filter="refute grep '^includepkgs=.*ffmpeg' /etc/dnf/repos.override.d/99-config_manager.repo"

# A new machine, then the same with a package of RPM Fusion added in between.
case_codecs_new() {
    start "$AMD"
    prepare "dnf install -y ffmpeg-free"
    expect_plan "leftover rpmfusion-free-packages" absent
    apply multimedia-codecs
    expect "RPM Fusion free is filtered" "$filter_set"
    expect_plan "leftover rpmfusion-free-packages" absent
    expect_plan "state multimedia-codecs" "done"
    # From nonfree only, known to dnf or not.
    inside "$(rpmfusion nonfree); dnf install -y intel-media-driver" || fail "no package from nonfree"
    expect_plan "leftover rpmfusion-free-packages" absent
    run_again multimedia-codecs
    expect "RPM Fusion free is still filtered" "$filter_set"
    expect_plan "state multimedia-codecs" "done"

    inside "$(old_other)" || fail "$OTHER cannot be installed"
    expect "the filter hides the update of $OTHER" "refute eval '$update_of_other'"
    expect_whole
    expect_plan "state multimedia-codecs" to-do
    # The filter stays if the user refuses what lifts it.
    choices=(--refuse multimedia-codecs)
    expect_plan "reason rpmfusion-free-packages" "multimedia-codecs repository-perhaps-filtered RPM Fusion free"
    choices=()
    apply multimedia-codecs
    expect_updates
}

# A package installed before dnf knows the repository.
case_codecs_rpmfusion() {
    start "$AMD"
    prepare "$(old_other)"
    expect "dnf does not know RPM Fusion" "refute eval 'dnf repo list --all | grep rpmfusion-free'"
    expect_whole
    expect_plan "state multimedia-codecs" to-do
    apply multimedia-codecs
    expect_updates
    run_again multimedia-codecs
    expect_updates
}

# Mesa counts, although it is replaced. The codecs stay done afterwards.
case_codecs_mesa() {
    start "$AMD"
    prepare "$(rpmfusion free)
        dnf install -y mesa-dri-drivers
        dnf install -y --allowerasing mesa-{va,vulkan}-drivers-freeworld"
    expect_whole
    apply multimedia-codecs
    expect "RPM Fusion free is whole" "$no_filter"
    apply amd-codecs
    expect_plan "leftover mesa-freeworld" absent
    expect_plan "state multimedia-codecs" "done"
}

expect_whole() {
    expect_plan "leftover rpmfusion-free-packages" left-in-place
    expect_plan "reason rpmfusion-free-packages" "repository-kept-whole RPM Fusion free"
}

# The updates of the other package can be seen and installed.
expect_updates() {
    expect "RPM Fusion free is whole" "$no_filter"
    expect "the update of $OTHER is visible" "$update_of_other"
    expect "it can be installed" "dnf upgrade --assumeno $OTHER 2>&1 | grep -A3 '^Upgrading' | grep $OTHER"
    expect_whole
    expect_plan "state multimedia-codecs" "done"
}
