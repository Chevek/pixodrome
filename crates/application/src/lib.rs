//! Applies a plan. The engine only reads the machine; everything that changes it
//! is here, behind [`Executor`].
//!
//! Three processes share this crate:
//!
//! - the root helper, `pixodrome-helper`: [`helper::run`] reads a list of
//!   identifiers, runs their commands and reports [`Event`]s;
//! - the control of the DNF transactions, `pixodrome-transaction-check`, that DNF
//!   starts while the commands run: [`check`] reads each transaction and blocks
//!   the removals that are not declared (docs/adr/0007);
//! - the interface, in the session of the user: [`flow::ApplyAuthorisation::send`]
//!   starts the helper through [`session::Helper`], gives back its events, then runs
//!   the commands of the session through [`SessionExecutor`].
//!
//! [`flow`] is what every interface shows and asks around that, and what it saves: the only
//! way to the updates, to an application, to what remains, to the saved choices and to a
//! restart. The plan comes from there too. What it calls stays inside this crate.
//! [`update`] is another action of the helper, before an application, and [`uninstall`] the last
//! one.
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
mod in_order;
mod in_session;
mod inherited;
mod kernel_choice;
mod log;
mod log_file;
pub mod mok;
mod next_steps;
mod own_unit;
mod prepared;
mod request;
mod restart;
mod rules;
mod saved_choices;
mod secret;
pub mod session;
mod start;
mod stop;
pub mod transaction;
pub mod uninstall;
pub mod update;
mod updates;
mod user;

pub use background::DriverBuild;
pub use control::{HISTORY, PROOF};
pub use event::{
    Event, FORMAT, FailureReason, LicenseProblem, Outcome, RefusalReason, Report, StepReport,
};
pub use executor::{Commands, Executor, Hold, LOGS, Output, RootSystem};
pub use firmware::{FIRMWARE_UPDATES, FirmwareUpdate};
pub use in_session::{GivenFiles, SessionExecutor, StepFile, UserSession};
pub use inherited::forget_inherited;
pub use log::Log;
pub use log_file::LogFile;
pub use mok::{MokRequest, MokScreen};
pub use request::read_list;
pub use secret::Secret;
pub use stop::{Stop, StopRequest};
pub use update::{UpdateOutcome, UpdatePhase, UpdateReport};
pub use updates::{CHANGED_SINCE_START, CHECK_UPDATES, ONLY_HELD_BACK, UnknownUpdates};
pub(crate) use updates::{SystemUpdates, UpdateSearch};
pub use user::User;
