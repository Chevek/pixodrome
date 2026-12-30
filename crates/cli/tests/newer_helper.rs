//! The package was updated while the interface was open: the root helper is newer, and
//! writes codes that this interface does not know. They are shown as they are, and never
//! taken for a success.

mod harness;

use harness::fake_computer::fake_machine::FakeMachine;
use harness::fake_computer::{Build, Execution, FakeComputer};
use harness::run_apply;
use pixodrome_application::session::Restart;
use pixodrome_cli::Exit;
use pixodrome_engine::INSTALLED_CATALOGUE;

const CATALOGUE: &str = r#"
format = 1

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
removes = ["old"]

[[modification]]
id = "memory"
mode = "auto"
title = "Memory"
windows = "None"
summary = "Sets the memory."
check = "check memory"
takes_effect = "restart"
commands = "set memory"
"#;

const NOT_KNOWN: &str = "that this version of Pixodrome does not know";
const INTERRUPTED: &str = "ended without a report";

fn computer() -> FakeComputer {
    let machine = FakeMachine::fedora("45", "GNOME")
        .file(INSTALLED_CATALOGUE, CATALOGUE)
        .command("check kernel", 1, "")
        .command("check memory", 1, "");
    FakeComputer::new(machine)
        .when_run(
            "install kernel",
            Execution::succeeds().changing("check kernel", 0),
        )
        .when_run(
            "set memory",
            Execution::succeeds().changing("check memory", 0),
        )
}

fn apply(computer: &FakeComputer) -> (Exit, String, String) {
    run_apply(None, computer, &["--yes"], "y\ny\n")
}

#[test]
fn an_unknown_result_is_shown_and_holds_the_restart_back() {
    let applied = r#""id":"kernel","outcome":{"code":"applied"}"#;
    let newer = r#""id":"kernel","outcome":{"code":"half-\u001b[1mapplied","parts":[1]}"#;
    let computer = computer().writing_instead(applied, newer);
    let (exit, output, errors) = apply(&computer);
    assert_eq!((exit, errors.as_str()), (Exit::Incomplete, ""), "{output}");
    let result = format!("undetermined: it ended with a result {NOT_KNOWN} (half-applied)");
    assert!(output.contains(&format!("Result: {result}\n")), "{output}");
    let line = format!("- Kernel (kernel): {result}\n");
    assert!(output.contains(&line), "{output}");
    assert!(output.contains("(memory): applied, active"), "{output}");
    assert!(output.contains("Not everything is applied."), "{output}");
    let held = "restart yet: kernel is not done";
    assert!(output.contains(held), "{output}");
    assert_eq!(computer.restarts(), []);
    let copy = computer.copies().remove(0);
    assert!(copy.contains(r#"{"code":"half-"#), "{copy}");
}

#[test]
fn an_unknown_reason_stays_a_failure() {
    let computer = computer()
        .when_run(
            "install kernel",
            Execution::fails(1).printing("Error: no key"),
        )
        .writing_instead(
            r#"{"code":"command-failed","exit_code":1}"#,
            r#"{"code":"no-key","key":"terra"}"#,
        );
    let (exit, output, errors) = apply(&computer);
    assert_eq!((exit, errors.as_str()), (Exit::Incomplete, ""), "{output}");
    let failed = format!("(kernel): failed: for a reason {NOT_KNOWN} (no-key)\n");
    assert!(output.contains(&failed), "{output}");
    let messages = "Its last messages:\n   | Error: no key\n";
    assert!(output.contains(messages), "{output}");
    assert_eq!(computer.restarts(), []);
}

#[test]
fn an_unknown_reason_of_an_undetermined_result_is_shown() {
    let computer = computer()
        .when_run(
            "install kernel",
            Execution::succeeds().changing("check kernel", 126),
        )
        .writing_instead("check-not-run", "check-too-old");
    let (exit, output, _) = apply(&computer);
    assert_eq!(exit, Exit::Incomplete);
    let reason = format!("its result is undetermined, for a reason {NOT_KNOWN} (check-too-old)\n");
    assert!(output.contains(&reason), "{output}");
    assert_eq!(computer.restarts(), []);
}

#[test]
fn an_unknown_refusal_is_not_an_interruption() {
    for (known, newer, code) in [
        ("already-running", "on-battery", "on-battery"),
        // The code is known, but not what it holds.
        (
            r#"{"code":"already-running"}"#,
            r#"{"code":"not-detected","id":"kernel","detections":["gpu-new"]}"#,
            "not-detected",
        ),
        // Nothing of it is known, as with `version-too-recent` for the interfaces from before it.
        (
            r#"{"code":"already-running"}"#,
            r#"{"code":"version-withdrawn","found":"46","supported":[44,45]}"#,
            "version-withdrawn",
        ),
    ] {
        let computer = computer().already_applying().writing_instead(known, newer);
        let (exit, output, errors) = apply(&computer);
        assert_eq!(exit, Exit::NothingApplied, "{output}");
        assert!(!errors.contains(INTERRUPTED), "{errors}");
        let refused = format!("refused this list: for a reason {NOT_KNOWN} ({code}). Nothing");
        assert!(errors.contains(&refused), "{errors}");
    }
}

/// The code is known, and the versions are those of the helper, not of this interface.
#[test]
fn a_version_that_is_too_recent_for_the_helper_too_is_explained() {
    let computer = computer().already_applying().writing_instead(
        r#"{"code":"already-running"}"#,
        r#"{"code":"version-too-recent","found":"48","supported":[46,47]}"#,
    );
    let (exit, _, errors) = apply(&computer);
    assert_eq!(exit, Exit::NothingApplied);
    let refused = "refused this list: Fedora 48 is too recent for this version of Pixodrome, made \
                   for Fedora 46 or 47. Update Pixodrome, ";
    assert!(errors.contains(refused), "{errors}");
    assert_eq!(computer.executed(), [""; 0]);
}

#[test]
fn an_unknown_state_of_the_driver_holds_the_restart_back() {
    let computer = computer()
        .building_a_driver(Build::Fails)
        .writing_instead(r#""driver_build":"failed""#, r#""driver_build":"paused""#);
    let (exit, output, _) = apply(&computer);
    assert_eq!(exit, Exit::Incomplete);
    let state = format!("for this computer is in a state {NOT_KNOWN} (paused), and");
    assert!(output.contains(&state), "{output}");
    assert_eq!(computer.restarts(), []);
}

#[test]
fn an_unknown_request_of_the_mok_screen_is_shown() {
    let computer = computer().writing_instead(
        r#"{"event":"report","#,
        "{\"event\":\"mok-code\",\"code\":\"bcdefg\"}\n{\"event\":\"report\",\"mok_screen\":\
         {\"requests\":[\"enroll\",\"reset\"],\"code_is_certain\":true},",
    );
    let (_, output, _) = apply(&computer);
    let request = format!("  2. That screen has a request {NOT_KNOWN} (reset). ");
    assert!(output.contains(&request), "{output}");
    assert_eq!(computer.restarts(), [Restart::Normal]);
}

/// The same request, kept until the restart, does not make Pixodrome forget it.
#[test]
fn an_unknown_request_does_not_hide_the_restart_that_is_expected() {
    let computer = computer();
    let expected = r#"{"modifications":["kernel"],
        "mok_screen":{"requests":["reset"],"code_is_certain":true}}"#;
    computer
        .machine
        .change_file(pixodrome_engine::EXPECTED_RESTART, Ok(expected.as_bytes()));
    computer.machine.change_command("check kernel", 0, "");
    computer.machine.change_command("check memory", 0, "");
    let (_, output, _) = apply(&computer);
    assert!(output.contains("still needed for kernel"), "{output}");
    assert!(output.contains("(reset)"), "{output}");
}

#[test]
fn unknown_changes_of_a_transaction_are_shown() {
    let packages = ["U app 2-1", "O app 1-1", "I new 1-1", "O old 1-1"];
    let computer = computer()
        .when_run(
            "install kernel",
            Execution::succeeds()
                .transaction(&packages)
                .changing("check kernel", 0),
        )
        .writing_instead(r#""change":"upgrade""#, r#""change":"rebuild""#)
        .writing_instead(r#""cause":"replaced""#, r#""cause":"obsolete""#);
    let (_, output, _) = apply(&computer);
    let change = format!("   ? change of a kind {NOT_KNOWN} (rebuild): app.");
    assert!(output.contains(&change), "{output}");
    assert!(output.contains("   - remove old."), "{output}");
    assert!(output.contains("(obsolete)"), "{output}");
}

#[test]
fn an_unknown_event_and_a_broken_line_are_ignored() {
    let report = r#"{"event":"report","#;
    let with = format!("{{\"event\":\"tea-ready\"}}\nnot json\n{{\"event\":\n{report}");
    let computer = computer().writing_instead(report, &with);
    let (exit, output, errors) = apply(&computer);
    assert_eq!((exit, errors.as_str()), (Exit::Success, ""));
    assert!(
        !output.contains("tea") && !output.contains(NOT_KNOWN),
        "{output}"
    );
    assert_eq!(computer.restarts(), [Restart::Normal]);
}

/// With updates to install first, agreed to.
fn update(computer: FakeComputer) -> (FakeComputer, Exit, String, String) {
    let updates = Execution::succeeds().transaction(&["U app 2-1", "O app 1-1"]);
    let computer = computer.with_updates(updates);
    let (exit, output, errors) = run_apply(None, &computer, &[], "y\ny\ny\n");
    (computer, exit, output, errors)
}

#[test]
fn an_unknown_end_of_the_update_does_not_restart() {
    let newer = r#""outcome":{"code":"staged"}"#;
    let computer = computer().writing_instead(r#""outcome":{"code":"armed"}"#, newer);
    let (computer, exit, output, errors) = update(computer);
    assert_eq!((exit, errors.as_str()), (Exit::NothingApplied, ""));
    let ended = format!("The updates ended with a result {NOT_KNOWN} (staged): ");
    assert!(output.contains(&ended), "{output}");
    assert!(output.contains("sudo dnf offline clean"), "{output}");
    assert_eq!(computer.restarts(), []);
}

#[test]
fn an_unknown_phase_and_what_is_held_back_are_shown() {
    let held = r#"{"event":"held-back","packages":[],"causes":[
        {"held":"firmware","version":"3","reason":"not-built","kernel":"7.1"},
        {"held":"kernel","version":"7.2","reason":"too-big","kernel":"7.2"}]}"#;
    let ready = r#"{"event":"update-ready"}"#;
    let with = format!("{}\n{ready}", held.replace('\n', ""));
    let computer = computer()
        .writing_instead(r#""phase":"preparing""#, r#""phase":"checking-disk""#)
        .writing_instead(ready, &with);
    let (computer, _, output, _) = update(computer);
    let phase = format!("In progress: a phase {NOT_KNOWN} (checking-disk).\n");
    assert!(output.contains(&phase), "{output}");
    let what = format!("Held back: something {NOT_KNOWN} (firmware), version 3, as the NVIDIA");
    assert!(output.contains(&what), "{output}");
    let why = format!("the Linux kernel 7.2, as the update gave a reason {NOT_KNOWN} (too-big). ");
    assert!(output.contains(&why), "{output}");
    assert_eq!(computer.restarts(), [Restart::Normal]);
}

#[test]
fn an_unknown_failure_of_the_update_is_a_failure() {
    let computer = computer().writing_instead(
        r#""outcome":{"code":"armed"}"#,
        r#""outcome":{"code":"failed","reason":{"code":"no-key"},"messages":["Bad key"]}"#,
    );
    let (computer, _, output, _) = update(computer);
    let failed = format!("The updates failed: for a reason {NOT_KNOWN} (no-key).\n");
    assert!(output.contains(&failed), "{output}");
    assert!(output.contains("   | Bad key\n"), "{output}");
    assert_eq!(computer.restarts(), []);
}

/// What failed may be DNF or something else.
#[test]
fn a_failure_during_an_unknown_phase_does_not_name_dnf() {
    let computer = computer()
        .writing_instead(r#""phase":"arming""#, r#""phase":"signing""#)
        .writing_instead(
            r#""outcome":{"code":"armed"}"#,
            r#""outcome":{"code":"failed","reason":{"code":"command-failed","exit_code":3},"messages":[]}"#,
        );
    let (_, _, output, _) = update(computer);
    let failed = "The updates failed: a command ended with the error 3.\n";
    assert!(output.contains(failed), "{output}");
}
