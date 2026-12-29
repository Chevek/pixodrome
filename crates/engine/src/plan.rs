//! The plan, and every reason and warning code that it can hold. What decides is in
//! `resolution.rs`.

use serde::Serialize;

use crate::cachyos::{self, NeedsDriver};
use crate::driver_module::{is_driver, repair as repair_of_driver};
use crate::former_key::FormerKeyStep;
use crate::local_key_first::NextPass;
use crate::resolution::{Awaiting, Resolution, Selection, Takeover, is_preferred};
use crate::states::Presence;
use crate::suitability::is_relevant;
use crate::{
    ActionKind, Analysis, Answer, Catalogue, ContraryOption, Desktop, Detection, Disposition,
    ExpectedRestart, KeptKernel, Leftover, Mode, Modification, OwnAction, RefusedKernels,
    SecureBoot, State, UndeterminedReason,
};

/// What the user decided, by identifier.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Choices {
    /// Modifications to add; their prerequisites follow.
    pub added: Vec<String>,
    /// Modifications, or leftovers that have their own commands.
    pub refused: Vec<String>,
}

/// The choices cannot be followed: no plan can be computed for them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChoiceError {
    /// The catalogue has no such modification, and no such leftover whose
    /// commands can be refused.
    Unknown {
        id: String,
    },
    EssentialRefused {
        id: String,
    },
    AddedAndRefused {
        id: String,
    },
    /// The user added one and refused the other, which the first needs.
    PrerequisiteRefused {
        choice: String,
        prerequisite: String,
    },
    /// Two added modifications cannot be together.
    Incompatible {
        choices: [String; 2],
        /// The modifications in conflict, in the same order: the choices
        /// themselves, or what they need.
        conflict: [String; 2],
    },
}

/// What would be done, in the order of application.
#[derive(Debug)]
pub struct Plan<'a> {
    /// What Secure Boot changes here: to show first. `None` without UEFI.
    pub secure_boot: Option<SecureBoot>,
    pub warnings: Vec<Warning>,
    pub retained: Vec<Retained<'a>>,
    pub excluded: Vec<Excluded<'a>>,
    /// Those found on the machine, and those whose presence is undetermined.
    pub leftovers: Vec<PlannedLeftover<'a>>,
}

impl Plan<'_> {
    /// What an application of this plan has to run, by identifier and in order:
    /// the modifications, then the leftovers that have their own commands.
    pub fn ids_to_run(&self) -> Vec<&str> {
        let retained = self.retained.iter().filter(|retained| retained.to_run());
        let leftovers = self.leftovers.iter().filter(|planned| planned.to_run());
        retained
            .map(|retained| retained.modification.id.as_str())
            .chain(leftovers.map(|planned| planned.leftover.id.as_str()))
            .collect()
    }
}

/// What the user can run to remove the kernel of [`Warning::SupersededKernel`], with all its
/// versions. The LTS one has other names. DNF keeps the kernel in use.
pub const REMOVE_SUPERSEDED_KERNEL: &str =
    "sudo dnf remove kernel-cachyos-core kernel-cachyos-devel";

/// What the user must know before reading the plan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Warning {
    /// The NVIDIA driver is installed, but the kernel in use does not have its module.
    /// Always first. The plan retains nothing to run but the repair, and the root helper
    /// refuses anything else.
    DriverModuleMissing {
        /// Those that have it, the newest first: the user can start one of them. `None` if
        /// this is unknown.
        kernels: Option<Vec<String>>,
        /// The driver that this plan applies.
        repair: Option<String>,
        /// Without a repair, those that the user can add.
        drivers: Vec<String>,
    },
    /// Earlier applications wait for a restart, which has not happened. Whether it
    /// is safe also depends on the drivers being built, which the plan does not know.
    RestartExpected(ExpectedRestart),
    /// The startup menu always starts the same entry, whatever the default kernel is, or may do
    /// so. Before the warnings that speak of this kernel: until the user corrects it, what they
    /// say of it has no effect. To say in the report too. At least one of the two is there.
    DefaultKernelIgnored {
        /// If not, the setting cannot be read: not to affirm.
        is_known: bool,
        /// Installed all the same, but the kernel that starts may lack its module.
        driver: Option<String>,
        /// Its commands fail until then, without changing anything.
        kernel_choice: Option<String>,
    },
    /// This key can only be enrolled while the firmware is in Setup Mode, and
    /// Secure Boot is on. It is set aside with these modifications, which depend
    /// on it, until the user has changed that in the settings of the firmware.
    SetupModeNeeded {
        key: String,
        dependents: Vec<String>,
    },
    /// Reaching the Setup Mode could keep this computer from starting, because of
    /// its maker. This key is left out with these modifications, which depend on
    /// it, unless the user adds the key itself.
    RiskySetupModeAvoided {
        key: String,
        dependents: Vec<String>,
    },
    /// The same risk, but the user added this key. Always before
    /// [`Warning::SetupModeNeeded`].
    RiskySetupMode { key: String },
    /// The local key comes first, in this plan: until the user confirms it on the MOK screen,
    /// Secure Boot would refuse what it signs. So `waiting` replaces nothing yet, and `kept`
    /// stays on this computer, or perhaps was not there. A new analysis then retains
    /// `waiting`, with the same choices.
    LocalKeyFirst {
        key: String,
        /// In the order of application, with what depends on them. Never empty.
        waiting: Vec<String>,
        /// Modifications and leftovers.
        kept: Vec<String>,
    },
    /// The firmware is in Setup Mode without a personal key, and the user did not say what
    /// this computer is for. The plan retains neither this key, nor what depends on it,
    /// nor a new driver for an NVIDIA card. Never empty: a usage that is not possible here
    /// is left out.
    UsageToChoose { usages: Vec<Usage> },
    /// In Setup Mode or with Secure Boot on, the EAC entry `id` cannot come yet, because of
    /// an unknown MOK key.
    /// `after`, in this plan or in an earlier application, asks to remove the one of akmods:
    /// the computer has to restart, the user to confirm it on the MOK screen, then a new
    /// analysis retains the entry, if no other unknown key is left. `add` makes the same
    /// requests again, with a new code.
    EacEntryLater {
        id: String,
        after: String,
        add: Vec<String>,
        /// The factory keys, then Secure Boot, come after that. If not, Secure Boot is
        /// already on, and nothing remains to do in the firmware.
        setup_mode: bool,
    },
    /// Secure Boot is on, and the local key keeps the games that need Easy Anti-Cheat v2 from
    /// starting. The user can go back to them: `add` asks to remove this key, after what comes
    /// first. An information: nothing is to be done.
    ProtectedGamesOnRequest { add: Vec<String> },
    /// Another unknown MOK key is enrolled besides the local one. Pixodrome never removes it: the
    /// EAC entry `id` stays out, even without the local key.
    /// [`LIST_ENROLLED_KEYS`](crate::LIST_ENROLLED_KEYS) shows it.
    OtherUnknownKey { id: String },
    /// The firmware is in Setup Mode, so Secure Boot is off: to be turned back on
    /// after the application. Without a personal key, which would then be already
    /// done, the firmware first needs its factory keys.
    TurnSecureBootBackOn { key: Option<String> },
    /// This plan enrols this personal key, or an earlier application has just done
    /// it. Many firmwares then turn Secure Boot back on by themselves at the next
    /// start: only a normal restart is needed, then a new analysis, which gives
    /// [`Warning::SecureBootStillOff`] if this one did not.
    CheckSecureBootAfterRestart { key: String },
    /// This personal key is enrolled and the computer has restarted, but Secure
    /// Boot is off: to be turned back on in the settings of the firmware. This is
    /// an information, which prevents nothing.
    SecureBootStillOff { key: String },
    /// The firmware has the personal key of an older Pixodrome, shown as this leftover. An
    /// information: what it signed goes on starting, and nothing is converted by itself. But
    /// restoring the factory keys erases it.
    FormerPersonalKey {
        leftover: String,
        /// What is there, or perhaps, and that the local key did not sign: Secure Boot would refuse
        /// it without the personal key. Modifications and leftovers.
        signed: Vec<String>,
        next: FormerKeyStep,
    },
    /// These cannot be used with Secure Boot, and this plan leaves them so. Always
    /// just before what to do about Secure Boot, which has to wait.
    NotReadyForSecureBoot {
        modifications: Vec<NotReady>,
        /// Secure Boot is on, or may turn itself back on: not to restart yet. If not,
        /// it stays off until the user turns it on.
        at_next_start: bool,
    },
    /// This plan installs these kernels, and Secure Boot is off: nothing signs them, so
    /// they will not start if the user turns it on later. To say in the report too.
    UnsignedKernels { kernels: Vec<String> },
    /// This CachyOS kernel is installed, but the driver of the card, of the series 580, is
    /// not built for its recent versions. The plan retains this other one instead, and
    /// leaves the first installed: only the user removes it.
    SupersededKernel { installed: String, by: String },
    /// Secure Boot is on, and these installed kernels cannot be used with it, even after this
    /// plan. If they are not signed, the computer does not start by itself if one of them is
    /// the default one, which only root can know. Before what concerns the drivers.
    RefusedKernels {
        refused: RefusedKernels,
        /// The way back to the kernel of Fedora by default.
        fedora_default: FedoraDefault,
        /// What the user can do next, in the order to show. None is retained by itself.
        ways: Vec<WayOut>,
    },
    /// The last time that the EAC entry was to be made, these startup options, which only
    /// the user can remove, prevented it. This modification is retained all the same: they
    /// may have changed since, and applying it looks again.
    EacEntryBlocked {
        id: String,
        options: Vec<ContraryOption>,
    },
    /// The kernel that this modification of the plan brings is older than `current`, the
    /// newest that this computer can start now. It becomes the default one.
    OlderKernel {
        id: String,
        kernel: String,
        current: String,
    },
    /// This modification of the plan brings its kernel, whose version is unknown: it may be
    /// older than those of this computer.
    UnknownKernel { id: String },
    /// The plan runs this driver, which is built on this computer. If it cannot be for a
    /// recent kernel, an older one of Fedora comes, and becomes the default one: see
    /// [`crate::OLDER_KERNEL_ROOM`] for what it takes. An information: only the build tells.
    OlderKernelPossible {
        driver: String,
        /// What to add to the choices for the driver that comes with its own kernel. Empty if
        /// it is not possible here.
        protected_games: Vec<String>,
    },
    /// This older kernel of Fedora stays the default one, and no longer receives security
    /// fixes. In place of [`Warning::OlderKernelPossible`].
    KernelKept {
        kept: KeptKernel,
        protected_games: Vec<String>,
    },
    /// No driver of the catalogue suits an NVIDIA card of this machine.
    NvidiaTooOld,
    /// The machine has NVIDIA cards of the current series and of the series 580.
    /// Only one driver can be installed: the other card gets none.
    NvidiaTwoSeries,
    /// The plan retains none of the drivers that suit an NVIDIA card, and no
    /// driver is known to be applied, suited or not: unless another source brought one, the card uses
    /// nouveau, the free driver of Fedora.
    NvidiaFreeDriver,
    /// This driver, applied or a leftover, is there, but Secure Boot is on and accepts no key
    /// that signed it: it cannot load. Never on a guess.
    NvidiaKeyMissing {
        driver: String,
        /// Those that Pixodrome can have accepted, of which one is enough.
        keys: Vec<String>,
        /// The one of them that this plan asks for. Or another one, that signs the driver which
        /// is to replace this one: `replaced_by`, or `replaced_later`.
        planned_key: Option<String>,
        /// The driver of this plan whose commands replace it.
        replaced_by: Option<String>,
        /// Another one replaces it at the next pass, once the local key is accepted: this one is
        /// among those that [`Warning::LocalKeyFirst`] keeps.
        replaced_later: bool,
        /// What else the user can do.
        ways: Vec<WayOut>,
        /// For a driver built on this computer: what to run if Secure Boot still refuses it once
        /// it accepts the key of this computer. Another key signed it then, or none, and the
        /// plan cannot tell before. `None` if [`WayOut::RebuildDriver`] already says it, or if
        /// another driver replaces this one.
        rebuild_once_accepted: Option<&'static str>,
    },
    /// It is applied and cannot be with these retained modifications. It stays
    /// on the system: nothing can be undone yet.
    AppliedIncompatible { applied: String, with: Vec<String> },
    /// The user asks for this CachyOS kernel, but `applied`, the driver "Protected Games", is
    /// only for the kernel of Fedora: the plan leaves the kernel out. Adding all of `add`, the
    /// kernel included, replaces this driver.
    KernelNeedsDriver {
        kernel: String,
        applied: String,
        add: Vec<String>,
    },
    /// It is applied, and the commands of this retained modification of its group are to
    /// run: they replace it, if they succeed.
    AppliedReplaced { applied: String, by: String },
    /// It is applied, in a group of exclusive choices, but the plan cannot
    /// retain it. It stays on the system, and only the user can replace it.
    AppliedKept { id: String },
    /// This leftover is there and cannot be with these modifications, retained
    /// because the user asked for them. No commands are known to replace it.
    LeftoverIncompatible { leftover: String, with: Vec<String> },
    /// This leftover is there, or perhaps there. The commands of this retained
    /// modification of its group are to run, but they are not made to replace it:
    /// what they would do is unknown.
    UnsupportedReplacement { leftover: String, by: String },
    /// It is applied and cannot be with these leftovers, so the plan does not
    /// retain it. All of them stay on the system.
    AppliedIncompatibleLeftover {
        applied: String,
        leftovers: Vec<String>,
    },
    /// The user refused it, but it is applied. It stays on the system too.
    AppliedRefused { id: String },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum FedoraDefault {
    /// This plan does it.
    ToRun,
    Done,
    /// The user refused it, or it is not possible.
    LeftOut,
}

/// What the user can do about a kernel that Secure Boot refuses. `add` names what to add
/// to the choices.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "code", rename_all = "kebab-case")]
pub enum WayOut {
    /// Nothing else to do.
    StayOnFedora,
    /// Replace the driver for the NVIDIA card with the one made for Secure Boot.
    ProtectedGames { add: Vec<String> },
    /// Have the local key enrolled, on the MOK screen of the next start: the next plan signs these
    /// kernels with it.
    SignKernels { add: Vec<String> },
    /// Keep the present driver for the NVIDIA card, and sign it. The kernels stay refused.
    SignDriver {
        add: Vec<String>,
        /// With the personal key, through the Setup Mode. If not, with a MOK key.
        setup_mode: bool,
    },
    /// Build this driver again with the present key: the key of another day signed it.
    RebuildDriver { command: &'static str },
    /// Back to what the computer was before.
    TurnSecureBootOff,
}

/// What the user can do with a computer in Setup Mode, in the order to show. `add` names
/// what to add to the choices: this is the whole answer, which the root helper receives
/// like any other plan.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "code", rename_all = "kebab-case")]
pub enum Usage {
    /// Play the games that need Easy Anti-Cheat v2. Then come the factory keys, and
    /// Secure Boot: no personal key.
    ProtectedGames {
        add: Vec<String>,
        /// Whether the EAC entry comes with this plan. If not, because of an unknown MOK
        /// key: the plan asks to remove the one of akmods, see [`Warning::EacEntryLater`].
        entry: bool,
        /// Whether the kernel of Fedora also becomes the default one again: the factory keys
        /// sign no CachyOS kernel, and one is installed.
        fedora_default: bool,
    },
    /// Enrol the personal key, which signs the CachyOS kernel.
    Cachyos {
        add: Vec<String>,
        /// Whether this kernel comes. If not, because of the NVIDIA card, the key signs
        /// its driver "Performance".
        kernel: bool,
    },
}

impl Usage {
    /// What to add to the choices.
    pub fn add(&self) -> &[String] {
        match self {
            Self::ProtectedGames { add, .. } | Self::Cachyos { add, .. } => add,
        }
    }
}

/// What is on the machine, or will be once the plan is applied, is needed to start it,
/// and would be refused by Secure Boot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct NotReady {
    /// A modification, or a leftover.
    pub id: String,
    pub reason: NotReadyReason,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum NotReadyReason {
    /// It signs what is installed, or brings the kernel of Fedora back by default, and is
    /// not done.
    ToDo,
    /// This kernel is installed, and Secure Boot would not let it start.
    Incompatible,
    /// This kernel is installed and signed, but refuses the driver of the NVIDIA card with
    /// Secure Boot.
    RefusesDriver,
    /// This driver was built here before the personal key: the firmware has no key that
    /// signs it.
    OtherKey,
    /// This driver is applied, but no key that it needs is enrolled, nor would be.
    MissingKey,
    /// This leftover is a driver that another source brought: which key signed it is
    /// not known.
    UnknownSigner,
    /// Whether it is applied, or whether a key of the firmware signed it, is unknown.
    Undetermined,
}

#[derive(Debug)]
pub struct Retained<'a> {
    pub modification: &'a Modification,
    pub reason: RetainedReason,
    pub state: State,
}

impl Retained<'_> {
    /// Whether its commands are to run.
    pub fn to_run(&self) -> bool {
        self.state.to_run()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RetainedReason {
    Essential,
    UsefulToEveryone,
    SelectedByDefault,
    /// Already applied, it stays the first of its group of exclusive choices. Or it is an
    /// installed CachyOS kernel.
    AlreadyApplied,
    /// These detections make it the first of its group.
    PreferredWith {
        detections: Vec<Detection>,
    },
    /// Nothing else decides: it is the first of its group that is possible.
    FirstOfGroup,
    /// These installed kernels cannot be used with Secure Boot, and one of them may be the
    /// default one.
    RefusedKernels(RefusedKernels),
    /// The user added it.
    Chosen,
    /// The user added a modification that needs it.
    RequiredBy {
        choice: String,
    },
    /// Applied for these retained modifications, and not by itself.
    NeededBy {
        modifications: Vec<String>,
    },
    MadeForDesktop(Desktop),
    /// These detections make it useful.
    Detected {
        detections: Vec<Detection>,
    },
}

#[derive(Debug)]
pub struct Excluded<'a> {
    pub modification: &'a Modification,
    /// The main reason.
    pub reason: ExcludedReason,
    /// All the others: removing the main one would not be enough.
    pub other_reasons: Vec<ExcludedReason>,
    /// Absent if the modification neither suits the machine nor excludes one
    /// that does: it is not checked.
    pub state: Option<State>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExcludedReason {
    OtherDesktop {
        desktops: Vec<Desktop>,
    },
    /// These necessary detections are absent.
    NotDetected {
        detections: Vec<Detection>,
    },
    /// One of these detections is needed, and all are absent.
    NoneDetected {
        detections: Vec<Detection>,
    },
    /// These detections are present and rule it out.
    RuledOut {
        detections: Vec<Detection>,
        /// If the user adds it all the same, this modification comes with it and
        /// ends them.
        lifted_by: Option<String>,
    },
    /// These detections gave no answer.
    Undetermined {
        detections: Vec<Detection>,
    },
    /// Optional, and not selected at first.
    NotSelected,
    /// Applied on demand, and nothing retained needs it.
    NotRequired,
    /// It would be retained, but this key can only be enrolled while the firmware
    /// is in Setup Mode, and it is this key or depends on it. It is set aside, and
    /// this is its only reason.
    AwaitingSetupMode {
        key: String,
    },
    /// It is this key or depends on it, and reaching the Setup Mode could keep this
    /// computer from starting. Only adding the key itself lifts this, which is its
    /// only reason.
    RiskySetupMode {
        key: String,
    },
    /// It would be retained, but this local key, which this plan asks to enrol, is not confirmed
    /// yet, and it is a CachyOS kernel, or would replace something that works: see
    /// [`Warning::LocalKeyFirst`]. Or it depends on what waits so. This is its only reason.
    AwaitingLocalKey {
        key: String,
    },
    /// It needs this key, which nothing enrols unless the user asks for this modification.
    KeyOnRequest {
        key: String,
        /// The personal key: the firmware is in Setup Mode, see [`Warning::UsageToChoose`], or has
        /// to be. If not, the local key, on the MOK screen: it takes two passes.
        setup_mode: bool,
    },
    /// Its commands would undo these, which were just applied and wait for a restart that
    /// has not happened. Until then, it only comes if the user asks for it.
    UndoesBeforeRestart {
        undone: Vec<String>,
    },
    /// The kernel in use does not have the module of the NVIDIA driver, see
    /// [`Warning::DriverModuleMissing`]. It would be retained, and this is its only reason.
    DriverModuleMissing,
    /// The user refused it.
    Refused,
    /// Only one modification of its group can be retained: this one.
    OtherChoice {
        retained: String,
    },
    /// The first of its group is left out because of a refusal: it, or what it
    /// needs. Refusing one never brings another, which the user can add.
    NoSubstitute {
        preselected: String,
    },
    /// This one of its group is applied, although the plan cannot retain it. It
    /// is never replaced unless the user adds another one.
    OtherApplied {
        applied: String,
    },
    /// This leftover takes the place of its group, or perhaps does: its check
    /// may have given no answer. It is never replaced unless the user adds a
    /// modification of the group.
    LeftoverInPlace {
        leftover: String,
    },
    /// This leftover takes the place of its group, as above, and the commands of
    /// this modification are not made to replace it.
    UnsupportedReplacement {
        leftover: String,
    },
    /// These retained modifications cannot be with it. Or this driver, which is there, see
    /// [`Warning::KernelNeedsDriver`].
    Incompatible {
        with: Vec<String>,
    },
    /// These leftovers cannot be with it, and are there, or perhaps there if
    /// their check gave no answer. It is only retained if the user asks for it.
    LeftoverIncompatible {
        leftovers: Vec<String>,
    },
    /// These prerequisites are not retained, and would not come with it.
    MissingPrerequisites {
        missing: Vec<String>,
    },
    /// One of these prerequisites is needed: none is retained, and none would
    /// come with it.
    NoAlternativePrerequisite {
        candidates: Vec<String>,
    },
}

/// What becomes of a leftover.
#[derive(Debug)]
pub struct PlannedLeftover<'a> {
    pub leftover: &'a Leftover,
    pub outcome: LeftoverOutcome,
}

impl PlannedLeftover<'_> {
    /// Whether its own commands are to run.
    pub fn to_run(&self) -> bool {
        matches!(self.outcome, LeftoverOutcome::OwnAction { .. })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LeftoverOutcome {
    /// The commands of this retained modification replace it.
    Replaced {
        by: String,
    },
    /// Its check gave no answer. If it is there, the commands of this retained
    /// modification replace it.
    ReplacedIfPresent {
        by: String,
        reason: UndeterminedReason,
    },
    /// The commands of this retained modification of its group are to run, but
    /// they are not made to replace it. Nobody can say that it stays.
    Uncertain {
        by: String,
        /// Why its check gave no answer, unless it was found.
        undetermined: Option<UndeterminedReason>,
    },
    /// Its own commands replace or remove it.
    OwnAction {
        kind: ActionKind,
        /// The detections whose absence allows it.
        absent: Vec<Detection>,
    },
    LeftInPlace(LeftInPlaceReason),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LeftInPlaceReason {
    /// It was found, and the catalogue has no action for it.
    OnlyReported,
    /// The modification that replaces it is not retained, for this main reason.
    ReplacementExcluded { by: String, reason: ExcludedReason },
    /// The modification that replaces it is already done: its commands are not
    /// to run.
    ReplacementDone { by: String },
    /// It was found, and only the user can replace it, by adding one of these
    /// modifications. Never empty.
    OnlyOnRequest { candidates: Vec<String> },
    /// It was found, and this repository updates it: once the plan is applied,
    /// Pixodrome does not filter the repository.
    KeepsRepositoryWhole { repository: String },
    /// It was found, and this repository updates it. A filter of Pixodrome may
    /// already be there: only this modification lifts it, and it is not retained.
    PerhapsFiltered { repository: String, by: String },
    /// Its check gave no answer, and nothing in the plan would replace it.
    Undetermined(UndeterminedReason),
    /// The user refused its own commands.
    Refused,
    /// Its own commands wait for the NVIDIA driver, see [`Warning::DriverModuleMissing`].
    DriverModuleMissing,
    /// These detections are present: the machine may use it.
    RuledOut { detections: Vec<Detection> },
    /// These detections gave no answer: the machine may use it.
    UndeterminedDetections { detections: Vec<Detection> },
}

/// Pure: the same inputs always give the same plan, without any access to the
/// system. The plan can thus follow each choice without a new analysis.
pub fn compute_plan<'a>(
    catalogue: &'a Catalogue,
    analysis: &Analysis,
    choices: &Choices,
) -> Result<Plan<'a>, ChoiceError> {
    let choices = &cachyos::follow_hardware(choices, catalogue, analysis);
    check_choices(catalogue, choices)?;
    let resolution = Resolution::new(catalogue, analysis, choices);
    let needs_driver = NeedsDriver::find(&resolution)?;
    let choices = needs_driver.as_ref().map_or(choices, |needs| &needs.others);
    let resolution = Resolution::new(catalogue, analysis, choices);
    let (without_additions, _) = resolution.preselect(resolution.essentials.clone());
    let (selection, given_up) = resolution.preselect(resolution.follow_choices()?);

    let awaiting = resolution.awaiting_setup_mode(&selection);
    let ready = selection.without(&awaiting);
    let next_pass = NextPass::new(&resolution, &ready);
    let ready = match &next_pass {
        Some(next) => ready.keeping(|m| !next.has(m)),
        None => ready,
    };
    let refused_kernels = resolution.kernels_left_refused(&ready);
    let repair = resolution.repair(refused_kernels.as_ref(), &ready);
    let (selection, ready) = match repair {
        Some(repair) => (selection.with(repair), ready.with(repair)),
        None => (selection, ready),
    };

    // Until the driver works, only what repairs it.
    let wanted = ready;
    let to_run = |m: &Modification| wanted.contains(&m.id) && analysis.state(m).to_run();
    let ready = match &analysis.missing_module {
        Some(_) => {
            let repair = repair_of_driver(catalogue, analysis, to_run);
            wanted.keeping(|m| !to_run(m) || repair.contains(m.id.as_str()))
        }
        None => wanted.clone(),
    };

    let is_retained = |m: &Modification| ready.contains(&m.id);
    let retained: Vec<_> = resolution
        .in_order(&selection)
        .filter(|modification| is_retained(modification))
        .map(|modification| Retained {
            modification,
            reason: match selection.choice_behind(&modification.id) {
                Some(choice) if choice == modification.id => RetainedReason::Chosen,
                Some(choice) if !without_additions.contains(&modification.id) => {
                    RetainedReason::RequiredBy {
                        choice: choice.into(),
                    }
                }
                _ if let Some(refused) = refused_kernels
                    .as_ref()
                    .filter(|_| repair.is_some_and(|repair| repair.id == modification.id)) =>
                {
                    RetainedReason::RefusedKernels(refused.clone())
                }
                _ if modification.on_demand
                    || !resolution.is_preselected(modification)
                        && modification.choice.is_none() =>
                {
                    RetainedReason::NeededBy {
                        modifications: resolution.dependents(modification, &selection),
                    }
                }
                _ => preselection_reason(modification, analysis),
            },
            state: analysis.state(modification),
        })
        .collect();
    let excluded: Vec<_> = catalogue
        .modifications
        .iter()
        .filter(|modification| !is_retained(modification))
        .filter(|modification| !cachyos::is_for_others(modification, catalogue, analysis))
        .filter_map(|modification| {
            let mut keys = awaiting.iter().filter(|a| a.contains(&modification.id));
            let reasons = match keys.next() {
                Some(Awaiting { key, .. }) => {
                    let id = key.id.clone();
                    vec![if resolution.is_risk_avoided(key) {
                        ExcludedReason::RiskySetupMode { key: id }
                    } else {
                        ExcludedReason::AwaitingSetupMode { key: id }
                    }]
                }
                None if let Some(next) = next_pass.as_ref().filter(|n| n.has(modification)) => {
                    let key = next.key.id.clone();
                    vec![ExcludedReason::AwaitingLocalKey { key }]
                }
                None if wanted.contains(&modification.id) => {
                    vec![ExcludedReason::DriverModuleMissing]
                }
                None if let Some(reason) =
                    needs_driver.as_ref().and_then(|n| n.reason(modification)) =>
                {
                    vec![reason]
                }
                None => resolution.excluded_reasons(modification, &selection, &ready, &given_up),
            };
            let mut reasons = reasons.into_iter();
            Some(Excluded {
                modification,
                reason: reasons.next()?,
                other_reasons: reasons.collect(),
                state: is_relevant(modification, catalogue, analysis)
                    .then(|| analysis.state(modification)),
            })
        })
        .collect();
    let leftovers = planned_leftovers(&resolution, &ready, &excluded);
    let mut warnings = resolution.warnings(&ready, &awaiting, next_pass.as_ref(), refused_kernels);
    // Installed, it may be retained without being asked for.
    let is_left_out = |_: &&NeedsDriver| !ready.modifications().any(|m| m.unsigned_kernel);
    let needs_driver = needs_driver.as_ref().filter(is_left_out);
    warnings.extend(needs_driver.map(|needs| needs.warning.clone()));
    warnings.extend(leftovers.iter().filter_map(|planned| {
        let LeftoverOutcome::Uncertain { by, .. } = &planned.outcome else {
            return None;
        };
        let (leftover, by) = (planned.leftover.id.clone(), by.clone());
        Some(Warning::UnsupportedReplacement { leftover, by })
    }));
    if let Some(missing) = &analysis.missing_module {
        // It comes once the driver works, and its answer would change nothing before.
        warnings.retain(|warning| !matches!(warning, Warning::UsageToChoose { .. }));
        let mut drivers = retained.iter().filter(|r| r.to_run());
        let repair = drivers.find(|r| is_driver(r.modification));
        let repair = repair.map(|retained| retained.modification.id.clone());
        let possible = catalogue
            .modifications
            .iter()
            .filter(|m| repair.is_none() && is_driver(m) && resolution.possible(&m.id).is_some());
        let missing = Warning::DriverModuleMissing {
            kernels: missing.kernels.clone(),
            drivers: possible.map(|m| m.id.clone()).collect(),
            repair,
        };
        warnings.insert(0, missing);
    }
    Ok(Plan {
        // What it changes once the driver works.
        secure_boot: SecureBoot::new(catalogue, &analysis.with_its_driver(), choices),
        warnings,
        retained,
        excluded,
        leftovers,
    })
}

/// In the order of the catalogue, without those that are absent.
fn planned_leftovers<'a>(
    resolution: &Resolution<'a, '_>,
    selection: &Selection<'a>,
    excluded: &[Excluded],
) -> Vec<PlannedLeftover<'a>> {
    let outcome = |leftover| match resolution.analysis.presence(leftover) {
        Presence::Absent => None,
        Presence::Found => Some(found_outcome(leftover, resolution, selection, excluded)),
        Presence::Undetermined(reason) => Some(undetermined_outcome(
            leftover, resolution, selection, reason,
        )),
    };
    let leftovers = resolution.catalogue.leftovers.iter();
    leftovers
        .filter_map(|leftover| {
            Some(PlannedLeftover {
                leftover,
                outcome: outcome(leftover)?,
            })
        })
        .collect()
}

/// What becomes of a leftover that is there.
fn found_outcome<'a>(
    leftover: &'a Leftover,
    resolution: &Resolution<'a, '_>,
    selection: &Selection<'a>,
    excluded: &[Excluded],
) -> LeftoverOutcome {
    let disposition = &leftover.disposition;
    LeftoverOutcome::LeftInPlace(
        match (disposition, resolution.takeover(leftover, selection)) {
            (Disposition::OwnAction(action), _) => {
                let refused = resolution.choices.refused.contains(&leftover.id);
                return own_outcome(action, refused, resolution.analysis);
            }
            (_, Some(Takeover::Replaced(by))) => {
                return LeftoverOutcome::Replaced { by: by.into() };
            }
            (_, Some(Takeover::Unsupported(by))) => {
                return LeftoverOutcome::Uncertain {
                    by: by.into(),
                    undetermined: None,
                };
            }
            (Disposition::Reported, None) => LeftInPlaceReason::OnlyReported,
            (Disposition::ReplacedBy(by), None) => {
                let by = by.clone();
                if selection.contains(&by) {
                    LeftInPlaceReason::ReplacementDone { by }
                } else {
                    let excluded = excluded.iter().find(|e| e.modification.id == by);
                    // The plan does not name what is applied on demand and that nothing needs.
                    let reason = excluded.map_or(ExcludedReason::NotRequired, |e| e.reason.clone());
                    LeftInPlaceReason::ReplacementExcluded { by, reason }
                }
            }
            (Disposition::ReplacedOnRequestBy(ids), None) => {
                let mut waiting = excluded.iter().filter(|e| {
                    ids.contains(&e.modification.id)
                        && matches!(
                            e.reason,
                            ExcludedReason::AwaitingSetupMode { .. }
                                | ExcludedReason::RiskySetupMode { .. }
                                | ExcludedReason::AwaitingLocalKey { .. }
                        )
                });
                if let Some(by) = ids.iter().find(|id| selection.contains(id)) {
                    LeftInPlaceReason::ReplacementDone { by: by.clone() }
                } else if let Some(waiting) = waiting.next() {
                    LeftInPlaceReason::ReplacementExcluded {
                        by: waiting.modification.id.clone(),
                        reason: waiting.reason.clone(),
                    }
                } else {
                    let possible = ids.iter().filter(|id| resolution.possible(id).is_some());
                    let candidates: Vec<_> = possible.cloned().collect();
                    if candidates.is_empty() {
                        LeftInPlaceReason::OnlyReported
                    } else {
                        LeftInPlaceReason::OnlyOnRequest { candidates }
                    }
                }
            }
            (
                Disposition::KeepsWhole {
                    repository,
                    filtered_by,
                },
                None,
            ) => {
                let repository = repository.clone();
                if resolution.is_ensured(filtered_by, selection) {
                    LeftInPlaceReason::KeepsRepositoryWhole { repository }
                } else {
                    LeftInPlaceReason::PerhapsFiltered {
                        repository,
                        by: filtered_by.clone(),
                    }
                }
            }
        },
    )
}

/// What becomes of a leftover that is perhaps there. Its own commands never run
/// on a guess, but those of the retained modifications do run.
fn undetermined_outcome<'a>(
    leftover: &'a Leftover,
    resolution: &Resolution<'a, '_>,
    selection: &Selection<'a>,
    reason: UndeterminedReason,
) -> LeftoverOutcome {
    match resolution.takeover(leftover, selection) {
        Some(Takeover::Replaced(by)) => LeftoverOutcome::ReplacedIfPresent {
            by: by.into(),
            reason,
        },
        Some(Takeover::Unsupported(by)) => LeftoverOutcome::Uncertain {
            by: by.into(),
            undetermined: Some(reason),
        },
        None => LeftoverOutcome::LeftInPlace(LeftInPlaceReason::Undetermined(reason)),
    }
}

/// What becomes of a leftover that has its own commands. The refusal comes
/// first, so that the plan always says that it was heard.
fn own_outcome(action: &OwnAction, refused: bool, analysis: &Analysis) -> LeftoverOutcome {
    let having = |answer| -> Vec<Detection> {
        let detections = action.when_none.iter().copied();
        detections
            .filter(|detection| analysis.detection(*detection) == answer)
            .collect()
    };
    let (present, open) = (having(Answer::Yes), having(Answer::Undetermined));
    LeftoverOutcome::LeftInPlace(if refused {
        LeftInPlaceReason::Refused
    } else if !present.is_empty() {
        LeftInPlaceReason::RuledOut {
            detections: present,
        }
    } else if !open.is_empty() {
        LeftInPlaceReason::UndeterminedDetections { detections: open }
    } else if analysis.missing_module.is_some() {
        LeftInPlaceReason::DriverModuleMissing
    } else {
        return LeftoverOutcome::OwnAction {
            kind: action.kind,
            absent: action.when_none.clone(),
        };
    })
}

/// What is wrong with the choices on every machine.
fn check_choices(catalogue: &Catalogue, choices: &Choices) -> Result<(), ChoiceError> {
    let has_own_action = |id: &str| {
        let mut leftovers = catalogue.leftovers.iter();
        leftovers.any(|leftover| leftover.id == id && leftover.own_action().is_some())
    };
    let mut refused = choices.refused.iter().filter(|id| !has_own_action(id));
    for id in choices.added.iter().chain(&mut refused) {
        let mut modifications = catalogue.modifications.iter();
        let Some(modification) = modifications.find(|m| m.id == *id) else {
            return Err(ChoiceError::Unknown { id: id.clone() });
        };
        if !choices.refused.contains(id) {
            continue;
        }
        if modification.mode == Mode::Essential {
            return Err(ChoiceError::EssentialRefused { id: id.clone() });
        }
        if choices.added.contains(id) {
            return Err(ChoiceError::AddedAndRefused { id: id.clone() });
        }
    }
    Ok(())
}

/// Why it is retained without being asked for.
fn preselection_reason(modification: &Modification, analysis: &Analysis) -> RetainedReason {
    if cachyos::is_installed(modification, analysis) {
        return RetainedReason::AlreadyApplied;
    }
    if modification.choice.is_some() {
        if analysis.state(modification).is_applied() {
            return RetainedReason::AlreadyApplied;
        }
        if is_preferred(modification, analysis) {
            return RetainedReason::PreferredWith {
                detections: modification.default_when.clone(),
            };
        }
        if modification.mode == Mode::Optional && !modification.default {
            return RetainedReason::FirstOfGroup;
        }
    }
    let detections: Vec<_> = [&modification.when, &modification.when_any]
        .into_iter()
        .flatten()
        .copied()
        .filter(|detection| analysis.detection(*detection) == Answer::Yes)
        .collect();
    match modification.mode {
        Mode::Essential => RetainedReason::Essential,
        Mode::Optional => RetainedReason::SelectedByDefault,
        Mode::Auto if !detections.is_empty() => RetainedReason::Detected { detections },
        Mode::Auto if modification.desktops.is_empty() => RetainedReason::UsefulToEveryone,
        Mode::Auto => RetainedReason::MadeForDesktop(analysis.desktop),
    }
}
