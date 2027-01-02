//! Which kernel, which NVIDIA driver and which key: the decision, from what is known of the computer
//! and from what the user asks for. The plan follows [`decide`], in `decided.rs`, and the root helper
//! judges every list with [`check`], in `review.rs`. See docs/adr/0011.
//!
//! Every step comes from [`decide`], also what completes the driver that is there and the key that this
//! takes: the plan adds none. It still works out a few things by itself, which the proof does not see:
//! all the steps in a single pass before Secure Boot is turned on, what each step of later waits for,
//! whether it tells what is left to do later to the driver that is there, or does it in this single pass
//! (`Follower::later`), and why a kernel or a driver is refused or not ready for Secure Boot.
//!
//! Two pure functions, which share only the types of this file:
//!
//! - [`decide`] gives the goal, the steps to take now, those that wait for the next start, and why.
//!   To know what another answer or another firmware would change, call it again with that.
//! - [`check`] is for the root helper, which receives a list of steps and not what was asked: it
//!   judges any list, even a partial one, on the facts that root finds out by itself.
//!
//! Around them, `facts.rs` and `wish.rs` say in these types what the analysis found and what the
//! user chose, `entries.rs` gives the entry of the catalogue for each step, and [`follow`] decides
//! for all that is possible here of a request.
//!
//! What is unknown is a value of its own, never a "no". No `match` has a case for all the rest,
//! so that a new kernel, series or state does not compile until each rule has an answer for it:
//! for the same reason, neither function uses `matches!` on these types. Start with
//! `decision/examples.rs`; `decision/proof.rs` goes through every computer and every request.
#![deny(clippy::wildcard_enum_match_arm)]

#[cfg(test)]
mod acceptance;
mod check;
mod decide;
mod entries;
#[cfg(test)]
mod examples;
mod facts;
#[cfg(test)]
mod proof;
#[cfg(test)]
mod requests;
#[cfg(test)]
mod simulated;
#[cfg(test)]
mod told;
mod wish;

pub(crate) use check::check;
pub(crate) use decide::{KernelVerdict, decide, kernel_once_on};
pub(crate) use entries::Entries;
pub(crate) use wish::{Followed, Part, follow};

use crate::{Answer, Detection};

/// The generation of driver that an NVIDIA card takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Series {
    Current,
    Legacy580,
}

/// A driver of the catalogue for NVIDIA cards.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Driver {
    /// Signed by Universal Blue, for one kernel of Fedora.
    Protected(Series),
    /// Built on this computer, and signed by the local key.
    Performance(Series),
}

/// What is known of the computer, each thing converted once.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Facts {
    pub(crate) processor: Processor,
    pub(crate) card: Card,
    pub(crate) firmware: Firmware,
    pub(crate) keys: Keys,
    pub(crate) driver: InstalledDriver,
    /// Whether something is left to do to the driver of Pixodrome that is there: a part that lacks, or
    /// an update. Without an answer, its commands look for it again. Never one whose entry is no longer
    /// for this computer, and a missing module is another fact. Only [`decide`] counts on it.
    pub(crate) driver_to_complete: Answer,
    pub(crate) cachyos: InstalledCachyos,
    /// The CachyOS kernels that are there have no file in /boot, for certain: nothing can sign them,
    /// and none can start by default. Only looked for once the local key could sign them. [`check`]
    /// does not count on it: the root helper only sees that they are not signed.
    pub(crate) has_no_kernel_to_sign: bool,
    /// Whether Secure Boot would start the kernels that are neither of Fedora nor signed by Pixodrome.
    /// Yes without any, and only asked in Setup Mode.
    pub(crate) accepts_other_kernels: Answer,
    pub(crate) default_kernel: DefaultKernel,
    pub(crate) older_kernel: OlderKernel,
    pub(crate) eac_entry: EacEntry,
    /// Whether the startup menu starts the default kernel.
    pub(crate) menu_follows_default: Answer,
    /// An earlier application waits for the next start.
    pub(crate) awaits_restart: bool,
}

/// By level of x86-64.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Processor {
    /// No CachyOS kernel of the catalogue starts on it.
    BelowV2,
    V2,
    V3,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Card {
    /// AMD or Intel only.
    NotNvidia,
    /// NVIDIA, too old for every driver of the catalogue.
    TooOld,
    Nvidia(Series),
    /// Two NVIDIA cards, one of each series.
    TwoSeries,
    /// NVIDIA, but in no list: probably a recent one.
    Unlisted,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Firmware {
    /// Without UEFI, or with one that does not have Secure Boot: nobody can turn it on.
    NoSecureBoot,
    Off,
    On,
    /// Off, until the user restores the factory keys: they erase what else is in "db".
    SetupMode {
        /// Whether Secure Boot would start the kernel in use.
        accepts_kernel_in_use: Answer,
    },
    Unknown,
}

/// The keys that Secure Boot accepts besides those of the factory and of Fedora.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Keys {
    pub(crate) local: LocalKey,
    /// An unknown MOK key that is not the local one, which Pixodrome never removes.
    pub(crate) other: Answer,
    /// The one of the driver "Protected Games", which Easy Anti-Cheat knows.
    pub(crate) universal_blue: UniversalBlueKey,
    /// The one of an older Pixodrome, in "db". Nothing new is signed with it.
    pub(crate) personal: Answer,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum UniversalBlueKey {
    Absent,
    /// The next start asks for it on the MOK screen.
    Requested,
    Enrolled,
    Unknown,
}

/// The key of `akmods`, which signs what is built on this computer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LocalKey {
    /// Shim does not have it: one that is only in "db" of the firmware does not count, as a CachyOS
    /// kernel refuses the modules that it signed. Also without Secure Boot in the firmware, where nothing has one.
    Absent,
    /// The next start asks for it on the MOK screen.
    Requested,
    Enrolled,
    /// Shim has the one of before, and `akmods` now signs with another one, which is not enrolled.
    Replaced,
    /// Shim has it, but the next start asks to remove it: nothing is to rely on it.
    Leaving,
    /// An unknown MOK key is enrolled, perhaps this one: only root can compare them.
    Unverified,
    /// The list of shim cannot be read.
    Unknown,
}

/// The NVIDIA driver that is there, for a card that is still there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum InstalledDriver {
    /// The free driver of Fedora displays.
    None,
    Ours {
        driver: Driver,
        module: Module,
    },
    /// From RPM Fusion: another program installed it, and `akmods` signs it too.
    RpmFusion {
        module: Module,
    },
    /// There is perhaps one.
    Unknown,
}

/// What becomes of the module of a driver with Secure Boot on: also what would, where it is off.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Module {
    Accepted,
    /// By the kernel in use, but another one accepts it, or perhaps.
    RefusedByThisKernel,
    /// By every installed kernel, for certain.
    Refused,
    /// The next start decides: its key waits for the MOK screen, or this driver has just come. Or
    /// the kernel in use and the key that signed it do not say the same.
    NotYetUsed,
    /// The kernel in use does not have it, whatever Secure Boot says: only what repairs the driver
    /// may be applied.
    Missing,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum InstalledCachyos {
    None,
    Ours {
        variant: Variant,
        signed: Signed,
    },
    /// Another program installed it: it is never given the default place.
    Other {
        signed: Signed,
    },
    /// There is perhaps one.
    Unknown,
}

/// What signed all the CachyOS kernels that are there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Signed {
    /// Nothing that Secure Boot accepts, or not all of them.
    No,
    /// The one with which `akmods` signs today.
    LocalKey,
    /// Another MOK key, or nothing tells that it is the one above: the one that `akmods` had before,
    /// that of another program, or one that only root can compare. Secure Boot accepts it too.
    OtherMokKey,
    /// The one of an older Pixodrome.
    PersonalKey,
    Unknown,
}

/// The variant is never asked for: it follows from the processor and the card.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Variant {
    Lto,
    Gcc,
    Lts,
}

/// Which kernel a rule of Pixodrome keeps by default.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DefaultKernel {
    Fedora,
    /// The same, but only since this start, for something that waits for the next one.
    FedoraSinceThisStart,
    Cachyos,
    /// No rule, or no answer: perhaps the last one that was installed.
    Unknown,
}

/// A kernel of Fedora older than the last one, for a driver that is not built for the last one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum OlderKernel {
    Kept,
    /// One can come with the driver "Performance": only the build tells whether it is needed.
    Possible,
    /// Secure Boot would refuse it, or nothing tells.
    NotPossible,
    /// None is needed: the last kernel only ran out of space for its driver, which is built again.
    LastUnfinished,
}

/// The startup entry of the protected games.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EacEntry {
    Installed,
    /// This computer has what it takes: a TPM 2.0 and an IOMMU.
    Possible,
    NotPossible,
    /// Nothing tells whether it has what it takes.
    Unknown,
}

/// What the user asks for. Nothing: [`Wish::default`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct Wish {
    pub(crate) driver: Option<DriverWish>,
    pub(crate) kernel: Option<KernelWish>,
    pub(crate) protected_games: Option<GamesWish>,
    /// The local key, also for what is already there. [`decide`] brings it by itself for what needs it.
    pub(crate) local_key: bool,
    /// The user names the place by default of the CachyOS kernel, and not only this kernel: it comes
    /// even if the one of Fedora has just taken it and waits for the restart.
    pub(crate) names_cachyos_default: bool,
    pub(crate) refused: Refused,
}

/// What the user keeps out by its name, besides the drivers, the kernels and the entry of the
/// protected games, which have their word above. What is already so stays.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct Refused {
    pub(crate) universal_blue_key: bool,
    pub(crate) local_key: bool,
    pub(crate) local_key_removal: bool,
    /// The signature of the CachyOS kernels that are there.
    pub(crate) signing: bool,
    pub(crate) fedora_by_default: bool,
    pub(crate) cachyos_by_default: bool,
    /// The CachyOS kernel that is there, whatever starts by default.
    pub(crate) cachyos: bool,
    /// The driver that is there: it is neither updated nor repaired.
    pub(crate) installed_driver: bool,
    /// The one that would come if the user had not named another one, which is not for here.
    pub(crate) other_driver: bool,
}

impl Refused {
    /// Whether this step is refused by its name. Not the drivers, nor the entry of the protected
    /// games.
    fn has(&self, step: Step) -> bool {
        match step {
            Step::EnrolUniversalBlueKey => self.universal_blue_key,
            Step::EnrolLocalKey => self.local_key,
            Step::RemoveLocalKey => self.local_key_removal,
            Step::FedoraByDefault => self.fedora_by_default,
            Step::SignCachyos => self.signing,
            Step::CachyosByDefault => self.cachyos_by_default,
            Step::InstallCachyos(_) => self.cachyos,
            Step::InstallDriver(_) | Step::AddEacEntry => false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DriverWish {
    Install(Driver),
    /// None comes, and one that is there stays.
    Unchanged,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum GamesWish {
    /// All that it takes: their driver in place of another one, and the local key goes.
    Play,
    /// Only their startup entry. It comes by itself where it can: to ask for it only changes which
    /// driver comes to a card without any.
    Entry,
    /// Never their entry.
    NoEntry,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum KernelWish {
    /// The one for this computer, by default.
    Cachyos,
    /// The same, in the startup menu: the one of Fedora starts by default.
    CachyosNextToFedora,
    /// By default, whatever is installed.
    Fedora,
    /// None comes nor takes the default place, and one that is there stays.
    NoCachyos,
}

#[cfg(test)]
impl Refused {
    const NOTHING: Self = Self {
        universal_blue_key: false,
        local_key: false,
        local_key_removal: false,
        signing: false,
        fedora_by_default: false,
        cachyos_by_default: false,
        cachyos: false,
        installed_driver: false,
        other_driver: false,
    };
}

impl Driver {
    pub(crate) fn series(self) -> Series {
        match self {
            Self::Protected(series) | Self::Performance(series) => series,
        }
    }

    pub(crate) fn is_built_here(self) -> bool {
        match self {
            Self::Protected(_) => false,
            Self::Performance(_) => true,
        }
    }
}

impl Startup {
    pub(crate) fn driver(self) -> Option<Driver> {
        match self {
            Self::Fedora { driver } => driver,
            Self::Cachyos { performance } => performance.map(Driver::Performance),
        }
    }
}

/// What [`decide`] and the plan ask of a step. [`check`] shares none of it.
impl Step {
    pub(crate) fn driver(self) -> Option<Driver> {
        match self {
            Self::InstallDriver(driver) => Some(driver),
            Self::EnrolUniversalBlueKey
            | Self::EnrolLocalKey
            | Self::FedoraByDefault
            | Self::SignCachyos
            | Self::InstallCachyos(_)
            | Self::CachyosByDefault
            | Self::RemoveLocalKey
            | Self::AddEacEntry => None,
        }
    }

    pub(crate) fn installs_cachyos(self) -> bool {
        match self {
            Self::InstallCachyos(_) => true,
            Self::EnrolUniversalBlueKey
            | Self::EnrolLocalKey
            | Self::InstallDriver(_)
            | Self::FedoraByDefault
            | Self::SignCachyos
            | Self::CachyosByDefault
            | Self::RemoveLocalKey
            | Self::AddEacEntry => false,
        }
    }
}

/// What this computer is to start by default. Without a driver: the free one, or one that
/// Pixodrome did not install and leaves there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Startup {
    Fedora {
        driver: Option<Driver>,
    },
    /// No place for "Protected Games", which is only for a kernel of Fedora: the pair cannot be
    /// written.
    Cachyos {
        performance: Option<Series>,
    },
}

/// Each one is an entry of the catalogue, which has its commands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Step {
    /// Where Secure Boot is off, the driver "Protected Games" asks for it by itself.
    EnrolUniversalBlueKey,
    /// On the MOK screen of the next start. Asks for nothing if root finds that it is enrolled.
    EnrolLocalKey,
    InstallDriver(Driver),
    FedoraByDefault,
    /// Signs those that are there with the local key.
    SignCachyos,
    /// It arrives signed if the local key is enrolled.
    InstallCachyos(Variant),
    CachyosByDefault,
    /// Also on the MOK screen of the next start.
    RemoveLocalKey,
    AddEacEntry,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Decision {
    pub(crate) goal: Startup,
    /// In the order of application. Empty: nothing is left to do now.
    pub(crate) now: Vec<Step>,
    /// All that the same request still does after, in order, if the MOK screen is confirmed.
    pub(crate) later: Vec<Step>,
    /// What is already there and that this goal is made of. The entry of a kernel may still have an
    /// update: only its state tells. What is left to do to a driver is a step, now or later.
    pub(crate) kept: Vec<Step>,
    /// The driver that is there, but whose key is perhaps not enrolled: it stays as it is, and nothing
    /// is left to do to it. One that is surely refused, or to complete without any key to come, is in
    /// neither list.
    pub(crate) stays_as_is: Option<Driver>,
    /// One cause, one note.
    pub(crate) notes: Vec<Note>,
}

/// What the user has to know, besides the steps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Note {
    /// The startup menu ignores the default kernel, or perhaps, and this decision relies on it.
    DefaultKernelIgnored {
        is_known: bool,
    },
    /// Only what repairs the driver comes now.
    DriverModuleMissing,
    /// What is in [`Decision::later`] waits for the MOK screen: what works stays until then.
    KeyFirst,
    /// The local key keeps the protected games out, and nothing else does. The user can ask for them.
    ProtectedGamesOnRequest,
    /// Another unknown key keeps them out, whatever becomes of the local one.
    OtherUnknownKey,
    CardTooOld,
    CardUnlisted,
    CardUnknown,
    TwoSeries,
    FirmwareUnknown,
    /// The card has the free driver of Fedora, and nothing comes by itself: the user chooses.
    ChooseDriver,
    /// One that Pixodrome did not install, or perhaps, stays.
    DriverKept,
    /// Secure Boot refuses the driver that is there.
    DriverRefused,
    KernelRefused(KernelRefusal),
    /// A CachyOS kernel is there, and nothing tells whether Secure Boot accepts it.
    KernelUnknown,
    /// It stays next to the driver "Protected Games", which does not work with it.
    KernelWithoutDriver,
    /// Secure Boot is off, and would refuse it: Pixodrome has to come first to turn it on.
    KernelNotSigned,
    OlderKernelPossible,
    OlderKernelKept,
    /// The last kernel waits for its driver, that ran out of space.
    LastKernelUnfinished,
    /// The personal key of an older Pixodrome is there: what it signed goes on working.
    FormerPersonalKey,
    /// In Setup Mode, all that is there is ready: the factory keys can come back, once nothing that the
    /// start needs is left to run.
    RestoreFactoryKeys,
    /// In Setup Mode, they must not yet.
    NotReadyForFactoryKeys,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum KernelRefusal {
    NotSigned,
    /// The only key that Pixodrome could sign it with leaves.
    LosesKey,
    /// It starts, but refuses the driver of the NVIDIA card: only the personal key signed it.
    RefusesDriver,
    /// One of these: next to an NVIDIA card, a doubt is enough.
    Unknown,
}

impl Facts {
    pub(crate) fn in_setup_mode(&self) -> bool {
        match self.firmware {
            Firmware::SetupMode { .. } => true,
            Firmware::NoSecureBoot | Firmware::Off | Firmware::On | Firmware::Unknown => false,
        }
    }

    /// Or with the factory keys.
    pub(crate) fn has_secure_boot_on(&self) -> bool {
        self.firmware == Firmware::On || self.in_setup_mode()
    }
}

impl From<KernelRefusal> for crate::KernelRefusal {
    fn from(refusal: KernelRefusal) -> Self {
        match refusal {
            KernelRefusal::NotSigned => Self::NotSigned,
            KernelRefusal::LosesKey => Self::LosesKey,
            KernelRefusal::RefusesDriver => Self::RefusesDriver,
            KernelRefusal::Unknown => Self::Undetermined,
        }
    }
}

/// Why what is asked for has no decision.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Contradiction {
    CachyosWithProtectedDriver,
    /// "Protected Games" is there, and is not replaced unless both are asked for.
    CachyosNeedsPerformance,
    LocalKeyWithProtectedGames,
    PerformanceWithProtectedGames,
    TwoDrivers,
    TwoDefaultKernels,
    /// They need a driver that this request keeps out.
    ProtectedGamesNeedTheirDriver,
    /// What is asked for does not come without this step, which the user refuses.
    NeedsRefused(Step),
    NotPossibleHere(Obstacle),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Obstacle {
    /// No card takes this driver.
    NoSuchCard,
    CardUnknown,
    NoSecureBoot,
    FirmwareUnknown,
    ProcessorTooOld,
    ProcessorUnknown,
    /// Secure Boot is off, or nothing of this computer is ever built here.
    NothingToSign,
    KeysUnknown,
    OtherUnknownKey,
    /// The local key keeps the entry of the protected games out. It leaves if the user asks to play
    /// them.
    LocalKey,
    /// This entry does not start the driver that is there, or perhaps, which this computer built.
    DriverBuiltHere,
    /// It needs a TPM 2.0 and an IOMMU.
    NoTpmOrIommu,
    TpmOrIommuUnknown,
}

/// Why a list of steps cannot be applied.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Refusal {
    Twice(Step),
    /// The list has both.
    Incompatible(Step, Step),
    /// With what is on the computer.
    IncompatibleWith(Step, Found),
    NotForThisComputer(Step, Unfit),
    /// One of these has to be there, or to come before it.
    TooEarly(Step, &'static [Step]),
    /// The key is only asked for: what works, or perhaps, would be lost if it is not confirmed.
    AwaitingKey(Step),
    /// The driver lacks its module, and this does not repair it.
    RepairFirst(Step),
}

/// What is on the computer, and that a step cannot go with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Found {
    Driver(Driver),
    /// The one of RPM Fusion.
    OtherDriver,
    /// Nothing tells whether there is one.
    PerhapsDriver,
    /// The next start asks for it on the MOK screen.
    LocalKeyRequest,
}

/// What makes a step unfit for this computer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Unfit {
    Without(Detection),
    With(Detection),
    Unknown(Detection),
}
