//! The control of the DNF transactions (docs/adr/0007) during an application, on
//! simulated machines. The real control judges the transactions; DNF is simulated.

mod fake_computer;

use fake_computer::fake_machine::FakeMachine;
use fake_computer::{Control, Execution, FakeComputer};
use pixodrome_application::HISTORY;
use pixodrome_application::session::Helper;
use pixodrome_engine::INSTALLED_CATALOGUE;
use serde_json::{Value, json};

const CATALOGUE: &str = r#"
format = 1

[[modification]]
id = "codecs"
mode = "auto"
title = "Codecs"
windows = "Codecs"
summary = "Replaces the codecs."
commands = "install codecs"
removes = ["ffmpeg-free", "libav*"]

[[modification]]
id = "fonts"
mode = "auto"
title = "Fonts"
windows = "Fonts"
summary = "Installs fonts."
commands = "install fonts"

[[leftover]]
id = "old-tool"
title = "Old Tool"
explanation = "An old tool."
check = "rpm -q old-tool"
action = "remove"
summary = "Removes the old tool."
commands = "remove old-tool"
removes = ["old-tool"]
"#;

fn computer() -> FakeComputer {
    let machine = FakeMachine::fedora("45", "GNOME")
        .file(INSTALLED_CATALOGUE, CATALOGUE)
        .command("rpm -q old-tool", 0, "");
    FakeComputer::new(machine)
}

/// Everything that the helper writes, one event per line, without the last messages
/// of the commands.
fn events(computer: &FakeComputer, ids: &[&str]) -> Vec<Value> {
    let ids: Vec<_> = ids.iter().map(|id| id.to_string()).collect();
    let mut events: Vec<Value> = Vec::new();
    let mut on_line = |line: &str| events.push(serde_json::from_str(line).unwrap());
    computer.run(&ids, &mut on_line).unwrap();
    let steps = events.last_mut().unwrap().get_mut("steps");
    for step in steps.and_then(Value::as_array_mut).into_iter().flatten() {
        step["outcome"].as_object_mut().unwrap().remove("messages");
    }
    events
}

/// What became of the codecs when their commands do this.
fn outcome_of_codecs(computer: FakeComputer, execution: Execution) -> Value {
    let computer = computer.when_run("install codecs", execution);
    let events = events(&computer, &["codecs"]);
    let report = events.last().unwrap();
    assert_eq!(report["event"], "report");
    report["steps"][0]["outcome"].clone()
}

fn applied() -> Value {
    json!({ "code": "applied" })
}

fn failed(reason: Value) -> Value {
    json!({ "code": "failed", "reason": reason })
}

fn unexpected(packages: &[&str]) -> Value {
    failed(json!({ "code": "unexpected-removal", "packages": packages }))
}

fn uncontrolled() -> Value {
    failed(json!({ "code": "uncontrolled-transaction" }))
}

#[test]
fn shows_a_transaction_with_its_declared_removals_before_the_rest() {
    let computer = computer()
        .when_run(
            "install codecs",
            Execution::succeeds()
                .transaction(&[
                    "I ffmpeg 7-1",
                    "U mesa 26-2",
                    "O mesa 26-1",
                    "D curl 8-1",
                    "O curl 8-2",
                    "R vim 9-1",
                    "O vim 9-1",
                    "E ffmpeg-free 6-1",
                    "O libavcodec-free 6-1",
                    "C bash 5-1",
                ])
                // DNF calculates it even if nothing is to do.
                .transaction(&[])
                .printing("Complete!"),
        )
        .when_run(
            "remove old-tool",
            Execution::succeeds()
                .transaction(&["E old-tool 1-1"])
                .changing("rpm -q old-tool", 1),
        );

    let events = events(&computer, &["codecs", "old-tool"]);

    assert_eq!(
        events[2],
        json!({
            "event": "transaction",
            "id": "codecs",
            "removed": [
                { "name": "ffmpeg-free", "arch": "x86_64", "version": "6-1", "cause": "removed" },
                { "name": "libavcodec-free", "arch": "x86_64", "version": "6-1", "cause": "replaced" },
            ],
            "installed": [{ "name": "ffmpeg", "arch": "x86_64", "version": "7-1" }],
            "updated": [
                { "name": "mesa", "arch": "x86_64", "version": "26-2", "from": "26-1", "change": "upgrade" },
                { "name": "curl", "arch": "x86_64", "version": "8-1", "from": "8-2", "change": "downgrade" },
                { "name": "vim", "arch": "x86_64", "version": "9-1", "from": "9-1", "change": "reinstall" },
            ],
            "unexpected": [],
        })
    );
    assert_eq!(events[3]["event"], "output");
    let report = events.last().unwrap();
    assert_eq!(report["steps"][0]["outcome"], applied());
    assert_eq!(report["steps"][1]["outcome"], applied());
}

#[test]
fn an_unexpected_removal_is_blocked_and_named() {
    // Whether the package is removed, or one of another name takes its place.
    for package in ["E game 1-1", "O game 1-1"] {
        let transaction = ["E ffmpeg-free 6-1", package, "E editor 1-1", "I ffmpeg 7-1"];
        let blocked = || Execution::succeeds().transaction(&transaction);
        let expected = unexpected(&["editor", "game"]);
        assert_eq!(outcome_of_codecs(computer(), blocked()), expected);
        // Commands that hide the error change nothing to it.
        let hidden = blocked().ignoring_errors();
        assert_eq!(outcome_of_codecs(computer(), hidden), expected);
    }
}

#[test]
fn a_stop_does_not_hide_what_happened_in_the_step_in_progress() {
    let blocked = Execution::succeeds()
        .transaction(&["E game 1-1"])
        .stopped_meanwhile();
    let computer = computer().when_run("install codecs", blocked);
    let events = events(&computer, &["codecs", "fonts"]);
    let steps = &events.last().unwrap()["steps"];
    assert_eq!(steps[0]["outcome"], unexpected(&["game"]));
    assert_eq!(steps[1]["outcome"], json!({ "code": "not-started" }));
}

#[test]
fn a_declaration_is_only_for_its_own_step() {
    // What the codecs may remove, the fonts may not.
    let computer = computer().when_run(
        "install fonts",
        Execution::succeeds().transaction(&["E ffmpeg-free 6-1"]),
    );
    let events = events(&computer, &["fonts"]);
    assert_eq!(events[2]["unexpected"], json!(["ffmpeg-free"]));
    let outcome = &events.last().unwrap()["steps"][0]["outcome"];
    assert_eq!(*outcome, unexpected(&["ffmpeg-free"]));
}

#[test]
fn starts_nothing_unless_the_control_is_seen_to_block() {
    for control in [
        Control::NotAsked,
        Control::Ignored,
        Control::BlockedByAnother,
    ] {
        let computer = computer().control(control);
        assert_eq!(
            events(&computer, &["codecs"]),
            [json!({
                "event": "refused",
                "format": 1,
                "reasons": [{ "code": "transactions-not-controlled" }],
            })]
        );
        assert_eq!(computer.executed(), [""; 0]);
    }
}

#[test]
fn a_control_that_breaks_during_the_application_runs_nothing_more() {
    let codecs = Execution::succeeds().breaking_control(Control::NotAsked);
    let computer = computer().when_run("install codecs", codecs);
    let events = events(&computer, &["codecs", "fonts"]);
    let steps = &events.last().unwrap()["steps"];
    assert_eq!(steps[0]["outcome"], applied());
    let not_controlled = failed(json!({ "code": "transactions-not-controlled" }));
    assert_eq!(steps[1]["outcome"], not_controlled);
    assert_eq!(computer.executed(), ["install codecs"]);
}

#[test]
fn a_dnf_that_leaves_no_record_is_a_failure() {
    // Even if it removes nothing.
    for package in ["E game 1-1", "I ffmpeg 7-1", "C bash 5-1"] {
        let execution = Execution::succeeds().uncontrolled_transaction(1000, &[package]);
        assert_eq!(outcome_of_codecs(computer(), execution), uncontrolled());
    }
    // A record is for one transaction only, and for the same changes.
    let twice = Execution::succeeds()
        .transaction(&["I ffmpeg 7-1"])
        .uncontrolled_transaction(1000, &["I ffmpeg 7-1"]);
    assert_eq!(outcome_of_codecs(computer(), twice), uncontrolled());
    let other_action = Execution::succeeds()
        .transaction(&["U vim 9-2", "O vim 9-1"])
        .uncontrolled_transaction(1000, &["E vim 9-2"]);
    assert_eq!(outcome_of_codecs(computer(), other_action), uncontrolled());
}

#[test]
fn a_dnf_that_was_refused_but_ran_is_a_failure() {
    let execution = Execution::succeeds()
        .transaction(&["E game 1-1"])
        .uncontrolled_transaction(1000, &["E game 1-1"])
        .ignoring_errors();
    let outcome = outcome_of_codecs(computer(), execution);
    assert_eq!(outcome, unexpected(&["game"]));
}

#[test]
fn a_history_that_cannot_be_read_confirms_nothing() {
    for (code, text) in [(1, ""), (0, "nonsense")] {
        let mut computer = computer();
        let machine = std::mem::take(&mut computer.machine);
        machine.change_output(HISTORY, text);
        computer.machine = if code == 0 {
            machine
        } else {
            machine.command(HISTORY, code, "")
        };
        let outcome = outcome_of_codecs(computer, Execution::succeeds());
        assert_eq!(
            outcome,
            failed(json!({ "code": "transactions-not-controlled" }))
        );
    }
}

#[test]
fn a_service_may_use_dnf_at_the_same_time_unless_it_removes_something() {
    // Services have no login: DNF notes their user, root.
    let install = Execution::succeeds().uncontrolled_transaction(0, &["U vim 9-2", "O vim 9-1"]);
    assert_eq!(outcome_of_codecs(computer(), install), applied());
    let removal = || Execution::succeeds().uncontrolled_transaction(0, &["E game 1-1"]);
    assert_eq!(outcome_of_codecs(computer(), removal()), uncontrolled());
    // A package of another name takes its place.
    let replaced = Execution::succeeds()
        .uncontrolled_transaction(0, &["O game 1-1", "I rival 1-1", "U vim 9-2", "O vim 9-1"]);
    assert_eq!(outcome_of_codecs(computer(), replaced), uncontrolled());

    // Without a login of our own, nothing tells them apart.
    for login in ["4294967295", ""] {
        let mut computer = computer();
        computer.machine = std::mem::take(&mut computer.machine).file("/proc/self/loginuid", login);
        let install = Execution::succeeds().uncontrolled_transaction(0, &["I vim 9-2"]);
        assert_eq!(outcome_of_codecs(computer, install), uncontrolled());
    }
}

#[test]
fn a_program_of_an_earlier_step_does_not_fail_the_next_one() {
    // As akmods, which installs the module that it built. Its own step declared
    // nothing: a removal is still blocked.
    for packages in [["I kmod-driver 1-1"], ["E game 1-1"]] {
        let execution = Execution::succeeds().late_transaction(&packages);
        let computer = computer().when_run("install fonts", execution);
        let events = events(&computer, &["fonts"]);
        assert_eq!(events[2]["event"], "transaction");
        assert_eq!(events.last().unwrap()["steps"][0]["outcome"], applied());
    }
}
