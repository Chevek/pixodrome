//! What the root helper runs and tells, on simulated machines. These tests fix
//! the format that `docs/evenements-json.md` describes.

mod fake_computer;

use std::io::ErrorKind;

use fake_computer::fake_machine::FakeMachine;
use fake_computer::{Execution, FakeComputer};
use pixodrome_application::session::Helper;
use pixodrome_engine::INSTALLED_CATALOGUE;
use serde_json::{Value, json};

const CATALOGUE: &str = r#"
format = 1

[[modification]]
id = "fonts"
mode = "auto"
title = "Fonts"
windows = "Fonts"
summary = "Installs fonts."
check = "rpm -q fonts"
commands = "dnf install -y fonts"

[[modification]]
id = "entry"
mode = "auto"
title = "Boot Entry"
windows = "Boot menu"
summary = "Adds a boot entry."
check = "test -f /boot/entry"
check_needs_root = true
commands = "touch /boot/entry"

[[modification]]
id = "driver"
mode = "auto"
title = "Driver"
windows = "Driver"
summary = "Installs a driver."
check = "driver check"
check_reports_updates = true
commands = "driver install"

[[modification]]
id = "phone"
mode = "auto"
title = "Phone"
windows = "Phone Link"
summary = "Installs an extension."
check = "gnome-extensions list"
commands = "dnf install -y phone"
user_commands = "gnome-extensions enable phone"

[[modification]]
id = "update"
mode = "auto"
title = "Update"
windows = "Windows Update"
summary = "Updates the system."
commands = "dnf upgrade -y"

[[leftover]]
id = "old-tool"
title = "Old Tool"
explanation = "An old tool."
check = "rpm -q old-tool"
action = "remove"
summary = "Removes the old tool."
commands = "dnf remove -y old-tool"

[[leftover]]
id = "only-reported"
title = "Another Tool"
explanation = "Another tool."
check = "rpm -q other"
"#;

fn computer() -> FakeComputer {
    FakeComputer::new(FakeMachine::default().file(INSTALLED_CATALOGUE, CATALOGUE))
}

/// Everything that the helper writes, one event per line.
fn events(computer: &FakeComputer, ids: &[&str]) -> Vec<Value> {
    let ids: Vec<_> = ids.iter().map(|id| id.to_string()).collect();
    let mut events = Vec::new();
    let mut read = |line: &str| events.push(serde_json::from_str(line).unwrap());
    computer.run(&ids, &mut read).unwrap();
    events
}

/// The outcome of each step in the report, the last event.
fn outcomes(events: &[Value]) -> Vec<Value> {
    let report = events.last().unwrap();
    assert_eq!(report["event"], "report");
    let steps = report["steps"].as_array().unwrap().iter();
    steps.map(|step| step["outcome"].clone()).collect()
}

#[test]
fn tells_everything_as_it_happens() {
    let computer = computer()
        .when_run(
            "dnf install -y fonts",
            Execution::succeeds()
                .printing("Installing: \"fonts\"")
                .printing("Complete!")
                .changing("rpm -q fonts", 0),
        )
        .when_run(
            "dnf remove -y old-tool",
            Execution::succeeds().changing("rpm -q old-tool", 1),
        );

    let events = events(&computer, &["fonts", "old-tool"]);

    assert_eq!(
        events,
        [
            json!({ "event": "started", "format": 1, "steps": ["fonts", "old-tool"] }),
            json!({ "event": "step-started", "id": "fonts", "position": 1, "total": 2 }),
            json!({ "event": "output", "id": "fonts", "line": "Installing: \"fonts\"" }),
            json!({ "event": "output", "id": "fonts", "line": "Complete!" }),
            json!({ "event": "step-finished", "id": "fonts", "outcome": { "code": "applied" } }),
            json!({ "event": "step-started", "id": "old-tool", "position": 2, "total": 2 }),
            json!({ "event": "step-finished", "id": "old-tool", "outcome": { "code": "applied" } }),
            json!({ "event": "report", "steps": [
                { "id": "fonts", "outcome": { "code": "applied" } },
                { "id": "old-tool", "outcome": { "code": "applied" } },
            ] }),
        ]
    );
    assert_eq!(
        computer.executed(),
        ["dnf install -y fonts", "dnf remove -y old-tool"]
    );
}

#[test]
fn a_failure_is_named_and_nothing_starts_after_it() {
    let failure = |execution| {
        let computer = computer().when_run("dnf install -y fonts", execution);
        let events = events(&computer, &["fonts", "update"]);
        assert_eq!(computer.executed(), ["dnf install -y fonts"]);
        let outcomes = outcomes(&events);
        assert_eq!(outcomes[1], json!({ "code": "not-started" }));
        assert_eq!(outcomes[0]["code"], "failed");
        outcomes[0]["reason"].clone()
    };

    assert_eq!(
        failure(Execution::fails(3)),
        json!({ "code": "command-failed", "exit_code": 3 })
    );
    assert_eq!(
        failure(Execution::is_killed()),
        json!({ "code": "command-failed", "exit_code": null })
    );
    assert_eq!(
        failure(Execution::cannot_start(ErrorKind::NotFound)),
        json!({ "code": "command-not-run" })
    );
    assert_eq!(
        failure(Execution::succeeds().changing("rpm -q fonts", 1)),
        json!({ "code": "still-to-do" })
    );
}

#[test]
fn a_check_without_an_answer_confirms_nothing() {
    let after = |check: &str, code| {
        let run = format!("{} install", check.split(' ').next().unwrap());
        let computer = computer().when_run(&run, Execution::succeeds().changing(check, code));
        outcomes(&events(&computer, &["driver"])).remove(0)
    };

    let unconfirmed = |reason| json!({ "code": "unconfirmed", "reason": { "code": reason } });
    assert_eq!(after("driver check", 126), unconfirmed("check-not-run"));
    assert_eq!(
        after("driver check", 11),
        unconfirmed("network-unavailable")
    );
    // The commands had to bring the update.
    let still_to_do = json!({ "code": "failed", "reason": { "code": "still-to-do" } });
    assert_eq!(after("driver check", 10), still_to_do);
}

#[test]
fn only_the_checks_that_need_root_run_as_root() {
    let computer = computer().checked_as_root("test -f /boot/entry").when_run(
        "touch /boot/entry",
        Execution::succeeds().changing("test -f /boot/entry", 0),
    );
    let events = events(&computer, &["entry"]);
    assert_eq!(outcomes(&events), [json!({ "code": "applied" })]);
}

#[test]
fn without_a_check_the_commands_alone_count() {
    let computer = computer().when_run("dnf upgrade -y", Execution::succeeds());
    let events = events(&computer, &["update"]);
    assert_eq!(outcomes(&events), [json!({ "code": "applied" })]);
}

#[test]
fn never_says_applied_while_the_session_commands_remain() {
    let computer = computer().when_run("dnf install -y phone", Execution::succeeds());
    let events = events(&computer, &["phone"]);
    assert_eq!(outcomes(&events), [json!({ "code": "session-pending" })]);
}

#[test]
fn a_leftover_still_there_is_a_failure() {
    let computer = computer().when_run(
        "dnf remove -y old-tool",
        Execution::succeeds().changing("rpm -q old-tool", 0),
    );
    let events = events(&computer, &["old-tool"]);
    let still_to_do = json!({ "code": "failed", "reason": { "code": "still-to-do" } });
    assert_eq!(outcomes(&events), [still_to_do]);
}

#[test]
fn refuses_what_the_installed_catalogue_does_not_have_before_any_command() {
    let refused = |computer: &FakeComputer, ids: &[&str]| {
        let mut events = events(computer, ids);
        assert_eq!(events.len(), 1);
        assert_eq!(events[0]["event"], "refused");
        assert_eq!(events[0]["format"], 1);
        assert_eq!(computer.executed(), [""; 0]);
        events[0]["reasons"].take()
    };

    // A command is not an identifier, and a leftover without commands has
    // nothing to run.
    assert_eq!(
        refused(&computer(), &["fonts", "rm -rf /", "only-reported"]),
        json!([
            { "code": "unknown", "id": "rm -rf /" },
            { "code": "unknown", "id": "only-reported" },
        ])
    );
    assert_eq!(refused(&computer(), &[]), json!([{ "code": "empty-list" }]));

    let mut without_catalogue = computer();
    without_catalogue.machine = std::mem::take(&mut without_catalogue.machine)
        .unreadable(INSTALLED_CATALOGUE, ErrorKind::NotFound);
    assert_eq!(
        refused(&without_catalogue, &["fonts"]),
        json!([{ "code": "invalid-catalogue" }])
    );
}

#[test]
fn a_stop_lets_the_current_step_end_and_starts_no_other() {
    let computer = computer().when_run(
        "dnf install -y fonts",
        Execution::succeeds()
            .stopped_meanwhile()
            .printing("Complete!")
            .changing("rpm -q fonts", 0),
    );
    assert_eq!(
        events(&computer, &["fonts", "update", "old-tool"]),
        [
            json!({ "event": "started", "format": 1, "steps": ["fonts", "update", "old-tool"] }),
            json!({ "event": "step-started", "id": "fonts", "position": 1, "total": 3 }),
            json!({ "event": "stop-requested" }),
            json!({ "event": "output", "id": "fonts", "line": "Complete!" }),
            json!({ "event": "step-finished", "id": "fonts", "outcome": { "code": "applied" } }),
            json!({ "event": "report", "steps": [
                { "id": "fonts", "outcome": { "code": "applied" } },
                { "id": "update", "outcome": { "code": "not-started" } },
                { "id": "old-tool", "outcome": { "code": "not-started" } },
            ] }),
        ]
    );
    assert_eq!(computer.executed(), ["dnf install -y fonts"]);
}

#[test]
fn starts_nothing_for_an_interface_already_gone() {
    let computer = computer().stopped_from_the_start();
    let events = events(&computer, &["fonts", "update"]);
    assert_eq!(events[1], json!({ "event": "stop-requested" }));
    let not_started = json!({ "code": "not-started" });
    assert_eq!(outcomes(&events), [not_started.clone(), not_started]);
    assert_eq!(computer.executed(), [""; 0]);
}

#[test]
fn a_second_application_is_refused_before_any_command() {
    let computer = computer().already_applying();
    assert_eq!(
        events(&computer, &["fonts"]),
        [json!({
            "event": "refused",
            "format": 1,
            "reasons": [{ "code": "already-running" }],
        })]
    );
    assert_eq!(computer.executed(), [""; 0]);
}

#[test]
fn says_that_the_computer_may_go_to_sleep_and_goes_on() {
    let computer = computer()
        .without_logind()
        .when_run("dnf upgrade -y", Execution::succeeds());
    let events = events(&computer, &["update"]);
    assert_eq!(
        events[1],
        json!({ "event": "sleep-not-blocked", "detail": "no logind" })
    );
    assert_eq!(outcomes(&events), [json!({ "code": "applied" })]);
}

#[test]
fn takes_the_user_from_pkexec_only() {
    for uid in [None, Some("0"), Some("alice"), Some("1000; id")] {
        let mut computer = computer();
        computer.machine = std::mem::take(&mut computer.machine).env("PKEXEC_UID", uid);
        assert_eq!(
            events(&computer, &["fonts"]),
            [json!({
                "event": "refused",
                "format": 1,
                "reasons": [{ "code": "no-session-user" }],
            })]
        );
    }
}
