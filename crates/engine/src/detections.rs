//! What the machine is made of. Each family of detections is one function that
//! records its answers; a detection without a recorded answer is undetermined.

use std::collections::BTreeMap;
use std::io::ErrorKind;

use serde::Deserialize;

use crate::Machine;
use crate::gpu::{deduce_nvidia_with_secure_boot, detect_graphics_cards};

/// Exists only when the firmware started the system in UEFI mode.
const EFI: &str = "/sys/firmware/efi";

/// A finding about the machine that makes a modification relevant.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
pub enum Detection {
    #[serde(rename = "gpu-amd")]
    GpuAmd,
    #[serde(rename = "gpu-intel-recent")]
    GpuIntelRecent,
    #[serde(rename = "gpu-nvidia-current")]
    GpuNvidiaCurrent,
    #[serde(rename = "gpu-nvidia-580xx")]
    GpuNvidia580xx,
    /// Too old for every driver of the catalogue.
    #[serde(rename = "gpu-nvidia-too-old")]
    GpuNvidiaTooOld,
    #[serde(rename = "cpu-x86-64-v3")]
    CpuV3,
    /// Level v2 of x86-64 without v3.
    #[serde(rename = "cpu-x86-64-v2-only")]
    CpuV2Only,
    #[serde(rename = "uefi")]
    Uefi,
    #[serde(rename = "secure-boot")]
    SecureBoot,
    #[serde(rename = "tpm2")]
    Tpm2,
    #[serde(rename = "iommu")]
    Iommu,
    #[serde(rename = "btrfs")]
    Btrfs,
    /// At least one enrolled MOK is not a recognised key.
    #[serde(rename = "unknown-mok")]
    UnknownMok,
    #[serde(rename = "nvidia-with-secure-boot")]
    NvidiaWithSecureBoot,
}

/// The result of a detection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    Yes,
    No,
    /// The information cannot be read: this is never a no.
    Undetermined,
}

/// The answers recorded for a machine.
#[derive(Debug, Default)]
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
    detect_firmware(machine, &mut detections);
    detect_graphics_cards(machine, &mut detections);
    // Last: it needs the answers of the others.
    deduce_nvidia_with_secure_boot(&mut detections);
    detections
}

fn detect_firmware(machine: &dyn Machine, detections: &mut Detections) {
    let uefi = match machine.list_dir(EFI) {
        Ok(_) => Answer::Yes,
        Err(error) if error.kind() == ErrorKind::NotFound => Answer::No,
        Err(_) => Answer::Undetermined,
    };
    detections.record(Detection::Uefi, uefi);
}
