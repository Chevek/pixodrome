use std::collections::VecDeque;

use pixodrome_engine::{Catalogue, Machine, Modification, RunCheck, State};

use crate::control::{Control, Problem};
use crate::rules::outcome_without_running;
use crate::{
    Commands, Event, Executor, FORMAT, FailureReason, Outcome, Output, Report, Step, StepReport,
    User, background,
};

/// Enough for an error of DNF with its explanations.
const LAST_MESSAGES: usize = 10;

/// Runs the commands of each step in this order, checks each one, and tells the
/// listener everything as it happens. A failure only stops what depends on it,
/// unless it is essential. `machine` reads with the rights of root.
pub fn apply(
    steps: &[Step],
    catalogue: &Catalogue,
    user: &User,
    machine: &dyn Machine,
    executor: &dyn Executor,
    listener: &mut dyn FnMut(&Event),
) -> Report {
    listener(&Event::Started {
        format: FORMAT,
        steps: steps.iter().map(|step| step.id().to_owned()).collect(),
    });
    let mut control = Control::new(user, machine, executor);
    // For the modifications of the catalogue that are not in the list.
    let is_applied = |id: &str| {
        let mut modifications = catalogue.modifications.iter();
        let modification = modifications.find(|modification| modification.id == id);
        let state = modification.and_then(|m| state(m, user, machine, executor));
        state.is_some_and(|state| state.is_applied())
    };
    let mut reports: Vec<StepReport> = Vec::new();
    for (index, step) in steps.iter().enumerate() {
        let id = step.id().to_owned();
        let outcome = outcome_without_running(steps, &reports, &is_applied).unwrap_or_else(|| {
            listener(&Event::StepStarted {
                id: id.clone(),
                position: index + 1,
                total: steps.len(),
            });
            let outcome = run(step, user, machine, executor, &mut control, listener);
            listener(&Event::StepFinished {
                id: id.clone(),
                outcome: outcome.clone(),
            });
            outcome
        });
        reports.push(StepReport { id, outcome });
    }
    // Even after a failure: the interface may propose to restart.
    let driver_build = background::wait(machine, &mut || listener(&Event::WaitingForBuild));
    let report = Report {
        steps: reports,
        driver_build,
    };
    listener(&Event::Report(report.clone()));
    report
}

fn run(
    step: &Step,
    user: &User,
    machine: &dyn Machine,
    executor: &dyn Executor,
    control: &mut Control,
    listener: &mut dyn FnMut(&Event),
) -> Outcome {
    if is_already_done(step, user, machine, executor) {
        return Outcome::AlreadyDone;
    }
    let id = || step.id().to_owned();
    let commands = Commands {
        script: step.commands(),
        user,
        removes: step.removes(),
    };
    let mut messages = VecDeque::new();
    let result = control.execute(&commands, &mut |output| {
        listener(&match output {
            Output::Line(line) => {
                if is_useful(line) {
                    messages.push_back(line.to_owned());
                    if messages.len() > LAST_MESSAGES {
                        messages.pop_front();
                    }
                }
                Event::Output {
                    id: id(),
                    line: line.to_owned(),
                }
            }
            // DNF calculates a transaction even if nothing is to do.
            Output::Transaction(record) | Output::LateTransaction(record)
                if record.transaction.is_empty() =>
            {
                return;
            }
            Output::Transaction(record) | Output::LateTransaction(record) => Event::Transaction {
                id: id(),
                transaction: record.transaction,
            },
        });
    });
    let outcome = match result {
        Ok(Some(0)) => verify(step, user, machine, executor),
        Ok(exit_code) => Err(FailureReason::CommandFailed { exit_code }),
        Err(Problem::NotRun) => Err(FailureReason::CommandNotRun),
        Err(Problem::NotControlled) => Err(FailureReason::TransactionsNotControlled),
        Err(Problem::Unexpected(packages)) => Err(FailureReason::UnexpectedRemoval { packages }),
        Err(Problem::Uncontrolled) => Err(FailureReason::UncontrolledTransaction),
    };
    outcome.unwrap_or_else(|reason| Outcome::Failed {
        reason,
        messages: messages.into(),
    })
}

/// Whether a terminal would show something of this line in the end.
fn is_useful(line: &str) -> bool {
    let last = line.rsplit('\r').next().unwrap_or(line);
    last.chars().any(|c| !c.is_control() && !c.is_whitespace())
}

/// Whether a modification that only root can check was done before. The plan
/// already knows the others.
fn is_already_done(
    step: &Step,
    user: &User,
    machine: &dyn Machine,
    executor: &dyn Executor,
) -> bool {
    let Step::Modification(modification) = step else {
        return false;
    };
    modification.check_needs_root
        && state(modification, user, machine, executor) == Some(State::Done)
}

/// What the check of the step says once its commands have succeeded. An available
/// update counts as to do: the commands had to bring it.
fn verify(
    step: &Step,
    user: &User,
    machine: &dyn Machine,
    executor: &dyn Executor,
) -> Result<Outcome, FailureReason> {
    let (state, wanted) = match step {
        Step::Modification(modification) if modification.user_commands.is_some() => {
            return Ok(Outcome::SessionPending);
        }
        Step::Modification(modification) => {
            let pending = with_its_rights(modification, user, machine, executor, |run| {
                modification.verify_pending(run)
            });
            if pending == Some(State::Done) {
                return Ok(Outcome::AwaitingRestart);
            }
            let state = match (state(modification, user, machine, executor), pending) {
                // The check cannot tell a lost request from one that waits.
                (None | Some(State::ToDo), Some(pending)) => pending,
                (state, _) => state.unwrap_or(State::Done),
            };
            (state, State::Done)
        }
        // Its check succeeds as long as it is there.
        Step::Leftover(leftover, _) => {
            let as_user = |script: &str, limit| executor.run_as_user(user, script, limit);
            (leftover.verify(&as_user), State::ToDo)
        }
    };
    match state {
        State::Undetermined { reason } => Ok(Outcome::Unconfirmed { reason }),
        state if state == wanted => Ok(Outcome::Applied),
        _ => Err(FailureReason::StillToDo),
    }
}

/// The state of this modification now, or `None` without a check.
fn state(
    modification: &Modification,
    user: &User,
    machine: &dyn Machine,
    executor: &dyn Executor,
) -> Option<State> {
    with_its_rights(modification, user, machine, executor, |run| {
        modification.verify(run)
    })
}

/// Gives what runs the checks of this modification.
fn with_its_rights<T>(
    modification: &Modification,
    user: &User,
    machine: &dyn Machine,
    executor: &dyn Executor,
    check: impl FnOnce(&RunCheck) -> T,
) -> T {
    if modification.check_needs_root {
        check(&|script, limit| machine.run(script, limit))
    } else {
        // Made for the session: as root, some would look at the groups or the
        // settings of root.
        check(&|script, limit| executor.run_as_user(user, script, limit))
    }
}
