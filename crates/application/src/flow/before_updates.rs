//! Before the system updates, whose restart brings the MOK screen if a request still waits for it:
//! the code to have, and what to do without it.

use pixodrome_engine::{Machine, Plan, is_remote_session};

use super::{Answers, CodeAdvice};
use crate::Report;
use crate::next_steps::{NextSteps, without_root};
use crate::update::scheduled::{Scheduled, scheduled};

/// The code of an earlier application, to have before the restart that installs updates.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct CodeBeforeUpdates {
    /// [`CodeAdvice::Find`]: to show, then to ask whether the user has this code, as
    /// [`Self::asks_code`] says.
    /// [`CodeAdvice::AskAgain`]: nothing to ask, as no answer allows this restart.
    /// [`CodeAdvice::LeaveScreen`]: only to show.
    pub advice: CodeAdvice,
    /// The session is remote, and the next restart may bring that screen, whoever asks for it: to
    /// say to a user who has to restart without Pixodrome. Whether to ask about it:
    /// [`Self::asks_presence`].
    pub needs_presence: bool,
    /// Whether this plan asks for what waits again, with a new code.
    will_ask: bool,
    can_ask_again: bool,
    scheduled: Option<Scheduled>,
}

/// What comes after the question about the code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdatesNext {
    /// The updates come first, as usual.
    Updates,
    /// This plan comes first, this time only: it cancels what waits for the MOK screen, and gives
    /// a new code. Otherwise, nothing would ever give one, as the updates always come first.
    ApplyFirst,
    /// Neither: root refuses any application while this update is scheduled. The user has to cancel
    /// it, then to run Pixodrome again.
    CancelScheduled(Scheduled),
    /// Neither, for now: nobody would be in front of the computer, which waits on the MOK screen.
    /// What waits for that screen is not lost. To run Pixodrome again once someone can be there.
    OnceInFront,
    /// Neither: this plan gives no new code. The user has to follow [`CodeBeforeUpdates::advice`].
    FollowAdvice,
}

impl CodeBeforeUpdates {
    /// To ask for each time that updates come before this plan, before anything is downloaded or
    /// restarted. `None` if nothing waits for the MOK screen.
    pub(super) fn new(
        machine: &dyn Machine,
        plan: &Plan,
        before_secure_boot: bool,
    ) -> Option<Self> {
        let report = without_root(plan, machine, Report::default());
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
        let needs_presence = advice.may_bring_screen() && is_remote_session(machine);
        Some(Self {
            advice,
            needs_presence,
            will_ask,
            can_ask_again,
            scheduled: scheduled(machine),
        })
    }

    /// Whether the updates can come next, as far as the code is concerned.
    fn is_ready(&self, code_is_noted: bool) -> bool {
        self.advice.allows_restart() && (!self.advice.holds_restart() || code_is_noted)
    }

    /// Whether to ask if the user has the code: [`Answers::code_is_noted`]. Otherwise, no answer
    /// about it changes what comes next.
    pub fn asks_code(&self) -> bool {
        self.advice.holds_restart()
    }

    /// Whether to ask if the user will be in front of the computer: [`Answers::is_in_front`]. To
    /// call once the user has answered about the code, if it is asked for. Without it, no restart
    /// comes next, whatever this other answer is.
    pub fn asks_presence(&self, code_is_noted: bool) -> bool {
        self.needs_presence && self.is_ready(code_is_noted)
    }

    /// The restart itself is not asked for yet: [`Answers::restart`] changes nothing here.
    pub fn next(&self, answers: Answers) -> UpdatesNext {
        if self.is_ready(answers.code_is_noted) {
            if self.needs_presence && !answers.is_in_front {
                UpdatesNext::OnceInFront
            } else {
                UpdatesNext::Updates
            }
        } else if let Some(scheduled) = self.scheduled.filter(|_| self.can_ask_again) {
            UpdatesNext::CancelScheduled(scheduled)
        } else if self.will_ask {
            UpdatesNext::ApplyFirst
        } else {
            UpdatesNext::FollowAdvice
        }
    }
}
