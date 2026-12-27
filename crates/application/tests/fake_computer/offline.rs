//! The preliminary update on the simulated machine: what DNF prepares, whether the next
//! start installs it, and the start itself.

use std::io;

use pixodrome_application::update::{ARM, CLEAN, IS_ARMED, PREPARE};
use pixodrome_application::{CHECK_UPDATES, Commands, Output};

use super::{Execution, FakeComputer};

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
