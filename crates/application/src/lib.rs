//! Applies a plan. The engine only reads the machine; everything that changes it
//! is here, behind [`Executor`].
//!
//! Two processes share this crate:
//!
//! - the root helper, `pixodrome-helper`: [`helper::run`] reads a list of
//!   identifiers, [`apply`] runs their commands and reports [`Event`]s;
//! - the interface, in the session of the user: [`session::apply`] starts the
//!   helper through [`session::Helper`], gives back its events, then runs the
//!   commands of the session through [`SessionExecutor`].
//!
//! The events are described in `docs/evenements-json.md`.

mod apply;
pub mod background;
mod event;
mod executor;
pub mod helper;
mod in_session;
mod log;
mod log_file;
pub mod mok;
mod next_steps;
mod request;
mod rules;
mod secret;
pub mod session;
mod stop;
mod updates;
mod user;

pub use apply::apply;
pub use background::DriverBuild;
pub use event::{Event, FORMAT, FailureReason, Outcome, RefusalReason, Report, StepReport};
pub use executor::{Commands, Executor, Hold, LOGS, RootSystem};
pub use in_session::{InSession, SessionExecutor, UserSession};
pub use log::Log;
pub use log_file::LogFile;
pub use mok::{MokRequest, MokScreen};
pub use next_steps::NextSteps;
pub use request::{Step, read_list};
pub use secret::Secret;
pub use stop::{Stop, StopRequest};
pub use updates::{CHECK_UPDATES, SystemUpdates, system_updates};
pub use user::User;
