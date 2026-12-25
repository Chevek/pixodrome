use pixodrome_engine::{Machine, RunCheck, State};

use crate::rules::outcome_without_running;
use crate::{
    Commands, Event, Executor, FORMAT, FailureReason, Outcome, Report, Step, StepReport, User,
    background,
};

/// Runs the commands of each step in this order, checks each one, and tells the
/// listener everything as it happens. `machine` reads with the rights of root.
pub fn apply(
    steps: &[Step],
    user: &User,
    machine: &dyn Machine,
    executor: &dyn Executor,
    listener: &mut dyn FnMut(&Event),
) -> Report {
    listener(&Event::Started {
        format: FORMAT,
        steps: steps.iter().map(|step| step.id().to_owned()).collect(),
    });
    let mut reports: Vec<StepReport> = Vec::new();
    for (index, step) in steps.iter().enumerate() {
        let id = step.id().to_owned();
        let outcome = outcome_without_running(step, &reports).unwrap_or_else(|| {
            listener(&Event::StepStarted {
                id: id.clone(),
                position: index + 1,
                total: steps.len(),
            });
            let outcome = run(step, user, machine, executor, listener);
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
    listener: &mut dyn FnMut(&Event),
) -> Outcome {
    if is_already_done(step, machine) {
        return Outcome::AlreadyDone;
    }
    let failed = |reason| Outcome::Failed { reason };
    let commands = Commands {
        script: step.commands(),
        user,
    };
    let result = executor.execute(&commands, &mut |line| {
        listener(&Event::Output {
            id: step.id().to_owned(),
            line: line.to_owned(),
        });
    });
    match result {
        Ok(Some(0)) => verify(step, user, machine, executor),
        Ok(exit_code) => failed(FailureReason::CommandFailed { exit_code }),
        Err(_) => failed(FailureReason::CommandNotRun),
    }
}

/// Whether a modification that only root can check was done before. The plan
/// already knows the others.
fn is_already_done(step: &Step, machine: &dyn Machine) -> bool {
    let Step::Modification(modification) = step else {
        return false;
    };
    let as_root = |script: &str, limit| machine.run(script, limit);
    modification.check_needs_root && modification.verify(&as_root) == Some(State::Done)
}

/// What the check of the step says once its commands have succeeded. An available
/// update counts as to do: the commands had to bring it.
fn verify(step: &Step, user: &User, machine: &dyn Machine, executor: &dyn Executor) -> Outcome {
    // The checks are made for the session: as root, some would look at the
    // groups or the settings of root.
    let as_user = |script: &str, limit| executor.run_as_user(user, script, limit);
    let as_root = |script: &str, limit| machine.run(script, limit);
    let (state, wanted) = match step {
        Step::Modification(modification) if modification.user_commands.is_some() => {
            return Outcome::SessionPending;
        }
        Step::Modification(modification) => {
            let run: &RunCheck = if modification.check_needs_root {
                &as_root
            } else {
                &as_user
            };
            let pending = modification.verify_pending(run);
            if pending == Some(State::Done) {
                return Outcome::AwaitingRestart;
            }
            let state = match (modification.verify(run), pending) {
                // The check cannot tell a lost request from one that waits.
                (None | Some(State::ToDo), Some(pending)) => pending,
                (state, _) => state.unwrap_or(State::Done),
            };
            (state, State::Done)
        }
        // Its check succeeds as long as it is there.
        Step::Leftover(leftover, _) => (leftover.verify(&as_user), State::ToDo),
    };
    match state {
        State::Undetermined { reason } => Outcome::Unconfirmed { reason },
        state if state == wanted => Outcome::Applied,
        _ => Outcome::Failed {
            reason: FailureReason::StillToDo,
        },
    }
}
