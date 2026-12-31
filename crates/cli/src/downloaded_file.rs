//! The file that only the user can download: its official page, the one found in the downloads
//! folder, and the question, then the one about its license (`license.rs`). The flow decides what is
//! asked and judges the file.

use std::io::{self, Write};
use std::path::absolute;

use pixodrome_application::flow::{FileAnswer, FileQuestion, file_questions, left_out};
use pixodrome_application::{GivenFiles, SessionExecutor, StepReport};
use pixodrome_engine::{FileRefusal, Machine};

use crate::apply::{Situation, printable, read_line};
use crate::style::Style;
use crate::text::undetermined_reason;
use crate::{Session, license};

/// Asks for each file that the plan needs, and for an agreement to its license, then says what is
/// left out without them. `unchanged` says what is true of the computer until then.
pub fn ask(
    situation: &Situation,
    unchanged: &str,
    session: &mut Session,
    output: &mut dyn Write,
) -> io::Result<GivenFiles> {
    let mut files = GivenFiles::for_plan(situation.plan);
    let mut questions = file_questions(situation.plan);
    for question in &mut questions {
        ask_one(situation, unchanged, question, session, output, &mut files)?;
        license::ask(situation, question, session, output, &mut files)?;
    }
    write_left_out(situation, &questions, &files, output)?;
    Ok(files)
}

/// The same with `--yes`, which asks nothing.
pub fn leave_out(situation: &Situation, output: &mut dyn Write) -> io::Result<GivenFiles> {
    let files = GivenFiles::for_plan(situation.plan);
    let questions = file_questions(situation.plan);
    if questions.is_empty() {
        return Ok(files);
    }
    write_left_out(situation, &questions, &files, output)?;
    for FileQuestion {
        modification, file, ..
    } in questions
    {
        writeln!(
            output,
            "Only you can download the file of {}, from {}",
            modification.title, file.page
        )?;
    }
    writeln!(
        output,
        "--yes asks for nothing: to give a file, run this command again without it."
    )?;
    Ok(files)
}

/// Without its update, software is not left out: it stays.
fn write_left_out(
    situation: &Situation,
    questions: &[FileQuestion],
    files: &GivenFiles,
    output: &mut dyn Write,
) -> io::Result<()> {
    let is_update = |step: &StepReport| {
        let mut updates = questions.iter().filter(|question| question.is_update);
        updates.any(|question| question.modification.id == step.id)
    };
    let left_out = left_out(situation.plan, files);
    let (updates, others): (Vec<_>, Vec<_>) = left_out.iter().partition(|step| is_update(step));
    for step in &updates {
        writeln!(output, "\n{}", not_updated(situation.title(&step.id)))?;
    }
    if !others.is_empty() {
        let titles = others.iter().map(|step| situation.title(&step.id));
        let titles = Vec::from_iter(titles).join(", ");
        writeln!(output, "\nLeft out: {titles}.")?;
    }
    Ok(())
}

fn not_updated(title: &str) -> String {
    format!("{title} is not updated: the version that is already installed stays.")
}

fn ask_one(
    situation: &Situation,
    unchanged: &str,
    question: &mut FileQuestion,
    session: &mut Session,
    output: &mut dyn Write,
    files: &mut GivenFiles,
) -> io::Result<()> {
    let (machine, styles) = (situation.machine, situation.styles);
    let title = &question.modification.title;
    let (needs, without) = if question.is_update {
        let needs = format!("The update of {title} needs a file that only you can download.");
        (needs, "this update".to_owned())
    } else {
        let needs = format!("{title} needs a file that only you can download.");
        (needs, title.clone())
    };
    writeln!(
        output,
        "\n{}\n   Official page: {}\n   Nothing proves where a file comes from: check that your \
         browser shows this address.",
        styles.paint(Style::Heading, &needs),
        question.file.page
    )?;
    let can_open = FileQuestion::can_open_page(machine);
    let mut opens = can_open && question.look(machine).is_none();
    loop {
        if opens {
            open_page(question, session.executor, output)?;
        }
        let found = question.look(machine).map(str::to_owned);
        write!(
            output,
            "\n{}",
            if found.is_some() {
                "Found in your downloads folder: "
            } else {
                "No such file in your downloads folder yet.\n"
            }
        )?;
        if let Some(found) = &found {
            writeln!(output, "{}\n  y: use this file", printable(found))?;
        }
        writeln!(
            output,
            "  the path of a file: use that one\n  l: look in the downloads folder again"
        )?;
        if can_open {
            writeln!(output, "  o: open the official page")?;
        }
        let prompt = "Your answer:";
        write!(
            output,
            "  Enter: go on without {without}\n{} ",
            styles.paint(Style::Question, prompt)
        )?;
        output.flush()?;
        let typed = read_line(session.input)?;
        opens = false;
        let answer = match (typed.to_lowercase().as_str(), found) {
            ("", _) => FileAnswer::Without,
            ("y" | "yes", Some(found)) => FileAnswer::File(found),
            ("y" | "yes" | "l" | "look", _) => continue,
            ("n" | "no", _) => FileAnswer::Without,
            ("o" | "open", _) if can_open => {
                opens = true;
                continue;
            }
            _ => FileAnswer::File(full_path(&typed, machine)),
        };
        writeln!(output)?;
        let Err(refusal) = question.answer(machine, answer, files) else {
            return Ok(());
        };
        let why = match &refusal {
            FileRefusal::SoftwareOpen => format!("{title} is open: close it, then answer again."),
            FileRefusal::NotNow { why } => {
                let action = if question.is_update {
                    "updated"
                } else {
                    "installed"
                };
                format!("{title} cannot be {action} yet: {}.", printable(why))
            }
            FileRefusal::Absent => cannot_be_used("there is no file there, or you cannot see it"),
            FileRefusal::NotAFile => cannot_be_used("it is not a file, but a folder for example"),
            FileRefusal::Unreadable => cannot_be_used("you do not have the right to read it"),
            FileRefusal::Wrong { why: Some(why) } => cannot_be_used(&printable(why)),
            FileRefusal::Wrong { why: None } => cannot_be_used("it is not the right file"),
            FileRefusal::NotChecked { reason } => cannot_be_used(&format!(
                "Pixodrome could not check it, {}",
                undetermined_reason(reason)
            )),
        };
        let why = styles.paint_label(Style::Failed, &why);
        writeln!(output, "{why} {unchanged}")?;
    }
}

fn open_page(
    question: &FileQuestion,
    executor: &dyn SessionExecutor,
    output: &mut dyn Write,
) -> io::Result<()> {
    if question.open_page(executor) {
        writeln!(
            output,
            "   The page opens in your browser. Download the file, then come back here."
        )
    } else {
        writeln!(
            output,
            "   The page could not be opened: open it yourself in your browser."
        )
    }
}

fn cannot_be_used(why: &str) -> String {
    format!("This file cannot be used: {why}.")
}

/// What the user typed, or dropped on the terminal, which puts it between quotes.
fn full_path(typed: &str, machine: &dyn Machine) -> String {
    let between = |quote: char| typed.strip_prefix(quote)?.strip_suffix(quote);
    let path = between('\'')
        .map(|path| path.replace(r"'\''", "'"))
        .or_else(|| between('"').map(str::to_owned))
        .unwrap_or_else(|| typed.to_owned());
    if let Some(rest) = path.strip_prefix("~/")
        && let Some(home) = machine.env_var("HOME")
    {
        return format!("{}/{rest}", home.trim_end_matches('/'));
    }
    let full = absolute(&path).ok();
    let full = full.and_then(|full| full.into_os_string().into_string().ok());
    full.unwrap_or(path)
}
