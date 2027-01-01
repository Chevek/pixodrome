//! The fake machine, which also executes: it notes the commands in order and
//! simulates their successes, their failures and what they change. It never
//! touches the real system.

mod conditions;
#[path = "../../../engine/tests/fake_machine/mod.rs"]
pub mod fake_machine;
mod flatpaks;
mod module;
mod offline;
pub mod restarts;

#[allow(unused_imports)]
pub use offline::{Other, Start};

use std::collections::{BTreeSet, HashMap, HashSet};
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, SystemTime};

use fake_machine::FakeMachine;
use pixodrome_application::background::{BUILD_FAILED, BUILDING, BUILDING_ENDS};
use pixodrome_application::flow::{DEFAULT_HAS_MODULE, FAILED_BUILDS, WITHOUT_MODULE};
use pixodrome_application::mok::{MOK_DELETIONS, MOK_ENROLMENTS};
use pixodrome_application::session::Helper;
use pixodrome_application::transaction::{
    Change, InstallOnly, Kernels, PlannedPackage, Record, Removals,
};
use pixodrome_application::update::flatpaks::{HAS_SYSTEM, HAS_USER};
use pixodrome_application::update::last::{ARMED_UPDATE, STATE};
use pixodrome_application::update::module::NEEDED;
use pixodrome_application::update::scheduled::SCHEDULED;
use pixodrome_application::{
    CHANGED_SINCE_START, CHECK_UPDATES, Commands, Executor, FIRMWARE_UPDATES, GivenFiles, HISTORY,
    Hold, InSession, LogFile, Output, PROOF, Secret, SessionExecutor, StepFile, Stop, User, helper,
};
use pixodrome_engine::{
    CommandOutput, EXPECTED_RESTART, FORMER_LOCAL_KEY, LOCAL_KEY, Machine, Modification,
    NO_LOCAL_KEY, Step,
};
use restarts::Restarts;
use serde_json::{Value, json};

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
    /// The downloaded file that each of them was given.
    given_files: Mutex<Vec<Option<String>>>,
    /// What was prepared from this file, as each of them found it: the names in its folder.
    prepared_files: Mutex<Vec<Vec<String>>>,
    opened_pages: Mutex<Vec<String>>,
    without_browser: bool,
    helper_runs: AtomicBool,
    checked_as_root: HashSet<String>,
    checked_as_user: HashSet<String>,
    authorisation: Authorisation,
    control: Mutex<Control>,
    /// The history of DNF, the last transaction first.
    history: Mutex<Vec<Value>>,
    /// The helper is killed after this many lines.
    killed_after: Option<usize>,
    /// What a newer helper writes instead, in its lines.
    newer: Vec<(String, String)>,
    /// What the interface of the test uses to stop.
    pub stop: Stop,
    stopped_from_the_start: bool,
    /// Whether the helper has told that it stops.
    stopping: (Mutex<bool>, Condvar),
    already_applying: bool,
    stays_in_the_session: bool,
    /// Whether the helper has tried to leave the session of the user.
    tried_to_leave: AtomicBool,
    without_logind: bool,
    awake: Arc<AtomicBool>,
    restarts: Restarts,
    forgets_restarts: bool,
    root_log: RootLog,
    offline: Mutex<offline::Offline>,
    module_build: module::ModuleBuild,
    published_key: Option<PublishedKey>,
    /// What this check answers once the user is asked something.
    before_answer: Option<(String, i32)>,
    /// What this command prints then.
    printed_before_answer: Option<(String, String)>,
    /// The logs of root and the state directory of alice.
    files: TestDirectory,
}

/// What root finds of the local key and leaves for everyone.
struct PublishedKey {
    /// `None`: `akmods` has no key.
    certificate: Option<Vec<u8>>,
    former: Option<Vec<u8>>,
    /// What this check answers from then on.
    check: (String, i32),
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

/// Changes at every start of the computer.
const BOOT_ID: &str = "/proc/sys/kernel/random/boot_id";

/// The text of each log of this directory, the oldest first.
fn logs(directory: &Path) -> Vec<String> {
    let Ok(entries) = fs::read_dir(directory) else {
        return Vec::new();
    };
    let mut paths: Vec<_> = entries.map(|entry| entry.unwrap().path()).collect();
    // The saved choices are there too.
    paths.retain(|path| path.extension().is_some_and(|end| end == "log"));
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

impl Planned {
    /// What the history of DNF says of it once it is done.
    fn changes(&self) -> BTreeSet<Change> {
        let changes = self.packages.iter().map(|package| Change {
            action: package.action,
            nevra: package.full_nevra.clone(),
        });
        changes.collect()
    }
}

/// What root commands do when they run.
#[derive(Default)]
pub struct Execution {
    result: Option<Result<Option<i32>, io::ErrorKind>>,
    lines: Vec<String>,
    transactions: Vec<Planned>,
    ignores_errors: bool,
    breaks_control: Option<Control>,
    prints_mok_code: bool,
    changes: Vec<(String, i32)>,
    answers: Vec<(String, String)>,
    stopped_meanwhile: bool,
    /// The number of failures still to come, and what they print.
    first_failures: Option<(AtomicU32, String)>,
    /// What a preparation writes in its folder: names and contents.
    prepares: Vec<(String, Vec<u8>)>,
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

    /// The first times, it prints this line and fails without changing anything.
    pub fn failing_first(mut self, times: u32, line: &str) -> Self {
        self.first_failures = Some((times.into(), line.into()));
        self
    }

    /// Only for what prepares a downloaded file: it leaves this file in its folder.
    pub fn preparing(mut self, name: &str, content: &[u8]) -> Self {
        self.prepares.push((name.into(), content.into()));
        self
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

    /// By mistake, it writes the MOK code that it was given.
    pub fn printing_its_mok_code(mut self) -> Self {
        self.prints_mok_code = true;
        self
    }

    fn run(&self, machine: &FakeMachine, on_line: &mut dyn FnMut(&str)) -> io::Result<Option<i32>> {
        if let Some((left, line)) = &self.first_failures
            && left.load(Ordering::SeqCst) > 0
        {
            left.fetch_sub(1, Ordering::SeqCst);
            on_line(line);
            return Ok(Some(1));
        }
        self.lines.iter().for_each(|line| on_line(line));
        for (check, code) in &self.changes {
            machine.change_command(check, *code, "");
        }
        for (check, answer) in &self.answers {
            machine.change_output(check, answer);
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

    /// From then on, this check succeeds and prints this.
    pub fn making_say(mut self, check: &str, answer: &str) -> Self {
        self.answers.push((check.into(), answer.into()));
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
    /// This machine, where alice asks for the application. No system update waits, no Flatpak is installed, no
    /// tool answers for the firmware, and no driver is being built.
    pub fn new(machine: FakeMachine) -> Self {
        let files = TestDirectory::new();
        let state = files.path().join("state");
        Self {
            machine: conditions::usual(machine)
                .env("PKEXEC_UID", Some("1000"))
                .env("XDG_STATE_HOME", state.to_str())
                .printing_command(
                    "getent passwd 1000",
                    "alice:x:1000:1001:Alice:/home/alice:/bin/bash\n",
                )
                .file("/proc/self/loginuid", "1000")
                .file(BOOT_ID, "the-first-start\n")
                .printing_command(HISTORY, "[]")
                .command(CHECK_UPDATES, 0, "")
                .printing_command(SCHEDULED, "")
                .command(CHANGED_SINCE_START, 1, "")
                .unreadable(ARMED_UPDATE, io::ErrorKind::NotFound)
                .unreadable(STATE, io::ErrorKind::NotFound)
                .command(FIRMWARE_UPDATES, 127, "")
                .command(HAS_SYSTEM, 1, "")
                .command(HAS_USER, 1, "")
                .command(NEEDED, 1, "")
                .command(BUILDING, 1, "")
                .command(BUILD_FAILED, 1, "")
                .command(DEFAULT_HAS_MODULE, 1, "")
                .printing_command(FAILED_BUILDS, "")
                .printing_command(WITHOUT_MODULE, ""),
            executions: HashMap::new(),
            executed: Mutex::default(),
            mok_codes: Mutex::default(),
            session_executions: HashMap::new(),
            executed_in_session: Mutex::default(),
            given_files: Mutex::default(),
            prepared_files: Mutex::default(),
            opened_pages: Mutex::default(),
            without_browser: false,
            helper_runs: AtomicBool::new(false),
            checked_as_root: HashSet::new(),
            checked_as_user: HashSet::new(),
            authorisation: Authorisation::Given,
            control: Mutex::new(Control::Blocks),
            history: Mutex::default(),
            killed_after: None,
            newer: Vec::new(),
            stop: Stop::default(),
            stopped_from_the_start: false,
            stopping: Default::default(),
            already_applying: false,
            stays_in_the_session: false,
            tried_to_leave: AtomicBool::default(),
            without_logind: false,
            awake: Arc::default(),
            restarts: Restarts::default(),
            forgets_restarts: false,
            root_log: RootLog::Possible,
            offline: Mutex::default(),
            module_build: module::ModuleBuild::default(),
            published_key: None,
            before_answer: None,
            printed_before_answer: None,
            files,
        }
    }

    /// What these root commands of the catalogue do.
    pub fn when_run(mut self, script: &str, execution: Execution) -> Self {
        self.executions.insert(script.trim().into(), execution);
        self
    }

    /// What the root commands of this modification do, if it has some.
    pub fn when_applied(self, modification: &Modification, execution: Execution) -> Self {
        match &modification.commands {
            Some(script) => self.when_run(script, execution),
            None => self,
        }
    }

    /// What these commands do in the session of alice.
    pub fn when_run_in_session(mut self, script: &str, execution: Execution) -> Self {
        self.session_executions
            .insert(script.trim().into(), execution);
        self
    }

    /// The side of alice, for these steps.
    pub fn in_session<'a>(&'a self, steps: &[Step<'a>]) -> InSession<'a> {
        InSession {
            steps: steps.to_vec(),
            modifications: &[],
            machine: &self.machine,
            executor: self,
            files: GivenFiles::default(),
            left_out: Vec::new(),
        }
    }

    /// The commands that have run in the session of alice, in order.
    pub fn executed_in_session(&self) -> Vec<String> {
        self.executed_in_session.lock().unwrap().clone()
    }

    /// The path of the downloaded file that each step of the session was given, in order.
    pub fn given_files(&self) -> Vec<Option<String>> {
        self.given_files.lock().unwrap().clone()
    }

    /// What each step of the session found of the preparation of its file, in order.
    pub fn prepared_files(&self) -> Vec<Vec<String>> {
        self.prepared_files.lock().unwrap().clone()
    }

    /// Alice has a real home directory, that goes with this value.
    pub fn with_home(mut self) -> Self {
        let home = self.home();
        fs::create_dir_all(&home).unwrap();
        self.machine = std::mem::take(&mut self.machine).env("HOME", home.to_str());
        self
    }

    /// The one of [`Self::with_home`].
    pub fn home(&self) -> PathBuf {
        self.files.path().join("home")
    }

    /// The pages that were to open in the browser of alice, in order. None does.
    pub fn opened_pages(&self) -> Vec<String> {
        self.opened_pages.lock().unwrap().clone()
    }

    /// Nothing can open a page.
    pub fn without_browser(mut self) -> Self {
        self.without_browser = true;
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

    /// Root can read this certificate of akmods, and knows this former one. Once everyone
    /// can, this check ends with this code.
    pub fn with_local_key(
        mut self,
        certificate: &[u8],
        former: Option<&[u8]>,
        check: &str,
        code: i32,
    ) -> Self {
        self.published_key = Some(PublishedKey {
            certificate: Some(certificate.into()),
            former: former.map(Into::into),
            check: (check.into(), code),
        });
        self
    }

    /// `akmods` has no key here: root says it once it has looked, and `check` answers for its copy.
    pub fn without_local_key(mut self, check: &str) -> Self {
        self.published_key = Some(PublishedKey {
            certificate: None,
            former: None,
            check: (check.into(), 126),
        });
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

    /// These installed kernels do not have the module of the NVIDIA driver, the newest first.
    pub fn without_module_for(self, kernels: &[&str]) -> Self {
        self.machine
            .change_output(WITHOUT_MODULE, &kernels.join("\n"));
        self
    }

    /// systemd remembers that the build of a driver failed for these kernels.
    pub fn having_failed_to_build_for(self, kernels: &[&str]) -> Self {
        self.machine.change_command(BUILD_FAILED, 0, "");
        self.machine
            .change_output(FAILED_BUILDS, &kernels.join("\n"));
        self
    }

    /// The same, but akmods called it a success: only its logs tell it.
    pub fn having_silently_failed_to_build_for(self, kernels: &[&str]) -> Self {
        let computer = self.having_failed_to_build_for(kernels);
        computer.machine.change_command(BUILD_FAILED, 1, "");
        computer.without_module_for(kernels)
    }

    /// `/run` is full: what an application leaves there is lost.
    pub fn forgetting_restarts(mut self) -> Self {
        self.forgets_restarts = true;
        self
    }

    /// The computer starts again, whatever restarted it: `/run` is empty then.
    pub fn start_again(&self) {
        self.install_what_is_armed();
        self.machine.change_file(BOOT_ID, Ok(b"another-start\n"));
        let error = io::ErrorKind::NotFound;
        self.machine.change_file(EXPECTED_RESTART, Err(error));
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

    /// The helper is newer than the interface: it writes `newer` instead of `known` in its
    /// lines, of which it may make several.
    pub fn writing_instead(mut self, known: &str, newer: &str) -> Self {
        self.newer.push((known.to_owned(), newer.to_owned()));
        self
    }

    /// This check answers this once the user is asked something.
    pub fn changing_before_an_answer(mut self, check: &str, code: i32) -> Self {
        self.before_answer = Some((check.into(), code));
        self
    }

    /// This command succeeds and prints this once the user is asked something.
    pub fn printing_before_an_answer(mut self, script: &str, text: &str) -> Self {
        self.printed_before_answer = Some((script.into(), text.into()));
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

    /// The helper cannot have a unit of its own.
    pub fn staying_in_the_session(mut self) -> Self {
        self.stays_in_the_session = true;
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

    /// Where the choices of alice are kept for after a restart.
    pub fn saved_choices(&self) -> PathBuf {
        self.files.path().join("state/pixodrome/resume.json")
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
        removes: Removals,
        on_output: &mut dyn FnMut(Output),
    ) -> Option<BTreeSet<Change>> {
        let installed = ["6.8-1", "6.9-1", "7.0-1"].map(|version| InstallOnly {
            name: "kernel-core".into(),
            arch: "x86_64".into(),
            full_nevra: format!("kernel-core-0:{version}.x86_64"),
        });
        let kernels = Kernels {
            running: "7.0-1.x86_64",
            default: None,
            installed: &installed,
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
        if execution.stopped_meanwhile {
            assert!(self.stop.request(), "nothing to stop");
        }
        execution.run(&self.machine, on_line)
    }

    fn execute_step(
        &self,
        script: &str,
        file: Option<StepFile>,
        on_line: &mut dyn FnMut(&str),
    ) -> io::Result<Option<i32>> {
        let prepared = file.and_then(|file| file.prepared);
        let prepared = prepared.map(|folder| {
            let entries = fs::read_dir(folder).unwrap();
            let names = entries.map(|entry| entry.unwrap().file_name().into_string().unwrap());
            let mut names: Vec<_> = names.collect();
            names.sort();
            names
        });
        let prepared = prepared.unwrap_or_default();
        self.prepared_files.lock().unwrap().push(prepared);
        let file = file.map(|file| file.path.to_owned());
        self.given_files.lock().unwrap().push(file);
        self.execute_in_session(script, on_line)
    }

    fn prepare(
        &self,
        script: &str,
        file: StepFile,
        on_line: &mut dyn FnMut(&str),
    ) -> io::Result<Option<i32>> {
        let folder = file.prepared.unwrap();
        for (name, content) in &self.session_executions[script.trim()].prepares {
            fs::write(folder.join(name), content).unwrap();
        }
        self.execute_in_session(script, on_line)
    }

    fn open_page(&self, address: &str) -> io::Result<()> {
        self.opened_pages.lock().unwrap().push(address.into());
        if self.without_browser {
            return Err(io::ErrorKind::NotFound.into());
        }
        Ok(())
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
        let code = commands.mok_code.cloned();
        self.mok_codes.lock().unwrap().push(code.clone());
        if let Some(result) = self.execute_offline(commands, on_output) {
            assert_ne!(self.awake.load(Ordering::SeqCst), self.without_logind);
            return result;
        }
        if let Some(result) = self.execute_module_build(commands, on_output) {
            return result;
        }
        let Some(execution) = self.executions.get(script) else {
            panic!("unexpected root commands {script}");
        };
        assert_ne!(self.awake.load(Ordering::SeqCst), self.without_logind);
        if execution.stopped_meanwhile {
            self.ask_to_stop();
        }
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
        if execution.prints_mok_code {
            let line = format!("password: {}!", code.unwrap().reveal());
            on_output(Output::Line(&line));
        }
        execution.run(&self.machine, &mut |line| on_output(Output::Line(line)))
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

    fn leave_session(&self) -> io::Result<()> {
        self.tried_to_leave.store(true, Ordering::SeqCst);
        if self.stays_in_the_session {
            return Err(io::Error::other("no systemd"));
        }
        Ok(())
    }

    fn be_alone(&self) -> io::Result<Option<Hold>> {
        assert!(
            self.tried_to_leave.load(Ordering::SeqCst),
            "the end of the session could end what follows"
        );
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

    fn remember_restart(&self, expected: &str) -> io::Result<()> {
        if self.forgets_restarts {
            return Err(io::ErrorKind::StorageFull.into());
        }
        let expected = Ok(expected.as_bytes());
        self.machine.change_file(EXPECTED_RESTART, expected);
        Ok(())
    }

    fn remember_update(&self, armed: &str) -> io::Result<()> {
        self.machine.change_file(ARMED_UPDATE, Ok(armed.as_bytes()));
        Ok(())
    }

    fn publish_local_key(&self) {
        assert!(
            !self.already_applying,
            "another action could be changing it"
        );
        let Some(key) = &self.published_key else {
            return;
        };
        let former = key.former.as_deref().ok_or(io::ErrorKind::NotFound);
        let certificate = key.certificate.as_deref().ok_or(io::ErrorKind::NotFound);
        let none = match certificate {
            Ok(_) => Err(io::ErrorKind::NotFound),
            Err(_) => Ok(&[][..]),
        };
        self.machine.change_file(LOCAL_KEY, certificate);
        self.machine.change_file(NO_LOCAL_KEY, none);
        self.machine.change_file(FORMER_LOCAL_KEY, former);
        self.machine.change_command(&key.check.0, key.check.1, "");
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

    fn stop_module_build(&self) {
        self.interrupt_module_build();
    }

    fn pause(&self, _duration: Duration) {}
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

    fn now(&self) -> SystemTime {
        self.0.machine.now()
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
                // A dead helper would not wait for an answer.
                if line == br#"{"event":"update-ready"}"# {
                    self.computer.stop.request();
                }
                continue;
            }
            self.left = self.left.map(|left| left - 1);
            if line == br#"{"event":"update-ready"}"# {
                self.computer.let_time_pass();
            }
            let mut text = String::from_utf8(line).unwrap();
            for (known, newer) in &self.computer.newer {
                text = text.replace(known, newer);
            }
            text.split('\n').for_each(&mut *self.on_line);
        }
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Helper for FakeComputer {
    fn stop(&self) -> Stop {
        self.stop.clone()
    }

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
