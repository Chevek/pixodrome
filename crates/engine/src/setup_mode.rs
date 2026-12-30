//! The firmware is in Setup Mode: Secure Boot is off, but comes back on with the factory keys. The
//! plan is then the one of a computer where it is on. This module asks what Secure
//! Boot would start then; `decided/readiness.rs` says what these keys still wait for: they only come
//! back once the next start is known to be accepted. See docs/adr/0008.

use crate::states::{LIMIT, RunCheck};
use crate::{Analysis, Answer, Detection};

/// Whether Secure Boot would start the kernel in use, without root.
pub const KERNEL_IN_USE_CHECK: &str = "/usr/libexec/pixodrome/pixodrome-signatures kernel";

/// Whether it would start those of other programs, which one of them may have made the default one:
/// only root reads which one it is.
pub const OTHER_KERNELS_CHECK: &str = "/usr/libexec/pixodrome/pixodrome-signatures others";

pub(crate) fn accepts_other_kernels(analysis: &Analysis, run: &RunCheck) -> Answer {
    if analysis.detection(Detection::SetupMode) != Answer::Yes {
        return Answer::Yes;
    }
    match run(OTHER_KERNELS_CHECK, LIMIT).map(|output| output.code) {
        Ok(Some(0)) => Answer::Yes,
        Ok(Some(1)) => Answer::No,
        _ => Answer::Undetermined,
    }
}

pub(crate) fn accepts_kernel_in_use(analysis: &Analysis, run: &RunCheck) -> bool {
    analysis.detection(Detection::SetupMode) == Answer::Yes
        && run(KERNEL_IN_USE_CHECK, LIMIT).is_ok_and(|output| output.code == Some(0))
}
