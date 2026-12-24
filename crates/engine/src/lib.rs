//! The Pixodrome engine: it reads the catalogue, analyses the machine and
//! computes the plan. It never changes the system and never needs root.
//!
//! Its public interface is three operations: [`load_catalogue`], [`analyse`],
//! completed by [`Analysis::check_states`], and [`compute_plan`].

mod analysis;
mod catalogue;
mod detections;
mod machine;
mod plan;
mod states;

pub use analysis::{Analysis, Desktop, Refusal, SUPPORTED_FEDORA, analyse};
pub use catalogue::{Catalogue, CatalogueError, Mode, Modification, load_catalogue};
pub use detections::{Answer, Detection};
pub use machine::{CommandOutput, Machine, System};
pub use plan::{Excluded, ExcludedReason, Plan, Retained, RetainedReason, compute_plan};
pub use states::{State, UndeterminedReason};
