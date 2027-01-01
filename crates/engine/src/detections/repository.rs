//! The repository of Pixodrome, among those of DNF. Its name is enough: no repository is asked, so
//! the plan needs no network.

use super::{Answer, Detection, Detections, names_in};
use crate::Machine;

const DIRECTORY: &str = "/etc/yum.repos.d";
/// A COPR has the name of its project in its identifier.
const NAME: &str = "pixodrome";

pub(super) fn detect(machine: &dyn Machine, detections: &mut Detections) {
    let Some(names) = names_in(machine, DIRECTORY) else {
        return;
    };
    let mut answer = Answer::No;
    for name in names.iter().filter(|name| name.ends_with(".repo")) {
        match machine.read_file(&format!("{DIRECTORY}/{name}")) {
            Ok(file) if has_it(&file) => {
                answer = Answer::Yes;
                break;
            }
            Ok(_) => {}
            Err(_) => answer = Answer::Undetermined,
        }
    }
    detections.record(Detection::PixodromeRepository, answer);
}

/// Whether a section of this file is this repository, and nothing disables it.
fn has_it(file: &str) -> bool {
    let (mut is_it, mut is_used) = (false, false);
    for line in file.lines().map(str::trim) {
        if line.starts_with('[') {
            if is_it && is_used {
                return true;
            }
            (is_it, is_used) = (line.contains(NAME), true);
        } else if let Some((key, value)) = line.split_once('=')
            && key.trim() == "enabled"
        {
            let value = value.trim().to_ascii_lowercase();
            is_used = !["0", "false", "no", "off"].contains(&value.as_str());
        }
    }
    is_it && is_used
}
