//! What the user adds and refuses, in the words of the decision, and the decision for all of it that
//! this computer can do.

use super::{
    Contradiction, Decision, Driver, DriverWish, Entries, Facts, GamesWish, InstalledDriver,
    KernelWish, LocalKey, Refused, Startup, Step, Wish, decide,
};
use crate::{Answer, Choices};

/// The decision for what is possible here of a wish. The rest does not count, as if nobody had asked
/// for it, but the user has to know why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Followed {
    pub(crate) decision: Decision,
    pub(crate) left_out: Vec<(Part, Contradiction)>,
}

/// What a wish is made of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Part {
    LocalKey,
    Driver,
    ProtectedGames,
    Kernel,
}

impl Wish {
    /// Only about the kernel, the driver and the key: the other choices are for the rest of the plan.
    /// A role that the user cannot ask for by itself, such as the key of Universal Blue, changes
    /// nothing.
    pub(crate) fn new(
        entries: &Entries,
        facts: &Facts,
        choices: &Choices,
    ) -> Result<Self, Contradiction> {
        let steps = |ids: &[String]| -> Vec<Step> {
            let known = Step::ALL.into_iter();
            known
                .filter(|step| ids.contains(&entries.get(*step).id))
                .collect()
        };
        let (added, refused) = (steps(&choices.added), steps(&choices.refused));
        let asks = |step| added.contains(&step);
        let is_kernel = |steps: &[Step]| steps.iter().copied().any(is_install_of_cachyos);
        let refused_kernel = refused.iter().copied().find(|s| is_install_of_cachyos(*s));
        if let Some(kernel) = refused_kernel
            && asks(Step::CachyosByDefault)
        {
            return Err(Contradiction::NeedsRefused(kernel));
        }
        let kernel = match (
            is_kernel(&added),
            asks(Step::CachyosByDefault),
            asks(Step::FedoraByDefault),
        ) {
            (_, true, true) => return Err(Contradiction::TwoDefaultKernels),
            (true, false, true) => Some(KernelWish::CachyosNextToFedora),
            (true, _, false) | (false, true, false) => Some(KernelWish::Cachyos),
            (false, false, true) => Some(KernelWish::Fedora),
            (false, false, false) => refused_kernel.map(|_| KernelWish::NoCachyos),
        };
        let protected_games = if asks(Step::RemoveLocalKey) && has_key_to_remove(facts) {
            Some(GamesWish::Play)
        } else if asks(Step::AddEacEntry) {
            Some(GamesWish::Entry)
        } else {
            refused
                .contains(&Step::AddEacEntry)
                .then_some(GamesWish::NoEntry)
        };
        let mut wish = Self {
            driver: None,
            kernel,
            protected_games,
            local_key: asks(Step::EnrolLocalKey),
            names_cachyos_default: asks(Step::CachyosByDefault),
            has_no_kernel_to_sign: false,
            refused: Refused {
                cachyos: refused_kernel.is_some() && !is_kernel(&added),
                ..Refused::new(&refused)
            },
        };
        let install = |driver| Self {
            driver: Some(DriverWish::Install(driver)),
            ..Self::default()
        };
        // The one of another card does not count, unless it is the only one: its reason is then told.
        let named: Vec<_> = added.iter().filter_map(driver_of).collect();
        let mut possible = named
            .iter()
            .filter(|driver| decide(facts, &install(**driver)).is_ok());
        let first = possible.next();
        if possible.next().is_some() {
            return Err(Contradiction::TwoDrivers);
        }
        wish.driver = first
            .or(named.first())
            .map(|driver| DriverWish::Install(*driver));
        wish.refused.installed_driver = match facts.driver {
            InstalledDriver::Ours { driver, .. } => refused.contains(&Step::InstallDriver(driver)),
            InstalledDriver::None
            | InstalledDriver::RpmFusion { .. }
            | InstalledDriver::Unknown => false,
        };
        // To refuse one never brings another: it only counts if this one would come, or is there.
        let refused: Vec<_> = refused.iter().filter_map(driver_of).collect();
        let comes_with = |wish: &Self| {
            let followed = follow(facts, wish).ok()?;
            driver_of_goal(followed.decision.goal)
        };
        let is_named = first.is_some();
        let without = Self {
            driver: None,
            ..wish
        };
        let to_play = Self {
            protected_games: Some(GamesWish::Play),
            ..without
        };
        // Where none comes by itself, one could still come for the protected games.
        let by_itself = comes_with(&without).filter(|_| facts.driver == InstalledDriver::None);
        let is_refused = |driver: Option<Driver>| driver.is_some_and(|d| refused.contains(&d));
        if !is_named
            && !refused.is_empty()
            && (is_refused(comes_with(&without))
                || by_itself.is_none() && is_refused(comes_with(&to_play)))
        {
            // One that is not for here still has its reason to be told.
            wish.refused.other_driver = wish.driver.is_some();
            wish.driver = wish.driver.or(Some(DriverWish::Unchanged));
            if wish.protected_games == Some(GamesWish::Play) {
                return Err(Contradiction::ProtectedGamesNeedTheirDriver);
            }
        }
        Ok(wish)
    }
}

impl Refused {
    fn new(steps: &[Step]) -> Self {
        let has = |step| steps.contains(&step);
        Self {
            universal_blue_key: has(Step::EnrolUniversalBlueKey),
            local_key: has(Step::EnrolLocalKey),
            local_key_removal: has(Step::RemoveLocalKey),
            signing: has(Step::SignCachyos),
            fedora_by_default: has(Step::FedoraByDefault),
            cachyos_by_default: has(Step::CachyosByDefault),
            // It depends on what is asked for.
            cachyos: false,
            // Known with the computer.
            installed_driver: false,
            other_driver: false,
        }
    }
}

/// The local key, or what may be this key.
fn has_key_to_remove(facts: &Facts) -> bool {
    match facts.keys.local {
        LocalKey::Enrolled | LocalKey::Replaced | LocalKey::Leaving | LocalKey::Unverified => true,
        LocalKey::Absent | LocalKey::Requested => facts.keys.other == Answer::Undetermined,
        LocalKey::Unknown => true,
    }
}

fn is_install_of_cachyos(step: Step) -> bool {
    match step {
        Step::InstallCachyos(_) => true,
        Step::EnrolUniversalBlueKey
        | Step::EnrolLocalKey
        | Step::InstallDriver(_)
        | Step::FedoraByDefault
        | Step::SignCachyos
        | Step::CachyosByDefault
        | Step::RemoveLocalKey
        | Step::AddEacEntry => false,
    }
}

fn driver_of(step: &Step) -> Option<Driver> {
    match step {
        Step::InstallDriver(driver) => Some(*driver),
        Step::EnrolUniversalBlueKey
        | Step::EnrolLocalKey
        | Step::FedoraByDefault
        | Step::SignCachyos
        | Step::InstallCachyos(_)
        | Step::CachyosByDefault
        | Step::RemoveLocalKey
        | Step::AddEacEntry => None,
    }
}

fn driver_of_goal(goal: Startup) -> Option<Driver> {
    match goal {
        Startup::Fedora { driver } => driver,
        Startup::Cachyos { performance } => performance.map(Driver::Performance),
    }
}

/// Decides for all of this wish that is possible here. Only what contradicts itself is refused as a
/// whole: nothing says which part the user prefers.
pub(crate) fn follow(facts: &Facts, wish: &Wish) -> Result<Followed, Contradiction> {
    let mut wish = *wish;
    let mut left_out = Vec::new();
    // The driver first: it changes what the others need.
    for part in [
        Part::Driver,
        Part::Kernel,
        Part::LocalKey,
        Part::ProtectedGames,
    ] {
        let alone = part.of(&wish);
        let reason = decide(facts, &alone).err().and_then(|reason| {
            if is_only_here(reason, &wish) {
                return Some(reason);
            }
            // What this computer cannot do whatever its driver becomes contradicts nothing.
            let bare = Wish {
                driver: None,
                ..alone
            };
            let reason = decide(facts, &bare).err()?;
            is_obstacle(reason).then_some(reason)
        });
        if let Some(reason) = reason {
            wish = part.taken_out(&wish);
            left_out.push((part, reason));
        }
    }
    let decision = decide(facts, &wish)?;
    Ok(Followed { decision, left_out })
}

fn is_obstacle(reason: Contradiction) -> bool {
    match reason {
        Contradiction::NotPossibleHere(_) => true,
        Contradiction::CachyosNeedsPerformance
        | Contradiction::LocalKeyWithProtectedGames
        | Contradiction::CachyosWithProtectedDriver
        | Contradiction::PerformanceWithProtectedGames
        | Contradiction::ProtectedGamesNeedTheirDriver
        | Contradiction::NeedsRefused(_)
        | Contradiction::TwoDrivers
        | Contradiction::TwoDefaultKernels => false,
    }
}

/// Whether this comes from the computer, not from the rest of the wish.
fn is_only_here(reason: Contradiction, wish: &Wish) -> bool {
    let names_driver = wish.driver.is_some_and(|driver| match driver {
        DriverWish::Install(_) => true,
        DriverWish::Unchanged => false,
    });
    match reason {
        Contradiction::NotPossibleHere(_) => true,
        // The driver that is there stays: these need the other one, which nobody asked for.
        Contradiction::CachyosNeedsPerformance => true,
        Contradiction::LocalKeyWithProtectedGames => !names_driver,
        Contradiction::CachyosWithProtectedDriver
        | Contradiction::PerformanceWithProtectedGames
        | Contradiction::ProtectedGamesNeedTheirDriver
        | Contradiction::NeedsRefused(_)
        | Contradiction::TwoDrivers
        | Contradiction::TwoDefaultKernels => false,
    }
}

impl Part {
    /// This part alone, with the driver that the user names: it changes what the others need.
    fn of(self, wish: &Wish) -> Wish {
        let alone = Wish {
            driver: wish.driver,
            refused: wish.refused,
            ..Wish::default()
        };
        match self {
            Self::Driver => alone,
            Self::LocalKey => Wish {
                local_key: wish.local_key,
                ..alone
            },
            Self::ProtectedGames => Wish {
                protected_games: wish.protected_games,
                ..alone
            },
            Self::Kernel => Wish {
                kernel: wish.kernel,
                names_cachyos_default: wish.names_cachyos_default,
                ..alone
            },
        }
    }

    fn taken_out(self, wish: &Wish) -> Wish {
        let mut others = *wish;
        match self {
            Self::LocalKey => others.local_key = false,
            Self::Driver => {
                let is_refused = wish.refused.other_driver;
                others.driver = is_refused.then_some(DriverWish::Unchanged);
            }
            Self::ProtectedGames => others.protected_games = None,
            Self::Kernel => {
                others.names_cachyos_default = false;
                others.kernel = wish.kernel.and_then(|kernel| match kernel {
                    // The one of Fedora can still start by default.
                    KernelWish::CachyosNextToFedora => Some(KernelWish::Fedora),
                    KernelWish::Cachyos | KernelWish::Fedora | KernelWish::NoCachyos => None,
                });
            }
        }
        others
    }
}

#[cfg(test)]
mod tests {
    use super::super::proof::computers::ORDINARY;
    use super::super::simulated::CATALOGUE;
    use super::super::{
        Card, EacEntry, InstalledCachyos, Keys, Module, Obstacle, Processor, Series, Signed,
        Variant,
    };
    use super::*;

    const NVIDIA: Facts = Facts {
        card: Card::Nvidia(Series::Current),
        ..ORDINARY
    };
    const PROTECTED: Driver = Driver::Protected(Series::Current);
    const PERFORMANCE: Driver = Driver::Performance(Series::Current);

    fn wish(facts: &Facts, added: &[&str], refused: &[&str]) -> Result<Wish, Contradiction> {
        let ids = |ids: &[&str]| ids.iter().map(|id| (*id).to_owned()).collect();
        let choices = Choices {
            added: ids(added),
            refused: ids(refused),
        };
        Wish::new(&Entries::new(&CATALOGUE).unwrap(), facts, &choices)
    }

    fn with_local_key(facts: Facts) -> Facts {
        Facts {
            keys: Keys {
                local: LocalKey::Enrolled,
                ..facts.keys
            },
            ..facts
        }
    }

    #[test]
    fn each_choice_has_its_word_in_the_decision() {
        let facts = with_local_key(NVIDIA);
        let kernel = |added: &[&str]| wish(&facts, added, &[]).unwrap().kernel;
        assert_eq!(wish(&facts, &[], &[]), Ok(Wish::default()));
        // Of whatever variant: this computer has only one.
        assert_eq!(kernel(&["kernel-cachyos-lto"]), Some(KernelWish::Cachyos));
        assert_eq!(
            kernel(&["kernel-cachyos-default"]),
            Some(KernelWish::Cachyos)
        );
        assert_eq!(kernel(&["kernel-fedora-default"]), Some(KernelWish::Fedora));
        assert_eq!(
            kernel(&["kernel-cachyos-gcc", "kernel-fedora-default"]),
            Some(KernelWish::CachyosNextToFedora)
        );
        let games = |added: &[&str]| wish(&facts, added, &[]).unwrap().protected_games;
        assert_eq!(games(&["akmods-key-removal"]), Some(GamesWish::Play));
        assert_eq!(games(&["eac-boot-entry"]), Some(GamesWish::Entry));
        assert!(wish(&facts, &["secure-boot-mok"], &[]).unwrap().local_key);
        assert_eq!(
            wish(&facts, &["nvidia-driver"], &[]).unwrap().driver,
            Some(DriverWish::Install(PERFORMANCE))
        );
        // Not about the decision, or never asked for by itself.
        assert_eq!(
            wish(&facts, &["universal-blue-key"], &[]),
            Ok(Wish::default())
        );
        assert_eq!(wish(&facts, &["steam"], &["steam"]), Ok(Wish::default()));
    }

    #[test]
    fn without_the_local_key_its_removal_asks_for_nothing() {
        assert_eq!(
            wish(&ORDINARY, &["akmods-key-removal"], &[]),
            Ok(Wish::default())
        );
    }

    #[test]
    fn two_drivers_or_two_default_kernels_contradict_each_other() {
        assert_eq!(
            wish(&NVIDIA, &["nvidia-driver", "nvidia-signed"], &[]),
            Err(Contradiction::TwoDrivers)
        );
        let kernels = ["kernel-cachyos-default", "kernel-fedora-default"];
        assert_eq!(
            wish(&ORDINARY, &kernels, &[]),
            Err(Contradiction::TwoDefaultKernels)
        );
        // Those of the other series are not for this card.
        let drivers = ["nvidia-driver-580xx", "nvidia-signed"];
        assert_eq!(
            wish(&NVIDIA, &drivers, &[]).unwrap().driver,
            Some(DriverWish::Install(PROTECTED))
        );
    }

    #[test]
    fn what_is_refused_never_brings_something_else() {
        let driver = |facts: &Facts, refused| wish(facts, &[], &[refused]).unwrap().driver;
        // "Protected Games" would come: without it, the free driver stays.
        assert_eq!(
            driver(&NVIDIA, "nvidia-signed"),
            Some(DriverWish::Unchanged)
        );
        assert_eq!(driver(&NVIDIA, "nvidia-driver"), None);
        let refuses = |id| wish(&ORDINARY, &[], &[id]).unwrap();
        assert_eq!(
            refuses("kernel-cachyos-lto").kernel,
            Some(KernelWish::NoCachyos)
        );
        assert_eq!(
            refuses("eac-boot-entry").protected_games,
            Some(GamesWish::NoEntry)
        );
    }

    fn followed(facts: &Facts, added: &[&str]) -> Result<Followed, Contradiction> {
        follow(facts, &wish(facts, added, &[])?)
    }

    #[test]
    fn what_is_not_possible_here_is_left_out_with_its_reason() {
        let facts = Facts {
            processor: Processor::BelowV2,
            ..ORDINARY
        };
        let Followed { decision, left_out } =
            followed(&facts, &["kernel-cachyos-lto", "eac-boot-entry"]).unwrap();
        assert_eq!(
            left_out,
            [(
                Part::Kernel,
                Contradiction::NotPossibleHere(Obstacle::ProcessorTooOld)
            )]
        );
        assert_eq!(decision.now, [Step::AddEacEntry]);

        let facts = Facts {
            eac_entry: EacEntry::NotPossible,
            ..NVIDIA
        };
        let Followed { decision, left_out } = followed(&facts, &["eac-boot-entry"]).unwrap();
        assert_eq!(
            left_out,
            [(
                Part::ProtectedGames,
                Contradiction::NotPossibleHere(Obstacle::NoTpmOrIommu)
            )]
        );
        assert!(decision.now.contains(&Step::InstallDriver(PROTECTED)));

        // Not a contradiction with the other driver: this entry cannot come at all.
        let Followed { decision, left_out } =
            followed(&facts, &["nvidia-driver", "eac-boot-entry"]).unwrap();
        assert_eq!(left_out.len(), 1);
        assert!(decision.now.contains(&Step::EnrolLocalKey));
    }

    #[test]
    fn without_cachyos_the_kernel_of_fedora_still_starts_by_default() {
        let facts = Facts {
            driver: InstalledDriver::Ours {
                driver: PROTECTED,
                module: Module::Accepted,
            },
            cachyos: InstalledCachyos::Ours {
                variant: Variant::Gcc,
                signed: Signed::No,
            },
            default_kernel: super::super::DefaultKernel::Cachyos,
            ..NVIDIA
        };
        let Followed { decision, left_out } =
            followed(&facts, &["kernel-cachyos-gcc", "kernel-fedora-default"]).unwrap();
        assert_eq!(
            left_out,
            [(Part::Kernel, Contradiction::CachyosNeedsPerformance)]
        );
        assert!(decision.now.contains(&Step::FedoraByDefault));
    }

    #[test]
    fn what_contradicts_itself_is_refused_as_a_whole() {
        assert_eq!(
            followed(&NVIDIA, &["nvidia-signed", "kernel-cachyos-gcc"]),
            Err(Contradiction::CachyosWithProtectedDriver)
        );
        assert_eq!(
            followed(&NVIDIA, &["nvidia-driver", "eac-boot-entry"]),
            Err(Contradiction::PerformanceWithProtectedGames)
        );
    }
}
