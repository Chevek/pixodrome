//! Which desktop the plan is for: that of the session, otherwise the only one that is installed,
//! and what the user has to know without one.

use crate::installed_desktops::installed_desktops;
use crate::{Desktop, Machine, Warning};

/// What the session and the installed desktops make of the plan.
pub(crate) struct PlanDesktop {
    pub(crate) desktop: Option<Desktop>,
    /// Only without a desktop.
    pub(crate) warning: Option<Warning>,
}

impl PlanDesktop {
    pub(crate) fn find(machine: &dyn Machine) -> Self {
        let announced = announced(machine);
        let of_session = announced.as_deref().and_then(recognise);
        if of_session.is_some() {
            return Self {
                desktop: of_session,
                warning: None,
            };
        }
        let installed = installed_desktops(machine);
        let warning = match (announced, &installed[..]) {
            // An installed desktop is only named: this user has chosen another one.
            (Some(found), _) => Warning::UntestedDesktop { found, installed },
            (None, [only]) => {
                return Self {
                    desktop: Some(*only),
                    warning: None,
                };
            }
            (None, _) => Warning::NoDesktop { installed },
        };
        Self {
            desktop: None,
            warning: Some(warning),
        }
    }
}

/// The desktop where this program runs, if Pixodrome knows it. `None` in another one, in a
/// console and by SSH, whatever is installed.
pub fn session_desktop(machine: &dyn Machine) -> Option<Desktop> {
    announced(machine).as_deref().and_then(recognise)
}

pub(crate) fn announced(machine: &dyn Machine) -> Option<String> {
    let announced = machine.env_var("XDG_CURRENT_DESKTOP");
    announced.filter(|value| !value.is_empty())
}

/// Every name must be known: Budgie announces `Budgie:GNOME`.
pub(crate) fn recognise(announced: &str) -> Option<Desktop> {
    let all_in = |known: &[&str]| announced.split(':').all(|name| known.contains(&name));
    if all_in(&["GNOME", "GNOME-Classic"]) {
        Some(Desktop::Gnome)
    } else if all_in(&["KDE"]) {
        Some(Desktop::Kde)
    } else {
        None
    }
}
