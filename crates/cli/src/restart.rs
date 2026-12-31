//! The sentences of a restart: every command that restarts the computer goes through here,
//! and the flow saves the choices and asks the desktop, or systemd.

use std::io::{self, Write};

use pixodrome_application::flow::{During, RestartReason, RestartRequest, restarting_desktop};
use pixodrome_application::session::{NotRestarted, Restarter};
use pixodrome_engine::{Desktop, Machine};

use crate::Terminal;
use crate::apply::Situation;
use crate::remote::FORGET_FIRMWARE;
use crate::resume::write_outcome;
use crate::style::Style;
use crate::text::desktop;
use crate::update::UNDO;
use crate::wrap::Wrapped;

/// What the user must also know, in whole sentences. All can be empty.
#[derive(Default)]
struct Notes {
    /// What this restart does.
    during: &'static str,
    /// What waits for the next restart, if this one does not take place.
    waiting: &'static str,
    /// How to do without that next restart.
    undo: &'static str,
}

impl Notes {
    fn new(request: &RestartRequest) -> Self {
        let During::InstallsUpdates { can_be_cancelled } = request.during else {
            return Self::default();
        };
        let (during, waiting) = match request.reason {
            Some(RestartReason::PreparedUpdates) => (
                "The updates are installed before the login screen: do not turn off this computer.",
                "The updates stay ready: the next restart installs them.",
            ),
            _ => (
                "The update is installed before the login screen: do not turn off this computer.",
                "It stays scheduled: the next restart installs it.",
            ),
        };
        Self {
            during,
            waiting,
            undo: if can_be_cancelled { UNDO } else { "" },
        }
    }
}

/// To write after "Save your work before", ahead of every question about a restart: what becomes
/// of the applications, unless the desktop lets the user save them, and where else to look.
pub fn closing(machine: &dyn Machine) -> String {
    match restarting_desktop(machine) {
        Some(asked) if asked.is_elsewhere => {
            format!(
                ", also in {}, open on this computer",
                desktop(asked.desktop)
            )
        }
        Some(_) => String::new(),
        None => {
            ": all your applications will be closed at once, without asking you anything".into()
        }
    }
}

/// Saves the choices and says so, before a restart that the user agreed to or is about to be
/// asked for. `remaining` is what is still to do: see [`RestartRequest::new`].
pub fn prepare(
    situation: &Situation,
    reason: RestartReason,
    remaining: Vec<String>,
    output: &mut dyn Write,
) -> io::Result<RestartRequest> {
    let (machine, choices) = (situation.machine, situation.choices);
    let request = RestartRequest::new(machine, reason, choices, remaining);
    write_outcome(&request.choices, situation.styles, output)?;
    Ok(request)
}

/// Asks the desktop or systemd to restart, and says so if it does not.
pub fn restart(
    situation: &Situation,
    restarter: &dyn Restarter,
    request: &RestartRequest,
    output: &mut dyn Write,
) -> io::Result<()> {
    let notes = Notes::new(request);
    // The desktop may close this terminal: the user must know before what it asks.
    let asked = request.desktop.map(|asked| asked.desktop);
    let is_elsewhere = request.desktop.is_some_and(|asked| asked.is_elsewhere);
    let where_it_asks = match asked {
        Some(asked) if is_elsewhere => format!(
            "The request goes to {}, which you have open: what it asks shows on the screen of this \
             computer, not here.",
            desktop(asked)
        ),
        _ => String::new(),
    };
    let what_comes = match asked {
        None => "All your applications are closed.",
        Some(Desktop::Gnome) => {
            "GNOME may name the applications that have unsaved work, and ask you to confirm. \
             Without an answer, it restarts after a minute."
        }
        Some(Desktop::Kde) => {
            "KDE Plasma may close your applications first, and they may ask you to save your work. \
             Without an answer, it restarts after two minutes: only its notification can cancel \
             that."
        }
    };
    let own_terminal = match asked {
        Some(Desktop::Kde) if !is_elsewhere => {
            "If the terminal warns that pixodrome-cli is still running, close it anyway."
        }
        _ => "",
    };
    let told = [
        "Restarting.",
        notes.during,
        &where_it_asks,
        what_comes,
        own_terminal,
    ];
    let told = sentences(&told);
    writeln!(output, "\n{told}")?;
    output.flush()?;
    match request.send(restarter) {
        Ok(()) => Ok(()),
        Err(NotRestarted::Cancelled) => {
            let place = asked.map_or("this session", desktop);
            let cancelled = format!(
                "Not restarted: it was cancelled in {place}, or an application prevented it."
            );
            let later = "Do it when you are ready.";
            let told = sentences(&[&cancelled, notes.waiting, later, notes.undo]);
            writeln!(output, "\n{told}")
        }
        Err(NotRestarted::OutOfReach) => {
            let failed = "The computer did not restart";
            let failed = situation.styles.paint(Style::Failed, failed);
            let failed = format!(
                "{failed}: its next start would open the firmware settings, as someone asked for \
                 earlier, and you could no longer reach it from this remote session."
            );
            let how = format!("To cancel that: {FORGET_FIRMWARE}. Then run this command again.");
            let told = sentences(&[&failed, notes.waiting, &how, notes.undo]);
            writeln!(output, "{told}")
        }
        Err(NotRestarted::Failed(reason)) => {
            let styles = situation.styles;
            let failed = styles.paint(Style::Failed, "The computer did not restart");
            let failed = format!("{failed} ({reason}).");
            let how = match request.desktop {
                Some(_) => {
                    "Close your applications, then restart it from the menu of your desktop, or \
                     with systemctl reboot."
                }
                None => "Close your applications, then restart it with systemctl reboot.",
            };
            let told = sentences(&[&failed, notes.waiting, how, notes.undo]);
            writeln!(output, "{told}")
        }
    }
}

fn sentences(all: &[&str]) -> String {
    let told: Vec<_> = all.iter().copied().filter(|one| !one.is_empty()).collect();
    told.join(" ")
}

/// Says, after Ctrl+C, what remains of the restart into the settings of the firmware that
/// the desktop or systemd was asked for. `is_undone`: the next restart no longer opens them.
pub fn interrupted(
    errors: &mut dyn Write,
    terminal: Option<Terminal>,
    machine: &dyn Machine,
    is_undone: bool,
) -> io::Result<()> {
    let settings = if is_undone {
        "Interrupted: the next restart does not open the firmware settings."
    } else {
        "Interrupted, but the next restart may still open the firmware settings."
    };
    let restart = match restarting_desktop(machine) {
        Some(_) => {
            "Your desktop may still restart this computer: to prevent that, cancel it there."
        }
        None => "The request may still restart this computer now.",
    };
    let told = sentences(&[settings, restart]);
    let columns = terminal.map_or(usize::MAX, |terminal| terminal.columns);
    writeln!(Wrapped::new(errors, columns), "\n{told}")
}
