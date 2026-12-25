//! What a process receives from the one that starts it. `pkexec` clears the
//! environment and closes the files, but leaves everything else: the session of the
//! user could thus have DNF killed in the middle of a transaction, or root create
//! files that anyone can change.

use std::os::unix::process::CommandExt;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::{env, fs, io};

use rustix::fs::Mode;
use rustix::process::{Resource, Rlimit, setpriority_process, setrlimit, umask};
use rustix::thread::{CpuSet, sched_setaffinity};
use signal_hook::consts::{SIGALRM, SIGPROF, SIGVTALRM};

/// Set for the second start of the helper. `pkexec` never lets it through.
const RESTARTED: &str = "PIXODROME_RESTARTED";

/// Gives this process, and all those that it will start, what a service of the
/// system has. To call first, as root and before any thread. What the kernel
/// refuses, as it may in a container, stays as it was.
///
/// It starts this program again in the same process, through `env`, which alone
/// restores the signals. Returns an error if that is impossible.
pub fn forget_inherited() -> io::Result<()> {
    // An alarm set before `pkexec` still rings, and would end the helper.
    for alarm in [SIGALRM, SIGVTALRM, SIGPROF] {
        signal_hook::flag::register(alarm, Arc::default())?;
    }
    if env::var_os(RESTARTED).is_some() {
        return Ok(());
    }
    // Files of the commands, such as the actions of DNF, that root then runs.
    umask(Mode::WGRP | Mode::WOTH);
    restore_limits();
    restore_priority();
    // A signal that is ignored or blocked stays so in every program started later.
    // Without SIGCHLD, for example, nothing can wait for the end of another one.
    Err(Command::new("/usr/bin/env")
        .arg("--default-signal")
        .arg(format!("{RESTARTED}=1"))
        .arg(env::current_exe()?)
        .args(env::args_os().skip(1))
        .exec())
}

fn restore_limits() {
    let set = |resource, current, maximum| {
        let _ = setrlimit(resource, Rlimit { current, maximum });
    };
    for resource in [
        Resource::Cpu,
        Resource::Fsize,
        Resource::Data,
        Resource::Rss,
        Resource::As,
        Resource::Nproc,
        Resource::Locks,
        Resource::Sigpending,
    ] {
        set(resource, None, None);
    }
    // The defaults of the kernel and of systemd. The other limits do not hold root.
    set(Resource::Stack, Some(8 << 20), None);
    set(Resource::Core, Some(0), None);
    set(Resource::Nofile, Some(1024), Some(524_288));
}

/// Otherwise the application could last for ever on a busy machine, or be the
/// first one that the kernel kills for lack of memory.
fn restore_priority() {
    let mut processors = CpuSet::new();
    (0..CpuSet::MAX_CPU).for_each(|processor| processors.set(processor));
    let _ = sched_setaffinity(None, &processors);
    let _ = fs::write("/proc/self/oom_score_adj", "0");
    let id = std::process::id().to_string();
    for (program, arguments) in [
        ("/usr/bin/chrt", ["--other", "--pid", "0", &id]),
        ("/usr/bin/ionice", ["--class", "none", "--pid", &id]),
    ] {
        let mut command = Command::new(program);
        let command = command.args(arguments).env_clear().stdin(Stdio::null());
        let _ = command.stdout(Stdio::null()).stderr(Stdio::null()).status();
    }
    let _ = setpriority_process(None, 0);
}
