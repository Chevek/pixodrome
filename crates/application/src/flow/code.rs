//! The code of the MOK screen: what the user has to do with it before the restart. Its value
//! never comes here: only the interface receives it, in [`crate::Event::MokCode`], and shows it.

use pixodrome_engine::{Plan, SecureBootState};

use crate::next_steps::NextSteps;
use crate::{MokRequest, Report};

/// What to do with the code. Without it, the requests are lost at the next start.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CodeAdvice {
    /// This application gave it: to show again and to write down, with the steps of the MOK
    /// screen.
    WriteDown {
        /// In the order to follow on that screen.
        requests: Vec<MokRequest>,
        if_lost: LostCode,
    },
    /// An earlier application gave it, and Pixodrome no longer knows it: to find it again, with
    /// the same steps.
    Find {
        requests: Vec<MokRequest>,
        if_lost: LostCode,
    },
    /// That screen will not come: nothing was recorded for it.
    Forget,
    /// That screen may come, and ask for another code than the last one: to run Pixodrome again
    /// before the restart, with the same choices, which cancels what waits and gives a new code.
    /// As for [`LostCode::AskedAgain`], with those that the warning adds.
    AskAgain {
        /// An earlier application gave the last code. If not, this one did: to show it again, as
        /// that screen may ask for it.
        is_earlier: bool,
    },
    /// The same, but nothing would give a new code, and nothing needs the key while Secure Boot is
    /// off: to restart, and to leave that screen without a code if it comes. Pixodrome asks for the
    /// key again once it is needed.
    LeaveScreen,
}

/// If the user loses the code of the MOK screen before the restart.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LostCode {
    /// The same choices give a new one, with those that
    /// [`pixodrome_engine::Warning::EacEntryLater`] adds, if any.
    AskedAgain,
    /// That screen can be left without the code: the key only counts with Secure Boot, off for
    /// now.
    KeyLater,
    /// The same, but the user is about to turn Secure Boot on: the key is to be asked for again
    /// before that.
    KeyBeforeSecureBoot,
}

impl CodeAdvice {
    /// After an application without a report, as [`crate::session::Ending::Interrupted`]: there is
    /// no [`super::End`] then, and nothing says what was asked for. `None` if there was no code.
    /// `gave_code`: whether this application sent [`crate::Event::MokCode`].
    pub fn without_report(gave_code: bool) -> Option<Self> {
        gave_code.then_some(Self::AskAgain { is_earlier: false })
    }

    /// `None` if there is no code to speak of. `gives_new_code`: whether running Pixodrome again
    /// would give another.
    pub(super) fn new(
        plan: &Plan,
        steps: &NextSteps,
        report: &Report,
        gives_new_code: bool,
        before_secure_boot: bool,
    ) -> Option<Self> {
        let if_lost = if before_secure_boot {
            LostCode::KeyBeforeSecureBoot
        } else if gives_new_code {
            LostCode::AskedAgain
        } else {
            LostCode::KeyLater
        };
        let state = plan
            .secure_boot
            .as_ref()
            .map(|secure_boot| secure_boot.state);
        let needs_key = matches!(
            state,
            Some(SecureBootState::On | SecureBootState::Undetermined)
        );
        let uncertain = |is_earlier| {
            if needs_key || gives_new_code {
                Self::AskAgain { is_earlier }
            } else {
                Self::LeaveScreen
            }
        };
        // The report has it whenever this application gave a code.
        if let Some(screen) = &report.mok_screen {
            return Some(if screen.requests.is_empty() {
                Self::Forget
            } else if screen.code_is_certain {
                let requests = screen.requests.clone();
                Self::WriteDown { requests, if_lost }
            } else {
                uncertain(false)
            });
        }
        let earlier = steps.earlier_mok_screen?;
        Some(if earlier.code_is_certain {
            let requests = earlier.requests.clone();
            Self::Find { requests, if_lost }
        } else {
            uncertain(true)
        })
    }

    /// Whether the restart can be proposed. Not with an uncertain code: even a user who has it
    /// could lose the requests.
    pub(super) fn allows_restart(&self) -> bool {
        !matches!(self, Self::AskAgain { .. })
    }

    /// Whether that screen may come at the next start. It waits there without a countdown, so
    /// someone has to be in front of the computer.
    pub(super) fn may_bring_screen(&self) -> bool {
        match self {
            Self::WriteDown { .. }
            | Self::Find { .. }
            | Self::AskAgain { .. }
            | Self::LeaveScreen => true,
            Self::Forget => false,
        }
    }

    /// Whether the restart waits until the user says to have the code.
    pub(super) fn holds_restart(&self) -> bool {
        matches!(self, Self::WriteDown { .. } | Self::Find { .. })
    }
}
