//! Remembers, until the computer restarts, that a restart is expected: the user may
//! refuse it, and the next application only knows what it does itself.

use pixodrome_engine::{ExpectedRestart, Machine, MokScreen, Step, TakesEffect};

use crate::next_steps::waits;
use crate::{Executor, Outcome};

/// What the helper records, after each step: it may be killed before the report.
pub(crate) struct RestartRecord<'a> {
    executor: &'a dyn Executor,
    expected: ExpectedRestart,
    /// Whether the file says something, which may have to be corrected.
    is_recorded: bool,
}

impl<'a> RestartRecord<'a> {
    /// Goes on from what earlier applications left. Until they succeed, the steps
    /// that the next start needs are unfinished.
    pub(crate) fn new(steps: &[Step], machine: &dyn Machine, executor: &'a dyn Executor) -> Self {
        let mut expected = ExpectedRestart::read(machine).unwrap_or_default();
        let is_recorded = expected.has_something();
        for step in steps {
            if let Step::Modification(modification) = step
                && modification.needed_to_start
            {
                add(&mut expected.unfinished, &modification.id);
            }
        }
        Self {
            executor,
            expected,
            is_recorded,
        }
    }

    /// `mok_screen` is what waits for that screen, if this step was given a code.
    /// Returns whether it is recorded, or did not have to be.
    pub(crate) fn step_finished(
        &mut self,
        step: &Step,
        outcome: &Outcome,
        mok_screen: Option<MokScreen>,
    ) -> bool {
        let Step::Modification(modification) = step else {
            return true;
        };
        if let Some(screen) = mok_screen {
            self.expected.mok_screen = Some(screen).filter(|s| !s.requests.is_empty());
        }
        // What remains for the session changes nothing to what root has done.
        let waits = match outcome {
            Outcome::SessionPending => Some(true),
            outcome => waits(outcome),
        };
        if waits.is_some() {
            self.expected.unfinished.retain(|id| *id != modification.id);
        }
        if waits == Some(true) && modification.takes_effect == Some(TakesEffect::Restart) {
            add(&mut self.expected.modifications, &modification.id);
        }
        if !self.expected.has_something() && !self.is_recorded {
            return true;
        }
        self.is_recorded = true;
        let text = serde_json::to_string(&self.expected);
        text.is_ok_and(|text| self.executor.remember_restart(&text).is_ok())
    }
}

fn add(ids: &mut Vec<String>, id: &str) {
    if !ids.iter().any(|known| known == id) {
        ids.push(id.to_owned());
    }
}
