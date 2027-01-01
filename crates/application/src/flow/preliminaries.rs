//! The preliminaries: all that comes between "Apply" and the first command, one step at a time. How
//! to add a step: docs/architecture.md.

use std::mem;

use pixodrome_engine::{Choices, Machine, Plan, Warning};

use super::background_build::{
    AfterFailedBuild, BuildBeforeRestart, BuildEnd, BuildInProgress, FailedBuild, UpdateRestart,
};
use super::{
    Answers, CodeBeforeUpdates, RestartReason, RestartRequest, ScheduledUpdate,
    UnfinishedBeforeUpdates, UpdatesNext, still_needs_root,
};
use crate::GivenFiles;
use crate::update::scheduled::Scheduled;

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
    /// The system must be up to date. Until the preliminaries look for the updates themselves
    /// (docs/feuille-de-route.md), the interface does, and may install them first. If the
    /// application can start without that: [`Preliminaries::updates_can_wait`].
    SystemUpdates,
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
}

/// What [`Preliminaries::next_step`] starts from. An answer changes it.
#[derive(Debug)]
enum Stage {
    Start,
    /// The user knows that this update comes first.
    Scheduled(ScheduledUpdate),
    /// Until [`Preliminaries::waited`].
    Building(ScheduledUpdate),
    /// The driver does not prevent the restart.
    Built(ScheduledUpdate),
    /// Until [`Preliminaries::answer`].
    Code {
        scheduled: ScheduledUpdate,
        code: Option<CodeBeforeUpdates>,
        answers: Answers,
    },
    /// Until [`Preliminaries::updates_can_wait`].
    SystemUpdates,
    UpdatesCanWait,
    Ready,
    Stopped,
}

/// Whether only the repair of the NVIDIA driver may be applied. It then comes before the system
/// updates, which could bring another kernel without the module.
pub fn only_repairs_driver(plan: &Plan) -> bool {
    let first = plan.warnings.first();
    matches!(first, Some(Warning::DriverModuleMissing { .. }))
}

impl<'a> Preliminaries<'a> {
    pub fn new(machine: &'a dyn Machine, inputs: PreliminaryInputs<'a>) -> Self {
        Self {
            machine,
            inputs,
            stage: Stage::Start,
        }
    }

    /// Whether the updates come before this plan: not before the repair of the driver, nor before
    /// what needs no root.
    pub fn needs_system_updates(&self) -> bool {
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
    /// **To call only to show it**: for [`PreliminaryStep::Restart`], this saves the choices.
    pub fn next_step(&mut self) -> PreliminaryStep {
        let (step, stage) = match mem::replace(&mut self.stage, Stage::Stopped) {
            Stage::Start => self.start(),
            Stage::Scheduled(scheduled) => self.before_restart(scheduled),
            Stage::Building(scheduled) if !self.inputs.is_attended => {
                self.scheduled_restart(scheduled, true)
            }
            Stage::Built(scheduled) => self.scheduled_restart(scheduled, false),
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
            Stage::UpdatesCanWait => match ScheduledUpdate::now(self.machine) {
                Some(scheduled) => self.scheduled(scheduled),
                None => (PreliminaryStep::Ready, Stage::Ready),
            },
            Stage::Ready => (PreliminaryStep::Ready, Stage::Ready),
            Stage::Building(_) | Stage::Code { .. } | Stage::SystemUpdates | Stage::Stopped => {
                (PreliminaryStep::Stopped, Stage::Stopped)
            }
        };
        self.stage = stage;
        step
    }

    /// The build of [`PreliminaryStep::Build`], once [`BuildInProgress::wait`] has told how it
    /// ended. If it has not, this changes nothing: no restart comes next.
    pub fn waited(&mut self, build: BuildInProgress) {
        if let Stage::Building(scheduled) = self.stage
            && let Some(ended) = build.ended()
        {
            self.stage = match ended {
                BuildEnd::Ready
                | BuildEnd::Failed(FailedBuild {
                    next: AfterFailedBuild::Restart,
                    ..
                }) => Stage::Built(scheduled),
                BuildEnd::Failed(_) | BuildEnd::Unfinished => Stage::Stopped,
            };
        }
    }

    /// The answers about the code of [`PreliminaryStep::ScheduledRestart`]. To say why no restart
    /// follows: [`CodeBeforeUpdates::next`], with the same ones.
    pub fn answer(&mut self, given: Answers) {
        if let Stage::Code { answers, .. } = &mut self.stage {
            *answers = given;
        }
    }

    /// After [`PreliminaryStep::SystemUpdates`]: the application can start without the preliminary
    /// update. What it would have replaced then comes first.
    pub fn updates_can_wait(&mut self) {
        if let Stage::SystemUpdates = self.stage {
            self.stage = Stage::UpdatesCanWait;
        }
    }

    fn start(&self) -> (PreliminaryStep, Stage) {
        let scheduled = || ScheduledUpdate::now(self.machine);
        if only_repairs_driver(self.inputs.plan) {
            if self.inputs.plan.ids_to_run().is_empty() {
                return (PreliminaryStep::NothingAllowed, Stage::Stopped);
            }
            return match scheduled() {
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
        match scheduled() {
            // The preliminary update replaces the first one.
            None | Some(ScheduledUpdate::OfOther(Scheduled::Updates)) => {
                (PreliminaryStep::SystemUpdates, Stage::SystemUpdates)
            }
            Some(scheduled) => self.scheduled(scheduled),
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

    fn before_restart(&self, scheduled: ScheduledUpdate) -> (PreliminaryStep, Stage) {
        let restart = UpdateRestart::Scheduled;
        match BuildBeforeRestart::new(self.machine, self.inputs.plan, restart) {
            None => self.scheduled_restart(scheduled, false),
            Some(build) => {
                let stage = match build {
                    BuildBeforeRestart::InProgress(_) => Stage::Building(scheduled),
                    BuildBeforeRestart::Failed(_) => Stage::Built(scheduled),
                };
                (PreliminaryStep::Build { build, restart }, stage)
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
        let PreliminaryInputs {
            plan,
            choices,
            later,
            ..
        } = self.inputs;
        let ids = plan.ids_to_run().into_iter().map(str::to_owned);
        let remaining = ids.chain(later.iter().cloned()).collect();
        let reason = RestartReason::ScheduledUpdate { is_ours };
        let request = RestartRequest::new(self.machine, reason, choices, remaining);
        (PreliminaryStep::Restart(request), Stage::Stopped)
    }
}
