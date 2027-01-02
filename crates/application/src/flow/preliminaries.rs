//! The preliminaries: all that comes between "Apply" and the first command, one step at a time. How
//! to add a step: docs/architecture.md.

use std::mem;

use pixodrome_engine::{Analysis, Catalogue, Choices, Machine, Plan, Warning};

use super::background_build::{
    AfterFailedBuild, BuildBeforeRestart, BuildEnd, BuildInProgress, FailedBuild, UpdateRestart,
};
use super::left_out::{still_needs_root, still_to_run};
use super::plan::without_declined;
use super::search::{SearchInProgress, is_recent, is_worth_telling};
use super::secure_boot::BeforeSecureBoot;
use super::updates_first::{
    AfterPreparation, NeedsInProgress, Prepared, UpdateAgreement, UpdatePreparation,
};
use super::{
    Answers, ApplyAuthorisation, AuthorisationRefusal, CodeBeforeUpdates, OnSite, RestartReason,
    RestartRequest, ScheduledUpdate, UnfinishedBeforeUpdates, UpdatesNext, file_questions,
};
use crate::firmware::firmware_updates;
use crate::update::conditions::{UpdateNeeds, is_metered};
use crate::update::flatpaks::are_installed;
use crate::update::held::HeldBack;
use crate::update::last::{LastUpdate, last_update};
use crate::update::scheduled::{Scheduled, downloaded_version};
use crate::updates::changed_since_start;
use crate::{FirmwareUpdate, GivenFiles, SystemUpdates, UnknownUpdates, UpdateSearch};

/// What the preliminaries start from, once the user has chosen "Apply".
#[derive(Debug, Clone, Copy)]
pub struct PreliminaryInputs<'a> {
    pub plan: &'a Plan<'a>,
    /// Those that the plan follows.
    pub choices: &'a Choices,
    /// [`super::Planned::offered`].
    pub offered: &'a [String],
    /// What the plan was computed from.
    pub catalogue: &'a Catalogue,
    pub analysis: &'a Analysis,
    /// The list that the window showed when the user chose "Apply", by identifier:
    /// [`Plan::ids_to_run`]. That is enough to accept it, if nothing else is asked until the
    /// application and if this is still what it does. `None` for an interface without such a button:
    /// the user is always asked.
    pub agreed_on: Option<&'a [&'a str]>,
    /// Whether someone can answer. Without anyone, the steps are only told: nothing is waited for,
    /// saved nor restarted. Except the last question, which the user may have answered in advance:
    /// [`Preliminaries::accept`].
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
    /// Files that only the user can download, with their licenses. To ask about with
    /// [`super::file_questions`] for [`Preliminaries::plan`], then [`Preliminaries::given`]. What lacks
    /// its file is left out, with what only comes for it: [`super::left_out`]. Without anyone to
    /// answer, to say what is left out.
    Files,
    /// The session is remote, and this plan may ask for a key: the next start would then wait for
    /// someone in front of the computer, on the MOK screen. Only to say, as it can be applied from
    /// there: [`OnSite::mok_screen`].
    MokScreenOnSite,
    /// The last question: whether to apply this. To ask about, then [`Preliminaries::accept`]. Not
    /// given if the choice to apply was enough: [`PreliminaryInputs::agreed_on`].
    FinalAgreement {
        /// What would run, by identifier, in the order of the application: not what is left out.
        changes: Vec<String>,
    },
    /// The plan has nothing to run, perhaps because the user declined the updates that were proposed.
    /// Nothing is asked and nothing comes next, except the end: [`super::End`], for
    /// [`Preliminaries::plan`].
    NothingToApply,
    /// Nothing comes before the application any more, and the user has accepted it:
    /// [`Preliminaries::authorise`] starts it. Flatpaks may already have changed:
    /// [`Preliminaries::may_have_changed_flatpaks`].
    Ready,
    /// The application does not start, and nothing was applied. The steps before said why, or the
    /// user did not say yes. The same for the Flatpaks.
    Stopped,
}

impl PreliminaryStep {
    /// Whether the choice to apply is no longer enough after this step: the user had to answer, or
    /// learns something that only the last question accepts.
    #[deny(clippy::wildcard_enum_match_arm)]
    fn calls_for_agreement(&self) -> bool {
        match self {
            Self::RepairCancels(_)
            | Self::Unfinished { .. }
            | Self::ScheduledRestart { .. }
            | Self::CodeBeforeUpdates(_)
            | Self::ProposedUpdates { .. }
            | Self::PrepareUpdates { .. }
            | Self::Files
            | Self::FinalAgreement { .. } => true,
            Self::Build { build, .. } => matches!(build, BuildBeforeRestart::InProgress(_)),
            Self::ChangedPackages {
                is_restart_advised, ..
            } => *is_restart_advised,
            Self::UnknownUpdates { can_wait, .. } => !can_wait,
            Self::NothingAllowed
            | Self::FirmwareUpdates(_)
            | Self::ScheduledUpdate(_)
            | Self::Restart(_)
            | Self::AgreedRestart(_)
            | Self::Search(_)
            | Self::Searched { .. }
            | Self::HeldBack { .. }
            | Self::UpdatesCanWait
            | Self::UpdatesFirst
            | Self::CalculateNeeds { .. }
            | Self::NotEnoughSpace(_)
            | Self::MokScreenOnSite
            | Self::NothingToApply
            | Self::Ready
            | Self::Stopped => false,
        }
    }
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
    /// Whether the updates let the application go on.
    updates_are_settled: bool,
    /// The update that the application cancels, as the user knows.
    cancels: Option<ScheduledUpdate>,
    /// The plan without the updates that the user has declined, if there are some.
    reduced: Option<Plan<'a>>,
    files: GivenFiles,
    /// Whether the choice to apply, if there is one, is no longer enough.
    needs_agreement: bool,
    /// The list that the user has accepted, once nothing else comes before it.
    agreed: Option<Vec<String>>,
    /// If this plan only prepares the computer for Secure Boot, off for now.
    before_secure_boot: Option<BeforeSecureBoot<'a>>,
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
    Building {
        build: BuildInProgress,
        purpose: RestartFor,
    },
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
    /// The updates do not prevent the application, which does not mean that the system is up to date.
    UpdatesSettled,
    /// Without a file, unless [`Preliminaries::given`] brings some.
    Files,
    /// The user knows all that comes before the last question.
    BeforeAgreement,
    /// Until [`Preliminaries::accept`].
    FinalAgreement,
    NothingToApply,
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
pub(super) fn only_repairs_driver(plan: &Plan) -> bool {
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
            updates_are_settled: false,
            cancels: None,
            reduced: None,
            files: GivenFiles::for_plan(inputs.plan),
            needs_agreement: false,
            agreed: None,
            before_secure_boot: None,
        }
    }

    /// For [`super::SecureBootPreparation`], which learns how the application ends.
    pub(super) fn before_secure_boot(
        machine: &'a dyn Machine,
        inputs: PreliminaryInputs<'a>,
        before: BeforeSecureBoot<'a>,
    ) -> Self {
        Self {
            before_secure_boot: Some(before),
            ..Self::new(machine, inputs)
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
            Stage::Building { purpose, .. } if !self.inputs.is_attended => {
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
                    | UpdatesNext::CancelScheduled(_)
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
            Stage::Prepared(AfterPreparation::GoOn) => self.updates_settled(),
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
            Stage::RestartAdvised(_) => self.updates_settled(),
            Stage::UpdatesSettled => self.updates_settled(),
            Stage::Files => self.after_files(),
            Stage::BeforeAgreement => self.final_agreement(),
            Stage::FinalAgreement if self.agreed.as_ref() == Some(&self.changes()) => {
                (PreliminaryStep::Ready, Stage::Ready)
            }
            Stage::NothingToApply => (PreliminaryStep::NothingToApply, Stage::NothingToApply),
            Stage::Ready => (PreliminaryStep::Ready, Stage::Ready),
            Stage::Building { .. }
            | Stage::Code { .. }
            | Stage::CodeBeforeUpdates { .. }
            | Stage::Calculating { .. }
            | Stage::Agreement { .. }
            | Stage::Preparing(_)
            | Stage::Prepared(AfterPreparation::Stop)
            | Stage::Searching(_)
            | Stage::Unknown
            | Stage::FinalAgreement
            | Stage::Stopped => (PreliminaryStep::Stopped, Stage::Stopped),
        };
        self.stage = stage;
        self.needs_agreement |= step.calls_for_agreement();
        step
    }

    /// The build of [`PreliminaryStep::Build`], once [`BuildInProgress::wait`] has told how it
    /// ended. If it has not, or with the one of an earlier attempt, this changes nothing: no restart
    /// comes next.
    pub fn waited(&mut self, given: BuildInProgress) {
        self.stage = match mem::replace(&mut self.stage, Stage::Stopped) {
            Stage::Building { build, purpose } => {
                match build.task.result_of(given.task).flatten() {
                    Some(BuildEnd::Ready) => Stage::Built(purpose),
                    Some(BuildEnd::Failed(failed)) => after_failed_build(&failed, purpose),
                    Some(BuildEnd::Unfinished) => Stage::Stopped,
                    None => Stage::Building { build, purpose },
                }
            }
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

    /// The plan that the application follows: the one of [`PreliminaryInputs`], without the updates
    /// of [`PreliminaryInputs::offered`] that the user has declined since, nor what only came for
    /// them.
    pub fn plan(&self) -> &Plan<'a> {
        self.reduced.as_ref().unwrap_or(self.inputs.plan)
    }

    /// The files of [`PreliminaryStep::Files`], once every question has its answer.
    pub fn given(&mut self, files: GivenFiles) {
        if let Stage::Files = self.stage
            && self.inputs.is_attended
        {
            self.files = files;
        }
    }

    /// The user agrees to apply these changes: those of [`PreliminaryStep::FinalAgreement`], as they
    /// were shown. An agreement on another list authorises nothing.
    pub fn accept(&mut self, changes: Vec<String>) {
        if let Stage::FinalAgreement = self.stage {
            self.agreed = Some(changes);
        }
    }

    /// What starts the application, once the last step is [`PreliminaryStep::Ready`]. Otherwise, or if
    /// something has changed since, why nothing may be applied. An agreement only serves once.
    pub fn authorise(&mut self) -> Result<ApplyAuthorisation<'_>, AuthorisationRefusal> {
        if self.plan().ids_to_run().is_empty() {
            return Err(AuthorisationRefusal::NothingToApply);
        }
        if !self.updates_are_settled {
            return Err(AuthorisationRefusal::UpdatesNotSettled);
        }
        let agreed = self.agreed.take().ok_or(AuthorisationRefusal::NotAgreed)?;
        let changes = self.changes();
        if agreed != changes {
            return Err(AuthorisationRefusal::OtherList);
        }
        // Without root, the application cancels nothing.
        if still_needs_root(self.plan(), &self.files)
            && let Some(scheduled) = ScheduledUpdate::now(self.machine)
            && self.cancels != Some(scheduled)
        {
            self.stage = Stage::Stopped;
            return Err(AuthorisationRefusal::UpdateScheduled(scheduled));
        }
        self.stage = Stage::Stopped;
        let files = mem::take(&mut self.files);
        Ok(ApplyAuthorisation {
            machine: self.machine,
            plan: self.plan(),
            modifications: &self.inputs.catalogue.modifications,
            files,
            changes,
            may_have_changed_flatpaks: self.may_have_changed_flatpaks,
            prepares: self.before_secure_boot.as_ref().map(|b| b.applied.clone()),
        })
    }

    /// What the application would run, by identifier.
    fn changes(&self) -> Vec<String> {
        let steps = still_to_run(self.plan(), &self.files);
        steps.iter().map(|step| step.id().to_owned()).collect()
    }

    fn start(&mut self) -> (PreliminaryStep, Stage) {
        if only_repairs_driver(self.inputs.plan) {
            if self.inputs.plan.ids_to_run().is_empty() {
                return (PreliminaryStep::NothingAllowed, Stage::Stopped);
            }
            return match ScheduledUpdate::now(self.machine) {
                None => self.updates_settled(),
                Some(scheduled) => {
                    self.cancels = Some(scheduled);
                    // Nobody accepts to lose it.
                    let stage = if self.inputs.is_attended {
                        Stage::UpdatesSettled
                    } else {
                        Stage::Stopped
                    };
                    (PreliminaryStep::RepairCancels(scheduled), stage)
                }
            };
        }
        if !self.needs_system_updates() {
            return self.updates_settled();
        }
        let firmware = firmware_updates(self.machine);
        if firmware.is_empty() {
            self.before_updates()
        } else {
            let step = PreliminaryStep::FirmwareUpdates(firmware);
            (step, Stage::BeforeUpdates)
        }
    }

    /// Nothing of the updates prevents the application any more.
    fn updates_settled(&mut self) -> (PreliminaryStep, Stage) {
        self.updates_are_settled = true;
        if file_questions(self.plan()).is_empty() {
            self.after_files()
        } else {
            (PreliminaryStep::Files, Stage::Files)
        }
    }

    fn after_files(&mut self) -> (PreliminaryStep, Stage) {
        let PreliminaryInputs {
            catalogue,
            analysis,
            choices,
            offered,
            ..
        } = self.inputs;
        self.reduced = without_declined(catalogue, analysis, choices, offered, &self.files);
        if self.plan().ids_to_run().is_empty() {
            (PreliminaryStep::NothingToApply, Stage::NothingToApply)
        } else if OnSite::new(self.machine, self.plan()).mok_screen {
            (PreliminaryStep::MokScreenOnSite, Stage::BeforeAgreement)
        } else {
            self.final_agreement()
        }
    }

    fn final_agreement(&mut self) -> (PreliminaryStep, Stage) {
        let changes = self.changes();
        let is_same = self.inputs.agreed_on.is_some_and(|list| list == changes);
        // Without anything to run, only the report remains.
        if changes.is_empty() || (is_same && !self.needs_agreement) {
            self.agreed = Some(changes);
            (PreliminaryStep::Ready, Stage::Ready)
        } else {
            let step = PreliminaryStep::FinalAgreement { changes };
            (step, Stage::FinalAgreement)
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

    fn after_search(
        &mut self,
        updates: SystemUpdates,
        all_answered: bool,
    ) -> (PreliminaryStep, Stage) {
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
                (PreliminaryStep::UpdatesCanWait, Stage::UpdatesSettled)
            }
            SystemUpdates::Available => self.updates_first(),
            SystemUpdates::Unknown(cause) => {
                let can_wait = can_start;
                let step = PreliminaryStep::UnknownUpdates { cause, can_wait };
                let stage = if can_wait {
                    Stage::UpdatesSettled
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
            Stage::UpdatesSettled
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
        &mut self,
        code: &CodeBeforeUpdates,
        answers: Option<Answers>,
    ) -> (PreliminaryStep, Stage) {
        // "No" can lead to apply this plan first: only if the user said it.
        if answers.is_none() && code.advice.holds_restart() {
            return (PreliminaryStep::Stopped, Stage::Stopped);
        }
        match code.next(answers.unwrap_or_default()) {
            UpdatesNext::Updates => self.calculate(code.needs_presence),
            UpdatesNext::ApplyFirst => self.updates_settled(),
            UpdatesNext::CancelScheduled(_)
            | UpdatesNext::OnceInFront
            | UpdatesNext::FollowAdvice => (PreliminaryStep::Stopped, Stage::Stopped),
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
    fn up_to_date(&mut self) -> (PreliminaryStep, Stage) {
        // The plan already recalls the restart that an application waits for.
        let mut warnings = self.inputs.plan.warnings.iter();
        if !warnings.any(|warning| matches!(warning, Warning::RestartExpected(_))) {
            let names = changed_since_start(self.machine);
            if !names.is_empty() {
                return self.before_restart(RestartFor::ChangedPackages(names));
            }
        }
        self.updates_settled()
    }

    fn before_restart(&mut self, purpose: RestartFor) -> (PreliminaryStep, Stage) {
        let restart = purpose.restart();
        match BuildBeforeRestart::new(self.machine, self.inputs.plan, restart) {
            None => self.restart_step(purpose, true),
            Some(build) => {
                let stage = match &build {
                    BuildBeforeRestart::InProgress(build) => Stage::Building {
                        build: build.clone(),
                        purpose,
                    },
                    BuildBeforeRestart::Failed(failed) => after_failed_build(failed, purpose),
                };
                (PreliminaryStep::Build { build, restart }, stage)
            }
        }
    }

    /// What to say of this restart. `is_driver_ready`: the driver does not prevent it.
    fn restart_step(
        &mut self,
        purpose: RestartFor,
        is_driver_ready: bool,
    ) -> (PreliminaryStep, Stage) {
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
                    Stage::UpdatesSettled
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
        let before_secure_boot = self.before_secure_boot.is_some();
        CodeBeforeUpdates::new(self.machine, self.inputs.plan, before_secure_boot)
    }

    /// This update comes first, even if the user restarts later: the choices are saved now.
    fn restart(&self, scheduled: ScheduledUpdate) -> (PreliminaryStep, Stage) {
        let is_ours = scheduled == ScheduledUpdate::Ours;
        let request = self.restart_request(RestartReason::ScheduledUpdate { is_ours });
        (PreliminaryStep::Restart(request), Stage::Stopped)
    }

    /// Saves the choices.
    fn restart_request(&self, reason: RestartReason) -> RestartRequest {
        let PreliminaryInputs { plan, choices, .. } = self.inputs;
        let before = self.before_secure_boot.as_ref();
        let later = before.map_or(&[][..], |before| before.later);
        let ids = plan.ids_to_run().into_iter().map(str::to_owned);
        let remaining = ids.chain(later.iter().cloned()).collect();
        RestartRequest::new(self.machine, reason, choices, remaining)
    }
}
