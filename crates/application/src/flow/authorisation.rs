//! The authorisation to apply, at the end of the preliminaries: what starts the application, and only
//! for the changes that the user has accepted.

use pixodrome_engine::{Machine, Modification, Plan};

use super::left_out::still_needs_root;
use super::secure_boot::LastReport;
use super::{ScheduledUpdate, left_out};
use crate::in_session::InSession;
use crate::session::{self, Ending, Helper, LogCopy};
use crate::{Event, GivenFiles, SessionExecutor};

/// The user has accepted these changes, and nothing else comes before them. Only
/// [`super::Preliminaries::authorise`] gives it. To use at once: an update could still be scheduled.
pub struct ApplyAuthorisation<'a> {
    pub(super) machine: &'a dyn Machine,
    pub(super) plan: &'a Plan<'a>,
    /// All those of the catalogue.
    pub(super) modifications: &'a [Modification],
    pub(super) files: GivenFiles,
    /// Those that the user has accepted, by identifier.
    pub(super) changes: Vec<String>,
    pub(super) may_have_changed_flatpaks: bool,
    /// Who learns how it ends, if this plan prepares the computer for Secure Boot.
    pub(super) prepares: Option<LastReport>,
}

impl<'a> ApplyAuthorisation<'a> {
    /// The plan that it follows: [`super::Preliminaries::plan`].
    pub fn plan(&self) -> &'a Plan<'a> {
        self.plan
    }

    /// What the user has accepted, by identifier, in the order of the application. Not what is left
    /// out, which only comes in the report. Empty if nothing else remains.
    pub fn changes(&self) -> &[String] {
        &self.changes
    }

    /// Whether root has something to do. If not, there is no password, and root has no log of it.
    pub fn needs_root(&self) -> bool {
        still_needs_root(self.plan, &self.files)
    }

    /// Whether the preliminaries may have updated Flatpaks: never to say then, if the application does
    /// not start, that nothing was changed.
    pub fn may_have_changed_flatpaks(&self) -> bool {
        self.may_have_changed_flatpaks
    }

    /// Applies these changes, and gives each event as it comes. Asks for the password if root has
    /// something to do. What belongs to the session comes then: only after the report of root, which a
    /// stopped application has too. `copy` only stays if the application started. The interface runs
    /// it from a thread of its own if it must stay responsive.
    pub fn send(
        self,
        helper: &dyn Helper,
        executor: &dyn SessionExecutor,
        copy: Option<LogCopy>,
        on_event: &mut dyn FnMut(&Event),
    ) -> Ending {
        let in_session = InSession {
            steps: self.plan.steps_to_run(),
            modifications: self.modifications,
            machine: self.machine,
            executor,
            left_out: left_out(self.plan, &self.files),
            files: self.files,
        };
        let ids = self.plan.ids_to_run();
        if let Some(last) = &self.prepares {
            last.set(None);
        }
        let ending = session::run(helper, None, &ids, copy, &in_session, on_event);
        if let (Some(last), Ending::Finished(report)) = (&self.prepares, &ending) {
            last.set(Some(report));
        }
        ending
    }
}

/// Why nothing may be applied: [`super::Preliminaries::authorise`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuthorisationRefusal {
    /// The plan has nothing to run.
    NothingToApply,
    /// The preliminaries have not let the application go on: most often, system updates come first,
    /// or nobody knows whether some wait.
    UpdatesNotSettled,
    /// The user has not accepted the changes, or this agreement has already served.
    NotAgreed,
    /// The user has accepted another list than the one that would be applied.
    OtherList,
    /// This update was scheduled meanwhile, and root would have to cancel it.
    UpdateScheduled(ScheduledUpdate),
}
