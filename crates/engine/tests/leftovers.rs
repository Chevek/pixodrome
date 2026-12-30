//! What the plan says of the leftovers of the catalogue, on simulated machines.

mod fake_machine;

use std::io::ErrorKind;

use fake_machine::FakeMachine;
use pixodrome_engine::{
    ActionKind, ChoiceError, Choices, Detection, ExcludedReason, LeftInPlaceReason,
    LeftoverOutcome, UndeterminedReason, Warning, analyse, compute_plan, load_catalogue,
};

const CATALOGUE: &str = r#"
format = 1

[[modification]]
id = "steam"
mode = "auto"
title = "Steam"
windows = "Steam"
check = "rpm -q steam"
summary = ""
commands = "dnf install -y steam"

[[leftover]]
id = "unace"
title = "ACE Archives"
explanation = "Extracts ACE archives."
check = "rpm -q unace"

[[leftover]]
id = "lha"
title = "LHA Archives"
explanation = "Extracts LHA archives."
check = "rpm -q lha"
"#;

/// The leftovers of the plan, with what becomes of them.
fn leftovers(source: &str, machine: &FakeMachine) -> Vec<(String, LeftoverOutcome)> {
    leftovers_with(source, machine, &[])
}

/// The same, after these refusals.
fn leftovers_with(
    source: &str,
    machine: &FakeMachine,
    refused: &[&str],
) -> Vec<(String, LeftoverOutcome)> {
    let catalogue = load_catalogue(source).unwrap();
    let mut analysis = analyse(machine).unwrap();
    analysis.check_states(machine, &catalogue);
    let choices = Choices {
        added: Vec::new(),
        refused: refused.iter().map(|id| id.to_string()).collect(),
    };
    let plan = compute_plan(&catalogue, &analysis, &choices).unwrap();
    let leftovers = plan.leftovers.into_iter();
    leftovers
        .map(|planned| (planned.leftover.id.clone(), planned.outcome))
        .collect()
}

fn fedora() -> FakeMachine {
    FakeMachine::fedora("45", "GNOME").command("rpm -q steam", 1, "")
}

fn left_in_place(id: &str, reason: LeftInPlaceReason) -> (String, LeftoverOutcome) {
    (id.into(), LeftoverOutcome::LeftInPlace(reason))
}

fn undetermined(id: &str, reason: UndeterminedReason) -> (String, LeftoverOutcome) {
    left_in_place(id, LeftInPlaceReason::Undetermined(reason))
}

#[test]
fn a_leftover_that_is_found_is_reported_and_an_absent_one_is_not() {
    let machine = fedora()
        .command("rpm -q unace", 1, "")
        .command("rpm -q lha", 0, "");
    assert_eq!(
        leftovers(CATALOGUE, &machine),
        [left_in_place("lha", LeftInPlaceReason::OnlyReported)]
    );
}

#[test]
fn a_leftover_whose_check_gave_no_answer_is_undetermined() {
    let machine = fedora()
        .failing_command("rpm -q unace", ErrorKind::TimedOut)
        .command("rpm -q lha", 127, "bash: line 1: rpm: command not found");
    let tool = Some("rpm".into());
    assert_eq!(
        leftovers(CATALOGUE, &machine),
        [
            undetermined("unace", UndeterminedReason::TimedOut),
            undetermined("lha", UndeterminedReason::MissingTool { tool }),
        ]
    );
}

#[test]
fn leftovers_that_were_not_checked_are_undetermined() {
    let catalogue = load_catalogue(CATALOGUE).unwrap();
    let analysis = analyse(&fedora()).unwrap();
    let plan = compute_plan(&catalogue, &analysis, &Choices::default()).unwrap();
    let not_checked = LeftInPlaceReason::Undetermined(UndeterminedReason::NotChecked);
    let outcomes: Vec<_> = plan.leftovers.into_iter().map(|l| l.outcome).collect();
    let expected = LeftoverOutcome::LeftInPlace(not_checked);
    assert_eq!(outcomes, [expected.clone(), expected]);
}

/// Two exclusive drivers, and one from elsewhere that takes their place.
const DRIVERS: &str = r#"
format = 1

[[modification]]
id = "fast"
mode = "optional"
default = true
choice = "nvidia"
when = ["gpu-nvidia-current"]
conflicts = ["entry"]
title = "Fast"
windows = "Driver"
check = "rpm -q fast"
summary = ""
commands = "dnf install -y fast"

[[modification]]
id = "signed"
mode = "optional"
default = false
choice = "nvidia"
when = ["gpu-nvidia-current"]
when_none = ["secure-boot"]
title = "Signed"
windows = "Driver"
check = "rpm -q signed"
summary = ""
commands = "dnf install -y signed"

[[modification]]
id = "cuda"
mode = "auto"
requires = ["fast"]
title = "CUDA"
windows = "CUDA"
check = "rpm -q cuda"
summary = ""
commands = "dnf install -y cuda"

[[modification]]
id = "entry"
mode = "optional"
default = true
conflicts = ["fast"]
title = "Entry"
windows = "Entry"
check = "test -e entry"
summary = ""
commands = "touch entry"

[[modification]]
id = "tuning"
mode = "auto"
requires = ["entry"]
title = "Tuning"
windows = "Tuning"
check = "rpm -q tuning"
summary = ""
commands = "dnf install -y tuning"

[[modification]]
id = "free"
mode = "optional"
default = false
choice = "nvidia"
when = ["gpu-nvidia-580xx"]
title = "Free"
windows = "Driver"
check = "rpm -q free"
summary = ""
commands = "dnf install -y free"

[[leftover]]
id = "foreign"
title = "Foreign Driver"
explanation = "A driver from elsewhere."
choice = "nvidia"
conflicts = ["entry"]
check = "rpm -q foreign"
replaced_on_request_by = ["fast", "free"]
"#;

/// An RTX 5090 without Secure Boot, and no driver.
fn nvidia() -> FakeMachine {
    FakeMachine::fedora("45", "GNOME")
        .pci(&[("0x10de", "0x2b85", "0x030000")])
        .secure_boot(false, None)
        .other_commands(1)
}

/// The retained modifications, the others with their reasons, what becomes of
/// the leftovers, and the warnings.
type Shown = (
    Vec<String>,
    Vec<(String, Vec<ExcludedReason>)>,
    Vec<(String, LeftoverOutcome)>,
    Vec<Warning>,
);

fn drivers(machine: &FakeMachine, choices: &Choices) -> Shown {
    let catalogue = load_catalogue(DRIVERS).unwrap();
    let mut analysis = analyse(machine).unwrap();
    analysis.check_states(machine, &catalogue);
    let mut plan = compute_plan(&catalogue, &analysis, choices).unwrap();
    // It comes with every driver to build: kept_kernel.rs tests it.
    plan.warnings
        .retain(|warning| !matches!(warning, Warning::OlderKernelPossible { .. }));
    let retained = plan.retained.iter().map(|r| r.modification.id.clone());
    let excluded = plan.excluded.into_iter().map(|e| {
        let reasons = [vec![e.reason], e.other_reasons].concat();
        (e.modification.id.clone(), reasons)
    });
    let leftovers = plan.leftovers.into_iter();
    let leftovers = leftovers.map(|l| (l.leftover.id.clone(), l.outcome));
    (
        retained.collect(),
        excluded.collect(),
        leftovers.collect(),
        plan.warnings,
    )
}

fn on_request(candidates: &[&str]) -> LeftInPlaceReason {
    LeftInPlaceReason::OnlyOnRequest {
        candidates: candidates.iter().map(|id| id.to_string()).collect(),
    }
}

fn behind_the_leftover() -> ExcludedReason {
    ExcludedReason::LeftoverInPlace {
        leftover: "foreign".into(),
    }
}

fn cannot_replace_the_leftover() -> ExcludedReason {
    ExcludedReason::UnsupportedReplacement {
        leftover: "foreign".into(),
    }
}

fn against_the_leftover() -> ExcludedReason {
    ExcludedReason::LeftoverIncompatible {
        leftovers: vec!["foreign".into()],
    }
}

#[test]
fn a_leftover_driver_is_never_replaced_without_being_asked() {
    let machine = nvidia().command("rpm -q foreign", 0, "");
    let (retained, excluded, leftovers, warnings) = drivers(&machine, &Choices::default());
    assert!(retained.is_empty(), "{retained:?}");
    let missing = vec!["fast".into()];
    assert_eq!(
        excluded,
        [
            ("fast".into(), vec![behind_the_leftover()]),
            ("signed".into(), vec![cannot_replace_the_leftover()]),
            (
                "cuda".into(),
                vec![ExcludedReason::MissingPrerequisites { missing }]
            ),
            ("entry".into(), vec![against_the_leftover()]),
            (
                "tuning".into(),
                vec![ExcludedReason::MissingPrerequisites {
                    missing: vec!["entry".into()]
                }]
            ),
            (
                "free".into(),
                vec![ExcludedReason::NotDetected {
                    detections: vec![Detection::GpuNvidia580xx]
                }]
            ),
        ]
    );
    // Only what is known to replace it is offered.
    assert_eq!(leftovers, [left_in_place("foreign", on_request(&["fast"]))]);
    // In particular, no word of the free driver.
    assert_eq!(warnings, []);
}

#[test]
fn without_the_leftover_driver_the_group_is_settled_as_usual() {
    let (retained, _, leftovers, warnings) = drivers(&nvidia(), &Choices::default());
    assert_eq!(retained, ["fast", "cuda"]);
    assert_eq!((leftovers, warnings), (vec![], vec![]));
}

#[test]
fn a_driver_that_the_user_adds_is_retained_despite_the_leftover() {
    let machine = nvidia().command("rpm -q foreign", 0, "");
    let choices = Choices {
        added: vec!["fast".into()],
        refused: Vec::new(),
    };
    let (retained, _, leftovers, _) = drivers(&machine, &choices);
    assert_eq!(retained, ["fast", "cuda"]);
    assert_eq!(leftovers, [replaced("foreign", "fast")]);
}

#[test]
fn a_leftover_that_a_chosen_driver_replaces_no_longer_excludes_anything() {
    // Unlike the first driver, this one can be with the entry.
    let machine =
        nvidia()
            .pci(&[("0x10de", "0x1b81", "0x030000")])
            .command("rpm -q foreign", 0, "");
    let add = |ids: &[&str]| Choices {
        added: ids.iter().map(|id| id.to_string()).collect(),
        refused: Vec::new(),
    };
    for added in [&["free"][..], &["free", "entry"]] {
        let (retained, _, leftovers, warnings) = drivers(&machine, &add(added));
        assert_eq!(retained, ["entry", "tuning", "free"]);
        assert_eq!(leftovers, [replaced("foreign", "free")]);
        assert_eq!(warnings, []);
    }
    // The conflicts of the chosen driver remain.
    let machine = nvidia().command("rpm -q foreign", 0, "");
    let (_, excluded, _, _) = drivers(&machine, &add(&["fast"]));
    let with = vec!["fast".into()];
    let entry = excluded.iter().find(|(id, _)| id == "entry").unwrap();
    assert_eq!(entry.1, [ExcludedReason::Incompatible { with }]);
}

#[test]
fn nobody_knows_what_a_chosen_driver_does_to_a_leftover_it_was_not_made_for() {
    let choices = |ids: &[&str]| Choices {
        added: ids.iter().map(|id| id.to_string()).collect(),
        refused: Vec::new(),
    };
    let warning = || Warning::UnsupportedReplacement {
        leftover: "foreign".into(),
        by: "signed".into(),
    };
    let uncertain = |undetermined| {
        let by = "signed".into();
        let outcome = LeftoverOutcome::Uncertain { by, undetermined };
        [("foreign".to_owned(), outcome)]
    };
    let found = nvidia().command("rpm -q foreign", 0, "");
    let (retained, excluded, leftovers, warnings) = drivers(&found, &choices(&["signed"]));
    assert_eq!(retained, ["signed"]);
    assert_eq!(leftovers, uncertain(None));
    assert_eq!(warnings, [warning()]);
    let entry = excluded.iter().find(|(id, _)| id == "entry").unwrap();
    assert_eq!(entry.1, [against_the_leftover()]);
    // The conflict of the leftover is told too.
    let (_, _, _, warnings) = drivers(&found, &choices(&["signed", "entry"]));
    let conflict = Warning::LeftoverIncompatible {
        leftover: "foreign".into(),
        with: vec!["entry".into()],
    };
    assert_eq!(warnings, [conflict, warning()]);
    // Perhaps it is there.
    let unknown = nvidia().failing_command("rpm -q foreign", ErrorKind::TimedOut);
    let (_, _, leftovers, warnings) = drivers(&unknown, &choices(&["signed"]));
    assert_eq!(leftovers, uncertain(Some(UndeterminedReason::TimedOut)));
    assert_eq!(warnings, [warning()]);
    // Nothing would run: the leftover does stay.
    let done = found.command("rpm -q signed", 0, "");
    let (_, _, leftovers, warnings) = drivers(&done, &choices(&["signed"]));
    assert_eq!(leftovers, [left_in_place("foreign", on_request(&["fast"]))]);
    assert_eq!(warnings, []);
}

#[test]
fn a_leftover_stays_next_to_its_replacement_that_has_nothing_to_run() {
    let choices = |id: &str| Choices {
        added: vec![id.into()],
        refused: Vec::new(),
    };
    let found = nvidia().command("rpm -q foreign", 0, "");
    let done = found.command("rpm -q fast", 0, "");
    let by = "fast".into();
    assert_eq!(
        drivers(&done, &choices("fast")).2,
        [left_in_place(
            "foreign",
            LeftInPlaceReason::ReplacementDone { by }
        )]
    );
}

#[test]
fn a_chosen_driver_replaces_a_leftover_without_answer_if_it_is_there() {
    let choices = |id: &str| Choices {
        added: vec![id.into()],
        refused: Vec::new(),
    };
    let unknown = nvidia()
        .pci(&[("0x10de", "0x1b81", "0x030000")])
        .failing_command("rpm -q foreign", ErrorKind::TimedOut);
    let (retained, _, leftovers, _) = drivers(&unknown, &choices("free"));
    assert_eq!(retained, ["free"]);
    assert_eq!(leftovers, [replaced_if_present("foreign", "free")]);
}

#[test]
fn refusing_a_driver_changes_nothing_for_the_leftover() {
    let machine = nvidia().command("rpm -q foreign", 0, "");
    let choices = Choices {
        added: Vec::new(),
        refused: vec!["fast".into()],
    };
    let (retained, excluded, leftovers, warnings) = drivers(&machine, &choices);
    assert!(retained.is_empty(), "{retained:?}");
    assert_eq!(
        excluded[0].1,
        [ExcludedReason::Refused, behind_the_leftover()]
    );
    assert_eq!(excluded[1].1, [cannot_replace_the_leftover()]);
    assert_eq!(leftovers.len(), 1);
    assert_eq!(warnings, []);
}

#[test]
fn a_leftover_driver_without_answer_is_not_replaced_either() {
    let machine = nvidia().failing_command("rpm -q foreign", ErrorKind::TimedOut);
    let (retained, excluded, leftovers, warnings) = drivers(&machine, &Choices::default());
    assert!(retained.is_empty(), "{retained:?}");
    assert_eq!(excluded[0].1, [behind_the_leftover()]);
    assert_eq!(excluded[3], ("entry".into(), vec![against_the_leftover()]));
    assert_eq!(
        leftovers,
        [undetermined("foreign", UndeterminedReason::TimedOut)]
    );
    // Only the decision speaks of the driver, for a catalogue that has its entries.
    assert_eq!(warnings, []);
}

#[test]
fn an_applied_driver_of_the_catalogue_stays_retained_next_to_the_leftover() {
    let machine = nvidia()
        .command("rpm -q foreign", 0, "")
        .command("rpm -q signed", 0, "");
    assert_eq!(drivers(&machine, &Choices::default()).0, ["signed"]);
}

#[test]
fn only_the_drivers_that_the_machine_can_receive_are_offered() {
    let secure_boot = nvidia()
        .secure_boot(true, None)
        .command("rpm -q foreign", 0, "");
    assert_eq!(
        drivers(&secure_boot, &Choices::default()).2,
        [left_in_place("foreign", on_request(&["fast"]))]
    );
    // No driver of the catalogue suits an AMD card: nothing to offer.
    let amd = nvidia()
        .pci(&[("0x1002", "0x744c", "0x030000")])
        .command("rpm -q foreign", 0, "");
    assert_eq!(
        drivers(&amd, &Choices::default()).2,
        [left_in_place("foreign", LeftInPlaceReason::OnlyReported)]
    );
}

#[test]
fn a_modification_that_the_user_adds_is_retained_despite_an_incompatible_leftover() {
    let choices = Choices {
        added: vec!["entry".into()],
        refused: Vec::new(),
    };
    let machine = nvidia().command("rpm -q foreign", 0, "");
    let (retained, _, leftovers, warnings) = drivers(&machine, &choices);
    // What needs it follows, as after any addition.
    assert_eq!(retained, ["entry", "tuning"]);
    assert_eq!(leftovers.len(), 1);
    let warning = Warning::LeftoverIncompatible {
        leftover: "foreign".into(),
        with: vec!["entry".into()],
    };
    assert_eq!(warnings, [warning]);
    // The addition of what needs it is enough.
    let choices = Choices {
        added: vec!["tuning".into()],
        refused: Vec::new(),
    };
    assert_eq!(drivers(&machine, &choices).0, ["entry", "tuning"]);
}

#[test]
fn an_applied_modification_that_a_leftover_excludes_is_reported() {
    let machine = nvidia()
        .command("rpm -q foreign", 0, "")
        .command("test -e entry", 0, "");
    let reported = Warning::AppliedIncompatibleLeftover {
        applied: "entry".into(),
        leftovers: vec!["foreign".into()],
    };
    let (retained, excluded, _, warnings) = drivers(&machine, &Choices::default());
    assert!(retained.is_empty(), "{retained:?}");
    assert_eq!(excluded[3], ("entry".into(), vec![against_the_leftover()]));
    assert_eq!(warnings, std::slice::from_ref(&reported));

    let refused = Choices {
        added: Vec::new(),
        refused: vec!["entry".into()],
    };
    let (_, excluded, _, warnings) = drivers(&machine, &refused);
    let reasons = vec![ExcludedReason::Refused, against_the_leftover()];
    assert_eq!(excluded[3], ("entry".into(), reasons));
    let id = "entry".into();
    assert_eq!(warnings, [reported, Warning::AppliedRefused { id }]);
}

/// Each modification with the leftover that it replaces.
const REPLACEMENTS: &str = r#"
format = 1

[[modification]]
id = "tuning"
mode = "auto"
title = "Graphics Card Tuning"
windows = "MSI Afterburner"
check = "rpm -q tuning"
summary = ""
commands = "dnf swap -y old-tuning tuning"

[[modification]]
id = "codecs"
mode = "auto"
when = ["gpu-amd"]
title = "Video Acceleration"
windows = "AMD Adrenalin driver"
check = "rpm -q codecs"
summary = ""
commands = "dnf install -y --allowerasing codecs"

[[modification]]
id = "key"
mode = "auto"
on_demand = true
title = "Key"
windows = "Key"
check = "rpm -q key"
summary = ""
commands = "dnf swap -y old-key key"

[[leftover]]
id = "old-tuning"
title = "Old Tuning"
explanation = "An older package."
check = "rpm -q old-tuning"
replaced_by = "tuning"

[[leftover]]
id = "old-codecs"
title = "Old Codecs"
explanation = "Codecs from elsewhere."
check = "rpm -q old-codecs"
replaced_by = "codecs"

[[leftover]]
id = "old-key"
title = "Old Key"
explanation = "Another key."
check = "rpm -q old-key"
replaced_by = "key"
"#;

/// A machine with this card, nothing applied, and these leftovers.
fn with_card(vendor: &str, found: &[&str]) -> FakeMachine {
    let machine = FakeMachine::fedora("45", "GNOME").pci(&[(vendor, "0x744c", "0x030000")]);
    let present = |machine: FakeMachine, id: &&str| machine.command(&format!("rpm -q {id}"), 0, "");
    found.iter().fold(machine, present).other_commands(1)
}

const AMD: &str = "0x1002";
const INTEL: &str = "0x8086";

fn replaced(id: &str, by: &str) -> (String, LeftoverOutcome) {
    (id.into(), LeftoverOutcome::Replaced { by: by.into() })
}

/// Its check timed out.
fn replaced_if_present(id: &str, by: &str) -> (String, LeftoverOutcome) {
    let (by, reason) = (by.into(), UndeterminedReason::TimedOut);
    (id.into(), LeftoverOutcome::ReplacedIfPresent { by, reason })
}

fn not_replaced(id: &str, by: &str, reason: ExcludedReason) -> (String, LeftoverOutcome) {
    let by = by.into();
    left_in_place(id, LeftInPlaceReason::ReplacementExcluded { by, reason })
}

#[test]
fn a_leftover_is_replaced_by_a_modification_that_is_to_run() {
    let machine = with_card(AMD, &["old-tuning", "old-codecs"]);
    assert_eq!(
        leftovers(REPLACEMENTS, &machine),
        [
            replaced("old-tuning", "tuning"),
            replaced("old-codecs", "codecs")
        ]
    );
}

#[test]
fn a_leftover_stays_when_its_replacement_is_left_out() {
    let machine = with_card(INTEL, &["old-tuning", "old-codecs", "old-key"]);
    let detections = vec![Detection::GpuAmd];
    assert_eq!(
        leftovers_with(REPLACEMENTS, &machine, &["tuning"]),
        [
            not_replaced("old-tuning", "tuning", ExcludedReason::Refused),
            not_replaced(
                "old-codecs",
                "codecs",
                ExcludedReason::NotDetected { detections }
            ),
            // The plan does not even name what is on demand and that nothing needs.
            not_replaced("old-key", "key", ExcludedReason::NotRequired),
        ]
    );
}

#[test]
fn a_leftover_stays_when_its_replacement_has_nothing_to_run() {
    let machine = with_card(AMD, &["old-tuning", "tuning"]);
    let by = "tuning".into();
    assert_eq!(
        leftovers(REPLACEMENTS, &machine),
        [left_in_place(
            "old-tuning",
            LeftInPlaceReason::ReplacementDone { by }
        )]
    );
}

#[test]
fn an_undetermined_leftover_is_only_replaced_if_it_is_there() {
    let machine = |found: &[&str]| {
        with_card(AMD, found).failing_command("rpm -q old-tuning", ErrorKind::TimedOut)
    };
    assert_eq!(
        leftovers(REPLACEMENTS, &machine(&[])),
        [replaced_if_present("old-tuning", "tuning")]
    );
    // The commands would not run: nothing happens to it.
    let stays = [undetermined("old-tuning", UndeterminedReason::TimedOut)];
    assert_eq!(leftovers(REPLACEMENTS, &machine(&["tuning"])), stays);
    let refused = leftovers_with(REPLACEMENTS, &machine(&[]), &["tuning"]);
    assert_eq!(refused, stays);
}

/// Leftovers with their own commands, of which one depends on the machine.
const OWN_COMMANDS: &str = r#"
format = 1
modification = []

[[leftover]]
id = "old-headers"
title = "Old Headers"
explanation = "Headers of an older version."
check = "rpm -q old-headers"
action = "replace"
summary = ""
commands = "dnf swap -y old-headers headers"

[[leftover]]
id = "intel-driver"
title = "Intel Driver"
explanation = "A driver for Intel cards."
check = "rpm -q intel-driver"
action = "remove"
when_none = ["gpu-intel"]
summary = ""
commands = "rpm -e intel-driver"

[[leftover]]
id = "lha"
title = "LHA Archives"
explanation = "Extracts LHA archives."
check = "rpm -q lha"
"#;

fn own_action(id: &str, kind: ActionKind, absent: &[Detection]) -> (String, LeftoverOutcome) {
    let absent = absent.to_vec();
    (id.into(), LeftoverOutcome::OwnAction { kind, absent })
}

#[test]
fn a_leftover_with_its_own_commands_is_replaced_or_removed_by_itself() {
    let machine = with_card(AMD, &["old-headers", "intel-driver"]);
    assert_eq!(
        leftovers(OWN_COMMANDS, &machine),
        [
            own_action("old-headers", ActionKind::Replace, &[]),
            own_action("intel-driver", ActionKind::Remove, &[Detection::GpuIntel]),
        ]
    );
}

#[test]
fn refusing_the_action_of_a_leftover_leaves_it_in_place() {
    let machine = with_card(AMD, &["old-headers", "intel-driver"]);
    let refused = LeftInPlaceReason::Refused;
    assert_eq!(
        leftovers_with(OWN_COMMANDS, &machine, &["intel-driver"]),
        [
            own_action("old-headers", ActionKind::Replace, &[]),
            left_in_place("intel-driver", refused.clone()),
        ]
    );
    // Even where it would stay anyway, the plan says that the refusal is heard.
    let machine = with_card(INTEL, &["intel-driver"]);
    assert_eq!(
        leftovers_with(OWN_COMMANDS, &machine, &["intel-driver"]),
        [left_in_place("intel-driver", refused)]
    );
    // An absent one can be refused too.
    let machine = with_card(AMD, &[]);
    assert_eq!(
        leftovers_with(OWN_COMMANDS, &machine, &["intel-driver"]),
        []
    );
}

#[test]
fn a_leftover_that_the_machine_may_use_stays() {
    let detections = vec![Detection::GpuIntel];
    let machine = with_card(INTEL, &["intel-driver"]);
    assert_eq!(
        leftovers(OWN_COMMANDS, &machine),
        [left_in_place(
            "intel-driver",
            LeftInPlaceReason::RuledOut {
                detections: detections.clone()
            }
        )]
    );
    // The cards cannot be read.
    let machine = FakeMachine::fedora("45", "GNOME")
        .command("rpm -q intel-driver", 0, "")
        .other_commands(1);
    assert_eq!(
        leftovers(OWN_COMMANDS, &machine),
        [left_in_place(
            "intel-driver",
            LeftInPlaceReason::UndeterminedDetections { detections }
        )]
    );
}

#[test]
fn nothing_is_done_to_a_leftover_without_answer() {
    let machine = with_card(AMD, &[]).failing_command("rpm -q intel-driver", ErrorKind::TimedOut);
    assert_eq!(
        leftovers(OWN_COMMANDS, &machine),
        [undetermined("intel-driver", UndeterminedReason::TimedOut)]
    );
}

#[test]
fn only_the_action_of_a_leftover_can_be_refused() {
    let catalogue = load_catalogue(OWN_COMMANDS).unwrap();
    let analysis = analyse(&with_card(AMD, &[])).unwrap();
    let error = |added: &[&str], refused: &[&str]| {
        let owned = |ids: &[&str]| ids.iter().map(|id| id.to_string()).collect();
        let choices = Choices {
            added: owned(added),
            refused: owned(refused),
        };
        compute_plan(&catalogue, &analysis, &choices).err()
    };
    let unknown = |id: &str| Some(ChoiceError::Unknown { id: id.into() });
    assert_eq!(error(&[], &["intel-driver"]), None);
    // It has no commands, and an action is never added.
    assert_eq!(error(&[], &["lha"]), unknown("lha"));
    assert_eq!(error(&["intel-driver"], &[]), unknown("intel-driver"));
}

/// A leftover whose updates a filter on its repository would block.
const FOREIGN_PACKAGES: &str = r#"
format = 1

[[modification]]
id = "codecs"
mode = "auto"
title = "Codecs"
windows = "Codecs"
check = "check codecs"
summary = ""
commands = "install codecs"

[[leftover]]
id = "foreign-packages"
title = "Packages from Elsewhere"
explanation = "Packages of another repository."
check = "check foreign-packages"
keeps_whole = "Elsewhere"
filtered_by = "codecs"
"#;

#[test]
fn a_leftover_that_needs_its_whole_repository_says_so_when_it_is_found() {
    let machine = |code| {
        fedora()
            .command("check codecs", 1, "")
            .command("check foreign-packages", code, "")
    };
    let repository = "Elsewhere".into();
    assert_eq!(
        leftovers(FOREIGN_PACKAGES, &machine(0)),
        [left_in_place(
            "foreign-packages",
            LeftInPlaceReason::KeepsRepositoryWhole { repository }
        )]
    );
    assert_eq!(leftovers(FOREIGN_PACKAGES, &machine(1)), []);
    // Without what lifts the filter, it may be there.
    assert_eq!(
        leftovers_with(FOREIGN_PACKAGES, &machine(0), &["codecs"]),
        [left_in_place(
            "foreign-packages",
            LeftInPlaceReason::PerhapsFiltered {
                repository: "Elsewhere".into(),
                by: "codecs".into()
            }
        )]
    );
    // Nothing is said of the repository on a guess.
    assert_eq!(
        leftovers(FOREIGN_PACKAGES, &machine(126)),
        [undetermined(
            "foreign-packages",
            UndeterminedReason::CheckNotRun
        )]
    );
}
