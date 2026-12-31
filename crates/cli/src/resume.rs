//! The choices saved for after a restart: what is said of them, what `apply --resume`
//! makes of them, and the line that recalls them in a new terminal.

use std::io::{self, Write};

use pixodrome_application::flow::{ChoicesOutcome, Resumed, SavedChoices};
use pixodrome_engine::{Choices, Machine};

use crate::Exit;
use crate::style::{Style, Styles};
use crate::text::choice_error;

/// Says what became of the choices, before a restart. Not a question: the user can give them up
/// later.
pub fn write_outcome(
    outcome: &ChoicesOutcome,
    styles: Styles,
    output: &mut dyn Write,
) -> io::Result<()> {
    let (remaining, not_saved) = match outcome {
        ChoicesOutcome::NotNeeded => return Ok(()),
        ChoicesOutcome::Saved { remaining } => (remaining, None),
        ChoicesOutcome::NotSaved { remaining, reason } => (remaining, Some(reason)),
    };
    writeln!(output)?;
    if !remaining.is_empty() {
        let remaining = remaining.join(", ");
        writeln!(
            output,
            "After the restart, still to do or to confirm: {remaining}."
        )?;
    }
    match not_saved {
        None => writeln!(
            output,
            "Your choices are saved for 30 days. To resume them after the restart: pixodrome-cli \
             apply --resume. To forget them: pixodrome-cli apply --forget. A new terminal with bash \
             or zsh recalls it."
        ),
        Some(reason) => {
            let warning = format!(
                "Your choices cannot be saved: {reason}. After the restart, use the same options \
                 again."
            );
            let warning = styles.paint_label(Style::Warning, &warning);
            writeln!(output, "{warning}")
        }
    }
}

/// `apply --forget`.
pub fn forget(
    machine: &dyn Machine,
    styles: Styles,
    output: &mut dyn Write,
    errors: &mut dyn Write,
) -> io::Result<Exit> {
    match SavedChoices::forget(machine) {
        Ok(true) => writeln!(
            output,
            "Your saved choices are forgotten. Nothing else was changed."
        )?,
        Ok(false) => writeln!(output, "There were no saved choices. Nothing was changed.")?,
        Err(error) => {
            write_not_forgotten(errors, styles, &error.to_string())?;
            return Ok(Exit::NothingApplied);
        }
    }
    Ok(Exit::Success)
}

pub fn write_not_forgotten(output: &mut dyn Write, styles: Styles, reason: &str) -> io::Result<()> {
    let warning = format!("Your saved choices cannot be removed: {reason}.");
    writeln!(output, "\n{}", styles.paint_label(Style::Warning, &warning))
}

/// The line for a new terminal, once the computer has restarted. packaging/pixodrome.sh
/// asks for it, and only in an interactive shell.
pub fn write_reminder(machine: &dyn Machine, output: &mut dyn Write) -> io::Result<()> {
    let saved = SavedChoices::read(machine);
    if saved.is_some_and(|saved| saved.reminder_is_due()) {
        writeln!(
            output,
            "Pixodrome can continue: pixodrome-cli apply --resume (or --forget to give up)"
        )?;
    }
    Ok(())
}

/// For an application with other choices.
pub fn write_unused(
    saved: &SavedChoices,
    styles: Styles,
    output: &mut dyn Write,
) -> io::Result<()> {
    let note = format!(
        "Choices of {} are saved: {} This command does not use them: pixodrome-cli apply --resume \
         does.",
        saved.date,
        listed(&saved.choices)
    );
    writeln!(output, "{}\n", styles.paint_label(Style::Action, &note))
}

fn listed(choices: &Choices) -> String {
    let list = |ids: &[String]| match ids {
        [] => "none".to_owned(),
        ids => ids.join(", "),
    };
    format!(
        "Added: {}. Refused: {}.",
        list(&choices.added),
        list(&choices.refused)
    )
}

/// What is different from what was saved, to read before the plan.
pub fn write_changes(
    saved: &SavedChoices,
    resumed: &Resumed,
    styles: Styles,
    output: &mut dyn Write,
) -> io::Result<()> {
    let title = format!("Resuming your choices of {}:", saved.date);
    writeln!(
        output,
        "{}\n{}\nThey stay saved until they are applied. To forget them: pixodrome-cli apply \
         --forget\n\n{}",
        styles.paint(Style::Heading, &title),
        listed(&saved.choices),
        styles.paint(Style::Heading, "What has changed since:")
    )?;
    match saved.has_restarted {
        Some(true) => writeln!(output, "- The computer has restarted.")?,
        Some(false) => writeln!(output, "- The computer has not restarted yet.")?,
        None => writeln!(output, "- Whether the computer has restarted is not known.")?,
    }
    let changes = &resumed.changes;
    for (what, ids) in [
        ("Done now", &changes.done),
        ("Still to do", &changes.to_do),
        ("Not known to be done", &changes.unknown),
        ("To come later, see below", &changes.awaiting_key),
        ("Also in this plan now", &changes.new),
        ("No longer in this plan", &changes.gone),
    ] {
        if !ids.is_empty() {
            writeln!(output, "- {what}: {}.", ids.join(", "))?;
        }
    }
    for left_out in &resumed.left_out {
        let line = format!("Left out: {}.", choice_error(&left_out.reason));
        writeln!(output, "- {}", styles.paint_label(Style::Warning, &line))?;
    }
    writeln!(output)
}
