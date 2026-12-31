//! Runs a list of steps in order: the commands, the check after them, and what a failure
//! stops.

use std::collections::VecDeque;
use std::time::Duration;

use pixodrome_engine::{Catalogue, Machine, Modification, RunCheck, State, Step, kept_kernel};

use crate::control::{Control, Problem};
use crate::mok::MokCode;
use crate::restart::RestartRecord;
use crate::rules::outcome_without_running;
use crate::transaction::Removals;
use crate::{
    Commands, Event, Executor, FORMAT, FailureReason, Outcome, Output, Report, Secret, StepReport,
    StopRequest, User, background,
};

/// Enough for an error of DNF with its explanations.
const LAST_MESSAGES: usize = 10;

/// RPM does not wait for its keys when another program uses them, and DNF then fails
/// before it changes anything. The app store of the desktop reads them each time that
/// packages change, so just after each step.
const KEYS_IN_USE: &str = "can't create keyring lock on";

/// How long to wait before each new try.
const NEW_TRIES: [Duration; 3] = [
    Duration::from_secs(2),
    Duration::from_secs(5),
    Duration::from_secs(10),
];

/// Runs the commands of each step in this order, checks each one, and tells the
/// listener everything as it happens. A failure only stops what depends on it,
/// unless it is essential. After a request to stop, no other step starts.
/// `machine` reads with the rights of root.
pub fn apply(
    steps: &[Step],
    catalogue: &Catalogue,
    user: &User,
    machine: &dyn Machine,
    executor: &dyn Executor,
    stop: &StopRequest,
    listener: &mut dyn FnMut(&Event),
) -> Report {
    listener(&Event::Started {
        format: FORMAT,
        steps: steps.iter().map(|step| step.id().to_owned()).collect(),
    });
    let mut control = Control::new(user, machine, executor);
    // Until the report is sent.
    let _awake = executor.keep_awake().inspect_err(|error| {
        let detail = error.to_string();
        listener(&Event::SleepNotBlocked { detail });
    });
    let checks = Checks {
        user,
        machine,
        executor,
    };
    // For the modifications of the catalogue that are not in the list.
    let is_applied = |id: &str| {
        let mut modifications = catalogue.modifications.iter();
        let modification = modifications.find(|modification| modification.id == id);
        let state = modification.and_then(|m| checks.state(m));
        state.is_some_and(|state| state.is_applied())
    };
    let mut reports: Vec<StepReport> = Vec::new();
    let mut mok_code = MokCode::default();
    let mut restart = RestartRecord::new(steps, machine, executor);
    let mut remembered = true;
    for (index, step) in steps.iter().enumerate() {
        let id = step.id().to_owned();
        let known = if stop.is_received() {
            Some(Outcome::NotStarted)
        } else {
            outcome_without_running(steps, &reports, &is_applied)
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
            let (control, mok_code) = (&mut control, &mut mok_code);
            let outcome = run(step, &checks, control, mok_code, listener);
            listener(&Event::StepFinished {
                id: id.clone(),
                outcome: outcome.clone(),
            });
            let asks = matches!(step, Step::Modification(m) if m.mok_request.is_some());
            let screen = asks.then(|| mok_code.screen(machine)).flatten();
            let recorded = restart.step_finished(step, &outcome, screen);
            if !recorded && remembered {
                remembered = false;
                listener(&Event::RestartNotRemembered);
            }
            outcome
        });
        reports.push(StepReport { id, outcome });
    }
    // Even after a failure: the interface may propose to restart. Never after an uninstallation,
    // which builds nothing.
    let is_applying = steps.iter().any(|s| !matches!(s, Step::Uninstall(..)));
    let driver_build = is_applying
        .then(|| background::wait(machine, &mut || listener(&Event::WaitingForBuild)))
        .flatten();
    let mut report = Report {
        kept_kernel: None,
        steps: reports,
        driver_build,
        mok_screen: mok_code.screen(machine),
    };
    let brings_kernel = steps.iter().any(|step| {
        matches!(step, Step::Modification(m) if m.may_bring_older_kernel())
            && report.was_run(step.id())
    });
    if brings_kernel {
        report.kept_kernel = kept_kernel(machine);
    }
    listener(&Event::Report(report.clone()));
    report
}

fn run(
    step: &Step,
    checks: &Checks,
    control: &mut Control,
    mok_code: &mut MokCode,
    listener: &mut dyn FnMut(&Event),
) -> Outcome {
    if checks.is_already_done(step) {
        return Outcome::AlreadyDone;
    }
    let needs_code = matches!(step, Step::Modification(modification)
        if modification.needs_mok_code(&|script, limit| checks.machine.run(script, limit)));
    if needs_code {
        let send = |code: &Secret| listener(&Event::MokCode { code: code.clone() });
        if mok_code.require(send).is_err() {
            return Outcome::Failed {
                reason: FailureReason::CommandNotRun,
                messages: Vec::new(),
            };
        }
    }
    let code = mok_code.get().filter(|_| needs_code);
    let commands = Commands {
        script: step.commands(),
        user: checks.user,
        removes: Removals::Declared(step.removes()),
        mok_code: code,
    };
    let mut was_used = false;
    let outcome = run_script(
        step.id(),
        |on_output| {
            let mut new_tries = NEW_TRIES.iter();
            let result = loop {
                let mut keys_in_use = false;
                let result = control.execute(&commands, &mut |output| match output {
                    Output::Line(line) => {
                        keys_in_use |= line.contains(KEYS_IN_USE);
                        // They must not write the code, but the logs and the report
                        // depend on it.
                        match code {
                            Some(code) => on_output(Output::Line(&code.hide_in(line))),
                            None => on_output(Output::Line(line)),
                        }
                    }
                    output => on_output(output),
                });
                // The commands can run again: the user would do the same.
                let failed = matches!(result, Ok(Some(code)) if code != 0);
                match new_tries.next().filter(|_| failed && keys_in_use) {
                    Some(pause) => checks.executor.pause(*pause),
                    None => break result,
                }
            };
            was_used = needs_code && matches!(result, Ok(Some(0)));
            result
        },
        || checks.verify(step),
        listener,
    );
    if was_used {
        mok_code.was_used();
    }
    outcome
}

/// Runs the commands of this step, then verifies them if they succeed.
pub(crate) fn run_script(
    id: &str,
    execute: impl FnOnce(&mut dyn FnMut(Output)) -> Result<Option<i32>, Problem>,
    verify: impl FnOnce() -> Result<Outcome, FailureReason>,
    listener: &mut dyn FnMut(&Event),
) -> Outcome {
    let mut messages = VecDeque::new();
    let result = execute(&mut |output| {
        listener(&match output {
            Output::Line(line) => {
                if is_useful(line) {
                    messages.push_back(line.to_owned());
                    if messages.len() > LAST_MESSAGES {
                        messages.pop_front();
                    }
                }
                Event::Output {
                    id: id.to_owned(),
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
                id: id.to_owned(),
                transaction: record.transaction,
            },
        });
    });
    let outcome = match result {
        Ok(Some(0)) => verify(),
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

/// What reads the machine again during the application.
struct Checks<'a> {
    user: &'a User,
    /// With the rights of root.
    machine: &'a dyn Machine,
    executor: &'a dyn Executor,
}

impl Checks<'_> {
    /// Whether a modification that only root can check was done before. The plan
    /// already knows the others.
    fn is_already_done(&self, step: &Step) -> bool {
        let Step::Modification(modification) = step else {
            return false;
        };
        modification.check_needs_root && self.state(modification) == Some(State::Done)
    }

    /// What the check of the step says once its commands have succeeded. An available
    /// update counts as to do: the commands had to bring it.
    fn verify(&self, step: &Step) -> Result<Outcome, FailureReason> {
        match step {
            Step::Modification(modification) if modification.user_commands.is_some() => {
                Ok(Outcome::SessionPending)
            }
            Step::Modification(modification) => {
                // Always as root: to anyone else, mokutil says that nothing waits.
                let pending =
                    modification.verify_pending(&|script, limit| self.machine.run(script, limit));
                if pending == Some(State::Done) {
                    return Ok(Outcome::AwaitingRestart);
                }
                outcome_of(match self.state(modification) {
                    // The check cannot tell a lost request from one that waits.
                    None | Some(State::ToDo) if pending.is_some() => pending,
                    state => state,
                })
            }
            Step::Uninstall(software, _) => {
                match self.with_its_rights(software, |run| software.verify_presence(run)) {
                    Some(state) if state.is_applied() => Err(FailureReason::StillToDo),
                    Some(State::Undetermined { reason }) => Ok(Outcome::Unconfirmed { reason }),
                    _ => Ok(Outcome::Uninstalled),
                }
            }
            // Its check succeeds as long as it is there.
            Step::Leftover(leftover, _) => {
                let as_user =
                    |script: &str, limit| self.executor.run_as_user(self.user, script, limit);
                match leftover.verify(&as_user) {
                    State::Undetermined { reason } => Ok(Outcome::Unconfirmed { reason }),
                    State::ToDo => Ok(Outcome::Applied),
                    _ => Err(FailureReason::StillToDo),
                }
            }
        }
    }

    /// The state of this modification now, or `None` without a check.
    fn state(&self, modification: &Modification) -> Option<State> {
        self.with_its_rights(modification, |run| modification.verify(run))
    }

    /// Gives what runs the checks of this modification.
    fn with_its_rights<T>(
        &self,
        modification: &Modification,
        check: impl FnOnce(&RunCheck) -> T,
    ) -> T {
        if modification.check_needs_root {
            check(&|script, limit| self.machine.run(script, limit))
        } else {
            // Made for the session: as root, some would look at the groups or the
            // settings of root.
            check(&|script, limit| self.executor.run_as_user(self.user, script, limit))
        }
    }
}

/// What the state of a modification says of its commands, which have succeeded.
/// Without a check, they alone count.
pub(crate) fn outcome_of(state: Option<State>) -> Result<Outcome, FailureReason> {
    match state {
        None | Some(State::Done) => Ok(Outcome::Applied),
        Some(State::PartsMissing { parts }) => Ok(Outcome::PartsMissing { parts }),
        Some(State::Undetermined { reason }) => Ok(Outcome::Unconfirmed { reason }),
        Some(State::ToDo | State::UpdateAvailable) => Err(FailureReason::StillToDo),
    }
}
