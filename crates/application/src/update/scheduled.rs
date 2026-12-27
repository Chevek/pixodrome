//! An update that another tool already scheduled for the next start. Only one can be:
//! `/system-update` names the tool that will act, and the others do nothing then, without
//! an error.

use pixodrome_engine::Machine;

use super::last::STATE;
use crate::control::LIMIT;

/// Prints what `/system-update` names, or nothing. Needs no root.
pub const SCHEDULED: &str = "[[ ! -L /system-update ]] || readlink /system-update";

const OF_DNF: &str = "/usr/lib/sysimage/libdnf5/offline";

/// Whose update the next start installs. To install first: preparing or applying anything
/// else would cancel it, or be left out without an error.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scheduled {
    /// PackageKit, for Discover.
    PackageKit,
    /// DNF, but for another version of Fedora. It is kept where the updates are.
    FedoraUpgrade,
    Other,
}

/// `None` also for updates that DNF keeps, those of GNOME Software or earlier ones of
/// Pixodrome: the preliminary update takes their place. If nothing can tell, the helper
/// still looks at whose update it is once armed.
pub fn scheduled(machine: &dyn Machine) -> Option<Scheduled> {
    let link = machine.run(SCHEDULED, LIMIT).ok()?.stdout;
    match link.trim_end() {
        "" => None,
        OF_DNF => changes_version(machine).then_some(Scheduled::FedoraUpgrade),
        link if link.starts_with("/var/lib/PackageKit/") => Some(Scheduled::PackageKit),
        _ => Some(Scheduled::Other),
    }
}

/// Whether what DNF keeps for the next start is for another version of Fedora.
fn changes_version(machine: &dyn Machine) -> bool {
    let state = machine.read_file(STATE).unwrap_or_default();
    let value = |key: &str| {
        let mut pairs = state.lines().filter_map(|line| line.split_once('='));
        let (_, value) = pairs.find(|(name, _)| name.trim() == key)?;
        Some(value.trim().to_owned())
    };
    value("target_releasever") != value("system_releasever")
}
