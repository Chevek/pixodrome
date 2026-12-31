//! Which machines are supported, and why the others are refused.

mod fake_machine;

use std::io::ErrorKind;

use fake_machine::FakeMachine;
use pixodrome_engine::{Date, Desktop, Refusal, analyse, session_desktop};

fn date(text: &str) -> Date {
    text.to_owned().try_into().unwrap()
}

#[test]
fn recognises_the_supported_versions_and_desktops() {
    for (version, variable, desktop) in [
        ("44", "GNOME", Desktop::Gnome),
        ("45", "GNOME", Desktop::Gnome),
        ("45", "GNOME-Classic:GNOME", Desktop::Gnome),
        ("44", "KDE", Desktop::Kde),
        ("45", "KDE", Desktop::Kde),
    ] {
        let machine = FakeMachine::fedora(version, variable);
        let analysis = analyse(&machine).unwrap();
        assert_eq!(analysis.desktop, Some(desktop), "{variable}");
        assert_eq!(session_desktop(&machine), Some(desktop), "{variable}");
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

/// The user is told to update Pixodrome, whatever the desktop.
#[test]
fn a_fedora_that_is_too_recent_is_refused_before_its_desktop() {
    let found = "46".into();
    assert_eq!(
        analyse(&FakeMachine::fedora("46", "XFCE")).unwrap_err(),
        Refusal::VersionTooRecent { found }
    );
}

/// Its date may be a little early, so nothing is refused at once.
#[test]
fn refuses_a_fedora_from_the_31st_day_after_its_end_of_life() {
    let fedora = |days| FakeMachine::fedora("44", "GNOME").end_of_life_in(days);
    for days in [31, 30, 0, -30] {
        assert!(analyse(&fedora(days)).is_ok(), "{days}");
    }
    for (days, today) in [(-31, "2027-06-19"), (-400, "2028-06-22")] {
        assert_eq!(
            analyse(&fedora(days)).unwrap_err(),
            Refusal::PastEndOfLife {
                fedora: 44,
                end: date("2027-05-19"),
                today: date(today),
            }
        );
    }
}

/// The clock is described nowhere: asking for it would fail.
#[test]
fn a_date_that_it_cannot_read_holds_nothing_back() {
    for line in [
        "",
        "SUPPORT_END=",
        "SUPPORT_END=soon",
        "SUPPORT_END=2020-13-01",
        "SUPPORT_END=2021-02-29",
        "SUPPORT_END=2020-1-1",
        "SUPPORT_END=2020-01-001",
        "SUPPORT_END=20200101",
        "SUPPORT_END=2020-+1-01",
        "SUPPORT_END=2020-01-01T00",
    ] {
        let os_release = format!("ID=fedora\nVERSION_ID=44\n{line}\n");
        let machine = FakeMachine::fedora("44", "GNOME").file("/etc/os-release", &os_release);
        assert!(analyse(&machine).is_ok(), "{line}");
    }
}

#[test]
fn reads_each_day_that_exists() {
    // From `date -u -d DAY +%s`, and `date -u -d 'DAY + 31 days' +%F`.
    for (end, seconds, today) in [
        ("2027-12-08", 1_828_224_000, "2028-01-08"),
        ("\"2028-01-30\"", 1_832_803_200, "2028-03-01"),
        ("2028-02-29", 1_835_395_200, "2028-03-31"),
        ("2000-02-29", 951_782_400, "2000-03-31"),
    ] {
        let os_release = format!("ID=fedora\nVERSION_ID=45\nSUPPORT_END={end}\n");
        let machine = |seconds| {
            FakeMachine::fedora("45", "KDE")
                .file("/etc/os-release", &os_release)
                .at(seconds)
        };
        let refused_from = seconds + 31 * 86_400;
        assert!(analyse(&machine(refused_from - 1)).is_ok(), "{end}");
        assert_eq!(
            analyse(&machine(refused_from)).unwrap_err(),
            Refusal::PastEndOfLife {
                fedora: 45,
                end: date(end.trim_matches('"')),
                today: date(today),
            }
        );
    }
}

/// One refusal at a time, and the version comes first. Then the end of life.
#[test]
fn an_unsupported_version_is_refused_before_its_end_of_life() {
    let refusal = |version, desktop| {
        analyse(&FakeMachine::fedora(version, desktop).end_of_life_in(-31)).unwrap_err()
    };
    let found = "43".into();
    assert_eq!(refusal("43", "GNOME"), Refusal::VersionTooOld { found });
    let found = "46".into();
    assert_eq!(refusal("46", "GNOME"), Refusal::VersionTooRecent { found });
    let past = refusal("45", "XFCE");
    assert!(
        matches!(past, Refusal::PastEndOfLife { fedora: 45, .. }),
        "{past:?}"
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

/// The session decides alone: an installed desktop is only named.
#[test]
fn accepts_another_desktop_without_taking_an_installed_one() {
    // Budgie also announces GNOME, whose components it reuses.
    for desktop in ["XFCE", "Budgie:GNOME", "X-Cinnamon"] {
        for installed in [&[][..], &["gnome"], &["gnome", "plasma"]] {
            let machine = FakeMachine::fedora("45", desktop).with_desktops(installed);
            assert_eq!(analyse(&machine).unwrap().desktop, None, "{desktop}");
            assert_eq!(session_desktop(&machine), None);
        }
    }
}

#[test]
fn takes_the_only_installed_desktop_in_a_session_without_one() {
    for (installed, expected) in [
        (&["gnome"][..], Some(Desktop::Gnome)),
        // Fedora also installs the session of GNOME Classic, and others install theirs.
        (&["gnome", "gnome-classic", "sway"], Some(Desktop::Gnome)),
        (&["plasma"], Some(Desktop::Kde)),
        (&["gnome", "plasma"], None),
        (&["sway"], None),
        (&[], None),
    ] {
        for value in [None, Some("")] {
            let machine = FakeMachine::fedora("45", "GNOME")
                .env("XDG_CURRENT_DESKTOP", value)
                .with_desktops(installed);
            assert_eq!(
                analyse(&machine).unwrap().desktop,
                expected,
                "{installed:?}"
            );
            // Installed, but perhaps not open.
            assert_eq!(session_desktop(&machine), None);
        }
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
