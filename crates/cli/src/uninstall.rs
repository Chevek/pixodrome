//! `pixodrome-cli uninstall`: what leaves and what stays, the question, then the report.

use std::io::{self, Write};

use pixodrome_application::flow::{self, Answers, Kept, Leaving, Uninstallation};
use pixodrome_application::session::Ending;
use pixodrome_application::{Event, FailureReason, Outcome, RefusalReason, Report};
use pixodrome_engine::{Catalogue, DataFound, INSTALLED_CATALOGUE, Machine, Objection, analyse};

use crate::apply::{
    create_copy, exit_after, failure, is_yes, no_report, printable, read_answer, refusal,
    styled_outcome, write_logs, write_progress,
};
use crate::commands::{Display, Steps, write_text};
use crate::follow::{Followed, write_why};
use crate::json::{UninstallResult, write_uninstallation};
use crate::style::{Style, Styles};
use crate::update_conditions::size;
use crate::{Exit, Failure, Session, read_catalogue};

const UNCHANGED: &str = "Nothing was changed.";

pub struct Options {
    /// The software.
    id: String,
    confirmed: bool,
    pub json: bool,
}

impl Options {
    pub fn parse(arguments: &[String]) -> Result<Self, String> {
        let (mut id, mut confirmed, mut json) = (None, false, false);
        for argument in arguments {
            match argument.as_str() {
                "--yes" => confirmed = true,
                "--json" => json = true,
                option if option.starts_with('-') => {
                    return Err(format!("unknown option {option:?} for uninstall"));
                }
                _ if id.is_some() => {
                    return Err("uninstall takes only one identifier at a time".into());
                }
                software => id = Some(software.to_owned()),
            }
        }
        Ok(Self {
            id: id.ok_or("uninstall needs the identifier of the software")?,
            confirmed,
            json,
        })
    }
}

pub fn run(
    options: &Options,
    machine: &dyn Machine,
    session: Session,
    output: &mut dyn Write,
    errors: &mut dyn Write,
) -> io::Result<Result<Exit, Failure>> {
    let catalogue = analyse(machine)
        .map_err(Failure::Machine)
        // The helper only reads this one.
        .and_then(|_| read_catalogue(INSTALLED_CATALOGUE, machine));
    let catalogue = match catalogue {
        Ok(catalogue) => catalogue,
        Err(failure) => return Ok(Err(failure)),
    };
    let error_styles = Styles::new(session.errors_in_terminal, machine);
    let uninstallation = match flow::uninstall(machine, &catalogue, &options.id) {
        Ok(uninstallation) => uninstallation,
        Err(reasons) if options.json => {
            write_uninstallation(output, None, &UninstallResult::Refused(&reasons))?;
            return Ok(Ok(exit_of(&reasons)));
        }
        Err(reasons) => {
            let why = error_styles.paint_label(Style::Failed, &not_uninstalled(&reasons));
            writeln!(errors, "{why}")?;
            return Ok(Ok(exit_of(&reasons)));
        }
    };
    if options.json {
        let confirmed = options.confirmed;
        return write_in_json(&uninstallation, confirmed, machine, session, output, errors).map(Ok);
    }
    let styles = Styles::new(session.terminal.is_some(), machine);
    let display = Display::new(session.terminal, machine);
    write_before(output, styles, &display, &uninstallation)?;
    let mut answers = Answers {
        uninstall: options.confirmed,
        ..Answers::default()
    };
    if !options.confirmed {
        let question = format!("Uninstall {}? [y/N]", titles(&uninstallation));
        write!(output, "\n{} ", styles.paint(Style::Question, &question))?;
        output.flush()?;
        answers.uninstall = is_yes(&read_answer(session.input)?);
    }
    let Some(request) = uninstallation.request(answers) else {
        writeln!(output, "\n{UNCHANGED}")?;
        return Ok(Ok(Exit::NothingApplied));
    };
    let copy = create_copy(machine, error_styles, uninstallation.needs_root(), errors)?;
    let copy_path = copy.as_ref().map(|copy| copy.path().to_owned());
    writeln!(output)?;
    output.flush()?;

    let mut followed = Followed::new(output);
    let (helper, executor) = (session.helper, session.executor);
    let ending = request.send(helper, machine, executor, copy, &mut |event| {
        followed.tell(event, |output, in_progress| match event {
            Event::StepStarted { id, .. } => {
                let title = format!("Uninstalling {}", title_of(&uninstallation, id));
                writeln!(output, "{}", styles.paint(Style::Entry, &title))
            }
            Event::StepFinished { id, outcome } => {
                let outcome = outcome_of(styles, &catalogue, id, outcome);
                writeln!(output, "   Result: {outcome}\n")
            }
            event => write_progress(output, styles, &catalogue, event, in_progress),
        });
    });
    let written = followed.written();
    // The exit code matters more than an output that cannot be written.
    let _ = written.and_then(|()| match &ending {
        Ending::Finished(report) => write_report(
            output,
            styles,
            &display,
            &catalogue,
            &uninstallation,
            report,
        ),
        other => {
            let why = without_report(other, &uninstallation);
            write_why(other, &why, error_styles, errors)
        }
    });
    if matches!(ending, Ending::Finished(_) | Ending::Interrupted) {
        let _ = write_logs(
            output,
            copy_path.as_deref(),
            uninstallation.needs_root(),
            "Log of this uninstallation",
        );
    }
    Ok(Ok(exit_after(&ending)))
}

/// Asks nothing: without `--yes`, nothing is uninstalled.
fn write_in_json(
    uninstallation: &Uninstallation,
    confirmed: bool,
    machine: &dyn Machine,
    session: Session,
    output: &mut dyn Write,
    errors: &mut dyn Write,
) -> io::Result<Exit> {
    let answers = Answers {
        uninstall: confirmed,
        ..Answers::default()
    };
    let Some(request) = uninstallation.request(answers) else {
        write_uninstallation(output, Some(uninstallation), &UninstallResult::ToConfirm)?;
        return Ok(Exit::NothingApplied);
    };
    let error_styles = Styles::new(session.errors_in_terminal, machine);
    let copy = create_copy(machine, error_styles, uninstallation.needs_root(), errors)?;
    let (helper, executor) = (session.helper, session.executor);
    let ending = request.send(helper, machine, executor, copy, &mut |_| {});
    // The exit code matters more than an output that cannot be written.
    let result = UninstallResult::Ended(&ending);
    let _ = write_uninstallation(output, Some(uninstallation), &result);
    Ok(exit_after(&ending))
}

/// An identifier that nothing can uninstall is a mistake in the command.
fn exit_of(reasons: &[RefusalReason]) -> Exit {
    let is_mistake = |reason: &RefusalReason| {
        matches!(
            reason,
            RefusalReason::List(Objection::Unknown { .. } | Objection::NotSoftware { .. })
        )
    };
    if reasons.iter().any(is_mistake) {
        Exit::WrongUsage
    } else {
        Exit::NothingApplied
    }
}

fn sentences(reasons: &[RefusalReason]) -> String {
    let reasons: Vec<_> = reasons.iter().map(refusal).collect();
    reasons.join("; ")
}

/// All that the user must know before the question.
fn write_before(
    output: &mut dyn Write,
    styles: Styles,
    display: &Display,
    uninstallation: &Uninstallation,
) -> io::Result<()> {
    let Uninstallation {
        software,
        kept,
        data,
        notices,
        ..
    } = uninstallation;
    for (index, leaving) in software.iter().enumerate() {
        let Leaving {
            software,
            uninstall,
        } = leaving;
        let title = styles.paint(Style::Entry, &software.title);
        let why = match index {
            0 => "",
            _ => ", which leaves with it",
        };
        writeln!(output, "{title} ({}){why}", software.id)?;
        Steps::from(*uninstall).write(output, display)?;
        if !uninstall.removes.is_empty() {
            let packages = format!(
                "Packages that leave, if they are there: {}. If any other one would leave too, \
                 nothing is done.",
                uninstall.removes.join(", ")
            );
            write_text(output, display, &packages)?;
        }
    }
    let stays = format!("What stays: {}.", self::kept(kept));
    write_text(output, display, &stays)?;
    write_data(output, display, data)?;
    let mut notices = notices.iter();
    notices.try_for_each(|notice| write_text(output, display, notice))
}

/// All that leaves, in the words of a sentence.
fn titles(uninstallation: &Uninstallation) -> String {
    let titles = uninstallation.software.iter();
    let titles: Vec<_> = titles.map(|one| one.software.title.as_str()).collect();
    titles.join(" and ")
}

fn title_of<'a>(uninstallation: &Uninstallation<'a>, id: &str) -> &'a str {
    let mut software = uninstallation.software.iter().map(|one| one.software);
    let found = software.find(|software| software.id == id);
    found.map_or("", |software| &software.title)
}

/// Where they are, one on each line.
fn write_data(output: &mut dyn Write, display: &Display, data: &[DataFound]) -> io::Result<()> {
    for DataFound { holds, path, bytes } in data {
        let size = bytes.map_or("size unknown".into(), size);
        let line = match path {
            Some(path) => format!("- {holds}, {size}: {}", printable(path)),
            None => format!("- perhaps {holds}: Pixodrome could not look for them"),
        };
        write_text(output, display, &line)?;
    }
    Ok(())
}

fn kept(kept: &[Kept]) -> String {
    let kept: Vec<_> = kept
        .iter()
        .map(|kept| match kept {
            Kept::Data => "your own files and settings",
            Kept::Libraries => "the other packages that came with it, such as libraries, even if nothing else needs them",
        })
        .collect();
    kept.join(", and ")
}

fn write_report(
    output: &mut dyn Write,
    styles: Styles,
    display: &Display,
    catalogue: &Catalogue,
    uninstallation: &Uninstallation,
    report: &Report,
) -> io::Result<()> {
    writeln!(output, "{}", styles.paint(Style::Heading, "Report:"))?;
    for step in &report.steps {
        let title = styles.paint(Style::Entry, title_of(uninstallation, &step.id));
        let outcome = outcome_of(styles, catalogue, &step.id, &step.outcome);
        writeln!(output, "- {title} ({}): {outcome}", step.id)?;
        match &step.outcome {
            Outcome::Failed { messages, .. } if !messages.is_empty() => {
                writeln!(output, "  Its last messages:")?;
                for message in messages {
                    writeln!(output, "   | {}", printable(message))?;
                }
            }
            _ => {}
        }
    }
    let mut steps = report.steps.iter();
    if steps.any(|step| step.outcome == Outcome::Uninstalled) {
        let kept = kept(&uninstallation.kept);
        writeln!(output, "  Still on this computer: {kept}.")?;
        write_data(output, display, &uninstallation.data)?;
        for notice in &uninstallation.notices {
            write_text(output, display, notice)?;
        }
    }
    Ok(())
}

/// As for an application, apart from what a failure means here.
fn outcome_of(styles: Styles, catalogue: &Catalogue, id: &str, outcome: &Outcome) -> String {
    let why = match outcome {
        Outcome::Failed { reason, .. } => match reason {
            FailureReason::UnexpectedRemoval { packages } => format!(
                "DNF was blocked, as other packages need it and would have left with it: {}",
                printable(&packages.join(", "))
            ),
            FailureReason::StillToDo => {
                "its commands succeeded, but it is still on this computer".into()
            }
            other => failure(other),
        },
        other => return styled_outcome(styles, catalogue, id, other),
    };
    styles.paint_label(Style::Failed, &format!("not uninstalled: {why}"))
}

/// Why nothing even asked for the password.
fn not_uninstalled(reasons: &[RefusalReason]) -> String {
    format!("Not uninstalled: {}. {UNCHANGED}", sentences(reasons))
}

/// Why there is no report.
fn without_report(ending: &Ending, uninstallation: &Uninstallation) -> String {
    let title = titles(uninstallation);
    // What only the session removes is judged here, before the password.
    let mut uninstalls = uninstallation.software.iter().map(|one| one.uninstall);
    let is_all_for_root = uninstalls.all(|uninstall| uninstall.commands.is_some());
    match ending {
        Ending::Refused(reasons) if !is_all_for_root => not_uninstalled(reasons),
        Ending::Refused(reasons) => format!(
            "The administrator program refused to uninstall {title}: {}. {UNCHANGED}",
            sentences(reasons)
        ),
        Ending::Interrupted => format!(
            "The administrator program ended without a report: {title} may be only partly \
             uninstalled. Run this command again to see whether it is still there."
        ),
        other => no_report(other, UNCHANGED),
    }
}
