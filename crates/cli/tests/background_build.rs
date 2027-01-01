//! A driver is still being built in the background, after an update made without Pixodrome:
//! `apply` proposes no restart before it is ready, with the real root helper on a simulated
//! computer.

mod harness;

use harness::fake_computer::fake_machine::FakeMachine;
use harness::fake_computer::{Build, Execution, FakeComputer, Other};
use harness::run_apply;
use pixodrome_application::flow::WITHOUT_MODULE;
use pixodrome_application::session::Restart;
use pixodrome_cli::Exit;
use pixodrome_engine::{INSTALLED_CATALOGUE, KEPT_KERNEL_CHECK};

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

/// To install the updates, for the one of another tool, then for packages that changed.
const FIRST: &str = "\nInstall the system updates first? [y/N] ";
const FOR_OTHER: &str = "\nRestart now to install it? [y/N] ";
const FOR_CHANGED: &str = "\nRestart now? Save your work before. [y/N] ";

const WAIT: &str = "\nWait for its end, for 30 minutes at most? [y/N] ";
const BUILDING: &str = "\nDo not restart yet: the build of a driver for this computer may still be \
                        in progress in the background";
const FAILED: &str = "\nWarning: the NVIDIA driver could not be built for this version of the Linux \
                      kernel, the core of the system: 7.4.0-300.fc45.x86_64.";
const LATER: &str = "Run this command again later, once the build has ended.\n";
const APPLY: &str = "\nApply 1 change to this computer? [y/N] ";
const ADVICE: &str = "It is better to restart before applying anything.";

const NEW: &str = "7.4.0-300.fc45.x86_64";

fn computer() -> FakeComputer {
    let machine = FakeMachine::fedora("45", "GNOME")
        .file(INSTALLED_CATALOGUE, CATALOGUE)
        .command("check fonts", 1, "");
    let fonts = Execution::succeeds().changing("check fonts", 0);
    FakeComputer::new(machine).when_run("install fonts", fonts)
}

fn with_updates() -> FakeComputer {
    computer().with_updates(Execution::succeeds().transaction(&["U app 2-1", "O app 1-1"]))
}

fn with_an_update_of_discover() -> FakeComputer {
    computer().with_an_update_of(Other::Discover)
}

/// Up to date, but not restarted since.
fn with_a_new_kernel() -> FakeComputer {
    computer().having_changed_since_the_start(&["kernel-core"])
}

/// A computer whose updates lead to a restart, and the question about it.
type Situation = (fn() -> FakeComputer, &'static str);
const SITUATIONS: [Situation; 3] = [
    (with_updates, FIRST),
    (with_an_update_of_discover, FOR_OTHER),
    (with_a_new_kernel, FOR_CHANGED),
];

fn apply(computer: &FakeComputer, options: &[&str], answers: &str) -> (Exit, String) {
    let (exit, output, errors) = run_apply(None, computer, options, answers);
    assert_eq!(errors, "");
    (exit, output)
}

#[test]
fn no_restart_is_proposed_while_a_driver_is_being_built() {
    let proposes = |computer: FakeComputer, question| {
        let (_, output) = apply(&computer, &[], "");
        output.contains(question)
    };
    let mut proposed = Vec::new();
    for (computer, question) in SITUATIONS {
        assert!(proposes(computer(), question), "{question}");
        let building = computer().building_a_driver(Build::NeverEnds);
        if proposes(building, question) {
            proposed.push(question);
        }
    }
    assert_eq!(proposed, [""; 0]);
}

/// Its module is there once the user has answered.
fn built_during_the_wait(computer: FakeComputer) -> FakeComputer {
    let computer = computer
        .building_a_driver(Build::Succeeds)
        .without_module_for(&[NEW]);
    computer.printing_before_an_answer(WITHOUT_MODULE, "")
}

#[test]
fn once_the_driver_is_built_the_user_goes_on_from_there() {
    for (computer, question) in SITUATIONS {
        let computer = built_during_the_wait(computer());
        let (exit, output) = apply(&computer, &[], "y\ny\ny\n");
        let (before, after) = output.split_once(WAIT).unwrap();
        assert!(before.contains(BUILDING), "{before}");
        // Nothing was downloaded, nor looked for a second time.
        assert!(!before.contains("To download: "), "{before}");
        assert!(output.matches("Looking for system updates.").count() <= 1);
        let (wait, _) = after.split_once(question).unwrap();
        assert!(
            wait.contains("press Ctrl+C: this changes nothing"),
            "{wait}"
        );
        assert!(wait.contains("The build has ended.\n"), "{wait}");
        assert_eq!(exit, Exit::NothingApplied);
        assert_eq!(computer.restarts(), [Restart::Normal]);
    }
}

/// Refused, or an interface that is gone.
#[test]
fn without_the_wait_nothing_changes() {
    for (computer, question) in SITUATIONS {
        for answers in ["n\ny\ny\n", "\ny\ny\n", ""] {
            let computer = built_during_the_wait(computer());
            let (exit, output) = apply(&computer, &[], answers);
            assert!(output.contains(WAIT) && output.ends_with(LATER), "{output}");
            assert!(!output.contains(question), "{output}");
            assert_nothing_changed(&computer, exit);
            let stays = "The update stays scheduled for the next restart.";
            assert_eq!(output.contains(stays), question == FOR_OTHER, "{output}");
            assert_eq!(
                computer.has_an_update_of(Other::Discover),
                question == FOR_OTHER
            );
        }
    }
}

fn assert_nothing_changed(computer: &FakeComputer, exit: Exit) {
    assert_eq!(exit, Exit::NothingApplied);
    assert_eq!(computer.executed(), [""; 0]);
    assert_eq!(computer.restarts(), []);
    assert!(!computer.saved_choices().exists());
}

#[test]
fn a_build_that_does_not_end_leads_to_no_restart() {
    for (computer, question) in SITUATIONS {
        let computer = computer().building_a_driver(Build::NeverEnds);
        let (exit, output) = apply(&computer, &[], "y\ny\ny\n");
        let (_, after) = output.split_once(WAIT).unwrap();
        assert!(after.contains("the build did not end in time"), "{after}");
        assert!(
            after.ends_with(LATER) && !after.contains(question),
            "{after}"
        );
        assert_nothing_changed(&computer, exit);
        assert_eq!(
            computer.has_an_update_of(Other::Discover),
            question == FOR_OTHER
        );
    }
}

/// For systemd, it is a success.
#[test]
fn a_build_that_failed_is_told_before_any_restart() {
    let failing = |computer: fn() -> FakeComputer| {
        let computer = computer().building_a_driver(Build::Succeeds);
        computer.without_module_for(&[NEW])
    };
    for (computer, question) in [
        (with_updates as fn() -> _, FIRST),
        (with_an_update_of_discover, FOR_OTHER),
    ] {
        let computer = failing(computer);
        let (_, output) = apply(&computer, &[], "y\ny\ny\n");
        let (_, after) = output.split_once(WAIT).unwrap();
        let (told, _) = after.split_once(question).unwrap();
        assert!(told.contains(FAILED), "{told}");
        assert!(told.contains("may build it again."), "{told}");
        assert_eq!(computer.restarts(), [Restart::Normal]);
    }

    let computer = failing(with_a_new_kernel);
    let (exit, output) = apply(&computer, &[], "y\ny\ny\n");
    assert!(output.contains(FAILED), "{output}");
    assert!(
        output.contains("Run this command again: its new plan repairs the driver if it can."),
        "{output}"
    );
    assert!(
        !output.contains(FOR_CHANGED) && !output.contains(APPLY),
        "{output}"
    );
    assert_nothing_changed(&computer, exit);
}

#[test]
fn an_earlier_failure_counts_until_something_repairs_it() {
    for (computer, question) in SITUATIONS {
        let repaired = computer().having_failed_to_build_for(&[NEW]);
        let (_, output) = apply(&repaired, &[], "");
        assert!(
            output.contains(question) && !output.contains(FAILED),
            "{output}"
        );

        let computer = computer().having_failed_to_build_for(&[NEW]);
        let (_, output) = apply(&computer.without_module_for(&[NEW]), &[], "");
        assert!(
            output.contains(FAILED) && !output.contains(WAIT),
            "{output}"
        );
        assert_eq!(
            output.contains(question),
            question != FOR_CHANGED,
            "{output}"
        );
    }

    // This plan already knows of it: it may be what repairs the driver.
    let computer = with_a_new_kernel().having_failed_to_build_for(&[NEW]);
    let computer = computer.without_module_for(&[NEW]);
    let (exit, output) = apply(&computer, &[], "y\n");
    assert!(
        output.contains("It is better not to restart for now."),
        "{output}"
    );
    assert!(
        !output.contains(ADVICE) && output.contains(APPLY),
        "{output}"
    );
    // The end of the application says it again, with its own rule.
    assert_eq!((exit, computer.restarts()), (Exit::Incomplete, vec![]));
}

#[test]
fn a_kept_kernel_is_not_a_new_failure() {
    let catalogue = CATALOGUE.to_owned()
        + r#"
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
"#;
    let kept = format!("7.3.1-300.fc45.x86_64 {NEW} 620.1\n");
    for (computer, question) in SITUATIONS {
        let mut computer = computer()
            .having_failed_to_build_for(&[NEW])
            .without_module_for(&[NEW]);
        let machine = std::mem::take(&mut computer.machine);
        computer.machine = machine
            .with_roles(&catalogue, &[("performance", "performance-driver")])
            .pci(&[("0x10de", "0x2b85", "0x030000")])
            .secure_boot(false, None)
            .command("check performance", 0, "")
            .printing_command(KEPT_KERNEL_CHECK, &kept);
        let (_, output) = apply(&computer, &[], "k\n");
        assert!(output.contains("Pixodrome keeps 7.3.1"), "{output}");
        assert!(
            output.contains(question) && !output.contains(FAILED),
            "{output}"
        );
    }
}

#[test]
fn yes_waits_for_nothing_and_keeps_its_exit_codes() {
    let codes = [Exit::UpdatesFirst, Exit::UpdatesFirst, Exit::Success];
    for ((computer, question), expected) in SITUATIONS.into_iter().zip(codes) {
        let (exit, output) = apply(&computer(), &["--yes"], "");
        assert!(
            !output.contains(BUILDING) && !output.contains(FAILED),
            "{output}"
        );
        assert_eq!(exit, expected);

        let building = computer().building_a_driver(Build::Succeeds);
        let failed = computer().having_failed_to_build_for(&[NEW]);
        for (computer, warning) in [(building, BUILDING), (failed, FAILED)] {
            let computer = computer.without_module_for(&[NEW]);
            let (exit, output) = apply(&computer, &["--yes"], "y\ny\n");
            assert!(output.contains(warning), "{output}");
            assert!(
                !output.contains(WAIT) && !output.contains(question),
                "{output}"
            );
            assert!(!output.contains(ADVICE), "{output}");
            assert!(
                !output.contains("changed. Restart this computer") || warning == FAILED,
                "{output}"
            );
            // An application is never complete after such a failure.
            let expected = match expected {
                Exit::Success if warning == FAILED => Exit::Incomplete,
                other => other,
            };
            assert_eq!((exit, computer.restarts()), (expected, vec![]));
        }
    }
}

/// For systemd, it is a success: the end of the application does not propose what its beginning
/// advised against.
#[test]
fn the_end_proposes_no_restart_either_after_a_failed_build() {
    let catalogue = CATALOGUE.replace("check = ", "takes_effect = \"restart\"\ncheck = ");
    let with_restart = |mut computer: FakeComputer| {
        let machine = std::mem::take(&mut computer.machine);
        computer.machine = machine.file(INSTALLED_CATALOGUE, &catalogue);
        computer
    };
    let failed = with_restart(with_a_new_kernel()).having_silently_failed_to_build_for(&[NEW]);
    let (exit, output) = apply(&failed, &[], "y\ny\ny\n");
    let (before, end) = output.split_once("Report:").unwrap();
    assert!(before.contains(FAILED), "{before}");
    let told = format!(
        "Do not restart yet: the NVIDIA driver could not be built for this version of the Linux \
         kernel, the core of the system: {NEW}."
    );
    assert!(end.contains(&told), "{end}");
    assert!(!end.contains("Restart now?"), "{end}");
    assert_eq!((exit, failed.restarts()), (Exit::Success, vec![]));

    let (_, output) = apply(&with_restart(computer()), &[], "y\ny\n");
    assert!(output.contains("Restart now?"), "{output}");
}
