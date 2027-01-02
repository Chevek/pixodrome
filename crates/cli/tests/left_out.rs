//! `pixodrome-cli apply` without what only the user can give, from end to end on a simulated
//! computer: what the plan only had for this software is left out with it.

mod harness;

use harness::fake_computer::fake_machine::FakeMachine;
use harness::fake_computer::{Build, Execution, FakeComputer, Other};
use harness::run_apply;
use pixodrome_cli::Exit;
use pixodrome_engine::{EXPECTED_RESTART, INSTALLED_CATALOGUE};
use serde_json::{Value, json};

/// What looks for the file of the launcher in the downloads folder.
const FIND: &str = "/usr/libexec/pixodrome/pixodrome-downloaded-file find 'Launcher*.AppImage'";

const CATALOGUE: &str = r#"
format = 1

[[modification]]
id = "base-libraries"
mode = "auto"
on_demand = true
title = "Base Libraries"
windows = "None"
summary = "Installs what the other libraries need."
check = "check base-libraries"
commands = "install base-libraries"

[[modification]]
id = "libraries"
mode = "auto"
on_demand = true
requires = ["base-libraries"]
title = "Launcher Libraries"
windows = "None"
summary = "Installs what the launcher needs."
check = "check libraries"
commands = "install libraries"

[[modification]]
id = "editor"
mode = "optional"
default = false
requires = ["libraries"]
title = "Editor"
windows = "Editor"
summary = "Installs an editor."
check = "check editor"
commands = "install editor"

[[modification]]
id = "launcher"
mode = "optional"
default = false
category = "software"
requires = ["libraries"]
title = "Game Launcher"
windows = "Game Launcher"
summary = "Puts the launcher in your menu."
guided = "downloaded-file"
file_page = "https://launcher.example/"
file_names = ["Launcher*.AppImage"]
check_file = "check file"
check = "check launcher"
user_commands = "install launcher"
uninstall_summary = "Removes the launcher from your menu."
uninstall_user_commands = "remove launcher"

[[modification]]
id = "theme"
mode = "optional"
default = false
requires = ["launcher", "libraries"]
title = "Launcher Theme"
windows = "None"
summary = "Changes the colors of the launcher."
check = "check theme"
user_commands = "install theme"

[[modification]]
id = "wallpaper"
mode = "optional"
default = false
title = "Wallpaper"
windows = "None"
summary = "Changes the wallpaper."
check = "check wallpaper"
user_commands = "install wallpaper"
"#;

/// Nothing is there yet, and all succeeds. The downloads folder has no file for the launcher.
fn computer_with(catalogue: &str) -> FakeComputer {
    let for_root = ["base-libraries", "libraries", "editor"];
    let for_the_session = ["launcher", "theme", "wallpaper"];
    let machine = FakeMachine::fedora("45", "GNOME")
        .file(INSTALLED_CATALOGUE, catalogue)
        .command(FIND, 0, "");
    let to_do = |machine: FakeMachine, id| machine.command(&format!("check {id}"), 1, "");
    let applied = |id| Execution::succeeds().changing(&format!("check {id}"), 0);
    let ids = for_root.into_iter().chain(for_the_session);
    let computer = FakeComputer::new(ids.fold(machine, to_do));
    let computer = for_root.into_iter().fold(computer, |computer, id| {
        computer.when_run(&format!("install {id}"), applied(id))
    });
    for_the_session.into_iter().fold(computer, |computer, id| {
        computer.when_run_in_session(&format!("install {id}"), applied(id))
    })
}

fn computer() -> FakeComputer {
    computer_with(CATALOGUE)
}

fn apply(computer: &FakeComputer, ids: &[&str], answers: &str) -> (Exit, String) {
    let added = ids.iter().flat_map(|id| ["--add", *id]);
    let (exit, output, errors) = run_apply(None, computer, &Vec::from_iter(added), answers);
    assert_eq!(errors, "");
    (exit, output)
}

/// The part of the output from the report on, without the logs.
fn report(output: &str) -> &str {
    let (_, report) = output.split_once("Report:\n").expect(output);
    let (report, _) = report.split_once("\nLog of this ").expect(output);
    report
}

#[test]
fn what_only_the_skipped_software_needs_is_left_out_with_it() {
    let computer = computer();
    let (exit, output) = apply(&computer, &["launcher", "wallpaper"], "\ny\n");
    assert!(
        output.contains(
            "\nLeft out: Base Libraries, Launcher Libraries, Game Launcher.\n\nApply 1 change to \
             this computer? [y/N]"
        ),
        "{output}"
    );
    assert_eq!(
        report(&output),
        "\
- Base Libraries (base-libraries): skipped: it only comes for what is left out: Game Launcher
- Launcher Libraries (libraries): skipped: it only comes for what is left out: Game Launcher
- Game Launcher (launcher): skipped: only you can download the file that it needs, and none was given
- Wallpaper (wallpaper): applied

Not everything is applied. Run this command again to see what remains.
"
    );
    assert_eq!(exit, Exit::Incomplete);
    assert_eq!(computer.executed(), [""; 0]);
    assert_eq!(computer.executed_in_session(), ["install wallpaper"]);
}

/// The helper would answer that the password is wrong.
#[test]
fn no_password_is_asked_once_nothing_is_left_for_root() {
    for (ids, answers) in [
        (&["launcher"][..], "\n"),
        (&["launcher", "wallpaper"], "\ny\n"),
    ] {
        let computer = computer().not_authorised(127);
        let (exit, output) = apply(&computer, ids, answers);
        assert_eq!(exit, Exit::Incomplete, "{output}");
        assert!(!output.contains("for an administrator"), "{output}");
        assert_eq!(computer.root_logs(), [""; 0]);
    }
}

/// It would cancel nothing.
#[test]
fn an_update_scheduled_meanwhile_does_not_prevent_what_is_left_without_root() {
    let computer = computer().with_an_update_before_the_answer_of(Other::Discover);
    let (_, output) = apply(&computer, &["launcher", "wallpaper"], "\ny\n");
    assert_eq!(
        computer.executed_in_session(),
        ["install wallpaper"],
        "{output}"
    );
}

/// The last question came after that, and the user is not told otherwise.
#[test]
fn an_update_scheduled_before_the_last_question_is_not_said_to_be_newer() {
    let computer = computer().with_an_update_before_the_answer_of(Other::Discover);
    let (exit, output) = apply(&computer, &["launcher", "editor"], "\ny\n");
    assert_eq!(exit, Exit::NothingApplied);
    let (_, after) = output.split_once("to this computer? [y/N]").unwrap();
    let told = "PackageKit. Pixodrome has only found this out since the question was asked. Nothing \
                was changed.";
    assert!(after.contains(told), "{after}");
    assert!(computer.has_an_update_of(Other::Discover));
}

/// Root did not say it: the interface looks by itself.
#[test]
fn no_restart_is_proposed_while_a_driver_is_being_built() {
    let computer = computer().building_a_driver(Build::NeverEnds);
    let expected = Ok(&br#"{"modifications":["editor"]}"#[..]);
    computer.machine.change_file(EXPECTED_RESTART, expected);
    let (_, output) = apply(&computer, &["launcher"], "\n");
    assert!(output.contains("may still be in progress"), "{output}");
    assert!(!output.contains("Restart now"), "{output}");
}

/// With `--yes`, it is known from the start: the updates of the system would come first for nothing.
#[test]
fn yes_leaves_out_the_same_without_waiting_for_the_updates() {
    let computer = computer().not_authorised(127).checking_updates(100);
    let options = ["--add", "launcher", "--add", "wallpaper", "--yes"];
    let (exit, output, errors) = run_apply(None, &computer, &options, "");
    assert_eq!((exit, errors.as_str()), (Exit::Incomplete, ""), "{output}");
    assert!(
        output.contains(
            "\nLeft out: Base Libraries, Launcher Libraries, Game Launcher.\nOnly you can download \
             the file of Game Launcher"
        ),
        "{output}"
    );
    assert_eq!(computer.executed_in_session(), ["install wallpaper"]);
}

/// The same report, as a program reads it: in the log.
#[test]
fn the_report_in_json_names_what_is_missing() {
    let computer = computer();
    apply(&computer, &["launcher", "theme"], "\n");
    let [copy] = &computer.copies()[..] else {
        panic!("not one log");
    };
    let mut events = copy.lines().filter_map(|line| {
        let event = &line[line.find('{')?..];
        serde_json::from_str::<Value>(event).ok()
    });
    let report = events.next_back().unwrap();
    let only_for_it = json!({ "code": "not-needed", "left_out": ["launcher"] });
    assert_eq!(
        report["steps"],
        json!([
            { "id": "base-libraries", "outcome": only_for_it },
            { "id": "libraries", "outcome": only_for_it },
            { "id": "launcher", "outcome": { "code": "file-not-given" } },
            { "id": "theme", "outcome": { "code": "skipped", "failed": ["launcher"] } },
        ])
    );
}

/// Whether it is to do too, or already there without what it needs.
#[test]
fn what_something_else_of_the_plan_needs_is_applied() {
    for (check, executed) in [
        (1, &["base-libraries", "libraries", "editor"][..]),
        (0, &["base-libraries", "libraries"]),
    ] {
        let computer = computer();
        computer.machine.change_command("check editor", check, "");
        let (_, output) = apply(&computer, &["launcher", "editor"], "\ny\n");
        let asked = format!(
            "\nLeft out: Game Launcher.\n\nApply {} changes to this computer?",
            executed.len()
        );
        assert!(output.contains(&asked), "{output}");
        let executed = Vec::from_iter(executed.iter().map(|id| format!("install {id}")));
        assert_eq!(computer.executed(), executed);
        assert_eq!(computer.executed_in_session(), [""; 0]);
    }
}

/// Only what never comes by itself follows the software.
#[test]
fn what_is_retained_for_itself_is_applied() {
    let on_demand = "mode = \"auto\"\non_demand = true\nrequires";
    for (mode, added) in [
        ("mode = \"auto\"\nrequires", &["launcher"][..]),
        (
            "mode = \"optional\"\ndefault = false\nrequires",
            &["launcher", "libraries"],
        ),
    ] {
        let computer = computer_with(&CATALOGUE.replace(on_demand, mode));
        let (_, output) = apply(&computer, added, "\ny\n");
        assert!(output.contains("\nLeft out: Game Launcher.\n"), "{output}");
        assert_eq!(
            computer.executed(),
            ["install base-libraries", "install libraries"]
        );
    }
}

/// Root only receives the rest, and its own steps come first.
#[test]
fn root_never_receives_what_is_left_out() {
    let needs_libraries = "requires = [\"libraries\"]\ntitle = \"Editor\"";
    let catalogue = CATALOGUE.replace(needs_libraries, "title = \"Editor\"");
    let computer = computer_with(&catalogue);
    let (_, output) = apply(&computer, &["launcher", "editor"], "\ny\n");
    assert!(
        output.contains("Apply 1 change to this computer?"),
        "{output}"
    );
    assert_eq!(computer.executed(), ["install editor"]);
    let [root] = &computer.root_logs()[..] else {
        panic!("not one log");
    };
    assert!(!root.contains("libraries"), "{root}");
    assert!(
        report(&output).contains("- Editor (editor): applied\n"),
        "{output}"
    );
}

/// With the file, everything comes.
#[test]
fn nothing_is_left_out_with_the_file() {
    let computer = computer();
    let file = "/home/alice/Launcher.AppImage";
    let judge = format!("/usr/libexec/pixodrome/pixodrome-downloaded-file judge '{file}'");
    computer.machine.change_command(&judge, 0, "");
    let check = format!("export DOWNLOADED_FILE='{file}'\ncheck file");
    computer.machine.change_command(&check, 0, "");
    let (exit, output) = apply(&computer, &["launcher"], &format!("{file}\ny\n"));
    assert_eq!(exit, Exit::Success, "{output}");
    assert!(!output.contains("Left out"), "{output}");
    assert_eq!(
        computer.executed(),
        ["install base-libraries", "install libraries"]
    );
    assert_eq!(computer.executed_in_session(), ["install launcher"]);
}
