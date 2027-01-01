//! A driver is still being built in the background, after an update made without Pixodrome:
//! `apply` proposes no restart before it is ready, with the real root helper on a simulated
//! computer.

mod harness;

use harness::fake_computer::fake_machine::FakeMachine;
use harness::fake_computer::{Build, Execution, FakeComputer, Other};
use harness::run_apply;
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

/// To install the updates, for the one of another tool, then for packages that changed.
const FIRST: &str = "\nInstall the system updates first? [y/N] ";
const FOR_OTHER: &str = "\nRestart now to install it? [y/N] ";
const FOR_CHANGED: &str = "\nRestart now? Save your work before. [y/N] ";

fn computer() -> FakeComputer {
    let machine = FakeMachine::fedora("45", "GNOME")
        .file(INSTALLED_CATALOGUE, CATALOGUE)
        .command("check fonts", 1, "");
    let fonts = Execution::succeeds().changing("check fonts", 0);
    FakeComputer::new(machine).when_run("install fonts", fonts)
}

fn with_updates() -> FakeComputer {
    computer().with_updates(Execution::succeeds().transaction(&["U app 2-1", "O app 1-1"]))
}

fn with_an_update_of_discover() -> FakeComputer {
    computer().with_an_update_of(Other::Discover)
}

/// Up to date, but not restarted since.
fn with_a_new_kernel() -> FakeComputer {
    computer().having_changed_since_the_start(&["kernel-core"])
}

/// Each restart that the updates lead to, and its question.
const SITUATIONS: [(fn() -> FakeComputer, &str); 3] = [
    (with_updates, FIRST),
    (with_an_update_of_discover, FOR_OTHER),
    (with_a_new_kernel, FOR_CHANGED),
];

fn apply(computer: &FakeComputer, options: &[&str], answers: &str) -> (Exit, String) {
    let (exit, output, errors) = run_apply(None, computer, options, answers);
    assert_eq!(errors, "");
    (exit, output)
}

#[test]
fn no_restart_is_proposed_while_a_driver_is_being_built() {
    let proposes = |computer: FakeComputer, question| {
        let (_, output) = apply(&computer, &[], "");
        output.contains(question)
    };
    let mut proposed = Vec::new();
    for (computer, question) in SITUATIONS {
        assert!(proposes(computer(), question), "{question}");
        let building = computer().building_a_driver(Build::NeverEnds);
        if proposes(building, question) {
            proposed.push(question);
        }
    }
    assert_eq!(proposed, [""; 0]);
}
