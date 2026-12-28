//! Asks for a restart, once the user has said yes. The desktop does it: it closes the
//! applications, which can then save the open documents. `systemctl reboot` would stop
//! them at once, so it is only for a desktop that cannot be asked.

use std::io;
use std::os::unix::process::CommandExt;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use pixodrome_engine::{CommandOutput, Desktop};

/// How to restart the computer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Restart {
    Normal,
    /// The settings of the firmware open first.
    FirmwareSettings,
}

/// Why the computer does not restart.
#[derive(Debug)]
pub enum NotRestarted {
    /// The user cancelled it in the desktop, or an application prevented it there. This
    /// is an answer, not a failure.
    Cancelled,
    /// It could not be asked for, or it was refused, for this reason.
    Failed(String),
}

/// Runs the programs that ask for a restart. The tests replace it: none of them may
/// reach the session of this computer.
pub trait Restarter {
    /// Runs this command to its end, however long, with the rights of the session and
    /// untranslated messages.
    fn run(&self, command: &[&str]) -> io::Result<CommandOutput>;

    /// From now on, or no longer, neither Ctrl+C nor a terminal that closes may end this
    /// program: something has to be undone if the restart does not take place.
    fn must_end(&self, must: bool) {
        let _ = must;
    }
}

/// The real session. No root is needed.
#[derive(Default)]
pub struct SessionRestarter {
    /// See [`Restarter::must_end`]: the program that receives the signals reads it.
    pub must_end: Arc<AtomicBool>,
}

impl Restarter for SessionRestarter {
    fn run(&self, command: &[&str]) -> io::Result<CommandOutput> {
        let mut program = Command::new(command[0]);
        program
            .args(&command[1..])
            .env("LC_ALL", "C")
            // systemctl may ask for a password there.
            .stdin(Stdio::inherit());
        if self.must_end.load(Ordering::SeqCst) && command[0] != SYSTEMCTL {
            // Ctrl+C would end the request too, whose answer has to be known.
            program.process_group(0);
        }
        let output = program.output()?;
        let text = |bytes: Vec<u8>| String::from_utf8_lossy(&bytes).into_owned();
        Ok(CommandOutput {
            code: output.status.code(),
            stdout: text(output.stdout),
            stderr: text(output.stderr),
        })
    }

    fn must_end(&self, must: bool) {
        self.must_end.store(must, Ordering::SeqCst);
    }
}

const SYSTEMCTL: &str = "/usr/bin/systemctl";

/// Restarts the computer. The only way to do it, for every interface: only after the
/// user has said yes. Returns once the restart is accepted, or once it is known that it
/// will not take place, which can take as long as the user needs to save the documents.
/// The terminal or the window of the interface may be closed before that.
pub fn restart(
    restarter: &dyn Restarter,
    desktop: Desktop,
    restart: Restart,
) -> Result<(), NotRestarted> {
    let opens_firmware = restart == Restart::FirmwareSettings;
    let result = if opens_firmware {
        restarter.must_end(true);
        open_firmware_next(restarter, true).and_then(|()| ask_desktop(restarter, desktop))
    } else {
        // An earlier request that was cut short may have left this.
        if firmware_opens_next(restarter) {
            let _ = open_firmware_next(restarter, false);
        }
        ask_desktop(restarter, desktop)
    };
    let result = match result {
        Err(Refusal::NotAsked) => ask_systemd(restarter, opens_firmware),
        Err(Refusal::Told(reason)) => Err(reason),
        Ok(()) => Ok(()),
    };
    if opens_firmware && result.is_err() {
        // Otherwise a later restart, for another reason, would open them.
        let _ = open_firmware_next(restarter, false);
    }
    restarter.must_end(false);
    result
}

enum Refusal {
    /// The request did not reach anyone: another way can be tried.
    NotAsked,
    Told(NotRestarted),
}

fn failed(reason: impl ToString) -> NotRestarted {
    NotRestarted::Failed(reason.to_string())
}

/// logind keeps it until the restart, whoever asks for that.
fn open_firmware_next(restarter: &dyn Restarter, opens: bool) -> Result<(), Refusal> {
    let method = "org.freedesktop.login1.Manager.SetRebootToFirmwareSetup";
    let opens = if opens { "true" } else { "false" };
    call(restarter, LOGIND, method, &[opens]).map(drop)
}

fn firmware_opens_next(restarter: &dyn Restarter) -> bool {
    let answer = logind_property(restarter, "RebootToFirmwareSetup");
    answer.is_ok_and(|answer| answer.contains("true"))
}

fn logind_property(restarter: &dyn Restarter, name: &str) -> Result<String, Refusal> {
    let get = "org.freedesktop.DBus.Properties.Get";
    call(
        restarter,
        LOGIND,
        get,
        &["org.freedesktop.login1.Manager", name],
    )
}

fn ask_desktop(restarter: &dyn Restarter, desktop: Desktop) -> Result<(), Refusal> {
    match desktop {
        // Answers once the user has.
        Desktop::Gnome => call(restarter, GNOME, "org.gnome.SessionManager.Reboot", &[]).map(drop),
        Desktop::Kde => {
            call(restarter, KDE, "org.kde.Shutdown.logoutAndReboot", &[])?;
            follow_kde(restarter).map_err(Refusal::Told)
        }
    }
}

/// KDE answers before it closes the applications, and never tells the result. But the
/// program that does it ends if the user cancels, and otherwise lasts until the restart.
fn follow_kde(restarter: &dyn Restarter) -> Result<(), NotRestarted> {
    const HAS_OWNER: &str = "org.freedesktop.DBus.NameHasOwner";
    loop {
        restarter.run(&["/usr/bin/sleep", "0.5"]).map_err(failed)?;
        match call(restarter, BUS, HAS_OWNER, &["org.kde.Shutdown"]) {
            Ok(answer) if answer.contains("true") => {}
            Ok(_) => break,
            // The session has ended, and its bus with it.
            Err(_) => return Ok(()),
        }
    }
    match logind_property(restarter, "PreparingForShutdown") {
        Ok(answer) if answer.contains("false") => Err(NotRestarted::Cancelled),
        _ => Ok(()),
    }
}

fn ask_systemd(restarter: &dyn Restarter, opens_firmware: bool) -> Result<(), NotRestarted> {
    let mut command = vec![SYSTEMCTL, "reboot"];
    if opens_firmware {
        command.push("--firmware-setup");
    }
    let output = restarter.run(&command).map_err(failed)?;
    if output.code == Some(0) {
        return Ok(());
    }
    Err(failed(reason(&output).unwrap_or("systemctl reboot failed")))
}

/// An object on one of the two buses.
struct Object {
    bus: &'static str,
    name: &'static str,
    path: &'static str,
}

const LOGIND: Object = Object {
    bus: "--system",
    name: "org.freedesktop.login1",
    path: "/org/freedesktop/login1",
};
const GNOME: Object = Object {
    bus: "--session",
    name: "org.gnome.SessionManager",
    path: "/org/gnome/SessionManager",
};
const KDE: Object = Object {
    bus: "--session",
    name: "org.kde.Shutdown",
    path: "/Shutdown",
};
const BUS: Object = Object {
    bus: "--session",
    name: "org.freedesktop.DBus",
    path: "/org/freedesktop/DBus",
};

/// Calls this method, and gives its answer as `gdbus` writes it.
fn call(
    restarter: &dyn Restarter,
    object: Object,
    method: &str,
    arguments: &[&str],
) -> Result<String, Refusal> {
    // In seconds: the longest that gdbus accepts, as the user may take any time.
    const NO_LIMIT: &str = "2147483";
    let mut command = vec!["/usr/bin/gdbus", "call", object.bus, "--interactive"];
    command.extend(["--timeout", NO_LIMIT, "--dest", object.name]);
    command.extend(["--object-path", object.path, "--method", method]);
    command.extend(arguments);
    let output = restarter.run(&command).map_err(|_| Refusal::NotAsked)?;
    if output.code == Some(0) {
        return Ok(output.stdout);
    }
    let error = &output.stderr;
    // `G_IO_ERROR_CANCELLED`, which has no name on the bus.
    if error.contains("_g_2dio_2derror_2dquark.Code19:") {
        return Err(Refusal::Told(NotRestarted::Cancelled));
    }
    if NOT_ASKED.iter().any(|name| error.contains(name)) {
        return Err(Refusal::NotAsked);
    }
    let reason = reason(&output).unwrap_or("the desktop gave no reason");
    Err(Refusal::Told(failed(reason)))
}

/// The errors of a request that nobody received, or that came before the desktop was
/// ready. After any other one, asking systemd would go around a refusal.
const NOT_ASKED: [&str; 7] = [
    "Error connecting:",
    "org.freedesktop.DBus.Error.ServiceUnknown",
    "org.freedesktop.DBus.Error.Spawn.",
    "org.freedesktop.DBus.Error.UnknownInterface",
    "org.freedesktop.DBus.Error.UnknownMethod",
    "org.freedesktop.DBus.Error.UnknownObject",
    "org.gnome.SessionManager.NotInRunning",
];

/// The first line of the error, without what `gdbus` adds.
fn reason(output: &CommandOutput) -> Option<&str> {
    let mut lines = output.stderr.lines().map(str::trim);
    let line = lines.find(|line| !line.is_empty())?;
    let line = line.strip_prefix("Error: ").unwrap_or(line);
    Some(line.strip_prefix("GDBus.Error:").unwrap_or(line))
}
