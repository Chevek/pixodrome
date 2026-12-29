//! What the former plan told of the personal key of an older Pixodrome.

use super::verdict::{has_local_key, is_leaving, kernels_without_local_signature};
use crate::driver_module::is_driver;
use crate::former_key::{FORMER_PERSONAL_KEY, FormerKeyStep, REBUILD_DRIVER_LOCALLY};
use crate::local_key_first::LOCAL_KEY_REQUEST;
use crate::resolution::{NVIDIA_DRIVERS, Resolution, Selection};
use crate::secure_boot::installed_kernels;
use crate::suitability::may_have_its_hardware;
use crate::{Detection, Modification, Warning};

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
