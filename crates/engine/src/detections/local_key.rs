//! The local key: the one that `akmods` made on this computer, which signs what is built here,
//! once it is enrolled as a MOK key. Only root can read it: the root helper leaves a copy of
//! its certificate for everyone (`system/pixodrome-local-key`), and never its private key.

use std::io::ErrorKind;

use serde::Serialize;

use super::firmware::{Variables, is_uefi};
use super::{Answer, Detection, Detections, mok, names_in};
use crate::Machine;

/// What `akmods` signs with, enrolled or not. In DER. As it was at the last action of root, which
/// removes it when it is no longer that key, even if it cannot write the new one. Two limits,
/// only for the plan, as root never trusts it: `akmods` may have made another key since that
/// action, and nothing can be removed from a disk that is read-only.
pub const LOCAL_KEY: &str = "/var/lib/pixodrome/local-key.der";
/// What it signed with before, if that one was still enrolled the last time that root looked.
pub const FORMER_LOCAL_KEY: &str = "/var/lib/pixodrome/former-local-key.der";
/// Empty, and only there if `akmods` had no key of its own the last time that root looked: an unknown
/// MOK key is then another one.
pub const NO_LOCAL_KEY: &str = "/var/lib/pixodrome/no-local-key";

/// Whether shim accepts the local key. A key that is only in the "db" base of the firmware is
/// not enrolled: the CachyOS kernel refuses the modules that it signed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum LocalKey {
    /// Shim does not have it. An unknown MOK key, if there is one, is another key.
    Absent,
    Enrolled,
    /// An unknown MOK key is enrolled, perhaps this one: there is no copy to compare. The next
    /// action of the root helper leaves one, or says that there is no local key.
    Unverified,
    /// Shim has the key that `akmods` signed with before, and nothing shows that it has the one of
    /// today, if there is one:
    /// [`FORMER_LOCAL_KEY`] tells which one.
    Replaced,
    /// Shim still has the one of today, or the one of before, but the next start removes it if the
    /// user confirms it on the MOK screen: nothing new is to be signed with it. Without root, any
    /// request to remove a key counts, as nothing tells which one.
    Leaving,
    /// The list of shim could not be read.
    Undetermined,
}

pub(crate) fn detect(machine: &dyn Machine) -> LocalKey {
    match is_uefi(machine) {
        Some(false) => return LocalKey::Absent,
        None => return LocalKey::Undetermined,
        Some(true) => {}
    }
    let Some(variables) = Variables::list(machine) else {
        return LocalKey::Undetermined;
    };
    let copy = machine.read_bytes(LOCAL_KEY);
    let former = machine.read_bytes(FORMER_LOCAL_KEY);
    let has = |copy: &std::io::Result<Vec<u8>>| {
        let copy = copy.as_ref();
        copy.map_or(Answer::No, |key| mok::has_certificate(&variables, key))
    };
    for (copy, found) in [(&copy, LocalKey::Enrolled), (&former, LocalKey::Replaced)] {
        if let Ok(key) = copy
            && mok::has_certificate(&variables, key) == Answer::Yes
        {
            return match mok::is_to_delete(&variables, key) {
                Answer::No => found,
                Answer::Yes | Answer::Undetermined => LocalKey::Leaving,
            };
        }
    }
    let is_known = |copy: &std::io::Result<Vec<u8>>| match copy {
        Ok(_) => true,
        Err(error) => error.kind() == ErrorKind::NotFound,
    };
    match mok::unknown_mok(&variables) {
        Answer::No => LocalKey::Absent,
        Answer::Undetermined => LocalKey::Undetermined,
        Answer::Yes if copy.is_err() && !(is_known(&copy) && has_none(machine)) => {
            LocalKey::Unverified
        }
        Answer::Yes if !is_known(&former) => LocalKey::Unverified,
        // A part that cannot be read could have it.
        Answer::Yes if has(&copy) == Answer::Undetermined => LocalKey::Undetermined,
        Answer::Yes => LocalKey::Absent,
    }
}

fn has_none(machine: &dyn Machine) -> bool {
    machine.read_bytes(NO_LOCAL_KEY).is_ok()
}

/// What everyone can tell of the unknown MOK keys, without the rest of the analysis: it changes when
/// the root helper leaves what only root can read.
pub fn known_local_key(machine: &dyn Machine) -> (LocalKey, Answer) {
    (detect(machine), detect_other(machine))
}

/// Whether an unknown MOK key is enrolled that is neither the local key nor the one of before.
/// Pixodrome never removes it. Undetermined as long as nothing tells which one is the local key.
pub(crate) fn detect_other(machine: &dyn Machine) -> Answer {
    match is_uefi(machine) {
        Some(false) => return Answer::No,
        None => return Answer::Undetermined,
        Some(true) => {}
    }
    let Some(variables) = Variables::list(machine) else {
        return Answer::Undetermined;
    };
    let mut known = Vec::new();
    let mut is_hidden = false;
    for copy in [LOCAL_KEY, FORMER_LOCAL_KEY] {
        match machine.read_bytes(copy) {
            Ok(key) => known.push(key),
            Err(error) => is_hidden |= error.kind() != ErrorKind::NotFound,
        }
    }
    match mok::unknown_mok_besides(&variables, &known) {
        Answer::Yes if is_hidden || known.is_empty() && !has_none(machine) => Answer::Undetermined,
        answer => answer,
    }
}

/// What depends on the local key: its removal, and the kernels that it signs.
pub(super) fn detect_uses(machine: &dyn Machine, detections: &mut Detections) {
    let key = detect(machine);
    let is_removable = match key {
        LocalKey::Enrolled | LocalKey::Replaced | LocalKey::Unverified | LocalKey::Leaving => {
            Answer::Yes
        }
        LocalKey::Absent => Answer::No,
        LocalKey::Undetermined => Answer::Undetermined,
    };
    detections.record(Detection::RemovableMok, is_removable);
    detections.record(Detection::CachyosWithLocalKey, detect_kernels(machine, key));
}

/// Whether the local key is to sign a kernel of CachyOS that is installed. The one for Easy
/// Anti-Cheat keeps its only signature (`system/96-pixodrome-sign.install`).
fn detect_kernels(machine: &dyn Machine, key: LocalKey) -> Answer {
    let is_to_sign = |name: &String| {
        name.starts_with("vmlinuz-") && name.contains("cachy") && !name.contains("cachyos-eac")
    };
    let is_there = match names_in(machine, "/boot") {
        Some(names) => names.iter().any(is_to_sign).into(),
        None => Answer::Undetermined,
    };
    match (is_there, key) {
        // It is of no use to sign with a key that the next start may remove.
        (Answer::No, _) | (_, LocalKey::Absent | LocalKey::Replaced | LocalKey::Leaving) => {
            Answer::No
        }
        (_, LocalKey::Enrolled) => is_there,
        (_, LocalKey::Unverified | LocalKey::Undetermined) => Answer::Undetermined,
    }
}
