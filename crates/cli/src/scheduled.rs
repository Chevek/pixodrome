//! `pixodrome-cli apply`, when an update is already scheduled for the next restart. It stays,
//! and nothing can be applied before it, except the repair of the NVIDIA driver.

use std::io::{self, Write};

use pixodrome_application::flow::{CodeBeforeUpdates, RestartRequest, ScheduledUpdate};
use pixodrome_application::update::scheduled::Scheduled;

use crate::Session;
use crate::apply::Situation;
use crate::remote;
use crate::restart;
use crate::resume::write_outcome;
use crate::style::Style;
use crate::update::asks;
use crate::update_conditions::warn_if_on_battery;

/// Which update the next restart installs, as the beginning of a sentence.
pub fn told(scheduled: ScheduledUpdate) -> &'static str {
    match scheduled {
        ScheduledUpdate::OfOther(Scheduled::PackageKit) => {
            "an update is already scheduled for the next restart, by Discover or another tool \
             that uses PackageKit"
        }
        ScheduledUpdate::OfOther(Scheduled::FedoraUpgrade) => {
            "the change to another version of Fedora is already scheduled for the next restart"
        }
        ScheduledUpdate::OfOther(Scheduled::Updates) => {
            "an update is already scheduled for the next restart, by GNOME Software, another tool \
             that uses DNF, or Pixodrome before other changes"
        }
        ScheduledUpdate::OfOther(Scheduled::Other) => {
            "an update is already scheduled for the next restart, by another tool"
        }
        ScheduledUpdate::Ours => {
            "system updates are already prepared and scheduled for the next restart"
        }
    }
}

/// How the user does without it.
pub fn how_to_cancel(scheduled: Scheduled) -> &'static str {
    match scheduled {
        Scheduled::Updates | Scheduled::FedoraUpgrade => "To cancel it: sudo dnf offline clean",
        Scheduled::PackageKit | Scheduled::Other => "To cancel it, use the tool that scheduled it.",
    }
}

/// Before the repair of the NVIDIA driver, which the update must not prevent. `--yes` does not
/// accept to lose the update.
pub fn warn_of_loss(
    situation: &Situation,
    scheduled: ScheduledUpdate,
    confirmed: bool,
    output: &mut dyn Write,
) -> io::Result<()> {
    let what = told(scheduled);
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
    Ok(())
}

/// The application would cancel it, and the user did not know of it. It may be older than the last
/// question, as others come before that one. With `--yes`, nothing was asked.
pub fn write_scheduled_meanwhile(
    situation: &Situation,
    scheduled: ScheduledUpdate,
    confirmed: bool,
    unchanged: &str,
    output: &mut dyn Write,
) -> io::Result<()> {
    let what = told(scheduled);
    let since = if confirmed {
        ""
    } else {
        ". Pixodrome has only found this out since the question was asked"
    };
    writeln!(
        output,
        "\n{}: {what}{since}. {unchanged} Run this command again.",
        situation.styles.paint(Style::Warning, "Warning")
    )
}

pub fn write_comes_first(
    situation: &Situation,
    scheduled: ScheduledUpdate,
    output: &mut dyn Write,
) -> io::Result<()> {
    writeln!(
        output,
        "\n{}: {}. It must be installed first, as a change made before could cancel it. \
         Pixodrome leaves it as it is.",
        situation.styles.paint(Style::Warning, "Warning"),
        told(scheduled)
    )
}

/// With `--yes`, the user restarts without Pixodrome.
pub fn write_own_restart(
    situation: &Situation,
    code: Option<&CodeBeforeUpdates>,
    is_building: bool,
    output: &mut dyn Write,
) -> io::Result<()> {
    let restart = if is_building {
        "Once the build has ended, restart"
    } else {
        "Restart"
    };
    writeln!(
        output,
        "Nothing was changed. {restart} this computer, then run this command again."
    )?;
    match code {
        Some(code) => remote::warn_of_own_restart(code, output, situation.styles),
        None => Ok(()),
    }
}

/// What the restart does, before any question about it.
pub fn write_restart(
    situation: &Situation,
    scheduled: ScheduledUpdate,
    output: &mut dyn Write,
) -> io::Result<()> {
    // DNF refuses it then, without an error at the start.
    let unless = match scheduled {
        ScheduledUpdate::OfOther(Scheduled::Updates) => ", unless other packages changed since",
        _ => "",
    };
    let closing = restart::closing(situation.machine);
    writeln!(
        output,
        "It is installed while the computer restarts{unless}. This can take several minutes. Save \
         your work before{closing}. Then run this command again: Pixodrome looks at what remains."
    )?;
    warn_if_on_battery(situation.machine, situation.styles, output)
}

/// Without this restart, nothing is applied.
pub fn propose_restart(
    situation: &Situation,
    request: &RestartRequest,
    session: &mut Session,
    output: &mut dyn Write,
) -> io::Result<()> {
    let styles = situation.styles;
    write_outcome(&request.choices, styles, output)?;
    let question = "Restart now to install it? [y/N]";
    if !asks(output, styles, question, session.input)? {
        return writeln!(
            output,
            "\nNothing was changed. The update stays scheduled for the next restart, and your \
             changes can be applied once it is installed."
        );
    }
    restart::restart(situation, session.restarter, request, output)
}
