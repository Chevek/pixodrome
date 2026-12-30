//! The end of life of Fedora: a warning of the plan at first, then a refusal of the machine. In the
//! text and in the JSON, from 31 days before to 31 days after.

mod harness;

use harness::fake_computer::fake_machine::FakeMachine;
use harness::fake_computer::{Execution, FakeComputer};
use harness::{run_apply, run_command};
use pixodrome_cli::Exit;
use pixodrome_engine::INSTALLED_CATALOGUE;
use serde_json::{Value, json};

const CATALOGUE: &str = r#"
format = 1

[[modification]]
id = "fonts"
mode = "auto"
title = "Fonts"
windows = "Fonts"
summary = "Installs fonts."
check = "check fonts"
commands = "install fonts"
"#;

const BEFORE: &str = "\nWarning: Fedora 44 reaches its end of life on 2027-05-19: from that day on, \
    it may get no more fixes, security fixes included. Upgrade to a newer version of Fedora before \
    then. Pixodrome still works on Fedora 44 until 2027-06-18, then changes nothing on it any more.\n";
const AFTER: &str = "\nWarning: Fedora 44 reached its end of life on 2027-05-19: it may get no more \
    fixes, security fixes included. Upgrade to a newer version of Fedora now. Pixodrome still works \
    on Fedora 44 until 2027-06-18, then changes nothing on it any more.\n";
const PAST: &str = "Fedora 44 reached its end of life on 2027-05-19: it gets no more fixes, \
    security fixes included, and Pixodrome changes nothing on it any more. Upgrade to a newer \
    version of Fedora, then run this command again. This computer says that today is 2027-06-19: if \
    that is wrong, set its clock first";

fn machine() -> FakeMachine {
    FakeMachine::fedora("44", "GNOME")
        .file(INSTALLED_CATALOGUE, CATALOGUE)
        .command("check fonts", 1, "")
}

fn computer(machine: FakeMachine) -> FakeComputer {
    let installed = Execution::succeeds().changing("check fonts", 0);
    FakeComputer::new(machine).when_run("install fonts", installed)
}

fn json_of(machine: FakeMachine, arguments: &[&str]) -> (Exit, Value) {
    let (exit, output, _) = run_command(None, &computer(machine), arguments, "");
    (exit, serde_json::from_str(&output).unwrap())
}

#[test]
fn the_plan_warns_from_30_days_before_to_30_days_after() {
    let warning = |ended| {
        json!([{
            "code": "end-of-life",
            "fedora": 44,
            "end": "2027-05-19",
            "ended": ended,
            "last_day": "2027-06-18",
        }])
    };
    let (_, without_date, _) = run_command(None, &computer(machine()), &["plan"], "");
    let (_, plan_without_date) = json_of(machine(), &["plan", "--json"]);
    assert_eq!(plan_without_date["warnings"], json!([]));
    for (days, text, warnings) in [
        (31, "", json!([])),
        (30, BEFORE, warning(false)),
        (1, BEFORE, warning(false)),
        // The first day without fixes, says os-release(5).
        (0, AFTER, warning(true)),
        (-30, AFTER, warning(true)),
    ] {
        let machine = || machine().end_of_life_in(days);
        let (exit, output, errors) = run_command(None, &computer(machine()), &["plan"], "");
        assert_eq!((exit, errors.as_str()), (Exit::Success, ""), "{days}");
        assert!(output.contains(text), "{days}\n{output}");
        // Nothing else changes.
        assert_eq!(output.replacen(text, "", 1), without_date, "{days}");

        let (exit, mut plan) = json_of(machine(), &["plan", "--json"]);
        assert_eq!(exit, Exit::Success);
        assert_eq!(plan["warnings"], warnings, "{days}");
        plan["warnings"] = json!([]);
        assert_eq!(plan, plan_without_date, "{days}");
    }
}

#[test]
fn the_application_still_works_with_this_warning() {
    let computer = computer(machine().end_of_life_in(-30));
    let (exit, output, errors) = run_apply(None, &computer, &[], "y\n");
    assert_eq!((exit, errors.as_str()), (Exit::Success, ""), "{output}");
    assert!(output.contains(AFTER), "{output}");
    assert_eq!(computer.executed(), ["install fonts"]);
}

#[test]
fn a_date_that_cannot_be_read_changes_nothing() {
    for line in ["SUPPORT_END=\n", "SUPPORT_END=soon\n"] {
        let os_release = format!("ID=fedora\nVERSION_ID=44\n{line}");
        let machine = || machine().file("/etc/os-release", &os_release);
        let (exit, output, errors) = run_command(None, &computer(machine()), &["plan"], "");
        assert_eq!((exit, errors.as_str()), (Exit::Success, ""));
        assert!(!output.contains("end of life"), "{output}");
        let (_, plan) = json_of(machine(), &["plan", "--json"]);
        assert_eq!(plan["warnings"], json!([]));
    }
}

#[test]
fn everything_is_refused_from_the_31st_day_after() {
    let past = || machine().end_of_life_in(-31);
    for (arguments, about) in [
        (&["plan"][..], "No plan for this computer"),
        (&["apply"], "No plan for this computer"),
        (&["eac"], "No EAC check for this computer"),
    ] {
        let computer = computer(past());
        let (exit, output, errors) = run_command(None, &computer, arguments, "y\n");
        assert_eq!((exit, output.as_str()), (Exit::UnsupportedMachine, ""));
        assert_eq!(errors, format!("{about}: {PAST}.\n"));
        assert_eq!(computer.executed(), [""; 0]);
    }
    for command in ["plan", "eac"] {
        let (exit, document) = json_of(past(), &[command, "--json"]);
        assert_eq!(exit, Exit::UnsupportedMachine);
        assert_eq!(
            document,
            json!({
                "format": 1,
                "result": "unsupported-machine",
                "errors": [{
                    "code": "past-end-of-life",
                    "fedora": 44,
                    "end": "2027-05-19",
                    "today": "2027-06-19",
                }],
            })
        );
    }
}

/// The day can change between the plan and the agreement.
#[test]
fn the_refusal_of_the_root_helper_is_explained_too() {
    let computer = computer(machine()).already_applying().writing_instead(
        r#"{"code":"already-running"}"#,
        r#"{"code":"past-end-of-life","fedora":44,"end":"2027-05-19","today":"2027-06-19"}"#,
    );
    let (exit, _, errors) = run_apply(None, &computer, &[], "y\n");
    assert_eq!(exit, Exit::NothingApplied);
    let refused = format!("refused this list: {PAST}. Nothing");
    assert!(errors.contains(&refused), "{errors}");
    assert_eq!(computer.executed(), [""; 0]);
}
