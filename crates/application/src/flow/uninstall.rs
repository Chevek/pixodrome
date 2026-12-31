//! The uninstallation of software: what leaves and what stays, one question, then its report. No
//! update comes first, and no restart is proposed after it (docs/adr/0013).

use pixodrome_engine::{
    Catalogue, DataFound, Machine, Modification, Uninstall, uninstall_objections, user_data,
};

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
    /// Those of [`Kept::Data`] that Pixodrome knows of and that are there, with their size.
    pub data: Vec<DataFound>,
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
    if reasons.is_empty() && scheduled(machine).is_some() {
        reasons.push(RefusalReason::OtherUpdateScheduled);
    }
    let mut modifications = catalogue.modifications.iter();
    let software = modifications.find(|modification| modification.id == id);
    let found = software.and_then(|software| Some((software, software.uninstall.as_ref()?)));
    match found {
        Some((software, uninstall)) if reasons.is_empty() => Ok(Uninstallation {
            software,
            uninstall,
            kept: vec![Kept::Data, Kept::Libraries],
            data: user_data(uninstall, machine),
        }),
        _ => Err(reasons),
    }
}

impl Uninstallation<'_> {
    /// `None` unless the user said yes: Enter, or no answer, uninstalls nothing.
    pub fn request(&self, answers: Answers) -> Option<UninstallRequest> {
        answers.uninstall.then(|| UninstallRequest {
            id: self.software.id.clone(),
        })
    }
}

/// The user agreed to uninstall this software. Only [`Uninstallation::request`] gives it.
#[derive(Debug)]
pub struct UninstallRequest {
    id: String,
}

impl UninstallRequest {
    /// Asks for the password, uninstalls, and gives each event as it comes: see
    /// [`session::apply`].
    pub fn send(
        self,
        helper: &dyn Helper,
        machine: &dyn Machine,
        executor: &dyn SessionExecutor,
        copy: Option<LogCopy>,
        on_event: &mut dyn FnMut(&Event),
    ) -> Ending {
        let in_session = InSession {
            modifications: Vec::new(),
            machine,
            executor,
        };
        session::apply(helper, &[ARGUMENT, &self.id], copy, &in_session, on_event)
    }
}
