//! Secure Boot is on, and an installed kernel cannot be used with it: often, the user turned
//! it on without Pixodrome. The plan brings the kernel of Fedora back by default, and says what else
//! can be done. The same for a driver of the NVIDIA card that it refuses. See docs/adr/0008.

use crate::driver_module::DriverSignature;
use crate::local_key_first::NextPass;
use crate::resolution::{NVIDIA_DRIVERS, Resolution, Selection};
use crate::secure_boot::{
    KernelVerdict, RefusedKernels, driver_for_secure_boot, kernel_verdict, refused_kernels_after,
    way_back_to_fedora,
};
use crate::states::Signer;
use crate::{
    Detection, FedoraDefault, KernelRefusal, LocalKey, Modification, REBUILD_DRIVER, State,
    Warning, WayOut,
};

impl<'a> Resolution<'a, '_> {
    /// The installed kernels that cannot be used with Secure Boot, which is on, even once this
    /// selection is applied.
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
        let ways = self.ways_out(&refused.kernels, selection);
        Some(Warning::RefusedKernels {
            refused,
            fedora_default,
            ways,
        })
    }

    /// The driver for the NVIDIA card comes first: it decides what is displayed.
    fn ways_out(&self, kernels: &[String], selection: &Selection<'a>) -> Vec<WayOut> {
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
        if is_settled || !is_there {
            ways.push(WayOut::StayOnFedora);
        } else {
            ways.extend(applied.and_then(|driver| self.driver_signing_way(driver)));
        }
        ways.extend(self.signing_way(kernels));
        ways.push(WayOut::TurnSecureBootOff);
        ways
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
            DriverSignature::Refused => true,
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

        let keys = applied.map_or(&[][..], |driver| &driver.requires_if_secure_boot);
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
        let planned_key = keys.iter().chain(new_keys).find(is_planned);
        let planned_key = planned_key.or(next_key.map(|next| &next.key.id)).cloned();
        let has_key = keys.iter().any(|id| state(id) == Some(State::Done));
        let mut ways = Vec::new();
        if !applied.is_some_and(Modification::is_driver_for_secure_boot)
            && !selection
                .modifications()
                .any(|m| m.is_driver_for_secure_boot())
        {
            ways.extend(self.protected_games_way(applied));
        }
        if planned_key.is_none() && !has_key && replacement.is_none() {
            let by_itself = applied.and_then(|driver| self.driver_signing_way(driver));
            if matches!(&by_itself, Some(WayOut::SignDriver { setup_mode, .. }) if *setup_mode) {
                ways.extend(keys.iter().find_map(|key| self.key_way(key)));
            }
            ways.extend(by_itself);
        }
        // Of no use as long as the present key is known not to be enrolled.
        if signer == Some(Signer::Another)
            && replacement.is_none()
            && (has_key || self.analysis.local_key() == LocalKey::Unverified)
        {
            ways.push(WayOut::RebuildDriver {
                command: REBUILD_DRIVER,
            });
        }
        ways.push(WayOut::TurnSecureBootOff);
        let warning = Warning::NvidiaKeyMissing {
            driver: driver.clone(),
            keys: keys.to_vec(),
            planned_key,
            replaced_by: replacement.map(|m| m.id.clone()),
            ways,
        };
        Some((driver, warning))
    }

    fn protected_games_way(&self, applied: Option<&Modification>) -> Option<WayOut> {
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
        let key = with.modifications().find(|m| is_key(m))?;
        Some(WayOut::SignDriver {
            add,
            setup_mode: key.needs_setup_mode,
        })
    }

    /// To have this key accepted without the Setup Mode, if the user asks for it by name.
    fn key_way(&self, id: &str) -> Option<WayOut> {
        let key = self.possible(id).filter(|key| !key.needs_setup_mode)?;
        let add = vec![key.id.clone()];
        let with = self.with_additions(&add)?;
        with.contains(&key.id).then_some(WayOut::SignDriver {
            add,
            setup_mode: false,
        })
    }

    /// To sign those of these kernels that can be, through the Setup Mode.
    fn signing_way(&self, kernels: &[String]) -> Option<WayOut> {
        let modifications = self.catalogue.modifications.iter();
        let key = modifications.clone().find(|m| m.needs_setup_mode)?;
        if self.analysis.state(key) == State::Done {
            return None;
        }
        let mut add: Vec<_> = kernels.to_vec();
        add.retain(|kernel| self.possible(kernel).is_some());
        if add.is_empty() {
            // A leftover is signed with the kernels of the catalogue.
            let mut kernels = self.catalogue.modifications.iter();
            let kernel = kernels.find(|m| m.unsigned_kernel && self.possible(&m.id).is_some());
            add.extend(kernel.map(|kernel| kernel.id.clone()));
        }
        let risky = self.analysis.is_setup_mode_risky();
        if risky {
            add.insert(0, key.id.clone());
        }
        let with = self.with_additions(&add)?;
        let verdict = kernel_verdict(self.catalogue, self.analysis, |m| with.contains(&m.id));
        (verdict == KernelVerdict::Usable).then_some(WayOut::SignKernels { add, risky })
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
