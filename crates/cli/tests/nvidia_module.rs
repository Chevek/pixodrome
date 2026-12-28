//! The module of the NVIDIA driver of Terra, that the preliminary update builds before the
//! restart, with the real root helper on a simulated machine.

mod harness;

use harness::fake_computer::fake_machine::FakeMachine;
use harness::fake_computer::{Execution, FakeComputer, Other};
use harness::run_apply;
use pixodrome_application::ONLY_HELD_BACK;
use pixodrome_application::session::Restart;
use pixodrome_application::update::module::{PREPARE_WITH_MODULE, build};
use pixodrome_application::update::{ARM, PREPARE, PREPARE_AS_READ};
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
        .when_run("install fonts", Execution::succeeds())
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
    for (computer, prepare) in [(without_driver, PREPARE), (without_change, PREPARE_AS_READ)] {
        let (_, output) = apply(&computer, "y\ny\n");
        assert!(!output.contains("Building"), "{output}");
        assert!(computer.executed().contains(&prepare.trim().to_owned()));
        assert_eq!(computer.restarts(), [Restart::Normal]);
    }
}

fn failure() -> Execution {
    Execution::fails(1)
        .printing("nv.c:1:2: error: unknown thing")
        .printing("All the messages: /var/log/pixodrome/nvidia-7.1-1.fc45.x86_64.log")
}

#[test]
fn a_new_kernel_without_its_driver_waits_and_the_rest_is_installed() {
    let computer = computer()
        .with_modules_to_build(&[KERNEL, FALLBACK])
        .when_the_module_is_built(KERNEL, failure());
    let (_, output) = apply(&computer, "y\ny\n");
    let failed = "The NVIDIA driver could not be built for the Linux kernel 7.1-1.fc45.x86_64.\n   \
                  | nv.c:1:2: error: unknown thing\n   \
                  | All the messages: /var/log/pixodrome/nvidia-7.1-1.fc45.x86_64.log\n\
                  The update goes on.\n";
    assert!(output.contains(failed), "{output}");
    assert!(
        output.contains("   1 of 1: for the Linux kernel 7.2-1.fc45.x86_64\n"),
        "{output}"
    );
    let held = "Held back: the Linux kernel 7.1-1.fc45.x86_64, as the NVIDIA driver could not be \
                built for it. The kernels already installed stay.\n   \
                The messages of the build: /var/log/pixodrome/nvidia-7.1-1.fc45.x86_64.log\n   \
                Packages: kernel-core 7.1-1.fc45.x86_64\n\
                The next update of the system by Pixodrome tries again.\n\
                Preparing the system updates.";
    assert!(output.contains(held), "{output}");
    assert_eq!(builds_of(&computer, FALLBACK), 1);
    assert_eq!(computer.restarts(), [Restart::Normal]);
    computer.start_again();
    assert!(computer.has_installed_the_updates());
}

#[test]
fn a_new_driver_that_fails_for_the_current_kernel_waits_and_the_new_kernel_gets_the_older_one() {
    let computer = computer()
        .with_a_new_driver_for(&[FALLBACK])
        .then_needing_a_module_for(KERNEL)
        .when_the_module_is_built(FALLBACK, failure());
    let (_, output) = apply(&computer, "y\ny\n");
    let held = "Held back: the NVIDIA driver 620.2-1.fc45, as it could not be built for the Linux \
                kernel 7.2-1.fc45.x86_64, which stays. The installed one stays.\n";
    assert!(output.contains(held), "{output}");
    assert!(!output.contains("Held back: the Linux kernel"), "{output}");
    assert_eq!(builds_of(&computer, FALLBACK), 1);
    assert_eq!(builds_of(&computer, KERNEL), 1);
    assert_eq!(computer.restarts(), [Restart::Normal]);
}

#[test]
fn both_wait_if_the_older_driver_does_not_build_for_the_new_kernel_either() {
    let computer = computer()
        .with_a_new_driver_for(&[FALLBACK])
        .then_needing_a_module_for(KERNEL)
        .when_the_module_is_built(FALLBACK, failure())
        .when_the_module_is_built(KERNEL, failure());
    let (_, output) = apply(&computer, "y\ny\n");
    assert!(output.contains("Held back: the NVIDIA driver"), "{output}");
    assert!(output.contains("Held back: the Linux kernel"), "{output}");
    assert_eq!(computer.restarts(), [Restart::Normal]);
}

/// The computer after an update that held back a kernel.
fn updated_without_the_kernel() -> FakeComputer {
    let computer = computer()
        .with_modules_to_build(&[KERNEL])
        .when_the_module_is_built(KERNEL, failure())
        // Not enough by itself to apply anything.
        .installing_the_updates_hours_ago(48);
    apply(&computer, "y\ny\n");
    computer.start_again();
    computer
}

#[test]
fn what_is_held_back_does_not_prevent_the_application() {
    let computer = updated_without_the_kernel();
    let (_, output) = apply(&computer, "y\n");
    let held = "The rest of the system is up to date.\nHeld back: the Linux kernel 7.1-1.fc45.x86_64, as the \
                NVIDIA driver could not be built for it.";
    assert!(output.contains(held), "{output}");
    assert!(!output.contains("must be installed first"), "{output}");
    assert!(computer.executed().contains(&"install fonts".to_owned()));
}

#[test]
fn a_repository_that_does_not_answer_prevents_saying_that_the_rest_is_up_to_date() {
    let ids = ["copr:someone:games"];
    let computer = updated_without_the_kernel().with_unreachable_repositories(&ids, ONLY_HELD_BACK);
    let (_, output) = apply(&computer, "y\n");
    let held = "may not be up to date: copr:someone:games. This does not prevent anything else.\n\
                No other update was found in the repositories that answer.\n\
                Held back: the Linux kernel 7.1-1.fc45.x86_64, as the NVIDIA driver could not be \
                built for it.";
    assert!(output.contains(held), "{output}");
    assert!(!output.contains("is up to date"), "{output}");
    assert!(computer.executed().contains(&"install fonts".to_owned()));
}

#[test]
fn an_update_of_gnome_software_comes_first_even_if_the_rest_is_held_back() {
    let computer = updated_without_the_kernel().with_an_update_of(Other::Software);
    let (_, output) = apply(&computer, "n\ny\n");
    assert!(output.contains("by GNOME Software"), "{output}");
    assert!(!computer.executed().contains(&"install fonts".to_owned()));
    assert!(computer.has_an_update_of(Other::Software));
}

#[test]
fn the_next_update_tries_again_to_build_what_was_held_back() {
    let computer = updated_without_the_kernel();
    computer.publish_updates(Execution::succeeds().transaction(&["I kernel-core 7.1-1"]));
    computer.needing_modules_again(&[KERNEL]);
    let (_, output) = apply(&computer, "y\ny\n");
    assert!(!output.contains("Held back"), "{output}");
    assert_eq!(builds_of(&computer, KERNEL), 2);
    assert_eq!(computer.restarts(), [Restart::Normal, Restart::Normal]);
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

#[test]
fn dnf_is_not_blamed_for_the_preparation_of_the_driver() {
    let computer = computer()
        .with_modules_to_build(&[KERNEL])
        .failing_to_prepare_the_modules();
    let (_, output) = apply(&computer, "y\ny\n");
    let why = "The updates failed: what the NVIDIA driver needs could not be prepared (error 1).";
    assert!(output.contains(why), "{output}");
    assert_nothing_is_left(&computer);
}
