//! `pixodrome-cli apply` and Secure Boot: the question before the plan, and what comes
//! before the user changes it in the settings of the firmware.

#[path = "../../application/tests/fake_computer/mod.rs"]
mod fake_computer;

use fake_computer::fake_machine::FakeMachine;
use fake_computer::{Execution, FakeComputer};
use pixodrome_cli::{Exit, Session, run};
use pixodrome_engine::INSTALLED_CATALOGUE;

/// The kernels and the drivers of the real catalogue, in short.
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
id = "fast-kernel"
mode = "optional"
default = true
unsigned_kernel = true
when_none = ["secure-boot"]
title = "Fast Kernel"
windows = "None"
summary = "Installs a kernel."
check = "check fast-kernel"
takes_effect = "restart"
needed_to_start = true
commands = "install fast-kernel"
"#;

/// An AMD computer with all of it to do.
fn computer(secure_boot: bool) -> FakeComputer {
    let machine = FakeMachine::fedora("45", "GNOME")
        .file(INSTALLED_CATALOGUE, CATALOGUE)
        .secure_boot(secure_boot, None)
        .command("check fonts", 1, "")
        .command("check fast-kernel", 1, "");
    let applied = |check| Execution::succeeds().changing(check, 0);
    FakeComputer::new(machine)
        .when_run("install fonts", applied("check fonts"))
        .when_run("install fast-kernel", applied("check fast-kernel"))
}

/// The exit code and the output, with these answers.
fn apply(computer: &FakeComputer, options: &[&str], answers: &str) -> (Exit, String) {
    let arguments = ["apply"].iter().chain(options);
    let arguments: Vec<_> = arguments.map(|a| a.to_string()).collect();
    let (mut output, mut errors) = (Vec::new(), Vec::new());
    let session = Session {
        terminal: None,
        errors_in_terminal: false,
        input: &mut answers.as_bytes(),
        helper: computer,
        executor: computer,
        restarter: computer,
    };
    let exit = run(
        &arguments,
        &computer.machine,
        session,
        &mut output,
        &mut errors,
    )
    .unwrap();
    assert_eq!(String::from_utf8(errors).unwrap(), "");
    (exit, String::from_utf8(output).unwrap())
}

const UNSIGNED: &str = "nothing signs fast-kernel for Secure Boot, which is off. If you turn Secure Boot on \
     later, it will not start any more. Before that, run pixodrome-cli apply";

#[test]
fn the_plan_and_the_report_say_that_the_kernel_is_not_signed() {
    let (exit, output) = apply(&computer(false), &["--yes"], "");
    assert_eq!(exit, Exit::Success);
    let (plan, report) = output.split_once("Report:\n").unwrap();
    assert!(plan.contains(&format!("\nWarning: {UNSIGNED}")), "{output}");
    assert!(
        report.contains(&format!("\nRemember: {UNSIGNED}")),
        "{output}"
    );

    // Not of a kernel that did not come.
    let failed = computer(false).when_run("install fast-kernel", Execution::fails(1));
    let (_, output) = apply(&failed, &["--yes"], "");
    let (_, report) = output.split_once("Report:\n").unwrap();
    assert!(!report.contains(UNSIGNED), "{output}");
    let (_, output) = apply(&computer(true), &["--yes"], "");
    assert!(!output.contains(UNSIGNED), "{output}");
}
