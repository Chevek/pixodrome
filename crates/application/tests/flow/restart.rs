//! The restart: the choices are saved and what comes is told first, then the desktop is asked, or
//! systemd.

use std::io;
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};
use std::thread;

use pixodrome_application::flow::{
    Awaited, ChoicesOutcome, During, RestartRequest, RestartingDesktop, Screen, restarting_desktop,
};
use pixodrome_application::session::{Asked, NotRestarted, Restart, Restarter};
use pixodrome_engine::{CommandOutput, INSTALLED_CATALOGUE};

use crate::fake_computer::FakeComputer;
use crate::fake_computer::fake_machine::FakeMachine;
use crate::fake_computer::restarts::DesktopAnswer;
use crate::secure_boot::firmware_restart;
use crate::support::{DESKTOPS, choices, ids, prevent_saving, saved};
use crate::updates_first::prepared_restart;

/// Why the computer restarts here. The end of an application has its own restart: end.rs. For an
/// update that was already scheduled, and for packages that changed: preliminaries.rs, search.rs.
#[derive(Debug, Clone, Copy)]
enum Why {
    SecureBoot,
    PreparedUpdates,
}

/// Each situation, what this restart does, and what the choices wait for.
const SITUATIONS: [(Why, During, Awaited); 2] = [
    (Why::SecureBoot, During::OpensFirmware, Awaited::Firmware),
    (
        Why::PreparedUpdates,
        During::InstallsUpdates {
            can_be_cancelled: true,
        },
        Awaited::OfflineUpdate,
    ),
];

const CATALOGUE: &str = r#"
format = 1

[[modification]]
id = "tool"
mode = "optional"
default = false
title = "Tool"
windows = "None"
summary = "Installs a tool."
check = "check tool"
commands = "install tool"

[[modification]]
id = "fonts"
mode = "auto"
title = "Fonts"
windows = "Fonts"
summary = "Installs fonts."
check = "check fonts"
commands = "install fonts"
"#;

/// Secure Boot is off.
fn machine() -> FakeMachine {
    FakeMachine::fedora("45", "GNOME").secure_boot(false, None)
}

fn computer(desktop: &str) -> FakeComputer {
    FakeComputer::new(FakeMachine::fedora("45", desktop).secure_boot(false, None))
}

fn request(computer: &FakeComputer, why: Why) -> RestartRequest {
    let (machine, choices) = (&computer.machine, choices(&["tool"], &["fonts"]));
    machine.change_file(INSTALLED_CATALOGUE, Ok(CATALOGUE.as_bytes()));
    machine.change_command("check tool", 1, "");
    machine.change_command("check fonts", 1, "");
    match why {
        Why::SecureBoot => firmware_restart(computer, &choices),
        Why::PreparedUpdates => prepared_restart(computer, &choices),
    }
}

#[test]
fn keeps_the_choices_and_tells_what_comes_then_restarts() {
    for (desktop, name) in DESKTOPS {
        for (reason, during, awaited) in SITUATIONS {
            let computer = computer(name);
            let asked = RestartingDesktop {
                desktop,
                screen: Screen::OfThisSession,
            };
            assert_eq!(restarting_desktop(&computer.machine), Some(asked));
            let request = request(&computer, reason);
            assert_eq!(request.during, during, "{reason:?}");
            let remaining = ids(&["tool"]);
            assert_eq!(request.choices, ChoicesOutcome::Saved { remaining });
            let found = saved(&computer).unwrap();
            assert_eq!(found.awaited, awaited, "{reason:?}");
            assert_eq!(found.choices, choices(&["tool"], &["fonts"]));
            assert_eq!(found.remaining, ["tool"]);
            // An interface that stops there restarts nothing.
            assert_eq!(computer.asked_to_restart(), [""; 0]);

            request.send(&computer).unwrap();
            assert_eq!(computer.asked_to_restart(), [name]);
            let restart = match awaited {
                Awaited::Firmware => Restart::FirmwareSettings,
                _ => Restart::Normal,
            };
            assert_eq!(computer.restarts(), [restart], "{reason:?}");
            assert_eq!(saved(&computer).unwrap().has_restarted, Some(true));
        }
    }
}

/// Another desktop, then a console or SSH, where a desktop may be installed without being open.
#[test]
fn systemd_restarts_a_session_without_gnome_nor_kde() {
    for (session, installed) in [
        (Some("XFCE"), &["gnome"][..]),
        (None, &["gnome"]),
        (None, &["plasma"]),
        (None, &["gnome", "plasma"]),
        (None, &[]),
    ] {
        for (reason, during, awaited) in SITUATIONS {
            let machine = machine()
                .env("XDG_CURRENT_DESKTOP", session)
                .with_desktops(installed);
            let computer = FakeComputer::new(machine);
            // The interface asks it before its question.
            assert_eq!(restarting_desktop(&computer.machine), None);
            let request = request(&computer, reason);
            assert_eq!((request.desktop, request.during), (None, during));
            assert_eq!(saved(&computer).unwrap().awaited, awaited);
            assert_eq!(computer.asked_to_restart(), [""; 0]);

            request.send(&computer).unwrap();
            assert_eq!(computer.asked_to_restart(), ["systemd"]);
            let restart = match awaited {
                Awaited::Firmware => Restart::FirmwareSettings,
                _ => Restart::Normal,
            };
            assert_eq!(computer.restarts(), [restart], "{reason:?}");
        }
    }
}

/// A console or SSH, on this computer where the user has a session of this desktop open.
fn from_elsewhere(open: &str, installed: &[&str], screen: Screen) -> FakeComputer {
    let machine = machine().env("XDG_CURRENT_DESKTOP", None);
    let machine = match screen {
        Screen::Distant => machine.by_ssh(),
        _ => machine,
    };
    let machine = machine.with_desktops(installed).with_open_desktop(open);
    FakeComputer::new(machine)
}

/// Even if the plan is for none of them.
#[test]
fn a_console_or_ssh_asks_the_desktop_that_the_user_has_open() {
    for (desktop, name) in DESKTOPS {
        for installed in [&["gnome", "plasma"][..], &["gnome"], &["plasma"]] {
            // By SSH, the firmware is out of reach: remote.rs.
            let here = SITUATIONS.map(|situation| (Screen::OtherConsole, situation));
            let remote = SITUATIONS.map(|situation| (Screen::Distant, situation));
            for (screen, (reason, during, awaited)) in here.iter().chain(&remote[1..]) {
                let computer = from_elsewhere(name, installed, *screen);
                let asked = RestartingDesktop {
                    desktop,
                    screen: *screen,
                };
                assert_eq!(restarting_desktop(&computer.machine), Some(asked));
                let request = request(&computer, *reason);
                assert_eq!((request.desktop, request.during), (Some(asked), *during));
                assert_eq!(saved(&computer).unwrap().awaited, *awaited);

                request.send(&computer).unwrap();
                assert_eq!(computer.asked_to_restart(), [name]);
                assert_eq!(computer.restarts().len(), 1, "{reason:?}");
            }
        }
    }
}

#[test]
fn a_restart_cancelled_in_the_desktop_open_elsewhere_is_not_a_failure() {
    for (_, name) in DESKTOPS {
        let computer = from_elsewhere(name, &["gnome", "plasma"], Screen::Distant)
            .desktop_answering(DesktopAnswer::Cancelled);
        let request = request(&computer, Why::PreparedUpdates);
        let result = request.send(&computer);
        assert!(matches!(result, Err(NotRestarted::Cancelled)), "{result:?}");
        assert_eq!(computer.asked_to_restart(), [name]);
        assert_eq!(computer.restarts(), []);
        assert_eq!(saved(&computer).unwrap().has_restarted, Some(false));
    }
}

/// The question may wait for hours. KDE Plasma would be started by the request.
#[test]
fn a_desktop_closed_since_the_question_is_not_asked() {
    for (_, name) in DESKTOPS {
        let computer = from_elsewhere(name, &["gnome", "plasma"], Screen::OtherConsole);
        let request = request(&computer, Why::PreparedUpdates);
        computer.machine.close_desktop();
        request.send(&computer).unwrap();
        assert_eq!(computer.asked_to_restart(), ["systemd"]);
        assert_eq!(computer.restarts(), [Restart::Normal]);
    }
}

#[test]
fn a_restart_cancelled_in_the_desktop_is_not_a_failure_and_loses_nothing() {
    for (_, name) in DESKTOPS {
        for (reason, ..) in SITUATIONS {
            let computer = computer(name).desktop_answering(DesktopAnswer::Cancelled);
            let request = request(&computer, reason);
            let result = request.send(&computer);
            assert!(matches!(result, Err(NotRestarted::Cancelled)), "{result:?}");
            // Nobody else is asked, and a later restart is as usual.
            assert_eq!(computer.asked_to_restart(), [name]);
            assert_eq!(computer.restarts(), []);
            assert!(!computer.next_restart_opens_firmware());
            assert_eq!(saved(&computer).unwrap().has_restarted, Some(false));
        }
    }
}

#[test]
fn a_restart_that_fails_gives_its_reason_and_loses_nothing() {
    for (_, name) in DESKTOPS {
        for (reason, ..) in SITUATIONS {
            let computer = computer(name).refusing_to_restart();
            let request = request(&computer, reason);
            let result = request.send(&computer);
            let Err(NotRestarted::Failed(why)) = result else {
                panic!("{result:?}");
            };
            assert_eq!(why, "Operation inhibited by \"alice\"");
            assert_eq!(computer.restarts(), []);
            assert!(!computer.next_restart_opens_firmware());
            assert_eq!(saved(&computer).unwrap().has_restarted, Some(false));
        }
    }
}

#[test]
fn choices_that_cannot_be_saved_do_not_prevent_the_restart() {
    for (_, name) in DESKTOPS {
        for (reason, ..) in SITUATIONS {
            let computer = computer(name);
            prevent_saving(&computer);
            let request = request(&computer, reason);
            let ChoicesOutcome::NotSaved { remaining, reason } = &request.choices else {
                panic!("{:?}", request.choices);
            };
            assert_eq!(remaining, &["tool"]);
            assert!(reason.contains("Is a directory"), "{reason}");
            request.send(&computer).unwrap();
            assert_eq!(computer.restarts().len(), 1);
            assert_eq!(saved(&computer), None);
        }
    }
}

/// A desktop that waits until the user has saved the documents.
struct SlowDesktop {
    computer: Arc<FakeComputer>,
    documents_are_saved: Mutex<Receiver<()>>,
}

impl Restarter for SlowDesktop {
    fn run(&self, command: &[&str]) -> io::Result<CommandOutput> {
        let asks = [
            "org.gnome.SessionManager.Reboot",
            "org.kde.Shutdown.logoutAndReboot",
        ];
        if command.iter().any(|word| asks.contains(word)) {
            self.documents_are_saved.lock().unwrap().recv().unwrap();
        }
        self.computer.run(command)
    }

    fn waits_for(&self, asked: Option<Asked>) {
        self.computer.waits_for(asked);
    }
}

#[test]
fn a_window_still_answers_while_the_desktop_waits() {
    for (_, name) in DESKTOPS {
        let computer = Arc::new(computer(name));
        let request = request(&computer, Why::PreparedUpdates);
        let (save_documents, documents_are_saved) = channel();
        let slow = SlowDesktop {
            computer: Arc::clone(&computer),
            documents_are_saved: Mutex::new(documents_are_saved),
        };
        let sent = request.clone();
        let restart = thread::spawn(move || sent.send(&slow));

        // The window can still show what comes.
        assert!(matches!(request.during, During::InstallsUpdates { .. }));
        assert_eq!(computer.restarts(), []);
        save_documents.send(()).unwrap();
        restart.join().unwrap().unwrap();
        assert_eq!(computer.restarts(), [Restart::Normal]);
    }
}
