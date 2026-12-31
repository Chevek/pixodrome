//! Whether the user is connected from another computer: whatever needs the keyboard and the screen
//! of this one, before Fedora starts, is then out of reach.

use std::time::Duration;

use crate::Machine;

/// Asks logind about the session of this program or, for a desktop, whose applications are outside
/// its session, about the graphical one of the user.
pub const REMOTE_SESSION_CHECK: &str = "loginctl show-session auto --property=Remote --value";

/// Either sign is enough: `sudo` and `su` forget the variable, and sshd may open no session.
/// Without any answer, the user is in front of the computer.
///
/// Known limit: a `tmux` opened in front of the computer, then taken again by SSH, keeps the
/// session and the variables where it was opened. Nothing then tells that the user has moved.
pub fn is_remote_session(machine: &dyn Machine) -> bool {
    const LIMIT: Duration = Duration::from_secs(10);
    let by_ssh = machine.env_var("SSH_CONNECTION");
    by_ssh.is_some_and(|connection| !connection.is_empty())
        || machine
            .run(REMOTE_SESSION_CHECK, LIMIT)
            .is_ok_and(|output| output.stdout.trim() == "yes")
}
