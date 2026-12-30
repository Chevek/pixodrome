//! A part of the NVIDIA driver that Fedora alone left unfinished: what the plan says of it, in text and
//! in JSON, and the repair, with the real root helper, on a simulated computer.

mod harness;

use harness::fake_computer::fake_machine::FakeMachine;
use harness::fake_computer::{Execution, FakeComputer};
use harness::{run_apply, run_command};
use pixodrome_cli::Exit;
use pixodrome_engine::{DRIVER_MODULE_CHECK, DRIVER_MODULE_KERNELS, UNFINISHED_DRIVER_CHECK};
use serde_json::{Value, json};

const CATALOGUE: &str = r#"
format = 1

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
check_in_place = "find performance"
commands = "install performance"
"#;

const OLD: &str = "7.3.9-300.fc45.x86_64";
const NEW: &str = "7.3.11-300.fc45.x86_64";

fn machine(found: &str) -> FakeMachine {
    FakeMachine::fedora("45", "GNOME")
        .with_roles(CATALOGUE, &[("performance", "performance-driver")])
        .pci(&[("0x10de", "0x2b85", "0x030000")])
        .secure_boot(false, None)
        .command("check performance", 1, "")
        .command("find performance", 0, "")
        .printing_command(UNFINISHED_DRIVER_CHECK, found)
}

fn plan(machine: FakeMachine, options: &[&str]) -> String {
    let arguments = [&["plan"], options].concat();
    let (_, output, errors) = run_command(None, &FakeComputer::new(machine), &arguments, "");
    assert_eq!(errors, "");
    output
}

/// The first warning, on one line.
fn told(machine: FakeMachine, options: &[&str]) -> String {
    let output = plan(machine, options);
    let mut paragraphs = output.split("\n\n");
    let warning = paragraphs.find(|p| p.trim_start().starts_with("Warning: "));
    let warning = warning.unwrap_or_else(|| panic!("{output}"));
    warning.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[test]
fn the_plan_says_what_happened_what_starts_and_what_repairs_it() {
    let found = format!("{NEW} {OLD} cut-short /tmp 2988441600 3145728000 -");
    assert_eq!(
        told(machine(&found), &[]),
        format!(
            "Warning: the NVIDIA driver is not ready for {NEW}, a newer version of the Linux kernel, \
             the core of the system. The part of the driver built for this kernel is incomplete: its \
             file is cut short, because there was not enough space in /tmp, the folder of temporary \
             files, where Fedora builds it by itself after an update. This folder can hold 2850 MiB \
             in all, and the build can take up to 3000 MiB. Meanwhile, the computer starts with \
             {OLD}, which has this driver. This plan repairs it, with performance below: {NEW} then \
             becomes the default kernel. Pixodrome builds it on the disk when /tmp is too small. \
             Fedora does not: this can happen again after an update of the kernel or of the driver. \
             If so, run pixodrome-cli apply again."
        )
    );
}

#[test]
fn a_cause_that_is_not_known_is_not_named() {
    let found = format!("{NEW} {OLD} cut-short - 2988441600 3145728000 -");
    let text = told(machine(&found), &[]);
    assert!(
        text.contains("its file is cut short. Meanwhile, the computer starts with"),
        "{text}"
    );
    assert!(
        text.contains("This plan repairs it, with performance below"),
        "{text}"
    );
    for guess in ["/tmp", "space", "MiB", "because"] {
        assert!(!text.contains(guess), "{guess}: {text}");
    }
}

#[test]
fn the_user_must_free_some_space_if_the_disk_lacks_it_too() {
    let found = format!("{NEW} {OLD} not-built /tmp 2988441600 3145728000 1258291200");
    let text = told(machine(&found), &[]);
    for part in [
        "The part of the driver made for this kernel could not be built, because there was not enough",
        "Before that, free some space on the disk: the build can take up to 3000 MiB, and 1200 MiB are free.",
    ] {
        assert!(text.contains(part), "{part}\n{text}");
    }
    let text = told(machine(&found), &["--refuse", "performance"]);
    assert!(
        text.ends_with("This plan does not repair it: this driver is left out of it."),
        "{text}"
    );
}

#[test]
fn the_kernel_in_use_has_the_reason_in_the_first_warning() {
    let found = format!("{NEW} - not-built /tmp 9437184000 3145728000 -");
    let machine = machine(&found)
        .command(DRIVER_MODULE_CHECK, 1, "")
        .printing_command(DRIVER_MODULE_KERNELS, OLD);
    let text = told(machine, &[]);
    for part in [
        "does not have its module",
        "could not be built, because there was no space left in /tmp",
        &format!("The kernel {OLD} has it. To start with it"),
        "This plan repairs the driver, with performance below",
    ] {
        assert!(text.contains(part), "{part}\n{text}");
    }
    assert!(!text.contains("Fedora does not"), "{text}");
}

#[test]
fn the_json_gives_the_facts_and_never_a_guess() {
    let warnings = |machine: FakeMachine| -> Value {
        let plan: Value = serde_json::from_str(&plan(machine, &["--json"])).unwrap();
        plan["warnings"].clone()
    };
    let found = format!("{NEW} {OLD} cut-short /tmp 2988441600 3145728000 1000");
    assert_eq!(
        warnings(machine(&found)),
        json!([{
            "code": "driver-unfinished",
            "kernel": NEW,
            "starts": OLD,
            "state": "cut-short",
            "cause": { "code": "tmp-too-small", "size": 2_988_441_600_u64 },
            "needed": 3_145_728_000_u64,
            "free_on_disk": 1000,
            "repair": "performance",
        }])
    );
    for (place, cause) in [
        ("-", Value::Null),
        ("/var/tmp", json!({ "code": "disk-full" })),
        ("/tmp", json!({ "code": "tmp-full" })),
    ] {
        let found = format!("{NEW} - not-built {place} 9437184000 3145728000 -");
        let machine = machine(&found)
            .command(DRIVER_MODULE_CHECK, 1, "")
            .printing_command(DRIVER_MODULE_KERNELS, OLD);
        assert_eq!(
            warnings(machine)[0]["unfinished"],
            json!({
                "kernel": NEW,
                "state": "not-built",
                "cause": cause,
                "needed": 3_145_728_000_u64,
                "free_on_disk": null,
            })
        );
    }
}

#[test]
fn applying_the_plan_repairs_it_and_nothing_is_left_to_say() {
    let found = format!("{NEW} {OLD} cut-short /tmp 2988441600 3145728000 -");
    let repair = Execution::succeeds()
        .changing("check performance", 0)
        .making_say(UNFINISHED_DRIVER_CHECK, "");
    let computer = FakeComputer::new(machine(&found)).when_run("install performance", repair);
    let (exit, output, errors) = run_apply(None, &computer, &["--yes"], "");
    assert_eq!((exit, &errors[..]), (Exit::Success, ""), "{output}");
    assert_eq!(output.matches("is not ready for").count(), 1, "{output}");
    let (_, output, _) = run_apply(None, &computer, &["--yes"], "");
    assert!(output.contains("Nothing to apply."), "{output}");
    assert!(!output.contains("is not ready for"), "{output}");
}
