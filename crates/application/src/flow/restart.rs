//! The restart, in two steps, as the desktop may close the interface at once: the choices
//! are kept and what comes is told, then the desktop is asked.

use pixodrome_engine::{Choices, Desktop, Machine};

use crate::desktop_restart::{NotRestarted, Restart, Restarter, restart};
use crate::{Awaited, SavedChoices};

/// Why the computer is to restart.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RestartReason {
    /// What an application changed, or what remains after it: the restart of
    /// [`crate::NextSteps`].
    Application(Restart),
    /// The user turns Secure Boot on or off, in the settings of the firmware.
    SecureBoot,
    /// The updates that Pixodrome has just scheduled. The user has already agreed.
    PreparedUpdates,
    /// An update that was already scheduled: by Pixodrome earlier, or by another tool.
    ScheduledUpdate { is_ours: bool },
    /// Packages have changed since the computer started.
    ChangedPackages,
}

impl RestartReason {
    fn restart(self) -> Restart {
        match self {
            Self::Application(restart) => restart,
            Self::SecureBoot => Restart::FirmwareSettings,
            Self::PreparedUpdates | Self::ScheduledUpdate { .. } | Self::ChangedPackages => {
                Restart::Normal
            }
        }
    }

    fn during(self) -> During {
        match self {
            Self::PreparedUpdates => During::InstallsUpdates {
                can_be_cancelled: true,
            },
            Self::ScheduledUpdate { is_ours } => During::InstallsUpdates {
                can_be_cancelled: is_ours,
            },
            Self::Application(_) | Self::SecureBoot | Self::ChangedPackages => {
                match self.restart() {
                    Restart::Normal => During::Nothing,
                    Restart::FirmwareSettings => During::OpensFirmware,
                }
            }
        }
    }
}

/// What happens before the login screen comes back, and what still waits if the restart
/// does not take place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum During {
    /// Nothing more than a restart. What an application changed still waits without it, and
    /// the next plan recalls it.
    Nothing,
    /// The settings of the firmware open. Nothing waits without this restart: the next one
    /// does not open them.
    OpensFirmware,
    /// Updates are installed: the computer must not be turned off. Without this restart,
    /// they stay scheduled, and the next one installs them.
    InstallsUpdates {
        /// Whether to tell the user how to do without them. Those of another tool are left
        /// to it.
        can_be_cancelled: bool,
    },
}

/// What became of the choices. `remaining` is what is still to do or to confirm after the
/// restart, by identifier: empty if only the settings of the firmware remain.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kept {
    /// Nothing remains after this restart.
    NotNeeded,
    /// To resume after the restart. The user can forget them, and must know it.
    Saved { remaining: Vec<String> },
    /// They could not be saved, for this reason. This prevents nothing, but the user will
    /// have to give them again.
    NotSaved {
        remaining: Vec<String>,
        reason: String,
    },
}

/// A restart that can be asked for. To show before that. Without [`Self::send`], nothing
/// restarts, and the choices stay kept.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct RestartRequest {
    pub reason: RestartReason,
    /// Who is asked: it lets the user save the documents, or cancel. Without an answer, it
    /// restarts after a while.
    pub desktop: Desktop,
    pub during: During,
    pub kept: Kept,
}

impl RestartRequest {
    /// Keeps the choices, instead of the earlier ones. To call before the question about the
    /// restart, so that no answer loses them. For [`RestartReason::ChangedPackages`], only
    /// after a yes: without this restart, the application goes on.
    ///
    /// `remaining` is what the plan still has to do: [`crate::saved_choices::remaining`]
    /// after an application, [`pixodrome_engine::Plan::ids_to_run`] before. `None`: nothing
    /// is worth resuming.
    pub fn new(
        machine: &dyn Machine,
        desktop: Desktop,
        reason: RestartReason,
        choices: &Choices,
        remaining: Option<Vec<String>>,
    ) -> Self {
        let during = reason.during();
        let awaited = match during {
            During::Nothing => Awaited::Restart,
            During::OpensFirmware => Awaited::Firmware,
            During::InstallsUpdates { .. } => Awaited::OfflineUpdate,
        };
        let kept = match remaining {
            None => Kept::NotNeeded,
            Some(remaining) => match SavedChoices::save(machine, awaited, &remaining, choices) {
                Ok(()) => Kept::Saved { remaining },
                Err(error) => Kept::NotSaved {
                    remaining,
                    reason: error.to_string(),
                },
            },
        };
        Self {
            reason,
            desktop,
            during,
            kept,
        }
    }

    /// Asks for the restart: only after the user has said yes. The only way to restart, for
    /// every interface.
    ///
    /// Returns once it is accepted, or once it is known that it will not take place: the user
    /// may take minutes to save the documents. A window calls it from a thread of its own,
    /// with a clone, to stay responsive. The desktop may close the interface before that.
    pub fn send(&self, restarter: &dyn Restarter) -> Result<(), NotRestarted> {
        restart(restarter, self.desktop, self.reason.restart())
    }
}
