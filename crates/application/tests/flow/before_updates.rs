//! The code of the MOK screen before the updates, whose restart brings that screen.

use pixodrome_application::MokRequest;
use pixodrome_application::flow::{
    Answers, CodeAdvice, CodeBeforeUpdates, During, LostCode, Question, Remaining, UpdatesNext,
    plan,
};
use pixodrome_engine::{
    Choices, EXPECTED_RESTART, INSTALLED_CATALOGUE, Machine, analyse, load_catalogue,
};

use crate::code::{computer, with_secure_boot};
use crate::end::end;
use crate::fake_computer::{Execution, FakeComputer, Other};
use crate::support::{DESKTOPS, choices};

/// As after an application whose request failed, while the earlier one still waits.
pub fn make_uncertain(computer: &FakeComputer) {
    let expected = computer.machine.read_file(EXPECTED_RESTART).unwrap();
    let uncertain = expected.replace("\"code_is_certain\":true", "\"code_is_certain\":false");
    assert_ne!(uncertain, expected);
    let machine = &computer.machine;
    machine.change_file(EXPECTED_RESTART, Ok(uncertain.as_bytes()));
}

/// What an interface asks before the updates that come before this plan.
pub fn before_updates(computer: &FakeComputer, choices: &Choices) -> Option<CodeBeforeUpdates> {
    let machine = &computer.machine;
    let catalogue = machine.read_file(INSTALLED_CATALOGUE).unwrap();
    let catalogue = load_catalogue(&catalogue).unwrap();
    let mut analysis = analyse(machine).unwrap();
    analysis.check_states(machine, &catalogue);
    let planned = plan(machine, &catalogue, &analysis, choices.clone()).unwrap();
    CodeBeforeUpdates::new(machine, &planned.plan, false)
}

pub fn noted(code_is_noted: bool) -> Answers {
    Answers {
        code_is_noted,
        ..Answers::default()
    }
}

fn find(if_lost: LostCode) -> CodeAdvice {
    CodeAdvice::Find {
        requests: vec![MokRequest::Enroll],
        if_lost,
    }
}

#[test]
fn the_updates_wait_for_the_code_or_leave_this_plan_give_another() {
    for (_, name) in DESKTOPS {
        let computer = computer(name);
        let all = choices(&[], &[]);
        assert_eq!(before_updates(&computer, &all), None);

        end(&computer, &all);
        let code = before_updates(&computer, &all).unwrap();
        assert_eq!(code.advice, find(LostCode::AskedAgain));
        assert_eq!(code.next(noted(true)), UpdatesNext::Updates);
        assert_eq!(code.next(noted(false)), UpdatesNext::ApplyFirst);
        assert_eq!(computer.asked_to_restart(), [""; 0]);

        // That restart brings the screen, and the code has served.
        computer.start_again();
        assert_eq!(before_updates(&computer, &all), None);
    }
}

#[test]
fn an_uncertain_code_never_allows_the_updates() {
    let computer = computer("GNOME").when_run("request key", Execution::fails(1));
    let all = choices(&[], &[]);
    end(&computer, &all);
    let code = before_updates(&computer, &all).unwrap();
    assert_eq!(code.advice, CodeAdvice::AskAgain { is_earlier: true });
    for is_noted in [true, false] {
        assert_eq!(code.next(noted(is_noted)), UpdatesNext::ApplyFirst);
    }
}

#[test]
fn a_plan_that_gives_no_new_code_does_not_come_first() {
    let computer = computer("GNOME");
    end(&computer, &choices(&[], &[]));
    let code = before_updates(&computer, &choices(&[], &["key"])).unwrap();
    assert_eq!(code.advice, find(LostCode::AskedAgain));
    assert_eq!(code.next(noted(true)), UpdatesNext::Updates);
    assert_eq!(code.next(noted(false)), UpdatesNext::FollowAdvice);

    // The driver works without its key for now, and is not to be installed again.
    let computer = with_secure_boot(false, "GNOME");
    let driver = choices(&["driver"], &[]);
    end(&computer, &driver);
    let code = before_updates(&computer, &driver).unwrap();
    assert_eq!(code.advice, find(LostCode::KeyLater));
    assert_eq!(code.next(noted(false)), UpdatesNext::FollowAdvice);
    // To cancel the updates would give nothing either.
    let computer = computer.with_an_update_of(Other::Discover);
    let code = before_updates(&computer, &driver).unwrap();
    assert_eq!(code.next(noted(false)), UpdatesNext::FollowAdvice);
}

/// To run Pixodrome again would never give another, and nothing needs it.
#[test]
fn an_uncertain_code_that_nothing_needs_prevents_no_restart() {
    let computer = with_secure_boot(false, "GNOME");
    let driver = choices(&["driver"], &[]);
    end(&computer, &driver);
    make_uncertain(&computer);
    let code = before_updates(&computer, &driver).unwrap();
    assert_eq!(code.advice, CodeAdvice::LeaveScreen);
    assert_eq!(code.next(noted(false)), UpdatesNext::Updates);

    let end = end(&computer, &driver);
    assert!(
        end.remaining
            .contains(&Remaining::MokCode(CodeAdvice::LeaveScreen))
    );
    assert_eq!(end.questions, [Question::Restart(During::Nothing)]);
}

/// With Secure Boot, that code may be the one of a driver.
#[test]
fn an_uncertain_code_stays_in_the_way_with_secure_boot() {
    let computer = computer("GNOME");
    end(&computer, &choices(&[], &[]));
    make_uncertain(&computer);
    let code = before_updates(&computer, &choices(&[], &["key"])).unwrap();
    assert_eq!(code.advice, CodeAdvice::AskAgain { is_earlier: true });
    assert_eq!(code.next(noted(true)), UpdatesNext::FollowAdvice);
}

/// The driver also asks for keys, but may find them accepted: only what gave the code gives
/// another for sure.
#[test]
fn only_what_gave_the_code_comes_first() {
    let computer = computer("GNOME");
    end(&computer, &choices(&[], &[]));
    let code = before_updates(&computer, &choices(&["driver"], &["key"])).unwrap();
    assert_eq!(code.next(noted(false)), UpdatesNext::FollowAdvice);
}

/// Root would refuse the application.
#[test]
fn a_scheduled_update_is_to_be_cancelled_before_another_code() {
    let all = choices(&[], &[]);
    for other in [Other::Discover, Other::Software, Other::FedoraUpgrade] {
        let computer = computer("KDE");
        end(&computer, &all);
        let computer = computer.with_an_update_of(other);
        let code = before_updates(&computer, &all).unwrap();
        assert_eq!(code.next(noted(true)), UpdatesNext::Updates);
        assert_eq!(code.next(noted(false)), UpdatesNext::CancelScheduled);
    }
}
