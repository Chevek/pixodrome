//! The system updates that come before an application, as a window installs them: what is asked
//! before anything is downloaded, what they take, and the restart once they are scheduled.

use std::sync::mpsc::{Receiver, Sender, channel};
use std::{fs, thread};

use pixodrome_application::flow::{
    AfterFailedBuild, Answers, Awaited, BuildBeforeRestart, ChoicesOutcome, CodeAdvice,
    CodeBeforeUpdates, During, FailedBuild, NeedsInProgress, Preliminaries,
    PreliminaryStep as Step, RestartReason, RestartRequest, UnfinishedBeforeUpdates,
    UpdateAgreement, UpdatePreparation, UpdateRestart,
};
use pixodrome_application::session::{Ending, Restart};
use pixodrome_application::transaction::Removed;
use pixodrome_application::update::conditions::{Shortage, UpdateNeeds};
use pixodrome_application::update::flatpaks::{Installation, UserFlatpaks};
use pixodrome_application::update::session::{Interface, UpdateEnding};
use pixodrome_application::{Event, UpdateOutcome};
use pixodrome_engine::Choices;

use crate::authorisation::final_agreement;
use crate::before_updates::{make_uncertain, noted};
use crate::fake_computer::fake_machine::FakeMachine;
use crate::fake_computer::{Build, Execution, FakeComputer, Other};
use crate::preliminaries::{KERNEL, assert_nothing_changed, lead, lead_with, ordinary};
use crate::remote::by_ssh;
use crate::search::search;
use crate::support::{choices, ids, saved};
use crate::{code, unfinished};

const MIB: u64 = 1024 * 1024;

fn updates() -> Execution {
    Execution::succeeds().transaction(&["U app 2-1", "O app 1-1"])
}

/// System updates wait.
fn waiting() -> FakeComputer {
    ordinary().with_updates(updates())
}

/// What comes once the user knows that the updates come first.
fn after_updates_first(computer: &FakeComputer, preliminaries: &mut Preliminaries) -> Step {
    search(computer, preliminaries);
    assert_eq!(preliminaries.next_step(), Step::UpdatesFirst);
    preliminaries.next_step()
}

fn needs_to_run(step: Step) -> NeedsInProgress {
    match step {
        Step::CalculateNeeds { needs, .. } => needs,
        other => panic!("{other:?}"),
    }
}

/// Runs the calculation of this step, and gives the next one.
fn calculate(computer: &FakeComputer, preliminaries: &mut Preliminaries, step: Step) -> Step {
    let mut needs = needs_to_run(step);
    needs.run(&computer.machine);
    preliminaries.calculated(needs);
    preliminaries.next_step()
}

/// Until the updates are proposed, without anything to ask before.
fn proposed(computer: &FakeComputer, preliminaries: &mut Preliminaries) -> Step {
    let step = after_updates_first(computer, preliminaries);
    calculate(computer, preliminaries, step)
}

const INSTALL: UpdateAgreement = UpdateAgreement {
    install: true,
    on_metered: false,
};

/// Until the user has agreed to prepare them.
fn to_prepare(computer: &FakeComputer, preliminaries: &mut Preliminaries) -> UpdatePreparation {
    let step = proposed(computer, preliminaries);
    assert!(matches!(step, Step::ProposedUpdates { .. }), "{step:?}");
    preliminaries.agree(INSTALL);
    match preliminaries.next_step() {
        Step::PrepareUpdates { preparation, .. } => preparation,
        other => panic!("{other:?}"),
    }
}

/// A window that answers this to the last question.
struct Window {
    agrees: bool,
}

impl Interface for Window {
    fn tell(&mut self, _: &Event) {}

    fn agrees(&mut self, _: &[Removed]) -> bool {
        self.agrees
    }
}

fn run(computer: &FakeComputer, preparation: &mut UpdatePreparation, agrees: bool) -> UpdateEnding {
    let flatpaks = UserFlatpaks {
        machine: &computer.machine,
        executor: computer,
    };
    preparation.run(computer, None, &flatpaks, &mut Window { agrees })
}

fn agreed_restart(step: Step) -> RestartRequest {
    match step {
        Step::AgreedRestart(request) => request,
        other => panic!("{other:?}"),
    }
}

/// The restart for updates that were just prepared, to which the user has agreed. The plan for
/// these choices needs root, and its catalogue is installed.
pub fn prepared_restart(computer: &FakeComputer, choices: &Choices) -> RestartRequest {
    computer.publish_updates(updates());
    lead(computer, choices, true, |preliminaries| {
        let mut preparation = to_prepare(computer, preliminaries);
        run(computer, &mut preparation, true);
        preliminaries.prepared(preparation);
        agreed_restart(preliminaries.next_step())
    })
}

/// Nothing was even downloaded.
fn assert_untouched(computer: &FakeComputer) {
    assert_nothing_changed(computer);
    assert_eq!(computer.executed_in_session(), [""; 0]);
    assert!(!computer.has_a_prepared_update());
}

#[test]
fn tells_what_the_updates_take_before_the_agreement() {
    let fits = [(600, 9000, "/dev/sda3", "/")];
    let flatpaks = |installation| {
        let computer = waiting().needing(600, &fits);
        computer.with_flatpaks(installation, Execution::succeeds())
    };
    let size = Some(600 * MIB);
    for (computer, download, updates_flatpaks, is_metered) in [
        (waiting().needing(600, &fits), size, false, false),
        (waiting().needing(0, &[]), Some(0), false, false),
        (waiting().without_known_needs(), None, false, false),
        (flatpaks(Installation::User), size, true, false),
        (flatpaks(Installation::System), size, true, false),
        (waiting().metered(Some(1)), Some(100 * MIB), false, true),
        (waiting().metered(None), Some(100 * MIB), false, false),
    ] {
        lead(&computer, &choices(&[], &[]), true, |preliminaries| {
            let told = Step::ProposedUpdates {
                download,
                updates_flatpaks,
                is_metered,
            };
            assert_eq!(proposed(&computer, preliminaries), told);
            // No answer is a no.
            assert_eq!(preliminaries.next_step(), Step::Stopped);
            assert!(!preliminaries.may_have_changed_flatpaks());
        });
        assert_untouched(&computer);
    }
}

#[test]
fn tells_which_downloaded_fedora_the_updates_replace() {
    for (computer, expected) in [
        (waiting(), None),
        (waiting().with_a_downloaded_fedora(), Some("45".to_owned())),
    ] {
        lead(
            &computer,
            &choices(&[], &[]),
            true,
            |preliminaries| match after_updates_first(&computer, preliminaries) {
                Step::CalculateNeeds {
                    replaced_fedora, ..
                } => assert_eq!(replaced_fedora, expected),
                other => panic!("{other:?}"),
            },
        );
    }
}

#[test]
fn without_enough_space_nothing_can_be_downloaded() {
    let places = [(600, 500, "/dev/sda3", "/"), (40, 90, "/dev/sda2", "/boot")];
    let computer = waiting().needing(600, &places);
    lead(&computer, &choices(&[], &[]), true, |preliminaries| {
        let needs = UpdateNeeds {
            download: 600 * MIB,
            shortages: vec![Shortage {
                mount: "/".into(),
                needed: 600 * MIB,
                free: 500 * MIB,
            }],
        };
        let step = proposed(&computer, preliminaries);
        assert_eq!(step, Step::NotEnoughSpace(needs));
        // No answer allows it.
        preliminaries.agree(INSTALL);
        assert_eq!(preliminaries.next_step(), Step::Stopped);
    });
    assert_untouched(&computer);
}

#[test]
fn a_metered_connection_needs_a_second_agreement() {
    for (metered, install, on_metered, is_enough) in [
        (4, true, false, true),
        (4, false, true, false),
        (1, true, false, false),
        (1, false, true, false),
        (1, true, true, true),
        (3, true, false, false),
    ] {
        let computer = waiting().metered(Some(metered));
        lead(&computer, &choices(&[], &[]), true, |preliminaries| {
            proposed(&computer, preliminaries);
            preliminaries.agree(UpdateAgreement {
                install,
                on_metered,
            });
            let step = preliminaries.next_step();
            let is_given = matches!(step, Step::PrepareUpdates { .. });
            assert_eq!(is_given, is_enough, "{step:?}");
            assert_eq!(step == Step::Stopped, !is_enough);
        });
        assert_untouched(&computer);
    }
}

#[test]
fn without_anyone_to_agree_nothing_is_proposed() {
    let computer = waiting();
    lead(&computer, &choices(&[], &[]), false, |preliminaries| {
        let step = after_updates_first(&computer, preliminaries);
        assert_eq!(step, Step::Stopped);
    });
    assert_untouched(&computer);
}

/// The user goes back to the choices, then chooses "Apply" again.
#[test]
fn what_an_earlier_attempt_gave_leads_nowhere() {
    let computer = waiting();
    let all = choices(&[], &[]);
    let earlier = lead(&computer, &all, true, |preliminaries| {
        let mut needs = needs_to_run(after_updates_first(&computer, preliminaries));
        needs.run(&computer.machine);
        needs
    });
    lead(&computer, &all, true, |preliminaries| {
        let needs = needs_to_run(after_updates_first(&computer, preliminaries));
        // Neither that one, nor this one if it has not been run.
        preliminaries.calculated(earlier);
        preliminaries.calculated(needs);
        assert_eq!(preliminaries.next_step(), Step::Stopped);
    });
    let earlier = lead(&computer, &all, true, |preliminaries| {
        to_prepare(&computer, preliminaries)
    });
    assert_untouched(&computer);
    lead(&computer, &all, true, |preliminaries| {
        let preparation = to_prepare(&computer, preliminaries);
        let mut earlier = earlier;
        run(&computer, &mut earlier, true);
        preliminaries.prepared(earlier);
        preliminaries.prepared(preparation);
        assert_eq!(preliminaries.next_step(), Step::Stopped);
    });
    assert_eq!(saved(&computer), None);
    assert_eq!(computer.asked_to_restart(), [""; 0]);
}

#[test]
fn the_restart_is_given_and_the_choices_saved_only_once_the_updates_are_scheduled() {
    let computer = waiting();
    let (given, later) = (choices(&["launcher"], &[]), ids(&["key"]));
    lead_with(&computer, &given, true, Some(&later), |preliminaries| {
        let mut preparation = to_prepare(&computer, preliminaries);
        let ending = run(&computer, &mut preparation, true);
        assert!(
            matches!(&ending, UpdateEnding::Finished(report) if report.outcome == UpdateOutcome::Armed)
        );
        assert_eq!(saved(&computer), None);
        preliminaries.prepared(preparation);
        assert_eq!(saved(&computer), None);

        let request = agreed_restart(preliminaries.next_step());
        assert!(matches!(
            request.reason,
            Some(RestartReason::PreparedUpdates { .. })
        ));
        let can_be_cancelled = true;
        assert_eq!(request.during, During::InstallsUpdates { can_be_cancelled });
        let remaining = ids(&["fonts", "launcher", "key"]);
        assert_eq!(request.choices, ChoicesOutcome::Saved { remaining });
        let kept = saved(&computer).unwrap();
        assert_eq!(
            (kept.awaited, kept.choices),
            (Awaited::OfflineUpdate, given.clone())
        );

        assert_eq!(preliminaries.next_step(), Step::Stopped);
        assert_eq!(computer.asked_to_restart(), [""; 0]);
        request.send(&computer).unwrap();
        assert_eq!(computer.restarts(), [Restart::Normal]);
        assert!(computer.has_installed_the_updates());
    });
}

/// Something may be scheduled, but nobody told the preliminaries.
#[test]
fn a_preparation_that_is_not_given_back_leads_nowhere() {
    let computer = waiting();
    lead(&computer, &choices(&[], &[]), true, |preliminaries| {
        let mut preparation = to_prepare(&computer, preliminaries);
        run(&computer, &mut preparation, true);
        assert_eq!(preliminaries.next_step(), Step::Stopped);
        // Nobody knows.
        assert!(preliminaries.may_have_changed_flatpaks());
    });
    assert_eq!(saved(&computer), None);
}

#[test]
fn with_nothing_to_install_after_all_the_preliminaries_go_on() {
    let computer = ordinary().with_updates(Execution::succeeds().transaction(&[]));
    lead(&computer, &choices(&[], &[]), true, |preliminaries| {
        let mut preparation = to_prepare(&computer, preliminaries);
        run(&computer, &mut preparation, true);
        preliminaries.prepared(preparation);
        // The user has answered since the choice to apply.
        assert_eq!(preliminaries.next_step(), final_agreement(&["fonts"]));
        assert!(!preliminaries.may_have_changed_flatpaks());
    });
    assert_eq!(saved(&computer), None);
}

#[test]
fn updates_that_are_not_scheduled_stop_there() {
    let failing = || ordinary().with_updates(Execution::fails(1));
    type Expected = fn(&UpdateEnding) -> bool;
    let cases: [(FakeComputer, bool, Expected); 5] = [
        (
            waiting(),
            false,
            |ending| matches!(ending, UpdateEnding::Finished(report) if report.outcome == UpdateOutcome::Cancelled),
        ),
        (
            failing(),
            true,
            |ending| matches!(ending, UpdateEnding::Finished(report) if matches!(report.outcome, UpdateOutcome::Failed { .. })),
        ),
        // That of a newer helper: nobody knows what it means.
        (
            waiting().writing_instead(r#""code":"armed""#, r#""code":"later""#),
            true,
            |ending| matches!(ending, UpdateEnding::Finished(report) if matches!(report.outcome, UpdateOutcome::Other(_))),
        ),
        (waiting().not_authorised(126), true, |ending| {
            matches!(ending, UpdateEnding::WithoutReport(Ending::Dismissed))
        }),
        (waiting().killed_after(2), true, |ending| {
            matches!(ending, UpdateEnding::WithoutReport(Ending::Interrupted))
        }),
    ];
    for (computer, agrees, expected) in cases {
        lead(&computer, &choices(&[], &[]), true, |preliminaries| {
            let mut preparation = to_prepare(&computer, preliminaries);
            let ending = run(&computer, &mut preparation, agrees);
            assert!(expected(&ending), "{ending:?}");
            preliminaries.prepared(preparation);
            assert_eq!(preliminaries.next_step(), Step::Stopped);
            assert!(!preliminaries.may_have_changed_flatpaks());
        });
        assert_eq!(saved(&computer), None);
        assert_eq!(computer.asked_to_restart(), [""; 0]);
    }
}

#[test]
fn says_that_flatpaks_may_have_changed_even_if_nothing_else_did() {
    let nothing = || ordinary().with_updates(Execution::succeeds().transaction(&[]));
    let user = Installation::User;
    for (computer, next) in [
        // Those of the user come before the password.
        (
            waiting()
                .not_authorised(126)
                .with_flatpaks(user.clone(), Execution::succeeds()),
            Step::Stopped,
        ),
        (
            waiting()
                .not_authorised(126)
                .with_flatpaks(user, Execution::fails(1)),
            Step::Stopped,
        ),
        (
            nothing().with_flatpaks(Installation::System, Execution::succeeds()),
            final_agreement(&["fonts"]),
        ),
    ] {
        lead(&computer, &choices(&[], &[]), true, |preliminaries| {
            let mut preparation = to_prepare(&computer, preliminaries);
            assert!(!preparation.may_have_changed_flatpaks());
            run(&computer, &mut preparation, true);
            assert!(preparation.may_have_changed_flatpaks());
            preliminaries.prepared(preparation);
            assert_eq!(preliminaries.next_step(), next);
            assert!(preliminaries.may_have_changed_flatpaks());
            if next != Step::Stopped {
                preliminaries.accept(ids(&["fonts"]));
                let authorisation = preliminaries.authorise().ok().unwrap();
                assert!(authorisation.may_have_changed_flatpaks());
            }
        });
    }
}

/// The preparation runs in a thread, and the window answers from its own.
#[test]
fn a_window_still_answers_during_the_preparation() {
    struct Distant {
        asks: Sender<()>,
        answers: Receiver<bool>,
    }
    impl Interface for Distant {
        fn tell(&mut self, _: &Event) {}

        fn agrees(&mut self, _: &[Removed]) -> bool {
            self.asks.send(()).unwrap();
            self.answers.recv().unwrap()
        }
    }
    let computer = waiting();
    lead(&computer, &choices(&[], &[]), true, |preliminaries| {
        let mut preparation = to_prepare(&computer, preliminaries);
        let ((asks, asked), (answer, answers)) = (channel(), channel());
        let computer = &computer;
        let preparation = thread::scope(|scope| {
            let running = scope.spawn(move || {
                let flatpaks = UserFlatpaks {
                    machine: &computer.machine,
                    executor: computer,
                };
                let mut window = Distant { asks, answers };
                preparation.run(computer, None, &flatpaks, &mut window);
                preparation
            });
            asked.recv().unwrap();
            assert!(!running.is_finished());
            answer.send(true).unwrap();
            running.join().unwrap()
        });
        preliminaries.prepared(preparation);
        agreed_restart(preliminaries.next_step());
    });
}

/// A request of an earlier application waits for the MOK screen, and system updates wait too.
fn with_a_code(computer: FakeComputer) -> FakeComputer {
    crate::end::end(&computer, &choices(&[], &[]));
    if saved(&computer).is_some() {
        fs::remove_file(computer.saved_choices()).unwrap();
    }
    // Root has something to do.
    computer.machine.change_command("check settings", 1, "");
    computer.with_updates(updates())
}

fn code_to_have(computer: &FakeComputer, preliminaries: &mut Preliminaries) -> CodeBeforeUpdates {
    match after_updates_first(computer, preliminaries) {
        Step::CodeBeforeUpdates(code) => code,
        other => panic!("{other:?}"),
    }
}

#[test]
fn the_code_then_the_presence_are_asked_for_before_any_download() {
    let here = with_a_code(code::computer("GNOME"));
    let remote = with_a_code(by_ssh(code::computer("GNOME")));
    let (all, without_key) = (choices(&[], &[]), choices(&[], &["key"]));
    for (computer, is_remote) in [(&here, false), (&remote, true)] {
        let executed = computer.executed();
        for (given, gives_another) in [(&all, true), (&without_key, false)] {
            for (code_is_noted, is_in_front) in
                [(false, false), (false, true), (true, false), (true, true)]
            {
                lead(computer, given, true, |preliminaries| {
                    let code = code_to_have(computer, preliminaries);
                    assert!(matches!(code.advice, CodeAdvice::Find { .. }));
                    assert_eq!(code.needs_presence, is_remote);
                    preliminaries.answer(Answers {
                        is_in_front,
                        ..noted(code_is_noted)
                    });
                    let step = preliminaries.next_step();
                    if !code_is_noted {
                        // This plan comes first if it gives another.
                        let step = if gives_another && is_remote {
                            assert_eq!(step, Step::MokScreenOnSite);
                            preliminaries.next_step()
                        } else {
                            step
                        };
                        let next = if gives_another {
                            final_agreement(&["key", "settings"])
                        } else {
                            Step::Stopped
                        };
                        assert_eq!(step, next);
                    } else if is_remote && !is_in_front {
                        assert_eq!(step, Step::Stopped);
                    } else {
                        calculate(computer, preliminaries, step);
                        preliminaries.agree(INSTALL);
                        let step = preliminaries.next_step();
                        let Step::PrepareUpdates { needs_presence, .. } = step else {
                            panic!("{step:?}");
                        };
                        assert_eq!(needs_presence, is_remote);
                    }
                });
            }
            // Without an answer, not even this plan comes next.
            lead(computer, given, true, |preliminaries| {
                code_to_have(computer, preliminaries);
                assert_eq!(preliminaries.next_step(), Step::Stopped);
            });
            // Without anyone, only to know.
            lead(computer, given, false, |preliminaries| {
                let code = code_to_have(computer, preliminaries);
                assert_eq!(code.needs_presence, is_remote);
                preliminaries.answer(crate::end::YES);
                assert_eq!(preliminaries.next_step(), Step::Stopped);
            });
        }
        assert_eq!(computer.executed(), executed);
        assert_eq!(saved(computer), None);
        assert_eq!(computer.asked_to_restart(), [""; 0]);
    }
}

#[test]
fn a_code_that_nobody_can_have_is_not_waited_for() {
    let computer = with_a_code(code::computer("GNOME"));
    make_uncertain(&computer);
    for (given, next) in [
        (choices(&[], &[]), final_agreement(&["key", "settings"])),
        (choices(&[], &["key"]), Step::Stopped),
    ] {
        lead(&computer, &given, true, |preliminaries| {
            let code = code_to_have(&computer, preliminaries);
            assert_eq!(code.advice, CodeAdvice::AskAgain { is_earlier: true });
            // Nothing is asked.
            assert_eq!(preliminaries.next_step(), next);
        });
    }
}

/// The preliminary update would replace that of GNOME Software, but root refuses this plan.
#[test]
fn a_scheduled_update_prevents_this_plan_from_coming_first() {
    let computer = with_a_code(code::computer("GNOME")).with_an_update_of(Other::Software);
    lead(&computer, &choices(&[], &[]), true, |preliminaries| {
        code_to_have(&computer, preliminaries);
        preliminaries.answer(noted(false));
        assert_eq!(preliminaries.next_step(), Step::Stopped);
    });
    assert!(computer.has_an_update_of(Other::Software));
}

/// Nothing is asked about the build nor about the code before.
#[test]
fn what_an_earlier_application_left_unfinished_comes_before_the_updates() {
    let machine = FakeMachine::fedora("45", "GNOME").secure_boot(true, None);
    let computer = unfinished::computer(machine);
    crate::end::end(&computer, &choices(&[], &[]));
    let computer = computer
        .building_a_driver(Build::NeverEnds)
        .with_updates(updates());
    let both = || ids(&["kernel", "driver"]);
    let first = UnfinishedBeforeUpdates::ApplyFirst { ids: both() };
    let not_again = UnfinishedBeforeUpdates::NotAppliedAgain {
        ids: ids(&["driver"]),
    };
    for (refused, is_attended, unfinished, next) in [
        (
            &[][..],
            true,
            &first,
            final_agreement(&["kernel", "driver", "key"]),
        ),
        // Nobody accepts that order.
        (&[], false, &first, Step::Stopped),
        (&["driver"], true, &not_again, Step::Stopped),
        (&["driver"], false, &not_again, Step::Stopped),
    ] {
        let given = choices(&[], refused);
        lead(&computer, &given, is_attended, |preliminaries| {
            search(&computer, preliminaries);
            let told = Step::Unfinished {
                unfinished: unfinished.clone(),
                scheduled: None,
            };
            assert_eq!(preliminaries.next_step(), told);
            assert_eq!(preliminaries.next_step(), next);
            // The updates still wait, but the user has accepted that order.
            if let Step::FinalAgreement { changes } = next {
                preliminaries.accept(changes);
                let authorisation = preliminaries.authorise().ok().unwrap();
                assert!(!authorisation.may_have_changed_flatpaks());
            }
        });
    }
    let computer = computer.with_an_update_of(Other::Software);
    lead(&computer, &choices(&[], &[]), true, |preliminaries| {
        search(&computer, preliminaries);
        let step = preliminaries.next_step();
        assert!(
            matches!(
                step,
                Step::Unfinished {
                    unfinished: UnfinishedBeforeUpdates::CancelScheduled { .. },
                    ..
                }
            ),
            "{step:?}"
        );
        assert_eq!(preliminaries.next_step(), Step::Stopped);
    });
}

fn build(step: Step) -> BuildBeforeRestart {
    match step {
        Step::Build {
            build,
            restart: UpdateRestart::ToInstall,
        } => build,
        other => panic!("{other:?}"),
    }
}

#[test]
fn the_end_of_a_build_is_waited_for_before_any_download() {
    let all = choices(&[], &[]);
    for (end, goes_on) in [
        (Build::Succeeds, true),
        // The updates may build it again.
        (Build::Fails, true),
        (Build::NeverEnds, false),
    ] {
        let computer = waiting().building_a_driver(end);
        let computer = computer.without_module_for(&[KERNEL]);
        lead(&computer, &all, true, |preliminaries| {
            let step = after_updates_first(&computer, preliminaries);
            let BuildBeforeRestart::InProgress(mut build) = build(step) else {
                panic!("no build");
            };
            while build.wait(&computer.machine).is_none() {}
            preliminaries.waited(build);
            let step = preliminaries.next_step();
            assert_eq!(matches!(step, Step::CalculateNeeds { .. }), goes_on);
            assert_eq!(step == Step::Stopped, !goes_on);
        });
        // Not waited for, and without anyone.
        for is_attended in [true, false] {
            lead(&computer, &all, is_attended, |preliminaries| {
                build(after_updates_first(&computer, preliminaries));
                assert_eq!(preliminaries.next_step(), Step::Stopped);
            });
        }
        assert_untouched(&computer);
    }
}

#[test]
fn after_an_earlier_failed_build_the_updates_are_proposed_all_the_same() {
    let computer = waiting().having_failed_to_build_for(&[KERNEL]);
    let computer = computer.without_module_for(&[KERNEL]);
    lead(&computer, &choices(&[], &[]), true, |preliminaries| {
        let failed = FailedBuild {
            kernels: ids(&[KERNEL]),
            next: AfterFailedBuild::Restart,
        };
        let step = after_updates_first(&computer, preliminaries);
        assert_eq!(build(step), BuildBeforeRestart::Failed(failed));
        needs_to_run(preliminaries.next_step());
    });
}

/// The code comes after the build, as it only serves at the restart.
#[test]
fn without_anyone_the_build_then_the_code_are_told() {
    let computer = with_a_code(by_ssh(code::computer("GNOME"))).building_a_driver(Build::NeverEnds);
    lead(&computer, &choices(&[], &[]), false, |preliminaries| {
        build(after_updates_first(&computer, preliminaries));
        let step = preliminaries.next_step();
        assert!(matches!(step, Step::CodeBeforeUpdates(_)), "{step:?}");
        assert_eq!(preliminaries.next_step(), Step::Stopped);
    });
}
