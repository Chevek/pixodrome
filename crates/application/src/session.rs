//! The side of the interface: starts the helper and reads its events. It shows
//! nothing and asks nothing, so that every interface can use it, from a thread
//! of its own if it must stay responsive.

use std::io::{self, BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use pixodrome_engine::Machine;

use crate::in_session::{InSession, Told};
use crate::{Event, Log, LogFile, RefusalReason, Report, Stop};

/// Where the package installs the helper. The polkit action names it too.
const HELPER: &str = "/usr/libexec/pixodrome/pixodrome-helper";

/// Starts the root helper.
pub trait Helper {
    /// Runs it with these identifiers until it ends, and gives each line of its
    /// output as it comes. Returns its exit code, absent if a signal ended it.
    fn run(&self, ids: &[String], on_line: &mut dyn FnMut(&str)) -> io::Result<Option<i32>>;
}

/// The installed helper, through `pkexec`, which asks for the password.
#[derive(Default)]
pub struct Pkexec {
    /// Stops the application. Keep a clone of it.
    pub stop: Stop,
}

impl Helper for Pkexec {
    fn run(&self, ids: &[String], on_line: &mut dyn FnMut(&str)) -> io::Result<Option<i32>> {
        let mut child = Command::new("/usr/bin/pkexec")
            .arg(HELPER)
            .args(ids)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        if let Some(input) = child.stdin.take() {
            self.stop.keep_open(input);
        }
        let read = child.stdout.take().map_or(Ok(()), |output| {
            BufReader::new(output).split(b'\n').try_for_each(|line| {
                on_line(&String::from_utf8_lossy(&line?));
                Ok(())
            })
        });
        // Also asks a helper that can no longer be read to stop.
        self.stop.forget();
        let status = child.wait()?;
        read.map(|()| status.code())
    }
}

/// How to restart the computer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Restart {
    Normal,
    /// The settings of the firmware open first.
    FirmwareSettings,
}

/// Restarts the computer. Only after the user has said yes.
pub trait Restarter {
    /// Returns once the restart is accepted.
    fn restart(&self, restart: Restart) -> io::Result<()>;
}

/// The real computer, with the rights of the session: no root is needed. An
/// application that asks not to be interrupted can prevent it.
pub struct Systemd;

impl Restarter for Systemd {
    fn restart(&self, restart: Restart) -> io::Result<()> {
        let mut command = Command::new("/usr/bin/systemctl");
        command.arg("reboot");
        if restart == Restart::FirmwareSettings {
            command.arg("--firmware-setup");
        }
        let status = command.status()?;
        if status.success() {
            Ok(())
        } else {
            Err(io::Error::other(format!("systemctl reboot: {status}")))
        }
    }
}

/// Where Pixodrome keeps what belongs to the user.
pub(crate) fn state_directory(machine: &dyn Machine) -> io::Result<PathBuf> {
    let state = machine.env_var("XDG_STATE_HOME").map(PathBuf::from);
    // The XDG specification says to ignore a relative path.
    let state = state.filter(|path| path.is_absolute()).or_else(|| {
        let home = PathBuf::from(machine.env_var("HOME")?);
        home.is_absolute().then(|| home.join(".local/state"))
    });
    let state = state.ok_or_else(|| io::Error::other("no home directory"))?;
    Ok(state.join("pixodrome"))
}

/// What the interface received, kept in the state directory of the user: the log
/// itself is for root only. The secret events never enter it.
pub struct LogCopy(Log<LogFile>);

impl LogCopy {
    /// To create before [`apply`], and to tell the user if it is impossible. That
    /// prevents nothing: the log of root exists.
    pub fn create(machine: &dyn Machine) -> io::Result<Self> {
        let file = LogFile::create(&state_directory(machine)?)?;
        Ok(Self(Log::new(file)?))
    }

    /// For the report.
    pub fn path(&self) -> &Path {
        self.0.get_ref().path()
    }
}

/// How an application ended, for the interface.
#[derive(Debug)]
pub enum Ending {
    Finished(Report),
    /// The helper refused the whole list: no command was run.
    Refused(Vec<RefusalReason>),
    /// The user closed the password dialog, or pressed Ctrl+C at the question of
    /// `pkexec` in a terminal: no command was run.
    Dismissed,
    /// `pkexec` did not start the helper, and says why on the error output: the
    /// password was wrong, or it met an error. No command was run.
    NotAuthorised,
    /// `pkexec` could not be started: no command was run.
    NotLaunched(io::Error),
    /// The helper ended without a report. What it was doing may be incomplete.
    Interrupted,
}

/// Applies these identifiers, from [`pixodrome_engine::Plan::ids_to_run`], and
/// gives each event as it comes. Then finishes in the session of the user what the
/// helper could not do there: only after a report, which a stopped application
/// has too. The copy only stays if the application started.
pub fn apply(
    helper: &dyn Helper,
    ids: &[&str],
    copy: Option<LogCopy>,
    in_session: &InSession,
    on_event: &mut dyn FnMut(&Event),
) -> Ending {
    let mut receiver = Receiver { copy, on_event };
    let ids: Vec<_> = ids.iter().map(|id| id.to_string()).collect();
    let (mut silent, mut ending) = (true, None);
    let result = helper.run(&ids, &mut |line| {
        silent = false;
        // What cannot be read is lost, but only a report says that all is well.
        let Ok(event) = serde_json::from_str(line) else {
            return;
        };
        if let Event::Report(report) = event {
            // Given at the very end: it can still change.
            ending = Some(Ending::Finished(report));
            return;
        }
        receiver.receive(&event);
        if let Event::Refused { reasons, .. } = event {
            ending = Some(Ending::Refused(reasons));
        }
    });
    let mut ending = match (ending, result) {
        (Some(ending), _) => ending,
        // The codes of pkexec itself: the helper never uses them.
        (None, Ok(Some(126) | None)) if silent => Ending::Dismissed,
        (None, Ok(Some(127))) if silent => Ending::NotAuthorised,
        (None, Err(error)) if silent => Ending::NotLaunched(error),
        (None, _) => Ending::Interrupted,
    };
    if let Ending::Finished(report) = &mut ending {
        in_session.finish(report, &mut |told| match told {
            Told::Event(event) => receiver.receive(event),
            Told::Commands(script) => receiver.keep_commands(script),
        });
        receiver.receive(&Event::Report(report.clone()));
    }
    if let Some(LogCopy(log)) = receiver.copy {
        match ending {
            Ending::Finished(_) | Ending::Interrupted => log.get_ref().remove_older(),
            _ => log.into_inner().discard(),
        }
    }
    ending
}

/// Where every event goes on this side: to the copy of the log, then to the
/// interface.
struct Receiver<'a> {
    copy: Option<LogCopy>,
    on_event: &'a mut dyn FnMut(&Event),
}

impl Receiver<'_> {
    fn receive(&mut self, event: &Event) {
        let copy = self.copy.as_mut();
        let failed = copy.is_some_and(|copy| copy.0.write(event));
        self.tell_if(failed);
        (self.on_event)(event);
    }

    /// The log of root has the other commands, but not those of the session.
    fn keep_commands(&mut self, script: &str) {
        let copy = self.copy.as_mut();
        let failed = copy.is_some_and(|copy| copy.0.write_commands(script));
        self.tell_if(failed);
    }

    fn tell_if(&mut self, failed: bool) {
        if failed {
            (self.on_event)(&Event::LogIncomplete);
        }
    }
}
