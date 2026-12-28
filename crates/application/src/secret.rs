//! A text that must enter neither a log nor an event, such as the MOK code.

use std::fmt;

use serde::Deserialize;

/// A text that only the user may read, such as the MOK code. It cannot be
/// serialised nor displayed, so it enters neither a log nor an event by mistake:
/// an event that carries one does not compile until it is kept out of the logs,
/// as [`crate::Event::MokCode`] is.
#[derive(Clone, PartialEq, Eq, Deserialize)]
#[serde(transparent)]
pub struct Secret(String);

impl Secret {
    /// Only to give it to the interface, to the user, or to the program that asks
    /// for it.
    pub fn reveal(&self) -> &str {
        &self.0
    }

    /// This text without the secret, that a command should not have written.
    pub(crate) fn hide_in(&self, text: &str) -> String {
        text.replace(&self.0, "******")
    }
}

impl From<&str> for Secret {
    fn from(text: &str) -> Self {
        Self(text.into())
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        formatter.write_str("(secret)")
    }
}
