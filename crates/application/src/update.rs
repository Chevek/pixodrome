//! The preliminary update: a fixed action of the root helper, without any parameter
//! (docs/adr/0002). DNF prepares the updates of the system, the user agrees, and the
//! next start installs them. Nothing is armed before that, so whatever ends the helper
//! earlier leaves a start like any other.
//!
//! - [`helper`] is the root side, started with [`ARGUMENT`];
//! - [`session`] is the side of the interface;
//! - [`conditions`] is what the interface shows before: size, space, connection, battery;
//! - [`module`] builds the NVIDIA module that the updates need;
//! - [`held`] is what waits because this module does not build;
//! - [`last`] tells what became of it after the restart.

mod answers;
pub mod conditions;
pub mod flatpaks;
pub mod held;
pub(crate) mod helper;
pub mod last;
pub mod module;
mod prepared;
pub mod scheduled;
pub mod session;

use pixodrome_engine::UnknownCode;
use serde::{Deserialize, Serialize};

use crate::FailureReason;

/// The only argument of the helper for this action. No modification has such a name.
pub const ARGUMENT: &str = "--update-system";

/// What the interface writes on the input of the helper to agree, alone on its line and
/// only after [`crate::Event::UpdateReady`], once for each. Anything else cancels, as its
/// end does.
pub const AGREEMENT: &str = "accept";

/// The `id` of the events that a step of an application has too.
pub const STEP: &str = "system-update";

macro_rules! prepare {
    ($refresh:literal) => {
        concat!(
            r#"
if [[ "$(readlink /system-update)" == /usr/lib/sysimage/libdnf5/offline ]]; then rm /system-update; fi
dnf upgrade --offline"#,
            $refresh,
            r#" -y --setopt='*.skip_if_unavailable=1' \
    --setopt=fedora.skip_if_unavailable=0 --setopt=updates.skip_if_unavailable=0
"#
        )
    };
}

/// Downloads the updates and tests their transaction, under the control. An update armed
/// earlier by DNF is first disarmed: this one takes its place. Only the repositories of
/// Fedora must answer, whatever their files say, as for [`crate::CHECK_UPDATES`].
pub const PREPARE: &str = prepare!(" --refresh");

/// The same, with the lists that [`module`] has just read: with newer ones, a kernel could
/// come without its NVIDIA module.
pub const PREPARE_AS_READ: &str = prepare!("");

/// Where DNF keeps the transaction that [`PREPARE`] leaves for the next start.
pub const PREPARED: &str = "/usr/lib/sysimage/libdnf5/offline/transaction.json";

/// The next start will install what is prepared. Does not restart.
pub const ARM: &str = "DNF_SYSTEM_UPGRADE_NO_REBOOT=1 dnf offline reboot -y";

/// Whether the next start will do it: DNF says nothing if another tool was first.
pub const IS_ARMED: &str = r#"[[ "$(readlink /system-update)" == /usr/lib/sysimage/libdnf5/offline ]] &&
grep -qx 'status = "ready"' /usr/lib/sysimage/libdnf5/offline/offline-transaction-state.toml"#;

/// Removes what is prepared, armed or not. DNF would also disarm the update of another
/// tool, such as Discover: its link is put back, even if it came during this command.
pub const CLEAN: &str = r#"
other="$(readlink /system-update || true)"
if [[ $other == /usr/lib/sysimage/libdnf5/offline ]]; then rm /system-update; other=; fi
dnf offline clean
if [[ -z $other && -e /var/lib/PackageKit/offline-update-action ]]; then other=/var/lib/PackageKit/prepared-update; fi
if [[ $other && ! -L /system-update ]]; then ln -s -- "$other" /system-update; fi
"#;

/// What the helper is doing.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum UpdatePhase {
    /// In the session of the user, before the helper starts: see [`flatpaks`].
    UserFlatpaks,
    SystemFlatpaks,
    /// Only with the NVIDIA driver of Terra: finds whether its module must be built, and gets
    /// what this needs.
    PreparingModule,
    /// Only if a kernel or this driver changes: see [`crate::Event::ModuleBuild`].
    BuildingModule,
    /// DNF downloads the updates and tests them. The longest one, usually.
    Preparing,
    /// The user has agreed.
    Arming,
    /// What was prepared is being removed.
    Cleaning,
    /// That of a newer helper.
    #[serde(untagged)]
    Other(String),
}

/// How the preliminary update ended.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct UpdateReport {
    pub outcome: UpdateOutcome,
    /// What was prepared could not be removed: the next start may still install it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub left_behind: bool,
    /// The files made to build the NVIDIA module could not all be removed. They install
    /// nothing, and the next update removes them.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub module_left_behind: bool,
}

impl UpdateReport {
    /// Cancelled before DNF did anything.
    const NOT_PREPARED: Self = Self {
        outcome: UpdateOutcome::Cancelled,
        left_behind: false,
        module_left_behind: false,
    };
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(tag = "code", rename_all = "kebab-case")]
pub enum UpdateOutcome {
    /// The next start will install the updates.
    Armed,
    /// DNF finds nothing that it can update, even if it announced something.
    NothingToDo,
    /// The user did not agree, or the interface asked to stop or is gone.
    Cancelled,
    Failed {
        reason: FailureReason,
        /// As in [`crate::Outcome::Failed`].
        messages: Vec<String>,
    },
    /// That of a newer helper.
    #[serde(untagged)]
    Other(UnknownCode),
}
