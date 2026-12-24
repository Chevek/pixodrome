//! What the plan says of the leftovers of the catalogue, on simulated machines.

mod fake_machine;

use std::io::ErrorKind;

use fake_machine::FakeMachine;
use pixodrome_engine::{
    Choices, LeftInPlaceReason, LeftoverOutcome, UndeterminedReason, analyse, compute_plan,
    load_catalogue,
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
