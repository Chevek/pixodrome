//! The preliminary update on the simulated machine: what DNF prepares, whether the next
//! start installs it, and the start itself.

use std::io;
use std::time::{SystemTime, UNIX_EPOCH};

use pixodrome_application::update::last::{LOG, STATE};
use pixodrome_application::update::{ARM, CLEAN, IS_ARMED, PREPARE};
use pixodrome_application::{CHANGED_SINCE_START, CHECK_UPDATES, Commands, HISTORY, Output};
use serde_json::{Value, json};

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
    /// Another end than a success, for the next start only.
    next_start: Option<Start>,
    /// The clock when the start installs them, in hours before now.
    hours_ago: u64,
}

/// How a start that should install the updates ends instead.
#[derive(Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub enum Start {
    /// DNF fails after some packages.
    Fails,
    /// The power goes off meanwhile.
    IsCut,
    /// DNF refuses to begin, as the packages changed after the preparation.
    RunsNothing,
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

    /// The next start does not install the updates, and those after it can.
    pub fn when_the_update_starts(self, start: Start) -> Self {
        self.offline.lock().unwrap().next_start = Some(start);
        self
    }

    /// The start will install the updates this long ago.
    pub fn installing_the_updates_hours_ago(self, hours: u64) -> Self {
        self.offline.lock().unwrap().hours_ago = hours;
        self
    }

    /// DNF finds this again, after a first update.
    pub fn publish_updates(&self, preparation: Execution) {
        self.offline.lock().unwrap().updates = Some(preparation);
        self.machine.change_command(CHECK_UPDATES, 100, "");
    }

    /// These repositories do not answer to the search, which ends with this code.
    pub fn with_unreachable_repositories(self, ids: &[&str], code: i32) -> Self {
        self.machine.change_command(CHECK_UPDATES, code, "");
        self.machine.print_also(CHECK_UPDATES, &ids.join("\n"));
        self
    }

    /// These packages changed since the computer started.
    pub fn having_changed_since_the_start(self, names: &[&str]) -> Self {
        self.machine
            .change_output(CHANGED_SINCE_START, &names.join("\n"));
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
        let status = match *offline {
            Offline { is_armed: true, .. } => Some("ready"),
            Offline {
                is_prepared: true, ..
            } => Some("download-complete"),
            _ => None,
        };
        // Preparing nothing leaves what was there.
        if status.is_some() || commands.script == CLEAN {
            self.write_state(status);
        }
        Some(result)
    }

    /// The start installs what is armed.
    pub(super) fn install_what_is_armed(&self) {
        let mut offline = self.offline.lock().unwrap();
        if std::mem::take(&mut offline.is_armed) {
            self.machine.change_command(IS_ARMED, 1, "");
            let end = offline.next_start.take();
            match end {
                None => self.write_state(None),
                Some(Start::RunsNothing) => return,
                Some(Start::Fails | Start::IsCut) => {
                    self.write_state(Some("transaction-incomplete"));
                }
            }
            let since = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
            self.write_offline_history(end, since.as_secs() - offline.hours_ago * 3600);
            if end.is_some() {
                return;
            }
            offline.is_prepared = false;
            offline.is_installed = true;
            offline.updates = None;
            self.machine.change_command(CHECK_UPDATES, 0, "");
        }
    }

    fn write_state(&self, status: Option<&str>) {
        let text = status.map(|status| format!("status = \"{status}\"\n"));
        let text = text.as_ref().map(|text| text.as_bytes());
        self.machine
            .change_file(STATE, text.ok_or(io::ErrorKind::NotFound));
    }

    fn write_offline_history(&self, end: Option<Start>, end_time: u64) {
        let status = match end {
            None => "Ok",
            Some(Start::IsCut) => "Started",
            Some(_) => "Error",
        };
        let mut history = self.history.lock().unwrap();
        let id = history.len() + 1;
        let done = json!({
            "id": id,
            "user_id": 0,
            "command_line": "dnf upgrade --offline --refresh -y",
            "status": status,
            "end_time": end_time,
        });
        history.insert(0, done);
        let list = Value::from(history.clone()).to_string();
        self.machine.change_output(HISTORY, &list);
        let log = ">>> Error in %pre scriptlet: app\nTransaction failed: Rpm transaction failed.\n";
        self.machine.change_output(LOG, log);
    }
}
