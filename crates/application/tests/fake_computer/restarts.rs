//! How the simulated desktops and systemd answer a request to restart. No command
//! ever leaves the test: one that is not described here panics.

use std::io;
use std::sync::Mutex;
use std::time::Duration;

use pixodrome_application::session::{Asked, Restart, Restarter};
use pixodrome_engine::{CommandOutput, Desktop, Machine, OPEN_DESKTOP_CHECK};

use super::FakeComputer;

#[allow(dead_code)]
/// What becomes of the request made to the desktop.
#[derive(Clone, Copy, Default, PartialEq)]
pub enum DesktopAnswer {
    /// The user saves the documents, and it restarts.
    #[default]
    Restarts,
    /// The user cancels in the desktop, or keeps a document open.
    Cancelled,
    /// The administrator does not let the users end their session.
    LockedDown,
    /// The desktop does not answer on the bus.
    Absent,
    /// There is no session bus at all.
    WithoutBus,
}

#[derive(Default)]
pub struct Restarts {
    pub desktop: DesktopAnswer,
    /// What prevents `systemctl reboot`, if something does.
    pub systemd_refuses: bool,
    pub firmware_refuses: bool,
    pub keeps_firmware_request: bool,
    state: Mutex<State>,
}

#[derive(Default)]
struct State {
    accepted: Vec<Restart>,
    asked: Vec<&'static str>,
    opens_firmware: bool,
    /// What the program knows that it asked for, if it is interrupted now.
    waited_for: Option<Asked>,
    /// How many more times KDE says that it is still closing the session.
    closing: u32,
}

impl State {
    /// Otherwise Ctrl+C would say nothing of the restart that may still come, or name another place
    /// where to cancel it.
    fn assert_waits_for(&self, desktop: Option<Desktop>) {
        let known = self.waited_for.expect("Ctrl+C would say nothing");
        assert_eq!(known.desktop.map(|asked| asked.desktop), desktop);
    }
}

fn ended(code: i32, stdout: &str, stderr: &str) -> io::Result<CommandOutput> {
    Ok(CommandOutput {
        code: Some(code),
        stdout: stdout.into(),
        stderr: stderr.into(),
    })
}

#[allow(dead_code)]
impl FakeComputer {
    /// What the desktop does when it is asked to restart.
    pub fn desktop_answering(mut self, answer: DesktopAnswer) -> Self {
        self.restarts.desktop = answer;
        self
    }

    /// Nothing can restart it: no desktop answers, and an application asks systemd not
    /// to be interrupted.
    pub fn refusing_to_restart(mut self) -> Self {
        self.restarts.desktop = DesktopAnswer::Absent;
        self.restarts.systemd_refuses = true;
        self
    }

    /// This firmware cannot be asked to open its settings.
    pub fn without_firmware_settings(mut self) -> Self {
        self.restarts.firmware_refuses = true;
        self
    }

    /// Nothing can undo the request for the settings of the firmware: polkit wants a password for it
    /// from a remote session.
    pub fn keeping_the_firmware_request(mut self) -> Self {
        self.restarts.keeps_firmware_request = true;
        self
    }

    /// A program that was cut short asked for the settings of the firmware.
    pub fn opening_firmware_next(self) -> Self {
        self.restarts.state.lock().unwrap().opens_firmware = true;
        self
    }

    /// The restarts that took place, in order.
    pub fn restarts(&self) -> Vec<Restart> {
        self.restarts.state.lock().unwrap().accepted.clone()
    }

    /// Who was asked to restart, in order.
    pub fn asked_to_restart(&self) -> Vec<&'static str> {
        self.restarts.state.lock().unwrap().asked.clone()
    }

    /// Whether the next restart, whoever asks for it, opens the settings of the firmware.
    pub fn next_restart_opens_firmware(&self) -> bool {
        self.restarts.state.lock().unwrap().opens_firmware
    }

    /// In this session, or in another one of the same user.
    fn has_open(&self, desktop: &str) -> bool {
        if let Some(session) = self.machine.env_var("XDG_CURRENT_DESKTOP") {
            return session == desktop;
        }
        let open = self.machine.run(OPEN_DESKTOP_CHECK, Duration::MAX);
        open.unwrap().stdout.contains(&format!(" {desktop}\n"))
    }

    fn accept(&self, state: &mut State) {
        let firmware = std::mem::take(&mut state.opens_firmware);
        state.accepted.push(match firmware {
            true => Restart::FirmwareSettings,
            false => Restart::Normal,
        });
        self.start_again();
    }
}

impl Restarter for FakeComputer {
    fn waits_for(&self, asked: Option<Asked>) {
        self.restarts.state.lock().unwrap().waited_for = asked;
    }

    fn run(&self, command: &[&str]) -> io::Result<CommandOutput> {
        let fake = &self.restarts;
        let mut state = fake.state.lock().unwrap();
        let command = command.join(" ");
        let on_session_bus = command.contains(" --session ");
        if on_session_bus && fake.desktop == DesktopAnswer::WithoutBus {
            let error = "Error connecting: Could not connect: No such file or directory\n";
            return ended(1, "", error);
        }
        let absent = |asked: &str| {
            // The service of KDE starts with the request, that of GNOME does not.
            assert!(
                self.has_open(asked) || asked == "GNOME",
                "asks a closed desktop"
            );
            fake.desktop == DesktopAnswer::Absent || !self.has_open(asked)
        };
        const ABSENT: &str = "Error: GDBus.Error:org.freedesktop.DBus.Error.ServiceUnknown: The \
                              name is not activatable\n";
        // As `gdbus` calls: the words after the options are the arguments.
        let words: Vec<_> = command.split(' ').collect();
        let method = words.iter().position(|word| *word == "--method");
        let call = method.map(|at| words[at + 1..].join(" "));
        match call.as_deref() {
            Some("org.freedesktop.login1.Manager.SetRebootToFirmwareSetup true")
                if fake.firmware_refuses =>
            {
                ended(
                    1,
                    "",
                    "Error: GDBus.Error:org.freedesktop.DBus.Error.NotSupported: Firmware does \
                     not support boot into firmware.\n",
                )
            }
            Some("org.freedesktop.login1.Manager.SetRebootToFirmwareSetup true") => {
                let known = state.waited_for.expect("Ctrl+C would leave it");
                assert!(known.opens_firmware, "Ctrl+C would leave it");
                state.opens_firmware = true;
                ended(0, "()\n", "")
            }
            // As systemd 262 declares it in its polkit policy, read on 31/12/2026: from a session
            // that is not in front of the computer.
            Some("org.freedesktop.login1.Manager.SetRebootToFirmwareSetup false")
                if fake.keeps_firmware_request =>
            {
                ended(
                    1,
                    "",
                    "Error: GDBus.Error:org.freedesktop.DBus.Error.InteractiveAuthorizationRequired: \
                     Interactive authentication required.\n",
                )
            }
            Some("org.freedesktop.login1.Manager.SetRebootToFirmwareSetup false") => {
                state.opens_firmware = false;
                ended(0, "()\n", "")
            }
            Some(
                "org.freedesktop.DBus.Properties.Get org.freedesktop.login1.Manager \
                 RebootToFirmwareSetup",
            ) => ended(0, &format!("(<{}>,)\n", state.opens_firmware), ""),
            Some("org.gnome.SessionManager.Reboot") if absent("GNOME") => ended(1, "", ABSENT),
            Some("org.gnome.SessionManager.Reboot") => {
                state.assert_waits_for(Some(Desktop::Gnome));
                state.asked.push("GNOME");
                match fake.desktop {
                    DesktopAnswer::Restarts => {
                        self.accept(&mut state);
                        ended(0, "()\n", "")
                    }
                    DesktopAnswer::LockedDown => ended(
                        1,
                        "",
                        "Error: GDBus.Error:org.gnome.SessionManager.LockedDown: Logout has been \
                         locked down\n",
                    ),
                    // As GNOME 51 answered in a virtual machine, on 27/12/2026: the
                    // message is translated by the session.
                    _ => ended(
                        1,
                        "",
                        "Error: GDBus.Error:org.gtk.GDBus.UnmappedGError.Quark._g_2dio_2derror_\
                         2dquark.Code19: L’opération a été annulée\n",
                    ),
                }
            }
            Some("org.kde.Shutdown.logoutAndReboot") if absent("KDE") => ended(1, "", ABSENT),
            // It answers at once, then closes the applications.
            Some("org.kde.Shutdown.logoutAndReboot") => {
                state.assert_waits_for(Some(Desktop::Kde));
                state.asked.push("KDE");
                state.closing = 2;
                ended(0, "()\n", "")
            }
            Some("org.freedesktop.DBus.NameHasOwner org.kde.ksmserver") => {
                ended(0, &format!("({},)\n", self.has_open("KDE")), "")
            }
            Some("org.freedesktop.DBus.NameHasOwner org.kde.Shutdown") => {
                if state.closing > 0 {
                    state.closing -= 1;
                    return ended(0, "(true,)\n", "");
                }
                if fake.desktop == DesktopAnswer::Restarts {
                    self.accept(&mut state);
                }
                ended(0, "(false,)\n", "")
            }
            Some(
                "org.freedesktop.DBus.Properties.Get org.freedesktop.login1.Manager \
                 PreparingForShutdown",
            ) => {
                let restarts = !state.accepted.is_empty();
                ended(0, &format!("(<{restarts}>,)\n"), "")
            }
            Some(call) => panic!("unexpected call: {call}"),
            None if words[0] == "/usr/bin/sleep" => ended(0, "", ""),
            None => {
                state.assert_waits_for(None);
                state.asked.push("systemd");
                match command.as_str() {
                    "/usr/bin/systemctl reboot" => {}
                    "/usr/bin/systemctl reboot --firmware-setup" => state.opens_firmware = true,
                    _ => panic!("unexpected command: {command}"),
                }
                if fake.systemd_refuses {
                    return ended(1, "", "Operation inhibited by \"alice\"\n");
                }
                self.accept(&mut state);
                ended(0, "", "")
            }
        }
    }
}
