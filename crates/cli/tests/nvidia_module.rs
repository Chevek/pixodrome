//! The module of the NVIDIA driver of Terra, that the preliminary update builds before the
//! restart, with the real root helper on a simulated machine.

mod harness;

use harness::fake_computer::fake_machine::FakeMachine;
use harness::fake_computer::{Execution, FakeComputer};
use harness::run_apply;
use pixodrome_application::session::Restart;
use pixodrome_application::update::module::{PREPARE_WITH_MODULE, build};
use pixodrome_application::update::{ARM, PREPARE};
use pixodrome_cli::Exit;
use pixodrome_engine::INSTALLED_CATALOGUE;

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

const KERNEL: &str = "7.1-1.fc45.x86_64";
const FALLBACK: &str = "7.2-1.fc45.x86_64";

/// A new kernel waits.
fn computer() -> FakeComputer {
    let machine = FakeMachine::fedora("45", "GNOME")
        .file(INSTALLED_CATALOGUE, CATALOGUE)
        .command("check fonts", 1, "");
    FakeComputer::new(machine)
        .with_updates(Execution::succeeds().transaction(&["I kernel-core 7.1-1"]))
}

fn apply(computer: &FakeComputer, answers: &str) -> (Exit, String) {
    let (exit, output, errors) = run_apply(None, computer, &[], answers);
    assert_eq!(errors, "");
    (exit, output)
}

fn builds_of(computer: &FakeComputer, kernel: &str) -> usize {
    let commands = build(kernel).unwrap();
    let executed = computer.executed();
    executed.iter().filter(|run| **run == commands).count()
}

/// Neither an update for the next start nor what the build made.
fn assert_nothing_is_left(computer: &FakeComputer) {
    assert!(!computer.has_files_of_a_module_build());
    assert!(!computer.has_a_prepared_update());
    computer.start_again();
    assert!(!computer.has_installed_the_updates());
}

#[test]
fn builds_the_driver_for_each_kernel_and_says_how_it_goes() {
    let computer = computer().with_modules_to_build(&[KERNEL, FALLBACK]);
    let (_, output) = apply(&computer, "y\ny\n");
    let (building, after) = output
        .split_once("Building the NVIDIA driver. This can take several minutes. Do not turn off this computer.\n")
        .unwrap();
    assert!(building.contains("Looking for what the NVIDIA driver needs."));
    let builds = "   1 of 2: for the Linux kernel 7.1-1.fc45.x86_64\n   \
                  2 of 2: for the Linux kernel 7.2-1.fc45.x86_64\n\
                  Preparing the system updates.";
    assert!(after.starts_with(builds), "{after}");
    assert_eq!(computer.restarts(), [Restart::Normal]);
    assert!(!computer.has_files_of_a_module_build());
    computer.start_again();
    assert!(computer.has_installed_the_updates());
}

#[test]
fn builds_nothing_without_the_driver_or_without_a_change_for_it() {
    let without_driver = computer();
    let without_change = computer().with_modules_to_build(&[]);
    for computer in [without_driver, without_change] {
        let (_, output) = apply(&computer, "y\ny\n");
        assert!(!output.contains("Building"), "{output}");
        assert!(computer.executed().contains(&PREPARE.trim().to_owned()));
        assert_eq!(computer.restarts(), [Restart::Normal]);
    }
}

#[test]
fn a_build_that_fails_cancels_the_update_with_its_reason() {
    let failure = Execution::fails(1)
        .printing("nv.c:1:2: error: unknown thing")
        .printing("All the messages: /var/log/pixodrome/nvidia-7.1-1.fc45.x86_64.log");
    let computer = computer()
        .with_modules_to_build(&[KERNEL, FALLBACK])
        .when_the_module_is_built(KERNEL, failure);
    let (exit, output) = apply(&computer, "y\ny\n");
    let reason = "The updates failed: the NVIDIA driver could not be built for the Linux kernel \
                  7.1-1.fc45.x86_64, which would display nothing without it.\nThe last messages:\n   \
                  | nv.c:1:2: error: unknown thing\n   \
                  | All the messages: /var/log/pixodrome/nvidia-7.1-1.fc45.x86_64.log\n";
    assert!(output.contains(reason), "{output}");
    assert_eq!(exit, Exit::NothingApplied);
    assert_eq!(computer.restarts(), []);
    assert_nothing_is_left(&computer);
}

#[test]
fn a_stop_interrupts_the_build_and_removes_its_files() {
    let computer = computer()
        .with_modules_to_build(&[KERNEL, FALLBACK])
        .when_the_module_is_built(KERNEL, Execution::succeeds().stopped_meanwhile());
    let (exit, output) = apply(&computer, "y\ny\n");
    assert!(
        output.contains("Stopping: the build of the NVIDIA driver is interrupted, then the updates are cancelled."),
        "{output}"
    );
    assert!(output.contains("The updates are cancelled. Nothing was installed."));
    assert_eq!(exit, Exit::NothingApplied);
    assert_eq!(builds_of(&computer, FALLBACK), 0);
    assert_nothing_is_left(&computer);
}

#[test]
fn a_refusal_of_the_restart_removes_the_modules() {
    let computer = computer().with_modules_to_build(&[KERNEL]);
    let (_, output) = apply(&computer, "y\nn\n");
    assert!(output.contains("The updates are cancelled. Nothing was installed."));
    assert_nothing_is_left(&computer);
}

#[test]
fn says_that_files_of_the_build_stay() {
    let computer = computer()
        .with_modules_to_build(&[KERNEL])
        .without_cleaning_the_modules();
    let (_, output) = apply(&computer, "y\nn\n");
    assert!(
        output.contains("Warning: files made to build the NVIDIA driver could not all be removed."),
        "{output}"
    );
}

#[test]
fn what_is_prepared_again_only_builds_what_is_missing() {
    let other = Execution::succeeds().transaction(&["I kernel-core 7.2-1"]);
    let computer = computer()
        .with_modules_to_build(&[KERNEL])
        .preparing_something_else_meanwhile(other)
        .then_needing_a_module_for(FALLBACK);
    apply(&computer, "y\ny\ny\n");
    assert_eq!(builds_of(&computer, KERNEL), 1);
    assert_eq!(builds_of(&computer, FALLBACK), 1);
    let executed = computer.executed();
    let prepare = PREPARE_WITH_MODULE.trim();
    assert_eq!(executed.iter().filter(|run| *run == prepare).count(), 2);
    assert!(executed.contains(&ARM.to_owned()));
}
