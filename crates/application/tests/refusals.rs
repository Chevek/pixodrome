//! The lists that the root helper refuses, on simulated machines: it analyses the
//! machine again, and nothing runs. `crates/engine/tests/real_catalogue.rs` tries
//! every objection on many machines.

mod fake_computer;

use std::io::ErrorKind;

use fake_computer::fake_machine::FakeMachine;
use fake_computer::{Execution, FakeComputer};
use pixodrome_application::session::{self, Ending};
use pixodrome_application::{Outcome, RefusalReason};
use pixodrome_engine::INSTALLED_CATALOGUE;
use serde_json::{Value, json};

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
id = "current"
mode = "auto"
choice = "nvidia"
when = ["gpu-nvidia-current"]
requires = ["terra"]
title = "Current Driver"
windows = "NVIDIA driver"
summary = "Installs a driver."
check = "check current"
commands = "install current"

[[modification]]
id = "other-current"
mode = "optional"
default = false
choice = "nvidia"
when = ["gpu-nvidia-current"]
title = "Other Driver"
windows = "NVIDIA driver"
summary = "Installs another driver."
check = "check other"
commands = "install other"

[[modification]]
id = "older"
mode = "auto"
choice = "nvidia"
when = ["gpu-nvidia-580xx"]
title = "Older Driver"
windows = "NVIDIA driver"
summary = "Installs an older driver."
check = "check older"
commands = "install older"

[[modification]]
id = "extension"
mode = "auto"
desktops = ["gnome"]
title = "GNOME Extension"
windows = "None"
summary = "Installs an extension."
check = "check extension"
commands = "install extension"

[[leftover]]
id = "intel-tool"
title = "Intel Tool"
explanation = "A tool for Intel cards."
check = "check intel-tool"
action = "remove"
when_none = ["gpu-intel"]
summary = "Removes the tool."
commands = "remove intel-tool"
"#;

const NVIDIA: (&str, &str, &str) = ("0x10de", "0x2b85", "0x030000");
const INTEL: (&str, &str, &str) = ("0x8086", "0x9a49", "0x030000");

/// A new GNOME machine with a current NVIDIA card, and a leftover.
fn machine() -> FakeMachine {
    FakeMachine::fedora("45", "GNOME")
        .file(INSTALLED_CATALOGUE, CATALOGUE)
        .pci(&[NVIDIA])
        .command("check terra", 1, "")
        .command("check intel-tool", 0, "")
}

/// Why the helper refuses this list, after which nothing may have run.
fn refused(computer: &FakeComputer, ids: &[&str]) -> Value {
    let ending = session::apply(computer, ids, None, &computer.in_session(&[]), &mut |_| {});
    assert_eq!(computer.executed(), [""; 0]);
    match ending {
        Ending::Refused(reasons) => serde_json::to_value(reasons).unwrap(),
        other => panic!("{ids:?}: {other:?}"),
    }
}

#[test]
fn what_does_not_suit_the_machine() {
    let computer = FakeComputer::new(machine());
    assert_eq!(
        refused(&computer, &["terra", "older"]),
        json!([{ "code": "not-detected", "id": "older", "detections": ["gpu-nvidia-580xx"] }])
    );
    // A leftover that the machine may use, or whose conditions are unknown.
    let computer = FakeComputer::new(machine().pci(&[INTEL]));
    assert_eq!(
        refused(&computer, &["intel-tool"]),
        json!([{ "code": "ruled-out", "id": "intel-tool", "detections": ["gpu-intel"] }])
    );
    let hidden = machine().unreadable_dir("/sys/bus/pci/devices", ErrorKind::PermissionDenied);
    assert_eq!(
        refused(&FakeComputer::new(hidden), &["intel-tool"]),
        json!([{ "code": "undetermined", "id": "intel-tool", "detections": ["gpu-intel"] }])
    );
    let gone = machine().command("check intel-tool", 1, "");
    assert_eq!(
        refused(&FakeComputer::new(gone), &["intel-tool"]),
        json!([{ "code": "leftover-absent", "id": "intel-tool" }])
    );
}

#[test]
fn what_cannot_be_together_or_in_this_order() {
    let computer = FakeComputer::new(machine());
    assert_eq!(
        refused(&computer, &["terra", "current", "other-current"]),
        json!([{ "code": "incompatible", "ids": ["current", "other-current"] }])
    );
    assert_eq!(
        refused(&computer, &["terra", "current", "terra"]),
        json!([{ "code": "duplicate", "id": "terra" }])
    );
    assert_eq!(
        refused(&computer, &["current"]),
        json!([{ "code": "missing-prerequisite", "id": "current", "candidates": ["terra"] }])
    );
    // Every reason at once.
    assert_eq!(
        refused(&computer, &["current", "intel-tool", "terra"]),
        json!([
            { "code": "wrong-order", "id": "current", "after": ["terra"] },
            { "code": "wrong-order", "id": "intel-tool", "after": ["terra"] },
        ])
    );
}

#[test]
fn a_prerequisite_already_applied_is_checked_as_the_user() {
    let computer = FakeComputer::new(machine().command("check terra", 0, ""))
        .checked_as_user("check terra")
        .checked_as_user("check intel-tool")
        .when_run(
            "install current",
            Execution::succeeds().changing("check current", 0),
        )
        .when_run(
            "remove intel-tool",
            Execution::succeeds().changing("check intel-tool", 1),
        );
    let ending = session::apply(
        &computer,
        &["current", "intel-tool"],
        None,
        &computer.in_session(&[]),
        &mut |_| {},
    );
    let Ending::Finished(report) = ending else {
        panic!("{ending:?}");
    };
    let mut steps = report.steps.iter();
    assert!(steps.all(|step| step.outcome == Outcome::Applied));
    assert_eq!(
        computer.executed(),
        ["install current", "remove intel-tool"]
    );
}

#[test]
fn the_desktop_comes_from_the_display_manager_and_not_from_the_interface() {
    // The interface announces GNOME.
    let computer = |desktop| FakeComputer::new(machine()).logged_into(desktop);
    assert_eq!(
        refused(&computer(Some("KDE")), &["extension"]),
        json!([{ "code": "other-desktop", "id": "extension", "desktops": ["gnome"] }])
    );
    for desktop in [None, Some(""), Some("Budgie:GNOME")] {
        assert_eq!(
            refused(&computer(desktop), &["extension"]),
            json!([{ "code": "unsupported-desktop" }])
        );
    }
    let mut unsupported = computer(Some("GNOME"));
    unsupported.machine = std::mem::take(&mut unsupported.machine)
        .file("/etc/os-release", "ID=fedora\nVERSION_ID=43\n");
    assert_eq!(
        refused(&unsupported, &["extension"]),
        json!([{ "code": "unsupported-machine" }])
    );
}

/// The reasons of the engine share the codes of the event, without a level more.
#[test]
fn every_reason_is_read_as_it_was_written() {
    for reason in [
        json!({ "code": "no-session-user" }),
        json!({ "code": "unknown", "id": "terra" }),
        json!({ "code": "awaiting-setup-mode", "id": "terra" }),
        json!({ "code": "awaiting-local-key", "id": "nvidia-driver" }),
        json!({ "code": "leftover-undetermined", "id": "a", "reason": { "code": "timed-out" } }),
    ] {
        let read: RefusalReason = serde_json::from_value(reason.clone()).unwrap();
        assert_eq!(serde_json::to_value(read).unwrap(), reason);
    }
}
