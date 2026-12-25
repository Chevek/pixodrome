use pixodrome_engine::{Machine, State};

use crate::control::{Control, Problem};
use crate::rules::outcome_without_running;
use crate::{
    Commands, Event, Executor, FORMAT, FailureReason, Outcome, Output, Report, Step, StepReport,
    User,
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
    let mut control = Control::new(user, machine, executor);
    let mut reports: Vec<StepReport> = Vec::new();
    for (index, step) in steps.iter().enumerate() {
        let id = step.id().to_owned();
        let outcome = outcome_without_running(step, &reports).unwrap_or_else(|| {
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
    let report = Report { steps: reports };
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
    let id = || step.id().to_owned();
    let commands = Commands {
        script: step.commands(),
        user,
        removes: step.removes(),
    };
    let result = control.execute(&commands, &mut |output| {
        listener(&match output {
            Output::Line(line) => Event::Output {
                id: id(),
                line: line.to_owned(),
            },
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
    let reason = match result {
        Ok(Some(0)) => return verify(step, user, machine, executor),
        Ok(exit_code) => FailureReason::CommandFailed { exit_code },
        Err(Problem::NotRun) => FailureReason::CommandNotRun,
        Err(Problem::NotControlled) => FailureReason::TransactionsNotControlled,
        Err(Problem::Unexpected(packages)) => FailureReason::UnexpectedRemoval { packages },
        Err(Problem::Uncontrolled) => FailureReason::UncontrolledTransaction,
    };
    Outcome::Failed { reason }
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
            let state = if modification.check_needs_root {
                modification.verify(&as_root)
            } else {
                modification.verify(&as_user)
            };
            (state.unwrap_or(State::Done), State::Done)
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
