use std::fs::{OpenOptions, TryLockError};
use std::io::{self, BufRead, BufReader, PipeReader, Read, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use pixodrome_engine::{CommandOutput, System};

use crate::{LogFile, Secret, User};

/// What only root can do. Apart from [`pixodrome_engine::Machine`], which only
/// reads: computing a plan cannot change anything. The application has its own
/// thread, hence `Sync`.
pub trait Executor: Sync {
    /// Runs root commands to their end, whatever happens to the interface, and
    /// gives each line of their output as it comes. Returns the exit code, absent
    /// if a signal ended them.
    fn execute(
        &self,
        commands: &Commands,
        on_line: &mut dyn FnMut(&str),
    ) -> io::Result<Option<i32>>;

    /// Runs a script that only reads the system, like
    /// [`pixodrome_engine::Machine::run`], with the rights of this user.
    fn run_as_user(&self, user: &User, script: &str, limit: Duration) -> io::Result<CommandOutput>;

    /// Prevents any other application on this machine. Returns `None` if one is
    /// already in progress.
    fn be_alone(&self) -> io::Result<Option<Hold>>;

    /// Prevents the computer from going to sleep and from shutting down.
    fn keep_awake(&self) -> io::Result<Hold>;

    /// Creates the log of this application, that only root can read.
    fn create_log(&self) -> io::Result<Box<dyn Write + Send>>;
}

/// Something that lasts until it is dropped. The end of the process also ends it,
/// whatever its cause.
pub type Hold = Box<dyn Send>;

/// Commands of the installed catalogue, and what they are given.
#[derive(Debug)]
pub struct Commands<'a> {
    /// For `bash -e`: it ends at the first error.
    pub script: &'a str,
    /// Whose name is in `TARGET_USER`.
    pub user: &'a User,
    /// The code of the MOK screen, alone on their input, which is empty without
    /// it. Never in an argument nor in the environment: other users can read the
    /// former in the list of the processes.
    pub mok_code: Option<&'a Secret>,
}

/// The real system, changed as root.
pub struct RootSystem;

/// Locked during an application. It stays there afterwards, unlocked.
const LOCK: &str = "/run/pixodrome.lock";

/// The package owns it, and removes the logs with itself.
pub const LOGS: &str = "/var/log/pixodrome";

/// How long to wait for the last lines once the commands have ended. A program
/// left in the background, as `akmods` is, may keep their output open.
const LAST_LINES: Duration = Duration::from_secs(1);

enum Message {
    Line(String),
    Ended(io::Result<ExitStatus>),
}

impl Executor for RootSystem {
    fn execute(
        &self,
        commands: &Commands,
        on_line: &mut dyn FnMut(&str),
    ) -> io::Result<Option<i32>> {
        // A single pipe keeps the errors in their place among the other lines.
        let (reader, writer) = io::pipe()?;
        let input = match commands.mok_code {
            None => Stdio::null(),
            Some(code) => {
                let (input, mut writer) = io::pipe()?;
                // A pipe keeps much more than that until someone reads it.
                writeln!(writer, "{}", code.reveal())?;
                input.into()
            }
        };
        let child = Command::new("/usr/bin/bash")
            .args(["-p", "-e", "-c", commands.script])
            .env_clear()
            .env("PATH", "/usr/bin:/usr/sbin")
            .env("LC_ALL", "C.UTF-8")
            .env("HOME", "/root")
            .env("USER", "root")
            .env("LOGNAME", "root")
            .env("TARGET_USER", &commands.user.name)
            .current_dir("/")
            .stdin(input)
            .stdout(writer.try_clone()?)
            .stderr(writer)
            .spawn()?;
        follow(child, reader, on_line)
    }

    fn run_as_user(&self, user: &User, script: &str, limit: Duration) -> io::Result<CommandOutput> {
        let mut launcher = Command::new("/usr/bin/setpriv");
        launcher
            .arg(format!("--reuid={}", user.uid))
            .arg(format!("--regid={}", user.gid))
            .args(["--init-groups", "--inh-caps=-all", "--"])
            .env("HOME", &user.home)
            .env("USER", &user.name)
            .env("LOGNAME", &user.name)
            .current_dir("/");
        System::run_through(Some(launcher), script, limit)
    }

    fn create_log(&self) -> io::Result<Box<dyn Write + Send>> {
        let log = LogFile::create(Path::new(LOGS))?;
        log.remove_older();
        Ok(Box::new(log))
    }

    fn be_alone(&self) -> io::Result<Option<Hold>> {
        let file = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            // A user who could open it could also lock it.
            .mode(0o600)
            .open(LOCK)?;
        match file.try_lock() {
            Ok(()) => Ok(Some(Box::new(file))),
            Err(TryLockError::WouldBlock) => Ok(None),
            Err(TryLockError::Error(error)) => Err(error),
        }
    }

    fn keep_awake(&self) -> io::Result<Hold> {
        let mut inhibitor = Command::new("/usr/bin/systemd-inhibit")
            // logind ignores the lock on sleep when the lid is closed: it has its
            // own.
            .arg("--what=sleep:shutdown:handle-lid-switch")
            .args(["--mode=block", "--who=Pixodrome"])
            .arg("--why=Modifications are being applied")
            // Runs once the lock is held, and until its input is closed.
            .args(["/usr/bin/bash", "-p", "-c", "echo held; read -r"])
            .env_clear()
            .env("PATH", "/usr/bin:/usr/sbin")
            .env("LC_ALL", "C.UTF-8")
            .current_dir("/")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map(Inhibitor)?;
        let mut answer = [0; 5];
        let held = inhibitor
            .0
            .stdout
            .as_mut()
            .map(|o| o.read_exact(&mut answer));
        if matches!(held, Some(Ok(()))) {
            return Ok(Box::new(inhibitor));
        }
        let mut why = String::new();
        if let Some(errors) = &mut inhibitor.0.stderr {
            let _ = errors.read_to_string(&mut why);
        }
        Err(io::Error::other(why.trim().to_owned()))
    }
}

/// The program that holds the lock of logind as long as its input is open.
struct Inhibitor(Child);

impl Drop for Inhibitor {
    fn drop(&mut self) {
        // Closes its input first.
        let _ = self.0.wait();
    }
}

/// Gives each line of this output of a program as it comes, until the program
/// ends. Returns its exit code, absent if a signal ended it.
pub(crate) fn follow(
    mut child: Child,
    output: PipeReader,
    on_line: &mut dyn FnMut(&str),
) -> io::Result<Option<i32>> {
    let (lines, messages) = mpsc::channel();
    let end = lines.clone();
    // It reads to the end even when nobody listens any more: a closed pipe
    // would kill the program left in the background.
    thread::spawn(move || {
        let mut reader = BufReader::new(output);
        let mut line = Vec::new();
        while reader
            .read_until(b'\n', &mut line)
            .is_ok_and(|read| read > 0)
        {
            let text = String::from_utf8_lossy(&line);
            let text = text.trim_end_matches(['\n', '\r']);
            let _ = lines.send(Message::Line(text.to_owned()));
            line.clear();
        }
    });
    thread::spawn(move || end.send(Message::Ended(child.wait())));

    let status = loop {
        match messages.recv().map_err(io::Error::other)? {
            Message::Line(line) => on_line(&line),
            Message::Ended(status) => break status?,
        }
    };
    let limit = Instant::now() + LAST_LINES;
    while let Ok(Message::Line(line)) =
        messages.recv_timeout(limit.saturating_duration_since(Instant::now()))
    {
        on_line(&line);
        if Instant::now() >= limit {
            break;
        }
    }
    Ok(status.code())
}
