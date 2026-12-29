//! Takes the decision: whether what is asked for is possible, then which driver and which kernel.
//! `decide/steps.rs` says what leads there, and `decide/kept.rs` what is already there.

mod kept;
mod steps;

use super::{
    Card, Contradiction, Decision, Driver, DriverWish, EacEntry, Facts, Firmware, GamesWish,
    InstalledCachyos, InstalledDriver, KernelRefusal, KernelWish, LocalKey, Module, Obstacle,
    Processor, Series, Signed, UniversalBlueKey, Variant, Wish,
};
use crate::Answer;
use Contradiction::NotPossibleHere;
use steps::Steps;

/// What this computer is to become, and how. The same request, once the steps are done and the
/// computer has restarted, leads to the same goal: it takes two restarts at most.
pub(crate) fn decide(facts: &Facts, wish: &Wish) -> Result<Decision, Contradiction> {
    let request = Request::new(facts, wish);
    request.is_possible()?;
    let driver = request.driver()?;
    let wanted_kernel = request.wanted_kernel(driver)?;
    if wish.local_key && is_protected(driver) {
        return Err(Contradiction::LocalKeyWithProtectedGames);
    }
    Steps::new(&request, driver, wanted_kernel).decision()
}

/// Whether what starts has to be signed. In Setup Mode too: Secure Boot comes back.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Signatures {
    Checked,
    NotChecked,
    Unknown,
}

/// The drivers that the cards take.
#[derive(Clone, Copy)]
enum Drivers {
    None,
    /// The first one comes unless the user names the other.
    Of(Series, Option<Series>),
    Unknown,
}

/// A MOK key that Easy Anti-Cheat refuses.
#[derive(Clone, Copy, PartialEq, Eq)]
enum UnknownKey {
    None,
    /// The local one, if the next start confirms it.
    Coming,
    /// Only the local one, or perhaps.
    Local,
    /// Another one, which stays.
    Other,
    Unknown,
}

/// Whether Secure Boot lets the CachyOS kernels that are there start, with their driver.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum KernelVerdict {
    Usable,
    /// They start, but another MOK key than the one of today signed them: no key signs their next
    /// version. What is in place stays, and nothing new relies on them.
    Working,
    Refused(KernelRefusal),
    Unknown,
}

/// The same as the computer is now, but with Secure Boot on. Nothing without a kernel of CachyOS.
pub(crate) fn kernel_once_on(facts: &Facts) -> Option<KernelVerdict> {
    let firmware = if facts.in_setup_mode() {
        facts.firmware
    } else {
        Firmware::On
    };
    let facts = Facts { firmware, ..*facts };
    let wish = Wish::default();
    let request = Request::new(&facts, &wish);
    match facts.cachyos {
        InstalledCachyos::None => None,
        InstalledCachyos::Unknown => Some(KernelVerdict::Unknown),
        InstalledCachyos::Ours { signed, .. } | InstalledCachyos::Other { signed } => {
            Some(request.verdict(signed, false))
        }
    }
}

/// What is asked for, with what follows from the facts alone.
struct Request<'a> {
    facts: &'a Facts,
    wish: &'a Wish,
    signatures: Signatures,
    drivers: Drivers,
    unknown_key: UnknownKey,
    /// The local key can be removed, or what may be this key.
    has_removable_key: bool,
    /// To play the protected games, with all that it takes.
    wants_games: bool,
    /// Their entry alone.
    wants_entry: bool,
    wants_cachyos: bool,
}

impl<'a> Request<'a> {
    fn new(facts: &'a Facts, wish: &'a Wish) -> Self {
        let keys = &facts.keys;
        let besides = |local: UnknownKey| match keys.other {
            Answer::Yes => UnknownKey::Other,
            Answer::No => local,
            Answer::Undetermined => UnknownKey::Unknown,
        };
        let (unknown_key, has_removable_key) = match keys.local {
            LocalKey::Absent => (besides(UnknownKey::None), false),
            LocalKey::Requested => (besides(UnknownKey::Coming), false),
            LocalKey::Enrolled | LocalKey::Replaced | LocalKey::Leaving => {
                (besides(UnknownKey::Local), true)
            }
            // Nothing tells whether it is the local one, but root does before it removes it.
            LocalKey::Unverified if keys.other == Answer::Undetermined => (UnknownKey::Local, true),
            LocalKey::Unverified => (besides(UnknownKey::Local), true),
            LocalKey::Unknown => (UnknownKey::Unknown, false),
        };
        Self {
            facts,
            wish,
            signatures: match facts.firmware {
                Firmware::On | Firmware::SetupMode { .. } => Signatures::Checked,
                Firmware::Bios | Firmware::NoSecureBoot | Firmware::Off => Signatures::NotChecked,
                Firmware::Unknown => Signatures::Unknown,
            },
            drivers: match facts.card {
                Card::NotNvidia | Card::TooOld => Drivers::None,
                Card::Nvidia(series) => Drivers::Of(series, None),
                Card::TwoSeries => Drivers::Of(Series::Current, Some(Series::Legacy580)),
                Card::Unlisted | Card::Unknown => Drivers::Unknown,
            },
            unknown_key,
            has_removable_key,
            wants_games: wish.protected_games == Some(GamesWish::Play),
            wants_entry: wish.protected_games == Some(GamesWish::Entry),
            wants_cachyos: wish.kernel.is_some_and(|kernel| match kernel {
                KernelWish::Cachyos | KernelWish::CachyosNextToFedora => true,
                KernelWish::Fedora | KernelWish::NoCachyos => false,
            }),
        }
    }

    /// What contradicts itself, or this computer, whatever is installed.
    fn is_possible(&self) -> Result<(), Contradiction> {
        let wished = self.wish.driver.and_then(|wish| match wish {
            DriverWish::Install(driver) => Some(driver),
            DriverWish::Unchanged => None,
        });
        let wants_games = self.wants_games || self.wants_entry;
        if wants_games && wished.is_some_and(is_built_here) {
            return Err(Contradiction::PerformanceWithProtectedGames);
        }
        if self.wants_cachyos && is_protected(wished) {
            return Err(Contradiction::CachyosWithProtectedDriver);
        }
        if self.wish.local_key {
            self.can_rely_on_local_key().map_err(NotPossibleHere)?;
            if wants_games {
                return Err(Contradiction::LocalKeyWithProtectedGames);
            }
        }
        if self.wants_games && !self.only_drops_key() {
            self.can_play().map_err(NotPossibleHere)?;
        }
        if self.wants_entry {
            self.can_have_entry(is_protected(wished))
                .map_err(NotPossibleHere)?;
        }
        if self.wants_cachyos && wants_games {
            let has_key = self.unknown_key != UnknownKey::None;
            let is_checked = self.signatures == Signatures::Checked;
            if has_key || is_checked && !self.has_wanted_cachyos_without_local_key() {
                return Err(Contradiction::LocalKeyWithProtectedGames);
            }
        }
        Ok(())
    }

    fn can_rely_on_local_key(&self) -> Result<(), Obstacle> {
        match self.signatures {
            Signatures::Checked => {}
            Signatures::NotChecked => return Err(Obstacle::NothingToSign),
            Signatures::Unknown => return Err(Obstacle::FirmwareUnknown),
        }
        match (self.drivers, self.facts.processor) {
            (Drivers::Of(..), _) | (_, Processor::V2 | Processor::V3) => Ok(()),
            (Drivers::None | Drivers::Unknown, Processor::BelowV2) => Err(Obstacle::NothingToSign),
            (Drivers::None | Drivers::Unknown, Processor::Unknown) => {
                Err(Obstacle::ProcessorUnknown)
            }
        }
    }

    /// `drops_key`: the driver that the user asks for brings the removal of the local key.
    fn can_have_entry(&self, drops_key: bool) -> Result<(), Obstacle> {
        self.can_play()?;
        match self.facts.eac_entry {
            EacEntry::Installed | EacEntry::Possible => {}
            EacEntry::NotPossible => return Err(Obstacle::NoTpmOrIommu),
            EacEntry::Unknown => return Err(Obstacle::TpmOrIommuUnknown),
        }
        let is_leaving = self.facts.keys.local == LocalKey::Leaving;
        if self.unknown_key != UnknownKey::None && !drops_key && !is_leaving {
            return Err(Obstacle::LocalKey);
        }
        let has_built_driver = match self.facts.driver {
            InstalledDriver::None => false,
            InstalledDriver::Ours { driver, .. } => is_built_here(driver),
            InstalledDriver::RpmFusion { .. } | InstalledDriver::Unknown => true,
        };
        if has_built_driver && !drops_key {
            return Err(Obstacle::DriverBuiltHere);
        }
        Ok(())
    }

    /// Another unknown key stays, so the games do not start, and a note says it: without an NVIDIA
    /// card, the local key goes all the same.
    fn only_drops_key(&self) -> bool {
        self.unknown_key == UnknownKey::Other
            && self.facts.keys.local != LocalKey::Unverified
            && !self.may_have_nvidia_card()
            && self.has_uefi().is_ok()
    }

    fn can_play(&self) -> Result<(), Obstacle> {
        self.has_uefi()?;
        self.has_no_other_key()
    }

    fn has_no_other_key(&self) -> Result<(), Obstacle> {
        match self.unknown_key {
            UnknownKey::None | UnknownKey::Coming | UnknownKey::Local => Ok(()),
            UnknownKey::Other => Err(Obstacle::OtherUnknownKey),
            UnknownKey::Unknown => Err(Obstacle::KeysUnknown),
        }
    }

    fn has_uefi(&self) -> Result<(), Obstacle> {
        match self.facts.firmware {
            Firmware::Bios => Err(Obstacle::NoUefi),
            Firmware::Unknown => Err(Obstacle::FirmwareUnknown),
            Firmware::NoSecureBoot | Firmware::Off | Firmware::On | Firmware::SetupMode { .. } => {
                Ok(())
            }
        }
    }

    fn can_install(&self, driver: Driver) -> Result<(), Obstacle> {
        match self.drivers {
            Drivers::None => return Err(Obstacle::NoSuchCard),
            Drivers::Unknown => return Err(Obstacle::CardUnknown),
            Drivers::Of(first, second) => {
                let series = series(driver);
                if first != series && second != Some(series) {
                    return Err(Obstacle::NoSuchCard);
                }
            }
        }
        if self.signatures == Signatures::Unknown {
            return Err(Obstacle::FirmwareUnknown);
        }
        if is_built_here(driver) {
            return Ok(());
        }
        self.can_play()
    }

    /// The one of Pixodrome that is there.
    fn installed_driver(&self) -> Option<Driver> {
        match self.facts.driver {
            InstalledDriver::Ours { driver, .. } => Some(driver),
            InstalledDriver::None
            | InstalledDriver::RpmFusion { .. }
            | InstalledDriver::Unknown => None,
        }
    }

    /// The driver of the goal. One that is there is only replaced if the user asks for it.
    fn driver(&self) -> Result<Option<Driver>, Contradiction> {
        let installed = self.installed_driver();
        match self.wish.driver {
            Some(DriverWish::Install(driver)) => {
                self.can_install(driver).map_err(NotPossibleHere)?;
                return Ok(Some(driver));
            }
            Some(DriverWish::Unchanged) if self.wants_games => {
                let is_enough = match self.facts.driver {
                    InstalledDriver::None => !self.needs_driver_for_games(),
                    InstalledDriver::Ours { driver, .. } => !is_built_here(driver),
                    InstalledDriver::RpmFusion { .. } | InstalledDriver::Unknown => false,
                };
                return if is_enough {
                    Ok(installed)
                } else {
                    Err(Contradiction::ProtectedGamesNeedTheirDriver)
                };
            }
            Some(DriverWish::Unchanged) => return Ok(installed),
            None => {}
        }
        if self.wants_games {
            return self.driver_for_games().map_err(NotPossibleHere);
        }
        match self.facts.driver {
            InstalledDriver::None => Ok(self.driver_by_itself()),
            InstalledDriver::Ours { .. }
            | InstalledDriver::RpmFusion { .. }
            | InstalledDriver::Unknown => Ok(installed),
        }
    }

    fn has_local_key_against_games(&self) -> bool {
        self.has_removable_key || self.facts.keys.local == LocalKey::Requested
    }

    /// The local key only leaves next to the driver that does without it.
    fn needs_driver_for_games(&self) -> bool {
        self.may_have_nvidia_card() && self.has_local_key_against_games()
    }

    fn driver_for_games(&self) -> Result<Option<Driver>, Obstacle> {
        let installed = self.installed_driver();
        let first = match self.drivers {
            Drivers::Of(first, _) => first,
            Drivers::None | Drivers::Unknown => {
                let is_none_built_here = match self.facts.driver {
                    InstalledDriver::None => true,
                    InstalledDriver::Ours { driver, .. } => !is_built_here(driver),
                    InstalledDriver::RpmFusion { .. } | InstalledDriver::Unknown => false,
                };
                return if is_none_built_here && !self.needs_driver_for_games() {
                    Ok(installed)
                } else if self.may_have_nvidia_card() {
                    Err(Obstacle::CardUnknown)
                } else {
                    Err(Obstacle::NoSuchCard)
                };
            }
        };
        // With two cards, the one that has a driver.
        let driver = Driver::Protected(installed.map_or(first, series));
        self.can_install(driver)?;
        Ok(Some(driver))
    }

    /// Without any, nor a wish about it. Never one that Secure Boot would refuse, nor a key.
    fn driver_by_itself(&self) -> Option<Driver> {
        let Drivers::Of(first, _) = self.drivers else {
            return None;
        };
        // Neither driver goes with both.
        if self.wants_entry && self.wants_cachyos {
            return None;
        }
        // They bring the local key, which signs this driver too.
        if self.wants_cachyos || self.wish.local_key {
            return Some(Driver::Performance(first));
        }
        match (self.signatures, self.unknown_key) {
            (Signatures::NotChecked, _) if self.wants_entry => Some(Driver::Protected(first)),
            (Signatures::NotChecked, _) => Some(Driver::Performance(first)),
            // Without its key, Secure Boot would refuse the only driver that comes by itself.
            (Signatures::Checked, _)
                if self.wish.refused.universal_blue_key && self.lacks_universal_blue_key() =>
            {
                None
            }
            (Signatures::Checked, UnknownKey::None) => Some(Driver::Protected(first)),
            (Signatures::Checked, UnknownKey::Local)
                if self.facts.keys.local == LocalKey::Leaving =>
            {
                Some(Driver::Protected(first))
            }
            (
                Signatures::Checked,
                UnknownKey::Coming | UnknownKey::Local | UnknownKey::Other | UnknownKey::Unknown,
            )
            | (Signatures::Unknown, _) => None,
        }
    }

    /// Neither there nor on its way.
    fn lacks_universal_blue_key(&self) -> bool {
        match self.facts.keys.universal_blue {
            UniversalBlueKey::Absent | UniversalBlueKey::Unknown => true,
            UniversalBlueKey::Requested | UniversalBlueKey::Enrolled => false,
        }
    }

    /// The CachyOS kernel for this computer, if it is asked for.
    fn wanted_kernel(&self, driver: Option<Driver>) -> Result<Option<Variant>, Contradiction> {
        if !self.wants_cachyos {
            return Ok(None);
        }
        if self.signatures == Signatures::Unknown {
            return Err(NotPossibleHere(Obstacle::FirmwareUnknown));
        }
        let variant = self.variant().map_err(NotPossibleHere)?;
        if is_protected(driver) {
            return Err(if self.wants_games {
                Contradiction::CachyosWithProtectedDriver
            } else {
                Contradiction::CachyosNeedsPerformance
            });
        }
        Ok(Some(variant))
    }

    /// The kernel for this computer is there, and starts thanks to the personal key.
    fn has_wanted_cachyos_without_local_key(&self) -> bool {
        match self.facts.cachyos {
            InstalledCachyos::Ours { variant, signed } => {
                signed == Signed::PersonalKey
                    && self.variant() == Ok(variant)
                    && self.verdict(signed, false) == KernelVerdict::Usable
            }
            InstalledCachyos::None | InstalledCachyos::Other { .. } | InstalledCachyos::Unknown => {
                false
            }
        }
    }

    fn variant(&self) -> Result<Variant, Obstacle> {
        match (self.facts.processor, self.facts.card) {
            (_, Card::Unlisted | Card::Unknown) => Err(Obstacle::CardUnknown),
            (Processor::BelowV2, _) => Err(Obstacle::ProcessorTooOld),
            (Processor::Unknown, _) => Err(Obstacle::ProcessorUnknown),
            // The 580 driver is not built for the other ones.
            (Processor::V2, _)
            | (Processor::V3, Card::Nvidia(Series::Legacy580) | Card::TwoSeries) => {
                Ok(Variant::Lts)
            }
            (Processor::V3, Card::Nvidia(Series::Current)) => Ok(Variant::Gcc),
            (Processor::V3, Card::NotNvidia | Card::TooOld) => Ok(Variant::Lto),
        }
    }

    /// One whose driver is in no list counts.
    fn may_have_nvidia_card(&self) -> bool {
        match self.drivers {
            Drivers::None => false,
            Drivers::Of(..) | Drivers::Unknown => true,
        }
    }

    fn installed_module(&self) -> Option<Module> {
        match self.facts.driver {
            InstalledDriver::Ours { module, .. } | InstalledDriver::RpmFusion { module } => {
                Some(module)
            }
            InstalledDriver::None | InstalledDriver::Unknown => None,
        }
    }

    /// Whether the factory keys leave the personal key where it is.
    fn has_personal_key(&self) -> bool {
        self.facts.keys.personal == Answer::Yes && !self.facts.in_setup_mode()
    }

    /// Whether the personal key signed this driver, which is there: it does without the local one.
    fn is_signed_by_personal_key(&self, driver: Driver) -> bool {
        let is_accepted = self.installed_module().is_some_and(|module| match module {
            Module::Accepted | Module::RefusedByThisKernel => true,
            Module::Refused | Module::NotYetUsed | Module::Missing | Module::Unknown => false,
        });
        self.installed_driver() == Some(driver) && is_accepted && self.has_personal_key()
    }

    /// Whether Secure Boot is known to have no key that could have signed this driver.
    fn lacks_every_key(&self, driver: Driver) -> bool {
        let keys = &self.facts.keys;
        if !is_built_here(driver) {
            return match keys.universal_blue {
                UniversalBlueKey::Absent | UniversalBlueKey::Requested => true,
                UniversalBlueKey::Enrolled | UniversalBlueKey::Unknown => false,
            };
        }
        let lacks_local_key = match keys.local {
            LocalKey::Absent | LocalKey::Requested => true,
            // Also with the one of before, which could have signed it.
            LocalKey::Enrolled
            | LocalKey::Replaced
            | LocalKey::Leaving
            | LocalKey::Unverified
            | LocalKey::Unknown => false,
        };
        lacks_local_key && keys.personal == Answer::No
    }

    /// Whether the driver that is there works, or perhaps: missing the MOK screen would lose it.
    fn has_driver_to_lose(&self) -> bool {
        let module = match self.facts.driver {
            InstalledDriver::None => return false,
            InstalledDriver::Unknown => return true,
            InstalledDriver::Ours { module, .. } | InstalledDriver::RpmFusion { module } => module,
        };
        match module {
            Module::Accepted
            | Module::RefusedByThisKernel
            | Module::NotYetUsed
            | Module::Unknown => true,
            // Refused as soon as its key is to leave, which the MOK screen can still cancel.
            Module::Refused => self.facts.keys.local == LocalKey::Leaving,
            Module::Missing => false,
        }
    }

    /// What signed the CachyOS kernels that are known to be there.
    fn signed(&self) -> Option<Signed> {
        match self.facts.cachyos {
            InstalledCachyos::Ours { signed, .. } | InstalledCachyos::Other { signed } => {
                Some(signed)
            }
            InstalledCachyos::None | InstalledCachyos::Unknown => None,
        }
    }

    /// The key that `akmods` had before also signed the driver that is there. Another one did not.
    fn verdict_of_other_mok_key(&self, leaves: bool, has_modules: bool) -> KernelVerdict {
        match (self.facts.keys.local, self.facts.keys.other) {
            _ if leaves => KernelVerdict::Refused(KernelRefusal::LosesKey),
            (LocalKey::Leaving, Answer::No) => KernelVerdict::Refused(KernelRefusal::LosesKey),
            (LocalKey::Absent, Answer::No) => KernelVerdict::Refused(KernelRefusal::NotSigned),
            (LocalKey::Absent | LocalKey::Leaving, Answer::Yes | Answer::Undetermined)
                if has_modules =>
            {
                KernelVerdict::Refused(KernelRefusal::RefusesDriver)
            }
            (
                LocalKey::Absent
                | LocalKey::Requested
                | LocalKey::Enrolled
                | LocalKey::Replaced
                | LocalKey::Leaving
                | LocalKey::Unverified
                | LocalKey::Unknown,
                _,
            ) => KernelVerdict::Working,
        }
    }

    /// `leaves`: the next start removes the local key.
    fn verdict(&self, signed: Signed, leaves: bool) -> KernelVerdict {
        match self.signatures {
            Signatures::NotChecked => return KernelVerdict::Usable,
            Signatures::Unknown => return KernelVerdict::Unknown,
            Signatures::Checked => {}
        }
        // Next to an NVIDIA driver, whatever the card is.
        let has_modules = self.may_have_nvidia_card() || self.facts.driver != InstalledDriver::None;
        match signed {
            Signed::LocalKey if leaves => KernelVerdict::Refused(KernelRefusal::LosesKey),
            Signed::LocalKey => match self.facts.keys.local {
                LocalKey::Enrolled => KernelVerdict::Usable,
                LocalKey::Leaving => KernelVerdict::Refused(KernelRefusal::LosesKey),
                LocalKey::Absent
                | LocalKey::Requested
                | LocalKey::Replaced
                | LocalKey::Unverified
                | LocalKey::Unknown => KernelVerdict::Refused(KernelRefusal::NotSigned),
            },
            Signed::OtherMokKey => self.verdict_of_other_mok_key(leaves, has_modules),
            Signed::No if leaves || self.facts.keys.local == LocalKey::Leaving => {
                KernelVerdict::Refused(KernelRefusal::LosesKey)
            }
            Signed::No => KernelVerdict::Refused(KernelRefusal::NotSigned),
            Signed::PersonalKey
                if self.facts.keys.personal == Answer::No || self.facts.in_setup_mode() =>
            {
                KernelVerdict::Refused(KernelRefusal::NotSigned)
            }
            Signed::PersonalKey if has_modules => {
                KernelVerdict::Refused(KernelRefusal::RefusesDriver)
            }
            // Perhaps the firmware no longer has it.
            Signed::PersonalKey if !self.has_personal_key() => KernelVerdict::Unknown,
            Signed::PersonalKey => KernelVerdict::Usable,
            Signed::Unknown if has_modules || self.facts.in_setup_mode() => {
                KernelVerdict::Refused(KernelRefusal::Unknown)
            }
            Signed::Unknown => KernelVerdict::Unknown,
        }
    }

    fn is_card_known(&self) -> bool {
        match self.drivers {
            Drivers::None | Drivers::Of(..) => true,
            Drivers::Unknown => false,
        }
    }
}

fn series(driver: Driver) -> Series {
    match driver {
        Driver::Protected(series) | Driver::Performance(series) => series,
    }
}

fn is_built_here(driver: Driver) -> bool {
    match driver {
        Driver::Protected(_) => false,
        Driver::Performance(_) => true,
    }
}

fn is_protected(driver: Option<Driver>) -> bool {
    driver.is_some_and(|driver| !is_built_here(driver))
}
