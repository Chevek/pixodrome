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

/// Whether shim accepts the local key. A key that is only in the "db" base of the firmware is
/// not enrolled: the CachyOS kernel refuses the modules that it signed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum LocalKey {
    /// Shim does not have it. An unknown MOK key, if there is one, is another key.
    Absent,
    Enrolled,
    /// An unknown MOK key is enrolled, perhaps this one: there is no copy to compare. The next
    /// action of the root helper leaves one.
    Unverified,
    /// Shim has the key that `akmods` signed with before, and nothing shows that it has the one of
    /// today, if there is one:
    /// [`FORMER_LOCAL_KEY`] tells which one.
    Replaced,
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
    if has(&copy) == Answer::Yes {
        return LocalKey::Enrolled;
    }
    if has(&former) == Answer::Yes {
        return LocalKey::Replaced;
    }
    let is_known = |copy: &std::io::Result<Vec<u8>>| match copy {
        Ok(_) => true,
        Err(error) => error.kind() == ErrorKind::NotFound,
    };
    match mok::unknown_mok(&variables) {
        Answer::No => LocalKey::Absent,
        Answer::Undetermined => LocalKey::Undetermined,
        Answer::Yes if copy.is_err() || !is_known(&former) => LocalKey::Unverified,
        // A part that cannot be read could have it.
        Answer::Yes if has(&copy) == Answer::Undetermined => LocalKey::Undetermined,
        Answer::Yes => LocalKey::Absent,
    }
}

/// What depends on the local key: its removal, and the kernels that it signs.
pub(super) fn detect_uses(machine: &dyn Machine, detections: &mut Detections) {
    let key = detect(machine);
    let is_removable = match key {
        LocalKey::Enrolled | LocalKey::Replaced | LocalKey::Unverified => Answer::Yes,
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
        (Answer::No, _) | (_, LocalKey::Absent | LocalKey::Replaced) => Answer::No,
        (_, LocalKey::Enrolled) => match is_to_delete(machine) {
            Answer::No => is_there,
            Answer::Yes => Answer::No,
            Answer::Undetermined => Answer::Undetermined,
        },
        (_, LocalKey::Unverified | LocalKey::Undetermined) => Answer::Undetermined,
    }
}

/// Whether the next start may remove it: it is then of no use to sign with it.
fn is_to_delete(machine: &dyn Machine) -> Answer {
    match (Variables::list(machine), machine.read_bytes(LOCAL_KEY)) {
        (Some(variables), Ok(key)) => mok::is_to_delete(&variables, &key),
        _ => Answer::Undetermined,
    }
}
