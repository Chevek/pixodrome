//! The fake machine, which also executes: it notes the commands in order and
//! simulates their successes, their failures and what they change. It never
//! touches the real system.

#[path = "../../../engine/tests/fake_machine/mod.rs"]
pub mod fake_machine;

use std::collections::{BTreeSet, HashMap, HashSet};
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use fake_machine::FakeMachine;
use pixodrome_application::background::{BUILD_FAILED, BUILDING, BUILDING_ENDS};
use pixodrome_application::session::{Helper, Restart, Restarter};
use pixodrome_application::transaction::{Change, Kernels, PlannedPackage, Record};
use pixodrome_application::{
    CHECK_UPDATES, Commands, Executor, HISTORY, LogFile, Output, PROOF, User, helper,
};
use pixodrome_engine::{CommandOutput, Machine};
use serde_json::{Value, json};

/// Finds the processes that the display manager started for the session of alice.
const SESSION_PROCESSES: &str = r#"session="$(loginctl show-user 1000 --property=Display --value)" && [[ $session ]] &&
leader="$(loginctl show-session "$session" --property=Leader --value)" && (( leader > 1 )) &&
cat /proc/"$leader"/task/*/children"#;

/// How `pkexec` answers.
enum Authorisation {
    Given,
    /// It ends with this code, without starting the helper.
    Refused(i32),
}

/// A simulated machine with its real root helper, in the same process. Commands
/// that the test did not describe panic, as in [`FakeMachine`].
pub struct FakeComputer {
    pub machine: FakeMachine,
    executions: HashMap<String, Execution>,
    executed: Mutex<Vec<String>>,
    checked_as_root: HashSet<String>,
    checked_as_user: HashSet<String>,
    authorisation: Authorisation,
    control: Mutex<Control>,
    /// The history of DNF, the last transaction first.
    history: Mutex<Vec<Value>>,
    /// The helper is killed after this many lines.
    killed_after: Option<usize>,
    restarts: Mutex<Vec<Restart>>,
    refuses_to_restart: bool,
    root_log: RootLog,
    /// The logs of root and the state directory of alice.
    files: TestDirectory,
}

/// Whether the log of root can be written.
enum RootLog {
    Possible,
    Impossible,
    /// The disk is full after this many lines.
    FullAfter(usize),
}

/// A real directory for one test, removed at its end.
pub struct TestDirectory(PathBuf);

impl TestDirectory {
    pub fn new() -> Self {
        static COUNT: AtomicU32 = AtomicU32::new(0);
        let count = COUNT.fetch_add(1, Ordering::Relaxed);
        let name = format!("pixodrome-{}-{count}", std::process::id());
        let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TestDirectory {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// The text of each log of this directory, the oldest first.
fn logs(directory: &Path) -> Vec<String> {
    let Ok(entries) = fs::read_dir(directory) else {
        return Vec::new();
    };
    let mut paths: Vec<_> = entries.map(|entry| entry.unwrap().path()).collect();
    paths.sort();
    let texts = paths.iter().map(|path| fs::read_to_string(path).unwrap());
    texts.collect()
}

/// What DNF does with the control of its transactions.
#[derive(Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub enum Control {
    Blocks,
    /// The plugin is absent or disabled: the control is never asked.
    NotAsked,
    /// DNF goes on after a refusal.
    Ignored,
    /// DNF is blocked by something else, which leaves no record.
    BlockedByAnother,
}

/// A transaction of the commands, as DNF calculates it.
struct Planned {
    packages: Vec<PlannedPackage>,
    /// With `--no-plugins` for example, by this login identifier.
    uncontrolled_by: Option<u32>,
    late: bool,
}

/// What root commands do when they run.
#[derive(Default)]
pub struct Execution {
    result: Option<Result<Option<i32>, io::ErrorKind>>,
    lines: Vec<String>,
    transactions: Vec<Planned>,
    ignores_errors: bool,
    breaks_control: Option<Control>,
    changes: Vec<(String, i32)>,
}

// Each test file uses only a part of it.
#[allow(dead_code)]
impl Execution {
    pub fn succeeds() -> Self {
        Self::default()
    }

    pub fn fails(code: i32) -> Self {
        Self {
            result: Some(Ok(Some(code))),
            ..Self::default()
        }
    }

    pub fn is_killed() -> Self {
        Self {
            result: Some(Ok(None)),
            ..Self::default()
        }
    }

    pub fn cannot_start(error: io::ErrorKind) -> Self {
        Self {
            result: Some(Err(error)),
            ..Self::default()
        }
    }

    pub fn printing(mut self, line: &str) -> Self {
        self.lines.push(line.into());
        self
    }

    /// DNF calculates this transaction: "I fonts 2-1" installs, "U" upgrades, "D"
    /// downgrades, "R" reinstalls, "E" removes, "O" is the version or the package
    /// whose place is taken, "C" changes the reason only. The real control judges
    /// it. If it is blocked, the commands end there.
    pub fn transaction(self, packages: &[&str]) -> Self {
        self.planned(packages, None, false)
    }

    /// The same, but an earlier step left the program that does it.
    pub fn late_transaction(self, packages: &[&str]) -> Self {
        self.planned(packages, None, true)
    }

    /// DNF runs this transaction without the control, from a program of this login.
    pub fn uncontrolled_transaction(self, login: u32, packages: &[&str]) -> Self {
        self.planned(packages, Some(login), false)
    }

    fn planned(mut self, packages: &[&str], uncontrolled_by: Option<u32>, late: bool) -> Self {
        let packages = packages.iter().map(|package| {
            let [action, name, evr] = package.split(' ').collect::<Vec<_>>()[..] else {
                panic!("not a package: {package}");
            };
            let planned = json!({
                "action": action,
                "name": name,
                "arch": "x86_64",
                "evr": evr,
                "full_nevra": format!("{name}-0:{evr}.x86_64"),
            });
            serde_json::from_value(planned).unwrap()
        });
        self.transactions.push(Planned {
            packages: packages.collect(),
            uncontrolled_by,
            late,
        });
        self
    }

    /// The commands go on after a blocked transaction, as with `|| true`.
    pub fn ignoring_errors(mut self) -> Self {
        self.ignores_errors = true;
        self
    }

    /// From then on, the control does this.
    pub fn breaking_control(mut self, control: Control) -> Self {
        self.breaks_control = Some(control);
        self
    }

    /// From then on, this check ends with this exit code.
    pub fn changing(mut self, check: &str, code: i32) -> Self {
        self.changes.push((check.trim().into(), code));
        self
    }
}

#[allow(dead_code)]
impl FakeComputer {
    /// This machine, where alice asks for the application, from the desktop that
    /// it announces. No system update waits, and no driver is being built.
    pub fn new(machine: FakeMachine) -> Self {
        let desktop = machine.env_var("XDG_CURRENT_DESKTOP");
        let files = TestDirectory::new();
        let state = files.path().join("state");
        let computer = Self {
            machine: machine
                .env("PKEXEC_UID", Some("1000"))
                .env("XDG_STATE_HOME", state.to_str())
                .printing_command(
                    "getent passwd 1000",
                    "alice:x:1000:1001:Alice:/home/alice:/bin/bash\n",
                )
                .file("/proc/self/loginuid", "1000")
                .printing_command(HISTORY, "[]")
                .command(CHECK_UPDATES, 0, "")
                .command(BUILDING, 1, "")
                .command(BUILD_FAILED, 1, ""),
            executions: HashMap::new(),
            executed: Mutex::default(),
            checked_as_root: HashSet::new(),
            checked_as_user: HashSet::new(),
            authorisation: Authorisation::Given,
            control: Mutex::new(Control::Blocks),
            history: Mutex::default(),
            killed_after: None,
            restarts: Mutex::default(),
            refuses_to_restart: false,
            root_log: RootLog::Possible,
            files,
        };
        computer.logged_into(desktop.as_deref())
    }

    /// The display manager opened the session of alice on this desktop, whatever
    /// the interface believes. `None`: it named none.
    pub fn logged_into(mut self, desktop: Option<&str>) -> Self {
        let named = desktop.map(|desktop| format!("XDG_CURRENT_DESKTOP={desktop}\0"));
        let environment = format!("LANG=C\0{}HOME=/home/alice\0", named.unwrap_or_default());
        self.machine = self
            .machine
            .printing_command(SESSION_PROCESSES, "4321 \n")
            .file("/proc/4321/environ", &environment);
        self
    }

    /// What these root commands of the catalogue do.
    pub fn when_run(mut self, script: &str, execution: Execution) -> Self {
        self.executions.insert(script.trim().into(), execution);
        self
    }

    /// This check gives no answer without root.
    pub fn checked_as_root(mut self, check: &str) -> Self {
        self.checked_as_root.insert(check.trim().into());
        self
    }

    /// This check would look at the wrong user as root.
    pub fn checked_as_user(mut self, check: &str) -> Self {
        self.checked_as_user.insert(check.trim().into());
        self
    }

    /// The search for system updates ends with this code of `dnf`.
    pub fn checking_updates(self, code: i32) -> Self {
        self.machine.change_command(CHECK_UPDATES, code, "");
        self
    }

    /// A driver is still being built once the commands have ended.
    pub fn building_a_driver(mut self, end: Build) -> Self {
        self.machine = self.machine.command(BUILDING, 0, "");
        self.machine = match end {
            Build::Succeeds => self.machine.command(BUILDING_ENDS, 0, ""),
            Build::Fails => {
                let machine = self.machine.command(BUILDING_ENDS, 0, "");
                machine.command(BUILD_FAILED, 0, "")
            }
            Build::NeverEnds => {
                let error = io::ErrorKind::TimedOut;
                self.machine.failing_command(BUILDING_ENDS, error)
            }
        };
        self
    }

    /// As when an application asks not to be interrupted.
    pub fn refusing_to_restart(mut self) -> Self {
        self.refuses_to_restart = true;
        self
    }

    /// The restarts that were asked for, in order.
    pub fn restarts(&self) -> Vec<Restart> {
        self.restarts.lock().unwrap().clone()
    }

    /// `pkexec` ends with this code, without starting the helper.
    pub fn not_authorised(mut self, code: i32) -> Self {
        self.authorisation = Authorisation::Refused(code);
        self
    }

    /// The interface receives only this many lines: the helper is killed then.
    pub fn killed_after(mut self, lines: usize) -> Self {
        self.killed_after = Some(lines);
        self
    }

    /// The log of root cannot be created.
    pub fn without_root_log(mut self) -> Self {
        self.root_log = RootLog::Impossible;
        self
    }

    /// The log of root can only keep this many lines.
    pub fn with_root_log_full_after(mut self, lines: usize) -> Self {
        self.root_log = RootLog::FullAfter(lines);
        self
    }

    /// The text of the logs that only root can read, the oldest first.
    pub fn root_logs(&self) -> Vec<String> {
        logs(&self.files.path().join("root"))
    }

    /// The text of the copies of the user, the oldest first.
    pub fn copies(&self) -> Vec<String> {
        logs(&self.files.path().join("state/pixodrome"))
    }

    /// What the control does from the beginning.
    pub fn control(self, control: Control) -> Self {
        *self.control.lock().unwrap() = control;
        self
    }

    /// DNF runs a transaction: it goes into its history.
    fn write_history(&self, login: u32, changes: &BTreeSet<Change>) {
        let mut history = self.history.lock().unwrap();
        let id = history.len() + 1;
        history.insert(0, json!({ "id": id, "user_id": login }));
        let list = Value::from(history.clone()).to_string();
        self.machine.change_output(HISTORY, &list);
        let details = json!([{ "id": id, "packages": changes }]).to_string();
        let script = format!("dnf history info --json {id}");
        self.machine.change_output(&script, &details);
    }

    /// What `dnf` does with this transaction: the changes to make, or `None` if it
    /// is blocked.
    fn ask_control(
        &self,
        planned: &Planned,
        removes: &[String],
        on_output: &mut dyn FnMut(Output),
    ) -> Option<BTreeSet<Change>> {
        let kernels = Kernels {
            installed: &[],
            limit: 3,
            requires: &|_| Vec::new(),
        };
        let record = Record::judge(&planned.packages, &kernels, removes, "a-random-token");
        let (refusal, changes) = (record.refusal.clone(), record.changes.clone());
        let control = *self.control.lock().unwrap();
        if planned.uncontrolled_by.is_some() || control == Control::NotAsked {
            return Some(changes);
        }
        if control == Control::BlockedByAnother {
            on_output(Output::Line("Action sent error message: another reason"));
            return None;
        }
        on_output(if planned.late {
            Output::LateTransaction(record)
        } else {
            Output::Transaction(record)
        });
        let refusal = refusal.filter(|_| control == Control::Blocks);
        if let Some(refusal) = &refusal {
            on_output(Output::Line(&format!(
                "Action sent error message: {refusal}"
            )));
        }
        refusal.is_none().then_some(changes)
    }

    /// The root commands that have run, in order, without the proofs that the
    /// control works.
    pub fn executed(&self) -> Vec<String> {
        self.executed.lock().unwrap().clone()
    }
}

impl Executor for FakeComputer {
    fn execute(
        &self,
        commands: &Commands,
        on_output: &mut dyn FnMut(Output),
    ) -> io::Result<Option<i32>> {
        assert_eq!(commands.user.name, "alice");
        let script = commands.script.trim();
        if script == PROOF {
            // --assumeno: nothing is done, whatever the control says.
            let removal = Execution::default().transaction(&["E libdnf5-plugin-actions 5.4-1"]);
            self.ask_control(&removal.transactions[0], commands.removes, on_output);
            return Ok(Some(1));
        }
        self.executed.lock().unwrap().push(script.into());
        let Some(execution) = self.executions.get(script) else {
            panic!("unexpected root commands {script}");
        };
        for planned in &execution.transactions {
            match self.ask_control(planned, commands.removes, on_output) {
                Some(changes) => {
                    self.write_history(planned.uncontrolled_by.unwrap_or(1000), &changes);
                }
                None if planned.late || execution.ignores_errors => {}
                None => return Ok(Some(1)),
            }
        }
        if let Some(control) = execution.breaks_control {
            *self.control.lock().unwrap() = control;
        }
        for line in &execution.lines {
            on_output(Output::Line(line));
        }
        for (check, code) in &execution.changes {
            self.machine.change_command(check, *code, "");
        }
        match execution.result {
            None => Ok(Some(0)),
            Some(Ok(code)) => Ok(code),
            Some(Err(kind)) => Err(kind.into()),
        }
    }

    fn run_as_user(&self, user: &User, script: &str, limit: Duration) -> io::Result<CommandOutput> {
        assert_eq!((user.uid, user.gid), (1000, 1001));
        assert_eq!(user.home, "/home/alice");
        assert!(
            !self.checked_as_root.contains(script.trim()),
            "only root can run {script}"
        );
        self.machine.run(script, limit)
    }

    fn create_log(&self) -> io::Result<Box<dyn Write>> {
        match self.root_log {
            RootLog::Possible => {
                let log = LogFile::create(&self.files.path().join("root"))?;
                log.remove_older();
                Ok(Box::new(log))
            }
            RootLog::Impossible => Err(io::ErrorKind::ReadOnlyFilesystem.into()),
            RootLog::FullAfter(lines) => Ok(Box::new(SmallDisk(lines))),
        }
    }
}

/// Has room for this many lines.
struct SmallDisk(usize);

impl io::Write for SmallDisk {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0 = self.0.checked_sub(1).ok_or(io::ErrorKind::StorageFull)?;
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// The machine as the helper sees it, after `pkexec`.
struct AsRoot<'a>(&'a FakeComputer);

impl Machine for AsRoot<'_> {
    fn read_file(&self, path: &str) -> io::Result<String> {
        self.0.machine.read_file(path)
    }

    fn read_bytes(&self, path: &str) -> io::Result<Vec<u8>> {
        self.0.machine.read_bytes(path)
    }

    fn list_dir(&self, path: &str) -> io::Result<Vec<String>> {
        self.0.machine.list_dir(path)
    }

    fn env_var(&self, name: &str) -> Option<String> {
        assert_eq!(name, "PKEXEC_UID", "pkexec clears the environment");
        self.0.machine.env_var(name)
    }

    fn run(&self, script: &str, limit: Duration) -> io::Result<CommandOutput> {
        assert!(
            !self.0.checked_as_user.contains(script.trim()),
            "root cannot answer for the user: {script}"
        );
        self.0.machine.run(script, limit)
    }
}

/// How the build of a driver in the background ends.
#[allow(dead_code)]
pub enum Build {
    Succeeds,
    Fails,
    NeverEnds,
}

impl Restarter for FakeComputer {
    fn restart(&self, restart: Restart) -> io::Result<()> {
        self.restarts.lock().unwrap().push(restart);
        if self.refuses_to_restart {
            return Err(io::Error::other("inhibited"));
        }
        Ok(())
    }
}

/// Gives each whole line that the helper writes, at once.
struct Lines<'a> {
    pending: Vec<u8>,
    left: Option<usize>,
    on_line: &'a mut dyn FnMut(&str),
}

impl io::Write for Lines<'_> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        for byte in bytes {
            if *byte != b'\n' {
                self.pending.push(*byte);
                continue;
            }
            let line = std::mem::take(&mut self.pending);
            if self.left == Some(0) {
                continue;
            }
            self.left = self.left.map(|left| left - 1);
            (self.on_line)(std::str::from_utf8(&line).unwrap());
        }
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Helper for FakeComputer {
    fn run(&self, ids: &[String], on_line: &mut dyn FnMut(&str)) -> io::Result<Option<i32>> {
        if let Authorisation::Refused(code) = self.authorisation {
            return Ok(Some(code));
        }
        let mut lines = Lines {
            pending: Vec::new(),
            left: self.killed_after,
            on_line,
        };
        helper::run(ids, &AsRoot(self), self, &mut lines);
        Ok(self.killed_after.is_none().then_some(0))
    }
}
