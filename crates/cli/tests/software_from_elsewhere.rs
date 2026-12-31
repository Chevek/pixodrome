//! Software that is there in a form that Pixodrome would not install, from end to end on a simulated
//! machine: it is reported, and only replaced once the user asks for the other one.

mod harness;

use harness::fake_computer::fake_machine::FakeMachine;
use harness::fake_computer::{Execution, FakeComputer};
use harness::{run_apply, run_command};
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

[[leftover]]
id = "old-studio"
title = "Studio of Fedora"
explanation = "If you ask for the other one, this one leaves with its plugins. Your settings stay in ~/.config/studio."
check = "check old studio"
replaced_on_request_by = ["studio"]
"#;

/// The one of Fedora is there, if its check ends with 0.
fn computer(old: i32) -> FakeComputer {
    let machine = FakeMachine::fedora("45", "GNOME")
        .file(INSTALLED_CATALOGUE, CATALOGUE)
        .command("check studio", 1, "")
        .command("check old studio", old, "");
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
