//! Root lets everyone read the certificate of the local key before it judges what it is asked
//! for. Complete actions of the helper on a simulated machine.

mod fake_computer;

use fake_computer::fake_machine::{FakeMachine, LOCAL_CERTIFICATE, enrolled_local_key};
use fake_computer::{Execution, FakeComputer};
use pixodrome_application::session::{self, Ending, Helper};
use pixodrome_application::update::ARGUMENT;
use pixodrome_application::{Event, Outcome, RefusalReason};
use pixodrome_engine::{Answer, LocalKey, Objection, analyse, known_local_key};

const CATALOGUE: &str = r#"
format = 1

[[modification]]
id = "key"
mode = "auto"
title = "Key"
windows = "Driver signature enforcement"
summary = "Asks to trust a key."
takes_effect = "restart"
check = "is akmods key trusted"
check_needs_root = true
check_without_root = "is copy trusted"
mok_request = "is key missing"
commands = "request key"

[[modification]]
id = "fonts"
mode = "auto"
title = "Fonts"
windows = "Fonts"
summary = "Installs fonts."
commands = "install fonts"

[[modification]]
id = "driver"
mode = "auto"
title = "Driver"
windows = "Graphics driver"
summary = "Installs a driver."
commands = "install driver"
"#;

const ROLES: [(&str, &str); 2] = [("key", "enrol-local-key"), ("driver", "performance-driver")];

/// The local key is enrolled. Nobody but root can know it.
fn computer() -> FakeComputer {
    let machine = FakeMachine::fedora("45", "GNOME")
        .with_roles(CATALOGUE, &ROLES)
        .pci(&[("0x10de", "0x2b85", "0x030000")])
        .secure_boot(true, Some(&enrolled_local_key()))
        .command("is akmods key trusted", 0, "")
        .command("is copy trusted", 126, "");
    FakeComputer::new(machine)
        .checked_as_root("is akmods key trusted")
        .when_run("install driver", Execution::succeeds())
        .when_run("install fonts", Execution::succeeds())
}

fn apply(computer: &FakeComputer, ids: &[&str]) -> (Vec<Event>, Ending) {
    let mut events = Vec::new();
    let in_session = computer.in_session(&[]);
    let ending = session::apply(computer, ids, None, &in_session, &mut |event| {
        events.push(event.clone());
    });
    (events, ending)
}

fn local_key(computer: &FakeComputer) -> LocalKey {
    analyse(&computer.machine).unwrap().local_key()
}

#[test]
fn a_key_enrolled_without_pixodrome_is_known_from_the_first_action() {
    let computer = computer().with_local_key(LOCAL_CERTIFICATE, None, "is copy trusted", 0);
    assert_eq!(local_key(&computer), LocalKey::Unverified);
    let (events, ending) = apply(&computer, &["key", "driver"]);
    let Ending::Finished(report) = ending else {
        panic!("{ending:?}");
    };
    // Neither a request nor a code: there is no MOK screen.
    assert_eq!(report.steps[0].outcome, Outcome::AlreadyDone);
    assert_eq!(report.steps[1].outcome, Outcome::Applied);
    assert_eq!(report.mok_screen, None);
    let has_code = |event: &Event| matches!(event, Event::MokCode { .. });
    assert!(!events.iter().any(has_code));
    assert_eq!(computer.executed(), ["install driver"]);
    assert_eq!(local_key(&computer), LocalKey::Enrolled);
}

/// The plan was made with the copy of the key that akmods no longer signs with: the driver
/// would be refused at the next start.
#[test]
fn a_list_is_judged_with_the_key_of_today() {
    let new = b"another certificate";
    let mut computer =
        computer().with_local_key(new, Some(LOCAL_CERTIFICATE), "is copy trusted", 1);
    computer.machine = std::mem::take(&mut computer.machine)
        .local_key()
        .command("is akmods key trusted", 1, "")
        .command("is copy trusted", 0, "");
    assert_eq!(local_key(&computer), LocalKey::Enrolled);
    let (_, ending) = apply(&computer, &["driver"]);
    let Ending::Refused(reasons) = ending else {
        panic!("{ending:?}");
    };
    let missing = Objection::MissingPrerequisite {
        id: "driver".into(),
        candidates: vec!["key".into()],
    };
    let first = [
        RefusalReason::List(missing.clone()),
        RefusalReason::RunAgain,
    ];
    assert_eq!(reasons, first);
    assert_eq!(computer.executed(), [""; 0]);
    // The next plan knows it. The same list would not be new: to run again would change nothing.
    assert_eq!(local_key(&computer), LocalKey::Replaced);
    let (_, ending) = apply(&computer, &["driver"]);
    let Ending::Refused(reasons) = ending else {
        panic!("{ending:?}");
    };
    assert_eq!(reasons, [RefusalReason::List(missing)]);
}

/// `akmods` has no key here: the unknown one comes from another program, or from the user.
#[test]
fn an_unknown_key_that_is_not_the_local_one_is_known_from_the_first_action() {
    let mut computer = computer().without_local_key("is copy trusted");
    computer.machine =
        std::mem::take(&mut computer.machine).command("is akmods key trusted", 1, "");
    assert_eq!(local_key(&computer), LocalKey::Unverified);
    let (_, ending) = apply(&computer, &["driver"]);
    let Ending::Refused(reasons) = ending else {
        panic!("{ending:?}");
    };
    assert_eq!(reasons.last(), Some(&RefusalReason::RunAgain));
    assert_eq!(computer.executed(), [""; 0]);
    let another = (LocalKey::Absent, Answer::Yes);
    assert_eq!(known_local_key(&computer.machine), another);
}

/// The copy of another key stays there, enrolled, and root could not replace it.
#[test]
fn a_copy_that_root_could_not_compare_is_never_believed() {
    // 126: root does not know either.
    for code in [1, 126] {
        let mut computer = computer();
        computer.machine = std::mem::take(&mut computer.machine)
            .local_key()
            .command("is akmods key trusted", code, "")
            .command("is copy trusted", 0, "");
        let (_, ending) = apply(&computer, &["fonts", "driver"]);
        let Ending::Refused(reasons) = ending else {
            panic!("{ending:?}");
        };
        let missing = Objection::MissingPrerequisite {
            id: "driver".into(),
            candidates: vec!["key".into()],
        };
        assert_eq!(reasons, [RefusalReason::List(missing)]);
        assert_eq!(computer.executed(), [""; 0]);

        // What does not need the key goes on.
        let (_, ending) = apply(&computer, &["fonts"]);
        let Ending::Finished(report) = ending else {
            panic!("{ending:?}");
        };
        assert_eq!(report.steps[0].outcome, Outcome::Applied);
    }
}

#[test]
fn the_preliminary_update_is_such_an_action_too() {
    let computer = computer().with_local_key(LOCAL_CERTIFICATE, None, "is copy trusted", 0);
    let computer = computer.with_updates(Execution::succeeds());
    computer.run(&[ARGUMENT.into()], &mut |_| {}).unwrap();
    assert_eq!(local_key(&computer), LocalKey::Enrolled);
}

#[test]
fn nothing_is_published_beside_another_action() {
    // The fake computer panics if it is.
    let computer = computer().with_local_key(LOCAL_CERTIFICATE, None, "is copy trusted", 0);
    let (_, ending) = apply(&computer.already_applying(), &["driver"]);
    assert!(matches!(ending, Ending::Refused(_)), "{ending:?}");
}
