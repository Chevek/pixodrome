//! The code of the MOK screen at the end: what to do with it, and the restart that waits for it.

use pixodrome_application::MokRequest;
use pixodrome_application::flow::{
    Answers, CodeAdvice, During, End, LostCode, Question, Remaining, RestartRefusal,
};
use pixodrome_application::session::Restart;
use pixodrome_engine::INSTALLED_CATALOGUE;

use crate::end::{YES, assert_proposes_no_restart, end, end_before_secure_boot};
use crate::fake_computer::fake_machine::FakeMachine;
use crate::fake_computer::{Build, Execution, FakeComputer};
use crate::support::{DESKTOPS, choices, saved};

const CATALOGUE: &str = r#"
format = 1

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
id = "driver"
mode = "optional"
default = false
title = "Driver"
windows = "Graphics driver"
summary = "Installs a driver, and asks to trust its key."
check = "check driver"
takes_effect = "restart"
needed_to_start = true
mok_request = "is key missing"
commands = "install driver"
"#;

/// With Secure Boot. Everything is to do, and succeeds.
fn computer(desktop: &str) -> FakeComputer {
    with_secure_boot(true, desktop)
}

fn with_secure_boot(is_on: bool, desktop: &str) -> FakeComputer {
    let machine = FakeMachine::fedora("45", desktop)
        .secure_boot(is_on, None)
        .file(INSTALLED_CATALOGUE, CATALOGUE)
        .command("is key missing", 0, "")
        .command("check key", 1, "")
        .command("check request", 1, "")
        .command("check settings", 1, "")
        .command("check driver", 1, "");
    let applied = |check| Execution::succeeds().changing(check, 0);
    FakeComputer::new(machine)
        .when_run("request key", applied("check request"))
        .when_run("change settings", applied("check settings"))
        .when_run("install driver", applied("check driver"))
        .listing_mok_requests("[key 1]", "")
}

fn advice(end: &End) -> Option<&CodeAdvice> {
    end.remaining.iter().find_map(|remaining| match remaining {
        Remaining::MokCode(advice) => Some(advice),
        _ => None,
    })
}

const BOTH_QUESTIONS: [Question; 2] = [Question::CodeIsNoted, Question::Restart(During::Nothing)];

/// The restart only comes once the user has the code.
fn assert_waits_for_the_code(computer: &FakeComputer, end: &End) {
    assert_eq!(end.questions, BOTH_QUESTIONS);
    let only_restart = Answers {
        restart: true,
        ..Answers::default()
    };
    for answers in [Answers::default(), only_restart] {
        let refusal = end.restart_request(answers).unwrap_err();
        assert_eq!(refusal, RestartRefusal::CodeNotNoted);
    }
    let only_code = Answers {
        code_is_noted: true,
        ..Answers::default()
    };
    let refusal = end.restart_request(only_code).unwrap_err();
    assert_eq!(refusal, RestartRefusal::NotAgreed);
    assert_eq!(computer.asked_to_restart(), [""; 0]);

    end.restart_request(YES).unwrap().send(computer).unwrap();
    assert_eq!(computer.restarts(), [Restart::Normal]);
}

#[test]
fn the_restart_waits_until_the_code_is_noted() {
    for (_, name) in DESKTOPS {
        let computer = computer(name).listing_mok_requests("[key 1]", "[key 1]");
        let end = end(&computer, &choices(&[], &[]));
        let to_note = CodeAdvice::WriteDown {
            requests: vec![MokRequest::Enroll, MokRequest::Delete],
            if_lost: LostCode::AskedAgain,
        };
        // After the choices, which no answer loses.
        let last = end.remaining.last();
        assert_eq!(last, Some(&Remaining::MokCode(to_note)));
        assert!(saved(&computer).is_some());
        // The code itself went to the interface only.
        let codes = computer.mok_codes();
        let code = codes.iter().flatten().next().unwrap();
        assert!(!format!("{end:?}").contains(code));
        assert_waits_for_the_code(&computer, &end);
    }
}

#[test]
fn a_code_that_an_earlier_application_gave_is_to_be_found_first() {
    for (_, name) in DESKTOPS {
        let computer = computer(name);
        end(&computer, &choices(&[], &[]));
        // The user leaves the request out this time: it still waits.
        let end = end(&computer, &choices(&[], &["key"]));
        let to_find = CodeAdvice::Find {
            requests: vec![MokRequest::Enroll],
            if_lost: LostCode::AskedAgain,
        };
        assert_eq!(advice(&end), Some(&to_find));
        assert_waits_for_the_code(&computer, &end);
    }
}

#[test]
fn a_new_code_replaces_the_earlier_one() {
    let computer = computer("GNOME");
    end(&computer, &choices(&[], &[]));
    let again = end(&computer, &choices(&[], &[]));
    let advice = advice(&again);
    assert!(
        matches!(advice, Some(CodeAdvice::WriteDown { .. })),
        "{advice:?}"
    );
}

#[test]
fn a_code_that_nothing_will_ask_for_is_to_be_forgotten() {
    let computer = computer("GNOME").listing_mok_requests("", "");
    let end = end(&computer, &choices(&[], &[]));
    assert_eq!(advice(&end), Some(&CodeAdvice::Forget));
    assert_eq!(end.questions, [Question::Restart(During::Nothing)]);
    let restart = Answers {
        restart: true,
        ..Answers::default()
    };
    end.restart_request(restart)
        .unwrap()
        .send(&computer)
        .unwrap();
    assert_eq!(computer.restarts(), [Restart::Normal]);
}

/// What `pixodrome-cli` has always done: the advice is to run Pixodrome again first, but nothing
/// asks whether the user has a code. No restart is to be proposed there once the end has moved
/// here (docs/feuille-de-route.md).
#[test]
fn an_uncertain_code_of_this_application_does_not_hold_the_restart() {
    for (_, name) in DESKTOPS {
        let computer = computer(name).when_run("request key", Execution::fails(1));
        let end = end(&computer, &choices(&[], &[]));
        let again = CodeAdvice::AskAgain { is_earlier: false };
        assert_eq!(advice(&end), Some(&again));
        assert_eq!(end.questions, [Question::Restart(During::Nothing)]);
        let restart = Answers {
            restart: true,
            ..Answers::default()
        };
        end.restart_request(restart)
            .unwrap()
            .send(&computer)
            .unwrap();
        assert_eq!(computer.restarts(), [Restart::Normal]);
    }
}

#[test]
fn an_uncertain_code_of_an_earlier_application_holds_the_restart() {
    for (_, name) in DESKTOPS {
        let computer = computer(name).when_run("request key", Execution::fails(1));
        end(&computer, &choices(&[], &[]));
        let end = end(&computer, &choices(&[], &["key"]));
        let again = CodeAdvice::AskAgain { is_earlier: true };
        assert_eq!(advice(&end), Some(&again));
        assert_waits_for_the_code(&computer, &end);
    }
}

#[test]
fn a_code_without_a_report_is_uncertain() {
    // Killed once the code is given: nothing says what was asked for.
    let computer = computer("GNOME").killed_after(3);
    let end = end(&computer, &choices(&[], &[]));
    let again = CodeAdvice::AskAgain { is_earlier: false };
    assert_eq!(advice(&end), Some(&again));
}

#[test]
fn an_interface_that_only_shows_the_interruption_gets_the_same_advice() {
    let again = CodeAdvice::AskAgain { is_earlier: false };
    assert_eq!(CodeAdvice::without_report(true), Some(again));
    assert_eq!(CodeAdvice::without_report(false), None);
}

#[test]
fn without_any_request_there_is_no_code() {
    let computer = computer("GNOME");
    let end = end(&computer, &choices(&[], &["key"]));
    assert_eq!(advice(&end), None);
    assert_eq!(end.questions, [Question::Restart(During::Nothing)]);
}

#[test]
fn a_lost_code_can_be_left_out_while_secure_boot_is_off() {
    // The driver works without its key, and nothing would ask for it again.
    let if_lost = |end: &End| match advice(end) {
        Some(CodeAdvice::WriteDown { if_lost, .. } | CodeAdvice::Find { if_lost, .. }) => *if_lost,
        other => panic!("{other:?}"),
    };
    let choices = choices(&["driver"], &[]);
    let computer = with_secure_boot(false, "GNOME");
    assert_eq!(if_lost(&end(&computer, &choices)), LostCode::KeyLater);
    assert_eq!(if_lost(&end(&computer, &choices)), LostCode::KeyLater);

    let computer = with_secure_boot(false, "GNOME");
    let before = end_before_secure_boot(&computer, &choices);
    assert_eq!(if_lost(&before), LostCode::KeyBeforeSecureBoot);
}

#[test]
fn a_noted_code_does_not_allow_an_unsafe_restart() {
    for (_, name) in DESKTOPS {
        let failed = computer(name).when_run("install driver", Execution::fails(1));
        let building = computer(name).building_a_driver(Build::NeverEnds);
        for computer in [failed, building] {
            let end = end(&computer, &choices(&["driver"], &[]));
            // Still to write down: the next start asks for it, whoever restarts.
            let advice = advice(&end);
            assert!(
                matches!(advice, Some(CodeAdvice::WriteDown { .. })),
                "{advice:?}"
            );
            assert_proposes_no_restart(&end);
            assert_eq!(computer.asked_to_restart(), [""; 0]);
        }
    }
}
