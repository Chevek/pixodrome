//! The warnings that the user reads, in both plans: one about safety or about what starts only goes
//! away where another one says the same, or where it was wrong.

#![allow(clippy::wildcard_enum_match_arm)]

use super::{CATALOGUE, Found, Message, Request, messages};
use crate::decided::Passes;
use crate::decision::{Card, DefaultKernel, Entries, Facts, InstalledDriver, LocalKey, Step};
use crate::driver_module::is_driver;
use crate::local_key_removal::LOCAL_KEY_REMOVAL;
use crate::plan::{Settled, settle, tell};
use crate::{
    Analysis, ExcludedReason, KernelRefusal, Modification, NotReadyReason, Plan, RefusedKernels,
    Warning, WayOut,
};

/// What takes the place of a former warning.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Instead {
    /// Of no use to the user: no driver comes, so none has to be chosen between the two cards.
    NoDriverComes,
    /// The missing module says that its repair may bring an older kernel.
    RepairTellsOlderKernel,
    /// In Setup Mode, what is said of the factory keys names these kernels and why.
    FactoryKeysTellKernels,
    /// In Setup Mode, it names this driver, or what comes first for it.
    FactoryKeysTellDriver,
    /// The key that comes first signs this driver, and its warning says so.
    KeyFirstTellsDriver,
    /// The driver that the kernel needs says that it is there without one.
    NeededDriverTellsKernel,
    /// Secure Boot does not start this kernel at all.
    KernelDoesNotStart,
    /// The personal key signed this driver, or perhaps: its warning names it, and what comes next.
    FormerKeyTellsDriver,
    /// Refused all the same, for the reason of today: the key only leaves in the next pass, or this
    /// plan does not remove it.
    KernelRefusedForAnotherReason,
    /// No step waits for a key in this plan.
    NothingWaits,
    /// About a driver that this plan does not bring.
    OtherDriverComes,
    /// It comes with the entry of the protected games, whose warning names it.
    DriverComesLater,
    /// The key stays until the next pass, or this plan does not remove it: these kernels start.
    KeyStays,
    /// The former plan would run something that the present one does not need. Or a signature, of no
    /// use to the kernel of Fedora, which starts by default.
    NothingToRun,
    /// The former plan said that all is ready next to a card that it did not know.
    CardIsUnknown,
    /// The former plan told of the free driver, but another one is there, or perhaps.
    DriverIsPerhapsThere,
    /// The former plan did not know what the decision has looked for: no driver is there.
    DriversAreLookedFor,
    /// Until its module is there, the driver works with no kernel.
    ModuleIsMissing,
}

pub(super) fn compare(
    former: &Plan,
    facts: &Facts,
    request: Request,
    analysis: &Analysis,
    found: &mut Found,
) {
    let entries = Entries::new(&CATALOGUE).unwrap();
    let choices = request.choices(facts);
    let Ok(settled) = settle(Passes::AsNeeded, &CATALOGUE, analysis, &choices) else {
        return;
    };
    let of = |warnings: &[Warning]| -> Vec<Message> {
        warnings
            .iter()
            .flat_map(|w| messages(w, &entries))
            .collect()
    };
    for fault in faults(&settled.warnings) {
        let example = || format!("{request:?}\n{facts:?}\n{:?}", settled.warnings);
        let entry = found.unexplained.entry(fault.into());
        entry.or_insert_with(|| (0, example())).0 += 1;
    }
    let (before, now) = (of(&former.warnings), of(&settled.warnings));
    let lost_messages = before.iter().filter(|m| !now.contains(m)).copied();
    let lost_messages: Vec<_> = lost_messages.collect();
    for lost in lost_messages.iter() {
        let is_about_games = matches!(
            lost,
            Message::OtherKey
                | Message::GamesOnRequest
                | Message::EntryLater
                | Message::EntryNextToDriver
                | Message::KeyNextToProtectedGames
        );
        if is_about_games {
            continue;
        }
        match instead(*lost, former, &settled, facts, analysis) {
            Some(instead) => *found.instead.entry(instead).or_default() += 1,
            None => {
                let key = format!("LOST {lost:?} NOW {now:?}");
                let example = || {
                    format!(
                        "{request:?}\n{facts:?}\n{:?}\n{:?}",
                        former.warnings, settled.warnings
                    )
                };
                let entry = found.unexplained.entry(key);
                entry.or_insert_with(|| (0, example())).0 += 1;
            }
        }
    }
    let plan = tell(&CATALOGUE, analysis, settled, None);
    for excluded in plan.excluded.iter() {
        let id = &excluded.modification.id;
        // The name of another variant asks for the one of this computer.
        let is_added = choices.added.contains(id) && !excluded.modification.unsigned_kernel;
        // Done already, it only waits for the restart that the first warning asks for.
        let is_awaited = plan.warnings.iter().any(
            |w| matches!(w, Warning::RestartExpected(restart) if restart.modifications.contains(id)),
        );
        if is_added
            && !is_awaited
            && let Some(silent) = silent(&excluded.reason)
        {
            let example = || format!("{request:?}\n{facts:?}\n{id} {:?}", excluded.reason);
            let entry = found.unexplained.entry(format!("SILENT {id} {silent}"));
            entry.or_insert_with(|| (0, example())).0 += 1;
        }
    }
}

/// A reason that says to ask for what the user has just asked for.
fn silent(reason: &ExcludedReason) -> Option<&'static str> {
    match reason {
        ExcludedReason::NotSelected => Some("not selected"),
        ExcludedReason::NotRequired => Some("not required"),
        ExcludedReason::KeyOnRequest { .. } => Some("key on request"),
        ExcludedReason::OtherApplied { .. } => Some("other applied"),
        ExcludedReason::LeftoverInPlace { .. } => Some("leftover in place"),
        ExcludedReason::RuledOut {
            lifted_by: Some(_), ..
        } => Some("lifted by"),
        ExcludedReason::NoSubstitute { .. } => Some("no substitute"),
        _ => None,
    }
}

fn instead(
    lost: Message,
    former: &Plan,
    settled: &Settled,
    facts: &Facts,
    analysis: &Analysis,
) -> Option<Instead> {
    let warnings = || settled.warnings.iter();
    let is_missing = analysis.missing_module.is_some();
    let is_leaving = facts.keys.local == LocalKey::Leaving;
    let loses_key = is_leaving || settled.ready.contains(LOCAL_KEY_REMOVAL);
    let brings = |is_protected: bool| {
        let mut drivers = settled.ready.modifications();
        drivers.any(|m| is_driver(m) && m.is_driver_for_secure_boot() == is_protected)
    };
    match lost {
        Message::TwoSeries => {
            let runs = |m: &Modification| is_driver(m) && analysis.state(m).to_run();
            let comes = settled.ready.modifications().any(runs)
                || (settled.next_pass.iter()).any(|n| n.waiting.iter().any(|m| is_driver(m)));
            (is_missing || !comes).then_some(Instead::NoDriverComes)
        }
        Message::OlderKernelPossible => warnings()
            .any(|w| {
                matches!(
                    w,
                    Warning::DriverModuleMissing {
                        older_kernel: Some(_),
                        ..
                    }
                )
            })
            .then_some(Instead::RepairTellsOlderKernel)
            .or((!brings(false)).then_some(Instead::OtherDriverComes)),
        Message::KeyFirst => settled.next_pass.is_none().then_some(Instead::NothingWaits),
        Message::ChooseDriver => {
            let is_there = facts.driver != InstalledDriver::None;
            let waits = |w: &Warning| matches!(w, Warning::EacEntryLater { .. });
            let comes = warnings().any(waits) || brings(true) || brings(false);
            is_there
                .then_some(Instead::DriverIsPerhapsThere)
                .or(comes.then_some(Instead::DriverComesLater))
        }
        Message::FactoryKeys => {
            let is_unknown = matches!(facts.card, Card::Unlisted | Card::Unknown);
            is_unknown.then_some(Instead::CardIsUnknown)
        }
        Message::NotReady => {
            let is_none = facts.driver == InstalledDriver::None;
            is_none
                .then_some(Instead::DriversAreLookedFor)
                .or(runs_nothing(former, settled, facts).then_some(Instead::NothingToRun))
        }
        Message::KernelRefused(cause) => warnings()
            .find_map(|w| match w {
                Warning::NotReadyForSecureBoot {
                    refused: Some(RefusedKernels { cause: told, .. }),
                    ..
                }
                | Warning::TurnSecureBootBackOn {
                    refused: Some(RefusedKernels { cause: told, .. }),
                    ..
                } => Some(match *told == cause {
                    true => Instead::FactoryKeysTellKernels,
                    false => Instead::KernelRefusedForAnotherReason,
                }),
                Warning::RefusedKernels { .. } => Some(Instead::KernelRefusedForAnotherReason),
                _ => None,
            })
            .or((cause == KernelRefusal::LosesKey && !loses_key).then_some(Instead::KeyStays)),
        Message::DriverRefused => warnings().find_map(|w| match w {
            Warning::LocalKeyFirst {
                refused_driver: Some(_),
                ..
            } => Some(Instead::KeyFirstTellsDriver),
            Warning::NotReadyForSecureBoot { modifications, .. } => {
                let is_it = |id: &String| {
                    let mut entries = CATALOGUE.modifications.iter();
                    let is_key = |m: &Modification| m.mok_request.is_some();
                    entries.any(|m| m.id == *id && (is_driver(m) || is_key(m)))
                        || CATALOGUE.leftovers.iter().any(|l| l.id == *id)
                };
                let mut ids = modifications.iter().map(|one| &one.id);
                ids.any(is_it).then_some(Instead::FactoryKeysTellDriver)
            }
            Warning::FormerPersonalKey { signed, .. } => {
                let mut entries = CATALOGUE.modifications.iter();
                let is_named = entries.any(|m| is_driver(m) && signed.contains(&m.id));
                is_named.then_some(Instead::FormerKeyTellsDriver)
            }
            _ => None,
        }),
        Message::KernelWithoutDriver => warnings()
            .find_map(|w| match w {
                Warning::KernelNeedsDriver { installed, .. } if !installed.is_empty() => {
                    Some(Instead::NeededDriverTellsKernel)
                }
                Warning::RefusedKernels { .. }
                | Warning::NotReadyForSecureBoot {
                    refused: Some(_), ..
                }
                | Warning::TurnSecureBootBackOn {
                    refused: Some(_), ..
                } => Some(Instead::KernelDoesNotStart),
                _ => None,
            })
            .or(is_missing.then_some(Instead::ModuleIsMissing))
            .or((!brings(true)).then_some(Instead::OtherDriverComes)),
        Message::KernelNeedsPerformance => warnings()
            .any(|w| match w {
                Warning::RefusedKernels { ways, .. } => {
                    let mut ways = ways.iter();
                    ways.any(|way| matches!(way, WayOut::SignKernels { add } if add.len() > 1))
                }
                _ => false,
            })
            .then_some(Instead::KernelDoesNotStart),
        _ => None,
    }
}

/// Whether the factory keys only waited for the restart of what this plan does not have.
fn runs_nothing(former: &Plan, settled: &Settled, facts: &Facts) -> bool {
    let starts_fedora = facts.default_kernel == DefaultKernel::Fedora;
    let entries = Entries::new(&CATALOGUE).unwrap();
    let signature = &entries.get(Step::SignCachyos).id;
    former.warnings.iter().any(|w| match w {
        Warning::NotReadyForSecureBoot { modifications, .. } => modifications.iter().all(|one| {
            one.reason == NotReadyReason::RestartFirst
                && (!settled.selection.contains(&one.id) || starts_fedora && one.id == *signature)
        }),
        _ => false,
    })
}

/// What the user would read twice, or a list that says nothing.
fn faults(warnings: &[Warning]) -> Vec<&'static str> {
    let count = |is_it: fn(&Warning) -> bool| warnings.iter().filter(|w| is_it(w)).count();
    // Why the kernels that are there cannot be used, or not with the driver.
    let kernels = count(|w| match w {
        Warning::RefusedKernels { .. }
        | Warning::KernelsUnknown { .. }
        | Warning::KernelWithoutDriver { .. } => true,
        Warning::KernelNeedsDriver { installed, .. } => !installed.is_empty(),
        Warning::NotReadyForSecureBoot { refused, .. }
        | Warning::TurnSecureBootBackOn { refused, .. } => refused.is_some(),
        _ => false,
    });
    let driver = count(|w| match w {
        Warning::NvidiaKeyMissing { .. } | Warning::DriverModuleMissing { .. } => true,
        Warning::LocalKeyFirst { refused_driver, .. } => refused_driver.is_some(),
        _ => false,
    });
    let older_kernel = count(|w| match w {
        Warning::OlderKernelPossible(_) => true,
        Warning::DriverModuleMissing { older_kernel, .. } => older_kernel.is_some(),
        _ => false,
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
    [
        (kernels > 1, "TWICE the kernels"),
        (driver > 1, "TWICE the driver"),
        (older_kernel > 1, "TWICE the older kernel"),
        (games > 1, "TWICE the protected games"),
        (says_nothing > 0, "EMPTY what is not ready"),
    ]
    .into_iter()
    .filter_map(|(is_so, fault)| is_so.then_some(fault))
    .collect()
}
