//! What the analysis knows, converted once into the types of the decision. The plan converts what it
//! found without root, and the root helper what it found by itself, with
//! [`Analysis::check_decision_states`]: what a check that needs root answered always comes before
//! the copy that everyone can read.

use super::entries::Entries;
use super::{
    Card, DefaultKernel, Driver, EacEntry, Facts, Firmware, InstalledCachyos, InstalledDriver,
    Keys, LocalKey, Module, OlderKernel, Processor, Series, Signed, Step, UniversalBlueKey,
    Variant,
};
use crate::driver_module::DriverSignature;
use crate::role::LeftoverRole;
use crate::states::{Presence, Signer};
use crate::suitability::{may_have_its_hardware, suits, unsuited_reasons};
use crate::{
    Analysis, Answer, Detection, ExcludedReason, State, UndeterminedReason, UnfinishedDriver,
};

impl Facts {
    /// Of an analysis whose states are checked.
    pub(crate) fn new(entries: &Entries, analysis: &Analysis) -> Self {
        let source = Source { entries, analysis };
        let keys = source.keys();
        let driver = source.driver();
        let cachyos = source.cachyos(keys.local);
        Self {
            processor: source.processor(),
            card: source.card(),
            firmware: source.firmware(),
            keys,
            driver,
            driver_to_complete: source.driver_to_complete(driver),
            cachyos,
            has_no_kernel_to_sign: source.has_no_kernel_to_sign(keys.local, cachyos),
            accepts_other_kernels: analysis.accepts_other_kernels,
            default_kernel: source.default_kernel(),
            older_kernel: source.older_kernel(),
            eac_entry: source.eac_entry(),
            menu_follows_default: analysis.detection(Detection::DefaultKernelFollowed),
            awaits_restart: analysis
                .expected_restart
                .as_ref()
                .is_some_and(|expected| expected.is_wanted()),
        }
    }
}

struct Source<'a> {
    entries: &'a Entries<'a>,
    analysis: &'a Analysis,
}

impl Source<'_> {
    fn is(&self, detection: Detection) -> Answer {
        self.analysis.detection(detection)
    }

    fn state(&self, step: Step) -> State {
        self.analysis.state_for_decision(self.entries.get(step)).0
    }

    /// Whether the computer has it, even in an older version or incomplete.
    fn has(&self, step: Step) -> bool {
        self.analysis.state_for_decision(self.entries.get(step)).1
    }

    /// Applied since this start, it waits for the next one.
    fn is_awaited(&self, step: Step) -> bool {
        let expected = self.analysis.expected_restart.as_ref();
        expected.is_some_and(|e| e.modifications.contains(&self.entries.get(step).id))
    }

    fn processor(&self) -> Processor {
        match (self.is(Detection::CpuV3), self.is(Detection::CpuV2)) {
            (Answer::Yes, _) => Processor::V3,
            (Answer::No, Answer::Yes) => Processor::V2,
            (_, Answer::No) => Processor::BelowV2,
            (Answer::Undetermined, Answer::Yes) | (_, Answer::Undetermined) => Processor::Unknown,
        }
    }

    fn card(&self) -> Card {
        let current = self.is(Detection::GpuNvidiaCurrent);
        let legacy = self.is(Detection::GpuNvidia580xx);
        let too_old = self.is(Detection::GpuNvidiaTooOld);
        match (current, legacy) {
            (Answer::Yes, Answer::Yes) => Card::TwoSeries,
            // A second card that no list knows changes nothing: the first one has its driver.
            (Answer::Yes, Answer::No | Answer::Undetermined) => Card::Nvidia(Series::Current),
            (Answer::No | Answer::Undetermined, Answer::Yes) => Card::Nvidia(Series::Legacy580),
            (Answer::No, Answer::No) => match too_old {
                Answer::Yes => Card::TooOld,
                Answer::No => Card::NotNvidia,
                Answer::Undetermined => Card::Unknown,
            },
            (Answer::Undetermined, _) | (_, Answer::Undetermined) => {
                // A device that cannot be read could be a card of any maker. If not, an NVIDIA card
                // is there, in no list.
                match (self.is(Detection::GpuAmd), self.is(Detection::GpuIntel)) {
                    (Answer::Undetermined, _) | (_, Answer::Undetermined) => Card::Unknown,
                    (Answer::Yes | Answer::No, Answer::Yes | Answer::No) => Card::Unlisted,
                }
            }
        }
    }

    fn firmware(&self) -> Firmware {
        let (secure_boot, setup_mode) = (
            self.is(Detection::SecureBoot),
            self.is(Detection::SetupMode),
        );
        match self.is(Detection::SecureBootAvailable) {
            Answer::No => return Firmware::NoSecureBoot,
            Answer::Undetermined => return Firmware::Unknown,
            Answer::Yes => {}
        }
        match (setup_mode, secure_boot) {
            // It is off now, whatever shim does once it is back.
            (Answer::Yes, _) => Firmware::SetupMode {
                // Only asked there, and never on a guess.
                accepts_kernel_in_use: self.analysis.accepts_kernel_in_use.into(),
            },
            (Answer::No, Answer::Yes) => Firmware::On,
            (Answer::No, Answer::No) => Firmware::Off,
            (Answer::Undetermined, _) | (_, Answer::Undetermined) => Firmware::Unknown,
        }
    }

    fn keys(&self) -> Keys {
        let (local, other) = self.local_key();
        let key = Step::EnrolUniversalBlueKey;
        let universal_blue = match self.state(key) {
            State::Done | State::UpdateAvailable | State::PartsMissing { .. } => {
                UniversalBlueKey::Enrolled
            }
            State::ToDo if self.is_awaited(key) => UniversalBlueKey::Requested,
            State::ToDo => UniversalBlueKey::Absent,
            State::Undetermined { .. } => UniversalBlueKey::Unknown,
        };
        Keys {
            local,
            other,
            universal_blue,
            personal: self.is(Detection::PersonalKey),
        }
    }

    /// With whether another unknown key is there.
    fn local_key(&self) -> (LocalKey, Answer) {
        let seen = self.analysis.local_key();
        let other = self.analysis.other_unknown_key();
        let absent = if self.is_awaited(Step::EnrolLocalKey) {
            LocalKey::Requested
        } else {
            LocalKey::Absent
        };
        let state = self.state(Step::EnrolLocalKey);
        // Nobody asked, or only root could have answered.
        let is_only_seen = state
            == State::Undetermined {
                reason: UndeterminedReason::NeedsRoot,
            }
            || state
                == State::Undetermined {
                    reason: UndeterminedReason::NotChecked,
                };
        let local = match (state, seen) {
            (State::Done | State::UpdateAvailable | State::PartsMissing { .. }, _) => {
                LocalKey::Enrolled
            }
            // Its removal is requested, so it already counts for nothing.
            (_, crate::LocalKey::Leaving) => LocalKey::Leaving,
            // Only root knows which one it is, and found the local one before it asked to remove it. As
            // before this request, no other one is known.
            (State::Undetermined { .. }, crate::LocalKey::Unverified)
                if self.is_awaited(Step::RemoveLocalKey) && other == Answer::Undetermined =>
            {
                return (LocalKey::Leaving, Answer::No);
            }
            // Shim has the one of the copy, and root signs with another one.
            (State::ToDo, crate::LocalKey::Enrolled) => LocalKey::Replaced,
            (_, crate::LocalKey::Replaced) => LocalKey::Replaced,
            (_, crate::LocalKey::Absent) => absent,
            // Root compared them: the unknown key is another one.
            (State::ToDo, crate::LocalKey::Unverified) => return (absent, Answer::Yes),
            (State::ToDo, crate::LocalKey::Undetermined) => absent,
            (State::Undetermined { .. }, crate::LocalKey::Enrolled) if is_only_seen => {
                LocalKey::Enrolled
            }
            (State::Undetermined { .. }, crate::LocalKey::Enrolled) => LocalKey::Unknown,
            (State::Undetermined { .. }, crate::LocalKey::Unverified) => LocalKey::Unverified,
            (State::Undetermined { .. }, crate::LocalKey::Undetermined) => LocalKey::Unknown,
        };
        (local, other)
    }

    /// One whose card is gone, or without any NVIDIA card left, does not count. One that is only
    /// perhaps there comes after one that is.
    fn driver(&self) -> InstalledDriver {
        let drivers = [Series::Current, Series::Legacy580]
            // Where both answer, only "Protected Games" has looked for its module too.
            .map(|series| [Driver::Protected(series), Driver::Performance(series)])
            .concat();
        let has_card = |driver: &&Driver| {
            let entry = self.entries.get(Step::InstallDriver(**driver));
            may_have_its_hardware(entry, self.analysis)
        };
        let mut of_this_card = drivers.iter().filter(has_card);
        if let Some(&driver) = of_this_card
            .clone()
            .find(|driver| self.has(Step::InstallDriver(**driver)))
        {
            let module = self.module_of(driver);
            return InstalledDriver::Ours { driver, module };
        }
        let leftover = self.entries.leftover(LeftoverRole::OtherDriver);
        match self.analysis.presence(leftover) {
            Presence::Found => {
                let module = self.module();
                return InstalledDriver::RpmFusion { module };
            }
            Presence::Undetermined(_) => return InstalledDriver::Unknown,
            Presence::Absent => {}
        }
        // Only the module of a driver that is of no use here lacks: the one of a card that is gone, or
        // one that the catalogue does not know. The driver of this card repairs it.
        if of_this_card.any(|driver| self.is_unanswered(Step::InstallDriver(*driver))) {
            InstalledDriver::Unknown
        } else {
            InstalledDriver::None
        }
    }

    /// An unknown key only rules "Protected Games" out while it is there: the decision knows whether it
    /// leaves.
    fn driver_to_complete(&self, driver: InstalledDriver) -> Answer {
        let driver = match driver {
            InstalledDriver::Ours { driver, module } if module != Module::Missing => driver,
            InstalledDriver::None
            | InstalledDriver::Ours { .. }
            | InstalledDriver::RpmFusion { .. }
            | InstalledDriver::Unknown => return Answer::No,
        };
        let step = Step::InstallDriver(driver);
        let reasons = unsuited_reasons(self.entries.get(step), self.analysis);
        let is_ruled_out = |reason: &_| matches!(reason, ExcludedReason::RuledOut { .. });
        if !reasons.iter().all(is_ruled_out) {
            return Answer::No;
        }
        match self.state(step) {
            State::Done => Answer::No,
            State::ToDo | State::UpdateAvailable | State::PartsMissing { .. } => Answer::Yes,
            State::Undetermined { .. } => Answer::Undetermined,
        }
    }

    fn is_unanswered(&self, step: Step) -> bool {
        match self.state(step) {
            State::Undetermined { .. } => !self.has(step),
            State::ToDo | State::Done | State::UpdateAvailable | State::PartsMissing { .. } => {
                false
            }
        }
    }

    fn module_of(&self, driver: Driver) -> Module {
        let entry = self.entries.get(Step::InstallDriver(driver));
        match (self.module(), self.analysis.signer(entry)) {
            // The kernel in use does not answer, but an enrolled key signed it, even if it is no longer
            // the one of this computer: nothing tells of a refusal.
            (Module::Unknown, Some(Signer::Accepted)) => Module::NotYetUsed,
            // The one in use is accepted. Perhaps it was built again since then, for the next start: the
            // factory keys wait until nothing is in doubt.
            (Module::Accepted, Some(Signer::Another | Signer::Undetermined))
                if self.is(Detection::SetupMode) == Answer::Yes =>
            {
                Module::NotYetUsed
            }
            (module, _) => module,
        }
    }

    fn module(&self) -> Module {
        if self.analysis.missing_module.is_some() {
            return Module::Missing;
        }
        match self.analysis.driver_signature {
            DriverSignature::Accepted => Module::Accepted,
            DriverSignature::Refused => Module::Refused,
            DriverSignature::RefusedByThisKernel => Module::RefusedByThisKernel,
            DriverSignature::NotYetUsed => Module::NotYetUsed,
            // Also where Secure Boot is off: nothing refuses it then.
            DriverSignature::Unknown => Module::Unknown,
        }
    }

    fn cachyos(&self, local_key: LocalKey) -> InstalledCachyos {
        let signed = self.signed(local_key);
        let variants = [Variant::Lto, Variant::Gcc, Variant::Lts];
        let is_for_this_computer = |variant: &&Variant| {
            suits(
                self.entries.get(Step::InstallCachyos(**variant)),
                self.analysis,
            )
        };
        let is_there = |variant: &&Variant| self.has(Step::InstallCachyos(**variant));
        let mut installed = variants.iter().filter(is_there);
        // Next to the one for this computer, another one does not matter.
        let best = installed.clone().find(is_for_this_computer);
        if let Some(&variant) = best.or_else(|| installed.next()) {
            return InstalledCachyos::Ours { variant, signed };
        }
        let leftover = self.entries.leftover(LeftoverRole::OtherCachyos);
        match self.analysis.presence(leftover) {
            Presence::Found => return InstalledCachyos::Other { signed },
            Presence::Undetermined(_) => return InstalledCachyos::Unknown,
            Presence::Absent => {}
        }
        if variants
            .map(Step::InstallCachyos)
            .map(|step| self.is_unanswered(step))
            == [false; 3]
        {
            InstalledCachyos::None
        } else {
            InstalledCachyos::Unknown
        }
    }

    fn has_no_kernel_to_sign(&self, local_key: LocalKey, cachyos: InstalledCachyos) -> bool {
        let is_unsigned = match cachyos {
            InstalledCachyos::Ours { signed, .. } | InstalledCachyos::Other { signed } => {
                signed == Signed::No
            }
            InstalledCachyos::None | InstalledCachyos::Unknown => false,
        };
        is_unsigned
            && local_key == LocalKey::Enrolled
            && self.is(Detection::CachyosWithLocalKey) == Answer::No
    }

    fn signed(&self, local_key: LocalKey) -> Signed {
        let by_local_key =
            self.is(Detection::CachyosWithLocalKey) == Answer::Yes && self.has(Step::SignCachyos);
        if by_local_key {
            return Signed::LocalKey;
        }
        let analysis = self.analysis;
        match (
            analysis.mok_keys_sign_kernels,
            analysis.former_key_signs_kernels,
        ) {
            (Answer::Yes, _) => Signed::OtherMokKey,
            (_, Answer::Yes) => Signed::PersonalKey,
            (Answer::Undetermined, _) | (_, Answer::Undetermined) => Signed::Unknown,
            // Nothing looks at what it signed any more: it is refused in both cases, for want of
            // this key.
            (Answer::No, Answer::No) if local_key == LocalKey::Leaving => Signed::LocalKey,
            (Answer::No, Answer::No) => Signed::No,
        }
    }

    fn default_kernel(&self) -> DefaultKernel {
        let is_done = |step| self.state(step) == State::Done;
        // Its rule undoes the other one: it is the last that was chosen.
        if is_done(Step::CachyosByDefault) {
            return DefaultKernel::Cachyos;
        }
        // The driver "Protected Games" also chooses its kernel as it comes.
        let has_new_driver = [Series::Current, Series::Legacy580]
            .map(|series| self.is_awaited(Step::InstallDriver(Driver::Protected(series))))
            .contains(&true);
        if has_new_driver
            || is_done(Step::FedoraByDefault) && self.is_awaited(Step::FedoraByDefault)
        {
            DefaultKernel::FedoraSinceThisStart
        } else if is_done(Step::FedoraByDefault) {
            DefaultKernel::Fedora
        } else {
            DefaultKernel::Unknown
        }
    }

    fn older_kernel(&self) -> OlderKernel {
        // One that could not be built for the kernel in use may need another kernel in the end.
        let is_enough = |u: &UnfinishedDriver| u.is_cut_short || u.starts.is_some();
        if self
            .analysis
            .unfinished_driver
            .as_ref()
            .is_some_and(is_enough)
        {
            OlderKernel::LastUnfinished
        } else if self.analysis.kept_kernel.is_some() {
            OlderKernel::Kept
        } else if self.analysis.accepts_fedora {
            OlderKernel::Possible
        } else {
            OlderKernel::NotPossible
        }
    }

    fn eac_entry(&self) -> EacEntry {
        if self.has(Step::AddEacEntry) {
            return EacEntry::Installed;
        }
        match (self.is(Detection::Tpm2), self.is(Detection::Iommu)) {
            (Answer::Yes, Answer::Yes) => EacEntry::Possible,
            (Answer::No, _) | (_, Answer::No) => EacEntry::NotPossible,
            (Answer::Undetermined, _) | (_, Answer::Undetermined) => EacEntry::Unknown,
        }
    }
}
