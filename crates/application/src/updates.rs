use std::time::Duration;

use pixodrome_engine::Machine;

/// As the user: it only writes to the cache of dnf in the home directory. -y
/// accepts there the keys of the repositories that sign their lists.
pub const CHECK_UPDATES: &str = "dnf -q -y check-upgrade";

/// The lists of all the repositories may have to be downloaded.
const LIMIT: Duration = Duration::from_secs(60);

/// Whether updates of the system are waiting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SystemUpdates {
    None,
    Available,
    /// No network, for example.
    Unknown,
}

/// To call before the confirmation: the user should install them first, with the
/// tool of the desktop. It may take a while.
pub fn system_updates(machine: &dyn Machine) -> SystemUpdates {
    match machine.run(CHECK_UPDATES, LIMIT).map(|output| output.code) {
        Ok(Some(0)) => SystemUpdates::None,
        Ok(Some(100)) => SystemUpdates::Available,
        _ => SystemUpdates::Unknown,
    }
}
