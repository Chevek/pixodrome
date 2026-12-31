//! Which desktops are installed, whatever the session. Everyone can read it, and only root can
//! change it: the root helper relies on it.

use crate::{Desktop, Machine};

/// Where each desktop leaves a file for the login screen.
const SESSIONS: &str = "/usr/share/wayland-sessions";

/// Found by one file each, and no other: GNOME Classic comes with that of GNOME, and KDE Plasma
/// on X11 with that of Wayland. None if nothing can be read.
pub(crate) fn installed_desktops(machine: &dyn Machine) -> Vec<Desktop> {
    let files = machine.list_dir(SESSIONS).unwrap_or_default();
    let known = [
        (Desktop::Gnome, "gnome.desktop"),
        (Desktop::Kde, "plasma.desktop"),
    ];
    let is_there = |name| files.iter().any(|file| file == name);
    let installed = known.into_iter().filter(|(_, name)| is_there(*name));
    installed.map(|(desktop, _)| desktop).collect()
}
