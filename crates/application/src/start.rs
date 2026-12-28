//! When something was noted: the time, and which start of the computer it was.

use std::io;
use std::time::{SystemTime, UNIX_EPOCH};

use pixodrome_engine::Machine;

const BOOT_ID: &str = "/proc/sys/kernel/random/boot_id";

/// In seconds, since 1970.
pub(crate) fn now() -> u64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.unwrap_or_default().as_secs()
}

/// It changes at every start of the computer.
pub(crate) fn boot_id(machine: &dyn Machine) -> io::Result<String> {
    Ok(machine.read_file(BOOT_ID)?.trim().to_owned())
}
