//! `pixodrome-cli apply` with software whose license comes in the file that the user downloads,
//! from end to end on a simulated computer. Only its home directory is real.

mod harness;

use std::fs::{self, File};
use std::path::{Path, PathBuf};

use harness::fake_computer::fake_machine::FakeMachine;
use harness::fake_computer::{Execution, FakeComputer};
use harness::{run_apply, run_command};
use pixodrome_cli::{Exit, Terminal};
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
check_in_place = "find editor"
user_commands = "install editor"
uninstall_summary = "Removes the editor from your menu."
uninstall_user_commands = "remove editor"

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

const FILE: &str = "/home/alice/Downloads/Editor-21.zip";
const FREE: &str = "/usr/libexec/pixodrome/pixodrome-downloaded-file free";
const PREPARE: &str = "prepare the editor";
const TEXT: &str = "1. You may use this editor.\n\n2. You may not sell it.\n";
const GIB: u64 = 1 << 30;

fn space() -> String {
    format!("export DOWNLOADED_FILE='{FILE}'\nspace of the editor")
}

/// Nothing is there yet, all succeeds, and the file is in the downloads folder.
fn computer() -> FakeComputer {
    computer_preparing(
        Execution::succeeds()
            .preparing("license.txt", TEXT.as_bytes())
            .preparing("editor.run", b"gigabytes"),
    )
}

fn computer_preparing(preparation: Execution) -> FakeComputer {
    let script = "/usr/libexec/pixodrome/pixodrome-downloaded-file";
    let machine = FakeMachine::fedora("45", "GNOME")
        .file(INSTALLED_CATALOGUE, CATALOGUE)
        .command("find editor", 1, "")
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
        .printing_command(&space(), &format!("{}\n", 13 * GIB))
        .printing_command(FREE, &format!("{}\n", 100 * GIB));
    let ids = ["libraries", "editor", "effects", "wallpaper"];
    let to_do = |machine: FakeMachine, id| machine.command(&format!("check {id}"), 1, "");
    let applied = |id| Execution::succeeds().changing(&format!("check {id}"), 0);
    FakeComputer::new(ids.into_iter().fold(machine, to_do))
        .when_run("install libraries", applied("libraries"))
        .when_run_in_session("install editor", applied("editor"))
        .when_run_in_session("install effects", applied("effects"))
        .when_run_in_session("install wallpaper", applied("wallpaper"))
        .when_run_in_session(PREPARE, preparation)
        .with_home()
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

fn store(computer: &FakeComputer) -> PathBuf {
    computer.home().join(".local/share/pixodrome")
}

/// What the preparation took from the file is no longer on the disk.
fn nothing_is_left(computer: &FakeComputer) {
    let store = store(computer);
    assert!(!store.exists(), "{:?}", Vec::from_iter(walk(&store)));
}

fn walk(folder: &Path) -> Vec<PathBuf> {
    let entries = fs::read_dir(folder).unwrap();
    entries.map(|entry| entry.unwrap().path()).collect()
}

/// What only comes for it is left out too, and the rest goes on.
fn is_left_out(output: &str, computer: &FakeComputer, why: &str) {
    assert!(
        output.contains(
            "\nLeft out: Editor Libraries, Video Editor, Editor Effects.\n\nApply 1 change to this \
             computer? [y/N]"
        ),
        "{output}"
    );
    assert_eq!(
        report(output),
        format!(
            "\
- Editor Libraries (libraries): skipped: it only comes for what is left out: Video Editor
- Video Editor (editor): skipped: {why}
- Editor Effects (effects): skipped, because this is not done: Video Editor
- Wallpaper (wallpaper): applied

Not everything is applied. Run this command again to see what remains.
"
        )
    );
    assert_eq!(computer.executed(), [""; 0]);
    let mut executed = computer.executed_in_session();
    executed.retain(|script| script != PREPARE);
    assert_eq!(executed, ["install wallpaper"]);
    nothing_is_left(computer);
}

const NOT_ACCEPTED: &str = "you did not accept its license";
const ALL: [&str; 3] = ["editor", "effects", "wallpaper"];

#[test]
fn shows_the_whole_license_after_the_file_and_installs_once_it_is_accepted() {
    let computer = computer();
    let (exit, output) = apply(&computer, &["editor"], "y\naccept\ny\n");
    let (_, asked) = output.split_once("Enter: go on without").expect(&output);
    let (asked, _) = asked.split_once("[y/N] ").unwrap();
    assert_eq!(
        asked,
        " Video Editor
Your answer: \nVideo Editor has a license, to accept before it is installed.
   To read it, Pixodrome first prepares the file, which can take several minutes on a slow disk.
   Space needed for this and to install Video Editor: 13.0 GiB. Free: 100.0 GiB.

License of Video Editor

1. You may use this editor.

2. You may not sell it.

End of the license of Video Editor.

Do you accept the license of Video Editor?
  accept: type this whole word to accept it
  r: read it again
  Enter: refuse it, and go on without Video Editor
Your answer: \nApply 2 changes to this computer? "
    );
    assert_eq!(exit, Exit::Success, "{output}");
    assert_eq!(computer.executed(), ["install libraries"]);
    assert_eq!(computer.executed_in_session(), [PREPARE, "install editor"]);
    assert_eq!(computer.given_files(), [Some(FILE.to_owned())]);
    assert_eq!(computer.prepared_files(), [["editor.run", "license.txt"]]);
    nothing_is_left(&computer);
}

/// Neither its path nor the one of what was taken out of it.
#[test]
fn root_and_the_logs_never_have_the_file() {
    let computer = computer();
    apply(&computer, &["editor"], "y\naccept\ny\n");
    let logs = [computer.root_logs(), computer.copies()].concat();
    assert_eq!(logs.len(), 2);
    for log in logs {
        for secret in ["Editor-21", "prepared-", PREPARE] {
            assert!(!log.contains(secret), "{secret}: {log}");
        }
    }
}

/// Enter, "no", or nobody to answer any more.
#[test]
fn without_an_agreement_it_is_left_out_with_what_only_comes_for_it() {
    for answer in ["\n", "   \n", "n\n", "No\n"] {
        let computer = computer();
        let (exit, output) = apply(&computer, &ALL, &format!("y\n{answer}y\n"));
        assert_eq!(exit, Exit::Incomplete, "{answer:?}");
        is_left_out(&output, &computer, NOT_ACCEPTED);
    }
    let computer = computer();
    let (exit, output) = apply(&computer, &["editor"], "y\n");
    assert_eq!(exit, Exit::Incomplete);
    assert!(report(&output).contains(NOT_ACCEPTED), "{output}");
    assert_eq!(computer.executed_in_session(), [PREPARE]);
    nothing_is_left(&computer);
}

/// Some were typed before the question was there.
#[test]
fn another_answer_accepts_nothing_and_the_question_comes_again() {
    let computer = computer();
    let (_, output) = apply(&computer, &["editor"], "y\ny\nyes\nr\n\n");
    assert_eq!(output.matches("Do you accept the license").count(), 4);
    assert_eq!(output.matches("2. You may not sell it.").count(), 2);
    assert!(report(&output).contains(NOT_ACCEPTED), "{output}");
}

/// Even with a file and a text that was already accepted.
#[test]
fn yes_accepts_no_license() {
    let computer = computer();
    accepted(&computer, TEXT);
    let options = ["--add", "editor", "--yes"];
    let (exit, output, _) = run_apply(None, &computer, &options, "y\naccept\n");
    assert_eq!(exit, Exit::Incomplete, "{output}");
    assert!(!output.contains("Do you accept"), "{output}");
    assert_eq!(computer.executed_in_session(), [""; 0]);
    assert_eq!(computer.executed(), [""; 0]);
}

/// The commands of the software keep it, at the place that the catalogue gives.
fn accepted(computer: &FakeComputer, text: &str) {
    let folder = store(computer).join("editor");
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("license.txt"), text).unwrap();
}

#[test]
fn an_accepted_license_is_only_asked_about_again_once_it_has_changed() {
    let same = computer();
    accepted(&same, TEXT);
    let (exit, output) = apply(&same, &["editor"], "y\ny\n");
    assert_eq!(exit, Exit::Success, "{output}");
    assert!(
        output.contains(
            "\nYou have already accepted this license, which has not changed since.\n\nApply 2"
        ),
        "{output}"
    );
    // With the software, which stays.
    assert_eq!(walk(&store(&same)), [store(&same).join("editor")]);

    let changed = computer();
    accepted(&changed, "1. You may use this editor.\n");
    let (_, output) = apply(&changed, &["editor"], "y\ny\n");
    assert!(output.contains("Do you accept the license"), "{output}");
    assert_eq!(changed.executed_in_session(), [PREPARE]);
}

#[test]
fn without_enough_space_nothing_is_prepared() {
    let computer = computer();
    computer.machine.change_output(FREE, "5368709120\n");
    let (exit, output) = apply(&computer, &ALL, "y\ny\n");
    assert_eq!(exit, Exit::Incomplete);
    let why = "there is not enough space in your home directory, 13.0 GiB needed to prepare its \
               file and install it, 5.0 GiB free";
    assert!(
        output.contains(&format!(
            "The license of Video Editor cannot be shown: {why}. Without it, Video Editor is not \
             installed.\n"
        )),
        "{output}"
    );
    is_left_out(
        &output,
        &computer,
        &format!("its license cannot be shown, so you could not accept it: {why}"),
    );
    assert_eq!(computer.executed_in_session(), ["install wallpaper"]);
}

#[test]
fn a_license_that_cannot_be_shown_is_never_accepted() {
    let text = |content: &[u8]| Execution::succeeds().preparing("license.txt", content);
    let (not_prepared, unreadable) = (
        "its file could not be prepared",
        "it could not be read in its file",
    );
    let not_measured = computer();
    not_measured.machine.change_command(&space(), 1, "");
    let no_free_space = computer();
    no_free_space.machine.change_output(FREE, "\n");
    for (computer, why) in [
        (not_measured, not_prepared),
        (no_free_space, not_prepared),
        (computer_preparing(Execution::fails(1)), not_prepared),
        (computer_preparing(Execution::is_killed()), not_prepared),
        (computer_preparing(Execution::succeeds()), unreadable),
        (computer_preparing(text(b"")), unreadable),
        (computer_preparing(text(b" \n\n")), unreadable),
        (computer_preparing(text(b"\xff\xfe1\0")), unreadable),
    ] {
        let (exit, output) = apply(&computer, &ALL, "y\ny\n");
        assert_eq!(exit, Exit::Incomplete);
        assert!(!output.contains("Do you accept"), "{output}");
        let why = format!("its license cannot be shown, so you could not accept it: {why}");
        is_left_out(&output, &computer, &why);
    }
}

/// They may name the file: only the screen has them.
#[test]
fn what_the_preparation_says_is_shown_and_kept_nowhere() {
    let says = format!("cannot open {FILE}");
    let computer = computer_preparing(Execution::fails(1).printing(&says));
    let (_, output) = apply(&computer, &["editor", "wallpaper"], "y\ny\n");
    assert!(output.contains(&format!("   | {says}\n")), "{output}");
    let copies = computer.copies();
    assert_eq!(copies.len(), 1);
    assert!(!copies[0].contains(FILE), "{}", copies[0]);
}

#[test]
fn nothing_is_left_if_the_application_does_not_start() {
    let declined = computer();
    let (exit, _) = apply(&declined, &["editor"], "y\naccept\nn\n");
    assert_eq!(exit, Exit::NothingApplied);
    assert_eq!(declined.executed_in_session(), [PREPARE]);
    nothing_is_left(&declined);

    let without_password = computer().not_authorised(126);
    let options = ["--add", "editor"];
    let (exit, ..) = run_apply(None, &without_password, &options, "y\naccept\ny\n");
    assert_eq!(exit, Exit::NothingApplied);
    nothing_is_left(&without_password);
}

/// The computer stopped, so nobody removed it. Another Pixodrome may still need its own.
#[test]
fn what_an_interruption_left_goes_the_next_time_whatever_is_applied() {
    let computer = computer();
    let left = store(&computer).join("prepared-1-0");
    let in_use = store(&computer).join("prepared-2-0");
    let software = store(&computer).join("editor");
    for folder in [&left, &in_use, &software] {
        fs::create_dir_all(folder).unwrap();
        fs::write(folder.join("editor.run"), "gigabytes").unwrap();
    }
    let lock = File::open(&in_use).unwrap();
    lock.lock_shared().unwrap();
    let (exit, output) = apply(&computer, &[], "");
    assert_eq!(exit, Exit::Success);
    assert!(output.contains("Nothing to apply."), "{output}");
    let mut found = walk(&store(&computer));
    found.sort();
    assert_eq!(found, [software, in_use]);
}

/// Its file is already there, and so is what was accepted.
#[test]
fn a_repair_asks_neither_for_the_file_nor_for_an_agreement() {
    let computer = computer();
    computer.machine.change_command("find editor", 0, "");
    let (exit, output) = apply(&computer, &["editor"], "y\n");
    assert_eq!(exit, Exit::Success, "{output}");
    assert!(!output.contains("license"), "{output}");
    assert_eq!(computer.executed_in_session(), ["install editor"]);
}

/// As a program reads it: in the log.
#[test]
fn the_report_in_json_tells_a_refusal_from_a_missing_file() {
    let outcome = |computer: &FakeComputer, answers| {
        apply(computer, &["editor"], answers);
        let copies = computer.copies();
        let mut events = copies[0].lines().filter_map(|line| {
            let event = &line[line.find('{')?..];
            serde_json::from_str::<Value>(event).ok()
        });
        let report = events.next_back().unwrap();
        assert_eq!(
            report["steps"][0]["outcome"],
            json!({ "code": "not-needed", "left_out": ["editor"] })
        );
        report["steps"][1]["outcome"].clone()
    };
    assert_eq!(
        outcome(&computer(), "\n"),
        json!({ "code": "file-not-given" })
    );
    assert_eq!(
        outcome(&computer(), "y\n\n"),
        json!({ "code": "license-not-accepted" })
    );
    let full = computer();
    full.machine.change_output(FREE, "1024\n");
    assert_eq!(
        outcome(&full, "y\n"),
        json!({
            "code": "license-not-shown",
            "reason": { "code": "no-space", "needed": 13 * GIB, "free": 1024 },
        })
    );
    assert_eq!(
        outcome(&computer_preparing(Execution::succeeds()), "y\n"),
        json!({ "code": "license-not-shown", "reason": { "code": "unreadable" } })
    );
}

#[test]
fn the_plan_says_that_a_license_comes_with_the_file() {
    let computer = computer();
    let plan = |option: &str| {
        let arguments = ["plan", "--add", "editor", option];
        run_command(None, &computer, &arguments, "").1
    };
    let text = plan("--commands");
    assert!(
        text.contains(
            "asks for it just before applying, then shows its license, which you accept or not. \
             Official page: https://editor.example/\n"
        ),
        "{text}"
    );
    assert!(
        text.contains(
            "   In your session, to read its license before applying:\n       prepare the editor\n"
        ),
        "{text}"
    );
    let document: Value = serde_json::from_str(&plan("--json")).unwrap();
    assert_eq!(
        document["retained"][1]["guided_step"]["license"],
        json!({ "prepare_file": "prepare the editor" })
    );
}

/// A console keeps nothing of what has left the screen. The end is always reached, even if nobody
/// answers.
#[test]
fn a_terminal_shows_the_license_page_by_page() {
    let lines: Vec<_> = (1..=30).map(|line| format!("{line}. Rule\r\n")).collect();
    let long = format!("{}{}\t\x1b[2Jend", lines.concat(), "word ".repeat(30));
    let preparation = || Execution::succeeds().preparing("license.txt", long.as_bytes());
    let terminal = Terminal {
        columns: 60,
        rows: 12,
    };
    let page = "Enter: next page, e: go to the end";
    for (answers, pages) in [("y\n\n\n\n\n", 3), ("y\ne\n\n", 1), ("y\n", 3)] {
        let mut computer = computer_preparing(preparation());
        let machine = std::mem::take(&mut computer.machine);
        computer.machine = machine.env("NO_COLOR", Some("1"));
        let options = ["--add", "editor"];
        let (exit, output, _) = run_apply(Some(terminal), &computer, &options, answers);
        assert_eq!(exit, Exit::Incomplete);
        let (_, text) = output.split_once("1. Rule\n").expect(&output);
        let (text, _) = text.split_once("End of the license").expect(&output);
        assert_eq!(text.matches(page).count(), pages, "{output}");
        for line in 2..=30 {
            assert!(text.contains(&format!("{line}. Rule\n")), "{line}: {text}");
        }
        assert!(text.contains("word     end\n"), "{text}");
        let (first, _) = text.split_once(page).unwrap();
        assert!(
            first.contains("\n10. Rule\n") && !first.contains("11. Rule"),
            "{first}"
        );
    }
}
