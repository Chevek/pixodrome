//! Before the system updates, whose restart brings the MOK screen if a request still waits for it:
//! the code to have, and what to do without it.

use pixodrome_engine::{Machine, Plan};

use super::CodeAdvice;
use crate::next_steps::{NextSteps, without_application};
use crate::update::scheduled::scheduled;

/// The code of an earlier application, to have before the restart that installs updates.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct CodeBeforeUpdates {
    /// [`CodeAdvice::Find`]: to show, then to ask whether the user has this code.
    /// [`CodeAdvice::AskAgain`]: nothing to ask, as no answer allows this restart.
    /// [`CodeAdvice::LeaveScreen`]: only to show.
    pub advice: CodeAdvice,
    /// Whether this plan asks for what waits again, with a new code.
    will_ask: bool,
    can_ask_again: bool,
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
        let screen = steps.earlier_mok_screen?;
        if screen.requests.is_empty() {
            return None;
        }
        let to_run = plan.ids_to_run();
        let will_ask = plan.retained.iter().any(|retained| {
            let modification = retained.modification;
            let id = &modification.id;
            // With a certain code, what gave it: another one may find its key already accepted.
            // Otherwise, nobody knows which one failed.
            let gave_code = steps.expected.is_some_and(|e| e.modifications.contains(id));
            modification.mok_request.is_some()
                && to_run.contains(&id.as_str())
                && (gave_code || !screen.code_is_certain)
        });
        let can_ask_again = will_ask || steps.gives_new_mok_code;
        let advice = CodeAdvice::new(plan, &steps, &report, can_ask_again, before_secure_boot)?;
        Some(Self {
            advice,
            will_ask,
            can_ask_again,
            is_scheduled: scheduled(machine).is_some(),
        })
    }

    /// `code_is_noted`: whether the user says to have the code. Without an answer, it is no.
    pub fn next(&self, code_is_noted: bool) -> UpdatesNext {
        let is_ready = !self.advice.holds_restart() || code_is_noted;
        if self.advice.allows_restart() && is_ready {
            UpdatesNext::Updates
        } else if self.is_scheduled && self.can_ask_again {
            UpdatesNext::CancelScheduled
        } else if self.will_ask {
            UpdatesNext::ApplyFirst
        } else {
            UpdatesNext::FollowAdvice
        }
    }
}
