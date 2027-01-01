//! Whether an application may start: the system must be up to date first. Says what became
//! of the last preliminary update, and which repositories did not answer.

use std::io::{self, Write};

use pixodrome_application::flow::{RestartReason, UpdateRestart};
use pixodrome_application::update::last::{LastResult, LastUpdate, last_update};
use pixodrome_application::{
    SystemUpdates, UnknownUpdates, UpdateSearch, changed_since_start, system_updates,
};
use pixodrome_engine::Warning;

use crate::apply::{Situation, printable};
use crate::background_build::{self, AfterBuild};
use crate::code_before_updates::code_before_updates;
use crate::held_back::write_held_back;
use crate::remote;
use crate::restart;
use crate::scheduled::{comes_first, waiting, waiting_that_blocks_an_update};
use crate::style::Style;
use crate::text::{UPDATE_WITH_DNF, app_store};
use crate::unfinished_before_updates;
use crate::update::asks;
use crate::{Exit, Session};

/// What the search for system updates leads to.
pub enum Requirement {
    /// The application may start: perhaps before updates that wait, to finish what the next start
    /// needs.
    Met,
    /// Updates wait: nothing is applied before them, unless that alone gives a new code for the
    /// MOK screen.
    UpdatesFirst,
    /// The command ends there.
    Ends(Exit),
}

/// Looks for system updates until it has an answer, or until the user gives up. With
/// `--yes`, nothing is asked. An update already scheduled comes before all that, except one that
/// the preliminary update would replace: it only comes before the application.
pub fn check(
    situation: &Situation,
    confirmed: bool,
    session: &mut Session,
    output: &mut dyn Write,
) -> io::Result<Requirement> {
    if let Some(waiting) = waiting_that_blocks_an_update(situation.machine) {
        return comes_first(situation, waiting, confirmed, session, output);
    }
    let styles = situation.styles;
    let warning = styles.paint(Style::Warning, "Warning");
    let last = last_update(situation.machine);
    let is_recent = matches!(
        &last,
        Some(LastUpdate {
            result: LastResult::Installed { is_recent: true },
            ..
        })
    );
    let mut is_told = false;
    loop {
        writeln!(
            output,
            "\nLooking for system updates. This can take a few minutes..."
        )?;
        output.flush()?;
        let UpdateSearch {
            updates,
            unreachable,
        } = system_updates(situation.machine);
        if !unreachable.is_empty() {
            writeln!(
                output,
                "{warning}: these repositories do not answer, so what comes from them may not be \
                 up to date: {}. This does not prevent anything else.",
                printable(&unreachable.join(", "))
            )?;
        }
        if let Some(last) = last.as_ref().filter(|_| !is_told) {
            write_last(situation, last, &updates, output)?;
            is_told = true;
        }
        let goes_on = match updates {
            SystemUpdates::None | SystemUpdates::HeldBack(_) => true,
            SystemUpdates::Available | SystemUpdates::Unknown(_) => is_recent,
        };
        if goes_on && let Some(waiting) = waiting(situation.machine) {
            return comes_first(situation, waiting, confirmed, session, output);
        }
        if updates == SystemUpdates::Available && !is_recent {
            let waiting = "system updates are waiting";
            let before = unfinished_before_updates::come_before;
            if let Some(next) = before(situation, waiting, confirmed, output)? {
                return Ok(next);
            }
        }
        let cause = match updates {
            SystemUpdates::None => return propose_restart(situation, confirmed, session, output),
            SystemUpdates::HeldBack(held) => {
                let rest = if unreachable.is_empty() {
                    "The rest of the system is up to date."
                } else {
                    "No other update was found in the repositories that answer."
                };
                writeln!(output, "{rest}")?;
                write_held_back(output, styles, &held)?;
                return propose_restart(situation, confirmed, session, output);
            }
            SystemUpdates::Available if is_recent => {
                writeln!(
                    output,
                    "{warning}: other system updates came out since. They can wait: the last ones \
                     are less than 24 hours old."
                )?;
                return Ok(Requirement::Met);
            }
            SystemUpdates::Available if confirmed => {
                let tool = situation.desktop.map_or(UPDATE_WITH_DNF, app_store);
                writeln!(
                    output,
                    "{warning}: system updates are waiting, and must be installed first. Nothing \
                     was changed. Run this command without --yes: Pixodrome can install them. Or \
                     install them with {tool}."
                )?;
                let restart = UpdateRestart::ToInstall;
                background_build::check(situation, restart, true, session, output)?;
                let code = code_before_updates(situation);
                remote::warn_of_own_restart(code.as_ref(), output, styles)?;
                return Ok(Requirement::Ends(Exit::UpdatesFirst));
            }
            SystemUpdates::Available => return Ok(Requirement::UpdatesFirst),
            SystemUpdates::Unknown(cause) => unknown(&cause),
        };
        writeln!(
            output,
            "{warning}: Pixodrome could not find out whether system updates are waiting: {cause}."
        )?;
        if is_recent {
            writeln!(
                output,
                "The last ones are less than 24 hours old: this is enough to go on."
            )?;
            return Ok(Requirement::Met);
        }
        writeln!(
            output,
            "Nothing can be applied before that is known. Check the connection to the internet."
        )?;
        if confirmed {
            writeln!(output, "Nothing was changed.")?;
            return Ok(Requirement::Ends(Exit::UpdatesFirst));
        }
        if !asks(output, styles, "Try again? [y/N]", session.input)? {
            writeln!(output, "\nNothing was changed.")?;
            return Ok(Requirement::Ends(Exit::NothingApplied));
        }
    }
}

fn unknown(cause: &UnknownUpdates) -> String {
    match cause {
        UnknownUpdates::Unreachable(ids) => format!(
            "these repositories of Fedora do not answer: {}",
            ids.join(", ")
        ),
        UnknownUpdates::TimedOut => "DNF did not answer in time".into(),
        UnknownUpdates::Failed(detail) if detail.is_empty() => "DNF failed".into(),
        UnknownUpdates::Failed(detail) => {
            let detail = printable(detail);
            format!("DNF failed ({})", detail.trim_end_matches('.'))
        }
    }
}

/// An older success, or an older problem once everything is up to date, says nothing about
/// this computer now.
fn write_last(
    situation: &Situation,
    last: &LastUpdate,
    updates: &SystemUpdates,
    output: &mut dyn Write,
) -> io::Result<()> {
    let styles = situation.styles;
    let date = &last.date;
    match &last.result {
        LastResult::Installed { is_recent: true } => {
            let installed = format!("The system updates prepared on {date} are installed.");
            writeln!(output, "{}", styles.paint(Style::Done, &installed))
        }
        LastResult::Installed { is_recent: false } => Ok(()),
        LastResult::Failed { .. } | LastResult::NotRun
            if matches!(updates, SystemUpdates::None | SystemUpdates::HeldBack(_)) =>
        {
            Ok(())
        }
        LastResult::Failed { messages } => {
            let failed = format!("The system updates prepared on {date} failed");
            writeln!(
                output,
                "{} during the restart. Some packages may be updated, and others not.",
                styles.paint(Style::Failed, &failed)
            )?;
            if !messages.is_empty() {
                writeln!(output, "The last messages of DNF:")?;
                for message in messages {
                    writeln!(output, "   | {}", printable(message))?;
                }
            }
            writeln!(
                output,
                "Its whole log: sudo journalctl --unit=dnf5-offline-transaction.service"
            )
        }
        LastResult::NotRun => {
            let not_run = format!("The system updates prepared on {date} were not installed");
            writeln!(
                output,
                "{} by the restart: they were cancelled, or packages changed after their \
                 preparation.",
                styles.paint(Style::Warning, &not_run)
            )
        }
    }
}

/// The system is up to date, but perhaps not what runs now. Never in the way.
fn propose_restart(
    situation: &Situation,
    confirmed: bool,
    session: &mut Session,
    output: &mut dyn Write,
) -> io::Result<Requirement> {
    // The plan already recalls the restart that an application waits for.
    let mut warnings = situation.plan.warnings.iter();
    if warnings.any(|warning| matches!(warning, Warning::RestartExpected(_))) {
        return Ok(Requirement::Met);
    }
    let changed = changed_since_start(situation.machine);
    if changed.is_empty() {
        return Ok(Requirement::Met);
    }
    let styles = situation.styles;
    let restart = UpdateRestart::ChangedPackages;
    let after = background_build::check(situation, restart, confirmed, session, output)?;
    let advice = match after {
        AfterBuild::Restart => " It is better to restart before applying anything.",
        AfterBuild::Ends if !confirmed => return Ok(Requirement::Ends(Exit::NothingApplied)),
        AfterBuild::WithoutRestart | AfterBuild::Ends => "",
    };
    writeln!(
        output,
        "{}: this computer has not restarted since these packages changed: {}.{advice}",
        styles.paint(Style::Warning, "Warning"),
        printable(&changed.join(", "))
    )?;
    if confirmed || after != AfterBuild::Restart {
        return Ok(Requirement::Met);
    }
    let closing = restart::closing(situation.machine);
    let question = format!("Restart now? Save your work before{closing}. [y/N]");
    if !asks(output, styles, &question, session.input)? {
        return Ok(Requirement::Met);
    }
    // Only now: without this restart, the application goes on.
    let reason = RestartReason::ChangedPackages;
    let request = restart::prepare(situation, reason, situation.ids_to_run(), output)?;
    restart::restart(situation, session.restarter, &request, output)?;
    Ok(Requirement::Ends(Exit::NothingApplied))
}
