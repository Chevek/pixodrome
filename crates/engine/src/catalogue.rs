//! Reads `modifications.toml`, whose head describes each field, and refuses a catalogue that
//! breaks a rule.

use std::fmt;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use toml::{Table, Value};

use crate::downloaded_file::{is_file_name, is_official_page};
use crate::role::check_roles;
use crate::{
    DataPath, Desktop, Detection, DownloadedFile, GuidedStep, LeftoverRole, License, Notice, Role,
    UserData,
};

/// The only version of the file format that is understood.
const FORMAT: i64 = 1;

/// The category of software, the only one with rules of its own.
const SOFTWARE: &str = "software";

/// The fields that only software has.
const OF_UNINSTALLATION: [&str; 8] = [
    "uninstall_summary",
    "uninstall_commands",
    "uninstall_user_commands",
    "uninstall_removes",
    "uninstall_erases",
    "uninstall_notices",
    "check_open",
    "user_data",
];

/// The fields of `guided = "downloaded-file"`.
const OF_DOWNLOADED_FILE: [&str; 6] = [
    "file_page",
    "file_names",
    "check_file",
    OF_LICENSE[0],
    OF_LICENSE[1],
    OF_LICENSE[2],
];

/// Those of a license, which comes in this file: all of them or none.
const OF_LICENSE: [&str; 3] = ["space_needed", "prepare_file", "accepted_license"];

/// They held the rules about the kernel, the driver and the key before `role` (docs/adr/0011):
/// refused like any unknown field, but whoever still writes one learns where its meaning went.
const FORMER_FIELDS: [&str; 10] = [
    "before_secure_boot",
    "default_when",
    "needs_setup_mode",
    "prefers",
    "prefers_when",
    "replaces",
    "requires_if_secure_boot",
    "ruled_out_unless",
    "undoes",
    "unsigned_kernel",
];

/// The modifications Pixodrome knows how to apply and the leftovers it knows how
/// to recognise, in the order of the file.
#[derive(Debug)]
pub struct Catalogue {
    pub modifications: Vec<Modification>,
    pub leftovers: Vec<Leftover>,
}

/// What may already be on the machine, in a form that the catalogue would not
/// install. Its origin is unknown.
#[derive(Debug)]
pub struct Leftover {
    /// Never the one of a modification.
    pub id: String,
    /// What it is for the decision about the kernel, the driver and the key.
    pub role: Option<LeftoverRole>,
    pub title: String,
    /// What it is, whether it was found or not.
    pub explanation: String,
    /// The group of exclusive choices whose place it takes: as long as it is
    /// there, none of the group is retained unless the user adds it.
    pub choice: Option<String>,
    /// Modifications that cannot be applied with it: as long as it is there,
    /// they are only retained if the user asks for them.
    pub conflicts: Vec<String>,
    /// Succeeds if it is present; changes nothing.
    pub check: String,
    pub disposition: Disposition,
    /// Only for another form of the software that it names: the command with which the user removes
    /// it. Pixodrome never runs it.
    pub removed_with: Option<String>,
    /// The software whose uninstallation removes this other form of it too.
    pub uninstalled_as: Option<String>,
}

/// What the catalogue provides for a leftover: one thing only.
#[derive(Debug)]
pub enum Disposition {
    /// Nothing: it is only reported.
    Reported,
    /// The commands of this modification replace it, if it is retained and to
    /// run.
    ReplacedBy(String),
    /// The commands of each of these modifications, of its group or software, replace it, once
    /// the user has added one of them and if it is to run.
    ReplacedOnRequestBy(Vec<String>),
    /// This software counts as installed: nothing replaces this form of it, nor installs another
    /// one next to it.
    CountsAs(String),
    OwnAction(OwnAction),
    KeepsWhole {
        /// The repository that updates it, and that Pixodrome does not filter as
        /// long as it is there.
        repository: String,
        /// The modification that sets the filter on a new machine, and lifts it
        /// if this leftover came later.
        filtered_by: String,
    },
}

impl Leftover {
    /// Whether it is a CachyOS kernel, as [`Modification::is_cachyos_kernel`].
    pub fn is_cachyos_kernel(&self) -> bool {
        self.role == Some(LeftoverRole::OtherCachyos)
    }

    /// The modifications whose commands are known to replace it.
    pub(crate) fn replacements(&self) -> &[String] {
        match &self.disposition {
            Disposition::ReplacedBy(id) => std::slice::from_ref(id),
            Disposition::ReplacedOnRequestBy(ids) => ids,
            Disposition::Reported
            | Disposition::CountsAs(_)
            | Disposition::OwnAction(_)
            | Disposition::KeepsWhole { .. } => &[],
        }
    }

    /// Whether it is this software, in another form than the one of the catalogue, that only the user
    /// removes.
    pub(crate) fn is_form_of(&self, software: &str) -> bool {
        let is_named = |ids: &[String]| ids.iter().any(|id| id == software);
        self.removed_with.is_some()
            && (is_named(self.replacements())
                || is_named(&self.conflicts)
                || self.counts_as() == Some(software))
    }

    /// The software that is installed if this leftover is there.
    pub fn counts_as(&self) -> Option<&str> {
        match &self.disposition {
            Disposition::CountsAs(id) => Some(id),
            _ => None,
        }
    }

    /// What it does by itself, with its own commands.
    pub fn own_action(&self) -> Option<&OwnAction> {
        match &self.disposition {
            Disposition::OwnAction(action) => Some(action),
            _ => None,
        }
    }
}

/// Planned by itself; the user can refuse it by the identifier of the leftover.
#[derive(Debug)]
pub struct OwnAction {
    pub kind: ActionKind,
    /// Detections that must all be absent.
    pub when_none: Vec<Detection>,
    /// One plain sentence: what its commands do.
    pub summary: String,
    /// Run as root. Those that remove a leftover fail if that would take
    /// another package with it.
    pub commands: String,
    /// The same as for a modification.
    pub removes: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ActionKind {
    /// Its commands install something in its place.
    Replace,
    Remove,
}

/// A warning about one of `requires_any`, such as the only graphics card that it could use.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NoticeIfOnly {
    /// Said if the plan has this one, and none of the others.
    pub id: String,
    pub says: String,
}

#[derive(Debug)]
pub struct Modification {
    pub id: String,
    /// The step that it carries out in the decision about the kernel, the driver and the key.
    pub role: Option<Role>,
    pub mode: Mode,
    pub category: Option<String>,
    /// Whether an optional modification is selected at first.
    pub default: bool,
    /// Software that brings this one with it, unless the user refuses it.
    pub selected_with: Option<String>,
    /// The same, but it installs without this software, which has no commands for root: it cannot
    /// require it. Uninstalling this software uninstalls this one too.
    pub accompanies: Option<String>,
    /// The group of which only one modification can be retained.
    pub choice: Option<String>,
    /// Applied only if a retained modification requires it.
    pub on_demand: bool,
    /// The desktops concerned; empty means all of them.
    pub desktops: Vec<Desktop>,
    /// Detections that are all necessary.
    pub when: Vec<Detection>,
    /// Detections of which one is enough.
    pub when_any: Vec<Detection>,
    /// Detections that must all be absent.
    pub when_none: Vec<Detection>,
    /// Modifications to apply before.
    pub requires: Vec<String>,
    /// At least one of these must be applied before.
    pub requires_any: Vec<String>,
    /// What enrols the key that signs what it brings: with Secure Boot, on or to be turned back on,
    /// it must be applied before. Not a field of the file: it follows from the roles.
    pub signed_by: Option<String>,
    /// With an NVIDIA card that has a driver, or perhaps one, at least one of these must be
    /// applied before.
    pub requires_if_nvidia: Vec<String>,
    /// Software that does nothing without a module of the kernel, which Secure Boot may refuse:
    /// `software_module.rs`.
    pub needs_module: bool,
    /// Modifications that cannot be applied with it.
    pub conflicts: Vec<String>,
    pub title: String,
    /// What a Windows user knows it as.
    pub windows: String,
    /// Warning to read before choosing.
    pub notice: Option<String>,
    /// The same, only on some computers: see [`NoticeIfOnly`].
    pub notice_if_only: Option<NoticeIfOnly>,
    /// The page that documents it.
    pub source: Option<String>,
    /// The part of it that only the user can do.
    pub guided: Option<GuidedStep>,
    /// Succeeds if the modification is already applied; changes nothing.
    pub check: Option<String>,
    /// The check reads what only root can read.
    pub check_needs_root: bool,
    /// What the plan runs in its place, without root: it compares with what root left for
    /// everyone. Unless it says yes or no, the plan leaves the answer to root.
    pub check_without_root: Option<String>,
    /// The check can also report an available update, or that it could not look
    /// for one. The modification is then applied.
    pub check_reports_updates: bool,
    /// Prints the parts that are missing, one on each line, once `check` has found it: its commands
    /// go on when one of them fails. Same rights as `check`.
    pub check_parts: Option<String>,
    /// Succeeds if something changed since its commands last ran, that may explain why these parts are
    /// missing: they then run again without being asked for. Same rights as `check`.
    pub check_lost: Option<String>,
    /// One plain sentence: what all its commands do.
    pub summary: String,
    /// Run as root. `None` if root has nothing to do.
    pub commands: Option<String>,
    /// The packages that its root commands may remove, or replace by one of
    /// another name. A final `*` stands for the end of a name. DNF may remove no
    /// other (docs/adr/0007).
    pub removes: Vec<String>,
    /// Run in the session of the user, without root.
    pub user_commands: Option<String>,
    /// When its effect starts. Absent: at once.
    pub takes_effect: Option<TakesEffect>,
    /// To say once it is there.
    pub afterwards: Option<Afterwards>,
    /// A problem that prevents it from working on this computer, and that it does not explain itself.
    /// The plan says it if it is there, and [`notices_here`](crate::notices_here) once it was applied.
    pub notice_once_there: Option<Notice>,
    /// What else the user must know once it was applied. To say with
    /// [`notices_here`](crate::notices_here).
    pub applied_notices: Vec<Notice>,
    /// Left undone or half done, it could leave the machine without a display or
    /// unable to start: no restart is proposed then.
    pub needed_to_start: bool,
    /// Succeeds if what the commands asked for is recorded and only waits for the
    /// restart, which `check` cannot confirm before. Always run as root.
    pub check_pending: Option<String>,
    /// Fails if it is applied, but signed by a key that the firmware does not trust:
    /// Secure Boot would refuse it. Same rights as `check`.
    pub check_signer: Option<String>,
    /// Succeeds if it is to do, but on the machine all the same: incomplete, such as a
    /// driver without its module. Same rights as `check`.
    pub check_in_place: Option<String>,
    /// Run if the machine does not have it: whether it brings a kernel older than those of
    /// the machine. 0: no, 10: yes, and it prints both versions, 11 or 12: unknown. Same
    /// rights as `check`.
    pub check_older_kernel: Option<String>,
    /// Succeeds, as root and just before the commands, if they will ask the MOK
    /// screen for something. They then read on their input the code to type there.
    pub mok_request: Option<String>,
    /// Succeeds if the user has turned off all the extensions of GNOME: this one
    /// is applied, but has no effect as long as that choice stays. Same rights as
    /// `check`.
    pub check_extensions_off: Option<String>,
    /// How to uninstall it. Each software has it, and nothing else does (docs/adr/0013).
    pub uninstall: Option<Uninstall>,
}

/// How software leaves the computer, with what came for it alone. Its commands never touch the
/// data of the user.
#[derive(Debug)]
pub struct Uninstall {
    /// One plain sentence: what its commands do.
    pub summary: String,
    /// Run as root. `None` if root has nothing to do.
    pub commands: Option<String>,
    /// The packages that leave. The same as [`Modification::removes`]: a package that needs one of
    /// them, and that is not here, blocks the transaction.
    pub removes: Vec<String>,
    /// Run in the session of the user, without root, once those of root have succeeded.
    pub user_commands: Option<String>,
    /// What its commands erase by themselves, with all that is inside: it is not uninstalled if data
    /// of the user are there. As long as some of it is there, it can be uninstalled, even if its check
    /// no longer finds it. Not what only DNF or Flatpak removes.
    pub erases: Vec<DataPath>,
    /// What else the user must know. To say with [`notices_here`](crate::notices_here).
    pub notices: Vec<Notice>,
    /// Succeeds if it is open: it is not uninstalled then. Same rights as `check`.
    pub check_open: Option<String>,
    /// What the user may have put in it, and that stays. To look for with
    /// [`user_data`](crate::user_data).
    pub user_data: Vec<UserData>,
    /// The checks of its other forms that its commands remove too: each succeeds if that form is
    /// there. Not a field of the file: it follows from the leftovers.
    pub other_forms: Vec<String>,
}

impl Modification {
    /// Whether it installs an application that the user chooses: the interfaces show it apart.
    pub fn is_software(&self) -> bool {
        self.category.as_deref() == Some(SOFTWARE)
    }

    /// The software that brings this one with it, unless the user refuses it.
    pub(crate) fn comes_with(&self) -> Option<&str> {
        let accompanied = self.accompanies.as_deref();
        self.selected_with.as_deref().or(accompanied)
    }

    fn can_accompany(&self, other: &Self) -> bool {
        let needed = [&self.requires, &self.requires_any, &self.requires_if_nvidia];
        self.is_software()
            && other.is_software()
            && self.id != other.id
            && self.selected_with.is_none()
            && !needed.iter().any(|ids| ids.contains(&other.id))
    }

    /// Whether it installs a CachyOS kernel, that no key of the firmware has signed: Secure Boot
    /// only lets it start once the local key has.
    pub fn is_cachyos_kernel(&self) -> bool {
        self.role.is_some_and(Role::is_cachyos_kernel)
    }

    /// Whether it is a driver "Protected Games", that Secure Boot accepts.
    pub(crate) fn is_driver_for_secure_boot(&self) -> bool {
        self.role.is_some_and(Role::is_protected_driver)
    }

    /// Whether its commands undo this other one.
    pub(crate) fn undoes(&self, other: &Self) -> bool {
        let roles = self.role.zip(other.role);
        roles.is_some_and(|(role, other)| role.undoes().contains(&other))
    }
}

/// What an application can run: a modification or a leftover of the catalogue, with
/// its commands.
#[derive(Debug, Clone, Copy)]
pub enum Step<'a> {
    Modification(&'a Modification),
    /// A leftover with its own commands.
    Leftover(&'a Leftover, &'a OwnAction),
    /// Software that leaves: never in a plan, only asked for apart (docs/adr/0013).
    Uninstall(&'a Modification, &'a Uninstall),
}

impl<'a> Step<'a> {
    pub fn id(&self) -> &'a str {
        match self {
            Self::Modification(modification) | Self::Uninstall(modification, _) => &modification.id,
            Self::Leftover(leftover, _) => &leftover.id,
        }
    }

    /// Run as root. `None` if root has nothing to do.
    pub fn commands(&self) -> Option<&'a str> {
        match self {
            Self::Modification(modification) => modification.commands.as_deref(),
            Self::Leftover(_, action) => Some(&action.commands),
            Self::Uninstall(_, uninstall) => uninstall.commands.as_deref(),
        }
    }

    /// Run in the session of the user, without root, once those of root have succeeded.
    pub fn user_commands(&self) -> Option<&'a str> {
        match self {
            Self::Modification(modification) => modification.user_commands.as_deref(),
            Self::Uninstall(_, uninstall) => uninstall.user_commands.as_deref(),
            Self::Leftover(..) => None,
        }
    }

    /// Whether root runs a part of it. Without any such step, an application needs neither a
    /// password nor the preliminary update.
    pub fn needs_root(&self) -> bool {
        self.commands().is_some()
    }

    /// The packages that its commands may remove.
    pub fn removes(&self) -> &'a [String] {
        match self {
            Self::Modification(modification) => &modification.removes,
            Self::Leftover(_, action) => &action.removes,
            Self::Uninstall(_, uninstall) => &uninstall.removes,
        }
    }
}

impl Catalogue {
    /// `None` in a catalogue that says nothing of the kernel, the driver and the key.
    pub(crate) fn with_role(&self, role: Role) -> Option<&Modification> {
        self.modifications.iter().find(|m| m.role == Some(role))
    }

    /// What this identifier names, unless it is a leftover without commands.
    pub fn step(&self, id: &str) -> Option<Step<'_>> {
        let modification = self.modifications.iter().find(|m| m.id == id);
        modification.map(Step::Modification).or_else(|| {
            let leftover = self.leftovers.iter().find(|l| l.id == id)?;
            Some(Step::Leftover(leftover, leftover.own_action()?))
        })
    }
}

/// What an applied modification waits for before it has an effect.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum TakesEffect {
    Restart,
    /// The user logs out, then in again. A restart does it too.
    NewSession,
}

/// What the user has to do to use it, which Pixodrome does not do.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Afterwards {
    /// Whole sentences: where the line goes, and where it must not.
    pub explanation: String,
    /// To copy as it is.
    pub line: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Mode {
    /// Cannot be refused.
    Essential,
    /// Retained unless refused.
    Auto,
    /// Chosen by the user.
    Optional,
}

/// Why a catalogue is refused.
#[derive(Debug)]
pub enum CatalogueError {
    /// It is not TOML; the message says where and why, and quotes the file.
    Syntax {
        error: Box<toml::de::Error>,
        /// Both counted from 1, the column in characters.
        line: usize,
        column: usize,
    },
    /// It breaks these rules: all of them, never empty.
    Invalid(Vec<Violation>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Violation {
    pub place: Place,
    pub rule: Rule,
}

/// The part of the catalogue that breaks a rule. An entry is named by its
/// identifier, or by `#` and its place among its kind if it has none.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Place {
    WholeFile,
    Modification(String),
    Leftover(String),
}

/// The rule that is broken.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Rule {
    UnknownFormat {
        found: i64,
    },
    UnknownField {
        field: String,
    },
    MissingField {
        field: String,
    },
    /// A value of the wrong type, or an unknown mode, desktop or detection.
    InvalidValue {
        field: String,
        message: String,
    },
    /// Another modification or leftover has the same identifier. Only the later
    /// one is refused, the leftovers coming after the modifications.
    DuplicateId,
    UnknownReference {
        field: String,
        id: String,
    },
    /// A prerequisite is not higher in the file.
    PrerequisiteBelow {
        field: String,
        id: String,
    },
    /// An essential modification needs one that the user can refuse: refusing
    /// it would drop the essential one.
    EssentialNeedsRefusable {
        field: String,
        id: String,
    },
    /// The other modification does not declare the conflict.
    OneSidedConflict {
        id: String,
    },
    /// An optional modification must say whether it is selected at first.
    MissingDefault,
    /// Only an optional modification can be selected at first.
    MisplacedDefault,
    /// The user alone chooses software.
    SoftwareNotOptional,
    /// This field would retain software that nobody asked for: `default`, or `choice`, whose
    /// first possible member is retained.
    SoftwareSelectedAtFirst {
        field: String,
    },
    /// Only software comes with other software, that its `requires` names.
    SelectedWithoutNeed {
        id: String,
    },
    /// Only software accompanies other software, and only if it does not need it.
    AccompaniesWrongly {
        id: String,
    },
    /// The rules about the module are only for software: a driver has its role.
    ModuleOutsideSoftware,
    /// Pixodrome uninstalls each software that it installs.
    SoftwareWithoutUninstallation,
    /// Only software may be there in another form: this field says something of one.
    OtherFormOutsideSoftware {
        field: String,
    },
    /// Only software is uninstalled.
    UninstallationOutsideSoftware {
        field: String,
    },
    /// Root would read this field, but it has no commands for root.
    RootFieldWithoutCommands {
        field: String,
    },
    /// Its root commands would run before what they need, which only has commands for the session.
    RootNeedsSession {
        field: String,
        id: String,
    },
    /// Only the commands of the session can have the file that the user downloads.
    DownloadedFileForRoot,
    /// This field describes the file of `guided = "downloaded-file"`.
    FileFieldOutsideGuidedStep {
        field: String,
    },
    /// Only what takes effect at the restart can wait for it.
    CheckPendingWithoutRestart,
    /// Only what the next start uses can prevent it.
    NeededToStartWithoutRestart,
    /// An extension is turned on by the commands of the session.
    CheckExtensionsOffWithoutUserCommands,
    /// Each of these fields of a leftover decides what becomes of it.
    SeveralOutcomes {
        fields: Vec<String>,
    },
    /// `removes` holds what is neither the name of a package nor its beginning
    /// followed by `*`.
    InvalidPackageName {
        name: String,
    },
    /// Only a modification of the same group replaces a leftover on request.
    OutsideGroup {
        field: String,
        id: String,
    },
    /// Some entries have a role, but none has this one: the decision could not carry it out.
    MissingRole {
        role: String,
    },
    /// Another entry higher in the file has the same role.
    DuplicateRole {
        role: String,
    },
}

impl fmt::Display for CatalogueError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Syntax { error, .. } => error.fmt(f),
            Self::Invalid(violations) => {
                let plural = if violations.len() == 1 { "" } else { "s" };
                write!(f, "{} error{plural}", violations.len())?;
                violations
                    .iter()
                    .try_for_each(|violation| write!(f, "\n- {violation}"))
            }
        }
    }
}

impl std::error::Error for CatalogueError {}

impl fmt::Display for Violation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.place {
            Place::WholeFile => {}
            Place::Modification(id) => write!(f, "{id}: ")?,
            Place::Leftover(id) => write!(f, "leftover {id}: ")?,
        }
        self.rule.fmt(f)
    }
}

impl fmt::Display for Rule {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownFormat { found } => {
                write!(f, "unknown format {found}, expected {FORMAT}")
            }
            Self::UnknownField { field } => {
                write!(f, "unknown field `{field}`")?;
                if FORMER_FIELDS.contains(&&**field) {
                    write!(f, ": what it said now follows from `role`")?;
                }
                Ok(())
            }
            Self::MissingField { field } => write!(f, "missing field `{field}`"),
            Self::InvalidValue { field, message } => write!(f, "invalid `{field}`: {message}"),
            Self::DuplicateId => write!(f, "this identifier is already used"),
            Self::UnknownReference { field, id } => {
                write!(f, "`{field}` names `{id}`, which does not exist")
            }
            Self::PrerequisiteBelow { field, id } => write!(
                f,
                "`{field}` names `{id}`, which must be placed higher in the file"
            ),
            Self::EssentialNeedsRefusable { field, id } => write!(
                f,
                "`{field}` names `{id}`, which is not essential: refusing it would drop this one"
            ),
            Self::OneSidedConflict { id } => {
                write!(
                    f,
                    "conflicts with `{id}`, which does not declare it in return"
                )
            }
            Self::MissingDefault => {
                write!(
                    f,
                    "missing `default`: an optional modification must have one"
                )
            }
            Self::MisplacedDefault => {
                write!(f, "`default` is only for optional modifications")
            }
            Self::SoftwareNotOptional => write!(f, "software must be optional"),
            Self::SoftwareSelectedAtFirst { field } => write!(
                f,
                "`{field}` would select it at first, but only the user adds software"
            ),
            Self::SelectedWithoutNeed { id } => write!(
                f,
                "`selected_with` names {id}, but only software comes with other software, that \
                 its `requires` must name too"
            ),
            Self::AccompaniesWrongly { id } => write!(
                f,
                "`accompanies` names {id}, but only software accompanies other software, and \
                 without needing it: otherwise, `selected_with` and `requires` name it"
            ),
            Self::ModuleOutsideSoftware => {
                write!(
                    f,
                    "`needs_module` is only for software: a driver has its `role`"
                )
            }
            Self::SoftwareWithoutUninstallation => write!(
                f,
                "missing `uninstall_commands` or `uninstall_user_commands`: software must say how \
                 to uninstall it"
            ),
            Self::OtherFormOutsideSoftware { field } => write!(
                f,
                "`{field}` is only for another form of software, and this leftover names none"
            ),
            Self::UninstallationOutsideSoftware { field } => {
                write!(
                    f,
                    "`{field}` is only for software: nothing else is uninstalled"
                )
            }
            Self::RootFieldWithoutCommands { field } => write!(
                f,
                "`{field}` is only for what root runs, and it has no commands for root"
            ),
            Self::RootNeedsSession { field, id } => write!(
                f,
                "`{field}` names `{id}`, which only runs in the session, after the commands of root"
            ),
            Self::DownloadedFileForRoot => write!(
                f,
                "a downloaded file is only for `user_commands`: root never receives it, so there \
                 can be no `commands`"
            ),
            Self::FileFieldOutsideGuidedStep { field } => {
                write!(f, "`{field}` is only for `guided = \"downloaded-file\"`")
            }
            Self::CheckPendingWithoutRestart => {
                write!(
                    f,
                    "`check_pending` is only for `takes_effect = \"restart\"`"
                )
            }
            Self::NeededToStartWithoutRestart => {
                write!(
                    f,
                    "`needed_to_start` is only for `takes_effect = \"restart\"`"
                )
            }
            Self::CheckExtensionsOffWithoutUserCommands => {
                write!(f, "`check_extensions_off` is only with `user_commands`")
            }
            Self::SeveralOutcomes { fields } => write!(
                f,
                "only one of these fields is possible: `{}`",
                fields.join("`, `")
            ),
            Self::InvalidPackageName { name } => write!(
                f,
                "`removes` holds {name:?}, which is neither the name of a package nor its first \
                 letters, three at least, followed by `*`"
            ),
            Self::OutsideGroup { field, id } => write!(
                f,
                "`{field}` names `{id}`, which is not another member of the same `choice` group"
            ),
            Self::MissingRole { role } => write!(f, "no entry has the role `{role}`"),
            Self::DuplicateRole { role } => {
                write!(f, "another entry already has the role `{role}`")
            }
        }
    }
}

/// Reads a catalogue and refuses an inconsistent one, with all its errors.
pub fn load_catalogue(source: &str) -> Result<Catalogue, CatalogueError> {
    let table = toml::from_str(source).map_err(|error| syntax_error(source, error))?;
    let mut violations = Vec::new();
    let mut file = Fields::new(Place::WholeFile, table, &mut violations);
    let format = file.required("format");
    if let Some(found) = format.filter(|format| *format != FORMAT) {
        file.refuse(Rule::UnknownFormat { found });
    }
    let tables: Vec<Table> = file.required("modification").unwrap_or_default();
    let leftover_tables: Vec<Table> = file.optional("leftover").unwrap_or_default();
    file.finish();

    let mut modifications: Vec<_> = tables
        .into_iter()
        .enumerate()
        .map(|(index, table)| read_modification(index, table, &mut violations))
        .collect();
    let leftovers: Vec<_> = leftover_tables
        .into_iter()
        .enumerate()
        .map(|(index, table)| read_leftover(index, table, &mut violations))
        .collect();
    check_references(&modifications, &mut violations);
    check_leftovers(&leftovers, &modifications, &mut violations);
    check_roles(&modifications, &leftovers, &mut violations);
    sign(&mut modifications);
    find_other_forms(&mut modifications, &leftovers);
    if violations.is_empty() {
        Ok(Catalogue {
            modifications,
            leftovers,
        })
    } else {
        Err(CatalogueError::Invalid(violations))
    }
}

/// Fills [`Modification::signed_by`].
fn sign(modifications: &mut [Modification]) {
    let ids = modifications
        .iter()
        .filter_map(|m| Some((m.role?, m.id.clone())));
    let ids: Vec<_> = ids.collect();
    for modification in modifications {
        let key = modification.role.and_then(Role::signed_by);
        let mut ids = ids.iter();
        let found = key.and_then(|key| ids.find(|(role, _)| *role == key));
        modification.signed_by = found.map(|(_, id)| id.clone());
    }
}

/// Fills [`Uninstall::other_forms`].
fn find_other_forms(modifications: &mut [Modification], leftovers: &[Leftover]) {
    for modification in modifications {
        let id = modification.id.as_str();
        let forms = leftovers.iter();
        let forms = forms.filter(|form| form.uninstalled_as.as_deref() == Some(id));
        if let Some(uninstall) = &mut modification.uninstall {
            uninstall.other_forms = forms.map(|form| form.check.clone()).collect();
        }
    }
}

fn syntax_error(source: &str, error: toml::de::Error) -> CatalogueError {
    let start = error.span().map_or(0, |span| span.start);
    let before = source.get(..start).unwrap_or(source);
    let line_start = before.rfind('\n').map_or(0, |newline| newline + 1);
    CatalogueError::Syntax {
        error: error.into(),
        line: before.matches('\n').count() + 1,
        column: before[line_start..].chars().count() + 1,
    }
}

/// The identifier, or `#` and the place in the file if it has none.
fn name(index: usize, table: &Table) -> String {
    match table.get("id") {
        Some(Value::String(id)) => id.clone(),
        _ => format!("#{}", index + 1),
    }
}

/// Always returns a modification, so that one error does not hide the others.
/// Its unreadable fields hold a placeholder, and the catalogue is refused.
fn read_modification(index: usize, table: Table, violations: &mut Vec<Violation>) -> Modification {
    let name = name(index, &table);
    let mut fields = Fields::new(Place::Modification(name.clone()), table, violations);
    fields.required::<String>("id");
    let mode = fields.required("mode");
    let has_default = fields.table.contains_key("default");
    match mode {
        Some(Mode::Optional) if !has_default => fields.refuse(Rule::MissingDefault),
        Some(Mode::Essential | Mode::Auto) if has_default => fields.refuse(Rule::MisplacedDefault),
        _ => {}
    }
    let takes_effect = fields.optional("takes_effect");
    if fields.table.contains_key("check_pending") && takes_effect != Some(TakesEffect::Restart) {
        fields.refuse(Rule::CheckPendingWithoutRestart);
    }
    if fields.table.contains_key("needed_to_start") && takes_effect != Some(TakesEffect::Restart) {
        fields.refuse(Rule::NeededToStartWithoutRestart);
    }
    if fields.table.contains_key("check_extensions_off")
        && !fields.table.contains_key("user_commands")
    {
        fields.refuse(Rule::CheckExtensionsOffWithoutUserCommands);
    }
    let category: Option<String> = fields.optional("category");
    let uninstall = read_uninstall(category.as_deref() == Some(SOFTWARE), &mut fields);
    let guided = read_guided(&mut fields);
    let modification = Modification {
        id: name,
        role: fields.optional("role"),
        mode: mode.unwrap_or(Mode::Auto),
        category,
        default: fields.optional("default").unwrap_or_default(),
        selected_with: fields.optional("selected_with"),
        accompanies: fields.optional("accompanies"),
        choice: fields.optional("choice"),
        on_demand: fields.optional("on_demand").unwrap_or_default(),
        desktops: fields.list("desktops"),
        when: fields.list("when"),
        when_any: fields.list("when_any"),
        when_none: fields.list("when_none"),
        requires: fields.list("requires"),
        requires_any: fields.list("requires_any"),
        // Once every role is known.
        signed_by: None,
        requires_if_nvidia: fields.list("requires_if_nvidia"),
        needs_module: fields.optional("needs_module").unwrap_or_default(),
        conflicts: fields.list("conflicts"),
        title: fields.required("title").unwrap_or_default(),
        windows: fields.required("windows").unwrap_or_default(),
        notice: fields.optional("notice"),
        notice_if_only: fields.optional("notice_if_only"),
        source: fields.optional("source"),
        guided,
        check: fields.optional("check"),
        check_needs_root: fields.optional("check_needs_root").unwrap_or_default(),
        check_without_root: fields.optional("check_without_root"),
        check_reports_updates: fields.optional("check_reports_updates").unwrap_or_default(),
        check_parts: fields.optional("check_parts"),
        check_lost: fields.optional("check_lost"),
        summary: fields.required("summary").unwrap_or_default(),
        commands: fields.commands("commands", "user_commands"),
        removes: fields.package_names("removes"),
        user_commands: fields.optional("user_commands"),
        takes_effect,
        afterwards: fields.optional("afterwards"),
        notice_once_there: fields.optional("notice_once_there"),
        applied_notices: fields.list("applied_notices"),
        needed_to_start: fields.optional("needed_to_start").unwrap_or_default(),
        check_pending: fields.optional("check_pending"),
        check_signer: fields.optional("check_signer"),
        check_in_place: fields.optional("check_in_place"),
        check_older_kernel: fields.optional("check_older_kernel"),
        mok_request: fields.optional("mok_request"),
        check_extensions_off: fields.optional("check_extensions_off"),
        uninstall,
    };
    if let Some(id) = &modification.selected_with
        && !(modification.is_software() && modification.requires.contains(id))
    {
        let id = id.clone();
        fields.refuse(Rule::SelectedWithoutNeed { id });
    }
    if let Some(NoticeIfOnly { id, .. }) = &modification.notice_if_only
        && !modification.requires_any.contains(id)
    {
        fields.refuse(Rule::InvalidValue {
            field: "notice_if_only".into(),
            message: format!("`requires_any` does not name `{id}`"),
        });
    }
    if modification.needs_module && !modification.is_software() {
        fields.refuse(Rule::ModuleOutsideSoftware);
    }
    if modification.is_software() {
        if mode.is_some_and(|mode| mode != Mode::Optional) {
            fields.refuse(Rule::SoftwareNotOptional);
        }
        for (field, selects) in [
            ("default", modification.default),
            ("choice", modification.choice.is_some()),
        ] {
            if selects {
                let field = field.into();
                fields.refuse(Rule::SoftwareSelectedAtFirst { field });
            }
        }
    }
    if modification.commands.is_none() && modification.user_commands.is_some() {
        for (field, is_there) in [
            ("role", modification.role.is_some()),
            ("check_needs_root", modification.check_needs_root),
            ("mok_request", modification.mok_request.is_some()),
            ("removes", !modification.removes.is_empty()),
            // Root remembers that the restart is expected.
            ("takes_effect", takes_effect == Some(TakesEffect::Restart)),
        ] {
            if is_there {
                let field = field.into();
                fields.refuse(Rule::RootFieldWithoutCommands { field });
            }
        }
    }
    fields.finish();
    modification
}

/// The value of `guided`.
#[derive(Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum Guided {
    MokScreen,
    DownloadedFile,
}

/// Reads all the fields of the file, even where they are refused, as [`read_uninstall`].
fn read_guided(fields: &mut Fields) -> Option<GuidedStep> {
    let guided = fields.optional("guided");
    if guided != Some(Guided::DownloadedFile) {
        for field in OF_DOWNLOADED_FILE {
            if fields.table.remove(field).is_some() {
                let field = field.into();
                fields.refuse(Rule::FileFieldOutsideGuidedStep { field });
            }
        }
        return guided.map(|_| GuidedStep::MokScreen);
    }
    if fields.table.contains_key("commands") {
        fields.refuse(Rule::DownloadedFileForRoot);
    }
    let page: Option<String> = fields.required("file_page");
    let names: Option<Vec<String>> = fields.required("file_names");
    let check = fields.required("check_file");
    let license = read_license(fields);
    let mut invalid = |field: &str, message: &str| {
        fields.refuse(Rule::InvalidValue {
            field: field.into(),
            message: message.into(),
        });
    };
    if page.as_deref().is_some_and(|page| !is_official_page(page)) {
        invalid(
            "file_page",
            "it must be an address that starts with `https://`",
        );
    }
    let find_nothing = |names: &Vec<String>| !names.iter().all(|n| is_file_name(n));
    if names
        .as_ref()
        .is_some_and(|n| n.is_empty() || find_nothing(n))
    {
        invalid(
            "file_names",
            "it must be names of files, without their directory",
        );
    }
    Some(GuidedStep::DownloadedFile(DownloadedFile {
        page: page.unwrap_or_default(),
        names: names.unwrap_or_default(),
        check: check.unwrap_or_default(),
        license,
    }))
}

fn read_license(fields: &mut Fields) -> Option<License> {
    let mut names = OF_LICENSE.iter();
    if !names.any(|field| fields.table.contains_key(*field)) {
        return None;
    }
    let space_needed = fields.required(OF_LICENSE[0]);
    let prepare = fields.required(OF_LICENSE[1]);
    let accepted = fields.required(OF_LICENSE[2]);
    Some(License {
        space_needed: space_needed?,
        prepare: prepare?,
        accepted: accepted?,
    })
}

/// Reads all the fields of the uninstallation, even where they are refused: they would be unknown
/// ones otherwise.
fn read_uninstall(is_software: bool, fields: &mut Fields) -> Option<Uninstall> {
    if !is_software {
        for field in OF_UNINSTALLATION {
            if fields.table.remove(field).is_some() {
                let field = field.into();
                fields.refuse(Rule::UninstallationOutsideSoftware { field });
            }
        }
        return None;
    }
    let has_commands = ["uninstall_commands", "uninstall_user_commands"]
        .iter()
        .any(|field| fields.table.contains_key(*field));
    if !has_commands {
        fields.refuse(Rule::SoftwareWithoutUninstallation);
        for field in OF_UNINSTALLATION {
            fields.table.remove(field);
        }
        return None;
    }
    let uninstall = Uninstall {
        summary: fields.required("uninstall_summary").unwrap_or_default(),
        commands: fields.commands("uninstall_commands", "uninstall_user_commands"),
        removes: fields.package_names("uninstall_removes"),
        user_commands: fields.optional("uninstall_user_commands"),
        erases: fields.list("uninstall_erases"),
        notices: fields.list("uninstall_notices"),
        check_open: fields.optional("check_open"),
        user_data: fields.list("user_data"),
        other_forms: Vec::new(),
    };
    if uninstall.commands.is_none() && !uninstall.removes.is_empty() {
        let field = "uninstall_removes".into();
        fields.refuse(Rule::RootFieldWithoutCommands { field });
    }
    Some(uninstall)
}

/// Always returns a leftover, for the same reason as [`read_modification`].
fn read_leftover(index: usize, table: Table, violations: &mut Vec<Violation>) -> Leftover {
    let name = name(index, &table);
    let mut fields = Fields::new(Place::Leftover(name.clone()), table, violations);
    fields.required::<String>("id");
    let disposition = read_disposition(&mut fields);
    let leftover = Leftover {
        id: name,
        role: fields.optional("role"),
        title: fields.required("title").unwrap_or_default(),
        explanation: fields.required("explanation").unwrap_or_default(),
        choice: fields.optional("choice"),
        conflicts: fields.list("conflicts"),
        check: fields.required("check").unwrap_or_default(),
        disposition,
        removed_with: fields.optional("removed_with"),
        uninstalled_as: fields.optional("uninstalled_as"),
    };
    if leftover.removed_with.is_some() && leftover.uninstalled_as.is_some() {
        let fields_there = ["removed_with", "uninstalled_as"];
        fields.refuse(Rule::SeveralOutcomes {
            fields: fields_there.map(str::to_owned).to_vec(),
        });
    }
    fields.finish();
    leftover
}

/// Reads all the fields that decide what becomes of a leftover, and refuses those
/// of several outcomes: none would be ignored in silence.
fn read_disposition(fields: &mut Fields) -> Disposition {
    let mut found: Vec<(&str, Disposition)> = Vec::new();
    // The first field that is there names the outcome.
    let first = |fields: &Fields, names: &[&'static str]| -> Option<&'static str> {
        let mut names = names.iter().copied();
        names.find(|name| fields.table.contains_key(*name))
    };
    if let Some(name) = first(
        fields,
        &["commands", "action", "when_none", "summary", "removes"],
    ) {
        let action = OwnAction {
            kind: fields.required("action").unwrap_or(ActionKind::Replace),
            summary: fields.required("summary").unwrap_or_default(),
            commands: fields.required("commands").unwrap_or_default(),
            removes: fields.package_names("removes"),
            when_none: fields.list("when_none"),
        };
        found.push((name, Disposition::OwnAction(action)));
    }
    if let Some(name) = first(fields, &["replaced_by"]) {
        let id = fields.required(name);
        found.push((
            name,
            id.map_or(Disposition::Reported, Disposition::ReplacedBy),
        ));
    }
    if let Some(name) = first(fields, &["replaced_on_request_by"]) {
        let ids = fields.list(name);
        found.push((name, Disposition::ReplacedOnRequestBy(ids)));
    }
    if let Some(name) = first(fields, &["counts_as"]) {
        let id = fields.required(name);
        found.push((
            name,
            id.map_or(Disposition::Reported, Disposition::CountsAs),
        ));
    }
    if let Some(name) = first(fields, &["keeps_whole", "filtered_by"]) {
        let names = (
            fields.required("keeps_whole"),
            fields.required("filtered_by"),
        );
        let whole = match names {
            (Some(repository), Some(filtered_by)) => Disposition::KeepsWhole {
                repository,
                filtered_by,
            },
            // The catalogue is already refused.
            _ => Disposition::Reported,
        };
        found.push((name, whole));
    }
    if found.len() > 1 {
        fields.refuse(Rule::SeveralOutcomes {
            fields: found.iter().map(|(name, _)| name.to_string()).collect(),
        });
    }
    let first = found.into_iter().next();
    first.map_or(Disposition::Reported, |(_, disposition)| disposition)
}

/// Checks that no identifier of a leftover is already used, and that its group
/// and the modifications it names exist.
fn check_leftovers(
    leftovers: &[Leftover],
    modifications: &[Modification],
    violations: &mut Vec<Violation>,
) {
    let is_modification = |id: &str| modifications.iter().any(|other| other.id == id);
    let unknown = |field: &str, id: &String| Rule::UnknownReference {
        field: field.into(),
        id: id.clone(),
    };
    for (index, leftover) in leftovers.iter().enumerate() {
        let id = &leftover.id;
        let mut refuse = |rule| {
            violations.push(Violation {
                place: Place::Leftover(id.clone()),
                rule,
            });
        };
        if let Some(choice) = &leftover.choice {
            let mut groups = modifications.iter().filter_map(|m| m.choice.as_ref());
            if !groups.any(|group| group == choice) {
                refuse(unknown("choice", choice));
            }
        }
        let (field, named) = match &leftover.disposition {
            Disposition::ReplacedBy(id) => ("replaced_by", std::slice::from_ref(id)),
            Disposition::ReplacedOnRequestBy(ids) => ("replaced_on_request_by", &ids[..]),
            Disposition::CountsAs(id) => ("counts_as", std::slice::from_ref(id)),
            Disposition::KeepsWhole { filtered_by, .. } => {
                ("filtered_by", std::slice::from_ref(filtered_by))
            }
            Disposition::Reported | Disposition::OwnAction(_) => ("", &[][..]),
        };
        for (field, ids) in [("conflicts", &leftover.conflicts[..]), (field, named)] {
            for id in ids.iter().filter(|id| !is_modification(id)) {
                refuse(unknown(field, id));
            }
        }
        let used = is_modification(id) || leftovers[..index].iter().any(|other| other.id == *id);
        // Without identifiers, both are named by their place.
        if used && !id.starts_with('#') {
            refuse(Rule::DuplicateId);
        }
        let is_software = |id: &str| modifications.iter().any(|m| m.id == id && m.is_software());
        match leftover.counts_as() {
            Some(id) if is_modification(id) && !is_software(id) => {
                let field = "counts_as".into();
                refuse(Rule::OtherFormOutsideSoftware { field });
            }
            _ => {}
        }
        if let Some(id) = &leftover.uninstalled_as
            && !is_software(id)
        {
            let field = "uninstalled_as".into();
            refuse(Rule::OtherFormOutsideSoftware { field });
        }
        let mut software = modifications.iter().filter(|m| m.is_software());
        if leftover.removed_with.is_some() && !software.any(|m| leftover.is_form_of(&m.id)) {
            let field = "removed_with".into();
            refuse(Rule::OtherFormOutsideSoftware { field });
        }
        if let Disposition::ReplacedOnRequestBy(ids) = &leftover.disposition {
            for id in ids {
                // Software never comes by itself: it needs no group to stay out.
                let mut named = modifications.iter().filter(|m| m.id == *id);
                if named.any(|m| {
                    !m.is_software() && (m.choice.is_none() || m.choice != leftover.choice)
                }) {
                    let (field, id) = ("replaced_on_request_by".into(), id.clone());
                    refuse(Rule::OutsideGroup { field, id });
                }
            }
        }
    }
}

/// Checks what the modifications say of each other.
fn check_references(modifications: &[Modification], violations: &mut Vec<Violation>) {
    for (index, modification) in modifications.iter().enumerate() {
        let mut refuse = |rule| {
            violations.push(Violation {
                place: Place::Modification(modification.id.clone()),
                rule,
            });
        };
        let above = &modifications[..index];
        let exists_in = |among: &[Modification], id: &str| among.iter().any(|other| other.id == id);
        if exists_in(above, &modification.id) {
            refuse(Rule::DuplicateId);
        }
        for (field, ids) in [
            ("requires", &modification.requires),
            ("requires_any", &modification.requires_any),
            ("requires_if_nvidia", &modification.requires_if_nvidia),
        ] {
            if modification.mode == Mode::Essential {
                let refusable = |id: &String| {
                    let mut named = modifications.iter().filter(|other| other.id == *id);
                    named.any(|other| other.mode != Mode::Essential)
                };
                for id in ids.iter().filter(|id| refusable(id)) {
                    let (field, id) = (field.into(), id.clone());
                    refuse(Rule::EssentialNeedsRefusable { field, id });
                }
            }
            if modification.commands.is_some() {
                let only_in_session = |id: &String| {
                    let mut named = modifications.iter().filter(|other| other.id == *id);
                    named.any(|other| other.commands.is_none() && other.user_commands.is_some())
                };
                for id in ids.iter().filter(|id| only_in_session(id)) {
                    let (field, id) = (field.into(), id.clone());
                    refuse(Rule::RootNeedsSession { field, id });
                }
            }
            for id in ids.iter().filter(|id| !exists_in(above, id)) {
                let (field, id) = (field.into(), id.clone());
                refuse(if exists_in(modifications, &id) {
                    Rule::PrerequisiteBelow { field, id }
                } else {
                    Rule::UnknownReference { field, id }
                });
            }
        }
        if let Some(id) = &modification.accompanies {
            let id = id.clone();
            match modifications.iter().find(|other| other.id == id) {
                None => refuse(Rule::UnknownReference {
                    field: "accompanies".into(),
                    id,
                }),
                Some(other) if !modification.can_accompany(other) => {
                    refuse(Rule::AccompaniesWrongly { id });
                }
                Some(_) => {}
            }
        }
        for id in &modification.conflicts {
            let id = id.clone();
            match modifications.iter().find(|other| other.id == id) {
                None => refuse(Rule::UnknownReference {
                    field: "conflicts".into(),
                    id,
                }),
                Some(other) if !other.conflicts.contains(&modification.id) => {
                    refuse(Rule::OneSidedConflict { id });
                }
                Some(_) => {}
            }
        }
    }
}

/// Takes the fields of a table one by one and records what is wrong. Those
/// that nobody took are unknown.
struct Fields<'a> {
    place: Place,
    table: Table,
    violations: &'a mut Vec<Violation>,
}

impl<'a> Fields<'a> {
    fn new(place: Place, table: Table, violations: &'a mut Vec<Violation>) -> Self {
        Self {
            place,
            table,
            violations,
        }
    }

    fn refuse(&mut self, rule: Rule) {
        self.violations.push(Violation {
            place: self.place.clone(),
            rule,
        });
    }

    fn convert<T: DeserializeOwned>(&mut self, field: &str, value: Value) -> Option<T> {
        match value.try_into() {
            Ok(value) => Some(value),
            Err(error) => {
                self.refuse(Rule::InvalidValue {
                    field: field.into(),
                    message: error.message().into(),
                });
                None
            }
        }
    }

    fn optional<T: DeserializeOwned>(&mut self, field: &str) -> Option<T> {
        let value = self.table.remove(field)?;
        self.convert(field, value)
    }

    fn required<T: DeserializeOwned>(&mut self, field: &str) -> Option<T> {
        if !self.table.contains_key(field) {
            self.refuse(Rule::MissingField {
                field: field.into(),
            });
        }
        self.optional(field)
    }

    /// Those of root, which only `of_session` can do without. To take before the latter.
    fn commands(&mut self, of_root: &str, of_session: &str) -> Option<String> {
        if self.table.contains_key(of_session) {
            self.optional(of_root)
        } else {
            self.required(of_root)
        }
    }

    /// Empty if absent. Each wrong element is recorded.
    fn list<T: DeserializeOwned>(&mut self, field: &str) -> Vec<T> {
        let values: Vec<Value> = self.optional(field).unwrap_or_default();
        values
            .into_iter()
            .filter_map(|value| self.convert(field, value))
            .collect()
    }

    /// A list of packages, with the wrong ones recorded.
    fn package_names(&mut self, field: &str) -> Vec<String> {
        let names: Vec<String> = self.list(field);
        for name in names.iter().filter(|name| !can_name_packages(name)) {
            self.refuse(Rule::InvalidPackageName { name: name.clone() });
        }
        names
    }

    fn finish(mut self) {
        for (field, _) in std::mem::take(&mut self.table) {
            self.refuse(Rule::UnknownField { field });
        }
    }
}

/// Whether this is the name of a package, or its beginning followed by `*`. A
/// beginning that is too short would accept packages that nobody thought of.
fn can_name_packages(name: &str) -> bool {
    let start = name.strip_suffix('*');
    let enough = start.map_or(1, |_| 3);
    let start = start.unwrap_or(name);
    start.len() >= enough
        && start.starts_with(|c: char| c.is_ascii_alphanumeric())
        && start
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "+-._".contains(c))
}
