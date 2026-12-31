//! The side of the interface: starts the helper and reads its events. It shows
//! nothing and asks nothing, so that every interface can use it, from a thread
//! of its own if it must stay responsive.

use std::io::{self, BufRead, BufReader};
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use pixodrome_engine::{Machine, Step};
use rustix::process::Signal;

pub use crate::desktop_restart::{
    Asked, Interrupted, NotRestarted, Restart, Restarter, SessionRestarter,
};
use crate::in_session::{AfterRoot, InSession, Told};
use crate::{Event, Log, LogFile, RefusalReason, Report, Stop};

/// Where the package installs the helper. The polkit action names it too.
const HELPER: &str = "/usr/libexec/pixodrome/pixodrome-helper";

/// Starts the root helper.
pub trait Helper {
    /// What stops it, and tells it that the user agrees. Without one, it can only run to
    /// its end, and a preliminary update is cancelled.
    fn stop(&self) -> Stop {
        Stop::default()
    }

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
    fn stop(&self) -> Stop {
        self.stop.clone()
    }

    fn run(&self, ids: &[String], on_line: &mut dyn FnMut(&str)) -> io::Result<Option<i32>> {
        self.follow(
            Command::new("/usr/bin/pkexec").arg(HELPER).args(ids),
            on_line,
        )
    }
}

impl Pkexec {
    fn follow(
        &self,
        command: &mut Command,
        on_line: &mut dyn FnMut(&str),
    ) -> io::Result<Option<i32>> {
        let mut child = command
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
        self.stop.close();
        let status = child.wait()?;
        // Ctrl+C at the password ends pkexec, and comes to this process too, perhaps later:
        // with nothing left to stop, it would end it before it says that nothing was changed.
        if status.signal() != Some(Signal::INT.as_raw()) {
            self.stop.forget();
        }
        read.map(|()| status.code())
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
/// gives each event as it comes. The helper receives those where root has something to do, and
/// is not even started without any. The rest comes then in the session of the user: only after
/// the report of the helper, which a stopped application has too. The copy only stays if the
/// application started.
pub fn apply(
    helper: &dyn Helper,
    ids: &[&str],
    copy: Option<LogCopy>,
    in_session: &InSession,
    on_event: &mut dyn FnMut(&Event),
) -> Ending {
    run(helper, None, ids, copy, in_session, on_event)
}

/// The same with another action of the helper: `action` comes before the identifiers.
pub(crate) fn run(
    helper: &dyn Helper,
    action: Option<&str>,
    ids: &[&str],
    copy: Option<LogCopy>,
    in_session: &InSession,
    on_event: &mut dyn FnMut(&Event),
) -> Ending {
    let mut receiver = Receiver { copy, on_event };
    let alone: Vec<_> = ids
        .iter()
        .filter_map(|id| in_session.without_root(id))
        .collect();
    let for_root = ids
        .iter()
        .filter(|id| in_session.without_root(id).is_none());
    let for_root: Vec<_> = action.iter().chain(for_root).copied().collect();
    let root = if alone.len() == ids.len() && !ids.is_empty() {
        None
    } else {
        let (ending, stop_is_told) = ask_root(helper, &for_root, &alone, &mut receiver);
        match ending {
            Ending::Finished(report) => Some(AfterRoot {
                report,
                stop_is_told,
            }),
            other => {
                receiver.close(matches!(other, Ending::Interrupted));
                return other;
            }
        }
    };
    let mut report = in_session.run(&alone, root, &helper.stop(), &mut |told| match told {
        Told::Event(event) => receiver.receive(event),
        Told::Commands(script) => receiver.keep_commands(script),
    });
    // In the order of the plan, whoever ran them.
    report
        .steps
        .sort_by_key(|step| ids.iter().position(|id| *id == step.id));
    receiver.receive(&Event::Report(report.clone()));
    receiver.close(true);
    Ending::Finished(report)
}

/// Runs the helper with these arguments. `alone` are the steps that come after it: its events
/// count them too. Also says whether it told [`Event::StopRequested`].
fn ask_root(
    helper: &dyn Helper,
    arguments: &[&str],
    alone: &[Step],
    receiver: &mut Receiver,
) -> (Ending, bool) {
    let arguments: Vec<_> = arguments.iter().map(|id| id.to_string()).collect();
    let (mut silent, mut ending, mut stop_is_told) = (true, None, false);
    let result = helper.run(&arguments, &mut |line| {
        silent = false;
        // What cannot be read is lost, but only a report says that all is well.
        let Ok(mut event) = serde_json::from_str(line) else {
            return;
        };
        match &mut event {
            Event::Started { steps, .. } => {
                steps.extend(alone.iter().map(|step| step.id().to_owned()));
            }
            Event::StepStarted { total, .. } => *total += alone.len(),
            Event::StopRequested => stop_is_told = true,
            _ => {}
        }
        match event {
            // Given at the very end: it can still change.
            Event::Report(report) => ending = Some(Ending::Finished(report)),
            event => {
                receiver.receive(&event);
                if let Event::Refused { reasons, .. } = event {
                    ending = Some(Ending::Refused(reasons));
                }
            }
        }
    });
    let ending = ending.unwrap_or_else(|| without_report(result, silent));
    (ending, stop_is_told)
}

/// What the end of a helper that gave no answer says. `silent`: it wrote nothing at all.
pub(crate) fn without_report(result: io::Result<Option<i32>>, silent: bool) -> Ending {
    match result {
        // The codes of pkexec itself: the helper never uses them.
        Ok(Some(126) | None) if silent => Ending::Dismissed,
        Ok(Some(127)) if silent => Ending::NotAuthorised,
        Err(error) if silent => Ending::NotLaunched(error),
        _ => Ending::Interrupted,
    }
}

/// Where every event goes on this side: to the copy of the log, then to the
/// interface.
pub(crate) struct Receiver<'a> {
    pub(crate) copy: Option<LogCopy>,
    pub(crate) on_event: &'a mut dyn FnMut(&Event),
}

impl Receiver<'_> {
    /// The copy only stays if something started.
    pub(crate) fn close(self, started: bool) {
        match self.copy {
            Some(LogCopy(log)) if started => log.get_ref().remove_older(),
            Some(LogCopy(log)) => log.into_inner().discard(),
            None => {}
        }
    }

    pub(crate) fn receive(&mut self, event: &Event) {
        let copy = self.copy.as_mut();
        let failed = copy.is_some_and(|copy| copy.0.write(event));
        self.tell_if(failed);
        (self.on_event)(event);
    }

    /// The log of root has the other commands, but not those of the session.
    pub(crate) fn keep_commands(&mut self, script: &str) {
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

#[cfg(test)]
mod tests {
    use super::*;

    /// Whether a Ctrl+C that comes after the end of this command still finds something to stop.
    fn still_stops_after(script: &str) -> bool {
        let pkexec = Pkexec::default();
        // What runs in the background, as in tools/check.sh, starts with this signal ignored.
        let mut command = Command::new("/usr/bin/env");
        command.args(["--default-signal=INT", "/usr/bin/bash", "-c", script]);
        pkexec.follow(&mut command, &mut |_| {}).unwrap();
        pkexec.stop.request()
    }

    #[test]
    fn the_ctrl_c_that_ended_pkexec_does_not_end_the_interface_before_it_says_so() {
        assert!(still_stops_after("kill -INT $$"));
    }

    #[test]
    fn once_the_helper_has_ended_by_itself_nothing_is_left_to_stop() {
        for script in ["exit 0", "exit 126", "kill -KILL $$"] {
            assert!(!still_stops_after(script), "{script}");
        }
    }
}
