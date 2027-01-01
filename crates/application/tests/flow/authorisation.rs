//! The end of the preliminaries, as a window leads them: the files, the agreement of the user, and
//! the authorisation to apply, without which nothing starts.

use pixodrome_application::flow::{
    ApplyAuthorisation, AuthorisationRefusal, FileAnswer, Preliminaries, PreliminaryStep as Step,
    ScheduledUpdate, file_questions,
};
use pixodrome_application::session::Ending;
use pixodrome_application::update::scheduled::Scheduled;
use pixodrome_application::{Event, GivenFiles, Outcome};
use pixodrome_engine::INSTALLED_CATALOGUE;

use crate::code;
use crate::fake_computer::fake_machine::FakeMachine;
use crate::fake_computer::{Execution, FakeComputer, Other};
use crate::preliminaries::{
    Apply, Click, assert_nothing_changed, lead, ordinary, with_discover, without_its_module,
};
use crate::remote::by_ssh;
use crate::search::search;
use crate::support::{choices, ids};

/// All that the plan may run succeeds.
fn computer() -> FakeComputer {
    let applied = |id| Execution::succeeds().changing(&format!("check {id}"), 0);
    ordinary()
        .when_run("install fonts", applied("fonts"))
        .when_run("install libraries", applied("libraries"))
        .when_run_in_session("install launcher", applied("launcher"))
        .when_run_in_session("install editor", applied("editor"))
}

/// What becomes of each step.
fn send(computer: &FakeComputer, authorisation: ApplyAuthorisation) -> Vec<(String, Outcome)> {
    let mut started = false;
    let ending = authorisation.send(computer, computer, None, &mut |event| {
        started |= matches!(event, Event::Started { .. });
    });
    let Ending::Finished(report) = ending else {
        panic!("{ending:?}");
    };
    assert!(started);
    let steps = report.steps.into_iter();
    steps.map(|step| (step.id, step.outcome)).collect()
}

fn applied(ids: &[&str]) -> Vec<(String, Outcome)> {
    let applied = ids.iter().map(|id| (id.to_string(), Outcome::Applied));
    applied.collect()
}

/// The search says that the system is up to date.
fn up_to_date(computer: &FakeComputer, preliminaries: &mut Preliminaries) {
    search(computer, preliminaries);
}

#[test]
fn the_choice_to_apply_is_enough_if_nothing_else_is_asked() {
    let computer = computer();
    lead(
        &computer,
        &choices(&["launcher"], &[]),
        true,
        |preliminaries| {
            up_to_date(&computer, preliminaries);
            assert_eq!(preliminaries.next_step(), Step::Ready);
            let authorisation = preliminaries.authorise().ok().unwrap();
            assert_eq!(authorisation.changes(), ["fonts", "launcher"]);
            assert_eq!(computer.executed(), [""; 0]);
            assert_eq!(
                send(&computer, authorisation),
                applied(&["fonts", "launcher"])
            );
            // It only serves once.
            assert_eq!(preliminaries.next_step(), Step::Stopped);
            assert_eq!(refusal(preliminaries), AuthorisationRefusal::NotAgreed);
        },
    );
    assert_eq!(computer.executed(), ["install fonts"]);
    assert_eq!(computer.executed_in_session(), ["install launcher"]);
}

/// The question about these changes.
pub fn final_agreement(changes: &[&str]) -> Step {
    Step::FinalAgreement {
        changes: ids(changes),
    }
}

/// Why nothing may be applied. It stays so, whatever the interface does next.
fn refusal(preliminaries: &mut Preliminaries) -> AuthorisationRefusal {
    preliminaries.authorise().err().expect("authorised")
}

#[test]
fn without_this_choice_the_whole_list_is_asked_about() {
    let computer = computer();
    let all = choices(&["launcher"], &[]);
    for click in [
        Click::None,
        // The window showed something else.
        Click::On(&["fonts"]),
        Click::On(&["fonts", "launcher", "theme"]),
        Click::On(&[]),
    ] {
        let apply = Apply {
            click,
            ..Apply::default()
        };
        // No answer is a no, and it is too late to give one after that.
        apply.lead(&computer, &all, |preliminaries| {
            up_to_date(&computer, preliminaries);
            let asked = final_agreement(&["fonts", "launcher"]);
            assert_eq!(preliminaries.next_step(), asked);
            assert_eq!(refusal(preliminaries), AuthorisationRefusal::NotAgreed);
            assert_eq!(preliminaries.next_step(), Step::Stopped);
            preliminaries.accept(ids(&["fonts", "launcher"]));
            assert_eq!(preliminaries.next_step(), Step::Stopped);
            assert_eq!(refusal(preliminaries), AuthorisationRefusal::NotAgreed);
        });
        assert_nothing_changed(&computer);
        apply.lead(&computer, &all, |preliminaries| {
            up_to_date(&computer, preliminaries);
            preliminaries.next_step();
            preliminaries.accept(ids(&["fonts", "launcher"]));
            assert_eq!(preliminaries.next_step(), Step::Ready);
            let authorisation = preliminaries.authorise().ok().unwrap();
            assert_eq!(authorisation.changes(), ["fonts", "launcher"]);
        });
    }
}

#[test]
fn an_agreement_on_another_list_authorises_nothing() {
    let computer = computer();
    for other in [&["fonts"][..], &["fonts", "launcher", "editor"], &[]] {
        let apply = Apply {
            click: Click::None,
            ..Apply::default()
        };
        apply.lead(&computer, &choices(&["launcher"], &[]), |preliminaries| {
            up_to_date(&computer, preliminaries);
            preliminaries.next_step();
            preliminaries.accept(ids(other));
            assert_eq!(preliminaries.next_step(), Step::Stopped);
            assert_eq!(refusal(preliminaries), AuthorisationRefusal::OtherList);
            // That agreement is worth nothing for anything else.
            assert_eq!(refusal(preliminaries), AuthorisationRefusal::NotAgreed);
        });
        assert_nothing_changed(&computer);
    }
}

const FILE: &str = "/home/alice/Editor.run";

/// The file of the editor is there, and is the right one.
fn with_the_file(mut computer: FakeComputer) -> FakeComputer {
    let judge = format!("/usr/libexec/pixodrome/pixodrome-downloaded-file judge '{FILE}'");
    computer.machine = std::mem::take(&mut computer.machine)
        .command(&judge, 0, "")
        .command(
            &format!("export DOWNLOADED_FILE='{FILE}'\ncheck file"),
            0,
            "",
        );
    computer
}

/// What the user gives to the questions about the files of this plan.
fn answer_files(computer: &FakeComputer, preliminaries: &Preliminaries, gives: bool) -> GivenFiles {
    let mut files = GivenFiles::for_plan(preliminaries.plan());
    for mut question in file_questions(preliminaries.plan()) {
        let answer = if gives {
            FileAnswer::File(FILE.into())
        } else {
            FileAnswer::Without
        };
        question
            .answer(&computer.machine, answer, &mut files)
            .unwrap();
    }
    files
}

fn left_out(id: &str, outcome: Outcome) -> (String, Outcome) {
    (id.to_owned(), outcome)
}

fn no_file_for(ids: &[&str]) -> Vec<(String, Outcome)> {
    let left_out_of = |id: &&str| match *id {
        "editor" => left_out(id, Outcome::FileNotGiven),
        "libraries" => left_out(
            id,
            Outcome::NotNeeded {
                left_out: crate::support::ids(&["editor"]),
            },
        ),
        _ => left_out(id, Outcome::Applied),
    };
    ids.iter().map(left_out_of).collect()
}

/// It leaves the list with what only came for it, and the choice to apply accepted another list.
#[test]
fn what_lacks_its_file_leaves_the_list_that_the_user_accepts() {
    let all = choices(&["launcher", "editor"], &[]);
    for (gives, changes) in [
        (true, &["fonts", "launcher", "libraries", "editor"][..]),
        (false, &["fonts", "launcher"]),
    ] {
        let computer = with_the_file(computer());
        lead(&computer, &all, true, |preliminaries| {
            up_to_date(&computer, preliminaries);
            assert_eq!(preliminaries.next_step(), Step::Files);
            let files = answer_files(&computer, preliminaries, gives);
            preliminaries.given(files);
            assert_eq!(preliminaries.next_step(), final_agreement(changes));
            // The list was shown: too late to change the files.
            let others = answer_files(&computer, preliminaries, !gives);
            preliminaries.given(others);
            preliminaries.accept(ids(changes));
            assert_eq!(preliminaries.next_step(), Step::Ready);
            let authorisation = preliminaries.authorise().ok().unwrap();
            assert_eq!(authorisation.changes(), changes);
            assert_nothing_changed(&computer);
            let sent = send(&computer, authorisation);
            let every = ["fonts", "launcher", "libraries", "editor"];
            let expected = if gives {
                applied(&every)
            } else {
                no_file_for(&every)
            };
            assert_eq!(sent, expected);
        });
        let given = gives.then(|| FILE.to_owned());
        let files = computer.given_files();
        assert_eq!(files.into_iter().flatten().next(), given);
    }
}

/// The updates were not looked for, because nobody was there to give a file: it cannot come after all.
#[test]
fn without_anyone_no_file_is_given() {
    let computer = with_the_file(computer());
    let editor = choices(&["editor"], &["fonts"]);
    lead(&computer, &editor, false, |preliminaries| {
        assert_eq!(preliminaries.next_step(), Step::Files);
        let files = answer_files(&computer, preliminaries, true);
        preliminaries.given(files);
        assert_eq!(preliminaries.next_step(), Step::Ready);
        let authorisation = preliminaries.authorise().ok().unwrap();
        assert_eq!(authorisation.changes(), [""; 0]);
        let sent = send(&computer, authorisation);
        assert_eq!(sent, no_file_for(&["libraries", "editor"]));
    });
    assert_nothing_changed(&computer);
}

/// Without its file, nothing is left for root nor to accept: only the report says why.
#[test]
fn nothing_is_asked_about_an_empty_list() {
    let computer = with_the_file(computer());
    let editor = choices(&["editor"], &["fonts"]);
    let apply = Apply {
        click: Click::None,
        ..Apply::default()
    };
    apply.lead(&computer, &editor, |preliminaries| {
        up_to_date(&computer, preliminaries);
        assert_eq!(preliminaries.next_step(), Step::Files);
        // Not even the question about the file has an answer.
        assert_eq!(refusal(preliminaries), AuthorisationRefusal::NotAgreed);
        assert_eq!(preliminaries.next_step(), Step::Ready);
        let authorisation = preliminaries.authorise().ok().unwrap();
        assert!(!authorisation.needs_root());
        let sent = send(&computer, authorisation);
        assert_eq!(sent, no_file_for(&["libraries", "editor"]));
    });
    assert_nothing_changed(&computer);
}

#[test]
fn nothing_is_authorised_before_the_updates_are_settled() {
    let all = choices(&[], &[]);
    let refused = AuthorisationRefusal::UpdatesNotSettled;
    let computer = computer();
    lead(&computer, &all, true, |preliminaries| {
        assert_eq!(refusal(preliminaries), refused);
        // An agreement that nobody asked for.
        preliminaries.accept(ids(&["fonts"]));
        assert_eq!(refusal(preliminaries), refused);
        // The search has not been run.
        preliminaries.next_step();
        preliminaries.accept(ids(&["fonts"]));
        assert_eq!(refusal(preliminaries), refused);
        assert_eq!(preliminaries.next_step(), Step::Stopped);
        assert_eq!(refusal(preliminaries), refused);
    });
    let waiting = computer.checking_updates(100);
    lead(&waiting, &all, true, |preliminaries| {
        search(&waiting, preliminaries);
        assert_eq!(preliminaries.next_step(), Step::UpdatesFirst);
        preliminaries.accept(ids(&["fonts"]));
        assert_eq!(refusal(preliminaries), refused);
    });
    let scheduled = with_discover();
    lead(&scheduled, &all, true, |preliminaries| {
        while preliminaries.next_step() != Step::Stopped {}
        assert_eq!(refusal(preliminaries), refused);
    });
}

const DISCOVER: ScheduledUpdate = ScheduledUpdate::OfOther(Scheduled::PackageKit);

/// The application would cancel it.
#[test]
fn an_update_that_was_scheduled_meanwhile_refuses_it() {
    let (all, without_root) = (choices(&[], &[]), choices(&["launcher"], &["fonts"]));
    for (given, is_refused) in [(all, true), (without_root, false)] {
        let computer = computer().with_an_update_before_the_answer_of(Other::Discover);
        lead(&computer, &given, true, |preliminaries| {
            if is_refused {
                up_to_date(&computer, preliminaries);
            }
            assert_eq!(preliminaries.next_step(), Step::Ready);
            computer.wait_for_an_answer();
            match preliminaries.authorise() {
                Err(refused) => {
                    assert_eq!(refused, AuthorisationRefusal::UpdateScheduled(DISCOVER));
                    assert!(is_refused);
                    // That agreement is over, whatever becomes of the update.
                    assert_eq!(refusal(preliminaries), AuthorisationRefusal::NotAgreed);
                    assert_eq!(preliminaries.next_step(), Step::Stopped);
                }
                // It only changes what belongs to the user.
                Ok(authorisation) => {
                    assert!(!is_refused && !authorisation.needs_root());
                }
            }
        });
        assert!(computer.has_an_update_of(Other::Discover));
        assert_nothing_changed(&computer);
    }
}

#[test]
fn the_repair_only_cancels_the_update_that_the_user_knows_of() {
    let repair = ids(&["performance"]);
    for (meanwhile, refused) in [
        (None, None),
        (
            Some(Other::FedoraUpgrade),
            Some(AuthorisationRefusal::UpdateScheduled(
                ScheduledUpdate::OfOther(Scheduled::FedoraUpgrade),
            )),
        ),
    ] {
        let computer = without_its_module().with_an_update_of(Other::Discover);
        let computer = match meanwhile {
            Some(other) => computer.with_an_update_before_the_answer_of(other),
            None => computer,
        };
        lead(&computer, &choices(&[], &[]), true, |preliminaries| {
            assert_eq!(preliminaries.next_step(), Step::RepairCancels(DISCOVER));
            preliminaries.next_step();
            computer.wait_for_an_answer();
            preliminaries.accept(repair.clone());
            assert_eq!(preliminaries.next_step(), Step::Ready);
            assert_eq!(preliminaries.authorise().err(), refused);
        });
    }
}

/// A key, and the software of [`ordinary`] whose file is missing, or only an update of it.
const WITH_A_KEY: &str = r#"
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
id = "libraries"
mode = "auto"
on_demand = true
title = "Libraries"
windows = "None"
summary = "Installs what the editor needs."
check = "check libraries"
commands = "install libraries"

[[modification]]
id = "editor"
mode = "optional"
default = false
requires = ["libraries"]
category = "software"
title = "Editor"
windows = "Editor"
summary = "Installs an editor."
guided = "downloaded-file"
file_page = "https://editor.example/"
file_names = ["Editor*.run"]
check_file = "check file"
check = "check editor"
check_reports_updates = true
check_in_place = "find editor"
user_commands = "install editor"
uninstall_summary = "Removes the editor."
uninstall_user_commands = "remove editor"
"#;

/// `editor` is what its check answers: 1 if it is absent, 10 if its update is there.
fn with_a_key(editor: i32) -> FakeComputer {
    let machine = FakeMachine::fedora("45", "GNOME")
        .file(INSTALLED_CATALOGUE, WITH_A_KEY)
        .secure_boot(true, None)
        .command("is key missing", 0, "")
        .command("check key", 1, "")
        .command("check request", 1, "")
        .command("check libraries", 1, "")
        .command("check editor", editor, "")
        .command("find editor", i32::from(editor == 1), "");
    FakeComputer::new(machine)
}

#[test]
fn from_afar_the_screen_that_waits_is_told_between_the_files_and_the_agreement() {
    let computer = by_ssh(with_a_key(1));
    let editor = choices(&["editor"], &[]);
    for is_attended in [true, false] {
        lead(&computer, &editor, is_attended, |preliminaries| {
            search(&computer, preliminaries);
            assert_eq!(preliminaries.next_step(), Step::Files);
            assert_eq!(preliminaries.next_step(), Step::MokScreenOnSite);
            assert_eq!(refusal(preliminaries), AuthorisationRefusal::NotAgreed);
            assert_eq!(preliminaries.next_step(), final_agreement(&["key"]));
            // Without anyone there, the user may have accepted in advance.
            preliminaries.accept(ids(&["key"]));
            assert_eq!(preliminaries.next_step(), Step::Ready);
        });
    }
    // Only to know: it can be applied from there.
    lead(&computer, &choices(&[], &[]), true, |preliminaries| {
        search(&computer, preliminaries);
        assert_eq!(preliminaries.next_step(), Step::MokScreenOnSite);
        assert_eq!(preliminaries.next_step(), Step::Ready);
    });
    let here = code::computer("GNOME");
    lead(&here, &choices(&[], &[]), true, |preliminaries| {
        search(&here, preliminaries);
        assert_eq!(preliminaries.next_step(), Step::Ready);
    });
}

/// Nobody had asked for it: neither the list nor the report speaks of it.
#[test]
fn a_declined_update_leaves_the_plan_with_what_only_comes_for_it() {
    let apply = Apply {
        offers_updates: true,
        ..Apply::default()
    };
    for (gives, changes) in [
        (true, &["key", "libraries", "editor"][..]),
        (false, &["key"]),
    ] {
        let computer = with_the_file(with_a_key(10));
        apply.lead(&computer, &choices(&[], &[]), |preliminaries| {
            search(&computer, preliminaries);
            assert_eq!(preliminaries.next_step(), Step::Files);
            let files = answer_files(&computer, preliminaries, gives);
            preliminaries.given(files);
            assert_eq!(preliminaries.next_step(), final_agreement(changes));
            assert_eq!(preliminaries.plan().ids_to_run(), changes);
            preliminaries.accept(ids(changes));
            let authorisation = preliminaries.authorise().ok().unwrap();
            assert_eq!(authorisation.plan().ids_to_run(), changes);
        });
        // Nothing else was to apply.
        apply.lead(&computer, &choices(&[], &["key"]), |preliminaries| {
            search(&computer, preliminaries);
            assert_eq!(preliminaries.next_step(), Step::Files);
            let files = answer_files(&computer, preliminaries, gives);
            preliminaries.given(files);
            if gives {
                let asked = final_agreement(&["libraries", "editor"]);
                assert_eq!(preliminaries.next_step(), asked);
            } else {
                assert_nothing_to_apply(preliminaries);
            }
        });
    }
}

fn assert_nothing_to_apply(preliminaries: &mut Preliminaries) {
    assert_eq!(preliminaries.next_step(), Step::NothingToApply);
    assert_eq!(preliminaries.next_step(), Step::NothingToApply);
    assert_eq!(preliminaries.plan().ids_to_run(), [""; 0]);
    assert_eq!(refusal(preliminaries), AuthorisationRefusal::NothingToApply);
}

#[test]
fn an_empty_plan_asks_nothing() {
    let computer = ordinary().with_an_update_of(Other::Discover);
    for is_attended in [true, false] {
        let nothing = choices(&[], &["fonts"]);
        lead(&computer, &nothing, is_attended, assert_nothing_to_apply);
    }
}

/// The user goes back to the choices, then chooses "Apply" again: nothing of the first attempt counts.
#[test]
fn to_abandon_them_before_the_end_changes_nothing_and_all_is_asked_again() {
    let computer = with_the_file(computer());
    let editor = choices(&["editor"], &[]);
    let list = ["fonts", "libraries", "editor"];
    // The last time, until the authorisation itself.
    for steps in 1..=4 {
        lead(&computer, &editor, true, |preliminaries| {
            up_to_date(&computer, preliminaries);
            for step in 1..=steps {
                match step {
                    1 => assert_eq!(preliminaries.next_step(), Step::Files),
                    2 => {
                        let files = answer_files(&computer, preliminaries, true);
                        preliminaries.given(files);
                        assert_eq!(preliminaries.next_step(), final_agreement(&list));
                    }
                    3 => {
                        preliminaries.accept(ids(&list));
                        assert_eq!(preliminaries.next_step(), Step::Ready);
                    }
                    _ => drop(preliminaries.authorise().ok().unwrap()),
                }
            }
        });
        assert_nothing_changed(&computer);
        assert_eq!(computer.executed_in_session(), [""; 0]);
    }
    lead(&computer, &editor, true, |preliminaries| {
        let refused = refusal(preliminaries);
        assert_eq!(refused, AuthorisationRefusal::UpdatesNotSettled);
        up_to_date(&computer, preliminaries);
        assert_eq!(preliminaries.next_step(), Step::Files);
        // Without the file this time.
        assert_eq!(preliminaries.next_step(), final_agreement(&["fonts"]));
        assert_eq!(refusal(preliminaries), AuthorisationRefusal::NotAgreed);
        preliminaries.accept(ids(&["fonts"]));
        let authorisation = preliminaries.authorise().ok().unwrap();
        send(&computer, authorisation);
        // One agreement, one application.
        assert_eq!(preliminaries.next_step(), Step::Stopped);
        preliminaries.accept(ids(&["fonts"]));
        assert_eq!(refusal(preliminaries), AuthorisationRefusal::NotAgreed);
    });
    assert_eq!(computer.executed(), ["install fonts"]);
    assert_eq!(computer.executed_in_session(), [""; 0]);
}
