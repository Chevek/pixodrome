//! `pixodrome-cli` with what only belongs to the user, from end to end on a simulated computer:
//! no password and no system update for it alone, and one report with what root does.

mod harness;

use harness::fake_computer::fake_machine::FakeMachine;
use harness::fake_computer::{Build, Execution, FakeComputer};
use harness::{run_apply, run_command};
use pixodrome_application::update::scheduled::SCHEDULED;
use pixodrome_cli::Exit;
use pixodrome_engine::{EXPECTED_RESTART, INSTALLED_CATALOGUE};
use serde_json::{Value, json};

/// The launcher and its theme only touch the home directory.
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
check = "check launcher"
user_commands = "install launcher"
uninstall_summary = "Removes the launcher from your menu."
uninstall_user_commands = "remove launcher"
check_open = "is launcher open"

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

[[modification]]
id = "font-settings"
mode = "optional"
default = false
requires = ["fonts"]
title = "Font Settings"
windows = "Fonts"
summary = "Sets the fonts."
check = "check font-settings"
user_commands = "set fonts"
"#;

/// Nothing is there yet, and all succeeds.
fn computer() -> FakeComputer {
    let ids = ["fonts", "launcher", "theme", "font-settings"];
    let machine = FakeMachine::fedora("45", "GNOME").file(INSTALLED_CATALOGUE, CATALOGUE);
    let to_do = |machine: FakeMachine, id| machine.command(&format!("check {id}"), 1, "");
    let machine = ids.into_iter().fold(machine, to_do);
    let applied = |id| Execution::succeeds().changing(&format!("check {id}"), 0);
    FakeComputer::new(machine)
        .when_run("install fonts", applied("fonts"))
        .when_run_in_session("install launcher", applied("launcher").printing("ready"))
        .when_run_in_session("install theme", applied("theme"))
        .when_run_in_session("set fonts", applied("font-settings"))
}

/// The same, where root would refuse everything: the password is wrong, updates wait, and another
/// one is scheduled for the next restart.
fn computer_without_root() -> FakeComputer {
    let computer = computer().not_authorised(127).checking_updates(100);
    let update = "/var/lib/PackageKit/prepared-update\n";
    computer.machine.change_output(SCHEDULED, update);
    computer
}

fn add<'a>(ids: &[&'a str]) -> Vec<&'a str> {
    ids.iter().flat_map(|id| ["--add", *id]).collect()
}

/// The exit code, what comes after the question, and the error output.
fn apply(computer: &FakeComputer, ids: &[&str]) -> (Exit, String, String) {
    let (exit, output, errors) = run_apply(None, computer, &add(ids), "y\n");
    let (_, rest) = output.split_once("[y/N] \n").expect(&output);
    (exit, rest.to_owned(), errors)
}

#[test]
fn applies_what_only_belongs_to_the_user_without_root_nor_updates() {
    let computer = computer_without_root();

    let (exit, output, errors) = apply(&computer, &["launcher", "theme"]);

    let (report, log) = output.split_once("\nLog of this application: ").unwrap();
    assert_eq!(
        report,
        "\
[1/2] Game Launcher (1 left after it)
   | ready
   Result: applied

[2/2] Launcher Theme (0 left after it)
   Result: applied

Report:
- Game Launcher (launcher): applied
- Launcher Theme (theme): applied
"
    );
    // Root has no log of it.
    assert_eq!(log.lines().count(), 1, "{log}");
    assert_eq!((exit, errors.as_str()), (Exit::Success, ""));
    assert_eq!(
        computer.executed_in_session(),
        ["install launcher", "install theme"]
    );
}

/// The part of the output from the report on, without the logs.
fn report(output: &str) -> &str {
    let (_, report) = output.split_once("Report:\n").expect(output);
    let (report, _) = report.split_once("\nLog of this ").expect(output);
    report
}

#[test]
fn applies_with_root_what_needs_it_and_reports_the_whole_in_the_order_of_the_plan() {
    let computer = computer();

    let (exit, output, errors) = apply(&computer, &["launcher", "fonts", "font-settings"]);

    let (progress, logs) = output.split_once("\nLog of this application: ").unwrap();
    assert_eq!(
        progress,
        "\
[1/3] Fonts (2 left after it)
   Result: applied

[2/3] Game Launcher (1 left after it)
   | ready
   Result: applied

[3/3] Font Settings (0 left after it)
   Result: applied

Report:
- Fonts (fonts): applied
- Game Launcher (launcher): applied
- Font Settings (font-settings): applied
"
    );
    assert!(
        logs.contains("for an administrator: the last file"),
        "{logs}"
    );
    assert_eq!((exit, errors.as_str()), (Exit::Success, ""));
    assert_eq!(computer.executed(), ["install fonts"]);
    let [root] = &computer.root_logs()[..] else {
        panic!("not one log");
    };
    // Root knows nothing of the rest, and the user has the whole.
    assert!(!root.contains("launcher"), "{root}");
    let copy = &computer.copies()[0];
    for line in ["$ install launcher", "| ready", "$ set fonts"] {
        assert!(copy.contains(line), "{copy}");
    }
}

#[test]
fn the_system_updates_still_come_before_what_root_does() {
    let computer = computer().checking_updates(100);
    let ids = add(&["launcher", "fonts"]);
    let (exit, output, _) = run_apply(None, &computer, &[&ids[..], &["--yes"]].concat(), "");
    assert_eq!(exit, Exit::UpdatesFirst);
    assert!(output.contains("must be installed first"), "{output}");
    assert_eq!(computer.executed(), [""; 0]);
    assert_eq!(computer.executed_in_session(), [""; 0]);
}

/// The password is asked for before anything runs, even in the session.
#[test]
fn nothing_changes_without_the_password_that_a_part_needs() {
    let computer = computer().not_authorised(126);
    let (exit, _, errors) = apply_refused(&computer);
    assert_eq!(exit, Exit::NothingApplied);
    assert_eq!(
        errors,
        "You did not give the password. Nothing was changed.\n"
    );
    assert_eq!(computer.executed_in_session(), [""; 0]);
    assert_eq!(computer.copies(), [""; 0]);
}

fn apply_refused(computer: &FakeComputer) -> (Exit, String, String) {
    run_apply(None, computer, &add(&["launcher", "fonts"]), "y\n")
}

#[test]
fn a_failure_on_one_side_only_skips_what_needs_it_on_the_other() {
    let all = ["fonts", "launcher", "theme", "font-settings"];

    let failing = computer().when_run("install fonts", Execution::fails(1));
    let (exit, output, _) = apply(&failing, &all);
    assert_eq!(exit, Exit::Incomplete);
    assert_eq!(
        report(&output),
        "\
- Fonts (fonts): failed: one of its commands ended with the error 1
- Game Launcher (launcher): applied
- Launcher Theme (theme): applied
- Font Settings (font-settings): skipped, because this is not done: Fonts

Not everything is applied. Run this command again to see what remains.
"
    );
    let done = ["install launcher", "install theme"];
    assert_eq!(failing.executed_in_session(), done);

    let failing = computer().when_run_in_session("install launcher", Execution::fails(1));
    let (exit, output, _) = apply(&failing, &all);
    assert_eq!(exit, Exit::Incomplete);
    assert_eq!(
        report(&output),
        "\
- Fonts (fonts): applied
- Game Launcher (launcher): failed: one of its commands ended with the error 1
- Launcher Theme (theme): skipped, because this is not done: Game Launcher
- Font Settings (font-settings): applied

Not everything is applied. Run this command again to see what remains.
"
    );
}

/// As with root: the step in progress ends, and no other starts.
#[test]
fn ctrl_c_stops_after_the_step_in_progress() {
    let stopped = Execution::succeeds()
        .stopped_meanwhile()
        .changing("check launcher", 0);
    let computer = computer_without_root().when_run_in_session("install launcher", stopped);

    let (exit, output, _) = apply(&computer, &["launcher", "theme"]);

    assert_eq!(exit, Exit::Incomplete);
    let (progress, _) = output.split_once("\nReport:").unwrap();
    assert_eq!(
        progress,
        "\
[1/2] Game Launcher (1 left after it)

Stopping: Game Launcher is being finished, and nothing else will start. Do not turn off this \
         computer before the report.
   Result: applied
"
    );
    assert!(report(&output).starts_with(
        "- Game Launcher (launcher): applied\n- Launcher Theme (theme): not started\n"
    ));
    assert_eq!(computer.executed_in_session(), ["install launcher"]);
    assert!(computer.copies()[0].contains("stop-requested"));
}

#[test]
fn ctrl_c_during_the_commands_of_root_also_stops_what_comes_after_them() {
    let stopped = Execution::succeeds()
        .stopped_meanwhile()
        .changing("check fonts", 0);
    let computer = computer().when_run("install fonts", stopped);
    let (exit, output, _) = apply(&computer, &["fonts", "launcher"]);
    assert_eq!(exit, Exit::Incomplete);
    assert_eq!(output.matches("Stopping: ").count(), 1, "{output}");
    assert!(
        report(&output)
            .starts_with("- Fonts (fonts): applied\n- Game Launcher (launcher): not started\n")
    );
    assert_eq!(computer.executed_in_session(), [""; 0]);
}

#[test]
fn an_unwritable_log_is_told_without_naming_the_one_of_root() {
    let mut computer = computer_without_root();
    computer.machine = std::mem::take(&mut computer.machine)
        .env("XDG_STATE_HOME", None)
        .env("HOME", Some("/proc/nowhere"));
    let (exit, output, errors) = apply(&computer, &["launcher"]);
    assert_eq!(exit, Exit::Success);
    assert!(
        errors.starts_with("The log cannot be written: "),
        "{errors}"
    );
    assert!(errors.ends_with(". There will be none.\n"), "{errors}");
    assert!(
        output.ends_with("- Game Launcher (launcher): applied\n"),
        "{output}"
    );
}

/// The launcher is there, closed, and leaves without a word.
fn installed(computer: FakeComputer) -> FakeComputer {
    computer.machine.change_command("check launcher", 0, "");
    computer.machine.change_command("is launcher open", 1, "");
    let leaves = Execution::succeeds().changing("check launcher", 1);
    computer.when_run_in_session("remove launcher", leaves)
}

fn uninstall(computer: &FakeComputer, options: &[&str]) -> (Exit, String, String) {
    let arguments = [&["uninstall", "launcher"], options].concat();
    run_command(None, computer, &arguments, "y\n")
}

/// Not even an update scheduled for the next restart prevents it: no package changes.
#[test]
fn uninstalls_without_root_what_only_belongs_to_the_user() {
    let computer = installed(computer_without_root());

    let (exit, output, errors) = uninstall(&computer, &[]);

    let (output, log) = output
        .split_once("\nLog of this uninstallation: ")
        .expect(&errors);
    assert_eq!(
        output,
        "\
Game Launcher (launcher)
   What the commands do: Removes the launcher from your menu.
   In your session:
       remove launcher
   What stays: your own files and settings.

Uninstall Game Launcher? [y/N] 
Uninstalling Game Launcher
   Result: uninstalled

Report:
- Game Launcher (launcher): uninstalled
  Still on this computer: your own files and settings.
"
    );
    assert_eq!(log.lines().count(), 1, "{log}");
    assert_eq!((exit, errors.as_str()), (Exit::Success, ""));
    assert_eq!(computer.executed_in_session(), ["remove launcher"]);
}

#[test]
fn says_the_uninstallation_without_root_in_json() {
    let computer = installed(computer_without_root());
    let (exit, output, _) = uninstall(&computer, &["--json", "--yes"]);
    assert_eq!(exit, Exit::Success);
    let document: Value = serde_json::from_str(&output).unwrap();
    assert_eq!(
        document,
        json!({
            "format": 1,
            "result": "finished",
            "software": {
                "id": "launcher",
                "title": "Game Launcher",
                "summary": "Removes the launcher from your menu.",
                "commands": null,
                "removes": [],
                "user_commands": "remove launcher",
                "with": [],
                "kept": ["data"],
                "notices": [],
                "data": [],
            },
            "report": { "steps": [{ "id": "launcher", "outcome": { "code": "uninstalled" } }] },
        })
    );
}

#[test]
fn never_takes_the_success_of_the_session_for_an_uninstallation() {
    let computer = installed(computer_without_root());
    let computer = computer.when_run_in_session("remove launcher", Execution::succeeds());
    let (exit, output, _) = uninstall(&computer, &[]);
    assert_eq!(exit, Exit::Incomplete);
    assert_eq!(
        report(&output),
        "- Game Launcher (launcher): not uninstalled: its commands succeeded, but it is still on \
         this computer\n"
    );
}

/// Root would judge it again. Without it, the interface does.
#[test]
fn does_not_uninstall_what_was_opened_during_the_question() {
    let computer =
        installed(computer_without_root()).changing_before_an_answer("is launcher open", 0);
    let (exit, _, errors) = uninstall(&computer, &[]);
    assert_eq!(exit, Exit::NothingApplied);
    assert_eq!(
        errors,
        "Not uninstalled: launcher is open, perhaps without a window or by another user. Quit it, \
         then run this command again. Nothing was changed.\n"
    );
    assert_eq!(computer.executed_in_session(), [""; 0]);
}

/// Installed, for an uninstallation where root removes the packages, then the session what belongs
/// to the user.
fn installed_for_both() -> FakeComputer {
    let both = "uninstall_commands = \"remove packages\"\nuninstall_removes = [\"launcher\"]\n\
                uninstall_user_commands";
    let catalogue = CATALOGUE.replace("uninstall_user_commands", both);
    let mut computer = installed(computer());
    computer.machine = std::mem::take(&mut computer.machine).file(INSTALLED_CATALOGUE, &catalogue);
    let leaves = Execution::succeeds().transaction(&["E launcher 1-1"]);
    computer.when_run("remove packages", leaves)
}

/// After one password.
#[test]
fn an_uninstallation_can_need_both() {
    let computer = installed_for_both();
    let (exit, output, _) = uninstall(&computer, &[]);
    assert_eq!(exit, Exit::Success);
    assert!(
        report(&output).starts_with("- Game Launcher (launcher): uninstalled\n"),
        "{output}"
    );
    assert_eq!(computer.executed(), ["remove packages"]);
    assert_eq!(computer.executed_in_session(), ["remove launcher"]);
}

/// What root began is always finished, and the user knows it.
#[test]
fn ctrl_c_in_the_session_does_not_interrupt_what_root_began_to_uninstall() {
    let stopped = Execution::succeeds()
        .stopped_meanwhile()
        .changing("check launcher", 1);
    let computer = installed_for_both().when_run_in_session("remove launcher", stopped);
    let (exit, output, _) = uninstall(&computer, &[]);
    assert_eq!(exit, Exit::Success);
    let told = "\nStopping: Game Launcher is being finished, and nothing else will start. Do not \
                turn off this computer before the report.\n";
    assert!(output.contains(told), "{output}");
}

/// Root says it with its own report. Without root, the interface has to look by itself.
#[test]
fn proposes_no_restart_while_a_driver_is_being_built() {
    let expected = Ok(&br#"{"modifications":["fonts"]}"#[..]);
    let with_restart = || {
        let computer = computer_without_root();
        computer.machine.change_file(EXPECTED_RESTART, expected);
        computer
    };
    let (_, output, _) = apply(&with_restart(), &["launcher"]);
    assert!(output.contains("Restart now"), "{output}");

    let building = with_restart().building_a_driver(Build::NeverEnds);
    let (exit, output, _) = apply(&building, &["launcher"]);
    assert_eq!(exit, Exit::Success);
    assert!(output.contains("may still be in progress"), "{output}");
    assert!(!output.contains("Restart now"), "{output}");
}

#[test]
fn the_plan_shows_whose_commands_they_are() {
    let computer = computer();
    let plan = |options: &[&str]| {
        let arguments = [&["plan", "--add", "launcher"], options].concat();
        run_command(None, &computer, &arguments, "").1
    };
    let text = plan(&["--commands"]);
    assert!(
        text.contains("   In your session:\n       install launcher\n"),
        "{text}"
    );
    let document: Value = serde_json::from_str(&plan(&["--json"])).unwrap();
    let launcher = &document["retained"][0];
    assert_eq!(launcher["id"], "launcher");
    assert_eq!(launcher["commands"], json!(null));
    assert_eq!(launcher["user_commands"], "install launcher");
}

/// One of the two is enough, and it was already there.
#[test]
fn a_step_of_the_session_can_need_one_of_several() {
    let needs = "requires_any = [\"fonts\", \"launcher\"]\ntitle = \"Launcher Theme\"";
    let catalogue = CATALOGUE
        .replace("requires = [\"launcher\"]\n", "")
        .replace("title = \"Launcher Theme\"", needs);
    let mut computer = computer_without_root();
    computer.machine = std::mem::take(&mut computer.machine)
        .file(INSTALLED_CATALOGUE, &catalogue)
        .command("check fonts", 0, "");
    let (exit, output, _) = apply(&computer, &["theme"]);
    assert_eq!(exit, Exit::Success, "{output}");
    assert_eq!(computer.executed_in_session(), ["install theme"]);
}
