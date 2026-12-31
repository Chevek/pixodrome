//! What `pixodrome-cli uninstall` says of the data of the user, before its question and in its
//! report, and what it refuses for them. With the real root helper on a simulated machine.

mod harness;

use std::io::ErrorKind;

use harness::fake_computer::fake_machine::FakeMachine;
use harness::fake_computer::{Execution, FakeComputer};
use harness::run_command;
use pixodrome_cli::Exit;
use pixodrome_engine::INSTALLED_CATALOGUE;
use serde_json::{Value, json};

const CATALOGUE: &str = r#"
format = 1

[[modification]]
id = "game"
mode = "optional"
default = false
category = "software"
title = "Game Store"
windows = "Game Store"
summary = "Installs the store."
check = "check game"
commands = "install game"
uninstall_summary = "Removes the store."
uninstall_commands = "remove game"
uninstall_removes = ["game"]
user_data = [
    { holds = "games and settings", path = "~/.local/share/Game" },
    { holds = "downloads", path = "~/.cache/game" },
    { holds = "games in its other folders", find = "list the folders" },
]
"#;

/// The command of the engine that looks for these places, already quoted.
macro_rules! places {
    ($quoted:literal) => {
        concat!(
            "/usr/libexec/pixodrome/pixodrome-user-data places ",
            $quoted
        )
    };
}

const SETTINGS: &str = places!("'~/.local/share/Game'");
const DOWNLOADS: &str = places!("'~/.cache/game'");
const FOLDERS: &str = "list the folders";

/// What it answers: each place, then where it really is.
fn found(places: &[(&str, &str)]) -> String {
    let places = places
        .iter()
        .map(|(path, real)| format!("{path}\0{real}\0"));
    places.collect()
}

fn size(path: &str) -> String {
    format!("/usr/libexec/pixodrome/pixodrome-user-data size '{path}'")
}

/// The store is installed. The user has games and settings of it, and nothing else.
fn computer() -> FakeComputer {
    with(CATALOGUE)
}

fn with(catalogue: &str) -> FakeComputer {
    let game = "/home/alice/.local/share/Game";
    let machine = FakeMachine::fedora("45", "GNOME")
        .file(INSTALLED_CATALOGUE, catalogue)
        .command("check game", 0, "")
        .printing_command(SETTINGS, &found(&[(game, game)]))
        .printing_command(DOWNLOADS, "")
        .printing_command(FOLDERS, "")
        .printing_command(&size(game), "161061273600\n");
    let leaves = Execution::succeeds()
        .transaction(&["E game 1-1"])
        .changing("check game", 1);
    FakeComputer::new(machine).when_run("remove game", leaves)
}

fn uninstall(computer: &FakeComputer, answer: &str) -> (Exit, String, String) {
    run_command(None, computer, &["uninstall", "game"], answer)
}

/// What is said of the data before the question, then in the report.
fn said(computer: &FakeComputer) -> [String; 2] {
    let (exit, output, errors) = uninstall(computer, "y\n");
    assert_eq!((exit, errors.as_str()), (Exit::Success, ""));
    let (before, rest) = output.split_once("\nUninstall Game Store? [y/N] ").unwrap();
    let (_, report) = rest.split_once("Report:\n").unwrap();
    [before, report].map(|text| {
        let lines = text.lines().filter(|line| line.starts_with("   - "));
        lines.map(|line| format!("{}\n", &line[5..])).collect()
    })
}

#[test]
fn says_where_the_data_stay_and_their_size_before_the_question_and_in_the_report() {
    // Nothing is said of the downloads and of the other folders: there are none.
    let expected = "games and settings, 150.0 GiB: /home/alice/.local/share/Game\n";
    let computer = computer();
    assert_eq!(said(&computer), [expected; 2]);
    // Where they are is the business of the user: root is told nothing of it.
    let logs = computer.root_logs();
    assert_eq!(logs.len(), 1);
    assert!(!logs[0].contains("/home/alice"), "{logs:?}");
}

/// A disk full of games, or a directory that the user cannot read.
#[test]
fn an_unknown_size_prevents_nothing() {
    let expected = "games and settings, size unknown: /home/alice/.local/share/Game\n";
    let game = size("/home/alice/.local/share/Game");
    for error in [ErrorKind::TimedOut, ErrorKind::PermissionDenied] {
        let mut computer = computer();
        computer.machine = computer.machine.failing_command(&game, error);
        assert_eq!(said(&computer), [expected; 2], "{error:?}");
    }
    let computer = computer();
    computer.machine.change_command(&game, 1, "");
    computer.machine.print_also(&game, "4096\n");
    assert_eq!(said(&computer), [expected; 2]);
}

/// The user chose them in the settings of the software, on other disks for example.
#[test]
fn says_each_place_once_and_finds_those_that_only_the_software_knows() {
    let computer = computer();
    let machine = &computer.machine;
    let folders = "/home/alice/.local/share/Game/games\n/mnt/it's big/Games\n/mnt/link\n";
    machine.change_output(FOLDERS, folders);
    machine.change_output(
        places!(r"'/home/alice/.local/share/Game/games' '/mnt/it'\''s big/Games' '/mnt/link'"),
        &found(&[
            (
                "/home/alice/.local/share/Game/games",
                "/home/alice/.local/share/Game/games",
            ),
            ("/mnt/it's big/Games", "/mnt/it's big/Games"),
            ("/mnt/link", "/mnt/it's big/Games"),
        ]),
    );
    machine.change_output(&size(r"/mnt/it'\''s big/Games"), "1073741824\n");
    let expected = "games and settings, 150.0 GiB: /home/alice/.local/share/Game\n\
                    games in its other folders, 1.0 GiB: /mnt/it's big/Games\n";
    assert_eq!(said(&computer), [expected; 2]);
}

/// Silence would mean that there are none.
#[test]
fn says_what_it_could_not_look_for() {
    let expected = "games and settings, 150.0 GiB: /home/alice/.local/share/Game\n\
                    perhaps games in its other folders: Pixodrome could not look for them\n";
    let computer = computer();
    computer.machine.change_command(FOLDERS, 2, "");
    assert_eq!(said(&computer), [expected; 2]);
}

/// The same in JSON.
fn in_json(computer: &FakeComputer) -> (Exit, Value) {
    let (exit, output, _) = run_command(None, computer, &["uninstall", "game", "--json"], "");
    (exit, serde_json::from_str(&output).unwrap())
}

#[test]
fn says_the_same_in_json() {
    let computer = computer();
    computer.machine.change_command(FOLDERS, 2, "");
    let downloads = "/home/alice/.cache/game";
    let there = found(&[(downloads, downloads)]);
    computer.machine.change_output(DOWNLOADS, &there);
    computer.machine.change_command(&size(downloads), 1, "");
    let (exit, document) = in_json(&computer);
    assert_eq!(exit, Exit::NothingApplied);
    assert_eq!(
        document["software"]["data"],
        json!([
            {
                "holds": "games and settings",
                "path": "/home/alice/.local/share/Game",
                "bytes": 161_061_273_600_u64,
            },
            { "holds": "downloads", "path": downloads, "bytes": null },
            { "holds": "games in its other folders", "path": null, "bytes": null },
        ])
    );
}

/// The commands erase a directory of their own, where the user may have put something.
fn erasing() -> FakeComputer {
    let erases = "uninstall_erases = [\"~/.local/share/Pixodrome/Game\"]\nuser_data = [";
    let computer = with(&CATALOGUE.replace("user_data = [", erases));
    let erased = "/home/alice/.local/share/Pixodrome/Game";
    let place = places!("'~/.local/share/Pixodrome/Game'");
    let machine = &computer.machine;
    machine.change_output(place, &found(&[(erased, erased)]));
    let leaves = Execution::succeeds()
        .transaction(&["E game 1-1"])
        .changing("check game", 1)
        .changing(place, 0);
    computer.when_run("remove game", leaves)
}

/// Before the question: the password is never asked.
#[test]
fn refuses_to_erase_what_holds_data() {
    let real = "/home/alice/.local/share/Pixodrome/Game";
    let inside = "/home/alice/.local/share/Pixodrome/Game/saves";
    for (path, place) in [
        (real, real),
        (inside, inside),
        // Links, in one direction and in the other.
        ("/home/alice/.cache/game", inside),
        (inside, "/mnt/games"),
    ] {
        let computer = erasing().not_authorised(127);
        computer
            .machine
            .change_output(DOWNLOADS, &found(&[(path, place)]));
        let refused = format!(
            "Not uninstalled: this would erase your own files in {path}. Move them elsewhere, then \
             run this command again. Nothing was changed.\n"
        );
        assert_eq!(
            uninstall(&computer, "y\n"),
            (Exit::NothingApplied, String::new(), refused)
        );
        let (exit, document) = in_json(&computer);
        assert_eq!(exit, Exit::NothingApplied);
        assert_eq!(
            document["reasons"],
            json!([{ "code": "would-erase-data", "id": "game", "path": path }])
        );
    }
}

#[test]
fn refuses_to_erase_without_knowing_where_the_data_are() {
    for unknown in [places!("'~/.local/share/Pixodrome/Game'"), FOLDERS] {
        let computer = erasing().not_authorised(127);
        computer.machine.change_command(unknown, 126, "");
        let refused = "Not uninstalled: whether uninstalling game would erase your own files is \
                       undetermined, its check could not run. Nothing was changed.\n";
        assert_eq!(
            uninstall(&computer, "y\n"),
            (Exit::NothingApplied, String::new(), refused.into())
        );
    }
}

#[test]
fn erases_what_holds_no_data() {
    // Next to it, with a name that starts the same.
    let next = "/home/alice/.local/share/Pixodrome/Games";
    let computer = erasing();
    computer
        .machine
        .change_output(DOWNLOADS, &found(&[(next, next)]));
    computer.machine.change_output(&size(next), "1024\n");
    let [before, _] = said(&computer);
    assert!(
        before.contains(&format!("downloads, 1.0 KiB: {next}\n")),
        "{before}"
    );
}

/// What the user would not guess, before the question then in the report. Some depends on the
/// computer: without an answer, nothing is said that may be false.
#[test]
fn says_what_else_the_uninstallation_changes() {
    let shortcuts = "The shortcuts of its games no longer work.";
    let service = "Its service stays.";
    let notices = format!(
        "uninstall_notices = [{{ says = \"{shortcuts}\" }}, {{ says = \"{service}\", check = \
         \"find service\" }}]\nuser_data = ["
    );
    for (found, expected) in [
        (0, &[shortcuts, service][..]),
        (1, &[shortcuts]),
        (126, &[shortcuts]),
    ] {
        let computer = with(&CATALOGUE.replace("user_data = [", &notices));
        computer.machine.change_command("find service", found, "");
        assert_eq!(in_json(&computer).1["software"]["notices"], json!(expected));
        let (_, output, _) = uninstall(&computer, "y\n");
        for (text, count) in [(shortcuts, 2), (service, if found == 0 { 2 } else { 0 })] {
            let line = format!("   {text}\n");
            assert_eq!(output.matches(&line).count(), count, "{found}: {output}");
        }
    }
}

/// Its menu entry is gone, or an uninstallation was interrupted: the rest can still leave.
#[test]
fn what_is_only_incomplete_is_uninstalled_too() {
    let in_place = "check = \"check game\"\ncheck_in_place = \"find game\"";
    let catalogue = CATALOGUE.replace("check = \"check game\"", in_place);
    for (found, after, exit) in [
        (0, 1, Exit::Success),
        // Its commands succeeded, but it did not leave.
        (0, 0, Exit::Incomplete),
        (1, 1, Exit::NothingApplied),
        (126, 126, Exit::NothingApplied),
    ] {
        let leaves = Execution::succeeds()
            .transaction(&["E game 1-1"])
            .changing("find game", after);
        let computer = with(&catalogue).when_run("remove game", leaves);
        computer.machine.change_command("check game", 1, "");
        computer.machine.change_command("find game", found, "");
        assert_eq!(uninstall(&computer, "y\n").0, exit, "{found} {after}");
    }
}

/// Its main file was cut or deleted, so nothing recognises it any more: what Pixodrome put away next
/// to it can still leave.
#[test]
fn what_it_put_away_leaves_even_if_the_software_is_broken() {
    const PUT_AWAY: &str = places!("'~/.local/share/Pixodrome/Game'");
    let broken = |leaves: Execution| {
        let computer = erasing().when_run("remove game", leaves);
        computer.machine.change_command("check game", 1, "");
        computer
    };
    let leaves = || Execution::succeeds().transaction(&["E game 1-1"]);
    let computer = broken(leaves().changing(PUT_AWAY, 0));
    let (exit, output, _) = uninstall(&computer, "y\n");
    assert_eq!(exit, Exit::Success, "{output}");
    assert!(output.contains("(game): uninstalled\n"), "{output}");

    // It is still there after the commands.
    let (exit, output, _) = uninstall(&broken(leaves()), "y\n");
    assert_eq!(exit, Exit::Incomplete, "{output}");

    let nothing = broken(leaves());
    nothing.machine.change_output(PUT_AWAY, "");
    let (exit, _, errors) = uninstall(&nothing, "y\n");
    let refused = "Not uninstalled: game is not installed. Nothing was changed.\n";
    assert_eq!((exit, errors.as_str()), (Exit::NothingApplied, refused));
}
