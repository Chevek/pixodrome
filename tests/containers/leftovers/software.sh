# shellcheck shell=bash
# The case of leftovers.sh about software that is there in another form than the one of the catalogue.
# To source, not to run.

# The OBS Studio of Fedora, as packages then as a Flatpak, with its real plugins, two of them from RPM
# Fusion: that of Flathub takes its place on request, and only once it is there. OBS Studio is never
# started.
case_obs_studio() {
    local obs=com.obsproject.Studio library=obs-studio-plugin-vkcapture-hook-libs
    local package=obs-studio-package flatpak=obs-studio-fedora-flatpak
    # shellcheck disable=SC2016  # expanded in the container
    local settings='find /root/.config/obs-studio "/root/.var/app/$1" -type f -exec sha256sum {} +'
    local all="flatpak list --system --columns=application,origin | grep '^$obs'"
    start "$AMD"
    podman cp "$here/system/pixodrome-flatpak-from" "$container:/usr/libexec/pixodrome/"
    podman cp "$here/system/pixodrome-camera" "$container:/usr/libexec/pixodrome/"
    prepare "dnf install -y flatpak dbus-daemon procps-ng
        $(rpmfusion free); $(rpmfusion nonfree)
        dnf install -y obs-studio{,-devel} obs-studio-plugin-{browser,distroav,droidcam,pwvideo,vaapi,vkcapture,vlc-video,webkitgtk,x264}
        flatpak remote-add --system --if-not-exists fedora oci+https://registry.fedoraproject.org
        install -D <(echo package) /root/.config/obs-studio/scenes
        install -D <(echo flatpak) /root/.var/app/$obs/config/obs-studio/scenes"
    inside "$settings > /root/settings" "$obs" || fail "no settings"
    expect_plan "leftover $package" left-in-place
    expect_plan "reason $package" "['obs-studio'] only-on-request"
    expect_plan "retained obs-studio" ""
    choices=(--add obs-studio)
    expect_plan "leftover $package" "replaced by obs-studio"
    expect_plan "leftover $flatpak" absent
    make_package needs-obs 1 1 "Requires: obs-studio-libs"
    prepare "dnf install -y /root/rpms/needs-obs-*.rpm"
    obs_studio_stays "another package needs it"
    expect "nothing came from Flathub" "refute eval \"$all\""
    prepare "rpm -e needs-obs"
    # shellcheck disable=SC2016  # expanded in the container
    prepare 'cp /usr/bin/sleep /root/obs; (exec /root/obs 1000 > /dev/null 2>&1) & sleep 0.5; pgrep -x obs'
    obs_studio_stays "it is open"
    grep -qxF "OBS Studio is open, perhaps without a window or by another user: quit it, then apply this again" "$work/log" ||
        fail "the user is not told to quit it"
    prepare "pkill -x obs"
    unreachable_flathub
    obs_studio_stays "Flathub cannot be reached"
    reachable_flathub

    apply obs-studio
    expect_removed obs-studio{,-devel,-libs,-plugin-{browser,distroav,droidcam,pwvideo,vaapi,vkcapture,vlc-video,webkitgtk,x264}}.x86_64
    expect_installed "$library"
    obs_studio_is_there
    expect_plan "leftover $package" absent

    # A session bus: Flatpak needs it for this repository.
    prepare "flatpak uninstall --system --noninteractive $obs
        dbus-run-session flatpak install --system --noninteractive --no-deps fedora $obs $obs.Plugin.{DroidCam,Browser}
        [[ \$($all | grep -c 'fedora$') == 3 ]]"
    expect_plan "leftover $flatpak" "replaced by obs-studio"
    expect_plan "state obs-studio" to-do
    unreachable_flathub
    apply_in_vain obs-studio
    expect "the Flatpak of Fedora stays, with its plugins" "[[ \$($all | grep -c 'fedora$') == 3 ]]"
    reachable_flathub
    # Flatpak cannot read any more where it comes from.
    local deployed=/var/lib/flatpak/app/$obs/current/active/deploy
    prepare "mv $deployed /root/deploy"
    expect_plan "reason $flatpak" "undetermined {'code': 'check-not-run'}"
    apply_in_vain obs-studio
    prepare "mv /root/deploy $deployed"
    expect "nothing was replaced on a guess" "[[ \$($all | grep -c 'fedora$') == 3 ]]"

    apply obs-studio
    obs_studio_is_there
    expect_plan "leftover $flatpak" absent
    expect "both settings are as before" "$settings | cmp - /root/settings" "$obs"

    # Neither has to be replaced to be uninstalled. Both at once.
    prepare "flatpak uninstall --system --noninteractive $obs
        dbus-run-session flatpak install --system --noninteractive --no-deps fedora $obs $obs.Plugin.{DroidCam,Browser}
        dnf install -y obs-studio{,-devel} obs-studio-plugin-{browser,distroav,droidcam,pwvideo,vaapi,vkcapture,vlc-video,webkitgtk,x264}"
    packages > "$work/before"
    uninstall obs-studio
    expect_removed obs-studio{,-devel,-libs,-plugin-{browser,distroav,droidcam,pwvideo,vaapi,vkcapture,vlc-video,webkitgtk,x264}}.x86_64 \
        $library.{x86_64,i686}
    expect "no Flatpak of it is left" "refute eval \"$all\""
    expect "both settings stay" "$settings | cmp - /root/settings" "$obs"
    expect_plan "leftover $package" absent
    expect_plan "leftover $flatpak" absent

    # The one of a user alone counts as installed.
    prepare "flatpak remote-add --user flathub https://dl.flathub.org/repo/flathub.flatpakrepo
        flatpak install --user --noninteractive --no-deps flathub $obs"
    expect_plan "leftover obs-studio-user" left-in-place
    expect_plan "state obs-studio" "done"
    prepare "flatpak uninstall --user --noninteractive $obs"
    expect_plan "leftover obs-studio-user" absent
    expect_plan "state obs-studio" to-do
}

obs_studio_stays() {
    everything > "$work/everything"
    apply_in_vain obs-studio
    everything_stays obs-studio
    ok "the packages of Fedora stay: $1"
}
unreachable_flathub() {
    inside 'flatpak remote-modify --system --url=https://localhost/repo/ flathub' || fail "Flathub stays reachable"
}
reachable_flathub() {
    inside 'flatpak remote-modify --system --url=https://dl.flathub.org/repo/ flathub' || fail "Flathub is not back"
}
obs_studio_is_there() {
    expect "OBS Studio and its eight plugins come from Flathub, and nothing else of it is there" \
        "[[ \$($all | grep -c 'flathub$') == 9 && \$($all | wc -l) == 9 ]]"
    expect_plan "state obs-studio" "done"
}
