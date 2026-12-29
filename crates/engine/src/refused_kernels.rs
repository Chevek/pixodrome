//! Secure Boot is on, or will be with the factory keys, and an installed kernel cannot be used with
//! it: often, the user turned it on without Pixodrome. The plan brings the kernel of Fedora back by default, and says what else
//! can be done. The same for a driver of the NVIDIA card that it refuses. See docs/adr/0008.

use crate::driver_module::DriverSignature;
use crate::local_key_first::{LOCAL_KEY_REQUEST, NextPass};
use crate::resolution::{NVIDIA_DRIVERS, Resolution, Selection};
use crate::secure_boot::{
    RefusedKernels, driver_for_secure_boot, refused_kernels_after, way_back_to_fedora,
};
use crate::states::Signer;
use crate::{
    Detection, FedoraDefault, KernelRefusal, LocalKey, Modification, REBUILD_DRIVER, State,
    Warning, WayOut,
};

impl<'a> Resolution<'a, '_> {
    /// The installed kernels that cannot be used with Secure Boot, which is on or will be with the
    /// factory keys, even once this selection is applied.
    pub(crate) fn kernels_left_refused(&self, selection: &Selection<'a>) -> Option<RefusedKernels> {
        if !self.are_detected(&[Detection::SecureBoot]) {
            return None;
        }
        refused_kernels_after(self.catalogue, self.analysis, |m| {
            self.is_ensured(&m.id, selection)
        })
    }

    /// What brings the kernel of Fedora back by default. It comes once the selection is
    /// settled, and takes the place of what it undoes: that would make a kernel that is
    /// not signed yet the default one.
    pub(crate) fn repair(
        &self,
        refused_kernels: Option<&RefusedKernels>,
        selection: &Selection<'a>,
    ) -> Option<&'a Modification> {
        let repair = way_back_to_fedora(self.catalogue)?;
        (refused_kernels.is_some()
            && !selection.contains(&repair.id)
            && !self.choices.refused.contains(&repair.id)
            && self.possible(&repair.id).is_some()
            && selection
                .rivals(repair)
                .all(|rival| repair.undoes.contains(&rival.modification.id)))
        .then_some(repair)
    }

    pub(crate) fn refused_kernels_warning(
        &self,
        refused: Option<RefusedKernels>,
        selection: &Selection<'a>,
    ) -> Option<Warning> {
        let refused = refused?;
        let fedora_default = match way_back_to_fedora(self.catalogue) {
            Some(repair) if self.analysis.state(repair) == State::Done => FedoraDefault::Done,
            Some(repair) if selection.contains(&repair.id) => FedoraDefault::ToRun,
            _ => FedoraDefault::LeftOut,
        };
        let ways = self.ways_out(selection);
        Some(Warning::RefusedKernels {
            refused,
            fedora_default,
            ways,
        })
    }

    /// The driver for the NVIDIA card comes first: it decides what is displayed.
    fn ways_out(&self, selection: &Selection<'a>) -> Vec<WayOut> {
        let is_driver = |m: &&Modification| m.choice.as_deref() == Some(NVIDIA_DRIVERS);
        let mut modifications = self.catalogue.modifications.iter();
        let applied = modifications.find(|m| is_driver(m) && self.is_in_place(m));
        // It has the key that Secure Boot wants, or will.
        let has_key = |m: &Modification| {
            let mut keys = self.catalogue.modifications.iter();
            keys.any(|key| {
                m.requires_if_secure_boot.contains(&key.id)
                    && (selection.contains(&key.id) || self.analysis.state(key) == State::Done)
            })
        };
        let is_settled = selection
            .modifications()
            .any(|m| is_driver(&m) && has_key(m));
        let leftover = self.leftover_in(NVIDIA_DRIVERS);
        let is_there = applied.is_some() || leftover.is_some_and(|l| self.is_found(l));

        let mut ways = Vec::new();
        if is_there
            && !selection
                .modifications()
                .any(|m| m.is_driver_for_secure_boot())
        {
            ways.extend(self.protected_games_way(applied));
        }
        let signing = self.signing_way(selection);
        if is_settled || !is_there {
            ways.push(WayOut::StayOnFedora);
        } else if signing.is_none() {
            // If not, the same key signs both.
            ways.extend(applied.and_then(|driver| self.driver_signing_way(driver)));
        }
        ways.extend(signing);
        ways.extend(self.turning_off_way());
        ways
    }

    /// In Setup Mode, it is already off, and not to stay so.
    fn turning_off_way(&self) -> Option<WayOut> {
        (!self.in_setup_mode()).then_some(WayOut::TurnSecureBootOff)
    }

    /// The driver that is there and that Secure Boot keeps from loading, with what to say. The
    /// kernel in use tells. If it does not, every key that would do must be known to be missing.
    pub(crate) fn refused_driver(
        &self,
        refused_kernels: Option<&RefusedKernels>,
        next_pass: Option<&NextPass>,
        selection: &Selection<'a>,
    ) -> Option<(&'a str, Warning)> {
        let kernel_refuses = match self.analysis.driver_signature {
            _ if !self.are_detected(&[Detection::SecureBoot]) => return None,
            DriverSignature::Accepted | DriverSignature::NotYetUsed => return None,
            DriverSignature::Refused | DriverSignature::RefusedByThisKernel => true,
            DriverSignature::Unknown => false,
        };
        let state = |id: &String| {
            let mut modifications = self.catalogue.modifications.iter();
            let modification = modifications.find(|m| m.id == *id);
            modification.map(|m| self.analysis.state(m))
        };
        let is_missing = |id: &String| state(id) == Some(State::ToDo);
        // Even without an answer of the kernel, a key that Secure Boot accepts may be known to
        // have signed it: the local key of before, for example, while the one of today is missing.
        let is_refused = |m: &Modification| {
            let keys = &m.requires_if_secure_boot;
            kernel_refuses
                || !keys.is_empty()
                    && keys.iter().all(is_missing)
                    && self.analysis.signer(m) != Some(Signer::Accepted)
        };
        let mut modifications = self.catalogue.modifications.iter();
        let applied = modifications.find(|m| {
            m.choice.as_deref() == Some(NVIDIA_DRIVERS) && self.is_in_place(m) && is_refused(m)
        });
        let leftover = self.leftover_in(NVIDIA_DRIVERS);
        let leftover = leftover.filter(|l| kernel_refuses && self.is_found(l));
        let driver = applied.map(|m| &m.id).or(leftover.map(|l| &l.id))?;
        let signer = applied.and_then(|driver| self.analysis.signer(driver));
        // Its signature is good: the kernel in use refuses it, and that is told of this kernel.
        if signer == Some(Signer::Accepted)
            && refused_kernels.is_some_and(|k| k.cause != KernelRefusal::NotSigned)
        {
            return None;
        }

        // Another program installed a leftover, but the same akmods builds and signs it.
        let own_driver = || {
            let mut modifications = self.catalogue.modifications.iter();
            modifications.find(|m| {
                m.choice.as_deref() == Some(NVIDIA_DRIVERS)
                    && !m.is_driver_for_secure_boot()
                    && self.possible(&m.id).is_some()
            })
        };
        let keys = applied.or_else(own_driver);
        let keys = keys.map_or(&[][..], |driver| &driver.requires_if_secure_boot);
        let is_built_here = !applied.is_some_and(Modification::is_driver_for_secure_boot);
        let is_planned =
            |id: &&String| selection.contains(id) && state(id).is_some_and(|state| state.to_run());
        let replacement = selection.modifications().find(|m| {
            let replaces = match applied {
                Some(applied) => m.replaces.contains(&applied.id),
                None => leftover.is_some_and(|l| l.replacements().contains(&m.id)),
            };
            replaces && self.analysis.state(m).to_run()
        });
        // Or the one of the driver that replaces it, now or at the next pass.
        let new_keys = replacement.map_or(&[][..], |by| &by.requires_if_secure_boot);
        let next_key = next_pass.filter(|next| next.keeps(driver));
        let is_replaced = replacement.is_some() || next_key.is_some();
        let planned_key = keys.iter().chain(new_keys).find(is_planned);
        let planned_key = planned_key.or(next_key.map(|next| &next.key.id)).cloned();
        let has_key = keys.iter().any(|id| state(id) == Some(State::Done));
        let mut ways = Vec::new();
        if is_built_here
            && !selection
                .modifications()
                .any(|m| m.is_driver_for_secure_boot())
        {
            ways.extend(self.protected_games_way(applied));
        }
        if planned_key.is_none() && !has_key && !is_replaced {
            let by_itself = applied.and_then(|driver| self.driver_signing_way(driver));
            // Nothing signs a leftover by itself.
            if applied.is_none() {
                ways.extend(keys.iter().find_map(|key| self.key_way(key)));
            }
            ways.extend(by_itself);
        }
        // Nothing tells which key signed a leftover, except that Secure Boot refuses it. Of no use as
        // long as the present key is known not to be enrolled.
        let has_other_key = applied.is_none() || signer == Some(Signer::Another);
        let rebuilds = has_other_key
            && !is_replaced
            && (has_key || self.analysis.local_key() == LocalKey::Unverified);
        let asks = planned_key.is_some()
            || (ways.iter()).any(|way| matches!(way, WayOut::SignDriver { .. }));
        if rebuilds {
            ways.push(WayOut::RebuildDriver {
                command: REBUILD_DRIVER,
            });
        }
        ways.extend(self.turning_off_way());
        let warning = Warning::NvidiaKeyMissing {
            driver: driver.clone(),
            keys: keys.to_vec(),
            planned_key,
            replaced_by: replacement.map(|m| m.id.clone()),
            replaced_later: next_key.is_some(),
            ways,
            rebuild_once_accepted: (is_built_here && asks && !rebuilds && !is_replaced)
                .then_some(REBUILD_DRIVER),
        };
        Some((driver, warning))
    }

    pub(crate) fn protected_games_way(&self, applied: Option<&Modification>) -> Option<WayOut> {
        let is_possible = |m: &Modification| self.possible(&m.id).is_some();
        let driver = driver_for_secure_boot(self.catalogue, applied, is_possible)?;
        let add = vec![driver.id.clone()];
        let with = self.with_additions(&add)?;
        with.contains(&driver.id)
            .then_some(WayOut::ProtectedGames { add })
    }

    /// To sign this driver, which is applied, with the key that adding it would bring.
    fn driver_signing_way(&self, driver: &Modification) -> Option<WayOut> {
        let add = vec![driver.id.clone()];
        let with = self.with_additions(&add)?;
        let is_key = |m: &&Modification| driver.requires_if_secure_boot.contains(&m.id);
        with.modifications()
            .any(|m| is_key(&m))
            .then_some(WayOut::SignDriver { add })
    }

    /// To have this key accepted, if the user asks for it by name.
    fn key_way(&self, id: &str) -> Option<WayOut> {
        let key = self.possible(id).filter(|key| !key.needs_setup_mode)?;
        let add = vec![key.id.clone()];
        let with = self.with_additions(&add)?;
        with.contains(&key.id).then_some(WayOut::SignDriver { add })
    }

    /// To have them signed with the local key, once it is enrolled: it signs the driver
    /// "Performance" too, and only this one goes with them.
    fn signing_way(&self, selection: &Selection<'a>) -> Option<WayOut> {
        let key = self.possible(LOCAL_KEY_REQUEST)?;
        let mut keys = self.catalogue.modifications.iter();
        let has_personal_key =
            keys.any(|m| m.needs_setup_mode && self.analysis.state(m) == State::Done);
        if selection.contains(&key.id)
            || has_personal_key
            // That would cancel the removal of this key.
            || self.analysis.local_key() == LocalKey::Leaving
            || self.analysis.state(key) == State::Done
            || self.has_driver_for_secure_boot(selection)
        {
            return None;
        }
        let add = vec![key.id.clone()];
        let with = self.with_additions(&add)?;
        with.contains(&key.id)
            .then_some(WayOut::SignKernels { add })
    }

    fn has_driver_for_secure_boot(&self, selection: &Selection<'a>) -> bool {
        let mut modifications = self.catalogue.modifications.iter();
        modifications.any(|m| {
            m.is_driver_for_secure_boot() && (selection.contains(&m.id) || self.is_in_place(m))
        })
    }

    /// What the plan would come to if the user added these too: nothing if that is
    /// already so, or not possible.
    pub(crate) fn with_additions(&self, add: &[String]) -> Option<Selection<'a>> {
        let mut choices = self.choices.clone();
        if add.iter().all(|id| choices.added.contains(id)) {
            return None;
        }
        choices.added.extend_from_slice(add);
        let resolution = Resolution::new(self.catalogue, self.analysis, &choices);
        Some(resolution.preselect(resolution.follow_choices().ok()?).0)
    }
}
