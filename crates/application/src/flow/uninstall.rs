//! The uninstallation of software: what leaves and what stays, one question, then its report. No
//! update comes first, and no restart is proposed after it (docs/adr/0013).

use pixodrome_engine::{
    Catalogue, DataFound, Machine, Modification, Objection, Step, Uninstall, notices_here,
    uninstall_objections, uninstalled_with, user_data,
};

use super::Answers;
use crate::in_session::InSession;
use crate::session::{self, Ending, Helper, LogCopy};
use crate::uninstall::ARGUMENT;
use crate::update::scheduled::scheduled;
use crate::{Event, GivenFiles, RefusalReason, SessionExecutor};

/// What the user reads before the question: "Uninstall it?".
#[derive(Debug)]
pub struct Uninstallation<'a> {
    /// The one that the user named, then what accompanies it and is there. All of it leaves.
    pub software: Vec<Leaving<'a>>,
    /// What stays. To say again with the report.
    pub kept: Vec<Kept>,
    /// Those of [`Kept::Data`] that Pixodrome knows of and that are there, with their size.
    pub data: Vec<DataFound>,
    /// What else the user must know. To say again with the report.
    pub notices: Vec<String>,
    catalogue: &'a Catalogue,
}

/// Software that leaves, and what removes it.
#[derive(Debug, Clone, Copy)]
pub struct Leaving<'a> {
    pub software: &'a Modification,
    pub uninstall: &'a Uninstall,
}

impl<'a> Leaving<'a> {
    fn of(step: Step<'a>) -> Option<Self> {
        match step {
            Step::Uninstall(software, uninstall) => Some(Self {
                software,
                uninstall,
            }),
            Step::Modification(_) | Step::Leftover(..) => None,
        }
    }

    fn step(&self) -> Step<'a> {
        Step::Uninstall(self.software, self.uninstall)
    }
}

/// What an uninstallation leaves on the computer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kept {
    /// The files and the settings of the user.
    Data,
    /// Those that came with it, even if nothing needs them any more.
    Libraries,
}

/// Prepares the uninstallation of this software and of what accompanies it, or tells what prevents
/// it, before any question and any password. It is judged again once the user has agreed.
pub fn uninstall<'a>(
    machine: &dyn Machine,
    catalogue: &'a Catalogue,
    id: &str,
) -> Result<Uninstallation<'a>, Vec<RefusalReason>> {
    let run = |script: &str, limit| machine.run(script, limit);
    judge(machine, catalogue, &[id])?;
    let with = uninstalled_with(id, catalogue, &run).map_err(refused)?;
    let ids = [id].into_iter().chain(with.iter().map(|m| m.id.as_str()));
    let steps = ids.filter_map(|id| catalogue.uninstall_step(id));
    let software = Vec::from_iter(steps.filter_map(Leaving::of));
    let needs_root = software.iter().any(|one| one.step().needs_root());
    // Without root, no package changes: that update stays as it is.
    if needs_root && scheduled(machine).is_some() {
        return Err(vec![RefusalReason::OtherUpdateScheduled]);
    }
    let uninstalls = || software.iter().map(|one| one.uninstall);
    Ok(Uninstallation {
        kept: if needs_root {
            vec![Kept::Data, Kept::Libraries]
        } else {
            vec![Kept::Data]
        },
        data: uninstalls().flat_map(|u| user_data(u, machine)).collect(),
        notices: uninstalls()
            .flat_map(|u| notices_here(&u.notices, machine))
            .collect(),
        software,
        catalogue,
    })
}

fn judge(
    machine: &dyn Machine,
    catalogue: &Catalogue,
    ids: &[&str],
) -> Result<(), Vec<RefusalReason>> {
    let run = |script: &str, limit| machine.run(script, limit);
    let objections = uninstall_objections(ids, catalogue, &run);
    if objections.is_empty() {
        Ok(())
    } else {
        Err(refused(objections))
    }
}

fn refused(objections: Vec<Objection>) -> Vec<RefusalReason> {
    objections.into_iter().map(RefusalReason::List).collect()
}

impl<'a> Uninstallation<'a> {
    /// Whether root removes a part of it. If not, there is no password, and root has no log of it.
    pub fn needs_root(&self) -> bool {
        self.steps().iter().any(Step::needs_root)
    }

    /// `None` unless the user said yes: Enter, or no answer, uninstalls nothing.
    pub fn request(&self, answers: Answers) -> Option<UninstallRequest<'a>> {
        let steps = self.steps();
        let catalogue = self.catalogue;
        answers
            .uninstall
            .then_some(UninstallRequest { steps, catalogue })
    }

    fn steps(&self) -> Vec<Step<'a>> {
        self.software.iter().map(Leaving::step).collect()
    }
}

/// The user agreed to uninstall this software. Only [`Uninstallation::request`] gives it.
#[derive(Debug)]
pub struct UninstallRequest<'a> {
    steps: Vec<Step<'a>>,
    catalogue: &'a Catalogue,
}

impl UninstallRequest<'_> {
    /// Asks for the password if root has something to remove, uninstalls, and gives each event as
    /// it comes, as [`super::ApplyAuthorisation::send`] does. Without the password, nothing leaves.
    pub fn send(
        self,
        helper: &dyn Helper,
        machine: &dyn Machine,
        executor: &dyn SessionExecutor,
        copy: Option<LogCopy>,
        on_event: &mut dyn FnMut(&Event),
    ) -> Ending {
        // Root judges by itself what it removes, and only that. Nobody else would judge the rest.
        let alone = self.steps.iter().filter(|step| !step.needs_root());
        let alone = Vec::from_iter(alone.map(Step::id));
        if let Err(reasons) = judge(machine, self.catalogue, &alone) {
            return Ending::Refused(reasons);
        }
        let ids = Vec::from_iter(self.steps.iter().map(Step::id));
        let in_session = InSession {
            steps: self.steps.clone(),
            modifications: &[],
            machine,
            executor,
            files: GivenFiles::default(),
            left_out: Vec::new(),
        };
        session::run(helper, Some(ARGUMENT), &ids, copy, &in_session, on_event)
    }
}
