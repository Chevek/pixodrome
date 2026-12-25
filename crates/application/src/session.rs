//! The side of the interface: starts the helper and reads its events. It shows
//! nothing and asks nothing, so that every interface can use it, from a thread
//! of its own if it must stay responsive.

use std::io::{self, BufRead, BufReader};
use std::process::{Command, Stdio};

use crate::{Event, RefusalReason, Report, Stop};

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
        (None, Ok(Some(126) | None)) if silent => Ending::Dismissed,
        (None, Ok(Some(127))) if silent => Ending::NotAuthorised,
        (None, Err(error)) if silent => Ending::NotLaunched(error),
        (None, _) => Ending::Interrupted,
    }
}
