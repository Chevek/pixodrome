//! The code of the MOK screen: who creates it, when, and who sees it. A complete
//! application on a simulated machine.

mod fake_computer;

use fake_computer::fake_machine::FakeMachine;
use fake_computer::{Execution, FakeComputer};
use pixodrome_application::session::{self, Ending, LogCopy};
use pixodrome_application::{Event, MokRequest, MokScreen, Outcome, Report};
use pixodrome_engine::{EXPECTED_RESTART, ExpectedRestart, INSTALLED_CATALOGUE, Machine};

const CATALOGUE: &str = r#"
format = 1

[[modification]]
id = "fonts"
mode = "auto"
title = "Fonts"
windows = "Fonts"
summary = "Installs fonts."
commands = "install fonts"

[[modification]]
id = "key"
mode = "auto"
title = "Key"
windows = "Driver signature enforcement"
summary = "Asks to trust a key."
takes_effect = "restart"
check_pending = "is requested"
mok_request = "is key missing"
commands = "request key"

[[modification]]
id = "driver"
mode = "auto"
title = "Driver"
windows = "Graphics driver"
summary = "Installs a driver, and asks to trust its key."
mok_request = "is driver key missing"
commands = "install driver"
"#;

/// Everything is to do, and both keys are missing.
fn computer() -> FakeComputer {
    let machine = FakeMachine::fedora("45", "GNOME")
        .file(INSTALLED_CATALOGUE, CATALOGUE)
        .command("is requested", 0, "")
        .command("is key missing", 0, "")
        .command("is driver key missing", 0, "");
    FakeComputer::new(machine)
        .checked_as_root("is key missing")
        // To the user, mokutil says that nothing waits.
        .checked_as_root("is requested")
        .when_run("install fonts", Execution::succeeds())
        .when_run(
            "request key",
            Execution::succeeds().printing("SKIP: nothing"),
        )
        .when_run("install driver", Execution::succeeds())
        .listing_mok_requests("SHA1 Fingerprint: 2b:b0\n", "")
}

fn apply(computer: &FakeComputer) -> (Vec<Event>, Report) {
    let mut events = Vec::new();
    let copy = LogCopy::create(&computer.machine).unwrap();
    let ids = ["fonts", "key", "driver"];
    let in_session = computer.in_session(&[]);
    let ending = session::apply(computer, &ids, Some(copy), &in_session, &mut |event| {
        events.push(event.clone());
    });
    let Ending::Finished(report) = ending else {
        panic!("{ending:?}");
    };
    (events, report)
}

/// Each code that the interface receives, and its place among the events.
fn codes(events: &[Event]) -> Vec<(usize, String)> {
    let codes = events
        .iter()
        .enumerate()
        .filter_map(|(place, event)| match event {
            Event::MokCode { code } => Some((place, code.reveal().to_owned())),
            _ => None,
        });
    codes.collect()
}

#[test]
fn one_code_for_every_request_is_sent_before_the_first_one() {
    let mut seen = Vec::new();
    for _ in 0..20 {
        let computer = computer();
        let (events, _) = apply(&computer);
        let [(place, code)] = &codes(&events)[..] else {
            panic!("{events:?}");
        };
        assert!(matches!(&events[place - 1], Event::StepStarted { id, .. } if id == "key"));
        assert!(matches!(&events[place + 1], Event::Output { id, .. } if id == "key"));
        let given = Some(code.clone());
        assert_eq!(computer.mok_codes(), [None, given.clone(), given]);
        assert_eq!(code.len(), 6);
        assert!(
            code.chars().all(|c| "bcdefghjklnoprstuvx".contains(c)),
            "{code}"
        );
        seen.push(code.clone());
    }
    let letters: std::collections::HashSet<_> = seen.concat().chars().collect();
    assert!(letters.len() > 10, "{letters:?}");
    seen.sort();
    seen.dedup();
    assert!(seen.len() > 18, "{seen:?}");
}

#[test]
fn a_modification_that_needs_no_request_creates_no_code() {
    let mut computer = computer();
    computer.machine = std::mem::take(&mut computer.machine)
        .command("is key missing", 1, "")
        .command("is driver key missing", 1, "");
    let (events, report) = apply(&computer);
    assert_eq!(codes(&events), []);
    assert_eq!(computer.mok_codes(), [None, None, None]);
    assert_eq!(report.mok_screen, None);

    // The tool that answers may come with the commands.
    computer.machine =
        std::mem::take(&mut computer.machine).command("is driver key missing", 127, "");
    let (events, _) = apply(&computer);
    assert_eq!(codes(&events).len(), 1);
}

#[test]
fn no_log_has_the_code_even_if_the_commands_write_it() {
    let written = Execution::fails(1).printing_its_mok_code();
    let computer = computer().when_run("request key", written);
    let (events, report) = apply(&computer);
    let (_, code) = &codes(&events)[0];
    let Outcome::Failed { messages, .. } = &report.steps[1].outcome else {
        panic!("{report:?}");
    };
    assert_eq!(messages, &["password: ******!"]);
    for text in [computer.root_logs(), computer.copies()].concat() {
        assert!(text.contains("password: ******!"), "{text}");
        assert!(!text.contains(code.as_str()), "{text}");
        assert!(!text.contains("mok-code"), "{text}");
    }
    let others = events
        .iter()
        .filter(|event| !matches!(event, Event::MokCode { .. }));
    assert!(!format!("{:?}", others.collect::<Vec<_>>()).contains(code.as_str()));
}

#[test]
fn the_report_says_what_waits_for_the_mok_screen_and_if_the_code_is_the_right_one() {
    use MokRequest::{Delete, Enroll};
    let screen = |computer: &FakeComputer| apply(computer).1.mok_screen.unwrap();
    let known = |requests: &[MokRequest]| MokScreen {
        requests: requests.into(),
        code_is_certain: true,
    };
    assert_eq!(screen(&computer()), known(&[Enroll]));
    let both = computer().listing_mok_requests("[key 1]", "[key 1]");
    assert_eq!(screen(&both), known(&[Enroll, Delete]));
    let none = computer().listing_mok_requests("", "\n");
    assert_eq!(screen(&none), known(&[]));

    // What cannot be read may be there.
    let mut silent = computer();
    silent.machine = std::mem::take(&mut silent.machine).command(
        pixodrome_application::mok::MOK_DELETIONS,
        127,
        "",
    );
    assert_eq!(screen(&silent), known(&[Enroll, Delete]));

    // Requests may remain from before, with another code.
    let failed = |id: &str, computer: FakeComputer| computer.when_run(id, Execution::fails(1));
    let one = failed("request key", computer());
    assert!(screen(&one).code_is_certain);
    assert!(!screen(&failed("install driver", one)).code_is_certain);
}

/// Nothing else waits for the restart, and the next application still has to know of it.
#[test]
fn a_request_is_remembered_even_if_its_step_fails() {
    let failing = |computer: FakeComputer| {
        let failed = || Execution::fails(1);
        let computer = computer.when_run("request key", failed());
        computer.when_run("install driver", failed())
    };
    let computer = failing(computer());
    apply(&computer);
    let expected = ExpectedRestart::read(&computer.machine).unwrap();
    assert!(!expected.is_wanted());
    let screen = MokScreen {
        requests: vec![MokRequest::Enroll],
        code_is_certain: false,
    };
    assert_eq!(expected.mok_screen, Some(screen));

    // Then a step cancels it, and fails before asking again: nothing waits any more.
    let computer = computer.listing_mok_requests("", "");
    apply(&computer);
    assert!(computer.machine.read_file(EXPECTED_RESTART).is_ok());
    assert_eq!(ExpectedRestart::read(&computer.machine), None);
}

#[test]
fn nothing_is_remembered_without_a_request_nor_a_restart() {
    let failed = || Execution::fails(1);
    let computer = computer().when_run("request key", failed());
    let computer = computer.when_run("install driver", failed());
    let computer = computer.listing_mok_requests("", "");
    apply(&computer);
    assert!(computer.machine.read_file(EXPECTED_RESTART).is_err());
}
