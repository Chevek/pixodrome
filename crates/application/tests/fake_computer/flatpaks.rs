//! The Flatpaks of the simulated machine.

use pixodrome_application::update::flatpaks::{
    HAS_SYSTEM, HAS_USER, Installation, UPDATE_SYSTEM, UPDATE_USER,
};

use super::{Execution, FakeComputer};

#[allow(dead_code)]
impl FakeComputer {
    /// This installation has Flatpaks, and Flatpak does this to update them.
    pub fn with_flatpaks(self, installation: Installation, update: Execution) -> Self {
        let has_some = match installation {
            Installation::System => HAS_SYSTEM,
            Installation::User => HAS_USER,
            Installation::Other(_) => panic!("not an installation"),
        };
        self.machine.change_command(has_some, 0, "");
        match installation {
            Installation::User => self.when_run_in_session(UPDATE_USER, update),
            _ => self.when_run(UPDATE_SYSTEM, update),
        }
    }
}
