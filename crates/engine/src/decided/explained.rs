//! What the user has to know of the kernel, the driver and the key: one explanation for each cause,
//! from the notes of the decision. The analysis only gives what they do not say: names, and what a check
//! found. What another answer would change is asked of the decision, with this answer.

use super::{Asked, Follower, NeedsDriver};
use crate::decision::{
    Card, Decision, DefaultKernel, Driver, Followed, InstalledCachyos, InstalledDriver,
    KernelRefusal, LocalKey, Module, Note, Series, Signed, Step, UniversalBlueKey, Variant,
};
use crate::driver_module::is_driver;
use crate::former_key::{FORMER_PERSONAL_KEY, FormerKeyStep, REBUILD_DRIVER_LOCALLY};
use crate::local_key_first::NextPass;
use crate::resolution::Selection;
use crate::role::LeftoverRole;
use crate::secure_boot::{RefusedKernels, installed_kernels};
use crate::states::{OlderKernel, Presence, Signer};
use crate::{
    Answer, FedoraDefault, Modification, OlderKernelPossible, REBUILD_DRIVER, StartingKernel,
    State, Warning, WayOut,
};

/// The order of the explanations: what keeps the computer from starting comes before what the user
/// can still choose, and the driver that Secure Boot refuses comes last, just before the plan.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Place {
    Module,
    StartupMenu,
    RefusedKernel,
    KeyFirst,
    Games,
    FactoryKeys,
    FormerKey,
    OtherKernels,
    Fedora,
    Card,
    Driver,
    LeftOut,
}

pub(super) struct Explained<'f, 'a, 'i> {
    pub(super) follower: &'f Follower<'a, 'i>,
    pub(super) decision: &'f Decision,
    /// What the plan retains, without what waits.
    pub(super) ready: &'f Selection<'a>,
    pub(super) next: Option<&'f NextPass<'a>>,
    pub(super) needs_driver: Option<NeedsDriver<'a>>,
    /// Those of `ready`, in the order of application.
    pub(super) order: &'f [&'a Modification],
}

impl<'a> Explained<'_, 'a, '_> {
    pub(super) fn warnings(&self) -> Vec<Warning> {
        let notes = self.decision.notes.iter();
        let mut all: Vec<_> = notes.filter_map(|note| self.warning(*note)).collect();
        // The plan only has the repair as soon as this module is missing, whatever driver it is.
        all.extend(self.missing_module().map(|w| (Place::Module, w)));
        all.extend(
            self.next
                .map(|next| (Place::KeyFirst, self.key_first(next))),
        );
        let needs_driver = self.needs_driver.as_ref();
        let needs_driver = needs_driver.and_then(|needs| self.kernel_needs_driver(needs));
        all.extend(needs_driver.map(|w| (Place::LeftOut, w)));
        let entry_later = self.entry_later();
        if entry_later.is_none() && self.waits_for_a_driver() {
            all.push((Place::Card, Warning::NvidiaFreeDriver));
        }
        all.extend(entry_later.map(|w| (Place::Games, w)));
        all.extend(self.refused_driver().map(|w| (Place::Driver, w)));
        all.extend(
            self.superseded_kernels()
                .into_iter()
                .map(|w| (Place::OtherKernels, w)),
        );
        for entry in self.ready.modifications() {
            all.extend(self.of_entry(entry).map(|w| (Place::Fedora, w)));
        }
        all.sort_by_key(|(place, _)| *place);
        all.into_iter().map(|(_, warning)| warning).collect()
    }

    fn warning(&self, note: Note) -> Option<(Place, Warning)> {
        let in_setup_mode = self.follower.facts.in_setup_mode();
        let (place, warning) = match note {
            Note::DefaultKernelIgnored { is_known } => {
                (Place::StartupMenu, self.default_kernel_ignored(is_known)?)
            }
            // The factory keys come back: whether they can says it too.
            Note::KernelRefused(_) if in_setup_mode => return None,
            Note::KernelRefused(refusal) => (Place::RefusedKernel, self.refused_kernels(refusal)),
            Note::KernelUnknown => (Place::RefusedKernel, self.unknown_kernels()?),
            Note::ProtectedGamesOnRequest => (Place::Games, self.games_on_request()),
            Note::OtherUnknownKey => {
                let id = self.follower.id(Step::AddEacEntry);
                (Place::Games, Warning::OtherUnknownKey { id })
            }
            Note::RestoreFactoryKeys if self.awaited().is_empty() => {
                let warning = Warning::TurnSecureBootBackOn {
                    erases: self.former_key(),
                    refused: self.refused(),
                };
                (Place::FactoryKeys, warning)
            }
            Note::RestoreFactoryKeys | Note::NotReadyForFactoryKeys => {
                let warning = Warning::NotReadyForSecureBoot {
                    modifications: self.not_ready(),
                    refused: self.refused(),
                };
                (Place::FactoryKeys, warning)
            }
            Note::FormerPersonalKey => (Place::FormerKey, self.former_personal_key()?),
            Note::KernelNotSigned => (Place::OtherKernels, self.unsigned_kernels()?),
            Note::KernelWithoutDriver => (Place::OtherKernels, self.kernel_without_driver()?),
            Note::OlderKernelPossible => (Place::Fedora, self.older_kernel_possible()?),
            Note::OlderKernelKept => (Place::Fedora, self.older_kernel_kept()?),
            Note::LastKernelUnfinished => (Place::Fedora, self.unfinished_driver()?),
            Note::CardTooOld => (Place::Card, Warning::NvidiaTooOld),
            // Of use when a driver comes: only one can.
            Note::TwoSeries if !self.brings_driver() => return None,
            Note::TwoSeries => (Place::Card, Warning::NvidiaTwoSeries),
            // Even that of a card that is gone keeps the free one out. Without its module, this is told.
            Note::ChooseDriver if self.is_repair() || self.has_any_driver() => return None,
            Note::ChooseDriver => (Place::Card, Warning::NvidiaFreeDriver),
            // The part above has the module, which the plan tells of any driver.
            Note::DriverModuleMissing
            // So does the next pass, with what waits for it.
            | Note::KeyFirst
            // [`Self::is_driver_refused`] knows more.
            | Note::DriverRefused
            // Each entry that needs the answer gives this reason, and nothing comes on a guess.
            | Note::CardUnlisted
            | Note::CardUnknown
            | Note::FirmwareUnknown
            // The leftovers say it.
            | Note::DriverKept => return None,
        };
        Some((place, warning))
    }

    pub(super) fn id(&self, step: Step) -> String {
        self.follower.id(step)
    }

    /// Whether the plan retains it, to run or done.
    pub(super) fn has(&self, step: Step) -> bool {
        self.ready.contains(&self.follower.entries.get(step).id)
    }

    /// Whether the plan runs it.
    pub(super) fn runs(&self, step: Step) -> bool {
        self.has(step) && self.state(step).to_run()
    }

    pub(super) fn state(&self, step: Step) -> State {
        let follower = self.follower;
        follower.analysis.state(follower.entries.get(step))
    }

    /// The driver that is there, whoever installed it.
    pub(super) fn installed_driver(&self) -> Option<(String, Option<Driver>)> {
        match self.follower.facts.driver {
            InstalledDriver::Ours { driver, .. } => {
                Some((self.id(Step::InstallDriver(driver)), Some(driver)))
            }
            InstalledDriver::RpmFusion { .. } => {
                let leftover = self.follower.entries.leftover(LeftoverRole::OtherDriver);
                Some((leftover.id.clone(), None))
            }
            InstalledDriver::None | InstalledDriver::Unknown => None,
        }
    }

    /// In this pass, for another reason than a repair, or in the next one.
    fn brings_driver(&self) -> bool {
        let runs = |driver: &Driver| self.runs(Step::InstallDriver(*driver));
        let waits = |next: &NextPass| next.waiting.iter().any(|m| is_driver(m));
        !self.is_repair() && DRIVERS.iter().any(runs) || self.next.is_some_and(waits)
    }

    /// Only what repairs the driver comes: the rest is told once it works.
    fn is_repair(&self) -> bool {
        self.follower.analysis.missing_module.is_some()
    }

    fn has_any_driver(&self) -> bool {
        let entry = |driver| self.follower.entries.get(Step::InstallDriver(driver));
        let is_there = |driver| self.follower.analysis.state_for_decision(entry(driver)).1;
        DRIVERS.into_iter().any(is_there)
    }

    /// The first driver only comes once the local key is gone, and nothing else says it.
    fn waits_for_a_driver(&self) -> bool {
        let mut later = self.decision.later.iter();
        let waits = later.any(|step| matches!(step, Step::InstallDriver(_)));
        let is_there = self.follower.facts.driver != InstalledDriver::None || self.has_any_driver();
        waits && self.next.is_none() && !is_there && !self.is_repair()
    }

    /// What the plan has of these drivers.
    fn planned_driver(&self, is_it: impl Fn(Driver) -> bool) -> Option<Driver> {
        let mut drivers = DRIVERS.into_iter();
        drivers.find(|driver| is_it(*driver) && self.has(Step::InstallDriver(*driver)))
    }

    /// The first of these that comes if the user adds it, the one of the present card first.
    fn protected_games(&self, asked: &[Asked<'a>]) -> Option<Vec<String>> {
        let installed = self.decision.goal.driver().map(Driver::series);
        let mut all = [Series::Current, Series::Legacy580];
        all.sort_by_key(|series| installed != Some(*series));
        let driver = all.map(Driver::Protected).into_iter().find(|driver| {
            let followed = self
                .follower
                .once_asked(asked, Step::InstallDriver(*driver));
            followed.is_some_and(|f| f.decision.goal.driver() == Some(*driver))
        })?;
        Some(vec![self.id(Step::InstallDriver(driver))])
    }

    fn missing_module(&self) -> Option<Warning> {
        let missing = self.follower.analysis.missing_module.as_ref()?;
        let repair = self.repair();
        let comes = |driver: &&Driver| {
            let step = Step::InstallDriver(**driver);
            let followed = self.follower.once_asked_again(step);
            followed.is_some_and(|f| f.decision.now.contains(&step))
        };
        let others = DRIVERS.iter().filter(|_| repair.is_none()).filter(comes);
        let drivers = others.map(|d| self.id(Step::InstallDriver(*d))).collect();
        let unfinished = self.follower.analysis.unfinished_driver.clone();
        Some(Warning::DriverModuleMissing {
            kernels: missing.kernels.clone(),
            repair,
            drivers,
            older_kernel: self.older_kernel(),
            unfinished: unfinished.filter(|u| u.starts.is_none()),
        })
    }

    /// The kernel in use has its driver.
    fn unfinished_driver(&self) -> Option<Warning> {
        let unfinished = self.follower.analysis.unfinished_driver.clone();
        Some(Warning::DriverUnfinished {
            unfinished: unfinished.filter(|u| u.starts.is_some())?,
            repair: self.repair(),
        })
    }

    /// The driver that this plan runs.
    fn repair(&self) -> Option<String> {
        let to_run = |driver: &&Driver| self.runs(Step::InstallDriver(**driver));
        let driver = DRIVERS.iter().find(to_run)?;
        Some(self.id(Step::InstallDriver(*driver)))
    }

    /// Nothing if none of the two is in this pass.
    fn default_kernel_ignored(&self, is_known: bool) -> Option<Warning> {
        let driver = self.planned_driver(|_| true);
        let choices = [Step::CachyosByDefault, Step::FedoraByDefault];
        let kernel_choice = choices.into_iter().find(|step| self.has(*step));
        (driver.is_some() || kernel_choice.is_some()).then(|| Warning::DefaultKernelIgnored {
            is_known,
            driver: driver.map(|driver| self.id(Step::InstallDriver(driver))),
            kernel_choice: kernel_choice.map(|step| self.id(step)),
        })
    }

    fn kernels(&self) -> Vec<String> {
        installed_kernels(self.follower.catalogue, self.follower.analysis)
    }

    /// Those that are there, or perhaps.
    pub(super) fn possible_kernels(&self) -> Vec<String> {
        let follower = self.follower;
        let mut kernels = self.kernels();
        let entries = follower.catalogue.modifications.iter();
        let unknown = entries.filter(|m| {
            let state = follower.analysis.state(m);
            m.is_cachyos_kernel() && !state.is_applied() && state != State::ToDo
        });
        kernels.extend(unknown.map(|m| m.id.clone()));
        let leftover = follower.entries.leftover(LeftoverRole::OtherCachyos);
        if follower.facts.cachyos == InstalledCachyos::Unknown && kernels.is_empty() {
            kernels.push(leftover.id.clone());
        }
        kernels
    }

    fn refused(&self) -> Option<RefusedKernels> {
        self.follower.refused_kernels(self.decision)
    }

    fn fedora_default(&self) -> FedoraDefault {
        if self.state(Step::FedoraByDefault) == State::Done {
            FedoraDefault::Done
        } else if self.has(Step::FedoraByDefault) {
            FedoraDefault::ToRun
        } else {
            FedoraDefault::LeftOut
        }
    }

    fn refused_kernels(&self, refusal: KernelRefusal) -> Warning {
        Warning::RefusedKernels {
            refused: RefusedKernels {
                kernels: self.kernels(),
                cause: refusal.into(),
            },
            fedora_default: self.fedora_default(),
            ways: self.ways_out(),
        }
    }

    fn unknown_kernels(&self) -> Option<Warning> {
        let kernels = self.possible_kernels();
        (!kernels.is_empty()).then(|| Warning::KernelsUnknown {
            kernels,
            fedora_default: self.fedora_default(),
        })
    }

    /// The driver for the NVIDIA card comes first: it decides what is displayed.
    fn ways_out(&self) -> Vec<WayOut> {
        let keys = &self.follower.facts.keys;
        let installed = self.installed_driver();
        let planned = self.planned_driver(|_| true);
        let is_settled = planned.is_some_and(|driver| {
            if driver.is_built_here() {
                keys.local == LocalKey::Enrolled || self.has(Step::EnrolLocalKey)
            } else {
                keys.universal_blue == UniversalBlueKey::Enrolled
                    || self.has(Step::EnrolUniversalBlueKey)
            }
        });
        let mut ways = Vec::new();
        if installed.is_some() {
            ways.extend(self.protected_games_way());
        }
        let signing = self.signing_way();
        if is_settled || installed.is_none() {
            ways.push(WayOut::StayOnFedora);
        } else if signing.is_none() {
            // If not, the same key signs both.
            let driver = installed.and_then(|(_, driver)| driver);
            ways.extend(driver.and_then(|driver| self.driver_signing_way(driver)));
        }
        ways.extend(signing.or_else(|| self.way_with_driver()));
        ways.push(WayOut::TurnSecureBootOff);
        ways
    }

    /// Nothing if the plan already has this driver.
    fn protected_games_way(&self) -> Option<WayOut> {
        if self.planned_driver(|d| !d.is_built_here()).is_some() {
            return None;
        }
        let add = self.protected_games(&self.follower.asked)?;
        Some(WayOut::ProtectedGames { add })
    }

    /// To have the CachyOS kernels signed with the local key, once it is enrolled: it signs the
    /// driver "Performance" too, and only this one goes with them.
    fn signing_way(&self) -> Option<WayOut> {
        let is_there = match self.follower.facts.keys.local {
            // That would cancel its removal.
            LocalKey::Enrolled | LocalKey::Leaving => true,
            LocalKey::Absent
            | LocalKey::Requested
            | LocalKey::Replaced
            | LocalKey::Unverified
            | LocalKey::Unknown => false,
        };
        let installed = self.installed_driver().and_then(|(_, driver)| driver);
        if is_there
            || self.has(Step::EnrolLocalKey)
            || installed.is_some_and(|driver| !driver.is_built_here())
            || self.planned_driver(|d| !d.is_built_here()).is_some()
        {
            return None;
        }
        let add = self.key_way(Step::EnrolLocalKey)?;
        Some(WayOut::SignKernels { add })
    }

    /// The same, for the kernel that the user asks for next to the driver "Protected Games": the other
    /// driver comes with it, signed too.
    fn way_with_driver(&self) -> Option<WayOut> {
        let needs = self.needs_driver.as_ref()?;
        let step = Step::InstallDriver(Driver::Performance(needs.series));
        let followed = self.follower.once_asked(&self.follower.asked, step)?;
        let brings_key = followed.decision.now.contains(&Step::EnrolLocalKey);
        let add = needs.additions(self);
        brings_key.then_some(WayOut::SignKernels { add })
    }

    /// Next to a kernel that Secure Boot refuses, it is one of the ways out.
    fn kernel_needs_driver(&self, needs: &NeedsDriver) -> Option<Warning> {
        let in_setup_mode = self.follower.facts.in_setup_mode();
        let is_told =
            self.refused().is_some() && !in_setup_mode && self.way_with_driver().is_some();
        // Installed, it may be retained without being asked for.
        if is_told || self.ready.modifications().any(|m| m.is_cachyos_kernel()) {
            return None;
        }
        let is_without = self.decision.notes.contains(&Note::KernelWithoutDriver);
        let is_told = self.decision.notes.contains(&Note::KernelUnknown) || self.is_repair();
        Some(Warning::KernelNeedsDriver {
            kernel: needs.kernel.id.clone(),
            applied: self.id(Step::InstallDriver(Driver::Protected(needs.series))),
            add: needs.additions(self),
            installed: match is_without && !is_told {
                true => self.possible_kernels(),
                false => Vec::new(),
            },
        })
    }

    /// What asks for this key by its name.
    fn key_way(&self, key: Step) -> Option<Vec<String>> {
        let followed = self.follower.once_asked(&self.follower.asked, key)?;
        followed
            .decision
            .now
            .contains(&key)
            .then(|| vec![self.id(key)])
    }

    /// To sign this driver, which is there, with the key that asking for it brings.
    fn driver_signing_way(&self, driver: Driver) -> Option<WayOut> {
        let step = Step::InstallDriver(driver);
        let followed = self.follower.once_asked(&self.follower.asked, step)?;
        followed
            .decision
            .now
            .contains(&key_of(driver))
            .then(|| WayOut::SignDriver {
                add: vec![self.id(step)],
            })
    }

    /// Where the key of the present driver waits for the same screen, this says it too.
    fn key_first(&self, next: &NextPass) -> Warning {
        let refused = self
            .installed_driver()
            .filter(|(id, driver)| self.is_driver_refused() && self.waits_for(next, id, *driver));
        Warning::LocalKeyFirst {
            key: next.key.id.clone(),
            waiting: next.waiting.iter().map(|m| m.id.clone()).collect(),
            kept: next.kept.iter().map(|id| id.to_string()).collect(),
            refused_driver: refused.map(|(id, _)| id),
            starts_on: self.starts_on(),
        }
    }

    /// What starts by default once this pass is applied, before anything of the next one.
    fn starts_on(&self) -> Option<StartingKernel> {
        let facts = &self.follower.facts;
        // Without a kernel of CachyOS, only one of another program could take the place: Secure Boot
        // starts none without a key of its own.
        if facts.cachyos == InstalledCachyos::None && facts.keys.other == Answer::No {
            return Some(StartingKernel::Fedora);
        }
        if facts.menu_follows_default != Answer::Yes {
            return None;
        }
        let chosen = if self.runs(Step::FedoraByDefault) {
            DefaultKernel::Fedora
        } else if self.runs(Step::CachyosByDefault) {
            DefaultKernel::Cachyos
        } else {
            facts.default_kernel
        };
        match chosen {
            DefaultKernel::Fedora | DefaultKernel::FedoraSinceThisStart => {
                Some(StartingKernel::Fedora)
            }
            DefaultKernel::Cachyos => self.starts_cachyos().then_some(StartingKernel::Cachyos),
            DefaultKernel::Unknown => None,
        }
    }

    /// Whether Secure Boot accepts, for certain, every kernel of CachyOS that is there.
    fn starts_cachyos(&self) -> bool {
        match self.follower.facts.cachyos {
            InstalledCachyos::Ours { signed, .. } | InstalledCachyos::Other { signed } => {
                match signed {
                    Signed::LocalKey => self.follower.facts.keys.local == LocalKey::Enrolled,
                    Signed::OtherMokKey | Signed::PersonalKey => true,
                    Signed::No | Signed::Unknown => false,
                }
            }
            InstalledCachyos::None | InstalledCachyos::Unknown => false,
        }
    }

    /// Whether the key of the next pass also ends the refusal of this driver, or brings another one.
    fn waits_for(&self, next: &NextPass, id: &str, driver: Option<Driver>) -> bool {
        let is_its_key = |driver| self.follower.entries.get(key_of(driver)).id == next.key.id;
        next.keeps(id)
            || driver.map_or(next.key.id == self.id(Step::EnrolLocalKey), is_its_key)
            || self.replacement(driver).is_some_and(is_its_key)
    }

    /// The driver of this pass whose commands replace the one that is there.
    fn replacement(&self, installed: Option<Driver>) -> Option<Driver> {
        let mut drivers = DRIVERS.into_iter();
        drivers.find(|driver| installed != Some(*driver) && self.runs(Step::InstallDriver(*driver)))
    }

    /// In Setup Mode, what the factory keys wait for says it.
    fn is_driver_refused(&self) -> bool {
        let follower = self.follower;
        if follower.facts.in_setup_mode() {
            return false;
        }
        let is_noted = self.decision.notes.contains(&Note::DriverRefused);
        let InstalledDriver::Ours { driver, module } = follower.facts.driver else {
            return is_noted;
        };
        let entry = follower.entries.get(Step::InstallDriver(driver));
        let is_kernel_told = || match self.refused().map(|refused| refused.cause) {
            Some(crate::KernelRefusal::NotSigned) | None => false,
            Some(_) => true,
        };
        match follower.analysis.signer(entry) {
            // Its signature is good: only the kernel in use refuses it.
            Some(Signer::Accepted) => is_noted && !is_kernel_told(),
            // The kernel in use is told too, but the one of Fedora would refuse this key as well.
            // The kernel in use does not answer, and the key of today is not enrolled either.
            Some(Signer::Another) => {
                let facts = &follower.facts;
                let is_replaced =
                    facts.has_secure_boot_on() && facts.keys.local == LocalKey::Replaced;
                is_noted
                    || module == Module::RefusedByThisKernel
                    || is_replaced && module == Module::Unknown
            }
            Some(Signer::Undetermined) | None => is_noted,
        }
    }

    /// A key that Secure Boot does not have signed this driver.
    pub(super) fn has_other_key(&self, driver: Driver) -> bool {
        let entry = self.follower.entries.get(Step::InstallDriver(driver));
        self.follower.analysis.signer(entry) == Some(Signer::Another)
    }

    fn refused_driver(&self) -> Option<Warning> {
        if !self.is_driver_refused() {
            return None;
        }
        let follower = self.follower;
        let keys = &follower.facts.keys;
        let (id, driver) = self.installed_driver()?;
        if self
            .next
            .is_some_and(|next| self.waits_for(next, &id, driver))
        {
            return None;
        }
        // Another program installed the leftover, but the same akmods builds and signs it.
        let is_built_here = driver.is_none_or(Driver::is_built_here);
        let key = driver.map_or(Step::EnrolLocalKey, key_of);
        let replacement = self.replacement(driver);
        // Or the one of the driver that replaces it.
        let planned_key = [Some(key), replacement.map(key_of)]
            .into_iter()
            .flatten()
            .find(|key| self.runs(*key));
        let has_key = match key {
            Step::EnrolUniversalBlueKey => keys.universal_blue == UniversalBlueKey::Enrolled,
            _ => keys.local == LocalKey::Enrolled,
        };
        let mut ways = Vec::new();
        if is_built_here {
            ways.extend(self.protected_games_way());
        }
        if planned_key.is_none() && !has_key && replacement.is_none() {
            ways.extend(match driver {
                Some(driver) => self.driver_signing_way(driver),
                // Nothing signs a leftover by itself.
                None => self.key_way(key).map(|add| WayOut::SignDriver { add }),
            });
        }
        // Nothing tells which key signed a leftover, except that Secure Boot refuses it. Of no use as
        // long as the present key is known not to be enrolled.
        let has_other_key = driver.is_none_or(|driver| self.has_other_key(driver));
        let rebuilds = has_other_key
            && is_built_here
            && replacement.is_none()
            && (has_key || keys.local == LocalKey::Unverified);
        let asks = planned_key.is_some()
            || (ways.iter()).any(|way| matches!(way, WayOut::SignDriver { .. }));
        if rebuilds {
            ways.push(WayOut::RebuildDriver {
                command: REBUILD_DRIVER,
            });
        }
        ways.push(WayOut::TurnSecureBootOff);
        Some(Warning::NvidiaKeyMissing {
            driver: id,
            keys: vec![self.id(key)],
            planned_key: planned_key.map(|key| self.id(key)),
            replaced_by: replacement.map(|driver| self.id(Step::InstallDriver(driver))),
            ways,
            rebuild_once_accepted: (is_built_here && asks && !rebuilds && replacement.is_none())
                .then_some(REBUILD_DRIVER),
        })
    }

    /// The driver, or else the removal of the local key: the decision brings all the rest.
    fn asks_to_play(&self, followed: Option<&Followed>) -> Vec<String> {
        let goal = followed.map_or(self.decision.goal, |f| f.decision.goal);
        let driver = goal.driver().filter(|driver| !driver.is_built_here());
        vec![self.id(driver.map_or(Step::RemoveLocalKey, Step::InstallDriver))]
    }

    fn games_on_request(&self) -> Warning {
        let follower = self.follower;
        let followed = follower.once_asked(&follower.asked, Step::RemoveLocalKey);
        Warning::ProtectedGamesOnRequest {
            add: self.asks_to_play(followed.as_ref()),
        }
    }

    /// The entry of the protected games comes one restart after the local key leaves. These games only
    /// start with Secure Boot, so nothing is promised without it.
    fn entry_later(&self) -> Option<Warning> {
        if !self.follower.facts.has_secure_boot_on() {
            return None;
        }
        if self.is_repair() {
            return None;
        }
        let leaves = self.has(Step::RemoveLocalKey)
            || self.follower.facts.keys.local == LocalKey::Leaving && self.next.is_none();
        let id = self.id(Step::AddEacEntry);
        let is_refused = self.follower.choices.refused.contains(&id);
        (leaves && !is_refused && self.decision.later.contains(&Step::AddEacEntry)).then(|| {
            Warning::EacEntryLater {
                id,
                after: self.id(Step::RemoveLocalKey),
                add: self.asks_to_play(None),
            }
        })
    }

    fn former_key(&self) -> Option<String> {
        let follower = self.follower;
        let mut leftovers = follower.catalogue.leftovers.iter();
        let leftover = leftovers.find(|l| l.id == FORMER_PERSONAL_KEY)?;
        let is_there = matches!(follower.analysis.presence(leftover), Presence::Found);
        is_there.then(|| leftover.id.clone())
    }

    /// Everything that this key signed first needs another signature: one step at a time.
    fn former_personal_key(&self) -> Option<Warning> {
        let follower = self.follower;
        let facts = &follower.facts;
        let leaves = facts.keys.local == LocalKey::Leaving || self.has(Step::RemoveLocalKey);
        let kernels = match facts.cachyos {
            InstalledCachyos::Ours { signed, .. } | InstalledCachyos::Other { signed }
                if [Signed::LocalKey, Signed::OtherMokKey].contains(&signed) && !leaves =>
            {
                Vec::new()
            }
            InstalledCachyos::None => Vec::new(),
            InstalledCachyos::Ours { .. }
            | InstalledCachyos::Other { .. }
            | InstalledCachyos::Unknown => self.possible_kernels(),
        };
        let has_protected = match facts.driver {
            InstalledDriver::Ours { driver, .. } => !driver.is_built_here(),
            InstalledDriver::None
            | InstalledDriver::RpmFusion { .. }
            | InstalledDriver::Unknown => false,
        };
        // The local key would end the protected games: it is not proposed next to their driver, even
        // for a kernel of no use with it.
        let driver = (!has_protected)
            .then(|| self.driver_of_former_key())
            .flatten();
        let has_key = facts.keys.local == LocalKey::Enrolled;
        let is_requested =
            facts.keys.local == LocalKey::Requested || self.runs(Step::EnrolLocalKey);
        let next = if !facts.has_secure_boot_on() {
            FormerKeyStep::TurnSecureBootOn
        } else if has_protected || kernels.is_empty() && driver.is_none() {
            FormerKeyStep::RestoreFactoryKeys
        } else if leaves {
            FormerKeyStep::KeepIt
        } else if !has_key && is_requested {
            FormerKeyStep::ConfirmLocalKey
        } else if !has_key {
            let add = vec![self.id(Step::EnrolLocalKey)];
            FormerKeyStep::AskForLocalKey { add }
        } else if !kernels.is_empty() {
            FormerKeyStep::SignKernels
        } else {
            FormerKeyStep::RebuildDriver {
                command: REBUILD_DRIVER_LOCALLY,
            }
        };
        Some(Warning::FormerPersonalKey {
            leftover: self.former_key()?,
            signed: kernels.into_iter().chain(driver).collect(),
            next,
        })
    }

    /// The driver built on this computer that is there, or perhaps, unless the local key signed it.
    fn driver_of_former_key(&self) -> Option<String> {
        let follower = self.follower;
        if follower.analysis.is_driver_signed_locally {
            return None;
        }
        match follower.facts.driver {
            InstalledDriver::None => None,
            InstalledDriver::Ours { .. } | InstalledDriver::RpmFusion { .. } => {
                self.installed_driver().map(|(id, _)| id)
            }
            InstalledDriver::Unknown => follower.unknown_driver(Driver::is_built_here),
        }
    }

    fn unsigned_kernels(&self) -> Option<Warning> {
        let variants = VARIANTS.into_iter().map(Step::InstallCachyos);
        let kernels: Vec<_> = variants
            .filter(|step| self.runs(*step))
            .map(|step| self.id(step))
            .collect();
        (!kernels.is_empty()).then_some(Warning::UnsignedKernels { kernels })
    }

    /// Those that the driver of the series 580 is not built for, next to the one that is: only the user
    /// removes them.
    fn superseded_kernels(&self) -> Vec<Warning> {
        let has_580 = match self.follower.facts.card {
            Card::Nvidia(Series::Legacy580) | Card::TwoSeries => true,
            Card::NotNvidia
            | Card::TooOld
            | Card::Nvidia(Series::Current)
            | Card::Unlisted
            | Card::Unknown => false,
        };
        let lts = Step::InstallCachyos(Variant::Lts);
        if !has_580 || !self.has(lts) {
            return Vec::new();
        }
        let others = [Variant::Lto, Variant::Gcc].map(Step::InstallCachyos);
        let others = others.into_iter().filter(|step| {
            let entry = self.follower.entries.get(*step);
            self.follower.analysis.is_applied(entry)
        });
        others
            .map(|step| Warning::SupersededKernel {
                installed: self.id(step),
                by: self.id(lts),
            })
            .collect()
    }

    fn kernel_without_driver(&self) -> Option<Warning> {
        let driver = self.decision.goal.driver()?;
        // The same kernels, whose signature is not known either.
        if self.decision.notes.contains(&Note::KernelUnknown)
            || self.is_repair()
            || self.needs_driver.is_some()
        {
            return None;
        }
        Some(Warning::KernelWithoutDriver {
            kernels: self.possible_kernels(),
            driver: self.id(Step::InstallDriver(driver)),
        })
    }

    /// In place of the driver that the user asks for, if so, and of its key.
    fn instead_of_driver(&self) -> Option<Vec<String>> {
        let mut asked = self.follower.asked.clone();
        let key = self.id(Step::EnrolLocalKey);
        asked.retain(|asked| !is_driver(asked.entry) && asked.entry.id != key);
        self.protected_games(&asked)
    }

    fn older_kernel(&self) -> Option<OlderKernelPossible> {
        let is_possible = self.decision.notes.contains(&Note::OlderKernelPossible);
        let driver = self.planned_driver(Driver::is_built_here)?;
        (is_possible && self.runs(Step::InstallDriver(driver))).then(|| OlderKernelPossible {
            driver: self.id(Step::InstallDriver(driver)),
            protected_games: self.instead_of_driver().unwrap_or_default(),
        })
    }

    /// The repair says it for itself: this driver lacks its module because of its kernel.
    fn older_kernel_possible(&self) -> Option<Warning> {
        let is_told = self.follower.analysis.missing_module.is_some();
        self.older_kernel()
            .filter(|_| !is_told)
            .map(Warning::OlderKernelPossible)
    }

    fn older_kernel_kept(&self) -> Option<Warning> {
        Some(Warning::KernelKept {
            kept: self.follower.analysis.kept_kernel.clone()?,
            protected_games: self.instead_of_driver().unwrap_or_default(),
        })
    }

    /// What the check of this entry found, that the user has to know before it runs.
    fn of_entry(&self, entry: &Modification) -> Option<Warning> {
        let analysis = self.follower.analysis;
        let id = entry.id.clone();
        let blocked_by = &analysis.eac_entry_blocked_by;
        if id == self.follower.entries.get(Step::AddEacEntry).id && !blocked_by.is_empty() {
            let options = blocked_by.clone();
            return Some(Warning::EacEntryBlocked { id, options });
        }
        Some(match analysis.older_kernel(entry)? {
            OlderKernel::Older { kernel, current } => Warning::OlderKernel {
                id,
                kernel: kernel.clone(),
                current: current.clone(),
            },
            OlderKernel::Unknown => Warning::UnknownKernel { id },
        })
    }
}

impl NeedsDriver<'_> {
    fn additions(&self, explained: &Explained) -> Vec<String> {
        let driver = explained.id(Step::InstallDriver(Driver::Performance(self.series)));
        vec![self.kernel.id.clone(), driver]
    }
}

pub(super) const DRIVERS: [Driver; 4] = [
    Driver::Performance(Series::Current),
    Driver::Performance(Series::Legacy580),
    Driver::Protected(Series::Current),
    Driver::Protected(Series::Legacy580),
];
const VARIANTS: [Variant; 3] = [Variant::Lto, Variant::Gcc, Variant::Lts];

/// What has Secure Boot accept this driver.
pub(super) fn key_of(driver: Driver) -> Step {
    match driver {
        Driver::Protected(_) => Step::EnrolUniversalBlueKey,
        Driver::Performance(_) => Step::EnrolLocalKey,
    }
}
