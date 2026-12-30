//! After a release upgrade, the driver "Protected Games" still has the kernel of the former version
//! of Fedora: it is locked with it, and DNF says nothing of it. Never deduced from the state of the
//! driver, which only compares it with the latest image of Universal Blue: this image may be missing,
//! out of reach, or have an older kernel. See documentations/nvidia.md.

use crate::driver_module::{is_driver, may_have_card};
use crate::resolution::Selection;
use crate::states::{LIMIT, RunCheck};
use crate::{Analysis, Catalogue, State, Warning};

/// The kernel that this driver is locked with, without root nor the network. Nothing without it.
pub const SIGNED_DRIVER_KERNEL: &str = "/usr/libexec/pixodrome/pixodrome-nvidia-signed kernel";
/// Whether Universal Blue has something newer. The state of the driver does not tell: it also has an
/// update when only what an older version of Pixodrome installed with it is late.
pub const SIGNED_DRIVER_IMAGE_CHECK: &str =
    "/usr/libexec/pixodrome/pixodrome-nvidia-signed check-image";
const NEWER_IMAGE: i32 = 10;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FormerFedoraKernel {
    pub kernel: String,
    /// The version of Fedora that it was made for.
    pub kernel_fedora: u32,
    /// That of this computer.
    pub fedora: u32,
    /// Whether a newer kernel, of this version of Fedora, is known to be ready with the driver.
    pub is_available: bool,
}

impl FormerFedoraKernel {
    /// After the states: only a driver with an update has something newer.
    pub(crate) fn find(catalogue: &Catalogue, analysis: &Analysis, run: &RunCheck) -> Option<Self> {
        if !may_have_card(analysis) {
            return None;
        }
        let output = run(SIGNED_DRIVER_KERNEL, LIMIT).ok()?;
        let kernel = output.stdout.trim();
        let kernel_fedora = fedora_of(kernel).filter(|_| output.code == Some(0))?;
        if kernel_fedora >= analysis.fedora {
            return None;
        }
        let mut modifications = catalogue.modifications.iter();
        let has_update = modifications
            .any(|m| m.is_driver_for_secure_boot() && analysis.state(m) == State::UpdateAvailable);
        Some(Self {
            kernel: kernel.into(),
            kernel_fedora,
            fedora: analysis.fedora,
            is_available: has_update
                && run(SIGNED_DRIVER_IMAGE_CHECK, LIMIT)
                    .is_ok_and(|output| output.code == Some(NEWER_IMAGE)),
        })
    }

    /// Nothing if the plan puts another driver in its place: this kernel is no longer locked then.
    pub(crate) fn warning(&self, analysis: &Analysis, selection: &Selection) -> Option<Warning> {
        let mut drivers = selection.modifications().filter(|m| is_driver(m));
        let to_run = drivers.find(|m| analysis.state(m).to_run());
        if to_run.is_some_and(|driver| !driver.is_driver_for_secure_boot()) {
            return None;
        }
        Some(Warning::KernelOfFormerFedora {
            left: self.clone(),
            is_replaced: self.is_available && to_run.is_some(),
        })
    }
}

/// `7.3.9-300.fc44.x86_64` is of Fedora 44.
fn fedora_of(kernel: &str) -> Option<u32> {
    let mut parts = kernel.split('.');
    parts.find_map(|part| part.strip_prefix("fc")?.parse().ok())
}
