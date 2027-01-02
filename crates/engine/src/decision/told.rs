//! What the user reads of the kernel, the driver and the key, on the simulated computers: nothing that
//! keeps the computer from starting is left out, no cause is told twice, and what they ask for is never
//! said to wait for their request. What a start does comes from the proof, not from the warnings.

use super::proof::computers::{is_setup, next_start, possibilities, secure, starts};
use super::requests::REQUESTS;
use super::simulated::{CATALOGUE, analysis, machine, on_each_computer};
use super::{
    Card, DefaultKernel, Driver, EacEntry, Entries, Facts, Firmware, InstalledCachyos,
    InstalledDriver, Keys, LocalKey, Module, OlderKernel, Processor, Series, Step,
    UniversalBlueKey,
};
use crate::suitability::suits;
use crate::{Answer, Choices, ExcludedReason, Plan, Warning, analyse, compute_plan};

#[test]
fn the_plan_tells_each_danger_once() {
    let entries = Entries::new(&CATALOGUE).unwrap();
    let prove = |index: usize, facts: &Facts| {
        // What the proof keeps the same everywhere: it changes the names and the advice.
        let (processor, menu_follows_default) = VARIED[index % VARIED.len()];
        let facts = &Facts {
            processor,
            menu_follows_default,
            ..*facts
        };
        let analysis = analysis(facts);
        for request in REQUESTS {
            let choices = request.choices(facts);
            let Ok(plan) = compute_plan(&CATALOGUE, &analysis, &choices) else {
                continue;
            };
            let warnings = &plan.warnings;
            let of = || format!("{request:?}\n{facts:?}\n{warnings:#?}");
            assert_eq!(twice(warnings), None, "{}", of());
            assert_eq!(untold(facts, &plan, &entries), None, "{}", of());
            for excluded in &plan.excluded {
                let id = &excluded.modification.id;
                // The name of another variant asks for the one of this computer. What is done already
                // only waits for the restart that the first warning asks for.
                let is_awaited = warnings.iter().any(|w| {
                    matches!(w, Warning::RestartExpected(restart) if restart.modifications.contains(id))
                });
                let is_asked = choices.added.contains(id)
                    && !excluded.modification.is_cachyos_kernel()
                    && !is_awaited;
                let reason = &excluded.reason;
                assert!(
                    !is_asked || !asks_again(reason),
                    "{id} {reason:?}\n{}",
                    of()
                );
            }
        }
    };
    on_each_computer(prove);
    prove(0, &ALL_GOES_WITH_AN_UNKNOWN_CARD);
}

/// "Performance" is there, but lacks a part, or has an update: the plan completes it, now or once its
/// key is accepted, or says what the user can do. Nobody has to ask for it again.
#[test]
fn a_driver_that_is_not_whole_is_never_left_without_a_way() {
    let entries = Entries::new(&CATALOGUE).unwrap();
    on_each_computer(|_, facts| {
        let InstalledDriver::Ours {
            driver: driver @ Driver::Performance(_),
            module,
        } = facts.driver
        else {
            return;
        };
        let entry = entries.get(Step::InstallDriver(driver));
        let machine = machine(facts)
            .command(entry.check.as_deref().unwrap(), 1, "")
            .command(entry.check_in_place.as_deref().unwrap(), 0, "");
        let mut analysis = analyse(&machine).unwrap();
        analysis.check_states(&machine, &CATALOGUE);
        // The restart comes first, or the user wants the key to leave. Without its module, only a repair
        // comes, which `the_plan_tells_each_danger_once` looks at.
        let is_later = facts.awaits_restart || module == Module::Missing;
        // Nothing enrolled can have signed it, as far as anyone can tell: no key is asked for on that.
        let keys = &facts.keys;
        let has_no_key = keys.local == LocalKey::Absent && keys.other == Answer::No;
        if is_later || has_no_key || !suits(entry, &analysis) {
            return;
        }
        let plan = compute_plan(&CATALOGUE, &analysis, &Choices::default()).unwrap();
        let is_told = plan.warnings.iter().any(|warning| {
            if let Warning::LocalKeyFirst { waiting: ids, .. }
            | Warning::FormerPersonalKey { signed: ids, .. } = warning
            {
                ids.contains(&entry.id)
            } else if let Warning::NvidiaKeyMissing { driver, .. } = warning {
                *driver == entry.id
            } else if let Warning::NotReadyForSecureBoot { modifications, .. } = warning {
                modifications.iter().any(|other| other.id == entry.id)
            } else {
                false
            }
        });
        let comes = plan.ids_to_run().contains(&&entry.id[..]);
        assert!(comes || is_told, "{facts:?}\n{:#?}", plan.warnings);
    });
}

/// A reason that says to ask for what the user has just asked for.
fn asks_again(reason: &ExcludedReason) -> bool {
    matches!(
        reason,
        ExcludedReason::NotSelected
            | ExcludedReason::NotRequired
            | ExcludedReason::KeyOnRequest { .. }
            | ExcludedReason::OtherApplied { .. }
            | ExcludedReason::LeftoverInPlace { .. }
            | ExcludedReason::NoSubstitute { .. }
            | ExcludedReason::RuledOut {
                lifted_by: Some(_),
                ..
            }
    )
}

/// What the user would read twice, or a list that says nothing.
fn twice(warnings: &[Warning]) -> Option<&'static str> {
    let count = |is_it: fn(&Warning) -> bool| warnings.iter().filter(|w| is_it(w)).count();
    let kernels = count(|w| tells_kernel_refused(w) || tells_kernel_without_driver(w));
    let driver = count(|w| {
        matches!(
            w,
            Warning::NvidiaKeyMissing { .. }
                | Warning::DriverModuleMissing { .. }
                | Warning::DriverUnfinished { .. }
                | Warning::LocalKeyFirst {
                    refused_driver: Some(_),
                    ..
                }
        )
    });
    let older_kernel = count(|w| {
        matches!(
            w,
            Warning::OlderKernelPossible(_)
                | Warning::DriverModuleMissing {
                    older_kernel: Some(_),
                    ..
                }
        )
    });
    let games = count(|w| {
        matches!(
            w,
            Warning::EacEntryLater { .. }
                | Warning::ProtectedGamesOnRequest { .. }
                | Warning::OtherUnknownKey { .. }
        )
    });
    let says_nothing = count(
        |w| matches!(w, Warning::NotReadyForSecureBoot { modifications, .. } if modifications.is_empty()),
    );
    let faults = [
        (kernels > 1, "the kernels, twice"),
        (driver > 1, "the driver, twice"),
        (older_kernel > 1, "the older kernel, twice"),
        (games > 1, "the protected games, twice"),
        (says_nothing > 0, "not ready, without saying what"),
    ];
    let mut faults = faults.into_iter();
    faults.find_map(|(is_so, fault)| is_so.then_some(fault))
}

/// Or perhaps refused.
fn tells_kernel_refused(warning: &Warning) -> bool {
    matches!(
        warning,
        Warning::RefusedKernels { .. }
            | Warning::KernelsUnknown { .. }
            | Warning::NotReadyForSecureBoot {
                refused: Some(_),
                ..
            }
            | Warning::TurnSecureBootBackOn {
                refused: Some(_),
                ..
            }
    )
}

fn tells_kernel_without_driver(warning: &Warning) -> bool {
    matches!(warning, Warning::KernelWithoutDriver { .. })
        || matches!(warning, Warning::KernelNeedsDriver { installed, .. } if !installed.is_empty())
}

/// What would surprise the user at a next start, and that no warning says.
fn untold(facts: &Facts, plan: &Plan, entries: &Entries) -> Option<&'static str> {
    let ids = plan.ids_to_run();
    let steps: Vec<_> = ids.iter().filter_map(|id| entries.step(id)).collect();
    let is_told = |is_it: &dyn Fn(&Warning) -> bool| plan.warnings.iter().any(is_it);
    let is_missing = |w: &Warning| matches!(w, Warning::DriverModuleMissing { .. });
    let module = match facts.driver {
        InstalledDriver::Ours { module, .. } | InstalledDriver::RpmFusion { module } => {
            Some(module)
        }
        InstalledDriver::None | InstalledDriver::Unknown => None,
    };
    if module == Some(Module::Missing) && !plan.warnings.first().is_some_and(is_missing) {
        return Some("the module of the driver is missing");
    }
    let chooses_kernel = steps.iter().any(|step| {
        matches!(
            step,
            Step::InstallDriver(_) | Step::FedoraByDefault | Step::CachyosByDefault
        )
    });
    let is_ignored = |w: &Warning| matches!(w, Warning::DefaultKernelIgnored { .. });
    if chooses_kernel && facts.menu_follows_default != Answer::Yes && !is_told(&is_ignored) {
        return Some("the startup menu ignores the default kernel");
    }

    // Whatever the MOK screen becomes and whatever is not known, once Secure Boot checks this start.
    let is_checked = facts.firmware == Firmware::On || is_setup(facts);
    let next_starts = || {
        let computers = possibilities(facts).into_iter();
        let next = computers.flat_map(|computer| {
            [true, false].map(|is_confirmed| secure(&next_start(&computer, &steps, is_confirmed)))
        });
        Vec::from_iter(next)
    };
    let has_kernel = |facts: &Facts| facts.cachyos != InstalledCachyos::None;
    let is_kernel_refused = |facts: &Facts| {
        let default_kernel = DefaultKernel::Cachyos;
        has_kernel(facts)
            && !starts(&Facts {
                default_kernel,
                ..*facts
            })
    };
    // One doubt is enough, once the user has confirmed what the plan asks for.
    let may_be_refused = possibilities(facts)
        .iter()
        .any(|computer| is_kernel_refused(&secure(&next_start(computer, &steps, true))));
    if is_checked && may_be_refused && !is_told(&tells_kernel_refused) {
        return Some("Secure Boot refuses the kernel, or perhaps");
    }
    let is_protected = |facts: &Facts| {
        matches!(
            facts.driver,
            InstalledDriver::Ours {
                driver: Driver::Protected(_),
                ..
            }
        )
    };
    let lacks_driver = |facts: &Facts| has_kernel(facts) && is_protected(facts);
    // It already is so, and the driver that this kernel takes comes in the next pass.
    let is_coming = |w: &Warning| {
        let Warning::LocalKeyFirst { waiting, .. } = w else {
            return false;
        };
        let mut steps = waiting.iter().filter_map(|id| entries.step(id));
        steps.any(|step| step.driver().is_some())
    };
    let tells = |w: &Warning| {
        is_missing(w) || tells_kernel_refused(w) || tells_kernel_without_driver(w) || is_coming(w)
    };
    if next_starts().iter().all(lacks_driver) && !is_told(&tells) {
        return Some("the kernel has no driver");
    }
    let is_driver_refused = |facts: &Facts| {
        matches!(
            facts.driver,
            InstalledDriver::Ours {
                module: Module::Refused,
                ..
            } | InstalledDriver::RpmFusion {
                module: Module::Refused
            }
        )
    };
    let tells = |w: &Warning| {
        matches!(
            w,
            Warning::NvidiaKeyMissing { .. }
                | Warning::DriverModuleMissing { .. }
                | Warning::NotReadyForSecureBoot { .. }
                | Warning::LocalKeyFirst {
                    refused_driver: Some(_),
                    ..
                }
        )
    };
    // Before its first start, nothing has refused it yet.
    if is_checked
        && is_driver_refused(facts)
        && next_starts().iter().all(is_driver_refused)
        && !is_told(&tells)
    {
        return Some("Secure Boot refuses the driver");
    }
    None
}

const VARIED: [(Processor, Answer); 5] = [
    (Processor::V3, Answer::Yes),
    (Processor::V2, Answer::No),
    (Processor::V3, Answer::Undetermined),
    (Processor::BelowV2, Answer::Yes),
    (Processor::Unknown, Answer::No),
];

/// Too rare for the sample: in Setup Mode, only the card keeps the factory keys away.
const ALL_GOES_WITH_AN_UNKNOWN_CARD: Facts = Facts {
    processor: Processor::V3,
    card: Card::Unknown,
    firmware: Firmware::SetupMode {
        accepts_kernel_in_use: Answer::Yes,
    },
    keys: Keys {
        local: LocalKey::Absent,
        other: Answer::No,
        universal_blue: UniversalBlueKey::Enrolled,
        personal: Answer::No,
    },
    driver: InstalledDriver::Ours {
        driver: Driver::Protected(Series::Current),
        module: Module::Accepted,
    },
    driver_to_complete: Answer::No,
    cachyos: InstalledCachyos::None,
    has_no_kernel_to_sign: false,
    accepts_other_kernels: Answer::Yes,
    default_kernel: DefaultKernel::Fedora,
    older_kernel: OlderKernel::NotPossible,
    eac_entry: EacEntry::Possible,
    menu_follows_default: Answer::Yes,
    awaits_restart: false,
};
