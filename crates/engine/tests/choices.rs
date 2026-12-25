//! What the choices of the user change in the plan, on simulated machines.

mod fake_machine;

use fake_machine::FakeMachine;
use pixodrome_engine::{
    Analysis, Catalogue, ChoiceError, Choices, ExcludedReason, Plan, RetainedReason, analyse,
    compute_plan, load_catalogue,
};

/// A small catalogue: each modification is its identifier, its mode and the
/// fields that matter to the test. An optional one is not selected at first,
/// unless the fields say so.
fn catalogue(modifications: &[(&str, &str, &str)]) -> Catalogue {
    let mut source = String::from("format = 1\n");
    for (id, mode, fields) in modifications {
        let default = match *mode {
            "optional" if !fields.contains("default") => "default = false",
            _ => "",
        };
        source.push_str(&format!(
            "[[modification]]\nid = \"{id}\"\nmode = \"{mode}\"\ntitle = \"\"\nwindows = \"\"\nsummary = \"\"\ncommands = \"\"\n{default}\n{fields}\n"
        ));
    }
    load_catalogue(&source).unwrap()
}

/// A Fedora 45 machine with GNOME and UEFI.
fn analysis() -> Analysis {
    analyse(&FakeMachine::fedora("45", "GNOME")).unwrap()
}

fn choices(added: &[&str], refused: &[&str]) -> Choices {
    let owned = |ids: &[&str]| ids.iter().map(|id| id.to_string()).collect();
    Choices {
        added: owned(added),
        refused: owned(refused),
    }
}

fn plan<'a>(catalogue: &'a Catalogue, added: &[&str], refused: &[&str]) -> Plan<'a> {
    compute_plan(catalogue, &analysis(), &choices(added, refused)).unwrap()
}

fn retained<'a>(plan: &Plan<'a>) -> Vec<(&'a str, RetainedReason)> {
    let retained = plan.retained.iter();
    retained
        .map(|r| (r.modification.id.as_str(), r.reason.clone()))
        .collect()
}

fn retained_ids<'a>(plan: &Plan<'a>) -> Vec<&'a str> {
    let retained = plan.retained.iter();
    retained.map(|r| r.modification.id.as_str()).collect()
}

fn excluded<'a>(plan: &Plan<'a>) -> Vec<(&'a str, ExcludedReason)> {
    let excluded = plan.excluded.iter();
    excluded
        .map(|e| (e.modification.id.as_str(), e.reason.clone()))
        .collect()
}

fn required_by(choice: &str) -> RetainedReason {
    RetainedReason::RequiredBy {
        choice: choice.into(),
    }
}

#[test]
fn an_added_modification_brings_its_prerequisites() {
    let catalogue = catalogue(&[
        ("update", "essential", ""),
        ("flathub", "auto", "requires = [\"update\"]"),
        ("terra", "optional", ""),
        ("wine", "optional", "requires = [\"terra\"]"),
        (
            "steam",
            "optional",
            "requires = [\"wine\", \"flathub\", \"update\"]",
        ),
    ]);

    assert_eq!(
        retained_ids(&plan(&catalogue, &[], &[])),
        ["update", "flathub"]
    );
    assert_eq!(
        retained(&plan(&catalogue, &["steam"], &[])),
        [
            ("update", RetainedReason::Essential),
            ("flathub", RetainedReason::UsefulToEveryone),
            ("terra", required_by("steam")),
            ("wine", required_by("steam")),
            ("steam", RetainedReason::Chosen),
        ]
    );
}

#[test]
fn an_alternative_prerequisite_already_retained_is_enough() {
    let tool = ("tool", "optional", "requires_any = [\"lto\", \"gcc\"]");
    let lto = ("lto", "optional", "");

    // Retained on its own.
    let source = catalogue(&[lto, ("gcc", "auto", ""), tool]);
    assert_eq!(
        retained(&plan(&source, &["tool"], &[])),
        [
            ("gcc", RetainedReason::UsefulToEveryone),
            ("tool", RetainedReason::Chosen),
        ]
    );

    // Added by the user, even after the tool.
    let source = catalogue(&[lto, ("gcc", "optional", ""), tool]);
    assert_eq!(
        retained(&plan(&source, &["tool", "gcc"], &[])),
        [
            ("gcc", RetainedReason::Chosen),
            ("tool", RetainedReason::Chosen),
        ]
    );
}

#[test]
fn without_any_the_first_possible_alternative_is_added() {
    let source = catalogue(&[
        ("base", "optional", ""),
        ("absent", "optional", "when_none = [\"uefi\"]"),
        ("orphan", "optional", "requires = [\"absent\"]"),
        ("gcc", "optional", "requires = [\"base\"]"),
        ("lts", "optional", ""),
        (
            "tool",
            "optional",
            "requires_any = [\"absent\", \"orphan\", \"gcc\", \"lts\"]",
        ),
    ]);
    let plan = plan(&source, &["tool"], &[]);
    assert_eq!(
        retained(&plan),
        [
            ("base", required_by("tool")),
            ("gcc", required_by("tool")),
            ("tool", RetainedReason::Chosen),
        ]
    );
}

#[test]
fn an_addition_that_the_machine_cannot_receive_stays_excluded() {
    let source = catalogue(&[
        ("base", "optional", ""),
        ("absent", "optional", "when_none = [\"uefi\"]"),
        ("tool", "optional", "requires = [\"base\", \"absent\"]"),
    ]);
    let plan = plan(&source, &["absent", "tool"], &[]);
    // Nothing is brought for an addition that cannot be followed.
    assert!(plan.retained.is_empty());
    let reasons = excluded(&plan);
    assert!(matches!(reasons[1].1, ExcludedReason::RuledOut { .. }));
    // The other prerequisite would come: it does not keep it out.
    let missing = vec!["absent".into()];
    assert_eq!(
        reasons[2].1,
        ExcludedReason::MissingPrerequisites { missing }
    );
}

#[test]
fn a_preselection_never_brings_an_optional_modification() {
    for mode in ["auto", "optional"] {
        for link in ["requires", "requires_any"] {
            let default = if mode == "optional" {
                "default = true"
            } else {
                ""
            };
            let source = catalogue(&[
                ("driver", "optional", ""),
                ("cuda", mode, &format!("{default}\n{link} = [\"driver\"]")),
            ]);
            assert!(plan(&source, &[], &[]).retained.is_empty(), "{mode} {link}");
            // It follows once the user adds the driver.
            let plan = plan(&source, &["driver"], &[]);
            assert_eq!(retained_ids(&plan), ["driver", "cuda"]);
        }
    }
}

fn incompatible(with: &str) -> ExcludedReason {
    ExcludedReason::Incompatible {
        with: vec![with.into()],
    }
}

#[test]
fn between_incompatible_preselections_the_first_wins() {
    let source = catalogue(&[
        ("a", "auto", "conflicts = [\"b\"]"),
        ("b", "auto", "conflicts = [\"a\"]"),
    ]);
    let plan = plan(&source, &[], &[]);
    assert_eq!(retained_ids(&plan), ["a"]);
    assert_eq!(excluded(&plan), [("b", incompatible("a"))]);
}

#[test]
fn a_choice_wins_over_incompatible_preselections() {
    let source = catalogue(&[
        ("driver", "auto", "conflicts = [\"entry\"]"),
        ("cuda", "auto", "requires = [\"driver\"]"),
        (
            "kernel",
            "optional",
            "default = true\nconflicts = [\"signed\"]",
        ),
        ("signed", "optional", "conflicts = [\"kernel\"]"),
        (
            "entry",
            "optional",
            "requires = [\"signed\"]\nconflicts = [\"driver\"]",
        ),
    ]);
    assert_eq!(
        retained_ids(&plan(&source, &[], &[])),
        ["driver", "cuda", "kernel"]
    );

    let plan = plan(&source, &["entry"], &[]);
    assert_eq!(retained_ids(&plan), ["signed", "entry"]);
    let missing = vec!["driver".into()];
    assert_eq!(
        excluded(&plan),
        [
            ("driver", incompatible("entry")),
            ("cuda", ExcludedReason::MissingPrerequisites { missing }),
            // The choice needs `signed`, which wins with it.
            ("kernel", incompatible("signed")),
        ]
    );
}

#[test]
fn nothing_wins_over_an_essential_modification() {
    let source = catalogue(&[
        ("update", "essential", "conflicts = [\"freeze\"]"),
        ("freeze", "optional", "conflicts = [\"update\"]"),
    ]);
    let plan = plan(&source, &["freeze"], &[]);
    assert_eq!(retained_ids(&plan), ["update"]);
    assert_eq!(excluded(&plan), [("freeze", incompatible("update"))]);
}

#[test]
fn a_refused_modification_is_excluded_with_those_that_depend_on_it() {
    let source = catalogue(&[
        ("flathub", "auto", ""),
        ("store", "auto", "requires = [\"flathub\"]"),
        ("theme", "auto", "requires_any = [\"store\"]"),
        ("absent", "auto", "when_none = [\"uefi\"]"),
        ("fonts", "auto", "conflicts = [\"other-fonts\"]"),
        ("other-fonts", "auto", "conflicts = [\"fonts\"]"),
    ]);
    let plan = plan(&source, &[], &["flathub", "absent", "fonts"]);
    // What the refused one kept out comes back.
    assert_eq!(retained_ids(&plan), ["other-fonts"]);
    let reasons = excluded(&plan);
    assert_eq!(reasons[0], ("flathub", ExcludedReason::Refused));
    let missing = vec!["flathub".into()];
    assert_eq!(
        reasons[1],
        ("store", ExcludedReason::MissingPrerequisites { missing })
    );
    let candidates = vec!["store".into()];
    assert_eq!(
        reasons[2],
        (
            "theme",
            ExcludedReason::NoAlternativePrerequisite { candidates }
        )
    );
    assert!(matches!(reasons[3].1, ExcludedReason::RuledOut { .. }));
    assert_eq!(reasons[4], ("fonts", ExcludedReason::Refused));
}

#[test]
fn another_alternative_replaces_one_that_the_choices_forbid() {
    let source = catalogue(&[
        ("lto", "auto", "conflicts = [\"signed\"]"),
        ("base", "optional", "conflicts = [\"signed\"]"),
        ("gcc", "optional", "requires = [\"base\"]"),
        ("lts", "optional", ""),
        (
            "tool",
            "optional",
            "requires_any = [\"lto\", \"gcc\", \"lts\"]",
        ),
        ("signed", "optional", "conflicts = [\"lto\", \"base\"]"),
    ]);
    let refused = plan(&source, &["tool"], &["lto"]);
    assert_eq!(retained_ids(&refused), ["base", "gcc", "tool"]);
    // `lto` is incompatible, and `gcc` needs something that is.
    let incompatible = plan(&source, &["tool", "signed"], &[]);
    assert_eq!(retained_ids(&incompatible), ["lts", "tool", "signed"]);
}

#[test]
fn choices_that_cannot_be_followed_are_errors_that_name_the_modifications() {
    let source = catalogue(&[
        ("update", "essential", ""),
        ("driver", "optional", "conflicts = [\"entry\"]"),
        ("cuda", "optional", "requires = [\"driver\"]"),
        ("tuning", "optional", "requires_any = [\"cuda\"]"),
        ("entry", "optional", "conflicts = [\"driver\"]"),
    ]);
    let error = |added: &[&str], refused: &[&str]| {
        compute_plan(&source, &analysis(), &choices(added, refused)).unwrap_err()
    };
    let id = String::from;

    assert_eq!(
        error(&["entry", "driver"], &[]),
        ChoiceError::Incompatible {
            choices: [id("entry"), id("driver")],
            conflict: [id("entry"), id("driver")],
        }
    );
    // The conflict comes from what a choice needs.
    assert_eq!(
        error(&["tuning", "entry"], &[]),
        ChoiceError::Incompatible {
            choices: [id("entry"), id("tuning")],
            conflict: [id("entry"), id("driver")],
        }
    );
    for (choice, prerequisite) in [("cuda", "driver"), ("tuning", "driver"), ("tuning", "cuda")] {
        assert_eq!(
            error(&[choice], &[prerequisite]),
            ChoiceError::PrerequisiteRefused {
                choice: id(choice),
                prerequisite: id(prerequisite),
            }
        );
    }
    assert_eq!(
        error(&["cuda"], &["cuda"]),
        ChoiceError::AddedAndRefused { id: id("cuda") }
    );
    assert_eq!(
        error(&[], &["update"]),
        ChoiceError::EssentialRefused { id: id("update") }
    );
    assert_eq!(
        error(&["typo"], &[]),
        ChoiceError::Unknown { id: id("typo") }
    );
    assert_eq!(
        error(&[], &["typo"]),
        ChoiceError::Unknown { id: id("typo") }
    );
}
