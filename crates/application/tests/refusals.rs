//! The lists that the root helper refuses, on simulated machines: it analyses the
//! machine again, and nothing runs. `crates/engine/tests/real_catalogue.rs` tries
//! every objection on many machines.

mod fake_computer;

use std::io::ErrorKind;

use fake_computer::fake_machine::FakeMachine;
use fake_computer::{Control, Execution, FakeComputer};
use pixodrome_application::session::{self, Ending};
use pixodrome_application::update::last::STATE;
use pixodrome_application::update::scheduled::SCHEDULED;
use pixodrome_application::{Outcome, RefusalReason};
use pixodrome_engine::{DRIVER_MODULE_CHECK, INSTALLED_CATALOGUE, Machine};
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

/// The same card on this version of Fedora, whose driver lacks its module: nothing else than the
/// version holds back its repair.
fn without_module(version: &str) -> FakeMachine {
    FakeMachine::fedora(version, "GNOME")
        .file(INSTALLED_CATALOGUE, CATALOGUE)
        .pci(&[NVIDIA])
        .command(DRIVER_MODULE_CHECK, 1, "")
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

/// A GNOME and a KDE modification, that nothing else keeps away.
fn with_both_modifications(machine: FakeMachine) -> FakeMachine {
    let kde = r#"
[[modification]]
id = "applet"
mode = "auto"
desktops = ["kde"]
title = "KDE Applet"
windows = "None"
summary = "Installs an applet."
check = "check applet"
commands = "install applet"
"#;
    machine
        .file(INSTALLED_CATALOGUE, &format!("{CATALOGUE}{kde}"))
        .command("check extension", 1, "")
        .command("check applet", 1, "")
}

#[test]
fn a_modification_of_a_desktop_that_is_not_installed_whatever_the_interface_says() {
    let gnome = json!({ "code": "other-desktop", "id": "extension", "desktops": ["gnome"] });
    let kde = json!({ "code": "other-desktop", "id": "applet", "desktops": ["kde"] });
    // GNOME Classic has another file, which does not count.
    for (installed, reasons) in [
        (&["plasma"][..], json!([gnome])),
        (&["gnome"], json!([kde])),
        (&["gnome-classic", "xfce"], json!([gnome, kde])),
        (&[], json!([gnome, kde])),
    ] {
        for announced in ["GNOME", "KDE"] {
            let machine = with_both_modifications(machine())
                .env("XDG_CURRENT_DESKTOP", Some(announced))
                .with_desktops(installed);
            let computer = FakeComputer::new(machine);
            let refused = refused(&computer, &["extension", "applet"]);
            assert_eq!(refused, reasons, "{installed:?} {announced}");
        }
    }
    // Nothing tells which ones are installed.
    let unreadable = with_both_modifications(machine())
        .unreadable_dir("/usr/share/wayland-sessions", ErrorKind::PermissionDenied);
    let computer = FakeComputer::new(unreadable);
    assert_eq!(refused(&computer, &["extension"]), json!([gnome]));
}

#[test]
fn the_modifications_of_every_installed_desktop_are_accepted() {
    for (installed, ids) in [
        (&["gnome", "plasma"][..], &["extension", "applet"][..]),
        // Without GNOME nor KDE, what is made for no desktop still is.
        (&[], &["terra"]),
    ] {
        let applied = |check| Execution::succeeds().changing(check, 0);
        let machine = with_both_modifications(machine()).with_desktops(installed);
        let computer = FakeComputer::new(machine)
            .when_run("add terra", applied("check terra"))
            .when_run("install extension", applied("check extension"))
            .when_run("install applet", applied("check applet"));
        let in_session = computer.in_session(&[]);
        let ending = session::apply(&computer, ids, None, &in_session, &mut |_| {});
        let Ending::Finished(report) = ending else {
            panic!("{installed:?}: {ending:?}");
        };
        let applied = report
            .steps
            .iter()
            .map(|step| (&step.id[..], &step.outcome));
        let expected: Vec<_> = ids.iter().map(|id| (*id, &Outcome::Applied)).collect();
        assert_eq!(applied.collect::<Vec<_>>(), expected);
    }
}

/// Whatever the list is for, even the repair of the NVIDIA driver.
#[test]
fn another_version_of_fedora_than_the_supported_ones() {
    let too_recent = json!([{
        "code": "version-too-recent",
        "found": "46",
        "supported": [44, 45],
    }]);
    let unsupported = json!([{ "code": "unsupported-machine" }]);
    for (version, reasons) in [
        ("43", &unsupported),
        ("46", &too_recent),
        ("rawhide", &unsupported),
    ] {
        let computer = FakeComputer::new(without_module(version));
        for ids in [&["extension"][..], &["terra", "current"]] {
            assert_eq!(&refused(&computer, ids), reasons, "{version} {ids:?}");
        }
    }
}

/// The repair of the driver is refused too: only a release upgrade answers this.
#[test]
fn a_fedora_long_past_its_end_of_life() {
    let past = json!([{
        "code": "past-end-of-life",
        "fedora": 44,
        "end": "2027-05-19",
        "today": "2027-06-19",
    }]);
    let computer = FakeComputer::new(without_module("44").end_of_life_in(-31));
    for ids in [&["extension"][..], &["terra", "current"]] {
        assert_eq!(refused(&computer, ids), past, "{ids:?}");
    }
}

/// With the real catalogue. A modified interface runs with the rights of the user, so root asks by
/// itself what decides: which driver, which kernel, which keys.
#[test]
fn what_would_break_the_driver_or_the_protected_games() {
    const REAL: &str = include_str!("../../../modifications.toml");
    let catalogue = pixodrome_engine::load_catalogue(REAL).unwrap();
    let mut modifications = catalogue.modifications.iter();
    let performance = modifications.find(|m| m.id == "nvidia-driver").unwrap();
    let performance = performance.check.as_deref().unwrap();
    let machine = FakeMachine::fedora("45", "GNOME")
        .file(INSTALLED_CATALOGUE, REAL)
        .pci(&[NVIDIA])
        .dir("/sys/class/tpm", &["tpm0"])
        .file("/sys/class/tpm/tpm0/tpm_version_major", "2\n")
        .dir("/sys/class/iommu", &["ivhd0"])
        .secure_boot(true, None)
        .other_commands(1)
        .command(performance, 0, "");
    let computer = FakeComputer::new(machine).checked_as_root(performance);
    assert_eq!(
        refused(&computer, &["eac-boot-entry"]),
        json!([{
            "code": "incompatible-with-computer",
            "id": "eac-boot-entry",
            "with": "nvidia-driver",
        }])
    );
    assert_eq!(
        refused(&computer, &["terra", "universal-blue-key", "nvidia-signed"]),
        json!([{ "code": "awaiting-universal-blue-key", "id": "nvidia-signed" }])
    );
}

/// The reasons of the engine share the codes of the event, without a level more.
#[test]
fn every_reason_is_read_as_it_was_written() {
    for reason in [
        json!({ "code": "no-session-user" }),
        json!({ "code": "version-too-recent", "found": "46", "supported": [44, 45] }),
        json!({
            "code": "past-end-of-life",
            "fedora": 44,
            "end": "2027-05-19",
            "today": "2027-06-19",
        }),
        json!({ "code": "unknown", "id": "terra" }),
        json!({ "code": "awaiting-local-key", "id": "nvidia-driver" }),
        json!({ "code": "awaiting-universal-blue-key", "id": "nvidia-signed" }),
        json!({
            "code": "incompatible-with-computer",
            "id": "eac-boot-entry",
            "with": "nvidia-driver",
        }),
        json!({
            "code": "perhaps-incompatible-with-computer",
            "id": "eac-boot-entry",
            "with": "nvidia-rpmfusion",
        }),
        json!({ "code": "leftover-undetermined", "id": "a", "reason": { "code": "timed-out" } }),
    ] {
        let read: RefusalReason = serde_json::from_value(reason.clone()).unwrap();
        assert_eq!(serde_json::to_value(read).unwrap(), reason);
    }
}

/// Installed, closed, and with an update that waits for no restart.
fn with_software() -> FakeMachine {
    let software = r#"
[[modification]]
id = "launcher"
mode = "optional"
default = false
category = "software"
title = "Launcher"
windows = "Launcher"
summary = "Puts a launcher in the home directory."
check = "check launcher"
user_commands = "install launcher"
uninstall_summary = "Removes the launcher."
uninstall_user_commands = "remove launcher"

[[modification]]
id = "game"
mode = "optional"
default = false
category = "software"
title = "Game"
windows = "Game"
summary = "Installs a game."
check = "check game"
commands = "install game"
uninstall_summary = "Removes the game."
uninstall_commands = "remove game"
uninstall_removes = ["game"]
check_open = "is game open"
"#;
    machine()
        .file(INSTALLED_CATALOGUE, &format!("{CATALOGUE}{software}"))
        .command("check game", 0, "")
        .command("is game open", 1, "")
        .command("check launcher", 0, "")
}

/// Root never runs them, and nothing tells it to do so by itself.
#[test]
fn what_only_belongs_to_the_user() {
    let refused = |ids: &[&str]| refused(&FakeComputer::new(with_software()), ids);
    let reasons = json!([{ "code": "nothing-for-root", "id": "launcher" }]);
    assert_eq!(refused(&["launcher"]), reasons);
    assert_eq!(refused(&["terra", "launcher"]), reasons);
    assert_eq!(refused(&["--uninstall", "launcher"]), reasons);
    assert_eq!(refused(&["--uninstall", "game", "launcher"]), reasons);
}

/// An interface that lies, or a program that starts the helper by itself.
#[test]
fn an_uninstallation_that_root_does_not_allow() {
    let refused = |machine: FakeMachine, ids: &[&str]| {
        let ids = [&["--uninstall"], ids].concat();
        refused(&FakeComputer::new(machine), &ids)
    };
    for (ids, reasons) in [
        (&[][..], json!([{ "code": "empty-list" }])),
        (
            &["nothing"],
            json!([{ "code": "unknown", "id": "nothing" }]),
        ),
        // Neither an ordinary modification, nor an essential one, nor a leftover.
        (
            &["extension", "terra", "intel-tool"],
            json!([
                { "code": "not-software", "id": "extension" },
                { "code": "not-software", "id": "terra" },
                { "code": "not-software", "id": "intel-tool" },
            ]),
        ),
        (
            &["game", "game"],
            json!([{ "code": "duplicate", "id": "game" }]),
        ),
        // One mistake refuses the rest.
        (
            &["game", "terra"],
            json!([{ "code": "not-software", "id": "terra" }]),
        ),
    ] {
        assert_eq!(refused(with_software(), ids), reasons, "{ids:?}");
    }
    let game = |check: &str, code| {
        let machine = with_software().command(check, code, "");
        refused(machine, &["game"])
    };
    assert_eq!(
        game("check game", 1),
        json!([{ "code": "not-installed", "id": "game" }])
    );
    assert_eq!(
        game("check game", 126),
        json!([{
            "code": "installed-undetermined",
            "id": "game",
            "reason": { "code": "check-not-run" },
        }])
    );
    assert_eq!(
        game("is game open", 0),
        json!([{ "code": "software-open", "id": "game" }])
    );
    assert_eq!(
        game("is game open", 126),
        json!([{
            "code": "software-open-undetermined",
            "id": "game",
            "reason": { "code": "check-not-run" },
        }])
    );
}

/// The interface said nothing of it, or the user put them there since. The home directory is in no
/// log of root: a refusal leaves none.
#[test]
fn an_uninstallation_that_would_erase_data() {
    let places = |path: &str| format!("/usr/libexec/pixodrome/pixodrome-user-data places '{path}'");
    let software = |saves: &str| {
        let catalogue = with_software().read_file(INSTALLED_CATALOGUE).unwrap();
        let declared = "uninstall_erases = [\"~/.game\"]\n\
                        user_data = [{ holds = \"saves\", path = \"~/.game/saves\" }]\n";
        with_software()
            .file(INSTALLED_CATALOGUE, &format!("{catalogue}{declared}"))
            .printing_command(&places("~/.game"), "/home/alice/.game\0/home/alice/.game\0")
            .printing_command(&places("~/.game/saves"), saves)
    };
    let there = "/home/alice/.game/saves\0/home/alice/.game/saves\0";
    let refused = |machine| {
        let computer = FakeComputer::new(machine);
        let reasons = refused(&computer, &["--uninstall", "game"]);
        assert_eq!(computer.root_logs(), [""; 0]);
        reasons
    };
    assert_eq!(
        refused(software(there)),
        json!([{ "code": "would-erase-data", "id": "game", "path": "/home/alice/.game/saves" }])
    );
    let unknown = software("").command(&places("~/.game/saves"), 126, "");
    assert_eq!(
        refused(unknown),
        json!([{
            "code": "erased-data-undetermined",
            "id": "game",
            "reason": { "code": "check-not-run" },
        }])
    );
}

#[test]
fn an_uninstallation_at_the_wrong_time() {
    let uninstall = ["--uninstall", "game"];
    let computer = FakeComputer::new(with_software());
    computer
        .machine
        .change_output(SCHEDULED, "/usr/lib/sysimage/libdnf5/offline\n");
    let ready = "status = \"ready\"\ntarget_releasever = \"45\"\nsystem_releasever = \"45\"\n";
    computer.machine.change_file(STATE, Ok(ready.as_bytes()));
    assert_eq!(
        refused(&computer, &uninstall),
        json!([{ "code": "other-update-scheduled" }])
    );
    let computer = FakeComputer::new(with_software()).already_applying();
    assert_eq!(
        refused(&computer, &uninstall),
        json!([{ "code": "already-running" }])
    );
    let computer = FakeComputer::new(with_software()).control(Control::NotAsked);
    assert_eq!(
        refused(&computer, &uninstall),
        json!([{ "code": "transactions-not-controlled" }])
    );
    let computer = FakeComputer::new(with_software()).without_root_log();
    assert_eq!(
        refused(&computer, &uninstall),
        json!([{ "code": "log-not-writable" }])
    );
}

/// The only way to uninstall is its own action.
#[test]
fn an_application_that_looks_like_an_uninstallation() {
    let computer = FakeComputer::new(with_software());
    assert_eq!(
        refused(&computer, &["game", "--uninstall"]),
        json!([{ "code": "unknown", "id": "--uninstall" }])
    );
}
