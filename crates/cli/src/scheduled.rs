//! `pixodrome-cli apply`, when another tool already scheduled an update for the next
//! restart. It stays, and nothing can be applied before it.

use std::io::{self, Write};

use pixodrome_application::Awaited;
use pixodrome_application::session::Restart;
use pixodrome_application::update::scheduled::Scheduled;

use crate::apply::Situation;
use crate::requirement::Requirement;
use crate::restart::{self, Notes};
use crate::resume;
use crate::style::Style;
use crate::update::asks;
use crate::update_conditions::warn_if_on_battery;
use crate::{Exit, Session};

/// Proposes to restart for this update. Without it, nothing is applied.
pub fn comes_first(
    situation: &Situation,
    scheduled: Scheduled,
    confirmed: bool,
    session: &mut Session,
    output: &mut dyn Write,
) -> io::Result<Requirement> {
    let styles = situation.styles;
    let what = match scheduled {
        Scheduled::PackageKit => {
            "an update is already scheduled for the next restart, by Discover or another tool that \
             uses PackageKit"
        }
        Scheduled::FedoraUpgrade => {
            "the change to another version of Fedora is already scheduled for the next restart"
        }
        Scheduled::Other => "an update is already scheduled for the next restart, by another tool",
    };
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
    writeln!(
        output,
        "It is installed while the computer restarts, which can take several minutes. Save your \
         work before. Then run this command again: Pixodrome looks at what remains."
    )?;
    warn_if_on_battery(situation.machine, styles, output)?;
    let question = "Restart now to install it? [y/N]";
    if !asks(output, styles, question, session.input)? {
        writeln!(
            output,
            "\nNothing was changed. The update stays scheduled for the next restart, and your \
             changes can be applied once it is installed."
        )?;
        return Ok(Requirement::Ends(Exit::NothingApplied));
    }
    let ids: Vec<_> = situation.plan.ids_to_run();
    let ids: Vec<_> = ids.iter().map(|id| id.to_string()).collect();
    let awaited = Awaited::OfflineUpdate;
    resume::offer(situation, awaited, &ids, session.input, output)?;
    let notes = Notes {
        during: "The update is installed before the login screen: do not turn off this computer.",
        waiting: "It stays scheduled: the next restart installs it.",
        undo: "",
    };
    let normal = Restart::Normal;
    restart::restart(situation, session.restarter, normal, &notes, output)?;
    Ok(Requirement::Ends(Exit::NothingApplied))
}
