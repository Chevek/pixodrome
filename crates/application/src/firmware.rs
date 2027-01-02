//! The firmware updates that the desktop already knows. They are only announced.

use std::time::Duration;

use pixodrome_engine::Machine;
use serde::Deserialize;

/// Reads what the desktop already downloaded: these options avoid a download and a
/// question. It installs nothing.
pub const FIRMWARE_UPDATES: &str =
    "fwupdmgr get-updates --json --no-metadata-check --no-unreported-check --no-remote-check";

/// Its service may have to start, and to look at every device.
const LIMIT: Duration = Duration::from_secs(30);

/// A device whose firmware has an update. Pixodrome never installs it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FirmwareUpdate {
    pub device: String,
    /// Both may be unknown.
    pub installed: Option<String>,
    pub available: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Answer {
    devices: Vec<Device>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Device {
    name: String,
    version: Option<String>,
    /// The newest first.
    #[serde(default)]
    releases: Vec<Release>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Release {
    version: Option<String>,
}

/// The firmware updates that are known to wait. An empty list says nothing: the tool may
/// be absent, or its lists old. Never state that there is none.
pub(crate) fn firmware_updates(machine: &dyn Machine) -> Vec<FirmwareUpdate> {
    let output = machine.run(FIRMWARE_UPDATES, LIMIT);
    let answer = output.ok().filter(|output| output.code == Some(0));
    let answer = answer.and_then(|output| serde_json::from_str::<Answer>(&output.stdout).ok());
    let devices = answer.map(|answer| answer.devices).unwrap_or_default();
    let updates = devices.into_iter().map(|device| FirmwareUpdate {
        device: device.name,
        installed: device.version,
        available: device.releases.into_iter().next().and_then(|r| r.version),
    });
    updates.collect()
}
