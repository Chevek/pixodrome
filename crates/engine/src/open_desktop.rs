//! Whether the user of a console or of SSH also has GNOME or KDE Plasma open on this computer: the
//! desktop that is asked to restart it. Starts nothing, and sees no other user.

use crate::session_desktop::{announced, recognise};
use crate::states::LIMIT;
use crate::{Desktop, Machine};

/// The program that each desktop keeps on the bus of the user as long as it is open, with the
/// answer to a request to log out. Others have the one of GNOME: Cinnamon and MATE.
const GNOME: &str = "org.gnome.SessionManager";
const KDE: &str = "org.kde.ksmserver";

/// The sessions of this user, as logind describes them, then `XDG_CURRENT_DESKTOP` of each of these
/// two programs that runs, after its name on the bus.
///
/// Both are needed. Only logind knows that a session is closed: ended by force, KDE Plasma leaves
/// its programs behind as long as SSH is connected. And logind does not know which desktop it is:
/// GDM does not tell.
pub const OPEN_DESKTOP_CHECK: &str = r#"
for session in $(loginctl show-user "$UID" --property=Sessions --value); do
    loginctl show-session "$session" --property=Class --property=Type --property=State | xargs
done
for name in org.gnome.SessionManager org.kde.ksmserver; do
    process="$(busctl --user call org.freedesktop.DBus /org/freedesktop/DBus \
        org.freedesktop.DBus GetConnectionUnixProcessID s "$name")" || continue
    echo "$name $(tr '\0' '\n' < "/proc/${process#u }/environ" | sed -n 's/^XDG_CURRENT_DESKTOP=//p')"
done
"#;

/// The desktop that this user has open, seen from a session without any: a console, or SSH. `None`
/// in a desktop, whichever it is.
pub fn desktop_open_elsewhere(machine: &dyn Machine) -> Option<Desktop> {
    if announced(machine).is_some() {
        return None;
    }
    let found = machine.run(OPEN_DESKTOP_CHECK, LIMIT).ok()?.stdout;
    if !found.lines().any(is_open_and_graphical) {
        return None;
    }
    [(GNOME, Desktop::Gnome), (KDE, Desktop::Kde)]
        .into_iter()
        .find(|(name, desktop)| {
            let mut values = found.lines().filter_map(|line| line.strip_prefix(name));
            values.any(|value| recognise(value.trim()) == Some(*desktop))
        })
        .map(|(_, desktop)| desktop)
}

fn is_open_and_graphical(session: &str) -> bool {
    let has = |property| session.split(' ').any(|word| word == property);
    has("Class=user") && (has("Type=wayland") || has("Type=x11")) && !has("State=closing")
}
