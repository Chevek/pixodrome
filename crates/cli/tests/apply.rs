//! `pixodrome-cli apply` from end to end, with the real root helper on a simulated
//! machine: what runs, what the user reads, and the exit code.

#[path = "../../application/tests/fake_computer/mod.rs"]
mod fake_computer;

use std::fs;
use std::io;

use fake_computer::fake_machine::FakeMachine;
use fake_computer::{Execution, FakeComputer};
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
id = "driver-tool"
mode = "optional"
default = false
requires = ["driver"]
title = "Driver Tool"
windows = "None"
summary = "Installs a tool for the driver."
check = "check driver-tool"
commands = "install driver-tool"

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
"#;

/// Terra is already there, the driver has an update, the fonts are missing and
/// the old tool is still there.
fn computer() -> FakeComputer {
    let machine = FakeMachine::fedora("45", "GNOME")
        .file(INSTALLED_CATALOGUE, CATALOGUE)
        .command("check terra", 0, "")
        .command("check driver", 10, "")
        .command("check driver-tool", 1, "")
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
            "install driver-tool",
            Execution::succeeds().changing("check driver-tool", 0),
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
    let earlier = computer.copies();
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
    let mut output = text(output);
    // An application that has started ends by saying where its logs are: checked
    // here, for the other tests to compare the rest.
    if let Some(at) = output.find("\nLog of this application: ") {
        let (path, root) = output[at..].trim_start().split_once('\n').unwrap();
        let path = path.strip_prefix("Log of this application: ").unwrap();
        assert_eq!(
            computer.copies().last(),
            fs::read_to_string(path).ok().as_ref()
        );
        let expected = "Log with the commands, for an administrator: the last file of \
            /var/log/pixodrome\n";
        assert_eq!(root, expected);
        output.truncate(at);
    } else {
        assert_eq!(computer.copies(), earlier);
    }
    (exit.unwrap(), output, text(errors))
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
fn goes_on_after_a_failure_and_names_it_in_the_report() {
    let computer = computer().when_run(
        "install driver",
        Execution::fails(1)
            .printing("10%\rError: \u{1b}no such package")
            .printing(""),
    );

    let (exit, output, _) = apply(&computer, &["--add", "driver-tool", "--yes"], "");

    assert_eq!(exit, Exit::Incomplete);
    let (_, report) = output.split_once("Report:\n").unwrap();
    assert_eq!(
        report,
        "\
- Graphics Driver (driver): failed: one of its commands ended with the error 1
  Its last messages:
   | Error: no such package
- Driver Tool (driver-tool): skipped, because this failed: Graphics Driver
- Fonts (fonts): applied
- Old Tool (old-tool): applied

Not everything is applied. Run this command again to see what remains.
"
    );
}

#[test]
fn running_it_again_only_does_what_remains() {
    let options = ["--add", "driver-tool", "--yes"];
    let computer = computer().when_run("install driver", Execution::fails(1));
    assert_eq!(apply(&computer, &options, "").0, Exit::Incomplete);
    let before = computer.executed().len();

    // The cause of the failure is gone.
    let computer = computer.when_run(
        "install driver",
        Execution::succeeds().changing("check driver", 0),
    );
    assert_eq!(apply(&computer, &options, "").0, Exit::Success);
    let again = &computer.executed()[before..];
    assert_eq!(again, ["install driver", "install driver-tool"]);

    let (exit, output, _) = apply(&computer, &options, "");
    assert_eq!(exit, Exit::Success);
    assert!(output.ends_with("\nNothing to apply.\n"));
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
fn a_list_that_no_longer_suits_the_machine_changes_nothing() {
    // The interface believes that it runs in GNOME.
    let computer = computer().logged_into(None);
    let (exit, _, errors) = apply(&computer, &["--yes"], "");
    assert_eq!(exit, Exit::NothingApplied);
    assert_eq!(computer.executed(), [""; 0]);
    assert_eq!(
        errors,
        "The administrator program refused this list: it found no GNOME or KDE Plasma session \
         opened for you by the login screen. Nothing was changed.\n"
    );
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
fn a_log_that_cannot_be_written_is_told_before_the_start() {
    let mut without_copy = computer();
    without_copy.machine = std::mem::take(&mut without_copy.machine)
        .env("XDG_STATE_HOME", None)
        .env("HOME", Some("/proc/nowhere"));
    // Nothing is lost for an administrator: the application goes on.
    let (exit, output, errors) = apply(&without_copy, &["--yes"], "");
    assert_eq!(exit, Exit::Success);
    assert!(errors.contains("Your copy of the log cannot be written"));
    assert!(output.contains("the last file of /var/log/pixodrome"));

    let without_log = computer().without_root_log();
    let (exit, _, errors) = apply(&without_log, &["--yes"], "");
    assert_eq!(exit, Exit::NothingApplied);
    assert!(errors.contains("its log cannot be written in /var/log/pixodrome"));
    assert!(errors.contains("Nothing was changed."));
    assert_eq!(without_log.executed(), [""; 0]);
}
