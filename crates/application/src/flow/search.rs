//! The search for system updates that an attempt to apply needs: the interface leads it, and only its
//! own answer counts. What comes next: [`super::Preliminaries`].

use pixodrome_engine::Machine;

use super::task::Task;
use crate::update::last::{LastResult, LastUpdate};
use crate::updates::system_updates;
use crate::{SystemUpdates, UpdateSearch};

/// A search that the interface leads. To abandon it changes nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchInProgress {
    pub(super) task: Task<UpdateSearch>,
}

impl SearchInProgress {
    pub(super) fn new() -> Self {
        Self { task: Task::new() }
    }

    /// Asks the repositories, without root. It may take a few minutes, five at most: a window calls
    /// it from a thread of its own.
    pub fn run(&mut self, machine: &dyn Machine) {
        self.task.end(system_updates(machine));
    }
}

/// Whether the last updates are enough for an application to start, even if others came out since,
/// or if nobody knows.
pub(super) fn is_recent(last: Option<&LastUpdate>) -> bool {
    let result = last.map(|last| &last.result);
    matches!(result, Some(LastResult::Installed { is_recent: true }))
}

/// An older success, or an older problem once everything is up to date, says nothing about this
/// computer now.
pub(super) fn is_worth_telling(last: &LastUpdate, updates: &SystemUpdates) -> bool {
    match last.result {
        LastResult::Installed { is_recent } => is_recent,
        LastResult::Failed { .. } | LastResult::NotRun => {
            !matches!(updates, SystemUpdates::None | SystemUpdates::HeldBack(_))
        }
    }
}
