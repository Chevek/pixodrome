//! The choice of the kernel of Fedora by default, kept in the state directory of the user until the user
//! asks for the one of CachyOS. The system does not tell it from what Pixodrome does by itself, when
//! Secure Boot would refuse a kernel: that one takes its place back once it can start.
//!
//! The user can change this file, as [`crate::flow::SavedChoices`]: it only adds a choice to a plan, which the
//! root helper judges as usual.

use std::fs::File;
use std::io::{self, ErrorKind};

use pixodrome_engine::{Analysis, Catalogue, Choices, Machine, asks_for_fedora, with_fedora_kept};
use rustix::fs::{Mode, OFlags, openat};

use crate::log_file::open_directory;
use crate::session::state_directory;

/// Empty: only its presence counts.
const NAME: &str = "fedora-kernel";

/// These choices, with the one that was kept. [`crate::flow::plan`] calls it before computing any plan.
pub(crate) fn with_kept(
    machine: &dyn Machine,
    catalogue: &Catalogue,
    analysis: &Analysis,
    choices: Choices,
) -> Choices {
    let path = state_directory(machine).map(|directory| directory.join(NAME));
    let status = path.and_then(std::fs::symlink_metadata);
    if status.is_ok_and(|status| status.is_file()) {
        with_fedora_kept(catalogue, analysis, choices)
    } else {
        choices
    }
}

/// Keeps this choice, or forgets the earlier one, once the user has agreed to a plan for these choices,
/// as [`with_kept`] gave them.
pub(crate) fn keep(
    machine: &dyn Machine,
    catalogue: &Catalogue,
    choices: &Choices,
) -> io::Result<()> {
    let directory = state_directory(machine);
    if asks_for_fedora(catalogue, choices) {
        let directory = directory?;
        let flags = OFlags::WRONLY | OFlags::CREATE | OFlags::NOFOLLOW | OFlags::CLOEXEC;
        let mode = Mode::RUSR | Mode::WUSR;
        openat(open_directory(&directory)?, NAME, flags, mode).map(File::from)?;
        return Ok(());
    }
    // Without this directory, nothing was kept.
    let Ok(directory) = directory else {
        return Ok(());
    };
    match std::fs::remove_file(directory.join(NAME)) {
        Err(error) if error.kind() != ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}
