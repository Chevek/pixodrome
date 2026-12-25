//! How the plan settles the groups of exclusive choices and brings what is
//! applied on demand, on simulated machines and with small catalogues.

mod fake_machine;

use fake_machine::FakeMachine;
use pixodrome_engine::{
    Analysis, Catalogue, ChoiceError, Choices, Detection, ExcludedReason, Plan, RetainedReason,
    Warning, analyse, compute_plan, load_catalogue,
};

/// A small catalogue: each modification is its identifier, its mode and the
/// fields that matter to the test. An optional one is not selected at first,
/// unless the fields say so.
fn catalogue(modifications: &[(&str, &str, &str)]) -> Catalogue {
    let mut source = String::from("format = 1\n");
    for (id, mode, fields) in modifications {
        let default = match *mode {
            "optional" if !fields.contains("default =") => "default = false",
            _ => "",
        };
        source.push_str(&format!(
            "[[modification]]\nid = \"{id}\"\nmode = \"{mode}\"\ntitle = \"\"\nwindows = \"\"\nsummary = \"\"\ncommands = \"\"\n{default}\n{fields}\n"
        ));
    }
    load_catalogue(&source).unwrap()
}

/// A Fedora 45 machine with GNOME and UEFI.
fn fedora() -> FakeMachine {
    FakeMachine::fedora("45", "GNOME")
}

fn analysis(machine: &FakeMachine, catalogue: &Catalogue) -> Analysis {
    let mut analysis = analyse(machine).unwrap();
    analysis.check_states(machine, catalogue);
    analysis
}

fn choices(added: &[&str], refused: &[&str]) -> Choices {
    let owned = |ids: &[&str]| ids.iter().map(|id| id.to_string()).collect();
    Choices {
        added: owned(added),
        refused: owned(refused),
    }
}

fn plan_on<'a>(
    machine: &FakeMachine,
    catalogue: &'a Catalogue,
    added: &[&str],
    refused: &[&str],
) -> Plan<'a> {
    let analysis = analysis(machine, catalogue);
    compute_plan(catalogue, &analysis, &choices(added, refused)).unwrap()
}

fn plan<'a>(catalogue: &'a Catalogue, added: &[&str], refused: &[&str]) -> Plan<'a> {
    plan_on(&fedora(), catalogue, added, refused)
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

fn other_choice(retained: &str) -> ExcludedReason {
    ExcludedReason::OtherChoice {
        retained: retained.into(),
    }
}

/// From the last to the first by priority: each one beats those above it.
const GROUP: [(&str, &str, &str); 4] = [
    ("first", "optional", "choice = \"g\""),
    ("selected", "optional", "choice = \"g\"\ndefault = true"),
    (
        "preferred",
        "optional",
        "choice = \"g\"\ndefault_when = [\"uefi\"]",
    ),
    (
        "applied",
        "optional",
        "choice = \"g\"\ncheck = \"check applied\"",
    ),
];

#[test]
fn a_group_retains_one_modification_by_priority() {
    let source = catalogue(&GROUP);
    let done = fedora().command("check applied", 0, "");
    let chosen = plan_on(&done, &source, &["first"], &[]);
    assert_eq!(retained(&chosen), [("first", RetainedReason::Chosen)]);

    // Without the last ones, the next has the priority.
    let detections = vec![Detection::Uefi];
    for (members, expected, reason) in [
        (4, "applied", RetainedReason::AlreadyApplied),
        (3, "preferred", RetainedReason::PreferredWith { detections }),
        (2, "selected", RetainedReason::SelectedByDefault),
        (1, "first", RetainedReason::FirstOfGroup),
    ] {
        let source = catalogue(&GROUP[..members]);
        let plan = plan_on(&done, &source, &[], &[]);
        assert_eq!(retained(&plan), [(expected, reason)]);
        for (id, reason) in excluded(&plan) {
            assert_eq!(reason, other_choice(expected), "{id}");
        }
    }
}

#[test]
fn refusing_the_first_of_a_group_brings_no_other() {
    let source = catalogue(&GROUP);
    let done = fedora().command("check applied", 0, "");
    let refused = plan_on(&done, &source, &[], &["applied"]);
    assert!(refused.retained.is_empty());
    let no_substitute = || ExcludedReason::NoSubstitute {
        preselected: "applied".into(),
    };
    assert_eq!(
        excluded(&refused),
        [
            ("first", no_substitute()),
            ("selected", no_substitute()),
            ("preferred", no_substitute()),
            ("applied", ExcludedReason::Refused),
        ]
    );
    // Another one only comes on request, and refusing it changes nothing.
    let other = plan_on(&done, &source, &["first"], &["applied"]);
    assert_eq!(retained_ids(&other), ["first"]);
    let first = plan_on(&done, &source, &[], &["first"]);
    assert_eq!(retained_ids(&first), ["applied"]);
}

#[test]
fn refusing_what_the_first_of_a_group_needs_brings_no_other() {
    let source = catalogue(&[
        KEY,
        (
            "driver",
            "optional",
            "choice = \"g\"\ndefault = true\nrequires = [\"key\"]",
        ),
        ("signed", "optional", "choice = \"g\""),
    ]);
    let plan = plan(&source, &[], &["key"]);
    assert!(plan.retained.is_empty());
    let missing = vec!["key".into()];
    let preselected = "driver".into();
    assert_eq!(
        excluded(&plan)[1..],
        [
            ("driver", ExcludedReason::MissingPrerequisites { missing }),
            ("signed", ExcludedReason::NoSubstitute { preselected }),
        ]
    );
}

#[test]
fn a_whole_group_can_be_refused() {
    let source = catalogue(&GROUP);
    let machine = fedora().command("check applied", 1, "");
    let all = GROUP.map(|(id, ..)| id);
    assert!(plan_on(&machine, &source, &[], &all).retained.is_empty());
}

#[test]
fn an_applied_modification_is_kept_even_if_its_update_is_unknown() {
    let source = catalogue(&[
        ("driver", "optional", "choice = \"g\"\ndefault = true"),
        (
            "signed",
            "optional",
            "choice = \"g\"\ncheck = \"check\"\ncheck_reports_updates = true",
        ),
    ]);
    // Done, to do, then update available, not comparable without network or
    // for another reason.
    for (code, expected) in [
        (0, "signed"),
        (1, "driver"),
        (10, "signed"),
        (11, "signed"),
        (12, "signed"),
    ] {
        let machine = fedora().command("check", code, "");
        let plan = plan_on(&machine, &source, &[], &[]);
        assert_eq!(retained_ids(&plan), [expected], "{code}");
    }
}

#[test]
fn a_group_is_settled_before_the_other_preselections() {
    let source = catalogue(&[
        ("base", "auto", ""),
        ("kernel", "auto", "conflicts = [\"signed\"]"),
        ("driver", "optional", "choice = \"g\"\ndefault = true"),
        ("cuda", "auto", "requires = [\"driver\"]"),
        (
            "signed",
            "optional",
            "choice = \"g\"\ndefault_when = [\"uefi\"]\nrequires = [\"base\"]\nconflicts = [\"kernel\"]",
        ),
    ]);
    let first = plan(&source, &[], &[]);
    assert_eq!(retained_ids(&first), ["base", "signed"]);
    let with = vec!["signed".into()];
    let missing = vec!["driver".into()];
    assert_eq!(
        excluded(&first),
        [
            ("kernel", ExcludedReason::Incompatible { with }),
            ("driver", other_choice("signed")),
            ("cuda", ExcludedReason::MissingPrerequisites { missing }),
        ]
    );

    // An explicit choice wins over the whole group.
    let kernel = plan(&source, &["kernel"], &[]);
    assert_eq!(retained_ids(&kernel), ["base", "kernel", "driver", "cuda"]);
    // So does the one that a choice needs.
    let cuda = plan(&source, &["cuda"], &[]);
    assert_eq!(retained_ids(&cuda), ["base", "kernel", "driver", "cuda"]);
}

#[test]
fn a_group_never_brings_an_optional_modification() {
    let source = catalogue(&[
        ("extra", "optional", ""),
        (
            "driver",
            "optional",
            "choice = \"g\"\ndefault = true\nrequires = [\"extra\"]",
        ),
        ("signed", "optional", "choice = \"g\""),
    ]);
    assert_eq!(retained_ids(&plan(&source, &[], &[])), ["signed"]);
    let chosen = plan(&source, &["driver"], &[]);
    assert_eq!(retained_ids(&chosen), ["extra", "driver"]);
}

#[test]
fn two_choices_of_the_same_group_are_incompatible() {
    let source = catalogue(&[
        ("driver", "optional", "choice = \"g\""),
        ("signed", "optional", "choice = \"g\""),
    ]);
    let analysis = analysis(&fedora(), &source);
    let error = compute_plan(&source, &analysis, &choices(&["driver", "signed"], &[]));
    let both = ["driver".to_owned(), "signed".to_owned()];
    assert_eq!(
        error.unwrap_err(),
        ChoiceError::Incompatible {
            choices: both.clone(),
            conflict: both,
        }
    );
}

fn needed_by(modifications: &[&str]) -> RetainedReason {
    let modifications = modifications.iter().map(|id| id.to_string()).collect();
    RetainedReason::NeededBy { modifications }
}

fn required_by(choice: &str) -> RetainedReason {
    let choice = choice.into();
    RetainedReason::RequiredBy { choice }
}

const KEY: (&str, &str, &str) = ("key", "auto", "on_demand = true");

#[test]
fn an_on_demand_modification_only_appears_when_it_is_required() {
    let alone = catalogue(&[KEY, ("signing", "optional", "requires = [\"key\"]")]);
    let nothing = plan(&alone, &[], &[]);
    assert!(nothing.retained.is_empty());
    assert_eq!(
        excluded(&nothing),
        [("signing", ExcludedReason::NotSelected)]
    );
    assert_eq!(
        retained(&plan(&alone, &["signing"], &[])),
        [
            ("key", required_by("signing")),
            ("signing", RetainedReason::Chosen),
        ]
    );

    // An automatic modification brings it too, but only if it is retained.
    let source = catalogue(&[
        KEY,
        ("kernel", "optional", ""),
        (
            "signing",
            "auto",
            "requires = [\"key\"]\nrequires_any = [\"kernel\"]",
        ),
    ]);
    assert!(plan(&source, &[], &[]).retained.is_empty());
    assert_eq!(
        retained(&plan(&source, &["kernel"], &[])),
        [
            ("key", needed_by(&["signing"])),
            ("kernel", RetainedReason::Chosen),
            ("signing", RetainedReason::UsefulToEveryone),
        ]
    );
}

#[test]
fn the_user_cannot_add_an_on_demand_modification_that_nothing_requires() {
    let source = catalogue(&[KEY, ("signing", "optional", "requires = [\"key\"]")]);
    let alone = plan(&source, &["key"], &[]);
    assert!(alone.retained.is_empty());
    assert_eq!(excluded(&alone)[0], ("key", ExcludedReason::NotRequired));
    let both = plan(&source, &["key", "signing"], &[]);
    assert_eq!(retained_ids(&both), ["key", "signing"]);
}

#[test]
fn a_refused_on_demand_modification_keeps_out_what_needs_it() {
    let source = catalogue(&[KEY, ("signing", "auto", "requires = [\"key\"]")]);
    let plan = plan(&source, &[], &["key"]);
    assert!(plan.retained.is_empty());
    let missing = vec!["key".into()];
    assert_eq!(
        excluded(&plan),
        [
            ("key", ExcludedReason::Refused),
            ("signing", ExcludedReason::MissingPrerequisites { missing }),
        ]
    );
}

#[test]
fn secure_boot_decides_whether_a_prerequisite_is_needed() {
    let fields = "requires_if_secure_boot = [\"mok\", \"key\"]";
    for (mode, default) in [("auto", ""), ("optional", "default = true\n")] {
        let source = catalogue(&[
            ("mok", "optional", ""),
            KEY,
            ("kernel", mode, &format!("{default}{fields}")),
        ]);
        let with = |on, added: &[&str], refused: &[&str]| {
            let machine = fedora().secure_boot(on, None);
            retained_ids(&plan_on(&machine, &source, added, refused))
        };
        assert_eq!(with(false, &[], &[]), ["kernel"]);
        // The optional alternative is never brought, even as the only one left.
        assert_eq!(with(true, &[], &[]), ["key", "kernel"]);
        assert!(with(true, &[], &["key"]).is_empty());
        // Already retained, it is enough.
        assert_eq!(with(true, &["mok"], &[]), ["mok", "kernel"]);
        // An explicit choice brings what would come anyway, or the other one.
        assert_eq!(with(false, &["kernel"], &[]), ["kernel"]);
        assert_eq!(with(true, &["kernel"], &["key"]), ["mok", "kernel"]);
    }
}

#[test]
fn warns_about_an_applied_modification_that_the_plan_leaves_out() {
    let source = catalogue(&[
        (
            "driver",
            "optional",
            "choice = \"g\"\ndefault = true\ncheck = \"check driver\"",
        ),
        (
            "signed",
            "optional",
            "choice = \"g\"\nconflicts = [\"kernel\"]",
        ),
        (
            "kernel",
            "auto",
            "conflicts = [\"signed\"]\ncheck = \"check kernel\"",
        ),
        ("steam", "optional", "check = \"check steam\""),
    ]);
    let id = |id: &str| id.to_owned();
    let with = |code, added: &[&str], refused: &[&str]| {
        let machine = fedora()
            .command("check driver", code, "")
            .command("check kernel", code, "")
            .command("check steam", code, "");
        plan_on(&machine, &source, added, refused).warnings
    };

    // Applied but not retained is no conflict by itself.
    assert_eq!(with(0, &[], &[]), []);
    let incompatible = |applied: &str| Warning::AppliedIncompatible {
        applied: id(applied),
        with: vec![id("signed")],
    };
    assert_eq!(
        with(0, &["signed"], &[]),
        [incompatible("driver"), incompatible("kernel")]
    );
    assert_eq!(
        with(0, &[], &["kernel"]),
        [Warning::AppliedRefused { id: id("kernel") }]
    );
    // What is not applied leaves nothing behind.
    assert_eq!(with(1, &["signed"], &[]), []);
    assert_eq!(with(1, &[], &["kernel"]), []);
}

/// A signed driver that `uefi` rules out, or that depends on Btrfs, which is
/// undetermined on this machine, or whose hardware is absent.
fn signed_with(condition: &str) -> Catalogue {
    catalogue(&[
        ("driver", "optional", "choice = \"g\"\ndefault = true"),
        (
            "signed",
            "optional",
            &format!("choice = \"g\"\n{condition}\ncheck = \"check signed\""),
        ),
    ])
}

#[test]
fn an_applied_member_that_no_longer_suits_the_machine_is_not_replaced() {
    for (condition, unsuited) in [
        ("when_none = [\"uefi\"]", ruled_out(None)),
        (
            "when = [\"btrfs\"]",
            ExcludedReason::Undetermined {
                detections: vec![Detection::Btrfs],
            },
        ),
    ] {
        let source = signed_with(condition);
        let absent = fedora().command("check signed", 1, "");
        assert_eq!(
            retained_ids(&plan_on(&absent, &source, &[], &[])),
            ["driver"]
        );

        let applied = fedora().command("check signed", 0, "");
        let kept = plan_on(&applied, &source, &[], &[]);
        assert!(kept.retained.is_empty(), "{condition}");
        let signed = || "signed".to_owned();
        assert_eq!(
            excluded(&kept),
            [
                ("driver", ExcludedReason::OtherApplied { applied: signed() }),
                ("signed", unsuited),
            ]
        );
        assert_eq!(kept.warnings, [Warning::AppliedKept { id: signed() }]);

        // The user can still ask for the other one.
        let changed = plan_on(&applied, &source, &["driver"], &[]);
        assert_eq!(retained_ids(&changed), ["driver"]);
        let incompatible = Warning::AppliedIncompatible {
            applied: signed(),
            with: vec!["driver".into()],
        };
        assert_eq!(changed.warnings, [incompatible]);
        // Refusing the applied one does not replace it either.
        let refused = plan_on(&applied, &source, &[], &["signed"]);
        assert!(refused.retained.is_empty());
        assert_eq!(refused.warnings, [Warning::AppliedRefused { id: signed() }]);
    }
}

#[test]
fn an_applied_member_made_for_absent_hardware_is_replaced_and_reported() {
    for condition in [
        "when = [\"gpu-amd\"]",
        "when_any = [\"gpu-amd\", \"gpu-intel-recent\"]\nwhen_none = [\"uefi\"]",
    ] {
        let source = signed_with(condition);
        let machine = fedora().pci(&[]).command("check signed", 0, "");
        let plan = plan_on(&machine, &source, &[], &[]);
        assert_eq!(retained_ids(&plan), ["driver"]);
        let incompatible = Warning::AppliedIncompatible {
            applied: "signed".into(),
            with: vec!["driver".into()],
        };
        assert_eq!(plan.warnings, [incompatible]);
    }
}

#[test]
fn an_applied_member_that_a_choice_excludes_is_not_replaced() {
    let source = catalogue(&[
        (
            "driver",
            "optional",
            "choice = \"g\"\nconflicts = [\"entry\"]\ncheck = \"check driver\"",
        ),
        ("signed", "optional", "choice = \"g\"\ndefault = true"),
        ("entry", "optional", "conflicts = [\"driver\"]"),
    ]);
    let machine = fedora().command("check driver", 0, "");
    let plan = plan_on(&machine, &source, &["entry"], &[]);
    assert_eq!(retained_ids(&plan), ["entry"]);
    let applied = || "driver".to_owned();
    let with = vec!["entry".to_owned()];
    assert_eq!(
        excluded(&plan),
        [
            (
                "driver",
                ExcludedReason::Incompatible { with: with.clone() }
            ),
            (
                "signed",
                ExcludedReason::OtherApplied { applied: applied() }
            ),
        ]
    );
    let applied = applied();
    assert_eq!(
        plan.warnings,
        [Warning::AppliedIncompatible { applied, with }]
    );
}

/// All the reasons of an exclusion, the main one first.
fn all_reasons(plan: &Plan, id: &str) -> Vec<ExcludedReason> {
    let mut excluded = plan.excluded.iter();
    let excluded = excluded.find(|e| e.modification.id == id).unwrap();
    let mut reasons = vec![excluded.reason.clone()];
    reasons.extend(excluded.other_reasons.clone());
    reasons
}

#[test]
fn names_every_reason_of_an_exclusion() {
    let source = catalogue(&[
        ("key", "auto", "on_demand = true"),
        ("extra", "optional", ""),
        ("driver", "auto", "conflicts = [\"entry\"]"),
        (
            "entry",
            "optional",
            "default = true\nwhen = [\"gpu-amd\", \"btrfs\"]\nwhen_none = [\"uefi\"]\nrequires = [\"extra\", \"key\"]\nrequires_any = [\"extra\"]\nconflicts = [\"driver\"]",
        ),
    ]);
    let machine = fedora().pci(&[]);
    let expected = |refused: bool| {
        let detected = vec![
            ExcludedReason::NotDetected {
                detections: vec![Detection::GpuAmd],
            },
            ruled_out(None),
            ExcludedReason::Undetermined {
                detections: vec![Detection::Btrfs],
            },
        ];
        let settled = vec![
            ExcludedReason::Incompatible {
                with: vec!["driver".into()],
            },
            // The key would come with it: it does not keep it out.
            ExcludedReason::MissingPrerequisites {
                missing: vec!["extra".into()],
            },
            ExcludedReason::NoAlternativePrerequisite {
                candidates: vec!["extra".into()],
            },
        ];
        let refusal = Vec::from_iter(refused.then_some(ExcludedReason::Refused));
        [detected, refusal, settled].concat()
    };
    let plan = plan_on(&machine, &source, &[], &[]);
    assert_eq!(all_reasons(&plan, "entry"), expected(false));
    let plan = plan_on(&machine, &source, &[], &["entry"]);
    assert_eq!(all_reasons(&plan, "entry"), expected(true));
}

#[test]
fn names_a_prerequisite_only_if_it_would_not_come() {
    let source = catalogue(&[
        KEY,
        ("base", "optional", ""),
        ("extra", "optional", "requires = [\"key\", \"base\"]"),
    ]);
    // Adding it would bring all it needs, unless the user refused a part of it.
    let first = plan(&source, &[], &[]);
    assert_eq!(all_reasons(&first, "extra"), [ExcludedReason::NotSelected]);
    let refused = plan(&source, &[], &["key"]);
    let missing = vec!["key".into()];
    assert_eq!(
        all_reasons(&refused, "extra"),
        [
            ExcludedReason::NotSelected,
            ExcludedReason::MissingPrerequisites { missing },
        ]
    );
}

#[test]
fn an_exclusion_always_has_a_reason() {
    // Each prerequisite could come, but not both.
    let source = catalogue(&[
        ("key", "auto", "on_demand = true\nconflicts = [\"mok\"]"),
        ("mok", "auto", "on_demand = true\nconflicts = [\"key\"]"),
        ("signing", "auto", "requires = [\"key\", \"mok\"]"),
    ]);
    let missing = vec!["key".into(), "mok".into()];
    assert_eq!(
        excluded(&plan(&source, &[], &[])),
        [("signing", ExcludedReason::MissingPrerequisites { missing })]
    );
}

/// "signed" is ruled out by the firmware until "removal", which follows it, has
/// changed it. "entry" is ruled out in the same way, but nothing lifts that.
fn with_removal() -> Catalogue {
    catalogue(&[
        ("fast", "optional", "choice = \"g\"\ndefault = true"),
        (
            "signed",
            "optional",
            "choice = \"g\"\nwhen_none = [\"uefi\"]\nruled_out_unless = \"removal\"",
        ),
        (
            "removal",
            "optional",
            "on_demand = true\nwhen = [\"uefi\"]\nrequires_any = [\"signed\"]",
        ),
        ("entry", "auto", "when_none = [\"uefi\"]"),
    ])
}

fn ruled_out(lifted_by: Option<&str>) -> ExcludedReason {
    ExcludedReason::RuledOut {
        detections: vec![Detection::Uefi],
        lifted_by: lifted_by.map(str::to_owned),
    }
}

#[test]
fn what_rules_a_modification_out_is_only_lifted_if_the_user_adds_it() {
    let source = with_removal();
    let by_itself = plan(&source, &[], &[]);
    assert_eq!(retained_ids(&by_itself), ["fast"]);
    // The modification that would lift it is named, but does not appear.
    assert_eq!(
        excluded(&by_itself),
        [
            ("signed", ruled_out(Some("removal"))),
            ("entry", ruled_out(None))
        ]
    );

    let added = plan(&source, &["signed"], &[]);
    assert_eq!(
        retained(&added),
        [
            ("signed", RetainedReason::Chosen),
            ("removal", required_by("signed"))
        ]
    );
    // Nothing is lifted yet for the others: it takes a new analysis.
    let entry = ("entry", ruled_out(None));
    assert_eq!(excluded(&added), [("fast", other_choice("signed")), entry]);
}

#[test]
fn refusing_what_would_lift_it_leaves_a_modification_ruled_out() {
    let source = with_removal();
    let refused = plan(&source, &[], &["removal"]);
    assert_eq!(retained_ids(&refused), ["fast"]);
    let missing = vec!["removal".into()];
    assert_eq!(
        all_reasons(&refused, "signed"),
        [
            ruled_out(None),
            other_choice("fast"),
            ExcludedReason::MissingPrerequisites { missing },
        ]
    );

    let both = choices(&["signed"], &["removal"]);
    let error = compute_plan(&source, &analysis(&fedora(), &source), &both).unwrap_err();
    assert_eq!(
        error,
        ChoiceError::PrerequisiteRefused {
            choice: "signed".into(),
            prerequisite: "removal".into()
        }
    );
}

#[test]
fn only_what_the_other_modification_ends_is_lifted() {
    let signed = |fields: &str, removal: &str| {
        let fields = format!("{fields}\nruled_out_unless = \"removal\"");
        catalogue(&[
            ("signed", "optional", &fields),
            (
                "removal",
                "optional",
                &format!("on_demand = true\nrequires_any = [\"signed\"]\n{removal}"),
            ),
        ])
    };
    let uefi = "when = [\"uefi\"]";
    for (fields, removal) in [
        // Another cause, certain or not, that nothing ends.
        ("when = [\"btrfs\"]\nwhen_none = [\"uefi\"]", uefi),
        ("when_none = [\"uefi\", \"secure-boot\"]", uefi),
        // What would lift it does not suit the machine either.
        ("when_none = [\"uefi\"]", "when = [\"uefi\", \"tpm2\"]"),
    ] {
        let source = signed(fields, removal);
        let plan = plan(&source, &["signed"], &[]);
        assert!(plan.retained.is_empty(), "{fields}");
        let reasons = all_reasons(&plan, "signed");
        assert!(reasons.contains(&ruled_out(None)), "{fields}: {reasons:?}");
    }
    let source = signed("when_none = [\"uefi\"]", uefi);
    assert_eq!(
        retained_ids(&plan(&source, &["signed"], &[])),
        ["signed", "removal"]
    );
    // Without what rules it out, nothing else comes.
    let bios = fedora().unreadable_dir("/sys/firmware/efi", std::io::ErrorKind::NotFound);
    assert_eq!(
        retained_ids(&plan_on(&bios, &source, &["signed"], &[])),
        ["signed"]
    );
}

#[test]
fn an_applied_modification_that_is_ruled_out_can_still_be_asked_for() {
    let fields = "choice = \"g\"\nwhen_none = [\"uefi\"]\nruled_out_unless = \"removal\"\ncheck = \"check signed\"";
    let removal = "on_demand = true\nwhen = [\"uefi\"]\nrequires_any = [\"signed\"]";
    let source = catalogue(&[
        ("signed", "optional", fields),
        ("removal", "optional", removal),
    ]);
    let done = fedora().command("check signed", 0, "");
    let kept = plan_on(&done, &source, &[], &[]);
    let id = "signed".into();
    assert_eq!(kept.warnings, [Warning::AppliedKept { id }]);
    let asked = plan_on(&done, &source, &["signed"], &[]);
    let to_run = asked.retained.iter().map(|r| r.to_run());
    assert_eq!(Vec::from_iter(to_run), [false, true]);
    assert_eq!(asked.warnings, []);
}
