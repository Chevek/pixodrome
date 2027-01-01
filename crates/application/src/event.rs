//! What the root helper tells the interface, and the report at the end: every code of
//! `docs/evenements-json.md`.

use pixodrome_engine::{Date, KeptKernel, Objection, UndeterminedReason, UnknownCode};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::transaction::Transaction;
use crate::update::flatpaks::Installation;
use crate::update::held::HeldBack;
use crate::{DriverBuild, MokScreen, Secret, UpdatePhase, UpdateReport};

/// To increase when an interface that reads the events would no longer
/// understand them. A new event, code or field does not increase it.
pub const FORMAT: u32 = 1;

/// What the helper tells the interface, one JSON object per line. The format is
/// described in `docs/evenements-json.md`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(tag = "event", rename_all = "kebab-case")]
pub enum Event {
    /// The whole list is refused: no command was run. Nothing follows.
    Refused {
        format: u32,
        reasons: Vec<RefusalReason>,
    },
    /// The list is accepted.
    Started {
        format: u32,
        steps: Vec<String>,
    },
    /// The end of the session of the user, if it is forced, may end the helper in the middle of
    /// its work, which goes on: the user must not log out. Just after [`Event::Started`] or
    /// [`Event::UpdateStarted`].
    SessionNotLeft {
        /// The untranslated message of the system.
        detail: String,
    },
    /// The computer may go to sleep or shut down in the middle of the application,
    /// which goes on: the user must see to it.
    SleepNotBlocked {
        /// The untranslated message of the system.
        detail: String,
    },
    StepStarted {
        id: String,
        /// Counted from 1.
        position: usize,
        total: usize,
    },
    /// A line of the output of the commands in progress, errors included.
    Output {
        id: String,
        line: String,
    },
    /// DNF calculated what it would do, and did nothing yet. It goes on unless a
    /// removal is unexpected; it can still fail afterwards.
    Transaction {
        /// The step in progress. A program that an earlier step left in the
        /// background may also be at the origin of it.
        id: String,
        #[serde(flatten)]
        transaction: Transaction,
    },
    StepFinished {
        id: String,
        outcome: Outcome,
    },
    /// The helper has ended, and the commands of this step in the session of the
    /// user are about to run, without root. Its output and a second
    /// [`Event::StepFinished`] follow. Comes from the interface itself, see
    /// [`crate::flow::ApplyAuthorisation::send`].
    SessionStepStarted {
        id: String,
    },
    /// The interface asked to stop, or is gone. The step in progress ends, if there
    /// is one, and no other starts.
    StopRequested,
    /// Every step has ended, but a driver is still being built in the background:
    /// the report comes after it.
    WaitingForBuild,
    /// The code that the user will have to type on the MOK screen, before the
    /// first request, and only once. To show at once, and again with the report,
    /// which does not have it. For the interface only: writing it anywhere else is an error, see
    /// [`Event::to_interface`].
    #[serde(skip_serializing)]
    MokCode {
        code: Secret,
    },
    /// Whether a restart is expected cannot be kept for the next applications. This
    /// one goes on, and its report still says it. Only once.
    RestartNotRemembered,
    /// A log cannot be written any more, and lacks what follows. The application
    /// goes on.
    LogIncomplete,
    /// The last one of an application.
    Report(Report),
    /// The first one of the preliminary update, which is accepted: see
    /// [`crate::update`].
    UpdateStarted {
        format: u32,
    },
    UpdatePhase {
        phase: UpdatePhase,
    },
    /// Those Flatpaks could not be updated, or their repository did not answer. The update
    /// goes on.
    FlatpaksNotUpdated {
        installation: Installation,
        /// Without the branch, sorted. Empty if Flatpak did not say which ones.
        names: Vec<String>,
    },
    /// During [`UpdatePhase::BuildingModule`], before each build: the module of the NVIDIA
    /// driver for this kernel. The computer must not be turned off.
    ModuleBuild {
        /// As `uname -r` gives it.
        kernel: String,
        /// Counted from 1.
        position: usize,
        total: usize,
    },
    /// The build in progress failed. The update goes on: everything is looked for again,
    /// without what this holds back.
    ModuleNotBuilt {
        kernel: String,
        /// As in [`Outcome::Failed`], with the path of the whole log.
        messages: Vec<String>,
    },
    /// What this update leaves out because the NVIDIA driver does not build, before it is
    /// prepared. Never empty.
    HeldBack(HeldBack),
    /// The updates are prepared, and nothing is armed. The helper waits for the
    /// agreement of the user on its input.
    UpdateReady,
    /// The user agreed, but what was prepared is no longer what was shown. It is removed,
    /// everything is prepared again, and another [`Event::UpdateReady`] follows if all
    /// goes well.
    UpdateChanged,
    /// The last one of the preliminary update.
    UpdateReport(UpdateReport),
    /// An event of a newer helper: to ignore.
    #[serde(other)]
    Unknown,
}

impl Event {
    /// The JSON object that the interface receives, the only one with the secrets.
    pub(crate) fn to_interface(&self) -> serde_json::Result<Vec<u8>> {
        match self {
            Self::MokCode { code } => {
                serde_json::to_vec(&json!({ "event": "mok-code", "code": code.reveal() }))
            }
            event => serde_json::to_vec(event),
        }
    }
}

/// Why the helper refuses a list.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(tag = "code", rename_all = "kebab-case")]
pub enum RefusalReason {
    /// Not started by `pkexec` from the session of an ordinary user.
    NoSessionUser,
    /// The installed catalogue cannot be read, or is invalid.
    InvalidCatalogue,
    /// Another application or preliminary update is in progress on this machine.
    AlreadyRunning,
    /// Whether another application is in progress cannot be known.
    LockUnavailable,
    /// Not a supported Fedora, or it cannot be identified.
    UnsupportedMachine,
    /// This Fedora is more recent than all the versions that this helper supports.
    VersionTooRecent {
        found: String,
        supported: Vec<u32>,
    },
    /// The end of life of this Fedora is long past: only a release upgrade answers this.
    PastEndOfLife {
        fedora: u32,
        end: Date,
        /// By the clock of this computer, which may be wrong.
        today: Date,
    },
    EmptyList,
    /// The control of the DNF transactions does not block an unexpected removal:
    /// its plugin is absent or disabled, or does not answer.
    TransactionsNotControlled,
    /// The next start installs an update that this action would cancel: that of another tool
    /// or, for an application, any update. See [`crate::update::scheduled`].
    OtherUpdateScheduled,
    /// The log of this application cannot be created.
    LogNotWritable,
    /// Last, after the others: root has just left for everyone what only it could tell of the local
    /// key, and the plan of this list did not know it. The next plan does.
    RunAgain,
    /// With its own code, beside those above.
    #[serde(untagged)]
    List(Objection),
    /// That of a newer helper.
    #[serde(untagged)]
    Other(UnknownCode),
}

/// What the application did of each step, in the order of the list.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, Serialize)]
pub struct Report {
    pub steps: Vec<StepReport>,
    /// Absent if no driver was being built, or if all went well.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub driver_build: Option<DriverBuild>,
    /// The older kernel of Fedora that is now the default one, if this application ran the
    /// driver that it is kept for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kept_kernel: Option<KeptKernel>,
    /// Absent if this application needed no code: there was no [`Event::MokCode`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mok_screen: Option<MokScreen>,
}

impl Report {
    /// Whether the commands of this step were started.
    pub(crate) fn was_run(&self, id: &str) -> bool {
        let mut steps = self.steps.iter();
        steps.any(|step| step.id == id && step.outcome.was_run())
    }

    /// Whether nothing is left to do, apart from what waits for the restart.
    pub fn is_complete(&self) -> bool {
        self.confirms_every_step() && self.driver_build.is_none()
    }

    /// Whether every step is confirmed, uninstallations included, even if it waits for the restart. A driver
    /// that they left to build may still be missing.
    pub fn confirms_every_step(&self) -> bool {
        let mut steps = self.steps.iter();
        steps.all(|step| {
            matches!(
                step.outcome,
                Outcome::Applied
                    | Outcome::Uninstalled
                    | Outcome::ExtensionsOff
                    | Outcome::AlreadyDone
                    | Outcome::AwaitingRestart
            )
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct StepReport {
    pub id: String,
    pub outcome: Outcome,
}

/// What became of a modification, or of a leftover with its own commands.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(tag = "code", rename_all = "kebab-case")]
pub enum Outcome {
    /// Its commands succeeded and its check confirms it, if it has one.
    Applied,
    /// Applied, but this GNOME extension stays without effect: the user has turned
    /// off all the extensions, and Pixodrome does not change that choice.
    ExtensionsOff,
    /// Applied, without these parts, which failed: applying it again tries them again.
    PartsMissing { parts: Vec<String> },
    /// The commands of its uninstallation succeeded, and its check no longer finds it.
    Uninstalled,
    /// Only root could know it: its check says that it was done before, and its
    /// commands did not run.
    AlreadyDone,
    /// Its commands succeeded, and what they asked for is recorded. It is not
    /// applied yet: that happens at the restart, where the user may have to
    /// confirm it.
    AwaitingRestart,
    /// Its commands succeeded, but its check gave no answer.
    Unconfirmed { reason: UndeterminedReason },
    /// Its root commands succeeded. Its commands in the session of the user, and
    /// then its check, remain: they come after the helper. In the final report,
    /// they did not run.
    SessionPending,
    Failed {
        reason: FailureReason,
        /// The last useful lines of the output of its commands, the oldest
        /// first. Raw, like [`Event::Output`], and empty if they said nothing.
        messages: Vec<String>,
    },
    /// Not run, because it needs what these left undone: they failed, or lacked something that only
    /// the user can give, see [`Self::lacks_the_user`].
    Skipped { failed: Vec<String> },
    /// Not run: it needs a file that only the user can download, and that was not given. Comes from
    /// the interface itself, as root never has such a file.
    FileNotGiven,
    /// Not run: its file was given, but the user did not accept the license that comes in it. Comes
    /// from the interface too.
    LicenseNotAccepted,
    /// Not run: its file was given, but its license could not be shown, so nobody could accept it.
    /// Comes from the interface too.
    LicenseNotShown { reason: LicenseProblem },
    /// Not run: it is only applied on demand, and all that needs it is left out with these, see
    /// [`Self::lacks_the_user`]. Comes from the interface too.
    NotNeeded { left_out: Vec<String> },
    /// The application ended before it, after a request to stop or a failure.
    NotStarted,
    /// That of a newer helper.
    #[serde(untagged)]
    Other(UnknownCode),
}

impl Outcome {
    /// Whether its commands were started, whatever became of them.
    pub(crate) fn was_run(&self) -> bool {
        !matches!(
            self,
            Self::Skipped { .. } | Self::NotNeeded { .. } | Self::NotStarted
        ) && !self.lacks_the_user()
    }

    /// Whether it was not run because of what only the user can give, and that it does not have.
    /// What needs it is skipped, and what only comes for it is left out.
    pub(crate) fn lacks_the_user(&self) -> bool {
        matches!(
            self,
            Self::FileNotGiven | Self::LicenseNotAccepted | Self::LicenseNotShown { .. }
        )
    }
}

/// Why the license of software could not be shown. Nothing was installed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(tag = "code", rename_all = "kebab-case")]
pub enum LicenseProblem {
    /// The disk has not enough room to prepare the file and to install this software, in bytes.
    /// Nothing was prepared.
    NoSpace { needed: u64, free: u64 },
    /// The file could not be prepared, or nothing could tell what this takes.
    NotPrepared,
    /// It was prepared, but its license is missing, empty or not a text.
    Unreadable,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(tag = "code", rename_all = "kebab-case")]
pub enum FailureReason {
    /// `null` if a signal ended the commands.
    CommandFailed { exit_code: Option<i32> },
    /// The commands could not be started.
    CommandNotRun,
    /// The commands succeeded, but the check says that it is still to do. For what had to leave,
    /// that it is still there.
    StillToDo,
    /// DNF would have removed these packages, whose removal is not declared. The
    /// transaction was blocked; those before it may have been done.
    UnexpectedRemoval { packages: Vec<String> },
    /// The control of the DNF transactions no longer works. The commands were not
    /// run.
    TransactionsNotControlled,
    /// DNF changed packages during the commands, without any record of the control.
    UncontrolledTransaction,
    /// Only for the preliminary update: DNF succeeded, but the next start will not
    /// install it. Another tool may have its own update for that start.
    NotArmed,
    /// That of a newer helper.
    #[serde(untagged)]
    Other(UnknownCode),
}
