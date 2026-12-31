//! From another computer: what needs the user in front of this one, to say before anything is
//! applied. The rest is where it is decided: [`super::End`], [`super::CodeBeforeUpdates`] and
//! [`super::RestartRequest`], which never restarts into the settings of the firmware from there.

use pixodrome_engine::{
    Answer, EacCheck, EacCondition, EacState, EacSubject, FormerKeyStep, Machine, Plan,
    SecureBootState, Startup, Warning, is_remote_session,
};

/// What this plan, or the corrections of the EAC check, lead to before Fedora starts, that only
/// someone in front of the computer can do. Nothing if the session is not remote.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[non_exhaustive]
pub struct OnSite {
    /// This plan may ask for a key, to confirm on the MOK screen: to say before the question about
    /// the application, or before the application if this question is not asked. Perhaps for
    /// nothing: only root knows whether Secure Boot already accepts the key.
    pub mok_screen: bool,
    /// The plan or the check names steps in the settings of the firmware: to say with them that
    /// they are to be done in front of the computer.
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
        let needed = Self {
            mok_screen,
            firmware,
        };
        needed.if_remote(machine)
    }

    /// For the corrections that the EAC check gives: docs/eac-json.md.
    pub fn for_eac(machine: &dyn Machine, check: &EacCheck) -> Self {
        let needed = Self {
            mok_screen: false,
            firmware: check.conditions.iter().any(|condition| {
                condition.state == EacState::Missing && is_in_firmware(check, condition)
            }),
        };
        needed.if_remote(machine)
    }

    fn if_remote(self, machine: &dyn Machine) -> Self {
        if self != Self::default() && is_remote_session(machine) {
            self
        } else {
            Self::default()
        }
    }
}

/// Whether the correction itself is in the settings of the firmware. Most often, that of Secure
/// Boot is to follow the plan, which says it with its own steps.
fn is_in_firmware(check: &EacCheck, condition: &EacCondition) -> bool {
    match &condition.subject {
        EacSubject::Tpm2 | EacSubject::MeasuredBoot => true,
        EacSubject::SecureBoot { state } => *state == Some(SecureBootState::Undetermined),
        // The EAC entry turns on one that the firmware announces.
        EacSubject::Iommu { announced } => {
            *announced != Answer::Yes || check.startup == Startup::Complete
        }
        _ => false,
    }
}
