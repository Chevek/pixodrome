//! The TPM and the IOMMU, which Easy Anti-Cheat v2 needs.

use super::{Answer, Detection, Detections, names_in};
use crate::Machine;

const TPM: &str = "/sys/class/tpm";
const ACTIVE_IOMMU: &str = "/sys/class/iommu";
const ACPI_TABLES: &str = "/sys/firmware/acpi/tables";
/// The tables by which the firmware announces the IOMMU, of Intel and of AMD.
const IOMMU_TABLES: [&str; 2] = ["DMAR", "IVRS"];

pub(super) fn detect(machine: &dyn Machine, detections: &mut Detections) {
    detections.record(Detection::Tpm2, tpm2(machine));
    detections.record(Detection::Iommu, iommu(machine));
}

fn tpm2(machine: &dyn Machine) -> Answer {
    let Some(chips) = names_in(machine, TPM) else {
        return Answer::Undetermined;
    };
    let versions: Vec<_> = chips
        .iter()
        .map(|chip| machine.read_file(&format!("{TPM}/{chip}/tpm_version_major")))
        .collect();
    if versions
        .iter()
        .any(|version| matches!(version, Ok(major) if major.trim() == "2"))
    {
        Answer::Yes
    } else if versions.iter().any(Result::is_err) {
        Answer::Undetermined
    } else {
        Answer::No
    }
}

/// Whether the kernel uses one.
pub(crate) fn active_iommu(machine: &dyn Machine) -> Answer {
    match names_in(machine, ACTIVE_IOMMU) {
        Some(units) => Answer::from(!units.is_empty()),
        None => Answer::Undetermined,
    }
}

/// Fedora leaves the IOMMU of Intel off, and the EAC entry turns it on. A startup option
/// may also turn it off, which the hook of this entry explains. What matters is that the
/// machine has one.
fn iommu(machine: &dyn Machine) -> Answer {
    let active = active_iommu(machine);
    if active == Answer::Yes {
        return Answer::Yes;
    }
    let announced = names_in(machine, ACPI_TABLES)
        .map(|tables| tables.iter().any(|t| IOMMU_TABLES.contains(&t.as_str())));
    match (active, announced) {
        (_, Some(true)) => Answer::Yes,
        (Answer::No, Some(false)) => Answer::No,
        _ => Answer::Undetermined,
    }
}
