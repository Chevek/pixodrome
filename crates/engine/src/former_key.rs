//! The personal key of an older Pixodrome is in the firmware: a leftover, that the local key
//! replaces. Nothing is converted by itself. Restoring the factory keys erases it, so everything that
//! it signed first needs another signature: this module says what is left to do before, one step
//! at a time. See `documentations/secure-boot.md`.

use serde::Serialize;

use crate::detections::Detections;
use crate::driver_module::{is_driver, may_have_card};
use crate::local_key_first::LOCAL_KEY_REQUEST;
use crate::local_key_removal::is_leaving;
use crate::resolution::{NVIDIA_DRIVERS, Resolution, Selection};
use crate::secure_boot::{
    has_local_key, installed_kernels, kernels_without_local_signature, may_have_nvidia_card,
};
use crate::states::{LIMIT, RunCheck, Signer};
use crate::suitability::may_have_its_hardware;
use crate::{Analysis, Answer, Detection, LocalKey, Machine, Modification, Warning};

/// The leftover of the catalogue that stands for this key.
pub const FORMER_PERSONAL_KEY: &str = "former-personal-key";

/// Whether the keys of the firmware, among them this one, accept every CachyOS kernel that is there,
/// whether Secure Boot is on or not. Without root.
pub const FORMER_KEY_KERNELS_CHECK: &str = "/usr/libexec/pixodrome/pixodrome-signatures cachyos";

/// Whether the local key signed every NVIDIA driver built on this computer, without root.
pub const DRIVER_LOCAL_KEY_CHECK: &str = "/usr/libexec/pixodrome/pixodrome-driver-key check-local";
/// Builds and signs again, with the local key, those that another key signed.
pub const REBUILD_DRIVER_LOCALLY: &str =
    "sudo /usr/libexec/pixodrome/pixodrome-driver-key rebuild-local";

/// Does the same for the other modules that akmods builds, that Pixodrome does not know. For every
/// kernel: by itself, akmods only takes the default one and the one in use.
pub const REBUILD_OTHER_MODULES: &str =
    r#"for k in /usr/src/kernels/*; do sudo akmods --force --rebuild --kernels "${k##*/}"; done"#;

/// What comes next to do without the personal key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "code", rename_all = "kebab-case")]
pub enum FormerKeyStep {
    /// Secure Boot is off, or perhaps: it has to be on to ask for the local key, and the factory
    /// keys must not be restored before.
    TurnSecureBootOn,
    /// Ask for the local key. `add` names what to add to the choices.
    AskForLocalKey { add: Vec<String> },
    /// It is asked for, in this plan or in an earlier application: to confirm on the MOK screen.
    ConfirmLocalKey,
    /// The local key is enrolled: this plan signs the kernels with it, unless the user refused.
    SignKernels,
    /// The local key is enrolled, and only the user builds the driver again.
    RebuildDriver { command: &'static str },
    /// The local key leaves, for the protected games: the personal key is then the only one that
    /// signs the CachyOS kernels.
    KeepIt,
    /// Nothing needs the personal key any more: the factory keys can come back. Next to "Protected
    /// Games", they end the start of the CachyOS kernels that it signed, of no use there.
    RestoreFactoryKeys,
}

/// Whether the local key is known to have signed every driver built here. Only asked where the
/// personal key is there too.
pub(crate) fn is_driver_signed_locally(analysis: &Analysis, run: &RunCheck) -> bool {
    analysis.detection(Detection::PersonalKey) == Answer::Yes
        && analysis.local_key() == LocalKey::Enrolled
        && may_have_card(analysis)
        && run(DRIVER_LOCAL_KEY_CHECK, LIMIT).is_ok_and(|output| output.code == Some(0))
}

/// No without this key, or without a kernel.
pub(crate) fn former_key_signs_kernels(machine: &dyn Machine, detections: &Detections) -> Answer {
    if detections.get(Detection::PersonalKey) == Answer::No {
        return Answer::No;
    }
    match machine.run(FORMER_KEY_KERNELS_CHECK, LIMIT).map(|o| o.code) {
        Ok(Some(0)) => Answer::Yes,
        Ok(Some(1)) => Answer::No,
        _ => Answer::Undetermined,
    }
}

/// Whether this key already signed what this modification is for, which then does not need the
/// local key: a driver that is there, a CachyOS kernel that is there, or what makes it start by
/// default. Nothing new gets its signature. Next to an NVIDIA card, a signed kernel is not enough:
/// it refuses a driver that a key of the firmware signed
/// (https://github.com/CachyOS/copr-linux-cachyos/issues/101).
pub(crate) fn is_signed_by_former_key(modification: &Modification, analysis: &Analysis) -> bool {
    let is_there = || analysis.state(modification).is_applied();
    if is_driver(modification) {
        return analysis.detection(Detection::PersonalKey) == Answer::Yes
            && is_there()
            && analysis.signer(modification) == Some(Signer::Accepted);
    }
    analysis.former_key_signs_kernels == Answer::Yes
        && !may_have_nvidia_card(analysis)
        && (!modification.unsigned_kernel || is_there())
}

impl<'a> Resolution<'a, '_> {
    /// The selection is what the plan retains, without what waits.
    pub(crate) fn former_key(&self, selection: &Selection<'a>) -> Option<Warning> {
        let analysis = self.analysis;
        // The factory keys come back, so it already counts for nothing: the plan replaces what it
        // signed as if nothing had, and the reminder says that they erase it.
        if self.in_setup_mode() {
            return None;
        }
        let mut leftovers = self.catalogue.leftovers.iter();
        let leftover = leftovers.find(|l| l.id == FORMER_PERSONAL_KEY && self.is_found(l))?;
        // This driver has another key, and is only for the kernel of Fedora. The local key would end
        // the protected games: it is not proposed, even for a kernel of no use with this driver.
        let mut modifications = self.catalogue.modifications.iter();
        let is_protected =
            modifications.any(|m| m.is_driver_for_secure_boot() && self.is_in_place(m));
        let is_leaving = is_leaving(self.catalogue, analysis, |m| selection.contains(&m.id));
        let kernels = match is_leaving {
            true => installed_kernels(self.catalogue, analysis),
            false => kernels_without_local_signature(self.catalogue, analysis),
        };
        let driver = self
            .driver_without_local_signature()
            .filter(|_| !is_protected);

        let is_requested = || {
            let mut selected = selection.modifications();
            let expected = analysis.expected_restart.as_ref();
            selected.any(|m| m.id == LOCAL_KEY_REQUEST && analysis.state(m).to_run())
                || expected
                    .is_some_and(|e| e.modifications.iter().any(|id| id == LOCAL_KEY_REQUEST))
        };
        let next = if !self.are_detected(&[Detection::SecureBoot]) {
            FormerKeyStep::TurnSecureBootOn
        } else if is_protected || kernels.is_empty() && driver.is_none() {
            FormerKeyStep::RestoreFactoryKeys
        } else if is_leaving {
            FormerKeyStep::KeepIt
        } else if !has_local_key(self.catalogue, analysis) {
            if is_requested() {
                FormerKeyStep::ConfirmLocalKey
            } else {
                let add = vec![LOCAL_KEY_REQUEST.into()];
                FormerKeyStep::AskForLocalKey { add }
            }
        } else if !kernels.is_empty() {
            FormerKeyStep::SignKernels
        } else {
            FormerKeyStep::RebuildDriver {
                command: REBUILD_DRIVER_LOCALLY,
            }
        };
        Some(Warning::FormerPersonalKey {
            leftover: leftover.id.clone(),
            signed: kernels.into_iter().chain(driver).collect(),
            next,
        })
    }

    /// The driver built on this computer that is there, or perhaps, unless the local key signed it.
    fn driver_without_local_signature(&self) -> Option<String> {
        if self.analysis.is_driver_signed_locally {
            return None;
        }
        let may_be_there = |m: &Modification| {
            self.is_in_place(m) || self.is_unknown(m) && may_have_its_hardware(m, self.analysis)
        };
        let mut modifications = self.catalogue.modifications.iter();
        let driver = modifications
            .find(|m| is_driver(m) && !m.is_driver_for_secure_boot() && may_be_there(m))
            .map(|m| &m.id);
        let leftover = self.leftover_in(NVIDIA_DRIVERS).map(|l| &l.id);
        driver.or(leftover).cloned()
    }
}
