use std::os::unix::process::ExitStatusExt;
use std::process::{Command, Stdio};
use std::time::Duration;
use std::{env, fs, io};

/// What the engine may ask of the machine. The answers are raw data: their
/// interpretation belongs to the engine. Commands run in parallel, hence `Sync`.
pub trait Machine: Sync {
    fn read_file(&self, path: &str) -> io::Result<String>;
    /// For the files of the kernel and of the firmware that are not text.
    fn read_bytes(&self, path: &str) -> io::Result<Vec<u8>>;
    /// The names found in a directory, sorted.
    fn list_dir(&self, path: &str) -> io::Result<Vec<String>>;
    fn env_var(&self, name: &str) -> Option<String>;
    /// Runs a bash script that only reads the system, with untranslated
    /// messages. Past the limit, the script and everything it started are
    /// killed and the error is [`io::ErrorKind::TimedOut`].
    fn run(&self, script: &str, limit: Duration) -> io::Result<CommandOutput>;
}

/// How a command ended and what it printed.
#[derive(Debug, Clone, Default)]
pub struct CommandOutput {
    /// Absent if a signal ended the command.
    pub code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
}

/// The real system, read without root.
pub struct System;

impl Machine for System {
    fn read_file(&self, path: &str) -> io::Result<String> {
        fs::read_to_string(path)
    }

    fn read_bytes(&self, path: &str) -> io::Result<Vec<u8>> {
        fs::read(path)
    }

    fn list_dir(&self, path: &str) -> io::Result<Vec<String>> {
        let mut names = fs::read_dir(path)?
            .map(|entry| Ok(entry?.file_name().to_string_lossy().into_owned()))
            .collect::<io::Result<Vec<_>>>()?;
        names.sort();
        Ok(names)
    }

    fn env_var(&self, name: &str) -> Option<String> {
        env::var(name).ok()
    }

    fn run(&self, script: &str, limit: Duration) -> io::Result<CommandOutput> {
        System::run_through(None, script, limit)
    }
}

impl System {
    /// Runs a script like [`Machine::run`], through a program that executes its
    /// last arguments, to change user for example.
    ///
    /// `timeout` puts the script in its own process group and kills the whole
    /// group, itself included, even if Pixodrome has been stopped meanwhile.
    pub fn run_through(
        launcher: Option<Command>,
        script: &str,
        limit: Duration,
    ) -> io::Result<CommandOutput> {
        const SIGKILL: i32 = 9;
        const TIMEOUT: &str = "/usr/bin/timeout";
        let mut command = match launcher {
            Some(mut launcher) => {
                launcher.arg(TIMEOUT);
                launcher
            }
            None => Command::new(TIMEOUT),
        };
        let output = command
            .arg("--signal=KILL")
            .arg(limit.as_secs_f64().to_string())
            // -p: ignore the functions and the startup file of the environment.
            .args(["/usr/bin/bash", "-p", "-c", script])
            .env("PATH", "/usr/bin:/usr/sbin")
            .env("LC_ALL", "C")
            .stdin(Stdio::null())
            .output()?;
        if output.status.signal() == Some(SIGKILL) {
            return Err(io::ErrorKind::TimedOut.into());
        }
        let text = |bytes: Vec<u8>| String::from_utf8_lossy(&bytes).into_owned();
        Ok(CommandOutput {
            code: output.status.code(),
            stdout: text(output.stdout),
            stderr: text(output.stderr),
        })
    }
}
