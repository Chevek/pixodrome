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
//!   helper through [`session::Helper`] and gives back its events.
//!
//! The events are described in `docs/evenements-json.md`.

mod apply;
pub mod check;
mod control;
mod event;
mod executor;
pub mod helper;
mod request;
mod rules;
pub mod session;
pub mod transaction;
mod user;

pub use apply::apply;
pub use control::{HISTORY, PROOF};
pub use event::{Event, FORMAT, FailureReason, Outcome, RefusalReason, Report, StepReport};
pub use executor::{Commands, Executor, Output, RootSystem};
pub use request::{Step, read_list};
pub use user::User;
