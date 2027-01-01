//! The sentences about the search for system updates: what became of the last preliminary update,
//! which repositories did not answer, and what the answer leads to. The flow decides what comes next.

use std::io::{self, Write};

use pixodrome_application::UnknownUpdates;
use pixodrome_application::flow::RestartRequest;
use pixodrome_application::update::held::HeldBack;
use pixodrome_application::update::last::{LastResult, LastUpdate};

use crate::Session;
use crate::apply::{Situation, printable};
use crate::held_back::write_held_back;
use crate::restart;
use crate::resume::write_outcome;
use crate::style::Style;
use crate::update::asks;

pub fn write_start(output: &mut dyn Write) -> io::Result<()> {
    writeln!(
        output,
        "\nLooking for system updates. This can take a few minutes..."
    )?;
    output.flush()
}

/// What comes before the answer itself.
pub fn write_end(
    situation: &Situation,
    last: Option<&LastUpdate>,
    unreachable: &[String],
    output: &mut dyn Write,
) -> io::Result<()> {
    if !unreachable.is_empty() {
        writeln!(
            output,
            "{}: these repositories do not answer, so what comes from them may not be up to date: \
             {}. This does not prevent anything else.",
            situation.styles.paint(Style::Warning, "Warning"),
            printable(&unreachable.join(", "))
        )?;
    }
    match last {
        Some(last) => write_last(situation, last, output),
        None => Ok(()),
    }
}

fn write_last(situation: &Situation, last: &LastUpdate, output: &mut dyn Write) -> io::Result<()> {
    let styles = situation.styles;
    let date = &last.date;
    match &last.result {
        LastResult::Installed { .. } => {
            let installed = format!("The system updates prepared on {date} are installed.");
            writeln!(output, "{}", styles.paint(Style::Done, &installed))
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

/// `all_answered`: no other repository may have updates too.
pub fn write_only_held_back(
    situation: &Situation,
    held: &HeldBack,
    all_answered: bool,
    output: &mut dyn Write,
) -> io::Result<()> {
    let rest = if all_answered {
        "The rest of the system is up to date."
    } else {
        "No other update was found in the repositories that answer."
    };
    writeln!(output, "{rest}")?;
    write_held_back(output, situation.styles, held)
}

pub fn write_can_wait(situation: &Situation, output: &mut dyn Write) -> io::Result<()> {
    writeln!(
        output,
        "{}: other system updates came out since. They can wait: the last ones are less than 24 \
         hours old.",
        situation.styles.paint(Style::Warning, "Warning")
    )
}

/// `can_wait`: the last updates are enough to go on.
pub fn write_unknown(
    situation: &Situation,
    cause: &UnknownUpdates,
    can_wait: bool,
    output: &mut dyn Write,
) -> io::Result<()> {
    let next = if can_wait {
        "The last ones are less than 24 hours old: this is enough to go on."
    } else {
        "Nothing can be applied before that is known. Check the connection to the internet."
    };
    writeln!(
        output,
        "{}: Pixodrome could not find out whether system updates are waiting: {}.\n{next}",
        situation.styles.paint(Style::Warning, "Warning"),
        unknown(cause)
    )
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

/// Whether to search again. With `--yes`, nothing is asked.
pub fn asks_again(
    situation: &Situation,
    confirmed: bool,
    session: &mut Session,
    output: &mut dyn Write,
) -> io::Result<bool> {
    if confirmed {
        writeln!(output, "Nothing was changed.")?;
        return Ok(false);
    }
    let again = asks(output, situation.styles, "Try again? [y/N]", session.input)?;
    if !again {
        writeln!(output, "\nNothing was changed.")?;
    }
    Ok(again)
}

/// The system is up to date, but not what runs now. Never in the way.
pub fn write_changed(
    situation: &Situation,
    names: &[String],
    is_restart_advised: bool,
    output: &mut dyn Write,
) -> io::Result<()> {
    let advice = if is_restart_advised {
        " It is better to restart before applying anything."
    } else {
        ""
    };
    writeln!(
        output,
        "{}: this computer has not restarted since these packages changed: {}.{advice}",
        situation.styles.paint(Style::Warning, "Warning"),
        printable(&names.join(", "))
    )
}

pub fn asks_restart(
    situation: &Situation,
    session: &mut Session,
    output: &mut dyn Write,
) -> io::Result<bool> {
    let closing = restart::closing(situation.machine);
    let question = format!("Restart now? Save your work before{closing}. [y/N]");
    asks(output, situation.styles, &question, session.input)
}

/// The user has just agreed to it.
pub fn restart(
    situation: &Situation,
    request: &RestartRequest,
    session: &mut Session,
    output: &mut dyn Write,
) -> io::Result<()> {
    write_outcome(&request.choices, situation.styles, output)?;
    restart::restart(situation, session.restarter, request, output)
}
