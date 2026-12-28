//! What the preliminary update needs on the simulated machine, and what surrounds it:
//! the space, the connection and the battery.

use pixodrome_application::update::conditions::{METERED, NEEDS, ON_BATTERY};

use super::FakeComputer;
use super::fake_machine::FakeMachine;

pub const MIB: u64 = 1024 * 1024;

/// 100 MiB to download on a large disk, a connection without limit, and no battery.
pub(super) fn usual(machine: FakeMachine) -> FakeMachine {
    machine
        .printing_command(NEEDS, &needs(100, &[(100, 90_000, "/dev/sda3", "/")]))
        .printing_command(METERED, "u 4\n")
        .printing_command(ON_BATTERY, "b false\n")
}

fn needs(download: u64, places: &[(u64, u64, &str, &str)]) -> String {
    let mut lines = format!("download {}\n", download * MIB);
    for (needed, free, source, mount) in places {
        let (needed, free) = (needed * MIB, free * MIB);
        lines += &format!("place {needed} {free} {source} {mount}\n");
    }
    lines
}

#[allow(dead_code)]
impl FakeComputer {
    /// What the updates take, in MiB. A place is what it needs, what it has, its device
    /// and where it is mounted: where DNF downloads, where it installs, then `/boot`.
    pub fn needing(self, download: u64, places: &[(u64, u64, &str, &str)]) -> Self {
        self.machine.change_output(NEEDS, &needs(download, places));
        self
    }

    /// DNF cannot say what the updates take.
    pub fn without_known_needs(self) -> Self {
        self.machine.change_command(NEEDS, 1, "");
        self
    }

    /// What NetworkManager says of the connection: 1 and 3 are yes and probably, 2 and 4
    /// are no and probably not, 0 is unknown. `None`: it does not answer.
    pub fn metered(self, answer: Option<u32>) -> Self {
        match answer {
            Some(answer) => self
                .machine
                .change_output(METERED, &format!("u {answer}\n")),
            None => self.machine.change_command(METERED, 1, ""),
        }
        self
    }

    /// Whether UPower says that the computer runs on its battery.
    pub fn on_battery(self, answer: Option<bool>) -> Self {
        match answer {
            Some(answer) => self
                .machine
                .change_output(ON_BATTERY, &format!("b {answer}\n")),
            None => self.machine.change_command(ON_BATTERY, 1, ""),
        }
        self
    }
}
