//! The restart that `pixodrome-cli apply` proposes: who is asked for it, and what the
//! user reads if it does not take place.

mod harness;

use harness::fake_computer::fake_machine::FakeMachine;
use harness::fake_computer::restarts::DesktopAnswer;
use harness::fake_computer::{Execution, FakeComputer};
use harness::run_apply;
use pixodrome_application::flow::{RestartingDesktop, Screen};
use pixodrome_application::session::{Interrupted, Restart};
use pixodrome_cli::{Exit, Terminal, interrupted_restart};
use pixodrome_engine::{Desktop, INSTALLED_CATALOGUE};

const KERNEL: &str = r#"
format = 1

[[modification]]
id = "kernel"
mode = "essential"
title = "Kernel"
windows = "None"
summary = "Installs a kernel."
takes_effect = "restart"
check = "check kernel"
commands = "install kernel"
"#;

fn computer(desktop: &str, answer: DesktopAnswer) -> FakeComputer {
    let machine = FakeMachine::fedora("45", desktop)
        .file(INSTALLED_CATALOGUE, KERNEL)
        .secure_boot(true, None)
        .command("check kernel", 1, "");
    FakeComputer::new(machine)
        .when_run(
            "install kernel",
            Execution::succeeds().changing("check kernel", 0),
        )
        .desktop_answering(answer)
}

/// Applies the kernel, accepts the restart, and gives what comes after the question.
fn restart(computer: &FakeComputer) -> String {
    // Enter: Secure Boot stays as it is.
    let (exit, output, errors) = run_apply(None, computer, &["--yes"], "y\n");
    // Whatever becomes of the restart, the application succeeded.
    assert_eq!((exit, errors.as_str()), (Exit::Success, ""), "{output}");
    let (_, end) = output.split_once("Your answer [y/N]: ").unwrap();
    end.into()
}

/// Turns Secure Boot off, which only the settings of the firmware can do.
fn restart_into_firmware(computer: &FakeComputer) -> String {
    let (_, output, _) = run_apply(None, computer, &[], "c\ny\n");
    let (_, end) = output.split_once("Your answer [y/N]: ").unwrap();
    end.into()
}

const GNOME: &str = "
Restarting. GNOME may name the applications that have unsaved work, and ask you to confirm. Without an answer, \
it restarts after a minute.
";
const KDE: &str = "
Restarting. KDE Plasma may close your applications first, and they may ask you to save your work. Without an \
answer, it restarts after two minutes: only its notification can cancel that. If the terminal warns that \
pixodrome-cli is still running, close it anyway.
";

#[test]
fn asks_the_desktop_which_lets_the_user_save_the_documents() {
    for (desktop, text) in [("GNOME", GNOME), ("KDE", KDE)] {
        let computer = computer(desktop, DesktopAnswer::Restarts);
        assert_eq!(restart(&computer), text);
        assert_eq!(computer.asked_to_restart(), [desktop]);
        assert_eq!(computer.restarts(), [Restart::Normal]);
    }
}

#[test]
fn says_that_a_restart_cancelled_in_the_desktop_is_not_a_failure() {
    for (desktop, text, name) in [("GNOME", GNOME, "GNOME"), ("KDE", KDE, "KDE Plasma")] {
        let computer = computer(desktop, DesktopAnswer::Cancelled);
        let cancelled = format!(
            "\nNot restarted: it was cancelled in {name}, or an application prevented it. Do it \
             when you are ready.\n"
        );
        assert_eq!(restart(&computer), format!("{text}{cancelled}"));
        // Nobody else is asked: that would ignore the answer.
        assert_eq!(computer.asked_to_restart(), [desktop]);
        assert_eq!(computer.restarts(), []);
    }
}

/// A console or SSH, on this computer where the user has a session of this desktop open.
fn from_elsewhere(open: &str, by_ssh: bool, answer: DesktopAnswer) -> FakeComputer {
    let mut computer = computer(open, answer);
    let machine = computer.machine.copy();
    let machine = match by_ssh {
        true => machine.by_ssh(),
        false => machine.env("XDG_CURRENT_DESKTOP", None),
    };
    computer.machine = machine
        .with_desktops(&["gnome", "plasma"])
        .with_open_desktop(open);
    computer
}

const GNOME_BY_SSH: &str = "
Restarting. The request goes to GNOME, which you have open: what it asks shows on the screen of this computer, not \
here. GNOME may name the applications that have unsaved work, and ask you to confirm. Without an answer, it restarts \
after a minute.
";
const KDE_BY_SSH: &str = "
Restarting. The request goes to KDE Plasma, which you have open: what it asks shows on the screen of this computer, \
not here. KDE Plasma may close your applications first, and they may ask you to save your work. Without an answer, it \
restarts after two minutes: only its notification can cancel that.
";
/// Without the delay: from a console, polkit wants a password for the desktop, which is not the
/// session in front of the user.
const GNOME_ON_ANOTHER_CONSOLE: &str = "
Restarting. The request goes to GNOME, which you have open on another console of this computer: what it asks shows \
there, not here. To go there, press Ctrl+Alt with F1, F2 or another function key. GNOME may name the applications that \
have unsaved work, and ask you to confirm. It may also ask for a password, and may restart even without an answer.
";
const KDE_ON_ANOTHER_CONSOLE: &str = "
Restarting. The request goes to KDE Plasma, which you have open on another console of this computer: what it asks shows \
there, not here. To go there, press Ctrl+Alt with F1, F2 or another function key. KDE Plasma may close your \
applications first, and they may ask you to save your work. It may also ask for a password, and may restart even \
without an answer: only its notification can cancel that.
";

#[test]
fn from_a_console_or_ssh_the_user_knows_where_the_open_desktop_asks() {
    for (desktop, name, by_console, by_ssh) in [
        ("GNOME", "GNOME", GNOME_ON_ANOTHER_CONSOLE, GNOME_BY_SSH),
        ("KDE", "KDE Plasma", KDE_ON_ANOTHER_CONSOLE, KDE_BY_SSH),
    ] {
        for (by_ssh, text) in [(false, by_console), (true, by_ssh)] {
            let restarts = from_elsewhere(desktop, by_ssh, DesktopAnswer::Restarts);
            let (_, output, _) = run_apply(None, &restarts, &["--yes"], "y\n");
            let save = format!(
                "\nSave your work before restarting, also in {name}, open on this computer.\n"
            );
            let (_, after) = output.split_once(&save).expect(&output);
            let (_, after) = after.split_once("Your answer [y/N]: ").unwrap();
            assert_eq!(after, text);
            assert!(!output.contains("closed at once"), "{output}");
            assert_eq!(restarts.asked_to_restart(), [desktop]);
            assert_eq!(restarts.restarts(), [Restart::Normal]);

            let cancelled = from_elsewhere(desktop, by_ssh, DesktopAnswer::Cancelled);
            let told = format!(
                "{text}\nNot restarted: it was cancelled in {name}, or an application prevented it. \
                 Do it when you are ready.\n"
            );
            assert_eq!(restart(&cancelled), told);
            assert_eq!(cancelled.asked_to_restart(), [desktop]);
            assert_eq!(cancelled.restarts(), []);
        }
    }
}

#[test]
fn asks_systemd_if_the_desktop_cannot_be_asked() {
    for desktop in ["GNOME", "KDE"] {
        for answer in [DesktopAnswer::Absent, DesktopAnswer::WithoutBus] {
            let computer = computer(desktop, answer);
            restart(&computer);
            assert_eq!(computer.asked_to_restart(), ["systemd"]);
            assert_eq!(computer.restarts(), [Restart::Normal]);
        }
    }
}

#[test]
fn does_not_go_around_a_desktop_that_refuses() {
    let computer = computer("GNOME", DesktopAnswer::LockedDown);
    let output = restart(&computer);
    let refused = "The computer did not restart (org.gnome.SessionManager.LockedDown: Logout has \
                   been locked down).";
    assert!(output.contains(refused), "{output}");
    assert_eq!(computer.asked_to_restart(), ["GNOME"]);
    assert_eq!(computer.restarts(), []);
}

#[test]
fn opens_the_firmware_settings_through_the_desktop() {
    for desktop in ["GNOME", "KDE"] {
        let accepted = computer(desktop, DesktopAnswer::Restarts);
        restart_into_firmware(&accepted);
        assert_eq!(accepted.asked_to_restart(), [desktop]);
        assert_eq!(accepted.restarts(), [Restart::FirmwareSettings]);

        let without_desktop = computer(desktop, DesktopAnswer::Absent);
        restart_into_firmware(&without_desktop);
        assert_eq!(without_desktop.asked_to_restart(), ["systemd"]);
        assert_eq!(without_desktop.restarts(), [Restart::FirmwareSettings]);
    }
}

#[test]
fn a_cancelled_restart_leaves_the_next_one_as_usual() {
    for desktop in ["GNOME", "KDE"] {
        let cancelled = computer(desktop, DesktopAnswer::Cancelled);
        let output = restart_into_firmware(&cancelled);
        assert!(output.contains("Not restarted: it was cancelled in"));
        assert!(!cancelled.next_restart_opens_firmware());
    }
    let refused = computer("GNOME", DesktopAnswer::Restarts).refusing_to_restart();
    let output = restart_into_firmware(&refused);
    assert!(output.contains("The computer did not restart (Operation inhibited by \"alice\")."));
    assert!(!refused.next_restart_opens_firmware());
}

#[test]
fn a_normal_restart_never_opens_the_firmware_settings_asked_for_earlier() {
    for desktop in ["GNOME", "KDE"] {
        let computer = computer(desktop, DesktopAnswer::Restarts).opening_firmware_next();
        restart(&computer);
        assert_eq!(computer.restarts(), [Restart::Normal]);
    }
}

#[test]
fn does_not_restart_without_the_firmware_settings_that_were_asked_for() {
    let computer = computer("GNOME", DesktopAnswer::Restarts).without_firmware_settings();
    let output = restart_into_firmware(&computer);
    let refused = "The computer did not restart (org.freedesktop.DBus.Error.NotSupported: \
                   Firmware does not support boot into firmware.).";
    assert!(output.contains(refused), "{output}");
    assert_eq!(computer.asked_to_restart(), [""; 0]);
    assert_eq!(computer.restarts(), []);
}

/// What Ctrl+C writes during the request.
fn interrupted(firmware_is_undone: Option<bool>, desktop: Option<RestartingDesktop>) -> String {
    let terminal = Some(Terminal { columns: 40 });
    let interrupted = Interrupted {
        firmware_is_undone,
        desktop,
    };
    let mut errors = Vec::new();
    interrupted_restart(&mut errors, terminal, &interrupted).unwrap();
    let told = String::from_utf8(errors).unwrap();
    assert!(told.lines().all(|line| line.len() <= 40), "{told}");
    told.replace('\n', " ").trim().into()
}

fn asked(desktop: Desktop, screen: Screen) -> Option<RestartingDesktop> {
    Some(RestartingDesktop { desktop, screen })
}

#[test]
fn an_interrupted_restart_into_the_firmware_may_still_take_place() {
    for (is_undone, firmware) in [
        (
            true,
            "Interrupted: the next restart does not open the firmware settings.",
        ),
        (
            false,
            "Interrupted, but the next restart may still open the firmware settings.",
        ),
    ] {
        for (desktop, restart) in [
            (
                asked(Desktop::Gnome, Screen::OfThisSession),
                "Your desktop may still restart this computer: to prevent that, cancel it there.",
            ),
            (None, "The request may still restart this computer now."),
            (
                asked(Desktop::Gnome, Screen::OtherConsole),
                "GNOME may still restart this computer: to prevent that, cancel it there. To go \
                 there, press Ctrl+Alt with F1, F2 or another function key.",
            ),
        ] {
            let told = interrupted(Some(is_undone), desktop);
            assert_eq!(told, format!("{firmware} {restart}"));
        }
    }
}

#[test]
fn an_interrupted_restart_may_still_take_place_in_a_desktop_open_elsewhere() {
    for (desktop, name) in [(Desktop::Gnome, "GNOME"), (Desktop::Kde, "KDE Plasma")] {
        assert_eq!(
            interrupted(None, asked(desktop, Screen::Distant)),
            format!(
                "Interrupted. {name} may still restart this computer: to prevent that, cancel it \
                 on the screen of this computer."
            )
        );
        assert_eq!(
            interrupted(None, asked(desktop, Screen::OtherConsole)),
            format!(
                "Interrupted. {name} may still restart this computer: to prevent that, cancel it \
                 there. To go there, press Ctrl+Alt with F1, F2 or another function key."
            )
        );
        // The user sees what it asks.
        assert_eq!(interrupted(None, asked(desktop, Screen::OfThisSession)), "");
    }
    // Without a desktop, Ctrl+C ends the request too.
    assert_eq!(interrupted(None, None), "");
}
