//! The steps that lead to a decision, which of them can come now, and what the user has to know.

use super::{Drivers, KernelVerdict, Request, Signatures, UnknownKey, is_protected};
use crate::Answer;
use crate::decision::{
    Card, Contradiction, Decision, DefaultKernel, Driver, DriverWish, EacEntry, Facts, Firmware,
    GamesWish, InstalledCachyos, InstalledDriver, KernelRefusal, KernelWish, Keys, LocalKey,
    Module, Note, OlderKernel, Signed, Startup, Step, UniversalBlueKey, Variant, Wish, decide,
};

/// The steps towards a goal that is possible.
pub(super) struct Steps<'a> {
    pub(super) request: &'a Request<'a>,
    pub(super) driver: Option<Driver>,
    /// The CachyOS kernel that is asked for.
    pub(super) wanted_kernel: Option<Variant>,
    /// What is asked for waits for the local key, which this pass requests if nothing did yet.
    pub(super) relies_on_local_key: bool,
    /// The local key, there or coming, goes for the protected games.
    pub(super) drops_local_key: bool,
    pub(super) now: Vec<Step>,
    pub(super) later: Vec<Step>,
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
            Some(DriverWish::Install(driver)) => !driver.is_built_here(),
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

    pub(super) fn decision(mut self) -> Result<Decision, Contradiction> {
        let is_requested = self.request.facts.keys.local == LocalKey::Requested;
        // Asked for again before the restart, it gets a new code: the user may have lost the first.
        if self.relies_on_local_key && (!is_requested || self.asks_for_local_key()) {
            self.now.push(Step::EnrolLocalKey);
        }
        self.install_driver();
        self.remove_local_key();
        let goal = self.choose_kernel();
        // What the key that the user asks for now does to the kernel that is there.
        let is_awaited = |step: &Step| [Step::SignCachyos, Step::CachyosByDefault].contains(step);
        let asks_for_key = self.relies_on_local_key && self.asks_for_local_key();
        self.waits_for_key |= asks_for_key && self.later.iter().any(is_awaited);
        self.add_eac_entry();
        if let Some(step) = self.refused_step() {
            return Err(Contradiction::NeedsRefused(step));
        }
        if self.is_repair() {
            self.repair_first();
        } else {
            self.complete_driver();
        }
        self.now.sort_by_key(Step::place);
        self.later.sort_by_key(Step::place);
        let (kept, notes) = (self.kept(goal), self.notes(goal));
        let is_whole = self.request.facts.driver_to_complete == Answer::No;
        let stays_as_is = self
            .driver
            .filter(|_| is_whole && self.keeps_driver_as_is());
        Ok(Decision {
            goal,
            now: self.now,
            later: self.later,
            kept,
            stays_as_is,
            notes,
        })
    }

    /// What is needed here although the user refuses it. What only comes by itself is already out.
    fn refused_step(&self) -> Option<Step> {
        let refused = self.request.wish.refused;
        if self.wanted_kernel.is_some() && !self.wants_fedora() && self.stays_unsigned() {
            return Some(Step::SignCachyos);
        }
        let mut steps = self.now.iter().chain(&self.later);
        steps.find(|step| refused.has(**step)).copied()
    }

    pub(super) fn is_checked(&self) -> bool {
        self.request.signatures == Signatures::Checked
    }

    /// The driver lacks its module: only what repairs it comes in this pass.
    pub(super) fn is_repair(&self) -> bool {
        self.request.installed_module() == Some(Module::Missing)
    }

    pub(super) fn has_local_key(&self) -> bool {
        self.request.facts.keys.local == LocalKey::Enrolled
    }

    /// Only for what the user asks for, now or before: see docs/adr/0011.
    fn needs_local_key(&self) -> bool {
        if !self.is_checked() || self.has_local_key() {
            return false;
        }
        if self.request.facts.keys.local == LocalKey::Requested {
            return !self.drops_local_key;
        }
        self.asks_for_local_key()
    }

    fn asks_for_local_key(&self) -> bool {
        let for_driver = match self.request.wish.driver {
            Some(DriverWish::Install(driver)) => {
                driver.is_built_here()
                    && (!self.request.is_signed_by_personal_key(driver)
                        || self.is_to_complete(driver))
            }
            Some(DriverWish::Unchanged) | None => false,
        };
        let for_kernel = self.wanted_kernel.is_some_and(|variant| {
            self.has_to_install(variant)
                || self.request.signed().is_none_or(|signed| {
                    self.request.verdict(signed, false) != KernelVerdict::Usable
                })
        });
        self.request.wish.local_key || for_driver || for_kernel || self.may_have_key_to_complete()
    }

    /// Whether the key of the driver to complete comes without being asked for: the user chose this
    /// driver before, and an unknown key is enrolled, or perhaps. It is the local one, or was, or signed
    /// this driver. It already keeps the protected games out, and root asks for nothing if it finds that
    /// it is the one of today. Next to the personal key, a warning says what to ask for, one step at a
    /// time. A driver that Secure Boot refuses has its own note.
    fn may_have_key_to_complete(&self) -> bool {
        let keys = &self.request.facts.keys;
        let is_perhaps_there = match keys.local {
            LocalKey::Unverified | LocalKey::Replaced | LocalKey::Unknown => true,
            LocalKey::Absent => keys.other != Answer::No,
            LocalKey::Requested | LocalKey::Enrolled | LocalKey::Leaving => false,
        };
        is_perhaps_there
            && keys.personal != Answer::Yes
            && self.is_checked()
            && !self.request.wish.refused.local_key
            && self.request.installed_module() != Some(Module::Refused)
            && self
                .driver
                .is_some_and(|driver| driver.is_built_here() && self.is_to_complete(driver))
    }

    /// An update that cannot be looked for is not one that is there: the commands look again.
    fn is_to_complete(&self, driver: Driver) -> bool {
        let has_work = match self.request.facts.driver_to_complete {
            Answer::Yes | Answer::Undetermined => true,
            Answer::No => false,
        };
        has_work && self.is_driver_there(driver)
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
                // One that the user refuses stays, but nothing is asked for it.
                let is_refused = self.request.wish.driver == Some(DriverWish::Unchanged);
                let can_come = self.is_free_for_games()
                    && !is_refused
                    && self.request.can_install(driver).is_ok();
                // Its commands bring no other kernel than its own: a module that lacks here is not
                // repaired by them.
                let comes = !is_there;
                let asks = match key {
                    UniversalBlueKey::Enrolled => false,
                    // Until the restart, with a new code: the user may have lost the first. In doubt
                    // too: root finds out, and does nothing if it is there.
                    UniversalBlueKey::Absent
                    | UniversalBlueKey::Requested
                    | UniversalBlueKey::Unknown => comes || can_come || self.drops_local_key,
                };
                // Its key only matters now if something else comes with it. One that was already
                // asked for is not asked for again.
                let is_key_refused = self.request.wish.refused.universal_blue_key
                    && (key == UniversalBlueKey::Requested || !comes && !self.drops_local_key);
                if lacks_key && asks && !is_key_refused {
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
                        && !self.request.wish.refused.installed_driver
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
            // It already goes: this only gives a new code, unless something else has to come first.
            LocalKey::Leaving if self.later.iter().any(|step| step.driver().is_some()) => return,
            LocalKey::Leaving => true,
            LocalKey::Absent | LocalKey::Requested | LocalKey::Unknown => false,
        };
        let is_ready = is_there && !self.later.iter().any(|step| step.driver().is_some());
        // The driver "Protected Games" chooses its kernel when it comes: only the same pass has to
        // say it again, before the key leaves.
        let is_chosen = !is_ready && self.now.iter().any(|step| step.driver().is_some());
        if !self.is_fedora_by_default() && !is_chosen {
            self.add(Step::FedoraByDefault, is_ready);
        }
        self.add(Step::RemoveLocalKey, is_ready);
    }

    pub(super) fn is_fedora_by_default(&self) -> bool {
        match self.request.facts.default_kernel {
            DefaultKernel::Fedora | DefaultKernel::FedoraSinceThisStart => true,
            DefaultKernel::Cachyos | DefaultKernel::Unknown => false,
        }
    }

    pub(super) fn is_cachyos_by_default(&self) -> bool {
        self.request.facts.default_kernel == DefaultKernel::Cachyos
    }

    /// Whether the local key goes in this pass.
    pub(super) fn removes_key_now(&self) -> bool {
        self.now.contains(&Step::RemoveLocalKey)
    }

    /// Of the CachyOS kernels that are there, once this pass is done.
    pub(super) fn verdict(&self) -> Option<KernelVerdict> {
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
        let is_unsigned = self
            .request
            .signed()
            .is_some_and(|signed| signed != Signed::LocalKey);
        let comes_unsigned = self
            .wanted_kernel
            .is_some_and(|variant| self.has_to_install(variant))
            && !self.is_checked()
            && !self.has_local_key()
            && !self.is_repair();
        let is_to_sign = (is_unsigned || comes_unsigned)
            && will_have_key
            && !self.drops_local_key
            && !self.request.wish.refused.signing
            && !self.request.facts.has_no_kernel_to_sign
            && self.request.signatures != Signatures::Unknown;
        if is_to_sign && self.has_local_key() {
            self.now.push(Step::SignCachyos);
        } else if is_to_sign {
            self.later.push(Step::SignCachyos);
        }
        is_to_sign
    }

    /// The last thing to decide: all the rest is known.
    fn choose_kernel(&mut self) -> Startup {
        let is_to_sign = self.sign_cachyos();
        let verdict = self.verdict();
        let is_asked = self.wants_fedora();
        // Whatever is asked for, one that is refused does not start by default, unless the user
        // refuses the way back.
        let gives_way =
            verdict.is_some_and(is_refused) && !self.request.wish.refused.fedora_by_default;
        if (is_asked || gives_way)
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
        let is_usable = verdict == Some(KernelVerdict::Usable);
        // What this start has just prepared is not undone before the next one.
        let is_prepared = self.drops_local_key
            || self.request.facts.default_kernel == DefaultKernel::FedoraSinceThisStart
                && !self.request.wish.names_cachyos_default;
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
            if is_asked || self.leaves_default_kernel() {
                return on_fedora;
            }
            self.make_cachyos_default(is_ready && !is_prepared);
            return on_cachyos;
        }
        if is_asked {
            return on_fedora;
        }
        let will_be_usable = is_usable || is_to_sign || self.relies_on_local_key;
        if will_be_usable && self.takes_its_place_by_itself() && !self.leaves_default_kernel() {
            self.make_cachyos_default(is_usable && !is_prepared);
            return on_cachyos;
        }
        if self.is_cachyos_by_default() && !self.gives_way() {
            on_cachyos
        } else {
            on_fedora
        }
    }

    /// The user does not want the CachyOS kernel to take the default place, which it does not have,
    /// or it would never start.
    fn leaves_default_kernel(&self) -> bool {
        self.stays_unsigned()
            || self.request.facts.has_no_kernel_to_sign
            || self.request.wish.refused.cachyos_by_default
                && (!self.is_cachyos_by_default() || self.gives_way())
    }

    /// The user refuses the signature without which Secure Boot refuses the kernels that are there, or
    /// would refuse their next version.
    fn stays_unsigned(&self) -> bool {
        let request = self.request;
        request.wish.refused.signing
            && request.signed().is_some_and(|signed| {
                let verdict = request.verdict(signed, false);
                let is_left = verdict == KernelVerdict::Working && !self.is_cachyos_by_default();
                let is_unknown = verdict == KernelVerdict::Unknown && self.is_checked();
                signed != Signed::LocalKey && (is_refused(verdict) || is_left || is_unknown)
            })
    }

    /// By default, whatever else is installed.
    pub(super) fn wants_fedora(&self) -> bool {
        self.request.wish.kernel.is_some_and(|kernel| match kernel {
            KernelWish::Fedora | KernelWish::CachyosNextToFedora => true,
            KernelWish::Cachyos | KernelWish::NoCachyos => false,
        })
    }

    /// The kernel of Pixodrome that is there, if it is the one for this computer, whose card and
    /// firmware are known.
    fn takes_its_place_by_itself(&self) -> bool {
        let is_ours = match self.request.facts.cachyos {
            InstalledCachyos::Ours { variant, .. } => self.request.variant() == Ok(variant),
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
    pub(super) fn gives_way(&self) -> bool {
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
        if !is_possible
            || !self.has_driver_for_games()
            || self.relies_on_local_key
            || self.request.wish.protected_games == Some(GamesWish::NoEntry)
            || self.request.can_have_secure_boot().is_err()
        {
            return;
        }
        let leaves = self.request.facts.keys.local == LocalKey::Leaving;
        match self.request.unknown_key {
            UnknownKey::None => {
                let is_ready = !self.later.iter().any(|step| step.driver().is_some());
                self.add(Step::AddEacEntry, is_ready);
            }
            UnknownKey::Local | UnknownKey::Coming if self.drops_local_key || leaves => {
                self.later.push(Step::AddEacEntry);
            }
            UnknownKey::Coming | UnknownKey::Local | UnknownKey::Other | UnknownKey::Unknown => {}
        }
    }

    /// No unknown key keeps the driver "Protected Games" out, or it leaves.
    pub(super) fn is_free_for_games(&self) -> bool {
        self.drops_local_key
            || match self.request.unknown_key {
                UnknownKey::None | UnknownKey::Coming => true,
                UnknownKey::Local => self.request.facts.keys.local == LocalKey::Leaving,
                UnknownKey::Other | UnknownKey::Unknown => false,
            }
    }

    /// Theirs, or the free one.
    pub(super) fn has_driver_for_games(&self) -> bool {
        match self.driver {
            Some(driver) => !driver.is_built_here(),
            None => self.request.facts.driver == InstalledDriver::None,
        }
    }

    /// What is left to do to the driver that stays. The commands of one that is built here sign it
    /// anew: one that works, or perhaps, waits until the key that comes is accepted. Without such a
    /// key, nothing is done to it.
    fn complete_driver(&mut self) {
        let Some(driver) = self.driver.filter(|driver| self.is_to_complete(*driver)) else {
            return;
        };
        let step = Step::InstallDriver(driver);
        // While the local key leaves, it still rules "Protected Games" out.
        let is_ruled_out = !driver.is_built_here()
            && self.request.facts.keys.local == LocalKey::Leaving
            && !self.drops_local_key;
        if self.keeps_driver() && !is_ruled_out {
            self.now.push(step);
        } else if self.will_have_key_of(driver) {
            // One that Secure Boot refuses has nothing to lose: its own note says it.
            self.waits_for_key |= self.keeps_driver_as_is();
            self.later.push(step);
        }
    }

    /// Of this driver, which is there, once the next start has confirmed what it asks for.
    fn will_have_key_of(&self, driver: Driver) -> bool {
        if driver.is_built_here() {
            return self.relies_on_local_key;
        }
        // The local one that comes rules this driver out.
        let is_coming = self.request.unknown_key == UnknownKey::Coming && !self.drops_local_key;
        self.is_free_for_games()
            && !is_coming
            && (self.keeps_driver()
                || self.request.facts.keys.universal_blue == UniversalBlueKey::Requested)
    }

    /// The card displays nothing with its driver: the rest waits until it works.
    fn repair_first(&mut self) {
        let repair = self.now.iter().find_map(|step| step.driver());
        // The local key only leaves with the repair.
        let is_kernel_refused = self.request.signed().is_some_and(|signed| {
            let leaves = is_protected(repair) && self.removes_key_now();
            is_refused(self.request.verdict(signed, leaves))
        });
        let is_fedora_needed = is_protected(repair) || is_kernel_refused;
        let is_needed = |step: &Step| match step {
            Step::InstallDriver(_) => true,
            Step::EnrolLocalKey => repair.is_some_and(Driver::is_built_here),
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
        self.waits_for_key = false;
        // Nothing here repairs it: the user has to choose first.
        if repair.is_none() {
            self.later.clear();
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
        tell(self.can_play_on_request(), Note::ProtectedGamesOnRequest);
        tell(self.is_other_key_in_the_way(), Note::OtherUnknownKey);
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
                tell(
                    has_driver
                        && self.driver.is_none()
                        && request.signatures != Signatures::Unknown,
                    Note::ChooseDriver,
                );
            }
            InstalledDriver::RpmFusion { .. } => {
                tell(
                    !steps().any(|step| step.driver().is_some()),
                    Note::DriverKept,
                );
            }
            InstalledDriver::Unknown => {
                let is_doubt =
                    request.is_card_known() && !steps().any(|step| step.driver().is_some());
                tell(is_doubt, Note::DriverKept);
            }
            InstalledDriver::Ours { .. } => {}
        }
        tell(
            self.is_checked() && self.is_driver_refused(),
            Note::DriverRefused,
        );
        self.kernel_notes(&mut tell);
        match facts.older_kernel {
            OlderKernel::Kept => tell(!is_protected(self.driver), Note::OlderKernelKept),
            OlderKernel::Possible => {
                // To complete the one that works brings no other kernel.
                let is_new = |driver: &Driver| {
                    self.is_repair() || request.installed_driver() != Some(*driver)
                };
                let drivers = self.now.iter().filter_map(|step| step.driver());
                let builds = drivers.filter(is_new).any(Driver::is_built_here);
                tell(builds, Note::OlderKernelPossible);
            }
            OlderKernel::NotPossible => {}
            OlderKernel::LastUnfinished => {
                let is_told = self.is_repair() || is_protected(self.driver);
                tell(!is_told, Note::LastKernelUnfinished);
            }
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

    fn is_driver_refused(&self) -> bool {
        let request = self.request;
        let ours = request.installed_driver();
        request
            .installed_module()
            .is_some_and(|module| match module {
                Module::Refused => true,
                // The firmware takes its signature: when the kernel that refuses it is told, this is
                // the same cause. Only that of a driver built here is looked for.
                Module::RefusedByThisKernel => {
                    let is_told = match self.verdict() {
                        Some(KernelVerdict::Refused(refusal)) => match refusal {
                            KernelRefusal::NotSigned => false,
                            KernelRefusal::LosesKey
                            | KernelRefusal::RefusesDriver
                            | KernelRefusal::Unknown => true,
                        },
                        Some(
                            KernelVerdict::Usable | KernelVerdict::Working | KernelVerdict::Unknown,
                        )
                        | None => false,
                    };
                    !ours.is_some_and(Driver::is_built_here) || !is_told
                }
                // The kernel does not say, but nothing that could have signed it is there.
                Module::Unknown => ours.is_some_and(|driver| request.lacks_every_key(driver)),
                Module::Accepted | Module::NotYetUsed | Module::Missing => false,
            })
    }

    /// Whether the local key, which is there, is all that keeps the protected games out: the user can
    /// ask for them.
    fn can_play_on_request(&self) -> bool {
        let facts = self.request.facts;
        let is_there = match facts.keys.local {
            LocalKey::Enrolled | LocalKey::Replaced => true,
            LocalKey::Absent
            | LocalKey::Requested
            | LocalKey::Leaving
            | LocalKey::Unverified
            | LocalKey::Unknown => false,
        };
        is_there
            && self.is_checked()
            && facts.keys.other == Answer::No
            && !self.drops_local_key
            && self.request.wish.driver != Some(DriverWish::Unchanged)
            && self.request.wish.protected_games != Some(GamesWish::NoEntry)
            && self.has_what_the_entry_takes()
            && decide(facts, &self.wish_to_play()).is_ok()
    }

    /// Whether another unknown key keeps the entry of the protected games out, whatever becomes of
    /// the local one.
    fn is_other_key_in_the_way(&self) -> bool {
        let request = self.request;
        let facts = request.facts;
        if facts.keys.other != Answer::Yes {
            return false;
        }
        let without_keys = || Facts {
            keys: Keys {
                local: LocalKey::Absent,
                other: Answer::No,
                ..facts.keys
            },
            ..*facts
        };
        match facts.keys.local {
            LocalKey::Leaving => true,
            LocalKey::Requested | LocalKey::Unknown => request.wants_games,
            LocalKey::Absent | LocalKey::Enrolled | LocalKey::Replaced | LocalKey::Unverified => {
                let is_next = self.is_checked()
                    && request.wish.protected_games != Some(GamesWish::NoEntry)
                    && self.has_what_the_entry_takes()
                    && decide(&without_keys(), &self.wish_to_play()).is_ok();
                self.drops_local_key || request.wants_games || is_next
            }
        }
    }

    /// Next to all that this request asks for: also the key that the driver to complete brings.
    fn wish_to_play(&self) -> Wish {
        Wish {
            protected_games: Some(GamesWish::Play),
            local_key: self.request.wish.local_key || self.may_have_key_to_complete(),
            ..*self.request.wish
        }
    }

    fn has_what_the_entry_takes(&self) -> bool {
        match self.request.facts.eac_entry {
            EacEntry::Installed | EacEntry::Possible => true,
            EacEntry::NotPossible | EacEntry::Unknown => false,
        }
    }

    fn kernel_notes(&self, tell: &mut impl FnMut(bool, Note)) {
        let request = self.request;
        let installs = self.now.iter().any(|step| step.installs_cachyos());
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
            InstalledCachyos::Ours { .. } | InstalledCachyos::Other { .. } => {}
        }
        match self.verdict() {
            // It does not start at all.
            Some(KernelVerdict::Refused(refusal)) => {
                return tell(true, Note::KernelRefused(refusal));
            }
            Some(KernelVerdict::Unknown) => tell(self.is_checked(), Note::KernelUnknown),
            Some(KernelVerdict::Usable | KernelVerdict::Working) | None => {}
        }
        tell(is_protected(self.driver), Note::KernelWithoutDriver);
    }

    /// Whether the factory keys could come back if nothing changed: only what this computer already is
    /// counts, never what this decision would do. `decided/readiness.rs` knows what is left to run.
    fn is_ready(&self) -> bool {
        let facts = self.request.facts;
        let awaits_screen = match facts.keys.local {
            LocalKey::Requested | LocalKey::Leaving => true,
            LocalKey::Absent
            | LocalKey::Enrolled
            | LocalKey::Replaced
            | LocalKey::Unverified
            | LocalKey::Unknown => false,
        };
        let starts_fedora = facts.default_kernel == DefaultKernel::Fedora
            && facts.menu_follows_default == Answer::Yes;
        let is_kernel_ready = starts_fedora
            || match facts.cachyos {
                // One of another program perhaps has the default place.
                _ if facts.accepts_other_kernels != Answer::Yes => false,
                InstalledCachyos::None => true,
                InstalledCachyos::Unknown => false,
                InstalledCachyos::Ours { signed, .. } | InstalledCachyos::Other { signed } => {
                    match self.request.verdict(signed, self.drops_local_key) {
                        KernelVerdict::Usable => true,
                        // The key that signed them is known to stay.
                        KernelVerdict::Working => match facts.keys.local {
                            LocalKey::Unverified | LocalKey::Unknown => false,
                            LocalKey::Absent
                            | LocalKey::Requested
                            | LocalKey::Enrolled
                            | LocalKey::Replaced
                            | LocalKey::Leaving => true,
                        },
                        KernelVerdict::Refused(_) | KernelVerdict::Unknown => false,
                    }
                }
            };
        let is_driver_ready = match facts.driver {
            InstalledDriver::None => true,
            // Nothing uses one without a card.
            _ if facts.card == Card::NotNvidia => true,
            InstalledDriver::Unknown => false,
            // Without a known card, another driver was perhaps not looked for.
            InstalledDriver::Ours { module, .. } | InstalledDriver::RpmFusion { module } => {
                module == Module::Accepted && self.request.is_card_known()
            }
        };
        !facts.awaits_restart && !awaits_screen && is_kernel_ready && is_driver_ready
    }
}

pub(super) fn is_refused(verdict: KernelVerdict) -> bool {
    match verdict {
        KernelVerdict::Refused(_) => true,
        KernelVerdict::Usable | KernelVerdict::Working | KernelVerdict::Unknown => false,
    }
}

impl Step {
    /// The order of application: a key before what it signs, and the local key only leaves once the
    /// kernel and the driver do without it.
    pub(crate) fn place(&self) -> u8 {
        match self {
            Self::EnrolUniversalBlueKey => 0,
            Self::EnrolLocalKey => 1,
            Self::InstallDriver(_) => 2,
            Self::FedoraByDefault => 3,
            Self::RemoveLocalKey => 4,
            Self::SignCachyos => 5,
            Self::InstallCachyos(_) => 6,
            Self::CachyosByDefault => 7,
            Self::AddEacEntry => 8,
        }
    }
}
