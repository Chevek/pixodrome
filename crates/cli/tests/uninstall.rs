//! `pixodrome-cli uninstall` from end to end, with the real root helper on a simulated
//! machine: what leaves, what stays, what is refused, and every default.

mod harness;

use harness::fake_computer::fake_machine::FakeMachine;
use harness::fake_computer::{Build, Execution, FakeComputer};
use harness::{run_apply, run_command};
use pixodrome_application::update::scheduled::SCHEDULED;
use pixodrome_cli::Exit;
use pixodrome_engine::INSTALLED_CATALOGUE;
use serde_json::{Value, json};

const CATALOGUE: &str = r#"
format = 1

[[modification]]
id = "fonts"
mode = "auto"
title = "Fonts"
windows = "Fonts"
summary = "Installs fonts."
check = "check fonts"
commands = "install fonts"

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
uninstall_removes = ["game", "game-menu"]
check_open = "is game open"
"#;

/// The store is installed and closed, whoever installed it. The state of the rest does not matter:
/// asking for it would panic.
fn computer() -> FakeComputer {
    with(CATALOGUE)
}

fn with(catalogue: &str) -> FakeComputer {
    let machine = FakeMachine::fedora("45", "GNOME")
        .file(INSTALLED_CATALOGUE, catalogue)
        .command("check fonts", 1, "")
        .command("check game", 0, "")
        .command("is game open", 1, "");
    let leaves = Execution::succeeds()
        .transaction(&["E game 1-1", "E game-menu 1-1"])
        .changing("check game", 1);
    FakeComputer::new(machine).when_run("remove game", leaves)
}

fn uninstall(computer: &FakeComputer, arguments: &[&str], answer: &str) -> (Exit, String, String) {
    let arguments = [&["uninstall"], arguments].concat();
    run_command(None, computer, &arguments, answer)
}

const BEFORE: &str = "\
Game Store (game)
   What the commands do: Removes the store.
   As administrator:
       remove game
   Packages that leave, if they are there: game, game-menu. If any other one would leave too, nothing is done.
   What stays: your own files and settings, and the other packages that came with it, such as \
libraries, even if nothing else needs them.
";
const QUESTION: &str = "\nUninstall Game Store? [y/N] ";

#[test]
fn uninstalls_software_from_the_question_to_the_report() {
    let computer = computer();

    let (exit, output, errors) = uninstall(&computer, &["game"], "y\n");

    let (before, rest) = output.split_once(QUESTION).unwrap();
    assert_eq!(before, BEFORE);
    let (report, logs) = rest.split_once("\nLog of this uninstallation: ").unwrap();
    assert_eq!(
        report,
        "
Uninstalling Game Store
   DNF transaction:
   - remove game.x86_64 1-1
   - remove game-menu.x86_64 1-1
   Result: uninstalled

Report:
- Game Store (game): uninstalled
  Still on this computer: your own files and settings, and the other packages that came with it, \
such as libraries, even if nothing else needs them.
"
    );
    // Nothing comes after the logs: no restart is proposed.
    assert!(
        logs.ends_with("the last file of /var/log/pixodrome\n"),
        "{logs}"
    );
    assert_eq!((exit, errors.as_str()), (Exit::Success, ""));
    assert_eq!(computer.executed(), ["remove game"]);
    for log in [computer.root_logs(), computer.copies()] {
        assert!(log[0].contains(r#""code":"uninstalled""#), "{log:?}");
    }
}

#[test]
fn uninstalls_nothing_without_a_yes() {
    for answer in ["\n", "", "n\n", "no\n", "what\n"] {
        let computer = computer();
        let (exit, output, errors) = uninstall(&computer, &["game"], answer);
        let expected = format!("{BEFORE}{QUESTION}\nNothing was changed.\n");
        assert_eq!(
            (exit, output),
            (Exit::NothingApplied, expected),
            "{answer:?}"
        );
        assert_eq!(errors, "");
        assert_eq!(computer.executed(), [""; 0]);
        assert_eq!(computer.copies(), [""; 0]);
    }
}

#[test]
fn asks_only_for_the_password_with_yes() {
    let computer = computer();
    let (exit, output, _) = uninstall(&computer, &["game", "--yes"], "");
    assert_eq!(exit, Exit::Success);
    assert!(!output.contains("[y/N]"), "{output}");
    assert_eq!(computer.executed(), ["remove game"]);
}

/// Before the question, so before the password: the helper is never started.
#[test]
fn says_why_software_cannot_be_uninstalled() {
    let check = |check: &str, code| {
        let computer = computer().not_authorised(127);
        computer.machine.change_command(check, code, "");
        computer
    };
    let scheduled = || {
        let computer = computer().not_authorised(127);
        let update = "/var/lib/PackageKit/prepared-update\n";
        computer.machine.change_output(SCHEDULED, update);
        computer
    };
    for (computer, id, exit, why) in [
        (
            check("check game", 1),
            "game",
            Exit::NothingApplied,
            "game is not installed",
        ),
        (
            check("check game", 127),
            "game",
            Exit::NothingApplied,
            "whether game is installed is undetermined, checking it needs a tool that is not \
             installed",
        ),
        (
            check("is game open", 0),
            "game",
            Exit::NothingApplied,
            "game is open, perhaps without a window or by another user. Quit it, then run this \
             command again",
        ),
        (
            check("is game open", 127),
            "game",
            Exit::NothingApplied,
            "whether game is open is undetermined, checking it needs a tool that is not installed",
        ),
        (
            scheduled(),
            "game",
            Exit::NothingApplied,
            "an update is already scheduled for the next restart. Restart this computer, then \
             run this command again",
        ),
        (
            computer(),
            "fonts",
            Exit::WrongUsage,
            "fonts is not software: Pixodrome cannot uninstall it",
        ),
        (
            computer(),
            "nothing",
            Exit::WrongUsage,
            "the installed catalogue has no commands for nothing",
        ),
    ] {
        let expected = format!("Not uninstalled: {why}. Nothing was changed.\n");
        let answered = uninstall(&computer, &[id], "y\n");
        assert_eq!(answered, (exit, String::new(), expected));
    }
}

#[test]
fn the_root_helper_judges_again_and_says_why() {
    let reopened = computer().already_applying();
    let (exit, _, errors) = uninstall(&reopened, &["game"], "y\n");
    assert_eq!(exit, Exit::NothingApplied);
    assert_eq!(
        errors,
        "The administrator program refused to uninstall Game Store: Pixodrome is already changing \
         this computer or preparing updates, perhaps in another terminal. Wait for its end, then \
         run this command again. Nothing was changed.\n"
    );
    assert_eq!(reopened.executed(), [""; 0]);
    assert_eq!(reopened.copies(), [""; 0]);

    let (exit, _, errors) = uninstall(&computer().not_authorised(126), &["game"], "y\n");
    assert_eq!(exit, Exit::NothingApplied);
    assert_eq!(
        errors,
        "You did not give the password. Nothing was changed.\n"
    );
}

#[test]
fn keeps_software_that_another_package_needs() {
    let needed = Execution::succeeds()
        .transaction(&["E game 1-1", "E game-session 2-1"])
        .changing("check game", 1);
    let computer = computer().when_run("remove game", needed);

    let (exit, output, _) = uninstall(&computer, &["game"], "y\n");

    assert_eq!(exit, Exit::Incomplete);
    let why = "- Game Store (game): not uninstalled: DNF was blocked, as other packages need it \
               and would have left with it: game-session\n";
    assert!(output.contains(why), "{output}");
    assert!(output.contains("(NOT EXPECTED)"), "{output}");
    assert!(!output.contains("Still on this computer"), "{output}");
}

#[test]
fn never_takes_the_success_of_the_commands_for_an_uninstallation() {
    for (code, exit, result) in [
        (
            0,
            Exit::Incomplete,
            "not uninstalled: its commands succeeded, but it is still on this computer",
        ),
        (
            127,
            Exit::Incomplete,
            "not confirmed: its commands succeeded, but its result is undetermined, checking it \
             needs a tool that is not installed",
        ),
    ] {
        let leaves = Execution::succeeds().changing("check game", code);
        let computer = computer().when_run("remove game", leaves);
        let (found, output, _) = uninstall(&computer, &["game"], "y\n");
        assert_eq!(found, exit);
        let line = format!("- Game Store (game): {result}\n");
        assert!(output.contains(&line), "{output}");
    }
}

#[test]
fn is_not_interrupted_in_the_middle() {
    let (exit, _, errors) = uninstall(&computer().killed_after(2), &["game"], "y\n");
    assert_eq!(exit, Exit::Incomplete);
    assert_eq!(
        errors,
        "The administrator program ended without a report: Game Store may be only partly \
         uninstalled. Run this command again to see whether it is still there.\n"
    );
}

#[test]
fn explains_a_wrong_command() {
    for (arguments, why) in [
        (&[][..], "uninstall needs the identifier of the software"),
        (
            &["game", "fonts"],
            "uninstall takes only one identifier at a time",
        ),
        (&["game", "--add"], "unknown option \"--add\" for uninstall"),
    ] {
        let (exit, output, errors) = uninstall(&computer(), arguments, "");
        assert_eq!((exit, output.as_str()), (Exit::WrongUsage, ""));
        assert!(errors.starts_with(&format!("pixodrome-cli: {why}\n")));
    }
}

/// The same in JSON: its exit code and its document.
fn in_json(computer: &FakeComputer, arguments: &[&str]) -> (Exit, Value) {
    let arguments = [arguments, &["--json"]].concat();
    // Whatever is answered: nothing is asked.
    let (exit, output, errors) = uninstall(computer, &arguments, "y\n");
    assert_eq!(errors, "");
    (exit, serde_json::from_str(&output).unwrap())
}

#[test]
fn says_the_same_in_json() {
    let facts = |mut result: Value| {
        let software = json!({
            "id": "game",
            "title": "Game Store",
            "summary": "Removes the store.",
            "commands": "remove game",
            "removes": ["game", "game-menu"],
            "user_commands": null,
            "with": [],
            "kept": ["data", "libraries"],
            "notices": [],
            "data": [],
        });
        result["format"] = json!(1);
        result["software"] = software;
        result
    };
    let to_confirm = computer();
    assert_eq!(
        in_json(&to_confirm, &["game"]),
        (
            Exit::NothingApplied,
            facts(json!({ "result": "to-confirm" }))
        )
    );
    assert_eq!(to_confirm.executed(), [""; 0]);

    assert_eq!(
        in_json(&computer(), &["game", "--yes"]),
        (
            Exit::Success,
            facts(json!({
                "result": "finished",
                "report": { "steps": [{ "id": "game", "outcome": { "code": "uninstalled" } }] },
            }))
        )
    );
    let open = computer();
    open.machine.change_command("is game open", 0, "");
    assert_eq!(
        in_json(&open, &["game", "--yes"]),
        (
            Exit::NothingApplied,
            json!({
                "format": 1,
                "result": "refused",
                "software": null,
                "reasons": [{ "code": "software-open", "id": "game" }],
            })
        )
    );
    assert_eq!(
        in_json(&computer(), &["fonts"]),
        (
            Exit::WrongUsage,
            json!({
                "format": 1,
                "result": "refused",
                "software": null,
                "reasons": [{ "code": "not-software", "id": "fonts" }],
            })
        )
    );
    assert_eq!(
        in_json(&computer().already_applying(), &["game", "--yes"]),
        (
            Exit::NothingApplied,
            facts(json!({ "result": "refused", "reasons": [{ "code": "already-running" }] }))
        )
    );
    for (computer, exit, result) in [
        (
            computer().not_authorised(126),
            Exit::NothingApplied,
            "dismissed",
        ),
        (
            computer().not_authorised(127),
            Exit::NothingApplied,
            "not-authorised",
        ),
        (computer().killed_after(2), Exit::Incomplete, "interrupted"),
    ] {
        assert_eq!(
            in_json(&computer, &["game", "--yes"]),
            (exit, facts(json!({ "result": result })))
        );
    }
}

#[test]
fn needs_a_computer_and_a_catalogue_that_it_knows() {
    let old = FakeMachine::fedora("40", "GNOME").file(INSTALLED_CATALOGUE, CATALOGUE);
    let (exit, document) = in_json(&FakeComputer::new(old), &["game"]);
    assert_eq!(exit, Exit::UnsupportedMachine);
    assert_eq!(document["result"], "unsupported-machine");

    let (exit, document) = in_json(&with("format = 2"), &["game"]);
    assert_eq!(exit, Exit::InvalidCatalogue);
    assert_eq!(document["result"], "invalid-catalogue");
}

/// Neither the updates that wait, nor a driver that is being built, are its business.
#[test]
fn needs_no_update_first_and_waits_for_no_driver() {
    let computer = computer()
        .checking_updates(100)
        .building_a_driver(Build::NeverEnds);
    let (exit, output, _) = uninstall(&computer, &["game"], "y\n");
    assert_eq!(exit, Exit::Success);
    assert!(!output.contains("update"), "{output}");
    assert!(!output.contains("driver"), "{output}");
    assert_eq!(computer.executed(), ["remove game"]);
}

#[test]
fn a_plan_never_uninstalls_software() {
    for options in [&["--refuse", "game", "--yes"][..], &["--yes"]] {
        let computer = computer();
        computer.machine.change_command("check fonts", 0, "");
        let (_, output, _) = run_apply(None, &computer, options, "");
        assert!(output.contains("Nothing to apply."), "{output}");
        assert_eq!(computer.executed(), [""; 0]);
    }
}

/// It stays, but unlike the rest of the catalogue, the user can take it away.
#[test]
fn refusing_software_in_the_plan_says_how_to_uninstall_it() {
    let computer = computer();
    let plan = |options: &[&str]| {
        let arguments = [&["plan", "--refuse", "game"], options].concat();
        run_command(None, &computer, &arguments, "").1
    };
    let text = plan(&[]);
    assert!(
        text.contains(
            "Warning: you refused game, which is already installed. A plan never removes anything: \
             to uninstall it, run \"pixodrome-cli uninstall game\".\n"
        ),
        "{text}"
    );
    let document: Value = serde_json::from_str(&plan(&["--json"])).unwrap();
    let warning = json!({ "code": "installed-software-refused", "id": "game" });
    assert_eq!(document["warnings"], json!([warning]));
}
