//! Whether the startup menu starts the default kernel, the one that `grubby` chooses.

use std::io::ErrorKind;

use super::{Answer, Detection, Detections};
use crate::Machine;

/// What the user can read. The menu itself, which `grub2-mkconfig` makes from it, is for
/// root only.
const SETTINGS: &str = "/etc/default/grub";

pub(super) fn detect(machine: &dyn Machine, detections: &mut Detections) {
    let answer = match machine.read_file(SETTINGS) {
        Ok(settings) => Answer::from(default_entry(&settings) == Some("saved")),
        // GRUB then always starts its first entry.
        Err(error) if error.kind() == ErrorKind::NotFound => Answer::No,
        Err(_) => Answer::Undetermined,
    };
    detections.record(Detection::DefaultKernelFollowed, answer);
}

/// This file is a shell script: the last value counts, with or without quotes.
fn default_entry(settings: &str) -> Option<&str> {
    let mut lines = settings.lines().rev();
    let value = lines.find_map(|line| line.trim_start().strip_prefix("GRUB_DEFAULT="))?;
    match value.chars().next() {
        Some(quote @ ('"' | '\'')) => value[1..].split(quote).next(),
        _ => value.split_whitespace().next(),
    }
}
