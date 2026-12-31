//! Whether a step may start after what happened to the earlier ones.

use std::collections::HashSet;

use pixodrome_engine::{Mode, Modification, Step};

use crate::{Outcome, StepReport};

/// What becomes of the next step without running anything, or `None` if it
/// starts. `reports` says what became of every step before it, in order, and
/// `is_applied` whether the machine already has a modification that none of
/// them is, or whose update only the user could give.
pub(crate) fn outcome_without_running(
    steps: &[Step],
    reports: &[StepReport],
    is_applied: &dyn Fn(&str) -> bool,
) -> Option<Outcome> {
    let ended = |(step, report): (&Step, &StepReport)| match report.outcome {
        Outcome::NotStarted => true,
        Outcome::Failed { .. } => is_essential(step),
        _ => false,
    };
    if steps.iter().zip(reports).any(ended) {
        return Some(Outcome::NotStarted);
    }
    match steps.get(reports.len())? {
        Step::Modification(modification) => {
            let failed = failures_behind(modification, reports, is_applied);
            (!failed.is_empty()).then_some(Outcome::Skipped { failed })
        }
        // The catalogue cannot make a leftover depend on a modification, and software that leaves
        // depends on nothing.
        Step::Leftover(..) | Step::Uninstall(..) => None,
    }
}

fn is_essential(step: &Step) -> bool {
    matches!(step, Step::Modification(modification) if modification.mode == Mode::Essential)
}

/// The failures that deprive this modification of what it needs, each one once.
///
/// Only a failure counts, or a file that the user did not give: what is not confirmed, or waits for the commands of
/// the session, has run its root commands to the end. A prerequisite that is not
/// in the list was already applied when the list was accepted.
fn failures_behind(
    modification: &Modification,
    reports: &[StepReport],
    is_applied: &dyn Fn(&str) -> bool,
) -> Vec<String> {
    let mut failed = Vec::new();
    for id in &modification.requires {
        failed.extend(failures_of(id, reports, is_applied).unwrap_or_default());
    }
    // The keys for Secure Boot and the drivers for NVIDIA cards only suit a machine that needs
    // one of them: a failed one in the list is enough to know that this is such a machine.
    for alternatives in alternatives(modification) {
        let known: Vec<_> = alternatives
            .iter()
            .map(|id| (id, failures_of(id, reports, is_applied)))
            .collect();
        let failures: Vec<_> = known.iter().filter_map(|(_, f)| f.clone()).collect();
        // Without a failure, there is nothing to ask the machine.
        if failures.is_empty() || failures.iter().any(Vec::is_empty) {
            continue;
        }
        let mut others = known.iter().filter(|(_, failures)| failures.is_none());
        if !others.any(|(id, _)| is_applied(id)) {
            failed.extend(failures.into_iter().flatten());
        }
    }
    let mut seen = HashSet::new();
    failed.retain(|id| seen.insert(id.clone()));
    failed
}

/// Whether it is among what this modification needs, or can do with.
pub(crate) fn needs(modification: &Modification, id: &str) -> bool {
    let alternatives = alternatives(modification).into_iter().flatten();
    let mut needed = modification.requires.iter().chain(alternatives);
    needed.any(|needed| needed == id)
}

/// The groups of prerequisites of which one is enough.
fn alternatives(modification: &Modification) -> [&[String]; 3] {
    [
        modification.requires_any.as_slice(),
        modification.signed_by.as_slice(),
        modification.requires_if_nvidia.as_slice(),
    ]
}

/// The failures that left this modification undone, none if it went well, or
/// `None` if it is not among the earlier steps.
fn failures_of(
    id: &str,
    reports: &[StepReport],
    is_applied: &dyn Fn(&str) -> bool,
) -> Option<Vec<String>> {
    let report = reports.iter().find(|report| report.id == id)?;
    Some(match &report.outcome {
        Outcome::Skipped { failed } => failed.clone(),
        Outcome::Failed { .. } => vec![id.to_owned()],
        // Without its update, what is there stays.
        outcome if outcome.lacks_the_user() && !is_applied(id) => vec![id.to_owned()],
        _ => Vec::new(),
    })
}
