//! The root side of the preliminary update.

use std::io::{Read, Write};
use std::sync::{Arc, Mutex};
use std::thread;

use pixodrome_engine::Machine;

use super::answers::Answers;
use super::flatpaks::{self, Installation, Told};
use super::last::{Armed, is_unfinished};
use super::prepared::Prepared;
use super::scheduled::{Scheduled, blocks_an_update, scheduled};
use super::{ARM, CLEAN, IS_ARMED, STEP, UpdateOutcome, UpdatePhase, UpdateReport};
use crate::apply::run_script;
use crate::control::{Control, LIMIT, Problem};
use crate::helper::{Channel, authorise, lock, open_log, serve};
use crate::request::analyse_session;
use crate::transaction::Removals;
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
        executor,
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
    executor.publish_local_key();
    if blocks_an_update(machine).is_some() {
        return Err(vec![RefusalReason::OtherUpdateScheduled]);
    }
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
        has_module_files: false,
    };
    let report = update.run(answers);
    send(&Event::UpdateReport(report));
    Ok(())
}

pub(super) struct Update<'a, 'b> {
    pub(super) user: &'a User,
    pub(super) machine: &'a dyn Machine,
    pub(super) executor: &'a dyn Executor,
    pub(super) control: Control<'a>,
    pub(super) channel: &'a Mutex<Channel<'b>>,
    /// Whether something was made to build the NVIDIA module.
    pub(super) has_module_files: bool,
}

impl Update<'_, '_> {
    fn run(&mut self, answers: &Answers) -> UpdateReport {
        let awake = self.executor.keep_awake().inspect_err(|error| {
            let detail = error.to_string();
            self.send(&Event::SleepNotBlocked { detail });
        });
        if answers.is_stopped() {
            return UpdateReport::NOT_PREPARED;
        }
        self.update_flatpaks();
        if answers.is_stopped() {
            return UpdateReport::NOT_PREPARED;
        }
        // What failed at the last start would stay if nothing is prepared now.
        if is_unfinished(self.machine) {
            self.clean();
        }
        let mut awake = awake.ok();
        let outcome = loop {
            // Again after a change: another kernel may come now. What is built stays.
            let prepared = self.build_modules(answers);
            let prepared = match prepared.and_then(|script| self.prepare(script)) {
                Ok(prepared) => prepared,
                Err(outcome) => break outcome,
            };
            // The user may take time to answer, and shutting down cancels as well.
            drop(awake.take());
            let agrees = answers.ask(|| self.send(&Event::UpdateReady));
            awake = self.executor.keep_awake().ok();
            if !agrees {
                break UpdateOutcome::Cancelled;
            }
            let last_done = self.control.last_transaction();
            if prepared.is_kept(self.machine) && prepared.is_current(last_done) {
                break self.arm();
            }
            self.send(&Event::UpdateChanged);
            answers.withdraw(|| lock(self.channel).request_stop());
            if !answers.is_stopped() {
                // If it fails, the next preparation takes its place all the same.
                self.clean();
            }
            if answers.is_stopped() {
                break UpdateOutcome::Cancelled;
            }
        };
        let is_left = match outcome {
            UpdateOutcome::Armed | UpdateOutcome::NothingToDo => false,
            UpdateOutcome::Cancelled | UpdateOutcome::Failed { .. } | UpdateOutcome::Other(_) => {
                !self.clean()
            }
        };
        let is_module_left = if outcome == UpdateOutcome::Armed {
            self.forget_modules();
            false
        } else {
            !self.clean_modules()
        };
        UpdateReport {
            outcome,
            left_behind: is_left,
            module_left_behind: is_module_left,
        }
    }

    /// Whatever happens to them, the update of the system follows.
    fn update_flatpaks(&self) {
        flatpaks::update(
            Installation::System,
            self.machine,
            |script, on_output| self.execute(script, on_output),
            &mut |told| match told {
                Told::Event(event) => self.send(event),
                Told::Commands(script) => lock(self.channel).log_commands(script),
            },
        );
    }

    /// Fails if another tool has its update for the next start: DNF would cancel it.
    pub(super) fn be_the_only_one(&self) -> Result<(), UpdateOutcome> {
        match blocks_an_update(self.machine) {
            None => Ok(()),
            Some(_) => Err(UpdateOutcome::Failed {
                reason: FailureReason::NotArmed,
                messages: Vec::new(),
            }),
        }
    }

    /// What the user has to agree to, or why there is nothing.
    fn prepare(&mut self, script: &str) -> Result<Prepared, UpdateOutcome> {
        // It may have come during the Flatpaks, the builds or the question.
        self.be_the_only_one()?;
        self.start(UpdatePhase::Preparing, script);
        let last_done = self.control.last_transaction();
        let mut shown = None;
        let commands = commands(script, self.user, Removals::ToConfirm);
        let channel = self.channel;
        let outcome = run_script(
            STEP,
            |on_output| {
                self.control.execute(&commands, &mut |output| {
                    if let Output::Transaction(record) = &output {
                        shown = Some(record.clone());
                    }
                    on_output(output);
                })
            },
            || Ok(Outcome::Applied),
            &mut |event| lock(channel).send(event),
        );
        if let Some(failed) = failure(outcome) {
            return Err(failed);
        }
        if shown
            .as_ref()
            .is_some_and(|record| record.transaction.is_empty())
        {
            return Err(UpdateOutcome::NothingToDo);
        }
        // It is not in the history of DNF yet, where the control would miss it.
        let prepared = shown.map(|record| Prepared::new(&record, last_done));
        prepared
            .filter(|prepared| prepared.is_kept(self.machine))
            .ok_or(UpdateOutcome::Failed {
                reason: FailureReason::UncontrolledTransaction,
                messages: Vec::new(),
            })
    }

    fn arm(&self) -> UpdateOutcome {
        self.start(UpdatePhase::Arming, ARM);
        let last = self.control.last_transaction();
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
        if let Some(failed) = failure(outcome) {
            return failed;
        }
        // Without it, the next analysis cannot tell the result, but still finds what waits.
        if let Some(last) = last {
            let armed = Armed::now(self.machine, last);
            let _ = serde_json::to_string(&armed)
                .map_err(Into::into)
                .and_then(|armed| self.executor.remember_update(&armed));
        }
        UpdateOutcome::Armed
    }

    /// Returns whether nothing is left. Even if the control no longer works: it changes
    /// no package.
    fn clean(&self) -> bool {
        // It took the place of what was prepared here, which is gone.
        if scheduled(self.machine) == Some(Scheduled::FedoraUpgrade) {
            return true;
        }
        self.start(UpdatePhase::Cleaning, CLEAN);
        let outcome = run_script(
            STEP,
            |on_output| self.execute(CLEAN, on_output),
            || Ok(Outcome::Applied),
            &mut |event| self.send(event),
        );
        failure(outcome).is_none()
    }

    pub(super) fn execute(
        &self,
        script: &str,
        on_output: &mut dyn FnMut(Output),
    ) -> Result<Option<i32>, Problem> {
        let commands = commands(script, self.user, Removals::Declared(&[]));
        let result = self.executor.execute(&commands, on_output);
        result.map_err(|_| Problem::NotRun)
    }

    pub(super) fn start(&self, phase: UpdatePhase, script: &str) {
        let mut channel = lock(self.channel);
        channel.send(&Event::UpdatePhase { phase });
        channel.log_commands(script);
    }

    pub(super) fn send(&self, event: &Event) {
        lock(self.channel).send(event);
    }
}

pub(super) fn commands<'a>(script: &'a str, user: &'a User, removes: Removals<'a>) -> Commands<'a> {
    Commands {
        script,
        user,
        removes,
        mok_code: None,
    }
}

pub(super) fn failure(outcome: Outcome) -> Option<UpdateOutcome> {
    match outcome {
        Outcome::Failed { reason, messages } => Some(UpdateOutcome::Failed { reason, messages }),
        _ => None,
    }
}
