//! The preliminaries: all that comes between "Apply" and the first command, one step at a time. How
//! to add a step: docs/architecture.md.

use std::mem;

use pixodrome_engine::{Choices, Machine, Plan, Warning};

use super::background_build::{
    AfterFailedBuild, BuildBeforeRestart, BuildEnd, BuildInProgress, FailedBuild, UpdateRestart,
};
use super::search::{SearchInProgress, is_recent, is_worth_telling};
use super::{
    Answers, CodeBeforeUpdates, RestartReason, RestartRequest, ScheduledUpdate,
    UnfinishedBeforeUpdates, UpdatesNext, still_needs_root,
};
use crate::update::held::HeldBack;
use crate::update::last::{LastUpdate, last_update};
use crate::update::scheduled::Scheduled;
use crate::{
    FirmwareUpdate, GivenFiles, SystemUpdates, UnknownUpdates, UpdateSearch, changed_since_start,
    firmware_updates,
};

/// What the preliminaries start from, once the user has chosen "Apply".
#[derive(Debug, Clone, Copy)]
pub struct PreliminaryInputs<'a> {
    pub plan: &'a Plan<'a>,
    /// Those that the plan follows.
    pub choices: &'a Choices,
    /// What the user expects after this plan, by identifier, to resume too: what only comes once
    /// Secure Boot is on. Often empty.
    pub later: &'a [String],
    /// Whether this plan only prepares the computer for Secure Boot, off for now.
    pub before_secure_boot: bool,
    /// Whether someone can answer. Without anyone, the steps are only told: nothing is waited for,
    /// saved nor restarted.
    pub is_attended: bool,
}

/// What comes next, in facts: the interface has its own sentences. A closed list: an interface that
/// does not show one of them does not compile, so **its `match` has no `_`**.
///
/// The steps that wait for an answer name the function that receives it. Without an answer, it is
/// no. The others are only to show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PreliminaryStep {
    /// The kernel in use does not have the module of the NVIDIA driver, and this plan does not
    /// repair it: nothing may be applied. [`Warning::DriverModuleMissing`] says what to do.
    NothingAllowed,
    /// This plan repairs the NVIDIA driver, which comes before any update, and cancels this one.
    /// To say before the question about the application, which accepts it.
    RepairCancels(ScheduledUpdate),
    /// The updates of the firmware that wait. Only to announce: Pixodrome never installs them. Not
    /// given without any, which does not prove that there is none.
    FirmwareUpdates(Vec<FirmwareUpdate>),
    /// This update would restart the computer, but an earlier application left unfinished what the
    /// next start needs. Nothing comes next.
    Unfinished {
        unfinished: UnfinishedBeforeUpdates,
        scheduled: ScheduledUpdate,
    },
    /// This update comes first, and stays as it is: nothing is applied before it.
    ScheduledUpdate(ScheduledUpdate),
    /// The NVIDIA driver may not be ready for this restart. [`BuildBeforeRestart::InProgress`]: to
    /// propose to wait, then [`Preliminaries::waited`].
    Build {
        build: BuildBeforeRestart,
        restart: UpdateRestart,
    },
    /// What the restart for this update needs. With a code: to show, to ask about, then
    /// [`Preliminaries::answer`]. Without anyone to answer, what to know to restart without
    /// Pixodrome.
    ScheduledRestart {
        scheduled: ScheduledUpdate,
        code: Option<CodeBeforeUpdates>,
        /// The driver is still being built: to restart only after that. Only without anyone to
        /// answer.
        is_building: bool,
    },
    /// To show, to propose, then to send after a yes: [`RestartRequest::send`]. The choices are
    /// already saved, whatever the answer is. Nothing comes next, even without the restart.
    Restart(RestartRequest),
    /// The user has just agreed to this one: to show, then to send, without another question. The
    /// choices were saved after that yes. Nothing comes next, even if it does not take place.
    AgreedRestart(RestartRequest),
    /// The system must be up to date. To run with [`SearchInProgress::run`], which may take a few
    /// minutes, then [`Preliminaries::searched`]. Each attempt has its own search.
    Search(SearchInProgress),
    /// The search has ended. What it found comes next.
    Searched {
        /// What became of the last preliminary update, if it still says something. Only once.
        last: Option<LastUpdate>,
        /// The repositories that did not answer, apart from those of Fedora: what comes from them
        /// may not be up to date. This prevents nothing. Often empty.
        unreachable: Vec<String>,
    },
    /// The system is up to date, apart from what waits for the NVIDIA driver. This prevents nothing.
    HeldBack {
        held: HeldBack,
        /// Whether every repository answered: otherwise, others may have updates too.
        all_answered: bool,
    },
    /// The system is up to date, but not what runs: these packages changed since the computer
    /// started.
    ChangedPackages {
        names: Vec<String>,
        /// It is better to restart before applying anything. To propose it, then
        /// [`Preliminaries::answer`] with [`Answers::restart`]: without a yes, the application goes
        /// on. `false` if the NVIDIA driver is not ready for it: nothing to propose.
        is_restart_advised: bool,
    },
    /// Other system updates came out, but the last ones are less than 24 hours old: enough to go on.
    UpdatesCanWait,
    /// Nobody knows whether system updates wait: never to tell as "up to date".
    UnknownUpdates {
        cause: UnknownUpdates,
        /// The last ones are less than 24 hours old: enough to go on. Otherwise, nothing can be
        /// applied. To propose to try again, then [`Preliminaries::search_again`].
        can_wait: bool,
    },
    /// System updates come before this plan. Until the preliminaries install them themselves
    /// (docs/feuille-de-route.md), the interface does, with the questions that come before.
    UpdatesToInstall,
    /// Nothing else of this list comes before the application.
    Ready,
    /// The application does not start, and nothing was applied. The steps before said why, or the
    /// user did not say yes.
    Stopped,
}

/// The preliminaries of one attempt. The interface leads: [`Self::next_step`], to show, the answer
/// if the step waits for one, then the next one, until [`PreliminaryStep::Ready`] or
/// [`PreliminaryStep::Stopped`]. To go back to the choices, or to close the window, is to drop it:
/// nothing is applied nor restarted. The next "Apply" makes another one.
pub struct Preliminaries<'a> {
    machine: &'a dyn Machine,
    inputs: PreliminaryInputs<'a>,
    stage: Stage,
    /// Until it is told.
    last: Option<LastUpdate>,
    /// Whether the last updates are less than 24 hours old.
    is_recent: bool,
}

/// What [`Preliminaries::next_step`] starts from. An answer changes it.
#[derive(Debug)]
enum Stage {
    Start,
    /// Nothing but the updates can come before this plan.
    BeforeUpdates,
    /// The user knows that this update comes first.
    Scheduled(ScheduledUpdate),
    /// Until [`Preliminaries::waited`].
    Building(RestartFor),
    /// The driver does not prevent the restart.
    Built(RestartFor),
    /// It does, but not the application.
    NotBuilt(RestartFor),
    /// Until [`Preliminaries::answer`].
    Code {
        scheduled: ScheduledUpdate,
        code: Option<CodeBeforeUpdates>,
        answers: Answers,
    },
    /// Until [`Preliminaries::searched`].
    Searching(SearchInProgress),
    Found(UpdateSearch),
    /// The user knows what did not answer.
    Searched {
        updates: SystemUpdates,
        all_answered: bool,
    },
    /// Until [`Preliminaries::search_again`].
    Unknown,
    SearchAgain,
    UpToDate,
    /// The application goes on, unless [`Preliminaries::answer`] says to restart.
    RestartAdvised(Answers),
    Ready,
    Stopped,
}

/// What a restart would put into use.
#[derive(Debug)]
enum RestartFor {
    Scheduled(ScheduledUpdate),
    ChangedPackages(Vec<String>),
}

impl RestartFor {
    fn restart(&self) -> UpdateRestart {
        match self {
            Self::Scheduled(_) => UpdateRestart::Scheduled,
            Self::ChangedPackages(_) => UpdateRestart::ChangedPackages,
        }
    }
}

/// Whether only the repair of the NVIDIA driver may be applied. It then comes before the system
/// updates, which could bring another kernel without the module.
pub fn only_repairs_driver(plan: &Plan) -> bool {
    let first = plan.warnings.first();
    matches!(first, Some(Warning::DriverModuleMissing { .. }))
}

fn search() -> (PreliminaryStep, Stage) {
    let search = SearchInProgress::new();
    let stage = Stage::Searching(search.clone());
    (PreliminaryStep::Search(search), stage)
}

fn after_failed_build(failed: &FailedBuild, purpose: RestartFor) -> Stage {
    match failed.next {
        AfterFailedBuild::Restart => Stage::Built(purpose),
        AfterFailedBuild::WithoutRestart => Stage::NotBuilt(purpose),
        AfterFailedBuild::RunAgain => Stage::Stopped,
    }
}

impl<'a> Preliminaries<'a> {
    pub fn new(machine: &'a dyn Machine, inputs: PreliminaryInputs<'a>) -> Self {
        Self {
            machine,
            inputs,
            stage: Stage::Start,
            last: None,
            is_recent: false,
        }
    }

    /// Whether the updates come before this plan: not before the repair of the driver, nor before
    /// what needs no root.
    fn needs_system_updates(&self) -> bool {
        let plan = self.inputs.plan;
        // The files are only asked for once the updates are there, but without anyone, none is
        // ever given.
        let needs_root = if self.inputs.is_attended {
            plan.needs_root()
        } else {
            still_needs_root(plan, &GivenFiles::for_plan(plan))
        };
        needs_root && !only_repairs_driver(plan)
    }

    /// What comes next. Without the answer that the last step waits for, it is no. After the last
    /// step, always the same one.
    ///
    /// **To call only to show it**: for [`PreliminaryStep::Restart`] and
    /// [`PreliminaryStep::AgreedRestart`], this saves the choices. It may take some seconds: a window
    /// calls it from a thread of its own.
    pub fn next_step(&mut self) -> PreliminaryStep {
        let (step, stage) = match mem::replace(&mut self.stage, Stage::Stopped) {
            Stage::Start => self.start(),
            Stage::BeforeUpdates => self.before_updates(),
            Stage::Scheduled(scheduled) => self.before_restart(RestartFor::Scheduled(scheduled)),
            Stage::Building(purpose) if !self.inputs.is_attended => {
                self.restart_step(purpose, false)
            }
            Stage::Built(purpose) => self.restart_step(purpose, true),
            Stage::NotBuilt(purpose) => self.restart_step(purpose, false),
            Stage::Code {
                scheduled,
                code,
                answers,
            } if self.inputs.is_attended => {
                let next = code.map_or(UpdatesNext::Updates, |code| code.next(answers));
                match next {
                    UpdatesNext::Updates => self.restart(scheduled),
                    UpdatesNext::ApplyFirst
                    | UpdatesNext::CancelScheduled
                    | UpdatesNext::OnceInFront
                    | UpdatesNext::FollowAdvice => (PreliminaryStep::Stopped, Stage::Stopped),
                }
            }
            Stage::Found(found) => self.found(found),
            Stage::Searched {
                updates,
                all_answered,
            } => self.after_search(updates, all_answered),
            Stage::SearchAgain => search(),
            Stage::UpToDate => self.up_to_date(),
            Stage::RestartAdvised(Answers { restart: true, .. }) if self.inputs.is_attended => {
                // Only now: without this restart, the application goes on.
                let request = self.restart_request(RestartReason::ChangedPackages);
                (PreliminaryStep::AgreedRestart(request), Stage::Stopped)
            }
            Stage::RestartAdvised(_) => (PreliminaryStep::Ready, Stage::Ready),
            Stage::Ready => (PreliminaryStep::Ready, Stage::Ready),
            Stage::Building(_)
            | Stage::Code { .. }
            | Stage::Searching(_)
            | Stage::Unknown
            | Stage::Stopped => (PreliminaryStep::Stopped, Stage::Stopped),
        };
        self.stage = stage;
        step
    }

    /// The build of [`PreliminaryStep::Build`], once [`BuildInProgress::wait`] has told how it
    /// ended. If it has not, this changes nothing: no restart comes next.
    pub fn waited(&mut self, build: BuildInProgress) {
        let Some(ended) = build.ended() else { return };
        self.stage = match mem::replace(&mut self.stage, Stage::Stopped) {
            Stage::Building(purpose) => match ended {
                BuildEnd::Ready => Stage::Built(purpose),
                BuildEnd::Failed(failed) => after_failed_build(failed, purpose),
                BuildEnd::Unfinished => Stage::Stopped,
            },
            other => other,
        };
    }

    /// The answers about the code of [`PreliminaryStep::ScheduledRestart`]. To say why no restart
    /// follows: [`CodeBeforeUpdates::next`], with the same ones. Or the one about the restart of
    /// [`PreliminaryStep::ChangedPackages`].
    pub fn answer(&mut self, given: Answers) {
        if let Stage::Code { answers, .. } | Stage::RestartAdvised(answers) = &mut self.stage {
            *answers = given;
        }
    }

    /// The search of [`PreliminaryStep::Search`], once [`SearchInProgress::run`] has returned. Without
    /// that, or with the search of an earlier attempt, this changes nothing: nothing is applied.
    pub fn searched(&mut self, search: SearchInProgress) {
        if let Stage::Searching(asked) = &self.stage
            && let Some(found) = asked.found(search)
        {
            self.stage = Stage::Found(found);
        }
    }

    /// After [`PreliminaryStep::UnknownUpdates`], if the user wants to: another search comes next.
    pub fn search_again(&mut self) {
        if let Stage::Unknown = self.stage
            && self.inputs.is_attended
        {
            self.stage = Stage::SearchAgain;
        }
    }

    fn start(&mut self) -> (PreliminaryStep, Stage) {
        if only_repairs_driver(self.inputs.plan) {
            if self.inputs.plan.ids_to_run().is_empty() {
                return (PreliminaryStep::NothingAllowed, Stage::Stopped);
            }
            return match ScheduledUpdate::now(self.machine) {
                None => (PreliminaryStep::Ready, Stage::Ready),
                Some(scheduled) => {
                    // Nobody accepts to lose it.
                    let stage = if self.inputs.is_attended {
                        Stage::Ready
                    } else {
                        Stage::Stopped
                    };
                    (PreliminaryStep::RepairCancels(scheduled), stage)
                }
            };
        }
        if !self.needs_system_updates() {
            return (PreliminaryStep::Ready, Stage::Ready);
        }
        let firmware = firmware_updates(self.machine);
        if firmware.is_empty() {
            self.before_updates()
        } else {
            let step = PreliminaryStep::FirmwareUpdates(firmware);
            (step, Stage::BeforeUpdates)
        }
    }

    fn before_updates(&mut self) -> (PreliminaryStep, Stage) {
        match ScheduledUpdate::now(self.machine) {
            // The preliminary update replaces the first one.
            None | Some(ScheduledUpdate::OfOther(Scheduled::Updates)) => {
                self.last = last_update(self.machine);
                self.is_recent = is_recent(self.last.as_ref());
                search()
            }
            Some(scheduled) => self.scheduled(scheduled),
        }
    }

    fn found(&mut self, found: UpdateSearch) -> (PreliminaryStep, Stage) {
        let UpdateSearch {
            updates,
            unreachable,
        } = found;
        let last = self.last.take();
        let last = last.filter(|last| is_worth_telling(last, &updates));
        let all_answered = unreachable.is_empty();
        let stage = Stage::Searched {
            updates,
            all_answered,
        };
        (PreliminaryStep::Searched { last, unreachable }, stage)
    }

    fn after_search(&self, updates: SystemUpdates, all_answered: bool) -> (PreliminaryStep, Stage) {
        let can_start = match updates {
            SystemUpdates::None | SystemUpdates::HeldBack(_) => true,
            SystemUpdates::Available | SystemUpdates::Unknown(_) => self.is_recent,
        };
        // No preliminary update replaces it then.
        if can_start && let Some(scheduled) = ScheduledUpdate::now(self.machine) {
            return self.scheduled(scheduled);
        }
        match updates {
            SystemUpdates::None => self.up_to_date(),
            SystemUpdates::HeldBack(held) => {
                let step = PreliminaryStep::HeldBack { held, all_answered };
                (step, Stage::UpToDate)
            }
            SystemUpdates::Available if can_start => {
                (PreliminaryStep::UpdatesCanWait, Stage::Ready)
            }
            SystemUpdates::Available => (PreliminaryStep::UpdatesToInstall, Stage::Stopped),
            SystemUpdates::Unknown(cause) => {
                let can_wait = can_start;
                let step = PreliminaryStep::UnknownUpdates { cause, can_wait };
                let stage = if can_wait {
                    Stage::Ready
                } else {
                    Stage::Unknown
                };
                (step, stage)
            }
        }
    }

    fn scheduled(&self, scheduled: ScheduledUpdate) -> (PreliminaryStep, Stage) {
        let kind = Some(scheduled.kind());
        // The plan never comes first then: root would refuse it.
        match UnfinishedBeforeUpdates::with_scheduled(self.inputs.plan, kind) {
            Some(unfinished) => (
                PreliminaryStep::Unfinished {
                    unfinished,
                    scheduled,
                },
                Stage::Stopped,
            ),
            None => (
                PreliminaryStep::ScheduledUpdate(scheduled),
                Stage::Scheduled(scheduled),
            ),
        }
    }

    /// The system is up to date, but perhaps not what runs now.
    fn up_to_date(&self) -> (PreliminaryStep, Stage) {
        // The plan already recalls the restart that an application waits for.
        let mut warnings = self.inputs.plan.warnings.iter();
        if !warnings.any(|warning| matches!(warning, Warning::RestartExpected(_))) {
            let names = changed_since_start(self.machine);
            if !names.is_empty() {
                return self.before_restart(RestartFor::ChangedPackages(names));
            }
        }
        (PreliminaryStep::Ready, Stage::Ready)
    }

    fn before_restart(&self, purpose: RestartFor) -> (PreliminaryStep, Stage) {
        let restart = purpose.restart();
        match BuildBeforeRestart::new(self.machine, self.inputs.plan, restart) {
            None => self.restart_step(purpose, true),
            Some(build) => {
                let stage = match &build {
                    BuildBeforeRestart::InProgress(_) => Stage::Building(purpose),
                    BuildBeforeRestart::Failed(failed) => after_failed_build(failed, purpose),
                };
                (PreliminaryStep::Build { build, restart }, stage)
            }
        }
    }

    /// What to say of this restart. `is_driver_ready`: the driver does not prevent it.
    fn restart_step(&self, purpose: RestartFor, is_driver_ready: bool) -> (PreliminaryStep, Stage) {
        match purpose {
            RestartFor::Scheduled(scheduled) => self.scheduled_restart(scheduled, !is_driver_ready),
            RestartFor::ChangedPackages(names) => {
                let step = PreliminaryStep::ChangedPackages {
                    names,
                    is_restart_advised: is_driver_ready,
                };
                let stage = if is_driver_ready {
                    Stage::RestartAdvised(Answers::default())
                } else {
                    Stage::Ready
                };
                (step, stage)
            }
        }
    }

    fn scheduled_restart(
        &self,
        scheduled: ScheduledUpdate,
        is_building: bool,
    ) -> (PreliminaryStep, Stage) {
        let PreliminaryInputs {
            plan,
            before_secure_boot,
            ..
        } = self.inputs;
        let code = CodeBeforeUpdates::new(self.machine, plan, before_secure_boot);
        let stage = Stage::Code {
            scheduled,
            code: code.clone(),
            answers: Answers::default(),
        };
        let step = PreliminaryStep::ScheduledRestart {
            scheduled,
            code,
            is_building,
        };
        (step, stage)
    }

    /// This update comes first, even if the user restarts later: the choices are saved now.
    fn restart(&self, scheduled: ScheduledUpdate) -> (PreliminaryStep, Stage) {
        let is_ours = scheduled == ScheduledUpdate::Ours;
        let request = self.restart_request(RestartReason::ScheduledUpdate { is_ours });
        (PreliminaryStep::Restart(request), Stage::Stopped)
    }

    /// Saves the choices.
    fn restart_request(&self, reason: RestartReason) -> RestartRequest {
        let PreliminaryInputs {
            plan,
            choices,
            later,
            ..
        } = self.inputs;
        let ids = plan.ids_to_run().into_iter().map(str::to_owned);
        let remaining = ids.chain(later.iter().cloned()).collect();
        RestartRequest::new(self.machine, reason, choices, remaining)
    }
}
