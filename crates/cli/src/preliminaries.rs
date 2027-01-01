//! `pixodrome-cli apply`, before the application: shows each step of the preliminaries, asks what
//! it waits for and gives the answer. The flow decides what comes next, and in what order.

use std::io::{self, Write};

use pixodrome_application::flow::{
    Answers, BuildBeforeRestart, Preliminaries, PreliminaryInputs, PreliminaryStep, ScheduledUpdate,
};

use crate::apply::Situation;
use crate::driver_module::write_nothing_allowed;
use crate::{Exit, Session};
use crate::{
    background_build, code_before_updates, firmware_updates, scheduled, search,
    unfinished_before_updates,
};

/// Where the steps lead.
pub enum Reached {
    /// System updates come first: to install, with the questions that come before.
    UpdatesToInstall,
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
            PreliminaryStep::FirmwareUpdates(updates) => {
                firmware_updates::announce(situation, &updates, output)?;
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
            PreliminaryStep::AgreedRestart(request) => {
                search::restart(situation, &request, session, output)?;
            }
            PreliminaryStep::Search(mut search) => {
                search::write_start(output)?;
                search.run(situation.machine);
                preliminaries.searched(search);
            }
            PreliminaryStep::Searched { last, unreachable } => {
                search::write_end(situation, last.as_ref(), &unreachable, output)?;
            }
            PreliminaryStep::HeldBack { held, all_answered } => {
                search::write_only_held_back(situation, &held, all_answered, output)?;
            }
            PreliminaryStep::ChangedPackages {
                names,
                is_restart_advised,
            } => {
                search::write_changed(situation, &names, is_restart_advised, output)?;
                if is_restart_advised && !confirmed {
                    preliminaries.answer(Answers {
                        restart: search::asks_restart(situation, session, output)?,
                        ..Answers::default()
                    });
                }
            }
            PreliminaryStep::UpdatesCanWait => search::write_can_wait(situation, output)?,
            PreliminaryStep::UnknownUpdates { cause, can_wait } => {
                search::write_unknown(situation, &cause, can_wait, output)?;
                if !can_wait && search::asks_again(situation, confirmed, session, output)? {
                    preliminaries.search_again();
                }
            }
            PreliminaryStep::UpdatesToInstall => return Ok(Reached::UpdatesToInstall),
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
