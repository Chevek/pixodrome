//! What to say of the part of the NVIDIA driver that Fedora alone, after an update, left unfinished
//! for a kernel: what is known, which kernel starts meanwhile, and what repairs it.

use pixodrome_engine::{OutOfSpace, UnfinishedDriver};

/// The kernel in use has the driver, another one waits for it.
pub fn explanation(unfinished: &UnfinishedDriver, repair: Option<&str>) -> String {
    let kernel = &unfinished.kernel;
    let mut text = format!(
        "the NVIDIA driver is not ready for {kernel}, a newer version of the Linux kernel, the core \
         of the system. {}",
        reason(unfinished)
    );
    if let Some(starts) = &unfinished.starts {
        text.push_str(&format!(
            ". Meanwhile, the computer starts with {starts}, which has this driver"
        ));
    }
    if let Some(repair) = repair {
        text.push_str(&format!(
            ". This plan repairs it, with {repair} below: {kernel} then becomes the default kernel{}",
            solution(unfinished)
        ));
    } else {
        text.push_str(". This plan does not repair it: this driver is left out of it");
    }
    text
}

/// What happened, and why if this is proven.
pub fn reason(unfinished: &UnfinishedDriver) -> String {
    let mut text = String::from(if unfinished.is_cut_short {
        "The part of the driver built for this kernel is incomplete: its file is cut short"
    } else {
        "The part of the driver made for this kernel could not be built"
    });
    let Some(cause) = unfinished.cause else {
        return text;
    };
    text.push_str(&match cause {
        OutOfSpace::TmpTooSmall { size } => format!(
            ", because there was not enough space in /tmp, the folder of temporary files, where \
             Fedora builds it by itself after an update. This folder can hold {} in all, and the \
             build can take up to {}",
            mebibytes(size),
            mebibytes(unfinished.needed)
        ),
        OutOfSpace::TmpFull => format!(
            ", because there was no space left in /tmp, the folder of temporary files, where it was \
             built. The build can take up to {}",
            mebibytes(unfinished.needed)
        ),
        OutOfSpace::DiskFull => format!(
            ", because there was no space left on the disk. The build can take up to {}",
            mebibytes(unfinished.needed)
        ),
    });
    text
}

/// What comes after the name of the repair.
pub fn solution(unfinished: &UnfinishedDriver) -> String {
    let mut text = String::new();
    if let Some(free) = unfinished.free_on_disk {
        text.push_str(&format!(
            ". Before that, free some space on the disk: the build can take up to {}, and {} are free",
            mebibytes(unfinished.needed),
            mebibytes(free)
        ));
    }
    if let Some(OutOfSpace::TmpTooSmall { .. }) = unfinished.cause {
        text.push_str(
            ". Pixodrome builds it on the disk when /tmp is too small. Fedora does not: this can \
             happen again after an update of the kernel or of the driver. If so, run pixodrome-cli \
             apply again",
        );
    }
    text
}

/// In one unit: these sizes are close to each other.
fn mebibytes(bytes: u64) -> String {
    format!("{} MiB", bytes / (1024 * 1024))
}
