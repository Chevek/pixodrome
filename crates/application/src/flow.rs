//! The flow: what every interface shows and asks, in what order, and what is kept for the
//! user (docs/adr/0012). One module for each part.
//!
//! The interface leads: it asks for what comes next, shows it in its own way, then gives
//! the answer. Nothing here waits for the user nor calls the interface back. It gets facts
//! and codes, never sentences. What must be written for the user is written here, so that
//! no interface forgets it.

mod end;
mod restart;

pub use end::{End, EndInputs, LostCode, Remaining};
pub use restart::{During, Kept, RestartReason, RestartRequest};
