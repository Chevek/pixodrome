//! The choices kept for after a restart: what is said of them, what `apply --resume`
//! makes of them, and the line that recalls them in a new terminal.

use std::io::{self, Write};

use pixodrome_application::Report;
use pixodrome_application::flow::{Kept, Resumed, SavedChoices};
use pixodrome_engine::{Choices, Machine, Plan, State};

use crate::Exit;
use crate::apply::Situation;
use crate::driver_module::is_missing;
use crate::style::{Style, Styles};
use crate::text::choice_error;

/// Says that the choices are kept, before a restart. Not a question: the user can give them up
/// later.
pub fn write_kept(kept: &Kept, styles: Styles, output: &mut dyn Write) -> io::Result<()> {
    let (remaining, not_saved) = match kept {
        Kept::NotNeeded => return Ok(()),
        Kept::Saved { remaining } => (remaining, None),
        Kept::NotSaved { remaining, reason } => (remaining, Some(reason)),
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
            write_not_forgotten(errors, styles, &error)?;
            return Ok(Exit::NothingApplied);
        }
    }
    Ok(Exit::Success)
}

/// Forgets the saved choices once they have served, at the end of an application or
/// without anything to apply. Those that this plan does not follow stay, unless all
/// that remained of them is done.
pub fn settle(situation: &Situation, report: &Report, output: &mut dyn Write) -> io::Result<()> {
    // The repair of the NVIDIA driver leaves the rest for later.
    if is_missing(situation.plan) {
        return Ok(());
    }
    let Some(saved) = SavedChoices::read(situation.machine) else {
        return Ok(());
    };
    let is_applied = |id: &String| {
        let mut steps = report.steps.iter();
        steps.any(|step| step.id == *id) || state(situation.plan, id) == Some(&State::Done)
    };
    if !situation.is_resumed && !saved.remaining.iter().all(is_applied) {
        return Ok(());
    }
    match SavedChoices::forget(situation.machine) {
        Ok(_) => Ok(()),
        Err(error) => write_not_forgotten(output, situation.styles, &error),
    }
}

/// `None` for a leftover, or for what the catalogue no longer has.
fn state<'a>(plan: &'a Plan, id: &str) -> Option<&'a State> {
    let mut retained = plan.retained.iter();
    if let Some(retained) = retained.find(|retained| retained.modification.id == id) {
        return Some(&retained.state);
    }
    let mut excluded = plan.excluded.iter();
    let excluded = excluded.find(|excluded| excluded.modification.id == id)?;
    excluded.state.as_ref()
}

fn write_not_forgotten(
    output: &mut dyn Write,
    styles: Styles,
    error: &io::Error,
) -> io::Result<()> {
    let warning = format!("Your saved choices cannot be removed: {error}.");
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
