//! The log of an application, on a simulated machine: what it keeps, and what
//! never enters it.

mod fake_computer;

use fake_computer::fake_machine::FakeMachine;
use fake_computer::{Execution, FakeComputer};
use pixodrome_application::session::{self, Ending, Helper, LogCopy};
use pixodrome_application::{Event, Log, Outcome, RefusalReason, helper};
use pixodrome_engine::{INSTALLED_CATALOGUE, Step, load_catalogue};

const CATALOGUE: &str = r#"
format = 1

[[modification]]
id = "fonts"
mode = "auto"
title = "Fonts"
windows = "Fonts"
summary = "Installs fonts."
commands = '''
dnf install -y fonts
fc-cache
'''

[[modification]]
id = "update"
mode = "auto"
title = "Update"
windows = "Windows Update"
summary = "Updates the system."
commands = "dnf upgrade -y"
"#;

const FONTS: &str = "dnf install -y fonts\nfc-cache";

fn computer() -> FakeComputer {
    FakeComputer::new(FakeMachine::fedora("45", "GNOME").file(INSTALLED_CATALOGUE, CATALOGUE))
        .when_run(
            FONTS,
            Execution::succeeds().printing("Installing\r\u{1b}[1mdone é"),
        )
        .when_run("dnf upgrade -y", Execution::fails(1))
}

fn apply(computer: &FakeComputer, ids: &[&str]) -> (Ending, Vec<Event>) {
    let copy = LogCopy::create(&computer.machine).unwrap();
    let mut events = Vec::new();
    let ending = session::apply(
        computer,
        ids,
        Some(copy),
        &computer.in_session(&[]),
        &mut |event| {
            events.push(event.clone());
        },
    );
    (ending, events)
}

/// The lines after the first one, which has the date, without their times.
fn lines(log: &str) -> Vec<String> {
    let lines = log.lines().skip(1).map(|line| {
        let (time, text) = line.split_at(10);
        assert!(time.trim().is_empty() || time.trim().parse::<f64>().is_ok());
        match text.split_once(" after ") {
            Some((text, duration)) => {
                let seconds = duration.strip_suffix(" s").unwrap();
                assert!(seconds.parse::<f64>().is_ok(), "{duration}");
                text.trim().to_owned()
            }
            None => text.trim().to_owned(),
        }
    });
    lines.collect()
}

#[test]
fn keeps_the_commands_their_output_and_the_results() {
    let computer = computer();

    apply(&computer, &["fonts", "update"]);

    let logs = computer.root_logs();
    assert_eq!(logs.len(), 1);
    assert!(logs[0].starts_with("Pixodrome "), "{}", logs[0]);
    let expected = [
        r#"started {"format":1,"steps":["fonts","update"]}"#,
        r#"step-started {"id":"fonts","position":1,"total":2}"#,
        "$ dnf install -y fonts",
        "$ fc-cache",
        r"| Installing\r\u{1b}[1mdone é",
        r#"step-finished {"id":"fonts","outcome":{"code":"applied"}}"#,
        r#"step-started {"id":"update","position":2,"total":2}"#,
        "$ dnf upgrade -y",
        r#"step-finished {"id":"update","outcome":{"code":"failed","messages":[],"reason":{"code":"command-failed","exit_code":1}}}"#,
        r#"report {"steps":[{"id":"fonts","outcome":{"code":"applied"}},{"id":"update","outcome":{"code":"failed","messages":[],"reason":{"code":"command-failed","exit_code":1}}}]}"#,
    ];
    assert_eq!(lines(&logs[0]), expected);
    // The interface does not receive the commands: they are in its plan.
    let received: Vec<_> = expected.iter().filter(|l| !l.starts_with('$')).collect();
    let copies = computer.copies();
    assert_eq!(copies.len(), 1);
    assert_eq!(lines(&copies[0]).iter().collect::<Vec<_>>(), received);
}

#[test]
fn is_usable_after_a_crash_of_the_interface() {
    let computer = computer().killed_after(3);
    let (ending, _) = apply(&computer, &["fonts", "update"]);
    assert!(matches!(ending, Ending::Interrupted));
    assert_eq!(lines(&computer.copies()[0]).len(), 3);
}

#[test]
fn an_impossible_log_is_told_before_any_command() {
    let without_directory = computer().without_root_log();
    let (ending, _) = apply(&without_directory, &["fonts"]);
    let Ending::Refused(reasons) = ending else {
        panic!("{ending:?}");
    };
    assert_eq!(reasons, [RefusalReason::LogNotWritable]);
    assert_eq!(without_directory.executed(), [""; 0]);

    // A full disk accepts a new file, but not its content.
    let full = computer().with_root_log_full_after(0);
    assert!(matches!(apply(&full, &["fonts"]).0, Ending::Refused(_)));
    assert_eq!(full.executed(), [""; 0]);
}

#[test]
fn a_log_that_becomes_impossible_is_told_once_and_stops_nothing() {
    for lines in 1..8 {
        let computer = computer().with_root_log_full_after(lines);
        let (ending, events) = apply(&computer, &["fonts"]);
        assert!(matches!(ending, Ending::Finished(_)));
        let told = events.iter().filter(|e| **e == Event::LogIncomplete);
        assert_eq!(told.count(), 1, "after {lines} lines");
        assert!(matches!(events.first(), Some(Event::Started { .. })));
        assert!(matches!(events.last(), Some(Event::Report(_))));
    }
}

#[test]
fn an_application_that_did_not_start_leaves_no_copy() {
    let computers = [
        computer().not_authorised(126),
        computer().not_authorised(127),
        computer().without_root_log(),
    ];
    for computer in computers {
        apply(&computer, &["fonts"]);
        assert_eq!(computer.copies(), [""; 0]);
    }
}

/// The same first line for an application and for a preliminary update: the event that
/// follows tells which.
#[test]
fn the_first_line_is_true_for_any_action() {
    let mut log = Vec::new();
    Log::new(&mut log).unwrap();
    let log = String::from_utf8(log).unwrap();
    assert!(log.contains(", log started on 20"), "{log}");
    assert!(log.ends_with(" UTC\n"), "{log}");
}

#[test]
fn a_secret_reaches_the_interface_but_no_log() {
    const CODE: &str = "bcdfgh";
    let secret = || Event::MokCode { code: CODE.into() };

    // From the helper to the interface, beside its log.
    let (mut sent, mut log) = (Vec::new(), Vec::new());
    let mut channel = helper::Channel::new(&mut sent);
    channel.open_log(Box::new(&mut log)).unwrap();
    channel.send(&secret());
    channel.send(&Event::LogIncomplete);
    drop(channel);
    let sent = String::from_utf8(sent).unwrap();
    let first = sent.lines().next().unwrap();
    assert_eq!(first, format!(r#"{{"code":"{CODE}","event":"mok-code"}}"#));
    assert_eq!(
        lines(&String::from_utf8(log).unwrap()),
        ["log-incomplete {}"]
    );

    // From what the interface receives to the user, beside its copy.
    struct Sending(String);
    impl Helper for Sending {
        fn run(&self, _: &[String], on_line: &mut dyn FnMut(&str)) -> std::io::Result<Option<i32>> {
            self.0.lines().for_each(on_line);
            Ok(None)
        }
    }
    let computer = computer();
    let copy = LogCopy::create(&computer.machine).unwrap();
    let mut events = Vec::new();
    session::apply(
        &Sending(sent),
        &["fonts"],
        Some(copy),
        &computer.in_session(&[]),
        &mut |event| {
            events.push(event.clone());
        },
    );
    assert_eq!(events, [secret(), Event::LogIncomplete]);
    assert_eq!(lines(&computer.copies()[0]), ["log-incomplete {}"]);

    // Nor by the usual ways to write an event.
    assert!(serde_json::to_string(&secret()).is_err());
    assert!(!format!("{:?}", secret()).contains(CODE));
}

#[test]
fn the_copy_also_has_what_ran_in_the_session() {
    let source = CATALOGUE.replace(
        "id = \"update\"",
        "id = \"update\"\nuser_commands = \"notify\"",
    );
    let machine = FakeMachine::fedora("45", "GNOME").file(INSTALLED_CATALOGUE, &source);
    let computer = FakeComputer::new(machine)
        .when_run("dnf upgrade -y", Execution::succeeds())
        .when_run_in_session("notify", Execution::succeeds().printing("told"));
    let catalogue = load_catalogue(&source).unwrap();
    let copy = LogCopy::create(&computer.machine).unwrap();
    let in_session = computer.in_session(&[Step::Modification(&catalogue.modifications[1])]);
    let mut last = None;
    let ending = session::apply(
        &computer,
        &["update"],
        Some(copy),
        &in_session,
        &mut |event| {
            last = Some(event.clone());
        },
    );

    // Only one report, with the final results.
    let Ending::Finished(report) = ending else {
        panic!("no report");
    };
    assert_eq!(report.steps[0].outcome, Outcome::Applied);
    assert_eq!(last, Some(Event::Report(report)));
    let copy = lines(&computer.copies()[0]);
    assert_eq!(
        copy[2..],
        [
            r#"step-finished {"id":"update","outcome":{"code":"session-pending"}}"#,
            r#"session-step-started {"id":"update"}"#,
            "$ notify",
            "| told",
            r#"step-finished {"id":"update","outcome":{"code":"applied"}}"#,
            r#"report {"steps":[{"id":"update","outcome":{"code":"applied"}}]}"#,
        ]
    );
    // That one is not for root: its application ends with the helper.
    assert!(!computer.root_logs()[0].contains("notify"));
}
