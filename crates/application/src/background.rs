//! What the commands leave behind them: `akmods`, which builds the NVIDIA module
//! for a new kernel. A restart in the meantime could leave no display.

use std::time::Duration;

use pixodrome_engine::Machine;
use serde::{Deserialize, Serialize};

/// Succeeds while a build is queued by systemd, or runs. Without systemd, as in
/// a container, only the processes count.
pub const BUILDING: &str = r#"[[ -n "$(systemctl list-jobs --no-legend 'akmods@*' 2> /dev/null)" ]] ||
    cat /proc/[0-9]*/comm 2> /dev/null | grep -qx akmods"#;

/// Ends once no build is left.
pub const BUILDING_ENDS: &str = r#"while [[ -n "$(systemctl list-jobs --no-legend 'akmods@*' 2> /dev/null)" ]] ||
    cat /proc/[0-9]*/comm 2> /dev/null | grep -qx akmods; do sleep 2; done"#;

/// Succeeds if the build for a new kernel failed.
pub const BUILD_FAILED: &str =
    r#"[[ -n "$(systemctl list-units --no-legend --state=failed 'akmods@*' 2> /dev/null)" ]]"#;

const QUESTION: Duration = Duration::from_secs(15);
/// The commands of the catalogue allow 10 minutes for one kernel.
const BUILD: Duration = Duration::from_secs(20 * 60);

/// Why a driver built on this machine may be missing at the next start.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum DriverBuild {
    /// It did not end in time, or nothing could tell.
    Unfinished,
    Failed,
}

/// Waits for the end of the builds, and says so first if there is one. `None` if
/// all is well.
pub(crate) fn wait(machine: &dyn Machine, on_wait: &mut dyn FnMut()) -> Option<DriverBuild> {
    let code = |script, limit| machine.run(script, limit).ok().and_then(|o| o.code);
    if code(BUILDING, QUESTION) != Some(1) {
        on_wait();
        if code(BUILDING_ENDS, BUILD) != Some(0) {
            return Some(DriverBuild::Unfinished);
        }
    }
    (code(BUILD_FAILED, QUESTION) == Some(0)).then_some(DriverBuild::Failed)
}
