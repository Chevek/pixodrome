//! The graphics cards, by the PCI identifiers that the kernel exposes, and by what the driver of AMD
//! says of its chips.

use std::ops::RangeInclusive;

use super::gpu_ids::{
    INTEL_MEDIA_DRIVER, INTEL_OPENCL, NVIDIA_580XX, NVIDIA_CURRENT, NVIDIA_OLDER,
};
use super::{Detections, names_in};
use crate::{Answer, Detection, Machine};

const PCI_DEVICES: &str = "/sys/bus/pci/devices";
/// The first byte of the PCI class of the display controllers. The sound
/// output of a graphics card is another device, of another class.
const DISPLAY_CONTROLLER: u32 = 0x03;

const AMD: u32 = 0x1002;
const INTEL: u32 = 0x8086;
const NVIDIA: u32 = 0x10DE;

/// What the driver of AMD tells ROCm: a folder for each chip that can compute, the processor included.
const COMPUTE_NODES: &str = "/sys/class/kfd/kfd/topology/nodes";
/// The chips that ROCm accepts, by their version as the kernel writes it: 110001 is gfx1101. From
/// `rocclr/device/device.cpp` of ROCm 7.2.2, the same in Fedora 44 and 45. The PCI identifiers would
/// not do: the kernel finds the recent cards without any list.
const ROCM: [RangeInclusive<u32>; 15] = [
    80_001..=80_003,
    90_000..=90_000,
    90_002..=90_002,
    90_004..=90_004,
    90_006..=90_006,
    90_008..=90_008,
    90_010..=90_010,
    90_012..=90_012,
    90_402..=90_402,
    90_500..=90_500,
    100_100..=100_103,
    100_300..=100_306,
    110_000..=110_003,
    110_500..=110_503,
    120_000..=120_001,
];
/// The older chips are refused for good. Any other one may be newer than the list.
const ROCM_FIRST: u32 = 80_001;

/// Every detection about graphics cards.
const DETECTIONS: [Detection; 8] = [
    Detection::GpuAmd,
    Detection::GpuAmdRocm,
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
        Some(AMD) => vec![
            (Detection::GpuAmd, Answer::Yes),
            (Detection::GpuAmdRocm, rocm_answer(machine, path)),
        ],
        Some(NVIDIA) => nvidia_findings(device()),
        Some(INTEL) => intel_findings(device()),
        Some(_) => Vec::new(),
        None => DETECTIONS.map(|d| (d, Answer::Undetermined)).into(),
    }
}

/// Whether ROCm accepts a chip of this computer, once this card has its driver: another one may make
/// nothing for ROCm. Without any driver, as with `nomodeset`, nothing tells.
fn rocm_answer(machine: &dyn Machine, card: &str) -> Answer {
    let has_driver = machine.list_dir(&format!("{card}/driver")).is_ok();
    let nodes = names_in(machine, COMPUTE_NODES).filter(|_| has_driver);
    let Some(nodes) = nodes else {
        return Answer::Undetermined;
    };
    let answers = nodes.iter().map(|node| {
        let properties = machine.read_file(&format!("{COMPUTE_NODES}/{node}/properties"));
        let version = properties.ok().and_then(|properties| {
            let mut lines = properties.lines();
            let version = lines.find_map(|line| line.strip_prefix("gfx_target_version "))?;
            version.trim().parse::<u32>().ok()
        });
        match version {
            Some(version) if ROCM.iter().any(|chips| chips.contains(&version)) => Answer::Yes,
            Some(version) if version < ROCM_FIRST => Answer::No,
            _ => Answer::Undetermined,
        }
    });
    let answers = Vec::from_iter(answers);
    let mut best = [Answer::Yes, Answer::Undetermined].into_iter();
    best.find(|answer| answers.contains(answer))
        .unwrap_or(Answer::No)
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
