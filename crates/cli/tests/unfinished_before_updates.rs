//! What an earlier application left unfinished, and that the next start needs, before an update
//! whose restart would be that start: `apply` finishes it first, with the real root helper on a
//! simulated computer.

mod harness;

use harness::fake_computer::fake_machine::FakeMachine;
use harness::fake_computer::{Build, Execution, FakeComputer, Other};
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

[[modification]]
id = "driver"
mode = "auto"
title = "Driver"
windows = "Graphics driver"
summary = "Installs a driver."
check = "check driver"
takes_effect = "restart"
needed_to_start = true
commands = "install driver"

[[modification]]
id = "key"
mode = "auto"
when = ["secure-boot"]
title = "Key"
windows = "Driver signature enforcement"
summary = "Asks to trust a key."
check = "check key"
check_pending = "check request"
takes_effect = "restart"
mok_request = "is key missing"
commands = "request key"
"#;

const FIRST: &str = "\nInstall the system updates first? [y/N] ";
const APPLY: &str = "\nApply 2 changes to this computer? [y/N] ";
const UNFINISHED: &str =
    "but an earlier application did not finish this, and the next start may depend on it: ";
const CHANGES_FIRST: &str = "\nThis time, your changes come first, without the updates. Run this \
    command again after the restart to install the updates.";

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

/// The kernel and the driver cannot be installed yet.
fn computer(machine: FakeMachine) -> FakeComputer {
    let machine = machine
        .file(INSTALLED_CATALOGUE, CATALOGUE)
        .command("is key missing", 0, "")
        .command("check settings", 1, "")
        .command("check kernel", 1, "")
        .command("check driver", 1, "")
        .command("check key", 1, "")
        .command("check request", 1, "");
    FakeComputer::new(machine)
        .when_run("change settings", succeeds("check settings"))
        .when_run("request key", succeeds("check request"))
        .when_run("install kernel", Execution::fails(1))
        .when_run("install driver", Execution::fails(1))
        .listing_mok_requests("[key 1]", "")
}

/// What failed would now succeed.
fn able_to_finish(computer: FakeComputer) -> FakeComputer {
    computer
        .when_run("install kernel", succeeds("check kernel"))
        .when_run("install driver", succeeds("check driver"))
}

/// The settings wait for a restart, and the end said not to restart.
fn with_an_unfinished_start(machine: FakeMachine) -> FakeComputer {
    let computer = computer(machine);
    let (_, output) = apply(&computer, &["--yes"], "");
    let told = "Better not restart yet: kernel, driver are not done";
    assert!(output.contains(told), "{output}");
    assert_eq!(computer.restarts(), []);
    able_to_finish(computer)
}

fn unfinished() -> FakeComputer {
    with_an_unfinished_start(FakeMachine::fedora("45", "GNOME"))
}

/// What follows the plan, which already says what is not done.
fn after_plan(output: &str) -> &str {
    &output[output.find("\nWould not be applied").unwrap()..]
}

/// The command ends without a question: nothing ran and nothing restarts.
fn assert_proposes_nothing(computer: &FakeComputer, output: &str, executed: &[String]) {
    assert!(!after_plan(output).contains("[y/N]"), "{output}");
    assert!(!output.contains("Your choices are saved"), "{output}");
    assert_eq!(computer.executed(), executed);
    assert_eq!(computer.restarts(), []);
}

#[test]
fn what_the_next_start_needs_is_finished_before_the_updates() {
    let computer = unfinished().with_updates(updates());
    // Apply, restart.
    let (exit, output) = apply(&computer, &[], "y\ny\n");
    assert!(!output.contains(FIRST), "{output}");
    let (told, _) = after_plan(&output).split_once(APPLY).unwrap();
    assert!(told.contains(&format!("{UNFINISHED}kernel, driver.")));
    assert!(told.contains(CHANGES_FIRST), "{told}");
    assert_eq!(exit, Exit::Success, "{output}");
    assert_eq!(computer.restarts(), [Restart::Normal]);
    assert!(!computer.has_installed_the_updates());
}

/// Only what is still unfinished counts.
#[test]
fn the_updates_come_first_again_once_it_is_done() {
    let computer = unfinished().with_updates(updates());
    apply(&computer, &["--refuse", "settings"], "y\nn\n");
    assert_eq!(computer.restarts(), []);
    let computer = with_more_to_do(computer);
    let (_, output) = apply(&computer, &[], "n\n");
    assert!(output.contains(FIRST), "{output}");
    assert!(!output.contains(UNFINISHED), "{output}");
}

/// Another reason to apply, that the next start does not need.
fn with_more_to_do(computer: FakeComputer) -> FakeComputer {
    computer.machine.change_command("check settings", 1, "");
    computer
}

#[test]
fn nothing_is_proposed_if_the_plan_does_not_finish_it() {
    let refused: [(&[&str], &str); 2] = [
        (&["--refuse", "driver"], "driver"),
        (
            &["--refuse", "driver", "--refuse", "kernel"],
            "kernel, driver",
        ),
    ];
    for (options, left) in refused {
        let computer = with_more_to_do(unfinished()).with_updates(updates());
        let executed = computer.executed();
        let (exit, output) = apply(&computer, options, "y\ny\ny\n");
        assert!(output.contains(&format!("{UNFINISHED}{left}.")), "{output}");
        assert!(output.contains("this plan does not apply it again"));
        assert!(!output.contains("your changes come first"), "{output}");
        assert_eq!(exit, Exit::NothingApplied);
        assert_proposes_nothing(&computer, &output, &executed);
    }
}

#[test]
fn a_scheduled_update_is_to_be_cancelled_first() {
    let clean = "To cancel it: sudo dnf offline clean";
    let with_its_tool = "To cancel it, use the tool that scheduled it.";
    for (other, how) in [
        (Other::Discover, with_its_tool),
        (Other::Unknown, with_its_tool),
        (Other::FedoraUpgrade, clean),
        (Other::Software, clean),
    ] {
        // With or without other updates than the one of GNOME Software.
        for computer in [unfinished(), unfinished().with_updates(updates())] {
            let computer = computer.with_an_update_of(other);
            let executed = computer.executed();
            for (options, expected) in [
                (&[][..], Exit::NothingApplied),
                (&["--yes"], Exit::UpdatesFirst),
            ] {
                let (exit, output) = apply(&computer, options, "y\ny\ny\n");
                assert!(output.contains(&format!("{UNFINISHED}kernel, driver.")));
                assert!(output.contains(how), "{output}");
                assert!(!output.contains("Restart this computer"), "{output}");
                assert_eq!(exit, expected);
                assert_proposes_nothing(&computer, &output, &executed);
                assert!(computer.has_an_update_of(other));
            }
        }
    }
}

/// To cancel it would not be enough.
#[test]
fn a_scheduled_update_stays_if_the_plan_does_not_finish_it() {
    let computer = unfinished().with_an_update_of(Other::Discover);
    let executed = computer.executed();
    let (exit, output) = apply(&computer, &["--refuse", "kernel"], "y\ny\n");
    assert!(output.contains(&format!("{UNFINISHED}kernel.")), "{output}");
    assert!(!output.contains("o cancel it"), "{output}");
    assert_eq!(exit, Exit::NothingApplied);
    assert_proposes_nothing(&computer, &output, &executed);
}

#[test]
fn yes_only_adds_a_warning() {
    let options: [&[&str]; 2] = [&["--yes"], &["--yes", "--refuse", "driver"]];
    for options in options {
        let computer = unfinished().with_updates(updates());
        let executed = computer.executed();
        let (exit, output) = apply(&computer, options, "y\ny\n");
        assert!(output.contains(UNFINISHED), "{output}");
        assert!(after_plan(&output).contains("Better not restart yet"));
        assert!(output.contains("without --yes"), "{output}");
        // Software would restart to install them.
        assert!(!output.contains("install them with Software"), "{output}");
        assert_eq!(exit, Exit::UpdatesFirst);
        assert_proposes_nothing(&computer, &output, &executed);
    }
}

#[test]
fn the_code_of_the_blue_screen_is_not_asked_for_before() {
    const HAS_CODE: &str = "Do you still have this code?";
    let secure_boot = || FakeMachine::fedora("45", "GNOME").secure_boot(true, None);
    let computer = with_an_unfinished_start(secure_boot()).with_updates(updates());
    // Apply, the new code is noted, restart.
    let (_, output) = apply(&computer, &[], "y\ny\ny\n");
    assert!(output.contains(CHANGES_FIRST), "{output}");
    assert!(!output.contains(HAS_CODE), "{output}");
    let codes: Vec<_> = computer.mok_codes().into_iter().flatten().collect();
    assert_ne!(codes[0], codes[1]);
    assert!(output.contains(&codes[1]), "{output}");
    assert_eq!(computer.restarts(), [Restart::Normal]);

    let computer = with_an_unfinished_start(secure_boot()).with_updates(updates());
    let executed = computer.executed();
    let (_, output) = apply(&computer, &["--refuse", "driver"], "y\ny\n");
    assert!(!output.contains(HAS_CODE), "{output}");
    assert_proposes_nothing(&computer, &output, &executed);
}

/// No restart comes before the repair: there is nothing to wait for yet.
#[test]
fn the_end_of_a_build_is_not_waited_for_before() {
    let computer = unfinished()
        .with_updates(updates())
        .building_a_driver(Build::NeverEnds);
    let (_, output) = apply(&computer, &[], "y\ny\n");
    assert!(output.contains(CHANGES_FIRST), "{output}");
    assert!(!output.contains("Wait for its end"), "{output}");
    // The end of the application has its own rule.
    assert_eq!(computer.restarts(), []);
}

/// Nothing waits for a restart: this start is the same as the last one.
#[test]
fn a_failure_alone_changes_nothing() {
    let computer = computer(FakeMachine::fedora("45", "GNOME"));
    apply(&computer, &["--yes", "--refuse", "settings"], "");
    let computer = able_to_finish(computer).with_updates(updates());
    let (_, output) = apply(&computer, &[], "y\ny\n");
    assert!(output.contains(FIRST), "{output}");
    assert!(!output.contains(UNFINISHED), "{output}");
    assert_eq!(computer.restarts(), [Restart::Normal]);
    assert!(computer.has_installed_the_updates());
}
