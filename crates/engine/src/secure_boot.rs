//! What Secure Boot changes on this machine. A fact and a choice of the user, never
//! an advice: see docs/adr/0008.

use serde::Serialize;

use crate::{Analysis, Answer, Catalogue, Detection, Modification, State};

/// What it allows and prevents here, on and off. Absent from the plan without UEFI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SecureBoot {
    pub state: SecureBootState,
    pub on: Vec<SecureBootEffect>,
    pub off: Vec<SecureBootEffect>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum SecureBootState {
    On,
    Off,
    /// Off, until the firmware receives keys.
    SetupMode,
    /// The firmware could not be read: nothing is assumed.
    Undetermined,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "code", rename_all = "kebab-case")]
pub enum SecureBootEffect {
    /// The computer checks what starts.
    StartupChecked,
    /// It does not, which removes a protection.
    StartupNotChecked,
    /// Games that need Easy Anti-Cheat v2, like Fortnite, can start under Linux, with
    /// the entry made for them. Unless this is missing, which they need too, or a MOK
    /// key that they do not know is enrolled.
    EacV2Possible {
        missing: Vec<Detection>,
        unknown_key: bool,
    },
    /// These games do not start under Linux.
    EacV2Impossible,
    /// Some games for Windows need it, like Battlefield 6.
    WindowsGamesPossible,
    /// The CachyOS kernel only comes on request, with a step in the firmware.
    CachyosOnRequest,
    /// The personal key signs the CachyOS kernel: it is in the firmware, or the Setup
    /// Mode lets it in.
    CachyosSigned,
    /// No CachyOS kernel is possible, because of the NVIDIA card.
    CachyosImpossible,
    CachyosWithoutFirmwareStep,
    /// The driver for the NVIDIA card is "Protected Games", with the Fedora kernel.
    ProtectedGames,
    /// The driver for the NVIDIA card can be "Performance".
    PerformanceDriver,
    /// These kernels are on this machine, and would not start.
    UnsignedKernelsRefused {
        kernels: Vec<String>,
    },
}

impl SecureBoot {
    pub(crate) fn new(catalogue: &Catalogue, analysis: &Analysis) -> Option<Self> {
        use SecureBootEffect::*;
        let is = |detection| analysis.detection(detection) == Answer::Yes;
        if !is(Detection::Uefi) {
            return None;
        }
        let state = match (
            analysis.detection(Detection::SetupMode),
            analysis.detection(Detection::SecureBoot),
        ) {
            (Answer::Yes, _) => SecureBootState::SetupMode,
            (_, Answer::Yes) => SecureBootState::On,
            (Answer::No, Answer::No) => SecureBootState::Off,
            _ => SecureBootState::Undetermined,
        };
        let mut missing = vec![Detection::Tpm2, Detection::Iommu];
        missing.retain(|detection| analysis.detection(*detection) == Answer::No);
        let mut on = vec![
            StartupChecked,
            EacV2Possible {
                missing,
                unknown_key: is(Detection::UnknownMok),
            },
            WindowsGamesPossible,
        ];
        let mut off = vec![StartupNotChecked, EacV2Impossible];
        let nvidia = is(Detection::GpuNvidiaCurrent) || is(Detection::GpuNvidia580xx);
        if is(Detection::CpuV3) || is(Detection::CpuV2Only) {
            on.push(if nvidia {
                CachyosImpossible
            } else if is(Detection::PersonalKey) || is(Detection::SetupMode) {
                CachyosSigned
            } else {
                CachyosOnRequest
            });
            off.push(CachyosWithoutFirmwareStep);
        }
        if nvidia {
            on.push(ProtectedGames);
            off.push(PerformanceDriver);
        }
        let kernels = refused_kernels(catalogue, analysis);
        if !kernels.is_empty() {
            on.push(UnsignedKernelsRefused { kernels });
        }
        Some(Self { state, on, off })
    }
}

/// The kernels of this machine that Secure Boot, if it is on, does not let start: no
/// key that the firmware accepts is known to have signed them.
pub(crate) fn refused_kernels(catalogue: &Catalogue, analysis: &Analysis) -> Vec<String> {
    let kernels = catalogue.modifications.iter().filter(|kernel| {
        kernel.unsigned_kernel
            && analysis.state(kernel).is_applied()
            && !is_signed(kernel, catalogue, analysis)
    });
    kernels.map(|kernel| kernel.id.clone()).collect()
}

/// Whether what signs this kernel with the personal key is done, that key included.
fn is_signed(kernel: &Modification, catalogue: &Catalogue, analysis: &Analysis) -> bool {
    will_be_signed(&kernel.id, catalogue, |m| analysis.state(m) == State::Done)
}

/// As above, with what makes it so.
pub(crate) fn will_be_signed(
    kernel: &String,
    catalogue: &Catalogue,
    is_done: impl Fn(&Modification) -> bool,
) -> bool {
    let mut keys = catalogue.modifications.iter();
    let Some(key) = keys.find(|m| m.needs_setup_mode && is_done(m)) else {
        return false;
    };
    let mut others = catalogue.modifications.iter();
    others.any(|m| m.requires.contains(&key.id) && m.requires_any.contains(kernel) && is_done(m))
}

/// What makes the kernel of Fedora the default one again.
pub(crate) fn fedora_default(catalogue: &Catalogue) -> Option<&Modification> {
    let mut modifications = catalogue.modifications.iter();
    modifications.find(|m| m.before_secure_boot && m.choice.is_none())
}

/// The driver that Secure Boot accepts: the one for the same card as this one, if there
/// are two.
pub(crate) fn signed_driver<'a>(
    catalogue: &'a Catalogue,
    applied: Option<&Modification>,
    is_possible: impl Fn(&Modification) -> bool,
) -> Option<&'a Modification> {
    let signed = catalogue.modifications.iter();
    let signed = signed.filter(|m| m.before_secure_boot && m.choice.is_some() && is_possible(m));
    signed.min_by_key(|m| {
        !applied.is_some_and(|applied| applied.when.iter().any(|d| m.when.contains(d)))
    })
}
