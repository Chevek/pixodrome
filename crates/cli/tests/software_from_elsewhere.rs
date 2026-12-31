//! Software that is there in a form that Pixodrome would not install, from end to end on a simulated
//! machine: it is reported, and only replaced once the user asks for the other one.

mod harness;

use harness::fake_computer::fake_machine::FakeMachine;
use harness::fake_computer::{Execution, FakeComputer};
use harness::{run_apply, run_command};
use pixodrome_application::update::scheduled::SCHEDULED;
use pixodrome_cli::Exit;
use pixodrome_engine::INSTALLED_CATALOGUE;
use serde_json::{Value, json};

const CATALOGUE: &str = r#"
format = 1

[[modification]]
id = "studio"
mode = "optional"
default = false
category = "software"
title = "Studio"
windows = "Studio"
summary = "Installs the studio."
check = "check studio"
commands = "install studio"
removes = ["old-studio", "old-studio-plugin"]
uninstall_summary = "Removes the studio."
uninstall_commands = "remove studio"
uninstall_removes = ["studio-library", "old-studio", "old-studio-plugin"]
uninstall_notices = [
    { says = "The one of Fedora leaves its settings in ~/.config/studio.", check = "check old studio" },
]
check_open = "is studio open"
afterwards = { explanation = "The studio can capture a game.", line = "CAPTURE=1 %command%" }

[[leftover]]
id = "old-studio"
title = "Studio of Fedora"
explanation = "If you ask for the other one, this one leaves with its plugins. Your settings stay in ~/.config/studio."
check = "check old studio"
replaced_on_request_by = ["studio"]
uninstalled_as = "studio"

[[leftover]]
id = "own-studio"
title = "Studio Installed for Your Account Only"
explanation = "Pixodrome leaves it as it is, and installs no second one."
check = "check own studio"
counts_as = "studio"
removed_with = "flatpak uninstall --user studio"
"#;

/// The one of Fedora is there, if its check ends with 0.
fn computer(old: i32) -> FakeComputer {
    let machine = FakeMachine::fedora("45", "GNOME")
        .file(INSTALLED_CATALOGUE, CATALOGUE)
        .command("check studio", 1, "")
        .command("check old studio", old, "")
        .command("check own studio", 1, "")
        .command("is studio open", 1, "");
    FakeComputer::new(machine)
}

fn plan(computer: &FakeComputer, options: &[&str]) -> Value {
    let arguments = [&["plan", "--json"], options].concat();
    let (_, output, errors) = run_command(None, computer, &arguments, "");
    assert_eq!(errors, "");
    serde_json::from_str(&output).unwrap()
}

#[test]
fn another_form_of_it_is_reported_and_stays_unless_the_user_asks() {
    let computer = computer(0);
    let plan = plan(&computer, &[]);
    assert_eq!(plan["retained"], json!([]));
    let studio = &plan["excluded"][0];
    assert_eq!(
        (&studio["reason"], &studio["other_reasons"]),
        (
            &json!({ "code": "leftover-in-place", "leftover": "old-studio" }),
            &json!([])
        )
    );
    let old = &plan["leftovers"][0];
    assert_eq!(old["outcome"], json!({ "code": "left-in-place" }));
    assert_eq!(
        old["reason"],
        json!({ "code": "only-on-request", "candidates": ["studio"] })
    );

    let (exit, output, _) = run_apply(None, &computer, &["--yes"], "");
    assert_eq!(exit, Exit::Success);
    assert!(output.contains("\nNothing to apply.\n"), "{output}");
    assert_eq!(computer.executed(), Vec::<String>::new());
}

/// What leaves, before the user agrees to it.
#[test]
fn replaces_it_on_request_after_saying_what_leaves() {
    let computer = computer(0).when_run(
        "install studio",
        Execution::succeeds()
            .changing("check studio", 0)
            .changing("check old studio", 1),
    );
    let (_, output, _) = run_apply(None, &computer, &["--add", "studio"], "n\n");
    let (before, _) = output.split_once("[y/N]").unwrap();
    assert!(
        before.contains(
            "- Studio of Fedora\n   \
                old-studio\n   \
                If you ask for the other one, this one leaves with its plugins. Your settings stay \
                in ~/.config/studio.\n   \
                Outcome: replaced by studio\n"
        ),
        "{before}"
    );
    assert_eq!(computer.executed(), Vec::<String>::new());

    let (exit, _, _) = run_apply(None, &computer, &["--add", "studio"], "y\n");
    assert_eq!(exit, Exit::Success);
    assert_eq!(computer.executed(), ["install studio"]);
    assert_eq!(plan(&computer, &[])["leftovers"], json!([]));
}

/// Nothing tells where it comes from: it is never replaced on a guess.
#[test]
fn what_nothing_tells_about_stays_unless_the_user_asks() {
    let plan = plan(&computer(126), &[]);
    assert_eq!(plan["retained"], json!([]));
    assert_eq!(
        plan["excluded"][0]["reason"],
        json!({ "code": "leftover-in-place", "leftover": "old-studio" })
    );
    let old = &plan["leftovers"][0];
    assert_eq!(old["outcome"], json!({ "code": "left-in-place" }));
    assert_eq!(old["reason"]["code"], "undetermined");
}

#[test]
fn it_is_no_longer_to_replace_once_the_other_one_is_there() {
    let computer = computer(0);
    computer.machine.change_command("check studio", 0, "");
    let plan = plan(&computer, &[]);
    let studio = &plan["excluded"][0];
    assert_eq!(studio["reason"], json!({ "code": "not-selected" }));
}

/// That of the user alone, which root cannot see. Not even a request brings a second one.
#[test]
fn one_that_the_user_installed_alone_counts_as_installed() {
    let computer = computer(1);
    computer.machine.change_command("check own studio", 0, "");
    let plan = plan(&computer, &["--add", "studio"]);
    let studio = &plan["retained"][0];
    assert_eq!(
        (&studio["id"], &studio["state"]),
        (&json!("studio"), &json!({ "code": "done" }))
    );
    let own = &plan["leftovers"][0];
    assert_eq!(own["id"], "own-studio");
    assert_eq!(own["reason"], json!({ "code": "only-reported" }));

    let (exit, output, _) = run_apply(None, &computer, &["--add", "studio", "--yes"], "");
    assert_eq!(exit, Exit::Success);
    assert!(output.contains("\nNothing to apply.\n"), "{output}");
    // It may not have what this line needs.
    assert!(!output.contains("%command%"), "{output}");
    assert_eq!(computer.executed(), Vec::<String>::new());
}

/// It may be there: the plan never says that nothing is.
#[test]
fn one_of_the_user_that_nothing_tells_about_leaves_the_state_undetermined() {
    let computer = computer(1);
    computer.machine.change_command("check own studio", 126, "");
    let state = &plan(&computer, &[])["excluded"][0]["state"];
    assert_eq!(state["code"], "undetermined");
    // The one that Pixodrome installs is there: the other one does not matter.
    computer.machine.change_command("check studio", 0, "");
    let state = &plan(&computer, &[])["excluded"][0]["state"];
    assert_eq!(state["code"], "done");
}

fn uninstall(computer: &FakeComputer, options: &[&str]) -> (Exit, String, String) {
    let arguments = [&["uninstall", "studio"], options].concat();
    run_command(None, computer, &arguments, "y\n")
}

/// The user does not have to know where it comes from.
#[test]
fn an_uninstallation_removes_the_one_of_fedora_too() {
    let leaves = Execution::succeeds()
        .transaction(&["E old-studio 1-1", "E old-studio-plugin 1-1"])
        .changing("check old studio", 1);
    let computer = computer(0).when_run("remove studio", leaves);
    let (exit, output, errors) = uninstall(&computer, &[]);
    assert_eq!((exit, errors.as_str()), (Exit::Success, ""));
    let (before, after) = output.split_once("Uninstall Studio? [y/N]").unwrap();
    for text in [before, after] {
        assert!(text.contains("leaves its settings in ~/.config/studio."));
        assert!(!text.contains("replace"), "{text}");
    }
    assert!(before.contains("old-studio, old-studio-plugin"), "{before}");
    assert!(after.contains("- Studio (studio): uninstalled"), "{after}");
    assert_eq!(computer.executed(), ["remove studio"]);

    let (exit, _, errors) = uninstall(&computer, &[]);
    assert_eq!(exit, Exit::NothingApplied);
    assert!(errors.contains("studio is not installed"), "{errors}");
}

/// The same refusals as for the one that Pixodrome installs, before any password.
#[test]
fn the_one_of_fedora_stays_where_the_other_one_would() {
    let refused = |computer: FakeComputer, expected: &str| {
        let computer = computer.not_authorised(127);
        let (exit, output, errors) = uninstall(&computer, &[]);
        assert_eq!((exit, output.as_str()), (Exit::NothingApplied, ""));
        assert!(errors.contains(expected), "{errors}");
        assert_eq!(computer.executed(), Vec::<String>::new());
    };
    let open = computer(0);
    open.machine.change_command("is studio open", 0, "");
    refused(open, "studio is open");
    // Nothing tells where it comes from.
    refused(
        computer(126),
        "whether studio is installed is undetermined, ",
    );
    let scheduled = computer(0);
    let update = "/var/lib/PackageKit/prepared-update\n";
    scheduled.machine.change_output(SCHEDULED, update);
    refused(scheduled, "an update is already scheduled");
}

/// The commands ended well, but it is still there.
#[test]
fn never_says_that_the_one_of_fedora_left_while_it_is_there() {
    let computer = computer(0).when_run("remove studio", Execution::succeeds());
    let (_, output, _) = uninstall(&computer, &[]);
    assert!(
        output.contains("its commands succeeded, but it is still on this computer"),
        "{output}"
    );
}

/// Never "not installed": the user sees it in the menu. Root does not touch it.
#[test]
fn an_uninstallation_names_the_one_of_the_user_and_says_how_it_leaves() {
    let computer = computer(1).not_authorised(127);
    computer.machine.change_command("check own studio", 0, "");
    let (title, command) = (
        "Studio Installed for Your Account Only",
        "flatpak uninstall --user studio",
    );
    let refused = format!(
        "Not uninstalled: studio is there in another form, that Pixodrome does not uninstall: \
         {title}. To remove it yourself, run \"{command}\". Nothing was changed.\n"
    );
    assert_eq!(
        uninstall(&computer, &[]),
        (Exit::NothingApplied, String::new(), refused)
    );
    let document: Value = serde_json::from_str(&uninstall(&computer, &["--json"]).1).unwrap();
    assert_eq!(
        document["reasons"],
        json!([{
            "code": "another-form",
            "id": "studio",
            "leftover": "own-studio",
            "title": title,
            "removed_with": command,
        }])
    );
    // One that Pixodrome uninstalls is there too, and leaves alone.
    for check in ["check old studio", "check studio"] {
        computer.machine.change_command(check, 0, "");
        let (_, output, _) = uninstall(&computer, &["--json"]);
        assert!(output.contains("to-confirm"), "{output}");
        computer.machine.change_command(check, 1, "");
    }
}
