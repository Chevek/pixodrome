//! The system updates that come before an application: what they take, the agreement of the user,
//! and their preparation, that only [`super::Preliminaries`] gives. What surrounds them is there too.

use pixodrome_engine::Machine;

use super::task::Task;
use crate::session::{Helper, LogCopy};
use crate::transaction::Removed;
use crate::update::conditions::{UpdateNeeds, update_needs};
use crate::update::flatpaks::UserFlatpaks;
use crate::update::session::{Interface, UpdateEnding, update};
use crate::{Event, UpdateOutcome, UpdatePhase};

/// The size of the updates and the space for them, that the interface calculates.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NeedsInProgress {
    /// `None` inside: not known.
    pub(super) task: Task<Option<UpdateNeeds>>,
}

impl NeedsInProgress {
    pub(super) fn new() -> Self {
        Self { task: Task::new() }
    }

    /// Asks DNF, without root and without downloading any package. It may take a while, three
    /// minutes at most: a window calls it from a thread of its own.
    pub fn run(&mut self, machine: &dyn Machine) {
        self.task.end(update_needs(machine));
    }
}

/// What the user accepts of the updates. Without an answer, it is no.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct UpdateAgreement {
    /// To download them now. They are only scheduled after another yes: [`Interface::agrees`].
    pub install: bool,
    /// To download them on this metered connection. Only needed on one: it may cost money.
    pub on_metered: bool,
}

impl UpdateAgreement {
    pub(super) fn is_enough(self, is_metered: bool) -> bool {
        self.install && (self.on_metered || !is_metered)
    }
}

/// The preliminary update, that the user has agreed to prepare.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdatePreparation {
    pub(super) task: Task<Prepared>,
}

/// How the preparation ended, for what comes next.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Prepared {
    pub(super) next: AfterPreparation,
    pub(super) may_have_changed_flatpaks: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum AfterPreparation {
    /// The next start installs the updates.
    Restart,
    /// An update can be announced that DNF cannot install: it must not be in the way.
    GoOn,
    Stop,
}

impl UpdatePreparation {
    pub(super) fn new() -> Self {
        Self { task: Task::new() }
    }

    /// Prepares the updates with the helper, which asks for the password, and schedules them if
    /// [`Interface::agrees`]. It calls the interface back until its end, which may take a long
    /// time: a window calls it from a thread of its own. The ending is only to show: what comes
    /// next, and the restart, come from [`super::Preliminaries::prepared`].
    pub fn run(
        &mut self,
        helper: &dyn Helper,
        copy: Option<LogCopy>,
        flatpaks: &UserFlatpaks,
        interface: &mut dyn Interface,
    ) -> UpdateEnding {
        let mut watched = Watched {
            interface,
            may_have_changed_flatpaks: false,
        };
        let ending = update(helper, copy, flatpaks, &mut watched);
        let next = match &ending {
            UpdateEnding::Finished(report) => match report.outcome {
                UpdateOutcome::Armed => AfterPreparation::Restart,
                UpdateOutcome::NothingToDo => AfterPreparation::GoOn,
                UpdateOutcome::Cancelled
                | UpdateOutcome::Failed { .. }
                | UpdateOutcome::Other(_) => AfterPreparation::Stop,
            },
            UpdateEnding::WithoutReport(_) => AfterPreparation::Stop,
        };
        self.task.end(Prepared {
            next,
            may_have_changed_flatpaks: watched.may_have_changed_flatpaks,
        });
        ending
    }

    /// Whether Flatpaks may already be updated, whatever became of the rest: never to say then that
    /// nothing was changed. Once [`Self::run`] has returned.
    pub fn may_have_changed_flatpaks(&self) -> bool {
        let prepared = self.task.result();
        prepared.is_some_and(|prepared| prepared.may_have_changed_flatpaks)
    }
}

/// The interface, and what has to be known of what it is told.
struct Watched<'a> {
    interface: &'a mut dyn Interface,
    may_have_changed_flatpaks: bool,
}

impl Interface for Watched<'_> {
    fn tell(&mut self, event: &Event) {
        if let Event::UpdatePhase {
            phase: UpdatePhase::UserFlatpaks | UpdatePhase::SystemFlatpaks,
        } = event
        {
            self.may_have_changed_flatpaks = true;
        }
        self.interface.tell(event);
    }

    fn agrees(&mut self, leaving: &[Removed]) -> bool {
        self.interface.agrees(leaving)
    }
}
