//! Takes the decision: whether what is asked for is possible, then which driver and which kernel.
//! `decide/steps.rs` says what leads there.

mod steps;

use super::{
    Card, Contradiction, Decision, Driver, DriverWish, Facts, Firmware, InstalledCachyos,
    InstalledDriver, KernelRefusal, KernelWish, LocalKey, Module, Obstacle, Processor, Series,
    Signed, Variant, Wish,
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
    Ok(Steps::new(&request, driver, wanted_kernel).decision())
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
#[derive(Clone, Copy, PartialEq, Eq)]
enum Verdict {
    Usable,
    Refused(KernelRefusal),
    Unknown,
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
    wants_games: bool,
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
            LocalKey::Absent | LocalKey::OnlyInDb => (besides(UnknownKey::None), false),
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
            wants_games: wish.protected_games == Some(true),
            wants_cachyos: wish.kernel == Some(KernelWish::Cachyos),
        }
    }

    /// What contradicts itself, or this computer, whatever is installed.
    fn is_possible(&self) -> Result<(), Contradiction> {
        let wished = self.wish.driver.and_then(|wish| match wish {
            DriverWish::Install(driver) => Some(driver),
            DriverWish::Unchanged => None,
        });
        if self.wants_games && wished.is_some_and(is_built_here) {
            return Err(Contradiction::PerformanceWithProtectedGames);
        }
        if self.wants_cachyos && is_protected(wished) {
            return Err(Contradiction::CachyosWithProtectedDriver);
        }
        if self.wish.local_key {
            self.can_rely_on_local_key().map_err(NotPossibleHere)?;
            if self.wants_games {
                return Err(Contradiction::LocalKeyWithProtectedGames);
            }
        }
        if self.wants_games {
            self.can_play().map_err(NotPossibleHere)?;
        }
        if self.wants_cachyos && self.wants_games {
            let has_key = self.unknown_key != UnknownKey::None;
            if has_key || self.signatures == Signatures::Checked {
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
                let is_there =
                    installed == Some(driver) && self.installed_module() != Some(Module::Missing);
                let is_possible = if is_there && is_built_here(driver) {
                    Ok(())
                } else if is_there {
                    self.can_play()
                } else {
                    self.can_install(driver)
                };
                is_possible.map_err(NotPossibleHere)?;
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
        self.has_removable_key || self.unknown_key == UnknownKey::Coming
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
        // They bring the local key, which signs this driver too.
        if self.wants_cachyos || self.wish.local_key {
            return Some(Driver::Performance(first));
        }
        match (self.signatures, self.unknown_key) {
            (Signatures::NotChecked, _) => Some(Driver::Performance(first)),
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
        let is_erased = match self.facts.firmware {
            Firmware::SetupMode { .. } => true,
            Firmware::Bios
            | Firmware::NoSecureBoot
            | Firmware::Off
            | Firmware::On
            | Firmware::Unknown => false,
        };
        self.facts.keys.personal == Answer::Yes && !is_erased
    }

    /// Whether the personal key signed this driver, which is there: it does without the local one.
    fn is_signed_by_personal_key(&self, driver: Driver) -> bool {
        let is_accepted = self.installed_module().is_some_and(|module| match module {
            Module::Accepted | Module::RefusedByThisKernel => true,
            Module::Refused | Module::NotYetUsed | Module::Missing | Module::Unknown => false,
        });
        self.installed_driver() == Some(driver) && is_accepted && self.has_personal_key()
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

    /// `leaves`: the next start removes the local key.
    fn verdict(&self, signed: Signed, leaves: bool) -> Verdict {
        match self.signatures {
            Signatures::NotChecked => return Verdict::Usable,
            Signatures::Unknown => return Verdict::Unknown,
            Signatures::Checked => {}
        }
        // Next to an NVIDIA driver, whatever the card is.
        let has_modules = self.may_have_nvidia_card() || self.facts.driver != InstalledDriver::None;
        match signed {
            Signed::LocalKey if leaves => Verdict::Refused(KernelRefusal::LosesKey),
            Signed::LocalKey => match self.facts.keys.local {
                LocalKey::Enrolled => Verdict::Usable,
                LocalKey::Leaving => Verdict::Refused(KernelRefusal::LosesKey),
                LocalKey::Absent
                | LocalKey::OnlyInDb
                | LocalKey::Requested
                | LocalKey::Replaced
                | LocalKey::Unverified
                | LocalKey::Unknown => Verdict::Refused(KernelRefusal::NotSigned),
            },
            Signed::No => Verdict::Refused(KernelRefusal::NotSigned),
            Signed::PersonalKey if !self.has_personal_key() => {
                Verdict::Refused(KernelRefusal::NotSigned)
            }
            Signed::PersonalKey if has_modules => Verdict::Refused(KernelRefusal::RefusesDriver),
            Signed::PersonalKey => Verdict::Usable,
            Signed::Unknown if has_modules || self.in_setup_mode() => {
                Verdict::Refused(KernelRefusal::Unknown)
            }
            Signed::Unknown => Verdict::Unknown,
        }
    }

    fn in_setup_mode(&self) -> bool {
        match self.facts.firmware {
            Firmware::SetupMode { .. } => true,
            Firmware::Bios
            | Firmware::NoSecureBoot
            | Firmware::Off
            | Firmware::On
            | Firmware::Unknown => false,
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
