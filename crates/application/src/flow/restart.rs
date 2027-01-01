//! The restart, in two steps, as the desktop may close the interface at once: the choices
//! are saved and what comes is told, then the desktop is asked, or systemd without one.

use pixodrome_engine::{
    Choices, Machine, desktop_open_elsewhere, is_remote_session, session_desktop,
};

use crate::desktop_restart::{NotRestarted, Restart, Restarter, restart};
pub use crate::desktop_restart::{RestartingDesktop, Screen};
use crate::saved_choices::{Awaited, SavedChoices};

/// The desktop that restarts this computer: it lets the user save the documents, or cancel, and
/// without an answer, it restarts after a while. `None` if systemd does it: **the applications are
/// then closed at once, without asking anything**, and the interface says so before its question.
///
/// The one of this session or, in a console and by SSH, the one that the same user has open on this
/// computer. Never a desktop that is only installed: asking it could start its service.
pub fn restarting_desktop(machine: &dyn Machine) -> Option<RestartingDesktop> {
    let of_session = session_desktop(machine).map(|desktop| RestartingDesktop {
        desktop,
        screen: Screen::OfThisSession,
    });
    of_session.or_else(|| {
        desktop_open_elsewhere(machine).map(|desktop| RestartingDesktop {
            desktop,
            screen: if is_remote_session(machine) {
                Screen::Distant
            } else {
                Screen::OtherConsole
            },
        })
    })
}

/// Why an interface makes the computer restart, apart from the end of an application: only
/// [`super::End`] gives that restart, once the user has the code of the MOK screen. A reason that is
/// `non_exhaustive` is only for the step that checks its restart: no interface can make it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RestartReason {
    /// The user turns Secure Boot on or off, in the settings of the firmware.
    SecureBoot,
    /// The updates that Pixodrome has just scheduled. The user has already agreed.
    PreparedUpdates,
    /// An update that was already scheduled: by Pixodrome earlier, or by another tool. From
    /// [`super::Preliminaries`] only.
    #[non_exhaustive]
    ScheduledUpdate { is_ours: bool },
    /// Packages have changed since the computer started.
    ChangedPackages,
}

impl RestartReason {
    fn restart(self) -> Restart {
        match self {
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
            Self::SecureBoot | Self::ChangedPackages => During::of(self.restart()),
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

impl During {
    /// If this restart installs nothing.
    fn of(restart: Restart) -> Self {
        match restart {
            Restart::Normal => Self::Nothing,
            Restart::FirmwareSettings => Self::OpensFirmware,
        }
    }
}

/// What became of the choices. `remaining` is what is still to do or to confirm after the
/// restart, by identifier: empty if only the settings of the firmware remain, now or at the pass that
/// follows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChoicesOutcome {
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

impl ChoicesOutcome {
    /// Saves the choices, instead of the earlier ones.
    fn new(
        machine: &dyn Machine,
        during: During,
        choices: &Choices,
        remaining: Option<Vec<String>>,
    ) -> Self {
        let Some(remaining) = remaining else {
            return Self::NotNeeded;
        };
        let awaited = match during {
            During::Nothing => Awaited::Restart,
            During::OpensFirmware => Awaited::Firmware,
            During::InstallsUpdates { .. } => Awaited::OfflineUpdate,
        };
        match SavedChoices::save(machine, awaited, &remaining, choices) {
            Ok(()) => Self::Saved { remaining },
            Err(error) => Self::NotSaved {
                remaining,
                reason: error.to_string(),
            },
        }
    }
}

/// A restart that can be asked for. To show before that. Without [`Self::send`], nothing
/// restarts, and the choices stay saved.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct RestartRequest {
    /// `None` if [`super::End`] gave it.
    pub reason: Option<RestartReason>,
    restart: Restart,
    /// Who is asked: [`restarting_desktop`]. `None` for systemd.
    pub desktop: Option<RestartingDesktop>,
    is_remote: bool,
    pub during: During,
    pub choices: ChoicesOutcome,
}

impl RestartRequest {
    /// Saves the choices, instead of the earlier ones. To call before the question about the
    /// restart, so that no answer loses them. For [`RestartReason::ChangedPackages`], only
    /// after a yes: without this restart, the application goes on.
    ///
    /// **Refuses nothing**, except the settings of the firmware from a remote session, with
    /// [`Self::is_out_of_reach`]. It does not check that the user has a code that waits for the MOK
    /// screen, that what the next start needs has succeeded, nor that no driver is being built:
    /// only [`super::End::restart_request`] does, and [`super::Preliminaries`] for an update that
    /// was already scheduled. Until the other restarts have their own checks here
    /// (docs/feuille-de-route.md, second part of the flow), the interface has to make sure of it:
    /// before updates, with [`super::UnfinishedBeforeUpdates`], [`super::BuildBeforeRestart`] and
    /// [`super::CodeBeforeUpdates`], in this order.
    ///
    /// `remaining` is what the plan still has to do: [`pixodrome_engine::Plan::ids_to_run`].
    pub fn new(
        machine: &dyn Machine,
        reason: RestartReason,
        choices: &Choices,
        remaining: Vec<String>,
    ) -> Self {
        let during = reason.during();
        Self {
            reason: Some(reason),
            restart: reason.restart(),
            desktop: restarting_desktop(machine),
            is_remote: is_remote_session(machine),
            during,
            choices: ChoicesOutcome::new(machine, during, choices, Some(remaining)),
        }
    }

    /// For [`super::End`] only, which refuses to give it before the code is noted. `remaining` is
    /// `None` if nothing is worth resuming.
    pub(super) fn after_application(
        machine: &dyn Machine,
        restart: Restart,
        choices: &Choices,
        remaining: Option<Vec<String>>,
    ) -> Self {
        let during = During::of(restart);
        Self {
            reason: None,
            restart,
            desktop: restarting_desktop(machine),
            is_remote: is_remote_session(machine),
            during,
            choices: ChoicesOutcome::new(machine, during, choices, remaining),
        }
    }

    /// Whether [`Self::send`] refuses it, whatever the user answers: it opens the settings of the
    /// firmware, which nobody could leave from a remote session. To ask nothing then, and to say
    /// that this is to be done in front of the computer.
    pub fn is_out_of_reach(&self) -> bool {
        self.is_remote && self.restart == Restart::FirmwareSettings
    }

    /// Asks for the restart: only after the user has said yes. The only way to restart, for
    /// every interface.
    ///
    /// Returns once it is accepted, or once it is known that it will not take place: the user
    /// may take minutes to save the documents. A window calls it from a thread of its own,
    /// with a clone, to stay responsive. The desktop may close the interface before that.
    pub fn send(&self, restarter: &dyn Restarter) -> Result<(), NotRestarted> {
        restart(restarter, self.desktop, self.restart, self.is_remote)
    }
}
