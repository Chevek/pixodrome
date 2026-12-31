//! The preliminary update on the simulated machine: what DNF prepares, whether the next
//! start installs it, and the start itself.

use std::io;
use std::time::{SystemTime, UNIX_EPOCH};

use pixodrome_application::update::last::{LOG, STATE};
use pixodrome_application::update::module::PREPARE_WITH_MODULE;
use pixodrome_application::update::scheduled::SCHEDULED;
use pixodrome_application::update::{ARM, CLEAN, IS_ARMED, PREPARE, PREPARE_AS_READ, PREPARED};
use pixodrome_application::{
    CHANGED_SINCE_START, CHECK_UPDATES, Commands, HISTORY, ONLY_HELD_BACK, Output,
};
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
    other: Option<Other>,
    cannot_clean: bool,
    /// Another end than a success, for the next start only.
    next_start: Option<Start>,
    /// The clock when the start installs them, in hours before now.
    hours_ago: u64,
    keeps_another: bool,
    /// What happens while the user thinks about the first question of the helper.
    meanwhile: Option<Meanwhile>,
    /// What another tool arms while the user thinks about the next question of the command.
    before_answer: Option<Other>,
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

/// Whose update the next start installs, if it is not that of Pixodrome.
#[derive(Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub enum Other {
    /// With PackageKit.
    Discover,
    /// `dnf system-upgrade`, which keeps it where DNF keeps the updates.
    FedoraUpgrade,
    /// A tool that Pixodrome does not know.
    Unknown,
    /// GNOME Software, with DNF: nothing tells it from an update of Pixodrome.
    Software,
}

/// As dnf 5.4.10.0 wrote it in a container, on 27/12/2026.
const UPGRADE: &str = "[offline-transaction-state]\nverb = \"system-upgrade download\"\n\
                       system_releasever = \"44\"\ntarget_releasever = \"45\"\n\
                       status = \"ready\"\n";

enum Meanwhile {
    Arms(Other),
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

    /// Another tool has its own update for the next start.
    pub fn with_an_update_of(self, other: Other) -> Self {
        let mut offline = self.offline.lock().unwrap();
        self.arm_other(&mut offline, other);
        drop(offline);
        self
    }

    /// The same, while the user thinks about the first question.
    pub fn with_an_update_meanwhile_of(self, other: Other) -> Self {
        self.offline.lock().unwrap().meanwhile = Some(Meanwhile::Arms(other));
        self
    }

    /// The same, while the user thinks about the first question of the command.
    pub fn with_an_update_before_the_answer_of(self, other: Other) -> Self {
        self.offline.lock().unwrap().before_answer = Some(other);
        self
    }

    pub fn wait_for_an_answer(&self) {
        if let Some((check, code)) = &self.before_answer {
            self.machine.change_command(check, *code, "");
        }
        if let Some((script, text)) = &self.printed_before_answer {
            self.machine.change_output(script, text);
        }
        let mut offline = self.offline.lock().unwrap();
        if let Some(other) = offline.before_answer.take() {
            self.arm_other(&mut offline, other);
        }
    }

    /// The packages of another version of Fedora are there, but no start installs them.
    pub fn with_a_downloaded_fedora(self) -> Self {
        self.machine.change_file(STATE, Ok(UPGRADE.as_bytes()));
        self
    }

    /// The user updates the system without Pixodrome.
    pub fn update_by_hand(&self) {
        let mut history = self.history.lock().unwrap();
        let id = history.len() + 1;
        let done = json!({
            "id": id, "user_id": 1000, "command_line": "dnf upgrade", "status": "Ok", "end_time": 0,
        });
        history.insert(0, done);
        let list = Value::from(history.clone()).to_string();
        self.machine.change_output(HISTORY, &list);
    }

    fn arm_other(&self, offline: &mut Offline, other: Other) {
        if other == Other::Software {
            (offline.is_prepared, offline.is_armed) = (true, true);
            self.machine.change_command(IS_ARMED, 0, "");
            self.write_state(Some("ready"));
            return self.write_link(offline);
        }
        offline.other = Some(other);
        if other == Other::FedoraUpgrade {
            self.machine.change_file(STATE, Ok(UPGRADE.as_bytes()));
            let packages = br#"{"rpms":[]}"#;
            self.machine.change_file(PREPARED, Ok(packages));
        }
        self.write_link(offline);
    }

    /// What `/system-update` names.
    fn write_link(&self, offline: &Offline) {
        let dnf = "/usr/lib/sysimage/libdnf5/offline\n";
        let link = match offline.other {
            Some(Other::Discover) => "/var/lib/PackageKit/prepared-update\n",
            Some(Other::Unknown) => "/var/lib/other-tool\n",
            Some(Other::FedoraUpgrade | Other::Software) => dnf,
            None if offline.is_armed => dnf,
            None => "",
        };
        self.machine.change_output(SCHEDULED, link);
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
            Some(Meanwhile::Arms(other)) => self.arm_other(&mut offline, other),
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

    /// Whether the next start still installs the update of another tool.
    pub fn has_an_update_of(&self, other: Other) -> bool {
        let offline = self.offline.lock().unwrap();
        match other {
            Other::Software => offline.is_armed,
            other => offline.other == Some(other),
        }
    }

    /// Runs the commands of the preliminary update. `None` for the others.
    pub(super) fn execute_offline(
        &self,
        commands: &Commands,
        on_output: &mut dyn FnMut(Output),
    ) -> Option<io::Result<Option<i32>>> {
        let mut offline = self.offline.lock().unwrap();
        let result = match commands.script {
            PREPARE | PREPARE_AS_READ | PREPARE_WITH_MODULE => {
                assert!(!commands.script.contains("--allowerasing"));
                self.assert_modules_are_ready(commands.script);
                offline.is_armed = false;
                if offline.other == Some(Other::FedoraUpgrade) {
                    offline.other = None;
                }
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
                offline.is_armed = offline.other.is_none();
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
        self.write_link(&offline);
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
        // The other tool does its own work, and only that.
        if offline.other.take().is_some() {
            self.write_link(&offline);
            return;
        }
        if std::mem::take(&mut offline.is_armed) {
            self.write_link(&offline);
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
            let code = if self.holds_something_back() {
                ONLY_HELD_BACK
            } else {
                0
            };
            self.machine.change_command(CHECK_UPDATES, code, "");
        }
    }

    fn write_state(&self, status: Option<&str>) {
        let text = status.map(|status| {
            format!(
                "system_releasever = \"45\"\ntarget_releasever = \"45\"\nstatus = \"{status}\"\n"
            )
        });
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
