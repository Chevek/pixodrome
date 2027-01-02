//! Before the system updates, whose restart is the next start: what this start needs, and that an
//! earlier application left unfinished.

use pixodrome_engine::{Machine, Plan};

use crate::Report;
use crate::next_steps::NextSteps;
use crate::update::scheduled::{Scheduled, scheduled};

/// What comes instead of the updates: their restart could leave this computer without a start or a
/// display. A closed list. The modifications are given by identifier.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UnfinishedBeforeUpdates {
    /// This plan applies all of these again: it comes before the updates, this time only. To say,
    /// and to run Pixodrome again for the updates after the restart that follows.
    ApplyFirst { ids: Vec<String> },
    /// This plan would, but root refuses any application while an update is scheduled. The user
    /// has to cancel it, then to run Pixodrome again.
    CancelScheduled {
        ids: Vec<String>,
        scheduled: Scheduled,
    },
    /// This plan does not apply these again, perhaps among others that it does: nothing to
    /// propose, neither the plan, nor the updates, nor a restart.
    NotAppliedAgain { ids: Vec<String> },
}

impl UnfinishedBeforeUpdates {
    /// To ask for each time that updates come before this plan, to install or already scheduled,
    /// before anything is downloaded or restarted, and before [`super::CodeBeforeUpdates`]: no
    /// restart comes next, so there is nothing to ask about the code of the MOK screen. `None` if
    /// the updates come first, as usual.
    ///
    /// For the same reason as [`super::Remaining::Unfinished`] at the end: an application waits for
    /// a restart, and a step that it needs did not succeed.
    pub(super) fn new(machine: &dyn Machine, plan: &Plan) -> Option<Self> {
        Self::with_scheduled(plan, scheduled(machine))
    }

    /// The same, once it is known which update is scheduled: never [`Self::ApplyFirst`] then.
    pub(super) fn with_scheduled(plan: &Plan, scheduled: Option<Scheduled>) -> Option<Self> {
        let steps = NextSteps::new(plan, &Report::default());
        let is_restart_wanted = steps.expected.is_some_and(|expected| expected.is_wanted());
        if !is_restart_wanted || steps.unfinished.is_empty() {
            return None;
        }
        let to_run = plan.ids_to_run();
        let owned = |ids: Vec<&str>| ids.into_iter().map(str::to_owned).collect();
        let (again, left): (Vec<_>, Vec<_>) = steps
            .unfinished
            .into_iter()
            .partition(|id| to_run.contains(id));
        Some(if !left.is_empty() {
            Self::NotAppliedAgain { ids: owned(left) }
        } else if let Some(scheduled) = scheduled {
            let ids = owned(again);
            Self::CancelScheduled { ids, scheduled }
        } else {
            Self::ApplyFirst { ids: owned(again) }
        })
    }
}
