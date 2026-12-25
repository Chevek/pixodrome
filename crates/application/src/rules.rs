//! Whether a step may start after what happened to the earlier ones.

use crate::{Outcome, Step, StepReport};

/// What becomes of this step without running anything, or `None` if it starts.
/// For now, a failure ends the application.
pub(crate) fn outcome_without_running(_step: &Step, earlier: &[StepReport]) -> Option<Outcome> {
    let ended =
        |step: &StepReport| matches!(step.outcome, Outcome::Failed { .. } | Outcome::NotStarted);
    earlier.iter().any(ended).then_some(Outcome::NotStarted)
}
