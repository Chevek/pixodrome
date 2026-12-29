//! Reads `modifications.toml`, whose head describes each field, and refuses a catalogue that
//! breaks a rule.

use std::fmt;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use toml::{Table, Value};

use crate::role::check_roles;
use crate::suitability::same_group;
use crate::{Desktop, Detection, LeftoverRole, Role};

/// The only version of the file format that is understood.
const FORMAT: i64 = 1;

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
    /// It is a kernel that no key of the firmware has signed, as for a modification.
    pub unsigned_kernel: bool,
    /// Modifications to take first where one of several is needed, if it is on
    /// the machine. An addition of the user still comes before them.
    pub prefers: Vec<String>,
    /// Detections that are all necessary for this preference.
    pub prefers_when: Vec<Detection>,
    pub disposition: Disposition,
}

/// What the catalogue provides for a leftover: one thing only.
#[derive(Debug)]
pub enum Disposition {
    /// Nothing: it is only reported.
    Reported,
    /// The commands of this modification replace it, if it is retained and to
    /// run.
    ReplacedBy(String),
    /// The commands of each of these modifications of its group replace it, once
    /// the user has added one of them and if it is to run.
    ReplacedOnRequestBy(Vec<String>),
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
    /// The modifications whose commands are known to replace it.
    pub(crate) fn replacements(&self) -> &[String] {
        match &self.disposition {
            Disposition::ReplacedBy(id) => std::slice::from_ref(id),
            Disposition::ReplacedOnRequestBy(ids) => ids,
            Disposition::Reported | Disposition::OwnAction(_) | Disposition::KeepsWhole { .. } => {
                &[]
            }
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

#[derive(Debug)]
pub struct Modification {
    pub id: String,
    /// The step that it carries out in the decision about the kernel, the driver and the key.
    pub role: Option<Role>,
    pub mode: Mode,
    pub category: Option<String>,
    /// Whether an optional modification is selected at first.
    pub default: bool,
    /// The group of which only one modification can be retained.
    pub choice: Option<String>,
    /// Detections that make it the first choice of its group.
    pub default_when: Vec<Detection>,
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
    /// The modification that ends what `when_none` detects. If the user adds this
    /// one, that one comes after it, and what it ends does not rule this one out.
    pub ruled_out_unless: Option<String>,
    /// Modifications to apply before.
    pub requires: Vec<String>,
    /// At least one of these must be applied before.
    pub requires_any: Vec<String>,
    /// With Secure Boot, on or to be turned back on, at least one of these must be applied
    /// before.
    pub requires_if_secure_boot: Vec<String>,
    /// With an NVIDIA card that has a driver, or perhaps one, at least one of these must be
    /// applied before.
    pub requires_if_nvidia: Vec<String>,
    /// Those of its alternative prerequisites to take first once it is applied,
    /// even if they are only retained on request. The user can add another one.
    pub prefers: Vec<String>,
    /// Detections that are all necessary for this preference.
    pub prefers_when: Vec<Detection>,
    /// It installs a kernel that no key of the firmware has signed: Secure Boot only
    /// lets it start once the local key has.
    pub unsigned_kernel: bool,
    /// To apply before the user turns Secure Boot on, if it would refuse what is there:
    /// an installed kernel, or another driver of the same group.
    pub before_secure_boot: bool,
    /// Modifications that cannot be applied with it.
    pub conflicts: Vec<String>,
    /// Among them, those that its commands undo.
    pub undoes: Vec<String>,
    /// The members of its group that its commands replace, if they succeed. The others
    /// make them fail, or it is not known.
    pub replaces: Vec<String>,
    pub title: String,
    /// What a Windows user knows it as.
    pub windows: String,
    /// Warning to read before choosing.
    pub notice: Option<String>,
    /// The page that documents it.
    pub source: Option<String>,
    /// Whether a part of it needs an action from the user.
    pub guided: bool,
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
    /// One plain sentence: what all its commands do.
    pub summary: String,
    /// Run as root.
    pub commands: String,
    /// The packages that its root commands may remove, or replace by one of
    /// another name. A final `*` stands for the end of a name. DNF may remove no
    /// other (docs/adr/0007).
    pub removes: Vec<String>,
    /// Run in the session of the user, without root.
    pub user_commands: Option<String>,
    /// When its effect starts. Absent: at once.
    pub takes_effect: Option<TakesEffect>,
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
}

/// What an application can run: a modification or a leftover of the catalogue, with
/// its commands.
impl Modification {
    /// Whether it is the driver that Secure Boot accepts, in a group of drivers. As
    /// [`Self::before_secure_boot`], it comes before Secure Boot is turned on.
    pub(crate) fn is_driver_for_secure_boot(&self) -> bool {
        self.before_secure_boot && self.choice.is_some()
    }

    /// Whether it makes the kernel of Fedora the default one again: the other kind of
    /// [`Self::before_secure_boot`].
    pub(crate) fn is_way_back_to_fedora(&self) -> bool {
        self.before_secure_boot && self.choice.is_none()
    }
}

#[derive(Debug, Clone, Copy)]
pub enum Step<'a> {
    Modification(&'a Modification),
    /// A leftover with its own commands.
    Leftover(&'a Leftover, &'a OwnAction),
}

impl<'a> Step<'a> {
    pub fn id(&self) -> &'a str {
        match self {
            Self::Modification(modification) => &modification.id,
            Self::Leftover(leftover, _) => &leftover.id,
        }
    }

    /// Run as root.
    pub fn commands(&self) -> &'a str {
        match self {
            Self::Modification(modification) => &modification.commands,
            Self::Leftover(_, action) => &action.commands,
        }
    }

    /// The packages that its commands may remove.
    pub fn removes(&self) -> &'a [String] {
        match self {
            Self::Modification(modification) => &modification.removes,
            Self::Leftover(_, action) => &action.removes,
        }
    }
}

impl Catalogue {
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
    /// A modification prefers what is not one of its alternative prerequisites.
    NotAnAlternative {
        id: String,
    },
    /// The modification named by `ruled_out_unless` does not end what rules this
    /// one out, or could come without it.
    CannotLift {
        id: String,
    },
    /// The other modification does not declare the conflict.
    OneSidedConflict {
        id: String,
    },
    /// Its commands undo the other, but it does not declare the conflict.
    UndoneWithoutConflict {
        id: String,
    },
    /// An optional modification must say whether it is selected at first.
    MissingDefault,
    /// Only an optional modification can be selected at first.
    MisplacedDefault,
    DefaultWhenWithoutChoice,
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
    /// Only another modification of the same group replaces a modification, or a leftover
    /// on request.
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
            Self::UnknownField { field } => write!(f, "unknown field `{field}`"),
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
            Self::NotAnAlternative { id } => write!(
                f,
                "`prefers` names `{id}`, which is neither in `requires_any` nor in \
                 `requires_if_secure_boot`"
            ),
            Self::CannotLift { id } => write!(
                f,
                "`ruled_out_unless` names `{id}`, which must never come by itself, need this one, and \
                 name in `when` a detection of its `when_none`"
            ),
            Self::OneSidedConflict { id } => {
                write!(
                    f,
                    "conflicts with `{id}`, which does not declare it in return"
                )
            }
            Self::UndoneWithoutConflict { id } => {
                write!(f, "`undoes` names `{id}`, which is not in `conflicts`")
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
            Self::DefaultWhenWithoutChoice => {
                write!(f, "`default_when` is only for a `choice` group")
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

    let modifications: Vec<_> = tables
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
    if violations.is_empty() {
        Ok(Catalogue {
            modifications,
            leftovers,
        })
    } else {
        Err(CatalogueError::Invalid(violations))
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
    if fields.table.contains_key("default_when") && !fields.table.contains_key("choice") {
        fields.refuse(Rule::DefaultWhenWithoutChoice);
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
    let modification = Modification {
        id: name,
        role: fields.optional("role"),
        mode: mode.unwrap_or(Mode::Auto),
        category: fields.optional("category"),
        default: fields.optional("default").unwrap_or_default(),
        choice: fields.optional("choice"),
        default_when: fields.list("default_when"),
        on_demand: fields.optional("on_demand").unwrap_or_default(),
        desktops: fields.list("desktops"),
        when: fields.list("when"),
        when_any: fields.list("when_any"),
        when_none: fields.list("when_none"),
        ruled_out_unless: fields.optional("ruled_out_unless"),
        requires: fields.list("requires"),
        requires_any: fields.list("requires_any"),
        requires_if_secure_boot: fields.list("requires_if_secure_boot"),
        requires_if_nvidia: fields.list("requires_if_nvidia"),
        prefers: fields.list("prefers"),
        prefers_when: fields.list("prefers_when"),
        conflicts: fields.list("conflicts"),
        undoes: fields.list("undoes"),
        replaces: fields.list("replaces"),
        before_secure_boot: fields.optional("before_secure_boot").unwrap_or_default(),
        unsigned_kernel: fields.optional("unsigned_kernel").unwrap_or_default(),
        title: fields.required("title").unwrap_or_default(),
        windows: fields.required("windows").unwrap_or_default(),
        notice: fields.optional("notice"),
        source: fields.optional("source"),
        guided: fields.optional("guided").unwrap_or_default(),
        check: fields.optional("check"),
        check_needs_root: fields.optional("check_needs_root").unwrap_or_default(),
        check_without_root: fields.optional("check_without_root"),
        check_reports_updates: fields.optional("check_reports_updates").unwrap_or_default(),
        summary: fields.required("summary").unwrap_or_default(),
        commands: fields.required("commands").unwrap_or_default(),
        removes: fields.package_names("removes"),
        user_commands: fields.optional("user_commands"),
        takes_effect,
        needed_to_start: fields.optional("needed_to_start").unwrap_or_default(),
        check_pending: fields.optional("check_pending"),
        check_signer: fields.optional("check_signer"),
        check_in_place: fields.optional("check_in_place"),
        check_older_kernel: fields.optional("check_older_kernel"),
        mok_request: fields.optional("mok_request"),
        check_extensions_off: fields.optional("check_extensions_off"),
    };
    fields.finish();
    modification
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
        unsigned_kernel: fields.optional("unsigned_kernel").unwrap_or_default(),
        prefers: fields.list("prefers"),
        prefers_when: fields.list("prefers_when"),
        disposition,
    };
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
            Disposition::KeepsWhole { filtered_by, .. } => {
                ("filtered_by", std::slice::from_ref(filtered_by))
            }
            Disposition::Reported | Disposition::OwnAction(_) => ("", &[][..]),
        };
        for (field, ids) in [
            ("conflicts", &leftover.conflicts[..]),
            (field, named),
            ("prefers", &leftover.prefers[..]),
        ] {
            for id in ids.iter().filter(|id| !is_modification(id)) {
                refuse(unknown(field, id));
            }
        }
        let used = is_modification(id) || leftovers[..index].iter().any(|other| other.id == *id);
        // Without identifiers, both are named by their place.
        if used && !id.starts_with('#') {
            refuse(Rule::DuplicateId);
        }
        if let Disposition::ReplacedOnRequestBy(ids) = &leftover.disposition {
            for id in ids {
                let mut named = modifications.iter().filter(|m| m.id == *id);
                if named.any(|m| m.choice.is_none() || m.choice != leftover.choice) {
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
            (
                "requires_if_secure_boot",
                &modification.requires_if_secure_boot,
            ),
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
            for id in ids.iter().filter(|id| !exists_in(above, id)) {
                let (field, id) = (field.into(), id.clone());
                refuse(if exists_in(modifications, &id) {
                    Rule::PrerequisiteBelow { field, id }
                } else {
                    Rule::UnknownReference { field, id }
                });
            }
        }
        let mut alternatives = modification.requires_any.clone();
        alternatives.extend(modification.requires_if_secure_boot.clone());
        for id in &modification.prefers {
            if !alternatives.contains(id) {
                refuse(Rule::NotAnAlternative { id: id.clone() });
            }
        }
        if let Some(id) = modification.ruled_out_unless.clone() {
            match modifications.iter().find(|other| other.id == id) {
                None => refuse(Rule::UnknownReference {
                    field: "ruled_out_unless".into(),
                    id,
                }),
                Some(other) => {
                    let comes_by_itself = !other.on_demand
                        && (other.mode != Mode::Optional
                            || other.default
                            || other.choice.is_some());
                    let needed = other.requires.iter().chain(&other.requires_any);
                    let mut needed = needed.chain(&other.requires_if_nvidia);
                    let mut ended = modification.when_none.iter();
                    if !(!comes_by_itself
                        && needed.any(|needed| *needed == modification.id)
                        && ended.any(|detection| other.when.contains(detection)))
                    {
                        refuse(Rule::CannotLift { id });
                    }
                }
            }
        }
        for id in &modification.undoes {
            if !exists_in(modifications, id) {
                let (field, id) = ("undoes".into(), id.clone());
                refuse(Rule::UnknownReference { field, id });
            } else if !modification.conflicts.contains(id) {
                refuse(Rule::UndoneWithoutConflict { id: id.clone() });
            }
        }
        for id in &modification.replaces {
            let (field, id) = ("replaces".into(), id.clone());
            match modifications.iter().find(|other| other.id == id) {
                None => refuse(Rule::UnknownReference { field, id }),
                Some(other) if !same_group(modification, other) => {
                    refuse(Rule::OutsideGroup { field, id });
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
