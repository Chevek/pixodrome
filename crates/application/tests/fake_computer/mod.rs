//! The fake machine, which also executes: it notes the commands in order and
//! simulates their successes, their failures and what they change. It never
//! touches the real system.

#[path = "../../../engine/tests/fake_machine/mod.rs"]
pub mod fake_machine;

use std::collections::{HashMap, HashSet};
use std::io;
use std::sync::Mutex;
use std::time::Duration;

use fake_machine::FakeMachine;
use pixodrome_application::background::{BUILD_FAILED, BUILDING, BUILDING_ENDS};
use pixodrome_application::session::{Helper, Restart, Restarter};
use pixodrome_application::{CHECK_UPDATES, Commands, Executor, User, helper};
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
    restarts: Mutex<Vec<Restart>>,
    refuses_to_restart: bool,
}

/// What root commands do when they run.
#[derive(Default)]
pub struct Execution {
    result: Option<Result<Option<i32>, io::ErrorKind>>,
    lines: Vec<String>,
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

    /// From then on, this check ends with this exit code.
    pub fn changing(mut self, check: &str, code: i32) -> Self {
        self.changes.push((check.trim().into(), code));
        self
    }
}

#[allow(dead_code)]
impl FakeComputer {
    /// This machine, where alice asks for the application. No system update waits,
    /// and no driver is being built.
    pub fn new(machine: FakeMachine) -> Self {
        Self {
            machine: machine
                .env("PKEXEC_UID", Some("1000"))
                .printing_command(
                    "getent passwd 1000",
                    "alice:x:1000:1001:Alice:/home/alice:/bin/bash\n",
                )
                .command(CHECK_UPDATES, 0, "")
                .command(BUILDING, 1, "")
                .command(BUILD_FAILED, 1, ""),
            executions: HashMap::new(),
            executed: Mutex::default(),
            checked_as_root: HashSet::new(),
            authorisation: Authorisation::Given,
            killed_after: None,
            restarts: Mutex::default(),
            refuses_to_restart: false,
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
        helper::run(ids, &self.machine, self, &mut lines);
        Ok(self.killed_after.is_none().then_some(0))
    }
}
