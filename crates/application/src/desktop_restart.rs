//! Asks for a restart, once the user has said yes. The desktop does it: it closes the
//! applications, which can then save the open documents. `systemctl reboot` would stop
//! them at once, so it is only without a desktop, or for one that cannot be asked.

use std::io;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use pixodrome_engine::{CommandOutput, Desktop};

/// How to restart the computer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Restart {
    Normal,
    /// The settings of the firmware open first.
    FirmwareSettings,
}

/// The desktop that is asked to restart the computer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RestartingDesktop {
    pub desktop: Desktop,
    /// Where it shows what it asks.
    pub screen: Screen,
}

/// The screen of a desktop, for the user of this session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    /// The user sees it: this is the desktop of the session.
    OfThisSession,
    /// The user is in a console in front of the computer, and has the desktop open on another one:
    /// Ctrl+Alt and a function key show it. It is not active then, and polkit wants a password
    /// before it restarts the computer: how that shows, and what comes without an answer, is not
    /// known.
    OtherConsole,
    /// The session is remote: only someone in front of the computer sees it.
    Distant,
}

/// The restart that was asked for, as long as its result is not known.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Asked {
    pub opens_firmware: bool,
    /// `None` for systemd.
    pub desktop: Option<RestartingDesktop>,
}

/// What the user must know after having interrupted such a request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Interrupted {
    /// Whether the next restart no longer opens the settings of the firmware. `None` if this
    /// request was not for them.
    pub firmware_is_undone: Option<bool>,
    /// Who was asked, and may still restart the computer. `None` for systemd.
    pub desktop: Option<RestartingDesktop>,
}

/// Why the computer does not restart.
#[derive(Debug)]
pub enum NotRestarted {
    /// The user cancelled it in the desktop, or an application prevented it there. This
    /// is an answer, not a failure.
    Cancelled,
    /// It would open the settings of the firmware, for this request or for an earlier one that
    /// cannot be undone from here, and the session is remote: nobody could reach the computer any
    /// more. Nothing was asked for.
    OutOfReach,
    /// It could not be asked for, or it was refused, for this reason.
    Failed(String),
}

/// Runs the programs that ask for a restart. The tests replace it: none of them may
/// reach the session of this computer.
pub trait Restarter {
    /// Runs this command to its end, however long, with the rights of the session and
    /// untranslated messages.
    fn run(&self, command: &[&str]) -> io::Result<CommandOutput>;

    /// From now on, this is asked for, or nothing any more: see [`SessionRestarter::give_up`].
    fn waits_for(&self, asked: Option<Asked>);
}

/// The real session. No root is needed.
#[derive(Clone, Default)]
pub struct SessionRestarter {
    asked: Arc<Mutex<Option<Asked>>>,
}

impl SessionRestarter {
    /// To call before this program ends because the user interrupts it, from any thread: the
    /// next restart no longer opens the settings of the firmware. `None` if no request
    /// waits. The desktop may still restart.
    ///
    /// Not when the terminal closes: a desktop that restarts does it, and the settings must
    /// open then.
    pub fn give_up(&self) -> Option<Interrupted> {
        let asked = self.asked.lock().unwrap().take()?;
        let undo = || open_firmware_next(&Programs, false).is_ok();
        Some(Interrupted {
            firmware_is_undone: asked.opens_firmware.then(undo),
            desktop: asked.desktop,
        })
    }
}

impl Restarter for SessionRestarter {
    fn run(&self, command: &[&str]) -> io::Result<CommandOutput> {
        let output = Programs.run(command)?;
        // Ctrl+C ended it, and ends this program too: nothing else must be said meanwhile.
        if output.code.is_none() {
            thread::sleep(Duration::from_secs(10));
        }
        Ok(output)
    }

    fn waits_for(&self, asked: Option<Asked>) {
        *self.asked.lock().unwrap() = asked;
    }
}

/// Only runs the commands.
struct Programs;

impl Restarter for Programs {
    fn run(&self, command: &[&str]) -> io::Result<CommandOutput> {
        let output = Command::new(command[0])
            .args(&command[1..])
            .env("LC_ALL", "C")
            // systemctl may ask for a password there.
            .stdin(Stdio::inherit())
            .output()?;
        let text = |bytes: Vec<u8>| String::from_utf8_lossy(&bytes).into_owned();
        Ok(CommandOutput {
            code: output.status.code(),
            stdout: text(output.stdout),
            stderr: text(output.stderr),
        })
    }

    fn waits_for(&self, _: Option<Asked>) {}
}

/// Restarts the computer, for [`crate::flow::RestartRequest::send`]: only after the user has
/// said yes. Returns once the restart is accepted, or once it is known that it
/// will not take place, which can take as long as the user needs to save the documents.
/// The terminal or the window of the interface may be closed before that. `desktop` is `None` to
/// ask only systemd. `is_remote`: the settings of the firmware must not open.
pub(crate) fn restart(
    restarter: &dyn Restarter,
    desktop: Option<RestartingDesktop>,
    restart: Restart,
    is_remote: bool,
) -> Result<(), NotRestarted> {
    let opens_firmware = restart == Restart::FirmwareSettings;
    if opens_firmware && is_remote {
        return Err(NotRestarted::OutOfReach);
    }
    // Before each request: Ctrl+C may come at any time.
    let waits_for = |desktop| {
        restarter.waits_for(Some(Asked {
            opens_firmware,
            desktop,
        }));
    };
    let result = if opens_firmware {
        waits_for(desktop);
        open_firmware_next(restarter, true).and_then(|()| ask_desktop(restarter, desktop))
    } else {
        // An earlier request that was cut short may have left this.
        if firmware_opens_next(restarter) {
            let is_undone = open_firmware_next(restarter, false).is_ok();
            // polkit wants a password for it from there, which gdbus cannot ask for.
            if is_remote && !is_undone {
                return Err(NotRestarted::OutOfReach);
            }
        }
        waits_for(desktop);
        ask_desktop(restarter, desktop)
    };
    let result = match result {
        Err(Refusal::NotAsked) => {
            waits_for(None);
            ask_systemd(restarter, opens_firmware)
        }
        Err(Refusal::Told(reason)) => Err(reason),
        Ok(()) => Ok(()),
    };
    if opens_firmware && result.is_err() {
        // Otherwise a later restart, for another reason, would open them.
        let _ = open_firmware_next(restarter, false);
    }
    restarter.waits_for(None);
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

fn ask_desktop(
    restarter: &dyn Restarter,
    desktop: Option<RestartingDesktop>,
) -> Result<(), Refusal> {
    let asked = desktop.ok_or(Refusal::NotAsked)?;
    match asked.desktop {
        // Answers once the user has.
        Desktop::Gnome => call(restarter, GNOME, "org.gnome.SessionManager.Reboot", &[]).map(drop),
        Desktop::Kde => {
            // Closed since the user was asked, it would be started by the request. This name does
            // not start it.
            if asked.screen != Screen::OfThisSession && !has_owner(restarter, "org.kde.ksmserver")?
            {
                return Err(Refusal::NotAsked);
            }
            call(restarter, KDE, "org.kde.Shutdown.logoutAndReboot", &[])?;
            follow_kde(restarter).map_err(Refusal::Told)
        }
    }
}

/// KDE answers before it closes the applications, and never tells the result. But the
/// program that does it ends if the user cancels, and otherwise lasts until the restart.
fn follow_kde(restarter: &dyn Restarter) -> Result<(), NotRestarted> {
    loop {
        restarter.run(&["/usr/bin/sleep", "0.5"]).map_err(failed)?;
        match has_owner(restarter, "org.kde.Shutdown") {
            Ok(true) => {}
            Ok(false) => break,
            // The session has ended, and its bus with it.
            Err(_) => return Ok(()),
        }
    }
    match logind_property(restarter, "PreparingForShutdown") {
        Ok(answer) if answer.contains("false") => Err(NotRestarted::Cancelled),
        _ => Ok(()),
    }
}

/// Whether a program answers to this name on the bus of the session. Starts none.
fn has_owner(restarter: &dyn Restarter, name: &str) -> Result<bool, Refusal> {
    let method = "org.freedesktop.DBus.NameHasOwner";
    call(restarter, BUS, method, &[name]).map(|answer| answer.contains("true"))
}

fn ask_systemd(restarter: &dyn Restarter, opens_firmware: bool) -> Result<(), NotRestarted> {
    let mut command = vec!["/usr/bin/systemctl", "reboot"];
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
