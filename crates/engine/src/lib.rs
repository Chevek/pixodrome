//! The Pixodrome engine: it reads the catalogue, analyses the machine and
//! computes the plan. It never changes the system and never needs root.
//!
//! Its public interface is three operations: [`load_catalogue`], [`analyse`]
//! and [`compute_plan`].

mod analysis;
mod catalogue;
mod detections;
mod gpu;
mod gpu_ids;
mod machine;
mod plan;

pub use analysis::{Analysis, Desktop, Refusal, SUPPORTED_FEDORA, analyse};
pub use catalogue::{
    Catalogue, CatalogueError, Mode, Modification, Rule, Violation, load_catalogue,
};
pub use detections::{Answer, Detection};
pub use machine::{Machine, System};
pub use plan::{
    ChoiceError, Choices, Excluded, ExcludedReason, Plan, Retained, RetainedReason, Warning,
    compute_plan,
};
