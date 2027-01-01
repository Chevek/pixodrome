//! An update that another tool already scheduled for the next start. Only one can be:
//! `/system-update` names the tool that will act, and the others do nothing then, without
//! an error.

use pixodrome_engine::Machine;

use super::last::STATE;
use crate::control::LIMIT;

/// Prints what `/system-update` names, or nothing. Needs no root.
pub const SCHEDULED: &str = "[[ ! -L /system-update ]] || readlink /system-update";

const OF_DNF: &str = "/usr/lib/sysimage/libdnf5/offline";

/// Whose update the next start installs. To install before any application, which would
/// cancel it, or be left out without an error.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scheduled {
    /// PackageKit, for Discover.
    PackageKit,
    /// DNF, but for another version of Fedora. It is kept where the updates are.
    FedoraUpgrade,
    /// The updates that DNF keeps, from GNOME Software, another tool or Pixodrome: only
    /// [`crate::flow::ScheduledUpdate`] tells. The preliminary update takes their place.
    Updates,
    Other,
}

/// What must be installed even before a preliminary update. If nothing can tell, the helper
/// still looks at whose update it is once armed.
pub(crate) fn blocks_an_update(machine: &dyn Machine) -> Option<Scheduled> {
    scheduled(machine).filter(|scheduled| *scheduled != Scheduled::Updates)
}

/// `None` also for what DNF has only downloaded: no start installs it.
pub(crate) fn scheduled(machine: &dyn Machine) -> Option<Scheduled> {
    let link = machine.run(SCHEDULED, LIMIT).ok()?.stdout;
    match link.trim_end() {
        "" => None,
        OF_DNF if changes_version(machine) => Some(Scheduled::FedoraUpgrade),
        OF_DNF => is_ready(machine).then_some(Scheduled::Updates),
        link if link.starts_with("/var/lib/PackageKit/") => Some(Scheduled::PackageKit),
        _ => Some(Scheduled::Other),
    }
}

/// The version of Fedora whose packages DNF has downloaded, but that no start installs yet:
/// the preliminary update would take their place.
pub(crate) fn downloaded_version(machine: &dyn Machine) -> Option<String> {
    let link = machine.run(SCHEDULED, LIMIT).ok()?.stdout;
    (link.trim_end() != OF_DNF && changes_version(machine)).then_some(())?;
    let version = value(&machine.read_file(STATE).ok()?, "target_releasever")?;
    let version = version.trim_matches('"');
    let is_version = !version.is_empty() && version.chars().all(|c| c.is_ascii_alphanumeric());
    is_version.then(|| version.to_owned())
}

/// Whether what DNF keeps for the next start is for another version of Fedora.
fn changes_version(machine: &dyn Machine) -> bool {
    let state = machine.read_file(STATE).unwrap_or_default();
    value(&state, "target_releasever") != value(&state, "system_releasever")
}

fn is_ready(machine: &dyn Machine) -> bool {
    let state = machine.read_file(STATE).unwrap_or_default();
    value(&state, "status").as_deref() == Some(r#""ready""#)
}

fn value(state: &str, key: &str) -> Option<String> {
    let mut pairs = state.lines().filter_map(|line| line.split_once('='));
    let (_, value) = pairs.find(|(name, _)| name.trim() == key)?;
    Some(value.trim().to_owned())
}
