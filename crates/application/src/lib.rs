//! Applies a plan. The engine only reads the machine; everything that changes it
//! is here, behind [`Executor`].
//!
//! Two processes share this crate:
//!
//! - the root helper, `pixodrome-helper`: [`helper::run`] reads a list of
//!   identifiers, [`apply`] runs their commands and reports [`Event`]s;
//! - the interface, in the session of the user: [`session::apply`] starts the
//!   helper through [`session::Helper`] and gives back its events.
//!
//! The events are described in `docs/evenements-json.md`.

mod apply;
mod event;
mod executor;
pub mod helper;
mod request;
mod rules;
pub mod session;
mod stop;
mod user;

pub use apply::apply;
pub use event::{Event, FORMAT, FailureReason, Outcome, RefusalReason, Report, StepReport};
pub use executor::{Commands, Executor, Hold, RootSystem};
pub use request::{Step, read_list};
pub use stop::{Stop, StopRequest};
pub use user::User;
