//! What an earlier application left unfinished, before the updates, whose restart is the start
//! that needs it.

use pixodrome_application::flow::{
    PreliminaryStep as Step, Remaining, ScheduledUpdate, UnfinishedBeforeUpdates,
};
use pixodrome_application::update::scheduled::Scheduled;
use pixodrome_engine::{Choices, ExpectedRestart, INSTALLED_CATALOGUE};

use crate::before_updates::{when_one_is_scheduled, when_updates_wait};
use crate::end::{assert_proposes_no_restart, end};
use crate::fake_computer::fake_machine::FakeMachine;
use crate::fake_computer::{Execution, FakeComputer, Other};
use crate::support::{DESKTOPS, choices, ids};

const CATALOGUE: &str = r#"
format = 1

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
id = "kernel"
mode = "auto"
title = "Kernel"
windows = "None"
summary = "Installs a kernel."
check = "check kernel"
takes_effect = "restart"
needed_to_start = true
commands = "install kernel"

[[modification]]
id = "driver"
mode = "auto"
title = "Driver"
windows = "Graphics driver"
summary = "Installs a driver."
check = "check driver"
takes_effect = "restart"
needed_to_start = true
commands = "install driver"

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
"#;

/// The kernel and the driver cannot be installed yet.
pub fn computer(machine: FakeMachine) -> FakeComputer {
    let machine = machine
        .file(INSTALLED_CATALOGUE, CATALOGUE)
        .command("is key missing", 0, "")
        .command("check settings", 1, "")
        .command("check kernel", 1, "")
        .command("check driver", 1, "")
        .command("check key", 1, "")
        .command("check request", 1, "");
    FakeComputer::new(machine)
        .when_run("change settings", succeeds("check settings"))
        .when_run("request key", succeeds("check request"))
        .when_run("install kernel", Execution::fails(1))
        .when_run("install driver", Execution::fails(1))
        .listing_mok_requests("[key 1]", "")
}

fn succeeds(check: &str) -> Execution {
    Execution::succeeds().changing(check, 0)
}

/// What an interface asks before the updates that come before this plan.
fn before_updates(computer: &FakeComputer, choices: &Choices) -> Option<UnfinishedBeforeUpdates> {
    match when_updates_wait(computer, choices) {
        Step::Unfinished {
            unfinished,
            scheduled: None,
        } => Some(unfinished),
        Step::CalculateNeeds { .. } => None,
        other => panic!("{other:?}"),
    }
}

/// The same before this update, which is already scheduled.
fn before_scheduled(
    computer: &FakeComputer,
    choices: &Choices,
    scheduled: Scheduled,
) -> UnfinishedBeforeUpdates {
    match when_one_is_scheduled(computer, choices) {
        Step::Unfinished {
            unfinished,
            scheduled: Some(ScheduledUpdate::OfOther(told)),
        } if told == scheduled => unfinished,
        other => panic!("{other:?}"),
    }
}

fn apply_first(unfinished: &[&str]) -> Option<UnfinishedBeforeUpdates> {
    let ids = ids(unfinished);
    Some(UnfinishedBeforeUpdates::ApplyFirst { ids })
}

fn not_applied_again(left: &[&str]) -> Option<UnfinishedBeforeUpdates> {
    let ids = ids(left);
    Some(UnfinishedBeforeUpdates::NotAppliedAgain { ids })
}

#[test]
fn the_plan_that_finishes_all_of_it_comes_before_the_updates() {
    for (_, name) in DESKTOPS {
        let computer = computer(FakeMachine::fedora("45", name));
        let all = choices(&[], &[]);
        assert_eq!(before_updates(&computer, &all), None);

        let after = end(&computer, &all);
        assert!(after.remaining.contains(&Remaining::Unfinished {
            ids: ids(&["kernel", "driver"]),
        }));
        assert_proposes_no_restart(&after);
        let both = apply_first(&["kernel", "driver"]);
        assert_eq!(before_updates(&computer, &all), both);

        // One of them succeeds: only the other one counts.
        let computer = computer.when_run("install kernel", succeeds("check kernel"));
        end(&computer, &all);
        assert_eq!(before_updates(&computer, &all), apply_first(&["driver"]));
        let computer = computer.when_run("install driver", succeeds("check driver"));
        end(&computer, &all);
        assert_eq!(before_updates(&computer, &all), None);
        assert_eq!(computer.asked_to_restart(), [""; 0]);
    }
}

#[test]
fn a_plan_that_leaves_some_of_it_does_not_come_first() {
    let computer = computer(FakeMachine::fedora("45", "GNOME"));
    end(&computer, &choices(&[], &[]));
    let some = choices(&[], &["driver"]);
    assert_eq!(
        before_updates(&computer, &some),
        not_applied_again(&["driver"])
    );
    let none = choices(&[], &["driver", "kernel"]);
    let left = not_applied_again(&["kernel", "driver"]);
    assert_eq!(before_updates(&computer, &none), left);
    // To cancel the update would not help this plan.
    let computer = computer.with_an_update_of(Other::Discover);
    let scheduled = before_scheduled(&computer, &none, Scheduled::PackageKit);
    assert_eq!(Some(scheduled), left);
}

/// Root would refuse the application.
#[test]
fn a_scheduled_update_is_to_be_cancelled_before_it_is_finished() {
    let all = choices(&[], &[]);
    for (other, scheduled) in [
        (Other::Discover, Scheduled::PackageKit),
        (Other::Software, Scheduled::Updates),
        (Other::FedoraUpgrade, Scheduled::FedoraUpgrade),
        (Other::Unknown, Scheduled::Other),
    ] {
        let computer = computer(FakeMachine::fedora("45", "KDE"));
        end(&computer, &all);
        let computer = computer.with_an_update_of(other);
        let ids = ids(&["kernel", "driver"]);
        let expected = UnfinishedBeforeUpdates::CancelScheduled { ids, scheduled };
        assert_eq!(before_scheduled(&computer, &all, scheduled), expected);
    }
}

/// Whatever becomes of the code, no restart comes before the plan.
#[test]
fn a_code_that_waits_changes_nothing() {
    let machine = FakeMachine::fedora("45", "GNOME").secure_boot(true, None);
    let computer = computer(machine);
    let all = choices(&[], &[]);
    end(&computer, &all);
    let expected = ExpectedRestart::read(&computer.machine).unwrap();
    assert!(expected.mok_screen.is_some());
    let both = apply_first(&["kernel", "driver"]);
    assert_eq!(before_updates(&computer, &all), both);
    let without_key = choices(&[], &["key"]);
    assert_eq!(before_updates(&computer, &without_key), both);
}

/// The next start is the same as the last one: root notes nothing.
#[test]
fn a_failure_alone_does_not_hold_the_updates() {
    let computer = computer(FakeMachine::fedora("45", "GNOME"));
    end(&computer, &choices(&[], &["settings"]));
    assert_eq!(before_updates(&computer, &choices(&[], &[])), None);
}
