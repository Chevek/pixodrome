//! What the driver signed by Universal Blue does to the kernel, said before the agreement.
//! With the real root helper, on a simulated computer.

mod harness;

use harness::fake_computer::fake_machine::FakeMachine;
use harness::fake_computer::{Execution, FakeComputer};
use harness::{run_apply, run_command};
use pixodrome_cli::Exit;
use serde_json::{Value, json};

const CATALOGUE: &str = r#"
format = 1

[[modification]]
id = "games"
mode = "optional"
default = false
title = "Games"
windows = "Driver"
summary = "Installs a driver with its kernel."
takes_effect = "restart"
check = "check games"
check_reports_updates = true
check_older_kernel = "kernel of games"
commands = "install games"

[[modification]]
id = "key"
mode = "optional"
default = false
title = "Key"
windows = "Key"
summary = "Has Secure Boot accept this driver."
check = "check key"
commands = "enrol key"
"#;

const OLDER: &str = "games brings the Linux kernel 7.3.10-300.fc45.x86_64, older than \
                     7.3.11-300.fc45.x86_64, which this computer has now";
const UNKNOWN: &str = "could not find out which Linux kernel games brings";

/// The driver has this state, and its kernel gives this answer.
fn computer(state: i32, answer: i32, printed: &str) -> FakeComputer {
    let roles = [
        ("games", "protected-driver"),
        ("key", "enrol-universal-blue-key"),
    ];
    let machine = FakeMachine::fedora("45", "GNOME")
        .with_roles(CATALOGUE, &roles)
        .pci(&[("0x10de", "0x2b85", "0x030000")])
        .secure_boot(true, None)
        .command("check key", 0, "")
        .command("check games", state, "")
        .command("kernel of games", answer, "");
    machine.print_also("kernel of games", printed);
    let installed = Execution::succeeds().changing("check games", 0);
    FakeComputer::new(machine).when_run("install games", installed)
}

fn older(state: i32) -> FakeComputer {
    let kernels = "7.3.10-300.fc45.x86_64 7.3.11-300.fc45.x86_64\n";
    computer(state, 10, kernels)
}

fn apply(computer: &FakeComputer, answers: &str) -> (Exit, String) {
    let (exit, output, errors) = run_apply(None, computer, &["--add", "games"], answers);
    assert_eq!(errors, "");
    (exit, output)
}

fn warnings(computer: &FakeComputer, options: &[&str]) -> Value {
    let arguments = [&["plan", "--json"], options].concat();
    let (_, output, _) = run_command(None, computer, &arguments, "");
    serde_json::from_str::<Value>(&output).unwrap()["warnings"].take()
}

#[test]
fn an_older_kernel_is_announced_before_the_agreement() {
    let (exit, output) = apply(&older(1), "n\n");
    assert_eq!(exit, Exit::NothingApplied);
    let (warning, question) = (output.find(OLDER), output.find("Apply 1 change"));
    assert!(warning.is_some() && warning < question, "{output}");
    assert_eq!(
        warnings(&older(1), &["--add", "games"]),
        json!([{
            "code": "older-kernel",
            "id": "games",
            "kernel": "7.3.10-300.fc45.x86_64",
            "current": "7.3.11-300.fc45.x86_64",
        }])
    );
}

#[test]
fn an_unknown_kernel_is_announced_too() {
    for answer in [11, 12] {
        let computer = computer(1, answer, "");
        assert_eq!(
            warnings(&computer, &["--add", "games"]),
            json!([{ "code": "unknown-kernel", "id": "games" }])
        );
        let (_, output) = apply(&computer, "n\n");
        assert!(output.contains(UNKNOWN), "{output}");
    }
}

#[test]
fn nothing_is_announced_without_reason() {
    let quiet = |computer: &FakeComputer, options: &[&str]| {
        assert_eq!(warnings(computer, options), json!([]), "{options:?}");
    };
    quiet(&computer(1, 0, ""), &["--add", "games"]);
    // It is not in the plan.
    let refused = warnings(&older(1), &["--refuse", "games"]);
    assert_eq!(refused, json!([{ "code": "nvidia-free-driver" }]));
    // It is there: an older image is never an update.
    for state in [0, 10, 11, 12] {
        quiet(&older(state), &["--add", "games"]);
    }
}

/// Its kernel and its packages are locked: DNF does not see that they are late.
#[test]
fn a_late_driver_does_not_ask_for_the_preliminary_update() {
    for state in [10, 11, 12] {
        let (exit, output) = apply(&older(state), "k\ny\n");
        assert_eq!(exit, Exit::Success, "{output}");
    }
}
