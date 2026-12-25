//! The side of the interface: starts the helper and reads its events. It shows
//! nothing and asks nothing, so that every interface can use it, from a thread
//! of its own if it must stay responsive.

use std::io::{self, BufRead, BufReader};
use std::process::{Command, Stdio};

use crate::{Event, RefusalReason, Report};

/// Where the package installs the helper. The polkit action names it too.
const HELPER: &str = "/usr/libexec/pixodrome/pixodrome-helper";

/// Starts the root helper.
pub trait Helper {
    /// Runs it with these identifiers until it ends, and gives each line of its
    /// output as it comes. Returns its exit code, absent if a signal ended it.
    fn run(&self, ids: &[String], on_line: &mut dyn FnMut(&str)) -> io::Result<Option<i32>>;
}

/// The installed helper, through `pkexec`, which asks for the password.
pub struct Pkexec;

impl Helper for Pkexec {
    fn run(&self, ids: &[String], on_line: &mut dyn FnMut(&str)) -> io::Result<Option<i32>> {
        let mut child = Command::new("/usr/bin/pkexec")
            .arg(HELPER)
            .args(ids)
            // Stays open until the end: closing it will ask the helper to stop.
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        if let Some(output) = child.stdout.take() {
            for line in BufReader::new(output).split(b'\n') {
                on_line(&String::from_utf8_lossy(&line?));
            }
        }
        Ok(child.wait()?.code())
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

/// How an application ended, for the interface.
#[derive(Debug)]
pub enum Ending {
    Finished(Report),
    /// The helper refused the whole list: no command was run.
    Refused(Vec<RefusalReason>),
    /// The user closed the password dialog: no command was run.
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
/// gives each event as it comes.
pub fn apply(helper: &dyn Helper, ids: &[&str], on_event: &mut dyn FnMut(&Event)) -> Ending {
    let ids: Vec<_> = ids.iter().map(|id| id.to_string()).collect();
    let (mut silent, mut ending) = (true, None);
    let result = helper.run(&ids, &mut |line| {
        silent = false;
        // What cannot be read is lost, but only a report says that all is well.
        let Ok(event) = serde_json::from_str(line) else {
            return;
        };
        on_event(&event);
        match event {
            Event::Report(report) => ending = Some(Ending::Finished(report)),
            Event::Refused { reasons, .. } => ending = Some(Ending::Refused(reasons)),
            _ => {}
        }
    });
    match (ending, result) {
        (Some(ending), _) => ending,
        // The codes of pkexec itself: the helper never uses them.
        (None, Ok(Some(126))) if silent => Ending::Dismissed,
        (None, Ok(Some(127))) if silent => Ending::NotAuthorised,
        (None, Err(error)) if silent => Ending::NotLaunched(error),
        (None, _) => Ending::Interrupted,
    }
}
