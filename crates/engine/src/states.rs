//! Whether each modification is already applied, and each leftover present,
//! according to its check. The checks only read the system: they never change it. Only the root helper runs them as root.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{self, ErrorKind};
use std::panic::resume_unwind;
use std::sync::Mutex;
use std::thread;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::driver_module::is_driver;
use crate::suitability::{is_relevant, may_have_its_hardware};
use crate::user_data::remains;
use crate::{
    Analysis, Catalogue, CommandOutput, Leftover, Machine, Modification, Uninstall, UnknownCode,
};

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
    /// Applied, and its commands would bring these parts, which are missing. Never empty.
    PartsMissing {
        parts: Vec<String>,
    },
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
    /// Those that lack some of their parts, and whose `check_lost` says that something changed since.
    lost: BTreeSet<String>,
    /// For those that the machine does not have and declare a `check_older_kernel`.
    older_kernels: BTreeMap<String, OlderKernel>,
    /// The drivers that cannot come here for sure, with whether the machine has them: only for the
    /// decision, which has to know which one is there.
    drivers_apart: BTreeMap<String, (State, bool)>,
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
#[derive(Debug, Clone, PartialEq, Eq)]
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
            State::Done
            | State::UpdateAvailable
            | State::PartsMissing { .. }
            | State::Undetermined { .. } => Self::Found,
        }
    }
}

impl State {
    /// Whether the commands of a modification in this state are to run.
    pub fn to_run(&self) -> bool {
        *self != Self::Done
    }

    /// Whether the machine has it, even in an older version or without some of its parts. A check only
    /// compares versions once it has found the modification: if it cannot, the
    /// driver that is installed must stay the one retained.
    pub fn is_applied(&self) -> bool {
        matches!(
            self,
            Self::Done
                | Self::UpdateAvailable
                | Self::PartsMissing { .. }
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

    /// As the decision knows it, with whether the machine has it.
    pub(crate) fn for_decision(&self, id: &str) -> (State, bool) {
        let apart = self.drivers_apart.get(id).cloned();
        apart.unwrap_or_else(|| (self.get(id), self.is_applied(id)))
    }

    /// The software that is there in a form that nothing replaces is installed.
    fn counting_other_forms(mut self, leftovers: &[Leftover]) -> Self {
        for leftover in leftovers {
            let software = leftover.counts_as();
            let Some(software) = software.filter(|id| self.get(id) == State::ToDo) else {
                continue;
            };
            let state = match Presence::from(self.get(&leftover.id)) {
                Presence::Absent => continue,
                Presence::Found => State::Done,
                Presence::Undetermined(reason) => State::Undetermined { reason },
            };
            self.answers.insert(software.to_owned(), state);
        }
        self
    }

    fn set_apart(mut self, is_apart: impl Fn(&str) -> bool) -> Self {
        let ids: Vec<_> = self
            .answers
            .keys()
            .filter(|id| is_apart(id))
            .cloned()
            .collect();
        for id in ids {
            let known = (self.get(&id), self.is_applied(&id));
            self.answers.remove(&id);
            self.incomplete.remove(&id);
            self.lost.remove(&id);
            self.signers.remove(&id);
            self.older_kernels.remove(&id);
            self.drivers_apart.insert(id, known);
        }
        self
    }

    pub(crate) fn signer(&self, id: &str) -> Option<Signer> {
        self.signers.get(id).copied()
    }

    pub(crate) fn older_kernel(&self, id: &str) -> Option<&OlderKernel> {
        self.older_kernels.get(id)
    }

    /// Whether the machine has it, even in an older version or incomplete.
    pub(crate) fn is_applied(&self, id: &str) -> bool {
        self.get(id).is_applied() || self.is_incomplete(id)
    }

    pub(crate) fn is_incomplete(&self, id: &str) -> bool {
        self.incomplete.contains(id)
    }

    pub(crate) fn has_lost_parts(&self, id: &str) -> bool {
        self.lost.contains(id)
    }
}

/// Runs a check script within this limit, with the rights that suit it.
pub type RunCheck<'a> = dyn Fn(&str, Duration) -> io::Result<CommandOutput> + 'a;

impl Modification {
    /// Its state now, or `None` without a check. For the application, which can
    /// also run the checks that need root.
    pub fn verify(&self, run: &RunCheck) -> Option<State> {
        let state = self.verify_alone(run)?;
        Some(look_for_parts(state, self.check_parts.as_deref(), run))
    }

    /// The same for its uninstallation: what is only incomplete is there too, like what its commands
    /// erase, even if nothing else recognises it any more, and like another form of it that they
    /// remove. Its missing parts do not matter.
    pub fn verify_presence(&self, run: &RunCheck) -> Option<State> {
        let mut state = self.verify_alone(run)?;
        if let (State::ToDo, Some(script)) = (&state, &self.check_in_place) {
            state = interpret(run(script, LIMIT), false);
        }
        if let (State::ToDo, Some(uninstall)) = (&state, &self.uninstall) {
            state = remains(uninstall, run);
        }
        if let (State::ToDo, Some(uninstall)) = (&state, &self.uninstall) {
            state = other_form(uninstall, run);
        }
        Some(state)
    }

    /// What its `check` alone answers.
    fn verify_alone(&self, run: &RunCheck) -> Option<State> {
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

/// [`State::Done`] if one of the other forms that these commands remove is there. Without the answer
/// of one of them, nothing is known: they would remove them all.
fn other_form(uninstall: &Uninstall, run: &RunCheck) -> State {
    let forms = uninstall.other_forms.iter();
    let mut state = State::ToDo;
    for form in forms.map(|check| interpret(run(check, LIMIT), false)) {
        match form {
            State::ToDo => {}
            State::Undetermined { .. } => return form,
            _ => state = form,
        }
    }
    state
}

/// What a check needs to give its answer.
struct Check<'a> {
    id: &'a str,
    /// Without it, the modification is to do.
    script: Option<&'a str>,
    needs_root: bool,
    without_root: Option<&'a str>,
    reports_updates: bool,
    parts: Option<&'a str>,
    lost: Option<&'a str>,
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
            parts: modification.check_parts.as_deref(),
            lost: modification.check_lost.as_deref(),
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
            parts: None,
            lost: None,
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
    has_lost_parts: bool,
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
        .filter(|m| is_relevant(m, catalogue, analysis) || is_apart(m, catalogue, analysis))
        .map(Check::from);
    let leftovers = catalogue.leftovers.iter().map(Check::from);
    let queue = Mutex::new(relevant.chain(leftovers));
    let next = || queue.lock().ok()?.next();
    let run = |script: &str, limit| machine.run(script, limit);
    let work = || -> Vec<_> {
        std::iter::from_fn(next)
            .map(|check| check.look(&run, false))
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
        .counting_other_forms(&catalogue.leftovers)
        .set_apart(|id| is_one_apart(id, catalogue, analysis))
}

/// The decision about the driver has to know which one is there, also where none can come for sure:
/// the card is in no list, for example.
pub(crate) fn is_apart(
    modification: &Modification,
    catalogue: &Catalogue,
    analysis: &Analysis,
) -> bool {
    modification.role.is_some()
        && is_driver(modification)
        && may_have_its_hardware(modification, analysis)
        && !is_relevant(modification, catalogue, analysis)
}

fn is_one_apart(id: &str, catalogue: &Catalogue, analysis: &Analysis) -> bool {
    let mut modifications = catalogue.modifications.iter();
    modifications.any(|m| m.id == id && is_apart(m, catalogue, analysis))
}

/// The same for the entries of the decision only, in turn, for the root helper: root also answers the
/// checks that need it, and what it left for everyone is never read.
pub(crate) fn check_states_as_root(
    catalogue: &Catalogue,
    analysis: &Analysis,
    run: &RunCheck,
) -> States {
    let modifications = catalogue.modifications.iter().filter(|m| {
        let is_looked_for = is_relevant(m, catalogue, analysis) || is_apart(m, catalogue, analysis);
        m.role.is_some() && is_looked_for
    });
    let leftovers = catalogue.leftovers.iter().filter(|l| l.role.is_some());
    let checks = modifications.map(Check::from);
    let checks = checks.chain(leftovers.map(Check::from));
    let states: States = checks.map(|check| check.look(run, true)).collect();
    states.set_apart(|id| is_one_apart(id, catalogue, analysis))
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
                has_lost_parts,
                older_kernel,
            } = checked;
            if has_lost_parts {
                states.lost.insert(id.clone());
            }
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
    /// All that the entry has to ask.
    fn look(&self, run: &RunCheck, is_root: bool) -> Checked {
        let ask = |script| interpret(run(script, LIMIT), false);
        let state = self.state(run, is_root);
        let in_place = self.in_place.filter(|_| state == State::ToDo);
        let is_incomplete = in_place.is_some_and(|script| ask(script) == State::Done);
        let is_there = state.is_applied() || is_incomplete;
        let lost = self.lost;
        let lost = lost.filter(|_| matches!(state, State::PartsMissing { .. }));
        let signer = self.signer.filter(|_| is_there);
        let signer = signer.map(|script| match ask(script) {
            State::Done => Signer::Accepted,
            State::ToDo => Signer::Another,
            _ => Signer::Undetermined,
        });
        let older_kernel = self.older_kernel.filter(|_| !is_there);
        let older_kernel = older_kernel.and_then(|script| OlderKernel::read(run(script, LIMIT)));
        Checked {
            id: self.id.to_owned(),
            state,
            signer,
            is_incomplete,
            has_lost_parts: lost.is_some_and(|script| ask(script) == State::Done),
            older_kernel,
        }
    }

    fn state(&self, run: &RunCheck, is_root: bool) -> State {
        let Some(script) = self.script else {
            return State::ToDo;
        };
        if self.needs_root && !is_root {
            return ask_without_root(self.without_root, run);
        }
        let state = interpret(run(script, LIMIT), self.reports_updates);
        look_for_parts(state, self.parts, run)
    }
}

/// The same state, unless what is applied lacks some of its parts, or nothing tells whether it does.
fn look_for_parts(state: State, script: Option<&str>, run: &RunCheck) -> State {
    let Some(script) = script.filter(|_| state == State::Done) else {
        return state;
    };
    match printed(script, LIMIT, run) {
        Ok(parts) => {
            let parts: Vec<_> = parts.lines().map(str::to_owned).collect();
            if parts.is_empty() {
                state
            } else {
                State::PartsMissing { parts }
            }
        }
        Err(reason) => State::Undetermined { reason },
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

/// What this script prints. Unlike a check, it has no other answer.
pub(crate) fn printed(
    script: &str,
    limit: Duration,
    run: &RunCheck,
) -> Result<String, UndeterminedReason> {
    let mut printed = String::new();
    let result = run(script, limit).inspect(|output| printed.clone_from(&output.stdout));
    match interpret(result, false) {
        State::Done => Ok(printed),
        State::Undetermined { reason } => Err(reason),
        State::ToDo | State::UpdateAvailable | State::PartsMissing { .. } => {
            Err(UndeterminedReason::CheckNotRun)
        }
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
