//! The graphics cards, by the PCI identifiers that the kernel exposes.

use super::Detections;
use super::gpu_ids::{
    INTEL_MEDIA_DRIVER, INTEL_OPENCL, NVIDIA_580XX, NVIDIA_CURRENT, NVIDIA_OLDER,
};
use crate::{Answer, Detection, Machine};

const PCI_DEVICES: &str = "/sys/bus/pci/devices";
/// The first byte of the PCI class of the display controllers. The sound
/// output of a graphics card is another device, of another class.
const DISPLAY_CONTROLLER: u32 = 0x03;

const AMD: u32 = 0x1002;
const INTEL: u32 = 0x8086;
const NVIDIA: u32 = 0x10DE;

/// Every detection about graphics cards.
const DETECTIONS: [Detection; 7] = [
    Detection::GpuAmd,
    Detection::GpuIntel,
    Detection::GpuIntelRecent,
    Detection::GpuIntelOpencl,
    Detection::GpuNvidiaCurrent,
    Detection::GpuNvidia580xx,
    Detection::GpuNvidiaTooOld,
];

/// All the cards count: a laptop often has two.
pub(crate) fn detect(machine: &dyn Machine, detections: &mut Detections) {
    let Ok(devices) = machine.list_dir(PCI_DEVICES) else {
        return;
    };
    let findings: Vec<_> = devices
        .iter()
        .flat_map(|device| findings(machine, &format!("{PCI_DEVICES}/{device}")))
        .collect();
    for detection in DETECTIONS {
        let found = |answer| findings.contains(&(detection, answer));
        let answer = if found(Answer::Yes) {
            Answer::Yes
        } else if found(Answer::Undetermined) {
            Answer::Undetermined
        } else {
            Answer::No
        };
        detections.record(detection, answer);
    }
}

/// Undetermined as soon as one of the answers it depends on is. A card without
/// a driver in the catalogue does not count. The Setup Mode counts as Secure
/// Boot, which is to be turned back on.
pub(crate) fn deduce_nvidia_with_secure_boot(detections: &mut Detections) {
    let current = detections.get(Detection::GpuNvidiaCurrent);
    let series_580 = detections.get(Detection::GpuNvidia580xx);
    let secure_boot = [Detection::SecureBoot, Detection::SetupMode].map(|d| detections.get(d));
    let undetermined = secure_boot.contains(&Answer::Undetermined);
    let answer = if undetermined || [current, series_580].contains(&Answer::Undetermined) {
        Answer::Undetermined
    } else if [current, series_580].contains(&Answer::Yes) && secure_boot.contains(&Answer::Yes) {
        Answer::Yes
    } else {
        Answer::No
    };
    detections.record(Detection::NvidiaWithSecureBoot, answer);
}

/// What this PCI device proves or leaves open; nothing if it is not a card.
fn findings(machine: &dyn Machine, path: &str) -> Vec<(Detection, Answer)> {
    let Some(class) = read_number(machine, &format!("{path}/class")) else {
        return DETECTIONS.map(|d| (d, Answer::Undetermined)).into();
    };
    if class >> 16 != DISPLAY_CONTROLLER {
        return Vec::new();
    }
    let device = || read_number(machine, &format!("{path}/device"));
    match read_number(machine, &format!("{path}/vendor")) {
        Some(AMD) => vec![(Detection::GpuAmd, Answer::Yes)],
        Some(NVIDIA) => nvidia_findings(device()),
        Some(INTEL) => intel_findings(device()),
        Some(_) => Vec::new(),
        None => DETECTIONS.map(|d| (d, Answer::Undetermined)).into(),
    }
}

/// A card absent from the lists of NVIDIA leaves the series open: it may be
/// newer than them, and the wrong driver would cost the display.
fn nvidia_findings(device: Option<u32>) -> Vec<(Detection, Answer)> {
    let listed = |list: &[u32]| device.is_some_and(|device| list.contains(&device));
    if listed(NVIDIA_CURRENT) {
        vec![(Detection::GpuNvidiaCurrent, Answer::Yes)]
    } else if listed(NVIDIA_580XX) {
        vec![(Detection::GpuNvidia580xx, Answer::Yes)]
    } else if listed(NVIDIA_OLDER) {
        vec![(Detection::GpuNvidiaTooOld, Answer::Yes)]
    } else {
        vec![
            (Detection::GpuNvidiaCurrent, Answer::Undetermined),
            (Detection::GpuNvidia580xx, Answer::Undetermined),
            (Detection::GpuNvidiaTooOld, Answer::Undetermined),
        ]
    }
}

/// The vendor alone makes it an Intel card. The video driver and the OpenCL runtime refuse the cards absent from their
/// own list, older or newer.
fn intel_findings(device: Option<u32>) -> Vec<(Detection, Answer)> {
    let listed = |list: &[u32]| match device {
        Some(device) => Answer::from(list.contains(&device)),
        None => Answer::Undetermined,
    };
    vec![
        (Detection::GpuIntel, Answer::Yes),
        (Detection::GpuIntelRecent, listed(INTEL_MEDIA_DRIVER)),
        (Detection::GpuIntelOpencl, listed(INTEL_OPENCL)),
    ]
}

/// The kernel writes these numbers as `0x030000`.
fn read_number(machine: &dyn Machine, path: &str) -> Option<u32> {
    let content = machine.read_file(path).ok()?;
    u32::from_str_radix(content.trim().strip_prefix("0x")?, 16).ok()
}
