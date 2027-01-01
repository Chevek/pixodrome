//! The code of the MOK screen before the updates, whose restart brings that screen.

use pixodrome_application::flow::{
    Answers, CodeAdvice, CodeBeforeUpdates, During, LostCode, PreliminaryStep as Step, Question,
    Remaining, UpdatesNext,
};
use pixodrome_application::update::scheduled::Scheduled;
use pixodrome_application::{CHECK_UPDATES, MokRequest};
use pixodrome_engine::{Choices, EXPECTED_RESTART, Machine};

use crate::code::{computer, with_secure_boot};
use crate::end::end;
use crate::fake_computer::{Execution, FakeComputer, Other};
use crate::preliminaries::lead;
use crate::search::search;
use crate::support::{DESKTOPS, choices};

/// As after an application whose request failed, while the earlier one still waits.
pub fn make_uncertain(computer: &FakeComputer) {
    let expected = computer.machine.read_file(EXPECTED_RESTART).unwrap();
    let uncertain = expected.replace("\"code_is_certain\":true", "\"code_is_certain\":false");
    assert_ne!(uncertain, expected);
    let machine = &computer.machine;
    machine.change_file(EXPECTED_RESTART, Ok(uncertain.as_bytes()));
}

/// What comes before the updates to install, for the plan of these choices: most often, their turn.
/// Root always has the settings to change, as they only come before what root does.
pub fn when_updates_wait(computer: &FakeComputer, choices: &Choices) -> Step {
    let machine = &computer.machine;
    machine.change_command("check settings", 1, "");
    machine.change_command(CHECK_UPDATES, 100, "");
    let step = lead(computer, choices, true, |preliminaries| {
        search(computer, preliminaries);
        match preliminaries.next_step() {
            Step::UpdatesFirst => preliminaries.next_step(),
            instead => instead,
        }
    });
    machine.change_command(CHECK_UPDATES, 0, "");
    step
}

/// The same for the update that is already scheduled.
pub fn when_one_is_scheduled(computer: &FakeComputer, choices: &Choices) -> Step {
    computer.machine.change_command("check settings", 1, "");
    lead(computer, choices, true, |preliminaries| {
        let mut step = preliminaries.next_step();
        // That of DNF may only be replaced by newer ones.
        if let Step::Search(mut search) = step {
            search.run(&computer.machine);
            preliminaries.searched(search);
            preliminaries.next_step();
            step = preliminaries.next_step();
        }
        match step {
            Step::ScheduledUpdate(_) => preliminaries.next_step(),
            instead => instead,
        }
    })
}

/// What an interface asks before the updates that come before this plan.
pub fn before_updates(computer: &FakeComputer, choices: &Choices) -> Option<CodeBeforeUpdates> {
    match when_updates_wait(computer, choices) {
        Step::CodeBeforeUpdates(code) => Some(code),
        Step::CalculateNeeds { .. } => None,
        other => panic!("{other:?}"),
    }
}

/// The same before the restart for the update that is already scheduled.
fn before_scheduled(computer: &FakeComputer, choices: &Choices) -> Option<CodeBeforeUpdates> {
    match when_one_is_scheduled(computer, choices) {
        Step::ScheduledRestart { code, .. } => code,
        other => panic!("{other:?}"),
    }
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
        assert!(code.asks_code());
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
    assert!(!code.asks_code());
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
    let code = before_scheduled(&computer, &driver).unwrap();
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
    assert!(!code.asks_code());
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
    for (other, scheduled) in [
        (Other::Discover, Scheduled::PackageKit),
        (Other::Software, Scheduled::Updates),
        (Other::FedoraUpgrade, Scheduled::FedoraUpgrade),
        (Other::Unknown, Scheduled::Other),
    ] {
        let computer = computer("KDE");
        end(&computer, &all);
        let computer = computer.with_an_update_of(other);
        let code = before_scheduled(&computer, &all).unwrap();
        assert_eq!(code.next(noted(true)), UpdatesNext::Updates);
        // Each one is cancelled in its own way.
        let cancel = UpdatesNext::CancelScheduled(scheduled);
        assert_eq!(code.next(noted(false)), cancel);
    }
}
