//! Secure Boot is on, and refuses a kernel that is installed: the user turned it on without
//! Pixodrome. The plan brings the kernel of Fedora back by default, and says what else
//! can be done. See docs/adr/0008.

use crate::resolution::{NVIDIA_DRIVERS, Resolution, Selection};
use crate::secure_boot::{
    driver_for_secure_boot, refused_kernels, way_back_to_fedora, will_be_signed,
};
use crate::{Detection, FedoraDefault, Modification, State, Warning, WayOut};

impl<'a> Resolution<'a, '_> {
    /// The installed kernels that Secure Boot refuses now, and still will once this
    /// selection is applied. Never on a guess.
    pub(crate) fn kernels_left_refused(&self, selection: &Selection<'a>) -> Vec<String> {
        if !self.are_detected(&[Detection::SecureBoot]) {
            return Vec::new();
        }
        let mut kernels = refused_kernels(self.catalogue, self.analysis);
        kernels.retain(|kernel| {
            !will_be_signed(kernel, self.catalogue, self.analysis, |m| {
                selection.contains(&m.id) || self.analysis.state(m) == State::Done
            })
        });
        kernels
    }

    /// What brings the kernel of Fedora back by default. It comes once the selection is
    /// settled, and takes the place of what it undoes: that would make a kernel that is
    /// not signed yet the default one.
    pub(crate) fn repair(
        &self,
        refused_kernels: &[String],
        selection: &Selection<'a>,
    ) -> Option<&'a Modification> {
        let repair = way_back_to_fedora(self.catalogue)?;
        (!refused_kernels.is_empty()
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
        kernels: Vec<String>,
        selection: &Selection<'a>,
    ) -> Option<Warning> {
        if kernels.is_empty() {
            return None;
        }
        let fedora_default = match way_back_to_fedora(self.catalogue) {
            Some(repair) if self.analysis.state(repair) == State::Done => FedoraDefault::Done,
            Some(repair) if selection.contains(&repair.id) => FedoraDefault::ToRun,
            _ => FedoraDefault::LeftOut,
        };
        let ways = self.ways_out(&kernels, selection);
        Some(Warning::RefusedKernels {
            kernels,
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
        let is_signed = |kernel| {
            will_be_signed(kernel, self.catalogue, self.analysis, |m| {
                with.contains(&m.id)
            })
        };
        kernels
            .iter()
            .any(is_signed)
            .then_some(WayOut::SignKernels { add, risky })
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
