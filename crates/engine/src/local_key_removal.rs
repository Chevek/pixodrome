//! Back to the protected games from the local key, which they refuse. The user asks for it, and
//! the plan then removes this key only, after what the computer needs to start without it. What
//! this key signed stays on the machine, and no longer starts. See docs/adr/0011.

use crate::{Catalogue, Modification};

/// What asks to remove the local key.
pub const LOCAL_KEY_REMOVAL: &str = "akmods-key-removal";

/// How the user sees the enrolled keys, for every interface to show.
pub const LIST_ENROLLED_KEYS: &str = "mokutil --list-enrolled";

pub(crate) fn removal(catalogue: &Catalogue) -> Option<&Modification> {
    let mut modifications = catalogue.modifications.iter();
    modifications.find(|m| m.id == LOCAL_KEY_REMOVAL)
}
