//! What remains for the user once the application has ended. Every interface
//! shows it after the report.

use pixodrome_engine::{Plan, TakesEffect, UndeterminedReason, Warning};

use crate::session::Restart;
use crate::{Outcome, Report};

#[derive(Debug)]
pub struct NextSteps<'a> {
    /// The modifications that wait for the restart, by identifier.
    pub after_restart: Vec<&'a str>,
    /// Those that wait for the next session. A restart opens one too.
    pub new_session: Vec<&'a str>,
    /// Those that would take effect at the restart, but did not succeed: a kernel
    /// without its signature or a driver without its key may not start.
    pub unfinished: Vec<&'a str>,
    /// What to do in the settings of the firmware: [`Warning::SetupModeNeeded`]
    /// or [`Warning::TurnSecureBootBackOn`]. The latter only once nothing is
    /// unfinished.
    pub firmware: Option<&'a Warning>,
    /// The restarts to propose, never to do without an answer. Empty if there is
    /// no reason to restart, or if it is not safe yet.
    pub restarts: Vec<Restart>,
}

impl<'a> NextSteps<'a> {
    /// From the plan computed before the application, and its final report.
    pub fn new(plan: &'a Plan, report: &Report) -> Self {
        let (mut after_restart, mut new_session) = (Vec::new(), Vec::new());
        let mut unfinished = Vec::new();
        for retained in &plan.retained {
            let id = retained.modification.id.as_str();
            let Some(step) = report.steps.iter().find(|step| step.id == id) else {
                continue;
            };
            let effect = match (retained.modification.takes_effect, waits(&step.outcome)) {
                (None, _) | (_, Some(false)) => continue,
                (Some(TakesEffect::Restart), Some(true)) => &mut after_restart,
                (Some(TakesEffect::Restart), None) => &mut unfinished,
                (Some(TakesEffect::NewSession), Some(true)) => &mut new_session,
                (Some(TakesEffect::NewSession), None) => continue,
            };
            effect.push(id);
        }
        let firmware = plan.warnings.iter().find(|warning| {
            matches!(
                warning,
                Warning::SetupModeNeeded { .. } | Warning::TurnSecureBootBackOn { .. }
            )
        });
        let mut restarts = Vec::new();
        if unfinished.is_empty() && report.driver_build.is_none() {
            if !after_restart.is_empty() {
                restarts.push(Restart::Normal);
            }
            if firmware.is_some() {
                restarts.push(Restart::FirmwareSettings);
            }
        }
        Self {
            after_restart,
            new_session,
            unfinished,
            firmware,
            restarts,
        }
    }
}

/// Whether what this step changed waits to take effect: `None` if it did not
/// succeed, `Some(false)` if there is nothing to wait for.
fn waits(outcome: &Outcome) -> Option<bool> {
    match outcome {
        Outcome::Applied | Outcome::AwaitingRestart => Some(true),
        // Applied: only the search for an update had no answer.
        Outcome::Unconfirmed {
            reason: UndeterminedReason::NetworkUnavailable | UndeterminedReason::UpdateUnknown,
        } => Some(true),
        // The next session changes nothing for it.
        Outcome::AlreadyDone | Outcome::ExtensionsOff => Some(false),
        Outcome::Unconfirmed { .. }
        | Outcome::SessionPending
        | Outcome::Failed { .. }
        | Outcome::Skipped { .. }
        | Outcome::NotStarted => None,
    }
}
