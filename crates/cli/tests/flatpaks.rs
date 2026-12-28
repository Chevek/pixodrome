//! The Flatpaks, updated with the system, and the firmware updates, only announced.

mod harness;

use harness::fake_computer::fake_machine::FakeMachine;
use harness::fake_computer::{Execution, FakeComputer, Other};
use harness::run_apply;
use pixodrome_application::FIRMWARE_UPDATES;
use pixodrome_application::session::Restart;
use pixodrome_application::update::flatpaks::{Installation, UPDATE_SYSTEM, UPDATE_USER};
use pixodrome_application::update::{ARM, PREPARE};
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

const RESTART: &str = "\nRestart now to install them? [y/N] ";
const APPLY: &str = "\nApply 1 change to this computer? [y/N] ";

fn up_to_date(desktop: &str) -> FakeComputer {
    let machine = FakeMachine::fedora("45", desktop)
        .file(INSTALLED_CATALOGUE, CATALOGUE)
        .command("check fonts", 1, "");
    FakeComputer::new(machine).when_run(
        "install fonts",
        Execution::succeeds().changing("check fonts", 0),
    )
}

fn computer() -> FakeComputer {
    let updates = Execution::succeeds().transaction(&["U app 2-1", "O app 1-1"]);
    up_to_date("GNOME").with_updates(updates)
}

fn apply(computer: &FakeComputer, options: &[&str], answers: &str) -> (Exit, String, String) {
    run_apply(None, computer, options, answers)
}

#[test]
fn updates_both_installations_before_the_system() {
    let computer = computer()
        .with_flatpaks(
            Installation::User,
            Execution::succeeds().printing("Updating mine"),
        )
        .with_flatpaks(
            Installation::System,
            Execution::succeeds().printing("Updating ours"),
        );
    let (_, output, errors) = apply(&computer, &[], "y\ny\nn\n");

    // Those of the user in the session, never as root.
    assert_eq!(computer.executed_in_session(), [UPDATE_USER.trim()]);
    let as_root = [UPDATE_SYSTEM.trim(), PREPARE.trim(), ARM];
    assert_eq!(computer.executed(), as_root);
    let order = [
        "To download: 100.0 MiB.\n",
        "Your Flatpak applications are updated too, without waiting for the restart. The size of \
         their updates is not known in advance, and comes on top.\n",
        "\nInstall the system updates first? [y/N] ",
        "Updating your own Flatpak applications.",
        "   | Updating mine\n",
        "Updating the Flatpak applications of the system.",
        "   | Updating ours\n",
        "Preparing the system updates.",
        RESTART,
    ];
    let places: Vec<_> = order.iter().map(|text| output.find(text)).collect();
    assert!(places.iter().all(Option::is_some), "{output}");
    assert!(places.is_sorted(), "{output}");
    assert!(!output.contains("Warning: Flatpak"), "{output}");
    assert_eq!(errors, "");
    assert_eq!(computer.restarts(), [Restart::Normal]);

    let copy = computer.copies().pop().unwrap();
    assert!(copy.contains("$ installation=--user"), "{copy}");
    assert!(copy.contains("| Updating mine"), "{copy}");
}

#[test]
fn waits_for_every_agreement() {
    // To the updates, then to a metered connection.
    for answers in ["n\nn\n", "y\nn\nn\n"] {
        let computer = computer()
            .metered(Some(1))
            .with_flatpaks(Installation::User, Execution::succeeds())
            .with_flatpaks(Installation::System, Execution::succeeds());
        apply(&computer, &[], answers);
        assert_eq!(computer.executed_in_session(), [""; 0]);
        assert_eq!(computer.executed(), [""; 0]);
    }
}

#[test]
fn without_a_flatpak_nothing_is_shown() {
    let computer = computer();
    let (_, output, _) = apply(&computer, &[], "y\ny\nn\n");
    assert!(output.contains(RESTART));
    assert!(!output.contains("Flatpak"), "{output}");
    assert_eq!(computer.executed_in_session(), [""; 0]);
}

/// Flatpak goes on without this one.
fn failing(flatpak: &str) -> Execution {
    Execution::fails(1)
        .printing("Error: Failed to update it: no space")
        .printing(&format!("Not updated: {flatpak}"))
}

#[test]
fn names_those_that_fail_and_goes_on() {
    let computer = computer()
        .with_flatpaks(Installation::User, failing("org.mine.Game/x86_64/stable"))
        .with_flatpaks(Installation::System, failing("org.ours.Chat/x86_64/stable"));
    let (_, output, _) = apply(&computer, &[], "y\ny\nn\n");
    let warning = "Warning: Flatpak could not update these, or look for their updates: org.mine.Game, \
         org.ours.Chat. Everything else goes on. To try again later: flatpak update\n";
    let (before, _) = output.split_once(RESTART).expect(&output);
    // Where the user looks: just before the question.
    let last = before.rfind(warning).expect(before);
    assert!(before.rfind("   | ").unwrap() < last, "{before}");
    assert_eq!(output.matches(warning).count(), 1);
    assert_eq!(computer.restarts(), [Restart::Normal]);
}

#[test]
fn names_those_whose_repository_does_not_answer() {
    // Flatpak succeeds then.
    let line = |flatpak| {
        format!(
            "F: Warning: Treating remote fetch error as non-fatal since {flatpak} is already \
             installed: While fetching https://dl.flathub.org: Could not resolve hostname"
        )
    };
    let flatpaks = Execution::succeeds()
        .printing(&line("runtime/org.base.Platform/x86_64/1"))
        .printing(&line("app/org.ours.Chat/x86_64/stable"))
        .printing("Nothing to update.");
    let computer = computer().with_flatpaks(Installation::System, flatpaks);
    let (_, output, _) = apply(&computer, &[], "y\ny\nn\n");
    assert!(
        output.contains("look for their updates: org.base.Platform, org.ours.Chat. "),
        "{output}"
    );
}

#[test]
fn a_long_list_is_cut() {
    let flatpaks = (10..25).fold(Execution::fails(1), |execution, n| {
        execution.printing(&format!("Not updated: org.app{n}/x86_64/stable"))
    });
    let computer = computer().with_flatpaks(Installation::System, flatpaks);
    let (_, output, _) = apply(&computer, &[], "y\ny\nn\n");
    assert!(output.contains("org.app19 and 5 others. "), "{output}");
}

#[test]
fn a_flatpak_that_does_not_run_is_said_without_a_name() {
    for flatpaks in [
        Execution::is_killed(),
        Execution::cannot_start(std::io::ErrorKind::NotFound),
    ] {
        let computer = computer().with_flatpaks(Installation::User, flatpaks);
        let (_, output, _) = apply(&computer, &[], "y\ny\nn\n");
        let warning = "Warning: Flatpak could not update the applications. Everything else";
        assert!(output.contains(warning), "{output}");
        assert_eq!(computer.restarts(), [Restart::Normal]);
    }
}

#[test]
fn a_failure_leaves_the_application_possible() {
    // DNF has nothing to prepare: the application follows at once.
    let computer = up_to_date("GNOME")
        .with_updates(Execution::succeeds().transaction(&[]))
        .with_flatpaks(Installation::System, failing("org.ours.Chat/x86_64/stable"));
    let (exit, output, _) = apply(&computer, &[], "y\ny\n");
    let (before, _) = output.split_once(APPLY).expect(&output);
    assert!(
        before.contains("Warning: Flatpak could not update these"),
        "{before}"
    );
    assert_eq!(exit, Exit::Success);
}

#[test]
fn flatpaks_alone_require_nothing() {
    // They may announce updates that do not exist.
    let computer = up_to_date("GNOME")
        .with_flatpaks(Installation::System, Execution::succeeds())
        .with_flatpaks(Installation::User, Execution::succeeds());
    let (exit, output, _) = apply(&computer, &[], "y\n");
    assert!(!output.contains("Flatpak"), "{output}");
    assert_eq!(exit, Exit::Success);
    assert_eq!(computer.executed(), ["install fonts"]);
    assert_eq!(computer.executed_in_session(), [""; 0]);
}

#[test]
fn never_says_that_nothing_changed_after_the_flatpaks() {
    let changed = "but Flatpak applications may already be updated.";
    let with_flatpaks =
        |computer: FakeComputer| computer.with_flatpaks(Installation::User, Execution::succeeds());

    let (_, output, _) = apply(&with_flatpaks(computer()), &[], "y\nn\n");
    let cancelled =
        format!("The updates are cancelled. No system package was installed, {changed}\n");
    assert!(output.contains(&cancelled), "{output}");

    let dismissed = with_flatpaks(computer()).not_authorised(126);
    let (_, _, errors) = apply(&dismissed, &[], "y\n");
    let why = format!("You did not give the password. No system package was changed, {changed}\n");
    assert_eq!(errors, why);
}

#[test]
fn a_stop_during_the_flatpaks_prepares_nothing() {
    let computer = computer().with_flatpaks(
        Installation::System,
        Execution::succeeds().stopped_meanwhile(),
    );
    let (_, output, _) = apply(&computer, &[], "y\ny\n");
    assert!(output.contains("The updates are cancelled."), "{output}");
    assert_eq!(computer.executed(), [UPDATE_SYSTEM.trim()]);
}

/// Shortened from what fwupdmgr 2.1.10 writes for its test device.
const WEBCAM: &str = r#"{
  "Devices": [
    {
      "Name": "Integrated Webcam™",
      "DeviceId": "08d460be0f1f9f128413f816022a6439e0078018",
      "Version": "1.2.2",
      "Releases": [ { "Version": "1.2.4" }, { "Version": "1.2.3" } ]
    },
    { "Name": "Dock", "Releases": [ {} ] }
  ]
}"#;

#[test]
fn firmware_updates_are_announced_with_the_tool_of_the_desktop() {
    for (desktop, tool) in [("GNOME", "Software"), ("KDE", "Discover")] {
        let computer = up_to_date(desktop);
        computer.machine.change_output(FIRMWARE_UPDATES, WEBCAM);
        let (exit, output, _) = apply(&computer, &["--yes"], "");
        let note = format!(
            "Note: firmware updates are waiting for these devices: Integrated Webcam™ (1.2.2 -> \
             1.2.4), Dock. Pixodrome does not install them: to do it yourself, open {tool}.\n"
        );
        assert!(output.contains(&note), "{output}");
        // They prevent nothing, and nothing else is run.
        assert_eq!(exit, Exit::Success);
        assert_eq!(computer.executed(), ["install fonts"]);
    }
}

#[test]
fn says_nothing_of_the_firmware_without_an_answer() {
    let check = |computer: FakeComputer| {
        let (exit, output, _) = apply(&computer, &[], "y\n");
        assert!(!output.contains("firmware updates"), "{output}");
        assert_eq!(exit, Exit::Success);
    };
    // Absent, or without its service.
    for code in [127, 1] {
        let computer = up_to_date("GNOME");
        computer.machine.change_command(FIRMWARE_UPDATES, code, "");
        check(computer);
    }
    for answer in [r#"{ "Devices": [ ] }"#, r#"{ "Error": {} }"#, "not JSON"] {
        let computer = up_to_date("GNOME");
        computer.machine.change_output(FIRMWARE_UPDATES, answer);
        check(computer);
    }
}

#[test]
fn never_says_that_nothing_changed_once_they_are_updated() {
    // DNF then finds nothing, so the application is proposed at once.
    let computer = || {
        let nothing = Execution::succeeds().transaction(&[]);
        up_to_date("GNOME")
            .with_updates(nothing)
            .with_flatpaks(Installation::User, Execution::succeeds())
    };
    let told = "No system package was changed, but Flatpak applications may already be updated.";
    let (exit, output, _) = apply(&computer(), &[], "y\nn\n");
    let (_, after) = output.split_once(APPLY).unwrap();
    assert_eq!((exit, after.trim()), (Exit::NothingApplied, told));

    let other = computer().with_an_update_meanwhile_of(Other::Unknown);
    let (_, output, _) = apply(&other, &[], "y\nn\n");
    assert!(!output.contains("Nothing was changed."), "{output}");
}
