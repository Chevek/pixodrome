//! The decision next to the former rules, which only this test still uses, on the simulated computers
//! of the proof. Each difference has a cause, below: either the former plan breaks a rule of the
//! specification, or both say the same with other words. The warnings are in [`shown`]. Until the
//! former rules leave the repository.
//!
//! `PIXODROME_COMPARE=all cargo test --locked --release -p pixodrome-engine --lib comparison --
//! --nocapture` goes through all of them, and counts each cause.

mod shown;

use super::proof::computers::Doubts;
use super::simulated::{CATALOGUE, analysis, every_computer};
use super::*;
use crate::{Analysis, Choices, LeftoverOutcome, LeftoverRole, Plan, Warning, former::former_plan};
use std::collections::BTreeMap;
use std::fmt::Debug;
use std::sync::atomic::{AtomicUsize, Ordering};

/// What the user adds and refuses. The names of the drivers and of the kernel are those of
/// [`choices`].
pub(super) const REQUESTS: [Request; 17] = [
    Request::adds(&[]),
    Request::adds(&["performance"]),
    Request::adds(&["protected"]),
    Request::adds(&["cachyos"]),
    Request::adds(&["kernel-fedora-default"]),
    Request::adds(&["eac-boot-entry"]),
    Request::adds(&["eac-boot-entry", "protected"]),
    Request::adds(&["akmods-key-removal"]),
    Request::adds(&["secure-boot-mok"]),
    Request::adds(&["cachyos", "performance"]),
    Request::adds(&["performance", "secure-boot-mok"]),
    Request::adds(&["performance", "eac-boot-entry"]),
    Request::adds(&["cachyos", "kernel-fedora-default"]),
    Request::adds(&["cachyos", "eac-boot-entry"]),
    Request::refuses(&["performance", "protected"]),
    Request::refuses(&["cachyos"]),
    Request::refuses(&["eac-boot-entry"]),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Request {
    added: &'static [&'static str],
    refused: &'static [&'static str],
}

impl Request {
    const fn adds(added: &'static [&'static str]) -> Self {
        Self {
            added,
            refused: &[],
        }
    }

    const fn refuses(refused: &'static [&'static str]) -> Self {
        Self {
            added: &[],
            refused,
        }
    }

    fn asks(&self, name: &str) -> bool {
        self.added.contains(&name)
    }

    pub(super) fn choices(&self, facts: &Facts) -> Choices {
        let is_legacy = facts.card == Card::Nvidia(Series::Legacy580);
        let ids = |names: &[&str]| {
            let id = |name: &&str| match *name {
                "performance" if is_legacy => "nvidia-driver-580xx".to_owned(),
                "performance" => "nvidia-driver".to_owned(),
                "protected" if is_legacy => "nvidia-signed-580xx".to_owned(),
                "protected" => "nvidia-signed".to_owned(),
                // Each one asks for the one of this computer.
                "cachyos" => "kernel-cachyos-lto".to_owned(),
                other => other.to_owned(),
            };
            names.iter().map(id).collect()
        };
        Choices {
            added: ids(self.added),
            refused: ids(self.refused),
        }
    }
}

/// What both say, besides the steps. Those that only the decision has are not here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Message {
    StartupMenu,
    ModuleMissing,
    KeyFirst,
    EntryLater,
    GamesOnRequest,
    OtherKey,
    CardTooOld,
    TwoSeries,
    ChooseDriver,
    DriverKept,
    DriverRefused,
    KernelRefused(crate::KernelRefusal),
    KernelUnknown,
    KernelWithoutDriver,
    KernelNotSigned,
    KernelSuperseded,
    KernelNeedsPerformance,
    KeyNextToProtectedGames,
    EntryNextToDriver,
    OlderKernelPossible,
    OlderKernelKept,
    FormerKey,
    FactoryKeys,
    NotReady,
}

/// The steps that have something to run now, and the messages.
#[derive(Debug, Default)]
struct Said {
    steps: Vec<Step>,
    messages: Vec<Message>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Difference {
    /// The former plan has it, the decision does not.
    LessStep(Step),
    MoreStep(Step),
    LessMessage(Message),
    MoreMessage(Message),
    /// Only one of them refuses the whole request.
    OnlyPlanRefuses,
    OnlyDecisionRefuses(Contradiction),
}

/// Why they differ. The first ones are faults of the former plan.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Cause {
    /// A driver that works is not replaced before the key of the next one is confirmed: the MOK
    /// screen can be missed. Decided on 29 December 2026 for "Protected Games", in the specification
    /// for the local key.
    WorkingDriverWaits,
    /// The plan asks for the local key by itself, for a driver that is there. Only the user asks for
    /// it.
    KeyWithoutRequest,
    /// The plan enrols the local key next to "Protected Games", which then lose their games.
    KeyNextToProtectedGames,
    /// The plan brings the entry of the protected games next to a driver that this computer built,
    /// or announces it: these games refuse this driver.
    EntryNextToBuiltDriver,
    /// The plan does not see that the local key comes at the next start.
    KeyIsComing,
    /// The plan does not see that the local key leaves at the next start.
    KeyIsLeaving,
    /// While the module of the driver is missing, the plan leaves the default place to a kernel that
    /// Secure Boot refuses, and does not tell that it is refused.
    RefusedKernelDuringRepair,
    /// The key that signs the module is already asked for: the plan does not build it again by
    /// itself.
    RepairWaitsForNothing,
    /// The plan gives the default place to a CachyOS kernel next to "Protected Games", whose driver
    /// does not work with it, or does not tell that they do not go together.
    CachyosNextToProtectedGames,
    /// The plan forgets the driver that RPM Fusion has for a card too old for those of Pixodrome: a
    /// CachyOS kernel that only the former key signed refuses it, and it is lost with the local key.
    DriverOfOldCard,
    /// With two cards, the plan goes from the series that is there to the other one.
    OtherSeries,
    /// The kernel that is asked for only needs the former key, so the plan proposes to remove the
    /// local one for the protected games. The decision does not go that far.
    KernelOfFormerKeyOnRequest,
    /// The decision gives its reason for what is not possible, where the plan only leaves it out.
    ReasonOfRefusal,
    /// The decision announces everything that waits, the plan only what was asked for by name.
    NextStepsAnnounced,
    /// One explanation for one cause: a refused kernel does not start at all, so whether it has a
    /// driver is not told.
    OneExplanation,
    /// The plan goes on as if a driver that it did not look for, or without an answer, were not
    /// there. The decision looks for it, and counts it in doubt: the local key stays, a kernel that
    /// would refuse it gives way, and the factory keys do not come back.
    DriverInDoubt,
    /// Nothing tells whether the former key signed the driver, or whether the firmware still has it.
    /// The plan says that this driver is refused, and trusts a kernel that this key signed. The
    /// decision says nothing of the driver, and asks for the local key with this kernel.
    FormerKeyInDoubt,
    /// The module is missing: the decision keeps the other messages for after the repair, or tells
    /// what it found of the driver.
    RepairFirst,
}

struct Situation<'a> {
    facts: &'a Facts,
    request: Request,
    plan: Option<&'a Said>,
    decision: Option<&'a Said>,
    /// All the steps that the decision announces.
    later: &'a [Step],
    left_out: &'a [(Part, Contradiction)],
}

impl Situation<'_> {
    fn cause(&self, difference: Difference) -> Option<Cause> {
        use Difference::{
            LessMessage, LessStep, MoreMessage, MoreStep, OnlyDecisionRefuses, OnlyPlanRefuses,
        };
        let keys = &self.facts.keys;
        let (is_leaving, is_coming) = (
            keys.local == LocalKey::Leaving,
            keys.local == LocalKey::Requested,
        );
        let module = match self.facts.driver {
            InstalledDriver::Ours { module, .. } | InstalledDriver::RpmFusion { module } => {
                Some(module)
            }
            InstalledDriver::None | InstalledDriver::Unknown => None,
        };
        let is_missing = module == Some(Module::Missing);
        let has_protected = matches!(
            self.facts.driver,
            InstalledDriver::Ours {
                driver: Driver::Protected(_),
                ..
            }
        );
        let has_built = self.facts.driver != InstalledDriver::None && !has_protected;
        let is_old_with_driver = self.facts.card == Card::TooOld && has_built;
        let asks = |name| self.request.asks(name);
        let is_followed = |part| self.left_out.iter().all(|(other, _)| *other != part);
        let asks_for_key = asks("secure-boot-mok") && is_followed(Part::LocalKey)
            || asks("performance") && is_followed(Part::Driver)
            || asks("cachyos") && is_followed(Part::Kernel);
        let says = |message| self.decision.is_some_and(|d| d.messages.contains(&message));
        let has_step = |step| self.decision.is_some_and(|d| d.steps.contains(&step));
        let waits = |wanted: fn(&Driver) -> bool| {
            let mut later = self.later.iter();
            later.any(|step| matches!(step, Step::InstallDriver(driver) if wanted(driver)))
        };
        let is_refused = self.decision.is_some_and(|d| {
            let mut messages = d.messages.iter();
            messages.any(|message| matches!(message, Message::KernelRefused(_)))
        });
        let protected_waits = waits(|driver| matches!(driver, Driver::Protected(_)));
        let performance_waits = waits(|driver| matches!(driver, Driver::Performance(_)));
        let two_series = self.facts.card == Card::TwoSeries;

        Some(match difference {
            LessStep(Step::InstallDriver(Driver::Protected(_))) if protected_waits => {
                Cause::WorkingDriverWaits
            }
            LessStep(Step::RemoveLocalKey | Step::FedoraByDefault | Step::AddEacEntry)
                if protected_waits =>
            {
                Cause::WorkingDriverWaits
            }
            LessStep(Step::InstallDriver(Driver::Performance(_))) if performance_waits => {
                Cause::WorkingDriverWaits
            }
            LessStep(Step::EnrolLocalKey) if has_protected && asks("secure-boot-mok") => {
                Cause::KeyNextToProtectedGames
            }
            MoreStep(Step::AddEacEntry | Step::EnrolUniversalBlueKey)
                if has_protected && asks("secure-boot-mok") =>
            {
                Cause::KeyNextToProtectedGames
            }
            LessStep(Step::EnrolLocalKey) if !asks_for_key => Cause::KeyWithoutRequest,
            LessStep(Step::InstallDriver(Driver::Performance(_)))
                if is_missing && !asks_for_key && !has_step(Step::EnrolLocalKey) =>
            {
                Cause::KeyWithoutRequest
            }
            LessStep(Step::AddEacEntry) if has_built => Cause::EntryNextToBuiltDriver,
            LessStep(
                Step::AddEacEntry
                | Step::EnrolUniversalBlueKey
                | Step::InstallDriver(Driver::Protected(_)),
            ) if is_coming => Cause::KeyIsComing,
            MoreStep(Step::InstallDriver(Driver::Performance(_)) | Step::CachyosByDefault)
                if is_coming && self.facts.driver == InstalledDriver::None =>
            {
                Cause::KeyIsComing
            }
            MoreStep(Step::EnrolUniversalBlueKey | Step::InstallDriver(Driver::Protected(_)))
            | LessStep(Step::InstallDriver(Driver::Performance(_)) | Step::CachyosByDefault)
                if is_leaving =>
            {
                Cause::KeyIsLeaving
            }
            OnlyDecisionRefuses(
                Contradiction::LocalKeyWithProtectedGames
                | Contradiction::PerformanceWithProtectedGames,
            ) if is_leaving => Cause::KeyIsLeaving,
            MoreStep(Step::FedoraByDefault) if is_missing && is_refused => {
                Cause::RefusedKernelDuringRepair
            }
            MoreStep(Step::InstallDriver(Driver::Performance(_))) if is_missing => {
                Cause::RepairWaitsForNothing
            }
            LessStep(Step::CachyosByDefault) if has_protected => Cause::CachyosNextToProtectedGames,
            MoreStep(Step::FedoraByDefault | Step::EnrolLocalKey)
                if is_old_with_driver && self.is_signed_by_former_key() =>
            {
                Cause::DriverOfOldCard
            }
            LessStep(Step::CachyosByDefault)
                if is_old_with_driver && self.is_signed_by_former_key() =>
            {
                Cause::DriverOfOldCard
            }
            LessStep(Step::RemoveLocalKey | Step::FedoraByDefault)
            | MoreStep(Step::SignCachyos | Step::CachyosByDefault)
                if is_old_with_driver && asks("akmods-key-removal") =>
            {
                Cause::DriverOfOldCard
            }
            LessStep(Step::InstallDriver(Driver::Protected(_)))
            | MoreStep(Step::InstallDriver(Driver::Protected(_)))
                if two_series =>
            {
                Cause::OtherSeries
            }
            // The plan believes that both are possible, or else would have dropped one too.
            OnlyPlanRefuses if has_built => Cause::EntryNextToBuiltDriver,
            OnlyPlanRefuses if is_coming => Cause::KeyIsComing,
            OnlyPlanRefuses if has_protected => Cause::ReasonOfRefusal,

            MoreMessage(Message::KernelNeedsPerformance | Message::KeyNextToProtectedGames) => {
                Cause::ReasonOfRefusal
            }
            // The rest is decided without the part that is not possible.
            MoreMessage(Message::GamesOnRequest | Message::OtherKey)
                if says(Message::KernelNeedsPerformance)
                    || says(Message::KeyNextToProtectedGames) =>
            {
                Cause::ReasonOfRefusal
            }
            MoreMessage(Message::KeyFirst) => Cause::NextStepsAnnounced,
            MoreMessage(Message::EntryLater) => Cause::NextStepsAnnounced,
            LessMessage(Message::EntryNextToDriver) => Cause::EntryNextToBuiltDriver,
            LessMessage(Message::EntryLater | Message::GamesOnRequest | Message::OtherKey)
                if has_built =>
            {
                Cause::EntryNextToBuiltDriver
            }
            LessMessage(Message::GamesOnRequest | Message::OtherKey)
                if asks("cachyos") && self.is_signed_by_former_key() =>
            {
                Cause::KernelOfFormerKeyOnRequest
            }
            LessMessage(Message::KernelWithoutDriver) if is_refused => Cause::OneExplanation,
            MoreMessage(Message::KernelRefused(_)) if is_missing => {
                Cause::RefusedKernelDuringRepair
            }
            MoreMessage(Message::KernelRefused(_)) if is_old_with_driver => Cause::DriverOfOldCard,
            MoreMessage(Message::KernelWithoutDriver) => Cause::CachyosNextToProtectedGames,
            LessMessage(_) | MoreMessage(_) if is_missing => Cause::RepairFirst,
            LessMessage(Message::DriverRefused)
                if module == Some(Module::Unknown) && keys.personal != Answer::No =>
            {
                Cause::FormerKeyInDoubt
            }
            LessStep(Step::AddEacEntry | Step::CachyosByDefault)
            | MoreStep(Step::EnrolLocalKey)
            | OnlyDecisionRefuses(Contradiction::LocalKeyWithProtectedGames)
                if keys.personal == Answer::Undetermined && self.is_signed_by_former_key() =>
            {
                Cause::FormerKeyInDoubt
            }
            LessStep(Step::CachyosByDefault)
            | MoreStep(Step::EnrolLocalKey)
            | OnlyDecisionRefuses(Contradiction::LocalKeyWithProtectedGames)
                if self.facts.driver == InstalledDriver::Unknown
                    && self.is_signed_by_former_key() =>
            {
                Cause::DriverInDoubt
            }
            LessMessage(Message::FactoryKeys | Message::NotReady)
            | MoreMessage(Message::NotReady | Message::FactoryKeys | Message::DriverRefused)
                if matches!(self.facts.card, Card::Unlisted | Card::Unknown)
                    || self.facts.firmware == Firmware::Unknown =>
            {
                Cause::DriverInDoubt
            }
            LessMessage(Message::ChooseDriver | Message::DriverKept | Message::FactoryKeys)
            | MoreMessage(
                Message::DriverKept
                | Message::NotReady
                | Message::KernelRefused(
                    crate::KernelRefusal::RefusesDriver | crate::KernelRefusal::Undetermined,
                ),
            )
            | LessStep(Step::FedoraByDefault | Step::RemoveLocalKey)
            | MoreStep(
                Step::FedoraByDefault
                | Step::SignCachyos
                | Step::CachyosByDefault
                | Step::AddEacEntry,
            ) if self.facts.driver == InstalledDriver::Unknown => Cause::DriverInDoubt,
            LessStep(_)
            | MoreStep(_)
            | LessMessage(_)
            | MoreMessage(_)
            | OnlyPlanRefuses
            | OnlyDecisionRefuses(_) => return None,
        })
    }

    /// Or perhaps.
    fn is_signed_by_former_key(&self) -> bool {
        match self.facts.cachyos {
            InstalledCachyos::Ours { signed, .. } | InstalledCachyos::Other { signed } => {
                matches!(signed, Signed::PersonalKey | Signed::Unknown)
            }
            InstalledCachyos::None | InstalledCachyos::Unknown => false,
        }
    }

    fn differences(&self) -> Vec<Difference> {
        let (Some(plan), Some(decision)) = (self.plan, self.decision) else {
            return Vec::new();
        };
        let mut all = only_in(&plan.steps, &decision.steps, Difference::LessStep);
        all.extend(only_in(&decision.steps, &plan.steps, Difference::MoreStep));
        // With other steps, the messages are about something else.
        if !all.is_empty() {
            return all;
        }
        let (plan, decision) = (&plan.messages, &decision.messages);
        // The plan says twice what keeps the protected games out, and that a driver stays.
        let is_said = |message: &Difference| match message {
            Difference::LessMessage(Message::KeyNextToProtectedGames) => {
                decision.contains(&Message::GamesOnRequest)
                    || decision.contains(&Message::OtherKey)
                    // Who refuses this driver or this entry does not play them.
                    || !self.request.refused.is_empty()
            }
            Difference::LessMessage(Message::DriverKept) => {
                let mut later = self.later.iter();
                later.any(|step| matches!(step, Step::InstallDriver(_)))
            }
            Difference::LessStep(_)
            | Difference::MoreStep(_)
            | Difference::LessMessage(_)
            | Difference::MoreMessage(_)
            | Difference::OnlyPlanRefuses
            | Difference::OnlyDecisionRefuses(_) => false,
        };
        all.extend(only_in(plan, decision, Difference::LessMessage));
        all.retain(|message| !is_said(message));
        all.extend(only_in(decision, plan, Difference::MoreMessage));
        all
    }
}

fn only_in<T: Copy + PartialEq>(
    these: &[T],
    others: &[T],
    difference: fn(T) -> Difference,
) -> Vec<Difference> {
    let only = these.iter().filter(|item| !others.contains(item));
    only.map(|item| difference(*item)).collect()
}

fn said_by_plan(plan: &Plan, entries: &Entries) -> Said {
    let steps = Step::ALL.into_iter();
    let steps = steps.filter(|step| {
        let mut retained = plan.retained.iter();
        retained.any(|r| r.to_run() && r.modification.id == entries.get(*step).id)
    });
    let mut messages: Vec<_> = plan
        .warnings
        .iter()
        .flat_map(|warning| messages(warning, entries))
        .collect();
    let driver = &entries.leftover(LeftoverRole::OtherDriver).id;
    let stays = |outcome: &LeftoverOutcome| {
        matches!(
            outcome,
            LeftoverOutcome::LeftInPlace(_) | LeftoverOutcome::Uncertain { .. }
        )
    };
    let mut leftovers = plan.leftovers.iter();
    if leftovers.any(|planned| planned.leftover.id == *driver && stays(&planned.outcome)) {
        messages.push(Message::DriverKept);
    }
    Said {
        steps: steps.collect(),
        messages,
    }
}

fn messages(warning: &Warning, entries: &Entries) -> Vec<Message> {
    let is_kernel = |id: &String| {
        let mut variants = [Variant::Lto, Variant::Gcc, Variant::Lts].into_iter();
        variants.any(|variant| entries.get(Step::InstallCachyos(variant)).id == *id)
    };
    let message = match warning {
        Warning::DriverModuleMissing { .. } => Message::ModuleMissing,
        Warning::DefaultKernelIgnored { .. } => Message::StartupMenu,
        Warning::LocalKeyFirst { .. } => Message::KeyFirst,
        Warning::EacEntryLater { .. } => Message::EntryLater,
        Warning::ProtectedGamesOnRequest { .. } => Message::GamesOnRequest,
        Warning::OtherUnknownKey { .. } => Message::OtherKey,
        Warning::TurnSecureBootBackOn { .. } => Message::FactoryKeys,
        Warning::NotReadyForSecureBoot { .. } => Message::NotReady,
        Warning::FormerPersonalKey { .. } => Message::FormerKey,
        Warning::UnsignedKernels { .. } => Message::KernelNotSigned,
        Warning::SupersededKernel { .. } => Message::KernelSuperseded,
        Warning::RefusedKernels { refused, .. } => Message::KernelRefused(refused.cause),
        Warning::OlderKernelPossible { .. } => Message::OlderKernelPossible,
        Warning::KernelKept { .. } => Message::OlderKernelKept,
        Warning::NvidiaTooOld => Message::CardTooOld,
        Warning::NvidiaTwoSeries => Message::TwoSeries,
        Warning::NvidiaFreeDriver => Message::ChooseDriver,
        Warning::NvidiaKeyMissing { .. } => Message::DriverRefused,
        Warning::KernelNeedsDriver { .. } => Message::KernelNeedsPerformance,
        Warning::KernelsUnknown { .. } => Message::KernelUnknown,
        Warning::KernelWithoutDriver { .. } => Message::KernelWithoutDriver,
        Warning::AppliedIncompatible { applied, with } => {
            let mut all = Vec::new();
            if is_kernel(applied) || with.iter().any(is_kernel) {
                all.push(Message::KernelWithoutDriver);
            }
            let key = &entries.get(Step::EnrolLocalKey).id;
            if applied == key || with.contains(key) {
                all.push(Message::KeyNextToProtectedGames);
            }
            if with.contains(&entries.get(Step::AddEacEntry).id) {
                all.push(Message::EntryNextToDriver);
            }
            assert!(!all.is_empty(), "{warning:?}");
            return all;
        }
        Warning::LeftoverIncompatible { leftover, .. } => {
            if *leftover == entries.leftover(LeftoverRole::OtherDriver).id {
                Message::EntryNextToDriver
            } else {
                Message::KernelWithoutDriver
            }
        }
        // Not about the decision, or what the steps already say.
        Warning::RestartExpected(_)
        | Warning::EacEntryBlocked { .. }
        | Warning::OlderKernel { .. }
        | Warning::UnknownKernel { .. }
        | Warning::AppliedReplaced { .. }
        | Warning::AppliedKept { .. }
        | Warning::UnsupportedReplacement { .. }
        | Warning::AppliedIncompatibleLeftover { .. }
        | Warning::AppliedRefused { .. } => return Vec::new(),
    };
    vec![message]
}

fn said_by_decision(followed: &Followed, entries: &Entries, analysis: &Analysis) -> Said {
    let Followed { decision, left_out } = followed;
    let is_to_run = |step: &&Step| analysis.state(entries.get(**step)).to_run();
    let mut messages: Vec<_> = decision.notes.iter().filter_map(message).collect();
    if decision.later.contains(&Step::AddEacEntry) {
        messages.push(Message::EntryLater);
    }
    messages.extend(left_out.iter().filter_map(|(_, reason)| match reason {
        Contradiction::CachyosNeedsPerformance => Some(Message::KernelNeedsPerformance),
        Contradiction::LocalKeyWithProtectedGames => Some(Message::KeyNextToProtectedGames),
        Contradiction::NotPossibleHere(_)
        | Contradiction::CachyosWithProtectedDriver
        | Contradiction::PerformanceWithProtectedGames
        | Contradiction::ProtectedGamesNeedTheirDriver
        | Contradiction::NeedsRefused(_)
        | Contradiction::TwoDrivers
        | Contradiction::TwoDefaultKernels => None,
    }));
    Said {
        steps: decision.now.iter().filter(is_to_run).copied().collect(),
        messages,
    }
}

fn message(note: &Note) -> Option<Message> {
    Some(match note {
        Note::DefaultKernelIgnored { .. } => Message::StartupMenu,
        Note::DriverModuleMissing => Message::ModuleMissing,
        Note::KeyFirst => Message::KeyFirst,
        Note::ProtectedGamesOnRequest => Message::GamesOnRequest,
        Note::OtherUnknownKey => Message::OtherKey,
        Note::CardTooOld => Message::CardTooOld,
        Note::TwoSeries => Message::TwoSeries,
        Note::ChooseDriver => Message::ChooseDriver,
        Note::DriverKept => Message::DriverKept,
        Note::DriverRefused => Message::DriverRefused,
        Note::KernelRefused(refusal) => Message::KernelRefused((*refusal).into()),
        Note::KernelWithoutDriver => Message::KernelWithoutDriver,
        Note::KernelNotSigned => Message::KernelNotSigned,
        Note::KernelSuperseded(_) => Message::KernelSuperseded,
        Note::OlderKernelPossible => Message::OlderKernelPossible,
        Note::OlderKernelKept => Message::OlderKernelKept,
        Note::FormerPersonalKey => Message::FormerKey,
        Note::RestoreFactoryKeys => Message::FactoryKeys,
        Note::NotReadyForFactoryKeys => Message::NotReady,
        Note::CardUnlisted | Note::CardUnknown | Note::FirmwareUnknown | Note::KernelUnknown => {
            return None;
        }
    })
}

/// How many situations each cause explains, and an example of what nothing explains.
#[derive(Default)]
struct Found {
    situations: usize,
    different: usize,
    causes: BTreeMap<Cause, usize>,
    unexplained: BTreeMap<String, (usize, String)>,
    /// What the former plan told and the present one does not, and what takes its place.
    instead: BTreeMap<shown::Instead, usize>,
}

impl Found {
    fn add(&mut self, other: Self) {
        self.situations += other.situations;
        self.different += other.different;
        for (cause, count) in other.causes {
            *self.causes.entry(cause).or_default() += count;
        }
        for (instead, count) in other.instead {
            *self.instead.entry(instead).or_default() += count;
        }
        for (difference, (count, example)) in other.unexplained {
            let entry = self.unexplained.entry(difference);
            entry.or_insert((0, example)).0 += count;
        }
    }
}

fn compare(facts: &Facts, entries: &Entries, found: &mut Found) {
    let analysis = analysis(facts);
    let facts = Facts::new(entries, &analysis);
    for request in REQUESTS {
        let choices = request.choices(&facts);
        let plan = former_plan(&CATALOGUE, &analysis, &choices);
        if let Ok(former) = &plan {
            shown::compare(former, &facts, request, &analysis, found);
        }
        let followed = Wish::new(entries, &facts, &choices).and_then(|wish| follow(&facts, &wish));
        let said_by_plan = plan.as_ref().ok().map(|plan| said_by_plan(plan, entries));
        let said = followed
            .as_ref()
            .ok()
            .map(|followed| said_by_decision(followed, entries, &analysis));
        let situation = Situation {
            facts: &facts,
            request,
            plan: said_by_plan.as_ref(),
            decision: said.as_ref(),
            later: followed
                .as_ref()
                .map_or(&[][..], |followed| &followed.decision.later),
            left_out: followed
                .as_ref()
                .map_or(&[][..], |followed| &followed.left_out),
        };
        let differences = match (&plan, &followed) {
            (Err(_), Ok(_)) => vec![Difference::OnlyPlanRefuses],
            (Ok(_), Err(reason)) => vec![Difference::OnlyDecisionRefuses(*reason)],
            _ => situation.differences(),
        };

        found.situations += 1;
        found.different += usize::from(!differences.is_empty());
        let mut causes = Vec::new();
        for difference in differences {
            match situation.cause(difference) {
                Some(cause) if causes.contains(&cause) => {}
                Some(cause) => {
                    causes.push(cause);
                    *found.causes.entry(cause).or_default() += 1;
                }
                None => {
                    let example = || {
                        let said = (&said_by_plan, &said);
                        format!("{request:?}\n{facts:?}\n{said:?}")
                    };
                    let key = format!("{difference:?}");
                    let entry = found.unexplained.entry(key);
                    entry.or_insert_with(|| (0, example())).0 += 1;
                }
            }
        }
    }
}

/// Each difference has one of the causes above, and each cause is still of use.
#[test]
fn every_difference_with_the_former_plan_has_a_cause() {
    let is_whole = std::env::var("PIXODROME_COMPARE").is_ok_and(|value| value == "all");
    let step = if is_whole { 1 } else { SAMPLE };
    let all = every_computer(Doubts::None).chain(every_computer(Doubts::Some));
    let processors = [
        Processor::V3,
        Processor::V2,
        Processor::V3,
        Processor::BelowV2,
        Processor::V3,
        Processor::Unknown,
    ];
    let computers: Vec<_> = all
        .step_by(step)
        .zip(processors.into_iter().cycle())
        .map(|(facts, processor)| Facts { processor, ..facts })
        .chain([ALL_GOES_WITH_AN_UNKNOWN_CARD])
        .collect();

    let entries = Entries::new(&CATALOGUE).unwrap();
    let next = AtomicUsize::new(0);
    let work = || {
        let mut found = Found::default();
        while let Some(facts) = computers.get(next.fetch_add(1, Ordering::Relaxed)) {
            compare(facts, &entries, &mut found);
        }
        found
    };
    let mut found = Found::default();
    std::thread::scope(|scope| {
        let workers = std::thread::available_parallelism().unwrap().get();
        let workers: Vec<_> = (0..workers).map(|_| scope.spawn(work)).collect();
        for worker in workers {
            found.add(worker.join().unwrap());
        }
    });

    println!(
        "{} computers, {} situations, {} different",
        computers.len(),
        found.situations,
        found.different
    );
    for (cause, count) in &found.causes {
        println!("{count:8} {cause:?}");
    }
    for (instead, count) in &found.instead {
        println!("{count:8} {instead:?}");
    }
    for (difference, (count, example)) in &found.unexplained {
        println!("{count:8} UNEXPLAINED {difference}\n{example}");
    }
    assert!(found.unexplained.is_empty(), "see the list above");
    assert_eq!(found.causes.len(), Cause::RepairFirst as usize + 1);
    let instead = shown::Instead::ModuleIsMissing as usize + 1;
    assert_eq!(found.instead.len(), instead);
}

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
    cachyos: InstalledCachyos::None,
    default_kernel: DefaultKernel::Fedora,
    older_kernel: OlderKernel::NotPossible,
    eac_entry: EacEntry::Possible,
    menu_follows_default: Answer::Yes,
    awaits_restart: false,
};

/// One computer in so many: a prime number, so that each value of each fact comes with those of the
/// others.
const SAMPLE: usize = 211;
