//! `pixodrome-cli apply`, after the plan: the confirmation, the progress and the
//! report.

use std::io::{self, BufRead, Write};
use std::path::Path;

use pixodrome_application::session::{self, Ending, LogCopy, Restart};
use pixodrome_application::transaction::{Package, RemovalCause, Transaction, UpdateChange};
use pixodrome_application::{
    DriverBuild, Event, FailureReason, InSession, LOGS, MokRequest, MokScreen, NextSteps, Outcome,
    RefusalReason, Report, Secret, SystemUpdates, system_updates, without_application,
};
use pixodrome_engine::{Desktop, Machine, Objection, Plan, TakesEffect, Warning};

use crate::text::{desktop, detection_names, not_yet, undetermined_reason, warning};
use crate::{Exit, Session};

/// What the user is about to apply, and where.
pub struct Situation<'a> {
    pub plan: &'a Plan<'a>,
    pub desktop: Desktop,
    pub machine: &'a dyn Machine,
}

pub fn confirm_and_apply(
    situation: &Situation,
    confirmed: bool,
    session: Session,
    output: &mut dyn Write,
    errors: &mut dyn Write,
) -> io::Result<Exit> {
    let plan = situation.plan;
    let ids = plan.ids_to_run();
    if ids.is_empty() {
        writeln!(output, "\nNothing to apply.")?;
        // A key set aside, or a restart, may be all that remains.
        let report = without_application(plan, situation.machine);
        finish(plan, &report, None, session, output)?;
        return Ok(Exit::Success);
    }
    write_updates(output, situation)?;
    if !confirmed {
        let count = counted(ids.len());
        write!(output, "\nApply {count} to this machine? [y/N] ")?;
        output.flush()?;
        if !is_yes(&read_answer(session.input)?) {
            writeln!(output, "\nNothing was changed.")?;
            return Ok(Exit::NothingApplied);
        }
    }
    // Told before the password, which can still be refused.
    let copy = LogCopy::create(situation.machine);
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

    let in_session = InSession {
        modifications: plan.retained.iter().map(|r| r.modification).collect(),
        machine: situation.machine,
        executor: session.executor,
    };
    // Once started, the application goes on even if nobody reads the output.
    let (mut written, mut in_progress, mut mok_code) = (Ok(()), None, None);
    let ending = session::apply(session.helper, &ids, copy.ok(), &in_session, &mut |event| {
        match event {
            Event::StepStarted { id, .. } => in_progress = Some(id.clone()),
            Event::StepFinished { .. } => in_progress = None,
            Event::MokCode { code } => mok_code = Some(code.clone()),
            _ => {}
        }
        if written.is_ok() {
            written = write_progress(output, plan, event, in_progress.as_deref())
                .and_then(|()| output.flush());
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
        let told = write_logs(output, copy_path.as_deref());
        // Last: nothing can be read after a restart.
        let _ = told.and_then(|()| match (&ending, &mok_code) {
            (Ending::Finished(report), code) => {
                finish(plan, report, code.as_ref(), session, output)
            }
            (_, Some(code)) => write_uncertain_code(output, code),
            _ => Ok(()),
        });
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

/// `in_progress` is the step whose commands are running.
fn write_progress(
    output: &mut dyn Write,
    plan: &Plan,
    event: &Event,
    in_progress: Option<&str>,
) -> io::Result<()> {
    match event {
        Event::SleepNotBlocked { detail } => writeln!(
            output,
            "Warning: the system did not let Pixodrome block sleep and shutdown ({}).\n\
             Until the report, do not put this computer to sleep, turn it off or close its lid.\n",
            printable(detail)
        ),
        Event::StopRequested => match in_progress {
            Some(id) => writeln!(
                output,
                "\nStopping: {} is being finished, and nothing else will start. Do not turn \
                 off this computer before the report.",
                title(plan, id)
            ),
            None => writeln!(output, "\nStopping: nothing else will start."),
        },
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
        Event::StepFinished { id, outcome } => {
            writeln!(output, "   Result: {}\n", self::outcome(plan, id, outcome))
        }
        Event::SessionStepStarted { id } => {
            writeln!(output, "In your session: {}", title(plan, id))
        }
        Event::WaitingForBuild => writeln!(
            output,
            "Waiting for a driver that is still being built in the background. This can take \
             several minutes: do not restart the computer.\n"
        ),
        Event::MokCode { code } => writeln!(
            output,
            "   Write down this code, or take a photo of it: {}\n   \
             A blue screen in English will ask for it at the next start. It only has lowercase \
             letters.",
            code.reveal()
        ),
        Event::RestartNotRemembered => writeln!(
            output,
            "   Pixodrome cannot remember that a restart is expected: if you refuse it at the \
             end, it will not recall it."
        ),
        Event::LogIncomplete => writeln!(
            output,
            "   A log of this application cannot be written any more: it will be incomplete."
        ),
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
        let outcome = outcome(plan, &step.id, &step.outcome);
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
            "\nNot everything is applied. Run this command again to see what remains."
        )?;
    }
    Ok(())
}

/// The last part: what waits, what to do in the firmware, then the proposal to
/// restart. The user must know all that a restart needs before the question.
fn finish(
    plan: &Plan,
    report: &Report,
    mok_code: Option<&Secret>,
    session: Session,
    output: &mut dyn Write,
) -> io::Result<()> {
    let steps = NextSteps::new(plan, report);
    let unfinished = steps.unfinished.join(", ");
    if steps.expected.is_some() {
        let waiting = steps.after_restart.join(", ");
        writeln!(output, "\nA restart is still expected, for: {waiting}.")?;
    }
    if let Some(firmware) = steps.firmware {
        let too_early = matches!(firmware, Warning::TurnSecureBootBackOn { .. })
            && (!steps.unfinished.is_empty() || report.driver_build.is_some());
        if too_early {
            writeln!(
                output,
                "\nSecure Boot is still off. Do not turn it back on yet: first run this command \
                 again, until what is above is finished."
            )?;
        } else {
            writeln!(output, "\nRemaining step: {}.", warning(firmware))?;
        }
    }
    if let Some(build) = report.driver_build {
        let state = match build {
            DriverBuild::Unfinished => "may still be in progress in the background",
            DriverBuild::Failed => "failed",
        };
        writeln!(
            output,
            "\nDo not restart yet: the build of a driver for this computer {state}, and the \
             display may not work without it. To follow it: systemctl status 'akmods@*'"
        )?;
    }
    if !steps.unfinished.is_empty() && !(steps.after_restart.is_empty() && steps.firmware.is_none())
    {
        writeln!(output, "\n{}.", not_yet(&unfinished))?;
    }
    if steps.after_restart.is_empty() && !steps.new_session.is_empty() {
        writeln!(
            output,
            "\nLog out, then in again, to use: {}.",
            steps.new_session.join(", ")
        )?;
    }
    if let Some(code) = mok_code {
        match &report.mok_screen {
            Some(screen) if screen.requests.is_empty() => writeln!(
                output,
                "\nForget the code {}: no request was recorded for the blue screen, which will \
                 not ask for it.",
                code.reveal()
            )?,
            Some(screen) if screen.code_is_certain => {
                write_mok_screen(output, Some(code), screen, steps.gives_new_mok_code)?;
                if !steps.restarts.is_empty() && !confirm_code(Some(code), session.input, output)? {
                    return Ok(());
                }
            }
            _ => write_uncertain_code(output, code)?,
        }
    }
    if let Some(screen) = steps.earlier_mok_screen {
        write_mok_screen(output, None, screen, steps.gives_new_mok_code)?;
        if !steps.restarts.is_empty() && !confirm_code(None, session.input, output)? {
            return Ok(());
        }
    }
    propose_restart(&steps.restarts, session, output)
}

/// The code again, and what to do at the next start, when Pixodrome is no longer
/// there to say it. `None` for the code of an earlier application, kept nowhere.
fn write_mok_screen(
    output: &mut dyn Write,
    code: Option<&Secret>,
    screen: &MokScreen,
    gives_new_code: bool,
) -> io::Result<()> {
    const TYPING: &str = "It only has lowercase letters: l is the letter L. Type it without Shift \
         nor Caps Lock, then press Enter. Nothing appears while you type. With a Dvorak, bépo or \
         Turkish F keyboard, press the keys where a US keyboard has these letters.";
    match code {
        Some(code) => writeln!(
            output,
            "\nAt the next start, a blue screen in English will ask for this code:\n\n    {}\n\n\
             Write it down or take a photo of it now, with the steps below: Pixodrome keeps it \
             nowhere. {TYPING}",
            code.reveal()
        )?,
        None => writeln!(
            output,
            "\nAt the next start, a blue screen in English will ask for the code that Pixodrome \
             gave you, the last one if it gave several. Pixodrome has not kept it. {TYPING}"
        )?,
    }
    writeln!(output, "\nOn that screen, in this order:")?;
    let mut steps = Vec::new();
    for (index, request) in screen.requests.iter().enumerate() {
        let name = match request {
            MokRequest::Enroll => "Enroll MOK",
            MokRequest::Delete => "Delete MOK",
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
    for (index, step) in steps.iter().enumerate() {
        writeln!(output, "  {}. {step}", index + 1)?;
    }
    writeln!(
        output,
        "If a countdown is shown first, press a key before its end. A request that you do not \
         confirm there is lost."
    )?;
    if gives_new_code {
        let options = match code {
            Some(_) => "the same options",
            None => "the options that you used then",
        };
        writeln!(
            output,
            "If you lose the code before restarting, run this command again with {options}: it \
             cancels these requests and makes them again with a new code."
        )
    } else {
        writeln!(
            output,
            "If you lose the code, choose \"Continue boot\" on that screen: the driver works \
             without its key while Secure Boot is off. Once Secure Boot is on, run this command \
             again to ask for the key with a new code."
        )
    }
}

/// When the blue screen may ask for the code of an earlier application.
fn write_uncertain_code(output: &mut dyn Write, code: &Secret) -> io::Result<()> {
    writeln!(
        output,
        "\nBefore restarting, run this command again with the same options: it cancels the \
         requests that may wait for the blue screen, and gives a new code. If you restart first \
         and that screen comes, it may ask for the code {}, or for the one of an earlier \
         application. Without the right one, choose \"Continue boot\": the requests are then lost.",
        code.reveal()
    )
}

/// Whether the user has the code: without it, the restart would lose the
/// requests. Asked even with `--yes`. `None` for that of an earlier application.
fn confirm_code(
    code: Option<&Secret>,
    input: &mut dyn BufRead,
    output: &mut dyn Write,
) -> io::Result<bool> {
    let question = match code {
        Some(_) => "Have you written down or photographed this code?",
        None => "Do you still have this code?",
    };
    write!(output, "\n{question} [y/N] ")?;
    output.flush()?;
    let confirmed = is_yes(&read_answer(input)?);
    if !confirmed {
        match code {
            Some(code) => writeln!(
                output,
                "\nNot restarted. Write down the code before you restart the computer: {}",
                code.reveal()
            )?,
            None => writeln!(
                output,
                "\nNot restarted. Without the code, follow the advice above first."
            )?,
        }
    }
    Ok(confirmed)
}

/// An empty one if nobody can answer.
fn read_answer(input: &mut dyn BufRead) -> io::Result<String> {
    let mut answer = String::new();
    input.read_line(&mut answer)?;
    Ok(answer.trim().to_lowercase())
}

fn is_yes(answer: &str) -> bool {
    ["y", "yes"].contains(&answer)
}

/// Asks, even with `--yes`: that only answers the question before the application.
fn propose_restart(
    restarts: &[Restart],
    session: Session,
    output: &mut dyn Write,
) -> io::Result<()> {
    let question = match restarts {
        [] => return Ok(()),
        [Restart::Normal] => "Restart now? [y/N]",
        [Restart::FirmwareSettings] => "Restart now into the firmware settings? [y/N]",
        _ => "Restart now? [y: restart, f: restart into the firmware settings, N: later]",
    };
    write!(output, "\nSave your work before restarting.\n{question} ")?;
    output.flush()?;
    let restart = match read_answer(session.input)?.as_str() {
        answer if is_yes(answer) => restarts.first(),
        "f" => restarts.iter().find(|r| **r == Restart::FirmwareSettings),
        _ => None,
    };
    let Some(restart) = restart else {
        return writeln!(output, "\nNot restarted: do it when you are ready.");
    };
    writeln!(output, "\nRestarting.")?;
    output.flush()?;
    if let Err(error) = session.restarter.restart(*restart) {
        writeln!(
            output,
            "The computer did not restart ({error}). Close your applications, then restart it \
             from the menu of your desktop, or with systemctl reboot."
        )?;
    }
    Ok(())
}

/// Warns about the system updates to install first, without preventing anything.
fn write_updates(output: &mut dyn Write, situation: &Situation) -> io::Result<()> {
    writeln!(output, "\nLooking for system updates...")?;
    output.flush()?;
    let tool = match situation.desktop {
        Desktop::Gnome => "Software",
        Desktop::Kde => "Discover",
    };
    match system_updates(situation.machine) {
        SystemUpdates::None => Ok(()),
        SystemUpdates::Available => writeln!(
            output,
            "Warning: system updates are waiting. It is better to install them first with {tool}, \
             then to run this command again. Pixodrome does not install them all."
        ),
        SystemUpdates::Unknown => writeln!(
            output,
            "Warning: Pixodrome could not find out whether system updates are waiting. If {tool} \
             shows some, it is better to install them first."
        ),
    }
}

fn outcome(plan: &Plan, id: &str, outcome: &Outcome) -> String {
    let mut retained = plan.retained.iter();
    let retained = retained.find(|retained| retained.modification.id == id);
    match outcome {
        Outcome::Applied => match retained.and_then(|r| r.modification.takes_effect) {
            None => "applied",
            Some(TakesEffect::Restart) => "applied, active after the restart",
            Some(TakesEffect::NewSession) => "applied, active at your next session",
        }
        .into(),
        Outcome::ExtensionsOff => "applied, but not active: you have turned off all GNOME \
             extensions, and Pixodrome does not change that choice. If you turn them on again, \
             this one is active from your next session"
            .into(),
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
        RefusalReason::AlreadyRunning => {
            "Pixodrome is already applying modifications on this machine. Wait for the end of \
             that application, then run this command again"
                .into()
        }
        RefusalReason::LockUnavailable => {
            "it cannot make sure that no other application is in progress".into()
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
