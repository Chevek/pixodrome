//! What only the session of the user can do, once the helper has ended: some
//! settings belong to the user, and the helper has no access to the session.
//!
//! Nothing remembers what remains. If the interface or the helper stops before
//! this, the check of the modification still says that it is to do: applying
//! again runs its root commands, which find everything there, then these ones.

use std::io;
use std::process::{Command, Stdio};

use pixodrome_engine::{Machine, Modification, UndeterminedReason};

use crate::apply::{outcome_of, run_script};
use crate::control::Problem;
use crate::executor::follow;
use crate::{Event, FailureReason, Outcome, Output, Report};

/// Changes the settings of the user, without root.
pub trait SessionExecutor {
    /// Like [`crate::Executor::execute`], with the rights of the session.
    fn execute_in_session(
        &self,
        script: &str,
        on_line: &mut dyn FnMut(&str),
    ) -> io::Result<Option<i32>>;
}

/// The real session. The commands need its environment, where its message bus is.
pub struct UserSession;

impl SessionExecutor for UserSession {
    fn execute_in_session(
        &self,
        script: &str,
        on_line: &mut dyn FnMut(&str),
    ) -> io::Result<Option<i32>> {
        let (reader, writer) = io::pipe()?;
        let child = Command::new("/usr/bin/bash")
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
}

/// What [`crate::session::apply`] needs to finish in the session.
pub struct InSession<'a> {
    /// Those of the plan, from the installed catalogue.
    pub modifications: Vec<&'a Modification>,
    /// Read with the rights of the user.
    pub machine: &'a dyn Machine,
    pub executor: &'a dyn SessionExecutor,
}

impl InSession<'_> {
    /// Runs the commands that remain in this report and writes there what became
    /// of them.
    pub(crate) fn finish(&self, report: &mut Report, listener: &mut dyn FnMut(Told)) {
        for step in &mut report.steps {
            // Its root commands did not succeed, or it has nothing to do here.
            if step.outcome != Outcome::SessionPending {
                continue;
            }
            let mut modifications = self.modifications.iter();
            let Some((modification, script)) = modifications
                .find(|modification| modification.id == step.id)
                .and_then(|m| Some((m, m.user_commands.as_deref()?)))
            else {
                continue;
            };
            let id = || step.id.clone();
            listener(Told::Event(&Event::SessionStepStarted { id: id() }));
            listener(Told::Commands(script));
            step.outcome = run_script(
                &step.id,
                |on_output| {
                    let mut on_line = |line: &str| on_output(Output::Line(line));
                    let result = self.executor.execute_in_session(script, &mut on_line);
                    result.map_err(|_| Problem::NotRun)
                },
                || self.verify(modification),
                &mut |event| listener(Told::Event(event)),
            );
            listener(Told::Event(&Event::StepFinished {
                id: id(),
                outcome: step.outcome.clone(),
            }));
        }
    }

    fn verify(&self, modification: &Modification) -> Result<Outcome, FailureReason> {
        if modification.check_needs_root {
            let reason = UndeterminedReason::NeedsRoot;
            return Ok(Outcome::Unconfirmed { reason });
        }
        let run = |script: &str, limit| self.machine.run(script, limit);
        let outcome = outcome_of(modification.verify(&run))?;
        if outcome == Outcome::Applied && modification.extensions_are_off(&run) {
            return Ok(Outcome::ExtensionsOff);
        }
        Ok(outcome)
    }
}

/// What the listener of [`InSession::finish`] receives.
pub(crate) enum Told<'a> {
    Event(&'a Event),
    /// Those that are about to run, for the copy of the log.
    Commands(&'a str),
}
