//! The flow: what every interface shows and asks, in what order, and what is saved for the
//! user (docs/adr/0012). One module for each part.
//!
//! The interface leads: it asks for what comes next, shows it in its own way, then gives
//! the answer. Nothing here waits for the user nor calls the interface back, except
//! [`UpdatePreparation::run`] and [`ApplyAuthorisation::send`], that the interface runs when it
//! wants to. It gets facts and codes, never sentences. What must be written for the user is written here, so that no interface
//! forgets it.

mod authorisation;
mod background_build;
mod before_updates;
mod code;
mod downloaded_file;
mod end;
mod left_out;
mod license;
mod plan;
mod preliminaries;
mod remote;
mod restart;
mod resume;
mod scheduled_update;
mod search;
mod secure_boot;
mod task;
mod unfinished;
mod uninstall;
mod updates_first;

pub use crate::next_steps::{NextPass, NextPassStart};
pub use crate::prepared::remove_left;
pub use crate::saved_choices::{Awaited, SavedChoices};
pub use authorisation::{ApplyAuthorisation, AuthorisationRefusal};
pub use background_build::{
    AfterFailedBuild, BuildBeforeRestart, BuildEnd, BuildInProgress, DEFAULT_HAS_MODULE,
    FAILED_BUILDS, FailedBuild, UpdateRestart, WITHOUT_MODULE, may_start_without_driver,
};
pub use before_updates::{CodeBeforeUpdates, UpdatesNext};
pub use code::{CodeAdvice, LostCode};
pub use downloaded_file::{FileAnswer, FileQuestion, file_questions};
pub use end::{Answers, End, EndInputs, Question, Remaining, RestartRefusal};
pub use left_out::{left_out, still_needs_root, still_to_run};
pub use license::{LicenseAnswer, LicenseQuestion, LicenseStatus, Preparation};
pub use pixodrome_engine::is_remote_session;
pub use plan::{Planned, plan, without_declined};
pub use preliminaries::{Preliminaries, PreliminaryInputs, PreliminaryStep, only_repairs_driver};
pub use remote::OnSite;
pub use restart::{
    ChoicesOutcome, During, RestartReason, RestartRequest, RestartingDesktop, Screen,
    restarting_desktop,
};
pub use resume::{Changes, LeftOut, Resumed};
pub use scheduled_update::ScheduledUpdate;
pub use search::SearchInProgress;
pub use secure_boot::{
    FirmwareRestart, FirmwareSettings, SecureBootChange, SecureBootInputs, SecureBootNext,
    SecureBootPreparation, SecureBootPrepared, SecureBootRefusal, SecureBootTurn,
};
pub use unfinished::UnfinishedBeforeUpdates;
pub use uninstall::{Kept, Leaving, UninstallRequest, Uninstallation, uninstall};
pub use updates_first::{NeedsInProgress, UpdateAgreement, UpdatePreparation};
