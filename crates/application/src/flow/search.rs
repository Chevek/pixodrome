//! The search for system updates that an attempt to apply needs: the interface leads it, and only its
//! own answer counts. What comes next: [`super::Preliminaries`].

use std::sync::Arc;

use pixodrome_engine::Machine;

use crate::update::last::{LastResult, LastUpdate};
use crate::{SystemUpdates, UpdateSearch, system_updates};

/// A search that the interface leads. To abandon it changes nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchInProgress {
    /// Shared by the copies of this search only: the answer of another one may be old.
    origin: Arc<()>,
    found: Option<UpdateSearch>,
}

impl SearchInProgress {
    pub(super) fn new() -> Self {
        Self {
            origin: Arc::default(),
            found: None,
        }
    }

    /// Asks the repositories, without root. It may take a few minutes, five at most: a window calls
    /// it from a thread of its own.
    pub fn run(&mut self, machine: &dyn Machine) {
        self.found = Some(system_updates(machine));
    }

    /// What `given` found, if it is this search.
    pub(super) fn found(&self, given: Self) -> Option<UpdateSearch> {
        given
            .found
            .filter(|_| Arc::ptr_eq(&self.origin, &given.origin))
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
