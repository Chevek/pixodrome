//! `pixodrome-cli apply` from end to end, with the real root helper on a simulated
//! machine: what runs, what the user reads, and the exit code.

#[path = "../../application/tests/fake_computer/mod.rs"]
mod fake_computer;

use std::io;

use fake_computer::fake_machine::FakeMachine;
use fake_computer::{Control, Execution, FakeComputer};
use pixodrome_cli::{Exit, Session, run};
use pixodrome_engine::INSTALLED_CATALOGUE;

const CATALOGUE: &str = r#"
format = 1

[[modification]]
id = "terra"
mode = "essential"
title = "Terra Repository"
windows = "Microsoft Store"
summary = "Adds a repository."
check = "check terra"
commands = "add terra"

[[modification]]
id = "driver"
mode = "auto"
requires = ["terra"]
title = "Graphics Driver"
windows = "Graphics driver"
summary = "Installs the driver."
check = "check driver"
check_reports_updates = true
commands = "install driver"

[[modification]]
id = "fonts"
mode = "auto"
title = "Fonts"
windows = "Fonts"
summary = "Installs fonts."
check = "check fonts"
commands = "install fonts"

[[modification]]
id = "extra"
mode = "optional"
default = false
title = "Extra Tool"
windows = "None"
summary = "Installs an extra tool."
check = "check extra"
commands = "install extra"

[[leftover]]
id = "old-tool"
title = "Old Tool"
explanation = "An old tool."
check = "check old-tool"
action = "remove"
summary = "Removes the old tool."
commands = "remove old-tool"
removes = ["old-tool", "old-libs"]
"#;

/// Terra is already there, the driver has an update, the fonts are missing and
/// the old tool is still there.
fn computer() -> FakeComputer {
    let machine = FakeMachine::fedora("45", "GNOME")
        .file(INSTALLED_CATALOGUE, CATALOGUE)
        .command("check terra", 0, "")
        .command("check driver", 10, "")
        .command("check fonts", 1, "")
        .command("check extra", 1, "")
        .command("check old-tool", 0, "");
    FakeComputer::new(machine)
        .when_run(
            "install driver",
            Execution::succeeds()
                .printing("Downloading 10%\rDownloading \u{1b}[1m100%\u{1b}[0m")
                .changing("check driver", 0),
        )
        .when_run(
            "install fonts",
            Execution::succeeds().changing("check fonts", 0),
        )
        .when_run(
            "install extra",
            Execution::succeeds().changing("check extra", 0),
        )
        .when_run(
            "remove old-tool",
            Execution::succeeds().changing("check old-tool", 1),
        )
}

/// The exit code, the standard output and the error output, with this answer to
/// the question.
fn apply(computer: &FakeComputer, options: &[&str], answer: &str) -> (Exit, String, String) {
    let arguments: Vec<_> = ["apply"]
        .iter()
        .chain(options)
        .map(|a| a.to_string())
        .collect();
    let (mut output, mut errors) = (Vec::new(), Vec::new());
    let session = Session {
        terminal: None,
        input: &mut answer.as_bytes(),
        helper: computer,
    };
    let exit = run(
        &arguments,
        &computer.machine,
        session,
        &mut output,
        &mut errors,
    );
    let text = |bytes| String::from_utf8(bytes).unwrap();
    (exit.unwrap(), text(output), text(errors))
}

const QUESTION: &str = "\nApply 3 changes to this machine? [y/N] ";

#[test]
fn applies_a_plan_from_the_question_to_the_report() {
    let computer = computer();

    let (exit, output, errors) = apply(&computer, &[], "y\n");

    let (plan, progress) = output.split_once(QUESTION).unwrap();
    for read_before in [
        "Nothing is changed on the system before you confirm.",
        "1. Graphics Driver",
        "install driver",
        "2. Fonts",
        "install fonts",
        "remove old-tool",
    ] {
        assert!(plan.contains(read_before), "{read_before} in {plan}");
    }
    // It would not run.
    assert!(!plan.contains("install extra"));
    assert_eq!(
        progress,
        "
[1/3] Graphics Driver (2 left after it)
   | Downloading [1m100%[0m
   Result: applied

[2/3] Fonts (1 left after it)
   Result: applied

[3/3] Old Tool (0 left after it)
   Result: applied

Report:
- Graphics Driver (driver): applied
- Fonts (fonts): applied
- Old Tool (old-tool): applied
"
    );
    assert_eq!((exit, errors.as_str()), (Exit::Success, ""));
    // An update to install runs like the rest, what is done does not, and the
    // leftovers come last.
    let commands = ["install driver", "install fonts", "remove old-tool"];
    assert_eq!(computer.executed(), commands);
}

#[test]
fn starts_nothing_without_a_yes() {
    for answer in ["", "\n", "n\n", "yes please\n"] {
        let computer = computer();
        let (exit, output, _) = apply(&computer, &[], answer);
        assert_eq!(exit, Exit::NothingApplied);
        assert!(output.ends_with(&format!("{QUESTION}\nNothing was changed.\n")));
        assert_eq!(computer.executed(), [""; 0]);
    }
}

#[test]
fn yes_skips_the_question_but_not_the_password() {
    let ready = computer();
    let (exit, output, _) = apply(&ready, &["--yes"], "");
    assert_eq!(exit, Exit::Success);
    assert!(!output.contains("[y/N]"));
    assert_eq!(ready.executed().len(), 3);

    for (code, why) in [
        (126, "You did not give the password."),
        (127, "not authorised"),
    ] {
        let computer = computer().not_authorised(code);
        let (exit, output, errors) = apply(&computer, &["--yes"], "");
        assert_eq!(exit, Exit::NothingApplied);
        assert!(errors.contains(why), "{errors}");
        assert!(errors.contains("Nothing was changed."));
        assert!(!output.contains("Report:"));
        assert_eq!(computer.executed(), [""; 0]);
    }
}

#[test]
fn takes_the_same_choices_as_the_plan() {
    let ready = computer();
    let options = [
        "--add", "extra", "--refuse", "fonts", "--refuse", "old-tool", "--yes",
    ];
    assert_eq!(apply(&ready, &options, "").0, Exit::Success);
    assert_eq!(ready.executed(), ["install driver", "install extra"]);

    let refused = |options: &[&str]| {
        let computer = computer();
        let (exit, _, errors) = apply(&computer, options, "y\n");
        assert_eq!(computer.executed(), [""; 0]);
        (exit, errors)
    };
    let (exit, errors) = refused(&["--refuse", "terra"]);
    assert_eq!(exit, Exit::WrongUsage);
    assert!(errors.contains("terra cannot be refused"));
    // The helper only reads the installed catalogue.
    let (exit, errors) = refused(&["--catalogue", "mine.toml"]);
    assert_eq!(exit, Exit::WrongUsage);
    assert!(errors.contains("unknown option \"--catalogue\" for apply"));
}

#[test]
fn names_the_cause_of_a_failure_and_what_did_not_start() {
    let computer = computer().when_run("install driver", Execution::fails(1));

    let (exit, output, _) = apply(&computer, &["--yes"], "");

    assert_eq!(exit, Exit::Incomplete);
    let (_, report) = output.split_once("Report:\n").unwrap();
    assert_eq!(
        report,
        "\
- Graphics Driver (driver): failed: one of its commands ended with the error 1
- Fonts (fonts): not started
- Old Tool (old-tool): not started

Not everything is applied. Run this command again to see what remains.
"
    );
}

#[test]
fn a_result_without_an_answer_is_not_a_success() {
    let computer = computer().when_run(
        "install driver",
        Execution::succeeds().changing("check driver", 11),
    );
    let (exit, output, _) = apply(&computer, &["--yes"], "");
    assert_eq!(exit, Exit::Incomplete);
    assert!(output.contains(
        "- Graphics Driver (driver): not confirmed: its commands succeeded, but its result is \
         undetermined, applied, but the network or the update server cannot be reached\n"
    ));
    assert!(output.contains("- Fonts (fonts): applied\n"));
}

#[test]
fn a_helper_that_dies_is_never_a_success() {
    // The report is the ninth line.
    for lines in 1..9 {
        let computer = computer().killed_after(lines);
        let (exit, output, errors) = apply(&computer, &["--yes"], "");
        assert_eq!(exit, Exit::Incomplete, "after {lines} lines");
        assert!(errors.contains("ended without a report"));
        assert!(!output.contains("Report:"));
    }
}

#[test]
fn a_refused_list_says_why() {
    let mut computer = computer();
    computer.machine = std::mem::take(&mut computer.machine).env("PKEXEC_UID", Some("0"));
    let (exit, _, errors) = apply(&computer, &["--yes"], "");
    assert_eq!(exit, Exit::NothingApplied);
    assert!(errors.contains("from the session of an ordinary user"));
}

#[test]
fn asks_nothing_when_there_is_nothing_to_apply() {
    let mut computer = computer().not_authorised(126);
    computer.machine = std::mem::take(&mut computer.machine)
        .command("check driver", 0, "")
        .command("check fonts", 0, "")
        .command("check old-tool", 1, "");
    let (exit, output, _) = apply(&computer, &[], "");
    assert_eq!(exit, Exit::Success);
    assert!(output.ends_with("\nNothing to apply.\n"));
}

#[test]
fn goes_on_when_nobody_reads_the_output_any_more() {
    /// Closed once the application has started.
    struct Closing(Vec<u8>);
    impl io::Write for Closing {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            if String::from_utf8_lossy(&self.0).contains("[1/3]") {
                return Err(io::ErrorKind::BrokenPipe.into());
            }
            self.0.extend(bytes);
            Ok(bytes.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    let computer = computer().when_run("remove old-tool", Execution::fails(1));
    let session = Session {
        terminal: None,
        input: &mut io::empty(),
        helper: &computer,
    };
    let exit = run(
        &["apply".to_owned(), "--yes".to_owned()],
        &computer.machine,
        session,
        &mut Closing(Vec::new()),
        &mut Vec::new(),
    );
    assert_eq!(exit.unwrap(), Exit::Incomplete);
    assert_eq!(computer.executed().len(), 3);
}

#[test]
fn shows_each_transaction_with_the_removals_first() {
    let transaction = [
        "I new-tool 2-1",
        "U shared 1:3-1",
        "O shared 1:2-1",
        "D other 1-1",
        "O other 2-1",
        "R same 1-1",
        "O same 1-1",
        "E old-tool 1-1",
        "O old-libs 1-1",
    ];
    let removal = Execution::succeeds()
        .transaction(&transaction)
        .changing("check old-tool", 1);
    let computer = computer().when_run("remove old-tool", removal);
    let (exit, output, _) = apply(&computer, &["--yes"], "");
    assert_eq!(exit, Exit::Success);
    let (_, shown) = output.split_once("(0 left after it)\n").unwrap();
    let expected = "   DNF transaction:
   - remove old-tool.x86_64 1-1
   - remove old-libs.x86_64 1-1 (another package takes its place)
   + install new-tool.x86_64 2-1
   ^ update shared.x86_64 1:2-1 -> 1:3-1
   v downgrade other.x86_64 2-1 -> 1-1
   = reinstall same.x86_64 1-1
   Result: applied
";
    assert!(shown.starts_with(expected), "{shown}");
}

#[test]
fn names_the_packages_that_block_a_transaction() {
    let removal = Execution::succeeds().transaction(&["E old-tool 1-1", "E game 1-1"]);
    let computer = computer().when_run("remove old-tool", removal);
    let (exit, output, _) = apply(&computer, &["--yes"], "");
    assert_eq!(exit, Exit::Incomplete);
    assert!(output.contains(
        "   - remove old-tool.x86_64 1-1
   - remove game.x86_64 1-1 (NOT EXPECTED)
   ! blocked, nothing of it is done: game
"
    ));
    assert!(output.contains(
        "- Old Tool (old-tool): failed: DNF was blocked, as it would have removed packages that \
         this modification does not declare: game\n"
    ));
}

#[test]
fn applies_nothing_without_the_control_of_the_transactions() {
    let computer = computer().control(Control::NotAsked);
    let (exit, _, errors) = apply(&computer, &["--yes"], "");
    assert_eq!(exit, Exit::NothingApplied);
    assert!(errors.contains("the control that blocks unexpected removals does not work"));
    assert!(errors.contains("libdnf5-plugin-actions"));
    assert!(errors.contains("Nothing was changed."));
    assert_eq!(computer.executed(), [""; 0]);
}
