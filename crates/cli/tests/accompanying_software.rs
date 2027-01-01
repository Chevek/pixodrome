//! Software that accompanies other software without needing it, from end to end on a simulated
//! computer: root installs it, and the other one comes without root. It comes, is left out and leaves
//! with it, or alone.

mod harness;

use harness::fake_computer::fake_machine::FakeMachine;
use harness::fake_computer::{Execution, FakeComputer};
use harness::{run_apply, run_command};
use pixodrome_cli::Exit;
use pixodrome_engine::INSTALLED_CATALOGUE;
use serde_json::{Value, json};

/// What looks for the file of the editor in the downloads folder.
const FIND: &str = "/usr/libexec/pixodrome/pixodrome-downloaded-file find 'Editor*.zip'";
const FILE: &str = "/home/alice/Editor.zip";

const CATALOGUE: &str = r#"
format = 1

[[modification]]
id = "editor"
mode = "optional"
default = false
category = "software"
title = "Video Editor"
windows = "Video Editor"
summary = "Puts the editor in your menu."
guided = "downloaded-file"
file_page = "https://editor.example/"
file_names = ["Editor*.zip"]
check_file = "check file"
check = "check editor"
user_commands = "install editor"
uninstall_summary = "Removes the editor from your menu."
uninstall_user_commands = "remove editor"
uninstall_notices = [{ says = "Your projects stay." }]
check_open = "is editor open"

[[modification]]
id = "converter"
mode = "optional"
default = false
category = "software"
accompanies = "editor"
title = "Converter"
windows = "Converter"
summary = "Installs the converter."
check = "check converter"
commands = "install converter"
uninstall_summary = "Removes the converter."
uninstall_commands = "remove converter"
uninstall_removes = ["converter"]
uninstall_notices = [{ says = "No video is touched." }]
check_open = "is converter open"
"#;

/// These are there, and both are closed. All succeeds, and the user has the file of the editor.
fn computer(there: &[&str]) -> FakeComputer {
    let ids = ["editor", "converter"];
    let judge = format!("/usr/libexec/pixodrome/pixodrome-downloaded-file judge '{FILE}'");
    let machine = FakeMachine::fedora("45", "GNOME")
        .file(INSTALLED_CATALOGUE, CATALOGUE)
        .command(FIND, 0, "")
        .command(&judge, 0, "")
        .command(
            &format!("export DOWNLOADED_FILE='{FILE}'\ncheck file"),
            0,
            "",
        );
    let machine = ids.iter().fold(machine, |machine, id| {
        let missing = i32::from(!there.contains(id));
        machine
            .command(&format!("check {id}"), missing, "")
            .command(&format!("is {id} open"), 1, "")
    });
    let changes = |check: &str, code| Execution::succeeds().changing(check, code);
    FakeComputer::new(machine)
        .when_run_in_session("install editor", changes("check editor", 0))
        .when_run_in_session("remove editor", changes("check editor", 1))
        .when_run("install converter", changes("check converter", 0))
        .when_run("remove converter", changes("check converter", 1))
}

fn apply(computer: &FakeComputer, options: &[&str], answers: &str) -> (Exit, String) {
    let (exit, output, errors) = run_apply(None, computer, options, answers);
    assert_eq!(errors, "");
    (exit, output)
}

fn uninstall(computer: &FakeComputer, arguments: &[&str], answer: &str) -> (Exit, String, String) {
    let arguments = [&["uninstall"], arguments].concat();
    run_command(None, computer, &arguments, answer)
}

fn assert_has(output: &str, expected: &str) {
    assert!(output.contains(expected), "{expected}\n---\n{output}");
}

const WITH_FILE: &str = "/home/alice/Editor.zip\ny\n";

#[test]
fn root_installs_it_then_the_session_installs_the_other_one() {
    let computer = computer(&[]);
    let (exit, output) = apply(&computer, &["--add", "editor"], WITH_FILE);
    assert_eq!(exit, Exit::Success, "{output}");
    assert_has(&output, "comes with editor, unless you refuse it");
    assert_eq!(computer.executed(), ["install converter"]);
    assert_eq!(computer.executed_in_session(), ["install editor"]);
}

/// Its package is not found, for example.
#[test]
fn its_failure_does_not_prevent_the_other_one_and_the_report_says_it() {
    let computer = computer(&[]).when_run("install converter", Execution::fails(1));
    let (exit, output) = apply(&computer, &["--add", "editor"], WITH_FILE);
    assert_eq!(exit, Exit::Incomplete, "{output}");
    assert_eq!(computer.executed_in_session(), ["install editor"]);
    assert_has(&output, "- Video Editor (editor): applied\n");
    assert_has(&output, "- Converter (converter): failed");
}

/// It only came for the other one, unless the user asked for it.
#[test]
fn without_the_file_of_the_other_one_it_is_left_out_unless_the_user_added_it() {
    let alone = computer(&[]).not_authorised(127);
    let (exit, output) = apply(&alone, &["--add", "editor"], "\n");
    assert_eq!(exit, Exit::Incomplete, "{output}");
    assert_has(
        &output,
        "- Converter (converter): skipped: it only comes for what is left out: Video Editor\n",
    );
    assert_eq!(alone.executed(), [""; 0]);

    let asked = computer(&[]);
    let added = ["--add", "editor", "--add", "converter"];
    let (_, output) = apply(&asked, &added, "\ny\n");
    assert_has(&output, "- Converter (converter): applied\n");
    assert_eq!(asked.executed(), ["install converter"]);
    assert_eq!(asked.executed_in_session(), [""; 0]);
}

const BOTH: &str = "\
Video Editor (editor)
   What the commands do: Removes the editor from your menu.
   In your session:
       remove editor
Converter (converter), which leaves with it
   What the commands do: Removes the converter.
   As administrator:
       remove converter
   Packages that leave, if they are there: converter. If any other one would leave too, nothing is done.
   What stays: your own files and settings, and the other packages that came with it, such as \
libraries, even if nothing else needs them.
   Your projects stay.
   No video is touched.

Uninstall Video Editor and Converter? [y/N] ";

#[test]
fn both_leave_together() {
    let computer = computer(&["editor", "converter"]);
    let (exit, output, errors) = uninstall(&computer, &["editor"], "y\n");
    assert_eq!((exit, errors.as_str()), (Exit::Success, ""), "{output}");
    let after = output.strip_prefix(BOTH).expect(&output);
    let (report, _) = after
        .split_once("\nLog of this uninstallation: ")
        .expect(after);
    assert_eq!(
        report,
        "
Uninstalling Converter
   Result: uninstalled

Uninstalling Video Editor
   Result: uninstalled

Report:
- Video Editor (editor): uninstalled
- Converter (converter): uninstalled
  Still on this computer: your own files and settings, and the other packages that came with it, \
such as libraries, even if nothing else needs them.
   Your projects stay.
   No video is touched.
"
    );
    assert_eq!(computer.executed(), ["remove converter"]);
    assert_eq!(computer.executed_in_session(), ["remove editor"]);
}

#[test]
fn nothing_leaves_without_the_password() {
    for code in [126, 127] {
        let computer = computer(&["editor", "converter"]).not_authorised(code);
        let (exit, _, errors) = uninstall(&computer, &["editor"], "y\n");
        assert_eq!(exit, Exit::NothingApplied);
        assert_has(&errors, "Nothing was changed.");
        assert_eq!(computer.executed_in_session(), [""; 0]);
    }
}

/// The helper would answer that the password is wrong.
#[test]
fn no_password_is_asked_if_it_is_not_there() {
    let computer = computer(&["editor"]).not_authorised(127);
    let (exit, output, errors) = uninstall(&computer, &["editor"], "y\n");
    assert_eq!((exit, errors.as_str()), (Exit::Success, ""));
    assert_has(&output, "\nUninstall Video Editor? [y/N] ");
    assert!(!output.contains("Converter"), "{output}");
    assert_eq!(computer.executed_in_session(), ["remove editor"]);
}

#[test]
fn it_leaves_alone_and_the_other_one_stays() {
    let computer = computer(&["editor", "converter"]);
    let (exit, output, _) = uninstall(&computer, &["converter"], "y\n");
    assert_eq!(exit, Exit::Success);
    assert_has(&output, "\nUninstall Converter? [y/N] ");
    assert_has(&output, "No video is touched.");
    assert_eq!(computer.executed(), ["remove converter"]);
    assert_eq!(computer.executed_in_session(), [""; 0]);
}

/// Before the question: nothing is half removed on a guess.
#[test]
fn what_prevents_it_from_leaving_keeps_both() {
    for (check, code, why) in [
        ("is converter open", 0, "converter is open"),
        ("is editor open", 0, "editor is open"),
        (
            "check converter",
            127,
            "whether converter is installed is undetermined",
        ),
    ] {
        let computer = computer(&["editor", "converter"]).not_authorised(127);
        computer.machine.change_command(check, code, "");
        let (exit, output, errors) = uninstall(&computer, &["editor"], "y\n");
        assert_eq!((exit, output.as_str()), (Exit::NothingApplied, ""));
        assert!(
            errors.starts_with(&format!("Not uninstalled: {why}")),
            "{errors}"
        );
        assert_eq!(computer.executed_in_session(), [""; 0]);
    }
}

/// Root only judges what it removes itself.
#[test]
fn the_other_one_is_judged_again_before_the_password() {
    let computer = computer(&["editor", "converter"])
        .not_authorised(127)
        .changing_before_an_answer("is editor open", 0);
    let (exit, _, errors) = uninstall(&computer, &["editor"], "y\n");
    assert_eq!(exit, Exit::NothingApplied);
    assert!(
        errors.starts_with("Not uninstalled: editor is open"),
        "{errors}"
    );
}

/// Another package needs it, for example.
#[test]
fn the_other_one_leaves_even_if_it_cannot() {
    let computer =
        computer(&["editor", "converter"]).when_run("remove converter", Execution::fails(1));
    let (exit, output, _) = uninstall(&computer, &["editor"], "y\n");
    assert_eq!(exit, Exit::Incomplete);
    assert_has(&output, "- Video Editor (editor): uninstalled\n");
    assert_has(&output, "- Converter (converter): not uninstalled: ");
    assert_eq!(computer.executed_in_session(), ["remove editor"]);
}

#[test]
fn the_document_names_both() {
    let computer = computer(&["editor", "converter"]);
    let (_, output, _) = uninstall(&computer, &["editor", "--json"], "");
    let document: Value = serde_json::from_str(&output).unwrap();
    let software = &document["software"];
    assert_eq!(software["id"], "editor");
    assert_eq!(software["commands"], Value::Null);
    assert_eq!(software["kept"], json!(["data", "libraries"]));
    assert_eq!(
        software["notices"],
        json!(["Your projects stay.", "No video is touched."])
    );
    assert_eq!(
        software["with"],
        json!([{
            "id": "converter",
            "title": "Converter",
            "summary": "Removes the converter.",
            "commands": "remove converter",
            "removes": ["converter"],
            "user_commands": null,
        }])
    );
    let (_, output, _) = uninstall(&computer, &["editor", "--json", "--yes"], "");
    let document: Value = serde_json::from_str(&output).unwrap();
    let done = |id| json!({ "id": id, "outcome": { "code": "uninstalled" } });
    assert_eq!(
        document["report"]["steps"],
        json!([done("editor"), done("converter")])
    );
}

#[test]
fn the_plan_in_json_says_what_it_accompanies() {
    let computer = computer(&[]);
    let arguments = ["plan", "--add", "editor", "--json"];
    let (_, output, _) = run_command(None, &computer, &arguments, "");
    let document: Value = serde_json::from_str(&output).unwrap();
    let converter = &document["retained"][1];
    assert_eq!(converter["id"], "converter", "{document}");
    assert_eq!(converter["accompanies"], "editor");
    let reason = json!({ "code": "selected-with", "software": "editor" });
    assert_eq!(converter["reason"], reason);
}
