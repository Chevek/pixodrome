//! `pixodrome-cli apply`, before the application: shows each step of the preliminaries, asks what
//! it waits for and gives the answer. The flow decides what comes next, and in what order.

use std::io::{self, Write};

use pixodrome_application::flow::{
    Answers, BuildBeforeRestart, Preliminaries, PreliminaryInputs, PreliminaryStep,
};

use crate::apply::{Situation, counted};
use crate::driver_module::write_nothing_allowed;
use crate::flatpaks::Flatpaks;
use crate::style::Styles;
use crate::{Exit, Session};
use crate::{
    background_build, code_before_updates, downloaded_file, firmware_updates, remote, scheduled,
    search, unfinished_before_updates, update, update_conditions,
};

/// Where the steps lead.
pub enum Reached {
    /// Nothing else comes before the application.
    Ready,
    /// There is nothing to apply, and nothing was asked about it.
    NothingToApply,
    /// The command ends there, and the user knows why.
    Ends(Exit),
}

/// With `--yes`, nobody answers: that only accepts the application, whatever is left of it.
pub fn start<'a>(situation: &Situation<'a>, confirmed: bool) -> Preliminaries<'a> {
    let inputs = PreliminaryInputs {
        plan: situation.plan,
        choices: situation.choices,
        offered: situation.offered,
        catalogue: situation.catalogue,
        analysis: situation.analysis,
        // A command line has no button: the list is always asked about.
        agreed_on: None,
        later: situation.later,
        before_secure_boot: situation.before_secure_boot,
        is_attended: !confirmed,
    };
    Preliminaries::new(situation.machine, inputs)
}

/// Leads them until their last step. Without `_` here: a new step must not
/// compile before it is shown.
#[deny(clippy::wildcard_enum_match_arm)]
pub fn follow(
    preliminaries: &mut Preliminaries,
    situation: &Situation,
    confirmed: bool,
    session: &mut Session,
    output: &mut dyn Write,
    errors: &mut dyn Write,
) -> io::Result<Reached> {
    let styles = situation.styles;
    loop {
        let step = preliminaries.next_step();
        // `change.rs` still asks for the rest itself.
        if situation.before_secure_boot && comes_after_updates(&step) {
            return Ok(Reached::Ready);
        }
        match step {
            PreliminaryStep::NothingAllowed => {
                write_nothing_allowed(situation, output)?;
                return Ok(Reached::Ends(Exit::NothingApplied));
            }
            PreliminaryStep::FirmwareUpdates(updates) => {
                firmware_updates::announce(situation, &updates, output)?;
            }
            PreliminaryStep::RepairCancels(update) => {
                scheduled::warn_of_loss(situation, update, confirmed, output)?;
            }
            PreliminaryStep::Unfinished {
                unfinished,
                scheduled,
            } => {
                unfinished_before_updates::write(
                    situation,
                    &unfinished,
                    scheduled,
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
                if let Some(code) = code {
                    let answers = code_before_updates::ask(situation, &code, session, output)?;
                    preliminaries.answer(answers);
                }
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
            PreliminaryStep::UpdatesFirst if confirmed => {
                update::write_own_update(situation, output)?;
            }
            // Said with what they take, once the restart is known to be possible.
            PreliminaryStep::UpdatesFirst => {}
            PreliminaryStep::CodeBeforeUpdates(code) if confirmed => {
                remote::warn_of_own_restart(&code, output, styles)?;
            }
            PreliminaryStep::CodeBeforeUpdates(code) => {
                let answers = code_before_updates::ask(situation, &code, session, output)?;
                preliminaries.answer(answers);
            }
            PreliminaryStep::CalculateNeeds {
                mut needs,
                replaced_fedora,
            } => {
                update::write_updates_first(styles, replaced_fedora.as_deref(), output)?;
                update_conditions::write_calculating(output)?;
                needs.run(situation.machine);
                preliminaries.calculated(needs);
            }
            PreliminaryStep::NotEnoughSpace(needs) => {
                update_conditions::write_not_enough_space(styles, &needs, output)?;
            }
            PreliminaryStep::ProposedUpdates {
                download,
                updates_flatpaks,
                is_metered,
            } => {
                let agreement = update::ask_agreement(
                    styles,
                    download,
                    updates_flatpaks,
                    is_metered,
                    session,
                    output,
                )?;
                preliminaries.agree(agreement);
            }
            PreliminaryStep::PrepareUpdates {
                mut preparation,
                needs_presence,
            } => {
                update::prepare(
                    situation,
                    &mut preparation,
                    needs_presence,
                    session,
                    output,
                    errors,
                )?;
                preliminaries.prepared(preparation);
            }
            PreliminaryStep::Files => {
                let files = if confirmed {
                    downloaded_file::leave_out(situation, output)?
                } else {
                    let unchanged = Flatpaks::of(preliminaries).nothing_was("changed");
                    downloaded_file::ask(situation, &unchanged, session, output)?
                };
                preliminaries.given(files);
            }
            PreliminaryStep::MokScreenOnSite => remote::write_mok_screen(styles, output)?,
            PreliminaryStep::FinalAgreement { changes } => {
                if confirmed || agrees(styles, changes.len(), session, output)? {
                    preliminaries.accept(changes);
                } else {
                    let unchanged = Flatpaks::of(preliminaries).nothing_was("changed");
                    writeln!(output, "\n{unchanged}")?;
                }
            }
            PreliminaryStep::NothingToApply => return Ok(Reached::NothingToApply),
            PreliminaryStep::Ready => return Ok(Reached::Ready),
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

fn comes_after_updates(step: &PreliminaryStep) -> bool {
    matches!(
        step,
        PreliminaryStep::Files
            | PreliminaryStep::MokScreenOnSite
            | PreliminaryStep::FinalAgreement { .. }
    )
}

/// The last question before the application.
fn agrees(
    styles: Styles,
    count: usize,
    session: &mut Session,
    output: &mut dyn Write,
) -> io::Result<bool> {
    let question = format!("Apply {} to this computer? [y/N]", counted(count));
    update::asks(output, styles, &question, session.input)
}
