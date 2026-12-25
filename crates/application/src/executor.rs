use std::fs::{self, DirBuilder, File};
use std::io::{self, BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use pixodrome_engine::{CommandOutput, System};

use crate::check;
use crate::transaction::Record;
use crate::{LogFile, User};

/// What only root can do. Apart from [`pixodrome_engine::Machine`], which only
/// reads: computing a plan cannot change anything.
pub trait Executor {
    /// Runs root commands to their end, whatever happens to the interface, under
    /// the control of the DNF transactions. Gives each line of their output and
    /// each transaction as it comes. Returns the exit code, absent if a signal
    /// ended them.
    fn execute(
        &self,
        commands: &Commands,
        on_output: &mut dyn FnMut(Output),
    ) -> io::Result<Option<i32>>;

    /// Runs a script that only reads the system, like
    /// [`pixodrome_engine::Machine::run`], with the rights of this user.
    fn run_as_user(&self, user: &User, script: &str, limit: Duration) -> io::Result<CommandOutput>;

    /// Creates the log of this application, that only root can read.
    fn create_log(&self) -> io::Result<Box<dyn Write>>;
}

/// Commands of the installed catalogue, and what they are given.
#[derive(Debug)]
pub struct Commands<'a> {
    /// For `bash -e`: it ends at the first error.
    pub script: &'a str,
    /// Whose name is in `TARGET_USER`.
    pub user: &'a User,
    /// The packages that DNF may remove: any other removal is blocked.
    pub removes: &'a [String],
}

/// What commands let know while they run.
#[derive(Debug)]
pub enum Output<'a> {
    /// A line that they print, errors included.
    Line(&'a str),
    /// DNF calculated a transaction, and the control judged it.
    Transaction(Record),
    /// The same for a program that earlier commands left in the background.
    LateTransaction(Record),
}

/// The real system, changed as root.
pub struct RootSystem {
    /// Where the control of the transactions finds what is declared, and writes.
    directory: PathBuf,
    /// The records of the earlier commands. Their directories stay until the
    /// machine stops: a program left in the background needs its own, or the
    /// control would block it.
    earlier: Mutex<Vec<Records>>,
}

impl RootSystem {
    /// `directory` is created if needed, for root only.
    pub fn new(directory: impl Into<PathBuf>) -> Self {
        Self {
            directory: directory.into(),
            earlier: Mutex::default(),
        }
    }

    /// A new directory for the control, with what these commands may remove. Its
    /// name cannot be guessed: a refusal that shows it comes from the control.
    fn prepare_control(&self, removes: &[String]) -> io::Result<PathBuf> {
        let mut random = [0; 16];
        File::open("/dev/urandom")?.read_exact(&mut random)?;
        let name: String = random.iter().map(|byte| format!("{byte:02x}")).collect();
        let directory = self.directory.join(name);
        let mut builder = DirBuilder::new();
        builder.mode(0o700);
        builder.recursive(true).create(&self.directory)?;
        builder.recursive(false).create(&directory)?;
        let lines: String = removes.iter().map(|name| format!("{name}\n")).collect();
        fs::write(directory.join(check::REMOVES), lines)?;
        Ok(directory)
    }
}

/// The records of the control, read as they come.
struct Records {
    file: PathBuf,
    read: u64,
}

impl Records {
    /// Those that are new. What cannot be read is lost, but then the transaction
    /// has no record, and counts as not controlled.
    fn take_new(&mut self) -> Vec<Record> {
        let mut bytes = Vec::new();
        let read = File::open(&self.file).and_then(|mut file| {
            file.seek(SeekFrom::Start(self.read))?;
            file.read_to_end(&mut bytes)
        });
        // Up to the last whole line.
        let whole = bytes.iter().rposition(|byte| *byte == b'\n');
        let (Ok(_), Some(end)) = (read, whole) else {
            return Vec::new();
        };
        self.read += end as u64 + 1;
        bytes[..end]
            .split(|byte| *byte == b'\n')
            .filter_map(|line| serde_json::from_slice(line).ok())
            .collect()
    }
}

/// How often to look for a new transaction while the commands print nothing.
const PAUSE: Duration = Duration::from_millis(100);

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
        on_output: &mut dyn FnMut(Output),
    ) -> io::Result<Option<i32>> {
        let control = self.prepare_control(commands.removes)?;
        let mut records = Records {
            file: control.join(check::RECORDS),
            read: 0,
        };
        let mut earlier = self.earlier.lock().unwrap_or_else(PoisonError::into_inner);
        // A single pipe keeps the errors in their place among the other lines.
        let (reader, writer) = io::pipe()?;
        let mut child = Command::new("/usr/bin/bash")
            .args(["-p", "-e", "-c", commands.script])
            .env_clear()
            .env("PATH", "/usr/bin:/usr/sbin")
            .env("LC_ALL", "C.UTF-8")
            .env("HOME", "/root")
            .env("USER", "root")
            .env("LOGNAME", "root")
            .env("TARGET_USER", &commands.user.name)
            .env(check::VARIABLE, &control)
            .current_dir("/")
            .stdin(Stdio::null())
            .stdout(writer.try_clone()?)
            .stderr(writer)
            .spawn()?;

        let (lines, messages) = mpsc::channel();
        let end = lines.clone();
        // It reads to the end even when nobody listens any more: a closed pipe
        // would kill the program left in the background.
        thread::spawn(move || {
            let mut reader = BufReader::new(reader);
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

        let mut give_transactions = |on_output: &mut dyn FnMut(Output)| {
            for record in records.take_new() {
                on_output(Output::Transaction(record));
            }
            for record in earlier.iter_mut().flat_map(Records::take_new) {
                on_output(Output::LateTransaction(record));
            }
        };
        let status = loop {
            let message = messages.recv_timeout(PAUSE);
            // Before the line, which DNF may have printed after it.
            give_transactions(on_output);
            match message {
                Ok(Message::Line(line)) => on_output(Output::Line(&line)),
                Ok(Message::Ended(status)) => break status?,
                Err(RecvTimeoutError::Timeout) => {}
                Err(error) => return Err(io::Error::other(error)),
            }
        };
        let limit = Instant::now() + LAST_LINES;
        while let Ok(Message::Line(line)) =
            messages.recv_timeout(limit.saturating_duration_since(Instant::now()))
        {
            on_output(Output::Line(&line));
            if Instant::now() >= limit {
                break;
            }
        }
        give_transactions(on_output);
        earlier.push(records);
        Ok(status.code())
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

    fn create_log(&self) -> io::Result<Box<dyn Write>> {
        let log = LogFile::create(Path::new(LOGS))?;
        log.remove_older();
        Ok(Box::new(log))
    }
}
