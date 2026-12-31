//! The uninstallation of software: what leaves and what stays, one question, then its report. No
//! update comes first, and no restart is proposed after it (docs/adr/0013).

use pixodrome_engine::{
    Catalogue, DataFound, Machine, Modification, Step, Uninstall, uninstall_notices,
    uninstall_objections, user_data,
};

use super::Answers;
use crate::session::{self, Ending, Helper, LogCopy};
use crate::uninstall::ARGUMENT;
use crate::update::scheduled::scheduled;
use crate::{Event, GivenFiles, InSession, RefusalReason, SessionExecutor};

/// What the user reads before the question: "Uninstall it?".
#[derive(Debug)]
pub struct Uninstallation<'a> {
    pub software: &'a Modification,
    /// What leaves.
    pub uninstall: &'a Uninstall,
    /// What stays. To say again with the report.
    pub kept: Vec<Kept>,
    /// Those of [`Kept::Data`] that Pixodrome knows of and that are there, with their size.
    pub data: Vec<DataFound>,
    /// What else the user must know. To say again with the report.
    pub notices: Vec<String>,
    catalogue: &'a Catalogue,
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
/// question and any password. It is judged again once the user has agreed.
pub fn uninstall<'a>(
    machine: &dyn Machine,
    catalogue: &'a Catalogue,
    id: &str,
) -> Result<Uninstallation<'a>, Vec<RefusalReason>> {
    let mut reasons = judge(machine, catalogue, id);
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
            data: user_data(uninstall, machine),
            notices: uninstall_notices(uninstall, machine),
            catalogue,
        }),
        _ => Err(reasons),
    }
}

fn judge(machine: &dyn Machine, catalogue: &Catalogue, id: &str) -> Vec<RefusalReason> {
    let run = |script: &str, limit| machine.run(script, limit);
    let objections = uninstall_objections(&[id], catalogue, &run);
    objections.into_iter().map(RefusalReason::List).collect()
}

impl<'a> Uninstallation<'a> {
    /// Whether root removes a part of it. If not, there is no password, and root has no log of it.
    pub fn needs_root(&self) -> bool {
        self.step().needs_root()
    }

    /// `None` unless the user said yes: Enter, or no answer, uninstalls nothing.
    pub fn request(&self, answers: Answers) -> Option<UninstallRequest<'a>> {
        let step = self.step();
        let catalogue = self.catalogue;
        answers
            .uninstall
            .then_some(UninstallRequest { step, catalogue })
    }

    fn step(&self) -> Step<'a> {
        Step::Uninstall(self.software, self.uninstall)
    }
}

/// The user agreed to uninstall this software. Only [`Uninstallation::request`] gives it.
#[derive(Debug)]
pub struct UninstallRequest<'a> {
    step: Step<'a>,
    catalogue: &'a Catalogue,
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
        // Root judges it again by itself. Without root, nobody else would.
        if !self.step.needs_root() {
            let reasons = judge(machine, self.catalogue, self.step.id());
            if !reasons.is_empty() {
                return Ending::Refused(reasons);
            }
        }
        let in_session = InSession {
            steps: vec![self.step],
            modifications: &[],
            machine,
            executor,
            files: GivenFiles::default(),
            left_out: Vec::new(),
        };
        let ids = [self.step.id()];
        session::run(helper, Some(ARGUMENT), &ids, copy, &in_session, on_event)
    }
}
