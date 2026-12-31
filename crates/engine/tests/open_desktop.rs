//! GNOME or KDE Plasma open in another session of the same user, seen from a console or by SSH.

mod fake_machine;

use std::io;

use fake_machine::FakeMachine;
use pixodrome_engine::{Desktop, OPEN_DESKTOP_CHECK, desktop_open_elsewhere};

/// What a console or SSH finds, as logind and the bus answered in containers of Fedora 44 and 45,
/// on 31/12/2026.
fn found(answer: &str) -> Option<Desktop> {
    let machine = FakeMachine::fedora("45", "GNOME")
        .env("XDG_CURRENT_DESKTOP", None)
        .with_desktops(&["gnome", "plasma"])
        .printing_command(OPEN_DESKTOP_CHECK, answer);
    desktop_open_elsewhere(&machine)
}

const SSH: &str = "Type=tty Class=user State=active\nType=unspecified Class=manager State=active\n";
const SCREEN: &str = "Type=wayland Class=user State=online\n";

#[test]
fn finds_the_desktop_of_a_session_on_the_screen() {
    let open = |owners: &str| found(&format!("{SSH}{SCREEN}{owners}"));
    let gnome = "org.gnome.SessionManager GNOME\n";
    assert_eq!(open(gnome), Some(Desktop::Gnome));
    let classic = "org.gnome.SessionManager GNOME-Classic:GNOME\n";
    assert_eq!(open(classic), Some(Desktop::Gnome));
    assert_eq!(open("org.kde.ksmserver KDE\n"), Some(Desktop::Kde));
    let x11 = format!("Type=x11 Class=user State=active\n{SSH}org.kde.ksmserver KDE\n");
    assert_eq!(found(&x11), Some(Desktop::Kde));
}

#[test]
fn finds_none_once_the_session_is_closed() {
    // KDE Plasma ended by force leaves its programs, as long as SSH is connected.
    assert_eq!(found(&format!("{SSH}org.kde.ksmserver KDE\n")), None);
    let closing = "Type=wayland Class=user State=closing\n";
    assert_eq!(
        found(&format!("{SSH}{closing}org.kde.ksmserver KDE\n")),
        None
    );
    assert_eq!(found(SSH), None);
}

#[test]
fn another_desktop_is_not_taken_for_gnome() {
    let open = |owners: &str| found(&format!("{SSH}{SCREEN}{owners}"));
    // Without this program on the bus: Xfce.
    assert_eq!(open(""), None);
    for other in ["X-Cinnamon", "MATE", "Budgie:GNOME", ""] {
        let owner = format!("org.gnome.SessionManager {other}\n");
        assert_eq!(open(&owner), None, "{other}");
    }
}

#[test]
fn without_an_answer_there_is_none() {
    assert_eq!(found(""), None);
    let machine = FakeMachine::fedora("45", "GNOME")
        .env("XDG_CURRENT_DESKTOP", None)
        .failing_command(OPEN_DESKTOP_CHECK, io::ErrorKind::TimedOut);
    assert_eq!(desktop_open_elsewhere(&machine), None);
}

/// Its own applications would be closed without asking anything.
#[test]
fn a_session_of_a_desktop_never_looks_elsewhere() {
    for desktop in ["GNOME", "KDE", "XFCE"] {
        let machine = FakeMachine::fedora("45", desktop).with_open_desktop("GNOME");
        assert_eq!(desktop_open_elsewhere(&machine), None, "{desktop}");
    }
}
