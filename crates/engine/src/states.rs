//! Whether each modification is already applied, and each leftover present,
//! according to its check. The checks only read the system: they never change it and never run as root.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{self, ErrorKind};
use std::panic::resume_unwind;
use std::sync::Mutex;
use std::thread;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::suitability::is_relevant;
use crate::{Analysis, Catalogue, CommandOutput, Leftover, Machine, Modification, UnknownCode};

/// Enough for a check that asks a registry over a slow network.
pub(crate) const LIMIT: Duration = Duration::from_secs(15);

/// How many checks run at the same time.
const WORKERS: usize = 8;

/// The exit codes of a check that declares `check_reports_updates`. For any
/// other check they are ordinary failures: `rpm -q` returns the number of
/// missing packages.
const UPDATE_AVAILABLE: i32 = 10;
const NETWORK_UNAVAILABLE: i32 = 11;
const UPDATE_UNKNOWN: i32 = 12;

/// The situation of a modification on the machine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum State {
    ToDo,
    /// Nothing to run.
    Done,
    /// Applied, and its commands would bring a newer version.
    UpdateAvailable,
    /// The check gave no answer: this is neither a yes nor a no.
    Undetermined {
        reason: UndeterminedReason,
    },
}

/// Serialised with the same codes as in the JSON of the plan.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(tag = "code", rename_all = "kebab-case")]
pub enum UndeterminedReason {
    /// The states of the machine were not checked.
    NotChecked,
    NeedsRoot,
    /// The check uses a tool that is not installed.
    MissingTool {
        tool: Option<String>,
    },
    TimedOut,
    /// It is applied, but whether an update exists is unknown.
    NetworkUnavailable,
    /// It is applied, but whether an update exists is unknown for a reason
    /// other than the network.
    UpdateUnknown,
    /// The check could not start, or crashed. A check that fails is an answer:
    /// the modification is to do.
    CheckNotRun,
    /// That of a newer helper.
    #[serde(untagged)]
    Other(UnknownCode),
}

/// The answers of the checks, by identifier: a modification and a leftover
/// never share one.
#[derive(Debug, Clone, Default)]
pub(crate) struct States {
    answers: BTreeMap<String, State>,
    /// For those that are applied and declare a `check_signer`.
    signers: BTreeMap<String, Signer>,
    /// Those that are to do, but whose `check_in_place` finds them.
    incomplete: BTreeSet<String>,
    /// For those that the machine does not have and declare a `check_older_kernel`.
    older_kernels: BTreeMap<String, OlderKernel>,
}

/// A modification brings a kernel older than those of the machine, or perhaps.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum OlderKernel {
    Older {
        /// What it brings.
        kernel: String,
        current: String,
    },
    Unknown,
}

impl OlderKernel {
    fn read(result: io::Result<CommandOutput>) -> Option<Self> {
        let output = result.ok()?;
        match output.code? {
            UPDATE_AVAILABLE => {
                let (kernel, current) = output.stdout.trim().split_once(' ')?;
                Some(Self::Older {
                    kernel: kernel.into(),
                    current: current.into(),
                })
            }
            NETWORK_UNAVAILABLE | UPDATE_UNKNOWN => Some(Self::Unknown),
            _ => None,
        }
    }
}

/// The key that signed what is applied, as its `check_signer` answers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Signer {
    Accepted,
    /// The firmware does not have it: Secure Boot refuses what it signed.
    Another,
    Undetermined,
}

/// Whether a leftover is on the machine.
pub(crate) enum Presence {
    Found,
    Absent,
    Undetermined(UndeterminedReason),
}

/// The check of a leftover succeeds if it is present. A modification whose update is unknown is
/// there all the same.
impl From<State> for Presence {
    fn from(state: State) -> Self {
        let is_applied = state.is_applied();
        match state {
            State::ToDo => Self::Absent,
            State::Undetermined { reason } if !is_applied => Self::Undetermined(reason),
            State::Done | State::UpdateAvailable | State::Undetermined { .. } => Self::Found,
        }
    }
}

impl State {
    /// Whether the commands of a modification in this state are to run.
    pub fn to_run(&self) -> bool {
        *self != Self::Done
    }

    /// Whether the machine has it, even in an older version. A check only
    /// compares versions once it has found the modification: if it cannot, the
    /// driver that is installed must stay the one retained.
    pub fn is_applied(&self) -> bool {
        matches!(
            self,
            Self::Done
                | Self::UpdateAvailable
                | Self::Undetermined {
                    reason: UndeterminedReason::NetworkUnavailable
                        | UndeterminedReason::UpdateUnknown
                }
        )
    }
}

impl States {
    pub(crate) fn get(&self, id: &str) -> State {
        let state = self.answers.get(id).cloned();
        state.unwrap_or(State::Undetermined {
            reason: UndeterminedReason::NotChecked,
        })
    }

    pub(crate) fn signer(&self, id: &str) -> Option<Signer> {
        self.signers.get(id).copied()
    }

    pub(crate) fn older_kernel(&self, id: &str) -> Option<&OlderKernel> {
        self.older_kernels.get(id)
    }

    /// Whether the machine has it, even in an older version or incomplete.
    pub(crate) fn is_applied(&self, id: &str) -> bool {
        self.get(id).is_applied() || self.incomplete.contains(id)
    }
}

/// Runs a check script within this limit, with the rights that suit it.
pub type RunCheck<'a> = dyn Fn(&str, Duration) -> io::Result<CommandOutput> + 'a;

impl Modification {
    /// Its state now, or `None` without a check. For the application, which can
    /// also run the checks that need root.
    pub fn verify(&self, run: &RunCheck) -> Option<State> {
        let script = self.check.as_deref()?;
        Some(interpret(run(script, LIMIT), self.check_reports_updates))
    }

    /// [`State::Done`] if what its commands asked for only waits for the restart,
    /// [`State::ToDo`] if not. `None` if it never has to wait to be confirmed.
    pub fn verify_pending(&self, run: &RunCheck) -> Option<State> {
        let script = self.check_pending.as_deref()?;
        Some(interpret(run(script, LIMIT), false))
    }

    /// Whether its commands need the code of the MOK screen. Without an answer,
    /// they do: a useless code is better than a request that cannot be made.
    pub fn needs_mok_code(&self, run: &RunCheck) -> bool {
        let answer = |script: &String| interpret(run(script, LIMIT), false);
        self.mok_request
            .as_ref()
            .map(answer)
            .is_some_and(|state| state != State::ToDo)
    }

    /// Whether the user has turned off all the extensions of GNOME, this one
    /// included. False without an answer: `verify` has said that it is applied.
    pub fn extensions_are_off(&self, run: &RunCheck) -> bool {
        let script = self.check_extensions_off.as_deref();
        script.is_some_and(|script| interpret(run(script, LIMIT), false) == State::Done)
    }
}

impl Leftover {
    /// [`State::Done`] if it is on the machine now, [`State::ToDo`] if it is not.
    pub fn verify(&self, run: &RunCheck) -> State {
        interpret(run(&self.check, LIMIT), false)
    }
}

/// What a check needs to give its answer.
struct Check<'a> {
    id: &'a str,
    /// Without it, the modification is to do.
    script: Option<&'a str>,
    needs_root: bool,
    without_root: Option<&'a str>,
    reports_updates: bool,
    signer: Option<&'a str>,
    in_place: Option<&'a str>,
    older_kernel: Option<&'a str>,
}

impl<'a> From<&'a Modification> for Check<'a> {
    fn from(modification: &'a Modification) -> Self {
        Self {
            id: &modification.id,
            script: modification.check.as_deref(),
            needs_root: modification.check_needs_root,
            without_root: modification.check_without_root.as_deref(),
            reports_updates: modification.check_reports_updates,
            signer: modification.check_signer.as_deref(),
            in_place: modification.check_in_place.as_deref(),
            older_kernel: modification.check_older_kernel.as_deref(),
        }
    }
}

impl<'a> From<&'a Leftover> for Check<'a> {
    fn from(leftover: &'a Leftover) -> Self {
        Self {
            id: &leftover.id,
            script: Some(&leftover.check),
            needs_root: false,
            without_root: None,
            reports_updates: false,
            signer: None,
            in_place: None,
            older_kernel: None,
        }
    }
}

/// What the checks of one modification or leftover answered: see [`States`].
struct Checked {
    id: String,
    state: State,
    signer: Option<Signer>,
    is_incomplete: bool,
    older_kernel: Option<OlderKernel>,
}

/// Checks every leftover, and every modification that suits the machine or excludes one that does,
/// retained or not, so that a later choice needs no new analysis.
pub(crate) fn check_states(
    machine: &dyn Machine,
    catalogue: &Catalogue,
    analysis: &Analysis,
) -> States {
    let relevant = catalogue
        .modifications
        .iter()
        .filter(|modification| is_relevant(modification, catalogue, analysis))
        .map(Check::from);
    let leftovers = catalogue.leftovers.iter().map(Check::from);
    let queue = Mutex::new(relevant.chain(leftovers));
    let next = || queue.lock().ok()?.next();
    let run = |script: &str, limit| machine.run(script, limit);
    let work = || -> Vec<_> {
        std::iter::from_fn(next)
            .map(|check| check.look(&run, None))
            .collect()
    };
    let results: Vec<_> = thread::scope(|scope| {
        let workers: Vec<_> = (0..WORKERS).map(|_| scope.spawn(work)).collect();
        workers
            .into_iter()
            .flat_map(|worker| worker.join().unwrap_or_else(|panic| resume_unwind(panic)))
            .collect()
    });
    States::from_iter(results)
}

/// The same for these entries only, in turn, for the root helper: `run_as_root` answers the checks
/// that need root, and what root left for everyone is never read.
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "the root helper is to judge a list on these facts"
    )
)]
pub(crate) fn check_states_as_root<'a>(
    modifications: impl Iterator<Item = &'a Modification>,
    leftovers: impl Iterator<Item = &'a Leftover>,
    run: &RunCheck,
    run_as_root: &RunCheck,
) -> States {
    let checks = modifications.map(Check::from);
    let checks = checks.chain(leftovers.map(Check::from));
    checks
        .map(|check| check.look(run, Some(run_as_root)))
        .collect()
}

impl FromIterator<Checked> for States {
    fn from_iter<T: IntoIterator<Item = Checked>>(results: T) -> Self {
        let mut states = States::default();
        for checked in results {
            let Checked {
                id,
                state,
                signer,
                is_incomplete,
                older_kernel,
            } = checked;
            if let Some(older_kernel) = older_kernel {
                states.older_kernels.insert(id.clone(), older_kernel);
            }
            if is_incomplete {
                states.incomplete.insert(id.clone());
            }
            if let Some(signer) = signer {
                states.signers.insert(id.clone(), signer);
            }
            states.answers.insert(id, state);
        }
        states
    }
}

impl Check<'_> {
    /// All that the entry has to ask. `run_as_root` is only there for the root helper.
    fn look(&self, run: &RunCheck, run_as_root: Option<&RunCheck>) -> Checked {
        // The other checks of an entry have the rights of its main one.
        let run_other = run_as_root.filter(|_| self.needs_root).unwrap_or(run);
        let ask = |script| interpret(run_other(script, LIMIT), false);
        let state = self.state(run, run_as_root);
        let in_place = self.in_place.filter(|_| state == State::ToDo);
        let is_incomplete = in_place.is_some_and(|script| ask(script) == State::Done);
        let is_there = state.is_applied() || is_incomplete;
        let signer = self.signer.filter(|_| is_there);
        let signer = signer.map(|script| match ask(script) {
            State::Done => Signer::Accepted,
            State::ToDo => Signer::Another,
            _ => Signer::Undetermined,
        });
        let older_kernel = self.older_kernel.filter(|_| !is_there);
        let older_kernel =
            older_kernel.and_then(|script| OlderKernel::read(run_other(script, LIMIT)));
        Checked {
            id: self.id.to_owned(),
            state,
            signer,
            is_incomplete,
            older_kernel,
        }
    }

    fn state(&self, run: &RunCheck, run_as_root: Option<&RunCheck>) -> State {
        let Some(script) = self.script else {
            return State::ToDo;
        };
        let run = match (self.needs_root, run_as_root) {
            (true, None) => return ask_without_root(self.without_root, run),
            (true, Some(run_as_root)) => run_as_root,
            (false, _) => run,
        };
        interpret(run(script, LIMIT), self.reports_updates)
    }
}

/// What a `check_without_root` says of a check that needs root. Root answers the rest.
fn ask_without_root(script: Option<&str>, run: &RunCheck) -> State {
    match script.map(|script| interpret(run(script, LIMIT), false)) {
        Some(state @ (State::Done | State::ToDo)) => state,
        _ => State::Undetermined {
            reason: UndeterminedReason::NeedsRoot,
        },
    }
}

pub(crate) fn interpret(result: io::Result<CommandOutput>, reports_updates: bool) -> State {
    let undetermined = |reason| State::Undetermined { reason };
    let output = match result {
        Ok(output) => output,
        Err(error) if error.kind() == ErrorKind::TimedOut => {
            return undetermined(UndeterminedReason::TimedOut);
        }
        Err(_) => return undetermined(UndeterminedReason::CheckNotRun),
    };
    match output.code {
        Some(0) => return State::Done,
        Some(UPDATE_AVAILABLE) if reports_updates => return State::UpdateAvailable,
        Some(NETWORK_UNAVAILABLE) if reports_updates => {
            return undetermined(UndeterminedReason::NetworkUnavailable);
        }
        Some(UPDATE_UNKNOWN) if reports_updates => {
            return undetermined(UndeterminedReason::UpdateUnknown);
        }
        _ => {}
    }
    // A pipeline hides the exit code 127, but not the message of the shell.
    let tool = output.stderr.lines().find_map(|line| {
        let tool = line.strip_suffix(": command not found")?;
        tool.rsplit(": ").next().map(str::to_owned)
    });
    match output.code {
        _ if tool.is_some() => undetermined(UndeterminedReason::MissingTool { tool }),
        Some(127) => undetermined(UndeterminedReason::MissingTool { tool: None }),
        // From 125: could not be executed, or killed by a signal.
        Some(code) if code < 125 => State::ToDo,
        _ => undetermined(UndeterminedReason::CheckNotRun),
    }
}
