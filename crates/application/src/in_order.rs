//! Runs steps one after the other: their order, what a failure or a request to stop leaves out,
//! and what became of each one. The same whoever runs them.

use pixodrome_engine::{Modification, State, Step};

use crate::rules::outcome_without_running;
use crate::{Event, Outcome, StepReport, StopRequest};

/// Who runs the steps.
pub(crate) trait Performer {
    /// Whether the computer already has this modification, that none of the steps is.
    fn has(&self, id: &str) -> bool;

    /// What becomes of this step if something is missing to run it.
    fn cannot_run(&self, _: &Step) -> Option<Outcome> {
        None
    }

    /// Runs the commands of this step, then checks what became of it.
    fn run(&mut self, step: &Step, listener: &mut dyn FnMut(&Event)) -> Outcome;

    /// After its [`Event::StepFinished`].
    fn finished(&mut self, _: &Step, _: &Outcome, _: &mut dyn FnMut(&Event)) {}
}

/// [`Performer::has`], among all those of the catalogue. `state` is that of one now, or `None` without
/// a check.
pub(crate) fn is_there(
    id: &str,
    modifications: &[Modification],
    state: impl Fn(&Modification) -> Option<State>,
) -> bool {
    let modification = modifications.iter().find(|m| m.id == id);
    let state = modification.and_then(state);
    state.is_some_and(|state| state.is_applied())
}

/// Runs these steps in this order, after the first ones, that `reports` tells the end of. Tells the
/// listener everything as it happens. A failure only stops what depends on it, unless it is essential. After a request to stop, no other step
/// starts.
pub(crate) fn run_in_order(
    steps: &[Step],
    mut reports: Vec<StepReport>,
    stop: &StopRequest,
    performer: &mut dyn Performer,
    listener: &mut dyn FnMut(&Event),
) -> Vec<StepReport> {
    for (index, step) in steps.iter().enumerate().skip(reports.len()) {
        let id = step.id().to_owned();
        let known = if stop.is_received() {
            Some(Outcome::NotStarted)
        } else {
            outcome_without_running(steps, &reports, &|id| performer.has(id))
                .or_else(|| performer.cannot_run(step))
        };
        let outcome = known.unwrap_or_else(|| {
            let starts = stop.start_unless_received(|| {
                listener(&Event::StepStarted {
                    id: id.clone(),
                    position: index + 1,
                    total: steps.len(),
                });
            });
            if !starts {
                return Outcome::NotStarted;
            }
            let outcome = performer.run(step, listener);
            listener(&Event::StepFinished {
                id: id.clone(),
                outcome: outcome.clone(),
            });
            performer.finished(step, &outcome, listener);
            outcome
        });
        reports.push(StepReport { id, outcome });
    }
    reports
}
