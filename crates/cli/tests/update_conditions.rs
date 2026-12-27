//! What `pixodrome-cli apply` says and asks before the updates of the system are
//! downloaded: their size, the space, the connection, then the battery before the restart.

mod harness;

use harness::fake_computer::fake_machine::FakeMachine;
use harness::fake_computer::{Execution, FakeComputer};
use harness::run_apply;
use pixodrome_application::session::Restart;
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
const METERED: &str = "\nDownload on this connection anyway? [y/N] ";
const RESTART: &str = "\nRestart now to install them? [y/N] ";

fn computer() -> FakeComputer {
    let machine = FakeMachine::fedora("45", "GNOME")
        .file(INSTALLED_CATALOGUE, CATALOGUE)
        .command("check fonts", 1, "");
    let updates = Execution::succeeds().transaction(&["U app 2-1", "O app 1-1"]);
    FakeComputer::new(machine)
        .when_run(
            "install fonts",
            Execution::succeeds().changing("check fonts", 0),
        )
        .with_updates(updates)
}

fn apply(computer: &FakeComputer, answers: &str) -> (Exit, String) {
    let (exit, output, _) = run_apply(None, computer, &[], answers);
    (exit, output)
}

#[test]
fn shows_the_size_of_the_download_before_the_question() {
    for (size, shown) in [(94, "94.0 MiB"), (1536, "1.5 GiB")] {
        let computer = computer().needing(size, &[(size, 9000, "/dev/sda3", "/")]);
        let (_, output) = apply(&computer, "y\ny\n");
        let (before, _) = output.split_once(FIRST).unwrap();
        assert!(
            before.contains(&format!("To download: {shown}.\n")),
            "{before}"
        );
        assert_eq!(computer.restarts(), [Restart::Normal]);
    }
}

#[test]
fn a_size_that_is_not_known_prevents_nothing() {
    let computer = computer().without_known_needs();
    let (_, output) = apply(&computer, "y\ny\n");
    let (before, _) = output.split_once(FIRST).unwrap();
    assert!(
        before.contains("could not calculate the size of the download"),
        "{before}"
    );
    assert_eq!(computer.restarts(), [Restart::Normal]);
}

#[test]
fn says_where_space_is_missing_and_downloads_nothing() {
    let disk = "/dev/sda3";
    let boot = (150, 40, "/dev/sda2", "/boot");
    let cases = [
        // What is downloaded and what is installed share the same disk.
        (
            vec![(600, 1000, disk, "/"), (700, 1000, disk, "/")],
            vec!["Not enough space on /: 1.3 GiB needed, 1000.0 MiB free, 300.0 MiB missing.\n"],
        ),
        // Each on its own, one is enough and the other is not.
        (
            vec![(600, 500, "/dev/sdb1", "/var"), (700, 1000, disk, "/")],
            vec![
                "Not enough space on /var: 600.0 MiB needed, 500.0 MiB free, 100.0 MiB missing.\n",
            ],
        ),
        (
            vec![(600, 500, disk, "/"), (0, 500, disk, "/"), boot],
            vec![
                "Not enough space on /: 600.0 MiB needed, 500.0 MiB free, 100.0 MiB missing.\n",
                "Not enough space on /boot: 150.0 MiB needed, 40.0 MiB free, 110.0 MiB missing.\n",
            ],
        ),
    ];
    for (places, expected) in cases {
        let computer = computer().needing(600, &places);
        let (exit, output) = apply(&computer, "y\ny\ny\n");
        for line in &expected {
            assert!(output.contains(line), "{output}");
        }
        assert_eq!(output.matches("Not enough space").count(), expected.len());
        assert!(output.contains("Nothing was downloaded."), "{output}");
        assert!(!output.contains(FIRST), "{output}");
        assert_eq!(exit, Exit::NothingApplied);
        assert_eq!(computer.executed(), [""; 0]);
    }
}

#[test]
fn just_enough_space_is_enough() {
    let disk = "/dev/sda3";
    let computer = computer().needing(600, &[(600, 1000, disk, "/"), (400, 1000, disk, "/")]);
    let (_, output) = apply(&computer, "y\ny\n");
    assert!(!output.contains("Not enough space"), "{output}");
    assert_eq!(computer.restarts(), [Restart::Normal]);
}

#[test]
fn a_metered_connection_needs_an_agreement() {
    for answer in [1, 3] {
        let accepted = computer().metered(Some(answer));
        let (_, output) = apply(&accepted, "y\ny\ny\n");
        assert!(output.contains(METERED), "{output}");
        assert_eq!(accepted.restarts(), [Restart::Normal]);

        // As refusing the updates themselves: nothing is applied either.
        let refused = computer().metered(Some(answer));
        let (exit, output) = apply(&refused, "y\nn\ny\n");
        assert_eq!(exit, Exit::NothingApplied);
        assert!(output.contains("\nNothing was changed."), "{output}");
        assert!(output.contains(METERED), "{output}");
        assert!(!output.contains(RESTART), "{output}");
        assert_eq!(refused.executed(), [""; 0]);
    }
}

#[test]
fn any_other_connection_asks_nothing_more() {
    for answer in [Some(0), Some(2), Some(4), None] {
        let computer = computer().metered(answer);
        let (_, output) = apply(&computer, "y\ny\n");
        assert!(!output.contains(METERED), "{answer:?}: {output}");
        assert_eq!(computer.restarts(), [Restart::Normal]);
    }
}

#[test]
fn on_battery_advises_to_plug_in_before_the_restart_without_preventing_it() {
    for (answer, is_advised) in [(Some(true), true), (Some(false), false), (None, false)] {
        let computer = computer().on_battery(answer);
        let (_, output) = apply(&computer, "y\ny\n");
        let (before, _) = output.split_once(RESTART).unwrap();
        let advice = "this computer runs on its battery. Plug it in before restarting.";
        assert_eq!(before.contains(advice), is_advised, "{answer:?}: {before}");
        assert_eq!(computer.restarts(), [Restart::Normal]);
    }
}
