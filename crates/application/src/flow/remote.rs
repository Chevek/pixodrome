//! From another computer: what needs the user in front of this one, to say before anything is
//! applied. The rest is where it is decided: [`super::End`], [`super::CodeBeforeUpdates`] and
//! [`super::RestartRequest`], which never restarts into the settings of the firmware from there.

use pixodrome_engine::{FormerKeyStep, Machine, Plan, Warning, is_remote_session};

/// What this plan leads to, before Fedora starts, that only someone in front of the computer can
/// do. Nothing if the session is not remote.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct OnSite {
    /// This plan may ask for a key, to confirm on the MOK screen: to say before the question about
    /// the application, or before the application if this question is not asked. Perhaps for
    /// nothing: only root knows whether Secure Boot already accepts the key.
    pub mok_screen: bool,
    /// The plan names steps in the settings of the firmware: to say with them that they are to be
    /// done in front of the computer.
    pub firmware: bool,
}

impl OnSite {
    pub fn new(machine: &dyn Machine, plan: &Plan) -> Self {
        let to_run = plan.ids_to_run();
        let mok_screen = plan.retained.iter().any(|retained| {
            let modification = retained.modification;
            modification.mok_request.is_some() && to_run.contains(&modification.id.as_str())
        });
        let firmware = plan.warnings.iter().any(|warning| {
            matches!(
                warning,
                Warning::TurnSecureBootBackOn { .. }
                    | Warning::FormerPersonalKey {
                        next: FormerKeyStep::RestoreFactoryKeys,
                        ..
                    }
            )
        });
        if (mok_screen || firmware) && is_remote_session(machine) {
            Self {
                mok_screen,
                firmware,
            }
        } else {
            Self::default()
        }
    }
}
