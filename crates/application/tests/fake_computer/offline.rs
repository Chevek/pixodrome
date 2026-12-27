//! The preliminary update on the simulated machine: what DNF prepares, whether the next
//! start installs it, and the start itself.

use std::io;

use pixodrome_application::update::{ARM, CLEAN, IS_ARMED, PREPARE, PREPARED};
use pixodrome_application::{CHECK_UPDATES, Commands, Output};
use serde_json::{Value, json};

use super::{Execution, FakeComputer, Planned};

/// What DNF keeps for the next start.
#[derive(Default)]
pub struct Offline {
    /// What DNF would do, if updates wait.
    updates: Option<Execution>,
    is_prepared: bool,
    is_armed: bool,
    is_installed: bool,
    /// Another tool has its own update for the next start.
    other_is_armed: bool,
    cannot_clean: bool,
    keeps_another: bool,
    /// What happens while the user thinks about the first question.
    meanwhile: Option<Meanwhile>,
}

enum Meanwhile {
    Prepares(Execution),
    Installs(Execution),
}

/// The file of DNF for a transaction prepared: the epoch 0 is left out there.
fn prepared(planned: &Planned) -> Vec<u8> {
    let packages = planned.packages.iter().map(|package| {
        let nevra = format!("{}-{}.{}", package.name, package.evr, package.arch);
        json!({ "nevra": nevra, "action": package.action, "reason": "User" })
    });
    let packages: Vec<Value> = packages.collect();
    json!({ "rpms": packages, "version": "1.0" })
        .to_string()
        .into()
}

#[allow(dead_code)]
impl FakeComputer {
    /// System updates wait, and DNF does this to prepare them: see
    /// [`Execution::transaction`].
    pub fn with_updates(self, preparation: Execution) -> Self {
        self.offline.lock().unwrap().updates = Some(preparation);
        self.checking_updates(100)
    }

    /// Discover has its own update for the next start.
    pub fn with_an_update_of_discover(self) -> Self {
        self.offline.lock().unwrap().other_is_armed = true;
        self
    }

    /// While the user thinks about the first question, another program prepares this in
    /// place of what was shown. DNF finds the same then.
    pub fn preparing_something_else_meanwhile(self, preparation: Execution) -> Self {
        let meanwhile = Meanwhile::Prepares(preparation);
        self.offline.lock().unwrap().meanwhile = Some(meanwhile);
        self
    }

    /// While the user thinks about the first question, DNF does this transaction.
    pub fn installing_meanwhile(self, packages: &[&str]) -> Self {
        let installation = Execution::succeeds().transaction(packages);
        let meanwhile = Meanwhile::Installs(installation);
        self.offline.lock().unwrap().meanwhile = Some(meanwhile);
        self
    }

    /// What DNF keeps for the next start is not what it told the control.
    pub fn keeping_another_transaction(self) -> Self {
        self.offline.lock().unwrap().keeps_another = true;
        self
    }

    /// The user is being asked.
    pub(super) fn let_time_pass(&self) {
        let mut offline = self.offline.lock().unwrap();
        match offline.meanwhile.take() {
            None => {}
            Some(Meanwhile::Prepares(preparation)) => {
                let file = prepared(&preparation.transactions[0]);
                self.machine.change_file(PREPARED, Ok(&file));
                offline.updates = Some(preparation);
            }
            Some(Meanwhile::Installs(installation)) => {
                self.write_history(1000, &installation.transactions[0].changes());
            }
        }
    }

    /// What DNF prepared cannot be removed.
    pub fn without_cleaning(self) -> Self {
        self.offline.lock().unwrap().cannot_clean = true;
        self
    }

    /// Whether DNF still keeps something prepared, armed or not.
    pub fn has_a_prepared_update(&self) -> bool {
        self.offline.lock().unwrap().is_prepared
    }

    /// Whether a start has installed the updates.
    pub fn has_installed_the_updates(&self) -> bool {
        self.offline.lock().unwrap().is_installed
    }

    pub fn has_an_update_of_discover(&self) -> bool {
        self.offline.lock().unwrap().other_is_armed
    }

    /// Runs the commands of the preliminary update. `None` for the others.
    pub(super) fn execute_offline(
        &self,
        commands: &Commands,
        on_output: &mut dyn FnMut(Output),
    ) -> Option<io::Result<Option<i32>>> {
        let mut offline = self.offline.lock().unwrap();
        let result = match commands.script {
            PREPARE => {
                assert!(!PREPARE.contains("--allowerasing"));
                offline.is_armed = false;
                let nothing = Execution::succeeds().transaction(&[]);
                let updates = offline.updates.as_ref().unwrap_or(&nothing);
                if updates.stopped_meanwhile {
                    self.ask_to_stop();
                }
                let updates_file = updates.transactions.last().map(prepared);
                let updates_file = updates_file.map(|file| match offline.keeps_another {
                    true => br#"{"rpms":[]}"#.to_vec(),
                    false => file,
                });
                let mut changes = false;
                for planned in &updates.transactions {
                    let accepted = self.ask_control(planned, commands.removes, on_output);
                    if accepted.is_none() {
                        return Some(Ok(Some(1)));
                    }
                    changes |= !planned.packages.is_empty();
                }
                let print = &mut |line: &str| on_output(Output::Line(line));
                let result = updates.run(&self.machine, print);
                offline.is_prepared |= changes;
                if let Some(planned) = updates_file {
                    self.machine.change_file(PREPARED, Ok(&planned));
                }
                result
            }
            ARM => {
                assert!(offline.is_prepared, "nothing to arm");
                offline.is_armed = !offline.other_is_armed;
                Ok(Some(0))
            }
            CLEAN if offline.cannot_clean => Ok(Some(1)),
            CLEAN => {
                (offline.is_prepared, offline.is_armed) = (false, false);
                let error = io::ErrorKind::NotFound;
                self.machine.change_file(PREPARED, Err(error));
                Ok(Some(0))
            }
            _ => return None,
        };
        let code = if offline.is_armed { 0 } else { 1 };
        self.machine.change_command(IS_ARMED, code, "");
        Some(result)
    }

    /// The start installs what is armed.
    pub(super) fn install_what_is_armed(&self) {
        let mut offline = self.offline.lock().unwrap();
        if std::mem::take(&mut offline.is_armed) {
            offline.is_prepared = false;
            offline.is_installed = true;
            offline.updates = None;
            self.machine.change_command(IS_ARMED, 1, "");
            self.machine.change_command(CHECK_UPDATES, 0, "");
        }
    }
}
