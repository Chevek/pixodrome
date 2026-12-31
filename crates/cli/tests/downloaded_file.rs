//! `pixodrome-cli` with software whose file only the user can download, from end to end on a
//! simulated computer. No page is ever opened for real.

mod harness;

use harness::fake_computer::fake_machine::FakeMachine;
use harness::fake_computer::{Execution, FakeComputer};
use harness::{run_apply, run_command};
use pixodrome_application::update::flatpaks::Installation;
use pixodrome_cli::Exit;
use pixodrome_engine::INSTALLED_CATALOGUE;
use serde_json::{Value, json};

const CATALOGUE: &str = r#"
format = 1

[[modification]]
id = "fonts"
mode = "optional"
default = false
title = "Fonts"
windows = "Fonts"
summary = "Installs fonts."
check = "check fonts"
commands = "install fonts"

[[modification]]
id = "launcher"
mode = "optional"
default = false
category = "software"
title = "Game Launcher"
windows = "Game Launcher"
summary = "Puts the launcher in your menu."
guided = "downloaded-file"
file_page = "https://launcher.example/"
file_names = ["Launcher*.AppImage", "launcher*.appimage"]
check_file = "check file"
check = "check launcher"
user_commands = "install launcher"
uninstall_summary = "Removes the launcher from your menu."
uninstall_user_commands = "remove launcher"

[[modification]]
id = "theme"
mode = "optional"
default = false
requires = ["launcher"]
title = "Launcher Theme"
windows = "None"
summary = "Changes the colors of the launcher."
check = "check theme"
user_commands = "install theme"
"#;

/// Nothing is there yet, and all succeeds.
fn computer() -> FakeComputer {
    let ids = ["fonts", "launcher", "theme"];
    let machine = FakeMachine::fedora("45", "GNOME").file(INSTALLED_CATALOGUE, CATALOGUE);
    let to_do = |machine: FakeMachine, id| machine.command(&format!("check {id}"), 1, "");
    let applied = |id| Execution::succeeds().changing(&format!("check {id}"), 0);
    FakeComputer::new(ids.into_iter().fold(machine, to_do))
        .when_run("install fonts", applied("fonts"))
        .when_run_in_session("install launcher", applied("launcher"))
        .when_run_in_session("install theme", applied("theme"))
}

#[test]
fn the_plan_says_that_the_user_downloads_the_file_and_where() {
    let computer = computer();
    let plan = |options: &[&str]| {
        let arguments = [&["plan", "--add", "launcher"], options].concat();
        run_command(None, &computer, &arguments, "").1
    };
    let text = plan(&[]);
    assert!(
        text.contains(
            "   Guided step: you download its file yourself, and Pixodrome asks for it just before \
             applying. Official page: https://launcher.example/\n"
        ),
        "{text}"
    );
    let document: Value = serde_json::from_str(&plan(&["--json"])).unwrap();
    let launcher = &document["retained"][0];
    assert_eq!(launcher["guided"], true);
    assert_eq!(
        launcher["guided_step"],
        json!({
            "code": "downloaded-file",
            "page": "https://launcher.example/",
            "names": ["Launcher*.AppImage", "launcher*.appimage"],
            "license": null,
        })
    );
}

fn add<'a>(ids: &[&'a str], options: &[&'a str]) -> Vec<&'a str> {
    let added = ids.iter().flat_map(|id| ["--add", *id]);
    added.chain(options.iter().copied()).collect()
}

/// The part of the output from the report on, without the logs.
fn report(output: &str) -> &str {
    let (_, report) = output.split_once("Report:\n").expect(output);
    let (report, _) = report.split_once("\nLog of this ").expect(output);
    report
}

#[test]
fn yes_asks_nothing_and_leaves_out_what_needs_the_file() {
    let computer = computer();

    let options = add(&["fonts", "launcher", "theme"], &["--yes"]);
    let (exit, output, errors) = run_apply(None, &computer, &options, "");

    assert_eq!(
        report(&output),
        "\
- Fonts (fonts): applied
- Game Launcher (launcher): skipped: only you can download the file that it needs, and none was given
- Launcher Theme (theme): skipped, because this is not done: Game Launcher

Not everything is applied. Run this command again to see what remains.
"
    );
    assert!(
        output.contains(
            "\nLeft out: Game Launcher, Launcher Theme.\nOnly you can download the file of Game \
             Launcher, from https://launcher.example/\n--yes asks for nothing: to give a file, run \
             this command again without it.\n"
        ),
        "{output}"
    );
    assert_eq!((exit, errors.as_str()), (Exit::Incomplete, ""));
    assert_eq!(computer.executed_in_session(), [""; 0]);
}

const PAGE: &str = "https://launcher.example/";
const DOWNLOADED: &str = "/home/alice/Téléchargements/Launcher-2.AppImage";
const OLDER: &str = "/home/alice/Téléchargements/Launcher-1.AppImage";

const FIND: &str = "/usr/libexec/pixodrome/pixodrome-downloaded-file find 'Launcher*.AppImage' \
                    'launcher*.appimage'";

/// What the downloads folder holds, as [`FIND`] says it: the most recent first.
fn found(paths: &[&str]) -> String {
    paths.iter().map(|path| format!("1.0\0{path}\0")).collect()
}

/// This path leads to a file or not, as the script says, then the check of the catalogue answers.
fn judged(machine: &FakeMachine, path: &str, script: i32, check: (i32, &str)) {
    let judge = format!("/usr/libexec/pixodrome/pixodrome-downloaded-file judge '{path}'");
    machine.change_command(&judge, script, "");
    let check_file = format!("export DOWNLOADED_FILE='{path}'\ncheck file");
    machine.change_command(&check_file, check.0, "");
    machine.print_also(&check_file, check.1);
}

fn with_downloads(paths: &[&str]) -> FakeComputer {
    let computer = computer();
    computer.machine.change_output(FIND, &found(paths));
    for path in paths {
        judged(&computer.machine, path, 0, (0, ""));
    }
    computer
}

fn apply(computer: &FakeComputer, ids: &[&str], answers: &str) -> (Exit, String) {
    let (exit, output, errors) = run_apply(None, computer, &add(ids, &[]), answers);
    assert_eq!(errors, "");
    (exit, output)
}

/// From the question about the file on.
fn questions(output: &str) -> &str {
    let start = output.find("\nGame Launcher needs a file").expect(output);
    &output[start..]
}

#[test]
fn proposes_the_most_recent_download_and_gives_it_to_the_commands_of_the_session_only() {
    let computer = with_downloads(&[DOWNLOADED, OLDER]);

    let (exit, output) = apply(&computer, &["fonts", "launcher", "theme"], "y\ny\n");

    let (asked, rest) = questions(&output).split_once("[y/N] ").unwrap();
    assert_eq!(
        asked,
        "
Game Launcher needs a file that only you can download.
   Official page: https://launcher.example/
   Nothing proves where a file comes from: check that your browser shows this address.

Found in your downloads folder: /home/alice/Téléchargements/Launcher-2.AppImage
  y: use this file
  the path of a file: use that one
  l: look in the downloads folder again
  o: open the official page
  Enter: go on without Game Launcher
Your answer: \n
Apply 3 changes to this computer? "
    );
    // Nothing is asked after that.
    assert!(!rest.contains('?'), "{rest}");
    assert_eq!(exit, Exit::Success);
    assert_eq!(
        computer.executed_in_session(),
        ["install launcher", "install theme"]
    );
    assert_eq!(computer.given_files(), [Some(DOWNLOADED.to_owned()), None]);
    assert_eq!(computer.executed(), ["install fonts"]);
    let logs = [computer.root_logs(), computer.copies()].concat();
    assert_eq!(logs.len(), 2);
    for log in logs {
        assert!(!log.contains("Launcher-2"), "{log}");
    }
    // There already: no page is needed.
    assert_eq!(computer.opened_pages(), [""; 0]);
}

#[test]
fn opens_the_official_page_when_nothing_is_downloaded_yet() {
    let computer = with_downloads(&[]);
    let (_, output) = apply(&computer, &["launcher"], "l\no\n\n");
    let output = questions(&output);
    assert_eq!(computer.opened_pages(), [PAGE, PAGE]);
    let told = "   The page opens in your browser. Download the file, then come back here.\n";
    assert_eq!(output.matches(told).count(), 2, "{output}");
    let none = "\nNo such file in your downloads folder yet.\n  the path of a file: use that one\n";
    assert_eq!(output.matches(none).count(), 3, "{output}");
}

#[test]
fn looks_again_once_the_file_is_downloaded() {
    let computer = with_downloads(&[]);
    judged(&computer.machine, DOWNLOADED, 0, (0, ""));
    let computer = computer.printing_before_an_answer(FIND, &found(&[DOWNLOADED]));
    let (exit, _) = apply(&computer, &["launcher"], "l\ny\ny\n");
    assert_eq!(exit, Exit::Success);
    assert_eq!(computer.given_files(), [Some(DOWNLOADED.to_owned())]);
}

/// Nothing has changed yet, and the question comes back.
#[test]
fn a_wrong_file_is_refused_with_its_reason_before_any_change() {
    let computer = with_downloads(&[DOWNLOADED, OLDER]);
    judged(
        &computer.machine,
        DOWNLOADED,
        0,
        (1, "reading\nit is not complete: download it again\n"),
    );
    let (exit, output) = apply(&computer, &["launcher"], "y\ny\nn\n");
    let refusal = "This file cannot be used: it is not complete: download it again. Nothing was \
                   changed.\n";
    assert!(output.contains(refusal), "{output}");
    // The same one would be refused again.
    let (_, rest) = output.split_once(refusal).unwrap();
    let next = format!("\nFound in your downloads folder: {OLDER}\n");
    assert!(rest.starts_with(&next), "{rest}");
    assert!(rest.contains("Apply 1 change to this computer?"), "{rest}");
    assert_eq!(exit, Exit::NothingApplied);
    assert_eq!(computer.executed_in_session(), [""; 0]);
    assert_eq!(computer.copies(), [""; 0]);
}

/// DNF finds nothing to update, but the Flatpaks of the user are already updated.
#[test]
fn a_wrong_file_does_not_hide_the_flatpaks_updated_before_it() {
    let computer = with_downloads(&[DOWNLOADED])
        .with_updates(Execution::succeeds().transaction(&[]))
        .with_flatpaks(Installation::User, Execution::succeeds());
    judged(&computer.machine, DOWNLOADED, 0, (1, "it is not complete"));
    let (_, output) = apply(&computer, &["fonts", "launcher"], "y\ny\n\nn\n");
    let refusal = "This file cannot be used: it is not complete. No system package was changed, \
                   but Flatpak applications may already be updated.\n";
    assert!(output.contains(refusal), "{output}");
}

#[test]
fn a_refused_file_is_proposed_again_once_it_has_changed() {
    let computer = with_downloads(&[DOWNLOADED]);
    judged(&computer.machine, DOWNLOADED, 0, (1, "it is not complete"));
    let again = format!("2.0\0{DOWNLOADED}\0");
    let same = apply(&computer, &["launcher"], "y\n\n").1;
    assert_eq!(same.matches("Found in your").count(), 1, "{same}");
    let computer = computer.printing_before_an_answer(FIND, &again);
    let other = apply(&computer, &["launcher"], "y\n\n").1;
    assert_eq!(other.matches("Found in your").count(), 2, "{other}");
}

#[test]
fn says_why_a_path_gives_no_file() {
    for (script, check, why) in [
        (10, (0, ""), "there is no file there, or you cannot see it"),
        (11, (0, ""), "it is not a file, but a folder for example"),
        (12, (0, ""), "you do not have the right to read it"),
        (0, (1, ""), "it is not the right file"),
        (0, (126, ""), "Pixodrome could not check it, "),
        (127, (0, ""), "Pixodrome could not check it, "),
    ] {
        let computer = with_downloads(&[]);
        judged(&computer.machine, "/mnt/file", script, check);
        let (_, output) = apply(&computer, &["launcher"], "/mnt/file\n");
        let refusal = format!("This file cannot be used: {why}");
        assert!(output.contains(&refusal), "{script} {check:?}: {output}");
        assert_eq!(computer.executed_in_session(), [""; 0]);
    }
}

/// Typed, or dropped on the terminal, which puts it between quotes.
#[test]
fn the_user_can_give_the_path_of_a_file_kept_elsewhere() {
    let elsewhere = "/home/alice/Mes jeux/Launcher.AppImage";
    for typed in [
        elsewhere,
        "~/Mes jeux/Launcher.AppImage",
        "'/home/alice/Mes jeux/Launcher.AppImage'",
        "\"/home/alice/Mes jeux/Launcher.AppImage\"",
    ] {
        let mut computer = with_downloads(&[DOWNLOADED]);
        judged(&computer.machine, elsewhere, 0, (0, ""));
        computer.machine = std::mem::take(&mut computer.machine).env("HOME", Some("/home/alice"));
        let (exit, output) = apply(&computer, &["launcher"], &format!("{typed}\ny\n"));
        assert_eq!(exit, Exit::Success, "{typed}: {output}");
        assert_eq!(computer.given_files(), [Some(elsewhere.to_owned())]);
    }
}

/// In a console, by SSH, or without a program for it.
#[test]
fn shows_the_address_alone_where_no_page_can_open() {
    let console = |machine: FakeMachine| machine.env("XDG_CURRENT_DESKTOP", None);
    for change in [console, FakeMachine::by_ssh] {
        let mut computer = with_downloads(&[]);
        computer.machine = change(std::mem::take(&mut computer.machine));
        let (_, output) = apply(&computer, &["launcher"], "");
        let output = questions(&output);
        assert!(output.contains("   Official page: https://launcher.example/\n"));
        assert!(!output.contains("open the official page"), "{output}");
        assert_eq!(computer.opened_pages(), [""; 0]);
    }
    let computer = with_downloads(&[]).without_browser();
    let (_, output) = apply(&computer, &["launcher"], "");
    let told = "   The page could not be opened: open it yourself in your browser.\n";
    assert!(output.contains(told), "{output}");
}

/// Enter, or nobody to answer.
#[test]
fn without_the_file_the_rest_goes_on() {
    for (answers, exit) in [("\ny\n", Exit::Incomplete), ("n\ny\n", Exit::Incomplete)] {
        let computer = with_downloads(&[DOWNLOADED]);
        let (found, output) = apply(&computer, &["fonts", "launcher", "theme"], answers);
        assert_eq!(found, exit);
        assert!(
            output.contains(
                "\nLeft out: Game Launcher, Launcher Theme.\n\nApply 1 change to this computer?"
            ),
            "{output}"
        );
        assert!(report(&output).starts_with(
            "- Fonts (fonts): applied\n- Game Launcher (launcher): skipped: only you can download \
             the file that it needs, and none was given\n- Launcher Theme (theme): skipped, because \
             this is not done: Game Launcher\n"
        ));
        assert_eq!(computer.executed(), ["install fonts"]);
        assert_eq!(computer.executed_in_session(), [""; 0]);
    }
}

#[test]
fn alone_and_without_its_file_only_the_report_remains() {
    let computer = with_downloads(&[DOWNLOADED]);
    let (exit, output) = apply(&computer, &["launcher"], "");
    assert_eq!(exit, Exit::Incomplete);
    assert!(!output.contains("Apply "), "{output}");
    assert!(report(&output).starts_with("- Game Launcher (launcher): skipped"));
    assert_eq!(computer.executed_in_session(), [""; 0]);
}

/// The updates of the system come first, and the file only once the computer is back.
#[test]
fn the_question_comes_after_the_restart_that_installs_the_updates() {
    let transaction = Execution::succeeds().transaction(&["U glibc 2-1", "O glibc 1-1"]);
    let computer = with_downloads(&[DOWNLOADED]).with_updates(transaction);
    let ids = ["fonts", "launcher"];
    let (_, output) = apply(&computer, &ids, "y\ny\n");
    assert!(!output.contains("needs a file"), "{output}");
    computer.start_again();
    let (exit, output, _) = run_apply(None, &computer, &["--resume"], "y\ny\n");
    assert!(questions(&output).contains("Apply 2 changes"), "{output}");
    assert_eq!(exit, Exit::Success, "{output}");
    assert_eq!(computer.given_files(), [Some(DOWNLOADED.to_owned())]);
}

/// The launcher is there, but its entry in the menu is not.
fn incomplete() -> FakeComputer {
    let in_place = "check = \"check launcher\"\ncheck_in_place = \"find launcher\"";
    let catalogue = CATALOGUE.replace("check = \"check launcher\"", in_place);
    let mut computer = with_downloads(&[DOWNLOADED]);
    computer.machine = std::mem::take(&mut computer.machine)
        .file(INSTALLED_CATALOGUE, &catalogue)
        .command("find launcher", 0, "");
    computer
}

/// With `--yes` too: there is nothing to give.
#[test]
fn what_is_missing_around_the_file_is_repaired_without_asking_for_it_again() {
    for (options, answers) in [(&[][..], "y\n"), (&["--yes"], "")] {
        let computer = incomplete();
        let options = add(&["launcher", "theme"], options);
        let (exit, output, errors) = run_apply(None, &computer, &options, answers);
        assert_eq!((exit, errors.as_str()), (Exit::Success, ""), "{output}");
        assert!(!output.contains("needs a file"), "{output}");
        assert!(!output.contains("Left out"), "{output}");
        assert_eq!(
            computer.executed_in_session(),
            ["install launcher", "install theme"]
        );
        assert_eq!(computer.given_files(), [None, None]);
        let told = "   Incomplete: a part of it is missing. Its commands put it back, and its file \
                    is already there: Pixodrome does not ask for it.\n";
        assert_eq!(output.matches(told).count(), 1, "{output}");
        assert!(!output.contains("Guided step"), "{output}");
    }
}

#[test]
fn the_plan_says_that_the_file_is_already_there() {
    for (computer, incomplete) in [(incomplete(), true), (computer(), false)] {
        for (list, options) in [
            ("retained", &["plan", "--json", "--add", "launcher"][..]),
            ("excluded", &["plan", "--json"]),
        ] {
            let output = run_command(None, &computer, options, "").1;
            let document: Value = serde_json::from_str(&output).unwrap();
            let mut entries = document[list].as_array().unwrap().iter();
            let launcher = entries.find(|entry| entry["id"] == "launcher").unwrap();
            assert_eq!(launcher["incomplete"], incomplete, "{list}");
        }
    }
}
