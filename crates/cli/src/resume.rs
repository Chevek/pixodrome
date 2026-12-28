//! The choices kept for after a restart: the offer to save them, what `apply --resume`
//! makes of them, and the line that recalls them in a new terminal.

use std::io::{self, BufRead, Write};

use pixodrome_application::{Awaited, Report, SavedChoices};
use pixodrome_engine::{
    Analysis, Catalogue, ChoiceError, Choices, Machine, Plan, State, Warning, compute_plan,
};

use crate::Exit;
use crate::apply::Situation;
use crate::driver_module::is_missing;
use crate::style::{Style, Styles};
use crate::text::choice_error;

/// Offers to keep the choices, just before a restart is asked for or proposed.
/// `remaining` is what is still to do. Asked even with `--yes`. If nobody can answer,
/// nothing is kept.
pub fn offer(
    situation: &Situation,
    awaited: Awaited,
    remaining: &[String],
    input: &mut dyn BufRead,
    output: &mut dyn Write,
) -> io::Result<()> {
    let styles = situation.styles;
    writeln!(output)?;
    if !remaining.is_empty() {
        let remaining = remaining.join(", ");
        writeln!(
            output,
            "After the restart, still to do or to confirm: {remaining}."
        )?;
    }
    let question = "Remember your choices, to resume them after the restart? [Y/n]";
    write!(output, "{} ", styles.paint(Style::Question, question))?;
    output.flush()?;
    let mut answer = String::new();
    if input.read_line(&mut answer)? == 0 {
        return writeln!(output, "\nNot saved: nobody answered.");
    }
    let machine = situation.machine;
    if !["", "y", "yes"].contains(&answer.trim().to_lowercase().as_str()) {
        return match SavedChoices::forget(machine) {
            Ok(_) => writeln!(output, "\nNot saved."),
            Err(error) => write_not_forgotten(output, styles, &error),
        };
    }
    match SavedChoices::save(machine, awaited, remaining, situation.choices) {
        Ok(()) => writeln!(
            output,
            "\nSaved for 30 days. After the restart: pixodrome-cli apply --resume. A new terminal \
             with bash or zsh recalls it."
        ),
        Err(error) => {
            let warning = format!(
                "Your choices cannot be saved: {error}. After the restart, use the same options \
                 again."
            );
            writeln!(output, "\n{}", styles.paint_label(Style::Warning, &warning))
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
    if saved.is_some_and(|saved| saved.has_restarted == Some(true)) {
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

/// The saved choices that can still be followed, and why the others cannot.
pub fn still_valid(
    saved: &SavedChoices,
    catalogue: &Catalogue,
    analysis: &Analysis,
) -> (Choices, Vec<String>) {
    let mut choices = saved.choices.clone();
    let mut left_out = Vec::new();
    while let Err(error) = compute_plan(catalogue, analysis, &choices) {
        let before = choices.added.len() + choices.refused.len();
        match &error {
            ChoiceError::Unknown { id } | ChoiceError::AddedAndRefused { id } => {
                choices.added.retain(|added| added != id);
                choices.refused.retain(|refused| refused != id);
            }
            ChoiceError::EssentialRefused { id } => choices.refused.retain(|r| r != id),
            // What the user refused stays refused.
            ChoiceError::PrerequisiteRefused { choice, .. } => {
                choices.added.retain(|added| added != choice);
            }
            ChoiceError::Incompatible {
                choices: [one, other],
                ..
            } => {
                let is_added = choices.added.contains(other);
                let dropped = if is_added { other } else { one };
                choices.added.retain(|added| added != dropped);
            }
        }
        left_out.push(choice_error(&error));
        if choices.added.len() + choices.refused.len() == before {
            // Nothing says which one to leave out.
            choices = Choices::default();
        }
    }
    (choices, left_out)
}

/// What is different from what was saved, to read before the plan.
pub fn write_changes(
    saved: &SavedChoices,
    left_out: &[String],
    plan: &Plan,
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
    let to_run = plan.ids_to_run();
    let mut to_do = Vec::new();
    let (mut done, mut unknown, mut gone) = (Vec::new(), Vec::new(), Vec::new());
    let mut later = Vec::new();
    let waits = |id: &str| {
        let mut warnings = plan.warnings.iter();
        warnings.any(|warning| match warning {
            Warning::LocalKeyFirst { waiting, .. } => waiting.iter().any(|waiting| waiting == id),
            _ => false,
        })
    };
    for id in saved.remaining.iter().map(String::as_str) {
        let list = match (state(plan, id), to_run.contains(&id)) {
            (Some(State::Done), _) => &mut done,
            // Only root can tell, for example.
            (Some(State::Undetermined { .. }), true) => &mut unknown,
            (_, true) => &mut to_do,
            _ if waits(id) => &mut later,
            (_, false) => &mut gone,
        };
        list.push(id);
    }
    let is_new = |id: &&str| !saved.remaining.iter().any(|known| known == id);
    let new: Vec<_> = to_run.iter().copied().filter(is_new).collect();
    for (what, ids) in [
        ("Done now", done),
        ("Still to do", to_do),
        ("Not known to be done", unknown),
        ("To come later, see below", later),
        ("Also in this plan now", new),
        ("No longer in this plan", gone),
    ] {
        if !ids.is_empty() {
            writeln!(output, "- {what}: {}.", ids.join(", "))?;
        }
    }
    for why in left_out {
        let line = format!("Left out: {why}.");
        writeln!(output, "- {}", styles.paint_label(Style::Warning, &line))?;
    }
    writeln!(output)
}
