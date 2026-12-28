//! What the preliminary update leaves out because the NVIDIA driver of Terra does not build:
//! a new kernel, or the new driver. Nothing is locked: the next update tries again.
//! `system/pixodrome-module-build` decides, and writes the list for everyone.

use pixodrome_engine::Machine;
use serde::{Deserialize, Serialize};

/// Its lines are described in the script. It stays after a restart, until the next update.
pub const HELD_BACK: &str = "/var/lib/pixodrome/held-back";

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct HeldBack {
    /// Never empty.
    pub causes: Vec<HeldCause>,
    /// All that does not come because of that: a name, a space, then a version.
    pub packages: Vec<String>,
}

/// Why something waits. The computer keeps what it has instead.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct HeldCause {
    pub held: Held,
    /// Of what waits. For a kernel, as `uname -r` gives it.
    pub version: String,
    pub reason: HeldReason,
    /// The kernel that the driver was built for.
    pub kernel: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Held {
    /// A new kernel: it would have no module.
    Kernel,
    /// A new driver: a kernel that stays would lose its module.
    Driver,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum HeldReason {
    /// The build failed: see [`HeldCause::log`].
    NotBuilt,
    /// The headers of this kernel are neither installed nor available any more.
    NoHeaders,
}

impl HeldCause {
    /// The messages of the build, which only an administrator can read.
    pub fn log(&self) -> Option<String> {
        let is_built = self.reason == HeldReason::NotBuilt;
        is_built.then(|| format!("/var/log/pixodrome/nvidia-{}.log", self.kernel))
    }
}

/// What the last update held back. Needs no root. `None` if there is nothing, or if the list
/// cannot be understood.
pub fn held_back(machine: &dyn Machine) -> Option<HeldBack> {
    let text = machine.read_file(HELD_BACK).ok()?;
    let (mut causes, mut packages) = (Vec::new(), Vec::new());
    for line in text.lines() {
        let words: Vec<_> = line.split(' ').collect();
        let (held, version, reason, kernel) = match words[..] {
            ["for", _] => continue,
            ["package", name, version] => {
                packages.push(format!("{name} {version}"));
                continue;
            }
            ["kernel", version, reason, kernel] => (Held::Kernel, version, reason, kernel),
            ["driver", version, reason, kernel] => (Held::Driver, version, reason, kernel),
            _ => return None,
        };
        causes.push(HeldCause {
            held,
            version: version.to_owned(),
            reason: match reason {
                "not-built" => HeldReason::NotBuilt,
                "no-headers" => HeldReason::NoHeaders,
                _ => return None,
            },
            kernel: kernel.to_owned(),
        });
    }
    (!causes.is_empty()).then_some(HeldBack { causes, packages })
}
