//! What the plan says of the leftovers of the catalogue, on simulated machines.

mod fake_machine;

use std::io::ErrorKind;

use fake_machine::FakeMachine;
use pixodrome_engine::{
    Choices, ExcludedReason, LeftInPlaceReason, LeftoverOutcome, UndeterminedReason, Warning,
    analyse, compute_plan, load_catalogue,
};

const CATALOGUE: &str = r#"
format = 1

[[modification]]
id = "steam"
mode = "auto"
title = "Steam"
windows = "Steam"
check = "rpm -q steam"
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
    let catalogue = load_catalogue(source).unwrap();
    let mut analysis = analyse(machine).unwrap();
    analysis.check_states(machine, &catalogue);
    let plan = compute_plan(&catalogue, &analysis, &Choices::default()).unwrap();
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
commands = "dnf install -y signed"

[[modification]]
id = "cuda"
mode = "auto"
requires = ["fast"]
title = "CUDA"
windows = "CUDA"
check = "rpm -q cuda"
commands = "dnf install -y cuda"

[[modification]]
id = "entry"
mode = "optional"
default = true
conflicts = ["fast"]
title = "Entry"
windows = "Entry"
check = "test -e entry"
commands = "touch entry"

[[modification]]
id = "tuning"
mode = "auto"
requires = ["entry"]
title = "Tuning"
windows = "Tuning"
check = "rpm -q tuning"
commands = "dnf install -y tuning"

[[leftover]]
id = "foreign"
title = "Foreign Driver"
explanation = "A driver from elsewhere."
choice = "nvidia"
conflicts = ["entry"]
check = "rpm -q foreign"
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
    let plan = compute_plan(&catalogue, &analysis, choices).unwrap();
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
            ("signed".into(), vec![behind_the_leftover()]),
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
        ]
    );
    assert_eq!(
        leftovers,
        [left_in_place("foreign", on_request(&["fast", "signed"]))]
    );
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
    assert_eq!(drivers(&machine, &choices).0, ["fast", "cuda"]);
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
    assert_eq!(excluded[1].1, [behind_the_leftover()]);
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
    // Perhaps there is no driver at all.
    assert_eq!(warnings, [Warning::NvidiaFreeDriver]);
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
