//! What ordinary computers get, to read before `proof.rs`, which goes through all of them.

use super::proof::computers::{ORDINARY, SETUP_MODE};
use super::{
    Card, Contradiction, DefaultKernel, Driver, DriverWish, EacEntry, Facts, Firmware, GamesWish,
    InstalledCachyos, InstalledDriver, KernelWish, Keys, LocalKey, Module, Note, Obstacle, Refusal,
    Refused, Series, Signed, Startup, Step, UniversalBlueKey, Variant, Wish, check, decide,
};
use crate::Answer;
use Series::{Current, Legacy580};
use Step::{
    AddEacEntry, CachyosByDefault, EnrolLocalKey, EnrolUniversalBlueKey, FedoraByDefault,
    InstallCachyos, InstallDriver, RemoveLocalKey, SignCachyos,
};

const PROTECTED: Driver = Driver::Protected(Current);
const PERFORMANCE: Driver = Driver::Performance(Current);

const NVIDIA: Facts = Facts {
    card: Card::Nvidia(Current),
    ..ORDINARY
};

const NOTHING: Wish = Wish {
    driver: None,
    kernel: None,
    protected_games: None,
    local_key: false,
    names_cachyos_default: false,
    refused: Refused::NOTHING,
};
const CACHYOS: Wish = Wish {
    kernel: Some(KernelWish::Cachyos),
    ..NOTHING
};
const GAMES: Wish = Wish {
    protected_games: Some(GamesWish::Play),
    ..NOTHING
};

const ENTRY: Wish = Wish {
    protected_games: Some(GamesWish::Entry),
    ..NOTHING
};

fn install(driver: Driver) -> Wish {
    Wish {
        driver: Some(DriverWish::Install(driver)),
        ..NOTHING
    }
}

fn with_driver(driver: Driver, module: Module) -> InstalledDriver {
    InstalledDriver::Ours { driver, module }
}

fn with_key(facts: Facts, local: LocalKey) -> Facts {
    Facts {
        keys: Keys {
            local,
            ..facts.keys
        },
        ..facts
    }
}

/// The goal, the steps to take now, and those of later.
#[track_caller]
fn assert_leads_to(facts: &Facts, wish: &Wish, goal: Startup, now: &[Step], later: &[Step]) {
    let decision = decide(facts, wish).unwrap();
    assert_eq!(
        (decision.goal, &decision.now[..], &decision.later[..]),
        (goal, now, later)
    );
}

fn fedora(driver: Driver) -> Startup {
    Startup::Fedora {
        driver: Some(driver),
    }
}

fn cachyos(performance: Option<Series>) -> Startup {
    Startup::Cachyos { performance }
}

#[test]
fn a_new_computer_gets_the_driver_that_secure_boot_accepts() {
    assert_leads_to(
        &NVIDIA,
        &NOTHING,
        fedora(PROTECTED),
        &[EnrolUniversalBlueKey, InstallDriver(PROTECTED), AddEacEntry],
        &[],
    );
    let off = Facts {
        firmware: Firmware::Off,
        ..NVIDIA
    };
    assert_leads_to(
        &off,
        &NOTHING,
        fedora(PERFORMANCE),
        &[InstallDriver(PERFORMANCE)],
        &[],
    );
    let nothing = Startup::Fedora { driver: None };
    assert_leads_to(&ORDINARY, &NOTHING, nothing, &[AddEacEntry], &[]);
}

#[test]
fn two_cards_of_two_series_get_the_current_driver_and_the_lts_kernel() {
    let two = Facts {
        card: Card::TwoSeries,
        firmware: Firmware::Off,
        ..ORDINARY
    };
    assert_leads_to(
        &two,
        &CACHYOS,
        cachyos(Some(Current)),
        &[
            InstallDriver(PERFORMANCE),
            InstallCachyos(Variant::Lts),
            CachyosByDefault,
        ],
        &[],
    );
    let older = Driver::Performance(Legacy580);
    assert_leads_to(
        &two,
        &install(older),
        fedora(older),
        &[InstallDriver(older)],
        &[],
    );
}

#[test]
fn a_cachyos_kernel_waits_for_the_local_key() {
    let kernel = [InstallCachyos(Variant::Gcc), CachyosByDefault];
    assert_leads_to(
        &NVIDIA,
        &CACHYOS,
        cachyos(Some(Current)),
        &[EnrolLocalKey, InstallDriver(PERFORMANCE)],
        &kernel,
    );
    let enrolled = Facts {
        driver: with_driver(PERFORMANCE, Module::Accepted),
        ..with_key(NVIDIA, LocalKey::Enrolled)
    };
    assert_leads_to(&enrolled, &CACHYOS, cachyos(Some(Current)), &kernel, &[]);
    assert_leads_to(
        &ORDINARY,
        &CACHYOS,
        cachyos(None),
        &[EnrolLocalKey],
        &[InstallCachyos(Variant::Lto), CachyosByDefault],
    );
}

#[test]
fn a_driver_that_works_waits_for_the_key_of_the_next_one() {
    let protected = |module| Facts {
        driver: with_driver(PROTECTED, module),
        ..NVIDIA
    };
    let wish = install(PERFORMANCE);
    let goal = fedora(PERFORMANCE);
    let driver = InstallDriver(PERFORMANCE);
    assert_leads_to(
        &protected(Module::Accepted),
        &wish,
        goal,
        &[EnrolLocalKey],
        &[driver],
    );
    // Secure Boot refuses it: nothing can be lost.
    assert_leads_to(
        &protected(Module::Refused),
        &wish,
        goal,
        &[EnrolLocalKey, driver],
        &[],
    );
    assert_eq!(
        check(&protected(Module::Accepted), &[EnrolLocalKey, driver]),
        Err(Refusal::AwaitingKey(driver))
    );
}

#[test]
fn the_local_key_leaves_for_the_protected_games() {
    let facts = Facts {
        driver: with_driver(PERFORMANCE, Module::Accepted),
        cachyos: InstalledCachyos::Ours {
            variant: Variant::Gcc,
            signed: Signed::LocalKey,
        },
        default_kernel: DefaultKernel::Cachyos,
        ..with_key(NVIDIA, LocalKey::Enrolled)
    };
    let leaves = [InstallDriver(PROTECTED), FedoraByDefault, RemoveLocalKey];
    // The key of the new driver first: the one that is there works.
    assert_leads_to(
        &facts,
        &GAMES,
        fedora(PROTECTED),
        &[EnrolUniversalBlueKey],
        &[&leaves[..], &[AddEacEntry]].concat(),
    );
    let mut known = facts;
    known.keys.universal_blue = UniversalBlueKey::Enrolled;
    assert_leads_to(&known, &GAMES, fedora(PROTECTED), &leaves, &[AddEacEntry]);
}

#[test]
fn asking_for_the_entry_alone_removes_and_replaces_nothing() {
    let off = Facts {
        firmware: Firmware::Off,
        ..NVIDIA
    };
    assert_leads_to(
        &off,
        &ENTRY,
        fedora(PROTECTED),
        &[InstallDriver(PROTECTED), AddEacEntry],
        &[],
    );
    let not_here = |facts, obstacle| {
        assert_eq!(
            decide(&facts, &ENTRY),
            Err(Contradiction::NotPossibleHere(obstacle))
        );
    };
    let built_here = Facts {
        driver: with_driver(PERFORMANCE, Module::Unknown),
        ..off
    };
    not_here(built_here, Obstacle::DriverBuiltHere);
    not_here(with_key(ORDINARY, LocalKey::Enrolled), Obstacle::LocalKey);
    let without_tpm = Facts {
        eac_entry: EacEntry::NotPossible,
        ..ORDINARY
    };
    not_here(without_tpm, Obstacle::NoTpmOrIommu);
}

#[test]
fn a_cachyos_kernel_can_come_next_to_the_one_of_fedora() {
    let wish = Wish {
        kernel: Some(KernelWish::CachyosNextToFedora),
        ..NOTHING
    };
    let off = Facts {
        firmware: Firmware::Off,
        ..ORDINARY
    };
    let on_fedora = Startup::Fedora { driver: None };
    let kernel = InstallCachyos(Variant::Lto);
    assert_leads_to(&off, &wish, on_fedora, &[kernel, AddEacEntry], &[]);
    assert_leads_to(&ORDINARY, &wish, on_fedora, &[EnrolLocalKey], &[kernel]);
}

/// Neither needs the local key.
#[test]
fn a_kernel_that_the_former_key_signed_goes_with_the_protected_games() {
    let facts = Facts {
        keys: Keys {
            personal: Answer::Yes,
            ..ORDINARY.keys
        },
        cachyos: InstalledCachyos::Ours {
            variant: Variant::Lto,
            signed: Signed::PersonalKey,
        },
        ..ORDINARY
    };
    let both = Wish {
        kernel: Some(KernelWish::Cachyos),
        ..ENTRY
    };
    let now = decide(&facts, &both).unwrap().now;
    assert_eq!(now, [CachyosByDefault, AddEacEntry]);
}

#[test]
fn a_kernel_that_secure_boot_refuses_leaves_its_place_until_it_is_signed() {
    let facts = Facts {
        cachyos: InstalledCachyos::Ours {
            variant: Variant::Lto,
            signed: Signed::No,
        },
        default_kernel: DefaultKernel::Cachyos,
        ..ORDINARY
    };
    let on_fedora = Startup::Fedora { driver: None };
    let steps = [FedoraByDefault, AddEacEntry];
    assert_leads_to(&facts, &NOTHING, on_fedora, &steps, &[]);
    let signs = Wish {
        local_key: true,
        ..NOTHING
    };
    assert_leads_to(
        &facts,
        &signs,
        cachyos(None),
        &[EnrolLocalKey, FedoraByDefault],
        &[SignCachyos, CachyosByDefault],
    );
}

/// The user may have lost the code of the MOK screen: the same request gives another one.
#[test]
fn a_key_that_is_asked_for_is_asked_again_until_the_restart() {
    let restarts = Facts {
        awaits_restart: true,
        ..NVIDIA
    };
    let facts = with_key(restarts, LocalKey::Requested);
    let key = Wish {
        local_key: true,
        ..NOTHING
    };
    assert!(decide(&facts, &key).unwrap().now.contains(&EnrolLocalKey));
    // Never without being asked.
    let by_itself = decide(&facts, &NOTHING).unwrap();
    assert!(!by_itself.now.contains(&EnrolLocalKey));

    let facts = Facts {
        driver: with_driver(PROTECTED, Module::NotYetUsed),
        keys: Keys {
            universal_blue: UniversalBlueKey::Requested,
            ..NVIDIA.keys
        },
        ..restarts
    };
    let now = decide(&facts, &NOTHING).unwrap().now;
    assert!(now.contains(&EnrolUniversalBlueKey));
}

/// The kernel of Fedora always starts: it does not wait for the module.
#[test]
fn a_refused_kernel_leaves_its_place_even_before_the_driver_is_repaired() {
    let facts = Facts {
        driver: with_driver(PERFORMANCE, Module::Missing),
        cachyos: InstalledCachyos::Ours {
            variant: Variant::Gcc,
            signed: Signed::No,
        },
        default_kernel: DefaultKernel::Cachyos,
        ..NVIDIA
    };
    let decision = decide(&facts, &NOTHING).unwrap();
    assert_eq!(decision.now, [FedoraByDefault]);
    assert!(decision.notes.contains(&Note::DriverModuleMissing));
}

#[test]
fn setup_mode_is_ready_once_nothing_would_be_refused() {
    let facts = Facts {
        firmware: SETUP_MODE,
        driver: with_driver(PERFORMANCE, Module::Refused),
        ..NVIDIA
    };
    let has_note = |facts: &Facts, note| decide(facts, &NOTHING).unwrap().notes.contains(&note);
    assert!(has_note(&facts, Note::DriverRefused));
    assert!(has_note(&facts, Note::NotReadyForFactoryKeys));
    let ready = Facts {
        driver: with_driver(PERFORMANCE, Module::Accepted),
        ..with_key(facts, LocalKey::Enrolled)
    };
    assert!(has_note(&ready, Note::RestoreFactoryKeys));
}

#[test]
fn what_contradicts_itself_or_this_computer_has_a_reason() {
    use Contradiction as No;
    let with = |facts: Facts, wish: Wish, expected| {
        assert_eq!(decide(&facts, &wish).unwrap_err(), expected);
    };
    let both = |driver, wish: Wish| Wish {
        driver: Some(DriverWish::Install(driver)),
        ..wish
    };
    let has_protected = Facts {
        driver: with_driver(PROTECTED, Module::Accepted),
        ..NVIDIA
    };
    let with_other_key = Facts {
        keys: Keys {
            other: Answer::Yes,
            ..NVIDIA.keys
        },
        ..NVIDIA
    };
    let off = Facts {
        firmware: Firmware::Off,
        ..NVIDIA
    };
    let key = Wish {
        local_key: true,
        ..NOTHING
    };
    with(
        NVIDIA,
        both(PROTECTED, CACHYOS),
        No::CachyosWithProtectedDriver,
    );
    with(has_protected, CACHYOS, No::CachyosNeedsPerformance);
    with(has_protected, key, No::LocalKeyWithProtectedGames);
    with(
        NVIDIA,
        both(PERFORMANCE, GAMES),
        No::PerformanceWithProtectedGames,
    );
    with(
        with_key(NVIDIA, LocalKey::Enrolled),
        Wish {
            driver: Some(DriverWish::Unchanged),
            ..GAMES
        },
        No::ProtectedGamesNeedTheirDriver,
    );
    let not_here = |facts, wish, obstacle| with(facts, wish, No::NotPossibleHere(obstacle));
    not_here(ORDINARY, install(PERFORMANCE), Obstacle::NoSuchCard);
    not_here(with_other_key, GAMES, Obstacle::OtherUnknownKey);
    not_here(off, key, Obstacle::NothingToSign);
}

/// A part of "Performance" lacks: its commands sign it anew, which waits for the key that the screen
/// confirms. Until then, the one that works stays as it is.
#[test]
fn a_driver_is_completed_once_its_key_is_accepted() {
    let with = |local, driver_to_complete| Facts {
        driver: with_driver(PERFORMANCE, Module::Accepted),
        driver_to_complete,
        ..with_key(NVIDIA, local)
    };
    let goal = fedora(PERFORMANCE);
    let itself = InstallDriver(PERFORMANCE);
    for left in [Answer::Yes, Answer::Undetermined] {
        let enrolled = with(LocalKey::Enrolled, left);
        assert_leads_to(&enrolled, &NOTHING, goal, &[itself], &[]);
        let off = Facts {
            firmware: Firmware::Off,
            ..with(LocalKey::Absent, left)
        };
        assert_leads_to(&off, &NOTHING, goal, &[itself], &[]);
        let replaced = with(LocalKey::Replaced, left);
        let asked = install(PERFORMANCE);
        assert_leads_to(&replaced, &asked, goal, &[EnrolLocalKey], &[itself]);
        let decision = decide(&replaced, &asked).unwrap();
        assert!(decision.notes.contains(&Note::KeyFirst));
        assert_eq!(decision.stays_as_is, None);
    }
    let whole = with(LocalKey::Enrolled, Answer::No);
    assert_leads_to(&whole, &NOTHING, goal, &[], &[]);
    let whole = decide(&with(LocalKey::Replaced, Answer::No), &install(PERFORMANCE)).unwrap();
    assert_eq!(whole.stays_as_is, Some(PERFORMANCE));
    assert_eq!(whole.later, []);
}

/// The user chose this driver before, and the unknown key is perhaps the one that signs it: it already
/// keeps the protected games out. Otherwise, no key comes that nobody asked for.
#[test]
fn a_driver_to_complete_asks_for_its_key_where_an_unknown_one_is_there() {
    let with = |local, other, personal| Facts {
        driver: with_driver(PERFORMANCE, Module::Accepted),
        driver_to_complete: Answer::Yes,
        keys: Keys {
            local,
            other,
            personal,
            ..NVIDIA.keys
        },
        ..NVIDIA
    };
    let goal = fedora(PERFORMANCE);
    let itself = InstallDriver(PERFORMANCE);
    for (local, other) in [
        (LocalKey::Unverified, Answer::Undetermined),
        (LocalKey::Replaced, Answer::No),
        (LocalKey::Absent, Answer::Yes),
    ] {
        let facts = with(local, other, Answer::No);
        assert_leads_to(&facts, &NOTHING, goal, &[EnrolLocalKey], &[itself]);
        // While this key comes, nothing proposes to go back to the protected games.
        let notes = decide(&facts, &NOTHING).unwrap().notes;
        assert_eq!(notes, [Note::KeyFirst], "{local:?}");
        // A warning about the personal key already says what to ask for.
        let former = with(local, other, Answer::Yes);
        assert_leads_to(&former, &NOTHING, goal, &[], &[]);
        let refuses = Wish {
            refused: Refused {
                local_key: true,
                ..Refused::NOTHING
            },
            ..NOTHING
        };
        assert_leads_to(&facts, &refuses, goal, &[], &[]);
        // The protected games take the driver and the key away.
        let playing = decide(&facts, &GAMES);
        assert!(playing.is_err() || !playing.unwrap().now.contains(&EnrolLocalKey));
    }
    let without = with(LocalKey::Absent, Answer::No, Answer::No);
    assert!(
        !decide(&without, &NOTHING)
            .unwrap()
            .now
            .contains(&EnrolLocalKey)
    );
    // Asked for, it needs the local key, even where the personal one signed it.
    let former = with(LocalKey::Absent, Answer::No, Answer::Yes);
    assert_leads_to(
        &former,
        &install(PERFORMANCE),
        goal,
        &[EnrolLocalKey],
        &[itself],
    );
}
