//! Judges a list of steps for the root helper, which does not know what was asked and trusts
//! nobody. It only says whether the list is safe here, not whether it is useful. It shares nothing
//! with the function that takes the decision, on purpose: a rule that one gets wrong, the other
//! still has right.

use super::{
    Card, DefaultKernel, Driver, EacEntry, Facts, Firmware, InstalledCachyos, InstalledDriver,
    LocalKey, Module, Processor, Refusal, Series, Signed, Step, UniversalBlueKey, Variant,
};
use crate::Answer;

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
    Signed,
    BuiltHere,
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
    has_new_cachyos: bool,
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
                Firmware::Bios | Firmware::NoSecureBoot | Firmware::Off => Some(false),
                // The factory keys come back.
                Firmware::On | Firmware::SetupMode { .. } => Some(true),
                Firmware::Unknown => None,
            },
            display: match facts.driver {
                InstalledDriver::None => Display::Free,
                InstalledDriver::Ours {
                    driver: Driver::Protected(_),
                    ..
                } => Display::Signed,
                InstalledDriver::Ours {
                    driver: Driver::Performance(_),
                    ..
                }
                | InstalledDriver::RpmFusion { .. } => Display::BuiltHere,
                InstalledDriver::Unknown => Display::Unknown,
            },
            has_new_driver: false,
            has_new_cachyos: false,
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
        let unfit = Refusal::NotForThisComputer(step);
        if self.lacks_module() && !self.repairs(step) {
            return Err(Refusal::RepairFirst(step));
        }
        let Some(secure_boot) = self.secure_boot else {
            // The kernel of Fedora starts whatever the firmware says.
            return match step {
                Step::FedoraByDefault => Ok(()),
                Step::EnrolUniversalBlueKey
                | Step::EnrolLocalKey
                | Step::InstallDriver(_)
                | Step::SignCachyos
                | Step::InstallCachyos(_)
                | Step::CachyosByDefault
                | Step::RemoveLocalKey
                | Step::AddEacEntry => Err(unfit),
            };
        };
        match step {
            Step::EnrolUniversalBlueKey => {
                if self.facts.firmware == Firmware::Bios {
                    return Err(unfit);
                }
                self.asks_universal_blue = true;
            }
            Step::EnrolLocalKey => {
                if !secure_boot {
                    return Err(unfit);
                }
                if self.steps.contains(&Step::RemoveLocalKey) || self.brings_signed_driver() {
                    return Err(Refusal::Incompatible(step));
                }
                self.asks_local_key = true;
            }
            Step::InstallDriver(driver) => self.accept_driver(step, driver, secure_boot)?,
            Step::FedoraByDefault => {
                if self.cachyos_first {
                    return Err(Refusal::Incompatible(step));
                }
                self.fedora_first = true;
            }
            Step::SignCachyos => {
                if !self.has_local_key() {
                    return Err(Refusal::TooEarly(step));
                }
                match self.facts.cachyos {
                    InstalledCachyos::Ours { .. } | InstalledCachyos::Other { .. } => {}
                    InstalledCachyos::None | InstalledCachyos::Unknown => return Err(unfit),
                }
                self.is_cachyos_signed = true;
            }
            Step::InstallCachyos(variant) => self.accept_kernel(step, variant, secure_boot)?,
            Step::CachyosByDefault => self.accept_cachyos_first(step, secure_boot)?,
            Step::RemoveLocalKey => self.accept_removal(step, secure_boot)?,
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
        let unfit = Refusal::NotForThisComputer(step);
        let (Driver::Protected(series) | Driver::Performance(series)) = driver;
        let has_card = match self.facts.card {
            Card::Nvidia(card) => card == series,
            Card::TwoSeries => true,
            Card::NotNvidia | Card::TooOld | Card::Unlisted | Card::Unknown => false,
        };
        if !has_card {
            return Err(unfit);
        }
        if self.has_new_driver {
            return Err(Refusal::Incompatible(step));
        }
        // Whether what signs it is accepted now, or only asked for.
        let (is_accepted, is_asked) = match driver {
            Driver::Protected(_) => {
                if self.facts.firmware == Firmware::Bios || !self.is_unknown_key_leaving() {
                    return Err(unfit);
                }
                if self.cachyos_first || self.has_new_cachyos {
                    return Err(Refusal::Incompatible(step));
                }
                (
                    self.facts.keys.universal_blue == UniversalBlueKey::Enrolled,
                    self.asks_universal_blue,
                )
            }
            Driver::Performance(_) => (self.has_local_key(), self.asks_local_key),
        };
        if secure_boot && !is_accepted {
            if !is_asked {
                return Err(Refusal::TooEarly(step));
            }
            if self.has_driver_to_lose() {
                return Err(Refusal::AwaitingKey(step));
            }
        }
        self.has_new_driver = true;
        self.display = match driver {
            Driver::Protected(_) => Display::Signed,
            Driver::Performance(_) => Display::BuiltHere,
        };
        Ok(())
    }

    fn accept_kernel(
        &mut self,
        step: Step,
        variant: Variant,
        secure_boot: bool,
    ) -> Result<(), Refusal> {
        let has_580 = match self.facts.card {
            Card::Nvidia(Series::Legacy580) | Card::TwoSeries => true,
            Card::NotNvidia | Card::TooOld | Card::Nvidia(Series::Current) => false,
            Card::Unlisted | Card::Unknown => {
                return Err(Refusal::NotForThisComputer(step));
            }
        };
        let is_for_v2 = self.facts.processor == Processor::V2;
        let is_for_v3 = self.facts.processor == Processor::V3;
        let has_current = self.facts.card == Card::Nvidia(Series::Current);
        let fits = match variant {
            Variant::Lts => is_for_v2 || is_for_v3 && has_580,
            Variant::Gcc => is_for_v3 && has_current,
            Variant::Lto => is_for_v3 && !has_current && !has_580,
        };
        if !fits {
            return Err(Refusal::NotForThisComputer(step));
        }
        self.can_have_cachyos(step)?;
        if secure_boot && !self.has_local_key() {
            return Err(if self.asks_local_key {
                Refusal::AwaitingKey(step)
            } else {
                Refusal::TooEarly(step)
            });
        }
        // The ones that were there may still lack the signature: this one brings it to all.
        self.has_cachyos = true;
        self.has_new_cachyos = true;
        self.is_cachyos_signed = self.has_local_key();
        Ok(())
    }

    fn accept_cachyos_first(&mut self, step: Step, secure_boot: bool) -> Result<(), Refusal> {
        let is_nvidia = match self.facts.card {
            Card::NotNvidia | Card::TooOld => self.facts.driver != InstalledDriver::None,
            Card::Nvidia(_) | Card::TwoSeries => true,
            Card::Unlisted | Card::Unknown => {
                return Err(Refusal::NotForThisComputer(step));
            }
        };
        self.can_have_cachyos(step)?;
        if self.steps.contains(&Step::FedoraByDefault) {
            return Err(Refusal::Incompatible(step));
        }
        if !self.has_cachyos {
            return Err(Refusal::TooEarly(step));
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
            return Err(if self.asks_local_key {
                Refusal::AwaitingKey(step)
            } else {
                Refusal::TooEarly(step)
            });
        }
        self.cachyos_first = true;
        Ok(())
    }

    /// Never next to the driver for a single kernel of Fedora, nor while its key leaves.
    fn can_have_cachyos(&self, step: Step) -> Result<(), Refusal> {
        let has_other_driver = match self.display {
            Display::Signed => true,
            Display::Free | Display::BuiltHere | Display::Unknown => false,
        };
        if has_other_driver || self.steps.contains(&Step::RemoveLocalKey) {
            return Err(Refusal::Incompatible(step));
        }
        Ok(())
    }

    fn accept_removal(&self, step: Step, secure_boot: bool) -> Result<(), Refusal> {
        if self.facts.firmware == Firmware::Bios {
            return Err(Refusal::NotForThisComputer(step));
        }
        match self.facts.keys.local {
            LocalKey::Enrolled | LocalKey::Replaced | LocalKey::Leaving | LocalKey::Unverified => {}
            LocalKey::Absent | LocalKey::OnlyInDb | LocalKey::Requested | LocalKey::Unknown => {
                return Err(Refusal::NotForThisComputer(step));
            }
        }
        if self.brings_built_driver() {
            return Err(Refusal::Incompatible(step));
        }
        // What this key signed must not be what the next start needs.
        if !self.fedora_first {
            return Err(Refusal::TooEarly(step));
        }
        let needs_driver = match self.facts.card {
            Card::NotNvidia | Card::TooOld => false,
            Card::Nvidia(_) | Card::TwoSeries | Card::Unlisted | Card::Unknown => true,
        };
        let has_driver = match self.display {
            Display::Signed => true,
            Display::Free => !needs_driver,
            Display::BuiltHere | Display::Unknown => false,
        };
        let has_its_key = self.facts.keys.universal_blue == UniversalBlueKey::Enrolled
            || self.asks_universal_blue;
        if !has_driver || needs_driver && secure_boot && !has_its_key {
            return Err(Refusal::TooEarly(step));
        }
        Ok(())
    }

    fn accept_entry(&self, step: Step) -> Result<(), Refusal> {
        let has_what_it_takes = match self.facts.eac_entry {
            EacEntry::Installed | EacEntry::Possible => true,
            EacEntry::NotPossible | EacEntry::Unknown => false,
        };
        let is_free_of_keys = match self.facts.keys.local {
            LocalKey::Absent | LocalKey::OnlyInDb => self.facts.keys.other == Answer::No,
            LocalKey::Requested
            | LocalKey::Enrolled
            | LocalKey::Replaced
            | LocalKey::Leaving
            | LocalKey::Unverified
            | LocalKey::Unknown => false,
        };
        if self.facts.firmware == Firmware::Bios || !has_what_it_takes || !is_free_of_keys {
            return Err(Refusal::NotForThisComputer(step));
        }
        let is_refused = match self.display {
            Display::Free | Display::Signed => false,
            Display::BuiltHere | Display::Unknown => true,
        };
        let brings_key = self.steps.contains(&Step::EnrolLocalKey);
        if is_refused || brings_key || self.brings_built_driver() {
            return Err(Refusal::Incompatible(step));
        }
        Ok(())
    }

    /// Shim has it, and this list leaves it there.
    fn has_local_key(&self) -> bool {
        self.facts.keys.local == LocalKey::Enrolled && !self.steps.contains(&Step::RemoveLocalKey)
    }

    /// The driver "Protected Games" comes without any unknown key, or with the removal of the
    /// only one that Pixodrome can remove.
    fn is_unknown_key_leaving(&self) -> bool {
        let is_dropped = self.steps.contains(&Step::RemoveLocalKey);
        match (self.facts.keys.local, self.facts.keys.other) {
            (_, Answer::Yes) | (LocalKey::Unknown, _) => false,
            // The one that is there is perhaps the local one: the step finds out.
            (LocalKey::Unverified, _) => is_dropped,
            (_, Answer::Undetermined) => false,
            (
                LocalKey::Absent | LocalKey::OnlyInDb | LocalKey::Requested | LocalKey::Leaving,
                Answer::No,
            ) => true,
            (LocalKey::Enrolled | LocalKey::Replaced, Answer::No) => is_dropped,
        }
    }

    /// A driver displays, or perhaps. It is lost even if the same one comes again: it is signed anew.
    fn has_driver_to_lose(&self) -> bool {
        let module = match self.facts.driver {
            InstalledDriver::None => return false,
            InstalledDriver::Unknown => return true,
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

    fn brings_signed_driver(&self) -> bool {
        self.brings(|driver| match driver {
            Driver::Protected(_) => true,
            Driver::Performance(_) => false,
        })
    }

    fn brings_built_driver(&self) -> bool {
        self.brings(|driver| match driver {
            Driver::Protected(_) => false,
            Driver::Performance(_) => true,
        })
    }

    fn brings(&self, is_wanted: impl Fn(Driver) -> bool) -> bool {
        self.steps.iter().any(|step| match step {
            Step::InstallDriver(driver) => is_wanted(*driver),
            Step::EnrolUniversalBlueKey
            | Step::EnrolLocalKey
            | Step::FedoraByDefault
            | Step::SignCachyos
            | Step::InstallCachyos(_)
            | Step::CachyosByDefault
            | Step::RemoveLocalKey
            | Step::AddEacEntry => false,
        })
    }

    /// Whether this step is a driver of this list, or what it needs.
    fn repairs(&self, step: Step) -> bool {
        match step {
            Step::InstallDriver(_) => true,
            // It always starts, unlike one that Secure Boot refuses.
            Step::FedoraByDefault => true,
            Step::EnrolLocalKey => self.brings_built_driver(),
            Step::EnrolUniversalBlueKey | Step::RemoveLocalKey => self.brings_signed_driver(),
            Step::SignCachyos
            | Step::InstallCachyos(_)
            | Step::CachyosByDefault
            | Step::AddEacEntry => false,
        }
    }
}
