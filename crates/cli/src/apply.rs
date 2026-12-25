//! `pixodrome-cli apply`, after the plan: the confirmation, the progress and the
//! report.

use std::io::{self, Write};

use pixodrome_application::session::{self, Ending};
use pixodrome_application::transaction::{Package, RemovalCause, Transaction, UpdateChange};
use pixodrome_application::{Event, FailureReason, Outcome, RefusalReason, Report};
use pixodrome_engine::Plan;

use crate::text::undetermined_reason;
use crate::{Exit, Session};

pub fn confirm_and_apply(
    plan: &Plan,
    confirmed: bool,
    session: Session,
    output: &mut dyn Write,
    errors: &mut dyn Write,
) -> io::Result<Exit> {
    let ids = plan.ids_to_run();
    if ids.is_empty() {
        writeln!(output, "\nNothing to apply.")?;
        return Ok(Exit::Success);
    }
    if !confirmed {
        let count = counted(ids.len());
        write!(output, "\nApply {count} to this machine? [y/N] ")?;
        output.flush()?;
        let mut answer = String::new();
        session.input.read_line(&mut answer)?;
        if !["y", "yes"].contains(&answer.trim().to_lowercase().as_str()) {
            writeln!(output, "\nNothing was changed.")?;
            return Ok(Exit::NothingApplied);
        }
    }
    writeln!(output)?;
    output.flush()?;

    // Once started, the application goes on even if nobody reads the output.
    let mut written = Ok(());
    let ending = session::apply(session.helper, &ids, &mut |event| {
        if written.is_ok() {
            written = write_progress(output, plan, event).and_then(|()| output.flush());
        }
    });
    let exit = match &ending {
        Ending::Finished(report) if report.is_complete() => Exit::Success,
        Ending::Finished(_) | Ending::Interrupted => Exit::Incomplete,
        Ending::Refused(_) | Ending::Dismissed | Ending::NotAuthorised | Ending::NotLaunched(_) => {
            Exit::NothingApplied
        }
    };
    // The exit code matters more than an output that cannot be written.
    let _ = written.and_then(|()| match &ending {
        Ending::Finished(report) => write_report(output, plan, report),
        other => writeln!(errors, "{}", no_report(other)),
    });
    Ok(exit)
}

fn counted(count: usize) -> String {
    let plural = if count == 1 { "" } else { "s" };
    format!("{count} change{plural}")
}

/// The title of a modification or a leftover of the plan.
fn title<'a>(plan: &'a Plan, id: &'a str) -> &'a str {
    let mut retained = plan.retained.iter().map(|retained| {
        let modification = retained.modification;
        (&modification.id, &modification.title)
    });
    let mut leftovers = plan.leftovers.iter().map(|planned| {
        let leftover = planned.leftover;
        (&leftover.id, &leftover.title)
    });
    let found = retained.find(|(found, _)| *found == id);
    found
        .or_else(|| leftovers.find(|(found, _)| *found == id))
        .map_or(id, |(_, title)| title)
}

fn write_progress(output: &mut dyn Write, plan: &Plan, event: &Event) -> io::Result<()> {
    match event {
        Event::StepStarted {
            id,
            position,
            total,
        } => {
            let left = total.saturating_sub(*position);
            let title = title(plan, id);
            writeln!(
                output,
                "[{position}/{total}] {title} ({left} left after it)"
            )
        }
        Event::Output { line, .. } => writeln!(output, "   | {}", printable(line)),
        Event::Transaction { transaction, .. } => write_transaction(output, transaction),
        Event::StepFinished { outcome, .. } => {
            writeln!(output, "   Result: {}\n", self::outcome(outcome))
        }
        // The report and the refusal come after, whole.
        Event::Started { .. } | Event::Refused { .. } | Event::Report(_) | Event::Unknown => Ok(()),
    }
}

/// What DNF is about to do: the removals, then the installations, then the updates,
/// each with a word and a symbol.
fn write_transaction(output: &mut dyn Write, transaction: &Transaction) -> io::Result<()> {
    let Transaction {
        removed,
        installed,
        updated,
        unexpected,
    } = transaction;
    let name = |package: &Package| format!("{}.{}", package.name, package.arch);
    writeln!(output, "   DNF transaction:")?;
    for removed in removed {
        let package = &removed.package;
        let why = match removed.cause {
            _ if unexpected.contains(&package.name) => " (NOT EXPECTED)",
            RemovalCause::Removed => "",
            RemovalCause::Replaced => " (another package takes its place)",
            RemovalCause::OldKernel => " (old kernel)",
        };
        let line = format!("- remove {} {}{why}", name(package), package.version);
        writeln!(output, "   {}", printable(&line))?;
    }
    for package in installed {
        let line = format!("+ install {} {}", name(package), package.version);
        writeln!(output, "   {}", printable(&line))?;
    }
    for updated in updated {
        let word = match updated.change {
            UpdateChange::Upgrade => "^ update",
            UpdateChange::Downgrade => "v downgrade",
            UpdateChange::Reinstall => "= reinstall",
        };
        let package = &updated.package;
        let from = match &updated.from {
            Some(from) if *from != package.version => format!("{from} -> "),
            _ => String::new(),
        };
        let line = format!("{word} {} {from}{}", name(package), package.version);
        writeln!(output, "   {}", printable(&line))?;
    }
    if !unexpected.is_empty() {
        let names = printable(&unexpected.join(", "));
        writeln!(output, "   ! blocked, nothing of it is done: {names}")?;
    }
    Ok(())
}

/// What the terminal can show of a line that a command wrote for itself: the last
/// state of a progress bar, without the characters that command the terminal.
fn printable(line: &str) -> String {
    let last = line.rsplit('\r').next().unwrap_or(line);
    last.chars()
        .filter(|c| *c == '\t' || !c.is_control())
        .collect()
}

fn write_report(output: &mut dyn Write, plan: &Plan, report: &Report) -> io::Result<()> {
    writeln!(output, "Report:")?;
    for step in &report.steps {
        let title = title(plan, &step.id);
        let outcome = outcome(&step.outcome);
        writeln!(output, "- {title} ({}): {outcome}", step.id)?;
    }
    if !report.is_complete() {
        writeln!(
            output,
            "\nNot everything is applied. Run this command again to see what remains."
        )?;
    }
    Ok(())
}

fn outcome(outcome: &Outcome) -> String {
    match outcome {
        Outcome::Applied => "applied".into(),
        Outcome::Unconfirmed { reason } => format!(
            "not confirmed: its commands succeeded, but its result is undetermined, {}",
            undetermined_reason(reason)
        ),
        Outcome::SessionPending => "not finished: its administrator commands succeeded, but \
             Pixodrome does not run those of your session yet"
            .into(),
        Outcome::Failed { reason } => format!("failed: {}", failure(reason)),
        Outcome::NotStarted => "not started".into(),
    }
}

fn failure(reason: &FailureReason) -> String {
    match reason {
        FailureReason::CommandFailed {
            exit_code: Some(code),
        } => format!("one of its commands ended with the error {code}"),
        FailureReason::CommandFailed { exit_code: None } => {
            "its commands were killed before their end".into()
        }
        FailureReason::CommandNotRun => "its commands could not be started".into(),
        FailureReason::StillToDo => {
            "its commands succeeded, but its check says that it is still to do".into()
        }
        FailureReason::UnexpectedRemoval { packages } => format!(
            "DNF was blocked, as it would have removed packages that this modification does \
             not declare: {}",
            printable(&packages.join(", "))
        ),
        FailureReason::TransactionsNotControlled => {
            "the control that blocks unexpected removals no longer works, so its commands were \
             not run"
                .into()
        }
        FailureReason::UncontrolledTransaction => {
            "DNF changed packages without the control that blocks unexpected removals; see \
             \"dnf history info\""
                .into()
        }
    }
}

/// Why there is no report.
fn no_report(ending: &Ending) -> String {
    const UNCHANGED: &str = "Nothing was changed.";
    match ending {
        Ending::Finished(_) => String::new(),
        Ending::Refused(reasons) => {
            let reasons: Vec<_> = reasons.iter().map(refusal).collect();
            format!(
                "The administrator program refused this list: {}. {UNCHANGED}",
                reasons.join("; ")
            )
        }
        Ending::Dismissed => format!("You did not give the password. {UNCHANGED}"),
        Ending::NotAuthorised => {
            format!("The administrator program was not authorised or could not start. {UNCHANGED}")
        }
        Ending::NotLaunched(error) => format!("Cannot start pkexec: {error}. {UNCHANGED}"),
        Ending::Interrupted => "The administrator program ended without a report: the last \
             modification shown above may be incomplete. Run this command again to see what \
             remains."
            .into(),
    }
}

fn refusal(reason: &RefusalReason) -> String {
    match reason {
        RefusalReason::NoSessionUser => {
            "it must be started from the session of an ordinary user, not as root".into()
        }
        RefusalReason::InvalidCatalogue => {
            "the installed catalogue cannot be read or is invalid".into()
        }
        RefusalReason::EmptyList => "it is empty".into(),
        RefusalReason::TransactionsNotControlled => {
            "the control that blocks unexpected removals does not work. Check that the package \
             libdnf5-plugin-actions is installed, and that \"enabled\" is 1 in \
             /etc/dnf/libdnf5-plugins/actions.conf"
                .into()
        }
        RefusalReason::Unknown { id } => {
            format!("the installed catalogue has no commands for {id}")
        }
    }
}
