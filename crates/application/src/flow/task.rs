//! What takes a while, and that the interface runs itself, from a thread of its own if it must stay
//! responsive. To abandon it changes nothing: its result only counts once it is given back, and for
//! the attempt that asked for it.

use std::sync::Arc;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Task<T> {
    /// Shared by the copies of this one only: the result of another one may be old.
    origin: Arc<()>,
    result: Option<T>,
}

impl<T> Task<T> {
    pub(super) fn new() -> Self {
        Self {
            origin: Arc::default(),
            result: None,
        }
    }

    pub(super) fn end(&mut self, result: T) {
        self.result = Some(result);
    }

    pub(super) fn result(&self) -> Option<&T> {
        self.result.as_ref()
    }

    /// The result of `given`, if it is this one and if it has ended.
    pub(super) fn result_of(&self, given: Self) -> Option<T> {
        given
            .result
            .filter(|_| Arc::ptr_eq(&self.origin, &given.origin))
    }
}
