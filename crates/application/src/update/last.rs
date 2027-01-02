//! What became of the last preliminary update that was armed, once the computer has
//! restarted. The helper notes where DNF was before; its history tells the rest.

use std::time::{Duration, UNIX_EPOCH};

use pixodrome_engine::Machine;
use serde::{Deserialize, Serialize};

use super::IS_ARMED;
use super::scheduled::blocks_an_update;
use crate::HISTORY;
use crate::control::LIMIT;
use crate::log_file::utc;
use crate::start::{boot_id, now};

/// Only root can write there, and everyone can read it. It stays after a restart.
pub const ARMED_UPDATE: &str = "/var/lib/pixodrome/update.json";

/// What DNF keeps of an offline transaction until it succeeds.
pub const STATE: &str = "/usr/lib/sysimage/libdnf5/offline/offline-transaction-state.toml";

/// What DNF wrote during the last start that ran an offline transaction, for a user who may
/// read the journal of the system: an administrator, usually. First the scriptlets that
/// failed, as thousands of lines may follow them with a new kernel. DNF announces them in
/// the language of the system, which its translations give. Then the last lines, without
/// those of systemd, which only repeat that it failed.
pub const LOG: &str = r#"
log="$(journalctl --quiet --no-pager --output=cat --invocation=0 --unit=dnf5-offline-transaction.service)" || exit 1
error="$(. /etc/locale.conf 2> /dev/null
    LC_ALL="${LC_MESSAGES:-${LANG:-C}}" TEXTDOMAIN=dnf5 bash -c 'echo $"Error in {} scriptlet: {}"' 2> /dev/null)"
error=">>> ${error//'{}'/*}"
while read -r line; do
    if [[ $line == $error ]]; then echo "$line"; fi
done < <(grep '^>>> ' <<< "$log") | head -n 5
grep -v -e '^>>>' -e '^dnf5-offline-transaction\.service: ' -e '^Failed to start ' <<< "$log" | tail -n 5
"#;

/// How long a successful update is enough.
const ENOUGH: Duration = Duration::from_secs(24 * 3600);

/// What the helper notes once an update is armed.
#[derive(Debug, Deserialize, Serialize)]
pub(super) struct Armed {
    /// In seconds, since 1970.
    pub at: u64,
    pub boot_id: String,
    /// The last one in the history of DNF.
    pub last_transaction: u64,
}

impl Armed {
    pub(super) fn now(machine: &dyn Machine, last_transaction: u64) -> Self {
        Self {
            at: now(),
            boot_id: boot_id(machine).unwrap_or_default(),
            last_transaction,
        }
    }
}

/// The last preliminary update, after its restart.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LastUpdate {
    /// The day it was prepared, in UTC: `2026-12-27`.
    pub date: String,
    pub result: LastResult,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LastResult {
    Installed {
        /// Less than 24 hours ago: the application may start, even if other updates came
        /// out since.
        is_recent: bool,
    },
    /// DNF began and did not succeed: some packages may be updated, and others not.
    Failed {
        /// The last messages of DNF, raw. Empty if this user cannot read them.
        messages: Vec<String>,
    },
    /// DNF installed nothing: the packages changed meanwhile, or the update was removed or
    /// replaced.
    NotRun,
}

fn armed(machine: &dyn Machine) -> Option<Armed> {
    serde_json::from_str(&machine.read_file(ARMED_UPDATE).ok()?).ok()
}

fn is_of_this_start(armed: &Armed, machine: &dyn Machine) -> bool {
    armed.boot_id == boot_id(machine).unwrap_or_default()
}

/// Whether the next start installs updates that the user already accepted, with the packages
/// as they are now: only the restart is missing. Needs no root.
pub(crate) fn waits_for_restart(machine: &dyn Machine) -> bool {
    let Some(armed) = armed(machine).filter(|armed| is_of_this_start(armed, machine)) else {
        return false;
    };
    let is_armed = machine.run(IS_ARMED, LIMIT);
    is_armed.is_ok_and(|output| output.code == Some(0))
        && blocks_an_update(machine).is_none()
        && history(machine).is_some_and(|history| {
            let last = history.iter().map(|ran| ran.id).max();
            last.unwrap_or_default() == armed.last_transaction
        })
}

/// `None` if none was armed, if the computer has not restarted since, or if the system was
/// updated in another way after a failure. Needs no root.
pub(crate) fn last_update(machine: &dyn Machine) -> Option<LastUpdate> {
    let armed = armed(machine).filter(|armed| !is_of_this_start(armed, machine))?;
    let [date, ..] = utc(UNIX_EPOCH + Duration::from_secs(armed.at));
    let mut since = history(machine)?;
    since.retain(|ran| ran.id > armed.last_transaction);
    let ran = since.iter().filter(|ran| ran.has("--offline"));
    let ran = ran.max_by_key(|ran| ran.id);
    let result = match ran {
        Some(ran) if ran.status == "Ok" => LastResult::Installed {
            is_recent: now().abs_diff(ran.end_time) < ENOUGH.as_secs(),
        },
        None if !is_unfinished(machine) => LastResult::NotRun,
        // A power cut leaves a transaction without an end.
        _ => LastResult::Failed {
            messages: messages(machine),
        },
    };
    let is_over = |done: &Ran| {
        done.status == "Ok"
            && ran.is_none_or(|ran| done.id > ran.id)
            && UPDATES.iter().any(|command| done.has(command))
    };
    if !matches!(result, LastResult::Installed { .. }) && since.iter().any(is_over) {
        return None;
    }
    Some(LastUpdate { date, result })
}

/// Whether DNF still keeps an offline transaction that began and did not succeed.
pub(super) fn is_unfinished(machine: &dyn Machine) -> bool {
    let state = machine.read_file(STATE).unwrap_or_default();
    let mut lines = state.lines();
    lines.any(|line| line.trim() == r#"status = "transaction-incomplete""#)
}

/// The commands of DNF that update the whole system.
const UPDATES: [&str; 4] = ["upgrade", "update", "distro-sync", "dsync"];

/// `None`: DNF gives no answer.
fn history(machine: &dyn Machine) -> Option<Vec<Ran>> {
    let output = machine.run(HISTORY, LIMIT).ok()?;
    serde_json::from_str(&output.stdout).ok()
}

#[derive(Deserialize)]
struct Ran {
    id: u64,
    #[serde(default)]
    command_line: String,
    #[serde(default)]
    status: String,
    #[serde(default)]
    end_time: u64,
}

impl Ran {
    /// DNF keeps there the command of the user, or the one that prepared the transaction.
    fn has(&self, word: &str) -> bool {
        self.command_line.split(' ').any(|other| other == word)
    }
}

fn messages(machine: &dyn Machine) -> Vec<String> {
    let output = machine.run(LOG, LIMIT).ok();
    let output = output.filter(|output| output.code == Some(0));
    let text = output.map(|output| output.stdout).unwrap_or_default();
    let lines = text.lines().filter(|line| !line.trim().is_empty());
    lines.map(str::to_owned).collect()
}
