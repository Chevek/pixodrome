//! What Secure Boot changes on this machine. A fact and a choice of the user, never
//! an advice: see docs/adr/0008.

use serde::Serialize;

use crate::decided::Passes;
use crate::decision::{self, Entries, Facts, KernelVerdict, kernel_once_on};
use crate::local_key_removal::removal;
use crate::plan::{Settled, settle};
use crate::precautions::driver_to_prepare;
use crate::resolution::{NVIDIA_DRIVERS, Resolution};
use crate::states::Presence;
use crate::{Analysis, Answer, Catalogue, Choices, Detection, LocalKey, Modification};

/// How the user removes the refused kernels, for every interface to show: Pixodrome never
/// runs it. The package that has the name of a kernel is empty, and removing it leaves the
/// kernel. Tried by the case `refused_kernel` of `tests/containers/leftovers.sh`.
pub const REMOVE_REFUSED_KERNELS: &str =
    "sudo dnf remove 'kernel-cachyos*-core' 'kernel-cachyos*-devel'";

/// What it allows and prevents here, on and off. Absent from the plan without UEFI.
/// `on` is empty if it cannot be turned on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SecureBoot {
    pub state: SecureBootState,
    pub on: Vec<SecureBootEffect>,
    pub off: Vec<SecureBootEffect>,
    pub local_key: LocalKey,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum SecureBootState {
    On,
    Off,
    /// Off, until the user restores the factory keys. The plan is the one of a computer where it is
    /// on.
    SetupMode,
    /// The firmware could not be read: nothing is assumed.
    Undetermined,
    /// This firmware does not have it: it is off, and nobody can turn it on.
    Unsupported,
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
    /// The CachyOS kernel only comes on request, with a key to confirm at the next start.
    CachyosOnRequest,
    /// The local key signs the CachyOS kernel, or the personal key of an older Pixodrome signed the
    /// one that is installed.
    CachyosSigned,
    /// The plan has the CachyOS kernel, or would if the user asked for it, without a step in
    /// the firmware.
    CachyosWithoutFirmwareStep,
    /// The plan has the driver "Protected Games" for the NVIDIA card. If Secure Boot is
    /// to be turned on, it comes first, in place of another one.
    ProtectedGames,
    /// The plan has the driver "Performance" for the NVIDIA card.
    PerformanceDriver,
    /// The plan has none, and leaves this one, which is there or perhaps there: a
    /// modification or a leftover.
    DriverKept { id: String },
    /// The plan has none, and none is known to be there.
    NoDriver,
    /// These kernels are on this machine, and refused, whether Secure Boot is on or not, unless the
    /// plan signs them.
    /// [`Warning::RefusedKernels`](crate::Warning::RefusedKernels) is for when it is.
    RefusedKernelsInstalled(RefusedKernels),
}

impl SecureBoot {
    /// `choices` are the ones of the plan: what is said of the present state is what the
    /// plan does, and what is said of the other one is what it would do there.
    pub(crate) fn new(
        catalogue: &Catalogue,
        analysis: &Analysis,
        choices: &Choices,
    ) -> Option<Self> {
        use SecureBootEffect::*;
        let is = |detection| analysis.detection(detection) == Answer::Yes;
        let state = state_of_secure_boot(analysis)?;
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

        let if_off = analysis.if_secure_boot_was(false);
        let if_on = analysis.if_secure_boot_was(true);
        let mut refused = refused_kernels(catalogue, analysis);
        if let Some(with) = Prospect::new(catalogue, &if_on, choices) {
            let kernel = with.kernel_if_on();
            // The plan signs those that are refused now, unless they refuse the driver.
            if kernel == Some(CachyosSigned) {
                refused = with.settled.refused_kernels.clone();
            }
            let kernel = kernel.filter(|kernel| *kernel != CachyosSigned || refused.is_none());
            on.extend(kernel);
            on.extend(if state == SecureBootState::Off {
                driver_once_turned_on(catalogue, analysis, choices, &with)
            } else {
                with.driver()
            });
        }
        if let Some(without) = Prospect::new(catalogue, &if_off, choices) {
            off.extend(without.kernel_if_off());
            off.extend(without.driver());
        }
        on.extend(refused.map(RefusedKernelsInstalled));
        if state == SecureBootState::Unsupported {
            on.clear();
        }
        Some(Self {
            state,
            on,
            off,
            local_key: analysis.local_key(),
        })
    }
}

/// Nothing without UEFI.
pub(crate) fn state_of_secure_boot(analysis: &Analysis) -> Option<SecureBootState> {
    if analysis.detection(Detection::Uefi) != Answer::Yes {
        return None;
    }
    Some(
        match (
            analysis.detection(Detection::SetupMode),
            analysis.detection(Detection::SecureBoot),
        ) {
            (Answer::Yes, _) => SecureBootState::SetupMode,
            (_, Answer::Yes) => SecureBootState::On,
            (Answer::No, Answer::No) if analysis.lacks_secure_boot => SecureBootState::Unsupported,
            (Answer::No, Answer::No) => SecureBootState::Off,
            _ => SecureBootState::Undetermined,
        },
    )
}

/// What the plan would come to with Secure Boot on, or off.
struct Prospect<'a, 'i> {
    resolution: Resolution<'a, 'i>,
    settled: Settled<'a>,
}

impl<'a, 'i> Prospect<'a, 'i> {
    /// Nothing if the choices cannot be followed there. Each side may leave out what this side
    /// follows, as its plan would.
    fn new(catalogue: &'a Catalogue, analysis: &'i Analysis, choices: &'i Choices) -> Option<Self> {
        let settled = settle(Passes::AsNeeded, catalogue, analysis, choices).ok()?;
        Some(Self {
            resolution: Resolution::new(catalogue, analysis, choices),
            settled,
        })
    }

    fn is(&self, detection: Detection) -> bool {
        self.resolution.are_detected(&[detection])
    }

    fn has_nvidia(&self) -> bool {
        self.is(Detection::GpuNvidiaCurrent) || self.is(Detection::GpuNvidia580xx)
    }

    fn kernels(&self) -> impl Iterator<Item = &'a Modification> {
        let modifications = self.resolution.catalogue.modifications.iter();
        modifications.filter(|m| m.unsigned_kernel)
    }

    /// What comes if the user asks for this kernel too. Nothing if it does not come.
    fn once_asked(&self, kernel: &Modification) -> Option<Settled<'a>> {
        let Resolution {
            catalogue,
            analysis,
            choices,
            ..
        } = self.resolution;
        if choices.refused.contains(&kernel.id) {
            return None;
        }
        let mut choices = choices.clone();
        choices.added.push(kernel.id.clone());
        let settled = settle(Passes::AsNeeded, catalogue, analysis, &choices).ok()?;
        (settled.selection.contains(&kernel.id)).then_some(settled)
    }

    fn kernel_if_on(&self) -> Option<SecureBootEffect> {
        let is_possible = |m: &Modification| self.resolution.possible(&m.id).is_some();
        let kernel = self.kernels().find(|m| is_possible(m));
        let Resolution {
            catalogue,
            analysis,
            ..
        } = self.resolution;
        let local_key = Facts::new(&Entries::new(catalogue)?, analysis).keys.local;
        // Once the key is enrolled, the kernel that the user asks for comes signed.
        let has_key = local_key == decision::LocalKey::Enrolled;
        let once_asked = kernel
            .filter(|_| has_key)
            .and_then(|kernel| self.once_asked(kernel));
        let settled = once_asked.as_ref().unwrap_or(&self.settled);
        let is_there = !installed_kernels(catalogue, analysis).is_empty();
        if let Some(refused) = &settled.refused_kernels {
            // The user is giving up the key that would sign it.
            let is_given_up = refused.cause == KernelRefusal::LosesKey;
            return (kernel.is_some() && !is_given_up)
                .then_some(SecureBootEffect::CachyosOnRequest);
        }
        if is_there {
            // It is perhaps signed, and the one that starts.
            return (!settled.are_kernels_unknown).then_some(SecureBootEffect::CachyosSigned);
        }
        kernel?;
        let leaves = local_key == decision::LocalKey::Leaving
            || removal(catalogue).is_some_and(|m| settled.selection.contains(&m.id));
        if leaves {
            None
        } else if has_key {
            Some(SecureBootEffect::CachyosSigned)
        } else {
            Some(SecureBootEffect::CachyosOnRequest)
        }
    }

    fn kernel_if_off(&self) -> Option<SecureBootEffect> {
        let is_possible = |m: &&Modification| self.resolution.possible(&m.id).is_some();
        let kernel = self.kernels().find(is_possible)?;
        // If not, it is refused, or incompatible with the driver.
        (self.settled.selection.contains(&kernel.id) || self.once_asked(kernel).is_some())
            .then_some(SecureBootEffect::CachyosWithoutFirmwareStep)
    }

    fn driver(&self) -> Option<SecureBootEffect> {
        if !self.has_nvidia() {
            return None;
        }
        let is_driver = |m: &&Modification| m.choice.as_deref() == Some(NVIDIA_DRIVERS);
        if let Some(driver) = self
            .settled
            .selection
            .modifications()
            .find(|m| is_driver(m))
        {
            return Some(if driver.is_driver_for_secure_boot() {
                SecureBootEffect::ProtectedGames
            } else {
                SecureBootEffect::PerformanceDriver
            });
        }
        let mut modifications = self.resolution.catalogue.modifications.iter();
        let applied = modifications.find(|m| is_driver(m) && self.resolution.is_in_place(m));
        let leftover = self.resolution.leftover_in(NVIDIA_DRIVERS);
        let kept = applied.map(|m| &m.id).or(leftover.map(|l| &l.id));
        Some(match kept {
            Some(id) => SecureBootEffect::DriverKept { id: id.clone() },
            None => SecureBootEffect::NoDriver,
        })
    }
}

/// The driver once the user has turned Secure Boot on through Pixodrome, which prepares
/// it first. Nothing if that cannot be done.
fn driver_once_turned_on(
    catalogue: &Catalogue,
    analysis: &Analysis,
    choices: &Choices,
    with: &Prospect,
) -> Option<SecureBootEffect> {
    match driver_to_prepare(catalogue, analysis) {
        Ok(Some(driver)) if !analysis.is_applied(driver) => {
            let is_possible = with.resolution.possible(&driver.id).is_some();
            (is_possible && !choices.refused.contains(&driver.id))
                .then_some(SecureBootEffect::ProtectedGames)
        }
        Ok(_) => with.driver(),
        Err(_) => None,
    }
}

/// The CachyOS kernels of this machine that cannot be used with Secure Boot, and why: the
/// reason is the same for all.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RefusedKernels {
    /// Modifications, then leftovers.
    pub kernels: Vec<String>,
    pub cause: KernelRefusal,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum KernelRefusal {
    /// No key that the firmware accepts is known to have signed them: they do not start.
    NotSigned,
    /// The next start removes the local key, or this plan asks for it: no other key signs them.
    /// Those that this key signed start until then.
    LosesKey,
    /// Only the personal key of an older Pixodrome signed them, so they start, but they refuse the
    /// driver of the NVIDIA card: they only take the keys of shim for it. See
    /// `documentations/noyaux.md`.
    RefusesDriver,
    /// One or the other: the card is NVIDIA, or perhaps, and nothing tells whether the personal key
    /// signed them.
    Undetermined,
}

/// Those that are known to be refused as the machine is now, if Secure Boot is on, whatever the
/// plan does.
pub fn refused_kernels(catalogue: &Catalogue, analysis: &Analysis) -> Option<RefusedKernels> {
    let facts = Facts::new(&Entries::new(catalogue)?, analysis);
    let KernelVerdict::Refused(cause) = kernel_once_on(&facts)? else {
        return None;
    };
    let kernels = installed_kernels(catalogue, analysis);
    let cause = cause.into();
    (!kernels.is_empty()).then_some(RefusedKernels { kernels, cause })
}

/// The CachyOS kernels of this machine: modifications, then leftovers.
pub(crate) fn installed_kernels(catalogue: &Catalogue, analysis: &Analysis) -> Vec<String> {
    let modifications = catalogue.modifications.iter();
    let applied = modifications.filter(|m| m.unsigned_kernel && analysis.state(m).is_applied());
    let leftovers = catalogue.leftovers.iter();
    let found =
        leftovers.filter(|l| l.unsigned_kernel && matches!(analysis.presence(l), Presence::Found));
    let kernels = applied.map(|m| &m.id).chain(found.map(|l| &l.id));
    kernels.cloned().collect()
}

/// A card that no list knows, probably a recent one, counts too.
pub(crate) fn may_have_nvidia_card(analysis: &Analysis) -> bool {
    let mut cards = [Detection::GpuNvidiaCurrent, Detection::GpuNvidia580xx].into_iter();
    cards.any(|card| analysis.detection(card) != Answer::No)
}

/// What makes the kernel of Fedora the default one again.
pub(crate) fn way_back_to_fedora(catalogue: &Catalogue) -> Option<&Modification> {
    let mut modifications = catalogue.modifications.iter();
    modifications.find(|m| m.is_way_back_to_fedora())
}

/// The driver that Secure Boot accepts: the one for the same card as this one, if there
/// are two.
pub(crate) fn driver_for_secure_boot<'a>(
    catalogue: &'a Catalogue,
    applied: Option<&Modification>,
    is_possible: impl Fn(&Modification) -> bool,
) -> Option<&'a Modification> {
    let signed = catalogue.modifications.iter();
    let signed = signed.filter(|m| m.is_driver_for_secure_boot() && is_possible(m));
    signed.min_by_key(|m| {
        !applied.is_some_and(|applied| applied.when.iter().any(|d| m.when.contains(d)))
    })
}
