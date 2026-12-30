//! Judges a list of steps for the root helper, which does not know what was asked and trusts
//! nobody. It only says whether the list is safe here, not whether it is useful. It shares nothing
//! with the function that takes the decision, on purpose: a rule that one gets wrong, the other
//! still has right.

use super::{
    Card, DefaultKernel, Driver, EacEntry, Facts, Firmware, Found, InstalledCachyos,
    InstalledDriver, LocalKey, Module, Processor, Refusal, Series, Signed, Step, Unfit,
    UniversalBlueKey, Variant,
};
use crate::{Answer, Detection};

const LOCAL_KEY: &[Step] = &[Step::EnrolLocalKey];
const UNIVERSAL_BLUE_KEY: &[Step] = &[Step::EnrolUniversalBlueKey];
const LOCAL_KEY_REMOVAL: &[Step] = &[Step::RemoveLocalKey];
const FEDORA_BY_DEFAULT: &[Step] = &[Step::FedoraByDefault];
const CACHYOS: &[Step] = &[
    Step::InstallCachyos(Variant::Lto),
    Step::InstallCachyos(Variant::Gcc),
    Step::InstallCachyos(Variant::Lts),
];
const SIGNATURE: &[Step] = &[Step::SignCachyos];
const PROTECTED_DRIVERS: &[Step] = &[
    Step::InstallDriver(Driver::Protected(Series::Current)),
    Step::InstallDriver(Driver::Protected(Series::Legacy580)),
];

/// Goes through the list in order: each step only counts on what is there and what came before.
pub(crate) fn check(facts: &Facts, steps: &[Step]) -> Result<(), Refusal> {
    let mut machine = Machine::new(facts, steps);
    for (index, step) in steps.iter().enumerate() {
        if steps[..index].contains(step) {
            return Err(Refusal::Twice(*step));
        }
        machine.accept(*step)?;
    }
    Ok(())
}

/// The driver once the steps so far are applied.
#[derive(Clone, Copy)]
enum Display {
    Free,
    Ours(Driver),
    /// The one of RPM Fusion, built here.
    Other,
    Unknown,
}

/// The computer as the steps so far leave it, before it restarts.
struct Machine<'a> {
    facts: &'a Facts,
    steps: &'a [Step],
    /// `None` if the firmware does not say.
    secure_boot: Option<bool>,
    display: Display,
    /// This list installs one.
    has_new_driver: bool,
    asks_universal_blue: bool,
    asks_local_key: bool,
    fedora_first: bool,
    cachyos_first: bool,
    /// The kernels of Pixodrome that are there, and signed by the local key.
    has_cachyos: bool,
    is_cachyos_signed: bool,
}

impl<'a> Machine<'a> {
    fn new(facts: &'a Facts, steps: &'a [Step]) -> Self {
        let (has_cachyos, signed) = match facts.cachyos {
            InstalledCachyos::Ours { signed, .. } => (true, Some(signed)),
            InstalledCachyos::Other { signed } => (false, Some(signed)),
            InstalledCachyos::None | InstalledCachyos::Unknown => (false, None),
        };
        Self {
            facts,
            steps,
            secure_boot: match facts.firmware {
                Firmware::NoSecureBoot | Firmware::Off => Some(false),
                // The factory keys come back.
                Firmware::On | Firmware::SetupMode { .. } => Some(true),
                Firmware::Unknown => None,
            },
            display: match facts.driver {
                InstalledDriver::None => Display::Free,
                InstalledDriver::Ours { driver, .. } => Display::Ours(driver),
                InstalledDriver::RpmFusion { .. } => Display::Other,
                InstalledDriver::Unknown => Display::Unknown,
            },
            has_new_driver: false,
            asks_universal_blue: facts.keys.universal_blue == UniversalBlueKey::Requested,
            asks_local_key: facts.keys.local == LocalKey::Requested,
            fedora_first: match facts.default_kernel {
                DefaultKernel::Fedora | DefaultKernel::FedoraSinceThisStart => true,
                DefaultKernel::Cachyos | DefaultKernel::Unknown => false,
            },
            cachyos_first: false,
            has_cachyos,
            is_cachyos_signed: signed == Some(Signed::LocalKey),
        }
    }

    fn accept(&mut self, step: Step) -> Result<(), Refusal> {
        let unfit = |why| Err(Refusal::NotForThisComputer(step, why));
        if self.lacks_module() && !self.repairs(step) {
            return Err(Refusal::RepairFirst(step));
        }
        let Some(secure_boot) = self.secure_boot else {
            return match step {
                // The kernel of Fedora starts whatever the firmware says, and nothing refuses this
                // key, not even the protected games.
                Step::FedoraByDefault | Step::EnrolUniversalBlueKey => Ok(()),
                Step::EnrolLocalKey
                | Step::InstallDriver(_)
                | Step::SignCachyos
                | Step::InstallCachyos(_)
                | Step::CachyosByDefault
                | Step::RemoveLocalKey
                | Step::AddEacEntry => unfit(Unfit::Unknown(Detection::SecureBoot)),
            };
        };
        match step {
            Step::EnrolUniversalBlueKey => {
                if self.facts.firmware == Firmware::NoSecureBoot {
                    return unfit(Unfit::Without(Detection::SecureBootAvailable));
                }
                // Its commands stop next to a key that nothing can remove, unless the driver that
                // it signs is already there.
                let has_its_driver = match self.display {
                    Display::Ours(Driver::Protected(_)) => true,
                    Display::Ours(Driver::Performance(_))
                    | Display::Free
                    | Display::Other
                    | Display::Unknown => false,
                };
                if self.facts.keys.other == Answer::Yes && !has_its_driver {
                    return unfit(Unfit::With(Detection::UnknownMok));
                }
                self.asks_universal_blue = true;
            }
            Step::EnrolLocalKey => {
                if !secure_boot {
                    return unfit(Unfit::Without(Detection::SecureBoot));
                }
                self.is_without(step, Step::RemoveLocalKey)?;
                if let Some(driver) = self.signed_driver() {
                    return Err(Refusal::Incompatible(step, driver));
                }
                self.asks_local_key = true;
            }
            Step::InstallDriver(driver) => self.accept_driver(step, driver, secure_boot)?,
            Step::FedoraByDefault => {
                if self.cachyos_first {
                    return Err(Refusal::Incompatible(step, Step::CachyosByDefault));
                }
                self.fedora_first = true;
            }
            Step::SignCachyos => {
                if !self.has_local_key() {
                    return Err(Refusal::TooEarly(step, LOCAL_KEY));
                }
                // Without any, there is nothing to sign.
                self.is_cachyos_signed = true;
            }
            Step::InstallCachyos(variant) => self.accept_kernel(step, variant, secure_boot)?,
            Step::CachyosByDefault => self.accept_cachyos_first(step, secure_boot)?,
            Step::RemoveLocalKey => self.accept_removal(step)?,
            Step::AddEacEntry => self.accept_entry(step)?,
        }
        Ok(())
    }

    fn accept_driver(
        &mut self,
        step: Step,
        driver: Driver,
        secure_boot: bool,
    ) -> Result<(), Refusal> {
        let unfit = |why| Err(Refusal::NotForThisComputer(step, why));
        let (Driver::Protected(series) | Driver::Performance(series)) = driver;
        let card = match series {
            Series::Current => Detection::GpuNvidiaCurrent,
            Series::Legacy580 => Detection::GpuNvidia580xx,
        };
        match self.facts.card {
            Card::Nvidia(there) if there == series => {}
            Card::TwoSeries => {}
            Card::NotNvidia | Card::TooOld | Card::Nvidia(_) => {
                return unfit(Unfit::Without(card));
            }
            Card::Unlisted | Card::Unknown => return unfit(Unfit::Unknown(card)),
        }
        if self.has_new_driver {
            return Err(self.against_driver(step));
        }
        // Whether what signs it is accepted now, or only asked for.
        let (is_accepted, is_asked, key) = match driver {
            Driver::Protected(_) => {
                if self.facts.firmware == Firmware::NoSecureBoot {
                    return unfit(Unfit::Without(Detection::SecureBootAvailable));
                }
                self.accept_unknown_keys(step)?;
                if let Some(kernel) = self.cachyos_before(step) {
                    return Err(Refusal::Incompatible(step, kernel));
                }
                (
                    self.facts.keys.universal_blue == UniversalBlueKey::Enrolled,
                    self.asks_universal_blue,
                    UNIVERSAL_BLUE_KEY,
                )
            }
            Driver::Performance(_) => (self.has_local_key(), self.asks_local_key, LOCAL_KEY),
        };
        if secure_boot && !is_accepted {
            if !is_asked {
                return Err(Refusal::TooEarly(step, key));
            }
            if self.has_driver_to_lose(driver) {
                return Err(Refusal::AwaitingKey(step));
            }
        }
        self.has_new_driver = true;
        self.display = Display::Ours(driver);
        Ok(())
    }

    fn accept_kernel(
        &mut self,
        step: Step,
        variant: Variant,
        secure_boot: bool,
    ) -> Result<(), Refusal> {
        if let Some(why) = self.unfit_kernel(variant) {
            return Err(Refusal::NotForThisComputer(step, why));
        }
        self.can_have_cachyos(step)?;
        if secure_boot && !self.has_local_key() {
            return Err(self.lacks_local_key(step));
        }
        // The ones that were there may still lack the signature: this one brings it to all.
        self.has_cachyos = true;
        self.is_cachyos_signed = self.has_local_key();
        Ok(())
    }

    fn unfit_kernel(&self, variant: Variant) -> Option<Unfit> {
        let (has_current, has_580) = match self.facts.card {
            Card::NotNvidia | Card::TooOld => (false, false),
            Card::Nvidia(Series::Current) => (true, false),
            Card::Nvidia(Series::Legacy580) => (false, true),
            Card::TwoSeries => (true, true),
            Card::Unlisted | Card::Unknown => {
                return Some(Unfit::Unknown(Detection::GpuNvidiaCurrent));
            }
        };
        let is_v3 = match self.facts.processor {
            Processor::V3 => true,
            Processor::V2 => false,
            Processor::BelowV2 => return Some(Unfit::Without(Detection::CpuV2)),
            Processor::Unknown => return Some(Unfit::Unknown(Detection::CpuV3)),
        };
        let fails = |fails: bool, why| fails.then_some(why);
        match variant {
            Variant::Lts => fails(is_v3 && !has_580, Unfit::Without(Detection::GpuNvidia580xx)),
            Variant::Gcc => fails(!is_v3, Unfit::Without(Detection::CpuV3))
                .or(fails(has_580, Unfit::With(Detection::GpuNvidia580xx)))
                .or(fails(
                    !has_current,
                    Unfit::Without(Detection::GpuNvidiaCurrent),
                )),
            Variant::Lto => fails(!is_v3, Unfit::Without(Detection::CpuV3))
                .or(fails(has_580, Unfit::With(Detection::GpuNvidia580xx)))
                .or(fails(has_current, Unfit::With(Detection::GpuNvidiaCurrent))),
        }
    }

    fn accept_cachyos_first(&mut self, step: Step, secure_boot: bool) -> Result<(), Refusal> {
        let is_nvidia = match self.facts.card {
            Card::NotNvidia | Card::TooOld => self.facts.driver != InstalledDriver::None,
            Card::Nvidia(_) | Card::TwoSeries => true,
            Card::Unlisted | Card::Unknown => {
                let why = Unfit::Unknown(Detection::GpuNvidiaCurrent);
                return Err(Refusal::NotForThisComputer(step, why));
            }
        };
        self.can_have_cachyos(step)?;
        self.is_without(step, Step::FedoraByDefault)?;
        if !self.has_cachyos {
            return Err(Refusal::TooEarly(step, CACHYOS));
        }
        let by_personal_key = match self.facts.cachyos {
            InstalledCachyos::Ours { signed, .. } => {
                signed == Signed::PersonalKey && self.facts.keys.personal == Answer::Yes
            }
            InstalledCachyos::Other { .. } | InstalledCachyos::None | InstalledCachyos::Unknown => {
                false
            }
        };
        // Next to an NVIDIA driver, this kernel would refuse the driver. The factory keys erase it.
        let is_enough = by_personal_key && !is_nvidia && self.facts.firmware == Firmware::On;
        let is_signed = self.is_cachyos_signed && self.has_local_key();
        if secure_boot && !is_signed && !is_enough {
            return Err(self.lacks_local_key(step));
        }
        self.cachyos_first = true;
        Ok(())
    }

    /// Never next to the driver for a single kernel of Fedora, nor while its key leaves.
    fn can_have_cachyos(&self, step: Step) -> Result<(), Refusal> {
        match self.display {
            Display::Ours(Driver::Protected(_)) => return Err(self.against_driver(step)),
            Display::Free
            | Display::Ours(Driver::Performance(_))
            | Display::Other
            | Display::Unknown => {}
        }
        self.is_without(step, Step::RemoveLocalKey)
    }

    /// For a kernel, that the local key has to sign.
    fn lacks_local_key(&self, step: Step) -> Refusal {
        if self.has_local_key() {
            Refusal::TooEarly(step, SIGNATURE)
        } else if self.asks_local_key {
            Refusal::AwaitingKey(step)
        } else {
            Refusal::TooEarly(step, LOCAL_KEY)
        }
    }

    fn accept_removal(&self, step: Step) -> Result<(), Refusal> {
        let unfit = |why| Err(Refusal::NotForThisComputer(step, why));
        if self.facts.firmware == Firmware::NoSecureBoot {
            return unfit(Unfit::Without(Detection::SecureBootAvailable));
        }
        match self.facts.keys.local {
            LocalKey::Enrolled | LocalKey::Replaced | LocalKey::Leaving | LocalKey::Unverified => {}
            LocalKey::Absent | LocalKey::Requested => {
                return unfit(Unfit::Without(Detection::RemovableMok));
            }
            LocalKey::Unknown => return unfit(Unfit::Unknown(Detection::RemovableMok)),
        }
        if let Some(driver) = self.built_driver() {
            return Err(Refusal::Incompatible(step, driver));
        }
        // What this key signed must not be what the next start needs. The key of the driver that
        // stays does not matter: this step asks for it too, and the driver never relied on this one.
        if !self.fedora_first {
            return Err(Refusal::TooEarly(step, FEDORA_BY_DEFAULT));
        }
        match (self.display, self.facts.card) {
            (Display::Ours(Driver::Protected(_)), _)
            | (Display::Free, Card::NotNvidia | Card::TooOld) => Ok(()),
            (Display::Free, Card::Unlisted | Card::Unknown) => {
                unfit(Unfit::Unknown(Detection::GpuNvidiaCurrent))
            }
            (_, Card::Nvidia(_) | Card::TwoSeries) => {
                Err(Refusal::TooEarly(step, PROTECTED_DRIVERS))
            }
            // No other driver can take its place.
            (
                Display::Ours(Driver::Performance(_)) | Display::Other | Display::Unknown,
                Card::NotNvidia | Card::TooOld | Card::Unlisted | Card::Unknown,
            ) => Err(self.against_driver(step)),
        }
    }

    fn accept_entry(&self, step: Step) -> Result<(), Refusal> {
        let unfit = |why| Err(Refusal::NotForThisComputer(step, why));
        if self.facts.firmware == Firmware::NoSecureBoot {
            return unfit(Unfit::Without(Detection::SecureBootAvailable));
        }
        match self.facts.eac_entry {
            EacEntry::Installed | EacEntry::Possible => {}
            // Or an IOMMU: the catalogue tells which one.
            EacEntry::NotPossible => return unfit(Unfit::Without(Detection::Tpm2)),
            EacEntry::Unknown => return unfit(Unfit::Unknown(Detection::Tpm2)),
        }
        match (self.facts.keys.local, self.facts.keys.other) {
            (LocalKey::Absent, Answer::No) => {}
            (LocalKey::Requested, Answer::No) => {
                return Err(Refusal::IncompatibleWith(step, Found::LocalKeyRequest));
            }
            (LocalKey::Unknown, Answer::No | Answer::Undetermined)
            | (LocalKey::Absent | LocalKey::Requested, Answer::Undetermined) => {
                return unfit(Unfit::Unknown(Detection::UnknownMok));
            }
            (_, Answer::Yes)
            | (
                LocalKey::Enrolled | LocalKey::Replaced | LocalKey::Leaving | LocalKey::Unverified,
                _,
            ) => return unfit(Unfit::With(Detection::UnknownMok)),
        }
        self.is_without(step, Step::EnrolLocalKey)?;
        if let Some(driver) = self.built_driver() {
            return Err(Refusal::Incompatible(step, driver));
        }
        match self.display {
            Display::Free | Display::Ours(Driver::Protected(_)) => Ok(()),
            Display::Ours(Driver::Performance(_)) | Display::Other | Display::Unknown => {
                Err(self.against_driver(step))
            }
        }
    }

    /// The driver keeps this step out, as the steps so far leave it.
    fn against_driver(&self, step: Step) -> Refusal {
        match self.display {
            Display::Ours(driver) if self.has_new_driver => {
                Refusal::Incompatible(step, Step::InstallDriver(driver))
            }
            Display::Ours(driver) => Refusal::IncompatibleWith(step, Found::Driver(driver)),
            Display::Other => Refusal::IncompatibleWith(step, Found::OtherDriver),
            Display::Free | Display::Unknown => {
                Refusal::IncompatibleWith(step, Found::PerhapsDriver)
            }
        }
    }

    /// Wherever the other one is in the list.
    fn is_without(&self, step: Step, other: Step) -> Result<(), Refusal> {
        if self.steps.contains(&other) {
            return Err(Refusal::Incompatible(step, other));
        }
        Ok(())
    }

    /// Shim has it, and this list leaves it there.
    fn has_local_key(&self) -> bool {
        self.facts.keys.local == LocalKey::Enrolled && !self.steps.contains(&Step::RemoveLocalKey)
    }

    /// The driver "Protected Games" comes without any unknown key, or with the removal of the
    /// only one that Pixodrome can remove.
    fn accept_unknown_keys(&self, step: Step) -> Result<(), Refusal> {
        let is_dropped = self.steps.contains(&Step::RemoveLocalKey);
        let unfit = |why| Err(Refusal::NotForThisComputer(step, why));
        match (self.facts.keys.local, self.facts.keys.other) {
            (_, Answer::Yes) => unfit(Unfit::With(Detection::UnknownMok)),
            (LocalKey::Unknown, Answer::No | Answer::Undetermined) => {
                unfit(Unfit::Unknown(Detection::UnknownMok))
            }
            // The one that is there is perhaps the local one, or perhaps not the only one: the step
            // finds out, and this driver works next to any key.
            (
                LocalKey::Unverified | LocalKey::Enrolled | LocalKey::Replaced,
                Answer::No | Answer::Undetermined,
            ) => {
                if is_dropped {
                    Ok(())
                } else {
                    Err(Refusal::TooEarly(step, LOCAL_KEY_REMOVAL))
                }
            }
            (LocalKey::Absent | LocalKey::Requested | LocalKey::Leaving, Answer::Undetermined) => {
                unfit(Unfit::Unknown(Detection::UnknownMok))
            }
            (LocalKey::Absent | LocalKey::Requested | LocalKey::Leaving, Answer::No) => Ok(()),
        }
    }

    /// A driver displays, or perhaps, and this one would replace it. One that is built here is lost
    /// even if the same one comes again: it is signed anew. Universal Blue always signs with one key.
    fn has_driver_to_lose(&self, new: Driver) -> bool {
        let module = match self.facts.driver {
            InstalledDriver::None => return false,
            InstalledDriver::Unknown => return true,
            InstalledDriver::Ours {
                driver: driver @ Driver::Protected(_),
                ..
            } if driver == new => return false,
            InstalledDriver::Ours { module, .. } | InstalledDriver::RpmFusion { module } => module,
        };
        match module {
            // Unless its key leaves, and the MOK screen can still keep it.
            Module::Refused => self.facts.keys.local == LocalKey::Leaving,
            Module::Missing => false,
            Module::Accepted
            | Module::RefusedByThisKernel
            | Module::NotYetUsed
            | Module::Unknown => true,
        }
    }

    fn lacks_module(&self) -> bool {
        match self.facts.driver {
            InstalledDriver::Ours { module, .. } | InstalledDriver::RpmFusion { module } => {
                module == Module::Missing
            }
            InstalledDriver::None | InstalledDriver::Unknown => false,
        }
    }

    fn signed_driver(&self) -> Option<Step> {
        self.find(|step| match step {
            Step::InstallDriver(Driver::Protected(_)) => true,
            Step::InstallDriver(Driver::Performance(_))
            | Step::EnrolUniversalBlueKey
            | Step::EnrolLocalKey
            | Step::FedoraByDefault
            | Step::SignCachyos
            | Step::InstallCachyos(_)
            | Step::CachyosByDefault
            | Step::RemoveLocalKey
            | Step::AddEacEntry => false,
        })
    }

    fn built_driver(&self) -> Option<Step> {
        self.find(|step| match step {
            Step::InstallDriver(Driver::Performance(_)) => true,
            Step::InstallDriver(Driver::Protected(_))
            | Step::EnrolUniversalBlueKey
            | Step::EnrolLocalKey
            | Step::FedoraByDefault
            | Step::SignCachyos
            | Step::InstallCachyos(_)
            | Step::CachyosByDefault
            | Step::RemoveLocalKey
            | Step::AddEacEntry => false,
        })
    }

    /// The list brings a CachyOS kernel, or starts one by default, before this step.
    fn cachyos_before(&self, step: Step) -> Option<Step> {
        let mut before = self.steps.iter().take_while(|other| **other != step);
        before.find(|other| is_cachyos(**other)).copied()
    }

    fn find(&self, is_wanted: impl Fn(Step) -> bool) -> Option<Step> {
        self.steps.iter().copied().find(|step| is_wanted(*step))
    }

    /// Whether this step is a driver of this list, or what it needs.
    fn repairs(&self, step: Step) -> bool {
        match step {
            Step::InstallDriver(_) => true,
            // It always starts, unlike one that Secure Boot refuses.
            Step::FedoraByDefault => true,
            Step::EnrolLocalKey => self.built_driver().is_some(),
            Step::EnrolUniversalBlueKey | Step::RemoveLocalKey => self.signed_driver().is_some(),
            Step::SignCachyos
            | Step::InstallCachyos(_)
            | Step::CachyosByDefault
            | Step::AddEacEntry => false,
        }
    }
}

fn is_cachyos(step: Step) -> bool {
    match step {
        Step::InstallCachyos(_) | Step::CachyosByDefault => true,
        Step::EnrolUniversalBlueKey
        | Step::EnrolLocalKey
        | Step::InstallDriver(_)
        | Step::FedoraByDefault
        | Step::SignCachyos
        | Step::RemoveLocalKey
        | Step::AddEacEntry => false,
    }
}
