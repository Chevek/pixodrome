//! The code of the MOK screen, before an update whose restart brings that screen: `apply`
//! asks for it, with the real root helper on a simulated computer.

mod harness;

use harness::fake_computer::fake_machine::FakeMachine;
use harness::fake_computer::{Execution, FakeComputer, Other};
use harness::run_apply;
use pixodrome_application::session::Restart;
use pixodrome_cli::Exit;
use pixodrome_engine::INSTALLED_CATALOGUE;

const CATALOGUE: &str = r#"
format = 1

[[modification]]
id = "key"
mode = "auto"
title = "Key"
windows = "Driver signature enforcement"
summary = "Asks to trust a key."
check = "check key"
check_pending = "check request"
takes_effect = "restart"
mok_request = "is key missing"
commands = "request key"

[[modification]]
id = "fonts"
mode = "auto"
title = "Fonts"
windows = "Fonts"
summary = "Installs fonts."
check = "check fonts"
commands = "install fonts"
"#;

const STEPS: &str = "1. Choose \"Enroll MOK\"";
const HAS_CODE: &str = "\nDo you still have this code? [y/N] ";
const FIRST: &str = "\nInstall the system updates first? [y/N] ";
const FOR_OTHER: &str = "\nRestart now to install it? [y/N] ";
const APPLY: &str = "\nApply 2 changes to this computer? [y/N] ";
const NEW_CODE: &str = "\nThis time, your changes come first, without the updates";

fn apply(computer: &FakeComputer, options: &[&str], answers: &str) -> (Exit, String) {
    let (exit, output, errors) = run_apply(None, computer, options, answers);
    assert_eq!(errors, "");
    (exit, output)
}

/// A key was asked for, and the user did not restart.
fn waiting_for_the_screen() -> FakeComputer {
    after_the_request(Execution::succeeds())
}

/// `request`: how the step that asks for the key ends, once its request is recorded.
fn after_the_request(request: Execution) -> FakeComputer {
    let machine = FakeMachine::fedora("45", "GNOME")
        .secure_boot(true, None)
        .file(INSTALLED_CATALOGUE, CATALOGUE)
        .command("is key missing", 0, "")
        .command("check key", 1, "")
        .command("check request", 1, "")
        .command("check fonts", 1, "");
    let computer = FakeComputer::new(machine)
        .when_run("request key", request.changing("check request", 0))
        .when_run("install fonts", Execution::fails(1))
        .listing_mok_requests("[key 1]", "");
    apply(&computer, &["--yes"], "");
    assert_eq!(computer.restarts(), []);
    computer
}

/// The same, then a second request failed: the first one may still wait, with its own code.
fn with_an_uncertain_code() -> FakeComputer {
    let computer = waiting_for_the_screen().when_run("request key", Execution::fails(1));
    apply(&computer, &["--yes"], "");
    assert_eq!(computer.restarts(), []);
    computer
}

fn updates() -> Execution {
    Execution::succeeds().transaction(&["U app 2-1", "O app 1-1"])
}

#[test]
fn the_updates_follow_once_the_user_has_the_code() {
    let computer = waiting_for_the_screen().with_updates(updates());
    let (_, output) = apply(&computer, &[], "y\ny\ny\n");
    let (before, after) = output.split_once(HAS_CODE).unwrap();
    assert!(before.contains(STEPS), "{before}");
    // Before anything is downloaded.
    assert!(after.contains(FIRST), "{after}");
    assert_eq!(computer.restarts(), [Restart::Normal]);
    assert!(computer.has_installed_the_updates());
}

#[test]
fn without_the_code_the_changes_come_first_and_give_another() {
    let computer = waiting_for_the_screen().with_updates(updates());
    // No code, apply, the new one is noted, restart.
    let (_, output) = apply(&computer, &[], "n\ny\ny\ny\n");
    let (_, after) = output.split_once(HAS_CODE).unwrap();
    assert!(!after.contains(FIRST), "{after}");
    let (told, after) = after.split_once(APPLY).unwrap();
    assert!(told.contains(NEW_CODE), "{told}");
    let codes: Vec<_> = computer.mok_codes().into_iter().flatten().collect();
    assert_ne!(codes[0], codes[1]);
    assert!(after.contains(&codes[1]), "{after}");
    assert_eq!(computer.restarts(), [Restart::Normal]);
    assert!(!computer.has_installed_the_updates());

    // The screen has come: the updates are first again.
    let (_, output) = apply(&computer, &[], "n\n");
    assert!(output.contains(FIRST), "{output}");
    assert!(!output.contains(HAS_CODE), "{output}");
}

#[test]
fn an_uncertain_code_is_not_asked_for() {
    let computer = with_an_uncertain_code().with_updates(updates());
    let (exit, output) = apply(&computer, &[], "n\n");
    assert!(output.contains("nothing says which code"), "{output}");
    assert!(output.contains(NEW_CODE), "{output}");
    assert!(output.contains(APPLY), "{output}");
    assert!(!output.contains(HAS_CODE), "{output}");
    assert_eq!((exit, computer.restarts()), (Exit::NothingApplied, vec![]));
}

#[test]
fn a_plan_without_the_key_stops_there() {
    let computer = waiting_for_the_screen().with_updates(updates());
    let (exit, output) = apply(&computer, &["--refuse", "key"], "n\ny\ny\n");
    let (before, after) = output.split_once(HAS_CODE).unwrap();
    assert!(before.contains("with the options that you used then"));
    assert!(after.contains("Not restarted. Without the code, follow the advice above first."));
    assert!(!after.contains("[y/N]"), "{after}");
    assert_eq!((exit, computer.restarts()), (Exit::NothingApplied, vec![]));

    let computer = with_an_uncertain_code().with_updates(updates());
    let (_, output) = apply(&computer, &["--refuse", "key"], "y\ny\n");
    let again = "\nBefore restarting: run this command again with the options that you used then";
    assert!(output.contains(again), "{output}");
    assert!(!output.contains(FIRST), "{output}");
    assert_eq!(computer.restarts(), []);
}

#[test]
fn an_update_already_scheduled_waits_for_the_code_too() {
    let clean = "To cancel it: sudo dnf offline clean";
    let with_its_tool = "use the tool that scheduled it";
    let others = [
        (Other::Discover, with_its_tool),
        (Other::Unknown, with_its_tool),
        (Other::FedoraUpgrade, clean),
    ];
    for (other, how) in others {
        let computer = waiting_for_the_screen().with_an_update_of(other);
        let executed = computer.executed();
        let (exit, output) = apply(&computer, &[], "n\ny\ny\n");
        let (_, after) = output.split_once(HAS_CODE).unwrap();
        assert!(after.contains(how), "{after}");
        assert!(!output.contains("Your choices are saved"), "{output}");
        assert!(!after.contains("[y/N]"), "{after}");
        assert_eq!((exit, computer.restarts()), (Exit::NothingApplied, vec![]));
        assert_eq!(computer.executed(), executed);
        assert!(computer.has_an_update_of(other));

        let (_, output) = apply(&computer, &[], "y\ny\n");
        let (_, after) = output.split_once(HAS_CODE).unwrap();
        assert!(after.contains(FOR_OTHER), "{after}");
        assert_eq!(computer.restarts(), [Restart::Normal]);
    }
}

#[test]
fn yes_still_stops_before_the_updates() {
    let computer = waiting_for_the_screen().with_updates(updates());
    let (exit, output) = apply(&computer, &["--yes"], "y\ny\n");
    assert!(!output.contains(HAS_CODE), "{output}");
    assert_eq!((exit, computer.restarts()), (Exit::UpdatesFirst, vec![]));
}

/// Nothing else waits for a restart: the request is all that there is to remember.
#[test]
fn the_request_of_a_step_that_failed_is_not_forgotten() {
    let computer = after_the_request(Execution::fails(1)).with_updates(updates());
    let (_, output) = apply(&computer, &[], "k\ny\n");
    // Nothing waits for the restart: the question about Secure Boot stays.
    assert!(
        output.contains("Keep Secure Boot on, or turn it off?"),
        "{output}"
    );
    let screen = "Warning: a blue screen in English may come at the next start";
    assert!(output.contains(screen), "{output}");
    assert!(output.contains(NEW_CODE), "{output}");
    for wrong in [FIRST, "restart is still expected", "Restart expected"] {
        assert!(!output.contains(wrong), "{output}");
    }
    assert_eq!(computer.restarts(), []);
}
