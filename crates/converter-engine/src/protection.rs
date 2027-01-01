//! What happens if the memory runs out during a conversion, without root: the system ends this
//! `ffmpeg`, and neither another program nor the terminal. Whatever is missing for it, as in a
//! container, the conversion goes on without. Trials: documentations/recherche-convertisseur.md,
//! "Mémoire".

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

use crate::tools::in_path;

#[derive(Debug, Clone)]
pub(crate) struct Protection {
    /// Ends a program with the one that started it.
    setpriv: Option<PathBuf>,
    /// Speaks to the service manager of the session.
    busctl: Option<PathBuf>,
}

impl Protection {
    /// With the programs of the `PATH`.
    pub fn find() -> Self {
        Self {
            setpriv: in_path("setpriv"),
            busctl: in_path("busctl"),
        }
    }

    /// The same command, which ends with this one even if it is killed: once in a group of its
    /// own, `ffmpeg` would survive the end of the terminal. It keeps its number of process.
    pub fn of_command(&self, program: &Path) -> Command {
        let Some(setpriv) = &self.setpriv else {
            return Command::new(program);
        };
        let mut command = Command::new(setpriv);
        command.args(["--pdeathsig", "KILL", "--"]).arg(program);
        command
    }

    /// Once it runs: nobody has waited for its end yet, so its number is still its own. `most`
    /// is the memory that it can take, in bytes.
    pub fn cover(&self, ffmpeg: &Child, most: u64) {
        let process = ffmpeg.id().to_string();
        // The first that the system ends when the memory is short, whatever it takes.
        let _ = fs::write(format!("/proc/{process}/oom_score_adj"), "1000");
        // If the system ends a program, systemd then ends all that is in the same group, such
        // as the terminal and what it runs: this one gets its own. Only if setpriv ends it with
        // this command, which that group did.
        let (Some(busctl), Some(_)) = (&self.busctl, &self.setpriv) else {
            return;
        };
        let (unit, most) = (
            format!("pixodrome-converter-{process}.scope"),
            most.to_string(),
        );
        let mut call = Command::new(busctl);
        call.args(["--user", "--timeout=5", "call"]);
        call.args([
            "org.freedesktop.systemd1",
            "/org/freedesktop/systemd1",
            "org.freedesktop.systemd1.Manager",
            "StartTransientUnit",
            "ssa(sv)a(sa(sv))",
            &unit,
            "fail",
        ]);
        call.args(["4", "PIDs", "au", "1", &process]);
        call.args(["MemoryMax", "t", &most]);
        call.args(["Description", "s", "A conversion of Pixodrome Converter"]);
        // Nothing stays of it after a failure.
        call.args(["CollectMode", "s", "inactive-or-failed", "0"]);
        let silent = call.stdin(Stdio::null()).stdout(Stdio::null());
        let _ = silent.stderr(Stdio::null()).status();
    }
}
