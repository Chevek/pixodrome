//! The fake machine, which also executes: it notes the commands in order and
//! simulates their successes, their failures and what they change. It never
//! touches the real system.

#[path = "../../../engine/tests/fake_machine/mod.rs"]
pub mod fake_machine;

use std::collections::{HashMap, HashSet};
use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use fake_machine::FakeMachine;
use pixodrome_application::session::Helper;
use pixodrome_application::{Commands, Executor, Hold, Stop, User, helper};
use pixodrome_engine::{CommandOutput, Machine};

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
}

/// Sleep and shutdown are blocked until it is dropped.
struct Awake(Arc<AtomicBool>);

impl Drop for Awake {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

/// What root commands do when they run.
#[derive(Default)]
pub struct Execution {
    result: Option<Result<Option<i32>, io::ErrorKind>>,
    lines: Vec<String>,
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
    /// This machine, where alice asks for the application.
    pub fn new(machine: FakeMachine) -> Self {
        Self {
            machine: machine.env("PKEXEC_UID", Some("1000")).printing_command(
                "getent passwd 1000",
                "alice:x:1000:1001:Alice:/home/alice:/bin/bash\n",
            ),
            executions: HashMap::new(),
            executed: Mutex::default(),
            checked_as_root: HashSet::new(),
            authorisation: Authorisation::Given,
            killed_after: None,
            stop: Stop::default(),
            stopped_from_the_start: false,
            stopping: Default::default(),
            already_applying: false,
            without_logind: false,
            awake: Arc::default(),
        }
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

    /// The root commands that have run, in order.
    pub fn executed(&self) -> Vec<String> {
        self.executed.lock().unwrap().clone()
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
        let Some(execution) = self.executions.get(script) else {
            panic!("unexpected root commands {script}");
        };
        assert_ne!(self.awake.load(Ordering::SeqCst), self.without_logind);
        if execution.stopped_meanwhile {
            self.ask_to_stop();
        }
        execution.lines.iter().for_each(|line| on_line(line));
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
        helper::run(ids, &self.machine, self, input, &mut lines);
        assert!(lines.pending.is_empty());
        self.stop.forget();
        assert!(!self.awake.load(Ordering::SeqCst), "sleep stays blocked");
        Ok(self.killed_after.is_none().then_some(0))
    }
}
