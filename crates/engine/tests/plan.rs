//! What the plan retains, excludes and in which order, on simulated machines.

mod fake_machine;

use std::io::ErrorKind;

use fake_machine::FakeMachine;
use pixodrome_engine::{
    Choices, Desktop, Detection, ExcludedReason, Mode, Plan, RetainedReason, Warning, analyse,
    compute_plan, load_catalogue,
};

/// A small catalogue: each modification is its identifier, its mode and the
/// fields that matter to the test.
fn catalogue(modifications: &[(&str, &str, &str)]) -> String {
    let mut source = String::from("format = 1\n");
    for (id, mode, fields) in modifications {
        source.push_str(&format!(
            "[[modification]]\nid = \"{id}\"\nmode = \"{mode}\"\ntitle = \"\"\nwindows = \"\"\nsummary = \"\"\ncommands = \"\"\n{fields}\n"
        ));
    }
    source
}

/// Computes the plan of a Fedora 45 machine with this desktop.
fn with_plan(source: &str, desktop: &str, check: impl FnOnce(&Plan)) {
    let analysis = analyse(&FakeMachine::fedora("45", desktop)).unwrap();
    let catalogue = load_catalogue(source).unwrap();
    check(&compute_plan(&catalogue, &analysis, &Choices::default()).unwrap());
}

fn retained<'a>(plan: &Plan<'a>) -> Vec<&'a str> {
    let ids = plan.retained.iter().map(|r| r.modification.id.as_str());
    ids.collect()
}

fn excluded<'a>(plan: &Plan<'a>) -> Vec<(&'a str, ExcludedReason)> {
    let reasons = plan.excluded.iter();
    reasons
        .map(|e| (e.modification.id.as_str(), e.reason.clone()))
        .collect()
}

#[test]
fn retains_each_mode_with_its_reason() {
    let catalogue = load_catalogue(
        r#"
        format = 1

        [[modification]]
        id = "repository"
        mode = "essential"
        title = "Repository"
        windows = "Software sources"
        summary = ""
        commands = "dnf install repository"

        [[modification]]
        id = "overlay"
        mode = "auto"
        title = "Overlay"
        windows = "RivaTuner"
        summary = ""
        commands = "dnf install overlay"

        [[modification]]
        id = "archives"
        mode = "optional"
        default = true
        title = "Archives"
        windows = "7-Zip"
        summary = ""
        commands = "dnf install 7zip"
        "#,
    )
    .unwrap();
    let analysis = analyse(&FakeMachine::fedora("45", "GNOME")).unwrap();

    let plan = compute_plan(&catalogue, &analysis, &Choices::default()).unwrap();

    let retained: Vec<_> = plan
        .retained
        .iter()
        .map(|r| {
            (
                r.modification.id.as_str(),
                r.modification.mode,
                r.reason.clone(),
            )
        })
        .collect();
    assert_eq!(
        retained,
        [
            ("repository", Mode::Essential, RetainedReason::Essential),
            ("overlay", Mode::Auto, RetainedReason::UsefulToEveryone),
            (
                "archives",
                Mode::Optional,
                RetainedReason::SelectedByDefault
            ),
        ]
    );
}

#[test]
fn keeps_only_the_modifications_of_the_desktop() {
    let source = catalogue(&[
        ("gsconnect", "auto", "desktops = [\"gnome\"]"),
        ("kde-connect", "auto", "desktops = [\"kde\"]"),
    ]);
    with_plan(&source, "GNOME", |plan| {
        assert_eq!(retained(plan), ["gsconnect"]);
        assert_eq!(
            plan.retained[0].reason,
            RetainedReason::MadeForDesktop(Desktop::Gnome)
        );
        let desktops = vec![Desktop::Kde];
        assert_eq!(
            excluded(plan),
            [("kde-connect", ExcludedReason::OtherDesktop { desktops })]
        );
    });
    with_plan(&source, "KDE", |plan| {
        assert_eq!(retained(plan), ["kde-connect"]);
        let desktops = vec![Desktop::Gnome];
        assert_eq!(
            excluded(plan),
            [("gsconnect", ExcludedReason::OtherDesktop { desktops })]
        );
    });
}

/// Each session without GNOME nor KDE Plasma: what it announces, what is installed, whose
/// modifications come, and what the user has to know.
#[test]
fn keeps_what_suits_every_desktop_without_the_one_of_the_session() {
    let source = catalogue(&[
        ("codecs", "auto", ""),
        ("gsconnect", "auto", "desktops = [\"gnome\"]"),
        ("kde-connect", "auto", "desktops = [\"kde\"]"),
    ]);
    let (gnome, kde) = (Desktop::Gnome, Desktop::Kde);
    let untested = |installed: &[Desktop]| {
        Some(Warning::UntestedDesktop {
            found: "XFCE".into(),
            installed: installed.into(),
        })
    };
    let no_desktop = |installed: &[Desktop]| {
        Some(Warning::NoDesktop {
            installed: installed.into(),
        })
    };
    for (announced, installed, own, warning) in [
        (Some("XFCE"), &[][..], None, untested(&[])),
        (Some("XFCE"), &["gnome"], None, untested(&[gnome])),
        (Some("XFCE"), &["plasma"], None, untested(&[kde])),
        (
            Some("XFCE"),
            &["gnome", "plasma"],
            None,
            untested(&[gnome, kde]),
        ),
        (None, &["gnome"], Some("gsconnect"), None),
        (None, &["plasma"], Some("kde-connect"), None),
        (None, &["gnome", "plasma"], None, no_desktop(&[gnome, kde])),
        (None, &[], None, no_desktop(&[])),
    ] {
        let machine = FakeMachine::fedora("45", "GNOME")
            .env("XDG_CURRENT_DESKTOP", announced)
            .with_desktops(installed);
        let analysis = analyse(&machine).unwrap();
        let catalogue = load_catalogue(&source).unwrap();
        let plan = compute_plan(&catalogue, &analysis, &Choices::default()).unwrap();

        let case = format!("{announced:?}, {installed:?}");
        let expected: Vec<_> = ["codecs"].into_iter().chain(own).collect();
        assert_eq!(retained(&plan), expected, "{case}");
        for (id, reason) in excluded(&plan) {
            let desktops = vec![if id == "gsconnect" { gnome } else { kde }];
            assert_eq!(reason, ExcludedReason::OtherDesktop { desktops }, "{case}");
        }
        assert_eq!(plan.warnings, Vec::from_iter(warning), "{case}");
    }
}

#[test]
fn excludes_an_optional_modification_that_is_not_selected_at_first() {
    let source = catalogue(&[("steam", "optional", "default = false")]);
    with_plan(&source, "GNOME", |plan| {
        assert!(plan.retained.is_empty());
        assert_eq!(excluded(plan), [("steam", ExcludedReason::NotSelected)]);
    });
}

#[test]
fn excludes_what_depends_on_an_undetermined_detection() {
    for (fields, detections) in [
        ("when = [\"btrfs\"]", vec![Detection::Btrfs]),
        (
            "when_any = [\"gpu-amd\", \"gpu-nvidia-current\"]",
            vec![Detection::GpuAmd, Detection::GpuNvidiaCurrent],
        ),
        ("when_none = [\"unknown-mok\"]", vec![Detection::UnknownMok]),
    ] {
        let source = catalogue(&[
            ("key", "optional", "default = false"),
            ("some", "auto", fields),
        ]);
        with_plan(&source, "KDE", |plan| {
            assert!(plan.retained.is_empty(), "{fields}");
            assert_eq!(
                excluded(plan)[1..],
                [("some", ExcludedReason::Undetermined { detections })]
            );
        });
    }
}

#[test]
fn follows_what_the_machine_has_and_lacks() {
    let source = catalogue(&[
        ("all", "auto", "when = [\"uefi\"]"),
        ("any", "auto", "when_any = [\"gpu-amd\", \"uefi\"]"),
        ("none", "auto", "when_none = [\"uefi\"]"),
        ("open", "auto", "when = [\"uefi\", \"gpu-amd\"]"),
    ]);
    let plan_of = |machine: FakeMachine, check: &dyn Fn(&Plan)| {
        let analysis = analyse(&machine).unwrap();
        let catalogue = load_catalogue(&source).unwrap();
        check(&compute_plan(&catalogue, &analysis, &Choices::default()).unwrap());
    };
    let uefi = || vec![Detection::Uefi];
    let undetermined = |detections: &[Detection]| ExcludedReason::Undetermined {
        detections: detections.into(),
    };
    const EFI: &str = "/sys/firmware/efi";

    plan_of(FakeMachine::fedora("45", "GNOME"), &|plan| {
        assert_eq!(retained(plan), ["all", "any"]);
        let detections = uefi();
        assert_eq!(
            plan.retained[0].reason,
            RetainedReason::Detected { detections }
        );
        let detections = uefi();
        assert_eq!(
            excluded(plan),
            [
                (
                    "none",
                    ExcludedReason::RuledOut {
                        detections,
                        lifted_by: None
                    }
                ),
                ("open", undetermined(&[Detection::GpuAmd])),
            ]
        );
    });

    let legacy = FakeMachine::fedora("45", "GNOME").unreadable_dir(EFI, ErrorKind::NotFound);
    plan_of(legacy, &|plan| {
        assert_eq!(retained(plan), ["none"]);
        let absent = || ExcludedReason::NotDetected { detections: uefi() };
        assert_eq!(
            excluded(plan),
            [
                ("all", absent()),
                ("any", undetermined(&[Detection::GpuAmd])),
                ("open", absent()),
            ]
        );
    });

    let hidden =
        FakeMachine::fedora("45", "GNOME").unreadable_dir(EFI, ErrorKind::PermissionDenied);
    plan_of(hidden, &|plan| {
        assert!(plan.retained.is_empty());
        assert_eq!(excluded(plan)[0], ("all", undetermined(&uefi())));
    });
}

#[test]
fn keeps_the_order_of_the_file_where_prerequisites_come_first() {
    let source = catalogue(&[
        ("fonts", "auto", ""),
        ("update", "essential", ""),
        ("flathub", "auto", "requires = [\"update\"]"),
        ("app", "auto", "requires = [\"flathub\"]"),
        ("overlay", "auto", ""),
    ]);
    with_plan(&source, "GNOME", |plan| {
        assert_eq!(
            retained(plan),
            ["fonts", "update", "flathub", "app", "overlay"]
        );
    });
}

#[test]
fn excludes_what_lacks_a_prerequisite() {
    let source = catalogue(&[
        ("driver", "auto", "when = [\"gpu-amd\"]"),
        ("update", "essential", ""),
        ("compute", "auto", "requires = [\"update\", \"driver\"]"),
        ("tuning", "auto", "requires = [\"compute\"]"),
    ]);
    with_plan(&source, "GNOME", |plan| {
        assert_eq!(retained(plan), ["update"]);
        let missing = |id: &str| ExcludedReason::MissingPrerequisites {
            missing: vec![id.into()],
        };
        assert_eq!(
            excluded(plan)[1..],
            [
                ("compute", missing("driver")),
                ("tuning", missing("compute"))
            ]
        );
    });
}

#[test]
fn needs_only_one_of_the_alternative_prerequisites() {
    let settings = ("settings", "auto", "requires_any = [\"lto\", \"gcc\"]");
    let lto = ("lto", "auto", "when = [\"gpu-amd\"]");

    let source = catalogue(&[lto, ("gcc", "auto", ""), settings]);
    with_plan(&source, "GNOME", |plan| {
        assert_eq!(retained(plan), ["gcc", "settings"]);
    });

    let source = catalogue(&[lto, ("gcc", "optional", "default = false"), settings]);
    with_plan(&source, "GNOME", |plan| {
        assert!(plan.retained.is_empty());
        let candidates = vec!["lto".into(), "gcc".into()];
        assert_eq!(
            excluded(plan)[2],
            (
                "settings",
                ExcludedReason::NoAlternativePrerequisite { candidates }
            )
        );
    });
}
