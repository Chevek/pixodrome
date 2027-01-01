//! Whose update the next start installs, for the user: theirs, or the one that Pixodrome prepared.

use pixodrome_engine::Machine;

use crate::update::last::waits_for_restart;
use crate::update::scheduled::{Scheduled, scheduled};

/// An update that the next start installs, and that an application would cancel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScheduledUpdate {
    OfOther(Scheduled),
    /// Prepared here, or by a tool that took the place of ours meanwhile: the user agreed to
    /// it, and only the restart is missing.
    Ours,
}

impl ScheduledUpdate {
    /// Needs no root.
    pub(super) fn now(machine: &dyn Machine) -> Option<Self> {
        match scheduled(machine)? {
            Scheduled::Updates if waits_for_restart(machine) => Some(Self::Ours),
            other => Some(Self::OfOther(other)),
        }
    }

    pub(super) fn kind(self) -> Scheduled {
        match self {
            Self::OfOther(scheduled) => scheduled,
            Self::Ours => Scheduled::Updates,
        }
    }
}
