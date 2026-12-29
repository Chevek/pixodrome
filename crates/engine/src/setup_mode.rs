//! The firmware is in Setup Mode: Secure Boot is off, but comes back on with the factory keys. The
//! plan is then the one of a computer where it is on. This module says when these keys can come
//! back: only once the next start is known to be accepted. See docs/adr/0008.

use crate::states::{LIMIT, RunCheck};
use crate::{Analysis, Answer, Detection};

/// Whether Secure Boot would start the kernel in use, without root.
pub const KERNEL_IN_USE_CHECK: &str = "/usr/libexec/pixodrome/pixodrome-signatures kernel";

pub(crate) fn accepts_kernel_in_use(analysis: &Analysis, run: &RunCheck) -> bool {
    analysis.detection(Detection::SetupMode) == Answer::Yes
        && run(KERNEL_IN_USE_CHECK, LIMIT).is_ok_and(|output| output.code == Some(0))
}
