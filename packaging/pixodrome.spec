# Local packages, built by packaging/build-rpm.sh: pixodrome, and pixodrome-converter, which
# works without it. The build downloads the crates of
# Cargo.lock, which cargo checks against their checksums.
#
# To add a file: one line in %%install, and one in %%files if it is outside the
# directories already listed there. rpmbuild refuses a file that %%files forgets.
#
# To add a package, such as an interface of Pixodrome or of the converter: its %%package and its
# %%description after those of the converter, its program and its "licences" in %%build, its
# %%files at the end. An interface requires what it opens, never the other way round.

# The binary is stripped, and no separate debugging package is made.
%global debug_package %{nil}
# There is no changelog to take a date from.
%global source_date_epoch_from_changelog 0

Name:           pixodrome
Version:        0.1.0
Release:        %{?snapshot}%{!?snapshot:1}
Summary:        Prepares Fedora for gaming, multimedia and content creation

# Pixodrome itself, then the crates linked into the programs. The converter has the same ones.
License:        AGPL-3.0-or-later AND MIT AND (MIT OR Apache-2.0) AND (Unlicense OR MIT) AND (Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT)
URL:            https://github.com/Chevek/pixodrome
Source0:        pixodrome.tar.gz

ExclusiveArch:  x86_64
BuildRequires:  cargo
BuildRequires:  gcc
# Controls the DNF transactions (docs/adr/0007).
Requires:       libdnf5-plugin-actions
# Starts the root helper, with the action of the policy file.
Requires:       /usr/bin/pkexec
# Tells whether the user is connected from another computer, or has a desktop open on this one.
Requires:       /usr/bin/loginctl
# The helper runs the checks with the rights of the user.
Requires:       /usr/bin/setpriv
# Takes the helper out of the session of the user, and finds the desktop that restarts the computer.
Requires:       /usr/bin/busctl
# Blocks sleep and shutdown during an application.
Requires:       /usr/bin/systemd-inhibit
# The helper leaves the signals and the priority of the session with them.
Requires:       /usr/bin/env
Requires:       /usr/bin/chrt
Requires:       /usr/bin/ionice
# Asks the desktop to restart.
Requires:       /usr/bin/gdbus
# Reads the versions of the driver signed by Universal Blue, before its installation.
Requires:       /usr/bin/skopeo
# Waits for the drivers that are being built, and tells whether software is open. "ps" comes with it.
Requires:       /usr/bin/pgrep
# Reads what an AppImage says of itself, without running it.
Requires:       /usr/bin/unsquashfs
# Opens the file of DaVinci Resolve.
Requires:       /usr/bin/unzip
# Lists the links that a menu entry opens, in the home directory. GNOME needs it.
Requires:       /usr/bin/update-desktop-database
# Opens the page of a file that only the user can download, then finds it in their downloads folder.
# Without them, the address is shown, and the folder is ~/Downloads.
Recommends:     xdg-utils
Recommends:     xdg-user-dirs

%description
Pixodrome analyses the computer, then shows the modifications that prepare Fedora
for gaming, multimedia and content creation, with their exact commands, and
applies them.

%package -n pixodrome-converter
Summary:        Converts videos for DaVinci Resolve
# It needs ffmpeg and ffprobe. By this name, they are those of RPM Fusion only, and DNF brings them
# if that repository is there. Otherwise the package installs without them, and the command says what
# to install. "Requires", or the path /usr/bin/ffmpeg, would bring the ones of Fedora: they cannot
# read H.265, and are in the way of the others (tried on Fedora 44 and 45, 01/01/2027).
Recommends:     ffmpeg
# setpriv, with which ffmpeg runs apart from the terminal. Every Fedora that is not a container has it.
Recommends:     util-linux

%description -n pixodrome-converter
Pixodrome Converter makes, from a video, a file that the free version of DaVinci
Resolve reads on Linux. It never changes the original video, and works without
Pixodrome. It needs the ffmpeg of RPM Fusion.

%prep
%autosetup -n pixodrome
grep -qx 'version = "%{version}"' Cargo.toml

%build
export CARGO_HOME="$PWD/.cargo-home"
cargo build --locked --release --package pixodrome-cli --package pixodrome-application --package pixodrome-converter

# The licences of the crates ask for their text to come with the program.
#   licences PACKAGE CRATE...     those that these crates of ours use, in licences/PACKAGE/dependencies
licences() {
    local into="licences/$1/dependencies" ours=()
    shift
    for crate; do ours+=(--package "$crate"); done
    cargo tree --locked "${ours[@]}" --edges normal --prefix none --format '{p}' |
        grep -v -e '^pixodrome-' -e '^$' | cut -d ' ' -f 1,2 | sort -u |
        while read -r name version; do
            crate="$name-${version#v}"
            mkdir -p "$into/$crate"
            find .cargo-home/registry/src/*/"$crate" -maxdepth 1 -type f \
                \( -iname 'licen[cs]e*' -o -iname 'copying*' -o -iname 'unlicense*' -o -iname 'notice*' \) \
                -exec install -p -m 644 -t "$into/$crate" {} +
            # Fails if there is none.
            rmdir "$into/$crate" 2> /dev/null && { echo "no licence text in $crate" >&2; exit 1; }
            :
        done
}
licences pixodrome pixodrome-cli pixodrome-application
licences pixodrome-converter pixodrome-converter

%install
install -D -p -m 755 -t %{buildroot}%{_bindir} target/release/{pixodrome-cli,pixodrome-converter}
install -D -p -m 644 -t %{buildroot}%{_datadir}/pixodrome modifications.toml
install -D -p -m 644 -t %{buildroot}%{_datadir}/pixodrome/keys system/keys/*
# Every script of system/, without its directories.
find system -maxdepth 1 -type f -exec install -D -p -m 755 -t %{buildroot}%{_libexecdir}/pixodrome {} +
install -D -p -m 755 -t %{buildroot}%{_libexecdir}/pixodrome target/release/{pixodrome-helper,pixodrome-transaction-check}
install -D -p -m 644 -t %{buildroot}%{_datadir}/polkit-1/actions packaging/io.github.chevek.pixodrome.policy
install -D -p -m 644 -t %{buildroot}%{_sysconfdir}/dnf/libdnf5-plugins/actions.d packaging/pixodrome.actions
install -D -p -m 644 -t %{buildroot}%{_sysconfdir}/profile.d packaging/pixodrome.sh
install -d -m 700 %{buildroot}%{_localstatedir}/log/pixodrome

# The logs of the applications go with the package, not when it is updated, and so does
# what tells the result of the last system update. The
# copies in the home directories stay: they belong to the users.
%preun
if [ "$1" -eq 0 ]; then
    rm -f %{_localstatedir}/log/pixodrome/*.log %{_localstatedir}/lib/pixodrome/update.json
fi

%files
%license LICENSE CREDITS licences/pixodrome/dependencies
%{_bindir}/pixodrome-cli
%{_datadir}/pixodrome/
%{_libexecdir}/pixodrome/
%{_datadir}/polkit-1/actions/io.github.chevek.pixodrome.policy
# Not a configuration file: an older or modified one could switch the control off.
%{_sysconfdir}/dnf/libdnf5-plugins/actions.d/pixodrome.actions
# Recalls the choices saved before a restart. Not a configuration file either: the user
# makes it silent with pixodrome-cli apply --forget.
%{_sysconfdir}/profile.d/pixodrome.sh
%dir %attr(0700, root, root) %{_localstatedir}/log/pixodrome

%files -n pixodrome-converter
%license LICENSE licences/pixodrome-converter/dependencies
%{_bindir}/pixodrome-converter
