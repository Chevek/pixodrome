//! A startup menu that ignores the default kernel: said before the agreement, in the report
//! and before Secure Boot is turned on. With the real root helper, on a simulated computer.

mod harness;

use std::io::ErrorKind;

use harness::fake_computer::fake_machine::FakeMachine;
use harness::fake_computer::{Execution, FakeComputer};
use harness::{run_apply, run_command};
use pixodrome_cli::Exit;
use serde_json::{Value, json};

const CATALOGUE: &str = r#"
format = 1

[[modification]]
id = "driver"
mode = "auto"
choice = "nvidia"
title = "Driver"
windows = "Driver"
summary = "Installs a driver."
takes_effect = "restart"
needed_to_start = true
check = "check driver"
commands = "install driver"

[[modification]]
id = "fedora-default"
mode = "optional"
default = false
before_secure_boot = true
title = "Fedora by Default"
windows = "msconfig"
summary = "Starts the kernel of Fedora by default."
takes_effect = "restart"
needed_to_start = true
check = "check fedora-default"
commands = "set fedora-default"

[[leftover]]
id = "other-kernel"
unsigned_kernel = true
title = "Another Kernel"
explanation = "A kernel that nothing signs."
check = "check other-kernel"
"#;

const SETTINGS: &str = "/etc/default/grub";
/// What the terminal must not cut, and what the JSON gives.
const COMMAND: &str = r"printf '\nGRUB_DEFAULT=saved\n' | sudo tee -a /etc/default/grub && sudo grub2-mkconfig -o /boot/grub2/grub.cfg";
const IGNORED: &str = "the startup menu of this computer always starts the same line";
const DRIVER: &str = "the kernel that starts may not have driver";
const CHOICE: &str = "fedora-default cannot work";

/// Where everything is to do, and the script that chooses the kernel fails.
fn computer(settings: impl FnOnce(FakeMachine) -> FakeMachine) -> FakeComputer {
    let roles = [
        ("driver", "performance-driver"),
        ("fedora-default", "fedora-by-default"),
        ("other-kernel", "other-cachyos"),
    ];
    let machine = settings(FakeMachine::fedora("45", "GNOME"));
    let machine = machine
        .with_roles(CATALOGUE, &roles)
        .pci(&[("0x10de", "0x2b85", "0x030000")])
        .secure_boot(false, None)
        .command("check driver", 1, "")
        .command("check fedora-default", 1, "")
        .command("check other-kernel", 1, "");
    FakeComputer::new(machine)
        .when_run(
            "install driver",
            Execution::succeeds().changing("check driver", 0),
        )
        .when_run("set fedora-default", Execution::fails(1))
}

fn ignoring() -> FakeComputer {
    computer(|machine| machine.file(SETTINGS, "GRUB_DEFAULT=0\n"))
}

fn hidden() -> FakeComputer {
    computer(|machine| machine.unreadable(SETTINGS, ErrorKind::PermissionDenied))
}

fn apply(computer: &FakeComputer, options: &[&str], answers: &str) -> (Exit, String) {
    let (exit, output, errors) = run_apply(None, computer, options, answers);
    assert_eq!(errors, "");
    (exit, output)
}

fn plan(computer: &FakeComputer, options: &[&str]) -> Value {
    let arguments = [&["plan", "--json"], options].concat();
    let (_, output, _) = run_command(None, computer, &arguments, "");
    let mut plan: Value = serde_json::from_str(&output).unwrap();
    // It comes with every driver to build: kept_kernel.rs tests it.
    let warnings = plan["warnings"].as_array_mut().unwrap();
    warnings.retain(|warning| warning["code"] != "older-kernel-possible");
    plan
}

#[test]
fn the_plan_gives_the_command_before_the_agreement() {
    let (exit, output) = apply(&ignoring(), &["--add", "fedora-default"], "k\nn\n");
    assert_eq!(exit, Exit::NothingApplied);
    let (plan, _) = output.split_once("Apply 2 changes").unwrap();
    for text in [
        &format!("\nWarning: {IGNORED}"),
        DRIVER,
        CHOICE,
        &format!("{COMMAND} (then run Pixodrome again)."),
    ] {
        assert!(plan.contains(text), "{text}\n{output}");
    }
    assert!(plan.contains("startup menu that starts the default kernel: no"));
}

#[test]
fn an_unreadable_setting_is_not_affirmed() {
    let (_, output) = apply(&hidden(), &[], "k\nn\n");
    assert!(output.contains("could not read the file /etc/default/grub"));
    assert!(output.contains(COMMAND), "{output}");
    assert!(!output.contains(IGNORED), "{output}");
    assert!(output.contains("startup menu that starts the default kernel: undetermined"));
}

#[test]
fn the_json_has_a_code_for_each() {
    let ignored = plan(&ignoring(), &["--add", "fedora-default"]);
    assert_eq!(ignored["detections"]["default-kernel-followed"], "no");
    assert_eq!(
        ignored["warnings"],
        json!([{
            "code": "default-kernel-ignored",
            "driver": "driver",
            "kernel_choice": "fedora-default",
            "command": COMMAND,
        }])
    );
    assert_eq!(
        plan(&hidden(), &[])["warnings"],
        json!([{
            "code": "default-kernel-unknown",
            "driver": "driver",
            "kernel_choice": null,
            "check_command": "sudo grep GRUB_DEFAULT= /etc/default/grub",
            "command": COMMAND,
        }])
    );
    let followed = computer(|machine| machine);
    assert_eq!(plan(&followed, &[])["warnings"], json!([]));
}

#[test]
fn the_driver_is_installed_and_the_report_promises_no_kernel() {
    let computer = ignoring();
    let (exit, output) = apply(&computer, &["--yes"], "");
    assert_eq!(exit, Exit::Success, "{output}");
    assert_eq!(computer.executed(), ["install driver"]);
    let (_, report) = output.split_once("Report:\n").unwrap();
    assert!(
        report.contains(&format!("\nRemember: {IGNORED}")),
        "{output}"
    );
    assert!(report.contains(COMMAND), "{output}");

    // The choice of the kernel fails: the driver is there all the same.
    let computer = ignoring();
    let (exit, output) = apply(&computer, &["--yes", "--add", "fedora-default"], "");
    assert_eq!(exit, Exit::Incomplete);
    assert_eq!(
        computer.executed(),
        ["install driver", "set fedora-default"]
    );
    let (_, report) = output.split_once("Report:\n").unwrap();
    assert!(report.contains(CHOICE), "{output}");

    // With a menu that follows, nothing to recall.
    let (_, output) = apply(&self::computer(|machine| machine), &["--yes"], "");
    assert!(!output.contains("Remember"), "{output}");
}

/// Secure Boot refuses the other kernel, which such a menu may start.
#[test]
fn it_is_said_before_secure_boot_is_turned_on() {
    for done in [false, true] {
        let mut computer = ignoring();
        computer.machine = std::mem::take(&mut computer.machine)
            .command("check driver", 0, "")
            .command("check other-kernel", 0, "")
            .command("check fedora-default", i32::from(!done), "");
        let (_, output) = apply(&computer, &["--refuse", "driver"], "c\nn\nn\n");
        let (_, after) = output.split_once("Your answer [K/c]: ").unwrap();
        assert!(after.contains(&format!("\nWarning: {IGNORED}")), "{output}");
        assert!(after.contains(CHOICE), "{output}");
    }
}
