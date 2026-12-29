//! Whether Secure Boot accepts the CachyOS kernels, once some entries are done.

use crate::local_key_first::LOCAL_KEY_REQUEST;
use crate::local_key_removal::removal;
use crate::secure_boot::{RefusedKernels, installed_kernels, may_have_nvidia_card};
use crate::{Analysis, Answer, Catalogue, Detection, KernelRefusal, LocalKey, Modification, State};

/// Whether the CachyOS kernels can be used with Secure Boot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum KernelVerdict {
    Usable,
    Refused(KernelRefusal),
    /// The firmware has a personal key, or perhaps, and nothing tells whether it signed them.
    /// Never told as a refusal, but not to be relied on.
    Undetermined,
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

/// What signs them all with the local key, once it is enrolled.
pub(crate) const LOCAL_SIGNING: &str = "kernel-cachyos-local-signing";

/// Whether the CachyOS kernels can be used with Secure Boot once this is done.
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
    let loses_key = is_leaving(catalogue, analysis, &is_done);
    // A kernel to come has the local key, or Secure Boot is off.
    let former_key = analysis.former_key_signs_kernels;
    let is_signed = former_key == Answer::Yes;
    let is_unanswered = former_key == Answer::Undetermined;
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

/// Whether the next start removes the local key, once this is done.
pub(crate) fn is_leaving(
    catalogue: &Catalogue,
    analysis: &Analysis,
    is_done: impl Fn(&Modification) -> bool,
) -> bool {
    analysis.local_key() == LocalKey::Leaving || removal(catalogue).is_some_and(is_done)
}
