//! Every computer and every request, with a third description of what a computer does: neither
//! function is judged by its own rules.

pub(super) mod computers;

use super::{
    Card, Decision, DefaultKernel, Driver, DriverWish, EacEntry, Facts, Firmware, GamesWish,
    InstalledCachyos, InstalledDriver, KernelRefusal, KernelWish, LocalKey, Module, Note,
    OlderKernel, Processor, Refused, Series, Signed, Startup, Step, UniversalBlueKey, Variant,
    Wish, check, decide,
};
use crate::Answer;
use computers::{
    Doubts, ORDINARY, SETUP_MODE, all_drivers, all_kernels, all_keys, apply, awaits_restart,
    count_doubts, displays, exists, has_key_of, has_known_card_and_firmware, is_built, is_setup,
    next_start, possibilities, secure, starts, variant,
};
use std::collections::BTreeMap;
use std::fmt::Debug;
use std::sync::Mutex;

const CURRENT: Card = Card::Nvidia(Series::Current);
const LEGACY: Card = Card::Nvidia(Series::Legacy580);

/// Everything that can be asked for, about these series.
pub(super) fn all_wishes(series: &[Series]) -> Vec<Wish> {
    let mut drivers = vec![None, Some(DriverWish::Unchanged)];
    for &series in series {
        for driver in [Driver::Protected(series), Driver::Performance(series)] {
            drivers.push(Some(DriverWish::Install(driver)));
        }
    }
    let kernels = [
        None,
        Some(KernelWish::Cachyos),
        Some(KernelWish::CachyosNextToFedora),
        Some(KernelWish::Fedora),
        Some(KernelWish::NoCachyos),
    ];
    let mut all = Vec::new();
    for &driver in &drivers {
        for kernel in kernels {
            for protected_games in [None, Some(GamesWish::Play), Some(GamesWish::Entry)] {
                for local_key in [false, true] {
                    all.push(Wish {
                        driver,
                        kernel,
                        protected_games,
                        local_key,
                        ..Wish::default()
                    });
                }
            }
        }
    }
    all
}

/// The computers with these cards and firmwares, whatever is installed and enrolled.
fn all_computers(
    processor: Processor,
    cards: &[Card],
    firmwares: &[Firmware],
    doubts: Doubts,
) -> Vec<Facts> {
    let mut all = Vec::new();
    for &card in cards {
        let kernels = all_kernels(processor, card, doubts);
        for &firmware in firmwares {
            for keys in all_keys(doubts) {
                for driver in all_drivers(card, doubts) {
                    for &(cachyos, default_kernel) in &kernels {
                        let awaits_restart = default_kernel == DefaultKernel::FedoraSinceThisStart;
                        let facts = Facts {
                            processor,
                            card,
                            firmware,
                            keys,
                            driver,
                            cachyos,
                            default_kernel,
                            awaits_restart,
                            ..ORDINARY
                        };
                        if !exists(&facts) {
                            continue;
                        }
                        all.push(facts);
                        // Their files are perhaps no longer in /boot.
                        let is_unsigned = matches!(
                            cachyos,
                            InstalledCachyos::Ours {
                                signed: Signed::No,
                                ..
                            } | InstalledCachyos::Other { signed: Signed::No }
                        );
                        if is_unsigned && keys.local == LocalKey::Enrolled {
                            all.push(Facts {
                                has_no_kernel_to_sign: true,
                                ..facts
                            });
                        }
                        // It perhaps starts one of another program.
                        if is_setup(&facts) && default_kernel == DefaultKernel::Unknown {
                            all.push(Facts {
                                accepts_other_kernels: Answer::No,
                                ..facts
                            });
                        }
                    }
                }
            }
        }
    }
    all.into_iter().flat_map(with_driver_to_complete).collect()
}

/// As it is, then with something left to do to its driver of Pixodrome, and perhaps. Without a known
/// card or firmware, its entry is not for this computer: nothing is.
fn with_driver_to_complete(facts: Facts) -> impl Iterator<Item = Facts> {
    let is_for_here = match facts.driver {
        InstalledDriver::Ours { driver, .. } => {
            let is_available = is_built(driver) || facts.firmware != Firmware::NoSecureBoot;
            is_available && has_known_card_and_firmware(&facts)
        }
        InstalledDriver::None | InstalledDriver::RpmFusion { .. } | InstalledDriver::Unknown => {
            false
        }
    };
    let others = [Answer::Yes, Answer::Undetermined].into_iter();
    let others = others.filter(move |_| is_for_here);
    let others = others.map(move |driver_to_complete| Facts {
        driver_to_complete,
        ..facts
    });
    std::iter::once(facts).chain(others)
}

/// The computers of all the tests below.
pub(super) fn every_computer(doubts: Doubts) -> Vec<Facts> {
    let firmwares = [
        Firmware::On,
        SETUP_MODE,
        Firmware::Off,
        Firmware::NoSecureBoot,
        Firmware::Unknown,
    ];
    let cards = [
        Card::NotNvidia,
        Card::TooOld,
        CURRENT,
        LEGACY,
        Card::TwoSeries,
        Card::Unlisted,
        Card::Unknown,
    ];
    all_computers(Processor::V3, &cards, &firmwares, doubts)
}

/// Goes through every request on each computer, on several cores, and gives the number of
/// situations. Each rule that is broken is told once, with how often and an example.
fn prove_all(computers: &[Facts], wishes: &[Wish]) -> usize {
    prove_with(computers, |facts, tell| prove(facts, wishes, tell));
    computers.len() * wishes.len()
}

fn prove_with(computers: &[Facts], prove: impl Fn(&Facts, &dyn Fn(&str, &dyn Debug)) + Sync) {
    let cores = std::thread::available_parallelism().map_or(1, usize::from);
    let broken = Mutex::new(BTreeMap::<String, (usize, String)>::new());
    let prove_one = |facts: &Facts| {
        prove(facts, &|rule, example| {
            let mut broken = broken.lock().unwrap();
            let example = || format!("{facts:?}\n{example:?}");
            let (count, _) = broken
                .entry(rule.to_string())
                .or_insert_with(|| (0, example()));
            *count += 1;
        });
    };
    std::thread::scope(|scope| {
        for part in computers.chunks(computers.len().div_ceil(cores).max(1)) {
            scope.spawn(|| part.iter().for_each(prove_one));
        }
    });
    let broken = broken.into_inner().unwrap();
    assert!(broken.is_empty(), "{broken:#?}");
}

fn accepts_driver(facts: &Facts) -> bool {
    match facts.driver {
        InstalledDriver::Ours { module, .. } | InstalledDriver::RpmFusion { module } => {
            module == Module::Accepted
        }
        InstalledDriver::None | InstalledDriver::Unknown => false,
    }
}

fn comes_alone(steps: &[Step]) -> bool {
    steps.iter().all(|step| *step == Step::AddEacEntry)
}

/// All the rules, for every request on this computer.
fn prove(facts: &Facts, wishes: &[Wish], tell: &dyn Fn(&str, &dyn Debug)) {
    // Several requests lead to the same steps: what these do is only looked at once.
    let mut proved: Vec<Vec<Step>> = Vec::new();
    let possibilities = possibilities(facts);
    for wish in wishes {
        let Ok(decision) = decide(facts, wish) else {
            if let Err(rule) = stays_possible(facts, wish) {
                tell(rule, wish);
            }
            continue;
        };
        if !proved.contains(&decision.now) {
            if let Err(refusal) = check(facts, &decision.now) {
                tell(
                    &format!("the root helper refuses: {refusal:?}"),
                    &(wish, &decision),
                );
            }
            for computer in &possibilities {
                // Root finds out what the user could not read.
                let is_other_key =
                    facts.keys.other != Answer::Yes && computer.keys.other == Answer::Yes;
                if check(computer, &decision.now).is_err() && !is_other_key {
                    tell(
                        "the root helper refuses what it knows better",
                        &(wish, &decision),
                    );
                }
                if let Err(rule) = keeps_working(computer, &decision.now) {
                    tell(rule, &(wish, &decision));
                }
            }
            proved.push(decision.now.clone());
        }
        let rules = [
            follows_rules(facts, wish, &decision),
            completes_driver(facts, wish, &decision),
            completes_driver_next(facts, &possibilities, wish, &decision),
            is_careful(facts, &possibilities, wish, &decision),
            waits_for_restart(facts, wish, &decision),
            ends(facts, wish, &decision),
        ];
        for rule in rules {
            if let Err(rule) = rule {
                tell(rule, &(wish, &decision));
            }
        }
    }
}

/// What nobody may lose, after each step and whatever becomes of the MOK screen.
pub(super) fn keeps_working(computer: &Facts, steps: &[Step]) -> Result<(), &'static str> {
    // Secure Boot that was only off is another request: see `prepares_secure_boot`.
    let secured = |facts: &Facts| {
        if is_setup(computer) {
            secure(facts)
        } else {
            *facts
        }
    };
    for is_confirmed in [true, false] {
        let without = next_start(computer, &[], is_confirmed);
        let must_display = displays(&without);
        let must_start = starts(&without);
        let must_start_secured = starts(&secured(&without));
        for count in 1..=steps.len() {
            let next = next_start(computer, &steps[..count], is_confirmed);
            if must_start && !starts(&next) {
                return Err("no longer starts");
            }
            if must_start_secured && !starts(&secured(&next)) {
                return Err("no longer starts once Secure Boot is on");
            }
        }
        let next = next_start(computer, steps, is_confirmed);
        if must_display && !displays(&next) {
            return Err("loses its driver");
        }
    }
    Ok(())
}

/// What one decision says by itself.
fn follows_rules(facts: &Facts, wish: &Wish, decision: &Decision) -> Result<(), &'static str> {
    let now = &decision.now;
    let has_note = |note: Note| decision.notes.contains(&note);
    let is_checked = facts.firmware == Firmware::On || is_setup(facts);

    // A kernel that Secure Boot refuses, for certain. The plan never moves one of another program: in
    // Setup Mode, the factory keys wait.
    let is_ours = facts.accepts_other_kernels == Answer::Yes;
    if is_checked && is_ours && !wish.refused.fedora_by_default {
        for is_confirmed in [true, false] {
            let next = next_start(facts, now, is_confirmed);
            let is_known =
                match next.cachyos {
                    InstalledCachyos::Ours { signed, .. } | InstalledCachyos::Other { signed } => {
                        signed != Signed::Unknown && next.keys.personal != Answer::Undetermined
                    }
                    InstalledCachyos::None | InstalledCachyos::Unknown => false,
                } && !matches!(next.keys.local, LocalKey::Unverified | LocalKey::Unknown);
            if is_known && !starts(&secure(&next)) {
                return Err("a refused kernel keeps the default place");
            }
        }
    }

    // What the user refuses.
    let steps = || now.iter().chain(&decision.later);
    if wish.kernel == Some(KernelWish::NoCachyos)
        && steps().any(|step| matches!(step, Step::InstallCachyos(_) | Step::CachyosByDefault))
        || wish.driver == Some(DriverWish::Unchanged)
            && steps().any(|step| {
                matches!(step, Step::InstallDriver(driver)
                    if !matches!(facts.driver, InstalledDriver::Ours { driver: there, .. } if there == *driver))
            })
        || steps().any(|step| wish.refused.has(*step))
    {
        return Err("what the user refuses comes");
    }

    let installs_kernel = now
        .iter()
        .any(|step| matches!(step, Step::InstallCachyos(_)));
    if installs_kernel && is_checked && facts.keys.local != LocalKey::Enrolled {
        return Err("a kernel comes before its key");
    }

    if facts.has_no_kernel_to_sign
        && steps().any(|step| matches!(step, Step::SignCachyos | Step::CachyosByDefault))
    {
        return Err("a kernel without a file is to be signed, or to start by default");
    }

    let relies_on_local_key = facts.keys.local == LocalKey::Enrolled
        || facts.keys.local == LocalKey::Requested
        || now.contains(&Step::EnrolLocalKey);
    if now.contains(&Step::AddEacEntry) && relies_on_local_key {
        return Err("the entry of the protected games comes next to the local key");
    }

    // What the user does not ask for.
    let asks_for_key = wish.local_key
        || matches!(
            wish.kernel,
            Some(KernelWish::Cachyos | KernelWish::CachyosNextToFedora)
        )
        || matches!(
            wish.driver,
            Some(DriverWish::Install(Driver::Performance(_)))
        );
    let brings_key = !asks_for_key && brings_local_key(facts, wish, decision);
    if !asks_for_key && now.contains(&Step::EnrolLocalKey) != brings_key {
        return Err(if brings_key {
            "the driver to complete never gets its key"
        } else {
            "nobody asked for the local key"
        });
    }
    let new_driver = steps().find_map(|step| {
        if let Step::InstallDriver(driver) = step {
            Some(*driver)
        } else {
            None
        }
    });
    let asks_for_driver = matches!(wish.driver, Some(DriverWish::Install(_)))
        || wish.protected_games == Some(GamesWish::Play);
    if let Some(driver) = new_driver
        && !asks_for_driver
    {
        let is_free = match facts.driver {
            InstalledDriver::None => true,
            InstalledDriver::Ours {
                driver: installed,
                module,
            } => {
                let is_to_complete = facts.driver_to_complete != Answer::No;
                installed == driver && (module == Module::Missing || is_to_complete)
            }
            InstalledDriver::RpmFusion { .. } | InstalledDriver::Unknown => false,
        };
        if !is_free {
            return Err("nobody asked to replace the driver");
        }
        if !has_known_card_and_firmware(facts) {
            return Err("a driver comes in doubt");
        }
        let next = next_start(facts, now, true);
        if is_checked
            && now.contains(&Step::InstallDriver(driver))
            && !accepts_driver(&secure(&next))
        {
            return Err("Secure Boot would refuse the driver that comes");
        }
    }
    // Only by the kernel in use: the same cause is perhaps told of this kernel.
    let is_told_of_kernel = decision.notes.iter().any(
        |note| matches!(note, Note::KernelRefused(refusal) if *refusal != KernelRefusal::NotSigned),
    );
    let is_refused = match facts.driver {
        InstalledDriver::Ours { module, .. } => {
            module == Module::Refused || module == Module::RefusedByThisKernel && !is_told_of_kernel
        }
        InstalledDriver::RpmFusion { module } => {
            matches!(module, Module::Refused | Module::RefusedByThisKernel)
        }
        InstalledDriver::None | InstalledDriver::Unknown => false,
    };
    if is_refused && is_checked && !has_note(Note::DriverRefused) {
        return Err("nothing says that the driver is refused");
    }

    // In Setup Mode, "all is ready" is a promise.
    if has_note(Note::RestoreFactoryKeys) {
        for is_confirmed in [true, false] {
            let next = secure(&next_start(facts, &[], is_confirmed));
            if !starts(&next) || displays(facts) && !displays(&next) {
                return Err("the factory keys were not to come back yet");
            }
        }
    }
    Ok(())
}

/// Whether the local key comes although this request does not ask for it: the user chose "Performance"
/// before, something is left to do to it, and an unknown key is perhaps the one that signs it. Never next
/// to the personal key, nor for a driver that is refused.
fn brings_local_key(facts: &Facts, wish: &Wish, decision: &Decision) -> bool {
    let keys = &facts.keys;
    let has_unknown_key = match keys.local {
        // Perhaps the local one, the one of before, or a list that nobody can read.
        LocalKey::Unverified | LocalKey::Replaced | LocalKey::Unknown => true,
        LocalKey::Absent => keys.other != Answer::No,
        // Asked for, accepted, or the user wants it to leave.
        LocalKey::Requested | LocalKey::Enrolled | LocalKey::Leaving => false,
    };
    let InstalledDriver::Ours { driver, module } = facts.driver else {
        return false;
    };
    has_unknown_key
        && keys.personal != Answer::Yes
        && (facts.firmware == Firmware::On || is_setup(facts))
        && is_built(driver)
        && !matches!(module, Module::Refused | Module::Missing)
        && facts.driver_to_complete != Answer::No
        && decision.goal.driver() == Some(driver)
        && !wish.refused.installed_driver
        && !wish.refused.local_key
}

/// What is left to do to the driver never makes something else impossible. One that the user asks for
/// needs its key: to refuse it is to refuse the driver.
fn stays_possible(facts: &Facts, wish: &Wish) -> Result<(), &'static str> {
    let whole = Facts {
        driver_to_complete: Answer::No,
        ..*facts
    };
    let InstalledDriver::Ours { driver, .. } = facts.driver else {
        return Ok(());
    };
    let needs_refused = wish.refused.local_key && wish.driver == Some(DriverWish::Install(driver));
    if !needs_refused && decide(&whole, wish).is_ok() {
        return Err("the key of the driver to complete makes a request impossible");
    }
    Ok(())
}

/// The key that comes for the driver is of use: once it is confirmed, the same request completes it,
/// whatever this computer turns out to be.
fn completes_driver_next(
    facts: &Facts,
    possibilities: &[Facts],
    wish: &Wish,
    decision: &Decision,
) -> Result<(), &'static str> {
    let InstalledDriver::Ours { driver, .. } = facts.driver else {
        return Ok(());
    };
    let step = Step::InstallDriver(driver);
    if !decision.now.contains(&Step::EnrolLocalKey) || !decision.later.contains(&step) {
        return Ok(());
    }
    for computer in possibilities {
        let next = next_start(computer, &decision.now, true);
        let is_whole = next.driver_to_complete == Answer::No;
        let comes = decide(&next, wish).is_ok_and(|next| next.now.contains(&step));
        if !is_whole && !comes {
            return Err("the key is confirmed, and the driver is not completed");
        }
    }
    Ok(())
}

/// What is left to do to the driver that is there comes now, or is announced: never both done and left,
/// and never at the price of the one that works.
fn completes_driver(facts: &Facts, wish: &Wish, decision: &Decision) -> Result<(), &'static str> {
    let InstalledDriver::Ours { driver, module } = facts.driver else {
        return Ok(());
    };
    let step = Step::InstallDriver(driver);
    let (is_now, is_later) = (decision.now.contains(&step), decision.later.contains(&step));
    if module == Module::Missing {
        let without = Facts {
            driver_to_complete: Answer::No,
            ..*facts
        };
        return if decide(&without, wish).as_ref() == Ok(decision) {
            Ok(())
        } else {
            Err("a missing module is not all that matters")
        };
    }
    if facts.driver_to_complete == Answer::No {
        return if is_now || is_later {
            Err("a driver that is whole is applied again")
        } else {
            Ok(())
        };
    }
    if decision.stays_as_is.is_some() || decision.kept.contains(&step) && !is_later {
        return Err("a driver to complete has nothing left to do");
    }
    let stays = match decision.goal {
        Startup::Fedora { driver: goal } => goal == Some(driver),
        Startup::Cachyos { performance } => performance.map(Driver::Performance) == Some(driver),
    };
    if !stays || wish.refused.installed_driver {
        return if is_now || is_later {
            Err("a driver that leaves, or that the user refuses, is completed")
        } else {
            Ok(())
        };
    }
    if has_key_of(facts, driver) && !is_now {
        return Err("the key is accepted, and the driver is not completed");
    }
    let works = module != Module::Refused || facts.keys.local == LocalKey::Leaving;
    if is_now && is_built(driver) && works && !has_key_of(facts, driver) {
        return Err("the driver is signed anew before its key is accepted");
    }
    let is_coming =
        facts.keys.local == LocalKey::Requested || decision.now.contains(&Step::EnrolLocalKey);
    if is_built(driver) && is_coming && !is_now && !is_later {
        return Err("nothing says that the driver is completed next");
    }
    // Whatever signed it until now.
    let is_asked = wish.driver == Some(DriverWish::Install(driver));
    if is_built(driver) && is_asked && !is_now && !is_later {
        return Err("the driver that is asked for is not completed");
    }
    Ok(())
}

/// A doubt brings nothing by itself: what comes would come whatever the answer is.
fn is_careful(
    facts: &Facts,
    possibilities: &[Facts],
    wish: &Wish,
    decision: &Decision,
) -> Result<(), &'static str> {
    if *wish != Wish::default() || possibilities.len() == 1 {
        return Ok(());
    }
    for computer in possibilities {
        let known = decide(computer, wish).map_err(|_| "a request for nothing is impossible")?;
        for step in &decision.now {
            // These install nothing, and do nothing where it is already so.
            let is_safe = matches!(
                step,
                Step::FedoraByDefault | Step::SignCachyos | Step::EnrolUniversalBlueKey
            );
            // Only its commands can look for the update of this driver, which stays.
            let looks_again = facts.driver_to_complete == Answer::Undetermined
                && matches!((step, facts.driver), (Step::InstallDriver(driver), InstalledDriver::Ours { driver: there, .. }) if *driver == there);
            // The unknown key is perhaps the one that signs this driver: only root can compare them.
            let is_its_key =
                *step == Step::EnrolLocalKey && brings_local_key(facts, wish, decision);
            if !is_safe && !looks_again && !is_its_key && !known.now.contains(step) {
                return Err("a doubt brings something by itself");
            }
        }
    }
    Ok(())
}

/// Until the next start, the same request does not do again what it has done, but for what the MOK
/// screen confirms: each request gives a new code to who lost the first.
fn waits_for_restart(facts: &Facts, wish: &Wish, decision: &Decision) -> Result<(), &'static str> {
    let Ok(again) = decide(&apply(facts, &decision.now), wish) else {
        return Err("the request becomes impossible before the restart");
    };
    let gives_code = |step: &Step| {
        matches!(
            step,
            Step::EnrolUniversalBlueKey | Step::EnrolLocalKey | Step::RemoveLocalKey
        )
    };
    let mut others = again.now.iter().filter(|step| !gives_code(step));
    if others.any(|step| decision.now.contains(step)) {
        return Err("something is asked for twice");
    }
    let is_same = again.goal == decision.goal
        || brings_kernel_file(facts, wish, decision)
            && again.goal == with_cachyos_by_default(decision.goal);
    if !is_same {
        return Err("the goal changes before the restart");
    }
    Ok(())
}

/// What the user asked for, once nothing is left to do.
fn is_reached(facts: &Facts, wish: &Wish, last: &Decision) -> Result<(), &'static str> {
    if last.notes.contains(&Note::DriverModuleMissing) {
        return Ok(());
    }
    let (starts_cachyos, driver) = match last.goal {
        Startup::Fedora { driver } => (false, driver),
        Startup::Cachyos { performance } => (true, performance.map(Driver::Performance)),
    };
    let installed = match facts.driver {
        InstalledDriver::Ours { driver, .. } => Some(driver),
        InstalledDriver::None | InstalledDriver::RpmFusion { .. } | InstalledDriver::Unknown => {
            None
        }
    };
    if installed != driver {
        return Err("the driver is not the one of the goal");
    }
    if let Some(driver) = installed
        && facts.driver_to_complete != Answer::No
        && has_key_of(facts, driver)
        && !wish.refused.installed_driver
    {
        return Err("the driver is never completed");
    }
    let has_cachyos_first = facts.default_kernel == DefaultKernel::Cachyos;
    let is_told = last.notes.contains(&Note::KernelWithoutDriver) || wish.refused.fedora_by_default;
    let lacks_file = lacks_file_of_wanted_kernel(facts, wish);
    if starts_cachyos != has_cachyos_first && !is_told && !lacks_file {
        return Err("the default kernel is not the one of the goal");
    }
    let is_kernel_right = match wish.kernel {
        Some(KernelWish::Cachyos) => {
            starts_cachyos || wish.refused.cachyos_by_default || wish.refused.signing || lacks_file
        }
        Some(KernelWish::Fedora) => !starts_cachyos && !has_cachyos_first,
        Some(KernelWish::CachyosNextToFedora) => {
            !starts_cachyos
                && !has_cachyos_first
                && matches!(facts.cachyos, InstalledCachyos::Ours { variant: there, .. }
                    if there == variant(facts.processor, facts.card))
        }
        Some(KernelWish::NoCachyos) | None => true,
    };
    let is_driver_right = match wish.driver {
        Some(DriverWish::Install(wanted)) => driver == Some(wanted),
        Some(DriverWish::Unchanged) | None => true,
    };
    if !is_kernel_right || !is_driver_right {
        return Err("the user does not get what was asked for");
    }
    let is_free_of_keys = facts.keys.local == LocalKey::Absent;
    if matches!(
        wish.protected_games,
        Some(GamesWish::Play | GamesWish::Entry)
    ) && !(is_free_of_keys && facts.eac_entry == EacEntry::Installed)
        // Another key stays, and this is told.
        && !(is_free_of_keys && facts.keys.other == Answer::Yes)
    {
        return Err("the protected games do not start");
    }
    if wish.local_key && facts.keys.local != LocalKey::Enrolled {
        return Err("the local key is not enrolled");
    }
    Ok(())
}

/// What `is_reached` does not ask for: the kernel that the user wants is there, but without a file in
/// /boot. Nothing installs it again, and the one of Fedora starts.
fn lacks_file_of_wanted_kernel(facts: &Facts, wish: &Wish) -> bool {
    facts.has_no_kernel_to_sign
        && wish.kernel == Some(KernelWish::Cachyos)
        && matches!(facts.cachyos, InstalledCachyos::Ours { variant: there, .. }
            if there == variant(facts.processor, facts.card))
}

/// What the announcement does not say, 1: the kernel that the user wants replaces one without a file,
/// and only then can take the default place, at the next request. Where the driver is first repaired,
/// this is a third restart.
fn brings_kernel_file(facts: &Facts, wish: &Wish, decision: &Decision) -> bool {
    let brings_kernel = decision
        .now
        .iter()
        .any(|step| matches!(step, Step::InstallCachyos(_)));
    facts.has_no_kernel_to_sign && wish.kernel == Some(KernelWish::Cachyos) && brings_kernel
}

/// What the announcement does not say, 2: once the local key is gone, nobody looks for the files any
/// more. Without Secure Boot, the kernel of CachyOS then seems ready for the default place.
fn forgets_missing_file(facts: &Facts, wish: &Wish, decision: &Decision) -> bool {
    facts.has_no_kernel_to_sign
        && facts.firmware == Firmware::Off
        && wish.kernel.is_none()
        && wish.protected_games == Some(GamesWish::Play)
        && decision.now.contains(&Step::RemoveLocalKey)
}

/// What the announcement says for nothing: the update of "Protected Games" chooses the kernel of Fedora
/// by itself, while the local key that was asked for is still to come, then to leave. `decide` only adds
/// this update once the kernel is chosen. Not to announce it would change what the plan tells.
fn update_chooses_fedora(facts: &Facts, decision: &Decision) -> bool {
    facts.keys.local == LocalKey::Requested
        && facts.driver_to_complete != Answer::No
        && matches!(facts.driver, InstalledDriver::Ours { driver, .. }
            if !is_built(driver) && decision.now.contains(&Step::InstallDriver(driver)))
}

/// What the announcement does not say, 3: the local key leaves, another unknown one stays, and the
/// kernel does not say whether it still accepts the driver. Nothing says before the restart that this
/// driver asks for its key again. `next`, `following`: after this restart.
fn asks_for_key_again(
    facts: &Facts,
    wish: &Wish,
    decision: &Decision,
    next: &Facts,
    following: &Decision,
) -> bool {
    facts.keys.local == LocalKey::Leaving
        && facts.keys.other != Answer::No
        && matches!(facts.driver, InstalledDriver::Ours { module, .. } if module == Module::Unknown)
        && decision.later.is_empty()
        && following.now.contains(&Step::EnrolLocalKey)
        && brings_local_key(next, wish, following)
}

/// The same driver, on the kernel of CachyOS.
fn with_cachyos_by_default(goal: Startup) -> Startup {
    match goal {
        Startup::Fedora {
            driver: Some(Driver::Performance(series)),
        } => Startup::Cachyos {
            performance: Some(series),
        },
        Startup::Fedora { driver: None } => Startup::Cachyos { performance: None },
        Startup::Fedora {
            driver: Some(Driver::Protected(_)),
        }
        | Startup::Cachyos { .. } => goal,
    }
}

/// The same request leads to its goal, in two restarts at most, and each pass announces the next one.
/// The functions above name all that is not asked of it.
fn ends(facts: &Facts, wish: &Wish, first: &Decision) -> Result<(), &'static str> {
    let mut facts = *facts;
    let mut goal = first.goal;
    let mut next = None;
    let mut restarts = 0;
    let mut most = 2;
    loop {
        let decision: &Decision = next.as_ref().unwrap_or(first);
        if decision.goal != goal {
            return Err("the goal changes");
        }
        if comes_alone(&decision.now) && !awaits_restart(&facts) {
            if !decision.later.is_empty() {
                return Err("something never comes");
            }
            return is_reached(&apply(&facts, &decision.now), wish, decision);
        }
        // What an earlier application waits for is not counted.
        restarts += usize::from(!comes_alone(&decision.now));
        if restarts > most {
            return Err("asks for a third restart");
        }
        let mut announced = decision.later.clone();
        if update_chooses_fedora(&facts, decision) {
            announced.retain(|step| *step != Step::FedoraByDefault);
        }
        let after = next_start(&facts, &decision.now, true);
        let Ok(following) = decide(&after, wish) else {
            return Err("the request becomes impossible");
        };
        // This is then another request, which also ends.
        if asks_for_key_again(&facts, wish, decision, &after, &following) {
            return ends(&after, wish, &following);
        }
        let mut coming = [&following.now[..], &following.later].concat();
        let brings_file = brings_kernel_file(&facts, wish, decision);
        if brings_file && first.notes.contains(&Note::DriverModuleMissing) {
            most = 3;
        }
        let has_file_now = brings_file || forgets_missing_file(&facts, wish, decision);
        if has_file_now && following.goal == with_cachyos_by_default(goal) {
            goal = following.goal;
            coming.retain(|step| *step != Step::CachyosByDefault);
        }
        if coming != announced {
            return Err("the next steps are not those that were announced");
        }
        facts = after;
        next = Some(following);
    }
}

/// What the user refuses by its name does not come, and the rest still follows every rule.
#[test]
fn every_decision_follows_the_rules_without_what_is_refused() {
    let nothing = Refused::NOTHING;
    #[rustfmt::skip]
    let refusals = [
        Refused { universal_blue_key: true, ..nothing },
        Refused { local_key: true, ..nothing },
        Refused { local_key_removal: true, ..nothing },
        Refused { signing: true, ..nothing },
        Refused { fedora_by_default: true, ..nothing },
        Refused { cachyos_by_default: true, ..nothing },
        Refused { installed_driver: true, ..nothing },
    ];
    let cards = [Card::NotNvidia, CURRENT];
    let computers = all_computers(Processor::V3, &cards, &FIRMWARES, Doubts::None);
    let wishes: Vec<_> = refusals
        .into_iter()
        .flat_map(|refused| {
            let wishes = all_wishes(&[Series::Current]).into_iter();
            wishes.map(move |wish| Wish { refused, ..wish })
        })
        .collect();
    let count = prove_all(&computers, &wishes);
    println!(
        "Refusals: {} computers, {count} situations",
        computers.len()
    );
}

#[test]
fn the_place_by_default_can_be_asked_for_before_the_restart() {
    let cards = [Card::NotNvidia, CURRENT];
    let mut computers = all_computers(Processor::V3, &cards, &FIRMWARES, Doubts::None);
    computers.retain(|facts| facts.default_kernel == DefaultKernel::FedoraSinceThisStart);
    let mut wishes = all_wishes(&[Series::Current]);
    wishes.retain(|wish| wish.kernel == Some(KernelWish::Cachyos));
    for wish in &mut wishes {
        wish.names_cachyos_default = true;
    }
    let count = prove_all(&computers, &wishes);
    println!("By name: {} computers, {count} situations", computers.len());
}

const FIRMWARES: [Firmware; 3] = [Firmware::On, SETUP_MODE, Firmware::Off];

fn prove_computers(name: &str, computers: &[Facts], series: &[Series]) {
    let start = std::time::Instant::now();
    let count = prove_all(computers, &all_wishes(series));
    println!(
        "{name}: {} computers, {count} situations, {:?}",
        computers.len(),
        start.elapsed()
    );
}

#[test]
fn every_decision_follows_the_rules_with_an_nvidia_card() {
    for (card, series) in [
        (CURRENT, &[Series::Current][..]),
        (LEGACY, &[Series::Legacy580]),
        (Card::TwoSeries, &[Series::Current, Series::Legacy580]),
    ] {
        let computers = all_computers(Processor::V3, &[card], &FIRMWARES, Doubts::None);
        prove_computers("NVIDIA", &computers, series);
    }
}

#[test]
fn every_decision_follows_the_rules_with_another_card() {
    let cards = [Card::NotNvidia, Card::TooOld, Card::Unlisted, Card::Unknown];
    let computers = all_computers(Processor::V3, &cards, &FIRMWARES, Doubts::None);
    prove_computers("Other cards", &computers, &[Series::Current]);
}

#[test]
fn every_decision_follows_the_rules_without_secure_boot() {
    let cards = [Card::NotNvidia, CURRENT, Card::Unknown];
    let firmwares = [Firmware::NoSecureBoot, Firmware::Unknown];
    let computers = all_computers(Processor::V3, &cards, &firmwares, Doubts::None);
    prove_computers("Other firmwares", &computers, &[Series::Current]);
}

#[test]
fn every_decision_follows_the_rules_with_another_processor() {
    for processor in [Processor::V2, Processor::BelowV2, Processor::Unknown] {
        let cards = [Card::NotNvidia, CURRENT];
        let computers = all_computers(processor, &cards, &FIRMWARES, Doubts::None);
        prove_computers("Other processors", &computers, &[Series::Current]);
    }
}

#[test]
fn every_decision_follows_the_rules_in_doubt() {
    let cards = [CURRENT, Card::NotNvidia, Card::Unknown];
    let mut computers = all_computers(Processor::V3, &cards, &FIRMWARES, Doubts::Some);
    // Two doubts at once: where most depends on them.
    computers.retain(|facts| match count_doubts(facts) {
        1 => true,
        2 => facts.card == CURRENT && facts.firmware == Firmware::On,
        _ => false,
    });
    prove_computers("In doubt", &computers, &[Series::Current]);
}

/// The user turns Secure Boot on once Pixodrome has done what it would do if it already was.
#[test]
fn secure_boot_can_be_turned_on_once_prepared() {
    let cards = [Card::NotNvidia, CURRENT, Card::Unlisted];
    let computers = all_computers(Processor::V3, &cards, &[Firmware::Off], Doubts::None);
    let wishes = all_wishes(&[Series::Current]);
    prove_with(&computers, |facts, tell| {
        let secured = Facts {
            firmware: Firmware::On,
            ..*facts
        };
        for wish in &wishes {
            let Ok(decision) = decide(&secured, wish) else {
                continue;
            };
            for is_confirmed in [true, false] {
                let next = secure(&next_start(facts, &decision.now, is_confirmed));
                if !starts(&next) {
                    tell("no longer starts with Secure Boot", &(wish, &decision));
                }
            }
            let is_told = decision.notes.iter().any(|note| {
                matches!(
                    note,
                    Note::DriverRefused | Note::DriverModuleMissing | Note::KernelWithoutDriver
                )
            });
            let next = secure(&next_start(facts, &decision.now, true));
            let is_done = decision.now.is_empty() && decision.later.is_empty();
            let has_settled = !awaits_restart(facts);
            if is_done && has_settled && displays(facts) && !displays(&next) && !is_told {
                tell(
                    "loses its driver with Secure Boot, and nothing said so",
                    &(wish, &decision),
                );
            }
        }
    });
}

/// The other facts and wishes each change what is theirs, and nothing else.
#[test]
fn the_other_facts_only_change_their_part() {
    let cards = [Card::NotNvidia, CURRENT, Card::Unknown];
    let computers = all_computers(Processor::V3, &cards, &FIRMWARES, Doubts::None);
    let wishes = all_wishes(&[Series::Current]);
    prove_with(&computers, |facts, tell| {
        for wish in &wishes {
            let expected = decide(facts, wish);
            let without = |is_theirs: fn(&Note) -> bool, decision: Result<Decision, _>| {
                decision.map(|mut decision| {
                    decision.notes.retain(|note| !is_theirs(note));
                    decision.kept.retain(|step| *step != Step::AddEacEntry);
                    decision
                })
            };
            for eac_entry in [
                EacEntry::Installed,
                EacEntry::NotPossible,
                EacEntry::Unknown,
            ] {
                let found = decide(
                    &Facts {
                        eac_entry,
                        ..*facts
                    },
                    wish,
                );
                let expected = expected.clone().map(|mut decision| {
                    decision.now.retain(|step| *step != Step::AddEacEntry);
                    decision.later.retain(|step| *step != Step::AddEacEntry);
                    decision
                });
                // Asked for by itself, it is a request that this computer cannot follow.
                let is_refused = wish.protected_games == Some(GamesWish::Entry)
                    && eac_entry != EacEntry::Installed;
                let is_theirs = |note: &Note| {
                    matches!(note, Note::ProtectedGamesOnRequest | Note::OtherUnknownKey)
                };
                let found = without(is_theirs, found);
                let expected = without(is_theirs, expected);
                if found != expected && !(is_refused && found.is_err()) {
                    tell(
                        "the entry of the protected games changes something else",
                        wish,
                    );
                }
                if wish.protected_games.is_none() {
                    let refuses = Wish {
                        protected_games: Some(GamesWish::NoEntry),
                        ..*wish
                    };
                    if without(is_theirs, decide(facts, &refuses)) != expected {
                        tell("refusing this entry changes something else", wish);
                    }
                }
            }
            for older_kernel in [
                OlderKernel::Kept,
                OlderKernel::Possible,
                OlderKernel::LastUnfinished,
            ] {
                let is_theirs = |note: &Note| {
                    matches!(
                        note,
                        Note::OlderKernelKept
                            | Note::OlderKernelPossible
                            | Note::LastKernelUnfinished
                    )
                };
                let found = decide(
                    &Facts {
                        older_kernel,
                        ..*facts
                    },
                    wish,
                );
                if without(is_theirs, found) != expected {
                    tell("the older kernel changes something else", wish);
                }
            }
            for menu_follows_default in [Answer::No, Answer::Undetermined] {
                let is_theirs = |note: &Note| {
                    matches!(
                        note,
                        Note::DefaultKernelIgnored { .. }
                            | Note::RestoreFactoryKeys
                            | Note::NotReadyForFactoryKeys
                    )
                };
                let found = decide(
                    &Facts {
                        menu_follows_default,
                        ..*facts
                    },
                    wish,
                );
                if without(is_theirs, found) != without(is_theirs, expected.clone()) {
                    tell("the startup menu changes something else", wish);
                }
            }
        }
    });
}

/// Root receives any list: each one that it accepts keeps the rules, in this order.
#[test]
fn the_root_helper_only_accepts_what_keeps_the_rules() {
    let steps = [
        Step::EnrolUniversalBlueKey,
        Step::EnrolLocalKey,
        Step::InstallDriver(Driver::Protected(Series::Current)),
        Step::InstallDriver(Driver::Performance(Series::Current)),
        Step::FedoraByDefault,
        Step::RemoveLocalKey,
        Step::SignCachyos,
        Step::InstallCachyos(Variant::Gcc),
        Step::InstallCachyos(Variant::Lto),
        Step::CachyosByDefault,
        Step::AddEacEntry,
    ];
    let lists = all_lists(&steps, 4);
    let cards = [CURRENT, Card::NotNvidia, Card::Unlisted];
    let mut computers = all_computers(Processor::V3, &cards, &FIRMWARES, Doubts::Some);
    computers.retain(is_typical);
    println!("{} lists on {} computers", lists.len(), computers.len());
    prove_with(&computers, |facts, tell| {
        let possibilities = possibilities(facts);
        for list in &lists {
            if check(facts, list).is_err() {
                continue;
            }
            let tell = |rule: &str| tell(rule, list);
            for computer in &possibilities {
                if let Err(rule) = keeps_working(computer, list) {
                    tell(rule);
                }
            }
            if let Err(rule) = may_be_together(facts, list) {
                tell(rule);
            }
        }
    });
}

/// Each kernel and each driver, for each card and each processor.
#[test]
fn both_functions_agree_on_what_is_for_this_computer() {
    let cards = [
        (Card::NotNvidia, &[][..]),
        (Card::TooOld, &[]),
        (CURRENT, &[Series::Current]),
        (LEGACY, &[Series::Legacy580]),
        (Card::TwoSeries, &[Series::Current, Series::Legacy580]),
        (Card::Unlisted, &[]),
        (Card::Unknown, &[]),
    ];
    for (card, its_series) in cards {
        for processor in [
            Processor::BelowV2,
            Processor::V2,
            Processor::V3,
            Processor::Unknown,
        ] {
            let facts = Facts {
                processor,
                card,
                firmware: Firmware::Off,
                ..ORDINARY
            };
            for series in [Series::Current, Series::Legacy580] {
                for driver in [Driver::Protected(series), Driver::Performance(series)] {
                    let step = Step::InstallDriver(driver);
                    let wish = Wish {
                        driver: Some(DriverWish::Install(driver)),
                        ..Wish::default()
                    };
                    let is_right = its_series.contains(&series);
                    assert_eq!(
                        check(&facts, &[step]).is_ok(),
                        is_right,
                        "{facts:?} {step:?}"
                    );
                    assert_eq!(
                        decide(&facts, &wish).is_ok(),
                        is_right,
                        "{facts:?} {step:?}"
                    );
                }
            }
            let has_kernel = matches!(processor, Processor::V2 | Processor::V3)
                && !matches!(card, Card::Unlisted | Card::Unknown);
            let wish = Wish {
                kernel: Some(KernelWish::Cachyos),
                ..Wish::default()
            };
            let decision = decide(&facts, &wish);
            assert_eq!(decision.is_ok(), has_kernel, "{facts:?}");
            for kernel in [Variant::Lto, Variant::Gcc, Variant::Lts] {
                let step = Step::InstallCachyos(kernel);
                let is_right = has_kernel && kernel == variant(processor, card);
                assert_eq!(
                    check(&facts, &[step]).is_ok(),
                    is_right,
                    "{facts:?} {step:?}"
                );
                let comes = decision
                    .as_ref()
                    .is_ok_and(|decision| decision.now.contains(&step));
                assert_eq!(comes, is_right, "{facts:?} {step:?}");
            }
        }
    }
}

/// Every list of these steps, without repeating one, up to this length.
pub(super) fn all_lists(steps: &[Step], length: usize) -> Vec<Vec<Step>> {
    let mut all = vec![Vec::new()];
    let mut first = 0;
    for _ in 0..length {
        let last = all.len();
        for index in first..last {
            for step in steps {
                if !all[index].contains(step) {
                    let mut longer = all[index].clone();
                    longer.push(*step);
                    all.push(longer);
                }
            }
        }
        first = last;
    }
    all
}

/// The facts that change what root accepts, and the only doubt that root may keep.
fn is_typical(facts: &Facts) -> bool {
    let is_right = match facts.cachyos {
        InstalledCachyos::Ours { variant, .. } => variant == Variant::Gcc || facts.card != CURRENT,
        InstalledCachyos::None | InstalledCachyos::Unknown => true,
        InstalledCachyos::Other { .. } => false,
    };
    is_right
        && facts.keys.other != Answer::Yes
        && facts.keys.personal != Answer::Undetermined
        && facts.default_kernel != DefaultKernel::FedoraSinceThisStart
        && facts.keys.universal_blue != UniversalBlueKey::Requested
        && count_doubts(facts) == usize::from(facts.keys.local == LocalKey::Unverified)
}

/// The forbidden pairs, once this list is applied.
pub(super) fn may_be_together(facts: &Facts, list: &[Step]) -> Result<(), &'static str> {
    let is_checked = facts.firmware == Firmware::On || is_setup(facts);
    let has = |step: Step| list.contains(&step);
    let brings_kernel = list
        .iter()
        .any(|step| matches!(step, Step::InstallCachyos(_)));
    if brings_kernel && is_checked && facts.keys.local != LocalKey::Enrolled {
        return Err("a kernel comes before its key");
    }
    if brings_kernel && has(Step::InstallCachyos(Variant::Gcc)) != (facts.card == CURRENT) {
        return Err("a kernel is not for this card");
    }
    let after = apply(facts, list);
    let has_built = matches!(
        after.driver,
        InstalledDriver::Ours {
            driver: Driver::Performance(_),
            ..
        } | InstalledDriver::RpmFusion { .. }
    );
    let has_local_key = after.keys.local != LocalKey::Absent;
    if has(Step::AddEacEntry) && (has_local_key || has_built) {
        return Err("the entry of the protected games comes next to the local key");
    }
    let has_protected = matches!(
        after.driver,
        InstalledDriver::Ours {
            driver: Driver::Protected(_),
            ..
        }
    );
    if has_protected && (brings_kernel || has(Step::CachyosByDefault)) {
        return Err("a CachyOS kernel comes next to the driver of the protected games");
    }
    if has(Step::EnrolLocalKey) && list.contains(&Step::RemoveLocalKey) {
        return Err("the local key comes and goes");
    }
    let is_for_another_card = |series| {
        let drivers = [Driver::Protected(series), Driver::Performance(series)];
        drivers.map(Step::InstallDriver).into_iter().any(has)
            && ![Card::Nvidia(series), Card::TwoSeries].contains(&facts.card)
    };
    if [Series::Current, Series::Legacy580]
        .into_iter()
        .any(is_for_another_card)
    {
        return Err("a driver is not for this card");
    }
    Ok(())
}
