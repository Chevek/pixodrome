//! UEFI and Secure Boot.

use std::io::ErrorKind;

use super::{Answer, Detection, Detections, mok, names_in};
use crate::Machine;

/// Exists only when the firmware started the system in UEFI mode.
const EFI: &str = "/sys/firmware/efi";
const VARIABLES: &str = "/sys/firmware/efi/efivars";

const SECURE_BOOT: &str = "SecureBoot-8be4df61-93ca-11d2-aa0d-00e098032b8c";
const SETUP_MODE: &str = "SetupMode-8be4df61-93ca-11d2-aa0d-00e098032b8c";
/// The keys whose signatures the firmware accepts.
const DB: &str = "db-d719b2cb-3d3a-4596-a3bc-dad00e67656f";
/// Where sbctl keeps the personal key. Everyone can list this directory, but only root
/// can read the files.
const KEYS: &str = "/var/lib/sbctl/keys/db";
/// The copy of its certificate that everyone can read, in PEM.
const PUBLIC_COPY: &str = "/var/lib/pixodrome/personal-key.pem";
/// The name that sbctl gives to the certificate of every personal key.
const PERSONAL_KEY: &[u8] = b"Database Key";
/// Set by shim when the user turned off its validation.
const SHIM_INSECURE: &str = "MokSBStateRT-605dab50-e046-4300-abb6-3dd810dd8b23";

/// The attribute of a variable that outlives a reboot.
const NON_VOLATILE: u8 = 1;

pub(super) fn detect(machine: &dyn Machine, detections: &mut Detections) {
    let Some(uefi) = is_uefi(machine) else {
        return;
    };
    detections.record(Detection::Uefi, Answer::from(uefi));
    if !uefi {
        detections.record(Detection::SecureBootAvailable, Answer::No);
        detections.record(Detection::SecureBoot, Answer::No);
        detections.record(Detection::SetupMode, Answer::No);
        detections.record(Detection::PersonalKey, Answer::No);
        detections.record(Detection::UnknownMok, Answer::No);
        return;
    }
    let Some(variables) = Variables::list(machine) else {
        return;
    };
    detections.record(
        Detection::SecureBootAvailable,
        Answer::from(knows_secure_boot(&variables)),
    );
    let setup_mode = setup_mode(&variables);
    detections.record(Detection::SecureBoot, secure_boot(&variables, setup_mode));
    detections.record(Detection::SetupMode, setup_mode);
    let personal_key = match setup_mode {
        Answer::No => personal_key(&variables),
        // The factory keys come back, and erase it.
        Answer::Yes => Answer::No,
        Answer::Undetermined => match personal_key(&variables) {
            Answer::No => Answer::No,
            _ => Answer::Undetermined,
        },
    };
    detections.record(Detection::PersonalKey, personal_key);
    detections.record(Detection::UnknownMok, mok::unknown_mok(&variables));
}

/// `None` if nothing tells.
pub(super) fn is_uefi(machine: &dyn Machine) -> Option<bool> {
    names_in(machine, EFI).map(|efi| !efi.is_empty())
}

/// A firmware that knows Secure Boot has both variables, on or off.
fn knows_secure_boot(variables: &Variables) -> bool {
    let is_about_secure_boot = |name: &String| [SECURE_BOOT, SETUP_MODE].contains(&name.as_str());
    variables.names.iter().any(is_about_secure_boot)
}

/// The variables of the firmware that the kernel exposes.
pub(super) struct Variables<'a> {
    pub(super) machine: &'a dyn Machine,
    pub(super) names: Vec<String>,
}

pub(super) enum Variable {
    Absent,
    Unreadable,
    Present { attributes: u8, value: Vec<u8> },
}

impl<'a> Variables<'a> {
    /// `None` if they cannot be listed.
    pub(super) fn list(machine: &'a dyn Machine) -> Option<Self> {
        // Empty when their file system is not mounted.
        let names = names_in(machine, VARIABLES).filter(|names| !names.is_empty())?;
        Some(Self { machine, names })
    }

    pub(super) fn read(&self, name: &str) -> Variable {
        if !self.names.iter().any(|known| known == name) {
            return Variable::Absent;
        }
        let content = self.machine.read_bytes(&format!("{VARIABLES}/{name}"));
        // The kernel puts the four bytes of the attributes before the value.
        match content.as_deref() {
            Ok([attributes, _, _, _, value @ ..]) if !value.is_empty() => Variable::Present {
                attributes: *attributes,
                value: value.into(),
            },
            _ => Variable::Unreadable,
        }
    }
}

/// Whether the firmware checks what starts now: the Setup Mode, or what cannot be read there next to
/// a Secure Boot that is off, is not that.
pub(crate) fn checks_what_starts(machine: &dyn Machine) -> Answer {
    if is_uefi(machine) == Some(false) {
        return Answer::No;
    }
    let Some(variables) = Variables::list(machine) else {
        return Answer::Undetermined;
    };
    if let Variable::Present { value, .. } = variables.read(SECURE_BOOT)
        && value[0] == 0
    {
        return Answer::No;
    }
    match setup_mode(&variables) {
        Answer::Yes => Answer::No,
        setup_mode => secure_boot(&variables, setup_mode),
    }
}

/// Follows `efi_get_secureboot` of the kernel, except that what cannot be read is undetermined,
/// and that the Setup Mode counts as on. `system/pixodrome-signatures` does the same.
fn secure_boot(variables: &Variables, setup_mode: Answer) -> Answer {
    let is_on = match variables.read(SECURE_BOOT) {
        Variable::Absent => return Answer::No,
        Variable::Unreadable => return Answer::Undetermined,
        Variable::Present { value, .. } => value[0] != 0,
    };
    match setup_mode {
        Answer::Undetermined => return Answer::Undetermined,
        Answer::No if !is_on => return Answer::No,
        Answer::No | Answer::Yes => {}
    }
    match variables.read(SHIM_INSECURE) {
        Variable::Absent => Answer::Yes,
        Variable::Unreadable => Answer::Undetermined,
        Variable::Present { attributes, value } => {
            Answer::from(attributes & NON_VOLATILE != 0 || value[0] != 1)
        }
    }
}

/// A firmware that knows Secure Boot always has this variable.
fn setup_mode(variables: &Variables) -> Answer {
    match variables.read(SETUP_MODE) {
        Variable::Present { value, .. } => Answer::from(value[0] == 1),
        Variable::Unreadable => Answer::Undetermined,
        Variable::Absent => match variables.read(SECURE_BOOT) {
            Variable::Absent => Answer::No,
            _ => Answer::Undetermined,
        },
    }
}

/// Follows `system/pixodrome-personal-key`, the check of the catalogue. The key of
/// another installation of Linux has the same name, but nothing here can sign with it.
fn personal_key(variables: &Variables) -> Answer {
    let enrolled = match variables.read(DB) {
        Variable::Absent => return Answer::No,
        Variable::Unreadable => return Answer::Undetermined,
        Variable::Present { value, .. } => value,
    };
    let has = |part: &[u8]| enrolled.windows(part.len()).any(|window| window == part);
    match names_in(variables.machine, KEYS) {
        None => return Answer::Undetermined,
        Some(names) if !names.iter().any(|name| name == "db.key") => return Answer::No,
        Some(_) => {}
    }
    match variables.machine.read_file(PUBLIC_COPY) {
        Ok(pem) => {
            let certificate = decode_pem(&pem);
            Answer::from(!certificate.is_empty() && has(&certificate))
        }
        // The first version of Pixodrome left none: the next signature does.
        Err(error) if error.kind() == ErrorKind::NotFound => Answer::from(has(PERSONAL_KEY)),
        Err(_) => Answer::Undetermined,
    }
}

/// The bytes of a file with a single PEM block, whose base64 is taken as valid: they
/// are only compared.
fn decode_pem(pem: &str) -> Vec<u8> {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let lines = pem.lines().filter(|line| !line.starts_with("-----"));
    let digits = lines.flat_map(str::bytes);
    let digits = digits.filter_map(|byte| LETTERS.iter().position(|letter| *letter == byte));
    let digits: Vec<_> = digits.map(|digit| digit as u32).collect();
    let bytes = digits.chunks(4).flat_map(|group| {
        let bits = group.iter().fold(0, |bits, digit| bits << 6 | digit);
        let bits = bits << (6 * (4 - group.len()));
        let [_, bytes @ ..] = bits.to_be_bytes();
        bytes.into_iter().take(group.len() - 1)
    });
    bytes.collect()
}
