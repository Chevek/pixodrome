//! An older kernel of Fedora, for the NVIDIA driver "Performance" when it cannot be built for
//! the newest one. Only the build tells whether it is needed: the plan first says that it may
//! come, then a later analysis says that it is kept. `system/pixodrome-kept-kernel` alone knows
//! which one it is, and why. See "noyau gardé" in documentations/nvidia.md.

use serde::{Deserialize, Serialize};

use crate::driver_module::is_driver;
use crate::resolution::{Resolution, Selection};
use crate::states::{LIMIT, RunCheck};
use crate::{Analysis, Answer, Detection, Machine, Modification, Warning, WayOut};

/// The kernel that is kept, the newest one and the version of the driver, without root.
/// Nothing if no kernel is kept, or if a newer one only waits for its module.
pub const KEPT_KERNEL_CHECK: &str = "/usr/libexec/pixodrome/pixodrome-kept-kernel";

/// Whether Secure Boot, if it is on, accepts the kernels of Fedora, even one that is not there.
/// `pixodrome-driver-kernel` asks the same before it downloads one.
pub const FEDORA_SIGNATURE_CHECK: &str = "/usr/libexec/pixodrome/pixodrome-signatures fedora";

/// The most that an older kernel takes, in bytes, with what is tried before it. Measured, with
/// some margin: documentations/nvidia.md.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OlderKernelRoom {
    pub download: u64,
    /// Free in `/` during the installation. About a third of it stays used.
    pub root: u64,
    /// Free in `/boot`, for an image that holds every driver.
    pub boot: u64,
}

const MIB: u64 = 1024 * 1024;

pub const OLDER_KERNEL_ROOM: OlderKernelRoom = OlderKernelRoom {
    download: 500 * MIB,
    root: 2048 * MIB,
    boot: 400 * MIB,
};

/// An older kernel of Fedora stays the default one, as the NVIDIA driver could not be built
/// for the newest one.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct KeptKernel {
    pub kernel: String,
    /// The newest one of Fedora that this computer has tried, installed or not.
    pub newest: String,
    pub driver_version: String,
}

/// Never on a guess: anything else than the three expected words is no answer.
pub fn kept_kernel(machine: &dyn Machine) -> Option<KeptKernel> {
    let output = machine.run(KEPT_KERNEL_CHECK, LIMIT).ok()?;
    let words: Vec<_> = output.stdout.split_whitespace().collect();
    let [kernel, newest, driver_version] = words[..] else {
        return None;
    };
    (output.code == Some(0)).then(|| KeptKernel {
        kernel: kernel.into(),
        newest: newest.into(),
        driver_version: driver_version.into(),
    })
}

/// Whether an older kernel can come: without an answer, none does.
pub(crate) fn accepts_fedora(analysis: &Analysis, run: &RunCheck) -> bool {
    analysis.detection(Detection::SecureBoot) == Answer::No
        || run(FEDORA_SIGNATURE_CHECK, LIMIT).is_ok_and(|output| output.code == Some(0))
}

impl Modification {
    /// Whether it is a driver for an NVIDIA card that is built on this computer. The other
    /// one, for Secure Boot, brings the kernel that it was made for.
    pub fn may_bring_older_kernel(&self) -> bool {
        is_driver(self) && !self.is_driver_for_secure_boot()
    }
}

impl<'a> Resolution<'a, '_> {
    /// At most one of the two: what is known comes before what is only possible.
    pub(crate) fn older_kernel_warning(&self, selection: &Selection<'a>) -> Option<Warning> {
        // It replaces the driver, with its kernel.
        let mut selected = selection.modifications();
        if selected.any(|m| is_driver(m) && m.is_driver_for_secure_boot()) {
            return None;
        }
        let mut selected = selection.modifications();
        let to_run = selected
            .find(|m| m.may_bring_older_kernel() && self.analysis.state(m).to_run())
            .map(|driver| driver.id.clone());
        let mut modifications = self.catalogue.modifications.iter();
        let applied = modifications.find(|m| is_driver(m) && self.is_in_place(m));
        // In place of the driver that the user added, if so, and of its key.
        let is_driver_or_key = |id: &String| {
            let modifications = self.catalogue.modifications.iter();
            let mut drivers = modifications.filter(|m| is_driver(m));
            drivers.any(|m| m.id == *id || m.requires_if_secure_boot.contains(id))
        };
        let mut choices = self.choices.clone();
        choices.added.retain(|id| !is_driver_or_key(id));
        let without_it = Resolution::new(self.catalogue, self.analysis, &choices);
        let protected_games = || match without_it.protected_games_way(applied) {
            Some(WayOut::ProtectedGames { add }) => add,
            _ => Vec::new(),
        };
        if let Some(kept) = self.analysis.kept_kernel.clone() {
            return Some(Warning::KernelKept {
                kept,
                protected_games: protected_games(),
            });
        }
        if !self.analysis.accepts_fedora {
            return None;
        }
        Some(Warning::OlderKernelPossible {
            driver: to_run?,
            protected_games: protected_games(),
        })
    }
}
