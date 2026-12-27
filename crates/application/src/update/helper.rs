//! The root side of the preliminary update.

use std::io::{Read, Write};
use std::sync::{Arc, Mutex};
use std::thread;

use pixodrome_engine::Machine;

use super::answers::Answers;
use super::last::{Armed, is_unfinished};
use super::{ARM, CLEAN, IS_ARMED, PREPARE, STEP, UpdateOutcome, UpdatePhase, UpdateReport};
use crate::apply::run_script;
use crate::control::{Control, LIMIT, Problem};
use crate::helper::{Channel, authorise, lock, open_log, serve};
use crate::request::analyse_session;
use crate::{
    Commands, Event, Executor, FORMAT, FailureReason, Outcome, Output, RefusalReason, User,
};

/// Prepares the updates, waits for the agreement, then arms them. Writes the events as
/// [`crate::helper::run`] does.
pub(crate) fn run(
    machine: &dyn Machine,
    executor: &dyn Executor,
    input: impl Read + Send + 'static,
    output: &mut dyn Write,
) {
    let answers = Arc::new(Answers::default());
    let listener = Arc::clone(&answers);
    serve(
        output,
        // It ends with the process.
        |channel| {
            thread::spawn(move || listener.listen(input, || lock(&channel).request_stop()));
        },
        |channel| accept(machine, executor, &answers, channel),
    );
}

/// Refuses before the first command, or goes to the report.
fn accept(
    machine: &dyn Machine,
    executor: &dyn Executor,
    answers: &Answers,
    channel: &Mutex<Channel>,
) -> Result<(), Vec<RefusalReason>> {
    let (user, _alone) = authorise(machine, executor)?;
    analyse_session(&user, machine)?;
    let mut control = Control::new(&user, machine, executor);
    if !control.blocks() {
        return Err(vec![RefusalReason::TransactionsNotControlled]);
    }
    open_log(executor, channel)?;
    let send = |event: &Event| lock(channel).send(event);
    send(&Event::UpdateStarted { format: FORMAT });
    let mut update = Update {
        user: &user,
        machine,
        executor,
        control,
        channel,
    };
    let report = update.run(answers);
    send(&Event::UpdateReport(report));
    Ok(())
}

struct Update<'a, 'b> {
    user: &'a User,
    machine: &'a dyn Machine,
    executor: &'a dyn Executor,
    control: Control<'a>,
    channel: &'a Mutex<Channel<'b>>,
}

impl Update<'_, '_> {
    fn run(&mut self, answers: &Answers) -> UpdateReport {
        let awake = self.executor.keep_awake().inspect_err(|error| {
            let detail = error.to_string();
            self.send(&Event::SleepNotBlocked { detail });
        });
        if answers.is_stopped() {
            return UpdateReport {
                outcome: UpdateOutcome::Cancelled,
                left_behind: false,
            };
        }
        // What failed at the last start would stay if nothing is prepared now.
        if is_unfinished(self.machine) {
            self.clean();
        }
        let prepared = self.prepare();
        // The user may take time to answer, and shutting down cancels as well.
        drop(awake);
        let agreed = prepared.is_none() && answers.ask(|| self.send(&Event::UpdateReady));
        let _awake = self.executor.keep_awake();
        let outcome = match prepared {
            Some(outcome) => outcome,
            None if agreed => self.arm(),
            None => UpdateOutcome::Cancelled,
        };
        let is_left = match outcome {
            UpdateOutcome::Armed | UpdateOutcome::NothingToDo => false,
            UpdateOutcome::Cancelled | UpdateOutcome::Failed { .. } => !self.clean(),
        };
        UpdateReport {
            outcome,
            left_behind: is_left,
        }
    }

    /// `None` if updates are ready.
    fn prepare(&mut self) -> Option<UpdateOutcome> {
        self.start(UpdatePhase::Preparing, PREPARE);
        let (mut is_recorded, mut is_empty) = (false, true);
        let commands = commands(PREPARE, self.user);
        let channel = self.channel;
        let outcome = run_script(
            STEP,
            |on_output| {
                self.control.execute(&commands, &mut |output| {
                    if let Output::Transaction(record) = &output {
                        is_recorded = true;
                        is_empty &= record.transaction.is_empty();
                    }
                    on_output(output);
                })
            },
            || Ok(Outcome::Applied),
            &mut |event| lock(channel).send(event),
        );
        match failure(outcome) {
            Some(failed) => Some(failed),
            // It is not in the history of DNF yet, where the control would miss it.
            None if !is_recorded => Some(UpdateOutcome::Failed {
                reason: FailureReason::UncontrolledTransaction,
                messages: Vec::new(),
            }),
            None => is_empty.then_some(UpdateOutcome::NothingToDo),
        }
    }

    fn arm(&self) -> UpdateOutcome {
        self.start(UpdatePhase::Arming, ARM);
        // Without it, the next analysis cannot tell the result, but still finds what waits.
        if let Some(last) = self.control.last_transaction() {
            let armed = Armed::now(self.machine, last);
            let _ = serde_json::to_string(&armed)
                .map_err(Into::into)
                .and_then(|armed| self.executor.remember_update(&armed));
        }
        let outcome = run_script(
            STEP,
            |on_output| self.execute(ARM, on_output),
            || {
                let armed = self.machine.run(IS_ARMED, LIMIT);
                let is_armed = armed.is_ok_and(|output| output.code == Some(0));
                is_armed
                    .then_some(Outcome::Applied)
                    .ok_or(FailureReason::NotArmed)
            },
            &mut |event| self.send(event),
        );
        failure(outcome).unwrap_or(UpdateOutcome::Armed)
    }

    /// Returns whether nothing is left. Even if the control no longer works: it changes
    /// no package.
    fn clean(&self) -> bool {
        self.start(UpdatePhase::Cleaning, CLEAN);
        let outcome = run_script(
            STEP,
            |on_output| self.execute(CLEAN, on_output),
            || Ok(Outcome::Applied),
            &mut |event| self.send(event),
        );
        failure(outcome).is_none()
    }

    fn execute(
        &self,
        script: &str,
        on_output: &mut dyn FnMut(Output),
    ) -> Result<Option<i32>, Problem> {
        let result = self
            .executor
            .execute(&commands(script, self.user), on_output);
        result.map_err(|_| Problem::NotRun)
    }

    fn start(&self, phase: UpdatePhase, script: &str) {
        let mut channel = lock(self.channel);
        channel.send(&Event::UpdatePhase { phase });
        channel.log_commands(script);
    }

    fn send(&self, event: &Event) {
        lock(self.channel).send(event);
    }
}

/// Any removal that DNF plans is unexpected, apart from the old kernels.
fn commands<'a>(script: &'a str, user: &'a User) -> Commands<'a> {
    Commands {
        script,
        user,
        removes: &[],
        mok_code: None,
    }
}

fn failure(outcome: Outcome) -> Option<UpdateOutcome> {
    match outcome {
        Outcome::Failed { reason, messages } => Some(UpdateOutcome::Failed { reason, messages }),
        _ => None,
    }
}
