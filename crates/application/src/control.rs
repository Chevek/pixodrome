//! The control of the DNF transactions, on the side of the helper (docs/adr/0007):
//! it must be seen to block before anything runs, and nothing may escape it.

use std::collections::BTreeSet;
use std::time::Duration;

use pixodrome_engine::Machine;
use serde::Deserialize;
use serde::de::DeserializeOwned;

use crate::transaction::{Change, Record, Removals, removes_a_package};
use crate::{Commands, Executor, Output, User};

/// For what DNF only has to read.
pub(crate) const LIMIT: Duration = Duration::from_secs(60);

/// Asks for a removal that is never declared. `--assumeno` answers no in place of
/// the control if it does not block, so that nothing is ever removed.
pub const PROOF: &str = "timeout 60 dnf remove --assumeno libdnf5-plugin-actions";

/// Every transaction that DNF has run, whether it was controlled or not.
pub const HISTORY: &str = "dnf history list --json";

/// What an unset login identifier is for the kernel.
const NO_LOGIN: u32 = u32::MAX;

/// Why commands do not count as run under control.
pub(crate) enum Problem {
    /// The control does not block: the commands were not run.
    NotControlled,
    /// The commands could not be started.
    NotRun,
    /// These packages would have been removed.
    Unexpected(Vec<String>),
    /// DNF ran a transaction of which there is no record.
    Uncontrolled,
}

pub(crate) struct Control<'a> {
    user: &'a User,
    machine: &'a dyn Machine,
    executor: &'a dyn Executor,
    /// What DNF was allowed to do since the beginning. A program left in the
    /// background may do it later.
    allowed: Vec<BTreeSet<Change>>,
}

impl<'a> Control<'a> {
    pub fn new(user: &'a User, machine: &'a dyn Machine, executor: &'a dyn Executor) -> Self {
        Self {
            user,
            machine,
            executor,
            allowed: Vec::new(),
        }
    }

    /// Whether an unexpected removal is really blocked, here and now. The exit code
    /// of DNF would prove nothing, as `--assumeno` always fails. The record alone
    /// neither: DNF may ignore the refusal. It must print it.
    pub fn blocks(&mut self) -> bool {
        let commands = Commands {
            script: PROOF,
            user: self.user,
            removes: Removals::Declared(&[]),
            mok_code: None,
        };
        let (mut lines, mut refusals) = (Vec::new(), Vec::new());
        let result = self
            .executor
            .execute(&commands, &mut |output| match output {
                Output::Line(line) => lines.push(line.to_owned()),
                Output::Transaction(record) => refusals.extend(record.refusal),
                Output::LateTransaction(record) => allow(&mut self.allowed, &record),
            });
        let is_printed = |refusal: &String| lines.iter().any(|line| line.contains(refusal));
        result.is_ok() && !refusals.is_empty() && refusals.iter().all(is_printed)
    }

    /// Runs commands, if the control works, and gives their exit code if nothing
    /// escaped it. The control is proved again each time: earlier commands may have
    /// changed the configuration of DNF.
    pub fn execute(
        &mut self,
        commands: &Commands,
        on_output: &mut dyn FnMut(Output),
    ) -> Result<Option<i32>, Problem> {
        if !self.blocks() {
            return Err(Problem::NotControlled);
        }
        let last = self.last_transaction().ok_or(Problem::NotControlled)?;
        let mut unexpected = BTreeSet::new();
        let result = self.executor.execute(commands, &mut |output| {
            match &output {
                Output::Line(_) => {}
                Output::Transaction(record) => {
                    unexpected.extend(record.transaction.unexpected.iter().cloned());
                    allow(&mut self.allowed, record);
                }
                // The step that it belongs to is over.
                Output::LateTransaction(record) => allow(&mut self.allowed, record),
            }
            on_output(output);
        });
        // Even if the commands went on after it.
        if !unexpected.is_empty() {
            return Err(Problem::Unexpected(unexpected.into_iter().collect()));
        }
        if !self.recorded_since(last) {
            return Err(Problem::Uncontrolled);
        }
        result.map_err(|_| Problem::NotRun)
    }

    /// The last transaction in the history, 0 if there is none yet.
    pub(crate) fn last_transaction(&self) -> Option<u64> {
        let done: Vec<Done> = self.read(HISTORY)?;
        Some(done.iter().map(|done| done.id).max().unwrap_or(0))
    }

    /// Whether DNF did nothing after this transaction that was not allowed. Without
    /// an answer, no.
    fn recorded_since(&mut self, last: u64) -> bool {
        let Some(done) = self.read::<Vec<Done>>(HISTORY) else {
            return false;
        };
        let mut new = done.iter().filter(|done| done.id > last);
        new.all(|done| self.is_accounted_for(done).unwrap_or(false))
    }

    /// Each record allows one transaction, with exactly the same changes.
    fn is_accounted_for(&mut self, done: &Done) -> Option<bool> {
        let details: Vec<Details> = self.read(&format!("dnf history info --json {}", done.id))?;
        let details = details.into_iter().find(|details| details.id == done.id)?;
        let changes: BTreeSet<_> = details.packages.into_iter().collect();
        let recorded = self.allowed.iter().position(|allowed| *allowed == changes);
        if let Some(index) = recorded {
            self.allowed.swap_remove(index);
        }
        Some(recorded.is_some() || self.is_from_a_service(done, &changes))
    }

    /// Whether another program than the commands did it, such as the service of an
    /// app store or `akmods@.service`: it does not come from the session of the
    /// user. A service that removes a package, or replaces it by one of another name,
    /// is not excused, as commands could have started it.
    fn is_from_a_service(&self, done: &Done, changes: &BTreeSet<Change>) -> bool {
        let login = self.machine.read_file("/proc/self/loginuid").ok();
        let login = login.and_then(|login| login.trim().parse().ok());
        let login = login.filter(|login| *login != NO_LOGIN);
        login.is_some_and(|login: u32| login != done.user_id) && !removes_a_package(changes)
    }

    fn read<T: DeserializeOwned>(&self, script: &str) -> Option<T> {
        let output = self.machine.run(script, LIMIT).ok()?;
        (output.code == Some(0)).then_some(())?;
        serde_json::from_str(&output.stdout).ok()
    }
}

fn allow(allowed: &mut Vec<BTreeSet<Change>>, record: &Record) {
    if record.refusal.is_none() {
        allowed.push(record.changes.clone());
    }
}

/// A transaction in the history.
#[derive(Deserialize)]
struct Done {
    id: u64,
    /// The login identifier of the program that ran it, or its user without one.
    user_id: u32,
}

#[derive(Deserialize)]
struct Details {
    id: u64,
    packages: Vec<Change>,
}
