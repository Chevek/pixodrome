//! What an application leaves out because the user did not give what it needs, a file or an
//! agreement to its license: the software itself,
//! what needs it, and what the plan only had for it. The computer gets nothing for software that it
//! does not get.

use pixodrome_engine::{Plan, State, Step};

use super::resume::state;
use crate::rules::{needs, outcome_without_running};
use crate::{GivenFiles, Outcome, StepReport};

/// What this plan would run, but not without what is missing, in its order. Each one with what the
/// report will say of it. To give to [`crate::InSession`], so that nobody runs it.
pub fn left_out(plan: &Plan, files: &GivenFiles) -> Vec<StepReport> {
    let steps = plan.steps_to_run();
    let is_applied = |id: &str| state(plan, id).is_some_and(State::is_applied);
    let mut reports: Vec<StepReport> = Vec::new();
    for step in &steps {
        let without = outcome_without_running(&steps, &reports, &is_applied);
        let without = without.or_else(|| files.why_not(step));
        reports.push(StepReport {
            id: step.id().to_owned(),
            outcome: without.unwrap_or(Outcome::Applied),
        });
    }
    // What needs a step comes after it: from the last one, its own fate is already known.
    for (index, step) in steps.iter().enumerate().rev() {
        if reports[index].outcome == Outcome::Applied
            && let Some(left_out) = behind(step, plan, &reports)
        {
            reports[index].outcome = Outcome::NotNeeded { left_out };
        }
    }
    reports.retain(|report| report.outcome != Outcome::Applied);
    reports
}

/// What an application of this plan runs, without what is left out.
pub fn still_to_run<'a>(plan: &Plan<'a>, files: &GivenFiles) -> Vec<Step<'a>> {
    let left_out = left_out(plan, files);
    let mut steps = plan.steps_to_run();
    steps.retain(|step| !left_out.iter().any(|report| report.id == step.id()));
    steps
}

/// Whether one of them needs root: only then are there a password and a preliminary update.
pub fn still_needs_root(plan: &Plan, files: &GivenFiles) -> bool {
    still_to_run(plan, files).iter().any(Step::needs_root)
}

/// What is missing for all those that need this step, each one once. `None` if it stays: it did not
/// come on demand, or something else of the plan needs it, even if that is already applied.
fn behind(step: &Step, plan: &Plan, reports: &[StepReport]) -> Option<Vec<String>> {
    let Step::Modification(modification) = step else {
        return None;
    };
    if !modification.on_demand {
        return None;
    }
    let mut causes: Vec<String> = Vec::new();
    let retained = plan.retained.iter().map(|retained| retained.modification);
    for dependent in retained.filter(|other| needs(other, &modification.id)) {
        // Only its update is left out: the version that is there needs this step too.
        if state(plan, &dependent.id).is_some_and(State::is_applied) {
            return None;
        }
        let report = reports.iter().find(|report| report.id == dependent.id)?;
        let behind = match &report.outcome {
            outcome if outcome.lacks_the_user() => std::slice::from_ref(&report.id),
            Outcome::Skipped { failed } => failed,
            Outcome::NotNeeded { left_out } => left_out,
            _ => return None,
        };
        for cause in behind {
            if !causes.contains(cause) {
                causes.push(cause.clone());
            }
        }
    }
    (!causes.is_empty()).then_some(causes)
}
