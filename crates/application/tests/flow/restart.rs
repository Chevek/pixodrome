//! The restart: the choices are kept and what comes is told first, then the desktop is asked.

use std::io;
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};
use std::thread;

use pixodrome_application::Awaited;
use pixodrome_application::flow::{During, Kept, RestartReason, RestartRequest};
use pixodrome_application::session::{NotRestarted, Restart, Restarter};
use pixodrome_engine::{CommandOutput, Desktop};

use crate::fake_computer::FakeComputer;
use crate::fake_computer::restarts::DesktopAnswer;
use crate::support::{DESKTOPS, choices, computer, ids, prevent_saving, saved};

/// Each situation, what this restart does, and what the choices wait for.
const SITUATIONS: [(RestartReason, During, Awaited); 7] = [
    (
        RestartReason::Application(Restart::Normal),
        During::Nothing,
        Awaited::Restart,
    ),
    (
        RestartReason::Application(Restart::FirmwareSettings),
        During::OpensFirmware,
        Awaited::Firmware,
    ),
    (
        RestartReason::SecureBoot,
        During::OpensFirmware,
        Awaited::Firmware,
    ),
    (
        RestartReason::PreparedUpdates,
        During::InstallsUpdates {
            can_be_cancelled: true,
        },
        Awaited::OfflineUpdate,
    ),
    // Prepared here too, but by an earlier command.
    (
        RestartReason::ScheduledUpdate { is_ours: true },
        During::InstallsUpdates {
            can_be_cancelled: true,
        },
        Awaited::OfflineUpdate,
    ),
    (
        RestartReason::ScheduledUpdate { is_ours: false },
        During::InstallsUpdates {
            can_be_cancelled: false,
        },
        Awaited::OfflineUpdate,
    ),
    (
        RestartReason::ChangedPackages,
        During::Nothing,
        Awaited::Restart,
    ),
];

fn request(computer: &FakeComputer, desktop: Desktop, reason: RestartReason) -> RestartRequest {
    let choices = choices(&["tool"], &["fonts"]);
    let remaining = Some(ids(&["tool"]));
    RestartRequest::new(&computer.machine, desktop, reason, &choices, remaining)
}

#[test]
fn keeps_the_choices_and_tells_what_comes_then_restarts() {
    for (desktop, name) in DESKTOPS {
        for (reason, during, awaited) in SITUATIONS {
            let computer = computer(name);
            let request = request(&computer, desktop, reason);
            assert_eq!(request.during, during, "{reason:?}");
            let remaining = ids(&["tool"]);
            assert_eq!(request.kept, Kept::Saved { remaining });
            let kept = saved(&computer).unwrap();
            assert_eq!(kept.awaited, awaited, "{reason:?}");
            assert_eq!(kept.choices, choices(&["tool"], &["fonts"]));
            assert_eq!(kept.remaining, ["tool"]);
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

#[test]
fn a_restart_cancelled_in_the_desktop_is_not_a_failure_and_loses_nothing() {
    for (desktop, name) in DESKTOPS {
        for (reason, ..) in SITUATIONS {
            let computer = computer(name).desktop_answering(DesktopAnswer::Cancelled);
            let request = request(&computer, desktop, reason);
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
    for (desktop, name) in DESKTOPS {
        for (reason, ..) in SITUATIONS {
            let computer = computer(name).refusing_to_restart();
            let request = request(&computer, desktop, reason);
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
    for (desktop, name) in DESKTOPS {
        for (reason, ..) in SITUATIONS {
            let computer = computer(name);
            prevent_saving(&computer);
            let request = request(&computer, desktop, reason);
            let Kept::NotSaved { remaining, reason } = &request.kept else {
                panic!("{:?}", request.kept);
            };
            assert_eq!(remaining, &["tool"]);
            assert!(reason.contains("Is a directory"), "{reason}");
            request.send(&computer).unwrap();
            assert_eq!(computer.restarts().len(), 1);
            assert_eq!(saved(&computer), None);
        }
    }
}

#[test]
fn keeps_nothing_if_nothing_remains_after_the_restart() {
    for (desktop, name) in DESKTOPS {
        let computer = computer(name);
        let reason = RestartReason::Application(Restart::Normal);
        let choices = choices(&["tool"], &[]);
        let request = RestartRequest::new(&computer.machine, desktop, reason, &choices, None);
        assert_eq!(request.kept, Kept::NotNeeded);
        assert_eq!(saved(&computer), None);
        request.send(&computer).unwrap();
        assert_eq!(computer.restarts(), [Restart::Normal]);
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

    fn opens_firmware(&self, opens: bool) {
        Restarter::opens_firmware(&*self.computer, opens);
    }
}

#[test]
fn a_window_still_answers_while_the_desktop_waits() {
    for (desktop, name) in DESKTOPS {
        let computer = Arc::new(computer(name));
        let request = request(&computer, desktop, RestartReason::PreparedUpdates);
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
