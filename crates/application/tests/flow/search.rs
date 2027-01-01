//! The search for system updates, as a window leads it: what each answer leads to, and the restart
//! that is advised once the system is up to date.

use std::io::ErrorKind;
use std::thread;

use pixodrome_application::flow::{
    AfterFailedBuild, Answers, Awaited, BuildBeforeRestart, BuildInProgress, ChoicesOutcome,
    During, FailedBuild, Preliminaries, PreliminaryStep as Step, RestartReason, RestartRequest,
    ScheduledUpdate, SearchInProgress, UpdateRestart, WITHOUT_MODULE,
};
use pixodrome_application::session::Restart;
use pixodrome_application::update::held::HELD_BACK;
use pixodrome_application::update::last::{LastResult, LastUpdate};
use pixodrome_application::update::scheduled::Scheduled;
use pixodrome_application::{
    CHANGED_SINCE_START, CHECK_UPDATES, FIRMWARE_UPDATES, FirmwareUpdate, UnknownUpdates,
};
use pixodrome_engine::Choices;

use crate::authorisation::final_agreement;
use crate::fake_computer::fake_machine::FakeMachine;
use crate::fake_computer::{Build, FakeComputer, Other, Start};
use crate::preliminaries::{
    assert_comes_first, assert_nothing_changed, lead, ordinary, with_ours, without_answers,
    without_its_module,
};
use crate::support::{choices, ids, saved};
use crate::unfinished;

fn search_to_run(preliminaries: &mut Preliminaries) -> SearchInProgress {
    match preliminaries.next_step() {
        Step::Search(search) => search,
        other => panic!("{other:?}"),
    }
}

/// Runs the search. Gives what is told of it at once.
pub fn search(
    computer: &FakeComputer,
    preliminaries: &mut Preliminaries,
) -> (Option<LastUpdate>, Vec<String>) {
    let mut search = search_to_run(preliminaries);
    search.run(&computer.machine);
    preliminaries.searched(search);
    match preliminaries.next_step() {
        Step::Searched { last, unreachable } => (last, unreachable),
        other => panic!("{other:?}"),
    }
}

/// Every step after the search.
fn after_search(computer: &FakeComputer, is_attended: bool) -> Vec<Step> {
    lead(computer, &choices(&[], &[]), is_attended, |preliminaries| {
        search(computer, preliminaries);
        let mut steps = vec![preliminaries.next_step()];
        while !matches!(steps.last(), Some(Step::Ready | Step::Stopped)) {
            steps.push(preliminaries.next_step());
        }
        steps
    })
}

/// The preliminary update was scheduled, then the computer started this many hours ago.
fn started_since(computer: FakeComputer, hours: u64) -> FakeComputer {
    let computer = computer.installing_the_updates_hours_ago(hours);
    computer.start_again();
    computer
}

/// The updates are less than 24 hours old, older than that, or never came from Pixodrome.
fn recent() -> FakeComputer {
    started_since(with_ours(), 23)
}

fn older() -> [FakeComputer; 2] {
    [started_since(with_ours(), 25), ordinary()]
}

#[test]
fn firmware_updates_are_announced_first_and_only_if_the_system_has_to_be_up_to_date() {
    let firmware =
        r#"{"Devices": [{"Name": "SSD", "Version": "1", "Releases": [{"Version": "2"}]}]}"#;
    let told = Step::FirmwareUpdates(vec![FirmwareUpdate {
        device: "SSD".into(),
        installed: Some("1".into()),
        available: Some("2".into()),
    }]);
    let computer = ordinary();
    computer.machine.change_output(FIRMWARE_UPDATES, firmware);
    for is_attended in [true, false] {
        lead(
            &computer,
            &choices(&[], &[]),
            is_attended,
            |preliminaries| {
                assert_eq!(preliminaries.next_step(), told);
                // Nothing was asked: the choice to apply is still enough.
                search(&computer, preliminaries);
                assert_eq!(preliminaries.next_step(), Step::Ready);
            },
        );
        let only_session = choices(&["launcher"], &["fonts"]);
        let steps = without_answers(&computer, &only_session, is_attended);
        assert_eq!(steps, [Step::Ready]);

        let broken = without_its_module();
        broken.machine.change_output(FIRMWARE_UPDATES, firmware);
        let steps = without_answers(&broken, &choices(&[], &[]), is_attended);
        assert_eq!(steps, [Step::Ready]);
    }
}

#[test]
fn a_system_that_is_up_to_date_goes_on() {
    let [older, never] = older();
    for computer in [recent(), older, never] {
        for is_attended in [true, false] {
            assert_eq!(after_search(&computer, is_attended), [Step::Ready]);
        }
    }
}

#[test]
fn updates_come_first_unless_the_last_ones_are_recent() {
    for is_attended in [true, false] {
        for computer in older() {
            let computer = computer.checking_updates(100);
            let steps = after_search(&computer, is_attended);
            assert_eq!(steps[0], Step::UpdatesFirst);
            assert_eq!(steps.last(), Some(&Step::Stopped));
        }
        let computer = recent().checking_updates(100);
        let steps = after_search(&computer, is_attended);
        assert_eq!(steps, [Step::UpdatesCanWait, Step::Ready]);
    }
}

/// What an update of the system left out, as its file says it.
const HELD: &str = "for akmod-nvidia\nkernel 7.4.0 not-built 7.4.0\npackage kernel-core 7.4.0\n";

#[test]
fn updates_that_wait_for_the_driver_are_told_and_prevent_nothing() {
    let [older, never] = older();
    for computer in [recent(), older, never] {
        computer.machine.change_file(HELD_BACK, Ok(HELD.as_bytes()));
        for (unreachable, all_answered) in [(&[][..], true), (&["terra"], false)] {
            computer.machine.change_command(CHECK_UPDATES, 101, "");
            computer
                .machine
                .print_also(CHECK_UPDATES, &unreachable.join("\n"));
            for is_attended in [true, false] {
                let steps = after_search(&computer, is_attended);
                let [
                    Step::HeldBack {
                        held,
                        all_answered: told,
                    },
                    Step::Ready,
                ] = &steps[..]
                else {
                    panic!("{steps:?}");
                };
                assert_eq!(held.packages, ["kernel-core 7.4.0"]);
                assert_eq!(*told, all_answered);
            }
        }
    }
}

/// Each way not to know, and its cause.
fn without_an_answer(computer: FakeComputer) -> [(FakeComputer, UnknownUpdates); 3] {
    let fedora = ["fedora", "terra"];
    [
        // Even if what answers has nothing.
        (
            computer.with_unreachable_repositories(&fedora, 0),
            UnknownUpdates::Unreachable(ids(&["fedora"])),
        ),
        (
            {
                let computer = ordinary();
                let broken = "\nSome\nError: no space\n";
                computer.machine.change_command(CHECK_UPDATES, 1, broken);
                computer
            },
            UnknownUpdates::Failed("Error: no space".into()),
        ),
        (
            {
                let mut computer = ordinary();
                let slow = ErrorKind::TimedOut;
                computer.machine = computer.machine.failing_command(CHECK_UPDATES, slow);
                computer
            },
            UnknownUpdates::TimedOut,
        ),
    ]
}

#[test]
fn unknown_is_never_up_to_date() {
    for (computer, cause) in without_an_answer(ordinary()) {
        for is_attended in [true, false] {
            let steps = after_search(&computer, is_attended);
            let (cause, can_wait) = (cause.clone(), false);
            let unknown = Step::UnknownUpdates { cause, can_wait };
            assert_eq!(steps, [unknown, Step::Stopped]);
        }
        assert_nothing_changed(&computer);
    }
    let computer = recent().with_unreachable_repositories(&["updates"], 0);
    for is_attended in [true, false] {
        let steps = after_search(&computer, is_attended);
        let cause = UnknownUpdates::Unreachable(ids(&["updates"]));
        let can_wait = true;
        let unknown = Step::UnknownUpdates { cause, can_wait };
        assert_eq!(steps, [unknown, Step::Ready]);
    }
}

#[test]
fn says_what_became_of_the_last_updates_and_what_did_not_answer() {
    let failed = LastResult::Failed {
        messages: ids(&[
            ">>> Error in %pre scriptlet: app",
            "Transaction failed: Rpm transaction failed.",
        ]),
    };
    let installed = LastResult::Installed { is_recent: true };
    let ended = |start| started_since(with_ours().when_the_update_starts(start), 1);
    // An older success says nothing, and an older problem neither once all is up to date.
    for (computer, if_others_wait, if_up_to_date) in [
        (recent(), Some(&installed), Some(&installed)),
        (started_since(with_ours(), 25), None, None),
        (ended(Start::Fails), Some(&failed), None),
        (ended(Start::RunsNothing), Some(&LastResult::NotRun), None),
        (ordinary(), None, None),
    ] {
        computer.machine.change_file(HELD_BACK, Ok(HELD.as_bytes()));
        let others = "terra\nobs";
        for (code, silent, expected) in [
            (0, others, if_up_to_date),
            (101, others, if_up_to_date),
            (100, others, if_others_wait),
            // Nobody knows.
            (0, "terra\nfedora\nobs", if_others_wait),
        ] {
            computer.machine.change_command(CHECK_UPDATES, code, "");
            computer.machine.print_also(CHECK_UPDATES, silent);
            lead(&computer, &choices(&[], &[]), true, |preliminaries| {
                let (last, unreachable) = search(&computer, preliminaries);
                assert_eq!(last.as_ref().map(|last| &last.result), expected);
                assert_eq!(unreachable, ["terra", "obs"]);
            });
        }
    }
}

#[test]
fn an_unknown_state_can_be_tried_again_by_someone() {
    let computer = started_since(with_ours().when_the_update_starts(Start::Fails), 1);
    let all = choices(&[], &[]);
    lead(&computer, &all, true, |preliminaries| {
        for is_first in [true, false] {
            computer.machine.change_command(CHECK_UPDATES, 1, "");
            let (last, _) = search(&computer, preliminaries);
            // The user knows it already.
            assert_eq!(last.is_some(), is_first);
            let step = preliminaries.next_step();
            assert!(matches!(
                step,
                Step::UnknownUpdates {
                    can_wait: false,
                    ..
                }
            ));
            preliminaries.search_again();
        }
        computer.machine.change_command(CHECK_UPDATES, 100, "");
        search(&computer, preliminaries);
        assert_eq!(preliminaries.next_step(), Step::UpdatesFirst);
        // Only an unknown state can be tried again.
        preliminaries.search_again();
        let step = preliminaries.next_step();
        assert!(matches!(step, Step::CalculateNeeds { .. }), "{step:?}");
    });
    computer.machine.change_command(CHECK_UPDATES, 1, "");
    lead(&computer, &all, true, |preliminaries| {
        search(&computer, preliminaries);
        preliminaries.next_step();
        preliminaries.search_again();
        computer.machine.change_command(CHECK_UPDATES, 0, "");
        search(&computer, preliminaries);
        assert_eq!(preliminaries.next_step(), final_agreement(&["fonts"]));
    });
    computer.machine.change_command(CHECK_UPDATES, 1, "");
    lead(&computer, &all, false, |preliminaries| {
        search(&computer, preliminaries);
        preliminaries.next_step();
        preliminaries.search_again();
        assert_eq!(preliminaries.next_step(), Step::Stopped);
    });
}

/// The user goes back to the choices, then chooses "Apply" again.
#[test]
fn each_attempt_has_its_own_search() {
    let computer = ordinary();
    let all = choices(&[], &[]);
    let earlier = lead(&computer, &all, true, |preliminaries| {
        let mut search = search_to_run(preliminaries);
        search.run(&computer.machine);
        search
    });
    assert_nothing_changed(&computer);
    let computer = computer.checking_updates(100);
    lead(&computer, &all, true, |preliminaries| {
        let mut search = search_to_run(preliminaries);
        // That one ends at last, and this one has not been run yet.
        preliminaries.searched(earlier.clone());
        preliminaries.searched(search.clone());
        search.run(&computer.machine);
        preliminaries.searched(search);
        preliminaries.next_step();
        assert_eq!(preliminaries.next_step(), Step::UpdatesFirst);
    });
    lead(&computer, &all, true, |preliminaries| {
        search_to_run(preliminaries);
        preliminaries.searched(earlier);
        assert_eq!(preliminaries.next_step(), Step::Stopped);
    });
}

#[test]
fn a_window_runs_the_search_apart_and_can_abandon_it() {
    // Every step too, as some take seconds.
    fn can_move_to_a_thread<T: Send>() {}
    can_move_to_a_thread::<Preliminaries>();
    let computer = ordinary();
    let machine = &computer.machine;
    let all = choices(&[], &[]);
    thread::scope(|scope| {
        let abandoned = lead(&computer, &all, true, search_to_run);
        let mut running = abandoned.clone();
        scope.spawn(move || running.run(machine));
        lead(&computer, &all, true, |preliminaries| {
            let mut search = search_to_run(preliminaries);
            let run = move || {
                search.run(machine);
                search
            };
            let found = scope.spawn(run).join().unwrap();
            preliminaries.searched(found);
            assert!(matches!(preliminaries.next_step(), Step::Searched { .. }));
            assert_eq!(preliminaries.next_step(), Step::Ready);
        });
    });
    assert_nothing_changed(&computer);
}

/// The preliminary update would replace it. Without one, it comes first.
#[test]
fn an_update_of_gnome_software_comes_before_an_application_without_ours() {
    let all = choices(&[], &[]);
    let software = ScheduledUpdate::OfOther(Scheduled::Updates);
    // Up to date, then with updates that can wait, then without an answer.
    for (computer, code) in [(ordinary(), 0), (recent(), 100), (recent(), 1)] {
        let computer = computer.with_an_update_of(Other::Software);
        let computer = computer.checking_updates(code);
        lead(&computer, &all, true, |preliminaries| {
            search(&computer, preliminaries);
            assert_comes_first(&computer, preliminaries, software);
        });
        assert!(computer.has_an_update_of(Other::Software));
    }
    for (code, next) in [(100, true), (1, false)] {
        let computer = ordinary().with_an_update_of(Other::Software);
        let steps = after_search(&computer.checking_updates(code), true);
        assert_eq!(steps.last(), Some(&Step::Stopped));
        assert_eq!(steps[0] == Step::UpdatesFirst, next);
        assert_eq!(matches!(steps[0], Step::UnknownUpdates { .. }), !next);
    }
}

#[test]
fn an_update_scheduled_during_the_search_comes_first() {
    let computer = ordinary().with_an_update_before_the_answer_of(Other::Discover);
    lead(&computer, &choices(&[], &[]), true, |preliminaries| {
        let mut search = search_to_run(preliminaries);
        computer.wait_for_an_answer();
        search.run(&computer.machine);
        preliminaries.searched(search);
        preliminaries.next_step();
        let discover = ScheduledUpdate::OfOther(Scheduled::PackageKit);
        assert_comes_first(&computer, preliminaries, discover);
    });
}

const CHANGED: [&str; 2] = ["glibc", "kernel-core"];

/// Up to date, but not restarted since. The repositories have nothing, or only what waits for the
/// driver.
fn not_restarted() -> [FakeComputer; 2] {
    [0, 101].map(|code| {
        let computer = ordinary().having_changed_since_the_start(&["kernel-core", "glibc"]);
        computer.machine.change_file(HELD_BACK, Ok(HELD.as_bytes()));
        computer.checking_updates(code)
    })
}

fn changed(is_restart_advised: bool) -> Step {
    Step::ChangedPackages {
        names: ids(&CHANGED),
        is_restart_advised,
    }
}

/// What follows the search, once the system is known to be up to date.
fn up_to_date(computer: &FakeComputer, preliminaries: &mut Preliminaries) -> Step {
    search(computer, preliminaries);
    match preliminaries.next_step() {
        Step::HeldBack { .. } => preliminaries.next_step(),
        step => step,
    }
}

const RESTART: Answers = Answers {
    code_is_noted: false,
    is_in_front: false,
    restart: true,
    uninstall: false,
};

/// The restart for packages that changed, to which the user agrees: an ordinary one, which installs
/// nothing. The plan for these choices needs root, and its catalogue is installed.
pub fn ordinary_restart(computer: &FakeComputer, choices: &Choices) -> RestartRequest {
    let names = "kernel-core";
    computer.machine.change_output(CHANGED_SINCE_START, names);
    lead(computer, choices, true, |preliminaries| {
        let step = up_to_date(computer, preliminaries);
        assert!(matches!(step, Step::ChangedPackages { .. }), "{step:?}");
        preliminaries.answer(RESTART);
        match preliminaries.next_step() {
            Step::AgreedRestart(request) => request,
            other => panic!("{other:?}"),
        }
    })
}

#[test]
fn a_restart_is_advised_once_packages_have_changed_and_choices_are_saved_after_the_yes() {
    let launcher = choices(&["launcher"], &[]);
    for computer in not_restarted() {
        lead(&computer, &launcher, true, |preliminaries| {
            assert_eq!(up_to_date(&computer, preliminaries), changed(true));
            assert_nothing_changed(&computer);
            preliminaries.answer(RESTART);
            assert_nothing_changed(&computer);

            let Step::AgreedRestart(request) = preliminaries.next_step() else {
                panic!("no restart");
            };
            assert!(matches!(
                request.reason,
                Some(RestartReason::ChangedPackages { .. })
            ));
            assert_eq!(request.during, During::Nothing);
            let remaining = ids(&["fonts", "launcher"]);
            assert_eq!(request.choices, ChoicesOutcome::Saved { remaining });
            let kept = saved(&computer).unwrap();
            assert_eq!(
                (kept.awaited, kept.choices),
                (Awaited::Restart, launcher.clone())
            );
            assert_eq!(preliminaries.next_step(), Step::Stopped);
            assert_eq!(computer.asked_to_restart(), [""; 0]);
            request.send(&computer).unwrap();
            assert_eq!(computer.restarts(), [Restart::Normal]);
        });
    }
}

#[test]
fn without_a_yes_the_application_goes_on() {
    for computer in not_restarted() {
        for (is_attended, answers) in [
            (true, None),
            (true, Some(Answers::default())),
            // Nobody gave it.
            (false, Some(RESTART)),
            (false, None),
        ] {
            lead(
                &computer,
                &choices(&[], &[]),
                is_attended,
                |preliminaries| {
                    assert_eq!(up_to_date(&computer, preliminaries), changed(true));
                    if let Some(answers) = answers {
                        preliminaries.answer(answers);
                    }
                    assert_eq!(preliminaries.next_step(), final_agreement(&["fonts"]));
                },
            );
            assert_nothing_changed(&computer);
        }
    }
}

#[test]
fn nothing_is_advised_before_other_updates_nor_if_a_restart_is_already_expected() {
    let names = ["kernel-core"];
    for code in [100, 1] {
        let computer = recent().having_changed_since_the_start(&names);
        let steps = after_search(&computer.checking_updates(code), true);
        assert!(
            matches!(
                steps[..],
                [
                    Step::UpdatesCanWait | Step::UnknownUpdates { .. },
                    Step::Ready
                ]
            ),
            "{steps:?}"
        );
    }
    // The plan already recalls it.
    let computer = unfinished::computer(FakeMachine::fedora("45", "GNOME"));
    crate::end::end(&computer, &choices(&[], &["kernel", "driver"]));
    let computer = computer.having_changed_since_the_start(&names);
    assert_eq!(after_search(&computer, true), [Step::Ready]);
}

fn build_in_progress(
    computer: &FakeComputer,
    preliminaries: &mut Preliminaries,
) -> BuildInProgress {
    match up_to_date(computer, preliminaries) {
        Step::Build {
            build: BuildBeforeRestart::InProgress(build),
            restart: UpdateRestart::ChangedPackages,
        } => build,
        other => panic!("{other:?}"),
    }
}

const KERNEL: &str = "7.4.0-300.fc45.x86_64";

#[test]
fn no_restart_is_advised_before_the_end_of_a_build() {
    let all = choices(&[], &[]);
    // The service also succeeds without having built anything: a new plan may repair the driver then.
    for (is_endless, is_built, next) in [
        (false, true, changed(true)),
        (false, false, Step::Stopped),
        (true, false, Step::Stopped),
    ] {
        for computer in not_restarted() {
            let end = if is_endless {
                Build::NeverEnds
            } else {
                Build::Succeeds
            };
            let computer = computer.building_a_driver(end);
            let computer = computer.without_module_for(&[KERNEL]);
            lead(&computer, &all, true, |preliminaries| {
                let mut build = build_in_progress(&computer, preliminaries);
                if is_built {
                    computer.machine.change_output(WITHOUT_MODULE, "");
                }
                while build.wait(&computer.machine).is_none() {}
                preliminaries.waited(build);
                assert_eq!(preliminaries.next_step(), next);
            });
            assert_nothing_changed(&computer);
        }
    }
    for computer in not_restarted() {
        let computer = computer.building_a_driver(Build::Succeeds);
        // Not waited for.
        lead(&computer, &all, true, |preliminaries| {
            build_in_progress(&computer, preliminaries);
            assert_eq!(preliminaries.next_step(), Step::Stopped);
        });
        // Without anyone to wait, the application goes on.
        lead(&computer, &all, false, |preliminaries| {
            let build = build_in_progress(&computer, preliminaries);
            preliminaries.waited(build);
            assert_eq!(preliminaries.next_step(), changed(false));
            assert_eq!(preliminaries.next_step(), final_agreement(&["fonts"]));
        });
    }
}

#[test]
fn after_an_earlier_failed_build_the_plan_goes_on_without_a_restart() {
    for computer in not_restarted() {
        let computer = computer
            .having_failed_to_build_for(&[KERNEL])
            .without_module_for(&[KERNEL]);
        for is_attended in [true, false] {
            lead(
                &computer,
                &choices(&[], &[]),
                is_attended,
                |preliminaries| {
                    let failed = FailedBuild {
                        kernels: ids(&[KERNEL]),
                        next: AfterFailedBuild::WithoutRestart,
                    };
                    let told = Step::Build {
                        build: BuildBeforeRestart::Failed(failed),
                        restart: UpdateRestart::ChangedPackages,
                    };
                    assert_eq!(up_to_date(&computer, preliminaries), told);
                    assert_eq!(preliminaries.next_step(), changed(false));
                    // No answer allows it.
                    preliminaries.answer(RESTART);
                    assert_eq!(preliminaries.next_step(), Step::Ready);
                },
            );
            assert_nothing_changed(&computer);
        }
    }
}
