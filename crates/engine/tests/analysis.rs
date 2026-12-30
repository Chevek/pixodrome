//! Which machines are supported, and why the others are refused.

mod fake_machine;

use std::io::ErrorKind;

use fake_machine::FakeMachine;
use pixodrome_engine::{Desktop, Refusal, analyse};

#[test]
fn recognises_the_supported_versions_and_desktops() {
    for (version, variable, desktop) in [
        ("44", "GNOME", Desktop::Gnome),
        ("45", "GNOME", Desktop::Gnome),
        ("45", "GNOME-Classic:GNOME", Desktop::Gnome),
        ("44", "KDE", Desktop::Kde),
        ("45", "KDE", Desktop::Kde),
    ] {
        let analysis = analyse(&FakeMachine::fedora(version, variable)).unwrap();
        assert_eq!(analysis.desktop, desktop, "{variable}");
        assert_eq!(analysis.fedora.to_string(), version);
    }
}

#[test]
fn accepts_a_quoted_version() {
    let machine = FakeMachine::fedora("\"45\"", "KDE");
    assert_eq!(analyse(&machine).unwrap().fedora, 45);
}

#[test]
fn refuses_fedora_atomic() {
    let machine = FakeMachine::fedora("45", "GNOME").file("/run/ostree-booted", "");
    assert_eq!(analyse(&machine).unwrap_err(), Refusal::FedoraAtomic);
}

/// Each one asks something else of the user: another Fedora, or another Pixodrome.
#[test]
fn tells_a_fedora_that_is_too_old_from_one_that_is_too_recent() {
    let refusal = |version| analyse(&FakeMachine::fedora(version, "GNOME")).unwrap_err();
    for version in ["9", "43"] {
        let found = version.into();
        assert_eq!(refusal(version), Refusal::VersionTooOld { found });
    }
    for version in ["46", "\"46\"", "100"] {
        let found = version.trim_matches('"').into();
        assert_eq!(refusal(version), Refusal::VersionTooRecent { found });
    }
}

#[test]
fn does_not_guess_from_a_version_that_it_cannot_read() {
    for version in ["rawhide", "46.1", "+46", "-1", "", "99999999999"] {
        assert_eq!(
            analyse(&FakeMachine::fedora(version, "GNOME")).unwrap_err(),
            Refusal::UnknownVersion {
                found: Some(version.into())
            }
        );
    }
    let machine = FakeMachine::fedora("45", "GNOME").file("/etc/os-release", "ID=fedora\n");
    assert_eq!(
        analyse(&machine).unwrap_err(),
        Refusal::UnknownVersion { found: None }
    );
}

/// The user is told to update Pixodrome, not to open another desktop.
#[test]
fn a_fedora_that_is_too_recent_is_refused_before_its_desktop() {
    let found = "46".into();
    assert_eq!(
        analyse(&FakeMachine::fedora("46", "XFCE")).unwrap_err(),
        Refusal::VersionTooRecent { found }
    );
}

#[test]
fn refuses_another_distribution_even_derived_from_fedora() {
    let machine = FakeMachine::fedora("45", "KDE").file(
        "/etc/os-release",
        "ID=nobara\nID_LIKE=\"fedora\"\nVERSION_ID=45\n",
    );
    assert_eq!(
        analyse(&machine).unwrap_err(),
        Refusal::NotFedora {
            found: Some("nobara".into())
        }
    );
}

#[test]
fn refuses_another_desktop() {
    // Budgie also announces GNOME, whose components it reuses.
    for desktop in ["XFCE", "Budgie:GNOME", "X-Cinnamon"] {
        assert_eq!(
            analyse(&FakeMachine::fedora("45", desktop)).unwrap_err(),
            Refusal::UnsupportedDesktop {
                found: Some(desktop.into())
            }
        );
    }
}

#[test]
fn refuses_a_session_without_desktop() {
    for value in [None, Some("")] {
        let machine = FakeMachine::fedora("45", "GNOME").env("XDG_CURRENT_DESKTOP", value);
        assert_eq!(
            analyse(&machine).unwrap_err(),
            Refusal::UnsupportedDesktop { found: None }
        );
    }
}

#[test]
fn refuses_a_machine_it_cannot_identify() {
    for path in ["/etc/os-release", "/run/ostree-booted"] {
        let machine =
            FakeMachine::fedora("45", "GNOME").unreadable(path, ErrorKind::PermissionDenied);
        assert_eq!(analyse(&machine).unwrap_err(), Refusal::Unreadable { path });
    }
}

#[test]
#[should_panic(expected = "unexpected access to the file /etc/os-release")]
fn the_fake_machine_fails_on_an_undescribed_file() {
    let _ = analyse(&FakeMachine::default());
}

#[test]
#[should_panic(expected = "unexpected access to the variable XDG_CURRENT_DESKTOP")]
fn the_fake_machine_fails_on_an_undescribed_variable() {
    let machine = FakeMachine::default()
        .file("/etc/os-release", "ID=fedora\nVERSION_ID=45\n")
        .unreadable("/run/ostree-booted", ErrorKind::NotFound);
    let _ = analyse(&machine);
}
