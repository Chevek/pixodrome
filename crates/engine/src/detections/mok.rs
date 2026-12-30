//! The Machine Owner Keys, which shim accepts in addition to those of the
//! firmware. Shim copies them, with the key of Fedora that it contains, to
//! variables that can be read without root.

use sha2::{Digest, Sha256};

use super::firmware::{Variable, Variables};
use super::{Answer, names_in};

/// `MokListRT`, then `MokListRT1` and so on when the list is long.
const LIST: &str = "MokListRT";
const SHIM_VENDOR: &str = "-605dab50-e046-4300-abb6-3dd810dd8b23";
/// What the user will be asked to remove at the next start.
const DELETIONS: &str = "MokDel-605dab50-e046-4300-abb6-3dd810dd8b23";
/// The copies that the kernel keeps for root.
const COPIES: &str = "/sys/firmware/efi/mok-variables";

/// The SHA-256 fingerprints of the recognised certificates. Their sources are
/// in `documentations/secure-boot.md`.
const RECOGNISED: [&str; 2] = [
    // Fedora Secure Boot CA 20200709
    "a3b384810d48f1666d5df01c0684c5f5325b57ef5dee5223d9bf66aeefef332e",
    // Universal Blue, kernel signing (KSIGN_20240711)
    "4e5c68474cb133fd8984d9599762cece9100c3e6cd8a9709aeaabd85dd9e70d1",
];

/// `EFI_CERT_X509_GUID`
const X509: [u8; 16] = [
    0xa1, 0x59, 0xc0, 0xa5, 0xe4, 0x94, 0xa7, 0x4a, 0x87, 0xb5, 0xab, 0x15, 0x5c, 0x2b, 0xf0, 0x72,
];
/// The fingerprint that shim writes when nothing is enrolled.
const NOTHING: [u8; 32] = [0; 32];

/// Whether a key that no list knows is enrolled.
pub(super) fn unknown_mok(variables: &Variables) -> Answer {
    has_key(variables, |kind, signature| !is_recognised(kind, signature))
}

/// The same, besides these certificates, in DER.
pub(super) fn unknown_mok_besides(variables: &Variables, certificates: &[Vec<u8>]) -> Answer {
    has_key(variables, |kind, signature| {
        let is_one_of_them = certificates.iter().any(|known| signature == &known[..]);
        !is_recognised(kind, signature) && !(*kind == X509 && is_one_of_them)
    })
}

/// Whether this certificate, in DER, is enrolled.
pub(super) fn has_certificate(variables: &Variables, certificate: &[u8]) -> Answer {
    has_key(variables, |kind, signature| {
        *kind == X509 && signature == certificate
    })
}

/// Whether the next start may remove this certificate.
pub(super) fn is_to_delete(variables: &Variables, certificate: &[u8]) -> Answer {
    match variables.read(DELETIONS) {
        Variable::Absent => Answer::No,
        Variable::Unreadable => Answer::Undetermined,
        Variable::Present { value, .. } => contains(&value, |kind, signature| {
            *kind == X509 && signature == certificate
        })
        .map_or(Answer::Undetermined, Answer::from),
    }
}

/// Whether one of the enrolled keys is what this looks for.
fn has_key(variables: &Variables, is_wanted: impl Fn(&[u8; 16], &[u8]) -> bool) -> Answer {
    let parts: Vec<_> = variables
        .names
        .iter()
        .filter(|name| is_part_of_list(name))
        .collect();
    if parts.is_empty() {
        // Without shim there is no copy either.
        return match names_in(variables.machine, COPIES) {
            Some(copies) if !copies.iter().any(|name| name == LIST) => Answer::No,
            _ => Answer::Undetermined,
        };
    }
    let mut answer = Answer::No;
    for part in parts {
        let found = match variables.read(part) {
            Variable::Present { value, .. } => contains(&value, &is_wanted),
            Variable::Absent | Variable::Unreadable => None,
        };
        match found {
            Some(false) => {}
            Some(true) => return Answer::Yes,
            None => answer = Answer::Undetermined,
        }
    }
    answer
}

fn is_part_of_list(name: &str) -> bool {
    name.strip_prefix(LIST)
        .and_then(|rest| rest.strip_suffix(SHIM_VENDOR))
        .is_some_and(|number| number.bytes().all(|byte| byte.is_ascii_digit()))
}

/// Reads a sequence of `EFI_SIGNATURE_LIST`: a type, three sizes, a header,
/// then signatures of the same size, each after the identifier of its owner.
/// `None` if it is malformed before what this looks for.
fn contains(mut lists: &[u8], is_wanted: impl Fn(&[u8; 16], &[u8]) -> bool) -> Option<bool> {
    const OWNER: usize = 16;
    while !lists.is_empty() {
        let (kind, rest) = lists.split_first_chunk::<16>()?;
        let (list_size, rest) = read_size(rest)?;
        let (header_size, rest) = read_size(rest)?;
        let (signature_size, _) = read_size(rest)?;
        let signatures = lists
            .get(..list_size)?
            .get(28usize.checked_add(header_size)?..)?;
        if signature_size <= OWNER || signatures.len() % signature_size != 0 {
            return None;
        }
        for signature in signatures.chunks_exact(signature_size) {
            if is_wanted(kind, &signature[OWNER..]) {
                return Some(true);
            }
        }
        lists = &lists[list_size..];
    }
    Some(false)
}

fn read_size(bytes: &[u8]) -> Option<(usize, &[u8])> {
    let (size, rest) = bytes.split_first_chunk::<4>()?;
    Some((u32::from_le_bytes(*size) as usize, rest))
}

/// Shim also enrols single programs by their fingerprint: none is recognised.
fn is_recognised(kind: &[u8; 16], signature: &[u8]) -> bool {
    if *kind != X509 {
        return signature == NOTHING;
    }
    let digest = Sha256::digest(signature);
    let fingerprint: String = digest.iter().map(|byte| format!("{byte:02x}")).collect();
    RECOGNISED.contains(&fingerprint.as_str())
}
