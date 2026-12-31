//! The license that comes in a downloaded file: the space and the time that reading it takes, its
//! whole text, page by page in a terminal, then the question. The flow decides when it is asked
//! and what a refusal leaves out.

use std::io::{self, BufRead, Write};

use pixodrome_application::flow::{FileQuestion, LicenseAnswer, Prepare};
use pixodrome_application::{GivenFiles, LicenseProblem};

use crate::apply::{Situation, printable, read_line};
use crate::style::{Style, Styles};
use crate::update_conditions::size;
use crate::wrap::cut;
use crate::{Session, Terminal};

/// To type whole: what was typed before the text is shown never accepts it by accident.
const ACCEPT: &str = "accept";

/// Shows the license of the file that was just given, if it has one, and asks for an agreement.
pub fn ask(
    situation: &Situation,
    question: &FileQuestion,
    session: &mut Session,
    output: &mut dyn Write,
    files: &mut GivenFiles,
) -> io::Result<()> {
    let (machine, styles) = (situation.machine, situation.styles);
    let title = &question.modification.title;
    let not_shown = |problem: &LicenseProblem, output: &mut dyn Write| {
        let why = format!("The license of {title} cannot be shown: {}.", why(problem));
        let why = styles.paint_label(Style::Failed, &why);
        writeln!(output, "{why} Without it, {title} is not installed.")
    };
    let preparation = match question.license(machine, files) {
        None => return Ok(()),
        Some(Err(problem)) => return not_shown(&problem, output),
        Some(Ok(preparation)) => preparation,
    };
    let has_license = format!("{title} has a license, to accept before it is installed.");
    writeln!(
        output,
        "{}\n   To read it, Pixodrome first prepares the file, which can take several minutes on a \
         slow disk.\n   Space needed for this and to install {title}: {}. Free: {}.",
        styles.paint(Style::Heading, &has_license),
        size(preparation.space.needed),
        size(preparation.space.free)
    )?;
    output.flush()?;
    let mut written = Ok(());
    let prepared = preparation.run(machine, session.executor, files, &mut |line| {
        if written.is_ok() {
            written = writeln!(output, "   | {}", printable(line)).and_then(|()| output.flush());
        }
    });
    written?;
    let license = match prepared {
        Err(problem) => return not_shown(&problem, output),
        Ok(Prepare::AlreadyAccepted) => {
            return writeln!(
                output,
                "You have already accepted this license, which has not changed since."
            );
        }
        Ok(Prepare::Ask(license)) => license,
    };
    write_text(title, &license.text, styles, session, output)?;
    let answer = loop {
        let prompt = styles.paint(Style::Question, "Your answer:");
        write!(
            output,
            "\nDo you accept the license of {title}?\n  {ACCEPT}: type this whole word to accept \
             it\n  r: read it again\n  Enter: refuse it, and go on without {title}\n{prompt} "
        )?;
        output.flush()?;
        match read_line(session.input)?.to_lowercase().as_str() {
            ACCEPT => break LicenseAnswer::Accepted,
            "" | "n" | "no" => break LicenseAnswer::Refused,
            "r" | "read" => write_text(title, &license.text, styles, session, output)?,
            _ => {}
        }
    };
    license.answer(answer, files);
    Ok(())
}

/// The whole text, one screen at a time: a console keeps nothing of what has scrolled away.
fn write_text(
    title: &str,
    text: &str,
    styles: Styles,
    session: &mut Session,
    output: &mut dyn Write,
) -> io::Result<()> {
    let heading = format!("License of {title}");
    writeln!(output, "\n{}\n", styles.paint(Style::Heading, &heading))?;
    // The end of a line, as other systems write it.
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let lines = text.trim_end().lines();
    let lines = lines.map(|line| printable(line).replace('\t', "    "));
    match session.terminal {
        Some(terminal) => write_pages(lines, terminal, styles, session.input, output)?,
        None => lines
            .into_iter()
            .try_for_each(|line| writeln!(output, "{line}"))?,
    }
    let end = format!("End of the license of {title}.");
    writeln!(output, "\n{}", styles.paint(Style::Heading, &end))
}

fn write_pages(
    lines: impl Iterator<Item = String>,
    terminal: Terminal,
    styles: Styles,
    input: &mut dyn BufRead,
    output: &mut dyn Write,
) -> io::Result<()> {
    let Terminal { columns, rows } = terminal;
    // One line stays from the page before, and one is for the prompt.
    let room = rows.saturating_sub(2).max(1);
    let (mut used, mut to_the_end) = (0, false);
    for line in lines {
        for line in cut(&line, columns).split('\n') {
            let height = line.chars().count().div_ceil(columns.max(1)).max(1);
            if !to_the_end && used > 0 && used + height > room {
                let prompt = "Enter: next page, e: go to the end";
                write!(output, "{} ", styles.paint(Style::Question, prompt))?;
                output.flush()?;
                let answer = read_line(input)?.to_lowercase();
                to_the_end = ["e", "end"].contains(&answer.as_str());
                used = 0;
            }
            writeln!(output, "{line}")?;
            used += height;
        }
    }
    Ok(())
}

/// The end of a sentence about this license.
pub fn why(problem: &LicenseProblem) -> String {
    match problem {
        LicenseProblem::NoSpace { needed, free } => format!(
            "there is not enough space in your home directory, {} needed to prepare its file and \
             install it, {} free",
            size(*needed),
            size(*free)
        ),
        LicenseProblem::NotPrepared => "its file could not be prepared".into(),
        LicenseProblem::Unreadable => "it could not be read in its file".into(),
    }
}
