//! An older kernel of Fedora for the NVIDIA driver: announced before the agreement, named in
//! the report, then in the next plans. With the real root helper, on a simulated computer.

mod harness;

use harness::fake_computer::fake_machine::FakeMachine;
use harness::fake_computer::{Execution, FakeComputer};
use harness::{run_apply, run_command};
use pixodrome_cli::Exit;
use pixodrome_engine::KEPT_KERNEL_CHECK;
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

[[modification]]
id = "performance"
mode = "optional"
default = true
choice = "nvidia"
title = "Performance"
windows = "Driver"
summary = "Installs a driver."
takes_effect = "restart"
needed_to_start = true
check = "check performance"
commands = "install performance"

[[modification]]
id = "games"
mode = "optional"
default = false
before_secure_boot = true
choice = "nvidia"
replaces = ["performance"]
title = "Games"
windows = "Driver"
summary = "Installs another driver."
takes_effect = "restart"
needed_to_start = true
check = "check games"
commands = "install games"
"#;

const FOUND: &str = "7.2.15-300.fc45.x86_64 7.4.0-300.fc45.x86_64 580.196.11\n";
const POSSIBLE: &str = "\nInformation: an older version of the Linux kernel";
const KEPT: &str = "Pixodrome keeps 7.2.15-300.fc45.x86_64, an older version of the Linux kernel";

/// `done`: the driver is there. `found`: what is said of a kept kernel.
fn machine(done: bool, found: &str) -> FakeMachine {
    let roles = [
        ("performance", "performance-driver"),
        ("games", "protected-driver"),
    ];
    FakeMachine::fedora("45", "GNOME")
        .with_roles(CATALOGUE, &roles)
        .pci(&[("0x10de", "0x2b85", "0x030000")])
        .secure_boot(false, None)
        .command("check fonts", 1, "")
        .command("check performance", i32::from(!done), "")
        .command("check games", 1, "")
        .printing_command(KEPT_KERNEL_CHECK, found)
}

/// The older kernel comes with the driver if `brings` is not empty.
fn computer(machine: FakeMachine, brings: &str) -> FakeComputer {
    let driver = Execution::succeeds()
        .changing("check performance", 0)
        .making_say(KEPT_KERNEL_CHECK, brings);
    FakeComputer::new(machine)
        .when_run("install performance", driver)
        .when_run(
            "install fonts",
            Execution::succeeds().changing("check fonts", 0),
        )
}

fn apply(computer: &FakeComputer, options: &[&str], answers: &str) -> (Exit, String) {
    let (exit, output, errors) = run_apply(None, computer, options, answers);
    assert_eq!(errors, "");
    (exit, output)
}

fn warnings(machine: FakeMachine, options: &[&str]) -> Value {
    let arguments = [&["plan", "--json"], options].concat();
    let (_, output, _) = run_command(None, &FakeComputer::new(machine), &arguments, "");
    let plan: Value = serde_json::from_str(&output).unwrap();
    plan["warnings"].clone()
}

fn report(output: &str) -> &str {
    output.split_once("Report:\n").unwrap().1
}

#[test]
fn the_plan_gives_the_room_before_the_agreement() {
    let (exit, output) = apply(&computer(machine(false, ""), ""), &[], "k\nn\n");
    assert_eq!(exit, Exit::NothingApplied);
    let (plan, _) = output.split_once("Apply 2 changes").unwrap();
    for text in [
        POSSIBLE,
        "this downloads 500.0 MiB, and needs 2.0 GiB free in / and 400.0 MiB free in /boot",
        "no longer receive security fixes",
        "\"Protected Games\"",
        "--add games.",
    ] {
        assert!(plan.contains(text), "{text}\n{output}");
    }
    // The other driver brings its own kernel.
    let (_, output) = apply(
        &computer(machine(false, ""), ""),
        &["--add", "games"],
        "k\nn\n",
    );
    assert!(!output.contains(POSSIBLE), "{output}");
}

#[test]
fn the_json_has_a_code_before_and_another_after() {
    assert_eq!(
        warnings(machine(false, ""), &[]),
        json!([{
            "code": "older-kernel-possible",
            "driver": "performance",
            "download": 524_288_000,
            "needed": { "/": 2_147_483_648_u64, "/boot": 419_430_400 },
            "protected_games": ["games"],
        }])
    );
    assert_eq!(
        warnings(machine(true, FOUND), &[]),
        json!([{
            "code": "kernel-kept",
            "kernel": "7.2.15-300.fc45.x86_64",
            "newest": "7.4.0-300.fc45.x86_64",
            "driver_version": "580.196.11",
            "protected_games": ["games"],
        }])
    );
    assert_eq!(warnings(machine(true, ""), &[]), json!([]));
}

#[test]
fn the_report_names_the_kernel_that_is_kept() {
    let (exit, output) = apply(&computer(machine(false, ""), FOUND), &["--yes"], "");
    assert_eq!(exit, Exit::Success, "{output}");
    for text in [
        &format!("\nRemember: {KEPT}"),
        "could not be built for 7.4.0-300.fc45.x86_64",
        "no longer receives security fixes",
        "--add games.",
    ] {
        assert!(report(&output).contains(text), "{text}\n{output}");
    }

    let (_, output) = apply(&computer(machine(false, ""), ""), &["--yes"], "");
    assert!(!report(&output).contains("Remember"), "{output}");
}

#[test]
fn the_next_plan_explains_it_once() {
    // The report of another change does not repeat it.
    let (exit, output) = apply(&computer(machine(true, FOUND), ""), &["--yes"], "");
    assert_eq!(exit, Exit::Success, "{output}");
    assert_eq!(output.matches(KEPT).count(), 1, "{output}");
    assert!(output.contains(&format!("\nWarning: {KEPT}")), "{output}");
    assert!(!output.contains(POSSIBLE), "{output}");

    let (_, output) = apply(&computer(machine(true, ""), ""), &["--yes"], "");
    assert!(!output.contains("older version"), "{output}");
}
