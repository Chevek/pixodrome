//! The only access of the engine to the machine: files, variables and scripts that only read.

use std::io::Read;
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime};
use std::{env, fs, io, thread};

use rustix::process::{Pid, Signal, kill_process_group};

/// What the engine may ask of the machine. The answers are raw data: their
/// interpretation belongs to the engine. Commands run in parallel, hence `Sync`.
pub trait Machine: Sync {
    fn read_file(&self, path: &str) -> io::Result<String>;
    /// For the files of the kernel and of the firmware that are not text.
    fn read_bytes(&self, path: &str) -> io::Result<Vec<u8>>;
    /// The names found in a directory, sorted.
    fn list_dir(&self, path: &str) -> io::Result<Vec<String>>;
    fn env_var(&self, name: &str) -> Option<String>;
    /// What its clock says, right or wrong.
    fn now(&self) -> SystemTime;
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

    fn now(&self) -> SystemTime {
        SystemTime::now()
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
    /// group, itself included, even if Pixodrome has been stopped meanwhile. It has
    /// the rights of the script, which could suspend it, or leave a program that
    /// keeps the output open: this function returns a second later in any case.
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
        let mut child = command
            .arg("--signal=KILL")
            .arg(limit.as_secs_f64().to_string())
            // -p: ignore the functions and the startup file of the environment.
            .args(["/usr/bin/bash", "-p", "-c", script])
            .env("PATH", "/usr/bin:/usr/sbin")
            .env("LC_ALL", "C")
            .process_group(0)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        let deadline = Instant::now() + limit + Duration::from_secs(1);
        let (sender, closed) = mpsc::channel();
        let stdout = child
            .stdout
            .take()
            .map(|pipe| collect(pipe, sender.clone()));
        let stderr = child.stderr.take().map(|pipe| collect(pipe, sender));
        // Nothing is ever sent: it ends when both outputs are closed.
        let _ = closed.recv_timeout(deadline.saturating_duration_since(Instant::now()));
        let status = loop {
            // While it is not waited for, its number belongs to no other program.
            if Instant::now() >= deadline {
                // One that left the group stays, but holds nobody any more.
                let _ = kill_process_group(Pid::from_child(&child), Signal::KILL);
                let _ = child.kill();
                break child.wait()?;
            }
            if let Some(status) = child.try_wait()? {
                break status;
            }
            thread::sleep(Duration::from_millis(2));
        };
        if status.signal() == Some(SIGKILL) {
            return Err(io::ErrorKind::TimedOut.into());
        }
        let text = |output: Option<Output>| {
            let output = output.unwrap_or_default();
            let bytes = output.lock().unwrap_or_else(PoisonError::into_inner);
            String::from_utf8_lossy(&bytes).into_owned()
        };
        Ok(CommandOutput {
            code: status.code(),
            stdout: text(stdout),
            stderr: text(stderr),
        })
    }
}

/// What a program has written so far.
type Output = Arc<Mutex<Vec<u8>>>;

/// Reads it in a thread, which drops `closed` at the end.
fn collect(mut pipe: impl Read + Send + 'static, closed: Sender<()>) -> Output {
    let output = Output::default();
    let written = Arc::clone(&output);
    thread::spawn(move || {
        let mut bytes = [0; 8192];
        loop {
            match pipe.read(&mut bytes) {
                Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                Ok(0) | Err(_) => break,
                Ok(read) => {
                    let mut written = written.lock().unwrap_or_else(PoisonError::into_inner);
                    written.extend_from_slice(&bytes[..read]);
                }
            }
        }
        drop(closed);
    });
    output
}
