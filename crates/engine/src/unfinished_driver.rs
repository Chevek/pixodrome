//! The module of the NVIDIA driver that `akmods` alone, after an update, left cut short or did not
//! build for want of space. `system/pixodrome-unfinished-driver` alone knows for which kernel, and
//! what proves it. "Performance" is then to do, and builds it on the disk. See "module inachevé" in
//! documentations/nvidia.md.

use crate::Machine;
use crate::states::LIMIT;

/// The unfinished module, without root. Nothing if there is none, or if nothing proves it.
pub const UNFINISHED_DRIVER_CHECK: &str = "/usr/libexec/pixodrome/pixodrome-unfinished-driver";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnfinishedDriver {
    pub kernel: String,
    /// The one that starts meanwhile, as it has the driver. `None` if `kernel` is the one in use.
    pub starts: Option<String>,
    /// It is there, but its end is missing. If not, it could not be built.
    pub is_cut_short: bool,
    /// `None` if nothing proves it: only the state above is then known.
    pub cause: Option<OutOfSpace>,
    /// The most that the build takes, in bytes.
    pub needed: u64,
    /// What is free on the disk, in bytes, if a new build does not have enough either: the user must
    /// free some space first.
    pub free_on_disk: Option<u64>,
}

/// Where the build ran out of space.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutOfSpace {
    /// This size in bytes, even empty, is less than what the build may take.
    TmpTooSmall { size: u64 },
    /// Its size is enough: other files took the space.
    TmpFull,
    /// Pixodrome built it there.
    DiskFull,
}

/// Never on a guess: anything else than the expected words is no answer.
pub(crate) fn unfinished_driver(machine: &dyn Machine) -> Option<UnfinishedDriver> {
    let output = machine.run(UNFINISHED_DRIVER_CHECK, LIMIT).ok()?;
    let words: Vec<_> = output.stdout.split_whitespace().collect();
    let [kernel, starts, state, place, tmp, needed, free] = words[..] else {
        return None;
    };
    let (size, needed) = (tmp.parse().ok()?, needed.parse().ok()?);
    let unfinished = UnfinishedDriver {
        kernel: kernel.into(),
        starts: (starts != "-").then(|| starts.into()),
        is_cut_short: match state {
            "cut-short" => true,
            "not-built" => false,
            _ => return None,
        },
        cause: match place {
            "/tmp" if size < needed => Some(OutOfSpace::TmpTooSmall { size }),
            "/tmp" => Some(OutOfSpace::TmpFull),
            "/var/tmp" => Some(OutOfSpace::DiskFull),
            "-" => None,
            _ => return None,
        },
        needed,
        free_on_disk: match free {
            "-" => None,
            bytes => Some(bytes.parse().ok()?),
        },
    };
    (output.code == Some(0)).then_some(unfinished)
}
