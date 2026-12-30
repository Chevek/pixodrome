//! After a release upgrade, the driver "Protected Games" still has the kernel of the former version
//! of Fedora: what the plan says of it, in the text and in the JSON.

mod harness;

use harness::fake_computer::fake_machine::FakeMachine;
use harness::fake_computer::{Execution, FakeComputer};
use harness::{run_apply, run_command};
use pixodrome_cli::Exit;
use pixodrome_engine::{SIGNED_DRIVER_IMAGE_CHECK, SIGNED_DRIVER_KERNEL};
use serde_json::{Value, json};

const CATALOGUE: &str = r#"
format = 1

[[modification]]
id = "games"
mode = "optional"
default = false
choice = "nvidia"
title = "Games"
windows = "Driver"
summary = "Installs a driver with its kernel."
takes_effect = "restart"
check = "check games"
check_reports_updates = true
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

const LEFT: &str = "\nWarning: this computer has Fedora 45, but its Linux kernel, the core of the \
    system, is still 7.3.9-300.fc44.x86_64, made for Fedora 44. The NVIDIA driver \"Protected Games\" \
    keeps it, and the updates of Fedora do not replace it, even if the desktop says that everything \
    is up to date. Until it is replaced, this kernel gets no more updates: sooner or later, it will lack \
    security fixes. ";

/// `update`: what the check of the driver answers. `image`: the same for its image alone.
fn computer(update: i32, image: i32) -> FakeComputer {
    let roles = [
        ("games", "protected-driver"),
        ("key", "enrol-universal-blue-key"),
    ];
    let machine = FakeMachine::fedora("45", "GNOME")
        .with_roles(CATALOGUE, &roles)
        .pci(&[("0x10de", "0x2b85", "0x030000")])
        .secure_boot(true, None)
        .command("check key", 0, "")
        .command("check games", update, "")
        .command(SIGNED_DRIVER_IMAGE_CHECK, image, "")
        .printing_command(SIGNED_DRIVER_KERNEL, "7.3.9-300.fc44.x86_64\n");
    let replaced = Execution::succeeds()
        .changing("check games", 0)
        .making_say(SIGNED_DRIVER_KERNEL, "7.3.11-300.fc45.x86_64\n");
    FakeComputer::new(machine).when_run("install games", replaced)
}

fn warnings(computer: &FakeComputer, options: &[&str]) -> Value {
    let arguments = [&["plan", "--json"], options].concat();
    let (_, output, _) = run_command(None, computer, &arguments, "");
    serde_json::from_str::<Value>(&output).unwrap()["warnings"].take()
}

#[test]
fn the_warning_says_whether_this_plan_replaces_the_kernel() {
    let refused = &["--refuse", "games"][..];
    for (computer, options, end, replacement) in [
        (
            computer(10, 10),
            &[][..],
            "This plan replaces it, together with the driver.\n",
            "in-this-plan",
        ),
        (
            computer(0, 0),
            &[],
            "Pixodrome knows of nothing newer to replace it with yet: run it again later.\n",
            "none-yet",
        ),
        (
            computer(11, 11),
            &[],
            "Pixodrome could not check whether a newer kernel is ready: run it again later, with a \
             working Internet connection.\n",
            "unknown",
        ),
        (
            computer(10, 10),
            refused,
            "A newer kernel is ready with this driver, but this plan leaves the driver out: see why \
             below.\n",
            "left-out",
        ),
    ] {
        let arguments = [&["plan"], options].concat();
        let (exit, output, errors) = run_command(None, &computer, &arguments, "");
        assert_eq!((exit, errors.as_str()), (Exit::Success, ""));
        assert!(output.contains(&format!("{LEFT}{end}")), "{end}\n{output}");
        assert_eq!(
            warnings(&computer, options)[0],
            json!({
                "code": "kernel-of-former-fedora",
                "kernel": "7.3.9-300.fc44.x86_64",
                "kernel_fedora": 44,
                "fedora": 45,
                "replacement": replacement,
            })
        );
    }
}

#[test]
fn it_is_over_once_the_kernel_is_replaced() {
    let computer = computer(10, 10);
    let (exit, output, errors) = run_apply(None, &computer, &[], "k\ny\n");
    assert_eq!((exit, errors.as_str()), (Exit::Success, ""), "{output}");
    assert_eq!(computer.executed(), ["install games"]);
    let left = warnings(&computer, &[]);
    let codes = left.as_array().unwrap().iter().map(|w| &w["code"]);
    assert!(
        !Vec::from_iter(codes).contains(&&json!("kernel-of-former-fedora")),
        "{left}"
    );
}
