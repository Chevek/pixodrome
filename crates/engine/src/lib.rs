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
//! The first and the third read the machine through [`Machine`]: [`System`] is
//! the real one.

/// The catalogue that the package installs, which only root can change.
pub const INSTALLED_CATALOGUE: &str = "/usr/share/pixodrome/modifications.toml";

mod analysis;
mod catalogue;
mod detections;
mod machine;
mod plan;
mod resolution;
mod states;
mod suitability;

pub use analysis::{Analysis, Desktop, Refusal, SUPPORTED_FEDORA, analyse};
pub use catalogue::{
    ActionKind, Catalogue, CatalogueError, Disposition, Leftover, Mode, Modification, OwnAction,
    Place, Rule, TakesEffect, Violation, load_catalogue,
};
pub use detections::{Answer, Detection};
pub use machine::{CommandOutput, Machine, System};
pub use plan::{
    ChoiceError, Choices, Excluded, ExcludedReason, LeftInPlaceReason, LeftoverOutcome, Plan,
    PlannedLeftover, Retained, RetainedReason, Warning, compute_plan,
};
pub use states::{RunCheck, State, UndeterminedReason};
