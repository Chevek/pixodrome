//! `pixodrome-cli apply`, when an update is already scheduled for the next restart. It stays,
//! and nothing can be applied before it, except the repair of the NVIDIA driver.

use std::io::{self, Write};

use pixodrome_application::flow::{RestartReason, UpdateRestart, UpdatesNext};
use pixodrome_application::update::last::waits_for_restart;
use pixodrome_application::update::scheduled::{Scheduled, scheduled};
use pixodrome_engine::Machine;

use crate::apply::Situation;
use crate::background_build::{self, AfterBuild};
use crate::code_before_updates::{check, code_before_updates};
use crate::remote;
use crate::requirement::Requirement;
use crate::restart;
use crate::style::Style;
use crate::unfinished_before_updates;
use crate::update::asks;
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

/// How the user does without it. `None` if nothing tells any more which tool scheduled it.
pub fn how_to_cancel(scheduled: Option<Scheduled>) -> &'static str {
    match scheduled {
        Some(Scheduled::Updates | Scheduled::FedoraUpgrade) => {
            "To cancel it: sudo dnf offline clean"
        }
        _ => "To cancel it, use the tool that scheduled it.",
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
/// cancel. `before` is what the user knows of. Without root, the application cancels nothing.
pub fn is_unchanged(
    situation: &Situation,
    before: Option<Waiting>,
    unchanged: &str,
    output: &mut dyn Write,
) -> io::Result<bool> {
    if !situation.plan.needs_root() {
        return Ok(true);
    }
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
    let before = unfinished_before_updates::come_before;
    if let Some(next) = before(situation, what, confirmed, output)? {
        return Ok(next);
    }
    writeln!(
        output,
        "\n{}: {what}. It must be installed first, as a change made before could cancel it. \
         Pixodrome leaves it as it is.",
        styles.paint(Style::Warning, "Warning")
    )?;
    let restart = UpdateRestart::Scheduled;
    let after = background_build::check(situation, restart, confirmed, session, output)?;
    let code = code_before_updates(situation);
    if confirmed {
        let restart = match after {
            AfterBuild::Ends => "Once the build has ended, restart",
            AfterBuild::Restart | AfterBuild::WithoutRestart => "Restart",
        };
        writeln!(
            output,
            "Nothing was changed. {restart} this computer, then run this command again."
        )?;
        remote::warn_of_own_restart(code.as_ref(), output, styles)?;
        return Ok(Requirement::Ends(Exit::UpdatesFirst));
    }
    if after == AfterBuild::Ends {
        return Ok(Requirement::Ends(Exit::NothingApplied));
    }
    // DNF refuses it then, without an error at the start.
    let unless = match waiting {
        Waiting::OfOther(Scheduled::Updates) => ", unless other packages changed since",
        _ => "",
    };
    let closing = restart::closing(situation.machine);
    writeln!(
        output,
        "It is installed while the computer restarts{unless}. This can take several minutes. Save \
         your work before{closing}. Then run this command again: Pixodrome looks at what remains."
    )?;
    warn_if_on_battery(situation.machine, styles, output)?;
    if check(situation, code.as_ref(), session, output)? != UpdatesNext::Updates {
        return Ok(Requirement::Ends(Exit::NothingApplied));
    }
    // Before the question: this update comes first, even if the user restarts later.
    let is_ours = waiting == Waiting::Ours;
    let reason = RestartReason::ScheduledUpdate { is_ours };
    let request = restart::prepare(situation, reason, situation.ids_to_run(), output)?;
    let question = "Restart now to install it? [y/N]";
    if !asks(output, styles, question, session.input)? {
        writeln!(
            output,
            "\nNothing was changed. The update stays scheduled for the next restart, and your \
             changes can be applied once it is installed."
        )?;
        return Ok(Requirement::Ends(Exit::NothingApplied));
    }
    restart::restart(situation, session.restarter, &request, output)?;
    Ok(Requirement::Ends(Exit::NothingApplied))
}
