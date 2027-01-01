//! `pixodrome-cli apply`, before the application: the preliminary update of the system,
//! which the next start installs.

use std::io::{self, BufRead, Write};

use pixodrome_application::flow::{ScheduledUpdate, UpdateAgreement, UpdatePreparation};
use pixodrome_application::session::{Ending, LogCopy};
use pixodrome_application::transaction::{RemovalCause, Removed, Transaction};
use pixodrome_application::update::flatpaks::UserFlatpaks;
use pixodrome_application::update::session::{Interface, UpdateEnding};
use pixodrome_application::{Event, FailureReason, UpdateOutcome, UpdatePhase, UpdateReport};

use crate::apply::{
    Situation, create_copy, is_yes, printable, read_answer, refusal, write_logs, write_progress,
    write_removed, write_session_not_left, write_transaction,
};
use crate::flatpaks::{self, Flatpaks, NotUpdated};
use crate::follow::write_why;
use crate::held_back::write_held_back;
use crate::preliminaries::{self, Reached, follow};
use crate::remote;
use crate::restart;
use crate::style::{Style, Styles};
use crate::text::{UPDATE_WITH_DNF, app_store, not_known};
use crate::update_conditions::{warn_if_on_battery, warn_of_metered, write_download};
use crate::{Exit, Session};

/// How to do without the updates once they are scheduled.
pub const UNDO: &str = "To cancel them instead: sudo dnf offline clean";
/// What the user can run to see which package asks for a removal.
pub const SHOW_UPDATES: &str = "sudo dnf upgrade --assumeno";

/// What the updates that come first lead to.
pub enum Before {
    /// The application can follow.
    GoesOn {
        /// They may have changed already.
        flatpaks: Flatpaks,
        /// The scheduled update that the application cancels, as the user knows.
        cancels: Option<ScheduledUpdate>,
    },
    Ends(Exit),
}

/// Leads the preliminaries, which install the system updates that must come first. Says whether the
/// application may follow. With `--yes`, only says why not: that accepts nothing more than the
/// application.
pub fn come_first(
    situation: &Situation,
    confirmed: bool,
    session: &mut Session,
    output: &mut dyn Write,
    errors: &mut dyn Write,
) -> io::Result<Before> {
    let mut preliminaries = preliminaries::start(situation, confirmed);
    let reached = follow(
        &mut preliminaries,
        situation,
        confirmed,
        session,
        output,
        errors,
    )?;
    Ok(match reached {
        Reached::Ready { cancels } => Before::GoesOn {
            flatpaks: Flatpaks {
                may_have_changed: preliminaries.may_have_changed_flatpaks(),
            },
            cancels,
        },
        Reached::Ends(exit) => Before::Ends(exit),
    })
}

/// With `--yes`, the user installs them without this command, or runs it again.
pub fn write_own_update(situation: &Situation, output: &mut dyn Write) -> io::Result<()> {
    let tool = situation.desktop.map_or(UPDATE_WITH_DNF, app_store);
    writeln!(
        output,
        "{}: system updates are waiting, and must be installed first. Nothing was changed. Run \
         this command without --yes: Pixodrome can install them. Or install them with {tool}.",
        situation.styles.paint(Style::Warning, "Warning")
    )
}

/// `replaced_fedora`: the version of Fedora that is downloaded, and whose place the updates take.
pub fn write_updates_first(
    styles: Styles,
    replaced_fedora: Option<&str>,
    output: &mut dyn Write,
) -> io::Result<()> {
    writeln!(
        output,
        "{}: system updates are waiting, and must be installed first. Pixodrome can download them \
         now with the password of an administrator, then proposes to restart: they are installed \
         during this restart. Then run this command again.",
        styles.paint(Style::Warning, "Warning")
    )?;
    if let Some(version) = replaced_fedora {
        writeln!(
            output,
            "{}: the packages of Fedora {version} are downloaded, but not scheduled. The system \
             updates take their place. To change to Fedora {version} instead, answer no, then: \
             sudo dnf system-upgrade reboot",
            styles.paint(Style::Warning, "Warning")
        )?;
    }
    Ok(())
}

/// What the updates take, then the question, and another one on a metered connection.
pub fn ask_agreement(
    styles: Styles,
    download: Option<u64>,
    updates_flatpaks: bool,
    is_metered: bool,
    session: &mut Session,
    output: &mut dyn Write,
) -> io::Result<UpdateAgreement> {
    write_download(styles, download, output)?;
    if updates_flatpaks {
        flatpaks::announce(output)?;
    }
    let question = "Install the system updates first? [y/N]";
    let install = asks(output, styles, question, session.input)?;
    let on_metered = install && is_metered && {
        warn_of_metered(styles, output)?;
        let question = "Download on this connection anyway? [y/N]";
        asks(output, styles, question, session.input)?
    };
    if !install || (is_metered && !on_metered) {
        writeln!(
            output,
            "\nNothing was changed. Your changes can be applied once the system is up to date."
        )?;
    }
    Ok(UpdateAgreement {
        install,
        on_metered,
    })
}

pub fn asks(
    output: &mut dyn Write,
    styles: Styles,
    question: &str,
    input: &mut dyn BufRead,
) -> io::Result<bool> {
    write!(output, "\n{} ", styles.paint(Style::Question, question))?;
    output.flush()?;
    Ok(is_yes(&read_answer(input)?))
}

/// Prepares the updates, and says how this ended. `needs_presence`: the user said to be in front of
/// the computer at the restart.
pub fn prepare(
    situation: &Situation,
    preparation: &mut UpdatePreparation,
    needs_presence: bool,
    session: &mut Session,
    output: &mut dyn Write,
    errors: &mut dyn Write,
) -> io::Result<()> {
    let styles = situation.styles;
    let copy = create_copy(situation.machine, situation.error_styles, true, errors)?;
    let copy_path = copy.as_ref().map(|copy: &LogCopy| copy.path().to_owned());
    writeln!(output)?;
    output.flush()?;
    let mut progress = Progress {
        situation,
        needs_presence,
        input: &mut *session.input,
        output: &mut *output,
        written: Ok(()),
        declined: false,
        phase: None,
        not_updated: NotUpdated::default(),
    };
    let user = UserFlatpaks {
        machine: situation.machine,
        executor: session.executor,
    };
    let ending = preparation.run(session.helper, copy, &user, &mut progress);
    let Progress {
        written,
        phase,
        mut not_updated,
        ..
    } = progress;
    let flatpaks = Flatpaks {
        may_have_changed: preparation.may_have_changed_flatpaks(),
    };
    let written = written.and_then(|()| not_updated.write(output, styles));
    let report = match &ending {
        UpdateEnding::Finished(report) => report,
        UpdateEnding::WithoutReport(ending) => {
            let why = no_report(ending, flatpaks);
            write_why(ending, &why, situation.error_styles, errors)?;
            if matches!(ending, Ending::Interrupted) {
                write_logs(output, copy_path.as_deref(), true, OF_UPDATE)?;
            }
            return Ok(());
        }
    };
    if report.outcome == UpdateOutcome::Armed {
        // The user has agreed, even if nobody reads the output any more.
        let _ = written.and_then(|()| write_logs(output, copy_path.as_deref(), true, OF_UPDATE));
        return writeln!(
            output,
            "\n{} The next restart installs them. {UNDO}",
            styles.paint(Style::Done, "The updates are scheduled.")
        );
    }
    written?;
    write_report(output, styles, report, phase.as_ref(), flatpaks)?;
    write_logs(output, copy_path.as_deref(), true, OF_UPDATE)
}

const OF_UPDATE: &str = "Log of this update";

/// Shows the update as it goes, and asks the last question.
struct Progress<'a, 'b> {
    situation: &'a Situation<'a>,
    needs_presence: bool,
    input: &'b mut dyn BufRead,
    output: &'b mut dyn Write,
    /// The update goes on even if nobody reads the output, but is not agreed to then.
    written: io::Result<()>,
    declined: bool,
    /// The last one, apart from the cleaning that follows a failure.
    phase: Option<UpdatePhase>,
    not_updated: NotUpdated,
}

impl Interface for Progress<'_, '_> {
    fn tell(&mut self, event: &Event) {
        self.not_updated.note(event);
        if self.written.is_ok() {
            self.written = self.write(event).and_then(|()| self.output.flush());
        }
    }

    fn agrees(&mut self, leaving: &[Removed]) -> bool {
        if self.written.is_err() {
            return false;
        }
        let answer = self.ask(leaving);
        let agrees = matches!(answer, Ok(true));
        self.declined = !agrees;
        self.written = answer.map(|_| ());
        agrees
    }
}

impl Progress<'_, '_> {
    fn write(&mut self, event: &Event) -> io::Result<()> {
        let styles = self.situation.styles;
        let output = &mut *self.output;
        match event {
            Event::UpdatePhase { phase } => {
                if *phase != UpdatePhase::Cleaning {
                    self.phase = Some(phase.clone());
                }
                let (title, note) = match phase {
                    UpdatePhase::UserFlatpaks => ("Updating your own Flatpak applications", ""),
                    UpdatePhase::SystemFlatpaks => {
                        ("Updating the Flatpak applications of the system", "")
                    }
                    UpdatePhase::PreparingModule => (
                        "Looking for what the NVIDIA driver needs",
                        " Its module must match the Linux kernel, the core of the system.",
                    ),
                    UpdatePhase::BuildingModule => (
                        "Building the NVIDIA driver",
                        " This can take several minutes. Do not turn off this computer.",
                    ),
                    UpdatePhase::Preparing => (
                        "Preparing the system updates",
                        " This can take several minutes. They are not installed yet.",
                    ),
                    UpdatePhase::Arming => ("Scheduling the updates for the restart", ""),
                    UpdatePhase::Cleaning => ("Removing what was prepared", ""),
                    UpdatePhase::Other(code) => (&*not_known("In progress: a phase", code), ""),
                };
                writeln!(output, "{}.{note}", styles.paint(Style::Entry, title))
            }
            Event::ModuleBuild {
                kernel,
                position,
                total,
            } => writeln!(
                output,
                "   {position} of {total}: for the Linux kernel {}",
                printable(kernel)
            ),
            Event::ModuleNotBuilt { kernel, messages } => {
                let failed = format!(
                    "The NVIDIA driver could not be built for the Linux kernel {}.",
                    printable(kernel)
                );
                writeln!(output, "{}", styles.paint(Style::Failed, &failed))?;
                for message in messages {
                    writeln!(output, "   | {}", printable(message))?;
                }
                writeln!(output, "The update goes on.")
            }
            Event::HeldBack(held) => write_held_back(output, styles, held),
            // The preparation ends with a question, and often without a report.
            Event::SessionNotLeft { detail } => {
                write_session_not_left(output, styles, detail, "Until this command ends")
            }
            Event::Transaction { transaction, .. } => write_summary(output, styles, transaction),
            Event::UpdateChanged => writeln!(
                output,
                "\n{}: what was prepared has changed before your answer, so it is cancelled.",
                styles.paint(Style::Warning, "Warning")
            ),
            // The answer has just said it.
            Event::StopRequested if self.declined => Ok(()),
            Event::StopRequested => {
                // Nothing else can be interrupted.
                let what = if self.phase == Some(UpdatePhase::BuildingModule) {
                    "the build of the NVIDIA driver is interrupted"
                } else {
                    "what is in progress ends first"
                };
                let stopping = styles.paint(Style::Warning, "Stopping");
                writeln!(
                    output,
                    "\n{stopping}: {what}, then the updates are cancelled."
                )
            }
            event => write_progress(output, styles, self.situation.catalogue, event, None),
        }
    }

    fn ask(&mut self, leaving: &[Removed]) -> io::Result<bool> {
        let styles = self.situation.styles;
        self.not_updated.write(self.output, styles)?;
        writeln!(
            self.output,
            "\n{} They are installed while the computer restarts, which can take several \
             minutes.\nSave your work before restarting{}. Without a yes, the updates are \
             cancelled.",
            styles.paint(Style::Done, "The updates are ready."),
            restart::closing(self.situation.machine)
        )?;
        if self.needs_presence {
            remote::recall_presence(self.output)?;
        }
        warn_if_on_battery(self.situation.machine, styles, self.output)?;
        let mut question = "Restart now to install them? [y/N]";
        if !leaving.is_empty() {
            writeln!(self.output, "\nThese packages leave with the updates:")?;
            write_removed(self.output, styles, leaving, &[])?;
            question = "Remove these packages, and restart now to install the updates? [y/N]";
        }
        asks(self.output, styles, question, self.input)
    }
}

/// How many packages change, and the name of those that leave: DNF lists all the others.
fn write_summary(
    output: &mut dyn Write,
    styles: Styles,
    transaction: &Transaction,
) -> io::Result<()> {
    let removed = transaction.removed.iter();
    let old_kernels = removed
        .filter(|removed| removed.cause == RemovalCause::OldKernel)
        .count();
    let others = match transaction.removed.len() - old_kernels {
        0 => "none".to_owned(),
        others => others.to_string(),
    };
    let updated = transaction.updated.len();
    let plural = if updated == 1 { "" } else { "s" };
    write!(
        output,
        "   {updated} package{plural} to update, {} to install, {others} to remove",
        transaction.installed.len()
    )?;
    if old_kernels > 0 {
        write!(output, ", apart from the old kernels")?;
    }
    writeln!(output)?;
    if transaction.removed.is_empty() {
        return Ok(());
    }
    let leaving = Transaction {
        removed: transaction.removed.clone(),
        unexpected: transaction.unexpected.clone(),
        ..Transaction::default()
    };
    write_transaction(output, styles, &leaving)
}

/// Why nothing is scheduled.
fn write_report(
    output: &mut dyn Write,
    styles: Styles,
    report: &UpdateReport,
    phase: Option<&UpdatePhase>,
    flatpaks: Flatpaks,
) -> io::Result<()> {
    writeln!(output)?;
    match &report.outcome {
        UpdateOutcome::Armed => {}
        UpdateOutcome::NothingToDo => writeln!(
            output,
            "DNF finds nothing to install for now: the updates that it announced may need \
             something that is held back."
        )?,
        UpdateOutcome::Cancelled => {
            let cancelled = styles.paint(Style::Warning, "The updates are cancelled.");
            writeln!(output, "{cancelled} {}", flatpaks.nothing_was("installed"))?;
        }
        UpdateOutcome::Failed { reason, messages } => {
            let failed = format!("The updates failed: {}.", failure(reason, phase));
            writeln!(output, "{}", styles.paint_label(Style::Failed, &failed))?;
            if !messages.is_empty() {
                writeln!(output, "The last messages:")?;
                for message in messages {
                    writeln!(output, "   | {}", printable(message))?;
                }
            }
            writeln!(
                output,
                "Your changes can only be applied once the system is up to date. To try again, run \
                 this command again."
            )?;
        }
        UpdateOutcome::Other(unknown) => {
            let ended = not_known("The updates ended with a result", &unknown.code);
            writeln!(
                output,
                "{}: the next restart may install them. To cancel them: sudo dnf offline clean",
                styles.paint(Style::Undetermined, &ended)
            )?;
        }
    }
    if report.module_left_behind {
        writeln!(
            output,
            "{}: files made to build the NVIDIA driver could not all be removed. They change \
             nothing at the next restart, and the next update removes them.",
            styles.paint(Style::Warning, "Warning")
        )?;
    }
    if report.left_behind {
        writeln!(
            output,
            "{}: what was prepared could not be removed, and the next restart may install it. To \
             remove it: sudo dnf offline clean",
            styles.paint(Style::Warning, "Warning")
        )?;
    }
    Ok(())
}

/// The commands of the module of the NVIDIA driver do more than DNF.
fn failure(reason: &FailureReason, phase: Option<&UpdatePhase>) -> String {
    let is_module = matches!(
        phase,
        Some(UpdatePhase::PreparingModule | UpdatePhase::BuildingModule)
    );
    let program = match phase {
        Some(UpdatePhase::Other(_)) => "a command",
        _ => "DNF",
    };
    match reason {
        FailureReason::CommandFailed {
            exit_code: Some(code),
        } if is_module => {
            format!("what the NVIDIA driver needs could not be prepared (error {code})")
        }
        FailureReason::CommandFailed { exit_code: None } if is_module => {
            "the preparation of the NVIDIA driver was killed before its end".into()
        }
        FailureReason::CommandNotRun if is_module => {
            "the preparation of the NVIDIA driver could not be started".into()
        }
        FailureReason::UnexpectedRemoval { packages } if is_module => format!(
            "DNF was blocked, as it would have removed other packages to prepare the NVIDIA \
             driver: {}",
            printable(&packages.join(", "))
        ),
        FailureReason::StillToDo if is_module => {
            "Pixodrome could not find out what the NVIDIA driver needs".into()
        }
        FailureReason::CommandFailed {
            exit_code: Some(code),
        } => format!("{program} ended with the error {code}"),
        FailureReason::CommandFailed { exit_code: None } => {
            format!("{program} was killed before its end")
        }
        FailureReason::CommandNotRun => format!("{program} could not be started"),
        FailureReason::UnexpectedRemoval { packages } => format!(
            "DNF was blocked, as it would have removed the kernel in use, or the one that starts \
             by default: {}. Restart the computer, then try again. If this comes back, either the \
             startup menu does not start the default kernel, and the plan of Pixodrome says it, or \
             another package takes this kernel away. This command shows what DNF would do, and \
             changes nothing: {SHOW_UPDATES}",
            printable(&packages.join(", "))
        ),
        FailureReason::TransactionsNotControlled => {
            "the control that blocks unexpected removals no longer works, so DNF was not run".into()
        }
        FailureReason::UncontrolledTransaction => {
            "DNF worked without the control that blocks unexpected removals".into()
        }
        FailureReason::NotArmed => {
            "the next restart would not install them. Another tool, such as Discover, may already \
             have its own updates for this restart"
                .into()
        }
        FailureReason::StillToDo => "they are not ready".into(),
        FailureReason::Other(unknown) => not_known("for a reason", &unknown.code),
    }
}

fn no_report(ending: &Ending, flatpaks: Flatpaks) -> String {
    let unchanged = flatpaks.nothing_was("changed");
    match ending {
        Ending::Finished(_) => String::new(),
        Ending::Refused(reasons) => {
            let reasons: Vec<_> = reasons.iter().map(refusal).collect();
            format!(
                "The administrator program refused to update the system: {}. {unchanged}",
                reasons.join("; ")
            )
        }
        Ending::Dismissed => format!("You did not give the password. {unchanged}"),
        Ending::NotAuthorised => {
            format!("The administrator program was not authorised or could not start. {unchanged}")
        }
        Ending::NotLaunched(error) => format!("Cannot start pkexec: {error}. {unchanged}"),
        Ending::Interrupted => "The administrator program ended without a report: the updates may \
             be ready for the next restart. To cancel them: sudo dnf offline clean"
            .into(),
    }
}
