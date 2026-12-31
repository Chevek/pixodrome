//! Applies a plan. The engine only reads the machine; everything that changes it
//! is here, behind [`Executor`].
//!
//! Three processes share this crate:
//!
//! - the root helper, `pixodrome-helper`: [`helper::run`] reads a list of
//!   identifiers, [`apply`] runs their commands and reports [`Event`]s;
//! - the control of the DNF transactions, `pixodrome-transaction-check`, that DNF
//!   starts while the commands run: [`check`] reads each transaction and blocks
//!   the removals that are not declared (docs/adr/0007);
//! - the interface, in the session of the user: [`session::apply`] starts the
//!   helper through [`session::Helper`], gives back its events, then runs the
//!   commands of the session through [`SessionExecutor`].
//!
//! [`flow`] is what every interface shows and asks around that, and what it keeps.
//! [`update`] is the other action of the helper, before an application.
//!
//! The events are described in `docs/evenements-json.md`.

mod apply;
pub mod background;
pub mod check;
mod control;
mod desktop_restart;
mod event;
mod executor;
mod firmware;
pub mod flow;
pub mod helper;
mod in_session;
mod inherited;
pub mod kernel_choice;
mod log;
mod log_file;
pub mod mok;
mod next_steps;
mod request;
mod restart;
mod rules;
pub mod saved_choices;
mod secret;
pub mod session;
mod start;
mod stop;
pub mod transaction;
pub mod update;
mod updates;
mod user;

pub use apply::apply;
pub use background::DriverBuild;
pub use control::{HISTORY, PROOF};
pub use event::{Event, FORMAT, FailureReason, Outcome, RefusalReason, Report, StepReport};
pub use executor::{Commands, Executor, Hold, LOGS, Output, RootSystem};
pub use firmware::{FIRMWARE_UPDATES, FirmwareUpdate, firmware_updates};
pub use in_session::{InSession, SessionExecutor, UserSession};
pub use inherited::forget_inherited;
pub use log::Log;
pub use log_file::LogFile;
pub use mok::{MokRequest, MokScreen};
pub use next_steps::{NextPass, NextPassStart, NextSteps, without_application};
pub use request::read_list;
pub use saved_choices::{Awaited, SavedChoices};
pub use secret::Secret;
pub use stop::{Stop, StopRequest};
pub use update::{UpdateOutcome, UpdatePhase, UpdateReport};
pub use updates::{
    CHANGED_SINCE_START, CHECK_UPDATES, ONLY_HELD_BACK, SystemUpdates, UnknownUpdates,
    UpdateSearch, changed_since_start, system_updates,
};
pub use user::User;
