//! Who signed the kernel in progress and the loaded modules.
//!
//! The names are compared, not the signatures checked again: with Secure Boot on, the
//! startup already did it. A key that borrows one of these names is not found out.

use std::collections::BTreeMap;
use std::time::Duration;

use super::EacState;
use crate::{Answer, Machine};

const RELEASE: &str = "/proc/sys/kernel/osrelease";
const LOADED: &str = "/proc/modules";

/// The names in the certificates of the recognised keys that sign a kernel: the authority
/// of Fedora, which certifies its keys, and the key of Universal Blue.
const KERNEL_SIGNERS: [&[u8]; 2] = [b"Fedora Secure Boot CA 20200709", b"ublue kernel"];
/// The names of those that sign a module. The one of Fedora changes with each kernel,
/// which contains it. A kernel that someone else builds from the sources of Fedora can use
/// the same name: its own signature gives it away.
const MODULE_SIGNERS: [&str; 2] = ["Fedora kernel signing key", "ublue kernel"];

/// Some modules may be missing: whether it succeeds does not matter.
const SIGNERS: &str = "cut -d' ' -f1 /proc/modules | xargs -r modinfo 2>/dev/null | \
    grep -E '^(filename|name|sig_id|signer):'";
/// It takes less than a second.
const LIMIT: Duration = Duration::from_secs(15);

/// A loaded module that no recognised key is known to have signed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FaultyModule {
    pub name: String,
    pub signature: ModuleSignature,
}

/// Never with the name of the key: a local one often has the name of the computer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModuleSignature {
    None,
    UnknownKey,
    Unreadable,
}

/// Reads the file that the startup menu starts, which can have several signatures.
pub(super) fn kernel(machine: &dyn Machine) -> Answer {
    let Ok(release) = machine.read_file(RELEASE) else {
        return Answer::Undetermined;
    };
    let file = machine.read_bytes(&format!("/boot/vmlinuz-{}", release.trim()));
    let Some(signatures) = file.as_deref().ok().and_then(signatures) else {
        return Answer::Undetermined;
    };
    let has = |name: &&[u8]| signatures.windows(name.len()).any(|part| part == *name);
    Answer::from(KERNEL_SIGNERS.iter().any(has))
}

/// The signatures at the end of a UEFI program (PE32+), empty if it has none.
fn signatures(program: &[u8]) -> Option<&[u8]> {
    let number = |at: usize| {
        let bytes = program.get(at..at.checked_add(4)?)?;
        usize::try_from(u32::from_le_bytes(bytes.try_into().ok()?)).ok()
    };
    let header = number(0x3c)?;
    let has = |at: usize, expected: &[u8]| program.get(at..)?.starts_with(expected).then_some(());
    has(0, b"MZ")?;
    has(header, b"PE\0\0")?;
    has(header + 24, &[0x0b, 0x02])?;
    let (start, size) = (number(header + 168)?, number(header + 172)?);
    if size == 0 {
        return Some(&[]);
    }
    program.get(start..start.checked_add(size)?)
}

/// The faulty modules, none if nothing could be read of any.
pub(super) fn modules(machine: &dyn Machine) -> (EacState, Vec<FaultyModule>) {
    let unreadable = (EacState::Undetermined, Vec::new());
    let Ok(loaded) = machine.read_file(LOADED) else {
        return unreadable;
    };
    let output = machine.run(SIGNERS, LIMIT).map(|output| output.stdout);
    let output = output.unwrap_or_default();
    let known = signatures_of_modules(&output);
    if known.is_empty() && !loaded.is_empty() {
        return unreadable;
    }
    let names = loaded.lines().filter_map(|l| l.split_whitespace().next());
    let faulty = names.filter_map(|name| {
        let signature = match known.get(name) {
            Some(signature) => (*signature)?,
            None => ModuleSignature::Unreadable,
        };
        Some(FaultyModule {
            name: name.into(),
            signature,
        })
    });
    let faulty: Vec<_> = faulty.collect();
    let is_unreadable = |m: &FaultyModule| m.signature == ModuleSignature::Unreadable;
    let state = if faulty.is_empty() {
        EacState::Met
    } else if faulty.iter().all(is_unreadable) {
        EacState::Undetermined
    } else {
        EacState::Missing
    };
    (state, faulty)
}

/// What is wrong with the signature of each module, nothing if its key is recognised.
fn signatures_of_modules(output: &str) -> BTreeMap<&str, Option<ModuleSignature>> {
    let modules = output.split("filename:").filter_map(|module| {
        let field = |wanted| {
            let mut fields = module.lines().filter_map(|line| line.split_once(':'));
            fields.find_map(|(name, value)| (name == wanted).then_some(value.trim()))
        };
        let signature = match field("signer") {
            Some(signer) if MODULE_SIGNERS.contains(&signer) => None,
            Some(signer) if !signer.is_empty() => Some(ModuleSignature::UnknownKey),
            // It has a signature, whose key modinfo could not read.
            _ if field("sig_id").is_some() => Some(ModuleSignature::Unreadable),
            _ => Some(ModuleSignature::None),
        };
        Some((field("name")?, signature))
    });
    modules.collect()
}
