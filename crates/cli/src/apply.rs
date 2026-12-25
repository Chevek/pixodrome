//! `pixodrome-cli apply`, after the plan: the confirmation, the progress and the
//! report.

use std::io::{self, Write};
use std::path::Path;

use pixodrome_application::session::{self, Ending, LogCopy};
use pixodrome_application::{Event, FailureReason, LOGS, Outcome, RefusalReason, Report};
use pixodrome_engine::{Machine, Objection, Plan};

use crate::text::{desktop, detection_names, undetermined_reason};
use crate::{Exit, Session};

pub fn confirm_and_apply(
    plan: &Plan,
    confirmed: bool,
    machine: &dyn Machine,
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
    // Told before the password, which can still be refused.
    let copy = LogCopy::create(machine);
    let copy_path = copy.as_ref().ok().map(|copy| copy.path().to_owned());
    if let Err(error) = &copy {
        writeln!(
            errors,
            "Your copy of the log cannot be written: {error}. Only an administrator will be able \
             to read the log."
        )?;
    }
    writeln!(output)?;
    output.flush()?;

    // Once started, the application goes on even if nobody reads the output.
    let mut written = Ok(());
    let ending = session::apply(session.helper, &ids, copy.ok(), &mut |event| {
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
    if matches!(ending, Ending::Finished(_) | Ending::Interrupted) {
        let _ = write_logs(output, copy_path.as_deref());
    }
    Ok(exit)
}

/// Where to find what was run. A log says more than the report: it helps to
/// understand a failure, or to ask for help.
fn write_logs(output: &mut dyn Write, copy: Option<&Path>) -> io::Result<()> {
    writeln!(output)?;
    if let Some(path) = copy {
        writeln!(output, "Log of this application: {}", path.display())?;
    }
    writeln!(
        output,
        "Log with the commands, for an administrator: the last file of {LOGS}"
    )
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
        Event::StepFinished { outcome, .. } => {
            writeln!(output, "   Result: {}\n", self::outcome(plan, outcome))
        }
        Event::MokCode { code } => writeln!(
            output,
            "   Write down this code for the blue screen of the next restart: {}",
            code.reveal()
        ),
        Event::LogIncomplete => writeln!(
            output,
            "   A log of this application cannot be written any more: it will be incomplete."
        ),
        // The report and the refusal come after, whole.
        Event::Started { .. } | Event::Refused { .. } | Event::Report(_) | Event::Unknown => Ok(()),
    }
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
        let outcome = outcome(plan, &step.outcome);
        writeln!(output, "- {title} ({}): {outcome}", step.id)?;
        if let Outcome::Failed { messages, .. } = &step.outcome
            && !messages.is_empty()
        {
            writeln!(output, "  Its last messages:")?;
            for message in messages {
                writeln!(output, "   | {}", printable(message))?;
            }
        }
    }
    if !report.is_complete() {
        writeln!(
            output,
            "\nNot everything is applied. Run this command again to see what remains."
        )?;
    }
    Ok(())
}

fn outcome(plan: &Plan, outcome: &Outcome) -> String {
    match outcome {
        Outcome::Applied => "applied".into(),
        Outcome::Unconfirmed { reason } => format!(
            "not confirmed: its commands succeeded, but its result is undetermined, {}",
            undetermined_reason(reason)
        ),
        Outcome::SessionPending => "not finished: its administrator commands succeeded, but \
             Pixodrome does not run those of your session yet"
            .into(),
        Outcome::Failed { reason, .. } => format!("failed: {}", failure(reason)),
        Outcome::Skipped { failed } => {
            let titles: Vec<_> = failed.iter().map(|id| title(plan, id)).collect();
            format!("skipped, because this failed: {}", titles.join(", "))
        }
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
        RefusalReason::LogNotWritable => {
            format!("its log cannot be written in {LOGS}, is the disk full?")
        }
        RefusalReason::UnsupportedMachine => {
            "this machine is not a supported Fedora, or cannot be identified".into()
        }
        RefusalReason::UnsupportedDesktop => {
            "it found no GNOME or KDE Plasma session opened for you by the login screen".into()
        }
        RefusalReason::List(objection) => self::objection(objection),
    }
}

/// What is wrong with the list on this machine.
fn objection(objection: &Objection) -> String {
    match objection {
        Objection::Unknown { id } => format!("the installed catalogue has no commands for {id}"),
        Objection::Duplicate { id } => format!("{id} is in it twice"),
        Objection::OtherDesktop { id, desktops } => {
            let names: Vec<_> = desktops.iter().copied().map(desktop).collect();
            format!("{id} is made for another desktop: {}", names.join(", "))
        }
        Objection::NotDetected { id, detections } => {
            let names = detection_names(detections);
            format!("{id} needs what this machine does not have: {names}")
        }
        Objection::NoneDetected { id, detections } => {
            let names = detection_names(detections);
            format!("{id} needs one of these, none found: {names}")
        }
        Objection::RuledOut { id, detections } => {
            let names = detection_names(detections);
            format!("{id} is not suited to a machine with: {names}")
        }
        Objection::Undetermined { id, detections } => {
            let names = detection_names(detections);
            format!("{id} may not suit this machine, Pixodrome could not determine: {names}")
        }
        Objection::AwaitingSetupMode { id } => {
            format!("{id} needs the firmware to be in Setup Mode")
        }
        Objection::Incompatible { ids: [one, other] } => {
            format!("{one} and {other} cannot be together")
        }
        Objection::MissingPrerequisite { id, candidates } => {
            let candidates = candidates.join(" or ");
            format!("{id} needs {candidates}, neither applied nor in the list")
        }
        Objection::WrongOrder { id, after } => {
            format!("{id} must come after {}", after.join(" or "))
        }
        Objection::LeftoverAbsent { id } => format!("{id} is no longer on this machine"),
        Objection::LeftoverUndetermined { id, reason } => {
            let reason = undetermined_reason(reason);
            format!("whether {id} is on this machine is undetermined, {reason}")
        }
    }
}
