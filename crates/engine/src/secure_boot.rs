//! What Secure Boot changes on this machine. A fact and a choice of the user, never
//! an advice: see docs/adr/0008.

use serde::Serialize;

use crate::cachyos::{NeedsDriver, driver_in_the_way};
use crate::local_key_first::LOCAL_KEY_REQUEST;
use crate::local_key_removal::is_leaving;
use crate::precautions::driver_to_prepare;
use crate::resolution::{NVIDIA_DRIVERS, Resolution, Selection};
use crate::states::Presence;
use crate::{Analysis, Answer, Catalogue, Choices, Detection, LocalKey, Modification, State};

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
    /// Off, until the firmware receives keys.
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
    /// The personal key signs the CachyOS kernel: it is in the firmware, or the Setup
    /// Mode lets it in. Or the local key signs the one that is installed.
    CachyosSigned,
    /// No CachyOS kernel is possible as long as Secure Boot is not on, because of the NVIDIA card:
    /// the local key, which signs its driver, can only be enrolled then.
    CachyosImpossible,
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
    /// These kernels are on this machine, and refused, whether Secure Boot is on or not.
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
        // Without a personal key in the plan, the Setup Mode only leads to the factory keys.
        let lacks_key = Prospect::new(catalogue, &if_off, choices).is_some_and(|now| {
            let key = now.resolution.key_to_ask_for();
            key.is_some_and(|key| !now.selection.contains(&key.id))
        });
        let if_on = if lacks_key {
            analysis.with_factory_keys()
        } else {
            analysis.if_secure_boot_was(true)
        };
        // Each side may leave out the CachyOS kernel that the user asks for, as its plan would.
        let followed = |analysis: &Analysis| {
            let needs_driver = NeedsDriver::find(&Resolution::new(catalogue, analysis, choices));
            let needs_driver = needs_driver.ok().flatten();
            needs_driver.map_or_else(|| choices.clone(), |needs| needs.others)
        };
        if let Some(with) = Prospect::new(catalogue, &if_on, &followed(&if_on)) {
            on.extend(with.kernel_if_on());
            on.extend(if state == SecureBootState::Off {
                driver_once_turned_on(catalogue, analysis, choices, &with)
            } else {
                with.driver()
            });
        }
        if let Some(without) = Prospect::new(catalogue, &if_off, &followed(&if_off)) {
            off.extend(without.kernel_if_off());
            off.extend(without.driver());
        }
        on.extend(refused_kernels(catalogue, analysis).map(RefusedKernelsInstalled));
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
    selection: Selection<'a>,
    /// Without what waits for the Setup Mode.
    ready: Selection<'a>,
}

impl<'a, 'i> Prospect<'a, 'i> {
    /// Nothing if the choices cannot be followed there.
    fn new(catalogue: &'a Catalogue, analysis: &'i Analysis, choices: &'i Choices) -> Option<Self> {
        let resolution = Resolution::new(catalogue, analysis, choices);
        let (mut selection, _) = resolution.preselect(resolution.follow_choices().ok()?);
        let mut awaiting = resolution.awaiting_setup_mode(&selection);
        let ready = selection.without(&awaiting);
        awaiting.retain(|awaiting| resolution.is_risk_avoided(awaiting.key));
        selection = selection.without(&awaiting);
        Some(Self {
            resolution,
            selection,
            ready,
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

    /// Why no CachyOS kernel is possible, if this is because of the card.
    fn no_kernel(&self) -> Option<SecureBootEffect> {
        let has_processor = self.is(Detection::CpuV2);
        let is_there = |m: &Modification| self.resolution.analysis.state(m).is_applied();
        let is_off = !self.is(Detection::SecureBoot);
        (has_processor && self.has_nvidia() && !(is_off && self.kernels().any(is_there)))
            .then_some(SecureBootEffect::CachyosImpossible)
    }

    fn kernel_if_on(&self) -> Option<SecureBootEffect> {
        let is_possible = |m: &Modification| self.resolution.possible(&m.id).is_some();
        let kernel = self.kernels().find(|m| is_possible(m));
        let Resolution {
            catalogue,
            analysis,
            ..
        } = self.resolution;
        // Once the key is enrolled, the kernel that the user asks for comes signed.
        let has_personal_key = catalogue
            .modifications
            .iter()
            .any(|m| m.needs_setup_mode && analysis.state(m) == State::Done);
        let has_key = has_personal_key || has_local_key(catalogue, analysis);
        let once_asked = kernel.filter(|_| has_key).and_then(|kernel| {
            let with = self
                .resolution
                .with_additions(std::slice::from_ref(&kernel.id))?;
            // What waits for the Setup Mode signs nothing yet.
            let with = with.without(&self.resolution.awaiting_setup_mode(&with));
            with.contains(&kernel.id).then_some(with)
        });
        let selection = once_asked.as_ref().unwrap_or(&self.ready);
        let verdict = kernel_verdict(catalogue, analysis, |m| {
            self.resolution.is_ensured(&m.id, selection)
        });
        let is_usable_here = || {
            verdict == KernelVerdict::Usable && !installed_kernels(catalogue, analysis).is_empty()
        };
        if kernel.is_none() && !is_usable_here() {
            return self.no_kernel();
        }
        match verdict {
            KernelVerdict::Usable => Some(SecureBootEffect::CachyosSigned),
            // It is perhaps signed, and the one that starts.
            KernelVerdict::Undetermined if !installed_kernels(catalogue, analysis).is_empty() => {
                None
            }
            // The user is giving up the key that would sign it.
            KernelVerdict::Refused(KernelRefusal::LosesKey) => None,
            KernelVerdict::Undetermined | KernelVerdict::Refused(_) => {
                Some(SecureBootEffect::CachyosOnRequest)
            }
        }
    }

    fn kernel_if_off(&self) -> Option<SecureBootEffect> {
        let is_possible = |m: &&Modification| self.resolution.possible(&m.id).is_some();
        let Some(kernel) = self.kernels().find(is_possible) else {
            return self.no_kernel();
        };
        let would_come = || {
            let with = self
                .resolution
                .with_additions(std::slice::from_ref(&kernel.id));
            with.is_some_and(|with| {
                with.contains(&kernel.id)
                    && driver_in_the_way(kernel, &self.resolution, &with).is_none()
            })
        };
        // If not, it is refused, or incompatible with the driver.
        (self.selection.contains(&kernel.id) || would_come())
            .then_some(SecureBootEffect::CachyosWithoutFirmwareStep)
    }

    fn driver(&self) -> Option<SecureBootEffect> {
        if !self.has_nvidia() {
            return None;
        }
        let is_driver = |m: &&Modification| m.choice.as_deref() == Some(NVIDIA_DRIVERS);
        if let Some(driver) = self.selection.modifications().find(|m| is_driver(m)) {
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
    /// Only the personal key signs them, so they start, but they refuse the driver of the NVIDIA
    /// card: they only take the keys of shim for it. See `documentations/noyaux.md`.
    RefusesDriver,
    /// One or the other: the card is NVIDIA, or perhaps, and nothing tells whether the personal key signed them.
    Undetermined,
}

/// Whether the CachyOS kernels can be used with Secure Boot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum KernelVerdict {
    Usable,
    Refused(KernelRefusal),
    /// The firmware has a personal key, or perhaps, and nothing tells whether it signed them.
    /// Never told as a refusal, but not to be relied on.
    Undetermined,
}

/// Those that are known to be refused as the machine is now, if Secure Boot is on.
pub(crate) fn refused_kernels(
    catalogue: &Catalogue,
    analysis: &Analysis,
) -> Option<RefusedKernels> {
    refused_kernels_after(catalogue, analysis, |m| analysis.state(m) == State::Done)
}

/// Those that nothing says Secure Boot would accept: a doubt is enough to want the kernel of
/// Fedora by default first.
pub(crate) fn kernels_not_accepted(catalogue: &Catalogue, analysis: &Analysis) -> Vec<String> {
    let is_done = |m: &Modification| analysis.state(m) == State::Done;
    match kernel_verdict(catalogue, analysis, is_done) {
        KernelVerdict::Usable => Vec::new(),
        KernelVerdict::Refused(_) | KernelVerdict::Undetermined => {
            installed_kernels(catalogue, analysis)
        }
    }
}

/// Those that are still refused after this is done.
pub(crate) fn refused_kernels_after(
    catalogue: &Catalogue,
    analysis: &Analysis,
    is_done: impl Fn(&Modification) -> bool,
) -> Option<RefusedKernels> {
    let KernelVerdict::Refused(cause) = kernel_verdict(catalogue, analysis, is_done) else {
        return None;
    };
    let kernels = installed_kernels(catalogue, analysis);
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

/// What signs them all with the local key, once it is enrolled.
const LOCAL_SIGNING: &str = "kernel-cachyos-local-signing";

/// Whether the CachyOS kernels can be used with Secure Boot once this is done. What signs one
/// of them with the personal key signs them all, but the one for Easy Anti-Cheat.
pub(crate) fn kernel_verdict(
    catalogue: &Catalogue,
    analysis: &Analysis,
    is_done: impl Fn(&Modification) -> bool,
) -> KernelVerdict {
    // Without any yet, the one that comes is signed as it arrives.
    if has_local_key(catalogue, analysis)
        && installed_kernels(catalogue, analysis).is_empty()
        && !is_leaving(catalogue, analysis, &is_done)
    {
        return KernelVerdict::Usable;
    }
    signature_verdict(catalogue, analysis, is_done)
}

/// The same, only from what has signed all the kernels of this computer: also true of one that is
/// only perhaps there.
pub(crate) fn signature_verdict(
    catalogue: &Catalogue,
    analysis: &Analysis,
    is_done: impl Fn(&Modification) -> bool,
) -> KernelVerdict {
    let keys = || {
        catalogue
            .modifications
            .iter()
            .filter(|m| m.needs_setup_mode)
    };
    let is_unknown = |m: &Modification| matches!(analysis.state(m), State::Undetermined { .. });
    let loses_key = is_leaving(catalogue, analysis, &is_done);
    let (is_signed, is_unanswered) = match keys().find(|key| is_done(key)) {
        Some(key) => {
            let signatures = || {
                let others = catalogue.modifications.iter();
                others.filter(|m| m.requires.contains(&key.id) && signs_kernels(m, catalogue))
            };
            // To update, it has signed those that are there, but perhaps not the next one.
            let is_there = |m: &Modification| analysis.state(m).is_applied();
            let mut kernels = catalogue.modifications.iter().filter(|m| m.unsigned_kernel);
            let is_kernel_to_come = kernels.any(|m| is_done(m) && !is_there(m));
            let is_signed = signatures().any(|m| is_done(m) || is_there(m) && !is_kernel_to_come);
            (
                is_signed,
                signatures().any(|m| is_unknown(m) || is_there(m)),
            )
        }
        None => {
            let may_be_there = analysis.detection(Detection::PersonalKey) != Answer::No;
            (false, may_be_there && keys().any(is_unknown))
        }
    };
    // The same key then signs the driver, and shim has it.
    if !loses_key && is_signed_locally(catalogue, analysis, is_done) {
        return KernelVerdict::Usable;
    }
    let refuses_driver = may_have_nvidia_card(analysis);
    match (is_signed, refuses_driver) {
        (true, true) => KernelVerdict::Refused(KernelRefusal::RefusesDriver),
        (true, false) => KernelVerdict::Usable,
        (false, true) if is_unanswered => KernelVerdict::Refused(KernelRefusal::Undetermined),
        (false, false) if is_unanswered => KernelVerdict::Undetermined,
        (false, _) if loses_key => KernelVerdict::Refused(KernelRefusal::LosesKey),
        (false, _) => KernelVerdict::Refused(KernelRefusal::NotSigned),
    }
}

/// To update, what signs with the local key has signed those that are there, and each kernel of the
/// catalogue brings it.
fn is_signed_locally(
    catalogue: &Catalogue,
    analysis: &Analysis,
    is_done: impl Fn(&Modification) -> bool,
) -> bool {
    let mut modifications = catalogue.modifications.iter();
    let local_signing = modifications.find(|m| m.id == LOCAL_SIGNING);
    analysis.detection(Detection::CachyosWithLocalKey) == Answer::Yes
        && local_signing.is_some_and(|m| is_done(m) || analysis.state(m).is_applied())
}

/// The CachyOS kernels that are there, or perhaps, unless the local key signed them all.
pub(crate) fn kernels_without_local_signature(
    catalogue: &Catalogue,
    analysis: &Analysis,
) -> Vec<String> {
    if is_signed_locally(catalogue, analysis, |_| false) {
        return Vec::new();
    }
    let is_unknown = |state| matches!(state, State::Undetermined { .. });
    let modifications = catalogue.modifications.iter();
    let unknown = modifications
        .filter(|m| m.unsigned_kernel && is_unknown(analysis.state(m)))
        .filter(|m| !analysis.state(m).is_applied());
    let mut kernels = installed_kernels(catalogue, analysis);
    kernels.extend(unknown.map(|m| m.id.clone()));
    kernels
}

/// Whether the local key is enrolled, and stays so.
pub(crate) fn has_local_key(catalogue: &Catalogue, analysis: &Analysis) -> bool {
    let mut modifications = catalogue.modifications.iter();
    let request = modifications.find(|m| m.id == LOCAL_KEY_REQUEST);
    // To do all the same: the next start removes it.
    analysis.local_key() == LocalKey::Enrolled
        && request.is_some_and(|m| analysis.state(m) != State::ToDo)
}

/// A card that no list knows, probably a recent one, counts too.
pub(crate) fn may_have_nvidia_card(analysis: &Analysis) -> bool {
    let mut cards = [Detection::GpuNvidiaCurrent, Detection::GpuNvidia580xx].into_iter();
    cards.any(|card| analysis.detection(card) != Answer::No)
}

/// Whether it is for one of the kernels of the catalogue.
pub(crate) fn signs_kernels(modification: &Modification, catalogue: &Catalogue) -> bool {
    let mut kernels = catalogue.modifications.iter().filter(|m| m.unsigned_kernel);
    kernels.any(|kernel| modification.requires_any.contains(&kernel.id))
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
