//! `pixodrome-cli apply`, when an update is already scheduled for the next restart. It stays,
//! and nothing can be applied before it, except the repair of the NVIDIA driver.

use std::io::{self, Write};

use pixodrome_application::Awaited;
use pixodrome_application::session::Restart;
use pixodrome_application::update::last::waits_for_restart;
use pixodrome_application::update::scheduled::{Scheduled, scheduled};
use pixodrome_engine::Machine;

use crate::apply::Situation;
use crate::requirement::Requirement;
use crate::restart::{self, Notes};
use crate::resume;
use crate::style::Style;
use crate::update::{UNDO, asks};
use crate::update_conditions::warn_if_on_battery;
use crate::{Exit, Session};

/// What the next restart installs.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Waiting {
    OfOther(Scheduled),
    /// Prepared here, or by a tool that took the place of ours meanwhile: the user agreed to
    /// it, and only the restart is missing.
    Ours,
}

impl Waiting {
    fn told(self) -> &'static str {
        match self {
            Self::OfOther(Scheduled::PackageKit) => {
                "an update is already scheduled for the next restart, by Discover or another tool \
                 that uses PackageKit"
            }
            Self::OfOther(Scheduled::FedoraUpgrade) => {
                "the change to another version of Fedora is already scheduled for the next restart"
            }
            Self::OfOther(Scheduled::Updates) => {
                "an update is already scheduled for the next restart, by GNOME Software, another tool \
                 that uses DNF, or Pixodrome before other changes"
            }
            Self::OfOther(Scheduled::Other) => {
                "an update is already scheduled for the next restart, by another tool"
            }
            Self::Ours => "system updates are already prepared and scheduled for the next restart",
        }
    }
}

/// What an application would cancel.
pub fn waiting(machine: &dyn Machine) -> Option<Waiting> {
    match scheduled(machine)? {
        Scheduled::Updates if waits_for_restart(machine) => Some(Waiting::Ours),
        other => Some(Waiting::OfOther(other)),
    }
}

/// The same, without what the preliminary update replaces.
pub fn waiting_that_blocks_an_update(machine: &dyn Machine) -> Option<Waiting> {
    waiting(machine).filter(|waiting| *waiting != Waiting::OfOther(Scheduled::Updates))
}

/// Before the repair of the NVIDIA driver, which the update must not prevent. With `--yes`,
/// returns `false`: that does not accept to lose the update.
pub fn warn_of_loss(
    situation: &Situation,
    waiting: Waiting,
    confirmed: bool,
    output: &mut dyn Write,
) -> io::Result<bool> {
    let what = waiting.told();
    writeln!(
        output,
        "\n{}: {what}. The repair of the NVIDIA driver cancels it: schedule it again once the \
         driver works.",
        situation.styles.paint(Style::Warning, "Warning")
    )?;
    if confirmed {
        writeln!(
            output,
            "Nothing was changed. Run this command without --yes to repair the driver anyway."
        )?;
    }
    Ok(!confirmed)
}

/// Whether nothing else was scheduled while the user was asked, which the application would
/// cancel. `before` is what the user knows of.
pub fn is_unchanged(
    situation: &Situation,
    before: Option<Waiting>,
    unchanged: &str,
    output: &mut dyn Write,
) -> io::Result<bool> {
    let now = waiting(situation.machine);
    let Some(waiting) = now.filter(|_| now != before) else {
        return Ok(true);
    };
    let what = waiting.told();
    writeln!(
        output,
        "\n{}: {what}, since the question was asked. {unchanged} Run this command again.",
        situation.styles.paint(Style::Warning, "Warning")
    )?;
    Ok(false)
}

/// Proposes to restart for this update. Without it, nothing is applied.
pub fn comes_first(
    situation: &Situation,
    waiting: Waiting,
    confirmed: bool,
    session: &mut Session,
    output: &mut dyn Write,
) -> io::Result<Requirement> {
    let styles = situation.styles;
    let what = waiting.told();
    writeln!(
        output,
        "\n{}: {what}. It must be installed first, as a change made before could cancel it. \
         Pixodrome leaves it as it is.",
        styles.paint(Style::Warning, "Warning")
    )?;
    if confirmed {
        writeln!(
            output,
            "Nothing was changed. Restart this computer, then run this command again."
        )?;
        return Ok(Requirement::Ends(Exit::UpdatesFirst));
    }
    // DNF refuses it then, without an error at the start.
    let unless = match waiting {
        Waiting::OfOther(Scheduled::Updates) => ", unless other packages changed since",
        _ => "",
    };
    writeln!(
        output,
        "It is installed while the computer restarts{unless}. This can take several minutes. Save \
         your work before. Then run this command again: Pixodrome looks at what remains."
    )?;
    warn_if_on_battery(situation.machine, styles, output)?;
    // Before the question: this update comes first, even if the user restarts later.
    let ids = situation.ids_to_run();
    resume::keep(situation, Awaited::OfflineUpdate, &ids, output)?;
    let question = "Restart now to install it? [y/N]";
    if !asks(output, styles, question, session.input)? {
        writeln!(
            output,
            "\nNothing was changed. The update stays scheduled for the next restart, and your \
             changes can be applied once it is installed."
        )?;
        return Ok(Requirement::Ends(Exit::NothingApplied));
    }
    let notes = Notes {
        during: "The update is installed before the login screen: do not turn off this computer.",
        waiting: "It stays scheduled: the next restart installs it.",
        undo: match waiting {
            Waiting::Ours => UNDO,
            Waiting::OfOther(_) => "",
        },
    };
    let normal = Restart::Normal;
    restart::restart(situation, session.restarter, normal, &notes, output)?;
    Ok(Requirement::Ends(Exit::NothingApplied))
}
