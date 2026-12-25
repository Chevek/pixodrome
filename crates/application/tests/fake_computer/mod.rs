//! The fake machine, which also executes: it notes the commands in order and
//! simulates their successes, their failures and what they change. It never
//! touches the real system.

#[path = "../../../engine/tests/fake_machine/mod.rs"]
pub mod fake_machine;

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use fake_machine::FakeMachine;
use pixodrome_application::background::{BUILD_FAILED, BUILDING, BUILDING_ENDS};
use pixodrome_application::mok::{MOK_DELETIONS, MOK_ENROLMENTS};
use pixodrome_application::session::{Helper, Restart, Restarter};
use pixodrome_application::{
    CHECK_UPDATES, Commands, Executor, Hold, InSession, LogFile, Secret, SessionExecutor, Stop,
    User, helper,
};
use pixodrome_engine::{CommandOutput, Machine, Modification};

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
    mok_codes: Mutex<Vec<Option<Secret>>>,
    session_executions: HashMap<String, Execution>,
    executed_in_session: Mutex<Vec<String>>,
    helper_runs: AtomicBool,
    checked_as_root: HashSet<String>,
    checked_as_user: HashSet<String>,
    authorisation: Authorisation,
    /// The helper is killed after this many lines.
    killed_after: Option<usize>,
    /// What the interface of the test uses to stop.
    pub stop: Stop,
    stopped_from_the_start: bool,
    /// Whether the helper has told that it stops.
    stopping: (Mutex<bool>, Condvar),
    already_applying: bool,
    without_logind: bool,
    awake: Arc<AtomicBool>,
    restarts: Mutex<Vec<Restart>>,
    refuses_to_restart: bool,
    root_log: RootLog,
    /// The logs of root and the state directory of alice.
    files: TestDirectory,
}

/// Sleep and shutdown are blocked until it is dropped.
struct Awake(Arc<AtomicBool>);

impl Drop for Awake {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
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

/// What root commands do when they run.
#[derive(Default)]
pub struct Execution {
    result: Option<Result<Option<i32>, io::ErrorKind>>,
    lines: Vec<String>,
    prints_mok_code: bool,
    changes: Vec<(String, i32)>,
    stopped_meanwhile: bool,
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

    /// By mistake, it writes the MOK code that it was given.
    pub fn printing_its_mok_code(mut self) -> Self {
        self.prints_mok_code = true;
        self
    }

    fn run(&self, machine: &FakeMachine, on_line: &mut dyn FnMut(&str)) -> io::Result<Option<i32>> {
        self.lines.iter().for_each(|line| on_line(line));
        for (check, code) in &self.changes {
            machine.change_command(check, *code, "");
        }
        match self.result {
            None => Ok(Some(0)),
            Some(Ok(code)) => Ok(code),
            Some(Err(kind)) => Err(kind.into()),
        }
    }

    /// The interface asks to stop, or is killed, while they run.
    pub fn stopped_meanwhile(mut self) -> Self {
        self.stopped_meanwhile = true;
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
                .command(CHECK_UPDATES, 0, "")
                .command(BUILDING, 1, "")
                .command(BUILD_FAILED, 1, ""),
            executions: HashMap::new(),
            executed: Mutex::default(),
            mok_codes: Mutex::default(),
            session_executions: HashMap::new(),
            executed_in_session: Mutex::default(),
            helper_runs: AtomicBool::new(false),
            checked_as_root: HashSet::new(),
            checked_as_user: HashSet::new(),
            authorisation: Authorisation::Given,
            killed_after: None,
            stop: Stop::default(),
            stopped_from_the_start: false,
            stopping: Default::default(),
            already_applying: false,
            without_logind: false,
            awake: Arc::default(),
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

    /// What these commands do in the session of alice.
    pub fn when_run_in_session(mut self, script: &str, execution: Execution) -> Self {
        self.session_executions
            .insert(script.trim().into(), execution);
        self
    }

    /// The side of alice, for these modifications.
    pub fn in_session<'a>(&'a self, modifications: &[&'a Modification]) -> InSession<'a> {
        InSession {
            modifications: modifications.to_vec(),
            machine: &self.machine,
            executor: self,
        }
    }

    /// The commands that have run in the session of alice, in order.
    pub fn executed_in_session(&self) -> Vec<String> {
        self.executed_in_session.lock().unwrap().clone()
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

    /// From now on, the helper runs to its end.
    pub fn live_on(&mut self) {
        self.killed_after = None;
    }

    /// The interface is gone before the first step.
    pub fn stopped_from_the_start(mut self) -> Self {
        self.stopped_from_the_start = true;
        self
    }

    /// Another application is in progress.
    pub fn already_applying(mut self) -> Self {
        self.already_applying = true;
        self
    }

    /// Sleep and shutdown cannot be blocked.
    pub fn without_logind(mut self) -> Self {
        self.without_logind = true;
        self
    }

    /// Asks to stop, and waits until the helper has told that it knows.
    fn ask_to_stop(&self) {
        assert!(self.stop.request());
        let (told, change) = &self.stopping;
        let limit = Duration::from_secs(10);
        let wait = change.wait_timeout_while(told.lock().unwrap(), limit, |told| !*told);
        assert!(!wait.unwrap().1.timed_out(), "the helper ignores the stop");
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

    /// The root commands that have run, in order.
    pub fn executed(&self) -> Vec<String> {
        self.executed.lock().unwrap().clone()
    }

    /// The MOK code that each of them was given.
    pub fn mok_codes(&self) -> Vec<Option<String>> {
        let codes = self.mok_codes.lock().unwrap();
        let codes = codes
            .iter()
            .map(|code| Some(code.as_ref()?.reveal().to_owned()));
        codes.collect()
    }

    /// What waits for the MOK screen, as mokutil lists it, whenever it is asked.
    pub fn listing_mok_requests(mut self, enrolments: &str, deletions: &str) -> Self {
        let machine = self.machine.printing_command(MOK_ENROLMENTS, enrolments);
        self.machine = machine.printing_command(MOK_DELETIONS, deletions);
        self
    }
}

impl SessionExecutor for FakeComputer {
    fn execute_in_session(
        &self,
        script: &str,
        on_line: &mut dyn FnMut(&str),
    ) -> io::Result<Option<i32>> {
        assert!(!self.helper_runs.load(Ordering::SeqCst), "too early");
        let script = script.trim();
        self.executed_in_session.lock().unwrap().push(script.into());
        let Some(execution) = self.session_executions.get(script) else {
            panic!("unexpected commands in the session {script}");
        };
        execution.run(&self.machine, on_line)
    }
}

impl Executor for FakeComputer {
    fn execute(
        &self,
        commands: &Commands,
        on_line: &mut dyn FnMut(&str),
    ) -> io::Result<Option<i32>> {
        assert_eq!(commands.user.name, "alice");
        let script = commands.script.trim();
        self.executed.lock().unwrap().push(script.into());
        let code = commands.mok_code.cloned();
        self.mok_codes.lock().unwrap().push(code.clone());
        let Some(execution) = self.executions.get(script) else {
            panic!("unexpected root commands {script}");
        };
        assert_ne!(self.awake.load(Ordering::SeqCst), self.without_logind);
        if execution.stopped_meanwhile {
            self.ask_to_stop();
        }
        if execution.prints_mok_code {
            on_line(&format!("password: {}!", code.unwrap().reveal()));
        }
        execution.run(&self.machine, on_line)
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

    fn be_alone(&self) -> io::Result<Option<Hold>> {
        Ok((!self.already_applying).then(|| Box::new(()) as Hold))
    }

    fn keep_awake(&self) -> io::Result<Hold> {
        if self.stopped_from_the_start {
            self.ask_to_stop();
        }
        if self.without_logind {
            return Err(io::Error::other("no logind"));
        }
        self.awake.store(true, Ordering::SeqCst);
        Ok(Box::new(Awake(Arc::clone(&self.awake))))
    }

    fn create_log(&self) -> io::Result<Box<dyn Write + Send>> {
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
    computer: &'a FakeComputer,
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
            if line == br#"{"event":"stop-requested"}"# {
                *self.computer.stopping.0.lock().unwrap() = true;
                self.computer.stopping.1.notify_all();
            }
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
            computer: self,
            pending: Vec::new(),
            left: self.killed_after,
            on_line,
        };
        // Nothing is ever written there.
        let (input, interface) = io::pipe()?;
        self.stop.keep_open(interface);
        self.helper_runs.store(true, Ordering::SeqCst);
        helper::run(ids, &AsRoot(self), self, input, &mut lines);
        self.helper_runs.store(false, Ordering::SeqCst);
        assert!(lines.pending.is_empty());
        self.stop.forget();
        assert!(!self.awake.load(Ordering::SeqCst), "sleep stays blocked");
        Ok(self.killed_after.is_none().then_some(0))
    }
}
