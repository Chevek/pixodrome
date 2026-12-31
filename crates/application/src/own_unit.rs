//! The unit of systemd where the root helper runs, outside the session of the user. Started from
//! a console or by SSH, it belongs to that session: `loginctl terminate-user` would end DNF in the
//! middle of a transaction.

use std::io;
use std::process::Command;
use std::time::Duration;

use pixodrome_engine::System;

/// Much more than it takes.
const LIMIT: Duration = Duration::from_secs(15);

/// Moves this process there, with what it starts from now on. It stays the same process, with its
/// input and its output, so the end of the interface still asks for the stop.
///
/// This is what `systemd-run --scope` asks of systemd. That program, though, replaces the one that
/// starts it, even when it then fails: nothing would be left to go on and say so.
pub(crate) fn enter() -> io::Result<()> {
    let process = std::process::id();
    // Another helper may be there, about to refuse, or programs that one left behind.
    let unit = format!("pixodrome-helper-{process}.scope");
    // systemd answers before it has moved the process.
    let script = format!(
        r#"busctl --quiet call org.freedesktop.systemd1 /org/freedesktop/systemd1 \
    org.freedesktop.systemd1.Manager StartTransientUnit 'ssa(sv)a(sa(sv))' {unit} fail 4 \
    Description s 'Pixodrome root helper' Slice s system.slice \
    CollectMode s inactive-or-failed PIDs au 1 {process} 0 || exit
until [[ $(< /proc/{process}/cgroup) == */{unit} ]]; do sleep 0.02; done"#
    );
    let mut launcher = Command::new("/usr/bin/env");
    launcher.env_clear().current_dir("/");
    let output = System::run_through(Some(launcher), &script, LIMIT)?;
    match (output.code, output.stderr.trim()) {
        (Some(0), _) => Ok(()),
        (_, "") => Err(io::Error::other("busctl does not say why")),
        (_, why) => Err(io::Error::other(why.to_owned())),
    }
}
