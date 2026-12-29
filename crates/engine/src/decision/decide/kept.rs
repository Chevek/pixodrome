//! What is already there and that a goal is made of: the plan shows it as done, and its entry in the
//! catalogue says whether an update is left to run.

use super::steps::Steps;
use super::{UnknownKey, Verdict, is_built_here, is_protected};
use crate::decision::{
    Driver, EacEntry, GamesWish, InstalledCachyos, KernelWish, LocalKey, Signed, Startup, Step,
    UniversalBlueKey,
};

impl Steps<'_> {
    /// In the order of application, without what this pass does anyway.
    pub(super) fn kept(&self, goal: Startup) -> Vec<Step> {
        let has_driver = self.keeps_driver();
        let kernel = self.kept_kernel();
        let mut kept = Vec::new();
        let mut keep = |is_so: bool, step: Step| {
            if is_so && !self.now.contains(&step) {
                kept.push(step);
            }
        };
        let keys = &self.request.facts.keys;
        keep(
            self.is_checked()
                && is_protected(self.driver)
                && keys.universal_blue == UniversalBlueKey::Enrolled,
            Step::EnrolUniversalBlueKey,
        );
        let relies_on_local_key = self.request.wish.local_key
            || self.driver.is_some_and(is_built_here)
            || self.wanted_kernel.is_some()
            || kernel.is_some();
        keep(
            self.is_checked()
                && keys.local == LocalKey::Enrolled
                && !self.drops_local_key
                && relies_on_local_key,
            Step::EnrolLocalKey,
        );
        if let Some(driver) = self.driver {
            keep(has_driver, Step::InstallDriver(driver));
        }
        let needs_fedora =
            self.wants_fedora() || self.removes_key_now() || self.is_kernel_refused();
        keep(
            self.is_fedora_by_default() && needs_fedora,
            Step::FedoraByDefault,
        );
        keep(self.is_signature_kept(), Step::SignCachyos);
        if let Some(kernel) = kernel {
            keep(true, kernel);
        }
        let starts_cachyos = match goal {
            Startup::Cachyos { .. } => self.is_cachyos_by_default() && !self.gives_way(),
            Startup::Fedora { .. } => false,
        };
        let is_wanted = !self.request.wish.refused.cachyos_by_default;
        keep(
            starts_cachyos && kernel.is_some() && is_wanted,
            Step::CachyosByDefault,
        );
        keep(self.keeps_entry(), Step::AddEacEntry);
        kept
    }

    /// The one of the goal, with a key that Secure Boot has, or that this pass asks for.
    fn keeps_driver(&self) -> bool {
        let Some(driver) = self.driver else {
            return false;
        };
        if self.request.installed_driver() != Some(driver) {
            return false;
        }
        let keys = &self.request.facts.keys;
        match driver {
            _ if !self.is_checked() => true,
            Driver::Protected(_) => {
                keys.universal_blue == UniversalBlueKey::Enrolled
                    || self.now.contains(&Step::EnrolUniversalBlueKey)
            }
            Driver::Performance(_) => {
                keys.local == LocalKey::Enrolled
                    || self.now.contains(&Step::EnrolLocalKey)
                    || self.request.is_signed_by_personal_key(driver)
            }
        }
    }

    /// The one for this computer, unless it is of no use there: refused, or next to the driver that
    /// is only for a kernel of Fedora.
    fn kept_kernel(&self) -> Option<Step> {
        let variant = match self.request.facts.cachyos {
            InstalledCachyos::Ours { variant, .. } => variant,
            InstalledCachyos::None | InstalledCachyos::Other { .. } | InstalledCachyos::Unknown => {
                return None;
            }
        };
        let is_usable = self.verdict() == Some(Verdict::Usable)
            || self.now.contains(&Step::EnrolLocalKey) && !self.drops_local_key;
        let is_kept = is_usable
            && self.request.variant() == Ok(variant)
            && self.request.wish.kernel != Some(KernelWish::NoCachyos)
            && !is_protected(self.driver);
        is_kept.then_some(Step::InstallCachyos(variant))
    }

    fn is_signature_kept(&self) -> bool {
        self.request.signed() == Some(Signed::LocalKey)
            && self.has_local_key()
            && !self.drops_local_key
            && !self.request.wish.refused.signing
    }

    fn is_kernel_refused(&self) -> bool {
        self.verdict().is_some_and(super::steps::is_refused)
    }

    /// Next to what the protected games accept.
    fn keeps_entry(&self) -> bool {
        self.request.facts.eac_entry == EacEntry::Installed
            && self.request.unknown_key == UnknownKey::None
            && self.has_driver_for_games()
            && !self.relies_on_local_key
            && self.request.wish.protected_games != Some(GamesWish::NoEntry)
            && self.request.has_uefi().is_ok()
    }
}
