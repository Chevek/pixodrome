//! The computers that the proof goes through, and what each step does to them. Written apart from
//! the two functions that are proved, and shares none of their rules.

use super::super::{
    Card, DefaultKernel, Driver, EacEntry, Facts, Firmware, InstalledCachyos, InstalledDriver,
    Keys, LocalKey, Module, OlderKernel, Processor, Series, Signed, Step, UniversalBlueKey,
    Variant,
};
use crate::Answer;

/// An ordinary computer: all is known, and nothing of Pixodrome is there.
pub(in crate::decision) const ORDINARY: Facts = Facts {
    processor: Processor::V3,
    card: Card::NotNvidia,
    firmware: Firmware::On,
    keys: Keys {
        local: LocalKey::Absent,
        other: Answer::No,
        universal_blue: UniversalBlueKey::Absent,
        personal: Answer::No,
    },
    driver: InstalledDriver::None,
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

pub(in crate::decision) const SETUP_MODE: Firmware = Firmware::SetupMode {
    accepts_kernel_in_use: Answer::Yes,
};

/// Whether the tables below also hold what is unknown.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::decision) enum Doubts {
    None,
    Some,
}

pub(super) fn all_keys(doubts: Doubts) -> Vec<Keys> {
    let mut locals = vec![
        LocalKey::Absent,
        LocalKey::Requested,
        LocalKey::Enrolled,
        LocalKey::Replaced,
        LocalKey::Leaving,
    ];
    let mut answers = vec![Answer::No, Answer::Yes];
    let mut universal_blues = vec![
        UniversalBlueKey::Absent,
        UniversalBlueKey::Requested,
        UniversalBlueKey::Enrolled,
    ];
    if doubts == Doubts::Some {
        locals.extend([LocalKey::Unverified, LocalKey::Unknown]);
        answers.push(Answer::Undetermined);
        universal_blues.push(UniversalBlueKey::Unknown);
    }
    let mut all = Vec::new();
    for local in locals {
        for &other in &answers {
            for &universal_blue in &universal_blues {
                for &personal in &answers {
                    all.push(Keys {
                        local,
                        other,
                        universal_blue,
                        personal,
                    });
                }
            }
        }
    }
    all
}

pub(super) fn all_drivers(card: Card, doubts: Doubts) -> Vec<InstalledDriver> {
    let mut modules = vec![
        Module::Accepted,
        Module::RefusedByThisKernel,
        Module::Refused,
        Module::NotYetUsed,
        Module::Missing,
    ];
    let mut all = vec![InstalledDriver::None];
    if doubts == Doubts::Some {
        modules.push(Module::Unknown);
        all.push(InstalledDriver::Unknown);
    }
    let series: &[Series] = match card {
        Card::NotNvidia => return all,
        Card::TooOld => &[],
        Card::Nvidia(Series::Current) | Card::Unlisted | Card::Unknown => &[Series::Current],
        Card::Nvidia(Series::Legacy580) => &[Series::Legacy580],
        Card::TwoSeries => &[Series::Current, Series::Legacy580],
    };
    for module in modules {
        all.push(InstalledDriver::RpmFusion { module });
        for &series in series {
            for driver in [Driver::Protected(series), Driver::Performance(series)] {
                all.push(InstalledDriver::Ours { driver, module });
            }
        }
    }
    all
}

/// With the kernel that starts by default.
pub(super) fn all_kernels(
    processor: Processor,
    card: Card,
    doubts: Doubts,
) -> Vec<(InstalledCachyos, DefaultKernel)> {
    let mut signatures = vec![
        Signed::No,
        Signed::LocalKey,
        Signed::OtherMokKey,
        Signed::PersonalKey,
    ];
    let mut defaults = vec![
        DefaultKernel::Fedora,
        DefaultKernel::FedoraSinceThisStart,
        DefaultKernel::Cachyos,
    ];
    let mut kernels = Vec::new();
    if doubts == Doubts::Some {
        signatures.push(Signed::Unknown);
        defaults.push(DefaultKernel::Unknown);
        kernels.push(InstalledCachyos::Unknown);
    }
    let right = variant(processor, card);
    let other = if right == Variant::Lto {
        Variant::Gcc
    } else {
        Variant::Lto
    };
    for signed in signatures {
        kernels.push(InstalledCachyos::Other { signed });
        for variant in [right, other] {
            kernels.push(InstalledCachyos::Ours { variant, signed });
        }
    }
    let mut all = vec![(InstalledCachyos::None, DefaultKernel::Fedora)];
    if doubts == Doubts::Some {
        all.push((InstalledCachyos::None, DefaultKernel::Unknown));
    }
    for kernel in kernels {
        for &default in &defaults {
            all.push((kernel, default));
        }
    }
    all
}

/// The one that fits, if the processor is recent enough.
pub(super) fn variant(processor: Processor, card: Card) -> Variant {
    match card {
        _ if processor == Processor::V2 => Variant::Lts,
        Card::NotNvidia | Card::TooOld | Card::Unlisted | Card::Unknown => Variant::Lto,
        Card::Nvidia(Series::Current) => Variant::Gcc,
        Card::Nvidia(Series::Legacy580) | Card::TwoSeries => Variant::Lts,
    }
}

/// Whether these facts can be together: a module is only accepted thanks to a key, and what another MOK
/// key signed tells that there is one.
pub(super) fn exists(facts: &Facts) -> bool {
    let keys = &facts.keys;
    if signed(facts) == Some(Signed::OtherMokKey)
        && keys.other == Answer::No
        && matches!(keys.local, LocalKey::Absent | LocalKey::Leaving)
    {
        return false;
    }
    let (is_built, module) = match facts.driver {
        InstalledDriver::None | InstalledDriver::Unknown => return true,
        InstalledDriver::RpmFusion { module } => (true, module),
        InstalledDriver::Ours { driver, module } => (is_built(driver), module),
    };
    let has_enrolled = keys.universal_blue == UniversalBlueKey::Enrolled;
    match module {
        Module::Missing | Module::Unknown => true,
        Module::NotYetUsed => awaits_restart(facts),
        Module::Refused => is_built || !has_enrolled,
        Module::Accepted | Module::RefusedByThisKernel if !is_built => {
            has_enrolled || keys.universal_blue == UniversalBlueKey::Unknown
        }
        Module::Accepted | Module::RefusedByThisKernel => {
            in_shim(keys.local)
                || is_doubtful(keys.local)
                || !is_setup(facts) && keys.personal != Answer::No
        }
    }
}

/// Without both, no driver of Pixodrome is for this computer.
pub(in crate::decision) fn has_known_card_and_firmware(facts: &Facts) -> bool {
    facts.firmware != Firmware::Unknown && !matches!(facts.card, Card::Unlisted | Card::Unknown)
}

/// Whether the key that signs this driver is accepted, or nothing checks it. An unknown key keeps
/// "Protected Games" from being touched.
pub(super) fn has_key_of(facts: &Facts, driver: Driver) -> bool {
    let keys = &facts.keys;
    let is_checked = facts.firmware == Firmware::On || is_setup(facts);
    if is_built(driver) {
        return !is_checked || keys.local == LocalKey::Enrolled;
    }
    let has_no_other =
        keys.other == Answer::No && matches!(keys.local, LocalKey::Absent | LocalKey::Requested);
    has_no_other && (!is_checked || keys.universal_blue == UniversalBlueKey::Enrolled)
}

/// Something waits for the next start, or for its MOK screen.
pub(in crate::decision) fn awaits_restart(facts: &Facts) -> bool {
    facts.awaits_restart
        || matches!(facts.keys.local, LocalKey::Requested | LocalKey::Leaving)
        || facts.keys.universal_blue == UniversalBlueKey::Requested
}

pub(super) fn is_built(driver: Driver) -> bool {
    matches!(driver, Driver::Performance(_))
}

fn in_shim(key: LocalKey) -> bool {
    matches!(
        key,
        LocalKey::Enrolled | LocalKey::Replaced | LocalKey::Leaving
    )
}

fn is_doubtful(key: LocalKey) -> bool {
    matches!(key, LocalKey::Unverified | LocalKey::Unknown)
}

pub(in crate::decision) fn is_setup(facts: &Facts) -> bool {
    matches!(facts.firmware, Firmware::SetupMode { .. })
}

/// How many facts are unknown, but the card.
pub(super) fn count_doubts(facts: &Facts) -> usize {
    let is_unknown = |answer| usize::from(answer == Answer::Undetermined);
    // Without a comparison, the unknown key is one or the other: a single doubt.
    is_unknown(facts.keys.other) * usize::from(!is_doubtful(facts.keys.local))
        + is_unknown(facts.keys.personal)
        + usize::from(facts.keys.universal_blue == UniversalBlueKey::Unknown)
        + usize::from(is_doubtful(facts.keys.local))
        + usize::from(
            facts.driver == InstalledDriver::Unknown || module(facts) == Some(Module::Unknown),
        )
        + usize::from(
            facts.cachyos == InstalledCachyos::Unknown || signed(facts) == Some(Signed::Unknown),
        )
        + usize::from(facts.default_kernel == DefaultKernel::Unknown)
}

/// Every computer that these facts can be.
pub(in crate::decision) fn possibilities(facts: &Facts) -> Vec<Facts> {
    let mut all = vec![*facts];
    if facts.firmware == Firmware::Unknown {
        split(&mut all, &[Firmware::On, Firmware::Off], |facts, value| {
            facts.firmware = value;
        });
    }
    // Once the keys are compared, the one that is there is one or the other.
    let besides = if facts.keys.other == Answer::Yes {
        Answer::Yes
    } else {
        Answer::No
    };
    if facts.keys.local == LocalKey::Unverified {
        split(
            &mut all,
            &[
                (LocalKey::Enrolled, besides),
                (LocalKey::Replaced, besides),
                (LocalKey::Absent, Answer::Yes),
            ],
            |facts, (local, other)| (facts.keys.local, facts.keys.other) = (local, other),
        );
    }
    if facts.keys.local == LocalKey::Unknown {
        split(
            &mut all,
            &[LocalKey::Absent, LocalKey::Enrolled],
            |facts, value| facts.keys.local = value,
        );
    }
    if facts.keys.universal_blue == UniversalBlueKey::Unknown {
        split(
            &mut all,
            &[UniversalBlueKey::Absent, UniversalBlueKey::Enrolled],
            |facts, value| facts.keys.universal_blue = value,
        );
    }
    let answers = [Answer::No, Answer::Yes];
    if facts.keys.personal == Answer::Undetermined {
        split(&mut all, &answers, |facts, value| {
            facts.keys.personal = value;
        });
    }
    if facts.driver == InstalledDriver::Unknown {
        let drivers = [
            InstalledDriver::None,
            InstalledDriver::RpmFusion {
                module: Module::Accepted,
            },
        ];
        split(&mut all, &drivers, |facts, value| facts.driver = value);
    }
    if module(facts) == Some(Module::Unknown) {
        let modules = [Module::Accepted, Module::Refused];
        split(&mut all, &modules, |facts, value| {
            *module_mut(facts).unwrap() = value;
        });
    }
    if facts.driver_to_complete == Answer::Undetermined {
        split(&mut all, &answers, |facts, value| {
            facts.driver_to_complete = value;
        });
    }
    if facts.cachyos == InstalledCachyos::Unknown {
        let kernels = [
            InstalledCachyos::None,
            InstalledCachyos::Other { signed: Signed::No },
            InstalledCachyos::Other {
                signed: Signed::LocalKey,
            },
        ];
        split(&mut all, &kernels, |facts, value| facts.cachyos = value);
    }
    if signed(facts) == Some(Signed::Unknown) {
        let signatures = [
            Signed::No,
            Signed::LocalKey,
            Signed::OtherMokKey,
            Signed::PersonalKey,
        ];
        split(&mut all, &signatures, |facts, value| {
            *signed_mut(facts).unwrap() = value;
        });
    }
    all.retain(exists);
    all
}

fn split<T: Copy>(all: &mut Vec<Facts>, values: &[T], set: impl Fn(&mut Facts, T)) {
    *all = all
        .iter()
        .flat_map(|facts| {
            values.iter().map(|value| {
                let mut facts = *facts;
                set(&mut facts, *value);
                facts
            })
        })
        .collect();
}

fn module(facts: &Facts) -> Option<Module> {
    module_mut(&mut { *facts }).copied()
}

fn signed(facts: &Facts) -> Option<Signed> {
    signed_mut(&mut { *facts }).copied()
}

fn module_mut(facts: &mut Facts) -> Option<&mut Module> {
    match &mut facts.driver {
        InstalledDriver::Ours { module, .. } | InstalledDriver::RpmFusion { module } => {
            Some(module)
        }
        InstalledDriver::None | InstalledDriver::Unknown => None,
    }
}

fn signed_mut(facts: &mut Facts) -> Option<&mut Signed> {
    match &mut facts.cachyos {
        InstalledCachyos::Ours { signed, .. } | InstalledCachyos::Other { signed } => Some(signed),
        InstalledCachyos::None | InstalledCachyos::Unknown => None,
    }
}

/// What the commands of these steps leave, before the next start.
pub(super) fn apply(facts: &Facts, steps: &[Step]) -> Facts {
    let mut facts = *facts;
    for step in steps {
        match *step {
            Step::EnrolUniversalBlueKey => {
                if facts.keys.universal_blue != UniversalBlueKey::Enrolled {
                    await_key(&mut facts, false, true);
                    facts.keys.universal_blue = UniversalBlueKey::Requested;
                }
            }
            Step::EnrolLocalKey => {
                let is_new = !in_shim(facts.keys.local);
                await_key(&mut facts, true, is_new);
                // Root finds that it is there, or cancels its removal.
                facts.keys.local = match facts.keys.local {
                    LocalKey::Enrolled | LocalKey::Leaving => LocalKey::Enrolled,
                    LocalKey::Absent
                    | LocalKey::Requested
                    | LocalKey::Replaced
                    | LocalKey::Unverified
                    | LocalKey::Unknown => LocalKey::Requested,
                };
            }
            // The commands of this one look for an update first. Those of the other one always sign anew.
            Step::InstallDriver(driver) if !is_built(driver) && is_whole(&facts, driver) => {}
            Step::InstallDriver(driver) => {
                // What they look for is then known.
                facts.driver_to_complete = Answer::No;
                facts.driver = InstalledDriver::Ours {
                    driver,
                    module: Module::NotYetUsed,
                };
                // It chooses the kernel of Fedora that it is made for.
                if !is_built(driver) {
                    facts.default_kernel = DefaultKernel::FedoraSinceThisStart;
                }
            }
            Step::FedoraByDefault => facts.default_kernel = DefaultKernel::FedoraSinceThisStart,
            // Its commands sign the files that they find in /boot.
            Step::SignCachyos if facts.has_no_kernel_to_sign => {}
            Step::SignCachyos => {
                if let Some(signed) = signed_mut(&mut facts) {
                    *signed = Signed::LocalKey;
                }
            }
            Step::InstallCachyos(variant) => {
                let signed = if facts.keys.local == LocalKey::Enrolled {
                    Signed::LocalKey
                } else {
                    Signed::No
                };
                facts.cachyos = InstalledCachyos::Ours { variant, signed };
                facts.has_no_kernel_to_sign = false;
            }
            Step::CachyosByDefault => facts.default_kernel = DefaultKernel::Cachyos,
            Step::RemoveLocalKey => {
                // Root compares the keys before it removes this one.
                if facts.keys.local == LocalKey::Unverified {
                    facts.keys.other = Answer::No;
                }
                if in_shim(facts.keys.local) || is_doubtful(facts.keys.local) {
                    facts.keys.local = LocalKey::Leaving;
                }
            }
            Step::AddEacEntry => facts.eac_entry = EacEntry::Installed,
        }
    }
    facts.awaits_restart |= steps.iter().any(|step| *step != Step::AddEacEntry);
    facts
}

/// This driver is there, and nothing of it lacks.
fn is_whole(facts: &Facts, driver: Driver) -> bool {
    let is_there = matches!(facts.driver, InstalledDriver::Ours { driver: there, module }
        if there == driver && module != Module::Missing);
    is_there && facts.driver_to_complete == Answer::No
}

/// These steps, then the next start, whose MOK screen is confirmed or missed.
pub(in crate::decision) fn next_start(facts: &Facts, steps: &[Step], is_confirmed: bool) -> Facts {
    let mut next = apply(facts, steps);
    let is_asked = next.keys.local == LocalKey::Requested || next.keys.local == LocalKey::Leaving;
    let is_new = facts.keys.local != LocalKey::Requested && facts.keys.local != LocalKey::Leaving;
    if is_asked && is_new && !is_confirmed {
        // Nothing changes.
        next.keys.local = facts.keys.local;
        next.keys.other = facts.keys.other;
        next.keys.personal = facts.keys.personal;
    }
    if facts.keys.universal_blue == UniversalBlueKey::Unknown && !is_confirmed {
        next.keys.universal_blue = UniversalBlueKey::Unknown;
    }
    // Its key was to leave, and stays.
    if facts.keys.local == LocalKey::Leaving {
        await_key(&mut next, true, !is_confirmed);
    }
    restart(&next, is_confirmed)
}

/// A driver that is refused for want of this key now waits for it.
fn await_key(facts: &mut Facts, is_local: bool, is_new: bool) {
    let is_signed_by_it = match facts.driver {
        InstalledDriver::Ours { driver, .. } => is_built(driver) == is_local,
        InstalledDriver::RpmFusion { .. } => is_local,
        InstalledDriver::None | InstalledDriver::Unknown => false,
    };
    if let Some(module) = module_mut(facts)
        && is_signed_by_it
        && is_new
        && *module == Module::Refused
    {
        *module = Module::NotYetUsed;
    }
}

fn restart(facts: &Facts, is_confirmed: bool) -> Facts {
    let mut next = *facts;
    next.awaits_restart = false;
    let has_former = signed(facts) == Some(Signed::OtherMokKey) && facts.keys.other == Answer::No;
    next.keys.local = match (facts.keys.local, is_confirmed) {
        (LocalKey::Requested, false) if has_former => LocalKey::Replaced,
        (LocalKey::Requested, true) | (LocalKey::Leaving, false) => LocalKey::Enrolled,
        (LocalKey::Requested, false) | (LocalKey::Leaving, true) => LocalKey::Absent,
        (other, _) => other,
    };
    next.keys.universal_blue = match (facts.keys.universal_blue, is_confirmed) {
        (UniversalBlueKey::Requested, true) => UniversalBlueKey::Enrolled,
        (UniversalBlueKey::Requested, false) => UniversalBlueKey::Absent,
        (other, _) => other,
    };
    if facts.default_kernel == DefaultKernel::FedoraSinceThisStart {
        next.default_kernel = DefaultKernel::Fedora;
    }
    // Nobody looks for their files any more.
    next.has_no_kernel_to_sign &= next.keys.local == LocalKey::Enrolled;
    settle_module(&mut next);
    next
}

/// The factory keys come back, or the user turns Secure Boot on.
pub(in crate::decision) fn secure(facts: &Facts) -> Facts {
    let mut next = *facts;
    if is_setup(facts) {
        next.keys.personal = Answer::No;
    }
    next.firmware = Firmware::On;
    settle_module(&mut next);
    next
}

/// What Secure Boot says of the module, now that the keys are what they are.
fn settle_module(facts: &mut Facts) {
    let keys = facts.keys;
    let is_setup = is_setup(facts);
    let is_ours_signed = matches!(
        facts.driver,
        InstalledDriver::Ours {
            driver: Driver::Protected(_),
            ..
        }
    );
    let default_kernel = facts.default_kernel;
    let Some(module) = module_mut(facts) else {
        return;
    };
    if matches!(module, Module::Missing | Module::Unknown) {
        return;
    }
    let has_key = if is_ours_signed {
        // A module that is accepted tells what nothing else could.
        keys.universal_blue == UniversalBlueKey::Enrolled
            || keys.universal_blue == UniversalBlueKey::Unknown && *module == Module::Accepted
    } else {
        let by_firmware = keys.personal == Answer::Yes;
        match *module {
            // Signed earlier, by any of these keys.
            Module::Accepted | Module::RefusedByThisKernel => {
                in_shim(keys.local) || is_doubtful(keys.local) || by_firmware && !is_setup
            }
            Module::Refused => false,
            // Signed by the local key of today.
            Module::NotYetUsed | Module::Missing | Module::Unknown => {
                keys.local == LocalKey::Enrolled
            }
        }
    };
    let is_kept_kernel = *module == Module::RefusedByThisKernel
        && default_kernel != DefaultKernel::Fedora
        && !in_shim(keys.local);
    *module = match (has_key, is_kept_kernel) {
        (true, true) => Module::RefusedByThisKernel,
        (true, false) => Module::Accepted,
        (false, _) => Module::Refused,
    };
}

/// Whether the kernel that comes next starts. Without a rule, it is any of those installed.
pub(in crate::decision) fn starts(facts: &Facts) -> bool {
    let default = facts.default_kernel;
    if matches!(
        default,
        DefaultKernel::Fedora | DefaultKernel::FedoraSinceThisStart
    ) || facts.firmware != Firmware::On
        // Without a file, none is chosen: the one of Fedora starts.
        || facts.has_no_kernel_to_sign
    {
        return true;
    }
    if default == DefaultKernel::Unknown && facts.accepts_other_kernels != Answer::Yes {
        return false;
    }
    let keys = &facts.keys;
    match facts.cachyos {
        InstalledCachyos::None => true,
        InstalledCachyos::Unknown => false,
        InstalledCachyos::Ours { signed, .. } | InstalledCachyos::Other { signed } => {
            match signed {
                Signed::No | Signed::Unknown => false,
                Signed::LocalKey => keys.local == LocalKey::Enrolled,
                // The one of before goes with the one of today.
                Signed::OtherMokKey => {
                    keys.other != Answer::No
                        || !matches!(keys.local, LocalKey::Absent | LocalKey::Leaving)
                }
                Signed::PersonalKey => keys.personal == Answer::Yes,
            }
        }
    }
}

/// Whether an installed driver displays, with the kernel that comes next.
pub(super) fn displays(facts: &Facts) -> bool {
    let (is_built, module) = match facts.driver {
        InstalledDriver::None | InstalledDriver::Unknown => return false,
        InstalledDriver::RpmFusion { module } => (true, module),
        InstalledDriver::Ours { driver, module } => (is_built(driver), module),
    };
    let on_fedora = matches!(
        facts.default_kernel,
        DefaultKernel::Fedora | DefaultKernel::FedoraSinceThisStart
    ) || facts.cachyos == InstalledCachyos::None
        || facts.has_no_kernel_to_sign;
    if module == Module::Missing || !on_fedora && !is_built {
        return false;
    }
    if facts.firmware != Firmware::On {
        return true;
    }
    // A CachyOS kernel only trusts what shim has.
    let is_trusted = on_fedora || in_shim(facts.keys.local);
    module == Module::Accepted && is_trusted && starts(facts)
}
