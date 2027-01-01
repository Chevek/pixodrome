//! `pixodrome-cli apply`, before the application: shows each step of the preliminaries, asks what
//! it waits for and gives the answer. The flow decides what comes next, and in what order.

use std::io::{self, Write};

use pixodrome_application::flow::{
    BuildBeforeRestart, Preliminaries, PreliminaryInputs, PreliminaryStep, ScheduledUpdate,
};

use crate::apply::Situation;
use crate::driver_module::write_nothing_allowed;
use crate::{Exit, Session};
use crate::{background_build, code_before_updates, scheduled, unfinished_before_updates};

/// Where the steps lead.
pub enum Reached {
    /// The system must be up to date first.
    SystemUpdates,
    /// Nothing else comes before the application. `cancels`: the update that it cancels, as the
    /// user knows.
    Ready { cancels: Option<ScheduledUpdate> },
    /// The command ends there, and the user knows why.
    Ends(Exit),
}

/// With `--yes`, nobody answers: that only accepts the application.
pub fn start<'a>(situation: &Situation<'a>, confirmed: bool) -> Preliminaries<'a> {
    let inputs = PreliminaryInputs {
        plan: situation.plan,
        choices: situation.choices,
        later: situation.later,
        before_secure_boot: situation.before_secure_boot,
        is_attended: !confirmed,
    };
    Preliminaries::new(situation.machine, inputs)
}

/// Leads them until this command has something else to do. Without `_` here: a new step must not
/// compile before it is shown.
#[deny(clippy::wildcard_enum_match_arm)]
pub fn follow(
    preliminaries: &mut Preliminaries,
    situation: &Situation,
    confirmed: bool,
    session: &mut Session,
    output: &mut dyn Write,
) -> io::Result<Reached> {
    let mut cancels = None;
    loop {
        match preliminaries.next_step() {
            PreliminaryStep::NothingAllowed => {
                write_nothing_allowed(situation, output)?;
                return Ok(Reached::Ends(Exit::NothingApplied));
            }
            PreliminaryStep::RepairCancels(update) => {
                scheduled::warn_of_loss(situation, update, confirmed, output)?;
                cancels = Some(update);
            }
            PreliminaryStep::Unfinished {
                unfinished,
                scheduled,
            } => {
                let waiting = scheduled::told(scheduled);
                unfinished_before_updates::write(
                    situation,
                    &unfinished,
                    waiting,
                    confirmed,
                    output,
                )?;
            }
            PreliminaryStep::ScheduledUpdate(update) => {
                scheduled::write_comes_first(situation, update, output)?;
            }
            PreliminaryStep::Build { mut build, restart } => {
                background_build::show(situation, restart, &mut build, confirmed, session, output)?;
                if let BuildBeforeRestart::InProgress(build) = build {
                    preliminaries.waited(build);
                }
            }
            PreliminaryStep::ScheduledRestart {
                code, is_building, ..
            } if confirmed => {
                scheduled::write_own_restart(situation, code.as_ref(), is_building, output)?;
            }
            PreliminaryStep::ScheduledRestart {
                scheduled, code, ..
            } => {
                scheduled::write_restart(situation, scheduled, output)?;
                let answers = code_before_updates::ask(situation, code.as_ref(), session, output)?;
                preliminaries.answer(answers);
            }
            PreliminaryStep::Restart(request) => {
                scheduled::propose_restart(situation, &request, session, output)?;
            }
            PreliminaryStep::SystemUpdates => return Ok(Reached::SystemUpdates),
            PreliminaryStep::Ready => return Ok(Reached::Ready { cancels }),
            PreliminaryStep::Stopped => {
                return Ok(Reached::Ends(if confirmed {
                    Exit::UpdatesFirst
                } else {
                    Exit::NothingApplied
                }));
            }
        }
    }
}
