//! The NVIDIA driver is installed, but the kernel in use does not have its module: the card
//! displays nothing with it. Only what repairs the driver may then be applied, as anything
//! else could make it worse. `system/pixodrome-driver-module` alone knows which kernel has it.

use std::collections::BTreeSet;

use crate::resolution::{NVIDIA_DRIVERS, alternatives};
use crate::states::{LIMIT, RunCheck, State, interpret};
use crate::suitability::lift_of;
use crate::{Analysis, Answer, Catalogue, Detection, Modification};

/// Whether the kernel in use has the module of the installed driver, without root.
pub const DRIVER_MODULE_CHECK: &str = "/usr/libexec/pixodrome/pixodrome-driver-module check";
/// The installed kernels that have it, the newest first.
pub const DRIVER_MODULE_KERNELS: &str = "/usr/libexec/pixodrome/pixodrome-driver-module kernels";

/// Whether Secure Boot accepts this module in the kernel in use, without root. The script also
/// answers 10 for a key that only waits for the MOK screen: this is no refusal.
pub const DRIVER_SIGNATURE_CHECK: &str = "/usr/libexec/pixodrome/pixodrome-signatures module";
/// Whether it accepts the module of at least one of the installed kernels, that it starts too.
pub const DRIVER_ELSEWHERE_CHECK: &str = "/usr/libexec/pixodrome/pixodrome-signatures driver";
/// Builds and signs again what the key of another day signed.
pub const REBUILD_DRIVER: &str = "sudo /usr/libexec/pixodrome/pixodrome-driver-key rebuild";

/// What Secure Boot, which is on, does with the driver in use.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DriverSignature {
    Accepted,
    /// By every installed kernel.
    Refused,
    /// By the kernel in use, but another one accepts it, or perhaps: a CachyOS kernel does not take
    /// the keys of the firmware, and the kernel of Fedora does. The driver works once it starts.
    RefusedByThisKernel,
    /// The next start decides: its key waits for the MOK screen, or this driver was applied
    /// since this start. Or the kernel in use does not have its module, and this is told.
    NotYetUsed,
    /// Also without an NVIDIA card, or without Secure Boot.
    Unknown,
}

impl DriverSignature {
    pub(crate) fn find(catalogue: &Catalogue, analysis: &Analysis, run: &RunCheck) -> Self {
        if analysis.detection(Detection::SecureBoot) != Answer::Yes || !may_have_card(analysis) {
            return Self::Unknown;
        }
        if awaits_restart(catalogue, analysis) {
            return Self::NotYetUsed;
        }
        match interpret(run(DRIVER_MODULE_CHECK, LIMIT), false) {
            State::Done => {}
            State::ToDo => return Self::NotYetUsed,
            _ => return Self::Unknown,
        }
        match run(DRIVER_SIGNATURE_CHECK, LIMIT).map(|output| output.code) {
            Ok(Some(0)) => Self::Accepted,
            Ok(Some(1)) => match run(DRIVER_ELSEWHERE_CHECK, LIMIT).map(|output| output.code) {
                Ok(Some(1)) => Self::Refused,
                _ => Self::RefusedByThisKernel,
            },
            Ok(Some(10)) => Self::NotYetUsed,
            _ => Self::Unknown,
        }
    }
}

pub(crate) fn may_have_card(analysis: &Analysis) -> bool {
    let cards = [
        Detection::GpuNvidiaCurrent,
        Detection::GpuNvidia580xx,
        Detection::GpuNvidiaTooOld,
    ];
    cards.map(|card| analysis.detection(card)) != [Answer::No; 3]
}

/// Whether a driver was applied since this start.
fn awaits_restart(catalogue: &Catalogue, analysis: &Analysis) -> bool {
    let expected = analysis.expected_restart.as_ref();
    let mut modifications = catalogue.modifications.iter();
    modifications.any(|m| is_driver(m) && expected.is_some_and(|e| e.modifications.contains(&m.id)))
}

/// The kernel in use does not have the module of the installed driver.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct MissingModule {
    /// Those that have it, the newest first. `None` without an answer.
    pub(crate) kernels: Option<Vec<String>>,
}

impl MissingModule {
    /// Never on a guess. A driver applied since this start is not missing: it only waits for
    /// the restart, perhaps on another kernel.
    pub(crate) fn find(catalogue: &Catalogue, analysis: &Analysis, run: &RunCheck) -> Option<Self> {
        if !may_have_card(analysis)
            || awaits_restart(catalogue, analysis)
            || interpret(run(DRIVER_MODULE_CHECK, LIMIT), false) != State::ToDo
        {
            return None;
        }
        let kernels = run(DRIVER_MODULE_KERNELS, LIMIT).ok();
        let kernels = kernels.filter(|output| output.code == Some(0));
        Some(Self {
            kernels: kernels.map(|output| output.stdout.lines().map(str::to_owned).collect()),
        })
    }
}

pub(crate) fn is_driver(modification: &Modification) -> bool {
    modification.choice.as_deref() == Some(NVIDIA_DRIVERS)
}

/// Among these modifications, the drivers for an NVIDIA card and all that they need: the
/// only ones that repair the display.
pub(crate) fn repair<'a>(
    catalogue: &'a Catalogue,
    analysis: &Analysis,
    is_listed: impl Fn(&Modification) -> bool,
) -> BTreeSet<&'a str> {
    let listed = || catalogue.modifications.iter().filter(|m| is_listed(m));
    let mut repair = BTreeSet::new();
    let mut next: Vec<_> = listed().filter(|m| is_driver(m)).collect();
    while let Some(modification) = next.pop() {
        if !repair.insert(modification.id.as_str()) {
            continue;
        }
        let lift = lift_of(modification, catalogue, analysis).map(|lift| &lift.id);
        let groups = alternatives(modification, analysis).flatten();
        let needed: Vec<_> = modification
            .requires
            .iter()
            .chain(groups)
            .chain(lift)
            .collect();
        next.extend(listed().filter(|m| needed.contains(&&m.id)));
    }
    repair
}
