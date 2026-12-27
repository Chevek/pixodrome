//! What the root helper runs and tells for the preliminary update. These tests fix the
//! format that `docs/evenements-json.md` describes.

mod fake_computer;

use fake_computer::fake_machine::FakeMachine;
use fake_computer::{Execution, FakeComputer};
use pixodrome_application::session::Helper;
use pixodrome_application::update::flatpaks::{Installation, UPDATE_SYSTEM};
use pixodrome_application::update::{ARGUMENT, ARM, CLEAN, PREPARE};
use serde_json::{Value, json};

fn computer() -> FakeComputer {
    let updates = Execution::succeeds()
        .transaction(&["U app 2-1", "O app 1-1"])
        .printing("Complete!");
    FakeComputer::new(FakeMachine::fedora("45", "KDE")).with_updates(updates)
}

/// The events. Once the updates are ready, the interface agrees, or closes the input of
/// the helper.
fn events(computer: &FakeComputer, arguments: &[&str], agrees: bool) -> Vec<Value> {
    let arguments: Vec<_> = arguments.iter().map(|a| a.to_string()).collect();
    let mut events = Vec::new();
    let code = computer.run(&arguments, &mut |line| {
        let event: Value = serde_json::from_str(line).unwrap();
        if event["event"] == "update-ready" {
            // Nothing is armed before the agreement.
            assert_eq!(computer.executed().last().unwrap(), PREPARE.trim());
            if !agrees {
                computer.stop.request();
            } else {
                assert!(computer.stop.agree());
            }
        }
        events.push(event);
    });
    assert_eq!(code.unwrap(), Some(0));
    events
}

fn prepared() -> Vec<Value> {
    vec![
        json!({ "event": "update-started", "format": 1 }),
        json!({ "event": "update-phase", "phase": "preparing" }),
        json!({
            "event": "transaction",
            "id": "system-update",
            "removed": [],
            "installed": [],
            "updated": [{
                "name": "app",
                "arch": "x86_64",
                "version": "2-1",
                "from": "1-1",
                "change": "upgrade",
            }],
            "unexpected": [],
        }),
        json!({ "event": "output", "id": "system-update", "line": "Complete!" }),
        json!({ "event": "update-ready" }),
    ]
}

#[test]
fn prepares_waits_for_the_agreement_then_arms() {
    let computer = computer();
    let events = events(&computer, &[ARGUMENT], true);
    let end = [
        json!({ "event": "update-phase", "phase": "arming" }),
        json!({ "event": "update-report", "outcome": { "code": "armed" } }),
    ];
    assert_eq!(events, [prepared(), end.to_vec()].concat());
    assert_eq!(computer.executed(), [PREPARE.trim(), ARM]);

    let log = computer.root_logs().pop().unwrap();
    for text in [
        "$ dnf upgrade --offline --refresh -y",
        "update-report",
        "| Complete!",
    ] {
        assert!(log.contains(text), "{text} in {log}");
    }
}

#[test]
fn the_end_of_the_input_cancels_and_cleans() {
    let computer = computer();
    let events = events(&computer, &[ARGUMENT], false);
    let end = [
        json!({ "event": "stop-requested" }),
        json!({ "event": "update-phase", "phase": "cleaning" }),
        json!({ "event": "update-report", "outcome": { "code": "cancelled" } }),
    ];
    assert_eq!(events, [prepared(), end.to_vec()].concat());
    assert_eq!(computer.executed(), [PREPARE.trim(), CLEAN.trim()]);
}

#[test]
fn updates_the_flatpaks_of_the_system_first() {
    let computer = computer().with_flatpaks(
        Installation::System,
        Execution::fails(1).printing("Not updated: app/org.game.Game/x86_64/stable"),
    );
    let events = events(&computer, &[ARGUMENT], true);
    let line = "Not updated: app/org.game.Game/x86_64/stable";
    let flatpaks = [
        json!({ "event": "update-phase", "phase": "system-flatpaks" }),
        json!({ "event": "output", "id": "system-update", "line": line }),
        json!({
            "event": "flatpaks-not-updated",
            "installation": "system",
            "names": ["org.game.Game"],
        }),
    ];
    assert_eq!(events[1..4], flatpaks);
    assert_eq!(events[4..8], prepared()[1..]);
    assert_eq!(events.last().unwrap()["outcome"]["code"], "armed");
    assert_eq!(
        computer.executed(),
        [UPDATE_SYSTEM.trim(), PREPARE.trim(), ARM]
    );
}

#[test]
fn failures_have_their_code() {
    let report = |computer: &FakeComputer| events(computer, &[ARGUMENT], true).pop().unwrap();
    let blocked = Execution::succeeds().transaction(&["E game 1-1"]);
    assert_eq!(
        report(&computer().with_updates(blocked)),
        json!({ "event": "update-report", "outcome": {
            "code": "failed",
            "reason": { "code": "unexpected-removal", "packages": ["game"] },
            "messages": ["Action sent error message: Pixodrome [a-random-token] blocks removals \
                          that are not declared: game"],
        }})
    );
    assert_eq!(
        report(&computer().with_an_update_of_discover().without_cleaning()),
        json!({ "event": "update-report", "left_behind": true, "outcome": {
            "code": "failed", "reason": { "code": "not-armed" }, "messages": [],
        }})
    );
    let nothing = Execution::succeeds().transaction(&[]);
    assert_eq!(
        report(&computer().with_updates(nothing)),
        json!({ "event": "update-report", "outcome": { "code": "nothing-to-do" } })
    );
}

#[test]
fn stopped_before_it_begins_it_runs_nothing() {
    let computer = computer().stopped_from_the_start();
    let events = events(&computer, &[ARGUMENT], true);
    assert_eq!(
        events.last().unwrap(),
        &json!({ "event": "update-report", "outcome": { "code": "cancelled" } })
    );
    assert_eq!(computer.executed(), [""; 0]);
}

#[test]
fn takes_no_parameter_and_has_the_refusals_of_an_application() {
    let mut other = computer();
    other.machine = std::mem::take(&mut other.machine).file(
        pixodrome_engine::INSTALLED_CATALOGUE,
        "format = 1\nmodification = []\n",
    );
    let refused = |computer: &FakeComputer, arguments: &[&str]| {
        let events = events(computer, arguments, true);
        assert_eq!(computer.executed(), [""; 0]);
        assert_eq!((events.len(), &events[0]["event"]), (1, &json!("refused")));
        events[0]["reasons"][0]["code"].clone()
    };
    assert_eq!(refused(&other, &[ARGUMENT, "vim"]), "unknown");
    let busy = computer().already_applying();
    assert_eq!(refused(&busy, &[ARGUMENT]), "already-running");
    let elsewhere = computer().logged_into(None);
    assert_eq!(refused(&elsewhere, &[ARGUMENT]), "unsupported-desktop");
    let unlogged = computer().without_root_log();
    assert_eq!(refused(&unlogged, &[ARGUMENT]), "log-not-writable");
}
