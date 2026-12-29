//! The steps that lead to a decision, which of them can come now, and what the user has to know.

use super::{Drivers, Request, Signatures, UnknownKey, Verdict, is_built_here, is_protected};
use crate::Answer;
use crate::decision::{
    Card, Decision, DefaultKernel, Driver, DriverWish, EacEntry, Firmware, InstalledCachyos,
    InstalledDriver, KernelWish, LocalKey, Module, Note, OlderKernel, Signed, Startup, Step,
    UniversalBlueKey, Variant,
};

/// The steps towards a goal that is possible.
pub(super) struct Steps<'a> {
    request: &'a Request<'a>,
    driver: Option<Driver>,
    /// The CachyOS kernel that is asked for.
    wanted_kernel: Option<Variant>,
    /// What is asked for waits for the local key, which this pass requests if nothing did yet.
    relies_on_local_key: bool,
    /// The local key, there or coming, goes for the protected games.
    drops_local_key: bool,
    now: Vec<Step>,
    later: Vec<Step>,
    /// Something in `later` waits for a key.
    waits_for_key: bool,
}

impl<'a> Steps<'a> {
    pub(super) fn new(
        request: &'a Request<'a>,
        driver: Option<Driver>,
        wanted_kernel: Option<Variant>,
    ) -> Self {
        let wants_protected = match request.wish.driver {
            Some(DriverWish::Install(driver)) => !is_built_here(driver),
            Some(DriverWish::Unchanged) | None => false,
        };
        let mut steps = Self {
            request,
            driver,
            wanted_kernel,
            relies_on_local_key: false,
            drops_local_key: request.has_local_key_against_games()
                && (request.wants_games || wants_protected),
            now: Vec::new(),
            later: Vec::new(),
            waits_for_key: false,
        };
        steps.relies_on_local_key = steps.needs_local_key();
        steps
    }

    pub(super) fn decision(mut self) -> Decision {
        let is_requested = self.request.facts.keys.local == LocalKey::Requested;
        if self.relies_on_local_key && !is_requested {
            self.now.push(Step::EnrolLocalKey);
        }
        self.install_driver();
        self.remove_local_key();
        let goal = self.choose_kernel();
        self.add_eac_entry();
        if self.is_repair() {
            self.repair_first();
        }
        self.now.sort_by_key(place);
        self.later.sort_by_key(place);
        let notes = self.notes(goal);
        Decision {
            goal,
            now: self.now,
            later: self.later,
            notes,
        }
    }

    fn is_checked(&self) -> bool {
        self.request.signatures == Signatures::Checked
    }

    /// The driver lacks its module: only what repairs it comes in this pass.
    fn is_repair(&self) -> bool {
        self.request.installed_module() == Some(Module::Missing)
    }

    fn has_local_key(&self) -> bool {
        self.request.facts.keys.local == LocalKey::Enrolled
    }

    /// Only for what the user asks for, now or before.
    fn needs_local_key(&self) -> bool {
        if !self.is_checked() || self.has_local_key() {
            return false;
        }
        if self.request.facts.keys.local == LocalKey::Requested {
            return !self.drops_local_key;
        }
        let for_driver = match self.request.wish.driver {
            Some(DriverWish::Install(driver)) => {
                is_built_here(driver) && !self.request.is_signed_by_personal_key(driver)
            }
            Some(DriverWish::Unchanged) | None => false,
        };
        let for_kernel = self.wanted_kernel.is_some_and(|variant| {
            self.has_to_install(variant)
                || self
                    .request
                    .signed()
                    .is_none_or(|signed| self.request.verdict(signed, false) != Verdict::Usable)
        });
        self.request.wish.local_key || for_driver || for_kernel
    }

    fn has_to_install(&self, wanted: Variant) -> bool {
        match self.request.facts.cachyos {
            InstalledCachyos::Ours { variant, .. } => variant != wanted,
            InstalledCachyos::None | InstalledCachyos::Other { .. } | InstalledCachyos::Unknown => {
                true
            }
        }
    }

    /// What the same request does next, once the key is there.
    fn add(&mut self, step: Step, is_ready: bool) {
        if is_ready {
            self.now.push(step);
        } else {
            self.later.push(step);
            self.waits_for_key = true;
        }
    }

    fn install_driver(&mut self) {
        let Some(driver) = self.driver else {
            return;
        };
        let is_there = self.request.installed_driver() == Some(driver);
        match driver {
            Driver::Protected(_) => {
                let key = self.request.facts.keys.universal_blue;
                let lacks_key = self.is_checked() && key != UniversalBlueKey::Enrolled;
                let is_known_alone = match self.request.unknown_key {
                    UnknownKey::None | UnknownKey::Coming => true,
                    UnknownKey::Local => self.request.facts.keys.local == LocalKey::Leaving,
                    UnknownKey::Other | UnknownKey::Unknown => false,
                };
                let is_free_to_come = is_known_alone || self.drops_local_key;
                let can_come = is_free_to_come && self.request.can_install(driver).is_ok();
                let comes = !is_there || self.is_repair() && can_come;
                let asks = match key {
                    UniversalBlueKey::Enrolled | UniversalBlueKey::Requested => false,
                    UniversalBlueKey::Absent => comes || can_come || self.drops_local_key,
                    // The one that is there perhaps has it.
                    UniversalBlueKey::Unknown => comes || self.drops_local_key,
                };
                if lacks_key && asks {
                    self.now.push(Step::EnrolUniversalBlueKey);
                }
                if comes {
                    let is_ready = !lacks_key || !self.request.has_driver_to_lose();
                    self.add(Step::InstallDriver(driver), is_ready);
                }
            }
            Driver::Performance(_) => {
                let has_key = !self.is_checked() || self.has_local_key();
                if is_there {
                    // Its module is missing: the same commands build it again.
                    let is_repaired = self.is_repair()
                        && self.request.can_install(driver).is_ok()
                        && (has_key || self.relies_on_local_key);
                    if is_repaired {
                        self.now.push(Step::InstallDriver(driver));
                    }
                } else {
                    let is_ready = has_key || !self.request.has_driver_to_lose();
                    self.add(Step::InstallDriver(driver), is_ready);
                }
            }
        }
    }

    /// The kernel of Fedora by default, the driver that does without it, and only then the key.
    fn remove_local_key(&mut self) {
        if !self.drops_local_key {
            return;
        }
        let is_there = match self.request.facts.keys.local {
            LocalKey::Enrolled | LocalKey::Replaced | LocalKey::Unverified => true,
            // It already goes.
            LocalKey::Leaving => return,
            LocalKey::Absent | LocalKey::OnlyInDb | LocalKey::Requested | LocalKey::Unknown => {
                false
            }
        };
        let is_ready = is_there && !self.later.iter().any(is_driver);
        // The driver "Protected Games" chooses its kernel when it comes: only the same pass has to
        // say it again, before the key leaves.
        let is_chosen = !is_ready && self.now.iter().any(is_driver);
        if !self.is_fedora_by_default() && !is_chosen {
            self.add(Step::FedoraByDefault, is_ready);
        }
        self.add(Step::RemoveLocalKey, is_ready);
    }

    fn is_fedora_by_default(&self) -> bool {
        match self.request.facts.default_kernel {
            DefaultKernel::Fedora | DefaultKernel::FedoraSinceThisStart => true,
            DefaultKernel::Cachyos | DefaultKernel::Unknown => false,
        }
    }

    fn is_cachyos_by_default(&self) -> bool {
        self.request.facts.default_kernel == DefaultKernel::Cachyos
    }

    /// Whether the local key goes in this pass.
    fn removes_key_now(&self) -> bool {
        self.now.contains(&Step::RemoveLocalKey)
    }

    /// Of the CachyOS kernels that are there, once this pass is done.
    fn verdict(&self) -> Option<Verdict> {
        let signed = if self.now.contains(&Step::SignCachyos) && !self.is_repair() {
            Signed::LocalKey
        } else {
            self.request.signed()?
        };
        Some(self.request.verdict(signed, self.removes_key_now()))
    }

    /// With the local key, there or coming, by itself. Returns whether something is to be signed.
    fn sign_cachyos(&mut self) -> bool {
        let local_key = self.request.facts.keys.local;
        let will_have_key =
            self.has_local_key() || self.relies_on_local_key || local_key == LocalKey::Requested;
        // A key that is only in "db" is enrolled with another certificate: it signs again.
        let is_unsigned = self
            .request
            .signed()
            .is_some_and(|signed| signed != Signed::LocalKey || local_key == LocalKey::OnlyInDb);
        let comes_unsigned = self
            .wanted_kernel
            .is_some_and(|variant| self.has_to_install(variant))
            && !self.is_checked()
            && !self.has_local_key()
            && !self.is_repair();
        let is_to_sign = (is_unsigned || comes_unsigned)
            && will_have_key
            && !self.drops_local_key
            && self.request.signatures != Signatures::Unknown;
        if is_to_sign {
            self.add(Step::SignCachyos, self.has_local_key());
        }
        is_to_sign
    }

    /// The last thing to decide: all the rest is known.
    fn choose_kernel(&mut self) -> Startup {
        let is_to_sign = self.sign_cachyos();
        let verdict = self.verdict();
        let is_asked = self.request.wish.kernel == Some(KernelWish::Fedora);
        // Whatever is asked for, one that is refused does not start by default.
        if (is_asked || verdict.is_some_and(is_refused))
            && !self.is_fedora_by_default()
            && !self.now.contains(&Step::FedoraByDefault)
        {
            self.later.retain(|step| *step != Step::FedoraByDefault);
            self.now.push(Step::FedoraByDefault);
        }

        let on_fedora = Startup::Fedora {
            driver: self.driver,
        };
        let on_cachyos = match self.driver {
            Some(Driver::Protected(_)) => return on_fedora,
            Some(Driver::Performance(series)) => Startup::Cachyos {
                performance: Some(series),
            },
            None => Startup::Cachyos { performance: None },
        };
        if is_asked {
            return on_fedora;
        }
        let is_usable = verdict == Some(Verdict::Usable);
        if let Some(variant) = self.wanted_kernel {
            let comes = self.has_to_install(variant);
            let is_ready = if comes {
                !self.is_checked() || self.has_local_key()
            } else {
                is_usable
            };
            if comes {
                self.add(Step::InstallCachyos(variant), is_ready);
            }
            self.make_cachyos_default(is_ready);
            return on_cachyos;
        }
        let will_be_usable = is_usable || is_to_sign || self.relies_on_local_key;
        if will_be_usable && self.takes_its_place_by_itself() {
            // What this start has just prepared is not undone before the next one.
            let is_prepared = self.drops_local_key
                || self.request.facts.default_kernel == DefaultKernel::FedoraSinceThisStart;
            self.make_cachyos_default(is_usable && !is_prepared);
            return on_cachyos;
        }
        if self.is_cachyos_by_default() && !self.gives_way() {
            on_cachyos
        } else {
            on_fedora
        }
    }

    /// The kernel of Pixodrome that is there, if all is known of this computer.
    fn takes_its_place_by_itself(&self) -> bool {
        let is_ours = match self.request.facts.cachyos {
            InstalledCachyos::Ours { .. } => true,
            InstalledCachyos::None | InstalledCachyos::Other { .. } | InstalledCachyos::Unknown => {
                false
            }
        };
        is_ours
            && self.request.wish.kernel.is_none()
            && self.request.signatures != Signatures::Unknown
            && self.request.is_card_known()
    }

    /// The kernel of Fedora takes the default place, now or later.
    fn gives_way(&self) -> bool {
        self.now
            .iter()
            .chain(&self.later)
            .any(|step| *step == Step::FedoraByDefault)
    }

    fn make_cachyos_default(&mut self, is_ready: bool) {
        if self.is_cachyos_by_default() && !self.gives_way() {
            return;
        }
        if is_ready {
            self.now.push(Step::CachyosByDefault);
        } else {
            self.later.push(Step::CachyosByDefault);
        }
    }

    /// Never next to the local key, nor to a driver that it signs.
    fn add_eac_entry(&mut self) {
        let is_possible = match self.request.facts.eac_entry {
            EacEntry::Possible => true,
            EacEntry::Installed | EacEntry::NotPossible | EacEntry::Unknown => false,
        };
        let has_its_driver = match self.driver {
            Some(driver) => !is_built_here(driver),
            None => self.request.facts.driver == InstalledDriver::None,
        };
        if !is_possible
            || !has_its_driver
            || self.relies_on_local_key
            || self.request.wish.protected_games == Some(false)
            || self.request.has_uefi().is_err()
        {
            return;
        }
        let leaves = self.request.facts.keys.local == LocalKey::Leaving;
        match self.request.unknown_key {
            UnknownKey::None => {
                let is_ready = !self.later.iter().any(is_driver);
                self.add(Step::AddEacEntry, is_ready);
            }
            UnknownKey::Local | UnknownKey::Coming if self.drops_local_key || leaves => {
                self.later.push(Step::AddEacEntry);
            }
            UnknownKey::Coming | UnknownKey::Local | UnknownKey::Other | UnknownKey::Unknown => {}
        }
    }

    /// The card displays nothing with its driver: the rest waits until it works.
    fn repair_first(&mut self) {
        let repair = self.now.iter().find_map(|step| match step {
            Step::InstallDriver(driver) => Some(*driver),
            Step::EnrolUniversalBlueKey
            | Step::EnrolLocalKey
            | Step::FedoraByDefault
            | Step::SignCachyos
            | Step::InstallCachyos(_)
            | Step::CachyosByDefault
            | Step::RemoveLocalKey
            | Step::AddEacEntry => None,
        });
        let is_fedora_needed = is_protected(repair)
            || self.verdict().is_some_and(is_refused)
            || self.request.wish.kernel == Some(KernelWish::Fedora);
        let is_needed = |step: &Step| match step {
            Step::InstallDriver(_) => true,
            Step::EnrolLocalKey => repair.is_some_and(is_built_here),
            Step::EnrolUniversalBlueKey => is_protected(repair),
            // One that Secure Boot refuses never keeps the default place.
            Step::FedoraByDefault => is_fedora_needed,
            Step::RemoveLocalKey => is_protected(repair),
            Step::SignCachyos
            | Step::InstallCachyos(_)
            | Step::CachyosByDefault
            | Step::AddEacEntry => false,
        };
        let (now, others): (Vec<_>, Vec<_>) = self.now.drain(..).partition(is_needed);
        self.now = now;
        self.later.extend(others);
        // Nothing here repairs it: the user has to choose first.
        if repair.is_none() {
            self.later.clear();
            self.waits_for_key = false;
        }
    }

    fn notes(&self, goal: Startup) -> Vec<Note> {
        let request = self.request;
        let facts = request.facts;
        let mut notes = Vec::new();
        let mut tell = |is_so: bool, note: Note| {
            if is_so {
                notes.push(note);
            }
        };
        let steps = || self.now.iter().chain(&self.later);
        let has = |step: &Step| steps().any(|other| other == step);
        tell(self.is_repair(), Note::DriverModuleMissing);
        let starts_cachyos = match goal {
            Startup::Cachyos { .. } => true,
            Startup::Fedora { .. } => false,
        };
        let chooses_kernel = starts_cachyos || has(&Step::FedoraByDefault);
        tell(
            facts.menu_follows_default != Answer::Yes && (self.driver.is_some() || chooses_kernel),
            Note::DefaultKernelIgnored {
                is_known: facts.menu_follows_default == Answer::No,
            },
        );
        tell(self.waits_for_key, Note::KeyFirst);
        let has_former_key = facts.keys.local == LocalKey::Replaced;
        let has_key = self.has_local_key() || has_former_key;
        tell(
            self.relies_on_local_key || self.is_checked() && has_key && !self.drops_local_key,
            Note::ProtectedGamesLost,
        );
        let is_other_key_told = self.is_checked() || self.drops_local_key;
        tell(
            facts.keys.other == Answer::Yes && is_other_key_told,
            Note::OtherUnknownKey,
        );
        match facts.card {
            Card::NotNvidia | Card::Nvidia(_) => {}
            Card::TooOld => tell(true, Note::CardTooOld),
            Card::Unlisted => tell(true, Note::CardUnlisted),
            Card::Unknown => tell(true, Note::CardUnknown),
            Card::TwoSeries => tell(true, Note::TwoSeries),
        }
        tell(
            request.signatures == Signatures::Unknown,
            Note::FirmwareUnknown,
        );
        match facts.driver {
            InstalledDriver::None => {
                let has_driver = match request.drivers {
                    Drivers::Of(..) => true,
                    Drivers::None | Drivers::Unknown => false,
                };
                let is_open = self.driver.is_none() && request.wish.driver.is_none();
                tell(
                    has_driver && is_open && self.is_checked(),
                    Note::ChooseDriver,
                );
            }
            InstalledDriver::RpmFusion { .. } | InstalledDriver::Unknown => {
                tell(!steps().any(is_driver), Note::DriverKept);
            }
            InstalledDriver::Ours { .. } => {}
        }
        let is_driver_refused = request
            .installed_module()
            .is_some_and(|module| match module {
                Module::Refused | Module::RefusedByThisKernel => true,
                Module::Accepted | Module::NotYetUsed | Module::Missing | Module::Unknown => false,
            });
        tell(is_driver_refused && self.is_checked(), Note::DriverRefused);
        self.kernel_notes(&mut tell);
        match facts.older_kernel {
            OlderKernel::Kept => tell(!is_protected(self.driver), Note::OlderKernelKept),
            OlderKernel::Possible => {
                let builds = self.now.iter().any(|step| match step {
                    Step::InstallDriver(driver) => is_built_here(*driver),
                    Step::EnrolUniversalBlueKey
                    | Step::EnrolLocalKey
                    | Step::FedoraByDefault
                    | Step::SignCachyos
                    | Step::InstallCachyos(_)
                    | Step::CachyosByDefault
                    | Step::RemoveLocalKey
                    | Step::AddEacEntry => false,
                });
                tell(builds, Note::OlderKernelPossible);
            }
            OlderKernel::NotPossible => {}
        }
        // In Setup Mode, the note below says what becomes of it.
        tell(request.has_personal_key(), Note::FormerPersonalKey);
        if let Firmware::SetupMode {
            accepts_kernel_in_use,
        } = facts.firmware
        {
            let is_ready = accepts_kernel_in_use == Answer::Yes && self.is_ready();
            tell(is_ready, Note::RestoreFactoryKeys);
            tell(!is_ready, Note::NotReadyForFactoryKeys);
        }
        notes
    }

    fn kernel_notes(&self, tell: &mut impl FnMut(bool, Note)) {
        let request = self.request;
        let installs = self.now.iter().any(|step| match step {
            Step::InstallCachyos(_) => true,
            Step::EnrolUniversalBlueKey
            | Step::EnrolLocalKey
            | Step::InstallDriver(_)
            | Step::FedoraByDefault
            | Step::SignCachyos
            | Step::CachyosByDefault
            | Step::RemoveLocalKey
            | Step::AddEacEntry => false,
        });
        let is_off = request.facts.firmware == Firmware::Off;
        tell(
            installs && is_off && !self.has_local_key(),
            Note::KernelNotSigned,
        );
        match request.facts.cachyos {
            InstalledCachyos::None => return,
            InstalledCachyos::Unknown => {
                tell(self.is_checked(), Note::KernelUnknown);
                let starts_without = is_protected(self.driver) && self.is_cachyos_by_default();
                tell(starts_without, Note::KernelWithoutDriver);
                return;
            }
            InstalledCachyos::Ours { variant, .. } => {
                let is_other = self.wanted_kernel.is_some_and(|wanted| wanted != variant);
                tell(is_other, Note::KernelSuperseded(variant));
            }
            InstalledCachyos::Other { .. } => {}
        }
        match self.verdict() {
            Some(Verdict::Refused(refusal)) => tell(true, Note::KernelRefused(refusal)),
            Some(Verdict::Unknown) => tell(self.is_checked(), Note::KernelUnknown),
            Some(Verdict::Usable) | None => {}
        }
        tell(is_protected(self.driver), Note::KernelWithoutDriver);
    }

    /// Whether the factory keys can come back: only what this computer already is counts, never
    /// what this decision would do.
    fn is_ready(&self) -> bool {
        let facts = self.request.facts;
        let is_only_entry = self.now.iter().all(|step| *step == Step::AddEacEntry);
        let awaits_screen = match facts.keys.local {
            LocalKey::Requested | LocalKey::Leaving => true,
            LocalKey::Absent
            | LocalKey::OnlyInDb
            | LocalKey::Enrolled
            | LocalKey::Replaced
            | LocalKey::Unverified
            | LocalKey::Unknown => false,
        };
        let starts_fedora = facts.default_kernel == DefaultKernel::Fedora
            && facts.menu_follows_default == Answer::Yes;
        let is_kernel_ready = starts_fedora
            || match facts.cachyos {
                InstalledCachyos::None => true,
                InstalledCachyos::Unknown => false,
                InstalledCachyos::Ours { signed, .. } | InstalledCachyos::Other { signed } => {
                    signed == Signed::LocalKey && self.has_local_key()
                }
            };
        let is_driver_ready = match facts.driver {
            InstalledDriver::None => true,
            InstalledDriver::Unknown => false,
            InstalledDriver::Ours { module, .. } | InstalledDriver::RpmFusion { module } => {
                module == Module::Accepted
            }
        };
        is_only_entry
            && !facts.awaits_restart
            && !awaits_screen
            && is_kernel_ready
            && is_driver_ready
    }
}

fn is_refused(verdict: Verdict) -> bool {
    match verdict {
        Verdict::Refused(_) => true,
        Verdict::Usable | Verdict::Unknown => false,
    }
}

fn is_driver(step: &Step) -> bool {
    match step {
        Step::InstallDriver(_) => true,
        Step::EnrolUniversalBlueKey
        | Step::EnrolLocalKey
        | Step::FedoraByDefault
        | Step::SignCachyos
        | Step::InstallCachyos(_)
        | Step::CachyosByDefault
        | Step::RemoveLocalKey
        | Step::AddEacEntry => false,
    }
}

/// The order of application: a key before what it signs, and the local key only leaves once the
/// kernel and the driver do without it.
fn place(step: &Step) -> u8 {
    match step {
        Step::EnrolUniversalBlueKey => 0,
        Step::EnrolLocalKey => 1,
        Step::InstallDriver(_) => 2,
        Step::FedoraByDefault => 3,
        Step::RemoveLocalKey => 4,
        Step::SignCachyos => 5,
        Step::InstallCachyos(_) => 6,
        Step::CachyosByDefault => 7,
        Step::AddEacEntry => 8,
    }
}
