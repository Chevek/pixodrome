//! The Flatpaks, updated just before the system. They wait for no restart. A failure is
//! only told: it prevents neither the update of the system nor the application.
//!
//! They alone never require an update: Flatpak sometimes announces some that do not exist.

use std::collections::BTreeSet;
use std::time::Duration;

use pixodrome_engine::Machine;
use serde::{Deserialize, Serialize};

use super::{STEP, UpdatePhase};
use crate::apply::run_script;
use crate::control::Problem;
use crate::{Event, Outcome, Output, SessionExecutor};

/// Where Flatpaks are installed.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Installation {
    /// For all the users. Updated by the helper.
    System,
    /// Updated in the session, never as root.
    User,
    /// That of a newer helper.
    #[serde(untagged)]
    Other(String),
}

/// Ends with 1 if there is no Flatpak: then there is nothing to do nor to say.
pub const HAS_SYSTEM: &str = r#"command -v flatpak > /dev/null || exit 1
refs="$(flatpak list --system --columns=ref)" || exit 0
[[ $refs ]]"#;

/// The same. Listing them would create the installation if it does not exist.
pub const HAS_USER: &str = r#"command -v flatpak > /dev/null || exit 1
[[ -e "${FLATPAK_USER_DIR:-${XDG_DATA_HOME:-$HOME/.local/share}/flatpak}/repo" ]] || exit 1
refs="$(flatpak list --user --columns=ref)" || exit 0
[[ $refs ]]"#;

/// Flatpak stops at its first failure: each one then has its turn.
macro_rules! update {
    ($installation:literal) => {
        concat!(
            "installation=",
            $installation,
            r#"
flatpak update "$installation" --noninteractive && exit
refs="$(flatpak list "$installation" --columns=ref)"
[[ $refs ]]
failed=0
for ref in $refs; do
    flatpak update "$installation" --noninteractive "$ref" || { echo "Not updated: $ref"; failed=1; }
done
exit $failed
"#
        )
    };
}

/// For the helper.
pub const UPDATE_SYSTEM: &str = update!("--system");
/// For the session of the user.
pub const UPDATE_USER: &str = update!("--user");

/// What [`update!`] writes before the name of one that failed.
const NOT_UPDATED: &str = "Not updated: ";
/// What Flatpak writes before the name of one whose repository does not answer. It then
/// says that nothing is to do, and succeeds.
const NOT_FOUND: &str = "F: Warning: Treating remote fetch error as non-fatal since ";

/// Reads a local list.
const LIMIT: Duration = Duration::from_secs(30);

/// Whether an update of the system would update some too, to say it before.
pub(crate) fn are_installed(machine: &dyn Machine) -> bool {
    [HAS_USER, HAS_SYSTEM]
        .iter()
        .any(|has_some| may_have_some(machine, has_some))
}

/// Without an answer, trying to update them says what is wrong.
fn may_have_some(machine: &dyn Machine, has_some: &str) -> bool {
    let code = machine.run(has_some, LIMIT).map(|output| output.code);
    !matches!(code, Ok(Some(1)))
}

/// Those of the user, for [`crate::flow::UpdatePreparation::run`].
pub struct UserFlatpaks<'a> {
    /// Read with the rights of the user.
    pub machine: &'a dyn Machine,
    pub executor: &'a dyn SessionExecutor,
}

impl UserFlatpaks<'_> {
    pub(super) fn update(&self, listener: &mut dyn FnMut(Told)) {
        let execute = |script: &str, on_output: &mut dyn FnMut(Output)| {
            let on_line = &mut |line: &str| on_output(Output::Line(line));
            let result = self.executor.execute_in_session(script, on_line);
            result.map_err(|_| Problem::NotRun)
        };
        update(Installation::User, self.machine, execute, listener);
    }
}

/// What the listener receives.
pub(super) enum Told<'a> {
    Event(&'a Event),
    /// Those that are about to run, for the log.
    Commands(&'a str),
}

/// Updates those of this installation, if there are any.
pub(super) fn update(
    installation: Installation,
    machine: &dyn Machine,
    execute: impl FnOnce(&str, &mut dyn FnMut(Output)) -> Result<Option<i32>, Problem>,
    listener: &mut dyn FnMut(Told),
) {
    let (phase, has_some, script) = match installation {
        Installation::System => (UpdatePhase::SystemFlatpaks, HAS_SYSTEM, UPDATE_SYSTEM),
        Installation::User => (UpdatePhase::UserFlatpaks, HAS_USER, UPDATE_USER),
        Installation::Other(_) => return,
    };
    if !may_have_some(machine, has_some) {
        return;
    }
    listener(Told::Event(&Event::UpdatePhase { phase }));
    listener(Told::Commands(script));
    let mut names = BTreeSet::new();
    let outcome = run_script(
        STEP,
        |on_output| {
            execute(script, &mut |output| {
                if let Output::Line(line) = &output {
                    names.extend(not_updated(line));
                }
                on_output(output);
            })
        },
        || Ok(Outcome::Applied),
        &mut |event| listener(Told::Event(event)),
    );
    if outcome != Outcome::Applied || !names.is_empty() {
        listener(Told::Event(&Event::FlatpaksNotUpdated {
            installation,
            names: names.into_iter().collect(),
        }));
    }
}

/// The name of the Flatpak that this line says not to be updated.
fn not_updated(line: &str) -> Option<String> {
    let line = line.trim();
    let flatpak = match line.strip_prefix(NOT_UPDATED) {
        Some(flatpak) => flatpak,
        None => line.strip_prefix(NOT_FOUND)?.split(' ').next()?,
    };
    let kind = |kind| flatpak.strip_prefix(kind);
    let flatpak = kind("app/").or_else(|| kind("runtime/")).unwrap_or(flatpak);
    let name = flatpak.split('/').next()?;
    (!name.is_empty()).then(|| name.to_owned())
}
