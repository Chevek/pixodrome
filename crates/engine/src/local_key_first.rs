//! The local key first: what works is only replaced by what this key signs once Secure Boot has it,
//! and a CachyOS kernel only comes then, already signed. The user may miss the MOK screen, and would
//! then have neither. The first pass asks for the key, the next one does what waited: this is what the
//! plan says of it. `decision.rs` decides it, and `review.rs` checks it once more for the root helper.

use crate::Modification;

/// What asks to enrol the local key. Where this has nothing to do, Secure Boot accepts this key.
pub const LOCAL_KEY_REQUEST: &str = "secure-boot-mok";

/// What a plan leaves for the pass that comes after the MOK screen.
pub(crate) struct NextPass<'a> {
    pub(crate) key: &'a Modification,
    /// In the order of application, with what needs them.
    pub(crate) waiting: Vec<&'a Modification>,
    /// What stays until then, or perhaps: modifications and leftovers. Empty for a kernel.
    pub(crate) kept: Vec<&'a str>,
}

impl<'a> NextPass<'a> {
    pub(crate) fn has(&self, modification: &Modification) -> bool {
        self.waiting.iter().any(|m| m.id == modification.id)
    }

    /// Whether nothing of this pass needs this key yet. Software that waits for it says nothing of a
    /// driver that comes with it.
    pub(crate) fn is_only_for_later(&self, key: &str) -> bool {
        let is_signed = |m: &&Modification| m.signed_by.as_deref() == Some(key);
        self.key.id == key && self.waiting.iter().any(is_signed)
    }

    pub(crate) fn keeps(&self, id: &str) -> bool {
        self.kept.contains(&id)
    }
}
