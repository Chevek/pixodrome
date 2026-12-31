//! The restart that earlier applications wait for. The root helper records it in a
//! file, which this module reads: the user may refuse the restart, and forget it.

use serde::{Deserialize, Serialize};

use crate::Machine;

/// Only root can write there, and everyone can read it. Every start of the computer
/// empties `/run`: whatever restarted it, nothing is expected any more.
pub const EXPECTED_RESTART: &str = "/run/pixodrome-restart.json";

/// What waits for the restart, by identifier.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, Serialize)]
pub struct ExpectedRestart {
    /// The modifications that only take effect then, in the order in which they were
    /// applied. Empty if only the MOK screen waits, for a step that failed after its request.
    pub modifications: Vec<String>,
    /// Those that this start needs, but that did not succeed.
    #[serde(default)]
    pub unfinished: Vec<String>,
    /// What waits for the MOK screen. The code itself is kept nowhere.
    #[serde(default)]
    pub mok_screen: Option<MokScreen>,
}

impl ExpectedRestart {
    /// `None` if nothing waits for a restart, or if nothing can tell.
    pub fn read(machine: &dyn Machine) -> Option<Self> {
        let text = machine.read_file(EXPECTED_RESTART).ok()?;
        let expected: Self = serde_json::from_str(&text).ok()?;
        expected.has_something().then_some(expected)
    }

    /// Whether something waits for the next start, wanted or not.
    pub fn has_something(&self) -> bool {
        self.is_wanted() || self.mok_screen.is_some()
    }

    /// Whether something that was applied needs this restart.
    pub fn is_wanted(&self) -> bool {
        !self.modifications.is_empty()
    }
}

/// What the MOK screen will ask to confirm, in the order to follow there.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum MokRequest {
    Enroll,
    Delete,
    /// That of a newer helper.
    #[serde(untagged)]
    Other(String),
}

/// What waits for the MOK screen once the application has ended.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct MokScreen {
    /// Empty if nothing was recorded: that screen will not come.
    pub requests: Vec<MokRequest>,
    /// Whether they all have the code of this application. If not, everything
    /// that needed it failed, perhaps before cancelling an older request, which
    /// keeps its own code.
    pub code_is_certain: bool,
}
