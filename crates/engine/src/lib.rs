//! The Pixodrome engine: it reads the catalogue, analyses the machine and
//! computes the plan. It never changes the system and never needs root.
//!
//! Its public interface is three operations: [`load_catalogue`], [`analyse`]
//! and [`compute_plan`].

mod analysis;
mod catalogue;
mod machine;
mod plan;

pub use analysis::{Analysis, Answer, Desktop, Detection, Refusal, SUPPORTED_FEDORA, analyse};
pub use catalogue::{Catalogue, CatalogueError, Mode, Modification, load_catalogue};
pub use machine::{Machine, System};
pub use plan::{Excluded, ExcludedReason, Plan, Retained, RetainedReason, compute_plan};
