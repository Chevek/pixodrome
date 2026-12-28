//! The level of x86-64 of the processor, which some kernels need.

use super::{Answer, Detection, Detections};
use crate::Machine;

const CPUINFO: &str = "/proc/cpuinfo";

/// What each level of x86-64 adds, in the names of the kernel: `pni` is SSE3
/// and `abm` is LZCNT.
const V2: [&str; 7] = [
    "cx16", "lahf_lm", "pni", "popcnt", "sse4_1", "sse4_2", "ssse3",
];
const V3: [&str; 9] = [
    "abm", "avx", "avx2", "bmi1", "bmi2", "f16c", "fma", "movbe", "xsave",
];

pub(super) fn detect(machine: &dyn Machine, detections: &mut Detections) {
    let Ok(cpuinfo) = machine.read_file(CPUINFO) else {
        return;
    };
    let flags = cpuinfo.lines().find_map(|line| {
        let (key, value) = line.split_once(':')?;
        (key.trim() == "flags").then(|| value.split_whitespace().collect::<Vec<_>>())
    });
    let Some(flags) = flags else {
        return;
    };
    let has = |level: &[&str]| level.iter().all(|flag| flags.contains(flag));
    let v2 = has(&V2);
    let v3 = v2 && has(&V3);
    detections.record(Detection::CpuV3, Answer::from(v3));
    detections.record(Detection::CpuV2, Answer::from(v2));
    detections.record(Detection::CpuV2Only, Answer::from(v2 && !v3));
}
