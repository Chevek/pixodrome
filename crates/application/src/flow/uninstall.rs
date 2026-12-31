//! The uninstallation of software: what leaves and what stays, one question, then its report. No
//! update comes first, and no restart is proposed after it (docs/adr/0013).

use pixodrome_engine::{Catalogue, Machine, Modification, Step, Uninstall, uninstall_objections};

use super::Answers;
use crate::session::{self, Ending, Helper, LogCopy};
use crate::uninstall::ARGUMENT;
use crate::update::scheduled::scheduled;
use crate::{Event, InSession, RefusalReason, SessionExecutor};

/// What the user reads before the question: "Uninstall it?".
#[derive(Debug)]
pub struct Uninstallation<'a> {
    pub software: &'a Modification,
    /// What leaves.
    pub uninstall: &'a Uninstall,
    /// What stays. To say again with the report.
    pub kept: Vec<Kept>,
}

/// What an uninstallation leaves on the computer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kept {
    /// The files and the settings of the user.
    Data,
    /// Those that came with it, even if nothing needs them any more.
    Libraries,
}

/// Prepares the uninstallation of this software, or tells all that prevents it, before any
/// question and any password. The root helper judges it again.
pub fn uninstall<'a>(
    machine: &dyn Machine,
    catalogue: &'a Catalogue,
    id: &str,
) -> Result<Uninstallation<'a>, Vec<RefusalReason>> {
    let run = |script: &str, limit| machine.run(script, limit);
    let objections = uninstall_objections(&[id], catalogue, &run);
    let mut reasons: Vec<_> = objections.into_iter().map(RefusalReason::List).collect();
    let step = catalogue.uninstall_step(id);
    let needs_root = step.is_some_and(|step| step.needs_root());
    // Without root, no package changes: that update stays as it is.
    if reasons.is_empty() && needs_root && scheduled(machine).is_some() {
        reasons.push(RefusalReason::OtherUpdateScheduled);
    }
    match step {
        Some(Step::Uninstall(software, uninstall)) if reasons.is_empty() => Ok(Uninstallation {
            software,
            uninstall,
            kept: if needs_root {
                vec![Kept::Data, Kept::Libraries]
            } else {
                vec![Kept::Data]
            },
        }),
        _ => Err(reasons),
    }
}

impl<'a> Uninstallation<'a> {
    /// Whether root removes a part of it. If not, there is no password, and root has no log of it.
    pub fn needs_root(&self) -> bool {
        self.step().needs_root()
    }

    /// `None` unless the user said yes: Enter, or no answer, uninstalls nothing.
    pub fn request(&self, answers: Answers) -> Option<UninstallRequest<'a>> {
        let step = self.step();
        answers.uninstall.then_some(UninstallRequest { step })
    }

    fn step(&self) -> Step<'a> {
        Step::Uninstall(self.software, self.uninstall)
    }
}

/// The user agreed to uninstall this software. Only [`Uninstallation::request`] gives it.
#[derive(Debug)]
pub struct UninstallRequest<'a> {
    step: Step<'a>,
}

impl UninstallRequest<'_> {
    /// Asks for the password if root has something to remove, uninstalls, and gives each event as
    /// it comes: see [`session::apply`].
    pub fn send(
        self,
        helper: &dyn Helper,
        machine: &dyn Machine,
        executor: &dyn SessionExecutor,
        copy: Option<LogCopy>,
        on_event: &mut dyn FnMut(&Event),
    ) -> Ending {
        let in_session = InSession {
            steps: vec![self.step],
            modifications: &[],
            machine,
            executor,
        };
        let ids = [self.step.id()];
        session::run(helper, Some(ARGUMENT), &ids, copy, &in_session, on_event)
    }
}
