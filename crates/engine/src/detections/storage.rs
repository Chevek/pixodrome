//! The file system of the root directory.

use super::{Answer, Detection, Detections};
use crate::Machine;

const MOUNTS: &str = "/proc/self/mounts";

pub(super) fn detect(machine: &dyn Machine, detections: &mut Detections) {
    let Ok(mounts) = machine.read_file(MOUNTS) else {
        return;
    };
    // Each line is: device, mount point, type, options.
    let root = mounts.lines().rev().find_map(|line| {
        let mut fields = line.split(' ').skip(1);
        (fields.next() == Some("/")).then(|| fields.next())?
    });
    if let Some(file_system) = root {
        detections.record(Detection::Btrfs, Answer::from(file_system == "btrfs"));
    }
}
