//! The complete control of the root helper, on the real catalogue and on what root finds by itself:
//! it accepts the list of every decision, and refuses every short list that would break something.

use super::comparison::REQUESTS;
use super::proof::computers::{Doubts, possibilities};
use super::proof::{all_lists, all_wishes, keeps_working, may_be_together};
use super::simulated::{CATALOGUE, FakeMachine, analysis, every_computer, machine};
use super::{Driver, Entries, Facts, InstalledDriver, LocalKey, Module, Series, Step, decide};
use crate::{Analysis, Machine, Objection, analyse, compute_plan, objections};
use std::sync::atomic::{AtomicUsize, Ordering};

/// One computer in so many is enough to see each value of each fact next to those of the others.
/// `PIXODROME_COMPARE=all` goes through all of them, as in `comparison.rs`.
const ONE_IN: usize = 211;

fn on_each_computer(prove: impl Fn(&Facts) + Sync) {
    let all = every_computer(Doubts::None).chain(every_computer(Doubts::Some));
    let is_complete = std::env::var("PIXODROME_COMPARE").is_ok_and(|asked| asked == "all");
    let one_in = if is_complete { 1 } else { ONE_IN };
    let all: Vec<_> = all.step_by(one_in).collect();
    let cores = std::thread::available_parallelism().map_or(1, usize::from);
    let next = AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..cores {
            scope.spawn(|| {
                while let Some(facts) = all.get(next.fetch_add(1, Ordering::Relaxed)) {
                    prove(facts);
                }
            });
        }
    });
}

/// What the plan sends: these steps, without what is already done, and with the repository that
/// they need.
fn identifiers(entries: &Entries, analysis: &Analysis, steps: &[Step]) -> Vec<String> {
    let mut ids: Vec<String> = Vec::new();
    let modification = |id: &String| {
        let mut all = CATALOGUE.modifications.iter();
        all.find(|m| m.id == *id).unwrap()
    };
    for entry in steps.iter().map(|step| entries.get(*step)) {
        if !analysis.state(entry).to_run() {
            continue;
        }
        let needed = entry.requires.iter().filter(|id| {
            let one = modification(id);
            one.role.is_none() && !analysis.is_applied(one)
        });
        for id in needed.chain([&entry.id]) {
            if !ids.contains(id) {
                ids.push(id.clone());
            }
        }
    }
    ids
}

/// The computer as root finds it, which can also compare the keys.
fn for_root(entries: &Entries, facts: &Facts) -> FakeMachine {
    let code = match facts.keys.local {
        LocalKey::Enrolled => 0,
        LocalKey::Unverified | LocalKey::Unknown => 126,
        LocalKey::Absent | LocalKey::Requested | LocalKey::Replaced | LocalKey::Leaving => 1,
    };
    let check = entries.get(Step::EnrolLocalKey).check.as_deref();
    machine(facts).command(check.unwrap(), code, "")
}

fn judge(machine: &FakeMachine, ids: &[String]) -> Vec<Objection> {
    let run = |script: &str, limit| machine.run(script, limit);
    let ids: Vec<_> = ids.iter().map(String::as_str).collect();
    let analysis = analyse(machine).unwrap();
    objections(&ids, &CATALOGUE, &analysis, &run, &run)
}

/// Whether the commands of this list stop if the unknown key is not the local one: they remove it,
/// or ask for the key of a driver that nothing but this removal leads to.
fn needs_the_local_key(entries: &Entries, facts: &Facts, ids: &[String]) -> bool {
    let is_signed = matches!(
        facts.driver,
        InstalledDriver::Ours {
            driver: Driver::Protected(_),
            ..
        }
    );
    let has = |step| ids.contains(&entries.get(step).id);
    has(Step::RemoveLocalKey) || has(Step::EnrolUniversalBlueKey) && !is_signed
}

/// Whatever root learns that the interface did not know. One thing makes a difference: the unknown
/// key is not the local one, so that nothing can remove it. No list of an interface can know it.
#[test]
fn the_root_helper_accepts_the_list_of_every_decision() {
    let entries = Entries::new(&CATALOGUE).unwrap();
    let wishes = all_wishes(&[Series::Current, Series::Legacy580]);
    let lists = AtomicUsize::new(0);
    on_each_computer(|facts| {
        let analysis = analysis(facts);
        let seen = Facts::new(&entries, &analysis);
        let mut decisions = Vec::new();
        for wish in &wishes {
            let Ok(decision) = decide(&seen, wish) else {
                continue;
            };
            if !decisions.contains(&decision.now) {
                decisions.push(decision.now);
            }
        }
        for found in possibilities(facts).iter().chain([facts]) {
            let is_another_key =
                facts.keys.local == LocalKey::Unverified && found.keys.local == LocalKey::Absent;
            let machine = for_root(&entries, found);
            for steps in &decisions {
                let ids = identifiers(&entries, &analysis, steps);
                let refused = judge(&machine, &ids);
                let is_right = if is_another_key && needs_the_local_key(&entries, facts, &ids) {
                    !refused.is_empty()
                } else {
                    refused.is_empty()
                };
                assert!(is_right, "{refused:?}\n{ids:?}\n{seen:?}\n{found:?}");
                lists.fetch_add(1, Ordering::Relaxed);
            }
        }
    });
    let lists = lists.into_inner();
    assert!(lists > 10_000, "{lists}");
}

/// The driver that is there has something left to run: an update, or the rest of its installation.
fn with_unfinished_driver(machine: FakeMachine, entries: &Entries, facts: &Facts) -> FakeMachine {
    let InstalledDriver::Ours { driver, .. } = facts.driver else {
        return machine;
    };
    let entry = entries.get(Step::InstallDriver(driver));
    let check = entry.check.as_deref().unwrap();
    match driver {
        Driver::Protected(_) => machine.command(check, 10, ""),
        Driver::Performance(_) => {
            let in_place = entry.check_in_place.as_deref().unwrap();
            machine.command(check, 1, "").command(in_place, 0, "")
        }
    }
}

/// The plan itself, also when the driver that is there has an update. Only the unknown key makes a
/// difference, as above: root then keeps for everyone what it found.
#[test]
fn the_root_helper_accepts_every_plan() {
    let entries = Entries::new(&CATALOGUE).unwrap();
    let lists = AtomicUsize::new(0);
    let prove = |facts: &Facts, is_unfinished: bool| {
        let finish = |machine, facts| {
            if is_unfinished {
                with_unfinished_driver(machine, &entries, facts)
            } else {
                machine
            }
        };
        let seen = finish(machine(facts), facts);
        let mut analysis = analyse(&seen).unwrap();
        analysis.check_states(&seen, &CATALOGUE);
        let mut plans: Vec<Vec<String>> = Vec::new();
        for request in REQUESTS {
            let choices = request.choices(facts);
            let Ok(plan) = compute_plan(&CATALOGUE, &analysis, &choices) else {
                continue;
            };
            let ids = plan.ids_to_run().into_iter().map(Into::into).collect();
            if !plans.contains(&ids) {
                plans.push(ids);
            }
        }
        for found in possibilities(facts).iter().chain([facts]) {
            let is_another_key =
                facts.keys.local == LocalKey::Unverified && found.keys.local == LocalKey::Absent;
            let machine = finish(for_root(&entries, found), found);
            for ids in &plans {
                let refused = judge(&machine, ids);
                let is_right = refused.is_empty()
                    != (is_another_key && needs_the_local_key(&entries, facts, ids));
                assert!(is_right, "{refused:?}\n{ids:?}\n{facts:?}\n{found:?}");
                lists.fetch_add(1, Ordering::Relaxed);
            }
        }
    };
    on_each_computer(|facts| {
        prove(facts, false);
        let is_ours = |module| module != Module::Missing;
        if matches!(facts.driver, InstalledDriver::Ours { module, .. } if is_ours(module)) {
            prove(facts, true);
        }
    });
    let lists = lists.into_inner();
    println!("{lists} lists");
    assert!(lists > 5_000, "{lists}");
}

/// By the rules of the proof, which know nothing of those of the helper.
#[test]
fn the_root_helper_refuses_the_short_lists_that_break_something() {
    let entries = Entries::new(&CATALOGUE).unwrap();
    let lists = all_lists(&Step::ALL, 2);
    let mut modifications = CATALOGUE.modifications.iter();
    let repository = modifications.find(|m| m.id == "terra").unwrap();
    let repository = repository.check.as_deref().unwrap();
    let (accepted, refused) = (AtomicUsize::new(0), AtomicUsize::new(0));
    on_each_computer(|facts| {
        // The repository of the drivers is there: what is wrong is about the rest.
        let machine = for_root(&entries, facts).command(repository, 0, "");
        let mut analysis = analyse(&machine).unwrap();
        analysis.check_decision_states(&CATALOGUE, &|script, limit| machine.run(script, limit));
        let facts = Facts::new(&entries, &analysis);
        let possible = possibilities(&facts);
        for steps in lists.iter().filter(|steps| !steps.is_empty()) {
            let ids: Vec<_> = steps.iter().map(|s| entries.get(*s).id.clone()).collect();
            if !judge(&machine, &ids).is_empty() {
                refused.fetch_add(1, Ordering::Relaxed);
                continue;
            }
            accepted.fetch_add(1, Ordering::Relaxed);
            let safe = possible
                .iter()
                .try_for_each(|one| keeps_working(one, steps));
            let safe = safe.and_then(|()| may_be_together(&facts, steps));
            assert_eq!(safe, Ok(()), "{steps:?}\n{facts:?}");
        }
    });
    for number in [accepted, refused].map(AtomicUsize::into_inner) {
        assert!(number > 10_000, "{number}");
    }
}
