//! From another computer: nothing leads to the settings of the firmware, and the MOK screen waits
//! until the user is in front of this one.

use std::io::ErrorKind;

use pixodrome_application::MokRequest;
use pixodrome_application::flow::{
    Answers, Awaited, ChoicesOutcome, CodeAdvice, During, OnSite, Question, Remaining,
    RestartReason, RestartRefusal, RestartRequest, UpdatesNext, is_remote_session, plan,
};
use pixodrome_application::session::{NotRestarted, Restart};
use pixodrome_engine::{
    Choices, INSTALLED_CATALOGUE, Machine, REMOTE_SESSION_CHECK, analyse, load_catalogue,
};

use crate::before_updates::{before_updates, make_uncertain};
use crate::code;
use crate::end::{self, YES, assert_proposes_no_restart, end};
use crate::fake_computer::FakeComputer;
use crate::fake_computer::fake_machine::FakeMachine;
use crate::support::{DESKTOPS, choices, ids, saved};

const SSH: Option<&str> = Some("192.0.2.1 50000 192.0.2.2 22");

pub fn by_ssh(mut computer: FakeComputer) -> FakeComputer {
    computer.machine = computer.machine.copy().by_ssh();
    computer
}

#[test]
fn either_sign_makes_a_session_remote() {
    let machine = |ssh, logind: &str| {
        FakeMachine::fedora("45", "GNOME")
            .env("SSH_CONNECTION", ssh)
            .printing_command(REMOTE_SESSION_CHECK, logind)
    };
    // A desktop or a console, in front of the computer.
    assert!(!is_remote_session(&machine(None, "no\n")));
    assert!(!is_remote_session(&machine(Some(""), "no\n")));
    assert!(is_remote_session(&machine(SSH, "yes\n")));
    // In a tmux opened in front of it, or if sshd opens no session.
    assert!(is_remote_session(&machine(SSH, "no\n")));
    // After sudo or su, which forget the variable.
    assert!(is_remote_session(&machine(None, "yes\n")));

    let without_logind = FakeMachine::fedora("45", "GNOME")
        .failing_command(REMOTE_SESSION_CHECK, ErrorKind::TimedOut);
    assert!(!is_remote_session(&without_logind));
    assert!(is_remote_session(
        &without_logind.env("SSH_CONNECTION", SSH)
    ));
}

/// Ready for the factory keys, which only the settings of the firmware bring back.
fn ready_for_the_firmware() -> FakeComputer {
    let computer = by_ssh(end::in_setup_mode("GNOME"));
    computer.machine.change_command("check kernel", 0, "");
    computer
}

#[test]
fn the_end_shows_the_steps_in_the_firmware_but_never_restarts_into_it() {
    let computer = ready_for_the_firmware();
    let choices = choices(&[], &["fonts"]);
    let end = end(&computer, &choices);
    let outcome = ChoicesOutcome::Saved { remaining: vec![] };
    let [
        Remaining::TurnSecureBootBackOn(_),
        Remaining::FirmwareOnSite,
        Remaining::Choices(told),
    ] = &end.remaining[..]
    else {
        panic!("{:?}", end.remaining);
    };
    assert_eq!(told, &outcome);
    // For the day when the user is in front of it.
    assert_eq!(saved(&computer).unwrap().awaited, Awaited::Firmware);
    assert_proposes_no_restart(&end);
    assert_eq!(computer.asked_to_restart(), [""; 0]);
}

/// As the question about Secure Boot asks for it.
#[test]
fn a_restart_into_the_firmware_is_refused_even_after_a_yes() {
    for computer in [
        by_ssh(end::computer("GNOME")),
        // A desktop opened from another computer.
        FakeComputer::new(
            FakeMachine::fedora("45", "GNOME").printing_command(REMOTE_SESSION_CHECK, "yes\n"),
        ),
    ] {
        let reason = RestartReason::SecureBoot;
        let request = RestartRequest::new(
            &computer.machine,
            reason,
            &Choices::default(),
            ids(&["tool"]),
        );
        assert!(request.is_out_of_reach());
        assert_eq!(saved(&computer).unwrap().awaited, Awaited::Firmware);
        let result = request.send(&computer);
        assert!(
            matches!(result, Err(NotRestarted::OutOfReach)),
            "{result:?}"
        );
        assert_eq!(computer.asked_to_restart(), [""; 0]);
        assert!(!computer.next_restart_opens_firmware());
    }
}

/// Someone in front of the computer asked for the firmware, then did not restart.
#[test]
fn a_normal_restart_never_opens_the_firmware_from_there() {
    let request = |computer: &FakeComputer| {
        let reason = RestartReason::PreparedUpdates;
        let request =
            RestartRequest::new(&computer.machine, reason, &Choices::default(), Vec::new());
        assert!(!request.is_out_of_reach());
        request.send(computer)
    };
    let undone = by_ssh(end::computer("GNOME")).opening_firmware_next();
    request(&undone).unwrap();
    assert_eq!(undone.restarts(), [Restart::Normal]);

    let kept = by_ssh(end::computer("GNOME"))
        .opening_firmware_next()
        .keeping_the_firmware_request();
    let result = request(&kept);
    assert!(
        matches!(result, Err(NotRestarted::OutOfReach)),
        "{result:?}"
    );
    assert_eq!(kept.asked_to_restart(), [""; 0]);
}

/// The user also has a desktop open on this computer: it is asked to restart, and nothing else
/// changes.
fn by_ssh_with_open(desktop: &str, mut computer: FakeComputer) -> FakeComputer {
    computer.machine = computer.machine.copy().by_ssh().with_open_desktop(desktop);
    computer
}

#[test]
fn a_desktop_open_there_does_not_lead_to_the_firmware_either() {
    for (_, desktop) in DESKTOPS {
        let computer = by_ssh_with_open(desktop, end::in_setup_mode(desktop));
        computer.machine.change_command("check kernel", 0, "");
        let end = end(&computer, &choices(&[], &["fonts"]));
        assert!(end.remaining.contains(&Remaining::FirmwareOnSite));
        assert_proposes_no_restart(&end);

        let (reason, none) = (RestartReason::SecureBoot, Choices::default());
        let request = RestartRequest::new(&computer.machine, reason, &none, Vec::new());
        assert!(request.is_out_of_reach());
        let result = request.send(&computer);
        assert!(
            matches!(result, Err(NotRestarted::OutOfReach)),
            "{result:?}"
        );
        assert_eq!(computer.asked_to_restart(), [""; 0]);
        assert!(!computer.next_restart_opens_firmware());
    }
}

#[test]
fn a_desktop_open_there_is_only_asked_once_the_user_is_in_front_of_the_mok_screen() {
    for (_, desktop) in DESKTOPS {
        let computer = by_ssh_with_open(desktop, code::computer(desktop));
        let end = end(&computer, &choices(&[], &[]));
        assert_eq!(end.questions, ALL_QUESTIONS);
        let nobody = Answers {
            is_in_front: false,
            ..YES
        };
        let refusal = end.restart_request(nobody).unwrap_err();
        assert_eq!(refusal, RestartRefusal::NobodyInFront);
        assert_eq!(computer.asked_to_restart(), [""; 0]);
        end.restart_request(YES).unwrap().send(&computer).unwrap();
        assert_eq!(computer.asked_to_restart(), [desktop]);
        assert_eq!(computer.restarts(), [Restart::Normal]);
    }
}

const ALL_QUESTIONS: [Question; 3] = [
    Question::CodeIsNoted,
    Question::IsInFront,
    Question::Restart(During::Nothing),
];

#[test]
fn the_restart_waits_until_the_user_is_in_front_of_the_mok_screen() {
    let computer = by_ssh(code::computer("GNOME"));
    let all = choices(&[], &[]);
    let first = end(&computer, &all);
    // The code of this application, then of an earlier one.
    let later = end(&computer, &choices(&[], &["key"]));
    for end in [first, later] {
        assert_eq!(end.questions, ALL_QUESTIONS);
        let nobody = Answers {
            is_in_front: false,
            ..YES
        };
        let refusal = end.restart_request(nobody).unwrap_err();
        assert_eq!(refusal, RestartRefusal::NobodyInFront);
        assert_eq!(computer.asked_to_restart(), [""; 0]);
        end.restart_request(YES).unwrap();
    }
}

/// Even without a code, that screen waits for a key press.
#[test]
fn a_screen_to_leave_needs_someone_in_front_too() {
    let computer = by_ssh(code::with_secure_boot(false, "GNOME"));
    let driver = choices(&["driver"], &[]);
    end(&computer, &driver);
    make_uncertain(&computer);
    let code = before_updates(&computer, &driver).unwrap();
    assert_eq!(code.advice, CodeAdvice::LeaveScreen);
    assert!(code.needs_presence);
    assert!(code.asks_presence(false));
    assert_eq!(code.next(Answers::default()), UpdatesNext::OnceInFront);
    assert_eq!(code.next(YES), UpdatesNext::Updates);

    let end = end(&computer, &driver);
    let questions = [Question::IsInFront, Question::Restart(During::Nothing)];
    assert_eq!(end.questions, questions);
}

#[test]
fn without_the_mok_screen_a_remote_restart_asks_nothing_more() {
    let computer = by_ssh(code::computer("GNOME"));
    let end = end(&computer, &choices(&[], &["key"]));
    assert_eq!(end.questions, [Question::Restart(During::Nothing)]);
}

#[test]
fn an_earlier_request_waits_for_the_user_before_the_updates_too() {
    let computer = by_ssh(code::computer("GNOME"));
    let all = choices(&[], &[]);
    end(&computer, &all);
    let code = before_updates(&computer, &all).unwrap();
    assert!(matches!(&code.advice, CodeAdvice::Find { requests, .. }
        if *requests == [MokRequest::Enroll]));
    assert!(code.needs_presence);
    // Without the code, the restart does not come next.
    assert_eq!(
        [true, false].map(|has| code.asks_presence(has)),
        [true, false]
    );
    let with_code = |is_in_front| Answers {
        code_is_noted: true,
        is_in_front,
        restart: false,
        uninstall: false,
    };
    assert_eq!(code.next(with_code(true)), UpdatesNext::Updates);
    // Not even this plan: it would only give another code, for the same screen.
    assert_eq!(code.next(with_code(false)), UpdatesNext::OnceInFront);
    // Without the code, as in front of the computer.
    assert_eq!(code.next(Answers::default()), UpdatesNext::ApplyFirst);

    // A desktop in front of the computer.
    let computer = code::computer("GNOME");
    end(&computer, &all);
    let code = before_updates(&computer, &all).unwrap();
    assert!(!code.needs_presence);
    assert!(!code.asks_presence(true));
}

/// No answer allows Pixodrome to restart, but the user may do it alone.
#[test]
fn an_uncertain_code_needs_someone_in_front_but_asks_nothing() {
    let computer = by_ssh(code::computer("GNOME"));
    let all = choices(&[], &[]);
    end(&computer, &all);
    make_uncertain(&computer);
    let code = before_updates(&computer, &all).unwrap();
    assert_eq!(code.advice, CodeAdvice::AskAgain { is_earlier: true });
    assert!(code.needs_presence);
    assert_eq!([true, false].map(|has| code.asks_presence(has)), [false; 2]);
    assert_eq!(code.next(YES), UpdatesNext::ApplyFirst);
}

/// What an interface says before the application.
fn on_site(computer: &FakeComputer, choices: &Choices) -> OnSite {
    let machine = &computer.machine;
    let catalogue = machine.read_file(INSTALLED_CATALOGUE).unwrap();
    let catalogue = load_catalogue(&catalogue).unwrap();
    let mut analysis = analyse(machine).unwrap();
    analysis.check_states(machine, &catalogue);
    let planned = plan(machine, &catalogue, &analysis, choices.clone()).unwrap();
    OnSite::new(machine, &planned.plan)
}

#[test]
fn what_needs_the_user_there_is_known_before_the_application() {
    let all = choices(&[], &[]);
    let remote = by_ssh(code::computer("GNOME"));
    let told = on_site(&remote, &all);
    assert_eq!((told.mok_screen, told.firmware), (true, false));
    let without_key = on_site(&remote, &choices(&[], &["key"]));
    assert_eq!(without_key, OnSite::default());
    // Already there: its commands do not run.
    remote.machine.change_command("check key", 0, "");
    assert_eq!(on_site(&remote, &all), OnSite::default());

    let told = on_site(&ready_for_the_firmware(), &choices(&[], &["fonts"]));
    assert_eq!((told.mok_screen, told.firmware), (false, true));

    let there = code::computer("GNOME");
    assert_eq!(on_site(&there, &all), OnSite::default());
}
