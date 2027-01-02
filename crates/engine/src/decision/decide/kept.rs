//! What is already there and that a goal is made of: the plan shows it as done, and its entry in the
//! catalogue says whether an update is left to run.

use super::steps::Steps;
use super::{KernelVerdict, UnknownKey, is_protected};
use crate::decision::{
    Driver, EacEntry, GamesWish, InstalledCachyos, KernelWish, LocalKey, Module, Signed, Startup,
    Step, UniversalBlueKey,
};

impl Steps<'_> {
    /// In the order of application, without what this pass does anyway.
    pub(super) fn kept(&self, goal: Startup) -> Vec<Step> {
        let has_driver = self.keeps_driver();
        let kernel = self.kept_kernel();
        let mut kept = Vec::new();
        let mut keep = |is_so: bool, step: Step| {
            let is_refused = self.request.wish.refused.has(step);
            if is_so && !is_refused && !self.now.contains(&step) {
                kept.push(step);
            }
        };
        let keys = &self.request.facts.keys;
        keep(
            self.is_checked()
                && is_protected(self.driver)
                && self.is_free_for_games()
                && keys.universal_blue == UniversalBlueKey::Enrolled,
            Step::EnrolUniversalBlueKey,
        );
        let relies_on_local_key = self.request.wish.local_key
            || self.driver.is_some_and(Driver::is_built_here)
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
        let mut steps = self.now.iter().chain(&self.later);
        let brings_kernel = steps.any(|step| step.installs_cachyos());
        keep(
            starts_cachyos && (kernel.is_some() || brings_kernel),
            Step::CachyosByDefault,
        );
        keep(self.keeps_entry(), Step::AddEacEntry);
        kept
    }

    /// The one of the goal, with a key that Secure Boot has, or that this pass asks for.
    pub(super) fn keeps_driver(&self) -> bool {
        let Some(driver) = self.driver else {
            return false;
        };
        if !self.is_driver_there(driver) {
            return false;
        }
        let keys = &self.request.facts.keys;
        match driver {
            Driver::Protected(_) if !self.is_free_for_games() => false,
            _ if !self.is_checked() => true,
            Driver::Protected(_) => {
                keys.universal_blue == UniversalBlueKey::Enrolled
                    || self.now.contains(&Step::EnrolUniversalBlueKey)
            }
            // Its update signs it anew: the one that works waits for the key.
            Driver::Performance(_) => {
                keys.local == LocalKey::Enrolled
                    || self.now.contains(&Step::EnrolLocalKey)
                        && keys.local != LocalKey::Leaving
                        && self.request.installed_module() == Some(Module::Refused)
            }
        }
    }

    /// It works, or is to complete. Without its module, nothing of it is left to do but its repair, if
    /// this pass has one. The signed one is whole all the same: only its own kernel has its module.
    pub(super) fn is_driver_there(&self, driver: Driver) -> bool {
        self.request.installed_driver() == Some(driver)
            && (is_protected(Some(driver)) || !self.is_repair())
            && !self.request.wish.refused.installed_driver
    }

    /// The same driver, but perhaps with this key, or with another one that Secure Boot has. Or this
    /// key comes, and will sign it anew.
    pub(super) fn keeps_driver_as_is(&self) -> bool {
        self.driver.is_some_and(|driver| {
            driver.is_built_here()
                && self.is_driver_there(driver)
                && !self.keeps_driver()
                && self.request.installed_module() != Some(Module::Refused)
                && (self.relies_on_local_key || !self.request.lacks_every_key(driver))
        })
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
        let is_usable = [KernelVerdict::Usable, KernelVerdict::Working]
            .map(Some)
            .contains(&self.verdict())
            || self.now.contains(&Step::EnrolLocalKey) && !self.drops_local_key;
        // Next to the kernel of Fedora, the user can have one that does not start: a warning says so.
        let is_asked = self.wanted_kernel == Some(variant);
        let is_kept = (is_usable || is_asked)
            && self.request.variant() == Ok(variant)
            && self.request.wish.kernel != Some(KernelWish::NoCachyos)
            && !is_protected(self.driver);
        is_kept.then_some(Step::InstallCachyos(variant))
    }

    fn is_signature_kept(&self) -> bool {
        self.request.signed() == Some(Signed::LocalKey)
            && self.has_local_key()
            && !self.drops_local_key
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
            && self.request.can_have_secure_boot().is_ok()
    }
}
