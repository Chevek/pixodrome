//! The preliminaries: all that comes between "Apply" and the first command, one step at a time. How
//! to add a step: docs/architecture.md.

use std::mem;

use pixodrome_engine::{Choices, Machine, Plan, Warning};

use super::background_build::{
    AfterFailedBuild, BuildBeforeRestart, BuildEnd, BuildInProgress, FailedBuild, UpdateRestart,
};
use super::search::{SearchInProgress, is_recent, is_worth_telling};
use super::updates_first::{
    AfterPreparation, NeedsInProgress, Prepared, UpdateAgreement, UpdatePreparation,
};
use super::{
    Answers, CodeBeforeUpdates, RestartReason, RestartRequest, ScheduledUpdate,
    UnfinishedBeforeUpdates, UpdatesNext, still_needs_root,
};
use crate::update::conditions::{UpdateNeeds, is_metered};
use crate::update::flatpaks::are_installed;
use crate::update::held::HeldBack;
use crate::update::last::{LastUpdate, last_update};
use crate::update::scheduled::{Scheduled, downloaded_version};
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
    /// Updates would restart the computer, but an earlier application left unfinished what the next
    /// start needs. With [`UnfinishedBeforeUpdates::ApplyFirst`], this plan comes before them, if
    /// someone can answer. Otherwise, nothing comes next.
    Unfinished {
        unfinished: UnfinishedBeforeUpdates,
        /// The update that is already scheduled and would come first. `None` for those to install.
        scheduled: Option<ScheduledUpdate>,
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
    /// System updates come before this plan. To install with the steps that follow, if someone can
    /// answer. Otherwise, these only say what to know to install them without Pixodrome.
    UpdatesFirst,
    /// A request of an earlier application waits for the MOK screen, which the restart for these
    /// updates may bring. To show, to ask about before anything is downloaded, then
    /// [`Preliminaries::answer`]. [`CodeBeforeUpdates::next`] says what comes, with the same answers:
    /// perhaps this plan, without the updates, but never if something is asked and not answered.
    CodeBeforeUpdates(CodeBeforeUpdates),
    /// What the updates take. To run with [`NeedsInProgress::run`], which may take a few minutes,
    /// then [`Preliminaries::calculated`].
    CalculateNeeds {
        needs: NeedsInProgress,
        /// The packages of this version of Fedora are downloaded, but not scheduled: the updates
        /// take their place. To say before the agreement.
        replaced_fedora: Option<String>,
    },
    /// The updates do not fit there: nothing can be downloaded, and nothing comes next. Never
    /// without a shortage.
    NotEnoughSpace(UpdateNeeds),
    /// To propose to install the updates, then [`Preliminaries::agree`].
    ProposedUpdates {
        /// What is to be downloaded, in bytes. 0 if DNF finds nothing that it can install. `None`:
        /// nobody knows, nor whether there is enough space.
        download: Option<u64>,
        /// The Flatpaks are updated too, without waiting for the restart. The size of their updates
        /// is not known.
        updates_flatpaks: bool,
        /// The download needs a second agreement: [`UpdateAgreement::on_metered`].
        is_metered: bool,
    },
    /// The user has agreed: to run with [`UpdatePreparation::run`], then
    /// [`Preliminaries::prepared`].
    PrepareUpdates {
        preparation: UpdatePreparation,
        /// The user said to be in front of the computer at the restart, for the MOK screen: to
        /// recall with the last question, as the preparation takes a while.
        needs_presence: bool,
    },
    /// Nothing else of this list comes before the application. Flatpaks may already have changed:
    /// [`Preliminaries::may_have_changed_flatpaks`].
    Ready,
    /// The application does not start, and nothing was applied. The steps before said why, or the
    /// user did not say yes. The same for the Flatpaks.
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
    may_have_changed_flatpaks: bool,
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
    /// The user knows that the updates to install come first.
    UpdatesFirst,
    /// The same, until [`Preliminaries::answer`] if something is asked.
    CodeBeforeUpdates {
        code: CodeBeforeUpdates,
        answers: Option<Answers>,
    },
    /// Until [`Preliminaries::calculated`].
    Calculating {
        needs: NeedsInProgress,
        needs_presence: bool,
    },
    Calculated {
        needs: Option<UpdateNeeds>,
        needs_presence: bool,
    },
    /// Until [`Preliminaries::agree`].
    Agreement {
        is_metered: bool,
        given: UpdateAgreement,
        needs_presence: bool,
    },
    /// Until [`Preliminaries::prepared`].
    Preparing(UpdatePreparation),
    Prepared(AfterPreparation),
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
    UpdatesToInstall,
    Scheduled(ScheduledUpdate),
    ChangedPackages(Vec<String>),
}

impl RestartFor {
    fn restart(&self) -> UpdateRestart {
        match self {
            Self::UpdatesToInstall => UpdateRestart::ToInstall,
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
            may_have_changed_flatpaks: false,
        }
    }

    /// Whether the preliminary update may have changed Flatpaks, even if nothing else did: never to
    /// say then that nothing was changed, now or if the application does not start.
    pub fn may_have_changed_flatpaks(&self) -> bool {
        self.may_have_changed_flatpaks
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
            Stage::UpdatesFirst => self.before_restart(RestartFor::UpdatesToInstall),
            Stage::CodeBeforeUpdates { code, answers } if self.inputs.is_attended => {
                self.after_code(&code, answers)
            }
            Stage::Calculated {
                needs,
                needs_presence,
            } => self.propose_updates(needs, needs_presence),
            Stage::Agreement {
                is_metered,
                given,
                needs_presence,
            } if given.is_enough(is_metered) => self.prepare_updates(needs_presence),
            Stage::Prepared(AfterPreparation::Restart) => {
                // Only now: a cancelled update leaves nothing to resume.
                let request = self.restart_request(RestartReason::PreparedUpdates);
                (PreliminaryStep::AgreedRestart(request), Stage::Stopped)
            }
            Stage::Prepared(AfterPreparation::GoOn) => (PreliminaryStep::Ready, Stage::Ready),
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
            | Stage::CodeBeforeUpdates { .. }
            | Stage::Calculating { .. }
            | Stage::Agreement { .. }
            | Stage::Preparing(_)
            | Stage::Prepared(AfterPreparation::Stop)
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

    /// The answers about the code of [`PreliminaryStep::ScheduledRestart`] or of
    /// [`PreliminaryStep::CodeBeforeUpdates`]. To say why no update follows:
    /// [`CodeBeforeUpdates::next`], with the same ones. Or the one about the restart of
    /// [`PreliminaryStep::ChangedPackages`].
    pub fn answer(&mut self, given: Answers) {
        match &mut self.stage {
            Stage::Code { answers, .. } | Stage::RestartAdvised(answers) => *answers = given,
            Stage::CodeBeforeUpdates { answers, .. } => *answers = Some(given),
            _ => {}
        }
    }

    /// What the updates of [`PreliminaryStep::CalculateNeeds`] take, once [`NeedsInProgress::run`] has
    /// returned. Without that, or with those of an earlier attempt, this changes nothing: no update
    /// is proposed, and nothing is applied.
    pub fn calculated(&mut self, given: NeedsInProgress) {
        if let Stage::Calculating {
            needs: asked,
            needs_presence,
        } = &self.stage
            && let Some(needs) = asked.task.result_of(given.task)
        {
            self.stage = Stage::Calculated {
                needs,
                needs_presence: *needs_presence,
            };
        }
    }

    /// The agreement of the user for [`PreliminaryStep::ProposedUpdates`].
    pub fn agree(&mut self, agreement: UpdateAgreement) {
        if let Stage::Agreement { given, .. } = &mut self.stage {
            *given = agreement;
        }
    }

    /// The preparation of [`PreliminaryStep::PrepareUpdates`], once [`UpdatePreparation::run`] has
    /// returned. Without that, or with the one of an earlier attempt, this changes nothing: neither
    /// a restart nor the application comes next.
    pub fn prepared(&mut self, preparation: UpdatePreparation) {
        if let Stage::Preparing(asked) = &self.stage
            && let Some(prepared) = asked.task.result_of(preparation.task)
        {
            let Prepared {
                next,
                may_have_changed_flatpaks,
            } = prepared;
            self.may_have_changed_flatpaks = may_have_changed_flatpaks;
            self.stage = Stage::Prepared(next);
        }
    }

    /// The search of [`PreliminaryStep::Search`], once [`SearchInProgress::run`] has returned. Without
    /// that, or with the search of an earlier attempt, this changes nothing: nothing is applied.
    pub fn searched(&mut self, search: SearchInProgress) {
        if let Stage::Searching(asked) = &self.stage
            && let Some(found) = asked.task.result_of(search.task)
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
            SystemUpdates::Available => self.updates_first(),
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
                    scheduled: Some(scheduled),
                },
                Stage::Stopped,
            ),
            None => (
                PreliminaryStep::ScheduledUpdate(scheduled),
                Stage::Scheduled(scheduled),
            ),
        }
    }

    /// Before anything is downloaded.
    fn updates_first(&self) -> (PreliminaryStep, Stage) {
        let Some(unfinished) = UnfinishedBeforeUpdates::new(self.machine, self.inputs.plan) else {
            return (PreliminaryStep::UpdatesFirst, Stage::UpdatesFirst);
        };
        // Without anyone, nobody accepts this other order.
        let comes_first = matches!(unfinished, UnfinishedBeforeUpdates::ApplyFirst { .. })
            && self.inputs.is_attended;
        let stage = if comes_first {
            Stage::Ready
        } else {
            Stage::Stopped
        };
        let scheduled = None;
        let step = PreliminaryStep::Unfinished {
            unfinished,
            scheduled,
        };
        (step, stage)
    }

    fn code_before_updates(&self) -> (PreliminaryStep, Stage) {
        match self.code() {
            Some(code) => {
                let step = PreliminaryStep::CodeBeforeUpdates(code.clone());
                let answers = None;
                (step, Stage::CodeBeforeUpdates { code, answers })
            }
            None if self.inputs.is_attended => self.calculate(false),
            None => (PreliminaryStep::Stopped, Stage::Stopped),
        }
    }

    fn after_code(
        &self,
        code: &CodeBeforeUpdates,
        answers: Option<Answers>,
    ) -> (PreliminaryStep, Stage) {
        // "No" can lead to apply this plan first: only if the user said it.
        if answers.is_none() && code.advice.holds_restart() {
            return (PreliminaryStep::Stopped, Stage::Stopped);
        }
        match code.next(answers.unwrap_or_default()) {
            UpdatesNext::Updates => self.calculate(code.needs_presence),
            UpdatesNext::ApplyFirst => (PreliminaryStep::Ready, Stage::Ready),
            UpdatesNext::CancelScheduled | UpdatesNext::OnceInFront | UpdatesNext::FollowAdvice => {
                (PreliminaryStep::Stopped, Stage::Stopped)
            }
        }
    }

    fn calculate(&self, needs_presence: bool) -> (PreliminaryStep, Stage) {
        let needs = NeedsInProgress::new();
        let step = PreliminaryStep::CalculateNeeds {
            needs: needs.clone(),
            replaced_fedora: downloaded_version(self.machine),
        };
        let stage = Stage::Calculating {
            needs,
            needs_presence,
        };
        (step, stage)
    }

    fn propose_updates(
        &self,
        needs: Option<UpdateNeeds>,
        needs_presence: bool,
    ) -> (PreliminaryStep, Stage) {
        let download = match needs {
            Some(needs) if !needs.shortages.is_empty() => {
                return (PreliminaryStep::NotEnoughSpace(needs), Stage::Stopped);
            }
            needs => needs.map(|needs| needs.download),
        };
        let is_metered = is_metered(self.machine);
        let step = PreliminaryStep::ProposedUpdates {
            download,
            updates_flatpaks: are_installed(self.machine),
            is_metered,
        };
        let stage = Stage::Agreement {
            is_metered,
            given: UpdateAgreement::default(),
            needs_presence,
        };
        (step, stage)
    }

    fn prepare_updates(&mut self, needs_presence: bool) -> (PreliminaryStep, Stage) {
        // Until its end is known.
        self.may_have_changed_flatpaks = true;
        let preparation = UpdatePreparation::new();
        let step = PreliminaryStep::PrepareUpdates {
            preparation: preparation.clone(),
            needs_presence,
        };
        (step, Stage::Preparing(preparation))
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
            // Without anyone to wait for the build, the same.
            RestartFor::UpdatesToInstall => self.code_before_updates(),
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
        let code = self.code();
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

    /// The one that waits for the MOK screen, if there is one.
    fn code(&self) -> Option<CodeBeforeUpdates> {
        let PreliminaryInputs {
            plan,
            before_secure_boot,
            ..
        } = self.inputs;
        CodeBeforeUpdates::new(self.machine, plan, before_secure_boot)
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
