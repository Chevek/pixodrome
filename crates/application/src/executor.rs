//! How commands really run: as root, or with the rights of the user, one application at a
//! time.

use std::fs::{self, DirBuilder, File, OpenOptions, Permissions, TryLockError};
use std::io::{self, BufRead, BufReader, PipeReader, Read, Seek, SeekFrom, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use pixodrome_engine::{CommandOutput, EXPECTED_RESTART, System};

use crate::check;
use crate::own_unit;
use crate::transaction::{Record, Removals};
use crate::update::last::ARMED_UPDATE;
use crate::update::module::STOP;
use crate::{LogFile, Secret, User};

/// What only root can do. Apart from [`pixodrome_engine::Machine`], which only
/// reads: computing a plan cannot change anything. The application has its own
/// thread, hence `Sync`.
pub trait Executor: Sync {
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

    /// Takes this process, and all that it will start, out of the session of the user: the end
    /// of that session, even forced, then ends none of them. To call first, before any command.
    fn leave_session(&self) -> io::Result<()>;

    /// Prevents any other application on this machine. Returns `None` if one is
    /// already in progress.
    fn be_alone(&self) -> io::Result<Option<Hold>>;

    /// Prevents the computer from going to sleep and from shutting down.
    fn keep_awake(&self) -> io::Result<Hold>;

    /// Keeps this text in [`pixodrome_engine::EXPECTED_RESTART`], instead of the
    /// earlier one, until the computer restarts. Everyone can read it.
    fn remember_restart(&self, expected: &str) -> io::Result<()>;

    /// Keeps this text in [`crate::update::last::ARMED_UPDATE`], instead of the earlier
    /// one. Everyone can read it.
    fn remember_update(&self, armed: &str) -> io::Result<()>;

    /// Lets everyone read the certificate of the local key, in [`pixodrome_engine::LOCAL_KEY`],
    /// and never its private key. Before each action, as `akmods` may have made another key,
    /// or the user enrolled this one. A failure stops nothing: root never
    /// judges from the copy, but asks for the key of `akmods` itself.
    fn publish_local_key(&self);

    /// Creates the log of this application, that only root can read.
    fn create_log(&self) -> io::Result<Box<dyn Write + Send>>;

    /// Ends the build of [`crate::update::module`] in progress, if there is one. Called while
    /// [`Executor::execute`] runs it.
    fn stop_module_build(&self);

    /// Waits before trying again.
    fn pause(&self, duration: Duration);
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
    /// The packages that DNF may remove: any other removal is blocked.
    pub removes: Removals<'a>,
    /// The code of the MOK screen, alone on their input, which is empty without
    /// it. Never in an argument nor in the environment: other users can read the
    /// former in the list of the processes.
    pub mok_code: Option<&'a Secret>,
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
    fn prepare_control(&self, removes: Removals) -> io::Result<PathBuf> {
        let mut random = [0; 16];
        File::open("/dev/urandom")?.read_exact(&mut random)?;
        let name: String = random.iter().map(|byte| format!("{byte:02x}")).collect();
        let directory = self.directory.join(name);
        let mut builder = DirBuilder::new();
        builder.mode(0o700);
        builder.recursive(true).create(&self.directory)?;
        builder.recursive(false).create(&directory)?;
        let declared = match removes {
            Removals::Declared(declared) => declared,
            Removals::ToConfirm => {
                File::create_new(directory.join(check::TO_CONFIRM))?;
                &[]
            }
        };
        let lines: String = declared.iter().map(|name| format!("{name}\n")).collect();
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

/// Whole at any time for who reads it. Only root can write in its directory.
fn write_for_everyone(path: &str, text: &str) -> io::Result<()> {
    let new = format!("{path}.new");
    fs::write(&new, text)?;
    fs::set_permissions(&new, Permissions::from_mode(0o644))?;
    fs::rename(&new, path)
}

/// How often to look for a new transaction while the commands print nothing.
const PAUSE: Duration = Duration::from_millis(100);

/// Locked during an application. It stays there afterwards, unlocked.
const LOCK: &str = "/run/pixodrome.lock";

/// The package owns it, and removes the logs with itself.
pub const LOGS: &str = "/var/log/pixodrome";

const PUBLISH_LOCAL_KEY: &str = "/usr/libexec/pixodrome/pixodrome-local-key publish";

/// Much more than it takes.
const PUBLISH_LIMIT: Duration = Duration::from_secs(15);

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
            .env(check::VARIABLE, &control)
            .current_dir("/")
            .stdin(input)
            .stdout(writer.try_clone()?)
            .stderr(writer)
            .spawn()?;
        let mut take_transactions = || {
            let new = records.take_new().into_iter().map(Output::Transaction);
            let late = earlier.iter_mut().flat_map(Records::take_new);
            new.chain(late.map(Output::LateTransaction)).collect()
        };
        let result = follow(child, reader, &mut take_transactions, on_output);
        earlier.push(records);
        result
    }

    fn run_as_user(&self, user: &User, script: &str, limit: Duration) -> io::Result<CommandOutput> {
        let mut launcher = Command::new("/usr/bin/setpriv");
        launcher
            .arg(format!("--reuid={}", user.uid))
            .arg(format!("--regid={}", user.gid))
            .args(["--init-groups", "--inh-caps=-all", "--"])
            // pkexec leaves XDG_RUNTIME_DIR of root, where the user can read nothing.
            .env_clear()
            .env("HOME", &user.home)
            .env("USER", &user.name)
            .env("LOGNAME", &user.name)
            .current_dir("/");
        System::run_through(Some(launcher), script, limit)
    }

    fn remember_restart(&self, expected: &str) -> io::Result<()> {
        write_for_everyone(EXPECTED_RESTART, expected)
    }

    fn remember_update(&self, armed: &str) -> io::Result<()> {
        if let Some(directory) = Path::new(ARMED_UPDATE).parent() {
            fs::create_dir_all(directory)?;
        }
        write_for_everyone(ARMED_UPDATE, armed)
    }

    fn publish_local_key(&self) {
        let mut launcher = Command::new("/usr/bin/env");
        launcher.env_clear().current_dir("/");
        let _ = System::run_through(Some(launcher), PUBLISH_LOCAL_KEY, PUBLISH_LIMIT);
    }

    fn create_log(&self) -> io::Result<Box<dyn Write + Send>> {
        let log = LogFile::create(Path::new(LOGS))?;
        log.remove_older();
        Ok(Box::new(log))
    }

    fn stop_module_build(&self) {
        let _ = Command::new("/usr/bin/bash")
            .args(["-p", "-c", STOP])
            .env_clear()
            .env("PATH", "/usr/bin:/usr/sbin")
            .current_dir("/")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }

    fn pause(&self, duration: Duration) {
        thread::sleep(duration);
    }

    fn leave_session(&self) -> io::Result<()> {
        own_unit::enter()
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
/// ends, and what `take_transactions` finds meanwhile. Returns its exit code,
/// absent if a signal ended it.
pub(crate) fn follow(
    mut child: Child,
    output: PipeReader,
    take_transactions: &mut dyn FnMut() -> Vec<Output<'static>>,
    on_output: &mut dyn FnMut(Output),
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
        let message = messages.recv_timeout(PAUSE);
        // Before the line, which DNF may have printed after it.
        take_transactions().into_iter().for_each(&mut *on_output);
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
    take_transactions().into_iter().for_each(on_output);
    Ok(status.code())
}
