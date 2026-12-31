//! What runs in the session of the user, without root: some settings and some software belong to
//! the user, and the helper has no access to the session. After the helper, if root has something
//! to do.
//!
//! Nothing remembers what remains. If the interface or the helper stops before
//! this, the check of the modification still says that it is to do: applying
//! again runs its root commands, which find everything there, then these ones.

use std::ffi::OsStr;
use std::os::unix::process::CommandExt;
use std::panic::resume_unwind;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::mpsc::{self, Sender};
use std::thread;
use std::time::{Duration, Instant};
use std::{io, iter};

use pixodrome_engine::{GuidedStep, Machine, Modification, Plan, State, Step, UndeterminedReason};

use crate::apply::{not_run, outcome_of, run_script, uninstalled};
use crate::control::Problem;
use crate::executor::follow;
use crate::helper::SaysTheEnd;
use crate::in_order::{Performer, is_there, run_in_order};
use crate::prepared::Prepared;
use crate::{
    Event, FORMAT, FailureReason, LicenseProblem, Outcome, Output, Report, StepReport, Stop,
    StopRequest,
};

/// Changes what belongs to the user, without root. An application has its own thread, hence
/// `Sync`.
pub trait SessionExecutor: Sync {
    /// Like [`crate::Executor::execute`], with the rights of the session.
    fn execute_in_session(
        &self,
        script: &str,
        on_line: &mut dyn FnMut(&str),
    ) -> io::Result<Option<i32>>;

    /// The same for a step of an application, that Ctrl+C does not interrupt: the interface
    /// receives it, and lets the step end. `file`, if this step needs one that the user has
    /// downloaded.
    fn execute_step(
        &self,
        script: &str,
        file: Option<StepFile>,
        on_line: &mut dyn FnMut(&str),
    ) -> io::Result<Option<i32>>;

    /// The same for what prepares this file before the application, which Ctrl+C ends with the
    /// interface.
    fn prepare(
        &self,
        script: &str,
        file: StepFile,
        on_line: &mut dyn FnMut(&str),
    ) -> io::Result<Option<i32>>;

    /// Opens this address in the browser of the user, and fails if nothing can. Does not wait for
    /// the browser to close.
    fn open_page(&self, address: &str) -> io::Result<()>;
}

/// The file that the user has downloaded, for the commands that need it.
#[derive(Debug, Clone, Copy)]
pub struct StepFile<'a> {
    /// Its full path, for `$DOWNLOADED_FILE`.
    pub path: &'a str,
    /// What was taken out of it to read its license, for `$PREPARED_FOLDER`.
    pub prepared: Option<&'a Path>,
}

impl StepFile<'_> {
    fn environment(&self) -> impl Iterator<Item = (&str, &OsStr)> {
        let prepared = self.prepared.map(|folder| folder.as_os_str());
        let prepared = prepared.map(|folder| ("PREPARED_FOLDER", folder));
        iter::once(("DOWNLOADED_FILE", OsStr::new(self.path))).chain(prepared)
    }
}

/// The real session. The commands need its environment, where its message bus is.
pub struct UserSession;

impl SessionExecutor for UserSession {
    fn execute_in_session(
        &self,
        script: &str,
        on_line: &mut dyn FnMut(&str),
    ) -> io::Result<Option<i32>> {
        execute(&mut Command::new("/usr/bin/bash"), script, on_line)
    }

    fn execute_step(
        &self,
        script: &str,
        file: Option<StepFile>,
        on_line: &mut dyn FnMut(&str),
    ) -> io::Result<Option<i32>> {
        let mut bash = Command::new("/usr/bin/bash");
        bash.envs(file.iter().flat_map(StepFile::environment));
        // The terminal sends Ctrl+C to its own group only.
        execute(bash.process_group(0), script, on_line)
    }

    fn prepare(
        &self,
        script: &str,
        file: StepFile,
        on_line: &mut dyn FnMut(&str),
    ) -> io::Result<Option<i32>> {
        let mut bash = Command::new("/usr/bin/bash");
        let code = execute(bash.envs(file.environment()), script, on_line)?;
        // Ctrl+C ended it, and ends this program too: nothing else must be said meanwhile.
        if code.is_none() {
            thread::sleep(Duration::from_secs(10));
        }
        Ok(code)
    }

    fn open_page(&self, address: &str) -> io::Result<()> {
        open(Command::new("/usr/bin/xdg-open").arg(address), OPENING)
    }
}

/// How long to wait for the reason of a failure. Some desktops keep this program as long as their
/// browser is open.
const OPENING: Duration = Duration::from_secs(5);

/// The environment stays the one of the user: the browser may start from here.
fn open(command: &mut Command, limit: Duration) -> io::Result<()> {
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        // Ctrl+C in the terminal does not close the browser.
        .process_group(0)
        .spawn()?;
    let deadline = Instant::now() + limit;
    while Instant::now() < deadline {
        match child.try_wait()? {
            Some(status) if status.success() => return Ok(()),
            Some(status) => return Err(io::Error::other(status.to_string())),
            None => thread::sleep(Duration::from_millis(50)),
        }
    }
    thread::spawn(move || child.wait());
    Ok(())
}

fn execute(
    bash: &mut Command,
    script: &str,
    on_line: &mut dyn FnMut(&str),
) -> io::Result<Option<i32>> {
    let (reader, writer) = io::pipe()?;
    let child = bash
        // -p: ignore the functions and the startup file of the environment.
        .args(["-p", "-e", "-c", script])
        .env("PATH", "/usr/bin:/usr/sbin")
        .env("LC_ALL", "C.UTF-8")
        .current_dir("/")
        .stdin(Stdio::null())
        .stdout(writer.try_clone()?)
        .stderr(writer)
        .spawn()?;
    follow(child, reader, &mut Vec::new, &mut |output| {
        if let Output::Line(line) = output {
            on_line(line);
        }
    })
}

/// The files that the user has downloaded and given, for the modifications that need one, with
/// their license if they have one. Their paths stay in the session: neither root nor any log
/// receives them. Only [`crate::flow::FileQuestion::answer`] adds one, once it is judged.
///
/// Dropping it removes what was prepared to read these licenses.
#[derive(Default)]
pub struct GivenFiles {
    given: Vec<GivenFile>,
    /// Those whose file is there since an earlier application.
    in_place: Vec<String>,
}

struct GivenFile {
    /// The identifier of the modification.
    id: String,
    path: String,
    agreement: Agreement,
}

/// What became of the license of a file.
pub(crate) enum Agreement {
    /// It has none.
    NotNeeded,
    /// The user refused, or was not asked.
    Missing,
    NotShown(LicenseProblem),
    Accepted(Prepared),
}

impl GivenFiles {
    /// None is given yet. What is only incomplete needs none: its commands repair it.
    pub fn for_plan(plan: &Plan) -> Self {
        let incomplete = plan.retained.iter().filter(|r| r.is_incomplete);
        Self {
            given: Vec::new(),
            in_place: incomplete.map(|r| r.modification.id.clone()).collect(),
        }
    }

    /// Its license, if it `has_license`, is still to accept.
    pub(crate) fn give(&mut self, id: &str, path: String, has_license: bool) {
        self.given.retain(|given| given.id != id);
        self.given.push(GivenFile {
            id: id.to_owned(),
            path,
            agreement: if has_license {
                Agreement::Missing
            } else {
                Agreement::NotNeeded
            },
        });
    }

    pub(crate) fn agree(&mut self, id: &str, agreement: Agreement) {
        let mut given = self.given.iter_mut();
        if let Some(given) = given.find(|given| given.id == id) {
            given.agreement = agreement;
        }
    }

    fn of(&self, id: &str) -> Option<&GivenFile> {
        self.given.iter().find(|given| given.id == id)
    }

    pub(crate) fn path(&self, id: &str) -> Option<&str> {
        self.of(id).map(|given| given.path.as_str())
    }

    fn for_step(&self, id: &str) -> Option<StepFile<'_>> {
        self.of(id).map(|given| StepFile {
            path: &given.path,
            prepared: match &given.agreement {
                Agreement::Accepted(prepared) => Some(prepared.folder()),
                _ => None,
            },
        })
    }

    /// Whether the user gave no file, or refused its license. Not if something else went wrong once
    /// they had given it.
    pub(crate) fn is_declined(&self, id: &str) -> bool {
        matches!(
            self.of(id).map(|given| &given.agreement),
            None | Some(Agreement::Missing)
        )
    }

    /// Why this step cannot run: its file is not there, or the license of this file is not
    /// accepted. `None` if nothing is missing.
    pub(crate) fn why_not(&self, step: &Step) -> Option<Outcome> {
        let Step::Modification(modification) = step else {
            return None;
        };
        if !matches!(modification.guided, Some(GuidedStep::DownloadedFile(_)))
            || self.in_place.contains(&modification.id)
        {
            return None;
        }
        match self.of(&modification.id).map(|given| &given.agreement) {
            None => Some(Outcome::FileNotGiven),
            Some(Agreement::Missing) => Some(Outcome::LicenseNotAccepted),
            Some(Agreement::NotShown(reason)) => Some(Outcome::LicenseNotShown { reason: *reason }),
            Some(Agreement::NotNeeded | Agreement::Accepted(_)) => None,
        }
    }
}

/// What [`crate::session::apply`] needs to work in the session.
pub struct InSession<'a> {
    /// Those of the application, from the installed catalogue:
    /// [`pixodrome_engine::Plan::steps_to_run`].
    pub steps: Vec<Step<'a>>,
    /// All those of the catalogue: the computer may already have one that is not to run.
    pub modifications: &'a [Modification],
    /// Read with the rights of the user.
    pub machine: &'a dyn Machine,
    pub executor: &'a dyn SessionExecutor,
    pub files: GivenFiles,
    /// [`crate::flow::left_out`], for these files: neither root nor the session runs them.
    pub left_out: Vec<StepReport>,
}

/// What root did before the session.
pub(crate) struct AfterRoot {
    pub(crate) report: Report,
    /// Whether it told [`Event::StopRequested`].
    pub(crate) stop_is_told: bool,
}

impl<'a> InSession<'a> {
    /// The step of this identifier, if root has nothing to do of it, or if it is left out.
    pub(crate) fn without_root(&self, id: &str) -> Option<Step<'a>> {
        let mut steps = self.steps.iter();
        let step = steps.find(|step| step.id() == id)?;
        (!step.needs_root() || self.why_left_out(id).is_some()).then_some(*step)
    }

    fn why_left_out(&self, id: &str) -> Option<&Outcome> {
        let mut left_out = self.left_out.iter();
        left_out
            .find(|step| step.id == id)
            .map(|step| &step.outcome)
    }

    /// Finishes what root began, which a request to stop does not prevent, then runs `alone`: the
    /// steps where root has nothing to do, and those that are left out. Returns the report of the
    /// whole, without root if it did nothing. The listener receives everything in the thread of the
    /// caller.
    pub(crate) fn run(
        &self,
        alone: &[Step],
        root: Option<AfterRoot>,
        stop: &Stop,
        listener: &mut dyn FnMut(&Told),
    ) -> Report {
        let (sender, told) = mpsc::channel();
        let end = SaysTheEnd(sender.clone());
        let received = Arc::new(StopRequest::default());
        let announce = {
            let sender = sender.clone();
            move || {
                let _ = sender.send(Some(Told::Event(Event::StopRequested)));
            }
        };
        if let Some(root) = &root {
            if root.stop_is_told {
                received.receive(|| ());
            } else if stop.was_requested() {
                received.receive(&announce);
            }
        }
        stop.follow_session(Arc::clone(&received), announce);
        let work = Work {
            session: self,
            sender,
        };
        let report = thread::scope(|scope| {
            let work = scope.spawn(move || {
                let _end = end;
                work.run(alone, root, &received)
            });
            told.iter()
                .map_while(|told| told)
                .for_each(|t| listener(&t));
            work.join().unwrap_or_else(|panic| resume_unwind(panic))
        });
        stop.forget();
        report
    }

    fn verify(&self, step: &Step) -> Result<Outcome, FailureReason> {
        let run = |script: &str, limit| self.machine.run(script, limit);
        match step {
            Step::Uninstall(software, _) => uninstalled(software.verify_presence(&run)),
            Step::Modification(modification) => {
                let mut state = self.state(modification);
                // The user has given a file, but a still more recent one is there.
                let has_file = matches!(modification.guided, Some(GuidedStep::DownloadedFile(_)));
                if has_file && state == Some(State::UpdateAvailable) {
                    state = Some(State::Done);
                }
                let outcome = outcome_of(state)?;
                if outcome == Outcome::Applied && modification.extensions_are_off(&run) {
                    return Ok(Outcome::ExtensionsOff);
                }
                Ok(outcome)
            }
            // Its commands are for root, and so is its check after them.
            Step::Leftover(..) => outcome_of(None),
        }
    }

    /// The state of this modification now, or `None` without a check.
    fn state(&self, modification: &Modification) -> Option<State> {
        if modification.check_needs_root {
            let reason = UndeterminedReason::NeedsRoot;
            return Some(State::Undetermined { reason });
        }
        modification.verify(&|script, limit| self.machine.run(script, limit))
    }
}

/// The side that runs the commands, in its own thread: a request to stop is told at once, even
/// if they print nothing.
struct Work<'a> {
    session: &'a InSession<'a>,
    sender: Sender<Option<Told>>,
}

impl Work<'_> {
    fn run(mut self, alone: &[Step], root: Option<AfterRoot>, stop: &StopRequest) -> Report {
        let mut report = root.map(|root| root.report).unwrap_or_else(|| {
            self.tell(&Event::Started {
                format: FORMAT,
                steps: alone.iter().map(|step| step.id().to_owned()).collect(),
            });
            Report::default()
        });
        let (mut steps, mut reports, mut others) = (Vec::new(), Vec::new(), Vec::new());
        for mut done in report.steps {
            let mut known = self.session.steps.iter();
            let Some(step) = known.find(|step| step.id() == done.id) else {
                // The interface did not describe it: nothing here can depend on it.
                others.push(done);
                continue;
            };
            // Otherwise its root commands did not succeed, or it has nothing to do here.
            if done.outcome == Outcome::SessionPending {
                let id = || done.id.clone();
                self.tell(&Event::SessionStepStarted { id: id() });
                done.outcome = self.execute(step);
                self.tell(&Event::StepFinished {
                    id: id(),
                    outcome: done.outcome.clone(),
                });
            }
            steps.push(*step);
            reports.push(done);
        }
        steps.extend(alone);
        let sender = self.sender.clone();
        let listener = &mut |event: &Event| {
            let _ = sender.send(Some(Told::Event(event.clone())));
        };
        report.steps = run_in_order(&steps, reports, stop, &mut self, listener);
        report.steps.extend(others);
        report
    }

    /// Runs the commands of this step for the session, then its check.
    fn execute(&self, step: &Step) -> Outcome {
        let Some(script) = step.user_commands() else {
            return not_run();
        };
        let _ = self.sender.send(Some(Told::Commands(script.to_owned())));
        run_script(
            step.id(),
            |on_output| {
                let mut on_line = |line: &str| on_output(Output::Line(line));
                let InSession {
                    executor, files, ..
                } = self.session;
                let result = executor.execute_step(script, files.for_step(step.id()), &mut on_line);
                result.map_err(|_| Problem::NotRun)
            },
            || self.session.verify(step),
            &mut |event| self.tell(event),
        )
    }

    fn tell(&self, event: &Event) {
        let _ = self.sender.send(Some(Told::Event(event.clone())));
    }
}

impl Performer for Work<'_> {
    fn has(&self, id: &str) -> bool {
        is_there(id, self.session.modifications, |m| self.session.state(m))
    }

    fn cannot_run(&self, step: &Step) -> Option<Outcome> {
        let left_out = self.session.why_left_out(step.id()).cloned();
        left_out.or_else(|| self.session.files.why_not(step))
    }

    fn run(&mut self, step: &Step, _: &mut dyn FnMut(&Event)) -> Outcome {
        self.execute(step)
    }
}

/// What the listener of [`InSession::run`] receives.
pub(crate) enum Told {
    Event(Event),
    /// Those that are about to run, for the copy of the log.
    Commands(String),
}

#[cfg(test)]
mod tests {
    use super::*;

    /// With other programs than the one that opens a page for real.
    #[test]
    fn a_page_that_nothing_opens_is_told_and_a_browser_that_stays_open_is_not_waited_for() {
        let run = |program: &str, argument: &str, limit| {
            open(
                Command::new(program).arg(argument),
                Duration::from_secs(limit),
            )
        };
        // Much more than they need, even on a busy computer.
        assert!(run("/usr/bin/true", "", 60).is_ok());
        assert!(run("/usr/bin/false", "", 60).is_err());
        assert!(run("/usr/bin/there-is-no-such-program", "", 60).is_err());
        let started = Instant::now();
        assert!(run("/usr/bin/sleep", "60", 1).is_ok());
        assert!(started.elapsed() < Duration::from_secs(50));
    }
}
