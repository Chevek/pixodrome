//! `pixodrome-cli apply` from end to end, with the real root helper on a simulated
//! machine: what runs, what the user reads, and the exit code.

mod harness;

use std::fs;
use std::io;

use harness::fake_computer::fake_machine::FakeMachine;
use harness::fake_computer::{Build, Control, Execution, FakeComputer};
use harness::run_apply;
use pixodrome_application::background::{BUILD_FAILED, BUILDING};
use pixodrome_application::session::Restart;
use pixodrome_cli::{Exit, Session, Terminal, run};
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
removes = ["old-tool", "old-libs"]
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
    apply_in(None, computer, options, answer)
}

/// The same in a terminal, if there is one.
fn apply_in(
    terminal: Option<Terminal>,
    computer: &FakeComputer,
    options: &[&str],
    answer: &str,
) -> (Exit, String, String) {
    let earlier = computer.copies();
    let (exit, mut output, errors) = run_apply(terminal, computer, options, answer);
    // After the report, an application says where its logs are: checked here,
    // for the other tests to compare the rest.
    if let Some(at) = output.find("\nLog of this application: ") {
        let (path, root) = output[at..].trim_start().split_once('\n').unwrap();
        let path = path.strip_prefix("Log of this application: ").unwrap();
        assert_eq!(
            computer.copies().last(),
            fs::read_to_string(path).ok().as_ref()
        );
        let expected = "Log with the commands, for an administrator: the last file of \
            /var/log/pixodrome\n";
        let next_steps = root.strip_prefix(expected).unwrap().to_owned();
        output.truncate(at);
        output.push_str(&next_steps);
    } else {
        assert_eq!(computer.copies(), earlier);
    }
    (exit, output, errors)
}

const QUESTION: &str = "\nApply 3 changes to this computer? [y/N] ";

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
   | Downloading 100%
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
            .printing("\u{1b}[1;34mINFO:\u{1b}[0m [1/2] é\u{1b}[2K\u{1b}(B done")
            .printing("\u{1b}]0;title\u{7}Still \u{1b}[31")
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
   | INFO: [1/2] é done
   | Still [31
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
fn a_stop_says_what_is_being_finished_and_what_did_not_start() {
    let computer = computer().when_run(
        "install driver",
        Execution::succeeds()
            .stopped_meanwhile()
            .changing("check driver", 0),
    );
    let (exit, output, _) = apply(&computer, &["--yes"], "");
    assert_eq!(exit, Exit::Incomplete);
    for log in [computer.root_logs(), computer.copies()].concat() {
        assert!(log.contains("stop-requested"), "{log}");
    }
    assert!(output.ends_with(
        "\
[1/3] Graphics Driver (2 left after it)

Stopping: Graphics Driver is being finished, and nothing else will start. Do not turn off this \
         computer before the report.
   Result: applied

Report:
- Graphics Driver (driver): applied
- Fonts (fonts): not started
- Old Tool (old-tool): not started

Not everything is applied. Run this command again to see what remains.
"
    ));
}

#[test]
fn a_second_application_is_refused_with_its_reason() {
    let computer = computer().already_applying();
    let (exit, _, errors) = apply(&computer, &["--yes"], "");
    assert_eq!(exit, Exit::NothingApplied);
    assert!(
        errors.contains("already applying modifications"),
        "{errors}"
    );
}

#[test]
fn warns_when_sleep_cannot_be_blocked() {
    let computer = computer().without_logind();
    let (exit, output, _) = apply(&computer, &["--yes"], "");
    assert_eq!(exit, Exit::Success);
    assert!(output.contains("did not let Pixodrome block sleep and shutdown (no logind)"));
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
        errors_in_terminal: false,
        input: &mut io::empty(),
        helper: &computer,
        executor: &computer,
        restarter: &computer,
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
         this modification does not declare, or the kernel in use, or the one that starts by \
         default: game\n"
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

/// A machine where everything of this catalogue is to do.
const EFFECTS: &str = r#"
format = 1

[[modification]]
id = "mok"
mode = "auto"
title = "Key"
windows = "Driver signature enforcement"
summary = "Asks to trust a key."
check = "check mok"
check_needs_root = true
takes_effect = "restart"
needed_to_start = true
check_pending = "check request"
commands = "request mok"

[[modification]]
id = "kernel"
mode = "auto"
requires = ["mok"]
title = "Kernel"
windows = "None"
summary = "Installs a kernel."
check = "check kernel"
takes_effect = "restart"
needed_to_start = true
commands = "install kernel"

[[modification]]
id = "groups"
mode = "auto"
title = "Groups"
windows = "None"
summary = "Changes groups."
check = "check groups"
takes_effect = "new-session"
commands = "change groups"
"#;

fn effects() -> FakeComputer {
    let machine = FakeMachine::fedora("45", "GNOME")
        .file(INSTALLED_CATALOGUE, EFFECTS)
        .command("check mok", 1, "")
        .command("check request", 1, "")
        .command("check kernel", 1, "")
        .command("check groups", 1, "");
    let applied = |check| Execution::succeeds().changing(check, 0);
    FakeComputer::new(machine)
        .checked_as_root("check mok")
        .checked_as_root("check request")
        .when_run("request mok", applied("check request"))
        .when_run("install kernel", applied("check kernel"))
        .when_run("change groups", applied("check groups"))
}

/// What comes after the title of the report.
fn report(output: &str) -> &str {
    output.split_once("Report:\n").unwrap().1
}

#[test]
fn says_what_waits_and_proposes_to_restart() {
    let computer = effects();
    // --yes does not answer this question.
    let (exit, output, _) = apply(&computer, &["--yes"], "");
    assert_eq!(exit, Exit::Success);
    assert_eq!(
        report(&output),
        "\
- Key (mok): requested, not active yet: it waits for the restart, where you confirm it on the screen shown then
- Kernel (kernel): applied, active after the restart
- Groups (groups): applied, active at your next session

After the restart, still to do or to confirm: mok.
Remember your choices, to resume them after the restart? [Y/n]\x20
Not saved: nobody answered.

Save your work before restarting.
Restart now?
  y: restart normally, without opening the firmware settings
  n, or Enter: do not restart now
Your answer [y/N]:\x20
Not restarted: do it when you are ready.
"
    );
    assert_eq!(computer.restarts(), []);

    for (answer, restarts) in [
        ("n\nn\n", &[][..]),
        ("n\nf\n", &[]),
        ("n\ny\n", &[Restart::Normal]),
    ] {
        let computer = effects();
        assert_eq!(apply(&computer, &["--yes"], answer).0, Exit::Success);
        assert_eq!(computer.restarts(), restarts, "{answer}");
    }

    let computer = effects().refusing_to_restart();
    let (exit, output, _) = apply(&computer, &["--yes"], "n\ny\n");
    assert_eq!(exit, Exit::Success);
    assert!(output.contains("The computer did not restart (Operation inhibited by \"alice\")."));
}

#[test]
fn a_new_session_is_enough_for_what_only_needs_that() {
    let computer = effects();
    // The kernel needs the key.
    let options = ["--refuse", "mok", "--yes"];
    let (_, output, _) = apply(&computer, &options, "y\n");
    assert!(output.ends_with("\nLog out, then in again, to use: groups.\n"));
    assert_eq!(computer.restarts(), []);
}

#[test]
fn does_not_propose_to_restart_before_what_it_needs_is_there() {
    let failed = effects().when_run("install kernel", Execution::fails(1));
    let unfinished = effects().building_a_driver(Build::NeverEnds);
    let not_built = effects().building_a_driver(Build::Fails);
    for (computer, exit, why) in [
        (failed, Exit::Incomplete, "restart yet: kernel is not done"),
        (unfinished, Exit::Incomplete, "may still be in progress"),
        (not_built, Exit::Incomplete, "for this computer failed"),
    ] {
        let (found, output, _) = apply(&computer, &["--yes"], "y\n");
        assert_eq!(found, exit);
        // Every modification may be applied, and the build of the driver not.
        let remains = output.contains("Not everything is applied");
        assert_eq!(remains, why.contains("kernel"), "{output}");
        assert!(output.contains(why), "{output}");
        assert!(!output.contains("Restart now"), "{output}");
        assert_eq!(computer.restarts(), []);
    }
}

#[test]
fn a_failure_that_cannot_prevent_the_start_does_not_prevent_the_restart() {
    let mut computer = effects().when_run("install kernel", Execution::fails(1));
    // Rather settings for the memory, for example.
    let (before, kernel) = EFFECTS.split_once("title = \"Kernel\"").unwrap();
    let kernel = kernel.replace("needed_to_start = true\n", "");
    let catalogue = format!("{before}title = \"Kernel\"{kernel}");
    computer.machine = std::mem::take(&mut computer.machine).file(INSTALLED_CATALOGUE, &catalogue);
    let (exit, output, _) = apply(&computer, &["--yes"], "n\ny\n");
    assert_eq!(exit, Exit::Incomplete);
    assert!(output.contains("Kernel (kernel): failed"), "{output}");
    assert!(!output.contains("restart yet"), "{output}");
    assert_eq!(computer.restarts(), [Restart::Normal]);
}

#[test]
fn waits_for_the_driver_then_proposes_to_restart() {
    let computer = effects().building_a_driver(Build::Succeeds);
    let (_, output, _) = apply(&computer, &["--yes"], "n\ny\n");
    let waiting = output.find("Waiting for a driver").unwrap();
    assert!(waiting < output.find("Report:").unwrap());
    assert_eq!(computer.restarts(), [Restart::Normal]);
}

#[test]
fn names_the_tool_of_the_desktop_for_the_system_updates() {
    for (desktop, tool) in [("GNOME", "with Software."), ("KDE", "with Discover.")] {
        let mut computer = computer().checking_updates(100);
        computer.machine =
            std::mem::take(&mut computer.machine).env("XDG_CURRENT_DESKTOP", Some(desktop));
        let (exit, output, _) = apply(&computer, &["--yes"], "");
        assert!(output.contains(tool), "{output}");
        assert_eq!(exit, Exit::UpdatesFirst);
    }
    let (_, output, _) = apply(&computer(), &[], "y\n");
    assert!(!output.contains("updates are waiting"));
}

/// What `plan` shows, which never needs root.
fn plan(computer: &FakeComputer, options: &[&str]) -> String {
    let arguments = [&["plan"], options].concat();
    let arguments: Vec<_> = arguments.iter().map(|a| a.to_string()).collect();
    let session = Session {
        terminal: None,
        errors_in_terminal: false,
        input: &mut io::empty(),
        helper: computer,
        executor: computer,
        restarter: computer,
    };
    let mut output = Vec::new();
    let exit = run(
        &arguments,
        &computer.machine,
        session,
        &mut output,
        &mut Vec::new(),
    );
    assert_eq!(exit.unwrap(), Exit::Success);
    String::from_utf8(output).unwrap()
}

/// A kernel that needs its signature to start, and settings that do not matter.
const KERNEL: &str = r#"
format = 1

[[modification]]
id = "kernel"
mode = "optional"
default = false
title = "Kernel"
windows = "None"
summary = "Installs a kernel."
check = "check kernel"
takes_effect = "restart"
needed_to_start = true
commands = "install kernel"

[[modification]]
id = "signature"
mode = "optional"
default = false
requires = ["kernel"]
title = "Signature"
windows = "None"
summary = "Signs the kernel."
check = "check signature"
takes_effect = "restart"
needed_to_start = true
commands = "sign kernel"

[[modification]]
id = "settings"
mode = "auto"
title = "Settings"
windows = "None"
summary = "Changes settings."
check = "check settings"
takes_effect = "restart"
commands = "change settings"

[[modification]]
id = "fonts"
mode = "optional"
default = false
title = "Fonts"
windows = "Fonts"
summary = "Installs fonts."
check = "check fonts"
commands = "install fonts"
"#;

fn with_kernel() -> FakeComputer {
    let machine = FakeMachine::fedora("45", "GNOME")
        .file(INSTALLED_CATALOGUE, KERNEL)
        .command("check kernel", 1, "")
        .command("check signature", 1, "")
        .command("check settings", 1, "")
        .command("check fonts", 1, "");
    let applied = |check| Execution::succeeds().changing(check, 0);
    FakeComputer::new(machine)
        .when_run("install kernel", applied("check kernel"))
        .when_run("sign kernel", applied("check signature"))
        .when_run("change settings", applied("check settings"))
        .when_run("install fonts", applied("check fonts"))
}

const EXPECTED: &str = "a restart is still expected";

#[test]
fn a_refused_restart_is_recalled_until_it_happens() {
    let kernel = ["--add", "signature", "--yes"];
    let restarts: [&dyn Fn(&FakeComputer); 2] = [
        // By Pixodrome, with nothing left to apply.
        &|computer| {
            let (exit, output, _) = apply(computer, &kernel, "y\n");
            assert_eq!(exit, Exit::Success);
            let (_, end) = output.split_once("\nNothing to apply.\n").unwrap();
            assert_eq!(
                end,
                "\nRestart expected: it is still needed for kernel, signature, settings.\n\n\
                 Save your work before restarting.\nRestart now?\n  \
                 y: restart normally, without opening the firmware settings\n  \
                 n, or Enter: do not restart now\nYour answer [y/N]: \nRestarting. GNOME may name the \
                 applications that have unsaved work, and ask you to confirm. Without an answer, it \
                 restarts after a minute.\n"
            );
            assert_eq!(computer.restarts(), [Restart::Normal]);
        },
        // From the menu of the desktop, or after a power cut.
        &FakeComputer::start_again,
    ];
    for restart in restarts {
        let computer = with_kernel();
        assert!(!plan(&computer, &[]).contains(EXPECTED));
        let (_, output, _) = apply(&computer, &kernel, "n\n");
        // It is not an earlier one yet.
        assert!(!output.contains("Restart expected"), "{output}");

        // Whatever is chosen now, and without root.
        for options in [&[][..], &["--add", "signature"]] {
            let shown = plan(&computer, options);
            let expected = format!("Warning: {EXPECTED}, for: kernel, signature, settings.");
            assert!(shown.contains(&expected), "{shown}");
        }

        restart(&computer);
        assert!(!plan(&computer, &[]).contains(EXPECTED));
        let (_, output, _) = apply(&computer, &kernel, "y\n");
        assert!(output.ends_with("\nNothing to apply.\n"), "{output}");
    }
}

#[test]
fn a_later_application_adds_to_the_expected_restart() {
    let computer = with_kernel();
    apply(&computer, &["--yes"], "n\n");
    // Fonts need no restart, but it is proposed again.
    let (_, output, _) = apply(&computer, &["--add", "fonts", "--yes"], "n\n");
    assert!(report(&output).contains("Restart expected: it is still needed for settings."));
    assert!(output.contains("\nRestart now?\n"));

    let (_, output, _) = apply(&computer, &["--add", "signature", "--yes"], "n\n");
    let all = "settings, kernel, signature.";
    let recalled = format!("Restart expected: it is still needed for {all}");
    assert!(report(&output).contains(&recalled), "{output}");
    assert!(plan(&computer, &[]).contains(&format!("{EXPECTED}, for: {all}")));
}

#[test]
fn a_recalled_restart_is_not_proposed_before_it_is_safe() {
    let again = |computer: &FakeComputer, options: &[&str]| {
        let (_, output, _) = apply(computer, options, "y\n");
        assert!(output.contains("Restart expected: "), "{output}");
        assert!(!output.contains("Restart now"), "{output}");
        assert_eq!(computer.restarts(), []);
        output
    };
    // The kernel is there, but not its signature.
    let computer = with_kernel().when_run("sign kernel", Execution::fails(1));
    apply(&computer, &["--add", "signature", "--yes"], "");
    assert!(plan(&computer, &[]).contains("Better not restart yet: signature is not done"));
    // Even if the user no longer asks for it, or refuses it: that is told, with the way out.
    let refused = ["--refuse", "signature", "--yes"];
    for options in [&["--yes"][..], &["--add", "fonts", "--yes"], &refused] {
        let output = again(&computer, options);
        assert!(output.contains("\nBetter not restart yet: signature is not"));
        assert!(output.contains("Run pixodrome-cli apply again first, without refusing it"));
        assert!(output.contains("the kernel of Fedora in the startup menu"));
    }
    let computer = computer.when_run(
        "sign kernel",
        Execution::succeeds().changing("check signature", 0),
    );
    let (_, output, _) = apply(&computer, &["--add", "signature", "--yes"], "y\n");
    assert!(
        !output
            .split_once("Report:")
            .unwrap()
            .1
            .contains("not restart yet")
    );
    assert_eq!(computer.restarts(), [Restart::Normal]);

    // A driver is being built, or could not be.
    for (building, why) in [
        (0, "may still be in progress"),
        (1, "for this computer failed"),
    ] {
        let computer = with_kernel();
        apply(&computer, &["--yes"], "");
        computer.machine.change_command(BUILDING, building, "");
        computer.machine.change_command(BUILD_FAILED, 0, "");
        assert!(again(&computer, &["--yes"]).contains(why));
    }
}

#[test]
fn a_step_repaired_outside_of_pixodrome_no_longer_prevents_the_restart() {
    let computer = with_kernel().when_run("sign kernel", Execution::fails(1));
    apply(&computer, &["--add", "signature", "--yes"], "");
    computer.machine.change_command("check signature", 0, "");
    assert!(!plan(&computer, &[]).contains("not restart yet"));
    apply(&computer, &["--yes"], "y\n");
    assert_eq!(computer.restarts(), [Restart::Normal]);
}

#[test]
fn an_application_without_a_report_still_recalls_the_restart() {
    let computer = with_kernel().when_run("sign kernel", Execution::fails(1));
    let computer = computer.killed_after(4);
    let (exit, _, _) = apply(&computer, &["--add", "signature", "--yes"], "");
    assert_eq!(exit, Exit::Incomplete);
    let shown = plan(&computer, &[]);
    assert!(shown.contains("still expected, for: kernel"), "{shown}");
    assert!(shown.contains("Better not restart yet: signature"));
}

#[test]
fn says_that_the_restart_cannot_be_remembered() {
    let computer = with_kernel().forgetting_restarts();
    let (exit, output, _) = apply(&computer, &["--add", "signature", "--yes"], "y\n");
    assert_eq!(exit, Exit::Success);
    assert_eq!(output.matches("cannot remember").count(), 1, "{output}");
    assert_eq!(computer.restarts(), [Restart::Normal]);
}

/// The personal key of the catalogue, and a font that does not need it.
const PERSONAL_KEY: &str = r#"
format = 1

[[modification]]
id = "key"
mode = "auto"
when_any = ["secure-boot", "setup-mode", "personal-key"]
needs_setup_mode = true
title = "Personal Key"
windows = "Driver signature enforcement"
summary = "Creates a key."
check = "check key"
takes_effect = "restart"
needed_to_start = true
commands = "enrol key"

[[modification]]
id = "kernel"
mode = "optional"
default = false
requires = ["key"]
title = "Fast Kernel"
windows = "None"
summary = "Installs a kernel."
check = "check kernel"
takes_effect = "restart"
commands = "install kernel"

[[modification]]
id = "fonts"
mode = "auto"
title = "Fonts"
windows = "Fonts"
summary = "Installs fonts."
check = "check fonts"
commands = "install fonts"
"#;

fn with_firmware(firmware: impl Fn(FakeMachine) -> FakeMachine, fonts: i32) -> FakeComputer {
    with_firmware_and(PERSONAL_KEY, firmware, fonts)
}

fn with_firmware_and(
    catalogue: &str,
    firmware: impl Fn(FakeMachine) -> FakeMachine,
    fonts: i32,
) -> FakeComputer {
    let machine = firmware(FakeMachine::fedora("45", "GNOME"))
        .file(INSTALLED_CATALOGUE, catalogue)
        .command("check key", 1, "")
        .command("check kernel", 1, "")
        .command("check fonts", fonts, "");
    let applied = |check| Execution::succeeds().changing(check, 0);
    FakeComputer::new(machine)
        .when_run("enrol key", applied("check key"))
        .when_run("install fonts", applied("check fonts"))
}

/// Comes just before the question about the restart.
const OFFER: &str = "\nRemember your choices, ";

const FIRMWARE_QUESTION: &str = "
Save your work before restarting.
Restart now into the firmware settings?
  y: restart into the firmware settings, for what is above
  n, or Enter: do not restart now
Your answer [y/N]: ";

#[test]
fn a_key_set_aside_is_explained_after_the_rest() {
    // With and without something else to apply.
    for (fonts, title) in [(1, "Report:"), (0, "Nothing to apply.")] {
        let computer = with_firmware(|m| m.secure_boot(true, None), fonts);
        let (exit, output, _) = apply(&computer, &["--yes", "--add", "key"], "n\ny\n");
        assert_eq!(exit, Exit::Success);
        let (_, end) = output.split_once(title).unwrap();
        assert!(
            end.contains("Remaining step: key is to come later"),
            "{end}"
        );
        assert!(end.contains(FIRMWARE_QUESTION), "{end}");
        assert_eq!(computer.restarts(), [Restart::FirmwareSettings]);
        assert!(!computer.executed().contains(&"enrol key".into()));
    }
}

/// What is shown between the report and the question.
fn setup_mode_steps(machine: impl Fn(FakeMachine) -> FakeMachine) -> String {
    let computer = with_firmware(|m| machine(m).secure_boot(true, None), 0);
    let (_, output, _) = apply(&computer, &["--yes", "--add", "key"], "");
    let (_, end) = output.split_once("\nNothing to apply.\n").unwrap();
    assert!(end.contains(FIRMWARE_QUESTION), "{end}");
    end.split_once(OFFER).unwrap().0.into()
}

#[test]
fn guides_to_the_setup_mode_just_before_the_question() {
    assert_eq!(
        setup_mode_steps(|m| m),
        "
Remaining step: key is to come later. Its key can only be enrolled while the firmware is in Setup Mode. The \
firmware enters it when its platform key, called PK, is erased, often from a menu called \"Custom Mode\". \
Custom Mode alone is not Setup Mode.

Take a photo of the steps below, or write them down: you will not see them in the firmware settings. Have your \
BitLocker and LUKS recovery keys at hand too: Windows or an encrypted disk may ask for them.

  1. Restart into the firmware settings, also called BIOS: answer the question below, or later run systemctl \
reboot --firmware-setup.
  2. Open \"Secure Boot\", often in \"Security\" or \"Boot\". You may first have to show the advanced settings, \
often with F7.
  3. If there is a \"Secure Boot Mode\", set it to \"Custom\". The next choice may then be in \"Key Management\".
  4. Choose what erases the PK, and confirm. Its name varies: \"Reset to Setup Mode\", \"Delete PK\" in \"PK \
Options\", \"Clear Secure Boot Keys\" or \"Delete all Secure Boot variables\".
  5. Expected result: the firmware shows \"Setup Mode\" or \"Setup\", or no PK any more. Secure Boot is then off: \
this is normal.
  6. Save and exit, often with F10. Back in Fedora, run the same command again, or run pixodrome-cli apply and \
choose \"CachyOS\" when it asks what you want to do: it will offer to enrol the key.

Do not choose \"Restore Factory Keys\", \"Reset All Keys\", \"Install Default Secure Boot Keys\" or \"Enroll \
all Factory Default keys\", even if the firmware offers it: that puts the PK back and leaves Setup Mode.
If you do not find these choices, leave without saving: nothing changes, and Fedora starts as before.
"
    );
}

#[test]
fn what_waits_for_the_key_is_promised_for_the_next_run() {
    let computer = with_firmware(|m| m.secure_boot(true, None), 0);
    let (_, output, _) = apply(&computer, &["--yes", "--add", "kernel"], "");
    for text in [
        "Remaining step: key is to come later, with what needs it: kernel. ",
        "choose \"CachyOS\" when it asks what you want to do: it will offer to enrol the key, then to apply what needs it: kernel.",
    ] {
        assert!(output.contains(text), "{text}\n{output}");
    }
}

#[test]
fn a_dell_is_only_guided_to_the_setup_mode_on_request() {
    let dell = |m: FakeMachine| m.secure_boot(true, None).made_by("Dell Inc.", "", 3, "");
    let computer = with_firmware(dell, 1);
    let (exit, output, _) = apply(&computer, &["--yes", "--add", "kernel"], "y\n");
    assert_eq!(exit, Exit::Success);
    let left_out = "Warning: key is left out, with what needs it: kernel. ";
    assert!(output.contains(left_out), "{output}");
    let (_, end) = output.split_once("Report:").unwrap();
    for absent in ["firmware", "Restart", "Setup Mode"] {
        assert!(!end.contains(absent), "{absent}\n{output}");
    }
    assert_eq!(computer.restarts(), []);
    assert!(computer.executed().contains(&"install fonts".into()));

    let computer = with_firmware(dell, 1);
    let (_, output, _) = apply(&computer, &["--yes", "--add", "key"], "n\ny\n");
    let (_, end) = output.split_once("Report:").unwrap();
    let (before, steps) = end.split_once("\n  1. ").unwrap();
    assert!(
        before.contains("Your computer may no longer start: "),
        "{end}"
    );
    // The computer may not start again: this is the last time to read it.
    for repair in [
        "leave the other keys",
        "\n- black screen, with a light that blinks 3 times in amber, then 2 times in white: ",
        "to the output of the motherboard",
        "\n- \"No Bootable Device\", or ",
        "\"Expert Key Management\"",
        "\"Reset All Keys\"",
        "without your personal key",
    ] {
        assert!(before.contains(repair), "{repair}\n{end}");
    }
    assert!(steps.contains(FIRMWARE_QUESTION), "{end}");
    assert_eq!(computer.restarts(), [Restart::FirmwareSettings]);
    assert!(!setup_mode_steps(|m| m).contains("may no longer start"));
}

#[test]
fn gives_the_path_of_a_known_brand() {
    const ASUS: &str = "ASUSTeK COMPUTER INC.";
    const MSI: &str = "Micro-Star International Co., Ltd.";
    const GIGABYTE: &str = "Gigabyte Technology Co., Ltd.";
    for (vendor, chassis, version, path, avoid) in [
        (
            ASUS,
            3,
            "",
            &[
                "\"Boot\"",
                "\"Custom\"",
                "\"Key Management\"",
                "\"Clear Secure Boot Keys\"",
            ][..],
            "\"Install Default Secure Boot Keys\"",
        ),
        (
            ASUS,
            10,
            "",
            &[
                "\"Security\"",
                "\"Key Management\"",
                "\"Reset To Setup Mode\"",
            ],
            "\"Restore Factory Keys\"",
        ),
        (
            MSI,
            3,
            "",
            &[
                "\"Security\"",
                "\"Custom\"",
                "\"Delete all Secure Boot variables\"",
            ],
            "\"Enroll all Factory Default keys\"",
        ),
        (
            GIGABYTE,
            3,
            "",
            &[
                "\"Boot\"",
                "\"Custom\"",
                "\"Reset To Setup Mode\"",
                "without saving",
            ],
            "\"Restore Factory Keys\"",
        ),
        (
            "LENOVO",
            10,
            "ThinkPad T14 Gen 5",
            &["\"Security\"", "\"Reset to Setup Mode\""],
            "\"Clear All Secure Boot Keys\"",
        ),
        (
            "Framework",
            10,
            "",
            &[
                "\"Administer Secure Boot\"",
                "\"PK Options\"",
                "\"KEK Options\"",
                "\"DB Options\"",
            ],
            "\"Erase all Secure Boot Settings\"",
        ),
    ] {
        let text = setup_mode_steps(|m| m.made_by(vendor, vendor, chassis, version));
        let (steps, after) = text.split_once("\nDo not choose ").unwrap();
        let (_, mut rest) = steps.split_once("  2. ").unwrap();
        for name in path {
            let found = rest.split_once(name);
            rest = found
                .unwrap_or_else(|| panic!("{name} missing or misplaced\n{text}"))
                .1;
        }
        assert!(!steps.contains(avoid), "{text}");
        assert!(after.contains(avoid), "{text}");
        assert!(after.contains("not tried"), "{text}");
        assert!(rest.contains("Expected result:"), "{text}");
        assert!(rest.contains("choose \"CachyOS\""), "{text}");
        assert!(!text.contains("Its name varies"), "{text}");
    }
}

/// Nothing that Pixodrome runs puts the list of forbidden programs back.
#[test]
fn warns_when_the_path_of_a_brand_erases_the_forbidden_programs() {
    const ASUS: &str = "ASUSTeK COMPUTER INC.";
    const MSI: &str = "Micro-Star International Co., Ltd.";
    let steps = |vendor: &'static str, chassis, version: &'static str| {
        setup_mode_steps(move |m| m.made_by(vendor, vendor, chassis, version))
    };
    for (vendor, chassis, erases) in [
        (ASUS, 3, "This may also erase the dbx"),
        (ASUS, 10, "This may also erase the dbx"),
        (MSI, 3, "This also erases the dbx"),
    ] {
        let text = steps(vendor, chassis, "");
        let (_, after) = text.split_once("Expected result:").unwrap();
        assert!(after.contains(erases), "{text}");
        assert!(after.contains("does not put it back"), "{text}");
    }
    assert!(!steps("LENOVO", 10, "ThinkPad X1").contains("erase the dbx"));

    let msi = || with_firmware(|m| m.secure_boot(true, None).made_by(MSI, MSI, 3, ""), 0);
    let (output, _) = styled(msi, &["--yes", "--add", "key"], "");
    assert_shows(
        &output,
        &["\n\u{1b}[33mThis also erases the dbx\u{1b}[0m, "],
    );
}

#[test]
fn a_restart_can_open_the_firmware_settings_or_not() {
    let catalogue = PERSONAL_KEY.replace(
        "check = \"check fonts\"",
        "check = \"check fonts\"\ntakes_effect = \"restart\"",
    );
    for (answer, restarts) in [
        ("n\ny\n", &[Restart::Normal][..]),
        ("n\nf\n", &[Restart::FirmwareSettings]),
        ("n\n\n", &[]),
    ] {
        let machine = |m: FakeMachine| m.secure_boot(true, None);
        let computer = with_firmware_and(&catalogue, machine, 1);
        let (_, output, _) = apply(&computer, &["--yes", "--add", "key"], answer);
        let question = "
Restart now?
  y: restart normally, without opening the firmware settings
  f: restart into the firmware settings, for what is above
  n, or Enter: do not restart now
Your answer [y/f/N]: ";
        assert!(output.contains(question), "{output}");
        assert_eq!(computer.restarts(), restarts, "{answer}");
    }
}

const NORMAL_QUESTION: &str = "
Restart now?
  y: restart normally, without opening the firmware settings
  n, or Enter: do not restart now
Your answer [y/N]: ";

#[test]
fn a_key_just_enrolled_only_needs_a_normal_restart() {
    let check = "
Remaining step: restart normally, then run Pixodrome again. It checks whether Secure Boot is back on, and shows \
what to do if it is not. There is nothing to do in the firmware settings for now.
";
    let computer = with_firmware(|m| m.setup_mode(None), 1);
    let (exit, output, _) = apply(&computer, &["--yes", "--add", "key"], "n\nf\n");
    assert_eq!(exit, Exit::Success);
    assert!(report(&output).contains(check), "{output}");
    assert!(output.ends_with(&format!(
        "{NORMAL_QUESTION}\nNot restarted: do it when you are ready.\n"
    )));
    assert_eq!(computer.restarts(), []);

    // The firmware has left the Setup Mode, and the restart is still to come.
    let mut computer = computer;
    computer.machine = std::mem::take(&mut computer.machine)
        .secure_boot(false, None)
        .personal_key();
    let (_, output, _) = apply(&computer, &["--yes", "--add", "key"], "n\ny\n");
    assert!(output.contains("Restart expected"), "{output}");
    assert!(output.contains(check), "{output}");
    assert!(output.contains(NORMAL_QUESTION), "{output}");
    assert!(!output.contains("still off"), "{output}");
    assert_eq!(computer.restarts(), [Restart::Normal]);

    let computer =
        with_firmware(|m| m.setup_mode(None), 1).when_run("enrol key", Execution::fails(1));
    let (_, output, _) = apply(&computer, &["--yes", "--add", "key"], "f\n");
    assert!(report(&output).contains("Do not turn it back on yet"));
    assert!(!report(&output).contains(check), "{output}");
    assert_eq!(computer.restarts(), []);
}

/// After the restart, with the key enrolled.
fn restarted(secure_boot: bool, fonts: i32) -> FakeComputer {
    let mut computer = with_firmware(|m| m.secure_boot(secure_boot, None).personal_key(), fonts);
    computer.machine = std::mem::take(&mut computer.machine).command("check key", 0, "");
    computer
}

#[test]
fn asks_nothing_once_secure_boot_is_back_on() {
    let (exit, output, _) = apply(&restarted(true, 0), &["--yes"], "");
    assert_eq!(exit, Exit::Success);
    assert!(output.ends_with("\nNothing to apply.\n"), "{output}");
    assert!(!output.contains("Information"), "{output}");
}

#[test]
fn shows_how_to_turn_secure_boot_back_on_if_the_firmware_did_not() {
    let computer = restarted(false, 0);
    let (exit, output, _) = apply(&computer, &["--yes"], "n\ny\n");
    assert_eq!(exit, Exit::Success);
    let plan = "\nInformation: your personal key, key, is enrolled, but Secure Boot is off. ";
    assert!(output.contains(plan), "{output}");
    let (_, end) = output.split_once("\nNothing to apply.\n").unwrap();
    assert_eq!(
        end.split_once(OFFER).unwrap().0,
        "
To turn Secure Boot back on: your personal key is enrolled, but this firmware did not turn Secure Boot back on by \
itself. The computer works without it: do this when you like.

Take a photo of the steps below, or write them down: you will not see them in the firmware settings.

  1. Restart into the firmware settings, also called BIOS: answer the question below, or later run systemctl \
reboot --firmware-setup.
  2. Open \"Secure Boot\", often in \"Security\" or \"Boot\". You may first have to show the advanced settings, \
often with F7.
  3. Turn Secure Boot on. If there is a \"Secure Boot Mode\", leave it on \"Custom\".
  4. Save and exit, often with F10. Back in Fedora, run Pixodrome again: it checks whether Secure Boot is on.

Do not restore the factory keys, even if the firmware offers it: that would erase your personal key. This choice \
may be called \"Restore Factory Keys\", \"Reset All Keys\", \"Install Default Secure Boot Keys\", \"Enroll all Factory Default keys\" \
or \"Restore Secure Boot to Factory Settings\".
If you do not find these choices, or if Secure Boot is already on there, leave without saving: nothing changes, and \
Fedora starts as before.
"
    );
    assert_eq!(computer.restarts(), [Restart::FirmwareSettings]);

    // It prevents nothing.
    let computer = restarted(false, 1);
    let (exit, output, _) = apply(&computer, &["--yes"], "");
    assert_eq!(exit, Exit::Success);
    assert!(computer.executed().contains(&"install fonts".into()));
    assert!(report(&output).contains(FIRMWARE_QUESTION), "{output}");
}

#[test]
fn turns_secure_boot_back_on_with_the_names_of_a_known_brand() {
    for (vendor, chassis, version, names) in [
        (
            "ASUSTeK COMPUTER INC.",
            3,
            "",
            &["\"Boot\"", "\"OS Type\"", "\"Windows UEFI mode\""][..],
        ),
        (
            "ASUSTeK COMPUTER INC.",
            10,
            "",
            &["\"Security\"", "\"Secure Boot Control\""],
        ),
        (
            "Micro-Star International Co., Ltd.",
            3,
            "",
            &["\"Settings\"", "\"Security\"", "\"Custom\""],
        ),
        ("LENOVO", 10, "ThinkPad T14 Gen 5", &["\"Security\""]),
        (
            "Framework",
            10,
            "",
            &["\"Administer Secure Boot\"", "\"Enforce Secure Boot\""],
        ),
        // Without a source for this one, the general steps.
        ("Gigabyte Technology Co., Ltd.", 3, "", &["often in"]),
    ] {
        let mut computer = restarted(false, 0);
        computer.machine =
            std::mem::take(&mut computer.machine).made_by(vendor, vendor, chassis, version);
        let (_, output, _) = apply(&computer, &["--yes"], "");
        let (_, mut rest) = output.split_once("  2. ").unwrap();
        for name in names {
            let found = rest.split_once(name);
            rest = found.unwrap_or_else(|| panic!("{name}\n{output}")).1;
        }
        assert!(rest.contains("Do not restore the factory keys"), "{output}");
        let general = names == ["often in"];
        assert_eq!(output.contains("not tried"), !general, "{output}");
    }
}

/// What the personal key signs.
const SIGNATURE: &str = r#"
[[modification]]
id = "signature"
mode = "auto"
when_any = ["secure-boot", "setup-mode", "personal-key"]
requires = ["key"]
title = "Signature"
windows = "Signed system files"
summary = "Signs the kernel."
check = "check signature"
takes_effect = "restart"
needed_to_start = true
commands = "sign kernel"
"#;

/// A kernel that Secure Boot refuses, whatever signs it.
const OTHER_KERNEL: &str = r#"
[[modification]]
id = "other-kernel"
mode = "optional"
default = true
when_none = ["secure-boot", "setup-mode", "personal-key"]
conflicts = ["driver"]
title = "Other Kernel"
windows = "None"
summary = "Installs another kernel."
check = "check other-kernel"
takes_effect = "restart"
needed_to_start = true
commands = "install other-kernel"

[[modification]]
id = "driver"
mode = "optional"
default = false
conflicts = ["other-kernel"]
title = "Driver"
windows = "None"
summary = "Installs a driver."
commands = "install driver"
"#;

/// The restart that ends the enrolment may turn Secure Boot back on by itself.
#[test]
fn does_not_restart_into_a_secure_boot_that_would_refuse_a_kernel() {
    let computer = |other_kernel: i32| {
        let catalogue = format!("{PERSONAL_KEY}{SIGNATURE}{OTHER_KERNEL}");
        let mut computer = with_firmware_and(&catalogue, |m| m.setup_mode(None), 0);
        computer.machine = std::mem::take(&mut computer.machine)
            .command("check signature", 1, "")
            .command("check other-kernel", other_kernel, "");
        let signed = Execution::succeeds().changing("check signature", 0);
        computer.when_run("sign kernel", signed)
    };
    let not_yet = "Do not restart yet: ";

    let ready = computer(1);
    let (_, output, _) = apply(&ready, &["--yes", "--add", "key"], "n\ny\n");
    assert!(!output.contains(not_yet), "{output}");
    assert_eq!(ready.restarts(), [Restart::Normal]);

    let sign = "signature is needed, and this plan leaves it out";
    let remove = "other-kernel is installed, and cannot be used with Secure Boot";
    for (options, other_kernel, why) in [
        (
            &["--yes", "--add", "key", "--refuse", "signature"][..],
            1,
            sign,
        ),
        (&["--yes", "--add", "key"], 0, remove),
    ] {
        let computer = computer(other_kernel);
        // The same once the key is enrolled, when only the restart is left.
        for _ in 0..2 {
            let (exit, output, _) = apply(&computer, options, "y\n");
            assert_eq!(exit, Exit::Success);
            // In the plan, then at the end.
            assert_eq!(output.matches(not_yet).count(), 2, "{output}");
            assert_eq!(output.matches(why).count(), 2, "{output}");
            // A kernel can also stay, if it is not the default one.
            let keeps_it = output.contains("--add kernel-fedora-default");
            assert_eq!(keeps_it, why == remove, "{output}");
            assert!(!output.contains("Restart now"), "{output}");
            assert_eq!(computer.restarts(), []);
        }
    }

    // Repaired: the restart is proposed again.
    let computer = computer(0);
    apply(&computer, &["--yes", "--add", "key"], "");
    computer.machine.change_command("check other-kernel", 1, "");
    let (_, output, _) = apply(&computer, &["--yes", "--add", "key"], "n\ny\n");
    assert!(!output.contains(not_yet), "{output}");
    assert_eq!(computer.restarts(), [Restart::Normal]);
}

#[test]
fn what_to_do_about_refused_kernels_is_said_once_for_all() {
    let third = OTHER_KERNEL.replace("other-kernel", "third-kernel");
    let third = third.replace("\"driver\"", "\"third-driver\"");
    let catalogue = format!("{PERSONAL_KEY}{OTHER_KERNEL}{third}");
    let mut computer = with_firmware_and(&catalogue, |m| m.setup_mode(None), 0);
    computer.machine = std::mem::take(&mut computer.machine)
        .command("check other-kernel", 0, "")
        .command("check third-kernel", 0, "");
    let (_, output, _) = apply(&computer, &["--yes", "--add", "key"], "y\n");
    // In the plan, then at the end.
    for told in [
        "other-kernel is installed, and cannot be used with Secure Boot",
        "third-kernel is installed, and cannot be used with Secure Boot",
        "Remove the CachyOS kernels",
        "Without a kernel of Fedora to start, this changes nothing",
    ] {
        assert_eq!(output.matches(told).count(), 2, "{told}: {output}");
    }
}

#[test]
fn secure_boot_stays_off_until_the_kernel_is_signed() {
    let unsigned = |result: Execution| {
        let catalogue = format!("{PERSONAL_KEY}{SIGNATURE}");
        let firmware = |m: FakeMachine| m.secure_boot(false, None).personal_key();
        let mut computer = with_firmware_and(&catalogue, firmware, 0);
        computer.machine = std::mem::take(&mut computer.machine)
            .command("check key", 0, "")
            .command("check signature", 1, "");
        computer.when_run("sign kernel", result)
    };
    let signed = || Execution::succeeds().changing("check signature", 0);
    let not_yet = "Do not turn Secure Boot back on yet: ";
    let steps = "To turn Secure Boot back on: ";

    let computer = unsigned(signed());
    let (_, output, _) = apply(&computer, &["--yes"], "n\nf\n");
    // The plan signs it.
    assert!(!output.contains(not_yet), "{output}");
    assert!(report(&output).contains(steps), "{output}");
    assert_eq!(computer.restarts(), [Restart::FirmwareSettings]);

    let computer = unsigned(Execution::fails(1));
    let (_, output, _) = apply(&computer, &["--yes"], "y\n");
    assert!(report(&output).contains("Better not restart yet: signature is not done"));
    assert!(!report(&output).contains(steps), "{output}");
    assert_eq!(computer.restarts(), []);

    let refused = || unsigned(signed());
    let (output, _) = styled(refused, &["--yes", "--refuse", "signature"], "y\n");
    let (_, end) = output.split_once("Nothing to apply.").unwrap();
    let label =
        "\n\u{1b}[33mDo not turn Secure Boot back on yet\u{1b}[0m: this computer is not ready";
    assert!(end.contains(label), "{output}");
    assert!(!end.contains(steps), "{output}");
    assert!(!end.contains("Restart now"), "{output}");
}

#[test]
fn without_a_personal_key_the_factory_keys_come_first() {
    let computer = with_firmware(|m| m.setup_mode(None), 0);
    // No key comes without a request, even with --yes.
    let (_, output, _) = apply(&computer, &["--yes"], "n\ny\n");
    assert_eq!(computer.executed(), [""; 0]);
    let (_, end) = output.split_once("Nothing to apply.").unwrap();
    assert!(end.contains("first restore the factory keys"), "{output}");
    assert!(end.contains(FIRMWARE_QUESTION), "{output}");
    assert_eq!(computer.restarts(), [Restart::FirmwareSettings]);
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

/// Extensions of GNOME: root installs them, then alice turns them on.
const EXTENSIONS: &str = r#"
format = 1

[[modification]]
id = "phone"
mode = "auto"
title = "Phone"
windows = "Phone Link"
summary = "Installs an extension, then turns it on."
takes_effect = "new-session"
check = "check phone"
check_extensions_off = "all are off"
commands = "install phone"
user_commands = "turn on phone"

[[modification]]
id = "icons"
mode = "auto"
title = "Icons"
windows = "Notification area"
summary = "Installs another extension, then turns it on."
takes_effect = "new-session"
check = "check icons"
check_extensions_off = "all are off"
commands = "install icons"
user_commands = "turn on icons"
"#;

fn extensions() -> FakeComputer {
    let machine = FakeMachine::fedora("45", "GNOME")
        .file(INSTALLED_CATALOGUE, EXTENSIONS)
        .command("check phone", 1, "")
        .command("check icons", 1, "")
        .command("all are off", 1, "");
    let turned_on = |check| Execution::succeeds().changing(check, 0);
    FakeComputer::new(machine)
        .when_run("install phone", Execution::succeeds())
        .when_run("install icons", Execution::succeeds())
        .when_run_in_session("turn on phone", turned_on("check phone").printing("on"))
        .when_run_in_session("turn on icons", turned_on("check icons"))
}

const ROOT: [&str; 2] = ["install phone", "install icons"];
const IN_SESSION: [&str; 2] = ["turn on phone", "turn on icons"];

#[test]
fn finishes_in_the_session_once_the_helper_has_ended() {
    let computer = extensions();
    let (exit, output, errors) = apply(&computer, &["--yes"], "");
    let (_, progress) = output.split_once("[1/2]").unwrap();
    assert_eq!(
        progress,
        " Phone (1 left after it)
   Result: not finished: its administrator commands succeeded, those of your session remain

[2/2] Icons (0 left after it)
   Result: not finished: its administrator commands succeeded, those of your session remain

In your session: Phone
   | on
   Result: applied, active at your next session

In your session: Icons
   Result: applied, active at your next session

Report:
- Phone (phone): applied, active at your next session
- Icons (icons): applied, active at your next session

Log out, then in again, to use: phone, icons.
"
    );
    assert_eq!((exit, errors.as_str()), (Exit::Success, ""));
    assert_eq!(computer.executed(), ROOT);
    assert_eq!(computer.executed_in_session(), IN_SESSION);

    // Nothing remains, even before the next session.
    let (exit, output, _) = apply(&computer, &["--yes"], "");
    assert_eq!(exit, Exit::Success);
    assert!(output.contains("Nothing to apply."));
}

#[test]
fn the_session_only_finishes_what_root_has_done() {
    let computer = extensions().when_run("install phone", Execution::fails(1));
    let (exit, output, _) = apply(&computer, &["--yes"], "");
    assert_eq!(exit, Exit::Incomplete);
    assert!(output.contains("- Phone (phone): failed: one of its commands ended with the error 1"));
    assert!(output.contains("- Icons (icons): applied, active at your next session"));
    assert_eq!(computer.executed_in_session(), ["turn on icons"]);
}

#[test]
fn a_failure_in_the_session_is_named_and_stops_nothing() {
    let failing = Execution::fails(1).printing("The key is not writable");
    for (execution, why) in [
        (
            failing,
            "one of its commands ended with the error 1\n  Its last messages:\n   | The key is not writable\n",
        ),
        // As gsettings does when it cannot reach its service.
        (
            Execution::succeeds(),
            "its commands succeeded, but its check says that it is still to do\n",
        ),
        (
            Execution::cannot_start(io::ErrorKind::NotFound),
            "its commands could not be started\n",
        ),
    ] {
        let computer = extensions().when_run_in_session("turn on phone", execution);
        let (exit, output, _) = apply(&computer, &["--yes"], "");
        assert_eq!(exit, Exit::Incomplete);
        let expected = format!(
            "- Phone (phone): failed: {why}- Icons (icons): applied, active at your next session\n"
        );
        assert!(report(&output).starts_with(&expected), "{output}");
        assert!(output.ends_with("\nLog out, then in again, to use: icons.\n"));
    }
}

#[test]
fn applying_again_finishes_what_an_interruption_left_for_the_session() {
    // The helper dies after the first extension, before its report.
    let mut computer = extensions().killed_after(4);
    let (exit, _, errors) = apply(&computer, &["--yes"], "");
    assert_eq!(exit, Exit::Incomplete);
    assert!(errors.contains("Run this command again"));
    assert_eq!(computer.executed_in_session(), [""; 0]);

    computer.live_on();
    let (exit, output, _) = apply(&computer, &["--yes"], "");
    assert_eq!(exit, Exit::Success);
    assert!(output.contains("- Phone (phone): applied, active at your next session"));
    assert_eq!(computer.executed_in_session(), IN_SESSION);
}

#[test]
fn says_that_all_the_extensions_are_turned_off() {
    let computer = extensions();
    computer.machine.change_command("all are off", 0, "");
    let (exit, output, _) = apply(&computer, &["--yes"], "");
    assert_eq!(exit, Exit::Success);
    let off = "applied, but not active: you have turned off all GNOME extensions, and Pixodrome \
        does not change that choice. If you turn them on again, this one is active from your next \
        session";
    // Logging out would change nothing.
    assert_eq!(
        report(&output),
        format!("- Phone (phone): {off}\n- Icons (icons): {off}\n")
    );

    // That choice does not make them to do again.
    let (_, output, _) = apply(&computer, &["--yes"], "");
    assert!(output.contains("Nothing to apply."));
}

#[test]
fn a_stop_still_finishes_in_the_session_what_root_has_done() {
    let stopped = Execution::succeeds().stopped_meanwhile();
    let computer = extensions().when_run("install phone", stopped);
    let (exit, output, _) = apply(&computer, &["--yes"], "");
    assert_eq!(exit, Exit::Incomplete);
    assert!(report(&output).starts_with(
        "- Phone (phone): applied, active at your next session\n- Icons (icons): not started\n"
    ));
    assert_eq!(computer.executed_in_session(), ["turn on phone"]);
}

/// The key that Secure Boot needs for the driver, asked for by the latter itself
/// without Secure Boot.
const MOK: &str = r#"
format = 1

[[modification]]
id = "key"
mode = "auto"
when = ["secure-boot"]
title = "Key"
windows = "Driver signature enforcement"
summary = "Asks to trust a key."
check = "check key"
takes_effect = "restart"
check_pending = "check request"
mok_request = "is key missing"
commands = "request key"

[[modification]]
id = "driver"
mode = "auto"
title = "Driver"
windows = "Graphics driver"
summary = "Installs a driver."
check = "check driver"
takes_effect = "restart"
mok_request = "is key missing"
commands = "install driver"
"#;

fn with_mok_screen(secure_boot: bool, deletions: &str) -> FakeComputer {
    let machine = FakeMachine::fedora("45", "GNOME")
        .secure_boot(secure_boot, None)
        .file(INSTALLED_CATALOGUE, MOK)
        .command("is key missing", 0, "")
        .command("check key", 1, "")
        .command("check request", 1, "")
        .command("check driver", 1, "");
    let applied = |check| Execution::succeeds().changing(check, 0);
    FakeComputer::new(machine)
        .when_run("request key", applied("check request"))
        .when_run("install driver", applied("check driver"))
        .listing_mok_requests("[key 1]", deletions)
}

/// The code that the commands were given.
fn mok_code(computer: &FakeComputer) -> String {
    let codes = computer.mok_codes();
    codes.into_iter().flatten().next().unwrap()
}

#[test]
fn shows_the_mok_code_at_once_then_again_with_the_steps_of_the_blue_screen() {
    let computer = with_mok_screen(true, "[key 1]");
    let (exit, output, errors) = apply(&computer, &["--yes"], "y\nn\ny\n");
    let code = mok_code(&computer);
    assert_eq!((exit, errors.as_str()), (Exit::Success, ""));
    // The plan was shown before the code existed.
    let (before, progress) = output.split_once("[1/2] Key").unwrap();
    assert!(!before.contains(&code));
    let (during, end) = progress.split_once("Report:\n").unwrap();
    let noted = format!("Write down this code, or take a photo of it: {code}\n");
    assert!(during.find(&noted).unwrap() < during.find("Result:").unwrap());
    assert_eq!(during.matches(&code).count(), 1);
    let (_, end) = end.split_once("active after the restart\n").unwrap();
    assert_eq!(
        end,
        format!(
            "
At the next start, a blue screen in English will ask for this code:

    {code}

Write it down or take a photo of it now, with the steps below: Pixodrome keeps it nowhere. It only has \
lowercase letters: l is the letter L. Type it without Shift nor Caps Lock, then press Enter. Nothing appears \
while you type. With a Dvorak, bépo or Turkish F keyboard, press the keys where a US keyboard has these letters.

On that screen, in this order:
  1. Choose \"Enroll MOK\", \"Continue\", \"Yes\", then type the code.
  2. The menu comes back with \"Reboot\" selected: do not press Enter on it. Go down to \"Delete MOK\", then \
\"Continue\", \"Yes\", and type the same code.
  3. Only then, choose \"Reboot\".
If a countdown is shown first, press a key before its end. A request that you do not confirm there is lost.
If you lose the code before restarting, run this command again with the same options: it cancels these requests \
and makes them again with a new code.

Have you written down or photographed this code? [y/N]\x20
After the restart, still to do or to confirm: key.
Remember your choices, to resume them after the restart? [Y/n]\x20
Not saved.

Save your work before restarting.
Restart now?
  y: restart normally, without opening the firmware settings
  n, or Enter: do not restart now
Your answer [y/N]:\x20
Restarting. GNOME may name the applications that have unsaved work, and ask you to confirm. Without an answer, \
it restarts after a minute.
"
        )
    );
    assert_eq!(computer.restarts(), [Restart::Normal]);
    for log in [computer.root_logs(), computer.copies()].concat() {
        assert!(!log.contains(&code), "{log}");
    }
}

#[test]
fn does_not_propose_to_restart_before_the_code_is_noted() {
    for answer in ["", "\n", "n\ny\n"] {
        let computer = with_mok_screen(true, "");
        let (exit, output, _) = apply(&computer, &["--yes"], answer);
        assert_eq!(exit, Exit::Success);
        assert!(!output.contains("Delete MOK"));
        assert!(!output.contains("Restart now"));
        let last = format!("before you restart the computer: {}\n", mok_code(&computer));
        assert!(output.ends_with(&last), "{output}");
        assert_eq!(computer.restarts(), []);
    }
}

#[test]
fn a_lost_code_has_a_way_out() {
    const AGAIN: &str = "run this command again with the same options";
    // The request waits, but it is still to do: a new application makes it again.
    let computer = with_mok_screen(true, "");
    for _ in 0..2 {
        let (_, output, _) = apply(&computer, &["--yes"], "");
        assert!(output.contains(AGAIN), "{output}");
    }
    assert_eq!(
        computer.executed(),
        ["request key", "install driver", "request key"]
    );
    let codes = computer.mok_codes();
    assert_eq!(codes[0], codes[1]);
    assert_ne!(codes[0], codes[2]);

    // Nothing would run again.
    let computer = with_mok_screen(false, "");
    let (_, output, _) = apply(&computer, &["--yes"], "");
    assert!(!output.contains(AGAIN));
    assert!(output.contains("choose \"Continue boot\" on that screen: the driver works"));
}

#[test]
fn does_not_promise_that_a_code_is_the_right_one_after_a_failure() {
    let failing = |computer: FakeComputer| {
        let computer = computer.when_run("request key", Execution::fails(1));
        computer.when_run("install driver", Execution::fails(1))
    };
    let older = failing(with_mok_screen(true, ""));
    let (exit, output, _) = apply(&older, &["--yes"], "y\ny\n");
    assert_eq!(exit, Exit::Incomplete);
    assert!(output.contains("or for the one of an earlier application"));
    assert!(!output.contains("Have you written"));

    let nothing = failing(with_mok_screen(true, "")).listing_mok_requests("", "");
    let (_, output, _) = apply(&nothing, &["--yes"], "y\ny\n");
    let forgotten = format!("Forget the code {}", mok_code(&nothing));
    assert!(output.contains(&forgotten), "{output}");

    // The helper dies after the code: nothing says what was asked for.
    let killed = with_mok_screen(true, "").killed_after(3);
    let (exit, output, _) = apply(&killed, &["--yes"], "y\ny\n");
    assert_eq!(exit, Exit::Incomplete);
    let code = format!("it may ask for the code {},", mok_code(&killed));
    assert!(output.contains(&code), "{output}");
}

#[test]
fn a_recalled_restart_keeps_the_instructions_of_the_blue_screen() {
    const HAS_CODE: &str = "Do you still have this code? [y/N]";
    // The driver is done, and its request waits: nothing is left to run.
    let refused = || {
        let computer = with_mok_screen(false, "[key 1]");
        apply(&computer, &["--yes"], "n\n");
        computer
    };
    let computer = refused();
    let shown = plan(&computer, &[]);
    assert!(shown.contains("a blue screen in English will ask for the code"));
    assert!(!shown.contains(&mok_code(&computer)));
    let (_, output, _) = apply(&computer, &["--yes"], "y\nn\ny\n");
    let (_, end) = output.split_once("Nothing to apply.").unwrap();
    for shown in [
        "will ask for the code that Pixodrome gave you: ",
        "1. Choose \"Enroll MOK\"",
        "Go down to \"Delete MOK\"",
        "choose \"Continue boot\" on that screen",
        HAS_CODE,
    ] {
        assert!(end.contains(shown), "{shown} in {end}");
    }
    assert!(!end.contains(&mok_code(&computer)));
    assert_eq!(computer.restarts(), [Restart::Normal]);

    let computer = refused();
    let (_, output, _) = apply(&computer, &["--yes"], "n\ny\n");
    assert!(output.contains(HAS_CODE));
    assert!(!output.contains("Restart now"));
    assert_eq!(computer.restarts(), []);

    // A new application of the request replaces the code: only the new one counts.
    let computer = with_mok_screen(true, "");
    apply(&computer, &["--yes"], "");
    let (_, output, _) = apply(&computer, &["--yes"], "y\nn\ny\n");
    assert!(!output.contains(HAS_CODE));
    assert_eq!(computer.restarts(), [Restart::Normal]);

    // The user leaves the request out this time: it still waits, and running it
    // again would give a new code.
    let computer = with_mok_screen(true, "");
    apply(&computer, &["--yes"], "");
    let (_, output, _) = apply(&computer, &["--refuse", "key", "--yes"], "");
    assert!(
        output.contains("with the options that you used then"),
        "{output}"
    );
}

/// The text without the codes of the styles. Those of the commands themselves
/// were removed before.
fn unstyled(text: &str) -> String {
    let mut parts = text.split("\u{1b}[");
    let first = parts.next().unwrap().to_owned();
    parts.fold(first, |text, part| text + part.split_once('m').unwrap().1)
}

/// What a terminal shows of this application, on the standard output then on the
/// error output. Checks that the same one elsewhere, or with `NO_COLOR`, gives
/// the same text without any code, and that no log has any.
fn styled(computer: impl Fn() -> FakeComputer, options: &[&str], answer: &str) -> (String, String) {
    let shown = |columns: Option<usize>, no_color| {
        let mut computer = computer();
        computer.machine = std::mem::take(&mut computer.machine).env("NO_COLOR", no_color);
        let terminal = columns.map(|columns| Terminal { columns });
        let (_, output, errors) = apply_in(terminal, &computer, options, answer);
        for log in [computer.root_logs(), computer.copies()].concat() {
            assert!(!log.contains("u001b[0m"), "{log}");
            assert!(!log.contains('\u{1b}'), "{log}");
        }
        // Each application has its own code.
        let code = computer.mok_codes().into_iter().flatten().next();
        let hidden = |text: String| match &code {
            Some(code) => text.replace(code, "CODE"),
            None => text,
        };
        (hidden(output), hidden(errors))
    };
    let (output, errors) = shown(Some(10_000), None);
    let plain = shown(None, None);
    for text in [&plain.0, &plain.1] {
        assert!(!text.contains('\u{1b}'), "{text}");
    }
    assert_eq!((unstyled(&output), unstyled(&errors)), plain);
    assert_eq!(shown(Some(10_000), Some("1")), plain);
    (output, errors)
}

fn assert_shows(output: &str, expected: &[&str]) {
    for expected in expected {
        assert!(output.contains(expected), "{expected:?} in {output}");
    }
}

#[test]
fn tells_the_progress_and_the_results_apart_at_a_glance() {
    let failing = || {
        let removal = Execution::succeeds().transaction(&["E old-tool 1-1", "E game 1-1"]);
        computer()
            .with_unreachable_repositories(&["games"], 0)
            .without_logind()
            .when_run(
                "install driver",
                Execution::fails(1).printing("no: package"),
            )
            .when_run("remove old-tool", removal)
    };
    let (output, _) = styled(failing, &["--add", "driver-tool"], "y\n");
    assert_shows(
        &output,
        &[
            "\u{1b}[33mWarning\u{1b}[0m: these repositories do not answer",
            "\n\u{1b}[1mApply 4 changes to this computer? [y/N]\u{1b}[0m ",
            "\u{1b}[33mWarning\u{1b}[0m: the system did not let",
            "\n\u{1b}[1m[1/4] Graphics Driver\u{1b}[0m (3 left after it)\n",
            "   Result: \u{1b}[31mfailed\u{1b}[0m: one of its commands",
            "   Result: \u{1b}[32mapplied\u{1b}[0m\n",
            "   \u{1b}[33m- remove\u{1b}[0m old-tool.x86_64 1-1\n",
            "   \u{1b}[31m- remove\u{1b}[0m game.x86_64 1-1 \u{1b}[31m(NOT EXPECTED)\u{1b}[0m\n",
            "   \u{1b}[31m! blocked, nothing of it is done\u{1b}[0m: game\n",
            "\n\u{1b}[1;4mReport:\u{1b}[0m\n",
            "- \u{1b}[1mDriver Tool\u{1b}[0m (driver-tool): \u{1b}[33mskipped, because this failed\u{1b}[0m: Graphics",
            "\n\u{1b}[33mNot everything is applied.\u{1b}[0m Run",
        ],
    );

    let stopped =
        || computer().when_run("install driver", Execution::succeeds().stopped_meanwhile());
    let (output, _) = styled(stopped, &["--yes"], "");
    assert_shows(
        &output,
        &[
            "\n\u{1b}[33mStopping\u{1b}[0m: Graphics Driver is being finished",
            "(fonts): \u{1b}[36mnot started\u{1b}[0m\n",
        ],
    );

    let (_, errors) = styled(|| computer().already_applying(), &["--yes"], "");
    assert_shows(
        &errors,
        &["\u{1b}[31mThe administrator program refused this list\u{1b}[0m: "],
    );
    let (_, errors) = styled(|| computer().not_authorised(126), &["--yes"], "");
    assert_shows(&errors, &["\u{1b}[33mYou did not give the password."]);
}

#[test]
fn tells_the_steps_to_follow_apart_at_a_glance() {
    let mok = || with_mok_screen(true, "[key 1]");
    let (output, _) = styled(mok, &["--yes"], "y\nn\ny\n");
    assert_shows(
        &output,
        &[
            "   \u{1b}[7mWrite down this code, or take a photo of it\u{1b}[0m: \u{1b}[1mCODE\u{1b}[0m\n",
            "\n\u{1b}[7mAt the next start, a blue screen in English will ask for this code\u{1b}[0m:\n\n    \u{1b}[1mCODE\u{1b}[0m\n",
            "\n  \u{1b}[7m1.\u{1b}[0m Choose \"Enroll MOK\"",
            "\n  \u{1b}[7m3.\u{1b}[0m Only then",
            "\n\u{1b}[1mHave you written down or photographed this code? [y/N]\u{1b}[0m ",
            "\n\u{1b}[1mRestart now?\u{1b}[0m\n  y: restart normally",
            "\n\u{1b}[1mYour answer [y/N]:\u{1b}[0m ",
        ],
    );
    styled(mok, &["--yes"], "n\n");
    let failed = || {
        mok()
            .when_run("request key", Execution::fails(1))
            .when_run("install driver", Execution::fails(1))
    };
    let (output, _) = styled(failed, &["--yes"], "");
    assert_shows(
        &output,
        &["\n\u{1b}[7mBefore restarting, run this command again"],
    );

    let session = ["--refuse", "mok", "--yes"];
    let (output, _) = styled(effects, &session, "");
    assert_shows(
        &output,
        &["\n\u{1b}[7mLog out, then in again, to use\u{1b}[0m: groups.\n"],
    );
    let building = || effects().building_a_driver(Build::NeverEnds);
    let (output, _) = styled(building, &["--yes"], "");
    assert_shows(&output, &["\n\u{1b}[33mDo not restart yet\u{1b}[0m: "]);
    let (output, _) = styled(|| effects().refusing_to_restart(), &["--yes"], "n\ny\n");
    assert_shows(
        &output,
        &["\u{1b}[31mThe computer did not restart\u{1b}[0m (Operation inhibited"],
    );

    let set_aside = || with_firmware(|m| m.secure_boot(true, None), 0);
    let (output, _) = styled(set_aside, &["--yes", "--add", "key"], "");
    assert_shows(
        &output,
        &[
            "\n\u{1b}[32mNothing to apply.\u{1b}[0m\n",
            "\n\u{1b}[7mRemaining step\u{1b}[0m: key is to come later",
            "\n\u{1b}[7mTake a photo of the steps below, or write them down\u{1b}[0m: ",
            "\n  \u{1b}[7m1.\u{1b}[0m Restart into the firmware settings",
            "\n\u{1b}[33mDo not choose\u{1b}[0m \"Restore Factory Keys\"",
            "\n\u{1b}[1mRestart now into the firmware settings?\u{1b}[0m\n  y: ",
        ],
    );
    let key = ["--yes", "--add", "key"];
    let (output, _) = styled(|| with_firmware(|m| m.setup_mode(None), 1), &key, "");
    assert_shows(
        &output,
        &[
            "\n\u{1b}[33mInformation\u{1b}[0m: Secure Boot stays off at least until",
            "\n\u{1b}[7mRemaining step\u{1b}[0m: restart normally",
        ],
    );
    let (output, _) = styled(|| restarted(false, 0), &["--yes"], "");
    assert_shows(
        &output,
        &[
            "\n\u{1b}[7mTo turn Secure Boot back on\u{1b}[0m: your personal key",
            "\n  \u{1b}[7m1.\u{1b}[0m Restart into the firmware settings",
            "\n\u{1b}[33mDo not restore\u{1b}[0m the factory keys",
        ],
    );
    let dell = || with_firmware(|m| m.secure_boot(true, None).made_by("Dell", "", 3, ""), 0);
    styled(dell, &["--yes"], "");
    let (output, _) = styled(dell, &["--yes", "--add", "key"], "");
    let risk = "\n\u{1b}[33mYour computer may no longer start\u{1b}[0m: ";
    let repair = "\n\u{1b}[7mIf it does not start, this is the repair that Dell gives\u{1b}[0m, ";
    assert_shows(&output, &[risk, repair]);
}

#[test]
fn the_recall_of_a_restart_stands_out() {
    let after = |computer: FakeComputer, options: &[&str]| {
        apply(&computer, options, "");
        computer
    };
    let unsigned = || {
        let computer = with_kernel().when_run("sign kernel", Execution::fails(1));
        after(computer, &["--add", "signature", "--yes"])
    };
    let (output, _) = styled(unsigned, &["--yes"], "");
    assert_shows(
        &output,
        &[
            "\n\u{1b}[33mWarning\u{1b}[0m: a restart is still expected, for: kernel, settings. ",
            "\n\u{1b}[7mRestart expected\u{1b}[0m: it is still needed for kernel, settings.\n",
            "\n\u{1b}[33mBetter not restart yet\u{1b}[0m: signature is not done",
        ],
    );
    let requested = || after(with_mok_screen(false, ""), &["--yes"]);
    let (output, _) = styled(requested, &["--yes"], "");
    assert_shows(
        &output,
        &[
            "\n\u{1b}[7mAt the next start, a blue screen in English will ask for the code that \
             Pixodrome gave you\u{1b}[0m: ",
            "\n\u{1b}[1mDo you still have this code? [y/N]\u{1b}[0m ",
        ],
    );
    let uncertain = || {
        let mut computer = with_mok_screen(false, "");
        let expected = r#"{"modifications":["driver"],
            "mok_screen":{"requests":["enroll"],"code_is_certain":false}}"#;
        computer.machine = std::mem::take(&mut computer.machine)
            .file("/run/pixodrome-restart.json", expected)
            .command("check driver", 0, "");
        computer
    };
    let (output, _) = styled(uncertain, &["--yes"], "");
    let again = "\n\u{1b}[7mBefore restarting\u{1b}[0m: run this command again with the options";
    // This code may not be the right one, but without any there is no way to answer.
    let has_code = "\n\u{1b}[1mDo you still have this code? [y/N]\u{1b}[0m ";
    assert_shows(&output, &[again, has_code]);
    assert!(!output.contains("Restart now"), "{output}");

    let forgetful = || with_kernel().forgetting_restarts();
    let (output, _) = styled(forgetful, &["--yes"], "");
    let lost = "\u{1b}[33mPixodrome cannot remember that a restart is expected\u{1b}[0m: ";
    assert_shows(&output, &[lost]);
}
