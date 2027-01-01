//! The Pixodrome engine: it reads the catalogue, analyses the machine and
//! computes the plan. It never changes the system and never needs root.
//!
//! Its public interface is four operations, in this order:
//!
//! 1. [`analyse`] establishes the detections, or refuses the machine;
//! 2. [`load_catalogue`] reads the catalogue, or refuses it;
//! 3. [`Analysis::check_states`] completes the analysis with the state of the
//!    modifications and the leftovers of this catalogue. Without it, they are
//!    all undetermined;
//! 4. [`compute_plan`] follows the choices of the user. It is pure: to call
//!    again at each choice, with the same analysis.
//!
//! The root helper calls [`analyse_as_root`] instead of the first, then [`objections`] on the
//! list that it receives, which may not come from [`compute_plan`].
//!
//! [`session_desktop`] tells whether the session is one of a desktop that can restart the
//! computer: the one of the analysis may only be installed. In a console or by SSH,
//! [`desktop_open_elsewhere`] finds the one that the same user has open. [`is_remote_session`] tells
//! whether the user is away from the computer.
//!
//! If the user is there to answer, [`offer_updates`] completes the plan of an application.
//!
//! Apart from the plan, [`uninstall_objections`] tells what prevents the uninstallation of
//! software, for the interface then for the root helper, and [`check_eac`] tells what the startup in progress has of the
//! conditions of Easy Anti-Cheat v2, from the first operation only.
//!
//! The first, the third and this one read the machine through [`Machine`]: [`System`] is
//! the real one.

/// The catalogue that the package installs, which only root can change.
pub const INSTALLED_CATALOGUE: &str = "/usr/share/pixodrome/modifications.toml";

// The fake machine of the tests names this crate from outside: `decision/simulated.rs` uses it too.
#[cfg(test)]
extern crate self as pixodrome_engine;

mod analysis;
mod cachyos;
mod catalogue;
mod date;
mod decided;
mod decision;
mod default_kernel;
mod detections;
mod downloaded_file;
mod driver_module;
mod eac;
mod end_of_life;
mod expected_restart;
mod former_fedora_kernel;
mod former_key;
mod installed_desktops;
mod kept_kernel;
mod local_key_first;
mod local_key_removal;
mod machine;
mod offered_update;
mod open_desktop;
mod plan;
mod precautions;
mod remote_session;
mod resolution;
mod review;
mod role;
mod secure_boot;
mod session_desktop;
mod setup_mode;
mod software_conflicts;
mod software_module;
mod states;
mod suitability;
mod unfinished_driver;
mod uninstall;
mod unknown_code;
mod user_data;

pub use analysis::{Analysis, Desktop, Refusal, SUPPORTED_FEDORA, analyse, analyse_as_root};
pub use catalogue::{
    ActionKind, Afterwards, Catalogue, CatalogueError, Disposition, Leftover, Mode, Modification,
    NoticeIfOnly, OwnAction, Place, Rule, Step, TakesEffect, Uninstall, Violation, load_catalogue,
};
pub use date::Date;
pub use default_kernel::{
    FOLLOW_DEFAULT_KERNEL, SHOW_DEFAULT_ENTRY, asks_for_fedora, with_fedora_kept,
};
pub use detections::{
    Answer, Brand, Detection, FORMER_LOCAL_KEY, LOCAL_KEY, LocalKey, NO_LOCAL_KEY,
    default_kernel_followed, known_local_key,
};
pub use downloaded_file::{
    DownloadedFile, FileRefusal, FoundFile, GuidedStep, LICENSE_TEXT, License, Space,
};
pub use driver_module::{
    DRIVER_ELSEWHERE_CHECK, DRIVER_MODULE_CHECK, DRIVER_MODULE_KERNELS, DRIVER_SIGNATURE_CHECK,
    REBUILD_DRIVER,
};
pub use eac::{
    ContraryOption, EacCheck, EacCondition, EacState, EacSubject, FaultyModule, ModuleSignature,
    Startup, check_eac,
};
pub use end_of_life::EndOfLife;
pub use expected_restart::{EXPECTED_RESTART, ExpectedRestart, MokRequest, MokScreen};
pub use former_fedora_kernel::{
    FormerFedoraKernel, KernelReplacement, SIGNED_DRIVER_IMAGE_CHECK, SIGNED_DRIVER_KERNEL,
};
pub use former_key::{
    DRIVER_LOCAL_KEY_CHECK, FORMER_KEY_KERNELS_CHECK, FORMER_PERSONAL_KEY, FormerKeyStep,
    MOK_KERNELS_CHECK, REBUILD_DRIVER_LOCALLY, REBUILD_OTHER_MODULES,
};
pub use kept_kernel::{
    FEDORA_SIGNATURE_CHECK, KEPT_KERNEL_CHECK, KeptKernel, OLDER_KERNEL_ROOM, OlderKernelRoom,
    kept_kernel,
};
pub use local_key_first::{LOCAL_KEY_REQUEST, signs_what_waits};
pub use local_key_removal::{LIST_ENROLLED_KEYS, LOCAL_KEY_REMOVAL};
pub use machine::{CommandOutput, Machine, System};
pub use offered_update::{offer_updates, plan_with_updates};
pub use open_desktop::{OPEN_DESKTOP_CHECK, desktop_open_elsewhere};
pub use plan::{
    ChoiceError, Choices, Excluded, ExcludedReason, FedoraDefault, LeftInPlaceReason,
    LeftoverOutcome, NotReady, NotReadyReason, OlderKernelPossible, Plan, PlannedLeftover,
    REMOVE_SUPERSEDED_KERNEL, Retained, RetainedReason, StartingKernel, Warning, WayOut,
    compute_plan,
};
pub use precautions::{Obstacle, Precautions, precautions};
pub use remote_session::{REMOTE_SESSION_CHECK, is_remote_session};
pub use review::{Objection, objections};
pub use role::{LeftoverRole, Role};
pub use secure_boot::{
    KernelRefusal, REMOVE_REFUSED_KERNELS, RefusedKernels, SecureBoot, SecureBootEffect,
    SecureBootState, refused_kernels,
};
pub use session_desktop::session_desktop;
pub use setup_mode::{KERNEL_IN_USE_CHECK, OTHER_KERNELS_CHECK};
pub use software_conflicts::{SoftwareLoss, StoppedSoftware, lost_with_secure_boot};
pub use states::{RunCheck, State, UndeterminedReason};
pub use unfinished_driver::{OutOfSpace, UNFINISHED_DRIVER_CHECK, UnfinishedDriver};
pub use uninstall::{Notice, notices_here, uninstall_objections, uninstalled_with};
pub use unknown_code::UnknownCode;
pub use user_data::{DataFound, DataPath, UserData, Whereabouts, user_data};
