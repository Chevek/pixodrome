//! Software made of several parts, from end to end on a simulated machine: a part that fails does
//! not prevent the software, is named, and comes with another application. Then what the user has
//! to know to use it.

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
summary = "Installs the studio with its plugins."
check = "check studio"
check_parts = "missing parts of studio"
commands = "install studio"
uninstall_summary = "Removes the studio."
uninstall_commands = "remove studio"
"#;

/// The studio is not there.
fn computer() -> FakeComputer {
    let machine = FakeMachine::fedora("45", "GNOME")
        .file(INSTALLED_CATALOGUE, CATALOGUE)
        .command("check studio", 1, "");
    FakeComputer::new(machine)
}

/// Its commands bring it, without these parts.
fn installing_without(parts: &str) -> Execution {
    Execution::succeeds()
        .making_say("check studio", "")
        .making_say("missing parts of studio", parts)
}

fn add(computer: &FakeComputer) -> (Exit, String) {
    let (exit, output, errors) = run_apply(None, computer, &["--add", "studio", "--yes"], "");
    assert_eq!(errors, "");
    (exit, output)
}

#[test]
fn a_part_that_fails_is_named_and_comes_with_another_application() {
    let computer = computer().when_run("install studio", installing_without("Blur\nPhone\n"));
    let (exit, output) = add(&computer);
    let (_, report) = output.split_once("Report:\n").unwrap();
    assert!(
        report.starts_with(
            "- Studio (studio): applied, but these parts of it are missing: Blur, Phone\n\n\
             Not everything is applied. Run this command again to see what remains.\n"
        ),
        "{report}"
    );
    assert_eq!(exit, Exit::Incomplete);

    let computer = computer.when_run("install studio", installing_without(""));
    let (exit, output) = add(&computer);
    assert!(output.contains("- Studio (studio): applied\n"), "{output}");
    assert_eq!(exit, Exit::Success);
    assert_eq!(computer.executed(), ["install studio", "install studio"]);

    let (exit, output) = add(&computer);
    assert!(output.contains("\nNothing to apply.\n"), "{output}");
    assert_eq!(exit, Exit::Success);
    assert_eq!(computer.executed().len(), 2);
}

/// Installed by the user, who may want no more.
fn already_there(parts: &str) -> FakeComputer {
    let computer = computer();
    computer.machine.change_command("check studio", 0, "");
    let machine = computer.machine.copy();
    FakeComputer::new(machine.printing_command("missing parts of studio", parts))
}

fn state(computer: &FakeComputer) -> Value {
    let (_, output, _) = run_command(None, computer, &["plan", "--json"], "");
    let plan: Value = serde_json::from_str(&output).unwrap();
    plan["excluded"][0]["state"].clone()
}

#[test]
fn software_without_all_its_parts_is_installed_and_changes_only_on_request() {
    let computer = already_there("Blur\n");
    let (_, plan, _) = run_command(None, &computer, &["plan"], "");
    assert!(
        plan.contains("   State: applied, but these parts of it are missing: Blur\n"),
        "{plan}"
    );
    assert_eq!(
        state(&computer),
        json!({ "code": "parts-missing", "parts": ["Blur"] })
    );
    let (exit, output, _) = run_apply(None, &computer, &["--yes"], "");
    assert_eq!(exit, Exit::Success);
    assert!(output.contains("\nNothing to apply.\n"), "{output}");
}

#[test]
fn parts_that_nothing_tells_about_are_never_said_to_be_there() {
    let computer = already_there("");
    let parts = "missing parts of studio";
    for (code, reason) in [
        (1, json!({ "code": "check-not-run" })),
        (126, json!({ "code": "check-not-run" })),
        (127, json!({ "code": "missing-tool", "tool": null })),
    ] {
        computer.machine.change_command(parts, code, "");
        assert_eq!(
            state(&computer),
            json!({ "code": "undetermined", "reason": reason })
        );
    }
}

#[test]
fn software_is_uninstalled_whatever_its_parts() {
    // Whatever nothing tells of them.
    for code in [0, 126] {
        let leaves = Execution::succeeds().changing("check studio", 1);
        let computer = already_there("Blur\n").when_run("remove studio", leaves);
        let machine = &computer.machine;
        machine.change_command("missing parts of studio", code, "");
        let (exit, output, _) = run_command(None, &computer, &["uninstall", "studio", "--yes"], "");
        assert!(
            output.contains("- Studio (studio): uninstalled\n"),
            "{output}"
        );
        assert_eq!(exit, Exit::Success);
    }
}

/// The choices saved for after a restart hold what failed: applying them again tries it again.
#[test]
fn a_part_that_fails_is_tried_again_after_the_restart() {
    let restarts = r#"
[[modification]]
id = "memory"
mode = "auto"
title = "Memory"
windows = "Memory"
summary = "Changes the memory."
check = "check memory"
commands = "change memory"
takes_effect = "restart"
"#;
    let machine = FakeMachine::fedora("45", "GNOME")
        .file(INSTALLED_CATALOGUE, &format!("{CATALOGUE}{restarts}"))
        .command("check studio", 1, "")
        .command("check memory", 1, "");
    let computer = FakeComputer::new(machine)
        .when_run("install studio", installing_without("Blur\n"))
        .when_run(
            "change memory",
            Execution::succeeds().changing("check memory", 0),
        );
    let (_, output) = add(&computer);
    assert!(output.contains("pixodrome-cli apply --resume"), "{output}");

    computer.start_again();
    let (_, output, errors) = run_apply(None, &computer, &["--resume"], "y\n");
    assert_eq!(errors, "");
    assert!(
        output.contains("Would be applied, in this order (1):"),
        "{output}"
    );
    assert_eq!(
        computer.executed(),
        ["install studio", "change memory", "install studio"]
    );
}

/// A problem of this computer, that the software itself never explains.
fn with_a_problem(studio: i32, problem: i32) -> FakeComputer {
    let notice =
        r#"notice_once_there = { says = "Studio cannot export here.", check = "check export" }"#;
    let machine = FakeMachine::fedora("45", "GNOME")
        .file(INSTALLED_CATALOGUE, &format!("{CATALOGUE}{notice}\n"))
        .printing_command("missing parts of studio", "")
        .command("check studio", studio, "")
        .command("check export", problem, "");
    FakeComputer::new(machine)
}

#[test]
fn the_plan_says_what_prevents_software_that_is_there_from_working() {
    for (studio, problem, is_told) in [
        (0, 0, true),
        // Nothing is wrong, or nothing tells.
        (0, 1, false),
        (0, 126, false),
        (0, 127, false),
        // It is not there.
        (1, 0, false),
    ] {
        let computer = with_a_problem(studio, problem);
        for added in [&[][..], &["--add", "studio"]] {
            let plan = |more: &[&str]| {
                let arguments = [&["plan"], added, more].concat();
                let (exit, output, _) = run_command(None, &computer, &arguments, "");
                assert_eq!(exit, Exit::Success);
                output
            };
            let text = plan(&[]);
            let warning = "   Warning: Studio cannot export here.\n";
            let case = format!("{studio} {problem} {added:?}");
            assert_eq!(text.contains(warning), is_told, "{case}: {text}");
            let plan: Value = serde_json::from_str(&plan(&["--json"])).unwrap();
            let list = if added.is_empty() {
                "excluded"
            } else {
                "retained"
            };
            let expected = is_told.then_some("Studio cannot export here.");
            assert_eq!(
                plan[list][0]["notice_once_there"],
                json!(expected),
                "{case}"
            );
        }
    }
}

/// What a check prints may hold anything.
#[test]
fn the_plan_shows_what_the_check_found_without_its_control_characters() {
    let notice = r#"notice_once_there = { says = "Wrong: {}.", check = "check export" }"#;
    let machine = FakeMachine::fedora("45", "GNOME")
        .file(INSTALLED_CATALOGUE, &format!("{CATALOGUE}{notice}\n"))
        .printing_command("missing parts of studio", "")
        .command("check studio", 0, "")
        .printing_command("check export", "\u{1b}[31mred\n");
    let computer = FakeComputer::new(machine);
    let (_, plan, _) = run_command(None, &computer, &["plan"], "");
    assert!(plan.contains("   Warning: Wrong: "), "{plan}");
    assert!(!plan.contains('\u{1b}'), "{plan:?}");
}

/// The user reads the report last: the plan may be far above, and said nothing before it was there.
#[test]
fn the_report_says_what_prevents_what_was_just_installed_from_working() {
    let notice = "\nStudio cannot export here.\n";
    for (problem, is_told) in [(0, true), (1, false), (126, false)] {
        let computer =
            with_a_problem(1, problem).when_run("install studio", installing_without(""));
        let (exit, output) = add(&computer);
        assert_eq!(output.ends_with(notice), is_told, "{problem}: {output}");
        assert_eq!(output.contains("cannot export"), is_told, "{output}");
        // Nothing failed.
        assert_eq!(exit, Exit::Success);
    }
    let failed = with_a_problem(1, 0).when_run("install studio", Execution::fails(1));
    let (_, output) = add(&failed);
    assert!(!output.contains("cannot export"), "{output}");
}

const AFTERWARDS: &str = "\
\nTo capture a game with Studio, paste this line. Not in a protected game.

    env STUDIO=1 %command%
";

fn with_a_line_to_paste(check: i32) -> FakeComputer {
    let afterwards = r#"afterwards = { explanation = "To capture a game with Studio, paste this line. Not in a protected game.", line = "env STUDIO=1 %command%" }"#;
    let machine = FakeMachine::fedora("45", "GNOME")
        .file(INSTALLED_CATALOGUE, &format!("{CATALOGUE}{afterwards}\n"))
        .printing_command("missing parts of studio", "")
        .command("check studio", check, "");
    FakeComputer::new(machine)
}

/// Only once this application did it, and only what concerns this computer.
#[test]
fn says_what_else_to_know_once_it_is_applied() {
    let notices = r#"applied_notices = [
    { says = "You can delete the file of Studio." },
    { says = "In a title, choose this font.", check = "check language" },
]"#;
    let with = |studio, language| {
        let machine = FakeMachine::fedora("45", "GNOME")
            .file(INSTALLED_CATALOGUE, &format!("{CATALOGUE}{notices}\n"))
            .printing_command("missing parts of studio", "")
            .command("check studio", studio, "")
            .command("check language", language, "");
        FakeComputer::new(machine)
    };
    let (file, font) = (
        "\nYou can delete the file of Studio.\n",
        "\nIn a title, choose this font.\n",
    );
    for parts in ["", "Blur\n"] {
        let computer = with(1, 0).when_run("install studio", installing_without(parts));
        let (_, output) = add(&computer);
        assert!(output.ends_with(&format!("{file}{font}")), "{output}");
    }
    // The language is another one, or nothing tells which one it is.
    for language in [1, 126] {
        let computer = with(1, language).when_run("install studio", installing_without(""));
        let (_, output) = add(&computer);
        assert!(output.ends_with(file), "{output}");
    }
    let failed = with(1, 0).when_run("install studio", Execution::fails(1));
    for computer in [with(0, 0), failed] {
        let (_, output) = add(&computer);
        assert!(!output.contains("delete the file"), "{output}");
    }
}

#[test]
fn says_how_to_use_what_was_installed() {
    for parts in ["", "Blur\n"] {
        let computer =
            with_a_line_to_paste(1).when_run("install studio", installing_without(parts));
        let (_, output) = add(&computer);
        assert!(output.ends_with(AFTERWARDS), "{output}");
    }
    // The user asks for it again, to read this line again.
    let (_, output) = add(&with_a_line_to_paste(0));
    assert!(
        output.ends_with(&format!("\nNothing to apply.\n{AFTERWARDS}")),
        "{output}"
    );
}

#[test]
fn never_says_how_to_use_what_is_not_there() {
    let line = "env STUDIO=1";
    let computer = with_a_line_to_paste(1).when_run("install studio", Execution::fails(1));
    let (_, output) = add(&computer);
    assert!(!output.contains(line), "{output}");
    // Or what the user did not ask for.
    let (_, output, _) = run_apply(None, &with_a_line_to_paste(0), &["--yes"], "");
    assert!(!output.contains(line), "{output}");
}
