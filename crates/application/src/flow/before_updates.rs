//! Before the system updates, whose restart brings the MOK screen if a request still waits for it:
//! the code to have, and what to do without it.

use pixodrome_engine::{Machine, Plan};

use super::{CodeAdvice, LostCode};
use crate::next_steps::{NextSteps, without_application};
use crate::update::scheduled::scheduled;

/// The code of an earlier application, to have before the restart that installs updates.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct CodeBeforeUpdates {
    /// [`CodeAdvice::Find`]: to show, then to ask whether the user has this code.
    /// [`CodeAdvice::AskAgain`]: nothing to ask, as no answer allows this restart.
    pub advice: CodeAdvice,
    gives_new_code: bool,
    is_scheduled: bool,
}

/// What comes after the question about the code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdatesNext {
    /// The updates come first, as usual.
    Updates,
    /// This plan comes first, this time only: it cancels what waits for the MOK screen, and gives
    /// a new code. Otherwise, nothing would ever give one, as the updates always come first.
    ApplyFirst,
    /// Neither: root refuses any application while an update is scheduled. The user has to cancel
    /// it, then to run Pixodrome again.
    CancelScheduled,
    /// Neither: this plan gives no new code. The user has to follow [`CodeBeforeUpdates::advice`].
    FollowAdvice,
}

impl CodeBeforeUpdates {
    /// To ask for each time that updates come before this plan, before anything is downloaded or
    /// restarted. `None` if nothing waits for the MOK screen.
    pub fn new(machine: &dyn Machine, plan: &Plan, before_secure_boot: bool) -> Option<Self> {
        let report = without_application(plan, machine);
        let steps = NextSteps::new(plan, &report);
        steps
            .earlier_mok_screen
            .filter(|screen| !screen.requests.is_empty())?;
        let to_run = plan.ids_to_run();
        let gives_new_code = plan.retained.iter().any(|retained| {
            let modification = retained.modification;
            modification.mok_request.is_some() && to_run.contains(&modification.id.as_str())
        });
        let mut advice = CodeAdvice::new(&steps, &report, before_secure_boot)?;
        if let CodeAdvice::Find { if_lost, .. } = &mut advice
            && gives_new_code
        {
            *if_lost = LostCode::AskedAgain;
        }
        Some(Self {
            advice,
            gives_new_code,
            is_scheduled: scheduled(machine).is_some(),
        })
    }

    /// `code_is_noted`: whether the user says to have the code. Without an answer, it is no.
    pub fn next(&self, code_is_noted: bool) -> UpdatesNext {
        if code_is_noted && self.advice.allows_restart() {
            UpdatesNext::Updates
        } else if self.is_scheduled {
            UpdatesNext::CancelScheduled
        } else if self.gives_new_code {
            UpdatesNext::ApplyFirst
        } else {
            UpdatesNext::FollowAdvice
        }
    }
}
