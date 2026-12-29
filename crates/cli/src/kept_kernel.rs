//! What to say of an older kernel of Fedora, that the NVIDIA driver "Performance" may need:
//! before it comes, and once it is kept.

use pixodrome_engine::{KeptKernel, OLDER_KERNEL_ROOM, OlderKernelPossible};

use crate::text::additions;
use crate::update_conditions::size;

/// Before. Only the build tells whether this happens.
pub fn possible(possible: &OlderKernelPossible) -> String {
    let OlderKernelPossible {
        driver,
        protected_games,
    } = possible;
    let room = OLDER_KERNEL_ROOM;
    format!(
        "an older version of the Linux kernel, the core of the system, may have to be downloaded. \
         {driver} is built on this computer for its kernel. If this fails for the installed \
         kernels and for the newest one of Fedora, Pixodrome takes an older one from the official \
         archive of Fedora, and makes it the default one. Only the build tells whether this is \
         needed. At most, this downloads {}, and needs {} free in / and {} free in /boot. This \
         older kernel would no longer receive security fixes{}",
        size(room.download),
        size(room.root),
        size(room.boot),
        other_way(protected_games)
    )
}

/// After, in the plan and in the report.
pub fn kept(kept: &KeptKernel, protected_games: &[String]) -> String {
    let KeptKernel {
        kernel,
        newest,
        driver_version,
    } = kept;
    format!(
        "Pixodrome keeps {kernel}, an older version of the Linux kernel, the core of the system, \
         as the default one: the NVIDIA driver {driver_version} could not be built for {newest}, \
         the newest kernel of Fedora tried on this computer. This older kernel no longer receives security fixes. A newer kernel takes its place by itself as soon as it \
         has the driver{}",
        other_way(protected_games)
    )
}

fn other_way(protected_games: &[String]) -> String {
    if protected_games.is_empty() {
        return String::new();
    }
    format!(
        ". Another solution is the NVIDIA driver \"Protected Games\", which comes with a kernel of \
         Fedora that still receives these fixes, a little later. To choose it instead: {}",
        additions(protected_games)
    )
}
