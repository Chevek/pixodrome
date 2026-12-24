//! What the plan says of the leftovers of the catalogue, on simulated machines.

mod fake_machine;

use std::io::ErrorKind;

use fake_machine::FakeMachine;
use pixodrome_engine::{
    Choices, Detection, ExcludedReason, LeftInPlaceReason, LeftoverOutcome, UndeterminedReason,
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

/// Each modification with the leftover that it replaces.
const REPLACEMENTS: &str = r#"
format = 1

[[modification]]
id = "tuning"
mode = "auto"
title = "Graphics Card Tuning"
windows = "MSI Afterburner"
check = "rpm -q tuning"
commands = "dnf swap -y old-tuning tuning"

[[modification]]
id = "codecs"
mode = "auto"
when = ["gpu-amd"]
title = "Video Acceleration"
windows = "AMD Adrenalin driver"
check = "rpm -q codecs"
commands = "dnf install -y --allowerasing codecs"

[[modification]]
id = "key"
mode = "auto"
on_demand = true
title = "Key"
windows = "Key"
check = "rpm -q key"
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
fn an_undetermined_leftover_is_not_announced_as_replaced() {
    let machine = with_card(AMD, &[]).failing_command("rpm -q old-tuning", ErrorKind::TimedOut);
    assert_eq!(
        leftovers(REPLACEMENTS, &machine),
        [undetermined("old-tuning", UndeterminedReason::TimedOut)]
    );
}
