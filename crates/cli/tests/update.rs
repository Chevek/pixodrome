//! The preliminary update, that `pixodrome-cli apply` proposes first, with the real root
//! helper on a simulated machine.

mod harness;

use std::io::ErrorKind;

use harness::fake_computer::fake_machine::FakeMachine;
use harness::fake_computer::restarts::DesktopAnswer;
use harness::fake_computer::{Control, Execution, FakeComputer, Other, Start};
use harness::run_apply;
use pixodrome_application::CHECK_UPDATES;
use pixodrome_application::session::Restart;
use pixodrome_application::update::{ARM, CLEAN, PREPARE};
use pixodrome_cli::Exit;
use pixodrome_engine::INSTALLED_CATALOGUE;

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
"#;

const FIRST: &str = "\nInstall the system updates first? [y/N] ";
const RESTART: &str = "\nRestart now to install them? [y/N] ";
const APPLY: &str = "\nApply 1 change to this computer? [y/N] ";

fn computer(updates: Execution) -> FakeComputer {
    let machine = FakeMachine::fedora("45", "GNOME")
        .file(INSTALLED_CATALOGUE, CATALOGUE)
        .command("check fonts", 1, "");
    FakeComputer::new(machine)
        .when_run(
            "install fonts",
            Execution::succeeds().changing("check fonts", 0),
        )
        .with_updates(updates)
}

/// An application and its library to update, with a new dependency.
fn updates() -> Execution {
    let packages = [
        "U app 2-1",
        "O app 1-1",
        "U lib 5-1",
        "O lib 4-1",
        "I new 1-1",
    ];
    Execution::succeeds()
        .transaction(&packages)
        .printing("Downloading 100%")
}

fn apply(computer: &FakeComputer, options: &[&str], answers: &str) -> (Exit, String, String) {
    run_apply(None, computer, options, answers)
}

#[test]
fn installs_the_updates_during_the_restart_then_applies() {
    let computer = computer(updates());

    let (exit, output, errors) = apply(&computer, &[], "y\ny\n");

    let (_, progress) = output.split_once(FIRST).unwrap();
    let (before, after) = progress.split_once(RESTART).unwrap();
    assert!(before.contains("   | Downloading 100%\n"), "{before}");
    assert!(
        before.contains("2 packages to update, 1 to install, none to remove"),
        "{before}"
    );
    assert!(after.contains("\nRestarting."), "{after}");
    assert!(!output.contains(APPLY));
    assert_eq!((exit, errors.as_str()), (Exit::NothingApplied, ""));
    assert_eq!(computer.restarts(), [Restart::Normal]);
    assert!(computer.has_installed_the_updates());

    // Nothing waits any more: the usual question comes at once, with the same choices.
    assert!(computer.saved_choices().exists());
    let (exit, output, _) = apply(&computer, &["--resume"], "y\n");
    assert!(
        !output.contains(FIRST) && output.contains(APPLY),
        "{output}"
    );
    assert!(output.contains(" are installed.\n"), "{output}");
    assert_eq!(exit, Exit::Success);
}

#[test]
fn asks_not_to_log_out_when_the_end_of_the_session_would_end_the_preparation() {
    let computer = computer(updates()).staying_in_the_session();
    let (_, output, _) = apply(&computer, &[], "y\ny\n");
    let (before, _) = output.split_once(RESTART).unwrap();
    // It ends with a question, without a report.
    let warning = "\
Warning: the system did not let Pixodrome run apart from your session (no systemd).
Until this command ends, do not log out and do not close this session.
";
    assert!(before.contains(warning), "{before}");
    assert!(!before.contains("Until the report"), "{before}");
    assert!(computer.has_installed_the_updates());
}

/// Nothing is prepared nor armed, whatever starts this computer again.
fn assert_nothing_waits(computer: &FakeComputer) {
    assert!(!computer.has_a_prepared_update());
    computer.start_again();
    assert!(!computer.has_installed_the_updates());
}

#[test]
fn nothing_is_applied_without_the_updates() {
    for answers in ["n\ny\n", "\ny\n", ""] {
        let computer = computer(updates());
        let (exit, output, _) = apply(&computer, &[], answers);
        let (_, after) = output.split_once(FIRST).unwrap();
        assert!(after.starts_with("\nNothing was changed."), "{after}");
        assert_eq!(exit, Exit::NothingApplied);
        assert_eq!(computer.executed(), [""; 0]);
    }
}

#[test]
fn yes_stops_before_the_updates_with_its_own_exit_code() {
    // The password would never be asked for.
    let computer = computer(updates()).not_authorised(127);
    let (exit, output, errors) = apply(&computer, &["--yes"], "y\ny\n");
    assert!(output.contains("system updates are waiting"), "{output}");
    assert!(output.contains("install them with Software."), "{output}");
    assert!(!output.contains(FIRST));
    assert_eq!((exit, exit as u8), (Exit::UpdatesFirst, 10));
    assert_eq!((errors.as_str(), computer.executed()), ("", vec![]));
}

#[test]
fn nothing_is_required_without_anything_to_apply() {
    let computer = computer(updates());
    computer.machine.change_command("check fonts", 0, "");
    for options in [&[][..], &["--yes"]] {
        let (exit, output, _) = apply(&computer, options, "");
        assert!(output.contains("Nothing to apply."), "{output}");
        assert!(!output.contains("system updates"), "{output}");
        assert_eq!(exit, Exit::Success);
    }
}

#[test]
fn an_unknown_state_blocks_and_can_be_tried_again() {
    let without_network = || {
        let ids = ["fedora", "fedora-cisco-openh264", "updates"];
        computer(updates()).with_unreachable_repositories(&ids, 0)
    };
    let cause = "could not find out whether system updates are waiting: these repositories of \
                 Fedora do not answer: fedora, updates.\n";
    let computer = without_network();
    let (exit, output, _) = apply(&computer, &[], "y\ny\nn\ny\n");
    assert_eq!(output.matches(cause).count(), 3, "{output}");
    assert_eq!(output.matches("\nTry again? [y/N] ").count(), 3);
    assert!(
        !output.contains(APPLY) && !output.contains(FIRST),
        "{output}"
    );
    assert_eq!(exit, Exit::NothingApplied);

    let (exit, output, _) = apply(&without_network(), &["--yes"], "y\n");
    assert!(
        output.contains(cause) && !output.contains("Try again?"),
        "{output}"
    );
    assert_eq!(exit, Exit::UpdatesFirst);

    // DNF itself fails, or never ends.
    let failing = self::computer(updates());
    let error = "Loading.\nCannot parse the configuration.\n";
    failing.machine.change_command(CHECK_UPDATES, 1, error);
    let mut endless = self::computer(updates());
    let machine = std::mem::take(&mut endless.machine);
    endless.machine = machine.failing_command(CHECK_UPDATES, ErrorKind::TimedOut);
    for (computer, cause) in [
        (
            failing,
            "waiting: DNF failed (Cannot parse the configuration).\n",
        ),
        (endless, "waiting: DNF did not answer in time.\n"),
    ] {
        let (exit, output, _) = apply(&computer, &[], "");
        assert!(output.contains(cause), "{output}");
        assert_eq!(exit, Exit::NothingApplied);
    }
}

#[test]
fn another_repository_that_does_not_answer_is_only_named() {
    let named = "these repositories do not answer, so what comes from them may not be up to date: \
                 copr:someone:games, fedora-cisco-openh264.";
    let ids = ["copr:someone:games", "fedora-cisco-openh264"];
    let up_to_date = computer(updates()).with_unreachable_repositories(&ids, 0);
    let (exit, output, _) = apply(&up_to_date, &[], "y\n");
    assert!(output.contains(named), "{output}");
    assert_eq!(exit, Exit::Success);

    let waiting = computer(updates()).with_unreachable_repositories(&ids, 100);
    let (_, output, _) = apply(&waiting, &[], "n\n");
    assert!(output.contains(named) && output.contains(FIRST), "{output}");
}

#[test]
fn a_successful_update_is_enough_for_a_day() {
    let later = |hours| {
        let computer = computer(updates()).installing_the_updates_hours_ago(hours);
        apply(&computer, &[], "y\ny\n");
        assert!(computer.has_installed_the_updates());
        computer.publish_updates(updates());
        computer
    };
    for (options, answers) in [(&[][..], "y\n"), (&["--yes"], "")] {
        let (exit, output, _) = apply(&later(23), options, answers);
        assert!(output.contains("are installed.\n"), "{output}");
        assert!(
            output.contains("other system updates came out since"),
            "{output}"
        );
        assert!(!output.contains(FIRST), "{output}");
        assert_eq!(exit, Exit::Success);
    }
    let without_network = later(23).with_unreachable_repositories(&["fedora"], 0);
    let (exit, output, _) = apply(&without_network, &[], "y\n");
    assert!(output.contains("could not find out"), "{output}");
    assert_eq!(exit, Exit::Success);

    let (exit, output, _) = apply(&later(25), &[], "n\ny\n");
    assert!(!output.contains("are installed."), "{output}");
    assert!(output.contains(FIRST), "{output}");
    assert_eq!(exit, Exit::NothingApplied);
}

#[test]
fn a_failure_during_the_restart_is_told_and_can_be_tried_again() {
    for start in [Start::Fails, Start::IsCut] {
        let computer = computer(updates()).when_the_update_starts(start);
        apply(&computer, &[], "y\ny\n");
        assert!(!computer.has_installed_the_updates());

        let (exit, output, _) = apply(&computer, &["--yes"], "");
        assert!(output.contains(" failed during the restart."), "{output}");
        assert!(
            output.contains("   | Transaction failed: Rpm transaction failed.\n"),
            "{output}"
        );
        assert_eq!(exit, Exit::UpdatesFirst);

        // What is left is removed first.
        let before = computer.executed().len();
        let (_, output, _) = apply(&computer, &[], "y\ny\n");
        assert!(output.contains(" failed during the restart."), "{output}");
        let again: Vec<_> = computer.executed().split_off(before);
        assert_eq!(again, [CLEAN.trim(), PREPARE.trim(), ARM]);
        assert!(computer.has_installed_the_updates());
        let (exit, output, _) = apply(&computer, &[], "y\n");
        assert!(!output.contains("failed"), "{output}");
        assert_eq!(exit, Exit::Success);
    }
}

#[test]
fn updates_that_the_restart_did_not_run_are_never_a_success() {
    let computer = computer(updates()).when_the_update_starts(Start::RunsNothing);
    apply(&computer, &[], "y\ny\n");
    let (exit, output, _) = apply(&computer, &[], "n\n");
    assert!(
        output.contains(" were not installed by the restart: "),
        "{output}"
    );
    assert!(output.contains(FIRST), "{output}");
    assert_eq!(exit, Exit::NothingApplied);
}

#[test]
fn an_updated_system_that_has_not_restarted_only_proposes_it() {
    let changed = || {
        let computer = computer(updates()).checking_updates(0);
        computer.having_changed_since_the_start(&["systemd", "glibc", "glibc"])
    };
    let warning = "has not restarted since these packages changed: glibc, systemd.";
    let question = "\nRestart now? Save your work before. [y/N] ";

    let computer = changed();
    let (exit, output, _) = apply(&computer, &[], "n\ny\n");
    assert!(output.contains(warning), "{output}");
    assert!(output.contains(question), "{output}");
    assert_eq!((exit, computer.restarts()), (Exit::Success, vec![]));
    // The application goes on: this restart has nothing to resume.
    assert!(!output.contains(SAVED), "{output}");

    let computer = changed();
    let (exit, output, _) = apply(&computer, &["--yes"], "");
    assert!(
        output.contains(warning) && !output.contains(question),
        "{output}"
    );
    assert_eq!(exit, Exit::Success);

    let computer = changed();
    let (exit, output, _) = apply(&computer, &[], "y\n");
    assert!(!output.contains(APPLY), "{output}");
    assert_eq!(exit, Exit::NothingApplied);
    assert_eq!(computer.restarts(), [Restart::Normal]);
    assert!(computer.saved_choices().exists());
}

#[test]
fn without_a_yes_to_the_restart_nothing_is_installed() {
    // The last one is an interface that is gone.
    for answers in ["y\nn\n", "y\n\n", "y\n"] {
        let computer = computer(updates());
        let (exit, output, errors) = apply(&computer, &[], answers);
        assert_eq!((exit, errors.as_str()), (Exit::NothingApplied, ""));
        let (_, after) = output.split_once(RESTART).unwrap();
        assert!(
            after.contains("The updates are cancelled. Nothing was installed.\n"),
            "{after}"
        );
        assert!(!after.contains("Stopping"), "{after}");
        assert_eq!(computer.restarts(), []);
        assert!(!computer.saved_choices().exists());
        assert_nothing_waits(&computer);
    }
}

#[test]
fn a_stop_during_the_preparation_cancels_it() {
    let computer = computer(updates().stopped_meanwhile());
    let (exit, output, _) = apply(&computer, &[], "y\ny\ny\n");
    assert_eq!(exit, Exit::NothingApplied);
    assert!(
        output.contains("Stopping: what is in progress ends first"),
        "{output}"
    );
    assert!(output.contains("The updates are cancelled."), "{output}");
    assert!(!output.contains(RESTART));
    assert_nothing_waits(&computer);
}

/// A game that leaves, and a package replaced by one of another name.
fn removals() -> Execution {
    let packages = [
        "U app 2-1",
        "O app 1-1",
        "E game 1-1",
        "I new-name 1-1",
        "O old-name 1-1",
    ];
    Execution::succeeds()
        .transaction(&packages)
        .printing("Downloading 100%")
}

const REMOVE: &str = "
These packages leave with the updates:
   - remove game.x86_64 1-1
   - remove old-name.x86_64 1-1 (another package takes its place)

Remove these packages, and restart now to install the updates? [y/N] ";

#[test]
fn a_package_that_leaves_is_shown_and_confirmed() {
    let accepted = computer(removals());
    let (exit, output, errors) = apply(&accepted, &[], "y\ny\n");
    let (before, after) = output.split_once(REMOVE).unwrap();
    assert!(
        before.contains("1 package to update, 1 to install, 2 to remove\n"),
        "{before}"
    );
    assert!(!output.contains(RESTART) && !output.contains("NOT EXPECTED"));
    assert!(after.contains("\nRestarting."), "{after}");
    assert_eq!((exit, errors.as_str()), (Exit::NothingApplied, ""));
    assert!(accepted.has_installed_the_updates());

    for answers in ["y\nn\n", "y\n\n", "y\n"] {
        let refused = computer(removals());
        let (exit, output, _) = apply(&refused, &[], answers);
        let (_, after) = output.split_once(REMOVE).unwrap();
        assert!(after.contains("The updates are cancelled. Nothing was installed.\n"));
        assert_eq!(exit, Exit::NothingApplied);
        assert_eq!(refused.restarts(), []);
        assert_nothing_waits(&refused);
    }
}

#[test]
fn an_old_kernel_leaves_without_a_confirmation() {
    let packages = ["I kernel-core 7.1-1", "E kernel-core 6.8-1"];
    let computer = computer(Execution::succeeds().transaction(&packages));
    let (_, output, _) = apply(&computer, &[], "y\ny\n");
    assert!(
        output.contains("- remove kernel-core.x86_64 6.8-1 (old kernel)"),
        "{output}"
    );
    assert!(output.contains(RESTART), "{output}");
    assert!(!output.contains("leave with the updates"), "{output}");
    assert!(computer.has_installed_the_updates());
}

#[test]
fn the_kernel_in_use_never_leaves() {
    let packages = ["I kernel-core 7.1-1", "E kernel-core 7.0-1", "E game 1-1"];
    let computer = computer(Execution::succeeds().transaction(&packages));
    let (exit, output, _) = apply(&computer, &[], "y\ny\n");
    assert_eq!(exit, Exit::NothingApplied);
    assert!(
        output.contains("- remove kernel-core.x86_64 7.0-1 (NOT EXPECTED)"),
        "{output}"
    );
    assert!(
        output.contains(
            "The updates failed: DNF was blocked, as it would have removed the kernel in use, or \
             the one that starts by default: kernel-core. Restart the computer, then try again. If \
             this comes back, either the startup menu does not start the default kernel, and the \
             plan of Pixodrome says it, or another package takes this kernel away. This command \
             shows what DNF would do, and changes nothing: sudo dnf upgrade --assumeno.\n"
        ),
        "{output}"
    );
    assert!(!output.contains(RESTART) && !output.contains("Remove these packages"));
    assert_nothing_waits(&computer);
}

#[test]
fn what_changed_since_the_answer_is_cancelled_and_asked_again() {
    // The second preparation removes packages, which the first answer did not accept.
    let computer = computer(updates()).preparing_something_else_meanwhile(removals());
    let (exit, output, _) = apply(&computer, &[], "y\ny\nn\n");
    let (_, after) = output.split_once(RESTART).unwrap();
    let changed = "Warning: what was prepared has changed before your answer";
    let (_, after) = after.split_once(changed).unwrap();
    assert!(after.contains("Removing what was prepared"), "{after}");
    let (_, after) = after.split_once(REMOVE).unwrap();
    assert!(after.contains("The updates are cancelled."), "{after}");
    assert_eq!(exit, Exit::NothingApplied);
    assert_nothing_waits(&computer);
}

#[test]
fn a_second_yes_accepts_the_new_preparation() {
    let another = computer(updates()).preparing_something_else_meanwhile(removals());
    let (_, output, _) = apply(&another, &[], "y\ny\ny\n");
    assert!(output.contains("\nRestarting."), "{output}");
    assert!(another.has_installed_the_updates());

    // DNF would refuse at the start: the packages are no longer those it knew.
    let installing = computer(updates()).installing_meanwhile(&["I vim 1-1"]);
    let (_, output, _) = apply(&installing, &[], "y\ny\ny\n");
    assert_eq!(output.matches(RESTART).count(), 2, "{output}");
    assert!(installing.has_installed_the_updates());
}

#[test]
fn a_failure_of_dnf_shows_its_messages_and_leaves_nothing() {
    let failing = Execution::fails(1)
        .transaction(&["U app 2-1", "O app 1-1"])
        .printing("No space left on device");
    let computer = computer(failing);
    let (exit, output, _) = apply(&computer, &[], "y\ny\n");
    assert_eq!(exit, Exit::NothingApplied);
    let expected = "The updates failed: DNF ended with the error 1.
The last messages:
   | No space left on device
";
    assert!(output.contains(expected), "{output}");
    assert!(!output.contains(RESTART));
    assert_nothing_waits(&computer);
}

#[test]
fn an_update_that_dnf_cannot_install_is_not_in_the_way() {
    let computer = computer(Execution::succeeds().transaction(&[]));
    let (exit, output, _) = apply(&computer, &[], "y\ny\n");
    assert!(
        output.contains("DNF finds nothing to install for now"),
        "{output}"
    );
    assert!(
        !output.contains(RESTART) && output.contains(APPLY),
        "{output}"
    );
    assert_eq!(exit, Exit::Success);
}

const FOR_OTHER: &str = "\nRestart now to install it? [y/N] ";
const SAVED: &str = "Your choices are saved for 30 days.";

#[test]
fn restarts_first_for_an_update_of_discover_then_looks_at_what_remains() {
    let computer = computer(updates()).with_an_update_of(Other::Discover);
    let (exit, output, _) = apply(&computer, &[], "y\n");
    let (before, after) = output.split_once(FOR_OTHER).unwrap();
    assert!(
        before.contains("already scheduled for the next restart, by Discover"),
        "{before}"
    );
    // Before any search, and any password.
    assert!(!before.contains("Looking for system updates"), "{before}");
    assert!(before.contains(SAVED), "{before}");
    assert!(after.contains("\nRestarting."), "{after}");
    assert_eq!(exit, Exit::NothingApplied);
    assert_eq!(computer.restarts(), [Restart::Normal]);
    assert_eq!(computer.executed(), [""; 0]);

    // Discover did not have everything.
    let (_, output, _) = apply(&computer, &["--resume"], "y\ny\n");
    assert!(
        !output.contains(FOR_OTHER) && output.contains(FIRST),
        "{output}"
    );
    assert!(computer.has_installed_the_updates());
}

#[test]
fn an_update_of_another_tool_stays_and_blocks_without_the_restart() {
    for (other, what) in [
        (Other::Discover, "by Discover"),
        (Other::FedoraUpgrade, "another version of Fedora"),
        (Other::Unknown, "by another tool"),
    ] {
        for answers in ["n\ny\ny\n", ""] {
            // Even if nothing else waits, as an application would cancel it.
            for computer in [computer(updates()), computer(updates()).checking_updates(0)] {
                let computer = computer.with_an_update_of(other);
                let (exit, output, _) = apply(&computer, &[], answers);
                let (before, after) = output.split_once(FOR_OTHER).unwrap();
                assert!(before.contains(what), "{before}");
                assert!(after.starts_with("\nNothing was changed."), "{after}");
                assert!(after.contains("once it is installed"), "{after}");
                assert_eq!(exit, Exit::NothingApplied);
                assert!(computer.has_an_update_of(other));
                assert_eq!(computer.executed(), [""; 0]);
                assert_eq!(computer.restarts(), []);
            }
        }
    }
}

#[test]
fn yes_stops_before_the_update_of_another_tool() {
    let computer = computer(updates()).with_an_update_of(Other::Discover);
    let (exit, output, _) = apply(&computer, &["--yes"], "y\ny\n");
    assert!(output.contains("already scheduled"), "{output}");
    assert!(!output.contains(FOR_OTHER), "{output}");
    assert_eq!(exit, Exit::UpdatesFirst);
    assert_eq!(computer.restarts(), []);
    assert!(computer.has_an_update_of(Other::Discover));
}

#[test]
fn an_update_of_another_tool_waits_for_a_restart_that_did_not_come() {
    let computer = computer(updates())
        .with_an_update_of(Other::Discover)
        .refusing_to_restart();
    let (exit, output, _) = apply(&computer, &[], "y\n");
    assert!(
        output.contains("It stays scheduled: the next restart installs it."),
        "{output}"
    );
    assert_eq!(exit, Exit::NothingApplied);
    assert!(computer.has_an_update_of(Other::Discover));
}

#[test]
fn takes_the_place_of_an_update_of_gnome_software() {
    let computer = computer(updates()).with_an_update_of(Other::Software);
    let (exit, output, errors) = apply(&computer, &[], "y\ny\n");
    assert!(!output.contains(FOR_OTHER), "{output}");
    assert!(output.contains("\nRestarting."), "{output}");
    assert_eq!((exit, errors.as_str()), (Exit::NothingApplied, ""));
    assert!(computer.has_installed_the_updates());
}

/// Nothing takes its place then, and an application would cancel it.
#[test]
fn an_update_of_gnome_software_comes_before_an_application_without_ours() {
    let up_to_date = || computer(updates()).checking_updates(0);
    let updated_today = |code| {
        let computer = computer(updates());
        apply(&computer, &[], "y\ny\n");
        assert!(computer.has_installed_the_updates());
        computer.publish_updates(updates());
        computer.checking_updates(code)
    };
    for computer in [up_to_date(), updated_today(100), updated_today(1)] {
        let computer = computer.with_an_update_of(Other::Software);
        let (executed, restarts) = (computer.executed(), computer.restarts());
        let (exit, output, _) = apply(&computer, &["--yes"], "");
        assert!(
            output.contains(
                "Warning: an update is already scheduled for the next restart, by GNOME Software, \
                 another tool that uses DNF, or Pixodrome before other changes."
            ),
            "{output}"
        );
        assert!(!output.contains(FOR_OTHER), "{output}");
        assert_eq!(exit, Exit::UpdatesFirst);

        let (exit, output, _) = apply(&computer, &[], "n\ny\ny\n");
        let (_, after) = output.split_once(FOR_OTHER).unwrap();
        assert!(after.starts_with("\nNothing was changed."), "{after}");
        assert_eq!(exit, Exit::NothingApplied);
        // This update still comes first, whenever the user restarts.
        assert!(output.contains(SAVED), "{output}");
        assert_eq!(computer.executed(), executed);
        assert_eq!(computer.restarts(), restarts);
        assert!(computer.has_an_update_of(Other::Software));

        apply(&computer, &[], "y\n");
        assert_eq!(computer.restarts().len(), restarts.len() + 1);
        assert!(!computer.has_an_update_of(Other::Software));
        let (exit, output, _) = apply(&computer, &[], "y\n");
        assert_eq!(exit, Exit::Success, "{output}");
    }
}

/// It came once the question was asked, too late to be seen before.
#[test]
fn the_update_of_another_tool_is_never_taken_for_ours() {
    for other in [Other::Discover, Other::FedoraUpgrade] {
        let computer = computer(updates()).with_an_update_meanwhile_of(other);
        let (exit, output, _) = apply(&computer, &[], "y\ny\n");
        assert_eq!(exit, Exit::NothingApplied);
        assert!(
            output.contains("The updates failed: the next restart would not install them."),
            "{output}"
        );
        assert_eq!(computer.restarts(), []);
        assert!(computer.has_an_update_of(other));
        computer.start_again();
        assert!(!computer.has_installed_the_updates());
    }
}

#[test]
fn updates_that_were_agreed_to_wait_for_a_restart_that_did_not_come() {
    let computer = computer(updates()).refusing_to_restart();
    let (_, output, _) = apply(&computer, &[], "y\ny\n");
    // Before the question that follows, which can be interrupted.
    let scheduled = "\nThe updates are scheduled. The next restart installs them. To cancel them \
                     instead: sudo dnf offline clean\n";
    let (_, after) = output.split_once(scheduled).unwrap();
    assert!(after.contains(SAVED), "{after}");
    assert!(
        output.contains(
            "The computer did not restart (Operation inhibited by \"alice\"). The updates stay ready: the next restart \
             installs them."
        ),
        "{output}"
    );
    computer.start_again();
    assert!(computer.has_installed_the_updates());
}

#[test]
fn updates_stay_ready_after_a_restart_cancelled_in_the_desktop() {
    for desktop in ["GNOME", "KDE"] {
        let mut computer = computer(updates()).desktop_answering(DesktopAnswer::Cancelled);
        computer.machine =
            std::mem::take(&mut computer.machine).env("XDG_CURRENT_DESKTOP", Some(desktop));
        let (exit, output, _) = apply(&computer, &[], "y\ny\n");
        assert!(
            output.contains(
                "or an application prevented it. The updates stay ready: the next restart \
                 installs them. Do it when you are ready. To cancel them instead: sudo dnf offline \
                 clean\n"
            ),
            "{output}"
        );
        assert_eq!(exit, Exit::NothingApplied);
        assert_eq!(computer.asked_to_restart(), [desktop]);
        assert_eq!(computer.restarts(), []);
        computer.start_again();
        assert!(computer.has_installed_the_updates());
    }
}

#[test]
fn says_when_what_was_prepared_could_not_be_removed() {
    let computer = computer(updates()).without_cleaning();
    let (_, output, _) = apply(&computer, &[], "y\nn\n");
    assert!(
        output.contains("Warning: what was prepared could not be removed"),
        "{output}"
    );
}

#[test]
fn nothing_starts_without_the_password_nor_without_the_control() {
    let refused = computer(updates()).not_authorised(126);
    let (exit, _, errors) = apply(&refused, &[], "y\ny\n");
    let why = "You did not give the password. Nothing was changed.\n";
    assert_eq!((exit, errors.as_str()), (Exit::NothingApplied, why));
    assert_eq!(refused.executed(), [""; 0]);

    let uncontrolled = computer(updates()).control(Control::NotAsked);
    let (exit, _, errors) = apply(&uncontrolled, &[], "y\ny\n");
    assert_eq!(exit, Exit::NothingApplied);
    assert!(errors.contains("refused to update the system: the control that blocks"));
    assert_eq!(uncontrolled.executed(), [""; 0]);
}

#[test]
fn a_dnf_that_escapes_the_control_is_a_failure() {
    // The control works, but DNF says nothing of this transaction.
    let computer = computer(Execution::succeeds());
    let (exit, output, _) = apply(&computer, &[], "y\ny\n");
    assert_eq!(exit, Exit::NothingApplied);
    assert!(
        output.contains("DNF worked without the control"),
        "{output}"
    );
    assert_nothing_waits(&computer);
}

#[test]
fn a_helper_that_dies_is_never_a_success() {
    // The report is the seventh line, and the agreement comes after the fifth.
    for lines in 1..7 {
        let computer = computer(updates()).killed_after(lines);
        let (exit, output, errors) = apply(&computer, &[], "y\ny\n");
        assert_eq!(exit, Exit::NothingApplied, "after {lines} lines");
        assert!(errors.contains("ended without a report"), "{errors}");
        assert!(!output.contains("Restarting."));
        assert_eq!(computer.restarts(), []);
    }
}

#[test]
fn updates_that_wait_for_their_restart_are_not_prepared_again() {
    let computer = computer(updates()).refusing_to_restart();
    apply(&computer, &[], "y\ny\n");
    let before = computer.executed();

    let (exit, output, _) = apply(&computer, &[], "n\n");
    let (told, after) = output.split_once(FOR_OTHER).unwrap();
    assert!(told.contains("already prepared and scheduled"), "{told}");
    assert!(!told.contains("Looking for system updates"), "{told}");
    assert!(after.contains("stays scheduled"), "{after}");
    assert_eq!(exit, Exit::NothingApplied);
    let (exit, output, _) = apply(&computer, &["--yes"], "");
    assert!(!output.contains(FOR_OTHER), "{output}");
    assert_eq!(exit, Exit::UpdatesFirst);
    assert_eq!(computer.executed(), before);

    // DNF would refuse to install them: the packages are no longer the same.
    computer.update_by_hand();
    let (_, output, _) = apply(&computer, &[], "n\n");
    assert!(output.contains(FIRST), "{output}");
}

#[test]
fn says_that_a_downloaded_fedora_is_replaced() {
    let told = "Warning: the packages of Fedora 45 are downloaded, but not scheduled. The system \
                updates take their place.";
    let downloaded = computer(updates()).with_a_downloaded_fedora();
    let (_, output, _) = apply(&downloaded, &[], "n\n");
    let (before, _) = output.split_once(FIRST).unwrap();
    assert!(before.contains(told), "{before}");
    let (_, output, _) = apply(&computer(updates()), &[], "n\n");
    assert!(!output.contains("are downloaded"), "{output}");
}

#[test]
fn an_update_scheduled_during_the_question_is_not_cancelled() {
    for (other, by) in [
        (Other::Discover, "by Discover"),
        (Other::Software, "by GNOME Software"),
    ] {
        let computer = computer(updates())
            .checking_updates(0)
            .with_an_update_before_the_answer_of(other);
        let (exit, output, _) = apply(&computer, &[], "y\n");
        let (_, after) = output.split_once(APPLY).unwrap();
        assert!(after.contains(by), "{after}");
        assert!(after.contains("since the question was asked. Nothing was changed."));
        assert_eq!(exit, Exit::NothingApplied);
        assert_eq!(computer.executed(), [""; 0]);
        assert!(computer.has_an_update_of(other));
    }
}

#[test]
fn an_update_that_was_never_scheduled_has_no_result() {
    let computer = computer(updates()).with_an_update_meanwhile_of(Other::Discover);
    apply(&computer, &[], "y\ny\n");
    computer.start_again();
    let (_, output, _) = apply(&computer, &[], "n\n");
    assert!(output.contains(FIRST), "{output}");
    assert!(!output.contains("were not installed"), "{output}");
}

#[test]
fn an_older_failure_is_over_once_the_system_was_updated_by_hand() {
    for start in [Start::Fails, Start::RunsNothing] {
        let computer = computer(updates()).when_the_update_starts(start);
        apply(&computer, &[], "y\ny\n");
        computer.update_by_hand();
        computer.publish_updates(updates());
        let (_, output, _) = apply(&computer, &[], "n\n");
        assert!(output.contains(FIRST), "{output}");
        assert!(
            !output.contains("The system updates prepared on"),
            "{output}"
        );
    }
}
