//! What the machine is made of. Each family of detections is one function that
//! records its answers; a detection without a recorded answer is undetermined.

mod brand;
mod firmware;
mod gpu;
mod gpu_ids;
mod local_key;
mod mok;
mod processor;
mod repository;
mod security;
mod startup_menu;
mod storage;

use std::collections::BTreeMap;
use std::io::ErrorKind;

use serde::{Deserialize, Serialize};

use crate::Machine;

pub use brand::Brand;
pub(crate) use brand::detect as detect_brand;
pub(crate) use firmware::checks_what_starts;
pub use local_key::{FORMER_LOCAL_KEY, LOCAL_KEY, LocalKey, NO_LOCAL_KEY, known_local_key};
pub(crate) use local_key::{detect as detect_local_key, detect_other as detect_other_unknown_key};
pub(crate) use security::active_iommu;
pub use startup_menu::default_kernel_followed;

/// A finding about the machine that makes a modification relevant.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize, Serialize)]
pub enum Detection {
    #[serde(rename = "gpu-amd")]
    GpuAmd,
    /// ROCm can compute on it: this version of ROCm accepts its chip.
    #[serde(rename = "gpu-amd-rocm")]
    GpuAmdRocm,
    /// Any Intel card, whatever its age.
    #[serde(rename = "gpu-intel")]
    GpuIntel,
    /// Supported by the video driver.
    #[serde(rename = "gpu-intel-recent")]
    GpuIntelRecent,
    /// Supported by the OpenCL runtime, which starts later than the video driver.
    #[serde(rename = "gpu-intel-opencl")]
    GpuIntelOpencl,
    #[serde(rename = "gpu-nvidia-current")]
    GpuNvidiaCurrent,
    #[serde(rename = "gpu-nvidia-580xx")]
    GpuNvidia580xx,
    /// Too old for every driver of the catalogue.
    #[serde(rename = "gpu-nvidia-too-old")]
    GpuNvidiaTooOld,
    #[serde(rename = "cpu-x86-64-v3")]
    CpuV3,
    /// Level v2 of x86-64, with or without v3.
    #[serde(rename = "cpu-x86-64-v2")]
    CpuV2,
    /// Level v2 of x86-64 without v3.
    #[serde(rename = "cpu-x86-64-v2-only")]
    CpuV2Only,
    #[serde(rename = "uefi")]
    Uefi,
    /// Secure Boot is on, or could be: never without UEFI, nor with a firmware that does not know it.
    #[serde(rename = "secure-boot-available")]
    SecureBootAvailable,
    /// Secure Boot is on, or the firmware is in Setup Mode: it is then off, but comes back on with
    /// the factory keys, and the computer has to be ready before. [`crate::SecureBootState`] tells
    /// one from the other.
    #[serde(rename = "secure-boot")]
    SecureBoot,
    /// The firmware has no key that protects the others, so Secure Boot is off, until the user
    /// restores the factory keys.
    #[serde(rename = "setup-mode")]
    SetupMode,
    /// The firmware has the personal key of an older Pixodrome, and keeps it: never in Setup Mode,
    /// as the factory keys erase it. What it signed is accepted, and nothing new is signed with it.
    #[serde(rename = "personal-key")]
    PersonalKey,
    #[serde(rename = "tpm2")]
    Tpm2,
    #[serde(rename = "iommu")]
    Iommu,
    #[serde(rename = "btrfs")]
    Btrfs,
    /// At least one enrolled MOK is not a recognised key.
    #[serde(rename = "unknown-mok")]
    UnknownMok,
    /// The startup menu starts the default kernel. If not, choosing one has no effect.
    #[serde(rename = "default-kernel-followed")]
    DefaultKernelFollowed,
    /// The local key is enrolled, and a CachyOS kernel is there for it to sign.
    #[serde(rename = "cachyos-with-local-key")]
    CachyosWithLocalKey,
    /// The local key, the one of today or the former one, is enrolled, or an unknown key that
    /// nothing tells apart from it: root then tells, before anything is removed.
    #[serde(rename = "removable-mok")]
    RemovableMok,
    /// DNF uses a repository of Pixodrome: the packages that only this one has can come.
    #[serde(rename = "pixodrome-repository")]
    PixodromeRepository,
}

impl Detection {
    /// Every detection, in the order of display. The size refers to the last
    /// variant, so that a forgotten one does not compile.
    pub const ALL: [Self; Self::PixodromeRepository as usize + 1] = [
        Self::GpuAmd,
        Self::GpuAmdRocm,
        Self::GpuIntel,
        Self::GpuIntelRecent,
        Self::GpuIntelOpencl,
        Self::GpuNvidiaCurrent,
        Self::GpuNvidia580xx,
        Self::GpuNvidiaTooOld,
        Self::CpuV3,
        Self::CpuV2,
        Self::CpuV2Only,
        Self::Uefi,
        Self::SecureBootAvailable,
        Self::SecureBoot,
        Self::SetupMode,
        Self::PersonalKey,
        Self::Tpm2,
        Self::Iommu,
        Self::Btrfs,
        Self::UnknownMok,
        Self::DefaultKernelFollowed,
        Self::CachyosWithLocalKey,
        Self::RemovableMok,
        Self::PixodromeRepository,
    ];
}

/// The result of a detection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    Yes,
    No,
    /// The information cannot be read: this is never a no.
    Undetermined,
}

impl From<bool> for Answer {
    fn from(yes: bool) -> Self {
        if yes { Self::Yes } else { Self::No }
    }
}

/// The answers recorded for a machine.
#[derive(Debug, Clone, Default)]
pub(crate) struct Detections(BTreeMap<Detection, Answer>);

impl Detections {
    pub(crate) fn get(&self, detection: Detection) -> Answer {
        *self.0.get(&detection).unwrap_or(&Answer::Undetermined)
    }

    pub(crate) fn record(&mut self, detection: Detection, answer: Answer) {
        self.0.insert(detection, answer);
    }
}

pub(crate) fn detect(machine: &dyn Machine) -> Detections {
    let mut detections = Detections::default();
    firmware::detect(machine, &mut detections);
    processor::detect(machine, &mut detections);
    repository::detect(machine, &mut detections);
    security::detect(machine, &mut detections);
    startup_menu::detect(machine, &mut detections);
    storage::detect(machine, &mut detections);
    gpu::detect(machine, &mut detections);
    local_key::detect_uses(machine, &mut detections);
    // Last: it needs the answers of the others.
    detections
}

/// The names in a directory, none if it does not exist, or `None` if it cannot
/// be read.
pub(crate) fn names_in(machine: &dyn Machine, path: &str) -> Option<Vec<String>> {
    match machine.list_dir(path) {
        Ok(names) => Some(names),
        Err(error) if error.kind() == ErrorKind::NotFound => Some(Vec::new()),
        Err(_) => None,
    }
}
