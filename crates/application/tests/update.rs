//! What the root helper runs and tells for the preliminary update. These tests fix the
//! format that `docs/evenements-json.md` describes.

mod fake_computer;

use fake_computer::fake_machine::FakeMachine;
use fake_computer::{Execution, FakeComputer, Other};
use pixodrome_application::session::Helper;
use pixodrome_application::update::flatpaks::{Installation, UPDATE_SYSTEM};
use pixodrome_application::update::module::{
    COPIED, GET, GET_AGAIN, PREPARE_WITH_MODULE, build as build_module,
};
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
            let last = computer.executed().pop().unwrap();
            assert!([PREPARE.trim(), PREPARE_WITH_MODULE.trim()].contains(&last.as_str()));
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
fn says_that_the_end_of_the_session_would_end_it_and_goes_on() {
    let computer = computer().staying_in_the_session();
    let events = events(&computer, &[ARGUMENT], true);
    assert_eq!(events[0], prepared()[0]);
    assert_eq!(
        events[1],
        json!({ "event": "session-not-left", "detail": "no systemd" })
    );
    assert_eq!(events[2..6], prepared()[1..]);
    assert_eq!(events.last().unwrap()["outcome"]["code"], "armed");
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
    let blocked = Execution::succeeds().transaction(&["E kernel-core 7.0-1"]);
    assert_eq!(
        report(&computer().with_updates(blocked)),
        json!({ "event": "update-report", "outcome": {
            "code": "failed",
            "reason": { "code": "unexpected-removal", "packages": ["kernel-core"] },
            "messages": ["Action sent error message: Pixodrome [a-random-token] blocks these \
                          removals, not declared or of a kernel that must stay: kernel-core"],
        }})
    );
    assert_eq!(
        report(
            &computer()
                .with_an_update_meanwhile_of(Other::Discover)
                .without_cleaning()
        ),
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

/// The interface may have looked before it came, or not at all.
#[test]
fn refuses_to_prepare_anything_beside_the_update_of_another_tool() {
    for other in [Other::Discover, Other::FedoraUpgrade, Other::Unknown] {
        let computer = computer().with_an_update_of(other);
        assert_eq!(
            events(&computer, &[ARGUMENT], true),
            [json!({
                "event": "refused",
                "format": 1,
                "reasons": [{ "code": "other-update-scheduled" }],
            })]
        );
        assert_eq!(computer.executed(), [""; 0]);
        assert!(computer.has_an_update_of(other));
    }
}

#[test]
fn names_what_the_user_must_confirm() {
    let removal = Execution::succeeds().transaction(&["E game 1-1", "I a 1-1", "O b 1-1"]);
    let events = events(&computer().with_updates(removal), &[ARGUMENT], true);
    assert_eq!(events[2]["to_confirm"], json!(["b", "game"]));
    assert_eq!(events[2]["unexpected"], json!([]));
    assert_eq!(events.last().unwrap()["outcome"]["code"], "armed");
}

#[test]
fn asks_again_if_something_else_is_prepared() {
    let other = Execution::succeeds().transaction(&["U app 3-1", "O app 1-1"]);
    let computer = computer().preparing_something_else_meanwhile(other);
    let events = events(&computer, &[ARGUMENT], true);
    let names = events.iter().map(|event| event["event"].as_str().unwrap());
    let expected = [
        "update-started",
        "update-phase",
        "transaction",
        "output",
        "update-ready",
        "update-changed",
        "update-phase",
        "update-phase",
        "transaction",
        "update-ready",
        "update-phase",
        "update-report",
    ];
    assert_eq!(names.collect::<Vec<_>>(), expected);
    let (prepare, clean) = (PREPARE.trim(), CLEAN.trim());
    assert_eq!(computer.executed(), [prepare, clean, prepare, ARM]);
}

#[test]
fn an_interface_gone_after_its_agreement_agrees_to_nothing_else() {
    let other = Execution::succeeds().transaction(&["E game 1-1"]);
    let computer = computer().preparing_something_else_meanwhile(other);
    let mut last = String::new();
    let result = computer.run(&[ARGUMENT.to_owned()], &mut |line| {
        if line.contains("update-ready") {
            computer.stop.agree();
            computer.stop.request();
        }
        last = line.to_owned();
    });
    assert_eq!(result.unwrap(), Some(0));
    let report: Value = serde_json::from_str(&last).unwrap();
    assert_eq!(report["outcome"]["code"], "cancelled");
    assert!(!computer.executed().contains(&ARM.to_owned()));
    assert!(!computer.has_a_prepared_update());
}

#[test]
fn what_dnf_keeps_must_be_what_the_control_saw() {
    let computer = computer().keeping_another_transaction();
    let events = events(&computer, &[ARGUMENT], true);
    let outcome = &events.last().unwrap()["outcome"];
    assert_eq!(outcome["reason"]["code"], "uncontrolled-transaction");
    assert!(!computer.has_a_prepared_update());
}

#[test]
fn builds_the_nvidia_modules_before_the_preparation() {
    let kernels = ["7.1-1.fc45.x86_64", "7.0-1.fc45.x86_64"];
    let computer = computer().with_modules_to_build(&kernels);
    let events = events(&computer, &[ARGUMENT], true);
    let build = |position: usize| {
        json!({
            "event": "module-build",
            "kernel": kernels[position - 1],
            "position": position,
            "total": 2,
        })
    };
    assert_eq!(
        events[1],
        json!({ "event": "update-phase", "phase": "preparing-module" })
    );
    // The headers of the kernels come at once.
    assert_eq!(events[2]["event"], "transaction");
    assert_eq!(
        events[3..6],
        [
            json!({ "event": "update-phase", "phase": "building-module" }),
            build(1),
            build(2),
        ]
    );
    assert_eq!(events[6..10], prepared()[1..]);
    assert_eq!(events.last().unwrap()["outcome"]["code"], "armed");
    let builds = kernels.map(|kernel| build_module(kernel).unwrap());
    let [first, second] = builds.each_ref().map(String::as_str);
    let prepare = PREPARE_WITH_MODULE.trim();
    assert_eq!(
        computer.executed(),
        [GET, first, second, prepare, ARM, COPIED]
    );
    let log = computer.root_logs().pop().unwrap();
    assert!(log.contains("dnf do --offline -y"), "{log}");
}

#[test]
fn a_module_that_does_not_build_holds_back_its_kernel() {
    let kernel = "7.1-1.fc45.x86_64";
    let failure = Execution::fails(1).printing("nv.c:1:2: error: unknown thing");
    let computer = computer()
        .with_modules_to_build(&[kernel])
        .when_the_module_is_built(kernel, failure);
    let events = events(&computer, &[ARGUMENT], true);
    let has = |event| assert!(events.contains(&event), "{events:?}");
    has(json!({
        "event": "module-not-built",
        "kernel": kernel,
        "messages": ["nv.c:1:2: error: unknown thing"],
    }));
    has(json!({
        "event": "held-back",
        "causes": [
            { "held": "kernel", "version": kernel, "reason": "not-built", "kernel": kernel,
              "log": "/var/log/pixodrome/nvidia-7.1-1.fc45.x86_64.log" },
        ],
        "packages": ["kernel-core 7.1-1.fc45.x86_64"],
    }));
    assert_eq!(events.last().unwrap()["outcome"]["code"], "armed");
    let build = build_module(kernel).unwrap();
    let prepare = PREPARE_WITH_MODULE.trim();
    assert_eq!(
        computer.executed(),
        [GET, &build, GET_AGAIN, prepare, ARM, COPIED]
    );
}

#[test]
fn only_the_name_of_a_kernel_reaches_the_commands() {
    assert!(build_module("7.4.0-2.cachylts1.fc45.x86_64").is_some());
    for name in ["", "7.1; reboot", "$(id)", "--kernels", "../7.1"] {
        assert_eq!(build_module(name), None);
    }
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

/// It changes nothing that belongs to a desktop.
#[test]
fn accepts_a_computer_without_gnome_nor_kde() {
    let mut computer = computer();
    computer.machine = std::mem::take(&mut computer.machine).with_desktops(&[]);
    let events = events(&computer, &[ARGUMENT], true);
    assert_eq!(events.last().unwrap()["outcome"]["code"], "armed");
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
    for (version, code) in [("43", "unsupported-machine"), ("46", "version-too-recent")] {
        let mut other = computer();
        other.machine = std::mem::take(&mut other.machine).file(
            "/etc/os-release",
            &format!("ID=fedora\nVERSION_ID={version}\n"),
        );
        assert_eq!(refused(&other, &[ARGUMENT]), code);
    }
    let mut past = computer();
    past.machine = std::mem::take(&mut past.machine).end_of_life_in(-31);
    assert_eq!(refused(&past, &[ARGUMENT]), "past-end-of-life");
    let unlogged = computer().without_root_log();
    assert_eq!(refused(&unlogged, &[ARGUMENT]), "log-not-writable");
}
