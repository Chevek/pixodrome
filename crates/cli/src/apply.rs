//! `pixodrome-cli apply`, after the plan: the confirmation, the progress and the
//! report.

use std::io::{self, BufRead, Write};
use std::path::Path;

use pixodrome_application::flow::{
    self, Answers, ApplyAuthorisation, AuthorisationRefusal, CodeAdvice, During, End, EndInputs,
    LostCode, NextPass, NextPassStart, Question, Remaining, RestartRefusal, RestartRequest,
};
use pixodrome_application::session::{self, Ending, LogCopy};
use pixodrome_application::transaction::{
    Package, RemovalCause, Removed, Transaction, UpdateChange,
};
use pixodrome_application::{
    DriverBuild, Event, FailureReason, GivenFiles, InSession, LOGS, MokRequest, Outcome,
    RefusalReason, Report, Secret,
};
use pixodrome_engine::{
    Afterwards, Analysis, Brand, Catalogue, Choices, Desktop, Machine, Objection, Plan,
    TakesEffect, Warning,
};

use crate::background_build;
use crate::driver_module::write_rest;
use crate::end_of_life;
use crate::flatpaks::Flatpaks;
use crate::follow::{Followed, write_why};
use crate::license;
use crate::preliminaries::{self, Reached, follow};
use crate::remote;
use crate::restart;
use crate::resume;
use crate::scheduled::write_scheduled_meanwhile;
use crate::style::{Style, Styles};
use crate::text::{
    additions, are, desktop, detection_names, key_of, not_known, not_yet, parts_missing,
    starts_with, undetermined_reason, version_too_recent, warning,
};
use crate::wrap::TO_COPY;
use crate::{Exit, Session};

/// What the user is about to apply, and where.
pub struct Situation<'a> {
    pub plan: &'a Plan<'a>,
    /// Those that the plan follows.
    pub choices: &'a Choices,
    /// The software of the plan that only comes for its update, and that the user did not ask for.
    pub offered: &'a [String],
    pub catalogue: &'a Catalogue,
    pub analysis: &'a Analysis,
    /// Whether they were saved before a restart.
    pub is_resumed: bool,
    /// The one of the plan. Not always the one that restarts the computer: see `restart.rs`.
    pub desktop: Option<Desktop>,
    /// Whose firmware menus this computer has, if they are known.
    pub brand: Option<Brand>,
    pub machine: &'a dyn Machine,
    /// Those of the standard output.
    pub styles: Styles,
    pub error_styles: Styles,
    /// Whether the plan only prepares the computer for Secure Boot, off for now.
    pub before_secure_boot: bool,
    /// What only comes with Secure Boot, once this plan is applied. Often empty.
    pub later: &'a [String],
}

impl Situation<'_> {
    /// The title of a modification or a leftover of the catalogue.
    pub fn title<'a>(&'a self, id: &'a str) -> &'a str {
        title(self.catalogue, id)
    }

    /// All that the user expects of Pixodrome: this plan, then what comes later.
    pub fn ids_to_run(&self) -> Vec<String> {
        let ids = self.plan.ids_to_run();
        let ids = ids.iter().map(|id| id.to_string());
        ids.chain(self.later.iter().cloned()).collect()
    }
}

pub fn confirm_and_apply(
    situation: &Situation,
    confirmed: bool,
    mut session: Session,
    output: &mut dyn Write,
    errors: &mut dyn Write,
) -> io::Result<Exit> {
    let mut preliminaries = preliminaries::start(situation, confirmed);
    let reached = follow(
        &mut preliminaries,
        situation,
        confirmed,
        &mut session,
        output,
        errors,
    )?;
    match reached {
        Reached::Ready => {}
        Reached::NothingToApply => {
            let situation = &Situation {
                plan: preliminaries.plan(),
                ..*situation
            };
            return nothing_to_apply(situation, session, output);
        }
        Reached::Ends(exit) => return Ok(exit),
    }
    let unchanged = Flatpaks::of(&preliminaries).nothing_was("changed");
    let authorisation = match preliminaries.authorise() {
        Ok(authorisation) => authorisation,
        Err(refusal) => {
            write_not_authorised(situation, refusal, confirmed, &unchanged, output)?;
            return Ok(Exit::NothingApplied);
        }
    };
    let situation = &Situation {
        plan: authorisation.plan(),
        ..*situation
    };
    show_application(
        situation,
        Launch::Authorised(authorisation),
        &unchanged,
        session,
        output,
        errors,
        |report, code, session, output| {
            write_rest(situation, output)?;
            finish(situation, Some(report), code, session, output)
        },
    )
}

fn write_not_authorised(
    situation: &Situation,
    refusal: AuthorisationRefusal,
    confirmed: bool,
    unchanged: &str,
    output: &mut dyn Write,
) -> io::Result<()> {
    match refusal {
        AuthorisationRefusal::UpdateScheduled(scheduled) => {
            write_scheduled_meanwhile(situation, scheduled, confirmed, unchanged, output)
        }
        // Never once the last step is reached.
        AuthorisationRefusal::NothingToApply
        | AuthorisationRefusal::UpdatesNotSettled
        | AuthorisationRefusal::NotAgreed
        | AuthorisationRefusal::OtherList => writeln!(output, "\n{unchanged}"),
    }
}

fn nothing_to_apply(
    situation: &Situation,
    session: Session,
    output: &mut dyn Write,
) -> io::Result<Exit> {
    let nothing = situation.styles.paint(Style::Done, "Nothing to apply.");
    writeln!(output, "\n{nothing}")?;
    // A key set aside, or a restart, may be all that remains.
    finish(situation, None, None, session, output)?;
    Ok(Exit::Success)
}

/// What starts the application.
enum Launch<'a> {
    Authorised(ApplyAuthorisation<'a>),
    /// Only for what Secure Boot needs, which has no authorisation yet: the files that the user gave.
    WithoutAuthorisation(GivenFiles),
}

impl Launch<'_> {
    fn needs_root(&self, plan: &Plan) -> bool {
        match self {
            Self::Authorised(authorisation) => authorisation.needs_root(),
            Self::WithoutAuthorisation(files) => flow::still_needs_root(plan, files),
        }
    }

    /// What was prepared from a file is gone once it has ended, before a restart can be proposed.
    fn start(
        self,
        situation: &Situation,
        session: &Session,
        copy: Option<LogCopy>,
        on_event: &mut dyn FnMut(&Event),
    ) -> Ending {
        let (helper, executor) = (session.helper, session.executor);
        let files = match self {
            Self::Authorised(authorisation) => {
                return authorisation.send(helper, executor, copy, on_event);
            }
            Self::WithoutAuthorisation(files) => files,
        };
        let plan = situation.plan;
        let in_session = InSession {
            steps: plan.steps_to_run(),
            modifications: &situation.catalogue.modifications,
            machine: situation.machine,
            executor,
            left_out: flow::left_out(plan, &files),
            files,
        };
        session::apply(helper, &plan.ids_to_run(), copy, &in_session, on_event)
    }
}

/// Applies what Secure Boot needs, which the user has confirmed: see [`show_application`].
pub fn run_application(
    situation: &Situation,
    files: GivenFiles,
    unchanged: &str,
    session: Session,
    output: &mut dyn Write,
    errors: &mut dyn Write,
    then: impl FnOnce(&Report, Option<&Secret>, Session, &mut dyn Write) -> io::Result<()>,
) -> io::Result<Exit> {
    let launch = Launch::WithoutAuthorisation(files);
    show_application(situation, launch, unchanged, session, output, errors, then)
}

/// Applies the plan, then shows the report and the logs. `then` comes last, if there is a report:
/// nothing can be read after a restart. `unchanged` says what is true if the application does not
/// start.
fn show_application(
    situation: &Situation,
    launch: Launch,
    unchanged: &str,
    session: Session,
    output: &mut dyn Write,
    errors: &mut dyn Write,
    then: impl FnOnce(&Report, Option<&Secret>, Session, &mut dyn Write) -> io::Result<()>,
) -> io::Result<Exit> {
    let (plan, styles) = (situation.plan, situation.styles);
    let needs_root = launch.needs_root(plan);
    let copy = create_copy(
        situation.machine,
        situation.error_styles,
        needs_root,
        errors,
    )?;
    let copy_path = copy.as_ref().map(|copy| copy.path().to_owned());
    writeln!(output)?;
    output.flush()?;

    let (mut followed, mut mok_code) = (Followed::new(output), None);
    let ending = launch.start(situation, &session, copy, &mut |event| {
        if let Event::MokCode { code } = event {
            mok_code = Some(code.clone());
        }
        followed.tell(event, |output, in_progress| {
            write_progress(output, styles, situation.catalogue, event, in_progress)
        });
    });
    let written = followed.written();
    let exit = exit_after(&ending);
    // The exit code matters more than an output that cannot be written.
    let _ = written.and_then(|()| match &ending {
        Ending::Finished(report) => write_report(output, styles, situation.catalogue, report),
        other => {
            let why = no_report(other, unchanged);
            write_why(other, &why, situation.error_styles, errors)
        }
    });
    if matches!(ending, Ending::Finished(_) | Ending::Interrupted) {
        let told = write_logs(
            output,
            copy_path.as_deref(),
            needs_root,
            "Log of this application",
        );
        let _ = told.and_then(|()| match (&ending, &mok_code) {
            (Ending::Finished(report), code) => then(report, code.as_ref(), session, output),
            (_, code) => match CodeAdvice::without_report(code.is_some()) {
                Some(advice) => write_code_advice(output, styles, plan, code.as_ref(), &advice),
                None => Ok(()),
            },
        });
    }
    Ok(exit)
}

pub fn exit_after(ending: &Ending) -> Exit {
    match ending {
        Ending::Finished(report) if report.is_complete() => Exit::Success,
        Ending::Finished(_) | Ending::Interrupted => Exit::Incomplete,
        Ending::Refused(_) | Ending::Dismissed | Ending::NotAuthorised | Ending::NotLaunched(_) => {
            Exit::NothingApplied
        }
    }
}

/// Says if it is impossible: to call before the password, which can still be refused. Root has its
/// own log of what it does, if it `has_root` commands to run.
pub fn create_copy(
    machine: &dyn Machine,
    error_styles: Styles,
    has_root: bool,
    errors: &mut dyn Write,
) -> io::Result<Option<LogCopy>> {
    let error = match LogCopy::create(machine) {
        Ok(copy) => return Ok(Some(copy)),
        Err(error) => error,
    };
    let warning = if has_root {
        format!(
            "Your copy of the log cannot be written: {error}. Only an administrator will be able \
             to read the log."
        )
    } else {
        format!("The log cannot be written: {error}. There will be none.")
    };
    let warning = error_styles.paint_label(Style::Warning, &warning);
    writeln!(errors, "{warning}")?;
    Ok(None)
}

/// Where to find what was run. A log says more than the report: it helps to
/// understand a failure, or to ask for help. `what` says of what it is, and `has_root` whether root
/// has its own.
pub fn write_logs(
    output: &mut dyn Write,
    copy: Option<&Path>,
    has_root: bool,
    what: &str,
) -> io::Result<()> {
    if copy.is_none() && !has_root {
        return Ok(());
    }
    writeln!(output)?;
    if let Some(path) = copy {
        writeln!(output, "{what}: {}", path.display())?;
    }
    if !has_root {
        return Ok(());
    }
    writeln!(
        output,
        "Log with the commands, for an administrator: the last file of {LOGS}"
    )
}

pub fn counted(count: usize) -> String {
    let plural = if count == 1 { "" } else { "s" };
    format!("{count} change{plural}")
}

/// The title of a modification or a leftover of the catalogue.
fn title<'a>(catalogue: &'a Catalogue, id: &'a str) -> &'a str {
    let modifications = catalogue.modifications.iter().map(|m| (&m.id, &m.title));
    let leftovers = catalogue.leftovers.iter().map(|l| (&l.id, &l.title));
    let mut known = modifications.chain(leftovers);
    let found = known.find(|(found, _)| *found == id);
    found.map_or(id, |(_, title)| title)
}

/// `in_progress` is the step whose commands are running.
pub fn write_progress(
    output: &mut dyn Write,
    styles: Styles,
    catalogue: &Catalogue,
    event: &Event,
    in_progress: Option<&str>,
) -> io::Result<()> {
    match event {
        Event::SessionNotLeft { detail } => {
            write_session_not_left(output, styles, detail, "Until the report")
        }
        Event::SleepNotBlocked { detail } => writeln!(
            output,
            "{}: the system did not let Pixodrome block sleep and shutdown ({}).\n\
             Until the report, do not put this computer to sleep, turn it off or close its lid.\n",
            styles.paint(Style::Warning, "Warning"),
            printable(detail)
        ),
        Event::StopRequested => match in_progress {
            Some(id) => writeln!(
                output,
                "\n{}: {} is being finished, and nothing else will start. Do not turn \
                 off this computer before the report.",
                styles.paint(Style::Warning, "Stopping"),
                title(catalogue, id)
            ),
            None => writeln!(
                output,
                "\n{}: nothing else will start.",
                styles.paint(Style::Warning, "Stopping")
            ),
        },
        Event::StepStarted {
            id,
            position,
            total,
        } => {
            let left = total.saturating_sub(*position);
            let title = format!("[{position}/{total}] {}", title(catalogue, id));
            let title = styles.paint(Style::Entry, &title);
            writeln!(output, "{title} ({left} left after it)")
        }
        Event::Output { line, .. } => writeln!(output, "   | {}", printable(line)),
        Event::Transaction { transaction, .. } => write_transaction(output, styles, transaction),
        Event::StepFinished { id, outcome } => {
            let outcome = styled_outcome(styles, catalogue, id, outcome);
            writeln!(output, "   Result: {outcome}\n")
        }
        Event::SessionStepStarted { id } => {
            let title = format!("In your session: {}", title(catalogue, id));
            writeln!(output, "{}", styles.paint(Style::Entry, &title))
        }
        Event::WaitingForBuild => writeln!(
            output,
            "{} This can take several minutes: do not restart the computer.\n",
            styles.paint(
                Style::Warning,
                "Waiting for a driver that is still being built in the background."
            )
        ),
        Event::MokCode { code } => writeln!(
            output,
            "   {}: {}\n   \
             A blue screen in English will ask for it at the next start. It only has lowercase \
             letters.",
            styles.paint(Style::Action, "Write down this code, or take a photo of it"),
            styles.paint(Style::Code, code.reveal())
        ),
        Event::RestartNotRemembered => writeln!(
            output,
            "   {}: if you refuse it at the end, nothing will recall it.",
            styles.paint(
                Style::Warning,
                "Pixodrome cannot remember that a restart is expected"
            )
        ),
        Event::LogIncomplete => writeln!(
            output,
            "   {}: it will be incomplete.",
            styles.paint(Style::Warning, "A log cannot be written any more")
        ),
        // The report and the refusal come after, whole.
        Event::Started { .. } | Event::Refused { .. } | Event::Report(_) | Event::Unknown => Ok(()),
        // Those of the preliminary update alone.
        Event::UpdateStarted { .. }
        | Event::UpdatePhase { .. }
        | Event::FlatpaksNotUpdated { .. }
        | Event::ModuleBuild { .. }
        | Event::UpdateReady
        | Event::UpdateChanged
        | Event::ModuleNotBuilt { .. }
        | Event::HeldBack(_)
        | Event::UpdateReport(_) => Ok(()),
    }
}

/// `until` begins the advice: how long the end of the session would end the root helper too.
pub fn write_session_not_left(
    output: &mut dyn Write,
    styles: Styles,
    detail: &str,
    until: &str,
) -> io::Result<()> {
    writeln!(
        output,
        "{}: the system did not let Pixodrome run apart from your session ({}).\n\
         {until}, do not log out and do not close this session.\n",
        styles.paint(Style::Warning, "Warning"),
        printable(detail)
    )
}

/// What DNF is about to do: the removals, then the installations, then the updates,
/// each with a word and a symbol.
pub fn write_transaction(
    output: &mut dyn Write,
    styles: Styles,
    transaction: &Transaction,
) -> io::Result<()> {
    let Transaction {
        removed,
        installed,
        updated,
        unexpected,
        // The question that follows shows them.
        to_confirm: _,
    } = transaction;
    writeln!(output, "   DNF transaction:")?;
    write_removed(output, styles, removed, unexpected)?;
    for package in installed {
        let line = format!("+ install {} {}", full_name(package), package.version);
        writeln!(output, "   {}", printable(&line))?;
    }
    for updated in updated {
        let word = match &updated.change {
            UpdateChange::Upgrade => "^ update",
            UpdateChange::Downgrade => "v downgrade",
            UpdateChange::Reinstall => "= reinstall",
            UpdateChange::Other(code) => &format!("{}:", not_known("? change of a kind", code)),
        };
        let package = &updated.package;
        let from = match &updated.from {
            Some(from) if *from != package.version => format!("{from} -> "),
            _ => String::new(),
        };
        let line = format!("{word} {} {from}{}", full_name(package), package.version);
        writeln!(output, "   {}", printable(&line))?;
    }
    if !unexpected.is_empty() {
        let names = printable(&unexpected.join(", "));
        let blocked = styles.paint(Style::Failed, "! blocked, nothing of it is done");
        writeln!(output, "   {blocked}: {names}")?;
    }
    Ok(())
}

/// The packages that leave, one per line, with a word and a sign for each.
pub fn write_removed(
    output: &mut dyn Write,
    styles: Styles,
    removed: &[Removed],
    unexpected: &[String],
) -> io::Result<()> {
    for removed in removed {
        let package = &removed.package;
        let blocked = unexpected.contains(&package.name);
        let style = if blocked {
            Style::Failed
        } else {
            Style::Warning
        };
        let why = match &removed.cause {
            _ if blocked => &format!(" {}", styles.paint(style, "(NOT EXPECTED)")),
            RemovalCause::Removed => "",
            RemovalCause::Replaced => " (another package takes its place)",
            RemovalCause::OldKernel => " (old kernel)",
            RemovalCause::Other(code) => &format!(", {}", not_known("for a reason", code)),
        };
        let remove = styles.paint(style, "- remove");
        let line = printable(&format!("{} {}", full_name(package), package.version));
        writeln!(output, "   {remove} {line}{why}")?;
    }
    Ok(())
}

fn full_name(package: &Package) -> String {
    format!("{}.{}", package.name, package.arch)
}

/// What the terminal can show of a line that a command wrote for itself: the last
/// state of a progress bar, without the characters that command the terminal.
pub fn printable(line: &str) -> String {
    let last = line.rsplit('\r').next().unwrap_or(line);
    let mut parts = last.split('\x1b');
    let mut text = parts.next().unwrap_or_default().to_owned();
    text.extend(parts.map(|part| &part[sequence_length(part)..]));
    text.retain(|c| c == '\t' || !c.is_control());
    text
}

/// The length of the rest of an escape sequence, such as the `[1;34m` of a color:
/// without its first character, the terminal would show it. Zero if it does not end
/// there, to hide no text.
fn sequence_length(after_escape: &str) -> usize {
    let parameters = |from: usize, last: char| {
        let rest = &after_escape[from..];
        let end = rest.find(|c| !(' '..=last).contains(&c))?;
        let ends = matches!(rest[end..].chars().next(), Some('0'..='~'));
        ends.then_some(from + end + 1)
    };
    match after_escape.chars().next() {
        Some('[') => parameters(1, '?'),
        // The title of the window, or a link.
        Some(']') => after_escape.find('\x07').map(|end| end + 1),
        Some(' '..='/') => parameters(0, '/'),
        _ => None,
    }
    .unwrap_or(0)
}

fn write_report(
    output: &mut dyn Write,
    styles: Styles,
    catalogue: &Catalogue,
    report: &Report,
) -> io::Result<()> {
    writeln!(output, "{}", styles.paint(Style::Heading, "Report:"))?;
    for step in &report.steps {
        let title = styles.paint(Style::Entry, title(catalogue, &step.id));
        let outcome = styled_outcome(styles, catalogue, &step.id, &step.outcome);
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
    if !report.confirms_every_step() {
        writeln!(
            output,
            "\n{} Run this command again to see what remains.",
            styles.paint(Style::Warning, "Not everything is applied.")
        )?;
    }
    Ok(())
}

/// The last part: what waits, what to do in the firmware, then the proposal to
/// restart. The user must know all that a restart needs before the question.
pub fn finish(
    situation: &Situation,
    report: Option<&Report>,
    mok_code: Option<&Secret>,
    session: Session,
    output: &mut dyn Write,
) -> io::Result<()> {
    let styles = situation.styles;
    let inputs = EndInputs {
        plan: situation.plan,
        report,
        choices: situation.choices,
        catalogue: situation.catalogue,
        is_resumed: situation.is_resumed,
        before_secure_boot: situation.before_secure_boot,
    };
    let end = End::new(situation.machine, &inputs);
    for remaining in &end.remaining {
        write_remaining(output, situation, mok_code, remaining)?;
    }
    let mut answers = Answers::default();
    for question in &end.questions {
        let is_yes = match question {
            Question::CodeIsNoted => {
                answers.code_is_noted = confirm_code(mok_code, session.input, output, styles)?;
                answers.code_is_noted
            }
            Question::IsInFront => {
                answers.is_in_front = remote::confirm_presence(session.input, output, styles)?;
                answers.is_in_front
            }
            Question::Restart(during) => {
                answers.restart = confirm_restart(situation, *during, session.input, output)?;
                answers.restart
            }
        };
        if !is_yes {
            break;
        }
    }
    match end.restart_request(answers) {
        Ok(request) => restart::restart(situation, session.restarter, request, output),
        Err(RestartRefusal::NotProposed) => Ok(()),
        Err(RestartRefusal::CodeNotNoted) => write_code_not_noted(output, styles, mok_code),
        Err(RestartRefusal::NobodyInFront) => remote::write_nobody_in_front(output),
        Err(RestartRefusal::NotAgreed) => write_not_restarted(output),
    }
}

/// `mok_code` is that of this application.
fn write_remaining(
    output: &mut dyn Write,
    situation: &Situation,
    mok_code: Option<&Secret>,
    remaining: &Remaining,
) -> io::Result<()> {
    let (styles, plan) = (situation.styles, situation.plan);
    let warning = |about: &Warning| warning(about, situation.desktop);
    let step = styles.paint(Style::Action, "Remaining step");
    let told = match remaining {
        Remaining::ChoicesNotForgotten { reason } => {
            return resume::write_not_forgotten(output, styles, reason);
        }
        Remaining::FirmwareOnSite => return remote::write_firmware(output, styles),
        Remaining::DriverBuild(build) => return write_driver_build(output, styles, build),
        Remaining::DriverNotBuilt { kernels } => {
            return background_build::write_not_built(styles, kernels, output);
        }
        Remaining::Choices(outcome) => return resume::write_outcome(outcome, styles, output),
        Remaining::MokCode(advice) => {
            return write_code_advice(output, styles, plan, mok_code, advice);
        }
        // The user pastes this line: nothing is added to it, not even a color.
        Remaining::Afterwards { told, .. } => {
            let Afterwards { explanation, line } = told;
            return writeln!(output, "\n{explanation}\n\n{TO_COPY}{line}");
        }
        Remaining::AppliedNotice { says, .. } => printable(says),
        Remaining::KernelChoiceNotSaved { reason } => {
            let warning = format!(
                "Your choice of the default kernel cannot be saved: {reason}. The next plan may \
                 change it: add this choice again then."
            );
            styles.paint_label(Style::Warning, &warning)
        }
        Remaining::RestartExpected { ids } => {
            let waiting = ids.join(", ");
            let expected = format!("Restart expected: it is still needed for {waiting}.");
            styles.paint_label(Style::Action, &expected)
        }
        Remaining::NotReadyForSecureBoot(not_ready) => {
            styles.paint_label(Style::Warning, &format!("{}.", warning(not_ready)))
        }
        Remaining::FinishBeforeSecureBoot => format!(
            "{}: first run this command again, until what is above is finished.",
            styles.paint(
                Style::Warning,
                "Secure Boot is still off. Do not turn it back on yet"
            )
        ),
        Remaining::RestartBeforeSecureBoot => format!(
            "{step}: restart normally, then run Pixodrome again. The firmware is in Setup Mode: \
             do not restore the factory keys before Pixodrome says that this computer is ready."
        ),
        Remaining::TurnSecureBootBackOn(later) | Remaining::EacEntryLater(later) => {
            format!("{step}: {}.", warning(later))
        }
        Remaining::NextPass(next) => format!("{step}: {}.", next_pass(next)),
        Remaining::Kernel(about) => {
            let reminder = format!("Remember: {}.", warning(about));
            styles.paint_label(Style::Warning, &reminder)
        }
        Remaining::Unfinished { ids } => {
            let not_yet = not_yet(&ids.join(", "));
            format!("{}.", styles.paint_label(Style::Warning, &not_yet))
        }
        Remaining::NewSession { ids } => format!(
            "{}: {}.",
            styles.paint(Style::Action, "Log out, then in again, to use"),
            ids.join(", ")
        ),
    };
    writeln!(output, "\n{told}")
}

/// How to come to what waits for the local key.
fn next_pass(next: &NextPass) -> String {
    let NextPass {
        key,
        waiting,
        kept,
        starts_on,
        start,
    } = next;
    let (are, waiting) = (are(waiting), waiting.join(", "));
    let stays = if kept.is_empty() {
        starts_with(*starts_on)
            .unwrap_or("nothing else changes")
            .into()
    } else {
        format!("nothing replaces {}", kept.join(", "))
    };
    match start {
        NextPassStart::AfterMokScreen => format!(
            "restart, and confirm the key on the blue screen. Then run this command again with the \
             same options: only then does Pixodrome apply {waiting}. Until then, {stays}, \
             even if you miss that screen"
        ),
        NextPassStart::Now => format!(
            "Secure Boot accepts {}. Run this command again now, with the same options, to apply \
             {waiting}. No restart is needed for that",
            key_of(key)
        ),
        NextPassStart::OnceKeyIsAskedFor => format!(
            "{waiting} {are} still to come: {key} has to be done first. Until then, {stays}. Run \
             this command again with the same options"
        ),
    }
}

pub fn write_driver_build(
    output: &mut dyn Write,
    styles: Styles,
    build: &DriverBuild,
) -> io::Result<()> {
    let state = match build {
        DriverBuild::Unfinished => "may still be in progress in the background",
        DriverBuild::Failed => "failed",
        DriverBuild::Other(code) => &not_known("is in a state", code),
    };
    writeln!(
        output,
        "\n{}: the build of a driver for this computer {state}, and the display may not work \
         without it. To follow it: systemctl status 'akmods@*'",
        styles.paint(Style::Warning, "Do not restart yet")
    )
}

pub fn write_code_advice(
    output: &mut dyn Write,
    styles: Styles,
    plan: &Plan,
    code: Option<&Secret>,
    advice: &CodeAdvice,
) -> io::Result<()> {
    match (advice, code) {
        (CodeAdvice::WriteDown { requests, if_lost }, code) => {
            write_mok_screen(output, styles, plan, code, requests, *if_lost)
        }
        (CodeAdvice::Find { requests, if_lost }, _) => {
            write_mok_screen(output, styles, plan, None, requests, *if_lost)
        }
        (CodeAdvice::Forget, Some(code)) => writeln!(
            output,
            "\nForget the code {}: no request was recorded for the blue screen, which will \
             not ask for it.",
            styles.paint(Style::Code, code.reveal())
        ),
        // The user has seen none.
        (CodeAdvice::Forget, None) => Ok(()),
        (CodeAdvice::AskAgain { is_earlier: false }, Some(code)) => {
            write_uncertain_code(output, styles, plan, code)
        }
        (CodeAdvice::LeaveScreen, _) => writeln!(
            output,
            "\n{}, choose \"Continue boot\": it would ask for a code that nobody can be sure of. \
             Nothing needs that key while Secure Boot is off, and Pixodrome asks for it again, with \
             a new code, once it is needed.",
            styles.paint(
                Style::Action,
                "If a blue screen in English comes at the next start"
            )
        ),
        (CodeAdvice::AskAgain { .. }, _) => writeln!(
            output,
            "\n{}: run this command again with {}. It cancels the \
             requests that may wait for the blue screen, and gives a new code. Without the right \
             code on that screen, choose \"Continue boot\": the requests are then lost.",
            styles.paint(Style::Action, "Before restarting"),
            options_again(plan, "the options that you used then")
        ),
    }
}

/// The code again, and what to do at the next start, when Pixodrome is no longer
/// there to say it. `None` for the code of an earlier application, kept nowhere.
fn write_mok_screen(
    output: &mut dyn Write,
    styles: Styles,
    plan: &Plan,
    code: Option<&Secret>,
    requests: &[MokRequest],
    if_lost: LostCode,
) -> io::Result<()> {
    const TYPING: &str = "It only has lowercase letters: l is the letter L. Type it without Shift \
         nor Caps Lock, then press Enter. Nothing appears while you type. With a Dvorak, bépo or \
         Turkish F keyboard, press the keys where a US keyboard has these letters.";
    match code {
        Some(code) => writeln!(
            output,
            "\n{}:\n\n    {}\n\n\
             Write it down or take a photo of it now, with the steps below: Pixodrome keeps it \
             nowhere. {TYPING}",
            styles.paint(
                Style::Action,
                "At the next start, a blue screen in English will ask for this code"
            ),
            styles.paint(Style::Code, code.reveal())
        )?,
        None => writeln!(
            output,
            "\n{}: the last one, if it gave several. Pixodrome has not kept it. {TYPING}",
            styles.paint(
                Style::Action,
                "At the next start, a blue screen in English will ask for the code that \
                 Pixodrome gave you"
            )
        )?,
    }
    writeln!(output, "\nOn that screen, in this order:")?;
    let mut steps = Vec::new();
    for (index, request) in requests.iter().enumerate() {
        let name = match request {
            MokRequest::Enroll => "Enroll MOK",
            MokRequest::Delete => "Delete MOK",
            MokRequest::Other(code) => {
                let request = not_known("That screen has a request", code);
                steps.push(format!(
                    "{request}. Look for it in the menu, and type the same code."
                ));
                continue;
            }
        };
        steps.push(if index == 0 {
            format!("Choose \"{name}\", \"Continue\", \"Yes\", then type the code.")
        } else {
            format!(
                "The menu comes back with \"Reboot\" selected: do not press Enter on it. Go down \
                 to \"{name}\", then \"Continue\", \"Yes\", and type the same code."
            )
        });
    }
    steps.push("Only then, choose \"Reboot\".".into());
    write_numbered(output, styles, &steps)?;
    writeln!(
        output,
        "If a countdown is shown first, press a key before its end. A request that you do not \
         confirm there is lost."
    )?;
    match if_lost {
        LostCode::AskedAgain => {
            let options = match code {
                Some(_) => "the same options",
                None => "the options that you used then",
            };
            let options = options_again(plan, options);
            writeln!(
                output,
                "If you lose the code before restarting, run this command again with {options}: it \
             cancels these requests and makes them again with a new code."
            )
        }
        LostCode::KeyLater => writeln!(
            output,
            "If you lose the code, choose \"Continue boot\" on that screen: the driver works \
             without its key while Secure Boot is off. Once Secure Boot is on, run this command \
             again to ask for the key with a new code."
        ),
        LostCode::KeyBeforeSecureBoot => writeln!(
            output,
            "If you lose the code, choose \"Continue boot\" on that screen: the driver works \
             without its key while Secure Boot is off. Then run this command again and answer c \
             again: it asks for the key with a new code, before anything else."
        ),
    }
}

/// Steps that the user follows in this order.
pub fn write_numbered(output: &mut dyn Write, styles: Styles, steps: &[String]) -> io::Result<()> {
    for (index, step) in steps.iter().enumerate() {
        let number = styles.paint(Style::Action, &format!("{}.", index + 1));
        writeln!(output, "  {number} {step}")?;
    }
    Ok(())
}

/// When the blue screen may ask for the code of an earlier application.
fn write_uncertain_code(
    output: &mut dyn Write,
    styles: Styles,
    plan: &Plan,
    code: &Secret,
) -> io::Result<()> {
    let again = options_again(plan, "the same options");
    writeln!(
        output,
        "\n{}: it cancels the \
         requests that may wait for the blue screen, and gives a new code. If you restart first \
         and that screen comes, it may ask for the code {}, or for the one of an earlier \
         application. Without the right one, choose \"Continue boot\": the requests are then lost.",
        styles.paint(
            Style::Action,
            &format!("Before restarting, run this command again with {again}")
        ),
        styles.paint(Style::Code, code.reveal())
    )
}

/// The options that make the requests of the MOK screen again. The user may have answered a
/// question instead of using them, and it is not asked before the restart.
fn options_again(plan: &Plan, options: &str) -> String {
    let add = plan.warnings.iter().find_map(|warning| match warning {
        Warning::EacEntryLater { add, .. } => Some(add),
        _ => None,
    });
    match add {
        Some(add) => format!("{options}, including {}", additions(add)),
        None => options.into(),
    }
}

/// Whether the user has the code: without it, the restart would lose the
/// requests. Asked even with `--yes`. `None` for that of an earlier application.
pub fn confirm_code(
    code: Option<&Secret>,
    input: &mut dyn BufRead,
    output: &mut dyn Write,
    styles: Styles,
) -> io::Result<bool> {
    let question = match code {
        Some(_) => "Have you written down or photographed this code? [y/N]",
        None => "Do you still have this code? [y/N]",
    };
    write!(output, "\n{} ", styles.paint(Style::Question, question))?;
    output.flush()?;
    Ok(is_yes(&read_answer(input)?))
}

pub fn write_code_not_noted(
    output: &mut dyn Write,
    styles: Styles,
    code: Option<&Secret>,
) -> io::Result<()> {
    match code {
        Some(code) => writeln!(
            output,
            "\nNot restarted. {}: {}",
            styles.paint(
                Style::Action,
                "Write down the code before you restart the computer"
            ),
            styles.paint(Style::Code, code.reveal())
        ),
        None => writeln!(
            output,
            "\nNot restarted. Without the code, follow the advice above first."
        ),
    }
}

/// An empty one if nobody can answer.
pub fn read_answer(input: &mut dyn BufRead) -> io::Result<String> {
    Ok(read_line(input)?.to_lowercase())
}

/// The same as it was typed.
pub fn read_line(input: &mut dyn BufRead) -> io::Result<String> {
    let mut answer = String::new();
    input.read_line(&mut answer)?;
    Ok(answer.trim().to_owned())
}

pub fn is_yes(answer: &str) -> bool {
    ["y", "yes"].contains(&answer)
}

/// The restart that a command proposes by itself, not at the end of an application.
pub fn propose_restart(
    situation: &Situation,
    request: &RestartRequest,
    session: Session,
    output: &mut dyn Write,
) -> io::Result<()> {
    if !confirm_restart(situation, request.during, session.input, output)? {
        return write_not_restarted(output);
    }
    restart::restart(situation, session.restarter, request, output)
}

/// Asks, even with `--yes`: that only answers the question before the application.
fn confirm_restart(
    situation: &Situation,
    during: During,
    input: &mut dyn BufRead,
    output: &mut dyn Write,
) -> io::Result<bool> {
    let styles = situation.styles;
    let closing = restart::closing(situation.machine);
    let (question, effect) = match during {
        During::Nothing | During::InstallsUpdates { .. } => (
            "Restart now?",
            "restart normally, without opening the firmware settings",
        ),
        During::OpensFirmware => (
            "Restart now into the firmware settings?",
            "restart into the firmware settings, for what is above",
        ),
    };
    let question = styles.paint(Style::Question, question);
    let prompt = styles.paint(Style::Question, "Your answer [y/N]:");
    write!(
        output,
        "\nSave your work before restarting{closing}.\n{question}\n  y: {effect}\n  n, or Enter: do not \
         restart now\n{prompt} "
    )?;
    output.flush()?;
    Ok(is_yes(&read_answer(input)?))
}

fn write_not_restarted(output: &mut dyn Write) -> io::Result<()> {
    writeln!(output, "\nNot restarted: do it when you are ready.")
}

/// Its first words tell the outcome, and the rest explains it.
pub fn styled_outcome(
    styles: Styles,
    catalogue: &Catalogue,
    id: &str,
    outcome: &Outcome,
) -> String {
    let style = match outcome {
        Outcome::Applied | Outcome::Uninstalled | Outcome::AlreadyDone => Style::Done,
        Outcome::AwaitingRestart | Outcome::SessionPending | Outcome::NotStarted => Style::ToDo,
        Outcome::Unconfirmed { .. } | Outcome::Other(_) => Style::Undetermined,
        Outcome::ExtensionsOff
        | Outcome::PartsMissing { .. }
        | Outcome::Skipped { .. }
        | Outcome::FileNotGiven
        | Outcome::LicenseNotAccepted
        | Outcome::LicenseNotShown { .. }
        | Outcome::NotNeeded { .. } => Style::Warning,
        Outcome::Failed { .. } => Style::Failed,
    };
    styles.paint_label(style, &self::outcome(catalogue, id, outcome))
}

fn outcome(catalogue: &Catalogue, id: &str, outcome: &Outcome) -> String {
    let mut modifications = catalogue.modifications.iter();
    let modification = modifications.find(|modification| modification.id == id);
    let titles = |ids: &[String]| {
        let titles: Vec<_> = ids.iter().map(|id| title(catalogue, id)).collect();
        titles.join(", ")
    };
    match outcome {
        Outcome::Applied => match modification.and_then(|m| m.takes_effect) {
            None => "applied",
            Some(TakesEffect::Restart) => "applied, active after the restart",
            Some(TakesEffect::NewSession) => "applied, active at your next session",
        }
        .into(),
        Outcome::Uninstalled => "uninstalled".into(),
        Outcome::ExtensionsOff => "applied, but not active: you have turned off all GNOME \
             extensions, and Pixodrome does not change that choice. If you turn them on again, \
             this one is active from your next session"
            .into(),
        Outcome::PartsMissing { parts } => parts_missing(parts),
        Outcome::AlreadyDone => "already done, nothing was run".into(),
        Outcome::AwaitingRestart => "requested, not active yet: it waits for the restart, where \
             you confirm it on the screen shown then"
            .into(),
        Outcome::Unconfirmed { reason } => format!(
            "not confirmed: its commands succeeded, but its result is undetermined, {}",
            undetermined_reason(reason)
        ),
        Outcome::SessionPending => {
            "not finished: its administrator commands succeeded, those of your session remain"
                .into()
        }
        Outcome::Failed { reason, .. } => format!("failed: {}", failure(reason)),
        Outcome::Skipped { failed } => {
            format!("skipped, because this is not done: {}", titles(failed))
        }
        Outcome::FileNotGiven => {
            "skipped: only you can download the file that it needs, and none was given".into()
        }
        Outcome::LicenseNotAccepted => "skipped: you did not accept its license".into(),
        Outcome::LicenseNotShown { reason } => format!(
            "skipped: its license cannot be shown, so you could not accept it: {}",
            license::why(reason)
        ),
        Outcome::NotNeeded { left_out } => {
            let left_out = titles(left_out);
            format!("skipped: it only comes for what is left out: {left_out}")
        }
        Outcome::NotStarted => "not started".into(),
        Outcome::Other(unknown) => {
            let result = not_known("it ended with a result", &unknown.code);
            format!("undetermined: {result}")
        }
    }
}

pub fn failure(reason: &FailureReason) -> String {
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
             not declare, or the kernel in use, or the one that starts by default: {}",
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
        FailureReason::NotArmed => "the next restart would not install it".into(),
        FailureReason::Other(unknown) => not_known("for a reason", &unknown.code),
    }
}

/// Why there is no report.
pub fn no_report(ending: &Ending, unchanged: &str) -> String {
    match ending {
        Ending::Finished(_) => String::new(),
        Ending::Refused(reasons) => {
            let runs_again = |reason: &&RefusalReason| **reason == RefusalReason::RunAgain;
            let (again, reasons): (Vec<_>, Vec<_>) = reasons.iter().partition(runs_again);
            let reasons: Vec<_> = reasons.into_iter().map(refusal).collect();
            let mut text = format!(
                "The administrator program refused this list: {}. {unchanged}",
                reasons.join("; ")
            );
            for reason in again {
                text.push_str(&format!(" {}.", refusal(reason)));
            }
            text
        }
        Ending::Dismissed => format!("You did not give the password. {unchanged}"),
        Ending::NotAuthorised => {
            format!("The administrator program was not authorised or could not start. {unchanged}")
        }
        Ending::NotLaunched(error) => format!("Cannot start pkexec: {error}. {unchanged}"),
        Ending::Interrupted => "The administrator program ended without a report: the last \
             modification shown above may be incomplete. Run this command again to see what \
             remains."
            .into(),
    }
}

pub fn refusal(reason: &RefusalReason) -> String {
    match reason {
        RefusalReason::NoSessionUser => {
            "it must be started from the session of an ordinary user, not as root".into()
        }
        RefusalReason::InvalidCatalogue => {
            "the installed catalogue cannot be read or is invalid".into()
        }
        RefusalReason::AlreadyRunning => {
            "Pixodrome is already changing this computer or preparing updates, \
             perhaps in another terminal. Wait for its end, then run this command again"
                .into()
        }
        RefusalReason::LockUnavailable => {
            "it cannot make sure that no other application is in progress".into()
        }
        RefusalReason::OtherUpdateScheduled => {
            "an update is already scheduled for the next restart. Restart this \
             computer, then run this command again"
                .into()
        }
        RefusalReason::EmptyList => "it is empty".into(),
        RefusalReason::TransactionsNotControlled => {
            "the control that blocks unexpected removals does not work. Check that the package \
             libdnf5-plugin-actions is installed, and that \"enabled\" is 1 in \
             /etc/dnf/libdnf5-plugins/actions.conf"
                .into()
        }
        RefusalReason::LogNotWritable => {
            format!("its log cannot be written in {LOGS}, is the disk full?")
        }
        RefusalReason::UnsupportedMachine => {
            "this computer is not a supported Fedora, or cannot be identified".into()
        }
        RefusalReason::VersionTooRecent { found, supported } => {
            version_too_recent(found, supported)
        }
        RefusalReason::PastEndOfLife { fedora, end, today } => {
            end_of_life::past(*fedora, *end, *today)
        }
        RefusalReason::RunAgain => {
            "Pixodrome has just checked whether the unknown key that Secure Boot accepts is the one \
             made on this computer, which only the administrator can do: run the same command \
             again, and its new plan takes the answer into account"
                .into()
        }
        RefusalReason::List(objection) => self::objection(objection),
        RefusalReason::Other(unknown) => not_known("for a reason", &unknown.code),
    }
}

/// What is wrong with the list on this machine.
fn objection(objection: &Objection) -> String {
    match objection {
        Objection::Unknown { id } => format!("the installed catalogue has no commands for {id}"),
        Objection::Duplicate { id } => format!("{id} is in it twice"),
        Objection::OtherDesktop { id, desktops } => {
            let names: Vec<_> = desktops.iter().copied().map(desktop).collect();
            let names = names.join(" and ");
            format!("{id} is made only for {names}, which is not installed")
        }
        Objection::NotDetected { id, detections } => {
            let names = detection_names(detections);
            format!("{id} needs what this computer does not have: {names}")
        }
        Objection::NoneDetected { id, detections } => {
            let names = detection_names(detections);
            format!("{id} needs one of these, none found: {names}")
        }
        Objection::RuledOut { id, detections } => {
            let names = detection_names(detections);
            format!("{id} is not suited to a computer with: {names}")
        }
        Objection::Undetermined { id, detections } => {
            let names = detection_names(detections);
            format!("{id} may not suit this computer, Pixodrome could not determine: {names}")
        }
        Objection::AwaitingLocalKey { id } => format!(
            "{id} would come before Secure Boot accepts the key that signs it, which waits for the \
             MOK screen: the computer could then have no driver that works, or no kernel that starts"
        ),
        Objection::AwaitingUniversalBlueKey { id } => format!(
            "{id} would replace the driver of this computer before Secure Boot accepts the key \
             that signs it, which waits for the MOK screen: there could then be no driver that works"
        ),
        Objection::IncompatibleWithComputer { id, with } => format!(
            "{id} cannot be with {with}, which this computer has, or which its next start asks for"
        ),
        Objection::PerhapsIncompatibleWithComputer { id, with } => format!(
            "{id} cannot be with {with}, and Pixodrome could not determine whether this computer \
             has it"
        ),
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
        Objection::LeftoverAbsent { id } => format!("{id} is no longer on this computer"),
        Objection::DriverModuleMissing { ids } => format!(
            "the Linux kernel in use does not have the module of the NVIDIA driver. Until it \
             works, only its repair is possible, without {}",
            ids.join(", ")
        ),
        Objection::LeftoverUndetermined { id, reason } => {
            let reason = undetermined_reason(reason);
            format!("whether {id} is on this computer is undetermined, {reason}")
        }
        Objection::NothingForRoot { id } => {
            format!("{id} has nothing for an administrator to do")
        }
        Objection::NotSoftware { id } => {
            format!("{id} is not software: Pixodrome cannot uninstall it")
        }
        Objection::NotInstalled { id } => format!("{id} is not installed"),
        Objection::AnotherForm {
            id,
            leftover: _,
            title,
            removed_with,
        } => format!(
            "{id} is there in another form, that Pixodrome does not uninstall: {title}. To remove it \
             yourself, run \"{removed_with}\""
        ),
        Objection::InstalledUndetermined { id, reason } => {
            let reason = undetermined_reason(reason);
            format!("whether {id} is installed is undetermined, {reason}")
        }
        Objection::SoftwareOpen { id } => format!(
            "{id} is open, perhaps without a window or by another user. Quit it, then run this \
             command again"
        ),
        Objection::SoftwareOpenUndetermined { id, reason } => {
            let reason = undetermined_reason(reason);
            format!("whether {id} is open is undetermined, {reason}")
        }
        Objection::WouldEraseData { id: _, path } => format!(
            "this would erase your own files in {}. Move them elsewhere, then run this command \
             again",
            printable(path)
        ),
        Objection::ErasedDataUndetermined { id, reason } => {
            let reason = undetermined_reason(reason);
            format!(
                "whether uninstalling {id} would erase your own files is undetermined, {reason}"
            )
        }
    }
}
