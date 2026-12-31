//! `pixodrome-cli` with software that is there, and a more recent file of it in the downloads folder,
//! from end to end on a simulated computer. Only its home directory is real.

mod harness;

use std::fs;

use harness::fake_computer::fake_machine::FakeMachine;
use harness::fake_computer::{Execution, FakeComputer};
use harness::{run_apply, run_command};
use pixodrome_cli::Exit;
use pixodrome_engine::INSTALLED_CATALOGUE;
use serde_json::{Value, json};

const CATALOGUE: &str = r#"
format = 1

[[modification]]
id = "libraries"
mode = "auto"
on_demand = true
title = "Editor Libraries"
windows = "None"
summary = "Installs what the editor needs."
check = "check libraries"
commands = "install libraries"

[[modification]]
id = "editor"
mode = "optional"
default = false
category = "software"
requires = ["libraries"]
title = "Video Editor"
windows = "Video Editor"
summary = "Puts the editor in your menu."
guided = "downloaded-file"
file_page = "https://editor.example/"
file_names = ["Editor*.zip"]
check_file = "check file"
space_needed = "space of the editor"
prepare_file = "prepare the editor"
accepted_license = "~/.local/share/pixodrome/editor/license.txt"
check = "check editor"
check_reports_updates = true
check_in_place = "find editor"
user_commands = "install editor"
uninstall_summary = "Removes the editor from your menu."
uninstall_user_commands = "remove editor"
check_open = "is the editor open"

[[modification]]
id = "effects"
mode = "optional"
default = false
requires = ["editor"]
title = "Editor Effects"
windows = "None"
summary = "Adds effects to the editor."
check = "check effects"
user_commands = "install effects"
"#;

const FILE: &str = "/home/alice/Downloads/Editor-22.zip";
const TEXT: &str = "1. You may use this editor.\n";
const OPEN: &str = "is the editor open";

/// The editor and its libraries are there, with a more recent file, whose license is the same.
fn computer() -> FakeComputer {
    let script = "/usr/libexec/pixodrome/pixodrome-downloaded-file";
    let machine = FakeMachine::fedora("45", "GNOME")
        .file(INSTALLED_CATALOGUE, CATALOGUE)
        .command("check libraries", 0, "")
        .command("check editor", 10, "")
        .command("find editor", 0, "")
        .command("check effects", 1, "")
        .command(OPEN, 1, "")
        .printing_command(
            &format!("{script} find 'Editor*.zip'"),
            &format!("1.0\0{FILE}\0"),
        )
        .command(&format!("{script} judge '{FILE}'"), 0, "")
        .command(
            &format!("export DOWNLOADED_FILE='{FILE}'\ncheck file"),
            0,
            "",
        )
        .printing_command(
            &format!("export DOWNLOADED_FILE='{FILE}'\nspace of the editor"),
            "1000\n",
        )
        .printing_command(&format!("{script} free"), "2000\n");
    let applied = |id| Execution::succeeds().changing(&format!("check {id}"), 0);
    let preparation = Execution::succeeds().preparing("license.txt", TEXT.as_bytes());
    let computer = FakeComputer::new(machine)
        .when_run("install libraries", applied("libraries"))
        .when_run_in_session("install editor", applied("editor"))
        .when_run_in_session("install effects", applied("effects"))
        .when_run_in_session("prepare the editor", preparation)
        .with_home();
    accepted(&computer, TEXT);
    computer
}

fn accepted(computer: &FakeComputer, text: &str) {
    let folder = computer.home().join(".local/share/pixodrome/editor");
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("license.txt"), text).unwrap();
}

fn apply(computer: &FakeComputer, options: &[&str], answers: &str) -> (Exit, String) {
    let (exit, output, errors) = run_apply(None, computer, options, answers);
    assert_eq!(errors, "");
    (exit, output)
}

const ADD: [&str; 2] = ["--add", "editor"];
const TOLD: &str = "   Guided step: a more recent version is in your downloads folder. Pixodrome asks \
                    for its file just before applying, then shows its license if it has changed. \
                    Official page: https://editor.example/\n";

/// Software only comes if the user adds it, and so does its update.
#[test]
fn the_plan_says_that_an_update_is_there_whether_it_is_added_or_not() {
    let computer = computer();
    for (list, added) in [("excluded", &[][..]), ("retained", &ADD)] {
        let plan = |options: &[&str]| {
            let arguments = [&["plan"], added, options].concat();
            run_command(None, &computer, &arguments, "").1
        };
        let text = plan(&[]);
        assert!(
            text.contains("   State: applied, an update is available\n"),
            "{text}"
        );
        assert!(text.contains(TOLD), "{text}");
        let document: Value = serde_json::from_str(&plan(&["--json"])).unwrap();
        let mut entries = document[list].as_array().unwrap().iter();
        let editor = entries.find(|entry| entry["id"] == "editor").unwrap();
        assert_eq!(editor["state"], json!({ "code": "update-available" }));
        assert_eq!(editor["incomplete"], false);
    }
}

#[test]
fn without_a_more_recent_file_nothing_is_said_nor_asked() {
    let computer = computer();
    computer.machine.change_command("check editor", 0, "");
    let (exit, output) = apply(&computer, &ADD, "y\ny\n");
    assert_eq!(exit, Exit::Success);
    for text in ["update is available", "more recent", "Editor-22"] {
        assert!(!output.contains(text), "{text}: {output}");
    }
    assert_eq!(computer.executed_in_session(), [""; 0]);
}

/// No password: the helper would answer that it is wrong.
#[test]
fn asks_for_the_file_then_updates_without_root_nor_a_license_that_has_not_changed() {
    let computer = computer().not_authorised(127);
    let (exit, output) = apply(&computer, &ADD, "y\ny\n");
    for text in [
        "\nThe update of Video Editor needs a file that only you can download.\n",
        "\nFound in your downloads folder: /home/alice/Downloads/Editor-22.zip\n",
        "\n  Enter: go on without this update\n",
        "\nYou have already accepted this license, which has not changed since.\n",
        "\nApply 1 change to this computer?",
        "\n- Video Editor (editor): applied\n",
    ] {
        assert!(output.contains(text), "{text}: {output}");
    }
    assert_eq!(exit, Exit::Success);
    assert_eq!(
        computer.executed_in_session(),
        ["prepare the editor", "install editor"]
    );
    assert_eq!(computer.given_files(), [Some(FILE.to_owned())]);
    assert_eq!(computer.root_logs(), [""; 0]);
}

#[test]
fn a_license_that_has_changed_is_asked_about_again() {
    let computer = computer();
    accepted(&computer, "1. You may look at this editor.\n");
    let (exit, output) = apply(&computer, &ADD, "y\n\n");
    assert!(output.contains("Do you agree"), "{output}");
    assert_eq!(exit, Exit::Incomplete);
    assert_eq!(computer.executed_in_session(), ["prepare the editor"]);
}

/// The former version stays, and what needs it, or what it needs, is not left out with its update.
#[test]
fn without_its_update_what_it_needs_and_what_needs_it_still_come() {
    let options = ["--add", "editor", "--add", "effects"];
    for (options, answers) in [
        (options.to_vec(), "\ny\n"),
        ([&options[..], &["--yes"]].concat(), ""),
    ] {
        let computer = computer();
        computer.machine.change_command("check libraries", 1, "");
        let (exit, output) = apply(&computer, &options, answers);
        assert!(output.contains("\nLeft out: Video Editor.\n"), "{output}");
        assert_eq!(exit, Exit::Incomplete);
        assert_eq!(computer.executed(), ["install libraries"], "{output}");
        assert_eq!(computer.executed_in_session(), ["install effects"]);
    }
}

/// Before anything is prepared, and the same file is proposed again.
#[test]
fn it_must_be_closed_first() {
    let computer = computer();
    computer.machine.change_command(OPEN, 0, "");
    let (_, output) = apply(&computer, &ADD, "y\n\n");
    let told = "\nVideo Editor is open: close it, then answer again. Nothing was changed.\n";
    let (_, rest) = output.split_once(told).expect(&output);
    assert!(
        rest.starts_with("\nFound in your downloads folder: /home/alice/Downloads/Editor-22.zip\n"),
        "{rest}"
    );
    assert_eq!(computer.executed_in_session(), [""; 0]);
}

/// The user chose another one than the most recent.
#[test]
fn a_file_that_is_still_more_recent_is_not_a_failure() {
    let computer = computer().when_run_in_session(
        "install editor",
        Execution::succeeds().changing("check editor", 10),
    );
    let (exit, output) = apply(&computer, &ADD, "y\ny\n");
    assert!(
        output.contains("\n- Video Editor (editor): applied\n"),
        "{output}"
    );
    assert_eq!(exit, Exit::Success);
}
