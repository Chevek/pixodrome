//! The code of the MOK screen: what the user has to do with it before the restart. Its value
//! never comes here: only the interface receives it, in [`crate::Event::MokCode`], and shows it.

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
    /// After [`crate::session::Ending::Interrupted`], for an interface that then shows no
    /// [`super::End`]: nothing says what was asked for. `None` if there was no code.
    /// `gave_code`: [`super::EndInputs::gave_mok_code`].
    pub fn without_report(gave_code: bool) -> Option<Self> {
        gave_code.then_some(Self::AskAgain { is_earlier: false })
    }

    /// `None` if there is no code to speak of. `gave_code`: [`super::EndInputs::gave_mok_code`].
    pub(super) fn new(
        steps: &NextSteps,
        report: &Report,
        gave_code: bool,
        before_secure_boot: bool,
    ) -> Option<Self> {
        let if_lost = if before_secure_boot {
            LostCode::KeyBeforeSecureBoot
        } else if steps.gives_new_mok_code {
            LostCode::AskedAgain
        } else {
            LostCode::KeyLater
        };
        // The report has it whenever there was a code. Without a report, only the interface knows.
        if let Some(screen) = &report.mok_screen {
            return Some(if screen.requests.is_empty() {
                Self::Forget
            } else if screen.code_is_certain {
                let requests = screen.requests.clone();
                Self::WriteDown { requests, if_lost }
            } else {
                Self::AskAgain { is_earlier: false }
            });
        }
        if let Some(advice) = Self::without_report(gave_code) {
            return Some(advice);
        }
        let earlier = steps.earlier_mok_screen?;
        Some(if earlier.code_is_certain {
            let requests = earlier.requests.clone();
            Self::Find { requests, if_lost }
        } else {
            Self::AskAgain { is_earlier: true }
        })
    }

    /// Whether the restart waits until the user says to have the code. The only place that
    /// decides it.
    pub(super) fn holds_restart(&self) -> bool {
        match self {
            Self::WriteDown { .. } | Self::Find { .. } => true,
            Self::Forget => false,
            // The advice is to run this application again first, but the restart is proposed at
            // once all the same. To change after this move: docs/feuille-de-route.md.
            Self::AskAgain { is_earlier } => *is_earlier,
        }
    }
}
