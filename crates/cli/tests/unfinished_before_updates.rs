//! What an earlier application left unfinished, and that the next start needs, before an update
//! whose restart would be that start: `apply` finishes it first, with the real root helper on a
//! simulated computer.

mod harness;

use harness::fake_computer::fake_machine::FakeMachine;
use harness::fake_computer::{Execution, FakeComputer};
use harness::run_apply;
use pixodrome_application::session::Restart;
use pixodrome_cli::Exit;
use pixodrome_engine::INSTALLED_CATALOGUE;

const CATALOGUE: &str = r#"
format = 1

[[modification]]
id = "settings"
mode = "auto"
title = "Settings"
windows = "None"
summary = "Changes settings."
check = "check settings"
takes_effect = "restart"
commands = "change settings"

[[modification]]
id = "kernel"
mode = "auto"
title = "Kernel"
windows = "None"
summary = "Installs a kernel."
check = "check kernel"
takes_effect = "restart"
needed_to_start = true
commands = "install kernel"
"#;

const FIRST: &str = "\nInstall the system updates first? [y/N] ";
const APPLY: &str = "\nApply 1 change to this computer? [y/N] ";

fn apply(computer: &FakeComputer, options: &[&str], answers: &str) -> (Exit, String) {
    let (exit, output, errors) = run_apply(None, computer, options, answers);
    assert_eq!(errors, "");
    (exit, output)
}

fn succeeds(check: &str) -> Execution {
    Execution::succeeds().changing(check, 0)
}

fn updates() -> Execution {
    Execution::succeeds().transaction(&["U app 2-1", "O app 1-1"])
}

/// The settings wait for a restart, and the kernel failed: the end said not to restart.
fn after_the_failure_of_the_kernel() -> FakeComputer {
    let machine = FakeMachine::fedora("45", "GNOME")
        .file(INSTALLED_CATALOGUE, CATALOGUE)
        .command("check settings", 1, "")
        .command("check kernel", 1, "");
    let computer = FakeComputer::new(machine)
        .when_run("change settings", succeeds("check settings"))
        .when_run("install kernel", Execution::fails(1));
    let (_, output) = apply(&computer, &["--yes"], "");
    assert!(
        output.contains("Better not restart yet: kernel is not done"),
        "{output}"
    );
    assert_eq!(computer.restarts(), []);
    computer.when_run("install kernel", succeeds("check kernel"))
}

#[test]
fn what_the_next_start_needs_is_finished_before_the_updates() {
    let computer = after_the_failure_of_the_kernel().with_updates(updates());
    // Apply, restart.
    let (exit, output) = apply(&computer, &[], "y\ny\n");
    assert!(!output.contains(FIRST), "{output}");
    assert!(output.contains(APPLY), "{output}");
    assert_eq!(exit, Exit::Success, "{output}");
    assert_eq!(computer.restarts(), [Restart::Normal]);
    assert!(!computer.has_installed_the_updates());
}
